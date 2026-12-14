use std::path::Path;

use tauri::{ipc::Response, AppHandle, State};

use crate::app_state::{AppState, View};

#[tauri::command]
pub fn get_view(state: State<AppState>) -> View {
    state.view()
}

#[tauri::command]
pub fn set_volume(state: State<AppState>, program: &str, volume: f32) {
    state.with_mixer(|m| m.set_volume(program, volume));
}

#[tauri::command]
pub fn set_muted(state: State<AppState>, program: &str, muted: bool) {
    state.with_mixer(|m| m.set_muted(program, muted));
}

/// `None` follows the Windows default.
#[tauri::command]
pub fn select_device(app: AppHandle, state: State<AppState>, device: Option<String>) {
    state.with_mixer(|m| m.select_device(device.clone()));
    state.change_settings(&app, |s| s.device = device);
}

/// Raw RGBA of a square icon, or nothing when the program has none.
#[tauri::command(async)]
pub fn program_icon(program: &str) -> Response {
    Response::new(stentor_audio::program_icon(Path::new(program)).unwrap_or_default())
}
