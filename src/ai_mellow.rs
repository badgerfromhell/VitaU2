//! The mellow mover (item 160, N10 a in
//! `tools/research-opponents/OPPONENTS.md`), read here:
//! the car an ordinary AI racer drives. The original gives a racer full
//! physics only in a drag, a drift or for a while after a contact
//! (`0x5F4400`, `0x41E510`); every other frame it moves on `MeloMvr`
//! (mover 3, `0x5B6D00`): the full car's rigid body (`CRigid`) and, in place
//! of its wheel, suspension, engine and driveline objects, one simplified
//! object (`Melov8r`, `0x5B0030`) that does all four.
//!
//! - **The frame** (`0x5AAD90`, `MeloMvr`'s slot 1): the surfaces' drag
//!   over the wheels down, the movement mode's gravity, damping and aero,
//!   the yaw inertia on or off the ground (its momentum divided by the
//!   record's `+0x270` on leaving it), the body's mass and centre
//!   (`0x5A29A0`), each wheel's static load (`0x5989F0`), the driver's
//!   controls (the steering word, gas, the gear's request, the brake or
//!   half the handbrake), the catch-up's scale (`0x5A3380`), then
//!   `trunc(dt * 70) + 1` substeps.
//! - **A substep** (`0x5AA480`): each object's rate, then explicit Euler;
//!   the objects' updates (`0x5AB0C0`): the body's velocity and spin from
//!   its momenta, and gravity (`0x59C5F0`); the wheels' ground, travel,
//!   load, locks, rpm and gear (`0x5AB190`); the rest test (`0x5A5E20`,
//!   `0x5992B0`); the bump stops' impulses (`0x5A3E80`), and the updates
//!   again when either acted; then the forces (`0x5AB130`): each wheel's
//!   (`0x5A38E0`), the aero (`0x59E620`) and the airborne spin damping
//!   (`0x5A3410`); last the rotation re-orthonormalised (`0x5BB0D0`).
//! - **The wheels**: four spins against the engine's torque at an rpm the
//!   driven wheels set, a viscous brake and the tyre's force through a speed
//!   curve (`0x598AC0`); each wheel's force linear in its slip velocity and
//!   load, at a sliding grip the car's rating sets (0.25 to 0.5) past
//!   0.05 m/s of slip, capped by a friction circle of four times the load
//!   (two in Street X); a locked wheel, or a parked car, holds its slope.
//!
//! The per-wheel lift (`0x5A2FD0`, the hydraulics' words `+0x1EC` to
//! `+0x208`, which only a race intro sets on a scene car):
//! [`Wheels::hydraulics`], each corner's extension lowering its wheel's
//! local point and a bounce's push added to its load (`car_hydraulics`).
//!
//! Not built: the airborne alignment in `0x5A3410` (both its torques are
//! `(cos - 1)` times a positive factor, never past its 1e-5 floor, so it
//! applies nothing), the driver's override turn in `0x5ECF70` (only under
//! `D+0x24C`), the rest test's stuck reset (the mellow path hands it no
//! car), the car-to-car resting
//! that `0x5ED220` also counts (N10 c), and the write-back's skids and wheel
//! visuals (`0x5A2B60`): the port draws from the body.
//!
//! The arithmetic is `f32` at each of the original's stores; nothing of
//! N10 ran on the original, so there are no vectors and the proof is the
//! behaviour: the tests below, and `ai_racer`'s racer on Bayview's race
//! route 4001 (2,500 m on the road, at the governor's 57 m/s) and on the
//! speedway (its hairpins at the friction circle's 4 g).

use crate::ai_driver::{sine_radians, velocity_heading};
use crate::ai_pace::xy;
use crate::car_aero::AeroSpec;
use crate::car_hull::{transform, transpose, Mat, RigidBody, IDENTITY};
use crate::car_suspension::{find_record, AxleSuspension, RECORD_STRIDE};
use crate::chassis_simplex::{cross, normalize};

pub type V3 = [f32; 3];

/// `0x7FC040`: the longest substep, 1/70 s.
pub const SUBSTEP: f32 = 0.014_285_714;
/// `0x7FBEF0`: gravity, and `0x7FC084` in movement mode 1.
pub const GRAVITY: f32 = 9.8;
pub const GRAVITY_MODE_ONE: f32 = 11.0;
/// `0x784240`: an angle word's step, radians.
const WORD: f32 = 9.587_380_2e-5;
/// `0x784254`.
const HALF_PI: f32 = 1.570_796_4;
/// `0x7A1D28`: radians a second to rpm.
const RPM: f32 = 9.549_304;
/// `0x7A1E7C`: metres a second to miles an hour.
const MPH: f32 = 2.236_024_9;
/// `0x7A1970`, `0x7A1974`, `0x7A1978`: the friction circle's coefficient,
/// in Street X (`0x89E7E3`, `0x89010C`), and under the event's flag `0x2000`
/// (`*0x883DAC + 0x94`).
pub const FRICTION: f32 = 4.0;
pub const FRICTION_STREET_X: f32 = 2.0;
pub const FRICTION_EVENT: f32 = 3.2;
/// The track's flag (`+0x94`) for [`FRICTION_EVENT`].
pub const EVENT_FRICTION_FLAG: u32 = 0x2000;

/// The friction circle's coefficient as `0x5A38E0` takes it: 4, Street X's
/// 2 (`0x89E7E3` or `0x89010C`), and the raced track's flag `0x2000`
/// (`*0x883DAC + 0x94`, with a track) over both (N57b B10).
pub fn friction(street_x: bool, track_flags: u32) -> f32 {
    let mut friction = FRICTION;
    if street_x {
        friction = FRICTION_STREET_X;
    }
    if track_flags & EVENT_FRICTION_FLAG != 0 {
        friction = FRICTION_EVENT;
    }
    friction
}

/// `0x7FC92C`: the body's spin damping, per second, over 0 to 10 rad/s.
const SPIN_DAMPING: [f32; 6] = [0.05, 0.05, 0.25, 0.7, 2.0, 5.0];
/// `0x7FC940`: the rest damping's target over `max(|v| / 4, |w| / 2)`.
const REST_TARGET: [f32; 8] = [1.5, 1.0, 0.6, 0.22, 0.06, 0.03, 0.015, 0.0];
/// `0x86B578`, built from `0x7FC8C8`: what of a wheel's force turns back
/// on its spin, by the car's speed.
const TYRE_ARM: [[f32; 2]; 3] = [[0.0, 0.05], [2.0, 0.322], [20.0, 0.5]];
/// `0x86B498`, built from `0x7FC8E0`: the airborne spin damping, by spin.
const AIR_SPIN: [[f32; 2]; 3] = [[0.0, 0.0], [0.1, 0.0], [2.0, 20.0]];
/// `0x7FBF38`: the boost's curve over idle to the redline.
const BOOST: [f32; 9] = [0.3, 0.4, 0.45, 0.5, 0.55, 0.6, 0.7, 1.0, 0.7];
/// `0x7A1798`: the boost's factor by its level (level 0 is none).
const BOOST_LEVEL: [f32; 4] = [1.7, 1.0, 1.4, 1.7];
/// `0x7FC2B8 + 0x144 k`: neutral's change up, by the drive (front, both,
/// rear).
const LAUNCH_BY_DRIVE: [f32; 3] = [1.0, 1.2, 1.1];
/// `0x7A197C`: a wheel's spin inertia.
const WHEEL_INERTIA: f32 = 0.008;

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn column(m: &Mat, c: usize) -> V3 {
    [m[4 * c], m[4 * c + 1], m[4 * c + 2]]
}

/// `0x43C990`: `a` times `b` in the lanes [`transform`] reads.
fn product(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|lane| {
        let (col, row) = (lane / 4, lane % 4);
        (0..4).map(|k| a[k * 4 + row] * b[col * 4 + k]).sum()
    })
}

/// `0x5764D0`: values evenly from `min` at `reciprocal` a step, the index
/// the parameter truncated, the ends held.
fn uniform(values: &[f32], min: f32, reciprocal: f32, x: f32) -> f32 {
    let at = (x - min) * reciprocal;
    let index = at as i32;
    if index < 0 || at < 0.0 {
        return values[0];
    }
    let index = index as usize;
    if index >= values.len() - 1 {
        return values[values.len() - 1];
    }
    let fraction = at - index as f32;
    fraction * values[index + 1] + (1.0 - fraction) * values[index]
}

fn sine(radians: f32) -> f32 {
    sine_radians(f64::from(radians)) as f32
}

/// The ground under a point (`0x5E72E0` through `0x5E7E70`, the query full
/// physics' wheels use): its height and normal, `None` with nothing under.
pub trait Ground {
    fn under(&self, point: V3) -> Option<(f32, V3)>;

    /// Whether the drive geometry at a car's place is loaded, as
    /// `0x5F6CD0` asks each update (the car's `+0x5C0`): a collision grid
    /// attached for its place (`0x5E68D0`), not a polygon found under it;
    /// a world that knows its sections answers so (`world_ground::loaded`).
    /// By default, ground found from 2 m over the place.
    fn loaded(&self, point: V3) -> bool {
        self.under([point[0], point[1], point[2] + 2.0]).is_some()
    }

