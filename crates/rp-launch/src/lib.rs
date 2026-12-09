//! Runs per-emulator LaunchScript/PostScript and tracks the game process.
//!
//! Popper's scripts are Windows batch files with `[PLACEHOLDER]` tokens
//! (case-insensitive). We fill them in the same way Popper does, run them
//! hidden, then wait for the emulator's game process to finish before running
//! the post script. The frontend can ask for the game to be closed: that runs
//! the post script early (it is Popper's "close" script), and kills whatever
//! is still running a while later.

use anyhow::{Context, Result};
use rp_db::{Emulator, Game};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[cfg(windows)]
/// Process creation flag: start a console program without a console window.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Helper processes that live in an emulator folder but don't mean a game is
/// still running (killed by post scripts, resident loaders, Steam's own
/// services). [`LaunchJob::ignore`] adds to this list.
pub const DEFAULT_IGNORED: &[&str] = &[
    "dmdext.exe",
    "fploader.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "steamservice.exe",
    "steamerrorreporter.exe",
    "gameoverlayui.exe",
];

/// How long to wait for the game process to show up after the launch script.
const APPEAR_TIMEOUT: Duration = Duration::from_secs(90);
/// A launch script that itself runs this long without a trackable process is
/// taken to be the game (a script that runs the emulator without START).
const BLOCKING_SCRIPT: Duration = Duration::from_secs(20);
/// The game counts as closed once no game process has been seen for this long
/// (a launcher stub may exit a moment before the real game starts).
const EXIT_CONFIRM: Duration = Duration::from_millis(1200);
/// The shorter confirm used once a stub hand-off can no longer be the reason
/// the processes vanished (the game has run a while, or a close was asked for).
const EXIT_CONFIRM_SETTLED: Duration = Duration::from_millis(300);
/// Once the game has run this long, a vanished process means it really ended.
const STUB_WINDOW: Duration = Duration::from_secs(20);
/// After a close request, how long the post script gets before the game's
/// processes are killed.
const KILL_AFTER: Duration = Duration::from_secs(20);
/// The same, when the emulator has no post script to close it.
const KILL_AFTER_NO_SCRIPT: Duration = Duration::from_secs(2);
/// How often the whole process list is rescanned while a game runs (in
/// between, only the known game processes are checked): often while the
/// table loads, when new processes (and their windows) matter to the menu.
const FULL_SCAN_EVERY: Duration = Duration::from_secs(2);
/// The same once the game has run this long.
const FULL_SCAN_SETTLED_AFTER: Duration = Duration::from_secs(120);
const FULL_SCAN_EVERY_SETTLED: Duration = Duration::from_secs(10);
/// The longest a post (close) script may run before it is ended.
const POST_SCRIPT_LIMIT: Duration = Duration::from_secs(30);
/// After the game's processes were killed, how long to wait for them to go
/// before returning to the menu anyway.
const GIVE_UP_AFTER_KILL: Duration = Duration::from_secs(5);
/// After a close request during loading, how long to keep looking for game
/// processes that only show up now (and end them).
const LATE_START_WATCH: Duration = Duration::from_secs(10);

/// Everything needed to launch one game.
#[derive(Debug, Clone)]
pub struct LaunchJob {
    pub popper_dir: PathBuf,
    pub emulator: Emulator,
    pub game: Game,
    /// Extra process names (like `helper.exe`) that never count as the game.
    pub ignore: Vec<String>,
}

/// Where a running launch is, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    /// Launch script running / waiting for the game window.
    Launching = 0,
    /// The game process is running.
    Playing = 1,
    /// The game exited (or is being closed); post script running.
    Exiting = 2,
}

/// Shared between the worker running a [`LaunchJob`] and the UI.
#[derive(Debug, Default)]
pub struct Control {
    phase: AtomicU8,
    stop: AtomicBool,
    /// A second close request: end the game's processes now, without
    /// waiting out the close script's grace period.
    force: AtomicBool,
    /// Process ids of the game, as last seen.
    pids: Mutex<Vec<u32>>,
}

impl Control {
    pub fn phase(&self) -> Phase {
        match self.phase.load(Ordering::Relaxed) {
            1 => Phase::Playing,
            2 => Phase::Exiting,
            _ => Phase::Launching,
        }
    }

    fn set(&self, phase: Phase) {
        self.phase.store(phase as u8, Ordering::Relaxed);
    }

    /// The game's process ids as last seen (empty when it can't be tracked).
    pub fn game_pids(&self) -> Vec<u32> {
        self.pids.lock().map(|p| p.clone()).unwrap_or_default()
    }

    fn set_pids(&self, known: &[Pid]) {
        if let Ok(mut p) = self.pids.lock() {
            *p = known.iter().map(|pid| pid.as_u32()).collect();
        }
    }

    /// Asks the worker to close the game (the cabinet's Exit button).
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Asks the worker to end the game's processes at once (Exit pressed
    /// again while a close is under way). Implies a close request.
    pub fn request_force(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.force.store(true, Ordering::Relaxed);
    }

    pub fn force_requested(&self) -> bool {
        self.force.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The game ran and exited after this many seconds.
    Finished { secs: u64 },
    /// No game process appeared in time (bad script, missing table...).
    NeverStarted,
}

/// A script running hidden from a temp .bat file.
struct Script {
    child: Child,
    bat: PathBuf,
    label: &'static str,
    started: Instant,
    /// How long it ran, once it has finished.
    ran: Option<Duration>,
}

static BAT_SEQ: AtomicU32 = AtomicU32::new(0);

impl Script {
    /// True once the batch itself has exited (it normally STARTs the emulator
    /// and returns at once).
    fn finished(&mut self) -> bool {
        if self.ran.is_some() {
            return true;
        }
        match self.child.try_wait() {
            Ok(None) => false,
            done => {
                match done {
                    Ok(Some(status)) if !status.success() => log::warn!("{} script exited with {status}", self.label),
                    Err(e) => log::warn!("{} script: {e}", self.label),
                    _ => {}
                }
                self.ran = Some(self.started.elapsed());
                let _ = std::fs::remove_file(&self.bat);
                true
            }
        }
    }

