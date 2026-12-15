use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::lift::MAX_LIFT_DB;

/// This much sound above the threshold is speech. Notification sounds are
/// mostly shorter.
const SPEECH: f32 = 0.4;
/// Speech is over after this much silence. Pauses between words are shorter.
const PAUSE: f32 = 1.0;
/// A voice with peaks up to here counts as quiet, in dBFS...
const QUIET_DB: f32 = -30.0;
/// ...and from here on as loud. In between it is partly both.
const LOUD_DB: f32 = -18.0;
/// How fast the loudness of a voice is followed, in seconds. Down slowly: the
/// quiet syllables of a loud voice are no quiet voice.
const LOUDER: f32 = 0.1;
const QUIETER: f32 = 1.5;
/// What is always left of a volume, so that it can be told from a muted one.
const LEAST: f32 = 0.05;

/// What a program does while somebody talks. Other programs do nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Its sound is the talking.
    Voice,
    /// It gets quieter.
    Quieter,
}

/// Settings of one voice program.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VoiceTuning {
    /// How much a quiet voice lowers the others: 0 not at all, 1 all the way.
    pub quiet: f32,
    /// The same for a loud voice.
    pub loud: f32,
    /// How much louder the quiet parts of the voice itself get.
    pub lift_db: f32,
}

impl VoiceTuning {
    /// What is left of the other programs with a voice this loud.
    fn left(&self, level_db: f32) -> f32 {
        let part = ((level_db - QUIET_DB) / (LOUD_DB - QUIET_DB)).clamp(0.0, 1.0);
        (1.0 - (self.quiet + (self.loud - self.quiet) * part)).max(LEAST)
    }

    /// The least that this voice ever leaves.
    pub fn least(&self) -> f32 {
        (1.0 - self.quiet.max(self.loud)).max(LEAST)
    }
}

/// Settings of the automatic ducking (R7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ducking {
    pub on: bool,
    pub roles: BTreeMap<String, Role>,
    /// Quieter sound is no speech. In dBFS.
    pub threshold_db: f32,
    /// What was left of the volume while every program had the same setting,
    /// 0.05..=1. Voices without their own settings begin with it.
    pub depth: f32,
    pub voices: BTreeMap<String, VoiceTuning>,
    /// How much a quieter program follows the voices: 0 not at all, 1 fully.
    pub strengths: BTreeMap<String, f32>,
    /// Time to get quieter.
    pub down_ms: u32,
    /// Time to come back.
    pub back_ms: u32,
}

impl Default for Ducking {
    fn default() -> Self {
        Self {
            on: true,
            roles: BTreeMap::new(),
            threshold_db: -40.0,
            depth: 0.3,
            voices: BTreeMap::new(),
            strengths: BTreeMap::new(),
            down_ms: 200,
            back_ms: 1000,
        }
    }
}

impl Ducking {
    /// Brings values from a hand-edited file or the window into range.
    pub fn sane(mut self) -> Self {
        let standard = Self::default();
        if self.threshold_db.is_nan() {
            self.threshold_db = standard.threshold_db;
        }
        if self.depth.is_nan() {
            self.depth = standard.depth;
        }
        self.threshold_db = self.threshold_db.clamp(-60.0, -10.0);
        self.depth = self.depth.clamp(0.05, 1.0);
        for (id, role) in &self.roles {
            match role {
                Role::Voice => drop(self.voices.entry(id.clone()).or_insert(Self::first_tuning(self.depth))),
                Role::Quieter => drop(self.strengths.entry(id.clone()).or_insert(1.0)),
            }
        }
        let first = Self::first_tuning(self.depth);
        for voice in self.voices.values_mut() {
            voice.quiet = within(voice.quiet, 1.0, first.quiet);
            voice.loud = within(voice.loud, 1.0, first.loud);
            voice.lift_db = within(voice.lift_db, MAX_LIFT_DB, first.lift_db);
        }
        for strength in self.strengths.values_mut() {
            *strength = within(*strength, 1.0, 1.0);
        }
        self.down_ms = self.down_ms.clamp(50, 2000);
        self.back_ms = self.back_ms.clamp(100, 5000);
        self
    }

    fn first_tuning(depth: f32) -> VoiceTuning {
        let strength = ((1.0 - depth) * 100.0).round() / 100.0;
        VoiceTuning { quiet: strength, loud: strength, lift_db: 0.0 }
    }

    pub fn tuning(&self, program: &str) -> VoiceTuning {
        self.voices.get(program).copied().unwrap_or(Self::first_tuning(self.depth))
    }

    /// How much louder the quiet parts of this program get. Only voices are lifted.
    pub fn lift(&self, program: &str) -> f32 {
        match self.role(program) {
            Some(Role::Voice) => self.tuning(program).lift_db,
            _ => 0.0,
        }
    }

    pub fn strength(&self, program: &str) -> f32 {
        self.strengths.get(program).copied().unwrap_or(1.0)
    }

