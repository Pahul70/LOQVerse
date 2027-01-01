pub const FANS_ONLY: u8 = 254;
pub const CURVE_READ: u8 = 253;
pub const CURVE_WRITE: u8 = 10;
pub const FLOOR: [u8; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 8, 8];
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Curve {
    pub levels: [u8; 10],
    pub cpu: [u16; 10],
    pub gpu: [u16; 10],
}
// Encode sorted levels as ten distinct positions in a 20-bit mask.
pub fn pack(levels: [u8; 10]) -> Option<i32> {
    if !levels.is_sorted() || levels[9] > 10 {
        return None;
    }
    Some(
        levels
            .iter()
            .enumerate()
            .fold(0, |mask, (i, v)| mask | (1 << (i + *v as usize))),
    )
}
#[allow(dead_code)]
pub fn unpack(mask: i32) -> Option<[u8; 10]> {
    if !(0..1 << 20).contains(&mask) || mask.count_ones() != 10 {
        return None;
    }
    let mut levels = [0; 10];
    for (i, pos) in (0..20).filter(|p| mask & (1 << p) != 0).enumerate() {
        levels[i] = pos as u8 - i as u8;
        if levels[i] < FLOOR[i] {
            return None;
        }
    }
    Some(levels)
}
#[test]
fn curve_masks_are_bounded() {
    for v in [FLOOR, [10; 10], [1, 3, 4, 5, 5, 6, 7, 9, 10, 10]] {
        assert_eq!(unpack(pack(v).unwrap()), Some(v));
    }
    assert_eq!(unpack(pack([0; 10]).unwrap()), None);
    assert_eq!(pack([11; 10]), None);
    assert_eq!(unpack(-1), None);
    assert_eq!(pack([9, 1, 2, 3, 4, 5, 6, 7, 8, 9]), None);
}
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
    #[serde(default)]
    pub curve: Option<Curve>,
    #[serde(default)]
    pub curve_status: u8,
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
    #[serde(default)]
    pub gpu_result: Option<GpuResult>,
    #[serde(default)]
    pub modes: Option<u8>,
    #[serde(default)]
    pub startup: String,
    #[serde(default)]
    pub gpu_max: [Option<i32>; 2],
    pub controls: [Option<i32>; 12],
    pub white_max: i32,
    pub battery_temp: Option<f32>,
    pub dates: [Option<String>; 2],
    pub board: Option<i32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GpuResult {
    Applied,
    Restart,
    VerifyAfterRestart,
    FinishAfterRestart,
    Stale,
    Unavailable,
    Power,
    Rejected,
    NotConfirmed,
    Busy,
}
pub const OFFSET: u8 = 32;
pub const GPU_MODE: u8 = OFFSET + 14;
impl Platform {
    pub fn graphics(&self) -> Option<i32> {
        match (self.controls[9], self.controls[10]) {
            (Some(1), _) => Some(3),
            (Some(0), None) => Some(0),
            (Some(0) | None, Some(v @ 0..=2)) => Some(v),
            _ => None,
        }
    }
    pub fn supports_graphics(&self, target: i32) -> bool {
        self.graphics().is_some()
            && match target {
                0 => true,
                1 | 2 => self.controls[10].is_some(),
                3 => self.controls[9].is_some(),
                _ => false,
            }
    }
}
#[test]
fn graphics_modes_follow_the_available_interfaces() {
    let mut p = Platform::default();
    assert_eq!(p.graphics(), None);
    assert!(!p.supports_graphics(0));
    p.controls[10] = Some(2);
    assert_eq!(p.graphics(), Some(2));
    assert!(!p.supports_graphics(3));
    p.controls[9] = Some(1);
    assert_eq!(p.graphics(), Some(3));
    assert!((0..4).all(|i| p.supports_graphics(i)));
    p.controls[10] = None;
    assert!(!p.supports_graphics(1));
    assert!(p.supports_graphics(0));
    assert!(!p.supports_graphics(4));
}
