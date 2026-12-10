//! Access to Popper's PUPDatabase.db (Games, Emulators, Playlists).
//!
//! Reading uses a temp copy opened read-only, so a running PinUpMenu or VPin
//! Studio is never locked. The only writes are play statistics, through
//! [`StatsWriter`], which backs the DB up first.

use anyhow::{Context, Result};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct Emulator {
    pub id: i64,
    pub name: String,
    pub media_dir: Option<PathBuf>,
    /// Folder holding the table files (DirGames).
    pub games_dir: Option<PathBuf>,
    pub roms_dir: Option<PathBuf>,
    /// The emulator's own folder ([DIREMU] in scripts).
    pub launch_dir: Option<PathBuf>,
    pub launch_script: String,
    pub post_script: String,
    /// Screen numbers (Popper slots) that keep showing media while a game runs.
    pub keep_displays: Vec<u32>,
    /// Popper's "process name" for the emulator, when the Emulators table has
    /// that column and it is filled in. An extra way to spot the game process.
    pub process_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub id: i64,
    pub emu_id: i64,
    pub name: String,
    pub display: String,
    pub file_name: String,
    pub manufacturer: Option<String>,
    pub year: Option<i64>,
    pub players: Option<i64>,
    pub rom: Option<String>,
    pub alt_exe: Option<String>,
    /// LaunchCustomVar ([CUSTOM1] in scripts), CUSTOM2, CUSTOM3.
    pub custom: [Option<String>; 3],
    pub alt_mode: Option<String>,
    /// Popper's TAGS, split on commas (e.g. VR, nFozzy, Fleep).
    pub tags: Vec<String>,
    /// Popper's "My Rating", 1 to 5 stars; 0 when the game has none.
    pub rating: u8,
}

/// A Popper playlist: either a SQL query over Games or a manual list.
#[derive(Debug, Clone, PartialEq)]
pub struct Playlist {
    pub id: i64,
    /// What Popper shows: PlayDisplay, else PlayName.
    pub name: String,
    /// Set for SQL playlists (PlayListType 1).
    pub sql: Option<String>,
    /// Media name (PlayLists.Logo) under POPMedia\Default, e.g. `pl_Music`.
    pub logo: Option<String>,
    /// The playlist this one sits in (its PlayListID); `None` only for
    /// Popper's Home list.
    pub parent: Option<i64>,
}

/// A PlayLists row as read, before the hidden ones are left out.
struct PlaylistRow {
    pl: Playlist,
    visible: bool,
    /// PlayListParent as stored (-1 marks Popper's Home list).
    parent: Option<i64>,
}

/// Popper's Home list, the one its menu opens in: PlayListID 0 (Popper's
/// own queries name it so), else the row whose parent is -1.
fn home_index(rows: &[PlaylistRow]) -> Option<usize> {
    rows.iter().position(|r| r.pl.id == 0).or_else(|| rows.iter().position(|r| r.parent == Some(-1)))
}

/// The playlists Popper can show, Home first, then the rest in the rows'
/// order. Popper reaches a playlist only through its parent ("where
/// PlayListID = X or PlayListParent = X and Visible = 1"), so a playlist is
/// shown when it is visible and its parents, all the way up to Home, are
/// too. One whose chain of parents never reaches Home is never shown. Home
/// is always there (made up when the database has none).
fn shown_playlists(rows: Vec<PlaylistRow>) -> Vec<Playlist> {
    use std::collections::HashMap;
    let home = home_index(&rows);
    let home_id = home.map_or(0, |i| rows[i].pl.id);
    let by_id: HashMap<i64, &PlaylistRow> = rows.iter().enumerate().filter(|(i, _)| Some(*i) != home).map(|(_, r)| (r.pl.id, r)).collect();
    let shown = |r: &PlaylistRow| {
        let mut cur = r;
        // Bounded, so a loop of parents in a broken database can't hang us.
        for _ in 0..=by_id.len() {
            if !cur.visible {
                return false;
            }
            match cur.parent {
                Some(p) if p == home_id => return true,
                Some(p) => match by_id.get(&p) {
                    Some(up) if up.pl.id != cur.pl.id => cur = up,
                    _ => return false,
                },
                None => return false,
            }
        }
        false
    };
    let mut out = vec![match home {
        Some(i) => Playlist { parent: None, ..rows[i].pl.clone() },
        None => Playlist { id: 0, name: "Home".into(), sql: None, logo: None, parent: None },
    }];
    out.extend(rows.iter().enumerate().filter(|(i, r)| Some(*i) != home && r.pl.id != home_id && shown(r)).map(|(_, r)| Playlist { parent: r.parent, ..r.pl.clone() }));
    out
}

