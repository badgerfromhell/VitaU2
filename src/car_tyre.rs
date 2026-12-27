//! The original's tyre, wheel and chassis rules (item 63), as pure functions
//! over one wheel or one car, so each can be checked against the worked cases
//! of `tools/research-run43/PHYSICS.md` (section 11).
//!
//! The original is not a slip curve. Every substep of at most 4.4 ms
//! (`0x7FC070`), `0x5A8280` puts each wheel in one of two regimes:
//!
//! - **gripping**, a rolling constraint: the side force comes from a table of
//!   slip angle and load ([`lateral_force`]) and the wheel is re-synced to
//!   the road every substep ([`wheel_acceleration`]);
//! - **sliding**, past 0.5 m/s of slip or locked by the brake
//!   ([`SLIDE_SLIP`], [`brake_stop`]): Coulomb friction at the record's
//!   sliding grip along the slip ([`sliding_force`]).
//!
//! Both are held to the friction circle (`0x59D600`,
//! `vita_vehicle::friction_circle`), where a driven wheel's traction counts
//! 1.5 times. Addresses are virtual addresses in `SPEED2.EXE`, read
//! for logic and constants only; the car lanes are its `CarTypeInfo` record
//! out of `GLOBALB.BUN`.

/// `0x7FC704`: past this much slip, metres per second, a wheel slides.
pub const SLIDE_SLIP: f32 = 0.5;
/// `0x7FC6F0`: every wheel's inertia, 0.01 t m^2, written each frame by
/// `0x5AB990`.
pub const WHEEL_INERTIA: f32 = 10.0;
/// `0x7A1B20`: the wheel's drag, 0.002 kN m s, per the surface's column
/// `+0x0C` (1.0 on road).
pub const WHEEL_DRAG: f32 = 2.0;
/// `0x7844F0`: the share of a gripping tyre's side force that pushes it
/// along its heading when it runs at an angle, above 1 m/s.
pub const INDUCED: f32 = 0.15;
/// `0x7FC070`: the longest substep the original takes.
pub const SUBSTEP: f32 = 0.0044;
/// `0x7FC708`, `0x7FC70C`: the brake's and the handbrake's multipliers on
/// the record's torques.
pub const BRAKE_GAIN: f32 = 4.0;
pub const HANDBRAKE_GAIN: f32 = 10.0;
/// `0x7FC710`, `0x7FC714`: the lock test's torque factor, and its term in
/// the wheel's own speed (0.1 kN m s).
pub const LOCK_FACTOR: f32 = 1.2;
pub const LOCK_SPEED_TERM: f32 = 100.0;
/// A lock needs more than 1 kN m of brake.
pub const LOCK_MINIMUM: f32 = 1000.0;
/// `0x7FC05C`, `0x7FC058`: the rear stability's cap and its speed scale.
pub const STABILITY_CAP: f32 = 0.35;
pub const STABILITY_SPEED: f32 = 30.0;

/// The side force table's rows, `0x7FC744` to `0x7FC7BC`: 2, 4, 6, 8, 10
/// and 12 degrees of slip angle (0 degrees is zero), each six samples over
/// `x = 0.8 N / load scale` at 0, 2, 4, 6, 8 and 10, in kN.
const LATERAL_ROWS: [[f32; 6]; 7] = [
    [0.0; 6],
    [0.0, 1.2, 2.3, 3.0, 3.0, 2.8],
    [0.0, 1.7, 3.2, 4.3, 5.1, 5.2],
    [0.0, 1.8, 3.5, 4.9, 5.8, 6.1],
    [0.0, 1.83, 3.6, 5.0, 5.96, 6.4],
    [0.0, 1.86, 3.7, 5.1, 6.13, 6.7],
    [0.0, 1.9, 3.8, 5.2, 6.3, 7.1],
];
/// `0x7FC7F8` and `0x7FC7F4`: the load's scale into the table, and the
/// table's output scale.
const LATERAL_LOAD: f32 = 0.8;
const LATERAL_OUTPUT: f32 = 2.5;

/// One axle's tyre lanes, record `+0x1E0` (front) and `+0x200` (rear).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tyre {
    /// `+0x00`: the table's peak slip angle, degrees (12 on every car).
    pub peak_degrees: f32,
    /// `+0x04`: the load's scale into the table (1; the bus 4).
    pub load_scale: f32,
    /// `+0x08`: the table's output scale (1; the bus 2).
    pub output_scale: f32,
    /// `+0x0C`: the friction circle's grip.
    pub circle: f32,
    /// `+0x10`: the sliding grip.
    pub sliding: f32,
}

