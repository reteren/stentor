/// Highest user volume: 200 %.
pub const MAX_VOLUME: f32 = 2.0;

/// Session volume of a boosted program. Not zero: zero silences the capture too (D-004).
pub const BOOST_SESSION_VOLUME: f32 = 0.001;

/// How to reach the requested volume.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumePlan {
    /// Volume to set on the program's own Windows session.
    pub session_volume: f32,
    /// Gain for the captured copy, or `None` when Windows alone is enough.
    pub boost_gain: Option<f32>,
}

/// Plans the volume of a program.
///
/// `user` is the slider (0..=2), `duck` the ducking factor (0..=1). Values out
/// of range are clamped; NaN counts as 1.0.
pub fn plan_volume(user: f32, duck: f32) -> VolumePlan {
    let volume = clamp_or_one(user, MAX_VOLUME) * clamp_or_one(duck, 1.0);
    if volume > 1.0 {
        VolumePlan { session_volume: BOOST_SESSION_VOLUME, boost_gain: Some(volume / BOOST_SESSION_VOLUME) }
    } else {
        VolumePlan { session_volume: volume, boost_gain: None }
    }
}

fn clamp_or_one(value: f32, max: f32) -> f32 {
    if value.is_nan() {
        1.0
    } else {
        value.clamp(0.0, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_to_100_percent_uses_the_session_volume() {
        assert_eq!(plan_volume(0.5, 1.0), VolumePlan { session_volume: 0.5, boost_gain: None });
        assert_eq!(plan_volume(1.0, 1.0), VolumePlan { session_volume: 1.0, boost_gain: None });
    }

    #[test]
    fn above_100_percent_boosts_the_captured_copy() {
        let plan = plan_volume(2.0, 1.0);
        assert_eq!(plan.session_volume, BOOST_SESSION_VOLUME);
        assert!((plan.boost_gain.unwrap() - 2000.0).abs() < 0.1);
    }

    #[test]
    fn ducking_below_100_percent_drops_the_boost() {
        assert_eq!(plan_volume(2.0, 0.25), VolumePlan { session_volume: 0.5, boost_gain: None });
    }

    #[test]
    fn out_of_range_input_is_clamped() {
        assert_eq!(plan_volume(9.0, 1.0), plan_volume(2.0, 1.0));
        assert_eq!(plan_volume(-1.0, 1.0).session_volume, 0.0);
        assert_eq!(plan_volume(1.0, 3.0), plan_volume(1.0, 1.0));
    }

    #[test]
    fn nan_counts_as_full_volume() {
        assert_eq!(plan_volume(f32::NAN, 1.0), plan_volume(1.0, 1.0));
        assert_eq!(plan_volume(0.5, f32::NAN), plan_volume(0.5, 1.0));
    }
}
