//! Everything read from Popper's database, ready for the wheel: the games
//! with their media folders, the playlists, and each playlist's wheel order.
//!
//! A `Library` is a snapshot. It is loaded at startup and again whenever the
//! database file changes (new tables, edited playlists), on a worker thread.

use crate::wheel;
use anyhow::{bail, Result};
use rp_config::{self as config, Slot};
use rp_db::{self as db, Emulator, Game};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The media folders the menu looks in, listed once per emulator when the
/// database is read: its screens, the info / help cards, game audio, wheels.
const INDEXED: &[&str] = &["Topper", "DMD", "BackGlass", "PlayField", "Menu", "GameInfo", "GameHelp", "Audio", "Wheel"];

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
    pub fn media(&self, slot: Slot) -> Option<PathBuf> {
        if self.media_name.is_empty() {
            return None;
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
            it.media_files = MediaFiles::default();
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

    /// Reads a consistent snapshot of `<popper>\PUPDatabase.db`.
    pub fn load(popper: &Path) -> Result<Library> {
        let db = db::PopperDb::open_copy(&popper.join("PUPDatabase.db"))?;
        let emus = db.emulators()?;
        let media_dir_of = |emu: &Emulator| emu.media_dir.clone().unwrap_or_else(|| popper.join("POPMedia").join(&emu.name));
        let default_media = popper.join("POPMedia").join("Default");
        // Each media folder is listed once, all emulators' at the same time.
        let mut dirs: Vec<PathBuf> = emus.iter().map(media_dir_of).chain([default_media.clone()]).collect();
        dirs.sort();
        dirs.dedup();
        let indexes: Vec<(PathBuf, Option<Arc<config::MediaIndex>>)> = std::thread::scope(|s| {
            let reading: Vec<_> = dirs
                .iter()
                .map(|d| (d, std::thread::Builder::new().name("media-list".into()).spawn_scoped(s, move || config::MediaIndex::read(d, INDEXED))))
                .collect();
            reading
                .into_iter()
                .map(|(d, h)| {
                    let ix = match h {
                        // A listing that panicked leaves the lookups to the disk.
                        Ok(h) => h.join().ok(),
                        Err(_) => Some(config::MediaIndex::read(d, INDEXED)),
                    };
                    (d.clone(), ix.map(Arc::new))
                })
                .collect()
        });
        let files = |dir: &Path| MediaFiles { index: indexes.iter().find(|(d, _)| d == dir).and_then(|(_, ix)| ix.clone()), ..MediaFiles::default() };
        let mut items: Vec<Item> = db
            .games()?
            .into_iter()
            .filter_map(|game| {
                let emu = emus.iter().find(|e| e.id == game.emu_id)?; // hidden emulators drop out
                let media_dir = media_dir_of(emu);
                let media_files = files(&media_dir);
                Some(Item {
                    title: game.display.clone(),
                    media_name: game.name.clone(),
                    wheel_png: find_wheel(&media_files, &media_dir, &game.name),
                    media_dir,
                    kind: Kind::Game { game: Box::new(game), emu: Box::new(emu.clone()) },
                    media_files,
                })
            })
            .collect();
        if items.is_empty() {
            bail!("PinUP Popper has no visible games yet. Add your tables in PinUP Popper Setup first, then start Rusty Popper again.");
        }
        let game_count = items.len();
        // Home first, always (made up if the database has no playlists).
        let playlists = db.playlists().ok().filter(|p| !p.is_empty()).unwrap_or_else(|| {
            log::warn!("Couldn't read playlists; showing every game");
            vec![db::Playlist { id: 0, name: "Home".into(), sql: None, logo: None, parent: None }]
        });

        // Playlists ride on the wheel too: each with its Popper wheel and
        // videos, and each one's Go Back wheel (Popper's "goback" wheel
        // image over the playlist's own video).
        let default_files = files(&default_media);
        for (n, pl) in playlists.iter().enumerate().skip(1) {
            let logo = pl.logo.clone().unwrap_or_default();
            items.push(Item {
                title: pl.name.clone(),
                wheel_png: if logo.is_empty() { None } else { find_wheel(&default_files, &default_media, &logo) },
                media_name: logo,
                media_dir: default_media.clone(),
                kind: Kind::Playlist(n),
                media_files: default_files.clone(),
            });
        }
        for (n, pl) in playlists.iter().enumerate().skip(1) {
            items.push(Item {
                title: "Go Back".into(),
                wheel_png: find_wheel(&default_files, &default_media, "goback"),
                media_name: pl.logo.clone().unwrap_or_else(|| "goback".into()),
                media_dir: default_media.clone(),
                kind: Kind::Back(n),
                media_files: default_files.clone(),
            });
        }

        let by_id: std::collections::HashMap<i64, usize> = items[..game_count].iter().enumerate().filter_map(|(i, it)| Some((it.game_id()?, i))).collect();
        let mut views = Vec::with_capacity(playlists.len());
        for (n, pl) in playlists.iter().enumerate() {
            let games = match db.playlist_games(pl) {
                Ok(ids) => ids.iter().filter_map(|id| by_id.get(id).copied()).collect(),
                Err(e) => {
                    log::warn!("Playlist {:?}: {e:#}", pl.name);
                    Vec::new()
                }
            };
            views.push(view_for(n, games, &items, game_count, &playlists));
        }
        // A Home with nothing on it would leave an empty menu: every game, A-Z.
        if views[0].is_empty() {
            log::warn!("Popper's Home list ({:?}) has no games or playlists; showing every game", playlists[0].name);
            views[0] = (0..game_count).collect();
        }
        Ok(Library {
            items,
            game_count,
            views,
            emulator_count: emus.len(),
            functions: db.functions().unwrap_or_else(|e| {
                log::warn!("Couldn't read Popper's key and button setup: {e:#}");
                Vec::new()
            }),
            menu_rotation: db.menu_rotation().ok(),
            global_scripts: db.global_scripts(),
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
        let item = |k| Item { title: String::new(), media_name: String::new(), media_dir: PathBuf::new(), wheel_png: None, kind: k, media_files: MediaFiles::default() };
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
        let item = |k| Item { title: String::new(), media_name: String::new(), media_dir: PathBuf::new(), wheel_png: None, kind: k, media_files: MediaFiles::default() };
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
        let item = |k| Item { title: String::new(), media_name: String::new(), media_dir: PathBuf::new(), wheel_png: None, kind: k, media_files: MediaFiles::default() };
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
