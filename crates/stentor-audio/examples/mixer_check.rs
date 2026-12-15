//! Checks the mixer engine on this machine. Commands go only to a player of its
//! own with an inaudible 19 kHz tone; other programs must stay as they were.
//!
//! Run: `cargo run --release -p stentor-audio --example mixer_check`

mod common;

use std::collections::BTreeMap;
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{session_of, Recorder, Res, Source};
use stentor_audio::{
    list_sessions, set_session_state, Mixer, MixerEvent, MixerState, ProgramState, Recovery,
};
use stentor_core::{Ducking, BOOST_SESSION_VOLUME};

const TONE_PEAK: f32 = 0.004;
const SAFE_OUTPUT: f32 = 0.01;

#[derive(Default)]
struct Seen {
    state: MixerState,
    boosts: BTreeMap<String, f32>,
    boosting: bool,
}

struct Check {
    mixer: Mixer,
    seen: Arc<Mutex<Seen>>,
    recorder: Recorder,
    id: String,
    failed: bool,
}

impl Check {
    fn program(&self) -> Option<ProgramState> {
        self.seen.lock().unwrap().state.programs.iter().find(|p| p.id == self.id).cloned()
    }

    fn boosting(&self) -> bool {
        self.seen.lock().unwrap().boosting
    }

    /// Loudest sound during `time`, scaled back to what would be heard.
    fn peak(&self, time: Duration) -> Res<f32> {
        let _ = self.recorder.read()?;
        sleep(time);
        Ok(self.recorder.read()?.iter().fold(0.0f32, |m, s| m.max(s.abs())) / SAFE_OUTPUT)
    }

    fn report(&mut self, name: &str, ok: bool, details: String) {
        self.failed |= !ok;
        println!("{} {name}: {details}", if ok { "ok  " } else { "FAIL" });
    }
}

/// Waits until `done`, at most three seconds.
fn wait(mut done: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    while !done() && start.elapsed() < Duration::from_secs(3) {
        sleep(Duration::from_millis(5));
    }
    start.elapsed()
}

fn others(player: &str) -> Res<BTreeMap<String, (f32, bool)>> {
    Ok(list_sessions(None)?
        .into_iter()
        .filter(|s| s.exe.to_string_lossy() != player)
        .map(|s| (s.instance_id, (s.volume, s.muted)))
        .collect())
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.002
}

fn main() -> Res {
    if common::is_player() {
        wasapi::initialize_mta().ok()?;
        return common::play_tone(TONE_PEAK);
    }
    wasapi::initialize_mta().ok()?;
    let _holder = common::hold_own_output(SAFE_OUTPUT)?;
    let folder = tempfile::tempdir()?;
    let recovery = folder.path().join("recovery.json");

    let mut child = common::spawn_player()?;
    let session = session_of(&child)?;
    set_session_state(&session.device_id, &session.instance_id, 0.6, false)?;
    let id = session.exe.to_string_lossy().into_owned();
    let before = others(&id)?;

    let seen = Arc::new(Mutex::new(Seen::default()));
    let mixer = Mixer::start(&recovery, None, BTreeMap::new(), BTreeMap::new(), Ducking::default(), {
        let seen = seen.clone();
        move |event| {
            let mut seen = seen.lock().unwrap();
            match event {
                MixerEvent::State(state) => seen.state = state,
                MixerEvent::Boosts(boosts) => seen.boosts = boosts,
                MixerEvent::NeedsGuard(boosting) => seen.boosting = boosting,
                MixerEvent::Meters(_) => {}
            }
        }
    })?;
    mixer.set_watched(true);
    let recorder = Recorder::start(Source::Own)?;
    let mut check = Check { mixer, seen, recorder, id: id.clone(), failed: false };
    let volume_of = |child: &Child| session_of(child).map(|s| s.volume).unwrap_or(-1.0);

    wait(|| check.program().is_some());
    let shown = check.program();
    let ok = shown.as_ref().is_some_and(|p| near(p.volume, 0.6) && p.active && !p.name.is_empty());
    check.report("program is shown as it is", ok, format!("{shown:?}"));

    check.mixer.set_volume(&id, 0.5);
    let took = wait(|| near(volume_of(&child), 0.5));
    check.report("slider moves Windows volume", near(volume_of(&child), 0.5), format!("after {took:?}"));

    set_session_state(&session.device_id, &session.instance_id, 0.3, false)?;
    wait(|| check.program().is_some_and(|p| near(p.volume, 0.3)));
    let shown = check.program().map(|p| p.volume);
    check.report("Windows mixer moves the slider", shown.is_some_and(|v| near(v, 0.3)), format!("{shown:?}"));

    check.mixer.set_volume(&id, 2.0);
    let took = wait(|| check.boosting());
    sleep(Duration::from_millis(400));
    let peak = check.peak(Duration::from_secs(1))?;
    let ok = near(peak, TONE_PEAK * 2.0) && volume_of(&child) == BOOST_SESSION_VOLUME;
    check.report("200 % is twice as loud", ok, format!("peak {peak:.4}, started after {took:?}"));

    check.mixer.set_muted(&id, true);
    sleep(Duration::from_millis(300));
    let peak = check.peak(Duration::from_millis(500))?;
    check.report("mute silences the boost", peak == 0.0, format!("peak {peak:.4}"));
    check.mixer.set_muted(&id, false);
    sleep(Duration::from_millis(300));

    // Back and forth over 100 %, as a hand on the slider does.
    let _ = check.recorder.read()?;
    for i in 0..60 {
        check.mixer.set_volume(&id, 1.0 + (i as f32 / 3.0).sin() * 0.3);
        sleep(Duration::from_millis(20));
    }
    let peak = check.peak(Duration::from_millis(100))?;
    let ok = check.boosting() && peak < TONE_PEAK * 1.4;
    check.report("boost survives sliding around 100 %", ok, format!("peak {peak:.4}"));

    check.mixer.set_volume(&id, 0.9);
    let took = wait(|| !check.boosting());
    sleep(Duration::from_millis(100));
    let now = volume_of(&child);
    check.report("below 100 % the boost ends", near(now, 0.9), format!("volume {now} after {took:?}"));

    check.mixer.set_volume(&id, 1.7);
    wait(|| check.seen.lock().unwrap().boosts.get(&id) == Some(&1.7));
    let saved = check.seen.lock().unwrap().boosts.get(&id).copied();
    check.report("boost is remembered", saved == Some(1.7), format!("{saved:?}"));

    child.kill()?;
    child.wait()?;
    wait(|| check.program().is_none());
    let gone = check.program().is_none() && !check.boosting();
    check.report("closed program disappears", gone, format!("{:?}", check.program()));
    child = common::spawn_player()?;
    session_of(&child)?;
    wait(|| check.boosting());
    sleep(Duration::from_millis(500));
    let peak = check.peak(Duration::from_millis(500))?;
    let ok = near(peak, TONE_PEAK * 1.7);
    check.report("restarted program is boosted again", ok, format!("peak {peak:.4}"));

    check.mixer.stop();
    let now = volume_of(&child);
    let left = Recovery::open(&recovery)?.entries().len();
    check.report(
        "quitting gives the volume back",
        now == 1.0 && left == 0,
        format!("volume {now}, {left} entries left"),
    );
    child.kill()?;
    child.wait()?;

    let after = others(&id)?;
    let changed: Vec<_> = before.iter().filter(|(k, v)| after.get(*k).is_some_and(|now| now != *v)).collect();
    check.report("other programs are untouched", changed.is_empty(), format!("{} checked", before.len()));
    if check.failed {
        return Err("some checks failed".into());
    }
    Ok(())
}
