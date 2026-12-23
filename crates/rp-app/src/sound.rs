//! Sound & Volume, on the phone remote: everything that sets how loud a VPX
//! table is, in one place, and only what does something for that table.
//!
//! - VPX's own volumes (`[Player]` of the table's `.ini`, over VPX's own):
//!   `MusicVolume` is the backglass speakers' (music, callouts, the game's
//!   program), `SoundVolume` the playfield's mechanical sounds, and
//!   `HapticVolume` a copy of those for a shaker's sound device.
//! - In VPX 10.9, a level for each source that plays on the backglass:
//!   `AudioSource.<plugin>.Gain`, 0 to 2, where 1 leaves it as it is.
//! - The sound options of the table's script (see `TableOption::is_sound`).
//! - For a sound pack (AltSound) told to ignore the game's own volume, a
//!   switch that ends that.
//!
//! VPX reads them as the table starts, so they're saved as Table Options'
//! are, with the same copies, Undo and `settle`.

use crate::fit::Target;
use crate::tableopts::{has_undo, ini_at, number, save_items, undo_page, Change, Item, Row, TableFile, PLAYER_SECTION, SOUND};
use rp_config::options::{Format, Game, Options, TableOption, OPTION_SECTION};
use rp_config::vpx::Ini;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The section of `altsound.ini` with the setting below.
const PACK_SECTION: &str = "system";
const PACK_VOLUME: &str = "rom_volume_ctrl";

/// Settings that belong together on the page.
#[derive(Debug, Serialize)]
pub struct Group {
    title: &'static str,
    note: &'static str,
    /// Names the group's settings in Save, with their keys.
    section: &'static str,
    rows: Vec<Row>,
}

/// What the page is told.
#[derive(Debug, Serialize)]
pub struct Info {
    pub title: String,
    /// Names the table in Save and Undo.
    pub table: String,
    pub groups: Vec<Group>,
    /// The table runs a game's own program, so it has a coin door and a menu.
    pub rom: bool,
    /// VPX 10.9 (whose volume keys count for this run only).
    pub v109: bool,
    /// There is a Save to undo.
    pub undo: bool,
}

/// One setting, in its group.
struct Setting {
    group: usize,
    file: Option<PathBuf>,
    option: TableOption,
}

/// (title, note, section)
const GROUPS: [(&str, &str, &str); 4] = [
    ("Volume", "", PLAYER_SECTION),
    ("Backglass Balance", "How loud each source is within the Backglass volume. 100% leaves it as it is.", PLAYER_SECTION),
    ("Table's Own Sounds", "From the table's F12 menu.", OPTION_SECTION),
    ("Sound Pack", "This table's sound pack ignores the volume set in the game's menu. Turn this on to make it follow.", PACK_SECTION),
];

/// The table's settings, and what's saved for each.
fn settings(target: &Target, options: &Options) -> Result<(Vec<Setting>, Ini), String> {
    let table = &target.table;
    let own = ini_at(&table.ini())?;
    let main = match &target.main_ini {
        Some(p) => ini_at(p)?,
        None => Ini::default(),
    };
    let mut out = Vec::new();
    let mut level = |group: usize, key: &str, label: &str, max: f64, step: f64, unset: f64| {
        // Without one of its own, the table has what VPX's settings say.
        let default = TableOption::level(key, label, max, step, unset).value(main.get(PLAYER_SECTION, key));
        out.push(Setting { group, file: None, option: TableOption::level(key, label, max, step, default) });
    };
    let v109 = table.format == Format::V10_9;
    level(0, "MusicVolume", if v109 { "Backglass (Music, Callouts)" } else { "Music" }, 100.0, 1.0, 100.0);
    level(0, "SoundVolume", "Playfield (Mechanical Sounds)", 100.0, 1.0, 100.0);
    let mut pack = None;
    if v109 {
        if own.get(PLAYER_SECTION, "SoundDeviceHaptic").or(main.get(PLAYER_SECTION, "SoundDeviceHaptic")).is_some() {
            level(0, "HapticVolume", "Shaker / Exciters", 100.0, 1.0, 100.0);
        }
        pack = pack_ini(table);
        // A sound pack plays in place of PinMAME.
        let sources = [
            ("VPMU", if options.game == (Game::Vpmu { spike2: true }) { "Spike 2 Game" } else { "Game (VPMU)" }, matches!(options.game, Game::Vpmu { .. })),
            ("PinMAME", "Game (ROM)", options.game == Game::PinMame && pack.is_none()),
            ("AltSound", "Sound Pack", options.game != Game::None && pack.is_some()),
            ("PUP", "PUP Pack", options.pup || beside(table, "pupvideos").is_dir()),
            ("B2S", "Backglass File's Sounds", has_backglass_sounds(table)),
        ];
        for (id, label, used) in sources {
            let key = format!("AudioSource.{id}.Gain");
            // One that was set for this table counts too.
            if used || own.get(PLAYER_SECTION, &key).is_some() {
                level(1, &key, label, 2.0, 0.01, 1.0);
            }
        }
    }
    out.extend(options.list.iter().filter(|o| o.is_sound()).map(|o| Setting { group: 2, file: None, option: o.clone() }));
    if let Some(p) = pack {
        // VPX's sound pack player follows the game unless it's told not to.
        if ini_at(&p).is_ok_and(|i| i.get(PACK_SECTION, PACK_VOLUME) == Some("0")) {
            out.push(Setting { group: 3, file: Some(p), option: TableOption::switch(PACK_VOLUME, "Follow the Game's Volume", true) });
        }
    }
    Ok((out, own))
}

