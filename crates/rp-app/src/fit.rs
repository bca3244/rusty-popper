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
//! The rest runs on the web server's request threads: small files
//! only, and nothing the menu needs.

use crate::tableopts::TableFile;
use rp_config::view::{limits, set_ini_values, CabView, VIEW_SECTION};
use rp_config::vpx::{table_stem, Ini};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

/// The view values Apply changes (and Undo puts back).
const KEYS: [&str; 3] = ["ViewCabScaleX", "ViewCabScaleY", "ViewCabVOfs"];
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

/// The view the running table was started with. `started` is when it was
/// launched: a settings file changed since then no longer describes what's
/// on the screen.
pub fn running_view(target: &Target, started: SystemTime) -> Result<CabView, String> {
    let path = target.table.ini();
    if modified(&path).is_some_and(|t| t > started) {
        return Err(CHANGED.into());
    }
    let own = if path.is_file() { Ini::read(&path).map_err(|e| format!("{e:#}"))? } else { Ini::default() };
    let main = Ini::read(target.main_ini.as_ref().ok_or("This table can't be fitted")?).map_err(|e| format!("{e:#}"))?;
    CabView::read(&target.table.path, target.table.format, &own, &main).map_err(|e| {
        log::warn!("Playfield Size & Position: {}: {e:#}", target.table.path.display());
        e.to_string()
    })
}

impl Info {
    /// A table with no picture yet.
    pub fn of(target: &Target, backups: &Path) -> Info {
        Info { title: target.title.clone(), stretch: 100.0, bottom: 100.0, trial: trial_of(backups, &target.table.path).is_some(), undo: last_backup(backups, &target.table.path).is_some(), ..Info::default() }
    }
}

