#![cfg_attr(windows, windows_subsystem = "windows")]
mod chassis;
mod clocks;
mod conflicts;
mod cpu;
mod display;
#[cfg(windows)]
mod domains;
mod github;
mod graphics;
mod home;
mod hwinfo;
#[cfg(windows)]
mod input;
mod keyboard;
#[cfg(windows)]
mod lenovo;
#[cfg(windows)]
mod lighting;
mod monitor;
mod navigation;
mod notices;
#[cfg(windows)]
mod osd;
mod panels;
#[cfg(windows)]
mod popup;
mod power;
mod sensors;
mod settings;
mod shortcuts;
#[cfg(windows)]
mod tray;
mod tune_wire;
mod tuning;
mod updates;
#[allow(dead_code)] // Encoding helpers are also compiled by the separate privileged binary.
mod uv_wire;
mod voltage_ui;
mod windows_settings;
use eframe::egui::{self as eg, *};
use sensors::{Sample, Update};
use std::{
    collections::VecDeque,
    f32::consts::TAU,
    time::{Duration, Instant},
};
const COLORS: [[u8; 3]; 4] = [
    [54, 138, 255],
    [255, 255, 255],
    [255, 48, 56],
    [231, 87, 255],
];
const XS: [f32; 4] = [260., 540., 820., 1100.];
const FG: Color32 = Color32::from_rgb(248, 248, 251);
const DIM: Color32 = Color32::from_rgb(190, 193, 204);
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
struct Motion {
    mode: usize,
    from: [u8; 3],
    x: f32,
    angle: f32,
    start: f64,
    dur: f32,
    turn: f32,
    kick: f32,
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            mode: 1,
            from: COLORS[1],
            x: XS[1],
            angle: 0.,
            start: -10.,
            dur: 1.,
            turn: 0.,
            kick: 0.,
        }
    }
}
impl Motion {
    fn frame(&self, t: f64) -> ([u8; 3], f32, f32, f32, f32) {
        let dt = (t - self.start) as f32;
        let p = (dt / self.dur).clamp(0., 1.);
        let c = std::array::from_fn(|i| {
            lerp(
                self.from[i] as f32..=COLORS[self.mode][i] as f32,
                smooth(dt / 0.28),
            )
            .round() as u8
        });
        let a = lerp(self.angle..=self.turn, smooth(p));
        let shake = if self.kick > 0. {
            smooth(dt / 0.1) * smooth(1. - (dt - 0.1) / self.kick)
        } else {
            0.
        };
        (
            c,
            lerp(
                self.x..=XS[self.mode],
                1. - (1. - (dt / 0.24).clamp(0., 1.)).powi(3),
            ),
            a,
            shake,
            p,
        )
    }
    fn change(&mut self, m: usize, t: f64) {
        if self.mode == m {
            return;
        }
        let (from, x, angle, ..) = self.frame(t);
        let (dur, kick, steps) = match m {
            2 => (0.59, 0.18, 2.),
            3 => (0.65, 0.20, 2.),
            _ => (0.48, 0.12, 1.),
        };
        let arc = TAU / 3.;
        *self = Self {
            mode: m,
            from,
            x,
            angle: angle.rem_euclid(arc),
            start: t,
            dur,
            turn: steps * arc,
            kick,
        };
    }
}
struct Desk {
    power: power::View,
    notices: bool,
    keyboard: keyboard::Keyboard,
    nav: navigation::Navigation,
    settings: settings::Settings,
    updates: updates::Updates,
    applied_top: bool,
    applied_layout: (bool, bool),
    restored: bool,
    graph: VecDeque<Sample>,
    phase: u32,
    request: std::sync::Arc<std::sync::atomic::AtomicU8>,
    pending: Option<(usize, f64)>,
    failed_until: f64,
    custom_watch: Option<f64>,
    motion: Motion,
    data: VecDeque<Sample>,
    rx: Option<std::sync::mpsc::Receiver<Update>>,
    tick: Instant,
    n: usize,
    shown_mode: Option<usize>,
}
impl Desk {
    fn new(ctx: &Context, preview: bool) -> Self {
        let mut fonts = FontDefinitions::default();
        for (family, name, bytes) in [
            (
                FontFamily::Proportional,
                "manrope",
                include_bytes!("../fonts/Manrope_400Regular.ttf").as_slice(),
            ),
            (
                FontFamily::Monospace,
                "space",
                include_bytes!("../fonts/SpaceGrotesk_400Regular.ttf").as_slice(),
            ),
        ] {
            fonts
                .font_data
                .insert(name.into(), FontData::from_static(bytes).into());
            fonts
                .families
                .get_mut(&family)
                .unwrap()
                .insert(0, name.into());
        }
        ctx.set_fonts(fonts);
        let settings = settings::Settings::load();
        settings.apply();
        let request = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        #[cfg(windows)]
        let rx = if preview {
            None
        } else {
            let (tx, rx) = std::sync::mpsc::channel();
            let c = ctx.clone();
            let command = request.clone();
            std::thread::spawn(move || sensors::win::worker(tx, c, command));
            Some(rx)
        };
        #[cfg(not(windows))]
        let rx = None;
        Self {
            nav: navigation::Navigation {
                current: if !preview && settings.dashboard {
                    navigation::Page::Dashboard
                } else {
                    navigation::Page::Home
                },
            },
            settings,
            updates: Default::default(),
            notices: false,
            power: power::View::default(),
            applied_layout: (false, false),
            restored: false,
            graph: Default::default(),
            phase: 0,
            applied_top: false,
            keyboard: Default::default(),
            request,
            pending: None,
            failed_until: -1.,
            custom_watch: None,
            motion: Motion::default(),
            rx,
            tick: Instant::now(),
            n: 60,
            shown_mode: None,
            data: if preview {
                (0..61).map(sensors::demo).collect()
            } else {
                VecDeque::new()
            },
        }
    }
    fn select_mode(&mut self, i: usize, t: f64, preview: bool, s: Sample) {
        if preview {
            self.motion.change(i, t)
        }
        #[cfg(windows)]
        if !preview && s.mode.is_some() && self.pending.map(|p| p.0).or(s.mode) != Some(i) {
            if i >= 2 && s.online != Some(true) {
                self.failed_until = t + 3.;
            } else {
                self.request
                    .store(lenovo::MODES[i], std::sync::atomic::Ordering::Relaxed);
                self.pending = Some((i, t));
                self.custom_watch = None;
                self.motion.change(i, t);
                sensors::win::wake();

                self.failed_until = -1.;
            }
        }
    }
    fn draw(&mut self, ctx: &Context, ui: &mut Ui) {
        let preview = self.rx.is_none();
        if !preview && tray::background() {
            tuning::visible(false, false);
            tuning::overlay_visible(false);
            self.keyboard.suspend_preview();
            return;
        }
        if !preview {
            if let Some(p) = shortcuts::take_page() {
                self.nav.current = p;
            }
        }
        let t = ctx.input(|i| i.time);
        let next = if let Some(rx) = &self.rx {
            match rx.try_recv().ok() {
                Some(Update::Tick(sample)) => Some(sample),
                Some(Update::Mode(mode, failed)) => {
                    if self.data.is_empty() {
                        self.data.push_back(Sample::default());
                    }
                    if let Some(current) = self.data.back_mut() {
                        current.mode = mode;
                        current.rejected = failed;
                    }
                    None
                }
                Some(Update::Jump(change)) => {
                    if let Some(current) = self.data.back_mut() {
                        current.apply_jump(change);
                    }
                    None
                }
                None => None,
            }
        } else {
            let left = Duration::from_secs(1).saturating_sub(self.tick.elapsed());
            if left.is_zero() {
                self.tick = Instant::now();
                self.n += 1;
                ctx.request_repaint_after(Duration::from_secs(1));
                Some(sensors::demo(self.n))
            } else {
                ctx.request_repaint_after(left);
                None
            }
        };
        if let Some(v) = next {
            if self.data.len() == 61 {
                self.data.pop_front();
            }
            if !preview && self.settings.cli {
                let _ = panels::export(
                    "status.txt",
                    &format!(
                        "CPU {:?}   GPU {:?}   System {:?} W   AC input {:?} W   mode {:?}   {:?}",
                        v.metrics[0],
                        v.metrics[1],
                        v.system,
                        v.input,
                        v.mode,
                        std::time::SystemTime::now()
                    ),
                );
            }
            let cadence = (self.settings.interval, self.settings.graph);
            let old = ctx.data_mut(|d| d.get_temp::<(u32, u32)>(Id::new("cadence")));
            if old != Some(cadence) {
                self.graph.clear();
                self.phase = 0;
                ctx.data_mut(|d| d.insert_temp(Id::new("cadence"), cadence));
            }
            if self.phase == 0 {
                if self.graph.len() == 61 {
                    self.graph.pop_front();
                }
                self.graph.push_back(v);
            }
            self.phase = (self.phase + 1) % self.settings.graph.clamp(1, 5);
            self.data.push_back(v)
        }
        let s = self.data.back().copied().unwrap_or_default();
        if !preview {
            if let Some((wanted, started)) = self.pending {
                if s.mode == Some(wanted)
                    && self.request.load(std::sync::atomic::Ordering::Relaxed) == 0
                {
                    self.pending = None;
                    if wanted == 3 {
                        self.custom_watch = Some(t + 4.);
                    }
                } else if t - started > 2. {
                    self.pending = None;
                    self.failed_until = t + 3.;
                }
            }
            if self.pending.is_none() {
                if let Some(deadline) = self.custom_watch {
                    if t > deadline {
                        self.custom_watch = None;
                    } else if s.mode.is_some_and(|v| v != 3) {
                        self.custom_watch = None;
                        self.failed_until = t + 4.;
                    }
                }
                if let Some(mode) = s.mode {
                    self.motion.change(mode, t);
                }
            }
        }
        let anim_t = if self.settings.reduced { t + 10. } else { t };
        if !preview && !self.restored && s.mode.is_some() {
            self.restored = true;
            if self.settings.remember {
                if let Some(i) = self.settings.last_mode.filter(|i| *i < 4) {
                    if i < 2 || s.online == Some(true) {
                        self.select_mode(i, t, false, s);
                    }
                }
            }
        }
        if !preview
            && self.pending.is_none()
            && s.mode.is_some()
            && !s.rejected
            && self.settings.last_mode != s.mode
        {
            if self.settings.sync {
                windows_settings::sync(&self.settings.plans[s.mode.unwrap()]);
            }
            self.settings.last_mode = s.mode;
            if self.settings.remember {
                self.settings.save();
            }
        }
        let active_mode = if preview || self.pending.is_some() {
            Some(self.motion.mode)
        } else {
            s.mode
        };
        if let Some(mode) = active_mode {
            if self.shown_mode != Some(mode) {
                #[cfg(windows)]
                if !preview {
                    popup::mode(mode);
                }
                self.shown_mode = Some(mode);
                ctx.send_viewport_cmd(ViewportCommand::Icon(Some(std::sync::Arc::new(mode_icon(
                    mode,
                )))));
            }
        }
        let [red, green, blue] = self.motion.frame(anim_t).0;
        let accent = self.settings.accent(Color32::from_rgb(red, green, blue));
        let layout = (self.settings.lock, self.settings.compact);
        if self.applied_layout != layout {
            ctx.send_viewport_cmd(ViewportCommand::Resizable(!layout.0));
            ctx.set_zoom_factor(if layout.1 { 0.88 } else { 1. });
            self.applied_layout = layout;
        }
        if !preview
            && self.settings.show_osd(ctx)
            && !tray::HIDDEN.load(std::sync::atomic::Ordering::Relaxed)
        {
            let f = self.settings.fahrenheit;
            ctx.show_viewport_deferred(
                ViewportId::from_hash_of("live osd"),
                ViewportBuilder::default()
                    .with_title("LOQ-Verse sensors")
                    .with_always_on_top()
                    .with_active(false)
                    .with_inner_size([250., 68.])
                    .with_resizable(false)
                    .with_decorations(false),
                move |ctx, _| {
                    CentralPanel::default().show(ctx, |ui| {
                        if ui
                            .interact(ui.max_rect(), Id::new("drag"), Sense::drag())
                            .drag_started()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                        }
                        for (name, values) in ["CPU", "GPU"].into_iter().zip(s.metrics) {
                            let number =
                                |n: Option<f32>| n.map(|v| format!("{v:.0}")).unwrap_or("—".into());
                            ui.colored_label(
                                accent,
                                format!(
                                    "{}   {}%    {}°{}    {} W",
                                    name,
                                    number(values[0]),
                                    number(values[1].map(|v| if f { v * 1.8 + 32. } else { v })),
                                    if f { "F" } else { "C" },
                                    number(values[2])
                                ),
                            );
                        }
                    });
                },
            );
        }
        if self.applied_top != self.settings.always_on_top {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(
                if self.settings.always_on_top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                },
            ));
            self.applied_top = self.settings.always_on_top;
        }
        #[cfg(windows)]
        if !preview && tray::HIDDEN.load(std::sync::atomic::Ordering::Relaxed) {
            tuning::visible(false, false);
            tuning::overlay_visible(false);
            return;
        }
        let content = self
            .nav
            .show(ui, accent, s.online, preview, self.settings.reduced);
        tuning::background(
            ui,
            content,
            accent,
            matches!(
                self.nav.current,
                navigation::Page::Cpu
                    | navigation::Page::Tuning
                    | navigation::Page::Settings
                    | navigation::Page::Services
                    | navigation::Page::Battery
                    | navigation::Page::Power
                    | navigation::Page::Display
                    | navigation::Page::Diagnostics
                    | navigation::Page::Dashboard
            ),
        );
        if self.settings.backdrop == 3 {
            ui.painter().rect_filled(content, 0., Color32::BLACK);
        } else if matches!(self.settings.backdrop, 1 | 2) {
            let custom = (self.settings.backdrop == 2).then_some(self.settings.wall.as_str());
            if let Some(tex) = chassis::background_image(ctx, custom) {
                let size = tex.size_vec2();
                let full = Rect::from_center_size(
                    content.center(),
                    size * (content.width() / size.x).max(content.height() / size.y),
                );
                ui.painter().with_clip_rect(content).image(
                    tex.id(),
                    full,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::from_white_alpha(40),
                );
            }
        }
        let id = Id::new("current section");
        let (old, started) = ctx
            .data_mut(|d| d.get_temp::<(navigation::Page, f64)>(id))
            .unwrap_or((self.nav.current, t - 1.));
        let started = if old != self.nav.current { t } else { started };
        ctx.data_mut(|d| d.insert_temp(id, (self.nav.current, started)));
        let entrance = if self.settings.reduced
            || matches!(
                self.nav.current,
                navigation::Page::Keyboard | navigation::Page::Home
            ) {
            1.
        } else {
            1. - (1. - ((t - started) as f32 / 0.22).clamp(0., 1.)).powi(3)
        };
        let mut body = ui.new_child(
            UiBuilder::new().max_rect(content.translate(vec2(0., (1. - entrance) * 9.))),
        );
        if entrance < 1. {
            body.set_opacity(0.76 + 0.24 * entrance);
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let ui = &mut body;
        ui.set_clip_rect(content);
        tuning::style(ui, accent, self.settings.reduced);
        use navigation::Page;
        let rgb = preview || monitor::RGB.get() == Some(&true);
        let page = crate::smooth(ctx.animate_bool_with_time(
            Id::new("keyboard transition"),
            rgb && self.nav.current == Page::Keyboard,
            if self.settings.reduced { 0. } else { 0.23 },
        ));
        self.keyboard.update(
            ui,
            page,
            page == 1.,
            preview,
            [s.metrics[0][1], s.metrics[1][1]],
            accent,
        );
        monitor::POWER_PAGE.store(
            !preview && self.nav.current == Page::Power,
            std::sync::atomic::Ordering::Relaxed,
        );
        monitor::ADVANCED.store(
            self.settings.advanced
                && matches!(
                    self.nav.current,
                    Page::Dashboard
                        | Page::Battery
                        | Page::Diagnostics
                        | Page::Display
                        | Page::Power
                ),
            std::sync::atomic::Ordering::Relaxed,
        );
        tuning::visible(
            !preview && (self.settings.share || self.nav.current != Page::Keyboard || !rgb),
            self.nav.current == Page::Home && !self.settings.share,
        );
        tuning::power_page(!preview && self.nav.current == Page::Tuning);
        tuning::overlay_visible(
            !preview
                && (self.nav.current == Page::Tuning
                    || self.nav.current == Page::Services
                    || self.notices),
        );
        if rgb && self.nav.current == Page::Keyboard || page > 0. {
            return;
        }
        if self.nav.current == Page::Tuning {
            let custom = if preview {
                self.motion.mode == 3
            } else {
                s.mode == Some(3) && self.pending.is_none() && s.online == Some(true)
            };
            if tuning::show(
                ui,
                preview,
                custom,
                accent,
                t < self.failed_until,
                self.motion.mode >= 2,
            ) {
                self.select_mode(3, t, preview, s);
            }
            return;
        }
        if self.nav.current == Page::Power {
            self.power.show(ui, &self.data, accent, preview);
            return;
        }
        if self.nav.current == Page::Cpu {
            if cpu::show(ui, preview, accent) {
                self.nav.current = Page::Tuning;
            }
            return;
        }
        if self.nav.current == Page::Services {
            settings::services(ui, preview, accent);
            return;
        }
        if self.nav.current == Page::Settings {
            if self.settings.show(ui, preview, accent, &mut self.updates) {
                self.nav.current = Page::Diagnostics;
            }
            return;
        }
        if self.nav.current != Page::Home {
            panels::show(ui, self.nav.current, s, &mut self.settings, accent, preview);
            return;
        }
        self.home(ui, s, preview, t, anim_t, accent);
    }
}
impl eframe::App for Desk {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.rx.is_some() && self.settings.share {
            hwinfo::publish([None; 2], None);
        }
    }
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if self.rx.is_some() {
            popup::ENABLED.store(
                self.settings.mode_popup,
                std::sync::atomic::Ordering::Relaxed,
            );
            tray::update(ctx, frame, self.settings.close_to_tray);
            self.settings.track(ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(
                !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
            ));
        }
        if self.rx.is_some() {
            graphics::restart(ctx);
            if !tray::background() {
                let [r, g, b] = COLORS[self.motion.mode];
                let accent = self.settings.accent(Color32::from_rgb(r, g, b));
                self.updates.banner(ctx, &self.settings, accent);
            }
        }
        eg::CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ctx, |ui| self.draw(ctx, ui));
        if self.rx.is_none() || !tray::background() {
            let [r, g, b] = COLORS[self.motion.mode];
            if notices::show(
                ctx,
                &mut self.notices,
                self.settings.accent(Color32::from_rgb(r, g, b)),
                self.settings.reduced,
                self.rx.is_none(),
            ) {
                self.nav.current = navigation::Page::Services;
            }
        }
    }
}
fn main() -> eframe::Result {
    let demo = !cfg!(windows) || std::env::args().any(|x| x == "--demo");
    #[cfg(windows)]
    if !demo && std::env::args().any(|x| x == "--status") {
        if settings::Settings::load().cli {
            if let Ok(report) = std::fs::read_to_string(monitor::folder().join("status.txt")) {
                println!("{report}");
            }
        }
        return Ok(());
    }
    let _instance = match tray::acquire(demo) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            if !demo {
                tray::existing();
            }
            return Ok(());
        }
        Err(e) => return Err(eframe::Error::AppCreation(Box::new(e))),
    };
    if !demo && tray::existing() {
        return Ok(());
    }
    #[cfg(windows)]
    if !demo {
        let settings = settings::Settings::load();
        if std::env::args().any(|s| s == "--tray") && !settings.startup {
            return Ok(());
        }
        popup::ENABLED.store(settings.mode_popup, std::sync::atomic::Ordering::Relaxed);
        popup::start();
    }
    let mut opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(IconData {
                rgba: include_bytes!(concat!(env!("OUT_DIR"), "/ring.rgba")).to_vec(),
                width: 64,
                height: 64,
            })
            .with_inner_size([1088., 680.])
            .with_min_inner_size([816., 510.]),
        ..Default::default()
    };
    if !demo {
        if let Some(pos) = settings::position() {
            opts.viewport = opts.viewport.with_position(pos);
        }
    }
    eframe::run_native(
        "Early Access LOQVerse 0.2",
        opts,
        Box::new(move |cc| Ok(Box::new(Desk::new(&cc.egui_ctx, demo)))),
    )
}
fn mode_icon(mode: usize) -> IconData {
    let mut rgba = include_bytes!(concat!(env!("OUT_DIR"), "/ring.rgba")).to_vec();
    let color = COLORS[mode];
    for pixel in rgba.chunks_exact_mut(4) {
        let intensity = pixel[0];
        pixel[0] = ((color[0] as u16 * intensity as u16) / 255) as u8;
        pixel[1] = ((color[1] as u16 * intensity as u16) / 255) as u8;
        pixel[2] = ((color[2] as u16 * intensity as u16) / 255) as u8;
    }
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timings() {
        let mut a = Motion::default();
        for i in [0, 1, 2, 3] {
            a.change(i, 0.);
            assert!(a.dur <= 0.7);
            assert_eq!(a.frame(0.29).0, COLORS[i]);
            let (c, x, _, kick, p) = a.frame(5.);
            assert_eq!(c, COLORS[i]);
            assert_eq!(x, XS[i]);
            assert_eq!(kick, 0.);
            assert_eq!(p, 1.);
            assert_eq!(a.frame(0.8).3, 0.);
        }
    }
    #[test]
    fn interrupted() {
        let mut a = Motion::default();
        a.change(2, 0.);
        let f = a.frame(0.31);
        a.change(3, 0.31);
        let g = a.frame(0.31);
        assert_eq!(f.0, g.0);
        assert_eq!(f.1, g.1);
        assert!(((f.2 - g.2) * 3.).sin().abs() < 0.001);
    }
    #[test]
    fn rapid_mode_clicks_at_display_scales() {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let ctx = Context::default();
            let mut app = Desk::new(&ctx, true);
            let size = vec2(1920., 960.) / scale;
            let header = navigation::HEIGHT;

            app.nav.current = navigation::Page::Home;
            let mut time = 0.;
            let mut render = |app: &mut Desk, events| {
                time += 0.016;
                let mut input = RawInput {
                    time: Some(time),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                let output = ctx.run(input, |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| app.draw(ctx, ui));
                });
                assert_eq!(output.pixels_per_point, scale);
            };
            render(&mut app, vec![]);
            for mode in [2, 0, 3, 1, 0, 2, 3, 3] {
                let pos = pos2(
                    size.x * (260. + 280. * mode as f32) / 1360.,
                    header + 581. * (size.y - header) / 850.,
                );
                let start = app.motion.start;
                let same = app.motion.mode == mode;
                for pressed in [true, false] {
                    render(
                        &mut app,
                        vec![
                            Event::PointerMoved(pos),
                            Event::PointerButton {
                                pos,
                                button: PointerButton::Primary,
                                pressed,
                                modifiers: Modifiers::NONE,
                            },
                        ],
                    );
                }
                assert_eq!(app.motion.mode, mode);
                assert_eq!(start == app.motion.start, same);
            }
        }
    }
    #[test]
    fn drawer_blocks_modes_and_preserves_dashboard() {
        let ctx = Context::default();
        let mut app = Desk::new(&ctx, true);
        let mut time = 0.;
        let mut frame = |app: &mut Desk, events| {
            time += 0.016;
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 850.))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| app.draw(ctx, ui));
                },
            );
        };
        frame(&mut app, vec![]);
        let mut click = |app: &mut Desk, x, y| {
            let pos = pos2(x, y);
            for pressed in [true, false] {
                frame(
                    app,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            for _ in 0..25 {
                frame(app, vec![]);
            }
        };
        click(&mut app, 506., 30.);
        assert!(app.nav.current == navigation::Page::Power);
        click(&mut app, 622., 30.);
        assert!(app.nav.current == navigation::Page::Keyboard);
        click(&mut app, 390., 30.);
        assert!(app.nav.current == navigation::Page::Home);
        assert_eq!(app.data.len(), 61);
        for n in 0..4 {
            let x = 680. + (n as f32 - 1.5) * 1360. * 0.43 / 4.;
            click(&mut app, x, 60. + 790. * 466. / 850.);
            assert_eq!(
                ctx.data_mut(|d| d.get_temp::<i32>(Id::new("home graphics")))
                    .unwrap_or(0),
                n
            );
            assert_eq!(app.request.load(std::sync::atomic::Ordering::Relaxed), 0);
        }
        click(&mut app, 1100., 600.);
        assert_eq!(app.motion.mode, 3);
    }
    #[test]
    fn dashboard() {
        let ctx = Context::default();
        let mut app = Desk::new(&ctx, true);
        for i in 0..4 {
            app.motion.change(i, 0.);
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 850.))),
                    time: Some(6. + i as f64),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE.fill(Color32::BLACK))
                        .show(ctx, |ui| app.draw(ctx, ui));
                },
            );
            let meshes = ctx.tessellate(out.shapes, 1.);
            assert!(!meshes.is_empty());
            for item in &meshes {
                if let eg::epaint::Primitive::Mesh(mesh) = &item.primitive {
                    assert!(mesh.is_valid());
                    assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                }
            }
        }
    }
    #[test]
    fn power_page_at_display_scales() {
        for size in [vec2(816., 510.), vec2(1360., 850.), vec2(1920., 1080.)] {
            let ctx = Context::default();
            let mut app = Desk::new(&ctx, true);
            app.nav.current = navigation::Page::Tuning;
            app.motion.change(3, 0.);
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    time: Some(5.),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| app.draw(ctx, ui));
                },
            );
            assert!(!output.shapes.is_empty());
            assert!(ctx
                .tessellate(output.shapes, 1.)
                .iter()
                .all(|shape| match &shape.primitive {
                    eg::epaint::Primitive::Mesh(mesh) => mesh.is_valid(),
                    _ => true,
                }));
        }
    }
}