    /// `0x604740`'s test at a car's place (`no_ground`): a grid attached
    /// there (`0x5E68D0`) and no ground polygon of it at the place, a metre
    /// east or a metre north, at any height (`0x5E7E80`); a world that
    /// knows its sections answers so (`world_ground::off_every_polygon`).
    /// By default never: a world without sections asks no reset.
    fn off_every_polygon(&self, _at: [f32; 2]) -> bool {
        false
    }

    /// `0x5E72E0` from a car's own point (`0x5ECBA0`, `no_ground`): the
    /// height of the ground polygon the original's query takes there in the
    /// grid of the section holding it, none with no grid or no polygon
    /// (`world_ground::original_height`). By default none: a world without
    /// sections finds no car under its ground.
    fn original_height(&self, _point: V3) -> Option<f32> {
        None
    }
}

/// One car's lanes the mellow mover reads. `MeloMvr`'s `carinfo` is the
/// record's `+0x110`; the offsets here are the record's.
#[derive(Clone, Debug, PartialEq)]
pub struct MellowSpec {
    /// `+0x220` the mass, `+0x110` the centre, `+0x230` the tensor, `+0x270`
    /// the yaw's factor on the ground.
    pub body: RigidBody,
    /// `+0x120 + 0x30 i`: each wheel's centre in the model's frame, front
    /// left, front right, rear right, rear left.
    pub wheels: [V3; 4],
    /// `+0x130 + 0x30 i`: each wheel's radius.
    pub radius: [f32; 4],
    /// `+0x280`, `+0x2A0`: the front and rear suspension.
    pub axles: [AxleSuspension; 2],
    /// The gearbox block (`+0x2C0` stock): `+0x00` neutral's change up as a
    /// share of idle to the redline, `+0x08`/`+0x0C` the front and rear
    /// final drives, `+0x10` the rear's share of the drive, `+0x18` the
    /// forward gears (an integer), `+0x20` the ratios, 0 reverse, 1 neutral.
    pub launch: f32,
    pub final_drive: [f32; 2],
    pub rear_bias: f32,
    pub top_gear: i32,
    pub ratios: [f32; 8],
    /// `+0x300`, `+0x304`, `+0x308`: idle, the redline and the limiter, rpm.
    pub idle: f32,
    pub redline: f32,
    pub limiter: f32,
    /// `+0x310`: the torque over idle to the limiter, kN m.
    pub torque: [f32; 9],
    /// `+0x358`: the engine braking over the same, kN m.
    pub engine_braking: [f32; 3],
    /// `+0x370`: the aero's four lanes.
    pub aero: AeroSpec,
    /// `+0x3A0`: the governor's top speed, mph; a descriptor's `+0x900`
    /// takes it away (`0x5B6D00`).
    pub top_speed: f32,
    /// `+0x3BC`: the boost's torque.
    pub boost: f32,
}

impl MellowSpec {
    /// The lanes out of a record's bytes, its gearbox block at `gearbox`.
    pub fn from_record(record: &[u8], gearbox: usize) -> Option<MellowSpec> {
        let f = |at: usize| -> Option<f32> {
            Some(f32::from_le_bytes(record.get(at..at + 4)?.try_into().ok()?))
        };
        let v3 = |at: usize| -> Option<V3> { Some([f(at)?, f(at + 4)?, f(at + 8)?]) };
        let mut tensor = IDENTITY;
        for (lane, value) in tensor.iter_mut().enumerate() {
            *value = f(0x230 + 4 * lane)?;
        }
        let axle = |at: usize| -> Option<AxleSuspension> {
            Some(AxleSuspension {
                progressive: f(at)?,
                rate: f(at + 4)?,
                damper_positive: f(at + 8)?,
                damper_negative: f(at + 12)?,
                anti_roll: f(at + 16)?,
                travel_max: f(at + 20)?,
                travel_min: f(at + 24)?,
            })
        };
        let mut wheels = [[0.0; 3]; 4];
        let mut radius = [0.0; 4];
        for k in 0..4 {
            wheels[k] = v3(0x120 + 0x30 * k)?;
            radius[k] = f(0x130 + 0x30 * k)?;
        }
        let mut ratios = [0.0; 8];
        for (g, ratio) in ratios.iter_mut().enumerate() {
            *ratio = f(gearbox + 0x20 + 4 * g)?;
        }
        let mut torque = [0.0; 9];
        for (k, value) in torque.iter_mut().enumerate() {
            *value = f(0x310 + 4 * k)?;
        }
        let top_gear = i32::from_le_bytes(
            record
                .get(gearbox + 0x18..gearbox + 0x1C)?
                .try_into()
                .ok()?,
        );
        let spec = MellowSpec {
            body: RigidBody {
                mass: f(0x220)?,
                cog: v3(0x110)?,
                tensor,
                grounded_yaw: f(0x270)?,
            },
            wheels,
            radius,
            axles: [axle(0x280)?, axle(0x2A0)?],
            launch: f(gearbox)?,
            final_drive: [f(gearbox + 0x08)?, f(gearbox + 0x0C)?],
            rear_bias: f(gearbox + 0x10)?,
            top_gear,
            ratios,
            idle: f(0x300)?,
            redline: f(0x304)?,
            limiter: f(0x308)?,
            torque,
            engine_braking: [f(0x358)?, f(0x35C)?, f(0x360)?],
            aero: AeroSpec {
                drag: f(0x370)?,
                front: f(0x374)?,
                rear: f(0x378)?,
                preload: f(0x37C)?,
            },
            top_speed: f(0x3A0)?,
            boost: f(0x3BC)?,
        };
        let sane = (0.3..20.0).contains(&spec.body.mass)
            && (1..=6).contains(&spec.top_gear)
            && spec.idle > 0.0
            && spec.idle < spec.redline
            && spec.redline <= spec.limiter
            && spec.radius.iter().all(|r| (0.1..1.0).contains(r));
        sane.then_some(spec)
    }

    /// A car's stock record out of `GLOBALB.BUN`.
    pub fn read(globalb: &[u8], car_name: &str) -> Option<MellowSpec> {
        let record = find_record(globalb, car_name)?;
        MellowSpec::from_record(globalb.get(record..record + RECORD_STRIDE)?, 0x2C0)
    }

    /// The drive's kind: 0 the front, 1 both, 2 the rear (`0x5B0030`).
    pub fn drive(&self) -> usize {
        if self.rear_bias > 0.8 {
            2
        } else {
            usize::from(self.rear_bias >= 0.2)
        }
    }
}

/// `0x5AC7D0` into `Melov8r+0x19C` (up) and `+0x1C0` (down), rpm: neutral's
/// change up the launch's share of idle to the redline, each forward gear's
/// at the redline less 100 (`0x784258`), the top's at the limiter and 500
/// (`0x795AE8`), and each gear's change down where the change up into it
/// lands. The torque-crossover search behind `0x86B33C` never runs (the flag
/// is zero, as `car_driveline::DrivelineSpec::shift_map` found). Then
/// `0x5B0030` scales neutral's by the drive (`0x7FC2B8`).
pub fn shift_table(spec: &MellowSpec) -> ([f32; 9], [f32; 9]) {
    let mut up = [0.0f32; 9];
    let mut down = [0.0f32; 9];
    up[1] = (spec.redline - spec.idle) * spec.launch + spec.idle;
    let end = (spec.top_gear + 1).clamp(2, 7) as usize;
    let mut g = 2;
    while g < end {
        up[g] = spec.redline - 100.0;
        let from = spec.ratios[g];
        down[g + 1] = if from.abs() <= 1.0e-5 {
            0.0
        } else {
            spec.ratios[g + 1] / from * up[g]
        };
        g += 1;
    }
    up[g] = spec.limiter + 500.0;
    up[1] *= LAUNCH_BY_DRIVE[spec.drive()];
    (up, down)
}

/// The rates `0x5AA480` integrates a body by (`0x59C1E0`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct RigidRate {
    velocity: V3,
    matrix: Mat,
    force: V3,
    torque: V3,
    rest: f32,
}

/// The car's rigid body (`CRigid`, `0x5A7F30`), the one full physics moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Rigid {
    /// `+0x20`: the centre of mass in the world.
    pub position: V3,
    /// `+0x30`: the rotation, the body's forward, left and up axes its first
    /// three columns (the lanes [`transform`] reads).
    pub matrix: Mat,
    /// `+0x70`, `+0x80`: linear and angular momentum.
    pub momentum: V3,
    pub angular_momentum: V3,
    /// `+0x90`: the rest damping's state.
    pub rest: f32,
    /// `+0xA0`, `+0xC0`: velocity and spin, from the momenta at each update.
    pub velocity: V3,
    pub spin: V3,
    /// `+0x110`, `+0x120`: the force and torque gathered for the next rate.
    pub force: V3,
    pub torque: V3,
    /// `+0x150`, `+0x154`: the rest and the spin damping.
    pub rest_damping: bool,
    pub spin_damping: bool,
    /// `+0x158`: the yaw's inertia on the ground (`+0x1B0`) or off it.
    pub grounded: bool,
    /// `+0x160`: gravity; 0 holds the body.
    pub gravity: f32,
    /// `+0x164`, `+0x168`.
    pub mass: f32,
    inverse_mass: f32,
    /// `+0x170` off the ground, `+0x1B0` on it (`0x59B940`).
    inverse_inertia: [Mat; 2],
    /// `+0x1F0`: the centre in the model's frame.
    pub cog: V3,
    /// `+0x204`: the governor's top speed, mph; `+0x208` its scale.
    pub top_speed: f32,
    pub top_speed_scale: f32,
}

