use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use stentor_audio::{Mixer, MixerEvent, MixerState};
use stentor_core::{load_json, save_json, Settings};
use tauri::{AppHandle, Emitter, Manager};

/// `stentor.exe --guard <pid> <recovery file>` gives the volumes back when the
/// mixer dies (D-006).
pub const GUARD_FLAG: &str = "--guard";

/// Everything the window shows.
#[derive(Clone, Serialize)]
pub struct View {
    mixer: MixerState,
    hotkey: String,
    notice: Option<String>,
}

pub struct AppState {
    settings_file: PathBuf,
    recovery_file: PathBuf,
    settings: Mutex<Settings>,
    mixer: Mutex<Option<Mixer>>,
    shown: Mutex<MixerState>,
    notice: Mutex<Option<String>>,
    guard: Mutex<Option<Child>>,
}

impl AppState {
    pub fn load(app: &AppHandle) -> Result<Self, Box<dyn std::error::Error>> {
        let settings_file = app.path().app_config_dir()?.join("settings.json");
        let recovery_file = app.path().app_local_data_dir()?.join("recovery.json");
        Ok(Self {
            settings: Mutex::new(load_json(&settings_file)?),
            settings_file,
            recovery_file,
            mixer: Mutex::default(),
            shown: Mutex::default(),
            notice: Mutex::default(),
            guard: Mutex::default(),
        })
    }

    pub fn recovery_file(&self) -> &Path {
        &self.recovery_file
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn change_settings(&self, app: &AppHandle, change: impl FnOnce(&mut Settings)) {
        let saved = {
            let mut settings = lock(&self.settings);
            change(&mut settings);
            save_json(&self.settings_file, &*settings)
        };
        if let Err(e) = saved {
            self.set_notice(format!("Settings could not be saved: {e}"));
            self.send_view(app);
        }
    }

    pub fn set_mixer(&self, mixer: Mixer) {
        *lock(&self.mixer) = Some(mixer);
    }

    pub fn with_mixer(&self, action: impl FnOnce(&Mixer)) {
        if let Some(mixer) = lock(&self.mixer).as_ref() {
            action(mixer);
        }
    }

    pub fn set_notice(&self, notice: String) {
        *lock(&self.notice) = Some(notice);
    }

    pub fn view(&self) -> View {
        View {
            mixer: lock(&self.shown).clone(),
            hotkey: lock(&self.settings).hotkey.clone(),
            notice: lock(&self.notice).clone(),
        }
    }

    fn send_view(&self, app: &AppHandle) {
        // Without a window nobody listens, which is fine.
        let _ = app.emit("view", self.view());
    }

    /// Runs on the engine thread.
    pub fn on_mixer_event(&self, app: &AppHandle, event: MixerEvent) {
        match event {
            MixerEvent::State(state) => {
                *lock(&self.shown) = state;
                self.send_view(app);
            }
            MixerEvent::Boosts(boosts) => self.change_settings(app, |s| s.boosts = boosts),
            MixerEvent::Boosting(true) => {
                // Without a guard the next start of Stentor gives the volumes back.
                let guard = std::env::current_exe().and_then(|exe| {
                    Command::new(exe)
                        .arg(GUARD_FLAG)
                        .arg(std::process::id().to_string())
                        .arg(&self.recovery_file)
                        .spawn()
                });
                *lock(&self.guard) = guard.ok();
            }
            MixerEvent::Boosting(false) => {
                if let Some(mut guard) = lock(&self.guard).take() {
                    let _ = guard.kill();
                    let _ = guard.wait();
                }
            }
        }
    }

    /// Ends all boosts. The volumes are back when this returns.
    pub fn shut_down(&self) {
        let mixer = lock(&self.mixer).take();
        if let Some(mut mixer) = mixer {
            mixer.stop();
        }
    }
}

/// The data stays usable even if a thread panicked while holding the lock.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
