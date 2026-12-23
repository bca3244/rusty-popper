//! The phone remote's Table Buttons: pressing Start, Launch Ball, Coin or
//! Pause in the table that's running, as its keyboard keys, and holding its
//! flippers down while a finger is on the phone's button. Also Sound &
//! Volume's: VPX's volume keys, and the coin door's buttons for the ROM menu.

use rp_config::vpx;

/// A button the phone can press in the running table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableButton {
    Start,
    LaunchBall,
    Coin,
    Pause,
    LeftFlipper,
    RightFlipper,
    VolumeDown,
    VolumeUp,
    CoinDoor,
    ServiceBack,
    ServiceDown,
    ServiceUp,
    ServiceSelect,
}

impl TableButton {
    pub fn from_name(name: &str) -> Option<TableButton> {
        Some(match name {
            "start" => TableButton::Start,
            "launch" => TableButton::LaunchBall,
            "coin" => TableButton::Coin,
            "pause" => TableButton::Pause,
            "lflip" => TableButton::LeftFlipper,
            "rflip" => TableButton::RightFlipper,
            "voldown" => TableButton::VolumeDown,
            "volup" => TableButton::VolumeUp,
            "door" => TableButton::CoinDoor,
            "back" => TableButton::ServiceBack,
            "minus" => TableButton::ServiceDown,
            "plus" => TableButton::ServiceUp,
            "select" => TableButton::ServiceSelect,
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
            TableButton::LeftFlipper => "leftflipper",
            TableButton::RightFlipper => "rightflipper",
            TableButton::VolumeDown => "volumedown",
            TableButton::VolumeUp => "volumeup",
            TableButton::CoinDoor => "coindoor",
            TableButton::ServiceBack => "service1",
            TableButton::ServiceDown => "service2",
            TableButton::ServiceUp => "service3",
            TableButton::ServiceSelect => "service4",
        }
    }

    /// Visual Pinball's standard key (1, Enter, 5, P, left / right Shift), which Future Pinball
    /// and older VPX versions use too unless set up otherwise.
    fn default_vk(self) -> u16 {
        match self {
            TableButton::Start => 0x31,
            TableButton::LaunchBall => 0x0D,
            TableButton::Coin => 0x35,
            TableButton::Pause => 0x50,
            TableButton::LeftFlipper => 0xA0,
            TableButton::RightFlipper => 0xA1,
            // - and =, End, then 7 8 9 0.
            TableButton::VolumeDown => 0xBD,
            TableButton::VolumeUp => 0xBB,
            TableButton::CoinDoor => 0x23,
            TableButton::ServiceBack => 0x37,
            TableButton::ServiceDown => 0x38,
            TableButton::ServiceUp => 0x39,
            TableButton::ServiceSelect => 0x30,
        }
    }

    /// How long the key is held: the plunger is pulled back for a moment
    /// so that tables without an auto-plunger launch the ball firmly.
    pub fn hold_ms(self) -> u64 {
        match self {
            TableButton::LaunchBall => 1000,
            // VPX 10.9 moves its volume by 1 at once and again every 75 ms:
            // about 5 a tap.
            TableButton::VolumeDown | TableButton::VolumeUp => 335,
            _ => 150,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TableButton::Start => "Start",
            TableButton::LaunchBall => "Launch Ball",
            TableButton::Coin => "Coin",
            TableButton::Pause => "Pause",
            TableButton::LeftFlipper => "Left Flipper",
            TableButton::RightFlipper => "Right Flipper",
            TableButton::VolumeDown => "Volume Down",
            TableButton::VolumeUp => "Volume Up",
            TableButton::CoinDoor => "Coin Door",
            TableButton::ServiceBack => "Service Back",
            TableButton::ServiceDown => "Service Minus",
            TableButton::ServiceUp => "Service Plus",
            TableButton::ServiceSelect => "Service Select",
        }
    }

    /// The flippers are held down for as long as the phone's button is,
    /// rather than tapped.
    pub fn is_flipper(self) -> bool {
        matches!(self, TableButton::LeftFlipper | TableButton::RightFlipper)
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

/// Keys put down and not yet let up, so a crash can let them up.
static DOWN: std::sync::Mutex<Vec<Key>> = std::sync::Mutex::new(Vec::new());

/// Puts `key` down (or lets it up) in whichever window has the keyboard, by
/// scan code, which DirectInput and SDL (raw input) read. False if Windows
/// didn't take it.
pub fn send(key: Key, up: bool) -> bool {
    let sent = send_input(key, up);
    if sent {
        let mut down = DOWN.lock().unwrap_or_else(|e| e.into_inner());
        down.retain(|k| *k != key);
        if !up {
            down.push(key);
        }
    }
    sent
}

/// Lets up every key still down: as the menu closes or crashes.
pub fn release_all() {
    // Not a plain lock: this may run in a panic, on the thread that holds it.
    let mut tries = 0;
    let keys = loop {
        match DOWN.try_lock() {
            Ok(mut d) => break std::mem::take(&mut *d),
            Err(std::sync::TryLockError::Poisoned(p)) => break std::mem::take(&mut *p.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) if tries < 20 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(std::sync::TryLockError::WouldBlock) => return,
        }
    };
    for key in keys {
        log::info!("Phone remote: letting go of {key:?}");
        send_input(key, true);
    }
}

#[cfg(windows)]
fn send_input(key: Key, up: bool) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC_EX};
    let (vk, sc) = match key {
        Key::Scan(sc) => (0, sc),
        // SAFETY: a plain lookup.
        Key::Vk(vk) => (vk, unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) }),
    };
    let mut flags = if sc != 0 { KEYEVENTF_SCANCODE } else { 0 };
    if sc & 0xFF00 == 0xE000 {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: (sc & 0xFF) as u16, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    // SAFETY: one fully initialised INPUT, with its size.
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) != 0 }
}