    /// Waits for the script, but no longer than `limit`: after that it is
    /// ended, with whatever it started.
    /// Waits for the script, ending it after `limit` or once `cancel` says so.
    fn wait_up_to(&mut self, limit: Duration, cancel: impl Fn() -> bool) {
        while !self.finished() {
            if cancel() {
                log::info!("{} script cut short (force close)", self.label);
                self.end();
                return;
            }
            if self.started.elapsed() >= limit {
                log::warn!("{} script still running after {}s; ending it", self.label, limit.as_secs());
                self.end();
                return;
            }
            // Wakes as soon as the script exits.
            wait_for_child(&self.child, Duration::from_millis(100));
        }
    }

    /// Ends the script and the programs it started, if it is still running.
    fn end(&mut self) {
        if self.finished() {
            return;
        }
        taskkill(&[self.child.id()]);
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.ran = Some(self.started.elapsed());
        let _ = std::fs::remove_file(&self.bat);
    }
}

/// `timeout` in milliseconds for a Win32 wait: capped just under INFINITE
/// (u32::MAX), so a long timeout neither wraps nor waits forever.
#[cfg(any(windows, test))]
fn wait_ms(timeout: Duration) -> u32 {
    timeout.as_millis().min(u32::MAX as u128 - 1) as u32
}

/// Sleeps up to `timeout`, waking early when `child` exits.
fn wait_for_child(child: &Child, timeout: Duration) {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(child.as_raw_handle(), wait_ms(timeout)) };
    }
    #[cfg(not(windows))]
    {
        let _ = child;
        std::thread::sleep(timeout);
    }
}

/// Process handles of the game, to see the moment one exits instead of
/// asking for the process list a few times a second.
#[derive(Default)]
struct ExitWatch {
    #[cfg(windows)]
    handles: Vec<(u32, windows_sys::Win32::Foundation::HANDLE)>,
    /// Every followed process has a handle (otherwise the caller polls).
    complete: bool,
}

impl ExitWatch {
    /// Follows exactly `pids`: opens the new ones, lets go of the others.
    fn follow(&mut self, pids: &[u32]) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
            self.handles.retain(|&(pid, h)| {
                let keep = pids.contains(&pid);
                if !keep {
                    unsafe { CloseHandle(h) };
                }
                keep
            });
            self.complete = true;
            for &pid in pids {
                if self.handles.iter().any(|&(p, _)| p == pid) {
                    continue;
                }
                let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
                if h.is_null() {
                    self.complete = false;
                } else {
                    self.handles.push((pid, h));
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = pids;
            self.complete = false;
        }
    }

    /// The followed processes that have exited (no longer followed).
    fn exited(&mut self) -> Vec<u32> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
            use windows_sys::Win32::System::Threading::WaitForSingleObject;
            let mut gone = Vec::new();
            self.handles.retain(|&(pid, h)| {
                let running = unsafe { WaitForSingleObject(h, 0) } == WAIT_TIMEOUT;
                if !running {
                    unsafe { CloseHandle(h) };
                    gone.push(pid);
                }
                running
            });
            gone
        }
        #[cfg(not(windows))]
        Vec::new()
    }

    /// Sleeps up to `timeout`, waking early when a followed process exits.
    fn wait(&self, timeout: Duration) {
        #[cfg(windows)]
        if !self.handles.is_empty() {
            use windows_sys::Win32::System::Threading::WaitForMultipleObjects;
            // At most 64 handles in one wait; more than that is no game.
            let hs: Vec<_> = self.handles.iter().take(64).map(|&(_, h)| h).collect();
            unsafe { WaitForMultipleObjects(hs.len() as u32, hs.as_ptr(), 0, wait_ms(timeout)) };
            return;
        }
        std::thread::sleep(timeout);
    }
}

impl Drop for ExitWatch {
    fn drop(&mut self) {
        self.follow(&[]);
    }
}

/// A Windows program by its full path in System32, so a same-named file in
/// the current or exe folder is never picked up instead. Falls back to the
/// bare name (found on PATH).
pub fn system_exe(name: &str) -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let p = PathBuf::from(root).join("System32").join(name);
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from(name)
}

/// Force-ends processes and everything they started. All are ended at once,
/// with no console window flashing up.
fn taskkill(pids: &[u32]) {
    run_taskkill(pids, true);
}

/// Runs taskkill on each of `pids` at once: forced (`/F /T`, the process and
/// everything it started) or as a request to close (no `/F`: Windows asks its
/// windows to close, as clicking X does). Returns the pids taskkill reported
/// success for. A program with no window can't be asked, so that fails.
fn run_taskkill(pids: &[u32], force: bool) -> Vec<u32> {
    let children: Vec<(u32, Child)> = pids
        .iter()
        .filter_map(|pid| {
            let mut cmd = Command::new(system_exe("taskkill.exe"));
            if force {
                cmd.args(["/F", "/T"]);
            }
            cmd.arg("/PID").arg(pid.to_string());
            cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            cmd.spawn().map_err(|e| log::warn!("taskkill: {e}")).ok().map(|c| (*pid, c))
        })
        .collect();
    let mut ok = Vec::new();
    for (pid, c) in children {
        let Ok(out) = c.wait_with_output() else { continue };
        if out.status.success() {
            ok.push(pid);
        } else if force {
            let msg = String::from_utf8_lossy(&out.stderr);
            let msg = msg.trim();
            // "not found" just means it had already gone.
            if !msg.is_empty() && !msg.to_lowercase().contains("not found") {
                log::warn!("taskkill {pid}: {msg}");
                if msg.to_lowercase().contains("denied") {
                    log::warn!("Process {pid} runs as administrator, so Rusty Popper (a normal user program) can't end it. Set the emulator not to run as administrator.");
                }
            }
        }
    }
    ok
}

