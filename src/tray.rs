use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed},
        OnceLock,
    },
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();
pub static MINIMIZE: AtomicBool = AtomicBool::new(false);
pub static HIDDEN: AtomicBool = AtomicBool::new(false);
static MINIMIZED: AtomicBool = AtomicBool::new(false);
static ROOT: AtomicIsize = AtomicIsize::new(0);
static TO_TRAY: AtomicBool = AtomicBool::new(true);
static QUIT: AtomicBool = AtomicBool::new(false);
const HIDE: u32 = WM_APP + 19;
const EXIT: u32 = WM_APP + 20;
static READY: AtomicBool = AtomicBool::new(false);
static RESTART: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const CALLBACK: u32 = WM_APP + 17;
const OPEN: u32 = WM_APP + 18;
const CLASS: *const u16 = w!("LOQVerseTrayHost");
pub struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn acquire_named(name: *const u16) -> std::io::Result<Option<Instance>> {
    unsafe {
        let handle = CreateMutexW(null(), 0, name);
        if handle.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return Ok(None);
        }
        Ok(Some(Instance(handle)))
    }
}
pub fn acquire(demo: bool) -> std::io::Result<Option<Instance>> {
    acquire_named(if demo {
        w!("Local\\LOQVerse.Demo.Instance.v1")
    } else {
        w!("Local\\LOQVerse.Live.Instance.v1")
    })
}
pub fn background() -> bool {
    HIDDEN.load(Relaxed) || MINIMIZED.load(Relaxed)
}
pub fn existing() -> bool {
    unsafe {
        let h = FindWindowW(CLASS, null());
        if h.is_null() {
            return false;
        }
        std::env::args().any(|a| a == "--tray") || PostMessageW(h, OPEN, 0, 0) != 0
    }
}
unsafe fn icon(h: HWND, op: u32) -> bool {
    let mut data: NOTIFYICONDATAW = std::mem::zeroed();
    data.cbSize = std::mem::size_of_val(&data) as u32;
    data.hWnd = h;
    data.uID = 1;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = CALLBACK;
    data.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as *const u16);
    for (slot, ch) in data
        .szTip
        .iter_mut()
        .zip("Early Access LOQVerse 0.2".encode_utf16())
    {
        *slot = ch;
    }
    Shell_NotifyIconW(op, &data) != 0
}
pub fn signal(a: u8) {
    unsafe {
        let h = ROOT.load(Relaxed) as HWND;
        if !h.is_null() {
            PostMessageW(
                h,
                match a {
                    1 => OPEN,
                    2 => EXIT,
                    _ => HIDE,
                },
                0,
                0,
            );
        }
    }
}
unsafe extern "system" fn dashboard(
    h: HWND,
    m: u32,
    wparam: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    match m {
        WM_SIZE => {
            let minimized = wparam == SIZE_MINIMIZED as usize;
            if MINIMIZED.swap(minimized, Relaxed) != minimized {
                crate::sensors::win::wake();
                if let Some(c) = CTX.get() {
                    c.request_repaint();
                }
            }
        }
        WM_QUERYENDSESSION => return 1,
        WM_ENDSESSION if wparam != 0 => {
            QUIT.store(true, Relaxed);
            PostMessageW(h, WM_CLOSE, 0, 0);
            return 0;
        }
        OPEN => {
            MINIMIZED.store(false, Relaxed);
            HIDDEN.store(false, Relaxed);
            ShowWindow(
                h,
                if IsIconic(h) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(h);
            crate::sensors::win::wake();
            if let Some(c) = CTX.get() {
                c.request_repaint();
            }
            return 0;
        }
        EXIT => {
            QUIT.store(true, Relaxed);
            let host = FindWindowW(CLASS, null());
            if !host.is_null() {
                icon(host, NIM_DELETE);
            }
            ShowWindow(h, SW_SHOWNOACTIVATE);
            PostMessageW(h, WM_CLOSE, 0, 0);
            return 0;
        }
        WM_SYSCOMMAND
            if wparam & 0xfff0 == SC_MINIMIZE as usize
                && READY.load(Relaxed)
                && MINIMIZE.load(Relaxed) =>
        {
            PostMessageW(h, HIDE, 0, 0);
            return 0;
        }
        WM_CLOSE | HIDE
            if READY.load(Relaxed)
                && !QUIT.load(Relaxed)
                && (m == HIDE || TO_TRAY.load(Relaxed)) =>
        {
            HIDDEN.store(true, Relaxed);
            ShowWindow(h, SW_HIDE);
            crate::sensors::win::wake();
            return 0;
        }
        WM_DESTROY => {
            let host = FindWindowW(CLASS, null());
            if !host.is_null() {
                PostMessageW(host, WM_CLOSE, 0, 0);
            }
        }
        _ => {}
    }
    DefSubclassProc(h, m, wparam, l)
}

#[test]
fn instance_guard_is_exclusive_and_released() {
    let name: Vec<u16> = format!("Local\\LOQVerse.Test.{}\0", std::process::id())
        .encode_utf16()
        .collect();
    let first = acquire_named(name.as_ptr()).unwrap().unwrap();
    assert!(acquire_named(name.as_ptr()).unwrap().is_none());
    drop(first);
    assert!(acquire_named(name.as_ptr()).unwrap().is_some());
}
unsafe extern "system" fn proc(h: HWND, m: u32, wparam: usize, l: isize) -> isize {
    match m {
        OPEN => signal(1),
        CALLBACK => match l as u32 {
            WM_LBUTTONUP => signal(1),
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, 1, w!("Open LOQVerse"));
                AppendMenuW(menu, MF_STRING, 2, w!("Quit"));
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                SetForegroundWindow(h);
                let id = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    pt.x,
                    pt.y,
                    0,
                    h,
                    null(),
                );
                DestroyMenu(menu);
                PostMessageW(h, WM_NULL, 0, 0);
                if id > 0 {
                    signal(id as u8);
                }
            }
            _ => {}
        },
        WM_TIMER if wparam == 1 => {
            if icon(h, NIM_ADD) {
                READY.store(true, Relaxed);
                KillTimer(h, 1);
                if std::env::args().any(|a| a == "--tray") {
                    signal(3);
                }
            }
        }
        WM_DESTROY => {
            icon(h, NIM_DELETE);
            PostQuitMessage(0);
        }
        _ if m != 0 && m == RESTART.load(Relaxed) => {
            READY.store(icon(h, NIM_ADD), Relaxed);
            if !READY.load(Relaxed) {
                SetTimer(h, 1, 1500, None);
            }
        }
        _ => return DefWindowProcW(h, m, wparam, l),
    }
    0
}
pub fn update(ctx: &eframe::egui::Context, frame: &eframe::Frame, close: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    TO_TRAY.store(close, Relaxed);
    if CTX.get().is_some() {
        return;
    }
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let h = win.hwnd.get() as HWND;
    unsafe {
        if SetWindowSubclass(h, Some(dashboard), 1, 0) == 0 {
            return;
        }
    }
    ROOT.store(h as isize, Relaxed);
    if CTX.set(ctx.clone()).is_err() {
        return;
    }
    std::thread::spawn(|| unsafe {
        let module = GetModuleHandleW(null());
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.hInstance = module;
        class.lpszClassName = CLASS;
        class.lpfnWndProc = Some(proc);
        if RegisterClassW(&class) == 0 {
            return;
        }
        RESTART.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("LOQ-Verse Tray"),
            0,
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
        READY.store(icon(h, NIM_ADD), Relaxed);
        if !READY.load(Relaxed) {
            SetTimer(h, 1, 1500, None);
        }
        if READY.load(Relaxed)
            && std::env::args().any(|a| a == "--tray")
            && crate::settings::Settings::load().start_minimized
        {
            signal(3);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}
