use crate::{monitor::Stats, tune_wire::Platform, tuning, DIM, FG};
use eframe::egui::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
pub static RESTART: AtomicBool = AtomicBool::new(false);
const NAMES: [&str; 4] = ["Hybrid", "iGPU Only", "Hybrid-Auto", "dGPU"];
const HELP: [&str; 4] = [
    "Switch by workload",
    "Integrated graphics",
    "Follow AC power",
    "Discrete graphics",
];
pub fn selector(
    ui: &mut Ui,
    p: &Platform,
    accent: Color32,
    enabled: bool,
    ac: bool,
    reduced: bool,
) {
    let Some(current) = p.graphics() else {
        ui.weak("GPU switching unavailable · No compatible Lenovo graphics interface.");
        return;
    };
    let id = Id::new("GPU selector");
    let mut pending = ui
        .data_mut(|d| d.get_temp::<(i32, i32)>(id))
        .filter(|(_, old)| *old == current);
    let count = if ui.available_width() > 670. { 4 } else { 2 };
    for chunk in [0, 1, 2, 3].chunks(count) {
        ui.columns(count, |cols| {
            for (col, &n) in cols.iter_mut().zip(chunk) {
                let available = enabled && ac && (!matches!(n, 1 | 2) || p.controls[10].is_some());
                let active = current == n;
                let (r, resp) = col.allocate_exact_size(
                    vec2(col.available_width(), 78.),
                    if available {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                if available && !active && resp.clicked() {
                    pending = Some((n, current));
                }
                let chosen = active || pending.is_some_and(|v| v.0 == n);
                let k = if reduced {
                    chosen as u8 as f32
                } else {
                    col.ctx().animate_bool_with_time(
                        id.with(n),
                        chosen || available && resp.hovered(),
                        0.17,
                    )
                };
                let painter = col.painter();
                painter.rect(
                    r,
                    10.,
                    Color32::from_white_alpha(10),
                    Stroke::new(1_f32, Color32::from_white_alpha(18)),
                    StrokeKind::Inside,
                );
                painter.rect(
                    r,
                    10.,
                    accent.gamma_multiply(0.13 * k),
                    Stroke::new(1.3_f32, accent.gamma_multiply(k)),
                    StrokeKind::Inside,
                );
                let c = r.left_top() + vec2(14., 23.);
                painter.text(
                    c,
                    Align2::LEFT_CENTER,
                    NAMES[n as usize],
                    FontId::proportional(16.),
                    if active {
                        accent
                    } else if available {
                        FG
                    } else {
                        DIM
                    },
                );
                painter.text(
                    c + vec2(0., 28.),
                    Align2::LEFT_CENTER,
                    if matches!(n, 1 | 2) && p.controls[10].is_none() {
                        "Not reported"
                    } else {
                        HELP[n as usize]
                    },
                    FontId::proportional(12.),
                    DIM,
                );
                if active {
                    painter.circle_filled(r.right_top() + vec2(-15., 23.), 4., accent);
                }
                if available && !active {
                    resp.on_hover_cursor(CursorIcon::PointingHand);
                }
            }
        });
        ui.add_space(4.);
    }
    if !ac {
        ui.weak("Plug in to switch GPU mode.");
    }
    if let Some((n, old)) = pending {
        ui.label(if n == 3 || old == 3 {
            "Save your work. Switching the display connection requires a restart."
        } else {
            "Close GPU-heavy apps and disconnect external displays before switching."
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    enabled && ac,
                    Button::new(format!("Switch to {}", NAMES[n as usize])),
                )
                .clicked()
            {
                tuning::change(14, n, old);
                pending = None;
            }
            if ui.button("Cancel").clicked() {
                pending = None;
            }
        });
    }
    ui.data_mut(|d| {
        d.remove::<(i32, i32)>(id);
        if let Some(v) = pending {
            d.insert_temp(id, v);
        }
    });
}
pub fn restart(ctx: &Context) {
    if !RESTART.load(Relaxed) {
        return;
    }
    Window::new("GPU mode saved")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label("Restart Windows to finish switching graphics.");
            ui.weak("Save your work first. Open apps may interrupt the restart.");
            ui.horizontal(|ui| {
                if ui.button("Restart later").clicked() {
                    RESTART.store(false, Relaxed);
                }
                if ui.button("Restart Windows now").clicked() {
                    use std::os::windows::process::CommandExt;
                    let root =
                        std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
                    if std::process::Command::new(
                        std::path::PathBuf::from(root).join(r"System32\shutdown.exe"),
                    )
                    .args(["/r", "/t", "0"])
                    .creation_flags(0x08000000)
                    .spawn()
                    .is_ok()
                    {
                        RESTART.store(false, Relaxed);
                    } else {
                        ui.label("Restart from Start → Power.");
                    }
                }
            });
        });
}
pub fn clocks(ui: &mut Ui, b: &Stats, enabled: bool, ac: bool) {
    ui.add_space(6.);
    ui.label(RichText::new("GPU overclocking").size(17.).strong());
    if b.clocks.iter().all(Option::is_none) {
        ui.weak("Requires one supported NVIDIA GPU, detailed sensors and GPU monitoring.");
        return;
    }
    ui.weak("P0 offsets in MHz · Changes are manual and never reapplied at startup.");
    for (i, info) in b.clocks.iter().enumerate() {
        let Some(info) = info else { continue };
        let id = Id::new(("GPU offset", i, info.current));
        let mut value = ui
            .data_mut(|d| d.get_temp::<i32>(id))
            .unwrap_or(info.current)
            .clamp(0, info.ceiling);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{}   {:+} MHz",
                ["Core", "Memory"][i],
                info.current
            ));
            ui.add_enabled(
                ac && enabled,
                Slider::new(&mut value, 0..=info.ceiling).suffix(" MHz"),
            );
            if ui
                .add_enabled(
                    enabled && ac && value != info.current,
                    Button::new("Review"),
                )
                .clicked()
            {
                ui.data_mut(|d| d.insert_temp(id.with("review"), value));
            }
            if ui
                .add_enabled(enabled && info.current != 0, Button::new("Reset to 0"))
                .clicked()
            {
                tuning::change(i + 12, 0, info.current);
            }
        });
        ui.data_mut(|d| d.insert_temp(id, value));
        let confirm = id.with("review");
        if let Some(n) = ui.data_mut(|d| d.get_temp::<i32>(confirm)) {
            ui.colored_label(Color32::from_rgb(255,187,98),"Clock changes can cause crashes, visual artifacts or lost work. Save first and close other tuning tools.");
            ui.horizontal(|ui| {
                let apply = ui
                    .add_enabled(
                        enabled && ac && n == value,
                        Button::new(format!("Apply {:+} MHz", n)),
                    )
                    .clicked();
                if apply {
                    tuning::change(i + 12, n, info.current);
                }
                if apply || ui.button("Cancel").clicked() {
                    ui.data_mut(|d| d.remove::<i32>(confirm));
                }
            });
        }
    }
}
