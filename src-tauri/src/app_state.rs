use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use stentor_audio::{program_name, MeterState, Mixer, MixerEvent, MixerState};
use stentor_core::{
    load_json, save_json, Color, Ducking, Palette, Settings, Skin, Theme, ThemeColors, MAIN_COLOR,
};
use tauri::{AppHandle, Emitter, Manager};

use crate::autostart::Autostart;
use crate::{hotkey, window};

/// `stentor.exe --guard <pid> <recovery file>` gives the volumes back when the
/// mixer dies (D-006).
pub const GUARD_FLAG: &str = "--guard";

/// What the mixer shows.
#[derive(Clone, Serialize)]
pub struct View {
    mixer: MixerState,
    notice: Option<String>,
}

/// What the settings show. Apart from [`View`], which is sent for every move
/// of a fader.
#[derive(Clone, Serialize)]
pub struct SettingsView {
    open: bool,
    /// The device the mixer opens on; `None` follows the Windows default.
    device: Option<String>,
    autostart: bool,
    hotkey: String,
    recording: bool,
    hotkey_problem: Option<String>,
    ducking: Ducking,
    /// Names of the programs with a role, which may not run now.
    role_names: BTreeMap<String, String>,
    /// The main color of the skin, and the one it was drawn in.
    color: Color,
    drawn_color: Color,
    skin: Skin,
    themes: Vec<Theme>,
    /// Id of the theme in use.
    theme: String,
    /// Whether it can be renamed and deleted.
    own_theme: bool,
    colors: ThemeColors,
    palette: Palette,
}

pub struct AppState {
    settings_file: PathBuf,
    recovery_file: PathBuf,
    settings: Mutex<Settings>,
    mixer: Mutex<Option<Mixer>>,
    shown: Mutex<MixerState>,
    /// The last meters, for a page that loads after they were sent.
    meters: Mutex<Vec<MeterState>>,
    notice: Mutex<Option<String>>,
    guard: Mutex<Option<Child>>,
    /// Names the entry in the autostart.
    program_name: String,
    settings_open: AtomicBool,
    recording: AtomicBool,
    hotkey_problem: Mutex<Option<String>>,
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
            meters: Mutex::default(),
            notice: Mutex::default(),
            guard: Mutex::default(),
            program_name: app.package_info().name.clone(),
            settings_open: AtomicBool::default(),
            recording: AtomicBool::default(),
            hotkey_problem: Mutex::default(),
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
            self.set_notice(app, format!("Settings could not be saved: {e}"));
        }
    }

    /// A change that goes on. The last one comes through `change_settings`.
    pub fn preview_settings(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut lock(&self.settings));
    }

    pub fn set_mixer(&self, mixer: Mixer) {
        *lock(&self.mixer) = Some(mixer);
    }

    pub fn with_mixer(&self, action: impl FnOnce(&Mixer)) {
        if let Some(mixer) = lock(&self.mixer).as_ref() {
            action(mixer);
        }
    }

    /// Whether the mixer reads the level meters and sends `meters` events.
    /// Only while the window shows them: in the tray they cost for nothing (R9).
    pub fn set_metering(&self, on: bool) {
        if !on {
            lock(&self.meters).clear();
        }
        self.with_mixer(|m| m.set_metering(on));
    }

    pub fn set_notice(&self, app: &AppHandle, notice: String) {
        *lock(&self.notice) = Some(notice);
        self.send_view(app);
    }

    pub fn view(&self) -> View {
        View { mixer: lock(&self.shown).clone(), notice: lock(&self.notice).clone() }
    }

    fn send_view(&self, app: &AppHandle) {
        // Without a window nobody listens, which is fine.
        let _ = app.emit("view", self.view());
    }

    pub fn meters(&self) -> Vec<MeterState> {
        lock(&self.meters).clone()
    }

    pub fn settings_view(&self) -> SettingsView {
        let settings = self.settings();
        let dark = window::windows_is_dark();
        let theme = settings.themes.current(dark);
        SettingsView {
            open: self.settings_open.load(SeqCst),
            device: settings.device,
            autostart: Autostart::open(&self.program_name).is_ok_and(|a| a.is_on()),
            hotkey: hotkey::label(&settings.hotkey),
            recording: self.recording(),
            hotkey_problem: lock(&self.hotkey_problem).clone(),
            role_names: settings
                .ducking
                .roles
                .keys()
                .map(|id| (id.clone(), program_name(Path::new(id))))
                .collect(),
            ducking: settings.ducking.sane(),
            color: settings.color,
            drawn_color: MAIN_COLOR,
            skin: Skin::new(settings.color),
            themes: settings.themes.all(dark),
            own_theme: settings.themes.is_own(),
            palette: theme.colors.palette(),
            colors: theme.colors,
            theme: theme.id,
        }
    }

    pub fn send_settings(&self, app: &AppHandle) {
        let _ = app.emit("settings", self.settings_view());
    }

    pub fn set_settings_open(&self, app: &AppHandle, open: bool) {
        self.settings_open.store(open, SeqCst);
        if !open {
            self.set_recording(false);
            // A refused combination is no news while the old one works.
            if hotkey::works(app) {
                self.set_hotkey_problem(None);
            }
        }
    }

    pub fn recording(&self) -> bool {
        self.recording.load(SeqCst)
    }

    pub fn set_recording(&self, recording: bool) {
        self.recording.store(recording, SeqCst);
    }

    pub fn set_hotkey_problem(&self, problem: Option<String>) {
        *lock(&self.hotkey_problem) = problem;
    }

    pub fn set_autostart(&self, on: bool) -> Result<(), Box<dyn std::error::Error>> {
        let autostart = Autostart::open(&self.program_name)?;
        if on {
            autostart.turn_on(&std::env::current_exe()?)?;
        } else {
            autostart.turn_off()?;
        }
        Ok(())
    }

    /// On at the very first start (R10), later whatever the user chose. A
    /// build under development must not get into the autostart by itself.
    pub fn prepare_autostart(&self, app: &AppHandle) {
        if cfg!(debug_assertions) {
            return;
        }
        if self.settings().autostart_decided {
            if let (Ok(autostart), Ok(exe)) = (Autostart::open(&self.program_name), std::env::current_exe()) {
                let _ = autostart.update_path(&exe);
            }
        } else if self.set_autostart(true).is_ok() {
            self.change_settings(app, |s| s.autostart_decided = true);
        }
    }

    /// Runs on the engine thread.
    pub fn on_mixer_event(&self, app: &AppHandle, event: MixerEvent) {
        match event {
            MixerEvent::State(state) => {
                *lock(&self.shown) = state;
                self.send_view(app);
            }
            MixerEvent::Boosts(boosts) => self.change_settings(app, |s| s.boosts = boosts),
            MixerEvent::Meters(meters) => {
                // Without a window nobody listens, which is fine.
                let _ = app.emit("meters", &meters);
                *lock(&self.meters) = meters;
            }
            MixerEvent::NeedsGuard(true) => {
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
            MixerEvent::NeedsGuard(false) => {
                if let Some(mut guard) = lock(&self.guard).take() {
                    let _ = guard.kill();
                    let _ = guard.wait();
                }
            }
        }
    }

    /// Ends all boosts and ducking. The volumes are back when this returns.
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