/// Lowercases a Windows path and removes what differs between spellings of
/// the same folder: `/` separators, the `\\?\` prefix and trailing slashes.
fn normalize(path: &str) -> String {
    let p = path.trim().replace('/', "\\").to_lowercase();
    let p = p.strip_prefix(r"\\?\").unwrap_or(&p);
    p.trim_end_matches('\\').to_string()
}

/// Is `exe` inside folder `dir` (both normalized)? Whole path components
/// only: `c:\vpx` does not contain `c:\vpx64\a.exe`.
fn path_under(exe: &str, dir: &str) -> bool {
    !dir.is_empty() && exe.len() > dir.len() && exe.starts_with(dir) && exe.as_bytes()[dir.len()] == b'\\'
}

fn strip_exe(name: &str) -> &str {
    name.strip_suffix(".exe").unwrap_or(name)
}

/// Decides which processes are "the game" for one emulator.
#[derive(Debug, Clone, Default)]
struct Matcher {
    /// Normalized spellings of the emulator folder (as stored, and resolved).
    dirs: Vec<String>,
    /// Popper's process name for the emulator, lowercase without `.exe`.
    process: Option<String>,
    /// Lowercase names that never count.
    ignored: Vec<String>,
}

impl Matcher {
    fn new(emulator: &Emulator, extra_ignored: &[String]) -> Self {
        let mut dirs = Vec::new();
        if let Some(dir) = &emulator.launch_dir {
            dirs.push(normalize(&dir.to_string_lossy()));
            // Also the real location, in case the folder is a junction or symlink.
            if let Ok(real) = std::fs::canonicalize(dir) {
                dirs.push(normalize(&real.to_string_lossy()));
            }
        }
        dirs.retain(|d| !d.is_empty());
        dirs.dedup();
        let process = emulator.process_name.as_deref().map(|p| strip_exe(&p.trim().to_lowercase()).to_string()).filter(|p| !p.is_empty());
        let mut ignored: Vec<String> = DEFAULT_IGNORED.iter().map(|s| s.to_string()).collect();
        ignored.extend(extra_ignored.iter().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()));
        Matcher { dirs, process, ignored }
    }

    /// False when nothing could ever match (no folder and no process name).
    fn can_track(&self) -> bool {
        !self.dirs.is_empty() || self.process.is_some()
    }

    fn matches(&self, exe: &str, name: &str) -> bool {
        let name = name.to_lowercase();
        if self.ignored.iter().any(|i| *i == name || strip_exe(i) == strip_exe(&name)) {
            return false;
        }
        if self.process.as_deref() == Some(strip_exe(&name)) {
            return true;
        }
        let exe = normalize(exe);
        self.dirs.iter().any(|d| path_under(&exe, d))
    }
}

/// Notices tables started by another program (VPin Studio's launcher or its
/// media recorder, say), so the menu can step out of the way.
pub struct OtherLaunches {
    sys: Option<System>,
    /// Matchers for the last emulator list seen, with what they were built
    /// from (building one looks at the disk).
    matchers: Option<(Vec<EmulatorKey>, Vec<String>, Vec<Matcher>)>,
}

/// What a [`Matcher`] is built from: an emulator's folder and process name.
type EmulatorKey = (Option<PathBuf>, Option<String>);

impl Default for OtherLaunches {
    fn default() -> Self {
        Self::new()
    }
}

impl OtherLaunches {
    pub fn new() -> Self {
        OtherLaunches { sys: System::new().map_err(|e| log::warn!("can't list processes: {e}")).ok(), matchers: None }
    }

    /// The program name of process `pid` if it belongs to one of `emulators`
    /// (found the same way as a game we start ourselves).
    pub fn emulator_process(&mut self, pid: u32, emulators: &[Emulator], extra_ignored: &[String]) -> Option<String> {
        let sys = self.sys.as_mut()?;
        let p = Pid::from_u32(pid);
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[p]), true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
        let proc = sys.process(p)?;
        let exe = proc.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let name = proc.name().to_string_lossy().into_owned();
        let key: Vec<EmulatorKey> = emulators.iter().map(|e| (e.launch_dir.clone(), e.process_name.clone())).collect();
        if !self.matchers.as_ref().is_some_and(|(k, x, _)| *k == key && x == extra_ignored) {
            let built = emulators.iter().map(|e| Matcher::new(e, extra_ignored)).collect();
            self.matchers = Some((key, extra_ignored.to_vec(), built));
        }
        let matchers = &self.matchers.as_ref()?.2;
        matchers.iter().any(|m| m.matches(&exe, &name)).then_some(name)
    }

    /// Whether process `pid` is still running.
    pub fn alive(&mut self, pid: u32) -> bool {
        let Some(sys) = self.sys.as_mut() else { return false };
        let p = Pid::from_u32(pid);
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[p]), true, ProcessRefreshKind::nothing());
        sys.process(p).is_some()
    }
}

/// A running process, for ending a hung table by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningProcess {
    pub pid: u32,
    pub name: String,
    /// Seconds since it started.
    pub secs: u64,
}

/// Whether process `name` starts with one of `prefixes` (lowercase).
fn named_like(name: &str, prefixes: &[&str]) -> bool {
    let name = name.to_lowercase();
    prefixes.iter().any(|p| name.starts_with(p))
}

/// Running processes whose name starts with one of `prefixes` (lowercase),
/// oldest first. Never this process itself.
pub fn processes_named(prefixes: &[&str]) -> Vec<RunningProcess> {
    // One process list kept between calls (the phone asks every second, and
    // a kill checks every 200 ms while it waits).
    static SYS: Mutex<Option<System>> = Mutex::new(None);
    let mut guard = SYS.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = System::new().ok();
    }
    let Some(sys) = guard.as_mut() else { return Vec::new() };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let now = now_secs();
    let mut list: Vec<RunningProcess> = sys
        .processes()
        .iter()
        .map(|(pid, p)| (pid, p.name().to_string_lossy(), p.start_time()))
        .filter(|(pid, name, _)| pid.as_u32() != std::process::id() && named_like(name, prefixes))
        .map(|(pid, name, start)| RunningProcess { pid: pid.as_u32(), name: name.into_owned(), secs: now.saturating_sub(start) })
        .collect();
    list.sort_by_key(|p| std::cmp::Reverse(p.secs));
    list
}

/// A running program's memory and CPU use, for the Performance & Processes page.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessUse {
    pub pid: u32,
    pub name: String,
    /// Seconds since it started.
    pub secs: u64,
    /// Working set (RAM in use), in bytes; 0 if Windows wouldn't say.
    pub ram: u64,
    /// Share of the whole machine's CPU since the last sample, 0 to 100 (as
    /// Task Manager's CPU column); 0 on a process's first sample.
    pub cpu: f64,
}

/// Samples the memory and CPU use of processes by name. CPU use is the time
/// between two samples, so one sampler is kept while the page reads it.
pub struct ProcessSampler {
    sys: Option<System>,
}