/// The car's lanes the original's chassis reads, record offsets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chassis {
    /// Front and rear tyres.
    pub tyres: [Tyre; 2],
    /// `+0x380`: the steering lock's scale.
    pub steering: f32,
    /// `+0x384`: brake torque per unit input, kN m.
    pub brake: f32,
    /// `+0x388`: handbrake torque, kN m.
    pub handbrake: f32,
    /// `+0x38C`: the brake's rear share.
    pub brake_rear_share: f32,
    /// `+0x390 + +0x394`: the rear stability's gain, Stability Control
    /// On's (`stability_control`).
    pub stability_gain: f32,
    /// `+0x390`: the gain's part Stability Control Off keeps whole; the rest
    /// it takes by the hit curve (`0x5990C0`).
    pub stability_base: f32,
    /// `+0x398`: the yaw torque clamp, kN m, Stability Control On's.
    pub yaw_clamp: f32,
    /// `+0x39C`: Stability Control Off's clamp, 0 for none (`0x5A49A0`).
    pub yaw_clamp_off: f32,
    /// `+0x258`: the yaw inertia, t m^2, and `+0x270`, its factor while a
    /// wheel is down (`0x5A49A0`).
    pub yaw_inertia: f32,
    pub yaw_inertia_grounded: f32,
    /// `+0x30C`: the engine's inertia, t m^2.
    pub engine_inertia: f32,
    /// `+0x3A0`: the speed limiter, mph; 0 for none, which the ECU parts
    /// that remove it leave (`0x5A71C0`). [`governed`] holds it.
    pub governor: f32,
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    let b = bytes.get(at..at + 4)?;
    let value = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    value.is_finite().then_some(value)
}

impl Chassis {
    /// The lanes out of a car's record in an uncompressed `GLOBALB.BUN`, or
    /// out of `car_upgrades::upgraded_bundle`'s bundle of one.
    pub fn find(globalb: &[u8], car_name: &str) -> Option<Self> {
        let record = crate::car_suspension::find_record(globalb, car_name)?;
        let f = |offset: usize| f32_at(globalb, record + offset);
        let tyre = |base: usize| -> Option<Tyre> {
            Some(Tyre {
                peak_degrees: f(base)?,
                load_scale: f(base + 0x04)?,
                output_scale: f(base + 0x08)?,
                circle: f(base + 0x0C)?,
                sliding: f(base + 0x10)?,
            })
        };
        let chassis = Chassis {
            tyres: [tyre(0x1E0)?, tyre(0x200)?],
            steering: f(0x380)?,
            brake: f(0x384)?,
            handbrake: f(0x388)?,
            brake_rear_share: f(0x38C)?,
            stability_gain: f(0x390)? + f(0x394)?,
            stability_base: f(0x390)?,
            yaw_clamp: f(0x398)?,
            yaw_clamp_off: f(0x39C)?,
            yaw_inertia: f(0x258)?,
            yaw_inertia_grounded: f(0x270)?,
            engine_inertia: f(0x30C)?,
            governor: f(0x3A0)?,
        };
        // A record read wrong is worse than the runtime's own model.
        (chassis
            .tyres
            .iter()
            .all(|t| t.circle > 0.0 && t.peak_degrees > 0.0)
            && chassis.yaw_inertia > 0.0
            && chassis.brake > 0.0)
            .then_some(chassis)
    }

    /// Yaw inertia in kg m^2: the record's, times its factor while any
    /// wheel is on the ground.
    pub fn yaw_inertia_kg(&self, grounded: bool) -> f32 {
        self.yaw_inertia
            * 1000.0
            * if grounded {
                self.yaw_inertia_grounded.max(1.0)
            } else {
                1.0
            }
    }
}

/// The speed limiter in `CRigid::Derivative` (`0x59C1E0`), `limit` the
/// record's in mph (`+0x3A0`, set on the body every frame by `0x5A49A0`, and
/// none while the dyno's lock is on, the mover's `+0x84` that only `0x599200`
/// writes: `dyno_hold::roller_config`): past the limit and 1.9 mph more, by
/// the planar speed `planar` in m/s, a force forward along the car, `push` in
/// newtons, becomes a pull of 500 N, or 5,000 times the nose's slope when
/// that is more. The limit is up to a tenth higher with the nose down and a
/// tenth lower with it up, over a slope of 0.3; `nose` is the forward axis's
/// vertical part, the pitch's sine. `None` leaves the push alone. A racer's
/// on the mellow mover is `ai_mellow`'s own.
pub fn governed(limit: f32, planar: f32, nose: f32, push: f32) -> Option<f32> {
    const MPH: f32 = 2.236_024_9;
    if limit == 0.0 || push <= 0.0 {
        return None;
    }
    let slope = nose.abs().min(0.3);
    let factor = 1.0 - nose.signum() * (0.1 / 0.3) * slope;
    (factor * (limit + 1.9) < planar * MPH).then(|| (-5.0 * slope).min(-0.5) * 1000.0)
}

