//! Measures the silence when a program crosses 100 %. Uses only a
//! player of its own with an inaudible 19 kHz tone.
//!
//! Run: `cargo run --release -p stentor-audio --example crossing`

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;

use common::{session_of, Recorder, Res, Source};
use stentor_audio::{set_session_state, Mixer, MixerEvent};
use stentor_core::Ducking;

const TONE_PEAK: f32 = 0.004;
const SAFE_OUTPUT: f32 = 0.01;
/// One envelope point per millisecond.
const WINDOW: usize = 48;

/// Loudest sample of the left channel in every millisecond.
fn envelope(samples: &[f32]) -> Vec<f32> {
    let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
    left.chunks(WINDOW).map(|w| w.iter().fold(0.0f32, |m, s| m.max(s.abs())) / SAFE_OUTPUT).collect()
}

/// Longest run of silence. The program itself is recorded at its own volume,
/// the copy at [`SAFE_OUTPUT`]; `envelope` undoes that for the copy.
fn describe(env: &[f32], expected: f32) -> String {
    let mut longest = 0;
    let mut run = 0;
    let mut total = 0;
    for &e in env {
        if e < expected * 0.5 {
            run += 1;
            total += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    format!("longest dip {longest} ms, {total} ms below half")
}

fn main() -> Res {
    if common::is_player() {
        wasapi::initialize_mta().ok()?;
        return common::play_tone(TONE_PEAK);
    }
    wasapi::initialize_mta().ok()?;
    let _holder = common::hold_own_output(SAFE_OUTPUT)?;
    let folder = tempfile::tempdir()?;
    let mut child = common::spawn_player()?;
    let session = session_of(&child)?;
    set_session_state(&session.device_id, &session.instance_id, 1.0, false)?;
    let id = session.exe.to_string_lossy().into_owned();

    let boosting = Arc::new(Mutex::new(false));
    let mut mixer = Mixer::start(
        &folder.path().join("recovery.json"),
        None,
        BTreeMap::new(),
        BTreeMap::new(),
        Ducking::default(),
        {
            let boosting = boosting.clone();
            move |event| {
                if let MixerEvent::NeedsGuard(on) = event {
                    *boosting.lock().unwrap() = on;
                }
            }
        },
    )?;
    mixer.set_watched(true);
    let recorder = Recorder::start(Source::Own)?;
    sleep(Duration::from_millis(800));
    mixer.set_volume(&id, 1.0);
    sleep(Duration::from_millis(500));

    for round in 0..5 {
        let _ = recorder.read()?;
        sleep(Duration::from_millis(200));
        mixer.set_volume(&id, 1.02);
        sleep(Duration::from_millis(1500));
        let up = envelope(&recorder.read()?);
        println!("up   {round}: {}", describe(&up, TONE_PEAK));
        mixer.set_volume(&id, 0.98);
        sleep(Duration::from_millis(1500));
        let down = envelope(&recorder.read()?);
        println!("down {round}: {}", describe(&down, TONE_PEAK * 0.98));
        sleep(Duration::from_millis(300));
    }
    mixer.stop();
    child.kill()?;
    child.wait()?;
    Ok(())
}
