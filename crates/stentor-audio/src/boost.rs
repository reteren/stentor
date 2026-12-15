use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use stentor_core::{
    Band, DelayWatch, EffectChain, Effects, GainRamp, LeakGuard, Limiter, Phase, PlayQueue, QuietLift,
    SoftClip, VolumeSwitch, BANDS, BOOST_SESSION_VOLUME,
};
use wasapi::{
    AudioCaptureClient, AudioClient, AudioRenderClient, DeviceEnumerator, Direction, Handle, SampleType,
    StreamMode, WaveFormat,
};
use windows::core::{w, GUID};
use windows::Win32::Foundation::{HANDLE, WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    AvSetMmThreadCharacteristicsW, OpenProcess, WaitForMultipleObjects, WaitForSingleObject,
    PROCESS_SYNCHRONIZE,
};

use crate::close_guard::CloseGuard;
use crate::process_tree::OwnedHandle;
use crate::recovery::is_attenuated;
use crate::{
    in_tree, list_sessions, parent_map, AudioError, Recovery, RecoveryEntry, SessionInfo, SessionVolume,
};

const RATE: u32 = 48_000;
const FRAME_BYTES: usize = 8;
const CEILING: f32 = 0.98;
/// Peaks above this are rounded off, so loud music keeps more of the boost
/// (D-025).
const KNEE: f32 = 0.6;
/// From this loudness on the knee is fully used. Sound that is not made louder
/// keeps its peaks: an equalizer must not change what it does not touch.
const KNEE_FROM: f32 = 1.2;
/// 10 ms.
const PERIOD: usize = RATE as usize / 100;
/// More than 40 ms waiting is only delay.
const QUEUE_MAX: usize = PERIOD * 4;
/// Frames to keep in the device buffer.
const DEVICE_TARGET: usize = PERIOD * 2;
/// Kept in reserve from the start. Without it the first packets always ran
/// dry once, right at the switch, and left 20 ms of silence (`RESEARCH.md`).
const START_RESERVE: usize = PERIOD;
/// Largest packet that can be captured at once.
const MAX_PACKET: usize = RATE as usize;

/// Session of the capture stream. In the default session it would be scaled by
/// Stentor's own volume in the Windows mixer.
const CAPTURE_SESSION: GUID = GUID::from_u128(0x2b6f41d7_93c8_4e05_b1fa_6c8e0d357a94);

#[derive(Debug, Clone, Copy, Default)]
pub struct BoostStats {
    /// Times playback ran dry in the middle of the sound.
    pub underruns: u64,
    /// Blocks silenced because the program was not attenuated.
    pub leaks: u64,
    pub queued_frames: u32,
    pub running: bool,
}

/// What [`BoostStream::supervise`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supervision {
    Running,
    /// The boosted program exited.
    SourceGone,
    /// Someone else changed its volume. The boost has to stop.
    ChangedOutside,
}

/// [`Effects`] for the audio thread, which may not wait for a lock. Values of
/// two changes can mix for one packet; nobody hears that.
struct SharedEffects([AtomicU32; BANDS * 2 + 4]);

impl SharedEffects {
    fn new(effects: &Effects) -> Self {
        let shared = Self(Default::default());
        shared.set(effects);
        shared
    }

    fn set(&self, effects: &Effects) {
        let bands = effects.bands.iter().flat_map(|b| [b.freq, b.gain]);
        let rest = [effects.balance, effects.pitch, f32::from(u8::from(effects.on)), effects.lift_db];
        for (slot, value) in self.0.iter().zip(bands.chain(rest)) {
            slot.store(value.to_bits(), Relaxed);
        }
    }

    fn get(&self) -> Effects {
        let at = |i: usize| f32::from_bits(self.0[i].load(Relaxed));
        Effects {
            bands: std::array::from_fn(|i| Band { freq: at(i * 2), gain: at(i * 2 + 1) }),
            balance: at(BANDS * 2),
            pitch: at(BANDS * 2 + 1),
            on: at(BANDS * 2 + 2) != 0.0,
            lift_db: at(BANDS * 2 + 3),
        }
    }
}

