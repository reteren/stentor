//! The settings drawer, after `Settings.svelte`, `ColorPicker.svelte`, `DuckingSettings.svelte` and
//! `DeviceSelect.svelte`.

use crate::ui::KeepHand;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{
    canvas, div, fill, point, prelude::FluentBuilder, px, size, Bounds, Context, Div, FocusHandle, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Point,
    Rgba, ScrollDelta, ScrollEvent, Stateful, StatefulInteractiveElement, Styled, Subscription, Window,
};
use stentor_core::{parse_hex, BarPress, Color, Ducking, Hsv, KeyPress, Role, ScrollBar, MAIN_COLOR};

use crate::art::{art, Art, SHADOW};
use crate::effects::{knob, DialHand, Scale};
use crate::label::label_spaced;
use crate::skin::Skin;
use crate::ui::{framed, rgba, text, Pad};
use crate::view::{Menu, Stentor};

/// The drawer's width at most, and its distance from the window's edges.
const WIDTH: f32 = 380.;
const TOP: f32 = 96.;
const SIDE: f32 = 56.;
/// The frame's border, the aside's padding and its scroll bar.
const FRAME: f32 = 28.;
const PAD: (f32, f32, f32) = (16., 16., 22.);
const BAR: f32 = 14.;
/// The steel edges of the color pickers.
const EDGE: u32 = 0x10110f;
const RIM: u32 = 0x4e4a46;

/// Where the color field, the hue strip and the sliders lay when last painted.
type Boxes = Rc<std::cell::RefCell<Vec<(Pull, Bounds<Pixels>)>>>;

/// How a list hangs under its box: how far below the box's top, and its words' size and line.
#[derive(Clone, Copy)]
pub struct ListLook {
    pub below: f32,
    pub font: f32,
    pub line: f32,
}

/// What the hand holds in the settings.
#[derive(Clone, Debug, PartialEq)]
pub enum Pull {
    Shade,
    Hue,
    Slider(Timing),
    Knob {
        knob: Tuning,
        y: f32,
        value: f32,
    },
    /// The scroll bar's thumb, taken at `y` with the aside scrolled by `from`.
    Bar {
        y: f32,
        from: f32,
        rate: f32,
    },
}

/// The three sliders under the ducking list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    Threshold,
    Down,
    Back,
}

impl Timing {
    const ALL: [Self; 3] = [Self::Threshold, Self::Down, Self::Back];

    fn label(self) -> &'static str {
        match self {
            Self::Threshold => "Counts as talking from",
            Self::Down => "Gets quieter in",
            Self::Back => "Comes back in",
        }
    }

    /// Lowest, highest and the step.
    fn range(self) -> (f32, f32, f32) {
        match self {
            Self::Threshold => (-60., -10., 1.),
            Self::Down => (100., 2000., 100.),
            Self::Back => (100., 5000., 100.),
        }
    }

    fn get(self, d: &Ducking) -> f32 {
        match self {
            Self::Threshold => d.threshold_db,
            Self::Down => d.down_ms as f32,
            Self::Back => d.back_ms as f32,
        }
    }

    fn set(self, d: &mut Ducking, value: f32) {
        match self {
            Self::Threshold => d.threshold_db = value,
            Self::Down => d.down_ms = value as u32,
            Self::Back => d.back_ms = value as u32,
        }
    }

    fn text(self, value: f32) -> String {
        match self {
            Self::Threshold => format!("{value} dB"),
            _ => format!("{:.1} s", value / 1000.),
        }
    }
}

/// The small knobs of one program in the ducking list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tuning {
    Quiet(String),
    Loud(String),
    Lift(String),
    Strength(String),
}

impl Tuning {
    fn range(&self) -> (f32, f32, f32) {
        match self {
            Self::Lift(_) => (0., 18., 1.),
            _ => (0., 1., 0.05),
        }
    }

    fn get(&self, d: &Ducking) -> f32 {
        match self {
            Self::Quiet(id) => d.tuning(id).quiet,
            Self::Loud(id) => d.tuning(id).loud,
            Self::Lift(id) => d.tuning(id).lift_db,
            Self::Strength(id) => d.strengths.get(id).copied().unwrap_or(1.),
        }
    }

    fn set(&self, d: &mut Ducking, value: f32) {
        match self {
            Self::Strength(id) => {
                d.strengths.insert(id.clone(), value);
            }
            Self::Quiet(id) | Self::Loud(id) | Self::Lift(id) => {
                let mut voice = d.tuning(id);
                match self {
                    Self::Quiet(_) => voice.quiet = value,
                    Self::Loud(_) => voice.loud = value,
                    _ => voice.lift_db = value,
                }
                d.voices.insert(id.clone(), voice);
            }
        }
    }
}

/// What the drawer keeps between frames.
pub struct Drawer {
    pub pull: Option<Pull>,
    /// The picker's color: black and gray forget the hue the hand is on, this does not.
    pub at: Hsv,
    /// The last color sent. Older ones still come back while the hand moves.
    sent: Option<Color>,
    /// The hex field while it is typed in.
    pub typed: Option<String>,
    pub scrolled: f32,
    /// Height of everything in the aside, as it was last painted.
    content: Rc<Cell<f32>>,
    /// Where the color field, the hue strip and the sliders lay when last painted.
    boxes: Boxes,
    hotkey: Option<FocusHandle>,
    hex: Option<FocusHandle>,
    settle: u64,
    /// Height of the aside's inside.
    view: f32,
    /// When the hotkey began to listen: its words blink from then.
    listening: Instant,
    /// Opening or closing, and since when.
    pub motion: Option<(bool, Instant)>,
    subscriptions: Vec<Subscription>,
}

impl Default for Drawer {
    fn default() -> Self {
        Self {
            pull: None,
            at: Hsv::of(MAIN_COLOR, 0.),
            sent: None,
            typed: None,
            scrolled: 0.,
            content: Rc::default(),
            boxes: Rc::default(),
            hotkey: None,
            hex: None,
            settle: 0,
            view: 0.,
            listening: Instant::now(),
            motion: None,
            subscriptions: Vec::new(),
        }
    }
}

