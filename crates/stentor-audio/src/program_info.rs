use std::path::Path;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::UI::Shell::SHDefExtractIconW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Size of the icons from [`program_icon`], in pixels.
pub const ICON_SIZE: usize = 48;

/// What people call the program: the description in its exe, or the file name.
pub fn program_name(exe: &Path) -> String {
    description(exe)
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| exe.file_stem().unwrap_or_default().to_string_lossy().into_owned())
}

fn description(exe: &Path) -> Option<String> {
    let path = HSTRING::from(exe);
    // SAFETY: the buffer has the size Windows asked for and outlives every
    // pointer into it; the lengths come from Windows.
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |name: PCWSTR| {
            let (mut value, mut len) = (std::ptr::null_mut(), 0u32);
            (VerQueryValueW(data.as_ptr().cast(), name, &mut value, &mut len).as_bool() && len > 0)
                .then_some((value, len))
        };
        let (language, len) = query(w!("\\VarFileInfo\\Translation"))?;
        if len < 4 {
            return None;
        }
        let language = language.cast::<[u16; 2]>().read_unaligned();
        let name = HSTRING::from(format!(
            "\\StringFileInfo\\{:04x}{:04x}\\FileDescription",
            language[0], language[1]
        ));
        let (text, len) = query(PCWSTR(name.as_ptr()))?;
        let text = std::slice::from_raw_parts(text.cast::<u16>(), len as usize);
        Some(String::from_utf16_lossy(text).trim_end_matches('\0').to_owned())
    }
}

/// The icon of the exe as RGBA, [`ICON_SIZE`] pixels square.
pub fn program_icon(exe: &Path) -> Option<Vec<u8>> {
    let mut icon = HICON::default();
    // SAFETY: the icon is destroyed below.
    unsafe {
        let found = SHDefExtractIconW(&HSTRING::from(exe), 0, 0, Some(&mut icon), None, ICON_SIZE as u32);
        if found.is_err() || icon.is_invalid() {
            return None;
        }
        let pixels = icon_pixels(icon);
        let _ = DestroyIcon(icon);
        pixels
    }
}

/// # Safety
/// `icon` must be a valid icon.
unsafe fn icon_pixels(icon: HICON) -> Option<Vec<u8>> {
    let mut info = ICONINFO::default();
    GetIconInfo(icon, &mut info).ok()?;
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON_SIZE as i32,
            // Negative: the first row is the top one.
            biHeight: -(ICON_SIZE as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; ICON_SIZE * ICON_SIZE * 4];
    let screen = GetDC(None);
    let rows = GetDIBits(
        screen,
        info.hbmColor,
        0,
        ICON_SIZE as u32,
        Some(pixels.as_mut_ptr().cast()),
        &mut header,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, screen);
    let _ = DeleteObject(info.hbmColor.into());
    let _ = DeleteObject(info.hbmMask.into());
    if rows != ICON_SIZE as i32 {
        return None;
    }
    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    for p in pixels.as_chunks_mut::<4>().0.iter_mut() {
        p.swap(0, 2);
        if !has_alpha {
            p[3] = 255;
        }
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPLORER: &str = r"C:\Windows\explorer.exe";

    #[test]
    fn name_comes_from_the_description_or_the_file() {
        assert!(!program_name(Path::new(EXPLORER)).is_empty());
        assert_ne!(program_name(Path::new(EXPLORER)), "explorer");
        assert_eq!(program_name(Path::new(r"C:\nowhere\My Player.exe")), "My Player");
    }

    #[test]
    fn icon_has_visible_pixels() {
        let icon = program_icon(Path::new(EXPLORER)).unwrap();
        assert_eq!(icon.len(), ICON_SIZE * ICON_SIZE * 4);
        assert!(icon.as_chunks::<4>().0.iter().any(|p| p[3] > 200));
        assert!(program_icon(Path::new(r"C:\nowhere\x.exe")).is_none());
    }
}