    /// The role that counts now.
    pub fn role(&self, program: &str) -> Option<Role> {
        self.roles.get(program).copied().filter(|_| self.on)
    }
}

fn within(value: f32, most: f32, otherwise: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, most)
    } else {
        otherwise
    }
}

/// Hears one voice program and decides how quiet the others are right now.
#[derive(Debug)]
pub struct Ducker {
    /// Seconds of sound gathered; silence takes them away again.
    heard: f32,
    /// Seconds of silence since the last sound.
    quiet: f32,
    talking: bool,
    /// Loudness of the voice in dBFS, or `None` before its first sound.
    level_db: Option<f32>,
    /// What is left of the others while this voice talks.
    left: f32,
    /// 0 is the full volume, 1 is ducked all the way.
    progress: f32,
}

impl Default for Ducker {
    fn default() -> Self {
        Self { heard: 0.0, quiet: 0.0, talking: false, level_db: None, left: 1.0, progress: 0.0 }
    }
}

impl Ducker {
    /// `peak` is the loudest voice sample now, `passed` the time since the last
    /// call. Returns the factor for the volume of the quieter programs.
    pub fn tick(&mut self, peak: f32, passed: Duration, settings: &Ducking, voice: &VoiceTuning) -> f32 {
        let passed = passed.as_secs_f32();
        if settings.on && peak >= 10f32.powf(settings.threshold_db / 20.0) {
            self.heard = (self.heard + passed).min(SPEECH);
            self.quiet = 0.0;
            self.follow(20.0 * peak.log10(), passed);
        } else {
            self.heard = (self.heard - passed).max(0.0);
            self.quiet += passed;
        }
        if self.talking {
            self.talking = self.quiet < PAUSE && settings.on;
        } else {
            // A little less, because sums of short times are not exact.
            self.talking = self.heard > SPEECH - 0.001;
        }

        let (time, direction) = if self.talking { (settings.down_ms, 1.0) } else { (settings.back_ms, -1.0) };
        let step = passed * 1000.0 / time.max(1) as f32;
        self.progress = (self.progress + direction * step).clamp(0.0, 1.0);
        if !self.talking && self.heard == 0.0 {
            // The next voice may be another one.
            self.level_db = None;
        }
        let wanted = self.level_db.map_or(self.left, |db| voice.left(db));
        if self.progress == 0.0 {
            // Nothing is ducked yet, so nothing can jump.
            self.left = wanted;
        } else if self.talking {
            let time = if wanted < self.left { settings.down_ms } else { settings.back_ms };
            let most = -LEAST.ln() * passed * 1000.0 / time.max(1) as f32;
            self.left *= (wanted / self.left).ln().clamp(-most, most).exp();
        }
        // Equal steps in decibels sound even.
        self.left.powf(self.progress)
    }

    fn follow(&mut self, db: f32, passed: f32) {
        self.level_db = Some(match self.level_db {
            None => db,
            Some(level) => {
                let time = if db > level { LOUDER } else { QUIETER };
                level + (db - level) * (1.0 - (-passed / time).exp())
            }
        });
    }

