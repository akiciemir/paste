use std::io;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, GlobalFree, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardOwner, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_CONTROL,
};
use windows_sys::Win32::UI::Shell::DragQueryFileW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, MSG, PostMessageW, RegisterClassW, SetForegroundWindow,
    TranslateMessage, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::history::{Clip, Content};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const WM_CLIPBOARDUPDATE: u32 = 0x031D;
const VK_V: u16 = 0x56;
/// Larger copies (a whole log file, say) are skipped to keep history.json small.
const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
const MAX_PIXELS: u64 = 40_000_000;
/// HTML and RTF beyond this are dropped; the plain text is still kept.
const MAX_FORMAT_BYTES: usize = 2 * 1024 * 1024;

static CHANGED: AtomicBool = AtomicBool::new(false);
static OWN_SEQ: AtomicU32 = AtomicU32::new(0);
static OWNER: AtomicIsize = AtomicIsize::new(0);
static PAUSED: AtomicBool = AtomicBool::new(false);
static NOTIFY: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

pub fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

pub fn set_paused(paused: bool) {
    PAUSED.store(paused, Ordering::Relaxed);
}

/// Wakes the UI thread.
pub fn notify() {
    if let Some(notify) = NOTIFY.get() {
        notify();
    }
}

/// Posts a message to the hidden window, which also owns the tray icon.
pub fn post(msg: u32, wparam: usize) {
    let hwnd = OWNER.load(Ordering::Relaxed) as HWND;
    if !hwnd.is_null() {
        unsafe { PostMessageW(hwnd, msg, wparam, 0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Watches the clipboard from a hidden window on its own thread. The window is a real
/// top-level one, not message-only, so it also hears Explorer restart for the tray icon.
pub fn start_listener(notify: impl Fn() + Send + Sync + 'static) -> io::Result<()> {
    let _ = NOTIFY.set(Box::new(notify));
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let class = wide("PasteClipboardListener");
        let module = unsafe { GetModuleHandleW(std::ptr::null()) };
        let mut wc: WNDCLASSW = unsafe { std::mem::zeroed() };
        wc.lpfnWndProc = Some(window_proc);
        wc.hInstance = module;
        wc.lpszClassName = class.as_ptr();
        unsafe { RegisterClassW(&wc) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                module,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() || unsafe { AddClipboardFormatListener(hwnd) } == 0 {
            let _ = tx.send(Err(io::Error::last_os_error()));
            return;
        }
        OWNER.store(hwnd as isize, Ordering::Relaxed);
        crate::tray::init(hwnd);
        let _ = tx.send(Ok(()));
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
    rx.recv()
        .unwrap_or_else(|_| Err(io::Error::other("listener thread exited")))
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        CHANGED.store(true, Ordering::Relaxed);
        notify();
        return 0;
    }
    if let Some(result) = crate::tray::handle(hwnd, msg, wp, lp) {
        return result;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// True once per clipboard change made by another program.
pub fn take_changed() -> bool {
    CHANGED.swap(false, Ordering::Relaxed)
        && unsafe { GetClipboardSequenceNumber() } != OWN_SEQ.load(Ordering::Relaxed)
}

struct Open;

impl Open {
    /// Another program may hold the clipboard for a moment; retry briefly.
    fn new() -> Option<Open> {
        let owner = OWNER.load(Ordering::Relaxed) as HWND;
        for _ in 0..10 {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

fn format_id(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) }
}

fn available(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) } != 0
}

/// Copies a clipboard handle's bytes. Must run while the clipboard is open.
fn data(format: u32) -> Option<Vec<u8>> {
    let handle = unsafe { GetClipboardData(format) };
    if handle.is_null() {
        return None;
    }
    let size = unsafe { GlobalSize(handle) };
    let ptr = unsafe { GlobalLock(handle) } as *const u8;
    if ptr.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
    unsafe { GlobalUnlock(handle) };
    Some(bytes)
}

/// Password managers mark private copies with these formats so clipboard tools skip them.
fn is_sensitive() -> bool {
    if available(format_id("ExcludeClipboardContentFromMonitorProcessing"))
        || available(format_id("Clipboard Viewer Ignore"))
    {
        return true;
    }
    let history = format_id("CanIncludeInClipboardHistory");
    available(history) && data(history).is_some_and(|b| b.len() >= 4 && b[..4] == [0, 0, 0, 0])
}

/// Executable name (lowercase) of the program that put the current data on the clipboard.
/// Programs that open the clipboard without a window leave no owner; the foreground window
/// is the best guess then, since copying is almost always done in the active window.
pub fn source_app() -> Option<String> {
    let pid = source_pid()?;
    if pid == unsafe { GetCurrentProcessId() } {
        return Some(SELF.to_string());
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
    };
    unsafe { CloseHandle(process) };
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    Some(file_name(&path).to_lowercase())
}

/// Marks data Paste put on the clipboard itself.
const SELF: &str = "\0paste";

fn source_pid() -> Option<u32> {
    let mut hwnd = unsafe { GetClipboardOwner() };
    if hwnd.is_null() {
        hwnd = unsafe { GetForegroundWindow() };
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (pid != 0).then_some(pid)
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// A registered text format, without the trailing nul; `None` when missing, too big or not UTF-8.
fn text_format(name: &str) -> Option<String> {
    let id = format_id(name);
    if !available(id) {
        return None;
    }
    let mut bytes = data(id)?;
    if let Some(end) = bytes.iter().position(|b| *b == 0) {
        bytes.truncate(end);
    }
    if bytes.is_empty() || bytes.len() > MAX_FORMAT_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

pub struct ReadOptions<'a> {
    pub capture_sensitive: bool,
    pub keep_formatting: bool,
    /// Returns true for executable names whose copies must not be kept.
    pub ignore: &'a dyn Fn(&str) -> bool,
}

pub fn read(options: &ReadOptions) -> Option<Clip> {
    let source = source_app();
    // Our own writes are normally skipped by sequence number; this also covers the race
    // where another change lands between our write and the sequence check.
    if source.as_deref() == Some(SELF) || source.as_deref().is_some_and(options.ignore) {
        return None;
    }
    let _open = Open::new()?;
    let sensitive = is_sensitive();
    let capture_sensitive = options.capture_sensitive;
    if sensitive && !capture_sensitive {
        return None;
    }
    let (content, rgba) = if available(CF_HDROP) {
        (Content::Files { paths: files()? }, None)
    } else if available(CF_UNICODETEXT) {
        let bytes = data(CF_UNICODETEXT)?;
        if bytes.len() > MAX_TEXT_BYTES {
            return None;
        }
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|u| *u != 0)
            .collect();
        let text = String::from_utf16_lossy(&units);
        if text.trim().is_empty() {
            return None;
        }
        let formatted = options.keep_formatting && !sensitive;
        let (html, rtf) = if formatted {
            (text_format("HTML Format"), text_format("Rich Text Format"))
        } else {
            (None, None)
        };
        (Content::Text { text, html, rtf }, None)
    } else if available(CF_DIB) {
        let (width, height, rgba) = dib_to_rgba(&data(CF_DIB)?)?;
        (Content::Image { width, height }, Some(Arc::new(rgba)))
    } else {
        return None;
    };
    Some(Clip {
        content,
        rgba,
        sensitive,
        source,
    })
}

fn files() -> Option<Vec<String>> {
    let drop = unsafe { GetClipboardData(CF_HDROP) };
    if drop.is_null() {
        return None;
    }
    let count = unsafe { DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0) };
    let paths: Vec<String> = (0..count)
        .filter_map(|i| {
            let len = unsafe { DragQueryFileW(drop, i, std::ptr::null_mut(), 0) };
            let mut buf = vec![0u16; len as usize + 1];
            let got = unsafe { DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32) };
            (got > 0).then(|| String::from_utf16_lossy(&buf[..got as usize]))
        })
        .collect();
    (!paths.is_empty()).then_some(paths)
}

fn set(format: u32, bytes: &[u8]) -> bool {
    let mem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) };
    if mem.is_null() {
        return false;
    }
    let ptr = unsafe { GlobalLock(mem) } as *mut u8;
    if ptr.is_null() {
        unsafe { GlobalFree(mem) };
        return false;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        GlobalUnlock(mem);
    }
    // On success the clipboard owns the memory.
    if unsafe { SetClipboardData(format, mem) }.is_null() {
        unsafe { GlobalFree(mem) };
        return false;
    }
    true
}

/// Puts an item back on the clipboard. Private items keep their private markers,
/// so Windows clipboard history and other tools skip them again.
/// With `plain`, only the text goes back, without its HTML or RTF.
pub fn write(content: &Content, rgba: Option<&[u8]>, sensitive: bool, plain: bool) -> bool {
    let Some(_open) = Open::new() else {
        return false;
    };
    unsafe { EmptyClipboard() };
    let ok = match content {
        Content::Text { text, html, rtf } => {
            let bytes: Vec<u8> = wide(text).iter().flat_map(|u| u.to_le_bytes()).collect();
            let ok = set(CF_UNICODETEXT, &bytes);
            if !plain {
                for (name, value) in [("HTML Format", html), ("Rich Text Format", rtf)] {
                    if let Some(value) = value {
                        let mut bytes = value.as_bytes().to_vec();
                        bytes.push(0);
                        set(format_id(name), &bytes);
                    }
                }
            }
            ok
        }
        Content::Image { width, height } => {
            rgba.is_some_and(|px| set(CF_DIB, &rgba_to_dib(*width, *height, px)))
        }
        Content::Files { paths } => set(CF_HDROP, &drop_files(paths)),
    };
    if sensitive {
        set(
            format_id("ExcludeClipboardContentFromMonitorProcessing"),
            &[0; 4],
        );
        set(format_id("CanIncludeInClipboardHistory"), &[0; 4]);
        set(format_id("CanUploadToCloudClipboard"), &[0; 4]);
    }
    OWN_SEQ.store(unsafe { GetClipboardSequenceNumber() }, Ordering::Relaxed);
    ok
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

/// Gives focus back to `target` and sends Ctrl+V once our window has had time to hide.
pub fn paste_into(target: isize) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(120));
        if target != 0 {
            unsafe { SetForegroundWindow(target as HWND) };
        }
        std::thread::sleep(Duration::from_millis(60));
        let key = |vk, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [
            key(VK_CONTROL, 0),
            key(VK_V, 0),
            key(VK_V, KEYEVENTF_KEYUP),
            key(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            )
        };
    });
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Reads an uncompressed 24 or 32 bit DIB (header plus pixels) into top-down RGBA.
pub fn dib_to_rgba(b: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let header = u32_at(b, 0)? as usize;
    let width = u32_at(b, 4)? as i32;
    let height = u32_at(b, 8)? as i32;
    let bits = u16_at(b, 14)? as usize;
    let compression = u32_at(b, 16)?;
    let colors = u32_at(b, 32)? as usize;
    if header < 40 || width <= 0 || height == 0 || !matches!(bits, 24 | 32) {
        return None;
    }
    let masks = match compression {
        0 => 0,
        3 if header == 40 => 12,
        3 => 0,
        _ => return None,
    };
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    if (w as u64) * (h as u64) > MAX_PIXELS {
        return None;
    }
    let start = header + masks + colors * 4;
    let stride = (w * bits).div_ceil(32) * 4;
    let pixels = b.get(start..start + stride * h)?;
    let step = bits / 8;
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = if height > 0 { h - 1 - y } else { y };
        let line = &pixels[row * stride..row * stride + w * step];
        for px in line.chunks_exact(step) {
            let a = if step == 4 { px[3] } else { 255 };
            out.extend_from_slice(&[px[2], px[1], px[0], a]);
        }
    }
    // Most programs leave the alpha byte of a 32 bit DIB at zero; treat that as opaque.
    if step == 4 && out.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        out.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p[3] = 255);
    }
    Some((w as u32, h as u32, out))
}

