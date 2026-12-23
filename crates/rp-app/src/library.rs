//! Everything read from Popper's database (and, for Visual Pinball X 10.9
//! on its own, from its table folders), ready for the wheel: the games with
//! their media folders, the playlists, and each playlist's wheel order.
//!
//! A `Library` is a snapshot. It is loaded at startup and again whenever the
//! database file changes (new tables, edited playlists), on a worker thread.

use crate::wheel;
use anyhow::{bail, Result};
use crate::discover::Vpx;
use crate::tableopts::TableFile;
use rp_config::options::Format;
use rp_config::{self as config, vpx, Slot};
use rp_db::{self as db, Emulator, Game};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The media folders the menu looks in, listed once per emulator when the
/// database is read: its screens, the info / help cards, game audio, wheels.
const INDEXED: &[&str] = &["Topper", "DMD", "BackGlass", "PlayField", "Menu", "GameInfo", "GameHelp", "Audio", "Wheel"];

/// Media file types a VPX 10.9 table's `medias` folder may hold (FileLayout.md).
const VPX_MEDIA_EXTS: &[&str] = &["mp4", "f4v", "mkv", "webm", "m4v", "avi", "mov", "mpg", "mpeg", "wmv", "flv", "apng", "gif", "png", "jpg", "jpeg", "webp"];
/// Wheel image types a VPX 10.9 table's `medias` folder may hold that the
/// wheel can draw (stills only).
const VPX_WHEEL_EXTS: &[&str] = &["png", "apng", "jpg", "jpeg"];

/// A media folder and its listing (none if listing it failed).
type Listing = (PathBuf, Option<Arc<config::MediaIndex>>);

/// The made-up emulator id of VPX 10.9's tables (Popper's ids are positive).
pub const VPX_EMU_ID: i64 = -109;
/// The made-up id of the "VPX 10.9" playlist on Popper's Home.
pub const VPX_PLAYLIST_ID: i64 = -109;
/// Its name on the wheel.
pub const VPX_PLAYLIST_NAME: &str = "VPX 10.9";
/// Its media's name, as Popper names playlist media.
const VPX_PLAYLIST_LOGO: &str = "pl_VPX 10.9";
/// The "VPX 10.9" playlist's own wheel, for when Popper's media has none.
static VPX_WHEEL_PNG: &[u8] = include_bytes!("../assets/vpx-10.9-wheel.png");

/// The built-in "VPX 10.9" wheel image, written next to the exe once (the
/// wheel loads images from files).
fn vpx_wheel() -> Option<PathBuf> {
    let path = crate::exe_dir().join("vpx-10.9-wheel.png");
    let current = std::fs::metadata(&path).is_ok_and(|m| m.len() == VPX_WHEEL_PNG.len() as u64);
    if !current {
        if let Err(e) = std::fs::write(&path, VPX_WHEEL_PNG) {
            log::warn!("Couldn't write {}: {e}", path.display());
            return None;
        }
    }
    Some(path)
}

/// Where the tables come from: PinUP Popper, VPX 10.9 on its own, or both
/// (then VPX 10.9's tables are a playlist on Popper's Home).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// Popper's folder (holding PUPDatabase.db).
    pub popper: Option<PathBuf>,
    pub vpx: Option<Arc<Vpx>>,
}

impl Source {
    /// The folder launch scripts start in ([STARTDIR]).
    pub fn base_dir(&self) -> PathBuf {
        self.popper.clone().or_else(|| self.vpx.as_ref().map(|v| v.root.clone())).unwrap_or_default()
    }

    /// Changes when the tables may have: Popper's database, VPX's table
    /// folders and what's two levels inside them (a table, or a pack's
    /// files, added or removed).
    pub fn stamp(&self) -> Option<std::time::SystemTime> {
        let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let mut times: Vec<std::time::SystemTime> = self.popper.iter().filter_map(|p| mtime(&p.join("PUPDatabase.db"))).collect();
        for dir in self.vpx.iter().flat_map(|v| v.tables.iter()) {
            times.extend(mtime(dir));
            // Two levels: a table's folder, or a maker's folder holding table folders.
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                times.extend(e.metadata().ok().and_then(|m| m.modified().ok()));
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    for inner in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
                        times.extend(inner.metadata().ok().and_then(|m| m.modified().ok()));
                    }
                }
            }
        }
        times.into_iter().max()
    }
}

/// A stable id for a VPX table (from its path), negative so it never
/// clashes with Popper's games.
fn vpx_game_id(path: &Path) -> i64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    -((h >> 2) as i64) - 1
}

/// The table file of a Popper game that VPX 10.8 or 10.9 runs. Which one it
/// is, the exe says (`version` reads it). VPX 10.8.1's test builds changed how
/// options are saved from one to the next, so those are left out.
fn popper_table(emu: &Emulator, game: &Game, version: &mut dyn FnMut(&Path) -> Option<String>) -> Option<TableFile> {
    if !crate::fit::supported(game.file_name.as_ref()) {
        return None;
    }
    let exes = vpx_exes(emu, game.alt_exe.as_deref());
    let mut formats = exes.iter().filter_map(|exe| version(exe)).map(|v| match v.split('.').collect::<Vec<_>>()[..] {
        ["10", "8", "0", ..] => Some(Format::V10_8),
        ["10", "9", ..] => Some(Format::V10_9),
        _ => None,
    });
    let format = formats.next()??;
    // A script that picks between versions as it runs: no telling.
    if !formats.all(|f| f == Some(format)) {
        return None;
    }
    let path = emu.games_dir.as_ref().map_or_else(|| PathBuf::from(&game.file_name), |d| d.join(&game.file_name));
    let scripts = exes[0].parent().filter(|_| format == Format::V10_8).map(|d| d.join("scripts"));
    Some(TableFile { path, format, scripts })
}

