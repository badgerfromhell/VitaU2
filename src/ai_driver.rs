//! An opponent's driver (item 160, S2 of
//! `tools/research-opponents/OPPONENTS.md`): the shared driver's frame
//! (`0x421030` .. `0x422094`, R4 in `tools/research-races/RACES.md`) with
//! `ai_steering`'s steering: the speed law (`0x41D8D0`, `0x4057C0`), the
//! gear's latch, the contact override (`0x42175D`), the slew and the late
//! outputs (`0x421EC1`).
//!
//! **The speed law** keeps three filters of four (the speed's error, the
//! driven wheels' signed slip and their lateral slip). Under 5 m/s of
//! target it is on or off; up to `0x784478` m/s, or for the drift's
//! participant, linear by the control mode's accel or decel coefficients;
//! above, adaptive (`0x4182C0` on the speed filter). Its command slews by
//! the speed's curve, is capped by the slip's traction coefficients, a
//! lateral slip or a hard steering rate, and a drift's angle, and splits
//! into gas or brake. **The gear law** (`0x4218E4`) latches forward or
//! reverse by the target's sign and the speed, and outside the latch brakes
//! at 0.9 with the steering negated. **The late outputs** hold the race's
//! stage 3 (full gas and brake), a disabled driver, the boost latch, the
//! pulse that brakes with the handbrake, and the forced frame.
//!
//! The arithmetic follows the research's transliteration
//! (`r4_longitudinal_vectors.py`, `r4_actuator_vectors.py`,
//! `r4_shared_frame_vectors.py`).

use crate::ai_driver_tables as t;
use crate::ai_steering::{
    clamp, f32w, uniform, xy, Adaptation, Adaptive, Frame, History, Steered, Steering,
};

/// `0x43C2B0`'s polynomial sine of an angle word.
pub fn sine16(angle: i64) -> f64 {
    let mut x = (angle & 0xFFFF) as f64 * f64::from(t::WORD_TO_RADIANS);
    let mut sign = f64::from(t::ONE);
    if x >= f64::from(t::SINE_WRAP) {
        x -= f64::from(t::SINE_WRAP_STEP);
    } else if x >= f64::from(t::HALF_PI) {
        x -= f64::from(t::SINE_HALF_STEP);
        sign = f64::from(t::MINUS_ONE);
    }
    let x2 = x * x;
    let x3 = x2 * x;
    let x5 = x3 * x2;
    let x7 = x5 * x2;
    ((x - x3 * f64::from(t::SINE_C3) + x5 * f64::from(t::SINE_C5) - x7 * f64::from(t::SINE_C7))
        + x7 * x2 * f64::from(t::SINE_C9))
        * sign
}

/// The sine of radians through the word (`0x78423C`).
pub fn sine_radians(radians: f64) -> f64 {
    sine16((f64::from(radians as f32) * f64::from(t::RADIANS_TO_WORD)).trunc() as i64)
}

/// `0x43C570`: a velocity's heading word, by the arctangent table, as the
/// slip angle reads it. The target point's and the velocity's words for the
/// steering's errors are `0x43E6D0`'s, by the arcsine
/// (`ai_planner::heading16`).
pub fn velocity_heading(x: f32, y: f32) -> u16 {
    let signs = u8::from(x < 0.0) ^ if y < 0.0 { 3 } else { 0 };
    let (x, y) = (f64::from(x.abs()), f64::from(y.abs()));
    // `0x786DB8 * a / b`, left to right, as the instructions take it.
    let index = |a: f64, b: f64| {
        let at = -((f64::from(t::ATAN_SCALE) * a / b).trunc() as i64);
        i64::from(t::ATAN[at.clamp(0, 256) as usize]) * 32
    };
    let angle = if x > y {
        index(y, x)
    } else if y > x {
        0x4000 - index(x, y)
    } else if x != 0.0 {
        0x2000
    } else {
        0
    };
    (match signs {
        0 => angle,
        3 => -angle,
        1 => 0x8000 - angle,
        _ => 0x8000 + angle,
    } & 0xFFFF) as u16
}

