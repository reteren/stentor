//! How a fader answers the hand: drag, keys and the mouse wheel. Volumes run from 0 to 2 (200 %).

/// The highest volume.
pub const FADER_MAX: f32 = 2.;

/// Extra travel needed to push through 100 %, as a part of the full volume.
const STOP: f32 = 0.15;

fn clamp(value: f32) -> f32 {
    value.clamp(0., FADER_MAX)
}

/// Volume after dragging by `delta` from `start`. On the way up the fader stops at 100 % and has to be
/// pulled further to get into the boost.
pub fn fader_drag(start: f32, delta: f32) -> f32 {
    let target = start + delta;
    if start <= 1. && target > 1. {
        return clamp((target - STOP).max(1.));
    }
    clamp(target)
}

/// Volume after one step of a key. A step up never jumps over 100 %.
pub fn fader_step(volume: f32, by: f32) -> f32 {
    let target = ((volume + by) * 100.).round() / 100.;
    clamp(if volume < 1. && target > 1. { 1. } else { target })
}

/// The mouse wheel: 1 % a notch, and more and more while it keeps spinning.
#[derive(Debug, Default)]
pub struct Wheel {
    rest: f32,
    notches: u32,
    direction: f32,
    last: Option<f64>,
}

impl Wheel {
    /// Volume after a turn of the wheel. `delta_y` in pixels, positive down; `time` in milliseconds.
    pub fn turn(&mut self, volume: f32, delta_y: f32, time: f64) -> f32 {
        let direction = -delta_y.signum();
        if direction != self.direction || self.last.is_none_or(|last| time - last > 200.) {
            self.notches = 0;
            self.rest = 0.;
        }
        self.direction = direction;
        self.last = Some(time);
        // Touchpads send many small turns instead of notches.
        self.rest += delta_y.abs();
        if self.rest < 50. {
            return volume;
        }
        self.rest = 0.;
        let percent = 6.min(1 + self.notches / 3) as f32;
        self.notches += 1;
        let next = fader_step(volume, direction * percent / 100.);
        // Into the boost only slowly, however fast the wheel came to 100 %.
        if volume < 1. && next == 1. {
            self.notches = 0;
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_stops_at_unity_on_the_way_up() {
        assert_eq!(fader_drag(0.9, 0.2), 1.);
        assert!((fader_drag(0.9, 0.4) - 1.15).abs() < 1e-6);
        assert!((fader_drag(1.2, 0.1) - 1.3).abs() < 1e-6);
        assert!((fader_drag(1.2, -0.5) - 0.7).abs() < 1e-6);
        assert_eq!(fader_drag(1.9, 0.5), 2.);
        assert_eq!(fader_drag(0.1, -0.5), 0.);
    }

    #[test]
    fn a_step_up_never_jumps_over_unity() {
        assert_eq!(fader_step(0.95, 0.1), 1.);
        assert_eq!(fader_step(1., 0.1), 1.1);
        assert_eq!(fader_step(0.5, -0.02), 0.48);
    }

    #[test]
    fn the_wheel_speeds_up_and_waits_at_unity() {
        let mut wheel = Wheel::default();
        let mut volume = 0.5;
        let mut steps = Vec::new();
        for i in 0..7 {
            let next = wheel.turn(volume, -100., f64::from(i) * 50.);
            steps.push(((next - volume) * 100.).round() as i32);
            volume = next;
        }
        assert_eq!(steps, [1, 1, 1, 2, 2, 2, 3]);
        // Half a notch from a touchpad does nothing yet.
        assert_eq!(Wheel::default().turn(0.5, -20., 0.), 0.5);
        // After a pause it starts again at 1 %.
        assert_eq!(wheel.turn(volume, -100., 10_000.), fader_step(volume, 0.01));
    }

    #[test]
    fn a_fast_wheel_reaching_unity_starts_slow_again() {
        let mut wheel = Wheel::default();
        let mut volume = 0.9;
        let mut t = 0.;
        while volume < 1. {
            volume = wheel.turn(volume, -100., t);
            t += 30.;
        }
        assert_eq!(volume, 1.);
        assert_eq!(wheel.turn(volume, -100., t), 1.01);
    }
}
