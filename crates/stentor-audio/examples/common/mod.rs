//! Shared by the examples that start themselves as a child player.

#![allow(dead_code)] // Every example uses its own part.

use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{sleep, JoinHandle};
use std::time::Duration;

use stentor_audio::{list_sessions, SessionInfo};
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows::core::GUID;
use windows::Win32::Media::Audio::ISimpleAudioVolume;

pub type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Starts a copy of this program as a player. It cannot outlive the caller.
///
/// A copy, because Windows remembers volumes per exe and would mix up the
/// player with the check itself.
pub fn spawn_player() -> std::io::Result<Child> {
    spawn_player_as("player")
}

/// The same with a name of its own. `0` and `1` on its stdin turn the tone off
/// and on.
pub fn spawn_player_as(role: &str) -> std::io::Result<Child> {
    let check = std::env::current_exe()?;
    let name = check.file_stem().unwrap_or_default().to_string_lossy();
    let player = check.with_file_name(format!("{name}-{role}.exe"));
    if std::fs::metadata(&player).and_then(|m| m.modified()).ok() < std::fs::metadata(&check)?.modified().ok()
    {
        std::fs::copy(&check, &player)?;
    }
    Command::new(player).arg("play").stdin(Stdio::piped()).spawn()
}

static TONE: AtomicBool = AtomicBool::new(true);

/// Whether this process is the player. If so, it exits as soon as the parent
/// does, even after a crash: the pipe from the parent closes then.
pub fn is_player() -> bool {
    let player = std::env::args().nth(1).as_deref() == Some("play");
    if player {
        std::thread::spawn(|| {
            for byte in std::io::stdin().lock().bytes().map_while(Result::ok) {
                TONE.store(byte == b'1', Relaxed);
            }
            std::process::exit(0);
        });
    }
    player
}

pub fn format() -> WaveFormat {
    WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None)
}

/// The long buffer keeps the player itself from running dry.
pub fn render_client() -> Res<AudioClient> {
    let mut client = DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_iaudioclient()?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 2_000_000 };
    client.initialize_client(&format(), Direction::Render, mode, None)?;
    Ok(client)
}

pub fn session_of(child: &Child) -> Res<SessionInfo> {
    for _ in 0..50 {
        sleep(Duration::from_millis(100));
        if let Some(session) = list_sessions(None)?.into_iter().find(|s| s.pid == child.id()) {
            return Ok(session);
        }
    }
    Err("the tone has no audio session".into())
}

/// Holds the output of this process at `volume` while the client lives, so that
/// a failure cannot be loud.
/// All streams of a process share one session, so this covers the boost too.
pub fn hold_own_output(volume: f32) -> Res<AudioClient> {
    let client = render_client()?;
    // SAFETY: the client is initialized; a null event context is allowed.
    unsafe {
        let own: ISimpleAudioVolume = client.as_iaudioclient().GetService()?;
        own.SetMasterVolume(volume, std::ptr::null())?;
    }
    Ok(client)
}

/// What a [`Recorder`] hears.
#[derive(Clone, Copy)]
pub enum Source {
    /// This process and, unavoidably, its child.
    Own,
    /// Everything the default output plays. Stays in memory only.
    Device,
}

/// Reads in its own thread: the capture buffer is short, and a late reader
/// loses sound.
pub struct Recorder {
    samples: Arc<Mutex<Vec<f32>>>,
    thread: JoinHandle<()>,
}

impl Recorder {
    pub fn start(source: Source) -> Res<Self> {
        let samples = Arc::new(Mutex::new(Vec::new()));
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::spawn({
            let samples = samples.clone();
            move || record(source, &samples, &ready_tx).expect("recording failed")
        });
        ready_rx.recv()?;
        Ok(Self { samples, thread })
    }

    /// Interleaved stereo recorded since the last call.
    pub fn read(&self) -> Res<Vec<f32>> {
        if self.thread.is_finished() {
            return Err("recording failed".into());
        }
        Ok(std::mem::take(&mut *self.samples.lock().unwrap()))
    }
}

fn record(source: Source, samples: &Mutex<Vec<f32>>, ready: &mpsc::Sender<()>) -> Res {
    wasapi::initialize_mta().ok()?;
    let mut client = match source {
        Source::Own => AudioClient::new_application_loopback_client(std::process::id(), true)?,
        Source::Device => {
            DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_iaudioclient()?
        }
    };
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    // Its own session, or the held volume would apply twice.
    let session = GUID::from_u128(0x7e15c0a4_2d3b_4f96_8c61_a90b54de1f38);
    client.initialize_client(&format(), Direction::Capture, mode, Some(session))?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    client.start_stream()?;
    ready.send(())?;
    let mut queue = VecDeque::new();
    loop {
        // A timeout only means silence.
        let _ = event.wait_for_event(100);
        while capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            capture.read_from_device_to_deque(&mut queue)?;
        }
        let bytes: Vec<u8> = queue.drain(..).collect();
        let new = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        samples.lock().unwrap().extend(new);
    }
}

/// Plays an inaudible 19 kHz tone until the process ends.
pub fn play_tone(peak: f32) -> Res {
    let client = render_client()?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;
    client.start_stream()?;
    let mut n = 0u32;
    loop {
        let mut bytes = Vec::new();
        let peak = if TONE.load(Relaxed) { peak } else { 0.0 };
        for _ in 0..client.get_available_space_in_frames()? {
            let sample = (n as f32 * 19_000.0 * std::f32::consts::TAU / 48_000.0).sin() * peak;
            n = (n + 1) % 48_000;
            bytes.extend_from_slice(&sample.to_le_bytes());
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        render.write_to_device(&bytes, None)?;
        event.wait_for_event(1000)?;
    }
}
