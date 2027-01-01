//! Public release metadata only. No credentials or installer downloads.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::{core::w, Win32::Networking::WinHttp::*};

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, &'static str> {
        if handle.is_null() {
            Err(NETWORK)
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

const NETWORK: &str = "Could not reach GitHub. Check your connection and try again.";

pub fn releases(repo: &str) -> Result<Vec<u8>, &'static str> {
    let path: Vec<u16> = format!("/repos/{repo}/releases?per_page=100")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // Synchronous handles live on the worker. Requests drop before their parent handles.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("LOQVerse"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 10000) == 0 {
            return Err(NETWORK);
        }
        let connection = Handle::new(WinHttpConnect(session.0, w!("api.github.com"), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let disabled = WINHTTP_DISABLE_REDIRECTS;
        if WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disabled as *const u32).cast(),
            4,
        ) == 0
            || WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return Err(NETWORK);
        }
        let mut status = 0u32;
        let mut size = 4;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
        {
            return Err(NETWORK);
        }
        match status {
            200 => {}
            404 => return Err("Repository is private or missing. Check the release source."),
            403 | 429 => return Err("GitHub declined this request. Try again later."),
            _ => return Err(NETWORK),
        }
        let mut body = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            let mut count = 0;
            if WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut count,
            ) == 0
            {
                return Err(NETWORK);
            }
            if count == 0 {
                return Ok(body);
            }
            if body.len() + count as usize > 4 * 1024 * 1024 {
                return Err("GitHub release list is too large.");
            }
            body.extend_from_slice(&buffer[..count as usize]);
        }
    }
}
