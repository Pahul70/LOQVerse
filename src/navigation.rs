use super::{DIM, FG};
use eframe::egui::*;
#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub enum Page {
    #[default]
    Home,

    Keyboard,
    Tuning,
    Dashboard,
    Power,
    Display,
    Battery,
    Diagnostics,
    Settings,
    Services,
    Cpu,
}
#[derive(Default)]
pub struct Navigation {
    pub current: Page,
}

pub const HEIGHT: f32 = 60.;
const LINKS: [(Page, &str, &str); 11] = [
    (Page::Home, "Home", include_str!("../assets/nav/home.svg")),
    (
        Page::Dashboard,
        "Dashboard",
        include_str!("../assets/nav/dashboard.svg"),
    ),
    (
        Page::Power,
        "Power",
        include_str!("../assets/nav/watts.svg"),
    ),
    (
        Page::Tuning,
        "Power & fans",
        include_str!("../assets/nav/power.svg"),
    ),
    (
        Page::Keyboard,
        "Keyboard",
        include_str!("../assets/nav/keyboard.svg"),
    ),
    (
        Page::Battery,
        "Battery",
        include_str!("../assets/nav/battery.svg"),
    ),
    (
        Page::Display,
        "Display",
        include_str!("../assets/nav/display.svg"),
    ),
    (
        Page::Diagnostics,
        "Diagnostics",
        include_str!("../assets/nav/diagnostics.svg"),
    ),
    (
        Page::Settings,
        "Settings",
        include_str!("../assets/nav/settings.svg"),
    ),
    (
        Page::Services,
        "Services",
        include_str!("../assets/nav/services.svg"),
    ),
    (
        Page::Cpu,
        "CPU tuning",
        include_str!("../assets/nav/cpu.svg"),
    ),
];
// These monochrome SVGs use only polylines on a 24 unit grid.
fn icon_paths(svg: &str) -> Vec<Vec<Vec2>> {
    svg.split("points=\"")
        .skip(1)
        .map(|p| {
            p.split('"')
                .next()
                .unwrap()
                .split_whitespace()
                .map(|xy| {
                    let (x, y) = xy.split_once(',').unwrap();
                    vec2(x.parse().unwrap(), y.parse().unwrap()) - Vec2::splat(12.)
                })
                .collect()
        })
        .collect()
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
        let panel = Rect::from_min_size(r.min, vec2(r.width(), HEIGHT));
        let p = ui.painter();
        p.rect_filled(panel, 0., Color32::from_rgb(10, 12, 16));
        p.hline(
            panel.x_range(),
            panel.bottom(),
            Stroke::new(1_f32, Color32::from_gray(40)),
        );
        let wide = r.width() >= 710.;
        let count = LINKS.len() as f32;
        let step = ((r.width() - if wide { 290. } else { 12. }) / count).min(58.);
        if wide {
            let a = panel.left_center() + vec2(22., 0.);
            p.line_segment(
                [a + vec2(-3., 9.), a + vec2(3., -9.)],
                Stroke::new(6_f32, accent),
            );
            p.text(
                a + vec2(14., 0.),
                Align2::LEFT_CENTER,
                "LOQVerse",
                FontId::monospace(20.),
                FG,
            );
            let status = if demo {
                "Demo"
            } else {
                match power {
                    Some(true) => "AC connected",
                    Some(false) => "On battery",
                    None => "Power unknown",
                }
            };
            p.text(
                panel.right_center() - vec2(18., 0.),
                Align2::RIGHT_CENTER,
                status,
                FontId::proportional(14.),
                DIM,
            );
        }
        static ICONS: std::sync::LazyLock<Vec<Vec<Vec<Vec2>>>> =
            std::sync::LazyLock::new(|| LINKS.iter().map(|x| icon_paths(x.2)).collect());
        for (i, (page, label, _)) in LINKS.into_iter().enumerate() {
            let c = panel.center() + vec2((i as f32 - (count - 1.) * 0.5) * step, 0.);
            let row = Rect::from_center_size(c, vec2(step - 3., 42.));
            let resp = ui
                .interact(row, Id::new(("nav", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(label);
            resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
            if resp.clicked() {
                self.current = page;
            }
            let active = self.current == page;
            let highlight = active || resp.hovered() || resp.has_focus();
            let t = ui.ctx().animate_bool_with_time(
                resp.id.with("highlight"),
                highlight,
                if reduced { 0. } else { 0.14 },
            );
            let press = ui.ctx().animate_bool_with_time(
                resp.id.with("press"),
                resp.is_pointer_button_down_on(),
                if reduced { 0. } else { 0.08 },
            );
            let c = c + vec2(0., 1.5 * press - t);
            p.rect_filled(
                row.shrink(press),
                9.,
                accent.gamma_multiply(0.13 * t + 0.08 * press),
            );
            if active {
                p.hline(
                    c.x - 12. ..=c.x + 12.,
                    panel.bottom() - 1.,
                    Stroke::new(2_f32, accent),
                );
            }
            for path in &ICONS[i] {
                p.add(Shape::line(
                    path.iter()
                        .map(|pt| c + *pt * (1. + 0.06 * t - 0.12 * press))
                        .collect(),
                    Stroke::new(
                        1.8_f32,
                        if active {
                            accent
                        } else if highlight {
                            FG
                        } else {
                            DIM
                        },
                    ),
                ));
            }
        }
        Rect::from_min_max(panel.left_bottom(), r.max)
    }
}
