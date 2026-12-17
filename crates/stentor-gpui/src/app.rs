//! The real Stentor: the engine, the settings file, the tray and the hotkey behind the window. The window
//! comes and goes; this stays for as long as the program runs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use gpui_kit::{
    px, size, AnyWindowHandle, App, AppContext, Bounds, Entity, Global, WindowBackgroundAppearance,
    WindowBounds, WindowOptions,
};
use stentor_audio::{program_name, MasterState, Mixer, MixerEvent, MixerState};
use stentor_core::{load_json, save_json, Color, Ducking, Effects, KeyPress, Settings};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowLongPtrW, IsIconic, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOW,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::art::Gallery;
use crate::autostart::Autostart;
use crate::model::{Backend, Model, Prefs};
use crate::shell::{self, Shell, ShellEvent};
use crate::skin::Skin;
use crate::update;
use crate::view::Stentor;

/// Where the settings and the recovery file live, as in the Tauri version: an update keeps them.
pub const IDENTIFIER: &str = "com.reteren.stentor";
/// Names the autostart entry.
pub const NAME: &str = "Stentor";
/// `stentor.exe --guard <pid> <recovery file>` gives the volumes back when the mixer dies (D-006).
pub const GUARD_FLAG: &str = "--guard";
/// A hidden window is kept this long, so that opening it again is instant. Then it goes, and its memory
/// with it (D-007).
const UNLOAD_AFTER: Duration = Duration::from_secs(60);
/// How often the device's own volume and level are read while the window shows them.
const MASTER_EVERY: Duration = Duration::from_millis(66);

const TRAY_ICON: &[u8] = include_bytes!("../assets/icons/32x32.png");

/// What reaches the app from its threads and from the window.
pub enum Event {
    Shell(ShellEvent),
    Mixer(MixerEvent),
    Master(Option<MasterState>),
    Hide,
    /// A newer Stentor is downloaded: its installer.
    Update(PathBuf),
}

/// For the master thread.
enum MasterCommand {
    /// Read this device, or stop reading.
    Watch(Option<Option<String>>),
    Set(Option<String>, f32, bool),
}

/// The state behind the window, shared by the app and the window's backend.
pub struct Core {
    settings_file: PathBuf,
    recovery_file: PathBuf,
    settings: Settings,
    mixer: Option<Mixer>,
    /// The engine's last state, for a window that opens later.
    shown: MixerState,
    notice: Option<String>,
    guard: Option<Child>,
    shell: Option<Shell>,
    /// The hotkey Windows holds for us.
    registered: Option<String>,
    open: bool,
    recording: bool,
    hotkey_problem: Option<String>,
    master: mpsc::Sender<MasterCommand>,
    events: Sender<Event>,
}

