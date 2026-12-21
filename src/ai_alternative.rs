//! The alternative driver (item 160, S12 of
//! `tools/research-opponents/OPPONENTS.md`; R4's "alternative driver" in
//! `tools/research-races/RACES.md`): the driver an AI racer gets in a drift
//! (`0x4260B0` allocates `0x425E40`, vtable `0x784F40`, when the race is not
//! a drag and is a drift or `0x890114`'s mode), on full physics. Its update
//! is `0x416120`, a slip-steering law in place of the shared driver's
//! `0x421030`.
//!
//! - **The target** (`0x416120..0x41642F`): two samples along the planned
//!   path (`0x415630`), the first at 15 m plus 0.04 of the speed and three
//!   quarters of the path's lateral offset (`0x404AF0`), held to 15 to
//!   30 m, the second 0.08 of the speed on, held to 8 to 12 m; the path's
//!   tangent between them. With no path, a point 10 m along the body.
//! - **The gates**: the point more than 120 degrees off the body (90 after
//!   a reverse), or a negative target, drives the fallback; the countdown's
//!   forced flag (`+0x23C`) holds gas and brake full in neutral; otherwise
//!   from 10 mph the slip law.
//! - **The slip law** (`0x41642F..0x416753`): a desired slip from the
//!   point's bearing against the velocity's (the tangent's gain compiles to
//!   zero at any forward speed), a PD on the slip's error into the steering
//!   (`0x405990`, slewed at 360 degrees a second, held to 45), the
//!   handbrake from the error, its rate and the speed, and the gas from the
//!   target speed less the error's excess.
//! - **The target speed** (`0x405B60`): the action's, held to 70 mph.
//! - **The clutch's flag** (`car.ptr34.ptr4C + 0x74`, `0x5A1400`): set while
//!   the handbrake is past 0.8.
//!
//! The arithmetic follows `r4_alternative_vectors.py`: wide intermediates,
//! `f32` stores where the instructions store.

use crate::ai_planner::{heading16, sample};
use crate::ai_racer::path_lateral;
use crate::ai_steering::f32w;

fn c(value: f32) -> f64 {
    f64::from(value)
}

fn clip(value: f64, low: f64, high: f64) -> f64 {
    high.min(low.max(value))
}

fn unit(value: f64) -> f64 {
    clip(value, 0.0, 1.0)
}

