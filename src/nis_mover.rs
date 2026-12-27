//! The race intros' scripted mover, `NISMvr` (item 157, I4; a
//! ruling of 2026-10-10: canon, the scene's cars are driven, not placed).
//! Read in `tools/research-nismvr/NOTES.md`, transliterated in its
//! `nismvr.py`, whose vectors the tests below pin.
//!
//! - **The switch** (`0x4309D0`): each frame of a scene a car on its track
//!   is given the null driver (`0x5EBA30(0)`: no gas, no brake, the gear
//!   held) and mover kind 5 (`0x5F46A0(5)`), then the scene's adapter
//!   (`0x5A40A0`, `nis_cars::Scripted::control`) its target, heading and
//!   steering word; on its first frame, or a target 1.1 m or 15 degrees
//!   off, it is teleported (`0x5FBD60`: at rest but 0.1 m/s along its nose).
//! - **The class** (`0x5B6FC0`, vtable `0x7A2590`): the car's own rigid body
//!   (`CRigid`, `0x5A7F30`) and the mellow mover's wheel object (`Melov8r`,
//!   `0x5B0030`) with three of its slots replaced (`0x7A25B0`), which is why
//!   it is built here over [`Mellow`]'s body and wheels.
//! - **The frame** (`0x5AB3C0`): the body off the ground (its `+0x170`
//!   tensor), no aero, the push toward the target, then `trunc(dt * 70) + 1`
//!   substeps of the mellow mover's integration (`0x5AA480`) with no rest
//!   test and no bump stops (`0x5A4410`).
//! - **The push** (`0x5A44A0`): from the scene's fourth frame an impulse that
//!   makes the body's xy velocity the one that reaches the target in the
//!   frame, 0.2 m below the centre (so it squats and dives), and the yaw's
//!   angular momentum the one that turns it to the heading; before it, the
//!   velocity and the yaw rate set outright (`0x59B9B0`).
//! - **The tyres push nothing** (`0x5AB540`): each wheel's slip is worked
//!   out for its sliding flag (past 6 m/s), its planar force thrown away;
//!   only the suspension's load reaches the body. Then the engine torque
//!   rows (`0x5A46A0`): roll and pitch about the body's own axes.
//! - **The wheels** (`0x5AB880`): after the mellow mover's own update
//!   (`0x5AB190`), each wheel spins with the body's forward speed (none
//!   under 0.1 m/s), a driven wheel `2 pi x burnout` faster, and the front
//!   pair times the brake lock: a burnout is a real wheelspin against a car
//!   held by the push, its slip past 6 m/s a sliding wheel.
//!
//! The arithmetic is `f32` at each store, as the mellow mover's is. Not
//! built: the race type 8 probe in `0x5A4410` (not a career race's), the
//! wheel object's `+0x194` (written 9.8, no reader found), the spins' rates
//! (slot 6 writes none, and its stale integral is overwritten before
//! anything that matters reads it).

use crate::ai_driver::sine_radians;
use crate::ai_mellow::{Car, Ground, Mellow, Rigid, SUBSTEP, V3};
use crate::ai_planner::heading16;
use crate::car_hull::{transform, Mat};
use crate::chassis_contact::{CarState, PortBody};
use crate::nis_cars::{CarInputs, Control, Scripted};
use crate::vita_vehicle::{VehicleConfig, VehicleState};

/// `0x7A19C0`: the push's arm, below the centre of mass.
pub const ARM_Z: f32 = -0.2;
/// `0x7A19D8`: under this forward speed the wheels stand.
pub const STILL: f32 = 0.1;
/// `0x784554`, `0x7850EC`: under the first rear share the fronts drive, over
/// the second the rears, between them all four.
pub const FRONT_DRIVE: f32 = 0.2;
pub const REAR_DRIVE: f32 = 0.8;
/// `0x7A19DC`: the burnout's degrees a turn.
const BURNOUT: f32 = 360.0;
/// `0x784244`: radians a degree.
const DEGREE: f32 = 0.017_453_292;
/// `0x784248`: degrees an angle word.
const WORD_DEGREES: f32 = 0.005_493_164;
/// `0x784240`: radians an angle word.
const WORD: f32 = 9.587_380_2e-5;
/// `0x784254`.
const HALF_PI: f32 = 1.570_796_4;
/// `0x7A1994`: a wheel's slip past this slides.
pub const SLIDING: f32 = 6.0;
/// `0x784358`: a teleported car's speed along its nose (`0x5F52C0`).
pub const TELEPORT_SPEED: f32 = 0.1;
/// The null driver's gear request (`0x423330`, `+0x1E4`): 1, the gear held.
const HOLD_GEAR: i32 = 1;
/// The passes of the update and the forces the constructor runs
/// (`0x5A2A60`'s two, then `0x5B6FC0`'s own).
const BUILD_PASSES: usize = 3;

/// The radians in an angle word.
fn word_radians(word: u16) -> f32 {
    f32::from(word) * WORD
}

fn sine(radians: f32) -> f32 {
    sine_radians(f64::from(radians)) as f32
}

/// What [`push`] came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// The xy velocity that reaches the target in the frame.
    pub d: [f32; 2],
    /// The body's heading word (`0x43E6D0`).
    pub word: u16,
    /// The heading's error, degrees, wrapped.
    pub delta: f32,
    /// The yaw rate that turns it out in the frame, rad/s.
    pub yaw: f32,
}

/// `0x5A44A0`: the body pushed toward `target` and `heading` (degrees) over
/// `dt`; `late` past the scene's third frame (an impulse) or not (the
/// velocity and the yaw rate set).
pub fn push(rigid: &mut Rigid, dt: f32, target: V3, heading: f32, late: bool) -> Push {
    let k = 1.0 / dt;
    let d = [
        (target[0] - rigid.position[0]) * k,
        (target[1] - rigid.position[1]) * k,
    ];
    let word = heading16(rigid.matrix[0], rigid.matrix[1]);
    let current = f32::from(word) * WORD_DEGREES;
    let mut delta = heading - current;
    if -delta > 180.0 {
        delta = (360.0 - current) + heading;
    } else if -delta < -180.0 {
        delta = (heading - 360.0) - current;
    }
    let yaw = k * delta * DEGREE;
    if late {
        let m = rigid.mass;
        let impulse = [
            (d[0] - rigid.velocity[0]) * m,
            (d[1] - rigid.velocity[1]) * m,
            0.0,
        ];
        rigid.apply_impulse(impulse, [0.0, 0.0, ARM_Z]);
        let zz = rigid.inverse_zz();
        if zz != 0.0 {
            rigid.angular_momentum[2] += (yaw - rigid.spin[2]) / zz;
        }
    } else {
        let velocity = [d[0], d[1], rigid.velocity[2]];
        let spin = [rigid.spin[0], rigid.spin[1], yaw];
        let (position, matrix) = (rigid.position, rigid.matrix);
        rigid.set_state(position, &matrix, velocity, spin);
    }
    Push {
        d,
        word,
        delta,
        yaw,
    }
}

