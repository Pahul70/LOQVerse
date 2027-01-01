use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub start_minimized: bool,
    pub minimize: bool,
    pub remember: bool,
    pub last_mode: Option<usize>,
    pub lock: bool,
    pub position: bool,
    pub compact: bool,
    pub reduced: bool,
    pub dashboard: bool,
    pub advanced: bool,
    pub gpu: bool,
    pub osd: bool,
    pub games: String,
    pub game_mode: u8,
    pub share: bool,
    pub interval: u32,
    pub graph: u32,
    pub fahrenheit: bool,
    pub logging: bool,
    pub debug: bool,
    pub bindings: [u8; 6],
    pub excluded: Vec<u32>,
    pub smart: bool,
    pub icon_mask: u16,
    pub backdrop: u8,
    pub wall: String,
    pub custom: bool,
    pub color: [u8; 3],
    pub repo: String,
    pub channel: u8,
    pub days: u32,
    pub notify: bool,
    pub sync: bool,
    pub plans: [String; 4],
    pub cli: bool,
    #[serde(skip)]
    pub message: String,
    #[serde(skip)]
    pos: Option<([f32; 2], std::time::Instant)>,
    pub mode_popup: bool,
    pub close_to_tray: bool,
    pub startup: bool,
    pub laptop_wallpaper: bool,
    pub always_on_top: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            start_minimized: true,
            minimize: false,
            remember: false,
            last_mode: None,
            lock: false,
            position: true,
            compact: false,
            reduced: false,
            dashboard: false,
            advanced: true,
            gpu: true,
            osd: false,
            games: String::new(),
            game_mode: 0,
            share: false,
            interval: 1,
            graph: 1,
            fahrenheit: false,
            logging: false,
            debug: false,
            bindings: [0; 6],
            excluded: vec![],
            smart: false,
            icon_mask: 1023,
            backdrop: 0,
            wall: String::new(),
            custom: false,
            color: [54, 138, 255],
            repo: crate::updates::OFFICIAL.into(),
            channel: 2,
            days: 1,
            notify: true,
            sync: false,
            plans: Default::default(),
            cli: false,
            message: String::new(),
            pos: None,
            mode_popup: true,
            close_to_tray: true,
            startup: true,
            laptop_wallpaper: true,
            always_on_top: false,
        }
    }
}
fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("LOQ-Verse/settings.json"))
}

