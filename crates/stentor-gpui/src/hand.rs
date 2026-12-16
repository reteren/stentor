//! What the hand does to the faders and the channels: drag, wheel, keys, double click and pan, after
//! `SkinChannel.svelte`, `MasterBay.svelte` and `App.svelte`. The rules themselves live in `stentor_core`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{
    px, Bounds, Context, FocusHandle, KeyDownEvent, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent,
    Window,
};
use stentor_core::{fader_drag, fader_step, Effects, Wheel, FADER_MAX};

use crate::effects::{freq_of, gain_of, x_of, y_of};

use crate::view::Stentor;

/// What the hand can take: a program's fader, the device's master, a knob, a band's slider or a point of
/// the equalizer's graph.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Program(String),
    Master,
    Dial(Dial),
    Band(usize),
    /// The graph; held, the point the hand took.
    Graph,
}

/// A band's gain reaches this far up and down, in dB.
const MAX_GAIN_DB: f32 = 18.;

impl Target {
    /// A name for the element that takes it.
    pub fn element_id(&self) -> gpui_kit::SharedString {
        match self {
            Target::Program(id) => format!("slot-{id}").into(),
            Target::Master => "slot-master".into(),
            Target::Dial(dial) => format!("dial-{dial:?}").into(),
            Target::Band(i) => format!("band-{i}").into(),
            Target::Graph => "graph".into(),
        }
    }
}

/// The knobs under the equalizer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dial {
    Balance,
    Pitch,
}

impl Dial {
    /// Lowest, highest and the step.
    fn range(self) -> (f32, f32, f32) {
        match self {
            Dial::Balance => (-1., 1., 0.05),
            Dial::Pitch => (-12., 12., 1.),
        }
    }

    fn get(self, fx: &Effects) -> f32 {
        match self {
            Dial::Balance => fx.balance,
            Dial::Pitch => fx.pitch,
        }
    }
}

/// Whatever is under the hand and where the hand took it: `value` is the volume, the knob's value or the
/// band's gain then.
struct Grab {
    target: Target,
    y: f32,
    value: f32,
    /// The point of the graph.
    point: Option<usize>,
}

/// The volume the hand set last. While it moves and a moment after, the engine's volumes are older.
struct Held {
    target: Target,
    volume: f32,
    until: Option<Instant>,
}

/// Dragging the empty parts of the channels scrolls them, like a hand on a long desk; dragging the scroll
/// bar's thumb scrolls them the other way, faster.
struct Pan {
    x: f32,
    left: f32,
    moved: bool,
    /// Pixels of scroll for a pixel of the hand's move.
    rate: f32,
}

#[derive(Default)]
pub struct Hand {
    grab: Option<Grab>,
    held: Option<Held>,
    pan: Option<Pan>,
    wheel: Wheel,
    started: Option<Instant>,
    /// Where every slot, knob and the graph lay when last painted; for slots, their inside.
    pub boxes: Rc<RefCell<HashMap<Target, Bounds<Pixels>>>>,
    focus: HashMap<Target, FocusHandle>,
    /// The point of the graph under the hand.
    pub hover: Option<usize>,
    /// Counts changes of the effects, so a late timer knows it is late.
    settle: u64,
}

/// How long the hand's volume outlives the hand.
const AFTER: Duration = Duration::from_millis(400);
const AFTER_MASTER: Duration = Duration::from_millis(300);

/// Chromium counts 100 pixels for a notch of the wheel, which Windows reports as three lines.
const NOTCH: f32 = 100.;

impl Hand {
    /// Every fader gets a focus handle before it is built, so that it can take keys.
    pub fn ensure_focus(&mut self, targets: impl IntoIterator<Item = Target>, cx: &mut Context<Stentor>) {
        for target in targets {
            self.focus.entry(target).or_insert_with(|| cx.focus_handle());
        }
    }

    pub fn focus_handle(&self, target: &Target) -> Option<FocusHandle> {
        self.focus.get(target).cloned()
    }

    /// The volume to show for a fader: the hand's while it holds it, else the engine's.
    pub fn volume(&self, target: &Target, engine: f32) -> f32 {
        match &self.held {
            Some(held) if &held.target == target && held.until.is_none_or(|t| Instant::now() < t) => {
                held.volume
            }
            _ => engine,
        }
    }

    pub fn panning(&self) -> bool {
        self.pan.as_ref().is_some_and(|p| p.moved)
    }

    fn millis(&mut self) -> f64 {
        let start = *self.started.get_or_insert_with(Instant::now);
        start.elapsed().as_secs_f64() * 1000.
    }
}