/// `0x591DE0`: the slip angle, the heading less the velocity's, none under
/// `0x7A1824` m/s forward.
pub fn slip_angle(forward_speed: f32, heading: i64, vx: f32, vy: f32) -> f32 {
    if forward_speed < t::SLIP_MIN_SPEED {
        return 0.0;
    }
    let word = (heading - i64::from(velocity_heading(vx, vy))) & 0xFFFF;
    let mut angle = (word as f64 * f64::from(t::WORD_TO_RADIANS)) as f32;
    if angle > t::SLIP_WRAP {
        angle = (f64::from(angle) - f64::from(t::TAU)) as f32;
    }
    angle
}

/// Seconds from `start` to `now` as the original takes them: the ticks
/// subtracted in 32 bits, read signed, times the tick (`0x784268`, N57b
/// B14: `0x410066`, `0x421911`).
pub fn elapsed(now: u32, start: u32) -> f64 {
    f64::from(now.wrapping_sub(start) as i32) * f64::from(t::TICK_SECONDS)
}

/// The speed law's traction gate (`0x410040`, `0x41D8D0`'s): off for a
/// disabled driver (`+0x254`), a traffic descriptor, a car whose child
/// (`+0x1C`) has its signed short `+0x10` set (a racer with its result), or
/// in the race's first four seconds from its start tick (`0x890118`'s `+4`)
/// while the slip angle lies within five degrees.
pub fn traction_gate(
    disabled: bool,
    descriptor_type: u8,
    child_short: i32,
    start_tick: u32,
    tick: u32,
    angle: f64,
) -> bool {
    let early = start_tick == 0
        || start_tick == 0x7FFF_FFFF
        || elapsed(tick, start_tick) <= f64::from(t::EARLY_SECONDS);
    let low = f64::from(t::TRACTION_ANGLE) * f64::from(t::NEG_RADIANS_PER_DEGREE);
    let high = f32w(f64::from(t::TRACTION_ANGLE) * f64::from(t::RADIANS_PER_DEGREE));
    let outside = angle != clamp(angle, low, high);
    !(disabled || descriptor_type == 3 || (early && !outside) || child_short != 0)
}

/// The driven wheels' slips (`0x4057C0`): each wheel's longitudinal and
/// lateral slip over 4 m/s summed, the signed sum by the direction.
pub fn wheel_slip(pairs: &[(f32, f32); 4], forward_speed: f32) -> (f32, f32) {
    let mut signed = 0.0f64;
    let mut lateral = 0.0f64;
    for &(x, y) in pairs {
        if f64::from(x).abs() > 4.0 {
            signed += f64::from(x);
        }
        if f64::from(y).abs() > 4.0 {
            lateral += f64::from(y.abs());
        }
    }
    let signed = if forward_speed < 0.0 { -signed } else { signed };
    (signed as f32, lateral as f32)
}

