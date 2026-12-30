//! Table Sound & Volume, on the phone remote: how loud a VPX table is. These are
//! VPX's own volumes (`[Player]` of the table's `.ini`, over VPX's own):
//! `MusicVolume` is the backglass speakers' (music, callouts, the game's
//! program), `SoundVolume` the playfield's mechanical sounds, and in 10.9
//! `HapticVolume` a copy of those for a shaker's sound device. In 10.8
//! `MusicVolume` is only for music files the script plays: a ROM's sound comes
//! from Visual PinMAME, which has a volume of its own for it (see `pinmame`).
//!
//! In 10.9 each source that plays on the backglass has a level of its own too,
//! `AudioSource.<plugin>.Gain`: 0 to 2, where 1 leaves it as it is.
//!
//! VPX reads them as the table starts, so they're saved as Table Options'
//! are, with the same copies, Undo and `settle`.
//!
//! Above them is the volume the game keeps itself, which only its own menu can
//! change: the page has buttons for that, and a picture of the screen it's on.
//!
//! Below them are the options about sound in the table's script (see
//! `TableOption::is_sound`), which Table Options leaves out.

use crate::fit::Target;
use crate::pinmame;
use crate::tableopts::{changed_here, has_undo, ini_at, number, save_page, sounds, undo_page, Change, Item, Row, TableFile, PLAYER_SECTION, ROM_SECTION, SOUND};
use rp_config::options::{Format, Game, Options, Service, TableOption};
use rp_config::vpx::Ini;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// What the page is told.
#[derive(Debug, Serialize)]
pub struct Info {
    /// Names the table in Save and Undo.
    pub table: String,
    /// The buttons that change the game's own volume, if it has one.
    pub rom: Option<&'static str>,
    pub volumes: Vec<VolumeRow>,
    /// The script's own.
    pub options: Vec<Row>,
    /// There is a Save to undo.
    pub undo: bool,
}

#[derive(Debug, Serialize)]
pub struct VolumeRow {
    #[serde(flatten)]
    row: Row,
    from: &'static str,
    source: bool,
}

/// One volume, before what's saved for it.
struct Volume {
    /// The section of the `.ini` it's in, or `ROM_SECTION`.
    section: &'static str,
    /// The file it's in, if that isn't the table's `.ini`.
    file: Option<PathBuf>,
    option: TableOption,
    /// What plays it, for the page.
    from: &'static str,
    /// One of the sources that play on the backglass, not a volume of VPX's own.
    source: bool,
}

/// Where a sound pack's own settings say whether it follows the volume the
/// game keeps itself ("ROM Volume"): only `1` is yes.
const PACK_SECTION: &str = "system";
const PACK_KEY: &str = "rom_volume_ctrl";

/// The switch for a sound pack that ignores ROM Volume, if the table's does,
/// or did until a Save here. AltSound knows how these makers' games change
/// their volume; for others the setting does nothing.
fn pack_switch(backups: &Path, target: &Target, options: &Options, folder: Option<PathBuf>) -> Option<Volume> {
    if !matches!(options.service, Some(Service::Wpc | Service::Whitestar)) {
        return None;
    }
    // (AltSound makes a missing one, with the setting on.)
    let file = folder?.join("altsound.ini");
    let ini = ini_at(&file).ok().filter(|_| file.is_file())?;
    if ini.get(PACK_SECTION, PACK_KEY) == Some("1") && !changed_here(backups, &SOUND, &target.table.path, &file) {
        return None;
    }
    let option = TableOption::switch(PACK_KEY, "Sound Pack Follows ROM Volume");
    Some(Volume { section: PACK_SECTION, file: Some(file), option, from: "AltSound, for every table that uses this pack. If the pack goes quiet at the wrong times, turn this off.", source: false })
}