impl Rigid {
    /// `0x5A7F30` and `0x59B940`, the body at `position` turned `heading`
    /// radians from +x toward +y.
    pub fn new(body: &RigidBody, position: V3, heading: f32) -> Rigid {
        let (s, c) = heading.sin_cos();
        let mut matrix = IDENTITY;
        matrix[0] = c;
        matrix[1] = s;
        matrix[4] = -s;
        matrix[5] = c;
        let mut rigid = Rigid {
            position,
            matrix,
            momentum: [0.0; 3],
            angular_momentum: [0.0; 3],
            rest: 0.0,
            velocity: [0.0; 3],
            spin: [0.0; 3],
            force: [0.0; 3],
            torque: [0.0; 3],
            rest_damping: true,
            spin_damping: true,
            grounded: true,
            gravity: GRAVITY,
            mass: 0.0,
            inverse_mass: 0.0,
            inverse_inertia: [IDENTITY; 2],
            cog: body.cog,
            top_speed: 0.0,
            top_speed_scale: 1.0,
        };
        rigid.mass_properties(body);
        rigid
    }

    /// `0x59B940`: the mass, its inverse, and the inverse tensor off and on
    /// the ground.
    pub(crate) fn mass_properties(&mut self, body: &RigidBody) {
        self.mass = body.mass;
        self.inverse_mass = 1.0 / body.mass;
        self.inverse_inertia = [body.inverse_tensor(false), body.inverse_tensor(true)];
    }

    pub fn forward(&self) -> V3 {
        column(&self.matrix, 0)
    }

    /// A motion handed to the body, as the sync from the car
    /// (`0x5A2A60`) reads what the belt mover left there (`0x59EB90`): its
    /// momentum from `velocity`, its angular momentum the one that turns it
    /// at `yaw_rate` about z.
    pub fn set_motion(&mut self, velocity: V3, yaw_rate: f32) {
        self.momentum = scale(velocity, self.mass);
        self.velocity = velocity;
        let inverse = &self.inverse_inertia[usize::from(self.grounded)];
        let world = product(&product(&self.matrix, inverse), &transpose(&self.matrix));
        let zz = world[10];
        self.angular_momentum = [0.0, 0.0, if zz != 0.0 { yaw_rate / zz } else { 0.0 }];
        self.spin = [0.0, 0.0, yaw_rate];
    }

    pub fn up(&self) -> V3 {
        column(&self.matrix, 2)
    }

    /// `0x59B9B0`: the body put at `position` turned by `matrix` (its
    /// rotation lanes), moving at `velocity` and spinning at `spin`: the
    /// momentum the mass times the velocity; the angular momentum the spin
    /// through the tensor the inverse's diagonal off the ground makes
    /// (`1 / +0x170`, `1 / +0x184`, `1 / +0x198`), turned into the world.
    /// The flag of the ground (`+0x158`) is left as it is.
    pub fn set_state(&mut self, position: V3, matrix: &Mat, velocity: V3, spin: V3) {
        self.position = position;
        self.matrix = *matrix;
        self.momentum = scale(velocity, self.mass);
        let inverse = &self.inverse_inertia[0];
        let diagonal = [1.0 / inverse[0], 1.0 / inverse[5], 1.0 / inverse[10]];
        let mut angular = [0.0f32; 3];
        for (a, inertia) in diagonal.iter().enumerate() {
            let axis = column(&self.matrix, a);
            let along = dot(axis, spin) * inertia;
            angular = add(angular, scale(axis, along));
        }
        self.angular_momentum = angular;
        self.spin = spin;
        self.velocity = velocity;
    }

    /// The inverse tensor's z by z the body turns by now (`+0x1B0 + 0x28`
    /// on the ground, `+0x170 + 0x28` off it).
    pub fn inverse_zz(&self) -> f32 {
        self.inverse_inertia[usize::from(self.grounded)][10]
    }

    /// `0x59BB00`: a force at `arm` from the centre, at most 1,200 kN
    /// (`0x7A1AD8`); its moment, of the force as given, at most 100 kN m
    /// (`0x7A1ADC`).
    pub fn apply_force(&mut self, force: V3, arm: V3) {
        let size = length(force);
        let capped = if size > 1200.0 {
            scale(force, 1200.0 / size)
        } else {
            force
        };
        self.force = add(self.force, capped);
        let mut moment = cross(arm, force);
        let size = length(moment);
        if size > 100.0 {
            moment = scale(moment, 100.0 / size);
        }
        self.torque = add(self.torque, moment);
    }

    /// `0x59BC60`: an impulse at `arm`, at most 1,000 (`0x7A1AE0`), its
    /// moment at most 10 (`0x7A1AE4`).
    pub fn apply_impulse(&mut self, impulse: V3, arm: V3) {
        let size = length(impulse);
        let impulse = if size > 1000.0 {
            scale(impulse, 1000.0 / size)
        } else {
            impulse
        };
        self.momentum = add(self.momentum, impulse);
        let mut moment = cross(arm, impulse);
        let size = length(moment);
        if size > 10.0 {
            moment = scale(moment, 10.0 / size);
        }
        self.angular_momentum = add(self.angular_momentum, moment);
    }

    /// `0x59BC20`.
    pub fn apply_torque(&mut self, torque: V3) {
        self.torque = add(self.torque, torque);
    }

    /// The governor in `0x59C1E0`: past the top speed (its scale times the
    /// record's, and 1.9 mph; 10% less nose up to 10% more nose down over
    /// 0.3 of pitch) a push forward becomes a pull of 0.5 kN, five times the
    /// pitch when more.
    fn govern(&mut self) {
        let limit = self.top_speed_scale * self.top_speed + 1.9;
        let pitch = self.matrix[2];
        let (factor, p) = if pitch <= 0.0 {
            let p = (-pitch).min(0.3);
            ((1.1 - 1.0) / 0.3 * p + 1.0, p)
        } else {
            let p = pitch.min(0.3);
            (1.0 - (1.0 - 0.9) / 0.3 * p, p)
        };
        let planar =
            (self.velocity[0] * self.velocity[0] + self.velocity[1] * self.velocity[1]).sqrt();
        if factor * limit < planar * MPH && dot(self.forward(), self.force) > 0.0 {
            let mut local = transform(&transpose(&self.matrix), self.force);
            local[0] = (-(5.0 * p)).min(-0.5);
            self.force = transform(&self.matrix, local);
        }
    }

    /// `0x59C1E0`: the rates, after the governor; the spin damping, the rest
    /// damping's state (down at 10 a second while above its target, up at
    /// 0.1 below) and the rest damping. `+0x200`'s yaw clamp is full
    /// physics'; this mover leaves it 0.
    pub(crate) fn rate(&mut self) -> RigidRate {
        if self.top_speed != 0.0 {
            self.govern();
        }
        let mut force = self.force;
        let mut torque = self.torque;
        let spin = length(self.spin);
        if self.spin_damping {
            let k = uniform(&SPIN_DAMPING, 0.0, 0.5, spin);
            torque = add(torque, scale(self.angular_momentum, -k));
        }
        let x = (length(self.velocity) / 4.0).max(spin / 2.0);
        let target = uniform(&REST_TARGET, 0.0, 7.0, x);
        let rest = if target <= self.rest { -10.0 } else { 0.1 };
        if self.rest_damping {
            torque = add(torque, scale(self.angular_momentum, -(2.0 * self.rest)));
            force = add(force, scale(self.momentum, -(8.0 * self.rest)));
        }
        // `0x59C120`: each axis turns as the spin crossed with it.
        let mut matrix = [0.0f32; 16];
        for c in 0..3 {
            let turned = cross(self.spin, column(&self.matrix, c));
            matrix[4 * c..4 * c + 3].copy_from_slice(&turned);
        }
        matrix[15] = 1.0;
        RigidRate {
            velocity: self.velocity,
            matrix,
            force,
            torque,
            rest,
        }
    }

    pub(crate) fn integrate(&mut self, rate: &RigidRate, h: f32) {
        self.position = add(self.position, scale(rate.velocity, h));
        for (lane, value) in self.matrix.iter_mut().enumerate() {
            *value += h * rate.matrix[lane];
        }
        self.momentum = add(self.momentum, scale(rate.force, h));
        self.angular_momentum = add(self.angular_momentum, scale(rate.torque, h));
        self.rest += h * rate.rest;
    }

