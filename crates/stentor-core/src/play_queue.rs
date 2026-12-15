use std::collections::VecDeque;

/// Frames blended when a piece is cut out: 2.5 ms at 48 kHz.
const FADE: usize = 120;

/// Samples waiting between capture and playback. Interleaved stereo.
///
/// Playback starts once `target` frames are waiting. More than `max` frames
/// means the delay has grown, so the oldest are dropped down to `target`.
/// Never allocates after construction.
pub struct PlayQueue {
    samples: VecDeque<f32>,
    target: usize,
    max: usize,
    playing: bool,
}

impl PlayQueue {
    pub fn new(target_frames: usize, max_frames: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(max_frames * 2),
            target: target_frames * 2,
            max: max_frames * 2,
            playing: false,
        }
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    pub fn push(&mut self, samples: &[f32]) {
        let total = self.samples.len() + samples.len();
        let excess = if total > self.max { total - self.target } else { 0 };
        let from_queue = excess.min(self.samples.len());
        self.samples.drain(..from_queue);
        self.samples.extend(&samples[excess - from_queue..]);
    }

    /// Fills the start of `out` and returns the number of frames written.
    pub fn pull(&mut self, out: &mut [f32]) -> usize {
        if !self.playing && self.samples.len() < self.target {
            return 0;
        }
        self.playing = true;
        let len = out.len().min(self.samples.len());
        for (to, from) in out.iter_mut().zip(self.samples.drain(..len)) {
            *to = from;
        }
        len / 2
    }

    /// Frames to wait for at the next start.
    pub fn set_target(&mut self, frames: usize) {
        self.target = frames * 2;
    }

    /// Drops up to `frames` of the oldest sound, blending over the cut.
    pub fn skip(&mut self, frames: usize) {
        let frames = frames.min(self.frames().saturating_sub(FADE));
        if frames == 0 {
            return;
        }
        for i in 0..FADE * 2 {
            let share = (i / 2) as f32 / FADE as f32;
            let old = self.samples[i];
            let new = &mut self.samples[frames * 2 + i];
            *new = old + (*new - old) * share;
        }
        self.samples.drain(..frames * 2);
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Playback ran dry: wait for `target` frames again.
    pub fn pause(&mut self) {
        self.playing = false;
    }
}

/// Notices delay that playback does not need.
///
/// The level right before each packet is the reserve against a late packet. If
/// it never falls to `needed` for a while, the rest only adds delay.
pub struct DelayWatch {
    needed: usize,
    window: u32,
    seen: u32,
    lowest: usize,
}

impl DelayWatch {
    pub fn new(needed_frames: usize, window_packets: u32) -> Self {
        Self { needed: needed_frames, window: window_packets, seen: 0, lowest: usize::MAX }
    }

    pub fn set_needed(&mut self, frames: usize) {
        self.needed = frames;
    }

