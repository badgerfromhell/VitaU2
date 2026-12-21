//! A standing start measured for the run log (item 152, ours): the cars'
//! pace and the launch's wheelspin, read on the device as the dyno's
//! results read them on the PC.
//!
//! The car at rest (under 1 km/h) arms it; the throttle past half starts
//! it (the caller hands it none while a race's countdown holds the car, so
//! a start is timed from the go); a lift under half, or the car stopping
//! again, drops it; 100 km/h ends
//! it with the time to 60 and to 100, how long any wheel slipped past
//! 2 m/s (the threshold the item's runs 0087 and 0107 were compared by) and
//! the most it slipped.

/// The speed the car counts as at rest, km/h.
pub const REST: f32 = 1.0;
/// The throttle a launch is held at.
pub const THROTTLE: f32 = 0.5;
/// A wheel's slip counted as spinning, m/s.
pub const SPIN: f32 = 2.0;

/// One launch, at its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    pub to_60: f32,
    pub to_100: f32,
    /// Seconds any wheel slipped past [`SPIN`].
    pub spinning: f32,
    /// The most a wheel slipped, m/s.
    pub peak: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Idle,
    Armed,
    Running {
        seconds: f32,
        to_60: Option<f32>,
        spinning: f32,
        peak: f32,
    },
}

/// The measure, stepped each frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timer {
    state: State,
}

impl Timer {
    /// One frame of `dt` seconds at `speed` km/h, the throttle 0 to 1 and the
    /// most slip of any wheel, m/s. A launch that reaches 100 km/h this frame
    /// is returned.
    pub fn step(&mut self, dt: f32, speed: f32, throttle: f32, slip: f32) -> Option<Launch> {
        let slip = slip.abs();
        match &mut self.state {
            State::Idle => {
                if speed < REST {
                    self.state = State::Armed;
                }
                None
            }
            State::Armed => {
                if speed >= REST && throttle < THROTTLE {
                    self.state = State::Idle;
                } else if throttle >= THROTTLE {
                    self.state = State::Running {
                        seconds: 0.0,
                        to_60: None,
                        spinning: 0.0,
                        peak: slip,
                    };
                }
                None
            }
            State::Running {
                seconds,
                to_60,
                spinning,
                peak,
            } => {
                if throttle < THROTTLE {
                    self.state = if speed < REST {
                        State::Armed
                    } else {
                        State::Idle
                    };
                    return None;
                }
                *seconds += dt;
                if slip > SPIN {
                    *spinning += dt;
                }
                *peak = peak.max(slip);
                if to_60.is_none() && speed >= 60.0 {
                    *to_60 = Some(*seconds);
                }
                if speed >= 100.0 {
                    let launch = Launch {
                        to_60: to_60.unwrap_or(*seconds),
                        to_100: *seconds,
                        spinning: *spinning,
                        peak: *peak,
                    };
                    self.state = State::Idle;
                    return Some(launch);
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A steady 10 km/h a second gain from rest: 6 s to 60, 10 s to 100, the
    /// wheels past 2 m/s for the first 2 s.
    #[test]
    fn a_standing_start_is_timed() {
        let mut timer = Timer::default();
        let dt = 0.01;
        assert_eq!(timer.step(dt, 0.0, 0.0, 0.0), None);
        let mut speed = 0.0f32;
        let mut done = None;
        for frame in 0..2000 {
            let slip = if frame < 200 { 5.0 } else { 0.5 };
            if let Some(launch) = timer.step(dt, speed, 1.0, slip) {
                done = Some(launch);
                break;
            }
            speed += 10.0 * dt;
        }
        let launch = done.expect("timed");
        assert!((launch.to_60 - 6.0).abs() < 0.05, "{launch:?}");
        assert!((launch.to_100 - 10.0).abs() < 0.05, "{launch:?}");
        assert!((launch.spinning - 2.0).abs() < 0.05, "{launch:?}");
        assert_eq!(launch.peak, 5.0);
    }

    /// A lift drops the launch; a rolling start is never timed.
    #[test]
    fn a_lift_or_a_rolling_start_is_not_a_launch() {
        let mut timer = Timer::default();
        timer.step(0.1, 0.0, 0.0, 0.0);
        timer.step(0.1, 0.0, 1.0, 0.0);
        timer.step(0.1, 30.0, 0.2, 0.0);
        assert_eq!(timer.step(0.1, 100.0, 1.0, 0.0), None);
        let mut rolling = Timer::default();
        assert_eq!(rolling.step(0.1, 50.0, 1.0, 0.0), None);
        assert_eq!(rolling.step(0.1, 100.0, 1.0, 0.0), None);
    }
}
