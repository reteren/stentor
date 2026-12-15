//! The iron under everything: the plate, blood, and the frame's edges and corners (`.win > i` of the web window).

use gpui_kit::{px, relative, AnyElement, IntoElement, Pixels, Size, Styled};

use crate::art::{art, Art};

/// Blood on the iron: stain, its place, its size. Under the panels.
enum Place {
    /// right, top
    RightTop(f32, f32),
    /// right, top as a part of the height
    RightPart(f32, f32),
    /// left, top as `100% - n`
    LeftFromBottom(f32, f32),
    /// left as a part of the width, bottom
    PartBottom(f32, f32),
    /// left, bottom
    LeftBottom(f32, f32),
}

const STAINS: [(&str, Place, f32, f32); 5] = [
    ("blood-1", Place::RightTop(22., 90.), 112., 178.),
    ("blood-3", Place::RightPart(30., 0.46), 96., 152.),
    ("blood-2", Place::LeftFromBottom(210., 410.), 80., 128.),
    ("blood-4", Place::PartBottom(0.46, 20.), 60., 96.),
    ("blood-5", Place::LeftBottom(24., 120.), 128., 204.),
];

fn tile(name: &'static str, w: i32, h: i32, repeat: (bool, bool)) -> Art {
    Art::Tile { name, tile: (w, h), at: (0, 0), repeat }
}

pub fn backdrop(window: Size<Pixels>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    out.push(
        art(tile("plate-iron", 256, 256, (true, true)))
            .absolute()
            .top(px(40.))
            .left(px(40.))
            .right(px(40.))
            .bottom(px(40.))
            .into_any_element(),
    );
    for (name, place, w, h) in STAINS {
        let stain = art(Art::Stretch(name)).absolute().w(px(w)).h(px(h));
        let stain = match place {
            Place::RightTop(r, t) => stain.right(px(r)).top(px(t)),
            Place::RightPart(r, t) => stain.right(px(r)).top(relative(t)),
            Place::LeftFromBottom(l, b) => stain.left(px(l)).top(window.height - px(b)),
            Place::PartBottom(l, b) => stain.left(relative(l)).bottom(px(b)),
            Place::LeftBottom(l, b) => stain.left(px(l)).bottom(px(b)),
        };
        out.push(stain.into_any_element());
    }
    let edge_h = |name, top: bool| {
        let e = art(tile(name, 256, 40, (true, false))).absolute().left(px(128.)).right(px(128.)).h(px(40.));
        if top { e.top(px(0.)) } else { e.bottom(px(0.)) }.into_any_element()
    };
    let edge_v = |name, left: bool| {
        let e = art(tile(name, 40, 256, (false, true))).absolute().top(px(128.)).bottom(px(128.)).w(px(40.));
        if left { e.left(px(0.)) } else { e.right(px(0.)) }.into_any_element()
    };
    out.push(edge_h("frame-edge-top", true));
    out.push(edge_h("frame-edge-bottom", false));
    out.push(edge_v("frame-edge-left", true));
    out.push(edge_v("frame-edge-right", false));
    for (name, left, top) in [
        ("frame-corner-tl", true, true),
        ("frame-corner-tr", false, true),
        ("frame-corner-bl", true, false),
        ("frame-corner-br", false, false),
    ] {
        let c = art(Art::Stretch(name)).absolute().w(px(128.)).h(px(128.));
        let c = if left { c.left(px(0.)) } else { c.right(px(0.)) };
        let c = if top { c.top(px(0.)) } else { c.bottom(px(0.)) };
        out.push(c.into_any_element());
    }
    out
}
