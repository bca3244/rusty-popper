//! User settings from `rusty-popper.toml` next to the exe (all optional).
//!
//! ```toml
//! [wheel]
//! style = "wheel" # "wheel" (flat logos) or "flow" (cover flow)
//! # Options → Layout; each defaults to the style's value.
//! # size = 80          # main wheel size, percent (60-150)
//! # position = "bottom" # or "left", "right"
//! # side_wheels = 2    # wheels shown each side of the main one (0-5)
//! # spacing = 100      # gap between the wheels, percent (50-200)
//! # arc = true         # curve the row of wheels
//!
//! [playfield]
//! ui_rotation = 270   # default: Popper's ThumbRotate
//!
//! [input]
//! # Optional: buttons are normally taken from Popper's controller setup.
//! menu_joy_buttons = []
//! letter_prev_joy_buttons = []
//! letter_next_joy_buttons = []
//! playlist_joy_buttons = []
//!
//! # Ignore cabinet buttons while another program has the focus.
//! joystick_needs_focus = true
//! # Q quits at once (handy with a keyboard; turn off if a button sends Q).
//! keyboard_quit = true
//!
//! [launch]
//! # Extra helper programs in an emulator folder that aren't the game.
//! ignore_processes = []
//!
//! [paths]
//! # Tables from PinUP Popper, Visual Pinball X 10.9 on its own, or both:
//! # "auto" (whichever are found), "popper", "vpx" or "both".
//! # source = "auto"
//! # popper_dir = 'C:\vPinball\PinUPSystem'
//! # vpx_dir = 'C:\VPinballX_BGFX-10.9.0'          # found by itself
//! # vpx_tables = 'C:\VPinballX_BGFX-10.9.0\tables' # ; between folders; default: VPX's own setting
//! # mpv_dll = 'C:\somewhere\libmpv-2.dll'
//!
//! [attract]
//! enabled = true
//! idle_secs = 180
//! interval_secs = 12
//! # playlist = 'Gold Standard'   # games to show (Options); unset = the current playlist
//!
//! [sound]
//! enabled = true    # menu sound effects (Popper's PinUpMenu sounds)
//! volume = 30
//! # dir = 'C:\vPinball\PinUPSystem\PUPVideos\PinUpMenu\PuPSounds'
//!
//! [remote]
//! enabled = false   # phone remote web page (also in Options)
//! port = 8642
//! # pin = '1234'
//! # address = '192.168.1.20'
//! ```

use serde::Deserialize;
use std::path::Path;

/// The wheel style (Options → Layout → Style): flat logos or turned covers.
/// Everything else about the layout is set row by row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WheelStyle {
    #[default]
    Wheel,
    Flow,
}

impl WheelStyle {
    /// The other style (Options cycle, W key).
    pub fn toggled(self) -> Self {
        match self {
            WheelStyle::Wheel => WheelStyle::Flow,
            WheelStyle::Flow => WheelStyle::Wheel,
        }
    }

    /// The name in rusty-popper.toml.
    pub fn key(self) -> &'static str {
        match self {
            WheelStyle::Wheel => "wheel",
            WheelStyle::Flow => "flow",
        }
    }

    /// The name in Options.
    pub fn label(self) -> &'static str {
        match self {
            WheelStyle::Wheel => "Wheel",
            WheelStyle::Flow => "Cover Flow",
        }
    }

    /// A style name, including the ones older versions saved: "arc" is the
    /// Wheel, and the old Minimal and Vertical templates were Wheel layouts.
    pub fn parse(s: &str) -> Option<Self> {
        Legacy::parse(s).map(Legacy::style)
    }
}

/// A `style` value as saved by any version, for reading older files: before
/// 0.3.1 there were four templates, each with its own layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Legacy {
    Wheel,
    Flow,
    Minimal,
    Vertical,
}

impl Legacy {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "wheel" | "arc" => Some(Legacy::Wheel),
            "flow" | "cover flow" | "coverflow" => Some(Legacy::Flow),
            "minimal" => Some(Legacy::Minimal),
            "vertical" => Some(Legacy::Vertical),
            _ => None,
        }
    }
    fn style(self) -> WheelStyle {
        match self {
            Legacy::Flow => WheelStyle::Flow,
            _ => WheelStyle::Wheel,
        }
    }
    /// The layout keys the file leaves out default to: the style's defaults,
    /// or the old template's layout, so an older cabinet looks the same.
    fn base(self) -> Layout {
        match self {
            Legacy::Wheel => WheelStyle::Wheel.defaults(),
            Legacy::Flow => WheelStyle::Flow.defaults(),
            Legacy::Minimal => Layout { size: 120, position: WheelPosition::Bottom, side_wheels: 1, spacing: 100, arc: false },
            Legacy::Vertical => Layout { size: 100, position: WheelPosition::Right, side_wheels: 3, spacing: 100, arc: false },
        }
    }
}

/// Where the row of wheels runs: along the bottom, or down one side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WheelPosition {
    Bottom,
    Left,
    Right,
}

impl WheelPosition {
    pub fn toggled(self) -> Self {
        match self {
            WheelPosition::Bottom => WheelPosition::Left,
            WheelPosition::Left => WheelPosition::Right,
            WheelPosition::Right => WheelPosition::Bottom,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            WheelPosition::Bottom => "bottom",
            WheelPosition::Left => "left",
            WheelPosition::Right => "right",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            WheelPosition::Bottom => "Bottom",
            WheelPosition::Left => "Left",
            WheelPosition::Right => "Right",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "bottom" => Some(WheelPosition::Bottom),
            "left" => Some(WheelPosition::Left),
            "right" => Some(WheelPosition::Right),
            _ => None,
        }
    }
}

