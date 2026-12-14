/// Silences captured audio that was not attenuated.
///
/// The boost gain assumes the program plays at a tiny session volume. If it
/// does not (the stream is just starting, someone moved the slider in the
/// Windows mixer, a new session appeared), the gain of up to 2000 would turn
/// that audio into a full-scale burst. Runs before the gain.
pub struct LeakGuard {
    threshold: f32,
    hold_frames: u32,
    silent_left: u32,
}

impl LeakGuard {
    pub fn new(sample_rate: u32, session_volume: f32) -> Self {
        // Twice the volume: programs may peak a little above full scale.
        Self { threshold: session_volume * 2.0, hold_frames: sample_rate / 20, silent_left: 0 }
    }

    /// Checks one block of interleaved stereo. Returns `true` if it was silenced.
    pub fn process(&mut self, samples: &mut [f32]) -> bool {
        // `!(a <= b)` rather than `a > b`, so that NaN counts as a leak.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        let leaked = samples.iter().any(|s| !(s.abs() <= self.threshold));
        if leaked {
            self.silent_left = self.hold_frames;
        } else if self.silent_left > 0 {
            self.silent_left = self.silent_left.saturating_sub(samples.len() as u32 / 2);
        } else {
            return false;
        }
        samples.fill(0.0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: usize = 480 * 2;

    fn guard() -> LeakGuard {
        LeakGuard::new(48_000, 0.001)
    }

    #[test]
    fn attenuated_audio_passes() {
        let mut block = [0.001f32; BLOCK];
        assert!(!guard().process(&mut block));
        assert_eq!(block, [0.001; BLOCK]);
    }

    #[test]
    fn full_volume_block_is_silenced() {
        let mut block = [0.0005f32; BLOCK];
        block[BLOCK - 1] = -0.5;
        assert!(guard().process(&mut block));
        assert_eq!(block, [0.0; BLOCK]);
    }

    #[test]
    fn stays_silent_for_50_ms_then_reopens() {
        let mut guard = guard();
        guard.process(&mut [0.5; BLOCK]);
        for _ in 0..5 {
            let mut block = [0.0005f32; BLOCK];
            assert!(guard.process(&mut block));
            assert_eq!(block, [0.0; BLOCK]);
        }
        assert!(!guard.process(&mut [0.0005; BLOCK]));
    }

    #[test]
    fn non_finite_samples_are_a_leak() {
        for bad in [f32::NAN, f32::INFINITY] {
            let mut block = [0.0005f32; BLOCK];
            block[10] = bad;
            assert!(guard().process(&mut block));
            assert_eq!(block, [0.0; BLOCK]);
        }
    }
}
