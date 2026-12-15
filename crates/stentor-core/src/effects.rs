use serde::{Deserialize, Serialize};

use crate::lift::MAX_LIFT_DB;

pub const BANDS: usize = 7;
pub const MAX_GAIN_DB: f32 = 18.0;
pub const MAX_PITCH: f32 = 12.0;
const LOWEST: f32 = 20.0;
const HIGHEST: f32 = 20_000.0;
/// Width of a bell: about one octave.
const Q: f64 = 1.4;
/// Filters follow a moving point in steps of this many frames.
const STEP: usize = 32;

/// One point of the equalizer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    /// Hz
    pub freq: f32,
    /// dB
    pub gain: f32,
}

/// What the user set for one program besides its volume.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    /// The switch of the equalizer. Balance and pitch have none.
    pub on: bool,
    pub bands: [Band; BANDS],
    /// -1 is only the left ear, 1 only the right one.
    pub balance: f32,
    /// Semitones.
    pub pitch: f32,
    /// dB for the quiet parts. Comes from the settings of a voice program, not
    /// from the equalizer's window.
    #[serde(skip)]
    pub lift_db: f32,
}

impl Default for Effects {
    fn default() -> Self {
        let freqs = [60.0, 150.0, 400.0, 1000.0, 2400.0, 6000.0, 15000.0];
        Self {
            on: true,
            bands: freqs.map(|freq| Band { freq, gain: 0.0 }),
            balance: 0.0,
            pitch: 0.0,
            lift_db: 0.0,
        }
    }
}

fn within(value: f32, low: f32, high: f32, otherwise: f32) -> f32 {
    if value.is_finite() {
        value.clamp(low, high)
    } else {
        otherwise
    }
}

impl Effects {
    /// The same within the limits, whatever the file or the window sent.
    pub fn sane(mut self) -> Self {
        for (band, default) in self.bands.iter_mut().zip(Self::default().bands) {
            band.freq = within(band.freq, LOWEST, HIGHEST, default.freq);
            band.gain = within(band.gain, -MAX_GAIN_DB, MAX_GAIN_DB, 0.0);
        }
        self.balance = within(self.balance, -1.0, 1.0, 0.0);
        self.pitch = within(self.pitch, -MAX_PITCH, MAX_PITCH, 0.0);
        self.lift_db = within(self.lift_db, 0.0, MAX_LIFT_DB, 0.0);
        self
    }

    /// Whether the sound changes at all. If not, it need not be captured.
    pub fn audible(&self) -> bool {
        (self.on && self.bands.iter().any(|b| b.gain != 0.0))
            || self.balance != 0.0
            || self.pitch != 0.0
            || self.lift_db != 0.0
    }

    /// How much louder the equalizer makes the loudest band, 1 for not at all.
    pub fn lift(&self) -> f32 {
        let most = self.bands.iter().map(|b| b.gain).fold(0.0, f32::max);
        if self.on {
            10f32.powf(most / 20.0)
        } else {
            1.0
        }
    }

    /// The equalizer's curve in dB at `points` frequencies, evenly spaced on
    /// the logarithmic scale from 20 Hz to 20 kHz.
    pub fn curve(&self, rate: u32, points: usize) -> Vec<f32> {
        let filters = self.bands.map(|b| Bell::new(b, rate));
        (0..points)
            .map(|i| {
                let part = i as f32 / (points.max(2) - 1) as f32;
                let freq = LOWEST * (HIGHEST / LOWEST).powf(part);
                filters.iter().map(|f| f.gain_db(freq, rate)).sum()
            })
            .collect()
    }
}

/// Coefficients of a peaking filter (Audio EQ Cookbook, R. Bristow-Johnson).
#[derive(Clone, Copy)]
struct Bell {
    b: [f64; 3],
    a: [f64; 2],
}

impl Bell {
    fn new(band: Band, rate: u32) -> Self {
        let amp = 10f64.powf(f64::from(band.gain) / 40.0);
        let w = std::f64::consts::TAU * f64::from(band.freq) / f64::from(rate);
        let alpha = w.sin() / (2.0 * Q);
        let a0 = 1.0 + alpha / amp;
        let middle = -2.0 * w.cos() / a0;
        Self {
            b: [(1.0 + alpha * amp) / a0, middle, (1.0 - alpha * amp) / a0],
            a: [middle, (1.0 - alpha / amp) / a0],
        }
    }

    fn gain_db(&self, freq: f32, rate: u32) -> f32 {
        let w = std::f64::consts::TAU * f64::from(freq) / f64::from(rate);
        let size = |c0: f64, c1: f64, c2: f64| {
            let re = c0 + c1 * w.cos() + c2 * (2.0 * w).cos();
            let im = c1 * w.sin() + c2 * (2.0 * w).sin();
            re * re + im * im
        };
        (10.0 * (size(self.b[0], self.b[1], self.b[2]) / size(1.0, self.a[0], self.a[1])).log10()) as f32
    }
}

