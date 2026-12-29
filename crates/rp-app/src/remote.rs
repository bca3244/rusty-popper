//! Phone remote: a small web page on the home network that shows what's
//! playing, changes the Options settings, installs updates, and can exit
//! Rusty Popper, restart or shut down the cabinet.
//!
//! Off by default (Options → Phone remote, or `[remote] enabled`). A tiny
//! HTTP/1.1 server on std's TCP sockets, no async runtime: one thread waits
//! for connections and each request is answered on its own short-lived
//! thread. The page only sends GETs and body-less POSTs, so request bodies
//! are refused unread, and every socket has read and write timeouts. The
//! menu thread publishes a small snapshot of what's on screen whenever it
//! changes, and picks up the page's commands each frame.
//! A QR code in the corner of the wheel links to the page.
//!
//! Only machines on the local network are answered (private, link-local and
//! loopback addresses). A PIN is optional (`[remote] pin`). Commands need a
//! POST with a custom header, which a web page on another site can't send
//! without the browser asking first, so a link or form elsewhere can't press
//! the buttons.
//!
//! The page's Performance & Processes view reads CPU, disk and GPU load, and
//! the running pinball programs it can end, from `/api/perf` once a second
//! while it's open (see `sysload`). Its Live Screens view shows a small
//! picture of each cabinet screen about once a second, captured only while
//! it's open (see `screencap`). Playfield Size & Position shows a running VPX table
//! the same way, every 5 seconds, and saves the view that puts the marked edges on the
//! screen's (see `fit`). Table Options lists and saves the options in such a
//! table's F12 menu (see `tableopts`).

use anyhow::{Context, Result};
use serde::Serialize;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

/// Default port (fixed, so the link and QR code never change).
pub const DEFAULT_PORT: u16 = 8642;
/// How long the server thread waits after a failed accept.
const TICK: Duration = Duration::from_secs(1);
/// How often the server thread looks for a new connection or a stop.
const ACCEPT_POLL: Duration = Duration::from_millis(50);
/// A phone that stops reading or writing for this long is dropped.
const IO_TIMEOUT: Duration = Duration::from_secs(5);
/// The whole request head must arrive within this: the per-read timeout
/// alone lets a client send a byte every few seconds and keep its
/// connection (and with `MAX_CONNECTIONS` of them, the remote) forever.
const HEAD_DEADLINE: Duration = Duration::from_secs(10);
/// A request's head (request line and headers) may be at most this big.
const MAX_HEAD: usize = 8 << 10;
/// Requests answered at once; more connections are closed unanswered.
const MAX_CONNECTIONS: usize = 16;
/// Wrong PINs before requests are refused for `PIN_LOCKOUT`.
const PIN_TRIES: u32 = 5;
/// Wrong PINs from all devices together before every request is refused.
const PIN_TRIES_ALL: u32 = 25;
/// Devices tracked by the throttle at once.
const MAX_PIN_GUARDS: usize = 256;
const PIN_LOCKOUT: Duration = Duration::from_secs(30);
/// The longest lockout (after several in a row).
const PIN_LOCKOUT_MAX: Duration = Duration::from_secs(30 * 60);
/// Wrong PINs are forgotten after this long without one.
const PIN_FORGET: Duration = Duration::from_secs(60 * 60);
/// How often to look whether the cabinet's address has changed (the network
/// can come up after Rusty Popper at boot).
const ADDRESS_EVERY: Duration = Duration::from_secs(20);
/// How often to look whether the performance counters can be closed.
const LOAD_CHECK_EVERY: Duration = Duration::from_secs(5);
/// How often to look whether the screen capture can be closed.
const CAPTURE_CHECK_EVERY: Duration = Duration::from_secs(1);
/// How long a command waits for the menu thread to take it.
const REPLY_WAIT: Duration = Duration::from_secs(3);
/// A command the menu thread gets to later than this is dropped: the page
/// has been (or is about to be) told it failed, so it mustn't happen after
/// all (a Shut Down reported as failed, then shutting down). Shorter than
/// `REPLY_WAIT` with room to spare, so a command taken in time is answered
/// in time.
const TAKE_WITHIN: Duration = Duration::from_millis(1500);
/// Wheel images bigger than this aren't sent.
const MAX_IMAGE: u64 = 8 << 20;
/// How often the menu thread refreshes the settings the page shows.
const SETTINGS_EVERY: Duration = Duration::from_millis(500);
/// The header every command needs.
const COMMAND_HEADER: &str = "X-Rusty-Popper";

static PAGE: &str = include_str!("remote.html");

/// Processes the page lists and can end (a hung table): any whose name
/// starts with one of these (lowercase). Not "pinup" as a whole: that would
/// take in PinUpDOF.exe, the DOF bridge Rusty Popper itself talks to.
const KILLABLE: &[&str] = &[
    // Game engines
    "vpinball",
    "future pinball",
    "pinmame",
    "vpinmame",
    // PinUP Popper / PuP (PinUpMenu also covers PinUpMenuSetup)
    "pinupmenu",
    "pinupplayer",
    "pinupdisplay", // PinUpDisplay and PinUpDisplayer
    "pinuppackeditor",
    "pupserver",
    // DMD and backglass
    "dmdext",
    "flexdmd",
    "b2sbackglassserverexe",
];

/// Of those, the game engines: Kill All asks these to close first and the
/// helpers (PuP, DMD, backglass) once they've gone, so a table's exit script
/// still finds its helpers running.
const ENGINES: &[&str] = &["vpinball", "future pinball", "pinmame", "vpinmame"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Exit,
    Restart,
    Shutdown,
    /// Change a setting (`key`, `value`), as Options would.
    Set(String, String),
    /// Press a button in the running table (Table Buttons).
    Press(crate::tablekeys::TableButton),
    /// Press the cabinet's Exit button during a game: the table closes as
    /// it would from the real button (a second press later forces it).
    ExitGame,
    /// Press a cabinet button on the menu (Start, Left / Right Flipper,
    /// Left / Right Magna-Save), as the real button would.
    Menu(crate::input::Action),
    /// Close the running table and start it again (Playfield Size & Position), 10%
    /// smaller for that run if so asked; or `table` instead of it.
    RestartTable { table: Option<String>, smaller: bool },
    /// Start the VPX table on the wheel (named by its number, in case
    /// the wheel has moved on), 10% smaller for that run if so asked.
    StartTable { table: String, smaller: bool },
    /// Turn the wheel to this VPX table (Table Options' Next).
    ShowTable(String),
    /// Hold a flipper down in the running table, keep it down, or let it go.
    Hold(crate::tablekeys::TableButton, HoldOp),
}

/// What the page says about a flipper it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldOp {
    /// The finger went down (`down=1`).
    Press,
    /// The finger is still down (`down=2`, every 250 ms): only keeps a
    /// flipper that is held, never puts one down again.
    Refresh,
    /// The finger came up (`down=0`).
    Release,
}

/// The Options settings, for the page's Settings card.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct SettingsView {
    /// The wheel style, and the layout (Options → Layout).
    pub style: &'static str,
    pub size: u32,
    pub size_choices: &'static [u32],
    pub position: &'static str,
    pub side_wheels: u32,
    pub max_side_wheels: u32,
    pub spacing: u32,
    pub spacing_choices: &'static [u32],
    pub arc: bool,
    /// The layout differs from the style's defaults.
    pub layout_changed: bool,
    pub attract: bool,
    pub attract_idle: u64,
    pub attract_interval: u64,
    pub idle_choices: &'static [u64],
    pub interval_choices: &'static [u64],
    /// The playlist attract mode shows ("current", or a PlayListID) and
    /// the choices, as (value, name) pairs with "current" first.
    pub attract_playlist: String,
    pub attract_playlists: Vec<(String, String)>,
    pub video_sound: bool,
    pub volume: i32,
    pub sfx: bool,
    pub sfx_volume: i32,
    pub game_audio: bool,
    pub game_audio_volume: i32,
    pub dof: bool,
    /// DOF's Rate Cap (ms between wheel pulses) and its choices.
    pub dof_rate_cap: u64,
    pub rate_cap_choices: &'static [u64],
    /// The copper update icon on the playfield (Options → Update Icon).
    pub update_icon: bool,
    /// The QR code in the corner of the wheel (Options → Phone Remote).
    pub show_qr: bool,
    /// Where updates stand, as Options words it.
    pub update: String,
    /// What the update button does now: "install", "check" or "" (busy).
    pub update_action: &'static str,
    /// Where updates stand: "idle", "checking", "none" (no new update),
    /// "available", "busy" (downloading or installing) or "failed".
    pub update_state: &'static str,
    /// What's new in the update on offer (none when there isn't one), for
    /// the What's New page.
    #[serde(skip)]
    pub update_notes: Arc<Vec<crate::news::Notes>>,
    /// The page listing every release.
    #[serde(skip)]
    pub releases_url: String,
}

/// A command from the page, and where to say whether it was taken.
pub type Request = (Command, SyncSender<Result<(), String>>);
/// A request on its way to the menu thread, with when it was sent.
type Queued = (Request, std::time::Instant);

/// Whether a command sent at `at` is too old to carry out at `now`.
fn stale(at: std::time::Instant, now: std::time::Instant) -> bool {
    now.saturating_duration_since(at) >= TAKE_WITHIN
}

/// A game's details for the page.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct GameInfo {
    pub title: String,
    pub emulator: String,
    pub manufacturer: Option<String>,
    pub year: Option<i64>,
    pub tags: Vec<String>,
    /// Popper's "My Rating", 1 to 5 stars; 0 when unrated.
    pub rating: u8,
}

/// What's on the cabinet, as the menu thread last published it.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Snapshot {
    /// "menu", "launching", "playing", "exiting" or "other" (a table another
    /// program started).
    pub state: &'static str,
    /// The game being played, or the one on the wheel.
    pub game: Option<GameInfo>,
    /// A playlist entry on the wheel, or the program of an "other" table.
    pub note: Option<String>,
    /// Seconds since the game started (filled in per request).
    pub secs: Option<u64>,
    pub version: &'static str,
    /// Bumped whenever the wheel image changes, so the page reloads it.
    pub image: u64,
    /// Why the last VPX 10.9 table didn't start or stopped, for a while after.
    pub problem: Option<String>,
    /// The game is a VPX 10.8 or 10.9 table whose edges can be fitted.
    pub fit: bool,
    /// It's one whose F12 options can be changed.
    pub opts: bool,
    /// That table's number, which tells apart two with the same name.
    pub table: Option<String>,
    #[serde(skip)]
    pub target: Option<crate::fit::Target>,
    /// The game's place on the wheel, and every VPX 10.8 or 10.9 table there.
    #[serde(skip)]
    pub at: usize,
    #[serde(skip)]
    pub tables: Arc<Vec<crate::tableopts::Stop>>,
    #[serde(skip)]
    pub since: Option<SystemTime>,
    #[serde(skip)]
    pub wheel_png: Option<PathBuf>,
}

struct Shared {
    snapshot: Mutex<Snapshot>,
    settings: Mutex<SettingsView>,
    url: Mutex<String>,
    /// Bumped when `url` changes.
    url_version: AtomicU64,
    stop: AtomicBool,
    /// Requests being answered right now.
    connections: AtomicUsize,
    pin_guard: Mutex<PinGuards>,
    pin: Option<String>,
    /// `[remote] address`, also accepted as a Host name.
    address: Option<String>,
    /// The Performance & Processes counters, open only while a page reads them.
    load: Mutex<crate::sysload::Load>,
    /// The Live Screens capture, open only while a page reads it.
    capture: Mutex<crate::screencap::Capture>,
    /// Playfield Size & Position's last picture. Held while a table's settings are
    /// written, so two phones can't do it at once.
    fit: Mutex<Option<crate::fit::Shot>>,
    /// The options last read from each table's script.
    options: crate::tableopts::Cache,
    /// Held while the picker's list is made: one request at a time does that.
    listing: Mutex<()>,
    edited: Mutex<Option<Edited>>,
    /// The secure address's certificate.
    tls: crate::tls::Tls,
    /// Wakes the menu thread, so a command (a flipper) is carried out at
    /// once rather than at its next tick.
    wake: Option<Waker>,
}

