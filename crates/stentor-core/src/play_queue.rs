use std::collections::VecDeque;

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

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Playback ran dry: wait for `target` frames again.
    pub fn pause(&mut self) {
        self.playing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
