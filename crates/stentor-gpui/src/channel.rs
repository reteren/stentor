//! The channels in their well, after `SkinChannel.svelte`.

use gpui_kit::{
    canvas, div, fill, point, prelude::FluentBuilder, px, size, Bounds, Context, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Rgba, ScrollEvent,
    StatefulInteractiveElement, Styled, Window,
};
use stentor_audio::{MeterState, ProgramState};

use crate::art::{art, paint_art, Art, GLOW};
use crate::hand::Target;
use crate::skin::Skin;
use crate::ui::{framed, rgba, text, Pad};
use crate::view::Stentor;

/// The strip, its gap, and the room the box keeps around them for the selected strip's glow.
const STRIP: f32 = 120.;
const GAP: f32 = 6.;
const SIDE: f32 = 6.;
/// The steel-pipe scroll bar under the channels.
pub const BAR: f32 = 14.;

pub fn channels(this: &Stentor, skin: &Skin, cx: &mut Context<Stentor>) -> impl IntoElement {
    let mixer = &this.model.mixer;
    let programs = &mixer.programs;
    let selected = this.selected().map(|p| p.id.clone());
    let empty = if mixer.device.is_none() {
        Some(("NO OUTPUT DEVICE.", "PLUG IN SPEAKERS OR HEADPHONES."))
    } else if programs.is_empty() {
        Some(("NOTHING IS PLAYING HERE.", "A PROGRAM SHOWS UP WITH ITS FIRST SOUND."))
    } else {
        None
    };
    let row = div()
        .id("channels")
        .flex_1()
        .min_h_0()
        .flex()
        .gap(px(GAP))
        .pt(px(22.))
        .px(px(SIDE))
        .pb(px(4.))
        .overflow_x_scroll()
        .track_scroll(&this.channels)
        .when(this.hand.panning(), |row| row.cursor_grabbing())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, e: &MouseDownEvent, _, _| this.pan_down(e.position)),
        )
        .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.channels_wheel(e, cx)))
        .when_some(empty, |row, (first, second)| {
            row.child(
                div()
                    .my_auto()
                    .px(px(20.))
                    .child(text(first, 16., 24., skin.color("skin-soft")))
                    .child(text(second, 16., 24., skin.color("skin-soft"))),
            )
        })
        .children(programs.iter().map(|p| {
            let meter = this.model.meters.get(&p.id);
            strip(this, p, meter, selected.as_deref() == Some(&p.id), skin, cx)
        }));
    let content = programs.len() as f32 * (STRIP + GAP) - GAP + 2. * SIDE;
    let handle = this.channels.clone();
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .mt(px(-4.))
        .mx(px(-SIDE))
        .child(row)
        .child(scrollbar(handle, content, skin, cx))
}

/// The bar over the channels' visible width.
fn channels_bar(handle: &gpui_kit::ScrollHandle, content: f32) -> (stentor_core::ScrollBar, f32) {
    let bounds = handle.bounds();
    let bar = stentor_core::ScrollBar {
        view: f32::from(bounds.size.width),
        content,
        scrolled: -f32::from(handle.offset().x),
        min: BAR,
    };
    (bar, f32::from(bounds.origin.x))
}