/// `0x5764D0`: a table of samples evenly over `[x0, x1]`, clamped at both
/// ends, linear inside.
pub fn table(samples: &[f32], x0: f32, x1: f32, x: f32) -> f32 {
    let last = samples.len().saturating_sub(1);
    if last == 0 {
        return samples.first().copied().unwrap_or(0.0);
    }
    let at = ((x - x0) / (x1 - x0) * last as f32).clamp(0.0, last as f32);
    let index = (at as usize).min(last - 1);
    let t = at - index as f32;
    samples[index] + (samples[index + 1] - samples[index]) * t
}

/// A gripping tyre's side force in newtons, positive, for a slip angle of
/// `angle` radians (its size) under `load` newtons (`0x59D510`).
pub fn lateral_force(angle: f32, load: f32, tyre: &Tyre) -> f32 {
    let row = angle.abs().to_degrees() / tyre.peak_degrees.max(0.1) * 12.0 * 0.5;
    let x = LATERAL_LOAD * load.max(0.0) / 1000.0 / tyre.load_scale.max(0.01);
    let sample = |index: usize| table(&LATERAL_ROWS[index.min(6)], 0.0, 10.0, x);
    let whole = row as usize;
    let kn = if whole >= 6 {
        sample(6)
    } else {
        let low = sample(whole);
        low + (sample(whole + 1) - low) * (row - whole as f32)
    };
    kn * tyre.output_scale * LATERAL_OUTPUT * 1000.0
}

/// A sliding tyre's force along its slip, `(fx, fy)` in newtons: Coulomb
/// friction at `mu` against the slip `(slip, lateral)`, both m/s. At a crawl
/// (the car under 1 mph) the friction is `load` alone.
pub fn sliding_force(slip: f32, lateral: f32, load: f32, mu: f32, car_speed: f32) -> (f32, f32) {
    let speed = slip.hypot(lateral);
    if speed <= 0.0 {
        return (0.0, 0.0);
    }
    let mut friction = load * mu / speed;
    if car_speed * 2.237 < 1.0 && mu > 0.1 {
        friction /= mu;
    }
    (slip * friction, -lateral * friction)
}

/// One wheel's brake and handbrake torques in newton metres, both positive
/// (`0x5A4D80`, `0x5A8280`): the brake split front to rear by the record's
/// share, the handbrake on the rears only and only past 0.2 of its lever,
/// as Stability Control On's lane.
pub fn brake_torques(chassis: &Chassis, brake: f32, handbrake: f32, rear: bool) -> (f32, f32) {
    let lane = crate::stability_control::handbrake_lane(true, handbrake, 0.0, 0.0);
    brake_torques_lane(chassis, brake, lane, rear)
}

/// [`brake_torques`] from the wheel's handbrake lane (`+0x17C`,
/// `stability_control::handbrake_lane`), which bites past 0.2.
pub fn brake_torques_lane(chassis: &Chassis, brake: f32, lane: f32, rear: bool) -> (f32, f32) {
    let share = chassis.brake_rear_share.clamp(0.0, 1.0);
    let input = 2.0 * brake.clamp(0.0, 1.0) * if rear { share } else { 1.0 - share };
    let lever = if rear && lane > 0.2 { lane } else { 0.0 };
    (
        1000.0 * chassis.brake * input * BRAKE_GAIN,
        1000.0 * chassis.handbrake * lever * HANDBRAKE_GAIN,
    )
}

/// `0x59D400`: what the brakes do to the wheel. `None` leaves it free;
/// `Some(locked)` stops it this substep, and holds it locked when the brakes
/// ask more than 1 kN m. The road side of the test is what the tyre can hold
/// at its sliding grip plus the wheel's own speed's term, so a wheel only
/// stops near a standstill.
pub fn brake_stop(
    brake: f32,
    handbrake: f32,
    radius: f32,
    load: f32,
    mu: f32,
    along: f32,
    speed: f32,
    wheel_speed: f32,
) -> Option<bool> {
    let demand = LOCK_FACTOR * (brake + handbrake);
    let share = if speed > 1.0e-4 {
        (along.abs() / speed).min(1.0)
    } else {
        1.0
    };
    (demand > radius * load * mu * share + LOCK_SPEED_TERM * wheel_speed.abs())
        .then_some(demand > LOCK_MINIMUM)
}