/// The VPX programs an emulator's launch script names: the game's own
/// (Popper's ALTEXE) if it has one the script takes.
fn vpx_exes(emu: &Emulator, alt_exe: Option<&str>) -> Vec<PathBuf> {
    let Some(root) = &emu.launch_dir else { return Vec::new() };
    let is_vpx = |name: &str| name.to_ascii_lowercase().starts_with("vpinball");
    let script = emu.launch_script.to_ascii_lowercase();
    if let Some(alt) = alt_exe.map(str::trim).filter(|a| !a.is_empty() && script.contains("[altexe]")) {
        let name = if alt.to_ascii_lowercase().ends_with(".exe") { alt.to_string() } else { format!("{alt}.exe") };
        let file = name.rsplit(['\\', '/']).next().unwrap_or_default();
        return if is_vpx(file) { vec![root.join(&name)] } else { Vec::new() };
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for line in script.lines().map(str::trim).filter(|l| l.trim_start_matches('@').split_whitespace().next() != Some("rem") && !l.starts_with("::")) {
        for (end, _) in line.match_indices(".exe") {
            // From the quote (or the like) before it, or the space if there's none.
            let before = &line[..end];
            let from = before.rfind(['"', '=', '(', ')', '&', '|', '<', '>', ',']).map_or(0, |i| i + 1);
            let path = &before[from..];
            let (dir, name) = path.rfind(['\\', '/']).map_or(("", path), |i| (&path[..i], &path[i + 1..]));
            let name = name.rsplit(' ').next().unwrap_or_default();
            if !is_vpx(name) {
                continue;
            }
            let dir = dir.find(':').and_then(|i| i.checked_sub(1)).map_or_else(|| root.clone(), |i| PathBuf::from(&dir[i..]));
            let exe = dir.join(format!("{name}.exe"));
            if !out.contains(&exe) {
                out.push(exe);
            }
        }
    }
    out
}

/// The emulator VPX 10.9's tables launch with: `<exe> -Play "<table>"`, and
/// closed (when asked to from the menu) as Windows asks a program to close.
/// `START /B` keeps it on the script's own hidden console (Beta 1 builds
/// were console programs, which a plain START gave a window of their own).
pub fn vpx_emulator(v: &Vpx) -> Emulator {
    let exe_name = v.exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Emulator {
        id: VPX_EMU_ID,
        name: VPX_PLAYLIST_NAME.into(),
        media_dir: None,
        games_dir: None,
        roms_dir: None,
        launch_dir: Some(v.root.clone()),
        launch_script: format!("START \"\" /B \"{}\" -Play \"[GAMEFULLNAME]\"", v.exe.display()),
        // Also run after the table has closed itself: nothing to close is fine.
        post_script: format!("taskkill /im \"{exe_name}\" >nul 2>&1\r\nexit /b 0"),
        keep_displays: Vec::new(),
        process_name: Some(exe_name),
    }
}

/// Popper menu functions for VPX's own button mappings, so its flippers,
/// magna-saves, Start and Exit drive the wheel as in its frontend.
fn vpx_functions(ini: &vpx::Ini) -> Vec<db::Function> {
    let mut out = Vec::new();
    for (action, binds) in vpx::input_mappings(ini) {
        let name = match action.as_str() {
            "leftflipper" | "uiprev" => "Game Prior",
            "rightflipper" | "uinext" => "Game Next",
            "leftmagna" => "Page Prior",
            "rightmagna" => "Page Next",
            "start" => "Game Start",
            "launchball" => "_Game Start Alt",
            "exitgame" => "System Menu",
            "showrules" => "Game Info/Flyer",
            _ => continue,
        };
        for b in binds {
            let (key, joy_button) = match b {
                vpx::Bind::Key(sc) => match crate::input::sdl_scancode_vk(sc) {
                    Some(vk) => (Some(vk), None),
                    None => continue,
                },
                vpx::Bind::Joy(n) => (None, Some(n as i64)),
            };
            out.push(db::Function { index: out.len() as i64, name: name.into(), key, joy_button, active: true });
        }
    }
    out
}

/// What a wheel entry is.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Game { game: Box<Game>, emu: Box<Emulator> },
    /// A playlist shown as a wheel: `playlists[n]` (never 0, Home).
    Playlist(usize),
    /// The Go Back wheel inside playlist n: up one level, to its parent.
    Back(usize),
}

/// A wheel entry with its resolved media.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub title: String,
    /// File name (without extension) of this entry's media and wheel image.
    pub media_name: String,
    pub media_dir: PathBuf,
    pub wheel_png: Option<PathBuf>,
    pub kind: Kind,
    /// Its file, when it's one whose F12 options the phone remote can change.
    pub table: Option<TableFile>,
    /// Where its media files are.
    pub media_files: MediaFiles,
}

/// How an item's media is found: from the listing of its media folders
/// made with the snapshot, or (once that may be out of date) on disk, each
/// lookup remembered. Never part of an item's identity: two snapshots of the
/// same database compare equal whatever is on disk.
#[derive(Default, Clone)]
pub struct MediaFiles {
    index: Option<Arc<config::MediaIndex>>,
    /// A VPX 10.9 table's `medias` folder (its media are found only there).
    vpx: Option<Arc<vpx::TableMedia>>,
    cache: [OnceLock<Option<PathBuf>>; 11],
}

impl PartialEq for MediaFiles {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for MediaFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MediaFiles")
    }
}

