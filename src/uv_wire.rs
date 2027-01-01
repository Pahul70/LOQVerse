pub const TEST: u8 = 16;
pub const CHECK: u8 = 254;
pub const CANCEL: u8 = 253;
pub const COMMAND: u8 = 245;
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct State {
    #[serde(default)]
    pub testing: bool,
    pub offsets: [Option<i32>; 2],
    pub message: String,
}
pub const DOMAINS: [u8; 2] = [0, 2];
pub fn units(mv: i32) -> Option<i32> {
    (-80..=0)
        .contains(&mv)
        .then(|| (mv as f64 * 1.024).round() as i32)
}
pub fn decode(data: u32) -> i32 {
    (data as i32) >> 21
}
pub fn replace(data: u32, units: i32) -> u32 {
    (data & 0x1fffff) | (((units as u32) & 0x7ff) << 21)
}
#[test]
fn offset_encoding_preserves_ratio_and_voltage_target() {
    assert_eq!(units(-50), Some(-51));
    assert_eq!(units(-81), None);
    assert_eq!(units(1), None);
    assert_eq!(decode(replace(0x12345, -51)), -51);
    assert_eq!(replace(0x12345, -51) & 0x1fffff, 0x12345);
    for n in -1024..=1023 {
        assert_eq!(decode(replace(0x12345, n)), n);
    }
}
#[derive(Debug, PartialEq)]
pub enum Commit {
    Applied,
    Rejected { restored: bool },
}
pub fn commit(
    previous: u32,
    desired: u32,
    mut access: impl FnMut(u8, u32) -> Option<u32>,
) -> Commit {
    if access(0x11, desired).is_some() && access(0x10, 0) == Some(desired) {
        Commit::Applied
    } else {
        Commit::Rejected {
            restored: access(0x11, previous).is_some() && access(0x10, 0) == Some(previous),
        }
    }
}
#[test]
fn writes_are_verified_and_failed_changes_are_restored() {
    let old = 0x12345;
    let desired = replace(old, -51);
    let mut register = old;
    assert_eq!(
        commit(old, desired, |code, value| {
            if code == 0x11 {
                register = value;
            }
            Some(register)
        }),
        Commit::Applied
    );
    let mut writes = Vec::new();
    assert_eq!(
        commit(old, desired, |code, value| {
            if code == 0x11 {
                writes.push(value);
            }
            Some(old)
        }),
        Commit::Rejected { restored: true }
    );
    assert_eq!(writes, vec![desired, old]);
    assert_eq!(
        commit(old, desired, |_, _| None),
        Commit::Rejected { restored: false }
    );
}