    /// `0x59C5F0`: velocity from momentum (at most 200 m/s above 0.7 t,
    /// `0x7FC6EC`), spin from angular momentum through the inverse tensor in
    /// the world (at most 250 rad/s, the momentum kept), the rest state
    /// floored at zero, the gathered force cleared and gravity applied.
    pub(crate) fn update(&mut self) {
        self.velocity = scale(self.momentum, self.inverse_mass);
        let speed = length(self.velocity);
        if speed > 200.0 && f64::from(self.mass) > 0.7 {
            self.momentum = scale(self.momentum, 200.0 / speed);
            self.velocity = scale(self.momentum, self.inverse_mass);
        }
        let inverse = &self.inverse_inertia[usize::from(self.grounded)];
        let world = product(&product(&self.matrix, inverse), &transpose(&self.matrix));
        self.spin = transform(&world, self.angular_momentum);
        let spin = length(self.spin);
        if spin > 250.0 {
            self.spin = scale(self.spin, 250.0 / spin);
        }
        if self.rest < 0.0 {
            self.rest = 0.0;
        }
        self.force = [0.0; 3];
        self.torque = [0.0; 3];
        if self.gravity > 0.0 {
            self.apply_force([0.0, 0.0, -(self.mass * self.gravity)], [0.0; 3]);
        }
    }

    /// `0x5BB0D0`: forward kept, up from forward across left, left from up
    /// across forward.
    pub(crate) fn orthonormalize(&mut self) {
        let x = normalize(self.forward());
        let z = normalize(cross(x, column(&self.matrix, 1)));
        let y = cross(z, x);
        let mut m = IDENTITY;
        m[0..3].copy_from_slice(&x);
        m[4..7].copy_from_slice(&y);
        m[8..11].copy_from_slice(&z);
        self.matrix = m;
    }

    /// The arm to a point given in the model's frame.
    pub(crate) fn arm(&self, model: V3, lift: f32) -> V3 {
        transform(
            &self.matrix,
            [
                model[0] - self.cog[0],
                model[1] - self.cog[1],
                model[2] - self.cog[2] + lift,
            ],
        )
    }
}

/// The simplified wheels, suspension, engine and driveline (`Melov8r`,
/// `0x5B0030`).
#[derive(Clone, Debug, PartialEq)]
pub struct Wheels {
    /// `+0x20`: each wheel's spin, rad/s, the state `0x5AA480` integrates.
    pub spin: [f32; 4],
    /// `+0x30`: the travel, metres, between the axle's stops; `+0x40` its rate.
    pub travel: [f32; 4],
    pub travel_rate: [f32; 4],
    /// `+0x50`: the load, kN.
    pub load: [f32; 4],
    /// `+0x60`: on the ground.
    pub contact: [bool; 4],
    /// `+0x70`: the force in the car's frame (forward, left), kN, at most 50.
    pub force: [[f32; 2]; 4],
    /// `+0x90`: the slip, m/s: along the wheel less its rolling, and across.
    pub slip: [[f32; 2]; 4],
    /// `+0xB0`: a slip past 6 m/s (`0x7A1994`).
    pub sliding: [bool; 4],
    /// `+0xB4`: locked by the brake.
    pub locked: [bool; 4],
    /// `+0xC4`: past the bump stop, metres.
    pub over: [f32; 4],
    /// `+0xE0`: the ground's normal under each.
    pub normal: [V3; 4],
    /// `+0x120`: the engine, rpm; `+0x124` the gear (0 reverse, 1 neutral).
    pub rpm: f32,
    pub gear: usize,
    /// `+0x128`, `+0x12C`, `+0x130`, `+0x134`: the gas, the brake, the
    /// steering word and the gear's request (-1 the automatic, 0 reverse,
    /// any other the gear held).
    pub gas: f32,
    pub brake: f32,
    pub steering_word: u16,
    pub selector: i32,
    /// `+0x138`: held: no planar force, no damping, gravity alone.
    pub held: bool,
    /// `+0x13C`: the catch-up's scale on the engine's speed and the force;
    /// `+0x140` the grip; `+0x144` the sliding grip.
    pub scale: f32,
    pub grip: f32,
    pub sliding_grip: f32,
    /// `+0x148`: each wheel's static load, kN.
    pub preload: [f32; 4],
    /// `+0x198`: the boost's level, 0 none.
    pub boost_level: usize,
    /// `+0x19C`, `+0x1C0`: the shift table.
    pub up: [f32; 9],
    pub down: [f32; 9],
    /// `+0x1E4`: the race clock's tick a grip ramp ends, 0 with none; while
    /// it runs the wheels push nothing across the ground.
    pub ramp_end: u32,
    /// `+0x1F8`: what lifts each wheel over the ground, added to the
    /// ground's height under it (`0x598D50`); none but on the dyno's
    /// rollers (`0x5A4410`, `dyno::support_max`).
    pub support: [f32; 4],
    /// `+0x210`: where each wheel probed the ground.
    pub probe: [V3; 4],
    /// The hydraulics (`0x5A2FD0`, `car_hydraulics`): each corner's
    /// extension, copied to the wheel's `+0x1E8..` (`0x5A29A0`), and the
    /// bounce; the caller sets it each frame.
    pub hydraulics: crate::vita_vehicle::Hydraulics,
}

impl Wheels {
    /// `0x5B0030`, the car's sliding grip from its rating on 0 to 10
    /// (`0x5B6990(1, -1)`, `car_ratings::rating_of_ten`): 0.25 to 0.5
    /// (`0x7A1964`, `0x7A1968`).
    fn new(spec: &MellowSpec, rating: f32) -> Wheels {
        let (up, down) = shift_table(spec);
        let rating = if rating > 0.0 { rating.min(10.0) } else { 0.0 };
        Wheels {
            spin: [0.0; 4],
            travel: [0.0; 4],
            travel_rate: [0.0; 4],
            load: [0.0; 4],
            contact: [false; 4],
            force: [[0.0; 2]; 4],
            slip: [[0.0; 2]; 4],
            sliding: [false; 4],
            locked: [false; 4],
            over: [0.0; 4],
            normal: [[0.0, 0.0, 1.0]; 4],
            rpm: spec.idle,
            gear: 2,
            gas: 0.0,
            brake: 0.0,
            steering_word: 0,
            selector: -1,
            held: false,
            scale: 1.0,
            grip: 1.0,
            sliding_grip: (0.5 - 0.25) * rating * 0.1 + 0.25,
            preload: [0.0; 4],
            boost_level: 0,
            up,
            down,
            ramp_end: 0,
            support: [0.0; 4],
            probe: [[0.0; 3]; 4],
            hydraulics: Default::default(),
        }
    }

    /// `0x5989F0`: each wheel's static load, the weight and the downforce's
    /// share `+0x37C` split between the axles by the centre's place between
    /// them.
    pub(crate) fn preloads(&mut self, rigid: &Rigid, spec: &MellowSpec, downforce: f32) {
        let centre = rigid.cog[0];
        let front = spec.wheels[0][0] - centre;
        let rear = (front / (front - (spec.wheels[3][0] - centre))) * 0.5;
        let total = downforce * spec.aero.preload + rigid.mass * GRAVITY;
        let front_load = total * (0.5 - rear);
        let rear_load = rear * total;
        self.preload = [front_load, front_load, rear_load, rear_load];
    }

    /// `0x598D50`: each wheel's mount in the world, and the ground's height
    /// and normal under it, the height with the wheel's support (`+0x1F8`).
    fn probe(&mut self, rigid: &Rigid, spec: &MellowSpec, ground: &dyn Ground) -> [f32; 4] {
        let mut heights = [0.0; 4];
        for k in 0..4 {
            let point = add(
                rigid.arm(spec.wheels[k], -self.hydraulics.extension[k]),
                rigid.position,
            );
            self.probe[k] = point;
            heights[k] = match ground.under(point) {
                Some((height, normal)) => {
                    self.normal[k] = normal;
                    height + self.support[k]
                }
                None => point[2] - 1.0e6,
            };
        }
        heights
    }