/// The horizontal scroll bar, drawn as the web window's CSS drew it: a length of steel pipe with a ribbed
/// sleeve in a recessed track. It takes room only while the channels do not fit. The thumb drags, a press
/// on the track pages, the wheel over it scrolls.
fn scrollbar(
    handle: gpui_kit::ScrollHandle,
    content: f32,
    skin: &Skin,
    cx: &mut Context<Stentor>,
) -> impl IntoElement {
    let track = skin.color("track");
    let dark = skin.color("track-dark");
    let light = skin.color("track-light");
    let pressed = handle.clone();
    let paint = canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let width = f32::from(bounds.size.width);
            if content <= width + 0.5 {
                return;
            }
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let rect = |window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: Hsla| {
                window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(w), px(h))), color));
            };
            // Track with inset shadows: dark at the top and left, light at the bottom and right.
            rect(window, x0, y0, width, BAR, track.into());
            rect(window, x0, y0 + BAR - 2., width, 2., light.into());
            rect(window, x0 + width - 2., y0, 2., BAR, light.into());
            rect(window, x0, y0, width, 2., dark.into());
            rect(window, x0, y0, 2., BAR, dark.into());
            // Thumb.
            let (bar, _) = channels_bar(&handle, content);
            let bar = stentor_core::ScrollBar { view: width, ..bar };
            let length = bar.length();
            let at = x0 + bar.at();
            let bands = [0x4e4a46, 0x87827d, 0xd3cfcb, 0x87827d, 0x605e59, 0x3d3a37, 0x282221];
            for (i, band) in bands.iter().enumerate() {
                let h = if i == bands.len() - 1 { BAR - 12. } else { 2. };
                rect(window, at, y0 + i as f32 * 2., length, h, rgba(*band).into());
            }
            // The ribbed sleeve, 34 px in the middle of the thumb's inside.
            let inside = (at + 2., length - 4.);
            let sleeve = inside.0 + ((inside.1 - 34.) / 2.).round();
            for k in 0..5 {
                rect(window, sleeve + 4. + k as f32 * 6., y0, 2., BAR, rgba(0x1d1615).into());
            }
            // Its 1 px inset line and the 2 px ends.
            let edge: Hsla = rgba(0x10110f).into();
            rect(window, inside.0, y0, inside.1, 1., edge);
            rect(window, inside.0, y0 + BAR - 1., inside.1, 1., edge);
            rect(window, inside.0, y0, 1., BAR, edge);
            rect(window, inside.0 + inside.1 - 1., y0, 1., BAR, edge);
            rect(window, at, y0, 2., BAR, edge);
            rect(window, at + length - 2., y0, 2., BAR, edge);
        },
    )
    .size_full();
    div()
        .id("channels-bar")
        .flex_none()
        .w_full()
        .h(px(if content > 0. { BAR } else { 0. }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let (bar, x0) = channels_bar(&pressed, content);
                if bar.shows() {
                    this.bar_down(e.position, bar, x0, cx);
                }
            }),
        )
        .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
            cx.stop_propagation();
            this.channels_wheel(e, cx);
        }))
        .child(paint)
}

