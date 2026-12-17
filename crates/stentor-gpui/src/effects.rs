//! Balance, pitch and the equalizer of the selected program, after `Knob.svelte`, `Equalizer.svelte` and
//! `EqBand.svelte`.

use crate::ui::KeepHand;
use gpui_kit::{
    canvas, div, point, prelude::FluentBuilder, px, size, Bounds, Context, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Rgba,
    ScrollEvent, StatefulInteractiveElement, Styled, Window,
};
use stentor_core::Effects;

use crate::art::{art, paint_art, Art};
use crate::channel::skin_button;
use crate::hand::{Dial, Target};
use crate::raster::Part;
use crate::skin::Skin;
use crate::ui::{any, framed, framed_on, js_round, rgba, text, text_centred, Pad};
use crate::view::Stentor;

pub fn effects(this: &Stentor, skin: &Skin, cx: &mut Context<Stentor>) -> impl IntoElement {
    let fx = this.effects();
    let name = this.selected().map_or_else(|| "NO PROGRAM".to_owned(), |p| p.name.to_uppercase());
    let curve = this.backend.eq_curve(&Effects { on: true, ..fx }, W as usize);
    div()
        .relative()
        .flex_none()
        .flex()
        .gap(px(10.))
        .mt(px(10.))
        .child(
            framed("fx-bay", "fx-bay", Pad(4., 4., 4., 4.))
                .keep_hand()
                .flex()
                .gap(px(10.))
                .child(knob(
                    "BALANCE",
                    fx.balance,
                    Scale { range: (-1., 1.), ends: ("L", "R") },
                    balance_text(fx.balance),
                    80.,
                    skin,
                    Some(dial_hand(this, Dial::Balance, cx)),
                ))
                .child(knob(
                    "PITCH",
                    fx.pitch,
                    Scale { range: (-12., 12.), ends: ("-12", "+12") },
                    pitch_text(fx.pitch),
                    80.,
                    skin,
                    Some(dial_hand(this, Dial::Pitch, cx)),
                )),
        )
        .child(
            framed("fx-bay", "fx-bay", Pad::sym(0., 6.))
                .keep_hand()
                .flex_1()
                .child(equalizer(this, name, &fx, curve, skin, cx)),
        )
}

/// The widest the name above the equalizer gets: the ON and RESET buttons stay beside it.
const MAX_NAME: f32 = 300.;

/// What a knob of the effects does with the hand.
fn dial_hand(this: &Stentor, dial: Dial, cx: &mut Context<Stentor>) -> DialHand {
    let target = Target::Dial(dial);
    let (down, wheel, keys) = (target.clone(), target.clone(), target.clone());
    let boxes = this.hand.boxes.clone();
    let focus = this.hand.focus_handle(&target);
    let on_down = cx.listener(move |this, e: &MouseDownEvent, window, cx| {
        this.take(down.clone(), e.position, window, cx)
    });
    let on_wheel = cx.listener(move |this, e: &ScrollEvent, _, cx| {
        cx.stop_propagation();
        this.step_wheel(wheel.clone(), e, cx);
    });
    let on_key = cx.listener(move |this, e: &KeyDownEvent, _, cx| {
        if this.step_key(keys.clone(), e, cx) {
            cx.stop_propagation();
        }
    });
    Box::new(move |element| {
        element
            .id(target.element_id())
            .cursor_ns_resize()
            .when_some(focus, |e, focus| e.track_focus(&focus))
            .on_mouse_down(MouseButton::Left, on_down)
            .on_scroll(on_wheel)
            .on_key_down(on_key)
            .child(remember(boxes, target.clone()))
    })
}

/// Hands an element to the hand: id, cursor, focus and listeners. Made by the caller, which knows the view.
pub type DialHand = Box<dyn FnOnce(gpui_kit::Div) -> gpui_kit::Stateful<gpui_kit::Div>>;

