//! The mixer window, after the web window's `App.svelte`.

use crate::ui::KeepHand;
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::{
    deferred, div, prelude::FluentBuilder, px, Context, InteractiveElement, IntoElement, MouseButton,
    MouseMoveEvent, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Window,
};
use stentor_core::Effects;

use crate::art::{art, Art, Gallery};
use crate::model::{Backend, Model};
use crate::skin::Skin;
use crate::ui::{framed, text, Pad};
use crate::{backdrop, channel, effects, master, shot};

/// A list open under its box, with the row under the hand.
#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    /// The output in the title.
    Device(usize),
    /// The device the mixer opens on, in the settings.
    Opens(usize),
    /// A program's role in the ducking list.
    Role(String, usize),
}

impl Menu {
    pub fn hover(&self) -> usize {
        match self {
            Menu::Device(i) | Menu::Opens(i) | Menu::Role(_, i) => *i,
        }
    }

    pub fn set_hover(&mut self, to: usize) {
        match self {
            Menu::Device(i) | Menu::Opens(i) | Menu::Role(_, i) => *i = to,
        }
    }

    pub fn device(&self) -> Option<usize> {
        match self {
            Menu::Device(i) => Some(*i),
            _ => None,
        }
    }

    pub fn opens(&self) -> Option<usize> {
        match self {
            Menu::Opens(i) => Some(*i),
            _ => None,
        }
    }

    pub fn role(&self, program: &str) -> Option<usize> {
        match self {
            Menu::Role(id, i) if id == program => Some(*i),
            _ => None,
        }
    }
}

pub struct Stentor {
    pub model: Model,
    pub backend: Box<dyn Backend>,
    /// The program the effects below act on.
    pub chosen: Option<String>,
    /// The hand has priority: while it moves, effects from the engine are old.
    pub held: Option<(String, Effects)>,
    pub channels: ScrollHandle,
    pub hand: crate::hand::Hand,
    /// The button under the hand that brightens.
    pub hovered: Option<&'static str>,
    /// The open list, with the row under the hand.
    pub menu: Option<Menu>,
    pub drawer: crate::settings::Drawer,
    /// The window's own focus: keys reach it when nothing inside has the focus.
    focus: gpui_kit::FocusHandle,
    /// Debug: a picture of the window goes here, then the program quits.
    shot: Option<PathBuf>,
    /// The cut of the frame's corners, and the window size and scale it was last cut for.
    corners: (Vec<u32>, Option<(f32, f32, f32)>),
    /// The window's size the window was last asked to take.
    zoom: Option<Option<u16>>,
}

impl Stentor {
    pub fn new(model: Model, backend: Box<dyn Backend>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let shot =
            cfg!(debug_assertions).then(|| std::env::var_os("STENTOR_SHOT")).flatten().map(PathBuf::from);
        if let Some(path) = shot.clone() {
            cx.spawn_in(window, async move |_, cx| {
                let after =
                    std::env::var("STENTOR_SHOT_AFTER").ok().and_then(|v| v.parse().ok()).unwrap_or(1500);
                cx.background_executor().timer(Duration::from_millis(after)).await;
                let _ = cx.update(|window, cx| {
                    match shot::save(window, &path) {
                        Ok((w, h)) => println!("shot {w}x{h} {}", path.display()),
                        Err(e) => eprintln!("shot failed: {e}"),
                    }
                    cx.quit();
                });
            })
            .detach();
        }
        let mut this = Self {
            model,
            backend,
            chosen: None,
            held: None,
            channels: ScrollHandle::new(),
            hand: Default::default(),
            hovered: None,
            menu: None,
            drawer: Default::default(),
            focus: cx.focus_handle(),
            corners: (crate::shape::corner_cut(&cx.global::<Gallery>().skin), None),
            zoom: None,
            shot,
        };
        window.focus(&this.focus, cx);
        this.drawer_setup(window, cx);
        this
    }

    /// The program the effects act on: the chosen one, or the first.
    pub fn selected(&self) -> Option<&stentor_audio::ProgramState> {
        let programs = &self.model.mixer.programs;
        self.chosen.as_ref().and_then(|id| programs.iter().find(|p| &p.id == id)).or(programs.first())
    }

    /// The effects shown: those under the hand, or the engine's.
    pub fn effects(&self) -> Effects {
        match (self.selected(), &self.held) {
            (Some(p), Some((id, fx))) if &p.id == id => *fx,
            (Some(p), _) => p.effects,
            (None, _) => Effects::default(),
        }
    }

