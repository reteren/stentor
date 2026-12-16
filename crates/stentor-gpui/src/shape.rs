//! The window's shape: the frame's corners are cut off diagonally, and Windows does not show what is
//! behind a see-through GPUI window there but white. So the window itself loses those corners.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, HRGN, RGN_DIFF,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};

use crate::skin::{Skin, PIXEL};

/// The cut of one corner: how many see-through skin pixels each row has, from the window's edge, the
/// outermost row first. Read from the top-left corner's picture.
pub fn corner_cut(skin: &Skin) -> Vec<u32> {
    let corner = skin.bitmap("frame-corner-tl");
    let (w, h) = (corner.w as usize, corner.h as usize);
    let clear = |x: usize, y: usize| corner.px[y * w + x][3] == 0;
    // The see-through pixels joined to the very corner, not the holes the plate covers.
    let mut cut = vec![false; w * h];
    let mut todo = vec![(0, 0)];
    while let Some((x, y)) = todo.pop() {
        if x >= w || y >= h || cut[y * w + x] || !clear(x, y) {
            continue;
        }
        cut[y * w + x] = true;
        todo.extend([(x + 1, y), (x, y + 1)]);
        if x > 0 {
            todo.push((x - 1, y));
        }
        if y > 0 {
            todo.push((x, y - 1));
        }
    }
    (0..h).map(|y| (0..w).take_while(|&x| cut[y * w + x]).count() as u32).take_while(|&n| n > 0).collect()
}

/// Cuts the window's corners as `cut` says, with the client area at `scale` physical pixels per GPUI
/// pixel, and stops Windows 11 from rounding them and drawing its border around.
pub fn cut_corners(hwnd: HWND, cut: &[u32], scale: f32) {
    unsafe {
        let none = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const none).cast(),
            size_of_val(&none) as u32,
        );
        let color = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const color).cast(),
            size_of_val(&color) as u32,
        );

        let (mut window, mut client) = (RECT::default(), RECT::default());
        let mut origin = POINT::default();
        if GetWindowRect(hwnd, &mut window).is_err()
            || GetClientRect(hwnd, &mut client).is_err()
            || !ClientToScreen(hwnd, &mut origin).as_bool()
        {
            return;
        }
        // The region counts from the window's corner, which lies outside the client area.
        let (left, top) = (origin.x - window.left, origin.y - window.top);
        let (right, bottom) = (left + client.right, top + client.bottom);
        let region = CreateRectRgn(0, 0, window.right - window.left, window.bottom - window.top);
        let step = PIXEL * scale;
        let edge = |n: usize| (n as f32 * step).round() as i32;
        for (row, &count) in cut.iter().enumerate() {
            let (near, far) = (edge(row), edge(row + 1));
            let width = edge(count as usize);
            for (x0, x1) in [(left, left + width), (right - width, right)] {
                for (y0, y1) in [(top + near, top + far), (bottom - far, bottom - near)] {
                    remove(region, x0, y0, x1, y1);
                }
            }
        }
        // The window owns the region from here on.
        if SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}

unsafe fn remove(region: HRGN, x0: i32, y0: i32, x1: i32, y1: i32) {
    let part = CreateRectRgn(x0, y0, x1, y1);
    CombineRgn(Some(region), Some(region), Some(part), RGN_DIFF);
    let _ = DeleteObject(part.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corner_is_a_diagonal_of_twelve_steps() {
        let skin = Skin::new(stentor_core::MAIN_COLOR);
        assert_eq!(corner_cut(&skin), (1..=12).rev().collect::<Vec<u32>>());
    }
}
