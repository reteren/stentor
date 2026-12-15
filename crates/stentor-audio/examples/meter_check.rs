//! Checks the level meters of the mixer with a player of its own and an
//! inaudible 19 kHz tone. Other programs must stay as they were.
//!
//! Run: `cargo run --release -p stentor-audio --example meter_check`

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::{session_of, Res};
use stentor_audio::{list_sessions, set_session_state, MeterState, Mixer, MixerEvent};
use stentor_core::{meter_position, Ducking};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::GetCurrentProcess;

// Declared here: the `windows` feature that carries it is not needed elsewhere.
#[link(name = "kernel32")]
extern "system" {
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
}

const TONE_PEAK: f32 = 0.004;
const SAFE_OUTPUT: f32 = 0.01;

#[derive(Default)]
struct Seen {
    meters: Vec<MeterState>,
    events: usize,
}

struct Check {
    mixer: Mixer,
    seen: Arc<Mutex<Seen>>,
    id: String,
    failed: bool,
}

impl Check {
    fn meter(&self) -> Option<MeterState> {
        self.seen.lock().unwrap().meters.iter().find(|m| m.id == self.id).cloned()
    }

    fn events(&self) -> usize {
        self.seen.lock().unwrap().events
    }

    /// Prints the meter of the player every 100 ms for `time` and gives the last.
    fn watch(&self, label: &str, time: Duration) -> Option<MeterState> {
        let start = Instant::now();
        while start.elapsed() < time {
            sleep(Duration::from_millis(100));
            if let Some(m) = self.meter() {
                println!(
                    "     {label} {:>5} ms: level {:.3} peak {:.3}",
                    start.elapsed().as_millis(),
                    m.level,
                    m.peak
                );
            }
        }
        self.meter()
    }

    fn report(&mut self, name: &str, ok: bool, details: String) {
        self.failed |= !ok;
        println!("{} {name}: {details}", if ok { "ok  " } else { "FAIL" });
    }
}

fn others(player: &str) -> Res<BTreeMap<String, (f32, bool)>> {
    Ok(list_sessions(None)?
        .into_iter()
        .filter(|s| s.exe.to_string_lossy() != player)
        .map(|s| (s.instance_id, (s.volume, s.muted)))
        .collect())
}

/// CPU cycles of this process so far: the mixer thread is nearly all of it.
/// Finer than `GetProcessTimes`, which counts in 15.6 ms steps.
fn cycles() -> u64 {
    let mut cycles = 0;
    // SAFETY: the pseudo handle of the own process is always valid.
    let _ = unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut cycles) };
    cycles
}

/// Cycles one core runs in a second, measured by keeping it busy.
fn cycles_per_second() -> f64 {
    let (start, at) = (cycles(), Instant::now());
    while at.elapsed() < Duration::from_millis(300) {
        std::hint::spin_loop();
    }
    (cycles() - start) as f64 / at.elapsed().as_secs_f64()
}

/// Share of one core in percent used during `time`.
fn cpu_share(time: Duration, per_second: f64) -> f64 {
    let before = cycles();
    sleep(time);
    (cycles() - before) as f64 / (per_second * time.as_secs_f64()) * 100.0
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.02
}

