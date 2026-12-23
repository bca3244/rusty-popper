//! Visual Pinball X 10.9 on its own (no Popper): its settings file
//! (`VPinballX.ini`), the table folders it scans, each table's media and
//! metadata as VPX's docs/FileLayout.md lays them out, and its button setup.
//!
//! ```text
//! <table folder>\Creature (Bally 1992)\
//!     Creature (Bally 1992).vpx
//!     Creature (Bally 1992).info          JSON: Info.Title / Manufacturer / Year, User.Rating / Tags
//!     medias\(Wheel) Creature (Bally 1992).png
//!     medias\(Playfield) Creature (Bally 1992).mp4   ... (Backglass), (FullDMD), (Audio) ...
//! ```
//!
//! Companion files are named after the table file, else after its folder.
//! A table may also be a VPZ pack (10.9 Beta 2): a `.vpz` zip file, or a
//! folder holding `manifest.json` and `table.json` (named `.vpz` or not).
//! Its companion files sit beside it, as a `.vpx` file's do.

use crate::{decode_ini, parse_ini, rotation_degrees, Screen, Slot};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The VPX settings file, sections and keys matched in any case.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Ini {
    sections: HashMap<String, HashMap<String, String>>,
}

impl Ini {
    pub fn read(path: &Path) -> Result<Ini> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        Ok(Ini::parse(&decode_ini(&bytes)))
    }

    pub fn parse(text: &str) -> Ini {
        Ini { sections: parse_ini(text) }
    }

    /// A value, `None` when missing or empty (VPX then uses its default).
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        let v = self.sections.get(&section.to_ascii_uppercase())?.get(&key.to_ascii_lowercase())?.as_str();
        (!v.is_empty()).then_some(v)
    }

    /// A section's keys that have a value, in lower case.
    pub fn keys(&self, section: &str) -> impl Iterator<Item = &str> {
        self.sections.get(&section.to_ascii_uppercase()).into_iter().flatten().filter(|(_, v)| !v.is_empty()).map(|(k, _)| k.as_str())
    }

    fn num(&self, section: &str, key: &str) -> Option<f64> {
        self.get(section, key)?.parse().ok()
    }

    /// `[Frontend] TableFolders`: the folders VPX's own frontend scans.
    pub fn table_folders(&self) -> Vec<PathBuf> {
        self.get("Frontend", "TableFolders").map(split_folders).unwrap_or_default()
    }
}

/// A `;`-separated folder list (empty parts dropped).
pub fn split_folders(list: &str) -> Vec<PathBuf> {
    list.split(';').map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).collect()
}

/// Where VPX 10.9 keeps its settings: next to the exe for a portable
/// install, else `%APPDATA%\VPinballX\10.9\VPinballX.ini`.
pub fn ini_candidates(root: Option<&Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = root.map(|r| r.join("VPinballX.ini")).into_iter().collect();
    if let Some(app) = std::env::var_os("APPDATA") {
        out.push(Path::new(&app).join("VPinballX").join("10.9").join("VPinballX.ini"));
    }
    out
}

/// VPX 10.8's settings: next to the exe, or `%APPDATA%\VPinballX\VPinballX.ini`.
/// An old one can be left at either place; VPX writes the one it uses each
/// time it closes, so that's the newest.
pub fn ini_v10_8(root: &Path) -> Option<PathBuf> {
    let app = std::env::var_os("APPDATA").map(|app| Path::new(&app).join("VPinballX"));
    newest([Some(root.to_path_buf()), app].into_iter().flatten().map(|d| d.join("VPinballX.ini")))
}

fn newest(files: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    files.filter_map(|p| Some((std::fs::metadata(&p).ok().filter(|m| m.is_file())?.modified().ok()?, p))).max_by_key(|(t, _)| *t).map(|(_, p)| p)
}

/// What a button or key is bound to in VPX's `[Input]` section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bind {
    /// An SDL scancode (USB HID usage, e.g. 225 = left Shift).
    Key(u32),
    /// A joystick button, 0-based.
    Joy(u32),
}

