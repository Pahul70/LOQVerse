#[derive(Default, Clone, Copy)]
pub struct Sample {
    pub memory: Option<(f32, f32)>,
    pub metrics: [[Option<f32>; 3]; 2],
    pub disk: Option<(f32, f32)>, // used and available GiB on system volume
    pub temp: Option<f32>,
    pub online: Option<bool>,
    pub input: Option<f32>,
    pub system: Option<f32>,
    pub system_source: &'static str,
    pub mode: Option<usize>,
    pub rejected: bool,
}
pub enum Update {
    Tick(Sample),
    Jump([Option<f32>; 3]),
    Mode(Option<usize>, bool),
}

impl Sample {
    fn temperatures(&self) -> [Option<f32>; 3] {
        [self.metrics[0][1], self.metrics[1][1], self.temp]
    }
    pub fn apply_jump(&mut self, [cpu, gpu, disk]: [Option<f32>; 3]) {
        self.metrics[0][1] = cpu.or(self.metrics[0][1]);
        self.metrics[1][1] = gpu.or(self.metrics[1][1]);
        self.temp = disk.or(self.temp);
    }
}

// Compare consecutive probes, so a gradual drift never triggers an early frame.
fn jumps(before: [Option<f32>; 3], after: [Option<f32>; 3]) -> Option<Update> {
    let changes: [Option<f32>; 3] = std::array::from_fn(|i| {
        let value = after[i]?;
        ((value - before[i]?).abs() >= 5.).then_some(value)
    });
    changes
        .iter()
        .any(Option::is_some)
        .then_some(Update::Jump(changes))
}

#[test]
fn only_temperature_steps_interrupt_ticks() {
    let mut s = demo(0);
    let old = s;
    let a = [Some(50.), Some(45.), Some(40.)];
    let b = [Some(55.), Some(44.), Some(34.)];
    assert!(jumps([None; 3], a).is_none());
    assert!(jumps(a, [Some(54.), Some(42.), None]).is_none());
    let Some(Update::Jump(change)) = jumps(a, b) else {
        panic!()
    };
    s.apply_jump(change);
    assert_eq!(s.temperatures(), [Some(55.), old.metrics[1][1], Some(34.)]);
    assert_eq!(s.metrics[0][0], old.metrics[0][0]);
    assert_eq!(s.metrics[0][2], old.metrics[0][2]);
    assert_eq!(s.disk, old.disk);
}
pub fn demo(n: usize) -> Sample {
    let x = n as f32;
    let a = 24. + 10. * (x * 0.4).sin() + 7. * (x * 1.6).sin() + if n % 17 == 0 { 31. } else { 0. };
    let b = 46. + 19. * (x * 0.28).cos() + 9. * (x * 1.8).sin();
    Sample {
        metrics: [
            [Some(a), Some(46. + a * 0.3), Some(12. + a * 0.6)],
            [Some(b), Some(45. + b * 0.3), Some(b * 0.94)],
        ],
        memory: Some((12., 32.)),
        disk: Some((284., 182.)),
        temp: Some(41.),
        system: Some(95. + 0.18 * a + 0.75 * b),
        system_source: "Demo",
        ..Default::default()
    }
}
#[cfg(any(windows, test))]
fn usage((idle, total): (u64, u64), (i, t): (u64, u64)) -> Option<f32> {
    let span = t.checked_sub(total)?;
    let busy = span.checked_sub(i.checked_sub(idle)?)?;
    (span > 0).then(|| 100. * busy as f32 / span as f32)
}
#[test]
fn cpu_math() {
    assert_eq!(usage((10, 20), (40, 60)), Some(25.));
    assert_eq!(usage((10, 20), (10, 20)), None);
    assert_eq!(usage((10, 20), (2, 4)), None);
    assert_eq!(usage((10, 20), (30, 21)), None);
}
#[cfg(windows)]
pub mod win {
    static WORKER: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();
    pub fn wake() {
        if let Some(worker) = WORKER.get() {
            worker.unpark();
        }
    }