fn quint_out(t: f32) -> f32 {
    1. - (1. - t).powi(5)
}

fn cubic_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

impl Stentor {
    /// Focus handles of the hotkey and the hex field, and what happens when they lose the focus.
    pub fn drawer_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hotkey = cx.focus_handle();
        let hex = cx.focus_handle();
        self.drawer.subscriptions.push(cx.on_blur(&hotkey, window, |this, _, cx| {
            if this.model.prefs.recording {
                this.backend.record_hotkey(&mut this.model, false);
                cx.notify();
            }
        }));
        self.drawer.subscriptions.push(cx.on_blur(&hex, window, |this, _, cx| {
            this.drawer.typed = None;
            cx.notify();
        }));
        self.drawer.hotkey = Some(hotkey);
        self.drawer.hex = Some(hex);
        self.drawer.at = Hsv::of(self.model.prefs.color, 0.);
    }

    /// Opens or closes the drawer, which slides in from the right and fades.
    pub fn open_settings(&mut self, open: bool, cx: &mut Context<Self>) {
        if open == self.model.prefs.open {
            return;
        }
        self.backend.open_settings(&mut self.model, open);
        self.drawer.motion = Some((open, Instant::now()));
        self.menu = None;
        cx.notify();
    }

    /// The drawer's place in its slide: 1 is in, 0 gone. `None` when it is not shown.
    fn drawer_shown(&mut self, window: &mut Window) -> Option<f32> {
        let open = self.model.prefs.open;
        let Some((opening, since)) = self.drawer.motion else {
            return open.then_some(1.);
        };
        let reduced = cfg!(debug_assertions) && std::env::var_os("STENTOR_SHOT").is_some();
        let (length, ease): (f32, fn(f32) -> f32) =
            if opening { (0.26, quint_out) } else { (0.16, cubic_out) };
        let t = if reduced { 1. } else { (since.elapsed().as_secs_f32() / length).min(1.) };
        if t >= 1. {
            self.drawer.motion = None;
            return open.then_some(1.);
        }
        window.request_animation_frame();
        Some(if opening { ease(t) } else { 1. - ease(t) })
    }

    /// The picker follows a color changed elsewhere, but not its own older ones.
    fn follow_color(&mut self) {
        let color = self.model.prefs.color;
        if self.drawer.sent == Some(color) {
            self.drawer.sent = None;
        } else if self.drawer.sent.is_none() && color != self.drawer.at.color() {
            self.drawer.at = Hsv::of(color, self.drawer.at.h);
        }
    }

    fn send_color(&mut self, last: bool, cx: &mut Context<Self>) {
        let color = self.drawer.at.color();
        self.drawer.sent = Some(color);
        self.backend.set_color(&mut self.model, color, last);
        cx.notify();
    }

    fn move_color(&mut self, change: impl FnOnce(&mut Hsv), cx: &mut Context<Self>) {
        change(&mut self.drawer.at);
        self.drawer.typed = None;
        self.send_color(false, cx);
    }

    fn set_color(&mut self, color: Color, cx: &mut Context<Self>) {
        self.drawer.at = Hsv::of(color, self.drawer.at.h);
        self.send_color(true, cx);
    }

    /// The ducking while a knob or slider moves: sent now, kept when the hand rests.
    fn tune(&mut self, change: impl FnOnce(&mut Ducking), last: bool, cx: &mut Context<Self>) {
        let mut ducking = self.model.prefs.ducking.clone();
        change(&mut ducking);
        if ducking == self.model.prefs.ducking && !last {
            return;
        }
        self.backend.set_ducking(&mut self.model, ducking.clone(), last);
        cx.notify();
        if last {
            return;
        }
        self.drawer.settle += 1;
        let settle = self.drawer.settle;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let _ = this.update(cx, |this, _| {
                if this.drawer.settle == settle {
                    this.backend.set_ducking(&mut this.model, ducking, true);
                }
            });
        })
        .detach();
    }

    /// The hand moves while it holds something in the drawer. Returns whether it did.
    pub fn drawer_moves(&mut self, position: Point<Pixels>, shift: bool, cx: &mut Context<Self>) -> bool {
        let Some(pull) = self.drawer.pull.clone() else {
            return false;
        };
        self.pull_to(pull, position, shift, cx);
        true
    }

    fn pull_to(&mut self, pull: Pull, position: Point<Pixels>, shift: bool, cx: &mut Context<Self>) {
        let area = self.drawer.boxes.borrow().iter().find(|(p, _)| *p == pull).map(|(_, b)| *b);
        let part = |area: Bounds<Pixels>, inset: f32| {
            let x = f32::from(position.x - area.origin.x) - inset;
            (x / (f32::from(area.size.width) - 2. * inset)).clamp(0., 1.)
        };
        match pull {
            Pull::Shade => {
                if let Some(area) = area {
                    let s = part(area, 0.);
                    let v = 1.
                        - (f32::from(position.y - area.origin.y) / f32::from(area.size.height)).clamp(0., 1.);
                    self.move_color(|at| (at.s, at.v) = (s, v), cx);
                }
            }
            Pull::Hue => {
                if let Some(area) = area {
                    let h = (part(area, 6.) * 359.).round();
                    self.move_color(|at| at.h = h, cx);
                }
            }
            Pull::Slider(which) => {
                if let Some(area) = area {
                    let (min, max, step) = which.range();
                    let value = (min + part(area, 6.) * (max - min)) / step;
                    let value = (value.round() * step).clamp(min, max);
                    self.tune(|d| which.set(d, value), false, cx);
                }
            }
            Pull::Knob { knob, y, value } => {
                // 200 px of travel turn the knob from end to end; Shift is fine control.
                let (min, max, step) = knob.range();
                let travel = if shift { 800. } else { 200. };
                let next = value + (y - f32::from(position.y)) / travel * (max - min);
                let next = ((next / step).round() * step).clamp(min, max);
                self.tune(|d| knob.set(d, next), false, cx);
            }
            Pull::Bar { y, from, rate } => self.scroll_drawer(from + (f32::from(position.y) - y) * rate, cx),
        }
    }

    /// The hand lets go in the drawer. Returns whether it held something there.
    pub fn drawer_up(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pull) = self.drawer.pull.take() else {
            return false;
        };
        match pull {
            Pull::Shade | Pull::Hue => self.send_color(true, cx),
            Pull::Bar { .. } => cx.notify(),
            Pull::Slider(_) | Pull::Knob { .. } => {
                let ducking = self.model.prefs.ducking.clone();
                self.drawer.settle += 1;
                self.backend.set_ducking(&mut self.model, ducking, true);
                cx.notify();
            }
        }
        true
    }

    fn take_pull(&mut self, pull: Pull, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.drawer.pull = Some(pull.clone());
        if !matches!(pull, Pull::Knob { .. }) {
            self.pull_to(pull, position, false, cx);
        }
    }

    /// The wheel over the aside: 100 px a notch, as Chromium scrolls.
    fn drawer_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let by = match event.delta {
            ScrollDelta::Lines(lines) => -lines.y * 100. / 3.,
            ScrollDelta::Pixels(pixels) => -f32::from(pixels.y),
        };
        self.scroll_drawer(self.drawer.scrolled + by, cx);
    }

    fn scroll_drawer(&mut self, to: f32, cx: &mut Context<Self>) {
        let most = (self.drawer.content.get() - self.drawer.view).max(0.);
        let to = to.clamp(0., most).round();
        if to != self.drawer.scrolled {
            self.drawer.scrolled = to;
            cx.notify();
        }
    }

    /// Keys on the hotkey button while it listens.
    fn record(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if !self.model.prefs.recording {
            return;
        }
        cx.stop_propagation();
        let k = &event.keystroke;
        if k.key == "escape" {
            self.backend.record_hotkey(&mut self.model, false);
        } else if !event.is_held {
            let Some(code) = key_code(&k.key) else {
                return;
            };
            let m = k.modifiers;
            self.backend.set_hotkey(
                &mut self.model,
                KeyPress { ctrl: m.control, alt: m.alt, shift: m.shift, win: m.platform, code },
            );
        }
        cx.notify();
    }

    /// Typing in the hex field: a valid color is taken at once.
    fn type_hex(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let shown = self.drawer.at.color().to_string();
        let mut typed = self.drawer.typed.clone().unwrap_or(shown);
        let k = &event.keystroke;
        if k.key == "backspace" {
            typed.pop();
        } else if k.modifiers.control || k.modifiers.alt {
            // Ctrl+Z and the like go on to the window.
            return;
        } else if let Some(c) = k.key_char.as_deref().filter(|c| c.chars().count() == 1) {
            if typed.chars().count() < 7 {
                typed.push_str(c);
            }
        } else {
            return;
        }
        cx.stop_propagation();
        if let Some(color) = parse_hex(&typed) {
            self.set_color(color, cx);
        }
        self.drawer.typed = Some(typed);
        cx.notify();
    }

    /// The drawer over the window, or nothing while it is closed.
    pub fn drawer(
        &mut self,
        skin: &Skin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let shown = self.drawer_shown(window)?;
        self.follow_color();
        let viewport = window.viewport_size();
        let width = WIDTH.min(f32::from(viewport.width) - 2. * SIDE);
        let height = f32::from(viewport.height) - TOP - SIDE;
        self.drawer.view = height - 2. * FRAME;
        let shift = 32. * (1. - shown);
        let inner = width - 2. * FRAME - PAD.0 * 2. - BAR;
        let content = self.drawer.content.clone();
        let scrolled = self.drawer.scrolled;
        let _ = scrolled;
        let aside = div()
            .id("aside")
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(skin.color("text"))
            .child(
                art(Art::Tile { name: "settings-plate", tile: (256, 208), at: (0, 0), repeat: (true, true) })
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                cx.stop_propagation();
                this.drawer_wheel(e, cx);
            }))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(-scrolled))
                    .w(px(width - 2. * FRAME - BAR))
                    .pt(px(PAD.0))
                    .px(px(PAD.1))
                    .pb(px(PAD.2))
                    .flex()
                    .flex_col()
                    .child(self.general(inner, skin, window, cx))
                    .child(self.color(inner, skin, window, cx).mt(px(28.)))
                    .child(self.ducking(inner, skin, window, cx).mt(px(28.)))
                    .child(
                        text(
                            format!("Stentor {}", env!("CARGO_PKG_VERSION")),
                            13.,
                            16.,
                            skin.color("skin-soft"),
                        )
                        .mt(px(28.)),
                    )
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |b: Bounds<Pixels>, (), _, _| content.set(f32::from(b.size.height)),
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    ),
            )
            .child(self.drawer_bar(skin, cx));
        Some(
            div()
                .absolute()
                .top(px(TOP))
                .right(px(SIDE - shift))
                .w(px(width))
                .h(px(height))
                .opacity(shown)
                .occlude()
                .keep_hand()
                .child(
                    art(Art::Shadow)
                        .absolute()
                        .top(px(-SHADOW))
                        .left(px(-SHADOW))
                        .w(px(width + 2. * SHADOW))
                        .h(px(height + 2. * SHADOW)),
                )
                .child(framed("settings-frame", "settings-frame", Pad::NONE).size_full().child(aside)),
        )
    }

    /// The aside's scroll bar: the frame's steel pipe in a recessed track, as the CSS draws it.
    fn drawer_bar(&self, skin: &Skin, cx: &mut Context<Self>) -> impl IntoElement {
        let (track, dark, light) = (skin.color("track"), skin.color("track-dark"), skin.color("track-light"));
        let content = self.drawer.content.get();
        let scrolled = self.drawer.scrolled;
        div()
            .id("aside-bar")
            .absolute()
            .top_0()
            .right_0()
            .w(px(BAR))
            .h_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    // The thumb drags, a press on the track pages the content, as Chromium does.
                    let bar = ScrollBar {
                        view: this.drawer.view,
                        content: this.drawer.content.get(),
                        scrolled: this.drawer.scrolled,
                        min: BAR,
                    };
                    if !bar.shows() {
                        return;
                    }
                    let y = f32::from(e.position.y);
                    match bar.press(y - (TOP + FRAME)) {
                        BarPress::Thumb => {
                            this.drawer.pull = Some(Pull::Bar { y, from: bar.scrolled, rate: bar.rate() });
                        }
                        BarPress::Page(to) => this.scroll_drawer(to, cx),
                    }
                }),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |b: Bounds<Pixels>, (), window: &mut Window, _| {
                        let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
                        let h = f32::from(b.size.height);
                        let rect = |window: &mut Window, x: f32, y: f32, w: f32, hh: f32, color: Hsla| {
                            window.paint_quad(fill(
                                Bounds::new(point(px(x), px(y)), size(px(w), px(hh))),
                                color,
                            ));
                        };
                        rect(window, x0, y0, BAR, h, track.into());
                        rect(window, x0, y0 + h - 2., BAR, 2., light.into());
                        rect(window, x0 + BAR - 2., y0, 2., h, light.into());
                        rect(window, x0, y0, BAR, 2., dark.into());
                        rect(window, x0, y0, 2., h, dark.into());
                        if content <= h + 0.5 {
                            return;
                        }
                        let bar = ScrollBar { view: h, content, scrolled, min: BAR };
                        let (length, at) = (bar.length(), y0 + bar.at());
                        let bands = [0x4e4a46, 0x87827d, 0xd3cfcb, 0x87827d, 0x605e59, 0x3d3a37, 0x282221];
                        for (i, band) in bands.iter().enumerate() {
                            let w = if i == bands.len() - 1 { BAR - 12. } else { 2. };
                            rect(window, x0 + i as f32 * 2., at, w, length, rgba(*band).into());
                        }
                        let inside = (at + 2., length - 4.);
                        let sleeve = inside.0 + ((inside.1 - 34.) / 2.).round();
                        for k in 0..5 {
                            rect(window, x0, sleeve + 4. + k as f32 * 6., BAR, 2., rgba(0x1d1615).into());
                        }
                        let edge: Hsla = rgba(EDGE).into();
                        rect(window, x0, inside.0, 1., inside.1, edge);
                        rect(window, x0 + BAR - 1., inside.0, 1., inside.1, edge);
                        rect(window, x0, inside.0, BAR, 1., edge);
                        rect(window, x0, inside.0 + inside.1 - 1., BAR, 1., edge);
                        rect(window, x0, at, BAR, 2., edge);
                        rect(window, x0, at + length - 2., BAR, 2., edge);
                    },
                )
                .size_full(),
            )
    }

    fn general(&self, inner: f32, skin: &Skin, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let prefs = &self.model.prefs;
        let devices = &self.model.mixer.devices;
        let missing = prefs.device.as_ref().is_some_and(|id| !devices.iter().any(|d| &d.id == id));
        let mut names: Vec<String> = std::iter::once("Windows default".to_owned())
            .chain(devices.iter().map(|d| d.name.clone()))
            .collect();
        if missing {
            names.push("Unplugged device".into());
        }
        let current = match &prefs.device {
            None => 0,
            Some(id) => devices.iter().position(|d| &d.id == id).map_or(names.len() - 1, |i| i + 1),
        };
        let opens = names[current].clone();
        let recording = prefs.recording;
        let blink = recording && (self.drawer.listening.elapsed().as_millis() / 300) % 2 == 1;
        if recording {
            window.request_animation_frame();
        }
        let lcd = skin.color("lcd-text");
        let hotkey_focus = self.drawer.hotkey.clone();
        let picked = names.clone();
        section("General", skin)
            .child(text("Opens on", 13., 16., skin.color("text")).mb(px(6.)))
            .child(
                lcd_box("opens-on", opens, lcd, true, skin)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.menu = match this.menu {
                            Some(Menu::Opens(_)) => None,
                            _ => Some(Menu::Opens(current)),
                        };
                        cx.notify();
                    }))
                    .when_some(self.menu.as_ref().and_then(Menu::opens), |e, hover| {
                        e.child(self.list_menu(
                            &picked,
                            hover,
                            ListLook { below: 32., font: 13., line: 14. },
                            skin,
                            cx,
                            |this, i, cx| {
                                let device = i
                                    .checked_sub(1)
                                    .and_then(|d| this.model.mixer.devices.get(d))
                                    .map(|d| d.id.clone());
                                let device = device
                                    .or_else(|| (i > 0).then(|| this.model.prefs.device.clone()).flatten());
                                this.backend.set_default_device(&mut this.model, device);
                                cx.notify();
                            },
                        ))
                    }),
            )
            .child(para(
                window,
                "The list above the faders changes the output only until you close the mixer.",
                inner,
                skin.color("skin-soft"),
            ))
            .child(text("Hotkey", 13., 16., skin.color("text")).mt(px(18.)).mb(px(6.)))
            .child(
                lcd_box(
                    "hotkey",
                    if recording { "Press the new keys".into() } else { prefs.hotkey.clone() },
                    if blink { Rgba { a: 0., ..lcd } } else { lcd },
                    false,
                    skin,
                )
                .when_some(hotkey_focus, |e, focus| e.track_focus(&focus))
                .on_click(cx.listener(|this, _, window, cx| {
                    let on = !this.model.prefs.recording;
                    if let Some(focus) = &this.drawer.hotkey {
                        window.focus(focus, cx);
                    }
                    this.drawer.listening = Instant::now();
                    this.backend.record_hotkey(&mut this.model, on);
                    cx.notify();
                }))
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.record(e, cx))),
            )
            .when_some(prefs.hotkey_problem.clone(), |e, problem| {
                e.child(para(window, &problem, inner, skin.color("hot-text")))
            })
            .when(prefs.hotkey_problem.is_none() && recording, |e| {
                e.child(para(window, &format!("Esc keeps {}.", prefs.hotkey), inner, skin.color("skin-soft")))
            })
            .child(
                check(window, "Start with Windows", prefs.autostart, inner, skin)
                    .id("autostart")
                    .mt(px(18.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let on = !this.model.prefs.autostart;
                        this.backend.set_autostart(&mut this.model, on);
                        cx.notify();
                    })),
            )
            .child(self.window_size(inner, skin, window, cx))
    }

    /// The size of the whole window: − and + in steps, or AUTO to fit it to the screen.
    fn window_size(&self, inner: f32, skin: &Skin, window: &mut Window, cx: &mut Context<Self>) -> Div {
        use stentor_core::zoom;
        let chosen = self.model.prefs.zoom;
        let now = crate::zoom::percent(crate::shot::hwnd(window));
        let shown = match chosen {
            None => format!("Auto {now}%"),
            Some(p) => format!("{p}%"),
        };
        let (smaller, larger) = (zoom::step(now, false), zoom::step(now, true));
        div()
            .mt(px(18.))
            .child(text("Window size", 13., 16., skin.color("text")).mb(px(6.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(self.zoom_button(
                        "zoom-down",
                        "-",
                        (now > zoom::MIN).then_some(Some(smaller)),
                        skin,
                        cx,
                    ))
                    .child(
                        lcd_box("zoom", shown, skin.color("lcd-text"), false, skin)
                            .flex_1()
                            .min_w_0()
                            .cursor_default(),
                    )
                    .child(self.zoom_button(
                        "zoom-up",
                        "+",
                        (now < zoom::MAX).then_some(Some(larger)),
                        skin,
                        cx,
                    ))
                    .child(self.zoom_button("zoom-auto", "Auto", chosen.is_some().then_some(None), skin, cx)),
            )
            .child(para(
                window,
                "Auto fits the mixer to the screen, up to 100 %.",
                inner,
                skin.color("skin-soft"),
            ))
    }

    /// A button of the window's size that sets it `to`; faded when there is nowhere to go.
    fn zoom_button(
        &self,
        id: &'static str,
        words: &str,
        to: Option<Option<u16>>,
        skin: &Skin,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        settings_button(id, words, to.is_none(), self.hovered == Some(id), skin)
            .min_w(px(30.))
            .justify_center()
            .on_hover(cx.listener(move |this, on: &bool, _, cx| this.hover(id, *on, cx)))
            .when_some(to, |e, zoom| {
                e.on_click(cx.listener(move |this, _, _, cx| {
                    this.backend.set_zoom(&mut this.model, zoom);
                    cx.notify();
                }))
            })
    }

    fn color(&self, inner: f32, skin: &Skin, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let at = self.drawer.at;
        let shown = at.color();
        let [r, g, b] = shown.rgb();
        let sample = gpui_kit::rgb(u32::from_be_bytes([0, r, g, b]));
        let boxes = self.drawer.boxes.clone();
        let hue_boxes = boxes.clone();
        let typed = self.drawer.typed.clone().unwrap_or_else(|| shown.to_string());
        let drawn = MAIN_COLOR;
        let reset_off = self.model.prefs.color == drawn;
        let hex_focus = self.drawer.hex.clone();
        let focused = hex_focus.as_ref().is_some_and(|f| f.is_focused(window));
        let thumb = (at.h / 359. * (inner - 12.)).round();
        section("Color", skin)
            .child(
                ringed(div().id("shade").relative().h(px(132.)).w_full().cursor_crosshair())
                    .child(
                        art(Art::Shade((at.h * 100.).round() as u32)).absolute().top_0().left_0().size_full(),
                    )
                    .child(remember(boxes, Pull::Shade))
                    .child(
                        // The marker: the color in a white ring and a black one.
                        div()
                            .absolute()
                            .left(px((at.s * inner).round() - 8.))
                            .top(px(((1. - at.v) * 132.).round() - 8.))
                            .w(px(16.))
                            .h(px(16.))
                            .bg(rgba(0x000000))
                            .p(px(2.))
                            .child(
                                div()
                                    .size_full()
                                    .bg(rgba(0xffffff))
                                    .p(px(2.))
                                    .child(div().size_full().bg(sample)),
                            ),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            this.take_pull(Pull::Shade, e.position, cx)
                        }),
                    ),
            )
            .child(
                ringed(div().id("hue").relative().my(px(18.)).h(px(16.)).w_full().cursor_pointer())
                    .child(art(Art::Hues).absolute().top_0().left_0().size_full())
                    .child(remember(hue_boxes, Pull::Hue))
                    // The sliders' groove and steel cap: the settings' rule for every range reaches this one too.
                    .child(range(thumb, skin))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            this.take_pull(Pull::Hue, e.position, cx)
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(32.))
                    .child(
                        ringed(div().flex_none().relative().mx(px(4.)).w(px(24.)).h(px(24.)))
                            .child(div().absolute().size_full().bg(sample)),
                    )
                    .child(
                        lcd_box("hex", typed.to_uppercase(), skin.color("lcd-text"), false, skin)
                            .flex_1()
                            .min_w_0()
                            .cursor_text()
                            .when(focused, |e| {
                                e.child(
                                    div()
                                        .absolute()
                                        .top(px(9.))
                                        .bottom(px(9.))
                                        .w(px(1.))
                                        .bg(skin.color("lcd-text"))
                                        .left(px(
                                            12. + crate::glyph::width(window, &typed.to_uppercase(), 13.)
                                        )),
                                )
                            })
                            .when_some(hex_focus, |e, focus| e.track_focus(&focus))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(focus) = &this.drawer.hex {
                                    window.focus(focus, cx);
                                }
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.type_hex(e, cx))),
                    )
                    .child(
                        settings_button(
                            "color-reset",
                            "Reset",
                            reset_off,
                            self.hovered == Some("color-reset"),
                            skin,
                        )
                        .on_hover(cx.listener(|this, on: &bool, _, cx| this.hover("color-reset", *on, cx)))
                        .when(!reset_off, |e| {
                            e.on_click(cx.listener(move |this, _, _, cx| this.set_color(drawn, cx)))
                        }),
                    ),
            )
            .child(para(
                window,
                "Cables, panels, lights and blood follow this color.",
                inner,
                skin.color("skin-soft"),
            ))
    }

    fn ducking(&self, inner: f32, skin: &Skin, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let ducking = &self.model.prefs.ducking;
        let programs = &self.model.mixer.programs;
        let listed: Vec<(String, String)> = programs
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .chain(
                self.model
                    .prefs
                    .role_names
                    .iter()
                    .filter(|(id, _)| !programs.iter().any(|p| &p.id == *id))
                    .map(|(id, name)| (id.clone(), name.clone())),
            )
            .collect();
        let on = ducking.on;
        let mut section = section("Quieter while talking", skin).child(
            check(window, "Lower programs while somebody talks", on, inner, skin).id("ducking").on_click(
                cx.listener(|this, _, _, cx| {
                    let mut ducking = this.model.prefs.ducking.clone();
                    ducking.on = !ducking.on;
                    this.backend.set_ducking(&mut this.model, ducking, true);
                    cx.notify();
                }),
            ),
        );
        if !on {
            return section;
        }
        section = section.child(para(
            window,
            "Set the program you hear people in to Voice, like Discord, and music or games to Quieter.",
            inner,
            skin.color("skin-soft"),
        ));
        let mut list = div().mt(px(14.)).mb(px(18.)).flex().flex_col();
        if listed.is_empty() {
            list = list.child(div().min_h(px(36.)).flex().items_center().child(text(
                "No program has played a sound yet.",
                13.,
                16.,
                skin.color("text"),
            )));
        }
        for (id, name) in listed {
            let role = ducking.roles.get(&id).copied();
            let shown = match role {
                None => "No change",
                Some(Role::Voice) => "Voice",
                Some(Role::Quieter) => "Quieter",
            };
            let hover = self.menu.as_ref().and_then(|m| m.role(&id));
            let index = match role {
                None => 0,
                Some(Role::Voice) => 1,
                Some(Role::Quieter) => 2,
            };
            let menu_id = id.clone();
            let pick_id = id.clone();
            list = list.child(
                div()
                    .min_h(px(36.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(text(name, 13., 16., skin.color("text")).text_ellipsis()),
                    )
                    .child(
                        lcd_box(
                            gpui_kit::SharedString::from(format!("role-{id}")),
                            shown.into(),
                            if role.is_some() { skin.color("lcd-text") } else { skin.color("skin-soft") },
                            false,
                            skin,
                        )
                        .flex_none()
                        .w(px(116.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.menu = match &this.menu {
                                Some(Menu::Role(open, _)) if *open == menu_id => None,
                                _ => Some(Menu::Role(menu_id.clone(), index)),
                            };
                            cx.notify();
                        }))
                        .when_some(hover, |e, hover| {
                            let names = ["No change", "Voice", "Quieter"].map(String::from);
                            e.child(self.list_menu(
                                &names,
                                hover,
                                ListLook { below: 32., font: 13., line: 14. },
                                skin,
                                cx,
                                move |this, i, cx| {
                                    let mut ducking = this.model.prefs.ducking.clone();
                                    match i {
                                        1 => ducking.roles.insert(pick_id.clone(), Role::Voice),
                                        2 => ducking.roles.insert(pick_id.clone(), Role::Quieter),
                                        _ => ducking.roles.remove(&pick_id),
                                    };
                                    this.backend.set_ducking(&mut this.model, ducking, true);
                                    cx.notify();
                                },
                            ))
                        }),
                    ),
            );
            match role {
                Some(Role::Voice) => {
                    let voice = ducking.tuning(&id);
                    let percent = |v: f32| format!("{}%", (v * 100.).round());
                    let knobs = [
                        ("QUIET", Tuning::Quiet(id.clone()), voice.quiet, ("0", "100"), percent(voice.quiet)),
                        ("LOUD", Tuning::Loud(id.clone()), voice.loud, ("0", "100"), percent(voice.loud)),
                        (
                            "LIFT DB",
                            Tuning::Lift(id.clone()),
                            voice.lift_db,
                            ("0", "18"),
                            if voice.lift_db == 0. { "OFF".into() } else { format!("+{}", voice.lift_db) },
                        ),
                    ];
                    list = list.child(div().pt(px(6.)).pb(px(8.)).flex().children(knobs.into_iter().map(
                        |(label, tuning, value, ends, shown)| {
                            let range = tuning.range();
                            div().flex_1().flex().justify_center().child(knob(
                                label,
                                value,
                                Scale { range: (range.0, range.1), ends },
                                shown,
                                32.,
                                skin,
                                Some(self.tuning_hand(tuning, cx)),
                            ))
                        },
                    )));
                    list = list.child(
                        div().mt(px(-2.)).mb(px(12.)).child(lines(
                            window,
                            "Quiet and loud: how much this voice lowers the others. Lift: its own quiet words get louder.",
                            inner,
                            skin.color("skin-soft"),
                        )),
                    );
                }
                Some(Role::Quieter) => {
                    let strength = ducking.strengths.get(&id).copied().unwrap_or(1.);
                    let tuning = Tuning::Strength(id.clone());
                    list = list.child(div().pt(px(6.)).pb(px(8.)).flex().justify_center().child(knob(
                        "STRENGTH",
                        strength,
                        Scale { range: (0., 1.), ends: ("0", "100") },
                        format!("{}%", (strength * 100.).round()),
                        32.,
                        skin,
                        Some(self.tuning_hand(tuning, cx)),
                    )));
                }
                None => {}
            }
        }
        section = section.child(list);
        for which in Timing::ALL {
            // The last one's margin falls out of the section and the aside does not scroll to it, as in
            // the browser.
            let last = which == Timing::Back;
            section = section.child(self.slider(which, inner, skin, cx).when(!last, |e| e.mb(px(12.))));
        }
        section
    }

    /// What a small knob in the ducking list does with the hand.
    fn tuning_hand(&self, tuning: Tuning, cx: &mut Context<Self>) -> DialHand {
        let (down, wheel, keys) = (tuning.clone(), tuning.clone(), tuning.clone());
        let on_down = cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            let value = down.get(&this.model.prefs.ducking);
            this.take_pull(
                Pull::Knob { knob: down.clone(), y: f32::from(e.position.y), value },
                e.position,
                cx,
            );
        });
        let on_wheel = cx.listener(move |this, e: &ScrollEvent, _, cx| {
            cx.stop_propagation();
            let sign = match e.delta {
                ScrollDelta::Lines(l) => -l.y,
                ScrollDelta::Pixels(p) => -f32::from(p.y),
            }
            .signum();
            let (min, max, step) = wheel.range();
            let value = (wheel.get(&this.model.prefs.ducking) - sign * step).clamp(min, max);
            let value = (value / step).round() * step;
            let knob = wheel.clone();
            this.tune(|d| knob.set(d, value), false, cx);
        });
        let on_key = cx.listener(move |this, e: &KeyDownEvent, _, cx| {
            let (min, max, step) = keys.range();
            let value = keys.get(&this.model.prefs.ducking);
            let next = match e.keystroke.key.as_str() {
                "up" | "right" => value + step,
                "down" | "left" => value - step,
                "home" => min,
                "end" => max,
                _ => return,
            };
            cx.stop_propagation();
            let next = ((next / step).round() * step).clamp(min, max);
            let knob = keys.clone();
            this.tune(|d| knob.set(d, next), false, cx);
        });
        let name = match &tuning {
            Tuning::Quiet(id) => format!("quiet-{id}"),
            Tuning::Loud(id) => format!("loud-{id}"),
            Tuning::Lift(id) => format!("lift-{id}"),
            Tuning::Strength(id) => format!("strength-{id}"),
        };
        Box::new(move |element| {
            element
                .id(gpui_kit::SharedString::from(name))
                .cursor_ns_resize()
                .on_mouse_down(MouseButton::Left, on_down)
                .on_scroll(on_wheel)
                .on_key_down(on_key)
        })
    }

    /// A slider: its words and value, then a groove with a steel cap that has the light in it.
    fn slider(&self, which: Timing, inner: f32, skin: &Skin, cx: &mut Context<Self>) -> Div {
        let value = which.get(&self.model.prefs.ducking);
        let (min, max, _) = which.range();
        let x = ((value - min) / (max - min) * (inner - 12.)).round();
        let boxes = self.drawer.boxes.clone();
        div()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(text(which.label(), 13., 16., skin.color("text")))
                    .child(text(which.text(value), 13., 16., skin.color("lcd-text"))),
            )
            .child(
                div()
                    .id(gpui_kit::SharedString::from(format!("timing-{which:?}")))
                    .relative()
                    .mt(px(4.))
                    .h(px(20.))
                    .w_full()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.take_pull(Pull::Slider(which), e.position, cx);
                        }),
                    )
                    .child(remember(boxes, Pull::Slider(which)))
                    .child(range(x, skin)),
            )
    }

    /// A list to choose from under a box, in the colors of the web window's options.
    pub fn list_menu(
        &self,
        names: &[String],
        hover: usize,
        look: ListLook,
        skin: &Skin,
        cx: &mut Context<Self>,
        pick: impl Fn(&mut Self, usize, &mut Context<Self>) + Clone + 'static,
    ) -> impl IntoElement {
        let (back, front) = (skin.color("list"), skin.color("hot-text"));
        let ListLook { below, font, line } = look;
        // At the box's top left corner: there the list hangs from, `below` lower.
        div().absolute().top_0().left_0().size_0().child(
            gpui_kit::deferred(
                gpui_kit::anchored().offset(point(px(0.), px(below))).snap_to_window().child(
                    div()
                        .id("list-menu")
                        .flex()
                        .flex_col()
                        .bg(back)
                        .border_1()
                        .border_color(front)
                        .occlude()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.menu = None;
                            cx.notify();
                        }))
                        .children(names.iter().enumerate().map(|(i, name)| {
                            let lit = i == hover;
                            let pick = pick.clone();
                            div()
                                .id(i)
                                .h(px(line + 6.))
                                .px(px(6.))
                                .flex()
                                .items_center()
                                .when(lit, |e| e.bg(front))
                                .cursor_pointer()
                                .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                                    if *on {
                                        if let Some(menu) = &mut this.menu {
                                            if menu.hover() != i {
                                                menu.set_hover(i);
                                                cx.notify();
                                            }
                                        }
                                    }
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.menu = None;
                                    pick(this, i, cx);
                                }))
                                .child(text(name.to_uppercase(), font, line, if lit { back } else { front }))
                        })),
                ),
            )
            .with_priority(3),
        )
    }
}