    /// `0x5A3700`: each wheel's travel, its stops (what passes the bump stop
    /// kept for an impulse), its rate, and the load: a progressive spring and
    /// a damper, each times 0.9 (`0x7A19A0`, `0x7A19A4`), on the static load.
    fn suspension(&mut self, rigid: &Rigid, spec: &MellowSpec, ground: &dyn Ground, h: f32) {
        let heights = self.probe(rigid, spec, ground);
        let up = rigid.up();
        for k in 0..4 {
            let facing = dot(self.normal[k], up);
            let mut reach = -100.0;
            if facing >= 0.001 {
                reach = (heights[k] - self.probe[k][2]) / facing;
            }
            let previous = self.travel[k];
            reach += spec.radius[k];
            let axle = &spec.axles[k / 2];
            if reach >= axle.travel_min {
                if reach <= axle.travel_max {
                    self.travel[k] = reach;
                    self.over[k] = 0.0;
                } else {
                    self.travel[k] = axle.travel_max;
                    self.over[k] = reach - axle.travel_max;
                }
                self.contact[k] = true;
            } else {
                self.travel[k] = axle.travel_min;
                self.contact[k] = false;
                self.over[k] = 0.0;
            }
            let x = self.travel[k];
            let rate = (x - previous) / h.max(1.0e-4);
            self.travel_rate[k] = rate;
            let mut load = 0.0;
            if self.contact[k] {
                let damper = if rate <= 0.0 {
                    axle.damper_negative
                } else {
                    axle.damper_positive
                };
                load = (x.max(0.0) * axle.progressive + 1.0) * axle.rate * 0.9 * x
                    + 0.9 * damper * rate
                    + self.preload[k];
                if load < 0.0 {
                    load = 0.0;
                }
            }
            self.load[k] = load;
        }
        // The bounce's push (`0x5A2FD0`, as the full mover's `0x5A5384`):
        // once the lifted pair is up, each bouncing wheel on the ground
        // pushed by `(0.9 - 0.3 v_up) x amplitude x mass`, kN with the
        // mass in tonnes, `v_up` its point's speed along its ground.
        if self.hydraulics.ready {
            let ground: [f32; 4] =
                std::array::from_fn(|k| if self.contact[k] { 0.0 } else { -1.0 });
            let v_up: [f32; 4] = std::array::from_fn(|k| {
                let arm = add(self.probe[k], scale(rigid.position, -1.0));
                let turn = [
                    rigid.spin[1] * arm[2] - rigid.spin[2] * arm[1],
                    rigid.spin[2] * arm[0] - rigid.spin[0] * arm[2],
                    rigid.spin[0] * arm[1] - rigid.spin[1] * arm[0],
                ];
                dot(add(rigid.velocity, turn), self.normal[k])
            });
            let pushes =
                crate::car_hydraulics::pushes(self.hydraulics.bounce, ground, v_up, rigid.mass);
            for (load, push) in self.load.iter_mut().zip(pushes) {
                *load += push.unwrap_or(0.0);
            }
        }
    }

    /// `0x5AB190`: the suspension; a wheel locks under a brake past 0.95
    /// below 30 rad/s and frees under 0.2; the engine's speed from the
    /// driven wheels; the automatic's changes; the rpm held to idle and the
    /// limiter.
    pub(crate) fn update(&mut self, rigid: &Rigid, spec: &MellowSpec, ground: &dyn Ground, h: f32) {
        self.suspension(rigid, spec, ground, h);
        for k in 0..4 {
            if self.brake > 0.95 && self.spin[k].abs() < 30.0 {
                self.locked[k] = true;
                self.spin[k] = 0.0;
            }
            if self.brake < 0.2 {
                self.locked[k] = false;
            }
        }
        let front = (self.spin[0] + self.spin[1]) * spec.final_drive[0] * 0.5 * RPM;
        let rear = (self.spin[2] + self.spin[3]) * spec.final_drive[1] * 0.5 * RPM;
        let wheels = if spec.rear_bias < 0.2 {
            front
        } else if spec.rear_bias <= 0.8 {
            (rear + front) * 0.5
        } else {
            rear
        };
        let mut rpm = wheels * spec.ratios[self.gear];
        if self.selector == -1 {
            if self.gear < 2 {
                self.gear = 2;
            }
            if (self.gear as i32) - 1 < spec.top_gear {
                loop {
                    let g = self.gear;
                    if rpm <= self.up[g] {
                        break;
                    }
                    self.gear = g + 1;
                    rpm = wheels * spec.ratios[g + 1];
                    if (g as i32) >= spec.top_gear {
                        break;
                    }
                }
            }
            while self.gear >= 3 && rpm < self.down[self.gear] {
                self.gear -= 1;
                rpm = wheels * spec.ratios[self.gear];
            }
        } else if self.selector == 0 {
            self.gear = 0;
            rpm = wheels * spec.ratios[0];
        }
        self.rpm = if rpm < spec.idle {
            spec.idle
        } else if spec.limiter < rpm {
            spec.limiter
        } else {
            rpm
        };
    }

    /// `0x598AC0`: each wheel's spin's rate: the engine's torque at the rpm
    /// (over the scale), less its braking off the gas, and the boost's (its
    /// curve times `+0x3BC` and the level's factor), none at idle under 5%
    /// of gas; through
    /// the gear and a final drive to the wheel's share of the drive; the
    /// brake, viscous to 20 rad/s; less the wheel's force times an arm the
    /// speed sets (`0x86B578`); over 0.008. A locked wheel's is zero. The
    /// front wheels take the rear final drive and the rear the front, as the
    /// original indexes them.
    fn spin_rate(&self, rigid: &Rigid, spec: &MellowSpec) -> [f32; 4] {
        let mut out = [0.0; 4];
        for k in 0..4 {
            if self.locked[k] {
                continue;
            }
            let share = if k < 2 {
                1.0 - spec.rear_bias
            } else {
                spec.rear_bias
            };
            let x = self.rpm / self.scale;
            let drive =
                uniform(&spec.torque, spec.idle, 8.0 / (spec.limiter - spec.idle), x) * self.gas;
            let braking = uniform(
                &spec.engine_braking,
                spec.idle,
                2.0 / (spec.limiter - spec.idle),
                x,
            );
            let mut torque = drive - braking * (1.0 - self.gas);
            if self.boost_level > 0 {
                let boost = uniform(&BOOST, spec.idle, 8.0 / (spec.redline - spec.idle), x);
                torque += boost * spec.boost * BOOST_LEVEL[self.boost_level.min(3)];
            }
            if self.gas < 0.05 && self.rpm == spec.idle {
                torque = 0.0;
            }
            let final_drive = if k < 2 {
                spec.final_drive[1]
            } else {
                spec.final_drive[0]
            };
            let at_wheel = final_drive * spec.ratios[self.gear] * torque * share * 0.5;
            let spin = self.spin[k].clamp(-20.0, 20.0);
            let brake = 2.5 * self.brake * spin * -0.2;
            let (mut a, mut b) = (1.0f32, 1.25f32);
            if self.scale > 1.0 {
                a = ((self.scale - 1.0) * 3.0 + 1.0) * 1.0;
                b = ((self.scale - 1.0) * 2.5 + 1.0) * 1.25;
            }
            let mut arm = xy(&TYRE_ARM, f64::from(length(rigid.velocity))) as f32;
            if share > 0.0 {
                arm /= b * a;
            }
            out[k] = (a * at_wheel + brake - arm * self.force[k][0]) / WHEEL_INERTIA;
        }
        out
    }

    /// `0x5A3E80`: past a bump stop and closing on the ground, a wheel takes
    /// an impulse of 0.2 (`0x7A19A8`) of the closing speed times the mass,
    /// along the normal, at its mount less its travel. Returns their sum.
    fn bump_impulses(&self, rigid: &mut Rigid, spec: &MellowSpec) -> f32 {
        let mut total = 0.0;
        for k in 0..4 {
            if self.over[k] <= 0.0 {
                continue;
            }
            let arm = rigid.arm(spec.wheels[k], self.travel[k]);
            let point = add(rigid.velocity, cross(rigid.spin, arm));
            let closing = -dot(self.normal[k], point);
            if closing > 0.0 {
                let impulse = 0.2 * closing * rigid.mass;
                rigid.apply_impulse(scale(self.normal[k], impulse), arm);
                total += impulse;
            }
        }
        total
    }