    pub fn is_talking(&self) -> bool {
        self.talking
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(20);

    struct Room {
        ducker: Ducker,
        settings: Ducking,
        tuning: VoiceTuning,
    }

    impl Room {
        fn new() -> Self {
            Self {
                ducker: Ducker::default(),
                settings: Ducking::default(),
                tuning: VoiceTuning { quiet: 0.7, loud: 0.7, lift_db: 0.0 },
            }
        }

        /// Factors during `ms` of sound with this peak.
        fn hear(&mut self, peak: f32, ms: u32) -> Vec<f32> {
            (0..ms / 20).map(|_| self.ducker.tick(peak, TICK, &self.settings, &self.tuning)).collect()
        }
    }

    #[test]
    fn speech_ducks_smoothly_and_comes_back_exactly() {
        let mut room = Room::new();
        let down = room.hear(0.2, 1000);
        assert!((down.last().unwrap() - 0.3).abs() < 1e-5);
        assert!(down.windows(2).all(|w| w[1] <= w[0] && w[1] / w[0] > 0.85), "{down:?}");
        let still = room.hear(0.0, 900);
        assert!(still.iter().all(|f| (f - 0.3).abs() < 1e-5));
        let back = room.hear(0.0, 1300);
        assert!(back.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(*back.last().unwrap(), 1.0);
    }

    #[test]
    fn short_sounds_are_ignored() {
        let mut room = Room::new();
        for _ in 0..5 {
            assert!(room.hear(0.8, 360).iter().all(|f| *f == 1.0));
            assert!(room.hear(0.0, 600).iter().all(|f| *f == 1.0));
        }
    }

    #[test]
    fn words_with_gaps_are_speech_and_do_not_pump() {
        let mut room = Room::new();
        for _ in 0..4 {
            room.hear(0.1, 260);
            room.hear(0.0, 120);
        }
        room.hear(0.1, 400);
        assert!(room.ducker.is_talking());
        for _ in 0..6 {
            assert!(room.hear(0.0, 700).iter().all(|f| (f - 0.3).abs() < 1e-5));
            assert!(room.hear(0.1, 100).iter().all(|f| (f - 0.3).abs() < 1e-5));
        }
    }

    #[test]
    fn noise_below_the_threshold_is_no_speech() {
        assert!(Room::new().hear(0.009, 3000).iter().all(|f| *f == 1.0));
    }

    #[test]
    fn turning_it_off_brings_the_volume_back() {
        let mut room = Room::new();
        room.hear(0.2, 1000);
        room.settings.on = false;
        assert_eq!(*room.hear(0.2, 1100).last().unwrap(), 1.0);
    }

    #[test]
    fn odd_values_are_brought_into_range() {
        let odd =
            Ducking { threshold_db: f32::NAN, depth: -1.0, down_ms: 0, back_ms: 0, ..Ducking::default() };
        let sane = odd.sane();
        assert_eq!((sane.threshold_db, sane.depth, sane.down_ms, sane.back_ms), (-40.0, 0.05, 50, 100));
    }

    /// -34 dBFS and -6 dBFS.
    const QUIET: f32 = 0.02;
    const LOUD: f32 = 0.5;

    #[test]
    fn only_a_quiet_voice_lowers_the_others() {
        let mut room = Room::new();
        room.tuning.loud = 0.0;
        assert!((room.hear(QUIET, 1500).last().unwrap() - 0.3).abs() < 0.01);
        let mut room = Room { tuning: room.tuning, ..Room::new() };
        assert!(room.hear(LOUD, 1500).iter().all(|f| *f == 1.0));
    }

    #[test]
    fn only_a_loud_voice_lowers_the_others() {
        let mut room = Room::new();
        room.tuning.quiet = 0.0;
        assert!((room.hear(LOUD, 1500).last().unwrap() - 0.3).abs() < 0.01);
        let mut room = Room { tuning: room.tuning, ..Room::new() };
        assert!(room.hear(QUIET, 1500).iter().all(|f| *f == 1.0));
    }

    #[test]
    fn a_voice_that_gets_louder_moves_the_others_smoothly() {
        let mut room = Room::new();
        room.tuning.quiet = 0.2;
        let mut heard = room.hear(QUIET, 1500);
        assert!((heard.last().unwrap() - 0.8).abs() < 0.01);
        heard.extend(room.hear(LOUD, 2000));
        assert!((heard.last().unwrap() - 0.3).abs() < 0.01);
        heard.extend(room.hear(QUIET, 8000));
        assert!((heard.last().unwrap() - 0.8).abs() < 0.02, "{:?}", heard.last());
        assert!(heard.windows(2).all(|w| (0.7..1.1).contains(&(w[1] / w[0]))));
    }

    #[test]
    fn syllables_of_one_voice_do_not_pump() {
        let mut room = Room::new();
        room.tuning.quiet = 0.0;
        room.hear(LOUD, 1500);
        for _ in 0..10 {
            let heard = [room.hear(0.05, 140), room.hear(0.0, 100), room.hear(LOUD, 100)].concat();
            assert!(heard.iter().all(|f| *f < 0.4), "{heard:?}");
        }
    }

    #[test]
    fn programs_start_with_the_old_common_depth() {
        let old: Ducking =
            serde_json::from_str(r#"{ "depth": 0.4, "roles": { "discord": "voice", "music": "quieter" } }"#)
                .unwrap();
        let now = old.sane();
        assert_eq!(now.voices["discord"], VoiceTuning { quiet: 0.6, loud: 0.6, lift_db: 0.0 });
        assert_eq!(now.strengths["music"], 1.0);
    }

    #[test]
    fn tuning_counts_only_in_its_role() {
        let mut settings = Ducking::default();
        settings.voices.insert("a".into(), VoiceTuning { quiet: 0.1, loud: 0.2, lift_db: 9.0 });
        assert_eq!(settings.lift("a"), 0.0);
        settings.roles.insert("a".into(), Role::Voice);
        assert_eq!(settings.lift("a"), 9.0);
        settings.on = false;
        assert_eq!(settings.lift("a"), 0.0);
    }

    #[test]
    fn odd_tuning_is_brought_into_range() {
        let mut odd = Ducking::default();
        odd.voices.insert("a".into(), VoiceTuning { quiet: f32::NAN, loud: 3.0, lift_db: -5.0 });
        odd.strengths.insert("b".into(), f32::INFINITY);
        let sane = odd.sane();
        assert_eq!(sane.voices["a"], VoiceTuning { quiet: 0.7, loud: 1.0, lift_db: 0.0 });
        assert_eq!(sane.strengths["b"], 1.0);
    }
}
