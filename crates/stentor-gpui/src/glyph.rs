//! Pixel glyphs drawn by code, and text measuring.

use gpui_kit::{canvas, fill, font, point, px, size, Bounds, Hsla, IntoElement, Styled, TextRun, Window};

/// What a closed `select` of the web window added to the width of its longest entry.
pub const SELECT_EXTRA: f32 = 0.;

/// A pixel picture of `cells` × `cells` grid cells (`#` is filled) shown `side` pixels square, each screen
/// pixel filled when its centre falls on a filled cell, like SVG `shape-rendering: crispEdges`.
pub fn glyph(
    grid: &'static [&'static str],
    cells: f32,
    side: f32,
    color: impl Into<Hsla>,
) -> impl IntoElement + Styled {
    let color = color.into();
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<gpui_kit::Pixels>, (), window: &mut Window, _| {
            let n = side.round() as i32;
            for y in 0..n {
                let row = grid[((y as f32 + 0.5) * cells / side) as usize].as_bytes();
                let mut x = 0;
                while x < n {
                    let on = |x: i32| row[((x as f32 + 0.5) * cells / side) as usize] == b'#';
                    if !on(x) {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    while x < n && on(x) {
                        x += 1;
                    }
                    let origin = bounds.origin + point(px(start as f32), px(y as f32));
                    window.paint_quad(fill(Bounds::new(origin, size(px((x - start) as f32), px(1.))), color));
                }
            }
        },
    )
    .w(px(side))
    .h(px(side))
}

/// Width of a line of Silkscreen.
pub fn width(window: &mut Window, line: &str, font_size: f32) -> f32 {
    let run = TextRun {
        len: line.len(),
        font: font("Silkscreen"),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().shape_line(line.to_owned().into(), px(font_size), &[run], None).width)
}
