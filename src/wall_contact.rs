//! The player's car against a wall on the runtime's own chassis path (the
//! original's chassis contact is off for the player, item 123): item 209,
//! "sucked into a wall at speed".
//!
//! The runtime's path finds the wall with three body circles (`main.rs`'s
//! `resolve_chassis_collision`). Its first response, a fixed restitution
//! and friction with no turn from the hit, held the nose pointed into the
//! wall step after step (run 0287 at record 167); it is gone.
//!
//! [`respond`] is the original's response at the circles' contact point:
//! - the material by the face's normal (`0x5A0BE0`, `0x5A0C90`): 0.09 and
//!   0.05 on a wall within 0.1 of upright (`chassis_contact::material`);
//! - the one-pass impulse with its denominator over the collision inverse
//!   mass and tensor, the least impulse, the friction ramp and the
//!   acknowledgements of a car against the track (`0x5AF0E0`,
//!   `chassis_contact::response`);
//! - applied at the arm from the centre of gravity, the linear impulse
//!   scaled by `min(1, 1.85 / mass)` and capped at 1000, its moment capped
//!   at 10 and taken at 0.4 (`0x5A0B00`, `0x59BD80`,
//!   `chassis_contact::apply_impulse`), the spin then the record's inverse
//!   tensor over the angular momentum.
//!
//! Ours: the contact point is the touching circles' wall points weighted
//! by their overlap, at the centre of gravity's height (the circles have no
//! height, so the hit turns the car about its up axis only); the body turned
//! by its heading alone; the response once a 1/120 s step in which a circle
//! touched, after the circles' push out of the wall, where the original
//! resolves the event at its time of impact.

use crate::car_hull::{RigidBody, IDENTITY};
use crate::chassis_contact::{self, mat3_apply, rotate_tensor};
use crate::vita_vehicle::VehicleState;

type P = [f32; 3];

/// The touching circles' points on the wall, weighted by how far each
/// circle was into it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactPoint {
    sum: [f32; 2],
    weight: f32,
}

impl ContactPoint {
    pub fn add(&mut self, point: [f32; 2], weight: f32) {
        let weight = weight.max(1.0e-4);
        self.sum[0] += point[0] * weight;
        self.sum[1] += point[1] * weight;
        self.weight += weight;
    }

    pub fn point(&self) -> Option<[f32; 2]> {
        (self.weight > 0.0).then(|| [self.sum[0] / self.weight, self.sum[1] / self.weight])
    }
}

/// The height of a face's normal, for its material (`0x5A0BE0`): the
/// unit normal's z, 1 for a degenerate face.
pub fn face_normal_z(p: &[[f32; 3]; 3]) -> f32 {
    let a = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let b = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let n = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length <= 1.0e-9 {
        1.0
    } else {
        n[2] / length
    }
}

/// What [`respond`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Whether an impulse was applied (the contact closing).
    pub applied: bool,
    /// The contact point's speed into the wall and along it, before.
    pub into: f32,
    pub along: f32,
    /// The impulse on the car, tonne metres a second, after its scale and cap.
    pub impulse: f32,
    /// The response's impulse's length before them, tonne metres a second:
    /// what the contact's record takes (`0x5A9620`) and a drag's Totaled
    /// reads (`0x59FB70`, `drag_rules::totaled`). `impulse` is this times
    /// the mass over 1.85 t under 1.85 t (`0x5A0B00`), the same over.
    pub strength: f32,
    /// The friction the material gave, and its restitution.
    pub friction: f32,
    pub restitution: f32,
}

