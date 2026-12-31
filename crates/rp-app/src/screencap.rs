//! Live Screens for the phone remote: small pictures of what each cabinet
//! screen shows right now, the menu or a running table alike.
//!
//! Nothing runs in the background. The first request from the page's Live
//! Screens view opens a DXGI Desktop Duplication of each monitor that holds
//! a cabinet screen (the same capture Windows' own screen recording uses, so
//! exclusive full-screen tables show too). Each reading copies the newest
//! desktop image on the GPU, shrinks it there (mipmaps), and reads back only
//! the small copy, about a megabyte; each screen is cut out of it, turned to
//! face a viewer, and kept as a JPEG for the page to fetch. A Download reads
//! one screen at its full size, once. Readings come at
//! most a little more often than once a second however many phones ask, and
//! the duplication is closed a few seconds after the page stops asking.
//!
//! A monitor in Windows HDR is read as floating point: Windows' own 8-bit
//! picture of one is several times too bright, its highlights cut off to
//! white. `HdrToSdr` puts it back to what an ordinary screen would show.
//!
//! During a Remote Desktop session Windows takes the cabinet's screens away,
//! so there's nothing to capture: the page says so (`win::Away`), and the
//! capture is opened anew once the screens are back.

use crate::win::Away;
use std::time::{Duration, Instant};

/// Answers within this long of the last reading reuse it.
const FRESH: Duration = Duration::from_millis(700);
/// The capture is closed after this long without a request (longer than Fit
/// Table Edges waits between pictures, so it isn't reopened for each).
const IDLE: Duration = Duration::from_secs(8);
/// After the capture couldn't be opened, wait this long before trying again.
const RETRY: Duration = Duration::from_secs(10);
/// A monitor's picture is shrunk (by halves) until its longer side is at most this.
const MAX_EDGE: u32 = 1280;
const JPEG_QUALITY: u8 = 72;
/// Full-size pictures (Download).
const FULL_QUALITY: u8 = 92;
/// Half-size pictures (Playfield Size & Position).
const HALF_QUALITY: u8 = 82;
/// A full-size picture is reused for this long.
const FULL_REUSE: Duration = Duration::from_secs(2);

/// A cabinet screen as the page shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveScreen {
    pub name: &'static str,
    /// Its rectangle on the Windows desktop.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Degrees clockwise that turn what's on it to face someone looking at
    /// the cabinet (it undoes Popper's rotation for that screen).
    pub turn: i32,
}

/// What `/api/screens` answers.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Listing {
    /// Whether the screens could be captured at all.
    pub available: bool,
    /// Why not, when they can't.
    pub error: Option<String>,
    /// Windows has taken the cabinet's screens away: the page's heading and
    /// text for it, in place of the pictures.
    pub away: Option<(&'static str, &'static str)>,
    /// Bumped with each new reading.
    pub seq: u64,
    pub screens: Vec<ListedScreen>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ListedScreen {
    pub name: &'static str,
    /// A picture is ready (`/api/screen.jpg?n=` its place in the list).
    pub ok: bool,
}

/// The capture, open only while the page reads it.
#[derive(Default)]
pub struct Capture {
    screens: Vec<LiveScreen>,
    /// The last full-size picture (screen, when, JPEG): a Download tapped
    /// again soon after is answered from it.
    full_cache: Option<(usize, Instant, Vec<u8>)>,
    gpu: Option<gpu::Gpu>,
    failed: Option<(Instant, String)>,
    /// Windows has taken the cabinet's screens away (Remote Desktop).
    away: Option<Away>,
    /// How many monitors Windows had when the capture was opened.
    monitors: i32,
    jpegs: Vec<Option<Vec<u8>>>,
    seq: u64,
    taken_at: Option<Instant>,
    asked_at: Option<Instant>,
}

impl Capture {
    /// A closed capture of the same screens, to start over after a crash
    /// in this one.
    pub fn fresh(old: &Capture) -> Capture {
        let mut c = Capture::default();
        c.set_screens(old.screens.clone());
        c
    }

    /// Sets which screens the page lists (at start).
    pub fn set_screens(&mut self, screens: Vec<LiveScreen>) {
        self.screens = screens;
        self.jpegs = vec![None; self.screens.len()];
        self.taken_at = None;
    }

    /// Takes a new reading unless the last one is fresh, and lists the screens.
    pub fn read(&mut self) -> Listing {
        let now = Instant::now();
        self.asked_at = Some(now);
        self.look_away(crate::win::away());
        if self.taken_at.is_none_or(|t| now - t >= FRESH) {
            self.take(now);
        }
        Listing {
            available: self.failed.is_none(),
            error: self.failed.as_ref().map(|f| f.1.clone()),
            away: self.away.map(Away::words),
            seq: self.seq,
            screens: self.screens.iter().zip(&self.jpegs).map(|(s, j)| ListedScreen { name: s.name, ok: j.is_some() }).collect(),
        }
    }