    mod native;
    use super::*;
    use libloading::os::windows::Library;
    use native::{Drive, Lenovo, PackagePower};
    use std::{ffi::c_void, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::FILETIME, Storage::FileSystem::GetDiskFreeSpaceExW,
        System::Threading::GetSystemTimes,
    };
    use wmi::{COMLibrary, WMIConnection};
    #[derive(serde::Deserialize)]
    struct Name {
        #[serde(rename = "Name")]
        name: String,
    }
    fn names(conn: &WMIConnection, class: &str) -> Vec<String> {
        conn.raw_query::<Name>(format!("SELECT Name FROM {class}"))
            .unwrap_or_default()
            .into_iter()
            .map(|r| r.name.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|s| !s.is_empty() && !s.contains("Microsoft Basic"))
            .collect()
    }
    pub struct Identity {
        pub model: String,
        pub cpu: String,
        pub gpu: String,
        pub drive: String,
    }
    pub static IDENTITY: std::sync::OnceLock<Identity> = std::sync::OnceLock::new();
    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }
    // NVML is loaded only from the Windows system directory. Symbols follow nvml.h.
    type Device = *mut c_void;
    type Simple = unsafe extern "C" fn() -> i32;
    struct Gpu {
        lib: Library,
        dev: Device,
    }
    impl Drop for Gpu {
        fn drop(&mut self) {
            unsafe {
                if let Ok(end) = self.lib.get::<Simple>(b"nvmlShutdown\0") {
                    end();
                }
            }
        }
    }
    impl Gpu {
        fn new() -> Option<Self> {
            unsafe {
                let lib = Library::load_with_flags(
                    "nvml.dll",
                    windows_sys::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
                .ok()?;
                if lib.get::<Simple>(b"nvmlInit_v2\0").ok()?() != 0 {
                    return None;
                }
                let mut g = Self {
                    lib,
                    dev: null_mut(),
                };
                let handle = g
                    .lib
                    .get::<unsafe extern "C" fn(u32, *mut Device) -> i32>(
                        b"nvmlDeviceGetHandleByIndex_v2\0",
                    )
                    .ok()?;
                if handle(0, &mut g.dev) != 0 || g.dev.is_null() {
                    return None;
                }
                Some(g)
            }
        }
        fn name(&self) -> Option<String> {
            let mut buf = [0u8; 128];
            unsafe {
                let read = self
                    .lib
                    .get::<unsafe extern "C" fn(Device, *mut u8, u32) -> i32>(
                        b"nvmlDeviceGetName\0",
                    )
                    .ok()?;
                if read(self.dev, buf.as_mut_ptr(), 128) != 0 {
                    return None;
                }
            }
            let name = std::ffi::CStr::from_bytes_until_nul(&buf)
                .ok()?
                .to_string_lossy()
                .trim()
                .to_owned();
            (!name.is_empty()).then_some(name)
        }
        fn extra(&self, st: &mut crate::monitor::Stats) {
            #[repr(C)]
            #[derive(Default)]
            struct Mem {
                total: u64,
                free: u64,
                used: u64,
            }
            unsafe {
                st.clocks = crate::clocks::inspect(&self.lib, self.dev);
                let mut mem = Mem::default();
                if let Ok(read) = self
                    .lib
                    .get::<unsafe extern "C" fn(Device, *mut Mem) -> i32>(
                        b"nvmlDeviceGetMemoryInfo\0",
                    )
                {
                    if read(self.dev, &mut mem) == 0 && mem.total > 0 {
                        st.vram = Some((mem.used, mem.total));
                    }
                }
                let mut v = 0;
                if let Ok(read) = self
                    .lib
                    .get::<unsafe extern "C" fn(Device, u32, *mut u32) -> i32>(
                        b"nvmlDeviceGetClockInfo\0",
                    )
                {
                    if read(self.dev, 0, &mut v) == 0 {
                        st.gpu_mhz = Some(v);
                    }
                }
                if let Ok(read) = self
                    .lib
                    .get::<unsafe extern "C" fn(Device, *mut u32) -> i32>(
                        b"nvmlDeviceGetPerformanceState\0",
                    )
                {
                    if read(self.dev, &mut v) == 0 && v <= 15 {
                        st.pstate = Some(v);
                    }
                }
            }
        }
        fn temperature(&self) -> Option<f32> {
            let mut temp = 0;
            unsafe {
                let read = self
                    .lib
                    .get::<unsafe extern "C" fn(Device, u32, *mut u32) -> i32>(
                        b"nvmlDeviceGetTemperature\0",
                    )
                    .ok()?;
                (read(self.dev, 0, &mut temp) == 0 && (1..=125).contains(&temp))
                    .then_some(temp as f32)
            }
        }
        fn sample(&self) -> [Option<f32>; 3] {
            unsafe {
                let mut load = [0u32; 2];
                let mut power = 0;
                let u = self
                    .lib
                    .get::<unsafe extern "C" fn(Device, *mut u32) -> i32>(
                        b"nvmlDeviceGetUtilizationRates\0",
                    )
                    .ok()
                    .and_then(|f| (f(self.dev, load.as_mut_ptr()) == 0).then_some(load[0] as f32));
                let t = self.temperature();
                let p = self
                    .lib
                    .get::<unsafe extern "C" fn(Device, *mut u32) -> i32>(
                        b"nvmlDeviceGetPowerUsage\0",
                    )
                    .ok()
                    .and_then(|f| (f(self.dev, &mut power) == 0).then_some(power as f32 / 1000.));
                [u, t, p]
            }
        }
    }
    #[derive(serde::Deserialize)]
    #[allow(non_snake_case)]
    struct Sensor {
        Name: String,
        SensorType: String,
        Value: Option<f32>,
        Identifier: String,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Partition {
        disk_index: u32,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Disk {
        index: u32,
        model: String,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Hardware {
        name: String,
        identifier: String,
    }

    // The monitor's enumeration order need not match Windows disk numbers.
    fn match_drive(index: u32, disks: &[Disk], devices: &[Hardware]) -> Option<String> {
        let model = disks.iter().find(|d| d.index == index)?.model.trim();
        let matches = |name: &str| name.trim().eq_ignore_ascii_case(model);
        if model.is_empty() || disks.iter().filter(|d| matches(&d.model)).count() != 1 {
            return None;
        }
        let mut candidates = devices
            .iter()
            .filter(|d| d.identifier.starts_with("/nvme/") && matches(&d.name));
        let id = &candidates.next()?.identifier;
        candidates.next().is_none().then(|| format!("{id}/"))
    }

    fn system_disks(com: COMLibrary, drive: &str) -> Option<(u32, Vec<Disk>)> {
        if drive.len() != 2 || !drive.ends_with(':') || !drive.as_bytes()[0].is_ascii_alphabetic() {
            return None;
        }
        let conn = WMIConnection::new(com.into()).ok()?;
        let parts = conn.raw_query::<Partition>(format!(
            "ASSOCIATORS OF {{Win32_LogicalDisk.DeviceID='{drive}'}} WHERE AssocClass=Win32_LogicalDiskToPartition"
        )).ok()?;
        let [part] = parts.as_slice() else {
            return None;
        };
        let disks = conn
            .raw_query("SELECT Index, Model FROM Win32_DiskDrive")
            .ok()?;
        Some((part.disk_index, disks))
    }

    #[test]
    fn drive_identity() {
        let mut disks = vec![Disk {
            index: 0,
            model: "System".into(),
        }];
        let devices = [
            Hardware {
                name: "Other".into(),
                identifier: "/nvme/0".into(),
            },
            Hardware {
                name: "system ".into(),
                identifier: "/nvme/1".into(),
            },
        ];
        assert_eq!(
            match_drive(0, &disks, &devices).as_deref(),
            Some("/nvme/1/")
        );
        assert_eq!(match_drive(0, &disks, &devices[..1]), None);
        disks.push(Disk {
            index: 1,
            model: "System".into(),
        });
        assert_eq!(match_drive(0, &disks, &devices), None);
    }

    #[test]
    #[ignore = "requires local Windows WMI access"]
    fn local_system_volume() {
        let (index, disks) = system_disks(
            COMLibrary::new().unwrap(),
            &std::env::var("SystemDrive").unwrap(),
        )
        .unwrap();
        assert!(disks.iter().any(|d| d.index == index));
        println!("Windows volume on disk {index} of {} disks", disks.len());
    }

    pub fn worker(
        tx: std::sync::mpsc::Sender<Update>,
        ctx: eframe::egui::Context,
        request: std::sync::Arc<std::sync::atomic::AtomicU8>,
    ) {
        use crate::lenovo::online;
        let _ = WORKER.set(std::thread::current());
        crate::osd::watch();
        let take = || request.swap(0, std::sync::atomic::Ordering::Relaxed);
        let mut bridge = native::Bridge::default();
        use std::time::{Duration, Instant};
        let mut gpu_enabled = monitor::GPU.load(Relaxed);
        let mut gpu = gpu_enabled.then(Gpu::new).flatten();
        let drive = std::env::var("SystemDrive").unwrap_or_default();
        let com = COMLibrary::new().ok();
        let cpu = com.and_then(Lenovo::new);
        let meter = PackagePower::new();
        let mut local_meters = None;
        let mut domains = None;
        let disks = com.and_then(|com| system_disks(com, &drive));
        if let Some(conn) = com.and_then(|c| WMIConnection::new(c.into()).ok()) {
            let model =
                crate::lenovo::loq_model(&conn).unwrap_or_else(|| "Model unavailable".into());
            let cpu = names(&conn, "Win32_Processor")
                .into_iter()
                .next()
                .unwrap_or_else(|| "Processor unavailable".into())
                .replace("(R)", "")
                .replace("(TM)", "");
            let gpu_name = gpu
                .as_ref()
                .and_then(Gpu::name)
                .or_else(|| {
                    let cards = names(&conn, "Win32_VideoController");
                    cards
                        .iter()
                        .find(|n| n.contains("NVIDIA"))
                        .cloned()
                        .or_else(|| cards.into_iter().next())
                })
                .unwrap_or_else(|| "Graphics unavailable".into());
            let drive = disks
                .as_ref()
                .and_then(|(i, list)| list.iter().find(|d| d.index == *i))
                .map(|d| d.model.trim().to_owned())
                .unwrap_or_else(|| "Unavailable".into());
            let _ = IDENTITY.set(Identity {
                model,
                cpu,
                gpu: gpu_name,
                drive,
            });
        }
        let disk = disks.as_ref().and_then(|(index, _)| Drive::open(*index));
        let lhm = com.and_then(|com| {
            WMIConnection::with_namespace_path(r"ROOT\LibreHardwareMonitor", com.into()).ok()
        });
        let nvme = lhm.as_ref().and_then(|conn| {
            let (index, disks) = disks.as_ref()?;
            let devices = conn
                .raw_query::<Hardware>("SELECT Name, Identifier FROM Hardware")
                .ok()?;
            match_drive(*index, disks, &devices)
        });
        let root: Vec<_> = format!("{drive}\\\0").encode_utf16().collect();
        use crate::monitor;
        use std::sync::atomic::Ordering::Relaxed;
        let mut monitor = monitor::Monitor::new(com);
        let second = disks
            .as_ref()
            .and_then(|(idx, ds)| ds.iter().find(|d| d.index != *idx))
            .and_then(|disk| Drive::open(disk.index));
        let mut smart = false;
        let mut wait = |bridge: &mut native::Bridge, delay: Duration| {
            let start = Instant::now();
            loop {
                let held = crate::shortcuts::held();
                if held != smart {
                    if bridge.smart(held).is_some() {
                        smart = held;
                    }
                }
                let left = delay.saturating_sub(start.elapsed());
                if left.is_zero() {
                    break;
                }
                let interval = if crate::shortcuts::SMART.load(Relaxed) {
                    left.min(Duration::from_millis(40))
                } else {
                    left
                };
                let before = Instant::now();
                std::thread::park_timeout(interval);
                if before.elapsed() < interval {
                    break;
                }
            }
        };
        let mut prev = None;

        loop {
            if crate::tray::background() {
                domains = None;
                gpu = None;
                gpu_enabled = false;
                monitor.pause();
                prev = None;
                let cmd = take();
                let (_, mode, _) = bridge.query(if cmd == 0 {
                    crate::lenovo::MODE_ONLY
                } else {
                    cmd
                });
                if let Some(m) = mode {
                    crate::popup::mode(m);
                }
                wait(&mut bridge, Duration::from_millis(250));
                continue;
            }
            let start = Instant::now();
            let mut s = Sample::default();
            let mut stats = monitor::Stats::default();
            stats.lhm = lhm.is_some();
            let enabled = monitor::GPU.load(Relaxed);
            if enabled != gpu_enabled {
                gpu = if enabled { Gpu::new() } else { None };
                gpu_enabled = enabled;
            }
            if monitor::ADVANCED.load(Relaxed) {
                stats.extra_disk = second.as_ref().and_then(Drive::temperature);
                if let Some(g) = &gpu {
                    g.extra(&mut stats);
                }
            }
            unsafe {
                use windows_sys::Win32::System::SystemInformation::{
                    GlobalMemoryStatusEx, MEMORYSTATUSEX,
                };
                let mut mem: MEMORYSTATUSEX = std::mem::zeroed();
                mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
                if GlobalMemoryStatusEx(&mut mem) != 0 && mem.ullTotalPhys > 0 {
                    s.memory = Some((
                        (mem.ullTotalPhys - mem.ullAvailPhys) as f32 / 1073741824.,
                        mem.ullTotalPhys as f32 / 1073741824.,
                    ));
                }
            }
            // Windows initializes the output structs on success. Kernel time includes idle time.
            unsafe {
                let mut a = std::mem::zeroed();
                let mut b = std::mem::zeroed();
                let mut c = std::mem::zeroed();
                if GetSystemTimes(&mut a, &mut b, &mut c) != 0 {
                    let now = (ticks(a), ticks(b) + ticks(c));
                    s.metrics[0][0] = prev.replace(now).and_then(|old| usage(old, now));
                }
                let (mut total, mut free) = (0, 0);
                if !drive.is_empty()
                    && GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut total, &mut free) != 0
                    && total > 0
                    && free <= total
                {
                    s.disk = Some((
                        (total - free) as f32 / 1073741824.,
                        free as f32 / 1073741824.,
                    ));
                }
            }
            if let Some(g) = &gpu {
                s.metrics[1] = g.sample()
            }
            if let Some(conn) = &lhm {
                let query = "SELECT Name, SensorType, Value, Identifier FROM Sensor \
                             WHERE SensorType='Temperature' OR SensorType='Power'";
                if let Ok(rows) = conn.raw_query::<Sensor>(query) {
                    for row in rows {
                        let value = row.Value.filter(|v| v.is_finite());
                        match (row.Name.as_str(), row.SensorType.as_str()) {
                            ("CPU Package", "Temperature") => s.metrics[0][1] = value,
                            ("CPU Package", "Power") => s.metrics[0][2] = value,
                            (name, "Power")
                                if !name.to_ascii_lowercase().contains("serial")
                                    && (monitor::POWER_PAGE.load(Relaxed)
                                        || crate::hwinfo::input_label(name)
                                        || monitor::system_label(name)) =>
                            {
                                if let Some(v) = value.filter(|v| (0.0..=500.).contains(v)) {
                                    stats
                                        .power
                                        .push((format!("LibreHardwareMonitor · {name}"), v));
                                }
                            }
                            (name, "Temperature") if name.contains("GPU Memory") => {
                                stats.vram_temp = value
                            }
                            (_, "Temperature")
                                if row.Identifier.contains("/ram/")
                                    || row.Identifier.contains("/memory/") =>
                            {
                                stats.ram_temp = value
                            }
                            ("Temperature" | "Composite Temperature", "Temperature")
                                if nvme
                                    .as_ref()
                                    .is_some_and(|id| row.Identifier.starts_with(id)) =>
                            {
                                s.temp = value
                            }
                            _ => {}
                        }
                    }
                }
            }
            let (temp, mode, failed) = bridge.query(take());
            crate::voltage_ui::poll(|r| bridge.voltage(r));
            crate::tuning::poll(|request| bridge.tune(request));
            crate::tuning::poll_overlay(|action| bridge.overlay(action));
            s.mode = mode;

            s.rejected = failed;
            s.online = online();
            let [mut watts, mut platform] = bridge.input().unwrap_or_default();
            if platform.is_none() || (s.online == Some(true) && watts.is_none()) {
                let [ac, total] = local_meters
                    .get_or_insert_with(|| com.map(crate::input::Sources::new).unwrap_or_default())
                    .sample();
                watts = watts.or((ac > 0.).then_some(ac));
                platform = platform.or((total > 0.).then_some(total));
            }
            if s.online == Some(true) {
                s.input = watts;
            }
            if let Some(w) = platform {
                s.system = Some(w);
                s.system_source = "Platform energy meter (PSYS)";
            }
            if monitor::POWER_PAGE.load(Relaxed) {
                domains
                    .get_or_insert_with(crate::domains::Domains::open)
                    .append(&mut stats.power);
            } else {
                domains = None;
            }
            s.metrics[0][1] = temp
                .or_else(|| cpu.as_ref().and_then(Lenovo::temperature))
                .or(s.metrics[0][1]);
            s.metrics[0][2] = meter
                .as_ref()
                .and_then(PackagePower::watts)
                .or(s.metrics[0][2]);
            s.temp = disk.as_ref().and_then(Drive::temperature).or(s.temp);
            monitor.tick(&mut s, stats);
            if tx.send(Update::Tick(s)).is_err() {
                return;
            }
            ctx.request_repaint();
            let mut last = s.temperatures();
            let seconds = monitor::INTERVAL.load(Relaxed).clamp(1, 5) as u64;
            for ms in (250..=seconds * 1000).step_by(250) {
                let deadline = Duration::from_millis(ms);
                if start.elapsed() >= deadline {
                    continue;
                }
                while start.elapsed() < deadline {
                    wait(&mut bridge, deadline.saturating_sub(start.elapsed()));
                    if start.elapsed() >= deadline {
                        break;
                    }
                    if crate::voltage_ui::pending() {
                        crate::voltage_ui::poll(|r| bridge.voltage(r));
                        ctx.request_repaint();
                    }
                    if crate::tuning::has_pending() {
                        crate::tuning::poll(|request| bridge.tune(request));
                        ctx.request_repaint();
                    }
                    let cmd = take();
                    let (_, mode, failed) = bridge.query(cmd);
                    if mode != s.mode || cmd != 0 {
                        s.mode = mode;

                        if tx.send(Update::Mode(mode, failed)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
                if start.elapsed() >= Duration::from_secs(seconds) {
                    break;
                }
                let cmd = take();
                let (temp, mode, failed) = bridge.query(cmd);
                if cmd != 0 || (mode.is_some() && mode != s.mode) {
                    s.mode = mode;

                    if tx.send(Update::Mode(mode, failed)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
                let now = [
                    temp.or_else(|| cpu.as_ref().and_then(Lenovo::temperature)),
                    gpu.as_ref().and_then(Gpu::temperature),
                    disk.as_ref().and_then(Drive::temperature),
                ];
                if let Some(update) = jumps(last, now) {
                    if tx.send(update).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
                last = now;
            }
            std::thread::sleep(Duration::from_secs(seconds).saturating_sub(start.elapsed()));
        }
    }
}
