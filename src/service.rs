use crate::lenovo::{self, Lenovo, MODES, TEMP_ONLY};
use std::{
    ffi::{c_void, OsString},
    fs::File,
    io::{Read, Write},
    os::windows::{ffi::OsStringExt, io::FromRawHandle},
    ptr::{null, null_mut},
    sync::OnceLock,
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
        System::{Pipes::*, Services::*, Threading::*},
    },
};
use wmi::{COMLibrary, WMIConnection};

const NAME: *const u16 = w!("LoqVerseHelper");
static MAIN: OnceLock<std::thread::Thread> = OnceLock::new();
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn stopping() -> bool {
    STOP.load(std::sync::atomic::Ordering::Acquire)
}
pub fn run() {
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: NAME.cast_mut(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: null_mut(),
            lpServiceProc: None,
        },
    ];
    unsafe {
        StartServiceCtrlDispatcherW(table.as_ptr());
    }
}
unsafe extern "system" fn control(code: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    match code {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            STOP.store(true, std::sync::atomic::Ordering::Release);
            if let Some(t) = MAIN.get() {
                t.unpark();
            }
            0
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}
unsafe extern "system" fn service_main(_: u32, _: *mut *mut u16) {
    let _ = MAIN.set(std::thread::current());
    let handle = RegisterServiceCtrlHandlerExW(NAME, Some(control), null());
    if handle.is_null() {
        return;
    }
    let report = |state, controls, error| {
        SetServiceStatus(
            handle,
            &SERVICE_STATUS {
                dwServiceType: SERVICE_WIN32_OWN_PROCESS,
                dwCurrentState: state,
                dwControlsAccepted: controls,
                dwWin32ExitCode: error,
                dwServiceSpecificExitCode: 0,
                dwCheckPoint: 0,
                dwWaitHint: 0,
            },
        );
    };
    let Some(pipe) = create_pipe() else {
        report(SERVICE_STOPPED, 0, GetLastError());
        return;
    };
    // Own-process service. The blocking pipe thread ends with this process on SCM stop.
    std::thread::spawn(move || serve(pipe));
    report(
        SERVICE_RUNNING,
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN,
        0,
    );
    while !STOP.load(std::sync::atomic::Ordering::Acquire) {
        std::thread::park();
    }
    crate::undervolt::cancel();
    report(SERVICE_STOPPED, 0, 0);
}
unsafe fn create_pipe() -> Option<File> {
    // SYSTEM owns the single endpoint. Interactive users get data access only.
    let mut sd = null_mut();
    if ConvertStringSecurityDescriptorToSecurityDescriptorW(
        w!("D:P(A;;GA;;;SY)(A;;0x120183;;;IU)"),
        1,
        &mut sd,
        null_mut(),
    ) == 0
    {
        return None;
    }
    let attr = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd,
        bInheritHandle: 0,
    };
    let name: Vec<u16> = lenovo::PIPE.encode_utf16().chain([0]).collect();
    let pipe = CreateNamedPipeW(
        name.as_ptr(),
        PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
        PIPE_REJECT_REMOTE_CLIENTS,
        1,
        64,
        64,
        0,
        &attr,
    );
    LocalFree(sd);
    if pipe == INVALID_HANDLE_VALUE {
        None
    } else {
        Some(File::from_raw_handle(pipe))
    }
}
fn installed_client(pipe: HANDLE) -> bool {
    unsafe {
        let mut pid = 0;
        if GetNamedPipeClientProcessId(pipe, &mut pid) == 0 {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        ok != 0
            && std::env::current_exe().is_ok_and(|exe| {
                exe.with_file_name("loq-verse.exe").as_os_str()
                    == OsString::from_wide(&path[..len as usize])
            })
    }
}

#[derive(serde::Deserialize)]
#[serde(rename = "LENOVO_GAMEZONE_DATA")]
struct Zone {
    #[serde(rename = "__PATH")]
    path: String,
}
#[derive(serde::Deserialize, serde::Serialize)]
struct Data {
    #[serde(rename = "Data")]
    value: i32,
}
#[derive(serde::Serialize)]
struct Igpu {
    mode: i32,
}
#[derive(serde::Deserialize)]
#[serde(rename = "LENOVO_OTHER_METHOD")]
struct Thermal {
    #[serde(rename = "__PATH")]
    path: String,
}
#[derive(serde::Deserialize)]
struct ThermalSupport {
    mode: u32,
}

use crate::tune_wire::GpuResult;
#[derive(Clone, Copy, PartialEq)]
enum PolicySource {
    GameZone,
    Capability,
    None,
}

fn gpu_outcome(switched: bool, policy_ok: bool, confirmed: bool) -> GpuResult {
    match (switched, policy_ok, confirmed) {
        (true, false, _) => GpuResult::FinishAfterRestart,
        (true, true, true) => GpuResult::Restart,
        (true, true, false) => GpuResult::VerifyAfterRestart,
        (false, false, _) => GpuResult::Rejected,
        (false, true, true) => GpuResult::Applied,
        (false, true, false) => GpuResult::NotConfirmed,
    }
}

struct Modes {
    wmi: WMIConnection,
    path: String,
    mask: u8,
    source: &'static str,
    energy: Option<crate::energy::Energy>,
}
fn mode_mask(bits: Option<u32>, custom: bool) -> u8 {
    match bits.filter(|v| v & 7 != 0 && *v != u32::MAX) {
        Some(v) => (v & 7) as u8 | (((v >> 16) & 1) as u8) << 3,
        None => {
            if custom {
                15
            } else {
                7
            }
        }
    }
}
impl Modes {
    fn new(com: COMLibrary) -> Option<Self> {
        let model = lenovo::loq_model(&WMIConnection::new(com.into()).ok()?)?;
        let wmi = WMIConnection::with_namespace_path(r"ROOT\WMI", com.into()).ok()?;
        let bits = wmi
            .raw_query::<Thermal>("SELECT * FROM LENOVO_OTHER_METHOD")
            .ok()
            .and_then(|rows| {
                rows.into_iter().find_map(|row| {
                    wmi.exec_instance_method::<Thermal, _, ThermalSupport>(
                        "GetSupportThermalMode",
                        &row.path,
                        (),
                    )
                    .ok()
                    .map(|s| s.mode)
                })
            });
        let custom = wmi
            .raw_query::<std::collections::HashMap<String, wmi::Variant>>(format!(
                "SELECT IDs FROM LENOVO_CAPABILITY_DATA_01 WHERE IDs={}",
                crate::tune_wire::IDS[0]
            ))
            .is_ok_and(|r| !r.is_empty());
        let mut modes = Self {
            wmi,
            path: String::new(),
            mask: 0,
            source: "Unavailable",
            energy: None,
        };
        for zone in modes
            .wmi
            .raw_query::<Zone>("SELECT * FROM LENOVO_GAMEZONE_DATA")
            .unwrap_or_default()
        {
            modes.path = zone.path;
            for method in ["GetSmartFanMode", "GetThermalMode"] {
                modes.source = method;
                if let Some(current) = modes.read() {
                    modes.mask = mode_mask(bits, custom || current == 255);
                    return Some(modes);
                }
            }
        }
        modes.source = "Unavailable";
        if model.contains("ESSENTIAL") || model.ends_with('E') {
            if let Some(driver) = crate::energy::Energy::smart_power() {
                modes.source = "EnergyDrv ITS";
                modes.energy = Some(driver);
                modes.mask = 7;
            }
        }
        Some(modes)
    }
    fn read(&self) -> Option<u8> {
        if let Some(driver) = &self.energy {
            return driver.mode();
        }
        if self.source == "Unavailable" {
            return None;
        }
        let raw = self
            .wmi
            .exec_instance_method::<Zone, _, Data>(self.source, &self.path, ())
            .ok()?
            .value;
        u8::try_from(raw).ok().filter(|v| MODES.contains(v))
    }
    fn gpu_state(
        &self,
        control: Option<&crate::firmware::Controls>,
    ) -> ([Option<i32>; 2], PolicySource) {
        let get = |name: &str| {
            if self.path.is_empty() {
                return None;
            }
            self.wmi
                .exec_instance_method::<Zone, _, Data>(name, &self.path, ())
                .ok()
                .map(|r| r.value)
        };
        let unavailable = ([None; 2], PolicySource::None);
        let mut mux = None;
        if get("IsSupportGSync").is_some_and(|n| n > 0) {
            mux = get("GetGSyncStatus").filter(|v| matches!(v, 0 | 1));
            if mux.is_none() {
                return unavailable;
            }
        }
        // Prefer Lenovo GameZone, as in Toolkit's standard hybrid mode path.
        if get("IsSupportIGPUMode").is_some_and(|n| n > 0) {
            if let Some(policy) = get("GetIGPUModeStatus").filter(|v| (0..=2).contains(v)) {
                return ([mux, Some(policy)], PolicySource::GameZone);
            }
            return unavailable;
        }
        if let Some(policy) = control.and_then(|c| c.policy()) {
            ([mux, Some(policy)], PolicySource::Capability)
        } else {
            ([mux, None], PolicySource::None)
        }
    }
    fn graphics(
        &self,
        control: Option<&crate::firmware::Controls>,
        target: i32,
        old: i32,
    ) -> GpuResult {
        use GpuResult::*;
        let (pair, source) = self.gpu_state(control);
        let mut p = crate::tune_wire::Platform::default();
        p.controls[9..=10].copy_from_slice(&pair);
        if !p.supports_graphics(target) {
            return Unavailable;
        }
        if p.graphics() != Some(old) || target == old {
            return Stale;
        }
        if lenovo::online() != Some(true) {
            return Power;
        }
        let switch = old == 3 || target == 3;
        let mux = i32::from(target == 3);
        let policy = if target == 3 { 0 } else { target };
        // A MUX request can be held until the next boot. Never reverse it based on stale telemetry.
        if switch
            && self
                .wmi
                .exec_instance_method::<Zone, _, ()>(
                    "SetGSyncStatus",
                    &self.path,
                    Data { value: mux },
                )
                .is_err()
        {
            return Rejected;
        }
        let change_policy = pair[1].is_some_and(|v| v != policy);
        if change_policy {
            let sent = lenovo::online() == Some(true)
                && match source {
                    PolicySource::GameZone => self
                        .wmi
                        .exec_instance_method::<Zone, _, ()>(
                            "SetIGPUModeStatus",
                            &self.path,
                            Igpu { mode: policy },
                        )
                        .is_ok(),
                    PolicySource::Capability => control.is_some_and(|c| c.set_policy(policy)),
                    PolicySource::None => false,
                };
            if !sent {
                return gpu_outcome(switch, false, false);
            }
        }
        for delay in [50, 120, 240, 480] {
            std::thread::sleep(Duration::from_millis(delay));
            let (observed, provider) = self.gpu_state(control);
            if change_policy
                && source == PolicySource::Capability
                && control.is_some_and(|c| c.policy_rejected())
            {
                if delay == 480 {
                    return gpu_outcome(switch, false, false);
                }
                continue;
            }
            if provider == source && observed == [pair[0].map(|_| mux), pair[1].map(|_| policy)] {
                return gpu_outcome(switch, true, true);
            }
        }
        gpu_outcome(switch, true, false)
    }
    fn switch(&self, requested: u8) -> bool {
        let Some(index) = MODES.iter().position(|v| *v == requested) else {
            return false;
        };
        if self.mask & (1 << index) == 0 || !allowed(requested, lenovo::online()) {
            return false;
        }
        if let Some(driver) = &self.energy {
            return driver.switch_mode(requested);
        }
        let Some(current) = self.read() else {
            return false;
        };
        if current == requested {
            return true;
        }
        self.wmi
            .exec_instance_method::<Zone, _, ()>(
                "SetSmartFanMode",
                &self.path,
                Data {
                    value: requested.into(),
                },
            )
            .is_ok()
    }
}
fn allowed(mode: u8, ac: Option<bool>) -> bool {
    matches!(mode, 1 | 2) || (matches!(mode, 3 | 255) && ac == Some(true))
}
// The MSI starts the service on installation. Keep only a summary in memory.
fn startup_check(com: COMLibrary) -> Option<String> {
    let model = lenovo::loq_model(&WMIConnection::new(com.into()).ok()?)?;
    let modes = Modes::new(com);
    let conn = WMIConnection::with_namespace_path(r"ROOT\WMI", com.into()).ok()?;
    let state =
        crate::firmware::Controls::new(&conn, modes.as_ref().is_some_and(|m| m.mask & 8 != 0))
            .map(|c| c.snapshot(false))
            .unwrap_or_default();
    let count = state.limits.iter().flatten().count();
    let services = (0..3)
        .filter(|i| crate::overlay::command(i * 3)[0] == 1)
        .count();
    let cpu = match crate::conflicts::scan() {
        Some(t) if !t.voltage_locked() => match crate::undervolt::request(255, 0, 0).offsets {
            [Some(_), Some(_)] => "core and cache",
            [Some(_), None] => "core",
            [None, Some(_)] => "cache",
            _ => "unavailable",
        },
        _ => "deferred",
    };
    let gpu = match state.platform.gpu_max {
        [Some(c), Some(m)] => format!("+{c} / +{m} MHz"),
        _ => "unavailable".into(),
    };
    let driver = crate::clocks::startup_limits()
        .map(|v| v.map_or("—".into(), |l| format!("+{}", l.ceiling)));
    let source = modes.as_ref().map_or("Unavailable", |m| m.source);
    Some(format!("{model}   ·   Modes: {source}   ·   {count} Custom controls   ·   {services} Lenovo services running\nGPU limits (core / memory)   ·   Lenovo {gpu}   ·   NVIDIA {} / {} MHz\nVoltage domains: {cpu}",driver[0],driver[1]))
}
fn serve(mut pipe: File) {
    use std::os::windows::io::AsRawHandle;
    let handle = pipe.as_raw_handle();
    let com = COMLibrary::new().ok();
    static KEY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    std::thread::spawn(|| {
        #[derive(serde::Deserialize)]
        struct Key {
            #[serde(rename = "PressTypeDataVal")]
            code: u32,
        }
        let Ok(com) = COMLibrary::new() else { return };
        let Ok(wmi) = WMIConnection::with_namespace_path(r"ROOT\WMI", com.into()) else {
            return;
        };
        let Ok(events) = wmi.raw_notification::<Key>("SELECT * FROM LENOVO_UTILITY_EVENT") else {
            return;
        };
        for event in events {
            let Ok(key) = event else { break };
            let code = match key.code {
                0x0041002A => 16,
                1..=127 => key.code as u8,
                _ => continue,
            };
            KEY.store(code, std::sync::atomic::Ordering::Relaxed);
        }
    });
    let startup = com.and_then(startup_check).unwrap_or_default();
    let mut last_write = None::<Instant>;
    loop {
        unsafe {
            if ConnectNamedPipe(handle, null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED {
                DisconnectNamedPipe(handle);
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        }
        if installed_client(handle) {
            KEY.store(0, std::sync::atomic::Ordering::Relaxed);
            let cpu = com.and_then(Lenovo::new);
            let modes = com.and_then(Modes::new);
            let controls = std::cell::OnceCell::new();
            let gpu_cache = std::cell::Cell::new(None::<(Instant, [Option<i32>; 2])>);
            let identified = com
                .and_then(|c| WMIConnection::new(c.into()).ok())
                .and_then(|conn| lenovo::loq_model(&conn))
                .is_some();
            let energy = std::cell::OnceCell::new();
            let platform_wmi = std::cell::OnceCell::new();
            let meters = com.map(crate::input::Sources::new).unwrap_or_default();
            let mut platform_meter = None;
            let mut unlock = false;
            let mut req = [0u8];
            while pipe.read_exact(&mut req).is_ok() {
                let cmd = req[0];
                if cmd == crate::uv_wire::COMMAND {
                    let mut bytes = [0u8; 9];
                    if pipe.read_exact(&mut bytes).is_err() {
                        break;
                    }
                    let value = i32::from_le_bytes(bytes[1..5].try_into().unwrap());
                    let baseline = i32::from_le_bytes(bytes[5..9].try_into().unwrap());
                    let state = if identified {
                        let ready =
                            last_write.is_none_or(|t| t.elapsed() >= Duration::from_millis(450));
                        if STOP.load(std::sync::atomic::Ordering::Acquire) {
                            break;
                        } else if matches!(bytes[0], crate::uv_wire::CHECK | crate::uv_wire::CANCEL)
                        {
                            crate::undervolt::trial_status(bytes[0])
                        } else if bytes[0] != 255
                            && crate::conflicts::scan().is_none_or(|t| t.voltage_locked())
                        {
                            crate::uv_wire::State {message:"Voltage write blocked. Close ThrottleStop, Intel XTU or MSI Afterburner and refresh. A process scan must succeed.".into(), ..Default::default()}
                        } else if bytes[0] == 255 || ready {
                            if bytes[0] != 255 {
                                last_write = Some(Instant::now());
                            }
                            crate::undervolt::dispatch(bytes[0], value, baseline)
                        } else {
                            crate::uv_wire::State {
                                message: "Wait briefly before another voltage change.".into(),
                                ..Default::default()
                            }
                        }
                    } else {
                        crate::uv_wire::State {
                            message: "Compatible Lenovo LOQ hardware not detected.".into(),
                            ..Default::default()
                        }
                    };
                    let Ok(data) = serde_json::to_vec(&state) else {
                        break;
                    };
                    if pipe
                        .write_all(&(data.len() as u32).to_le_bytes())
                        .and_then(|_| pipe.write_all(&data))
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                if cmd == 246 {
                    let [ac, mut platform] = meters.sample();
                    if platform == 0. && identified {
                        // Keep one read-only PSYS sampler per dashboard connection.
                        // No timer or polling thread runs while the dashboard is hidden.
                        platform = platform_meter
                            .get_or_insert_with(crate::undervolt::PlatformEnergy::open)
                            .as_mut()
                            .and_then(crate::undervolt::PlatformEnergy::watts)
                            .unwrap_or_default();
                    }
                    if pipe
                        .write_all(&ac.to_le_bytes())
                        .and_then(|_| pipe.write_all(&platform.to_le_bytes()))
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                if cmd == 247 {
                    let mut held = [0];
                    if pipe.read_exact(&mut held).is_err() {
                        break;
                    }
                    let ok = energy
                        .get_or_init(|| identified.then(crate::energy::Energy::open).flatten())
                        .as_ref()
                        .is_some_and(|d| match held[0] {
                            1 if !unlock && d.fn_lock() == Some(true) => {
                                unlock = d.set_lock(false);
                                unlock
                            }
                            0 if unlock => {
                                unlock = !(d.fn_lock() == Some(true) || d.set_lock(true));
                                !unlock
                            }
                            _ => true,
                        });
                    if pipe.write_all(&[ok as u8]).is_err() {
                        break;
                    }
                    continue;
                }
                if cmd == 250 {
                    let mut action = [0u8];
                    if pipe.read_exact(&mut action).is_err() {
                        break;
                    }
                    if pipe.write_all(&crate::overlay::command(action[0])).is_err() {
                        break;
                    }
                    continue;
                }
                if cmd == crate::tune_wire::CMD {
                    let mut payload = [0u8; 9];
                    if pipe.read_exact(&mut payload).is_err() {
                        break;
                    }
                    let index = payload[0];
                    let value = i32::from_le_bytes(payload[1..5].try_into().unwrap());
                    let baseline = i32::from_le_bytes(payload[5..9].try_into().unwrap());
                    let writable = || {
                        modes.as_ref().and_then(Modes::read) == Some(255)
                            && lenovo::online() == Some(true)
                    };
                    let mut state;
                    let control = controls
                        .get_or_init(|| {
                            if !identified {
                                return None;
                            }
                            let conn = platform_wmi
                                .get_or_init(|| {
                                    com.and_then(|c| {
                                        WMIConnection::with_namespace_path(r"ROOT\WMI", c.into())
                                            .ok()
                                    })
                                })
                                .as_ref()?;
                            crate::firmware::Controls::new(
                                conn,
                                modes.as_ref().is_some_and(|m| m.mask & 8 != 0),
                            )
                        })
                        .as_ref();
                    let graphics = || modes.as_ref().map_or([None; 2], |m| m.gpu_state(control).0);
                    let snapshot = || {
                        // Home needs fan speeds and occasional mode reads, not a full hardware scan.
                        if index == crate::tune_wire::FANS_ONLY {
                            let mut s = control.map(|c| c.fans()).unwrap_or_default();
                            let pair = match gpu_cache.get() {
                                Some((when, v)) if when.elapsed() < Duration::from_secs(5) => v,
                                _ => {
                                    let v = graphics();
                                    gpu_cache.set(Some((Instant::now(), v)));
                                    v
                                }
                            };
                            s.platform.controls[9..=10].copy_from_slice(&pair);
                            return s;
                        }
                        let driver = energy
                            .get_or_init(|| identified.then(crate::energy::Energy::open).flatten())
                            .as_ref();
                        let mut s = control.map(|c| c.snapshot(writable())).unwrap_or_default();
                        s.platform.startup.clone_from(&startup);
                        if let Some(c) = control {
                            if matches!(
                                index,
                                crate::tune_wire::CURVE_READ | crate::tune_wire::CURVE_WRITE
                            ) {
                                s.curve = c.curve();
                            }
                            c.extras(&mut s.platform);
                        }
                        if let Some(d) = driver {
                            d.snapshot(&mut s.platform);
                        }
                        // Always fetch fresh values before and after a user request.
                        let pair = graphics();
                        gpu_cache.set(Some((Instant::now(), pair)));
                        s.platform.controls[9..=10].copy_from_slice(&pair);
                        s
                    };
                    state = snapshot();
                    if index == crate::tune_wire::GPU_MODE {
                        let outcome = if last_write
                            .is_some_and(|t| t.elapsed() < Duration::from_millis(450))
                        {
                            GpuResult::Busy
                        } else {
                            last_write = Some(Instant::now());
                            modes.as_ref().map_or(GpuResult::Unavailable, |m| {
                                m.graphics(control, value, baseline)
                            })
                        };
                        state = snapshot();
                        state.platform.gpu_result = Some(outcome);
                        state.result =
                            Some(matches!(outcome, GpuResult::Applied | GpuResult::Restart));
                    } else if index == crate::tune_wire::CURVE_WRITE {
                        let mut outcome = 0;
                        if state.writable
                            && last_write.is_none_or(|t| t.elapsed() >= Duration::from_millis(450))
                        {
                            if let Some(c) = control {
                                outcome = c.apply_curve(value, baseline, writable);
                                last_write = Some(Instant::now());
                            }
                        }
                        state = snapshot();
                        state.curve_status = outcome;
                        state.result = Some(
                            outcome == 1
                                && state.writable
                                && state.curve.and_then(|v| crate::tune_wire::pack(v.levels))
                                    == Some(value),
                        );
                    } else if index != 255
                        && index != crate::tune_wire::FANS_ONLY
                        && index != crate::tune_wire::CURVE_READ
                    {
                        let driver = energy.get().and_then(Option::as_ref);
                        let ready =
                            last_write.is_none_or(|t| t.elapsed() >= Duration::from_millis(450));
                        let slot = index.checked_sub(crate::tune_wire::OFFSET).map(usize::from);
                        let ok = ready
                            && match slot {
                                Some(12 | 13)
                                    if identified
                                        && (value == 0 || lenovo::online() == Some(true)) =>
                                {
                                    let i = slot.unwrap() - 12;
                                    let fresh = platform_wmi
                                        .get()
                                        .and_then(Option::as_ref)
                                        .and_then(|conn| crate::firmware::gpu_bounds(conn)[i]);
                                    (value == 0 || fresh == state.platform.gpu_max[i])
                                        && crate::clocks::apply(
                                            i,
                                            baseline,
                                            value,
                                            state.platform.gpu_max[i],
                                        )
                                }
                                Some(i)
                                    if state.platform.controls.get(i) == Some(&Some(baseline)) =>
                                {
                                    match i {
                                        0..=3 => {
                                            driver.is_some_and(|d| d.set(&state.platform, i, value))
                                        }
                                        4..=8 => control.is_some_and(|c| c.switch(i - 4, value)),
                                        11 => {
                                            driver.is_some_and(|d| d.set(&state.platform, i, value))
                                        }
                                        _ => false,
                                    }
                                }
                                None => {
                                    writable()
                                        && control.is_some_and(|c| {
                                            c.set(index as usize, value, baseline, &state)
                                        })
                                }
                                _ => false,
                            };
                        last_write = Some(Instant::now());
                        state = snapshot();
                        state.result = Some(
                            ok && slot.map_or_else(
                                || {
                                    state.writable
                                        && state
                                            .limits
                                            .get(index as usize)
                                            .and_then(|l| *l)
                                            .is_some_and(|l| l.current == value)
                                },
                                |i| match i {
                                    12 | 13 => true,
                                    _ => state.platform.controls.get(i) == Some(&Some(value)),
                                },
                            ),
                        );
                    }
                    state.platform.modes = Some(modes.as_ref().map_or(0, |m| m.mask));
                    let Ok(bytes) = serde_json::to_vec(&state) else {
                        break;
                    };
                    if pipe
                        .write_all(&(bytes.len() as u32).to_le_bytes())
                        .and_then(|_| pipe.write_all(&bytes))
                        .is_err()
                    {
                        break;
                    }
                    continue;
                }
                let mut rejected = false;
                if cmd != 0 && cmd != TEMP_ONLY && cmd != lenovo::MODE_ONLY {
                    if !MODES.contains(&cmd) {
                        break;
                    }
                    if let Some(last) = last_write {
                        std::thread::sleep(
                            Duration::from_millis(120).saturating_sub(last.elapsed()),
                        );
                    }
                    last_write = Some(Instant::now());
                    rejected = !modes.as_ref().is_some_and(|m| m.switch(cmd));
                }
                let mode = if cmd == TEMP_ONLY {
                    0
                } else {
                    modes.as_ref().and_then(Modes::read).unwrap_or(0)
                };
                let temp = if cmd == lenovo::MODE_ONLY {
                    0
                } else {
                    cpu.as_ref()
                        .and_then(Lenovo::temperature)
                        .unwrap_or_default() as u8
                };
                let key = KEY.swap(0, std::sync::atomic::Ordering::Relaxed);
                if pipe
                    .write_all(&[temp, mode, (key << 1) | rejected as u8])
                    .is_err()
                {
                    break;
                }
            }
            crate::undervolt::cancel();
            if unlock {
                if let Some(Some(d)) = energy.get() {
                    d.set_lock(true);
                }
            }
        }
        unsafe {
            DisconnectNamedPipe(handle);
        }
    }
}
#[test]
fn only_supported_ac_modes() {
    for m in 0..=255 {
        assert_eq!(allowed(m, Some(true)), MODES.contains(&m));
        assert_eq!(allowed(m, Some(false)), matches!(m, 1 | 2));
        assert_eq!(allowed(m, None), matches!(m, 1 | 2));
    }
}
#[test]
fn thermal_mask_uses_advertised_presets() {
    assert_eq!(mode_mask(Some(7), true), 7);
    assert_eq!(mode_mask(Some(0x10007), false), 15);
    assert_eq!(mode_mask(Some(3), true), 3);
    assert_eq!(mode_mask(None, false), 7);
}
#[test]
fn gpu_switch_does_not_confuse_delayed_mux_with_failed_policy() {
    use GpuResult::*;
    assert_eq!(gpu_outcome(true, true, false), VerifyAfterRestart);
    assert_eq!(gpu_outcome(true, false, false), FinishAfterRestart);
    assert_eq!(gpu_outcome(true, true, true), Restart);
    assert_eq!(gpu_outcome(false, true, true), Applied);
    assert_eq!(gpu_outcome(false, false, false), Rejected);
    assert_eq!(gpu_outcome(false, true, false), NotConfirmed);
}
