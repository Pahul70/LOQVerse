use eframe::egui::*;
use std::{
    ptr::null,
    sync::mpsc::{channel, Sender},
    time::{Duration, Instant},
};
use windows_sys::Win32::Graphics::Gdi::*;
type Mode = (u32, u32, u32);
fn get(index: u32) -> Option<DEVMODEW> {
    unsafe {
        let mut d: DEVMODEW = std::mem::zeroed();
        d.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        (EnumDisplaySettingsW(null(), index, &mut d) != 0).then_some(d)
    }
}
fn values(d: &DEVMODEW) -> Mode {
    (d.dmPelsWidth, d.dmPelsHeight, d.dmDisplayFrequency)
}
pub fn current() -> Option<Mode> {
    get(ENUM_CURRENT_SETTINGS).as_ref().map(values)
}
pub fn modes() -> Vec<Mode> {
    let mut result = vec![];
    let Some(d) = get(ENUM_CURRENT_SETTINGS) else {
        return result;
    };
    for i in 0..2048 {
        let Some(m) = get(i) else { break };
        if m.dmBitsPerPel == d.dmBitsPerPel
            && m.dmPelsWidth >= 800
            && m.dmPelsHeight >= 600
            && m.dmDisplayFrequency > 1
            && unsafe { m.Anonymous2.dmDisplayFlags } & DM_INTERLACED == 0
        {
            result.push(values(&m));
        }
    }
    result.sort_unstable();
    result.dedup();
    result
}
pub fn change(m: Mode, flags: u32) -> bool {
    let Some(mut d) = get(ENUM_CURRENT_SETTINGS) else {
        return false;
    };
    (d.dmPelsWidth, d.dmPelsHeight, d.dmDisplayFrequency) = m;
    d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    unsafe { ChangeDisplaySettingsW(&d, flags) == DISP_CHANGE_SUCCESSFUL }
}
#[derive(Clone)]
struct Trial {
    send: Sender<bool>,
    until: Instant,
}
#[derive(serde::Deserialize)]
#[serde(rename = "WmiMonitorBrightnessMethods")]
struct Panel {
    #[serde(rename = "__PATH")]
    path: String,
}
#[allow(non_snake_case)]
#[derive(serde::Serialize)]
struct Level {
    Timeout: i32,
    Brightness: u8,
}
pub fn brightness(v: u8) {
    std::thread::spawn(move || {
        let Ok(com) = wmi::COMLibrary::new() else {
            return;
        };
        let Ok(conn) = wmi::WMIConnection::with_namespace_path(r"ROOT\WMI", com.into()) else {
            return;
        };
        let panels = conn
            .raw_query::<Panel>("SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")
            .unwrap_or_default();
        if let [p] = panels.as_slice() {
            let _ = conn.exec_instance_method::<Panel, _, ()>(
                "WmiSetBrightness",
                &p.path,
                Level {
                    Timeout: 0,
                    Brightness: v.min(100),
                },
            );
        }
    });
}
pub fn show(ui: &mut Ui, accent: Color32, stats: &crate::monitor::Stats) {
    let Some(now) = current() else {
        ui.label("Windows did not report an active display.");
        return;
    };
    let id = Id::new("primary display").with(now);
    let list = ui
        .data_mut(|d| d.get_temp::<Vec<Mode>>(id))
        .unwrap_or_else(|| {
            let v = modes();
            ui.data_mut(|d| d.insert_temp(id, v.clone()));
            v
        });
    let mut pick = ui
        .data_mut(|d| d.get_temp::<Mode>(id.with("mode")))
        .unwrap_or(now);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 210.), Sense::hover());
    let width = (170. * pick.0 as f32 / pick.1.max(1) as f32).min(r.width() * 0.8);
    let screen = Rect::from_center_size(
        r.center() - vec2(0., 12.),
        vec2(width, width * pick.1 as f32 / pick.0.max(1) as f32),
    );
    let p = ui.painter();
    p.rect(
        screen.expand(6.),
        7.,
        Color32::from_gray(17),
        Stroke::new(1_f32, Color32::from_gray(95)),
        StrokeKind::Inside,
    );
    if let Some(tex) = crate::chassis::wallpaper(ui.ctx()) {
        p.image(
            tex.id(),
            screen,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }
    let c = screen.center_bottom();
    p.line_segment(
        [c + vec2(0., 6.), c + vec2(0., 21.)],
        Stroke::new(14_f32, Color32::from_gray(75)),
    );
    p.line_segment(
        [c + vec2(-42., 22.), c + vec2(42., 22.)],
        Stroke::new(4_f32, Color32::from_gray(111)),
    );
    p.circle_filled(c + vec2(0., 3.), 1.8, accent);
    ui.vertical_centered(|ui| {
        ui.label(format!(
            "Primary display     ·     {} × {}     ·     {} Hz",
            now.0, now.1, now.2
        ));
    });
    ui.add_space(12.);
    let trial = Id::new("display trial");
    if let Some(t) = ui.data_mut(|d| d.get_temp::<Trial>(trial)) {
        let left = t.until.saturating_duration_since(Instant::now()).as_secs();
        ui.horizontal(|ui| {
            ui.label(format!("Reverting in {left}s"));
            let keep = ui.button("Keep changes").clicked();
            if keep || ui.button("Revert").clicked() || left == 0 {
                let _ = t.send.send(keep);
                ui.data_mut(|d| d.remove::<Trial>(trial));
            }
        });
        ui.ctx().request_repaint_after(Duration::from_millis(300));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ComboBox::from_id_salt("resolution")
            .selected_text(format!("{} × {}", pick.0, pick.1))
            .show_ui(ui, |ui| {
                let mut res = list.iter().map(|m| (m.0, m.1)).collect::<Vec<_>>();
                res.dedup();
                for (w, h) in res.into_iter().rev() {
                    if ui
                        .selectable_label((pick.0, pick.1) == (w, h), format!("{w} × {h}"))
                        .clicked()
                    {
                        pick = list
                            .iter()
                            .rev()
                            .filter(|m| (m.0, m.1) == (w, h))
                            .min_by_key(|m| m.2.abs_diff(now.2))
                            .copied()
                            .unwrap_or(now);
                    }
                }
            });
        ComboBox::from_id_salt("hz")
            .selected_text(format!("{} Hz", pick.2))
            .show_ui(ui, |ui| {
                for &mode in &list {
                    if mode.0 == pick.0 && mode.1 == pick.1 {
                        ui.selectable_value(&mut pick, mode, format!("{} Hz", mode.2));
                    }
                }
            });
        if ui
            .add_enabled(
                pick != now && list.contains(&pick),
                Button::new("Try for 15 seconds"),
            )
            .clicked()
        {
            if change(pick, CDS_TEST) && change(pick, 0) {
                let (tx, rx) = channel();
                ui.data_mut(|d| {
                    d.insert_temp(
                        trial,
                        Trial {
                            send: tx,
                            until: Instant::now() + Duration::from_secs(15),
                        },
                    )
                });
                std::thread::spawn(move || {
                    if !(rx.recv_timeout(Duration::from_secs(15)) == Ok(true)
                        && change(pick, CDS_UPDATEREGISTRY))
                        && current() == Some(pick)
                    {
                        change(now, 0);
                    }
                });
            } else {
                ui.label("Windows rejected the mode.");
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id.with("mode"), pick));
    if let Some(b) = stats.brightness {
        let bid = id.with("brightness");
        let mut v = ui.data_mut(|d| d.get_temp::<u8>(bid)).unwrap_or(b);
        ui.horizontal(|ui| {
            ui.label("Built-in brightness");
            ui.add(Slider::new(&mut v, 0..=100).suffix("%"));
            if ui.button("Apply").clicked() {
                brightness(v);
                ui.data_mut(|d| d.remove::<u8>(bid));
            } else if v != b {
                ui.data_mut(|d| d.insert_temp(bid, v));
            }
            ui.colored_label(crate::DIM, format!("Current {b}%"));
        });
        let ready = ui
            .data_mut(|d| d.get_temp::<bool>(bid.with("all")))
            .unwrap_or(false);
        if ui.button("Match brightness across power plans…").clicked() {
            ui.data_mut(|d| d.insert_temp(bid.with("all"), true));
        }
        if ready {
            ui.label(format!(
                "Set plugged-in and battery brightness to {v}% in every Windows plan?"
            ));
            ui.horizontal(|ui| {
                let apply = ui.button("Apply to all plans").clicked();
                if apply {
                    crate::windows_settings::match_brightness(v);
                }
                if apply || ui.button("Cancel").clicked() {
                    ui.data_mut(|d| d.remove::<bool>(bid.with("all")));
                }
            });
        }
        ui.colored_label(
            crate::DIM,
            *crate::windows_settings::BRIGHTNESS.lock().unwrap(),
        );
    }
    ui.horizontal(|ui| {
        crate::windows_settings::settings_link(
            ui,
            "Windows display settings",
            "ms-settings:display",
        );
        crate::windows_settings::settings_link(ui, "HDR", "ms-settings:display-advancedcolor");
        crate::windows_settings::settings_link(ui, "Night light", "ms-settings:nightlight");
    });
}
