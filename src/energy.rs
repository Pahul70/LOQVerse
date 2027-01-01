//! Lenovo's existing EnergyDrv interface. See THIRD_PARTY.md for protocol references.
use crate::tune_wire::Platform;
use std::{
    fs::{File, OpenOptions},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
};
use windows_sys::Win32::System::IO::DeviceIoControl;
const CHARGE: u32 = 0x831020F8;
const NIGHT: u32 = 0x83102150;
const USB: u32 = 0x831020E8;
const LIGHT: u32 = 0x83102144;
pub struct Energy(File);
impl Energy {
    pub fn open() -> Option<Self> {
        Some(Self(
            OpenOptions::new()
                .access_mode(3)
                .share_mode(3)
                .open(r"\\.\EnergyDrv")
                .ok()?,
        ))
    }
    fn call(&self, code: u32, value: u32, out: &mut [u8]) -> Option<usize> {
        let mut n = 0;
        let ok = unsafe {
            DeviceIoControl(
                self.0.as_raw_handle(),
                code,
                (&value as *const u32).cast(),
                4,
                out.as_mut_ptr().cast(),
                out.len() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(n as usize)
    }
    fn read(&self, code: u32, value: u32) -> Option<u32> {
        let mut out = [0u8; 4];
        if self.call(code, value, &mut out)? != 4 {
            return None;
        }
        let result = u32::from_le_bytes(out);
        (result != u32::MAX).then_some(result)
    }
    pub fn fn_lock(&self) -> Option<bool> {
        self.read(USB, 2).map(|n| n & 1024 != 0)
    }
    pub fn set_lock(&self, on: bool) -> bool {
        self.call(USB, if on { 14 } else { 15 }, &mut [0; 4])
            .is_some()
            && self.fn_lock() == Some(on)
    }
    pub fn snapshot(&self, p: &mut Platform) {
        p.controls[0] = self.read(CHARGE, 255).map(|s| {
            if s & 32 != 0 {
                1
            } else if s & 4 != 0 {
                2
            } else {
                0
            }
        });
        p.controls[1] = self
            .read(NIGHT, 17)
            .filter(|s| s & 1 == 1)
            .map(|s| ((s >> 4) & 1) as i32);
        p.controls[2] = self.read(USB, 2).map(|s| {
            p.controls[11] = Some(((s >> 10) & 1) as i32);
            if s & 128 == 0 {
                0
            } else if s & 0x8000 != 0 {
                2
            } else {
                1
            }
        });
        if let Some(cap) = self.read(LIGHT, 1).filter(|c| matches!(c, 3 | 5 | 7)) {
            p.white_max = (cap >> 1) as i32;
            p.controls[3] = self
                .read(LIGHT, ((cap & !1) << 3) | 2)
                .filter(|s| s & 1 != 0)
                .map(|s| ((s & 15) >> 1) as i32)
                .filter(|v| *v <= p.white_max);
        }
        for i in 0..3 {
            let mut bytes = [0u8; 84];
            if !matches!(self.call(0x83102138, i, &mut bytes), Some(20..)) {
                continue;
            }
            let word = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
            let temp = (word(14) as f32 - 2731.6) / 10.;
            if !(-10.0..=90.).contains(&temp) {
                continue;
            }
            p.battery_temp = Some(temp);
            p.dates = [word(16), word(18)].map(|d| {
                let (year, m, day) = (1980 + (d >> 9), (d >> 5) & 15, d & 31);
                ((2010..=2100).contains(&year) && (1..=12).contains(&m) && (1..=31).contains(&day))
                    .then(|| format!("{year:04}-{m:02}-{day:02}"))
            });
            break;
        }
    }
    pub fn set(&self, p: &Platform, index: usize, v: i32) -> bool {
        let (code, seq): (u32, &[u32]) = match (index, v) {
            (0, 0) => (CHARGE, &[5, 8]),
            (0, 1) => (CHARGE, &[8, 3]),
            (0, 2) => (CHARGE, &[5, 7]),
            (1, 0) => (NIGHT, &[18]),
            (1, 1) => (NIGHT, &[0x80000012]),
            (2, 0) => (USB, &[11, 18]),
            (2, 1) => (USB, &[10, 18]),
            (2, 2) => (USB, &[10, 19]),
            (3, 0..=3) if v <= p.white_max => (
                LIGHT,
                &[((p.white_max as u32) << 4) | ((v as u32) << 16) | 3],
            ),
            (11, 0) => (USB, &[15]),
            (11, 1) => (USB, &[14]),
            _ => return false,
        };
        seq.iter()
            .all(|&x| self.call(code, x, &mut [0; 4]).is_some())
    }
}

// Lenovo EnergyDrv smart power interface for systems without readable GameZone modes.
const SMART_POWER: u32 = 0x8310213c;
fn decode_its(raw: u32) -> Option<u8> {
    if raw & 1 == 0 {
        return None;
    }
    match ((raw >> 8) & 15, (raw >> 12) & 15) {
        (11, 3) => Some(1),
        (11, 2) => Some(3),
        (5, _) | (0, 15) | (6..=8, _) | (15, _) | (3, 0..=3) | (13, 1 | 2) => Some(2),
        (11, _) if raw >> 16 == 1 => Some(2),
        _ => None,
    }
}
fn its_command(mode: u8) -> Option<u32> {
    let (function, param) = match mode {
        1 => (11, 3),
        2 => (5, 15),
        3 => (11, 2),
        _ => return None,
    };
    Some(0x100001 | (function << 12) | (param << 16))
}
impl Energy {
    pub fn smart_power() -> Option<Self> {
        let driver = Self::open()?;
        let required = 1 | (1 << 21) | (1 << 27);
        if driver.read(SMART_POWER, 3)? & required != required {
            return None;
        }
        driver.mode()?;
        Some(driver)
    }
    pub fn mode(&self) -> Option<u8> {
        decode_its(self.read(SMART_POWER, 2)?)
    }
    pub fn switch_mode(&self, mode: u8) -> bool {
        let Some(command) = its_command(mode) else {
            return false;
        };
        let Some(current) = self.mode() else {
            return false;
        };
        if current == mode {
            return true;
        }
        if mode == 3 && crate::lenovo::online() != Some(true) {
            return false;
        }
        if self.read(SMART_POWER, command).is_none() {
            return false;
        }
        for _ in 0..5 {
            if self.mode() == Some(mode) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        self.mode() == Some(mode)
    }
}
#[test]
fn smart_power_only_accepts_known_states() {
    assert_eq!(decode_its(0x3b01), Some(1));
    assert_eq!(decode_its(0x1f001), Some(2));
    assert_eq!(decode_its(0x2b01), Some(3));
    assert_eq!(decode_its(0x2b00), None);
    assert_eq!(decode_its(0x9901), None);
    assert_eq!(its_command(255), None);
    assert_eq!(its_command(1), Some(0x13b001));
    assert_eq!(its_command(2), Some(0x1f5001));
    assert_eq!(its_command(3), Some(0x12b001));
}