impl Core {
    fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        if let Err(e) = save_json(&self.settings_file, &self.settings) {
            self.notice = Some(format!("Settings could not be saved: {e}"));
        }
    }

    /// A change that goes on. The last one is saved.
    fn keep(&mut self, last: bool, change: impl FnOnce(&mut Settings)) {
        if last {
            self.change_settings(change);
        } else {
            change(&mut self.settings);
        }
    }

    fn with_mixer(&self, action: impl FnOnce(&Mixer)) {
        if let Some(mixer) = &self.mixer {
            action(mixer);
        }
    }

    fn hotkey_works(&self) -> bool {
        self.registered.as_ref() == Some(&self.settings.hotkey)
    }

    fn prefs(&self) -> Prefs {
        let ducking = self.settings.ducking.clone().sane();
        Prefs {
            open: self.open,
            device: self.settings.device.clone(),
            autostart: Autostart::open(NAME).is_ok_and(|a| a.is_on()),
            hotkey: shell::label(&self.settings.hotkey),
            recording: self.recording,
            hotkey_problem: self.hotkey_problem.clone(),
            role_names: ducking.roles.keys().map(|id| (id.clone(), program_name(Path::new(id)))).collect(),
            ducking,
            color: self.settings.color,
            zoom: self.settings.zoom,
        }
    }

    fn model(&self) -> Model {
        Model {
            mixer: self.shown.clone(),
            meters: HashMap::new(),
            notice: self.notice.clone(),
            master: None,
            prefs: self.prefs(),
        }
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
        if !open {
            self.recording = false;
            // A refused combination is no news while the old one works.
            if self.hotkey_works() {
                self.hotkey_problem = None;
            }
        }
    }

    /// Replaces the hotkey. When the new one is refused, the old one stays.
    fn record(&mut self, press: &KeyPress) {
        let old = self.settings.hotkey.clone();
        let problem = match stentor_core::hotkey(press) {
            Err(problem) => Some(problem.to_owned()),
            Ok(new) if new == old && self.hotkey_works() => None,
            Ok(new) => match self.register(&new) {
                Err(problem) => {
                    // The refused one was tried in place of the old one, which comes back.
                    if self.registered.as_deref() == Some(old.as_str()) {
                        let _ = self.register(&old);
                    }
                    Some(problem)
                }
                Ok(()) => {
                    self.change_settings(|s| s.hotkey = new);
                    None
                }
            },
        };
        // After a refusal the user tries another combination right away.
        self.recording = problem.is_some();
        self.hotkey_problem = problem;
    }

    fn register(&mut self, hotkey: &str) -> Result<(), String> {
        let shell = self.shell.ok_or_else(|| "The tray could not start".to_owned())?;
        let done = shell.set_hotkey(hotkey);
        self.registered = done.is_ok().then(|| hotkey.to_owned());
        done
    }

    fn set_autostart(&self, on: bool) -> Result<(), Box<dyn std::error::Error>> {
        let autostart = Autostart::open(NAME)?;
        if on {
            autostart.turn_on(&std::env::current_exe()?)?;
        } else {
            autostart.turn_off()?;
        }
        Ok(())
    }

    /// On at the very first start (R10), later whatever the user chose. A build under development must
    /// not get into the autostart by itself.
    fn prepare_autostart(&mut self) {
        if cfg!(debug_assertions) {
            return;
        }
        if self.settings.autostart_decided {
            if let (Ok(autostart), Ok(exe)) = (Autostart::open(NAME), std::env::current_exe()) {
                let _ = autostart.update_path(&exe);
            }
        } else if self.set_autostart(true).is_ok() {
            self.change_settings(|s| s.autostart_decided = true);
        }
    }

    fn set_metering(&self, on: bool) {
        self.with_mixer(|m| m.set_metering(on));
    }

    /// Ends all boosts and ducking. The volumes are back when this returns.
    fn shut_down(&mut self) {
        if let Some(mut mixer) = self.mixer.take() {
            mixer.stop();
        }
        if let Some(shell) = self.shell {
            shell.remove_tray();
        }
    }
}

/// Where the window's changes go in the real program.
pub struct Engine(Rc<RefCell<Core>>);

impl Backend for Engine {
    fn set_volume(&mut self, model: &mut Model, program: &str, volume: f32) {
        self.0.borrow().with_mixer(|m| m.set_volume(program, volume));
        if let Some(p) = model.mixer.programs.iter_mut().find(|p| p.id == program) {
            p.volume = volume;
        }
    }

    fn set_muted(&mut self, model: &mut Model, program: &str, muted: bool) {
        self.0.borrow().with_mixer(|m| m.set_muted(program, muted));
        if let Some(p) = model.mixer.programs.iter_mut().find(|p| p.id == program) {
            p.muted = muted;
        }
    }

    fn set_effects(&mut self, model: &mut Model, program: &str, effects: Effects, last: bool) {
        let effects = effects.sane();
        let mut core = self.0.borrow_mut();
        core.with_mixer(|m| m.set_effects(program, effects));
        core.keep(last, |s| {
            if effects == Effects::default() {
                s.effects.remove(program);
            } else {
                s.effects.insert(program.to_owned(), effects);
            }
        });
        model.notice = core.notice.clone();
        if let Some(p) = model.mixer.programs.iter_mut().find(|p| p.id == program) {
            p.effects = effects;
        }
    }

