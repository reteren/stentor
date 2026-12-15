//! What Stentor has of Windows besides its window: the tray icon and its menu, the hotkey, and the one
//! running copy. They live on a thread of their own with a hidden window for their messages, and tell
//! the app through a channel.

use std::sync::OnceLock;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
    MOD_WIN,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NOTIFYICONDATAW,
    NOTIFYICON_VERSION_4,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, PostMessageW, RegisterClassW,
    RegisterWindowMessageW, SendMessageW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, HICON,
    ICONINFO, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_APP,
    WM_CONTEXTMENU, WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
};

/// What the user asked of Stentor outside its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellEvent {
    /// The tray icon was clicked, Open in its menu, or Stentor was started again.
    Show,
    Settings,
    Quit,
    /// The hotkey was pressed.
    Hotkey,
}

const CLASS: PCWSTR = w!("StentorShell");
/// Names the running copy, so that a second start only shows its window.
const ONE_COPY: PCWSTR = w!("Local\\Stentor-one-copy");
const TRAY_MESSAGE: u32 = WM_APP + 1;
/// From a second start: show the mixer.
const SHOW_MESSAGE: u32 = WM_APP + 2;
/// From the app: register the hotkey in the request at `lParam`.
const HOTKEY_MESSAGE: u32 = WM_APP + 3;
const HOTKEY_ID: i32 = 1;
const MENU_OPEN: usize = 1;
const MENU_SETTINGS: usize = 2;
const MENU_QUIT: usize = 3;

type Tell = Box<dyn Fn(ShellEvent) + Send + Sync>;

static EVENTS: OnceLock<Tell> = OnceLock::new();
static ICON: OnceLock<isize> = OnceLock::new();

/// The hidden window of the shell's thread.
#[derive(Clone, Copy)]
pub struct Shell {
    hwnd: isize,
}

/// Whether this is the only copy of Stentor. Another one is asked to show its window unless `quiet`.
pub fn first_copy(quiet: bool) -> bool {
    // The mutex lives as long as the process: its handle is never closed.
    let created = unsafe { CreateMutexW(None, false, ONE_COPY) };
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if created.is_err() || !exists {
        return true;
    }
    if !quiet {
        if let Ok(other) = unsafe { FindWindowW(CLASS, PCWSTR::null()) } {
            let _ = unsafe { PostMessageW(Some(other), SHOW_MESSAGE, WPARAM(0), LPARAM(0)) };
        }
    }
    false
}

impl Shell {
    /// Starts the thread with the tray icon. `icon` is RGBA of a square picture; `tell` runs on that
    /// thread.
    pub fn start(tell: impl Fn(ShellEvent) + Send + Sync + 'static, icon: (Vec<u8>, u32)) -> Option<Self> {
        let _ = EVENTS.set(Box::new(tell));
        let (made, ready) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("stentor-shell".into())
            .spawn(move || {
                let hwnd = unsafe { create_window() };
                let _ = made.send(hwnd.map(|h| h.0 as isize));
                let Some(hwnd) = hwnd else { return };
                if let Some(handle) = unsafe { make_icon(&icon.0, icon.1) } {
                    let _ = ICON.set(handle.0 as isize);
                }
                unsafe { add_tray(hwnd) };
                let mut msg = MSG::default();
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .ok()?;
        ready.recv().ok().flatten().map(|hwnd| Self { hwnd })
    }

    /// Makes `hotkey` (like `Ctrl+J`) open the mixer, in place of the last one. When Windows refuses it,
    /// the last one stays and the reason comes back.
    pub fn set_hotkey(&self, hotkey: &str) -> Result<(), String> {
        let Some((modifiers, key)) = parse_hotkey(hotkey) else {
            return Err(format!("{} cannot be a hotkey", label(hotkey)));
        };
        let mut request = HotkeyRequest { modifiers, key, done: false };
        // Registered on the shell's thread, whose window gets WM_HOTKEY. It answers before this returns.
        unsafe {
            SendMessageW(
                HWND(self.hwnd as _),
                HOTKEY_MESSAGE,
                Some(WPARAM(0)),
                Some(LPARAM(&mut request as *mut HotkeyRequest as isize)),
            );
        }
        if request.done {
            Ok(())
        } else {
            Err(format!("{} is used by another program", label(hotkey)))
        }
    }

    /// Takes the icon out of the tray, before Stentor quits.
    pub fn remove_tray(&self) {
        let data = tray_data(HWND(self.hwnd as _));
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    }
}

/// As people write it.
pub fn label(hotkey: &str) -> String {
    hotkey.replace("Super+", "Win+")
}

struct HotkeyRequest {
    modifiers: HOT_KEY_MODIFIERS,
    key: u32,
    done: bool,
}

/// Modifiers and the virtual key of a hotkey as `stentor_core::hotkey` writes it.
fn parse_hotkey(hotkey: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut parts: Vec<&str> = hotkey.split('+').collect();
    let key = parts.pop()?;
    let mut modifiers = MOD_NOREPEAT;
    for part in parts {
        modifiers |= match part {
            "Ctrl" => MOD_CONTROL,
            "Alt" => MOD_ALT,
            "Shift" => MOD_SHIFT,
            "Super" | "Win" => MOD_WIN,
            _ => return None,
        };
    }
    Some((modifiers, virtual_key(key)?))
}

/// Windows' number of a key named as the DOM's `code` names it, without `Key`, `Digit` and `Arrow`.
fn virtual_key(key: &str) -> Option<u32> {
    let mut chars = key.chars();
    let (first, single) = (chars.next()?, chars.next().is_none());
    if single && (first.is_ascii_uppercase() || first.is_ascii_digit()) {
        return Some(first as u32);
    }
    if let Some(n) =
        key.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n))
    {
        return Some(0x70 + n - 1);
    }
    if let Some(n) = key.strip_prefix("Numpad").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n <= 9) {
        return Some(0x60 + n);
    }
    Some(match key {
        "Up" => 0x26,
        "Down" => 0x28,
        "Left" => 0x25,
        "Right" => 0x27,
        "Space" => 0x20,
        "Enter" => 0x0d,
        "Tab" => 0x09,
        "Backspace" => 0x08,
        "Delete" => 0x2e,
        "Insert" => 0x2d,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "Minus" => 0xbd,
        "Equal" => 0xbb,
        "Comma" => 0xbc,
        "Period" => 0xbe,
        "Semicolon" => 0xba,
        "Slash" => 0xbf,
        "Backquote" => 0xc0,
        "BracketLeft" => 0xdb,
        "Backslash" => 0xdc,
        "BracketRight" => 0xdd,
        "Quote" => 0xde,
        _ => return None,
    })
}