    /// Notes whether the cabinet's screens are there. When they go or come
    /// back, the capture and its pictures are dropped: the old ones are of
    /// monitors that no longer exist.
    fn look_away(&mut self, away: Option<Away>) {
        if away == self.away {
            return;
        }
        match away {
            Some(a) => log::info!("Live Screens: no pictures: {}", a.words().0),
            None => log::info!("Live Screens: the cabinet's screens are back"),
        }
        self.away = away;
        self.close();
        self.failed = None;
        self.jpegs.fill(None);
    }

    fn close(&mut self) {
        self.gpu = None;
        self.full_cache = None;
        self.taken_at = None;
    }

    fn take(&mut self, now: Instant) {
        self.look_away(crate::win::away());
        if self.away.is_some() {
            return;
        }
        // A monitor came or went (they return one by one after Remote
        // Desktop): the capture only knows the ones it was opened with.
        let count = crate::win::monitors();
        if self.gpu.is_some() && count != self.monitors {
            self.close();
        }
        if self.gpu.is_none() {
            if self.failed.as_ref().is_some_and(|f| now - f.0 < RETRY) {
                return;
            }
            match gpu::Gpu::open() {
                Ok(g) => {
                    log::info!("Live Screens: capturing {} monitor(s)", g.monitors());
                    self.gpu = Some(g);
                    self.monitors = count;
                    self.failed = None;
                }
                Err(e) => {
                    if self.failed.is_none() {
                        log::warn!("Live Screens: can't capture the screens: {e}");
                    }
                    self.failed = Some((now, e));
                    return;
                }
            }
        }
        let Some(gpu) = self.gpu.as_mut() else { return };
        let monitors = match gpu.grab() {
            Ok(m) => m,
            Err(e) => {
                // The graphics card was reset or removed: open it all again.
                log::warn!("Live Screens: {e}");
                self.gpu = None;
                return;
            }
        };
        let mut changed = false;
        for (s, jpeg) in self.screens.iter().zip(self.jpegs.iter_mut()) {
            // The monitor holding the screen's centre.
            let (cx, cy) = (s.x + s.w / 2, s.y + s.h / 2);
            let Some(m) = monitors.iter().find(|m| cx >= m.x && cy >= m.y && cx < m.x + m.w && cy < m.y + m.h) else { continue };
            // Unchanged since the last reading: keep its picture.
            let (Some(pic), true) = (m.pic, m.changed || jpeg.is_none()) else { continue };
            if let Some(cut) = pic.crop(s.x - m.x, s.y - m.y, s.w, s.h, m.scale) {
                *jpeg = cut.turned(s.turn).jpeg();
                changed = true;
            }
        }
        if changed {
            self.seq += 1;
        }
        self.taken_at = Some(Instant::now());
    }

    /// The playfield's place in the list, and whether its picture stands
    /// upright (taller than wide) as the player sees it.
    pub fn playfield(&self) -> Option<(usize, bool)> {
        let n = self.screens.iter().position(|s| s.name == "Playfield")?;
        let s = &self.screens[n];
        Some((n, if s.turn % 180 == 0 { s.h > s.w } else { s.w > s.h }))
    }

    /// Screen `n`'s latest picture.
    pub fn jpeg(&self, n: usize) -> Option<Vec<u8>> {
        self.jpegs.get(n)?.clone()
    }

    /// Screen `n` at its full size, from the newest desktop image (for Download).
    pub fn full(&mut self, n: usize) -> Option<Vec<u8>> {
        let s = self.screens.get(n)?.clone();
        let now = Instant::now();
        self.asked_at = Some(now);
        self.look_away(crate::win::away());
        // Heavy (the whole monitor read back and encoded): not again for a
        // moment, however often it's asked for.
        if let Some((_, _, jpeg)) = self.full_cache.as_ref().filter(|(m, at, _)| *m == n && now - *at < FULL_REUSE) {
            return Some(jpeg.clone());
        }
        if self.gpu.is_none() || self.taken_at.is_none_or(|t| now - t >= FRESH) {
            self.take(now);
        }
        let (rect, pic) = self.gpu.as_mut()?.full(s.x + s.w / 2, s.y + s.h / 2)?;
        let jpeg = pic.crop(s.x - rect.0, s.y - rect.1, s.w, s.h, 1)?.turned(s.turn).jpeg_q(FULL_QUALITY)?;
        self.full_cache = Some((n, Instant::now(), jpeg.clone()));
        Some(jpeg)
    }

