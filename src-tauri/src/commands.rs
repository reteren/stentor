use std::path::Path;

use stentor_core::{Color, Ducking, Effects, KeyPress, Settings, ThemeColor};
use tauri::{ipc::Response, AppHandle, State};

use crate::app_state::{AppState, SettingsView, View};
use crate::{hotkey, window};

#[tauri::command]
pub fn get_view(state: State<AppState>) -> View {
    state.view()
}

#[tauri::command]
pub fn get_meters(state: State<AppState>) -> Vec<stentor_audio::MeterState> {
    state.meters()
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> SettingsView {
    state.settings_view()
}

#[tauri::command]
pub fn set_volume(state: State<AppState>, program: &str, volume: f32) {
    state.with_mixer(|m| m.set_volume(program, volume));
}

#[tauri::command]
pub fn set_muted(state: State<AppState>, program: &str, muted: bool) {
    state.with_mixer(|m| m.set_muted(program, muted));
}

/// Equalizer, balance and pitch of one program. `last` is false while the user
/// still drags.
#[tauri::command]
pub fn set_effects(app: AppHandle, state: State<AppState>, program: String, effects: Effects, last: bool) {
    let effects = effects.sane();
    state.with_mixer(|m| m.set_effects(&program, effects));
    let change = |s: &mut Settings| {
        if effects == Effects::default() {
            s.effects.remove(&program);
        } else {
            s.effects.insert(program, effects);
        }
    };
    if last {
        state.change_settings(&app, change);
    } else {
        state.preview_settings(change);
    }
}

/// The equalizer's curve in dB, evenly spaced from 20 Hz to 20 kHz.
#[tauri::command]
pub fn eq_curve(effects: Effects, points: usize) -> Vec<f32> {
    effects.sane().curve(48_000, points.min(2000))
}

/// Until the mixer is closed. `None` follows the Windows default.
#[tauri::command]
pub fn select_device(state: State<AppState>, device: Option<String>) {
    state.with_mixer(|m| m.select_device(device));
}

/// The device the mixer opens on. `None` follows the Windows default.
#[tauri::command]
pub fn set_default_device(app: AppHandle, state: State<AppState>, device: Option<String>) {
    state.with_mixer(|m| m.select_device(device.clone()));
    state.change_settings(&app, |s| s.device = device);
    state.send_settings(&app);
}

/// Raw RGBA of a square icon, or nothing when the program has none.
#[tauri::command(async)]
pub fn program_icon(program: &str) -> Response {
    Response::new(stentor_audio::program_icon(Path::new(program)).unwrap_or_default())
}

/// The device the mixer shows: its master volume and level.
#[tauri::command(async)]
pub fn get_master(device: Option<String>) -> Option<stentor_audio::MasterState> {
    let mut state = stentor_audio::master_state(device.as_deref()).ok()?;
    // The window shows the level on the same dB scale as the programs' meters.
    state.peak = stentor_core::meter_position(state.peak);
    Some(state)
}

#[tauri::command(async)]
pub fn set_master(device: Option<String>, volume: f32, muted: bool) {
    let _ = stentor_audio::set_master(device.as_deref(), volume, muted);
}

#[tauri::command]
pub fn open_settings(app: AppHandle, state: State<AppState>, open: bool) {
    state.set_settings_open(&app, open);
    state.send_settings(&app);
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, state: State<AppState>, on: bool) {
    if let Err(e) = state.set_autostart(on) {
        state.set_notice(&app, format!("Windows refused to change the autostart: {e}"));
    }
    state.send_settings(&app);
}

/// Starts or cancels the recording of a new hotkey.
#[tauri::command]
pub fn record_hotkey(app: AppHandle, state: State<AppState>, on: bool) {
    state.set_recording(on);
    if hotkey::works(&app) {
        state.set_hotkey_problem(None);
    }
    state.send_settings(&app);
}

#[tauri::command]
pub fn set_hotkey(app: AppHandle, press: KeyPress) {
    hotkey::record(&app, &press);
}

/// `last` is false while the user still drags a slider.
#[tauri::command]
pub fn set_ducking(app: AppHandle, state: State<AppState>, ducking: Ducking, last: bool) {
    let ducking = ducking.sane();
    state.with_mixer(|m| m.set_ducking(ducking.clone()));
    let change = |s: &mut Settings| s.ducking = ducking;
    if last {
        state.change_settings(&app, change);
    } else {
        state.preview_settings(change);
    }
    state.send_settings(&app);
}

/// The main color of the skin. `last` is false while the user still drags.
#[tauri::command]
pub fn set_color(app: AppHandle, state: State<AppState>, color: Color, last: bool) {
    let change = |s: &mut Settings| s.color = color;
    if last {
        state.change_settings(&app, change);
    } else {
        state.preview_settings(change);
    }
    state.send_settings(&app);
}

#[tauri::command]
pub fn choose_theme(app: AppHandle, state: State<AppState>, id: &str) {
    state.change_settings(&app, |s| s.themes.choose(id));
    window::theme_changed(&app);
}

/// `last` is false while the user still drags through the colors.
#[tauri::command]
pub fn set_theme_color(app: AppHandle, state: State<AppState>, which: ThemeColor, color: Color, last: bool) {
    let change = |s: &mut Settings| s.themes.set_color(which, color, window::windows_is_dark());
    if last {
        state.change_settings(&app, change);
    } else {
        state.preview_settings(change);
    }
    window::theme_changed(&app);
}

#[tauri::command]
pub fn rename_theme(app: AppHandle, state: State<AppState>, name: &str) {
    state.change_settings(&app, |s| s.themes.rename(name));
    state.send_settings(&app);
}

#[tauri::command]
pub fn delete_theme(app: AppHandle, state: State<AppState>) {
    state.change_settings(&app, |s| s.themes.delete());
    window::theme_changed(&app);
}
