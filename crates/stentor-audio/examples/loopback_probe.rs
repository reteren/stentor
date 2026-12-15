//! Shows how the session volume affects per-process loopback capture.
//!
//! The probe starts itself as a child that plays a very quiet 440 Hz tone at
//! several session volumes, captures that child, and prints peak and SNR.
//! Results of the first run are in `docs/RESEARCH.md`.
//!
//! Run: `cargo run -p stentor-audio --example loopback_probe`

use std::collections::VecDeque;
use std::f64::consts::TAU;
use std::process::Command;
use std::time::{Duration, Instant};

use wasapi::{initialize_mta, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows::Win32::Media::Audio::ISimpleAudioVolume;

type Res = Result<(), Box<dyn std::error::Error>>;

const RATE: usize = 48_000;
const FREQ: f64 = 440.0;
const FRAME_BYTES: usize = 8;
/// (session volume, muted)
const PHASES: [(f32, bool); 7] =
    [(1.0, false), (0.01, false), (0.001, false), (0.0001, false), (0.0, false), (1.0, true), (1.0, false)];

fn format() -> WaveFormat {
    WaveFormat::new(32, 32, SampleType::Float, RATE, 2, None)
}

fn play() -> Res {
    initialize_mta().ok()?;
    let device = DeviceEnumerator::new()?.get_default_device(Direction::Render)?;
    let mut client = device.get_iaudioclient()?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 200_000 };
    client.initialize_client(&format(), Direction::Render, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;
    // SAFETY: the client is initialized; the pointers passed below are allowed to be null.
    let volume: ISimpleAudioVolume = unsafe { client.as_iaudioclient().GetService()? };
    client.start_stream()?;

    let mut n = 0usize;
    for (level, muted) in PHASES {
        unsafe {
            volume.SetMasterVolume(level, std::ptr::null())?;
            volume.SetMute(muted, std::ptr::null())?;
        }
        println!("== session volume {level}, muted {muted}");
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1500) {
            let frames = client.get_available_space_in_frames()? as usize;
            let mut bytes = Vec::with_capacity(frames * FRAME_BYTES);
            for _ in 0..frames {
                let sample = ((n as f64 * FREQ * TAU / RATE as f64).sin() * 0.01) as f32;
                n = (n + 1) % RATE;
                bytes.extend_from_slice(&sample.to_le_bytes());
                bytes.extend_from_slice(&sample.to_le_bytes());
            }
            if frames > 0 {
                render.write_to_device(&bytes, None)?;
            }
            event.wait_for_event(1000)?;
        }
    }
    client.stop_stream()?;
    Ok(())
}

/// Signal to noise ratio of the known tone in `samples`, in dB.
fn snr_db(samples: &[f64]) -> f64 {
    let len = samples.len() as f64;
    let step = FREQ * TAU / RATE as f64;
    let (mut s, mut c) = (0.0, 0.0);
    for (i, v) in samples.iter().enumerate() {
        s += v * (step * i as f64).sin();
        c += v * (step * i as f64).cos();
    }
    let (s, c) = (s * 2.0 / len, c * 2.0 / len);
    let noise = samples
        .iter()
        .enumerate()
        .map(|(i, v)| (v - s * (step * i as f64).sin() - c * (step * i as f64).cos()).powi(2))
        .sum::<f64>()
        / len;
    10.0 * ((s * s + c * c) / 2.0 / noise).log10()
}

fn main() -> Res {
    if std::env::args().nth(1).as_deref() == Some("play") {
        return play();
    }
    initialize_mta().ok()?;
    let mut child = Command::new(std::env::current_exe()?).arg("play").spawn()?;
    let mut client = AudioClient::new_application_loopback_client(child.id(), true)?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    client.initialize_client(&format(), Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    client.start_stream()?;

    let mut queue = VecDeque::new();
    while child.try_wait()?.is_none() {
        // A timeout only means the child is silent right now.
        let _ = event.wait_for_event(300);
        while capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            capture.read_from_device_to_deque(&mut queue)?;
        }
        if queue.len() >= RATE / 2 * FRAME_BYTES {
            let bytes: Vec<u8> = queue.drain(..).collect();
            let left: Vec<f64> = bytes
                .as_chunks::<FRAME_BYTES>()
                .0
                .iter()
                .map(|f| f64::from(f32::from_le_bytes([f[0], f[1], f[2], f[3]])))
                .collect();
            // The last quarter second, so a volume change rarely falls inside.
            let tail = &left[left.len() - RATE / 4..];
            let peak = tail.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            println!("   captured peak {peak:.8}, SNR {:.1} dB", snr_db(tail));
        }
    }
    Ok(())
}
