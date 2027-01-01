//! NVML v1 P0 clock offsets. Never change voltage, power limits or clock locks.
use libloading::os::windows::Library;
type Device = *mut std::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Offset {
    version: u32,
    domain: u32,
    pstate: u32,
    mhz: i32,
    min: i32,
    max: i32,
}
type Query = unsafe extern "C" fn(Device, *mut Offset) -> i32;
type Read = unsafe extern "C" fn(Device, *mut i32) -> i32;
type Range = unsafe extern "C" fn(Device, *mut i32, *mut i32) -> i32;
type Write = unsafe extern "C" fn(Device, i32) -> i32;
#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct Limits {
    pub current: i32,
    pub ceiling: i32,
}
unsafe fn single(lib: &Library) -> bool {
    let mut n = 0;
    lib.get::<unsafe extern "C" fn(*mut u32) -> i32>(b"nvmlDeviceGetCount_v2\0")
        .is_ok_and(|f| f(&mut n) == 0 && n == 1)
}
unsafe fn read(lib: &Library, dev: Device, i: usize) -> Option<(Offset, bool)> {
    let mut info = Offset {
        version: (1 << 24) | std::mem::size_of::<Offset>() as u32,
        domain: match i {
            0 => 0,
            1 => 2,
            _ => return None,
        },
        ..Offset::default()
    };
    let modern = lib
        .get::<Query>(b"nvmlDeviceGetClockOffsets\0")
        .is_ok_and(|f| f(dev, &mut info) == 0)
        && lib.get::<Query>(b"nvmlDeviceSetClockOffsets\0").is_ok();
    if !modern {
        let get = lib
            .get::<Read>(if i == 0 {
                b"nvmlDeviceGetGpcClkVfOffset\0"
            } else {
                b"nvmlDeviceGetMemClkVfOffset\0"
            })
            .ok()?;
        let bounds = lib
            .get::<Range>(if i == 0 {
                b"nvmlDeviceGetGpcClkMinMaxVfOffset\0"
            } else {
                b"nvmlDeviceGetMemClkMinMaxVfOffset\0"
            })
            .ok()?;
        lib.get::<Write>(legacy_set(i)).ok()?;
        if get(dev, &mut info.mhz) != 0 || bounds(dev, &mut info.min, &mut info.max) != 0 {
            return None;
        }
    }
    (info.min <= 0 && info.max > 0 && (info.min..=info.max).contains(&info.mhz))
        .then_some((info, modern))
}
fn legacy_set(i: usize) -> &'static [u8] {
    if i == 0 {
        b"nvmlDeviceSetGpcClkVfOffset\0"
    } else {
        b"nvmlDeviceSetMemClkVfOffset\0"
    }
}
pub fn limit(i: usize, driver: i32, firmware: Option<i32>) -> i32 {
    let cap = match (i, firmware) {
        (0, Some(v)) => v.min(200),
        (1, Some(v)) => v.min(400),
        (0, None) => 100,
        (1, None) => 200,
        _ => 0,
    };
    driver.min(cap).max(0)
}
#[test]
fn offset_bounds() {
    assert_eq!(limit(0, 300, Some(150)), 150);
    assert_eq!(limit(1, 900, Some(200)), 200);
    assert_eq!(limit(0, 80, Some(150)), 80);
    assert_eq!(limit(1, 900, None), 200);
    assert_eq!(limit(1, 900, Some(9999)), 400);
}
#[allow(dead_code)]
pub unsafe fn inspect(lib: &Library, dev: Device) -> [Option<Limits>; 2] {
    if !single(lib) {
        return [None; 2];
    }
    [0, 1].map(|i| {
        read(lib, dev, i).map(|(v, _)| Limits {
            current: v.mhz,
            ceiling: v.max,
        })
    })
}
#[allow(dead_code)]
fn with_device<R: Default>(f: impl FnOnce(&Library, Device) -> R) -> R {
    unsafe {
        let Ok(lib) = Library::load_with_flags(
            "nvml.dll",
            windows_sys::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_SYSTEM32,
        ) else {
            return R::default();
        };
        type Call = unsafe extern "C" fn() -> i32;
        let Ok(end) = lib.get::<Call>(b"nvmlShutdown\0") else {
            return R::default();
        };
        if !lib.get::<Call>(b"nvmlInit_v2\0").is_ok_and(|f| f() == 0) {
            return R::default();
        }
        let result = (|| {
            let mut dev = std::ptr::null_mut();
            if !single(&lib)
                || !lib
                    .get::<unsafe extern "C" fn(u32, *mut Device) -> i32>(
                        b"nvmlDeviceGetHandleByIndex_v2\0",
                    )
                    .is_ok_and(|f| f(0, &mut dev) == 0)
                || dev.is_null()
            {
                return R::default();
            }
            f(&lib, dev)
        })();
        end();
        result
    }
}

#[allow(dead_code)]
pub fn startup_limits() -> [Option<Limits>; 2] {
    with_device(|lib, dev| unsafe { inspect(lib, dev) })
}
#[allow(dead_code)]
pub fn apply(i: usize, baseline: i32, value: i32, firmware: Option<i32>) -> bool {
    if i > 1 || value < 0 || value > limit(i, i32::MAX, firmware) {
        return false;
    }
    with_device(|lib, dev| unsafe {
        let Some((info, modern)) = read(lib, dev, i) else {
            return false;
        };
        if baseline != info.mhz || value > limit(i, info.max, firmware) {
            return false;
        }
        let set = |v| {
            if modern {
                let mut next = Offset { mhz: v, ..info };
                lib.get::<Query>(b"nvmlDeviceSetClockOffsets\0")
                    .is_ok_and(|f| f(dev, &mut next) == 0)
            } else {
                lib.get::<Write>(legacy_set(i))
                    .is_ok_and(|f| f(dev, v) == 0)
            }
        };
        if !set(value) {
            return false;
        }
        if read(lib, dev, i).is_some_and(|(v, _)| v.mhz == value) {
            return true;
        }
        let _ = set(baseline);
        false
    })
}