/// `0x5990C0`: the rear wheels' grip factor, which rises with the body's
/// slip angle `beta` (radians) at speed and with the slope, and is held at
/// the slope's alone while the handbrake is on and the car is not yet
/// sideways.
pub fn rear_stability(gain: f32, speed: f32, beta: f32, sin_pitch: f32, handbrake: f32) -> f32 {
    let base = 1.0 + sin_pitch.abs();
    if handbrake > 0.5 && beta.abs() < 20f32.to_radians() {
        return base;
    }
    base + (gain * (speed.abs() / STABILITY_SPEED) * beta.abs()).min(STABILITY_CAP)
}

/// `PhysMov+0x70`, the ramp the rear stability enters by: up at 1 a second
/// with the handbrake off, down at 20 to 0.5 with it held.
pub fn stability_ramp(ramp: f32, handbrake: f32, dt: f32) -> f32 {
    if handbrake < 0.5 {
        (ramp + dt).min(1.0)
    } else {
        (ramp - 20.0 * dt).max(0.5)
    }
}

/// The drive layout by the rear's share of the torque (`+0x2D0`), as
/// `0x5A7530` and `0x5AC260` take it: 0 front-wheel drive under 0.2, 2
/// rear-wheel drive over 0.8, 1 all-wheel between.
pub fn drive_layout(rear_share: f32) -> usize {
    use crate::race_modes::{FWD_BELOW, RWD_ABOVE};
    if rear_share > RWD_ABOVE {
        2
    } else {
        usize::from(rear_share >= FWD_BELOW)
    }
}

/// A drift race's own physics (`0x5AC260`), which `0x5B0520` runs after
/// the tyre pass of every substep, in a drift race only: a damper on the
/// yaw while the car turns further into its slide, and the rear wheels'
/// grip on a curve of the slide and the yaw rate. In a drift the rear
/// stability (`0x5990C0`) is off and the grip base whole (`0x5A4D80`), so
/// this is the rear's only factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriftPhysics {
    /// kN m a rad/s of yaw, negative: against the turn.
    pub damper: f32,
    /// The yaw rate's share of the rear grip curve's input, the body's
    /// slip having the rest.
    pub blend: f32,
    pub rear_scale: f32,
    /// The drive layout (`drive_layout`), the damper's row.
    pub layout: usize,
    /// The car's descriptor is type 2, an ordinary AI entrant (`0x5AC341`,
    /// N76 P02): the damper takes the racers' curve
    /// (`race_modes::DRIFT_YAW_RACER`), which still damps from 90 degrees.
    pub racer: bool,
}

impl DriftPhysics {
    /// For the drive layout by `rear_share` (after the race mode's change
    /// to it), at the race's `0x89E7F4` (`setting`, 0 on a test run,
    /// `0x4FF070`), for a car whose descriptor is not an AI entrant's (the
    /// player's).
    pub fn new(rear_share: f32, setting: usize) -> Self {
        use crate::race_modes::{DRIFT_BLEND, DRIFT_DAMPER, DRIFT_REAR_SCALE};
        let layout = drive_layout(rear_share);
        DriftPhysics {
            damper: DRIFT_DAMPER[layout][setting.min(2)],
            blend: DRIFT_BLEND[layout],
            rear_scale: DRIFT_REAR_SCALE[layout],
            layout,
            racer: false,
        }
    }

    /// The same car's as an entrant of descriptor type `descriptor` (2 an
    /// ordinary AI racer, 1 the player) in a race of difficulty `setting`
    /// (`0x89E7F4`; N76 P02, P03).
    pub fn entrant(self, descriptor: i32, setting: usize) -> Self {
        DriftPhysics {
            damper: crate::race_modes::DRIFT_DAMPER[self.layout.min(2)][setting.min(2)],
            racer: descriptor == 2,
            ..self
        }
    }

    /// The rear wheels' grip factor, the wheel's `+0x188`: the curve at the
    /// blend of `|yaw_rate|` (rad/s) and `|beta|` (the body's slip,
    /// radians). It scales the friction circle (`0x59D600`); the sliding
    /// force leaves it out (`0x5A8280`).
    pub fn rear_grip(&self, beta: f32, yaw_rate: f32) -> f32 {
        use crate::race_modes::DRIFT_REAR_GRIP;
        let x = yaw_rate.abs() * self.blend + (1.0 - self.blend) * beta.abs();
        table(&DRIFT_REAR_GRIP, 0.0, 1.0, x) * self.rear_scale
    }

