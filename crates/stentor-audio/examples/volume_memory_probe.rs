//! Shows which volume Windows gives a program that closed while attenuated.
//!
//! The probe starts itself as a child that plays digital silence, changes the
//! child's session volume, ends the child and starts it again.
//! Results are in `docs/RESEARCH.md`.
//!
//! Run: `cargo run -p stentor-audio --example volume_memory_probe`

mod common;

use std::process::Child;
use std::thread::sleep;
use std::time::Duration;

use stentor_audio::{list_sessions, set_session_state, SessionInfo, SessionVolume};
use wasapi::{initialize_mta, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn play_silence() -> Res {
    let mut client = DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_iaudioclient()?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 200_000 };
    let format = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
    client.initialize_client(&format, Direction::Render, mode, None)?;
    let _event = client.set_get_eventhandle()?;
    client.start_stream()?;
    sleep(Duration::from_secs(60));
    Ok(())
}

fn start() -> Res<(Child, SessionInfo)> {
    let child = common::spawn_player()?;
    for _ in 0..50 {
        sleep(Duration::from_millis(100));
        if let Some(session) = list_sessions(None)?.into_iter().find(|s| s.pid == child.id()) {
            return Ok((child, session));
        }
    }
    Err("the child has no audio session".into())
}

fn stop(mut child: Child) -> Res {
    child.kill()?;
    child.wait()?;
    sleep(Duration::from_millis(500));
    Ok(())
}

fn main() -> Res {
    initialize_mta().ok()?;
    if common::is_player() {
        return play_silence();
    }
    let (child, first) = start()?;
    println!("first start:                        {}", first.volume);
    set_session_state(&first.device_id, &first.instance_id, 0.001, false)?;
    stop(child)?;

    let (child, second) = start()?;
    println!("closed at 0.001, started again:     {}", second.volume);
    println!("same instance id after a restart:   {}", first.instance_id == second.instance_id);
    stop(child)?;

    let late = set_session_state(&second.device_id, &second.instance_id, 0.7, false);
    println!("found after the program closed:     {}", late.is_ok());
    let (child, third) = start()?;
    println!("started again:                      {}", third.volume);

    let mut current = (child, third);
    for (volume, wait) in [(0.7, 500), (0.4, 0), (0.6, 0), (0.9, 100)] {
        let (mut child, session) = current;
        set_session_state(&session.device_id, &session.instance_id, 0.001, false)?;
        let held = SessionVolume::open(&session.device_id, &session.instance_id)?;
        child.kill()?;
        child.wait()?;
        sleep(Duration::from_millis(wait));
        let set = held.set(volume, false);
        drop(held);
        current = start()?;
        println!("closed at 0.001, held session set to {volume} after {wait} ms and released: {set:?}");
        println!("started again:                      {}", current.1.volume);
    }

    let (child, third) = current;
    set_session_state(&third.device_id, &third.instance_id, 1.0, false)?;
    stop(child)
}
