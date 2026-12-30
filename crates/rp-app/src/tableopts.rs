//! Table Options, on the phone remote: the options a VPX 10.8 or 10.9 table
//! offers in its F12 menu (see `rp_config::options`), changed from the phone.
//!
//! Save writes them to the table's own `.ini`, where VPX keeps them; it reads
//! them when the table starts. A running table can't be told, so it shows
//! them after a restart. Each Save first keeps a copy of the file, and Undo
//! puts back the options that Save changed.
//!
//! VPX writes that file from its own memory when something is saved in a
//! running table's F12 menu, with the options as they were when it started.
//! So options saved while a table runs are noted, and `settle` saves them
//! again after it closes if that happened.

use crate::pinmame;
use crate::fit::{copies, next_copy, replace, table_id, table_ini, writing, Target};
use rp_config::options::{others_saved, script_file, table_options, Format, Kind, Options, TableOption, OPTION_SECTION};
use rp_config::view::edit_ini;
use rp_config::vpx::{ini_candidates, ini_v10_8, table_stem, Ini};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

/// The section of an `.ini` that holds VPX's own settings for playing.
pub const PLAYER_SECTION: &str = "Player";

/// Not in the `.ini`: Visual PinMAME's volume for the ROM that is the key.
pub const ROM_SECTION: &str = "VPinMAME";

/// A page that saves settings in a table's `.ini`: the section they're in,
/// what its saves are called, and the folder in `backups` for its copies
/// (each page undoes its own).
pub struct Page {
    name: &'static str,
    dir: &'static str,
    /// (An item in another section has it in front of its key: see `Item`.)
    section: &'static str,
    one: &'static str,
    /// What one does with a change.
    verb: &'static str,
}

const PAGE: Page = Page { name: "Table Options", dir: "table-options", section: OPTION_SECTION, one: "option", verb: "see" };
pub const SOUND: Page = Page { name: "Table Sound & Volume", dir: "sound", section: PLAYER_SECTION, one: "setting", verb: "hear" };

/// One setting a page has, and the section of the `.ini` it's in.
pub struct Item<'a> {
    pub section: &'static str,
    pub option: &'a TableOption,
    /// The file it's in, if that isn't the table's `.ini`.
    pub file: Option<&'a Path>,
}

impl Item<'_> {
    /// What the page calls it: its key, with the section too when that isn't
    /// the page's own (a script's option can have the name of a VPX setting).
    pub fn id(&self, page: &Page) -> String {
        if self.section == page.section { self.option.key.clone() } else { format!("{}/{}", self.section, self.option.key) }
    }

    pub fn row(&self, page: &Page, ini: &Ini) -> Row {
        Row { key: self.id(page), ..Row::new(self.option, self.saved(ini).as_deref()) }
    }

    fn saved(&self, ini: &Ini) -> Option<String> {
        if let Some(file) = self.file {
            return ini_at(file).ok()?.get(self.section, &self.option.key).map(str::to_string);
        }
        if self.section == ROM_SECTION { pinmame::volume(&self.option.key).map(|v| v.to_string()) } else { ini.get(self.section, &self.option.key).map(str::to_string) }
    }
}

/// A script's options that Table Options has: those about sound are on Table
/// Sound & Volume.
fn listed(options: &Options) -> impl Iterator<Item = Item<'_>> {
    options.list.iter().filter(|o| !o.is_sound()).map(|option| Item { section: OPTION_SECTION, option, file: None })
}

/// And the ones about sound.
pub fn sounds(options: &Options) -> impl Iterator<Item = Item<'_>> {
    options.list.iter().filter(|o| o.is_sound()).map(|option| Item { section: OPTION_SECTION, option, file: None })
}

/// A `.vpx`, and the VPX version that runs it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableFile {
    pub path: PathBuf,
    pub format: Format,
    /// The folder of the VPX that runs it.
    pub vpx: PathBuf,
}

impl TableFile {
    /// The settings file that VPX version keeps for the table.
    pub fn ini(&self) -> PathBuf {
        match self.format {
            // Only ever the one named after the table.
            Format::V10_8 => self.path.with_file_name(format!("{}.ini", table_stem(&self.path))),
            Format::V10_9 => table_ini(&self.path),
        }
    }

