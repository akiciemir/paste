use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadImageW, MF_CHECKED, MF_SEPARATOR, MF_STRING, PostMessageW,
    RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
};

use crate::clipboard;

const WM_APP: u32 = 0x8000;
const WM_TRAY: u32 = WM_APP + 1;
/// wparam 1 shows the icon, 0 removes it.
pub const WM_TRAY_SET: u32 = WM_APP + 2;
const WM_NULL: u32 = 0;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_CONTEXTMENU: u32 = 0x007B;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Show,
    TogglePause,
    Settings,
    Quit,
}

impl Action {
    fn from_id(id: u8) -> Option<Action> {
        match id {
            1 => Some(Action::Show),
            2 => Some(Action::TogglePause),
            3 => Some(Action::Settings),
            4 => Some(Action::Quit),
            _ => None,
        }
    }
}

static ACTION: AtomicU8 = AtomicU8::new(0);
static WANTED: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Runs on the hidden window's thread once the window exists.
pub fn init(hwnd: HWND) {
    WINDOW.store(hwnd as isize, Ordering::Relaxed);
    let id = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    TASKBAR_CREATED.store(id, Ordering::Relaxed);
}

/// Shows or hides the tray icon from any thread.
pub fn set_visible(show: bool) {
    clipboard::post(WM_TRAY_SET, usize::from(show));
}

/// Removes the icon right away, from any thread. Used on exit, when a posted message
/// could arrive after the process is gone and leave a dead icon behind.
pub fn remove_now() {
    let hwnd = WINDOW.load(Ordering::Relaxed) as HWND;
    if !hwnd.is_null() && WANTED.swap(false, Ordering::Relaxed) {
        remove(hwnd);
    }
}

pub fn take_action() -> Option<Action> {
    Action::from_id(ACTION.swap(0, Ordering::Relaxed))
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    nid.uCallbackMessage = WM_TRAY;
    nid
}

fn add(hwnd: HWND) {
    let mut nid = data(hwnd);
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    // Icon resource 1 is embedded by build.rs.
    nid.hIcon = unsafe {
        LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            1 as _,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
    } as _;
    let tip = wide("Paste");
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
}

fn remove(hwnd: HWND) {
    let nid = data(hwnd);
    unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
}

fn menu(hwnd: HWND) {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }
    let pause = if clipboard::paused() {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    unsafe {
        AppendMenuW(menu, MF_STRING, 1, wide("Open Paste").as_ptr());
        AppendMenuW(menu, pause, 2, wide("Pause capture").as_ptr());
        AppendMenuW(menu, MF_STRING, 3, wide("Settings").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, 4, wide("Quit").as_ptr());
    }
    let mut pt = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut pt) };
    // Without this the menu does not close when the user clicks elsewhere.
    unsafe { SetForegroundWindow(hwnd) };
    let cmd = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        )
    };
    unsafe {
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
    if cmd > 0 {
        ACTION.store(cmd as u8, Ordering::Relaxed);
        clipboard::notify();
    }
}

/// Handles tray messages for the hidden window; `None` lets the default procedure run.
pub fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if msg == WM_TRAY_SET {
        let show = wp != 0;
        WANTED.store(show, Ordering::Relaxed);
        remove(hwnd);
        if show {
            add(hwnd);
        }
        return Some(0);
    }
    let created = TASKBAR_CREATED.load(Ordering::Relaxed);
    if created != 0 && msg == created {
        // Explorer restarted and forgot every tray icon.
        if WANTED.load(Ordering::Relaxed) {
            add(hwnd);
        }
        return Some(0);
    }
    if msg == WM_TRAY {
        match lp as u32 & 0xFFFF {
            WM_LBUTTONUP => {
                ACTION.store(1, Ordering::Relaxed);
                clipboard::notify();
            }
            WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
            _ => {}
        }
        return Some(0);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_ids() {
        assert_eq!(Action::from_id(2), Some(Action::TogglePause));
        assert_eq!(Action::from_id(0), None);
        assert_eq!(Action::from_id(9), None);
    }
}
