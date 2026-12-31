use crate::tune_wire::{Limit, Snapshot};
use eframe::egui::*;
use std::sync::Mutex;

#[derive(Default)]
struct Session {
    open: bool,
    snapshot: Option<Snapshot>,
    pending: std::collections::VecDeque<(u8, i32, i32)>,
    busy: bool,
    message: &'static str,
}
static SESSION: Mutex<Session> = Mutex::new(Session {
    open: false,
    snapshot: None,
    pending: std::collections::VecDeque::new(),
    busy: false,
    message: "",
});
#[derive(Default)]
struct OverlaySession {
    open: bool,
    state: u8,
    pending: u8,
    busy: bool,
    confirm: bool,
    message: &'static str,
}
static OVERLAYS: [Mutex<OverlaySession>; 3] = [const {
    Mutex::new(OverlaySession {
        open: false,
        state: 0,
        pending: 0,
        busy: false,
        confirm: false,
        message: "",
    })
}; 3];
pub fn visible(open: bool) {
    let mut s = SESSION.lock().unwrap();
    if s.open && !open && !s.busy {
        *s = Session::default();
    }
    s.open = open;
}
pub fn overlay_visible(open: bool) {
    for session in &OVERLAYS {
        session.lock().unwrap().open = open;
    }
}
pub fn poll(read: impl FnOnce((u8, i32, i32)) -> Option<Snapshot>) {
    let request = {
        let mut s = SESSION.lock().unwrap();
        if !s.open && !s.busy {
            return;
        }
        s.pending.pop_front()
    };
    let state = read(request.unwrap_or((255, 0, 0)));
    let mut s = SESSION.lock().unwrap();
    if !s.open && !s.busy {
        return;
    }
    if request.is_some() {
        if state.as_ref().and_then(|v| v.result) != Some(true) {
            s.pending.clear();
        }
        s.busy = !s.pending.is_empty();
        s.message = if state.as_ref().and_then(|v| v.result) == Some(true) {
            if let Some((cmd, target, old)) = request {
                if cmd == crate::tune_wire::OFFSET + 14 && (old == 3 || target == 3) {
                    crate::graphics::RESTART.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            "Change confirmed by readback."
        } else {
            "Change unconfirmed. Check the current value."
        };
    }
    s.snapshot = state;
}
pub fn poll_overlay(mut overlay: impl FnMut(u8) -> Option<[u8; 2]>) {
    for (index, session) in OVERLAYS.iter().enumerate() {
        let action = {
            let mut state = session.lock().unwrap();
            if !state.open && state.pending == 0 {
                continue;
            }
            std::mem::take(&mut state.pending)
        };
        let result = overlay(action + index as u8 * 3);
        let mut state = session.lock().unwrap();
        if result.is_none() {
            state.state = 0;
            state.busy = false;
            state.message = "Helper unavailable";
        }
        if let Some([status, outcome]) = result {
            state.state = status;
            if action != 0 {
                state.busy = false;
                state.message = if outcome == 1 {
                    if action == 1 {
                        "Service disabled."
                    } else {
                        "Service restored."
                    }
                } else {
                    "Could not change the service."
                };
            }
        }
    }
}
const ROWS: [(&str, &str); 10] = [
    ("Sustained power", "W"),
    ("Boost power", "W"),
    ("Boost duration", "s"),
    ("Power with GPU active", "W"),
    ("CPU temperature limit", "°C"),
    ("GPU base power", "W"),
    ("Dynamic boost", "W"),
    ("Power shared with CPU", "W"),
    ("GPU temperature limit", "°C"),
    ("Fan override", ""),
];
fn demo() -> Snapshot {
    let ranges = [
        (50, 95, 60),
        (60, 167, 119),
        (0, 56, 56),
        (30, 55, 55),
        (85, 100, 97),
        (55, 95, 60),
        (10, 25, 20),
        (0, 15, 0),
        (75, 87, 87),
        (0, 1, 0),
    ];
    Snapshot {
        limits: ranges.map(|(min, max, current)| {
            Some(Limit {
                min,
                max,
                current,
                default: current,
                step: 1,
            })
        }),
        rpm: [Some(2800), Some(3100)],
        max_rpm: [Some(4800), Some(4800)],
        platform: Default::default(),
        writable: true,
        result: None,
    }
}
fn arc(center: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    (0..=48)
        .map(|step| center + Vec2::angled(from + (to - from) * step as f32 / 48.) * radius)
        .collect()
}
fn gauge(ui: &mut Ui, index: usize, rpm: Option<i32>, max: Option<i32>, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(88., 96.), Sense::hover());
    let center = rect.center() - vec2(0., 2.);
    let p = ui.painter();
    let start = std::f32::consts::PI * 0.75;
    let sweep = std::f32::consts::PI * 1.5;
    p.add(Shape::line(
        arc(center, 34., start, start + sweep),
        Stroke::new(6_f32, Color32::from_gray(43)),
    ));
    if let (Some(speed), Some(ceiling)) = (rpm, max.filter(|v| *v > 0)) {
        let fraction = ui.ctx().animate_value_with_time(
            Id::new(("fan-gauge", index)),
            (speed as f32 / ceiling as f32).clamp(0., 1.),
            0.45,
        );
        let stop = start + sweep * fraction;
        p.add(Shape::line(
            arc(center, 34., start, stop),
            Stroke::new(7_f32, accent),
        ));
    }
    p.text(
        center - vec2(0., 5.),
        Align2::CENTER_CENTER,
        rpm.map_or_else(|| "—".into(), |v| v.to_string()),
        FontId::proportional(20.),
        super::FG,
    );
    p.text(
        center + vec2(0., 12.),
        Align2::CENTER_CENTER,
        "RPM",
        FontId::proportional(10.),
        super::DIM,
    );
    p.text(
        pos2(center.x, rect.bottom() + 4.),
        Align2::CENTER_BOTTOM,
        format!(
            "Fan {}  /  {}",
            index + 1,
            max.map_or_else(|| "—".into(), |v| v.to_string())
        ),
        FontId::proportional(12.),
        super::DIM,
    );
}
fn slider(ui: &mut Ui, value: &mut i32, limit: Limit, accent: Color32, enabled: bool) {
    let width = (ui.available_width() - 5.).max(84.);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.), Sense::click_and_drag());
    if enabled && (response.dragged() || response.clicked()) {
        if let Some(pointer) = response.interact_pointer_pos() {
            let fraction = ((pointer.x - rect.left()) / rect.width()).clamp(0., 1.);
            let raw = limit.min as f32 + fraction * (limit.max - limit.min) as f32;
            if limit.step <= 0 {
                *value = [limit.min, limit.default, limit.current, limit.max]
                    .into_iter()
                    .filter(|v| limit.allows(*v))
                    .min_by(|a, b| ((*a as f32 - raw).abs()).total_cmp(&(*b as f32 - raw).abs()))
                    .unwrap_or(limit.current);
            } else {
                let step = limit.step;
                *value = (limit.min
                    + (((raw - limit.min as f32) / step as f32).round() as i32) * step)
                    .clamp(limit.min, limit.max);
            }
        }
    }
    let p = ui.painter();
    let y = rect.center().y;
    let fraction = if limit.max > limit.min {
        (*value - limit.min) as f32 / (limit.max - limit.min) as f32
    } else {
        0.
    };
    let end = pos2(rect.left() + rect.width() * fraction, y);
    p.line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(4_f32, Color32::from_gray(47)),
    );
    p.line_segment(
        [pos2(rect.left(), y), end],
        Stroke::new(
            4_f32,
            if enabled {
                accent
            } else {
                accent.gamma_multiply(0.78)
            },
        ),
    );
    p.circle_filled(
        end,
        7.,
        if enabled {
            accent
        } else {
            accent.gamma_multiply(0.78)
        },
    );
    p.circle_filled(end, 3., Color32::WHITE);
}
fn setting(
    ui: &mut Ui,
    state: &mut Snapshot,
    index: usize,
    preview: bool,
    enabled: bool,
    busy: bool,
    accent: Color32,
) {
    let (label, unit) = ROWS[index];
    let Some(limit) = state.limits[index] else {
        ui.label(format!("{label}   —"));
        ui.add_space(18.);
        return;
    };
    let id = Id::new(("setting", index, limit.current, preview));
    let mut value = ui
        .data_mut(|d| d.get_temp::<i32>(id))
        .unwrap_or(limit.current);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(15.).color(super::DIM));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{value} {unit}"))
                    .size(15.)
                    .color(super::FG),
            );
        });
    });
    ui.horizontal(|ui| {
        if index == 9 {
            let mut full = value == 1;
            if ui
                .add_enabled(
                    enabled && !busy,
                    Checkbox::new(&mut full, "Fans at full speed"),
                )
                .changed()
            {
                value = full as i32;
            }
        } else {
            slider(ui, &mut value, limit, accent, enabled && !busy);
        }
        ui.data_mut(|d| d.insert_temp(id, value));
    });
    ui.add_space((ui.ctx().screen_rect().height() * 0.095 - 47.).clamp(9., 42.));
}
pub fn overlay_control(ui: &mut Ui, preview: bool) {
    if preview {
        return;
    }
    for (session, title) in
        OVERLAYS
            .iter()
            .zip(["Lenovo Hotkeys", "Lenovo Vantage", "ImController"])
    {
        ui.push_id(title, |ui| {
            let (status, busy, message) = {
                let state = session.lock().unwrap();
                (state.state, state.busy, state.message)
            };
            ui.add_space(12.);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).strong());
                if status == 1 && ui.add_enabled(!busy, Button::new("Turn off…")).clicked() {
                    session.lock().unwrap().confirm = true;
                }
                if status == 2 && ui.add_enabled(!busy, Button::new("Restore")).clicked() {
                    let mut state = session.lock().unwrap();
                    state.pending = 2;
                    state.busy = true;
                    state.message = "Restoring…";
                }
                ui.weak(match status {
                    1 => "On",
                    2 => "Off",
                    3 => "Disabled elsewhere",
                    _ => "Unavailable",
                });
            });
            if !message.is_empty() {
                ui.label(message);
            }
            let mut open = session.lock().unwrap().confirm;
            if open {
                Window::new(format!("Turn off {title}?"))
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        ui.label(format!(
                            "LOQ-Verse will stop and disable the {title} service."
                        ));
                        ui.label(
                    "Fn shortcuts, Lenovo utilities and hardware features may stop working.",
                );
                        ui.label("You can restore the service here at any time.");
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                open = false;
                            }
                            if ui.button("Disable service").clicked() {
                                let mut state = session.lock().unwrap();
                                state.pending = 1;
                                state.busy = true;
                                state.message = "Turning off…";
                                open = false;
                            }
                        });
                    });
                session.lock().unwrap().confirm = open;
            }
        });
    }
}
pub fn show(ui: &mut Ui, preview: bool, custom: bool, accent: Color32) -> bool {
    let page_width = ui.max_rect().width();
    let bounds = ui.max_rect();

    let demo_id = Id::new("preview power settings");
    let (mut state, busy, message) = if preview {
        (
            ui.data_mut(|d| d.get_temp::<Snapshot>(demo_id))
                .or_else(|| Some(demo())),
            false,
            "",
        )
    } else {
        let session = SESSION.lock().unwrap();
        (session.snapshot.clone(), session.busy, session.message)
    };
    let available = state.is_some();
    let state = state.get_or_insert_with(Default::default);
    let writable = if preview { custom } else { state.writable };
    let mut switch = false;
    ScrollArea::vertical().show(ui, |ui| {
        Frame::NONE.inner_margin(28).show(ui, |ui| {
            ui.set_width((page_width - 56.).max(300.));
            let width = ui.available_width();
            let (hero, _) = ui.allocate_exact_size(
                vec2(width, (bounds.height() * 0.24).clamp(132., 218.)),
                Sense::hover(),
            );
            let p = ui.painter();
            p.text(
                hero.min + vec2(0., 26.),
                Align2::LEFT_CENTER,
                "Power & fans",
                FontId::proportional(36.),
                super::FG,
            );
            p.text(
                hero.min + vec2(0., 59.),
                Align2::LEFT_CENTER,
                if writable {
                    "Custom mode  ·  Firmware controls ready"
                } else if available && state.limits.iter().all(Option::is_none) {
                    "Custom controls unavailable on this firmware"
                } else if !available {
                    "Waiting for the installed helper…"
                } else {
                    "Select Custom mode on AC power to edit settings"
                },
                FontId::proportional(14.),
                super::DIM,
            );

            ui.spacing_mut().item_spacing.x = 32.;
            ui.columns(2, |columns| {
                for (col, range) in [0..5, 5..9].into_iter().enumerate() {
                    let ui = &mut columns[col];
                    ui.style_mut().spacing.item_spacing = vec2(8., 4.);
                    ui.label(
                        RichText::new(if col == 0 { "CPU" } else { "GPU" })
                            .size(17.)
                            .strong(),
                    );
                    ui.add_space(14.);
                    for index in range {
                        setting(ui, state, index, preview, writable, busy, accent);
                    }
                }
            });
            ui.add_space(12.);
            let compact = width < 820.;
            let mut changes = Vec::new();
            let fan_id = Id::new((
                "setting",
                9usize,
                state.limits[9].map_or(0, |l| l.current),
                preview,
            ));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                for i in 0..2 {
                    gauge(ui, i, state.rpm[i], state.max_rpm[i], accent);
                }
                if let Some(l) = state.limits[9] {
                    let mut full = ui
                        .data_mut(|d| d.get_temp::<i32>(fan_id))
                        .unwrap_or(l.current)
                        == 1;
                    if ui
                        .add_enabled(
                            writable && !busy,
                            Checkbox::new(&mut full, "Fans at full speed"),
                        )
                        .changed()
                    {
                        ui.data_mut(|d| d.insert_temp(fan_id, full as i32));
                    }
                }
                for (i, opt) in state.limits.iter().enumerate() {
                    if let Some(l) = opt {
                        let id = Id::new(("setting", i, l.current, preview));
                        if let Some(v) = ui.data_mut(|d| d.get_temp::<i32>(id)) {
                            if v != l.current && l.allows(v) {
                                changes.push((i as u8, v, l.current));
                            }
                        }
                    }
                }
                let button = |label: &str| {
                    Button::new(label.to_owned())
                        .min_size(vec2(if compact { 82. } else { 114. }, 43.))
                        .corner_radius(9.)
                        .fill(Color32::from_gray(29))
                };
                if !writable {
                    switch = ui
                        .add_enabled(
                            available && state.limits.iter().any(Option::is_some),
                            button("Switch to Custom"),
                        )
                        .clicked();
                }
                if ui
                    .add_enabled(writable && !busy, button("Reset to default"))
                    .clicked()
                {
                    for (i, opt) in state.limits.iter().enumerate() {
                        if let Some(l) = opt {
                            if l.allows(l.default) {
                                ui.data_mut(|d| {
                                    d.insert_temp(
                                        Id::new(("setting", i, l.current, preview)),
                                        l.default,
                                    )
                                });
                            }
                        }
                    }
                } else if ui
                    .add_enabled(writable && !busy && !changes.is_empty(), button("Apply"))
                    .clicked()
                {
                    if preview {
                        for &(i, v, _) in &changes {
                            state.limits[i as usize].as_mut().unwrap().current = v;
                        }
                    } else {
                        let mut session = SESSION.lock().unwrap();
                        session.busy = true;
                        session.message = "Applying…";
                        session.pending = changes.clone().into();
                    }
                    for (i, _, old) in changes {
                        ui.data_mut(|d| {
                            d.remove::<i32>(Id::new(("setting", i as usize, old, preview)))
                        });
                    }
                }
            });
            if !message.is_empty() {
                ui.colored_label(accent, message);
            }
        });
    });
    if preview {
        ui.data_mut(|d| d.insert_temp(demo_id, state.clone()));
    }
    switch
}
pub fn background(ui: &Ui, bounds: Rect, accent: Color32, ring: bool) {
    let p = ui.painter().with_clip_rect(bounds);
    p.rect_filled(bounds, 0., Color32::from_rgb(14, 15, 17));
    let glow = bounds;
    let mut mesh = Mesh::default();
    for row in 0..=24 {
        for col in 0..=40 {
            let x = col as f32 / 40.;
            let y = row as f32 / 24.;
            let d = (x - 0.54).powi(2) * 6. + y * y * 3.;
            let strength = (0.36 * (-d * 3.).exp() + 0.16 * (-d).exp())
                * if accent == Color32::WHITE { 0.48 } else { 1. };
            mesh.colored_vertex(
                glow.min + glow.size() * vec2(x, y),
                accent.gamma_multiply(strength),
            );
            if row > 0 && col > 0 {
                let i = row * 41 + col;
                mesh.add_triangle(i - 42, i - 41, i);
                mesh.add_triangle(i - 42, i, i - 1);
            }
        }
    }
    let bg = ui.painter().with_clip_rect(bounds);
    bg.add(mesh);
    if !ring {
        return;
    }
    for n in 0..3 {
        let pts = arc(
            bounds.center_top() + vec2(0., -4.),
            34.,
            n as f32 * 2.094 - 0.49,
            n as f32 * 2.094 + 1.49,
        );
        bg.add(Shape::line(pts, Stroke::new(15_f32, accent)));
    }
}
pub fn current() -> (Snapshot, bool, &'static str) {
    let s = SESSION.lock().unwrap();
    (s.snapshot.clone().unwrap_or_default(), s.busy, s.message)
}
pub fn change(index: usize, value: i32, baseline: i32) {
    let mut s = SESSION.lock().unwrap();
    if !s.busy {
        s.pending
            .push_back((crate::tune_wire::OFFSET + index as u8, value, baseline));
        s.busy = true;
        s.message = "Applying…";
        crate::sensors::win::wake();
    }
}
pub fn has_pending() -> bool {
    !SESSION.lock().unwrap().pending.is_empty()
}
