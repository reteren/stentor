//! Checks the whole boost chain on this machine without touching other programs.
//!
//! A child plays an inaudible 19 kHz tone, the check boosts it and records its
//! own output. That output is held at 1 % so that a failure cannot be loud; the
//! printed peaks are scaled back.
//!
//! Run: `cargo run --release -p stentor-audio --example boost_check`

mod common;

use std::collections::VecDeque;
use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, Instant};

use stentor_audio::{list_sessions, set_session_state, BoostStream, Recovery, SessionInfo, Supervision};
use stentor_core::{plan_volume, BOOST_SESSION_VOLUME};
use wasapi::{initialize_mta, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows::core::GUID;
use windows::Win32::Media::Audio::ISimpleAudioVolume;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Loud enough for the leak guard to notice at full session volume.
const TONE_PEAK: f32 = 0.004;
const SAFE_OUTPUT: f32 = 0.01;

fn format() -> WaveFormat {
    WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None)
}

fn render_client() -> Res<AudioClient> {
    let mut client = DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_iaudioclient()?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 200_000 };
    client.initialize_client(&format(), Direction::Render, mode, None)?;
    Ok(client)
}

fn play() -> Res {
    let client = render_client()?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;
    client.start_stream()?;
    let mut n = 0u32;
    loop {
        let mut bytes = Vec::new();
        for _ in 0..client.get_available_space_in_frames()? {
            let sample = (n as f32 * 19_000.0 * std::f32::consts::TAU / 48_000.0).sin() * TONE_PEAK;
            n = (n + 1) % 48_000;
            bytes.extend_from_slice(&sample.to_le_bytes());
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        render.write_to_device(&bytes, None)?;
        event.wait_for_event(1000)?;
    }
}

fn session_of(child: &Child) -> Res<SessionInfo> {
    for _ in 0..50 {
        sleep(Duration::from_millis(100));
        if let Some(session) = list_sessions(None)?.into_iter().find(|s| s.pid == child.id()) {
            return Ok(session);
        }
    }
    Err("the tone has no audio session".into())
}

fn tone() -> Res<(Child, SessionInfo)> {
    let child = common::spawn_player()?;
    let session = session_of(&child)?;
    Ok((child, session))
}

/// Records this process and, unavoidably, its child.
struct Recorder {
    client: AudioClient,
    capture: wasapi::AudioCaptureClient,
}

impl Recorder {
    fn start() -> Res<Self> {
        let mut client = AudioClient::new_application_loopback_client(std::process::id(), true)?;
        let mode = StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: 10_000_000 };
        // Its own session, or the 1 % would apply twice.
        let session = GUID::from_u128(0x7e15c0a4_2d3b_4f96_8c61_a90b54de1f38);
        client.initialize_client(&format(), Direction::Capture, mode, Some(session))?;
        let capture = client.get_audiocaptureclient()?;
        client.start_stream()?;
        Ok(Self { client, capture })
    }

    /// Peak since the last call, scaled back to what would be heard.
    fn peak(&self) -> Res<f32> {
        let mut queue = VecDeque::new();
        while self.capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            self.capture.read_from_device_to_deque(&mut queue)?;
        }
        let bytes: Vec<u8> = queue.into();
        let peak = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs())
            .fold(0.0, f32::max);
        Ok(peak / SAFE_OUTPUT)
    }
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
        peak = peak.max(recorder.peak()?);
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
        return play();
    }
    // All streams of this process share one session, so this also covers the boost.
    let holder = render_client()?;
    // SAFETY: the client is initialized; a null event context is allowed.
    unsafe {
        let own: ISimpleAudioVolume = holder.as_iaudioclient().GetService()?;
        own.SetMasterVolume(SAFE_OUTPUT, std::ptr::null())?;
    }
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("recovery.json");
    let mut recovery = Recovery::open(&path)?;
    let gain = plan_volume(2.0, 1.0).boost_gain.unwrap();

    let (mut child, session) = tone()?;
    // The child shares the exe with this process, so Windows gave it our 1 %.
    set_session_state(&session.device_id, &session.instance_id, 0.8, false)?;
    let recorder = Recorder::start()?;
    let mut stream = BoostStream::start(&session.device_id, session.pid, gain, &mut recovery)?;
    sleep(Duration::from_millis(300));
    // Everything recorded while the original was still at full volume.
    let _ = recorder.peak()?;
    let (state, peak) = watch(&mut stream, &mut recovery, &recorder, Duration::from_secs(10))?;
    let stats = stream.stats();
    report(
        "boost to 200 %",
        state == Supervision::Running && (peak - TONE_PEAK * 2.0).abs() < 0.001,
        format!("peak {peak:.4}, expected {:.4}, {stats:?}", TONE_PEAK * 2.0),
    );
    report("no underruns", stats.underruns == 0, format!("{} in 10 s", stats.underruns));

    // The Windows mixer moves the slider of the boosted program.
    set_session_state(&session.device_id, &session.instance_id, 0.9, false)?;
    sleep(Duration::from_millis(500));
    let leaks = stream.stats().leaks;
    // The original itself is in the recording at 0.0036, which the scaling turns into 0.36.
    let peak = recorder.peak()?;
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

    let stream = BoostStream::start(&session.device_id, session.pid, gain, &mut recovery)?;
    sleep(Duration::from_millis(300));
    let during = session_of(&child)?.volume;
    stream.stop(&mut recovery)?;
    let after = session_of(&child)?.volume;
    report(
        "stop gives the volume back",
        during == BOOST_SESSION_VOLUME && after == 0.9,
        format!("{during} -> {after}"),
    );

    let mut stream = BoostStream::start(&session.device_id, session.pid, gain, &mut recovery)?;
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
        let stream = BoostStream::start(&session.device_id, session.pid, gain, &mut recovery)?;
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
    recorder.client.stop_stream()?;
    Ok(())
}
