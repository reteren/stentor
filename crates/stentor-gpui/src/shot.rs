//! A picture of Stentor's own window, to compare it with the web window pixel by pixel (debug builds).
//! It asks Windows for this one window's content, never for the screen.

use std::path::Path;

use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

/// `PW_CLIENTONLY | PW_RENDERFULLCONTENT`: the client area, as DirectComposition drew it.
const FLAGS: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(1 | 2);

pub fn hwnd(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as _)),
        _ => None,
    }
}

/// Saves the window's client area as a PNG.
pub fn save(window: &Window, path: &Path) -> Result<(u32, u32), String> {
    let hwnd = hwnd(window).ok_or("no Win32 window")?;
    // SAFETY: plain GDI calls on our own window; every object made here is released before returning.
    unsafe {
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client).map_err(|e| e.to_string())?;
        let (w, h) = (client.right - client.left, client.bottom - client.top);
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        let printed = PrintWindow(hwnd, memory, FLAGS).as_bool();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let rows =
            GetDIBits(memory, bitmap, 0, h as u32, Some(bgra.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if !printed || rows == 0 {
            return Err("Windows gave no picture of the window".into());
        }
        for p in bgra.as_chunks_mut::<4>().0.iter_mut() {
            p.swap(0, 2);
            p[3] = 255;
        }
        let image = image::RgbaImage::from_raw(w as u32, h as u32, bgra).ok_or("bad size")?;
        image.save(path).map_err(|e| e.to_string())?;
        Ok((w as u32, h as u32))
    }
}