    fn select_device(&mut self, model: &mut Model, device: Option<String>) {
        self.0.borrow().with_mixer(|m| m.select_device(device.clone()));
        model.mixer.chosen = device;
    }

    fn set_master(&mut self, model: &mut Model, volume: f32, muted: bool) {
        let device = model.mixer.device.clone();
        let _ = self.0.borrow().master.send(MasterCommand::Set(device, volume, muted));
        let peak = model.master.map_or(0., |m| m.peak);
        model.master = Some(MasterState { volume, muted, peak });
    }

    fn set_default_device(&mut self, model: &mut Model, device: Option<String>) {
        let mut core = self.0.borrow_mut();
        core.with_mixer(|m| m.select_device(device.clone()));
        core.change_settings(|s| s.device = device.clone());
        model.mixer.chosen = device;
        model.notice = core.notice.clone();
        model.prefs = core.prefs();
    }

    fn set_autostart(&mut self, model: &mut Model, on: bool) {
        let mut core = self.0.borrow_mut();
        if let Err(e) = core.set_autostart(on) {
            core.notice = Some(format!("Windows refused to change the autostart: {e}"));
        }
        model.notice = core.notice.clone();
        model.prefs = core.prefs();
    }

    fn record_hotkey(&mut self, model: &mut Model, on: bool) {
        let mut core = self.0.borrow_mut();
        core.recording = on;
        if core.hotkey_works() {
            core.hotkey_problem = None;
        }
        model.prefs = core.prefs();
    }

    fn set_hotkey(&mut self, model: &mut Model, press: KeyPress) {
        let mut core = self.0.borrow_mut();
        core.record(&press);
        model.notice = core.notice.clone();
        model.prefs = core.prefs();
    }

    fn set_ducking(&mut self, model: &mut Model, ducking: Ducking, last: bool) {
        let ducking = ducking.sane();
        let mut core = self.0.borrow_mut();
        core.with_mixer(|m| m.set_ducking(ducking.clone()));
        core.keep(last, |s| s.ducking = ducking);
        model.notice = core.notice.clone();
        model.prefs = core.prefs();
    }

    fn set_color(&mut self, model: &mut Model, color: Color, last: bool) {
        let mut core = self.0.borrow_mut();
        core.keep(last, |s| s.color = color);
        model.notice = core.notice.clone();
        model.prefs.color = color;
    }

    fn set_zoom(&mut self, model: &mut Model, zoom: Option<u16>) {
        let mut core = self.0.borrow_mut();
        core.keep(true, |s| s.zoom = zoom);
        model.notice = core.notice.clone();
        model.prefs.zoom = zoom;
    }

    fn open_settings(&mut self, model: &mut Model, open: bool) {
        let mut core = self.0.borrow_mut();
        core.set_open(open);
        model.prefs = core.prefs();
    }

    fn eq_curve(&self, effects: &Effects, points: usize) -> Vec<f32> {
        effects.sane().curve(48_000, points.min(2000))
    }

    fn icon(&self, program: &str) -> Option<Vec<u8>> {
        stentor_audio::program_icon(Path::new(program))
    }

    fn hide(&mut self, _model: &mut Model) {
        let _ = self.0.borrow().events.try_send(Event::Hide);
    }
}

/// The app's part that lives on the main thread.
struct Running {
    core: Rc<RefCell<Core>>,
    /// The window and its view, once open.
    window: Option<(AnyWindowHandle, Entity<Stentor>)>,
    /// A window is being opened.
    opening: bool,
    /// The tray asked for the settings, which open with the window.
    settings_asked: bool,
    shown: bool,
    /// Counts shows and hides, so that an old unload timer can see it is outdated.
    changes: u64,
    /// A downloaded update waits for the window to close.
    update: Option<PathBuf>,
}

