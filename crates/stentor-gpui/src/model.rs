//! What the window shows and where its changes go. The window only shows this and calls its methods:
//! it computes nothing itself (AGENTS.md).

use std::collections::{BTreeMap, HashMap};

use stentor_audio::{MasterState, MeterState, MixerState};
use stentor_core::{Color, Ducking, Effects};

/// The settings as the window shows them.
#[derive(Clone, Debug)]
pub struct Prefs {
    pub open: bool,
    /// The device the mixer opens on; `None` follows the Windows default.
    pub device: Option<String>,
    pub autostart: bool,
    /// As people write it, like `Ctrl+J`.
    pub hotkey: String,
    pub recording: bool,
    pub hotkey_problem: Option<String>,
    pub ducking: Ducking,
    /// Names of the programs with a role, which may not run now.
    pub role_names: BTreeMap<String, String>,
    /// The main color of the skin.
    pub color: Color,
    /// The window's size in percent; `None` fits it to the screen.
    pub zoom: Option<u16>,
}

/// Where the window's changes go: the real engine, or the demo of the debug build.
pub trait Backend {
    fn set_volume(&mut self, model: &mut Model, program: &str, volume: f32);
    fn set_muted(&mut self, model: &mut Model, program: &str, muted: bool);
    /// `last` is false while the hand still moves.
    fn set_effects(&mut self, model: &mut Model, program: &str, effects: Effects, last: bool);
    fn select_device(&mut self, model: &mut Model, device: Option<String>);
    fn set_master(&mut self, model: &mut Model, volume: f32, muted: bool);
    fn set_default_device(&mut self, model: &mut Model, device: Option<String>);
    fn set_autostart(&mut self, model: &mut Model, on: bool);
    fn record_hotkey(&mut self, model: &mut Model, on: bool);
    fn set_hotkey(&mut self, model: &mut Model, press: stentor_core::KeyPress);
    fn set_ducking(&mut self, model: &mut Model, ducking: Ducking, last: bool);
    fn set_color(&mut self, model: &mut Model, color: Color, last: bool);
    fn set_zoom(&mut self, model: &mut Model, zoom: Option<u16>);
    fn open_settings(&mut self, model: &mut Model, open: bool);
    /// The equalizer's curve in dB at `points` frequencies, 20 Hz to 20 kHz on the log scale.
    fn eq_curve(&self, effects: &Effects, points: usize) -> Vec<f32>;
    /// Raw RGBA of a square icon.
    fn icon(&self, program: &str) -> Option<Vec<u8>>;
    /// Hides the mixer to the tray.
    fn hide(&mut self, model: &mut Model);
    /// Takes the last change back; false when there is none.
    fn undo(&mut self, _model: &mut Model) -> bool {
        false
    }
    /// Takes the last undone change again; false when there is none.
    fn redo(&mut self, _model: &mut Model) -> bool {
        false
    }
}

pub struct Model {
    pub mixer: MixerState,
    pub meters: HashMap<String, MeterState>,
    pub notice: Option<String>,
    /// The device's own volume and level.
    pub master: Option<MasterState>,
    pub prefs: Prefs,
}
