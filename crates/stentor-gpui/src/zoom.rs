//! The size of everything in the window (`stentor_core::zoom`).
//!
//! GPUI takes its scale from the DPI that `WM_DPICHANGED` brings, and lays out, draws text and pictures
//! and reads the hand at that scale. So the window is told a DPI of its screen's times the size: the
//! whole window grows or shrinks as one, and nothing inside has to know. Windows itself still sends
//! the true DPI when the window moves to another screen; it is turned into the sized one on the way.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use stentor_core::zoom;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GetClientRect, GetWindowRect, PostMessageW, SetWindowLongPtrW, GWLP_WNDPROC, WM_APP,
    WM_DPICHANGED, WM_NCDESTROY, WNDPROC,
};

/// Asks the window to take the size now.
const WM_ZOOM: u32 = WM_APP + 0x5a;

/// The user's size in percent, 0 when it fits the screen.
static CHOSEN: AtomicU32 = AtomicU32::new(0);
/// The DPI GPUI was told last, 0 before the window has one.
static TOLD: AtomicU32 = AtomicU32::new(0);
/// GPUI's own window procedure.
static GPUI_PROC: AtomicIsize = AtomicIsize::new(0);
/// The window is shown once it has its size.
static SHOW: AtomicBool = AtomicBool::new(false);
/// The window has not had its size yet: it gets the drawn one, whatever Windows made of it.
static FIRST: AtomicBool = AtomicBool::new(false);

/// The mixer was hidden: a window waiting for its size is not shown after all.
pub fn keep_hidden() {
    SHOW.store(false, Ordering::Relaxed);
}

/// The user's size from the settings: `None` fits the window to the screen.
pub fn choose(chosen: Option<u16>) {
    CHOSEN.store(chosen.map_or(0, u32::from), Ordering::Relaxed);
}

/// The size in use in percent, as the window was last told it; 100 before it was.
pub fn percent(hwnd: Option<HWND>) -> u16 {
    let told = TOLD.load(Ordering::Relaxed);
    match hwnd {
        Some(hwnd) if told > 0 => {
            let screen = unsafe { GetDpiForWindow(hwnd) };
            if screen == 0 {
                100
            } else {
                ((told * 100) as f32 / screen as f32).round() as u16
            }
        }
        _ => 100,
    }
}

/// What the size would be if the user left it to the screen, for the window on `hwnd`.
pub fn fit(hwnd: HWND) -> u16 {
    let screen = unsafe { GetDpiForWindow(hwnd) }.max(1);
    let scale = screen as f32 / 96.;
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return 100;
    }
    let work = info.rcWork;
    zoom::fit((work.right - work.left) as f32 / scale, (work.bottom - work.top) as f32 / scale)
}

/// The DPI the window on a screen of `screen` DPI should be drawn at.
fn wanted(hwnd: HWND, screen: u32) -> u32 {
    let chosen = match CHOSEN.load(Ordering::Relaxed) {
        0 => None,
        p => Some(p as u16),
    };
    zoom::dpi(screen, zoom::effective(chosen, fit(hwnd)))
}

/// Takes the window over, right after GPUI made it: from here on it is drawn at the chosen size. The
/// window is shown once it has the size, if `show`.
pub fn follow(hwnd: HWND, show: bool) {
    TOLD.store(unsafe { GetDpiForWindow(hwnd) }, Ordering::Relaxed);
    let old = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, sized as *const () as isize) };
    GPUI_PROC.store(old, Ordering::Relaxed);
    SHOW.store(show, Ordering::Relaxed);
    FIRST.store(true, Ordering::Relaxed);
    let _ = unsafe { PostMessageW(Some(hwnd), WM_ZOOM, WPARAM(0), LPARAM(0)) };
}

