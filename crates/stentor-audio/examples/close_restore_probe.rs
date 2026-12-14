//! How quickly must the volume be given back when an attenuated program closes,
//! so that Windows remembers the right one?
//!
//! The probe starts itself as a child that plays digital silence. Nothing is
//! audible. Results are in `docs/RESEARCH.md`.
//!
//! Run: `cargo run --release -p stentor-audio --example close_restore_probe`

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use wasapi::{initialize_mta, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows::core::Interface;
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, ISimpleAudioVolume,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Plays silence until the parent closes the pipe, then releases the stream.
fn play_silence() -> Res {
    let mut client = DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_iaudioclient()?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 200_000 };
    let format = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
    client.initialize_client(&format, Direction::Render, mode, None)?;
    let event = client.set_get_eventhandle()?;
    client.start_stream()?;
    std::io::stdin().read_to_end(&mut Vec::new())?;
    client.stop_stream()?;
    drop((client, event));
    // The process outlives its sound, as a closing game does.
    sleep(Duration::from_millis(700));
    Ok(())
}

struct Player {
    child: Child,
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
}

fn start() -> Res<Player> {
    let child = Command::new(std::env::current_exe()?).arg("play").stdin(Stdio::piped()).spawn()?;
    for _ in 0..100 {
        sleep(Duration::from_millis(50));
        let device = DeviceEnumerator::new()?.get_default_device(Direction::Render)?;
        // SAFETY: plain COM calls.
        unsafe {
            let manager: IAudioSessionManager2 = device.as_immdevice().Activate(CLSCTX_ALL, None)?;
            let list = manager.GetSessionEnumerator()?;
            for i in 0..list.GetCount()? {
                let control: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
                if control.GetProcessId()? == child.id() {
                    return Ok(Player { child, volume: control.cast()?, control });
                }
            }
        }
    }
    Err("the child has no audio session".into())
}

fn main() -> Res {
    initialize_mta().ok()?;
    if std::env::args().nth(1).as_deref() == Some("play") {
        return play_silence();
    }
    let mut player = start()?;
    // The realistic way: a top priority thread blocked on the process itself.
    // SAFETY: plain call on the current thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL)? };
    for loaded in [false, true] {
        let stop = Arc::new(AtomicBool::new(!loaded));
        let load: Vec<_> = (0..std::thread::available_parallelism()?.get())
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || while !stop.load(Relaxed) {})
            })
            .collect();
        let mut kept = 0;
        for i in 0..20 {
            let volume = 0.4 + i as f32 / 100.0;
            // SAFETY: plain COM calls; a null event context is allowed.
            unsafe { player.volume.SetMasterVolume(0.001, std::ptr::null())? };
            sleep(Duration::from_millis(200));
            player.child.kill()?;
            player.child.wait()?;
            // SAFETY: as above.
            unsafe { player.volume.SetMasterVolume(volume, std::ptr::null())? };
            player = start()?;
            // SAFETY: as above.
            kept += u32::from(unsafe { player.volume.GetMasterVolume()? } == volume);
        }
        stop.store(true, Relaxed);
        for thread in load {
            let _ = thread.join();
        }
        println!("set right after the process exit, busy processor {loaded}: right volume {kept} of 20");
    }
    for graceful in [false, true] {
        for wait in [0u64, 1, 2, 5, 10, 20, 50] {
            let mut kept = 0;
            for volume in [0.4f32, 0.6, 0.8] {
                // SAFETY: plain COM calls; a null event context is allowed.
                unsafe { player.volume.SetMasterVolume(0.001, std::ptr::null())? };
                sleep(Duration::from_millis(200));
                if graceful {
                    drop(player.child.stdin.take());
                } else {
                    player.child.kill()?;
                }
                let asked = Instant::now();
                // SAFETY: as above.
                while unsafe { player.control.GetState()? } != AudioSessionStateExpired
                    && asked.elapsed() < Duration::from_secs(3)
                {
                    std::hint::spin_loop();
                }
                let expired = asked.elapsed();
                let late = Instant::now();
                while late.elapsed() < Duration::from_millis(wait) {
                    std::hint::spin_loop();
                }
                // SAFETY: as above.
                unsafe { player.volume.SetMasterVolume(volume, std::ptr::null())? };
                player.child.wait()?;
                player = start()?;
                // SAFETY: as above.
                let now = unsafe { player.volume.GetMasterVolume()? };
                kept += u32::from(now == volume);
                if wait == 0 && volume == 0.4 {
                    println!("   session expired {expired:?} after the close");
                }
            }
            println!("graceful {graceful}, {wait:>2} ms after expiry: right volume {kept} of 3");
        }
    }
    // SAFETY: as above.
    unsafe { player.volume.SetMasterVolume(1.0, std::ptr::null())? };
    sleep(Duration::from_millis(200));
    player.child.kill()?;
    player.child.wait()?;
    Ok(())
}