impl Global for Running {}

/// Starts the real program: engine, tray, hotkey, and the window unless Windows started it.
pub fn start(quiet: bool, cx: &mut App) {
    let (events, received) = async_channel::unbounded();
    let (master, master_commands) = mpsc::channel();
    let master_events = events.clone();
    let _ = std::thread::Builder::new()
        .name("stentor-master".into())
        .spawn(move || read_master(master_commands, master_events));

    let config = folder("APPDATA");
    let local = folder("LOCALAPPDATA");
    let settings_file = config.join("settings.json");
    let recovery_file = local.join("recovery.json");
    let (settings, mut notice) = match load_json::<Settings>(&settings_file) {
        Ok(settings) => (settings, None),
        Err(e) => (Settings::default(), Some(format!("Settings could not be read: {e}"))),
    };

    let engine_events = events.clone();
    let mixer = Mixer::start(
        &recovery_file,
        settings.device.clone(),
        settings.boosts.clone(),
        settings.effects.clone(),
        settings.ducking.clone(),
        move |event| {
            let _ = engine_events.try_send(Event::Mixer(event));
        },
    );
    let mixer = match mixer {
        Ok(mixer) => Some(mixer),
        Err(e) => {
            notice = Some(format!("The sound engine could not start: {e}"));
            None
        }
    };
    let events_for_updates = events.clone();
    let shell_events = events.clone();
    let shell = Shell::start(move |event| drop(shell_events.try_send(Event::Shell(event))), tray_icon());

    let mut core = Core {
        settings_file,
        recovery_file,
        settings,
        mixer,
        shown: MixerState::default(),
        notice,
        guard: None,
        shell,
        registered: None,
        open: false,
        recording: false,
        hotkey_problem: None,
        master,
        events,
    };
    let hotkey = core.settings.hotkey.clone();
    if let Err(problem) = core.register(&hotkey) {
        core.hotkey_problem = Some(format!("{problem}, so it cannot open Stentor"));
    }
    core.prepare_autostart();

    cx.set_global(Running {
        core: Rc::new(RefCell::new(core)),
        window: None,
        opening: false,
        settings_asked: false,
        shown: false,
        changes: 0,
        update: None,
    });
    watch_updates(local.join("update"), events_for_updates);
    cx.spawn(async move |cx| listen(received, cx).await).detach();
    if quiet {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            cx.update(|cx| {
                if !cx.global::<Running>().shown {
                    give_back_memory();
                }
            });
        })
        .detach();
    } else {
        show(cx);
    }
}

/// In the tray Stentor touches little of what GPUI set up for drawing (R9). Windows takes those pages back
/// now instead of when it runs short; they come back if they are needed.
fn give_back_memory() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

async fn listen(received: Receiver<Event>, cx: &mut gpui_kit::AsyncApp) {
    while let Ok(event) = received.recv().await {
        cx.update(|cx| handle(event, cx));
    }
}

fn handle(event: Event, cx: &mut App) {
    match event {
        Event::Shell(ShellEvent::Show) => show(cx),
        Event::Shell(ShellEvent::Settings) => {
            show(cx);
            cx.global_mut::<Running>().settings_asked = true;
            open_asked_settings(cx);
        }
        Event::Shell(ShellEvent::Quit) => {
            cx.global::<Running>().core.borrow_mut().shut_down();
            cx.quit();
        }
        Event::Shell(ShellEvent::Hotkey) => {
            let core = cx.global::<Running>().core.clone();
            let recording = core.borrow().recording;
            if recording {
                // Windows gives these keys to us and not to the window, so the user has just recorded the
                // hotkey that is already set.
                let prefs = {
                    let mut core = core.borrow_mut();
                    core.recording = false;
                    core.hotkey_problem = None;
                    core.prefs()
                };
                update_view(cx, |view, cx| {
                    view.model.prefs = prefs;
                    cx.notify();
                });
            } else {
                toggle(cx);
            }
        }
        Event::Hide => hide(cx),
        Event::Update(installer) => {
            cx.global_mut::<Running>().update = Some(installer);
            if !cx.global::<Running>().shown {
                apply_update(cx);
            }
        }
        Event::Master(master) => {
            let master = master.map(|mut m| {
                // The window shows the level on the same dB scale as the programs' meters.
                m.peak = stentor_core::meter_position(m.peak);
                m
            });
            update_view(cx, |view, cx| {
                if view.model.master != master {
                    view.model.master = master;
                    cx.notify();
                }
            });
        }
        Event::Mixer(event) => on_mixer_event(event, cx),
    }
}

