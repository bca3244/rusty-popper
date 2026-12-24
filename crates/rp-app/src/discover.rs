//! Finding PinUP Popper's folder (the one holding PUPDatabase.db).
//!
//! Order: `--popper`, then `[paths] popper_dir` in rusty-popper.toml, then
//! the default C:\vPinball\PinUPSystem, then where Windows says PinUpPlayer
//! is registered (Popper's installer registers it as a COM server), then the
//! usual install folders on every drive. Also finds Visual Pinball X 10.9
//! for its standalone mode.

use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

pub const DEFAULT_POPPER_DIR: &str = r"C:\vPinball\PinUPSystem";

/// Where Popper was found, and whether it took a search to find it (worth
/// saving to rusty-popper.toml so the next start doesn't search again).
pub struct Found {
    pub dir: PathBuf,
    pub searched: bool,
}

fn has_db(dir: &Path) -> bool {
    dir.join("PUPDatabase.db").is_file()
}

pub fn find_popper(explicit: Option<PathBuf>, configured: Option<PathBuf>) -> Result<Found> {
    if let Some(dir) = explicit {
        if has_db(&dir) {
            return Ok(Found { dir, searched: false });
        }
        bail!("no PUPDatabase.db in {} (from --popper)", dir.display());
    }
    if let Some(dir) = &configured {
        if has_db(dir) {
            return Ok(Found { dir: dir.clone(), searched: false });
        }
        log::warn!("popper_dir {} in rusty-popper.toml has no PUPDatabase.db; looking elsewhere", dir.display());
    }
    let default = PathBuf::from(DEFAULT_POPPER_DIR);
    if has_db(&default) {
        // Only worth saving if the toml pointed somewhere wrong.
        return Ok(Found { dir: default, searched: configured.is_some() });
    }
    let mut checked: Vec<PathBuf> = configured.into_iter().chain([default]).collect();
    if let Some(dir) = registered_popper_dir() {
        if has_db(&dir) {
            log::info!("Found Popper through its PinUpPlayer registration: {}", dir.display());
            return Ok(Found { dir, searched: true });
        }
        checked.push(dir);
    }
    for dir in drive_candidates() {
        if has_db(&dir) {
            log::info!("Found Popper at {}", dir.display());
            return Ok(Found { dir, searched: true });
        }
        checked.push(dir);
    }
    let shown: Vec<String> = checked.iter().take(8).map(|p| p.display().to_string()).collect();
    bail!(
        "couldn't find PinUP Popper (no PUPDatabase.db in {}{}). Set popper_dir under [paths] in rusty-popper.toml to Popper's PinUPSystem folder",
        shown.join(", "),
        if checked.len() > shown.len() { ", ..." } else { "" }
    )
}

/// The folder of PinUpPlayer.exe as registered with Windows, if any.
fn registered_popper_dir() -> Option<PathBuf> {
    let clsid = reg_string(r"PinUpPlayer.PinDisplay\Clsid")?;
    let server = [format!(r"WOW6432Node\CLSID\{clsid}\LocalServer32"), format!(r"CLSID\{clsid}\LocalServer32")]
        .iter()
        .find_map(|k| reg_string(k))?;
    // The value can be quoted and can carry arguments: keep just the exe path.
    let exe = if let Some(rest) = server.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest).to_string()
    } else {
        let lower = server.to_ascii_lowercase();
        match lower.find(".exe") {
            Some(i) => server[..i + 4].to_string(),
            None => server.clone(),
        }
    };
    Path::new(exe.trim()).parent().map(Path::to_path_buf)
}

/// The DLL (for programs like this one) of a class registered with Windows.
pub fn registered_dll(class: &str) -> Option<PathBuf> {
    let clsid = reg_string(&format!(r"{class}\CLSID"))?;
    Some(reg_string(&format!(r"CLSID\{clsid}\InprocServer32"))?.trim_matches('"').into())
}

/// Default value of a key under HKEY_CLASSES_ROOT.
fn reg_string(subkey: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_REG_SZ};
    let key: Vec<u16> = subkey.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_CLASSES_ROOT, key.as_ptr(), std::ptr::null(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size)
    };
    if rc != 0 {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]).trim_end_matches('\0').to_string())
}