    /// The yaw torque in N m about the car's up axis (`+0xB0` of the car):
    /// against the yaw while it turns the same way as the slip, with two
    /// wheels or more on the ground, by the curve of the slip's size.
    pub fn yaw_torque(&self, beta: f32, yaw_rate: f32, wheels_down: usize) -> f32 {
        use crate::race_modes::{DRIFT_YAW, DRIFT_YAW_RACER};
        if beta * yaw_rate <= 0.0 || wheels_down < 2 {
            return 0.0;
        }
        let curve = if self.racer {
            &DRIFT_YAW_RACER
        } else {
            &DRIFT_YAW
        };
        pairs(curve, beta.abs()) * self.damper * yaw_rate * 1000.0
    }
}

/// `0x40C840`'s table of `(x, y)` pairs: the ends held, linear between.
fn pairs(points: &[(f32, f32)], x: f32) -> f32 {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return 0.0;
    };
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    points
        .windows(2)
        .find(|pair| x >= pair[0].0 && x < pair[1].0)
        .map_or(last.1, |pair| {
            let t = (x - pair[0].0) / (pair[1].0 - pair[0].0);
            pair[0].1 + (pair[1].1 - pair[0].1) * t
        })
}

/// `0x59D350`: a wheel's angular acceleration. `torque` is the axle's net
/// torque (drive less brake) and `average` the last substep's averaged
/// torque, which comes back updated. A gripping wheel is pulled back onto
/// the road within the substep; a locked one does not turn. `surface_drag`
/// is the surface's factor on the wheel's drag (`0x800F0C`, 1 on road,
/// `car_surface`). `carried` is inertia the wheel carries beyond its own,
/// the engine's share while the clutch is locked
/// (`DriveTrain::reflected_inertia`), 0 otherwise.
#[allow(clippy::too_many_arguments)]
pub fn wheel_acceleration(
    torque: f32,
    road_force: f32,
    radius: f32,
    omega: f32,
    slip: f32,
    sliding: bool,
    locked: bool,
    average: &mut f32,
    dt: f32,
    surface_drag: f32,
    carried: f32,
) -> f32 {
    *average = 0.5 * (torque - radius * road_force + *average);
    if locked {
        return 0.0;
    }
    let mut acceleration =
        (*average - WHEEL_DRAG * surface_drag * omega) / (WHEEL_INERTIA + carried.max(0.0));
    if !sliding && dt > 0.001 {
        acceleration -= slip / (radius.max(0.05) * dt);
    }
    acceleration
}

/// `0x7FC92C`: the chassis's angular damping, per second, at a spin of
/// `rate` rad/s. Negligible below 2 rad/s; a spin limiter above.
pub fn angular_damping(rate: f32) -> f32 {
    table(&[0.05, 0.05, 0.25, 0.7, 2.0, 5.0], 0.0, 10.0, rate.abs())
}

/// `0x7FC940`: the rest damping's target at `max(|v| / 4, |w| / 2)`.
pub fn rest_target(speed: f32, rate: f32) -> f32 {
    let x = (speed.abs() / 4.0).max(rate.abs() / 2.0);
    table(&[1.5, 1.0, 0.6, 0.22, 0.06, 0.03, 0.015, 0.0], 0.0, 1.0, x)
}

/// The rest damping's state (`CRigid+0x90`): up at 0.1 a second toward its
/// target while below it, down at 10 while above.
pub fn rest_state(state: f32, target: f32, dt: f32) -> f32 {
    if state < target {
        (state + 0.1 * dt).min(target)
    } else {
        (state - 10.0 * dt).max(target)
    }
}