    /// VPX's own settings file.
    pub fn main_ini(&self) -> Option<PathBuf> {
        match self.format {
            Format::V10_8 => ini_v10_8(&self.vpx),
            Format::V10_9 => ini_candidates(Some(&self.vpx)).into_iter().find(|p| p.is_file()),
        }
    }
}

/// Each table's options as last read, kept while the
/// script's file stays the same: the page asks each time it's opened, Next
/// looks for a table that has some, and a table file is big. Not locked while
/// a script is read, so a long list doesn't hold up the table being shown.
#[derive(Default)]
pub struct Cache(Mutex<HashMap<TableFile, (Source, Arc<Options>)>>);

/// The file a table's script came from, with that file's time and size.
type Source = (PathBuf, Option<SystemTime>, u64);

impl Cache {
    pub fn read(&self, table: &TableFile) -> Result<Arc<Options>, String> {
        let known = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let TableFile { path, format, vpx } = table;
        // (Only 10.8 looks there.)
        let scripts = vpx.join("scripts");
        let script = script_file(path, *format, Some(&scripts)).unwrap_or_else(|| path.clone());
        let meta = std::fs::metadata(&script).map_err(|e| format!("Couldn't read the table: {e}"))?;
        let source = (script, meta.modified().ok(), meta.len());
        if let Some((_, o)) = known().get(table).filter(|(s, _)| *s == source) {
            return Ok(o.clone());
        }
        let options = Arc::new(table_options(path, *format, Some(&scripts)).map_err(|e| {
            log::warn!("Table Options: {}: {e:#}", path.display());
            e.to_string()
        })?);
        log::info!("Table Options: {}: {} options, {} not readable", source.0.display(), options.list.len(), options.unread);
        known().insert(table.clone(), (source, options.clone()));
        Ok(options)
    }

    /// Whether Table Options has anything to show for a table: Next and
    /// Previous pass over one that hasn't, or can't be read (that's logged).
    pub fn has_options(&self, table: &TableFile) -> bool {
        self.read(table).is_ok_and(|o| listed(&o).next().is_some())
    }
}

/// One option, for the page.
#[derive(Debug, Serialize)]
pub struct Row {
    key: String,
    label: String,
    kind: &'static str,
    choices: Vec<String>,
    min: f64,
    max: f64,
    step: f64,
    unit: u8,
    default: f64,
    value: f64,
}

impl Row {
    /// `o` as the page shows it, with `saved` (the `.ini`'s text) as its value.
    pub fn new(o: &TableOption, saved: Option<&str>) -> Row {
        Row {
            key: o.key.clone(),
            label: o.label.clone(),
            kind: match o.kind {
                Kind::Toggle => "toggle",
                Kind::Choice(_) => "choice",
                Kind::Whole | Kind::Steps => "number",
            },
            choices: if let Kind::Choice(c) = &o.kind { c.clone() } else { Vec::new() },
            min: o.min,
            max: o.max,
            step: o.step,
            unit: o.unit,
            default: o.default,
            value: o.value(saved),
        }
    }
}

/// What the page is told.
#[derive(Debug, Serialize)]
pub struct Info {
    pub title: String,
    /// Names the table in Save and Undo.
    pub table: String,
    pub options: Vec<Row>,
    /// It has some about sound too, on Table Sound & Volume.
    pub sound: bool,
    /// The table has options that can't be listed here.
    pub more: bool,
    /// There is a Save to undo.
    pub undo: bool,
}

/// What Save or Undo did.
#[derive(Debug, Serialize)]
pub struct Change {
    pub message: String,
}

/// One option a Save changed: the file's text before (`None`: it had none),
/// what that meant, and the text after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Step {
    /// `None`: the page's own section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    section: Option<String>,
    /// `None`: the table's settings file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<PathBuf>,
    key: String,
    before: Option<String>,
    was: String,
    now: String,
}

impl Step {
    fn section(&self, page: &Page) -> &str {
        self.section.as_deref().unwrap_or(page.section)
    }
}

/// Options saved while a table was up: what it started with and what they
/// are to be.
#[derive(Debug, Serialize, Deserialize)]
struct Pending {
    table: PathBuf,
    /// Its settings file (not in a note made before v0.4.38).
    #[serde(default)]
    ini: Option<PathBuf>,
    options: Vec<(String, String, String)>,
    /// The same for VPX's own settings (`[Player]`).
    #[serde(default)]
    player: Vec<(String, String, String)>,
}

