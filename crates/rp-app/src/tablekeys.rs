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

    /// The virtual-key code to press: the first key VPX 10.9 maps to this
    /// action (`ini`, for its own tables), else the standard key.
    pub fn vk(self, ini: Option<&vpx::Ini>) -> u16 {
        ini.and_then(|ini| {
            let (_, binds) = vpx::input_mappings(ini).into_iter().find(|(a, _)| a == self.vpx_action())?;
            binds.iter().find_map(|b| match b {
                vpx::Bind::Key(sc) => crate::input::sdl_scancode_vk(*sc),
                vpx::Bind::Joy(_) => None,
            })
        })
        .and_then(|vk| u16::try_from(vk).ok())
        .filter(|&vk| vk != 0)
        .unwrap_or(self.default_vk())
    }
}

/// Presses `vk` for `hold_ms` in whichever window has the keyboard, on a
/// thread of its own. Sent as the key's scan code too, which DirectInput and
/// SDL (raw input) read.
#[cfg(windows)]
pub fn press(vk: u16, hold_ms: u64) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC_EX};
    let sc = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) };
    let extended = sc & 0xFF00 == 0xE000;
    let key = move |up: bool| {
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
        if key(false) == 0 {
            log::warn!("Phone remote: Windows didn't take the key press");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(hold_ms));
        key(true);
    });
    if let Err(e) = spawned {
        log::warn!("Phone remote: couldn't press the key: {e}");
    }
}

#[cfg(not(windows))]
pub fn press(_vk: u16, _hold_ms: u64) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_come_from_vpx_109_mappings_else_the_standard_ones() {
        let ini = vpx::Ini::parse("[Input]\nMapping.Start = Key;30 | SDLJoy_1;7\nMapping.Credit1 = SDLJoy_1;5\nMapping.LaunchBall = Key;40\nMapping.Pause = Key;19\n");
        assert_eq!(TableButton::Start.vk(Some(&ini)), 0x31); // SDL 30 = 1
        assert_eq!(TableButton::Pause.vk(Some(&ini)), 0x50); // SDL 19 = P
        assert_eq!(TableButton::LaunchBall.vk(Some(&ini)), 0x0D);
        // Only a joystick button: the standard key.
        assert_eq!(TableButton::Coin.vk(Some(&ini)), 0x35);
        assert_eq!(TableButton::Start.vk(None), 0x31);
        assert_eq!(["start", "launch", "coin", "pause", "exit"].map(TableButton::from_name), [Some(TableButton::Start), Some(TableButton::LaunchBall), Some(TableButton::Coin), Some(TableButton::Pause), None]);
    }
}