/// Wakes the menu thread.
pub type Waker = Box<dyn Fn() + Send + Sync>;

/// The running web server.
pub struct Remote {
    shared: Arc<Shared>,
    rx: Receiver<Queued>,
    thread: Option<JoinHandle<()>>,
    /// The last thing published, to skip unchanged snapshots.
    /// (state, item, problem): what the last snapshot was built from.
    last_key: Option<(u8, usize, u64)>,
    image_version: u64,
    /// When the settings were last published.
    settings_at: Option<std::time::Instant>,
}

impl Remote {
    /// Starts listening on `port` on every interface. `address` overrides the
    /// host the QR code links to (otherwise this machine's LAN address).
    /// `wait` is how long to keep trying while the port is taken (at start
    /// the copy being replaced by a restart or update may still hold it).
    pub fn start(port: u16, pin: Option<String>, address: Option<String>, wait: Duration, wake: Option<Waker>) -> Result<Remote> {
        let pin = pin.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        if pin.as_ref().is_some_and(|p| !p.chars().all(|c| c.is_ascii_alphanumeric())) {
            anyhow::bail!("the PIN may only have letters and digits");
        }
        let tried_since = std::time::Instant::now();
        let listener = loop {
            match TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port))) {
                Ok(l) => break l,
                Err(_) if tried_since.elapsed() < wait => std::thread::sleep(Duration::from_millis(250)),
                Err(e) => return Err(e).with_context(|| format!("listening on port {port}")),
            }
        };
        // Polled, so the thread notices a stop without a wake-up connection.
        listener.set_nonblocking(true).context("setting up the listener")?;
        let shared = Arc::new(Shared {
            snapshot: Mutex::new(Snapshot { state: "menu", version: env!("CARGO_PKG_VERSION"), ..Default::default() }),
            settings: Mutex::new(SettingsView::default()),
            url: Mutex::new(make_url(&host_for(address.as_deref()), port, pin.as_deref())),
            url_version: AtomicU64::new(1),
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            pin_guard: Mutex::new(PinGuards::default()),
            pin,
            address,
            load: Mutex::new(crate::sysload::Load::default()),
            capture: Mutex::new(crate::screencap::Capture::default()),
            fit: Mutex::new(None),
            options: crate::tableopts::Cache::default(),
            listing: Mutex::new(()),
            edited: Mutex::new(None),
            tls: crate::tls::Tls::new(crate::exe_dir().join("remote-certificate")),
            wake,
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = shared.clone();
        let thread = std::thread::Builder::new().name("remote".into()).spawn(move || serve(listener, worker, tx, port)).context("starting the web server thread")?;
        let remote = Remote { shared, rx, thread: Some(thread), last_key: None, image_version: first_image_version(), settings_at: None };
        log::info!("Phone remote on {}", short_url(&remote.url().0));
        Ok(remote)
    }

    /// The page's address (with the PIN, if any) and its version number.
    pub fn url(&self) -> (String, u64) {
        let url = self.shared.url.lock().map(|u| u.clone()).unwrap_or_default();
        (url, self.shared.url_version.load(Ordering::Relaxed))
    }

    /// Sets the cabinet screens the Live Screens view shows.
    pub fn set_screens(&self, screens: Vec<crate::screencap::LiveScreen>) {
        capture(&self.shared).set_screens(screens);
    }

    /// Publishes what's on screen. `key` identifies it (state and item):
    /// `build` only runs when that changed since the last call.
    pub fn publish(&mut self, key: (u8, usize, u64), build: impl FnOnce() -> Snapshot) {
        if self.last_key == Some(key) {
            return;
        }
        let same_item = self.last_key.is_some_and(|k| k.1 == key.1);
        self.last_key = Some(key);
        let mut snap = build();
        if !same_item {
            self.image_version += 1;
        }
        snap.image = self.image_version;
        snap.version = env!("CARGO_PKG_VERSION");
        if let Ok(mut s) = self.shared.snapshot.lock() {
            *s = snap;
        }
    }

    /// Whether it's time to publish the settings again.
    pub fn settings_due(&mut self) -> bool {
        let due = self.settings_at.is_none_or(|t| t.elapsed() >= SETTINGS_EVERY);
        if due {
            self.settings_at = Some(std::time::Instant::now());
        }
        due
    }

    /// Publishes the settings, if they changed.
    pub fn publish_settings(&mut self, view: SettingsView) {
        if let Ok(mut s) = self.shared.settings.lock() {
            if *s != view {
                *s = view;
            }
        }
    }

    /// Makes the next `publish` rebuild the snapshot even for the same key
    /// (the database was re-read, so an index may now be another game).
    pub fn invalidate(&mut self) {
        self.last_key = None;
    }

    /// The next command from the page, if any (skipping any that waited
    /// too long: the menu thread was busy, say loading a big table).
    pub fn try_recv(&self) -> Option<Request> {
        loop {
            let ((cmd, reply), at) = self.rx.try_recv().ok()?;
            if !stale(at, std::time::Instant::now()) {
                return Some((cmd, reply));
            }
            log::warn!("Phone remote: dropping {cmd:?}, it came too late");
        }
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        // The accept loop sees this within one poll and closes the listener,
        // so the port is free when this returns. Requests still being
        // answered finish on their own threads (each has socket timeouts).
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// One request's place in `Shared::connections`, given back when dropped.
struct Slot(Arc<Shared>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Wrong-PIN throttle, per device: after `PIN_TRIES` wrong PINs from one
/// address, it is refused for `PIN_LOCKOUT`, doubling with each lockout in
/// a row, so a guest's device can't lock the real phone out. A right PIN
/// doesn't reset it (guesses can't hide among a phone's polls). A shared
/// counter with a higher limit (`PIN_TRIES_ALL`) backs it up against many
/// addresses guessing. Each is forgotten after `PIN_FORGET` with no wrong PIN.
#[derive(Default)]
struct PinGuards {
    by_ip: std::collections::HashMap<IpAddr, PinGuard>,
    all: PinGuard,
}

#[derive(Default)]
struct PinGuard {
    wrong: u32,
    lockouts: u32,
    last_wrong: Option<std::time::Instant>,
    locked_until: Option<std::time::Instant>,
}

impl PinGuard {
    fn locked(&self, now: std::time::Instant) -> bool {
        self.locked_until.is_some_and(|t| now < t)
    }

    /// Counts a wrong PIN; the lockout in seconds if it starts one.
    fn wrong_pin(&mut self, now: std::time::Instant, tries: u32) -> Option<u64> {
        if self.last_wrong.is_some_and(|t| now.duration_since(t) >= PIN_FORGET) {
            *self = PinGuard::default();
        }
        self.wrong += 1;
        self.last_wrong = Some(now);
        if self.wrong < tries {
            return None;
        }
        let lockout = PIN_LOCKOUT.saturating_mul(1 << self.lockouts.min(6)).min(PIN_LOCKOUT_MAX);
        self.wrong = 0;
        self.lockouts += 1;
        self.locked_until = Some(now + lockout);
        Some(lockout.as_secs())
    }
}

/// The server thread: accepts connections until told to stop, answering
/// each on a short-lived thread so a slow or stalled phone holds up nobody.
fn serve(listener: TcpListener, shared: Arc<Shared>, tx: Sender<Queued>, port: u16) {
    let mut address_checked = std::time::Instant::now();
    let mut load_checked = std::time::Instant::now();
    let mut capture_checked = std::time::Instant::now();
    while !shared.stop.load(Ordering::Relaxed) {
        // Closes the performance counters once no page is reading them (a
        // busy lock means one is).
        if load_checked.elapsed() >= LOAD_CHECK_EVERY {
            load_checked = std::time::Instant::now();
            match shared.load.try_lock() {
                Ok(mut load) => load.idle(),
                Err(std::sync::TryLockError::Poisoned(_)) => relock(&shared.load, |_| crate::sysload::Load::default()).idle(),
                Err(std::sync::TryLockError::WouldBlock) => {}
            }
        }
        if capture_checked.elapsed() >= CAPTURE_CHECK_EVERY {
            capture_checked = std::time::Instant::now();
            match shared.capture.try_lock() {
                Ok(mut c) => c.idle(),
                Err(std::sync::TryLockError::Poisoned(_)) => capture(&shared).idle(),
                Err(std::sync::TryLockError::WouldBlock) => {}
            }
        }
        if address_checked.elapsed() >= ADDRESS_EVERY {
            address_checked = std::time::Instant::now();
            let url = make_url(&host_for(shared.address.as_deref()), port, shared.pin.as_deref());
            if let Ok(mut u) = shared.url.lock() {
                if *u != url {
                    log::info!("Phone remote moved to {}", short_url(&url));
                    *u = url;
                    shared.url_version.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        match listener.accept() {
            Ok((stream, peer)) => {
                // Nothing is read from anyone off the local network.
                if !is_local(peer.ip(), stream.local_addr().ok().map(|a| a.ip())) {
                    continue;
                }
                if shared.connections.fetch_add(1, Ordering::Relaxed) >= MAX_CONNECTIONS {
                    shared.connections.fetch_sub(1, Ordering::Relaxed);
                    continue;
                }
                // Gives the slot back however the request ends (a panic too),
                // or at once if its thread can't start.
                let slot = Slot(shared.clone());
                let tx = tx.clone();
                let spawned = std::thread::Builder::new().name("remote-request".into()).spawn(move || {
                    connection(stream, peer.ip(), &slot.0, &tx);
                    drop(slot);
                });
                if spawned.is_err() {
                    log::warn!("Phone remote: couldn't start a request thread");
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(ACCEPT_POLL),
            // A client that gave up before we got to it: nothing wrong here.
            Err(e) if matches!(e.kind(), std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted) => {}
            Err(e) => {
                log::warn!("Phone remote: {e}");
                std::thread::sleep(TICK);
            }
        }
    }
    log::info!("Phone remote stopped");
}

/// A parsed request: only what the page uses.
#[derive(Debug, Default)]
struct Req {
    method: String,
    path: String,
    query: String,
    host: String,
    has_command_header: bool,
    /// The Origin header, if sent.
    origin: Option<String>,
    /// `Sec-Fetch-Site: cross-site`: another website's page asked.
    cross_site: bool,
    /// It opens a page in the browser itself, not from inside another page.
    navigates: bool,
    /// Who asked (filled in after parsing).
    peer: Option<IpAddr>,
    /// It came over https (filled in after parsing).
    secure: bool,
}

/// Why a request couldn't be read.
#[derive(Debug, PartialEq)]
enum BadRequest {
    /// Closed or timed out before a full request arrived: say nothing.
    Gone,
    /// Answer with this status and close.
    Status(u16, &'static str),
}

/// Reads one request's head (at most `MAX_HEAD` bytes). The page never sends
/// a body, so any request announcing one is refused unread.
fn read_request(stream: &mut impl Read) -> Result<Req, BadRequest> {
    let mut head = Vec::with_capacity(1024);
    let mut buf = [0u8; 1024];
    let end = loop {
        let n = match stream.read(&mut buf) {
            Ok(0) | Err(_) => return Err(BadRequest::Gone),
            Ok(n) => n,
        };
        // Search only the new bytes (and the three before them).
        let from = head.len().saturating_sub(3);
        head.extend_from_slice(&buf[..n]);
        let found = head[from..].windows(4).position(|w| w == b"\r\n\r\n").map(|i| from + i);
        // Too big whether or not this read finished it.
        if found.unwrap_or(head.len()) > MAX_HEAD {
            return Err(BadRequest::Status(431, "Request too large"));
        }
        if let Some(end) = found {
            break end;
        }
    };
    let head = std::str::from_utf8(&head[..end]).map_err(|_| BadRequest::Status(400, "Bad request"))?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target), Some(version), None) = (first.next(), first.next(), first.next(), first.next()) else {
        return Err(BadRequest::Status(400, "Bad request"));
    };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Err(BadRequest::Status(400, "Bad request"));
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut req = Req { method: method.to_string(), path: path.to_string(), query: query.to_string(), ..Default::default() };
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            return Err(BadRequest::Status(400, "Bad request"));
        };
        let (name, value) = (name.trim(), value.trim());
        if name.eq_ignore_ascii_case("Host") {
            req.host = value.to_string();
        } else if name.eq_ignore_ascii_case(COMMAND_HEADER) {
            req.has_command_header = true;
        } else if name.eq_ignore_ascii_case("Origin") {
            req.origin = Some(value.to_string());
        } else if name.eq_ignore_ascii_case("Sec-Fetch-Site") {
            req.cross_site = value.eq_ignore_ascii_case("cross-site");
        } else if name.eq_ignore_ascii_case("Sec-Fetch-Dest") {
            req.navigates = value.eq_ignore_ascii_case("document");
        } else if name.eq_ignore_ascii_case("Transfer-Encoding") || (name.eq_ignore_ascii_case("Content-Length") && value != "0") {
            return Err(BadRequest::Status(413, "No request body accepted"));
        }
    }
    Ok(req)
}

/// Reads from a socket until a deadline, however slowly the bytes come.
struct Deadline<'a> {
    stream: &'a TcpStream,
    until: std::time::Instant,
}

impl<'a> Deadline<'a> {
    fn new(stream: &'a TcpStream, limit: Duration) -> Self {
        Deadline { stream, until: std::time::Instant::now() + limit }
    }
}

impl Read for Deadline<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left.min(IO_TIMEOUT)))?;
        let mut s = self.stream;
        s.read(buf)
    }
}