    /// Why the screens can't be captured, if they can't.
    pub fn error(&self) -> Option<String> {
        if let Some(a) = self.away {
            return Some(a.words().1.into());
        }
        self.failed.as_ref().map(|f| f.1.clone())
    }

    /// How long ago a monitor's capture last (re)started: its first frames
    /// can be black.
    pub fn age(&self) -> Option<Duration> {
        self.gpu.as_ref()?.age()
    }

    /// Screen `n` as it is now (never a picture kept from a moment ago), at
    /// half its size: sharp on a phone, and a quarter of the work.
    pub fn half_now(&mut self, n: usize) -> Option<Vec<u8>> {
        let s = self.screens.get(n)?.clone();
        let now = Instant::now();
        self.asked_at = Some(now);
        self.take(now);
        let (rect, pic) = self.gpu.as_mut()?.full(s.x + s.w / 2, s.y + s.h / 2)?;
        pic.crop(s.x - rect.0, s.y - rect.1, s.w, s.h, 1)?.halved().turned(s.turn).jpeg_q(HALF_QUALITY)
    }

    /// Closes the capture once the page has stopped asking.
    pub fn idle(&mut self) {
        if self.gpu.is_some() && self.asked_at.is_none_or(|t| t.elapsed() >= IDLE) {
            self.close();
            log::info!("Live Screens: capture closed");
        }
    }
}

/// One monitor's latest picture, in desktop orientation.
pub struct Monitor<'a> {
    /// Its rectangle on the desktop.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Desktop pixels per picture pixel (a power of two).
    pub scale: i32,
    pub pic: Option<&'a Rgb>,
    /// A new picture since the last reading.
    pub changed: bool,
}

/// A small RGB picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Rgb {
    /// From BGRA rows `pitch` bytes apart.
    pub fn from_bgra(data: &[u8], w: usize, h: usize, pitch: usize) -> Rgb {
        let mut px = Vec::with_capacity(w * h * 3);
        for row in data.chunks(pitch).take(h) {
            for p in row[..w * 4].as_chunks::<4>().0 {
                px.extend_from_slice(&[p[2], p[1], p[0]]);
            }
        }
        Rgb { w, h, px }
    }

    /// From an HDR monitor's rows of half-float RGBA, `pitch` bytes apart.
    pub fn from_rgba16f(data: &[u8], w: usize, h: usize, pitch: usize, lut: &HdrToSdr) -> Rgb {
        let mut px = Vec::with_capacity(w * h * 3);
        for row in data.chunks(pitch).take(h) {
            for p in row[..w * 8].as_chunks::<8>().0 {
                px.extend_from_slice(&[lut.level(p[0], p[1]), lut.level(p[2], p[3]), lut.level(p[4], p[5])]);
            }
        }
        Rgb { w, h, px }
    }

    /// The part at desktop offset (`x`, `y`), `w` × `h` desktop pixels, from
    /// a picture shrunk `scale` times; clipped to the picture.
    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32, scale: i32) -> Option<Rgb> {
        let scale = scale.max(1);
        let x0 = (x / scale).clamp(0, self.w as i32) as usize;
        let y0 = (y / scale).clamp(0, self.h as i32) as usize;
        let x1 = ((x + w) / scale).clamp(0, self.w as i32) as usize;
        let y1 = ((y + h) / scale).clamp(0, self.h as i32) as usize;
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (cw, ch) = (x1 - x0, y1 - y0);
        let mut px = Vec::with_capacity(cw * ch * 3);
        for row in y0..y1 {
            let start = (row * self.w + x0) * 3;
            px.extend_from_slice(&self.px[start..start + cw * 3]);
        }
        Some(Rgb { w: cw, h: ch, px })
    }

    /// Turned `deg` degrees clockwise (0, 90, 180 or 270).
    pub fn turned(self, deg: i32) -> Rgb {
        let deg = deg.rem_euclid(360) / 90 * 90;
        if deg == 0 {
            return self;
        }
        let (w, h) = (self.w, self.h);
        let (nw, nh) = if deg == 180 { (w, h) } else { (h, w) };
        let mut px = vec![0u8; self.px.len()];
        for ny in 0..nh {
            for nx in 0..nw {
                // Where the new pixel comes from.
                let (x, y) = match deg {
                    90 => (ny, h - 1 - nx),
                    180 => (w - 1 - nx, h - 1 - ny),
                    _ => (w - 1 - ny, nx),
                };
                let (s, d) = ((y * w + x) * 3, (ny * nw + nx) * 3);
                px[d..d + 3].copy_from_slice(&self.px[s..s + 3]);
            }
        }
        Rgb { w: nw, h: nh, px }
    }

    /// Half as wide and high, each pixel the mean of four (an odd last row
    /// or column is dropped).
    pub fn halved(&self) -> Rgb {
        let (w, h) = (self.w / 2, self.h / 2);
        let stride = self.w * 3;
        let mut px = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            let (a, b) = self.px[2 * y * stride..(2 * y + 2) * stride].split_at(stride);
            for (p, q) in a.as_chunks::<6>().0.iter().zip(b.as_chunks::<6>().0) {
                for c in 0..3 {
                    px.push(((u16::from(p[c]) + u16::from(p[c + 3]) + u16::from(q[c]) + u16::from(q[c + 3]) + 2) / 4) as u8);
                }
            }
        }
        Rgb { w, h, px }
    }

    pub fn jpeg(&self) -> Option<Vec<u8>> {
        self.jpeg_q(JPEG_QUALITY)
    }

    pub fn jpeg_q(&self, quality: u8) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        enc.encode(&self.px, self.w as u32, self.h as u32, image::ExtendedColorType::Rgb8).ok()?;
        Some(out)
    }
}

