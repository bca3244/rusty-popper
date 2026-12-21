//! Real-time performance for the phone remote: how busy each CPU core, each
//! disk and the GPU are, read from Windows performance counters (PDH), the
//! same numbers Task Manager shows, and how much memory is in use.
//!
//! Nothing runs in the background. The counters are opened when the page's
//! Performance & Processes view first asks, read at most about once a second
//! while it keeps asking, and closed again once it stops (see `Load::idle`).

use serde::Serialize;
use std::time::{Duration, Instant};

/// Answers within this long of the last reading reuse it (two phones, or a
/// fast poll, don't read the counters more often).
const FRESH: Duration = Duration::from_millis(900);
/// The counters are closed after this long without a request.
const IDLE: Duration = Duration::from_secs(15);
/// The wait between the very first two readings (rates need two).
const FIRST_GAP: Duration = Duration::from_millis(250);
/// After the counters couldn't be opened, wait this long before trying again
/// (the counter services may still be starting after boot).
const RETRY: Duration = Duration::from_secs(60);

/// One reading, as the page shows it. Percentages are 0 to 100; `None` where
/// Windows had no number (e.g. no GPU counters on this machine).
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Stats {
    /// Whether the counters could be opened at all.
    pub available: bool,
    /// All cores together.
    pub cpu: Option<f64>,
    /// Rusty Popper's own share of all cores (as Task Manager's CPU column).
    pub app_cpu: Option<f64>,
    /// Each logical core, in Windows' order.
    pub cores: Vec<f64>,
    /// The busiest single thread on the machine: its program's name and how
    /// much of one core it uses (100 = a whole core). A program can peg one
    /// core while its share of all cores looks small.
    pub busiest_thread: Option<Named>,
    /// The running pinball programs (those the page can end), one per
    /// process, oldest first, with their RAM and CPU.
    pub procs: Vec<Proc>,
    /// The busiest GPU: its busiest engine, as Task Manager's "GPU" column.
    pub gpu: Option<f64>,
    /// That GPU's main engines ("3D", "Video Decode", ...).
    pub gpu_engines: Vec<Named>,
    /// That GPU's temperature in °C, where its driver reports one.
    pub gpu_temp: Option<f64>,
    pub disks: Vec<Disk>,
    /// Memory (RAM), read without the counters, so it's there even when
    /// they aren't.
    pub memory: Option<Memory>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Memory {
    /// Bytes in use and installed, as Task Manager's "In use" of the total.
    pub used: f64,
    pub total: f64,
    pub pct: f64,
    /// Rusty Popper's own working set, in bytes.
    pub app: Option<f64>,
}

/// One running pinball program, which the page can end by `pid`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Proc {
    pub pid: u32,
    /// Its name without ".exe".
    pub name: String,
    /// Seconds since it started.
    pub secs: u64,
    /// Working set, in bytes.
    pub ram: f64,
    /// Share of all cores, as Task Manager's CPU column.
    pub cpu: f64,
}