/// A range input as the settings draw it: a groove 8 px high in the middle of the box, dark inset along
/// its top and left over a light one along its bottom and right, and a steel cap `x` px in with the light
/// in it, in a black ring.
fn range(x: f32, skin: &Skin) -> impl IntoElement {
    let (track, dark, light) = (skin.color("track"), skin.color("track-dark"), skin.color("track-light"));
    let accent = skin.color("accent");
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, (), window: &mut Window, _| {
            let (x0, w) = (f32::from(b.origin.x), f32::from(b.size.width));
            let y0 = f32::from(b.origin.y) + ((f32::from(b.size.height) - 8.) / 2.).round();
            let rect = |window: &mut Window, x: f32, y: f32, ww: f32, hh: f32, color: Hsla| {
                window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(ww), px(hh))), color));
            };
            rect(window, x0, y0, w, 8., track.into());
            rect(window, x0, y0 + 6., w, 2., light.into());
            rect(window, x0 + w - 2., y0, 2., 8., light.into());
            rect(window, x0, y0, w, 2., dark.into());
            rect(window, x0, y0, 2., 8., dark.into());
            let (cx0, cy0) = (x0 + x, y0 - 6.);
            rect(window, cx0 - 2., cy0 - 2., 16., 24., rgba(EDGE).into());
            rect(window, cx0, cy0, 12., 20., rgba(0x87827d).into());
            rect(window, cx0 + 4., cy0 + 6., 4., 8., accent.into());
            rect(window, cx0, cy0 + 18., 12., 2., rgba(0x3d3a37).into());
            rect(window, cx0 + 10., cy0, 2., 20., rgba(0x3d3a37).into());
            rect(window, cx0, cy0, 12., 2., rgba(0xd3cfcb).into());
            rect(window, cx0, cy0, 2., 20., rgba(0xd3cfcb).into());
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A section: its heading in spaced capitals over a dark line.
fn section(title: &str, skin: &Skin) -> Div {
    div().flex().flex_col().child(
        div()
            .flex()
            .pb(px(6.))
            .mb(px(14.))
            .border_b_2()
            .border_color(rgba(EDGE))
            .text_size(px(16.))
            .line_height(px(16.))
            .text_color(skin.color("text"))
            .child(label_spaced(title.to_uppercase(), 2.)),
    )
}

