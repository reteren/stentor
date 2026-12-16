//! Does a program that starts playing while the window is open move to the front? Our own player plays an
//! inaudible 19 kHz tone; no command goes to any program.
//!
//! Run: `cargo run --release -p stentor-audio --example order_check`

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;

use stentor_audio::{Mixer, MixerEvent, MixerState};
use stentor_core::Ducking;

fn names(state: &Arc<Mutex<MixerState>>) -> Vec<String> {
    state.lock().unwrap().programs.iter().map(|p| p.name.clone()).collect()
}

fn main() -> common::Res {
    wasapi::initialize_mta().ok()?;
    if common::is_player() {
        return common::play_tone(0.004);
    }
    let recovery = std::env::temp_dir().join("stentor-order-check.json");
    let state = Arc::new(Mutex::new(MixerState::default()));
    let mixer = Mixer::start(&recovery, None, BTreeMap::new(), BTreeMap::new(), Ducking::default(), {
        let state = state.clone();
        move |event| {
            if let MixerEvent::State(s) = event {
                *state.lock().unwrap() = s;
            }
        }
    })?;
    mixer.set_watched(true);
    sleep(Duration::from_secs(3));
    println!("window open:      {:?}", names(&state));
    let mut child = common::spawn_player()?;
    sleep(Duration::from_secs(2));
    println!("player started:   {:?}", names(&state));
    let _ = child.kill();
    drop(mixer);
    let _ = std::fs::remove_file(&recovery);
    Ok(())
}