/// `name` without a trailing ".exe" (any case).
fn program_name(name: String) -> String {
    match name.len().checked_sub(4) {
        Some(cut) if name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(".exe") => name[..cut].to_string(),
        _ => name,
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Named {
    pub name: String,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Disk {
    /// As Task Manager names it: "Disk 0 (C:)".
    pub name: String,
    /// Active time.
    pub busy: f64,
    /// Bytes read and written per second.
    pub bytes: f64,
}

/// The counters while the page is reading them.
#[derive(Default)]
pub struct Load {
    sampler: Option<pdh::Sampler>,
    /// When the counters last couldn't be opened (not retried every second).
    failed_at: Option<Instant>,
    last: Stats,
    read_at: Option<Instant>,
    asked_at: Option<Instant>,
    /// The pinball programs' use, open while the page reads it.
    procs: Option<rp_launch::ProcessSampler>,
}

impl Load {
    /// The current reading (opening the counters if needed), with the use
    /// of the programs whose names start with one of `apps` (lowercase).
    pub fn read(&mut self, apps: &[&str]) -> Stats {
        let now = Instant::now();
        self.asked_at = Some(now);
        if self.read_at.is_some_and(|t| now - t < FRESH) {
            return self.last.clone();
        }
        if self.sampler.is_none() && self.failed_at.is_none_or(|t| now - t >= RETRY) {
            match pdh::Sampler::open() {
                Some(mut s) => {
                    s.collect();
                    std::thread::sleep(FIRST_GAP);
                    self.sampler = Some(s);
                    self.failed_at = None;
                }
                None => {
                    if self.failed_at.is_none() {
                        log::warn!("Phone remote: Windows performance counters unavailable");
                    }
                    self.failed_at = Some(now);
                }
            }
        }
        self.last = match &mut self.sampler {
            Some(s) => s.sample(),
            None => Stats::default(),
        };
        self.last.memory = memory();
        let rp_launch::ProcessSample { own, others: procs } = self.procs.get_or_insert_with(Default::default).sample(apps);
        self.last.app_cpu = own.map(|o| tidy(pct(o.cpu)));
        self.last.procs = procs.into_iter().map(|p| Proc { pid: p.pid, name: program_name(p.name), secs: p.secs, ram: p.ram as f64, cpu: tidy(pct(p.cpu)) }).collect();
        self.read_at = Some(Instant::now());
        self.last.clone()
    }

    /// Makes the next read take a fresh reading (after a kill).
    pub fn stale(&mut self) {
        self.read_at = None;
    }

    /// Closes the counters once the page has stopped asking.
    pub fn idle(&mut self) {
        if (self.sampler.is_some() || self.procs.is_some()) && self.asked_at.is_none_or(|t| t.elapsed() >= IDLE) {
            self.sampler = None;
            self.procs = None;
            self.read_at = None;
        }
    }
}

/// Clamps a counter value into 0..=100 (Windows can report a little over).
fn pct(v: f64) -> f64 {
    if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 }
}

/// Rounds to one decimal, so the JSON stays short.
fn tidy(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// "_Total" and per-core values from "\Processor Information(*)" ("0,3")
/// or "\Processor(*)" ("3") instances.
fn cpu_from(items: &[(String, f64)]) -> (Option<f64>, Vec<f64>) {
    let total = items.iter().find(|(n, _)| n == "_Total").map(|(_, v)| tidy(pct(*v)));
    let mut cores: Vec<((u32, u32), f64)> = items
        .iter()
        .filter_map(|(n, v)| {
            let key = match n.split_once(',') {
                Some((g, c)) => (g.parse().ok()?, c.parse().ok()?),
                None => (0, n.parse().ok()?),
            };
            Some((key, tidy(pct(*v))))
        })
        .collect();
    cores.sort_by_key(|(k, _)| *k);
    (total, cores.into_iter().map(|(_, v)| v).collect())
}

/// The busiest thread from "\Thread(*)\% Processor Time", whose instances
/// are "<program>/<n>" or "<program>#<copy>/<n>", in units of one core.
/// Skips the Idle threads and the "_Total" instance.
fn busiest_thread_from(items: &[(String, f64)]) -> Option<Named> {
    items
        .iter()
        .filter_map(|(n, v)| {
            let (name, _) = n.rsplit_once('/')?;
            let name = name.split_once('#').map_or(name, |(n, _)| n);
            (v.is_finite() && *v > 0.0 && name != "Idle" && name != "_Total").then_some((name, *v))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, v)| Named { name: name.to_string(), pct: tidy(pct(v)) })
}

/// Disks from "\PhysicalDisk(*)\% Idle Time" and "Disk Bytes/sec", whose
/// instances are like "0 C: D:" (skipping "_Total").
fn disks_from(idle: &[(String, f64)], bytes: &[(String, f64)]) -> Vec<Disk> {
    let mut out: Vec<(u32, Disk)> = idle
        .iter()
        .filter_map(|(n, v)| {
            let (num, letters) = n.split_once(' ').unwrap_or((n, ""));
            let num: u32 = num.parse().ok()?;
            let letters = letters.split_whitespace().collect::<Vec<_>>().join(" ");
            let name = if letters.is_empty() { format!("Disk {num}") } else { format!("Disk {num} ({letters})") };
            let b = bytes.iter().find(|(bn, _)| bn == n).map_or(0.0, |(_, b)| b.max(0.0).round());
            Some((num, Disk { name, busy: tidy(pct(100.0 - v)), bytes: b }))
        })
        .collect();
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, d)| d).collect()
}

/// The engine types shown by name, in this order (others still count
/// towards the GPU total).
const ENGINES: &[(&str, &str)] = &[("3D", "3D"), ("VideoDecode", "Video Decode"), ("VideoProcessing", "Video Processing"), ("Copy", "Copy"), ("VideoEncode", "Video Encode")];

/// The GPU shown: how busy, its engines, and which adapter it is.
#[derive(Debug, Default, PartialEq)]
struct Gpu {
    pct: Option<f64>,
    engines: Vec<Named>,
    adapter: Option<Adapter>,
}

/// A graphics adapter as Windows names it until the next restart (its LUID),
/// and which card of a linked set.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Adapter {
    high: i32,
    low: u32,
    phys: u32,
}

