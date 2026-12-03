//! Works out, for one Popper game, every file that belongs with it and where
//! it goes in the VPX 10.9 folder-per-table layout (docs\FileLayout.md, and
//! the plugin search paths checked against the 10.9 source).

use crate::popper::{Env, Game};
use crate::scan;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Who else may need the source after it is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// Only this table uses it: deleted (to the Recycle Bin) after a verified move.
    Table,
    /// May be shared (ROMs, NVRAM, PUP packs, music, DMD folders): never deleted.
    Shared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Table,
    Companion,
    Media,
    PinMame,
    AltSound,
    Color,
    Pup,
    Music,
    DmdFolder,
    PopperMedia,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Table => "table",
            Kind::Companion => "companion",
            Kind::Media => "medias",
            Kind::PinMame => "pinmame",
            Kind::AltSound => "altsound",
            Kind::Color => "colorization",
            Kind::Pup => "PUP pack",
            Kind::Music => "music",
            Kind::DmdFolder => "DMD folder",
            Kind::PopperMedia => "Popper media (X2)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Item {
    pub kind: Kind,
    pub src: PathBuf,
    pub dst: PathBuf,
    pub owner: Owner,
    pub is_dir: bool,
    pub bytes: u64,
    pub files: u64,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub game: Game,
    /// The .vpx in the 10.8 tables folder.
    pub vpx: PathBuf,
    pub folder_name: String,
    pub dst_dir: PathBuf,
    /// GameFileName for the 10.9 emulator: `<folder>\<file>.vpx`.
    pub dst_game_file: String,
    pub roms: Vec<String>,
    pub items: Vec<Item>,
    /// Popper media copied to the 10.9 emulator's POPMedia folders (only
    /// used when the Popper DB is updated).
    pub popper_media: Vec<Item>,
    pub info_path: PathBuf,
    pub warnings: Vec<String>,
    /// The 10.9 table folder already exists.
    pub exists: bool,
}

