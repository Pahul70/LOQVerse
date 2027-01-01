pub(super) use crate::lenovo::Lenovo;
use crate::lenovo::{self, MODES};
use std::io::{Read, Write};
use std::{
    fs::{File, OpenOptions},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    ptr::{null, null_mut},
};
use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use windows_sys::Win32::System::{Ioctl::*, Performance::*, IO::DeviceIoControl};
#[cfg(test)]
use wmi::COMLibrary;

#[derive(Default)]
pub(super) struct Bridge(Option<File>);
impl Bridge {
    pub fn voltage(
        &mut self,
        (domain, value, baseline): (u8, i32, i32),
    ) -> Option<crate::uv_wire::State> {
        let mut pipe = self.0.take()?;
        let mut request = vec![crate::uv_wire::COMMAND, domain];
        request.extend(value.to_le_bytes());
        request.extend(baseline.to_le_bytes());
        pipe.write_all(&request).ok()?;
        let mut size = [0u8; 4];
        pipe.read_exact(&mut size).ok()?;
        let size = u32::from_le_bytes(size) as usize;
        if !(1..=4096).contains(&size) {
            return None;
        }
        let mut data = vec![0; size];
        pipe.read_exact(&mut data).ok()?;
        let state = serde_json::from_slice(&data).ok()?;
        self.0 = Some(pipe);
        Some(state)
    }
    pub fn input(&mut self) -> Option<[Option<f32>; 2]> {
        let mut pipe = self.0.take()?;
        let mut bytes = [0; 8];
        pipe.write_all(&[246]).ok()?;
        pipe.read_exact(&mut bytes).ok()?;
        self.0 = Some(pipe);
        Some([0usize, 4].map(|i| {
            let w = f32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
            (0.5..=500.).contains(&w).then_some(w)
        }))
    }
    pub fn smart(&mut self, held: bool) -> Option<bool> {
        let mut pipe = self.0.take()?;
        pipe.write_all(&[247, held as u8]).ok()?;
        let mut ok = [0];
        pipe.read_exact(&mut ok).ok()?;
        self.0 = Some(pipe);
        Some(ok[0] == 1)
    }
    pub fn overlay(&mut self, action: u8) -> Option<[u8; 2]> {
        let mut pipe = self.0.take()?;
        pipe.write_all(&[250, action]).ok()?;
        let mut result = [0; 2];
        pipe.read_exact(&mut result).ok()?;
        self.0 = Some(pipe);
        Some(result)
    }
    pub fn tune(
        &mut self,
        (index, value, baseline): (u8, i32, i32),
    ) -> Option<crate::tune_wire::Snapshot> {
        let mut pipe = self.0.take()?;
        let mut request = vec![crate::tune_wire::CMD, index];
        request.extend(value.to_le_bytes());
        request.extend(baseline.to_le_bytes());
        pipe.write_all(&request).ok()?;
        let mut len = [0; 4];
        pipe.read_exact(&mut len).ok()?;
        let len = u32::from_le_bytes(len) as usize;
        if !(1..=4096).contains(&len) {
            return None;
        }
        let mut data = vec![0; len];
        pipe.read_exact(&mut data).ok()?;
        let snapshot = serde_json::from_slice(&data).ok()?;
        self.0 = Some(pipe);
        Some(snapshot)
    }
    pub fn query(&mut self, cmd: u8) -> (Option<f32>, Option<usize>, bool) {
        if self.0.is_none() && cmd != lenovo::TEMP_ONLY {
            self.0 = OpenOptions::new()
                .read(true)
                .write(true)
                .access_mode(0x120183)
                .security_qos_flags(SECURITY_IDENTIFICATION)
                .open(lenovo::PIPE)
                .ok();
        }
        let mut out = [0; 3];
        if let Some(pipe) = &mut self.0 {
            if pipe
                .write_all(&[cmd])
                .and_then(|_| pipe.read_exact(&mut out))
                .is_ok()
            {
                crate::osd::utility(out[2] >> 1);
                return (
                    (1..=125).contains(&out[0]).then_some(out[0] as f32),
                    MODES.iter().position(|&m| m == out[1]),
                    out[2] & 1 != 0,
                );
            }
            self.0 = None;
        }
        (None, None, MODES.contains(&cmd))
    }
}

#[derive(serde::Deserialize)]
struct Meter {
    #[serde(rename = "MeterType")]
    kind: Option<u32>,
    #[serde(rename = "SupportCapabilities")]
    capabilities: Option<u32>,
}
pub(super) fn input_meter(com: wmi::COMLibrary) -> Option<PackagePower> {
    let conn = wmi::WMIConnection::with_namespace_path(r"ROOT\CIMV2\Power", com.into()).ok()?;
    let meters = conn
        .raw_query::<Meter>("SELECT MeterType, SupportCapabilities FROM Win32_PowerMeter")
        .ok()?;
    let [meter] = meters.as_slice() else {
        return None;
    };
    if meter.kind != Some(0) || meter.capabilities? & 1 == 0 {
        return None;
    }
    PackagePower::open(windows_sys::w!(r"\Power Meter(_Total)\Power"))
}