/// An empty box over its parent that writes down where the parent lies, for the hand.
fn remember(
    boxes: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<Target, Bounds<Pixels>>>>,
    target: Target,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, (), _, _| {
            boxes.borrow_mut().insert(target.clone(), b);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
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

/// A knob's lowest and highest values and the words at the two ends of its scale.
pub struct Scale {
    pub range: (f32, f32),
    pub ends: (&'static str, &'static str),
}

/// A knob: its label, the dial (a ring and one of 64 rendered frames), and the scale's ends with the value.
/// `side` is in skin pixels. Small ones fit the settings and show only the value.
pub fn knob(
    label: &'static str,
    value: f32,
    scale: Scale,
    shown: String,
    side: f32,
    skin: &Skin,
    hand: Option<DialHand>,
) -> gpui_kit::Div {
    const FRAMES: u32 = 64;
    let Scale { range, ends } = scale;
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
        .child({
            let face = div()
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
                );
            match hand {
                Some(hand) => any(hand(face)),
                None => any(face),
            }
        })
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

pub fn freq_of(x: f32) -> f32 {
    LOW * (HIGH / LOW).powf(x.clamp(0., (W - 1) as f32) / (W - 1) as f32)
}

pub fn gain_of(y: f32) -> f32 {
    let half = (H - 1) as f32 / 2.;
    ((half - y) / (half - 3.) * RANGE).clamp(-RANGE, RANGE)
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

fn equalizer(
    this: &Stentor,
    name: String,
    fx: &Effects,
    curve: Vec<f32>,
    skin: &Skin,
    cx: &mut Context<Stentor>,
) -> impl IntoElement {
    let on = fx.on;
    let active = this.held_point().or(this.hand.hover);
    let boxes = this.hand.boxes.clone();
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
                    // A long name ends in dots: it must not push the equalizer past the frame.
                    framed("lcd-bezel", "lcd-bezel", Pad::sym(0., 4.))
                        .min_w(px(120.))
                        .max_w(px(MAX_NAME))
                        .h(px(26.))
                        .overflow_hidden()
                        .child(
                            text(name, 16., 14., skin.color("lcd-text"))
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis(),
                        ),
                )
                .child(
                    skin_button("ON", if on { "button-lit" } else { "button" }, on, skin)
                        .id("eq-on")
                        .active(|s| s.top(px(2.)))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.change_effects(|fx| fx.on = !fx.on, cx))),
                )
                .child(div().flex_1())
                .child(
                    skin_button("RESET", "button", false, skin)
                        .id("eq-reset")
                        .active(|s| s.top(px(2.)))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_effects(|fx| fx.bands = Effects::default().bands, cx)
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(10.))
                .items_start()
                .child(
                    framed_on("eq-graph-bezel", "eq-graph-bezel", Pad::NONE, graph).child(
                        div()
                            .id("graph")
                            .relative()
                            .w(px(W as f32 * 2.))
                            .h(px(H as f32 * 2.))
                            .overflow_hidden()
                            .map(|g| if active.is_some() { g.cursor_move() } else { g.cursor_crosshair() })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                                    if e.click_count == 2 {
                                        this.flatten(Target::Graph, e.position, cx);
                                    } else {
                                        this.take(Target::Graph, e.position, window, cx);
                                    }
                                }),
                            )
                            .on_mouse_move(
                                cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                                    this.graph_hover(e.position, cx)
                                }),
                            )
                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                if !hovered {
                                    this.graph_leave(cx);
                                }
                            }))
                            .child(
                                art(Art::Graph { rows, first, on }).absolute().top_0().left_0().size_full(),
                            )
                            .child(remember(boxes, Target::Graph))
                            .children(fx.bands.iter().enumerate().map(|(i, band)| {
                                point_mark(
                                    i,
                                    js_round(x_of(band.freq)),
                                    js_round(y_of(band.gain)),
                                    active == Some(i),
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
                    div().flex().gap(px(6.)).children(
                        fx.bands.iter().enumerate().map(|(i, band)| eq_band(this, i, band.gain, cx)),
                    ),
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
fn eq_band(this: &Stentor, i: usize, gain: f32, cx: &mut Context<Stentor>) -> impl IntoElement {
    const TRACK: f32 = 60.;
    let top = js_round((RANGE - gain) / (RANGE * 2.) * TRACK) * 2.;
    let target = Target::Band(i);
    let (down, wheel, keys) = (target.clone(), target.clone(), target.clone());
    let boxes = this.hand.boxes.clone();
    let inside = target.clone();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(
            framed("eq-slot", "eq-slot", Pad::NONE)
                .id(target.element_id())
                .w(px(16.))
                .h(px((TRACK + 8.) * 2.))
                .cursor_ns_resize()
                .when_some(this.hand.focus_handle(&target), |e, focus| e.track_focus(&focus))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        if e.click_count == 2 {
                            this.flatten(down.clone(), e.position, cx);
                        } else {
                            this.take(down.clone(), e.position, window, cx);
                        }
                    }),
                )
                .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
                    cx.stop_propagation();
                    this.step_wheel(wheel.clone(), e, cx);
                }))
                .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                    if this.step_key(keys.clone(), e, cx) {
                        cx.stop_propagation();
                    }
                }))
                .child(
                    canvas(
                        |_, _, _| {},
                        move |b: Bounds<Pixels>, (), window: &mut Window, cx| {
                            // The slot's inside, 6 px of border off the top and the bottom, as `clientHeight`.
                            let inner = Bounds::new(
                                point(b.origin.x, b.origin.y + px(6.)),
                                size(b.size.width, b.size.height - px(12.)),
                            );
                            boxes.borrow_mut().insert(inside.clone(), inner);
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
