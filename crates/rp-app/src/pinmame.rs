//! Visual PinMAME, which plays the game's own sound (music, speech, effects)
//! on VPX 10.8's ROM tables: VPX's volumes don't reach it. It keeps a volume
//! for each ROM, in decibels, in the registry, and reads it as the game
//! starts. (VPX 10.9 plays the ROM itself, on its backglass volume.)

use std::path::PathBuf;
use windows_sys::Win32::System::Registry::{RegCloseKey, RegDeleteKeyValueW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, RRF_RT_REG_DWORD};

#[cfg(not(test))]
const BASE: &str = r"Software\Freeware\Visual PinMame";
#[cfg(test)]
const BASE: &str = r"Software\Rusty Popper Tests\Visual PinMame";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn key(rom: &str) -> Vec<u16> {
    wide(&format!(r"{BASE}\{rom}"))
}

/// The ROM's volume, if it has one of its own: 0 is as recorded, -32 no sound
/// at all, and above 0 it's amplified.
pub fn volume(rom: &str) -> Option<i32> {
    setting(rom, "volume")
}

fn setting(rom: &str, name: &str) -> Option<i32> {
    let (mut value, mut size) = (0u32, 4u32);
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, key(rom).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut value).cast(), &mut size) };
    (rc == 0).then_some(value as i32)
}

/// What a ROM without one gets.
pub fn default_volume() -> i32 {
    volume("default").unwrap_or(0)
}

/// Whether it plays a sound pack (AltSound) in place of the ROM's own sound.
pub fn plays_pack(rom: &str) -> bool {
    setting(rom, "sound_mode").or_else(|| setting("default", "sound_mode")) == Some(1)
}

/// The folder with the sound packs, in folders named after their ROMs.
#[cfg(not(test))]
pub fn packs() -> Option<PathBuf> {
    Some(folder()?.join("altsound"))
}
#[cfg(test)]
pub fn packs() -> Option<PathBuf> {
    Some(std::env::temp_dir().join(format!("rp-altsound-{}", std::process::id())))
}

fn folder() -> Option<PathBuf> {
    Some(crate::discover::registered_dll("VPinMAME.Controller")?.parent()?.to_path_buf())
}

/// Sets the ROM's volume; `None` takes it away.
pub fn set_volume(rom: &str, volume: Option<i32>) -> Result<(), String> {
    let (key, name) = (key(rom), wide("volume"));
    let rc = unsafe {
        match volume {
            Some(v) => RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_DWORD, (&raw const v).cast(), 4),
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()),
        }
    };
    // (2: there was none.)
    if rc == 0 || (volume.is_none() && rc == 2) { Ok(()) } else { Err(format!("Couldn't save the game's volume: {}", std::io::Error::from_raw_os_error(rc as i32))) }
}

/// The ROM that runs for a script's game name, if Visual PinMAME has run it
/// on this cabinet: before that it has no settings, and the first run asks
/// about them.
pub fn rom(game: &str) -> Option<String> {
    let aliases = folder().and_then(|d| std::fs::read(d.join("VPMAlias.txt")).ok());
    known(&real_name(game, &String::from_utf8_lossy(&aliases.unwrap_or_default())))
}

fn known(rom: &str) -> Option<String> {
    // It's part of a registry key's name.
    if rom.is_empty() || !rom.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let mut open = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, key(rom).as_ptr(), 0, KEY_QUERY_VALUE, &mut open) != 0 {
            return None;
        }
        RegCloseKey(open);
    }
    Some(rom.to_string())
}

/// `VPMAlias.txt`: a line `alias,rom` for each name that stands for another.
fn real_name(game: &str, aliases: &str) -> String {
    let real = aliases.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
        let mut words = l.split([',', ' ', '\r']).filter(|w| !w.is_empty());
        words.next().filter(|w| w.eq_ignore_ascii_case(game)).and(words.next())
    });
    real.unwrap_or(game).to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Makes `rom` one that has run, without a volume.
    pub(crate) fn has_run(rom: &str) {
        set_volume(rom, Some(0)).unwrap();
        set_volume(rom, None).unwrap();
    }

    /// Has a sound pack played for `rom`.
    pub(crate) fn use_pack(rom: &str) {
        let on = 1u32;
        assert_eq!(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key(rom).as_ptr(), wide("sound_mode").as_ptr(), REG_DWORD, (&raw const on).cast(), 4) }, 0);
    }

    /// Makes `rom` one that has never run (test keys outlive a test run).
    pub(crate) fn never_run(rom: &str) {
        unsafe { windows_sys::Win32::System::Registry::RegDeleteKeyW(HKEY_CURRENT_USER, key(rom).as_ptr()) };
        assert_eq!(known(rom), None);
    }

    #[test]
    fn keeps_a_volume_for_a_rom() {
        let rom = "rptest_keeps";
        assert_eq!(known("rptest_never"), None);
        assert_eq!(known(r"a\b"), None);
        has_run(rom);
        assert_eq!((known(rom).as_deref(), volume(rom)), (Some(rom), None));
        set_volume(rom, Some(-12)).unwrap();
        assert_eq!(volume(rom), Some(-12));
        set_volume(rom, None).unwrap();
        set_volume(rom, None).unwrap();
        assert_eq!(volume(rom), None);
        never_run(rom);
    }

    #[test]
    fn an_alias_stands_for_its_rom() {
        let aliases = "#afm_x,nope\r\nafm_113b_me,afm_113b\r\nFF, gw_l5\r\n\r\n";
        let real = |g: &str| real_name(g, aliases);
        assert_eq!((real("AFM_113b_me").as_str(), real("ff").as_str(), real("bbb109").as_str(), real("afm_x").as_str()), ("afm_113b", "gw_l5", "bbb109", "afm_x"));
    }
}