/// A point in the car's ground frame, from its velocity's direction or, at
/// a crawl, its heading (the contact override's `local_x`).
///
/// As the original's `0x591FC0`: the rows (right, forward, up) from
/// `0x591DE0`, transposed twice (`0x43C9D0` at `0x591FD7` and `0x592004`,
/// in place the second time) and the point multiplied as a row
/// (`0x43C9C0`, `0x441000`), so out = d.x * row0 + d.y * row1, not each
/// row's dot. Only a car facing along y reads its own frame: one facing
/// along x reads both axes negated, a contact ahead as behind, so Get
/// Unstuck's classes (`0x402A40`) take a wall ahead of it for one at its
/// back (read 2026-12-11, kept as the original's).
pub fn contact_local(
    velocity: [f32; 3],
    forward_speed: f32,
    heading: i64,
    point: [f32; 2],
    position: [f32; 2],
) -> [f32; 2] {
    let v = velocity.map(|x| if forward_speed < 0.0 { -x } else { x });
    let length2: f64 = v.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
    let (first, second) = if length2 > 1.0 {
        ([v[1], -v[0], 0.0], [v[0], v[1], 0.0])
    } else {
        let (sine, cosine) = (sine16(heading) as f32, sine16(heading + 0x4000) as f32);
        ([sine, -cosine, 0.0], [cosine, sine, 0.0])
    };
    let unit = |v: [f32; 3]| {
        let length = v
            .iter()
            .map(|&x| f64::from(x) * f64::from(x))
            .sum::<f64>()
            .sqrt();
        if length != 0.0 {
            v.map(|x| (f64::from(x) / length) as f32)
        } else {
            [1.0, 0.0, 0.0]
        }
    };
    let cross = |a: [f32; 3], b: [f32; 3]| {
        let (a, b) = (a.map(f64::from), b.map(f64::from));
        [
            (a[1] * b[2] - a[2] * b[1]) as f32,
            (a[2] * b[0] - a[0] * b[2]) as f32,
            (a[0] * b[1] - a[1] * b[0]) as f32,
        ]
    };
    let row0 = unit(first);
    let row2 = unit(cross(row0, second));
    let row1 = cross(row2, row0);
    let delta = [
        (f64::from(point[0]) - f64::from(position[0])) as f32,
        (f64::from(point[1]) - f64::from(position[1])) as f32,
        0.0,
    ];
    let rows = [row0, row1, row2];
    let out = |i: usize| {
        let mut sum = 0.0f64;
        for (row, &d) in rows.iter().zip(&delta) {
            sum += f64::from(row[i]) * f64::from(d);
        }
        sum as f32
    };
    [out(0), out(1)]
}

/// The contact override's inputs (`0x42175D`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    /// Seconds since the contact began and since it ended.
    pub start_age: f64,
    pub end_age: f64,
    /// Against another car (`0x592C60`, any car, traffic's included), and
    /// that car's speed (`+0x430`, `0x421810`).
    pub car_pair: bool,
    pub other_speed: f64,
    /// Against a wall (`0x5A0160` at `0x421895`): the world's type-3 body
    /// whose normal's height is under 0.1, an upright face. Not a traffic
    /// car, which is a `car_pair` with its own speed.
    pub type3_slow: bool,
    /// The touch's side, from [`contact_local`].
    pub local_x: f64,
}

/// The steering the contact asks for, if it qualifies: away from the touch,
/// growing over `0x783948` s to the speed's range.
pub fn contact_override(contact: &Contact, speed: f32) -> Option<f32> {
    let (start, end) = (contact.start_age, contact.end_age);
    let mut qualifies = end < f64::from(t::CONTACT_END) && start > f64::from(t::CONTACT_START);
    qualifies = qualifies
        && if contact.car_pair {
            contact.other_speed < f64::from(t::CONTACT_SPEED) * f64::from(t::CONTACT_SPEED_SCALE)
        } else {
            contact.type3_slow
        };
    if !qualifies {
        return None;
    }
    let ramp = ((start - f64::from(t::CONTACT_START)) / f64::from(t::CONTACT_RAMP)).min(1.0);
    let angle = uniform(&t::SLEW_SPEED_RANGE, speed) * f64::from(t::RADIANS_PER_DEGREE) * ramp;
    Some(
        (if contact.local_x <= 0.0 {
            -angle
        } else {
            angle
        }) as f32,
    )
}

/// The speed filter's adaptive object (`0x41D8D0`'s, a `History(4, 4, 30)`
/// beside it).
#[derive(Clone, Debug, PartialEq)]
pub struct SpeedAdaptive {
    pub adaptive: Adaptive,
    pub filter: History,
}

impl Default for SpeedAdaptive {
    fn default() -> Self {
        Self {
            adaptive: Adaptive::default(),
            filter: History::new(4, 4, 30.0),
        }
    }
}

