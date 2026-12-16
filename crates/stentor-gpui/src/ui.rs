//! Small pieces every part of the window is made of, after the web window's CSS.

use gpui_kit::{div, px, Div, Hsla, IntoElement, ParentElement, Rgba, SharedString, Styled};

use crate::art::{art, Art};
use crate::raster::Repeat;
use crate::skin::{Insets, PIXEL};

/// The hand pressed here works the controls and does not move the window, as `data-tauri-drag-region="false"`
/// did in the web window. Everywhere else the window follows the hand: the window's root is a drag area, and
/// this covers it, so Windows is not told it is the title bar here.
pub trait KeepHand: gpui_kit::InteractiveElement + Sized {
    fn keep_hand(self) -> Self {
        self.occlude()
    }
}

impl<E: gpui_kit::InteractiveElement> KeepHand for E {}

/// Padding of a box, CSS order: top, right, bottom, left.
#[derive(Clone, Copy, Default)]
pub struct Pad(pub f32, pub f32, pub f32, pub f32);

impl Pad {
    pub const NONE: Self = Self(0., 0., 0., 0.);

    /// CSS `padding: <a> <b>`.
    pub const fn sym(vertical: f32, horizontal: f32) -> Self {
        Self(vertical, horizontal, vertical, horizontal)
    }
}

/// The insets of a 9-slice as the slices file has them, without reading the skin: they never change.
pub fn insets(name: &str) -> Insets {
    let (left, top, right, bottom) = match name {
        "strip" => (8, 14, 8, 7),
        "fader-slot" => (4, 4, 4, 4),
        "meter-slot" | "eq-slot" => (2, 3, 2, 3),
        "lcd-bezel" => (4, 3, 4, 3),
        "button" | "button-hover" | "button-pressed" | "button-lit" => (5, 4, 5, 4),
        "fx-bay" => (11, 11, 11, 11),
        "eq-graph-bezel" => (7, 6, 7, 6),
        "settings-frame" => (14, 14, 14, 14),
        _ => (0, 0, 0, 0),
    };
    Insets { top, right, bottom, left }
}

/// A box with `style={nine(name, sliced)}`: the bitmap's border takes room like a CSS border, and `pad`
/// is the CSS padding inside it.
pub fn framed(name: &'static str, sliced: &'static str, pad: Pad) -> Div {
    let i = insets(sliced);
    div()
        .relative()
        .pt(px(i.top as f32 * PIXEL + pad.0))
        .pr(px(i.right as f32 * PIXEL + pad.1))
        .pb(px(i.bottom as f32 * PIXEL + pad.2))
        .pl(px(i.left as f32 * PIXEL + pad.3))
        .child(art(Art::Nine(name, sliced, Repeat::Round)).absolute().top_0().left_0().size_full())
}

/// [`framed`] with a background color under the bitmap, inside its border (CSS `background-clip: padding-box`).
pub fn framed_on(name: &'static str, sliced: &'static str, pad: Pad, background: impl Into<Hsla>) -> Div {
    let i = insets(sliced);
    div()
        .relative()
        .pt(px(i.top as f32 * PIXEL + pad.0))
        .pr(px(i.right as f32 * PIXEL + pad.1))
        .pb(px(i.bottom as f32 * PIXEL + pad.2))
        .pl(px(i.left as f32 * PIXEL + pad.3))
        .child(
            div()
                .absolute()
                .top(px(i.top as f32 * PIXEL))
                .left(px(i.left as f32 * PIXEL))
                .right(px(i.right as f32 * PIXEL))
                .bottom(px(i.bottom as f32 * PIXEL))
                .bg(background.into()),
        )
        .child(art(Art::Nine(name, sliced, Repeat::Round)).absolute().top_0().left_0().size_full())
}

/// Text in the skin's pixel font. `line` is the CSS line height.
pub fn text(content: impl Into<SharedString>, size: f32, line: f32, color: impl Into<Hsla>) -> Div {
    div()
        .font_family("Silkscreen")
        .text_size(px(size))
        .line_height(px(line))
        .text_color(color)
        .whitespace_nowrap()
        .flex()
        .child(crate::label::label(content))
}

/// Text centred on the left edge of its box: CSS `translate: -50% 0`.
pub fn text_centred(content: impl Into<SharedString>, size: f32, line: f32, color: impl Into<Hsla>) -> Div {
    div()
        .font_family("Silkscreen")
        .text_size(px(size))
        .line_height(px(line))
        .text_color(color)
        .whitespace_nowrap()
        .w_0()
        .flex()
        .child(crate::label::label_centred(content))
}

pub fn rgba(hex: u32) -> Rgba {
    gpui_kit::rgb(hex)
}

/// An element as it is, for lists of children of different types.
pub fn any(element: impl IntoElement) -> gpui_kit::AnyElement {
    element.into_any_element()
}

/// `Math.round` of JavaScript: halves go up.
pub fn js_round(v: f32) -> f32 {
    (v + 0.5).floor()
}