fn strip(
    this: &Stentor,
    p: &ProgramState,
    meter: Option<&MeterState>,
    selected: bool,
    skin: &Skin,
    cx: &mut Context<Stentor>,
) -> impl IntoElement {
    let target = Target::Program(p.id.clone());
    let volume = this.shown_volume(&target);
    let percent = (volume * 100.).round() as i32;
    let playing = meter.map_or(p.active, |m| m.peak > 0.02);
    let quieter = p.level < p.volume * 0.98;
    let name_color = if playing { skin.color("text") } else { skin.color("skin-soft") };
    let lcd_color = if p.muted {
        skin.color("off-text")
    } else if percent > 100 {
        rgba(0xffb03a)
    } else {
        skin.color("lcd-text")
    };
    let id = p.id.clone();
    let chosen = p.id.clone();
    div()
        .id(gpui_kit::SharedString::from(format!("strip-{}", p.id)))
        .on_click(cx.listener(move |this, _, _, cx| this.choose(&chosen.clone(), cx)))
        .relative()
        .flex_none()
        .w(px(STRIP))
        .when(selected, |s| {
            s.child(
                art(Art::Glow("strip"))
                    .absolute()
                    .top(px(-GLOW))
                    .left(px(-GLOW))
                    .w(px(STRIP + 2. * GLOW))
                    .bottom(px(-GLOW)),
            )
        })
        .child(
            framed("strip", "strip", Pad::NONE)
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(
                    text(p.name.to_uppercase(), 16., 16., name_color)
                        .mt(px(-18.))
                        .w(px(104.))
                        .h(px(16.))
                        .overflow_hidden()
                        .text_ellipsis()
                        .justify_center(),
                )
                .child(
                    framed("lcd-bezel", "lcd-bezel", Pad::NONE)
                        .w(px(48.))
                        .h(px(44.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(art(Art::Icon(p.id.clone(), !playing)).w(px(32.)).h(px(32.))),
                )
                .child(fader(this, target, volume, meter, p.muted, skin, cx))
                .child(lcd(format!("{percent}%"), lcd_color, p.muted))
                .child(
                    text("QUIETER", 8., 8., skin.color("skin-soft"))
                        .h(px(8.))
                        .mt(px(-4.))
                        .mb(px(-2.))
                        .when(!quieter, |t| t.invisible()),
                )
                .child(
                    skin_button("MUTE", if p.muted { "button-lit" } else { "button" }, p.muted, skin)
                        .id(gpui_kit::SharedString::from(format!("mute-{}", p.id)))
                        .active(|s| s.top(px(2.)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let muted = this
                                .model
                                .mixer
                                .programs
                                .iter()
                                .find(|p| p.id == id)
                                .is_some_and(|p| !p.muted);
                            this.backend.set_muted(&mut this.model, &id, muted);
                            cx.notify();
                        })),
                ),
        )
}

/// The fader with its 100 % scale and the level meter beside it.
fn fader(
    this: &Stentor,
    target: Target,
    volume: f32,
    meter: Option<&MeterState>,
    muted: bool,
    skin: &Skin,
    cx: &mut Context<Stentor>,
) -> impl IntoElement {
    let led = (skin.color("led"), skin.color("led-off"));
    let led = if muted { (rgba(0x6a5a58), rgba(0x2a1a1a)) } else { led };
    let unity = skin.color("text");
    let level = meter.map_or(0., |m| m.level);
    let peak = meter.map(|m| m.peak).filter(|&peak| peak > 0.02);
    // The scale is painted first and the slot last, so that the cap lies over the scale and the meter
    // beside it (CSS `z-index: 1`); reversed, the row still reads scale, slot, meter.
    div()
        .flex_1()
        .min_h_0()
        .relative()
        .flex()
        .flex_row_reverse()
        .gap(px(8.))
        .child(
            canvas(
                |_, _, _| {},
                move |b: Bounds<Pixels>, (), window: &mut Window, _| {
                    let (x, y, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.height));
                    // The hot half above 100 %: dashes of 2 px every 6 px, faded.
                    let hot = Hsla::from(rgba(0xffb03a)).opacity(0.6);
                    let half = (h / 2.).round();
                    let mut at = 0.;
                    while at < half {
                        let dash = 2f32.min(half - at);
                        window.paint_quad(fill(
                            Bounds::new(point(px(x), px(y + at)), size(px(4.), px(dash))),
                            hot,
                        ));
                        at += 6.;
                    }
                    let mark = (y + h / 2. - 2.).round();
                    window.paint_quad(fill(
                        Bounds::new(point(px(x - 2.), px(mark)), size(px(8.), px(4.))),
                        unity,
                    ));
                },
            )
            .absolute()
            .left_0()
            .top(px(8.))
            .bottom(px(8.))
            .w(px(4.)),
        )
        .child(level_meter(level, peak, led))
        .child(slot(this, target, volume / 2., cx))
        .child(div().w(px(4.)))
}