    /// `0x5A38E0`: each wheel's force. On the ground: the contact's velocity
    /// in the wheel's frame (the body's yaw rate only), the front wheels
    /// turned by the word; the slip along less the rolling; the grip 1 under
    /// 0.05 m/s of slip times the grip, the sliding grip past it; the forces
    /// against the slips, times the load and 1.25 (`0x7A195C`, `0x7A1960`);
    /// back to the car's frame by the steering. In the world: the friction
    /// circle, the scale's boost, and the slope held (wholly when locked or
    /// parked under a brake past 0.4, across when not sliding). A grip ramp
    /// (`+0x1E4`) takes the planar force away while it runs.
    fn forces(&mut self, rigid: &mut Rigid, spec: &MellowSpec, friction: f32, tick: u32) {
        let mut ramp = false;
        for k in 0..4 {
            let arm = rigid.arm(spec.wheels[k], 0.0);
            self.sliding[k] = false;
            let mut planar = [0.0f32; 2];
            if self.contact[k] {
                let vx = rigid.velocity[0] - arm[1] * rigid.spin[2];
                let vy = arm[0] * rigid.spin[2] + rigid.velocity[1];
                let heading = f32::from(velocity_heading(rigid.matrix[0], rigid.matrix[1])) * WORD;
                let steer = if k < 2 {
                    f32::from(self.steering_word) * WORD
                } else {
                    0.0
                };
                let angle = heading + steer;
                let (c, s) = (sine(angle + HALF_PI), sine(angle));
                let across = c * vy - s * vx;
                let along = (c * vx + s * vy) - spec.radius[k] * self.spin[k];
                self.slip[k] = [along, across];
                let size = (across * across + along * along).sqrt();
                let mut grip = 1.0;
                if 0.05 * self.grip < size {
                    grip = self.sliding_grip * self.grip;
                }
                let left = (self.ramp_end as i64 - tick as i64) as f32 * 0.00025;
                if left > 1.0 {
                    ramp = true;
                    grip *= 1.0 * -0.6 + 1.0;
                } else if left > 0.0 {
                    ramp = true;
                    grip *= left * -0.6 + 1.0;
                }
                if size > 6.0 {
                    self.sliding[k] = true;
                }
                let longitudinal = -(grip * self.load[k] * along * 1.25);
                let lateral = -(grip * self.load[k] * across * 1.25);
                let (c, s) = (sine(steer + HALF_PI), sine(steer));
                planar = [
                    longitudinal * c - lateral * s,
                    lateral * c + longitudinal * s,
                ];
            }
            self.force[k] = planar;
            let local = if self.held {
                [0.0, 0.0, self.load[k]]
            } else {
                [planar[0], planar[1], self.load[k]]
            };
            let mut world = transform(&rigid.matrix, local);
            if self.contact[k] {
                let size = (world[0] * world[0] + world[1] * world[1]).sqrt();
                let cap = friction * self.load[k] * self.grip;
                if cap < size {
                    world[0] *= cap / size;
                    world[1] *= cap / size;
                }
                let over = self.scale - 1.0;
                let boost = if over > 0.0 { over * 2.5 + 1.0 } else { 1.0 };
                world[0] *= boost;
                world[1] *= boost;
                let up = rigid.up();
                let parked = self.brake > 0.4 && length(rigid.velocity) < 0.1;
                if self.locked[k] || parked {
                    let hold = self.load[k] / up[2];
                    world[0] -= hold * up[0];
                    world[1] -= hold * up[1];
                } else if size < cap {
                    let hold = self.load[k] / up[2];
                    world[0] -= rigid.matrix[4].abs() * up[0] * hold;
                    world[1] -= rigid.matrix[5].abs() * up[1] * hold;
                }
            }
            if ramp {
                world[0] = 0.0;
                world[1] = 0.0;
            }
            rigid.apply_force(world, arm);
            let size =
                (self.force[k][0] * self.force[k][0] + self.force[k][1] * self.force[k][1]).sqrt();
            if size > 50.0 {
                self.force[k] = [
                    self.force[k][0] * 50.0 / size,
                    self.force[k][1] * 50.0 / size,
                ];
            }
        }
    }
}

/// The driver's fields the mover takes each frame (`0x5AAD90`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    /// `D+0x1E0`: the front wheels' angle, a word.
    pub steering_word: u16,
    /// `D+0x20C`, `D+0x214`, `D+0x210`.
    pub gas: f32,
    pub brake: f32,
    pub handbrake: f32,
    /// The driver's `virtual20`: -1 the automatic, 0 reverse, any other the
    /// gear held.
    pub selector: i32,
}

/// What the mover reads of its car and the race each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// `+0x38`: the movement mode: 0 and 2 normal; 1 gravity 11, no damping,
    /// the aero by the wheels down.
    pub mode: i32,
    /// `+0x468`: the catch-up's scale, at least 1 (`ai_pace`).
    pub scale: f32,
    /// `+0x4DC`: taken off the drag, `1 - x`; no writer read, 0.
    pub drag_share: f32,
    /// `0x5ED5D0` (`0x61E380` at the car's position): what of 2.5% of the
    /// grip the place takes, 0 to 1.
    pub place_grip: f32,
    /// `+0x428`: not identified (no writer in the original's code); the rest test
    /// leaves a car on the gas alone only while it is past 2.
    pub count_428: i32,
    /// `+0x434 == 1`: the rest test may hold a car on the gas.
    pub flag_434: bool,
    /// `0x5EBFA0`: the car's reset timer running; the rest test waits.
    pub resetting: bool,
    /// The race clock, ticks (`0x86518C`).
    pub tick: u32,
    /// The friction circle: [`FRICTION`], [`FRICTION_STREET_X`] or
    /// [`FRICTION_EVENT`].
    pub friction: f32,
    /// A drift race (`0x401950`'s gate): the aero's alignment to its fourth
    /// power.
    pub drift: bool,
    /// Each wheel's surface's drag (`0x800F10 + surface * 0x98`), 1 on
    /// every road.
    pub surface: [f32; 4],
}

impl Default for Car {
    fn default() -> Car {
        Car {
            mode: 0,
            scale: 1.0,
            drag_share: 0.0,
            place_grip: 0.0,
            count_428: 3,
            flag_434: false,
            resetting: false,
            tick: 0,
            friction: FRICTION,
            drift: false,
            surface: [1.0; 4],
        }
    }
}

/// A car on the mellow mover (`MeloMvr`).
#[derive(Clone, Debug)]
pub struct Mellow {
    pub spec: MellowSpec,
    pub rigid: Rigid,
    pub wheels: Wheels,
    /// The aero object's fields (`MeloMvr+0x28`): `+8` the scale (the
    /// speed's divisor), `+0xC` `1 - car+0x4DC`, `+0x10` the gas, `+0x14` a
    /// quarter a wheel down, `+0x30` the mode's factor, `+0x34` the surface.
    aero_scale: f32,
    aero_draft: f32,
    aero_gas: f32,
    aero_contact: f32,
    aero_mode: f32,
    aero_surface: f32,
    /// `MeloMvr+0x5C`: the rest test's state, 0 free, 1 settling, 2 held.
    pub rest_state: i32,
    /// What the write-back (`0x5A2B60`) leaves on the car for the next
    /// frame: `+0x424` the wheels down, `+0x42C` the forward speed.
    pub contacts: usize,
    pub forward_speed: f32,
    /// The bump stops' impulses (`0x5A3E80`) since the last take, t m/s:
    /// the bottom-out's `+0x370..+0x37C` (`0x5F5730`, item 211).
    pub bottom_shock: f32,
}

impl Mellow {
    /// `0x5B6D00` and its sync (`0x5A2A60`): the car at rest, its centre of
    /// mass at `position`, heading `heading`; `rating` the car's on 0 to 10.
    pub fn new(
        spec: MellowSpec,
        rating: f32,
        position: V3,
        heading: f32,
        car: &Car,
        ground: &dyn Ground,
    ) -> Mellow {
        let mut rigid = Rigid::new(&spec.body, position, heading);
        rigid.top_speed = spec.top_speed;
        let wheels = Wheels::new(&spec, rating);
        let mut mellow = Mellow {
            spec,
            rigid,
            wheels,
            aero_scale: 1.0,
            aero_draft: 1.0,
            aero_gas: 0.0,
            aero_contact: 0.0,
            aero_mode: 1.0,
            aero_surface: 1.0,
            rest_state: 0,
            contacts: 0,
            forward_speed: 0.0,
            bottom_shock: 0.0,
        };
        mellow.wheels.preloads(&mellow.rigid, &mellow.spec, 0.0);
        for _ in 0..2 {
            mellow.update_and_force(SUBSTEP, car, ground);
        }
        mellow.write_back();
        // The settling's impulses are the construction's, not a landing's.
        mellow.bottom_shock = 0.0;
        mellow
    }

    /// `0x5AAD90`: one frame of `dt` seconds.
    pub fn frame(&mut self, dt: f32, controls: &Controls, car: &Car, ground: &dyn Ground) {
        let mut surface = 1.0;
        if self.contacts > 0 {
            let sum: f32 = (0..4)
                .filter(|&k| self.wheels.contact[k])
                .map(|k| car.surface[k])
                .sum();
            surface = sum / self.contacts as f32;
        }
        let mut grounded = false;
        if self.wheels.held {
            self.rigid.rest_damping = false;
            self.rigid.spin_damping = false;
            self.rigid.gravity = GRAVITY;
            self.aero_mode = 0.0;
        } else {
            match car.mode {
                0 | 2 => {
                    self.rigid.rest_damping = true;
                    self.rigid.spin_damping = true;
                    self.rigid.gravity = GRAVITY;
                    self.aero_mode = 1.0;
                    self.aero_surface = surface;
                    grounded = true;
                }
                1 => {
                    self.rigid.rest_damping = false;
                    self.rigid.spin_damping = false;
                    self.rigid.gravity = GRAVITY_MODE_ONE;
                    self.aero_mode = self.contacts as f32 * 0.25;
                    self.aero_surface = 1.0;
                }
                _ => {}
            }
            if self.contacts == 0 {
                grounded = false;
            }
        }
        if self.rigid.grounded != grounded {
            if !grounded {
                self.rigid.angular_momentum[2] /= self.spec.body.grounded_yaw;
            }
            self.rigid.grounded = grounded;
        }
        // `0x5A29A0`: the body's centre and mass, the wheels' static loads.
        self.rigid.cog = self.spec.body.cog;
        let body = self.spec.body;
        self.rigid.mass_properties(&body);
        let downforce = (self.spec.aero.rear + self.spec.aero.front)
            * self.aero_mode
            * self.forward_speed.max(0.0);
        self.wheels.preloads(&self.rigid, &self.spec, downforce);
        self.wheels.steering_word = controls.steering_word;
        self.wheels.gas = controls.gas;
        self.wheels.selector = controls.selector;
        let half = controls.handbrake * 0.5;
        self.wheels.brake = if controls.brake > half {
            controls.brake
        } else {
            half
        };
        self.aero_gas = controls.gas;
        self.aero_contact = self.contacts as f32 * 0.25;
        // `0x5A3380`: the catch-up's scale (`0x7FC0A0` is set).
        self.aero_scale = car.scale;
        self.aero_draft = 1.0 - car.drag_share;
        self.rigid.top_speed_scale = car.scale;
        self.wheels.grip = car.scale;
        self.wheels.scale = car.scale;
        self.wheels.grip *= 1.0 - car.place_grip * (1.0 - 0.975);
        let n = (dt / SUBSTEP) as i32 + 1;
        let h = dt / n as f32;
        for _ in 0..n {
            let rate = self.rigid.rate();
            let spin_rate = self.wheels.spin_rate(&self.rigid, &self.spec);
            self.rigid.integrate(&rate, h);
            for (spin, rate) in self.wheels.spin.iter_mut().zip(spin_rate) {
                *spin += h * rate;
            }
            self.update_and_force(h, car, ground);
            self.rigid.orthonormalize();
        }
        self.write_back();
    }