impl Default for ProcessSampler {
    fn default() -> Self {
        ProcessSampler { sys: System::new().map_err(|e| log::warn!("can't list processes: {e}")).ok() }
    }
}

impl ProcessSampler {
    /// The processes (not this one) whose names start with one of `prefixes`
    /// (lowercase), oldest first (a steady order while the page refreshes),
    /// and this process's own use. Reading their use opens each
    /// process, which needs no admin for the user's own programs.
    pub fn sample(&mut self, prefixes: &[&str]) -> ProcessSample {
        let Some(sys) = self.sys.as_mut() else { return ProcessSample::default() };
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let me = Pid::from_u32(std::process::id());
        let mut pids: Vec<Pid> = sys.processes().iter().filter(|(pid, p)| **pid != me && named_like(&p.name().to_string_lossy(), prefixes)).map(|(pid, _)| *pid).collect();
        pids.push(me);
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), false, ProcessRefreshKind::nothing().with_memory().with_cpu());
        // sysinfo counts one busy core as 100%.
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let now = now_secs();
        let use_of = |p: &sysinfo::Process| ProcessUse {
            pid: p.pid().as_u32(),
            name: p.name().to_string_lossy().into_owned(),
            secs: now.saturating_sub(p.start_time()),
            ram: p.memory(),
            cpu: (p.cpu_usage() as f64 / cores).clamp(0.0, 100.0),
        };
        let own = sys.process(me).map(use_of);
        let mut others: Vec<ProcessUse> = pids.iter().filter(|pid| **pid != me).filter_map(|pid| sys.process(*pid)).map(use_of).collect();
        others.sort_by_key(|p| (std::cmp::Reverse(p.secs), p.pid));
        ProcessSample { own, others }
    }
}

/// One [`ProcessSampler::sample`]: this process's use and the matching others'.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcessSample {
    pub own: Option<ProcessUse>,
    pub others: Vec<ProcessUse>,
}

/// How long programs asked to close get before they're forced (Rusty
/// Popper's own close-script limit is longer; this is a person waiting).
pub const CLOSE_GRACE: Duration = Duration::from_secs(10);
/// After the engines have gone, the helpers left still get at least this.
const HELPER_GRACE: Duration = Duration::from_secs(2);

/// A process [`end_processes`] ended, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub process: RunningProcess,
    /// It didn't close when asked (hung, or no window to ask), so it was
    /// force-ended with everything it started.
    pub forced: bool,
}

/// Ends process `pid` (or, with `None`, all of them) if its name starts with
/// one of `prefixes`. Each is first asked to close, as clicking its X does,
/// so an emulator can save NVRAM and high scores; whatever is still running
/// after `grace` is force-ended with what it started. With several, those
/// named like `first` (the game engines) are asked first and the rest once
/// they've gone, so a table's exit script still finds its helpers.
/// Returns what ended; one that couldn't be ended at all (it runs as
/// administrator) is left out.
pub fn end_processes(pid: Option<u32>, prefixes: &[&str], first: &[&str], grace: Duration) -> Vec<Ended> {
    let doomed: Vec<RunningProcess> = processes_named(prefixes).into_iter().filter(|p| pid.is_none_or(|want| p.pid == want)).collect();
    if doomed.is_empty() {
        return Vec::new();
    }
    // Still running: the same pid, name and start (not a new process that
    // happens to get a freed pid).
    let still = |of: &[RunningProcess]| -> Vec<u32> {
        let now = processes_named(prefixes);
        of.iter().filter(|d| now.iter().any(|p| p.pid == d.pid && p.name == d.name && p.secs + 2 >= d.secs)).map(|d| d.pid).collect()
    };
    let start = Instant::now();
    let deadline = start + grace;
    let (engines, helpers): (Vec<RunningProcess>, Vec<RunningProcess>) = doomed.iter().cloned().partition(|p| named_like(&p.name, first));
    let mut asked = run_taskkill(&engines.iter().map(|p| p.pid).collect::<Vec<_>>(), false);
    let mut left = still(&doomed);
    // Wait only while something that was asked may still close.
    let wait = |asked: &[u32], left: &mut Vec<u32>, until: Instant| {
        while left.iter().any(|p| asked.contains(p)) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(200));
            *left = still(&doomed);
        }
    };
    wait(&asked, &mut left, deadline);
    let helpers_left: Vec<u32> = helpers.iter().map(|p| p.pid).filter(|p| left.contains(p)).collect();
    if !helpers_left.is_empty() {
        asked.extend(run_taskkill(&helpers_left, false));
        wait(&asked, &mut left, deadline.max(Instant::now() + HELPER_GRACE));
    }
    if !left.is_empty() {
        taskkill(&left);
        let survivors = still(&doomed);
        return doomed
            .into_iter()
            .filter(|p| !survivors.contains(&p.pid))
            .map(|p| Ended { forced: left.contains(&p.pid), process: p })
            .collect();
    }
    doomed.into_iter().map(|p| Ended { forced: false, process: p }).collect()
}

/// Finds and follows the game's processes.
struct Tracker {
    sys: Option<System>,
    matcher: Matcher,
    /// Only processes started at or after this time (Unix seconds) count.
    since: u64,
    known: Vec<Pid>,
    /// Handles of the `known` processes.
    watch: ExitWatch,
}

impl Tracker {
    fn new(matcher: Matcher, since: u64) -> Self {
        let sys = System::new().map_err(|e| log::warn!("can't list processes: {e}")).ok();
        Tracker { sys, matcher, since, known: Vec::new(), watch: ExitWatch::default() }
    }

    fn can_track(&self) -> bool {
        self.sys.is_some() && self.matcher.can_track()
    }

