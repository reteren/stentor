//! How exactly capture timestamps show the moment a session volume changes.
//! Uses only a player of its own with an inaudible 19 kHz tone.
//!
//! Run: `cargo run --release -p stentor-audio --example attenuation_timing`

mod common;

use std::thread::sleep;
use std::time::Duration;

use common::{session_of, Res};
use stentor_audio::{set_session_state, SessionVolume};
use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

const TONE_PEAK: f32 = 0.004;

/// Now, in the 100 ns units of capture timestamps.
fn now() -> u64 {
    let (mut count, mut frequency) = (0i64, 0i64);
    // SAFETY: plain calls.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (count as u128 * 10_000_000 / frequency as u128) as u64
}

fn main() -> Res {
    if common::is_player() {
        wasapi::initialize_mta().ok()?;
        return common::play_tone(TONE_PEAK);
    }
    wasapi::initialize_mta().ok()?;
    let mut child = common::spawn_player()?;
    let session = session_of(&child)?;
    let control = SessionVolume::open(&session.device_id, &session.instance_id)?;
    for _ in 0..6 {
        control.set_volume(1.0)?;
        sleep(Duration::from_millis(150));
        let format = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
        let mut client = AudioClient::new_application_loopback_client(child.id(), true)?;
        client.initialize_client(&format, Direction::Capture, mode, None)?;
        let capture = client.get_audiocaptureclient()?;
        let event = client.set_get_eventhandle()?;
        client.start_stream()?;
        let mut blocks: Vec<(u64, u32, f32)> = Vec::new();
        let mut bytes = vec![0u8; 48_000 * 8];
        let mut changed_at = None;
        let start = now();
        while now() - start < 3_000_000 {
            let _ = event.wait_for_event(100);
            while capture.get_next_packet_size()?.unwrap_or(0) > 0 {
                let (frames, info) = capture.read_from_device(&mut bytes)?;
                let peak = bytes[..frames as usize * 8]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs())
                    .fold(0.0f32, f32::max);
                let ms: Vec<String> = bytes[..frames as usize * 8]
                    .chunks(48 * 8)
                    .map(|c| {
                        let peak = c
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs());
                        format!("{:.5}", peak.fold(0.0f32, f32::max) / TONE_PEAK)
                    })
                    .collect();
                if ms.first() != ms.last() {
                    println!("  changing block: {}", ms.join(" "));
                }
                blocks.push((info.timestamp, frames, peak));
            }
            if changed_at.is_none() && now() - start > 1_000_000 {
                changed_at = Some(now());
                control.set_volume(0.001)?;
                changed_at = Some((changed_at.unwrap() + now()) / 2);
            }
        }
        client.stop_stream()?;
        let changed = changed_at.unwrap();
        // Blocks are 10 ms; the change can land inside one.
        let last_loud = blocks
            .iter()
            .filter(|b| b.2 > TONE_PEAK * 0.5)
            .map(|b| b.0 + b.1 as u64 * 10_000_000 / 48_000)
            .max();
        let first_quiet =
            blocks.iter().filter(|b| b.2 < TONE_PEAK * 0.01 && b.0 > changed - 2_000_000).map(|b| b.0).min();
        let ms = |t: Option<u64>| t.map(|t| (t as i64 - changed as i64) as f64 / 10_000.0);
        println!(
            "loud until {:+7.2} ms, quiet from {:+7.2} ms, blocks {}",
            ms(last_loud).unwrap_or(f64::NAN),
            ms(first_quiet).unwrap_or(f64::NAN),
            blocks.len()
        );
    }
    set_session_state(&session.device_id, &session.instance_id, 1.0, false)?;
    child.kill()?;
    child.wait()?;
    Ok(())
}