    /// The body put where a remote car's snapshots have it and brought in
    /// step (`0x5F8810`, then `0x5A2A60`): the state written, the body and
    /// the wheels updated twice, the wheels' spins kept. The bump stops'
    /// impulses are the placing's, not a landing's.
    pub fn place(
        &mut self,
        position: V3,
        matrix: &Mat,
        velocity: V3,
        spin: V3,
        car: &Car,
        ground: &dyn Ground,
    ) {
        let shock = self.bottom_shock;
        for _ in 0..2 {
            self.rigid.set_state(position, matrix, velocity, spin);
            self.update_and_force(SUBSTEP, car, ground);
        }
        self.rigid.set_state(position, matrix, velocity, spin);
        self.write_back();
        self.bottom_shock = shock;
    }

    fn update_all(&mut self, h: f32, ground: &dyn Ground) {
        self.rigid.update();
        self.wheels.update(&self.rigid, &self.spec, ground, h);
    }

    /// `0x5AB0C0` and `0x5AB130`.
    fn update_and_force(&mut self, h: f32, car: &Car, ground: &dyn Ground) {
        self.update_all(h, ground);
        let acted = self.rest_test(car);
        let pushed = self.wheels.bump_impulses(&mut self.rigid, &self.spec);
        self.bottom_shock += pushed;
        if acted || pushed > 0.0 {
            self.update_all(h, ground);
        }
        if self.rest_state == 2 {
            self.wheels.brake = 1.0;
        }
        self.wheels
            .forces(&mut self.rigid, &self.spec, car.friction, car.tick);
        self.aero(car.drift);
        self.airborne(car);
    }

    /// `0x5992B0`'s state: 0 free; past a gas of 0.3 on the ground (with
    /// `+0x428` past 2) or past 0.7 m/s or rad/s, or tilted past 0.15 on the
    /// ground, or resetting, or neither supported nor held already, free;
    /// else 2 under 0.25 m/s and rad/s, 1 above.
    fn rest_of(&self, car: &Car) -> i32 {
        let driving =
            self.wheels.gas > 0.3 && !car.flag_434 && self.contacts > 0 && car.count_428 > 2;
        if driving {
            return 0;
        }
        let speed = length(self.rigid.velocity);
        let spin = length(self.rigid.spin);
        if speed > 0.7 || spin > 0.7 {
            return 0;
        }
        let level = self.rigid.matrix[2].abs() <= 0.15 && self.rigid.matrix[6].abs() <= 0.15;
        if !level && self.contacts > 0 {
            return 0;
        }
        if car.resetting {
            return 0;
        }
        let supported = self.contacts > 0;
        if !supported && self.rest_state != 2 {
            return 0;
        }
        if speed <= 0.25 && spin <= 0.25 {
            2
        } else {
            1
        }
    }

    /// `0x5A5E20` on the mellow path: free keeps gravity (11 in mode 1);
    /// settling takes 5% of both momenta a substep (`0x7A1A5C`); held zeroes
    /// them and gravity. Whether it acted.
    fn rest_test(&mut self, car: &Car) -> bool {
        let state = self.rest_of(car);
        self.rest_state = state;
        let rigid = &mut self.rigid;
        let gravity = if car.mode == 1 {
            GRAVITY_MODE_ONE
        } else {
            GRAVITY
        };
        match state {
            0 => {
                rigid.gravity = gravity;
                false
            }
            1 => {
                rigid.momentum = scale(rigid.momentum, 0.95);
                rigid.angular_momentum = scale(rigid.angular_momentum, 0.95);
                rigid.gravity = gravity;
                true
            }
            _ => {
                rigid.momentum = [0.0; 3];
                rigid.angular_momentum = [0.0; 3];
                rigid.gravity = 0.0;
                true
            }
        }
    }

    /// `0x59E620` with this mover's fields: the drag against the velocity
    /// (twice the lane off the gas, the surface's, `1 - car+0x4DC`, the
    /// speed over the scale), at the centre and, on the ground, 0.1 m below
    /// off the gas (`0x7FBED4`); the downforce down the body at a metre ahead
    /// and behind, by the nose's alignment with the velocity.
    fn aero(&mut self, drift: bool) {
        let rigid = &mut self.rigid;
        let lanes = self.spec.aero;
        let speed = length(rigid.velocity) / self.aero_scale;
        let drag = -(((2.0 - 1.0) * (1.0 - self.aero_gas) + 1.0)
            * self.aero_surface
            * self.aero_draft
            * lanes.drag
            * speed
            * self.aero_mode);
        let mut arm = [0.0; 3];
        if self.aero_contact >= 0.5 {
            arm[2] = (1.0 - self.aero_gas) * -0.1;
        }
        rigid.apply_force(scale(rigid.velocity, drag), arm);
        let mut up = rigid.matrix[10].max(0.0);
        if self.aero_contact >= 0.5 {
            up = 1.0;
        }
        let direction = if speed > 1.0e-4 {
            scale(rigid.velocity, 1.0 / speed)
        } else {
            [1.0, 0.0, 0.0]
        };
        let aligned = dot(direction, rigid.forward()).max(0.0);
        let f = if drift {
            aligned * aligned * aligned * aligned
        } else {
            (aligned * aligned).max(0.4)
        };
        let (front, rear) = if self.aero_contact == 0.0 {
            let total = (lanes.rear + lanes.front) * f * up * speed;
            (0.4 * total, 0.41 * total)
        } else {
            (f * lanes.front * up * speed, f * lanes.rear * up * speed)
        };
        let force = transform(&rigid.matrix, [0.0, 0.0, -(front * self.aero_mode)]);
        let at = transform(&rigid.matrix, [1.0, 0.0, 0.0]);
        rigid.apply_force(force, at);
        let force = transform(&rigid.matrix, [0.0, 0.0, -(rear * self.aero_mode)]);
        let at = transform(&rigid.matrix, [-1.0, 0.0, 0.0]);
        rigid.apply_force(force, at);
    }

    /// `0x5A3410`: with fewer than two wheels down, outside mode 1 and not
    /// held, the spin damped by `0x86B498` times the mass.
    pub(crate) fn airborne(&mut self, car: &Car) {
        if car.mode == 1 || self.wheels.held || self.contacts >= 2 {
            return;
        }
        let rigid = &mut self.rigid;
        let k = -(xy(&AIR_SPIN, f64::from(length(rigid.spin))) as f32 * rigid.mass);
        rigid.apply_torque(scale(rigid.spin, k));
    }

    /// The fields `0x5A2B60` writes to the car that the next frame reads.
    pub(crate) fn write_back(&mut self) {
        self.contacts = self.wheels.contact.iter().filter(|&&c| c).count();
        self.forward_speed = dot(self.rigid.forward(), self.rigid.velocity);
    }