/// The wheel's turn in Chromium's pixels, positive down.
fn wheel_y(delta: ScrollDelta) -> f32 {
    match delta {
        ScrollDelta::Lines(lines) => -lines.y * NOTCH / 3.,
        ScrollDelta::Pixels(pixels) => -f32::from(pixels.y),
    }
}

impl Stentor {
    fn engine_volume(&self, target: &Target) -> f32 {
        match target {
            Target::Program(id) => {
                self.model.mixer.programs.iter().find(|p| &p.id == id).map_or(0., |p| p.volume)
            }
            Target::Master => self.model.master.map_or(0., |m| m.volume),
            _ => 0.,
        }
    }

    /// Another program for the effects: what was just changed on the last one must not get lost.
    pub fn choose(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some((held, fx)) = self.held.take_if(|(held, _)| held != id) {
            self.backend.set_effects(&mut self.model, &held, fx, true);
        }
        self.chosen = Some(id.to_owned());
        cx.notify();
    }

    /// Changes the effects of the selected program. They are sent at once and kept when the hand rests.
    pub fn change_effects(&mut self, change: impl FnOnce(&mut Effects), cx: &mut Context<Self>) {
        let Some(id) = self.selected().map(|p| p.id.clone()) else {
            return;
        };
        let mut fx = self.effects();
        change(&mut fx);
        if fx == self.effects() {
            return;
        }
        self.held = Some((id.clone(), fx));
        self.backend.set_effects(&mut self.model, &id, fx, false);
        self.hand.settle += 1;
        let settle = self.hand.settle;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let kept = this.update(cx, |this, _| {
                let Some((id, fx)) = this.held.clone().filter(|_| this.hand.settle == settle) else {
                    return false;
                };
                this.backend.set_effects(&mut this.model, &id, fx, true);
                true
            });
            if !matches!(kept, Ok(true)) {
                return;
            }
            // The engine's word counts again a moment later.
            cx.background_executor().timer(Duration::from_millis(200)).await;
            let _ = this.update(cx, |this, cx| {
                if this.hand.settle == settle {
                    this.held = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn set_dial(&mut self, dial: Dial, value: f32, cx: &mut Context<Self>) {
        let (min, max, step) = dial.range();
        let value = ((value / step).round() * step).clamp(min, max);
        self.change_effects(
            |fx| match dial {
                Dial::Balance => fx.balance = value,
                Dial::Pitch => fx.pitch = value,
            },
            cx,
        );
    }

    fn set_gain(&mut self, band: usize, gain: f32, cx: &mut Context<Self>) {
        let gain = gain.round().clamp(-MAX_GAIN_DB, MAX_GAIN_DB);
        self.change_effects(|fx| fx.bands[band].gain = gain, cx);
    }

    /// The point of the graph within 7 skin pixels of `position`, the nearest.
    fn nearest(&self, position: Point<Pixels>) -> Option<usize> {
        let area = *self.hand.boxes.borrow().get(&Target::Graph)?;
        let (x, y) = graph_pixel(area, position);
        let fx = self.effects();
        let mut best = None;
        let mut distance = 7.;
        for (i, band) in fx.bands.iter().enumerate() {
            let d = (x_of(band.freq) - x).hypot(y_of(band.gain) - y);
            if d < distance {
                best = Some(i);
                distance = d;
            }
        }
        best
    }

    /// The hand pressed on a knob, a band's slider or the graph.
    pub fn take(
        &mut self,
        target: Target,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fx = self.effects();
        let (value, point) = match &target {
            Target::Dial(dial) => (dial.get(&fx), None),
            Target::Band(i) => (fx.bands[*i].gain, None),
            Target::Graph => match self.nearest(position) {
                Some(i) => (0., Some(i)),
                None => return,
            },
            _ => return,
        };
        if let Some(focus) = self.hand.focus_handle(&target) {
            window.focus(&focus, cx);
        }
        self.hand.grab = Some(Grab { target, y: f32::from(position.y), value, point });
        cx.notify();
    }

    /// A double click: a band's slider or the point under the hand back to 0 dB.
    pub fn flatten(&mut self, target: Target, position: Point<Pixels>, cx: &mut Context<Self>) {
        match target {
            Target::Band(i) => self.set_gain(i, 0., cx),
            Target::Graph => {
                if let Some(i) = self.nearest(position) {
                    self.change_effects(|fx| fx.bands[i].gain = 0., cx);
                }
            }
            _ => {}
        }
    }

    /// The hand moves over the graph without holding anything.
    pub fn graph_hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.hand.grab.is_some() {
            return;
        }
        let hover = self.nearest(position);
        if hover != self.hand.hover {
            self.hand.hover = hover;
            cx.notify();
        }
    }

    pub fn graph_leave(&mut self, cx: &mut Context<Self>) {
        if self.hand.hover.take().is_some() {
            cx.notify();
        }
    }

    /// The point the hand holds on the graph.
    pub fn held_point(&self) -> Option<usize> {
        self.hand.grab.as_ref().and_then(|g| g.point)
    }

    /// The wheel over a knob or a band's slider: one step a notch.
    pub fn step_wheel(&mut self, target: Target, event: &ScrollEvent, cx: &mut Context<Self>) {
        let sign = wheel_y(event.delta).signum();
        if sign == 0. {
            return;
        }
        let fx = self.effects();
        match target {
            Target::Dial(dial) => self.set_dial(dial, dial.get(&fx) - sign * dial.range().2, cx),
            Target::Band(i) => self.set_gain(i, fx.bands[i].gain - sign, cx),
            _ => {}
        }
    }

    /// Keys on a focused knob or band's slider. Returns whether it took the key.
    pub fn step_key(&mut self, target: Target, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let fx = self.effects();
        let key = event.keystroke.key.as_str();
        match target {
            Target::Dial(dial) => {
                let (min, max, step) = dial.range();
                let value = dial.get(&fx);
                let next = match key {
                    "up" | "right" => value + step,
                    "down" | "left" => value - step,
                    "home" => min,
                    "end" => max,
                    _ => return false,
                };
                self.set_dial(dial, next, cx);
            }
            Target::Band(i) => {
                let by = match key {
                    "up" | "right" => 1.,
                    "down" | "left" => -1.,
                    "pageup" => 3.,
                    "pagedown" => -3.,
                    _ => return false,
                };
                self.set_gain(i, fx.bands[i].gain + by, cx);
            }
            _ => return false,
        }
        true
    }

    pub fn shown_volume(&self, target: &Target) -> f32 {
        self.hand.volume(target, self.engine_volume(target))
    }

    /// Sends a volume and keeps it on screen; `letting_go` starts the moment after which the engine
    /// speaks again.
    fn set(&mut self, target: &Target, volume: f32, letting_go: bool, cx: &mut Context<Self>) {
        let after = if *target == Target::Master { AFTER_MASTER } else { AFTER };
        let until = letting_go.then(|| Instant::now() + after);
        self.hand.held = Some(Held { target: target.clone(), volume, until });
        match target {
            Target::Program(id) => self.backend.set_volume(&mut self.model, id, volume),
            Target::Master => {
                let muted = self.model.master.is_some_and(|m| m.muted);
                self.backend.set_master(&mut self.model, volume, muted);
            }
            _ => {}
        }
        if letting_go {
            self.redraw_after(after, cx);
        }
        cx.notify();
    }

    fn redraw_after(&self, after: Duration, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub fn fader_down(
        &mut self,
        target: Target,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Target::Program(id) = &target {
            self.choose(&id.clone(), cx);
        }
        if let Some(focus) = self.hand.focus_handle(&target) {
            window.focus(&focus, cx);
        }
        let value = self.shown_volume(&target);
        self.hand.grab = Some(Grab { target, y: f32::from(position.y), value, point: None });
        cx.notify();
    }

    /// The hand moved anywhere in the window.
    pub fn hand_moves(&mut self, position: Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        if let Some(grab) = &self.hand.grab {
            let area = self.hand.boxes.borrow().get(&grab.target).copied();
            let height = area.map_or(1., |b| f32::from(b.size.height)).max(1.);
            let pixels = grab.y - f32::from(position.y);
            let (target, value, point) = (grab.target.clone(), grab.value, grab.point);
            match target {
                Target::Program(_) | Target::Master => {
                    let next = match target {
                        Target::Program(_) => fader_drag(value, pixels / height * FADER_MAX),
                        _ => master_volume(value + pixels / height),
                    };
                    if next != self.shown_volume(&target) {
                        self.set(&target, next, false, cx);
                    }
                }
                // 200 px of travel turn a knob from end to end; Shift is fine control.
                Target::Dial(dial) => {
                    let (min, max, _) = dial.range();
                    let travel = if modifiers.shift { 800. } else { 200. };
                    self.set_dial(dial, value + pixels / travel * (max - min), cx);
                }
                Target::Band(i) => self.set_gain(i, value + pixels / height * MAX_GAIN_DB * 2., cx),
                Target::Graph => {
                    if let (Some(i), Some(area)) = (point, area) {
                        let (x, y) = graph_pixel(area, position);
                        let freq = freq_of(x).round();
                        let gain = (gain_of(y) * 2.).round() / 2.;
                        self.change_effects(|fx| fx.bands[i] = stentor_core::Band { freq, gain }, cx);
                    }
                }
            }
            return;
        }
        if let Some(pan) = &mut self.hand.pan {
            let by = f32::from(position.x) - pan.x;
            if !pan.moved && by.abs() < 4. {
                return;
            }
            pan.moved = true;
            let left = pan.left + by * pan.rate;
            let offset = self.channels.offset();
            let max = f32::from(self.channels.max_offset().x).abs();
            self.channels.set_offset(gpui_kit::point(px(-left.clamp(0., max)), offset.y));
            cx.notify();
        }
    }

    /// The hand let go anywhere in the window.
    pub fn hand_up(&mut self, cx: &mut Context<Self>) {
        if let Some(grab) = self.hand.grab.take() {
            if matches!(grab.target, Target::Program(_) | Target::Master) {
                let volume = self.shown_volume(&grab.target);
                self.set(&grab.target, volume, true, cx);
            } else {
                cx.notify();
            }
        }
        if self.hand.pan.take().is_some() {
            cx.notify();
        }
    }

    pub fn pan_down(&mut self, position: Point<Pixels>) {
        self.hand.pan = Some(Pan {
            x: f32::from(position.x),
            left: -f32::from(self.channels.offset().x),
            moved: false,
            rate: -1.,
        });
    }

    /// A press on the channels' scroll bar: the thumb is taken, the track pages, as in Chromium.
    pub fn bar_down(
        &mut self,
        position: Point<Pixels>,
        bar: stentor_core::ScrollBar,
        x0: f32,
        cx: &mut Context<Self>,
    ) {
        let x = f32::from(position.x);
        match bar.press(x - x0) {
            stentor_core::BarPress::Thumb => {
                self.hand.pan = Some(Pan { x, left: bar.scrolled, moved: true, rate: bar.rate() });
            }
            stentor_core::BarPress::Page(to) => {
                let offset = self.channels.offset();
                self.channels.set_offset(gpui_kit::point(px(-to), offset.y));
            }
        }
        cx.notify();
    }

    /// The wheel over a fader. Returns whether the fader took it.
    pub fn fader_wheel(&mut self, target: Target, event: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        let delta_y = wheel_y(event.delta);
        if event.modifiers.shift || delta_y == 0. {
            return false;
        }
        let volume = self.shown_volume(&target);
        let next = match target {
            Target::Program(_) => {
                let time = self.hand.millis();
                self.hand.wheel.turn(volume, delta_y, time)
            }
            Target::Master => master_volume(volume - delta_y.signum() * 0.02),
            _ => return false,
        };
        if next != volume {
            self.set(&target, next, true, cx);
        }
        true
    }

    /// The wheel over the channels: they scroll sideways.
    pub fn channels_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta_y = wheel_y(event.delta);
        let offset = self.channels.offset();
        let max = f32::from(self.channels.max_offset().x).abs();
        let left = (-f32::from(offset.x) + delta_y).clamp(0., max);
        self.channels.set_offset(gpui_kit::point(px(-left), offset.y));
        cx.notify();
    }

    /// Keys on a focused fader. Returns whether the fader took the key.
    pub fn fader_key(&mut self, target: Target, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let volume = self.shown_volume(&target);
        let by = match event.keystroke.key.as_str() {
            "up" | "right" => Some(0.02),
            "down" | "left" => Some(-0.02),
            "pageup" => Some(0.1),
            "pagedown" => Some(-0.1),
            _ => None,
        };
        let next = match (&target, by, event.keystroke.key.as_str()) {
            (Target::Program(_), Some(by), _) => fader_step(volume, by),
            (Target::Master, Some(by), _) => master_volume(volume + by),
            (Target::Program(_), None, "home") => 0.,
            (Target::Program(id), None, "m") => {
                let id = id.clone();
                let muted = self.model.mixer.programs.iter().find(|p| p.id == id).is_some_and(|p| !p.muted);
                self.backend.set_muted(&mut self.model, &id, muted);
                cx.notify();
                return true;
            }
            _ => return false,
        };
        self.set(&target, next, true, cx);
        true
    }

    /// A double click only ever brings a boosted fader down to 100 %: an accident must never make it loud.
    pub fn fader_double_click(&mut self, target: Target, cx: &mut Context<Self>) {
        if matches!(target, Target::Program(_)) && self.shown_volume(&target) > 1. {
            self.set(&target, 1., true, cx);
        }
    }
}

/// The master fader runs from 0 to 100 % in whole percents.
fn master_volume(volume: f32) -> f32 {
    ((volume * 100.).round() / 100.).clamp(0., 1.)
}

/// Skin pixel of the graph under the hand.
fn graph_pixel(area: Bounds<Pixels>, position: Point<Pixels>) -> (f32, f32) {
    (f32::from(position.x - area.origin.x) / 2., f32::from(position.y - area.origin.y) / 2.)
}
