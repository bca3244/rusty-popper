//! Small Win32 helpers: which window has the foreground, taking it back, and
//! attaching to the console the exe was started from.

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_MENU};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, GW_HWNDPREV, SM_CMONITORS,
};

/// Why Windows isn't showing this desktop on the cabinet's screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Away {
    /// It's in a Remote Desktop session, on a display of that session's own.
    RemoteDesktop,
    /// It's on no screen at all: a Remote Desktop session was closed (or
    /// somebody else signed in) and the cabinet waits at the sign-in screen.
    SignedOut,
}

impl Away {
    /// From Windows' connect state and client protocol for our session.
    fn from_session(state: i32, protocol: u16) -> Option<Away> {
        use windows_sys::Win32::System::RemoteDesktop::WTSDisconnected;
        /// `WTSClientProtocolType` for Remote Desktop (0 is the PC's own screens).
        const RDP: u16 = 2;
        if state == WTSDisconnected {
            Some(Away::SignedOut)
        } else {
            (protocol == RDP).then_some(Away::RemoteDesktop)
        }
    }

    /// A heading and a text that tell the phone's user about it.
    pub fn words(self) -> (&'static str, &'static str) {
        match self {
            Away::RemoteDesktop => (
                "Remote Desktop Is Active",
                "Someone is connected to the cabinet with Remote Desktop, and Windows turns the cabinet's own screens off for that. Close Remote Desktop and sign in at the cabinet, and the pictures come back.",
            ),
            Away::SignedOut => (
                "Cabinet Is at the Sign-In Screen",
                "Windows isn't showing Rusty Popper on the cabinet's screens, as happens after Remote Desktop is closed. Sign in at the cabinet, and the pictures come back.",
            ),
        }
    }
}

/// Whether Windows has taken the cabinet's screens away from this desktop.
/// Where Windows can't say, they count as there.
pub fn away() -> Option<Away> {
    use windows_sys::Win32::System::RemoteDesktop::{WTSClientProtocolType, WTSConnectState};
    Away::from_session(session_info(WTSConnectState)?, session_info(WTSClientProtocolType)?)
}

/// A number Windows keeps about the session this program runs in.
fn session_info<T: Copy>(what: i32) -> Option<T> {
    use windows_sys::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTS_CURRENT_SESSION};
    let (mut buf, mut len) = (std::ptr::null_mut(), 0u32);
    unsafe {
        // The null handle is this PC.
        if WTSQuerySessionInformationW(std::ptr::null_mut(), WTS_CURRENT_SESSION, what, &mut buf, &mut len) == 0 || buf.is_null() {
            return None;
        }
        let value = (len as usize >= size_of::<T>()).then(|| buf.cast::<T>().read_unaligned());
        WTSFreeMemory(buf.cast());
        value
    }
}

/// How many monitors the desktop is on right now.
pub fn monitors() -> i32 {
    unsafe { GetSystemMetrics(SM_CMONITORS) }
}

/// Who owns the foreground (keyboard focus) right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foreground {
    /// One of our windows.
    Ours,
    /// Nothing, or the Windows shell (desktop, taskbar): nobody is using
    /// another program, so the menu may take the focus back.
    Shell,
    /// Another program's window covering one of our screens (a game started
    /// elsewhere, a maximized tool): that program is what's being used.
    Other,
    /// Another program's smaller window (a dialog, a notification).
    Popup,
}

/// Does a window rectangle cover the whole of screen `(x, y, w, h)`?
fn covers(r: &RECT, (x, y, w, h): (i32, i32, i32, i32)) -> bool {
    r.left <= x && r.top <= y && r.right >= x + w && r.bottom >= y + h
}

/// Does a window rectangle cover nearly all (90% or more) of screen
/// `(x, y, w, h)`? Forgives a game window a few pixels short or offset.
fn mostly_covers(r: &RECT, (x, y, w, h): (i32, i32, i32, i32)) -> bool {
    let iw = (r.right.min(x + w) - r.left.max(x)).max(0) as i64;
    let ih = (r.bottom.min(y + h) - r.top.max(y)).max(0) as i64;
    let area = w as i64 * h as i64;
    area > 0 && iw * ih * 10 >= area * 9
}