fn main() -> Res {
    wasapi::initialize_mta().ok()?;
    if common::is_player() {
        return common::play_tone(TONE_PEAK);
    }
    let _holder = common::hold_own_output(SAFE_OUTPUT)?;
    let folder = tempfile::tempdir()?;
    let recovery = folder.path().join("recovery.json");

    let mut child = common::spawn_player()?;
    let session = session_of(&child)?;
    set_session_state(&session.device_id, &session.instance_id, 1.0, false)?;
    let id = session.exe.to_string_lossy().into_owned();
    let before = others(&id)?;

    let seen = Arc::new(Mutex::new(Seen::default()));
    let mixer = Mixer::start(&recovery, None, BTreeMap::new(), BTreeMap::new(), Ducking::default(), {
        let seen = seen.clone();
        move |event| {
            if let MixerEvent::Meters(meters) = event {
                let mut seen = seen.lock().unwrap();
                seen.meters = meters;
                seen.events += 1;
            }
        }
    })?;
    let mut check = Check { mixer, seen, id: id.clone(), failed: false };
    let per_second = cycles_per_second();
    let measure = Duration::from_secs(5);

    sleep(Duration::from_millis(1500));
    let tray_cpu = cpu_share(measure, per_second);
    check.report("off by default: no meters", check.events() == 0, format!("{} events", check.events()));

    check.mixer.set_metering(true);
    let full = meter_position(TONE_PEAK);
    let shown = check.watch("100 %", Duration::from_millis(800));
    let ok = shown.as_ref().is_some_and(|m| near(m.level, full) && m.peak >= m.level);
    check.report("meter shows the tone", ok, format!("expected level {full:.3}, {shown:?}"));

    let events = check.events();
    let metering_cpu = cpu_share(measure, per_second);
    let rate = (check.events() - events) as f64 / measure.as_secs_f64();
    check.report("a steady tone sends few events", rate < 10.0, format!("{rate:.1} per second"));

    // The tone is at -48 dBFS, so 50 % would already sit at the -54 dB floor.
    check.mixer.set_volume(&id, 0.7);
    let lower = meter_position(TONE_PEAK * 0.7);
    let shown = check.watch(" 70 %", Duration::from_millis(1600));
    let ok = shown.as_ref().is_some_and(|m| near(m.level, lower) && m.level > 0.03);
    check.report("meter follows the volume", ok, format!("expected level {lower:.3}, {shown:?}"));

    check.mixer.set_volume(&id, 2.0);
    let double = meter_position(TONE_PEAK * 2.0);
    let shown = check.watch("200 %", Duration::from_millis(800));
    let ok = shown.as_ref().is_some_and(|m| near(m.level, double));
    check.report("meter shows the boost", ok, format!("expected level {double:.3}, {shown:?}"));

    check.mixer.set_muted(&id, true);
    let shown = check.watch("muted", Duration::from_millis(2000));
    let ok = shown.as_ref().is_some_and(|m| m.level == 0.0 && m.peak == 0.0);
    check.report("muted meter falls to zero", ok, format!("{shown:?}"));
    check.mixer.set_muted(&id, false);
    // Without the boost streams the CPU is compared with the tray again.
    check.mixer.set_volume(&id, 1.0);
    sleep(Duration::from_millis(500));

    // With the window open the mixer refreshes every 100 ms anyway.
    check.mixer.set_watched(true);
    sleep(Duration::from_millis(300));
    let open_cpu = cpu_share(measure, per_second);
    check.mixer.set_metering(true);
    sleep(Duration::from_millis(300));
    let open_metering_cpu = cpu_share(measure, per_second);
    check.mixer.set_watched(false);

    check.mixer.set_metering(false);
    sleep(Duration::from_millis(100));
    let events = check.events();
    let off_cpu = cpu_share(measure, per_second);
    let quiet = check.events() == events;
    check.report("off again: no meters", quiet, format!("{} new events", check.events() - events));
    println!(
        "     cpu, % of one core at {:.2} GHz: tray {tray_cpu:.3}, tray + meters {metering_cpu:.3}, \
         open {open_cpu:.3}, open + meters {open_metering_cpu:.3}, tray after {off_cpu:.3}",
        per_second / 1e9
    );

    check.mixer.stop();
    child.kill()?;
    child.wait()?;
    let after = others(&id)?;
    let changed: Vec<_> = before.iter().filter(|(k, v)| after.get(*k).is_some_and(|now| now != *v)).collect();
    check.report("other programs are untouched", changed.is_empty(), format!("{} checked", before.len()));
    if check.failed {
        return Err("some checks failed".into());
    }
    Ok(())
}
