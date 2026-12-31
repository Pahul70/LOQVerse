use super::effects::*;
use std::{
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use Effect::*;

#[derive(Default, Clone)]
pub struct View {
    pub colors: Zones,
    pub status: String,
    pub running: Option<Effect>,
    pub warning: &'static str,
}
pub enum Message {
    Preview(Option<Profile>),
    Apply(Profile),
    Heat([Option<f32>; 2]),
}
pub struct Player {
    pub tx: mpsc::Sender<Message>,
    pub view: Arc<Mutex<View>>,
}
impl Player {
    pub fn new(demo: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let view = Arc::new(Mutex::new(View::default()));
        let shared = view.clone();
        std::thread::spawn(move || run(rx, shared, demo));
        Self { tx, view }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ptr::null_mut;
    use windows::Win32::{
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::Com::*,
    };
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::*,
        System::Power::GetSystemPowerStatus,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    };
    pub struct Sources {
        meter: Option<IAudioMeterInformation>,
        com: bool,
        last: u32,
        pos: (i32, i32),
        ambient: Instant,
        battery: Instant,
    }
    impl Drop for Sources {
        fn drop(&mut self) {
            self.meter = None;
            if self.com {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }
    impl Sources {
        pub fn new() -> Self {
            let start = Instant::now() - Duration::from_secs(2);
            Self {
                meter: None,
                com: unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() },
                last: 0,
                pos: (0, 0),
                ambient: start,
                battery: start,
            }
        }
        fn meter() -> Option<IAudioMeterInformation> {
            unsafe {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
                let device = enumerator
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)
                    .ok()?;
                device.Activate(CLSCTX_ALL, None).ok()
            }
        }
        pub fn sample(&mut self, p: &Profile, input: &mut Input) -> &'static str {
            unsafe {
                match p.effect {
                    Audio => {
                        if self.meter.is_none() {
                            self.meter = Self::meter();
                        }
                        if let Some(value) = self.meter.as_ref().and_then(|m| m.GetPeakValue().ok())
                        {
                            input.audio = value.max(input.audio * 0.83);
                        } else {
                            self.meter = None;
                            input.audio = 0.;
                            return "Speaker meter unavailable";
                        }
                    }
                    Battery if self.battery.elapsed() >= Duration::from_secs(1) => {
                        self.battery = Instant::now();
                        let mut status = std::mem::zeroed();
                        if GetSystemPowerStatus(&mut status) == 0 || status.BatteryLifePercent > 100
                        {
                            return "Battery level unavailable";
                        }
                        input.battery = status.BatteryLifePercent as f32 / 100.;
                    }
                    Mouse | Typing => {
                        let mut cursor = POINT { x: 0, y: 0 };
                        let mut info = LASTINPUTINFO {
                            cbSize: size_of::<LASTINPUTINFO>() as u32,
                            dwTime: 0,
                        };
                        GetCursorPos(&mut cursor);
                        GetLastInputInfo(&mut info);
                        let moving = self.pos != (cursor.x, cursor.y);
                        input.cursor = (cursor.x as f32
                            / GetSystemMetrics(SM_CXSCREEN).max(1) as f32)
                            .clamp(0., 1.);
                        input.movement = if moving { 1. } else { input.movement * 0.94 };
                        if self.last != 0 && info.dwTime != self.last && !moving {
                            input.pulse = 1.;
                            input.strike = (input.strike + 1) % 4;
                        } else {
                            input.pulse = (input.pulse - 0.025 - p.speed as f32 * 0.0007).max(0.);
                        }
                        self.last = info.dwTime;
                        self.pos = (cursor.x, cursor.y);
                    }
                    Ambient if self.ambient.elapsed() >= Duration::from_millis(100) => {
                        self.ambient = Instant::now();
                        let dc = GetDC(null_mut());
                        if dc.is_null() {
                            return "Screen colors unavailable";
                        }
                        let w = GetSystemMetrics(SM_CXSCREEN);
                        let h = GetSystemMetrics(SM_CYSCREEN);
                        let (top, height) = match p.style {
                            1 => (h / 6, h * 2 / 3),
                            2 => (h * 4 / 5, h / 5),
                            _ => (0, h),
                        };
                        // Downsample in GDI. Only four colored pixels leave the memory DC.
                        let small = CreateCompatibleDC(dc);
                        let image = CreateCompatibleBitmap(dc, 4, 1);
                        let old = SelectObject(small, image);
                        SetStretchBltMode(small, HALFTONE);
                        SetBrushOrgEx(small, 0, 0, null_mut());
                        let ok = StretchBlt(small, 0, 0, 4, 1, dc, 0, top, w, height, SRCCOPY);
                        if ok != 0 {
                            for i in 0..4 {
                                let c = GetPixel(small, i, 0);
                                input.screen[i as usize] =
                                    [c as u8, (c >> 8) as u8, (c >> 16) as u8];
                            }
                        }
                        SelectObject(small, old);
                        DeleteObject(image);
                        DeleteDC(small);
                        ReleaseDC(null_mut(), dc);
                        if ok == 0 {
                            return "Screen colors unavailable";
                        }
                    }
                    Temperature if input.heat.contains(&None) => {
                        return "Missing sensors stay dark"
                    }
                    _ => {}
                }
            }
            ""
        }
    }
}
fn run(rx: mpsc::Receiver<Message>, shared: Arc<Mutex<View>>, demo: bool) {
    let mut view = View {
        status: if demo {
            "Demo · Preview only"
        } else {
            "Preview · Click Apply to send"
        }
        .into(),
        ..Default::default()
    };
    let mut preview = None::<Profile>;
    let mut applied = None::<Profile>;
    let mut start = Instant::now();
    let mut preview_start = start;
    let mut inputs = [Input::default(), Input::default()];
    #[cfg(windows)]
    let mut sources = [win::Sources::new(), win::Sources::new()];
    #[cfg(windows)]
    let mut device = None;
    let mut last = None;
    let mut timeout = Duration::from_secs(3600);
    loop {
        let mut changed = false;
        match rx.recv_timeout(timeout) {
            Ok(Message::Preview(p)) => {
                if preview.as_ref().map(|v| v.effect) != p.as_ref().map(|v| v.effect) {
                    preview_start = Instant::now();
                }
                preview = p;
            }
            Ok(Message::Heat(temps)) => {
                for v in &mut inputs {
                    v.heat = temps;
                }
            }
            Ok(Message::Apply(p)) if !demo && p.valid() => {
                #[cfg(windows)]
                {
                    device = crate::lighting::Controller::open();
                    if device.is_none() {
                        view.status = "Keyboard unavailable · Retry Apply".into();
                        view.running = None;
                        applied = None;
                    } else {
                        applied = Some(p);
                        changed = true;
                        start = Instant::now();
                        preview_start = start;
                        last = None;
                    }
                }
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        timeout = Duration::from_secs(3600);
        view.warning = "";
        for (i, profile) in [preview.as_ref(), applied.as_ref()].into_iter().enumerate() {
            let Some(p) = profile else {
                continue;
            };
            if i == 1 && p.effect.hardware() && !changed {
                continue;
            }
            let elapsed = if i == 0 { preview_start } else { start }
                .elapsed()
                .as_secs_f32();
            let input = &mut inputs[i];
            if demo {
                input.audio = 0.4 + 0.3 * (elapsed * 5.).cos();
                input.battery = 0.68;
                input.screen = DEFAULT;
                input.cursor = 0.5 + 0.5 * elapsed.sin();
                input.movement = 1.;
                input.pulse = 1. - elapsed.fract();
            } else {
                #[cfg(windows)]
                {
                    let warning = sources[i].sample(p, input);
                    if !warning.is_empty() {
                        view.warning = warning;
                    }
                }
            }
            let colors = render(p, elapsed, input);
            if p.effect.moving() && (i == 0 || !p.effect.hardware()) {
                timeout = timeout.min(Duration::from_millis(if p.effect == Ambient {
                    100
                } else {
                    33
                }));
            }
            if p.effect == Battery {
                timeout = timeout.min(Duration::from_secs(1));
            }
            if i == 0 {
                view.colors = colors;
            } else {
                let payload = report(p, colors);
                if last == Some(payload) {
                    continue;
                }
                #[cfg(windows)]
                if device.as_ref().is_some_and(|d| d.send(&payload)) {
                    last = Some(payload);
                    if changed {
                        view.status = format!("Applied · {}", p.effect.name());
                        view.running = Some(p.effect);
                    }
                    if p.effect.hardware() {
                        device = None;
                    }
                } else {
                    view.status = "Lighting write failed · Retry Apply".into();
                    view.running = None;
                    device = None;
                }
            }
        }
        if view.running.is_none() && applied.is_some() {
            applied = None;
        }
        *shared.lock().unwrap() = view.clone();
    }
}