/// `0x783A60`: the PD's rate gain.
const RATE_GAIN: f32 = -0.02;
/// `0x783A64`: the slip law's least speed, mph.
const SLIP_SPEED_MPH: f32 = 10.0;
/// `0x783A68`: the steering's slew, degrees a second.
const SLEW_DEGREES: f32 = 360.0;
/// `0x783A6C`, `0x783A70`: the heading gate, degrees, and what a reverse
/// takes off it.
const HEADING_GATE: f32 = 120.0;
const HEADING_GATE_REVERSE: f32 = 30.0;
/// `0x783A74`, `0x783A78`, `0x783A7C`, `0x783A80`: the desired slip's limit,
/// degrees: at least, at most, its base and its gain by speed.
const LIMIT_LOW: f32 = 45.0;
const LIMIT_HIGH: f32 = 70.0;
const LIMIT_BASE: f32 = 45.0;
const LIMIT_SPEED: f32 = 0.03;
/// `0x783A84`, `0x783A88`: the point's and the tangent's terms, degrees.
const POINT_TERM: f32 = 45.0;
const TANGENT_TERM: f32 = 35.0;
/// `0x783A8C`..`0x783AA8`: the two samples' distances.
const FIRST_LOW: f32 = 15.0;
const FIRST_HIGH: f32 = 30.0;
const SECOND_LOW: f32 = 8.0;
const SECOND_HIGH: f32 = 12.0;
const FIRST_BASE: f32 = 15.0;
const FIRST_SPEED: f32 = 0.04;
const SECOND_SPEED: f32 = 0.08;
const FIRST_LATERAL: f32 = 0.75;
/// `0x783AAC`..`0x783AC4`: the point's gain by speed (low, high, slope) and
/// the tangent's (low, high, slope, origin).
const POINT_GAIN_LOW: f32 = 0.0;
const POINT_GAIN_HIGH: f32 = 2.0;
const POINT_GAIN_SPEED: f32 = 0.05;
const TANGENT_GAIN_LOW: f32 = 0.0;
const TANGENT_GAIN_HIGH: f32 = 1.0;
const TANGENT_GAIN_SPEED: f32 = -0.1;
const TANGENT_GAIN_ORIGIN: f32 = 0.0;
/// `0x7850EC`: the handbrake past which the clutch's flag is set.
const CLUTCH_HANDBRAKE: f32 = 0.8;
/// `0x7850F0`..`0x785110`: the gas's error gain, the error's free band, the
/// gas's speed offset and slope (5 mph, 1/20 mph), the handbrake's rate
/// band and gain, its error gain and band, and the PD's error gain.
const GAS_ERROR: f32 = 0.9;
const GAS_BAND: f32 = 0.349_065_84;
const GAS_OFFSET: f32 = 2.235_136_3;
const GAS_SLOPE: f32 = 0.111_85;
const HANDBRAKE_RATE_GAIN: f32 = 5.729_578;
const HANDBRAKE_RATE_BAND: f32 = 0.261_799_4;
const HANDBRAKE_ERROR_GAIN: f32 = 2.864_789;
const HANDBRAKE_ERROR_BAND: f32 = -0.349_065_84;
const PD_ERROR: f32 = 1.5;
/// `0x784568`: the handbrake's least speed (20 mph).
const HANDBRAKE_SPEED: f32 = 8.940_545;
/// `0x784240`, `0x78423C`: an angle word's radians, and back.
const WORD: f32 = 9.587_380_2e-5;
const TO_WORD: f32 = 10_430.378;
/// `0x784244`: a degree.
const DEGREE: f32 = 0.017_453_292;
/// `0x78448C`, `0x784498`: the wrap's turn and its inverse (not quite 2 pi).
const TURN: f32 = 6.283_18;
const INVERSE_TURN: f32 = 0.159_155_07;
/// `0x78449C`: the steering's limit, 45 degrees.
const STEER_LIMIT: f32 = 0.785_398_2;
/// `0x7844BC`: the target speed's limit (70 mph).
pub const TARGET_LIMIT: f32 = 31.291_908;
/// `0x7844C0`: under this the target asks a stop.
const STOP: f32 = 2.0;
/// `0x7842A8`: a mile an hour, m/s.
const MPH: f32 = 0.447_027_27;
/// `0x403AF0`: an empty path's point, metres along the body.
const EMPTY_REACH: f64 = 10.0;

/// `0x405940`: an angle into about a turn's half either way.
pub fn wrap(x: f64) -> f64 {
    let q = f32w(x * c(INVERSE_TURN) + 0.5);
    x - q.floor() * c(TURN)
}

/// `0x405990`: the steering word slewed toward `desired` radians, at most
/// 360 degrees a second, held to 45 degrees either way.
pub fn slew(previous: u16, desired: f64, dt: f64) -> (u16, f64) {
    let current = wrap(f64::from(previous) * c(WORD));
    let maximum = f32w(c(SLEW_DEGREES) * dt * c(DEGREE));
    let angle = f32w(current + clip(desired - current, -maximum, maximum));
    let angle = clip(angle, -c(STEER_LIMIT), c(STEER_LIMIT));
    (((angle * c(TO_WORD)).trunc() as i64 & 0xFFFF) as u16, angle)
}

/// `0x591D90`: the body's heading word less the velocity's (`0x43C570`),
/// radians, past pi (`0x7A1788`) a turn back; no least speed.
pub fn slip(body_word: u16, vx: f32, vy: f32) -> f64 {
    use crate::ai_driver_tables::{SLIP_WRAP, WORD_TO_RADIANS};
    let word =
        (i64::from(body_word) - i64::from(crate::ai_driver::velocity_heading(vx, vy))) & 0xFFFF;
    let angle = word as f64 * c(WORD_TO_RADIANS);
    if angle > c(SLIP_WRAP) {
        angle - (c(SLIP_WRAP) + c(SLIP_WRAP))
    } else {
        angle
    }
}

/// The target point and the path's tangent (`0x416120..0x41642F`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub point: [f32; 3],
    /// Radians.
    pub tangent: f64,
}