impl Shot {
    pub fn new(id: u64, target: Target, view: CabView, jpeg: Vec<u8>, backups: &Path) -> Shot {
        let own = trial_of(backups, &target.table.path).and_then(|t| {
            let [x, y, v] = numbers(&t.own)?;
            Some(CabView { scale_x: x, scale_y: y, vofs: v, ..view })
        });
        Shot { id, run: id, written: None, target, own: own.unwrap_or(view), view, jpeg }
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
        let before = std::fs::read(&path).map_err(|e| format!("Couldn't read the table's settings: {e}"))?;
        let values = [v.scale_x, v.scale_y, v.vofs].map(|n| format!("{n:.6}"));
        let after = with_values(&before, &values)?;
        // The copy kept is of the table's own view, not a trial's.
        let trial = trial_of(backups, &self.target.table.path);
        let own = match &trial {
            Some(t) => with_values(&before, &t.own)?,
            None => before.clone(),
        };
        if after != own {
            keep(backups, &self.target.table.path, &own).map_err(|e| format!("Couldn't back up the table's settings, so nothing was changed: {e}"))?;
        }
        if after != before {
            replace(&path, &after).map_err(|e| format!("Couldn't write the table's settings: {e}"))?;
        }
        if let Some(t) = trial {
            keep_own(backups, t, &values);
        }
        log::info!("Playfield Size & Position: {}: scale {} x {}, vertical offset {} (was {:.6} x {:.6}, {:.6})", path.display(), values[0], values[1], values[2], self.own.scale_x, self.own.scale_y, self.own.vofs);
        Ok(Change {
            message: format!(
                "Saved: width {:.3} (was {:.3}), length {:.3} (was {:.3}), offset {:.2} (was {:.2}). Restart the table to see it.",
                v.scale_x, self.own.scale_x, v.scale_y, self.own.scale_y, v.vofs, self.own.vofs
            ),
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
    let mut values: [String; 3] = Default::default();
    for (v, k) in values.iter_mut().zip(KEYS) {
        *v = old.get(VIEW_SECTION, k).ok_or("The backup has no saved view")?.to_string();
    }
    let path = target.table.ini();
    let before = std::fs::read(&path).map_err(|e| format!("Couldn't read the table's settings: {e}"))?;
    replace(&path, &with_values(&before, &values)?).map_err(|e| format!("Couldn't write the table's settings: {e}"))?;
    if let Some(t) = trial_of(backups, &target.table.path) {
        keep_own(backups, t, &values);
    }
    // Kept, but no longer the one to go back to.
    std::fs::rename(&kept, kept.with_extension("ini.undone")).map_err(|e| format!("Undone, but the backup couldn't be renamed: {e}"))?;
    log::info!("Playfield Size & Position: {}: back to scale {} x {}, vertical offset {}", path.display(), values[0], values[1], values[2]);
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
    if let Err(e) = write_trial(backups, &t) {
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

fn numbers(values: &[String; 3]) -> Option<[f64; 3]> {
    let [a, b, c] = values;
    Some([a.parse().ok()?, b.parse().ok()?, c.parse().ok()?])
}

fn saved_values(path: &Path) -> Option<[String; 3]> {
    let ini = Ini::read(path).ok()?;
    let [a, b, c] = KEYS.map(|k| ini.get(VIEW_SECTION, k).map(str::to_string));
    Some([a?, b?, c?])
}

/// Makes `table` 10% smaller for its next run. `end_trial` puts its own
/// view back.
pub fn start_trial(backups: &Path, table: &TableFile) -> Result<(), String> {
    end_trial(backups);
    let _writing = writing();
    if trial_file(backups).exists() {
        return Err("Another table's own view couldn't be put back yet".into());
    }
    let path = table.ini();
    let own = saved_values(&path).ok_or("This table has no saved cabinet view yet. In the table, press F12 and save its view once")?;
    let [x, y, v] = numbers(&own).ok_or("This table's saved view can't be read")?;
    if x.min(y) * SHRINK < limits(table.format).0 .0 {
        return Err("This table is already as small as VPX allows".into());
    }
    let small = [x * SHRINK, y * SHRINK, v].map(|n| format!("{n:.6}"));
    let before = std::fs::read(&path).map_err(|e| format!("Couldn't read the table's settings: {e}"))?;
    let after = with_values(&before, &small)?;
    // The way back is on disk before anything changes.
    write_trial(backups, &Trial { table: table.path.clone(), ini: Some(path.clone()), own, small }).map_err(|e| format!("Couldn't note the table's own view, so nothing was changed: {e}"))?;
    if let Err(e) = replace(&path, &after) {
        forget_trial(backups);
        return Err(format!("Couldn't write the table's settings: {e}"));
    }
    log::info!("Playfield Size & Position: {}: 10% smaller for this run", path.display());
    Ok(())
}

/// Ends a trial, if one is on: the table's own view goes back into its
/// settings file, unless another was saved there meanwhile (in VPX's F12
/// menu, say). Tried again at the next table's end, or the next start, if
/// the file can't be written now.
pub fn end_trial(backups: &Path) {
    let _writing = writing();
    let Some(t) = trial(backups) else {
        // Unreadable: it can't help any more, and mustn't block the next one.
        if trial_file(backups).is_file() {
            log::warn!("Playfield Size & Position: {} can't be read; dropping it", trial_file(backups).display());
            forget_trial(backups);
        }
        return;
    };
    let path = t.ini.clone().unwrap_or_else(|| table_ini(&t.table));
    let now = saved_values(&path).and_then(|v| numbers(&v));
    let ours = now.zip(numbers(&t.small)).is_some_and(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4));
    if ours {
        let back = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| with_values(&b, &t.own)).and_then(|b| replace(&path, &b).map_err(|e| e.to_string()));
        if let Err(e) = back {
            log::warn!("Playfield Size & Position: {}: couldn't put the table's own view back yet: {e}", path.display());
            return;
        }
        log::info!("Playfield Size & Position: {}: the table's own view is back", path.display());
    } else if path.is_file() && now.is_none() && std::fs::read(&path).is_err() {
        log::warn!("Playfield Size & Position: {}: can't be read now; its own view goes back later", path.display());
        return;
    }
    forget_trial(backups);
}

fn with_values(ini: &[u8], values: &[String; 3]) -> Result<Vec<u8>, String> {
    let pairs: Vec<(&str, String)> = KEYS.into_iter().zip(values.iter().cloned()).collect();
    set_ini_values(ini, VIEW_SECTION, &pairs).ok_or_else(|| "The table's settings file has no saved view to change".into())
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

    const INI: &str = "[Player]\r\nVolume = 5\r\n[TableOverride]\r\nViewCabScaleX = 1.069539\r\nViewCabScaleY = 1.069539\r\nViewCabVOfs = 0.004402\r\n";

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
        let (table, ini, backups) = (root.join("T.vpx"), root.join("T.ini"), root.join("backups"));
        let target = Target { title: "T".into(), table: file(table.clone()), main_ini: Some(root.join("none.ini")) };
        std::fs::write(&ini, INI).unwrap();
        end_trial(&backups); // none on: nothing happens

        // Closed without Apply: the file is as it was, to the byte.
        start_trial(&backups, &file(table.clone())).unwrap();
        assert!(std::fs::read_to_string(&ini).unwrap().contains("ViewCabScaleY = 0.962585\r\n"));
        let small = CabView { scale_x: 0.962585, scale_y: 0.962585, ..view() };
        let shot = Shot::new(1, target.clone(), small, Vec::new(), &backups);
        let info = shot.info(&backups);
        assert!(info.trial && info.top > 3.0 && info.bottom < 97.0 && !info.undo, "{info:?}");
        // Started again while one is on: still from the table's own view.
        start_trial(&backups, &file(table.clone())).unwrap();
        assert_eq!(numbers(&trial(&backups).unwrap().own).unwrap()[0], 1.069539);
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), INI);
        assert!(!trial_file(&backups).exists());

        // Applied: that stays when the table closes, and Undo goes back to
        // the table's own view, not the trial's.
        start_trial(&backups, &file(table.clone())).unwrap();
        shot.apply(&backups, info.top / 100.0 + 0.02, info.bottom / 100.0, 100.0).unwrap();
        let applied = std::fs::read_to_string(&ini).unwrap();
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), applied);
        undo(&backups, &target).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), INI);

        // VPX wrote the trial's view back as it closed: what was applied wins.
        start_trial(&backups, &file(table.clone())).unwrap();
        let shrunk = std::fs::read_to_string(&ini).unwrap();
        shot.apply(&backups, info.top / 100.0 + 0.02, info.bottom / 100.0, 100.0).unwrap();
        std::fs::write(&ini, &shrunk).unwrap();
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), applied);
        undo(&backups, &target).unwrap();

        // A note cut short doesn't block the next trial.
        std::fs::write(trial_file(&backups), "{").unwrap();
        start_trial(&backups, &file(table.clone())).unwrap();
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), INI);

        // Another view saved in VPX during the trial is left alone.
        start_trial(&backups, &file(table.clone())).unwrap();
        let f12 = INI.replace("1.069539", "1.2");
        std::fs::write(&ini, &f12).unwrap();
        end_trial(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), f12);
        assert!(!trial_file(&backups).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_view_changed_since_the_start_is_refused() {
        let root = std::env::temp_dir().join(format!("rp-fit-started-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.ini"), INI).unwrap();
        let target = Target { title: "A".into(), table: file(root.join("a.vpx")), main_ini: Some(root.join("main.ini")) };
        std::fs::write(target.main_ini.as_ref().unwrap(), "[Player]\nBGSet=1\n").unwrap();
        let hour = std::time::Duration::from_secs(3600);
        assert!(running_view(&target, SystemTime::now() - hour).unwrap_err().contains("Restart the table"));
        assert!(!running_view(&target, SystemTime::now() + hour).unwrap_err().contains("Restart the table"));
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