/// A paragraph: `p` of the settings, 7 px below what is above it.
fn para(window: &mut Window, content: &str, width: f32, color: impl Into<Hsla>) -> Div {
    lines(window, content, width, color).mt(px(7.))
}

/// Words broken into lines `width` wide, as the browser breaks them at spaces.
fn lines(window: &mut Window, content: &str, width: f32, color: impl Into<Hsla>) -> Div {
    let color = color.into();
    div()
        .flex()
        .flex_col()
        .children(wrap(window, content, 12., width).into_iter().map(move |line| text(line, 12., 17., color)))
}

fn wrap(window: &mut Window, content: &str, font: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in content.split(' ') {
        let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if !line.is_empty() && crate::glyph::width(window, &candidate, font) > width + 0.01 {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = candidate;
        }
    }
    lines.push(line);
    lines
}

/// The two steel rings around a picker: CSS `box-shadow: 0 0 0 2px #10110f, 0 0 0 4px #4e4a46`.
fn ringed<E: ParentElement + Styled>(element: E) -> E {
    element
        .child(div().absolute().top(px(-4.)).left(px(-4.)).right(px(-4.)).bottom(px(-4.)).bg(rgba(RIM)))
        .child(div().absolute().top(px(-2.)).left(px(-2.)).right(px(-2.)).bottom(px(-2.)).bg(rgba(EDGE)))
}

