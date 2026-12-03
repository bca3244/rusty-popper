//! Reads what the migrator needs from Popper's PUPDatabase.db, and makes the
//! two writes it is allowed to do (repoint a game, or add a copy of it), each
//! after a `VACUUM INTO` backup.

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::path::{Path, PathBuf};

pub const DEFAULT_DB: &str = r"C:\vPinball\PinUPSystem\PUPDatabase.db";
pub const DEFAULT_BACKUPS: &str = r"C:\vPinball\RustyPopper\backups";

/// Where the 10.8 install keeps things, and where 10.9 wants them.
#[derive(Debug, Clone)]
pub struct Env {
    pub db_path: PathBuf,
    pub src_emu: i64,
    /// 10.8 Tables folder (EMUID 1 DirGames).
    pub src_tables: PathBuf,
    /// POPMedia\Visual Pinball X.
    pub src_media: PathBuf,
    /// VPinMAME folder (parent of DirRoms).
    pub vpm: PathBuf,
    /// PinUPSystem\PUPVideos.
    pub pup: PathBuf,
    /// VisualPinball\Music.
    pub music: PathBuf,
    pub dst_emu: i64,
    /// Where tables go: the 10.9 emulator's DirGames unless the user picks another folder.
    pub dst_tables: PathBuf,
    /// The 10.9 emulator's DirGames, which Popper's GameFileName is relative to.
    pub dst_emu_games: PathBuf,
    /// POPMedia\Visual Pinball X2.
    pub dst_media: PathBuf,
    pub backups: PathBuf,
    /// FullDMD/DMD geometry for the B2S FullDMD fix.
    pub screens: crate::b2s::Screens,
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub last_played: Option<String>,
    pub plays: i64,
    pub secs: i64,
}

#[derive(Debug, Clone)]
pub struct Game {
    pub id: i64,
    pub name: String,
    pub display: String,
    pub file_name: String,
    pub manufacturer: Option<String>,
    pub year: Option<i64>,
    pub rom: Option<String>,
    pub tags: Vec<String>,
    /// Popper's 1-5 stars, 0 = none.
    pub rating: i64,
    pub authors: Vec<String>,
    pub ipdb: Option<String>,
    pub vps: Option<String>,
    pub stats: Option<Stats>,
}