/// One filter for both ears, following its point without clicks.
struct Filter {
    now: Band,
    bell: Bell,
    memory: [[f64; 2]; 2],
}

impl Filter {
    fn process(&mut self, samples: &mut [f32], target: Band, rate: u32) {
        if self.now != target {
            // A tenth of the way each step: there in about 30 ms.
            let near = |now: f32, to: f32, close: f32| {
                let next = now + (to - now) * 0.1;
                if (to - next).abs() < close {
                    to
                } else {
                    next
                }
            };
            self.now.gain = near(self.now.gain, target.gain, 0.01);
            self.now.freq = near(self.now.freq, target.freq, target.freq * 0.001);
            self.bell = Bell::new(self.now, rate);
        }
        if self.now.gain == 0.0 && self.memory == [[0.0; 2]; 2] {
            return;
        }
        let Bell { b, a } = self.bell;
        for frame in samples.as_chunks_mut::<2>().0.iter_mut() {
            for (sample, m) in frame.iter_mut().zip(&mut self.memory) {
                let x = f64::from(*sample);
                let y = b[0] * x + m[0];
                m[0] = b[1] * x - a[0] * y + m[1];
                m[1] = b[2] * x - a[1] * y;
                *sample = y as f32;
            }
        }
        // Numbers this small are slow to calculate with and not heard.
        for m in self.memory.iter_mut().flatten().filter(|m| m.abs() < 1e-15) {
            *m = 0.0;
        }
    }
}

/// Changes interleaved stereo in place. Allocates only when created.
pub struct EffectChain {
    rate: u32,
    filters: [Filter; BANDS],
    ears: [f32; 2],
    pitch: PitchShift,
}

impl EffectChain {
    /// Begins with `effects` already in full force.
    pub fn new(rate: u32, effects: &Effects) -> Self {
        Self {
            rate,
            filters: bands(effects).map(|now| Filter {
                now,
                bell: Bell::new(now, rate),
                memory: [[0.0; 2]; 2],
            }),
            ears: ears(effects.balance),
            pitch: PitchShift::new(rate),
        }
    }

    pub fn process(&mut self, samples: &mut [f32], effects: &Effects) {
        self.pitch.process(samples, effects.pitch);
        let targets = bands(effects);
        let ears = ears(effects.balance);
        for part in samples.chunks_mut(STEP * 2) {
            for (filter, target) in self.filters.iter_mut().zip(targets) {
                filter.process(part, target, self.rate);
            }
        }
        // 5 ms from one side to the other.
        let most = 200.0 / self.rate as f32;
        for frame in samples.as_chunks_mut::<2>().0.iter_mut() {
            for ((sample, now), to) in frame.iter_mut().zip(&mut self.ears).zip(ears) {
                *now += (to - *now).clamp(-most, most);
                *sample *= *now;
            }
        }
    }
}

/// The equalizer switched off is one with flat bands.
fn bands(effects: &Effects) -> [Band; BANDS] {
    effects.bands.map(|b| Band { gain: if effects.on { b.gain } else { 0.0 }, ..b })
}

fn ears(balance: f32) -> [f32; 2] {
    [(1.0 - balance).min(1.0), (1.0 + balance).min(1.0)]
}

/// Shifts the pitch and keeps the tempo: reads the recent sound faster or
/// slower, and jumps within it where the waves match best.
struct PitchShift {
    /// Stereo frames, a ring.
    ring: Vec<[f32; 2]>,
    written: usize,
    /// Frames between the newest sound and the one being read.
    delay: f64,
    /// The place being faded out after a jump, and how far the fade is.
    old_delay: f64,
    fade: usize,
    /// 0 plays the sound as it comes, 1 the shifted one.
    wet: f32,
    ratio: f64,
    /// Frames of one crossfade.
    overlap: usize,
    shortest: usize,
    longest: usize,
}

const RING: usize = 8192;

impl PitchShift {
    fn new(rate: u32) -> Self {
        let ms = |ms: usize| rate as usize * ms / 1000;
        Self {
            ring: vec![[0.0; 2]; RING],
            written: 0,
            delay: 0.0,
            old_delay: 0.0,
            fade: ms(10),
            wet: 0.0,
            ratio: 1.0,
            overlap: ms(10),
            // The longest jump covers one wave of 35 Hz, so bass stays whole.
            shortest: ms(8),
            longest: ms(29),
        }
    }

