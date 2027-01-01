use super::*;
use std::f32::consts::FRAC_PI_2;

const LINE: Color32 = Color32::from_rgba_premultiplied(40, 40, 40, 40);

fn label(p: &Painter, center: Pos2, value: &str, size: f32, color: Color32) {
    let pixels = p.ctx().pixels_per_point();
    let size = ((size.max(13.) * pixels).round() / pixels).max(13.);
    let center = pos2(
        (center.x * pixels).round() / pixels,
        (center.y * pixels).round() / pixels,
    );
    p.text(
        center,
        Align2::CENTER_CENTER,
        value,
        FontId::monospace(size),
        color,
    );
}

fn trace(p: &Painter, points: &[Pos2], color: Color32) {
    p.add(Shape::line(points.to_vec(), Stroke::new(1_f32, color)));
}

// A critically damped response keeps velocity when a new reading interrupts a sweep.
pub(super) fn follow(ctx: &Context, id: Id, target: f32, reduced: bool) -> f32 {
    let now = ctx.input(|i| i.time);
    let (x, v, last) = ctx
        .data_mut(|d| d.get_temp::<(f32, f32, f64)>(id))
        .unwrap_or((target, 0., now));
    let dt = (now - last).clamp(0., 0.04) as f32;
    let decay = (-18. * dt).exp();
    let error = x - target;
    let slope = v + 18. * error;
    let mut next = target + (error + slope * dt) * decay;
    let mut velocity = (v - 18. * slope * dt) * decay;
    if reduced || ((next - target).abs() < 0.0006 && velocity.abs() < 0.01) {
        next = target;
        velocity = 0.;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, (next, velocity, now)));
    next
}
fn dial(
    p: &Painter,
    c: Pos2,
    r: f32,
    usage: Option<f32>,
    name: &str,
    temp: &str,
    accent: Color32,
    heat: f32,
) {
    let k = r / 180.;
    p.circle_stroke(c, r * 1.10, Stroke::new(1_f32, LINE));
    p.circle_filled(c, r, Color32::from_rgb(9, 10, 12));
    p.circle_stroke(c, r, Stroke::new(1.5 * k, Color32::from_gray(81)));
    p.circle_stroke(c, r * 0.95, Stroke::new(9. * k, Color32::from_gray(20)));
    for i in 0..10 {
        p.circle_stroke(
            c,
            r * (0.59 + i as f32 * 0.033),
            Stroke::new(0.85 * k, Color32::from_gray(if i == 0 { 84 } else { 49 })),
        );
    }
    let f = usage.unwrap_or(0.).clamp(0., 100.) / 100.;
    if f > 0. {
        let mut mesh = Mesh::default();
        // Fade the mesh over one physical pixel at both radii and the trailing edge.
        let aa = 1.2 / p.ctx().pixels_per_point();
        let sweep = TAU * f;
        let steps = (sweep * (r / aa).sqrt() * 0.95).ceil().max(1.) as u32;
        for i in 0..=steps + 1 {
            let t = i.saturating_sub(1) as f32 / steps as f32;
            let angle = if i == 0 { -aa / (0.73 * r) } else { sweep * t };
            let v = Vec2::angled(FRAC_PI_2 + angle);
            for (j, (radius, shade)) in [
                (0.59 * r - aa, 0.),
                (0.59 * r, 208.),
                (0.63 * r, 148.),
                (0.84 * r, 183.),
                (0.874 * r, 226.),
                (0.874 * r + aa, 0.),
            ]
            .into_iter()
            .enumerate()
            {
                let gray = shade + 19. * t;
                let red = [159. + 96. * t, 13. + 54. * t, 37. + 37. * t];
                let channel = |n: usize| lerp(gray..=red[n], heat) as u8;
                let color = if shade == 0. || i == 0 {
                    Color32::TRANSPARENT
                } else {
                    Color32::from_rgb(channel(0), channel(1), channel(2))
                };
                mesh.colored_vertex(c + v * radius, color);
                if i > 0 && j > 0 {
                    let n = i * 6 + j as u32;
                    mesh.add_triangle(n - 7, n - 6, n - 1);
                    mesh.add_triangle(n - 1, n - 6, n);
                }
            }
        }
        p.add(mesh);
        let v = Vec2::angled(FRAC_PI_2 + TAU * f);
        p.line_segment(
            [c + v * (r * 0.59 + 1.5 * k), c + v * (r * 0.874 - 1.5 * k)],
            Stroke::new(3. * k, FG),
        );
    }
    let pct = usage.map_or_else(|| "—".into(), |v| format!("{v:.0}%"));
    label(p, c - vec2(0., 34. * k), &pct, 59. * k, FG);
    label(
        p,
        c + vec2(0., 19. * k),
        name,
        26. * k,
        Color32::from_gray(202),
    );
    label(p, c + vec2(0., 56. * k), temp, 20. * k, accent);
}