pub fn info(backups: &Path, target: &Target, options: &Options) -> Result<Info, String> {
    let (settings, own) = settings(target, options)?;
    let mut groups: Vec<Group> = GROUPS.iter().map(|&(title, note, section)| Group { title, note, section, rows: Vec::new() }).collect();
    for s in &settings {
        let section = groups[s.group].section;
        let row = match &s.file {
            Some(f) => Row::new(&s.option, ini_at(f)?.get(section, &s.option.key)),
            None => Row::new(&s.option, own.get(section, &s.option.key)),
        };
        groups[s.group].rows.push(row);
    }
    groups.retain(|g| !g.rows.is_empty());
    Ok(Info {
        title: target.title.clone(),
        table: number(&target.table.path),
        groups,
        rom: options.game != Game::None,
        v109: target.table.format == Format::V10_9,
        undo: has_undo(backups, &SOUND, &target.table.path),
    })
}

/// Saves `wanted` ("section/key" and numbers) for the table. `running`: it's
/// up, or on its way.
pub fn save(backups: &Path, target: &Target, options: &Options, wanted: &[(String, f64)], running: bool) -> Result<Change, String> {
    let (settings, _) = settings(target, options)?;
    let items: Vec<Item> = settings.iter().map(|s| Item { section: GROUPS[s.group].2, file: s.file.clone(), option: &s.option }).collect();
    let wanted: Option<Vec<(&str, &str, f64)>> = wanted.iter().map(|(id, n)| id.split_once('/').map(|(section, key)| (section, key, *n))).collect();
    save_items(backups, &SOUND, &target.table, &items, &wanted.ok_or("Bad settings")?, running)
}

pub fn undo(backups: &Path, table: &TableFile, running: bool) -> Result<Change, String> {
    undo_page(backups, &SOUND, table, running)
}

/// The sound device VPX plays the backglass on, by its name.
pub fn device(target: &Target) -> Option<String> {
    let of = |p: &Path| ini_at(p).ok()?.get(PLAYER_SECTION, "SoundDeviceBG").map(str::to_string);
    of(&target.table.ini()).or_else(|| of(target.main_ini.as_ref()?))
}

fn beside(table: &TableFile, name: &str) -> PathBuf {
    table.path.with_file_name(name)
}

/// The settings of the sound pack beside a 10.9 table: `altsound\<rom>`, or
/// the same in its `pinmame` folder.
pub fn pack_ini(table: &TableFile) -> Option<PathBuf> {
    if table.format != Format::V10_9 {
        return None;
    }
    [beside(table, "altsound"), beside(table, "pinmame").join("altsound")]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|d| d.flatten().map(|e| e.path().join("altsound.ini")).collect::<Vec<_>>())
        .find(|p| p.is_file())
}

