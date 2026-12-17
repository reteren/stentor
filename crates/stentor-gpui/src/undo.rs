//! Ctrl+Z and Ctrl+Shift+Z: every change the window sends is remembered with what it replaced. The steps
//! themselves are `stentor_core::History`; this only names what changed and puts old values back.

use std::time::Instant;

use stentor_core::{Color, Ducking, Effects, History, KeyPress};

use crate::model::{Backend, Model};

/// What a step changed.
#[derive(Clone, Debug, PartialEq)]
enum Key {
    Volume(String),
    Muted(String),
    Effects(String),
    Master,
    DefaultDevice,
    Autostart,
    Ducking,
    Color,
    Zoom,
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Volume(f32),
    On(bool),
    Effects(Effects),
    Master(f32, bool),
    Device(Option<String>),
    Ducking(Box<Ducking>),
    Color(Color),
    Zoom(Option<u16>),
}

/// A backend that remembers. Changes made by undo and redo are not remembered again.
pub struct Undoable {
    inner: Box<dyn Backend>,
    history: History<Key, Value>,
}

impl Undoable {
    pub fn new(inner: Box<dyn Backend>) -> Self {
        Self { inner, history: History::default() }
    }

    fn remember(&mut self, key: Key, before: Option<Value>, after: Value) {
        if let Some(before) = before {
            self.history.record(key, before, after, Instant::now());
        }
    }

    /// Puts `value` back on `key`, through the backend.
    fn put(&mut self, model: &mut Model, key: Key, value: Value) {
        let inner = &mut self.inner;
        match (key, value) {
            (Key::Volume(id), Value::Volume(v)) => inner.set_volume(model, &id, v),
            (Key::Muted(id), Value::On(on)) => inner.set_muted(model, &id, on),
            (Key::Effects(id), Value::Effects(fx)) => inner.set_effects(model, &id, fx, true),
            (Key::Master, Value::Master(volume, muted)) => inner.set_master(model, volume, muted),
            (Key::DefaultDevice, Value::Device(device)) => inner.set_default_device(model, device),
            (Key::Autostart, Value::On(on)) => inner.set_autostart(model, on),
            (Key::Ducking, Value::Ducking(ducking)) => inner.set_ducking(model, *ducking, true),
            (Key::Color, Value::Color(color)) => inner.set_color(model, color, true),
            (Key::Zoom, Value::Zoom(zoom)) => inner.set_zoom(model, zoom),
            _ => {}
        }
    }
}

fn program<'a>(model: &'a Model, id: &str) -> Option<&'a stentor_audio::ProgramState> {
    model.mixer.programs.iter().find(|p| p.id == id)
}

impl Backend for Undoable {
    fn set_volume(&mut self, model: &mut Model, program_id: &str, volume: f32) {
        let before = program(model, program_id).map(|p| Value::Volume(p.volume));
        self.remember(Key::Volume(program_id.to_owned()), before, Value::Volume(volume));
        self.inner.set_volume(model, program_id, volume);
    }

    fn set_muted(&mut self, model: &mut Model, program_id: &str, muted: bool) {
        let before = program(model, program_id).map(|p| Value::On(p.muted));
        self.remember(Key::Muted(program_id.to_owned()), before, Value::On(muted));
        self.inner.set_muted(model, program_id, muted);
    }

    fn set_effects(&mut self, model: &mut Model, program_id: &str, effects: Effects, last: bool) {
        let before = program(model, program_id).map(|p| Value::Effects(p.effects));
        self.remember(Key::Effects(program_id.to_owned()), before, Value::Effects(effects.sane()));
        self.inner.set_effects(model, program_id, effects, last);
    }

    fn select_device(&mut self, model: &mut Model, device: Option<String>) {
        self.inner.select_device(model, device);
    }

    fn set_master(&mut self, model: &mut Model, volume: f32, muted: bool) {
        let before = model.master.map(|m| Value::Master(m.volume, m.muted));
        self.remember(Key::Master, before, Value::Master(volume, muted));
        self.inner.set_master(model, volume, muted);
    }

    fn set_default_device(&mut self, model: &mut Model, device: Option<String>) {
        let before = Some(Value::Device(model.prefs.device.clone()));
        self.remember(Key::DefaultDevice, before, Value::Device(device.clone()));
        self.inner.set_default_device(model, device);
    }

    fn set_autostart(&mut self, model: &mut Model, on: bool) {
        self.remember(Key::Autostart, Some(Value::On(model.prefs.autostart)), Value::On(on));
        self.inner.set_autostart(model, on);
    }

    fn record_hotkey(&mut self, model: &mut Model, on: bool) {
        self.inner.record_hotkey(model, on);
    }

    fn set_hotkey(&mut self, model: &mut Model, press: KeyPress) {
        self.inner.set_hotkey(model, press);
    }

    fn set_ducking(&mut self, model: &mut Model, ducking: Ducking, last: bool) {
        let before = Some(Value::Ducking(Box::new(model.prefs.ducking.clone())));
        self.remember(Key::Ducking, before, Value::Ducking(Box::new(ducking.clone().sane())));
        self.inner.set_ducking(model, ducking, last);
    }

    fn set_color(&mut self, model: &mut Model, color: Color, last: bool) {
        self.remember(Key::Color, Some(Value::Color(model.prefs.color)), Value::Color(color));
        self.inner.set_color(model, color, last);
    }

    fn set_zoom(&mut self, model: &mut Model, zoom: Option<u16>) {
        self.remember(Key::Zoom, Some(Value::Zoom(model.prefs.zoom)), Value::Zoom(zoom));
        self.inner.set_zoom(model, zoom);
    }

    fn open_settings(&mut self, model: &mut Model, open: bool) {
        self.inner.open_settings(model, open);
    }

    fn eq_curve(&self, effects: &Effects, points: usize) -> Vec<f32> {
        self.inner.eq_curve(effects, points)
    }

    fn icon(&self, program_id: &str) -> Option<Vec<u8>> {
        self.inner.icon(program_id)
    }

    fn hide(&mut self, model: &mut Model) {
        self.inner.hide(model);
    }

    fn undo(&mut self, model: &mut Model) -> bool {
        let Some(step) = self.history.undo() else { return false };
        let (key, value) = (step.key.clone(), step.before.clone());
        self.put(model, key, value);
        true
    }

    fn redo(&mut self, model: &mut Model) -> bool {
        let Some(step) = self.history.redo() else { return false };
        let (key, value) = (step.key.clone(), step.after.clone());
        self.put(model, key, value);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::{self, Demo};

    fn volume(model: &Model, id: &str) -> f32 {
        program(model, id).unwrap().volume
    }

    #[test]
    fn undo_and_redo_put_values_back() {
        let mut model = demo::model(&demo::Query::default());
        let id = model.mixer.programs[0].id.clone();
        let start = volume(&model, &id);
        let mut backend = Undoable::new(Box::new(Demo));
        backend.set_volume(&mut model, &id, 1.2);
        backend.set_volume(&mut model, &id, 1.5);
        backend.set_color(&mut model, Color::hex(0x2080ff), true);
        assert!(backend.undo(&mut model));
        assert_eq!(model.prefs.color, stentor_core::MAIN_COLOR);
        assert!(backend.undo(&mut model));
        assert_eq!(volume(&model, &id), start);
        assert!(!backend.undo(&mut model));
        assert!(backend.redo(&mut model));
        assert_eq!(volume(&model, &id), 1.5);
        assert!(backend.redo(&mut model));
        assert_eq!(model.prefs.color, Color::hex(0x2080ff));
        assert!(!backend.redo(&mut model));
    }
}
