use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// This much sound above the threshold is speech. Notification sounds are
/// mostly shorter.
const SPEECH: f32 = 0.4;
/// Speech is over after this much silence. Pauses between words are shorter.
const PAUSE: f32 = 1.0;

/// What a program does while somebody talks. Other programs do nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Its sound is the talking.
    Voice,
    /// It gets quieter.
    Quieter,
}

/// Settings of the automatic ducking (R7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ducking {
    pub on: bool,
    pub roles: BTreeMap<String, Role>,
    /// Quieter sound is no speech. In dBFS.
    pub threshold_db: f32,
    /// What is left of the volume while somebody talks, 0.05..=1.
    pub depth: f32,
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
        self.down_ms = self.down_ms.clamp(50, 2000);
        self.back_ms = self.back_ms.clamp(100, 5000);
        self
    }

    /// The role that counts now.
    pub fn role(&self, program: &str) -> Option<Role> {
        self.roles.get(program).copied().filter(|_| self.on)
    }
}

/// Hears speech and decides how quiet the other programs are right now.
#[derive(Debug, Default)]
pub struct Ducker {
    /// Seconds of sound gathered; silence takes them away again.
    heard: f32,
    /// Seconds of silence since the last sound.
    quiet: f32,
    talking: bool,
    /// 0 is the full volume, 1 is ducked all the way.
    progress: f32,
}

impl Ducker {
    /// `peak` is the loudest voice sample now, `passed` the time since the last
    /// call. Returns the factor for the volume of the quieter programs.
    pub fn tick(&mut self, peak: f32, passed: Duration, settings: &Ducking) -> f32 {
        let passed = passed.as_secs_f32();
        if settings.on && peak >= 10f32.powf(settings.threshold_db / 20.0) {
            self.heard = (self.heard + passed).min(SPEECH);
            self.quiet = 0.0;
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
        // Equal steps in decibels sound even.
        settings.depth.powf(self.progress)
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
    }

    impl Room {
        fn new() -> Self {
            Self { ducker: Ducker::default(), settings: Ducking::default() }
        }

        /// Factors during `ms` of sound with this peak.
        fn hear(&mut self, peak: f32, ms: u32) -> Vec<f32> {
            (0..ms / 20).map(|_| self.ducker.tick(peak, TICK, &self.settings)).collect()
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
}
