use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};

use crate::app_state::AppState;

const LABEL: &str = "main";
/// A hidden window is kept this long, so that opening it again is instant.
/// Then it goes, and its memory with it (D-007).
const UNLOAD_AFTER: Duration = Duration::from_secs(60);

/// Counts shows and hides, so that an old unload timer can see it is outdated.
static CHANGES: AtomicU64 = AtomicU64::new(0);

pub fn show(app: &AppHandle) {
    CHANGES.fetch_add(1, SeqCst);
    app.state::<AppState>().with_mixer(|m| m.set_watched(true));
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
        let built = WebviewWindowBuilder::from_config(&app, &config).and_then(|builder| {
            builder
                // Shown only when there is something to see: no white flash.
                .on_page_load(|window, payload| {
                    if payload.event() == PageLoadEvent::Finished {
                        present(&window);
                    }
                })
                .build()
        });
        if let Err(e) = built {
            app.state::<AppState>().set_notice(format!("The window could not be opened: {e}"));
        }
    });
}

pub fn hide(app: &AppHandle) {
    let change = CHANGES.fetch_add(1, SeqCst) + 1;
    app.state::<AppState>().with_mixer(|m| m.set_watched(false));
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

fn present(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}
