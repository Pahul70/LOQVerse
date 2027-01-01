use crate::tune_wire::GpuResult;
use crate::{monitor::Stats, tune_wire::Platform, tuning, DIM, FG};
use eframe::egui::*;
use std::{sync::Mutex, time::Instant};

impl GpuResult {
    fn restart(self) -> bool {
        matches!(
            self,
            Self::Restart | Self::VerifyAfterRestart | Self::FinishAfterRestart
        )
    }
}

#[derive(Clone, Copy)]
struct Feedback {
    target: i32,
    result: Option<GpuResult>,
    show_dialog: bool,
    at: Instant,
}
static GPU: Mutex<Option<Feedback>> = Mutex::new(None);

pub fn feedback(target: i32, result: Option<GpuResult>) {
    *GPU.lock().unwrap() = Some(Feedback {
        target,
        result,
        show_dialog: result.is_some_and(GpuResult::restart),
        at: Instant::now(),
    });
}
fn status() -> (bool, Option<&'static str>) {
    use GpuResult::*;
    let Some(f) = *GPU.lock().unwrap() else {
        return (false, None);
    };
    if f.result.is_some_and(GpuResult::restart) {
        return (true, Some("Restart Windows to finish"));
    }
    if f.at.elapsed().as_secs() > 10 {
        return (false, None);
    }
    (
        false,
        Some(match f.result {
            None => "Switching…",
            Some(Applied) => "Mode changed",
            Some(Stale) => "Mode changed elsewhere. Try again.",
            Some(Power) => "Plug in before switching.",
            Some(Unavailable) => "Mode unavailable on this laptop.",
            Some(Busy) => "Wait a moment and try again.",
            Some(Rejected) => "Request rejected. Close GPU apps and retry.",
            _ => "No confirmation. Check the current mode.",
        }),
    )
}
const NAMES: [&str; 4] = ["Hybrid", "iGPU only", "Hybrid Auto", "dGPU only"];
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
    let (reboot, detail) = status();
    if let Some(text) = detail {
        ui.label(text);
    }
    let enabled = enabled && !reboot;
    let Some(current) = p.graphics() else {
        ui.colored_label(
            crate::DIM,
            "GPU switching unavailable · No compatible Lenovo graphics interface.",
        );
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
                let available = enabled && ac && p.supports_graphics(n);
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
                    if !p.supports_graphics(n) {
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
        ui.colored_label(crate::DIM, "Plug in to switch GPU mode.");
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
                    enabled && ac && p.supports_graphics(n),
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
const DESCRIPTIONS: [&str; 4] = [
    "Use integrated graphics for everyday tasks and the dedicated GPU for demanding apps.",
    "Use only integrated graphics to save battery power.",
    "Use integrated graphics on battery and allow both GPUs when plugged in.",
    "Connect the laptop display directly to the dedicated GPU. This uses more power.",
];

pub fn home_modes(ui: &Ui, row: Rect, accent: Color32, ac: bool, demo: bool) {
    let (snapshot, busy, _) = tuning::current();
    let (reboot, gpu_status) = status();
    let busy = busy || reboot;
    let platform = &snapshot.platform;
    let id = Id::new("home graphics");
    let current = if demo {
        Some(ui.data_mut(|d| d.get_temp::<i32>(id)).unwrap_or(0))
    } else {
        platform.graphics()
    };
    let mut pending = ui
        .data_mut(|d| d.get_temp::<(i32, i32)>(id.with("review")))
        .filter(|&(target, old)| current == Some(old) && platform.supports_graphics(target));
    let mut hint = None;
    let p = ui.painter();
    let width = row.width() / 4.;
    let size = (width * 0.15).clamp(12., 16.);
    let time = ui.style().animation_time;
    let line = Stroke::new(1_f32, Color32::from_white_alpha(38));
    p.hline(row.x_range(), row.top(), line);
    p.hline(row.x_range(), row.bottom(), line);
    for (i, name) in NAMES.iter().enumerate() {
        let mode = i as i32;
        let supported = demo || platform.supports_graphics(mode);
        let enabled = demo || (supported && ac && !busy);
        let r = Rect::from_min_size(
            row.min + vec2(width * i as f32, 0.),
            vec2(width, row.height()),
        );
        let hit = ui.interact(
            r,
            id.with(i),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, *name));
        let selected = current == Some(mode);
        if i > 0 {
            p.vline(r.left(), r.top() + 8. ..=r.bottom() - 8., line);
        }
        let h = ui.ctx().animate_bool_with_time(
            hit.id.with("hover"),
            enabled && (hit.hovered() || hit.has_focus()),
            time,
        );
        let pressed = ui.ctx().animate_bool_with_time(
            hit.id.with("press"),
            hit.is_pointer_button_down_on(),
            time * 0.45,
        );
        p.rect_filled(
            r,
            3.,
            Color32::from_white_alpha((13. * h + 12. * pressed) as u8),
        );
        if hit.clicked() && enabled && !selected {
            if demo {
                ui.data_mut(|d| d.insert_temp(id, mode));
            } else if let Some(old) = current {
                pending = Some((mode, old));
            }
        }
        if hit.hovered() || hit.has_focus() {
            hint = Some(if !supported {
                "Unavailable on this firmware"
            } else {
                HELP[i]
            });
        }
        p.text(
            r.center() + vec2(0., pressed - h),
            Align2::CENTER_CENTER,
            *name,
            FontId::proportional(size),
            if selected {
                FG
            } else if !supported {
                DIM.gamma_multiply(0.5)
            } else {
                DIM
            },
        );
        hit.on_hover_cursor(if enabled {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Default
        })
        .on_hover_text(if supported {
            DESCRIPTIONS[i]
        } else {
            "This GPU mode is unavailable on this laptop."
        });
    }
    if let Some(n) = current {
        let x = ui
            .ctx()
            .animate_value_with_time(id.with("mark"), n as f32, time);
        let left = row.left() + x * width;
        p.rect_filled(
            Rect::from_min_size(pos2(left, row.top()), vec2(width, row.height())),
            2.,
            accent.gamma_multiply(0.065),
        );
        p.hline(
            left..=left + width,
            row.bottom(),
            Stroke::new(2_f32, accent),
        );
    }
    let detail = if demo {
        "Preview"
    } else if let Some(text) = gpu_status {
        text
    } else if current.is_none() {
        "Switching unavailable"
    } else if !ac {
        "Plug in to switch"
    } else {
        hint.unwrap_or("Select a mode")
    };
    p.text(
        row.center_top() - vec2(0., 12.),
        Align2::CENTER_CENTER,
        format!("GPU MODE   /   {detail}"),
        FontId::monospace((size - 2.).max(11.)),
        DIM,
    );
    if let Some((target, old)) = pending {
        let modal = Modal::new(id.with("confirm")).show(ui.ctx(), |ui| {
            ui.set_width(360.);
            ui.heading(format!("Switch to {}?", NAMES[target as usize]));
            ui.label(DESCRIPTIONS[target as usize]);
            ui.add_space(8.);
            ui.label(if target == 3 || old == 3 {
                "Save your work. A restart is required. You can restart later."
            } else {
                "Close apps using the dedicated GPU and disconnect external displays first."
            });
            if !ac {
                ui.label("Connect AC power to continue.");
            }
            ui.add_space(10.);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    pending = None;
                }
                if ui
                    .add_enabled(ac && !busy, Button::new("Switch GPU mode"))
                    .clicked()
                {
                    tuning::change(14, target, old);
                    pending = None;
                }
            });
        });
        if modal.should_close() {
            pending = None;
        }
    }
    ui.data_mut(|d| {
        d.remove::<(i32, i32)>(id.with("review"));
        if let Some(pair) = pending {
            d.insert_temp(id.with("review"), pair);
        }
    });
}
pub fn restart(ctx: &Context) {
    let Some(f) = GPU.lock().unwrap().filter(|f| f.show_dialog) else {
        return;
    };
    let dismiss = || {
        if let Some(v) = GPU.lock().unwrap().as_mut() {
            v.show_dialog = false;
        }
    };
    Modal::new(Id::new("graphics restart")).show(ctx,|ui|{
            ui.set_width(375.);
            ui.heading("Restart Windows?");
            ui.label(format!("Selected GPU mode · {}",NAMES[f.target as usize]));
            ui.label(match f.result{
                Some(GpuResult::Restart)=>"Lenovo confirmed the setting. Restart Windows to finish switching the display.",
                Some(GpuResult::FinishAfterRestart)=>"The display switch was requested, but the second setting failed. Restart, then select the mode again.",
                _=>"The switch was requested. Restart Windows and check which mode is active.",
            });
            ui.colored_label(DIM,"Save your work before restarting.");
            ui.horizontal(|ui| {
                if ui.button("Restart later").clicked() {
                    dismiss();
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
                        dismiss();
                    } else {
                        ui.label("Restart from Start → Power.");
                    }
                }
            });
        });
}
pub fn clocks(ui: &mut Ui, b: &Stats, enabled: bool, ac: bool, firmware: [Option<i32>; 2]) {
    ui.add_space(6.);

    if b.clocks.iter().all(Option::is_none) {
        ui.colored_label(
            crate::DIM,
            "Requires one supported NVIDIA GPU, detailed sensors and GPU monitoring.",
        );
        return;
    }
    ui.colored_label(
        crate::DIM,
        "P0 offsets in MHz · Changes are manual and never reapplied at startup.",
    );
    if crate::voltage_ui::tools(ui.ctx()).is_some_and(|t| t.afterburner) {
        ui.colored_label(
            crate::DIM,
            "MSI Afterburner detected. Close it before changing GPU clocks.",
        );
    }
    for (i, info) in b.clocks.iter().enumerate() {
        let Some(info) = info else { continue };
        let ceiling = crate::clocks::limit(i, info.ceiling, firmware[i]);
        let id = Id::new(("GPU offset", i, info.current, ceiling));
        let mut value = ui
            .data_mut(|d| d.get_temp::<i32>(id))
            .unwrap_or(info.current)
            .clamp(0, ceiling);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{}   {:+} MHz",
                ["Core", "Memory"][i],
                info.current
            ));
            ui.add_enabled(
                ac && enabled,
                Slider::new(&mut value, 0..=ceiling).suffix(" MHz"),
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
        let oem = firmware[i].map_or("unavailable".into(), |v| format!("+{v}"));
        ui.colored_label(
            crate::DIM,
            format!(
            "Maximum offsets (MHz)   ·   NVIDIA +{}   /   Lenovo {oem}   /   LOQVerse +{ceiling}",
            info.ceiling
        ),
        );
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