/// The body's speed along its nose (`0x5AB880`: the velocity by the
/// rotation's first row).
pub fn forward_speed(rigid: &Rigid) -> f32 {
    let (v, m) = (rigid.velocity, rigid.matrix);
    (v[2] * m[2] + v[1] * m[1]) + v[0] * m[0]
}

/// Whether wheel `k` (front left, front right, rear right, rear left) is
/// driven at the rear share `rear_bias`.
pub fn driven(rear_bias: f32, k: usize) -> bool {
    if rear_bias < FRONT_DRIVE {
        k < 2
    } else if rear_bias <= REAR_DRIVE {
        true
    } else {
        k >= 2
    }
}

/// `0x5AB880`'s own part: each wheel's spin its share of the forward speed
/// `speed` (none under [`STILL`]); a driven wheel's the burnout's turns a
/// second on top when the car rolls forward, or at any speed on a car one
/// axle drives; the front pair's times the brake lock (1 free, 0 locked).
pub fn wheel_spins(
    speed: f32,
    radius: [f32; 4],
    rear_bias: f32,
    burnout: f32,
    lock: f32,
) -> [f32; 4] {
    let s = if speed.abs() < STILL { 0.0 } else { speed };
    let one_axle = !(FRONT_DRIVE..=REAR_DRIVE).contains(&rear_bias);
    std::array::from_fn(|k| {
        let rolling = s / radius[k];
        let mut spin = rolling;
        if driven(rear_bias, k) && (s > 0.0 || one_axle) {
            spin = BURNOUT * burnout * DEGREE + rolling;
        }
        if k < 2 {
            spin *= lock;
        }
        spin
    })
}

/// `0x5A46A0`: `SEQ_ENGINE_TORQUE`'s two values as the body's torque, the
/// first about its forward axis (roll), the second about its left (pitch),
/// in the ground's plane only.
pub fn engine_torque(rigid: &mut Rigid, torque: [f32; 2]) {
    let m = rigid.matrix;
    let (a, b) = (torque[0], torque[1]);
    let x = b * m[4] + (a * m[0] + 0.0);
    let y = (m[1] * a + 0.0) + m[5] * b;
    rigid.torque[0] += x;
    rigid.torque[1] += y;
}

/// A wheel's slip as `0x5AB540` works it out: along it less its rolling and
/// across it, m/s, from the body's velocity and yaw rate at `arm`, the
/// body's heading word and, on a front wheel, the steering word.
pub fn slip(rigid: &Rigid, arm: V3, steering: Option<u16>, radius: f32, spin: f32) -> [f32; 2] {
    let (v, w) = (rigid.velocity, rigid.spin);
    let vx = v[0] - arm[1] * w[2];
    let vy = arm[0] * w[2] + v[1];
    let heading = word_radians(heading16(rigid.matrix[0], rigid.matrix[1]));
    let angle = match steering {
        Some(word) => word_radians(word) + heading,
        None => heading,
    };
    let (c, s) = (sine(angle + HALF_PI), sine(angle));
    let across = c * vy - s * vx;
    let along = (c * vx + s * vy) - radius * spin;
    [along, across]
}

/// The NISMvr's own fields over the mellow mover's body and wheels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NisMover {
    /// `M+0x70`, `M+0x80`, `M+0x90` and the wheel object's steering word
    /// `+0x130`: the scene's adapter.
    pub scripted: Scripted,
    /// `M+0x60`: the scene's count at the last control.
    pub count: u32,
    /// `M+0x94`: the target moved since the frame.
    pub dirty: bool,
    /// The wheel object's `+0x250`: the front wheels' factor, 1 free and 0
    /// locked (`SEQ_BRAKE_LOCK`, `0x598ED0`).
    pub lock: f32,
    /// `+0x254`: the driven wheels' extra turns a second (`SEQ_BURNOUT`,
    /// `0x598EE0`).
    pub burnout: f32,
    /// `+0x258`, `+0x25C`: the body's roll and pitch torque
    /// (`SEQ_ENGINE_TORQUE`, `0x5A4080`).
    pub torque: [f32; 2],
    /// In race type 8, the dyno's (`0x4FF160`), the four rollers the car's
    /// dyno object posed (`car + 0x1C`, `+0x1E0`, `0x56D1A0`): `0x5A4410`
    /// lifts each wheel by the most they support it (`0x56D4A0`); `None`
    /// anywhere else.
    pub rollers: Option<[crate::dyno::SupportRoller; 4]>,
}

impl NisMover {
    /// `0x5B6FC0` over `car`, whose body is the car's state already (the
    /// sync `0x5A2A60` reads what the last mover left on the car): the null
    /// driver's controls, the governor's top speed, the stores clear and the
    /// constructor's passes of the update and the forces.
    pub fn begin(car: &mut Mellow, ground: &dyn Ground) -> NisMover {
        let nis = NisMover {
            scripted: Scripted {
                target70: [0.0; 3],
                target80: [0.0; 3],
                heading90: 0.0,
                steer_word: 0,
            },
            count: 0,
            dirty: false,
            lock: 1.0,
            burnout: 0.0,
            torque: [0.0; 2],
            rollers: None,
        };
        car.rigid.top_speed = car.spec.top_speed;
        car.wheels.steering_word = 0;
        null_driver(car);
        // `0x5A29A0` with the aero object's first factor, 1.
        let aero = car.spec.aero;
        let downforce = (aero.rear + aero.front) * car.forward_speed.max(0.0);
        mass_and_loads(car, downforce);
        for _ in 0..BUILD_PASSES {
            nis.update(car, ground, SUBSTEP);
        }
        nis
    }

    /// A row of the scene for this car (`0x598ED0`, `0x598EE0`, `0x5A4080`):
    /// `call` 4 the brake lock, 5 the burnout, 6 the engine torque.
    pub fn write(&mut self, call: u32, args: [f32; 2]) {
        match call {
            4 => self.lock = args[0],
            5 => self.burnout = args[0],
            6 => self.torque = args,
            _ => {}
        }
    }

