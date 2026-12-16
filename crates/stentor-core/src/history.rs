//! Undo and redo of what the user changed in the window. A drag, a turn of the wheel or held keys change
//! one thing many times in a row: those count as one step.

use std::time::{Duration, Instant};

/// Changes of one thing closer than this in time are one step.
pub const MERGE_WITHIN: Duration = Duration::from_millis(600);
/// Older steps are forgotten.
pub const STEPS: usize = 200;

/// One step: what `key` was before and what it became.
#[derive(Clone, Debug, PartialEq)]
pub struct Change<K, V> {
    pub key: K,
    pub before: V,
    pub after: V,
    at: Instant,
}

#[derive(Debug)]
pub struct History<K, V> {
    undo: Vec<Change<K, V>>,
    redo: Vec<Change<K, V>>,
}

impl<K, V> Default for History<K, V> {
    fn default() -> Self {
        Self { undo: Vec::new(), redo: Vec::new() }
    }
}

impl<K: PartialEq, V: PartialEq> History<K, V> {
    /// The user changed `key` from `before` to `after` at `now`. Undone steps cannot be redone after it.
    pub fn record(&mut self, key: K, before: V, after: V, now: Instant) {
        if before == after {
            return;
        }
        self.redo.clear();
        if let Some(last) = self.undo.last_mut() {
            if last.key == key && now.saturating_duration_since(last.at) < MERGE_WITHIN {
                last.after = after;
                last.at = now;
                if last.before == last.after {
                    self.undo.pop();
                }
                return;
            }
        }
        self.undo.push(Change { key, before, after, at: now });
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
    }

    /// The step to take back: set `key` to `before`.
    pub fn undo(&mut self) -> Option<&Change<K, V>> {
        let step = self.undo.pop()?;
        self.redo.push(step);
        self.redo.last()
    }

    /// The step to take again: set `key` to `after`.
    pub fn redo(&mut self) -> Option<&Change<K, V>> {
        let mut step = self.redo.pop()?;
        // A change right after a redo is a new step, not a part of the redone one.
        step.at = Instant::now() - MERGE_WITHIN;
        self.undo.push(step);
        self.undo.last()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn later(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn a_drag_is_one_step() {
        let t = Instant::now();
        let mut h = History::default();
        h.record("spotify", 1.0, 1.1, t);
        h.record("spotify", 1.1, 1.3, later(t, 100));
        h.record("spotify", 1.3, 1.5, later(t, 200));
        let step = h.undo().unwrap();
        assert_eq!((step.before, step.after), (1.0, 1.5));
        assert!(h.undo().is_none());
    }

    #[test]
    fn a_pause_or_another_thing_starts_a_new_step() {
        let t = Instant::now();
        let mut h = History::default();
        h.record("spotify", 1.0, 1.2, t);
        h.record("spotify", 1.2, 1.4, later(t, 2000));
        h.record("discord", 0.5, 0.7, later(t, 2100));
        assert_eq!(h.undo().unwrap().key, "discord");
        assert_eq!(h.undo().unwrap().before, 1.2);
        assert_eq!(h.undo().unwrap().before, 1.0);
    }

    #[test]
    fn redo_takes_undone_steps_again_until_something_new_happens() {
        let t = Instant::now();
        let mut h = History::default();
        h.record("a", 0, 1, t);
        h.record("b", 0, 2, later(t, 10));
        h.undo();
        h.undo();
        assert_eq!(h.redo().unwrap().after, 1);
        h.record("c", 0, 3, later(t, 5000));
        assert!(h.redo().is_none());
        assert_eq!(h.undo().unwrap().key, "c");
    }

    #[test]
    fn a_change_back_to_the_start_leaves_no_step() {
        let t = Instant::now();
        let mut h = History::default();
        h.record("a", 0, 1, t);
        h.record("a", 1, 0, later(t, 50));
        h.record("a", 5, 5, later(t, 60));
        assert!(h.undo().is_none());
    }

    #[test]
    fn a_change_after_redo_is_its_own_step() {
        let t = Instant::now();
        let mut h = History::default();
        h.record("a", 0, 1, t);
        h.undo();
        h.redo();
        h.record("a", 1, 2, Instant::now());
        assert_eq!(h.undo().unwrap().before, 1);
        assert_eq!(h.undo().unwrap().before, 0);
    }
}