    /// Looks through every process; returns the names of the game's.
    fn scan(&mut self) -> Vec<String> {
        let Some(sys) = self.sys.as_mut() else { return Vec::new() };
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
        // A process seen in its first moments can have no readable path yet,
        // and an empty one is remembered: ask again for those.
        let pathless: Vec<Pid> = sys
            .processes()
            .iter()
            .filter(|(_, p)| p.start_time() >= self.since && p.exe().is_none_or(|e| e.as_os_str().is_empty()))
            .map(|(pid, _)| *pid)
            .collect();
        if !pathless.is_empty() {
            sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pathless), false, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
        }
        let mut names = Vec::new();
        self.known.clear();
        for (pid, p) in sys.processes() {
            if p.start_time() < self.since {
                continue;
            }
            // The path can't be read for a process running elevated; its name
            // can still match Popper's process name.
            let exe = p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            let name = p.name().to_string_lossy();
            if self.matcher.matches(&exe, &name) {
                self.known.push(*pid);
                names.push(name.to_lowercase());
            }
        }
        self.watch.follow(&self.known.iter().map(|p| p.as_u32()).collect::<Vec<_>>());
        names
    }

    /// Cheap check that some already-known game process is still alive.
    fn known_alive(&mut self) -> bool {
        // Always drop what the handles say has exited: a signalled handle
        // left in the watch would make every wait return at once (a busy
        // loop) while some other process has no handle.
        let gone = self.watch.exited();
        self.known.retain(|pid| !gone.contains(&pid.as_u32()));
        if self.watch.complete {
            return !self.known.is_empty();
        }
        let Some(sys) = self.sys.as_mut() else { return false };
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&self.known), true, ProcessRefreshKind::nothing());
        self.known.retain(|pid| sys.process(*pid).is_some());
        !self.known.is_empty()
    }

    /// Ends every game process (and what it started). Returns whether there were any.
    fn kill_all(&mut self) -> bool {
        let names = self.scan();
        if names.is_empty() {
            return false;
        }
        log::warn!("Game didn't close; ending {}", names.join(", "));
        let pids: Vec<u32> = self.known.iter().map(|pid| pid.as_u32()).collect();
        taskkill(&pids);
        true
    }
}

impl LaunchJob {
    fn game_full_path(&self) -> PathBuf {
        match &self.emulator.games_dir {
            Some(d) => d.join(&self.game.file_name),
            None => PathBuf::from(&self.game.file_name),
        }
    }

    /// Popper's script tokens and their values for this game.
    pub fn tokens(&self) -> Vec<(&'static str, String)> {
        let s = |p: &Option<PathBuf>| p.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let o = |v: &Option<String>| v.clone().unwrap_or_default();
        let mut start_dir = self.popper_dir.display().to_string();
        if !start_dir.ends_with('\\') {
            start_dir.push('\\');
        }
        let file = Path::new(&self.game.file_name);
        vec![
            ("STARTDIR", start_dir),
            ("DIREMU", s(&self.emulator.launch_dir)),
            ("DIRGAME", s(&self.emulator.games_dir)),
            ("DIRROM", s(&self.emulator.roms_dir)),
            ("GAMEFULLNAME", self.game_full_path().display().to_string()),
            ("GAMENAME", file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()),
            // With its dot, like Delphi's ExtractFileExt (Popper's own), so
            // "[GAMENAME][GAMEEXT]" gives the file name back.
            ("GAMEEXT", file.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default()),
            // The folder the game file is in (no trailing backslash).
            ("GAMEPATH", self.game_full_path().parent().map(|p| p.display().to_string()).unwrap_or_default()),
            ("GAMEFILE", self.game.file_name.clone()),
            ("ROM", o(&self.game.rom)),
            ("ALTEXE", o(&self.game.alt_exe)),
            ("ALTMODE", o(&self.game.alt_mode)),
            ("CUSTOM1", o(&self.game.custom[0])),
            ("CUSTOM2", o(&self.game.custom[1])),
            ("CUSTOM3", o(&self.game.custom[2])),
            ("RECMODE", "0".into()),
        ]
    }

    /// Fills `[TOKEN]` placeholders (case-insensitive); unknown tokens are left as-is.
    pub fn fill(&self, script: &str) -> String {
        self.fill_noting(script, &mut Vec::new(), false)
    }

