//! The dyno's run (N8 of `tools/research-next/NEXT.md`,
//! `n8_handover_spec.json`; `tools/research-dyno/DYNO.md` 5.1): the
//! controller that drives the car on the rollers (`0x56E6E0`), its start
//! (`0x56D340`) and stop (`0x56E680`), and the scene's readiness poll
//! (`0x435950`, `0x603EB0` case 3). Pure: the wiring is `main.rs`'s.
//!
//! **The states** (`0x56E6E0`, each frame, the car's gear index as the
//! gearbox keeps it: 0 reverse, 1 neutral, 2 first):
//!
//! - 1: the target gear starts at 2. While the gear is not the target it is
//!   asked for with the throttle off; once it is, the throttle is full, and
//!   at 3000 rpm (`f32[0x79DB94]`) the target goes up one. At gear index 4
//!   (third) the state is 2.
//! - 2: throttle full; the rpm goes into a 20-sample moving average
//!   (`0x576970`); the run's progress is that mean over the limiter less 200
//!   (`0x56D440`, `f32[0x78AAAC]`); at a progress of exactly 1 the gearbox is
//!   asked for no gear (-1) and the state is 3.
//! - 3: no throttle, the brake on while the gear index is 3 or more; at a
//!   speed of exactly 0 the state is 4.
//! - 4: `0x56E680(1)`: the run ends.
//!
//! In every state but 0 each roller turns by its wheel's rate times the
//! frame (`angle -= rate * dt`), which `dyno::spin` is.

use crate::dyno;

/// `f32[0x79DB94]`: the rpm at which the target gear goes up.
pub const SHIFT_RPM: f32 = 3000.0;
/// `f32[0x78AAAC]`: what the limiter is lowered by for the progress.
pub const LIMITER_MARGIN: f32 = 200.0;
/// The average's length, `0x56E610`'s `0x579F20(0x14)`.
pub const AVERAGE_SAMPLES: usize = 20;

/// The moving average `0x576970` keeps (`0x579F20`, `0x5769D0`): a ring of
/// samples, their running sum and the mean after the last sample. A new
/// sample adds itself to the sum and takes the one it replaces off.
#[derive(Clone, Debug, PartialEq)]
pub struct Average {
    samples: [f32; AVERAGE_SAMPLES],
    /// How many samples have been given, up to the ring's size.
    count: u8,
    /// The next sample's place in the ring.
    index: u8,
    sum: f32,
    /// `+0xC`: the sum over the count, as the last sample left it.
    pub mean: f32,
}

impl Default for Average {
    fn default() -> Self {
        Self {
            samples: [0.0; AVERAGE_SAMPLES],
            count: 0,
            index: 0,
            sum: 0.0,
            mean: 0.0,
        }
    }
}

impl Average {
    /// `0x5769D0(value)`: every sample `value`, the count back to 0, the
    /// sum the size times `value`. The mean is left as it stood.
    pub fn reset(&mut self, value: f32) {
        self.samples = [value; AVERAGE_SAMPLES];
        self.count = 0;
        self.sum = AVERAGE_SAMPLES as f32 * value;
    }

    /// `0x576970(value)`.
    pub fn push(&mut self, value: f32) {
        if usize::from(self.count) < AVERAGE_SAMPLES {
            self.count += 1;
        }
        let at = usize::from(self.index);
        let added = value + self.sum;
        self.sum = added - self.samples[at];
        self.samples[at] = value;
        self.index += 1;
        self.mean = self.sum / f32::from(self.count);
        if usize::from(self.index) >= AVERAGE_SAMPLES {
            self.index = 0;
        }
    }
}

/// What the controller reads of the car each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Readout {
    /// `car + 0x434`: the gear index.
    pub gear: i32,
    /// `car + 0x440`: the engine's rpm.
    pub rpm: f32,
    /// The physics block's limiter (`+0x1F8`).
    pub limiter: f32,
    /// `car + 0x430`: the speed the car reads (the wheels', on rollers).
    pub speed: f32,
    /// `car + 0x330..0x33C`: each wheel's rate, radians a second.
    pub wheel_rates: [f32; 4],
}

