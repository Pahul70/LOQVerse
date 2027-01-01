use std::{
    fs,
    path::PathBuf,
    ptr::null,
    thread,
    time::{Duration, Instant},
};
use windows_sys::{core::w, Win32::System::Services::*};

// 0 unavailable, 1 enabled, 2 disabled. Result 0 query, 1 changed, 2 failed.
pub fn command(action: u8) -> [u8; 2] {
    let target = action / 3;
    let action = action % 3;
    if target > 2 {
        return [0, 2];
    }
    unsafe {
        let manager = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return [0, 2];
        }
        let access = SERVICE_QUERY_CONFIG
            | SERVICE_QUERY_STATUS
            | if action == 1 {
                SERVICE_CHANGE_CONFIG | SERVICE_STOP
            } else if action == 2 {
                SERVICE_CHANGE_CONFIG | SERVICE_START
            } else {
                0
            };
        let service = OpenServiceW(
            manager,
            match target {
                1 => w!("LenovoVantageService"),
                2 => w!("ImControllerService"),
                _ => w!("LenovoFnAndFunctionKeys"),
            },
            access,
        );
        CloseServiceHandle(manager);
        if service.is_null() {
            return [0, if action == 0 { 0 } else { 2 }];
        }
        let result = command_open(service, action, target);
        CloseServiceHandle(service);
        result
    }
}
fn marker(target: u8) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(match target {
        1 => "vantage-disabled.marker",
        2 => "controller-disabled.marker",
        _ => "lenovo-hotkeys-disabled.marker",
    }))
}
pub fn restore_if_owned() {
    for target in [2, 1, 0] {
        if marker(target).is_some_and(|p| p.exists()) {
            command(3 * target + 2);
        }
    }
}
unsafe fn start_type(service: SC_HANDLE) -> Option<u32> {
    let mut needed = 0;
    QueryServiceConfigW(service, std::ptr::null_mut(), 0, &mut needed);
    if needed == 0 || needed > 4096 {
        return None;
    }
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    let config = buffer.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
    (QueryServiceConfigW(service, config, needed, &mut needed) != 0).then(|| (*config).dwStartType)
}
unsafe fn change_start(service: SC_HANDLE, start_type: u32) -> bool {
    ChangeServiceConfigW(
        service,
        SERVICE_NO_CHANGE,
        start_type,
        SERVICE_NO_CHANGE,
        null(),
        null(),
        std::ptr::null_mut(),
        null(),
        null(),
        null(),
        null(),
    ) != 0
}
unsafe fn running(service: SC_HANDLE) -> Option<bool> {
    let mut status = std::mem::zeroed();
    (QueryServiceStatus(service, &mut status) != 0)
        .then_some(status.dwCurrentState == SERVICE_RUNNING)
}
unsafe fn command_open(service: SC_HANDLE, action: u8, target: u8) -> [u8; 2] {
    let Some(start) = start_type(service) else {
        return [0, 2];
    };
    let state = if start == SERVICE_DISABLED {
        2
    } else if start == SERVICE_AUTO_START || start == SERVICE_DEMAND_START {
        1
    } else {
        0
    };
    if action == 0 {
        return [
            if state == 2 && !marker(target).is_some_and(|p| p.exists()) {
                3
            } else if state == 1 {
                match running(service) {
                    Some(true) => 1,
                    Some(false) => 4,
                    None => 0,
                }
            } else {
                state
            },
            0,
        ];
    }
    if state == 0 {
        return [0, 2];
    }
    if action == 1 {
        if state == 2 {
            return [2, 1];
        }
        let Some(marker) = marker(target) else {
            return [1, 2];
        };
        let Some(active) = running(service) else {
            return [1, 2];
        };
        if fs::write(&marker, [start as u8, active as u8]).is_err() {
            return [1, 2];
        }
        if !change_start(service, SERVICE_DISABLED) {
            fs::remove_file(marker).ok();
            return [1, 2];
        }
        if running(service) == Some(true) {
            let mut status = std::mem::zeroed();
            ControlService(service, SERVICE_CONTROL_STOP, &mut status);
            let deadline = Instant::now() + Duration::from_secs(5);
            while running(service) == Some(true) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(100));
            }
        }
        if running(service) == Some(true) {
            if change_start(service, start) {
                fs::remove_file(marker).ok();
            }
            return [1, 2];
        }
        return [2, 1];
    }
    if state == 1 {
        if let Some(path) = marker(target) {
            fs::remove_file(path).ok();
        }
        return [1, 1];
    }
    let Some(marker) = marker(target).filter(|path| path.exists()) else {
        return [2, 2];
    };
    let saved = fs::read(&marker).unwrap_or_default();
    let (start, active) = match saved.as_slice() {
        [b'1'] if target == 0 => (SERVICE_AUTO_START, true),
        [2 | 3, 0 | 1] => (saved[0] as u32, saved[1] == 1),
        _ => return [2, 2],
    };
    if !change_start(service, start) {
        return [2, 2];
    }
    if !active {
        fs::remove_file(marker).ok();
        return [1, 1];
    }
    if running(service) == Some(false) {
        StartServiceW(service, 0, null());
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while running(service) == Some(false) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(100));
    }
    if running(service) == Some(true) {
        fs::remove_file(marker).ok();
        [1, 1]
    } else {
        [1, 2]
    }
}