    /// Like [`fill`](Self::fill), also collecting bracketed names that look
    /// like Popper tokens (capitals, digits, `_`, `?`) but aren't known.
    /// With `for_batch`, values are escaped for a .bat file (see `batch_escape`).
    fn fill_noting(&self, script: &str, unknown: &mut Vec<String>, for_batch: bool) -> String {
        let tokens = self.tokens();
        let mut out = String::with_capacity(script.len());
        let mut rest = script;
        while let Some(open) = rest.find('[') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            match after.find(']') {
                Some(close) => {
                    let name = &after[..close];
                    match tokens.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
                        Some((_, v)) if for_batch => out.push_str(&batch_escape(v)),
                        Some((_, v)) => out.push_str(v),
                        None => {
                            let token_like = name.len() >= 3
                                && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c == '?');
                            if token_like && !unknown.iter().any(|u| u == name) {
                                unknown.push(name.to_string());
                            }
                            out.push('[');
                            out.push_str(name);
                            out.push(']');
                        }
                    }
                    rest = &after[close + 1..];
                }
                None => {
                    out.push_str(&rest[open..]);
                    rest = "";
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// The .bat file contents for `script`: tokens filled, CRLF line endings,
    /// and UTF-8 switched on when a name needs it (cmd otherwise reads the
    /// file in the OEM code page and mangles accented file names).
    fn batch_body(&self, label: &str, script: &str) -> String {
        let mut unknown = Vec::new();
        let filled = self.fill_noting(script, &mut unknown, true);
        if !unknown.is_empty() {
            log::warn!("{label} script for {} uses tokens Rusty Popper doesn't fill: [{}]", self.emulator.name, unknown.join("], ["));
        }
        let body = filled.replace("\r\n", "\n").replace('\n', "\r\n");
        if body.is_ascii() {
            body
        } else {
            format!("@chcp 65001 >nul\r\n{body}")
        }
    }

    /// Writes the filled script to a temp .bat and starts it hidden.
    fn start_script(&self, label: &'static str, script: &str) -> Result<Option<Script>> {
        if script.trim().is_empty() {
            return Ok(None);
        }
        let cwd = self.emulator.launch_dir.clone().unwrap_or_else(|| self.popper_dir.clone());
        start_bat(label, &self.batch_body(label, script), &cwd).map(Some)
    }

    /// Runs the post (close) script and waits for it.
    /// Runs the close script; a force close (`ctl`) cuts it short.
    fn run_post_script(&self, ctl: &Control) {
        match self.start_script("post", &self.emulator.post_script) {
            Ok(Some(mut s)) => s.wait_up_to(POST_SCRIPT_LIMIT, || ctl.force_requested()),
            Ok(None) => {}
            Err(e) => log::warn!("{e:#}"),
        }
    }

    /// Runs the whole game: launch script, wait for the game to exit, post
    /// script. Blocks; call it from a worker thread.
    pub fn run(&self, ctl: &Control) -> Result<Outcome> {
        ctl.set(Phase::Launching);
        let launched_at = now_secs().saturating_sub(2);
        log::info!("Launching {} ({})", self.game.display, self.emulator.name);
        let mut script = self.start_script("launch", &self.emulator.launch_script)?;
        let mut tracker = Tracker::new(Matcher::new(&self.emulator, &self.ignore), launched_at);
        if !tracker.can_track() {
            log::warn!("{} has no emulator folder or process name; can't track the game process", self.emulator.name);
        }

        let (outcome, post_ran) = self.wait_for_game(&mut script, &mut tracker, ctl);
        ctl.set(Phase::Exiting);
        log::info!("Game {outcome:?}");
        if !post_ran {
            self.run_post_script(ctl);
        }
        // Tidy up the launch script's temp file if it has finished by now.
        if let Some(s) = script.as_mut() {
            s.finished();
        }
        Ok(outcome)
    }

    /// Waits for the game to appear and then to go away. Returns the outcome
    /// and whether the post script has already been run (on a close request).
    fn wait_for_game(&self, script: &mut Option<Script>, tracker: &mut Tracker, ctl: &Control) -> (Outcome, bool) {
        let start = Instant::now();
        // Phase 1: until a game process shows up.
        loop {
            let script_ran = match script.as_mut() {
                Some(s) => s.finished().then(|| s.ran.unwrap_or_default()),
                None => Some(Duration::ZERO),
            };
            let procs = tracker.scan();
            if !procs.is_empty() {
                log::info!("Game process: {}", procs.join(", "));
                ctl.set_pids(&tracker.known);
                break;
            }
            if ctl.stop_requested() {
                return (self.close_while_loading(script, tracker, ctl, start), true);
            }
            match script_ran {
                // The script itself ran for a good while: it was the game.
                Some(ran) if ran >= BLOCKING_SCRIPT => return (Outcome::Finished { secs: ran.as_secs() }, false),
                Some(ran) if !tracker.can_track() || start.elapsed() > ran + APPEAR_TIMEOUT => return (Outcome::NeverStarted, false),
                // Still running with nothing to track: show it as playing.
                None if start.elapsed() >= BLOCKING_SCRIPT => ctl.set(Phase::Playing),
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(500));
        }

        // Phase 2: until every game process has gone.
        ctl.set(Phase::Playing);
        let played = Instant::now();
        let mut last_full = Instant::now();
        let mut gone_since: Option<Instant> = None;
        let mut stop_at: Option<Instant> = None;
        let mut killed_at: Option<Instant> = None;
        let has_post = !self.emulator.post_script.trim().is_empty();
        loop {
            if ctl.stop_requested() && stop_at.is_none() {
                log::info!("Close requested; running post script");
                stop_at = Some(Instant::now());
                ctl.set(Phase::Exiting);
                self.run_post_script(ctl);
            }
            if let Some(at) = stop_at {
                let limit = if has_post { KILL_AFTER } else { KILL_AFTER_NO_SCRIPT };
                let forced = ctl.force_requested();
                if killed_at.is_none() && (forced || at.elapsed() >= limit) {
                    if forced {
                        log::info!("Force close requested; ending the game's processes");
                    }
                    killed_at = Some(Instant::now());
                    tracker.kill_all();
                }
            }
            if killed_at.is_some_and(|at| at.elapsed() >= GIVE_UP_AFTER_KILL) {
                log::warn!("Some game processes couldn't be ended; returning to the menu anyway");
                break;
            }
            // Mostly just check the processes already found; rescan everything
            // now and then (new child processes) and before believing it's over.
            let full_every = if played.elapsed() < FULL_SCAN_SETTLED_AFTER { FULL_SCAN_EVERY } else { FULL_SCAN_EVERY_SETTLED };
            let alive = if gone_since.is_none() && last_full.elapsed() < full_every && tracker.known_alive() {
                true
            } else {
                last_full = Instant::now();
                let found = !tracker.scan().is_empty();
                ctl.set_pids(&tracker.known);
                found
            };
            let confirm = if stop_at.is_some() || played.elapsed() > STUB_WINDOW { EXIT_CONFIRM_SETTLED } else { EXIT_CONFIRM };
            if alive {
                gone_since = None;
            } else if gone_since.get_or_insert_with(Instant::now).elapsed() >= confirm {
                log::info!("Game processes gone; returning to the menu");
                break;
            }
            // Poll faster once everything looks gone, so the exit is noticed
            // quickly; while the game runs, its exit ends the wait at once.
            tracker.watch.wait(Duration::from_millis(if gone_since.is_some() { 75 } else { 250 }));
        }
        (Outcome::Finished { secs: played.elapsed().as_secs() }, stop_at.is_some())
    }

    /// A close request while the game was still loading: runs the post
    /// (close) script, then ends whatever the launch script started, including
    /// game processes that only show up in the next few seconds.
    fn close_while_loading(&self, script: &mut Option<Script>, tracker: &mut Tracker, ctl: &Control, start: Instant) -> Outcome {
        log::info!("Close requested while loading; running post script");
        ctl.set(Phase::Exiting);
        self.run_post_script(ctl);
        // A launch script still running after this long was being shown as the game.
        let blocking = script.as_mut().is_some_and(|s| !s.finished()) && start.elapsed() >= BLOCKING_SCRIPT;
        if let Some(s) = script.as_mut() {
            s.end();
        }
        let watch = Instant::now();
        let mut quiet_since: Option<Instant> = None;
        while watch.elapsed() < LATE_START_WATCH {
            if tracker.kill_all() {
                quiet_since = None;
            } else if quiet_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(3) {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if blocking {
            Outcome::Finished { secs: start.elapsed().as_secs() }
        } else {
            Outcome::NeverStarted
        }
    }
}

/// A token's value as it must appear in a .bat file to come out unchanged:
/// cmd reads `%` there as the start of a variable (`100% Pinball.vpx` would
/// lose its `%`, `%PATH%.vpx` would become the PATH), so it is doubled.
/// Other special characters (`&`, `^`, `|`, ...) are left alone: escaping them
/// would break the usual quoted use (`"[GAMEFULLNAME]"`), where they're safe.
fn batch_escape(value: &str) -> String {
    value.replace('%', "%%")
}

/// Writes `body` to a temp .bat and starts it hidden in `cwd`.
fn start_bat(label: &'static str, body: &str, cwd: &Path) -> Result<Script> {
    let seq = BAT_SEQ.fetch_add(1, Ordering::Relaxed);
    let bat = std::env::temp_dir().join(format!("{}{label}-{}-{seq}.bat", rp_db::TEMP_PREFIX, std::process::id()));
    std::fs::write(&bat, body).with_context(|| format!("writing {}", bat.display()))?;
    let mut cmd = Command::new(system_exe("cmd.exe"));
    cmd.current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Quoted for cmd itself: Rust only quotes paths with spaces, so a
        // temp folder like C:\Users\R&D\... would otherwise split at the `&`.
        cmd.raw_arg(format!("/s /c \"\"{}\"\"", bat.display()));
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    cmd.arg("/c").arg(&bat);
    match cmd.spawn() {
        Ok(child) => Ok(Script { child, bat, label, started: Instant::now(), ran: None }),
        Err(e) => {
            let _ = std::fs::remove_file(&bat);
            Err(e).with_context(|| format!("running {label} script in {}", cwd.display()))
        }
    }
}

/// The .bat body for one of Popper's Global Config scripts: [STARTDIR]
/// filled (the only token Popper's global scripts get), CRLF line endings,
/// UTF-8 switched on when needed.
fn global_batch_body(popper_dir: &Path, script: &str) -> String {
    let mut start_dir = popper_dir.display().to_string();
    if !start_dir.ends_with('\\') {
        start_dir.push('\\');
    }
    let start_dir = batch_escape(&start_dir);
    let mut out = String::with_capacity(script.len());
    let mut rest = script;
    while let Some(at) = rest.to_ascii_lowercase().find("[startdir]") {
        out.push_str(&rest[..at]);
        out.push_str(&start_dir);
        rest = &rest[at + "[startdir]".len()..];
    }
    out.push_str(rest);
    let body = out.replace("\r\n", "\n").replace('\n', "\r\n");
    if body.is_ascii() {
        body
    } else {
        format!("@chcp 65001 >nul\r\n{body}")
    }
}

/// Runs one of Popper's Global Config scripts (its "startup" or "close"
/// batch) hidden, in Popper's folder, as Popper's menu does when it starts
/// and closes. With `wait`, waits for it up to that long and then ends it;
/// without, leaves it running and returns at once.
pub fn run_global_script(popper_dir: &Path, label: &'static str, script: &str, wait: Option<Duration>) {
    if script.trim().is_empty() {
        return;
    }
    log::info!("Running Popper's {label} script");
    match start_bat(label, &global_batch_body(popper_dir, script), popper_dir) {
        Ok(mut s) => match wait {
            Some(limit) => s.wait_up_to(limit, || false),
            // Its .bat is deleted with the other temp files on a later start.
            None => drop(s),
        },
        Err(e) => log::warn!("Popper's {label} script: {e:#}"),
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The pid in one of our temp file names (after the prefix): "<pid>.db",
/// "<pid>-<n>.db" or "<label>-<pid>[-<n>].bat". None if it isn't one of ours.
fn temp_file_pid(rest: &str) -> Option<Option<u32>> {
    let (stem, pid_at) = match (rest.strip_suffix(".db"), rest.strip_suffix(".bat")) {
        (Some(s), _) => (s, 0),
        (_, Some(s)) => (s, 1),
        _ => return None,
    };
    Some(stem.split('-').nth(pid_at).and_then(|p| p.parse().ok()))
}

/// Deletes temp files (.db copies, .bat scripts) left by earlier runs that
/// didn't exit cleanly. Files of a copy that is still running are skipped
/// (its pid is in the name): a running game's scripts must stay.
pub fn remove_stale_temp_files() {
    let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else { return };
    let mut sys = System::new().ok();
    if let Some(s) = sys.as_mut() {
        s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    }
    let running = |pid: u32| pid == std::process::id() || sys.as_ref().is_none_or(|s| s.process(Pid::from_u32(pid)).is_some());
    for entry in dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(rp_db::TEMP_PREFIX) else { continue };
        match temp_file_pid(rest) {
            Some(Some(pid)) if running(pid) => {}
            Some(_) => {
                let _ = std::fs::remove_file(entry.path());
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> LaunchJob {
        LaunchJob {
            popper_dir: PathBuf::from(r"C:\vPinball\PinUPSystem"),
            emulator: Emulator {
                id: 1,
                name: "Visual Pinball X".into(),
                media_dir: None,
                games_dir: Some(PathBuf::from(r"C:\vPinball\Tables")),
                roms_dir: None,
                launch_dir: Some(PathBuf::from(r"C:\vPinball\VisualPinball")),
                launch_script: String::new(),
                post_script: String::new(),
                keep_displays: vec![],
                process_name: None,
            },
            game: Game {
                id: 7,
                emu_id: 1,
                name: "Attack".into(),
                display: "Attack".into(),
                file_name: "Attack from Mars.vpx".into(),
                manufacturer: None,
                year: None,
                players: None,
                rom: Some("afm_113b".into()),
                alt_exe: None,
                custom: [None, None, None],
                alt_mode: None,
                tags: vec![],
                rating: 0,
            },
            ignore: vec!["Helper.EXE".into()],
        }
    }

    #[test]
    fn ending_nothing_running_returns_at_once() {
        let t = Instant::now();
        assert!(end_processes(None, &["no-such-program-xyz"], &[], CLOSE_GRACE).is_empty());
        assert!(end_processes(Some(u32::MAX), &[""], &[""], CLOSE_GRACE).is_empty());
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn fills_tokens_case_insensitively_and_keeps_unknown_ones() {
        let j = job();
        let mut unknown = Vec::new();
        let out = j.fill_noting(r#"cd /d "[DIREMU]" & START "" x.exe "[gamename]" [GAMEEXT] [Rom] [ALTEXE]|[STARTDIR]x [NOPE] [a] [open"#, &mut unknown, false);
        assert_eq!(out, r#"cd /d "C:\vPinball\VisualPinball" & START "" x.exe "Attack from Mars" .vpx afm_113b |C:\vPinball\PinUPSystem\x [NOPE] [a] [open"#);
        assert_eq!(unknown, ["NOPE"]);
        assert_eq!(j.fill("[GAMENAME][GAMEEXT]"), "Attack from Mars.vpx");
        // The joined path uses the host separator, so only check its ends here.
        let full = j.fill("[GAMEFULLNAME]");
        assert!(full.starts_with(r"C:\vPinball\Tables") && full.ends_with("Attack from Mars.vpx"));
    }

    #[test]
    fn global_scripts_get_startdir_in_any_case() {
        let body = global_batch_body(Path::new(r"C:\vPinball\PinUPSystem"), "cd [STARTDIR]\n[startdir]x [ROM]");
        assert_eq!(body, "cd C:\\vPinball\\PinUPSystem\\\r\nC:\\vPinball\\PinUPSystem\\x [ROM]");
    }

    #[test]
    fn batch_body_uses_crlf_and_utf8_only_when_needed() {
        let mut j = job();
        assert_eq!(j.batch_body("launch", "echo [ROM]\necho b\r\n"), "echo afm_113b\r\necho b\r\n");
        j.game.rom = Some("café".into());
        assert_eq!(j.batch_body("launch", "echo [ROM]"), "@chcp 65001 >nul\r\necho café");
    }

    #[test]
    fn wait_timeouts_never_wrap_or_mean_forever() {
        assert_eq!(wait_ms(Duration::from_millis(250)), 250);
        assert_eq!(wait_ms(Duration::from_secs(60 * 24 * 3600)), u32::MAX - 1);
    }

    #[test]
    fn percent_signs_in_values_survive_cmd() {
        let mut j = job();
        j.game.file_name = "100% %PATH% Pinball.vpx".into();
        // The script's own % (its variables) are kept; the value's are doubled.
        assert_eq!(j.batch_body("launch", "echo %CD% \"[GAMENAME]\""), "echo %CD% \"100%% %%PATH%% Pinball\"");
        // The log shows the plain value.
        assert_eq!(j.fill("[GAMENAME]"), "100% %PATH% Pinball");
        let body = global_batch_body(Path::new(r"C:\50%off"), "cd [STARTDIR]");
        assert_eq!(body, "cd C:\\50%%off\\");
    }

    #[test]
    fn paths_match_on_whole_components_in_any_spelling() {
        assert_eq!(normalize(r"\\?\C:/vPinball/VisualPinball\\"), r"c:\vpinball\visualpinball");
        let dir = normalize(r"C:\vPinball\VisualPinball\");
        assert!(path_under(&normalize(r"c:\VPINBALL\visualpinball\VPinballX64.exe"), &dir));
        assert!(path_under(&normalize(r"C:/vPinball/VisualPinball/sub/x.exe"), &dir));
        assert!(!path_under(&normalize(r"C:\vPinball\VisualPinballX\VPinballX.exe"), &dir));
        assert!(!path_under(&dir, &dir));
        assert!(!path_under(&normalize(r"C:\x.exe"), ""));
    }

    #[test]
    fn process_names_match_on_prefix_in_any_case() {
        let prefixes = ["vpinball", "b2sbackglassserverexe"];
        for ok in ["VPinballX64.exe", "VPinball99_PhysMod5_Updated.exe", "vpinball8.exe", "B2SBackglassServerEXE.exe"] {
            assert!(named_like(ok, &prefixes), "{ok}");
        }
        for bad in ["PinUpMenu.exe", "XVPinball.exe", "B2SServer.exe", ""] {
            assert!(!named_like(bad, &prefixes), "{bad}");
        }
    }

    #[test]
    fn matcher_uses_folder_process_name_and_ignore_list() {
        let j = job();
        let m = Matcher::new(&j.emulator, &j.ignore);
        assert!(m.can_track());
        assert!(m.matches(r"C:\vPinball\VisualPinball\VPinballX64.exe", "VPinballX64.exe"));
        assert!(!m.matches(r"C:\vPinball\VisualPinball\dmdext.exe", "DMDExt.exe"));
        assert!(!m.matches(r"C:\vPinball\VisualPinball\helper.exe", "helper.exe"));
        assert!(!m.matches(r"C:\Other\game.exe", "game.exe"));

        let mut emu = j.emulator.clone();
        emu.launch_dir = None;
        assert!(!Matcher::new(&emu, &[]).can_track());
        emu.process_name = Some("Pinball FX.exe".into());
        let m = Matcher::new(&emu, &[]);
        assert!(m.can_track());
        assert!(m.matches(r"D:\Games\PinballFX\pinball fx.exe", "Pinball FX.exe"));
        assert!(!m.matches(r"D:\Games\PinballFX\other.exe", "other.exe"));
    }

    #[test]
    fn temp_file_names_give_their_pid() {
        assert_eq!(temp_file_pid("4242.db"), Some(Some(4242)));
        assert_eq!(temp_file_pid("4242-3.db"), Some(Some(4242)));
        assert_eq!(temp_file_pid("launch-4242-0.bat"), Some(Some(4242)));
        assert_eq!(temp_file_pid("post-17.bat"), Some(Some(17)));
        assert_eq!(temp_file_pid("odd.bat"), Some(None), "ours, but no pid: stale");
        assert_eq!(temp_file_pid("backups"), None);
        assert_eq!(temp_file_pid("4242.txt"), None);
    }

    #[test]
    fn control_reports_phase_and_stop() {
        let c = Control::default();
        assert_eq!(c.phase(), Phase::Launching);
        c.set(Phase::Playing);
        assert_eq!(c.phase(), Phase::Playing);
        assert!(!c.stop_requested());
        c.request_stop();
        assert!(c.stop_requested());
        assert!(!c.force_requested());
        c.request_force();
        assert!(c.force_requested() && c.stop_requested());
        assert!(c.game_pids().is_empty());
        c.set_pids(&[Pid::from_u32(42)]);
        assert_eq!(c.game_pids(), [42]);
    }
}