    fn notice(&self) -> Option<String> {
        let prefs = &self.model.prefs;
        self.model.notice.clone().or_else(|| prefs.hotkey_problem.clone().filter(|_| !prefs.open)).or_else(
            || {
                let p = self.model.mixer.programs.iter().find(|p| p.problem.is_some())?;
                Some(format!("{} {}", p.name, p.problem.as_deref().unwrap_or_default()))
            },
        )
    }

    /// Icons arrive once per program.
    fn load_icons(&self, cx: &mut Context<Self>) {
        let missing: Vec<String> = {
            let gallery = cx.global::<Gallery>();
            self.model
                .mixer
                .programs
                .iter()
                .filter(|p| !gallery.has_icon(&p.id))
                .map(|p| p.id.clone())
                .collect()
        };
        for id in missing {
            let icon = self.backend.icon(&id);
            cx.global_mut::<Gallery>().add_icon(&id, icon);
        }
    }
}

/// The hand's moves and its letting go, wherever in the window they happen: a held fader or knob follows
/// the hand over the drawer and the master bay too, which take the hover from the parts below them.
fn hand_everywhere(view: gpui_kit::Entity<Stentor>) -> impl IntoElement {
    gpui_kit::canvas(
        |_, _, _| {},
        move |_, (), window: &mut Window, _| {
            let moves = view.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != gpui_kit::DispatchPhase::Capture {
                    return;
                }
                moves.update(cx, |this, cx| {
                    if !this.drawer_moves(e.position, e.modifiers.shift, cx) {
                        this.hand_moves(e.position, e.modifiers, cx);
                    }
                });
            });
            let ups = view.clone();
            window.on_mouse_event(move |e: &gpui_kit::MouseUpEvent, phase, _, cx| {
                if phase != gpui_kit::DispatchPhase::Capture || e.button != MouseButton::Left {
                    return;
                }
                ups.update(cx, |this, cx| {
                    if !this.drawer_up(cx) {
                        this.hand_up(cx);
                    }
                });
            });
        },
    )
    .absolute()
    .size_0()
}

/// Windows this low show the mixer alone; the effects keep working.
const LOW: f32 = 800.;

impl Render for Stentor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The main color changed: the skin is drawn again in it.
        if cx.global::<Gallery>().skin.main != self.model.prefs.color {
            let skin = Skin::new(self.model.prefs.color);
            cx.global_mut::<Gallery>().set_skin(skin, window);
        }
        cx.global_mut::<Gallery>().next_frame(window);
        self.load_icons(cx);
        let targets: Vec<_> = self
            .model
            .mixer
            .programs
            .iter()
            .map(|p| crate::hand::Target::Program(p.id.clone()))
            .chain([crate::hand::Target::Master, crate::hand::Target::Graph])
            .chain([crate::hand::Dial::Balance, crate::hand::Dial::Pitch].map(crate::hand::Target::Dial))
            .chain((0..stentor_core::BANDS).map(crate::hand::Target::Band))
            .collect();
        self.hand.ensure_focus(targets, cx);
        // Keys keep reaching the window after a field lets the focus go.
        if window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        let skin = cx.global::<Gallery>().skin.clone();
        let size = window.viewport_size();
        // The snapshots compare the whole rectangle with the web window's.
        let shape = (f32::from(size.width), f32::from(size.height), window.scale_factor());
        if self.shot.is_none() && self.corners.1 != Some(shape) {
            if let Some(hwnd) = shot::hwnd(window) {
                crate::shape::follow_size(hwnd, &self.corners.0, shape.2);
                self.corners.1 = Some(shape);
            }
        }
        if self.zoom != Some(self.model.prefs.zoom) {
            if let Some(hwnd) = shot::hwnd(window) {
                crate::zoom::choose(self.model.prefs.zoom);
                crate::zoom::refresh(hwnd);
                self.zoom = Some(self.model.prefs.zoom);
            }
        }
        let low = f32::from(size.height) < LOW;

        let root = div()
            .id("win")
            .size_full()
            .relative()
            .font_family("Silkscreen")
            .track_focus(&self.focus)
            // The web window was a drag region all over: the hand moves the window wherever no control
            // keeps it. Windows moves it: `start_window_move` does nothing there in GPUI 0.3.
            .window_control_area(gpui_kit::WindowControlArea::Drag)
            .on_key_down(cx.listener(|this, e: &gpui_kit::KeyDownEvent, _, cx| {
                // Ctrl+Z takes the last change back, Ctrl+Shift+Z or Ctrl+Y takes it again.
                let k = &e.keystroke;
                if k.modifiers.control && !k.modifiers.alt && (k.key == "z" || k.key == "y") {
                    let again = k.key == "y" || k.modifiers.shift;
                    let done = if again {
                        this.backend.redo(&mut this.model)
                    } else {
                        this.backend.undo(&mut this.model)
                    };
                    if done {
                        // What the hand held is old now.
                        this.held = None;
                        this.drawer.typed = None;
                        cx.notify();
                    }
                    return;
                }
                // Esc closes the settings, unless the hotkey is listening for it.
                if e.keystroke.key == "escape" && this.model.prefs.open && !this.model.prefs.recording {
                    this.open_settings(false, cx);
                }
            }))
            .child(hand_everywhere(cx.entity()));
        let drawer = self.drawer(&skin, window, cx);
        // The web snapshots show the dark canvas of Chromium through the see-through window.
        let root = if self.shot.is_some() { root.bg(gpui_kit::rgb(0x121212)) } else { root };
        root.children(backdrop::backdrop(size))
            .child(
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .flex_col()
                    .pr(px(56.))
                    .pb(px(56.))
                    .pl(px(56.))
                    .child(self.upper(&skin, window, cx))
                    .when(!low, |win| win.child(divider()).child(effects::effects(self, &skin, cx))),
            )
            // Its last hoses bend over the divider, so the bay lies above it.
            .child(deferred(master::bay(self, &skin, low, cx)).with_priority(1))
            .when_some(drawer, |root, drawer| root.child(deferred(drawer).with_priority(2)))
    }
}