fn on_mixer_event(event: MixerEvent, cx: &mut App) {
    let app = cx.global::<Running>();
    let core = app.core.clone();
    let shown = app.shown;
    match event {
        MixerEvent::State(state) => {
            let device_changed = {
                let mut core = core.borrow_mut();
                let changed = core.shown.device != state.device;
                core.shown = state.clone();
                if changed && shown {
                    let _ = core.master.send(MasterCommand::Watch(Some(state.device.clone())));
                }
                changed
            };
            update_view(cx, |view, cx| {
                if device_changed {
                    view.model.master = None;
                }
                view.model.mixer = state;
                cx.notify();
            });
        }
        MixerEvent::Boosts(boosts) => {
            let mut core = core.borrow_mut();
            core.change_settings(|s| s.boosts = boosts);
        }
        MixerEvent::Meters(meters) => {
            // A minimized window shows no meters, so they stop until it comes back.
            if window_hwnd(cx).is_some_and(|hwnd| unsafe { IsIconic(hwnd) }.as_bool()) {
                core.borrow().set_metering(false);
                return;
            }
            update_view(cx, |view, cx| {
                view.model.meters = meters.into_iter().map(|m| (m.id.clone(), m)).collect();
                cx.notify();
            });
        }
        MixerEvent::NeedsGuard(true) => {
            let mut core = core.borrow_mut();
            // Without a guard the next start of Stentor gives the volumes back.
            let guard = std::env::current_exe().and_then(|exe| {
                Command::new(exe)
                    .arg(GUARD_FLAG)
                    .arg(std::process::id().to_string())
                    .arg(&core.recovery_file)
                    .spawn()
            });
            core.guard = guard.ok();
        }
        MixerEvent::NeedsGuard(false) => {
            if let Some(mut guard) = core.borrow_mut().guard.take() {
                let _ = guard.kill();
                let _ = guard.wait();
            }
        }
    }
}

fn open_asked_settings(cx: &mut App) {
    if cx.global::<Running>().window.is_some()
        && std::mem::take(&mut cx.global_mut::<Running>().settings_asked)
    {
        update_view(cx, |view, cx| view.open_settings(true, cx));
    }
}

fn update_view(cx: &mut App, change: impl FnOnce(&mut Stentor, &mut gpui_kit::Context<Stentor>)) {
    if let Some((_, view)) = cx.global::<Running>().window.clone() {
        view.update(cx, change);
    }
}

fn window_hwnd(cx: &mut App) -> Option<HWND> {
    let (window, _) = cx.global::<Running>().window.clone()?;
    window.update(cx, |_, window, _| crate::shot::hwnd(window)).ok().flatten()
}

/// Brings the mixer to the front, opening its window when there is none.
fn show(cx: &mut App) {
    let app = cx.global_mut::<Running>();
    app.changes += 1;
    app.shown = true;
    let window = app.window.clone();
    let opening = app.opening;
    {
        let core = app.core.borrow();
        core.with_mixer(|m| m.set_watched(true));
        core.set_metering(true);
        let _ = core.master.send(MasterCommand::Watch(Some(core.shown.device.clone())));
    }
    if let Some((window, _)) = window {
        // Not `activate_window`: GPUI presses Alt for the whole system there.
        let _ = window.update(cx, |_, window, _| {
            if let Some(hwnd) = crate::shot::hwnd(window) {
                present(hwnd);
            }
        });
        return;
    }
    if !opening {
        open_window(cx);
    }
}

