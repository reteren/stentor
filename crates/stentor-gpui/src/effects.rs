//! Balance, pitch and the equalizer of the selected program, after `Knob.svelte`, `Equalizer.svelte` and
//! `EqBand.svelte`.

use gpui_kit::{
    canvas, div, point, prelude::FluentBuilder, px, size, Bounds, Context, Hsla, IntoElement, ParentElement,
    Pixels, Rgba, Styled, Window,
};
use stentor_core::Effects;

use crate::art::{art, paint_art, Art};
use crate::channel::skin_button;
use crate::raster::Part;
use crate::skin::Skin;
use crate::ui::{framed, framed_on, js_round, rgba, text, text_centred, Pad};
use crate::view::Stentor;

pub fn effects(this: &Stentor, skin: &Skin, cx: &mut Context<Stentor>) -> impl IntoElement {
    let fx = this.effects();
    let name = this.selected().map_or_else(|| "NO PROGRAM".to_owned(), |p| p.name.to_uppercase());
    let curve = this.backend.eq_curve(&Effects { on: true, ..fx }, W as usize);
    let _ = cx;
    div()
        .relative()
        .flex_none()
        .flex()
        .gap(px(10.))
        .mt(px(10.))
        .child(
            framed("fx-bay", "fx-bay", Pad(4., 4., 4., 4.))
                .flex()
                .gap(px(10.))
                .child(knob(
                    "BALANCE",
                    fx.balance,
                    (-1., 1.),
                    ("L", "R"),
                    balance_text(fx.balance),
                    80.,
                    skin,
                ))
                .child(knob("PITCH", fx.pitch, (-12., 12.), ("-12", "+12"), pitch_text(fx.pitch), 80., skin)),
        )
        .child(framed("fx-bay", "fx-bay", Pad::sym(0., 6.)).flex_1().child(equalizer(name, &fx, curve, skin)))
}

pub fn balance_text(v: f32) -> String {
    if v == 0. {
        "C".into()
    } else {
        format!("{}{}", if v < 0. { "L" } else { "R" }, (v.abs() * 100.).round())
    }
}

pub fn pitch_text(v: f32) -> String {
    if v > 0. {
        format!("+{v}")
    } else {
        format!("{v}")
    }
}

/// A knob: its label, the dial (a ring and one of 64 rendered frames), and the scale's ends with the value.
/// `side` is in skin pixels. Small ones fit the settings and show only the value.
pub fn knob(
    label: &'static str,
    value: f32,
    range: (f32, f32),
    ends: (&'static str, &'static str),
    shown: String,
    side: f32,
    skin: &Skin,
) -> gpui_kit::Div {
    const FRAMES: u32 = 64;
    let part = (value - range.0) / (range.1 - range.0);
    let frame = (part * (FRAMES - 1) as f32).round().clamp(0., (FRAMES - 1) as f32) as u32;
    let dial = side * 2.;
    let small = side < 60.;
    let (font, line) = if small { (13., 14.) } else { (16., 16.) };
    let soft = skin.color("skin-soft");
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.))
        .child(text(label, font, line, skin.color("text")))
        .child(
            div()
                .relative()
                .w(px(dial))
                .h(px(dial))
                .child(art(Art::Stretch("knob-ring")).absolute().top_0().left_0().size_full())
                .child(
                    art(Art::Part("knob-strip", Part::new(0, frame * 60, 60, 60)))
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                ),
        )
        .child(
            div()
                .flex()
                .w(px(dial))
                .when(small, |e| e.justify_center())
                .when(!small, |e| e.justify_between())
                .items_baseline()
                .when(!small, |e| e.child(text(ends.0, 16., 16., soft)))
                .child(text(
                    shown,
                    if small { 13. } else { 16. },
                    if small { 14. } else { 16. },
                    skin.color("lcd-text"),
                ))
                .when(!small, |e| e.child(text(ends.1, 16., 16., soft))),
        )
}

/// Skin pixels of the wave area.
pub const W: u32 = 150;
pub const H: u32 = 84;
const LOW: f32 = 20.;
const HIGH: f32 = 20000.;
const RANGE: f32 = 18.;
pub const MARKS: [f32; 8] = [50., 100., 200., 500., 1000., 2000., 5000., 10000.];
pub const COLORS: [u32; 7] = [0xff4a3a, 0xffb03a, 0xe8e040, 0x60e060, 0x40c8f0, 0x8a7aff, 0xff70d0];

pub fn x_of(freq: f32) -> f32 {
    (freq / LOW).ln() / (HIGH / LOW).ln() * (W - 1) as f32
}

pub fn y_of(gain: f32) -> f32 {
    let half = (H - 1) as f32 / 2.;
    half - gain / RANGE * (half - 3.)
}