/// From a counter instance's "0x00000000_0x0000D1B5_phys_0".
fn adapter_from(s: &str) -> Option<Adapter> {
    let (luid, phys) = s.split_once("_phys_")?;
    let (high, low) = luid.split_once('_')?;
    let hex = |s: &str| u32::from_str_radix(s.strip_prefix("0x")?, 16).ok();
    Some(Adapter { high: hex(high)? as i32, low: hex(low)?, phys: phys.parse().ok()? })
}

/// °C from the driver's tenths of a degree; `None` for the 0 that drivers
/// without a sensor report, and for nonsense.
#[cfg_attr(not(windows), allow(dead_code))]
fn gpu_celsius(tenths: u32) -> Option<f64> {
    (1..1500).contains(&tenths).then(|| f64::from(tenths) / 10.0)
}

/// The GPU from "\GPU Engine(*)\Utilization Percentage", whose instances are
/// one per process and engine, like
/// "pid_1234_luid_0x00000000_0x0000D1B5_phys_0_eng_0_engtype_3D". As in Task
/// Manager: each engine adds up over processes, a GPU is as busy as its
/// busiest engine, and an engine type (a GPU can have several Copy or Video
/// Decode engines) as busy as its busiest engine of that type. Shown is the
/// GPU whose 3D engine is busiest (the one drawing the tables), then the
/// busiest overall.
fn gpu_from(items: &[(String, f64)]) -> Gpu {
    use std::collections::BTreeMap;
    // adapter (luid and phys) -> engine (eng_N) -> (type, sum over processes)
    let mut gpus: BTreeMap<&str, BTreeMap<&str, (&str, f64)>> = BTreeMap::new();
    for (n, v) in items {
        let Some((_, rest)) = n.split_once("_luid_") else { continue };
        let Some((adapter, rest)) = rest.split_once("_eng_") else { continue };
        let Some((eng, engtype)) = rest.split_once("_engtype_") else { continue };
        let e = gpus.entry(adapter).or_default().entry(eng).or_insert((engtype, 0.0));
        if v.is_finite() && *v > 0.0 {
            e.1 += v;
        }
    }
    let of_type = |engines: &BTreeMap<&str, (&str, f64)>, t: &str| engines.values().filter(|(et, _)| *et == t).fold(None, |m: Option<f64>, (_, v)| Some(m.unwrap_or(0.0).max(pct(*v))));
    let busiest = |engines: &BTreeMap<&str, (&str, f64)>| engines.values().fold(0.0f64, |m, (_, v)| m.max(pct(*v)));
    let rank = |e: &BTreeMap<&str, (&str, f64)>| (of_type(e, "3D").unwrap_or(0.0), busiest(e));
    let Some((adapter, engines)) = gpus.iter().max_by(|(_, a), (_, b)| {
        let (a, b) = (rank(a), rank(b));
        a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
    }) else {
        return Gpu::default();
    };
    let named = ENGINES.iter().filter_map(|(key, label)| of_type(engines, key).map(|v| Named { name: (*label).into(), pct: tidy(v) })).collect();
    Gpu { pct: Some(tidy(busiest(engines))), engines: named, adapter: adapter_from(adapter) }
}