fn open_window(cx: &mut App) {
    let core = cx.global::<Running>().core.clone();
    let model = core.borrow().model();
    cx.set_global(Gallery::new(Skin::new(model.prefs.color)));
    let bounds = Bounds::centered(None, size(px(1040.), px(900.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(1020.), px(480.))),
        app_id: Some(IDENTIFIER.into()),
        // Shown after it leaves the taskbar.
        show: false,
        ..Default::default()
    };
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        window.set_window_title(NAME);
        // Closing hides the mixer to the tray.
        window.on_window_should_close(cx, |_, cx| {
            // After this update of the window, which `hide` updates too.
            cx.defer(hide);
            false
        });
        if let Some(hwnd) = crate::shot::hwnd(window) {
            // GPUI places a hidden window only when it is activated, which presses Alt: placed here.
            let k = window.scale_factor();
            let physical = |v: gpui_kit::Pixels| (f32::from(v) * k).round() as i32;
            unsafe {
                let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let style = (style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
                let (width, height) = (physical(bounds.size.width), physical(bounds.size.height));
                let place = |grow: (i32, i32)| {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        physical(bounds.origin.x) - grow.0 / 2,
                        physical(bounds.origin.y),
                        width + grow.0,
                        height + grow.1,
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                };
                place((0, 0));
                // The invisible resize border is part of the window but not of what it shows.
                let mut client = RECT::default();
                if GetClientRect(hwnd, &mut client).is_ok() {
                    let grow = (width - client.right, height - client.bottom);
                    if grow != (0, 0) {
                        place(grow);
                    }
                }
            }
            // Shown once it has the size the user chose or the screen allows.
            crate::zoom::choose(model.prefs.zoom);
            crate::zoom::follow(hwnd, true);
        }
        cx.new(|cx| {
            Stentor::new(model, Box::new(crate::undo::Undoable::new(Box::new(Engine(core)))), window, cx)
        })
    });
    cx.global_mut::<Running>().opening = true;
    cx.spawn(async move |cx| {
        let opened = opened.await;
        cx.update(|cx| {
            let app = cx.global_mut::<Running>();
            app.opening = false;
            match opened {
                Ok(window) => {
                    // What the engine said while the window opened.
                    let (mixer, notice) = {
                        let core = app.core.borrow();
                        (core.shown.clone(), core.notice.clone())
                    };
                    window.1.update(cx, |view, cx| {
                        view.model.mixer = mixer;
                        view.model.notice = notice;
                        cx.notify();
                    });
                    let app = cx.global_mut::<Running>();
                    app.window = Some(window);
                    // Hidden again while it opened.
                    if app.shown {
                        open_asked_settings(cx);
                    } else {
                        hide(cx);
                    }
                }
                Err(e) => app.core.borrow_mut().notice = Some(format!("The window could not be opened: {e}")),
            }
        });
    })
    .detach();
}