fn hz(freq: f32) -> String {
    if freq >= 1000. {
        let k = freq / 1000.;
        let text = if freq >= 10000. { format!("{k:.0}") } else { format!("{k:.1}") };
        format!("{}K", text.trim_end_matches(".0"))
    } else {
        format!("{}", freq.round())
    }
}

fn equalizer(name: String, fx: &Effects, curve: Vec<f32>, skin: &Skin) -> impl IntoElement {
    let on = fx.on;
    let graph = skin.color("graph");
    // Rows of the curve, one per column, as the web window's canvas drew them. In doubles, as JavaScript
    // counts: a gain of a hair above 0 dB lies a hair above the half row and rounds up the graph, which
    // single precision would lose.
    let row = |gain: f32| {
        let half = f64::from(H - 1) / 2.;
        let y = half - f64::from(gain) / f64::from(RANGE) * (half - 3.);
        (y.clamp(0., f64::from(H - 1)) + 0.5).floor() as i32
    };
    let rows: Vec<i32> = (0..W as usize).map(|x| row(curve.get(x).copied().unwrap_or(0.))).collect();
    let first = js_round(y_of(curve.first().copied().unwrap_or(0.))) as i32;
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    framed("lcd-bezel", "lcd-bezel", Pad::sym(0., 4.))
                        .min_w(px(120.))
                        .h(px(26.))
                        .child(text(name, 16., 14., skin.color("lcd-text"))),
                )
                .child(skin_button("ON", if on { "button-lit" } else { "button" }, on, skin))
                .child(div().flex_1())
                .child(skin_button("RESET", "button", false, skin)),
        )
        .child(
            div()
                .flex()
                .gap(px(10.))
                .items_start()
                .child(
                    framed_on("eq-graph-bezel", "eq-graph-bezel", Pad::NONE, graph).child(
                        div()
                            .relative()
                            .w(px(W as f32 * 2.))
                            .h(px(H as f32 * 2.))
                            .overflow_hidden()
                            .child(
                                art(Art::Graph { rows, first, on }).absolute().top_0().left_0().size_full(),
                            )
                            .children(fx.bands.iter().enumerate().map(|(i, band)| {
                                point_mark(
                                    i,
                                    js_round(x_of(band.freq)),
                                    js_round(y_of(band.gain)),
                                    false,
                                    graph,
                                )
                            }))
                            .children(MARKS.iter().map(|&mark| {
                                let x = js_round(x_of(mark)) * 2.;
                                text_centred(hz(mark), 8., 8., skin.color("off-text"))
                                    .absolute()
                                    .bottom(px(2.))
                                    .left(px(x))
                            })),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .children(fx.bands.iter().enumerate().map(|(i, band)| eq_band(i, band.gain))),
                ),
        )
}

/// A numbered dot on the curve, as in FL's Parametric EQ 2: a pixel ring around its number.
fn point_mark(i: usize, x: f32, y: f32, active: bool, graph: Rgba) -> impl IntoElement {
    let color = rgba(COLORS[i]);
    let (inside, number) = if active { (color, graph) } else { (graph, color) };
    div()
        .absolute()
        .left(px(x * 2. - 8.))
        .top(px(y * 2. - 8.))
        .w(px(16.))
        .h(px(16.))
        .child(crate::glyph::glyph(&RING_FILL, 8., 16., inside).absolute().top_0().left_0())
        .child(crate::glyph::glyph(&RING, 8., 16., color).absolute().top_0().left_0())
        .child(text_centred(format!("{}", i + 1), 8., 16., number).absolute().top_0().left(px(8.)))
}

const RING: [&str; 8] =
    ["..####..", ".#....#.", "#......#", "#......#", "#......#", "#......#", ".#....#.", "..####.."];
const RING_FILL: [&str; 8] =
    ["........", "..####..", ".######.", ".######.", ".######.", ".######.", "..####..", "........"];

/// One band's slider under the graph.
fn eq_band(i: usize, gain: f32) -> impl IntoElement {
    const TRACK: f32 = 60.;
    let top = js_round((RANGE - gain) / (RANGE * 2.) * TRACK) * 2.;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(
            framed("eq-slot", "eq-slot", Pad::NONE).w(px(16.)).h(px((TRACK + 8.) * 2.)).child(
                canvas(
                    |_, _, _| {},
                    move |b: Bounds<Pixels>, (), window: &mut Window, cx| {
                        // The cap is wider than the slot and ignores its border.
                        let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
                        let cap =
                            Bounds::new(point(px(x - 2.), px(y + 6. + top - 4.)), size(px(20.), px(16.)));
                        paint_art(&Art::Stretch("eq-cap"), cap, window, cx);
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            ),
        )
        .child(text(format!("{}", i + 1), 16., 16., Hsla::from(rgba(COLORS[i]))))
}
