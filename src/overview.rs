use super::{chassis, Sample, DIM, FG};
use eframe::egui::*;
use std::f32::consts::TAU;
pub fn show(
    ui: &mut Ui,
    s: Sample,
    m: Option<usize>,
    accent: Color32,
    angle: f32,
    shake: f32,
    t: f64,
) -> Option<usize> {
    let r = ui.max_rect();
    let x = r.width() / 1000.;
    let y = r.height() / 660.;
    let k = x.min(y);
    let at = |a: f32, b: f32| r.min + vec2(a * x, b * y);
    let area = |a, b, c, d| Rect::from_min_max(at(a, b), at(c, d));
    let p = ui.painter().clone();
    let text = |a, b, name: &str, size: f32, col| {
        p.text(
            at(a, b),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(size * k),
            col,
        );
    };
    let card = |r| {
        p.rect(
            r,
            12. * k,
            Color32::from_rgb(17, 18, 21),
            Stroke::new(k, Color32::from_gray(40)),
            StrokeKind::Inside,
        )
    };
    text(38., 40., "Performance overview", 26., FG);
    card(area(36., 86., 964., 352.));
    let bounds = area(508., 86., 941., 349.);
    chassis::draw(&p, bounds, accent);
    let c = at(83., 143.) + vec2((t as f32 * 53.).sin(), 0.) * shake * k * 2.;
    for seg in 0..3 {
        let points = (0..=24)
            .map(|i| {
                c + Vec2::angled(
                    angle + seg as f32 * TAU / 3. + 0.07 + i as f32 * (TAU / 3. - 0.14) / 24.,
                ) * 19.
                    * k
            })
            .collect();
        p.add(Shape::line(points, Stroke::new(5. * k, accent)));
    }
    text(119., 143., "Lenovo LOQ 15IRX9", 20., FG);
    text(
        62.,
        206.,
        m.map(|i| ["Quiet", "Balanced", "Performance", "Custom"][i])
            .unwrap_or("Mode unavailable"),
        39.,
        FG,
    );
    text(64., 252., "Intel Core i5-13450HX", 15., DIM);
    text(64., 280., "GeForce RTX 4050 Laptop GPU", 15., DIM);
    for (i, (name, value, details)) in [
        ("CPU", s.metrics[0][0], metric(s.metrics[0])),
        ("GPU", s.metrics[1][0], metric(s.metrics[1])),
        (
            "Memory",
            s.memory.map(|(u, total)| 100. * u / total),
            s.memory
                .map(|(u, t)| format!("{u:.1} / {t:.1} GiB"))
                .unwrap_or("-- GiB".into()),
        ),
        (
            "System SSD",
            s.disk.map(|(u, f)| 100. * u / (u + f)),
            s.temp
                .map(|v| format!("{v:.0} °C"))
                .unwrap_or("-- °C".into()),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let a = 36. + i as f32 * 235.;
        card(area(a, 378., a + 222., 526.));
        text(a + 19., 405., name, 15., DIM);
        text(
            a + 19.,
            450.,
            &value.map(|v| format!("{v:.0}%")).unwrap_or("--".into()),
            29.,
            FG,
        );
        text(a + 19., 495., &details, 14., DIM);
        let center = at(a + 175., 452.);
        let arc = |f: f32, col| {
            let points = (0..=32)
                .map(|j| center + Vec2::angled(2.32 + j as f32 * 4.78 * f / 32.) * 22. * k)
                .collect();
            p.add(Shape::line(points, Stroke::new(4. * k, col)));
        };
        arc(1., Color32::from_gray(53));
        if let Some(v) = value {
            arc((v / 100.).clamp(0., 1.), accent);
        }
    }
    text(38., 561., "Thermal mode", 15., DIM);
    let mut picked = None;
    for (i, name) in ["Quiet", "Balanced", "Performance", "Custom"]
        .iter()
        .enumerate()
    {
        let a = 36. + 235. * i as f32;
        let zone = area(a, 584., a + 222., 630.);
        let resp = ui
            .interact(zone, Id::new(("home mode", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let selected = m == Some(i);
        p.rect(
            zone,
            7. * k,
            if selected {
                accent.gamma_multiply(0.20)
            } else {
                Color32::from_gray(if resp.hovered() { 39 } else { 24 })
            },
            Stroke::new(
                k,
                if selected {
                    accent
                } else {
                    Color32::from_gray(45)
                },
            ),
            StrokeKind::Inside,
        );
        p.text(
            zone.center(),
            Align2::CENTER_CENTER,
            *name,
            FontId::proportional(16. * k),
            if selected { accent } else { FG },
        );
        if resp.clicked() {
            picked = Some(i);
        }
    }
    picked
}
fn metric(row: [Option<f32>; 3]) -> String {
    format!(
        "{} °C   /   {} W",
        row[1].map(|v| format!("{v:.0}")).unwrap_or("--".into()),
        row[2].map(|v| format!("{v:.1}")).unwrap_or("--".into())
    )
}
