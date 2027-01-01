use eframe::egui::*;
#[derive(Default)]
struct Session {
    checked: bool,
    last_poll: Option<std::time::Instant>,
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
    let request = {
        let mut s = SESSION.lock().unwrap();
        if s.pending.is_none()
            && s.state.testing
            && s.last_poll.is_none_or(|t| t.elapsed().as_secs() >= 1)
        {
            s.pending = Some((crate::uv_wire::CHECK, 0, 0));
            s.busy = true;
        }
        s.pending.take()
    };
    if let Some(request) = request {
        let state = read(request).unwrap_or_else(|| crate::uv_wire::State {
            message: "Updated installed helper required. Install this build and refresh.".into(),
            ..Default::default()
        });
        let mut session = SESSION.lock().unwrap();
        session.last_poll = Some(std::time::Instant::now());
        session.state = state;
        session.busy = false;
    }
}
pub fn tools(ctx: &Context) -> Option<crate::conflicts::Tools> {
    let id = Id::new("active tuning tools");
    type Check = (std::time::Instant, Option<crate::conflicts::Tools>);
    if let Some((at, result)) = ctx.data_mut(|d| d.get_temp::<Check>(id)) {
        if at.elapsed().as_secs() < 4 {
            return result;
        }
    }
    let result = crate::conflicts::scan();
    ctx.data_mut(|d| d.insert_temp(id, (std::time::Instant::now(), result)));
    result
}
pub fn tools_panel(ui: &mut Ui, accent: Color32) {
    let Some(t) = tools(ui.ctx()) else {
        ui.colored_label(
            crate::DIM,
            "Process scan unavailable. Voltage editing locked.",
        );
        return;
    };
    for (name, running, role) in [
        ("ThrottleStop", t.throttle_stop, "CPU offsets"),
        ("Intel XTU", t.xtu, "CPU offsets"),
        (
            "MSI Afterburner",
            t.afterburner,
            "GPU clocks and CPU voltage",
        ),
        ("Legion Toolkit", t.toolkit, "Power profiles"),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            ui.colored_label(
                if running { accent } else { super::DIM },
                if running { "Detected" } else { "Not detected" },
            );
            ui.colored_label(crate::DIM, role);
        });
    }
    ui.colored_label(crate::DIM, "Close competing tools in their own interface. Detection checks common process names and cannot confirm who changed a setting.");
}
pub fn show(ui: &mut Ui, demo: bool, accent: Color32) {
    if demo {
        ui.colored_label(
            crate::DIM,
            "Demo · Voltage controls require verified live hardware.",
        );
        return;
    }
    if !SESSION.lock().unwrap().checked {
        queue((255, 0, 0));
    }
    let (state, busy) = {
        let s = SESSION.lock().unwrap();
        (s.state.clone(), s.busy)
    };
    if state.testing {
        ui.colored_label(accent, &state.message);
        if ui
            .add_enabled(!busy, Button::new("Stop and restore previous offset"))
            .clicked()
        {
            queue((crate::uv_wire::CANCEL, 0, 0));
        }
        return;
    }
    let detected = tools(ui.ctx());
    let locked = detected.is_none_or(|t| t.voltage_locked());
    let key = Id::new("enable voltage edits");
    let mut edit = ui.data_mut(|d| d.get_temp::<bool>(key)).unwrap_or(false) && !locked;
    if locked {
        ui.colored_label(
            accent,
            if detected.is_some_and(|t| t.afterburner) {
                "Exit MSI Afterburner to unlock voltage controls, then check support again."
            } else {
                "Read only · Check ThrottleStop or Intel XTU in Services."
            },
        );
    }

    let supported = state.offsets.iter().any(Option::is_some);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!busy, Button::new("Check support"))
            .clicked()
        {
            ui.data_mut(|d| {
                d.remove::<(std::time::Instant, Option<crate::conflicts::Tools>)>(Id::new(
                    "active tuning tools",
                ))
            });
            edit = false;
            queue((255, 0, 0));
        }
        if !supported && state.message.contains("PawnIO") {
            ui.hyperlink_to("Get the optional PawnIO driver", "https://pawnio.eu/");
        }
        if busy {
            ui.label("Checking…");
        }
    });
    if !busy && !state.message.is_empty() && !state.message.starts_with("Voltage mailbox available")
    {
        ui.label(&state.message);
    }
    if locked || !supported {
        ui.data_mut(|d| {
            d.remove::<bool>(key);
            d.remove::<(u8, i32, i32)>(Id::new("voltage confirmation"));
        });
        return;
    }
    ui.label("0 mV means no reduction. A more negative number lowers voltage further.");
    ui.colored_label(
        crate::DIM,
        "The core setting affects all cores together. Keep cache unchanged if unsure.",
    );
    ui.add_enabled(
        !busy,
        Checkbox::new(&mut edit, "I’ve saved my work. Enable voltage changes."),
    );
    ui.data_mut(|d| d.insert_temp(key, edit));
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
                ui.strong(["All CPU cores", "CPU cache"][index]);
                ui.label(format!("Now {:.1} mV", *current as f64 * 1000. / 1024.));
                ui.add_enabled(
                    edit && !busy,
                    Slider::new(&mut mv, -80..=0).step_by(5.).suffix(" mV"),
                );
                if ui
                    .add_enabled(
                        edit && !busy && crate::uv_wire::units(mv) != Some(*current),
                        Button::new("Test or apply…"),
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
                    .add_enabled(edit && !busy && *current != 0, Button::new("Reset to 0…"))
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
    ui.colored_label(
        crate::DIM,
        "Changes replace existing offsets. LOQVerse won’t reapply them at startup.",
    );
    let confirm = Id::new("voltage confirmation");
    if !edit {
        ui.data_mut(|d| d.remove::<(u8, i32, i32)>(confirm));
        return;
    }
    if let Some(request) = ui.data_mut(|d| d.get_temp::<(u8, i32, i32)>(confirm)) {
        Window::new("Review voltage change")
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

                ui.set_max_width(470.);
                if crate::uv_wire::units(request.1).is_some_and(|t|t<request.2){
                  ui.separator();
                  ui.label("Try it first. A short CPU test runs for 30 seconds and attempts to restore your previous setting automatically.");
                  ui.label("A crash can prevent recovery. Passing this test doesn’t guarantee stability.");
                  if ui.add_enabled(!busy,Button::new("Test for 30 s and restore")).clicked(){
                   queue((request.0+crate::uv_wire::TEST,request.1,request.2));
                   ui.data_mut(|d|d.remove::<(u8,i32,i32)>(confirm));
                  }
                  ui.separator();
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, Button::new(if request.1==0{"Reset to 0 mV"}else{"Apply without automatic reset"})).clicked() {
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
