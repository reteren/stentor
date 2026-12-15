use std::time::{Duration, Instant};

use crate::{BOOST_SESSION_VOLUME, MAX_VOLUME};

/// How long the boost outlives the volume that needed it. Without the delay a
/// slider near 100 % would switch the boost on and off all the time.
const BOOST_LINGER: Duration = Duration::from_secs(1);

/// What the engine has to do for one program now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Not boosted: set the Windows sessions to this volume. Above 1 only while
    /// ducked, as the volume to duck from.
    Sessions(f32),
    /// Start the boost with this gain.
    StartBoost(f32),
    /// Boosted: use this gain.
    Gain(f32),
    /// End the boost and leave the sessions at this volume.
    StopBoost(f32),
}

/// One program on the mixer: its slider and the way to its volume.
#[derive(Debug, Clone)]
pub struct Channel {
    volume: f32,
    muted: bool,
    boosted: bool,
    /// Equalizer, balance or pitch change the sound, which takes the same way
    /// as a boost at any volume.
    effects: bool,
    /// When the volume first fell to 100 % or less during the boost.
    low_since: Option<Instant>,
}

impl Channel {
    pub fn new(volume: f32, muted: bool) -> Self {
        Self { volume, muted, boosted: false, effects: false, low_since: None }
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn boosted(&self) -> bool {
        self.boosted
    }

    /// The slider moved. Out of range is clamped, NaN is ignored.
    pub fn set_volume(&mut self, volume: f32) {
        if !volume.is_nan() {
            self.volume = volume.clamp(0.0, MAX_VOLUME);
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    pub fn set_effects(&mut self, effects: bool) {
        self.effects = effects;
    }

    /// Whether Windows alone cannot do what is asked.
    pub fn needs_boost(&self) -> bool {
        self.volume > 1.0 || self.effects
    }

    /// The engine reports whether the boost runs.
    pub fn set_boosted(&mut self, boosted: bool) {
        self.boosted = boosted;
        self.low_since = None;
    }

    /// While `ducked`, boosts neither start nor end: the ducked volume is mostly
    /// within reach of Windows, and a switch would be heard in the quiet.
    pub fn next(&mut self, now: Instant, ducked: bool) -> Step {
        if !self.boosted {
            if ducked {
                return Step::Sessions(self.volume);
            }
            // Nothing to capture from a muted program.
            return if self.needs_boost() && !self.muted {
                Step::StartBoost(self.volume / BOOST_SESSION_VOLUME)
            } else {
                Step::Sessions(self.volume.min(1.0))
            };
        }
        if self.needs_boost() {
            self.low_since = None;
        } else if now.duration_since(*self.low_since.get_or_insert(now)) >= BOOST_LINGER && !ducked {
            return Step::StopBoost(self.volume);
        }
        Step::Gain(self.volume / BOOST_SESSION_VOLUME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Instant {
        use std::sync::OnceLock;
        static START: OnceLock<Instant> = OnceLock::new();
        *START.get_or_init(Instant::now) + Duration::from_millis(ms)
    }

    fn boosted(volume: f32) -> Channel {
        let mut channel = Channel::new(volume, false);
        channel.set_boosted(true);
        channel
    }

    #[test]
    fn up_to_100_percent_windows_is_enough() {
        assert_eq!(Channel::new(0.4, false).next(at(0), false), Step::Sessions(0.4));
        assert_eq!(Channel::new(1.0, true).next(at(0), false), Step::Sessions(1.0));
    }

    #[test]
    fn above_100_percent_starts_the_boost() {
        assert_eq!(Channel::new(1.5, false).next(at(0), false), Step::StartBoost(1.5 / BOOST_SESSION_VOLUME));
    }

    #[test]
    fn muted_program_waits_at_100_percent() {
        assert_eq!(Channel::new(1.5, true).next(at(0), false), Step::Sessions(1.0));
    }

    #[test]
    fn mute_does_not_end_a_running_boost() {
        let mut channel = boosted(1.5);
        channel.set_muted(true);
        assert_eq!(channel.next(at(0), false), Step::Gain(1.5 / BOOST_SESSION_VOLUME));
    }

    #[test]
    fn boost_ends_after_a_second_below_100_percent() {
        let mut channel = boosted(1.5);
        channel.set_volume(0.8);
        assert_eq!(channel.next(at(0), false), Step::Gain(0.8 / BOOST_SESSION_VOLUME));
        assert_eq!(channel.next(at(999), false), Step::Gain(0.8 / BOOST_SESSION_VOLUME));
        assert_eq!(channel.next(at(1000), false), Step::StopBoost(0.8));
    }

    #[test]
    fn crossing_100_percent_again_keeps_the_boost() {
        let mut channel = boosted(0.8);
        channel.next(at(0), false);
        channel.set_volume(1.2);
        channel.next(at(900), false);
        channel.set_volume(0.9);
        assert_eq!(channel.next(at(1100), false), Step::Gain(0.9 / BOOST_SESSION_VOLUME));
    }

    #[test]
    fn boost_neither_starts_nor_ends_while_ducked() {
        assert_eq!(Channel::new(1.5, false).next(at(0), true), Step::Sessions(1.5));
        let mut channel = boosted(0.8);
        channel.next(at(0), true);
        assert_eq!(channel.next(at(5000), true), Step::Gain(0.8 / BOOST_SESSION_VOLUME));
        assert_eq!(channel.next(at(5000), false), Step::StopBoost(0.8));
    }

    #[test]
    fn effects_need_the_boost_at_any_volume() {
        let mut channel = Channel::new(0.4, false);
        channel.set_effects(true);
        assert_eq!(channel.next(at(0), false), Step::StartBoost(0.4 / BOOST_SESSION_VOLUME));
        channel.set_boosted(true);
        channel.next(at(0), false);
        assert_eq!(channel.next(at(5000), false), Step::Gain(0.4 / BOOST_SESSION_VOLUME));
        channel.set_effects(false);
        channel.next(at(6000), false);
        assert_eq!(channel.next(at(7000), false), Step::StopBoost(0.4));
    }

    #[test]
    fn slider_input_is_clamped() {
        let mut channel = Channel::new(0.5, false);
        channel.set_volume(f32::NAN);
        assert_eq!(channel.volume(), 0.5);
        channel.set_volume(7.0);
        assert_eq!(channel.volume(), 2.0);
        channel.set_volume(-1.0);
        assert_eq!(channel.volume(), 0.0);
    }
}