#[cfg(test)]
#[test]
fn upgrade_only_migrates_unconfigured_feeds() {
    let old: Settings = serde_json::from_str(r#"{"repo":"","days":0,"channel":0}"#).unwrap();
    let migrated = old.bounded();
    assert_eq!(migrated.repo, crate::updates::OFFICIAL);
    assert_eq!((migrated.days, migrated.channel), (1, 2));
    let manual: Settings =
        serde_json::from_str(r#"{"repo":"Pahul70/LOQVerse","days":0,"channel":0}"#).unwrap();
    let manual = manual.bounded();
    assert_eq!((manual.days, manual.channel), (0, 0));
}

impl Settings {
    fn bounded(mut self) -> Self {
        // Previous installers shipped with an empty, unconfigured release feed.
        if self.repo.trim().is_empty() {
            self.repo = crate::updates::OFFICIAL.into();
            self.channel = 2;
            self.days = 1;
        }
        self.graph = self.graph.clamp(1, 5);
        self.interval = self.interval.clamp(1, 5);
        self.channel = self.channel.min(2);
        if !matches!(self.days, 0 | 1 | 7) {
            self.days = 1;
        }
        self
    }
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .unwrap_or_default()
            .bounded()
    }
    pub fn show_osd(&self, ctx: &Context) -> bool {
        if !self.osd {
            return false;
        }
        if !matches!(self.game_mode, 1 | 2) {
            return true;
        }
        let id = Id::new("foreground filter");
        if let Some((when, v)) = ctx.data_mut(|d| d.get_temp::<(std::time::Instant, bool)>(id)) {
            if when.elapsed().as_millis() < 500 {
                return v;
            }
        }
        let v = foreground(self.game_mode, &self.games);
        ctx.data_mut(|d| d.insert_temp(id, (std::time::Instant::now(), v)));
        v
    }
    pub fn track(&mut self, ctx: &Context) {
        if !self.position || crate::tray::HIDDEN.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        if let Some(p) = ctx.input(|i| {
            i.viewport()
                .outer_rect
                .filter(|_| {
                    i.viewport().maximized != Some(true)
                        && i.viewport().fullscreen != Some(true)
                        && i.viewport().minimized != Some(true)
                })
                .map(|v| [v.min.x, v.min.y])
        }) {
            if self.pos.map(|q| q.0) != Some(p) {
                self.pos = Some((p, std::time::Instant::now()));
            } else if let Some((_, time)) = self.pos {
                if time.elapsed().as_millis() > 400 && self.pos.unwrap().0[0].is_finite() {
                    let id = Id::new("saved window");
                    if ctx.data_mut(|d| d.get_temp::<[f32; 2]>(id)) != Some(p) {
                        crate::panels::export(
                            "position.json",
                            &serde_json::to_string(&p).unwrap_or_default(),
                        );
                        ctx.data_mut(|d| d.insert_temp(id, p));
                    }
                }
            }
        }
    }
    pub fn accent(&self, c: Color32) -> Color32 {
        if self.custom {
            Color32::from_rgb(self.color[0], self.color[1], self.color[2])
        } else {
            c
        }
    }
    pub fn apply(&self) {
        use crate::monitor::*;
        use std::sync::atomic::Ordering::Relaxed;
        INTERVAL.store(self.interval.clamp(1, 5), Relaxed);
        GPU.store(self.gpu, Relaxed);
        SHARE.store(self.share, Relaxed);
        LOG.store(
            if self.logging {
                1 + self.debug as u32
            } else {
                0
            },
            Relaxed,
        );
        crate::shortcuts::configure(self);
        crate::popup::MASK.store(self.icon_mask, Relaxed);
        crate::tray::MINIMIZE.store(self.minimize, Relaxed);
    }
    pub fn save(&self) {
        self.apply();
        if let Some(path) = path() {
            if let Some(dir) = path.parent() {
                if std::fs::create_dir_all(dir).is_ok() {
                    if let Ok(bytes) = serde_json::to_vec_pretty(self) {
                        let _ = std::fs::write(path, bytes);
                    }
                }
            }
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        preview: bool,
        accent: Color32,
        updates: &mut crate::updates::Updates,
    ) -> bool {
        let mut diagnostics = false;
        let mut changed = false;
        let width = ui.available_width();
        let key = Id::new("settings category");
        let mut tab = ui
            .data_mut(|d| d.get_temp::<usize>(key))
            .unwrap_or_default();
        Frame::NONE
            .inner_margin(Margin::symmetric(28, 20))
            .show(ui, |ui| {
                ui.set_width(width - 56.);
                ui.heading(
                    RichText::new("Settings")
                        .monospace()
                        .size(32.)
                        .color(super::FG),
                );
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    let size = vec2(ui.available_width() / 6., 38.);
                    for (i, name) in [
                        "General",
                        "Appearance",
                        "Monitoring",
                        "Controls",
                        "System",
                        "About",
                    ]
                    .iter()
                    .enumerate()
                    {
                        let (r, response) = ui.allocate_exact_size(size, Sense::click());
                        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            tab = i;
                        }
                        let selected = i == tab;
                        let p = ui.painter();
                        if selected {
                            p.rect_filled(r, 0., accent.gamma_multiply(0.065));
                        }
                        p.hline(
                            r.x_range(),
                            r.bottom(),
                            Stroke::new(
                                if selected { 2_f32 } else { 1_f32 },
                                if selected {
                                    accent
                                } else {
                                    Color32::from_white_alpha(36)
                                },
                            ),
                        );
                        p.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            name,
                            FontId::proportional((size.x / 8.).clamp(12., 16.)),
                            if selected { super::FG } else { super::DIM },
                        );
                    }
                });
            });
        ui.data_mut(|d| d.insert_temp(key, tab));
        let content = |ui: &mut Ui| {
            ui.set_width((width - 66.).max(280.));
            ui.spacing_mut().item_spacing = vec2(10., 6.);
            let section = |ui: &mut Ui, title: &str| {
                ui.add_space(8.);
                crate::tuning::section(ui, title, accent);
                ui.add_space(5.);
            };
            macro_rules! switch {
                ($k:ident,$label:expr,$help:expr) => {
                    changed |= toggle(ui, $label, $help, &mut self.$k, accent)
                };
            }

            if tab == 0 {
                section(ui, "Windows");
                #[cfg(windows)]
                if !preview {
                    changed |= toggle(
                        ui,
                        "Start with Windows",
                        "Launch when you sign in.",
                        &mut self.startup,
                        accent,
                    );
                    changed |= toggle(
                        ui,
                        "Close to system tray",
                        "Keep hotkeys active. Right-click the tray icon to quit.",
                        &mut self.close_to_tray,
                        accent,
                    );
                }
                changed |= toggle(
                    ui,
                    "Always on top",
                    "Keep the dashboard above other windows.",
                    &mut self.always_on_top,
                    accent,
                );
                switch!(
                    start_minimized,
                    "Start minimized",
                    "Open in the tray at Windows sign-in."
                );
                switch!(
                    minimize,
                    "Minimize to tray",
                    "Hide the window when you press minimize."
                );
                switch!(lock, "Lock window size", "Prevent resizing until unlocked.");
                switch!(
                    position,
                    "Remember window position",
                    "Restore the last visible location on launch."
                );
                switch!(
                    dashboard,
                    "Start on Dashboard",
                    "Open the detailed hardware view at launch."
                );
                if !preview {
                    switch!(
                        remember,
                        "Restore last mode",
                        "Reapply the last confirmed mode on launch when power allows."
                    );
                }
                switch!(
                    notify,
                    "Command notifications",
                    "Show firmware confirmations on the controls page."
                );
            }
            if tab == 1 {
                section(ui, "Appearance");
                switch!(
                    compact,
                    "Compact layout",
                    "Fit more controls on smaller screens."
                );
                switch!(
                    reduced,
                    "Reduced motion",
                    "Skip the ring and keyboard transitions."
                );
                switch!(
                    custom,
                    "Custom interface accent",
                    "Leave off to follow the active power mode."
                );
                if self.custom {
                    changed |= ui.color_edit_button_srgb(&mut self.color).changed();
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Backdrop");
                    for (i, title) in ["Mode glow", "Desktop", "Custom image", "Black"]
                        .into_iter()
                        .enumerate()
                    {
                        changed |= ui
                            .selectable_value(&mut self.backdrop, i as u8, title)
                            .changed();
                    }
                });

                if self.backdrop == 2 {
                    let id = Id::new("wall path");
                    let mut path = ui
                        .data_mut(|d| d.get_temp::<String>(id))
                        .unwrap_or_else(|| self.wall.clone());

                    ui.horizontal_wrapped(|ui| {
                        ui.add(TextEdit::singleline(&mut path).hint_text("Local PNG or JPEG path"));
                        if ui.button("Set image").clicked() {
                            let name = path.trim().trim_matches('"');
                            if crate::chassis::background_image(ui.ctx(), Some(name)).is_some() {
                                self.wall = name.to_owned();
                                changed = true;
                                self.message.clear();
                            } else {
                                self.message = "Choose a local PNG or JPEG under 24 MB.".into();
                            }
                        }
                        if ui.button("Clear").clicked() {
                            path.clear();
                            self.wall.clear();
                            self.backdrop = 0;
                            changed = true;
                        }
                    });

                    ui.data_mut(|d| d.insert_temp(id, path));
                    if self.message.starts_with("Choose") {
                        ui.colored_label(crate::DIM, &self.message);
                    }
                }
                ui.add_space(10.);
                section(ui, "Device preview");
                let (photo, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 150.), Sense::hover());
                crate::chassis::draw(
                    ui.painter(),
                    photo.shrink(5.),
                    accent,
                    self.laptop_wallpaper,
                );

                changed |= toggle(
                    ui,
                    "Desktop wallpaper",
                    "Show your Windows wallpaper on the laptop display.",
                    &mut self.laptop_wallpaper,
                    accent,
                );
                changed |= toggle(
                    ui,
                    "Mode and hotkey icons",
                    "Show a floating icon in the active mode color.",
                    &mut self.mode_popup,
                    accent,
                );
            }
            #[cfg(windows)]
            if !preview && tab == 5 {
                if let Some(hw) = crate::sensors::win::IDENTITY.get() {
                    section(ui, "Detected hardware");
                    Grid::new("device-details")
                        .spacing(vec2(24., 8.))
                        .show(ui, |ui| {
                            for (label, value) in [
                                ("Model", &hw.model),
                                ("Processor", &hw.cpu),
                                ("Graphics", &hw.gpu),
                                ("System drive", &hw.drive),
                            ] {
                                ui.colored_label(super::DIM, label);
                                ui.label(value);
                                ui.end_row();
                            }
                        });
                }
            }
            if !preview && tab == 3 {
                section(ui, "Smart keys & notifications");
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(crate::DIM, "Preview mode icons");
                    for (i, name) in ["Quiet", "Balanced", "Performance", "Custom"]
                        .into_iter()
                        .enumerate()
                    {
                        if ui.button(name).clicked() {
                            crate::popup::preview(i);
                        }
                    }
                });
                changed |= crate::shortcuts::show(ui, self);
                let names = [
                    "Mode",
                    "Lock",
                    "Camera",
                    "Keyboard",
                    "Microphone",
                    "Airplane",
                    "Brightness",
                    "Touchpad",
                    "60 Hz",
                    "144 Hz",
                ];

                ui.horizontal_wrapped(|ui| {
                    for (i, n) in names.iter().enumerate() {
                        let mut on = self.icon_mask & (1 << i) != 0;
                        if ui.checkbox(&mut on, *n).changed() {
                            self.icon_mask ^= 1 << i;
                            changed = true;
                        }
                    }
                });

                let last = crate::popup::LAST.load(std::sync::atomic::Ordering::Relaxed);

                let code = crate::osd::KEY.load(std::sync::atomic::Ordering::Relaxed);

                ui.colored_label(
                    crate::DIM,
                    format!(
                        "Last event   {}    /    Lenovo utility code   {}",
                        names
                            .get(match last {
                                60 => 8,
                                144 => 9,
                                i => i as usize,
                            })
                            .unwrap_or(&"—"),
                        if code == 0 {
                            "—".into()
                        } else {
                            code.to_string()
                        }
                    ),
                );
            }
            if tab == 2 {
                section(ui, "Monitoring");
                switch!(
                    advanced,
                    "Detailed sensors",
                    "Read extra clocks, battery details and temperatures on demand."
                );
                switch!(gpu, "Monitor NVIDIA GPU", "Disable to reduce GPU wake-ups.");
                switch!(
                    osd,
                    "Floating sensor display",
                    "Drag the panel to move it. Hides with the main window."
                );
                if self.osd {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Game detection");
                        for (i, label) in ["Always show", "Fullscreen", "Process list"]
                            .into_iter()
                            .enumerate()
                        {
                            changed |= ui
                                .selectable_value(&mut self.game_mode, i as u8, label)
                                .changed();
                        }
                    });

                    if self.game_mode == 2 {
                        changed |= ui
                            .add(
                                TextEdit::singleline(&mut self.games)
                                    .hint_text("game.exe, another.exe")
                                    .char_limit(512),
                            )
                            .changed();
                    }
                }
                ui.add_space(8.);
                for (label, v) in [
                    ("Sensor interval", &mut self.interval),
                    ("Graph interval", &mut self.graph),
                ] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label);
                        for n in [1, 2, 3, 5] {
                            changed |= ui
                                .selectable_value(
                                    v,
                                    n,
                                    if label.starts_with("Graph") {
                                        format!("{}× sensors", n)
                                    } else {
                                        format!("{n} s")
                                    },
                                )
                                .changed();
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("Temperature");
                    changed |= ui
                        .selectable_value(&mut self.fahrenheit, false, "°C")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut self.fahrenheit, true, "°F")
                        .changed();
                });
            }
            if tab == 3 && preview {
                ui.colored_label(
                    crate::DIM,
                    "Smart keys and power plans are available in the installed app.",
                );
            }
            if !preview && tab == 3 {
                section(ui, "Power & smart keys");
                let (snap, busy, msg) = crate::tuning::current();
                crate::panels::control(
                    ui,
                    &snap,
                    8,
                    "Include Custom in Fn + Q",
                    &["Off", "On"],
                    !busy,
                );
                if !msg.is_empty() {
                    ui.colored_label(crate::DIM, msg);
                }
                switch!(
                    sync,
                    "Sync Windows power plans",
                    "Choose a plan for each confirmed Lenovo mode."
                );
                if self.sync {
                    changed |= crate::windows_settings::plans(ui, &mut self.plans);
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Power options").clicked() {
                        let _ = std::process::Command::new("control.exe")
                            .arg("powercfg.cpl")
                            .spawn();
                    }
                    crate::windows_settings::settings_link(
                        ui,
                        "Power & sleep",
                        "ms-settings:powersleep",
                    );
                    crate::windows_settings::settings_link(ui, "Display", "ms-settings:display");
                });
            }
            if !preview && tab == 4 {
                section(ui, "Integrations");
                switch!(
                    share,
                    "Share with HWiNFO64",
                    "Publish fan speeds and battery temperature while the window is open."
                );
                switch!(
                    cli,
                    "Command line",
                    "Allow --status to export a local sensor report while running."
                );
                if self.cli {
                    ui.monospace("loq-verse.exe --status");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Add to user PATH").clicked() {
                            self.message = crate::windows_settings::cli_path(true);
                        }
                        if ui.button("Remove from PATH").clicked() {
                            self.message = crate::windows_settings::cli_path(false);
                        }
                    });

                    ui.colored_label(crate::DIM, "Only the installed LOQ-Verse directory is changed. Open a new terminal afterward.");
                }
            }
            if tab == 4 {
                section(ui, "Diagnostics");
                switch!(
                    logging,
                    "Local logging",
                    "Keep a rolling log of sensor and command events."
                );
                if self.logging {
                    switch!(debug, "Debug logging", "Include readings at each refresh.");
                }
                ui.horizontal_wrapped(|ui| {
                    diagnostics = ui.button("Open diagnostics").clicked();
                    if ui.button("Open folder").clicked() {
                        open_folder();
                    }
                    if ui.button("Export settings").clicked() {
                        self.message = crate::panels::export(
                            "preferences.json",
                            &serde_json::to_string_pretty(self).unwrap_or_default(),
                        );
                    }
                    if ui.button("Back up").clicked() {
                        self.message = crate::panels::export(
                            "backup.json",
                            &serde_json::to_string_pretty(self).unwrap_or_default(),
                        );
                    }
                    for (i, title) in ["Restore backup", "Reset to defaults"].iter().enumerate() {
                        if ui.button(*title).clicked() {
                            ui.data_mut(|d| d.insert_temp(Id::new("confirm settings"), i));
                        }
                    }
                });
                if let Some(i) = ui.data_mut(|d| d.get_temp::<usize>(Id::new("confirm settings"))) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Replace preferences including startup and power options?");
                        if ui.button("Confirm").clicked() {
                            if let Some(new) = if i == 1 {
                                Some(Self::default())
                            } else {
                                std::fs::read(crate::monitor::folder().join("backup.json"))
                                    .ok()
                                    .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
                                    .map(Self::bounded)
                            } {
                                *self = new;
                                changed = true;
                                self.message = "Preferences replaced".into();
                            } else {
                                self.message = "Backup missing or invalid".into();
                            }
                            ui.data_mut(|d| d.remove::<usize>(Id::new("confirm settings")));
                        }
                        if ui.button("Cancel").clicked() {
                            ui.data_mut(|d| d.remove::<usize>(Id::new("confirm settings")));
                        }
                    });
                }
                ui.label(&self.message);
            }
            if tab == 5 {
                section(ui, "Early Access LOQVerse 0.2");
                ui.label("Independent Windows control center for Lenovo LOQ.");
                if !preview {
                    changed |= updates.show(ui, self);
                }
            }
            ui.add_space(30.);
        };
        ScrollArea::vertical()
            .auto_shrink([false, true])
            .id_salt(("preferences", tab))
            .show(ui, |ui| {
                Frame::NONE
                    .inner_margin(Margin::symmetric(28, 0))
                    .show(ui, content);
            });
        if changed {
            self.save();
        }
        diagnostics
    }
}
pub fn position() -> Option<[f32; 2]> {
    if !Settings::load().position {
        return None;
    }
    let p: [f32; 2] = serde_json::from_slice(
        &std::fs::read(crate::monitor::folder().join("position.json")).ok()?,
    )
    .ok()?;
    (p[0] >= 0.
        && p[1] >= 0.
        && p[0]
            < unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(0) } as f32
                - 100.
        && p[1]
            < unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(1) } as f32
                - 100.)
        .then_some(p)
}
pub fn open_folder() {
    let p = crate::monitor::folder();
    if std::fs::create_dir_all(&p).is_ok() {
        let _ = std::process::Command::new("explorer.exe").arg(p).spawn();
    }
}
fn toggle(ui: &mut Ui, title: &str, detail: &str, value: &mut bool, accent: Color32) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *value = !*value;
    }
    let p = ui.painter();
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("row"),
        response.hovered(),
        ui.style().animation_time,
    );
    p.rect_filled(r, 6., Color32::from_white_alpha((10. * hover) as u8));
    p.hline(
        r.x_range(),
        r.bottom(),
        Stroke::new(1_f32, Color32::from_white_alpha(19)),
    );
    p.text(
        r.left_center() + vec2(16., -10.),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(16.),
        super::FG,
    );
    p.text(
        r.left_center() + vec2(16., 11.),
        Align2::LEFT_CENTER,
        detail,
        FontId::proportional(13.),
        super::DIM,
    );
    let center = r.right_center() - vec2(40., 0.);
    let t =
        ui.ctx()
            .animate_bool_with_time(response.id.with(title), *value, ui.style().animation_time);
    p.rect_filled(
        Rect::from_center_size(center, vec2(42., 18.)),
        11.,
        Color32::from_gray(48).blend(accent.gamma_multiply(t)),
    );
    p.circle_filled(
        center + vec2(24. * crate::smooth(t) - 12., 0.),
        6.,
        Color32::from_gray((255. - 240. * t) as u8),
    );
    response.clicked()
}
fn foreground(mode: u8, games: &str) -> bool {
    use windows_sys::Win32::{
        Foundation::*, Graphics::Gdi::*, System::Threading::*, UI::WindowsAndMessaging::*,
    };
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() || h == GetShellWindow() || h == GetDesktopWindow() {
            return false;
        }
        if mode == 1 {
            let mut r: RECT = std::mem::zeroed();
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetWindowRect(h, &mut r) == 0
                || GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) == 0
            {
                return false;
            }
            let m = info.rcMonitor;
            return r.left <= m.left
                && r.top <= m.top
                && r.right >= m.right
                && r.bottom >= m.bottom;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return false;
        }
        let exe = String::from_utf16_lossy(&path[..len as usize]);
        let name = exe.rsplit('\\').next().unwrap_or("");
        games
            .split(',')
            .any(|v| !v.trim().is_empty() && v.trim().eq_ignore_ascii_case(name))
    }
}
pub fn services(ui: &mut Ui, preview: bool, accent: Color32) {
    ScrollArea::vertical().auto_shrink([false,true]).id_salt("services").show(ui,|ui|{
 Frame::NONE.inner_margin(28).show(ui,|ui|{
 ui.heading(RichText::new("Services").monospace().size(32.).color(super::FG));
 let section=|ui:&mut Ui,label:&str|{ui.add_space(18.);crate::tuning::section(ui,label,accent);ui.add_space(6.);};section(ui, "Helper startup check");
                let summary = crate::tuning::current().0.platform.startup;
                if !preview && !summary.is_empty() {
                    ui.label(summary);
                } else {
                    ui.colored_label(crate::DIM,
                        "Startup details unavailable. Check that the matching helper is installed.",
                    );
                }
                section(ui, "Tuning tools");
                if !preview {
                    crate::voltage_ui::tools_panel(ui, accent);
                }
                section(ui, "Lenovo services");
                if preview {
                    ui.colored_label(crate::DIM, "Available in the installed app.");
                } else {
                    ui.colored_label(crate::DIM, "Vantage and ImController can reapply power profiles. Hotkeys can duplicate overlays. Disable only if you see a conflict.");
                    crate::tuning::overlay_control(ui, false);
                }
            });});
}
