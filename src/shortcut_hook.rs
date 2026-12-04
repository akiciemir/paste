use std::io;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

const CTRL: u8 = 1;
const ALT: u8 = 2;
const SHIFT: u8 = 4;
const WIN: u8 = 8;
// Unassigned virtual key; tapping it while Win is held keeps Start from opening on Win release.
const MASK_KEY: u16 = 0xE8;

static TARGET_KEY: AtomicU16 = AtomicU16::new(0);
static TARGET_MODS: AtomicU8 = AtomicU8::new(0);
static PRESSED: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);

/// Virtual key for letters, digits and F1–F24, the keys a picker shortcut realistically uses.
pub fn virtual_key(code: Code) -> Option<u16> {
    let name = code.to_string();
    if let Some(c) = name.strip_prefix("Key").filter(|s| s.len() == 1) {
        return Some(c.as_bytes()[0] as u16);
    }
    if let Some(d) = name.strip_prefix("Digit").filter(|s| s.len() == 1) {
        return Some(d.as_bytes()[0] as u16);
    }
    let n: u16 = name.strip_prefix('F')?.parse().ok()?;
    (1..=24).contains(&n).then_some(0x70 + n - 1)
}

fn mod_bits(mods: Modifiers) -> u8 {
    let mut bits = 0;
    for (flag, bit) in [
        (Modifiers::CONTROL, CTRL),
        (Modifiers::ALT, ALT),
        (Modifiers::SHIFT, SHIFT),
        (Modifiers::META, WIN),
    ] {
        if mods.contains(flag) {
            bits |= bit;
        }
    }
    bits
}

/// Fallback for shortcuts another program or Windows already registered:
/// a low-level hook sees the keys before hotkey dispatch.
pub struct ShortcutHook {
    handle: HHOOK,
}

impl ShortcutHook {
    pub fn install(hotkey: HotKey) -> io::Result<ShortcutHook> {
        let key = virtual_key(hotkey.key).ok_or_else(|| {
            io::Error::other(format!(
                "{:?} is not supported by the fallback hook",
                hotkey.key
            ))
        })?;
        TARGET_KEY.store(key, Ordering::Relaxed);
        TARGET_MODS.store(mod_bits(hotkey.mods), Ordering::Relaxed);
        let module = unsafe { GetModuleHandleW(std::ptr::null()) };
        let handle = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(callback), module, 0) };
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(ShortcutHook { handle })
        }
    }
}

impl Drop for ShortcutHook {
    fn drop(&mut self) {
        unsafe { UnhookWindowsHookEx(self.handle) };
    }
}

pub fn take_pressed() -> bool {
    PRESSED.swap(false, Ordering::Relaxed)
}

fn down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn held_mods() -> u8 {
    let mut bits = 0;
    if down(VK_CONTROL) {
        bits |= CTRL;
    }
    if down(VK_MENU) {
        bits |= ALT;
    }
    if down(VK_SHIFT) {
        bits |= SHIFT;
    }
    if down(VK_LWIN) || down(VK_RWIN) {
        bits |= WIN;
    }
    bits
}

unsafe extern "system" fn callback(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let message = wparam as u32;
        let is_down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        let is_up = message == WM_KEYUP || message == WM_SYSKEYUP;
        let key = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) }.vkCode as u16;
        if key == TARGET_KEY.load(Ordering::Relaxed) && (is_down || is_up) {
            let mods = TARGET_MODS.load(Ordering::Relaxed);
            if is_down && (HELD.load(Ordering::Relaxed) || held_mods() == mods) {
                if !HELD.swap(true, Ordering::Relaxed) {
                    PRESSED.store(true, Ordering::Relaxed);
                    if mods & WIN != 0 {
                        send_mask_key();
                    }
                }
                return 1;
            }
            if is_up && HELD.swap(false, Ordering::Relaxed) {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

fn send_mask_key() {
    let input = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: MASK_KEY,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [input(0), input(KEYEVENTF_KEYUP)];
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_keys() {
        assert_eq!(virtual_key(Code::KeyC), Some(0x43));
        assert_eq!(virtual_key(Code::Digit7), Some(0x37));
        assert_eq!(virtual_key(Code::F1), Some(0x70));
        assert_eq!(virtual_key(Code::F12), Some(0x7B));
        assert_eq!(virtual_key(Code::Space), None);
        assert_eq!(mod_bits(Modifiers::META | Modifiers::SHIFT), WIN | SHIFT);
    }
}