/// A table with an F12 menu on the wheel, and its place there.
#[derive(Debug, Clone)]
pub struct Stop {
    pub at: usize,
    pub title: String,
    pub table: TableFile,
}

/// The tables to look at for Next (or Previous), nearest first: from wheel
/// position `at` round to it again, without the table that is there.
/// `stops` is in the wheel's order.
pub fn step_order(stops: &[Stop], at: usize, next: bool) -> Vec<&TableFile> {
    // (Nor another entry of that same table. Of one listed twice, only the
    // first counts: that's where the wheel goes for it.)
    let ids: Vec<String> = stops.iter().map(|s| number(&s.table.path)).collect();
    let here = stops.iter().position(|s| s.at == at).map(|n| &ids[n]);
    let (after, before): (Vec<&Stop>, Vec<&Stop>) = stops.iter().enumerate().filter(|(n, s)| s.at != at && Some(&ids[*n]) != here && !ids[..*n].contains(&ids[*n])).map(|(_, s)| s).partition(|s| s.at > at);
    let order: Vec<&TableFile> = after.into_iter().chain(before).map(|s| &s.table).collect();
    if next { order } else { order.into_iter().rev().collect() }
}

/// The number that names `table` in the page's requests.
pub fn number(table: &Path) -> String {
    table_id(table).rsplit(' ').next().unwrap_or_default().to_string()
}

fn dir(backups: &Path, page: &Page, table: &Path) -> PathBuf {
    backups.join(page.dir).join(table_id(table))
}

/// The settings file's bytes; none if there's no file yet.
fn read(path: &Path) -> Result<Vec<u8>, String> {
    match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        r => r.map_err(|e| format!("Couldn't read the table's settings: {e}")),
    }
}

pub(crate) fn ini_at(path: &Path) -> Result<Ini, String> {
    if path.is_file() { Ini::read(path).map_err(|e| format!("{e:#}")) } else { Ok(Ini::default()) }
}

pub fn info(backups: &Path, target: &Target, options: &Options) -> Result<Info, String> {
    let ini = ini_at(&target.table.ini())?;
    Ok(Info {
        title: target.title.clone(),
        table: number(&target.table.path),
        options: listed(options).map(|i| i.row(&PAGE, &ini)).collect(),
        sound: sounds(options).next().is_some(),
        more: options.unread > 0 || (target.table.format == Format::V10_9 && others_saved(&ini, &options.list) > 0),
        undo: has_undo(backups, &PAGE, &target.table.path),
    })
}

/// Saves `wanted` (keys and numbers) in the table's settings file.
/// `running`: the table is up, or on its way.
pub fn save(backups: &Path, table: &TableFile, options: &Options, wanted: &[(String, f64)], running: bool) -> Result<Change, String> {
    save_page(backups, &PAGE, table, &listed(options).collect::<Vec<_>>(), wanted, running)
}

/// The same for `page`, with `items` the ones it has.
pub fn save_page(backups: &Path, page: &Page, table: &TableFile, items: &[Item], wanted: &[(String, f64)], running: bool) -> Result<Change, String> {
    let _writing = writing();
    let path = table.ini();
    if table.format == Format::V10_9 && !path.is_file() && table.path.with_extension("pov").is_file() {
        // 10.9 takes the view from the .pov only while there's no .ini.
        return Err("This table's view is still in an old .pov file. In the table, press F12 and save its view once first".into());
    }
    let ini = ini_at(&path)?;
    let mut steps: Vec<Step> = Vec::new();
    for (id, n) in wanted {
        let item = items.iter().find(|i| i.id(page) == *id).ok_or_else(|| format!("The table's {}s changed: open this page again", page.one))?;
        let o = item.option;
        let now = o.text(*n).ok_or_else(|| format!("{} can't be set to that", o.label))?;
        let before = item.saved(&ini);
        let was = o.text(o.value(before.as_deref())).unwrap_or_default();
        if was != now {
            // What VPX has, not to the nearest step: `settle` looks for it.
            let was = if item.section == PLAYER_SECTION { o.exact(before.as_deref()).map_or(was, |n| n.to_string()) } else { was };
            let section = (item.section != page.section).then(|| item.section.to_string());
            steps.retain(|s| s.key != o.key || s.section != section);
            steps.push(Step { section, file: item.file.map(Path::to_path_buf), key: o.key.clone(), before, was, now });
        }
    }
    if steps.is_empty() {
        return Ok(Change { message: "Already saved".into() });
    }
    let bytes = read(&path)?;
    let after = edited(&bytes, page, &steps, |s| Some(&s.now))?;
    let kept = next_copy(&dir(backups, page, &table.path)).and_then(|copy| {
        std::fs::write(copy.with_extension("json"), serde_json::to_vec(&steps)?)?;
        std::fs::write(&copy, &bytes)?;
        Ok(copy)
    });
    let kept = kept.map_err(|e| format!("Couldn't back up the table's settings, so nothing was changed: {e}"))?;
    if let Err(e) = write(&path, page, &steps, (&bytes, &after), |s| Some(&s.now), |s| s.before.as_deref()) {
        let _ = std::fs::remove_file(&kept);
        return Err(e);
    }
    if running {
        note(backups, page, table, steps.iter().map(|s| (s, s.was.clone(), s.now.clone())));
    }
    let list: Vec<String> = steps.iter().map(|s| format!("{} {} (was {})", s.key, s.now, s.was)).collect();
    log::info!("{}: {}: {}", page.name, path.display(), list.join(", "));
    let what = if steps.len() == 1 { format!("1 {}", page.one) } else { format!("{} {}s", steps.len(), page.one) };
    Ok(Change { message: format!("Saved {what}. {}", when(page, running)) })
}

