use crate::{
    monitor::{self, Stats},
    navigation::Page,
    sensors::Sample,
    settings::Settings,
    tune_wire::Snapshot,
    tuning, DIM, FG,
};
use eframe::egui::*;
fn val<T: std::fmt::Display>(v: Option<T>, unit: &str) -> String {
    v.map(|v| format!("{v}{unit}")).unwrap_or("—".into())
}
fn number(v: Option<f32>, unit: &str) -> String {
    val(v.map(|v| format!("{v:.1}")), unit)
}
fn temp(v: Option<f32>, f: bool) -> String {
    number(
        v.map(|v| if f { v * 1.8 + 32. } else { v }),
        if f { " °F" } else { " °C" },
    )
}
pub(crate) fn card(ui: &mut Ui, title: &str, a: Color32, body: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(Color32::from_rgb(10, 12, 15))
        .stroke(Stroke::new(1_f32, Color32::from_rgb(39, 43, 50)))
        .corner_radius(4.)
        .inner_margin(15.)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            crate::tuning::section(ui, title, a);
            ui.add_space(7.);
            body(ui);
        });
    ui.add_space(7.);
}
fn row(ui: &mut Ui, label: &str, value: String) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(label).color(DIM));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).color(FG));
        });
    });
}
pub fn control(ui: &mut Ui, s: &Snapshot, i: usize, title: &str, options: &[&str], enabled: bool) {
    let Some(current) = s.platform.controls[i] else {
        return;
    };
    if current < 0 || current as usize >= options.len() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(title);
        ui.add_enabled_ui(enabled, |ui| {
            let mut v = current;
            ComboBox::from_id_salt(("control", i))
                .selected_text(options[v as usize])
                .show_ui(ui, |ui| {
                    for (n, text) in options.iter().enumerate() {
                        ui.selectable_value(&mut v, n as i32, *text);
                    }
                });
            if v != current {
                tuning::change(i, v, current);
            }
        });
    });
}
fn power(s: Sample, b: &Stats) -> String {
    match (s.online, b.charging) {
        (Some(true), Some(true)) => "Connected · charging",
        (Some(true), Some(false)) => "Connected · not charging",
        (Some(true), _) => "AC connected",
        (Some(false), _) => "On battery",
        _ => "Power state unavailable",
    }
    .into()
}
fn battery_rows(s: Sample, b: &Stats, t: &Snapshot, f: bool) -> Vec<(&'static str, String)> {
    let health = b.full.zip(b.design).map(|(x, y)| 100. * x / y);
    vec![
        ("Power", power(s, b)),
        ("Charge", number(b.percent, " %")),
        ("Temperature", temp(t.platform.battery_temp, f)),
        ("Battery flow", number(b.rate, " W")),
        ("Minimum flow", number(b.low, " W")),
        ("Maximum flow", number(b.high, " W")),
        ("Voltage", number(b.volts, " V")),
        (
            "Current",
            number(b.rate.zip(b.volts).map(|(r, v)| r / v), " A"),
        ),
        ("Remaining", number(b.capacity, " Wh")),
        ("Full charge", number(b.full, " Wh")),
        ("Design", number(b.design, " Wh")),
        ("Health", number(health, " %")),
        ("Wear", number(health.map(|h| (100. - h).max(0.)), " %")),
        ("Cycles", val(b.cycles, "")),
        (
            "Observed on battery",
            val(b.since.map(|t| t.elapsed().as_secs() / 60), " min"),
        ),
        ("Manufactured", val(t.platform.dates[0].clone(), "")),
        ("First use", val(t.platform.dates[1].clone(), "")),
    ]
}
fn tiles(ui: &mut Ui, s: Sample, b: &Stats, t: &Snapshot, a: Color32, f: bool) {
    let mem = s.memory.map(|(u, n)| u / n * 100.);
    let vram = b.vram.map(|(u, n)| u as f32 / n as f32 * 100.);
    let data = [
        (
            "CPU",
            s.metrics[0][0],
            vec![
                ("Clock", val(b.cpu_mhz, " MHz")),
                ("Fan 1", val(t.rpm[0], " rpm")),
                ("Core", temp(s.metrics[0][1], f)),
                ("Power", number(s.metrics[0][2], " W")),
            ],
        ),
        (
            "GPU",
            s.metrics[1][0],
            vec![
                ("Clock", val(b.gpu_mhz, " MHz")),
                ("Fan 2", val(t.rpm[1], " rpm")),
                ("Core", temp(s.metrics[1][1], f)),
                ("Power", number(s.metrics[1][2], " W")),
                ("VRAM", number(vram, " %")),
                ("Memory", temp(b.vram_temp, f)),
            ],
        ),
        (
            "Board",
            b.percent,
            vec![
                ("Board", temp(t.platform.board.map(|n| n as f32), f)),
                ("Battery", temp(t.platform.battery_temp, f)),
                ("Flow", number(b.rate, " W")),
                ("System power", number(s.system, " W")),
            ],
        ),
        (
            "RAM",
            mem,
            vec![
                ("Used", number(s.memory.map(|v| v.0), " GiB")),
                ("Total", number(s.memory.map(|v| v.1), " GiB")),
                ("Memory", temp(b.ram_temp, f)),
                ("System", temp(s.temp, f)),
                ("Disk 2", temp(b.extra_disk, f)),
            ],
        ),
    ];
    let cols = if ui.available_width() > 820. { 4 } else { 2 };
    for chunk in data.chunks(cols) {
        ui.columns(cols, |columns| {
            for (col, (name, reading, rows)) in columns.iter_mut().zip(chunk) {
                card(col, name, a, |ui| {
                    ui.set_min_height(185.);
                    ui.label(
                        RichText::new(number(*reading, " %"))
                            .monospace()
                            .size(26.)
                            .color(FG),
                    );
                    ui.small(if *name == "Board" {
                        "Battery charge"
                    } else {
                        "Utilization"
                    });
                    if let Some(v) = reading {
                        ui.add(
                            ProgressBar::new((v / 100.).clamp(0., 1.))
                                .fill(a)
                                .desired_height(4.),
                        );
                    }
                    ui.add_space(5.);
                    for (label, v) in rows {
                        row(ui, label, v.clone());
                    }
                });
            }
        });
    }
}
fn battery(ui: &mut Ui, s: Sample, b: &Stats, t: &Snapshot, a: Color32, f: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.), Sense::hover());
    let p = ui.painter();
    let origin = r.left_center();
    let shape = Rect::from_center_size(origin + vec2(47., 0.), vec2(88., 44.));
    p.rect_stroke(shape, 10., Stroke::new(3_f32, FG), StrokeKind::Inside);
    p.rect_filled(
        Rect::from_center_size(origin + vec2(96., 0.), vec2(5., 15.)),
        2.,
        FG,
    );
    if let Some(v) = b.percent {
        let mut fill = shape.shrink(7.);
        fill.max.x = fill.min.x + fill.width() * v / 100.;
        p.rect_filled(fill, 4., a);
    }
    p.text(
        origin + vec2(122., -12.),
        Align2::LEFT_CENTER,
        val(b.percent.map(|v| v as u32), "%"),
        FontId::monospace(38.),
        FG,
    );
    p.text(
        origin + vec2(123., 18.),
        Align2::LEFT_CENTER,
        power(s, b),
        FontId::proportional(15.),
        DIM,
    );
    let rows = battery_rows(s, b, t, f);
    ui.columns(2, |cols| {
        for (i, title) in ["Live readings", "Capacity & lifespan"].iter().enumerate() {
            card(&mut cols[i], title, a, |ui| {
                for (name, v) in if i == 0 { &rows[2..9] } else { &rows[9..] } {
                    row(ui, name, v.clone());
                    ui.add_space(5.);
                }
            });
        }
    });
    ui.colored_label(crate::DIM, "Positive watts mean charging. Negative watts mean discharging. Extremes cover this monitoring session.");
}
fn report(s: Sample, b: &Stats, t: &Snapshot, f: bool) -> Vec<(String, String)> {
    let mut lines = vec![("LOQ-Verse".into(), env!("CARGO_PKG_VERSION").into())];
    if let Some(hw) = crate::sensors::win::IDENTITY.get() {
        for (k, v) in [
            ("LOQ model", &hw.model),
            ("CPU", &hw.cpu),
            ("GPU", &hw.gpu),
            ("System drive", &hw.drive),
        ] {
            lines.push((k.into(), v.clone()));
        }
    }
    lines.extend(b.inventory.clone());
    for (i, n) in ["CPU", "GPU"].iter().enumerate() {
        lines.extend([
            (format!("{n} utilization"), number(s.metrics[i][0], " %")),
            (format!("{n} temperature"), temp(s.metrics[i][1], f)),
            (format!("{n} watts"), number(s.metrics[i][2], " W")),
            (format!("Fan {}", i + 1), val(t.rpm[i], " rpm")),
            (
                format!("Fan {} source", i + 1),
                if t.fan_source[i].is_empty() {
                    "Unavailable".into()
                } else {
                    t.fan_source[i].clone()
                },
            ),
            (format!("Fan {} maximum", i + 1), val(t.max_rpm[i], " rpm")),
        ]);
    }
    lines.extend([
        (
            "Thermal mode".into(),
            val(
                s.mode
                    .map(|m| ["Quiet", "Balanced", "Performance", "Custom"][m]),
                "",
            ),
        ),
        (
            "Keyboard".into(),
            if monitor::RGB.get() == Some(&true) {
                "4-zone RGB"
            } else if t.platform.controls[3].is_some() {
                "White backlight"
            } else {
                "Unavailable"
            }
            .into(),
        ),
        ("System power".into(), number(s.system, " W")),
        (
            "System meter".into(),
            if s.system.is_some() {
                s.system_source.into()
            } else {
                "Unavailable".into()
            },
        ),
        ("Adapter input".into(), number(s.input, " W")),
        (
            "Meter".into(),
            if b.source.is_empty() {
                "No verified input reading".into()
            } else {
                b.source.clone()
            },
        ),
        (
            "LibreHardwareMonitor".into(),
            if b.lhm { "Connected" } else { "Unavailable" }.into(),
        ),
        (
            "Display".into(),
            val(
                crate::display::current().map(|m| format!("{} × {} · {} Hz", m.0, m.1, m.2)),
                "",
            ),
        ),
        ("Drive temperature".into(), temp(s.temp, f)),
        (
            "Custom limits".into(),
            format!("{} detected", t.limits.iter().flatten().count()),
        ),
    ]);
    for (i, n) in [
        "Charging mode",
        "Overnight charging",
        "Always on USB",
        "White keyboard",
        "Flip to start",
        "AC boot",
        "USB-C boot",
        "Overdrive",
        "Custom Fn+Q",
        "Graphics mode",
        "Hybrid policy",
        "Fn Lock",
    ]
    .iter()
    .enumerate()
    {
        lines.push((
            n.to_string(),
            t.platform.controls[i].map_or("Unavailable".into(), |v| format!("Reported · {v}")),
        ));
    }
    lines.extend(
        battery_rows(s, b, t, f)
            .into_iter()
            .map(|(k, v)| (format!("Battery · {k}"), v)),
    );
    lines
}
pub fn export(name: &str, text: &str) -> String {
    let dir = monitor::folder();
    let path = dir.join(name);
    if std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(&path, text))
        .is_ok()
    {
        format!("Saved to {}", path.display())
    } else {
        "Could not write file".into()
    }
}

