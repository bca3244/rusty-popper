//! Windows' own volume, for the phone remote's Sound & Volume: the master
//! volume of the sound device VPX plays on (else Windows' default one), as
//! the slider on the taskbar has it. It counts for everything on that device,
//! not for one table.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Volume {
    /// The device, as Windows names it.
    pub device: String,
    /// Percent, as on the taskbar.
    pub level: u32,
    pub muted: bool,
}

/// What to change; `None` leaves it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Change {
    pub level: Option<u32>,
    pub muted: Option<bool>,
}

/// Whether two device names are the same (some have runs of spaces, which
/// don't always come through).
fn same_device(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// Makes `change`, if any, and reads the volume. `device`: VPX's.
#[cfg(windows)]
pub fn volume(device: Option<&str>, change: Change) -> Result<Volume, String> {
    // On a thread of its own, so that COM is set up (and closed) for this only.
    let device = device.map(str::to_string);
    let run = move || com::volume(device.as_deref(), change).map_err(|e| format!("Windows' volume can't be reached: {}", e.message()));
    let thread = std::thread::Builder::new().name("volume".into()).spawn(run).map_err(|e| e.to_string())?;
    thread.join().unwrap_or_else(|_| Err("Windows' volume can't be reached".into()))
}

#[cfg(not(windows))]
pub fn volume(_device: Option<&str>, _change: Change) -> Result<Volume, String> {
    Err("Only on Windows".into())
}

#[cfg(windows)]
mod com {
    use super::{same_device, Change, Volume};
    use windows::core::Result;
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};

    /// Closes COM on this thread when dropped.
    struct Com;

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: made only after CoInitializeEx went through on this thread.
            unsafe { CoUninitialize() };
        }
    }

    fn name(device: &IMMDevice) -> Result<String> {
        // SAFETY: a live device; the property is freed when dropped.
        unsafe { Ok(device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string()) }
    }

    pub fn volume(wanted: Option<&str>, change: Change) -> Result<Volume> {
        // SAFETY: COM is initialised on this thread first, and `_com` (declared
        // before every interface) is dropped after them. Pointers are to locals.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let _com = Com;
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let mut found = None;
            if let Some(wanted) = wanted {
                let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
                found = (0..list.GetCount()?).filter_map(|i| list.Item(i).ok()).find(|d| name(d).is_ok_and(|n| same_device(&n, wanted)));
            }
            let device = match found {
                Some(d) => d,
                None => all.GetDefaultAudioEndpoint(eRender, eMultimedia)?,
            };
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            if let Some(level) = change.level {
                volume.SetMasterVolumeLevelScalar(level.min(100) as f32 / 100.0, std::ptr::null())?;
            }
            if let Some(muted) = change.muted {
                volume.SetMute(muted, std::ptr::null())?;
            }
            Ok(Volume { device: name(&device)?, level: (volume.GetMasterVolumeLevelScalar()? * 100.0).round() as u32, muted: volume.GetMute()?.as_bool() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names_match_whatever_their_spaces() {
        assert!(same_device("Speakers (2- USB Sound Device        )", "Speakers (2- USB Sound Device )"));
        assert!(!same_device("Speakers (2- USB Sound Device )", "Speakers (USB Sound Device )"));
    }
}