/// The settings file with `text` of each step in it.
fn edited<'a>(bytes: &[u8], page: &Page, steps: &'a [Step], text: impl Fn(&'a Step) -> Option<&'a str>) -> Result<Vec<u8>, String> {
    let mut bytes = bytes.to_vec();
    for section in [PLAYER_SECTION, OPTION_SECTION] {
        let edits: Vec<(&str, Option<&str>)> = steps.iter().filter(|s| s.file.is_none() && s.section(page) == section).map(|s| (s.key.as_str(), text(s))).collect();
        if !edits.is_empty() {
            bytes = edit_ini(&bytes, section, &edits).ok_or("The table's settings file isn't plain text")?;
        }
    }
    Ok(bytes)
}

/// Writes the settings file (`file`: its bytes before and after), and with it
/// what isn't kept there: all of it, or `back` again where it was changed.
fn write<'a>(path: &Path, page: &Page, steps: &'a [Step], file: (&[u8], &[u8]), text: impl Fn(&'a Step) -> Option<&'a str>, back: impl Fn(&'a Step) -> Option<&'a str>) -> Result<(), String> {
    let set = |s: &Step, text: Option<&str>| match &s.file {
        Some(file) => set_in(file, s.section(page), &s.key, text),
        None => pinmame::set_volume(&s.key, text.and_then(|t| t.parse().ok())),
    };
    let others: Vec<&Step> = steps.iter().filter(|s| s.file.is_some() || s.section(page) == ROM_SECTION).collect();
    let done = others.iter().try_for_each(|&s| set(s, text(s))).and_then(|()| {
        if file.0 == file.1 { Ok(()) } else { replace(path, file.1).map_err(|e| format!("Couldn't write the table's settings: {e}")) }
    });
    if done.is_err() {
        for s in others {
            let _ = set(s, back(s));
        }
    }
    done
}

/// Sets one value in a file that isn't the table's own.
fn set_in(file: &Path, section: &str, key: &str, text: Option<&str>) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("Couldn't change {}: {e}", file.display());
    let bytes = match std::fs::read(file) {
        // Deleted since: nothing to put back.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        r => r.map_err(failed)?,
    };
    let after = edit_ini(&bytes, section, &[(key, text)]).ok_or_else(|| format!("{} isn't plain text", file.display()))?;
    if after == bytes { Ok(()) } else { replace(file, &after).map_err(failed) }
}

fn when(page: &Page, running: bool) -> String {
    if running { format!("Restart the table to {} it.", page.verb) } else { "The table uses it from its next start.".into() }
}

/// Puts the options the last Save changed back to what they were. The rest
/// of the file stays as it is now.
pub fn undo(backups: &Path, table: &TableFile, running: bool) -> Result<Change, String> {
    undo_page(backups, &PAGE, table, running)
}