/// A secure connection's encrypted side: reads until the deadline, writes
/// straight to the socket.
impl Write for Deadline<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut s = self.stream;
        s.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let mut s = self.stream;
        s.flush()
    }
}

/// Answers one connection: one request, then close. A secure one starts
/// differently, on the same port.
fn connection(stream: TcpStream, peer: IpAddr, shared: &Shared, tx: &Sender<Queued>) {
    // Accepted sockets may inherit the listener's non-blocking mode.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let mut first = [0u8];
    let secure = match stream.peek(&mut first) {
        Ok(1) => crate::tls::is_tls(first[0]),
        _ => return,
    };
    let mut plain = Deadline::new(&stream, HEAD_DEADLINE);
    if secure {
        let session = stream.local_addr().context("the cabinet's address").and_then(|a| shared.tls.config(&own_names(a.ip(), shared.address.as_deref()))).and_then(|c| Ok(rustls::ServerConnection::new(c)?));
        match session {
            Ok(mut session) => {
                answer(&mut rustls::Stream::new(&mut session, &mut plain), true, peer, shared, tx);
                session.send_close_notify();
                let _ = session.write_tls(&mut plain);
            }
            Err(e) => log::warn!("Phone remote: no secure connection: {e:#}"),
        }
    } else {
        answer(&mut plain, false, peer, shared, tx);
    }
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn answer(stream: &mut (impl Read + Write), secure: bool, peer: IpAddr, shared: &Shared, tx: &Sender<Queued>) {
    let response = match read_request(stream) {
        Ok(mut req) => {
            (req.peer, req.secure) = (Some(peer), secure);
            handle(&req, shared, tx)
        }
        Err(BadRequest::Gone) => return,
        Err(BadRequest::Status(code, why)) => text(code, why),
    };
    let _ = response.write_to(stream);
    let _ = stream.flush();
}

/// What a phone may call the cabinet, for its certificate: the address it
/// reached, the computer's name and the configured `address`.
fn own_names(reached: IpAddr, address: Option<&str>) -> Vec<String> {
    let mut names = vec![reached.to_canonical().to_string()];
    let computer = std::env::var("COMPUTERNAME").unwrap_or_default().to_ascii_lowercase();
    let plain = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    if plain(&computer) {
        names.push(format!("{computer}.local"));
        names.push(computer);
    }
    names.extend(address.map(|a| a.trim().to_ascii_lowercase()).filter(|a| plain(a) && !names.contains(a)));
    names
}

fn handle(req: &Req, shared: &Shared, tx: &Sender<Queued>) -> Response {
    let path = req.path.as_str();
    let (get, post) = (req.method == "GET", req.method == "POST");
    if !host_ok(&req.host, shared.address.as_deref()) {
        return text(403, "Forbidden");
    }
    // Another website open on a phone or PC here gets nothing (not even an
    // image of the wheel). The page's own requests are same-origin. To a
    // browser, the link from the plain page to the secure one comes from
    // another site: that opens the page, and nothing else.
    let opens_secure = req.secure && req.navigates && get && path == "/";
    if (req.cross_site && !opens_secure) || req.origin.as_deref().is_some_and(|o| !same_origin(o, &req.host, req.secure)) {
        return text(403, "Forbidden");
    }
    if get && (path == "/icon.png" || path == "/favicon.ico" || path == "/apple-touch-icon.png") {
        // The icon needs no PIN: browsers fetch it without the page's query.
        return respond(200, "image/png", crate::ICON_PNG.to_vec()).with_header("Cache-Control", "max-age=86400");
    }
    if let Some(refusal) = check_pin(shared, req.peer, query_value(&req.query, "pin")) {
        return refusal;
    }
    let has_header = req.has_command_header;
    let query = req.query.as_str();
    match path {
        "/" if get => page(),
        "/api/status" if get => status(shared),
        "/api/wheel.png" if get => wheel_image(shared),
        "/api/news" if get => news(shared),
        // These start the performance counters or the screen capture, which
        // cost the running game something: only for the page itself (another
        // website can't add the header without asking first, and browsers
        // send no Sec-Fetch-Site to a plain-HTTP LAN address).
        "/api/perf" | "/api/screens" | "/api/screen.jpg" if get && !has_header => text(403, "Missing header"),
        "/api/perf" if get => perf(shared),
        "/api/screens" if get => live_screens(shared),
        "/api/screen.jpg" if get => match query_value(query, "n").and_then(|n| n.parse().ok()) {
            Some(n) => screen_jpeg(shared, n, query_value(query, "full") == Some("1")),
            None => text(400, "Bad screen"),
        },
        "/api/fit/tables" | "/api/fit/check" | "/api/fit/start" | "/api/fit.jpg" | "/api/fit/shot" | "/api/fit/apply" | "/api/fit/undo" | "/api/options" | "/api/options/save" | "/api/options/undo" | "/api/options/step" | "/api/options/tables" | "/api/options/show" | "/api/service" | "/api/sound" | "/api/sound/save" | "/api/sound/undo" if !has_header => text(403, "Missing header"),
        "/api/fit.jpg" if get => fit_jpeg(shared, query),
        "/api/fit/tables" if get => fit_tables(shared),
        "/api/fit/check" if get => fit_check(shared),
        "/api/fit/shot" if post => fit_shot(shared),
        "/api/fit/apply" if post => fit_apply(shared, query),
        "/api/fit/undo" if post => fit_undo(shared),
        "/api/options" if get => options_info(shared),
        "/api/service" if get => service_info(shared),
        "/api/sound" if get => sound_info(shared),
        "/api/sound/save" if post => sound_save(shared, query),
        "/api/sound/undo" if post => options_change(shared, query, |target, running| crate::sound::undo(&backups(), &target.table, running)),
        "/api/options/save" if post => options_save(shared, query),
        "/api/options/undo" if post => options_undo(shared, query),
        "/api/options/tables" if get => options_tables(shared),
        "/api/options/show" if post => match query_value(query, "table") {
            Some(table) => run_command(Command::ShowTable(table.to_string()), tx, shared.wake.as_ref()),
            None => text(400, "Bad table"),
        },
        "/api/options/step" if post => options_step(shared, query, tx),
        // Ended here, not on the menu thread (closing can take a few
        // seconds). A game Rusty Popper started then ends as if it had exited.
        "/api/kill" if post && !has_header => text(403, "Missing header"),
        "/api/kill" if post => match kill_target(query) {
            Some(target) => kill(target, shared),
            None => text(400, "Bad process"),
        },
        p if post && p.starts_with("/api/") => match command_of(p, query) {
            None => text(404, "Not found"),
            Some(_) if !has_header => text(403, "Missing header"),
            Some(cmd) => run_command(cmd, tx, shared.wake.as_ref()),
        },
        _ => text(404, "Not found"),
    }
}

/// Whether an Origin header ("http://host:port", or https) names the host
/// asked for.
fn same_origin(origin: &str, host: &str, secure: bool) -> bool {
    origin.strip_prefix(if secure { "https://" } else { "http://" }).is_some_and(|o| o.eq_ignore_ascii_case(host))
}

/// None if the PIN (if one is set) is right; otherwise the refusal. Wrong
/// PINs count towards the lockout; a missing one (an old bookmark) doesn't.
fn check_pin(shared: &Shared, peer: Option<IpAddr>, given: Option<&str>) -> Option<Response> {
    let pin = shared.pin.as_deref()?;
    let mut guards = shared.pin_guard.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    let peer = peer.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    if guards.all.locked(now) || guards.by_ip.get(&peer).is_some_and(|g| g.locked(now)) {
        return Some(text(429, "Too many wrong PINs: try again later"));
    }
    match given {
        Some(g) if g == pin => None,
        Some(_) => {
            if guards.by_ip.len() >= MAX_PIN_GUARDS && !guards.by_ip.contains_key(&peer) {
                // Many devices guessing: forget the oldest ones (the shared
                // counter still has them).
                guards.by_ip.retain(|_, g| g.last_wrong.is_some_and(|t| now.duration_since(t) < PIN_LOCKOUT));
            }
            if let Some(secs) = guards.by_ip.entry(peer).or_default().wrong_pin(now, PIN_TRIES) {
                log::warn!("Phone remote: {PIN_TRIES} wrong PINs from {peer}; refusing it for {secs} s");
            }
            if let Some(secs) = guards.all.wrong_pin(now, PIN_TRIES_ALL) {
                log::warn!("Phone remote: {PIN_TRIES_ALL} wrong PINs in all; refusing every request for {secs} s");
            }
            Some(text(403, "Wrong PIN: scan the QR code on the cabinet again"))
        }
        None => Some(text(403, "Missing PIN: scan the QR code on the cabinet again")),
    }
}

/// An answer: status, body and headers. Every answer closes the connection.
struct Response {
    code: u16,
    body: Vec<u8>,
    headers: Vec<(&'static str, String)>,
}

impl Response {
    fn with_header(mut self, name: &'static str, value: &str) -> Response {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        self.headers.push((name, value.to_string()));
        self
    }

    fn write_to(&self, out: &mut impl Write) -> std::io::Result<()> {
        let mut head = format!("HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n", self.code, reason(self.code), self.body.len());
        for (name, value) in &self.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        out.write_all(head.as_bytes())?;
        out.write_all(&self.body)
    }
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        422 => "Unprocessable Content",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

fn respond(code: u16, content_type: &str, body: Vec<u8>) -> Response {
    Response { code, body, headers: Vec::new() }
        .with_header("Content-Type", content_type)
        .with_header("Cache-Control", "no-store")
        .with_header("X-Content-Type-Options", "nosniff")
        // The PIN is in the page's address: never pass it on, and never let
        // another site's page show this one inside a frame.
        .with_header("Referrer-Policy", "no-referrer")
        .with_header("X-Frame-Options", "DENY")
        // No other site may use our answers (the wheel image, say) in its page.
        .with_header("Cross-Origin-Resource-Policy", "same-origin")
}

fn text(code: u16, body: &str) -> Response {
    respond(code, "text/plain; charset=utf-8", body.as_bytes().to_vec())
}

fn page() -> Response {
    respond(200, "text/html; charset=utf-8", PAGE.as_bytes().to_vec())
        .with_header("Content-Security-Policy", "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' blob:; frame-ancestors 'none'")
}

fn status(shared: &Shared) -> Response {
    let mut snap = shared.snapshot.lock().map(|s| s.clone()).unwrap_or_default();
    snap.secs = snap.since.and_then(|t| t.elapsed().ok()).map(|d| d.as_secs());
    let settings = shared.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let mut json = serde_json::to_value(&snap).unwrap_or_default();
    json["restart_due"] = restart_due(shared, &snap).into();
    json["settings"] = serde_json::to_value(&settings).unwrap_or_default();
    respond(200, "application/json", serde_json::to_vec(&json).unwrap_or_default())
}

fn wheel_image(shared: &Shared) -> Response {
    let path = shared.snapshot.lock().ok().and_then(|s| s.wheel_png.clone());
    let data = path.filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() <= MAX_IMAGE)).and_then(|p| std::fs::read(p).ok());
    // VPX 10.9's wheels may be JPEGs.
    let kind = if data.as_ref().is_some_and(|b| b.starts_with(&[0xFF, 0xD8])) { "image/jpeg" } else { "image/png" };
    match data {
        Some(bytes) => respond(200, kind, bytes),
        None => text(404, "No wheel image"),
    }
}

/// The Performance & Processes reading, as JSON: the machine's load and
/// each running pinball program (the ones `/api/kill` can end).
fn perf(shared: &Shared) -> Response {
    let stats = relock(&shared.load, |_| crate::sysload::Load::default()).read(KILLABLE);
    respond(200, "application/json", serde_json::to_vec(&stats).unwrap_or_default())
}

/// Locks `m`; if a panic left it poisoned, starts it afresh with `fresh`
/// (the old one may be half-done) rather than failing for good.
fn relock<T>(m: &Mutex<T>, fresh: impl FnOnce(&T) -> T) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(poisoned) => {
            let mut g = poisoned.into_inner();
            *g = fresh(&g);
            m.clear_poison();
            log::warn!("Phone remote: starting a reading afresh after a crash in it");
            g
        }
    }
}