/// One row of PinUPFunctions: a menu action and its keyboard / joystick binding.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub index: i64,
    pub name: String,
    /// Windows virtual-key code, if bound.
    pub key: Option<i64>,
    /// 0-based joystick button (Popper numbering), if bound.
    pub joy_button: Option<i64>,
    pub active: bool,
}

/// SQLite columns are loosely typed; Popper stores some numbers as text.
fn opt_int(v: rusqlite::types::Value) -> Option<i64> {
    use rusqlite::types::Value::*;
    match v {
        Integer(i) => Some(i),
        Real(f) => Some(f as i64),
        Text(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn opt_text(v: rusqlite::types::Value) -> Option<String> {
    use rusqlite::types::Value::*;
    match v {
        Text(s) if !s.trim().is_empty() => Some(s),
        Integer(i) => Some(i.to_string()),
        _ => None,
    }
}

/// A Visible flag as Popper may have stored it: a number (any non-zero,
/// Delphi's -1 included) or text ("1", "True", "yes"). Empty means hidden.
fn is_on(v: rusqlite::types::Value) -> bool {
    use rusqlite::types::Value::*;
    match v {
        Integer(i) => i != 0,
        Real(f) => f != 0.0,
        Text(s) => {
            let t = s.trim().to_ascii_lowercase();
            matches!(t.as_str(), "true" | "yes" | "y" | "t") || t.parse::<f64>().is_ok_and(|n| n != 0.0)
        }
        _ => false,
    }
}

/// Collects the usable rows of a query, logging how many were skipped.
fn keep_good<T>(rows: impl Iterator<Item = rusqlite::Result<Option<T>>>, table: &str) -> rusqlite::Result<Vec<T>> {
    let mut out = Vec::new();
    let mut skipped = 0;
    for row in rows {
        match row? {
            Some(v) => out.push(v),
            None => skipped += 1,
        }
    }
    if skipped > 0 {
        log::warn!("{table}: skipped {skipped} row(s) with missing required values");
    }
    Ok(out)
}

pub struct PopperDb {
    /// `None` only while dropping (the connection must close before the copy
    /// can be deleted on Windows).
    conn: Option<Connection>,
    copy: PathBuf,
}

/// Distinguishes the temp copies one process makes (it re-reads the DB when
/// Popper's tools change it).
static COPY_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Prefix of the temp files this crate creates, for cleaning up stale ones.
pub const TEMP_PREFIX: &str = "rusty-popper-";

/// How long a snapshot waits for a writer to finish with the live DB.
const SNAPSHOT_WAIT: Duration = Duration::from_secs(5);

/// Consistent snapshot of the live DB at `dest`, never a half-written file.
/// SQLite's backup copies every page in one step, under one read
/// transaction (so after any writer is done, and with no write in between),
/// as VACUUM INTO did, but without rebuilding every table and index.
fn snapshot(live: &Path, dest: &Path) -> Result<()> {
    let _ = std::fs::remove_file(dest);
    let what = || format!("snapshotting {} to {}", live.display(), dest.display());
    let src = Connection::open_with_flags(live, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("opening {}", live.display()))?;
    src.busy_timeout(SNAPSHOT_WAIT)?;
    let mut dst = Connection::open(dest).with_context(what)?;
    // A throwaway copy: no journal, no waiting for the disk.
    dst.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;").with_context(what)?;
    let backup = Backup::new(&src, &mut dst).with_context(what)?;
    let deadline = Instant::now() + SNAPSHOT_WAIT;
    loop {
        match backup.step(-1).with_context(what)? {
            StepResult::Done => return Ok(()),
            // A writer holds the file: wait for it, as a reader would.
            StepResult::Busy | StepResult::Locked if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            StepResult::Busy | StepResult::Locked => anyhow::bail!("{}: the database stayed busy", what()),
            // More (not with -1) or anything newer: step again.
            _ => {}
        }
    }
}

impl PopperDb {
    pub fn open_copy(live: &Path) -> Result<Self> {
        let seq = COPY_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let copy = std::env::temp_dir().join(format!("{TEMP_PREFIX}{}-{seq}.db", std::process::id()));
        if let Err(e) = snapshot(live, &copy) {
            // Fall back to a plain file copy (e.g. a DB SQLite refuses to vacuum).
            log::warn!("{e:#}; falling back to a file copy");
            let _ = std::fs::remove_file(&copy);
            std::fs::copy(live, &copy)
                .with_context(|| format!("copying {} to {}", live.display(), copy.display()))?;
        }
        let conn = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self { conn: Some(conn), copy })
    }

    fn conn(&self) -> &Connection {
        self.conn.as_ref().expect("connection open until drop")
    }

    fn has_column(&self, table: &str, column: &str) -> bool {
        let found = || -> rusqlite::Result<bool> {
            let mut st = self.conn().prepare(&format!("PRAGMA table_info({table})"))?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                if r.get::<_, String>(1)?.eq_ignore_ascii_case(column) {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        found().unwrap_or(false)
    }

    pub fn emulators(&self) -> Result<Vec<Emulator>> {
        // ProcessName is not in every Popper version's schema.
        let process = if self.has_column("Emulators", "ProcessName") { "ProcessName" } else { "NULL" };
        let mut st = self.conn().prepare(&format!(
            "SELECT EMUID, EmuName, DirMedia, DirGames, DirRoms, EmuLaunchDir, LaunchScript, PostScript, KeepDisplays, {process}
             FROM Emulators WHERE Visible = 1 ORDER BY EMUID"
        ))?;
        let rows = st.query_map([], |r| {
            let Some(id) = opt_int(r.get(0)?) else { return Ok(None) };
            Ok(Some(Emulator {
                id,
                name: opt_text(r.get(1)?).unwrap_or_else(|| format!("Emulator {id}")),
                media_dir: opt_text(r.get(2)?).map(PathBuf::from),
                games_dir: opt_text(r.get(3)?).map(PathBuf::from),
                roms_dir: opt_text(r.get(4)?).map(PathBuf::from),
                launch_dir: opt_text(r.get(5)?).map(PathBuf::from),
                launch_script: opt_text(r.get(6)?).unwrap_or_default(),
                post_script: opt_text(r.get(7)?).unwrap_or_default(),
                keep_displays: opt_text(r.get(8)?)
                    .map(|s| s.split(',').filter_map(|n| n.trim().parse().ok()).collect())
                    .unwrap_or_default(),
                process_name: opt_text(r.get(9)?).map(|s| s.trim().to_string()),
            }))
        })?;
        Ok(keep_good(rows, "Emulators")?)
    }

    pub fn games(&self) -> Result<Vec<Game>> {
        // Popper keeps "My Rating" in GameRating; not every schema has it.
        let rating = ["GameRating", "Rating"].into_iter().find(|c| self.has_column("Games", c)).unwrap_or("NULL");
        let mut st = self.conn().prepare(&format!(
            "SELECT GameID, EMUID, GameName, COALESCE(NULLIF(TRIM(GameDisplay), ''), GameName), GameFileName,
                    Manufact, GameYear, NumPlayers, ROM, ALTEXE, LaunchCustomVar, CUSTOM2, CUSTOM3, AltRunMode, TAGS, {rating}
             FROM Games WHERE Visible = 1
             ORDER BY COALESCE(NULLIF(TRIM(GameDisplay), ''), GameName) COLLATE NOCASE"
        ))?;
        let rows = st.query_map([], |r| {
            // A row without an id, emulator, name or file can't be shown or
            // launched: skip it rather than fail the whole query.
            let (Some(id), Some(emu_id), Some(name), Some(file_name)) =
                (opt_int(r.get(0)?), opt_int(r.get(1)?), opt_text(r.get(2)?), opt_text(r.get(4)?))
            else {
                return Ok(None);
            };
            Ok(Some(Game {
                id,
                emu_id,
                display: opt_text(r.get(3)?).unwrap_or_else(|| name.clone()),
                name,
                file_name,
                manufacturer: opt_text(r.get(5)?),
                year: opt_int(r.get(6)?),
                players: opt_int(r.get(7)?),
                rom: opt_text(r.get(8)?),
                alt_exe: opt_text(r.get(9)?),
                custom: [opt_text(r.get(10)?), opt_text(r.get(11)?), opt_text(r.get(12)?)],
                alt_mode: opt_text(r.get(13)?),
                tags: opt_text(r.get(14)?)
                    .map(|t| t.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect())
                    .unwrap_or_default(),
                rating: opt_int(r.get(15)?).map_or(0, |n| n.clamp(0, 5) as u8),
            }))
        })?;
        Ok(keep_good(rows, "Games")?)
    }

    /// The playlists Popper shows (see `shown_playlists`), in its display order.
    /// Popper's playlists, Home first (see `shown_playlists`), the rest in
    /// Popper's order: DisplayOrder, then PlayDisplay.
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let display = if self.has_column("PlayLists", "PlayDisplay") { "PlayDisplay" } else { "NULL" };
        let order = if self.has_column("PlayLists", "DisplayOrder") { "DisplayOrder, " } else { "" };
        let mut st = self.conn().prepare(&format!(
            "SELECT PlayListID, {display}, PlayName, PlayListType, PlayListSQL, Logo, Visible, PlayListParent FROM PlayLists
             ORDER BY {order}{display}"
        ))?;
        let rows = st.query_map([], |r| {
            Ok(PlaylistRow {
                pl: Playlist {
                    // A row without a usable id is dropped below, not the whole list.
                    id: opt_int(r.get(0)?).unwrap_or(i64::MIN),
                    name: opt_text(r.get(1)?).or_else(|| opt_text(r.get(2).ok()?)).unwrap_or_else(|| "Playlist".into()),
                    sql: if opt_int(r.get(3)?) == Some(1) { opt_text(r.get(4)?) } else { None },
                    logo: opt_text(r.get(5)?),
                    parent: None,
                },
                visible: is_on(r.get(6)?),
                parent: opt_int(r.get(7)?),
            })
        })?;
        let rows: Vec<PlaylistRow> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(shown_playlists(rows.into_iter().filter(|r| r.pl.id != i64::MIN).collect()))
    }

    /// GameIDs in a playlist, in Popper's order. SQL playlists run their
    /// query (on the read-only copy), in its order; manual ones list their
    /// PlayListDetails games by name (GameDisplay), as Popper does.
    pub fn playlist_games(&self, pl: &Playlist) -> Result<Vec<i64>> {
        let mut ids = Vec::new();
        match &pl.sql {
            Some(sql) => {
                let mut st = self.conn().prepare(sql).with_context(|| format!("playlist {:?} query", pl.name))?;
                let col = (0..st.column_count())
                    .find(|&i| st.column_name(i).is_ok_and(|n| n.eq_ignore_ascii_case("GameID")))
                    .ok_or_else(|| anyhow::anyhow!("playlist {:?} query has no GameID column", pl.name))?;
                let mut rows = st.query([])?;
                while let Some(r) = rows.next()? {
                    if let Some(id) = opt_int(r.get(col)?) {
                        if !ids.contains(&id) {
                            ids.push(id);
                        }
                    }
                }
            }
            None => {
                let mut st = self.conn().prepare(
                    "SELECT pd.GameID FROM PlayListDetails pd JOIN Games g ON g.GameID = pd.GameID
                     WHERE pd.PlayListID = ?1 ORDER BY COALESCE(NULLIF(TRIM(g.GameDisplay), ''), g.GameName) COLLATE NOCASE",
                )?;
                let rows = st.query_map([pl.id], |r| Ok(opt_int(r.get(0)?)))?;
                for id in rows.filter_map(|id| id.transpose()) {
                    let id = id?;
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
        }
        Ok(ids)
    }

    /// Popper's menu rotation (GlobalSettings.ThumbRotate, degrees clockwise):
    /// how the wheel is turned to face the player on a rotated playfield.
    pub fn menu_rotation(&self) -> Result<i32> {
        let v: rusqlite::types::Value = self.conn().query_row("SELECT ThumbRotate FROM GlobalSettings LIMIT 1", [], |r| r.get(0))?;
        Ok(opt_int(v).unwrap_or(0) as i32)
    }

    /// Popper's Global Config scripts (GlobalSettings.StartupBatch and
    /// CloseBatch): run when the menu starts and when it closes. Empty when
    /// not set or not in this database.
    pub fn global_scripts(&self) -> (String, String) {
        let get = |col: &str| -> String {
            if !self.has_column("GlobalSettings", col) {
                return String::new();
            }
            self.conn()
                .query_row(&format!("SELECT {col} FROM GlobalSettings LIMIT 1"), [], |r| r.get::<_, rusqlite::types::Value>(0))
                .ok()
                .and_then(opt_text)
                .unwrap_or_default()
        };
        (get("StartupBatch"), get("CloseBatch"))
    }

    pub fn functions(&self) -> Result<Vec<Function>> {
        let mut st = self.conn().prepare(
            "SELECT fIndex, Descript, CntrlCodes, JoyCodes, Active FROM PinUPFunctions ORDER BY fIndex",
        )?;
        let rows = st.query_map([], |r| {
            let Some(index) = opt_int(r.get(0)?) else { return Ok(None) };
            Ok(Some(Function {
                index,
                name: opt_text(r.get(1)?).unwrap_or_default(),
                key: opt_int(r.get(2)?).filter(|k| *k > 0),
                // Popper stores 0-based buttons, with 99 standing for button 0 and -1 for none.
                joy_button: opt_int(r.get(3)?).filter(|b| *b >= 0).map(|b| if b == 99 { 0 } else { b }),
                active: opt_int(r.get(4)?).unwrap_or(0) != 0,
            }))
        })?;
        Ok(keep_good(rows, "PinUPFunctions")?)
    }
}

impl Drop for PopperDb {
    fn drop(&mut self) {
        // Close first: Windows won't delete a file that is still open.
        self.conn.take();
        let _ = std::fs::remove_file(&self.copy);
    }
}

/// Writes to the live PUPDatabase.db. Only play statistics are touched, in
/// the same format Popper uses, and a backup is taken before the first write.
pub struct StatsWriter {
    live: PathBuf,
    backup_dir: PathBuf,
    /// Where the backup goes when `backup_dir` can't be written (the exe's
    /// folder read-only, say).
    fallback_dir: PathBuf,
    backed_up: bool,
    /// Something to tell the player once (plays recorded with no backup).
    warning: Option<String>,
    warned: bool,
}

/// Whether `name` is one of the backups `backup_into` makes
/// ("PUPDatabase-YYYYMMDD-HHMMSS.db"). Only these are pruned: the folder is
/// shared with other tools (vpx-migrate's "PUPDatabase-before-...db", say),
/// whose backups must neither be deleted nor crowd ours out of the newest 10.
fn is_own_backup(name: &str) -> bool {
    let Some(stamp) = name.strip_prefix("PUPDatabase-").and_then(|n| n.strip_suffix(".db")) else { return false };
    let b = stamp.as_bytes();
    b.len() == 15 && b[8] == b'-' && b.iter().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit())
}

/// A consistent copy of `live` (VACUUM INTO) in `dir`, keeping the newest 10
/// of its own backups there (other files are left alone).
fn backup_into(live: &Path, dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let name = format!("PUPDatabase-{}.db", jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S"));
    let dest = dir.join(name);
    let conn = Connection::open_with_flags(live, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute("VACUUM INTO ?1", [dest.to_string_lossy()]).with_context(|| format!("backing up to {}", dest.display()))?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.file_name().is_some_and(|n| is_own_backup(&n.to_string_lossy())))
        .collect();
    old.sort();
    while old.len() > 10 {
        let _ = std::fs::remove_file(old.remove(0));
    }
    Ok(dest)
}

impl StatsWriter {
    pub fn new(live: &Path, backup_dir: &Path) -> Self {
        let fallback_dir = std::env::temp_dir().join("RustyPopper-backups");
        StatsWriter { live: live.to_path_buf(), backup_dir: backup_dir.to_path_buf(), fallback_dir, backed_up: false, warning: None, warned: false }
    }

    /// Consistent copy of the live DB (VACUUM INTO), keeping the newest 10.
    pub fn backup(&mut self) -> Result<PathBuf> {
        let dest = backup_into(&self.live, &self.backup_dir)?;
        self.backed_up = true;
        Ok(dest)
    }

    /// The one-time warning, if there is one (taken, so it's shown once).
    pub fn take_warning(&mut self) -> Option<String> {
        self.warning.take()
    }

    /// Backs up before the first write: into `backup_dir`, else the temp
    /// folder. If neither works the play is still recorded (losing every
    /// play to a full or read-only disk would be worse), with a warning.
    fn ensure_backup(&mut self) {
        if self.backed_up {
            return;
        }
        let e = match self.backup() {
            Ok(_) => return,
            Err(e) => e,
        };
        log::warn!("Couldn't back up PUPDatabase.db to {}: {e:#}", self.backup_dir.display());
        match backup_into(&self.live, &self.fallback_dir) {
            Ok(dest) => {
                log::warn!("Backed up PUPDatabase.db to {} instead", dest.display());
                self.backed_up = true;
            }
            Err(e) => {
                log::warn!("Couldn't back up PUPDatabase.db to {} either: {e:#}; recording plays without a backup", self.fallback_dir.display());
                if !self.warned {
                    self.warned = true;
                    self.warning = Some("Couldn't back up PUPDatabase.db (see the log)".into());
                }
            }
        }
    }

    /// Counts one play of `game_id` lasting `secs` in GamesStats, like Popper:
    /// LastPlayed in local time ("YYYY-MM-DD HH:MM:SS.mmm"), NumberPlays + 1,
    /// TimePlayedSecs + secs.
    pub fn record_play(&mut self, game_id: i64, secs: u64) -> Result<()> {
        self.ensure_backup();
        let mut conn = Connection::open(&self.live)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let now = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S%.3f").to_string();
        let tx = conn.transaction()?;
        let updated = tx.execute(
            "UPDATE GamesStats SET LastPlayed = ?1, NumberPlays = COALESCE(NumberPlays, 0) + 1,
                    TimePlayedSecs = COALESCE(TimePlayedSecs, 0) + ?2 WHERE GameID = ?3",
            rusqlite::params![now, secs as i64, game_id],
        )?;
        if updated == 0 {
            tx.execute(
                "INSERT INTO GamesStats (GameID, LastPlayed, NumberPlays, TimePlayedSecs) VALUES (?1, ?2, 1, ?3)",
                rusqlite::params![game_id, now, secs as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_backups_are_pruned() {
        assert!(is_own_backup("PUPDatabase-20261209-101010.db"));
        assert!(!is_own_backup("PUPDatabase-before-add-emu7-109-20261207.db"));
        assert!(!is_own_backup("PUPDatabase-20261209-101010-manual.db"));
        assert!(!is_own_backup("PUPDatabase-2026120x-101010.db"));
        assert!(!is_own_backup("PUPDatabase.db"));

        let dir = std::env::temp_dir().join(format!("rp-db-prune-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let live = dir.join("PUPDatabase.db");
        Connection::open(&live).unwrap().execute_batch("CREATE TABLE t (x INTEGER);").unwrap();
        let b = dir.join("b");
        // Another tool's backups (sorting after ours) and 10 old ones of ours.
        for i in 0..12 {
            std::fs::write(b.join(format!("PUPDatabase-before-change-{i:02}.db")), b"x").unwrap();
        }
        for i in 0..10 {
            std::fs::write(b.join(format!("PUPDatabase-20200101-0000{i:02}.db")), b"x").unwrap();
        }
        let dest = backup_into(&live, &b).unwrap();
        assert!(dest.is_file(), "the new backup is kept");
        assert!(!b.join("PUPDatabase-20200101-000000.db").exists(), "the oldest of ours goes");
        assert!(b.join("PUPDatabase-20200101-000001.db").exists());
        for i in 0..12 {
            assert!(b.join(format!("PUPDatabase-before-change-{i:02}.db")).exists(), "other backups stay");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn record_play_updates_or_inserts_and_backs_up() {
        let dir = std::env::temp_dir().join(format!("rp-db-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let live = dir.join("PUPDatabase.db");
        let conn = Connection::open(&live).unwrap();
        conn.execute_batch(
            "CREATE TABLE GamesStats (UniqueID INTEGER PRIMARY KEY AUTOINCREMENT, GameID INTEGER,
                 LastPlayed DATETIME, NumberPlays INTEGER DEFAULT (0), TimePlayedSecs INTEGER, HighScores TEXT);
             INSERT INTO GamesStats (GameID, LastPlayed, NumberPlays, TimePlayedSecs) VALUES (7, '2026-01-01 00:00:00.000', 3, 100);",
        )
        .unwrap();
        drop(conn);

        let mut w = StatsWriter::new(&live, &dir.join("backups"));
        w.record_play(7, 60).unwrap();
        w.record_play(9, 30).unwrap();

        let conn = Connection::open(&live).unwrap();
        let (plays, secs, last): (i64, i64, String) = conn
            .query_row("SELECT NumberPlays, TimePlayedSecs, LastPlayed FROM GamesStats WHERE GameID = 7", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        assert_eq!((plays, secs), (4, 160));
        assert_eq!(last.len(), "2026-11-21 21:03:41.942".len());
        let (plays9, secs9): (i64, i64) =
            conn.query_row("SELECT NumberPlays, TimePlayedSecs FROM GamesStats WHERE GameID = 9", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((plays9, secs9), (1, 30));
        // Exactly one backup, taken before the first write (so it has the original row).
        let backups: Vec<_> = std::fs::read_dir(dir.join("backups")).unwrap().collect();
        assert_eq!(backups.len(), 1);
        let b = Connection::open(backups[0].as_ref().unwrap().path()).unwrap();
        let orig: i64 = b.query_row("SELECT NumberPlays FROM GamesStats WHERE GameID = 7", [], |r| r.get(0)).unwrap();
        assert_eq!(orig, 3);
        drop((conn, b));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plays_are_recorded_even_when_the_backup_fails() {
        let dir = std::env::temp_dir().join(format!("rp-db-nobackup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let live = dir.join("PUPDatabase.db");
        Connection::open(&live).unwrap().execute_batch("CREATE TABLE GamesStats (GameID INTEGER, LastPlayed DATETIME, NumberPlays INTEGER, TimePlayedSecs INTEGER);").unwrap();
        // A file where the backup folder should be: it can't be created.
        std::fs::write(dir.join("blocked"), "").unwrap();
        let plays = |w: &mut StatsWriter| -> i64 {
            w.record_play(3, 40).unwrap();
            Connection::open(&live).unwrap().query_row("SELECT NumberPlays FROM GamesStats WHERE GameID = 3", [], |r| r.get(0)).unwrap()
        };
        // The temp-folder fallback takes the backup instead: no warning.
        let mut w = StatsWriter::new(&live, &dir.join("blocked").join("backups"));
        w.fallback_dir = dir.join("fallback");
        assert_eq!(plays(&mut w), 1);
        assert_eq!(std::fs::read_dir(dir.join("fallback")).unwrap().count(), 1);
        assert!(w.take_warning().is_none());
        // Neither works: still recorded, with one warning.
        let mut w = StatsWriter::new(&live, &dir.join("blocked").join("backups"));
        w.fallback_dir = dir.join("blocked").join("fallback");
        assert_eq!(plays(&mut w), 2);
        assert!(w.take_warning().is_some());
        assert_eq!(plays(&mut w), 3);
        assert!(w.take_warning().is_none(), "warned once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hidden_playlists_hide_their_children() {
        let row = |id: i64, visible: bool, parent: Option<i64>| PlaylistRow {
            pl: Playlist { id, name: id.to_string(), sql: None, logo: None, parent: None },
            visible,
            parent,
        };
        let rows = vec![
            row(26, true, Some(0)),
            row(0, false, Some(-1)), // Home: always shown, hidden or not, and first
            row(40, true, Some(0)),
            row(41, false, Some(40)),
            row(42, true, Some(41)),
            row(43, true, Some(42)), // two levels under a hidden one
            row(44, true, Some(40)),
            row(45, true, Some(99)), // parent gone: Popper never reaches it
            row(46, true, Some(47)), // a loop of parents
            row(47, true, Some(46)),
            row(48, true, Some(48)), // its own parent
            row(49, true, None),
        ];
        let got: Vec<(i64, Option<i64>)> = shown_playlists(rows).iter().map(|p| (p.id, p.parent)).collect();
        assert_eq!(got, [(0, None), (26, Some(0)), (40, Some(0)), (44, Some(40))]);
        // No Home row: one is made up (id 0), and its children still show.
        let got: Vec<(i64, Option<i64>)> = shown_playlists(vec![row(5, true, Some(0)), row(6, true, Some(5))]).iter().map(|p| (p.id, p.parent)).collect();
        assert_eq!(got, [(0, None), (5, Some(0)), (6, Some(5))]);
    }

    fn popper_like_db(dir: &Path) -> PathBuf {
        let live = dir.join("PUPDatabase.db");
        let conn = Connection::open(&live).unwrap();
        conn.execute_batch(
            "CREATE TABLE Emulators (EMUID INTEGER, EmuName TEXT, DirMedia TEXT, DirGames TEXT, DirRoms TEXT, EmuLaunchDir TEXT,
                 LaunchScript TEXT, PostScript TEXT, KeepDisplays TEXT, Visible INTEGER);
             INSERT INTO Emulators VALUES (1, 'Visual Pinball X', NULL, 'C:\\t', NULL, 'C:\\vpx', 'START x', '', '0,2', 1);
             CREATE TABLE Games (GameID INTEGER, EMUID INTEGER, GameName TEXT, GameDisplay TEXT, GameFileName TEXT, Manufact TEXT,
                 GameYear TEXT, NumPlayers TEXT, ROM TEXT, ALTEXE TEXT, LaunchCustomVar TEXT, CUSTOM2 TEXT, CUSTOM3 TEXT,
                 AltRunMode TEXT, TAGS TEXT, Visible INTEGER);
             INSERT INTO Games (GameID, EMUID, GameName, GameDisplay, GameFileName, GameYear, TAGS, Visible)
                 VALUES (1, 1, 'Zed', '  ', 'zed.vpx', '1992', 'VR, nFozzy', 1);
             INSERT INTO Games (GameID, EMUID, GameName, GameDisplay, GameFileName, Visible) VALUES (2, 1, 'abc', 'Abc (Maker 1990)', 'abc.vpx', 1);
             INSERT INTO Games (GameID, EMUID, GameName, GameDisplay, GameFileName, Visible) VALUES (3, 1, NULL, NULL, 'broken.vpx', 1);
             INSERT INTO Games (GameID, EMUID, GameName, GameDisplay, GameFileName, Visible) VALUES (4, 1, 'NoFile', NULL, NULL, 1);
             CREATE TABLE PlayLists (PlayListID INTEGER, PlayName TEXT, PlayListType INTEGER, PlayListSQL TEXT, Logo TEXT,
                 Visible INTEGER, PlayListParent INTEGER, DisplayOrder INTEGER);
             INSERT INTO PlayLists VALUES (1, 'Home', 0, NULL, NULL, 1, -1, 0);
             INSERT INTO PlayLists VALUES (2, 'Nineties', 1, 'SELECT * FROM Games WHERE GameYear >= 1990', 'pl_90', 1, 1, 1);
             INSERT INTO PlayLists VALUES (3, 'Manual', 0, NULL, NULL, 1, 1, 2);
             INSERT INTO PlayLists VALUES (4, 'Hidden', 0, NULL, NULL, 0, 1, 3);
             INSERT INTO PlayLists VALUES (5, 'In hidden', 0, NULL, NULL, 1, 4, 4);
             INSERT INTO PlayLists VALUES (6, 'In manual', 0, NULL, NULL, 'True', 3, 5);
             CREATE TABLE PlayListDetails (UniqueID INTEGER PRIMARY KEY, PlayListID INTEGER, GameID INTEGER, Visible INTEGER, DisplayOrder INTEGER);
             INSERT INTO PlayListDetails (PlayListID, GameID, DisplayOrder) VALUES (3, 1, 1), (3, NULL, 2), (3, 2, 3);",
        )
        .unwrap();
        live
    }

    #[test]
    fn snapshot_waits_for_a_writer_and_sees_its_commit() {
        let dir = std::env::temp_dir().join(format!("rp-db-snap-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let live = popper_like_db(&dir);
        // A writer holds the file mid-change for a moment.
        let (locked, is_locked) = std::sync::mpsc::channel();
        let path = live.clone();
        let writer = std::thread::spawn(move || {
            let mut w = Connection::open(&path).unwrap();
            let tx = w.transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive).unwrap();
            tx.execute("UPDATE Games SET GameDisplay = 'Changed' WHERE GameID = 2", []).unwrap();
            locked.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            tx.commit().unwrap();
        });
        is_locked.recv().unwrap();
        let dest = dir.join("snap.db");
        snapshot(&live, &dest).unwrap();
        writer.join().unwrap();
        let c = Connection::open(&dest).unwrap();
        let shown: String = c.query_row("SELECT GameDisplay FROM Games WHERE GameID = 2", [], |r| r.get(0)).unwrap();
        assert_eq!(shown, "Changed");
        let n: i64 = c.query_row("SELECT COUNT(*) FROM PlayListDetails", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 3);
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_tolerate_bad_rows_and_missing_columns() {
        let dir = std::env::temp_dir().join(format!("rp-db-read-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let live = popper_like_db(&dir);

        let db = PopperDb::open_copy(&live).unwrap();
        let copy = db.copy.clone();
        let emus = db.emulators().unwrap();
        assert_eq!(emus.len(), 1);
        assert_eq!(emus[0].keep_displays, vec![0, 2]);
        assert_eq!(emus[0].process_name, None); // no ProcessName column in this schema

        // Rows 3 and 4 are skipped; a blank GameDisplay falls back to GameName.
        let games = db.games().unwrap();
        assert_eq!(games.iter().map(|g| g.display.as_str()).collect::<Vec<_>>(), ["Abc (Maker 1990)", "Zed"]);
        assert_eq!(games[1].year, Some(1992));
        assert_eq!(games[1].tags, ["VR", "nFozzy"]);
        assert!(games.iter().all(|g| g.rating == 0)); // no GameRating column in this schema

        let pls = db.playlists().unwrap();
        // Home first; Hidden, and the playlist inside it, are left out.
        // Without a PlayDisplay column the names are PlayName.
        assert_eq!(pls.iter().map(|p| (p.name.as_str(), p.parent)).collect::<Vec<_>>(), [("Home", None), ("Nineties", Some(1)), ("Manual", Some(1)), ("In manual", Some(3))]);
        assert_eq!(db.playlist_games(&pls[0]).unwrap(), Vec::<i64>::new());
        assert_eq!(db.playlist_games(&pls[1]).unwrap(), vec![1]);
        // A manual playlist lists its games by name, as Popper does.
        assert_eq!(db.playlist_games(&pls[2]).unwrap(), vec![2, 1]);

        // The temp copy goes away with the handle.
        assert!(copy.is_file());
        drop(db);
        assert!(!copy.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_my_rating() {
        let dir = std::env::temp_dir().join(format!("rp-db-rating-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let live = popper_like_db(&dir);
        Connection::open(&live)
            .unwrap()
            .execute_batch("ALTER TABLE Games ADD COLUMN GameRating INTEGER; UPDATE Games SET GameRating = 4 WHERE GameID = 1; UPDATE Games SET GameRating = 9 WHERE GameID = 2;")
            .unwrap();
        let db = PopperDb::open_copy(&live).unwrap();
        let games = db.games().unwrap();
        // "Abc" (out-of-range 9 shows as 5), then "Zed" (4).
        assert_eq!(games.iter().map(|g| g.rating).collect::<Vec<_>>(), [5, 4]);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
