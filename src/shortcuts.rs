//! Only handle events Lenovo exposes. No global keystroke capture.
use crate::{display, navigation::Page, settings::Settings, tray, tuning};
use eframe::egui::*;
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
    Mutex,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
const KEYS: [&str; 6] = [
    "Fn + F9",
    "Fn + Print Screen",
    "Fn + N",
    "Fn + R",
    "Fn + F4",
    "Fn + F8",
];
const ACTIONS: [&str; 12] = [
    "Lenovo default",
    "Home",
    "Dashboard",
    "Power & fans",
    "Keyboard",
    "Display",
    "Battery",
    "Diagnostics",
    "Cycle refresh rate",
    "Mute / unmute mic",
    "Airplane settings",
    "Brightness settings",
];
static PAGE: AtomicU8 = AtomicU8::new(0);
static MAP: Mutex<([u8; 6], Vec<u32>)> = Mutex::new(([0; 6], Vec::new()));
pub static MUTE: AtomicBool = AtomicBool::new(false);
pub static SMART: AtomicBool = AtomicBool::new(false);
pub fn configure(s: &Settings) {
    *MAP.lock().unwrap() = (s.bindings, s.excluded.clone());
    SMART.store(s.smart, Relaxed);
}
pub fn held() -> bool {
    SMART.load(Relaxed)
        && [VK_SHIFT, VK_CONTROL, VK_MENU]
            .iter()
            .any(|k| unsafe { GetAsyncKeyState(*k as i32) < 0 })
}
pub fn take_page() -> Option<Page> {
    match PAGE.swap(0, Relaxed) {
        1 => Some(Page::Home),
        2 => Some(Page::Dashboard),
        3 => Some(Page::Tuning),
        4 => Some(Page::Keyboard),
        5 => Some(Page::Display),
        6 => Some(Page::Battery),
        7 => Some(Page::Diagnostics),
        _ => None,
    }
}
pub fn handle(key: u8) {
    let i = match key {
        1 => 0,
        4 | 45 => 1,
        42 => 2,
        16 => 3,
        62 => 4,
        63 => 5,
        _ => return,
    };
    let (map, exclude) = MAP.lock().unwrap().clone();
    match map[i] {
        1..=7 => {
            PAGE.store(map[i], Relaxed);
            tray::signal(1);
        }
        9 => MUTE.store(true, Relaxed),
        10 | 11 => {
            let uri = if map[i] == 10 {
                "ms-settings:network-airplanemode"
            } else {
                "ms-settings:display"
            };
            let _ = crate::windows_settings::open_settings(uri);
        }
        8 => {
            let Some(now) = display::current() else {
                return;
            };
            let choices: Vec<_> = display::modes()
                .into_iter()
                .filter(|m| m.0 == now.0 && m.1 == now.1 && !exclude.contains(&m.2))
                .collect();
            if let Some(&m) = choices.iter().find(|m| m.2 > now.2).or(choices.first()) {
                if m != now && display::change(m, windows_sys::Win32::Graphics::Gdi::CDS_TEST) {
                    display::change(m, 0);
                }
            }
        }
        _ => {}
    }
}
pub fn show(ui: &mut Ui, s: &mut Settings) -> bool {
    let (snap, busy, _) = tuning::current();
    let mut changed = false;
    if snap.platform.controls[11].is_some() {
        crate::panels::control(ui, &snap, 11, "Fn Lock", &["Off", "On"], !busy);
        changed |= ui
            .checkbox(
                &mut s.smart,
                "Smart Fn Lock   ·   temporarily unlock while holding Alt, Ctrl or Shift",
            )
            .changed();
    }
    ui.colored_label(crate::DIM, "Only Lenovo utility events can be assigned. Lenovo Hotkeys can also respond. Avoid duplicate actions.");
    ui.horizontal_wrapped(|ui| {
        for (i, key) in KEYS.iter().enumerate() {
            ui.vertical(|ui| {
                ui.label(*key);
                let a = &mut s.bindings[i];
                ComboBox::from_id_salt(("shortcut", i))
                    .width(140.)
                    .selected_text(*ACTIONS.get(*a as usize).unwrap_or(&ACTIONS[0]))
                    .show_ui(ui, |ui| {
                        for (n, label) in ACTIONS.iter().enumerate() {
                            changed |= ui.selectable_value(a, n as u8, *label).changed();
                        }
                    });
            });
        }
    });
    if s.bindings.contains(&8) {
        if let Some(now) = display::current() {
            let id = Id::new(("fn rates", now.0, now.1));
            let list = ui
                .data_mut(|d| d.get_temp::<Vec<u32>>(id))
                .unwrap_or_else(|| {
                    let v = display::modes()
                        .into_iter()
                        .filter(|m| m.0 == now.0 && m.1 == now.1)
                        .map(|m| m.2)
                        .collect::<Vec<_>>();
                    ui.data_mut(|d| d.insert_temp(id, v.clone()));
                    v
                });
            ui.horizontal_wrapped(|ui| {
                ui.label("Include in refresh cycle");
                for hz in list {
                    let mut on = !s.excluded.contains(&hz);
                    if ui.checkbox(&mut on, format!("{hz} Hz")).changed() {
                        changed = true;
                        s.excluded.retain(|v| *v != hz);
                        if !on {
                            s.excluded.push(hz);
                        }
                    }
                }
            });
        }
    }
    ui.add_space(10.);
    changed
}
