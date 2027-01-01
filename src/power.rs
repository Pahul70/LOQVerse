use crate::{monitor, panels::card, sensors::Sample, DIM, FG};
use eframe::egui::*;
use std::{collections::VecDeque, time::Instant};

struct Reading {
    label: String,
    current: Option<f32>,
    low: f32,
    high: f32,
    sum: f64,
    count: u64,
}
impl Reading {
    fn record(&mut self, w: f32) {
        self.current = Some(w);
        self.low = self.low.min(w);
        self.high = self.high.max(w);
        self.sum += w as f64;
        self.count += 1;
    }
    fn values(&self) -> [Option<f32>; 4] {
        [
            self.current,
            Some(self.low),
            Some(self.high),
            Some((self.sum / self.count as f64) as f32),
        ]
    }
}

#[derive(Default)]
pub struct View {
    rows: Vec<Reading>,
    last: Option<Instant>,
    demo_value: Option<f32>,
}

impl View {
    fn add(&mut self, label: &str, value: Option<f32>) {
        let Some(w) = value.filter(|w| w.is_finite()) else {
            return;
        };
        if let Some(row) = self.rows.iter_mut().find(|r| r.label == label) {
            row.record(w);
        } else if self.rows.len() < 256 {
            let mut row = Reading {
                label: label.into(),
                current: None,
                low: w,
                high: w,
                sum: 0.,
                count: 0,
            };
            row.record(w);
            self.rows.push(row);
        }
    }

    fn update(&mut self, s: Sample, b: &monitor::Stats) {
        if b.observed == self.last && (b.observed.is_some() || self.demo_value == s.system) {
            return;
        }
        self.last = b.observed;
        self.demo_value = s.system;
        for r in &mut self.rows {
            r.current = None;
        }
        self.add("Whole laptop", s.system);
        self.add("Adapter input", s.input);
        self.add("CPU package", s.metrics[0][2]);
        self.add("Discrete GPU", s.metrics[1][2]);
        self.add("Battery flow", b.rate);
        let mut seen = std::collections::HashMap::new();
        for (name, w) in &b.power {
            let n = seen.entry(name).or_insert(0);
            *n += 1;
            if *n == 1 {
                self.add(name, Some(*w));
            } else {
                self.add(&format!("{name}  #{n}"), Some(*w));
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, data: &VecDeque<Sample>, a: Color32, demo: bool) {
        let s = data.back().copied().unwrap_or_default();
        let b = if demo {
            monitor::Stats::default()
        } else {
            monitor::live()
        };
        self.update(s, &b);
        ScrollArea::vertical().auto_shrink([false,true]).id_salt("power monitor").show(ui, |ui| {
            Frame::NONE.inner_margin(26.).show(ui, |ui| {
                ui.set_width((ui.available_width()-12.).max(250.));
                ui.horizontal(|ui| {
                    ui.heading(RichText::new("Power").monospace().size(32.).color(FG));
                    ui.colored_label(a, match (demo, s.online) {
                        (true, _) => "Demo", (_, Some(true)) => "AC connected",
                        (_, Some(false)) => "On battery", _ => "Source unknown"
                    });
                });
                ui.add_space(14.);
                summary(ui, s, data, a, demo);
                card(ui, "Power sensors", a, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(DIM,"Watts recorded on this page. Some sensors overlap.");
                        if ui.button("Reset statistics").clicked() {
                            *self = Self::default();
                            self.update(s, &b);
                        }
                    });
                    ui.add_space(8.);
                    self.table(ui, a);
                    if self.rows.is_empty() { ui.label("Waiting for sensor readings…"); }
                    ui.add_space(8.);
                    ui.colored_label(DIM, "Positive battery flow means charging. Some parts, like the screen and fans, may lack individual meters.");
                });
            });
        });
    }
    fn table(&self, ui: &mut Ui, a: Color32) {
        ScrollArea::horizontal()
            .id_salt("watt columns")
            .show(ui, |ui| {
                ui.set_min_width(530.);
                let width = ui.available_width().max(530.);
                let col = (width * 0.14).clamp(78., 165.);
                let left = width - 4. * col;
                let line = |ui: &mut Ui, name: &str, values: [String; 4], head: bool| {
                    let (r, _) = ui.allocate_exact_size(vec2(width, 36.), Sense::hover());
                    ui.put(
                        Rect::from_min_size(r.min, vec2(left, r.height())),
                        Label::new(RichText::new(name).color(if head { DIM } else { FG }))
                            .halign(Align::Min)
                            .truncate(),
                    );
                    for (i, text) in values.into_iter().enumerate() {
                        let color = if head || text == "—" {
                            DIM
                        } else if i == 0 {
                            a
                        } else {
                            FG
                        };
                        ui.painter().text(
                            pos2(r.left() + left + col * (i + 1) as f32 - 7., r.center().y),
                            Align2::RIGHT_CENTER,
                            text,
                            FontId::monospace(15.),
                            color,
                        );
                    }
                    ui.painter().hline(
                        r.x_range(),
                        r.bottom(),
                        Stroke::new(1_f32, Color32::from_gray(38)),
                    );
                };
                line(
                    ui,
                    "Sensor",
                    ["Now", "Min", "Max", "Avg"].map(String::from),
                    true,
                );
                for r in &self.rows {
                    line(
                        ui,
                        &r.label,
                        r.values()
                            .map(|w| w.map_or_else(|| "—".into(), |v| format!("{v:.1}"))),
                        false,
                    );
                }
            });
    }
}
fn summary(ui: &mut Ui, s: Sample, data: &VecDeque<Sample>, a: Color32, demo: bool) {
    card(ui, "System draw", a, |ui| {
        let width = ui.available_width();
        let summary = |ui: &mut Ui| {
            let (label, size) = s.system.map_or(("Unavailable".to_owned(), 24.), |w| {
                (format!("{w:.1} W"), 42.)
            });
            ui.label(RichText::new(label).size(size).color(a));
            ui.colored_label(
                DIM,
                if s.system.is_some() {
                    s.system_source
                } else {
                    "No live system reading"
                },
            );
            ui.add_space(8.);
            if demo || s.online == Some(false) {
                ui.label(if demo {
                    "Simulated readings"
                } else {
                    "Running on battery"
                });
            } else {
                ui.label(s.input.map_or_else(
                    || "Adapter input unavailable".into(),
                    |w| format!("Adapter input   {w:.1} W"),
                ));
            }
        };
        if width >= 600. {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(vec2(270., 118.), Layout::top_down(Align::Min), summary);
                ui.vertical(|ui| chart(ui, data, a));
            });
        } else {
            summary(ui);
            chart(ui, data, a);
        }
        ui.add_space(6.);
        ui.colored_label(
            DIM,
            "System draw tracks laptop use. Charging can increase adapter input.",
        );
    });
}

