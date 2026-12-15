//! Makes the quiet parts of a voice louder and leaves the loud ones alone.

/// Sound this loud is left alone, and lifted sound goes no higher. In dBFS.
const LOUD_DB: f32 = -12.0;
/// Below this it fades into background noise, which is lifted less and less...
const NOISE_DB: f32 = -50.0;
/// ...and from here on not at all.
const SILENCE_DB: f32 = -60.0;
pub const MAX_LIFT_DB: f32 = 18.0;
/// The level falls this fast, so that the gain does not follow single waves.
const RELEASE_DB_PER_SECOND: f32 = 60.0;
/// The gain is worked out once per this many frames.
const STEP: usize = 32;

/// Changes interleaved stereo in place. Never allocates.
pub struct QuietLift {
    /// Amplitude that counts as 0 dBFS.
    full: f32,
    /// Seconds of one step.
    step: f32,
    level_db: f32,
    gain_db: f32,
}

impl QuietLift {
    pub fn new(rate: u32, full: f32) -> Self {
        Self { full, step: STEP as f32 / rate as f32, level_db: SILENCE_DB, gain_db: 0.0 }
    }

    /// Quiet sound gets up to `lift_db` louder.
    pub fn process(&mut self, samples: &mut [f32], lift_db: f32) {
        if lift_db == 0.0 && self.gain_db == 0.0 {
            return;
        }
        for part in samples.chunks_mut(STEP * 2) {
            let peak = part.iter().fold(0.0f32, |most, s| most.max(s.abs())) / self.full;
            let falling = self.level_db - RELEASE_DB_PER_SECOND * self.step;
            self.level_db = (20.0 * peak.max(1e-6).log10()).max(falling).max(SILENCE_DB);

            let target = wanted(self.level_db, lift_db);
            let before = self.gain_db;
            // Down in about 2 ms, before a shout hurts; up in about 60 ms.
            let time = if target < before { 0.002 } else { 0.06 };
            self.gain_db += (target - before) * (1.0 - (-self.step / time).exp());
            if (self.gain_db - target).abs() < 0.01 {
                self.gain_db = target;
            }

            let (from, to) = (amplitude(before), amplitude(self.gain_db));
            let frames = (part.len() / 2).max(1) as f32;
            for (n, frame) in part.chunks_mut(2).enumerate() {
                let gain = from + (to - from) * (n + 1) as f32 / frames;
                frame.iter_mut().for_each(|sample| *sample *= gain);
            }
        }
    }
}

fn wanted(level_db: f32, lift_db: f32) -> f32 {
    let room = (LOUD_DB - level_db).max(0.0);
    let voice = ((level_db - SILENCE_DB) / (NOISE_DB - SILENCE_DB)).clamp(0.0, 1.0);
    lift_db.min(room) * voice
}

fn amplitude(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    const FULL: f32 = 0.001;

    fn amp(db: f32) -> f32 {
        10f32.powf(db / 20.0)
    }

    /// Peak of a second of tone in dB, measured over its second half.
    fn after(lift: &mut QuietLift, level_db: f32, by: f32) -> f32 {
        let mut sound: Vec<f32> = (0..RATE)
            .flat_map(|n| {
                let s = (n as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin();
                [s * amp(level_db) * FULL; 2]
            })
            .collect();
        for packet in sound.chunks_mut(960) {
            lift.process(packet, by);
        }
        let peak = sound[RATE as usize..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        20.0 * (peak / FULL).log10()
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.5
    }

    #[test]
    fn quiet_sound_gets_louder_by_the_set_amount() {
        let db = after(&mut QuietLift::new(RATE, FULL), -34.0, 12.0);
        assert!(near(db, -22.0), "{db}");
    }

    #[test]
    fn quiet_sound_never_passes_the_loud_one() {
        let db = after(&mut QuietLift::new(RATE, FULL), -20.0, 18.0);
        assert!(near(db, LOUD_DB), "{db}");
    }

    #[test]
    fn loud_sound_stays_as_it_is() {
        let db = after(&mut QuietLift::new(RATE, FULL), -6.0, 18.0);
        assert!((db + 6.0).abs() < 0.05, "{db}");
    }

    #[test]
    fn noise_in_the_background_is_not_lifted() {
        let db = after(&mut QuietLift::new(RATE, FULL), -66.0, 18.0);
        assert!(near(db, -66.0), "{db}");
    }

    #[test]
    fn at_zero_nothing_changes() {
        let mut sound = [0.1 * FULL, -0.02 * FULL, 0.3 * FULL, 0.0];
        let before = sound;
        QuietLift::new(RATE, FULL).process(&mut sound, 0.0);
        assert_eq!(sound, before);
    }

    #[test]
    fn a_sudden_shout_is_not_lifted_for_long() {
        let mut lift = QuietLift::new(RATE, FULL);
        after(&mut lift, -34.0, 18.0);
        // 10 ms into the shout.
        let mut shout = vec![0.5 * FULL; RATE as usize / 100 * 2];
        lift.process(&mut shout, 18.0);
        let end = shout.last().unwrap() / FULL;
        assert!(end < 0.55, "{end}");
    }
}
