use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;
use stentor_core::{Channel, Step, BOOST_SESSION_VOLUME};
use wasapi::{DeviceEnumerator, Direction};

use crate::recovery::is_attenuated;
use crate::sessions::exe_path;
use crate::{
    capture_roots, in_tree, list_sessions, parent_map, program_name, AudioError, BoostStream, Recovery,
    SessionInfo, SessionVolume, Supervision,
};

/// While someone looks at the mixer or a program is boosted.
const FAST: Duration = Duration::from_millis(100);
/// In the tray: only new sessions and lost volumes matter.
const SLOW: Duration = Duration::from_secs(1);
const DEVICES_EVERY: Duration = Duration::from_secs(2);
/// Pause after a boost that could not start.
const RETRY_AFTER: Duration = Duration::from_secs(3);
/// Saved volumes are reported once the slider rests.
const SAVE_AFTER: Duration = Duration::from_millis(500);
/// Smaller differences are rounding, not somebody else's change.
const SAME_VOLUME: f32 = 0.004;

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
    /// Whether it is playing right now.
    pub active: bool,
    /// Why it cannot go above 100 %, if it cannot.
    pub problem: Option<String>,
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
    /// The first boost started or the last one ended.
    Boosting(bool),
}

enum Command {
    Volume(String, f32),
    Muted(String, bool),
    Device(Option<String>),
    Watched(bool),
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
        events: impl Fn(MixerEvent) + Send + 'static,
    ) -> Result<Self, AudioError> {
        let recovery = Recovery::open(recovery_file)?;
        let (commands, received) = mpsc::channel();
        let thread = std::thread::Builder::new().name("stentor-mixer".into()).spawn(move || {
            if wasapi::initialize_mta().is_ok() {
                Engine::new(recovery, device, boosts, Box::new(events)).run(&received);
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

    /// `None` follows the Windows default.
    pub fn select_device(&self, device: Option<String>) {
        self.send(Command::Device(device));
    }

    /// Whether the mixer is on screen. Otherwise the engine looks less often.
    pub fn set_watched(&self, watched: bool) {
        self.send(Command::Watched(watched));
    }

    /// Ends all boosts and gives the volumes back.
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
}

impl Live {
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

struct Program {
    id: String,
    name: String,
    channel: Channel,
    /// Set here or restored from the settings. Until then the program is only
    /// shown and Windows decides.
    ours: bool,
    sessions: Vec<Live>,
    streams: Vec<BoostStream>,
    problem: Option<String>,
    retry_at: Option<Instant>,
}

impl Program {
    fn new(id: &str, name: String, saved: Option<f32>) -> Self {
        Self {
            id: id.to_owned(),
            name,
            channel: Channel::new(saved.unwrap_or(1.0), false),
            ours: saved.is_some(),
            sessions: Vec::new(),
            streams: Vec::new(),
            problem: None,
            retry_at: None,
        }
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
        if !self.ours {
            return;
        }
        let now = Instant::now();
        for live in &mut self.sessions {
            live.set_muted(self.channel.muted());
        }
        match self.channel.next(now) {
            Step::Sessions(volume) => self.set_sessions(volume),
            Step::StartBoost(_) if self.retry_at.is_some_and(|at| now < at) => self.set_sessions(1.0),
            Step::StartBoost(gain) => {
                self.start_streams(device, gain, parents, recovery);
                if self.streams.is_empty() {
                    self.retry_at = Some(now + RETRY_AFTER);
                    self.set_sessions(1.0);
                } else {
                    self.retry_at = None;
                    self.channel.set_boosted(true);
                }
            }
            Step::Gain(gain) => {
                for stream in &self.streams {
                    stream.set_gain(gain);
                }
                self.start_streams(device, gain, parents, recovery);
            }
            Step::StopBoost(volume) => {
                self.end_boost(volume, recovery);
                self.set_sessions(volume);
            }
        }
    }

    fn set_sessions(&mut self, volume: f32) {
        for live in &mut self.sessions {
            live.set_volume(volume);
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
            let _ = stream.stop_at(Some(1.0), recovery);
        }
        for root in roots {
            if self.streams.iter().any(|s| s.root_pid() == root) {
                continue;
            }
            // After a boost the program should be as loud as Windows allows,
            // not at the volume it had long ago.
            match BoostStream::start(device, root, gain, Some(1.0), recovery) {
                Ok(stream) => {
                    for live in &mut self.sessions {
                        if stream.sessions().contains(&live.info.instance_id) {
                            live.info.volume = BOOST_SESSION_VOLUME;
                        }
                    }
                    self.streams.push(stream);
                }
                Err(AudioError::Muted | AudioError::SessionNotFound(_)) => {}
                Err(e) => self.problem = Some(format!("Cannot boost: {e}")),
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
                    }
                    if live.info.muted != session.muted {
                        new_mute = Some(session.muted);
                    }
                    live.info = session.clone();
                }
                None => {
                    if let Ok(control) = SessionVolume::open(&session.device_id, &session.instance_id) {
                        self.sessions.push(Live { info: session.clone(), control });
                    }
                }
            }
        }

        if !self.ours {
            if let Some(shown) = own.iter().find(|s| s.active).or(own.first()) {
                self.channel = Channel::new(shown.volume, shown.muted);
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
            active: self.sessions.iter().any(|s| s.info.active),
            problem: self.problem.clone(),
        }
    }
}

/// Programs on one output device.
struct DeviceMixer {
    id: String,
    programs: Vec<Program>,
}

struct Engine {
    recovery: Recovery,
    events: Box<dyn Fn(MixerEvent)>,
    chosen: Option<String>,
    boosts: BTreeMap<String, f32>,
    boosts_changed: Option<Instant>,
    boosting: bool,
    watched: bool,
    devices: Vec<DeviceState>,
    devices_read: Option<Instant>,
    /// The shown device and others that still have boosts.
    mixers: Vec<DeviceMixer>,
    shown: Option<String>,
    parents: HashMap<u32, u32>,
    /// Exe and program of every process that has a session.
    owners: HashMap<u32, (PathBuf, String)>,
    names: HashMap<String, String>,
    sent: Option<MixerState>,
}

impl Engine {
    fn new(
        recovery: Recovery,
        chosen: Option<String>,
        boosts: BTreeMap<String, f32>,
        events: Box<dyn Fn(MixerEvent)>,
    ) -> Self {
        Self {
            recovery,
            events,
            chosen,
            boosts,
            boosts_changed: None,
            boosting: false,
            watched: false,
            devices: Vec::new(),
            devices_read: None,
            mixers: Vec::new(),
            shown: None,
            parents: HashMap::new(),
            owners: HashMap::new(),
            names: HashMap::new(),
            sent: None,
        }
    }

    fn run(mut self, commands: &mpsc::Receiver<Command>) {
        // Volumes lost in a crash come back before anything else happens.
        let _ = self.recovery.restore_running();
        self.refresh();
        let mut refreshed = Instant::now();
        loop {
            let every = if self.watched || self.boosting { FAST } else { SLOW };
            let first = match commands.recv_timeout(every.saturating_sub(refreshed.elapsed())) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let mut refresh = first.is_none();
            let mut moved = HashSet::new();
            for command in first.into_iter().chain(commands.try_iter()) {
                match command {
                    Command::Volume(id, volume) => {
                        if let Some(program) = self.shown_program(&id) {
                            program.channel.set_volume(volume);
                            program.ours = true;
                            program.problem = None;
                            program.retry_at = None;
                            // Starting a boost needs the checks of a full refresh.
                            refresh |= program.channel.volume() > 1.0 && !program.channel.boosted();
                            moved.insert(id);
                        }
                    }
                    Command::Muted(id, muted) => {
                        if let Some(program) = self.shown_program(&id) {
                            program.channel.set_muted(muted);
                            program.ours = true;
                            refresh |= program.channel.volume() > 1.0 && !program.channel.boosted();
                            moved.insert(id);
                        }
                    }
                    Command::Device(device) => {
                        self.chosen = device;
                        refresh = true;
                    }
                    Command::Watched(watched) => {
                        self.watched = watched;
                        refresh = true;
                    }
                    Command::Stop => return self.finish(),
                }
            }
            if refresh || refreshed.elapsed() >= every {
                self.refresh();
                refreshed = Instant::now();
            } else {
                // Between refreshes the slider must feel direct.
                self.apply_moved(&moved);
            }
        }
        self.finish();
    }

    fn finish(mut self) {
        for program in self.mixers.iter_mut().flat_map(|m| &mut m.programs) {
            if !program.streams.is_empty() {
                program.end_boost(program.channel.volume().min(1.0), &mut self.recovery);
            }
        }
        if self.boosts_changed.is_some() {
            (self.events)(MixerEvent::Boosts(self.boosts));
        }
        if self.boosting {
            (self.events)(MixerEvent::Boosting(false));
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
        if let Some(shown) = &self.shown {
            if !self.mixers.iter().any(|m| m.id == *shown) {
                self.mixers.push(DeviceMixer { id: shown.clone(), programs: Vec::new() });
            }
        }
        for mut mixer in std::mem::take(&mut self.mixers) {
            if self.refresh_device(&mut mixer).is_err() {
                // The device is gone. Saved volumes wait in the recovery file.
                for program in &mut mixer.programs {
                    program.end_boost(1.0, &mut self.recovery);
                }
                self.devices_read = None;
                continue;
            }
            let boosted = mixer.programs.iter().any(|p| !p.streams.is_empty());
            if boosted || self.shown.as_ref() == Some(&mixer.id) {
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

        // A program that closed while boosted may open almost silent (D-006).
        let boosted: Vec<String> =
            mixer.programs.iter().flat_map(|p| &p.streams).flat_map(|s| s.sessions()).cloned().collect();
        let waiting = self.recovery.entries().len();
        self.recovery.restore_on(&mixer.id, &sessions, &boosted)?;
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
        if mixer.programs.is_empty() {
            // On the first look the playing programs go first. Later the order
            // never changes, or sliders would jump away from the mouse.
            by_program.sort_by_key(|(_, list)| !list.iter().any(|s| s.active));
        }

        for program in &mut mixer.programs {
            if !by_program.iter().any(|(id, _)| *id == program.id) {
                program.end_boost(1.0, &mut self.recovery);
            }
        }
        mixer.programs.retain(|p| by_program.iter().any(|(id, _)| *id == p.id));

        for (id, own) in &by_program {
            let index = match mixer.programs.iter().position(|p| p.id == *id) {
                Some(index) => index,
                None => {
                    let program = Program::new(id, self.name(id), self.boosts.get(id).copied());
                    mixer.programs.push(program);
                    mixer.programs.len() - 1
                }
            };
            let program = &mut mixer.programs[index];
            if program.channel.volume() > 1.0 {
                if let Some(other) = other_program(id, own, &by_program, &self.parents) {
                    let other = self.name(other);
                    program.end_boost(1.0, &mut self.recovery);
                    program.channel.set_volume(1.0);
                    program.problem =
                        Some(format!("Cannot boost while {other} plays: it was started from here"));
                }
            }
            program.update(own, &sessions, &self.parents, &mut self.recovery);
            program.apply(&mixer.id, &self.parents, &mut self.recovery);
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

        let boosting = self.mixers.iter().flat_map(|m| &m.programs).any(|p| !p.streams.is_empty());
        if boosting != self.boosting {
            self.boosting = boosting;
            (self.events)(MixerEvent::Boosting(boosting));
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
    fn program_started_from_a_boosted_one_is_found() {
        let parents = HashMap::from([(20, 10), (21, 20)]);
        let programs = [("launcher".to_owned(), vec![session(10)]), ("game".to_owned(), vec![session(21)])];
        assert_eq!(other_program("launcher", &programs[0].1, &programs, &parents), Some("game"));
        assert_eq!(other_program("game", &programs[1].1, &programs, &parents), None);
    }
}