/// Turns an HDR monitor's colour values (half floats, linear, 1.0 = 80 nits)
/// into ordinary 8-bit ones: Windows' SDR white becomes 255, and anything
/// brighter (true HDR highlights) stays there. One entry per half float.
pub struct HdrToSdr {
    white: f32,
    levels: Vec<u8>,
}

impl HdrToSdr {
    /// `white` is the monitor's SDR white, in units of 80 nits.
    pub fn new(white: f32) -> HdrToSdr {
        let levels = (0..=u16::MAX)
            .map(|bits| {
                let v = half(bits) / white;
                // Below black (colours outside sRGB) and not-a-number are 0.
                let v = if v > 0.0 { v.min(1.0) } else { 0.0 };
                let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
                (s * 255.0).round() as u8
            })
            .collect();
        HdrToSdr { white, levels }
    }

    fn level(&self, lo: u8, hi: u8) -> u8 {
        self.levels[usize::from(u16::from_le_bytes([lo, hi]))]
    }
}

/// A half float's value.
fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let frac = f32::from(bits & 0x3FF);
    sign * match (bits >> 10) & 0x1F {
        0 => frac * 2f32.powi(-24),
        31 if frac == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        e => (1.0 + frac / 1024.0) * 2f32.powi(i32::from(e) - 15),
    }
}

/// How many halvings bring `w` × `h` down to `MAX_EDGE`.
fn halvings(w: u32, h: u32) -> u32 {
    let mut k = 0;
    while (w.max(h) >> k) > MAX_EDGE {
        k += 1;
    }
    k
}

#[cfg(windows)]
mod gpu {
    use super::{halvings, HdrToSdr, Monitor, Rgb};
    use std::time::{Duration, Instant};
    use windows::core::Interface;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;

    /// The Desktop Duplication of every monitor, each on its own graphics card's device.
    pub struct Gpu {
        outs: Vec<Out>,
    }

    struct Out {
        ctx: ID3D11DeviceContext,
        device: ID3D11Device,
        output: IDXGIOutput1,
        dup: Option<IDXGIOutputDuplication>,
        rect: (i32, i32, i32, i32),
        /// Degrees clockwise from the duplicated image to the desktop.
        turn: i32,
        /// For the frames of a monitor in HDR; made with the first one.
        hdr: Option<HdrToSdr>,
        /// The monitor's SDR white (1.0 = 80 nits), read when it's duplicated.
        white: f32,
        shrink: Option<Shrink>,
        /// The full-size read-back texture, kept for the next Download.
        staging: Option<(ID3D11Texture2D, (u32, u32), DXGI_FORMAT)>,
        last: Option<Rgb>,
        scale: i32,
        /// Just duplicated: the next frame is taken whole, waiting for it a little.
        fresh: bool,
        /// When it was last duplicated.
        started: Option<Instant>,
    }

    /// A copy of the desktop with mipmaps, and a CPU-readable copy of one level.
    struct Shrink {
        size: (u32, u32),
        format: DXGI_FORMAT,
        tex: ID3D11Texture2D,
        view: ID3D11ShaderResourceView,
        level: u32,
        staging: ID3D11Texture2D,
        small: (u32, u32),
    }

