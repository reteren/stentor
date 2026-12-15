//! Measures the delay that boosting adds.
//!
//! A child plays a short 19 kHz burst once a second and is boosted to 200 %.
//! The output device then plays the attenuated original and, a little later,
//! its copy. Both are in one recording, so no clocks have to be compared.
//!
//! Nothing is audible: the child stays silent until it is attenuated, and the
//! copy is held at 0.1 %. Other programs may play: the recording is filtered to
//! 19 kHz and the bursts are combined.
//!
//! Run: `cargo run --release -p stentor-audio --example latency -- [seconds]`

mod common;

use std::f32::consts::TAU;
use std::thread::sleep;
use std::time::Duration;

use common::{render_client, session_of, Recorder, Res, Source};
use stentor_audio::{BoostStream, Recovery, Supervision};
use stentor_core::{plan_volume, BOOST_SESSION_VOLUME};
use wasapi::initialize_mta;

const RATE: usize = 48_000;
const FREQ: f32 = 19_000.0;
/// The original leaves the device at 0.0005, the copy at 0.001.
const BURST_PEAK: f32 = 0.5;
const OWN_OUTPUT: f32 = 0.001;
/// 5 ms.
const BURST_FRAMES: usize = RATE / 200;
/// Silent seconds at the start, until the child is attenuated.
const QUIET_SECONDS: usize = 4;
/// Filter length: 19 kHz fits a whole number of times.
const FILTER: usize = 48;

fn play() -> Res {
    let client = render_client()?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;
    client.start_stream()?;
    let mut n = 0;
    loop {
        let mut bytes = Vec::new();
        for _ in 0..client.get_available_space_in_frames()? {
            let in_burst = n >= QUIET_SECONDS * RATE && n % RATE < BURST_FRAMES;
            let peak = if in_burst { BURST_PEAK } else { 0.0 };
            let sample = ((n % RATE) as f32 * FREQ * TAU / RATE as f32).sin() * peak;
            n += 1;
            bytes.extend_from_slice(&sample.to_le_bytes());
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        render.write_to_device(&bytes, None)?;
        event.wait_for_event(1000)?;
    }
}

/// Loudness of 19 kHz around every frame.
fn envelope(left: &[f32]) -> Vec<f32> {
    let parts: Vec<(f32, f32)> = left
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (sin, cos) = ((i % FILTER) as f32 * FREQ * TAU / RATE as f32).sin_cos();
            (s * sin, s * cos)
        })
        .collect();
    parts
        .windows(FILTER)
        .map(|w| {
            let (s, c) = w.iter().fold((0.0, 0.0), |(s, c), p| (s + p.0, c + p.1));
            (s * s + c * c).sqrt() * 2.0 / FILTER as f32
        })
        .collect()
}

/// Delay of the copy in frames. Adds all seconds up first: the bursts repeat
/// exactly, the sound of other programs does not and averages out.
fn delay(left: &[f32]) -> Option<usize> {
    let seconds = left.len() / RATE;
    let mut sum: Vec<f32> =
        (0..RATE).map(|i| (0..seconds).map(|s| left[s * RATE + i]).sum::<f32>() / seconds as f32).collect();
    sum.extend_from_within(..FILTER - 1);
    let folded = envelope(&sum);
    let loudest = |from: usize, len: usize| {
        (from..from + len).map(|i| i % RATE).max_by(|&a, &b| folded[a].total_cmp(&folded[b]))
    };
    let mut sorted = folded.clone();
    sorted.sort_by(f32::total_cmp);
    let background = sorted[RATE / 2];

    // The copy is the loudest burst, the original the next one in the 300 ms before it.
    let copy = loudest(0, RATE)?;
    let ms = RATE / 1000;
    let original = loudest(copy + RATE - 300 * ms, 290 * ms)?;
    if folded[original] < background * 4.0 {
        return None;
    }
    // Where each burst reaches half of its own height.
    let rise = |peak: usize| (0..10 * ms).find(|b| folded[(peak + RATE - b) % RATE] < folded[peak] / 2.0);
    let distance = (copy + RATE - original) % RATE;
    Some(distance + rise(original)? - rise(copy)?)
}

fn main() -> Res {
    if common::is_player() {
        initialize_mta().ok()?;
        return play();
    }
    initialize_mta().ok()?;
    let seconds: usize = std::env::args().nth(1).map_or(Ok(60), |n| n.parse())?;
    let _holder = common::hold_own_output(OWN_OUTPUT)?;
    let folder = tempfile::tempdir()?;
    let mut recovery = Recovery::open(&folder.path().join("recovery.json"))?;
    let mut child = common::spawn_player()?;
    let session = session_of(&child)?;
    let gain = plan_volume(2.0, 1.0).boost_gain.unwrap();
    let mut stream = BoostStream::start(
        &session.device_id,
        session.pid,
        gain,
        &stentor_core::Effects::default(),
        None,
        &mut recovery,
    )?;
    if session_of(&child)?.volume != BOOST_SESSION_VOLUME {
        return Err("the child is not attenuated".into());
    }
    sleep(Duration::from_secs(QUIET_SECONDS as u64 + 1));

    let recorders = [(Source::Device, "device"), (Source::Own, "processes")]
        .map(|(source, name)| Recorder::start(source).map(|r| (r, name)));
    for _ in 0..seconds * 10 {
        sleep(Duration::from_millis(100));
        if stream.supervise(&mut recovery)? != Supervision::Running {
            return Err("the boost stopped".into());
        }
    }
    let mut recordings = Vec::new();
    for recorder in recorders {
        let (recorder, name) = recorder?;
        recordings.push((recorder.read()?, name));
    }
    let underruns = stream.stats().underruns;
    // The child first: stopping the boost gives it the full volume back.
    child.kill()?;
    child.wait()?;
    stream.stop(&mut recovery)?;

    for (samples, name) in recordings {
        let left: Vec<f32> = samples.as_chunks::<2>().0.iter().map(|f| f[0]).collect();
        match delay(&left) {
            Some(frames) => print!("{name}: {:.1} ms  ", frames as f32 * 1000.0 / RATE as f32),
            None => print!("{name}: bursts not found  "),
        }
    }
    println!("{underruns} underruns");
    Ok(())
}