/// Window classes of the Windows shell (desktop, taskbars).
fn is_shell_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// The class name of window `hwnd`.
unsafe fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

/// Who has the foreground; `screens` are our screens as `(x, y, width, height)`.
pub fn foreground(screens: &[(i32, i32, i32, i32)]) -> Foreground {
    foreground_of(screens).0
}

/// Who has the foreground, and the process id that window belongs to (0 for none).
pub fn foreground_of(screens: &[(i32, i32, i32, i32)]) -> (Foreground, u32) {
    let mut pid = 0u32;
    let who = unsafe { classify(screens, &mut pid) };
    (who, pid)
}

unsafe fn classify(screens: &[(i32, i32, i32, i32)], pid: &mut u32) -> Foreground {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return Foreground::Shell;
        }
        GetWindowThreadProcessId(fg, pid);
        if *pid == GetCurrentProcessId() {
            return Foreground::Ours;
        }
        if is_shell_class(&class_of(fg)) {
            return Foreground::Shell;
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(fg, &mut r) != 0 && screens.iter().any(|s| covers(&r, *s)) {
            Foreground::Other
        } else {
            Foreground::Popup
        }
    }
}

/// Another program's foreground window that is visible and covers (nearly)
/// all of screen `(x, y, w, h)`: its process id and, for the log, its class,
/// title and rectangle. `None` for our own windows, the shell, minimized or
/// hidden windows, and anything much smaller than the screen.
pub fn foreground_covering(screen: (i32, i32, i32, i32)) -> Option<(u32, String)> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == GetCurrentProcessId() {
            return None;
        }
        let class = class_of(fg);
        if is_shell_class(&class) {
            return None;
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(fg, &mut r) == 0 || !mostly_covers(&r, screen) {
            return None;
        }
        let mut title = [0u16; 128];
        let n = GetWindowTextW(fg, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        let title = String::from_utf16_lossy(&title[..n.min(title.len())]);
        Some((pid, format!("{class} \"{title}\" at {},{} {}x{}", r.left, r.top, r.right - r.left, r.bottom - r.top)))
    }
}

/// Is our window `ours` (an integer handle) hidden behind a visible window
/// of one of `pids` that covers the whole of its screen `(x, y, w, h)`? (A
/// table's own score view or DMD window over a screen the emulator keeps,
/// say.) Only windows above ours count, so a game window that our screen is
/// drawn over doesn't. No pids: can't tell, so not hidden.
pub fn covered_by(ours: isize, pids: &[u32], screen: (i32, i32, i32, i32)) -> bool {
    if ours == 0 || pids.is_empty() {
        return false;
    }
    unsafe {
        // Walk up the z-order from our window (bounded, in case it changes under us).
        let mut w = GetWindow(ours as HWND, GW_HWNDPREV);
        for _ in 0..4096 {
            if w.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, &mut pid);
            if pids.contains(&pid) && IsWindowVisible(w) != 0 && IsIconic(w) == 0 {
                let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                if GetWindowRect(w, &mut r) != 0 && covers(&r, screen) {
                    return true;
                }
            }
            w = GetWindow(w, GW_HWNDPREV);
        }
        false
    }
}

/// Brings `hwnd` (one of our windows, as an integer handle) to the foreground.
/// Windows refuses a plain SetForegroundWindow from a background process
/// unless the user has just pressed Alt, so when the plain request fails an
/// Alt press is sent first. (Nothing here waits on the program in front, so a
/// hung game can't hang the menu.) Returns whether the window got the focus.
pub fn force_foreground(hwnd: isize) -> bool {
    let hwnd = hwnd as HWND;
    unsafe {
        BringWindowToTop(hwnd);
        if SetForegroundWindow(hwnd) != 0 && GetForegroundWindow() == hwnd {
            return true;
        }
        keybd_event(VK_MENU as u8, 0, 0, 0);
        let taken = SetForegroundWindow(hwnd) != 0;
        keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
        taken
    }
}

