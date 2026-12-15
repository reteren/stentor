// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_state;
mod autostart;
mod commands;
mod hotkey;
mod tray;
mod uninstall;
mod window;

use std::path::Path;

use stentor_audio::{restore_after_exit, Mixer};
use tauri::{Manager, RunEvent, WindowEvent};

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
    let context = tauri::generate_context!();
    if let [flag] = args.as_slice() {
        // From the installer, while no Stentor window may be shown.
        if flag == uninstall::CLOSE_FLAG || flag == uninstall::UNINSTALL_FLAG {
            uninstall::run(flag, &context.config().identifier, &context.package_info().name);
            return;
        }
    }

    let by_windows = |args: &[String]| args.iter().any(|arg| arg == autostart::FLAG);
    let quiet = by_windows(&args);

    tauri::Builder::default()
        // First, so that a second start does nothing but show the mixer.
        .plugin(tauri_plugin_single_instance::init(move |app, args, _| {
            if !by_windows(&args) {
                window::show(app);
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            commands::get_view,
            commands::get_meters,
            commands::get_master,
            commands::set_master,
            commands::set_volume,
            commands::set_muted,
            commands::set_effects,
            commands::eq_curve,
            commands::select_device,
            commands::program_icon,
            commands::get_settings,
            commands::open_settings,
            commands::set_default_device,
            commands::set_autostart,
            commands::record_hotkey,
            commands::set_hotkey,
            commands::set_ducking,
            commands::set_color,
            commands::choose_theme,
            commands::set_theme_color,
            commands::rename_theme,
            commands::delete_theme,
        ])
        .setup(move |app| {
            let state = AppState::load(app.handle())?;
            let settings = state.settings();
            let recovery_file = state.recovery_file().to_owned();
            app.manage(state);

            let handle = app.handle().clone();
            let mixer = Mixer::start(
                &recovery_file,
                settings.device,
                settings.boosts,
                settings.effects,
                settings.ducking,
                move |event| {
                    handle.state::<AppState>().on_mixer_event(&handle, event);
                },
            )?;
            app.state::<AppState>().set_mixer(mixer);

            hotkey::start(app.handle());
            app.state::<AppState>().prepare_autostart(app.handle());
            tray::create(app.handle())?;
            if !quiet {
                window::show(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                window::hide(window.app_handle());
            }
            // Minimizing and restoring come as a resize.
            WindowEvent::Resized(_) => window::resized(window),
            // The Windows theme follows the mode of Windows.
            WindowEvent::ThemeChanged(_) => {
                window::theme_changed(window.app_handle());
            }
            _ => {}
        })
        .build(context)
        .expect("failed to start Stentor")
        .run(|app, event| match event {
            // Without a window the program goes on in the tray. Quit has a code.
            RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            RunEvent::Exit => app.state::<AppState>().shut_down(),
            _ => {}
        });
}
