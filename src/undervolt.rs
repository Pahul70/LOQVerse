//! Bounded Intel voltage offsets through the officially signed PawnIO IntelMSR module.
use crate::uv_wire::{self, State, DOMAINS};
use libloading::os::windows::Library;
use std::{
    ffi::c_void,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadAffinityMask};
type Handle = *mut c_void;
type Execute = unsafe extern "system" fn(
    Handle,
    *const u8,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type Close = unsafe extern "system" fn(Handle) -> i32;
struct Pawn {
    _lib: Library,
    handle: Handle,
    execute: Execute,
    close: Close,
}
impl Drop for Pawn {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.handle);
        }
    }
}
impl Pawn {
    fn open() -> Result<Self, &'static str> {
        let root = std::env::var_os("ProgramFiles").ok_or("PawnIO install location unavailable")?;
        let path = std::path::PathBuf::from(root).join("PawnIO/PawnIOLib.dll");
        if !path.is_file() {
            return Err("Install the official PawnIO driver, then refresh.");
        }
        unsafe {
            let lib = Library::load_with_flags(path, 0x100 | 0x800)
                .map_err(|_| "PawnIO library unavailable")?;
            let open = *lib
                .get::<unsafe extern "system" fn(*mut Handle) -> i32>(b"pawnio_open\0")
                .map_err(|_| "PawnIO version unsupported")?;
            let load = *lib
                .get::<unsafe extern "system" fn(Handle, *const u8, usize) -> i32>(b"pawnio_load\0")
                .map_err(|_| "PawnIO version unsupported")?;
            let close = *lib
                .get::<Close>(b"pawnio_close\0")
                .map_err(|_| "PawnIO version unsupported")?;
            let execute = *lib
                .get::<Execute>(b"pawnio_execute\0")
                .map_err(|_| "PawnIO version unsupported")?;
            let mut handle = null_mut();
            if open(&mut handle) < 0 || handle.is_null() {
                return Err("PawnIO driver unavailable or access denied");
            }
            let pawn = Self {
                _lib: lib,
                handle,
                execute,
                close,
            };
            let blob = include_bytes!("../third_party/pawnio/IntelMSR.bin");
            if load(handle, blob.as_ptr(), blob.len()) < 0 {
                return Err("Signed Intel module rejected. Update the official PawnIO driver.");
            }
            Ok(pawn)
        }
    }
    fn read(&self) -> Result<u64, &'static str> {
        self.read_register(0x150)
    }
    fn read_register(&self, register: u64) -> Result<u64, &'static str> {
        let (mut out, mut n) = (0, 0);
        let input = [register];
        let code = unsafe {
            (self.execute)(
                self.handle,
                b"ioctl_read_msr\0".as_ptr(),
                input.as_ptr(),
                1,
                &mut out,
                1,
                &mut n,
            )
        };
        if code < 0 || n != 1 {
            Err("CPU register access blocked or unsupported")
        } else {
            Ok(out)
        }
    }
    fn write(&self, value: u64) -> Result<(), &'static str> {
        let input = [0x150u64, value];
        let mut n = 0;
        if unsafe {
            (self.execute)(
                self.handle,
                b"ioctl_write_msr\0".as_ptr(),
                input.as_ptr(),
                2,
                null_mut(),
                0,
                &mut n,
            )
        } < 0
        {
            Err("CPU mailbox access blocked or unsupported")
        } else {
            Ok(())
        }
    }
    fn ready(&self) -> Result<u64, &'static str> {
        let start = Instant::now();
        loop {
            let v = self.read()?;
            if v & (1 << 63) == 0 {
                return Ok(v);
            }
            if start.elapsed() >= Duration::from_millis(20) {
                return Err("CPU mailbox busy. Close other tuning utilities and refresh.");
            }
            std::thread::yield_now();
        }
    }
    fn command(&self, code: u8, domain: u8, data: u32) -> Result<u32, &'static str> {
        self.ready()?;
        self.write((1u64 << 63) | ((domain as u64) << 40) | ((code as u64) << 32) | data as u64)?;
        let answer = self.ready()?;
        if (answer >> 32) & 255 != 0 {
            return Err("Firmware rejected voltage access. Controls hidden.");
        }
        // Domain bits must agree with the response. Do not trust another utility's reply.
        if (answer >> 40) & 255 != domain as u64 {
            return Err("Another tuning utility is using the mailbox.");
        }
        Ok(answer as u32)
    }
    fn voltage(&self, domain: u8) -> Result<u32, &'static str> {
        let cap = self.command(1, domain, 0)?;
        if cap & (1 << 10) == 0 {
            return Err("Firmware does not advertise voltage offset control.");
        }
        self.command(0x10, domain, 0)
    }
}
fn compatible() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        let vendor = std::arch::x86_64::__cpuid(0);
        if (vendor.ebx, vendor.edx, vendor.ecx) != (0x756e6547, 0x49656e69, 0x6c65746e) {
            return false;
        }
        let id = std::arch::x86_64::__cpuid(1).eax;
        let family = (id >> 8) & 15;
        let model = ((id >> 12) & 0xf0) | ((id >> 4) & 15);
        family == 6
            && matches!(
                model,
                0x3c | 0x3f
                    | 0x45
                    | 0x46
                    | 0x3d
                    | 0x47
                    | 0x4f
                    | 0x56
                    | 0x4e
                    | 0x5e
                    | 0x8e
                    | 0x9e
                    | 0x66
                    | 0x7e
                    | 0xa5
                    | 0xa6
                    | 0x8c
                    | 0x8d
                    | 0xa7
                    | 0x97
                    | 0x9a
                    | 0xb7
                    | 0xba
                    | 0xbf
            )
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}
// Read-only Intel RAPL platform energy. This path never opens the voltage mailbox.
pub(crate) struct PlatformEnergy {
    driver: Pawn,
    energy_bits: u32,
    last: Option<(u32, Instant)>,
}
impl PlatformEnergy {
    pub fn open() -> Option<Self> {
        if !compatible() {
            return None;
        }
        let driver = Pawn::open().ok()?;
        let energy_bits = ((driver.read_register(0x606).ok()? >> 8) & 31) as u32;
        if !(10..=20).contains(&energy_bits) {
            return None;
        }
        Some(Self {
            driver,
            energy_bits,
            last: None,
        })
    }
    pub fn watts(&mut self) -> Option<f32> {
        let previous = self.last.take();
        let ticks = self.driver.read_register(0x64d).ok()? as u32;
        if ticks == 0 || ticks == u32::MAX {
            return None;
        }
        let now = Instant::now();
        self.last = Some((ticks, now));
        let (old, at) = previous?;
        platform_watts(old, ticks, self.energy_bits, now.duration_since(at))
    }
}
fn platform_watts(old: u32, new: u32, bits: u32, dt: Duration) -> Option<f32> {
    let seconds = dt.as_secs_f64();
    if !(0.1..=10.).contains(&seconds) {
        return None;
    }
    let w = (new.wrapping_sub(old) as f64 / (1u32 << bits) as f64 / seconds) as f32;
    (0.5..=500.).contains(&w).then_some(w)
}
#[test]
fn platform_meter_wrap_and_pause() {
    let second = Duration::from_secs(1);
    assert_eq!(platform_watts(u32::MAX - 8191, 8192, 14, second), Some(1.));
    assert_eq!(platform_watts(1, 1, 14, second), None);
    assert_eq!(platform_watts(10000, 1, 14, second), None);
    assert_eq!(platform_watts(1, 2000000, 14, second * 18), None);
}
#[test]
#[ignore = "reads platform energy on Intel hardware with PawnIO installed"]
fn local_platform_energy() {
    let mut meter = PlatformEnergy::open().expect("Intel platform energy unavailable");
    assert_eq!(meter.watts(), None);
    let mut active = false;
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(500));
        if let Some(w) = meter.watts() {
            println!("Platform power {w:.1} W");
            active = true;
        }
    }
    assert!(active, "No change in platform energy");
}
struct Affinity(usize);
impl Drop for Affinity {
    fn drop(&mut self) {
        unsafe {
            SetThreadAffinityMask(GetCurrentThread(), self.0);
        }
    }
}
pub fn request(domain: u8, mv: i32, baseline: i32) -> State {
    change(domain, mv, baseline, false)
}
fn change(domain: u8, mv: i32, baseline: i32, restoring: bool) -> State {
    if domain != 255 && (!DOMAINS.contains(&domain) || uv_wire::units(mv).is_none()) {
        return State {
            message: "Invalid voltage request".into(),
            ..Default::default()
        };
    }
    if !compatible() {
        return State {
            message: "Voltage offsets unsupported on this CPU.".into(),
            ..Default::default()
        };
    }
    let old = unsafe { SetThreadAffinityMask(GetCurrentThread(), 1) };
    if old == 0 {
        return State {
            message: "Cannot pin the CPU mailbox transaction.".into(),
            ..Default::default()
        };
    }
    let _affinity = Affinity(old);
    let pawn = match Pawn::open() {
        Ok(v) => v,
        Err(e) => {
            return State {
                message: e.into(),
                ..Default::default()
            }
        }
    };
    let mut state = State::default();
    let mut raw = [None; 2];
    for (i, d) in DOMAINS.into_iter().enumerate() {
        match pawn.voltage(d) {
            Ok(v) => {
                raw[i] = Some(v);
                state.offsets[i] = Some(uv_wire::decode(v));
            }
            Err(e) => {
                state.message = e.into();
            }
        }
    }
    if domain == 255 {
        if state.offsets.iter().any(Option::is_some) {
            state.message =
                "Voltage mailbox available. Apply requires confirmation and readback.".into();
        }
        return state;
    }
    let Some(index) = DOMAINS.iter().position(|d| *d == domain) else {
        state.message = "Unsupported voltage domain".into();
        return state;
    };
    let Some(target) = uv_wire::units(mv) else {
        state.message = "Offset outside the allowed -80 to 0 mV range".into();
        return state;
    };
    let Some(previous) = raw[index] else {
        return state;
    };
    if state.offsets[index] != Some(baseline) {
        state.message = "Offset changed elsewhere. Refresh before applying.".into();
        return state;
    }
    if target != 0 && !(restoring && target > baseline) && crate::lenovo::online() != Some(true) {
        state.message = "Connect AC power before applying an undervolt.".into();
        return state;
    }
    let desired = uv_wire::replace(previous, target);
    if restoring {
        // Never reapply a potentially unstable trial if rollback readback fails.
        state.offsets[index] = if pawn.command(0x11, domain, desired).is_ok()
            && pawn.voltage(domain).ok() == Some(desired)
        {
            Some(target)
        } else {
            None
        };
        return state;
    }
    match uv_wire::commit(previous, desired, |code, data| {
        pawn.command(code, domain, data).ok()
    }) {
        uv_wire::Commit::Applied => {
            state.offsets[index] = Some(target);
            state.message="Voltage offset accepted and read back. Stability is not verified. Reset to 0 if unstable.".into();
        }
        uv_wire::Commit::Rejected { restored } => {
            state.offsets[index] = None;
            state.message=if restored {"Voltage change rejected or ignored; previous value restored. This control is hidden until Refresh."}else{"Voltage change failed. Restoration unconfirmed. Restart Windows and check CPU tuning settings."}.into();
        }
    }
    state
}
#[test]
#[ignore = "queries the Intel mailbox through installed PawnIO; does not change voltage"]
fn local_voltage_support() {
    let result = request(255, 0, 0);
    let report = format!(
        "Voltage offsets (1/1024 V units): {:?}; {}",
        result.offsets, result.message
    );
    std::fs::write(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/voltage-capabilities.txt"),
        report,
    )
    .unwrap();
    println!(
        "Voltage offsets (1/1024 V units): {:?}; {}",
        result.offsets, result.message
    );
}

