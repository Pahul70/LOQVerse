use eframe::egui::*;
use std::{os::windows::process::CommandExt, process::Command, sync::Mutex};
fn hidden(exe: &str) -> Command {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut c = Command::new(std::path::PathBuf::from(root).join("System32").join(exe));
    c.creation_flags(0x08000000);
    c
}
pub fn open_settings(uri: &str) -> bool {
    if !matches!(
        uri,
        "ms-settings:display"
            | "ms-settings:display-advancedcolor"
            | "ms-settings:nightlight"
            | "ms-settings:powersleep"
            | "ms-settings:display-advancedgraphics"
            | "ms-settings:network-airplanemode"
    ) {
        return false;
    }
    let uri: Vec<u16> = uri.encode_utf16().chain(Some(0)).collect();
    let verb: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            uri.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        ) as isize
            > 32
    }
}
pub fn settings_link(ui: &mut Ui, label: &str, uri: &str) {
    if ui.link(label).clicked() && !open_settings(uri) {
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new("settings launch failed"), true));
    }
    if ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(Id::new("settings launch failed")))
        .unwrap_or(false)
    {
        ui.colored_label(crate::DIM, "Windows Settings could not be opened.");
    }
}
fn guid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
pub fn sync(id: &str) {
    if guid(id) {
        let id = id.to_owned();
        std::thread::spawn(move || {
            let _ = hidden("powercfg.exe").args(["/setactive", &id]).status();
        });
    }
}
pub fn plans(ui: &mut Ui, plans: &mut [String; 4]) -> bool {
    let id = Id::new("plans");
    let list = ui
        .data_mut(|d| d.get_temp::<Vec<(String, String)>>(id))
        .unwrap_or_else(|| {
            let list = hidden("powercfg.exe")
                .arg("/list")
                .output()
                .ok()
                .map(|v| {
                    String::from_utf8_lossy(&v.stdout)
                        .lines()
                        .filter_map(|line| {
                            let code = line.split_whitespace().find(|s| guid(s))?;
                            Some((
                                code.to_owned(),
                                line.split_once('(')
                                    .and_then(|(_, s)| s.rsplit_once(')'))
                                    .map_or(code, |p| p.0)
                                    .to_owned(),
                            ))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            ui.data_mut(|d| d.insert_temp(id, list.clone()));
            list
        });
    let mut changed = false;
    for (label, p) in ["Quiet", "Balanced", "Performance", "Custom"]
        .into_iter()
        .zip(plans)
    {
        ui.horizontal(|ui| {
            ui.label(label);
            ComboBox::from_id_salt(label)
                .selected_text(
                    list.iter()
                        .find(|(id, _)| id == p)
                        .map_or("No change", |x| x.1.as_str()),
                )
                .show_ui(ui, |ui| {
                    changed |= ui.selectable_value(p, String::new(), "No change").changed();
                    for (code, n) in &list {
                        changed |= ui.selectable_value(p, code.clone(), n).changed();
                    }
                });
        });
    }
    changed
}
pub fn cli_path(add: bool) -> String {
    let Ok(exe) = std::env::current_exe() else {
        return "Cannot locate app.".into();
    };
    let Some(path) = exe.parent() else {
        return "Cannot locate app.".into();
    };
    if std::env::var_os("ProgramFiles")
        .map(|p| std::path::PathBuf::from(p).join("LOQ-Verse"))
        .as_deref()
        != Some(path)
    {
        return "Available in the installed version.".into();
    }
    let result = hidden(r"WindowsPowerShell\v1.0\powershell.exe")
        .env("LOQ_CLI_DIR", path)
        .env("LOQ_ADD", if add { "1" } else { "0" })
        .args([
            "-NonInteractive",
            "-NoProfile",
            "-Command",
            r#"
$ErrorActionPreference='Stop'
$old=[Environment]::GetEnvironmentVariable('Path','User')
$parts=@($old -split ';' | Where-Object {$_ -ne $env:LOQ_CLI_DIR -and $_ -ne ''})
if($env:LOQ_ADD -eq '1'){$parts+=$env:LOQ_CLI_DIR}
[Environment]::SetEnvironmentVariable('Path',($parts -join ';'),'User')
"#,
        ])
        .status();
    if result.is_ok_and(|s| s.success()) {
        "User PATH updated.".into()
    } else {
        "Could not update PATH.".into()
    }
}
pub static BRIGHTNESS: Mutex<&'static str> = Mutex::new("");
pub fn match_brightness(v: u8) {
    if v > 100 {
        return;
    }
    let mut msg = BRIGHTNESS.lock().unwrap();
    if *msg == "Updating plans…" {
        return;
    }
    *msg = "Updating plans…";
    std::thread::spawn(move || {
        let mut n = 0;
        let mut failures = 0;
        if let Ok(o) = hidden("powercfg.exe").arg("/list").output() {
            for plan in String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .filter(|s| guid(s))
            {
                for op in ["/setacvalueindex", "/setdcvalueindex"] {
                    n += 1;
                    if !hidden("powercfg.exe")
                        .args([
                            op,
                            plan,
                            "SUB_VIDEO",
                            "aded5e82-b909-4619-9949-f5d71dac0bcb",
                            &v.to_string(),
                        ])
                        .status()
                        .is_ok_and(|s| s.success())
                    {
                        failures += 1;
                    }
                }
            }
        }
        *BRIGHTNESS.lock().unwrap() = if n == 0 || n == failures {
            "Windows did not accept the brightness settings."
        } else if failures > 0 {
            "Some plan settings were rejected."
        } else {
            crate::display::brightness(v);
            "Brightness saved to all plans."
        };
    });
}
