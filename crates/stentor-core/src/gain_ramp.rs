/// Moves the gain to a new value within 10 ms, so that a change does not click.
pub struct GainRamp {
    current: f32,
    target: f32,
    step: f32,
    ramp_frames: f32,
}

impl GainRamp {
    /// Starts from silence.
    pub fn new(sample_rate: u32) -> Self {
        Self { current: 0.0, target: 0.0, step: 0.0, ramp_frames: sample_rate as f32 / 100.0 }
    }

    /// Multiplies interleaved stereo by the gain while moving it to `target`.
    pub fn process(&mut self, samples: &mut [f32], target: f32) {
        if target != self.target {
            self.target = target;
            self.step = (target - self.current).abs() / self.ramp_frames;
        }
        for frame in samples.chunks_mut(2) {
            if (self.target - self.current).abs() <= self.step {
                self.current = self.target;
            } else {
                self.current += self.step.copysign(self.target - self.current);
            }
            for s in frame {
                *s *= self.current;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_the_target_in_10_ms_without_jumps() {
        let mut ramp = GainRamp::new(48_000);
        let mut out = [1.0f32; 481 * 2];
        ramp.process(&mut out, 2000.0);
        let max_step = 2000.0 / 480.0 * 1.01;
        assert!(out[0] <= max_step);
        assert!(out.as_chunks::<2>().0.iter().all(|f| f[0] == f[1]));
        assert!(out
            .as_chunks::<2>()
            .0
            .iter()
            .zip(out[2..].as_chunks::<2>().0.iter())
            .all(|(a, b)| (b[0] - a[0]).abs() <= max_step));
        assert_eq!(out[480 * 2], 2000.0);
    }

    #[test]
    fn goes_down_as_smoothly_as_up() {
        let mut ramp = GainRamp::new(48_000);
        ramp.process(&mut [1.0; 960], 2000.0);
        let mut out = [1.0f32; 960];
        ramp.process(&mut out, 1000.0);
        assert!(out[0] > 1990.0);
        assert_eq!(out[958], 1000.0);
    }
}
