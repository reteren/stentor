//! Does the level meter of a session see the sound before or after its volume?
//! Uses an inaudible tone in a player of its own.
//!
//! Run: `cargo run --release -p stentor-audio --example meter_probe`

mod common;

use std::thread::sleep;
use std::time::{Duration, Instant};

use stentor_audio::SessionVolume;

const TONE_PEAK: f32 = 0.004;

fn main() -> common::Res {
    wasapi::initialize_mta().ok()?;
    if common::is_player() {
        return common::play_tone(TONE_PEAK);
    }
    let mut child = common::spawn_player()?;
    let session = common::session_of(&child)?;
    let control = SessionVolume::open(&session.device_id, &session.instance_id)?;
    println!("tone peak {TONE_PEAK}");
    for (volume, muted) in
        [(1.0, false), (0.5, false), (0.1, false), (0.001, false), (0.0, false), (1.0, true)]
    {
        control.set(volume, muted)?;
        sleep(Duration::from_millis(300));
        let mut peaks = Vec::new();
        for _ in 0..20 {
            peaks.push(control.peak()?);
            sleep(Duration::from_millis(20));
        }
        let (low, high) = peaks.iter().fold((f32::MAX, 0.0f32), |(l, h), p| (l.min(*p), h.max(*p)));
        println!("volume {volume:<6} muted {muted:<5} meter {low:.7}..{high:.7}");
    }
    control.set(1.0, false)?;
    let start = Instant::now();
    for _ in 0..1000 {
        control.peak()?;
    }
    println!("one reading takes {:?}", start.elapsed() / 1000);
    child.kill()?;
    child.wait()?;
    Ok(())
}
