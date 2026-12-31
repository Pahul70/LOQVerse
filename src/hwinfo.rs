//! Read only the published SM2 section. Never infer input from load, adapter capacity or battery flow.
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::{
    core::w,
    Win32::{Foundation::CloseHandle, System::Memory::*},
};
pub fn input_label(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "ac input power"
            | "ac adapter input power"
            | "ac adapter power draw"
            | "charger input power"
            | "ac power input"
            | "ac adapter input"
            | "adapter input power"
            | "ac power draw"
    )
}
fn copy(size: usize) -> Option<Vec<u8>> {
    unsafe {
        let mut handle = OpenFileMappingW(FILE_MAP_READ, 0, w!(r"Global\HWiNFO_SENS_SM2"));
        if handle.is_null() {
            handle = OpenFileMappingW(FILE_MAP_READ, 0, w!("HWiNFO_SENS_SM2"));
        }
        if handle.is_null() {
            return None;
        }
        let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size);
        CloseHandle(handle);
        if view.Value.is_null() {
            return None;
        }
        let mut data = vec![0u8; size];
        std::ptr::copy_nonoverlapping(view.Value.cast::<u8>(), data.as_mut_ptr(), size);
        UnmapViewOfFile(view);
        Some(data)
    }
}
fn field(b: &[u8]) -> &str {
    std::str::from_utf8(b.split(|c| *c == 0).next().unwrap_or_default())
        .unwrap_or("")
        .trim()
}
pub fn power() -> Option<Vec<(String, f32)>> {
    let h = copy(48)?;
    if &h[..4] != b"SiWH" {
        return None;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    for pos in [12usize, 16] {
        let time = u64::from_le_bytes(h[pos..pos + 8].try_into().ok()?);
        if time.abs_diff(now) > 15 {
            continue;
        }
        let word = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap()) as usize;
        let (start, len, count) = (word(pos + 20), word(pos + 24), word(pos + 28));
        if !(44..=4_194_304).contains(&start)
            || !(316..=2048).contains(&len)
            || !(1..=4096).contains(&count)
        {
            continue;
        }
        let bytes = copy(start + len * count)?;
        if bytes[..pos + 32] != h[..pos + 32] {
            return None;
        }
        let mut rows = Vec::new();
        for row in bytes[start..].chunks_exact(len) {
            if field(&row[268..284]) != "W" {
                continue;
            }
            let name = field(&row[12..140]);
            let offset = if len == 320 { 288 } else { 284 };
            let watts = f64::from_le_bytes(row[offset..offset + 8].try_into().ok()?) as f32;
            if !name.is_empty() && (0.1..=500.).contains(&watts) {
                rows.push((name.to_string(), watts));
            }
        }
        return Some(rows);
    }
    None
}
pub fn publish(fans: [Option<i32>; 2], temp: Option<f32>) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry::*;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    for (kind, label, value) in [
        ("Fan0", "Fan 1", fans[0].map(|v| v.to_string())),
        ("Fan1", "Fan 2", fans[1].map(|v| v.to_string())),
        ("Temp0", "Battery", temp.map(|v| format!("{v:.1}"))),
    ] {
        let path = wide(&format!(
            r"Software\HWiNFO64\Sensors\Custom\LOQ-Verse\{kind}"
        ));
        unsafe {
            let Some(value) = value else {
                RegDeleteKeyW(HKEY_CURRENT_USER, path.as_ptr());
                continue;
            };
            let mut key = null_mut();
            if RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                null(),
                REG_OPTION_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut key,
                null_mut(),
            ) != 0
            {
                continue;
            }
            for (name, s) in [(w!("Name"), label), (w!("Value"), value.as_str())] {
                if kind.starts_with("Fan") && s == value {
                    if let Ok(speed) = s.parse::<u32>() {
                        RegSetValueExW(key, name, 0, REG_DWORD, speed.to_le_bytes().as_ptr(), 4);
                    }
                    continue;
                }
                let data = wide(s);
                RegSetValueExW(
                    key,
                    name,
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                );
            }
            RegCloseKey(key);
        }
    }
}
