use crate::tune_wire::*;
use wmi::WMIConnection;
#[derive(serde::Deserialize)]
#[serde(rename = "LENOVO_OTHER_METHOD")]
struct Other {
    #[serde(rename = "__PATH")]
    path: String,
}
#[derive(serde::Deserialize)]
#[allow(non_snake_case)]
struct Range {
    IDs: i32,
    MinValue: i32,
    MaxValue: i32,
    Step: i32,
    DefaultValue: i32,
}
#[derive(serde::Serialize)]
struct Id {
    #[serde(rename = "IDs")]
    id: i32,
}
#[derive(serde::Serialize)]
struct Set {
    #[serde(rename = "IDs")]
    id: i32,
    value: i32,
}
#[derive(serde::Deserialize)]
struct Value {
    value: i32,
}
#[derive(serde::Deserialize)]
#[allow(non_snake_case)]
struct FanTable {
    Fan_Id: i32,
    CurrentFanMaxSpeed: Option<i32>,
}
#[derive(serde::Deserialize)]
#[serde(rename = "LENOVO_FAN_METHOD")]
struct FanMethod {
    #[serde(rename = "__PATH")]
    path: String,
}
#[derive(serde::Serialize)]
struct FanId {
    #[serde(rename = "FanID")]
    id: i32,
}
#[derive(serde::Deserialize)]
struct Speed {
    #[serde(rename = "CurrentFanSpeed")]
    rpm: i32,
}
#[derive(serde::Deserialize, serde::Serialize)]
struct FullSpeed {
    #[serde(rename = "Status")]
    status: bool,
}

fn fan_reading(
    primary: Option<i32>,
    alternate: impl FnOnce() -> Option<i32>,
) -> (Option<i32>, bool) {
    let valid = |v: &i32| (0..=12000).contains(v);
    let primary = primary.filter(valid);
    if primary.is_some_and(|rpm| rpm > 0) {
        return (primary, false);
    }
    if let Some(rpm) = alternate().filter(valid) {
        return (Some(rpm), true);
    }
    (primary, false)
}