fn capture(shared: &Shared) -> std::sync::MutexGuard<'_, crate::screencap::Capture> {
    relock(&shared.capture, crate::screencap::Capture::fresh)
}

/// The Live Screens reading: which screens there are and whether each has
/// a picture (taking a new one if the last is over most of a second old).
fn live_screens(shared: &Shared) -> Response {
    let listing = capture(shared).read();
    respond(200, "application/json", serde_json::to_vec(&listing).unwrap_or_default())
}

/// Screen `n`'s latest picture, or (`full`) one taken now at its full size.
fn screen_jpeg(shared: &Shared, n: usize, full: bool) -> Response {
    let mut c = capture(shared);
    match if full { c.full(n) } else { c.jpeg(n) } {
        Some(bytes) => respond(200, "image/jpeg", bytes),
        None => text(404, "No picture"),
    }
}

/// Between opening the screen capture and Playfield Size & Position's picture: the
/// first image Windows hands over can be one from before the table.
const FIT_SETTLE: Duration = Duration::from_millis(500);
/// A Playfield Size & Position picture this new is reused (the page asks every 5 s).
const FIT_REUSE: Duration = Duration::from_secs(3);

impl Snapshot {
    /// The table that Playfield Size & Position is about, if it is one.
    fn fit_target(&self) -> Option<crate::fit::Target> {
        self.target.clone().filter(|t| t.main_ini.is_some())
    }
}

fn fit_target(shared: &Shared) -> Option<crate::fit::Target> {
    shared.snapshot.lock().ok()?.fit_target()
}

fn backups() -> PathBuf {
    crate::exe_dir().join("backups")
}

/// Answers with `value` as JSON, or why not.
fn json_or<T: Serialize>(value: Result<T, String>) -> Response {
    match value {
        Ok(v) => respond(200, "application/json", serde_json::to_vec(&v).unwrap_or_default()),
        Err(why) => text(409, &why),
    }
}

/// Milliseconds since 1970: pictures are numbered by when they were taken.
fn millis(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64)
}

fn fit_jpeg(shared: &Shared, query: &str) -> Response {
    // The run's newest: another phone may have refreshed it since.
    match relock(&shared.fit, |_| None).as_ref().filter(|s| Some(s.run) == fit_run(query)) {
        Some(s) => respond(200, "image/jpeg", s.jpeg.clone()),
        None => text(404, "No picture"),
    }
}

fn unfit(why: &crate::fit::Unfit) -> Response {
    match why {
        crate::fit::Unfit::Old => text(422, "This table still has VPX's older kind of view"),
        crate::fit::Unfit::Other(why) => text(410, why),
    }
}

/// Before the table on the wheel is started: whether its view can be fitted
/// (answered as `fit_shot` would).
fn fit_check(shared: &Shared) -> Response {
    let Some(target) = fit_target(shared) else { return text(409, "Pick a VPX 10.8 or 10.9 table on the wheel first") };
    match crate::fit::view_of(&target) {
        Ok(_) => text(200, "OK"),
        Err(why) => unfit(&why),
    }
}

/// Playfield Size & Position's picker: the VPX tables on the wheel, also
/// while one is running.
fn fit_tables(shared: &Shared) -> Response {
    #[derive(Serialize)]
    struct Entry<'a> {
        table: String,
        title: &'a str,
    }
    let stops = shared.snapshot.lock().map(|s| s.tables.clone()).unwrap_or_default();
    let list: Vec<Entry> = stops.iter().map(|s| Entry { table: crate::tableopts::number(&s.table.path), title: &s.title }).collect();
    json_or(Ok(list))
}

/// A new picture of the running table, unless the last is only just taken
/// (two phones looking). The run's first picture reads the view it was
/// started with; the later ones keep it. "Gone" (410) means that view can't
/// be used, so neither can marks made on it; 422 that a start with a standard
/// view gets around it. Other refusals may pass.
fn fit_shot(shared: &Shared) -> Response {
    let running = |shared: &Shared| {
        let s = shared.snapshot.lock().ok()?;
        (s.state == "playing").then(|| Some((s.fit_target()?, s.since?))).flatten()
    };
    let Some((target, since)) = running(shared) else { return text(409, "No VPX 10.8 or 10.9 table is on the playfield") };
    let started = millis(since);
    let view = {
        let shot = relock(&shared.fit, |_| None);
        match shot.as_ref().filter(|s| s.of_run(&target, started)) {
            Some(s) => {
                if let Err(why) = s.check(since) {
                    return text(410, &why);
                }
                if millis(SystemTime::now()).saturating_sub(s.id) < FIT_REUSE.as_millis() as u64 {
                    return json_or(Ok(s.info(&backups())));
                }
                None
            }
            None => match crate::fit::running_view(&target, since) {
                Ok(v) => Some(v),
                Err(why) => return unfit(&why),
            },
        }
    };
    let taken = || -> Result<Vec<u8>, String> {
        let (n, upright) = capture(shared).playfield().ok_or("The cabinet has no playfield screen")?;
        if !upright {
            return Err("This only works with a playfield screen that stands upright for the player".into());
        }
        let mut jpeg = capture(shared).half_now(n);
        // Only just opened (or reopened, after a mode change): once more.
        // (Read first: the lock must be free again inside the `if`.)
        let age = capture(shared).age();
        if let Some(left) = age.and_then(|age| FIT_SETTLE.checked_sub(age)) {
            std::thread::sleep(left);
            jpeg = capture(shared).half_now(n);
        }
        let jpeg = jpeg.ok_or_else(|| match capture(shared).error() {
            Some(why) => format!("Can't capture the cabinet's screens: {why}"),
            None => "No picture of the playfield".into(),
        })?;
        // Closed or changed meanwhile: that may not be this table.
        if running(shared).is_none_or(|(t, _)| t != target) {
            return Err("The table closed".into());
        }
        Ok(jpeg)
    }();
    let jpeg = match taken {
        Ok(jpeg) => jpeg,
        Err(why) => return text(409, &why),
    };
    let now = millis(SystemTime::now());
    let mut shot = relock(&shared.fit, |_| None);
    // The settings may have been changed while the picture was taken.
    let good = match shot.as_ref().filter(|s| s.of_run(&target, started)) {
        Some(s) => s.check(since).map_err(crate::fit::Unfit::Other),
        None => crate::fit::running_view(&target, since).map(|_| ()),
    };
    if let Err(why) = good {
        return unfit(&why);
    }
    json_or((|| {
        match (shot.as_mut().filter(|s| s.of_run(&target, started)), view) {
            (Some(s), _) => (s.id, s.jpeg) = (now.max(s.id + 1), jpeg),
            (None, Some(view)) => *shot = Some(crate::fit::Shot::new(now, target.clone(), view, jpeg, &backups())),
            // Another table's picture took its place meanwhile.
            (None, None) => return Err("The table closed".into()),
        }
        shot.as_ref().map(|s| s.info(&backups())).ok_or_else(|| "No picture".into())
    })())
}

fn fit_apply(shared: &Shared, query: &str) -> Response {
    let num = |key: &str| query_value(query, key).and_then(|v| v.parse::<f64>().ok());
    let (Some(top), Some(bottom), Some(stretch)) = (num("top"), num("bottom"), num("stretch")) else { return text(400, "Bad edges") };
    let run = fit_run(query);
    let mut shot = relock(&shared.fit, |_| None);
    let Some((state, target, since)) = shared.snapshot.lock().ok().map(|s| (s.state, s.fit_target(), s.since)) else { return text(409, "The cabinet is busy") };
    // On the wheel, the last run's picture still counts. While a table is
    // up, only a picture of this very run does.
    let shot = shot.as_mut().filter(|s| Some(s.run) == run).filter(|s| match (since, &target) {
        (Some(t), Some(target)) => s.of_run(target, millis(t)),
        (None, _) => state == "menu",
        _ => false,
    });
    let Some(s) = shot else { return text(409, "That run of the table is over: wait for its new picture") };
    if let Some(Err(why)) = since.map(|t| s.check(t)) {
        return text(410, &why);
    }
    let target = s.target.clone();
    let done = noting_change(shared, &target, || s.apply(&backups(), top, bottom, stretch));
    s.wrote();
    json_or(done)
}

/// The run (`run=`) a request's picture or marks belong to.
fn fit_run(query: &str) -> Option<u64> {
    query_value(query, "run")?.parse().ok()
}

fn fit_undo(shared: &Shared) -> Response {
    let Some(target) = fit_target(shared) else { return text(409, "Pick a VPX 10.8 or 10.9 table on the wheel first") };
    json_or(changing_settings(shared, &target, || crate::fit::undo(&backups(), &target)))
}

/// Runs `change`, which writes `target`'s settings file, without spoiling
/// Playfield Size & Position's picture of a running table.
fn changing_settings<T>(shared: &Shared, target: &crate::fit::Target, change: impl FnOnce() -> T) -> T {
    let mut shot = relock(&shared.fit, |_| None);
    let ours = shot.as_ref().zip(shared.snapshot.lock().ok().and_then(|s| s.since)).is_some_and(|(s, since)| s.of_run(target, millis(since)) && s.check(since).is_ok());
    let done = noting_change(shared, target, change);
    // Only if the run's view was still good: this doesn't make up for a
    // change made in VPX. Even if it failed: it may have got as far as the
    // settings file.
    if let Some(s) = shot.as_mut().filter(|_| ours) {
        s.wrote();
    }
    done
}

/// A running table's settings file as it was before the page first changed
/// it, so the page can say that a restart is due.
struct Edited {
    table: PathBuf,
    since: SystemTime,
    before: Vec<Vec<u8>>,
    /// The file isn't what the table started with (Undo can bring it back).
    differs: bool,
}

impl Edited {
    /// Whether this is about the run of `table` that started at `since`
    /// (worked out afresh for each snapshot, so not to the millisecond).
    fn of_run(&self, table: &std::path::Path, since: SystemTime) -> bool {
        let apart = since.duration_since(self.since).unwrap_or_else(|e| e.duration());
        self.table == table && apart < Duration::from_secs(2)
    }
}