/// The same for `page`.
pub fn undo_page(backups: &Path, page: &Page, table: &TableFile, running: bool) -> Result<Change, String> {
    let _writing = writing();
    let kept = last_save(backups, page, &table.path).ok_or("Nothing to undo for this table")?;
    let steps: Vec<Step> = std::fs::read(kept.with_extension("json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("The backup can't be read")?;
    let path = table.ini();
    let bytes = read(&path)?;
    let after = edited(&bytes, page, &steps, |s| s.before.as_deref())?;
    write(&path, page, &steps, (&bytes, &after), |s| s.before.as_deref(), |s| Some(&s.now))?;
    if running {
        note(backups, page, table, steps.iter().map(|s| (s, s.now.clone(), s.was.clone())));
    }
    // Kept, but no longer the one to go back to.
    std::fs::rename(&kept, kept.with_extension("ini.undone")).map_err(|e| format!("Undone, but the backup couldn't be renamed: {e}"))?;
    log::info!("{}: {}: undid the last save of {}", page.name, path.display(), steps.iter().map(|s| s.key.as_str()).collect::<Vec<_>>().join(", "));
    Ok(Change { message: format!("The {}s from before the last Save are back. {}", page.one, when(page, running)) })
}

/// Whether there's a Save on `page` to undo.
pub fn has_undo(backups: &Path, page: &Page, table: &Path) -> bool {
    last_save(backups, page, table).is_some()
}

/// Whether a Save on `page` that isn't undone changed something in `file`.
pub fn changed_here(backups: &Path, page: &Page, table: &Path, file: &Path) -> bool {
    let steps = |copy: &Path| serde_json::from_slice::<Vec<Step>>(&std::fs::read(copy.with_extension("json")).ok()?).ok();
    copies(&dir(backups, page, table), true).iter().filter_map(|(_, p)| steps(p)).flatten().any(|s| s.file.as_deref() == Some(file))
}

fn last_save(backups: &Path, page: &Page, table: &Path) -> Option<PathBuf> {
    copies(&dir(backups, page, table), true).pop().map(|(_, p)| p)
}

fn pending_file(backups: &Path) -> PathBuf {
    backups.join("table-options").join("pending.json")
}

fn pending(backups: &Path) -> Option<Pending> {
    serde_json::from_slice(&std::fs::read(pending_file(backups)).ok()?).ok()
}

/// Notes steps (with what the running table has, what's saved now) for
/// `settle`. An option noted before keeps what the table started with.
fn note<'a>(backups: &Path, page: &Page, table: &TableFile, steps: impl Iterator<Item = (&'a Step, String, String)>) {
    let mut p = pending(backups).filter(|p| p.table == table.path).unwrap_or(Pending { table: table.path.clone(), ini: Some(table.ini()), options: Vec::new(), player: Vec::new() });
    // (VPX writes neither the ROM's volume nor other files.)
    for (step, was, now) in steps.filter(|(s, ..)| s.file.is_none() && s.section(page) != ROM_SECTION) {
        let list = if step.section(page) == OPTION_SECTION { &mut p.options } else { &mut p.player };
        match list.iter_mut().find(|(k, ..)| *k == step.key) {
            Some(o) => o.2 = now,
            None => list.push((step.key.clone(), was, now)),
        }
    }
    // The folder isn't there before the first Save on Table Options.
    let written = std::fs::create_dir_all(backups.join("table-options")).and_then(|()| replace(&pending_file(backups), &serde_json::to_vec(&p)?));
    if let Err(e) = written {
        log::warn!("Table Options: {}: {e}", pending_file(backups).display());
    }
}