/// Main wheel sizes (percent) that Options → Layout cycles through.
pub const SIZE_CHOICES: &[u32] = &[60, 70, 80, 90, 100, 110, 120, 130, 140, 150];
/// The most wheels shown on each side of the main one.
pub const MAX_SIDE_WHEELS: u32 = 5;
/// Wheel spacings (percent of the style's) that Options → Layout cycles through.
pub const SPACING_CHOICES: &[u32] = &[50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 175, 200];

/// How the wheel is laid out (Options → Layout). Picking a style sets all
/// of these to its defaults; each can then be changed on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Main wheel size, percent (one of SIZE_CHOICES).
    pub size: u32,
    pub position: WheelPosition,
    /// Wheels shown on each side of the main one (0..=MAX_SIDE_WHEELS).
    pub side_wheels: u32,
    /// How far apart the wheels are, percent (one of SPACING_CHOICES).
    pub spacing: u32,
    /// Whether the row of wheels curves (round a big wheel off the screen edge).
    pub arc: bool,
}

impl WheelStyle {
    /// The layout this style starts from (and Reset to Defaults goes back to).
    pub fn defaults(self) -> Layout {
        let (size, arc) = match self {
            WheelStyle::Wheel => (90, true),
            WheelStyle::Flow => (130, false),
        };
        Layout { size, position: WheelPosition::Bottom, side_wheels: 2, spacing: 100, arc }
    }
}

impl Layout {
    /// A size from the file, snapped to the nearest choice.
    fn snap_size(v: u32) -> u32 {
        *SIZE_CHOICES.iter().min_by_key(|c| c.abs_diff(v)).unwrap()
    }
    fn snap_spacing(v: u32) -> u32 {
        *SPACING_CHOICES.iter().min_by_key(|c| c.abs_diff(v)).unwrap()
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct WheelSettings {
    /// The style as saved (see `style()`); an unknown one is the Wheel.
    #[serde(default, deserialize_with = "lenient_style")]
    style: Option<Legacy>,
    // A value that can't be read (a typo, a wrong type) falls back to the
    // style's default instead of throwing away the whole settings file.
    #[serde(default, deserialize_with = "lenient_u32")]
    pub size: Option<u32>,
    #[serde(default, deserialize_with = "lenient_position")]
    pub position: Option<WheelPosition>,
    #[serde(default, deserialize_with = "lenient_u32")]
    pub side_wheels: Option<u32>,
    #[serde(default, deserialize_with = "lenient_u32")]
    pub spacing: Option<u32>,
    #[serde(default, deserialize_with = "lenient_bool")]
    pub arc: Option<bool>,
}

fn lenient_u32<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_integer().and_then(|n| u32::try_from(n).ok()))
}

fn lenient_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_bool())
}

fn lenient_style<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Legacy>, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_str().and_then(Legacy::parse))
}

fn lenient_position<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<WheelPosition>, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_str().and_then(WheelPosition::parse))
}

impl WheelSettings {
    /// The wheel style.
    pub fn style(&self) -> WheelStyle {
        self.style.map_or(WheelStyle::default(), Legacy::style)
    }