/// What a settings file says, without what means nothing to VPX: blank
/// lines, and sections with nothing in them (Undo leaves the one it emptied).
fn settings_in(ini: &[u8]) -> Vec<Vec<u8>> {
    let (mut out, mut section): (Vec<Vec<u8>>, Option<&[u8]>) = (Vec::new(), None);
    for line in ini.split(|&b| b == b'\n').map(<[u8]>::trim_ascii).filter(|l| !l.is_empty()) {
        if line.starts_with(b"[") {
            section = Some(line);
        } else {
            out.extend(section.take().map(<[u8]>::to_vec));
            out.push(line.to_vec());
        }
    }
    out
}

/// Runs `change`, which writes `target`'s settings file, and remembers
/// whether the running table now needs a restart to show it.
fn noting_change<T>(shared: &Shared, target: &crate::fit::Target, change: impl FnOnce() -> T) -> T {
    let rom = || crate::pinmame::rom(shared.options.read(&target.table).ok()?.rom.as_deref()?);
    let rom = if target.table.format == rp_config::options::Format::V10_8 { rom() } else { None };
    let read = || {
        let mut all = settings_in(&std::fs::read(target.table.ini()).unwrap_or_default());
        // Kept elsewhere, and also read only as the table starts.
        all.extend(rom.as_deref().map(|r| format!("{:?}", crate::pinmame::volume(r)).into_bytes()));
        all
    };
    let before = read();
    let done = change();
    let since = shared.snapshot.lock().ok().filter(|s| s.target.as_ref() == Some(target)).and_then(|s| s.since);
    let Some(since) = since else { return done };
    let after = read();
    let mut edited = relock(&shared.edited, |_| None);
    match edited.as_mut().filter(|e| e.of_run(&target.table.path, since)) {
        Some(e) => e.differs = e.before != after,
        None => *edited = Some(Edited { table: target.table.path.clone(), since, differs: before != after, before }),
    }
    done
}

/// Whether the running table was changed from the page and hasn't been
/// restarted since.
fn restart_due(shared: &Shared, snap: &Snapshot) -> bool {
    let (Some(target), Some(since)) = (&snap.target, snap.since) else { return false };
    relock(&shared.edited, |_| None).as_ref().is_some_and(|e| e.differs && e.of_run(&target.table.path, since))
}

/// The table Table Options is about, and whether it's up (or on its way).
fn options_target(shared: &Shared) -> Option<(crate::fit::Target, bool)> {
    let s = shared.snapshot.lock().ok()?;
    Some((s.target.clone()?, s.state != "menu"))
}

fn options_info(shared: &Shared) -> Response {
    let Some((target, _)) = options_target(shared) else { return text(409, "Pick a VPX 10.8 or 10.9 table on the wheel first") };
    let options = shared.options.read(&target.table);
    json_or(options.and_then(|o| crate::tableopts::info(&backups(), &target, &o)))
}

/// The pickers of Table Options and ROM Service Menu: the VPX tables on the
/// wheel, which have options (`some`) and which have a menu (`service`).
fn options_tables(shared: &Shared) -> Response {
    #[derive(Serialize)]
    struct Entry<'a> {
        table: String,
        title: &'a str,
        some: bool,
        service: bool,
    }
    let stops = shared.snapshot.lock().map(|s| s.tables.clone()).unwrap_or_default();
    // The page asks again in a moment, and then most of it is known.
    let _one = match shared.listing.try_lock() {
        Ok(one) => one,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return text(503, "Still reading the tables"),
    };
    let mut list = Vec::with_capacity(stops.len());
    for s in stops.iter() {
        // The first time, this reads every table's script: not during a game.
        if shared.snapshot.lock().is_ok_and(|s| s.state != "menu") {
            return text(409, "A table is running");
        }
        list.push(Entry {
            table: crate::tableopts::number(&s.table.path),
            title: &s.title,
            some: shared.options.has_options(&s.table),
            // (Just read, so known.)
            service: shared.options.read(&s.table).is_ok_and(|o| o.service.is_some()),
        });
    }
    json_or(Ok(list))
}

/// Next and Previous on Table Options: turns the cabinet's wheel to the
/// nearest table that way whose script has options.
fn options_step(shared: &Shared, query: &str, tx: &Sender<Queued>) -> Response {
    let Some((at, tables)) = shared.snapshot.lock().ok().filter(|s| s.state == "menu").map(|s| (s.at, s.tables.clone())) else {
        return text(409, "A table is running");
    };
    let found = crate::tableopts::step_order(&tables, at, query_value(query, "dir") != Some("prev")).into_iter().find(|t| shared.options.has_options(t));
    match found {
        Some(table) => run_command(Command::ShowTable(crate::tableopts::number(&table.path)), tx, shared.wake.as_ref()),
        None => text(409, "No other table on this wheel has options"),
    }
}

/// The table a change is for: refused if the cabinet has moved on to another.
fn options_change(shared: &Shared, query: &str, change: impl FnOnce(&crate::fit::Target, bool) -> Result<crate::tableopts::Change, String>) -> Response {
    let Some((target, running)) = options_target(shared).filter(|(t, _)| query_value(query, "table") == Some(crate::tableopts::number(&t.table.path).as_str())) else {
        return text(409, "The cabinet is on another table now");
    };
    json_or(changing_settings(shared, &target, || change(&target, running)))
}

/// What a Save changes: `o.<key>=<number>` for each (its key percent-encoded).
fn wanted(query: &str) -> Option<Vec<(String, f64)>> {
    let list: Option<Vec<_>> = query.split('&').filter_map(|kv| kv.strip_prefix("o.")).map(|kv| kv.split_once('=').and_then(|(k, v)| Some((percent_decoded(k)?, v.parse().ok()?)))).collect();
    list.filter(|w| !w.is_empty())
}

/// What the table's script says. One that can't be read (that's logged)
/// doesn't take the volumes away.
fn sound_options(shared: &Shared, target: &crate::fit::Target) -> Arc<rp_config::options::Options> {
    shared.options.read(&target.table).unwrap_or_else(|_| Arc::new(rp_config::options::Options { music: true, ..Default::default() }))
}

/// Table Sound & Volume: the table's volumes, and its script's sound options.
fn sound_info(shared: &Shared) -> Response {
    let Some((target, _)) = options_target(shared) else { return text(409, "Pick a VPX 10.8 or 10.9 table on the wheel first") };
    let options = sound_options(shared, &target);
    json_or(crate::sound::info(&backups(), &target, &options))
}

/// ROM Service Menu: which buttons work the game's own menu, if the table has
/// one, and whether tables with the same ROM share what's set there.
#[derive(Debug, Serialize)]
struct ServiceInfo {
    table: String,
    kind: Option<&'static str>,
    shared: bool,
}

fn service_info(shared: &Shared) -> Response {
    let Some((target, _)) = options_target(shared) else { return text(409, "Pick a VPX 10.8 or 10.9 table on the wheel first") };
    let (options, format) = (sound_options(shared, &target), target.table.format);
    json_or(Ok(ServiceInfo {
        table: crate::tableopts::number(&target.table.path),
        kind: crate::sound::service_buttons(&options, format),
        shared: format == rp_config::options::Format::V10_8 && options.game == rp_config::options::Game::PinMame,
    }))
}

fn sound_save(shared: &Shared, query: &str) -> Response {
    let Some(wanted) = wanted(query) else { return text(400, "Bad settings") };
    options_change(shared, query, |target, running| {
        let options = sound_options(shared, target);
        crate::sound::save(&backups(), target, &options, &wanted, running)
    })
}

fn options_save(shared: &Shared, query: &str) -> Response {
    let Some(wanted) = wanted(query) else { return text(400, "Bad options") };
    options_change(shared, query, |target, running| {
        let options = shared.options.read(&target.table)?;
        crate::tableopts::save(&backups(), &target.table, &options, &wanted, running)
    })
}

/// `%20` and the like as text; `None` when that makes no sense.
fn percent_decoded(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let digit = |b: Option<u8>| char::from(b?).to_digit(16);
            (digit(bytes.next())? * 16 + digit(bytes.next())?) as u8
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}

fn options_undo(shared: &Shared, query: &str) -> Response {
    options_change(shared, query, |target, running| crate::tableopts::undo(&backups(), &target.table, running))
}

/// How many of the installed version's newest CHANGELOG sections the What's
/// New page shows.
const NEWS_VERSIONS: usize = 10;

/// The What's New page: an update's notes (if one is on offer), then this
/// version's and the ones before it, newest first.
fn news(shared: &Shared) -> Response {
    #[derive(Serialize)]
    struct News<'a> {
        update: &'a [crate::news::Notes],
        versions: Vec<crate::news::Notes>,
        releases: String,
        installed: &'static str,
    }
    let (update, releases) = shared.settings.lock().map(|s| (s.update_notes.clone(), s.releases_url.clone())).unwrap_or_default();
    let body = News { update: &update, versions: crate::news::changelog(NEWS_VERSIONS), releases, installed: env!("CARGO_PKG_VERSION") };
    respond(200, "application/json", serde_json::to_vec(&body).unwrap_or_default())
}

/// `pid=123` (one process) or `pid=all` (`Some(None)`).
fn kill_target(query: &str) -> Option<Option<u32>> {
    match query_value(query, "pid")? {
        "all" => Some(None),
        n => n.parse().ok().map(Some),
    }
}

fn kill(target: Option<u32>, shared: &Shared) -> Response {
    let ended = rp_launch::end_processes(target, KILLABLE, ENGINES, rp_launch::CLOSE_GRACE);
    // The page reads again straight after: don't answer from before the kill.
    if let Ok(mut load) = shared.load.lock() {
        load.stale();
    }
    if ended.is_empty() {
        let running = rp_launch::processes_named(KILLABLE).iter().any(|p| target.is_none_or(|t| p.pid == t));
        return if running { text(500, "Couldn't end it (it runs as administrator)") } else { text(409, "Not running any more") };
    }
    let names: Vec<String> = ended.iter().map(|e| if e.forced { format!("{} (forced)", e.process.name) } else { e.process.name.clone() }).collect();
    log::warn!("Phone remote: ended {}", names.join(", "));
    text(200, &names.join(", "))
}

fn command_of(path: &str, query: &str) -> Option<Command> {
    // Setting names and values are short words and numbers.
    // A leading '-' too: the made-up "VPX 10.9" playlist's id is -109.
    let word = |s: &str| {
        let body = s.strip_prefix('-').unwrap_or(s);
        !body.is_empty() && s.len() <= 24 && body.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    match path {
        "/api/exit" => Some(Command::Exit),
        "/api/restart" => Some(Command::Restart),
        "/api/shutdown" => Some(Command::Shutdown),
        "/api/fit/restart" => Some(Command::RestartTable { table: query_value(query, "table").map(str::to_string), smaller: query_value(query, "smaller") == Some("1") }),
        "/api/fit/start" => Some(Command::StartTable { table: query_value(query, "table")?.to_string(), smaller: query_value(query, "smaller") == Some("1") }),
        "/api/press" => match query_value(query, "button")? {
            "exit" => Some(Command::ExitGame),
            name => crate::tablekeys::TableButton::from_name(name).map(Command::Press),
        },
        "/api/menu" => Some(Command::Menu(match query_value(query, "button")? {
            "start" => crate::input::Action::Start,
            "left" => crate::input::Action::Prev,
            "right" => crate::input::Action::Next,
            "lmagna" => crate::input::Action::LetterPrev,
            "rmagna" => crate::input::Action::LetterNext,
            _ => return None,
        })),
        "/api/hold" => {
            let button = crate::tablekeys::TableButton::from_name(query_value(query, "button")?).filter(|b| b.can_hold())?;
            match query_value(query, "down")? {
                "1" => Some(Command::Hold(button, HoldOp::Press)),
                "2" => Some(Command::Hold(button, HoldOp::Refresh)),
                "0" => Some(Command::Hold(button, HoldOp::Release)),
                _ => None,
            }
        }
        "/api/set" => {
            let (key, value) = (query_value(query, "key")?, query_value(query, "value")?);
            (word(key) && word(value)).then(|| Command::Set(key.to_string(), value.to_string()))
        }
        _ => None,
    }
}

/// Hands a command to the menu thread and waits for its answer.
fn run_command(cmd: Command, tx: &Sender<Queued>, wake: Option<&Waker>) -> Response {
    let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
    if tx.send(((cmd, reply_tx), std::time::Instant::now())).is_err() {
        return text(503, "Rusty Popper is closing");
    }
    if let Some(wake) = wake {
        wake();
    }
    match reply_rx.recv_timeout(REPLY_WAIT) {
        Ok(Ok(())) => text(200, "OK"),
        Ok(Err(why)) => text(409, &why),
        Err(_) => text(503, "Rusty Popper didn't answer"),
    }
}

/// The value of `key` in a query string (no percent-decoding: PINs are plain).
fn query_value<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
}

