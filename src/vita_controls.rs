//! The pad: the stick's calibration, and the steering this runtime's own
//! tyre model takes. With the original's tyres on, the stick goes through
//! [`StickResponse`] only and on to the original's own curve and lock
//! (a pad's `human_steering`, `0x416BB0`; Pad steering Off, the wheel's
//! `car_tyre::steering_angle`, `0x4061C0`).

const BASE_STEERING_GAIN: f32 = 0.50;

/// A stick axis, 0 to 255 with 128 at rest, as -1 to 1 with nothing taken
/// off: [`StickResponse`] owns the dead zone.
pub fn stick_axis(value: u8) -> f32 {
    ((f32::from(value) - 128.0) / 127.0).clamp(-1.0, 1.0)
}

/// The calibration of a stick (ours; the original's pad has its own
/// driver's): nothing inside the dead zone, then an optional fine range at
/// the start of the travel that only reaches `fine_output`, then the rest of
/// the travel up to full. Travel is measured from the centre, so a dead zone
/// of 0.08 and a fine range of 0.20 at 0.05 make the first 8% nothing, 8 to
/// 20% up to 5%, and 20 to 100% the other 95%.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StickResponse {
    pub dead_zone: f32,
    /// Where the fine range ends, as stick travel; at or inside the dead zone
    /// there is none.
    pub fine_travel: f32,
    /// What the stick asks for at the end of the fine range.
    pub fine_output: f32,
}

impl Default for StickResponse {
    /// The dead zone the runtime has always had, 24 of 127, and no fine
    /// range: straight from the dead zone to full.
    fn default() -> Self {
        Self {
            dead_zone: 24.0 / 127.0,
            fine_travel: 0.0,
            fine_output: 0.05,
        }
    }
}

impl StickResponse {
    /// `raw` is [`stick_axis`]'s -1 to 1; the result is the same sign.
    pub fn apply(self, raw: f32) -> f32 {
        let travel = raw.abs().min(1.0);
        let dead = self.dead_zone.clamp(0.0, 0.9);
        if travel <= dead {
            return 0.0;
        }
        // To the end of the travel (ours): at 1 the fine range is
        // all of it, and the stick reaches its fine output at full.
        let fine = self.fine_travel.clamp(0.0, 1.0);
        let out = if fine > dead {
            let fine_output = self.fine_output.clamp(0.0, 1.0);
            if travel <= fine {
                fine_output * (travel - dead) / (fine - dead)
            } else {
                fine_output + (1.0 - fine_output) * (travel - fine) / (1.0 - fine)
            }
        } else {
            (travel - dead) / (1.0 - dead)
        };
        out.clamp(0.0, 1.0) * raw.signum()
    }
}

/// Gives the small Vita stick a calm centre without sacrificing the ability to
/// request a deliberate full-lock correction. The three ranges are continuous:
/// 0..40% -> 0..20%, 40..70% -> 20..55%, 70..100% -> 55..100%.
pub fn progressive_steering(raw: f32) -> f32 {
    let sign = raw.signum();
    let input = raw.abs().clamp(0.0, 1.0);
    let curved = if input <= 0.40 {
        input * 0.50
    } else if input <= 0.70 {
        0.20 + (input - 0.40) * (0.35 / 0.30)
    } else {
        0.55 + (input - 0.70) * (0.45 / 0.30)
    };
    sign * curved
}

/// Reduces available lock as speed rises. Values between the knots are blended
/// so neither acceleration nor braking can jerk the front wheels.
pub fn speed_steering_scale(speed_mps: f32) -> f32 {
    let speed_kmh = speed_mps.abs() * 3.6;
    if speed_kmh <= 50.0 {
        1.0 - speed_kmh / 50.0 * 0.20
    } else if speed_kmh <= 100.0 {
        0.80 - (speed_kmh - 50.0) / 50.0 * 0.20
    } else if speed_kmh <= 160.0 {
        0.60 - (speed_kmh - 100.0) / 60.0 * 0.175
    } else {
        0.425
    }
}

pub fn steering_target(raw: f32, speed_mps: f32) -> f32 {
    progressive_steering(raw) * BASE_STEERING_GAIN * speed_steering_scale(speed_mps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_old_dead_zone_then_straight() {
        let response = StickResponse::default();
        for value in [0u8, 40, 100, 104, 128, 152, 200, 255] {
            let old = {
                let delta = f32::from(value) - 128.0;
                if delta.abs() <= 24.0 {
                    0.0
                } else {
                    delta.signum() * ((delta.abs() - 24.0) / (127.0 - 24.0)).clamp(0.0, 1.0)
                }
            };
            let new = response.apply(stick_axis(value));
            assert!((old - new).abs() < 0.011, "{value}: {old} against {new}");
        }
    }

    #[test]
    fn a_fine_range_holds_the_first_of_the_travel_small() {
        let response = StickResponse {
            dead_zone: 0.08,
            fine_travel: 0.20,
            fine_output: 0.05,
        };
        assert_eq!(response.apply(0.05), 0.0);
        assert!((response.apply(0.20) - 0.05).abs() < 1e-6);
        assert!((response.apply(-0.14) + 0.025).abs() < 1e-6);
        assert!((response.apply(0.60) - (0.05 + 0.95 * 0.5)).abs() < 1e-6);
        assert!((response.apply(1.0) - 1.0).abs() < 1e-6);
        // Continuous and rising all the way.
        let mut last = 0.0;
        for step in 0..=100 {
            let value = response.apply(step as f32 / 100.0);
            assert!(value >= last - 1e-6, "falls at {step}");
            last = value;
        }
    }

    /// The break anywhere in the travel, to its end (ours): at 100%
    /// the fine range is the whole travel and full stick asks for its
    /// output; just short of it the last of the travel climbs to full.
    #[test]
    fn the_break_goes_to_the_end_of_the_travel() {
        let whole = StickResponse {
            dead_zone: 0.20,
            fine_travel: 1.0,
            fine_output: 0.60,
        };
        assert!((whole.apply(1.0) - 0.60).abs() < 1e-6);
        assert!((whole.apply(0.60) - 0.30).abs() < 1e-6);
        assert!(whole.apply(0.6).is_finite());
        let late = StickResponse {
            fine_travel: 0.98,
            ..whole
        };
        assert!((late.apply(1.0) - 1.0).abs() < 1e-6);
        assert!(late.apply(0.99) > 0.60 && late.apply(0.99) < 1.0);
    }

    #[test]
    fn progressive_curve_is_continuous_and_symmetric() {
        assert!((progressive_steering(0.40) - 0.20).abs() < 0.0001);
        assert!((progressive_steering(0.70) - 0.55).abs() < 0.0001);
        assert!((progressive_steering(1.00) - 1.00).abs() < 0.0001);
        assert!((progressive_steering(-0.70) + 0.55).abs() < 0.0001);
    }

    #[test]
    fn steering_authority_falls_with_speed() {
        let low = steering_target(1.0, 0.0);
        let medium = steering_target(1.0, 100.0 / 3.6);
        let high = steering_target(1.0, 160.0 / 3.6);
        assert!((low - 0.50).abs() < 0.0001);
        assert!((medium - 0.30).abs() < 0.0001);
        assert!((high - 0.2125).abs() < 0.0001);
        assert!(low > medium && medium > high);
    }
}