impl Plan {
    pub fn bytes(&self, with_popper_media: bool) -> u64 {
        let pm = if with_popper_media {
            self.popper_media.iter().map(|i| i.bytes).sum()
        } else {
            0
        };
        self.items.iter().map(|i| i.bytes).sum::<u64>() + pm
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Put ROM, NVRAM, cfg and hiscore files in `<table>\pinmame\`. Off means
    /// 10.9 falls back to Visual PinMAME's own folders (shared with 10.8).
    pub bundle_pinmame: bool,
    pub medias: bool,
}

/// Popper media folder -> 10.9 `medias` type (FileLayout.md). Popper's "Menu"
/// screen is the FullDMD.
pub const MEDIA_TYPES: &[(&str, &str)] = &[
    ("PlayField", "Playfield"),
    ("BackGlass", "Backglass"),
    ("DMD", "DMD"),
    ("Menu", "FullDMD"),
    ("Topper", "Topper"),
    ("Wheel", "Wheel"),
    ("GameHelp", "GameHelp"),
    ("GameInfo", "GameInfo"),
    ("Loading", "Loading"),
    ("Audio", "Audio"),
    ("AudioLaunch", "AudioLaunch"),
    ("Other2", "Other"),
];

/// Tables-folder subfolders that are never a table's DMD folder.
const NOT_DMD_DIRS: &[&str] = &[
    "plugins",
    "plugins64",
    "b2stools",
    "screenrestemplates",
    "user",
    "cache",
    "music",
    "scripts",
];
/// PUPVideos subfolders that aren't PUP packs.
const NOT_PUP_DIRS: &[&str] = &["pinupmenu", "pup-pack_name", "default"];

fn ci_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Directory entries, sorted, as (name, path, is_dir).
fn list(dir: &Path) -> Vec<(String, PathBuf, bool)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        e.path(),
                        is_dir,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|a| a.0.to_lowercase());
    v
}

/// Finds `name` in `dir`, ignoring case.
fn find_ci(dir: &Path, name: &str) -> Option<(PathBuf, bool)> {
    let direct = dir.join(name);
    if let Ok(m) = std::fs::metadata(&direct) {
        // Windows paths are case-insensitive already; keep the on-disk case.
        return list(dir)
            .into_iter()
            .find(|(n, _, _)| ci_eq(n, name))
            .map(|(_, p, d)| (p, d))
            .or(Some((direct, m.is_dir())));
    }
    None
}

pub fn size_of(p: &Path) -> (u64, u64) {
    match std::fs::metadata(p) {
        Ok(m) if m.is_dir() => list(p).iter().fold((0, 0), |(b, f), (_, c, _)| {
            let (cb, cf) = size_of(c);
            (b + cb, f + cf)
        }),
        Ok(m) => (m.len(), 1),
        Err(_) => (0, 0),
    }
}

fn stem(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
}

fn ext(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

struct Builder<'a> {
    items: Vec<Item>,
    warnings: Vec<String>,
    seen: BTreeSet<String>,
    _env: &'a Env,
}

impl Builder<'_> {
    fn add(&mut self, kind: Kind, src: PathBuf, dst: PathBuf, owner: Owner) {
        let key = dst.to_string_lossy().to_lowercase();
        if !self.seen.insert(key) {
            return;
        }
        let is_dir = src.is_dir();
        let (bytes, files) = size_of(&src);
        self.items.push(Item {
            kind,
            src,
            dst,
            owner,
            is_dir,
            bytes,
            files,
        });
    }
}

/// Builds the plan for one game. Never touches anything.
pub fn build(env: &Env, game: &Game, opts: &Options) -> Plan {
    let vpx = env.src_tables.join(&game.file_name);
    let vpx_name = Path::new(&game.file_name)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let folder_name = stem(&vpx_name).to_string();
    let dst_dir = env.dst_tables.join(&folder_name);
    let mut b = Builder {
        items: Vec::new(),
        warnings: Vec::new(),
        seen: BTreeSet::new(),
        _env: env,
    };

    if !vpx.is_file() {
        b.warnings
            .push(format!("table file not found: {}", vpx.display()));
    }
    b.add(
        Kind::Table,
        vpx.clone(),
        dst_dir.join(&vpx_name),
        Owner::Table,
    );

    // Companions next to the .vpx with the same name (.ini, .vbs, .directb2s,
    // .pov, .txt...), and a backglass named after the Popper game if that differs.
    let src_dir = vpx
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| env.src_tables.clone());
    let vpx_stem = stem(&vpx_name).to_string();
    for (name, path, is_dir) in list(&src_dir) {
        if is_dir || ci_eq(&name, &vpx_name) {
            continue;
        }
        let s = stem(&name);
        if ci_eq(s, &vpx_stem)
            || (ci_eq(s, &game.name) && ext(&name).eq_ignore_ascii_case("directb2s"))
        {
            let dst_name = format!("{vpx_stem}.{}", ext(&name));
            b.add(Kind::Companion, path, dst_dir.join(dst_name), Owner::Table);
        }
    }

    // The script tells us the ROM, PUP pack, music and DMD folders.
    let script = if vpx.is_file() {
        match scan::table_script(&vpx) {
            Ok(s) => s,
            Err(e) => {
                b.warnings.push(format!("couldn't read the script: {e:#}"));
                String::new()
            }
        }
    } else {
        String::new()
    };
    let lits = scan::literals(&script);

    // ROMs: Popper's ROM field, then any literal that names a zip in roms\.
    let roms_dir = env.vpm.join("roms");
    let mut roms: Vec<String> = Vec::new();
    let push_rom = |r: &str, roms: &mut Vec<String>| {
        if !r.is_empty() && !roms.iter().any(|x| ci_eq(x, r)) {
            roms.push(r.to_string());
        }
    };
    if let Some(r) = &game.rom {
        push_rom(r, &mut roms);
    }
    for l in &lits {
        let l = l.trim();
        if l.len() >= 2
            && !l.contains(['\\', '/', '.', ' '])
            && find_ci(&roms_dir, &format!("{l}.zip")).is_some()
        {
            push_rom(l, &mut roms);
        }
    }
    // Only keep ROMs that exist (Popper's field can be stale), but say so.
    // (For originals Popper's ROM field often holds the PUP pack name.)
    roms.retain(|r| {
        let ok = find_ci(&roms_dir, &format!("{r}.zip")).is_some();
        if !ok && find_ci(&env.pup, r).is_none() {
            b.warnings
                .push(format!("ROM {r} not found in {}", roms_dir.display()));
        }
        ok
    });

    for rom in &roms {
        if opts.bundle_pinmame {
            let pm = dst_dir.join("pinmame");
            for (sub, file) in [
                ("roms", format!("{rom}.zip")),
                ("nvram", format!("{rom}.nv")),
                ("cfg", format!("{rom}.cfg")),
                ("hi", format!("{rom}.hi")),
            ] {
                if let Some((p, false)) = find_ci(&env.vpm.join(sub), &file) {
                    b.add(Kind::PinMame, p, pm.join(sub).join(&file), Owner::Shared);
                }
            }
        }
        if let Some((p, true)) = find_ci(&env.vpm.join("altsound"), rom) {
            b.add(
                Kind::AltSound,
                p,
                dst_dir.join("altsound").join(rom),
                Owner::Shared,
            );
        }
        if let Some((p, true)) = find_ci(&env.vpm.join("altcolor"), rom) {
            // 10.9's Serum and VNI plugins don't read VPinMAME's altcolor folder.
            let files = list(&p);
            let has = |exts: &[&str]| {
                files
                    .iter()
                    .any(|(n, _, _)| exts.iter().any(|e| ext(n).eq_ignore_ascii_case(e)))
            };
            let target = if has(&["cRZ", "cROM", "cROMc"]) {
                dst_dir.join("serum").join(rom)
            } else if has(&["vni", "pal", "pac"]) {
                // 10.9's VNI plugin loads <rom>.pal or pin2dmd.pal (+ .vni) only.
                if !has(&["pal"]) && crate::pac::key_from_dmddevice(&env.vpm.join("DmdDevice.ini")).is_none() {
                    b.warnings.push(format!(
                        "colorization for {rom} is .pac only and DmdDevice.ini has no vni.key to convert it: 10.9's VNI plugin can't load it"
                    ));
                }
                dst_dir.join("vni").join(rom)
            } else {
                dst_dir.join("pinmame").join("altcolor").join(rom)
            };
            b.add(Kind::Color, p, target, Owner::Shared);
        }
    }

    // PUP packs: a literal or a ROM naming a PUPVideos folder.
    let pups: Vec<(String, PathBuf, bool)> = list(&env.pup)
        .into_iter()
        .filter(|(n, _, d)| *d && !NOT_PUP_DIRS.iter().any(|x| ci_eq(x, n)))
        .collect();
    let popper_rom = game.rom.as_deref().unwrap_or("");
    for (name, path, _) in &pups {
        let used = roms.iter().any(|r| ci_eq(r, name))
            || ci_eq(popper_rom, name)
            || lits.iter().any(|l| ci_eq(&scan::clean_path(l), name));
        if used && size_of(path).1 > 0 {
            b.add(
                Kind::Pup,
                path.clone(),
                dst_dir.join("pupvideos").join(name),
                Owner::Shared,
            );
        }
    }

    // Music: PlayMusic paths are relative to the music folder, so a
    // literal "KISS\track.mp3" means the Music\KISS folder.
    let music = list(&env.music);
    for (name, path, is_dir) in &music {
        let used = lits.iter().any(|l| {
            let c = scan::clean_path(l);
            if *is_dir {
                c.contains('\\') && ci_eq(&scan::first_component(l), name) || ci_eq(&c, name)
            } else {
                ci_eq(&c, name)
            }
        });
        if used {
            b.add(
                Kind::Music,
                path.clone(),
                dst_dir.join("music").join(name),
                Owner::Shared,
            );
        }
    }

    // UltraDMD / FlexDMD folders, resolved by the script against the table folder.
    for (name, path, is_dir) in list(&src_dir) {
        if !is_dir || NOT_DMD_DIRS.iter().any(|x| ci_eq(x, &name)) {
            continue;
        }
        if lits.iter().any(|l| ci_eq(&scan::first_component(l), &name)) {
            b.add(Kind::DmdFolder, path, dst_dir.join(&name), Owner::Shared);
        }
    }

    // Popper media -> medias\(Type) <folder>.<ext>, and the Popper copy for
    // the 10.9 emulator.
    let mut popper_media = Vec::new();
    for (folder, _, is_dir) in list(&env.src_media) {
        if !is_dir {
            continue;
        }
        let ty = MEDIA_TYPES
            .iter()
            .find(|(p, _)| ci_eq(p, &folder))
            .map(|(_, t)| *t);
        for (name, path, d) in list(&env.src_media.join(&folder)) {
            if d || !ci_eq(stem(&name), &game.name) {
                continue;
            }
            if let (true, Some(ty)) = (opts.medias, ty) {
                let dst = dst_dir
                    .join("medias")
                    .join(format!("({ty}) {folder_name}.{}", ext(&name)));
                b.add(Kind::Media, path.clone(), dst, Owner::Shared);
            }
            let (bytes, files) = size_of(&path);
            popper_media.push(Item {
                kind: Kind::PopperMedia,
                dst: env.dst_media.join(&folder).join(&name),
                src: path,
                owner: Owner::Table,
                is_dir: false,
                bytes,
                files,
            });
        }
    }

    if roms.is_empty()
        && lits
            .iter()
            .any(|l| l.eq_ignore_ascii_case("VPinMAME.Controller"))
    {
        b.warnings
            .push("the script creates a VPinMAME controller, but no ROM zip was matched".into());
    }

    Plan {
        vpx,
        dst_game_file: format!("{folder_name}\\{vpx_name}"),
        info_path: dst_dir.join(format!("{folder_name}.info")),
        exists: dst_dir.exists(),
        folder_name,
        dst_dir,
        roms,
        items: b.items,
        popper_media,
        warnings: b.warnings,
        game: game.clone(),
    }
}

/// Strips a trailing "(Manufacturer Year)" from Popper's display name,
/// since 10.9 shows those separately.
pub fn title(g: &Game) -> String {
    let d = g.display.trim();
    if let (Some(open), true) = (d.rfind('('), d.ends_with(')')) {
        let inner = &d[open + 1..d.len() - 1];
        let year_ok = g
            .year
            .map(|y| inner.contains(&y.to_string()))
            .unwrap_or(false);
        let maker_ok = g
            .manufacturer
            .as_deref()
            .map(|m| inner.to_lowercase().contains(&m.to_lowercase()))
            .unwrap_or(false);
        if year_ok || maker_ok {
            let t = d[..open].trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    d.to_string()
}

/// The `.info` contents (FileLayout.md): Info and User only; VPX owns "VPX".
pub fn info_json(g: &Game) -> serde_json::Value {
    use serde_json::{json, Map, Value};
    let mut info = Map::new();
    info.insert("Title".into(), json!(title(g)));
    if !g.authors.is_empty() {
        info.insert("Authors".into(), json!(g.authors));
    }
    if let Some(m) = &g.manufacturer {
        info.insert("Manufacturer".into(), json!(m));
    }
    if let Some(y) = g.year {
        info.insert("Year".into(), json!(y));
    }
    if let Some(v) = &g.vps {
        info.insert("VPSId".into(), json!(v));
    }
    if let Some(i) = &g.ipdb {
        info.insert("IPDBId".into(), json!(i));
    }
    let mut user = Map::new();
    user.insert("Rating".into(), json!((g.rating.clamp(0, 5) * 2) as u8));
    if !g.tags.is_empty() {
        user.insert("Tags".into(), json!(g.tags));
    }
    if let Some(s) = &g.stats {
        if let Some(lr) = s.last_played.as_deref().and_then(popper_time_to_utc) {
            user.insert("LastRun".into(), json!(lr));
        }
        user.insert("StartCount".into(), json!(s.plays));
        user.insert("RunTime".into(), json!(s.secs));
    }
    let mut root = Map::new();
    root.insert("Info".into(), Value::Object(info));
    root.insert("User".into(), Value::Object(user));
    Value::Object(root)
}

/// Popper stores local times like `2026-11-21 20:32:11.825`.
fn popper_time_to_utc(s: &str) -> Option<String> {
    use chrono::{Local, NaiveDateTime, TimeZone, Utc};
    let n = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f").ok()?;
    let l = Local.from_local_datetime(&n).earliest()?;
    Some(
        l.with_timezone(&Utc)
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string(),
    )
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::popper::Stats;

    fn game() -> Game {
        Game {
            id: 3,
            name: "AC-DC (LUCI Premium) (Stern 2013)".into(),
            display: "AC/DC (LUCI Premium) (Stern 2013)".into(),
            file_name: "AC-DC (LUCI Premium) (Stern 2013).vpx".into(),
            manufacturer: Some("Stern".into()),
            year: Some(2013),
            rom: None,
            tags: vec!["VR".into()],
            rating: 5,
            authors: vec!["VPW".into()],
            ipdb: Some("6060".into()),
            vps: Some("kGBkVb-v".into()),
            stats: Some(Stats {
                last_played: Some("2026-11-21 20:32:11.825".into()),
                plays: 21,
                secs: 4754,
            }),
        }
    }

    #[test]
    fn title_drops_maker_year() {
        assert_eq!(title(&game()), "AC/DC (LUCI Premium)");
    }

    #[test]
    fn info_has_user_fields() {
        let v = info_json(&game());
        assert_eq!(v["User"]["Rating"], 10);
        assert_eq!(v["User"]["StartCount"], 21);
        assert_eq!(v["Info"]["IPDBId"], "6060");
        assert!(v.get("VPX").is_none());
    }

    pub fn fake_install(tag: &str) -> (PathBuf, Env, Game) {
        let root = std::env::temp_dir().join(format!("vpxmig-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let t = root.join("VisualPinball").join("Tables");
        let vpm = root.join("VisualPinball").join("VPinMAME");
        for d in [
            &t,
            &vpm.join("roms"),
            &vpm.join("nvram"),
            &vpm.join("altcolor").join("acd_170h"),
            &root.join("PUPVideos").join("acd_170h"),
            &root.join("VisualPinball").join("Music").join("ACDC"),
            &t.join("ACDC.UltraDMD"),
            &root.join("media").join("Wheel"),
        ] {
            std::fs::create_dir_all(d).unwrap();
        }
        let g = game();
        std::fs::write(t.join(&g.file_name), b"not a real vpx").unwrap();
        std::fs::write(
            t.join("AC-DC (LUCI Premium) (Stern 2013).vbs"),
            "Const cGameName = \"acd_170h\"\nPlayMusic \"ACDC\\x.mp3\"\nx = \".\\ACDC.UltraDMD\"\n",
        )
        .unwrap();
        std::fs::write(
            t.join("AC-DC (LUCI Premium) (Stern 2013).directb2s"),
            b"b2s",
        )
        .unwrap();
        std::fs::write(vpm.join("roms").join("acd_170h.zip"), b"rom").unwrap();
        std::fs::write(
            root.join("PUPVideos").join("acd_170h").join("screens.pup"),
            b"pup",
        )
        .unwrap();
        std::fs::write(vpm.join("nvram").join("acd_170h.nv"), b"nv").unwrap();
        std::fs::write(
            vpm.join("altcolor").join("acd_170h").join("acd_170h.cROMc"),
            b"c",
        )
        .unwrap();
        std::fs::write(
            root.join("media")
                .join("Wheel")
                .join(format!("{}.png", g.name)),
            b"png",
        )
        .unwrap();
        let env = Env {
            db_path: root.join("PUPDatabase.db"),
            src_emu: 1,
            src_tables: t.clone(),
            src_media: root.join("media"),
            vpm: vpm.clone(),
            pup: root.join("PUPVideos"),
            music: root.join("VisualPinball").join("Music"),
            dst_emu: 7,
            dst_tables: root.join("tables109"),
            dst_emu_games: root.join("tables109"),
            dst_media: root.join("media2"),
            backups: root.join("backups"),
            screens: Default::default(),
        };
        (root, env, g)
    }

    #[test]
    fn plan_on_a_fake_install() {
        let (root, env, g) = fake_install("plan");
        let p = build(
            &env,
            &g,
            &Options {
                bundle_pinmame: true,
                medias: true,
            },
        );
        let rel: Vec<String> = p
            .items
            .iter()
            .map(|i| {
                i.dst
                    .strip_prefix(&p.dst_dir)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(p.roms, vec!["acd_170h"]);
        for want in [
            "AC-DC (LUCI Premium) (Stern 2013).vpx",
            "AC-DC (LUCI Premium) (Stern 2013).vbs",
            "AC-DC (LUCI Premium) (Stern 2013).directb2s",
            "pinmame\\roms\\acd_170h.zip",
            "pinmame\\nvram\\acd_170h.nv",
            "serum\\acd_170h",
            "pupvideos\\acd_170h",
            "music\\ACDC",
            "ACDC.UltraDMD",
            "medias\\(Wheel) AC-DC (LUCI Premium) (Stern 2013).png",
        ] {
            assert!(rel.iter().any(|r| r == want), "missing {want} in {rel:?}");
        }
        assert_eq!(
            p.dst_game_file,
            "AC-DC (LUCI Premium) (Stern 2013)\\AC-DC (LUCI Premium) (Stern 2013).vpx"
        );
        assert_eq!(p.popper_media.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