/// Whether a request from `peer`, arriving on this machine's address `local`,
/// comes from this network (or this machine).
fn is_local(peer: IpAddr, local: Option<IpAddr>) -> bool {
    match peer {
        // 100.64.0.0/10 is Tailscale's range, but also internet providers'
        // carrier-grade NAT, shared with their other customers: only answered
        // when it arrives on an address of ours in that range too (a Tailscale
        // address), never on the home network's.
        IpAddr::V4(v4) => {
            v4.is_private() || v4.is_loopback() || v4.is_link_local() || (is_cgnat(v4) && local.is_some_and(|l| matches!(l.to_canonical(), IpAddr::V4(l) if is_cgnat(l))))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local(IpAddr::V4(v4), local);
            }
            let seg = v6.segments()[0];
            v6.is_loopback() || (seg & 0xfe00) == 0xfc00 || (seg & 0xffc0) == 0xfe80
        }
    }
}

/// 100.64.0.0/10: carrier-grade NAT, which Tailscale also uses.
fn is_cgnat(v4: Ipv4Addr) -> bool {
    v4.octets()[0] == 100 && (v4.octets()[1] & 0xC0) == 64
}

/// Whether the Host header names this machine: an IP address, localhost, the
/// configured `address`, or the computer's name (bare, or in a home-network
/// domain). Any other name pointing here (DNS rebinding) is turned away.
fn host_ok(host: &str, address: Option<&str>) -> bool {
    host_ok_for(host, &std::env::var("COMPUTERNAME").unwrap_or_default(), address)
}

fn host_ok_for(host: &str, computer: &str, address: Option<&str>) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        // [v6]:port
        return rest.split(']').next().is_some_and(|ip| ip.parse::<std::net::Ipv6Addr>().is_ok());
    } else {
        host.rsplit_once(':').map_or(host, |(h, port)| if port.chars().all(|c| c.is_ascii_digit()) { h } else { host })
    };
    if name.parse::<Ipv4Addr>().is_ok() || name.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if address.is_some_and(|a| a.trim().eq_ignore_ascii_case(name)) {
        return true;
    }
    let (first, domain) = name.split_once('.').unwrap_or((name, ""));
    // Home-network domains: the usual ones, Fritz!Box routers' and Tailscale's
    // (<name>.<tailnet>.ts.net). Others can be set as `address`.
    let home_domain = ["", "local", "lan", "home", "home.arpa", "localdomain", "internal", "fritz.box"].iter().any(|d| domain.eq_ignore_ascii_case(d))
        || domain.to_ascii_lowercase().ends_with(".ts.net");
    !computer.is_empty() && first.eq_ignore_ascii_case(computer) && home_domain
}

/// The host the QR code links to: the configured one, else this machine's
/// LAN address.
fn host_for(address: Option<&str>) -> String {
    match address.map(str::trim).filter(|a| !a.is_empty()) {
        Some(a) => a.to_string(),
        None => lan_ip().map_or_else(|| "localhost".into(), |ip| ip.to_string()),
    }
}