impl SpeedAdaptive {
    pub fn inputs(&self) -> [f64; 3] {
        [
            f64::from(self.filter.error),
            self.filter.normalized(),
            f64::from(self.filter.rate.mean),
        ]
    }

    fn speed_update(
        &mut self,
        target: f32,
        speed: f32,
        curve: f32,
        dt: f32,
        reset: u8,
        tick: u32,
    ) -> Adaptation {
        self.filter.update(
            f64::from(speed) - f64::from(target),
            dt,
            reset == 1 || reset == 3,
            reset == 2 || reset == 3,
        );
        let error = f64::from(self.filter.rate.mean) - f64::from(curve);
        let inputs = self.inputs();
        self.adaptive
            .update(inputs, error, dt, f64::from(target), tick)
    }
}

/// Which way the speed law decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedBranch {
    /// Under 5 m/s of target: on or off.
    LowTarget,
    Linear,
    Adaptive,
}

/// The speed law's state (`0x41D8D0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Longitudinal {
    /// The pace by difficulty (`0x783A28`: 0.93, 0.97, 1, 1).
    pub pace: f32,
    pub gas: f32,
    pub brake: f32,
    pub previous_target: f32,
    pub speed: History,
    pub slip: History,
    pub lateral: History,
    pub adaptive: SpeedAdaptive,
}

impl Longitudinal {
    pub fn new(pace: f32) -> Self {
        let mut speed = History::new(4, 4, 30.0);
        // `0x425D8E`: the constructor's `0x57A010(0)`.
        speed.reset(0.0, true);
        Self {
            pace,
            gas: 0.0,
            brake: 0.0,
            previous_target: 0.0,
            speed,
            slip: History::new(4, 4, 30.0),
            lateral: History::new(4, 4, 30.0),
            adaptive: SpeedAdaptive::default(),
        }
    }
}

/// One frame's inputs to the speed law.
#[derive(Clone, Copy, Debug)]
pub struct SpeedInput {
    pub target: f32,
    pub speed: f32,
    pub dt: f32,
    pub tick: u32,
    pub mode: usize,
    pub forced: bool,
    pub descriptor_type: u8,
    pub drag: bool,
    /// The drift's alternative driver or a drift.
    pub special: bool,
    /// A race participant (`child`).
    pub child: bool,
    pub traction: bool,
    pub pairs: [(f32, f32); 4],
    pub forward_speed: f32,
    /// The steering's third adaptive input.
    pub steering_input2: f32,
    /// The drift's angle (the slip), radians.
    pub angle: f32,
}

/// What one speed-law frame did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeedLaw {
    pub branch: SpeedBranch,
    pub delta: f32,
    pub slew_step: f32,
    pub command: f32,
    pub cap: f32,
    pub decel: bool,
    pub reset: u8,
    pub curve: f32,
    pub adaptation: Option<Adaptation>,
    pub gas: f32,
    pub brake: f32,
}