    fn process(&mut self, samples: &mut [f32], semitones: f32) {
        let wanted = semitones != 0.0;
        if wanted {
            self.ratio = 2f64.powf(f64::from(semitones) / 12.0);
            if self.wet == 0.0 {
                self.delay = (self.overlap + self.shortest) as f64;
                self.fade = self.overlap;
            }
        }
        let step = if wanted { 1.0 } else { -1.0 } / self.overlap as f32;
        for frame in samples.as_chunks_mut::<2>().0.iter_mut() {
            self.ring[self.written % RING] = [frame[0], frame[1]];
            self.written += 1;
            self.wet = (self.wet + step).clamp(0.0, 1.0);
            if self.wet == 0.0 {
                continue;
            }
            let shifted = self.next();
            for (sample, shifted) in frame.iter_mut().zip(shifted) {
                *sample += (shifted - *sample) * self.wet;
            }
        }
    }

    fn next(&mut self) -> [f32; 2] {
        // The delay shrinks while reading faster than the sound comes.
        let drift = 1.0 - self.ratio;
        if self.fade >= self.overlap {
            let least = (self.overlap + 4) as f64;
            let jump = if drift < 0.0 && self.delay < least {
                Some(1.0)
            } else if drift > 0.0 && self.delay > least + self.longest as f64 {
                Some(-1.0)
            } else {
                None
            };
            if let Some(direction) = jump {
                self.old_delay = self.delay;
                self.delay += direction * self.best_jump(direction) as f64;
                self.fade = 0;
            }
        }
        let mut out = self.read(self.delay);
        self.delay = (self.delay + drift).max(1.0);
        if self.fade < self.overlap {
            let old = self.read(self.old_delay);
            let part = (self.fade as f32 + 0.5) / self.overlap as f32;
            out = [0, 1].map(|ear| old[ear] + (out[ear] - old[ear]) * part);
            self.old_delay = (self.old_delay + drift).max(1.0);
            self.fade += 1;
        }
        out
    }

    /// Length of the jump after which the waves go on most alike.
    fn best_jump(&self, direction: f64) -> usize {
        let search = |from: usize, to: usize, by: usize, skip: usize| {
            let mut best = (f32::MIN, from);
            for jump in (from..=to).step_by(by) {
                let place = self.delay + direction * jump as f64;
                let (mut alike, mut energy) = (0.0f32, 1e-9f32);
                for i in (0..self.overlap).step_by(skip) {
                    let here = self.mono(self.delay - i as f64);
                    let there = self.mono(place - i as f64);
                    alike += here * there;
                    energy += there * there;
                }
                let score = alike / energy.sqrt();
                if score > best.0 {
                    best = (score, jump);
                }
            }
            best.1
        };
        let rough = search(self.shortest, self.longest, 4, 4);
        search(rough.saturating_sub(3).max(self.shortest), (rough + 3).min(self.longest), 1, 2)
    }

    fn mono(&self, delay: f64) -> f32 {
        let [left, right] = self.at(delay.max(0.0) as usize);
        left + right
    }

    /// The frame that came `back` frames before the newest one.
    fn at(&self, back: usize) -> [f32; 2] {
        self.ring[(self.written + RING * 2 - 1 - back) % RING]
    }

