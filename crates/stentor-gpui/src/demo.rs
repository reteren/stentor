//! Debug builds only: the window on made-up programs, the same as the web window's mock
//! (`design-refs/gpui/web/mock-core.ts`), so that the two can be compared pixel by pixel.

use std::collections::{BTreeMap, HashMap};

use stentor_audio::{DeviceState, MasterState, MeterState, MixerState, ProgramState};
use stentor_core::{Band, Color, Ducking, Effects, Role, VoiceTuning, MAIN_COLOR};

use crate::model::{Backend, Model, Prefs};

/// `STENTOR_DEMO` holds the mock's query: `settings=1`, `scene=empty` (or `one`, `long`), `color=2fbf4f`, `notice=...`, `zoom=85`.
#[derive(Default)]
pub struct Query(HashMap<String, String>);

impl Query {
    pub fn from_env() -> Option<Self> {
        let raw = std::env::var("STENTOR_DEMO").ok()?;
        let pairs =
            raw.split('&').filter_map(|pair| pair.split_once('=')).map(|(k, v)| (k.to_owned(), v.to_owned()));
        Some(Self(pairs.collect()))
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }
}

fn program(id: &str, name: &str, volume: f32) -> ProgramState {
    let mut effects = Effects::default();
    effects.bands[2] = Band { freq: effects.bands[2].freq, gain: 9. };
    ProgramState {
        id: format!(r"C:\Apps\{id}.exe"),
        name: name.to_owned(),
        volume,
        muted: false,
        level: volume,
        active: true,
        problem: None,
        effects,
    }
}

pub fn model(query: &Query) -> Model {
    let scene = query.get("scene").unwrap_or("busy");
    let programs = match scene {
        "empty" => Vec::new(),
        "one" => vec![program("spotify", "Spotify", 0.8)],
        // A name longer than the box above the equalizer.
        "long" => vec![
            program("audiodg", "Windows Audio Device Graph Isolation", 1.0),
            program("spotify", "Spotify", 0.8),
        ],
        _ => vec![
            ProgramState { level: 0.19, ..program("spotify", "Spotify", 0.62) },
            program("discord", "Discord", 1.0),
            program("chrome", "Google Chrome", 1.45),
            ProgramState { active: false, ..program("game", "Hollow Knight: Silksong", 0.35) },
            ProgramState { muted: true, ..program("obs", "OBS Studio", 1.0) },
            program("vlc", "VLC media player", 0.9),
        ],
    };
    // The mock's meters, frozen.
    let levels = [0.72, 0.58, 0.93, 0., 0., 0.46];
    let meters = programs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let level = if p.active && !p.muted { levels.get(i).copied().unwrap_or(0.5) } else { 0. };
            (p.id.clone(), MeterState { id: p.id.clone(), level, peak: level })
        })
        .collect();
    let devices = vec![
        DeviceState { id: "d1".into(), name: "Speakers (Realtek(R) Audio)".into() },
        DeviceState { id: "d2".into(), name: "Headphones (WH-1000XM5)".into() },
    ];
    let device = (scene != "nodevice").then(|| "d1".to_owned());
    let discord = r"C:\Apps\discord.exe".to_owned();
    let spotify = r"C:\Apps\spotify.exe".to_owned();
    let ducking = Ducking {
        on: true,
        roles: BTreeMap::from([(discord.clone(), Role::Voice), (spotify.clone(), Role::Quieter)]),
        threshold_db: -40.,
        depth: 0.3,
        voices: BTreeMap::from([(discord.clone(), VoiceTuning { quiet: 0.3, loud: 0.8, lift_db: 6. })]),
        strengths: BTreeMap::from([(spotify.clone(), 1.)]),
        down_ms: 200,
        back_ms: 1000,
    };
    let color =
        query.get("color").and_then(|hex| u32::from_str_radix(hex, 16).ok()).map_or(MAIN_COLOR, Color::hex);
    Model {
        mixer: MixerState { devices, chosen: None, device, programs },
        meters,
        notice: query.get("notice").map(|n| n.replace("%20", " ")),
        master: Some(MasterState { volume: 0.8, muted: false, peak: 0.6 }),
        prefs: Prefs {
            open: query.get("settings") == Some("1"),
            device: None,
            autostart: true,
            hotkey: "Ctrl+J".into(),
            recording: false,
            hotkey_problem: None,
            ducking,
            role_names: BTreeMap::from([(discord, "Discord".into()), (spotify, "Spotify".into())]),
            color,
            zoom: query.get("zoom").and_then(|z| z.parse().ok()),
        },
    }
}