/// What the controller asks of the car this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Command {
    /// `+0x20C` of the car's controls.
    pub throttle: f32,
    /// `+0x214`.
    pub brake: f32,
    /// The gear asked of the gearbox (`vtable + 0x28`): `Some(-1)` is no
    /// gear.
    pub gear: Option<i32>,
    /// The run's progress after this frame (`0x56D440`).
    pub progress: f32,
    /// Whether state 4 ended the run this frame (`0x56E680(1)`).
    pub ended: bool,
}

/// The run controller (`car + 0x1C -> + 0x1E0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// `+4`: 0 idle, 1 to 4 as above.
    pub state: u8,
    /// `+8`: the target gear of state 1.
    pub target: i32,
    average: Average,
    /// The four rollers' angles (`+0x100`, `+0x1D0`, `+0x2A0`, `+0x370`).
    pub angles: [f32; 4],
}

impl Default for Run {
    fn default() -> Self {
        Self {
            state: 0,
            target: 0,
            average: Average::default(),
            angles: [0.0; 4],
        }
    }
}

impl Run {
    /// `0x56D340`: a new run. State 1 asking for gear 2; the average
    /// cleared. The car side (the gear index 1, the wheel rates and the rpm
    /// at 0, the velocity setter at the zero vector, the mover) is the
    /// caller's. Returns the gear asked for.
    pub fn start(&mut self) -> i32 {
        self.average.reset(0.0);
        self.state = 1;
        self.target = 2;
        2
    }

    /// `0x56D440`: the progress, 0 to 1. In state 2 it counts only at gear
    /// index 4; in any other state it is the mean over the limiter less
    /// 200, when that is positive.
    pub fn progress(&self, gear: i32, limiter: f32) -> f32 {
        if self.state != 2 || gear == 4 {
            let fraction = self.average.mean / (limiter - LIMITER_MARGIN);
            if fraction > 0.0 {
                return fraction.min(1.0);
            }
        }
        0.0
    }

    /// `0x56E680(argument)`: false asks for the braking state (3); true
    /// ends the run. The ending's calls are the caller's (the mover back to
    /// 0, `0x5F6D50`, and for the player not an AI's controller `0x1C(0)`).
    pub fn stop(&mut self, end: bool) {
        self.state = if end { 0 } else { 3 };
    }

    /// `0x56E6E0(dt)`: one frame.
    pub fn step(&mut self, car: &Readout, dt: f32) -> Command {
        let mut command = Command {
            throttle: 0.0,
            brake: 0.0,
            gear: None,
            progress: 0.0,
            ended: false,
        };
        match self.state {
            1 => {
                if car.gear == 4 {
                    self.state = 2;
                } else if car.gear == self.target {
                    command.throttle = 1.0;
                    if car.rpm >= SHIFT_RPM {
                        self.target += 1;
                    }
                    self.average.push(0.0);
                } else {
                    command.gear = Some(self.target);
                }
            }
            2 => {
                command.throttle = 1.0;
                self.average.push(car.rpm);
                if self.progress(car.gear, car.limiter) == 1.0 {
                    command.gear = Some(-1);
                    self.state = 3;
                }
            }
            3 => {
                command.brake = if car.gear < 3 { 0.0 } else { 1.0 };
                if car.speed == 0.0 {
                    self.state = 4;
                }
            }
            4 => {
                self.stop(true);
                command.ended = true;
            }
            _ => {}
        }
        if self.state != 0 {
            for (angle, rate) in self.angles.iter_mut().zip(car.wheel_rates) {
                *angle = dyno::spin(*angle, rate, dt);
            }
        }
        command.progress = self.progress(car.gear, car.limiter);
        command
    }
}

/// What the rollers' run did, as the car read to the controller showed it
/// (ours). The original measures nothing of this run: its Results are the
/// model's (`dyno_setup`, `0x523330`), and the run only paces the Chart
/// (`0x56D440`) and says when they are stored. The meter is the log's, so a
/// device run shows the car the rollers drove: a final drive or an ECU
/// change moves its speed and its time at the limiter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    /// Seconds since the run's start.
    pub seconds: f32,
    /// When the car reached third gear (gear index 4, state 2's).
    pub third: Option<f32>,
    /// At the first frame of progress 1: the time, the car's speed (m/s)
    /// and its rpm.
    pub whole: Option<(f32, f32, f32)>,
    /// The highest speed (m/s) and rpm of the run.
    pub top_speed: f32,
    pub top_rpm: f32,
    /// When state 4 ended the run.
    pub ended: Option<f32>,
}

