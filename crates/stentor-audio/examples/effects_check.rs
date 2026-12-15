//! Checks equalizer, balance and pitch through the whole engine on this machine
//! without touching other programs.
//!
//! A child plays an inaudible 19 kHz tone; the check changes its sound and
//! records its own output, held at 20 %. Pitch goes up only, so that the tone
//! stays inaudible.
//!
//! Run: `cargo run --release -p stentor-audio --example effects_check`

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{session_of, Recorder, Res, Source};
use stentor_audio::{list_sessions, set_session_state, Mixer, MixerEvent, MixerState, Recovery};
use stentor_core::{Ducking, Effects, BOOST_SESSION_VOLUME};

/// The recording also holds the original at 0.001. At 1 % of our own output that
/// would be a fifth of the copy.
const SAFE_OUTPUT: f32 = 0.2;
const TONE_PEAK: f32 = 0.004;
const TONE: f32 = 19_000.0;
const VOLUME: f32 = 0.5;

/// Amplitude of one frequency in each ear, scaled back to what would be heard.
fn heard(recorder: &Recorder, freq: f32) -> Res<[f32; 2]> {
    let _ = recorder.read()?;
    sleep(Duration::from_millis(600));
    let sound = recorder.read()?;
    Ok([0, 1].map(|ear| {
        // Windows of 50 ms: a jump of the pitch shifter moves the phase.
        let ear: Vec<f32> = sound.iter().skip(ear).step_by(2).copied().collect();
        let windows: Vec<f32> = ear
            .as_chunks::<2400>()
            .0
            .iter()
            .map(|window| {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (n, s) in window.iter().enumerate() {
                    let w = n as f64 * f64::from(freq) * std::f64::consts::TAU / 48_000.0;
                    re += f64::from(*s) * w.cos();
                    im += f64::from(*s) * w.sin();
                }
                (2.0 * (re * re + im * im).sqrt() / 2400.0) as f32
            })
            .collect();
        windows.iter().sum::<f32>() / windows.len().max(1) as f32 / SAFE_OUTPUT
    }))
}

fn wait(mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !done() && start.elapsed() < Duration::from_secs(4) {
        sleep(Duration::from_millis(10));
    }
    done()
}

fn main() -> Res {
    wasapi::initialize_mta().ok()?;
    if common::is_player() {
        return common::play_tone(TONE_PEAK);
    }
    let _holder = common::hold_own_output(SAFE_OUTPUT)?;
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("recovery.json");
    let mut child = common::spawn_player()?;
    let session = session_of(&child)?;
    set_session_state(&session.device_id, &session.instance_id, VOLUME, false)?;
    let id = session.exe.to_string_lossy().into_owned();
    let others = || -> Res<BTreeMap<String, (f32, bool)>> {
        Ok(list_sessions(None)?
            .into_iter()
            .filter(|s| s.exe != session.exe)
            .map(|s| (s.instance_id, (s.volume, s.muted)))
            .collect())
    };
    let before = others()?;
    let volume = || session_of(&child).map(|s| s.volume).unwrap_or(-1.0);

    let seen = Arc::new(Mutex::new(MixerState::default()));
    let mut mixer = Mixer::start(&file, None, BTreeMap::new(), BTreeMap::new(), Ducking::default(), {
        let seen = seen.clone();
        move |event| {
            if let MixerEvent::State(state) = event {
                *seen.lock().unwrap() = state;
            }
        }
    })?;
    mixer.set_watched(true);
    let recorder = Recorder::start(Source::Own)?;
    wait(|| seen.lock().unwrap().programs.iter().any(|p| p.id == id));

    let mut failed = false;
    let mut report = |name: &str, ok: bool, details: String| {
        println!("{} {name}: {details}", if ok { "ok  " } else { "FAIL" });
        failed |= !ok;
    };
    let full = TONE_PEAK * VOLUME;
    let near = |a: f32, b: f32| (a / b - 1.0).abs() < 0.05;

    let mut effects = Effects { balance: 0.5, ..Effects::default() };
    mixer.set_effects(&id, effects);
    let captured = wait(|| volume() == BOOST_SESSION_VOLUME);
    sleep(Duration::from_millis(400));
    let [left, right] = heard(&recorder, TONE)?;
    let ok = captured && near(left, full * 0.5) && near(right, full);
    report("balance at 50 % volume", ok, format!("left {left:.5}, right {right:.5}, full is {full:.5}"));

    effects.balance = 0.0;
    effects.bands[6].freq = TONE;
    effects.bands[6].gain = 6.0;
    mixer.set_effects(&id, effects);
    sleep(Duration::from_millis(300));
    let up = heard(&recorder, TONE)?[0];
    effects.bands[6].gain = -12.0;
    mixer.set_effects(&id, effects);
    sleep(Duration::from_millis(300));
    let down = heard(&recorder, TONE)?[0];
    let ok = near(up, full * 1.995) && near(down, full * 0.251);
    report("equalizer +6 and -12 dB", ok, format!("{:.2} and {:.2} times", up / full, down / full));

    mixer.set_effects(&id, Effects { pitch: 1.0, ..Effects::default() });
    sleep(Duration::from_millis(400));
    let (old, new) = (heard(&recorder, TONE)?[0], heard(&recorder, TONE * 2f32.powf(1.0 / 12.0))?[0]);
    // A tone this high loses some to the interpolation.
    report("pitch one semitone up", new > old * 5.0, format!("19.0 kHz {old:.5}, 20.1 kHz {new:.5}"));

    mixer.set_volume(&id, 0.3);
    let saved = wait(|| Recovery::open(&file).is_ok_and(|r| r.entries().iter().any(|e| e.volume == 0.3)));
    report("recovery file follows the fader", saved && volume() == BOOST_SESSION_VOLUME, format!("{saved}"));

    mixer.set_effects(&id, Effects::default());
    let back = wait(|| (volume() - 0.3).abs() < 0.002);
    report("without effects Windows plays it again", back, format!("volume {}", volume()));

    mixer.set_effects(&id, effects);
    wait(|| volume() == BOOST_SESSION_VOLUME);
    set_session_state(&session.device_id, &session.instance_id, 0.6, false)?;
    let taken = wait(|| seen.lock().unwrap().programs.iter().any(|p| p.id == id && p.volume == 0.6));
    let again = wait(|| volume() == BOOST_SESSION_VOLUME);
    report("a change in Windows moves the fader, effects return", taken && again, format!("{taken} {again}"));

    mixer.stop();
    let left = Recovery::open(&file)?.entries().len();
    let now = volume();
    report(
        "quitting gives the volume back",
        (now - 0.6).abs() < 0.002 && left == 0,
        format!("{now}, {left} left"),
    );
    child.kill()?;
    child.wait()?;
    let after = others()?;
    let changed = before.iter().filter(|(k, v)| after.get(*k).is_some_and(|now| now != *v)).count();
    report("other programs are untouched", changed == 0, format!("{} checked", before.len()));
    if failed {
        return Err("some checks failed".into());
    }
    Ok(())
}
