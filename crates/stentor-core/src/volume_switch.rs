/// How sure the capture timestamps are about the volume of a block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// Captured at the old volume.
    Old,
    /// The volume changes about now.
    Changing,
    /// Captured at the attenuated volume.
    New,
}

/// Sound this much quieter than just before may be attenuated.
const DROP: f32 = 0.01;
/// The quiet has to last this long, in frames: a wave crossing zero does not.
const MIN_QUIET: usize = 48;
/// Until the change is certain, sound gets at most this much louder than it
/// was just before.
const MAX_RISE: f32 = 1.5;

/// Joins captured sound from before and after the attenuation into one level.
///
/// The volume changes in the middle of a block, so the step is searched in the
/// samples. A loud passage that ends by itself at that very moment looks the
/// same. Therefore nothing gets much louder than the sound just before until
/// the timestamps leave no doubt.
pub struct VolumeSwitch {
    attenuation: f32,
    old_peak: f32,
}

impl VolumeSwitch {
    pub fn new(attenuation: f32) -> Self {
        Self { attenuation, old_peak: 0.0 }
    }

    /// Brings interleaved stereo to the attenuated level.
    pub fn process(&mut self, samples: &mut [f32], phase: Phase) {
        let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let old = match phase {
            Phase::New => return,
            Phase::Old => {
                self.old_peak = peak;
                samples.len()
            }
            Phase::Changing => {
                self.old_peak = self.old_peak.max(peak);
                let quiet = samples
                    .rchunks(2)
                    .take_while(|f| f.iter().all(|s| s.abs() < self.old_peak * DROP))
                    .count();
                if quiet >= MIN_QUIET {
                    samples.len() - quiet * 2
                } else {
                    samples.len()
                }
            }
        };
        let (old, new) = samples.split_at_mut(old);
        old.iter_mut().for_each(|s| *s *= self.attenuation);
        let most = self.old_peak * self.attenuation * MAX_RISE;
        new.iter_mut().for_each(|s| *s = s.clamp(-most, most));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAMES: usize = 480;

    /// A 100 Hz wave with a change of volume after `step` frames.
    fn block(level: f32, step: usize) -> Vec<f32> {
        (0..FRAMES)
            .flat_map(|i| {
                let volume = if i < step { 1.0 } else { 0.001 };
                let s = (i as f32 * 100.0 * std::f32::consts::TAU / 48_000.0 + 1.0).sin() * level * volume;
                [s, s]
            })
            .collect()
    }

    fn assert_same(a: &[f32], b: &[f32]) {
        for (i, (a, b)) in a.iter().zip(b).enumerate() {
            assert!((a - b).abs() < 1e-6, "sample {i}: {a} instead of {b}");
        }
    }

    #[test]
    fn step_inside_a_block_disappears() {
        for level in [0.004, 0.7] {
            for step in [0, 100, 400, FRAMES] {
                let mut s = VolumeSwitch::new(0.001);
                let mut before = block(level, FRAMES);
                s.process(&mut before, Phase::Old);
                assert_same(&before, &block(level, 0));
                let mut changing = block(level, step);
                s.process(&mut changing, Phase::Changing);
                assert_same(&changing, &block(level, 0));
                let mut after = block(level, 0);
                s.process(&mut after, Phase::Changing);
                assert_same(&after, &block(level, 0));
            }
        }
    }

    #[test]
    fn new_blocks_pass() {
        let mut after = block(0.7, 0);
        VolumeSwitch::new(0.001).process(&mut after, Phase::New);
        assert_eq!(after, block(0.7, 0));
    }

    #[test]
    fn sound_that_ends_by_itself_does_not_get_louder_than_before() {
        let mut s = VolumeSwitch::new(0.001);
        s.process(&mut block(0.5, FRAMES), Phase::Old);
        // Still at the old volume, but quiet: 1000 times too loud if trusted.
        let mut quiet = vec![0.004; FRAMES * 2];
        s.process(&mut quiet, Phase::Changing);
        assert!(quiet.iter().all(|x| *x <= 0.5 * 0.001 * MAX_RISE), "{}", quiet[0]);
    }

    #[test]
    fn quiet_moment_before_the_change_is_old_sound() {
        let mut s = VolumeSwitch::new(0.001);
        let mut silence = vec![0.0; FRAMES * 2];
        s.process(&mut silence, Phase::Old);
        let mut faint = vec![0.0005; FRAMES * 2];
        s.process(&mut faint, Phase::Changing);
        assert!(faint.iter().all(|x| *x < 0.000001));
    }
}