/// A fader slot with its cap; `part` is 0 at the bottom and 1 at the top. The cap is wider than the slot.
/// It takes the hand: drag, wheel, keys once focused, and a double click.
pub fn slot(this: &Stentor, target: Target, part: f32, cx: &mut Context<Stentor>) -> impl IntoElement {
    let boxes = this.hand.boxes.clone();
    let key = target.clone();
    let focus = this.hand.focus_handle(&target);
    let name = target.element_id();
    let (down, wheel, keys) = (target.clone(), target.clone(), target);
    framed("fader-slot", "fader-slot", Pad::NONE)
        .id(name)
        .w(px(24.))
        .when_some(focus, |slot, focus| slot.track_focus(&focus))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if e.click_count == 2 {
                    this.fader_double_click(down.clone(), cx);
                } else {
                    this.fader_down(down.clone(), e.position, window, cx);
                }
            }),
        )
        .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
            if this.fader_wheel(wheel.clone(), e, cx) {
                cx.stop_propagation();
            }
        }))
        .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
            if this.fader_key(keys.clone(), e, cx) {
                cx.stop_propagation();
            }
        }))
        .child(
            canvas(
                |_, _, _| {},
                move |b: Bounds<Pixels>, (), window: &mut Window, cx| {
                    // The cap moves in the slot's inside, centred on its point.
                    let (x, y, w, h) = (
                        f32::from(b.origin.x) + 8.,
                        f32::from(b.origin.y) + 8.,
                        f32::from(b.size.width) - 16.,
                        f32::from(b.size.height) - 16.,
                    );
                    boxes
                        .borrow_mut()
                        .insert(key.clone(), Bounds::new(point(px(x), px(y)), size(px(w), px(h))));
                    let (cx_, cy) = (x + w / 2., y + (1. - part) * h);
                    let cap = Bounds::new(
                        point(px((cx_ - 28.).round()), px((cy - 16.).round())),
                        size(px(56.), px(32.)),
                    );
                    paint_art(&Art::Stretch("fader-cap"), cap, window, cx);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
}

/// The level meter: lit segments from the bottom, and the peak's marker.
pub fn level_meter(level: f32, peak: Option<f32>, led: (Rgba, Rgba)) -> impl IntoElement {
    framed("meter-slot", "meter-slot", Pad::NONE).w(px(14.)).child(
        canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, (), window: &mut Window, _| {
                let (x, y, w, h) = (
                    f32::from(b.origin.x),
                    f32::from(b.origin.y),
                    f32::from(b.size.width),
                    f32::from(b.size.height),
                );
                let bottom = y + h;
                let top = (bottom - level * h).round();
                let mut at = bottom;
                // From the bottom up: 4 px lit, 2 px dark.
                let mut lit = true;
                while at > top {
                    let length = if lit { 4. } else { 2. };
                    let start = (at - length).max(top);
                    let color = if lit { led.0 } else { led.1 };
                    window.paint_quad(fill(
                        Bounds::new(point(px(x), px(start)), size(px(w), px(at - start))),
                        color,
                    ));
                    at -= length;
                    lit = !lit;
                }
                if let Some(peak) = peak {
                    let top = (bottom - peak * h - 4.).round();
                    let end = (bottom - peak * h).round();
                    window.paint_quad(fill(
                        Bounds::new(point(px(x), px(top)), size(px(w), px(end - top))),
                        rgba(0xffb03a),
                    ));
                }
            },
        )
        .absolute()
        .top(px(6.))
        .bottom(px(6.))
        .left(px(4.))
        .right(px(4.)),
    )
}

/// An LCD with centred text, 86 × 26.
pub fn lcd(value: String, color: Rgba, struck: bool) -> impl IntoElement {
    framed("lcd-bezel", "lcd-bezel", Pad::NONE)
        .w(px(86.))
        .h(px(26.))
        .flex()
        .justify_center()
        .child(text(value, 16., 14., color).when(struck, |t| t.line_through()))
}

/// A button of the skin: `.skin-button`, 26 high, 6 px padding inside its 9-slice.
pub fn skin_button(label: &'static str, bitmap: &'static str, pressed: bool, skin: &Skin) -> gpui_kit::Div {
    let color = if pressed { rgba(0xffffff) } else { skin.color("button-text") };
    // A <button> centres its line only while it fits: this one is 12 high in 10, so it starts at the top.
    framed(bitmap, "button", Pad::sym(0., 6.))
        .h(px(26.))
        .flex_none()
        .flex()
        .items_start()
        .child(text(label, 16., 12., color))
}