impl Longitudinal {
    /// One frame; `preupdated` when the shared frame has already fed the
    /// three filters.
    pub fn frame(&mut self, input: &SpeedInput, preupdated: bool) -> SpeedLaw {
        let (target, speed, dt) = (input.target, input.speed, input.dt);
        let goal = target.abs();
        if !preupdated {
            let (signed, lateral) = wheel_slip(&input.pairs, input.forward_speed);
            self.slip.update(f64::from(signed), dt, false, false);
            self.lateral.update(f64::from(lateral), dt, false, false);
            self.speed
                .update(f64::from(goal) - f64::from(speed), dt, false, false);
        }
        let mut law = SpeedLaw {
            branch: SpeedBranch::LowTarget,
            delta: 0.0,
            slew_step: 0.0,
            command: 0.0,
            cap: 1.0,
            decel: false,
            reset: 0,
            curve: 0.0,
            adaptation: None,
            gas: 0.0,
            brake: 0.0,
        };
        let (gas, brake);
        if !input.forced && f64::from(goal) < f64::from(t::LOW_TARGET) {
            let d = f64::from(goal) - f64::from(speed);
            (gas, brake) = if d.abs() <= 1.0 {
                (0.0, 0.0)
            } else if d > 0.0 {
                (1.0, 0.0)
            } else {
                (0.0, 1.0)
            };
            law.command = (gas - brake) as f32;
        } else {
            let linear = f64::from(goal) <= f64::from(t::LINEAR_TARGET)
                || input.descriptor_type == 3
                || (!input.drag && input.special && input.child);
            let (delta, bounds);
            if linear {
                law.branch = SpeedBranch::Linear;
                let values = [
                    f64::from(self.speed.error),
                    self.speed.normalized(),
                    clamp(f64::from(self.speed.rate.mean), -10.0, 10.0),
                ];
                law.decel = f64::from(speed) >= f64::from(goal) + f64::from(t::DECEL_MARGIN);
                let rows = if law.decel {
                    [&t::DECEL_ERROR, &t::DECEL_HISTORY, &t::DECEL_RATE]
                } else {
                    [&t::ACCEL_ERROR, &t::ACCEL_HISTORY, &t::ACCEL_RATE]
                };
                let mut sum = 0.0f64;
                for (value, row) in values.iter().zip(rows) {
                    sum += value * f64::from(row[input.mode]);
                }
                delta = sum as f32;
                bounds = if law.decel {
                    (-1.0, 0.0)
                } else {
                    (0.0, f64::from(self.pace))
                };
            } else {
                law.branch = SpeedBranch::Adaptive;
                let p = t::SPEED_PARAMETERS;
                let b = &mut self.adaptive;
                b.adaptive.period = t::ADAPTIVE_PERIOD;
                b.adaptive.thresholds = [t::SPEED_THRESHOLD; 3];
                b.adaptive.gains = [p[0], p[1], p[2]];
                b.adaptive.coefficient_bounds = [[p[4], p[3]], [p[6], p[5]], [p[8], p[7]]];
                b.adaptive.bounds[2] = [-t::SPEED_RATE_BOUND, t::SPEED_RATE_BOUND];
                law.reset =
                    u8::from((f64::from(target) - f64::from(self.previous_target)).abs() > 1.0);
                law.curve = xy(
                    &t::SPEED_ERROR_CURVE,
                    (f64::from(speed) - f64::from(goal)) as f32,
                ) as f32;
                law.adaptation =
                    Some(b.speed_update(goal, speed, law.curve, dt, law.reset, input.tick));
                if speed < t::SPEED_SLOW {
                    b.adaptive.weights = [p[11], p[12], p[13]];
                }
                delta = b.adaptive.output(b.inputs()) as f32;
                bounds = (-1.0, 1.0);
            }
            law.delta = delta;
            law.slew_step = (sample_wide(speed) * f64::from(dt)) as f32;
            let step = f64::from(law.slew_step);
            law.command = clamp(
                f64::from(self.gas) - f64::from(self.brake) + clamp(f64::from(delta), -step, step),
                bounds.0,
                bounds.1,
            ) as f32;
            let mut cap = 1.0f64;
            if input.traction {
                let coefficients = if law.command < 0.0 {
                    &t::TRACTION_NEGATIVE
                } else {
                    &t::TRACTION_POSITIVE
                };
                let state = [
                    f64::from(self.slip.error),
                    self.slip.normalized(),
                    f64::from(self.slip.rate.mean),
                ];
                let mut sum = 0.0f64;
                for (a, b) in coefficients.iter().zip(state) {
                    sum += f64::from(*a) * b;
                }
                cap = f32w(1.0 + sum).max(0.0);
            }
            let discarded = u8::from(self.lateral.error > t::LATERAL_LIMIT)
                + u8::from(f64::from(input.steering_input2).abs() > f64::from(t::RATE_LIMIT));
            if discarded != 0 {
                cap = f64::from(t::DISCARDED_CAP);
            }
            if !input.drag && input.special && input.child {
                let wave = sine_radians(f32w(2.0 * f64::from(input.angle) + f64::from(t::HALF_PI)));
                cap = f32w((1.0 + wave) * cap * f64::from(t::SPECIAL_CAP));
            }
            law.cap = cap as f32;
            let command = f64::from(law.command);
            (gas, brake) = if command >= 0.0 {
                (command.min(cap), 0.0)
            } else {
                (0.0, (-command).min(cap))
            };
        }
        self.gas = clamp(gas, 0.0, f64::from(self.pace)) as f32;
        self.brake = clamp(brake, 0.0, 1.0) as f32;
        self.previous_target = target;
        law.gas = self.gas;
        law.brake = self.brake;
        law
    }
}