/// This machine's address on the network the default route uses. Connecting
/// a UDP socket sends nothing; it only picks the outgoing interface.
fn lan_ip() -> Option<IpAddr> {
    ["8.8.8.8:80", "192.168.1.1:80", "192.168.0.1:80", "10.0.0.1:80", "172.16.0.1:80"].iter().find_map(|target| {
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect(target).ok()?;
        let ip = s.local_addr().ok()?.ip();
        (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
    })
}

fn make_url(host: &str, port: u16, pin: Option<&str>) -> String {
    let host = if host.contains(':') && !host.starts_with('[') { format!("[{host}]") } else { host.to_string() };
    match pin {
        Some(p) => format!("http://{host}:{port}/?pin={p}"),
        None => format!("http://{host}:{port}/"),
    }
}

/// The QR code for `text` as an RGBA image, one pixel per module with a
/// thin white border (two modules: phones read that fine, and it keeps the
/// code small). Drawn scaled up without smoothing.
pub fn qr_rgba(text: &str) -> Option<(Vec<u8>, usize)> {
    use qrcodegen::{QrCode, QrCodeEcc};
    let qr = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let border = 2;
    let n = qr.size() as usize + 2 * border;
    let mut rgba = Vec::with_capacity(n * n * 4);
    for y in 0..n as i32 {
        for x in 0..n as i32 {
            let dark = qr.get_module(x - border as i32, y - border as i32);
            let v = if dark { 0 } else { 255 };
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    Some((rgba, n))
}

/// Where the wheel-image counter starts: different for every start, so a
/// page left open across a restart can't mistake the new game's number for
/// the old one's.
fn first_image_version() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_secs()) * 1000
}

/// The part of a URL to print under the QR code: host and port.
pub fn short_url(url: &str) -> &str {
    let s = url.strip_prefix("http://").unwrap_or(url);
    s.split('/').next().unwrap_or(s)
}

/// What the menu publishes, by state number (the first half of a publish key).
pub const MENU: u8 = 0;
pub const LAUNCHING: u8 = 1;
pub const PLAYING: u8 = 2;
pub const EXITING: u8 = 3;
pub const OTHER: u8 = 4;

impl Remote {
    /// Bumped when the page's address changes (the QR code must be redrawn).
    pub fn url_version(&self) -> u64 {
        self.shared.url_version.load(Ordering::Relaxed)
    }
}

impl crate::App {
    /// Turns the phone remote on or off (from Options, or at start).
    pub(crate) fn set_remote(&mut self, on: bool, wait: Duration) {
        self.remote_cfg.enabled = on;
        self.remote_error = None;
        if !on {
            self.remote = None;
            if let Some(g) = self.gfx.as_mut() {
                if let Some(q) = g.qr.take() {
                    g.canvas.delete_image(q.img);
                }
            }
            return;
        }
        if self.remote.is_some() {
            return;
        }
        // It could be missing its PIN: not without it.
        if self.remote_cfg.unreadable {
            log::warn!("Phone remote: not started, [remote] in rusty-popper.toml couldn't be read");
            self.remote_error = Some("[remote] unreadable".into());
            return;
        }
        let c = &self.remote_cfg;
        let waker = self.waker.clone();
        match Remote::start(c.port, c.pin.clone(), c.address.clone(), wait, Some(Box::new(move || waker.wake()))) {
            Ok(r) => {
                r.set_screens(self.live_screens());
                self.remote = Some(r);
            }
            Err(e) => {
                log::warn!("Phone remote: {e:#}");
                let pin_bad = e.chain().any(|c| c.to_string().contains("PIN"));
                self.remote_error = Some(if pin_bad { "PIN: letters and digits only".into() } else { format!("port {} busy", c.port) });
            }
        }
    }

    /// The cabinet's screens for Live Screens, the playfield first, then the
    /// rest from the top of the cabinet down,
    /// each turned to face someone looking at it: the playfield as the menu
    /// faces the player, the others undoing Popper's rotation.
    fn live_screens(&self) -> Vec<crate::screencap::LiveScreen> {
        use rp_config::Slot;
        let order = [(Slot::PlayField, "Playfield"), (Slot::Topper, "Topper"), (Slot::BackGlass, "Backglass"), (Slot::Dmd, "DMD"), (Slot::FullDmd, "Full DMD")];
        order
            .iter()
            .filter_map(|&(slot, name)| {
                let s = self.screens.iter().find(|s| s.slot == slot)?;
                let shown = s.rotation + if slot == Slot::PlayField { self.ui_rotation() } else { 0 };
                Some(crate::screencap::LiveScreen { name, x: s.x, y: s.y, w: s.width, h: s.height, turn: (360 - shown).rem_euclid(360) })
            })
            .collect()
    }

    /// Carries out the page's commands. Runs every tick, also during a game.
    pub(crate) fn poll_remote(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        self.take_remote_commands(el);
        // A flipper held from the phone lets go once the phone stops saying
        // it's still held (it dropped off Wi-Fi, say), or the game ends.
        // After the commands, so a "still held" that was waiting counts.
        self.release_holds(false);
        self.restart_table_when_closed();
    }

    fn take_remote_commands(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        let Some(r) = self.remote.as_mut() else { return };
        let requests: Vec<Request> = std::iter::from_fn(|| r.try_recv()).collect();
        // The page's Settings card: a couple of times a second is plenty,
        // and at once after a change (published after the commands below).
        let changed = requests.iter().any(|(c, _)| matches!(c, Command::Set(..)));
        let due = r.settings_due() || changed;
        for (cmd, reply) in requests {
            // Flipper presses log their own edges, not every "still held".
            if !matches!(cmd, Command::Hold(..)) {
                log::info!("Phone remote: {cmd:?}");
            }
            match cmd {
                Command::Set(key, value) => {
                    let _ = reply.send(self.set_from_remote(&key, &value));
                    // A submenu open on the cabinet may have lost rows.
                    self.clamp_menu();
                }
                // Leaving mid-game would skip the emulator's close-down script.
                Command::Exit if self.playing.is_some() => {
                    let _ = reply.send(Err("A game is running. Close it first.".into()));
                }
                Command::Exit => {
                    let _ = reply.send(Ok(()));
                    el.exit();
                }
                Command::Press(button) => {
                    let _ = reply.send(self.press_table_button(button));
                }
                Command::ExitGame => {
                    // Not to be started again after all.
                    self.restart_table = None;
                    let _ = reply.send(self.exit_game_from_remote());
                }
                // Only on the menu: during a game the real buttons belong to
                // the table, and a tap meant for the wheel mustn't close it.
                Command::Menu(_) | Command::StartTable { .. } | Command::ShowTable(_) if self.playing.is_some() => {
                    let _ = reply.send(Err("A game is running".into()));
                }
                // A table another program started (VPin Studio, say): the
                // menu has stepped aside and mustn't launch one on top.
                Command::Menu(_) | Command::StartTable { .. } | Command::ShowTable(_) if self.aside.is_some() => {
                    let _ = reply.send(Err("A table is running".into()));
                }
                Command::Menu(action) => {
                    self.act(el, action);
                    let _ = reply.send(Ok(()));
                }
                Command::ShowTable(table) => {
                    let _ = reply.send(self.show_table(&table).map(|_| ()));
                }
                Command::StartTable { table, smaller } => {
                    let _ = reply.send(self.start_table_from_remote(&table, smaller));
                }
                Command::RestartTable { table, smaller } => {
                    let _ = reply.send(self.restart_table_from_remote(table.as_deref(), smaller));
                }
                Command::Hold(button, op) => {
                    let _ = reply.send(self.hold_table_button(button, op));
                }
                Command::Restart | Command::Shutdown => {
                    let flag = if cmd == Command::Restart { "/r" } else { "/s" };
                    match self.playing.as_mut() {
                        // Close the game properly first (its close script, the
                        // play statistics); return_from_game then powers off.
                        Some(p) => {
                            let _ = reply.send(Ok(()));
                            log::info!("Phone remote: closing the game before {flag}");
                            p.ctl.request_stop();
                            p.stop_pressed = Some(std::time::Instant::now());
                            self.pending_power = Some((flag, std::time::Instant::now()));
                        }
                        // Answered before shutdown.exe runs: waiting for it
                        // could outlast the page's wait, and the page would
                        // say it failed while the cabinet powers off. A
                        // failure shows as a notice on the cabinet instead.
                        None => {
                            let _ = reply.send(Ok(()));
                            let _ = self.power_off(el, flag);
                        }
                    }
                }
            }
        }
        if due {
            let view = self.settings_view();
            if let Some(r) = self.remote.as_mut() {
                r.publish_settings(view);
            }
        }
    }

    /// Tells the page what's on screen: `state` (MENU, PLAYING, ...) and the
    /// item it's about. Cheap when nothing changed.
    pub(crate) fn publish_remote(&mut self, state: u8, index: Option<usize>, since: Option<std::time::Instant>, note: Option<&str>) {
        if self.remote.is_none() {
            return;
        }
        // Without an item, the note tells snapshots apart.
        let key = index.unwrap_or_else(|| note.map_or(usize::MAX, |n| n.bytes().fold(5381usize, |h, b| h.wrapping_mul(33) ^ b as usize)));
        if self.problem.as_ref().is_some_and(|(_, at)| at.elapsed() >= crate::PROBLEM_SECS) {
            self.problem = None;
        }
        let problem = self.problem.as_ref().map(|(text, _)| text.clone());
        let problem_key = self.problem.as_ref().map_or(0, |(text, _)| text.bytes().fold(5381u64, |h, b| h.wrapping_mul(33) ^ b as u64) | 1);
        let Some(r) = self.remote.as_mut() else { return };
        let lib = &self.lib;
        let view = &self.view;
        // The same game in another playlist has other neighbours.
        let place = problem_key.wrapping_mul(31) ^ self.playlist as u64;
        r.publish((state, key, place), || {
            let item = index.and_then(|i| lib.items.get(i));
            let (game, note) = match item.map(|it| (it, &it.kind)) {
                Some((it, crate::Kind::Game { game, emu })) => (
                    Some(GameInfo {
                        title: it.title.clone(),
                        emulator: emu.name.clone(),
                        manufacturer: game.manufacturer.clone(),
                        year: game.year,
                        tags: game.tags.clone(),
                        rating: game.rating,
                    }),
                    None,
                ),
                Some((it, crate::Kind::Back(_))) => (None, Some(it.title.clone())),
                Some((it, _)) => (None, Some(format!("Playlist: {}", it.title))),
                None => (None, note.map(str::to_string)),
            };
            let state = match state {
                LAUNCHING => "launching",
                PLAYING => "playing",
                EXITING => "exiting",
                OTHER => "other",
                _ => "menu",
            };
            // A VPX table's options and edges can be changed from the page.
            let target = item.and_then(|it| {
                let table = it.table.clone()?;
                Some(crate::fit::Target { title: it.title.clone(), main_ini: table.main_ini(), table })
            });
            let tables = view.iter().enumerate().filter_map(|(at, &i)| Some(crate::tableopts::Stop { at, title: lib.items[i].title.clone(), table: lib.items[i].table.clone()? })).collect();
            Snapshot {
                state,
                fit: target.as_ref().is_some_and(|t| t.main_ini.is_some()),
                opts: target.is_some(),
                table: target.as_ref().map(|t| crate::tableopts::number(&t.table.path)),
                at: view.iter().position(|&i| Some(i) == index).unwrap_or(0),
                tables: Arc::new(tables),
                target,
                wheel_png: item.and_then(|it| it.wheel_png.clone()),
                game,
                note,
                problem,
                since: since.map(|t| SystemTime::now() - t.elapsed()),
                ..Default::default()
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_names_come_percent_encoded() {
        assert_eq!(percent_decoded("Cab%20-%205%25%20%28a%26b%29").as_deref(), Some("Cab - 5% (a&b)"));
        assert_eq!(percent_decoded("Free_Play").as_deref(), Some("Free_Play"));
        assert_eq!((percent_decoded("a%2"), percent_decoded("a%zz"), percent_decoded("%ff")), (None, None, None));
    }

    #[test]
    fn an_undone_option_leaves_the_same_settings() {
        let own = b"[TableOverride]\r\nViewCabScaleX = 1.0";
        let saved = rp_config::view::edit_ini(own, "TableOption", &[("LUT", Some("2"))]).unwrap();
        assert_ne!(settings_in(own), settings_in(&saved));
        let undone = rp_config::view::edit_ini(&saved, "TableOption", &[("LUT", None)]).unwrap();
        assert_eq!(settings_in(own), settings_in(&undone));
        assert_eq!(settings_in(b""), settings_in(b"[TableOption]\r\n"));
    }

    #[test]
    fn only_lan_addresses() {
        let home: Option<IpAddr> = Some("192.168.1.20".parse().unwrap());
        for ok in ["192.168.1.20", "10.0.0.5", "172.16.3.4", "127.0.0.1", "169.254.1.1", "::1", "fe80::1", "fd00::5", "::ffff:192.168.1.9"] {
            assert!(is_local(ok.parse().unwrap(), home), "{ok}");
        }
        for bad in ["8.8.8.8", "172.32.0.1", "2001:db8::1", "::ffff:1.1.1.1"] {
            assert!(!is_local(bad.parse().unwrap(), home), "{bad}");
        }
        // 100.64.0.0/10 only on a Tailscale address of ours, not from the
        // provider's carrier-grade NAT to the home network's address.
        let tailscale: Option<IpAddr> = Some("100.101.102.103".parse().unwrap());
        for peer in ["100.64.0.1", "100.127.255.254", "::ffff:100.100.1.1"] {
            assert!(is_local(peer.parse().unwrap(), tailscale), "{peer} on tailscale");
            assert!(!is_local(peer.parse().unwrap(), home), "{peer} on the home network");
            assert!(!is_local(peer.parse().unwrap(), None), "{peer} with no local address");
        }
        assert!(is_local("100.64.0.1".parse().unwrap(), Some("::ffff:100.64.0.9".parse().unwrap())), "mapped local address");
        assert!(!is_local("100.128.0.1".parse().unwrap(), tailscale), "just outside 100.64.0.0/10");
    }

    #[test]
    fn host_must_name_this_machine() {
        assert!(host_ok_for("192.168.1.20:8642", "GAMING", None));
        assert!(host_ok_for("localhost:8642", "GAMING", None));
        assert!(host_ok_for("gaming:8642", "GAMING", None));
        assert!(host_ok_for("gaming.lan", "GAMING", None));
        assert!(host_ok_for("gaming.fritz.box:8642", "GAMING", None));
        assert!(host_ok_for("gaming.tail1234.ts.net:8642", "GAMING", None));
        assert!(!host_ok_for("gaming.ts.net.evil.com", "GAMING", None));
        assert!(host_ok_for("[fe80::1]:8642", "GAMING", None));
        assert!(host_ok_for("pinball.lan:8642", "DESKTOP-XYZ", Some("pinball.lan")));
        assert!(!host_ok_for("gaming.evil.com:8642", "GAMING", None));
        assert!(!host_ok_for("evil.example.com:8642", "GAMING", None));
        assert!(!host_ok_for("", "GAMING", None));
        assert!(!host_ok_for("gaming", "", None));
    }

    #[test]
    fn pin_from_query() {
        assert_eq!(query_value("pin=1234", "pin"), Some("1234"));
        assert_eq!(query_value("a=1&pin=77", "pin"), Some("77"));
        assert_eq!(query_value("pinx=1", "pin"), None);
        assert_eq!(query_value("", "pin"), None);
    }

    #[test]
    fn urls() {
        assert_eq!(make_url("192.168.1.20", 8642, None), "http://192.168.1.20:8642/");
        assert_eq!(make_url("192.168.1.20", 8642, Some("42")), "http://192.168.1.20:8642/?pin=42");
        assert_eq!(make_url("fe80::1", 80, None), "http://[fe80::1]:80/");
        assert_eq!(short_url("http://192.168.1.20:8642/?pin=42"), "192.168.1.20:8642");
        assert_eq!(command_of("/api/shutdown", ""), Some(Command::Shutdown));
        assert_eq!(command_of("/api/format", ""), None);
        assert_eq!(command_of("/api/fit/start", "table=12&smaller=1"), Some(Command::StartTable { table: "12".into(), smaller: true }));
        assert_eq!(command_of("/api/fit/start", "smaller=1"), None);
        assert_eq!(command_of("/api/press", "button=coin"), Some(Command::Press(crate::tablekeys::TableButton::Coin)));
        assert_eq!(command_of("/api/press", "button=exit"), Some(Command::ExitGame));
        assert_eq!(command_of("/api/press", "button=quit"), None);
        assert_eq!(command_of("/api/menu", "button=start"), Some(Command::Menu(crate::input::Action::Start)));
        assert_eq!(command_of("/api/menu", "pin=1&button=left"), Some(Command::Menu(crate::input::Action::Prev)));
        assert_eq!(command_of("/api/menu", "button=right"), Some(Command::Menu(crate::input::Action::Next)));
        assert_eq!(command_of("/api/menu", "button=lmagna"), Some(Command::Menu(crate::input::Action::LetterPrev)));
        assert_eq!(command_of("/api/menu", "button=rmagna"), Some(Command::Menu(crate::input::Action::LetterNext)));
        assert_eq!(command_of("/api/menu", "button=exit"), None);
        assert_eq!(command_of("/api/hold", "button=lflip&down=1"), Some(Command::Hold(crate::tablekeys::TableButton::LeftFlipper, HoldOp::Press)));
        assert_eq!(command_of("/api/hold", "button=lflip&down=2"), Some(Command::Hold(crate::tablekeys::TableButton::LeftFlipper, HoldOp::Refresh)));
        assert_eq!(command_of("/api/hold", "pin=1&button=rflip&down=0"), Some(Command::Hold(crate::tablekeys::TableButton::RightFlipper, HoldOp::Release)));
        assert_eq!(command_of("/api/hold", "button=start&down=1"), None);
        assert_eq!(command_of("/api/hold", "button=lflip&down=3"), None);
        assert_eq!(command_of("/api/hold", "button=lflip"), None);
        assert_eq!(command_of("/api/menu", ""), None);
        assert_eq!(command_of("/api/press", ""), None);
        assert_eq!(command_of("/api/set", "pin=1&key=volume&value=40"), Some(Command::Set("volume".into(), "40".into())));
        assert_eq!(command_of("/api/set", "key=volume&value=4%200"), None);
        // The "VPX 10.9" playlist's id is negative.
        assert_eq!(command_of("/api/set", "key=attract_playlist&value=-109"), Some(Command::Set("attract_playlist".into(), "-109".into())));
        assert_eq!(command_of("/api/set", "key=attract_playlist&value=-"), None);
        assert_eq!(command_of("/api/set", "key=attract_playlist&value=1-2"), None);
        assert_eq!(command_of("/api/set", "key=volume"), None);
        assert_eq!(kill_target("pin=1&pid=4242"), Some(Some(4242)));
        assert_eq!(kill_target("pid=all"), Some(None));
        assert_eq!(kill_target("pid=-1"), None);
        assert_eq!(kill_target(""), None);
    }

    #[test]
    fn killable_names() {
        let killable = |n: &str| KILLABLE.iter().any(|p| n.to_lowercase().starts_with(p));
        for ok in ["VPinballX64.exe", "Future Pinball.exe", "PinUpMenu.exe", "PinUpMenuSetup.exe", "PinUpPlayer.exe", "PinUpDisplay.exe", "PinUpDisplayer.exe", "PUPServer.exe", "PinUpPackEditor.exe", "dmdext.exe", "FlexDMDUI.exe", "B2SBackglassServerEXE.exe", "PinMAME32.exe"] {
            assert!(killable(ok), "{ok}");
        }
        for never in ["rusty-popper.exe", "PinUpDOF.exe", "explorer.exe", "B2SServer.exe"] {
            assert!(!killable(never), "{never}");
        }
    }

    #[test]
    fn qr_has_a_border() {
        let (rgba, n) = qr_rgba("http://192.168.1.20:8642/").unwrap();
        assert_eq!(rgba.len(), n * n * 4);
        assert!(rgba[..2 * n * 4].iter().all(|&b| b == 255), "top border is white");
        assert!(rgba.chunks(4).any(|p| p[0] == 0), "has dark modules");
    }

    #[test]
    fn parses_requests_and_refuses_bodies() {
        let parse = |raw: &str| read_request(&mut raw.as_bytes());
        let r = parse("POST /api/set?pin=1&key=volume&value=40 HTTP/1.1\r\nHost: 10.0.0.2:8642\r\nx-rusty-popper: 1\r\nContent-Length: 0\r\n\r\n").unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str(), r.query.as_str(), r.host.as_str(), r.has_command_header), ("POST", "/api/set", "pin=1&key=volume&value=40", "10.0.0.2:8642", true));
        assert_eq!(parse("POST / HTTP/1.1\r\nContent-Length: 5000000000\r\n\r\n").unwrap_err(), BadRequest::Status(413, "No request body accepted"));
        assert_eq!(parse("POST / HTTP/1.1\r\nContent-Length: 18446744073709551615\r\n\r\n").unwrap_err(), BadRequest::Status(413, "No request body accepted"));
        assert_eq!(parse("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap_err(), BadRequest::Status(413, "No request body accepted"));
        assert_eq!(parse("GET / HTTP/1.1\r\nHost: x").unwrap_err(), BadRequest::Gone, "cut short");
        assert_eq!(parse("GET /\r\n\r\n").unwrap_err(), BadRequest::Status(400, "Bad request"));
        assert_eq!(parse("GET http://evil/ HTTP/1.1\r\n\r\n").unwrap_err(), BadRequest::Status(400, "Bad request"));
        let huge = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEAD));
        assert_eq!(parse(&huge).unwrap_err(), BadRequest::Status(431, "Request too large"));
    }

    #[test]
    fn bad_pin_is_refused_before_binding() {
        let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = busy.local_addr().unwrap().port();
        let err = Remote::start(port, Some("12 34".into()), None, Duration::ZERO, None).err().expect("refused");
        assert!(err.to_string().contains("PIN"), "{err:#}");
    }

    #[test]
    fn serves_status_and_takes_commands() {
        use std::io::{Read, Write};
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut remote = Remote::start(port, Some("9".into()), Some("127.0.0.1".into()), Duration::ZERO, None).unwrap();
        remote.publish((0, 3, 0), || Snapshot { state: "menu", game: Some(GameInfo { title: "Attack from Mars".into(), ..Default::default() }), ..Default::default() });
        let get = |req: &str| {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        let ok = get("GET /api/status?pin=9 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        assert!(ok.starts_with("HTTP/1.1 200") && ok.contains("Attack from Mars"), "{ok}");
        assert!(get("GET /api/status HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(get("GET /?pin=9 HTTP/1.1\r\nHost: evil.example.com\r\nConnection: close\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(get("POST /api/kill?pin=9&pid=all HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").starts_with("HTTP/1.1 403"), "a kill needs the header");
        let perf = get("GET /api/perf?pin=9 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Rusty-Popper: 1\r\nConnection: close\r\n\r\n");
        assert!(perf.starts_with("HTTP/1.1 200") && perf.contains("\"cores\":") && perf.contains("\"procs\":["), "{perf}");
        assert!(get("GET /api/perf HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").starts_with("HTTP/1.1 403"), "perf needs the PIN");
        // Another website's <img> can't start the counters or the capture.
        for path in ["/api/perf?pin=9", "/api/service?pin=9", "/api/screens?pin=9", "/api/screen.jpg?pin=9&n=0&full=1"] {
            assert!(get(&format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")).starts_with("HTTP/1.1 403"), "{path} needs the header");
        }
        assert!(get("POST /api/exit?pin=9 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").starts_with("HTTP/1.1 403"), "a command needs the header");
        // A command reaches the menu thread, which answers it.
        let answer = std::thread::spawn(move || {
            for _ in 0..200 {
                if let Some((cmd, reply)) = remote.try_recv() {
                    assert_eq!(cmd, Command::Restart);
                    let _ = reply.send(Err("busy".into()));
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("no command arrived");
        });
        let r = get("POST /api/restart?pin=9 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Rusty-Popper: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        answer.join().unwrap();
        assert!(r.starts_with("HTTP/1.1 409") && r.ends_with("busy"), "{r}");
    }

    /// Takes any certificate, as a phone does once its owner said so.
    #[derive(Debug)]
    struct Trusting(rustls::crypto::CryptoProvider);

    impl rustls::client::danger::ServerCertVerifier for Trusting {
        fn verify_server_cert(&self, _: &rustls::pki_types::CertificateDer<'_>, _: &[rustls::pki_types::CertificateDer<'_>], _: &rustls::pki_types::ServerName<'_>, _: &[u8], _: rustls::pki_types::UnixTime) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        }
        fn verify_tls12_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer<'_>, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
        }
        fn verify_tls13_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer<'_>, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
        }
        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            self.0.signature_verification_algorithms.supported_schemes()
        }
    }

    #[test]
    fn the_same_port_serves_the_secure_page() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let _remote = Remote::start(port, Some("9".into()), Some("127.0.0.1".into()), Duration::ZERO, None).unwrap();
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider.clone())).with_safe_default_protocol_versions().unwrap();
        let config = Arc::new(config.dangerous().with_custom_certificate_verifier(Arc::new(Trusting(provider))).with_no_client_auth());
        let get = |req: &str| {
            let tcp = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let session = rustls::ClientConnection::new(config.clone(), "127.0.0.1".try_into().unwrap()).unwrap();
            let mut s = rustls::StreamOwned::new(session, tcp);
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        let page = get("GET /?pin=9 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(page.starts_with("HTTP/1.1 200") && page.trim_end().ends_with("</html>"), "all of it arrives");
        // The same rules hold: the PIN, the header, and no other origin.
        assert!(get("GET /api/status HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(get("GET /api/options?pin=9 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        let from = |origin: &str| get(&format!("GET /api/status?pin=9 HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: {origin}\r\n\r\n"));
        assert!(from("https://127.0.0.1").starts_with("HTTP/1.1 200"));
        assert!(from("http://127.0.0.1").starts_with("HTTP/1.1 403"));
        // The plain page's link here counts as another site's; it opens the page only.
        let link = |path: &str, dest: &str| get(&format!("GET {path}?pin=9 HTTP/1.1\r\nHost: 127.0.0.1\r\nSec-Fetch-Site: cross-site\r\nSec-Fetch-Dest: {dest}\r\n\r\n"));
        assert!(link("/", "document").starts_with("HTTP/1.1 200"));
        assert!(link("/", "iframe").starts_with("HTTP/1.1 403") && link("/api/status", "document").starts_with("HTTP/1.1 403"));
        assert!(from("https://evil.example").starts_with("HTTP/1.1 403"));
    }

    #[test]
    fn the_certificate_names_only_what_a_host_name_can_be() {
        let names = own_names("::ffff:192.168.1.5".parse().unwrap(), Some(" Cab.fritz.box "));
        assert!(names[0] == "192.168.1.5" && names.contains(&"cab.fritz.box".to_string()));
        assert!(!own_names("10.0.0.2".parse().unwrap(), Some("a b/c")).contains(&"a b/c".to_string()));
    }

    #[test]
    fn hostile_clients_cant_hang_or_crash_it() {
        use std::io::{Read, Write};
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let remote = Remote::start(port, Some("42".into()), Some("127.0.0.1".into()), Duration::ZERO, None).unwrap();
        let get = |req: &str| {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            out
        };
        // A huge announced body is refused at once, unread.
        let big = get("POST /api/exit?pin=42 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2000000000\r\n\r\n");
        assert!(big.starts_with("HTTP/1.1 413"), "{big}");
        // A client that connects and sends nothing doesn't hold up others.
        let _stalled = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let ok = get("GET /api/status?pin=42 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        // Another website's page gets nothing.
        let xs = get("GET /api/status?pin=42 HTTP/1.1\r\nHost: 127.0.0.1\r\nSec-Fetch-Site: cross-site\r\n\r\n");
        assert!(xs.starts_with("HTTP/1.1 403"), "{xs}");
        let xo = get("GET /api/status?pin=42 HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://evil.example\r\n\r\n");
        assert!(xo.starts_with("HTTP/1.1 403"), "{xo}");
        let so = get("GET /api/status?pin=42 HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://127.0.0.1\r\nSec-Fetch-Site: same-origin\r\n\r\n");
        assert!(so.starts_with("HTTP/1.1 200") && so.contains("Cross-Origin-Resource-Policy: same-origin"), "{so}");
        // Wrong PINs lock that device out for a while, the right PIN too.
        for _ in 0..PIN_TRIES {
            assert!(get("GET /api/status?pin=0 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").starts_with("HTTP/1.1 403"));
        }
        let locked = get("GET /api/status?pin=42 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(locked.starts_with("HTTP/1.1 429"), "{locked}");
        // Stopping is quick even with the stalled client, and frees the port.
        let t = std::time::Instant::now();
        drop(remote);
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        std::net::TcpListener::bind(("0.0.0.0", port)).expect("port free after stop");
    }

    #[test]
    fn pin_lockouts_double_and_are_forgotten() {
        let t0 = std::time::Instant::now();
        let mut g = PinGuard::default();
        for _ in 1..PIN_TRIES {
            assert_eq!(g.wrong_pin(t0, PIN_TRIES), None);
        }
        assert_eq!(g.wrong_pin(t0, PIN_TRIES), Some(PIN_LOCKOUT.as_secs()));
        assert!(g.locked(t0) && !g.locked(t0 + PIN_LOCKOUT));
        for _ in 1..PIN_TRIES {
            g.wrong_pin(t0, PIN_TRIES);
        }
        assert_eq!(g.wrong_pin(t0, PIN_TRIES), Some(2 * PIN_LOCKOUT.as_secs()));
        // An hour later it starts over.
        assert_eq!(g.wrong_pin(t0 + PIN_FORGET, PIN_TRIES), None);
        assert_eq!(g.lockouts, 0);
        assert!(same_origin("http://192.168.1.5:8642", "192.168.1.5:8642", false) && !same_origin("http://evil:8642", "192.168.1.5:8642", false) && !same_origin("null", "x", false));
        assert!(same_origin("https://192.168.1.5:8642", "192.168.1.5:8642", true) && !same_origin("http://192.168.1.5:8642", "192.168.1.5:8642", true));
    }

    #[test]
    fn slow_request_heads_are_cut_off() {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        // A byte every 50 ms never finishes the head: the deadline ends it.
        let client = std::thread::spawn(move || {
            let mut s = std::net::TcpStream::connect(addr).unwrap();
            for _ in 0..40 {
                if s.write_all(b"G").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let (server, _) = listener.accept().unwrap();
        let t = std::time::Instant::now();
        assert_eq!(read_request(&mut Deadline::new(&server, Duration::from_millis(400))).unwrap_err(), BadRequest::Gone);
        assert!(t.elapsed() < Duration::from_millis(1500), "{:?}", t.elapsed());
        drop(server);
        client.join().unwrap();
    }

    #[test]
    fn late_commands_are_dropped() {
        let t = std::time::Instant::now();
        assert!(!stale(t, t));
        assert!(!stale(t, t + TAKE_WITHIN - Duration::from_millis(1)));
        assert!(stale(t, t + TAKE_WITHIN));
        assert!(TAKE_WITHIN < REPLY_WAIT, "a command taken in time is answered in time");
    }

    #[test]
    fn page_cant_be_framed() {
        let mut out = Vec::new();
        page().write_to(&mut out).unwrap();
        let head = String::from_utf8_lossy(&out);
        assert!(head.contains("frame-ancestors 'none'") && head.contains("X-Frame-Options: DENY") && head.contains("Referrer-Policy: no-referrer"), "{head}");
        assert!(head.contains(&format!("Content-Length: {}", PAGE.len())));
    }
}