use std::sync::Mutex;

struct Trial {
    domain: u8,
    original_mv: i32,
    target: i32,
    start: Instant,
}
#[derive(Default)]
struct Monitor {
    active: Option<Trial>,
    last: State,
}
static MONITOR: std::sync::LazyLock<Mutex<Monitor>> = std::sync::LazyLock::new(Default::default);

fn restore(m: &mut Monitor, reason: &str) {
    let Some(t) = m.active.take() else { return };
    // A different offset means ownership changed. The mailbox baseline check must still pass.
    let mut result = change(t.domain, t.original_mv, t.target, true);
    let i = usize::from(t.domain == 2);
    let verified = result.offsets[i] == uv_wire::units(t.original_mv);
    result.message = if verified {
        format!("{reason}. Previous offset verified.")
    } else {
        format!("{reason}. Rollback unconfirmed. Restart Windows and check offsets.")
    };
    m.last = result;
}
pub fn cancel() {
    restore(&mut MONITOR.lock().unwrap(), "Trial stopped");
}
pub fn trial_status(cmd: u8) -> State {
    let mut m = MONITOR.lock().unwrap();
    if cmd == uv_wire::CANCEL {
        restore(&mut m, "Trial cancelled");
    }
    let mut state = m.last.clone();
    if let Some(t) = &m.active {
        state.testing = true;
        state.message = format!(
            "Testing CPU · {} s remaining",
            30u64.saturating_sub(t.start.elapsed().as_secs())
        );
    }
    state
}
fn compute() -> bool {
    let mut n = std::hint::black_box(1u32);
    for _ in 0..65536 {
        n = std::hint::black_box(n.wrapping_mul(1664525).wrapping_add(1013904223));
    }
    n == 946405377
}
fn run_trial(start: Instant) {
    // No mailbox locks during compute. One worker exists only during the trial.
    loop {
        let ok = compute();
        let mut m = MONITOR.lock().unwrap();
        if m.active.as_ref().map(|t| t.start) != Some(start) {
            break;
        }
        if !ok {
            restore(&mut m, "Calculation failed");
            break;
        }
        if start.elapsed() >= Duration::from_secs(30) {
            restore(&mut m, "Short check complete, stability is not guaranteed");
            break;
        }
        drop(m);
        std::thread::yield_now();
    }
}
fn monitor_trial(start: Instant) {
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let mut m = MONITOR.lock().unwrap();
        if m.active.as_ref().map(|t| t.start) != Some(start) {
            break;
        }
        if start.elapsed() >= Duration::from_secs(32)
            || crate::lenovo::online() != Some(true)
            || crate::conflicts::scan().is_none_or(|v| v.voltage_locked())
        {
            restore(&mut m, "Trial interrupted or timed out");
            break;
        }
    }
}
fn previous_mv(baseline: i32, target: i32) -> Option<i32> {
    let mv = (baseline as f64 / 1.024).round() as i32;
    (uv_wire::units(mv) == Some(baseline) && baseline > target).then_some(mv)
}
pub fn dispatch(cmd: u8, mv: i32, baseline: i32) -> State {
    let mut m = MONITOR.lock().unwrap();
    if crate::service::stopping() {
        return State::default();
    }
    if m.active.is_some() {
        return m.last.clone();
    }
    let Some(domain) = cmd
        .checked_sub(uv_wire::TEST)
        .filter(|d| DOMAINS.contains(d))
    else {
        return request(cmd, mv, baseline);
    };
    let Some((target, original_mv)) =
        uv_wire::units(mv).and_then(|target| Some((target, previous_mv(baseline, target)?)))
    else {
        return State {
            message: "Test requires a lower offset and a restorable starting value.".into(),
            ..Default::default()
        };
    };
    let mut state = request(domain, mv, baseline);
    if state.offsets[usize::from(domain == 2)] != Some(target) {
        return state;
    }
    let start = Instant::now();
    state.testing = true;
    state.message = "Short CPU check running. Automatic rollback armed.".into();
    m.active = Some(Trial {
        domain,
        original_mv,
        target,
        start,
    });
    m.last = state;
    if std::thread::Builder::new()
        .spawn(move || monitor_trial(start))
        .is_err()
        || std::thread::Builder::new()
            .spawn(move || run_trial(start))
            .is_err()
    {
        restore(&mut m, "Could not start test");
    }
    m.last.clone()
}
#[test]
fn trial_only_starts_from_recoverable_offsets() {
    assert!(compute());
    assert_eq!(previous_mv(0, -5), Some(0));
    assert_eq!(previous_mv(-51, -61), Some(-50));
    assert_eq!(previous_mv(-51, -41), None);
    assert_eq!(previous_mv(1, -5), None);
    assert_eq!(previous_mv(-21, -30), None);
}