/// The volumes that count for the table, given its own settings.
fn volumes(backups: &Path, target: &Target, options: &Options, own: &Ini) -> Result<Vec<Volume>, String> {
    // A table without an .ini uses its folder's, and that one is VPX's own
    // when the table sits beside a portable VPX in a folder of that name.
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    if target.main_ini.as_deref().and_then(real).is_some_and(|main| real(&target.table.ini()) == Some(main)) {
        return Err("This table is in VPX's own folder and has no settings file yet, so its volumes would change every table's. In the table, press F12 and save its settings once first".into());
    }
    let main = match &target.main_ini {
        Some(p) => ini_at(p)?,
        None => Ini::default(),
    };
    // Without one of its own, the table has what VPX's settings say.
    let volume = |key: &str, label: &str| {
        let unset = TableOption::volume(key, label, 100.0).value(main.get(PLAYER_SECTION, key));
        Volume { section: PLAYER_SECTION, file: None, option: TableOption::volume(key, label, unset), from: "VPX", source: false }
    };
    let v109 = target.table.format == Format::V10_9;
    let mut list = Vec::new();
    let rom = options.rom.as_deref().filter(|_| !v109).and_then(pinmame::rom);
    if let Some(rom) = &rom {
        let unset = pinmame::default_volume();
        let now = pinmame::volume(rom).unwrap_or(unset);
        list.push(Volume { section: ROM_SECTION, file: None, option: TableOption::decibels(rom, "Game (ROM Music, Speech)", unset.into(), now.into()), from: "Visual PinMAME", source: false });
    }
    if v109 {
        list.push(volume("MusicVolume", "Backglass (Music, Callouts)"));
    } else if options.music {
        list.push(volume("MusicVolume", "Music Files"));
    }
    list.push(volume("SoundVolume", "Playfield (Mechanical Sounds)"));
    if !v109 {
        let folder = rom.filter(|r| pinmame::plays_pack(r)).and_then(|r| Some(pinmame::packs()?.join(r)));
        list.extend(pack_switch(backups, target, options, folder));
        return Ok(list);
    }
    let haptic = own.get(PLAYER_SECTION, "SoundDeviceHaptic").or(main.get(PLAYER_SECTION, "SoundDeviceHaptic"));
    if haptic.is_some_and(|d| !d.trim().is_empty()) {
        list.push(volume("HapticVolume", "Shaker / Exciters"));
    }
    // VPX's own plugins are on unless they're turned off, others only once
    // they're turned on.
    let on = |id: &str| {
        let get = |ini: &Ini| ini.get(&format!("Plugin.{id}"), "Enable").map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty());
        get(own).or_else(|| get(&main)).map_or(id != "B2SPro", |v| v != "0" && v != "false")
    };
    let folder = |section: &str, key: &str| [own, &main].iter().find_map(|i| i.get(section, key).filter(|f| !f.trim().is_empty())).map(|f| PathBuf::from(f.trim()));
    // A sound pack plays in place of the game's own sound. If it isn't sure
    // that there's one, both have their level.
    let packs = [beside(target, "altsound"), beside(target, "pinmame").join("altsound")];
    let all_packs = folder("Plugin.AltSound", "Folder");
    let pack = if options.game == Game::None || !on("AltSound") {
        Pack::None
    } else {
        let own = options.rom.as_ref().filter(|r| !r.is_empty()).and_then(|r| packs.iter().chain(&all_packs).map(|d| d.join(r)).find(|d| d.is_dir()));
        list.extend(pack_switch(backups, target, options, own));
        pack(target, options, &packs, all_packs)
    };
    let game = |game| options.game == game && pack != Pack::Found;
    let pup = pack_of_pup(target, options, folder("Plugin.PUP", "PUPFolder"));
    // There are two plugins for backglass files, each with its own level.
    let backglass = has_backglass_sounds(target);
    let sources = [
        ("VPMU", "Game (Music, Speech)", "VPMU", game(Game::Vpmu)),
        ("PinMAME", "Game (ROM Music, Speech)", "PinMAME, in VPX", game(Game::PinMame)),
        ("AltSound", "Sound Pack", "AltSound", pack != Pack::None),
        ("PUP", "PuP Pack", "PinUP Player, in VPX", pup != Pack::None),
        ("B2S", "Backglass File's Sounds", "B2S backglass", backglass),
        ("B2SPro", "Backglass File's Sounds", "B2S Pro backglass", backglass),
        ("WMP", "Music Player", "Windows Media Player, in VPX", options.wmp),
    ];
    for (id, label, from, used) in sources {
        let key = format!("AudioSource.{id}.Gain");
        // One that was set for this table counts too.
        if on(id) && (used || own.get(PLAYER_SECTION, &key).is_some_and(|v| !v.trim().is_empty())) {
            let unset = TableOption::gain(&key, label, 1.0).exact(main.get(PLAYER_SECTION, &key)).unwrap_or(1.0);
            list.push(Volume { section: PLAYER_SECTION, file: None, option: TableOption::gain(&key, label, unset), from, source: true });
        }
    }
    Ok(list)
}