impl Stentor {
    /// The mixer: from the top edge down to the divider.
    fn upper(&self, skin: &Skin, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let notice = self.notice();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(52.))
            .pl(px(160.))
            .ml(px(-56.))
            .relative()
            .child(self.title(skin, window, cx))
            .when_some(notice, |upper, notice| {
                upper.child(
                    text(notice.to_uppercase(), 8., 10., gpui_kit::rgb(0xffb03a)).ml(px(56.)).flex_none(),
                )
            })
            .child(
                framed("fx-bay", "fx-bay", Pad::NONE)
                    .keep_hand()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .ml(px(56.))
                    .child(channel::channels(self, skin, cx)),
            )
    }

    fn title(&self, skin: &Skin, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mixer = &self.model.mixer;
        let device = match &mixer.chosen {
            None => "WINDOWS DEFAULT".to_owned(),
            Some(id) => {
                mixer.devices.iter().find(|d| &d.id == id).map_or_else(String::new, |d| d.name.to_uppercase())
            }
        };
        // The list is as wide as its longest entry, as the web window's select was.
        let longest = std::iter::once("WINDOWS DEFAULT".to_owned())
            .chain(mixer.devices.iter().map(|d| d.name.to_uppercase()))
            .map(|name| crate::glyph::width(window, &name, 16.))
            .fold(0., f32::max);
        let open = self.model.prefs.open;
        let names: Vec<String> = std::iter::once("WINDOWS DEFAULT".to_owned())
            .chain(mixer.devices.iter().map(|d| d.name.to_uppercase()))
            .collect();
        let current = mixer
            .chosen
            .as_ref()
            .and_then(|id| mixer.devices.iter().position(|d| &d.id == id))
            .map_or(0, |i| i + 1);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(32.))
            .ml(px(56.))
            .child(logo(skin))
            .child(
                framed("lcd-bezel", "lcd-bezel", Pad::sym(0., 6.))
                    .keep_hand()
                    .id("device")
                    .relative()
                    .h(px(26.))
                    .min_w_0()
                    .max_w(px(320.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.menu = match this.menu {
                            Some(Menu::Device(_)) => None,
                            _ => Some(Menu::Device(current)),
                        };
                        cx.notify();
                    }))
                    .when_some(self.menu.as_ref().and_then(Menu::device), |e, hover| {
                        e.child(self.list_menu(
                            &names,
                            hover,
                            crate::settings::ListLook { below: 26., font: 16., line: 14. },
                            skin,
                            cx,
                            |this, i, cx| {
                                let device = i
                                    .checked_sub(1)
                                    .and_then(|d| this.model.mixer.devices.get(d))
                                    .map(|d| d.id.clone());
                                this.backend.select_device(&mut this.model, device);
                                cx.notify();
                            },
                        ))
                    })
                    .child(
                        div()
                            .w(px(longest + crate::glyph::SELECT_EXTRA))
                            .max_w(px(300.))
                            .min_w_0()
                            .h(px(14.))
                            .overflow_hidden()
                            .child(text(device, 16., 14., skin.color("lcd-text"))),
                    ),
            )
            .child(div().flex_1().self_stretch())
            .child(
                title_button(
                    "settings",
                    if open { "title-button-pressed" } else { "title-button" },
                    Glyph::Gear,
                    self.hovered == Some("settings"),
                    skin,
                )
                .on_hover(cx.listener(|this, on: &bool, _, cx| this.hover("settings", *on, cx)))
                .on_click(cx.listener(|this, _, _, cx| {
                    let open = !this.model.prefs.open;
                    this.open_settings(open, cx);
                    cx.notify();
                })),
            )
            .child(
                title_button("hide", "title-button", Glyph::Close, self.hovered == Some("hide"), skin)
                    .on_hover(cx.listener(|this, on: &bool, _, cx| this.hover("hide", *on, cx)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.backend.hide(&mut this.model);
                        cx.notify();
                    })),
            )
    }

    pub fn hover(&mut self, id: &'static str, on: bool, cx: &mut Context<Self>) {
        let next = if on { Some(id) } else { self.hovered.filter(|h| *h != id) };
        if next != self.hovered {
            self.hovered = next;
            cx.notify();
        }
    }
}