unsafe fn create_window() -> Option<HWND> {
    let instance = GetModuleHandleW(None).ok()?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance.into(),
        lpszClassName: CLASS,
        ..Default::default()
    };
    RegisterClassW(&class);
    // A hidden top-level window, not a message-only one: only these hear that Explorer restarted.
    CreateWindowExW(
        WINDOW_EX_STYLE(0),
        CLASS,
        w!("Stentor"),
        WS_OVERLAPPED,
        0,
        0,
        0,
        0,
        None,
        None,
        Some(instance.into()),
        None,
    )
    .ok()
}

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY_MESSAGE,
        hIcon: HICON(ICON.get().copied().unwrap_or(0) as _),
        ..Default::default()
    };
    for (slot, c) in data.szTip.iter_mut().zip("Stentor".encode_utf16()) {
        *slot = c;
    }
    data
}

unsafe fn add_tray(hwnd: HWND) {
    let mut data = tray_data(hwnd);
    let _ = Shell_NotifyIconW(NIM_ADD, &data);
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
}

/// An icon from RGBA pixels.
unsafe fn make_icon(rgba: &[u8], side: u32) -> Option<HICON> {
    if rgba.len() != (side * side * 4) as usize {
        return None;
    }
    let bgra: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|[r, g, b, a]| [*b, *g, *r, *a]).collect();
    let color: HBITMAP = CreateBitmap(side as i32, side as i32, 1, 32, Some(bgra.as_ptr().cast()));
    let mask_bits = vec![0u8; (side * side / 8) as usize];
    let mask: HBITMAP = CreateBitmap(side as i32, side as i32, 1, 1, Some(mask_bits.as_ptr().cast()));
    let info = ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() };
    let icon = CreateIconIndirect(&info).ok();
    let _ = DeleteObject(color.into());
    let _ = DeleteObject(mask.into());
    icon
}

fn send(event: ShellEvent) {
    if let Some(tell) = EVENTS.get() {
        tell(event);
    }
}

/// The Windows menu of the tray icon: Open, Settings, Quit.
unsafe fn menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Open"));
    let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, w!("Settings"));
    let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit"));
    let mut at = POINT::default();
    let _ = GetCursorPos(&mut at);
    // Without this the menu stays open when the user clicks elsewhere.
    let _ = SetForegroundWindow(hwnd);
    let chosen =
        TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.x, at.y, None, hwnd, None);
    let _ = DestroyMenu(menu);
    match chosen.0 as usize {
        MENU_OPEN => send(ShellEvent::Show),
        MENU_SETTINGS => send(ShellEvent::Settings),
        MENU_QUIT => send(ShellEvent::Quit),
        _ => {}
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
    let restarted = *TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
    match message {
        TRAY_MESSAGE => {
            // Version 4: the mouse message is in the low word.
            match lparam.0 as u32 & 0xffff {
                WM_LBUTTONUP => send(ShellEvent::Show),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            send(ShellEvent::Hotkey);
            LRESULT(0)
        }
        SHOW_MESSAGE => {
            send(ShellEvent::Show);
            LRESULT(0)
        }
        HOTKEY_MESSAGE => {
            let request = &mut *(lparam.0 as *mut HotkeyRequest);
            // The old one first: Windows refuses a combination this window already holds.
            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
            request.done = RegisterHotKey(Some(hwnd), HOTKEY_ID, request.modifiers, request.key).is_ok();
            LRESULT(0)
        }
        _ if message == restarted && restarted != 0 => {
            add_tray(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_read_as_the_core_writes_them() {
        assert_eq!(parse_hotkey("Ctrl+J"), Some((MOD_NOREPEAT | MOD_CONTROL, 'J' as u32)));
        assert_eq!(
            parse_hotkey("Ctrl+Alt+Shift+1"),
            Some((MOD_NOREPEAT | MOD_CONTROL | MOD_ALT | MOD_SHIFT, '1' as u32))
        );
        assert_eq!(parse_hotkey("Super+Up"), Some((MOD_NOREPEAT | MOD_WIN, 0x26)));
        assert_eq!(parse_hotkey("F9"), Some((MOD_NOREPEAT, 0x78)));
        assert_eq!(parse_hotkey("Ctrl+Numpad5"), Some((MOD_NOREPEAT | MOD_CONTROL, 0x65)));
        assert_eq!(parse_hotkey("Ctrl+Fn"), None);
        assert_eq!(parse_hotkey("Hyper+J"), None);
    }

    #[test]
    fn win_is_written_for_people() {
        assert_eq!(label("Ctrl+Super+J"), "Ctrl+Win+J");
    }
}
