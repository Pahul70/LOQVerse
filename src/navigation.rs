use super::{DIM, FG};
use eframe::egui::*;
#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub enum Page {
    #[default]
    Home,

    Keyboard,
    Tuning,
    Dashboard,
    Display,
    Battery,
    Diagnostics,
    Settings,
    Cpu,
}
#[derive(Default)]
pub struct Navigation {
    pub current: Page,
}
pub fn width(r: Rect) -> f32 {
    (r.width() * 0.165).clamp(118., 200.)
}
impl Navigation {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        accent: Color32,
        power: Option<bool>,
        demo: bool,
        reduced: bool,
    ) -> Rect {
        let r = ui.max_rect();
        let w = width(r);
        let k = (w / 160.).clamp(0.78, 1.16);
        let panel = Rect::from_min_size(r.min, vec2(w, r.height()));
        let p = ui.painter().clone();
        p.rect_filled(panel, 0., Color32::from_rgb(7, 8, 10));
        p.vline(
            panel.right(),
            panel.y_range(),
            Stroke::new(1_f32, Color32::from_gray(35)),
        );
        let at = |x: f32, y: f32| r.min + vec2(x, y) * k;
        p.add(Shape::convex_polygon(
            vec![at(13., 45.), at(19., 29.), at(26., 29.), at(20., 45.)],
            accent,
            Stroke::NONE,
        ));
        p.text(
            at(32., 37.),
            Align2::LEFT_CENTER,
            "LOQVerse",
            FontId::monospace(22. * k),
            FG,
        );
        p.text(
            at(33., 58.),
            Align2::LEFT_CENTER,
            "EARLY ACCESS   0.2",
            FontId::monospace(10.5 * k),
            accent,
        );
        for (i, (page, label)) in [
            (Page::Home, "Home"),
            (Page::Dashboard, "Dashboard"),
            (Page::Tuning, "Power & fans"),
            (Page::Keyboard, "Keyboard"),
            (Page::Battery, "Battery"),
            (Page::Display, "Display"),
            (Page::Diagnostics, "Diagnostics"),
            (Page::Settings, "Settings"),
            (Page::Cpu, "CPU Undervolting"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 96. + i as f32 * 43_f32.min((r.height() / k - 163.) / 8.);
            let row = Rect::from_min_max(
                at(8., y - 17.),
                pos2(panel.right() - 8. * k, at(0., y + 17.).y),
            );
            let resp = ui
                .interact(row, Id::new(("rail", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                self.current = page;
            }
            let active = self.current == page;
            let transition = |key: &str, value: bool| {
                if reduced {
                    value as u8 as f32
                } else {
                    ui.ctx()
                        .animate_bool_with_time(resp.id.with(key), value, 0.16)
                }
            };
            let h = transition("hover", resp.hovered());
            let t = transition("active", active);
            if t + h > 0. {
                p.rect_filled(
                    row,
                    3. * k,
                    Color32::from_white_alpha((9. * h + 6. * t) as u8),
                );
                p.rect_filled(row, 3. * k, accent.gamma_multiply(t * 0.048));
                if t > 0. {
                    p.rect_filled(
                        Rect::from_center_size(
                            row.left_center() + vec2(2. * k, 0.),
                            vec2(3. * k, 20. * k * t),
                        ),
                        2.,
                        accent,
                    );
                }
            }
            let at = |x: f32, y: f32| at(x + 2. * h + 2. * t, y);
            let color = if active { accent } else { DIM };
            let c = at(25., y);
            let path: &[(f32, f32)] = match page {
                Page::Home => &[
                    (-6., 0.),
                    (0., -5.),
                    (6., 0.),
                    (5., 0.),
                    (5., 5.),
                    (-5., 5.),
                    (-5., 0.),
                ],
                Page::Cpu | Page::Tuning => &[
                    (2., -7.),
                    (-5., 1.),
                    (0., 1.),
                    (-2., 7.),
                    (5., -2.),
                    (1., -2.),
                ],

                Page::Keyboard => &[(-7., -4.), (7., -4.), (7., 4.), (-7., 4.), (-7., -4.)],
                Page::Dashboard => &[
                    (-6., 5.),
                    (-6., 0.),
                    (-2., 0.),
                    (-2., 5.),
                    (-2., -6.),
                    (2., -6.),
                    (2., 5.),
                    (2., -3.),
                    (6., -3.),
                    (6., 5.),
                    (-6., 5.),
                ],
                Page::Battery => &[
                    (-7., -4.),
                    (5., -4.),
                    (5., -2.),
                    (7., -2.),
                    (7., 2.),
                    (5., 2.),
                    (5., 4.),
                    (-7., 4.),
                    (-7., -4.),
                ],
                Page::Diagnostics => &[
                    (-7., 0.),
                    (-4., 0.),
                    (-2., -6.),
                    (1., 6.),
                    (4., 0.),
                    (7., 0.),
                ],
                Page::Display => &[
                    (-7., -5.),
                    (7., -5.),
                    (7., 3.),
                    (-7., 3.),
                    (-7., -5.),
                    (-7., 3.),
                    (0., 3.),
                    (0., 6.),
                    (-4., 6.),
                    (4., 6.),
                ],
                Page::Settings => {
                    p.circle_stroke(c, 2.5 * k, Stroke::new(1.3 * k, color));
                    &[
                        (0., -7.),
                        (6., -3.5),
                        (6., 3.5),
                        (0., 7.),
                        (-6., 3.5),
                        (-6., -3.5),
                        (0., -7.),
                    ]
                }
            };
            p.add(Shape::line(
                path.iter().map(|&(x, y)| c + vec2(x, y) * k).collect(),
                Stroke::new(1.4 * k, color),
            ));
            if page == Page::Keyboard {
                p.line_segment(
                    [c - vec2(4., 0.) * k, c + vec2(4., 0.) * k],
                    Stroke::new(k, color),
                );
            }
            p.text(
                at(44., y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(if page == Page::Cpu { 11.5 * k } else { 14. * k }),
                if active { FG } else { DIM },
            );
        }
        let foot = panel.left_bottom() + vec2(18., -29.) * k;
        p.circle_filled(
            foot,
            3. * k,
            if power == Some(true) {
                Color32::from_rgb(97, 209, 162)
            } else {
                DIM
            },
        );
        p.text(
            foot + vec2(11., 0.) * k,
            Align2::LEFT_CENTER,
            if demo {
                "Demo data"
            } else {
                match power {
                    Some(true) => "AC connected",
                    Some(false) => "On battery",
                    None => "Power unavailable",
                }
            },
            FontId::proportional(12. * k),
            DIM,
        );
        Rect::from_min_max(panel.right_top(), r.max)
    }
}