/// `[Input] Mapping.<Action> = Key;225 | SDLJoy_<guid>_1;0 | ...`: each
/// action (lower case, e.g. "leftflipper") with its keys and buttons.
/// Axes, hats (element ids from 256) and the mouse are left out.
pub fn input_mappings(ini: &Ini) -> Vec<(String, Vec<Bind>)> {
    let Some(sec) = ini.sections.get("INPUT") else { return Vec::new() };
    let mut out: Vec<(String, Vec<Bind>)> = sec
        .iter()
        .filter_map(|(k, v)| {
            let action = k.strip_prefix("mapping.")?;
            if action.contains('.') {
                return None; // Nudge0.AccX, Plunger0.Position...
            }
            let binds: Vec<Bind> = v
                .split('|')
                .filter_map(|part| {
                    let mut f = part.trim().split(';');
                    let (dev, id) = (f.next()?.trim(), f.next()?.trim().parse::<u32>().ok()?);
                    if dev.eq_ignore_ascii_case("Key") {
                        Some(Bind::Key(id))
                    } else if dev.to_ascii_lowercase().starts_with("sdljoy") && id < 32 {
                        Some(Bind::Joy(id))
                    } else {
                        None
                    }
                })
                .collect();
            (!binds.is_empty()).then(|| (action.to_string(), binds))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The screens VPX itself drives (playfield, backglass, score view, topper),
/// as Popper screen slots: the score view plays the FullDMD media.
pub fn screens(ini: &Ini) -> Vec<Screen> {
    let mut out = Vec::new();
    for (section, prefix, slot) in [("Player", "Playfield", Slot::PlayField), ("Backglass", "Backglass", Slot::BackGlass), ("ScoreView", "ScoreView", Slot::FullDmd), ("Topper", "Topper", Slot::Topper)] {
        let key = |k: &str| format!("{prefix}{k}");
        if slot != Slot::PlayField && ini.num(section, &key("Output")).unwrap_or(0.0) == 0.0 {
            continue;
        }
        let num = |k: &str| ini.num(section, &key(k));
        let at = ini.get(section, &key("Display")).and_then(display_origin);
        let full = num("FullScreen").map_or(slot == Slot::PlayField, |v| v != 0.0);
        let (w, h) = if full { (num("FSWidth").or(num("Width")), num("FSHeight").or(num("Height"))) } else { (num("Width"), num("Height")) };
        let (Some(w), Some(h)) = (w, h) else { continue };
        let (dx, dy) = at.unwrap_or((0, 0));
        let (x, y) = if full { (dx, dy) } else { (dx + num("WndX").unwrap_or(0.0) as i32, dy + num("WndY").unwrap_or(0.0) as i32) };
        if w < 1.0 || h < 1.0 || w > 16000.0 || h > 16000.0 || (at.is_none() && slot != Slot::PlayField && full) {
            continue;
        }
        out.push(Screen { slot, x, y, width: w as i32, height: h as i32, rotation: rotation_degrees(num("Rotation").unwrap_or(0.0) as i32), volume: 100, off: false });
    }
    out
}

/// Which way the menu turns on the playfield when VPX 10.9 runs on its own:
/// a cabinet (`[Player] BGSet` = 1) with a landscape playfield screen is a
/// TV lying in the cabinet, read from the long side as Popper's usual
/// ThumbRotate 270; anything else upright.
pub fn menu_rotation(ini: &Ini) -> Option<i32> {
    let pf = screens(ini).into_iter().find(|s| s.slot == Slot::PlayField)?;
    let cabinet = ini.num("Player", "BGSet").is_some_and(|v| v == 1.0);
    Some(if cabinet && pf.width > pf.height { 270 } else { 0 })
}

/// The desktop position in a display name such as `LG TV SSCR2 [3840, 0]`.
fn display_origin(name: &str) -> Option<(i32, i32)> {
    let inner = name.rsplit_once('[')?.1.split_once(']')?.0;
    let (x, y) = inner.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Where VPX 10.9 writes `vpinball.log`: beside its settings file.
pub fn log_path(ini_path: Option<&Path>, root: &Path) -> PathBuf {
    let dir = ini_path.and_then(Path::parent).map(Path::to_path_buf).or_else(|| ini_candidates(None).pop().and_then(|p| p.parent().map(Path::to_path_buf))).unwrap_or_else(|| root.to_path_buf());
    dir.join("vpinball.log")
}

/// Errors VPX logs at every start that say nothing about the table (a
/// script library some tables look for and few installs have).
const ROUTINE_ERRORS: &[&str] = &["Unable to load file:"];

/// Why a table stopped, from `vpinball.log`'s lines (`2026-12-09 16:52:12.378
/// ERROR [Main] [Func@468] message`) logged at or after `since` (local time,
/// `YYYY-MM-DD HH:MM:SS`): its last script error, else its last other
/// error (unless `script_only`). `None` when it logged none.
pub fn log_failure(log: &str, since: &str, script_only: bool) -> Option<String> {
    let mut script = None;
    let mut other = None;
    for line in log.lines() {
        let Some(stamp) = line.get(..19) else { continue };
        if stamp < since || !stamp.as_bytes()[..4].iter().all(u8::is_ascii_digit) {
            continue;
        }
        let rest = line.get(19..).unwrap_or("").trim_start_matches(|c: char| c.is_ascii_digit() || c == '.').trim_start();
        let Some(rest) = rest.strip_prefix("ERROR") else { continue };
        // Past "[thread] [Func@line] ".
        let msg = rest.splitn(3, "] ").nth(2).unwrap_or(rest).trim();
        if msg.is_empty() || ROUTINE_ERRORS.iter().any(|r| msg.contains(r)) {
            continue;
        }
        if rest.contains("ScriptError") {
            script = Some(msg);
        } else {
            other = Some(msg);
        }
    }
    let msg = if script_only { script? } else { script.or(other)? };
    let mut out: String = msg.chars().take(120).collect();
    if out.len() < msg.len() {
        out.push('…');
    }
    Some(out)
}

/// The end of `vpinball.log` (its last 512 KB), where a table that just
/// stopped wrote why.
pub fn read_log_tail(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    const TAIL: u64 = 512 * 1024;
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// A table's `medias` folder, listed once.
#[derive(Debug, Clone, Default)]
pub struct TableMedia {
    dir: PathBuf,
    /// Names the files may carry, in order: the table file's, its folder's.
    names: Vec<String>,
    /// Lower-case file name → as on disk.
    files: HashMap<String, String>,
}

impl TableMedia {
    pub fn read(table: &Path) -> TableMedia {
        let folder = table.parent().unwrap_or(Path::new(""));
        let dir = folder.join("medias");
        let stem = table_stem(table);
        let mut names: Vec<String> = [Some(stem.as_str()).filter(|s| !s.is_empty()), folder.file_name().and_then(|n| n.to_str())].into_iter().flatten().map(str::to_lowercase).collect();
        names.dedup();
        let files = std::fs::read_dir(&dir)
            .map(|list| {
                list.flatten()
                    .filter(|e| e.path().is_file())
                    .map(|e| {
                        let n = e.file_name().to_string_lossy().into_owned();
                        (n.to_lowercase(), n)
                    })
                    .collect()
            })
            .unwrap_or_default();
        TableMedia { dir, names, files }
    }

    /// `(<kind>) <name>.<ext>` for the first kind, name and extension found.
    pub fn find(&self, kinds: &[&str], exts: &[&str]) -> Option<PathBuf> {
        for kind in kinds {
            for name in &self.names {
                for ext in exts {
                    if let Some(f) = self.files.get(&format!("({}) {name}.{ext}", kind.to_lowercase())) {
                        return Some(self.dir.join(f));
                    }
                }
            }
        }
        None
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// The media types (FileLayout.md) shown on each Popper screen slot.
pub fn media_kinds(slot: Slot) -> &'static [&'static str] {
    match slot {
        Slot::Topper => &["Topper"],
        Slot::Dmd => &["DMD", "RealDMD", "RealColorDMD"],
        Slot::BackGlass => &["Backglass"],
        Slot::PlayField => &["Playfield"],
        Slot::Music => &["Audio"],
        // VPX 10.9's name for its score view, else Popper's.
        Slot::FullDmd => &["ScoreView", "FullDMD"],
        Slot::GameSelect => &[],
        Slot::Loading => &["Loading"],
        Slot::Other2 => &["Other"],
        Slot::GameInfo => &["GameInfo"],
        Slot::GameHelp => &["GameHelp"],
    }
}

/// One table found in the table folders.
#[derive(Debug, Clone)]
pub struct Table {
    pub path: PathBuf,
    pub title: String,
    pub manufacturer: Option<String>,
    pub year: Option<i64>,
    /// 0-5 stars.
    pub rating: u8,
    pub tags: Vec<String>,
    pub media: TableMedia,
}

impl PartialEq for Table {
    fn eq(&self, o: &Self) -> bool {
        (&self.path, &self.title, &self.manufacturer, self.year, self.rating, &self.tags) == (&o.path, &o.title, &o.manufacturer, o.year, o.rating, &o.tags)
    }
}

/// Folders that belong to a table (FileLayout.md), never holding tables.
const COMPANION_DIRS: &[&str] = &["medias", "pinmame", "altsound", "pupvideos", "serum", "vni", "music", "user", "cache", "scripts"];
const MAX_DEPTH: usize = 6;

/// Every table (`.vpx`, `.vpz` or folder pack) under `folders`, A-Z by
/// title (case-insensitive, leading "The", "A" or "An" set aside).
pub fn scan_tables(folders: &[PathBuf]) -> Vec<Table> {
    let mut files = Vec::new();
    for f in folders {
        walk(f, 0, &mut files);
    }
    let mut seen = std::collections::HashSet::new();
    files.retain(|p: &PathBuf| seen.insert(p.to_string_lossy().to_lowercase()));
    let mut tables: Vec<Table> = files.into_iter().map(|p| read_table(&p)).collect();
    tables.sort_by_cached_key(|t| (sort_title(&t.title).to_lowercase(), t.path.to_string_lossy().to_lowercase()));
    tables
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let mut subdirs = Vec::new();
    for e in list.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_lowercase();
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() || (t.is_symlink() && path.is_dir()) {
            if name.starts_with('.') || COMPANION_DIRS.contains(&name.as_str()) || name.ends_with(".ultradmd") {
                continue;
            }
            if is_folder_pack(&path) {
                out.push(path);
            } else if depth < MAX_DEPTH {
                subdirs.push(path);
            }
        } else if name.ends_with(".vpx") || name.ends_with(".vpz") {
            out.push(path);
        }
    }
    for d in subdirs {
        walk(&d, depth + 1, out);
    }
}

/// A table's name, without its extension: a `.vpx` or `.vpz` file's, or a
/// folder pack's whole folder name (less `.vpz`): "Dr. Dude" stays whole.
pub fn table_stem(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("vpx" | "vpz") => name[..name.len() - 4].to_string(),
        _ => name,
    }
}

/// A VPZ folder pack: a folder holding a table as a pack's loose files.
pub fn is_folder_pack(dir: &Path) -> bool {
    dir.join("manifest.json").is_file() && dir.join("table.json").is_file()
}

/// A title sorted with its leading article set aside, as VPX 10.9's own
/// frontend can: "The Addams Family" sorts (and jumps by letter) as
/// "Addams Family".
pub fn sort_title(title: &str) -> &str {
    let t = title.trim_start();
    for article in ["the ", "a ", "an "] {
        if t.len() > article.len() && t.is_char_boundary(article.len()) && t[..article.len()].eq_ignore_ascii_case(article) {
            let rest = t[article.len()..].trim_start();
            if !rest.is_empty() {
                return rest;
            }
        }
    }
    t
}

fn read_table(path: &Path) -> Table {
    let stem = table_stem(path);
    let folder = path.parent().unwrap_or(Path::new(""));
    let info = [Some(folder.join(format!("{stem}.info"))), folder.file_name().map(|n| folder.join(format!("{}.info", n.to_string_lossy())))]
        .into_iter()
        .flatten()
        .find_map(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b)).ok())
        .unwrap_or_default();
    let text = |v: &serde_json::Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let (name, paren_maker, paren_year) = split_name(&stem);
    let year = info["Info"]["Year"].as_i64().or_else(|| info["Info"]["Year"].as_str().and_then(|y| y.trim().parse().ok())).or(paren_year);
    let rating = info["User"]["Rating"].as_f64().unwrap_or(0.0);
    Table {
        title: text(&info["Info"]["Title"]).unwrap_or(name),
        manufacturer: text(&info["Info"]["Manufacturer"]).or(paren_maker),
        year,
        // VPX rates 0-10; Popper's stars are 1-5.
        rating: ((rating.clamp(0.0, 10.0) / 2.0).ceil()) as u8,
        tags: info["User"]["Tags"].as_array().map(|a| a.iter().filter_map(text).collect()).unwrap_or_default(),
        media: TableMedia::read(path),
        path: path.to_path_buf(),
    }
}

/// "Fish Tales (Williams 1992)" → ("Fish Tales", Williams, 1992).
fn split_name(stem: &str) -> (String, Option<String>, Option<i64>) {
    if let Some((name, rest)) = stem.rsplit_once('(') {
        if let Some(inner) = rest.strip_suffix(')') {
            if let Some((maker, year)) = inner.trim().rsplit_once(' ') {
                if let Ok(y) = year.parse::<i64>() {
                    if (1930..2100).contains(&y) && !name.trim().is_empty() {
                        return (name.trim().to_string(), Some(maker.trim().to_string()).filter(|m| !m.is_empty()), Some(y));
                    }
                }
            }
        }
    }
    (stem.to_string(), None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "[Player]\nBGSet=1\nPlayfieldDisplay=LG TV SSCR2 [0, 0]\nPlayfieldFullScreen=1\nPlayfieldWndX=0\nPlayfieldWidth=3840\nPlayfieldHeight=2160\nPlayfieldFSWidth=3840\nPlayfieldFSHeight=2160\n\
[Backglass]\nBackglassOutput=1\nBackglassFullScreen=1\nBackglassFSWidth=1920\nBackglassFSHeight=1080\nBackglassDisplay=LS32B30 [5760, 0]\nBackglassRotation=0\n\
[ScoreView]\nScoreViewOutput=1\nScoreViewFullScreen=1\nScoreViewFSWidth=1920\nScoreViewFSHeight=1080\nScoreViewDisplay=HG556J02 [3840, 0]\n\
[Topper]\nTopperOutput=0\nTopperWidth=16384\n\
[Input]\nDevices=Key;SDLJoy_0300d4f7_1\nMapping.LeftFlipper = Key;225 | SDLJoy_0300d4f7_1;0\nMapping.ExitGame=Key;20 | Key;41 | SDLJoy_0300d4f7_1;9\n\
Mapping.UIPrev=\nMapping.Plunger0.Position=SDLJoy_0300d4f7_1;514;P;0;1;1\nMapping.LaunchBall=Key;40 | SDLJoy_0300d4f7_1;23\nMapping.Pov=SDLJoy_0300d4f7_1;256\n\
[Frontend]\nTableFolders=C:\\VPinballX_BGFX-10.9.0\\tables; D:\\More ;\n";

    #[test]
    fn reads_mappings_screens_and_folders() {
        let ini = Ini::parse(INI);
        let m = input_mappings(&ini);
        let names: Vec<&str> = m.iter().map(|(a, _)| a.as_str()).collect();
        assert_eq!(names, ["exitgame", "launchball", "leftflipper"]);
        assert_eq!(m[0].1, [Bind::Key(20), Bind::Key(41), Bind::Joy(9)]);
        assert_eq!(m[2].1, [Bind::Key(225), Bind::Joy(0)]);
        let s = screens(&ini);
        let rects: Vec<(Slot, i32, i32, i32, i32)> = s.iter().map(|s| (s.slot, s.x, s.y, s.width, s.height)).collect();
        assert_eq!(rects, [(Slot::PlayField, 0, 0, 3840, 2160), (Slot::BackGlass, 5760, 0, 1920, 1080), (Slot::FullDmd, 3840, 0, 1920, 1080)]);
        assert_eq!(menu_rotation(&ini), Some(270));
        assert_eq!(ini.table_folders(), [PathBuf::from(r"C:\VPinballX_BGFX-10.9.0\tables"), PathBuf::from(r"D:\More")]);
    }

    #[test]
    fn finds_why_a_table_stopped_in_the_log() {
        let log = "2026-12-03 10:13:45.092 ERROR [Main] [Player::OnScriptError@1812] Runtime error on line 1019, col 1: Description unavailable\n\
2026-12-09 16:52:12.378 ERROR [Main] [ScriptGlobalTable::GetTextFile@468] Unable to load file: ledcontrol.vbs\n\
2026-12-09 16:52:12.379 WARN  [Main] [VPApp::InitInstance::<lambda_1>::operator ()@340] hres=0x80004005 (E_FAIL)\n\
2026-12-09 16:52:13.000 ERROR [Main] [Player::OnScriptError@1812] Runtime error on line 52, col 3: Type mismatch: 'Controller'\n\
2026-12-09 16:52:14.000 ERROR [Main] [Renderer@1] Out of video memory\n\
2026-12-09 16:52:14.546 INFO  [DOF.EventQueue] [DOF:DOFPlugin::OnDOFLog@113] Failed: 117\n";
        assert_eq!(log_failure(log, "2026-12-09 16:52:00", false).as_deref(), Some("Runtime error on line 52, col 3: Type mismatch: 'Controller'"));
        assert_eq!(log_failure(log, "2026-12-09 16:52:14", false).as_deref(), Some("Out of video memory"));
        assert_eq!(log_failure(log, "2026-12-09 16:52:14", true), None);
        // Only the routine ones (and info lines) since then: nothing to say.
        assert_eq!(log_failure(&log.lines().take(3).collect::<Vec<_>>().join("\n"), "2026-12-09 16:52:00", false), None);
        assert_eq!(log_failure(log, "2026-12-10 00:00:00", false), None);
    }

    #[test]
    fn sorts_with_articles_set_aside() {
        assert_eq!(["The Addams Family", "the getaway", "A-Go-Go", "An Ode", "A ", "Theatre of Magic", " The  Bee"].map(sort_title), ["Addams Family", "getaway", "A-Go-Go", "Ode", "A ", "Theatre of Magic", "Bee"]);
    }

    #[test]
    fn finds_vpz_files_and_folder_packs() {
        let root = std::env::temp_dir().join(format!("rp-vpx-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let pack = root.join("Medieval (Williams 1997)").join("Medieval.vpz");
        for f in [&pack.join("parts"), &root.join("Zip Table").join("medias"), &root.join("Not A Pack")] {
            std::fs::create_dir_all(f).unwrap();
        }
        for f in [pack.join("manifest.json"), pack.join("table.json"), pack.join("parts").join("no.vpx"), root.join("Zip Table").join("The Zip.vpz"), root.join("Not A Pack").join("manifest.json")] {
            std::fs::write(f, b"{}").unwrap();
        }
        std::fs::write(root.join("Zip Table").join("medias").join("(ScoreView) The Zip.mp4"), b"x").unwrap();
        std::fs::write(root.join("Zip Table").join("medias").join("(FullDMD) The Zip.mp4"), b"x").unwrap();
        let dotted = root.join("Dr. Dude (Bally 1990)");
        std::fs::create_dir_all(dotted.join("medias")).unwrap();
        for f in [dotted.join("manifest.json"), dotted.join("table.json"), root.join("Dr. Dude (Bally 1990).info")] {
            std::fs::write(f, b"{}").unwrap();
        }
        let mut tables = scan_tables(std::slice::from_ref(&root));
        let dude = tables.remove(0);
        assert_eq!((dude.title.as_str(), dude.manufacturer.as_deref(), dude.year), ("Dr. Dude", Some("Bally"), Some(1990)));
        assert_eq!(table_stem(&Path::new("t").join("Some.Table v1.2.VPX")), "Some.Table v1.2");
        let found: Vec<(&str, &Path)> = tables.iter().map(|t| (t.title.as_str(), t.path.as_path())).collect();
        // A-Z with "The" set aside: Medieval, then The Zip.
        assert_eq!(found, [("Medieval", pack.as_path()), ("The Zip", root.join("Zip Table").join("The Zip.vpz").as_path())]);
        // The score view takes VPX's (ScoreView) before Popper's (FullDMD).
        assert_eq!(tables[1].media.find(media_kinds(Slot::FullDmd), crate::MEDIA_EXTS), Some(root.join("Zip Table").join("medias").join("(ScoreView) The Zip.mp4")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn splits_table_names() {
        assert_eq!(split_name("Fish Tales (Williams 1992)"), ("Fish Tales".into(), Some("Williams".into()), Some(1992)));
        assert_eq!(split_name("AC-DC (LUCI Premium) (Stern 2013)").2, Some(2013));
        assert_eq!(split_name("Odd (Name)"), ("Odd (Name)".into(), None, None));
    }

    #[test]
    fn scans_tables_with_media_and_info() {
        let root = std::env::temp_dir().join(format!("rp-vpx-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let t = root.join("Zed (Bally 1980)");
        for f in ["Zed (Bally 1980)/medias", "Zed (Bally 1980)/pinmame/roms", "Loose", "Zed (Bally 1980)/cache/x"] {
            std::fs::create_dir_all(root.join(f)).unwrap();
        }
        for f in ["Zed (Bally 1980)/Zed v1.2.vpx", "Zed (Bally 1980)/medias/(Wheel) Zed (Bally 1980).png", "Zed (Bally 1980)/medias/(Playfield) Zed v1.2.mp4", "Zed (Bally 1980)/cache/x/no.vpx", "Loose/alpha.VPX"] {
            std::fs::write(root.join(f), b"x").unwrap();
        }
        std::fs::write(t.join("Zed (Bally 1980).info"), br#"{"Info":{"Title":"Zed","Manufacturer":"Bally","Year":1980},"User":{"Rating":7,"Tags":["VR"," "]}}"#).unwrap();
        let tables = scan_tables(std::slice::from_ref(&root));
        assert_eq!(tables.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["alpha", "Zed"]);
        let z = &tables[1];
        assert_eq!((z.manufacturer.as_deref(), z.year, z.rating, z.tags.clone()), (Some("Bally"), Some(1980), 4, vec!["VR".to_string()]));
        // Named after the table file first, then its folder; any case.
        assert_eq!(z.media.find(media_kinds(Slot::PlayField), crate::MEDIA_EXTS), Some(t.join("medias").join("(Playfield) Zed v1.2.mp4")));
        assert_eq!(z.media.find(&["wheel"], crate::WHEEL_EXTS), Some(t.join("medias").join("(Wheel) Zed (Bally 1980).png")));
        assert_eq!(z.media.find(media_kinds(Slot::BackGlass), crate::MEDIA_EXTS), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