impl Meter {
    /// A frame of `dt` seconds: the car as the controller read it and what
    /// the controller made of it.
    pub fn sample(&mut self, dt: f32, car: &Readout, command: &Command) {
        self.seconds += dt;
        if car.gear == 4 && self.third.is_none() {
            self.third = Some(self.seconds);
        }
        if command.progress >= 1.0 && self.whole.is_none() {
            self.whole = Some((self.seconds, car.speed, car.rpm));
        }
        self.top_speed = self.top_speed.max(car.speed);
        self.top_rpm = self.top_rpm.max(car.rpm);
        if command.ended {
            self.ended = Some(self.seconds);
        }
    }

    /// The runlog's line.
    pub fn line(&self) -> String {
        let at =
            |seconds: Option<f32>| seconds.map_or("never".to_string(), |s| format!("{s:.2} s"));
        let whole = self
            .whole
            .map_or("progress 1 never".to_string(), |(s, v, rpm)| {
                format!("progress 1 at {s:.2} s, {:.1} km/h, {rpm:.0} rpm", v * 3.6)
            });
        format!(
            "rollers (ours, the physical run; the Results are the model's): third gear at {}, \
             {whole}, top {:.1} km/h {:.0} rpm, at rest at {}",
            at(self.third),
            self.top_speed * 3.6,
            self.top_rpm,
            at(self.ended)
        )
    }
}

/// What `0x56E680` leaves of a stop: the state and the calls it makes, in
/// the packet's words (`n8_handover_spec.json`, `dyno_stop`).
pub fn stop_calls(argument: bool, player_kind: i32, is_ai: bool) -> (u8, Vec<&'static str>) {
    if !argument {
        return (3, Vec::new());
    }
    let mut calls = vec!["5F46A0(car,0)", "5F6D50(car)"];
    if player_kind == 1 && !is_ai {
        calls.push("controllerVT1C(0)");
    }
    (0, calls)
}

/// `0x435950`: whether the scene is ready: a scene with no handle is,
/// a handle with no context is not, and a context is when its elapsed time
/// (`+0x2C`) is strictly past its end (`+0x34`): `fld [+0x2C]`,
/// `fld [+0x34]`, `fcompp`, `test ah, 5`, `jnp` ready (`0x435966` to
/// `0x435973`), so the end itself, as an unordered pair, reads not ready.
/// The lifecycle's own end is the same `>`. Until 2026-12-11 `>=`, after
/// the N8 packet's fixtures.
pub fn scene_ready(handle: u32, context_present: bool, elapsed: f32, cutoff: f32) -> bool {
    if handle == 0 {
        return true;
    }
    context_present && elapsed > cutoff
}

