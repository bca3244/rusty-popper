//! Table Sound & Volume, on the phone remote: how loud a VPX table is. These are
//! VPX's own volumes (`[Player]` of the table's `.ini`, over VPX's own):
//! `MusicVolume` is the backglass speakers' (music, callouts, the game's
//! program), `SoundVolume` the playfield's mechanical sounds, and in 10.9
//! `HapticVolume` a copy of those for a shaker's sound device. In 10.8
//! `MusicVolume` is only for music files the script plays: a ROM's sound comes
//! from Visual PinMAME, which has a volume of its own for it (see `pinmame`).
//!
//! VPX reads them as the table starts, so they're saved as Table Options'
//! are, with the same copies, Undo and `settle`.
//!
//! Below them are the options about sound in the table's script (see
//! `TableOption::is_sound`), which Table Options leaves out.

use crate::fit::Target;
use crate::pinmame;
use crate::tableopts::{has_undo, ini_at, number, save_page, sounds, undo_page, Change, Item, Row, TableFile, PLAYER_SECTION, ROM_SECTION, SOUND};
use rp_config::options::{Format, Options, TableOption};
use rp_config::vpx::Ini;
use serde::Serialize;
use std::path::Path;

/// What the page is told.
#[derive(Debug, Serialize)]
pub struct Info {
    /// Names the table in Save and Undo.
    pub table: String,
    pub volumes: Vec<Row>,
    /// The script's own.
    pub options: Vec<Row>,
    /// There is a Save to undo.
    pub undo: bool,
}

/// The volumes that count for the table, given its own settings, and the
/// section each is in.
fn volumes(target: &Target, options: &Options, own: &Ini) -> Result<Vec<(&'static str, TableOption)>, String> {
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
    let volume = |key: &str, label: &str| TableOption::volume(key, label, TableOption::volume(key, label, 100.0).value(main.get(PLAYER_SECTION, key)));
    let v109 = target.table.format == Format::V10_9;
    let mut list = Vec::new();
    if let Some(rom) = options.rom.as_deref().filter(|_| !v109).and_then(pinmame::rom) {
        let unset = pinmame::default_volume();
        let now = pinmame::volume(&rom).unwrap_or(unset);
        list.push((ROM_SECTION, TableOption::decibels(&rom, "Game (ROM Music, Speech)", unset.into(), now.into())));
    }
    if v109 {
        list.push((PLAYER_SECTION, volume("MusicVolume", "Backglass (Music, Callouts)")));
    } else if options.music {
        list.push((PLAYER_SECTION, volume("MusicVolume", "Music Files")));
    }
    list.push((PLAYER_SECTION, volume("SoundVolume", "Playfield (Mechanical Sounds)")));
    let haptic = own.get(PLAYER_SECTION, "SoundDeviceHaptic").or(main.get(PLAYER_SECTION, "SoundDeviceHaptic"));
    if v109 && haptic.is_some_and(|d| !d.trim().is_empty()) {
        list.push((PLAYER_SECTION, volume("HapticVolume", "Shaker / Exciters")));
    }
    Ok(list)
}

fn items<'a>(volumes: &'a [(&'static str, TableOption)], options: &'a Options) -> Vec<Item<'a>> {
    volumes.iter().map(|(section, option)| Item { section, option }).chain(sounds(options)).collect()
}

pub fn info(backups: &Path, target: &Target, options: &Options) -> Result<Info, String> {
    let own = ini_at(&target.table.ini())?;
    let volumes = volumes(target, options, &own)?;
    let mut rows: Vec<Row> = items(&volumes, options).iter().map(|i| i.row(&SOUND, &own)).collect();
    let options = rows.split_off(volumes.len());
    Ok(Info { table: number(&target.table.path), volumes: rows, options, undo: has_undo(backups, &SOUND, &target.table.path) })
}

/// Saves `wanted` (names and numbers) for the table. `running`: it's up,
/// or on its way.
pub fn save(backups: &Path, target: &Target, options: &Options, wanted: &[(String, f64)], running: bool) -> Result<Change, String> {
    let volumes = volumes(target, options, &ini_at(&target.table.ini())?)?;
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
    use std::path::PathBuf;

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