/// A box that writes down where its parent lies, for the hand.
fn remember(boxes: Boxes, pull: Pull) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, (), _, _| {
            let mut boxes = boxes.borrow_mut();
            boxes.retain(|(p, _)| *p != pull);
            boxes.push((pull.clone(), b));
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A small LCD: a list, a field or the hotkey. A list has its arrow at the right.
fn lcd_box(
    id: impl Into<gpui_kit::ElementId>,
    content: String,
    color: Rgba,
    arrow: bool,
    skin: &Skin,
) -> Stateful<Div> {
    let arrow_color = skin.color("lcd-text");
    let [r, g, b] = [arrow_color.r, arrow_color.g, arrow_color.b].map(|c| (c * 255.).round() as u8);
    framed("lcd-bezel", "lcd-bezel", Pad(0., if arrow { 24. } else { 4. }, 0., 4.))
        .id(id)
        .h(px(32.))
        .flex()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(text(content.to_uppercase(), 13., 14., color).text_ellipsis()),
        )
        .when(arrow, |e| {
            e.child(art(Art::Chevron([r, g, b])).absolute().right(px(12.)).top(px(9.)).w(px(14.)).h(px(14.)))
        })
}

/// A switch with its words: a lit button saying ON, or a dark one saying OFF.
fn check(window: &mut Window, words: &str, on: bool, width: f32, skin: &Skin) -> Div {
    let room = width - 58. - 12.;
    let lines = wrap(window, words, 13., room);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .cursor_pointer()
        .child(
            div()
                .flex()
                .flex_col()
                .children(lines.into_iter().map(|l| text(l, 13., 16., skin.color("text")))),
        )
        .child(
            framed(if on { "button-lit" } else { "button" }, "button", Pad::NONE)
                .flex_none()
                .w(px(58.))
                .h(px(26.))
                .flex()
                .justify_center()
                .child(text(
                    if on { "ON" } else { "OFF" },
                    13.,
                    10.,
                    if on { skin.color("text") } else { skin.color("button-text") },
                )),
        )
}

