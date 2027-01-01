#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
#[path = "../clocks.rs"]
mod clocks;
#[path = "../conflicts.rs"]
mod conflicts;
#[cfg(windows)]
#[path = "../energy.rs"]
mod energy;
#[cfg(windows)]
#[path = "../firmware.rs"]
mod firmware;
#[cfg(windows)]
#[path = "../input.rs"]
mod input;
#[cfg(windows)]
#[path = "../lenovo.rs"]
mod lenovo;
#[cfg(windows)]
#[path = "../overlay.rs"]
mod overlay;
#[cfg(windows)]
#[path = "../service.rs"]
mod service;
#[cfg(windows)]
#[path = "../tune_wire.rs"]
mod tune_wire;
#[cfg(windows)]
#[path = "../undervolt.rs"]
mod undervolt;
#[cfg(windows)]
#[path = "../uv_wire.rs"]
mod uv_wire;
fn main() {
    #[cfg(windows)]
    if std::env::args().any(|arg| arg == "--restore-lenovo-hotkeys") {
        overlay::restore_if_owned();
    } else {
        service::run();
    }
}