pub fn present(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Hides the mixer to the tray. Its window goes a minute later.
fn hide(cx: &mut App) {
    // A window still opening is not shown when it gets its size.
    crate::zoom::keep_hidden();
    let app = cx.global_mut::<Running>();
    app.changes += 1;
    app.shown = false;
    app.settings_asked = false;
    let change = app.changes;
    let prefs = {
        let mut core = app.core.borrow_mut();
        // The next time the mixer opens on the faders of the default device.
        let device = core.settings.device.clone();
        core.with_mixer(|m| {
            m.select_device(device);
            m.set_watched(false);
        });
        core.set_metering(false);
        let _ = core.master.send(MasterCommand::Watch(None));
        core.set_open(false);
        core.prefs()
    };
    let Some((window, view)) = app.window.clone() else { return };
    view.update(cx, |view, cx| {
        view.model.prefs = prefs;
        view.model.meters.clear();
        view.menu = None;
        view.drawer.motion = None;
        cx.notify();
    });
    let _ = window.update(cx, |_, window, _| {
        if let Some(hwnd) = crate::shot::hwnd(window) {
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    });
    cx.spawn(async move |cx| {
        cx.background_executor().timer(UNLOAD_AFTER).await;
        cx.update(|cx| {
            let app = cx.global_mut::<Running>();
            if app.changes != change {
                return;
            }
            if let Some((window, _)) = app.window.take() {
                let _ = window.update(cx, |_, window, _| window.remove_window());
                // The pictures of the skin go with the window.
                let color = cx.global::<Gallery>().skin.main;
                cx.set_global(Gallery::new(Skin::new(color)));
            }
        });
        cx.background_executor().timer(Duration::from_secs(2)).await;
        cx.update(|cx| {
            if cx.global::<Running>().changes == change {
                give_back_memory();
            }
        });
    })
    .detach();
    apply_update(cx);
}

/// Hides the mixer when it is in front, otherwise brings it there.
fn toggle(cx: &mut App) {
    let app = cx.global::<Running>();
    let in_front = app.shown
        && app.window.clone().is_some_and(|(window, _)| {
            window.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false)
        });
    if in_front {
        hide(cx);
    } else {
        show(cx);
    }
}

/// Reads the device's own volume and level while the window shows them, and sets them: off the main
/// thread, as COM wants its own apartment.
fn read_master(commands: mpsc::Receiver<MasterCommand>, events: Sender<Event>) {
    let mut watching: Option<Option<String>> = None;
    let mut next = Instant::now();
    loop {
        let command = match &watching {
            None => match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            },
            Some(_) => match commands.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            },
        };
        match command {
            Some(MasterCommand::Watch(device)) => {
                watching = device;
                next = Instant::now();
            }
            Some(MasterCommand::Set(device, volume, muted)) => {
                let _ = stentor_audio::set_master(device.as_deref(), volume, muted);
            }
            None => {}
        }
        if let Some(device) = &watching {
            if Instant::now() >= next {
                let state = stentor_audio::master_state(device.as_deref()).ok();
                let _ = events.try_send(Event::Master(state));
                next = Instant::now() + MASTER_EVERY;
            }
        }
    }
}

/// The app's folder inside a known Windows folder.
/// Checks GitHub for a newer Stentor a minute after start, then twice a day (D-048). Release builds only:
/// a build from the sources has nothing to compare with.
fn watch_updates(folder: PathBuf, events: Sender<Event>) {
    if cfg!(debug_assertions) || std::env::var_os("STENTOR_NO_UPDATE").is_some() {
        return;
    }
    let _ = std::thread::Builder::new().name("stentor-update".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            if let Ok(Some(installer)) = update::fetch(&folder) {
                let _ = events.try_send(Event::Update(installer));
                return;
            }
            std::thread::sleep(Duration::from_secs(12 * 60 * 60));
        }
    });
}

/// Runs a downloaded update while the window is closed: the installer ends this Stentor the usual way.
fn apply_update(cx: &mut App) {
    if let Some(installer) = cx.global_mut::<Running>().update.take() {
        if let Err(problem) = update::install(&installer) {
            cx.global::<Running>().core.borrow_mut().notice = Some(problem);
        }
    }
}

fn folder(variable: &str) -> PathBuf {
    std::env::var_os(variable).map(PathBuf::from).unwrap_or_default().join(IDENTIFIER)
}

/// RGBA of the tray icon.
fn tray_icon() -> (Vec<u8>, u32) {
    match image::load_from_memory(TRAY_ICON) {
        Ok(icon) => {
            let icon = icon.to_rgba8();
            let side = icon.width();
            (icon.into_raw(), side)
        }
        Err(_) => (Vec::new(), 0),
    }
}