/// The pedal slew's curve (`0x7E9D10`) at the speed, its parameter stored.
fn sample_wide(speed: f32) -> f64 {
    uniform(&t::SPEED_SLEW, speed)
}

/// The gear law (`0x4218E4`): which way the car means to go and whether
/// the speed law runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gear {
    pub latch: bool,
    pub run_speed_law: bool,
    pub reset_speed_history: bool,
    pub negate_steering: bool,
    pub selector: i32,
    pub fallback_gas: f32,
    pub fallback_brake: f32,
}

pub fn gear(target: f32, signed_speed: f32, mut latch: bool, contact: bool, forced: bool) -> Gear {
    let (target, speed) = (f64::from(target), f64::from(signed_speed));
    let still = f64::from(t::GEAR_STILL);
    let reverse = f64::from(t::GEAR_REVERSE);
    let mut g = Gear {
        latch,
        run_speed_law: false,
        reset_speed_history: false,
        negate_steering: false,
        selector: -1,
        fallback_gas: 0.0,
        fallback_brake: 0.0,
    };
    if !contact && !forced {
        g.reset_speed_history = true;
        g.fallback_gas = 1.0;
    } else if target.abs() < still {
        g.reset_speed_history = true;
        g.fallback_brake = 1.0;
    } else if target > 0.0 {
        if speed <= -(reverse + still) {
            latch = false;
        } else if speed > f64::from(t::GEAR_FORWARD) {
            latch = true;
        }
        if latch {
            g.run_speed_law = true;
        } else {
            g.reset_speed_history = true;
            g.negate_steering = true;
            g.fallback_brake = 0.9;
        }
    } else {
        if speed > reverse + still {
            latch = false;
        } else if speed < still {
            latch = true;
        }
        if latch {
            g.run_speed_law = true;
            g.negate_steering = true;
            g.selector = 0;
        } else {
            g.reset_speed_history = true;
            g.fallback_brake = 0.9;
        }
    }
    g.latch = latch;
    g.run_speed_law |= forced;
    g
}

/// The late outputs (`0x421EC1` .. `0x422094`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Late {
    pub gas: f32,
    pub brake: f32,
    /// `D+0x210`, the handbrake.
    pub handbrake: u8,
    pub selector: i32,
    pub latch: bool,
    pub pulse: f32,
}

