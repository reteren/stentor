//! Checks the whole boost chain on this machine without touching other programs.
//!
//! A child plays an inaudible 19 kHz tone, the check boosts it and records its
//! own output. That output is held at 1 % so that a failure cannot be loud; the
//! printed peaks are scaled back.
//!
//! Run: `cargo run --release -p stentor-audio --example boost_check`

mod common;

use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{session_of, Recorder, Res, Source};
use stentor_audio::{set_session_state, BoostStream, Recovery, SessionInfo, Supervision};
use stentor_core::{plan_volume, BOOST_SESSION_VOLUME};
use wasapi::initialize_mta;

/// Volume of everything the check plays itself.
const SAFE_OUTPUT: f32 = 0.01;
/// Loud enough for the leak guard to notice at full session volume.
const TONE_PEAK: f32 = 0.004;
fn tone() -> Res<(Child, SessionInfo)> {
    let child = common::spawn_player()?;
    let session = session_of(&child)?;
    Ok((child, session))
}

/// Loudest recorded sample since the last call, scaled back to what would be heard.
fn heard(recorder: &Recorder) -> Res<f32> {
    Ok(recorder.read()?.iter().fold(0.0f32, |m, s| m.max(s.abs())) / SAFE_OUTPUT)
}

/// Pieces of 2 ms that are clearly quieter than the tone: gaps in the copy.
fn gaps(samples: &[f32]) -> usize {
    let quiet = |piece: &&[f32; 96 * 2]| piece.iter().all(|s| s.abs() / SAFE_OUTPUT < TONE_PEAK);
    samples.as_chunks::<{ 96 * 2 }>().0.iter().filter(quiet).count()
}

/// Supervises for a while and returns the last state and the loudest output.
fn watch(
    stream: &mut BoostStream,
    recovery: &mut Recovery,
    recorder: &Recorder,
    time: Duration,
) -> Res<(Supervision, f32)> {
    let start = Instant::now();
    let mut peak = 0.0f32;
    loop {
        sleep(Duration::from_millis(100));
        let state = stream.supervise(recovery)?;
        peak = peak.max(heard(recorder)?);
        if state != Supervision::Running || start.elapsed() > time {
            return Ok((state, peak));
        }
    }
}

fn report(name: &str, ok: bool, details: String) {
    println!("{} {name}: {details}", if ok { "ok  " } else { "FAIL" });
}