/// The target along `nodes` for a car at `position` moving at `velocity`,
/// `speed`, its body's word `body_word`.
pub fn target(
    nodes: &[[f32; 3]],
    position: [f32; 3],
    velocity: [f32; 2],
    speed: f32,
    body_word: u16,
    race_elapsed: f32,
) -> Target {
    if nodes.is_empty() {
        let sine = crate::ai_driver::sine16;
        let word = i64::from(body_word);
        return Target {
            point: [
                f32w(c(position[0]) + EMPTY_REACH * sine(word + 0x4000)) as f32,
                f32w(c(position[1]) + EMPTY_REACH * sine(word)) as f32,
                position[2],
            ],
            tangent: 0.0,
        };
    }
    let lateral = path_lateral(nodes, position);
    let first = f32w(clip(
        c(FIRST_BASE) + c(FIRST_SPEED) * c(speed) + lateral.abs() * c(FIRST_LATERAL),
        c(FIRST_LOW),
        c(FIRST_HIGH),
    ));
    let second = f32w(clip(
        c(SECOND_SPEED) * c(speed) + first,
        c(SECOND_LOW),
        c(SECOND_HIGH),
    ));
    let a = sample(nodes, position, velocity, speed, first as f32, race_elapsed).point;
    let b = sample(
        nodes,
        position,
        velocity,
        speed,
        second as f32,
        race_elapsed,
    )
    .point;
    let word = heading16(
        f32w(c(b[0]) - c(a[0])) as f32,
        f32w(c(b[1]) - c(a[1])) as f32,
    );
    Target {
        point: a,
        tangent: f32w(f64::from(word) * c(WORD)),
    }
}

/// What the law reads each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    /// `car+0x430`.
    pub speed: f32,
    /// `+0x22C`, before its limit.
    pub target_speed: f32,
    /// The target point's bearing from the car, the body's and the
    /// velocity's, radians.
    pub point_bearing: f64,
    pub body_bearing: f64,
    pub velocity_bearing: f64,
    /// `0x591D90`: the body's heading less the velocity's.
    pub slip: f64,
    pub path_tangent: f64,
    pub dt: f64,
    /// `+0x23C`: the countdown's hold.
    pub forced: bool,
}

/// The law's branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    Forced,
    Slip,
    Fallback,
}

/// What it drives: `+0x1E0` the steering word, `+0x20C` gas, `+0x214`
/// brake, `+0x210` handbrake, `+0x1E4` the gear's request (-1 the
/// automatic, 0 reverse, 1 neutral), and the clutch's flag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub branch: Branch,
    pub steering_word: u16,
    pub steering: f64,
    pub gas: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub selector: i32,
    pub clutch: bool,
    pub desired_slip: Option<f64>,
}

/// The driver's state: `+0x230` the last slip, the last steering word,
/// gear and handbrake.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Alternative {
    pub previous_slip: f64,
    pub steering_word: u16,
    pub selector: i32,
    pub handbrake: f32,
}

impl Alternative {
    pub fn new() -> Alternative {
        Alternative {
            previous_slip: 0.0,
            steering_word: 0,
            selector: -1,
            handbrake: 0.0,
        }
    }

