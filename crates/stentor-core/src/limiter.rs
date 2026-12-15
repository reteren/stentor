/// Peak limiter without look-ahead, so it adds no latency.
///
/// Attack is instant; the gain recovers with a 100 ms time constant.
pub struct Limiter {
    ceiling: f32,
    release: f32,
    gain: f32,
}

impl Limiter {
    pub fn new(sample_rate: u32, ceiling: f32) -> Self {
        Self { ceiling, release: 1.0 - (-1.0 / (0.1 * sample_rate as f32)).exp(), gain: 1.0 }
    }

    /// Limits interleaved stereo in place. Both channels share one gain.
    /// Non-finite samples become silence.
    pub fn process(&mut self, samples: &mut [f32]) {
        for frame in samples.chunks_mut(2) {
            let mut peak = 0.0f32;
            for s in frame.iter_mut() {
                if !s.is_finite() {
                    *s = 0.0;
                }
                peak = peak.max(s.abs());
            }
            let target = if peak > self.ceiling { self.ceiling / peak } else { 1.0 };
            if target < self.gain {
                self.gain = target;
            } else {
                self.gain += (target - self.gain) * self.release;
            }
            for s in frame {
                *s *= self.gain;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    const CEILING: f32 = 0.98;

    fn stereo_sine(left: f32, right: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let s = (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin();
                [s * left, s * right]
            })
            .collect()
    }

    #[test]
    fn quiet_is_untouched() {
        let input = stereo_sine(0.5, 0.5, 4800);
        let mut out = input.clone();
        Limiter::new(RATE, CEILING).process(&mut out);
        assert_eq!(out, input);
    }

    #[test]
    fn never_exceeds_ceiling() {
        let mut out = stereo_sine(2.0, 2.0, 48_000);
        Limiter::new(RATE, CEILING).process(&mut out);
        assert!(out.iter().all(|s| s.abs() <= CEILING + 1e-6));
        assert!(out.iter().any(|s| s.abs() > 0.97));
    }

    #[test]
    fn recovers() {
        let mut limiter = Limiter::new(RATE, CEILING);
        limiter.process(&mut stereo_sine(2.0, 2.0, 4800));
        let mut out = stereo_sine(0.5, 0.5, 48_000);
        limiter.process(&mut out);
        let last_peak = out[out.len() - 960..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(last_peak > 0.495, "{last_peak}");
    }

    #[test]
    fn keeps_stereo_ratio() {
        let mut out = stereo_sine(2.0, 1.0, 4800);
        Limiter::new(RATE, CEILING).process(&mut out);
        for frame in out.as_chunks::<2>().0.iter().filter(|f| f[0].abs() > 0.01) {
            assert!((frame[1] / frame[0] - 0.5).abs() < 1e-4);
        }
    }

    #[test]
    fn bad_samples_become_silence() {
        let mut out = [f32::NAN, f32::INFINITY, 0.5, 0.25, f32::NEG_INFINITY, 0.25];
        Limiter::new(RATE, CEILING).process(&mut out);
        assert_eq!(out, [0.0, 0.0, 0.5, 0.25, 0.0, 0.25]);
    }
}