/// The adapter's temperature from its driver, as Task Manager reads it (no
/// admin rights needed, any make of GPU).
#[cfg(windows)]
fn gpu_temp(adapter: Adapter) -> Option<f64> {
    use windows_sys::Wdk::Graphics::Direct3D::*;
    use windows_sys::Win32::Foundation::LUID;
    let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: LUID { LowPart: adapter.low, HighPart: adapter.high }, hAdapter: 0 };
    if unsafe { D3DKMTOpenAdapterFromLuid(&mut open) } != 0 {
        return None;
    }
    let mut data: D3DKMT_ADAPTER_PERFDATA = unsafe { std::mem::zeroed() };
    data.PhysicalAdapterIndex = adapter.phys;
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: open.hAdapter,
        Type: KMTQAITYPE_ADAPTERPERFDATA,
        pPrivateDriverData: (&raw mut data).cast(),
        PrivateDriverDataSize: std::mem::size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
    };
    let status = unsafe { D3DKMTQueryAdapterInfo(&mut query) };
    unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter }) };
    if status == 0 { gpu_celsius(data.Temperature) } else { None }
}

/// System memory in use, and Rusty Popper's own.
#[cfg(windows)]
fn memory() -> Option<Memory> {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 || m.ullTotalPhys == 0 {
        return None;
    }
    let mut pc: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    pc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let app = (unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pc, pc.cb) } != 0).then_some(pc.WorkingSetSize as f64);
    Some(memory_from(m.ullTotalPhys, m.ullAvailPhys, app))
}

#[cfg(not(windows))]
fn memory() -> Option<Memory> {
    None
}

#[cfg_attr(not(windows), allow(dead_code))]
fn memory_from(total: u64, avail: u64, app: Option<f64>) -> Memory {
    let used = total.saturating_sub(avail) as f64;
    Memory { used, total: total as f64, pct: tidy(pct(used * 100.0 / total.max(1) as f64)), app }
}

#[cfg(windows)]
mod pdh {
    use super::{Stats, busiest_thread_from, cpu_from, disks_from, gpu_from, gpu_temp};
    use windows_sys::Win32::System::Performance::*;

    /// One open PDH query with its counters.
    pub struct Sampler {
        query: PDH_HQUERY,
        cpu: Option<PDH_HCOUNTER>,
        threads: Option<PDH_HCOUNTER>,
        disk_idle: Option<PDH_HCOUNTER>,
        disk_bytes: Option<PDH_HCOUNTER>,
        gpu: Option<PDH_HCOUNTER>,
        /// The last good reading, kept for a counter that fails one read
        /// (instances come and go between readings).
        last: Stats,
    }

    // The handles are only used under the remote's mutex, one thread at a time.
    unsafe impl Send for Sampler {}

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    impl Sampler {
        pub fn open() -> Option<Sampler> {
            let mut query: PDH_HQUERY = std::ptr::null_mut();
            if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 {
                return None;
            }
            let add = |path: &str| {
                let mut c: PDH_HCOUNTER = std::ptr::null_mut();
                let w = wide(path);
                (unsafe { PdhAddEnglishCounterW(query, w.as_ptr(), 0, &mut c) } == 0).then_some(c)
            };
            // "% Processor Utility" is what Task Manager shows (it allows for
            // turbo); older Windows only has "% Processor Time".
            let cpu = add(r"\Processor Information(*)\% Processor Utility").or_else(|| add(r"\Processor(*)\% Processor Time"));
            let sampler = Sampler {
                cpu,
                threads: add(r"\Thread(*)\% Processor Time"),
                disk_idle: add(r"\PhysicalDisk(*)\% Idle Time"),
                disk_bytes: add(r"\PhysicalDisk(*)\Disk Bytes/sec"),
                gpu: add(r"\GPU Engine(*)\Utilization Percentage"),
                query,
                last: Stats { available: true, ..Stats::default() },
            };
            if sampler.cpu.is_none() && sampler.disk_idle.is_none() && sampler.gpu.is_none() {
                return None; // dropping closes the query
            }
            Some(sampler)
        }

        pub fn collect(&mut self) {
            unsafe { PdhCollectQueryData(self.query) };
        }

        pub fn sample(&mut self) -> Stats {
            self.collect();
            if let Some(v) = values(self.cpu) {
                (self.last.cpu, self.last.cores) = cpu_from(&v);
            }
            if let Some(v) = values(self.threads) {
                self.last.busiest_thread = busiest_thread_from(&v);
            }
            if let Some(v) = values(self.gpu) {
                let gpu = gpu_from(&v);
                self.last.gpu_temp = gpu.adapter.and_then(gpu_temp);
                (self.last.gpu, self.last.gpu_engines) = (gpu.pct, gpu.engines);
            }
            if let Some(idle) = values(self.disk_idle) {
                self.last.disks = disks_from(&idle, &values(self.disk_bytes).unwrap_or_default());
            }
            self.last.clone()
        }
    }

