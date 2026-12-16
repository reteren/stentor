use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;
use stentor_core::{
    playing_first, Ballistics, Channel, Ducker, Ducking, Effects, MeterReading, Role, Step,
    BOOST_SESSION_VOLUME,
};
use wasapi::{DeviceEnumerator, Direction};

use crate::close_guard::CloseGuard;
use crate::recovery::{is_attenuated, is_ours};
use crate::sessions::exe_path;
use crate::{
    capture_roots, in_tree, list_sessions, parent_map, program_name, AudioError, BoostStream, Recovery,
    RecoveryEntry, SessionInfo, SessionVolume, Supervision,
};

/// While someone looks at the mixer or a program is boosted.
const FAST: Duration = Duration::from_millis(100);
/// In the tray: only new sessions and lost volumes matter.
const SLOW: Duration = Duration::from_secs(1);
/// A program heard this recently counts as playing when the channels are put in order (D-050).
const PLAYING_WITHIN: Duration = Duration::from_secs(30);
/// While the window is open the channels move only after this long without a change from it.
const ORDER_AFTER_TOUCH: Duration = Duration::from_secs(3);
/// Quieter than this (about -60 dB) is silence.
const HEARD: f32 = 0.001;
/// How often the voice level is read while there is sound or ducking.
const LISTEN: Duration = Duration::from_millis(20);
/// The same while the voice program is silent.
const LISTEN_IDLE: Duration = Duration::from_millis(100);
const DEVICES_EVERY: Duration = Duration::from_secs(2);
/// Pause after a boost that could not start.
const RETRY_AFTER: Duration = Duration::from_secs(3);
/// Saved volumes are reported once the slider rests.
const SAVE_AFTER: Duration = Duration::from_millis(500);
/// Smaller differences are rounding, not somebody else's change.
const SAME_VOLUME: f32 = 0.004;
/// How often the level meters are read while the window shows them.
const METER_EVERY: Duration = Duration::from_millis(33);
/// Smaller movements of a meter are not sent.
const SAME_METER: f32 = 0.005;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeviceState {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProgramState {
    /// Path of the exe.
    pub id: String,
    pub name: String,
    /// 0..=2.
    pub volume: f32,
    pub muted: bool,
    /// What is heard now: less than `volume` while somebody talks.
    pub level: f32,
    /// Whether it is playing right now.
    pub active: bool,
    /// Why it cannot go above 100 %, if it cannot.
    pub problem: Option<String>,
    pub effects: Effects,
}

/// Level meter of one program, as positions in 0..=1 on a dB scale.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MeterState {
    /// Path of the exe, as in [`ProgramState::id`].
    pub id: String,
    /// What is heard now.
    pub level: f32,
    /// The marker of the recent loudest point.
    pub peak: f32,
}

/// Everything the window shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MixerState {
    pub devices: Vec<DeviceState>,
    /// The chosen device; `None` follows the Windows default.
    pub chosen: Option<String>,
    /// The device whose programs are shown; `None` when there is no output.
    pub device: Option<String>,
    pub programs: Vec<ProgramState>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MixerEvent {
    State(MixerState),
    /// Volumes above 100 % to remember, by program.
    Boosts(BTreeMap<String, f32>),
    /// Whether a crash from now on could leave a wrong volume behind.
    NeedsGuard(bool),
    /// Level meters of the shown programs, only while metering is on.
    Meters(Vec<MeterState>),
}

enum Command {
    Volume(String, f32),
    Muted(String, bool),
    Effects(String, Effects),
    Device(Option<String>),
    Watched(bool),
    Ducking(Ducking),
    Metering(bool),
    Stop,
}

