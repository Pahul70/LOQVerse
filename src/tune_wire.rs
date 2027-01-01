pub const FANS_ONLY: u8 = 254;
pub const CMD: u8 = 251;
pub const IDS: [i32; 10] = [
    0x0102ff00, 0x0101ff00, 0x0107ff00, 0x0106ff00, 0x0104ff00, 0x0202ff00, 0x0201ff00, 0x020bff00,
    0x0203ff00, 0x04020000,
];
#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct Limit {
    pub current: i32,
    pub min: i32,
    pub max: i32,
    pub step: i32,
    pub default: i32,
}
impl Limit {
    pub fn allows(self, v: i32) -> bool {
        (self.min..=self.max).contains(&v)
            && if self.step > 0 {
                (v - self.min) % self.step == 0
            } else {
                [self.min, self.max, self.default, self.current].contains(&v)
            }
    }
}
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    pub limits: [Option<Limit>; IDS.len()],
    #[serde(default)]
    pub fan_source: [String; 2],
    pub rpm: [Option<i32>; 2],
    #[serde(default)]
    pub max_rpm: [Option<i32>; 2],
    #[serde(default)]
    pub platform: Platform,
    pub writable: bool,
    pub result: Option<bool>,
}
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Platform {
    pub controls: [Option<i32>; 12],
    pub white_max: i32,
    pub battery_temp: Option<f32>,
    pub dates: [Option<String>; 2],
    pub board: Option<i32>,
}
pub const OFFSET: u8 = 32;
impl Platform {
    pub fn graphics(&self) -> Option<i32> {
        match self.controls[9]? {
            1 => Some(3),
            0 => Some(self.controls[10].unwrap_or(0)),
            _ => None,
        }
    }
}