pub(super) struct PackagePower {
    query: isize,
    counter: isize,
}

impl PackagePower {
    pub fn new() -> Option<Self> {
        Self::open(windows_sys::w!(r"\Energy Meter(RAPL_Package0_PKG)\Power"))
    }
    fn open(path: *const u16) -> Option<Self> {
        let mut query = 0;
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut query) != 0 {
                return None;
            }
            let mut meter = Self { query, counter: 0 };
            if PdhAddEnglishCounterW(query, path, 0, &mut meter.counter) != 0 {
                return None;
            }
            Some(meter)
        }
    }

    pub fn watts(&self) -> Option<f32> {
        unsafe {
            let mut value = std::mem::zeroed();
            if PdhCollectQueryData(self.query) != 0
                || PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE, null_mut(), &mut value)
                    != 0
                || value.CStatus > 1
            {
                return None;
            }
            let watts = value.Anonymous.doubleValue as f32 / 1000.;
            (watts > 0. && watts < 500.).then_some(watts)
        }
    }
}
impl Drop for PackagePower {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

pub(super) struct Drive(File);
impl Drive {
    pub fn open(index: u32) -> Option<Self> {
        // Metadata queries only. Request neither read nor write access to sectors.
        OpenOptions::new()
            .read(true)
            .access_mode(0)
            .open(format!(r"\\.\PhysicalDrive{index}"))
            .ok()
            .map(Self)
    }

    pub fn temperature(&self) -> Option<f32> {
        let input = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceTemperatureProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        // The descriptor has a variable-length tail. Only consume its first entry.
        let mut output = [0u32; 256];
        let mut bytes = 0;
        unsafe {
            if DeviceIoControl(
                self.0.as_raw_handle(),
                IOCTL_STORAGE_QUERY_PROPERTY,
                (&raw const input).cast(),
                size_of_val(&input) as u32,
                output.as_mut_ptr().cast(),
                size_of_val(&output) as u32,
                &mut bytes,
                null_mut(),
            ) == 0
                || bytes < size_of::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>() as u32
            {
                return None;
            }
            let desc = &*output
                .as_ptr()
                .cast::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>();
            let info = desc.TemperatureInfo[0];
            (desc.InfoCount > 0 && info.Index == 0 && (1..=125).contains(&info.Temperature))
                .then_some(info.Temperature as f32)
        }
    }
}

#[test]
#[ignore = "requires access to Lenovo WMI"]
fn local_lenovo_temperature() {
    use super::Update;
    use std::time::{Duration, Instant};
    let (tx, rx) = std::sync::mpsc::channel();
    let worker =
        std::thread::spawn(move || super::worker(tx, Default::default(), Default::default()));
    let mut ticks = 0;
    let mut first = None;
    while ticks < 6 {
        if let Update::Tick(s) = rx.recv_timeout(Duration::from_secs(8)).unwrap() {
            let start = first.get_or_insert_with(Instant::now);
            if ticks > 0 {
                assert!(s.metrics.iter().flatten().all(Option::is_some));
                assert!(s.temp.is_some() && s.disk.is_some());
                println!(
                    "CPU {:?}, GPU {:?}, SSD {:?} C",
                    s.metrics[0], s.metrics[1], s.temp
                );
                assert!((start.elapsed().as_secs_f32() - ticks as f32).abs() < 0.5);
            }
            ticks += 1;
        }
    }
    drop(rx);
    worker.join().unwrap();
}

#[test]
#[ignore = "reads local sensors on the LOQ"]
fn local_sensors() {
    let com = COMLibrary::new().unwrap();
    let (index, _) = super::system_disks(com, &std::env::var("SystemDrive").unwrap()).unwrap();
    let disk = Drive::open(index);
    let meter = PackagePower::new();
    let cpu = Lenovo::new(com);
    for i in 0..4 {
        let start = std::time::Instant::now();
        let watts = meter.as_ref().and_then(PackagePower::watts);
        let ssd = disk.as_ref().and_then(Drive::temperature);
        let temp = cpu.as_ref().and_then(Lenovo::temperature);
        assert!(ssd.is_some());
        if i > 0 {
            assert!(watts.is_some());
        }
        println!(
            "CPU {temp:?} C, {watts:?} W, disk {index} {ssd:?} C, query {:?}",
            start.elapsed()
        );
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