/// The race's stage, the driver's switch, the boost latch and pulse, and
/// the forced frame over the speed law's pedals.
#[allow(clippy::too_many_arguments)]
pub fn late(
    gas: f64,
    brake: f64,
    target: f32,
    previous_target: f32,
    signed_speed: f32,
    dt: f32,
    pace: f32,
    stage: u8,
    enabled: bool,
    timer_band: u8,
    mut latch: bool,
    pulse: f32,
    forced: bool,
    mut selector: i32,
    drag: bool,
) -> Late {
    let (mut gas, mut brake) = (gas, brake);
    if stage == 3 {
        gas = 1.0;
        brake = 1.0;
        selector = 1;
    } else if !enabled {
        gas = 0.0;
        brake = 0.0;
    }
    if timer_band != 0 {
        latch = true;
    }
    if latch {
        if !drag && target >= previous_target {
            gas = f64::from(pace);
            brake = 0.0;
        } else {
            latch = false;
        }
    }
    let retained = f64::from(pulse) - f64::from(dt);
    let mut handbrake = 0;
    if retained > 0.0 && f64::from(signed_speed).abs() > f64::from(t::PULSE_SPEED) {
        gas = 0.0;
        brake = 0.0;
        handbrake = 1;
    }
    if forced {
        gas = 0.0;
        brake = 1.0;
        handbrake = 1;
    }
    Late {
        gas: gas as f32,
        brake: brake as f32,
        handbrake,
        selector,
        latch,
        pulse: retained as f32,
    }
}

/// The contact timer's band (`0x5A0590`'s consumer): the time left over the
/// duration against `0x7A1790`'s three thresholds.
pub fn timer_band(
    now: u32,
    start: u32,
    remaining_ticks: u32,
    duration_ticks: u32,
) -> (f32, f32, u8) {
    let f = f64::from(t::TICK_SECONDS);
    let unset = |v: u32| v == 0 || v == 0x7FFF_FFFF;
    let elapsed = if unset(start) {
        0.0
    } else {
        f64::from(now) * f - f64::from(start) * f
    };
    let left = (if unset(remaining_ticks) {
        0.0
    } else {
        f64::from(remaining_ticks) * f
    } - elapsed) as f32;
    let duration = f64::from(duration_ticks) * f;
    let mut ratio = 0.0;
    if !unset(duration_ticks) && duration > 0.0 {
        let left = f64::from(left);
        ratio = if left <= duration {
            left / duration
        } else {
            f32w(duration) / duration + (left - duration) / f64::from(t::TIMER_OVERFLOW) / duration
        };
    }
    let ratio = ratio as f32;
    let mut band = 0;
    if !unset(start) {
        for i in [2, 1, 0] {
            if ratio > t::TIMER_THRESHOLDS[i] {
                band = i as u8 + 1;
                break;
            }
        }
    }
    (left, ratio, band)
}

/// The shared driver (`0x425AB0`, its update `0x421030`).
#[derive(Clone, Debug, PartialEq)]
pub struct Driver {
    pub steering: Steering,
    pub longitudinal: Longitudinal,
    pub gear_latch: bool,
    pub boost_latch: bool,
    pub previous_target: f32,
    pub pulse: f32,
    /// `D+0x234`, run down each frame.
    pub brake_lock: f32,
}

impl Driver {
    pub fn new(pace: f32) -> Self {
        Self {
            steering: Steering::default(),
            longitudinal: Longitudinal::new(pace),
            gear_latch: true,
            boost_latch: false,
            previous_target: 0.0,
            pulse: 0.0,
            brake_lock: 0.0,
        }
    }
}

/// What the race and the car give the driver beside the steering's frame.
#[derive(Clone, Copy, Debug)]
pub struct DriverInput {
    pub frame: Frame,
    /// The target speed, m/s; negative to reverse.
    pub target: f32,
    /// The wheels' contact for the gear law.
    pub traction_contact: bool,
    pub descriptor: u8,
    pub enabled: bool,
    /// The race's stage (3 the countdown's hold).
    pub stage: u8,
    pub timer_band: u8,
    pub contact: Option<Contact>,
    pub traction: bool,
    /// Each wheel's longitudinal and lateral slip.
    pub pairs: [(f32, f32); 4],
}

/// What a frame stored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Driven {
    pub steered: Steered,
    pub gear: Gear,
    pub speed_law: Option<SpeedLaw>,
    pub late: Late,
    /// `D+0x1E0`, `D+0x20C`, `D+0x214`, `D+0x210` and the gear.
    pub steering_word: u16,
    pub gas: f32,
    pub brake: f32,
    pub handbrake: u8,
    pub selector: i32,
}