/// A file or folder beside the table.
fn beside(target: &Target, name: &str) -> PathBuf {
    target.table.path.with_file_name(name)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Pack {
    None,
    /// There are packs, and nothing says whose.
    Unsure,
    Found,
}

/// Whether the table has a pack: a folder with its game's name in one of
/// `beside` the table, or in the one set for `all` tables.
fn pack(target: &Target, options: &Options, beside: &[PathBuf], all: Option<PathBuf>) -> Pack {
    if beside.iter().chain(&all).any(|d| options.names.iter().any(|n| d.join(n).is_dir())) {
        return Pack::Found;
    }
    let has_folder = |d: &PathBuf| std::fs::read_dir(d).is_ok_and(|d| d.flatten().any(|e| e.path().is_dir()));
    // By another name it can still be this table's, unless others are here too.
    if (options.names.is_empty() || !has_neighbours(&target.table.path)) && beside.iter().any(has_folder) { Pack::Unsure } else { Pack::None }
}

fn pack_of_pup(target: &Target, options: &Options, all: Option<PathBuf>) -> Pack {
    pack(target, options, &[beside(target, "pupvideos")], all.map(|d| d.join("pupvideos")))
}

/// Whether other tables share the table's folder.
fn has_neighbours(table: &Path) -> bool {
    let other = |p: PathBuf| p != table && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpx"));
    table.parent().and_then(|d| std::fs::read_dir(d).ok()).is_some_and(|d| d.flatten().any(|e| other(e.path())))
}

/// Whether the table's backglass file has sounds in it. It's XML, with the
/// pictures in it too, so it can be big: read in pieces, and only again once
/// it has changed.
fn has_backglass_sounds(target: &Target) -> bool {
    static KNOWN: Mutex<Option<(PathBuf, SystemTime, u64, bool)>> = Mutex::new(None);
    let path = target.table.path.with_extension("directb2s");
    let Some((time, size)) = std::fs::metadata(&path).ok().and_then(|m| Some((m.modified().ok()?, m.len()))) else { return false };
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((.., has)) = known().as_ref().filter(|(p, t, s, _)| (p, *t, *s) == (&path, time, size)) {
        return *has;
    }
    let Ok(has) = std::fs::File::open(&path).and_then(|f| contains(f, b"<Sound ")) else { return false };
    *known() = Some((path, time, size, has));
    has
}

fn contains(mut from: impl Read, what: &[u8]) -> std::io::Result<bool> {
    let mut buf = vec![0u8; 1 << 20];
    let mut kept = 0;
    loop {
        let n = from.read(&mut buf[kept..])?;
        if n == 0 {
            return Ok(false);
        }
        let end = kept + n;
        // (By its first byte: most of the file is base64, which has no '<'.)
        let mut at = 0;
        while let Some(i) = buf[at..end].iter().position(|&b| b == what[0]) {
            if buf[at + i..end].starts_with(what) {
                return Ok(true);
            }
            at += i + 1;
        }
        // It may straddle two pieces.
        let tail = end.min(what.len() - 1);
        buf.copy_within(end - tail..end, 0);
        kept = tail;
    }
}

fn items<'a>(volumes: &'a [Volume], options: &'a Options) -> Vec<Item<'a>> {
    volumes.iter().map(|v| Item { section: v.section, option: &v.option, file: v.file.as_deref() }).chain(sounds(options)).collect()
}

/// Which buttons work the menu the game keeps its own settings in, if it has
/// one: ROM Volume and ROM Service Menu lay them out by this name.
pub fn service_buttons(options: &Options, format: Format) -> Option<&'static str> {
    options.service.map(|s| match (s, format) {
        (Service::Door, _) => "door",
        (Service::Wpc, _) => "wpc",
        (Service::Sam, _) => "sam",
        (Service::MenuUpDownBack, _) => "menu-up-down-back",
        // Only 10.9's scripts have a door for these.
        (Service::Whitestar, Format::V10_9) => "whitestar-door",
        (Service::Whitestar, _) => "whitestar",
        (Service::Capcom, _) => "capcom",
    })
}

pub fn info(backups: &Path, target: &Target, options: &Options) -> Result<Info, String> {
    let own = ini_at(&target.table.ini())?;
    let volumes = volumes(backups, target, options, &own)?;
    let mut rows: Vec<Row> = items(&volumes, options).iter().map(|i| i.row(&SOUND, &own)).collect();
    let rom = service_buttons(options, target.table.format);
    let options = rows.split_off(volumes.len());
    let volumes = rows.into_iter().zip(&volumes).map(|(row, v)| VolumeRow { row, from: v.from, source: v.source }).collect();
    Ok(Info { table: number(&target.table.path), rom, volumes, options, undo: has_undo(backups, &SOUND, &target.table.path) })
}