    /// The style's defaults with any values the file sets.
    pub fn layout(&self) -> Layout {
        let t = self.style.unwrap_or(Legacy::Wheel).base();
        Layout {
            size: self.size.map_or(t.size, Layout::snap_size),
            position: self.position.unwrap_or(t.position),
            side_wheels: self.side_wheels.map_or(t.side_wheels, |n| n.min(MAX_SIDE_WHEELS)),
            spacing: self.spacing.map_or(t.spacing, Layout::snap_spacing),
            arc: self.arc.unwrap_or(t.arc),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct PlayfieldSettings {
    /// Degrees clockwise to turn the menu so it faces the player.
    /// Defaults to Popper's own setting (GlobalSettings.ThumbRotate).
    pub ui_rotation: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct InputSettings {
    /// Optional extra joystick buttons (Popper numbering, 0-based) that open the exit menu, on top of
    /// Popper's System Menu / Exit bindings.
    #[serde(default)]
    pub menu_joy_buttons: Vec<u32>,
    /// Buttons that jump to the previous / next starting letter.
    #[serde(default)]
    pub letter_prev_joy_buttons: Vec<u32>,
    #[serde(default)]
    pub letter_next_joy_buttons: Vec<u32>,
    /// Buttons that open the playlist picker.
    #[serde(default)]
    pub playlist_joy_buttons: Vec<u32>,
    /// Ignore joystick buttons while another program's window has the focus
    /// (a table started from VPin Studio, a setup tool).
    #[serde(default = "yes")]
    pub joystick_needs_focus: bool,
    /// Whether Q quits at once, without the exit menu.
    #[serde(default = "yes")]
    pub keyboard_quit: bool,
}

impl Default for InputSettings {
    fn default() -> Self {
        InputSettings {
            menu_joy_buttons: Vec::new(),
            letter_prev_joy_buttons: Vec::new(),
            letter_next_joy_buttons: Vec::new(),
            playlist_joy_buttons: Vec::new(),
            joystick_needs_focus: true,
            keyboard_quit: true,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct LaunchSettings {
    /// Process names (like `helper.exe`) in an emulator folder that don't
    /// mean a game is running, on top of the built-in list.
    #[serde(default)]
    pub ignore_processes: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PathSettings {
    /// Popper's folder (holding PUPDatabase.db). Default: C:\vPinball\PinUPSystem.
    pub popper_dir: Option<std::path::PathBuf>,
    /// Where the tables come from: "auto", "popper", "vpx" or "both".
    pub source: Option<String>,
    /// Visual Pinball X 10.9's folder, for its standalone mode.
    pub vpx_dir: Option<std::path::PathBuf>,
    /// Folders (`;` between them) holding VPX 10.9 tables.
    pub vpx_tables: Option<String>,
    /// libmpv-2.dll, when it isn't next to the exe.
    pub mpv_dll: Option<std::path::PathBuf>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSettings {
    /// Look for a newer release on GitHub at startup.
    #[serde(default = "yes")]
    pub check: bool,
    /// GitHub repository the releases come from.
    #[serde(default = "default_repo")]
    pub repo: String,
    /// Show the copper update icon at the top of the playfield when a new
    /// release is out (Options → Update Icon).
    #[serde(default = "yes")]
    pub icon: bool,
}

fn default_repo() -> String {
    "bca3244/rusty-popper".into()
}

impl Default for UpdateSettings {
    fn default() -> Self {
        UpdateSettings { check: true, repo: default_repo(), icon: true }
    }
}

#[derive(Debug, Deserialize)]
pub struct SoundSettings {
    #[serde(default = "yes")]
    pub enabled: bool,
    /// 0-100.
    #[serde(default = "default_sound_volume")]
    pub volume: i32,
    /// Folder with fx_*.wav. Default: Popper's PUPVideos\PinUpMenu\PuPSounds.
    pub dir: Option<std::path::PathBuf>,
    /// Play the selected game's Audio media (POPMedia\<emulator>\Audio) on the wheel.
    #[serde(default = "yes")]
    pub game_audio: bool,
    /// 0-100.
    #[serde(default = "default_game_audio_volume")]
    pub game_audio_volume: i32,
}

fn default_game_audio_volume() -> i32 {
    50
}

fn default_sound_volume() -> i32 {
    30
}

impl Default for SoundSettings {
    fn default() -> Self {
        SoundSettings { enabled: true, volume: default_sound_volume(), dir: None, game_audio: true, game_audio_volume: default_game_audio_volume() }
    }
}

#[derive(Debug, Deserialize)]
pub struct AttractSettings {
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Seconds without input before attract mode starts.
    #[serde(default = "default_idle")]
    pub idle_secs: u64,
    /// Seconds between games while in attract mode.
    #[serde(default = "default_interval")]
    pub interval_secs: u64,
    /// The Popper playlist (by name) whose games attract mode shows; none
    /// (or one that's gone) = the playlist the wheel is in.
    #[serde(default)]
    pub playlist: Option<String>,
}

fn yes() -> bool {
    true
}
fn default_idle() -> u64 {
    180
}
fn default_interval() -> u64 {
    12
}

impl Default for AttractSettings {
    fn default() -> Self {
        AttractSettings { enabled: true, idle_secs: default_idle(), interval_secs: default_interval(), playlist: None }
    }
}

/// `[dof]`: light the cabinet's toys from the menu with DOF, using the DOF
/// Config Tool's "PinUP Menu" table (ROM pinupmenu), as Popper's menu does.
#[derive(Debug, Deserialize)]
pub struct DofSettings {
    /// Off unless turned on (Options or here).
    #[serde(default)]
    pub enabled: bool,
    /// Rate Cap: the fewest ms between two wheel/page pulses (0 = off, up to 500).
    #[serde(default = "default_rate_cap")]
    pub rate_cap_ms: u64,
}

fn default_rate_cap() -> u64 {
    crate::dof::DEFAULT_RATE_CAP_MS
}

impl Default for DofSettings {
    fn default() -> Self {
        DofSettings { enabled: false, rate_cap_ms: default_rate_cap() }
    }
}

/// `[remote]`: the phone remote, a small web page on the home network.
#[derive(Debug, Deserialize)]
pub struct RemoteSettings {
    /// Off unless turned on (Options or here).
    #[serde(default)]
    pub enabled: bool,
    /// Fixed, so the link and QR code never change.
    #[serde(default = "default_remote_port")]
    pub port: u16,
    /// Optional: when set, the page only answers with `?pin=` matching (the
    /// QR code includes it). Letters and digits; `pin = 1234` works too.
    #[serde(default, deserialize_with = "string_or_number")]
    pub pin: Option<String>,
    /// Optional: the host the QR code links to (default: this machine's
    /// address on the home network).
    pub address: Option<String>,
    /// Show the QR code in the corner of the wheel (Options → Phone Remote
    /// → Show Web QR Code). Off keeps the remote running without it.
    #[serde(default = "yes")]
    pub show_qr: bool,
    /// Part of `[remote]` couldn't be read (a PIN among it, maybe), so the
    /// remote stays off rather than start without it.
    #[serde(skip)]
    pub unreadable: bool,
}

/// A PIN written as text or as a bare number.
fn string_or_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Pin {
        Text(String),
        Number(u64),
    }
    Ok(Option::<Pin>::deserialize(d)?.map(|p| match p {
        Pin::Text(t) => t,
        Pin::Number(n) => n.to_string(),
    }))
}

fn default_remote_port() -> u16 {
    crate::remote::DEFAULT_PORT
}

impl Default for RemoteSettings {
    fn default() -> Self {
        RemoteSettings { enabled: false, port: default_remote_port(), pin: None, address: None, show_qr: true, unreadable: false }
    }
}

#[derive(Debug, Default)]
pub struct Settings {
    pub wheel: WheelSettings,
    pub playfield: PlayfieldSettings,
    pub input: InputSettings,
    pub attract: AttractSettings,
    pub audio: AudioSettings,
    pub launch: LaunchSettings,
    pub paths: PathSettings,
    pub sound: SoundSettings,
    pub update: UpdateSettings,
    pub dof: DofSettings,
    pub remote: RemoteSettings,
    /// What in the file couldn't be read and was left at its default
    /// ("line 12", "[sound] volume"), for a notice on screen.
    pub problems: Vec<String>,
}

/// The most broken lines skipped before the whole file is given up on.
const MAX_BAD_LINES: usize = 20;

/// The file as a table, leaving out what isn't valid TOML: each error
/// blanks the section it's in (from its `[header]` to the next one), so one
/// typo only costs that section. Also returns what was left out, and the
/// names of the sections that lost something.
fn lenient_table(text: &str) -> (toml::Table, Vec<String>, Vec<String>) {
    let mut lines: Vec<&str> = text.lines().collect();
    let (mut problems, mut bad) = (Vec::new(), Vec::new());
    for _ in 0..MAX_BAD_LINES {
        let joined = lines.join("\n");
        let e = match toml::from_str::<toml::Table>(&joined) {
            Ok(t) => return (t, problems, bad),
            Err(e) => e,
        };
        let Some(at) = e.span().map(|s| joined[..s.start.min(joined.len())].matches('\n').count()) else { break };
        let at = at.min(lines.len().saturating_sub(1));
        let is_header = |l: &str| l.trim_start().starts_with('[');
        let from = (0..=at).rev().find(|&i| lines.get(i).is_some_and(|l| is_header(l))).unwrap_or(0);
        let to = (at + 1..lines.len()).find(|&i| is_header(lines[i])).unwrap_or(lines.len());
        let name = lines.get(from).filter(|l| is_header(l)).map(|l| l.trim().trim_start_matches('[').split(']').next().unwrap_or("").trim().to_string());
        log::warn!("rusty-popper.toml line {}: {}", at + 1, e.message());
        match &name {
            Some(n) => {
                problems.push(format!("[{n}] (line {})", at + 1));
                bad.push(n.clone());
            }
            None => {
                problems.push(format!("line {}", at + 1));
                // A top-level `remote = { .. }` or `remote.pin = ..` is [remote].
                bad.extend(lines[from..to].iter().filter_map(|l| l.trim().split(['=', '.', ' ']).next()).map(str::to_string));
            }
        }
        if from >= to {
            break;
        }
        for l in &mut lines[from..to] {
            *l = "";
        }
    }
    log::warn!("rusty-popper.toml couldn't be read; using defaults");
    (toml::Table::new(), vec!["the whole file".into()], vec!["remote".into()])
}

/// One `[name]` section of the file. A key that can't be read (a wrong
/// type, out of range) is left at its default, keeping the rest.
fn section<T: serde::de::DeserializeOwned + Default>(table: &toml::Table, name: &str, problems: &mut Vec<String>, bad: &mut Vec<String>) -> T {
    let Some(v) = table.get(name) else { return T::default() };
    let mut fail = |what: String| {
        log::warn!("rusty-popper.toml: ignoring {what} (using the default)");
        problems.push(what);
        bad.push(name.to_string());
    };
    let Some(keys) = v.as_table() else {
        fail(format!("[{name}]"));
        return T::default();
    };
    if let Ok(t) = v.clone().try_into::<T>() {
        return t;
    }
    let mut good = toml::Table::new();
    for (k, val) in keys {
        let mut trial = good.clone();
        trial.insert(k.clone(), val.clone());
        if trial.clone().try_into::<T>().is_ok() {
            good = trial;
        } else {
            fail(format!("[{name}] {k}"));
        }
    }
    good.try_into().unwrap_or_default()
}

impl Settings {
    /// Reads the settings from the file's text, as much as can be read:
    /// broken lines and bad values fall back to defaults (see `problems`),
    /// so a typo never throws away the rest of the file.
    fn parse(text: &str) -> Self {
        let (table, mut problems, mut bad) = lenient_table(text);
        let (p, b) = (&mut problems, &mut bad);
        let mut s = Settings {
            wheel: section(&table, "wheel", p, b),
            playfield: section(&table, "playfield", p, b),
            input: section(&table, "input", p, b),
            attract: section(&table, "attract", p, b),
            audio: section(&table, "audio", p, b),
            launch: section(&table, "launch", p, b),
            paths: section(&table, "paths", p, b),
            sound: section(&table, "sound", p, b),
            update: section(&table, "update", p, b),
            dof: section(&table, "dof", p, b),
            remote: section(&table, "remote", p, b),
            problems: Vec::new(),
        };
        s.remote.unreadable = bad.iter().any(|n| n == "remote");
        s.problems = problems;
        s
    }

    /// Reads the settings file. A missing file means defaults, and so does
    /// one that can't be read (with a warning), so that a typo or a
    /// half-written file never stops the cabinet from starting.
    pub fn load(path: &Path) -> Self {
        if !path.is_file() {
            return Settings::default();
        }
        match read_text(path) {
            Ok(t) => Self::parse(&t),
            Err(e) => {
                log::warn!("Ignoring {} (using defaults): {e}", path.display());
                Settings { problems: vec!["the whole file".into()], ..Settings::default() }
            }
        }
    }

    /// A short notice for the wheel when part of the file was ignored.
    pub fn problem_notice(&self) -> Option<String> {
        match &self.problems[..] {
            [] => None,
            [one] => Some(format!("rusty-popper.toml: {one} ignored")),
            [first, rest @ ..] => Some(format!("rusty-popper.toml: {first} and {} more ignored (see the log)", rest.len())),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AudioSettings {
    /// The playfield video's sound. Off keeps `volume` for when it's back on.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Playfield video volume, 0-100. Default: PinUpPlayer.ini's playfield volume.
    pub volume: Option<i32>,
}

impl Default for AudioSettings {
    fn default() -> Self {
        AudioSettings { enabled: true, volume: None }
    }
}

/// Values the in-menu Options screen can change.
#[derive(Clone)]
pub struct Editable {
    pub style: WheelStyle,
    pub layout: Layout,
    pub attract_enabled: bool,
    pub attract_idle_secs: u64,
    pub attract_interval_secs: u64,
    pub attract_playlist: Option<String>,
    pub video_sound: bool,
    pub volume: i32,
    pub sound_enabled: bool,
    pub sound_volume: i32,
    pub game_audio: bool,
    pub game_audio_volume: i32,
    pub dof: bool,
    pub dof_rate_cap_ms: u64,
    pub remote: bool,
    pub update_icon: bool,
    pub show_qr: bool,
}

/// `text` (the current file contents) with the editable values set, keeping
/// everything else (comments, other keys) as it was.
fn updated(text: &str, v: &Editable) -> anyhow::Result<String> {
    use toml_edit::{value, DocumentMut, Item, Table};
    let mut doc: DocumentMut = text.parse()?;
    let mut set = |table: &str, key: &str, val: toml_edit::Value| {
        // A table may also be written inline (`remote = { pin = "1234" }`):
        // keep it, only add one if there's none.
        if !doc.get(table).is_some_and(|t| t.is_table_like()) {
            doc.insert(table, Item::Table(Table::new()));
        }
        doc[table][key] = value(val);
    };
    set("wheel", "style", v.style.key().into());
    set("attract", "enabled", v.attract_enabled.into());
    set("attract", "idle_secs", (v.attract_idle_secs as i64).into());
    set("attract", "interval_secs", (v.attract_interval_secs as i64).into());
    set("audio", "enabled", v.video_sound.into());
    set("audio", "volume", (v.volume as i64).into());
    set("sound", "enabled", v.sound_enabled.into());
    set("sound", "volume", (v.sound_volume as i64).into());
    set("sound", "game_audio", v.game_audio.into());
    set("sound", "game_audio_volume", (v.game_audio_volume as i64).into());
    set("dof", "enabled", v.dof.into());
    set("dof", "rate_cap_ms", (v.dof_rate_cap_ms as i64).into());
    set("remote", "enabled", v.remote.into());
    set("update", "icon", v.update_icon.into());
    set("remote", "show_qr", v.show_qr.into());
    match &v.attract_playlist {
        Some(name) => doc["attract"]["playlist"] = value(name.as_str()),
        None => {
            if let Some(t) = doc.get_mut("attract").and_then(|t| t.as_table_like_mut()) {
                t.remove("playlist");
            }
        }
    }
    // Gone since 0.2.66 (the wheel always starts in Popper's Home): an old
    // `[playlists] default` is taken out, and the table with it if empty.
    let emptied = doc.get_mut("playlists").and_then(|t| t.as_table_like_mut()).is_some_and(|t| {
        t.remove("default");
        t.is_empty()
    });
    if emptied {
        doc.remove("playlists");
    }
    // Only what differs from the style's defaults is written, so changing
    // `style` by hand still brings that style's whole layout.
    let t = v.style.defaults();
    let l = v.layout;
    let layout_keys: [(&str, Option<toml_edit::Value>); 5] = [
        ("size", (l.size != t.size).then(|| (l.size as i64).into())),
        ("position", (l.position != t.position).then(|| l.position.key().into())),
        ("side_wheels", (l.side_wheels != t.side_wheels).then(|| (l.side_wheels as i64).into())),
        ("spacing", (l.spacing != t.spacing).then(|| (l.spacing as i64).into())),
        ("arc", (l.arc != t.arc).then(|| l.arc.into())),
    ];
    for (key, val) in layout_keys {
        match val {
            Some(val) => doc["wheel"][key] = value(val),
            None => {
                if let Some(w) = doc.get_mut("wheel").and_then(|w| w.as_table_like_mut()) {
                    w.remove(key);
                }
            }
        }
    }
    Ok(doc.to_string())
}

/// A text file as UTF-8 (a BOM is dropped). A file that isn't valid UTF-8
/// was most likely written in the Windows ANSI code page (Notepad's
/// "ANSI", older installers), so it is read as Windows-1252 rather than
/// refused: one accented folder name mustn't cost the whole file. The next
/// save writes it back as UTF-8.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    match std::str::from_utf8(bytes) {
        Ok(t) => Ok(t.to_string()),
        Err(_) => {
            log::warn!("{} isn't UTF-8; reading it as Windows-1252", path.display());
            Ok(cp1252(bytes))
        }
    }
}

/// Windows-1252 to a string.
fn cp1252(bytes: &[u8]) -> String {
    // 0x80..0x9F; the five unused codes map to themselves, as Windows does.
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    bytes.iter().map(|&b| if (0x80..0xA0).contains(&b) { HIGH[(b - 0x80) as usize] } else { b as char }).collect()
}

/// The file's text, or empty if there's no file yet. Any other read error is
/// passed on, so a file we can't read is never overwritten.
fn read_existing(path: &Path) -> anyhow::Result<String> {
    match read_text(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

/// Writes the editable values into rusty-popper.toml. The new contents go to
/// a temp file that then replaces the old one, so a power cut mid-save can't
/// leave a half-written settings file.
pub fn save(path: &Path, v: &Editable) -> anyhow::Result<()> {
    let text = read_existing(path)?;
    let new = updated(&text, v)?;
    replace_file(path, new.as_bytes())?;
    Ok(())
}

/// Replaces `path` with `contents` all or nothing: written to a `.tmp` beside
/// it, flushed to disk, then renamed over it. Without the flush, a cabinet
/// switched off at the wall soon after can be left with an empty file (NTFS
/// may record the rename before the data).
pub(crate) fn replace_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(contents)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// Remembers a folder that was found (`[paths] popper_dir`, `vpx_dir`...):
/// sets `[paths] <key> = value`, keeping the rest of the file as it is.
pub fn save_path(path: &Path, key: &str, val: &str) -> anyhow::Result<()> {
    use toml_edit::{value, DocumentMut, Item, Table};
    let text = read_existing(path)?;
    let mut doc: DocumentMut = text.parse()?;
    // `[paths]` may also be written inline (`paths = { mpv_dll = ".." }`).
    if !doc.get("paths").is_some_and(|p| p.is_table_like()) {
        doc.insert("paths", Item::Table(Table::new()));
    }
    doc["paths"][key] = value(val);
    replace_file(path, doc.to_string().as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ansi_and_bom_files() {
        let dir = std::env::temp_dir().join(format!("rp-settings-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.toml");
        // What an ANSI installer wrote: "Spiele für alle" in Windows-1252.
        std::fs::write(&f, b"[paths]\r\npopper_dir = 'D:\\Spiele f\xfcr alle \x80'\r\n").unwrap();
        let s = Settings::load(&f);
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        assert_eq!(s.paths.popper_dir.as_deref(), Some(Path::new("D:\\Spiele für alle €")));
        std::fs::write(&f, b"\xEF\xBB\xBF[paths]\npopper_dir = \"C:\\\\P\"\n").unwrap();
        assert_eq!(Settings::load(&f).paths.popper_dir.as_deref(), Some(Path::new("C:\\P")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn defaults_apply_to_missing_keys() {
        let s = Settings::parse("[wheel]\nstyle = \"flow\"\n[input]\nmenu_joy_buttons = [3]\n");
        assert_eq!(s.wheel.style(), WheelStyle::Flow);
        assert_eq!(s.input.menu_joy_buttons, [3]);
        assert!(s.input.joystick_needs_focus && s.input.keyboard_quit);
        assert!(s.attract.enabled);
        assert!(s.audio.enabled, "video sound is on by default");
        assert!(!s.dof.enabled, "DOF is off by default");
        assert_eq!(s.dof.rate_cap_ms, 100);
        assert!(!s.remote.enabled && s.remote.pin.is_none(), "the phone remote is off, with no PIN, by default");
        assert_eq!(s.remote.port, crate::remote::DEFAULT_PORT);
        assert_eq!(Settings::parse("[remote]\npin = 1234\n").remote.pin.as_deref(), Some("1234"));
        assert_eq!(Settings::parse("[remote]\npin = 'ab12'\n").remote.pin.as_deref(), Some("ab12"));
        assert_eq!((s.attract.idle_secs, s.attract.interval_secs), (180, 12));
        assert!(s.attract.playlist.is_none(), "attract mode shows the current playlist by default");
        assert!(s.launch.ignore_processes.is_empty() && s.paths.popper_dir.is_none());
        assert!(!Settings::parse("[wheel\nstyle=").problems.is_empty());
    }

    #[test]
    fn bad_lines_and_values_only_cost_themselves() {
        // Not valid TOML (a number can't start with 0): [remote] goes, the rest stays.
        let text = "[paths]\npopper_dir = 'D:/Popper'\n[remote]\nenabled = true\npin = 0420\n[input]\nkeyboard_quit = false\n";
        let s = Settings::parse(text);
        assert_eq!(s.paths.popper_dir.as_deref(), Some(Path::new("D:/Popper")));
        assert!(!s.input.keyboard_quit);
        assert!(!s.remote.enabled && s.remote.pin.is_none());
        assert!(s.remote.unreadable, "the remote must not start without its PIN");
        assert_eq!(s.problems, ["[remote] (line 5)"]);
        assert_eq!(s.problem_notice().as_deref(), Some("rusty-popper.toml: [remote] (line 5) ignored"));
        // Wrong types and out-of-range values: just that key falls back.
        let s = Settings::parse("[sound]\nvolume = 30.5\nenabled = false\n[dof]\nrate_cap_ms = -1\nenabled = true\n[remote]\nport = 70000\npin = '12'\n");
        assert_eq!((s.sound.volume, s.sound.enabled), (30, false));
        assert_eq!((s.dof.rate_cap_ms, s.dof.enabled), (100, true));
        assert_eq!((s.remote.port, s.remote.pin.as_deref()), (crate::remote::DEFAULT_PORT, Some("12")));
        assert!(s.remote.unreadable);
        assert_eq!(s.problems, ["[sound] volume", "[dof] rate_cap_ms", "[remote] port"]);
        // A broken header loses its section only; a top-level inline [remote] counts as [remote].
        let s = Settings::parse("[sound\nvolume = 10\n[attract]\nidle_secs = 60\n");
        assert_eq!((s.sound.volume, s.attract.idle_secs), (30, 60));
        assert!(!s.remote.unreadable);
        assert!(Settings::parse("remote = { pin = 0420 }\n[dof]\nenabled = true\n").remote.unreadable);
        assert!(Settings::parse("remote = { pin = 0420 }\n[dof]\nenabled = true\n").dof.enabled);
        let s = Settings::parse("[wheel]\nstyle = 'flow'\n");
        assert!(s.problems.is_empty() && !s.remote.unreadable && s.problem_notice().is_none());
    }

    #[test]
    fn save_popper_dir_handles_inline_paths() {
        let dir = std::env::temp_dir().join(format!("rp-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("t.toml");
        std::fs::write(&f, "# keep\npaths = { mpv_dll = 'C:/x/libmpv-2.dll' }\n").unwrap();
        save_path(&f, "popper_dir", "D:/Popper").unwrap();
        let s = Settings::parse(&std::fs::read_to_string(&f).unwrap());
        assert_eq!(s.paths.popper_dir.as_deref(), Some(Path::new("D:/Popper")));
        assert_eq!(s.paths.mpv_dll.as_deref(), Some(Path::new("C:/x/libmpv-2.dll")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_keeps_comments_and_other_keys() {
        let before = "# my notes\n[playfield]\nui_rotation = 270 # turned\n\n[wheel]\nstyle = \"arc\"\n";
        let v = Editable { style: WheelStyle::Flow, layout: Layout { size: 60, position: WheelPosition::Left, side_wheels: 4, spacing: 70, arc: true }, attract_enabled: false, attract_idle_secs: 60, attract_interval_secs: 6, attract_playlist: Some("Gold Standard".into()), video_sound: false, volume: 40, sound_enabled: false, sound_volume: 30, game_audio: false, game_audio_volume: 50, dof: true, dof_rate_cap_ms: 350, remote: true, update_icon: false, show_qr: false };
        let after = updated(before, &v).unwrap();
        assert!(after.contains("# my notes") && after.contains("ui_rotation = 270 # turned"));
        let s = Settings::parse(&after);
        assert_eq!(s.wheel.style(), WheelStyle::Flow);
        assert_eq!(s.wheel.layout(), Layout { size: 60, position: WheelPosition::Left, side_wheels: 4, spacing: 70, arc: true });
        assert_eq!(s.playfield.ui_rotation, Some(270));
        assert!(!s.attract.enabled);
        assert_eq!((s.attract.idle_secs, s.attract.interval_secs, s.audio.volume), (60, 6, Some(40)));
        assert_eq!(s.attract.playlist.as_deref(), Some("Gold Standard"));
        // Back to the current playlist: the key goes.
        let current = updated(&after, &Editable { attract_playlist: None, ..v.clone() }).unwrap();
        assert!(!current.contains("Gold Standard") && Settings::parse(&current).attract.playlist.is_none(), "{current}");
        assert!(s.dof.enabled);
        assert_eq!(s.dof.rate_cap_ms, 350);
        assert!(s.remote.enabled);
        assert!(!s.update.icon);
        assert!(!s.remote.show_qr);
        assert!(!s.audio.enabled);
        // The old default-playlist setting is taken out.
        let again = updated(&format!("{after}\n[playlists]\ndefault = 'Most Played'\n"), &v).unwrap();
        assert!(!again.contains("Most Played") && !again.contains("[playlists]"), "{again}");
    }

    #[test]
    fn save_keeps_inline_tables() {
        let before = "remote = { enabled = false, pin = '1234', port = 9000 }\nsound = { volume = 10 }\n";
        let v = Editable {
            video_sound: true,
            style: WheelStyle::Wheel,
            layout: WheelStyle::Wheel.defaults(),
            attract_enabled: true,
            attract_idle_secs: 180,
            attract_interval_secs: 12,
            attract_playlist: None,
            volume: 50,
            sound_enabled: true,
            sound_volume: 30,
            game_audio: true,
            game_audio_volume: 50,
            dof: false,
            dof_rate_cap_ms: 200,
            remote: true,
            update_icon: true,
            show_qr: true,
        };
        let s = Settings::parse(&updated(before, &v).unwrap());
        assert!(s.remote.enabled);
        assert_eq!((s.remote.pin.as_deref(), s.remote.port), (Some("1234"), 9000));
        assert_eq!(s.sound.volume, 30);
    }

    fn editable(style: WheelStyle, layout: Layout) -> Editable {
        Editable { style, layout, attract_enabled: true, attract_idle_secs: 180, attract_interval_secs: 12, attract_playlist: None, video_sound: true, volume: 50, sound_enabled: true, sound_volume: 30, game_audio: true, game_audio_volume: 50, dof: false, dof_rate_cap_ms: 200, remote: false, update_icon: true, show_qr: true }
    }

    #[test]
    fn every_wheel_style_round_trips() {
        let mut style = WheelStyle::Wheel;
        for _ in 0..2 {
            assert_eq!(WheelStyle::parse(style.key()), Some(style));
            let s = Settings::parse(&updated("[wheel]\nstyle = \"flow\"\n", &editable(style, style.defaults())).unwrap());
            assert_eq!(s.wheel.style(), style);
            assert_eq!(s.wheel.layout(), style.defaults());
            style = style.toggled();
        }
        assert_eq!(style, WheelStyle::Wheel, "the Options cycle visits both styles");
        // New installs: the Wheel, arc on; Cover Flow defaults to arc off.
        assert_eq!(Settings::parse("").wheel.style(), WheelStyle::Wheel);
        assert!(Settings::parse("").wheel.layout().arc);
        assert!(!WheelStyle::Flow.defaults().arc);
        // An unknown style is the Wheel, and doesn't spoil the rest of the file.
        let s = Settings::parse("[wheel]\nstyle = \"spiral\"\n[dof]\nenabled = true\n");
        assert_eq!((s.wheel.style(), s.wheel.layout()), (WheelStyle::Wheel, WheelStyle::Wheel.defaults()));
        assert!(s.dof.enabled && s.problems.is_empty());
    }

    #[test]
    fn older_templates_keep_their_look() {
        // "arc" is the Wheel.
        let s = Settings::parse("[wheel]\nstyle = \"arc\"\nsize = 110\n");
        assert_eq!((s.wheel.style(), s.wheel.layout()), (WheelStyle::Wheel, Layout { size: 110, ..WheelStyle::Wheel.defaults() }));
        // Minimal and Vertical become Wheel layouts that look the same...
        let minimal = Layout { size: 120, position: WheelPosition::Bottom, side_wheels: 1, spacing: 100, arc: false };
        let vertical = Layout { size: 100, position: WheelPosition::Right, side_wheels: 3, spacing: 100, arc: false };
        for (old, want) in [("minimal", minimal), ("vertical", vertical)] {
            let s = Settings::parse(&format!("[wheel]\nstyle = \"{old}\"\n"));
            assert_eq!((s.wheel.style(), s.wheel.layout()), (WheelStyle::Wheel, want), "{old}");
            // ...and saving writes that out as the Wheel plus its changes.
            let text = updated(&format!("[wheel]\nstyle = \"{old}\"\n"), &editable(s.wheel.style(), s.wheel.layout())).unwrap();
            assert!(text.contains("style = \"wheel\"") && text.contains("arc = false"), "{text}");
            assert_eq!(Settings::parse(&text).wheel.layout(), want, "{text}");
        }
        // Values the file sets still win over the old template's.
        let s = Settings::parse("[wheel]\nstyle = \"vertical\"\nposition = \"left\"\n");
        assert_eq!(s.wheel.layout(), Layout { position: WheelPosition::Left, ..vertical });
    }

    #[test]
    fn layout_defaults_to_the_style() {
        assert_eq!(Settings::parse("[wheel]\nstyle = \"flow\"\n").wheel.layout(), WheelStyle::Flow.defaults());
        // Values the file sets win; out-of-range ones are brought into range.
        let s = Settings::parse("[wheel]\nstyle = \"wheel\"\nsize = 133\nposition = \"Left\"\nside_wheels = 9\nspacing = 180\narc = false\n");
        assert_eq!(s.wheel.layout(), Layout { size: 130, position: WheelPosition::Left, side_wheels: MAX_SIDE_WHEELS, spacing: 175, arc: false });
        // Unreadable values fall back to the style's, keeping the rest of the file.
        let s = Settings::parse("[wheel]\nstyle = \"flow\"\nsize = -10\nposition = \"up\"\nside_wheels = 1.5\narc = \"on\"\n[dof]\nenabled = true\n");
        assert_eq!(s.wheel.layout(), WheelStyle::Flow.defaults());
        assert!(s.dof.enabled);
        // Only changes from the style's defaults are saved: editing `style` later brings its layout.
        let mut v = editable(WheelStyle::Wheel, WheelStyle::Wheel.defaults());
        let text = updated("[wheel]\nstyle = \"wheel\"\nsize = 60\n", &v).unwrap();
        assert!(!text.contains("size") && !text.contains("position") && !text.contains("arc ="), "{text}");
        v.layout.position = WheelPosition::Left;
        let text = updated(&text, &v).unwrap();
        assert!(text.contains("position = \"left\"") && !text.contains("size"), "{text}");
        let edited = text.replace("style = \"wheel\"", "style = \"flow\"");
        assert_eq!(Settings::parse(&edited).wheel.layout(), Layout { position: WheelPosition::Left, ..WheelStyle::Flow.defaults() });
        for t in [WheelStyle::Wheel, WheelStyle::Flow] {
            let l = t.defaults();
            assert!(SIZE_CHOICES.contains(&l.size) && SPACING_CHOICES.contains(&l.spacing) && l.side_wheels <= MAX_SIDE_WHEELS);
        }
        let mut p = WheelPosition::Bottom;
        for _ in 0..3 {
            assert_eq!(WheelPosition::parse(p.key()), Some(p));
            p = p.toggled();
        }
        assert_eq!(p, WheelPosition::Bottom);
    }
}
