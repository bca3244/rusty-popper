//! Carries out plans: copy, verify byte for byte, write .info, update Popper,
//! and on a move send the table's own 10.8 files to the Recycle Bin.

use crate::plan::{info_json, Item, Owner, Plan};
use crate::popper::{Env, Writer};
use anyhow::{bail, Context, Result};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Copy,
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// Leave a table alone if its 10.9 folder exists.
    Skip,
    /// Only add files that are missing.
    Merge,
    /// Replace existing files (the old ones go to the Recycle Bin).
    Overwrite,
}

#[derive(Debug, Clone)]
pub struct RunOpts {
    pub mode: Mode,
    pub conflict: Conflict,
    /// Move: repoint the Popper game to 10.9. Copy: add a 10.9 copy of it.
    pub popper: bool,
    pub info: bool,
    /// Write the B2S score-view priority and DMD position into the 10.9 copies.
    pub b2s_fix: bool,
    /// Convert .pac-only colorizations in the 10.9 copy to pin2dmd.pal/.vni.
    pub convert_pac: bool,
    pub dry_run: bool,
}

pub enum Msg {
    Log(String),
    Progress {
        done: u64,
        total: u64,
        current: String,
    },
    TableDone {
        game_id: i64,
        ok: bool,
    },
    Finished {
        log: Option<PathBuf>,
    },
}

struct Ctx<'a> {
    tx: &'a Sender<Msg>,
    cancel: &'a AtomicBool,
    done: u64,
    total: u64,
    log: Vec<String>,
}

