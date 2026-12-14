use stentor_core::KeyPress;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::app_state::AppState;
use crate::window;

/// Registers the saved hotkey.
pub fn start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let hotkey = state.settings().hotkey;
    if let Err(problem) = register(app, &hotkey) {
        state.set_hotkey_problem(Some(format!("{problem}, so it cannot open Stentor")));
    }
}

/// Replaces the hotkey. When the new one is refused, the old one stays.
pub fn record(app: &AppHandle, press: &KeyPress) {
    let state = app.state::<AppState>();
    let old = state.settings().hotkey;
    let problem = match stentor_core::hotkey(press) {
        Err(problem) => Some(problem.to_owned()),
        Ok(new) if new == old && is_registered(app, &old) => None,
        Ok(new) => match register(app, &new) {
            Err(problem) => Some(problem),
            Ok(()) => {
                if new != old && is_registered(app, &old) {
                    let _ = app.global_shortcut().unregister(old.as_str());
                }
                state.change_settings(app, |s| s.hotkey = new);
                None
            }
        },
    };
    // After a refusal the user tries another combination right away.
    state.set_recording(problem.is_some());
    state.set_hotkey_problem(problem);
    state.send_settings(app);
}

/// Whether the saved hotkey works.
pub fn works(app: &AppHandle) -> bool {
    is_registered(app, &app.state::<AppState>().settings().hotkey)
}

/// As people write it.
pub fn label(hotkey: &str) -> String {
    hotkey.replace("Super+", "Win+")
}

fn is_registered(app: &AppHandle, hotkey: &str) -> bool {
    hotkey.parse::<Shortcut>().is_ok_and(|shortcut| app.global_shortcut().is_registered(shortcut))
}

fn register(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let shortcut: Shortcut = hotkey.parse().map_err(|_| format!("{} cannot be a hotkey", label(hotkey)))?;
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _, event| {
            if event.state() == ShortcutState::Pressed {
                pressed(app);
            }
        })
        .map_err(|_| format!("{} is used by another program", label(hotkey)))
}

fn pressed(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.recording() {
        // Windows gives these keys to us and not to the window, so the user
        // has just recorded the hotkey that is already set.
        state.set_recording(false);
        state.set_hotkey_problem(None);
        state.send_settings(app);
    } else {
        window::toggle(app);
    }
}
