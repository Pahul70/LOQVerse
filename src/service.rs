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
struct Modes(WMIConnection, String, bool);
impl Modes {
    fn new(com: COMLibrary) -> Option<Self> {
        let model = lenovo::loq_model(&WMIConnection::new(com.into()).ok()?)?;
        let wmi = WMIConnection::with_namespace_path(r"ROOT\WMI", com.into()).ok()?;
        let zone = wmi
            .raw_query::<Zone>("SELECT * FROM LENOVO_GAMEZONE_DATA")
            .ok()?
            .into_iter()
            .next()?;
        let support = wmi
            .exec_instance_method::<Zone, _, Data>("IsSupportSmartFan", &zone.path, ())
            .ok();
        if support.is_some_and(|s| s.value <= 0) && model != "15IRX9" {
            return None;
        }
        let custom = model == "15IRX9"
            || wmi
                .raw_query::<std::collections::HashMap<String, wmi::Variant>>(format!(
                    "SELECT IDs FROM LENOVO_CAPABILITY_DATA_01 WHERE IDs={}",
                    crate::tune_wire::IDS[0]
                ))
                .is_ok_and(|r| !r.is_empty());
        let modes = Self(wmi, zone.path, custom);
        modes.read()?;
        Some(modes)
    }
    fn read(&self) -> Option<u8> {
        let raw = self
            .0
            .exec_instance_method::<Zone, _, Data>("GetSmartFanMode", &self.1, ())
            .ok()?
            .value;
        u8::try_from(raw).ok().filter(|v| MODES.contains(v))
    }
    fn graphics(
        &self,
        control: Option<&crate::firmware::Controls>,
        p: &crate::tune_wire::Platform,
        target: i32,
        old: i32,
    ) -> bool {
        if p.graphics() != Some(old)
            || !matches!(target, 0..=3)
            || target == old
            || lenovo::online() != Some(true)
        {
            return false;
        }
        let mux = |value| {
            self.0
                .exec_instance_method::<Zone, _, ()>("SetGSyncStatus", &self.1, Data { value })
                .is_ok()
                && self
                    .0
                    .exec_instance_method::<Zone, _, Data>("GetGSyncStatus", &self.1, ())
                    .is_ok_and(|d| d.value == value)
        };
        let policy = |mode| {
            if let Some(c) = control.filter(|c| c.policy().is_some()) {
                return c.set_policy(mode);
            }
            self.0
                .exec_instance_method::<Zone, _, ()>("SetIGPUModeStatus", &self.1, Igpu { mode })
                .is_ok()
                && self
                    .0
                    .exec_instance_method::<Zone, _, Data>("GetIGPUModeStatus", &self.1, ())
                    .is_ok_and(|d| d.value == mode)
        };
        let previous = p.controls[10].unwrap_or(0);
        if matches!(target, 1 | 2) && p.controls[10].is_none() {
            return false;
        }
        if target == 3 {
            if previous != 0 && !policy(0) {
                return false;
            }
            if mux(1) {
                return true;
            }
            if previous != 0 {
                policy(previous);
            }
            return false;
        }
        if old == 3 && !mux(0) {
            return false;
        }
        if previous == target || policy(target) {
            return true;
        }
        if old == 3 {
            mux(1);
        }
        false
    }
    fn switch(&self, requested: u8) -> bool {
        if (requested == 255 && !self.2) || !allowed(requested, lenovo::online()) {
            return false;
        }
        let Some(current) = self.read() else {
            return false;
        };
        if current == requested {
            return true;
        }
        self.0
            .exec_instance_method::<Zone, _, ()>(
                "SetSmartFanMode",
                &self.1,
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
            let identified = com
                .and_then(|c| WMIConnection::new(c.into()).ok())
                .and_then(|conn| lenovo::loq_model(&conn))
                .is_some();
            let energy = std::cell::OnceCell::new();
            let platform_wmi = std::cell::OnceCell::new();
            let meters = com.map(crate::input::Sources::new).unwrap_or_default();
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
                        if bytes[0] == 255 || ready {
                            if bytes[0] != 255 {
                                last_write = Some(Instant::now());
                            }
                            crate::undervolt::request(bytes[0], value, baseline)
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
                    let [ac, platform] = meters.sample();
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
                                modes.as_ref().is_some_and(|m| m.2),
                            )
                        })
                        .as_ref();
                    let snapshot = || {
                        if index == crate::tune_wire::FANS_ONLY {
                            return control.map(|c| c.fans()).unwrap_or_default();
                        }
                        let driver = energy
                            .get_or_init(|| identified.then(crate::energy::Energy::open).flatten())
                            .as_ref();
                        let mut s = control.map(|c| c.snapshot(writable())).unwrap_or_default();
                        if let Some(c) = control {
                            c.extras(&mut s.platform);
                        }
                        if let Some(d) = driver {
                            d.snapshot(&mut s.platform);
                        }
                        if let Some(m) = &modes {
                            let get = |name: &str| {
                                m.0.exec_instance_method::<Zone, _, Data>(name, &m.1, ())
                                    .ok()
                                    .map(|r| r.value)
                            };
                            s.platform.controls[10] = control.and_then(|c| c.policy());
                            if s.platform.controls[10].is_none()
                                && get("IsSupportIGPUMode") == Some(1)
                            {
                                s.platform.controls[10] =
                                    get("GetIGPUModeStatus").filter(|n| (0..=2).contains(n));
                            }
                            if get("IsSupportGSync") == Some(1) {
                                s.platform.controls[9] =
                                    get("GetGSyncStatus").filter(|x| matches!(x, 0 | 1));
                            }
                        }
                        s
                    };
                    state = snapshot();
                    if index != 255 && index != crate::tune_wire::FANS_ONLY {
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
                                    crate::clocks::apply(slot.unwrap() - 12, baseline, value)
                                }
                                Some(14) => modes.as_ref().is_some_and(|m| {
                                    m.graphics(control, &state.platform, value, baseline)
                                }),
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
                            ok && slot.is_none_or(|i| match i {
                                12 | 13 => true,
                                14 => state.platform.graphics() == Some(value),
                                _ => state.platform.controls.get(i) == Some(&Some(value)),
                            }),
                        );
                    }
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