/// Saves `wanted` (names and numbers) for the table. `running`: it's up,
/// or on its way.
pub fn save(backups: &Path, target: &Target, options: &Options, wanted: &[(String, f64)], running: bool) -> Result<Change, String> {
    let volumes = volumes(backups, target, options, &ini_at(&target.table.ini())?)?;
    save_page(backups, &SOUND, &target.table, &items(&volumes, options), wanted, running)
}

/// Puts the settings the last Save changed back to what they were.
pub fn undo(backups: &Path, table: &TableFile, running: bool) -> Result<Change, String> {
    undo_page(backups, &SOUND, table, running)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tableopts::settle;

    fn target(name: &str, format: Format) -> (Target, PathBuf) {
        let root = std::env::temp_dir().join(format!("rp-sound-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("main.ini"), "[Player]\nMusicVolume = 80\nSoundDeviceHaptic =\n").unwrap();
        (Target { title: "T".into(), table: TableFile { path: root.join("T.vpx"), format, vpx: PathBuf::new() }, main_ini: Some(root.join("main.ini")) }, root)
    }

    /// "name=value" of every volume shown.
    fn shown(t: &Target) -> Vec<String> {
        let info = serde_json::to_value(info(&t.table.path.with_file_name("backups"), t, &Options::default()).unwrap()).unwrap();
        info["volumes"].as_array().unwrap().iter().map(|r| format!("{}={}", r["key"].as_str().unwrap(), r["value"].as_f64().unwrap())).collect()
    }

    #[test]
    fn service_buttons_go_by_maker_and_vpx() {
        let of = |script: &str, format| service_buttons(&rp_config::options::parse(script, format), format);
        let sega = "LoadVPM \"01560000\", \"sega.vbs\", 3.10";
        assert_eq!((of(sega, Format::V10_8), of(sega, Format::V10_9)), (Some("whitestar"), Some("whitestar-door")));
        assert_eq!(of("LoadVPM \"01560000\", \"WPC.VBS\", 3.26", Format::V10_8), Some("wpc"));
        assert_eq!(of("LoadVPM \"01560000\", \"S11.VBS\", 3.26", Format::V10_8), None, "not yet");
        assert_eq!(of("Dim a", Format::V10_9), None);
    }

    #[test]
    fn shows_the_volumes_the_table_has() {
        let (t, root) = target("shows", Format::V10_9);
        // VPX's own setting, else its default; a shaker only with a device.
        assert_eq!(shown(&t), ["MusicVolume=80", "SoundVolume=100"]);
        std::fs::write(root.join("T.ini"), "[Player]\nSoundVolume = 45\nSoundDeviceHaptic = Shaker\n").unwrap();
        assert_eq!(shown(&t), ["MusicVolume=80", "SoundVolume=45", "HapticVolume=100"]);
        let old = Target { table: TableFile { format: Format::V10_8, ..t.table.clone() }, ..t.clone() };
        assert_eq!(shown(&old), ["SoundVolume=45"], "10.8 has no haptic volume, and music only for a script that plays it");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn saves_for_this_table_and_undoes_it() {
        let (t, root) = target("saves", Format::V10_9);
        let (backups, ini) = (root.join("backups"), root.join("T.ini"));
        let main = std::fs::read(root.join("main.ini")).unwrap();
        let before = "[Player]\nBallSize = 1\n\n[TableOption]\nMusicVolume = 3\n";
        std::fs::write(&ini, before).unwrap();
        assert!(save(&backups, &t, &Options::default(), &[("MusicVolume".into(), 45.0)], false).unwrap().message.starts_with("Saved 1 setting."));
        assert_eq!(shown(&t), ["MusicVolume=45", "SoundVolume=100"]);
        // The script's option of the same name is another thing.
        assert!(std::fs::read_to_string(&ini).unwrap().ends_with("[TableOption]\nMusicVolume = 3\n"));
        assert!(save(&backups, &t, &Options::default(), &[("MusicVolume".into(), 101.0)], false).is_err());
        assert!(save(&backups, &t, &Options::default(), &[("BallSize".into(), 1.0)], false).is_err());
        assert!(crate::tableopts::undo(&backups, &t.table, false).is_err(), "Table Options has nothing to undo");
        undo(&backups, &t.table, false).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), before);
        assert!(undo(&backups, &t.table, false).is_err());
        assert_eq!(std::fs::read(root.join("main.ini")).unwrap(), main, "VPX's own settings stay");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn vpx_own_settings_are_never_the_tables() {
        let (t, root) = target("own", Format::V10_9);
        // Tables beside a portable VPX, in a folder named as its .ini is.
        let folder = root.join("VPinballX");
        std::fs::create_dir_all(&folder).unwrap();
        let main = folder.join("VPinballX.ini");
        std::fs::write(&main, "[Player]\nMusicVolume = 80\n").unwrap();
        let t = Target { table: TableFile { path: folder.join("T.vpx"), ..t.table.clone() }, main_ini: Some(main.clone()), ..t };
        let backups = root.join("backups");
        assert!(info(&backups, &t, &Options::default()).is_err());
        assert!(save(&backups, &t, &Options::default(), &[("MusicVolume".into(), 45.0)], false).is_err());
        assert_eq!(std::fs::read_to_string(&main).unwrap(), "[Player]\nMusicVolume = 80\n");
        // With its own file, it's a table like any other.
        std::fs::write(folder.join("T.ini"), "").unwrap();
        save(&backups, &t, &Options::default(), &[("MusicVolume".into(), 45.0)], false).unwrap();
        assert_eq!(shown(&t)[0], "MusicVolume=45");
        assert_eq!(std::fs::read_to_string(&main).unwrap(), "[Player]\nMusicVolume = 80\n");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn volumes_saved_during_a_game_outlive_it() {
        let (t, root) = target("settle", Format::V10_9);
        let (backups, ini) = (root.join("backups"), root.join("T.ini"));
        let start = "[Player]\nMusicVolume = 60\n";
        std::fs::write(&ini, start).unwrap();
        assert!(save(&backups, &t, &Options::default(), &[("MusicVolume".into(), 45.0)], true).unwrap().message.ends_with("Restart the table to hear it."));
        // VPX writes what it started with as it closes.
        std::fs::write(&ini, start).unwrap();
        settle(&backups);
        assert_eq!(shown(&t)[0], "MusicVolume=45");
        // Set in its F12 menu meanwhile: that stays.
        save(&backups, &t, &Options::default(), &[("MusicVolume".into(), 30.0)], true).unwrap();
        std::fs::write(&ini, "[Player]\nMusicVolume = 72\n").unwrap();
        settle(&backups);
        assert_eq!(shown(&t)[0], "MusicVolume=72");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn has_the_scripts_sound_options_and_table_options_the_rest() {
        let (t, root) = target("script", Format::V10_9);
        let (backups, ini) = (root.join("backups"), root.join("T.ini"));
        // One has the name of a volume of VPX's.
        let options = rp_config::options::parse("x = T.Option(\"Mech Volume\",0,1,0.01,0.8,1)\nx = T.Option(\"Side Blades\",0,1,1,1,0)\nx = T.Option(\"SoundVolume Sounds\",0,1,1,0,0,Array(\"A\",\"B\"))", t.table.format);
        let keys = |rows: &serde_json::Value| -> Vec<String> { rows.as_array().unwrap().iter().map(|r| format!("{}={}", r["key"].as_str().unwrap(), (r["value"].as_f64().unwrap() * 100.0).round() / 100.0)).collect() };
        let sound = || serde_json::to_value(info(&backups, &t, &options).unwrap()).unwrap();
        let start = "[Player]\nMusicVolume = 60\n\n[TableOption]\nMech_Volume = 0.5\nSide_Blades = 0\n";
        std::fs::write(&ini, start).unwrap();
        assert_eq!(keys(&sound()["options"]), ["TableOption/Mech_Volume=0.5", "TableOption/SoundVolume_Sounds=0"]);
        assert_eq!(keys(&sound()["volumes"]), ["MusicVolume=60", "SoundVolume=100"]);
        let rest = serde_json::to_value(crate::tableopts::info(&backups, &t, &options).unwrap()).unwrap();
        assert_eq!((keys(&rest["options"]), &rest["sound"]), (vec!["Side_Blades=0".to_string()], &serde_json::json!(true)));
        // Not one of Table Options' any more, nor the other way round.
        assert!(crate::tableopts::save(&backups, &t.table, &options, &[("Mech_Volume".into(), 0.6)], false).is_err());
        assert!(save(&backups, &t, &options, &[("TableOption/Side_Blades".into(), 1.0)], false).is_err());
        // Both kinds in one Save, during a game, and VPX writes its own as it closes.
        let wanted = [("MusicVolume".into(), 45.0), ("TableOption/Mech_Volume".into(), 0.7)];
        assert!(save(&backups, &t, &options, &wanted, true).unwrap().message.starts_with("Saved 2 settings."));
        let saved = "[Player]\nMusicVolume = 45\n\n[TableOption]\nMech_Volume = 0.7\nSide_Blades = 0\n";
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), saved);
        std::fs::write(&ini, start).unwrap();
        settle(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), saved);
        // One Undo for both.
        undo(&backups, &t.table, false).unwrap();
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), start);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn shows_a_level_for_each_source_the_table_has() {
        let (t, root) = target("sources", Format::V10_9);
        std::fs::write(root.join("main.ini"), "[Player]\nAudioSource.PUP.Gain = 0.505523\nAudioSource.B2S.Gain =\n").unwrap();
        let of = |t: &Target, options: &Options| -> Vec<String> {
            let info = serde_json::to_value(info(&root.join("backups"), t, options).unwrap()).unwrap();
            let rows = info["volumes"].as_array().unwrap().iter().filter(|r| r["source"] == true);
            rows.map(|r| format!("{}={}", r["key"].as_str().unwrap().split('.').nth(1).unwrap(), (r["value"].as_f64().unwrap() * 1e6).round() / 1e6)).collect()
        };
        let game = |game| Options { game, ..Options::default() };
        assert!(of(&t, &game(Game::None)).is_empty());
        assert_eq!(of(&t, &game(Game::Vpmu)), ["VPMU=1"]);
        // A script that could start PinUP Player has nothing to play without a pack.
        assert_eq!(of(&t, &Options { pup: true, wmp: true, ..game(Game::PinMame) }), ["PinMAME=1", "WMP=1"]);
        std::fs::create_dir_all(root.join("pupvideos").join("mm")).unwrap();
        std::fs::create_dir_all(root.join("altsound").join("mm")).unwrap();
        std::fs::write(root.join("T.directb2s"), "<B2S><Image Value=\"AAAA\"/><Sounds><Sound Name=\"a\"/></Sounds></B2S>").unwrap();
        let named = |name: &str| Options { names: vec![name.into()], ..game(Game::PinMame) };
        assert_eq!(of(&t, &named("mm")), ["AltSound=1", "PUP=0.505523", "B2S=1"], "a sound pack plays instead of the ROM");
        // A pack with another name, or for a script that doesn't say: maybe.
        assert_eq!(of(&t, &named("mm_109c")), ["PinMAME=1", "AltSound=1", "PUP=0.505523", "B2S=1"]);
        assert_eq!(of(&t, &game(Game::PinMame)), ["PinMAME=1", "AltSound=1", "PUP=0.505523", "B2S=1"]);
        // In a folder with other tables it's another's.
        std::fs::write(root.join("Other.vpx"), "").unwrap();
        assert_eq!(of(&t, &named("mm_109c")), ["PinMAME=1", "B2S=1"]);
        assert_eq!(of(&t, &named("mm")), ["AltSound=1", "PUP=0.505523", "B2S=1"]);
        std::fs::remove_file(root.join("Other.vpx")).unwrap();
        // Which plugins are on, and the folder for all tables' packs.
        let main = std::fs::read_to_string(root.join("main.ini")).unwrap();
        let all = root.join("all");
        std::fs::create_dir_all(all.join("mm_109c")).unwrap();
        std::fs::write(root.join("main.ini"), format!("{main}[Plugin.B2S]\nEnable = 0\n[Plugin.B2SPro]\nEnable = 1\n[Plugin.PUP]\nEnable = 0\n[Plugin.AltSound]\nEnable =\nFolder = {}\n", all.display())).unwrap();
        assert_eq!(of(&t, &named("mm_109c")), ["AltSound=1", "B2SPro=1"]);
        std::fs::write(root.join("main.ini"), format!("{main}[Plugin.AltSound]\nEnable = 0\n")).unwrap();
        assert_eq!(of(&t, &named("mm")), ["PinMAME=1", "PUP=0.505523", "B2S=1"]);
        std::fs::write(root.join("main.ini"), main).unwrap();
        assert_eq!(of(&t, &game(Game::None)), ["PUP=0.505523", "B2S=1"]);
        let old = Target { table: TableFile { format: Format::V10_8, ..t.table.clone() }, ..t.clone() };
        assert!(of(&old, &game(Game::PinMame)).is_empty(), "10.8 has none");
        // Saved for the table, it shows even if the source isn't found.
        save(&root.join("backups"), &t, &game(Game::PinMame), &[("AudioSource.AltSound.Gain".into(), 0.7)], false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("T.ini")).unwrap().replace('\r', ""), "[Player]\nAudioSource.AltSound.Gain = 0.7\n");
        assert_eq!(of(&t, &game(Game::None))[0], "AltSound=0.7");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_level_saved_during_a_game_outlives_a_finer_one() {
        let (t, root) = target("finer", Format::V10_9);
        let (backups, ini) = (root.join("backups"), root.join("T.ini"));
        let options = Options { names: vec!["mm".into()], ..Options::default() };
        std::fs::create_dir_all(root.join("pupvideos").join("mm")).unwrap();
        let level = |n: f64| save(&backups, &t, &options, &[("AudioSource.PUP.Gain".into(), n)], true).unwrap();
        // The table's own, then only VPX's.
        for (own, main) in [("[Player]\nAudioSource.PUP.Gain = 0.505523\n", ""), ("", "[Player]\nAudioSource.PUP.Gain = 0.505523\n")] {
            std::fs::write(&ini, own).unwrap();
            std::fs::write(root.join("main.ini"), main).unwrap();
            level(0.8);
            let read = || std::fs::read_to_string(&ini).unwrap().replace('\r', "").trim().to_string();
            let saved = read();
            // VPX writes what it started with as it closes.
            std::fs::write(&ini, "[Player]\nAudioSource.PUP.Gain = 0.505523\n").unwrap();
            settle(&backups);
            assert_eq!(read(), saved);
            // Undone meanwhile: it's what it was, to the last digit.
            level(0.9);
            undo(&backups, &t.table, true).unwrap();
            settle(&backups);
            assert_eq!(read(), saved);
            // Set in its F12 menu: that stays.
            level(0.3);
            std::fs::write(&ini, "[Player]\nAudioSource.PUP.Gain = 0.81\n").unwrap();
            settle(&backups);
            assert_eq!(std::fs::read_to_string(&ini).unwrap(), "[Player]\nAudioSource.PUP.Gain = 0.81\n");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_sound_pack_that_ignores_rom_volume_has_a_switch() {
        const PACK: &str = "; rom_volume_ctrl   : 0 turns this off\r\n\r\n[system]\r\nrecord_sound_cmds = 0\r\nrom_volume_ctrl = 0\r\ncmd_skip_count = 0\r\n\r\n[format]\r\nformat = altsound\r\n";
        const SWITCH: &str = "system/rom_volume_ctrl";
        let rom = "rptest_pack";
        for format in [Format::V10_8, Format::V10_9] {
            let v108 = format == Format::V10_8;
            let (t, root) = target(if v108 { "pack8" } else { "pack9" }, format);
            let backups = root.join("backups");
            let folder = if v108 { pinmame::packs().unwrap() } else { root.join("pinmame").join("altsound") }.join(rom);
            std::fs::create_dir_all(&folder).unwrap();
            let ini = folder.join("altsound.ini");
            let options = Options { rom: Some(rom.into()), names: vec![rom.into()], game: Game::PinMame, service: Some(Service::Wpc), ..Options::default() };
            let shown = |o: &Options| -> Option<f64> {
                let info = serde_json::to_value(info(&backups, &t, o).unwrap()).unwrap();
                info["volumes"].as_array().unwrap().iter().find(|r| r["key"] == SWITCH).map(|r| r["value"].as_f64().unwrap())
            };
            let turn = |n: f64| save(&backups, &t, &options, &[(SWITCH.into(), n)], true);
            let read = || std::fs::read_to_string(&ini).unwrap();
            if v108 {
                pinmame::tests::has_run(rom);
                std::fs::write(&ini, PACK).unwrap();
                assert_eq!(shown(&options), None, "Visual PinMAME plays the ROM's own sound");
                pinmame::tests::use_pack(rom);
            }
            let _ = std::fs::remove_file(&ini);
            assert_eq!(shown(&options), None, "AltSound makes one that follows it");
            std::fs::write(&ini, PACK.replace("ctrl = 0", "ctrl = 1")).unwrap();
            assert_eq!(shown(&options), None, "it follows it already");
            assert!(turn(0.0).is_err());
            for missing in [PACK.replace("rom_volume_ctrl = 0\r\n", ""), PACK.into()] {
                std::fs::write(&ini, &missing).unwrap();
                assert_eq!(shown(&options), Some(0.0));
            }
            assert_eq!(shown(&Options { service: Some(Service::Whitestar), ..options.clone() }), Some(0.0));
            assert_eq!(shown(&Options { service: None, ..options.clone() }), None, "it does nothing for the others");

            // On: only that changes, and the table's own file isn't made.
            assert!(turn(1.0).unwrap().message.starts_with("Saved 1 setting."));
            assert_eq!(read(), PACK.replace("ctrl = 0", "ctrl = 1"));
            assert!(!root.join("T.ini").exists());
            settle(&backups);
            assert!(!root.join("T.ini").exists());
            assert_eq!(shown(&options), Some(1.0), "it stays, to turn it off again");
            turn(0.0).unwrap();
            assert_eq!(read(), PACK);
            undo(&backups, &t.table, false).unwrap();
            assert_eq!(shown(&options), Some(1.0));
            undo(&backups, &t.table, false).unwrap();
            assert_eq!((read().as_str(), shown(&options)), (PACK, Some(0.0)));

            // With a volume of the table's in one Save, and one Undo.
            save(&backups, &t, &options, &[(SWITCH.into(), 1.0), ("SoundVolume".into(), 50.0)], false).unwrap();
            assert!(read().contains("ctrl = 1") && std::fs::read_to_string(root.join("T.ini")).unwrap().contains("SoundVolume = 50"));
            undo(&backups, &t.table, false).unwrap();
            assert!(read() == PACK && !std::fs::read_to_string(root.join("T.ini")).unwrap().contains("SoundVolume"));
            // If the table's file can't be written, the pack's is as it was.
            std::fs::remove_file(root.join("T.ini")).unwrap();
            std::fs::create_dir(root.join("T.ini")).unwrap();
            assert!(save(&backups, &t, &options, &[(SWITCH.into(), 1.0), ("SoundVolume".into(), 50.0)], false).is_err());
            assert_eq!(read(), PACK);
            std::fs::remove_dir(root.join("T.ini")).unwrap();
            // The pack is gone: Undo still works.
            turn(1.0).unwrap();
            std::fs::remove_dir_all(&folder).unwrap();
            assert_eq!(shown(&options), None);
            undo(&backups, &t.table, false).unwrap();
            assert!(!folder.exists());
            pinmame::tests::never_run(rom);
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn finds_text_across_pieces() {
        /// Hands out a few bytes at a time.
        struct Bits<'a>(&'a [u8]);
        impl Read for Bits<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let n = 3.min(self.0.len()).min(buf.len());
                buf[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        assert!(contains(Bits(b"<a><Sounds><Sound Name=\"x\"/>"), b"<Sound ").unwrap());
        assert!(!contains(Bits(b"<a><Sounds></Sounds><Soun d>"), b"<Sound ").unwrap());
        assert!(!contains(Bits(b""), b"<Sound ").unwrap());
    }

    #[test]
    fn a_108_table_has_its_roms_volume() {
        let (t, root) = target("rom", Format::V10_8);
        let (backups, ini, rom) = (root.join("backups"), root.join("T.ini"), "rptest_rom");
        pinmame::tests::never_run(rom);
        let options = Options { rom: Some(rom.into()), music: true, ..Options::default() };
        let keys = |t: &Target| -> Vec<String> {
            let info = serde_json::to_value(info(&backups, t, &options).unwrap()).unwrap();
            info["volumes"].as_array().unwrap().iter().map(|r| format!("{}={}", r["key"].as_str().unwrap(), r["value"])).collect()
        };
        assert_eq!(keys(&t), ["MusicVolume=80.0", "SoundVolume=100.0"], "never run, so it has no settings");
        pinmame::tests::has_run(rom);
        assert_eq!(keys(&t), ["VPinMAME/rptest_rom=0.0", "MusicVolume=80.0", "SoundVolume=100.0"]);
        let new = Target { table: TableFile { format: Format::V10_9, ..t.table.clone() }, ..t.clone() };
        assert!(!keys(&new)[0].starts_with("VPinMAME"), "10.9 plays it itself");
        // By itself it leaves the table's file alone.
        save(&backups, &t, &options, &[("VPinMAME/rptest_rom".into(), -10.0)], true).unwrap();
        assert!(pinmame::volume(rom) == Some(-10) && !ini.exists());
        save(&backups, &t, &options, &[("VPinMAME/rptest_rom".into(), -32.0), ("SoundVolume".into(), 50.0)], true).unwrap();
        settle(&backups);
        assert_eq!(keys(&t), ["VPinMAME/rptest_rom=-32.0", "MusicVolume=80.0", "SoundVolume=50.0"]);
        assert!(save(&backups, &t, &options, &[("VPinMAME/rptest_rom".into(), 1.0)], false).is_err());
        undo(&backups, &t.table, false).unwrap();
        assert_eq!(keys(&t), ["VPinMAME/rptest_rom=-10.0", "MusicVolume=80.0", "SoundVolume=100.0"]);
        undo(&backups, &t.table, false).unwrap();
        assert_eq!(pinmame::volume(rom), None);
        pinmame::tests::never_run(rom);
        let _ = std::fs::remove_dir_all(root);
    }
}