    /// `0x5A40A0` on the car's body: the target `position`, its heading word
    /// `yaw` and the scene's `count`, over the frame's `dt`. A
    /// [`Control::Teleport`] is the caller's to carry out ([`teleport`]),
    /// then [`NisMover::rebuilt`].
    pub fn control(
        &mut self,
        car: &mut Mellow,
        position: V3,
        yaw: u16,
        count: u32,
        dt: f32,
    ) -> Control {
        self.count = count;
        self.scripted.steer_word = car.wheels.steering_word;
        let r = &car.rigid;
        let inputs = CarInputs {
            xy: [r.position[0], r.position[1]],
            axis: [r.matrix[0], r.matrix[1]],
            velocity: r.velocity,
            direction: [r.matrix[0], r.matrix[1], r.matrix[2]],
            dt,
            kind: 5,
        };
        let control = self.scripted.control(position, yaw, count, &inputs);
        if control == Control::Update {
            self.dirty = true;
        }
        car.wheels.steering_word = self.scripted.steer_word;
        control
    }

    /// The mover built again after a teleport (`0x5F52C0` switches the car
    /// to no mover and back): the stores clear and the steering straight,
    /// the targets and the count the adapter set after it (`0x5A43AF`).
    pub fn rebuilt(&self, car: &mut Mellow, ground: &dyn Ground) -> NisMover {
        let mut nis = NisMover::begin(car, ground);
        nis.scripted = Scripted {
            steer_word: 0,
            ..self.scripted
        };
        nis.count = self.count;
        nis.rollers = self.rollers;
        nis
    }

    /// `0x5AB3C0`: one frame of `dt` seconds.
    pub fn frame(&mut self, car: &mut Mellow, dt: f32, ground: &dyn Ground) {
        if dt <= 0.0 {
            return;
        }
        let rigid = &mut car.rigid;
        rigid.spin_damping = true;
        rigid.rest_damping = true;
        if rigid.grounded {
            rigid.angular_momentum[2] /= car.spec.body.grounded_yaw;
            rigid.grounded = false;
        }
        mass_and_loads(car, 0.0);
        null_driver(car);
        push(
            &mut car.rigid,
            dt,
            self.scripted.target70,
            self.scripted.heading90,
            self.count > 3,
        );
        self.dirty = false;
        let n = (dt / SUBSTEP) as i32 + 1;
        let h = dt / n as f32;
        for _ in 0..n {
            let rate = car.rigid.rate();
            car.rigid.integrate(&rate, h);
            self.update(car, ground, h);
            car.rigid.orthonormalize();
        }
        car.write_back();
    }

    /// `0x5A4410`: on the dyno, each wheel's support from the rollers at
    /// where it last probed the ground (`+0x210`, into `+0x1F8`); the body's
    /// update, the wheels' (`0x5AB880`), then the forces (`0x5AB130` with
    /// this class's `0x5AB540`): the loads, the torque rows, no aero (its
    /// factor 0) and the airborne damping.
    fn update(&self, car: &mut Mellow, ground: &dyn Ground, h: f32) {
        if let Some(rollers) = self.rollers.as_ref() {
            car.wheels.support =
                std::array::from_fn(|k| crate::dyno::support_max(rollers, car.wheels.probe[k]));
        }
        car.rigid.update();
        car.wheels.update(&car.rigid, &car.spec, ground, h);
        let speed = forward_speed(&car.rigid);
        car.wheels.spin = wheel_spins(
            speed,
            car.spec.radius,
            car.spec.rear_bias,
            self.burnout,
            self.lock,
        );
        loads(car);
        engine_torque(&mut car.rigid, self.torque);
        car.airborne(&Car::default());
    }
}

/// One frame of a scene's car on this mover, as `0x4309D0` and the car's
/// frame take it: on its first target (`count` 0) the car teleported
/// (`0x5FBD60`) and the mover made (`0x5F46A0(5)`), or made when missing;
/// the scene's rows `writes` written; the adapter's control (`0x5A40A0`)
/// toward `xy` and `yaw` at the car's own height, its teleport carried out;
/// the mover's frame (`0x5AB3C0`). `None` with no time to move.
#[allow(clippy::too_many_arguments)]
pub fn drive(
    mover: &mut Option<NisMover>,
    body: &mut Mellow,
    rating: f32,
    xy: [f32; 2],
    yaw: u16,
    count: u32,
    writes: impl Iterator<Item = (u32, [f32; 2])>,
    dt: f32,
    ground: &dyn Ground,
) -> Option<Control> {
    if count == 0 {
        teleport(body, rating, xy, yaw, ground);
        *mover = Some(NisMover::begin(body, ground));
    } else if mover.is_none() {
        *mover = Some(NisMover::begin(body, ground));
    }
    let nis = mover.as_mut()?;
    for (call, args) in writes {
        nis.write(call, args);
    }
    if dt <= 0.0 {
        return None;
    }
    let z = body.rigid.position[2];
    let control = nis.control(body, [xy[0], xy[1], z], yaw, count, dt);
    if control == Control::Teleport {
        teleport(body, rating, xy, yaw, ground);
        *nis = nis.rebuilt(body, ground);
    }
    nis.frame(body, dt, ground);
    Some(control)
}

/// The null driver's controls (`0x5AB3C0` from `0x423330`'s input): no gas,
/// no brake or handbrake, the gear held.
fn null_driver(car: &mut Mellow) {
    car.wheels.gas = 0.0;
    car.wheels.brake = 0.0;
    car.wheels.selector = HOLD_GEAR;
}

/// `0x5A29A0`: the centre and the mass from the record, the wheels' static
/// loads with `downforce`.
fn mass_and_loads(car: &mut Mellow, downforce: f32) {
    car.rigid.cog = car.spec.body.cog;
    let body = car.spec.body;
    car.rigid.mass_properties(&body);
    car.wheels.preloads(&car.rigid, &car.spec, downforce);
}

/// `0x5AB540`: each wheel's slip and sliding flag, its planar force thrown
/// away, its load alone to the body at the wheel.
fn loads(car: &mut Mellow) {
    for k in 0..4 {
        let arm = car.rigid.arm(car.spec.wheels[k], 0.0);
        car.wheels.sliding[k] = false;
        if car.wheels.contact[k] {
            let steering = (k < 2).then_some(car.wheels.steering_word);
            let [along, across] = slip(
                &car.rigid,
                arm,
                steering,
                car.spec.radius[k],
                car.wheels.spin[k],
            );
            car.wheels.slip[k] = [along, across];
            if (across * across + along * along).sqrt() > SLIDING {
                car.wheels.sliding[k] = true;
            }
        }
        car.wheels.force[k] = [0.0; 2];
        let world = transform(&car.rigid.matrix, [0.0, 0.0, car.wheels.load[k]]);
        car.rigid.apply_force(world, arm);
    }
}

