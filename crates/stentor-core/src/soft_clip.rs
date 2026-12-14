/// Rounds off peaks above a knee instead of letting the limiter pull the whole
/// signal down. Loud music keeps more of the boost: the quiet parts get the
/// full gain, only the peaks are squeezed.
///
/// Below the knee the sound is untouched. Above it the curve bends smoothly
/// (same slope at the knee) and never goes above the ceiling. Stateless, so it
/// adds no latency.
pub struct SoftClip {
    knee: f32,
    room: f32,
}

impl SoftClip {
    pub fn new(knee: f32, ceiling: f32) -> Self {
        Self { knee, room: ceiling - knee }
    }

    pub fn process(&self, samples: &mut [f32]) {
        for s in samples {
            let level = s.abs();
            if level > self.knee {
                let over = (level - self.knee) / self.room;
                *s = (self.knee + self.room * over.tanh()).copysign(*s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNEE: f32 = 0.6;
    const CEILING: f32 = 0.98;

    fn clip(value: f32) -> f32 {
        let mut one = [value];
        SoftClip::new(KNEE, CEILING).process(&mut one);
        one[0]
    }

    #[test]
    fn below_the_knee_is_untouched() {
        for v in [0.0, 0.1, -0.3, 0.6, -0.6] {
            assert_eq!(clip(v), v);
        }
    }

    #[test]
    fn never_exceeds_the_ceiling() {
        for v in [0.61, 1.0, 2.0, 10.0, 1000.0, -2.0, -1000.0] {
            assert!(clip(v).abs() <= CEILING, "{v} -> {}", clip(v));
        }
    }

    #[test]
    fn louder_input_stays_louder() {
        let values: Vec<f32> = (0..400).map(|i| i as f32 * 0.01).collect();
        let out: Vec<f32> = values.iter().map(|v| clip(*v)).collect();
        assert!(out.windows(2).all(|w| w[1] >= w[0]));
    }

    #[test]
    fn bends_without_a_corner() {
        let step = 1e-3;
        let slope = (clip(KNEE + step) - clip(KNEE)) / step;
        assert!((slope - 1.0).abs() < 0.01, "{slope}");
    }

    #[test]
    fn keeps_the_sign() {
        assert!((clip(-2.0) + clip(2.0)).abs() < 1e-6);
    }

    #[test]
    fn keeps_more_of_a_boost_than_a_limiter_alone() {
        // Peaks at 2.0 every 10 ms over a body at 0.5: a boosted drum loop.
        let wave: Vec<f32> = (0..9600).map(|i| if i % 480 == 0 { 2.0 } else { 0.5 }).collect();
        let body = |w: &[f32]| w[w.len() - 470..].iter().sum::<f32>() / 470.0;

        let mut limited = wave.clone();
        crate::Limiter::new(48_000, CEILING).process(&mut limited);
        let mut rounded = wave;
        SoftClip::new(KNEE, CEILING).process(&mut rounded);
        crate::Limiter::new(48_000, CEILING).process(&mut rounded);

        assert!(body(&limited) < 0.4, "{}", body(&limited));
        assert_eq!(body(&rounded), 0.5);
    }
}
