//! Playfield Size & Position, on the phone remote: sets how much of a VPX table
//! the playfield screen shows.
//!
//! The page shows the running table, refreshed every few seconds while it's
//! open, and lets the user mark
//! where the screen's top and bottom edges should be. Apply works out the
//! scale and vertical offset that do it (see `rp_config::view`) and writes
//! them to the table's own `.ini`, which VPX reads at the next start. Each
//! Apply first keeps a copy of that file, which Undo steps back through.
//!
//! A table already fitted past its edges has nothing outside them in its
//! picture, so it can be started once 10% smaller (a trial): its own scale
//! goes back into the file when the table closes, unless Apply saved a new
//! one, or at Rusty Popper's next start if it never got to.
//!
//! A table whose view is still of VPX's older kind can't be worked out from a
//! picture. Its trial starts it with a standard Window mode view instead;
//! Apply then saves a whole view of that kind.
//!
//! VPX may write a table's settings file from its own memory as the table
//! closes, with the view it started with. So a view saved here is noted, and
//! `end_trial` saves it again after the table closed if that happened.
//!
//! The rest runs on the web server's request threads: small files
//! only, and nothing the menu needs.

use crate::tableopts::TableFile;
use rp_config::view::{edit_ini, limits, CabView, OldView, VIEW_SECTION};
use rp_config::vpx::{table_stem, Ini};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

/// The view values Apply changes (and Undo puts back).
const KEYS: [&str; 3] = ["ViewCabScaleX", "ViewCabScaleY", "ViewCabVOfs"];
/// Every view setting VPX keeps: saving a Window mode view, it takes out
/// those that only the older kinds have.
const ALL_KEYS: [&str; 15] = [
    "ViewCabMode",
    "ViewCabScaleX",
    "ViewCabScaleY",
    "ViewCabScaleZ",
    "ViewCabRotation",
    "ViewCabHOfs",
    "ViewCabVOfs",
    "ViewCabWindowTop",
    "ViewCabWindowBot",
    "ViewCabPlayerX",
    "ViewCabPlayerY",
    "ViewCabPlayerZ",
    "ViewCabLookAt",
    "ViewCabFOV",
    "ViewCabLayback",
];
/// How far past the picture's edges a mark may be, as a share of its length.
const BEYOND: f64 = 0.1;

/// A trial's scale, as a share of the table's own.
const SHRINK: f64 = 0.9;

/// Held while a table's settings are changed: Apply and Undo come from the
/// web server's threads, trials from the menu's.
static WRITING: Mutex<()> = Mutex::new(());

pub(crate) fn writing() -> MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// A table started smaller for one run, kept on disk until its own view is
/// back in its settings file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Trial {
    table: PathBuf,
    /// Its settings file (not in a note made before v0.4.39).
    #[serde(default)]
    ini: Option<PathBuf>,
    /// The table's own values for `KEYS`, as its file had them, and the trial's.
    own: [String; 3],
    small: [String; 3],
    /// For a table without a saved view to go back to: what its file had for
    /// the view settings. `own` is then the view its lines start from.
    #[serde(default)]
    before: Option<Edits>,
    /// What the trial wrote if it's a standard view, not a smaller one of
    /// the table's own.
    #[serde(default)]
    standard: Option<Edits>,
}

/// Changes to a settings file's view: each key's new value, or `None` to
/// take it out.
type Edits = Vec<(String, Option<String>)>;

impl Trial {
    /// What puts the table's own view back.
    fn back(&self) -> Edits {
        self.before.clone().unwrap_or_else(|| edits(&self.own))
    }

    /// Whether `ini` still has the trial's view: nobody saved another.
    fn still_in(&self, ini: &Ini) -> bool {
        let same = |k: &str, v: &str| ini.get(VIEW_SECTION, k).and_then(|a| a.parse::<f64>().ok()).zip(v.parse::<f64>().ok()).is_some_and(|(a, b)| (a - b).abs() < 1e-4);
        match &self.standard {
            Some(all) => all.iter().all(|(k, v)| v.as_deref().is_some_and(|v| same(k, v))),
            None => KEYS.iter().zip(&self.small).all(|(k, v)| same(k, v)),
        }
    }
}

/// A view saved by Apply or Undo, until the table has closed: VPX may put
/// the one it started with back.
#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    table: PathBuf,
    ini: PathBuf,
    /// What the file had for every view setting before.
    was: Edits,
    now: Edits,
}

impl Saved {
    /// Whether `ini` has the view from before again. One that was changed in
    /// VPX's F12 menu meanwhile is neither that nor ours, and stays.
    fn lost(&self, ini: &Ini) -> bool {
        let has = |k: &str| ini.get(VIEW_SECTION, k);
        let as_now = self.now.iter().all(|(k, v)| same(has(k), v.as_deref()));
        !as_now && self.was.iter().all(|(k, v)| has(k).is_none() || same(has(k), v.as_deref()))
    }
}

/// Whether two of a file's values come to the same (`None`: not there).
fn same(a: Option<&str>, b: Option<&str>) -> bool {
    let n = |v: Option<&str>| v?.parse::<f64>().ok();
    a == b || n(a).zip(n(b)).is_some_and(|(a, b)| (a - b).abs() < 1e-5)
}