/// `0x5FBD60` through `0x5F52C0` for a car on this mover: put at `xy` on
/// the ground under it (its centre over the ground with the travel at zero,
/// as a racer's grid slot puts it), turned to `yaw`, moving
/// [`TELEPORT_SPEED`] along its nose; the body and wheels made afresh.
pub fn teleport(car: &mut Mellow, rating: f32, xy: [f32; 2], yaw: u16, ground: &dyn Ground) {
    let spec = car.spec.clone();
    let z = car.rigid.position[2];
    let rise = spec.radius[0] - (spec.wheels[0][2] - spec.body.cog[2]);
    let floor = ground
        .under([xy[0], xy[1], z + 2.0])
        .map_or(z - rise, |(height, _)| height);
    let heading = f32::from(yaw) / 65_536.0 * std::f32::consts::TAU;
    *car = Mellow::new(
        spec,
        rating,
        [xy[0], xy[1], floor + rise],
        heading,
        &Car::default(),
        ground,
    );
    let forward = car.rigid.forward();
    let velocity = [
        forward[0] * TELEPORT_SPEED,
        forward[1] * TELEPORT_SPEED,
        forward[2] * TELEPORT_SPEED,
    ];
    let (position, matrix) = (car.rigid.position, car.rigid.matrix);
    car.rigid.set_state(position, &matrix, velocity, [0.0; 3]);
    car.forward_speed = 0.0;
    car.wheels.spin = [0.0; 4];
}

/// A car's state as `0x5A2A60` reads it into a new body: its centre, its
/// rotation, its velocity and its spin.
pub fn sync(car: &mut Mellow, position: V3, rotation: &Mat, velocity: V3, spin: V3) {
    let mut matrix = *rotation;
    matrix[12] = 0.0;
    matrix[13] = 0.0;
    matrix[14] = 0.0;
    matrix[15] = 1.0;
    car.rigid.set_state(position, &matrix, velocity, spin);
    car.forward_speed = forward_speed(&car.rigid);
}

/// The body's rotation with no translation, as the car's state holds it.
pub fn rotation(rigid: &Rigid) -> Mat {
    let mut m = rigid.matrix;
    m[12] = 0.0;
    m[13] = 0.0;
    m[14] = 0.0;
    m[15] = 1.0;
    m
}

/// The body's state as the car holds it (`0x5A2B60`): its centre, its
/// rotation, its velocity and spin, and their angles.
pub fn body_state(rigid: &Rigid) -> CarState {
    crate::car_contact::state_of(rigid.position, rotation(rigid), rigid.velocity, rigid.spin)
}

/// A car on the port's full physics (`vita_vehicle`, its model origin at
/// `position` and `ground_offset` over `state.z`) as the original's state,
/// through the chassis contact's bridge, about the record's centre `cog`.
pub fn vehicle_state(
    state: &VehicleState,
    config: &VehicleConfig,
    position: [f32; 2],
    ground_offset: f32,
    cog: V3,
) -> CarState {
    let velocity = state.origin_velocity(config.yaw_centre());
    PortBody {
        origin: [position[0], position[1], state.z + ground_offset],
        heading: state.heading,
        pitch: state.pitch,
        roll: state.roll,
        yaw_rate: state.yaw_rate,
        pitch_rate: state.pitch_rate,
        roll_rate: state.roll_rate,
        origin_velocity: [velocity[0], velocity[1], state.vertical_speed],
        wheels_in_contact: state.wheels_in_contact(),
        previous_contacts: state.wheels_in_contact(),
    }
    .car_state(cog)
}

/// The original's state `car` written to a car on the port's full physics:
/// its origin, angles, rates and the velocity along and across it, as the
/// chassis contact writes its event's (`main.rs`'s `write_port_body`).
pub fn write_vehicle(
    state: &mut VehicleState,
    config: &VehicleConfig,
    position: &mut [f32; 2],
    ground_offset: f32,
    car: &CarState,
    cog: V3,
    contacts: usize,
) {
    let body = PortBody::from_car_state(car, cog, contacts, contacts);
    let centre = config.yaw_centre();
    *position = [body.origin[0], body.origin[1]];
    state.z = body.origin[2] - ground_offset;
    state.heading = body.heading;
    state.pitch = body.pitch;
    state.roll = body.roll;
    state.yaw_rate = body.yaw_rate;
    state.pitch_rate = body.pitch_rate;
    state.roll_rate = body.roll_rate;
    let (sin, cos) = state.heading.sin_cos();
    let velocity = body.origin_velocity;
    state.longitudinal_speed = cos * velocity[0] + sin * velocity[1];
    state.lateral_speed = (-sin * velocity[0] + cos * velocity[1]) + state.yaw_rate * centre;
    state.vertical_speed = velocity[2];
}

