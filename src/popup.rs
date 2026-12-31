use eframe::egui::*;
use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
        OnceLock,
    },
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};
pub static MASK: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(u16::MAX);
pub static LAST: AtomicU8 = AtomicU8::new(255);
static WINDOW: OnceLock<isize> = OnceLock::new();
static MODE: AtomicU8 = AtomicU8::new(255);
pub static ENABLED: AtomicBool = AtomicBool::new(true);
const SHOW: u32 = WM_APP + 70;
pub fn mode(m: usize) {
    let old = MODE.swap(m as u8, Relaxed);
    if old != 255 && old != m as u8 {
        emit(0, false);
    }
}
pub fn emit(icon: u8, off: bool) {
    LAST.store(icon, Relaxed);
    let bit = match icon {
        60 => 8,
        144 => 9,
        i => i.min(15),
    };
    if !ENABLED.load(Relaxed) || MASK.load(Relaxed) & (1 << bit) == 0 {
        return;
    }
    if let Some(&h) = WINDOW.get() {
        unsafe {
            PostMessageW(h as HWND, SHOW, icon as usize, off as isize);
        }
    }
}
pub fn preview(i: usize) {
    if let Some(&h) = WINDOW.get() {
        unsafe {
            PostMessageW(h as HWND, SHOW, 256 + i.min(3), 0);
        }
    }
}
pub fn start() {
    std::thread::spawn(|| unsafe {
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: module,
            lpszClassName: w!("LOQVerseOverlay"),
            lpfnWndProc: Some(proc),
            ..std::mem::zeroed()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.lpszClassName,
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return;
        }
        let _ = WINDOW.set(h as isize);
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    });
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        SHOW => {
            let mode = MODE.load(Relaxed);
            if (256..260).contains(&w) {
                draw(h, w - 256, 0, false);
            } else {
                draw(h, if mode < 4 { mode as usize } else { 1 }, w as u8, l != 0);
            }
            SetTimer(h, 1, 1450, None);
            SetTimer(h, 2, 120, None);
        }
        WM_TIMER if w == 1 => {
            KillTimer(h, 1);
            KillTimer(h, 2);
            ShowWindow(h, SW_HIDE);
        }
        WM_TIMER if w == 2 => {
            SetWindowPos(
                h,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}
unsafe fn draw(h: HWND, mode: usize, icon: u8, off: bool) {
    let scale = (windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h) as f32 / 96.).clamp(1., 4.);
    let n = (96. * scale).round() as i32;
    let size = SIZE { cx: n, cy: n };
    let dst = POINT {
        x: (GetSystemMetrics(SM_CXSCREEN) - n) / 2,
        y: GetSystemMetrics(SM_CYSCREEN) - (182. * scale) as i32,
    };
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: n,
        biHeight: -n,
        biPlanes: 1,
        biBitCount: 32,
        ..std::mem::zeroed()
    };
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return;
    }
    let mut bits = null_mut();
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if !bmp.is_null() {
        let old = SelectObject(dc, bmp);
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), (n * n) as usize);
        pixels.fill([0; 4]);
        let canvas = Canvas {
            pixels: std::cell::RefCell::new(pixels),
            n,
            scale,
        };
        crate::osd::paint(&canvas, mode, icon, off);
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        UpdateLayeredWindow(
            h,
            null_mut(),
            &dst,
            &size,
            dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        );
        SetWindowPos(
            h,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        SelectObject(dc, old);
        DeleteObject(bmp);
    }
    DeleteDC(dc);
}
pub struct Canvas<'a> {
    pixels: std::cell::RefCell<&'a mut [[u8; 4]]>,
    n: i32,
    scale: f32,
}
impl Canvas<'_> {
    fn stroke(&self, a: Pos2, b: Pos2, r: f32, color: Color32) {
        let mut pixels = self.pixels.borrow_mut();
        let s = self.scale;
        let a = a * s;
        let b = b * s;
        let v = b - a;
        let radius = r * s + 0.5;
        let area = Rect::from_two_pos(a, b).expand(radius);
        for y in (area.top() as i32).max(0)..(area.bottom().ceil() as i32).min(self.n) {
            for x in (area.left() as i32).max(0)..(area.right().ceil() as i32).min(self.n) {
                let q = pos2(x as f32 + 0.5, y as f32 + 0.5) - a;
                let d = (q - v * (q.dot(v) / v.length_sq().max(0.001)).clamp(0., 1.)).length();
                let k = (radius - d).clamp(0., 1.);
                if k == 0. {
                    continue;
                }
                let px = &mut pixels[(y * self.n + x) as usize];
                let remain = 1. - k * color.a() as f32 / 255.;
                for (dst, src) in px
                    .iter_mut()
                    .zip([color.b(), color.g(), color.r(), color.a()])
                {
                    *dst = (*dst as f32 * remain + src as f32 * k).round() as u8;
                }
            }
        }
    }
    pub fn add(&self, shape: Shape) {
        if let Shape::Path(path) = shape {
            if let epaint::ColorMode::Solid(color) = path.stroke.color {
                for pair in path.points.windows(2) {
                    self.stroke(pair[0], pair[1], path.stroke.width / 2., color);
                }
            }
        }
    }
    pub fn line_segment(&self, [a, b]: [Pos2; 2], st: Stroke) {
        self.stroke(a, b, st.width / 2., st.color)
    }
    pub fn circle_filled(&self, c: Pos2, r: f32, color: Color32) {
        self.stroke(c, c, r, color)
    }
    pub fn circle_stroke(&self, c: Pos2, r: f32, st: Stroke) {
        self.add(Shape::line(
            (0..=48)
                .map(|i| c + Vec2::angled(i as f32 * std::f32::consts::TAU / 48.) * r)
                .collect(),
            st,
        ))
    }
    pub fn rect_stroke(&self, r: Rect, round: f32, st: Stroke, _: StrokeKind) {
        let k = round.min(r.width() / 2.).min(r.height() / 2.);
        let inner = r.shrink(k);
        let mut path = vec![];
        for (i, p) in [
            inner.right_bottom(),
            inner.left_bottom(),
            inner.left_top(),
            inner.right_top(),
        ]
        .iter()
        .enumerate()
        {
            for j in 0..=8 {
                path.push(
                    *p + Vec2::angled((i as f32 + j as f32 / 8.) * std::f32::consts::FRAC_PI_2) * k,
                );
            }
        }
        path.push(path[0]);
        self.add(Shape::line(path, st));
    }
}