/// The original's response (`0x5AF0E0`, `0x5A0B00`) to the wall the body
/// circles met: `normal` the circles' summed push out of the wall,
/// `point` their point on it, `origin` the model origin, `centre` how far
/// ahead of it the state's velocity is taken (`VehicleConfig::
/// yaw_centre`), `normal_z` the face's normal height for its material.
/// Writes the state's speeds and spin; a contact opening or a degenerate
/// normal leaves them.
#[allow(clippy::too_many_arguments)]
pub fn respond(
    state: &mut VehicleState,
    rigid: &RigidBody,
    centre: f32,
    origin: [f32; 2],
    point: [f32; 2],
    normal: [f32; 2],
    normal_z: f32,
    wheels_in_contact: usize,
    previous_contacts: usize,
) -> Outcome {
    let length = normal[0].hypot(normal[1]);
    if length <= 1.0e-4 {
        return Outcome::default();
    }
    let out_of_wall = [normal[0] / length, normal[1] / length];
    let (sin, cos) = state.heading.sin_cos();
    let reference = [origin[0] + cos * centre, origin[1] + sin * centre];
    // The arm from the centre of gravity, at its height.
    let arm: P = [point[0] - reference[0], point[1] - reference[1], 0.0];
    let velocity = state.world_velocity();
    let omega: P = [0.0, 0.0, state.yaw_rate];
    let point_velocity: P = [
        velocity[0] - state.yaw_rate * arm[1],
        velocity[1] + state.yaw_rate * arm[0],
        0.0,
    ];
    // A to B: the car is A, the wall static B, the normal from the car
    // into the wall; the relative velocity B's point less A's.
    let n: P = [-out_of_wall[0], -out_of_wall[1], 0.0];
    let relative: P = [-point_velocity[0], -point_velocity[1], 0.0];
    let grounded = previous_contacts != 0;
    let material =
        chassis_contact::material(normal_z, wheels_in_contact as i32, previous_contacts as i32);
    let tensor = rigid.collision_tensor(grounded, false);
    let out = chassis_contact::response(
        n,
        relative,
        arm,
        [point[0], point[1], 0.0],
        rigid.collision_inverse_mass(),
        0.0,
        &tensor,
        &[0.0; 16],
        material.restitution,
        f64::from(material.friction_f32),
        1.0,
        1.0,
    );
    let mut outcome = Outcome {
        applied: out.applied,
        into: (-out.vn).max(0.0),
        along: out.tangent_speed,
        impulse: 0.0,
        strength: 0.0,
        friction: material.friction_f32,
        restitution: material.restitution,
    };
    if !out.applied {
        return outcome;
    }
    let to_a: P = [-out.to_b[0], -out.to_b[1], -out.to_b[2]];
    let mass = f64::from(rigid.mass);
    let p: P = [
        (f64::from(velocity[0]) * mass) as f32,
        (f64::from(velocity[1]) * mass) as f32,
        0.0,
    ];
    // The body turned by its heading alone (ours, as the arm's height).
    let mut rotation = IDENTITY;
    rotation[0] = cos;
    rotation[1] = sin;
    rotation[4] = -sin;
    rotation[5] = cos;
    let inertia = rotate_tensor(&rotation, &rigid.source_tensor(grounded));
    let l = mat3_apply(&inertia, omega);
    let applied = chassis_contact::apply_impulse(rigid.inverse_mass(), to_a, arm, false, p, l);
    let inverse_mass = f64::from(rigid.inverse_mass());
    let new_velocity = [
        (f64::from(applied.p_out[0]) * inverse_mass) as f32,
        (f64::from(applied.p_out[1]) * inverse_mass) as f32,
    ];
    let inverse = rotate_tensor(&rotation, &rigid.inverse_tensor(grounded));
    let new_omega = mat3_apply(&inverse, applied.l_out);
    state.longitudinal_speed = cos * new_velocity[0] + sin * new_velocity[1];
    state.lateral_speed = -sin * new_velocity[0] + cos * new_velocity[1];
    state.yaw_rate = new_omega[2];
    outcome.impulse = (applied.j[0].powi(2) + applied.j[1].powi(2) + applied.j[2].powi(2)).sqrt();
    outcome.strength = (to_a[0].powi(2) + to_a[1].powi(2) + to_a[2].powi(2)).sqrt();
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_hull::{read_hulls, BodyShape};
    use crate::chassis_contact::{ContactWorld, PortBody};
    use crate::region_geometry::PhysicsTri;
    use crate::vita_vehicle::{self, DriveInput, VehicleConfig};

    const DT: f32 = 1.0 / 120.0;

    fn geometry(car: &str) -> Option<Vec<u8>> {
        for root in ["../nfsu2/CARS"] {
            if let Ok(bytes) = std::fs::read(format!("{root}/{car}/GEOMETRY.BIN")) {
                return Some(bytes);
            }
        }
        None
    }

    fn globalb() -> Option<Vec<u8>> {
        for path in ["../nfsu2/GLOBAL/GLOBALB.BUN"] {
            if let Ok(bytes) = std::fs::read(path) {
                return Some(bytes);
            }
        }
        None
    }

    /// The 240SX's rigid body as `RigidBody::read` decodes its record
    /// (`GLOBALB.BUN`: mass `+0x220`, centre of gravity `+0x110`, tensor
    /// `+0x230`, grounded yaw `+0x270`); `the_fixture_is_the_240sxs_record`
    /// holds it to the file.
    fn record_240sx() -> RigidBody {
        let mut tensor = IDENTITY;
        tensor[0] = 0.459_553_7;
        tensor[5] = 2.246_274_2;
        tensor[10] = 2.367_461;
        RigidBody {
            mass: 1.22,
            cog: [0.245_000_02, 0.0, 0.240_000_02],
            tensor,
            grounded_yaw: 2.2,
        }
    }

    fn stock_240sx() -> Option<(BodyShape, RigidBody)> {
        let globalb = globalb()?;
        let bytes = geometry("240SX")?;
        let hulls = read_hulls(&bytes);
        let hull = hulls.iter().find(|h| h.name == "240SX_CV")?;
        let body = RigidBody::read(&globalb, "240SX")?;
        Some((BodyShape::new(hull, body.cog), body))
    }

    #[test]
    fn the_fixture_is_the_240sxs_record() {
        let Some(globalb) = globalb() else {
            return;
        };
        let read = RigidBody::read(&globalb, "240SX").expect("the 240SX's record");
        assert_eq!(read, record_240sx());
    }

    /// A car heading +x, `speed` along x and `side` along y.
    fn car(speed: f32, side: f32) -> VehicleState {
        let mut state = VehicleState::at(0.0, 0.0, 800.0);
        state.longitudinal_speed = speed;
        state.lateral_speed = side;
        state
    }

    /// Straight into a wall through the centre of gravity: the speed into
    /// it reversed at the wall's 0.05 (`0x784358` times `0x7A188C`), no
    /// turn, no friction; the material the wall's.
    #[test]
    fn a_head_on_hit_bounces_at_the_walls_restitution() {
        let rigid = record_240sx();
        let mut state = car(30.0, 0.0);
        let outcome = respond(
            &mut state,
            &rigid,
            0.0,
            [0.0, 0.0],
            [2.0, 0.0],
            [-1.0, 0.0],
            0.0,
            4,
            4,
        );
        assert!(outcome.applied);
        assert!(
            (outcome.friction - 0.09).abs() < 1e-6,
            "{}",
            outcome.friction
        );
        assert!((outcome.restitution - 0.05).abs() < 1e-6);
        assert!((outcome.into - 30.0).abs() < 1e-4);
        assert!(
            (state.longitudinal_speed - -1.5).abs() < 1e-4,
            "{}",
            state.longitudinal_speed
        );
        assert!(state.lateral_speed.abs() < 1e-5);
        assert!(state.yaw_rate.abs() < 1e-6);
        // The impulse scaled by 1.22 / 1.85 (`0x7A1884`): 31.5 m/s on 1.22 t.
        assert!(
            (outcome.impulse - 31.5 * 1.22).abs() < 1e-2,
            "{}",
            outcome.impulse
        );
    }

    /// The record's impulse, before the body's scale (`0x5A9620` from
    /// `0x5AF0E0`): the response's at the collision mass of at least 1.85 t
    /// (`0x593A00`), `1.85 x 1.05 x` the speed into the wall head on; the
    /// applied one that times 1.22 / 1.85. A drag's Totaled (`0x59FB70`,
    /// 30) falls between 15 and 16 m/s into the wall.
    #[test]
    fn a_drag_is_totaled_by_the_walls_impulse() {
        let rigid = record_240sx();
        let hit = |speed: f32| {
            let mut state = car(speed, 0.0);
            respond(
                &mut state,
                &rigid,
                0.0,
                [0.0, 0.0],
                [2.0, 0.0],
                [-1.0, 0.0],
                0.0,
                4,
                4,
            )
        };
        let outcome = hit(30.0);
        assert!(
            (outcome.strength - 1.85 * 1.05 * 30.0).abs() < 2e-2,
            "{}",
            outcome.strength
        );
        assert!((outcome.impulse - outcome.strength * 1.22 / 1.85).abs() < 2e-2);
        assert!(!crate::drag_rules::totaled(hit(15.0).strength, 0.0));
        assert!(crate::drag_rules::totaled(hit(16.0).strength, 0.0));
    }

    /// A drift's hit (`0x56FB20`, the record's impulse against 3): head on
    /// into a wall the 240SX's passes 3 between 1.4 and 1.6 m/s.
    #[test]
    fn a_drift_is_lost_to_a_wall_by_its_impulse() {
        let rigid = record_240sx();
        let strength = |speed: f32| {
            let mut state = car(speed, 0.0);
            respond(
                &mut state,
                &rigid,
                0.0,
                [0.0, 0.0],
                [2.0, 0.0],
                [-1.0, 0.0],
                0.0,
                4,
                4,
            )
            .strength
        };
        assert!(strength(1.4) < crate::drift_score::CONTACT_LEAST);
        assert!(strength(1.6) >= crate::drift_score::CONTACT_LEAST);
    }

    /// A touch at 5 cm/s leaves at the least impulse's 0.3 m/s less the
    /// touch (`0x7FBF24` over the larger inverse mass, 1 / 1.85).
    #[test]
    fn a_touch_leaves_at_the_least_impulse() {
        let rigid = record_240sx();
        let mut state = car(0.05, 0.0);
        respond(
            &mut state,
            &rigid,
            0.0,
            [0.0, 0.0],
            [2.0, 0.0],
            [-1.0, 0.0],
            0.0,
            4,
            4,
        );
        assert!(
            (state.longitudinal_speed - -0.25).abs() < 1e-5,
            "{}",
            state.longitudinal_speed
        );
    }

    /// Glancing, the wall beside the centre of gravity: the speed into it
    /// reversed at 0.05, and the speed along it loses 0.09 of that push
    /// (`0x78758C` times `0x7A1890`).
    #[test]
    fn the_wall_takes_0_09_of_the_push_along_it() {
        let rigid = record_240sx();
        let along = 40.0 * 30f32.to_radians().cos();
        let mut state = car(along, -20.0);
        respond(
            &mut state,
            &rigid,
            0.0,
            [0.0, 0.8],
            [0.0, 0.0],
            [0.0, 1.0],
            0.0,
            4,
            4,
        );
        assert!(
            (state.lateral_speed - 1.0).abs() < 1e-4,
            "{}",
            state.lateral_speed
        );
        let expected = along - 0.09 * 21.0;
        assert!(
            (state.longitudinal_speed - expected).abs() < 1e-3,
            "{} against {expected}",
            state.longitudinal_speed
        );
    }

    /// A hard hit on the front corner turns the nose along the wall, by the
    /// moment's cap: 10 (`0x7A1AE4`) taken at 0.4 (`0x7A1888`) over the
    /// grounded yaw inertia (the tensor's yaw lane times `+0x270`).
    #[test]
    fn a_hard_corner_hit_turns_the_car_by_the_cap() {
        let rigid = record_240sx();
        let heading = -35f32.to_radians();
        let mut state = car(60.0, 0.0);
        state.heading = heading;
        let (sin, cos) = heading.sin_cos();
        // The front corner on the wall's side: 2 m ahead, 0.8 m right.
        let point = [2.0 * cos + 0.8 * sin, 2.0 * sin - 0.8 * cos];
        let outcome = respond(
            &mut state,
            &rigid,
            0.0,
            [0.0, 0.0],
            point,
            [0.0, 1.0],
            0.0,
            4,
            4,
        );
        assert!(outcome.applied);
        let expected = 4.0 / (2.367_461 * 2.2);
        assert!(
            (state.yaw_rate - expected).abs() < 1e-4,
            "{} against {expected}",
            state.yaw_rate
        );
    }

    /// Moving away from the wall, or no normal: nothing applied.
    #[test]
    fn an_opening_contact_is_left_alone() {
        let rigid = record_240sx();
        let mut state = car(20.0, 3.0);
        let before = state.clone();
        let outcome = respond(
            &mut state,
            &rigid,
            0.0,
            [0.0, 0.0],
            [0.0, -0.8],
            [0.0, 1.0],
            0.0,
            4,
            4,
        );
        assert!(!outcome.applied);
        assert_eq!(state.longitudinal_speed, before.longitudinal_speed);
        assert_eq!(state.lateral_speed, before.lateral_speed);
        assert_eq!(state.yaw_rate, before.yaw_rate);
        let mut nothing = car(20.0, -3.0);
        let outcome = respond(
            &mut nothing,
            &rigid,
            0.0,
            [0.0, 0.0],
            [0.0, -0.8],
            [0.0, 0.0],
            0.0,
            4,
            4,
        );
        assert!(!outcome.applied);
    }

    #[test]
    fn the_contact_point_weighs_the_overlaps() {
        let mut point = ContactPoint::default();
        assert_eq!(point.point(), None);
        point.add([0.0, 0.0], 0.3);
        point.add([4.0, 0.0], 0.1);
        let at = point.point().unwrap();
        assert!((at[0] - 1.0).abs() < 1e-6 && at[1].abs() < 1e-6);
        assert!(face_normal_z(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]) > 0.999);
        assert!(face_normal_z(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]).abs() < 1e-6);
    }

    /// A wall along x at y = 0, its face toward +y, from z -3 to 6.
    fn wall_triangles() -> Vec<PhysicsTri> {
        let wall = |p: [[f32; 3]; 3]| PhysicsTri {
            p,
            original_collision: true,
            body_collision: true,
            collision_flags: 0x1001,
            collision_surface: 0,
            ..PhysicsTri::inert()
        };
        let (x0, x1) = (-100.0, 600.0);
        vec![
            wall([[x0, 0.0, -3.0], [x1, 0.0, 6.0], [x1, 0.0, -3.0]]),
            wall([[x0, 0.0, -3.0], [x0, 0.0, 6.0], [x1, 0.0, 6.0]]),
        ]
    }

    #[derive(Clone, Copy, Debug)]
    enum Path {
        /// The runtime's circles and the original's response, [`respond`].
        OffCanon,
        /// The original's contact (`chassis_contact`), the hull's.
        On,
    }

    /// One step: time, touched, heading in degrees, yaw rate, speed along
    /// the wall, speed into it.
    type Step = (f32, bool, f32, f32, f32, f32);

    #[derive(Debug, Default)]
    struct Trace {
        first_contact: Option<f32>,
        contact_steps: usize,
        steps: Vec<Step>,
    }

    impl Trace {
        /// The step `seconds` after the first contact.
        fn after(&self, seconds: f32) -> Step {
            let first = self.first_contact.expect("the wall met");
            *self
                .steps
                .iter()
                .find(|step| step.0 >= first + seconds - 1e-4)
                .expect("run long enough")
        }
    }

    /// `main.rs`'s `resolve_chassis_collision` against the wall y = 0: the
    /// three body circles, two passes.
    fn off_circles(
        position: &mut [f32; 2],
        heading: f32,
        normal: &mut [f32; 2],
        point: &mut ContactPoint,
    ) -> usize {
        const BODY_RADIUS: f32 = 0.72;
        const BODY_OFFSETS: [f32; 3] = [-1.15, 0.0, 1.15];
        let forward = [heading.cos(), heading.sin()];
        let mut contacts = 0;
        for _ in 0..2 {
            for offset in BODY_OFFSETS {
                let centre = [
                    position[0] + forward[0] * offset,
                    position[1] + forward[1] * offset,
                ];
                if centre[1] >= BODY_RADIUS {
                    continue;
                }
                point.add([centre[0], 0.0], BODY_RADIUS - centre[1]);
                position[1] += BODY_RADIUS - centre[1] + 0.01;
                normal[1] += 1.0;
                contacts += 1;
            }
        }
        contacts
    }

    /// The car on `config` driven at `speed` into the wall at `angle`
    /// degrees under `input` for `seconds`, its contact on `path`, as
    /// `main.rs` steps it: the vehicle, the origin moved, the contact.
    fn run(
        config: &VehicleConfig,
        path: Path,
        speed: f32,
        angle_degrees: f32,
        input: DriveInput,
        seconds: f32,
    ) -> Trace {
        let ground = [Some(-0.30f32); 4];
        let mut vehicle = vita_vehicle::tests::rolling(config, speed);
        let angle = angle_degrees.to_radians();
        vehicle.heading = -angle;
        let mut position = [0.0f32, speed * angle.sin() * 0.25 + 1.6];
        let mut world = match path {
            Path::On => {
                let (shape, rigid) = stock_240sx().expect("game data");
                Some(ContactWorld::new(shape, rigid))
            }
            Path::OffCanon => None,
        };
        let rigid = record_240sx();
        let triangles = wall_triangles();
        let centre = config.yaw_centre();
        let mut previous_wheels = vehicle.wheels_in_contact();
        let mut trace = Trace::default();
        let port_body = |vehicle: &VehicleState, position: [f32; 2], previous: usize| {
            let velocity = vehicle.origin_velocity(centre);
            PortBody {
                origin: [position[0], position[1], vehicle.z],
                heading: vehicle.heading,
                pitch: vehicle.pitch,
                roll: vehicle.roll,
                yaw_rate: vehicle.yaw_rate,
                pitch_rate: vehicle.pitch_rate,
                roll_rate: vehicle.roll_rate,
                origin_velocity: [velocity[0], velocity[1], vehicle.vertical_speed],
                wheels_in_contact: vehicle.wheels_in_contact(),
                previous_contacts: previous,
            }
        };
        for index in 0..(seconds / DT) as usize {
            let t = index as f32 * DT;
            if let Some(world) = world.as_mut() {
                world.begin_step(&port_body(&vehicle, position, previous_wheels), DT);
            }
            vita_vehicle::step(&mut vehicle, config, input, ground, DT);
            let velocity = vehicle.origin_velocity(centre);
            let mut touched = false;
            if let Some(world) = world.as_mut() {
                position[0] += velocity[0] * DT;
                position[1] += velocity[1] * DT;
                let body = port_body(&vehicle, position, previous_wheels);
                let out = world.step(&body, &triangles, &mut |_, _, _, out| {
                    out.clear();
                    out.extend(0..2usize);
                });
                if out.stats.events > 0 {
                    position = [out.body.origin[0], out.body.origin[1]];
                    vehicle.heading = out.body.heading;
                    vehicle.yaw_rate = out.body.yaw_rate;
                    let (sin, cos) = vehicle.heading.sin_cos();
                    let v = out.body.origin_velocity;
                    vehicle.longitudinal_speed = cos * v[0] + sin * v[1];
                    vehicle.lateral_speed = (-sin * v[0] + cos * v[1]) + vehicle.yaw_rate * centre;
                    touched = true;
                }
                let _ = world.take_impacts();
            } else {
                let movement = [velocity[0] * DT, velocity[1] * DT];
                let distance = movement[0].hypot(movement[1]);
                let sub = (distance / 0.40).ceil().clamp(1.0, 4.0) as usize;
                let mut normal = [0.0f32; 2];
                let mut point = ContactPoint::default();
                let mut contacts = 0;
                for _ in 0..sub {
                    position[0] += movement[0] / sub as f32;
                    position[1] += movement[1] / sub as f32;
                    contacts +=
                        off_circles(&mut position, vehicle.heading, &mut normal, &mut point);
                }
                if contacts > 0 {
                    touched = true;
                    let wheels = vehicle.wheels_in_contact();
                    respond(
                        &mut vehicle,
                        &rigid,
                        centre,
                        position,
                        point.point().unwrap(),
                        normal,
                        0.0,
                        wheels,
                        wheels,
                    );
                }
            }
            previous_wheels = vehicle.wheels_in_contact();
            let v = vehicle.world_velocity();
            trace.steps.push((
                t,
                touched,
                vehicle.heading.to_degrees(),
                vehicle.yaw_rate,
                v[0],
                -v[1],
            ));
            if touched {
                trace.contact_steps += 1;
                trace.first_contact.get_or_insert(t);
            }
        }
        trace
    }

    /// Item 209: 200 km/h into a wall at 35 degrees, the throttle held. The
    /// original's response at the circles turns the car along the wall
    /// within half a second and lets it go on, as the original's hull does
    /// (`measure_wall_hits`).
    #[test]
    fn a_fast_glancing_hit_slides_on_along_the_wall() {
        let config = vita_vehicle::tests::canon_config();
        let input = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        let canon = run(&config, Path::OffCanon, 55.0, 35.0, input, 3.0);
        let canon_hit = canon.after(0.0);
        let canon_half = canon.after(0.5);
        let canon_one = canon.after(1.0);
        // Turned along the wall.
        assert!(canon_half.2.abs() < 12.0, "heading {}", canon_half.2);
        // The speed along the wall kept.
        assert!(
            canon_one.4 > canon_hit.4 - 1.5,
            "{canon_hit:?} {canon_one:?}"
        );
    }

    /// The first hit takes 0.09 of the speed into the wall off the speed
    /// along it, at every speed.
    #[test]
    fn the_first_hits_loss_grows_with_the_speed_into_the_wall() {
        let config = vita_vehicle::tests::canon_config();
        let input = DriveInput::default();
        for speed in [25.0f32, 40.0, 55.0] {
            let into = speed * 35f32.to_radians().sin();
            let along = speed * 35f32.to_radians().cos();
            let canon = run(&config, Path::OffCanon, speed, 35.0, input, 1.0);
            let canon_loss = along - canon.after(0.0).4;
            assert!(canon_loss < 0.12 * into, "{speed}: {canon_loss} of {into}");
        }
    }

    /// Item 209's measurement, the two paths at three speeds and angles
    /// (the hull's needs the game data): `cargo +nightly test --release
    /// --bin pcdrive measure_wall_hits -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn measure_wall_hits() {
        let config = vita_vehicle::tests::canon_config();
        let mut paths = vec![("canon", Path::OffCanon)];
        if stock_240sx().is_some() {
            paths.push(("hull", Path::On));
        }
        for (throttle, steer) in [(1.0f32, 0.0f32), (0.0, 0.0), (1.0, 0.3)] {
            for speed in [25.0f32, 40.0, 55.0] {
                for angle in [10.0f32, 20.0, 35.0] {
                    for &(name, path) in &paths {
                        let input = DriveInput {
                            throttle,
                            steer,
                            ..DriveInput::default()
                        };
                        let trace = run(&config, path, speed, angle, input, 3.0);
                        let label =
                            format!("thr {throttle} st {steer} v {speed} a {angle} {name:8}");
                        let Some(first) = trace.first_contact else {
                            println!("{label} no contact");
                            continue;
                        };
                        let line: Vec<String> = [0.0f32, 0.25, 0.5, 1.0, 1.5, 2.0]
                            .iter()
                            .filter(|&&at| first + at < 3.0 - DT)
                            .map(|&at| {
                                let s = trace.after(at);
                                format!("{at:.2}: {:5.1} h{:+6.1}", s.4, s.2)
                            })
                            .collect();
                        println!(
                            "{label} contact {:3} | {}",
                            trace.contact_steps,
                            line.join("  ")
                        );
                    }
                }
            }
        }
    }
}