fn fan(p: &Painter, at: Pos2, k: f32, speed: Option<i32>) {
    label(
        p,
        at + vec2(65. * k, 0.),
        &speed.map_or_else(|| "— RPM".into(), |v| format!("{v} RPM")),
        19. * k,
        DIM,
    );
}

fn history(
    p: &Painter,
    rect: Rect,
    data: &VecDeque<Sample>,
    accent: Color32,
    k: f32,
    seconds: u32,
    index: usize,
) {
    let font = FontId::monospace((16. * k).max(11.));
    p.text(
        rect.left_top() - vec2(0., 10. * k),
        Align2::LEFT_BOTTOM,
        format!("{} USAGE   /   {seconds} s", ["CPU", "GPU"][index]),
        font.clone(),
        DIM,
    );
    for i in 0..3 {
        let y = rect.top() + rect.height() * i as f32 * 0.5;
        p.hline(
            rect.x_range(),
            y,
            Stroke::new(1_f32, Color32::from_white_alpha(19)),
        );
        p.text(
            pos2(rect.left() - 13. * k, y),
            Align2::RIGHT_CENTER,
            format!("{}%", 100 - i * 50),
            font.clone(),
            DIM,
        );
    }
    {
        let color = accent;
        let mut points = Vec::with_capacity(61);
        for (i, s) in data.iter().rev().enumerate() {
            if let Some(v) = s.metrics[index][0] {
                points.push(pos2(
                    rect.right() - rect.width() * i as f32 / 60.,
                    rect.bottom() - rect.height() * v.clamp(0., 100.) / 100.,
                ));
            } else {
                if points.len() > 1 {
                    trace(p, &points, color);
                }
                points.clear();
            }
        }
        if points.len() > 1 {
            trace(p, &points, color);
        }
    }
}