struct Shared {
    stop: AtomicBool,
    gain_bits: AtomicU32,
    effects: SharedEffects,
    underruns: AtomicU64,
    leaks: AtomicU64,
    queued: AtomicU32,
    /// The copy plays sound captured from here on, in capture timestamp
    /// units; 0 before the attenuation.
    keep_from: AtomicU64,
    /// When the original was attenuated, in capture timestamp units; 0 before.
    attenuated_at: AtomicU64,
    /// When the copy may start to sound, in capture timestamp units; 0 before.
    start_at: AtomicU64,
}

/// Capture timestamps count 100 ns.
const TICKS_PER_MS: u64 = 10_000;
/// Capture timestamps run ahead of the volume: the change shows in sound
/// stamped 40 to 50 ms after it was made (`RESEARCH.md`).
const CHANGES_AFTER: u64 = 20 * TICKS_PER_MS;
const CHANGED_AFTER: u64 = 70 * TICKS_PER_MS;

/// The copy starts this long after the switch begins: time to collect and
/// write its first sound.
const START_LEAD: u64 = 40 * TICKS_PER_MS;
/// Written sound is heard a little later, so the original goes after that.
const ATTENUATE_AFTER: u64 = START_LEAD + 10 * TICKS_PER_MS;

/// Everything between a captured packet and the queue.
struct Chain {
    guard: LeakGuard,
    lift: QuietLift,
    ramp: GainRamp,
    effects: EffectChain,
    limiter: Limiter,
    delay: DelayWatch,
    switch: VolumeSwitch,
    dry_since: Option<Instant>,
}

impl Chain {
    fn feed(
        &mut self,
        queue: &mut PlayQueue,
        block: &mut [f32],
        timestamp: u64,
        padding: usize,
        shared: &Shared,
    ) {
        // Sound at the old volume fills the gap the copy would leave.
        let attenuated_at = shared.attenuated_at.load(Relaxed);
        let phase = if attenuated_at == 0 || timestamp < attenuated_at + CHANGES_AFTER {
            Phase::Old
        } else if timestamp < attenuated_at + CHANGED_AFTER {
            Phase::Changing
        } else {
            Phase::New
        };
        self.switch.process(block, phase);
        if self.guard.process(block) {
            shared.leaks.fetch_add(1, Relaxed);
        }
        let gain = f32::from_bits(shared.gain_bits.load(Relaxed));
        let effects = shared.effects.get();
        // Before the fader: what is quiet must not depend on it.
        self.lift.process(block, effects.lift_db);
        self.ramp.process(block, gain);
        self.effects.process(block, &effects);
        knee(gain * BOOST_SESSION_VOLUME * effects.lift()).process(block);
        self.limiter.process(block);
        let surplus = self.delay.observe(queue.frames() + padding);
        queue.push(block);
        queue.skip(surplus);
        // A longer gap means that the program itself paused.
        if self.dry_since.take().is_some_and(|t| t.elapsed() < Duration::from_millis(100)) {
            shared.underruns.fetch_add(1, Relaxed);
            // Packets come too close to the device period, or too late:
            // keep one period in reserve from now on.
            queue.set_target(PERIOD * 2);
            self.delay.set_needed(PERIOD);
        }
    }
}

/// Rounds off more the louder the sound was made.
fn knee(loudness: f32) -> SoftClip {
    let part = ((loudness - 1.0) / (KNEE_FROM - 1.0)).clamp(0.0, 1.0);
    let flat = CEILING - 0.01;
    SoftClip::new(flat + (KNEE - flat) * part, CEILING)
}

/// Longest wait for the first real sound from a new capture stream. A program
/// that is silent right now sends none.
const WARM_UP_MAX: Duration = Duration::from_millis(150);

/// Now, in capture timestamp units.
fn capture_clock() -> u64 {
    let (mut count, mut frequency) = (0i64, 0i64);
    // SAFETY: plain calls that cannot fail on Windows XP and later.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (count as u128 * 10_000_000 / frequency.max(1) as u128) as u64
}

/// Plays a louder copy of one program and keeps the original almost silent.
///
/// Dropping the stream without [`stop`](Self::stop) ends the copy but leaves
/// the program attenuated until the next [`Recovery::restore_running`].
pub struct BoostStream {
    device_id: String,
    root_pid: u32,
    /// Instance identifiers of the sessions attenuated by this stream.
    sessions: Vec<String>,
    /// Volume to give back, or `None` for the one each session had.
    restore: Option<f32>,
    close_guards: Vec<CloseGuard>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Result<(), AudioError>>>,
}