pub struct Controls {
    fan: Option<FanMethod>,
    ids: [i32; 2],
    custom: bool,
    conn: WMIConnection,
    path: String,
    flags: Vec<i32>,
    ranges: [Option<Limit>; 10],
    max_rpm: [Option<i32>; 2],
}
impl Controls {
    pub fn new(conn: &WMIConnection, custom: bool) -> Option<Self> {
        let path = conn
            .raw_query::<Other>("SELECT * FROM LENOVO_OTHER_METHOD")
            .unwrap_or_default()
            .into_iter()
            .next()
            .map(|v| v.path)
            .unwrap_or_default();
        let fan = conn
            .raw_query::<FanMethod>("SELECT * FROM LENOVO_FAN_METHOD")
            .unwrap_or_default()
            .into_iter()
            .next();
        if path.is_empty() && fan.is_none() {
            return None;
        }
        let mut flags = vec![];
        let mut ranges = [None; 10];
        for row in conn
            .raw_query::<Range>(
                "SELECT IDs,MinValue,MaxValue,Step,DefaultValue FROM LENOVO_CAPABILITY_DATA_01",
            )
            .unwrap_or_default()
        {
            flags.push(row.IDs);
            if let Some(i) = IDS.iter().position(|&id| id == row.IDs) {
                if row.MinValue >= 0
                    && row.MaxValue >= row.MinValue
                    && row.MaxValue <= 512
                    && row.Step >= 0
                {
                    ranges[i] = Some(Limit {
                        min: row.MinValue,
                        max: row.MaxValue,
                        step: row.Step,
                        default: row.DefaultValue,
                        current: 0,
                    });
                }
            }
        }
        let mut max_rpm: [Option<i32>; 2] = [None; 2];
        let mut ids = [1, 2];
        if let Ok(rows) = conn
            .raw_query::<FanTable>("SELECT Fan_Id,CurrentFanMaxSpeed FROM LENOVO_FAN_TABLE_DATA")
        {
            let mut distinct: Vec<_> = rows
                .iter()
                .map(|r| r.Fan_Id)
                .filter(|&id| (0..=255).contains(&id))
                .collect();
            distinct.sort_unstable();
            distinct.dedup();
            if let [first, second] = distinct.as_slice() {
                ids = [*first, *second];
            } else if distinct == [0] {
                ids = [0, 1];
            }
            for row in rows {
                if let Some(index) = ids.iter().position(|id| *id == row.Fan_Id) {
                    if let (Some(slot), Some(speed)) =
                        (max_rpm.get_mut(index), row.CurrentFanMaxSpeed)
                    {
                        if (1000..=12000).contains(&speed) {
                            *slot = Some(slot.unwrap_or(0).max(speed));
                        }
                    }
                }
            }
        }
        Some(Self {
            conn: conn.clone(),
            fan,
            ids,
            custom,
            path,
            flags,
            ranges,
            max_rpm,
        })
    }
    pub fn fans(&self) -> Snapshot {
        let mut state = Snapshot {
            max_rpm: self.max_rpm,
            ..Default::default()
        };
        for (i, id) in self.ids.iter().copied().enumerate() {
            let feature = [0x04030001, 0x04030002][i];
            let capability = || self.read(feature);
            let method = || {
                let fan = self.fan.as_ref()?;
                self.conn
                    .exec_instance_method::<FanMethod, _, Speed>(
                        "Fan_GetCurrentFanSpeed",
                        &fan.path,
                        FanId { id },
                    )
                    .ok()
                    .map(|v| v.rpm)
            };
            let legacy = self.ids != [1, 2];
            let (rpm, fallback) = if legacy {
                fan_reading(method(), capability)
            } else {
                fan_reading(capability(), method)
            };
            state.rpm[i] = rpm;
            if rpm.is_some() {
                state.fan_source[i] = if legacy ^ fallback {
                    format!("Lenovo fan method · ID {id}")
                } else {
                    format!("Lenovo feature · {feature:#010x}")
                };
            }
        }
        state
    }
    fn legacy_full_speed(&self) -> Option<i32> {
        self.conn
            .exec_instance_method::<FanMethod, _, FullSpeed>(
                "Fan_Get_FullSpeed",
                &self.fan.as_ref()?.path,
                (),
            )
            .ok()
            .map(|v| i32::from(v.status))
    }
    fn read(&self, id: i32) -> Option<i32> {
        if self.path.is_empty() {
            return None;
        }
        self.conn
            .exec_instance_method::<Other, _, Value>("GetFeatureValue", &self.path, Id { id })
            .ok()
            .map(|v| v.value)
    }
    pub fn snapshot(&self, writable: bool) -> Snapshot {
        let mut limits = self.ranges;
        for (i, id) in IDS.iter().enumerate() {
            if i == 9 && self.custom {
                limits[i] = Some(Limit {
                    current: 0,
                    min: 0,
                    max: 1,
                    step: 1,
                    default: 0,
                });
            }
            limits[i] = limits[i].and_then(|mut l| {
                l.current = if i == 9 && !self.flags.contains(id) {
                    self.legacy_full_speed().or_else(|| self.read(*id))?
                } else {
                    self.read(*id)?
                };
                if i == 9 && !(0..=1).contains(&l.current) {
                    return None;
                }
                Some(l)
            });
        }
        Snapshot {
            limits,
            writable: writable && self.custom && limits.iter().any(Option::is_some),
            ..self.fans()
        }
    }
    pub fn set(&self, index: usize, v: i32, baseline: i32, state: &Snapshot) -> bool {
        let Some(l) = state.limits.get(index).copied().flatten() else {
            return false;
        };
        if !state.writable || !l.allows(v) || l.current != baseline {
            return false;
        }
        if index == 9 && !self.flags.contains(&IDS[9]) {
            if let Some(old) = self.legacy_full_speed() {
                return old == baseline
                    && self.fan.as_ref().is_some_and(|fan| {
                        self.conn
                            .exec_instance_method::<FanMethod, _, ()>(
                                "Fan_Set_FullSpeed",
                                &fan.path,
                                FullSpeed { status: v == 1 },
                            )
                            .is_ok()
                            && self.legacy_full_speed() == Some(v)
                    });
            }
        }
        if self
            .conn
            .exec_instance_method::<Other, _, ()>(
                "SetFeatureValue",
                &self.path,
                Set {
                    id: IDS[index],
                    value: v,
                },
            )
            .is_err()
        {
            return false;
        }
        self.read(IDS[index]) == Some(v)
    }
}
const SWITCHES: [i32; 5] = [0x00030000, 0x03010001, 0x03010002, 0x001a0000, 0x00100000];
impl Controls {
    pub fn policy(&self) -> Option<i32> {
        let id = 0x00010000;
        if !self.flags.contains(&id) {
            return None;
        }
        self.read(id).filter(|v| (0..=2).contains(v))
    }
    pub fn set_policy(&self, value: i32) -> bool {
        if self.policy().is_none() || !(0..=2).contains(&value) {
            return false;
        }
        self.conn
            .exec_instance_method::<Other, _, ()>(
                "SetFeatureValue",
                &self.path,
                Set {
                    id: 0x00010000,
                    value,
                },
            )
            .is_ok()
            && self.policy() == Some(value)
    }
    pub fn extras(&self, p: &mut Platform) {
        p.board = self.read(0x05010000).filter(|t| (1..=125).contains(t));
        for (n, id) in SWITCHES.into_iter().enumerate() {
            if self.flags.contains(&id) {
                p.controls[n + 4] = self.read(id).filter(|v| (0..=1).contains(v));
            }
        }
    }
    pub fn switch(&self, n: usize, value: i32) -> bool {
        let Some(&id) = SWITCHES.get(n) else {
            return false;
        };
        self.flags.contains(&id)
            && (0..=1).contains(&value)
            && self
                .conn
                .exec_instance_method::<Other, _, ()>(
                    "SetFeatureValue",
                    &self.path,
                    Set { id, value },
                )
                .is_ok()
    }
}

#[test]
fn zero_or_invalid_tachometer_tries_alternate_without_inventing_rpm() {
    assert_eq!(fan_reading(Some(0), || Some(2700)), (Some(2700), true));
    assert_eq!(fan_reading(Some(0), || Some(0)), (Some(0), true));
    assert_eq!(fan_reading(Some(-1), || Some(65535)), (None, false));
    assert_eq!(fan_reading(Some(2150), || panic!()), (Some(2150), false));
}
