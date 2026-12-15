//! Checks the automatic ducking on this machine with two players of its own and
//! an inaudible 19 kHz tone. Other programs must stay as they were.
//!
//! Run: `cargo run --release -p stentor-audio --example duck_check`

mod common;

use std::collections::BTreeMap;
use std::io::Write;
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{session_of, Recorder, Res, Source};
use stentor_audio::{list_sessions, set_session_state, Mixer, MixerEvent, Recovery, SessionVolume};
use stentor_core::{Ducking, Role, VoiceTuning, BOOST_SESSION_VOLUME};

const TONE_PEAK: f32 = 0.004;
const SAFE_OUTPUT: f32 = 0.01;
const DEPTH: f32 = 0.3;

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.002
}

struct Voice(Child);

impl Voice {
    fn talk(&mut self, on: bool) -> Res {
        Ok(self.0.stdin.as_mut().ok_or("no pipe")?.write_all(if on { b"1" } else { b"0" })?)
    }
}

struct Music {
    child: Child,
    volume: SessionVolume,
    device: String,
    instance: String,
}

impl Music {
    fn start() -> Res<Self> {
        let child = common::spawn_player_as("music")?;
        let session = session_of(&child)?;
        let volume = SessionVolume::open(&session.device_id, &session.instance_id)?;
        Ok(Self { child, volume, device: session.device_id, instance: session.instance_id })
    }

    fn now(&self) -> f32 {
        self.volume.get().map_or(-1.0, |(volume, _)| volume)
    }

    /// Waits for this volume and gives the time it took.
    fn reaches(&self, volume: f32) -> Option<Duration> {
        let start = Instant::now();
        while start.elapsed() < ms(4000) {
            if near(self.now(), volume) {
                return Some(start.elapsed());
            }
            sleep(ms(5));
        }
        None
    }

    /// Lowest and highest volume during this time.
    fn range(&self, time: Duration) -> (f32, f32) {
        let start = Instant::now();
        let mut range = (f32::MAX, f32::MIN);
        while start.elapsed() < time {
            let now = self.now();
            range = (range.0.min(now), range.1.max(now));
            sleep(ms(5));
        }
        range
    }

    fn set_in_windows(&self, volume: f32) -> Res {
        Ok(set_session_state(&self.device, &self.instance, volume, false)?)
    }
}

#[derive(Default)]
struct Report(bool);

impl Report {
    fn line(&mut self, name: &str, ok: bool, details: String) {
        self.0 |= !ok;
        println!("{} {name}: {details}", if ok { "ok  " } else { "FAIL" });
    }
}

fn others() -> Res<BTreeMap<String, (f32, bool)>> {
    Ok(list_sessions(None)?
        .into_iter()
        .filter(|s| !s.exe.ends_with("duck_check-music.exe"))
        .map(|s| (s.instance_id, (s.volume, s.muted)))
        .collect())
}

