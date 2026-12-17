//! Stentor in GPUI (F4): the mixer window, the tray and the hotkey (`docs/plans/2026-12-15-gpui.md`).

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art;
mod autostart;
mod backdrop;
mod channel;
mod demo;
mod effects;
mod glyph;
mod hand;
mod label;
mod master;
mod model;
mod raster;
mod settings;
mod shape;
mod shell;
mod shot;
mod skin;
mod type_;
mod ui;
mod undo;
mod uninstall;
mod update;
mod view;
mod zoom;

use std::borrow::Cow;

use gpui_kit::{px, size, AppContext, Bounds, WindowBackgroundAppearance, WindowBounds, WindowOptions};

use crate::art::Gallery;
use crate::skin::Skin;

const FONT: &[u8] = include_bytes!("../assets/fonts/Silkscreen-Regular.ttf");

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, pid, recovery_file] = args.as_slice() {
        if flag == app::GUARD_FLAG {
            // The guard of a running mixer: no window, no tray.
            if let Ok(pid) = pid.parse() {
                let _ = stentor_audio::restore_after_exit(pid, std::path::Path::new(recovery_file));
            }
            return;
        }
    }
    if let [flag] = args.as_slice() {
        // From the installer, while no Stentor window may be shown.
        if flag == uninstall::CLOSE_FLAG || flag == uninstall::UNINSTALL_FLAG {
            uninstall::run(flag, app::IDENTIFIER, app::NAME);
            return;
        }
    }
    // Debug builds show the demo of the screenshots instead, when asked.
    if let Some(query) = demo::Query::from_env().filter(|_| cfg!(debug_assertions)) {
        return run_demo(query);
    }
    let quiet = args.iter().any(|arg| arg == autostart::FLAG);
    // A second start does nothing but show the mixer.
    if !shell::first_copy(quiet) {
        return;
    }
    // Without a window the program goes on in the tray. Quit is in its menu.
    gpui_kit::application().with_quit_mode(gpui_kit::QuitMode::Explicit).run(move |cx| {
        gpui_kit::init(cx);
        cx.text_system().add_fonts(vec![Cow::Borrowed(FONT)]).expect("Silkscreen is part of the exe");
        app::start(quiet, cx);
    });
}

fn run_demo(query: demo::Query) {
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        cx.text_system().add_fonts(vec![Cow::Borrowed(FONT)]).expect("Silkscreen is part of the exe");
        let model = demo::model(&query);
        let zoom = model.prefs.zoom;
        cx.set_global(Gallery::new(Skin::new(model.prefs.color)));
        let bounds = Bounds::centered(None, size(px(1040.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            window_min_size: Some(size(px(1020.), px(480.))),
            app_id: Some(app::IDENTIFIER.into()),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            // `zoom=85` shows the window at that size; without it, as drawn, for the snapshots.
            if let (Some(zoom), Some(hwnd)) = (zoom, shot::hwnd(window)) {
                crate::zoom::choose(Some(zoom));
                crate::zoom::follow(hwnd, false);
            }
            cx.new(|cx| {
                view::Stentor::new(model, Box::new(undo::Undoable::new(Box::new(demo::Demo))), window, cx)
            })
        })
        .detach();
    });
}
