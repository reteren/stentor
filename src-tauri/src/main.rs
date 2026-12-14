// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_state;
mod commands;
mod tray;
mod window;

use std::path::Path;

use stentor_audio::{restore_after_exit, Mixer};
use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use app_state::AppState;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, pid, recovery_file] = args.as_slice() {
        if flag == app_state::GUARD_FLAG {
            // The guard of a running mixer: no window, no tray.
            if let Ok(pid) = pid.parse() {
                let _ = restore_after_exit(pid, Path::new(recovery_file));
            }
            return;
        }
    }

    tauri::Builder::default()
        // First, so that a second start does nothing but show the mixer.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| window::show(app)))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            commands::get_view,
            commands::set_volume,
            commands::set_muted,
            commands::select_device,
            commands::program_icon,
        ])
        .setup(|app| {
            let state = AppState::load(app.handle())?;
            let settings = state.settings();
            let recovery_file = state.recovery_file().to_owned();
            app.manage(state);

            let handle = app.handle().clone();
            let mixer = Mixer::start(&recovery_file, settings.device, settings.boosts, move |event| {
                handle.state::<AppState>().on_mixer_event(&handle, event);
            })?;
            app.state::<AppState>().set_mixer(mixer);

            let registered = app.global_shortcut().on_shortcut(settings.hotkey.as_str(), |app, _, event| {
                if event.state() == ShortcutState::Pressed {
                    window::toggle(app);
                }
            });
            if registered.is_err() {
                app.state::<AppState>().set_notice(format!(
                    "{} is used by another program, so it cannot open Stentor",
                    settings.hotkey
                ));
            }

            tray::create(app.handle())?;
            window::show(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                window::hide(window.app_handle());
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to start Stentor")
        .run(|app, event| match event {
            // Without a window the program goes on in the tray. Quit has a code.
            RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            RunEvent::Exit => app.state::<AppState>().shut_down(),
            _ => {}
        });
}
