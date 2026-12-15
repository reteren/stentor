use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;

use tauri::webview::PageLoadEvent;
use tauri::window::Color;
use tauri::{AppHandle, Manager, Theme, WebviewWindow, WebviewWindowBuilder};
use windows_registry::CURRENT_USER;

use crate::app_state::AppState;

const LABEL: &str = "main";
/// A hidden window is kept this long, so that opening it again is instant.
/// Then it goes, and its memory with it (D-007).
const UNLOAD_AFTER: Duration = Duration::from_secs(60);

/// Counts shows and hides, so that an old unload timer can see it is outdated.
static CHANGES: AtomicU64 = AtomicU64::new(0);

pub fn show(app: &AppHandle) {
    CHANGES.fetch_add(1, SeqCst);
    let state = app.state::<AppState>();
    state.with_mixer(|m| m.set_watched(true));
    state.set_metering(true);
    if let Some(window) = app.get_webview_window(LABEL) {
        present(&window);
        return;
    }
    // Building a window inside an event handler can block the event loop.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(config) = app.config().app.windows.iter().find(|w| w.label == LABEL).cloned() else {
            return;
        };
        let state = app.state::<AppState>();
        // The page is painted in its colors from the first moment.
        let Ok(settings) = serde_json::to_string(&state.settings_view()) else { return };
        let built = WebviewWindowBuilder::from_config(&app, &config).and_then(|builder| {
            builder
                .theme(title_bar(&app))
                // Resizing paints the new edge before the page does: in its color.
                .background_color(window_color(&app))
                .initialization_script(format!("window.startSettings = {settings}"))
                // Shown only when there is something to see: no white flash.
                .on_page_load(|window, payload| {
                    if payload.event() == PageLoadEvent::Finished {
                        present(&window);
                    }
                })
                .build()
        });
        if let Err(e) = built {
            state.set_notice(&app, format!("The window could not be opened: {e}"));
        }
    });
}

pub fn hide(app: &AppHandle) {
    let change = CHANGES.fetch_add(1, SeqCst) + 1;
    let state = app.state::<AppState>();
    // The next time the mixer opens on the faders of the default device.
    let device = state.settings().device;
    state.with_mixer(|m| {
        m.select_device(device);
        m.set_watched(false);
    });
    state.set_metering(false);
    state.set_settings_open(app, false);
    state.send_settings(app);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(UNLOAD_AFTER);
        if CHANGES.load(SeqCst) == change {
            if let Some(window) = app.get_webview_window(LABEL) {
                let _ = window.destroy();
            }
        }
    });
}

/// A minimized window shows no meters, so they stop.
pub fn resized(window: &tauri::Window) {
    let state = window.state::<AppState>();
    if window.is_minimized().unwrap_or(false) {
        state.set_metering(false);
    } else if window.is_visible().unwrap_or(false) {
        state.set_metering(true);
    }
}

/// Hides the mixer when it is in front, otherwise brings it there.
pub fn toggle(app: &AppHandle) {
    let in_front = app
        .get_webview_window(LABEL)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    if in_front {
        hide(app);
    } else {
        show(app);
    }
}

/// Repaints everything in the theme in use.
pub fn theme_changed(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_theme(title_bar(app));
        let _ = window.set_background_color(Some(window_color(app)));
    }
    app.state::<AppState>().send_settings(app);
}

/// Whether Windows shows programs in dark mode.
pub fn windows_is_dark() -> bool {
    CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_u32("AppsUseLightTheme"))
        .is_ok_and(|light| light == 0)
}

/// `None` follows Windows.
fn title_bar(app: &AppHandle) -> Option<Theme> {
    let themes = app.state::<AppState>().settings().themes;
    if themes.follows_windows() {
        None
    } else if themes.current(false).colors.palette().dark {
        Some(Theme::Dark)
    } else {
        Some(Theme::Light)
    }
}

/// See-through: the skin's frame is the window's shape, and resizing shows no squares.
fn window_color(_app: &AppHandle) -> Color {
    Color(0, 0, 0, 0)
}

fn present(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}
