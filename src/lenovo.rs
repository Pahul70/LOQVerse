use wmi::{COMLibrary, WMIConnection};
pub const PIPE: &str = r"\\.\pipe\LoqVerse.v1";
pub const MODES: [u8; 4] = [1, 2, 3, 255];
pub const TEMP_ONLY: u8 = 254;
pub const MODE_ONLY: u8 = 244;
pub fn online() -> Option<bool> {
    use windows_sys::Win32::System::Power::GetSystemPowerStatus;
    unsafe {
        let mut status = std::mem::zeroed();
        if GetSystemPowerStatus(&mut status) == 0 {
            return None;
        }
        match status.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}
#[derive(serde::Deserialize)]
#[serde(rename = "LENOVO_OTHER_METHOD")]
struct OtherMethod {
    #[serde(rename = "__PATH")]
    path: String,
}
#[derive(serde::Deserialize)]
struct Reading {
    value: u32,
}
#[derive(serde::Serialize)]
struct Capability {
    #[serde(rename = "IDs")]
    // WMI represents CIM_UINT32 method inputs as VT_I4.
    id: i32,
}
#[derive(serde::Deserialize)]
#[serde(rename = "LENOVO_GAMEZONE_DATA")]
struct GameZone {
    #[serde(rename = "__PATH")]
    path: String,
}
#[derive(serde::Deserialize)]
struct GameTemp {
    #[serde(rename = "Data")]
    data: u32,
}
enum Source {
    Capability(String),
    GameZone(String),
}
pub struct Lenovo(WMIConnection, Source);
impl Lenovo {
    pub fn new(com: COMLibrary) -> Option<Self> {
        let conn = WMIConnection::with_namespace_path(r"ROOT\WMI", com.into()).ok()?;
        if let Ok(devices) = conn.raw_query::<OtherMethod>("SELECT * FROM LENOVO_OTHER_METHOD") {
            if let Some(device) = devices.into_iter().next() {
                let sensor = Self(conn.clone(), Source::Capability(device.path));
                if sensor.temperature().is_some() {
                    return Some(sensor);
                }
            }
        }
        let device = conn
            .raw_query::<GameZone>("SELECT * FROM LENOVO_GAMEZONE_DATA")
            .ok()?
            .into_iter()
            .next()?;
        let sensor = Self(conn, Source::GameZone(device.path));
        sensor.temperature().map(|_| sensor)
    }
    pub fn temperature(&self) -> Option<f32> {
        let value = match &self.1 {
            Source::Capability(path) => {
                self.0
                    // CpuCurrentTemperature in Lenovo Legion Toolkit's CapabilityID enum.
                    .exec_instance_method::<OtherMethod, _, Reading>(
                        "GetFeatureValue",
                        path,
                        Capability { id: 0x05040000 },
                    )
                    .ok()?
                    .value
            }
            Source::GameZone(path) => {
                self.0
                    .exec_instance_method::<GameZone, _, GameTemp>("GetCPUTemp", path, ())
                    .ok()?
                    .data
            }
        };
        (1..=125).contains(&value).then_some(value as f32)
    }
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Computer {
    manufacturer: Option<String>,
    system_family: Option<String>,
    model: Option<String>,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Product {
    version: Option<String>,
}
pub fn loq_model(conn: &WMIConnection) -> Option<String> {
    let pc = conn
        .raw_query::<Computer>("SELECT Manufacturer,SystemFamily,Model FROM Win32_ComputerSystem")
        .ok()?
        .into_iter()
        .next()?;
    if !pc
        .manufacturer
        .as_ref()?
        .trim()
        .eq_ignore_ascii_case("LENOVO")
    {
        return None;
    }
    let version = conn
        .raw_query::<Product>("SELECT Version FROM Win32_ComputerSystemProduct")
        .ok()
        .and_then(|v| v.into_iter().next())
        .and_then(|v| v.version);
    model_name(pc, version)
}
fn model_name(pc: Computer, version: Option<String>) -> Option<String> {
    let mut family = None;
    for value in [pc.system_family, version, pc.model].into_iter().flatten() {
        let upper = value.trim().to_ascii_uppercase();
        let model = upper.strip_prefix("LENOVO ").unwrap_or(&upper);
        if matches!(model.len(), 4 | 10) && model.bytes().all(|b| b.is_ascii_alphanumeric()) {
            match &model[..4] {
                "83LK" => return Some("15IAX9E".into()),
                "83S0" => return Some("15ARP10E".into()),
                _ => (),
            }
        }
        if matches!(model, "15IAX9E" | "15ARP10E") {
            return Some(model.into());
        }
        let model = model.replace(['_', '-'], " ");
        if model == "LOQ" {
            family = Some("LOQ".into());
            continue;
        }
        if let Some(code) = model.strip_prefix("LOQ ").map(str::trim) {
            if !code.is_empty()
                && code.len() <= 32
                && code
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b))
            {
                return Some(code.into());
            }
        }
    }
    family
}
#[test]
fn essential_identifiers() {
    for (v, expected) in [
        ("83LK", Some("15IAX9E")),
        ("83S00000US", Some("15ARP10E")),
        ("Lenovo LOQ Essential 15ARP10", Some("ESSENTIAL 15ARP10")),
        ("LOQ_15IAX9E", Some("15IAX9E")),
        ("LENOVO LOQ 15IRX9", Some("15IRX9")),
        ("IdeaPad", None),
    ] {
        let pc = Computer {
            manufacturer: Some("Lenovo".into()),
            system_family: None,
            model: Some(v.into()),
        };
        assert_eq!(model_name(pc, None).as_deref(), expected);
    }
}