/// Changes stay in the window, as in the mock.
pub struct Demo;

impl Backend for Demo {
    fn set_volume(&mut self, model: &mut Model, program: &str, volume: f32) {
        if let Some(p) = model.mixer.programs.iter_mut().find(|p| p.id == program) {
            p.volume = volume;
            p.level = volume;
        }
    }

    fn set_muted(&mut self, model: &mut Model, program: &str, muted: bool) {
        if let Some(p) = model.mixer.programs.iter_mut().find(|p| p.id == program) {
            p.muted = muted;
        }
    }

    fn set_effects(&mut self, model: &mut Model, program: &str, effects: Effects, _last: bool) {
        if let Some(p) = model.mixer.programs.iter_mut().find(|p| p.id == program) {
            p.effects = effects;
        }
    }

    fn select_device(&mut self, model: &mut Model, device: Option<String>) {
        model.mixer.chosen = device;
    }

    fn set_master(&mut self, model: &mut Model, volume: f32, muted: bool) {
        model.master = Some(MasterState { volume, muted, peak: 0.6 });
    }

    fn set_default_device(&mut self, model: &mut Model, device: Option<String>) {
        model.prefs.device = device;
    }

    fn set_autostart(&mut self, model: &mut Model, on: bool) {
        model.prefs.autostart = on;
    }

    fn record_hotkey(&mut self, model: &mut Model, on: bool) {
        model.prefs.recording = on;
    }

    fn set_hotkey(&mut self, model: &mut Model, press: stentor_core::KeyPress) {
        if let Ok(hotkey) = stentor_core::hotkey(&press) {
            model.prefs.hotkey = hotkey;
        }
        model.prefs.recording = false;
    }

    fn set_ducking(&mut self, model: &mut Model, ducking: Ducking, _last: bool) {
        model.prefs.ducking = ducking;
    }

    fn set_color(&mut self, model: &mut Model, color: Color, _last: bool) {
        model.prefs.color = color;
    }

    fn set_zoom(&mut self, model: &mut Model, zoom: Option<u16>) {
        model.prefs.zoom = zoom;
    }

    fn open_settings(&mut self, model: &mut Model, open: bool) {
        model.prefs.open = open;
    }

    fn eq_curve(&self, effects: &Effects, points: usize) -> Vec<f32> {
        // The web window's demo drew this bump for its starting effects; the screenshots compare against it.
        // Anything the hand changed is computed for real.
        let mut start = Effects::default();
        start.bands[2].gain = 9.;
        if *effects == start {
            (0..points).map(|i| 9. * (-((i as f32 - 65.) / 12.).powi(2)).exp()).collect()
        } else {
            effects.curve(48_000, points)
        }
    }

    fn icon(&self, program: &str) -> Option<Vec<u8>> {
        let colors: [(&str, [u8; 3]); 6] = [
            ("spotify", [30, 215, 96]),
            ("discord", [88, 101, 242]),
            ("chrome", [234, 67, 53]),
            ("game", [180, 160, 120]),
            ("obs", [60, 60, 70]),
            ("vlc", [255, 136, 0]),
        ];
        let [r, g, b] = colors.iter().find(|(k, _)| program.contains(k)).map_or(colors[3].1, |c| c.1);
        let size = 32;
        let mut pixels = vec![0u8; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                let (dx, dy) = ((x as f32 - 15.5).abs(), (y as f32 - 15.5).abs());
                let inside = dx < 13. && dy < 13. && (dx < 9. || dy < 9. || (dx - 9.).hypot(dy - 9.) < 4.);
                if inside {
                    pixels[(y * size + x) * 4..][..4].copy_from_slice(&[r, g, b, 255]);
                }
            }
        }
        Some(pixels)
    }

    fn hide(&mut self, _model: &mut Model) {}
}