    /// Call before every packet. Returns the frames to skip, usually 0.
    pub fn observe(&mut self, level_frames: usize) -> usize {
        self.lowest = self.lowest.min(level_frames);
        self.seen += 1;
        if self.seen < self.window {
            return 0;
        }
        let surplus = self.lowest.saturating_sub(self.needed);
        self.seen = 0;
        self.lowest = usize::MAX;
        surplus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larger_target_applies_to_the_next_start() {
        let mut queue = PlayQueue::new(1, 16);
        queue.set_target(3);
        queue.push(&frames(0..2));
        assert_eq!(queue.pull(&mut [0.0; 4]), 0);
        queue.push(&frames(2..3));
        assert_eq!(queue.pull(&mut [0.0; 4]), 2);
    }

    #[test]
    fn larger_reserve_is_no_surplus() {
        let mut watch = DelayWatch::new(0, 1);
        assert_eq!(watch.observe(480), 480);
        watch.set_needed(480);
        assert_eq!(watch.observe(480), 0);
    }

    #[test]
    fn steady_surplus_is_reported_once_per_window() {
        let mut watch = DelayWatch::new(480, 3);
        assert_eq!([960, 970, 980].map(|l| watch.observe(l)), [0, 0, 480]);
        assert_eq!([480, 960, 960].map(|l| watch.observe(l)), [0, 0, 0]);
        assert_eq!([0, 960, 960].map(|l| watch.observe(l)), [0, 0, 0]);
        assert_eq!([500, 960, 960].map(|l| watch.observe(l)), [0, 0, 20]);
    }

    #[test]
    fn skip_removes_frames_without_a_jump() {
        let mut queue = PlayQueue::new(1, 1000);
        // A slow ramp: skipping 400 frames would jump by 0.4 without the fade.
        let ramp: Vec<f32> = (0..1000).flat_map(|i| [i as f32 / 1000.0; 2]).collect();
        queue.push(&ramp);
        queue.skip(400);
        assert_eq!(queue.frames(), 600);
        let mut out = vec![0.0; 1200];
        queue.pull(&mut out);
        assert!(out[0] < 0.01, "{}", out[0]);
        assert!(out
            .as_chunks::<2>()
            .0
            .iter()
            .zip(out[2..].as_chunks::<2>().0.iter())
            .all(|(a, b)| (b[0] - a[0]).abs() < 0.01));
        assert_eq!(out[1198], 0.999);
    }

    #[test]
    fn skip_never_empties_a_short_queue() {
        let mut queue = PlayQueue::new(1, 1000);
        queue.push(&frames(0..FADE as u32 + 10));
        queue.skip(500);
        assert_eq!(queue.frames(), FADE);
        queue.skip(500);
        assert_eq!(queue.frames(), FADE);
    }

    fn frames(range: std::ops::Range<u32>) -> Vec<f32> {
        range.flat_map(|i| [i as f32, i as f32]).collect()
    }

    #[test]
    fn waits_for_the_target_before_playing() {
        let mut queue = PlayQueue::new(4, 16);
        let mut out = [0.0; 4];
        queue.push(&frames(0..3));
        assert_eq!(queue.pull(&mut out), 0);
        queue.push(&frames(3..4));
        assert_eq!(queue.pull(&mut out), 2);
        assert_eq!(out, [0.0, 0.0, 1.0, 1.0]);
        // Already playing: less than the target is fine now.
        assert_eq!(queue.pull(&mut out), 2);
        assert_eq!(queue.pull(&mut out), 0);
    }

    #[test]
    fn short_queue_fills_only_the_start() {
        let mut queue = PlayQueue::new(1, 16);
        queue.push(&frames(5..6));
        let mut out = [9.0; 4];
        assert_eq!(queue.pull(&mut out), 1);
        assert_eq!(out, [5.0, 5.0, 9.0, 9.0]);
    }

    #[test]
    fn pause_waits_for_the_target_again() {
        let mut queue = PlayQueue::new(2, 16);
        queue.push(&frames(0..2));
        queue.pull(&mut [0.0; 4]);
        queue.pause();
        queue.push(&frames(2..3));
        assert_eq!(queue.pull(&mut [0.0; 4]), 0);
    }

    #[test]
    fn overflow_keeps_the_newest_target_frames() {
        // Split across the queue and the packet, only in the packet, mostly in the packet.
        for first in [6, 0, 1] {
            let mut queue = PlayQueue::new(2, 8);
            queue.push(&frames(0..first));
            queue.push(&frames(first..12));
            assert_eq!(queue.frames(), 2);
            let mut out = [0.0; 4];
            queue.pull(&mut out);
            assert_eq!(out, [10.0, 10.0, 11.0, 11.0]);
        }
    }

    #[test]
    fn never_grows_its_buffer() {
        let mut queue = PlayQueue::new(2, 8);
        let capacity = queue.samples.capacity();
        for _ in 0..100 {
            queue.push(&frames(0..7));
            queue.pull(&mut [0.0; 2]);
        }
        assert_eq!(queue.samples.capacity(), capacity);
    }
}