    /// One frame (`0x416120`).
    pub fn frame(&mut self, input: &Input) -> Output {
        let speed = f32w(c(input.speed));
        let target = f32w(c(input.target_speed)).min(c(TARGET_LIMIT));
        let point = f32w(wrap(f32w(input.point_bearing)));
        let (body, velocity) = (f32w(input.body_bearing), f32w(input.velocity_bearing));
        let slip = f32w(input.slip);
        let previous_slip = f32w(self.previous_slip);
        let (tangent, dt) = (f32w(input.path_tangent), f32w(input.dt));
        let mut threshold = c(HEADING_GATE) * c(DEGREE);
        if self.selector == 0 {
            threshold -= c(HEADING_GATE_REVERSE) * c(DEGREE);
        }
        let reverse = wrap(body - point).abs() > threshold || target < 0.0;
        let output = if input.forced {
            let (word, steering) = slew(self.steering_word, 0.0, 1.0);
            Output {
                branch: Branch::Forced,
                steering_word: word,
                steering,
                gas: 1.0,
                brake: 1.0,
                handbrake: self.handbrake,
                selector: 1,
                clutch: false,
                desired_slip: None,
            }
        } else if !reverse && speed >= c(SLIP_SPEED_MPH) * c(MPH) {
            let rate = f32w(wrap(slip - previous_slip) / dt);
            let rad = c(DEGREE);
            let limit = f32w(clip(
                c(LIMIT_BASE) * rad + c(LIMIT_SPEED) * speed,
                c(LIMIT_LOW) * rad,
                c(LIMIT_HIGH) * rad,
            ));
            let gain_a = f32w(clip(
                (speed - c(TANGENT_GAIN_ORIGIN)) * c(TANGENT_GAIN_SPEED),
                c(TANGENT_GAIN_LOW),
                c(TANGENT_GAIN_HIGH),
            ));
            let tangent_limit = f32w(c(TANGENT_TERM) * rad);
            let tangent_term = f32w(clip(
                f32w(wrap(tangent - velocity)) * gain_a,
                -tangent_limit,
                tangent_limit,
            ));
            let gain_b = f32w(clip(
                c(POINT_GAIN_SPEED) * speed,
                c(POINT_GAIN_LOW),
                c(POINT_GAIN_HIGH),
            ));
            let point_limit = f32w(c(POINT_TERM) * rad);
            let point_term = clip(
                f32w(wrap(point - velocity)) * gain_b,
                -point_limit,
                point_limit,
            );
            let desired = f32w(clip(f32w(point_term + tangent_term), -limit, limit));
            let error = f32w(wrap(slip - desired));
            let pd = f32w(error * c(PD_ERROR) + c(RATE_GAIN) * rate);
            let aligned_error = if desired >= 0.0 { error } else { -error };
            let aligned_pd = if error > 0.0 { -pd } else { pd };
            let handbrake = f32w(
                unit(f32w(
                    (c(HANDBRAKE_ERROR_BAND) - aligned_error) * c(HANDBRAKE_ERROR_GAIN),
                )) * unit(f32w(
                    (c(HANDBRAKE_RATE_BAND) - aligned_pd) * c(HANDBRAKE_RATE_GAIN),
                )) * unit(f32w((speed - c(HANDBRAKE_SPEED)) * c(GAS_SLOPE))),
            );
            let (gas, brake) = if target >= c(STOP) {
                let base = f32w(unit((target - speed + c(GAS_OFFSET)) * c(GAS_SLOPE)));
                let factor = unit(speed * c(GAS_SLOPE));
                let gas = f32w(unit(
                    base - (aligned_error - c(GAS_BAND)) * factor * c(GAS_ERROR),
                ));
                (gas, 0.0)
            } else {
                (0.0, 1.0)
            };
            let (word, steering) = slew(self.steering_word, -pd, dt);
            self.previous_slip = slip;
            Output {
                branch: Branch::Slip,
                steering_word: word,
                steering,
                gas: gas as f32,
                brake: brake as f32,
                handbrake: handbrake as f32,
                selector: -1,
                clutch: false,
                desired_slip: Some(desired),
            }
        } else {
            let command = if target.abs() >= c(STOP) {
                clip(target.abs() - speed, -1.0, 1.0)
            } else {
                -1.0
            };
            let angle = f32w(wrap(point - body));
            let (word, steering) =
                slew(self.steering_word, if reverse { -angle } else { angle }, dt);
            Output {
                branch: Branch::Fallback,
                steering_word: word,
                steering,
                gas: f32w(command.max(0.0)) as f32,
                brake: f32w((-command).max(0.0)) as f32,
                handbrake: 0.0,
                selector: if reverse { 0 } else { -1 },
                clutch: false,
                desired_slip: None,
            }
        };
        let output = Output {
            clutch: output.handbrake > CLUTCH_HANDBRAKE,
            ..output
        };
        self.steering_word = output.steering_word;
        self.selector = output.selector;
        self.handbrake = output.handbrake;
        output
    }
}

impl Default for Output {
    fn default() -> Output {
        Output {
            branch: Branch::Fallback,
            steering_word: 0,
            steering: 0.0,
            gas: 0.0,
            brake: 0.0,
            handbrake: 0.0,
            selector: -1,
            clutch: false,
            desired_slip: None,
        }
    }
}
