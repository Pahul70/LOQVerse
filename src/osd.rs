use crate::popup::emit;
use eframe::egui::*;
pub static KEY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub fn utility(key: u8) {
    crate::shortcuts::handle(key);
    if key != 0 {
        KEY.store(key, std::sync::atomic::Ordering::Relaxed);
    }
    match key {
        2 | 3 => emit(1, key == 3),
        12 | 13 => emit(2, key == 13),
        24..=26 | 32..=38 | 64..=66 => emit(3, matches!(key, 24 | 64)),
        62 => emit(4, false),
        63 => emit(5, false),
        _ => {}
    }
}
#[cfg(windows)]
pub fn watch() {
    use windows::Win32::{
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::Com::*,
    };
    use windows_sys::{
        core::w,
        Win32::{Graphics::Gdi::*, System::Registry::*},
    };

    for class in [
        "LENOVO_GAMEZONE_SMART_FAN_MODE_EVENT",
        "LENOVO_GAMEZONE_THERMAL_MODE_EVENT",
        "LENOVO_UTILITY_EVENT",
    ] {
        std::thread::spawn(move || {
            let Ok(com) = wmi::COMLibrary::new() else {
                return;
            };
            let Ok(wmi) = wmi::WMIConnection::with_namespace_path(r"ROOT\WMI", com.into()) else {
                return;
            };
            let Ok(events) = wmi
                .raw_notification::<std::collections::HashMap<String, wmi::Variant>>(format!(
                    "SELECT * FROM {class}"
                ))
            else {
                return;
            };
            for e in events {
                if e.is_err() {
                    break;
                }
                crate::sensors::win::wake();
            }
        });
    }
    std::thread::spawn(|| unsafe {
        let mut key = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad\Status"),
            0,
            KEY_NOTIFY | KEY_QUERY_VALUE,
            &mut key,
        ) != 0
        {
            return;
        }
        while RegNotifyChangeKeyValue(key, 0, REG_NOTIFY_CHANGE_LAST_SET, std::ptr::null_mut(), 0)
            == 0
        {
            let mut v = 0u32;
            let mut len = 4;
            if RegGetValueW(
                key,
                std::ptr::null(),
                w!("Enabled"),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut v as *mut u32).cast(),
                &mut len,
            ) == 0
            {
                emit(7, v == 0);
            }
        }
        RegCloseKey(key);
    });
    std::thread::spawn(|| {
        let Ok(com) = wmi::COMLibrary::new() else {
            return;
        };
        let Ok(conn) = wmi::WMIConnection::with_namespace_path(r"ROOT\WMI", com.into()) else {
            return;
        };
        let Ok(events) = conn.raw_notification::<std::collections::HashMap<String, wmi::Variant>>(
            "SELECT * FROM WmiMonitorBrightnessEvent",
        ) else {
            return;
        };
        for e in events {
            if e.is_err() {
                break;
            }
            emit(6, false);
        }
    });
    std::thread::spawn(|| unsafe {
        let _com = wmi::COMLibrary::new().ok();
        let devices: Option<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
        let mut last = [None; 4];
        let mut volume = None;
        let mut refresh = 0;
        let mut dm: DEVMODEW = std::mem::zeroed();
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        loop {
            let mut pad = 0u32;
            let mut len = 4;
            let touch = (RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad\Status"),
                w!("Enabled"),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut pad as *mut u32).cast(),
                &mut len,
            ) == 0)
                .then_some(pad);
            let mut radio = 0u32;
            len = 4;
            let flight = (RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState"),
                std::ptr::null(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut radio as *mut u32).cast(),
                &mut len,
            ) == 0)
                .then_some(radio);
            let rate = (EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut dm)
                != 0)
                .then_some(dm.dmDisplayFrequency);
            if refresh == 0 {
                volume = devices.as_ref().and_then(|d| {
                    d.GetDefaultAudioEndpoint(eCapture, eCommunications)
                        .ok()?
                        .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                        .ok()
                });
            }
            refresh = (refresh + 1) % 12;
            if crate::shortcuts::MUTE.swap(false, std::sync::atomic::Ordering::Relaxed) {
                if let Some(ref device) = volume {
                    if let Ok(old) = device.GetMute() {
                        let _ = device.SetMute((!old.as_bool()).into(), std::ptr::null());
                    }
                }
            }
            let mic = volume
                .as_ref()
                .and_then(|v| v.GetMute().ok())
                .map(|v| v.as_bool() as u32);
            for (i, v) in [touch, flight, rate, mic].into_iter().enumerate() {
                if let Some(n) = v {
                    if last[i].replace(n).is_some_and(|old| old != n) {
                        match i {
                            0 => emit(7, n == 0),
                            1 => emit(5, n == 0),
                            2 if n == 60 || n == 144 => emit(n as u8, false),
                            3 => emit(4, n != 0),
                            _ => {}
                        }
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(160));
        }
    });
}
pub fn paint(p: &crate::popup::Canvas, mode: usize, icon: u8, off: bool) {
    let [r, g, b] = crate::COLORS[mode];
    let color = Color32::from_rgb(r, g, b);
    let c = pos2(48., 48.);
    if icon == 0 {
        badge(p, c, color, mode);
        return;
    }
    for i in 0..3 {
        let pts: Vec<Pos2> = (0..=40)
            .map(|j| {
                c + Vec2::angled(std::f32::consts::TAU * (i as f32 + 0.78 + j as f32 * 0.0235) / 3.)
                    * 36.
            })
            .collect();

        p.add(Shape::line(
            pts.clone(),
            Stroke::new(8_f32, Color32::from_black_alpha(135)),
        ));
        p.add(Shape::line(pts, Stroke::new(5_f32, color)));
    }
    let at = |x: f32, y: f32| c + vec2(x - 12., y - 12.) * 1.95;
    let st = Stroke::new(2.7_f32, color);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            st,
        ));
    };
    let rect = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_min_size(at(x, y), vec2(w, h) * 1.95),
            4.,
            st,
            StrokeKind::Middle,
        );
    };
    match icon {
        1 => {
            rect(5., 10., 14., 11.);
            line(&[
                (8., 10.),
                (8., 6.),
                (10., 3.),
                (14., 3.),
                (16., 6.),
                (16., 10.),
            ]);
        }
        2 => {
            rect(3., 6., 13., 12.);
            line(&[(16., 10.), (21., 7.), (21., 17.), (16., 14.)]);
        }
        3 => {
            rect(2., 7., 20., 13.);
            for y in [10., 13.] {
                for x in [6., 10., 14., 18.] {
                    p.circle_filled(at(x, y), 1.4, crate::FG);
                }
            }
            line(&[(7., 17.), (17., 17.)]);
        }
        4 => {
            rect(9., 3., 6., 12.);
            line(&[
                (6., 11.),
                (7., 15.),
                (10., 18.),
                (14., 18.),
                (17., 15.),
                (18., 11.),
            ]);
            line(&[(12., 18.), (12., 21.)]);
        }
        5 => line(&[
            (3., 11.),
            (10., 13.),
            (15., 4.),
            (17., 5.),
            (15., 14.),
            (21., 17.),
            (20., 19.),
            (13., 17.),
            (8., 21.),
            (7., 20.),
            (9., 14.),
            (3., 13.),
            (3., 11.),
        ]),
        6 => {
            p.circle_stroke(c, 8., st);
            for i in 0..8 {
                let d = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + d * 13., c + d * 20.], st);
            }
        }
        7 => {
            rect(3., 4., 18., 16.);
            line(&[(3., 15.), (21., 15.)]);
            line(&[(12., 15.), (12., 20.)]);
        }
        60 | 144 => {
            let digits = icon.to_string();
            for (i, d) in digits.chars().enumerate() {
                let x = i as f32 * 13. - (digits.len() - 1) as f32 * 6.5;
                let mask = match d {
                    '6' => 0x7d,
                    '0' => 0x3f,
                    '1' => 6,
                    _ => 0x66,
                };
                let pts = [
                    (-4., -8.),
                    (4., -8.),
                    (4., 0.),
                    (4., 8.),
                    (-4., 8.),
                    (-4., 0.),
                    (-4., -8.),
                    (4., 0.),
                ];
                for j in 0..7 {
                    if mask & (1 << j) != 0 {
                        let a = pts[if j == 6 { 5 } else { j }];
                        let b = pts[j + 1];
                        p.line_segment(
                            [c + vec2(x + a.0, a.1), c + vec2(x + b.0, b.1)],
                            Stroke::new(2_f32, crate::FG),
                        );
                    }
                }
            }
        }
        _ => {}
    }
    if off {
        line(&[(2., 2.), (22., 22.)]);
    }
}
// Layered, transparent paths, drawn once per event at the monitor DPI.
fn badge(p: &crate::popup::Canvas, c: Pos2, color: Color32, mode: usize) {
    let shadow = Color32::from_black_alpha(135);
    for i in 0..3 {
        let angle = |t: f32| {
            std::f32::consts::FRAC_PI_2
                + std::f32::consts::TAU * (i as f32 + 0.047 + 0.906 * t) / 3.
        };
        let arc: Vec<_> = (0..=52)
            .map(|j| c + Vec2::angled(angle(j as f32 / 52.)) * 36.)
            .collect();
        p.add(Shape::line(arc.clone(), Stroke::new(7_f32, shadow)));
        p.add(Shape::line(arc.clone(), Stroke::new(4.4_f32, color)));
        p.add(Shape::line(
            arc[4..17].iter().map(|q| c + (*q - c) * 0.963).collect(),
            Stroke::new(0.9_f32, Color32::from_white_alpha(125)),
        ));
    }
    let path = |pts: &[(f32, f32)], w: f32, tint: Color32| {
        let v: Vec<_> = pts.iter().map(|&(x, y)| c + vec2(x, y)).collect();
        p.add(Shape::line(v.clone(), Stroke::new(w + 2.6, shadow)));
        p.add(Shape::line(v, Stroke::new(w, tint)));
    };
    match mode {
        0 => {
            // Two tapered wind trails.
            for (x, y, r) in [(4., -10., 6.), (11., 7., 5.)] {
                let sign = if y < 0. { 1. } else { -1. };
                let mut points = vec![(-17., y + r * sign)];
                for i in 0..=36 {
                    let a = std::f32::consts::FRAC_PI_2 - 4.38 * i as f32 / 36.;
                    points.push((x + r * a.cos(), y + sign * r * a.sin()));
                }
                path(&points, 3.5, crate::FG);
            }
            path(&[(-12., 9.), (-4., 9.)], 3., color);
        }
        1 => {
            path(&[(-15., -6.), (10., -6.)], 5., crate::FG);
            path(&[(-10., 6.), (15., 6.)], 5., crate::FG);
        }
        2 => {
            path(&[(-15., 1.), (0., -13.), (15., 1.)], 4.6, crate::FG);
            path(&[(-15., 14.), (0., 0.), (15., 14.)], 4.6, color);
        }
        _ => {
            for (y, x) in [(-9., 6.), (0., -6.), (9., 3.)] {
                path(&[(-16., y), (16., y)], 2.8, crate::FG);
                p.circle_filled(c + vec2(x, y), 5., Color32::from_gray(15));
                p.circle_filled(c + vec2(x, y), 3.7, color);
            }
        }
    }
}
