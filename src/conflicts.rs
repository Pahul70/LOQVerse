use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::*,
};

#[derive(Default, Clone, Copy)]
pub struct Tools {
    pub throttle_stop: bool,
    pub xtu: bool,
    pub afterburner: bool,
    pub toolkit: bool,
}

impl Tools {
    pub fn voltage_locked(self) -> bool {
        self.throttle_stop || self.xtu || self.afterburner
    }
    fn record(&mut self, name: &str) {
        match name.to_ascii_lowercase().as_str() {
            "throttlestop.exe" => self.throttle_stop = true,
            "xtu.exe" | "xtuui.exe" | "xtuservice.exe" | "xtuservicecore.exe" => self.xtu = true,
            "msiafterburner.exe" | "msiafterburner64.exe" => self.afterburner = true,
            "lenovolegiontoolkit.exe" | "lenovolegiontoolkit.wpf.exe" => self.toolkit = true,
            _ => {}
        }
    }
}

pub fn scan() -> Option<Tools> {
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of_val(&entry) as u32;
        let mut tools = Tools::default();
        let mut ok = Process32FirstW(handle, &mut entry);
        while ok != 0 {
            let end = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            tools.record(&String::from_utf16_lossy(&entry.szExeFile[..end]));
            ok = Process32NextW(handle, &mut entry);
        }
        let complete = windows_sys::Win32::Foundation::GetLastError()
            == windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
        CloseHandle(handle);
        complete.then_some(tools)
    }
}

#[test]
fn cpu_conflicts_only_match_known_tools() {
    let mut t = Tools::default();
    t.record("XTUComponent.exe");
    assert!(!t.voltage_locked());
    t.record("ThrottleStop.EXE");
    assert!(t.voltage_locked());
    t.record("XtuService.exe");
    assert!(t.xtu);
}

#[test]
fn afterburner_alone_blocks_voltage() {
    let mut t = Tools::default();
    t.record("MSIAfterburner.exe");
    assert!(t.voltage_locked());
}