/// Gives a followed window the chosen size if it has another. Later, from the message loop: GPUI is
/// busy drawing now.
pub fn refresh(hwnd: HWND) {
    let told = TOLD.load(Ordering::Relaxed);
    if told > 0 && wanted(hwnd, unsafe { GetDpiForWindow(hwnd) }) != told {
        let _ = unsafe { PostMessageW(Some(hwnd), WM_ZOOM, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn sized(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let gpui: WNDPROC = unsafe { std::mem::transmute(GPUI_PROC.load(Ordering::Relaxed)) };
    match message {
        WM_ZOOM => {
            resize(hwnd, gpui);
            if SHOW.swap(false, Ordering::Relaxed) {
                crate::app::present(hwnd);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // Another screen: Windows offers a place of the same size in its pixels.
            let screen = u32::from(wparam.0 as u16);
            let dpi = wanted(hwnd, screen);
            let told = TOLD.swap(dpi, Ordering::Relaxed).max(1);
            let offered = unsafe { *(lparam.0 as *const RECT) };
            let rect = scaled(hwnd, offered, client_at(hwnd, dpi as f32 / told as f32), false);
            let wparam = WPARAM((dpi | dpi << 16) as usize);
            unsafe { CallWindowProcW(gpui, hwnd, message, wparam, LPARAM(&raw const rect as isize)) }
        }
        WM_NCDESTROY => {
            unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, GPUI_PROC.load(Ordering::Relaxed)) };
            TOLD.store(0, Ordering::Relaxed);
            unsafe { CallWindowProcW(gpui, hwnd, message, wparam, lparam) }
        }
        _ => unsafe { CallWindowProcW(gpui, hwnd, message, wparam, lparam) },
    }
}

/// Tells GPUI the chosen size as a new DPI, with the window grown or shrunk about its centre.
fn resize(hwnd: HWND, gpui: WNDPROC) {
    let screen = unsafe { GetDpiForWindow(hwnd) };
    let dpi = wanted(hwnd, screen);
    let told = TOLD.load(Ordering::Relaxed).max(1);
    // The window Windows made can be cut to the screen: the first size comes from the drawn one.
    let first = FIRST.swap(false, Ordering::Relaxed);
    if dpi == told && !first {
        return;
    }
    let mut window = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut window) }.is_err() {
        return;
    }
    let client = if first {
        let k = dpi as f32 / 96.;
        ((zoom::DESIGN.0 * k).round() as i32, (zoom::DESIGN.1 * k).round() as i32)
    } else {
        client_at(hwnd, dpi as f32 / told as f32)
    };
    let rect = scaled(hwnd, window, client, true);
    TOLD.store(dpi, Ordering::Relaxed);
    let wparam = WPARAM((dpi | dpi << 16) as usize);
    unsafe { CallWindowProcW(gpui, hwnd, WM_DPICHANGED, wparam, LPARAM(&raw const rect as isize)) };
}

/// What the window shows now, `k` times as large, in screen pixels.
fn client_at(hwnd: HWND, k: f32) -> (i32, i32) {
    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    ((client.right as f32 * k).round() as i32, (client.bottom as f32 * k).round() as i32)
}

/// The window showing `inner` screen pixels; the resize border around stays as it is. If `centred`,
/// about the centre of `window` and kept on the screen's work area; else from the top left corner of
/// `window`, where Windows put it.
fn scaled(hwnd: HWND, window: RECT, inner: (i32, i32), centred: bool) -> RECT {
    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let mut now = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut now) };
    let border_w = (now.right - now.left - client.right).max(0);
    let border_h = (now.bottom - now.top - client.bottom).max(0);
    let (outer_w, outer_h) = (window.right - window.left, window.bottom - window.top);
    let (w, h) = (inner.0 + border_w, inner.1 + border_h);
    if !centred {
        return RECT { left: window.left, top: window.top, right: window.left + w, bottom: window.top + h };
    }
    let (mut left, mut top) = (window.left + (outer_w - w) / 2, window.top + (outer_h - h) / 2);
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        let work = info.rcWork;
        left = left.min(work.right - w).max(work.left);
        top = top.min(work.bottom - h).max(work.top);
    }
    RECT { left, top, right: left + w, bottom: top + h }
}