    impl Gpu {
        pub fn open() -> Result<Gpu, String> {
            let err = |what: &str, e: windows::core::Error| format!("{what}: {}", e.message());
            let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(|e| err("DXGI", e))?;
            let mut outs = Vec::new();
            let mut last_err = None;
            for a in 0.. {
                let Ok(adapter) = (unsafe { factory.EnumAdapters1(a) }) else { break };
                let outputs: Vec<IDXGIOutput> = (0..).map_while(|o| unsafe { adapter.EnumOutputs(o) }.ok()).collect();
                if outputs.is_empty() {
                    continue;
                }
                let (mut device, mut ctx) = (None, None);
                if let Err(e) = unsafe { D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut ctx)) } {
                    last_err = Some(err("Direct3D", e));
                    continue;
                }
                let (Some(device), Some(ctx)) = (device, ctx) else { continue };
                for output in outputs {
                    let Ok(output) = output.cast::<IDXGIOutput1>() else { continue };
                    let Ok(desc) = (unsafe { output.GetDesc() }) else { continue };
                    if !desc.AttachedToDesktop.as_bool() {
                        continue;
                    }
                    let r = desc.DesktopCoordinates;
                    let mut out = Out { ctx: ctx.clone(), device: device.clone(), output, dup: None, rect: (r.left, r.top, r.right - r.left, r.bottom - r.top), turn: 0, hdr: None, white: 1.0, shrink: None, staging: None, last: None, scale: 1, fresh: true, started: None };
                    if let Err(e) = out.duplicate() {
                        last_err = Some(e);
                    }
                    outs.push(out);
                }
            }
            if outs.iter().all(|o| o.dup.is_none()) {
                return Err(last_err.unwrap_or_else(|| "no monitors found".into()));
            }
            Ok(Gpu { outs })
        }

        /// How long the newest duplication has been up.
        pub fn age(&self) -> Option<Duration> {
            self.outs.iter().filter_map(|o| o.started).max().map(|t| t.elapsed())
        }

        pub fn monitors(&self) -> usize {
            self.outs.iter().filter(|o| o.dup.is_some()).count()
        }

        /// Every monitor's newest picture (the last one again where nothing
        /// changed). An error means the graphics card was reset or removed.
        pub fn grab(&mut self) -> Result<Vec<Monitor<'_>>, String> {
            let mut changed = Vec::with_capacity(self.outs.len());
            for o in &mut self.outs {
                changed.push(match o.grab() {
                    Ok(c) => c,
                    Err(e) if e.code() == DXGI_ERROR_DEVICE_REMOVED || e.code() == DXGI_ERROR_DEVICE_RESET => return Err(format!("graphics card reset: {}", e.message())),
                    Err(e) => {
                        log::debug!("Live Screens: {}", e.message());
                        false
                    }
                });
            }
            Ok(self
                .outs
                .iter()
                .zip(changed)
                .map(|(o, changed)| {
                    let (x, y, w, h) = o.rect;
                    Monitor { x, y, w, h, scale: o.scale, pic: o.last.as_ref(), changed }
                })
                .collect())
        }
    }

    impl Gpu {
        /// The monitor holding desktop point (`x`, `y`) at full size, in
        /// desktop orientation, with its rectangle.
        pub fn full(&mut self, x: i32, y: i32) -> Option<((i32, i32, i32, i32), Rgb)> {
            let o = self.outs.iter_mut().find(|o| x >= o.rect.0 && y >= o.rect.1 && x < o.rect.0 + o.rect.2 && y < o.rect.1 + o.rect.3)?;
            match o.read_full() {
                Ok(p) => Some((o.rect, p)),
                Err(e) => {
                    log::warn!("Live Screens: full-size picture: {e}");
                    None
                }
            }
        }
    }

    /// SDR white for an HDR monitor whose own can't be read: Windows' usual 200 nits.
    const DEFAULT_WHITE: f32 = 2.5;

    /// The mapped texture as a picture.
    ///
    /// # Safety
    /// `map` must be a mapped `w` × `h` texture of `format`.
    unsafe fn picture(map: &D3D11_MAPPED_SUBRESOURCE, w: usize, h: usize, format: DXGI_FORMAT, hdr: Option<&HdrToSdr>) -> Rgb {
        let pitch = map.RowPitch as usize;
        let bytes = if format == DXGI_FORMAT_R16G16B16A16_FLOAT { 8 } else { 4 };
        let data = unsafe { std::slice::from_raw_parts(map.pData as *const u8, pitch * (h - 1) + w * bytes) };
        match hdr {
            Some(lut) if bytes == 8 => Rgb::from_rgba16f(data, w, h, pitch, lut),
            _ if bytes == 8 => Rgb::from_rgba16f(data, w, h, pitch, &HdrToSdr::new(DEFAULT_WHITE)),
            _ => Rgb::from_bgra(data, w, h, pitch),
        }
    }

    /// The SDR white of the monitor on Windows display `name` (`\\.\DISPLAY1`),
    /// in units of 80 nits: where its "SDR content brightness" slider stands.
    fn sdr_white(name: &[u16; 32]) -> Option<f32> {
        use windows::Win32::Devices::Display::*;
        let (mut np, mut nm) = (0u32, 0u32);
        let (paths, _modes) = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).ok().ok()?;
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).ok().ok()?;
            paths.truncate(np as usize);
            (paths, modes)
        };
        paths.iter().find_map(|p| {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: p.sourceInfo.adapterId,
                    id: p.sourceInfo.id,
                },
                ..Default::default()
            };
            if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 || source.viewGdiDeviceName != *name {
                return None;
            }
            let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                    size: std::mem::size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                    adapterId: p.targetInfo.adapterId,
                    id: p.targetInfo.id,
                },
                ..Default::default()
            };
            let ok = unsafe { DisplayConfigGetDeviceInfo(&mut white.header) } == 0 && white.SDRWhiteLevel > 0;
            ok.then(|| white.SDRWhiteLevel as f32 / 1000.0)
        })
    }

    impl Out {
        /// Reads the newest copied desktop image (the mip chain's top level)
        /// through a one-off staging texture.
        fn read_full(&mut self) -> Result<Rgb, String> {
            let s = self.shrink.as_ref().ok_or("no picture yet")?;
            if self.staging.as_ref().is_none_or(|(_, size, format)| (*size, *format) != (s.size, s.format)) {
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: s.size.0,
                    Height: s.size.1,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: s.format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                };
                let mut staging = None;
                unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut staging)) }.map_err(|e| e.message())?;
                self.staging = Some((staging.ok_or("no staging texture")?, s.size, s.format));
            }
            let staging = &self.staging.as_ref().ok_or("no staging texture")?.0;
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            let pic = unsafe {
                self.ctx.CopySubresourceRegion(staging, 0, 0, 0, 0, &s.tex, 0, None);
                self.ctx.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map)).map_err(|e| e.message())?;
                let (w, h) = (s.size.0 as usize, s.size.1 as usize);
                let pic = picture(&map, w, h, s.format, self.hdr.as_ref());
                self.ctx.Unmap(staging, 0);
                pic
            };
            Ok(pic.turned(self.turn))
        }

        fn duplicate(&mut self) -> Result<(), String> {
            // In HDR, only a floating-point picture has the right brightness;
            // a monitor that isn't still gives the 8-bit one.
            let formats = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM];
            let float = self.output.cast::<IDXGIOutput5>().and_then(|o| unsafe { o.DuplicateOutput1(&self.device, 0, &formats) });
            let dup = match float {
                Ok(d) => d,
                Err(e) => {
                    log::debug!("Live Screens: no HDR capture ({}), using the 8-bit one", e.message());
                    unsafe { self.output.DuplicateOutput(&self.device) }.map_err(|e| format!("Desktop Duplication: {}", e.message()))?
                }
            };
            // The monitor may have moved or changed mode since it was last duplicated.
            if let Ok(d) = unsafe { self.output.GetDesc() } {
                let r = d.DesktopCoordinates;
                self.rect = (r.left, r.top, r.right - r.left, r.bottom - r.top);
            }
            self.white = unsafe { self.output.GetDesc() }.ok().and_then(|d| sdr_white(&d.DeviceName)).unwrap_or(DEFAULT_WHITE);
            self.fresh = true;
            let desc = unsafe { dup.GetDesc() };
            self.turn = match desc.Rotation {
                DXGI_MODE_ROTATION_ROTATE90 => 90,
                DXGI_MODE_ROTATION_ROTATE180 => 180,
                DXGI_MODE_ROTATION_ROTATE270 => 270,
                _ => 0,
            };
            self.dup = Some(dup);
            self.started = Some(Instant::now());
            Ok(())
        }

        /// Takes the newest frame; whether the picture changed.
        fn grab(&mut self) -> windows::core::Result<bool> {
            if self.dup.is_none() {
                // Lost (a mode change, a full-screen switch, the lock screen): try again.
                if let Err(e) = self.duplicate() {
                    log::debug!("Live Screens: {e}");
                    return Ok(false);
                }
            }
            let Some(dup) = self.dup.clone() else { return Ok(false) };
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;
            // The first frame takes a moment; after that, take whatever is new.
            let wait = if self.fresh { 300 } else { 0 };
            match unsafe { dup.AcquireNextFrame(wait, &mut info, &mut res) } {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                    self.fresh = false;
                    return Ok(false);
                }
                Err(e) => {
                    // Duplicated again on the next reading.
                    self.dup = None;
                    self.shrink = None;
                    self.staging = None;
                    return Err(e);
                }
            }
            let copied = match res {
                // Only the mouse moved: the picture is unchanged.
                Some(_) if info.LastPresentTime == 0 && !self.fresh => Ok(false),
                Some(r) => self.copy(&r).map(|_| true),
                None => Ok(false),
            };
            self.fresh = false;
            let _ = unsafe { dup.ReleaseFrame() };
            match copied {
                Ok(true) => self.read_back().map(|_| true),
                Ok(false) => Ok(false),
                Err(e) => {
                    log::debug!("Live Screens: {e}");
                    Ok(false)
                }
            }
        }

        /// Copies the desktop image into the mipmapped texture and shrinks it.
        fn copy(&mut self, res: &IDXGIResource) -> Result<(), String> {
            let tex: ID3D11Texture2D = res.cast().map_err(|e| e.message())?;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            unsafe { tex.GetDesc(&mut d) };
            match d.Format {
                DXGI_FORMAT_B8G8R8A8_UNORM => {}
                DXGI_FORMAT_R16G16B16A16_FLOAT => {
                    if self.hdr.as_ref().is_none_or(|h| h.white != self.white) {
                        log::info!("Live Screens: a monitor is in HDR (SDR white {:.0} nits)", self.white * 80.0);
                        self.hdr = Some(HdrToSdr::new(self.white));
                    }
                }
                f => return Err(format!("unexpected desktop format {f:?}")),
            }
            if self.shrink.as_ref().is_none_or(|s| (s.size, s.format) != ((d.Width, d.Height), d.Format)) {
                self.shrink = Some(self.make_shrink(d.Width, d.Height, d.Format)?);
            }
            let Some(s) = self.shrink.as_ref() else { return Ok(()) };
            unsafe {
                self.ctx.CopySubresourceRegion(&s.tex, 0, 0, 0, 0, &tex, 0, None);
                if s.level > 0 {
                    self.ctx.GenerateMips(&s.view);
                }
                self.ctx.CopySubresourceRegion(&s.staging, 0, 0, 0, 0, &s.tex, s.level, None);
            }
            Ok(())
        }

        fn make_shrink(&self, w: u32, h: u32, format: DXGI_FORMAT) -> Result<Shrink, String> {
            let level = halvings(w, h);
            let small = ((w >> level).max(1), (h >> level).max(1));
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: level + 1,
                ArraySize: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            };
            let staging_desc = D3D11_TEXTURE2D_DESC {
                Width: small.0,
                Height: small.1,
                MipLevels: 1,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..desc
            };
            let (mut tex, mut view, mut staging) = (None, None, None);
            unsafe {
                self.device.CreateTexture2D(&desc, None, Some(&mut tex)).map_err(|e| e.message())?;
                let tex = tex.as_ref().ok_or("no texture")?;
                self.device.CreateShaderResourceView(tex, None, Some(&mut view)).map_err(|e| e.message())?;
                self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging)).map_err(|e| e.message())?;
            }
            Ok(Shrink { size: (w, h), format, tex: tex.ok_or("no texture")?, view: view.ok_or("no view")?, level, staging: staging.ok_or("no staging texture")?, small })
        }

        /// Reads the shrunk copy, turned to the desktop's orientation.
        fn read_back(&mut self) -> windows::core::Result<()> {
            let Some(s) = self.shrink.as_ref() else { return Ok(()) };
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            let pic = unsafe {
                self.ctx.Map(&s.staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                let (w, h) = (s.small.0 as usize, s.small.1 as usize);
                let pic = picture(&map, w, h, s.format, self.hdr.as_ref());
                self.ctx.Unmap(&s.staging, 0);
                pic
            };
            self.scale = 1 << s.level;
            self.last = Some(pic.turned(self.turn));
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod gpu {
    use super::Monitor;

    pub struct Gpu;

    impl Gpu {
        pub fn open() -> Result<Gpu, String> {
            Err("only on Windows".into())
        }
        pub fn age(&self) -> Option<std::time::Duration> {
            None
        }
        pub fn monitors(&self) -> usize {
            0
        }
        pub fn grab(&mut self) -> Result<Vec<Monitor<'_>>, String> {
            Ok(Vec::new())
        }
        pub fn full(&mut self, _: i32, _: i32) -> Option<((i32, i32, i32, i32), super::Rgb)> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(w: usize, h: usize) -> Rgb {
        // Each pixel's red is its index, so moves are easy to follow.
        Rgb { w, h, px: (0..w * h).flat_map(|i| [i as u8, 0, 0]).collect() }
    }

    fn reds(p: &Rgb) -> Vec<u8> {
        p.px.chunks(3).map(|c| c[0]).collect()
    }

    #[test]
    fn halving_averages_and_drops_an_odd_edge() {
        let px = [0, 10, 20, 4, 10, 20, 99, 99, 99, 8, 10, 20, 4, 10, 24, 99, 99, 99].to_vec();
        let half = Rgb { w: 3, h: 2, px }.halved();
        assert_eq!(half, Rgb { w: 1, h: 1, px: vec![4, 10, 21] });
    }

    #[test]
    fn remote_desktop_drops_the_pictures_until_the_screens_are_back() {
        let mut c = Capture::default();
        c.set_screens(vec![LiveScreen { name: "Playfield", x: 0, y: 0, w: 10, h: 10, turn: 0 }]);
        c.jpegs[0] = Some(vec![1]);
        c.failed = Some((Instant::now(), "x".into()));
        c.look_away(None);
        assert!(c.jpeg(0).is_some());
        c.look_away(Some(Away::RemoteDesktop));
        assert!(c.jpeg(0).is_none());
        assert!(c.error().is_some_and(|e| e.contains("Remote Desktop")));
        // Closed, but nobody has signed in at the cabinet yet.
        c.look_away(Some(Away::SignedOut));
        assert!(c.error().is_some_and(|e| e.contains("Sign in")));
        // Back: tried again at once, not after `RETRY`.
        c.look_away(None);
        assert!(c.error().is_none() && c.taken_at.is_none());
    }

    #[test]
    fn turns_clockwise() {
        // 0 1 2
        // 3 4 5
        let p = pic(3, 2);
        let t = p.clone().turned(90);
        assert_eq!((t.w, t.h, reds(&t)), (2, 3, vec![3, 0, 4, 1, 5, 2]));
        let t = p.clone().turned(180);
        assert_eq!(reds(&t), vec![5, 4, 3, 2, 1, 0]);
        let t = p.clone().turned(270);
        assert_eq!((t.w, t.h, reds(&t)), (2, 3, vec![2, 5, 1, 4, 0, 3]));
        assert_eq!(p.clone().turned(-90), p.clone().turned(270));
        assert_eq!(p.clone().turned(360), p);
    }

    #[test]
    fn crops_at_scale_and_clips() {
        let p = pic(4, 4);
        // Desktop (2,2)-(6,6) at half size is picture (1,1)-(3,3).
        let c = p.crop(2, 2, 4, 4, 2).unwrap();
        assert_eq!((c.w, c.h, reds(&c)), (2, 2, vec![5, 6, 9, 10]));
        let c = p.crop(-4, 2, 100, 100, 1).unwrap();
        assert_eq!((c.w, c.h), (4, 2));
        assert!(p.crop(10, 0, 5, 5, 1).is_none());
    }

    #[test]
    fn reads_bgra_rows_with_padding() {
        let data = [1, 2, 3, 255, 4, 5, 6, 255, 9, 9, 7, 8, 9, 255, 10, 11, 12, 255, 9, 9];
        let p = Rgb::from_bgra(&data, 2, 2, 10);
        assert_eq!(p.px, vec![3, 2, 1, 6, 5, 4, 9, 8, 7, 12, 11, 10]);
        assert!(p.jpeg().is_some_and(|j| j.starts_with(&[0xFF, 0xD8])));
    }

    #[test]
    fn hdr_pictures_come_out_as_on_an_ordinary_screen() {
        assert_eq!((half(0), half(0x3C00), half(0xC000), half(0x4200), half(1)), (0.0, 1.0, -2.0, 3.0, 2f32.powi(-24)));
        // SDR white at 240 nits, as on a real HDR playfield: 3.0 is white.
        let lut = HdrToSdr::new(3.0);
        let level = |bits: u16| lut.levels[usize::from(bits)];
        assert_eq!((level(0), level(0x4200), level(0x7BFF), level(0x7C00)), (0, 255, 255, 255));
        // Below black, not a number.
        assert_eq!((level(0xC000), level(0x7E00)), (0, 0));
        // 0.65 / 3 = 0.217 linear is sRGB mid grey, 128.
        assert_eq!(level(0x3933), 128);
        // One pixel a row, with padding: red, green and blue keep their places.
        let data = [0x00, 0x42, 0, 0, 0x33, 0x39, 0, 0x3C, 9, 9, 0, 0, 0x00, 0x42, 0, 0, 0, 0x3C];
        assert_eq!(Rgb::from_rgba16f(&data, 1, 2, 10, &lut).px, vec![255, 0, 128, 0, 255, 0]);
    }

    #[test]
    fn shrinks_to_the_limit() {
        assert_eq!(halvings(1280, 720), 0);
        assert_eq!(halvings(1920, 1080), 1);
        assert_eq!(halvings(3840, 2160), 2);
        assert_eq!(halvings(1080, 1920), 1);
    }
}
