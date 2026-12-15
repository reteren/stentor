//! Level meter of a program: where the bar and its peak marker stand.

use std::time::Duration;

/// Quieter sound leaves the meter empty.
pub const METER_FLOOR_DB: f32 = -54.0;
/// How fast the bar and the peak marker fall.
pub const RELEASE_DB_PER_SECOND: f32 = 24.0;
/// How long the peak marker stays before it falls.
pub const PEAK_HOLD: Duration = Duration::from_millis(1200);

/// Linear amplitude, which may be above 1, as a position on a dB scale:
/// `METER_FLOOR_DB` and below are 0, 0 dBFS and above are 1.
pub fn meter_position(amplitude: f32) -> f32 {
    if !amplitude.is_finite() || amplitude <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * amplitude.log10();
    ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0)
}

/// What the meter shows, both as positions in 0..=1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MeterReading {
    pub level: f32,
    pub peak: f32,
}

/// Movement of one meter: the bar jumps up at once and falls slowly, the peak
/// marker waits at the loudest point and then falls at the same speed.
#[derive(Debug, Clone, Default)]
pub struct Ballistics {
    reading: MeterReading,
    /// Time the peak marker still waits.
    hold: Duration,
}

impl Ballistics {
    /// `amplitude` is the loudest sound since the last tick, `passed` the time
    /// since then.
    pub fn tick(&mut self, amplitude: f32, passed: Duration) -> MeterReading {
        let fall = passed.as_secs_f32() * RELEASE_DB_PER_SECOND / -METER_FLOOR_DB;
        let target = meter_position(amplitude);
        let level = target.max(self.reading.level - fall).max(0.0);

        let peak = if level >= self.reading.peak {
            self.hold = PEAK_HOLD;
            level
        } else if passed <= self.hold {
            self.hold -= passed;
            self.reading.peak
        } else {
            // Only the time after the hold counts for the fall.
            let falling = (passed - self.hold).as_secs_f32() * RELEASE_DB_PER_SECOND / -METER_FLOOR_DB;
            self.hold = Duration::ZERO;
            (self.reading.peak - falling).max(level)
        };
        self.reading = MeterReading { level, peak };
        self.reading
    }

    pub fn reading(&self) -> MeterReading {
        self.reading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(33);

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /// Position of a sound `db` decibels below full scale.
    fn at_db(db: f32) -> f32 {
        (db - METER_FLOOR_DB) / -METER_FLOOR_DB
    }

    #[test]
    fn position_is_on_a_db_scale() {
        assert_eq!(meter_position(1.0), 1.0);
        assert_eq!(meter_position(2.0), 1.0);
        assert!(near(meter_position(0.5), at_db(-6.0206)));
        assert!(near(meter_position(10f32.powf(-27.0 / 20.0)), 0.5));
        assert_eq!(meter_position(10f32.powf(-54.0 / 20.0)), 0.0);
        assert_eq!(meter_position(1e-6), 0.0);
        assert_eq!(meter_position(0.0), 0.0);
        assert_eq!(meter_position(-0.5), 0.0);
        assert_eq!(meter_position(f32::NAN), 0.0);
        assert_eq!(meter_position(f32::INFINITY), 0.0);
    }

    #[test]
    fn bar_jumps_up_at_once() {
        let mut meter = Ballistics::default();
        let reading = meter.tick(1.0, TICK);
        assert_eq!(reading, MeterReading { level: 1.0, peak: 1.0 });
    }

    #[test]
    fn bar_falls_24_db_per_second() {
        let mut meter = Ballistics::default();
        meter.tick(1.0, TICK);
        let reading = meter.tick(0.0, ms(500));
        assert!(near(reading.level, at_db(-12.0)), "{reading:?}");
        // A quieter sound that is still above the falling bar lifts it.
        let reading = meter.tick(0.5, TICK);
        assert!(near(reading.level, at_db(-6.0206)), "{reading:?}");
    }

    #[test]
    fn peak_holds_then_falls_at_the_same_speed() {
        let mut meter = Ballistics::default();
        meter.tick(1.0, TICK);
        let reading = meter.tick(0.0, ms(1100));
        assert_eq!(reading.peak, 1.0);
        // 100 ms more hold, then 400 ms of fall.
        let reading = meter.tick(0.0, ms(500));
        assert!(near(reading.peak, at_db(-9.6)), "{reading:?}");
        let reading = meter.tick(0.0, ms(250));
        assert!(near(reading.peak, at_db(-15.6)), "{reading:?}");
    }

    #[test]
    fn a_new_peak_starts_the_hold_again() {
        let mut meter = Ballistics::default();
        meter.tick(0.5, TICK);
        meter.tick(0.0, ms(1000));
        meter.tick(1.0, TICK);
        let reading = meter.tick(0.0, ms(1150));
        assert_eq!(reading.peak, 1.0);
    }

    #[test]
    fn peak_never_falls_below_the_bar() {
        let mut meter = Ballistics::default();
        meter.tick(1.0, TICK);
        for _ in 0..200 {
            let reading = meter.tick(0.25, TICK);
            assert!(reading.peak >= reading.level, "{reading:?}");
        }
        assert!(near(meter.reading().peak, meter_position(0.25)));
    }

    #[test]
    fn silence_empties_the_meter() {
        let mut meter = Ballistics::default();
        meter.tick(1.0, TICK);
        let mut ticks = 0;
        while meter.tick(0.0, TICK) != MeterReading::default() {
            ticks += 1;
            assert!(ticks < 200, "{:?}", meter.reading());
        }
        // 54 dB at 24 dB/s plus the hold, in 33 ms ticks.
        let took = TICK * (ticks + 1);
        assert!(took >= ms(3400) && took <= ms(3500), "{took:?}");
    }
}
