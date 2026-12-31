use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    os::windows::{ffi::OsStringExt, io::AsRawHandle},
    ptr::null,
};
use windows_sys::Win32::Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*};

pub struct Controller(File);
impl Controller {
    pub fn open() -> Option<Self> {
        // Four-zone controllers from the bundled toolkit. Also validate the HID collection below.
        unsafe {
            let mut guid = std::mem::zeroed();
            HidD_GetHidGuid(&mut guid);
            let mut len = 0;
            if CM_Get_Device_Interface_List_SizeW(&mut len, &guid, null(), 0) != 0 {
                return None;
            }
            let mut paths = vec![0u16; len as usize];
            if CM_Get_Device_Interface_ListW(&guid, null(), paths.as_mut_ptr(), len, 0) != 0 {
                return None;
            }
            for path in paths.split(|&c| c == 0) {
                let name = OsString::from_wide(path);
                let lower = name.to_string_lossy().to_ascii_lowercase();
                let pid = lower
                    .strip_prefix(r"\\?\hid#vid_048d&pid_")
                    .and_then(|s| s.split(['&', '#']).next());
                if !matches!(
                    pid,
                    Some(
                        "c995"
                            | "c994"
                            | "c993"
                            | "c985"
                            | "c984"
                            | "c983"
                            | "c975"
                            | "c973"
                            | "c965"
                            | "c963"
                            | "c955"
                    )
                ) {
                    continue;
                }
                let Ok(file) = OpenOptions::new().read(true).write(true).open(name) else {
                    continue;
                };
                let mut data = 0;
                if HidD_GetPreparsedData(file.as_raw_handle(), &mut data) == 0 {
                    continue;
                }
                let mut caps: HIDP_CAPS = std::mem::zeroed();
                let status = HidP_GetCaps(data, &mut caps);
                HidD_FreePreparsedData(data);
                if status == HIDP_STATUS_SUCCESS
                    && caps.UsagePage == 0xff89
                    && caps.Usage == 0xcc
                    && caps.FeatureReportByteLength == 33
                {
                    return Some(Self(file));
                }
            }
        }
        None
    }
    pub fn send(&self, packet: &[u8; 33]) -> bool {
        unsafe { HidD_SetFeature(self.0.as_raw_handle(), packet.as_ptr().cast(), 33) != 0 }
    }
    #[cfg(test)]
    pub fn current(&self) -> Option<[u8; 33]> {
        let mut data = [0u8; 33];
        data[0] = 0xcc;
        let ok = unsafe { HidD_GetFeature(self.0.as_raw_handle(), data.as_mut_ptr().cast(), 33) };
        #[cfg(test)]
        println!(
            "Read result {ok}, header and mode {:?}, other bytes nonzero: {}",
            &data[..5],
            data[5..].iter().any(|&v| v != 0)
        );
        (ok != 0 && data[0..2] == [0xcc, 0x16] && matches!(data[2], 0 | 1 | 3 | 4 | 6))
            .then_some(data)
    }
}

#[test]
#[ignore = "requires a 4-zone LOQ keyboard"]
fn inspect_lighting() {
    let controller = Controller::open().expect("No compatible lighting collection");
    println!(
        "Lighting interface available. Current effect, speed, brightness: {:?}",
        controller.current().map(|p| [p[2], p[3], p[4]])
    );
}
