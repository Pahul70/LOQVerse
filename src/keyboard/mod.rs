mod board;
mod effects;
mod player;
use super::{DIM, FG};
use effects::{blend, render, Effect, Frame, Profile, Zones, ALL, DEFAULT};
use eframe::egui::*;
use player::{Message, Player};
use std::{fs, path::PathBuf, time::Duration};

#[derive(Default)]
pub struct Keyboard {
    player: Option<Player>,
    draft: Profile,
    last: Option<Profile>,
    zone: usize,
    frame: usize,
    tab: usize,
    presets: Vec<Profile>,
    chosen: usize,
    loaded: bool,
    notice: String,
    json: String,
    playing: bool,
    last_heat: Option<[Option<f32>; 2]>,
}
fn storage() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("LOQ-Verse")
            .join("presets.json"),
    )
}
fn parse(text: &str) -> Option<Profile> {
    if text.len() > 131072 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    if !v.is_object() || (v.get("effect").is_none() && v.get("frames").is_none()) {
        return None;
    }
    let sequence = v.get("effect").is_none();
    let mut p: Profile = serde_json::from_value(v).ok()?;
    if sequence {
        p.effect = Effect::Sequence;
    }
    p.valid().then_some(p)
}
fn store(presets: &[Profile]) -> std::io::Result<()> {
    let path = storage().ok_or(std::io::ErrorKind::NotFound)?;
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(presets)?)?;
    fs::rename(tmp, path)
}
fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}
struct Layout {
    origin: Pos2,
    k: f32,
    w: f32,
    h: f32,
    accent: Color32,
}
impl Layout {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x * self.w, y * self.h)
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), vec2(w * self.w, h * self.h))
    }
    fn label(&self, ui: &Ui, x: f32, y: f32, s: &str, size: f32, c: Color32) {
        ui.painter().text(
            self.at(x, y),
            Align2::LEFT_CENTER,
            s,
            if size >= 26. {
                FontId::monospace(size * self.k)
            } else {
                FontId::proportional(size * self.k)
            },
            c,
        );
    }
    fn button(&self, ui: &mut Ui, x: f32, y: f32, w: f32, s: &str, on: bool) -> bool {
        let r = self.rect(x, y, w, 40.);
        let response = ui
            .interact(r, Id::new(("kb", x as i32, y as i32, s)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let c = if on {
            self.accent.gamma_multiply(0.10)
        } else if response.hovered() {
            Color32::from_gray(42)
        } else {
            Color32::from_gray(24)
        };
        ui.painter().rect(
            r,
            3. * self.k,
            c,
            Stroke::new(
                self.k,
                if on {
                    self.accent.gamma_multiply(0.65)
                } else {
                    Color32::from_gray(47)
                },
            ),
            StrokeKind::Inside,
        );
        if on {
            ui.painter().hline(
                r.x_range(),
                r.bottom(),
                Stroke::new(2. * self.k, self.accent),
            );
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            s,
            FontId::proportional(17. * self.k),
            if on { self.accent } else { FG },
        );
        response.clicked()
    }
    fn column(&self, ui: &mut Ui, x: f32, w: f32) -> Ui {
        let mut col = ui.new_child(
            UiBuilder::new()
                .max_rect(self.rect(x, 563., w, 178.))
                .layout(eframe::egui::Layout::top_down(Align::Min)),
        );
        col.spacing_mut().slider_width = w * self.w - 70. * self.k;
        col
    }
}
impl Keyboard {
    pub fn suspend_preview(&mut self) {
        if self.last.take().is_some() {
            if let Some(player) = &self.player {
                let _ = player.tx.send(Message::Preview(None));
            }
        }
    }
    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if let Some(path) = storage().filter(|p| p.is_file()) {
            match fs::read(path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Vec<Profile>>(&b).ok())
            {
                Some(v) if v.len() <= 64 && v.iter().all(Profile::valid) => self.presets = v,
                _ => self.notice = "Cannot read local presets".into(),
            }
        }
    }
    fn preview(&self) -> Profile {
        let mut p = self.draft.clone();
        if self.tab == 1 && !self.playing {
            p.colors = p.frames[self.frame].zones;
            p.effect = Effect::Static;
        }
        p
    }
    fn zones(&mut self) -> &mut Zones {
        if self.tab == 1 {
            &mut self.draft.frames[self.frame].zones
        } else {
            &mut self.draft.colors
        }
    }
    fn choose(&mut self, p: Profile) {
        self.frame = 0;
        self.playing = true;
        self.tab = if p.effect == Effect::Sequence { 1 } else { 0 };
        self.draft = p;
        self.notice = "Loaded in preview".into();
    }
    fn persist(&mut self, delete: bool) {
        let mut list = self.presets.clone();
        if delete {
            if list.is_empty() {
                return;
            }
            list.remove(self.chosen);
        } else {
            self.draft.name = self.draft.name.trim().to_owned();
            if !self.draft.valid() {
                self.notice = "Enter a preset name".into();
                return;
            }
            if let Some(old) = list.iter_mut().find(|p| p.name == self.draft.name) {
                *old = self.draft.clone();
            } else if list.len() < 64 {
                list.push(self.draft.clone());
            } else {
                self.notice = "64 presets saved".into();
                return;
            }
        }
        if store(&list).is_ok() {
            self.chosen = list
                .iter()
                .position(|p| p.name == self.draft.name)
                .unwrap_or(0);
            self.presets = list;
            self.notice = if delete {
                "Preset removed"
            } else {
                "Preset saved"
            }
            .into();
        } else {
            self.notice = "Could not save presets".into();
        }
    }
    pub fn update(
        &mut self,
        ui: &mut Ui,
        page: f32,
        enabled: bool,
        demo: bool,
        heat: [Option<f32>; 2],
        accent: Color32,
    ) {
        if page > 0. && self.player.is_none() {
            self.load();
            self.player = Some(Player::new(demo));
        }
        let Some(player) = &self.player else {
            return;
        };
        if self.last_heat != Some(heat) {
            self.last_heat = Some(heat);
            let _ = player.tx.send(Message::Heat(heat));
        }
        if page == 0. {
            if self.last.take().is_some() {
                let _ = player.tx.send(Message::Preview(None));
            }
            return;
        }
        let view = player.view.lock().unwrap().clone();
        let rect = ui.max_rect();
        let w = rect.width() / 1360.;
        let h = rect.height() / 850.;
        let k = w.min(h);
        let l = Layout {
            origin: rect.min + vec2((1. - page) * 84. * k, 0.),
            k,
            w,
            h,
            accent,
        };
        let mut child = ui.new_child(UiBuilder::new().id_salt("studio").max_rect(rect));
        let ui = &mut child;
        if !enabled {
            ui.disable();
        }
        ui.set_opacity(page);
        let style = ui.style_mut();
        for id in style.text_styles.values_mut() {
            id.size = 18. * k;
        }
        style.spacing.item_spacing = vec2(9., 7.) * k;
        style.spacing.interact_size = vec2(42., 31.) * k;
        style.spacing.button_padding = vec2(10., 5.) * k;
        style.visuals.selection.bg_fill = accent.gamma_multiply(0.28);
        style.visuals.selection.stroke = Stroke::new(k, FG);
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(k, accent);
        let preview = self.preview();
        let colors = if preview.effect == Effect::Static {
            render(&preview, 0., &Default::default())
        } else {
            view.colors
        };
        l.label(ui, 76., 46., "Keyboard", 33., FG);
        l.label(ui, 263., 48., "4-zone RGB", 17., DIM);
        ui.painter().text(
            l.at(1284., 46.),
            Align2::RIGHT_CENTER,
            &view.status,
            FontId::proportional(17. * k),
            DIM,
        );
        let board_rect = l.rect(130., 82., 1100., 323.);
        board::paint(ui.painter(), board_rect, colors, self.zone);
        let bw = (board_rect.width() / 1014.).min(board_rect.height() / 335.) * 1014.;
        for i in 0..4 {
            let hit = Rect::from_min_size(
                pos2(
                    board_rect.center().x - bw / 2. + bw / 4. * i as f32,
                    board_rect.top(),
                ),
                vec2(bw / 4., board_rect.height()),
            );
            if ui
                .interact(hit, Id::new(("keys", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.zone = i;
            }
        }
        for i in 0..5 {
            let x = 162. + i as f32 * 208.;
            let name = if i == 4 {
                "All zones".to_string()
            } else {
                format!("Zone {}", i + 1)
            };
            if l.button(ui, x, 421., 196., &name, self.zone == i) {
                self.zone = i;
            }
            if i < 4 {
                ui.painter()
                    .circle_filled(l.at(x + 29., 441.), 6. * k, rgb(colors[i]));
            }
        }
        ui.painter().line_segment(
            [l.at(76., 483.), l.at(1284., 483.)],
            Stroke::new(k, Color32::from_gray(40)),
        );
        for (i, title) in ["Effects", "Editor", "Presets"].iter().enumerate() {
            if l.button(ui, 76. + i as f32 * 126., 500., 116., title, self.tab == i) {
                if i == 1 && self.tab != 1 {
                    if self.draft.frames == [Frame::default()] {
                        self.draft.frames[0].zones = self.draft.colors;
                    }
                    self.draft.effect = Effect::Sequence;
                    self.playing = false;
                }
                self.tab = i;
                self.notice.clear();
            }
        }
        ui.painter().text(
            l.at(1284., 520.),
            Align2::RIGHT_CENTER,
            if !view.warning.is_empty() {
                view.warning
            } else {
                self.draft.effect.note()
            },
            FontId::proportional(16. * k),
            DIM,
        );
        match self.tab {
            0 => self.effects(ui, &l),
            1 => self.editor(ui, &l),
            _ => self.library(ui, &l),
        }
        if self.tab != 2 {
            self.color(ui, &l);
        }
        let save = l.button(ui, 864., 765., 176., "Save preset", false);
        if save {
            self.tab = 2;
            self.notice = "Name the preset and select Save".into();
        }
        let apply = l.button(
            ui,
            1052.,
            765.,
            232.,
            if demo {
                "Demo · Preview"
            } else {
                "Apply lighting"
            },
            true,
        );
        if apply && !demo {
            self.notice.clear();
            let _ = self
                .player
                .as_ref()
                .unwrap()
                .tx
                .send(Message::Apply(self.draft.clone()));
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let label = if !self.notice.is_empty() {
            self.notice.clone()
        } else if demo {
            "Demo · No keyboard changes".into()
        } else if let Some(effect) = view.running {
            format!("{} applied  /  Edits stay in preview", effect.name())
        } else {
            "Preview only  /  Apply to change the keyboard".into()
        };
        l.label(ui, 76., 785., &label, 17., DIM);
        let next = self.preview();
        if self.last.as_ref() != Some(&next) {
            let _ = self
                .player
                .as_ref()
                .unwrap()
                .tx
                .send(Message::Preview(Some(next.clone())));
            self.last = Some(next);
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        if self.last.as_ref().is_some_and(|p| p.effect.moving()) {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }
    fn color(&mut self, ui: &mut Ui, l: &Layout) {
        let z = self.zone;
        let mut c = self.zones()[z.min(3)];
        let before = c;
        let mut col = l.column(ui, 954., 330.);
        col.label(if z == 4 {
            "All zones".into()
        } else {
            format!("Zone {} color", z + 1)
        });
        col.horizontal(|ui| {
            ui.spacing_mut().interact_size.x = 65. * l.k;
            ui.color_edit_button_srgb(&mut c);
            ui.label(format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]));
        });
        for (i, swatch) in [
            [255, 255, 255],
            [255, 45, 61],
            [255, 157, 39],
            [80, 255, 128],
            [0, 194, 255],
            [61, 98, 255],
            [186, 73, 255],
            [255, 50, 157],
            [0, 0, 0],
        ]
        .iter()
        .enumerate()
        {
            let pos = l.at(968. + i as f32 * 37., 659.);
            ui.painter().circle(
                pos,
                l.k * 12.,
                rgb(*swatch),
                Stroke::new(l.k, Color32::from_gray(76)),
            );
            if ui
                .interact(
                    Rect::from_center_size(pos, Vec2::splat(l.k * 31.)),
                    Id::new(("paint", i)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                c = *swatch;
            }
        }
        if c != before {
            if z == 4 {
                *self.zones() = [c; 4]
            } else {
                self.zones()[z] = c;
            }
        }
        if l.button(ui, 954., 688., 155., "Gradient", false) {
            let a = self.zones()[0];
            let b = self.zones()[3];
            *self.zones() = std::array::from_fn(|i| blend(a, b, i as f32 / 3.));
        }
        if l.button(ui, 1120., 688., 164., "Reset colors", false) {
            *self.zones() = DEFAULT;
        }
    }
    fn effects(&mut self, ui: &mut Ui, l: &Layout) {
        let p = &mut self.draft;
        let mut a = l.column(ui, 76., 395.);
        a.label("Lighting effect");
        ComboBox::from_id_salt("effect")
            .width(365. * l.w)
            .height(310. * l.k)
            .selected_text(p.effect.name())
            .show_ui(&mut a, |ui| {
                for (i, e) in ALL.into_iter().enumerate() {
                    if i == 0 || i == 5 || i == 13 || i == 19 {
                        ui.separator();
                        ui.colored_label(
                            crate::DIM,
                            match i {
                                0 => "Keyboard",
                                5 => "Animated",
                                13 => "Interactive",
                                _ => "Editor",
                            },
                        );
                    }
                    if ui.selectable_value(&mut p.effect, e, e.name()).changed() {
                        p.style = 0;
                        p.rainbow = false;
                        self.notice.clear();
                        if e == Effect::Sequence {
                            self.tab = 1;
                            self.playing = true;
                        }
                    }
                }
            });
        use Effect::*;
        match p.effect {
            Wave | Sweep | Meteor => {
                a.horizontal(|ui| {
                    ui.selectable_value(&mut p.right, false, "Left");
                    ui.selectable_value(&mut p.right, true, "Right");
                    if p.effect == Sweep {
                        ui.checkbox(&mut p.fill, "Fill");
                        if p.fill {
                            ui.checkbox(&mut p.dark, "Black");
                        }
                    }
                });
            }
            Scanner | Typing | Audio => {
                a.checkbox(&mut p.rainbow, "Rainbow colors");
            }
            Lightning | Aurora | Party | Ambient => {
                a.label(if p.effect == Ambient {
                    "Vibrance"
                } else {
                    "Intensity"
                });
                a.add(Slider::new(&mut p.intensity, 0..=100));
            }
            _ => {
                a.weak(if p.effect == Off {
                    "All zones off"
                } else if p.effect.hardware() {
                    "Firmware effect"
                } else {
                    "Software effect"
                });
            }
        }
        let styles: &[&str] = match p.effect {
            Sweep => &["Custom", "RGBW", "Pastel"],
            Typing => &["Fade", "Ripple"],
            Ambient => &["Full screen", "Cinema", "Lower edge"],
            Audio => &["Meter", "Center", "Pulse", "All"],
            _ => &[],
        };
        if !styles.is_empty() {
            a.horizontal(|ui| {
                for (i, s) in styles.iter().enumerate() {
                    ui.selectable_value(&mut p.style, i as u8, *s);
                }
            });
        }
        let mut b = l.column(ui, 494., 366.);
        b.label("Brightness");
        b.add(Slider::new(&mut p.brightness, 0..=100).suffix("%"));
        b.add_space(6. * l.k);
        b.label("Speed");
        b.add_enabled(
            p.effect.moving(),
            Slider::new(&mut p.speed, 1..=100).suffix("%"),
        );
    }
    fn editor(&mut self, ui: &mut Ui, l: &Layout) {
        let p = &mut self.draft;
        let mut a = l.column(ui, 76., 405.);
        a.horizontal(|ui| {
            if ui.button("Prev").clicked() {
                self.frame = (self.frame + p.frames.len() - 1) % p.frames.len();
                self.playing = false;
            }
            ui.label(format!("Frame {} / {}", self.frame + 1, p.frames.len()));
            if ui.button("Next").clicked() {
                self.frame = (self.frame + 1) % p.frames.len();
                self.playing = false;
            }
        });
        a.horizontal(|ui| {
            if ui
                .add_enabled(p.frames.len() < 128, Button::new("+ Frame"))
                .clicked()
            {
                p.frames
                    .insert(self.frame + 1, p.frames[self.frame].clone());
                self.frame += 1;
                self.playing = false;
            }
            if ui
                .add_enabled(p.frames.len() > 1, Button::new("Remove"))
                .clicked()
            {
                p.frames.remove(self.frame);
                self.frame = self.frame.min(p.frames.len() - 1);
                self.playing = false;
            }
            if ui
                .button(if self.playing { "Pause" } else { "Play" })
                .clicked()
            {
                self.playing = !self.playing;
            }
        });
        let f = &mut p.frames[self.frame];
        a.horizontal(|ui| {
            if ui.button("Shift left").clicked() {
                f.zones.rotate_left(1);
            }
            if ui.button("Shift right").clicked() {
                f.zones.rotate_right(1);
            }
            ui.checkbox(&mut p.looping, "Loop");
        });
        let mut b = l.column(ui, 494., 400.);
        b.horizontal(|ui| {
            ui.label("Hold");
            ui.add(
                DragValue::new(&mut f.hold_ms)
                    .range(50..=20000)
                    .speed(10.)
                    .suffix(" ms"),
            );
        });
        b.horizontal(|ui| {
            ui.selectable_value(&mut f.transition_style, "smooth".into(), "Smooth");
            ui.selectable_value(&mut f.transition_style, "quick".into(), "Instant");
        });
        let hold = f.hold_ms;
        let style = f.transition_style.clone();
        if b.button("Apply timing to all frames").clicked() {
            for key in &mut p.frames {
                key.hold_ms = hold;
                key.transition_style = style.clone();
            }
        }
    }
    fn library(&mut self, ui: &mut Ui, l: &Layout) {
        let mut a = l.column(ui, 76., 365.);
        a.label("Preset name");
        a.add(
            TextEdit::singleline(&mut self.draft.name)
                .char_limit(40)
                .desired_width(338. * l.w),
        );
        if a.button("Save").clicked() {
            self.persist(false);
        }
        let mut b = l.column(ui, 476., 352.);
        b.label("Saved on this laptop");
        if self.presets.is_empty() {
            b.weak("No presets yet");
        } else {
            ComboBox::from_id_salt("local")
                .width(315. * l.w)
                .selected_text(&self.presets[self.chosen].name)
                .show_ui(&mut b, |ui| {
                    for (i, p) in self.presets.iter().enumerate() {
                        ui.selectable_value(&mut self.chosen, i, &p.name);
                    }
                });
            b.horizontal(|ui| {
                if ui.button("Load").clicked() {
                    self.choose(self.presets[self.chosen].clone());
                }
                if ui.button("Delete").clicked() {
                    self.persist(true);
                }
            });
        }
        let mut c = l.column(ui, 859., 425.);
        c.label("Profile or keyframe JSON");
        c.add(
            TextEdit::multiline(&mut self.json)
                .char_limit(131072)
                .desired_width(392. * l.w)
                .desired_rows(2)
                .hint_text("Paste JSON here"),
        );
        c.horizontal(|ui| {
            if ui.button("Import").clicked() {
                if let Some(p) = parse(&self.json) {
                    self.choose(p);
                } else {
                    self.notice = "Invalid JSON profile or frame data".into();
                }
            }
            if ui.button("Copy JSON").clicked() {
                self.json = serde_json::to_string(&self.draft).unwrap();
                ui.ctx().copy_text(self.json.clone());
                self.notice = "JSON copied".into();
            }
        });
    }
}
pub fn white_preview(ui: &mut Ui, brightness: Option<i32>, maximum: i32) {
    let width = ui.available_width();
    let height = (width * 315. / 1014.).min(325.);
    let (r, _) = ui.allocate_exact_size(vec2(width, height + 24.), Sense::hover());
    let level = brightness
        .map(|v| {
            if v == 0 {
                42
            } else {
                (125. + 130. * v as f32 / maximum.max(1) as f32).clamp(0., 255.) as u8
            }
        })
        .unwrap_or(60);
    board::paint(ui.painter(), r.shrink(12.), [[level; 3]; 4], 4);
}