    impl Drop for Sampler {
        fn drop(&mut self) {
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    /// Every instance's value of a wildcard counter; `None` if this read
    /// failed, empty if the counter isn't there.
    fn values(counter: Option<PDH_HCOUNTER>) -> Option<Vec<(String, f64)>> {
        let Some(counter) = counter else { return Some(Vec::new()) };
        let item = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        // The instance list can grow between asking for the size and reading.
        for _ in 0..3 {
            let (mut bytes, mut count) = (0u32, 0u32);
            let status = unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, std::ptr::null_mut()) };
            if status != PDH_MORE_DATA || bytes == 0 {
                return None;
            }
            // The names follow the items in the same buffer; items need
            // their own alignment, so the buffer is made of items.
            let mut buf: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::with_capacity((bytes as usize).div_ceil(item));
            let status = unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, buf.as_mut_ptr()) };
            if status == PDH_MORE_DATA {
                continue;
            }
            if status != 0 {
                return None;
            }
            unsafe { buf.set_len((count as usize).min(buf.capacity())) };
            return Some(
                buf.iter()
                    .filter(|i| i.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA || i.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA)
                    .map(|i| (name_of(i.szName), unsafe { i.FmtValue.Anonymous.doubleValue }))
                    .collect(),
            );
        }
        None
    }

    fn name_of(p: windows_sys::core::PWSTR) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while unsafe { *p.add(len) } != 0 {
            len += 1;
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) })
    }
}

#[cfg(not(windows))]
mod pdh {
    use super::Stats;

    pub struct Sampler;