pub fn show(ui: &mut Ui, page: Page, s: Sample, settings: &mut Settings, a: Color32, demo: bool) {
    let b = monitor::live();
    let (t, busy, msg) = tuning::current();
    let f = settings.fahrenheit;
    let enabled = !busy && !demo;
    let on = &["Off", "On"];
    let section = match page {
        Page::Dashboard => "Dashboard",
        Page::Battery => "Battery",
        Page::Display => "Display",
        Page::Diagnostics => "Diagnostics",
        Page::Keyboard => "Keyboard",
        _ => return,
    };
    let width = ui.available_width();
    ScrollArea::vertical().auto_shrink([false,true]).id_salt(section).show(ui, |ui| {
        Frame::NONE.inner_margin(26.).show(ui, |ui| {
            ui.set_width(width - 62.);
            ui.spacing_mut().item_spacing = vec2(12., 7.);
            ui.visuals_mut().selection.bg_fill = a.gamma_multiply(0.4);
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new(section).monospace().size(32.).color(FG));
                if let Some(hw) = crate::sensors::win::IDENTITY.get() {
                    ui.colored_label(DIM, &hw.model);
                }
                if !demo {
                    ui.colored_label(if s.mode.is_some() { a } else { DIM }, if s.mode.is_some() { "●  Live" } else { "○  Limited" });
                }
            });
            if demo {
                ui.colored_label(crate::DIM, "Demo · Hardware controls unavailable");
            }
            if (settings.notify || msg.contains("unconfirmed")) && !msg.is_empty() {
                ui.colored_label(a, msg);
            }
            ui.add_space(12.);
            match page {
                Page::Dashboard => {
                    tiles(ui, s, &b, &t, a, f);
                    card(ui, "Graphics", a, |ui| {
                        if let Some(hw) = crate::sensors::win::IDENTITY.get() {
                            ui.label(RichText::new(&hw.gpu).size(18.));
                        }
                        row(ui, "Performance state", val(b.pstate.map(|p| format!("P{p}")), ""));

                        row(
                            ui,
                            "Dedicated memory",
                            val(b.vram.map(|(u, total)| format!("{:.1} / {:.1} GiB", u as f32 / 1073741824., total as f32 / 1073741824.)), ""),
                        );

                        crate::graphics::selector(ui, &t.platform, a, enabled, s.online == Some(true), settings.reduced);

                        if ui.checkbox(&mut settings.gpu, "Monitor NVIDIA GPU").changed() {
                            settings.save();
                        }
                        ui.collapsing("Advanced · GPU overclocking",|ui| crate::graphics::clocks(ui, &b, enabled && settings.gpu && settings.advanced, s.online == Some(true),t.platform.gpu_max));

                        ui.colored_label(crate::DIM, "Polling can keep a discrete GPU awake. Turn it off to let Windows manage idle power.");

                        if !demo {
                            crate::windows_settings::settings_link(ui, "Graphics preferences", "ms-settings:display-advancedgraphics");
                        }
                    });
                }
                Page::Battery => battery(ui, s, &b, &t, a, f),
                Page::Display => {
                    if !demo {
                        card(ui, "Display preview", a, |ui| {
                            crate::display::show(ui, a, &b);
                            control(ui, &t, 7, "Panel overdrive", on, enabled);
                        });
                    }
                }
                Page::Keyboard => {
                    crate::keyboard::white_preview(ui,t.platform.controls[3],t.platform.white_max);
                    ui.add_space(16.);
                    card(ui, "Keyboard backlight", a, |ui| {
                        if t.platform.controls[3].is_some() {
                            let names = ["Off", "Low", "High", "Maximum"];
                            control(ui, &t, 3, "White backlight", &names[..=(t.platform.white_max.clamp(1, 3) as usize)], enabled);
                            ui.colored_label(crate::DIM, "Single zone · White backlight across the keyboard");
                        } else {
                            ui.colored_label(crate::DIM, "No supported lighting controller reported. Try Fn + Space for firmware lighting.");
                        }
                    });
                }
                Page::Diagnostics => {
                    let lines = report(s, &b, &t, f);
                    let text = lines.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n");

                    let status = Id::new("diagnostic status");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Export report").clicked() {
                            let v = export("diagnostics.txt", &text);
                            ui.data_mut(|d| d.insert_temp(status, v));
                        }
                        if ui.button("Copy details").clicked() {
                            ui.ctx().copy_text(text);
                            ui.data_mut(|d| d.insert_temp(status, "Copied".to_string()));
                        }
                        if ui.button("Open folder").clicked() {
                            crate::settings::open_folder();
                        }
                    });
                    if let Some(v) = ui.data_mut(|d| d.get_temp::<String>(status)) {
                        ui.label(v);
                    }
                    card(ui, "Compatibility & readings", a, |ui| {
                        Grid::new("diagnostic table")
                            .num_columns(2)
                            .striped(true)
                            .spacing(vec2(22., 10.))
                            .max_col_width((width - 140.) * 0.55)
                            .show(ui, |ui| {
                                for (name, v) in lines {
                                    ui.label(name);
                                    let missing = v == "—" || v.contains("Unavailable") || v.contains("unavailable") || v.starts_with("No verified");
                                    ui.colored_label(if missing { Color32::from_rgb(240, 182, 91) } else { FG }, if missing && v == "—" { "Unavailable".into() } else { v });
                                    ui.end_row();
                                }
                            });
                    });
                    card(ui, "Power sources", a, |ui| {
                        ui.colored_label(crate::DIM, "System power measures laptop use. Adapter input can also include battery charging.");

                        for (n, w) in &b.power {
                            row(ui, n, format!("{w:.1} W"));
                        }
                        if b.power.is_empty() {
                            ui.label("No additional shared sensors detected.");
                        }
                    });
                }
                _ => {}
            }
            if matches!(page, Page::Dashboard | Page::Battery) {
                card(ui, if page == Page::Battery { "Charging & startup" } else { "Other" }, a, |ui| {
                    control(ui, &t, 0, "Battery mode", &["Normal", "Conservation", "Rapid charge"], enabled && b.percent.is_some());

                    control(ui, &t, 1, "Overnight charging", on, enabled && b.percent.is_some());

                    control(ui, &t, 2, "Always on USB", &["Off", "While asleep", "Always"], enabled);

                    control(ui, &t, 5, "Instant boot on AC", on, enabled);
                    control(ui, &t, 6, "Instant boot on USB-C", on, enabled);
                    control(ui, &t, 4, "Flip to start", on, enabled);
                    if t.platform.controls[..7].iter().enumerate().all(|(i, v)| i == 3 || v.is_none()) {
                        ui.colored_label(crate::DIM, "No compatible charging or startup controls reported.");
                    }
                    if !demo {
                        crate::windows_settings::settings_link(ui, "Windows power & battery", "ms-settings:powersleep");
                    }
                });
            }
        });
    });
}
