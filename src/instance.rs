use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForSingleObject,
};

const SHOW_EVENT: &str = "Local\\paste-show";

static SHOW_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Returns false when Paste is already running. Unless `background` is set,
/// the running instance is asked to show its window.
pub fn claim(background: bool) -> bool {
    let name: Vec<u16> = SHOW_EVENT.encode_utf16().chain(Some(0)).collect();
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if event.is_null() {
        return true;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            if !background {
                SetEvent(event);
            }
            CloseHandle(event);
        }
        return false;
    }

    // The handle stays open for the life of the process.
    let event = event as usize;
    std::thread::spawn(move || {
        while unsafe { WaitForSingleObject(event as _, INFINITE) } == WAIT_OBJECT_0 {
            SHOW_REQUESTED.store(true, Ordering::Relaxed);
        }
    });
    true
}

pub fn request_show() {
    SHOW_REQUESTED.store(true, Ordering::Relaxed);
}

pub fn take_show_request() -> bool {
    SHOW_REQUESTED.swap(false, Ordering::Relaxed)
}

pub const BACKGROUND_ARG: &str = "--background";