fn main() -> Res {
    wasapi::initialize_mta().ok()?;
    if common::is_player() {
        return common::play_tone(TONE_PEAK);
    }
    let _holder = common::hold_own_output(SAFE_OUTPUT)?;
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("recovery.json");
    let entries = || Recovery::open(&file).map(|r| r.entries().len()).unwrap_or(99);

    let mut voice = Voice(common::spawn_player_as("voice")?);
    voice.talk(false)?;
    let voice_id = session_of(&voice.0)?.exe.to_string_lossy().into_owned();
    let mut music = Music::start()?;
    music.set_in_windows(0.6)?;
    let music_id = session_of(&music.child)?.exe.to_string_lossy().into_owned();
    let before = others()?;

    let ducking = Ducking {
        roles: [(voice_id.clone(), Role::Voice), (music_id.clone(), Role::Quieter)].into(),
        threshold_db: -55.0,
        depth: DEPTH,
        ..Ducking::default()
    };
    let guarded = Arc::new(Mutex::new(Vec::new()));
    let mut mixer = Mixer::start(&file, None, BTreeMap::new(), BTreeMap::new(), ducking.clone(), {
        let guarded = guarded.clone();
        move |event| {
            if let MixerEvent::NeedsGuard(on) = event {
                guarded.lock().unwrap().push(on);
            }
        }
    })?;
    let mut report = Report::default();
    sleep(ms(1500));

    for _ in 0..3 {
        voice.talk(true)?;
        sleep(ms(250));
        voice.talk(false)?;
        sleep(ms(600));
    }
    let (low, high) = music.range(ms(300));
    report.line("short sounds do nothing", low == high && near(low, 0.6), format!("{low}..{high}"));

    voice.talk(true)?;
    let took = music.reaches(0.6 * DEPTH);
    report.line("talking lowers the music", took.is_some(), format!("to {} after {took:?}", music.now()));
    let saved = Recovery::open(&file)?.entries().first().cloned();
    report.line(
        "real volume is on disk",
        saved.as_ref().is_some_and(|e| near(e.volume, 0.6)),
        format!("{saved:?}"),
    );

    voice.talk(false)?;
    let (low, high) = music.range(ms(700));
    voice.talk(true)?;
    let (low2, high2) = music.range(ms(400));
    let still = [low, high, low2, high2].iter().all(|v| near(*v, 0.6 * DEPTH));
    report.line("pause between words does nothing", still, format!("{low}..{high}, then {low2}..{high2}"));

    voice.talk(false)?;
    let took = music.reaches(0.6);
    sleep(ms(150));
    let exact = music.now() == 0.6 && entries() == 0;
    report.line(
        "silence brings it back exactly",
        exact,
        format!("{} after {took:?}, {} entries", music.now(), entries()),
    );

    voice.talk(true)?;
    music.reaches(0.6 * DEPTH);
    music.set_in_windows(0.4)?;
    let (low, high) = music.range(ms(800));
    report.line("Windows mixer wins", near(low, 0.4) && near(high, 0.4), format!("{low}..{high}"));
    voice.talk(false)?;
    sleep(ms(2500));
    voice.talk(true)?;
    let took = music.reaches(0.4 * DEPTH);
    report.line("next talk starts from there", took.is_some(), format!("{}", music.now()));

    mixer.set_volume(&music_id, 0.5);
    let moved = music.reaches(0.5 * DEPTH).is_some();
    report.line("slider works while ducked", moved, format!("{}", music.now()));

    // What a crash right now would leave behind.
    let crash = folder.path().join("crash.json");
    std::fs::copy(&file, &crash)?;

    music.child.kill()?;
    music.child.wait()?;
    music = Music::start()?;
    let ducked = music.reaches(0.5 * DEPTH).is_some();
    voice.talk(false)?;
    let back = music.reaches(0.5).is_some();
    sleep(ms(1200));
    report.line(
        "restarted music is right",
        ducked && back && entries() == 0,
        format!("ducked {ducked}, then {}, {} entries", music.now(), entries()),
    );

    music.set_in_windows(0.5 * DEPTH * 1.5)?;
    Recovery::open(&crash)?.restore_running()?;
    report.line("crash is repaired", near(music.now(), 0.5), format!("{}", music.now()));
    sleep(ms(1200));

    let recorder = Recorder::start(Source::Own)?;
    let peak = |time: Duration| -> Res<f32> {
        let _ = recorder.read()?;
        sleep(time);
        Ok(recorder.read()?.iter().fold(0.0f32, |m, s| m.max(s.abs())) / SAFE_OUTPUT)
    };
    mixer.set_volume(&music_id, 2.0);
    sleep(ms(1500));
    let full = peak(ms(500))?;
    voice.talk(true)?;
    sleep(ms(1500));
    voice.talk(false)?;
    // The recorder hears the voice player too, since it is a child, so the
    // music is measured in the pause before it comes back.
    sleep(ms(500));
    let ducked = peak(ms(250))?;
    sleep(ms(2500));
    let back = peak(ms(500))?;
    let right = |peak: f32, factor: f32| (peak / (TONE_PEAK * 2.0 * factor) - 1.0).abs() < 0.1;
    let ok = right(full, 1.0) && right(ducked, DEPTH) && right(back, 1.0);
    report.line("boosted program is ducked and comes back", ok, format!("{full:.4}, {ducked:.4}, {back:.4}"));
    drop(recorder);

    mixer.set_volume(&music_id, 0.8);
    music.reaches(0.8);
    voice.talk(true)?;
    music.reaches(0.8 * DEPTH);
    mixer.set_ducking(Ducking { roles: BTreeMap::new(), ..ducking.clone() });
    let took = music.reaches(0.8);
    report.line("without a role the volume is back", took.is_some(), format!("{took:?}"));

    // Half the strength is half the decibels.
    voice.talk(false)?;
    music.reaches(0.8);
    let mut half = ducking.clone();
    half.strengths.insert(music_id.clone(), 0.5);
    mixer.set_ducking(half);
    voice.talk(true)?;
    let took = music.reaches(0.8 * DEPTH.sqrt());
    report.line("half strength ducks half as much", took.is_some(), format!("{}", music.now()));

    // Lifting quiet words needs the voice's own sound: it is captured.
    let voice_volume = || session_of(&voice.0).map_or(-1.0, |s| s.volume);
    let voice_was = voice_volume();
    let mut lift = ducking.clone();
    lift.voices.insert(voice_id.clone(), VoiceTuning { quiet: 0.7, loud: 0.7, lift_db: 12.0 });
    mixer.set_ducking(lift);
    let start = Instant::now();
    while voice_volume() != BOOST_SESSION_VOLUME && start.elapsed() < ms(4000) {
        sleep(ms(10));
    }
    let captured = voice_volume() == BOOST_SESSION_VOLUME;
    let still = music.reaches(0.8 * DEPTH).is_some();
    mixer.set_ducking(ducking.clone());
    let start = Instant::now();
    while voice_volume() != voice_was && start.elapsed() < ms(4000) {
        sleep(ms(10));
    }
    report.line(
        "lift captures the voice and lets it go",
        captured && still && voice_volume() == voice_was,
        format!("captured {captured}, ducks {still}, back to {}", voice_volume()),
    );

    mixer.set_ducking(ducking);
    music.reaches(0.8 * DEPTH);
    mixer.stop();
    let ok = near(music.now(), 0.8) && entries() == 0;
    report.line("quitting gives the volume back", ok, format!("{}, {} entries", music.now(), entries()));

    let guarded = guarded.lock().unwrap().clone();
    report.line("guard does not flap", guarded.len() <= 6, format!("{guarded:?}"));
    let after = others()?;
    let changed = before.iter().filter(|(k, v)| after.get(*k).is_some_and(|now| now != *v)).count();
    report.line("other programs are untouched", changed == 0, format!("{} checked", before.len()));

    music.set_in_windows(1.0)?;
    music.child.kill()?;
    voice.0.kill()?;
    if report.0 {
        return Err("some checks failed".into());
    }
    Ok(())
}