    /// The body's heading, radians from +x toward +y.
    pub fn heading(&self) -> f32 {
        self.rigid.matrix[1].atan2(self.rigid.matrix[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// The friction circle's coefficient (`0x5A38E0`): the track's event
    /// flag over Street X over the default; its other bits read nothing.
    #[test]
    fn the_friction_takes_the_tracks_event_flag_last() {
        assert_eq!(friction(false, 0), FRICTION);
        assert_eq!(friction(true, 0), FRICTION_STREET_X);
        assert_eq!(friction(false, 0x2010), FRICTION_EVENT);
        assert_eq!(friction(true, 0x2000), FRICTION_EVENT);
        assert_eq!(friction(false, 0x808), FRICTION);
        assert_eq!(friction(true, 0x808), FRICTION_STREET_X);
    }

    /// Flat ground at a height.
    pub struct Flat(pub f32);

    impl Ground for Flat {
        fn under(&self, _point: V3) -> Option<(f32, V3)> {
            Some((self.0, [0.0, 0.0, 1.0]))
        }
    }

    /// The canon 240SX standing on flat ground at z = 0, its rating 5.
    fn s14(globalb: &[u8]) -> Mellow {
        let spec = MellowSpec::read(globalb, "240SX").expect("the 240SX");
        // The centre over the ground with the travel at zero: the wheel's
        // radius less its centre's height under the centre of mass.
        let z = spec.radius[0] - (spec.wheels[0][2] - spec.body.cog[2]);
        Mellow::new(spec, 5.0, [0.0, 0.0, z], 0.0, &Car::default(), &Flat(0.0))
    }

    #[test]
    fn the_240sx_reads() {
        let Some(globalb) = globalb() else {
            return;
        };
        let spec = MellowSpec::read(&globalb, "240SX").expect("the 240SX");
        assert_eq!(spec.body.mass, 1.22);
        assert_eq!(spec.top_gear, 5);
        assert!((spec.ratios[2] - 3.321).abs() < 1e-5);
        assert!((spec.ratios[6] - 0.9).abs() < 1e-5);
        assert!(spec.final_drive.iter().all(|d| (d - 4.083).abs() < 1e-5));
        assert_eq!(spec.rear_bias, 1.0);
        assert_eq!(
            (spec.idle, spec.redline, spec.limiter),
            (800.0, 6500.0, 7000.0)
        );
        assert_eq!(spec.top_speed, 130.0);
        assert!(spec.radius.iter().all(|r| (r - 0.3135).abs() < 1e-4));
        assert_eq!(spec.axles[0].rate, 37.0);
        assert!((spec.axles[1].travel_min + 0.16).abs() < 1e-6);
        assert_eq!(spec.drive(), 2);
    }

    /// `0x5AC7D0` on the 240SX: each change up at 6,400, the top's at
    /// 7,500, each down where the change up lands; neutral's 5,360 times
    /// the rear drive's 1.1.
    #[test]
    fn the_shift_table() {
        let Some(globalb) = globalb() else {
            return;
        };
        let spec = MellowSpec::read(&globalb, "240SX").unwrap();
        let (up, down) = shift_table(&spec);
        assert!((up[1] - 5360.0 * 1.1).abs() < 0.01, "{up:?}");
        assert_eq!(&up[2..6], &[6400.0; 4]);
        assert_eq!(up[6], 7500.0);
        assert!((down[3] - 1.902 / 3.321 * 6400.0).abs() < 0.01, "{down:?}");
        assert!((down[6] - 0.9 * 6400.0).abs() < 0.01, "{down:?}");
    }

    /// Left on flat ground with no gas, the car keeps its four wheels down,
    /// its loads carry its weight, and the rest test holds it.
    #[test]
    fn a_car_settles_and_is_held() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut car = s14(&globalb);
        let z0 = car.rigid.position[2];
        for _ in 0..180 {
            car.frame(
                1.0 / 60.0,
                &Controls::default(),
                &Car::default(),
                &Flat(0.0),
            );
        }
        let weight = car.rigid.mass * GRAVITY;
        let loads: f32 = car.wheels.load.iter().sum();
        println!(
            "z {:.4} -> {:.4}, loads {:?}, sum {loads:.3} of {weight:.3}, state {}",
            z0, car.rigid.position[2], car.wheels.load, car.rest_state
        );
        assert_eq!(car.contacts, 4);
        assert!((loads - weight).abs() < 0.05 * weight, "{loads} {weight}");
        assert!((car.rigid.position[2] - z0).abs() < 0.05);
        assert!(length(car.rigid.velocity) < 0.01);
        assert_eq!(car.rest_state, 2);
    }

    /// Item 211: the racers' bottom-out reads the bump stops' impulses
    /// (`0x5A3E80`); a car at rest gathers none, one dropped from a metre
    /// at 6 m/s gathers them, and a take empties the sum.
    #[test]
    fn a_hard_landing_fills_the_bottom_shock() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut car = s14(&globalb);
        assert_eq!(car.bottom_shock, 0.0, "the settling is not a landing");
        for _ in 0..30 {
            car.frame(
                1.0 / 60.0,
                &Controls::default(),
                &Car::default(),
                &Flat(0.0),
            );
        }
        assert!(car.bottom_shock < 1.0e-3, "{}", car.bottom_shock);
        car.bottom_shock = 0.0;
        car.rest_state = 0;
        car.rigid.position[2] += 1.0;
        car.rigid.velocity = [0.0, 0.0, -6.0];
        car.rigid.momentum = [0.0, 0.0, -6.0 * car.rigid.mass];
        car.rigid.gravity = GRAVITY;
        for _ in 0..60 {
            car.frame(
                1.0 / 60.0,
                &Controls::default(),
                &Car::default(),
                &Flat(0.0),
            );
        }
        // About 2.2 t m/s on the 240SX, all four wheels at their stops.
        assert!(car.bottom_shock > 1.0, "{}", car.bottom_shock);
    }

    /// Full gas in the automatic: it pulls away, climbs the gears to the top,
    /// keeps the engine between idle and the limiter, and the governor holds
    /// it near 130 mph. The low gears hunt once each: a change down sits
    /// where the change up into the gear lands (`0x5AC7D0`), and the driven
    /// wheels' slip falls with the torque after a change up.
    #[test]
    fn full_gas_climbs_the_gears() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut car = s14(&globalb);
        let controls = Controls {
            gas: 1.0,
            selector: -1,
            ..Controls::default()
        };
        let mut gears = vec![car.wheels.gear];
        let mut hundred = None;
        for frame in 0..(60 * 60) {
            car.frame(1.0 / 60.0, &controls, &Car::default(), &Flat(0.0));
            if gears.last() != Some(&car.wheels.gear) {
                gears.push(car.wheels.gear);
            }
            if hundred.is_none() && car.forward_speed >= 100.0 / 3.6 {
                hundred = Some(frame as f32 / 60.0);
            }
            assert!(car.wheels.rpm >= 800.0 && car.wheels.rpm <= 7000.0);
        }
        let mph = car.forward_speed * MPH;
        println!(
            "0-100 km/h {hundred:?} s, gears {gears:?}, {mph:.1} mph after 60 s, y {:.2}",
            car.rigid.position[1]
        );
        assert_eq!(gears.last(), Some(&6));
        assert!(
            gears.windows(2).all(|w| w[0].abs_diff(w[1]) == 1),
            "{gears:?}"
        );
        assert!(gears.len() <= 12, "{gears:?}");
        let hundred = hundred.expect("100 km/h");
        assert!((3.0..15.0).contains(&hundred), "{hundred}");
        assert!(mph < 133.0 && mph > 100.0, "{mph}");
        assert!(car.rigid.position[1].abs() < 1.0);
    }

    /// From 30 m/s the brake locks the wheels under 30 rad/s and stops the
    /// car at the friction circle: four times the weight, 4 g.
    #[test]
    fn the_brake_stops_it() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut car = s14(&globalb);
        let gas = Controls {
            gas: 1.0,
            selector: -1,
            ..Controls::default()
        };
        while car.forward_speed < 30.0 {
            car.frame(1.0 / 60.0, &gas, &Car::default(), &Flat(0.0));
        }
        let start = car.rigid.position[0];
        let brake = Controls {
            brake: 1.0,
            selector: -1,
            ..Controls::default()
        };
        let mut frames = 0;
        while car.forward_speed > 0.1 && frames < 600 {
            car.frame(1.0 / 60.0, &brake, &Car::default(), &Flat(0.0));
            frames += 1;
        }
        let distance = car.rigid.position[0] - start;
        println!(
            "stopped in {:.2} s over {distance:.1} m, locked {:?}",
            frames as f32 / 60.0,
            car.wheels.locked
        );
        assert!(frames < 600);
        let least = 30.0 * 30.0 / (2.0 * FRICTION * GRAVITY);
        assert!(
            distance > 0.97 * least && distance < 1.5 * least,
            "{distance} {least}"
        );
        assert!(car.wheels.locked.iter().all(|&l| l));
    }

    /// At 20 m/s, a held turn to the left: the car yaws left on a steady
    /// circle, its sideways pull under the friction circle's four g.
    #[test]
    fn a_steady_turn() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut car = s14(&globalb);
        let gas = Controls {
            gas: 1.0,
            selector: -1,
            ..Controls::default()
        };
        while car.forward_speed < 20.0 {
            car.frame(1.0 / 60.0, &gas, &Car::default(), &Flat(0.0));
        }
        // Five degrees of wheel, held at about 20 m/s.
        let word = (5.0f32.to_radians() / WORD) as u16;
        let mut yaw_rate = 0.0;
        for _ in 0..(60 * 5) {
            let gas = if car.forward_speed < 20.0 { 0.6 } else { 0.0 };
            let turn = Controls {
                steering_word: word,
                gas,
                selector: -1,
                ..Controls::default()
            };
            car.frame(1.0 / 60.0, &turn, &Car::default(), &Flat(0.0));
            yaw_rate = car.rigid.spin[2];
        }
        let speed = length(car.rigid.velocity);
        let lateral = speed * yaw_rate;
        println!(
            "speed {speed:.1} m/s, yaw {yaw_rate:.3} rad/s, radius {:.1} m, {:.2} g",
            speed / yaw_rate,
            lateral / GRAVITY
        );
        assert!(yaw_rate > 0.05, "{yaw_rate}");
        assert!(lateral / GRAVITY < 4.0);
        assert_eq!(car.contacts, 4);
    }
}