impl Desk {
    pub(super) fn home(
        &mut self,
        ui: &mut Ui,
        s: Sample,
        preview: bool,
        t: f64,
        anim_t: f64,
        accent: Color32,
    ) {
        let rect = ui.max_rect();
        let k = (rect.width() / 1360.).min(rect.height() / 850.);
        let at = |x, y| rect.min + vec2(x * rect.width() / 1360., y * rect.height() / 850.);
        let ctx = ui.ctx();
        let p = ui.painter().with_clip_rect(rect);
        let known = preview || s.mode.is_some();
        let mask = if preview {
            15
        } else {
            tuning::supported_modes()
        };
        let supported = |i: usize| mask & (1u8 << i) != 0;
        let mut hover = None;
        for i in 0..4 {
            let row = Rect::from_min_max(
                at(120. + 280. * i as f32, 548.),
                at(400. + 280. * i as f32, 614.),
            );
            if !supported(i) {
                ui.interact(row, Id::new(("mode", i)), Sense::hover())
                    .on_hover_text("This mode is unavailable on the detected firmware.");
                continue;
            }
            let resp = ui
                .interact(row, Id::new(("mode", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.hovered() {
                hover = Some(i);
            }
            if resp.clicked() {
                self.select_mode(i, t, preview, s);
                ctx.request_repaint();
            }
            if !known {
                resp.on_hover_text(
                    "Mode control requires the installed helper and compatible firmware.",
                );
            } else if !preview && i >= 2 && s.online != Some(true) {
                resp.on_hover_text("Connect AC power to use this mode.");
            }
        }
        let (_, mark, angle, shake, progress) = self.motion.frame(anim_t);
        if progress < 1. {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let m = self.motion.mode;
        let jitter = vec2((t as f32 * 52.).sin(), (t as f32 * 81.).cos())
            * shake
            * k
            * [1.2, 1.2, 2.9, 3.6][m];
        let temp = |v: Option<f32>| {
            v.map_or_else(
                || "—".into(),
                |v| {
                    if self.settings.fahrenheit {
                        format!("{:.0}°F", v * 1.8 + 32.)
                    } else {
                        format!("{v:.0}°C")
                    }
                },
            )
        };
        let model = if preview {
            "15IRX9"
        } else {
            sensors::win::IDENTITY
                .get()
                .map_or("LOQ", |v| v.model.as_str())
        };
        let small = FontId::monospace((17. * k).max(11.));
        p.text(at(65., 48.), Align2::LEFT_CENTER, model, small.clone(), DIM);
        p.text(
            at(1295., 48.),
            Align2::RIGHT_CENTER,
            if preview {
                "Demo   /   Visual modes"
            } else if !known {
                "Live   /   Mode unavailable"
            } else if self.pending.is_some() {
                "Live   /   Switching mode"
            } else if t < self.failed_until {
                "Live   /   Mode declined"
            } else {
                "Live   /   Lenovo modes"
            },
            small.clone(),
            DIM,
        );
        let mid = at(680., 301.) + jitter;
        let ram = s.memory.filter(|(_, total)| *total > 0.);
        let animate = |id: Id, v: f32| follow(ctx, id, v, self.settings.reduced).clamp(0., 1.);
        let heat = animate(Id::new("gauge heat"), if m >= 2 { 1. } else { 0. });
        let pct = ram.map(|(u, total)| animate(Id::new("ram usage"), (u / total).clamp(0., 1.)));
        let bar = Rect::from_center_size(mid, vec2(226., 28.) * k);
        let speeds = if preview {
            [Some(1600), Some(1700)]
        } else {
            tuning::fan_rpm()
        };
        for i in 0..2 {
            let side = if i == 0 { 1. } else { -1. };
            let c = at([260., 1100.][i], 294.) + jitter;
            let r = 173. * k;
            let a = mid.x - side * bar.width() * 0.5;
            let b = c.x + side * r;
            let pt = |x, y| pos2(x, mid.y + y * k);
            for sign in [-1., 1.] {
                trace(
                    &p,
                    &[
                        pt(b - 7. * side * k, sign * 36.),
                        pt(b + 23. * side * k, sign * 36.),
                        pt(b + 49. * side * k, sign * 14.),
                        pt(a, sign * 14.),
                    ],
                    LINE,
                );
            }
            trace(&p, &[pt(b + 24. * side * k, 0.), pt(a, 0.)], LINE);
            p.circle_filled(pt(b + 24. * side * k, 0.), 3. * k, Color32::from_gray(103));
            let v = s.metrics[i][0].map(|v| animate(Id::new(("usage", i)), v / 100.) * 100.);
            if !preview {
                if let Some(hw) = sensors::win::IDENTITY.get() {
                    ui.interact(
                        Rect::from_center_size(c, Vec2::splat(2. * r)),
                        Id::new(("hardware", i)),
                        Sense::hover(),
                    )
                    .on_hover_text(if i == 0 { &hw.cpu } else { &hw.gpu });
                }
            }
            dial(
                &p,
                c,
                r,
                v,
                ["CPU", "GPU"][i],
                &temp(s.metrics[i][1]),
                accent,
                heat,
            );
            fan(&p, at([442., 780.][i], 357.), k, speeds[i]);
            let watts = s.metrics[i][2].map_or_else(|| "— W".into(), |v| format!("{v:.1} W"));
            p.text(
                c + vec2(0., 208. * k),
                Align2::CENTER_CENTER,
                watts,
                small.clone(),
                DIM,
            );
        }
        for i in 0..3 {
            let start = angle + i as f32 * TAU / 3. - 0.47;
            let points = (0..=24)
                .map(|n| {
                    mid + vec2(0., -104. * k)
                        + Vec2::angled(start + n as f32 * 1.93 / 24.) * 22. * k
                })
                .collect();
            p.add(Shape::line(points, Stroke::new(7. * k, accent)));
        }
        label(
            &p,
            mid - vec2(0., 42. * k),
            &pct.map_or_else(|| "RAM —".into(), |v| format!("RAM {:.0}%", 100. * v)),
            25. * k,
            FG,
        );
        p.rect(
            bar,
            14. * k,
            Color32::from_black_alpha(155),
            Stroke::new(1_f32, DIM),
            StrokeKind::Inside,
        );
        if let Some(f) = pct {
            let mut fill = bar.shrink(4. * k);
            fill.max.x = fill.left() + fill.width() * f;
            p.rect_filled(fill, 10. * k, Color32::from_gray(193));
        }
        label(
            &p,
            mid + vec2(0., 38. * k),
            &ram.map_or_else(|| "— GiB".into(), |(u, _)| format!("{u:.1} GiB")),
            19. * k,
            DIM,
        );

        let gpu_row = Rect::from_center_size(
            at(680., 466.),
            vec2(
                (rect.width() * 0.43).max(340.).min(rect.width() * 0.63),
                (42. * k).clamp(27., 48.),
            ),
        );
        graphics::home_modes(ui, gpu_row, accent, s.online == Some(true), preview);
        for y in [548., 614.] {
            trace(&p, &[at(120., y), at(1240., y)], LINE);
        }
        for (i, name) in ["Quiet", "Balanced", "Performance", "Custom"]
            .iter()
            .enumerate()
        {
            let x = XS[i];
            if i > 0 {
                trace(&p, &[at(x - 140., 564.), at(x - 140., 598.)], LINE);
            }
            let hover_t = ctx.animate_bool_with_time(
                Id::new(("mode hover", i)),
                hover == Some(i),
                ui.style().animation_time,
            );
            if hover_t > 0. {
                p.rect_filled(
                    Rect::from_min_max(at(x - 140., 548.), at(x + 140., 614.)),
                    0.,
                    Color32::from_white_alpha((15. * hover_t) as u8),
                );
            }
            p.text(
                at(x, 581.),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional((22. * k).max(12.)),
                if !supported(i) {
                    DIM.gamma_multiply(0.46)
                } else if (m == i && known) || hover == Some(i) {
                    FG
                } else {
                    DIM
                },
            );
        }
        if known {
            let r = Rect::from_min_max(at(mark - 140., 548.), at(mark + 140., 614.));
            p.rect_filled(r, 0., accent.gamma_multiply(0.045));
            p.hline(r.x_range(), r.bottom(), Stroke::new(3. * k, accent));
        }
        for index in 0..2 {
            history(
                &p,
                Rect::from_min_max(
                    at(120. + index as f32 * 600., 697.),
                    at(640. + index as f32 * 600., 771.),
                ),
                if preview { &self.data } else { &self.graph },
                accent,
                k,
                if preview {
                    60
                } else {
                    60 * self.settings.interval * self.settings.graph
                },
                index,
            );
        }
        let disk = s
            .disk
            .map_or_else(|| "—".into(), |(_, free)| format!("{free:.0} GiB free"));
        p.text(
            at(120., 817.),
            Align2::LEFT_CENTER,
            format!("SSD   {}   /   {disk}", temp(s.temp)),
            small.clone(),
            DIM,
        );
        let watts = s
            .system
            .map_or_else(|| "Unavailable".into(), |v| format!("{v:.1} W"));
        let power_rect = p.text(
            at(1240., 817.),
            Align2::RIGHT_CENTER,
            format!("System power   {watts}"),
            small,
            DIM,
        );
        if ui
            .interact(power_rect.expand(5.), Id::new("open power"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("View power history and component readings")
            .clicked()
        {
            self.nav.current = navigation::Page::Power;
        }
    }
}