/// `0x4061C0`, a driving wheel's steering (Pad steering Off; a pad's is
/// `human_steering`): the stick through its curve
/// (`0x7E9E88`), times a lock that falls with speed (`0x7E9EEC`) and rises
/// off the throttle (`0x7E9F14`), times the record's `+0x380`, clamped to 45
/// degrees. A stick into a slide may steer as far as the body slip, up to 45
/// (`counter` is the latch the original holds past 15 degrees at 13.4 m/s).
/// Returns radians.
pub fn steering_angle(
    stick: f32,
    speed: f32,
    throttle: f32,
    brake: f32,
    handbrake: f32,
    scale: f32,
    beta: f32,
    counter: bool,
) -> f32 {
    const STICK: [f32; 21] = [
        -1.0, -0.8, -0.615, -0.483, -0.388, -0.288, -0.22, -0.161, -0.111, -0.057, 0.0, 0.057,
        0.111, 0.161, 0.22, 0.288, 0.388, 0.483, 0.615, 0.8, 1.0,
    ];
    const LOCK: [f32; 10] = [45.0, 15.0, 11.0, 8.0, 7.0, 7.0, 7.0, 7.0, 7.0, 7.0];
    const LIFT: [f32; 10] = [1.0, 0.92, 0.78, 0.64, 0.54, 0.48, 0.42, 0.38, 0.34, 0.32];
    let curve = table(&STICK, -1.0, 1.0, stick.clamp(-1.0, 1.0));
    let speed = speed.abs();
    let pedals = 1.0 - 0.5 * ((throttle + 1.0) - 0.5 * (brake + handbrake));
    let mut lock =
        table(&LOCK, 0.0, 160.0, speed) * (1.0 + table(&LIFT, 0.0, 160.0, speed) * pedals);
    let slide = beta.abs().to_degrees();
    let into_slide = stick != 0.0 && beta != 0.0 && stick.signum() != beta.signum();
    if into_slide && (counter || slide > lock) {
        lock = slide.min(45.0).max(lock);
    }
    (lock * scale * curve).clamp(-45.0, 45.0).to_radians()
}

