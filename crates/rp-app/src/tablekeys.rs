//! The phone remote's Table Buttons: pressing Start, Launch Ball, Coin or
//! Pause in the table that's running, as its keyboard keys.

use rp_config::vpx;

/// A button the phone can press in the running table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableButton {
    Start,
    LaunchBall,
    Coin,
    Pause,
}

impl TableButton {
    pub fn from_name(name: &str) -> Option<TableButton> {
        Some(match name {
            "start" => TableButton::Start,
            "launch" => TableButton::LaunchBall,
            "coin" => TableButton::Coin,
            "pause" => TableButton::Pause,
            _ => return None,
        })
    }

    /// The action's name in VPX 10.9's `[Input] Mapping.<Action>`, lower case.
    fn vpx_action(self) -> &'static str {
        match self {
            TableButton::Start => "start",
            TableButton::LaunchBall => "launchball",
            TableButton::Coin => "credit1",
            TableButton::Pause => "pause",
        }
    }

    /// Visual Pinball's standard key (1, Enter, 5, P), which Future Pinball
    /// and older VPX versions use too unless set up otherwise.
    fn default_vk(self) -> u16 {
        match self {
            TableButton::Start => 0x31,
            TableButton::LaunchBall => 0x0D,
            TableButton::Coin => 0x35,
            TableButton::Pause => 0x50,
        }
    }

    /// How long the key is held: the plunger is pulled back for a moment
    /// so that tables without an auto-plunger launch the ball firmly.
    pub fn hold_ms(self) -> u64 {
        match self {
            TableButton::LaunchBall => 1000,
            _ => 150,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TableButton::Start => "Start",
            TableButton::LaunchBall => "Launch Ball",
            TableButton::Coin => "Coin",
            TableButton::Pause => "Pause",
        }
    }

    /// The key to press: the first key VPX 10.9 maps to this action (`ini`,
    /// for its own tables), by its scan code so it is that very key; else
    /// the standard key. An error when VPX maps the action to joystick
    /// buttons only, which a key press wouldn't reach.
    pub fn key(self, ini: Option<&vpx::Ini>) -> Result<Key, String> {
        let Some(ini) = ini else { return Ok(Key::Vk(self.default_vk())) };
        let Some((_, binds)) = vpx::input_mappings(ini).into_iter().find(|(a, _)| a == self.vpx_action()) else { return Ok(Key::Vk(self.default_vk())) };
        binds
            .iter()
            .find_map(|b| match b {
                vpx::Bind::Key(sc) => crate::input::sdl_scancode_windows(*sc),
                vpx::Bind::Joy(_) => None,
            })
            .map(Key::Scan)
            .ok_or_else(|| format!("{} has no keyboard key in VPX's input setup", self.label()))
    }
}

/// A key to press: a Windows scan code (0xE0xx for an extended key) or a
/// virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Scan(u32),
    Vk(u16),
}

/// Presses `key` for `hold_ms` in whichever window has the keyboard, on a
/// thread of its own, by scan code, which DirectInput and SDL (raw input)
/// read.
#[cfg(windows)]
pub fn press(key: Key, hold_ms: u64) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC_EX};
    let (vk, sc) = match key {
        Key::Scan(sc) => (0, sc),
        Key::Vk(vk) => (vk, unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) }),
    };
    let extended = sc & 0xFF00 == 0xE000;
    let send = move |up: bool| {
        let mut flags = if sc != 0 { KEYEVENTF_SCANCODE } else { 0 };
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: (sc & 0xFF) as u16, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
        // SAFETY: one fully initialised INPUT, with its size.
        unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) }
    };
    let spawned = std::thread::Builder::new().name("table-key".into()).spawn(move || {
        if send(false) == 0 {
            log::warn!("Phone remote: Windows didn't take the key press");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(hold_ms));
        send(true);
    });
    if let Err(e) = spawned {
        log::warn!("Phone remote: couldn't press the key: {e}");
    }
}

#[cfg(not(windows))]
pub fn press(_key: Key, _hold_ms: u64) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_come_from_vpx_109_mappings_else_the_standard_ones() {
        let ini = vpx::Ini::parse("[Input]\nMapping.Start = Key;30 | SDLJoy_1;7\nMapping.Credit1 = SDLJoy_1;5\nMapping.LaunchBall = Key;88\nMapping.Pause = Key;19\n");
        assert_eq!(TableButton::Start.key(Some(&ini)), Ok(Key::Scan(0x02))); // the 1 key
        assert_eq!(TableButton::Pause.key(Some(&ini)), Ok(Key::Scan(0x19))); // P
        assert_eq!(TableButton::LaunchBall.key(Some(&ini)), Ok(Key::Scan(0xE01C))); // numpad Enter
        // Only a joystick button: a key wouldn't reach it.
        assert!(TableButton::Coin.key(Some(&ini)).is_err());
        // Not in VPX's setup at all, or not a VPX 10.9 table: the standard key.
        assert_eq!(TableButton::Coin.key(Some(&vpx::Ini::parse(""))), Ok(Key::Vk(0x35)));
        assert_eq!(TableButton::Start.key(None), Ok(Key::Vk(0x31)));
        assert_eq!(["start", "launch", "coin", "pause", "exit"].map(TableButton::from_name), [Some(TableButton::Start), Some(TableButton::LaunchBall), Some(TableButton::Coin), Some(TableButton::Pause), None]);
    }
}