/// After a table closed: options saved while it ran are saved again if VPX
/// put its own, older ones back. One changed in its F12 menu meanwhile stays
/// as it was set there.
pub fn settle(backups: &Path) {
    let file = pending_file(backups);
    if !file.is_file() {
        return;
    }
    let _writing = writing();
    if let Some(p) = pending(backups) {
        let path = p.ini.clone().unwrap_or_else(|| table_ini(&p.table));
        let same = |a: &str, b: &str| a == b || a.parse::<f64>().ok().zip(b.parse::<f64>().ok()).is_some_and(|(a, b)| (a - b).abs() < 1e-5);
        let again = || -> Result<Vec<String>, String> {
            let ini = ini_at(&path)?;
            let mut bytes = read(&path)?;
            let mut keys = Vec::new();
            for (section, list) in [(OPTION_SECTION, &p.options), (PLAYER_SECTION, &p.player)] {
                let lost = list.iter().filter(|(k, was, now)| match ini.get(section, k) {
                    Some(v) => !same(v, now) && same(v, was),
                    None => !same(was, now),
                });
                let edits: Vec<(&str, Option<&str>)> = lost.map(|(k, _, now)| (k.as_str(), Some(now.as_str()))).collect();
                if !edits.is_empty() {
                    bytes = edit_ini(&bytes, section, &edits).ok_or("not plain text")?;
                    keys.extend(edits.iter().map(|(k, _)| k.to_string()));
                }
            }
            if !keys.is_empty() {
                replace(&path, &bytes).map_err(|e| e.to_string())?;
            }
            Ok(keys)
        };
        match again() {
            Ok(keys) if keys.is_empty() => {}
            Ok(keys) => log::info!("Table Options: {}: saved again after VPX wrote its own: {}", path.display(), keys.join(", ")),
            Err(e) => {
                log::warn!("Table Options: {}: couldn't check the saved options yet: {e}", path.display());
                return;
            }
        }
    }
    if let Err(e) = std::fs::remove_file(&file) {
        log::warn!("Table Options: {}: {e}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "x = T.Option(\"Glow\",0,1,1,1,0,Array(\"Off\",\"On\"))\nx = T.Option(\"Height\",0,1,0.1,0.5,1)\nx = T.Option(f(1),0,1,1,1,0)";

    fn table(name: &str, format: Format) -> (TableFile, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("rp-tableopts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("T.vbs"), SCRIPT).unwrap();
        (TableFile { path: root.join("T.vpx"), format, vpx: PathBuf::new() }, root.join("T.ini"), root.join("backups"))
    }

    fn file(path: &str) -> TableFile {
        TableFile { path: path.into(), format: Format::V10_9, vpx: PathBuf::new() }
    }

    fn set(options: &[(&str, f64)]) -> Vec<(String, f64)> {
        options.iter().map(|(k, n)| (k.to_string(), *n)).collect()
    }

    #[test]
    fn next_and_previous_go_round_the_wheel() {
        let stops = [1, 3, 4, 8].map(|at| Stop { at, title: String::new(), table: file(&at.to_string()) });
        let order = |at, next| step_order(&stops, at, next).iter().map(|t| t.path.display().to_string()).collect::<String>();
        assert_eq!((order(3, true), order(3, false)), ("481".into(), "184".into()));
        // From something that isn't one of them, and with nowhere to go.
        assert_eq!((order(5, true), order(5, false)), ("8134".into(), "4318".into()));
        assert!(step_order(&stops[..1], 1, true).is_empty());
        // A table listed twice doesn't send Next round in circles.
        let twice = [(3, "a"), (5, "b"), (9, "c"), (10, "a"), (12, "d")].map(|(at, t)| Stop { at, title: String::new(), table: file(t) });
        assert_eq!(step_order(&twice, 9, true), ["d", "a", "b"].map(file).each_ref());
        // Nor one both versions run.
        let mut both = twice.clone();
        both[3].table = TableFile { path: "A".into(), format: Format::V10_8, vpx: PathBuf::new() };
        assert_eq!(step_order(&both, 9, true), ["d", "a", "b"].map(file).each_ref());
        assert_eq!(step_order(&twice, 3, true), ["b", "c", "d"].map(file).each_ref());
    }

    #[test]
    fn saves_and_undoes() {
        let (table, ini, backups) = table("save", Format::V10_9);
        let options = Cache::default().read(&table).unwrap();
        let target = Target { title: "T".into(), table: table.clone(), main_ini: None };
        let look = || info(&backups, &target, &options).unwrap();
        assert_eq!((look().options.len(), look().options[0].value, look().more, look().undo), (2, 1.0, true, false));

        std::fs::write(&ini, "[P]\r\nA=1\r\n").unwrap();
        save(&backups, &table, &options, &set(&[("Glow", 0.0), ("Height", 0.5)]), false).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), "[P]\r\nA=1\r\n\r\n[TableOption]\r\nGlow = 0\r\n");
        assert!(!pending_file(&backups).exists());
        save(&backups, &table, &options, &set(&[("Height", 0.7)]), false).unwrap();
        assert!((look().options[1].value - 0.7).abs() < 1e-6 && look().undo);
        // Unchanged, unknown or out of range: nothing is written.
        let now = std::fs::read(&ini).unwrap();
        assert!(save(&backups, &table, &options, &set(&[("Glow", 0.0)]), false).unwrap().message.contains("Already"));
        assert!(save(&backups, &table, &options, &set(&[("Glow", 1.0), ("Nope", 0.0)]), false).is_err());
        assert!(save(&backups, &table, &options, &set(&[("Height", 1.5)]), false).is_err());
        assert_eq!(std::fs::read(&ini).unwrap(), now);

        undo(&backups, &table, false).unwrap();
        assert_eq!(look().options[1].value, look().options[1].default);
        undo(&backups, &table, false).unwrap();
        assert_eq!(look().options[0].value, 1.0);
        assert!(!look().undo && undo(&backups, &table, false).is_err());

        std::fs::remove_file(&ini).unwrap();
        std::fs::write(table.path.with_extension("pov"), "x").unwrap();
        assert!(save(&backups, &table, &options, &set(&[("Glow", 0.0)]), false).unwrap_err().contains(".pov"));
        let _ = std::fs::remove_dir_all(table.path.parent().unwrap());
    }

    #[test]
    fn a_vpx_108_table_keeps_its_own_way_of_saving() {
        let (table, ini, backups) = table("v108", Format::V10_8);
        std::fs::write(table.path.with_extension("vbs"), SCRIPT.replace("Glow", "Ball Glow %").replace("\"Off\",\"On\"", "\"On\",\"Off\"")).unwrap();
        // Left from other tables, and not this one's options. The folder's
        // own .ini is nothing to 10.8 either.
        let left = "[TableOption]\nLUT = 3.000000\nBall Glow % = 1.000000\n";
        std::fs::write(&ini, left).unwrap();
        let options = Cache::default().read(&table).unwrap();
        let target = Target { title: "T".into(), table: table.clone(), main_ini: None };
        let look = || info(&backups, &target, &options).unwrap();
        // 1 is "Off" here.
        assert_eq!((look().options[0].key.as_str(), look().options[0].value), ("Ball Glow %", 0.0));
        save(&backups, &table, &options, &set(&[("Ball Glow %", 1.0), ("Height", 0.7)]), true).unwrap();
        let saved = std::fs::read_to_string(&ini).unwrap();
        assert_eq!(saved, "[TableOption]\nLUT = 3.000000\nBall Glow % = 0.000000\nHeight = 0.700000\n");
        // VPX 10.8 puts back what it started with; the file is set right after.
        std::fs::write(&ini, "[TableOption]\nLUT = 3.000000\nBall Glow % = 1.000000\nHeight = 0.500000\n").unwrap();
        settle(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), saved);
        undo(&backups, &table, false).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), left);
        let _ = std::fs::remove_dir_all(table.path.parent().unwrap());
    }

    #[test]
    fn options_saved_during_a_game_outlive_it() {
        let (table, ini, backups) = table("settle", Format::V10_9);
        let options = Cache::default().read(&table).unwrap();
        settle(&backups);
        let glow = |v: &str| format!("[TableOption]\nGlow = {v}\nHeight = 0.5\n");
        let now = || std::fs::read_to_string(&ini).unwrap();
        // VPX wrote what it started with: ours goes back in.
        std::fs::write(&ini, glow("1")).unwrap();
        save(&backups, &table, &options, &set(&[("Glow", 0.0)]), true).unwrap();
        std::fs::write(&ini, glow("1")).unwrap();
        settle(&backups);
        assert_eq!(now(), glow("0"));
        assert!(!pending_file(&backups).exists());
        // Set in F12 to something else meanwhile: that stays.
        save(&backups, &table, &options, &set(&[("Height", 0.8)]), true).unwrap();
        let f12 = glow("0").replace("0.5", "0.2");
        std::fs::write(&ini, &f12).unwrap();
        settle(&backups);
        assert_eq!(now(), f12);
        // Saved, then undone in the same run; VPX wrote nothing.
        save(&backups, &table, &options, &set(&[("Glow", 1.0)]), true).unwrap();
        undo(&backups, &table, true).unwrap();
        settle(&backups);
        assert_eq!(now(), f12);
        // No file at the start, and VPX took ours away as it closed.
        std::fs::remove_file(&ini).unwrap();
        save(&backups, &table, &options, &set(&[("Glow", 0.0)]), true).unwrap();
        std::fs::remove_file(&ini).unwrap();
        settle(&backups);
        assert!(now().contains("Glow = 0"));
        let _ = std::fs::remove_dir_all(table.path.parent().unwrap());
    }
}