/// The counter-steer latch: set past 15 degrees of body slip at 13.4 m/s
/// or more, released under 5.
pub fn counter_latch(latched: bool, beta: f32, speed: f32) -> bool {
    let slide = beta.abs().to_degrees();
    if latched {
        slide >= 5.0
    } else {
        slide > 15.0 && speed.abs() >= 13.4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRONT: Tyre = Tyre {
        peak_degrees: 12.0,
        load_scale: 1.0,
        output_scale: 1.0,
        circle: 1.70,
        sliding: 1.40,
    };

    fn chassis_240sx() -> Chassis {
        Chassis {
            tyres: [FRONT, FRONT],
            steering: 1.1,
            brake: 0.485,
            handbrake: 0.5,
            brake_rear_share: 0.535,
            stability_gain: 2.5,
            stability_base: 0.0,
            yaw_clamp: 17.0,
            yaw_clamp_off: 0.0,
            yaw_inertia: 2.37,
            yaw_inertia_grounded: 2.1,
            engine_inertia: 0.00025,
            governor: 132.0,
        }
    }

    /// `0x59C1E0`'s limiter: the level road's limit, the nose down's and
    /// up's, the pull, and what it leaves alone.
    #[test]
    fn the_speed_limiter_turns_the_push_into_a_pull() {
        let mph = |v: f32| v / 2.236_024_9;
        assert_eq!(governed(132.0, mph(133.8), 0.0, 2000.0), None);
        assert_eq!(governed(132.0, mph(134.0), 0.0, 2000.0), Some(-500.0));
        assert_eq!(governed(132.0, mph(134.0), 0.0, -2000.0), None);
        assert_eq!(governed(0.0, mph(300.0), 0.0, 2000.0), None);
        // A tenth either way at a slope of 0.3 and past it.
        assert_eq!(governed(132.0, mph(147.2), -0.4, 2000.0), None);
        assert_eq!(governed(132.0, mph(147.4), -0.4, 2000.0), Some(-1500.0));
        assert_eq!(governed(132.0, mph(120.4), 0.4, 2000.0), None);
        assert_eq!(governed(132.0, mph(120.6), 0.4, 2000.0), Some(-1500.0));
    }

    /// Section 11 case 1: the table at 3,170 N and at 6,000 N.
    #[test]
    fn the_side_force_is_the_tables() {
        let near = |got: f32, want: f32| (got - want).abs() < 0.6;
        assert!(near(
            lateral_force(2f32.to_radians(), 3170.0, &FRONT),
            3737.0
        ));
        assert!(near(
            lateral_force(1f32.to_radians(), 3170.0, &FRONT),
            1868.5
        ));
        assert!(near(
            lateral_force(3f32.to_radians(), 3170.0, &FRONT),
            4496.0
        ));
        assert!(near(
            lateral_force(5f32.to_radians(), 3170.0, &FRONT),
            5447.0
        ));
        assert!(near(
            lateral_force(12f32.to_radians(), 3170.0, &FRONT),
            6023.0
        ));
        assert!(near(
            lateral_force(30f32.to_radians(), 3170.0, &FRONT),
            6023.0
        ));
        assert!(near(
            lateral_force(2f32.to_radians(), 6000.0, &FRONT),
            6450.0
        ));
        assert!(near(
            lateral_force(12f32.to_radians(), 6000.0, &FRONT),
            10900.0
        ));
    }

    /// Case 3: sliding, and at a crawl.
    #[test]
    fn a_sliding_tyre_is_coulomb_friction() {
        let (fx, fy) = sliding_force(3.0, 1.0, 2810.0, 1.19, 5.0);
        assert!(
            (fx - 3172.3).abs() < 0.5 && (fy + 1057.4).abs() < 0.5,
            "{fx} {fy}"
        );
        let (fx, fy) = sliding_force(-0.3, 0.3, 2810.0, 1.19, 0.3);
        assert!(
            (fx + 1987.0).abs() < 0.5 && (fy + 1987.0).abs() < 0.5,
            "{fx} {fy}"
        );
        assert_eq!(sliding_force(0.0, 0.0, 2810.0, 1.19, 5.0), (0.0, 0.0));
    }

    /// Cases 4 and 8: the brake torques and the lock test.
    #[test]
    fn the_brakes_lock_only_near_a_standstill() {
        let car = chassis_240sx();
        let (front, _) = brake_torques(&car, 1.0, 0.0, false);
        let (rear, lever) = brake_torques(&car, 1.0, 1.0, true);
        assert!((front - 1804.2).abs() < 0.1 && (rear - 2075.8).abs() < 0.1);
        assert!((lever - 7500.0).abs() < 0.1);
        assert_eq!(
            brake_torques(&car, 0.0, 0.15, true).1,
            0.0,
            "under 0.2 of the lever"
        );
        let full = brake_torques(&car, 0.93 / 0.93, 0.0, false).0;
        let stop = |brake: f32, along: f32, omega: f32| {
            brake_stop(brake, 0.0, 0.3135, 3170.0, 1.19, along, along, omega)
        };
        assert_eq!(stop(full, 20.0, 63.8), None);
        assert_eq!(stop(full, 2.0, 6.38), Some(true));
        // A light brake stops a lightly loaded, slow wheel without locking
        // it: 600 N m against 187 of road and 60 of wheel speed, under the
        // 1 kN m a lock needs.
        assert_eq!(
            brake_stop(500.0, 0.0, 0.3135, 500.0, 1.19, 0.2, 0.2, 0.6),
            Some(false)
        );
    }

    /// Case 5: the rear stability.
    #[test]
    fn the_rear_grips_harder_as_it_slides() {
        let near = |got: f32, want: f32| (got - want).abs() < 0.0005;
        assert!(near(
            rear_stability(2.5, 20.0, 5f32.to_radians(), 0.0, 0.0),
            1.1454
        ));
        assert!(near(
            rear_stability(2.5, 20.0, 15f32.to_radians(), 0.0, 0.0),
            1.35
        ));
        assert!(near(
            rear_stability(2.5, 10.0, 10f32.to_radians(), 0.1, 0.0),
            1.2454
        ));
        assert!(near(
            rear_stability(2.5, 20.0, 10f32.to_radians(), 0.0, 1.5),
            1.0
        ));
    }

    /// Case 6: the steering lock at a crawl and at speed.
    #[test]
    fn the_steering_lock_falls_with_speed() {
        let deg = |angle: f32| angle.to_degrees();
        let near = |got: f32, want: f32| (got - want).abs() < 0.01;
        assert!(near(
            deg(steering_angle(1.0, 0.7, 0.0, 0.0, 0.0, 1.1, 0.0, false)),
            45.0
        ));
        assert!(near(
            deg(steering_angle(1.0, 10.0, 1.0, 0.0, 0.0, 1.1, 0.0, false)),
            30.938
        ));
        assert!(near(
            deg(steering_angle(1.0, 17.78, 1.0, 0.0, 0.0, 1.1, 0.0, false)),
            16.5
        ));
        assert!(near(
            deg(steering_angle(1.0, 17.78, 0.0, 0.0, 0.0, 1.1, 0.0, false)),
            24.09
        ));
        assert!(near(
            deg(steering_angle(0.5, 10.0, 1.0, 0.0, 0.0, 1.1, 0.0, false)),
            8.910
        ));
        // Into a 25-degree slide at speed the lock opens to the slide.
        let counter = deg(steering_angle(
            -1.0,
            30.0,
            1.0,
            0.0,
            0.0,
            1.0,
            25f32.to_radians(),
            true,
        ));
        assert!(near(counter, -25.0), "{counter}");
    }

    /// A gripping wheel is pulled onto the road; a locked one stays still.
    #[test]
    fn a_gripping_wheel_follows_the_road() {
        let mut average = 0.0;
        let dt = 1.0 / 240.0;
        // Rolling at 20 m/s on a 0.31 m wheel with 0.1 m/s of slip and no
        // torque: the re-sync takes the slip away within the substep.
        let omega = 20.1 / 0.31;
        let slip = omega * 0.31 - 20.0;
        let acceleration = wheel_acceleration(
            0.0,
            0.0,
            0.31,
            omega,
            slip,
            false,
            false,
            &mut average,
            dt,
            1.0,
            0.0,
        );
        let after = (omega + acceleration * dt) * 0.31;
        // Within the wheel drag's 0.017 m/s a substep, which the next
        // re-sync takes back.
        assert!((after - 20.0).abs() < 0.02, "{after}");
        assert_eq!(
            wheel_acceleration(
                500.0,
                0.0,
                0.31,
                0.0,
                -20.0,
                true,
                true,
                &mut average,
                dt,
                1.0,
                0.0
            ),
            0.0
        );
    }

    /// The damping tables at their ends and between.
    #[test]
    fn the_chassis_damping_is_the_tables() {
        assert_eq!(angular_damping(0.0), 0.05);
        assert_eq!(angular_damping(10.0), 5.0);
        assert!((angular_damping(7.0) - 1.35).abs() < 1e-5);
        assert_eq!(rest_target(0.0, 0.0), 1.5);
        assert_eq!(rest_target(8.0, 0.0), 0.0);
    }

    /// The 240SX's lanes out of the record, as the report reads them.
    #[test]
    fn the_240sx_lanes_are_the_records() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let car = Chassis::find(&globalb, "240SX").expect("240SX");
        let near = |got: f32, want: f32| (got - want).abs() < 0.001;
        assert!(near(car.tyres[0].circle, 1.70) && near(car.tyres[0].sliding, 1.40));
        assert!(near(car.tyres[1].circle, 1.67));
        assert!(near(car.steering, 1.1) && near(car.brake, 0.485) && near(car.handbrake, 0.5));
        assert!(near(car.brake_rear_share, 0.535) && near(car.stability_gain, 2.5));
        assert!(near(car.yaw_clamp, 17.0));
        // Stability Control Off's lanes: no base gain and no clamp.
        assert!(near(car.stability_base, 0.0) && near(car.yaw_clamp_off, 0.0));
        assert!(car.yaw_inertia_grounded >= 2.0 && car.yaw_inertia_grounded <= 2.3);
        assert!(car.engine_inertia > 0.0002 && car.engine_inertia < 0.0003);
    }

    /// `0x5AC260` on a rear-wheel drive car at a test run's setting: the
    /// rears grip 1.1 x 1.125 going straight, 0.8 x 1.125 halfway along the
    /// curve, its last 0.76 x 1.125 past it; the damper is -15 kN m a rad/s
    /// at the curve's 0.45 at 30 degrees, only while the yaw turns the same
    /// way as the slip with two wheels down, and none at 90 degrees.
    #[test]
    fn a_drift_holds_its_slide_with_the_rears_lighter() {
        let near = |got: f32, want: f32| (got - want).abs() < 1e-4;
        assert_eq!(drive_layout(1.0), 2);
        assert_eq!(drive_layout(0.85), 2);
        assert_eq!(drive_layout(0.5), 1);
        assert_eq!(drive_layout(0.15), 0);
        let drift = DriftPhysics::new(0.85, 0);
        assert_eq!(
            (drift.damper, drift.blend, drift.rear_scale),
            (-15.0, 0.5, 1.125)
        );
        assert!(near(drift.rear_grip(0.0, 0.0), 1.2375));
        assert!(near(drift.rear_grip(4.0 / 9.0, 4.0 / 9.0), 0.8 * 1.125));
        // Between samples, linear: x 0.5 is halfway from 0.8 to 0.792.
        assert!(near(drift.rear_grip(-0.5, 0.5), 0.796 * 1.125));
        assert!(near(drift.rear_grip(1.5, -2.0), 0.76 * 1.125));
        let thirty = 30f32.to_radians();
        assert!((drift.yaw_torque(thirty, 1.0, 4) - (-6750.0)).abs() < 0.5);
        assert!((drift.yaw_torque(-thirty, -1.0, 2) - 6750.0).abs() < 0.5);
        assert_eq!(drift.yaw_torque(thirty, -1.0, 4), 0.0);
        assert_eq!(drift.yaw_torque(thirty, 1.0, 1), 0.0);
        assert_eq!(drift.yaw_torque(90f32.to_radians(), 1.0, 4), 0.0);
        // All-wheel and front-wheel drive take their own rows.
        let awd = DriftPhysics::new(0.5, 0);
        assert_eq!((awd.damper, awd.blend, awd.rear_scale), (-7.5, 0.55, 1.0));
        assert_eq!(DriftPhysics::new(0.15, 2).damper, -4.0);
    }
}