    /// Between two frames, by a curve through four of them.
    fn read(&self, delay: f64) -> [f32; 2] {
        let back = delay.ceil() as usize;
        let t = (back as f64 - delay) as f32;
        let p = [
            self.at(back + 1),
            self.at(back),
            self.at(back.saturating_sub(1)),
            self.at(back.saturating_sub(2)),
        ];
        [0, 1].map(|ear| {
            let [a, b, c, d] = [p[0][ear], p[1][ear], p[2][ear], p[3][ear]];
            let c3 = 0.5 * (d - a) + 1.5 * (b - c);
            let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
            ((c3 * t + c2) * t + 0.5 * (c - a)) * t + b
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn tone(freq: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|n| [(n as f32 * freq * std::f32::consts::TAU / RATE as f32).sin() * 0.25; 2])
            .collect()
    }

    /// As the sound comes from Windows: in packets of 10 ms.
    fn run(effects: &Effects, mut sound: Vec<f32>) -> Vec<f32> {
        let mut chain = EffectChain::new(RATE, effects);
        for packet in sound.chunks_mut(960) {
            chain.process(packet, effects);
        }
        sound
    }

    fn ear(sound: &[f32], ear: usize) -> Vec<f32> {
        sound.iter().skip(ear).step_by(2).copied().collect()
    }

    fn rms(sound: &[f32]) -> f32 {
        (sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32).sqrt()
    }

    /// Loudness of one frequency in the sound.
    fn strength(sound: &[f32], freq: f32) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (n, s) in sound.iter().enumerate() {
            let w = n as f64 * f64::from(freq) * std::f64::consts::TAU / f64::from(RATE);
            re += f64::from(*s) * w.cos();
            im += f64::from(*s) * w.sin();
        }
        (2.0 * (re * re + im * im).sqrt() / sound.len() as f64) as f32
    }

    fn band(index: usize, gain: f32) -> Effects {
        let mut effects = Effects::default();
        effects.bands[index].gain = gain;
        effects
    }

    #[test]
    fn untouched_effects_leave_the_sound_alone() {
        let sound = tone(1000.0, 4800);
        assert!(!Effects::default().audible());
        assert_eq!(run(&Effects::default(), sound.clone()), sound);
    }

    #[test]
    fn a_band_changes_its_frequency_and_not_a_far_one() {
        let effects = band(3, 12.0);
        let near = run(&effects, tone(1000.0, 48_000));
        let far = run(&effects, tone(60.0, 48_000));
        let db = |sound: &[f32]| 20.0 * (rms(&sound[48_000..]) / (0.25 / 2f32.sqrt())).log10();
        assert!((db(&near) - 12.0).abs() < 0.1, "{}", db(&near));
        assert!(db(&far).abs() < 0.3, "{}", db(&far));
    }

    #[test]
    fn the_curve_shows_what_the_filters_do() {
        let effects = band(3, 12.0);
        let curve = effects.curve(RATE, 301);
        let at = |freq: f32| curve[((freq / 20.0).ln() / 1000f32.ln() * 300.0).round() as usize];
        assert!((at(1000.0) - 12.0).abs() < 0.1);
        for freq in [300.0, 700.0, 2000.0] {
            let out = run(&effects, tone(freq, 48_000));
            let heard = 20.0 * (rms(&out[48_000..]) / (0.25 / 2f32.sqrt())).log10();
            assert!((heard - at(freq)).abs() < 0.3, "{freq}: {heard} {}", at(freq));
        }
    }

    #[test]
    fn the_switch_turns_off_the_equalizer_only() {
        let effects = Effects { on: false, ..band(3, 12.0) };
        assert!(!effects.audible());
        assert!(Effects { balance: 0.5, ..effects }.audible());
        let sound = tone(1000.0, 4800);
        assert_eq!(run(&effects, sound.clone()), sound);
    }

    #[test]
    fn balance_turns_down_the_other_ear() {
        let out = run(&Effects { balance: 0.75, ..Effects::default() }, tone(1000.0, 48_000));
        let full = 0.25 / 2f32.sqrt();
        assert!((rms(&ear(&out, 0)) / full - 0.25).abs() < 0.01);
        assert!((rms(&ear(&out, 1)) / full - 1.0).abs() < 0.01);
    }

    #[test]
    fn pitch_moves_the_tone_and_keeps_its_loudness() {
        for (semitones, from) in [(12.0, 440.0), (-12.0, 440.0), (5.0, 220.0), (-3.0, 1000.0), (2.0, 60.0)] {
            let out = run(&Effects { pitch: semitones, ..Effects::default() }, tone(from, 96_000));
            let left = ear(&out, 0)[48_000..].to_vec();
            let to = from * 2f32.powf(semitones / 12.0);
            // Windows of 100 ms: jumps may move the phase over a longer time.
            let heard: f32 = left.as_chunks::<4800>().0.iter().map(|w| strength(w, to)).sum::<f32>() / 10.0;
            assert!(heard > 0.2, "{from} Hz by {semitones}: {heard}");
            assert!((rms(&left) / (0.25 / 2f32.sqrt()) - 1.0).abs() < 0.1, "{from} Hz by {semitones}");
        }
    }

    #[test]
    fn moving_everything_at_once_makes_no_click() {
        let mut sound = tone(200.0, 48_000);
        let mut chain = EffectChain::new(RATE, &Effects::default());
        for (n, packet) in sound.chunks_mut(960).enumerate() {
            let mut effects = Effects::default();
            if n % 10 >= 5 {
                effects.bands[2].gain = 6.0;
                effects.balance = -0.5;
                effects.pitch = 3.0;
            }
            chain.process(packet, &effects);
        }
        let steepest = ear(&sound, 0).windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        // The tone itself moves by 0.0065 a frame, raised by the effects to about 0.016.
        assert!(steepest < 0.03, "{steepest}");
    }

    #[test]
    fn nonsense_is_put_within_the_limits() {
        let mut effects = Effects { balance: f32::NAN, pitch: 99.0, ..Effects::default() };
        effects.bands[0] = Band { freq: 0.0, gain: f32::INFINITY };
        let sane = effects.sane();
        assert_eq!((sane.balance, sane.pitch), (0.0, 12.0));
        assert_eq!(sane.bands[0], Band { freq: 20.0, gain: 0.0 });
    }
}