/// The usual PinUPSystem locations on every drive, plus any top-level folder
/// that has a PinUPSystem inside it.
fn drive_candidates() -> Vec<PathBuf> {
    const USUAL: &[&str] = &[
        r"vPinball\PinUPSystem",
        r"PinUPSystem",
        r"Pinball\PinUPSystem",
        r"Visual Pinball\PinUPSystem",
        r"PinUP\PinUPSystem",
        r"Games\PinUPSystem",
        r"Games\vPinball\PinUPSystem",
    ];
    let mut out = Vec::new();
    for letter in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if !root.is_dir() {
            continue;
        }
        for rel in USUAL {
            out.push(root.join(rel));
        }
        if let Ok(entries) = std::fs::read_dir(&root) {
            for e in entries.flatten().take(400) {
                let p = e.path().join("PinUPSystem");
                if e.path().is_dir() && !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// A Visual Pinball X 10.9 install used on its own (no Popper).
#[derive(Debug, Clone, PartialEq)]
pub struct Vpx {
    /// Its folder (holding the exe).
    pub root: PathBuf,
    pub exe: PathBuf,
    /// Its settings, read when found (button mappings, screens, table folders).
    pub ini: rp_config::vpx::Ini,
    pub ini_path: Option<PathBuf>,
    /// The folders scanned for tables.
    pub tables: Vec<PathBuf>,
}

/// The exe VPX 10.9 (from Beta 2) ships as; any other `VPinballX*.exe` is
/// taken when it's missing.
const VPX_EXES: &[&str] = &["VPinballX_BGFX64.exe"];

/// An exe's file version (`10.9.0.7328`), from its version resource.
#[cfg(windows)]
pub fn file_version(exe: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    if unsafe { GetFileVersionInfoW(wide.as_ptr(), 0, size, buf.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let root: Vec<u16> = "\\".encode_utf16().chain(Some(0)).collect();
    let (mut info, mut len): (*mut std::ffi::c_void, u32) = (std::ptr::null_mut(), 0);
    if unsafe { VerQueryValueW(buf.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) } == 0 || info.is_null() || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    // SAFETY: VerQueryValueW pointed `info` at a VS_FIXEDFILEINFO inside `buf`, which outlives this read.
    let f = unsafe { std::ptr::read_unaligned(info as *const VS_FIXEDFILEINFO) };
    Some(format!("{}.{}.{}.{}", f.dwFileVersionMS >> 16, f.dwFileVersionMS & 0xffff, f.dwFileVersionLS >> 16, f.dwFileVersionLS & 0xffff))
}

#[cfg(not(windows))]
pub fn file_version(_exe: &Path) -> Option<String> {
    None
}

/// The VPX exe in `dir`. When `strict` (a folder found by searching, not
/// one the user named), only if it looks like a 10.9 install: VPX's own
/// frontend assets (new in 10.9) or "10.9" in the folder name.
pub fn vpx_exe(dir: &Path, strict: bool) -> Option<PathBuf> {
    let exe = VPX_EXES.iter().map(|e| dir.join(e)).find(|p| p.is_file()).or_else(|| {
        let mut any: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                n.starts_with("vpinballx") && n.ends_with(".exe")
            })
            .collect();
        // A 64-bit build first, then BGFX, then by name.
        any.sort_by_key(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            (n.contains("64"), n.contains("bgfx"), n)
        });
        any.pop()
    })?;
    let name = dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    (!strict || dir.join("assets").join("frontend").is_dir() || name.contains("10.9") || name.contains("10_9")).then_some(exe)
}

/// Looks for VPX 10.9: `[paths] vpx_dir`, then the folders around the
/// table folders its settings name, then the top two folder levels of every
/// drive (e.g. C:\VPinballX_BGFX-10.9.0, C:\vPinball\VPX109) when `deep`. The table
/// folders: `[paths] vpx_tables`, else VPX's `[Frontend] TableFolders`,
/// else a `Tables` folder inside its own. `None` if no install was found;
/// an install with no table folder comes back with `tables` empty.
pub fn find_vpx(configured: Option<&Path>, configured_tables: Option<&str>, deep: bool) -> Option<(Vpx, bool)> {
    use rp_config::vpx;
    let appdata_ini = vpx::ini_candidates(None).into_iter().find(|p| p.is_file());
    let appdata = appdata_ini.as_deref().and_then(|p| vpx::Ini::read(p).ok()).unwrap_or_default();
    let mut searched = false;
    let root = configured
        .filter(|d| match vpx_exe(d, false) {
            Some(_) => true,
            None => {
                log::warn!("{} has no VPinballX exe; looking elsewhere", d.display());
                false
            }
        })
        .map(Path::to_path_buf)
        .or_else(|| {
            searched = true;
            let near_tables = appdata.table_folders().into_iter().flat_map(|t| t.ancestors().skip(1).take(2).map(Path::to_path_buf).collect::<Vec<_>>());
            let drives = deep.then(vpx_drive_candidates).into_iter().flatten();
            near_tables.chain(drives).find(|d| vpx_exe(d, true).is_some())
        })?;
    let exe = vpx_exe(&root, false)?;
    // A portable install keeps its settings next to the exe.
    let ini_path = vpx::ini_candidates(Some(&root)).into_iter().find(|p| p.is_file());
    let ini = match &ini_path {
        Some(p) if Some(p) != appdata_ini.as_ref() => vpx::Ini::read(p).unwrap_or_default(),
        _ => appdata,
    };
    let existing = |list: Vec<PathBuf>| list.into_iter().filter(|p| p.is_dir()).collect::<Vec<_>>();
    let mut tables = configured_tables.map(vpx::split_folders).map(existing).unwrap_or_default();
    if tables.is_empty() {
        tables = existing(ini.table_folders());
    }
    if tables.is_empty() {
        tables = existing(vec![root.join("Tables")]);
    }
    log::info!("VPX 10.9: {} (version {}; settings {}); tables in {}", exe.display(), file_version(&exe).unwrap_or_else(|| "unknown".into()), ini_path.as_ref().map_or("not found".into(), |p| p.display().to_string()), if tables.is_empty() { "(none found)".into() } else { tables.iter().map(|t| t.display().to_string()).collect::<Vec<_>>().join("; ") });
    Some((Vpx { root, exe, ini, ini_path, tables }, searched))
}

/// Every drive's top-level folders and the folders one level inside them.
fn vpx_drive_candidates() -> impl Iterator<Item = PathBuf> {
    (b'C'..=b'Z').flat_map(|letter| {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        let top: Vec<PathBuf> = std::fs::read_dir(&root).map(|l| l.flatten().take(400).map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
        let inner: Vec<PathBuf> = top
            .iter()
            .filter(|p| !is_system_folder(p))
            .flat_map(|p| std::fs::read_dir(p).map(|l| l.flatten().take(200).map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>()).unwrap_or_default())
            .collect();
        top.into_iter().chain(inner)
    })
}

/// Folders not worth looking inside for a pinball install.
fn is_system_folder(p: &Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(n.as_str(), "windows" | "users" | "programdata" | "$recycle.bin" | "system volume information" | "recovery" | "perflogs" | "msocache")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a machine with Popper installed this prints its folder; elsewhere None.
    #[test]
    fn registry_lookup_does_not_panic() {
        println!("registered Popper dir: {:?}", registered_popper_dir());
    }

    #[test]
    fn bad_explicit_path_is_an_error() {
        let e = find_popper(Some(PathBuf::from(r"Z:\no\such\dir")), None).err().unwrap();
        assert!(e.to_string().contains("--popper"));
    }

    #[test]
    fn vpx_109_is_told_from_older_installs() {
        let dir = std::env::temp_dir().join(format!("rp-vpx-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("VPinballX_GL64.exe"), b"x").unwrap();
        assert_eq!(vpx_exe(&dir, true), None); // a 10.8 folder
        assert_eq!(vpx_exe(&dir, false), Some(dir.join("VPinballX_GL64.exe"))); // unless named by the user
        std::fs::create_dir_all(dir.join("assets").join("frontend")).unwrap();
        assert_eq!(vpx_exe(&dir, true), Some(dir.join("VPinballX_GL64.exe")));
        std::fs::write(dir.join("VPinballX_BGFX64.exe"), b"x").unwrap();
        assert_eq!(vpx_exe(&dir, true), Some(dir.join("VPinballX_BGFX64.exe")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn drive_candidates_include_the_default_layout() {
        assert!(drive_candidates().iter().any(|p| p.ends_with(r"vPinball\PinUPSystem")));
    }
}