impl Driver {
    /// One frame (`0x421030` .. `0x422094`).
    pub fn frame(&mut self, input: &DriverInput) -> Driven {
        let mut frame = input.frame;
        let (dt, speed, forward, target) = (frame.dt, frame.speed, frame.forward, input.target);
        let old_target = self.previous_target;
        let signed_speed = if forward < 0.0 { -speed } else { speed };
        frame.contact_steering = if frame.front {
            input
                .contact
                .as_ref()
                .and_then(|contact| contact_override(contact, speed))
        } else {
            None
        };
        let mut steered = self.steering.steer(&frame);
        let law = &mut self.longitudinal;
        law.speed
            .update(f64::from(target.abs()) - f64::from(speed), dt, false, false);
        let (signed_slip, lateral_slip) = wheel_slip(&input.pairs, forward);
        law.slip.update(f64::from(signed_slip), dt, false, false);
        law.lateral
            .update(f64::from(lateral_slip), dt, false, false);
        let gear = gear(
            target,
            signed_speed,
            self.gear_latch,
            input.traction_contact,
            frame.forced,
        );
        self.gear_latch = gear.latch;
        law.previous_target = old_target;
        if gear.reset_speed_history {
            law.speed.reset(0.0, true);
        }
        let (gas, brake, speed_law) = if gear.run_speed_law {
            let result = law.frame(
                &SpeedInput {
                    target,
                    speed,
                    dt,
                    tick: frame.tick,
                    mode: steered.mode,
                    forced: frame.forced,
                    descriptor_type: input.descriptor,
                    drag: frame.drag,
                    special: frame.alternate || frame.drift,
                    child: frame.participant,
                    traction: input.traction,
                    pairs: input.pairs,
                    forward_speed: forward,
                    steering_input2: self.steering.adaptive_inputs[2],
                    angle: frame.slip,
                },
                true,
            );
            (f64::from(result.gas), f64::from(result.brake), Some(result))
        } else {
            (
                f64::from(gear.fallback_gas) * f64::from(law.pace),
                f64::from(gear.fallback_brake),
                None,
            )
        };
        self.steering
            .slew_to(&frame, &mut steered, gear.negate_steering);
        self.brake_lock = (f64::from(self.brake_lock) - f64::from(dt)).max(0.0) as f32;
        let late = late(
            gas,
            brake,
            target,
            old_target,
            signed_speed,
            dt,
            law.pace,
            input.stage,
            input.enabled,
            input.timer_band,
            self.boost_latch,
            self.pulse,
            frame.forced,
            gear.selector,
            frame.drag,
        );
        self.pulse = late.pulse;
        self.boost_latch = late.latch;
        self.previous_target = target;
        law.gas = late.gas;
        law.brake = late.brake;
        Driven {
            steered,
            gear,
            speed_law,
            late,
            steering_word: self.steering.word,
            gas: late.gas,
            brake: late.brake,
            handbrake: late.handbrake,
            selector: late.selector,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The traction gate (`0x410040`, N57b B05): off through the race's
    /// first four seconds while the slip angle lies within five degrees,
    /// on past them or outside them; off for a racer with its result.
    #[test]
    fn the_traction_gate_waits_out_the_start() {
        let start = 4000;
        let small = 0.05;
        let wide = 0.2;
        assert!(!traction_gate(false, 2, 0, start, start + 15_999, small));
        assert!(traction_gate(false, 2, 0, start, start + 15_999, wide));
        assert!(traction_gate(false, 2, 0, start, start + 16_001, small));
        assert!(!traction_gate(false, 2, 0, 0x7FFF_FFFF, 900_000, small));
        assert!(!traction_gate(false, 2, 1, start, start + 40_000, wide));
        assert!(!traction_gate(false, 3, 0, start, start + 40_000, wide));
        assert!(!traction_gate(true, 2, 0, start, start + 40_000, wide));
    }
}
