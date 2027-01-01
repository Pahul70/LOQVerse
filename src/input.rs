//! Read-only Windows counters. A platform power reading is separate from adapter input.
use std::ptr::null;
use windows_sys::Win32::System::Performance::*;
use wmi::{COMLibrary, WMIConnection};
#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Meter {
    meter_type: Option<u32>,
    support_capabilities: Option<u32>,
    unit_modifier: Option<i32>,
}
pub(crate) struct Counter {
    query: isize,
    counter: isize,
    scale: f32,
}
impl Drop for Counter {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
impl Counter {
    pub(crate) fn open(path: &str, scale: f32) -> Option<Self> {
        let mut query = 0;
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut query) != 0 {
                return None;
            }
            let mut c = Self {
                query,
                counter: 0,
                scale,
            };
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut c.counter) != 0 {
                return None;
            }
            PdhCollectQueryData(query);
            Some(c)
        }
    }
    pub(crate) fn watts(&self) -> Option<f32> {
        unsafe {
            let mut data = std::mem::zeroed();
            if PdhCollectQueryData(self.query) != 0
                || PdhGetFormattedCounterValue(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    std::ptr::null_mut(),
                    &mut data,
                ) != 0
                || data.CStatus > 1
            {
                return None;
            }
            let watts = data.Anonymous.doubleValue as f32 * self.scale;
            (0.5..=500.).contains(&watts).then_some(watts)
        }
    }
}
pub(crate) fn instances(kind: &str) -> Vec<(String, String)> {
    let pattern = format!(r"\{kind}(*)\Power");
    let pattern: Vec<_> = pattern.encode_utf16().chain([0]).collect();
    let mut size = 0;
    unsafe {
        PdhExpandWildCardPathW(null(), pattern.as_ptr(), std::ptr::null_mut(), &mut size, 0);
        if !(1..=65536).contains(&size) {
            return Vec::new();
        }
        let mut list = vec![0u16; size as usize];
        if PdhExpandWildCardPathW(null(), pattern.as_ptr(), list.as_mut_ptr(), &mut size, 0) != 0 {
            return Vec::new();
        }
        list.split(|v| *v == 0)
            .filter_map(|s| {
                let path = String::from_utf16(s).ok()?;
                let name = path
                    .split_once('(')?
                    .1
                    .rsplit_once(')')?
                    .0
                    .to_ascii_lowercase();
                (name != "_total").then_some((path, name))
            })
            .collect()
    }
}
#[derive(Default)]
pub struct Sources {
    input: Option<Counter>,
    fallback: Option<Counter>,
    platform: Option<Counter>,
}
impl Sources {
    pub fn new(com: COMLibrary) -> Self {
        let mut out = Self::default();
        let meters = WMIConnection::with_namespace_path(r"ROOT\CIMV2\Power", com.into())
            .ok()
            .and_then(|c| {
                c.raw_query::<Meter>(
                    "SELECT MeterType,SupportCapabilities,UnitModifier FROM Win32_PowerMeter",
                )
                .ok()
            })
            .unwrap_or_default();
        if let [m] = meters.as_slice() {
            if m.meter_type == Some(0)
                && m.support_capabilities
                    .is_some_and(|v| v & 1 != 0 && v & 8 == 0)
            {
                if let Some(modifier @ (-3 | 0)) = m.unit_modifier {
                    let paths = instances("Power Meter");
                    let path = if let [(path, _)] = paths.as_slice() {
                        path.as_str()
                    } else {
                        r"\Power Meter(_Total)\Power"
                    };
                    out.input = Counter::open(path, 10_f32.powi(modifier));
                }
            }
        }
        let paths = instances("Energy Meter");
        let mut explicit = paths.iter().filter(|(_, name)| {
            matches!(
                name.replace('_', " ").as_str(),
                "ac input"
                    | "ac input power"
                    | "ac adapter input"
                    | "charger input"
                    | "ac adapter input power"
            )
        });
        if let Some((path, _)) = explicit.next() {
            if explicit.next().is_none() {
                out.fallback = Counter::open(path, 0.001);
            }
        }
        let mut system = paths.iter().filter(|(_, n)| {
            matches!(
                n.as_str(),
                "rapl_package0_psys"
                    | "rapl_psys"
                    | "psys"
                    | "platform_power"
                    | "total_system_power"
                    | "system_power"
                    | "platform power"
                    | "total system power"
            )
        });
        if let Some((path, _)) = system.next() {
            if system.next().is_none() {
                out.platform = Counter::open(path, 0.001);
            }
        }
        out
    }
    pub fn sample(&self) -> [f32; 2] {
        let ac = if crate::lenovo::online() == Some(true) {
            self.input
                .as_ref()
                .and_then(Counter::watts)
                .or_else(|| self.fallback.as_ref().and_then(Counter::watts))
        } else {
            None
        };
        [
            ac.unwrap_or_default(),
            self.platform
                .as_ref()
                .and_then(Counter::watts)
                .unwrap_or_default(),
        ]
    }
}