    impl Sampler {
        pub fn open() -> Option<Sampler> {
            None
        }
        pub fn collect(&mut self) {}
        pub fn sample(&mut self) -> Stats {
            Stats::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(list: &[(&str, f64)]) -> Vec<(String, f64)> {
        list.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn cores_in_order() {
        let (total, cores) = cpu_from(&items(&[("_Total", 12.34), ("0,_Total", 12.0), ("0,10", 5.0), ("0,2", 104.0), ("0,0", 1.0)]));
        assert_eq!(total, Some(12.3));
        assert_eq!(cores, vec![1.0, 100.0, 5.0]);
        let (total, cores) = cpu_from(&items(&[("1", 20.0), ("0", 10.0), ("_Total", 15.0)]));
        assert_eq!((total, cores), (Some(15.0), vec![10.0, 20.0]));
    }

    #[test]
    fn busiest_thread_by_program() {
        let t = busiest_thread_from(&items(&[("_Total/_Total", 900.0), ("Idle/3", 99.0), ("dwm/4", 12.0), ("VPinballX_BGFX64/0", 99.96), ("VPinballX_BGFX64/7", 40.0), ("svchost#3/2", 1.0)]));
        assert_eq!(t, Some(Named { name: "VPinballX_BGFX64".into(), pct: 100.0 }));
        assert_eq!(busiest_thread_from(&items(&[("audiodg#1/2", 30.0), ("Idle/0", 100.0)])), Some(Named { name: "audiodg".into(), pct: 30.0 }));
        assert_eq!(busiest_thread_from(&items(&[("Idle/0", 100.0)])), None);
    }

    #[test]
    fn disks_named_like_task_manager() {
        let d = disks_from(&items(&[("_Total", 50.0), ("1 D:", 90.0), ("0 C: E:", 30.0), ("2", 100.0)]), &items(&[("0 C: E:", 2_000_000.4)]));
        let names: Vec<_> = d.iter().map(|d| (d.name.as_str(), d.busy, d.bytes)).collect();
        assert_eq!(names, vec![("Disk 0 (C: E:)", 70.0, 2_000_000.0), ("Disk 1 (D:)", 10.0, 0.0), ("Disk 2", 0.0, 0.0)]);
    }

    #[test]
    fn gpu_is_its_busiest_engine() {
        let a = "luid_0x00000000_0x0000D1B5_phys_0";
        let b = "luid_0x00000000_0x0000AAAA_phys_0";
        let list = items(&[
            (&format!("pid_10_{a}_eng_0_engtype_3D"), 20.0),
            (&format!("pid_11_{a}_eng_0_engtype_3D"), 15.0),
            // Two Video Decode engines: the busier one counts, not the sum.
            (&format!("pid_11_{a}_eng_4_engtype_VideoDecode"), 12.0),
            (&format!("pid_11_{a}_eng_5_engtype_VideoDecode"), 9.0),
            (&format!("pid_11_{a}_eng_7_engtype_Compute_0"), 0.0),
            // Another GPU, busier overall but with less 3D work.
            (&format!("pid_12_{b}_eng_0_engtype_3D"), 3.0),
            (&format!("pid_12_{b}_eng_2_engtype_VideoDecode"), 60.0),
            ("junk", 99.0),
        ]);
        let gpu = gpu_from(&list);
        assert_eq!(gpu.pct, Some(35.0));
        assert_eq!(gpu.adapter, Some(Adapter { high: 0, low: 0xD1B5, phys: 0 }), "the temperature is this GPU's");
        assert_eq!(gpu.engines, vec![Named { name: "3D".into(), pct: 35.0 }, Named { name: "Video Decode".into(), pct: 12.0 }]);
        assert_eq!(gpu_from(&[]), Gpu::default());
    }

    #[test]
    fn gpu_temperatures() {
        assert_eq!(gpu_celsius(615), Some(61.5));
        assert_eq!(gpu_celsius(0), None, "no sensor");
        assert_eq!(gpu_celsius(u32::MAX), None);
        assert_eq!(adapter_from("0x00000001_0x0000AbCd_phys_1"), Some(Adapter { high: 1, low: 0xABCD, phys: 1 }));
        assert_eq!(adapter_from("junk"), None);
    }

    #[test]
    fn memory_in_use() {
        let m = memory_from(16 << 30, 12 << 30, Some(2e8));
        assert_eq!((m.used, m.total, m.pct, m.app), ((4u64 << 30) as f64, (16u64 << 30) as f64, 25.0, Some(2e8)));
        assert_eq!(memory_from(0, 5, None).pct, 0.0);
    }

    #[test]
    fn program_names_lose_exe() {
        assert_eq!(program_name("VPinballX64.exe".into()), "VPinballX64");
        assert_eq!(program_name("pinupdisplay.EXE".into()), "pinupdisplay");
        assert_eq!(program_name("PuPServer".into()), "PuPServer");
        assert_eq!(program_name("exe".into()), "exe");
    }

    #[test]
    fn reads_the_counters() {
        let mut load = Load::default();
        let s = load.read(&[]);
        // Windows always has CPU counters; elsewhere there are none.
        assert_eq!(s.available, cfg!(windows));
        assert_eq!(!s.cores.is_empty(), cfg!(windows));
        assert_eq!(s.memory.is_some(), cfg!(windows));
        assert!(s.app_cpu.is_some(), "this process is always sampled");
        assert_eq!(load.read(&[]), s, "a second read straight away reuses the first");
        load.asked_at = Instant::now().checked_sub(IDLE);
        load.idle();
        assert!(load.sampler.is_none() && load.procs.is_none());
    }
}