/// What the write-back (`0x5A2B60`) gives a car's wheels, for a car the
/// port draws and smokes through its full-physics state: each wheel's spin
/// and its roll over `dt`, its steering, its travel, its contact and load,
/// its slip and its sliding flag (the burnout's smoke and marks).
pub fn write_wheels(state: &mut VehicleState, car: &Mellow, dt: f32) {
    let up = car.rigid.up();
    for k in 0..4 {
        let wheels = &car.wheels;
        let wheel = &mut state.wheels[k];
        let spin = wheels.spin[k];
        wheel.angular_speed = spin;
        wheel.rotation = (wheel.rotation + spin * dt) % std::f32::consts::TAU;
        state.wheel_rotation[k].angular_velocity = spin;
        state.wheel_rotation[k].angle = wheel.rotation;
        wheel.steer_angle = if k < 2 {
            crate::ai_racer::steering_radians(wheels.steering_word)
        } else {
            0.0
        };
        wheel.suspension_offset = wheels.travel[k];
        wheel.grounded = wheels.contact[k];
        wheel.in_contact = wheels.contact[k];
        wheel.normal_load = wheels.load[k] * 1000.0;
        wheel.longitudinal_slip = wheels.slip[k][0];
        wheel.slip_angle = 0.0;
        wheel.lateral_force = 0.0;
        wheel.friction_use = 0.0;
        wheel.saturated = wheels.sliding[k];
        wheel.sliding = wheels.sliding[k];
        wheel.contact_speed = spin * car.spec.radius[k] + wheels.slip[k][0];
        // The probe at the mount less the radius and the travel up the body.
        wheel.contact_height = wheels.probe[k][2] + (wheels.travel[k] - car.spec.radius[k]) * up[2];
    }
    state.grounded = car.wheels.contact.iter().any(|&c| c);
    state.in_contact = state.grounded;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_mellow::MellowSpec;

    /// `nismvr.py`'s vectors keep the original's stores; ours are `f32`
    /// throughout, so a few ulps apart.
    fn close(a: f32, b: f64, tolerance: f64) -> bool {
        (f64::from(a) - b).abs() <= tolerance * b.abs().max(1.0)
    }

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    struct Flat(f32);

    impl Ground for Flat {
        fn under(&self, _point: V3) -> Option<(f32, V3)> {
            Some((self.0, [0.0, 0.0, 1.0]))
        }
    }

    fn s14(globalb: &[u8]) -> Mellow {
        let spec = MellowSpec::read(globalb, "240SX").expect("the 240SX");
        let z = spec.radius[0] - (spec.wheels[0][2] - spec.body.cog[2]);
        Mellow::new(spec, 5.0, [0.0, 0.0, z], 0.0, &Car::default(), &Flat(0.0))
    }

    /// `nismvr.py`'s body: at (10, 5, 1), level, with the vectors' momenta;
    /// its tensor's diagonal 0.5, 1.5 and 2.5, so the inverse's zz off the
    /// ground 0.4.
    fn vector_body(globalb: &[u8], forward: [f32; 2]) -> Rigid {
        let spec = MellowSpec::read(globalb, "240SX").expect("the 240SX");
        let mut body = spec.body;
        body.mass = 1.4;
        body.tensor = crate::car_hull::IDENTITY;
        body.tensor[0] = 0.5;
        body.tensor[5] = 1.5;
        body.tensor[10] = 2.5;
        let heading = forward[1].atan2(forward[0]);
        let mut rigid = Rigid::new(&body, [10.0, 5.0, 1.0], heading);
        rigid.grounded = false;
        let mut m = rigid.matrix;
        m[0] = forward[0];
        m[1] = forward[1];
        m[4] = -forward[1];
        m[5] = forward[0];
        rigid.matrix = m;
        rigid.velocity = [3.0, 0.5, -0.1];
        rigid.spin = [0.01, -0.02, 0.05];
        rigid.momentum = [4.2, 0.7, -0.14];
        rigid.angular_momentum = [0.0, 0.0, 0.1];
        rigid
    }

    /// A scene car's hydraulics (`0x5A2FD0`, IntroNis15's
    /// `CAR_HYDRAULIC_EXTEND`): the rear pair lifted 0.2 m stands it taller
    /// and nose down on the mellow mover, held at its place; a bounce on the
    /// front pair, once the rear is up, pushes it higher still.
    #[test]
    fn a_scene_cars_hydraulics_lift_it() {
        let Some(globalb) = globalb() else {
            return;
        };
        let settle = |extension: [f32; 4], bounce: [f32; 4]| {
            let mut body = s14(&globalb);
            let mut mover = None;
            let mut lift = crate::car_hydraulics::Lift::default();
            let mut highest = f32::MIN;
            for count in 0..180 {
                let dt = 1.0 / 60.0;
                let ready = lift.step(dt, bounce, extension.map(|e| e / 0.2));
                body.wheels.hydraulics = crate::vita_vehicle::Hydraulics {
                    extension: lift.extension,
                    bounce,
                    ready,
                    ..Default::default()
                };
                drive(
                    &mut mover,
                    &mut body,
                    5.0,
                    [0.0, 0.0],
                    0,
                    count,
                    std::iter::empty(),
                    dt,
                    &Flat(0.0),
                );
                if count > 120 {
                    highest = highest.max(body.rigid.position[2]);
                }
            }
            (body.rigid.position[2], body.rigid.matrix[2], highest)
        };
        let (z, nose, _) = settle([0.0; 4], [0.0; 4]);
        let (lifted, lifted_nose, _) = settle([0.0, 0.0, 0.2, 0.2], [0.0; 4]);
        assert!(lifted > z + 0.05, "{z} -> {lifted}");
        assert!(lifted_nose < nose - 0.01, "{nose} -> {lifted_nose}");
        let (_, _, bounced) = settle([0.0; 4], [0.8, 0.8, 0.0, 0.0]);
        assert!(bounced > z + 0.05, "{z} -> {bounced}");
    }

    /// The dyno's rollers (`0x5A4410`, `0x56D4A0`, race type 8): a roller
    /// right under the front wheels lifts them by its 4.5 cm top, so the
    /// car held at its place stands taller and nose up; without rollers the
    /// support is none.
    #[test]
    fn the_dyno_rollers_lift_the_wheels_over_them() {
        let Some(globalb) = globalb() else {
            return;
        };
        let settle = |rollers: bool| {
            let mut body = s14(&globalb);
            let mut mover: Option<NisMover> = None;
            for count in 0..180 {
                drive(
                    &mut mover,
                    &mut body,
                    5.0,
                    [0.0, 0.0],
                    0,
                    count,
                    std::iter::empty(),
                    1.0 / 60.0,
                    &Flat(0.0),
                );
                if rollers && count == 0 {
                    let x = body.wheels.probe[0][0];
                    let roller = crate::dyno::SupportRoller {
                        position: [x, 0.0, -0.175],
                        forward: [1.0, 0.0, 0.0],
                    };
                    mover.as_mut().expect("made").rollers = Some([roller; 4]);
                }
            }
            (
                body.rigid.position[2],
                body.rigid.matrix[2],
                body.wheels.support,
            )
        };
        let (z, nose, none) = settle(false);
        assert_eq!(none, [0.0; 4]);
        let (lifted, lifted_nose, support) = settle(true);
        assert!(support[0] > 0.04 && support[1] > 0.04, "{support:?}");
        assert_eq!(support[2], 0.0);
        assert!(lifted > z + 0.01, "{z} -> {lifted}");
        assert!(lifted_nose > nose + 0.005, "{nose} -> {lifted_nose}");
    }

    /// `0x5A44A0` late: the impulse to the target's velocity at 0.2 m below
    /// the centre, its moment, and the yaw's angular momentum.
    #[test]
    fn the_late_push_matches_the_vectors() {
        let Some(globalb) = globalb() else {
            return;
        };
        // (target, heading, dt, momentum, angular momentum)
        let cases: [([f32; 3], f32, f32, [f64; 3], [f64; 3]); 4] = [
            (
                [10.2, 5.01, 1.0],
                2.0,
                1.0 / 30.0,
                [8.399991035461426, 0.4200095534324646, -0.14],
                [
                    -0.05599808692932129,
                    -0.8399982452392578,
                    2.5929934978485107,
                ],
            ),
            (
                [9.9, 5.0, 1.0],
                -3.0,
                1.0 / 30.0,
                [-4.200016021728516, 0.0, -0.14],
                [
                    -0.14000000059604645,
                    1.6800031661987305,
                    -3.9519906044006348,
                ],
            ),
            (
                [10.1, 5.0, 1.0],
                359.0,
                1.0 / 30.0,
                [4.200015544891357, 0.0, -0.14],
                [-0.14000000059604645, -3.1e-6, -1.3339967727661133],
            ),
            (
                [11.0, 5.0, 1.0],
                0.0,
                0.001,
                [1004.1998901367188, 0.1984955072402954, -0.14],
                [
                    -0.005015044938772917,
                    -9.999999046325684,
                    -0.02499999850988388,
                ],
            ),
        ];
        for (target, heading, dt, momentum, angular) in cases {
            let mut rigid = vector_body(&globalb, [1.0, 0.0]);
            assert!(
                (rigid.inverse_zz() - 0.4).abs() < 1e-6,
                "{}",
                rigid.inverse_zz()
            );
            let out = push(&mut rigid, dt, target, heading, true);
            assert_eq!(out.word, 0);
            for j in 0..3 {
                assert!(
                    close(rigid.momentum[j], momentum[j], 2e-5)
                        && close(rigid.angular_momentum[j], angular[j], 2e-5),
                    "{target:?} {heading}: {:?} {:?}",
                    rigid.momentum,
                    rigid.angular_momentum
                );
            }
        }
    }

    /// `0x5A44A0` early: the velocity and the yaw rate set, the momenta
    /// through the tensor off the ground (`0x59B9B0`).
    #[test]
    fn the_early_push_matches_the_vectors() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut rigid = vector_body(&globalb, [1.0, 0.0]);
        let out = push(&mut rigid, 1.0 / 30.0, [10.2, 5.01, 1.0], 2.0, false);
        assert!(close(out.yaw, 1.0471974611282349, 1e-5));
        assert!(close(rigid.velocity[0], 5.999993801116943, 1e-5));
        assert!(close(rigid.velocity[1], 0.30000683665275574, 1e-4));
        assert_eq!(rigid.velocity[2], -0.1);
        let want = [
            0.004999999888241291,
            -0.029999999329447746,
            2.6179935932159424,
        ];
        for j in 0..3 {
            assert!(
                close(rigid.angular_momentum[j], want[j], 1e-5),
                "{:?}",
                rigid.angular_momentum
            );
        }
        // A quarter turn, the heading 10 degrees: 80 back in a 60th.
        let mut rigid = vector_body(&globalb, [0.0, 1.0]);
        let out = push(&mut rigid, 1.0 / 60.0, [10.0, 5.1, 1.0], 10.0, false);
        assert_eq!(out.word, 0x4000);
        assert!(close(out.delta, -80.0, 1e-6));
        assert!(close(out.yaw, -83.77579498291016, 1e-5));
        let want = [
            0.014999999664723873,
            -0.009999999776482582,
            -209.43948364257812,
        ];
        for j in 0..3 {
            assert!(
                close(rigid.angular_momentum[j], want[j], 1e-5),
                "{:?}",
                rigid.angular_momentum
            );
        }
    }

    /// `0x5AB880`: the wheels with the road, the burnout's turns, the lock.
    #[test]
    fn the_wheel_spins_match_the_vectors() {
        let r = [0.3, 0.3, 0.32, 0.32];
        let cases: [(f32, f32, f32, f32, [f64; 4]); 8] = [
            (
                5.0,
                1.0,
                0.0,
                1.0,
                [16.66666603088379, 16.66666603088379, 15.625, 15.625],
            ),
            (
                0.05,
                1.0,
                4.0,
                0.0,
                [0.0, 0.0, 25.132741928100586, 25.132741928100586],
            ),
            (
                2.0,
                0.0,
                3.0,
                1.0,
                [25.51622200012207, 25.51622200012207, 6.25, 6.25],
            ),
            (0.0, 0.5, 3.0, 0.0, [0.0; 4]),
            (
                1.0,
                0.5,
                3.0,
                0.5,
                [
                    11.091444969177246,
                    11.091444969177246,
                    21.97455596923828,
                    21.97455596923828,
                ],
            ),
            (
                -2.0,
                1.0,
                2.0,
                1.0,
                [
                    -6.666666507720947,
                    -6.666666507720947,
                    6.316370487213135,
                    6.316370487213135,
                ],
            ),
            (
                -2.0,
                0.5,
                2.0,
                1.0,
                [-6.666666507720947, -6.666666507720947, -6.25, -6.25],
            ),
            (
                3.0,
                0.8,
                1.0,
                1.0,
                [
                    16.283185958862305,
                    16.283185958862305,
                    15.658185005187988,
                    15.658185005187988,
                ],
            ),
        ];
        for (speed, rear, burnout, lock, want) in cases {
            let got = wheel_spins(speed, r, rear, burnout, lock);
            for k in 0..4 {
                assert!(
                    close(got[k], want[k], 1e-6),
                    "{speed} {rear} {burnout} {lock}: {got:?}"
                );
            }
        }
    }

    /// `0x5A46A0`: roll about the nose, pitch about the left, flat.
    #[test]
    fn the_engine_torque_matches_the_vectors() {
        let Some(globalb) = globalb() else {
            return;
        };
        let cases: [(f32, f32, f32, [f64; 2]); 3] = [
            (2.0, 0.0, 0.0, [2.0, 0.0]),
            (0.0, -1.5, 0.0, [0.0, -1.5]),
            (1.0, 0.5, 0.7, [0.44273337721824646, 1.0266387462615967]),
        ];
        for (a, b, heading, want) in cases {
            let mut rigid = vector_body(&globalb, [heading.cos(), heading.sin()]);
            rigid.torque = [0.0; 3];
            engine_torque(&mut rigid, [a, b]);
            assert!(close(rigid.torque[0], want[0], 1e-5) && close(rigid.torque[1], want[1], 1e-5));
            assert_eq!(rigid.torque[2], 0.0);
        }
    }

    /// `0x5AB540`'s slip: rolling free, a standing burnout, a steered wheel.
    #[test]
    fn the_slip_matches_the_vectors() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut rigid = vector_body(&globalb, [1.0, 0.0]);
        rigid.velocity = [5.0, 0.0, 0.0];
        rigid.spin = [0.0; 3];
        let [along, across] = slip(&rigid, [1.2, 0.7, -0.3], Some(0), 0.3, 5.0 / 0.3);
        // The table's sine of a quarter turn is a hair under 1.
        assert!(
            along.abs() < 1e-3 && across.abs() < 1e-5,
            "{along} {across}"
        );
        rigid.velocity = [0.0; 3];
        let [along, _] = slip(&rigid, [-1.3, -0.7, -0.3], None, 0.32, 25.132741928100586);
        assert!(close(along, -8.04247760772705, 1e-5) && along.abs() > SLIDING);
        let mut rigid = vector_body(&globalb, [0.0, 1.0]);
        rigid.velocity = [3.0, 1.0, 0.0];
        rigid.spin = [0.0, 0.0, 0.2];
        let [along, across] = slip(&rigid, [1.2, -0.7, -0.3], Some(1820), 0.3, 9.0);
        // The port's sine is the original's table, the vectors' the library's.
        assert!(close(along, -2.0239531993865967, 2e-3), "{along}");
        assert!(close(across, -3.307591438293457, 2e-3), "{across}");
    }

    /// `0x5AB3C0`'s substeps: `trunc(dt * 70) + 1`.
    #[test]
    fn the_substeps() {
        for (dt, n) in [
            (1.0f32 / 60.0, 2),
            (1.0 / 30.0, 3),
            (0.05, 4),
            (0.1, 8),
            (0.0, 1),
        ] {
            assert_eq!((dt / SUBSTEP) as i32 + 1, n, "{dt}");
        }
    }

    /// A car driven along a straight track at 5 m/s: from the fourth frame
    /// the push keeps it within a few centimetres of the target, its wheels
    /// roll with it and none slides.
    #[test]
    fn a_car_follows_its_track() {
        let Some(globalb) = globalb() else {
            return;
        };
        let ground = Flat(0.0);
        let mut car = s14(&globalb);
        teleport(&mut car, 5.0, [0.0, 0.0], 0, &ground);
        let mut nis = NisMover::begin(&mut car, &ground);
        let dt = 1.0 / 30.0;
        let z = car.rigid.position[2];
        let mut worst = 0.0f32;
        for count in 0..90u32 {
            let x = 5.0 * dt * count as f32;
            let control = nis.control(&mut car, [x, 0.0, z], 0, count, dt);
            assert_ne!(control, Control::Teleport, "frame {count}");
            nis.frame(&mut car, dt, &ground);
            if count > 10 {
                let off = (car.rigid.position[0] - x).hypot(car.rigid.position[1]);
                worst = worst.max(off);
            }
        }
        println!(
            "worst {worst:.3} m, speed {:.2}, spins {:?}, contacts {}",
            car.forward_speed, car.wheels.spin, car.contacts
        );
        assert!(worst < 0.25, "{worst}");
        assert!(
            (car.forward_speed - 5.0).abs() < 0.5,
            "{}",
            car.forward_speed
        );
        assert_eq!(car.contacts, 4);
        for k in 0..4 {
            assert!((car.wheels.spin[k] - 5.0 / car.spec.radius[k]).abs() < 2.0);
            assert!(!car.wheels.sliding[k]);
        }
    }

    /// A standing burnout (`SEQ_BRAKE_LOCK` 0, `SEQ_BURNOUT` 4 on the rear
    /// drive): the fronts locked, the rears at four turns a second, sliding,
    /// and the car held where the track holds it.
    #[test]
    fn a_standing_burnout_spins_the_rears() {
        let Some(globalb) = globalb() else {
            return;
        };
        let ground = Flat(0.0);
        let mut car = s14(&globalb);
        teleport(&mut car, 5.0, [3.0, 2.0], 0x2000, &ground);
        let mut nis = NisMover::begin(&mut car, &ground);
        nis.write(4, [0.0, 0.0]);
        nis.write(5, [4.0, 0.0]);
        let dt = 1.0 / 30.0;
        let z = car.rigid.position[2];
        for count in 0..60u32 {
            nis.control(&mut car, [3.0, 2.0, z], 0x2000, count, dt);
            nis.frame(&mut car, dt, &ground);
        }
        let off = (car.rigid.position[0] - 3.0).hypot(car.rigid.position[1] - 2.0);
        println!(
            "off {off:.3}, spins {:?}, sliding {:?}",
            car.wheels.spin, car.wheels.sliding
        );
        assert!(off < 0.05, "{off}");
        assert_eq!(car.wheels.spin[0], 0.0);
        assert_eq!(car.wheels.spin[1], 0.0);
        for k in 2..4 {
            assert!((car.wheels.spin[k] - 8.0 * std::f32::consts::PI).abs() < 0.01);
            assert!(car.wheels.sliding[k]);
        }
    }

    /// The engine torque row rocks the body: a pitch torque noses it, and
    /// with the row back to 0 the springs bring it level.
    #[test]
    fn the_torque_row_rocks_the_body() {
        let Some(globalb) = globalb() else {
            return;
        };
        let ground = Flat(0.0);
        let mut car = s14(&globalb);
        teleport(&mut car, 5.0, [0.0, 0.0], 0, &ground);
        let mut nis = NisMover::begin(&mut car, &ground);
        let dt = 1.0 / 30.0;
        let z = car.rigid.position[2];
        let mut count = 0u32;
        let mut run = |nis: &mut NisMover, car: &mut Mellow, frames: u32| {
            for _ in 0..frames {
                nis.control(car, [0.0, 0.0, z], 0, count, dt);
                nis.frame(car, dt, &ground);
                count += 1;
            }
        };
        run(&mut nis, &mut car, 30);
        let level = car.rigid.matrix[2];
        nis.write(6, [0.0, 3.0]);
        run(&mut nis, &mut car, 10);
        let pitched = car.rigid.matrix[2];
        nis.write(6, [0.0, 0.0]);
        run(&mut nis, &mut car, 60);
        let after = car.rigid.matrix[2];
        println!("nose z {level:.4} -> {pitched:.4} -> {after:.4}");
        assert!((pitched - level).abs() > 0.005, "{level} {pitched}");
        assert!((after - level).abs() < (pitched - level).abs() * 0.5);
    }

    /// The six race scenes played through with every car on this mover over
    /// flat ground, each on the 240SX's body: what the push makes of each
    /// scene's tracks, and IntroNis13's burnout on the player's car.
    #[test]
    fn the_race_scenes_drive_their_cars() {
        use crate::nis_bundle::game_file;
        use crate::nis_intro::{load, start_line, Intro, Plan, COMMON_FILE};
        use crate::nis_select::Tables;
        use crate::test_track::parse_markers;
        let (Some(common), Some(root_a), Some(root_f), Some(globalb)) = (
            game_file(COMMON_FILE),
            game_file("TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
            game_file("TRACKS/ROUTESL4RF/TrackPosMarkersAll.bin"),
            globalb(),
        ) else {
            return;
        };
        let game = root_a.rsplit_once("/TRACKS").unwrap().0.to_string();
        let tables = Tables::read(&common).unwrap();
        let markers_a = parse_markers(&std::fs::read(&root_a).unwrap());
        let markers_f = parse_markers(&std::fs::read(&root_f).unwrap());
        let dt = 1.0 / 30.0;
        for (scene, cars, track) in [
            (8, 4, 4001),
            (12, 4, 4601),
            (13, 4, 4601),
            (14, 2, 4001),
            (20, 6, 4001),
            (21, 2, 4001),
        ] {
            let markers = if track == 4601 {
                &markers_f
            } else {
                &markers_a
            };
            let (line, angle) = start_line(markers, track, false).unwrap();
            let hash = tables
                .scenes
                .iter()
                .map(|s| s.hash)
                .find(|&h| tables.scene_number(h) == Some(scene))
                .unwrap();
            let bundle = tables.files(hash).unwrap()[0].replace('\\', "/");
            let plan = Plan {
                hash,
                scene,
                camera: 0,
                row: 0,
                candidates: vec![0],
                sidecar: bundle.replace("_BundleB.bun", "_EvtTrk.txt"),
                bundle: bundle.clone(),
                camera_for: Some(0),
                roles: None,
            };
            let loaded = load(&game, &plan).unwrap();
            let mut intro = Intro::new(
                plan,
                loaded,
                ([line[0], line[1]], angle, line[2]),
                cars,
                crate::nis_actions::PLAYER_VOICE,
            );
            let ground = Flat(line[2]);
            let mut bodies: Vec<Mellow> = (0..cars).map(|_| s14(&globalb)).collect();
            let mut movers: Vec<Option<NisMover>> = vec![None; cars];
            let (mut frames, mut teleports, mut worst, mut slid) = (0, 0, 0.0f32, 0);
            let mut fastest = 0.0f32;
            for _ in 0..2_000 {
                let step = intro.step(dt, &|_| None);
                for target in &step.targets {
                    let car = target.pose.car;
                    let writes = step
                        .actions
                        .vehicle
                        .iter()
                        .filter(|row| row.0 == car)
                        .map(|row| (row.1, row.2));
                    let body = &mut bodies[car];
                    let control = drive(
                        &mut movers[car],
                        body,
                        5.0,
                        target.pose.xy,
                        target.pose.yaw,
                        target.count,
                        writes,
                        dt,
                        &ground,
                    );
                    frames += 1;
                    if control == Some(Control::Teleport) && target.count > 0 {
                        teleports += 1;
                    }
                    if target.count > 3 {
                        let p = body.rigid.position;
                        worst =
                            worst.max((p[0] - target.pose.xy[0]).hypot(p[1] - target.pose.xy[1]));
                    }
                    fastest = fastest.max(body.forward_speed.abs());
                    if car == 0 && body.wheels.sliding[2] && body.wheels.sliding[3] {
                        slid += 1;
                    }
                }
                if step.released {
                    break;
                }
            }
            println!(
                "IntroNis{scene:02}: {frames} car frames, {teleports} teleports past the first, worst gap {worst:.3} m, fastest {fastest:.1} m/s, player's rears sliding {slid} frames"
            );
            assert!(frames > 0);
            // The push keeps every car on its track: the adapter's own
            // 1.1 m gate is never what moves one.
            assert_eq!(teleports, 0, "IntroNis{scene:02}");
            assert!(worst < 1.1, "IntroNis{scene:02}: {worst}");
            if scene == 13 {
                // SEQ_CAR_BURNOUT 1 at frame 10 for 152: five, then ten turns
                // a second on the rear-drive 240SX's rears.
                assert!(slid > 100, "{slid}");
            }
        }
    }

    /// The bridge the hand-overs take (the player's car each frame, a drag's
    /// or a drift's racer at the switch and the release): a full-physics
    /// car's state to the original's and back is the same car.
    #[test]
    fn the_vehicle_bridge_round_trips() {
        let config = crate::vita_vehicle::tests::config();
        let mut state = VehicleState::at(0.2, 0.7, config.idle_rpm);
        state.longitudinal_speed = 6.0;
        state.lateral_speed = 0.3;
        state.yaw_rate = 0.4;
        state.pitch = 0.02;
        state.roll = -0.01;
        state.vertical_speed = 0.1;
        let cog = [0.1, 0.0, 0.35];
        let car = vehicle_state(&state, &config, [5.0, -3.0], 0.4, cog);
        let mut back = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let mut position = [0.0; 2];
        write_vehicle(&mut back, &config, &mut position, 0.4, &car, cog, 4);
        let pairs = [
            (position[0], 5.0),
            (position[1], -3.0),
            (back.z, 0.2),
            (back.heading, 0.7),
            (back.pitch, 0.02),
            (back.roll, -0.01),
            (back.longitudinal_speed, 6.0),
            (back.lateral_speed, 0.3),
            (back.yaw_rate, 0.4),
            (back.vertical_speed, 0.1),
        ];
        for (i, (got, want)) in pairs.into_iter().enumerate() {
            assert!((got - want).abs() < 1e-3, "{i}: {got} {want}");
        }
    }

    /// The adapter's teleport (1.1 m off) is the caller's; the mover rebuilt
    /// keeps the targets and the count, clears the stores.
    #[test]
    fn a_far_target_teleports() {
        let Some(globalb) = globalb() else {
            return;
        };
        let ground = Flat(0.0);
        let mut car = s14(&globalb);
        let mut nis = NisMover::begin(&mut car, &ground);
        nis.write(5, [3.0, 0.0]);
        let z = car.rigid.position[2];
        let control = nis.control(&mut car, [5.0, 0.0, z], 0, 7, 1.0 / 30.0);
        assert_eq!(control, Control::Teleport);
        teleport(&mut car, 5.0, [5.0, 0.0], 0, &ground);
        let nis = nis.rebuilt(&mut car, &ground);
        assert_eq!(nis.scripted.target70, [5.0, 0.0, z]);
        assert_eq!(nis.count, 7);
        assert_eq!(nis.burnout, 0.0);
        assert!((car.rigid.position[0] - 5.0).abs() < 1e-4);
        assert!((car.rigid.velocity[0] - TELEPORT_SPEED).abs() < 1e-4);
    }
}
