use super::effects::Zones;
use eframe::egui::*;

pub fn paint(p: &Painter, rect: Rect, colors: Zones, selected: usize) {
    let k = (rect.width() / 1014.).min(rect.height() / 315.);
    let base = rect.center() - vec2(507., 157.5) * k;
    let at = |x, y| base + vec2(x, y) * k;
    let zone = |x: f32| ((x / 253.5).floor() as usize).min(3);
    let ink = |z: usize| Color32::from_rgb(colors[z][0], colors[z][1], colors[z][2]);
    let frame = Rect::from_min_size(base, vec2(1014., 315.) * k);
    for i in (1..=8).rev() {
        let glow = frame.expand(i as f32 * 3. * k);
        for z in 0..4 {
            let l = if z == 0 {
                glow.left()
            } else {
                at(253.5 * z as f32, 0.).x
            };
            let r = if z == 3 {
                glow.right()
            } else {
                at(253.5 * (z + 1) as f32, 0.).x
            };
            p.with_clip_rect(Rect::from_min_max(
                pos2(l, glow.top()),
                pos2(r, glow.bottom()),
            ))
            .rect_filled(glow, 16. * k, ink(z).gamma_multiply(0.012));
        }
    }
    p.rect(
        frame,
        13. * k,
        Color32::from_gray(14),
        Stroke::new(k, Color32::from_gray(53)),
        StrokeKind::Inside,
    );
    let key = |x: f32, y: f32, w: f32, h: f32, label: &str| {
        let z = zone(x + w * 0.5);
        let r = Rect::from_min_size(at(x + 2.4, y + 2.4), vec2(w - 4.8, h - 4.8) * k);
        let light = ink(z);
        let scale = if z == selected || selected == 4 {
            1.
        } else {
            0.78
        };
        p.rect_filled(
            r.expand(2.5 * k),
            6. * k,
            light.gamma_multiply(0.25 * scale),
        );
        p.rect_filled(
            r.translate(vec2(0., 1.6 * k)),
            5. * k,
            light.gamma_multiply(0.8 * scale),
        );
        p.rect(
            r,
            5. * k,
            Color32::from_gray(16),
            Stroke::new(1.1 * k, light.gamma_multiply(0.51 * scale)),
            StrokeKind::Inside,
        );
        if label == "Space" {
            p.rect_filled(
                Rect::from_center_size(r.center(), vec2(75., 1.6) * k),
                1. * k,
                light,
            );
        } else {
            let size = if h < 37. || label.len() > 3 {
                11.5
            } else if label.len() > 1 {
                13.
            } else {
                16.
            };
            let c = if colors[z].iter().copied().max().unwrap_or(0) < 45 {
                Color32::from_gray(88)
            } else {
                light.gamma_multiply(scale)
            };
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(size * k),
                c,
            );
        }
    };
    let top = [
        "Esc", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "Del",
        "Home", "End", "PgUp", "PgDn", "Ins",
    ];
    let mut x = 12.;
    for (i, s) in top.iter().enumerate() {
        if [1, 5, 9, 13, 15].contains(&i) {
            x += 8.;
        }
        key(x, 10., 50., 34., s);
        x += 50.;
    }
    let rows = [
        "` 1 2 3 4 5 6 7 8 9 0 - = Backspace:2",
        "Tab:1.5 Q W E R T Y U I O P [ ] \\:1.5",
        "Caps:1.75 A S D F G H J K L ; ' Enter:2.25",
        "Shift:2.25 Z X C V B N M , . / Shift:2.75",
        "Ctrl:1.25 Fn Win Alt:1.25 Space:5.5 Alt Ctrl ← ↑ →",
    ];
    for (row, line) in rows.iter().enumerate() {
        let mut x = 12.;
        let y = 53. + row as f32 * 49.;
        for item in line.split_whitespace() {
            let (s, w) = item
                .split_once(':')
                .map_or((item, 1.), |(s, w)| (s, w.parse::<f32>().unwrap()));
            if s == "↑" {
                key(x, y - 1., 51., 24.5, "↑");
                key(x, y + 23.5, 51., 24.5, "↓");
            } else {
                key(x, y, 51. * w, 49., s);
            }
            x += 51. * w;
        }
    }
    for (row, labels) in [
        ["Num", "/", "*", "-"],
        ["7", "8", "9", "+"],
        ["4", "5", "6", ""],
        ["1", "2", "3", "Enter"],
        ["0", "", ".", ""],
    ]
    .iter()
    .enumerate()
    {
        for (col, &s) in labels.iter().enumerate() {
            if !s.is_empty() {
                key(
                    790. + col as f32 * 53.,
                    53. + row as f32 * 49.,
                    if s == "0" { 106. } else { 53. },
                    if s == "+" || s == "Enter" { 98. } else { 49. },
                    s,
                );
            }
        }
    }
}