/// Builds a bottom-up 32 bit DIB from top-down RGBA.
pub fn rgba_to_dib(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut b = Vec::with_capacity(40 + w * h * 4);
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(width as i32).to_le_bytes());
    b.extend_from_slice(&(height as i32).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&((w * h * 4) as u32).to_le_bytes());
    b.extend_from_slice(&[0; 16]);
    for y in (0..h).rev() {
        for p in rgba[y * w * 4..(y + 1) * w * 4].as_chunks::<4>().0 {
            b.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    b
}

/// DROPFILES header (20 bytes, wide paths) followed by a double-null-terminated path list.
fn drop_files(paths: &[String]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&20u32.to_le_bytes());
    b.extend_from_slice(&[0; 12]);
    b.extend_from_slice(&1u32.to_le_bytes());
    for p in paths {
        b.extend(wide(p).iter().flat_map(|u| u.to_le_bytes()));
    }
    b.extend_from_slice(&[0, 0]);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_round_trip() {
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 128, //
            0, 0, 255, 255, 9, 9, 9, 255,
        ];
        let dib = rgba_to_dib(2, 2, &rgba);
        assert_eq!(dib_to_rgba(&dib), Some((2, 2, rgba)));
    }

    #[test]
    fn dib_24_bit_top_down_with_padding() {
        let mut dib = rgba_to_dib(1, 1, &[0, 0, 0, 0])[..40].to_vec();
        dib[4..8].copy_from_slice(&3i32.to_le_bytes());
        dib[8..12].copy_from_slice(&(-1i32).to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        // 3 pixels * 3 bytes = 9, padded to 12.
        dib.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 0, 0]);
        let (w, h, px) = dib_to_rgba(&dib).unwrap();
        assert_eq!((w, h), (3, 1));
        assert_eq!(px, vec![3, 2, 1, 255, 6, 5, 4, 255, 9, 8, 7, 255]);
        assert_eq!(dib_to_rgba(&dib[..45]), None);
    }

    #[test]
    fn zero_alpha_means_opaque() {
        let dib = rgba_to_dib(1, 1, &[10, 20, 30, 0]);
        assert_eq!(dib_to_rgba(&dib).unwrap().2, vec![10, 20, 30, 255]);
    }

    #[test]
    fn file_names() {
        assert_eq!(file_name("C:\\Program Files\\App\\App.EXE"), "App.EXE");
        assert_eq!(file_name("app.exe"), "app.exe");
    }

    #[test]
    fn drop_files_layout() {
        let b = drop_files(&["C:\\a".into()]);
        assert_eq!(b.len(), 20 + 5 * 2 + 2);
        assert_eq!(&b[16..20], &1u32.to_le_bytes());
        assert_eq!(&b[b.len() - 4..], &[0, 0, 0, 0]);
    }
}
