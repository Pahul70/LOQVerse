use crate::settings::Settings;
use eframe::egui::*;
use std::{os::windows::process::CommandExt, process::Command, sync::Mutex};
fn hidden(exe: &str) -> Command {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut c = Command::new(std::path::PathBuf::from(root).join("System32").join(exe));
    c.creation_flags(0x08000000);
    c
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
static RESULT: Mutex<(bool, String)> = Mutex::new((false, String::new()));
fn valid(repo: &str) -> bool {
    repo.len() < 150
        && repo.split('/').count() == 2
        && repo.split('/').all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
}
pub fn check(s: &Settings, manual: bool) {
    if !valid(&s.repo) || (!manual && s.days == 0) {
        return;
    }
    let path = crate::monitor::folder().join("last-check");
    if !manual
        && path
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|t| t.as_secs() < 86400 * s.days as u64)
    {
        return;
    }
    let mut state = RESULT.lock().unwrap();
    if state.0 {
        return;
    }
    *state = (true, "Checking GitHub…".into());
    let repo = s.repo.clone();
    let channel = s.channel;
    std::thread::spawn(move || {
        const RELEASES: &str = r#"
$ErrorActionPreference = 'Stop'
$url = "https://api.github.com/repos/" + $env:LOQ_RELEASE_REPO + "/releases"
$releases = Invoke-RestMethod -TimeoutSec 12 -Uri $url -Headers @{'User-Agent'='LOQ-Verse'}
foreach ($release in $releases) {
    if (!$release.draft) {
        Write-Output ("{0} {1}" -f $release.prerelease, $release.tag_name)
    }
}
"#;
        let result = hidden(r"WindowsPowerShell\v1.0\powershell.exe")
            .env("LOQ_RELEASE_REPO", &repo)
            .args(["-NoProfile", "-NonInteractive", "-Command", RELEASES])
            .output();
        let message = match result {
            Ok(o) if o.status.success() => {
                let _ = std::fs::write(path, b"");
                let text = String::from_utf8_lossy(&o.stdout);
                let tag = text
                    .lines()
                    .filter_map(|l| l.split_once(' '))
                    .find(|(pre, tag)| {
                        *pre == "False" || channel == 2 || channel == 1 && tag.contains("beta")
                    })
                    .map(|v| v.1);
                tag.map_or_else(
                    || "No matching public releases.".into(),
                    |tag| {
                        format!(
                            "Latest for {repo}   {tag}    /    Installed   {}",
                            env!("CARGO_PKG_VERSION")
                        )
                    },
                )
            }
            _ => "Could not check GitHub. Verify the repository and network.".into(),
        };
        *RESULT.lock().unwrap() = (false, message);
    });
}
pub fn show(ui: &mut Ui, s: &mut Settings) -> bool {
    ui.weak("GitHub releases  /  Checks are optional. Downloads open in your browser.");
    let mut changed = ui
        .add(
            TextEdit::singleline(&mut s.repo)
                .hint_text("owner/repository")
                .char_limit(150),
        )
        .changed();
    ui.horizontal_wrapped(|ui| {
        for (v, label) in ["Stable", "Beta", "All releases"].iter().enumerate() {
            changed |= ui
                .selectable_value(&mut s.channel, v as u8, *label)
                .changed();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Check on launch");
        for (n, label) in [(0, "Manual"), (1, "Daily"), (7, "Weekly")] {
            changed |= ui.selectable_value(&mut s.days, n, label).changed();
        }
    });
    if valid(&s.repo) {
        ui.horizontal(|ui| {
            if ui.button("Check now").clicked() {
                check(s, true);
            }
            ui.hyperlink_to(
                "View releases",
                format!("https://github.com/{}/releases", s.repo),
            );
        });
        ui.label(&RESULT.lock().unwrap().1);
    } else {
        ui.weak("Set the public repository to enable updates.");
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