/// The three values Apply changes, as edits.
fn edits(values: &[String; 3]) -> Edits {
    KEYS.iter().zip(values).map(|(k, v)| (k.to_string(), Some(v.clone()))).collect()
}

/// What `ini` has for each of `keys`.
fn as_in<'a>(ini: &Ini, keys: impl IntoIterator<Item = &'a str>) -> Edits {
    keys.into_iter().map(|k| (k.to_string(), ini.get(VIEW_SECTION, k).map(str::to_string))).collect()
}

/// A table the phone remote's pages can change.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub title: String,
    pub table: TableFile,
    /// VPX's own settings file, if there's one: without it, this page
    /// can't fit the table.
    pub main_ini: Option<PathBuf>,
}

/// The picture the page marks edges on, and the view it was taken with. One
/// per run of a table: a newer picture of the same run replaces `jpeg` and
/// `id` only, so marks and Apply carry on across refreshes.
#[derive(Debug)]
pub struct Shot {
    /// Milliseconds since 1970 when the picture was taken, and when the
    /// first of this run was (which names the run).
    pub id: u64,
    pub run: u64,
    /// The settings file's time after our own last change to it.
    written: Option<SystemTime>,
    pub target: Target,
    view: CabView,
    /// The table's own view: `view`, unless this is a trial's picture.
    own: CabView,
    /// The table was given a standard view for this run: Apply saves all of it.
    standard: bool,
    pub jpeg: Vec<u8>,
}

/// What the page is told.
#[derive(Debug, Default, Serialize)]
pub struct Info {
    /// The picture's number (0: none), and that of the run it shows.
    pub id: u64,
    pub run: u64,
    pub title: String,
    /// Width scale over length scale, in percent.
    pub stretch: f64,
    /// Where the table's own view has the screen's edges in the picture, in
    /// percent down it: 0 and 100, but for a trial's.
    pub top: f64,
    pub bottom: f64,
    /// The table was started smaller, for this run only.
    pub trial: bool,
    /// And with a standard view, since its own is of the older kind.
    pub standard: bool,
    /// There is an Apply to undo.
    pub undo: bool,
}

/// What Apply or Undo did.
#[derive(Debug, Serialize)]
pub struct Change {
    pub message: String,
    pub undo: bool,
}

/// Whether `table` can be fitted at all (a pack's length isn't read).
pub fn supported(table: &Path) -> bool {
    table.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpx"))
}