fn chart(ui: &mut Ui, data: &VecDeque<Sample>, a: Color32) {
    let peak = data.iter().filter_map(|s| s.system).fold(0_f32, f32::max);
    if peak == 0. {
        ui.label("Waiting for system power samples…");
        return;
    }
    ui.colored_label(DIM, format!("Recent system power   /   Peak {peak:.1} W"));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 88.), Sense::hover());
    let p = ui.painter_at(r);
    for y in [r.top() + 1., r.center().y, r.bottom() - 1.] {
        p.hline(r.x_range(), y, Stroke::new(1_f32, Color32::from_gray(45)));
    }
    let scale = (peak / 10.).ceil() * 10.;
    let mut last = None;
    for (i, s) in data.iter().rev().enumerate() {
        let Some(w) = s.system else {
            last = None;
            continue;
        };
        let pos = pos2(
            r.right() - 3. - i as f32 * (r.width() - 6.) / 60.,
            r.bottom() - 3. - w / scale * (r.height() - 6.),
        );
        if let Some(prev) = last {
            p.line_segment([prev, pos], Stroke::new(2_f32, a));
        }
        if i == 0 {
            p.circle_filled(pos, 3., a);
        }
        last = Some(pos);
    }
}

#[test]
fn power_statistics_count_samples_not_frames() {
    let mut page = View::default();
    let mut stats = monitor::Stats {
        observed: Some(Instant::now()),
        ..Default::default()
    };
    let mut s = Sample {
        system: Some(55.),
        ..Default::default()
    };
    page.update(s, &stats);
    page.update(s, &stats);
    stats.observed = stats
        .observed
        .map(|t| t + std::time::Duration::from_secs(1));
    s.system = Some(45.);
    page.update(s, &stats);
    assert_eq!(
        page.rows[0].values(),
        [Some(45.), Some(45.), Some(55.), Some(50.)]
    );
    stats.observed = stats
        .observed
        .map(|t| t + std::time::Duration::from_secs(1));
    s.system = None;
    page.update(s, &stats);
    assert_eq!(page.rows[0].current, None);
}
