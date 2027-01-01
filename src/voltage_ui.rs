use eframe::egui::*;
#[derive(Default)]
struct Session {
    checked: bool,
    busy: bool,
    pending: Option<(u8, i32, i32)>,
    state: crate::uv_wire::State,
}
static SESSION: std::sync::LazyLock<std::sync::Mutex<Session>> =
    std::sync::LazyLock::new(|| Default::default());
fn queue(request: (u8, i32, i32)) {
    let mut session = SESSION.lock().unwrap();
    if session.busy {
        return;
    }
    session.busy = true;
    session.checked = true;
    session.pending = Some(request);
    drop(session);
    crate::sensors::win::wake();
}
pub fn pending() -> bool {
    SESSION.lock().unwrap().pending.is_some()
}
pub fn poll(read: impl FnOnce((u8, i32, i32)) -> Option<crate::uv_wire::State>) {
    let request = SESSION.lock().unwrap().pending.take();
    if let Some(request) = request {
        let state = read(request).unwrap_or_else(|| crate::uv_wire::State {
            message: "Updated installed helper required. Install this build and refresh.".into(),
            ..Default::default()
        });
        let mut session = SESSION.lock().unwrap();
        session.state = state;
        session.busy = false;
    }
}
pub fn show(ui: &mut Ui, demo: bool, accent: Color32) {
    if demo {
        ui.weak("Demo · Voltage controls require verified live hardware.");
        return;
    }
    if !SESSION.lock().unwrap().checked {
        queue((255, 0, 0));
    }
    let (state, busy) = {
        let s = SESSION.lock().unwrap();
        (s.state.clone(), s.busy)
    };
    ui.weak("Intel core and cache offsets · Optional signed PawnIO driver");
    ui.horizontal(|ui|{
        if ui.add_enabled(!busy,Button::new("Refresh voltage support")).clicked() {queue((255,0,0));}
        if state.offsets.iter().all(Option::is_none) && state.message.contains("PawnIO") {ui.hyperlink_to("Get official PawnIO","https://pawnio.eu/").on_hover_text("Optional separate driver installation. Use the official signed edition, then Refresh.");}
    });
    if busy {
        ui.weak("Checking voltage mailbox…");
    }
    if !state.message.is_empty() {
        ui.colored_label(accent, &state.message);
    }
    for (index, offset) in state.offsets.iter().enumerate() {
        let Some(current) = offset else {
            continue;
        };
        let id = Id::new(("voltage draft", index, *current));
        let mut mv = ui
            .data_mut(|d| d.get_temp::<i32>(id))
            .unwrap_or_else(|| (*current as f64 * 1000. / 1024.).round().clamp(-80., 0.) as i32);
        ui.push_id(index, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(["CPU core", "CPU cache"][index]);
                ui.label(format!("Current {:.2} mV", *current as f64 * 1000. / 1024.));
                ui.add_enabled(
                    !busy,
                    Slider::new(&mut mv, -80..=0).step_by(5.).suffix(" mV"),
                );
                if ui
                    .add_enabled(
                        !busy && crate::uv_wire::units(mv) != Some(*current),
                        Button::new("Apply…"),
                    )
                    .clicked()
                {
                    ui.data_mut(|d| {
                        d.insert_temp(
                            Id::new("voltage confirmation"),
                            (crate::uv_wire::DOMAINS[index], mv, *current),
                        )
                    });
                }
                if ui
                    .add_enabled(!busy && *current != 0, Button::new("Reset to 0…"))
                    .clicked()
                {
                    ui.data_mut(|d| {
                        d.insert_temp(
                            Id::new("voltage confirmation"),
                            (crate::uv_wire::DOMAINS[index], 0, *current),
                        )
                    });
                }
            });
        });
        ui.data_mut(|d| d.insert_temp(id, mv));
    }
    if state.offsets.iter().any(Option::is_some) {
        ui.weak("Save work before applying. Even a small undervolt can crash Windows. Start with a small change and test stability.");
        ui.weak("Manual changes only. Voltage settings are not saved or reapplied at startup or resume. Other tuning utilities can conflict.");
    }
    let confirm = Id::new("voltage confirmation");
    if let Some(request) = ui.data_mut(|d| d.get_temp::<(u8, i32, i32)>(confirm)) {
        Window::new("Apply CPU voltage offset?")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                ui.label(format!(
                    "{} → {} mV",
                    if request.0 == 0 {
                        "CPU core"
                    } else {
                        "CPU cache"
                    },
                    request.1
                ));
                ui.label("Save your work first. This may freeze or restart the laptop.");
                ui.label("Readback confirms the requested offset, not system stability.");
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, Button::new("Apply offset")).clicked() {
                        queue(request);
                        ui.data_mut(|d| d.remove::<(u8, i32, i32)>(confirm));
                    }
                    if ui.button("Cancel").clicked() {
                        ui.data_mut(|d| d.remove::<(u8, i32, i32)>(confirm));
                    }
                });
            });
    }
}