/// The table's settings file, beside it: named after it, else (if only that
/// one is there) after its folder, as VPX looks for it.
pub(crate) fn table_ini(table: &Path) -> PathBuf {
    let own = table.with_file_name(format!("{}.ini", table_stem(table)));
    let folder = table.parent().and_then(|d| Some(d.join(format!("{}.ini", d.file_name()?.to_string_lossy()))));
    match folder {
        Some(f) if !own.is_file() && f.is_file() => f,
        _ => own,
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

const CHANGED: &str = "This table's view settings changed after it started. Restart the table to fit it";

/// Why the running table's view can't be fitted.
#[derive(Debug, PartialEq)]
pub enum Unfit {
    /// It's of VPX's older kind: a start with a standard one gets around that.
    Old,
    Other(String),
}

/// The table's own settings, or none.
fn ini_of(path: &Path) -> Result<Ini, String> {
    if path.is_file() { Ini::read(path).map_err(|e| format!("{e:#}")) } else { Ok(Ini::default()) }
}

/// The view `target` starts with next.
pub fn view_of(target: &Target) -> Result<CabView, Unfit> {
    let read = || -> Result<_, String> {
        let main = target.main_ini.as_ref().ok_or("This table can't be fitted")?;
        Ok((ini_of(&target.table.ini())?, Ini::read(main).map_err(|e| format!("{e:#}"))?))
    };
    let (own, main) = read().map_err(Unfit::Other)?;
    CabView::read(&target.table.path, target.table.format, &own, &main).map_err(|e| if e.is::<OldView>() { Unfit::Old } else { Unfit::Other(e.to_string()) })
}

/// The view the running table was started with. `started` is when it was
/// launched: a settings file changed since then no longer describes what's
/// on the screen.
pub fn running_view(target: &Target, started: SystemTime) -> Result<CabView, Unfit> {
    if modified(&target.table.ini()).is_some_and(|t| t > started) {
        return Err(Unfit::Other(CHANGED.into()));
    }
    view_of(target)
}

impl Info {
    /// A table with no picture yet.
    pub fn of(target: &Target, backups: &Path) -> Info {
        Info { title: target.title.clone(), stretch: 100.0, bottom: 100.0, trial: trial_of(backups, &target.table.path).is_some(), undo: last_backup(backups, &target.table.path).is_some(), ..Info::default() }
    }
}

impl Shot {
    pub fn new(id: u64, target: Target, view: CabView, jpeg: Vec<u8>, backups: &Path) -> Shot {
        let trial = trial_of(backups, &target.table.path);
        let standard = trial.as_ref().is_some_and(|t| t.standard.is_some());
        let own = trial.and_then(|t| {
            let [x, y, v] = numbers(&t.own)?;
            Some(CabView { scale_x: x, scale_y: y, vofs: v, ..view })
        });
        Shot { id, run: id, written: None, target, own: own.unwrap_or(view), standard, view, jpeg }
    }

    /// Whether this is a picture of `target`'s run that started at `started`
    /// (milliseconds since 1970).
    pub fn of_run(&self, target: &Target, started: u64) -> bool {
        self.target == *target && self.run >= started
    }

    /// Whether the view this run started with is still the one to go by:
    /// nobody but us changed the settings file since.
    pub fn check(&self, started: SystemTime) -> Result<(), String> {
        match modified(&self.target.table.ini()) {
            Some(t) if t > started && self.written != Some(t) => Err(CHANGED.into()),
            _ => Ok(()),
        }
    }

    /// Remembers that the settings file's last change was ours.
    pub fn wrote(&mut self) {
        self.written = modified(&self.target.table.ini());
    }

    pub fn info(&self, backups: &Path) -> Info {
        let (top, bottom) = if self.own == self.view { (0.0, 1.0) } else { self.view.edges_of(&self.own) };
        Info {
            id: self.id,
            run: self.run,
            title: self.target.title.clone(),
            stretch: (self.view.scale_x / self.view.scale_y * 1e6).round() / 1e4,
            top: top * 100.0,
            bottom: bottom * 100.0,
            standard: self.standard,
            ..Info::of(&self.target, backups)
        }
    }

    /// Writes the view that puts the marks (0..1 down the picture) on the
    /// screen's edges, keeping a copy of the file as it was. Always worked
    /// out from the picture's own view, so applying again (after moving a
    /// mark) doesn't add up.
    pub fn apply(&self, backups: &Path, top: f64, bottom: f64, stretch: f64) -> Result<Change, String> {
        if !(-BEYOND..=1.0 + BEYOND).contains(&top) || !(-BEYOND..=1.0 + BEYOND).contains(&bottom) || !(50.0..=150.0).contains(&stretch) {
            return Err("Those edges are out of range".into());
        }
        let v = self.view.fitted(top, bottom, stretch / 100.0).map_err(|e| e.to_string())?;
        let _writing = writing();
        let path = self.target.table.ini();
        let before = bytes_of(&path)?;
        let values = [v.scale_x, v.scale_y, v.vofs].map(|n| format!("{n:.6}"));
        let new = if self.standard { v.settings().into_iter().map(|(k, v)| (k.to_string(), Some(v))).collect() } else { edits(&values) };
        let after = edited(&before, &new)?;
        // The copy kept is of the table's own view, not a trial's.
        let trial = trial_of(backups, &self.target.table.path);
        let own = match &trial {
            Some(t) => edited(&before, &t.back())?,
            None => before.clone(),
        };
        if after != own {
            keep(backups, &self.target.table.path, &own).map_err(|e| format!("Couldn't back up the table's settings, so nothing was changed: {e}"))?;
        }
        if after != before {
            replace(&path, &after).map_err(|e| format!("Couldn't write the table's settings: {e}"))?;
        }
        match trial {
            Some(t) => keep_own(backups, t, &values),
            None => note_saved(backups, &self.target.table.path, &path, &before, new),
        }
        log::info!("Playfield Size & Position: {}: scale {} x {}, vertical offset {} (was {:.6} x {:.6}, {:.6})", path.display(), values[0], values[1], values[2], self.own.scale_x, self.own.scale_y, self.own.vofs);
        let message = if self.standard {
            format!("Saved: width {:.3}, length {:.3}, offset {:.2}. Restart the table to see it.", v.scale_x, v.scale_y, v.vofs)
        } else {
            format!(
                "Saved: width {:.3} (was {:.3}), length {:.3} (was {:.3}), offset {:.2} (was {:.2}). Restart the table to see it.",
                v.scale_x, self.own.scale_x, v.scale_y, self.own.scale_y, v.vofs, self.own.vofs
            )
        };
        Ok(Change {
            message,
            undo: last_backup(backups, &self.target.table.path).is_some(),
        })
    }
}

/// Puts back the scale and offset from before the last Apply. The rest of
/// the file stays as it is now (VPX may have saved other settings since).
pub fn undo(backups: &Path, target: &Target) -> Result<Change, String> {
    let _writing = writing();
    let kept = last_backup(backups, &target.table.path).ok_or("Nothing to undo for this table")?;
    let old = Ini::read(&kept).map_err(|e| format!("{e:#}"))?;
    // Where the table had no view of its own, all that Apply wrote goes.
    let own = values_in(&old).filter(|_| old.get(VIEW_SECTION, "ViewCabMode").and_then(|m| m.parse().ok()) == Some(2.0));
    let back = match &own {
        Some(v) => edits(v),
        None => as_in(&old, ALL_KEYS),
    };
    let path = target.table.ini();
    let before = bytes_of(&path)?;
    put_back(&path, &edited(&before, &back)?).map_err(|e| format!("Couldn't write the table's settings: {e}"))?;
    if let Some(mut t) = trial_of(backups, &target.table.path) {
        match &own {
            Some(v) => keep_own(backups, t, v),
            None => {
                t.before = Some(back);
                t.own = values_in(&old).unwrap_or(t.own);
                note(backups, &t);
            }
        }
    } else {
        note_saved(backups, &target.table.path, &path, &before, back);
    }
    // Kept, but no longer the one to go back to.
    std::fs::rename(&kept, kept.with_extension("ini.undone")).map_err(|e| format!("Undone, but the backup couldn't be renamed: {e}"))?;
    log::info!("Playfield Size & Position: {}: the view from before the last Apply is back", path.display());
    Ok(Change { message: "The view from before the last Apply is back. Restart the table to see it.".into(), undo: last_backup(backups, &target.table.path).is_some() })
}

fn trial_file(backups: &Path) -> PathBuf {
    backups.join("table-views").join("trial.json")
}

fn trial(backups: &Path) -> Option<Trial> {
    serde_json::from_slice(&std::fs::read(trial_file(backups)).ok()?).ok()
}

fn trial_of(backups: &Path, table: &Path) -> Option<Trial> {
    trial(backups).filter(|t| t.table == table)
}

/// Notes `values` as the table's own from now on (saved during its trial):
/// if VPX writes the trial's back as it closes, `end_trial` mends that.
fn keep_own(backups: &Path, mut t: Trial, values: &[String; 3]) {
    t.own = values.clone();
    t.before = None;
    note(backups, &t);
}

fn note(backups: &Path, t: &Trial) {
    if let Err(e) = write_trial(backups, t) {
        // A stale note would undo what was just saved.
        log::warn!("Playfield Size & Position: couldn't update the trial's note: {e}");
        forget_trial(backups);
    }
}

fn write_trial(backups: &Path, t: &Trial) -> std::io::Result<()> {
    std::fs::create_dir_all(backups.join("table-views"))?;
    replace(&trial_file(backups), &serde_json::to_vec(t)?)
}

fn forget_trial(backups: &Path) {
    if let Err(e) = std::fs::remove_file(trial_file(backups)) {
        log::warn!("Playfield Size & Position: {}: {e}", trial_file(backups).display());
    }
}

fn saved_file(backups: &Path) -> PathBuf {
    backups.join("table-views").join("saved.json")
}

/// Notes the view `now`, just saved over the one in `before`. Saved more than
/// once in a run, what the table started with stays noted.
fn note_saved(backups: &Path, table: &Path, ini: &Path, before: &[u8], now: Edits) {
    let noted = std::fs::read(saved_file(backups)).ok().and_then(|b| serde_json::from_slice::<Saved>(&b).ok()).filter(|s| s.table == table);
    let was = noted.map_or_else(|| as_in(&Ini::parse(&String::from_utf8_lossy(before)), ALL_KEYS), |s| s.was);
    let saved = Saved { table: table.to_path_buf(), ini: ini.to_path_buf(), was, now };
    let write = || std::fs::create_dir_all(backups.join("table-views")).and_then(|()| replace(&saved_file(backups), &serde_json::to_vec(&saved)?));
    if let Err(e) = write() {
        log::warn!("Playfield Size & Position: {}: {e}", saved_file(backups).display());
        // An older note would undo what was just saved.
        let _ = std::fs::remove_file(saved_file(backups));
    }
}

/// Saves a noted view again if VPX put the one from before back. Tried again
/// later, as `end_trial` is, if the file can't be read or written now.
fn save_again(backups: &Path) {
    let file = saved_file(backups);
    let Ok(note) = std::fs::read(&file) else { return };
    if let Ok(s) = serde_json::from_slice::<Saved>(&note) {
        let again = || -> Result<bool, String> {
            if !s.lost(&ini_of(&s.ini)?) {
                return Ok(false);
            }
            put_back(&s.ini, &edited(&bytes_of(&s.ini)?, &s.now)?).map_err(|e| e.to_string())?;
            Ok(true)
        };
        match again() {
            Ok(false) => {}
            Ok(true) => log::info!("Playfield Size & Position: {}: saved again after VPX wrote its own", s.ini.display()),
            Err(e) => {
                log::warn!("Playfield Size & Position: {}: couldn't check the saved view yet: {e}", s.ini.display());
                return;
            }
        }
    }
    if let Err(e) = std::fs::remove_file(&file) {
        log::warn!("Playfield Size & Position: {}: {e}", file.display());
    }
}

fn numbers(values: &[String; 3]) -> Option<[f64; 3]> {
    let [a, b, c] = values;
    Some([a.parse().ok()?, b.parse().ok()?, c.parse().ok()?])
}

fn values_in(ini: &Ini) -> Option<[String; 3]> {
    let [a, b, c] = KEYS.map(|k| ini.get(VIEW_SECTION, k).map(str::to_string));
    Some([a?, b?, c?])
}

/// Makes `target` 10% smaller for its next run, or gives it a standard view
/// if its own is of the older kind. `end_trial` puts its own view back.
pub fn start_trial(backups: &Path, target: &Target) -> Result<(), String> {
    end_trial(backups);
    let _writing = writing();
    if trial_file(backups).exists() {
        return Err("Another table's own view couldn't be put back yet".into());
    }
    let table = &target.table;
    let path = table.ini();
    let ini = ini_of(&path)?;
    let (view, standard) = match view_of(target) {
        Ok(v) => (v, false),
        Err(Unfit::Old) => {
            let main = Ini::read(target.main_ini.as_ref().ok_or("This table can't be fitted")?).map_err(|e| format!("{e:#}"))?;
            (CabView::standard(&table.path, table.format, &ini, &main).map_err(|e| e.to_string())?, true)
        }
        Err(Unfit::Other(why)) => return Err(why),
    };
    if view.scale_x.min(view.scale_y) * SHRINK < limits(table.format).0 .0 {
        return Err("This table is already as small as VPX allows".into());
    }
    let shrunk = CabView { scale_x: view.scale_x * SHRINK, scale_y: view.scale_y * SHRINK, ..view };
    let text = |v: &CabView| [v.scale_x, v.scale_y, v.vofs].map(|n| format!("{n:.6}"));
    let small = text(&shrunk);
    let new = if standard { shrunk.settings().into_iter().map(|(k, v)| (k.to_string(), Some(v))).collect() } else { edits(&small) };
    // The table's own values, just as its file has them, or that it has none.
    let saved = values_in(&ini).filter(|_| !standard);
    let before = saved.is_none().then(|| if standard { as_in(&ini, ALL_KEYS) } else { as_in(&ini, KEYS) });
    let after = edited(&bytes_of(&path)?, &new)?;
    // The way back is on disk before anything changes.
    write_trial(backups, &Trial { table: table.path.clone(), ini: Some(path.clone()), own: saved.unwrap_or_else(|| text(&view)), small, before, standard: standard.then_some(new) }).map_err(|e| format!("Couldn't note the table's own view, so nothing was changed: {e}"))?;
    if let Err(e) = replace(&path, &after) {
        forget_trial(backups);
        return Err(format!("Couldn't write the table's settings: {e}"));
    }
    log::info!("Playfield Size & Position: {}: {} for this run", path.display(), if standard { "a standard cabinet view" } else { "10% smaller" });
    Ok(())
}

/// Ends a trial, if one is on: the table's own view goes back into its
/// settings file, unless another was saved there meanwhile (in VPX's F12
/// menu, say). Tried again at the next table's end, or the next start, if
/// the file can't be written now. A view saved during any other run is saved
/// again if VPX wrote its own as it closed.
pub fn end_trial(backups: &Path) {
    let _writing = writing();
    own_view_back(backups);
    save_again(backups);
}

fn own_view_back(backups: &Path) {
    let Some(t) = trial(backups) else {
        // Unreadable: it can't help any more, and mustn't block the next one.
        if trial_file(backups).is_file() {
            log::warn!("Playfield Size & Position: {} can't be read; dropping it", trial_file(backups).display());
            forget_trial(backups);
        }
        return;
    };
    let path = t.ini.clone().unwrap_or_else(|| table_ini(&t.table));
    if Ini::read(&path).is_ok_and(|ini| t.still_in(&ini)) {
        let back = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| edited(&b, &t.back())).and_then(|b| put_back(&path, &b).map_err(|e| e.to_string()));
        if let Err(e) = back {
            log::warn!("Playfield Size & Position: {}: couldn't put the table's own view back yet: {e}", path.display());
            return;
        }
        log::info!("Playfield Size & Position: {}: the table's own view is back", path.display());
    } else if path.is_file() && std::fs::read(&path).is_err() {
        log::warn!("Playfield Size & Position: {}: can't be read now; its own view goes back later", path.display());
        return;
    }
    forget_trial(backups);
}

/// A settings file's text; nothing if there's no file yet.
fn bytes_of(path: &Path) -> Result<Vec<u8>, String> {
    match std::fs::read(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Couldn't read the table's settings: {e}")),
        read => Ok(read.unwrap_or_default()),
    }
}

fn edited(ini: &[u8], edits: &Edits) -> Result<Vec<u8>, String> {
    let edits: Vec<_> = edits.iter().map(|(k, v)| (k.as_str(), v.as_deref())).collect();
    edit_ini(ini, VIEW_SECTION, &edits).ok_or_else(|| "The table's settings file isn't plain text".into())
}

/// Writes a settings file that had a view taken out again. One that held
/// nothing else goes: there was none before.
fn put_back(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let text = bytes.trim_ascii();
    if !text.is_empty() && !text.eq_ignore_ascii_case(format!("[{VIEW_SECTION}]").as_bytes()) {
        return replace(path, bytes);
    }
    std::fs::remove_file(path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

/// Writes `path` whole or not at all: a copy beside it, then swapped in.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("ini.rp-new");
    std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A table's name, and a number from its whole path (two folders may hold
/// tables of the same name).
pub(crate) fn table_id(table: &Path) -> String {
    let hash = table.to_string_lossy().to_lowercase().bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    format!("{} {hash:08x}", table_stem(table))
}

/// Where a table's copies go.
fn backup_dir(backups: &Path, table: &Path) -> PathBuf {
    backups.join("table-views").join(table_id(table))
}

fn keep(backups: &Path, table: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(next_copy(&backup_dir(backups, table))?, bytes)
}

/// The name for the newest copy in `dir`. Copies are numbered, so they sort
/// in order whatever the clock does.
pub(crate) fn next_copy(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let next = copies(dir, false).last().map_or(1, |(n, _)| n + 1);
    Ok(dir.join(format!("{next:04} {}.ini", jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H%M%S"))))
}

fn last_backup(backups: &Path, table: &Path) -> Option<PathBuf> {
    copies(&backup_dir(backups, table), true).pop().map(|(_, p)| p)
}

/// The copies in `dir`, oldest first; with `live`, without the undone ones.
pub(crate) fn copies(dir: &Path, live: bool) -> Vec<(u32, PathBuf)> {
    let mut out: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n = name.split(' ').next()?.parse().ok()?;
            (name.ends_with(".ini") || (!live && name.ends_with(".undone"))).then(|| (n, e.path()))
        })
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: PathBuf) -> TableFile {
        TableFile { path, format: rp_config::options::Format::V10_9, vpx: PathBuf::new() }
    }

    /// A table with nothing in it but its length, and VPX's settings beside
    /// it. Its own view is of the older kind.
    fn target(root: &Path, name: &str) -> Target {
        let path = root.join(format!("{name}.vpx"));
        let record = |tag: &[u8], data: [u8; 4]| [&8u32.to_le_bytes()[..], tag, &data].concat();
        let data = [record(b"VSM1", 0i32.to_le_bytes()), record(b"ROTF", 270f32.to_le_bytes()), record(b"BOTM", 2246f32.to_le_bytes())].concat();
        let mut f = cfb::create(&path).unwrap();
        f.create_storage("/GameStg").unwrap();
        std::io::Write::write_all(&mut f.create_stream("/GameStg/GameData").unwrap(), &data).unwrap();
        f.flush().unwrap();
        let main = root.join("main.ini");
        std::fs::write(&main, "[Player]\nBGSet = 1\nScreenWidth = 105.4\nScreenInclination = 12.5\nScreenPlayerY = 7.6\nScreenPlayerZ = 76.2\n").unwrap();
        Target { title: name.into(), table: file(path), main_ini: Some(main) }
    }

    const INI: &str = "[Player]\r\nVolume = 5\r\n[TableOverride]\r\nViewCabMode = 2\r\nViewCabRotation = 0\r\nViewCabScaleX = 1.069539\r\nViewCabScaleY = 1.069539\r\nViewCabVOfs = 0.004402\r\n";

    fn view() -> CabView {
        CabView { top: 0.0, bottom: 2246.0, scale_x: 1.069539, scale_y: 1.069539, vofs: 0.004402, window_top: 370.287964, window_bottom: 0.666, screen: 105.4, inclination: 12.5, player_y: 7.6, player_z: 76.2, format: rp_config::options::Format::V10_9 }
    }

    #[test]
    fn applies_and_undoes_step_by_step() {
        let root = std::env::temp_dir().join(format!("rp-fit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (table, backups) = (root.join("Dr. Dude v1.2.vpx"), root.join("backups"));
        let ini = root.join("Dr. Dude v1.2.ini");
        std::fs::write(&ini, INI).unwrap();
        let target = Target { title: "Dr. Dude".into(), table: file(table), main_ini: Some(root.join("none.ini")) };
        let shot = Shot::new(7, target.clone(), view(), Vec::new(), &backups);
        assert!(!shot.info(&backups).undo && shot.info(&backups).stretch == 100.0);
        assert!(undo(&backups, &target).is_err());

        assert!(shot.apply(&backups, 0.04, 0.95, 100.0).unwrap().undo);
        let first = std::fs::read_to_string(&ini).unwrap();
        assert!(first.starts_with("[Player]\r\nVolume = 5\r\n") && first != INI, "{first}");
        // The same again changes (and keeps) nothing; another mark starts
        // from the picture, not from what was applied.
        shot.apply(&backups, 0.04, 0.95, 100.0).unwrap();
        assert_eq!(copies(&backup_dir(&backups, &target.table.path), true).len(), 1);
        let said = shot.apply(&backups, 0.0, 1.0, 110.0).unwrap().message;
        assert!(said.starts_with("Saved: width 1.176 (was 1.070), length 1.070 (was 1.070)"), "{said}");
        let wide = Ini::read(&ini).unwrap();
        let n = |k: &str| wide.get(VIEW_SECTION, k).unwrap().parse::<f64>().unwrap();
        assert!((n("ViewCabScaleX") - 1.069539 * 1.1).abs() < 1e-5 && (n("ViewCabScaleY") - 1.069539).abs() < 1e-5);

        // VPX saved something else meanwhile: Undo leaves that alone.
        let edited = std::fs::read_to_string(&ini).unwrap().replace("Volume = 5", "Volume = 9");
        std::fs::write(&ini, edited).unwrap();
        assert!(undo(&backups, &target).unwrap().undo);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), first.replace("Volume = 5", "Volume = 9"));
        assert!(!undo(&backups, &target).unwrap().undo);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), INI.replace("Volume = 5", "Volume = 9"));
        // A new Apply after undoing is the one the next Undo takes back.
        shot.apply(&backups, 0.05, 0.9, 100.0).unwrap();
        assert!(!undo(&backups, &target).unwrap().undo);

        assert!(shot.apply(&backups, -0.2, 0.95, 100.0).is_err() && shot.apply(&backups, 0.0, 1.0, f64::NAN).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_trial_gives_the_table_its_own_view_back() {
        let root = std::env::temp_dir().join(format!("rp-fit-trial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (target, ini, backups) = (target(&root, "T"), root.join("T.ini"), root.join("backups"));
        std::fs::write(&ini, INI).unwrap();
        end_trial(&backups); // none on: nothing happens

        // Closed without Apply: the file is as it was, to the byte.
        start_trial(&backups, &target).unwrap();
        assert!(std::fs::read_to_string(&ini).unwrap().contains("ViewCabScaleY = 0.962585\r\n"));
        let small = CabView { scale_x: 0.962585, scale_y: 0.962585, ..view() };
        let shot = Shot::new(1, target.clone(), small, Vec::new(), &backups);
        let info = shot.info(&backups);
        assert!(info.trial && info.top > 3.0 && info.bottom < 97.0 && !info.undo, "{info:?}");
        // Started again while one is on: still from the table's own view.
        start_trial(&backups, &target).unwrap();
        assert_eq!(numbers(&trial(&backups).unwrap().own).unwrap()[0], 1.069539);
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), INI);
        assert!(!trial_file(&backups).exists());

        // Applied: that stays when the table closes, and Undo goes back to
        // the table's own view, not the trial's.
        start_trial(&backups, &target).unwrap();
        shot.apply(&backups, info.top / 100.0 + 0.02, info.bottom / 100.0, 100.0).unwrap();
        let applied = std::fs::read_to_string(&ini).unwrap();
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), applied);
        undo(&backups, &target).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), INI);

        // VPX wrote the trial's view back as it closed: what was applied wins.
        start_trial(&backups, &target).unwrap();
        let shrunk = std::fs::read_to_string(&ini).unwrap();
        shot.apply(&backups, info.top / 100.0 + 0.02, info.bottom / 100.0, 100.0).unwrap();
        std::fs::write(&ini, &shrunk).unwrap();
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), applied);
        undo(&backups, &target).unwrap();

        // A note cut short doesn't block the next trial.
        std::fs::write(trial_file(&backups), "{").unwrap();
        start_trial(&backups, &target).unwrap();
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), INI);

        // Another view saved in VPX during the trial is left alone.
        start_trial(&backups, &target).unwrap();
        let f12 = INI.replace("1.069539", "1.2");
        std::fs::write(&ini, &f12).unwrap();
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), f12);
        assert!(!trial_file(&backups).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_view_saved_during_a_game_outlives_it() {
        let root = std::env::temp_dir().join(format!("rp-fit-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (target, ini, backups) = (target(&root, "T"), root.join("T.ini"), root.join("backups"));
        let now = || std::fs::read_to_string(&ini).unwrap();
        let shot = Shot::new(1, target.clone(), view(), Vec::new(), &backups);
        // Applied twice, and VPX wrote what it started with as it closed,
        // with an option changed meanwhile: the last Apply goes back in.
        std::fs::write(&ini, INI).unwrap();
        shot.apply(&backups, 0.05, 0.9, 100.0).unwrap();
        shot.apply(&backups, 0.04, 0.95, 110.0).unwrap();
        let applied = now();
        std::fs::write(&ini, INI.replace("Volume = 5", "Volume = 9")).unwrap();
        end_trial(&backups);
        assert_eq!(now(), applied.replace("Volume = 5", "Volume = 9"));
        assert!(!saved_file(&backups).exists());
        // Undone in the next run, and VPX wrote the applied one back.
        std::fs::write(&ini, &applied).unwrap();
        undo(&backups, &target).unwrap();
        let undone = now();
        std::fs::write(&ini, &applied).unwrap();
        end_trial(&backups);
        assert!(undone != applied && now() == undone);
        // VPX wrote nothing: as applied. Later edits by hand stay.
        std::fs::write(&ini, INI).unwrap();
        shot.apply(&backups, 0.04, 0.95, 110.0).unwrap();
        end_trial(&backups);
        assert_eq!(now(), applied);
        std::fs::write(&ini, INI).unwrap();
        end_trial(&backups);
        assert_eq!(now(), INI);
        // Another view, or window, saved in F12 meanwhile stays.
        for f12 in [INI.replace("1.069539", "1.2"), format!("{INI}ViewCabWindowTop = 300\r\n")] {
            std::fs::write(&ini, INI).unwrap();
            shot.apply(&backups, 0.04, 0.95, 100.0).unwrap();
            std::fs::write(&ini, &f12).unwrap();
            end_trial(&backups);
            assert_eq!(now(), f12);
        }
        // No settings file at the start, and VPX took ours away.
        std::fs::remove_file(&ini).unwrap();
        shot.apply(&backups, 0.04, 0.95, 100.0).unwrap();
        let applied = now();
        std::fs::remove_file(&ini).unwrap();
        end_trial(&backups);
        assert_eq!(now(), applied);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_table_with_an_older_view_gets_a_standard_one() {
        let root = std::env::temp_dir().join(format!("rp-fit-old-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (target, ini, backups) = (target(&root, "Old"), root.join("Old.ini"), root.join("backups"));
        const OPTIONS: &str = "[TableOption]\r\nReplay = 2.000000\r\n";
        let old = "[TableOverride]\r\nViewCabMode = 0\r\nViewCabScaleX = 1.3\r\nViewCabScaleY = 1.2\r\nViewCabLayback = 50\r\n";
        // Without a settings file, with one that has no view, and with an
        // older kind saved in it.
        for own in [None, Some(OPTIONS), Some(old)] {
            let _ = std::fs::remove_file(&ini);
            if let Some(own) = own {
                std::fs::write(&ini, own).unwrap();
            }
            let now = || std::fs::read_to_string(&ini).ok();
            // What the settings come to: Undo may leave an emptied section.
            let same = || now().unwrap_or_default().replace("\r\n[TableOverride]\r\n", "").replace("[TableOverride]\r\n", "") == own.unwrap_or_default().replace("[TableOverride]\r\n", "");
            assert_eq!(view_of(&target), Err(Unfit::Old));

            // Closed without Apply: as it was.
            start_trial(&backups, &target).unwrap();
            let small = view_of(&target).unwrap();
            assert!((small.scale_x - 0.9).abs() < 1e-9 && (small.scale_y - 0.9).abs() < 1e-9, "{small:?}");
            let shot = Shot::new(1, target.clone(), small, Vec::new(), &backups);
            let info = shot.info(&backups);
            assert!(info.trial && info.standard && info.top > 3.0 && info.bottom < 97.0, "{info:?}");
            end_trial(&backups);
            assert!(same(), "{:?}", now());
            assert_eq!(ini.is_file(), own.is_some());

            // Applied after it closed: the whole view is saved, and Undo
            // takes it out again.
            shot.apply(&backups, info.top / 100.0, info.bottom / 100.0, 100.0).unwrap();
            assert!((view_of(&target).unwrap().scale_y - 1.0).abs() < 1e-4);
            assert!(!undo(&backups, &target).unwrap().undo && same(), "{:?}", now());

            // Applied during the run: it stays, also if VPX writes the
            // trial's view back as it closes.
            start_trial(&backups, &target).unwrap();
            let trial_text = std::fs::read(&ini).unwrap();
            shot.apply(&backups, info.top / 100.0, info.bottom / 100.0, 100.0).unwrap();
            let applied = view_of(&target).unwrap();
            std::fs::write(&ini, trial_text).unwrap();
            end_trial(&backups);
            assert_eq!(view_of(&target).unwrap(), applied);
            assert!(!undo(&backups, &target).unwrap().undo && same(), "{:?}", now());

            // Undone during the run, and VPX writes the trial's back.
            start_trial(&backups, &target).unwrap();
            let trial_text = std::fs::read(&ini).unwrap();
            shot.apply(&backups, info.top / 100.0, info.bottom / 100.0, 100.0).unwrap();
            undo(&backups, &target).unwrap();
            std::fs::write(&ini, trial_text).unwrap();
            end_trial(&backups);
            assert!(same(), "{:?}", now());

            // Its window changed in F12 and saved there: that stays.
            start_trial(&backups, &target).unwrap();
            let f12 = now().unwrap().replace("ViewCabWindowBot = 0.000000", "ViewCabWindowBot = 30.000000");
            std::fs::write(&ini, &f12).unwrap();
            end_trial(&backups);
            assert_eq!(now().unwrap(), f12);
            // Saved there as it was: VPX drops what only the older kinds have.
            let _ = std::fs::remove_file(&ini);
            if let Some(own) = own {
                std::fs::write(&ini, own).unwrap();
            }
            start_trial(&backups, &target).unwrap();
            std::fs::write(&ini, now().unwrap().replace("ViewCabLayback = 50\r\n", "")).unwrap();
            end_trial(&backups);
            assert_eq!(now().unwrap_or_default().contains("ViewCabLayback = 50"), own == Some(old));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_view_changed_since_the_start_is_refused() {
        let root = std::env::temp_dir().join(format!("rp-fit-started-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.ini"), INI).unwrap();
        let target = target(&root, "a");
        let hour = std::time::Duration::from_secs(3600);
        assert_eq!(running_view(&target, SystemTime::now() - hour), Err(Unfit::Other(CHANGED.into())));
        assert!(running_view(&target, SystemTime::now() + hour).is_ok());
        // A run's later pictures go by its first one's view: our own changes
        // don't end that, anyone else's do.
        let started = SystemTime::now() - hour;
        let mut shot = Shot::new(5000, target.clone(), view(), Vec::new(), &root);
        assert!(shot.check(started).is_err());
        shot.wrote();
        assert!(shot.check(started).is_ok());
        let later = std::fs::File::options().write(true).open(root.join("a.ini")).unwrap();
        later.set_modified(SystemTime::now() + hour).unwrap();
        assert!(shot.check(started).is_err());
        assert!(shot.of_run(&target, 4000) && !shot.of_run(&target, 6000));
        assert!(supported(Path::new("x.VPX")) && !supported(Path::new("x.vpz")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