impl Item {
    /// A VPX 10.9 table's file, if this is one whose size and position the
    /// phone remote can change (not one Popper runs).
    pub fn vpx_table(&self) -> Option<PathBuf> {
        match &self.kind {
            Kind::Game { game, emu } if emu.id == VPX_EMU_ID && crate::fit::supported(game.file_name.as_ref()) => Some(PathBuf::from(&game.file_name)),
            _ => None,
        }
    }

    pub fn media(&self, slot: Slot) -> Option<PathBuf> {
        if self.media_name.is_empty() {
            return None;
        }
        if let Some(v) = &self.media_files.vpx {
            return v.find(vpx::media_kinds(slot), VPX_MEDIA_EXTS);
        }
        let cell = &self.media_files.cache[slot as usize];
        match &self.media_files.index {
            // A miss is checked on disk once (remembered): media added since
            // the listing (say by VPin Studio, with no database change)
            // still shows on the first visit.
            Some(ix) => ix.find(slot.media_folder(), &self.media_name, config::MEDIA_EXTS).or_else(|| cell.get_or_init(|| config::find_media(&self.media_dir, slot, &self.media_name)).clone()),
            None => cell.get_or_init(|| config::find_media(&self.media_dir, slot, &self.media_name)).clone(),
        }
    }

    /// The game's own audio (`Audio\<name>.mp3` and the like), if it has some.
    pub fn audio(&self) -> Option<PathBuf> {
        if self.is_playlist() || self.media_name.is_empty() {
            return None;
        }
        if let Some(v) = &self.media_files.vpx {
            return v.find(&["Audio"], crate::gameaudio::AUDIO_EXTS);
        }
        match &self.media_files.index {
            Some(ix) => ix.find("Audio", &self.media_name, crate::gameaudio::AUDIO_EXTS),
            None => crate::gameaudio::find(&self.media_dir, &self.media_name),
        }
    }

    pub fn is_playlist(&self) -> bool {
        matches!(self.kind, Kind::Playlist(_) | Kind::Back(_))
    }

    pub fn game_id(&self) -> Option<i64> {
        match &self.kind {
            Kind::Game { game, .. } => Some(game.id),
            Kind::Playlist(_) | Kind::Back(_) => None,
        }
    }

    /// The emulator's name (empty for a playlist entry).
    pub fn emu_name(&self) -> &str {
        match &self.kind {
            Kind::Game { emu, .. } => &emu.name,
            Kind::Playlist(_) | Kind::Back(_) => "",
        }
    }

    /// Screen numbers that keep showing media while this game runs.
    pub fn keep_displays(&self) -> &[u32] {
        match &self.kind {
            Kind::Game { emu, .. } => &emu.keep_displays,
            Kind::Playlist(_) | Kind::Back(_) => &[],
        }
    }