/// `STENTOR` with 2 px between the letters: GPUI has no letter spacing, so each letter is set alone.
fn logo(skin: &Skin) -> impl IntoElement {
    div()
        .flex()
        .mr(px(10.))
        .h(px(24.))
        .children("STENTOR".chars().map(|c| text(c.to_string(), 24., 24., skin.color("text")).mr(px(2.))))
}

#[derive(Clone, Copy)]
enum Glyph {
    Gear,
    Close,
}

/// A title button: brighter under the hand, 2 px lower while pressed.
fn title_button(
    id: &'static str,
    bitmap: &'static str,
    glyph: Glyph,
    hovered: bool,
    skin: &Skin,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let (grid, size): (&[&str], f32) = match glyph {
        Glyph::Gear => (&GEAR, 12.),
        Glyph::Close => (&CLOSE, 8.),
    };
    let color = skin.color("text");
    let color = if hovered {
        let k = crate::art::BRIGHT;
        let bright = |c: f32| ((c * 255. * k).round().min(255.)) / 255.;
        gpui_kit::Rgba { r: bright(color.r), g: bright(color.g), b: bright(color.b), a: color.a }
    } else {
        color
    };
    let face = if hovered { Art::Bright(bitmap) } else { Art::Stretch(bitmap) };
    div()
        .id(id)
        .relative()
        .w(px(32.))
        .h(px(28.))
        .keep_hand()
        .cursor_pointer()
        .active(|s| s.top(px(2.)))
        .flex()
        .items_center()
        .justify_center()
        .child(art(face).absolute().top_0().left_0().size_full())
        .child(crate::glyph::glyph(grid, size, 16., color))
}

/// A gear, pixel by pixel: eight teeth, a ring and a hole (the web window's SVG, 12 × 12).
const GEAR: [&str; 12] = [
    ".....##.....",
    ".##..##..##.",
    ".##.####.##.",
    "...######...",
    "..###..###..",
    "####....####",
    "####....####",
    "..###..###..",
    "...######...",
    ".##.####.##.",
    ".##..##..##.",
    ".....##.....",
];

/// The hide button's cross, 8 × 8.
const CLOSE: [&str; 8] =
    ["........", ".#....#.", "..#..#..", "...##...", "...##...", "..#..#..", ".#....#.", "........"];

/// Runs over the side edges of the frame and plugs into them with its end caps. The bitmaps' top two rows
/// are the dark outline of the render: this pipe lies inside the window, so they are cut off.
fn divider() -> impl IntoElement {
    let piece = |name: &'static str, tile: (i32, i32), repeat: bool| {
        art(Art::Tile { name, tile, at: (0, -4), repeat: (repeat, false) }).absolute().top(px(4.)).h(px(48.))
    };
    div()
        .relative()
        .flex_none()
        .h(px(56.))
        .mt(px(8.))
        .mx(px(-56.))
        .child(piece("divider", (256, 56), true).left(px(64.)).right(px(64.)))
        .child(piece("divider-cap-l", (64, 56), false).left_0().w(px(64.)))
        .child(piece("divider-cap-r", (64, 56), false).right_0().w(px(64.)))
}