/// The audio engine. One thread owns all sessions and boosts.
pub struct Mixer {
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl Mixer {
    /// `events` runs on the engine thread and must not block.
    pub fn start(
        recovery_file: &Path,
        device: Option<String>,
        boosts: BTreeMap<String, f32>,
        effects: BTreeMap<String, Effects>,
        ducking: Ducking,
        events: impl Fn(MixerEvent) + Send + 'static,
    ) -> Result<Self, AudioError> {
        let recovery = Recovery::open(recovery_file)?;
        let (commands, received) = mpsc::channel();
        let thread = std::thread::Builder::new().name("stentor-mixer".into()).spawn(move || {
            if wasapi::initialize_mta().is_ok() {
                Engine::new(recovery, device, boosts, effects, ducking, Box::new(events)).run(&received);
            }
        })?;
        Ok(Self { commands, thread: Some(thread) })
    }

    pub fn set_volume(&self, program: &str, volume: f32) {
        self.send(Command::Volume(program.to_owned(), volume));
    }

    pub fn set_muted(&self, program: &str, muted: bool) {
        self.send(Command::Muted(program.to_owned(), muted));
    }

    /// Equalizer, balance and pitch of one program.
    pub fn set_effects(&self, program: &str, effects: Effects) {
        self.send(Command::Effects(program.to_owned(), effects));
    }

    /// `None` follows the Windows default.
    pub fn select_device(&self, device: Option<String>) {
        self.send(Command::Device(device));
    }

    /// Whether the mixer is on screen. Otherwise the engine looks less often.
    pub fn set_watched(&self, watched: bool) {
        self.send(Command::Watched(watched));
    }

    pub fn set_ducking(&self, ducking: Ducking) {
        self.send(Command::Ducking(ducking));
    }

    /// Whether the level meters are read and sent as [`MixerEvent::Meters`].
    /// Off by default: in the tray nobody sees them.
    pub fn set_metering(&self, on: bool) {
        self.send(Command::Metering(on));
    }

    /// Ends all boosts and ducking and gives the volumes back.
    pub fn stop(&mut self) {
        self.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    fn send(&self, command: Command) {
        // The engine is gone only after `stop`.
        let _ = self.commands.send(command);
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One Windows session of a program. `info` holds what Windows had last,
/// including our own changes, so any other value is somebody else's.
struct Live {
    info: SessionInfo,
    control: SessionVolume,
    held: Option<Held>,
    /// The real volume of a session that Windows opened at the ducked volume of
    /// its program.
    opened_for: Option<f32>,
}

/// A ducked session.
struct Held {
    /// Volume without ducking.
    base: f32,
    lowest: f32,
    guard: Option<CloseGuard>,
}

impl Live {
    /// Volume without ducking.
    fn base(&self) -> f32 {
        self.held.as_ref().map(|h| h.base).or(self.opened_for).unwrap_or(self.info.volume)
    }

    /// Sets the volume `volume`, which may be above 1, lowered by `duck`. Before
    /// it gets lower, the real one is saved (D-006).
    fn place(&mut self, volume: f32, duck: Duck, recovery: &mut Recovery) {
        let base = volume.min(1.0);
        if duck.factor >= 1.0 {
            self.set_volume(base);
            if self.info.volume == base {
                self.opened_for = None;
                self.let_go(recovery);
            }
            return;
        }
        let lowest = base * duck.depth;
        if self.held.as_ref().is_none_or(|h| h.base != base || h.lowest != lowest) {
            let entry = RecoveryEntry {
                exe: self.info.exe.clone(),
                device_id: self.info.device_id.clone(),
                instance_id: self.info.instance_id.clone(),
                volume: base,
                ducked_to: Some(lowest),
            };
            if recovery.update(entry).is_err() {
                return;
            }
            // Without the guard the entry still gives the volume back later.
            let guard = match self.held.take().and_then(|h| h.guard) {
                Some(guard) => {
                    guard.update(base, Some(lowest));
                    Some(guard)
                }
                None => CloseGuard::start(&self.info, base, Some(lowest)).ok(),
            };
            self.held = Some(Held { base, lowest, guard });
            self.opened_for = None;
        }
        self.set_volume((volume * duck.factor).min(1.0));
    }

    /// The volume is right as it is now.
    fn let_go(&mut self, recovery: &mut Recovery) {
        if self.held.take().is_some() {
            // If the file cannot be written, the entry goes with a later change.
            let _ = recovery.forget(&self.info.instance_id);
        }
    }

    fn set_volume(&mut self, volume: f32) {
        if self.info.volume != volume && self.control.set_volume(volume).is_ok() {
            self.info.volume = volume;
        }
    }

    fn set_muted(&mut self, muted: bool) {
        if self.info.muted != muted && self.control.set_muted(muted).is_ok() {
            self.info.muted = muted;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Duck {
    /// 1 is the full volume.
    factor: f32,
    /// Where the factor goes while somebody talks.
    depth: f32,
}

impl Duck {
    const NONE: Self = Self { factor: 1.0, depth: 1.0 };

    /// For a program that follows only partly: 0 not at all, 1 fully.
    fn by(self, strength: f32) -> Self {
        Self { factor: self.factor.powf(strength), depth: self.depth.powf(strength) }
    }
}

struct Program {
    id: String,
    name: String,
    channel: Channel,
    /// Set here or restored from the settings. Until then the program is only
    /// shown and Windows decides.
    ours: bool,
    role: Option<Role>,
    /// How much it follows the voices.
    strength: f32,
    /// dB for the quiet parts, if it is a voice.
    lift_db: f32,
    duck: Duck,
    /// The user set a volume in the Windows mixer while it was ducked. It is
    /// left alone until the talking is over.
    released: bool,
    sessions: Vec<Live>,
    streams: Vec<BoostStream>,
    effects: Effects,
    /// Another program plays from inside this one, so its sound cannot be
    /// captured alone.
    blocked: bool,
    problem: Option<String>,
    retry_at: Option<Instant>,
    meter: Ballistics,
    /// When it last made a sound. An active session alone says little: Steam, Discord and many others
    /// keep theirs active in silence.
    heard: Option<Instant>,
}

impl Program {
    fn new(id: &str, name: String, saved: Option<f32>) -> Self {
        Self {
            id: id.to_owned(),
            name,
            channel: Channel::new(saved.unwrap_or(1.0), false),
            ours: saved.is_some(),
            role: None,
            strength: 1.0,
            lift_db: 0.0,
            duck: Duck::NONE,
            released: false,
            sessions: Vec::new(),
            streams: Vec::new(),
            effects: Effects::default(),
            blocked: false,
            problem: None,
            retry_at: None,
            meter: Ballistics::default(),
            heard: None,
        }
    }

    /// Notes whether it makes a sound now. The Windows meter reads before the volume (D-021), so a
    /// boosted or turned down program counts too.
    fn listen_now(&mut self) {
        if self.sessions.iter().filter_map(|live| live.control.peak().ok()).any(|peak| peak > HEARD) {
            self.heard = Some(Instant::now());
        }
    }

    fn playing(&self) -> bool {
        self.heard.is_some_and(|at| at.elapsed() < PLAYING_WITHIN)
    }

    fn set_duck(&mut self, duck: Duck) {
        self.duck = if self.role == Some(Role::Quieter) { duck.by(self.strength) } else { Duck::NONE };
        self.released &= self.duck.factor < 1.0;
    }

    fn duck_now(&self) -> Duck {
        if self.released {
            Duck::NONE
        } else {
            self.duck
        }
    }

    fn set_effects(&mut self, effects: Effects) {
        self.effects = effects;
        self.channel.set_effects(self.sound().audible() && !self.blocked);
    }

    /// Everything that changes its sound.
    fn sound(&self) -> Effects {
        Effects { lift_db: self.lift_db, ..self.effects }
    }

    /// Volume of the Windows sessions when nothing is captured.
    fn plain_volume(&self) -> f32 {
        self.channel.volume().min(1.0)
    }

    /// Loudest sound of a voice program that can be heard.
    fn voice(&self) -> f32 {
        if self.role != Some(Role::Voice) || self.channel.volume() == 0.0 {
            return 0.0;
        }
        self.sessions
            .iter()
            .filter(|live| !live.info.muted)
            .filter_map(|live| live.control.peak().ok())
            .fold(0.0, f32::max)
    }

    /// Part of the sound that is heard: less than the volume while ducked.
    fn level(&self) -> f32 {
        self.channel.volume() * self.duck_now().factor
    }

    /// Moves the level meter by the sound since the last reading. The Windows
    /// meter sees the sound before volume and mute (D-021), so they are applied
    /// here.
    fn read_meter(&mut self, passed: Duration) -> MeterReading {
        let heard = if self.channel.muted() { 0.0 } else { self.level() };
        let peak = if heard > 0.0 {
            self.sessions
                .iter()
                .filter(|live| !live.info.muted)
                .filter_map(|live| live.control.peak().ok())
                .fold(0.0, f32::max)
        } else {
            0.0
        };
        self.meter.tick(peak * heard, passed)
    }

    fn end_boost(&mut self, volume: f32, recovery: &mut Recovery) {
        for stream in self.streams.drain(..) {
            // A failure leaves the recovery entry for the next refresh.
            let _ = stream.stop_at(Some(volume), recovery);
        }
        for live in &mut self.sessions {
            if is_attenuated(live.info.volume) {
                live.info.volume = volume;
            }
        }
        self.channel.set_boosted(false);
    }

    /// Brings Windows in line with the channel.
    fn apply(&mut self, device: &str, parents: &HashMap<u32, u32>, recovery: &mut Recovery) {
        let duck = self.duck_now();
        if !self.ours {
            for live in &mut self.sessions {
                live.place(live.base(), duck, recovery);
            }
            return;
        }
        let now = Instant::now();
        for live in &mut self.sessions {
            live.set_muted(self.channel.muted());
        }
        match self.channel.next(now, duck.factor < 1.0) {
            Step::Sessions(volume) => self.set_sessions(volume, recovery),
            Step::StartBoost(_) if self.retry_at.is_some_and(|at| now < at) => {
                self.set_sessions(self.plain_volume(), recovery)
            }
            Step::StartBoost(gain) => {
                self.start_streams(device, gain, parents, recovery);
                if self.streams.is_empty() {
                    self.retry_at = Some(now + RETRY_AFTER);
                    self.set_sessions(self.plain_volume(), recovery);
                } else {
                    self.retry_at = None;
                    self.channel.set_boosted(true);
                }
            }
            Step::Gain(gain) => {
                let gain = gain * duck.factor;
                let sound = self.sound();
                for stream in &self.streams {
                    stream.set_gain(gain);
                    stream.set_effects(&sound);
                }
                self.start_streams(device, gain, parents, recovery);
            }
            Step::StopBoost(volume) => {
                self.end_boost(volume, recovery);
                self.set_sessions(volume, recovery);
            }
        }
    }

    fn set_sessions(&mut self, volume: f32, recovery: &mut Recovery) {
        let duck = self.duck_now();
        for live in &mut self.sessions {
            live.place(volume, duck, recovery);
        }
    }

    /// One stream per independent process tree: Discord plays from two.
    fn start_streams(
        &mut self,
        device: &str,
        gain: f32,
        parents: &HashMap<u32, u32>,
        recovery: &mut Recovery,
    ) {
        let pids: Vec<u32> = self.sessions.iter().map(|s| s.info.pid).collect();
        let roots = capture_roots(&pids, parents);
        // A parent that began to play replaces the stream of its child.
        let (kept, replaced): (Vec<_>, Vec<_>) =
            self.streams.drain(..).partition(|s| roots.contains(&s.root_pid()));
        self.streams = kept;
        for stream in replaced {
            let _ = stream.stop_at(Some(self.plain_volume()), recovery);
        }
        let sound = self.sound();
        for root in roots {
            if self.streams.iter().any(|s| s.root_pid() == root) {
                continue;
            }
            // Afterwards the program should be as loud as the fader says, or as
            // Windows allows, not at the volume it had long ago.
            let restore = Some(self.plain_volume());
            match BoostStream::start(device, root, gain, &sound, restore, recovery) {
                Ok(stream) => {
                    for live in &mut self.sessions {
                        if stream.sessions().contains(&live.info.instance_id) {
                            live.info.volume = BOOST_SESSION_VOLUME;
                        }
                    }
                    self.streams.push(stream);
                }
                Err(AudioError::Muted | AudioError::SessionNotFound(_)) => {}
                Err(e) => self.problem = Some(format!("cannot be boosted or changed: {e}")),
            }
        }
    }

    /// Takes over new sessions, drops closed ones and accepts changes made in
    /// the Windows mixer or by the program itself. `all` are the sessions of
    /// the whole device.
    fn update(
        &mut self,
        own: &[SessionInfo],
        all: &[SessionInfo],
        parents: &HashMap<u32, u32>,
        recovery: &mut Recovery,
    ) {
        self.sessions.retain(|live| own.iter().any(|s| s.instance_id == live.info.instance_id));
        let mut new_volume = None;
        let mut new_mute = None;
        for session in own {
            match self.sessions.iter_mut().find(|l| l.info.instance_id == session.instance_id) {
                Some(live) => {
                    if (live.info.volume - session.volume).abs() > SAME_VOLUME
                        && !is_attenuated(session.volume)
                    {
                        new_volume = Some(session.volume);
                        if live.held.is_some() {
                            self.released = true;
                            live.let_go(recovery);
                        }
                    }
                    if live.info.muted != session.muted {
                        new_mute = Some(session.muted);
                    }
                    live.info = session.clone();
                }
                None => {
                    if let Ok(control) = SessionVolume::open(&session.device_id, &session.instance_id) {
                        let opened_for = recovery
                            .entries()
                            .iter()
                            .filter(|e| e.exe == session.exe && e.device_id == session.device_id)
                            .find(|e| e.ducked_to.is_some() && is_ours(session.volume, e.volume, e.ducked_to))
                            .map(|e| e.volume);
                        self.sessions.push(Live { info: session.clone(), control, held: None, opened_for });
                    }
                }
            }
        }

        if !self.ours {
            if let Some(shown) = self.sessions.iter().find(|l| l.info.active).or(self.sessions.first()) {
                self.channel = Channel::new(shown.base(), shown.info.muted);
                // Effects need the sound itself, so the volume is ours too.
                self.ours = self.sound().audible() && !self.blocked && !is_attenuated(shown.base());
                self.set_effects(self.effects);
            }
            return;
        }
        if let Some(muted) = new_mute {
            self.channel.set_muted(muted);
        }
        for mut stream in std::mem::take(&mut self.streams) {
            match stream.supervise_sessions(all, parents, recovery) {
                Ok(Supervision::Running) => self.streams.push(stream),
                Ok(Supervision::SourceGone | Supervision::ChangedOutside) | Err(_) => {
                    let _ = stream.stop(recovery);
                }
            }
        }
        if let Some(volume) = new_volume {
            self.end_boost(volume, recovery);
            self.channel.set_volume(volume);
            // A program that keeps setting its own volume would otherwise be
            // captured anew all the time.
            self.retry_at = Some(Instant::now() + RETRY_AFTER);
        } else if self.streams.is_empty() && self.channel.boosted() {
            self.channel.set_boosted(false);
        }
    }

    fn state(&self) -> ProgramState {
        ProgramState {
            id: self.id.clone(),
            name: self.name.clone(),
            volume: self.channel.volume(),
            muted: self.channel.muted(),
            level: self.level(),
            active: self.sessions.iter().any(|s| s.info.active),
            problem: self.problem.clone(),
            effects: self.effects,
        }
    }
}

/// Programs on one output device.
struct DeviceMixer {
    id: String,
    programs: Vec<Program>,
    refreshed: Option<Instant>,
    /// The playing programs go left at the next refresh: on the first look and each time the window
    /// opens.
    resort: bool,
}

impl DeviceMixer {
    fn new(id: &str) -> Self {
        Self { id: id.to_owned(), programs: Vec::new(), refreshed: None, resort: true }
    }

    fn boosted(&self) -> bool {
        self.programs.iter().any(|p| !p.streams.is_empty())
    }

    fn ducked(&self) -> bool {
        self.programs.iter().flat_map(|p| &p.sessions).any(|live| live.held.is_some())
    }
}

struct Engine {
    recovery: Recovery,
    events: Box<dyn Fn(MixerEvent)>,
    chosen: Option<String>,
    boosts: BTreeMap<String, f32>,
    effects: BTreeMap<String, Effects>,
    boosts_changed: Option<Instant>,
    guarded: bool,
    watched: bool,
    /// When the window last changed something. Until a while after, the channels keep their places
    /// so the sliders don't jump away from the mouse.
    touched: Option<Instant>,
    ducking: Ducking,
    /// One for each voice program.
    duckers: BTreeMap<String, Ducker>,
    duck: Duck,
    listened: Instant,
    /// Whether the voice program made any sound the last time.
    voice: bool,
    devices: Vec<DeviceState>,
    devices_read: Option<Instant>,
    /// The shown device, others that still have boosts and, for ducking, all.
    mixers: Vec<DeviceMixer>,
    shown: Option<String>,
    parents: HashMap<u32, u32>,
    /// Exe and program of every process that has a session.
    owners: HashMap<u32, (PathBuf, String)>,
    names: HashMap<String, String>,
    sent: Option<MixerState>,
    metering: bool,
    metered: Instant,
    meters_sent: Vec<MeterState>,
}

impl Engine {
    fn new(
        recovery: Recovery,
        chosen: Option<String>,
        boosts: BTreeMap<String, f32>,
        effects: BTreeMap<String, Effects>,
        ducking: Ducking,
        events: Box<dyn Fn(MixerEvent)>,
    ) -> Self {
        Self {
            recovery,
            events,
            chosen,
            boosts,
            effects: effects.into_iter().map(|(id, e)| (id, e.sane())).collect(),
            boosts_changed: None,
            guarded: false,
            watched: false,
            touched: None,
            ducking: ducking.sane(),
            duckers: BTreeMap::new(),
            duck: Duck::NONE,
            listened: Instant::now(),
            voice: false,
            devices: Vec::new(),
            devices_read: None,
            mixers: Vec::new(),
            shown: None,
            parents: HashMap::new(),
            owners: HashMap::new(),
            names: HashMap::new(),
            sent: None,
            metering: false,
            metered: Instant::now(),
            meters_sent: Vec::new(),
        }
    }

    fn run(mut self, commands: &mpsc::Receiver<Command>) {
        // Volumes lost in a crash come back before anything else happens.
        let _ = self.recovery.restore_running();
        self.refresh();
        let mut refreshed = Instant::now();
        loop {
            let changing = self.mixers.iter().any(|m| m.boosted() || m.ducked());
            let every = if self.watched || changing { FAST } else { SLOW };
            let mut wait = every.saturating_sub(refreshed.elapsed());
            if let Some(listen) = self.listen_every() {
                wait = wait.min(listen.saturating_sub(self.listened.elapsed()));
            }
            if self.metering {
                wait = wait.min(METER_EVERY.saturating_sub(self.metered.elapsed()));
            }
            let first = match commands.recv_timeout(wait) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let mut refresh = false;
            let mut moved = HashSet::new();
            for command in first.into_iter().chain(commands.try_iter()) {
                if matches!(command, Command::Volume(..) | Command::Muted(..) | Command::Effects(..)) {
                    self.touched = Some(Instant::now());
                }
                match command {
                    Command::Volume(id, volume) => {
                        if let Some(program) = self.shown_program(&id) {
                            program.channel.set_volume(volume);
                            program.ours = true;
                            program.problem = None;
                            program.retry_at = None;
                            // Starting a boost needs the checks of a full refresh.
                            refresh |= program.channel.needs_boost() && !program.channel.boosted();
                            moved.insert(id);
                        }
                    }
                    Command::Muted(id, muted) => {
                        if let Some(program) = self.shown_program(&id) {
                            program.channel.set_muted(muted);
                            program.ours = true;
                            refresh |= program.channel.needs_boost() && !program.channel.boosted();
                            moved.insert(id);
                        }
                    }
                    Command::Effects(id, effects) => {
                        let effects = effects.sane();
                        self.effects.insert(id.clone(), effects);
                        if let Some(program) = self.shown_program(&id) {
                            program.set_effects(effects);
                            program.problem = None;
                            program.retry_at = None;
                            refresh |= program.sound().audible() && !program.channel.boosted();
                            moved.insert(id);
                        }
                    }
                    Command::Device(device) => {
                        self.chosen = device;
                        refresh = true;
                    }
                    Command::Watched(watched) => {
                        if watched && !self.watched {
                            self.mixers.iter_mut().for_each(|m| m.resort = true);
                        }
                        self.watched = watched;
                        refresh = true;
                    }
                    Command::Ducking(ducking) => {
                        self.ducking = ducking.sane();
                        refresh = true;
                    }
                    Command::Metering(on) => self.set_metering(on),
                    Command::Stop => return self.finish(),
                }
            }
            if refresh || refreshed.elapsed() >= every {
                self.refresh();
                refreshed = Instant::now();
            } else if !moved.is_empty() {
                // Between refreshes the slider must feel direct.
                self.apply_moved(&moved);
            }
            self.listen();
            if self.metering && self.metered.elapsed() >= METER_EVERY {
                self.meter();
            }
        }
        self.finish();
    }

    fn finish(mut self) {
        for program in self.mixers.iter_mut().flat_map(|m| &mut m.programs) {
            if !program.streams.is_empty() {
                program.end_boost(program.plain_volume(), &mut self.recovery);
            }
            for live in program.sessions.iter_mut().filter(|live| live.held.is_some()) {
                live.place(live.base(), Duck::NONE, &mut self.recovery);
            }
        }
        if self.boosts_changed.is_some() {
            (self.events)(MixerEvent::Boosts(self.boosts));
        }
        if self.guarded {
            (self.events)(MixerEvent::NeedsGuard(false));
        }
    }

    /// Whether anybody can be ducked by anybody.
    fn ducking_is_set_up(&self) -> bool {
        let has = |role| self.ducking.roles.values().any(|r| *r == role);
        self.ducking.on && has(Role::Voice) && has(Role::Quieter)
    }

    /// Whether a program with this role runs now.
    fn runs(&self, role: Role) -> bool {
        self.mixers.iter().flat_map(|m| &m.programs).any(|p| p.role == Some(role))
    }

    fn listen_every(&self) -> Option<Duration> {
        if self.duck.factor < 1.0 || self.voice {
            Some(LISTEN)
        } else if self.runs(Role::Voice) && self.runs(Role::Quieter) {
            Some(LISTEN_IDLE)
        } else {
            None
        }
    }

    /// Hears the voice programs and moves the volume of the quieter ones.
    fn listen(&mut self) {
        // A voice can play on several devices.
        let mut peaks: BTreeMap<&str, f32> = BTreeMap::new();
        for program in self.mixers.iter().flat_map(|m| &m.programs).filter(|p| p.role == Some(Role::Voice)) {
            let peak = peaks.entry(&program.id).or_default();
            *peak = peak.max(program.voice());
        }
        self.voice = peaks.values().any(|peak| *peak > 0.0);
        let passed = self.listened.elapsed();
        self.listened = Instant::now();
        // One loud reading after a long wait is not a long sound.
        let passed = if self.voice { passed.min(LISTEN * 2) } else { passed };
        for id in peaks.keys().filter(|id| !self.duckers.contains_key(**id)).copied().collect::<Vec<_>>() {
            self.duckers.insert(id.to_owned(), Ducker::default());
        }
        // The voice that asks for the most silence gets it. One that closed in
        // the middle of a word fades out like any other.
        let mut duck = Duck::NONE;
        for (id, ducker) in &mut self.duckers {
            let tuning = self.ducking.tuning(id);
            let peak = peaks.get(id.as_str()).copied().unwrap_or(0.0);
            duck.factor = duck.factor.min(ducker.tick(peak, passed, &self.ducking, &tuning));
            duck.depth = duck.depth.min(tuning.least());
        }
        // The file knows the volume as ours only down to here.
        duck.depth = duck.depth.min(duck.factor);
        let factor = duck.factor;
        if factor == self.duck.factor {
            self.duck = duck;
            return;
        }
        self.duck = duck;
        for mixer in &mut self.mixers {
            for program in mixer.programs.iter_mut().filter(|p| p.role == Some(Role::Quieter)) {
                program.set_duck(duck);
                program.apply(&mixer.id, &self.parents, &mut self.recovery);
            }
        }
        self.report();
    }

    fn set_metering(&mut self, on: bool) {
        if on == self.metering {
            return;
        }
        self.metering = on;
        self.metered = Instant::now();
        // The next time the meters start empty and are all sent.
        self.meters_sent.clear();
        for program in self.mixers.iter_mut().flat_map(|m| &mut m.programs) {
            program.meter = Ballistics::default();
        }
    }

    /// Reads the level meters of the shown programs and sends them if they moved.
    fn meter(&mut self) {
        let passed = self.metered.elapsed();
        self.metered = Instant::now();
        let shown = self.shown.as_ref();
        let meters: Vec<MeterState> = self
            .mixers
            .iter_mut()
            .filter(|m| Some(&m.id) == shown)
            .flat_map(|m| &mut m.programs)
            .map(|program| {
                let reading = program.read_meter(passed);
                MeterState { id: program.id.clone(), level: reading.level, peak: reading.peak }
            })
            .collect();
        let changed = meters.len() != self.meters_sent.len()
            || meters.iter().zip(&self.meters_sent).any(|(now, sent)| {
                now.id != sent.id || moved(now.level, sent.level) || moved(now.peak, sent.peak)
            });
        if changed {
            self.meters_sent = meters.clone();
            (self.events)(MixerEvent::Meters(meters));
        }
    }

    fn shown_program(&mut self, id: &str) -> Option<&mut Program> {
        let shown = self.shown.as_ref()?;
        let mixer = self.mixers.iter_mut().find(|m| m.id == *shown)?;
        mixer.programs.iter_mut().find(|p| p.id == id)
    }

    fn apply_moved(&mut self, moved: &HashSet<String>) {
        for mixer in self.mixers.iter_mut().filter(|m| Some(&m.id) == self.shown.as_ref()) {
            for program in mixer.programs.iter_mut().filter(|p| moved.contains(&p.id)) {
                program.apply(&mixer.id, &self.parents, &mut self.recovery);
            }
        }
        self.report();
    }

    fn refresh(&mut self) {
        if self.devices_read.is_none_or(|at| at.elapsed() >= DEVICES_EVERY) {
            self.devices_read = Some(Instant::now());
            self.devices = devices().unwrap_or_default();
        }
        // A chosen device that is unplugged comes back by itself later.
        self.shown = match &self.chosen {
            Some(id) if self.devices.iter().any(|d| d.id == *id) => Some(id.clone()),
            _ => default_device().ok(),
        };
        let mut wanted: Vec<String> = self.shown.iter().cloned().collect();
        // People listen to voices and music on different devices.
        if self.ducking_is_set_up() {
            wanted.extend(self.devices.iter().map(|d| d.id.clone()));
        }
        for id in &wanted {
            if !self.mixers.iter().any(|m| m.id == *id) {
                self.mixers.push(DeviceMixer::new(id));
            }
        }
        for mut mixer in std::mem::take(&mut self.mixers) {
            let in_use = self.shown.as_ref() == Some(&mixer.id) || mixer.boosted() || mixer.ducked();
            if !in_use && wanted.contains(&mixer.id) && mixer.refreshed.is_some_and(|at| at.elapsed() < SLOW)
            {
                self.mixers.push(mixer);
                continue;
            }
            mixer.refreshed = Some(Instant::now());
            if self.refresh_device(&mut mixer).is_err() {
                // The device is gone. Saved volumes wait in the recovery file.
                for program in &mut mixer.programs {
                    program.end_boost(program.plain_volume(), &mut self.recovery);
                }
                self.devices_read = None;
                continue;
            }
            if wanted.contains(&mixer.id) || mixer.boosted() || mixer.ducked() {
                self.mixers.push(mixer);
            }
        }
        self.report();
    }

    fn refresh_device(&mut self, mixer: &mut DeviceMixer) -> Result<(), AudioError> {
        let mut sessions = list_sessions(Some(&mixer.id))?;
        if sessions.iter().any(|s| !self.owners.contains_key(&s.pid)) {
            self.parents = parent_map()?;
        }

        // A program that closed while boosted or ducked may open almost silent (D-006).
        let boosted = mixer.programs.iter().flat_map(|p| &p.streams).flat_map(|s| s.sessions());
        let ducked = mixer.programs.iter().flat_map(|p| &p.sessions).filter(|live| live.held.is_some());
        let held: Vec<String> = boosted.chain(ducked.map(|live| &live.info.instance_id)).cloned().collect();
        let waiting = self.recovery.entries().len();
        self.recovery.restore_on(&mixer.id, &sessions, &held)?;
        if self.recovery.entries().len() != waiting {
            sessions = list_sessions(Some(&mixer.id))?;
        }

        let mut by_program: Vec<(String, Vec<SessionInfo>)> = Vec::new();
        for session in &sessions {
            let id = self.owner(session);
            match by_program.iter_mut().find(|(known, _)| *known == id) {
                Some((_, list)) => list.push(session.clone()),
                None => by_program.push((id, vec![session.clone()])),
            }
        }

        for program in &mut mixer.programs {
            if !by_program.iter().any(|(id, _)| *id == program.id) {
                program.end_boost(program.plain_volume(), &mut self.recovery);
            }
        }
        mixer.programs.retain(|p| by_program.iter().any(|(id, _)| *id == p.id));

        // Elsewhere the remembered boosts wait until the user looks there.
        let shown = self.shown.as_ref() == Some(&mixer.id);
        for (id, own) in &by_program {
            let saved = self.boosts.get(id).copied().filter(|_| shown);
            let index = match mixer.programs.iter().position(|p| p.id == *id) {
                Some(index) => index,
                None => {
                    let program = Program::new(id, self.name(id), saved);
                    mixer.programs.push(program);
                    mixer.programs.len() - 1
                }
            };
            let program = &mut mixer.programs[index];
            if let (false, Some(saved)) = (program.ours, saved) {
                program.channel = Channel::new(saved, program.channel.muted());
                program.ours = true;
            }
            program.role = self.ducking.role(id);
            program.strength = self.ducking.strength(id);
            program.lift_db = self.ducking.lift(id);
            program.set_duck(self.duck);
            if shown {
                program.effects = self.effects.get(id).copied().unwrap_or_default();
            }
            let other = (program.channel.volume() > 1.0 || program.sound().audible())
                .then(|| other_program(id, own, &by_program, &self.parents))
                .flatten();
            if program.blocked && other.is_none() {
                program.problem = None;
            }
            program.blocked = other.is_some();
            program.set_effects(program.effects);
            if let Some(other) = other {
                let other = self.name(other);
                let program = &mut mixer.programs[index];
                if !program.streams.is_empty() {
                    program.end_boost(program.plain_volume(), &mut self.recovery);
                }
                program.channel.set_volume(program.plain_volume());
                program.problem = Some(format!(
                    "cannot be boosted or changed while {other} plays: it was started from here"
                ));
            }
            let program = &mut mixer.programs[index];
            program.update(own, &sessions, &self.parents, &mut self.recovery);
            program.apply(&mixer.id, &self.parents, &mut self.recovery);
            program.listen_now();
            let volume = program.plain_volume();
            for stream in &mut program.streams {
                // If the file cannot be written, the next refresh tries again.
                let _ = stream.set_restore(volume, &mut self.recovery);
            }
        }
        let settled = self.touched.is_none_or(|at| at.elapsed() >= ORDER_AFTER_TOUCH);
        if std::mem::take(&mut mixer.resort) || settled {
            playing_first(&mut mixer.programs, Program::playing);
        }
        Ok(())
    }

    fn name(&mut self, id: &str) -> String {
        self.names.entry(id.to_owned()).or_insert_with(|| program_name(Path::new(id))).clone()
    }

    /// The program a session belongs to. WebView2 plays in a process of its
    /// own, so its sound is listed under the program that shows the page.
    fn owner(&mut self, session: &SessionInfo) -> String {
        if let Some((exe, owner)) = self.owners.get(&session.pid) {
            if *exe == session.exe {
                return owner.clone();
            }
        }
        let mut owner = session.exe.clone();
        if session.exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("msedgewebview2.exe")) {
            let mut pid = session.pid;
            for _ in 0..8 {
                let Some(&parent) = self.parents.get(&pid) else { break };
                pid = parent;
                match exe_path(pid) {
                    Ok(exe) if exe != session.exe => {
                        owner = exe;
                        break;
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
        let owner = owner.to_string_lossy().into_owned();
        self.owners.insert(session.pid, (session.exe.clone(), owner.clone()));
        owner
    }

    /// Tells the outside what changed.
    fn report(&mut self) {
        let mut boosts = self.boosts.clone();
        for program in self.mixers.iter().flat_map(|m| &m.programs).filter(|p| p.ours) {
            if program.channel.volume() > 1.0 {
                boosts.insert(program.id.clone(), program.channel.volume());
            } else {
                boosts.remove(&program.id);
            }
        }
        if boosts != self.boosts {
            self.boosts = boosts;
            self.boosts_changed = Some(Instant::now());
        }
        if self.boosts_changed.is_some_and(|at| at.elapsed() >= SAVE_AFTER) {
            self.boosts_changed = None;
            (self.events)(MixerEvent::Boosts(self.boosts.clone()));
        }

        // While somebody could start to talk the guard stays, or every sentence
        // would start a process.
        let guarded = self.mixers.iter().any(|m| m.boosted() || m.ducked())
            || (self.runs(Role::Voice) && self.runs(Role::Quieter));
        if guarded != self.guarded {
            self.guarded = guarded;
            (self.events)(MixerEvent::NeedsGuard(guarded));
        }

        let state = MixerState {
            devices: self.devices.clone(),
            chosen: self.chosen.clone(),
            device: self.shown.clone(),
            programs: self
                .mixers
                .iter()
                .filter(|m| Some(&m.id) == self.shown.as_ref())
                .flat_map(|m| m.programs.iter().map(Program::state))
                .collect(),
        };
        if self.sent.as_ref() != Some(&state) {
            self.sent = Some(state.clone());
            (self.events)(MixerEvent::State(state));
        }
    }
}

/// Whether a meter moved enough to send. An empty meter is always sent, or the
/// last small step down would leave it lit.
fn moved(now: f32, sent: f32) -> bool {
    (now - sent).abs() > SAME_METER || (now == 0.0) != (sent == 0.0)
}

/// Another program that plays from a process started by this one. Windows can
/// capture only whole process trees, so a boost would take it along.
fn other_program<'a>(
    id: &str,
    own: &[SessionInfo],
    by_program: &'a [(String, Vec<SessionInfo>)],
    parents: &HashMap<u32, u32>,
) -> Option<&'a str> {
    by_program
        .iter()
        .filter(|(other, _)| other != id)
        .find(|(_, list)| list.iter().any(|s| own.iter().any(|o| in_tree(s.pid, o.pid, parents))))
        .map(|(other, _)| other.as_str())
}

fn devices() -> Result<Vec<DeviceState>, AudioError> {
    let list = DeviceEnumerator::new()?.get_device_collection(Direction::Render)?;
    let mut found = Vec::new();
    for device in &list {
        let device = device?;
        found.push(DeviceState { id: device.get_id()?, name: device.get_friendlyname()? });
    }
    Ok(found)
}

fn default_device() -> Result<String, AudioError> {
    Ok(DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_id()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(pid: u32) -> SessionInfo {
        SessionInfo {
            pid,
            exe: PathBuf::new(),
            device_id: String::new(),
            instance_id: pid.to_string(),
            volume: 1.0,
            muted: false,
            active: true,
        }
    }

    #[test]
    fn a_program_follows_the_voices_by_its_strength() {
        let duck = Duck { factor: 0.25, depth: 0.0625 };
        assert_eq!(duck.by(1.0), duck);
        assert_eq!(duck.by(0.5), Duck { factor: 0.5, depth: 0.25 });
        assert_eq!(duck.by(0.0), Duck::NONE);
    }

    #[test]
    fn small_meter_steps_are_not_sent_but_silence_is() {
        assert!(!moved(0.500, 0.504));
        assert!(moved(0.500, 0.506));
        assert!(moved(0.0, 0.003));
        assert!(!moved(0.0, 0.0));
    }

    #[test]
    fn program_started_from_a_boosted_one_is_found() {
        let parents = HashMap::from([(20, 10), (21, 20)]);
        let programs = [("launcher".to_owned(), vec![session(10)]), ("game".to_owned(), vec![session(21)])];
        assert_eq!(other_program("launcher", &programs[0].1, &programs, &parents), Some("game"));
        assert_eq!(other_program("game", &programs[1].1, &programs, &parents), None);
    }
}