/// The menu's playfield window title (see `window_attrs`): how a second copy
/// finds the one already running.
pub const PLAYFIELD_TITLE: &str = "Rusty Popper PlayField";

/// Brings the copy of the menu that's already running to the front (a second
/// launch from a desktop shortcut, say), unless a game or other program
/// fills its playfield: that's being played, and the menu stays behind it.
/// Returns whether its window was found.
pub fn show_running_copy() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let title: Vec<u16> = PLAYFIELD_TITLE.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            return false;
        }
        // Hidden: a table started elsewhere has the screens.
        if IsWindowVisible(hwnd) == 0 {
            return true;
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(hwnd, &mut r) == 0 {
            return true;
        }
        // Some(..): the menu itself or a game is in front already.
        if foreground_covering((r.left, r.top, r.right - r.left, r.bottom - r.top)).is_none() {
            force_foreground(hwnd as isize);
        }
        true
    }
}

/// Asks for the foreground without insisting (Windows may say no).
pub fn request_foreground(hwnd: isize) {
    unsafe {
        SetForegroundWindow(hwnd as HWND);
    }
}

/// When started from a terminal, send output there (a GUI-subsystem exe has
/// no console of its own). Does nothing when started from Explorer or a
/// scheduled task.
pub fn attach_parent_console() {
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// The single-instance mutex while this copy holds it (0: not held).
static INSTANCE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Makes this the only running copy of the menu: waits up to `wait` for
/// another copy to exit (one this replaces: a restart, an update) and
/// returns false if it's still running then. Two copies would fight over
/// the screens, and one would delete the other's temp files.
pub fn single_instance(wait: std::time::Duration) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
    let name: Vec<u16> = "Local\\RustyPopperMenu\0".encode_utf16().collect();
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if h.is_null() {
        // Can't tell: better two copies than none.
        return true;
    }
    // WAIT_ABANDONED: the last holder died without letting go; it's ours now.
    match unsafe { WaitForSingleObject(h, wait.as_millis().min(u32::MAX as u128 - 1) as u32) } {
        WAIT_OBJECT_0 | WAIT_ABANDONED => {
            INSTANCE.store(h as isize, std::sync::atomic::Ordering::Relaxed);
            true
        }
        _ => {
            unsafe { CloseHandle(h) };
            false
        }
    }
}

/// Lets a copy started next take over (before an error screen waits for a
/// button, say). Exiting does this too.
pub fn release_instance() {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::ReleaseMutex;
    let h = INSTANCE.swap(0, std::sync::atomic::Ordering::Relaxed) as HANDLE;
    if !h.is_null() {
        unsafe {
            ReleaseMutex(h);
            CloseHandle(h);
        }
    }
}

/// Asks for a folder with Windows' folder picker (`None` if cancelled).
/// Used at setup, when a folder Rusty Popper needs can't be found.
pub fn pick_folder(title: &str) -> Option<std::path::PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
    unsafe {
        // Already initialised on this thread is fine (S_FALSE).
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dlg.GetOptions().ok()?;
        dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        dlg.SetTitle(&HSTRING::from(title)).ok()?;
        dlg.Show(None).ok()?;
        let item = dlg.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        path.map(std::path::PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_desktop_takes_the_screens_away() {
        // (connect state, protocol): 0 is active, 4 disconnected; 0 is the PC's own screens, 2 Remote Desktop.
        assert_eq!(Away::from_session(0, 0), None);
        assert_eq!(Away::from_session(0, 2), Some(Away::RemoteDesktop));
        assert_eq!(Away::from_session(4, 0), Some(Away::SignedOut));
        assert_eq!(Away::from_session(4, 2), Some(Away::SignedOut));
    }


    #[test]
    fn window_must_span_the_whole_screen_to_cover_it() {
        let screen = (1920, 0, 1080, 1920);
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        assert!(covers(&r(1920, 0, 3000, 1920), screen));
        assert!(covers(&r(1912, -8, 3008, 1928), screen)); // maximized windows overhang
        assert!(!covers(&r(2000, 100, 2600, 700), screen));
        assert!(!covers(&r(0, 0, 1920, 1080), screen)); // on another monitor
    }
}