#[cfg(not(windows))]
fn send_input(_key: Key, _up: bool) -> bool {
    true
}

/// Presses `key` for `hold_ms`, on a thread of its own.
#[cfg(windows)]
pub fn press(key: Key, hold_ms: u64) {
    let spawned = std::thread::Builder::new().name("table-key".into()).spawn(move || {
        if !send(key, false) {
            log::warn!("Phone remote: Windows didn't take the key press");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(hold_ms));
        send(key, true);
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
        // VPX 10.9's flipper keys (225 = left Shift), else left / right Shift.
        let ini = vpx::Ini::parse("[Input]\nMapping.LeftFlipper = Key;225 | SDLJoy_1;0\n");
        assert_eq!(TableButton::LeftFlipper.key(Some(&ini)), Ok(Key::Scan(0x2A)));
        assert_eq!(TableButton::RightFlipper.key(Some(&ini)), Ok(Key::Vk(0xA1)));
        assert_eq!(["lflip", "rflip"].map(TableButton::from_name), [Some(TableButton::LeftFlipper), Some(TableButton::RightFlipper)]);
        assert_eq!(["start", "launch", "coin", "pause", "exit"].map(TableButton::from_name), [Some(TableButton::Start), Some(TableButton::LaunchBall), Some(TableButton::Coin), Some(TableButton::Pause), None]);
        // The coin door's buttons, as mapped or VPX's standard keys (End, 7 8 9 0).
        let ini = vpx::Ini::parse("[Input]\nMapping.CoinDoor = Key;77 | SDLJoy_1;17\nMapping.Service3 = SDLJoy_1;20 | Key;38\nMapping.VolumeUp = Key;46\n");
        assert_eq!(["door", "plus", "volup"].map(|b| TableButton::from_name(b).unwrap().key(Some(&ini))), [Ok(Key::Scan(0xE04F)), Ok(Key::Scan(0x0A)), Ok(Key::Scan(0x0D))]);
        assert_eq!(["door", "back", "minus", "plus", "select", "voldown"].map(|b| TableButton::from_name(b).unwrap().key(None)), [0x23, 0x37, 0x38, 0x39, 0x30, 0xBD].map(|vk| Ok(Key::Vk(vk))));
    }
}
