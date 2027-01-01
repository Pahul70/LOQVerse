use crate::sensors::Sample;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        Mutex, OnceLock,
    },
    time::Instant,
};
use wmi::{COMLibrary, WMIConnection};
pub static INTERVAL: AtomicU32 = AtomicU32::new(1);
pub static ADVANCED: AtomicBool = AtomicBool::new(false);
pub static POWER_PAGE: AtomicBool = AtomicBool::new(false);
pub static SHARE: AtomicBool = AtomicBool::new(false);
pub static LOG: AtomicU32 = AtomicU32::new(0);
pub static GPU: AtomicBool = AtomicBool::new(true);
pub static RGB: OnceLock<bool> = OnceLock::new();
pub static LIVE: Mutex<Option<Stats>> = Mutex::new(None);
#[derive(Clone, Default)]
pub struct Stats {
    pub observed: Option<Instant>,
    pub clocks: [Option<crate::clocks::Limits>; 2],
    pub percent: Option<f32>,
    pub charging: Option<bool>,
    pub volts: Option<f32>,
    pub rate: Option<f32>,
    pub low: Option<f32>,
    pub high: Option<f32>,
    pub capacity: Option<f32>,
    pub full: Option<f32>,
    pub design: Option<f32>,
    pub cycles: Option<u32>,
    pub since: Option<Instant>,
    pub source: String,
    pub power: Vec<(String, f32)>,
    pub cpu_mhz: Option<u32>,
    pub gpu_mhz: Option<u32>,
    pub vram: Option<(u64, u64)>,
    pub pstate: Option<u32>,
    pub ram_temp: Option<f32>,
    pub vram_temp: Option<f32>,
    pub extra_disk: Option<f32>,
    pub inventory: Vec<(String, String)>,
    pub brightness: Option<u8>,
    pub lhm: bool,
}
pub fn live() -> Stats {
    LIVE.lock().unwrap().clone().unwrap_or_default()
}
type Row = HashMap<String, serde_json::Value>;
fn rows(conn: &Option<WMIConnection>, query: &str) -> Vec<Row> {
    conn.as_ref()
        .and_then(|c| c.raw_query::<Row>(query).ok())
        .unwrap_or_default()
}
fn num(r: &Row, k: &str) -> Option<u32> {
    r.get(k)?
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v != u32::MAX)
}
pub struct Monitor {
    win: Option<WMIConnection>,
    root: Option<WMIConnection>,
    last: Stats,
    shared: bool,
}
impl Monitor {
    pub fn new(com: Option<COMLibrary>) -> Self {
        let win = com.and_then(|c| WMIConnection::new(c.into()).ok());
        let root = com.and_then(|c| WMIConnection::with_namespace_path(r"ROOT\WMI", c.into()).ok());
        let _ = RGB.set(crate::lighting::Controller::open().is_some());
        let mut last = Stats::default();
        for (name, query, keys) in [
            ("Windows", "SELECT Caption,Version,BuildNumber FROM Win32_OperatingSystem", &["Caption", "Version", "BuildNumber"][..]),
            ("Board", "SELECT Manufacturer,Product FROM Win32_BaseBoard", &["Manufacturer", "Product"]),
            ("BIOS", "SELECT SMBIOSBIOSVersion FROM Win32_BIOS", &["SMBIOSBIOSVersion"]),
            ("Graphics", "SELECT Name,DriverVersion FROM Win32_VideoController", &["Name", "DriverVersion"]),
            (
                "Service",
                "SELECT Name,State FROM Win32_Service WHERE Name='ImControllerService' OR Name='LenovoVantageService' OR Name='LenovoFnAndFunctionKeys' OR Name='LoqVerseHelper'",
                &["Name", "State"],
            ),
            ("Memory", "SELECT Manufacturer,ConfiguredClockSpeed FROM Win32_PhysicalMemory", &["Manufacturer", "ConfiguredClockSpeed"]),
        ] {
            for row in rows(&win, query) {
                let value = keys
                    .iter()
                    .filter_map(|k| row.get(*k))
                    .filter(|v| !v.is_null())
                    .map(|v| v.to_string().trim_matches('"').to_owned())
                    .collect::<Vec<_>>()
                    .join("  ·  ");
                if !value.is_empty() {
                    last.inventory.push((name.into(), value));
                }
            }
        }
        Self {
            win,
            root,
            last,
            shared: false,
        }
    }
    pub fn pause(&mut self) {
        if self.shared {
            crate::hwinfo::publish([None; 2], None);
            self.shared = false;
        }
    }
    pub fn tick(&mut self, s: &mut Sample, mut stats: Stats) {
        use windows_sys::Win32::System::Power::*;
        let mut ps: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut ps) } != 0
            && ps.BatteryLifePercent <= 100
            && ps.BatteryFlag != 255
            && ps.BatteryFlag & 128 == 0
        {
            stats.percent = Some(ps.BatteryLifePercent as f32);
            stats.charging = Some(ps.BatteryFlag & 8 != 0);
        }
        if s.online == Some(false) {
            stats.since = Some(self.last.since.unwrap_or_else(Instant::now));
        }
        stats.low = self.last.low;
        stats.high = self.last.high;
        stats.inventory = self.last.inventory.clone();
        if ADVANCED.load(Relaxed) {
            let battery = rows(&self.root, "SELECT Active,RemainingCapacity,ChargeRate,DischargeRate,Voltage FROM BatteryStatus WHERE Active=TRUE");
            if let [r] = battery.as_slice() {
                stats.volts = num(r, "Voltage")
                    .filter(|v| *v > 0)
                    .map(|v| v as f32 / 1000.);
                stats.capacity = num(r, "RemainingCapacity").map(|v| v as f32 / 1000.);
                let (c, d) = (num(r, "ChargeRate"), num(r, "DischargeRate"));
                if c.is_some() || d.is_some() {
                    let (c, d) = (c.unwrap_or(0), d.unwrap_or(0));
                    let w = (c as f32 - d as f32) / 1000.;
                    if w.abs() < 500. {
                        stats.rate = Some(w);
                        stats.low = Some(stats.low.unwrap_or(w).min(w));
                        stats.high = Some(stats.high.unwrap_or(w).max(w));
                    }
                }
                let read = |class: &str, k: &str| {
                    let data = rows(
                        &self.root,
                        &format!("SELECT {k} FROM {class} WHERE Active=TRUE"),
                    );
                    if data.len() != 1 {
                        return None;
                    }
                    num(&data[0], k)
                };
                stats.full = read("BatteryFullChargedCapacity", "FullChargedCapacity")
                    .filter(|x| *x > 0)
                    .map(|x| x as f32 / 1000.);
                stats.design = read("BatteryStaticData", "DesignedCapacity")
                    .filter(|x| *x > 0)
                    .map(|x| x as f32 / 1000.);
                stats.cycles = read("BatteryCycleCount", "CycleCount");
            }
            stats.cpu_mhz = rows(&self.win, "SELECT CurrentClockSpeed FROM Win32_Processor")
                .first()
                .and_then(|r| num(r, "CurrentClockSpeed"));
            stats.brightness = rows(
                &self.root,
                "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE",
            )
            .first()
            .and_then(|r| num(r, "CurrentBrightness"))
            .filter(|b| *b <= 100)
            .map(|v| v as u8);
        }
        if s.input.is_some() {
            stats.source = "Windows input meter".into();
        }
        if let Some(power) = crate::hwinfo::power() {
            for (name, v) in power {
                if name.to_ascii_lowercase().contains("serial") {
                    continue;
                }
                stats.power.push((format!("HWiNFO · {name}"), v));
            }
        }
        if s.online == Some(true) && s.input.is_none() {
            let mut matching = stats.power.iter().filter(|(n, v)| {
                crate::hwinfo::input_label(n.split(" · ").last().unwrap_or_default())
                    && *v > 0.
                    && *v <= 500.
            });
            if let Some((name, v)) = matching.next() {
                if matching.next().is_none() {
                    s.input = Some(*v);
                    stats.source = name.clone();
                }
            }
        }
        if s.system.is_none() {
            if let Some((name, w)) = system_sensor(&stats.power) {
                s.system = Some(w);
                s.system_source = if name.starts_with("HWiNFO") {
                    "HWiNFO · system power"
                } else {
                    "LibreHardwareMonitor · system power"
                };
            } else if s.online == Some(false) {
                s.system = battery_draw()
                    .or_else(|| stats.rate.map(|w| -w).filter(|v| (0.5..=500.).contains(v)));
                if s.system.is_some() {
                    s.system_source = "Battery discharge";
                }
            }
        }
        stats.observed = Some(Instant::now());
        let share = SHARE.load(Relaxed);
        if share {
            let (snapshot, ..) = crate::tuning::current();
            crate::hwinfo::publish(snapshot.rpm, snapshot.platform.battery_temp);
        } else if self.shared {
            crate::hwinfo::publish([None; 2], None);
        }
        self.shared = share;
        if LOG.load(Relaxed) > 0 {
            let mut line = format!(
                "mode={:?} ac={:?} rejected={}",
                s.mode, s.online, s.rejected
            );
            if LOG.load(Relaxed) > 1 {
                line.push_str(&format!(" readings={:?} input={:?}", s.metrics, s.input));
            }
            if self.last.source != stats.source || LOG.load(Relaxed) > 1 || s.rejected {
                log(&line);
            }
        }
        self.last = stats.clone();
        *LIVE.lock().unwrap() = Some(stats);
    }
}
pub fn system_label(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "total system power"
            | "system power"
            | "platform power"
            | "platform power (psys)"
            | "psys"
            | "system power (psys)"
            | "total system power (psys)"
    )
}
fn system_sensor(rows: &[(String, f32)]) -> Option<(&str, f32)> {
    let mut candidates = rows.iter().filter(|(name, w)| {
        system_label(name.rsplit(" · ").next().unwrap_or_default()) && (0.5..=500.).contains(w)
    });
    let (name, w) = candidates.next()?;
    candidates.next().is_none().then_some((name, *w))
}
fn battery_draw() -> Option<f32> {
    use windows_sys::Win32::System::Power::*;
    let mut state: SYSTEM_BATTERY_STATE = unsafe { std::mem::zeroed() };
    let result = unsafe {
        CallNtPowerInformation(
            SystemBatteryState,
            std::ptr::null(),
            0,
            std::ptr::from_mut(&mut state).cast(),
            size_of::<SYSTEM_BATTERY_STATE>() as u32,
        )
    };
    let w = -(state.Rate as i32 as f32) / 1000.;
    (result == 0
        && state.AcOnLine == 0
        && state.BatteryPresent != 0
        && state.Discharging != 0
        && state.Charging == 0
        && (0.5..=500.).contains(&w))
    .then_some(w)
}
#[test]
fn system_meter_must_be_explicit_and_unique() {
    let mut rows = vec![
        ("CPU Package".into(), 30.),
        ("GPU Power".into(), 40.),
        ("AC input power".into(), 100.),
    ];
    assert_eq!(system_sensor(&rows), None);
    rows.push(("HWiNFO · Total System Power".into(), 82.));
    assert_eq!(system_sensor(&rows).unwrap().1, 82.);
    rows.push(("PSYS".into(), 90.));
    assert_eq!(system_sensor(&rows), None);
}
pub fn folder() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("LOQ-Verse")
}
pub fn log(line: &str) {
    use std::io::Write;
    let dir = folder();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("monitor.log");
    let append = path.metadata().is_ok_and(|m| m.len() < 1_000_000);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(path)
    {
        let _ = writeln!(f, "{:?}  {line}", std::time::SystemTime::now());
    }
}
