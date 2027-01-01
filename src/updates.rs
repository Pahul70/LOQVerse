use crate::settings::Settings;
use eframe::egui::*;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const OFFICIAL: &str = "Pahul70/LOQVerse";
const INSTALLED: &str = env!("CARGO_PKG_VERSION");
const DAY: u64 = 86_400;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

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

fn version(tag: &str) -> Option<Version> {
    Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

fn latest(bytes: &[u8], channel: u8) -> Result<Option<String>, &'static str> {
    let releases: Vec<Release> =
        serde_json::from_slice(bytes).map_err(|_| "GitHub returned an unreadable release list.")?;
    Ok(releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let v = version(&r.tag_name)?;
            let preview = r.prerelease || !v.pre.is_empty();
            let beta = v
                .pre
                .split(['.', '-'])
                .any(|s| s.eq_ignore_ascii_case("beta"));
            (!preview || channel == 2 || (channel == 1 && beta)).then_some((v, r.tag_name))
        })
        .max_by(|a, b| a.0.cmp_precedence(&b.0))
        .map(|(_, tag)| tag))
}

fn newer(tag: &str) -> bool {
    version(tag).is_some_and(|v| {
        v.cmp_precedence(&Version::parse(INSTALLED).unwrap())
            .is_gt()
    })
}

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    repo: String,
    channel: u8,
    checked: u64,
    tag: Option<String>,
    skipped: Option<String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Cache {
    fn load() -> Self {
        fs::read(crate::monitor::folder().join("releases.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        let dir = crate::monitor::folder();
        if let Ok(bytes) = serde_json::to_vec(self) {
            let _ = fs::create_dir_all(&dir);
            let _ = fs::write(dir.join("releases.json"), bytes);
        }
    }

    fn matches(&self, s: &Settings) -> bool {
        self.repo == s.repo && self.channel == s.channel
    }

    fn available(&self) -> Option<&str> {
        self.tag
            .as_deref()
            .filter(|tag| newer(tag) && self.skipped.as_deref() != Some(*tag))
    }

    fn delay(&self, days: u32, time: u64) -> Duration {
        let age = time.checked_sub(self.checked).unwrap_or(u64::MAX);
        Duration::from_secs((DAY * u64::from(days)).saturating_sub(age))
    }
}

type Response = Result<Option<String>, &'static str>;

#[derive(Default)]
pub struct Updates {
    cache: Option<Cache>,
    pending: Option<Receiver<Response>>,
    next: Option<Instant>,
    days: u32,
    error: Option<&'static str>,
    notice: Option<String>,
}

impl Updates {
    fn start(&mut self, ctx: &Context, s: &Settings) {
        let repo = s.repo.clone();
        let channel = s.channel;
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.error = None;
        std::thread::spawn(move || {
            let response = crate::github::releases(&repo).and_then(|b| latest(&b, channel));
            let _ = tx.send(response);
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &Context, s: &Settings) {
        if self.cache.is_none() {
            self.cache = Some(Cache::load());
        }
        let cache = self.cache.as_mut().unwrap();
        if !cache.matches(s) {
            *cache = Cache {
                repo: s.repo.clone(),
                channel: s.channel,
                ..Cache::default()
            };
            self.pending = None;
            self.error = None;
            self.next = None;
        }
        let time = Instant::now();
        if self.next.is_none() || self.days != s.days {
            self.days = s.days;
            self.next = Some(time + cache.delay(s.days, now()));
            self.notice = if s.days == 0 {
                None
            } else {
                cache.available().map(str::to_owned)
            };
        }
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err("Update check interrupted."),
            };
            self.pending = None;
            match result {
                Ok(tag) => {
                    cache.checked = now();
                    cache.tag = tag;
                    cache.save();
                    self.notice = cache.available().map(str::to_owned);
                    self.next = Some(time + cache.delay(s.days, cache.checked));
                }
                Err(message) => {
                    self.error = Some(message);
                    self.next = Some(time + Duration::from_secs(3600));
                }
            }
        }
        if s.days > 0 && valid(&s.repo) && self.next.is_some_and(|t| time >= t) {
            self.start(ctx, s);
        }
    }

    pub fn banner(&mut self, ctx: &Context, s: &Settings, accent: Color32) {
        self.poll(ctx, s);
        let Some(tag) = self.notice.as_deref() else {
            return;
        };
        let mut skip = false;
        TopBottomPanel::top("release notice")
            .frame(
                Frame::NONE
                    .fill(Color32::from_rgb(14, 16, 20))
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        accent,
                        RichText::new(format!("LOQVerse {tag} is available")).strong(),
                    );
                    ui.separator();
                    ui.hyperlink_to(
                        "View release",
                        format!("https://github.com/{}/releases/tag/{tag}", s.repo),
                    );
                    skip = ui.button("Skip this version").clicked();
                });
            });
        if skip {
            if let Some(cache) = &mut self.cache {
                cache.skipped = self.notice.take();
                cache.save();
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, s: &mut Settings) -> bool {
        ui.label(format!("Installed build   {INSTALLED}"));
        ui.colored_label(
            crate::DIM,
            "Checks public GitHub releases. Downloads open in your browser.",
        );
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Release source");
            if valid(&s.repo) {
                ui.hyperlink_to(
                    s.repo.as_str(),
                    format!("https://github.com/{}/releases", s.repo),
                );
            }
            if s.repo != OFFICIAL && ui.button("Use official source").clicked() {
                s.repo = OFFICIAL.into();
                changed = true;
            }
        });
        ui.collapsing("Change repository", |ui| {
            let key = ui.id().with("repository");
            let mut draft = ui
                .data_mut(|data| data.get_temp::<String>(key))
                .unwrap_or_else(|| s.repo.clone());
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        TextEdit::singleline(&mut draft)
                            .hint_text("owner/repository")
                            .char_limit(149),
                    )
                    .changed()
                {
                    ui.data_mut(|data| data.insert_temp(key, draft.clone()));
                }
                if ui
                    .add_enabled(valid(&draft) && draft != s.repo, Button::new("Save source"))
                    .clicked()
                {
                    s.repo = draft;
                    ui.data_mut(|data| data.remove::<String>(key));
                    changed = true;
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            for (v, label) in ["Stable", "Beta", "All releases"].iter().enumerate() {
                changed |= ui
                    .selectable_value(&mut s.channel, v as u8, *label)
                    .changed();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Check for updates");
            for (n, label) in [(0, "Manual"), (1, "Daily"), (7, "Weekly")] {
                changed |= ui.selectable_value(&mut s.days, n, label).changed();
            }
        });
        if !valid(&s.repo) {
            ui.colored_label(
                crate::DIM,
                "Invalid release source. Select the official repository.",
            );
        } else if !changed {
            if ui
                .add_enabled(self.pending.is_none(), Button::new("Check now"))
                .clicked()
            {
                self.start(ui.ctx(), s);
            }
            if self.pending.is_some() {
                ui.colored_label(crate::DIM, "Checking GitHub…");
            } else if let Some(message) = self.error {
                ui.colored_label(crate::DIM, message);
            } else if let Some(cache) = self
                .cache
                .as_ref()
                .filter(|c| c.checked > 0 && c.matches(s))
            {
                match &cache.tag {
                    Some(tag) if newer(tag) => {
                        ui.hyperlink_to(
                            format!("Download {tag} from GitHub"),
                            format!("https://github.com/{}/releases/tag/{tag}", s.repo),
                        );
                    }
                    Some(_) => {
                        ui.label("You're up to date.");
                    }
                    None => {
                        ui.colored_label(crate::DIM, "No matching versioned releases yet.");
                    }
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &[u8] = br#"[
        {"tag_name":"EarlyAcess","draft":false,"prerelease":false},
        {"tag_name":"v9.0.0","draft":true,"prerelease":false},
        {"tag_name":"v1.10.0","draft":false,"prerelease":false},
        {"tag_name":"1.9.0","draft":false,"prerelease":false},
        {"tag_name":"v2.0.0-beta.1","draft":false,"prerelease":false},
        {"tag_name":"v2.0.0","draft":false,"prerelease":true}
    ]"#;

    #[test]
    fn selects_highest_published_version_for_channel() {
        assert_eq!(latest(FEED, 0).unwrap().as_deref(), Some("v1.10.0"));
        assert_eq!(latest(FEED, 1).unwrap().as_deref(), Some("v2.0.0-beta.1"));
        assert_eq!(latest(FEED, 2).unwrap().as_deref(), Some("v2.0.0"));
        assert_eq!(latest(b"[]", 2).unwrap(), None);
        assert!(latest(b"{}", 2).is_err());
    }

    #[test]
    fn only_newer_releases_notify_and_skips_are_per_tag() {
        assert!(!newer(&format!("v{INSTALLED}+build.2")));
        assert!(!newer("0.0.1"));
        assert!(!newer("v1.0.0/../bad"));
        let mut c = Cache {
            tag: Some("v99.0.0".into()),
            ..Default::default()
        };
        assert_eq!(c.available(), Some("v99.0.0"));
        c.skipped = c.tag.clone();
        assert!(c.available().is_none());
        c.tag = Some("v99.0.1".into());
        assert_eq!(c.available(), Some("v99.0.1"));
    }

    #[test]
    fn checks_respect_interval_and_clock_changes() {
        let c = Cache {
            checked: 100,
            ..Default::default()
        };
        assert_eq!(c.delay(1, 101).as_secs(), DAY - 1);
        assert!(c.delay(7, 100 + DAY * 7).is_zero());
        assert!(c.delay(1, 99).is_zero());
        assert!(valid(OFFICIAL));
        assert!(!valid("example.com/../bad"));
    }

    #[test]
    fn renders_pending_notice_without_polling_again() {
        let ctx = Context::default();
        let s = Settings::default();
        let mut updates = Updates {
            cache: Some(Cache {
                repo: s.repo.clone(),
                channel: s.channel,
                tag: Some("v99.1.0".into()),
                checked: now(),
                skipped: None,
            }),
            ..Default::default()
        };
        let output = ctx.run(RawInput::default(), |ctx| {
            updates.banner(ctx, &s, Color32::WHITE);
        });
        assert!(!output.shapes.is_empty());
        assert_eq!(updates.notice.as_deref(), Some("v99.1.0"));
        assert!(updates.pending.is_none());
    }

    #[test]
    #[ignore = "requires public GitHub access"]
    fn public_release_feed() {
        let data = crate::github::releases(OFFICIAL).unwrap();
        let tag = latest(&data, 2).unwrap();
        println!("Latest public LOQVerse release: {tag:?}");
        assert!(tag.is_some());
    }
}