/// A button of the settings: brighter under the hand, faded while it can do nothing.
fn settings_button(id: &'static str, words: &str, off: bool, hovered: bool, skin: &Skin) -> Stateful<Div> {
    let face = if hovered && !off { "button-hover" } else { "button" };
    framed(face, "button", Pad::sym(0., 6.))
        .id(id)
        .flex_none()
        .h(px(30.))
        .flex()
        .items_center()
        .when(off, |e| e.opacity(0.45))
        .when(!off, |e| e.cursor_pointer().active(|s| s.top(px(2.))))
        .child(text(words.to_uppercase(), 13., 10., skin.color("button-text")))
}

/// The DOM `code` of a key GPUI names, for the hotkey.
fn key_code(key: &str) -> Option<String> {
    let mut chars = key.chars();
    let first = chars.next()?;
    let single = chars.next().is_none();
    Some(match key {
        _ if single && first.is_ascii_alphabetic() => format!("Key{}", first.to_ascii_uppercase()),
        _ if single && first.is_ascii_digit() => format!("Digit{first}"),
        "up" | "down" | "left" | "right" => {
            let mut name = key.to_owned();
            name[..1].make_ascii_uppercase();
            format!("Arrow{name}")
        }
        "space" => "Space".into(),
        "enter" => "Enter".into(),
        "tab" => "Tab".into(),
        "backspace" => "Backspace".into(),
        "delete" => "Delete".into(),
        "insert" => "Insert".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        "control" | "alt" | "shift" | "platform" | "function" | "escape" => return None,
        _ if first == 'f' && key[1..].parse::<u8>().is_ok() => format!("F{}", &key[1..]),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::key_code;

    #[test]
    fn keys_get_the_codes_the_web_window_sent() {
        assert_eq!(key_code("j").as_deref(), Some("KeyJ"));
        assert_eq!(key_code("1").as_deref(), Some("Digit1"));
        assert_eq!(key_code("up").as_deref(), Some("ArrowUp"));
        assert_eq!(key_code("f9").as_deref(), Some("F9"));
        assert_eq!(key_code("shift"), None);
    }
}