    pub fn entry(&self) -> wheel::Entry {
        match &self.kind {
            Kind::Playlist(_) => wheel::Entry { title: self.title.clone(), subtitle: String::new(), chips: vec!["Playlist".into()], rating: 0, logo: None },
            Kind::Back(_) => wheel::Entry { title: self.title.clone(), subtitle: String::new(), chips: vec!["Go Back".into()], rating: 0, logo: None },
            Kind::Game { game, emu } => {
                let subtitle = match (&game.manufacturer, game.year) {
                    (Some(m), Some(y)) => format!("{}  ·  {y}", m.to_uppercase()),
                    (Some(m), None) => m.to_uppercase(),
                    (None, Some(y)) => y.to_string(),
                    (None, None) => String::new(),
                };
                // Popper's tags (VR, nFozzy, Fleep...), then the emulator.
                let mut chips: Vec<String> = game.tags.clone();
                chips.push(emu.name.clone());
                wheel::Entry { title: self.title.clone(), subtitle, chips, rating: game.rating, logo: None }
            }
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Library {
    /// `items[..game_count]` are games (alphabetical); the rest are playlist entries.
    pub items: Vec<Item>,
    pub game_count: usize,
    /// Popper's playlists, Home (`playlists[0]`) first.
    pub playlists: Vec<db::Playlist>,
    /// `views[n]`: item indices of playlist `n` (0 = Home) in wheel order.
    pub views: Vec<Vec<usize>>,
    pub emulator_count: usize,
    pub functions: Vec<db::Function>,
    /// Popper's ThumbRotate, if it could be read.
    pub menu_rotation: Option<i32>,
    /// Popper's Global Config startup and close scripts.
    pub global_scripts: (String, String),
}

fn find_wheel(files: &MediaFiles, media_dir: &Path, name: &str) -> Option<PathBuf> {
    match &files.index {
        Some(ix) => ix.find("Wheel", name, config::WHEEL_EXTS),
        None => config::find_wheel(media_dir, name),
    }
}

/// Wheel order for playlist `n`, as Popper shows it: inside a playlist,
/// its Go Back wheel, then the playlists in it (Popper's order), then its
/// games; Home has no Go Back. The wheel is a circle starting on the first
/// game, so it is kept with the games first: games, Go Back, playlists is
/// the same circle as Popper's Go Back, playlists, games.
fn view_for(n: usize, games: Vec<usize>, items: &[Item], game_count: usize, playlists: &[db::Playlist]) -> Vec<usize> {
    let here = playlists.get(n).map(|pl| pl.id);
    let mut view = games;
    if n != 0 {
        view.extend((game_count..items.len()).filter(|&i| items[i].kind == Kind::Back(n)));
    }
    let child = |i: usize| match items[i].kind {
        Kind::Playlist(p) => p != 0 && p != n && playlists.get(p).and_then(|pl| pl.parent) == here,
        Kind::Game { .. } | Kind::Back(_) => false,
    };
    view.extend((game_count..items.len()).filter(|&i| child(i)));
    view
}

impl Library {
    /// Forgets the media folder listings (media may have been added or
    /// removed, e.g. by a tool run while a game played): media is looked up
    /// on disk until `take_media` brings fresh ones.
    pub fn forget_media(&mut self) {
        for it in &mut self.items {
            // A VPX table's listing stays: its media are never looked up elsewhere.
            it.media_files = MediaFiles { vpx: it.media_files.vpx.take(), ..MediaFiles::default() };
        }
    }

    /// Takes the media folder listings of a fresh snapshot of the same database.
    pub fn take_media(&mut self, fresh: Library) {
        if fresh.items != self.items {
            return;
        }
        for (it, new) in self.items.iter_mut().zip(fresh.items) {
            it.media_files = new.media_files;
        }
    }

    /// Reads a consistent snapshot of Popper's `PUPDatabase.db` and/or the
    /// VPX 10.9 table folders.
    pub fn load(src: &Source) -> Result<Library> {
        let db = src.popper.as_ref().map(|p| db::PopperDb::open_copy(&p.join("PUPDatabase.db"))).transpose()?;
        let popper = src.popper.clone().unwrap_or_default();
        let emus = match &db {
            Some(db) => db.emulators()?,
            None => Vec::new(),
        };
        let media_dir_of = |emu: &Emulator| emu.media_dir.clone().unwrap_or_else(|| popper.join("POPMedia").join(&emu.name));
        let default_media = popper.join("POPMedia").join("Default");
        // Each media folder is listed once, all emulators' at the same time.
        let mut dirs: Vec<PathBuf> = if db.is_some() { emus.iter().map(media_dir_of).chain([default_media.clone()]).collect() } else { Vec::new() };
        dirs.sort();
        dirs.dedup();
        // VPX's tables are found (and their media listed) meanwhile.
        let (indexes, tables): (Vec<Listing>, Vec<vpx::Table>) = std::thread::scope(|s| {
            let scanning = src.vpx.as_ref().map(|v| s.spawn(move || vpx::scan_tables(&v.tables)));
            let reading: Vec<_> = dirs
                .iter()
                .map(|d| (d, std::thread::Builder::new().name("media-list".into()).spawn_scoped(s, move || config::MediaIndex::read(d, INDEXED))))
                .collect();
            let indexes = reading
                .into_iter()
                .map(|(d, h)| {
                    let ix = match h {
                        // A listing that panicked leaves the lookups to the disk.
                        Ok(h) => h.join().ok(),
                        Err(_) => Some(config::MediaIndex::read(d, INDEXED)),
                    };
                    (d.clone(), ix.map(Arc::new))
                })
                .collect();
            let tables = match scanning.map(|h| h.join()) {
                Some(Ok(t)) => t,
                Some(Err(_)) => {
                    log::warn!("Looking for VPX 10.9 tables failed");
                    Vec::new()
                }
                None => Vec::new(),
            };
            (indexes, tables)
        });
        let files = |dir: &Path| MediaFiles { index: indexes.iter().find(|(d, _)| d == dir).and_then(|(_, ix)| ix.clone()), ..MediaFiles::default() };
        let mut versions: HashMap<PathBuf, Option<String>> = HashMap::new();
        let mut items: Vec<Item> = match &db {
            Some(db) => db
                .games()?
                .into_iter()
                .filter_map(|game| {
                    let emu = emus.iter().find(|e| e.id == game.emu_id)?; // hidden emulators drop out
                    let media_dir = media_dir_of(emu);
                    let media_files = files(&media_dir);
                    let table = popper_table(emu, &game, &mut |exe| versions.entry(exe.to_path_buf()).or_insert_with(|| crate::discover::file_version(exe)).clone());
                    Some(Item {
                        table,
                        title: game.display.clone(),
                        media_name: game.name.clone(),
                        wheel_png: find_wheel(&media_files, &media_dir, &game.name),
                        media_dir,
                        kind: Kind::Game { game: Box::new(game), emu: Box::new(emu.clone()) },
                        media_files,
                    })
                })
                .collect(),
            None => Vec::new(),
        };
        let popper_games = items.len();
        if let Some(v) = &src.vpx {
            let emu = vpx_emulator(v);
            for t in tables {
                let name = vpx::table_stem(&t.path);
                let media = Arc::new(t.media);
                let game = Game {
                    id: vpx_game_id(&t.path),
                    emu_id: VPX_EMU_ID,
                    name: name.clone(),
                    display: t.title.clone(),
                    file_name: t.path.display().to_string(),
                    manufacturer: t.manufacturer,
                    year: t.year,
                    players: None,
                    rom: None,
                    alt_exe: None,
                    custom: Default::default(),
                    alt_mode: None,
                    tags: t.tags,
                    rating: t.rating,
                };
                items.push(Item {
                    table: crate::fit::supported(&t.path).then(|| TableFile { path: t.path.clone(), format: Format::V10_9, scripts: None }),
                    title: t.title,
                    wheel_png: media.find(&["Wheel"], VPX_WHEEL_EXTS),
                    media_name: name,
                    media_dir: t.path.parent().map(|p| p.join("medias")).unwrap_or_default(),
                    kind: Kind::Game { game: Box::new(game), emu: Box::new(emu.clone()) },
                    media_files: MediaFiles { vpx: Some(media), ..MediaFiles::default() },
                });
            }
        }
        if items.is_empty() {
            match (&db, &src.vpx) {
                (Some(_), None) => bail!("PinUP Popper has no visible games yet. Add your tables in PinUP Popper Setup first, then start Rusty Popper again."),
                (_, Some(v)) if v.tables.is_empty() => bail!("Visual Pinball X 10.9 has no table folder set. Set TableFolders in its frontend settings, or vpx_tables under [paths] in rusty-popper.toml, then start Rusty Popper again."),
                (_, Some(v)) => bail!(
                    "no tables found in {}. Put your VPX 10.9 tables there (one folder each), then start Rusty Popper again.",
                    v.tables.iter().map(|t| t.display().to_string()).collect::<Vec<_>>().join("; ")
                ),
                (None, None) => bail!("no tables to show"),
            }
        }
        let game_count = items.len();
        // Home first, always (made up if the database has no playlists).
        let home = || vec![db::Playlist { id: 0, name: "Home".into(), sql: None, logo: None, parent: None }];
        let mut playlists = match &db {
            Some(db) => db.playlists().ok().filter(|p| !p.is_empty()).unwrap_or_else(|| {
                log::warn!("Couldn't read playlists; showing every game");
                home()
            }),
            None => home(),
        };
        // With Popper too, VPX 10.9's tables are a playlist on Home.
        let vpx_playlist = (db.is_some() && game_count > popper_games).then(|| {
            // Its media are named like Popper's own playlists' (POPMedia\Default\Wheel\pl_VPX 10.9.png...).
            playlists.push(db::Playlist { id: VPX_PLAYLIST_ID, name: VPX_PLAYLIST_NAME.into(), sql: None, logo: Some(VPX_PLAYLIST_LOGO.into()), parent: Some(playlists[0].id) });
            playlists.len() - 1
        });

        // Playlists ride on the wheel too: each with its Popper wheel and
        // videos, and each one's Go Back wheel (Popper's "goback" wheel
        // image over the playlist's own video).
        let default_files = files(&default_media);
        for (n, pl) in playlists.iter().enumerate().skip(1) {
            let logo = pl.logo.clone().unwrap_or_default();
            let wheel = if logo.is_empty() { None } else { find_wheel(&default_files, &default_media, &logo) };
            items.push(Item {
                table: None,
                title: pl.name.clone(),
                wheel_png: wheel.or_else(|| (Some(n) == vpx_playlist).then(vpx_wheel).flatten()),
                media_name: logo,
                media_dir: default_media.clone(),
                kind: Kind::Playlist(n),
                media_files: default_files.clone(),
            });
        }
        for (n, pl) in playlists.iter().enumerate().skip(1) {
            items.push(Item {
                table: None,
                title: "Go Back".into(),
                wheel_png: find_wheel(&default_files, &default_media, "goback"),
                media_name: pl.logo.clone().unwrap_or_else(|| "goback".into()),
                media_dir: default_media.clone(),
                kind: Kind::Back(n),
                media_files: default_files.clone(),
            });
        }

        let by_id: std::collections::HashMap<i64, usize> = items[..popper_games].iter().enumerate().filter_map(|(i, it)| Some((it.game_id()?, i))).collect();
        let mut views = Vec::with_capacity(playlists.len());
        for (n, pl) in playlists.iter().enumerate() {
            let games = match &db {
                _ if Some(n) == vpx_playlist => (popper_games..game_count).collect(),
                // VPX 10.9 alone: every table, A-Z.
                None => (0..game_count).collect(),
                Some(db) => match db.playlist_games(pl) {
                    Ok(ids) => ids.iter().filter_map(|id| by_id.get(id).copied()).collect(),
                    Err(e) => {
                        log::warn!("Playlist {:?}: {e:#}", pl.name);
                        Vec::new()
                    }
                },
            };
            views.push(view_for(n, games, &items, game_count, &playlists));
        }
        // A Home with nothing on it would leave an empty menu: every game, A-Z.
        if views[0].is_empty() {
            log::warn!("Popper's Home list ({:?}) has no games or playlists; showing every game", playlists[0].name);
            views[0] = (0..game_count).collect();
        }
        let functions = match (&db, &src.vpx) {
            (Some(db), _) => db.functions().unwrap_or_else(|e| {
                log::warn!("Couldn't read Popper's key and button setup: {e:#}");
                Vec::new()
            }),
            (None, Some(v)) => vpx_functions(&v.ini),
            (None, None) => Vec::new(),
        };
        Ok(Library {
            items,
            game_count,
            views,
            emulator_count: emus.len() + usize::from(src.vpx.is_some()),
            functions,
            menu_rotation: match (&db, &src.vpx) {
                (Some(db), _) => db.menu_rotation().ok(),
                (None, Some(v)) => vpx::menu_rotation(&v.ini),
                (None, None) => None,
            },
            global_scripts: db.as_ref().map(|db| db.global_scripts()).unwrap_or_default(),
            playlists,
        })
    }

    /// Item indices for playlist `n` (0, or anything out of range, = Home).
    pub fn view(&self, n: usize) -> &[usize] {
        self.views.get(n).unwrap_or(&self.views[0])
    }

    pub fn playlist_name(&self, n: usize) -> &str {
        &self.playlists.get(n).unwrap_or(&self.playlists[0]).name
    }

    /// The playlist playlist `n` sits in (Home for one whose parent is gone).
    pub fn parent_of(&self, n: usize) -> usize {
        let up = self.playlists.get(n).and_then(|pl| pl.parent);
        up.and_then(|id| self.playlists.iter().position(|p| p.id == id)).unwrap_or(0)
    }

    /// Where the wheel starts when playlist `n` is opened: on its first game,
    /// as in Popper, or with no games on its first playlist (never on Go Back).
    pub fn entry_pos(&self, n: usize) -> usize {
        let view = self.view(n);
        view.iter().position(|&i| !matches!(self.items[i].kind, Kind::Back(_))).unwrap_or(0)
    }

    /// What differs from an earlier snapshot, in words for the log, e.g.
    /// "playlist contents changed (Most Played)" or "2 games added".
    pub fn changes_since(&self, old: &Library) -> String {
        let ids = |l: &Library| l.items[..l.game_count].iter().filter_map(Item::game_id).collect::<std::collections::HashSet<_>>();
        let (was, now) = (ids(old), ids(self));
        let (added, removed) = (now.difference(&was).count(), was.difference(&now).count());
        let games = |n: usize| if n == 1 { "1 game".to_string() } else { format!("{n} games") };
        let mut parts = Vec::new();
        if added > 0 {
            parts.push(format!("{} added", games(added)));
        }
        if removed > 0 {
            parts.push(format!("{} removed", games(removed)));
        }
        if added == 0 && removed == 0 && old.items[..old.game_count] != self.items[..self.game_count] {
            parts.push("game details changed".into());
        }
        if old.playlists != self.playlists {
            parts.push(format!("playlists edited (now {})", self.playlists.len().saturating_sub(1)));
        } else if old.items == self.items {
            // Same entries, so view indices compare like for like.
            let names: Vec<&str> = (0..self.views.len()).filter(|&n| old.views.get(n) != self.views.get(n)).map(|n| self.playlist_name(n)).collect();
            if !names.is_empty() {
                parts.push(format!("playlist contents changed ({})", names.join(", ")));
            }
        }
        if old.functions != self.functions {
            parts.push("button setup changed".into());
        }
        if parts.is_empty() {
            parts.push("settings changed".into());
        }
        parts.join(", ")
    }
}

/// Group a title by its first letter; digits and symbols share '#'.
pub fn letter_of(title: &str) -> char {
    match title.trim_start().chars().next().map(base_letter) {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase(),
        _ => '#',
    }
}

/// An accented Latin letter's plain letter (É → E), so "Éclipse" sits in E.
fn base_letter(c: char) -> char {
    const FOLD: &[(&str, char)] = &[
        ("ÀÁÂÃÄÅàáâãäåĀāĂăĄą", 'A'),
        ("ÇçĆćĈĉĊċČč", 'C'),
        ("ĎďĐđ", 'D'),
        ("ÈÉÊËèéêëĒēĔĕĖėĘęĚě", 'E'),
        ("ĜĝĞğĠġĢģ", 'G'),
        ("ĤĥĦħ", 'H'),
        ("ÌÍÎÏìíîïĨĩĪīĬĭĮįİı", 'I'),
        ("Ĵĵ", 'J'),
        ("Ķķ", 'K'),
        ("ĹĺĻļĽľĿŀŁł", 'L'),
        ("ÑñŃńŅņŇň", 'N'),
        ("ÒÓÔÕÖØòóôõöøŌōŎŏŐő", 'O'),
        ("ŔŕŖŗŘř", 'R'),
        ("ŚśŜŝŞşŠšß", 'S'),
        ("ŢţŤťŦŧ", 'T'),
        ("ÙÚÛÜùúûüŨũŪūŬŭŮůŰűŲų", 'U'),
        ("Ŵŵ", 'W'),
        ("ÝýÿŶŷŸ", 'Y'),
        ("ŹźŻżŽž", 'Z'),
    ];
    if c.is_ascii() {
        return c;
    }
    FOLD.iter().find(|(set, _)| set.contains(c)).map_or(c, |(_, b)| *b)
}

/// Where a jump-by-letter lands: the first entry of the next (`dir` > 0) or
/// previous letter group, given each wheel position's group letter. Going
/// back from inside a group first goes to that group's start.
pub fn letter_jump(letters: &[char], cur: usize, dir: i64) -> usize {
    let n = letters.len();
    if n == 0 || cur >= n {
        return cur;
    }
    let here = letters[cur];
    let mut pos = cur;
    if dir > 0 {
        for _ in 0..n {
            pos = (pos + 1) % n;
            if letters[pos] != here {
                break;
            }
        }
    } else {
        // Step back into the previous group (or stay in this one), then to its start.
        if letters[(cur + n - 1) % n] != here {
            pos = (pos + n - 1) % n;
        }
        let target = letters[pos];
        for _ in 0..n {
            let prev = (pos + n - 1) % n;
            if letters[prev] != target || prev == cur {
                break;
            }
            pos = prev;
        }
    }
    pos
}

/// Whether a view's games are in alphabetical order (item indices ascend,
/// since items are sorted by title). Jumping by letter only makes sense then;
/// a hand-ordered playlist pages instead.
pub fn is_alphabetical(view: &[usize], game_count: usize) -> bool {
    let games: Vec<usize> = view.iter().copied().filter(|&i| i < game_count).collect();
    games.windows(2).all(|w| w[0] < w[1])
}

/// The shortest way round a wheel of `n` entries from `from` to `to`, in steps.
pub fn shortest_steps(from: usize, to: usize, n: usize) -> i64 {
    let n = n as i64;
    let mut d = to as i64 - from as i64;
    if d > n / 2 {
        d -= n;
    } else if d < -(n / 2) {
        d += n;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exe_popper_starts_says_which_vpx_a_table_is_for() {
        // Popper's own script for VPX, as a cabinet has it.
        let script = "@echo off\r\nSTART \"\" \"[STARTDIR]Launch\\VPXSTARTER.exe\" 30 10 60 \"Visual Pinball Player\" 2\r\ncd /d \"[DIREMU]\"\r\n@REM\twas VPinballX107.exe\r\nSET VPXEXE=VPinballX64.exe\r\nif NOT \"[ALTEXE]\"==\"\" (SET VPXEXE=[ALTEXE] )\r\nSTART /min \"\" %VPXEXE% -minimized -play \"[GAMEFULLNAME]\"";
        let emu = |script: &str| Emulator {
            id: 1,
            name: "VPX".into(),
            media_dir: None,
            games_dir: Some("tables".into()),
            roms_dir: None,
            launch_dir: Some("vpx".into()),
            launch_script: script.into(),
            post_script: String::new(),
            keep_displays: Vec::new(),
            process_name: None,
        };
        let names = |script: &str, alt: Option<&str>| vpx_exes(&emu(script), alt).iter().map(|p| p.display().to_string().replace('\\', "/")).collect::<Vec<_>>();
        assert_eq!(names(script, None), ["vpx/vpinballx64.exe"]);
        assert_eq!(names(script, Some("VPinballX106")), ["vpx/VPinballX106.exe"]);
        assert!(names(script, Some("Future Pinball.exe")).is_empty());
        assert_eq!(names("start /min vpinballx.exe -play x", Some("other")), ["vpx/vpinballx.exe"]);
        assert_eq!(names("\"[DIREMU]\\VPinballX.exe\" -play x & \"C:/V P/VPinballX_GL.exe\"", None), ["vpx/vpinballx.exe", "c:/v p/vpinballx_gl.exe"]);

        let game = |file: &str| Game {
            id: 1,
            emu_id: 1,
            name: String::new(),
            display: String::new(),
            file_name: file.into(),
            manufacturer: None,
            year: None,
            players: None,
            rom: None,
            alt_exe: None,
            custom: Default::default(),
            alt_mode: None,
            tags: Vec::new(),
            rating: 0,
        };
        let table = |script: &str, file: &str, version: &str| popper_table(&emu(script), &game(file), &mut |exe| if exe.ends_with("vpinballx_gl.exe") { Some("10.8.0.1".into()) } else { Some(version.to_string()).filter(|v| !v.is_empty()) });
        assert_eq!(table(script, "A.vpx", "10.8.0.2058"), Some(TableFile { path: Path::new("tables").join("A.vpx"), format: Format::V10_8, scripts: Some(Path::new("vpx").join("scripts")) }));
        assert_eq!(table(script, "A.vpx", "10.9.0.7447").map(|t| t.format), Some(Format::V10_9));
        // Older, unknown, not a .vpx, or a script with two versions to pick from.
        assert!(table(script, "A.vpx", "10.7.4.0").is_none() && table(script, "A.vpx", "10.8.1.5436").is_none() && table(script, "A.vpx", "").is_none() && table(script, "A.vpt", "10.8.0.1").is_none());
        let both = "if x (vpinballx.exe) else (vpinballx_gl.exe)";
        assert!(table(both, "A.vpx", "10.9.0.1").is_none() && table(both, "A.vpx", "10.8.0.1").is_some());
    }

    #[test]
    fn vpx_109_alone_is_one_a_to_z_wheel() {
        let root = std::env::temp_dir().join(format!("rp-vpx-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for t in ["Zed (Bally 1980)", "Alpha (Gottlieb 1975)"] {
            std::fs::create_dir_all(root.join(t).join("medias")).unwrap();
            std::fs::write(root.join(t).join(format!("{t}.vpx")), b"x").unwrap();
        }
        std::fs::write(root.join("Zed (Bally 1980)").join("medias").join("(Backglass) Zed (Bally 1980).mp4"), b"x").unwrap();
        let ini = vpx::Ini::parse("[Input]\nMapping.LeftFlipper=Key;225 | SDLJoy_1;0\nMapping.Start=SDLJoy_1;7\nMapping.ExitGame=SDLJoy_1;9\nMapping.Tilt=Key;23\n");
        let v = Vpx { root: root.clone(), exe: root.join("VPinballX_BGFX64.exe"), ini, ini_path: None, tables: vec![root.clone()] };
        let lib = Library::load(&Source { popper: None, vpx: Some(Arc::new(v)) }).unwrap();
        let titles: Vec<&str> = lib.view(0).iter().map(|&i| lib.items[i].title.as_str()).collect();
        assert_eq!(titles, ["Alpha", "Zed"]);
        assert_eq!((lib.playlists.len(), lib.game_count), (1, 2));
        let zed = &lib.items[lib.view(0)[1]];
        assert_eq!(zed.media(Slot::BackGlass), Some(root.join("Zed (Bally 1980)").join("medias").join("(Backglass) Zed (Bally 1980).mp4")));
        assert_eq!(zed.media(Slot::PlayField), None);
        let Kind::Game { game, emu } = &zed.kind else { panic!() };
        assert!(game.id < 0 && emu.launch_script.contains("-Play \"[GAMEFULLNAME]\""));
        assert_eq!((game.manufacturer.as_deref(), game.year), (Some("Bally"), Some(1980)));
        let f: Vec<(&str, Option<i64>)> = lib.functions.iter().map(|f| (f.name.as_str(), f.joy_button)).collect();
        assert_eq!(f, [("System Menu", Some(9)), ("Game Prior", None), ("Game Prior", Some(0)), ("Game Start", Some(7))]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn letters_group_digits_and_symbols() {
        assert_eq!(["attack", " Zed", "24", "'Round", ""].map(letter_of), ['A', 'Z', '#', '#', '#']);
        assert_eq!(["Éclipse", "über", "Ørsted", "Ж"].map(letter_of), ['E', 'U', 'O', '#']);
    }

    #[test]
    fn letter_jump_moves_between_group_starts() {
        //                         0    1    2    3    4    5    6
        let l: Vec<char> = "#AABBC*".chars().collect();
        assert_eq!(letter_jump(&l, 1, 1), 3); // A -> first B
        assert_eq!(letter_jump(&l, 2, 1), 3);
        assert_eq!(letter_jump(&l, 6, 1), 0); // wraps
        assert_eq!(letter_jump(&l, 4, -1), 3); // inside B -> start of B
        assert_eq!(letter_jump(&l, 3, -1), 1); // start of B -> start of A
        assert_eq!(letter_jump(&l, 0, -1), 6); // wraps back
        let one: Vec<char> = "AAA".chars().collect();
        assert_eq!(letter_jump(&one, 1, 1), 1);
        assert_eq!(letter_jump(&[], 0, 1), 0);
    }

    #[test]
    fn playlists_show_as_in_popper() {
        // Two games-to-be (stood in for by Back(9) items: view_for only looks
        // at kinds past game_count), then the playlists' wheels, then their
        // Go Back wheels. Home (0), two playlists in it, one inside the
        // second, and one inside that.
        let item = |k| Item { title: String::new(), media_name: String::new(), media_dir: PathBuf::new(), wheel_png: None, kind: k, table: None, media_files: MediaFiles::default() };
        let mut items: Vec<Item> = vec![item(Kind::Back(9)), item(Kind::Back(9))];
        items.extend((1..=4).map(|n| item(Kind::Playlist(n)))); // 2..=5
        items.extend((1..=4).map(|n| item(Kind::Back(n)))); // 6..=9
        let pl = |id: i64, parent: Option<i64>| db::Playlist { id, name: id.to_string(), sql: None, logo: None, parent };
        let pls = [pl(0, None), pl(10, Some(0)), pl(20, Some(0)), pl(30, Some(20)), pl(40, Some(30))];
        // Home: its games, then (where the circle wraps) its playlists. No Go Back.
        assert_eq!(view_for(0, vec![0, 1], &items, 2, &pls), [0, 1, 2, 3]);
        // Inside a playlist: its games, then its Go Back, then its own
        // playlists (never Home's others): Popper's Go Back, playlists, games.
        assert_eq!(view_for(2, vec![1, 0], &items, 2, &pls), [1, 0, 7, 4]);
        assert_eq!(view_for(1, vec![], &items, 2, &pls), [6]);
        // A playlist holding only playlists.
        assert_eq!(view_for(2, vec![], &items, 2, &pls), [7, 4]);
        assert_eq!(view_for(4, vec![0], &items, 2, &pls), [0, 9]);
    }

    #[test]
    fn change_log_names_what_changed() {
        let item = |k| Item { title: String::new(), media_name: String::new(), media_dir: PathBuf::new(), wheel_png: None, kind: k, table: None, media_files: MediaFiles::default() };
        let pl = |id: i64, name: &str| db::Playlist { id, name: name.into(), sql: None, logo: None, parent: Some(0) };
        let lib = || Library {
            items: (0..3).map(|n| item(Kind::Playlist(n))).collect(),
            game_count: 0,
            playlists: vec![pl(0, "Home"), pl(1, "Favorites"), pl(2, "Most Played")],
            views: vec![vec![1, 2], vec![0, 2], vec![0, 1]],
            emulator_count: 1,
            functions: Vec::new(),
            menu_rotation: None,
            global_scripts: Default::default(),
        };
        let old = lib();
        let mut new = lib();
        new.views[2] = vec![1, 0];
        assert_eq!(new.changes_since(&old), "playlist contents changed (Most Played)");
        let mut new = lib();
        new.playlists.pop();
        assert_eq!(new.changes_since(&old), "playlists edited (now 1)");
        let mut new = lib();
        new.menu_rotation = Some(90);
        assert_eq!(new.changes_since(&old), "settings changed");
    }

    #[test]
    fn playlists_open_on_a_game_and_go_back_up() {
        let item = |k| Item { title: String::new(), media_name: String::new(), media_dir: PathBuf::new(), wheel_png: None, kind: k, table: None, media_files: MediaFiles::default() };
        let pl = |id: i64, parent: Option<i64>| db::Playlist { id, name: id.to_string(), sql: None, logo: None, parent };
        // Item 0 a game; 1, 2 playlists 1 and 2; 3, 4 their Go Back wheels.
        let lib = Library {
            items: vec![item(Kind::Playlist(9)), item(Kind::Playlist(1)), item(Kind::Playlist(2)), item(Kind::Back(1)), item(Kind::Back(2))],
            game_count: 1,
            playlists: vec![pl(0, None), pl(10, Some(0)), pl(20, Some(10)), pl(30, Some(77))],
            views: vec![vec![0, 1], vec![3, 2], vec![0, 4]],
            emulator_count: 1,
            functions: Vec::new(),
            menu_rotation: None,
            global_scripts: Default::default(),
        };
        // No games: on the first playlist, not Go Back. With games: the first.
        assert_eq!((lib.entry_pos(0), lib.entry_pos(1), lib.entry_pos(2)), (0, 1, 0));
        assert_eq!((lib.parent_of(1), lib.parent_of(2), lib.parent_of(0)), (0, 1, 0));
        // A parent that's gone: Home.
        assert_eq!(lib.parent_of(3), 0);
    }

    #[test]
    fn alphabetical_views_are_recognised() {
        assert!(is_alphabetical(&[0, 2, 5, 9, 8], 8)); // 9 and 8 are playlist entries
        assert!(!is_alphabetical(&[4, 1, 6, 9], 8));
        assert!(is_alphabetical(&[9], 8));
    }

    #[test]
    fn shortest_way_round() {
        assert_eq!(shortest_steps(1, 3, 10), 2);
        assert_eq!(shortest_steps(1, 9, 10), -2);
        assert_eq!(shortest_steps(9, 0, 10), 1);
        assert_eq!(shortest_steps(0, 5, 10), 5);
    }
}