fn main() -> Res {
    initialize_mta().ok()?;
    if common::is_player() {
        return common::play_tone(TONE_PEAK);
    }
    let _holder = common::hold_own_output(SAFE_OUTPUT)?;
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("recovery.json");
    let mut recovery = Recovery::open(&path)?;
    let gain = plan_volume(2.0, 1.0).boost_gain.unwrap();

    let (mut child, session) = tone()?;
    // The child shares the exe with this process, so Windows gave it our 1 %.
    set_session_state(&session.device_id, &session.instance_id, 0.8, false)?;
    let recorder = Recorder::start(Source::Own)?;
    let mut stream = BoostStream::start(
        &session.device_id,
        session.pid,
        gain,
        &stentor_core::Effects::default(),
        None,
        &mut recovery,
    )?;
    sleep(Duration::from_millis(300));
    // Everything recorded while the original was still at full volume.
    let _ = heard(&recorder)?;
    let (state, peak) = watch(&mut stream, &mut recovery, &recorder, Duration::from_secs(2))?;
    let _ = recorder.read()?;
    let before = stream.stats().underruns;
    sleep(Duration::from_secs(10));
    let sound = recorder.read()?;
    let stats = stream.stats();
    let (gaps, underruns) = (gaps(&sound), stats.underruns - before);
    report(
        "boost to 200 %",
        state == Supervision::Running && (peak - TONE_PEAK * 2.0).abs() < 0.001,
        format!("peak {peak:.4}, expected {:.4}, {stats:?}", TONE_PEAK * 2.0),
    );
    report(
        "no gaps",
        gaps == 0 && sound.len() > 48_000 * 2 * 9,
        format!("{gaps} in {} frames, {underruns} underruns", sound.len() / 2),
    );

    // A loud program: the copy would reach 0.9, above the soft clip knee.
    let loud = 0.9;
    stream.set_gain(gain * loud / (TONE_PEAK * 2.0));
    sleep(Duration::from_millis(500));
    let _ = heard(&recorder)?;
    sleep(Duration::from_millis(500));
    let peak = heard(&recorder)?;
    let rounded = 0.6 + 0.38 * ((loud - 0.6) / 0.38f32).tanh();
    report(
        "loud peaks are rounded off",
        (peak - rounded).abs() < 0.01,
        format!("peak {peak:.4}, expected {rounded:.4}, a limiter alone gives 0.98"),
    );
    stream.set_gain(gain);
    sleep(Duration::from_millis(500));
    let _ = recorder.read()?;

    // The Windows mixer moves the slider of the boosted program.
    set_session_state(&session.device_id, &session.instance_id, 0.9, false)?;
    sleep(Duration::from_millis(500));
    let leaks = stream.stats().leaks;
    // The original itself is in the recording at 0.0036, which the scaling turns into 0.36.
    let peak = heard(&recorder)?;
    report(
        "outside change is silenced",
        leaks > stats.leaks && peak < 0.38,
        format!("peak {peak:.4}, {leaks} leaks"),
    );
    let state = stream.supervise(&mut recovery)?;
    stream.stop(&mut recovery)?;
    let volume = session_of(&child)?.volume;
    report(
        "outside change wins",
        state == Supervision::ChangedOutside && volume == 0.9 && recovery.entries().is_empty(),
        format!("{state:?}, volume {volume}, {} entries left", recovery.entries().len()),
    );

    let stream = BoostStream::start(
        &session.device_id,
        session.pid,
        gain,
        &stentor_core::Effects::default(),
        None,
        &mut recovery,
    )?;
    sleep(Duration::from_millis(300));
    let during = session_of(&child)?.volume;
    stream.stop(&mut recovery)?;
    let after = session_of(&child)?.volume;
    report(
        "stop gives the volume back",
        during == BOOST_SESSION_VOLUME && after == 0.9,
        format!("{during} -> {after}"),
    );

    let mut stream = BoostStream::start(
        &session.device_id,
        session.pid,
        gain,
        &stentor_core::Effects::default(),
        None,
        &mut recovery,
    )?;
    sleep(Duration::from_millis(300));
    child.kill()?;
    child.wait()?;
    let start = Instant::now();
    while stream.stats().running && start.elapsed() < Duration::from_secs(5) {
        sleep(Duration::from_millis(5));
    }
    let took = start.elapsed();
    let state = stream.supervise(&mut recovery)?;
    stream.stop(&mut recovery)?;
    report(
        "source exit ends the boost",
        state == Supervision::SourceGone && took < Duration::from_secs(1) && recovery.entries().len() == 1,
        format!("{state:?} after {took:?}, {} entries left", recovery.entries().len()),
    );

    // Closed while boosted, then started again, as a user would.
    let (mut right_at_once, mut right_after_recovery) = (0, 0);
    let (mut child, mut session) = tone()?;
    for _ in 0..10 {
        let mut recovery = Recovery::open(&path)?;
        recovery.restore_running()?;
        let stream = BoostStream::start(
            &session.device_id,
            session.pid,
            gain,
            &stentor_core::Effects::default(),
            None,
            &mut recovery,
        )?;
        sleep(Duration::from_millis(200));
        child.kill()?;
        child.wait()?;
        sleep(Duration::from_millis(50));
        stream.stop(&mut recovery)?;
        (child, session) = tone()?;
        right_at_once += u32::from(session.volume == 0.9);
        // As after a crash: a fresh start reads the file while the program runs again.
        let mut recovery = Recovery::open(&path)?;
        recovery.restore_running()?;
        let fixed = session_of(&child)?.volume == 0.9 && recovery.entries().is_empty();
        right_after_recovery += u32::from(fixed);
    }
    report("closing gives the volume back at once", right_at_once >= 8, format!("{right_at_once} of 10"));
    report("recovery covers the rest", right_after_recovery == 10, format!("{right_after_recovery} of 10"));
    child.kill()?;
    child.wait()?;
    Ok(())
}
