//! Shows which volume Windows gives a program that closed while attenuated.
//!
//! The probe starts itself as a child that plays digital silence, changes the
//! child's session volume, ends the child and starts it again.
//! Results are in `docs/RESEARCH.md`.
//!
//! Run: `cargo run -p stentor-audio --example volume_memory_probe`

use std::process::{Child, Command};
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
    let child = Command::new(std::env::current_exe()?).arg("play").spawn()?;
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
    if std::env::args().nth(1).as_deref() == Some("play") {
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

    let held = SessionVolume::open(&third.device_id, &third.instance_id)?;
    stop(child)?;
    println!("set 0.7 through a held session:     {:?}", held.set(0.7, false));
    let (child, third) = start()?;
    println!("started again:                      {}", third.volume);

    set_session_state(&third.device_id, &third.instance_id, 1.0, false)?;
    stop(child)
}