/// Whether the table's backglass file has sounds in it. It's XML, with the
/// pictures in it too, so it can be big: read in pieces.
fn has_backglass_sounds(table: &TableFile) -> bool {
    let Ok(file) = std::fs::File::open(table.path.with_extension("directb2s")) else { return false };
    contains(file, b"<Sound ").unwrap_or(false)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tableopts::settle;
    use rp_config::options::parse;

    const SPIKE2: &str = "Const Spike2UseVPMU = True\nSet Controller = CreateObject(\"VPMU.Controller\")\n";
    const MAME: &str = "LoadVPM \"\", \"WPC.VBS\", 3\nx = T.Option(\"Mech Volume\",0,1,0.01,0.8,1)\nx = T.Option(\"Side Blades\",0,1,1,1,0)";

    fn target(name: &str, format: Format) -> (Target, PathBuf) {
        let root = std::env::temp_dir().join(format!("rp-sound-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("main.ini"), "[Player]\nMusicVolume = 80\nAudioSource.PUP.Gain = 0.505523\nSoundDeviceBG = Speakers (USB )\nSoundDeviceHaptic =\n").unwrap();
        (Target { title: "T".into(), table: TableFile { path: root.join("T.vpx"), format, vpx: PathBuf::new() }, main_ini: Some(root.join("main.ini")) }, root)
    }

    /// "label=value" of every setting shown.
    fn shown(t: &Target, script: &str) -> Vec<String> {
        let info = serde_json::to_value(info(&t.table.path.with_file_name("backups"), t, &parse(script, t.table.format)).unwrap()).unwrap();
        let groups = info["groups"].as_array().unwrap();
        groups.iter().flat_map(|g| g["rows"].as_array().unwrap()).map(|r| format!("{}={}", r["key"].as_str().unwrap(), (r["value"].as_f64().unwrap() * 1e6).round() / 1e6)).collect()
    }

    #[test]
    fn shows_only_what_the_table_has() {
        let (t, root) = target("shows", Format::V10_9);
        assert_eq!(shown(&t, ""), ["MusicVolume=80", "SoundVolume=100"]);
        assert_eq!(shown(&t, SPIKE2), ["MusicVolume=80", "SoundVolume=100", "AudioSource.VPMU.Gain=1"]);
        assert_eq!(shown(&t, MAME), ["MusicVolume=80", "SoundVolume=100", "AudioSource.PinMAME.Gain=1", "Mech_Volume=0.8"]);
        // A PUP pack, a backglass with sounds, a haptic device, and a level set for this table.
        std::fs::write(root.join("T.directb2s"), "<B2S><Image Value=\"AAAA\"/><Sounds><Sound Name=\"a\"/></Sounds></B2S>").unwrap();
        std::fs::write(root.join("T.ini"), "[Player]\nSoundVolume = 45\nSoundDeviceHaptic = Shaker\nAudioSource.PinMAME.Gain = 0.7\n").unwrap();
        let pup = "Set P = CreateObject(\"PinUpPlayer.PinDisplay\")";
        let all = shown(&t, pup);
        assert_eq!(all[..3], ["MusicVolume=80", "SoundVolume=45", "HapticVolume=100"]);
        assert_eq!(all[3..], ["AudioSource.PinMAME.Gain=0.7", "AudioSource.PUP.Gain=0.51", "AudioSource.B2S.Gain=1"]);
        assert_eq!(device(&t).as_deref(), Some("Speakers (USB )"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_108_table_has_no_source_levels() {
        let (t, root) = target("v108", Format::V10_8);
        assert_eq!(shown(&t, MAME), ["MusicVolume=80", "SoundVolume=100", "Mech Volume=0.8"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_sound_pack_switch_is_there_while_it_is_needed() {
        let (t, root) = target("pack", Format::V10_9);
        let (options, backups) = (parse(MAME, Format::V10_9), root.join("backups"));
        let pack = root.join("altsound").join("cc_13");
        std::fs::create_dir_all(&pack).unwrap();
        let before = "; about it\n[system]\nrecord_sound_cmds = 0\nrom_volume_ctrl = 0\n[format]\nformat = altsound\n";
        std::fs::write(pack.join("altsound.ini"), before).unwrap();
        let has = |key: &str| shown(&t, MAME).iter().any(|s| s.starts_with(key));
        assert!(has("rom_volume_ctrl=0") && has("AudioSource.AltSound") && !has("AudioSource.PinMAME"));
        // Saved with a volume, and undone with it.
        let wanted = [("system/rom_volume_ctrl".to_string(), 1.0), ("Player/MusicVolume".to_string(), 45.0), ("TableOption/Mech_Volume".to_string(), 0.5)];
        assert!(save(&backups, &t, &options, &wanted, false).unwrap().message.contains("3 settings"));
        assert_eq!(std::fs::read_to_string(pack.join("altsound.ini")).unwrap(), before.replace("ctrl = 0", "ctrl = 1"));
        assert_eq!(std::fs::read_to_string(root.join("T.ini")).unwrap().replace('\r', ""), "[Player]\nMusicVolume = 45\n\n[TableOption]\nMech_Volume = 0.5\n");
        assert!(!has("rom_volume_ctrl"));
        undo(&backups, &t.table, false).unwrap();
        assert_eq!(std::fs::read_to_string(pack.join("altsound.ini")).unwrap(), before);
        assert!(has("MusicVolume=80") && undo(&backups, &t.table, false).is_err());
        assert!(save(&backups, &t, &options, &[("Player/Nope".into(), 1.0)], false).is_err());
        assert!(save(&backups, &t, &options, &[("Player/MusicVolume".into(), 101.0)], false).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn volumes_saved_during_a_game_outlive_it() {
        let (t, root) = target("settle", Format::V10_9);
        let (options, backups, ini) = (parse(MAME, Format::V10_9), root.join("backups"), root.join("T.ini"));
        let start = "[Player]\nMusicVolume = 60\n";
        std::fs::write(&ini, start).unwrap();
        save(&backups, &t, &options, &[("Player/MusicVolume".into(), 45.0), ("TableOption/Mech_Volume".into(), 0.5)], true).unwrap();
        let saved = std::fs::read_to_string(&ini).unwrap();
        // VPX writes what it started with as it closes.
        std::fs::write(&ini, start).unwrap();
        settle(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), saved);
        // Set in its F12 menu meanwhile: that stays.
        save(&backups, &t, &options, &[("Player/MusicVolume".into(), 30.0)], true).unwrap();
        std::fs::write(&ini, "[Player]\nMusicVolume = 72\n").unwrap();
        settle(&backups);
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), "[Player]\nMusicVolume = 72\n");
        let _ = std::fs::remove_dir_all(root);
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
}