/// `0x603EB0` case 3 (`0x6040BF..0x6040EB`): in the dyno's race type (8) and
/// the modes 0 and 6, a ready scene issues `0x603630(0)`'s three events
/// (`(2, old state)`, `(1, new state)`, `(3, 0)`), then `0x601020(10, 0)`.
pub fn poll_events(mode: i32, race_type: i32, ready: bool, old_state: u32) -> Vec<(u32, u32)> {
    if !ready || race_type != 8 || mode == 5 || !matches!(mode, 0 | 6) {
        return Vec::new();
    }
    vec![(2, old_state), (1, 0), (3, 0), (10, 0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(gear: i32, rpm: f32, speed: f32) -> Readout {
        Readout {
            gear,
            rpm,
            limiter: 7000.0,
            speed,
            wheel_rates: [10.0, 10.0, 20.0, 20.0],
        }
    }

    /// The average as `0x576970` keeps it: the mean over what has been
    /// given until the ring is full, then over the last twenty.
    #[test]
    fn the_average_is_a_ring_of_twenty() {
        let mut average = Average::default();
        average.reset(0.0);
        average.push(10.0);
        assert_eq!(average.mean, 10.0);
        average.push(20.0);
        assert_eq!(average.mean, 15.0);
        for _ in 0..40 {
            average.push(100.0);
        }
        assert_eq!(average.mean, 100.0);
        // A reset leaves the mean and empties the ring.
        average.reset(0.0);
        assert_eq!(average.mean, 100.0);
        average.push(0.0);
        assert_eq!(average.mean, 0.0);
    }

    /// States 1 to 4 in order: the launch through the gears at 3000 rpm,
    /// the revving to the limiter, the braking and the end.
    #[test]
    fn the_run_goes_through_its_states() {
        let mut run = Run::default();
        assert_eq!(run.start(), 2);
        assert_eq!((run.state, run.target), (1, 2));
        // Neutral: first is asked for, the throttle off.
        let c = run.step(&car(1, 900.0, 0.0), 0.016);
        assert_eq!((c.throttle, c.gear), (0.0, Some(2)));
        // In first: full throttle; at 3000 rpm the target goes up.
        let c = run.step(&car(2, 2000.0, 0.0), 0.016);
        assert_eq!((c.throttle, c.gear, run.target), (1.0, None, 2));
        run.step(&car(2, 3000.0, 0.0), 0.016);
        assert_eq!(run.target, 3);
        let c = run.step(&car(2, 3000.0, 0.0), 0.016);
        assert_eq!((c.throttle, c.gear), (0.0, Some(3)));
        run.step(&car(3, 3500.0, 0.0), 0.016);
        assert_eq!(run.target, 4);
        // Third: state 2.
        run.step(&car(4, 3000.0, 0.0), 0.016);
        assert_eq!(run.state, 2);
        // The progress climbs with the mean and the state ends on 1.
        let mut last = 0.0;
        for i in 0..200 {
            let c = run.step(&car(4, (3000.0 + 100.0 * i as f32).min(7000.0), 0.0), 0.016);
            assert!(c.progress >= last);
            last = c.progress;
            assert_eq!(c.throttle, 1.0);
            if run.state == 3 {
                assert_eq!(c.gear, Some(-1));
                break;
            }
        }
        assert_eq!(run.state, 3);
        assert_eq!(last, 1.0);
        // Braking while the gear index is 3 or more, then not.
        let c = run.step(&car(4, 6000.0, 10.0), 0.016);
        assert_eq!((c.throttle, c.brake), (0.0, 1.0));
        let c = run.step(&car(1, 3000.0, 10.0), 0.016);
        assert_eq!(c.brake, 0.0);
        // At a speed of exactly 0 the state is 4, and the next frame ends.
        run.step(&car(1, 900.0, 0.0), 0.016);
        assert_eq!(run.state, 4);
        let c = run.step(&car(1, 900.0, 0.0), 0.016);
        assert!(c.ended);
        assert_eq!(run.state, 0);
    }

    /// The rollers turn by each wheel's rate in every state but 0.
    #[test]
    fn the_rollers_turn_with_the_wheels() {
        let mut run = Run::default();
        run.step(&car(1, 900.0, 0.0), 0.5);
        assert_eq!(run.angles, [0.0; 4]);
        run.start();
        run.step(&car(1, 900.0, 0.0), 0.5);
        assert_eq!(run.angles, [-5.0, -5.0, -10.0, -10.0]);
    }

    /// In state 2 the progress counts only at gear index 4; at any other
    /// state it is the mean over the limiter less 200.
    #[test]
    fn the_progress_follows_0x56d440() {
        let mut run = Run::default();
        run.start();
        run.state = 2;
        run.average.push(3400.0);
        assert_eq!(run.progress(4, 7000.0), 3400.0 / 6800.0);
        assert_eq!(run.progress(3, 7000.0), 0.0);
        run.state = 1;
        assert_eq!(run.progress(3, 7000.0), 3400.0 / 6800.0);
        run.average.reset(0.0);
        run.average.push(9000.0);
        assert_eq!(run.progress(3, 7000.0), 1.0);
        run.average.push(-9000.0);
        assert_eq!(run.progress(3, 7000.0), 0.0);
    }

    /// `0x435950` as the executable holds it: no handle (`[ecx+0x28]`) is
    /// ready; the context's elapsed `+0x2C` against its end `+0x34`, the
    /// end loaded last, `fcompp`, `test ah, 5`, `jnp` to ready: C0 alone,
    /// the end below the elapsed time. At the end itself, not ready.
    #[test]
    fn the_scene_is_ready_strictly_past_its_end() {
        assert!(scene_ready(0, false, 0.0, 1.0));
        assert!(!scene_ready(1, true, 1.0, 1.0));
        assert!(scene_ready(
            1,
            true,
            f32::from_bits(1.0f32.to_bits() + 1),
            1.0
        ));
        assert!(!scene_ready(1, false, 2.0, 1.0));
    }
}