impl BoostStream {
    /// Boosts every session that `root_pid` and its descendants have on the device.
    /// When the boost ends they get the volume `restore`, or the one they had.
    pub fn start(
        device_id: &str,
        root_pid: u32,
        boost_gain: f32,
        effects: &Effects,
        restore: Option<f32>,
        recovery: &mut Recovery,
    ) -> Result<Self, AudioError> {
        let parents = parent_map()?;
        if in_tree(std::process::id(), root_pid, &parents) {
            return Err(AudioError::OwnProcess);
        }
        let found: Vec<SessionInfo> = list_sessions(Some(device_id))?
            .into_iter()
            .filter(|s| in_tree(s.pid, root_pid, &parents))
            .collect();
        if found.is_empty() {
            return Err(AudioError::SessionNotFound(format!("process {root_pid}")));
        }
        if found.iter().all(|s| s.muted) {
            return Err(AudioError::Muted);
        }

        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            gain_bits: AtomicU32::new(boost_gain.to_bits()),
            effects: SharedEffects::new(effects),
            underruns: AtomicU64::new(0),
            leaks: AtomicU64::new(0),
            queued: AtomicU32::new(0),
            keep_from: AtomicU64::new(0),
            attenuated_at: AtomicU64::new(0),
            start_at: AtomicU64::new(0),
        });
        let (ready_tx, ready_rx) = mpsc::channel();
        let (go_tx, go_rx) = mpsc::channel();
        let (started_tx, started_rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("stentor-boost".into()).spawn({
            let shared = shared.clone();
            let device_id = device_id.to_owned();
            move || {
                wasapi::initialize_mta().ok()?;
                let streams = Streams::open(&device_id, root_pid)?;
                // No receiver or no sender means that `start` gave up.
                if ready_tx.send(()).is_ok() && go_rx.recv().is_ok() {
                    streams.run(&shared, &started_tx)?;
                }
                Ok(())
            }
        })?;
        let mut stream = Self {
            device_id: device_id.to_owned(),
            root_pid,
            sessions: Vec::new(),
            restore,
            close_guards: Vec::new(),
            shared,
            thread: Some(thread),
        };
        // Nothing is attenuated until both streams run. The copy then starts
        // with the sound from just before the attenuation, so that the switch
        // leaves no silence.
        if ready_rx.recv().is_err() || go_tx.send(()).is_err() || started_rx.recv().is_err() {
            stream.join()?;
            return Err(AudioError::ThreadPanicked);
        }
        // The slow part first: the file and the guards.
        let mut controls = Vec::new();
        for session in &found {
            match stream.prepare(session, recovery) {
                Ok(control) => controls.extend(control),
                Err(e) => {
                    stream.stop(recovery)?;
                    return Err(e);
                }
            }
        }
        // The copy is told when to start, and the original is attenuated just
        // in time for it: written sound takes a while to be heard.
        let now = capture_clock();
        stream.shared.keep_from.store(now, Relaxed);
        stream.shared.start_at.store(now + START_LEAD, Relaxed);
        std::thread::sleep(Duration::from_micros(ATTENUATE_AFTER / 10));
        for control in &controls {
            if let Err(e) = control.set_volume(BOOST_SESSION_VOLUME) {
                stream.stop(recovery)?;
                return Err(e);
            }
        }
        stream.shared.attenuated_at.store(capture_clock(), Relaxed);
        Ok(stream)
    }

    /// Call about every 100 ms. Attenuates sessions that appeared since the last
    /// call and reports why the boost should stop, if it should.
    pub fn supervise(&mut self, recovery: &mut Recovery) -> Result<Supervision, AudioError> {
        let sessions = list_sessions(Some(&self.device_id))?;
        self.supervise_sessions(&sessions, &parent_map()?, recovery)
    }

    /// [`supervise`](Self::supervise) with the sessions of the device already at hand.
    pub(crate) fn supervise_sessions(
        &mut self,
        sessions: &[SessionInfo],
        parents: &HashMap<u32, u32>,
        recovery: &mut Recovery,
    ) -> Result<Supervision, AudioError> {
        if !self.stats().running {
            self.join()?;
            return Ok(Supervision::SourceGone);
        }
        for session in sessions {
            if self.sessions.contains(&session.instance_id) {
                if !is_attenuated(session.volume) {
                    return Ok(Supervision::ChangedOutside);
                }
            } else if in_tree(session.pid, self.root_pid, parents) {
                self.attenuate(session, recovery)?;
            }
        }
        Ok(Supervision::Running)
    }

    pub fn set_gain(&self, boost_gain: f32) {
        self.shared.gain_bits.store(boost_gain.to_bits(), Relaxed);
    }

    pub fn set_effects(&self, effects: &Effects) {
        self.shared.effects.set(effects);
    }

    /// The fader moved: from now on the sessions get this volume back.
    pub(crate) fn set_restore(&mut self, volume: f32, recovery: &mut Recovery) -> Result<(), AudioError> {
        if self.restore == Some(volume) {
            return Ok(());
        }
        recovery.move_volumes(&self.sessions, volume)?;
        for guard in &self.close_guards {
            guard.update(volume, None);
        }
        self.restore = Some(volume);
        Ok(())
    }

    pub fn stats(&self) -> BoostStats {
        BoostStats {
            underruns: self.shared.underruns.load(Relaxed),
            leaks: self.shared.leaks.load(Relaxed),
            queued_frames: self.shared.queued.load(Relaxed),
            running: self.thread.as_ref().is_some_and(|t| !t.is_finished()),
        }
    }

    /// Gives the volumes back and ends the copy. Volumes that cannot be given
    /// back, because the program is gone, stay in `recovery`.
    pub fn stop(self, recovery: &mut Recovery) -> Result<(), AudioError> {
        self.stop_at(None, recovery)
    }

    /// [`stop`](Self::stop), but with this volume instead of the saved one.
    pub(crate) fn stop_at(mut self, volume: Option<f32>, recovery: &mut Recovery) -> Result<(), AudioError> {
        // Volumes first: the leak guard silences the copy as soon as the original is back.
        let restored = recovery.restore_sessions(&self.sessions, volume);
        self.shared.stop.store(true, Relaxed);
        let joined = self.join();
        restored.and(joined)
    }

    pub(crate) fn root_pid(&self) -> u32 {
        self.root_pid
    }

    /// Instance identifiers of the sessions this stream keeps attenuated.
    pub(crate) fn sessions(&self) -> &[String] {
        &self.sessions
    }

    fn attenuate(&mut self, session: &SessionInfo, recovery: &mut Recovery) -> Result<(), AudioError> {
        match self.prepare(session, recovery)? {
            Some(control) => control.set_volume(BOOST_SESSION_VOLUME),
            None => Ok(()),
        }
    }

    /// Records the volume to give back and starts the close guard. `None` if
    /// the session closed in the meantime.
    fn prepare(
        &mut self,
        session: &SessionInfo,
        recovery: &mut Recovery,
    ) -> Result<Option<SessionVolume>, AudioError> {
        let volume = self.restore.unwrap_or_else(|| original_volume(session, recovery.entries()));
        recovery.remember(RecoveryEntry {
            exe: session.exe.clone(),
            device_id: session.device_id.clone(),
            instance_id: session.instance_id.clone(),
            volume,
            ducked_to: None,
        })?;
        self.sessions.push(session.instance_id.clone());
        // Without the guard the recovery entry still gives the volume back later.
        self.close_guards.extend(CloseGuard::start(session, volume, None));
        match SessionVolume::open(&session.device_id, &session.instance_id) {
            Ok(control) => Ok(Some(control)),
            Err(AudioError::SessionNotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn join(&mut self) -> Result<(), AudioError> {
        match self.thread.take() {
            Some(thread) => thread.join().unwrap_or(Err(AudioError::ThreadPanicked)),
            None => Ok(()),
        }
    }
}

impl Drop for BoostStream {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
    }
}

/// Windows opens a new session at the volume the program had last, which is our
/// own attenuated one while the program is boosted. The real volume is then the
/// one saved for another session of the same program.
fn original_volume(session: &SessionInfo, saved: &[RecoveryEntry]) -> f32 {
    if !is_attenuated(session.volume) {
        return session.volume;
    }
    saved.iter().find(|e| e.exe == session.exe && e.device_id == session.device_id).map_or(1.0, |e| e.volume)
}

/// Everything the audio thread owns. Nothing is allocated after `open`.
struct Streams {
    source: Option<OwnedHandle>,
    capture_client: AudioClient,
    capture: AudioCaptureClient,
    capture_event: Handle,
    render_client: AudioClient,
    render: AudioRenderClient,
    render_event: Handle,
    bytes: Vec<u8>,
    samples: Vec<f32>,
    queue: PlayQueue,
}

impl Streams {
    fn open(device_id: &str, root_pid: u32) -> Result<Self, AudioError> {
        let format = WaveFormat::new(32, 32, SampleType::Float, RATE as usize, 2, None);
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };

        let mut capture_client = AudioClient::new_application_loopback_client(root_pid, true)?;
        capture_client.initialize_client(&format, Direction::Capture, mode, Some(CAPTURE_SESSION))?;
        let mut render_client = DeviceEnumerator::new()?.get_device(device_id)?.get_iaudioclient()?;
        render_client.initialize_client(&format, Direction::Render, mode, None)?;

        Ok(Self {
            // SAFETY: plain call. No access to the process only means its exit goes unnoticed.
            source: unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, root_pid) }.ok().map(OwnedHandle),
            capture: capture_client.get_audiocaptureclient()?,
            capture_event: capture_client.set_get_eventhandle()?,
            capture_client,
            render: render_client.get_audiorenderclient()?,
            render_event: render_client.set_get_eventhandle()?,
            render_client,
            bytes: vec![0; MAX_PACKET * FRAME_BYTES],
            samples: vec![0.0; MAX_PACKET * 2],
            queue: PlayQueue::new(START_RESERVE + PERIOD, QUEUE_MAX),
        })
    }

    fn run(mut self, shared: &Shared, started: &Sender<()>) -> Result<(), AudioError> {
        let mut task = 0;
        // SAFETY: plain call; the priority ends with the thread. Without it audio still works.
        let _ = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) };
        let mut chain = Chain {
            guard: LeakGuard::new(RATE, BOOST_SESSION_VOLUME),
            lift: QuietLift::new(RATE, BOOST_SESSION_VOLUME),
            ramp: GainRamp::new(RATE),
            effects: EffectChain::new(RATE, &shared.effects.get()),
            limiter: Limiter::new(RATE, CEILING),
            delay: DelayWatch::new(START_RESERVE, 100),
            switch: VolumeSwitch::new(BOOST_SESSION_VOLUME),
            dry_since: None,
        };
        // Sound handed to the device at the last wake, in frames.
        let mut ahead = 0;
        let events: [HANDLE; 2] = [self.render_event.as_handle(), self.capture_event.as_handle()];

        self.capture_client.start_stream()?;
        self.render_client.start_stream()?;
        // A new capture stream begins with about 30 ms of silence. Attenuating
        // before real sound arrives would put that silence into the switch.
        let opened = Instant::now();
        let mut warming = true;
        let mut sounding = false;
        while !shared.stop.load(Relaxed) && !self.source_exited() {
            // SAFETY: both events live as long as `self`.
            let woken_by = unsafe { WaitForMultipleObjects(&events, false, 100) };
            if woken_by == WAIT_FAILED {
                return Err(windows::core::Error::from_thread().into());
            }
            // The device has just taken one period. Having less than that is a gap.
            if woken_by == WAIT_OBJECT_0 && self.queue.is_playing() && ahead < PERIOD {
                self.queue.pause();
                chain.dry_since = Some(Instant::now());
            }

            while self.capture.get_next_packet_size()?.unwrap_or(0) > 0 {
                let (frames, info) = self.capture.read_from_device(&mut self.bytes)?;
                if frames == 0 {
                    break;
                }
                let block = &mut self.samples[..frames as usize * 2];
                for (sample, raw) in block.iter_mut().zip(self.bytes.as_chunks::<4>().0.iter()) {
                    *sample = f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                }
                let keep_from = shared.keep_from.load(Relaxed);
                if keep_from == 0 {
                    if warming && (opened.elapsed() >= WARM_UP_MAX || block.iter().any(|s| *s != 0.0)) {
                        warming = false;
                        let _ = started.send(());
                    }
                    continue;
                }
                let padding = self.render_client.get_current_padding()? as usize;
                if info.timestamp >= keep_from {
                    let block = &mut self.samples[..frames as usize * 2];
                    chain.feed(&mut self.queue, block, info.timestamp, padding, shared);
                }
            }

            // No packets at all from a silent program.
            if warming && opened.elapsed() >= WARM_UP_MAX {
                warming = false;
                let _ = started.send(());
            }

            let waiting = self.render_client.get_current_padding()? as usize;
            let free = self.render_client.get_available_space_in_frames()? as usize;
            let mut wanted = DEVICE_TARGET.saturating_sub(waiting).min(free);
            // Until the original goes quiet, the copy keeps silent.
            // Silence written ahead would delay the first sound behind it.
            let mut silent = 0;
            if !sounding {
                let start_at = shared.start_at.load(Relaxed);
                if start_at == 0 {
                    wanted = 0;
                } else {
                    let mix_at = capture_clock() + waiting as u64 * 10_000_000 / RATE as u64;
                    let lead = start_at.saturating_sub(mix_at) * RATE as u64 / 10_000_000;
                    silent = (lead as usize).min(wanted);
                    sounding = silent < wanted;
                }
            }
            self.samples[..silent * 2].fill(0.0);
            let frames = silent + self.queue.pull(&mut self.samples[silent * 2..wanted * 2]);
            for (raw, sample) in self.bytes.as_chunks_mut::<4>().0.iter_mut().zip(&self.samples[..frames * 2])
            {
                raw.copy_from_slice(&sample.to_le_bytes());
            }
            self.render.write_to_device(&self.bytes[..frames * FRAME_BYTES], None)?;
            ahead = waiting + frames;
            shared.queued.store((self.queue.frames() + ahead) as u32, Relaxed);
        }
        self.capture_client.stop_stream()?;
        self.render_client.stop_stream()?;
        Ok(())
    }

    fn source_exited(&self) -> bool {
        // SAFETY: the handle is valid until dropped.
        self.source.as_ref().is_some_and(|p| unsafe { WaitForSingleObject(p.0, 0) } == WAIT_OBJECT_0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(exe: &str, volume: f32) -> SessionInfo {
        SessionInfo {
            pid: 1,
            exe: exe.into(),
            device_id: "device".into(),
            instance_id: "new".into(),
            volume,
            muted: false,
            active: true,
        }
    }

    fn saved(exe: &str, volume: f32) -> RecoveryEntry {
        RecoveryEntry {
            exe: exe.into(),
            device_id: "device".into(),
            instance_id: "old".into(),
            volume,
            ducked_to: None,
        }
    }

    #[test]
    fn effects_reach_the_audio_thread_unchanged() {
        let mut effects =
            Effects { on: false, balance: -0.3, pitch: 5.0, lift_db: 9.0, ..Effects::default() };
        effects.bands[4] = Band { freq: 3100.0, gain: -7.5 };
        assert_eq!(SharedEffects::new(&effects).get(), effects);
    }

    #[test]
    fn only_louder_sound_is_rounded_off() {
        let peak = |loudness| {
            let mut one = [0.95];
            knee(loudness).process(&mut one);
            one[0]
        };
        assert_eq!(peak(1.0), 0.95);
        assert!(peak(2.0) < 0.9);
    }

    #[test]
    fn new_session_keeps_its_own_volume() {
        assert_eq!(original_volume(&session("a", 0.4), &[saved("a", 0.3)]), 0.4);
    }

    #[test]
    fn session_opened_attenuated_takes_the_saved_volume_of_its_program() {
        let entries = [saved("b", 0.7), saved("a", 0.3)];
        assert_eq!(original_volume(&session("a", BOOST_SESSION_VOLUME), &entries), 0.3);
        assert_eq!(original_volume(&session("c", BOOST_SESSION_VOLUME), &entries), 1.0);
    }
}