impl Ctx<'_> {
    fn log(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.log.push(s.clone());
        let _ = self.tx.send(Msg::Log(s));
    }
    fn progress(&mut self, add: u64, current: &str) {
        self.done += add;
        let _ = self.tx.send(Msg::Progress {
            done: self.done,
            total: self.total,
            current: current.to_string(),
        });
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

pub fn files_equal(a: &Path, b: &Path) -> Result<bool> {
    let (ma, mb) = (std::fs::metadata(a)?, std::fs::metadata(b)?);
    if ma.len() != mb.len() {
        return Ok(false);
    }
    let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
    let mut ba = vec![0u8; 1 << 20];
    let mut bb = vec![0u8; 1 << 20];
    loop {
        let n = read_full(&mut fa, &mut ba)?;
        let m = read_full(&mut fb, &mut bb)?;
        if n != m || ba[..n] != bb[..m] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

fn read_full(f: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Every file under an item, as (src, dst) pairs.
fn file_pairs(item: &Item) -> Vec<(PathBuf, PathBuf)> {
    fn walk(src: &Path, dst: &Path, out: &mut Vec<(PathBuf, PathBuf)>) {
        if src.is_dir() {
            if let Ok(rd) = std::fs::read_dir(src) {
                for e in rd.flatten() {
                    walk(&e.path(), &dst.join(e.file_name()), out);
                }
            }
        } else {
            out.push((src.to_path_buf(), dst.to_path_buf()));
        }
    }
    let mut v = Vec::new();
    walk(&item.src, &item.dst, &mut v);
    v
}

/// Copies one file under the conflict rule, then checks the copy.
/// Returns false when an existing different file was kept (merge).
fn copy_verified(cx: &mut Ctx, src: &Path, dst: &Path, conflict: Conflict) -> Result<bool> {
    let len = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
    if dst.exists() {
        match conflict {
            Conflict::Overwrite => {
                if files_equal(src, dst)? {
                    cx.progress(len, &dst.to_string_lossy());
                    return Ok(true);
                }
                trash::delete(dst)
                    .with_context(|| format!("recycling the old {}", dst.display()))?;
                cx.log(format!("    replaced {}", dst.display()));
            }
            _ => {
                cx.progress(len, &dst.to_string_lossy());
                return files_equal(src, dst);
            }
        }
    }
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::copy(src, dst)
        .with_context(|| format!("copying {} -> {}", src.display(), dst.display()))?;
    if !files_equal(src, dst)? {
        bail!(
            "verify failed: {} differs from {}",
            dst.display(),
            src.display()
        );
    }
    cx.progress(len, &dst.to_string_lossy());
    Ok(true)
}

/// Copies an item. Ok(true) = every destination file now matches its source.
fn copy_item(cx: &mut Ctx, item: &Item, conflict: Conflict) -> Result<bool> {
    let mut all_same = true;
    for (s, d) in file_pairs(item) {
        if cx.cancelled() {
            bail!("cancelled");
        }
        if !copy_verified(cx, &s, &d, conflict)? {
            all_same = false;
            cx.log(format!("    kept the existing, different {}", d.display()));
        }
    }
    if item.is_dir && item.files == 0 {
        std::fs::create_dir_all(&item.dst)?;
    }
    Ok(all_same)
}

fn write_info(cx: &mut Ctx, plan: &Plan, conflict: Conflict) -> Result<()> {
    let ours = info_json(&plan.game);
    let path = &plan.info_path;
    let out = if path.exists() {
        // Keep what's there (VPX writes its own "VPX" block); fill in or replace ours.
        let text = std::fs::read_to_string(path)?;
        let mut cur: serde_json::Value = serde_json::from_str(&text)
            .with_context(|| format!("{} is not valid JSON", path.display()))?;
        for sect in ["Info", "User"] {
            let dst = cur
                .as_object_mut()
                .context("not a JSON object")?
                .entry(sect)
                .or_insert_with(|| serde_json::json!({}));
            if let (Some(d), Some(s)) = (dst.as_object_mut(), ours[sect].as_object()) {
                for (k, v) in s {
                    if conflict == Conflict::Overwrite || !d.contains_key(k) {
                        d.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        cur
    } else {
        ours
    };
    let mut f = File::create(path)?;
    f.write_all(serde_json::to_string_pretty(&out)?.as_bytes())?;
    cx.log(format!("  wrote {}", path.display()));
    Ok(())
}

/// The 10.9 copy of the table's .directb2s, if it has one.
fn plan_b2s(plan: &Plan) -> Option<PathBuf> {
    plan.items
        .iter()
        .find(|i| i.dst.extension().is_some_and(|e| e.eq_ignore_ascii_case("directb2s")))
        .map(|i| i.dst.clone())
}

fn b2s_fix(cx: &mut Ctx, env: &Env, plan: &Plan) -> Result<()> {
    use crate::b2s::{fix_directb2s, fix_table_ini, B2sOutcome};
    let Some(b2s) = plan_b2s(plan) else { return Ok(()) };
    let rom = plan.roms.first().map(String::as_str);
    match fix_directb2s(&b2s, &env.screens, rom) {
        Ok(B2sOutcome::Added(r, why)) => {
            cx.log(format!("  B2S: DMD at X={} Y={} W={} H={} in the .directb2s ({why})", r.x, r.y, r.w, r.h));
        }
        Ok(B2sOutcome::AlreadySet) => {
            cx.log("  B2S: the .directb2s already has a DMD position, left as is");
        }
        Ok(B2sOutcome::NoFullDmdArt) => {
            cx.log("  B2S: no FullDMD art in the backglass, fix not needed");
            return Ok(());
        }
        Err(e) => {
            // Not worth failing the table (and blocking a move) over.
            cx.log(format!("  ! B2S FullDMD fix skipped: {e:#}"));
            return Ok(());
        }
    }
    let ini = plan.dst_dir.join(format!("{}.ini", plan.folder_name));
    if fix_table_ini(&ini)? {
        cx.log(format!("  B2S: [ScoreView] Priority.B2S = 1 in {}", ini.display()));
    }
    Ok(())
}

/// Colorization folders copied to vni\<rom>.
fn vni_dirs(plan: &Plan) -> Vec<&Path> {
    plan.items
        .iter()
        .filter(|i| i.kind == crate::plan::Kind::Color && i.dst.parent().and_then(|p| p.file_name()).is_some_and(|n| n.eq_ignore_ascii_case("vni")))
        .map(|i| i.dst.as_path())
        .collect()
}

fn convert_pac(cx: &mut Ctx, env: &Env, plan: &Plan) {
    use crate::pac::{convert_folder, key_from_dmddevice, FolderOutcome};
    let dirs = vni_dirs(plan);
    if dirs.is_empty() {
        return;
    }
    // Read at run time from the user's own DmdDevice.ini; never logged.
    let Some(key) = key_from_dmddevice(&env.vpm.join("DmdDevice.ini")) else {
        cx.log("  ! .pac not converted: no vni.key in DmdDevice.ini");
        return;
    };
    for d in dirs {
        match convert_folder(d, &key) {
            Ok(FolderOutcome::Converted { pac, vni }) => cx.log(format!(
                "  colorization: {pac} -> pin2dmd.pal{} in {}",
                if vni { " + pin2dmd.vni" } else { "" },
                d.display()
            )),
            Ok(_) => {}
            Err(e) => cx.log(format!("  ! .pac not converted: {e:#}")),
        }
    }
}

fn describe(plan: &Plan, opts: &RunOpts, cx: &mut Ctx, env: &Env) {
    cx.log(format!("  -> {}", plan.dst_dir.display()));
    for i in &plan.items {
        let what = if opts.mode == Mode::Move && i.owner == Owner::Table {
            "move"
        } else {
            "copy"
        };
        cx.log(format!(
            "    {what:4} [{}] {} -> {}",
            i.kind.label(),
            i.src.display(),
            i.dst.display()
        ));
    }
    if opts.popper {
        for i in &plan.popper_media {
            let what = if opts.mode == Mode::Move {
                "move"
            } else {
                "copy"
            };
            cx.log(format!(
                "    {what:4} [{}] {} -> {}",
                i.kind.label(),
                i.src.display(),
                i.dst.display()
            ));
        }
        let db = if opts.mode == Mode::Move {
            "repoint"
        } else {
            "add a 10.9 copy of"
        };
        cx.log(format!(
            "    Popper: {db} GameID {} as {}",
            plan.game.id, plan.dst_game_file
        ));
    }
    if opts.info {
        cx.log(format!("    .info -> {}", plan.info_path.display()));
    }
    if opts.convert_pac {
        for d in vni_dirs(plan) {
            cx.log(format!("    convert .pac -> pin2dmd.pal/.vni in {} (if it has no .pal)", d.display()));
        }
    }
    if opts.b2s_fix {
        if let Some(b2s) = plan_b2s(plan) {
            let src = env.screens.dmd_for(plan.roms.first().map(String::as_str)).map(|(r, s)| format!("{s}: {},{} {}x{}", r.x, r.y, r.w, r.h)).unwrap_or_else(|| "nowhere: no DMD position found".into());
            cx.log(format!("    B2S FullDMD fix -> {} (DMD from {src}) and the table .ini", b2s.display()));
        }
    }
    for w in &plan.warnings {
        cx.log(format!("    ! {w}"));
    }
}

fn run_one(
    cx: &mut Ctx,
    env: &Env,
    plan: &Plan,
    opts: &RunOpts,
    db: &mut Option<Writer>,
) -> Result<()> {
    if !plan.vpx.is_file() {
        bail!("table file not found: {}", plan.vpx.display());
    }
    std::fs::create_dir_all(&plan.dst_dir)?;
    let mut owned_ok = true;
    for item in &plan.items {
        let same = copy_item(cx, item, opts.conflict)?;
        if !same && item.owner == Owner::Table {
            owned_ok = false;
        }
    }
    if opts.info {
        write_info(cx, plan, opts.conflict)?;
    }
    if opts.b2s_fix {
        b2s_fix(cx, env, plan)?;
    }
    if opts.convert_pac {
        convert_pac(cx, env, plan);
    }
    let mut media_ok = true;
    if opts.popper {
        for item in &plan.popper_media {
            if !copy_item(cx, item, Conflict::Merge)? {
                media_ok = false;
            }
        }
        if db.is_none() {
            let w = Writer::open(env)?;
            cx.log(format!("Popper DB backed up to {}", w.backup.display()));
            *db = Some(w);
        }
        let w = db.as_ref().unwrap();
        match opts.mode {
            Mode::Move => {
                w.repoint(plan.game.id, env.dst_emu, &plan.dst_game_file)?;
                cx.log(format!(
                    "  Popper: GameID {} now runs on 10.9 ({})",
                    plan.game.id, plan.dst_game_file
                ));
            }
            Mode::Copy => {
                let id = w.add_copy(plan.game.id, env.dst_emu, &plan.dst_game_file)?;
                cx.log(format!(
                    "  Popper: added 10.9 game {id} ({})",
                    plan.dst_game_file
                ));
            }
        }
    }
    if opts.mode == Mode::Move {
        if !owned_ok {
            cx.log("  ! 10.8 files kept: an existing 10.9 file differs from them (merge)");
            return Ok(());
        }
        let mut srcs: Vec<&Path> = plan
            .items
            .iter()
            .filter(|i| i.owner == Owner::Table)
            .map(|i| i.src.as_path())
            .collect();
        if opts.popper && media_ok {
            srcs.extend(plan.popper_media.iter().map(|i| i.src.as_path()));
        }
        for s in srcs {
            trash::delete(s).with_context(|| format!("recycling {}", s.display()))?;
            cx.log(format!("  recycled {}", s.display()));
        }
    }
    Ok(())
}

pub fn run(env: Env, plans: Vec<Plan>, opts: RunOpts, tx: Sender<Msg>, cancel: Arc<AtomicBool>) {
    let total = plans.iter().map(|p| p.bytes(opts.popper)).sum();
    let mut cx = Ctx {
        tx: &tx,
        cancel: &cancel,
        done: 0,
        total,
        log: Vec::new(),
    };
    let ts = chrono::Local::now();
    cx.log(format!(
        "{} {} tables ({:?}, conflicts: {:?}, Popper DB: {}, .info: {}) {}",
        if opts.dry_run { "Dry run:" } else { "Run:" },
        plans.len(),
        opts.mode,
        opts.conflict,
        opts.popper,
        opts.info,
        ts.format("%Y-%m-%d %H:%M:%S")
    ));
    let mut db: Option<Writer> = None;
    let (mut ok, mut failed, mut skipped) = (0, 0, 0);
    for plan in &plans {
        if cx.cancelled() {
            cx.log("Cancelled.");
            break;
        }
        cx.log(format!("{} (GameID {})", plan.game.display, plan.game.id));
        if plan.exists && opts.conflict == Conflict::Skip {
            cx.log(format!(
                "  skipped: {} already exists",
                plan.dst_dir.display()
            ));
            skipped += 1;
            cx.progress(plan.bytes(opts.popper), "");
            continue;
        }
        if opts.dry_run {
            describe(plan, &opts, &mut cx, &env);
            continue;
        }
        let before = cx.done;
        let res = run_one(&mut cx, &env, plan, &opts, &mut db);
        cx.done = before;
        cx.progress(plan.bytes(opts.popper), "");
        match res {
            Ok(()) => {
                ok += 1;
                let _ = tx.send(Msg::TableDone {
                    game_id: plan.game.id,
                    ok: true,
                });
            }
            Err(e) => {
                failed += 1;
                cx.log(format!(
                    "  FAILED: {e:#} (nothing was deleted for this table)"
                ));
                let _ = tx.send(Msg::TableDone {
                    game_id: plan.game.id,
                    ok: false,
                });
            }
        }
    }
    if !opts.dry_run {
        cx.log(format!(
            "Done: {ok} ok, {failed} failed, {skipped} skipped."
        ));
    }
    let log = std::fs::create_dir_all(&env.backups).ok().and_then(|_| {
        let p = env.backups.join(format!(
            "vpx-migrate-{}{}.log",
            ts.format("%Y%m%d-%H%M%S"),
            if opts.dry_run { "-dryrun" } else { "" }
        ));
        std::fs::write(&p, cx.log.join("\r\n")).ok().map(|_| p)
    });
    let _ = tx.send(Msg::Finished { log });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_and_different() {
        let d = std::env::temp_dir().join(format!("vpxmig-eq-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a"), b"hello").unwrap();
        std::fs::write(d.join("b"), b"hello").unwrap();
        std::fs::write(d.join("c"), b"hellp").unwrap();
        assert!(files_equal(&d.join("a"), &d.join("b")).unwrap());
        assert!(!files_equal(&d.join("a"), &d.join("c")).unwrap());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn make_db(env: &Env, game: &crate::popper::Game) {
        let c = rusqlite::Connection::open(&env.db_path).unwrap();
        c.execute_batch(
            "CREATE TABLE Games (GameID INTEGER PRIMARY KEY, EMUID INTEGER, GameName TEXT, GameFileName TEXT COLLATE NOCASE,
                DateAdded TEXT, DateUpdated TEXT);",
        )
        .unwrap();
        c.execute(
            "INSERT INTO Games VALUES (?1, 1, ?2, ?3, NULL, NULL)",
            rusqlite::params![game.id, game.name, game.file_name],
        )
        .unwrap();
    }

    fn run_sync(env: &Env, plan: Plan, opts: RunOpts) -> Vec<String> {
        let (tx, rx) = std::sync::mpsc::channel();
        run(
            env.clone(),
            vec![plan],
            opts,
            tx,
            Arc::new(AtomicBool::new(false)),
        );
        rx.try_iter()
            .filter_map(|m| if let Msg::Log(s) = m { Some(s) } else { None })
            .collect()
    }

    #[test]
    fn copy_then_add_to_popper() {
        let (root, env, g) = crate::plan::tests::fake_install("copy");
        make_db(&env, &g);
        let plan = crate::plan::build(
            &env,
            &g,
            &crate::plan::Options {
                bundle_pinmame: true,
                medias: true,
            },
        );
        let log = run_sync(
            &env,
            plan.clone(),
            RunOpts {
                mode: Mode::Copy,
                conflict: Conflict::Skip,
                popper: true,
                info: true,
                b2s_fix: true,
                convert_pac: true,
                dry_run: false,
            },
        );
        assert!(log.iter().any(|l| l.starts_with("Done: 1 ok")), "{log:#?}");
        for i in &plan.items {
            for (s, d) in file_pairs(i) {
                assert!(files_equal(&s, &d).unwrap(), "{}", d.display());
            }
        }
        assert!(plan.vpx.exists(), "copy must not remove the source");
        let info: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&plan.info_path).unwrap()).unwrap();
        assert_eq!(info["User"]["StartCount"], 21);
        assert!(plan.popper_media.iter().all(|m| m.dst.exists()));
        let c = rusqlite::Connection::open(&env.db_path).unwrap();
        let n: i64 = c
            .query_row(
                "SELECT count(*) FROM Games WHERE EMUID = 7 AND GameFileName = ?1",
                [&plan.dst_game_file],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        assert!(std::fs::read_dir(&env.backups).unwrap().flatten().any(|e| e
            .file_name()
            .to_string_lossy()
            .starts_with("PUPDatabase-before")));
        // A second run skips the existing folder.
        let plan2 = crate::plan::build(
            &env,
            &g,
            &crate::plan::Options {
                bundle_pinmame: true,
                medias: true,
            },
        );
        let log = run_sync(
            &env,
            plan2,
            RunOpts {
                mode: Mode::Copy,
                conflict: Conflict::Skip,
                popper: true,
                info: true,
                b2s_fix: true,
                convert_pac: true,
                dry_run: false,
            },
        );
        assert!(log.iter().any(|l| l.contains("skipped")), "{log:#?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn move_repoints_and_recycles_only_owned_files() {
        let (root, env, g) = crate::plan::tests::fake_install("move");
        make_db(&env, &g);
        let plan = crate::plan::build(
            &env,
            &g,
            &crate::plan::Options {
                bundle_pinmame: true,
                medias: true,
            },
        );
        assert!(plan.popper_media.iter().all(|m| m.src.exists()));
        let log = run_sync(
            &env,
            plan.clone(),
            RunOpts {
                mode: Mode::Move,
                conflict: Conflict::Skip,
                popper: true,
                info: true,
                b2s_fix: true,
                convert_pac: true,
                dry_run: false,
            },
        );
        assert!(log.iter().any(|l| l.starts_with("Done: 1 ok")), "{log:#?}");
        for i in &plan.items {
            assert!(i.dst.exists(), "{}", i.dst.display());
            // Popper media moves to the X2 folder, so its 10.8 copy goes too.
            let kept = i.owner == Owner::Shared && i.kind != crate::plan::Kind::Media;
            assert_eq!(i.src.exists(), kept, "{}", i.src.display());
        }
        let c = rusqlite::Connection::open(&env.db_path).unwrap();
        let (emu, file): (i64, String) = c
            .query_row(
                "SELECT EMUID, GameFileName FROM Games WHERE GameID = 3",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((emu, file.as_str()), (7, plan.dst_game_file.as_str()));
        assert!(plan
            .popper_media
            .iter()
            .all(|m| m.dst.exists() && !m.src.exists()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dry_run_touches_nothing() {
        let (root, env, g) = crate::plan::tests::fake_install("dry");
        let plan = crate::plan::build(
            &env,
            &g,
            &crate::plan::Options {
                bundle_pinmame: true,
                medias: true,
            },
        );
        let _ = run_sync(
            &env,
            plan.clone(),
            RunOpts {
                mode: Mode::Move,
                conflict: Conflict::Skip,
                popper: true,
                info: true,
                b2s_fix: true,
                convert_pac: true,
                dry_run: true,
            },
        );
        assert!(!plan.dst_dir.exists());
        assert!(plan.vpx.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// Copies one real table from the cabinet into a scratch folder (nothing in
/// the installs or the Popper DB changes). `cargo test -- --ignored real_copy`
/// with VPXMIG_GAME=<GameID> and VPXMIG_OUT=<folder>.
#[cfg(test)]
mod real {
    use super::*;

    #[test]
    #[ignore]
    fn real_copy_to_scratch() {
        let out = PathBuf::from(std::env::var("VPXMIG_OUT").expect("VPXMIG_OUT"));
        let id: i64 = std::env::var("VPXMIG_GAME").expect("VPXMIG_GAME").parse().unwrap();
        let (mut env, games) = crate::popper::load(Path::new(crate::popper::DEFAULT_DB)).unwrap();
        env.dst_tables = out.join("tables");
        env.dst_media = out.join("POPMedia X2");
        env.backups = out.join("backups");
        let g = games.iter().find(|g| g.id == id).unwrap();
        let plan = crate::plan::build(&env, g, &crate::plan::Options { bundle_pinmame: true, medias: true });
        let (tx, rx) = std::sync::mpsc::channel();
        run(env, vec![plan], RunOpts { mode: Mode::Copy, conflict: Conflict::Skip, popper: false, info: true, b2s_fix: true, convert_pac: true, dry_run: false }, tx, Arc::new(AtomicBool::new(false)));
        for m in rx.try_iter() {
            if let Msg::Log(s) = m {
                println!("{s}");
            }
        }
    }
}
