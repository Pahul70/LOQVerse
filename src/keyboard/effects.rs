use serde::{Deserialize, Serialize};
pub type Color = [u8; 3];
pub type Zones = [Color; 4];
pub const DEFAULT: Zones = [
    [117, 82, 255],
    [34, 193, 255],
    [64, 248, 192],
    [255, 101, 136],
];
pub const BLACK: Zones = [[0; 3]; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Effect {
    Static,
    Breath,
    Smooth,
    Wave,
    Off,
    Sweep,
    Lightning,
    Party,
    Fire,
    Scanner,
    Aurora,
    Meteor,
    Holiday,
    Ambient,
    Battery,
    Mouse,
    Audio,
    Temperature,
    Typing,
    Sequence,
}
use Effect::*;
pub const ALL: [Effect; 20] = [
    Static,
    Breath,
    Smooth,
    Wave,
    Off,
    Sweep,
    Lightning,
    Party,
    Fire,
    Scanner,
    Aurora,
    Meteor,
    Holiday,
    Ambient,
    Battery,
    Mouse,
    Audio,
    Temperature,
    Typing,
    Sequence,
];
impl Effect {
    pub fn name(self) -> &'static str {
        match self {
            Static => "Static",
            Breath => "Breath",
            Smooth => "Smooth",
            Wave => "Wave",
            Off => "Off",
            Sweep => "Smooth wave",
            Lightning => "Lightning",
            Party => "Party",
            Fire => "Realistic fire",
            Scanner => "Scanner",
            Aurora => "Aurora",
            Meteor => "Meteor shower",
            Holiday => "Christmas lights",
            Ambient => "Ambient screen",
            Battery => "Battery",
            Mouse => "Mouse aura",
            Audio => "Audio visualizer",
            Temperature => "Temperature",
            Typing => "Reactive typing",
            Sequence => "Custom sequence",
        }
    }
    pub fn hardware(self) -> bool {
        matches!(self, Static | Breath | Smooth | Wave | Off)
    }
    pub fn moving(self) -> bool {
        !matches!(self, Static | Off | Battery | Temperature)
    }
    pub fn note(self) -> &'static str {
        match self {
            Ambient => "Samples average screen colors locally.",
            Audio => "Uses speaker levels only. No microphone.",
            Typing => "Reacts to input timing without reading keys.",
            Temperature => "CPU on the left, GPU on the right.",
            Battery => "Each zone represents 25% charge.",
            Mouse => "Follow the mouse across the screen.",
            Sequence => "Build a loop with up to 128 frames.",
            _ if self.hardware() => "Runs on the keyboard after Apply.",
            _ => "Keep LOQ-Verse open for this effect.",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub zones: Zones,
    pub hold_ms: u32,
    pub transition_style: String,
}
impl Default for Frame {
    fn default() -> Self {
        Self {
            zones: DEFAULT,
            hold_ms: 800,
            transition_style: "smooth".into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub effect: Effect,
    pub colors: Zones,
    #[serde(alias = "default_speed")]
    pub speed: u8,
    #[serde(alias = "default_brightness")]
    pub brightness: u8,
    pub right: bool,
    pub frames: Vec<Frame>,
    #[serde(rename = "loop")]
    pub looping: bool,
    pub style: u8,
    pub intensity: u8,
    pub rainbow: bool,
    pub fill: bool,
    pub dark: bool,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Prism".into(),
            effect: Static,
            colors: DEFAULT,
            speed: 50,
            brightness: 100,
            right: true,
            frames: vec![Frame::default()],
            looping: true,
            style: 0,
            intensity: 60,
            rainbow: false,
            fill: false,
            dark: false,
        }
    }
}
impl Profile {
    pub fn valid(&self) -> bool {
        self.name.chars().count() <= 40
            && !self.name.trim().is_empty()
            && self.brightness <= 100
            && self.speed <= 100
            && self.intensity <= 100
            && self.style < 4
            && (1..=128).contains(&self.frames.len())
            && self.frames.iter().all(|f| {
                (50..=20000).contains(&f.hold_ms)
                    && matches!(f.transition_style.as_str(), "quick" | "smooth")
            })
    }
    pub fn timed(&self, t: f32) -> Zones {
        let mut ms = t * 1000. * (self.speed.max(1) as f32 / 50.);
        let length = self.frames.iter().map(|f| f.hold_ms).sum::<u32>() as f32;
        if self.looping {
            ms %= length;
        }
        for (i, f) in self.frames.iter().enumerate() {
            if ms < f.hold_ms as f32 {
                if f.transition_style == "quick" || (!self.looping && i + 1 == self.frames.len()) {
                    return f.zones;
                }
                let next = &self.frames[(i + 1) % self.frames.len()];
                return std::array::from_fn(|z| {
                    blend(
                        f.zones[z],
                        next.zones[z],
                        crate::smooth(ms / f.hold_ms as f32),
                    )
                });
            }
            ms -= f.hold_ms as f32;
        }
        self.frames.last().unwrap().zones
    }
}
#[derive(Default)]
pub struct Input {
    pub audio: f32,
    pub screen: Zones,
    pub battery: f32,
    pub heat: [Option<f32>; 2],
    pub cursor: f32,
    pub movement: f32,
    pub pulse: f32,
    pub strike: usize,
}
pub fn blend(a: Color, b: Color, v: f32) -> Color {
    std::array::from_fn(|i| {
        (a[i] as f32 + (b[i] as f32 - a[i] as f32) * v.clamp(0., 1.)).round() as u8
    })
}
fn hsv(t: f32) -> Color {
    std::array::from_fn(|i| {
        (((t * 6. + [0., 4., 2.][i]).rem_euclid(6.) - 3.).abs() - 1.)
            .clamp(0., 1.)
            .mul_add(255., 0.) as u8
    })
}
fn noise(n: f32) -> f32 {
    (n.floor() * 132.91)
        .sin()
        .mul_add(7943.3, 0.)
        .rem_euclid(1.)
}
fn dim(c: Color, v: f32) -> Color {
    blend([0; 3], c, v)
}
pub fn render(p: &Profile, secs: f32, input: &Input) -> Zones {
    let t = secs * (0.12 + p.speed as f32 * 0.018);
    let q = if p.right { t } else { -t };
    let amt = p.intensity as f32 / 100.;
    let seq = if p.effect == Sequence {
        p.timed(secs)
    } else {
        BLACK
    };
    std::array::from_fn(|i| {
        let x = i as f32;
        let col = if p.rainbow {
            hsv(t * 0.27 + x * 0.19)
        } else {
            p.colors[i]
        };
        let c = match p.effect {
            Off => [0; 3],
            Static => col,
            Breath => dim(col, 0.5 + 0.5 * (t * 3.).cos()),
            Smooth => hsv(t * 0.18),
            Wave => hsv(x * 0.2 - q * 0.35),
            Sweep => {
                let phase = (x - q * 1.7).rem_euclid(4.);
                let palette = match p.style {
                    1 => [[255, 45, 100], [75, 255, 64], [40, 80, 255], [255; 3]],
                    2 => [
                        [255, 180, 210],
                        [200, 180, 255],
                        [170, 240, 255],
                        [192, 255, 185],
                    ],
                    _ => p.colors,
                };
                let a = phase as usize;
                let mut color = blend(
                    palette[a],
                    palette[(a + 1) % 4],
                    crate::smooth(phase.fract()),
                );
                if p.fill && x > (t * 2.).rem_euclid(5.) {
                    color = if p.dark { [0; 3] } else { palette[0] };
                }
                color
            }
            Lightning => blend(
                [6, 9, 33],
                [220, 235, 255],
                if noise(t * 3. + x * 0.04) > 0.94 - amt * 0.28 {
                    (1. - (t * 3.).fract()).powi(3)
                } else {
                    0.
                },
            ),
            Party => dim(
                hsv(noise((t * 3.).floor() * 7. + x)),
                1. - amt * noise(t * 12. + x),
            ),
            Fire => blend(
                [155, 11, 0],
                [255, 179, 22],
                (0.25 + 0.22 * (t * 5. + x).sin() + noise(t * 12. + x) * 0.48).clamp(0., 1.),
            ),
            Scanner => dim(
                col,
                (1.1 - (x - 1.5 - 1.5 * (t * 3.).sin()).abs()).max(0.045),
            ),
            Aurora => dim(
                blend(
                    [45, 255, 172],
                    [117, 62, 255],
                    0.5 + 0.5 * (x * 1.4 + t).sin(),
                ),
                0.7 + 0.3 * (x + t * 2.6).cos() - amt * 0.18 * noise(t * 7. + x),
            ),
            Meteor => dim(col, (-1.1 * (q * 3. - x).rem_euclid(4.)).exp()),
            Holiday => {
                let color = [[255, 12, 20], [0, 255, 72], [255, 164, 12], [255, 255, 218]][i];
                dim(
                    color,
                    match (secs / 5.) as u32 % 5 {
                        0 => 1.,
                        1 => {
                            if i == (t * 5.) as usize % 4 {
                                1.
                            } else {
                                0.
                            }
                        }
                        2 => noise(t * 5. + x),
                        3 => ((i + (t * 3.) as usize) % 2) as f32,
                        _ => 0.5 + 0.5 * (t * 4.).cos(),
                    },
                )
            }
            Ambient => {
                let a = input.screen[i];
                let mean = a.iter().map(|&v| v as f32).sum::<f32>() / 3.;
                a.map(|v| (v as f32 + (v as f32 - mean) * amt * 2.).clamp(0., 255.) as u8)
            }
            Battery => dim(
                if input.battery < 0.25 {
                    [255, 32, 36]
                } else {
                    [48, 255, 132]
                },
                input.battery * 4. - x,
            ),
            Mouse => dim(
                col,
                (1. - (x - input.cursor * 3.).abs() * 0.6).max(0.) * input.movement,
            ),
            Audio => {
                let level = input.audio.sqrt() * 4.;
                let level = match p.style {
                    1 => level - (x - 1.5).abs() * 2. + 1.,
                    2 => level * (0.65 + 0.35 * (x * 4. + t * 6.).sin()),
                    3 => level,
                    _ => level - x,
                };
                dim(col, level * (1. - amt * 0.17 * noise(t * 12. + x)))
            }
            Temperature => match input.heat[i / 2] {
                Some(v) => {
                    if v >= 100. && (t * 6.).sin() < 0. {
                        [0; 3]
                    } else {
                        blend([25, 112, 255], [255, 23, 8], (v - 40.) / 60.)
                    }
                }
                None => [0; 3],
            },
            Typing => dim(
                col,
                if p.style == 1 {
                    1. - ((1. - input.pulse) * 4. - (x - input.strike as f32).abs()).abs()
                } else {
                    input.pulse
                },
            ),
            Sequence => seq[i],
        };
        c.map(|v| (v as u16 * p.brightness as u16 / 100) as u8)
    })
}

// Rust adaptation of AFcoder10's RGBKeyboard frame builder. See third_party/4-zone.
pub fn report(p: &Profile, colors: Zones) -> [u8; 33] {
    let mut bytes = [0; 33];
    let hw = if p.brightness == 0 { Off } else { p.effect };
    let kind = match hw {
        Breath => 3,
        Wave => 4,
        Smooth => 6,
        _ => 1,
    };
    let step = |v: u8| (1 + v / 25).min(4);
    bytes[..5].copy_from_slice(&[
        0xcc,
        0x16,
        kind,
        if kind == 1 { 1 } else { step(p.speed) },
        if kind == 1 { 2 } else { step(p.brightness) },
    ]);
    match hw {
        Wave => bytes[if p.right { 18 } else { 19 }] = 1,
        Off | Smooth => {}
        _ => {
            let zones = if matches!(hw, Breath | Static) {
                p.colors
                    .map(|c| c.map(|v| (v as u16 * p.brightness as u16 / 100) as u8))
            } else {
                colors
            };
            for (dst, src) in bytes[5..17].chunks_exact_mut(3).zip(zones) {
                dst.copy_from_slice(&src);
            }
        }
    }
    bytes
}
