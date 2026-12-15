//! Boosts one program above 100 %.
//!
//! Run: `cargo run --release -p stentor-audio --example boost -- <pid> <percent>`.
//! Find the pid with the `sessions` example. Enter stops and gives the volume back.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use stentor_audio::{list_sessions, BoostStream, Recovery, Supervision};
use stentor_core::plan_volume;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn main() -> Res {
    wasapi::initialize_mta().ok()?;
    let folder = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let path = PathBuf::from(folder).join("com.reteren.stentor").join("recovery.json");
    let mut recovery = Recovery::open(&path)?;
    recovery.restore_running()?;
    for entry in recovery.entries() {
        println!("waiting for {} to start, to give back {}", entry.exe.display(), entry.volume);
    }

    let mut args = std::env::args().skip(1);
    let (Some(pid), Some(percent)) = (args.next(), args.next()) else {
        println!("usage: boost <pid> <percent>");
        return Ok(());
    };
    let pid: u32 = pid.parse()?;
    let gain = plan_volume(percent.parse::<f32>()? / 100.0, 1.0).boost_gain.ok_or("needs more than 100 %")?;
    let session = list_sessions(None)?.into_iter().find(|s| s.pid == pid).ok_or("no audio session")?;

    let mut stream = BoostStream::start(
        &session.device_id,
        pid,
        gain,
        &stentor_core::Effects::default(),
        None,
        &mut recovery,
    )?;
    println!("boosting {}, press Enter to stop", session.exe.display());

    let (enter_tx, enter_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_line(&mut String::new());
        let _ = enter_tx.send(());
    });
    let mut printed = Instant::now();
    let reason = loop {
        match enter_rx.recv_timeout(Duration::from_millis(100)) {
            Err(RecvTimeoutError::Timeout) => {}
            _ => break Ok("stopped"),
        }
        match stream.supervise(&mut recovery) {
            Ok(Supervision::Running) => {}
            Ok(Supervision::SourceGone) => break Ok("the program exited"),
            Ok(Supervision::ChangedOutside) => break Ok("its volume was changed elsewhere"),
            Err(e) => break Err(e),
        }
        if printed.elapsed() >= Duration::from_secs(1) {
            printed = Instant::now();
            println!("{:?}", stream.stats());
        }
    };
    stream.stop(&mut recovery)?;
    println!("{}", reason?);
    for entry in recovery.entries() {
        println!("still to give back: {} for {}", entry.volume, entry.exe.display());
    }
    Ok(())
}