fn nonempty(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// A column Popper may hold as text or as a number (IPDBNum).
fn text(r: &rusqlite::Row, i: usize) -> rusqlite::Result<Option<String>> {
    use rusqlite::types::ValueRef;
    Ok(match r.get_ref(i)? {
        ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Integer(n) => Some(n.to_string()),
        ValueRef::Real(f) => Some(f.to_string()),
        _ => None,
    })
}

fn split_list(s: Option<String>) -> Vec<String> {
    nonempty(s)
        .map(|s| {
            s.split(',')
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Opens a temp copy read-only, so a running front end is never locked.
fn open_copy(live: &Path) -> Result<(Connection, PathBuf)> {
    let tmp = std::env::temp_dir().join(format!("vpx-migrate-{}.db", std::process::id()));
    std::fs::copy(live, &tmp).with_context(|| format!("copying {}", live.display()))?;
    let c = Connection::open_with_flags(&tmp, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok((c, tmp))
}

struct EmuRow {
    id: i64,
    name: String,
    games: Option<String>,
    media: Option<String>,
    roms: Option<String>,
}

fn emulators(c: &Connection) -> Result<Vec<EmuRow>> {
    let mut st = c.prepare("SELECT EMUID, EmuName, DirGames, DirMedia, DirRoms FROM Emulators")?;
    let rows = st
        .query_map([], |r| {
            Ok(EmuRow {
                id: r.get(0)?,
                name: r.get(1)?,
                games: r.get(2)?,
                media: r.get(3)?,
                roms: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Finds the 10.8 (VPinballX.exe) and 10.9 emulators. Popper names them
/// "Visual Pinball X" and "Visual Pinball X2" here (EMUID 1 and 7).
pub fn load(db_path: &Path) -> Result<(Env, Vec<Game>)> {
    let (c, tmp) = open_copy(db_path)?;
    let res = load_from(&c, db_path);
    drop(c);
    let _ = std::fs::remove_file(tmp);
    res
}

fn load_from(c: &Connection, db_path: &Path) -> Result<(Env, Vec<Game>)> {
    let emus = emulators(c)?;
    let is_109 = |e: &EmuRow| {
        e.games
            .as_deref()
            .map(|g| g.to_ascii_lowercase().contains("bgfx-10.9"))
            .unwrap_or(false)
            || e.name.eq_ignore_ascii_case("Visual Pinball X2")
    };
    let dst = emus
        .iter()
        .find(|e| is_109(e))
        .context("no VPX 10.9 emulator in Popper (expected \"Visual Pinball X2\")")?;
    let src = emus
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case("Visual Pinball X"))
        .or_else(|| emus.iter().find(|e| e.id == 1))
        .context("no VPX 10.8 emulator (\"Visual Pinball X\") in Popper")?;

    let src_tables =
        PathBuf::from(nonempty(src.games.clone()).context("10.8 emulator has no DirGames")?);
    let vpx_dir = src_tables
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let vpm = nonempty(src.roms.clone())
        .map(|r| {
            PathBuf::from(r)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default()
        })
        .unwrap_or_else(|| vpx_dir.join("VPinMAME"));
    let popper_dir = db_path.parent().map(Path::to_path_buf).unwrap_or_default();
    let env = Env {
        db_path: db_path.to_path_buf(),
        src_emu: src.id,
        src_tables,
        src_media: PathBuf::from(nonempty(src.media.clone()).unwrap_or_default()),
        vpm,
        pup: popper_dir.join("PUPVideos"),
        music: vpx_dir.join("Music"),
        dst_emu: dst.id,
        dst_tables: PathBuf::from(
            nonempty(dst.games.clone()).context("10.9 emulator has no DirGames")?,
        ),
        dst_emu_games: PathBuf::from(nonempty(dst.games.clone()).unwrap_or_default()),
        dst_media: PathBuf::from(nonempty(dst.media.clone()).unwrap_or_default()),
        backups: PathBuf::from(DEFAULT_BACKUPS),
        screens: crate::b2s::Screens::default(),
    };
    let mut env = env;
    env.screens = crate::b2s::Screens::load(&env.vpm, &popper_dir);

    let mut st = c.prepare(
        "SELECT g.GameID, g.GameName, g.GameDisplay, g.GameFileName, g.Manufact, g.GameYear, g.ROM, g.TAGS,
                g.GameRating, g.Author, g.IPDBNum, g.WEBGameID,
                s.LastPlayed, s.NumberPlays, s.TimePlayedSecs
         FROM Games g LEFT JOIN GamesStats s ON s.GameID = g.GameID
         WHERE g.EMUID = ?1 ORDER BY g.GameDisplay COLLATE NOCASE",
    )?;
    let games = st
        .query_map([env.src_emu], |r| {
            let plays: Option<i64> = r.get(13)?;
            let last: Option<String> = r.get(12)?;
            let stats = (plays.is_some() || last.is_some()).then(|| Stats {
                last_played: nonempty(last),
                plays: plays.unwrap_or(0),
                secs: r.get::<_, Option<i64>>(14).ok().flatten().unwrap_or(0),
            });
            let name: String = r.get(1)?;
            Ok(Game {
                id: r.get(0)?,
                display: nonempty(r.get(2)?).unwrap_or_else(|| name.clone()),
                name,
                file_name: r.get(3)?,
                manufacturer: nonempty(r.get(4)?),
                year: r.get::<_, Option<i64>>(5).ok().flatten(),
                rom: nonempty(text(r, 6)?),
                tags: split_list(r.get(7)?),
                rating: r.get::<_, Option<i64>>(8).ok().flatten().unwrap_or(0),
                authors: split_list(r.get(9)?),
                ipdb: nonempty(text(r, 10)?),
                vps: nonempty(text(r, 11)?),
                stats,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok((env, games))
}

/// Read-write handle on the live DB, made only after a backup.
pub struct Writer {
    c: Connection,
    pub backup: PathBuf,
}

impl Writer {
    pub fn open(env: &Env) -> Result<Self> {
        std::fs::create_dir_all(&env.backups)?;
        let c = Connection::open_with_flags(&env.db_path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        c.busy_timeout(std::time::Duration::from_secs(10))?;
        let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let backup = env
            .backups
            .join(format!("PUPDatabase-before-vpx-migrate-{ts}.db"));
        c.execute("VACUUM INTO ?1", [backup.to_string_lossy()])
            .with_context(|| format!("backing up the Popper DB to {}", backup.display()))?;
        if std::fs::metadata(&backup).map(|m| m.len()).unwrap_or(0) == 0 {
            bail!("the Popper DB backup at {} is empty", backup.display());
        }
        Ok(Self { c, backup })
    }

    fn existing(&self, emu: i64, file: &str) -> Result<Option<i64>> {
        Ok(self
            .c
            .query_row(
                "SELECT GameID FROM Games WHERE EMUID = ?1 AND GameFileName = ?2",
                params![emu, file],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Moves the game (and so its stats and playlist entries) to the 10.9 emulator.
    pub fn repoint(&self, game_id: i64, dst_emu: i64, file: &str) -> Result<()> {
        if let Some(id) = self.existing(dst_emu, file)? {
            bail!("Popper already has a 10.9 game for {file} (GameID {id})");
        }
        let n = self.c.execute(
            "UPDATE Games SET EMUID = ?1, GameFileName = ?2,
                    DateUpdated = strftime('%Y-%m-%d %H:%M:%f', 'now', 'localtime')
             WHERE GameID = ?3",
            params![dst_emu, file, game_id],
        )?;
        if n != 1 {
            bail!("GameID {game_id} not found in the live Popper DB");
        }
        Ok(())
    }

    /// Adds a 10.9 copy of the game's row (no stats, not in any playlist).
    pub fn add_copy(&self, game_id: i64, dst_emu: i64, file: &str) -> Result<i64> {
        if let Some(id) = self.existing(dst_emu, file)? {
            bail!("Popper already has a 10.9 game for {file} (GameID {id})");
        }
        let cols: Vec<String> = {
            let mut st = self
                .c
                .prepare("SELECT name FROM pragma_table_info('Games')")?;
            let v = st
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            v.into_iter()
                .filter(|c| !c.eq_ignore_ascii_case("GameID"))
                .collect()
        };
        let list = cols
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let tx = self.c.unchecked_transaction()?;
        tx.execute(
            &format!("INSERT INTO Games ({list}) SELECT {list} FROM Games WHERE GameID = ?1"),
            [game_id],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE Games SET EMUID = ?1, GameFileName = ?2,
                    DateAdded = strftime('%Y-%m-%d %H:%M:%f', 'now', 'localtime'),
                    DateUpdated = strftime('%Y-%m-%d %H:%M:%f', 'now', 'localtime')
             WHERE GameID = ?3",
            params![dst_emu, file, id],
        )?;
        tx.commit()?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE Emulators (EMUID INTEGER PRIMARY KEY, EmuName TEXT, DirGames TEXT, DirMedia TEXT, DirRoms TEXT);
             CREATE TABLE Games (GameID INTEGER PRIMARY KEY, EMUID INTEGER, GameName TEXT, GameDisplay TEXT,
                GameFileName TEXT COLLATE NOCASE, Manufact TEXT, GameYear INTEGER, ROM TEXT, TAGS TEXT, GameRating INTEGER,
                Author TEXT, IPDBNum TEXT, WEBGameID TEXT, DateAdded TEXT, DateUpdated TEXT);
             CREATE TABLE GamesStats (GameID INTEGER, LastPlayed TEXT, NumberPlays INTEGER, TimePlayedSecs INTEGER);
             INSERT INTO Emulators VALUES (1, 'Visual Pinball X', 'C:\\vp\\VisualPinball\\Tables', 'C:\\pop\\POPMedia\\Visual Pinball X', 'C:\\vp\\VisualPinball\\VPinMAME\\roms');
             INSERT INTO Emulators VALUES (7, 'Visual Pinball X2', 'C:\\VPinballX_BGFX-10.9.0\\tables', 'C:\\pop\\POPMedia\\Visual Pinball X2', NULL);
             INSERT INTO Games VALUES (3, 1, 'AC-DC (Stern 2013)', 'AC/DC (Stern 2013)', 'AC-DC (Stern 2013).vpx', 'Stern', 2013, '', 'VR, nFozzy', 5, 'VPW, Tomate', '6060', 'kGBkVb-v', NULL, NULL);
             INSERT INTO GamesStats VALUES (3, '2026-11-21 20:32:11.825', 21, 4754);",
        )
        .unwrap();
        c
    }

    #[test]
    fn loads_env_and_games() {
        let c = db();
        let (env, games) = load_from(&c, Path::new(r"C:\pop\PUPDatabase.db")).unwrap();
        assert_eq!(env.src_emu, 1);
        assert_eq!(env.dst_emu, 7);
        assert_eq!(env.vpm, PathBuf::from(r"C:\vp\VisualPinball\VPinMAME"));
        assert_eq!(env.music, PathBuf::from(r"C:\vp\VisualPinball\Music"));
        assert_eq!(env.pup, PathBuf::from(r"C:\pop\PUPVideos"));
        let g = &games[0];
        assert_eq!(g.rom, None);
        assert_eq!(g.tags, vec!["VR", "nFozzy"]);
        assert_eq!(g.authors, vec!["VPW", "Tomate"]);
        assert_eq!(g.stats.as_ref().unwrap().plays, 21);
    }
}
