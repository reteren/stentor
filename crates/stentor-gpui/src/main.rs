//! Stentor's window in GPUI (F4). Built beside the web window until it matches it (`docs/plans/2026-12-15-gpui.md`).

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The engine, settings and controls arrive in G3-G6 of the plan; until then parts of the model wait
// for their callers. Removed when the port is complete.
#![allow(dead_code)]

mod art;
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
mod shot;
mod skin;
mod type_;
mod ui;
mod view;

use std::borrow::Cow;

use gpui_kit::{px, size, AppContext, Bounds, WindowBackgroundAppearance, WindowBounds, WindowOptions};

use crate::art::Gallery;
use crate::skin::Skin;

const FONT: &[u8] = include_bytes!("../../../public/fonts/Silkscreen-Regular.ttf");

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        cx.text_system().add_fonts(vec![Cow::Borrowed(FONT)]).expect("Silkscreen is part of the exe");
        let query = demo::Query::from_env().filter(|_| cfg!(debug_assertions));
        let Some(query) = query else {
            eprintln!("Only the demo runs yet: set STENTOR_DEMO (G6 brings the engine).");
            cx.quit();
            return;
        };
        let model = demo::model(&query);
        cx.set_global(Gallery::new(Skin::new(model.prefs.color)));
        let bounds = Bounds::centered(None, size(px(1040.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            window_min_size: Some(size(px(1020.), px(480.))),
            app_id: Some("com.reteren.stentor".into()),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| view::Stentor::new(model, Box::new(demo::Demo), window, cx))
        })
        .detach();
    });
}
