//! The original's breakable props at run time (item 45).
//!
//! A prop stands where the cook put it until the car's body meets it. Then it
//! is struck with the impulse the original's contact solver would give it,
//! the car loses what it gave, and the prop flies, falls and lies where it
//! stops until its record is loaded again.
//!
//! Read out of the v1.2 executable (`SPEED2.EXE`, logic and compiled
//! constants only):
//!
//! - **Spawn**, `0x5B1540`: a model's friction is raised to at least 0.3
//!   (`0x78758C`) and its restitution capped at 0.005 (`0x79BFC0`), so a hit
//!   is all but inelastic whatever the record says.
//! - **Contact**, `0x5AF0E0`: `j = -(1 + e) v_n / k` over both bodies' inverse
//!   masses and angular terms, never less than 0.3 over the larger inverse
//!   mass (`0x7FBF24`), repeated while the bodies still close. Friction is
//!   `mu j`, scaled down linearly below 1 m/s of slide (`0x7FBF30`).
//! - **The car's share**, `0x5A0B00`: the car takes an impulse as if it
//!   weighed at least 1.85 t (`0x7A1884`), with 0.4 of its angular part
//!   (`0x7A1888`) and a quarter of its vertical part, and never downwards
//!   (`0x7A18A8`).
//! - **Anchors**, `0x5B2070`: an anchored prop holds like a wall until
//!   `max(|J|, |r x J|)`, `r` from its base, passes the anchor; then it comes
//!   loose with `anchor / max(..)` of the impulse applied at its base, and is
//!   free from then on. A 5 kg sign on a 0.2 t m/s anchor leaves at 40 m/s.
//! - **Coming loose**, `0x5B1540`, `0x5ADE10`: 0.05 m above where it stood
//!   (`0x7844F4`), at rest. A struck prop is deleted after its lifetime; a
//!   lifetime of 0 keeps it until its section reloads.
//! - Gravity 9.8 (`0x7FBEF0`). At most 32 props are loose at once, and one
//!   struck with the pool full vanishes until its section reloads.
//!
//! **Not the original's**, and named so nobody takes them for data: the
//! integrator, the ground contact against this runtime's drive surfaces, the
//! damping, the sleep thresholds, and both bodies as boxes: the car as its
//! model's, the prop as its faces'. The original collides a model's own
//! volume out of `L4RA.BUN` `0x80034020`, not decoded. A loose prop meets the
//! ground and the car and nothing else: not walls, not other props.

use crate::smokeables::{CookedProp, PropModel};
use crate::vecmath::{cross, dot};
use std::collections::{BTreeMap, HashMap};

/// Loose props at once, the original's pool.
pub const POOL: usize = 32;
const GRAVITY: f32 = 9.8;
/// The lightest the car counts as when it takes an impulse, `0x7A1884`.
const CAR_MASS_FLOOR_KG: f32 = 1_850.0;
/// The share of an impulse's turning the car takes, `0x7A1888`.
const CAR_ANGULAR_SHARE: f32 = 0.4;
/// The share of an impulse's lift the car takes, `0x7A18A8`.
const CAR_VERTICAL_SHARE: f32 = 0.25;
const RESTITUTION_CAP: f32 = 0.005;
const FRICTION_FLOOR: f32 = 0.3;
/// The least a contact separates the lighter body at, m/s: `0x7FBF24` over
/// the larger inverse mass.
const MINIMUM_SEPARATION: f32 = 0.3;
/// Slide speed below which friction scales down, `0x7FBF30`.
const FULL_FRICTION_SLIDE: f32 = 1.0;
const WAKE_LIFT: f32 = 0.05;
/// The engine's masses are tonnes; this module's are kilograms.
const TONNE: f32 = 1_000.0;
const CONTACT_PASSES: usize = 4;

// Not the original's.
const LINEAR_DAMPING: f32 = 0.5;
const ANGULAR_DAMPING: f32 = 2.0;
const SLEEP_SPEED: f32 = 0.08;
const SLEEP_SPIN: f32 = 0.25;
const SLEEP_AFTER: f32 = 0.5;
/// How far a prop may fall below where it stood before it is given up on.
const FALL_LIMIT: f32 = 40.0;
/// How far above a corner the ground under it may be found.
pub const GROUND_REACH: f32 = 0.6;
const GROUND_CORRECTION: f32 = 0.8;
/// How near where it stood a prop with no drive surface under it still
/// finds the floor it stood on: a kerb or a planter the cook does not call
/// ground.
const REST_FLOOR_REACH: f32 = 4.0;

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// A model's record in this module's units, with the spawn's clamps applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropParams {
    /// Kilograms.
    pub mass: f32,
    /// Kilogram-metres squared, about the model's own axes.
    pub inertia: [f32; 3],
    /// In the model's frame.
    pub centre_of_mass: [f32; 3],
    /// Seconds a struck prop lasts; 0 keeps it.
    pub lifetime: f32,
    /// The impulse, kg m/s, it takes to tear the prop loose; 0 is free.
    pub anchor: f32,
    pub restitution: f32,
    pub friction: f32,
    /// Its model's sound material's hash (`+0xDC`).
    pub material: u32,
    /// Its model's collision surface's hash (`+0xD4`).
    pub surface: u32,
}

impl PropParams {
    pub fn from_model(model: &PropModel) -> Self {
        Self {
            mass: (model.mass * TONNE).max(0.1),
            inertia: model.inertia.map(|value| (value * TONNE).max(1.0e-3)),
            centre_of_mass: model.centre_of_mass,
            lifetime: model.lifetime.max(0.0),
            anchor: model.anchor.max(0.0) * TONNE,
            restitution: model.restitution.clamp(0.0, RESTITUTION_CAP),
            friction: model.friction.max(FRICTION_FLOOR),
            material: model.material,
            surface: model.surface,
        }
    }
}

/// A loose prop's motion, relative to where it stood.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// From where it stood, a unit quaternion `[w, x, y, z]`.
    pub rotation: [f32; 4],
    /// The centre of mass, world.
    pub centre: [f32; 3],
    pub velocity: [f32; 3],
    /// Angular velocity, world.
    pub spin: [f32; 3],
    /// Seconds since it was struck.
    pub age: f32,
    still: f32,
    pub asleep: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PropState {
    /// Where the cook put it, drawn in place and not simulated.
    Standing,
    Loose(Body),
    /// Deleted after its lifetime, struck with the pool full, or fallen out
    /// of the world: not drawn and not hit until its record reloads.
    Gone,
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub model_key: u32,
    /// `None` for a model the table does not have: it stands, drawn, and
    /// nothing hits it.
    pub params: Option<PropParams>,
    /// The instance's origin as placed, `CookedProp`'s: the model's base.
    origin: [f32; 3],
    /// The eight corners of its faces' box where it stood.
    corners: [[f32; 3]; 8],
    /// Its centre of mass where it stood.
    rest_centre: [f32; 3],
    /// Its model's axes where it stood, unit length.
    rest_axes: [[f32; 3]; 3],
    /// The lowest standing corner: the floor it stood on.
    rest_floor: f32,
    /// The farthest corner from `rest_centre`.
    radius: f32,
    pub state: PropState,
}

impl Prop {
    pub fn new(cooked: &CookedProp, params: Option<PropParams>) -> Self {
        let place = |local: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|axis| {
                cooked.origin[axis]
                    + local[0] * cooked.axes[0][axis]
                    + local[1] * cooked.axes[1][axis]
                    + local[2] * cooked.axes[2][axis]
            })
        };
        let (low, high) = if cooked.has_extent() {
            (cooked.local_min, cooked.local_max)
        } else {
            ([0.0; 3], [0.0; 3])
        };
        let corners = std::array::from_fn(|index| {
            place([
                if index & 1 == 0 { low[0] } else { high[0] },
                if index & 2 == 0 { low[1] } else { high[1] },
                if index & 4 == 0 { low[2] } else { high[2] },
            ])
        });
        let rest_centre = place(params.map_or_else(
            || std::array::from_fn(|axis| 0.5 * (low[axis] + high[axis])),
            |params| params.centre_of_mass,
        ));
        let rest_axes = cooked.axes.map(|axis| {
            let length = dot(axis, axis).sqrt();
            if length <= 1.0e-6 {
                [0.0; 3]
            } else {
                axis.map(|value| value / length)
            }
        });
        let radius = corners
            .iter()
            .map(|corner| length(sub(*corner, rest_centre)))
            .fold(0.0f32, f32::max);
        Self {
            model_key: cooked.model_key,
            params,
            origin: cooked.origin,
            corners,
            rest_centre,
            rest_axes,
            rest_floor: corners
                .iter()
                .map(|corner| corner[2])
                .fold(f32::INFINITY, f32::min),
            radius,
            state: PropState::Standing,
        }
    }

    /// Where a point of the prop, given where it stood, is now.
    pub fn place(&self, point: [f32; 3]) -> [f32; 3] {
        match self.state {
            PropState::Loose(body) => add(
                rotate(body.rotation, sub(point, self.rest_centre)),
                body.centre,
            ),
            _ => point,
        }
    }

    /// The matrix taking the prop's cooked, standing geometry to where it is
    /// now, column-major as the renderer's; `None` when it is not drawn.
    pub fn model_matrix(&self) -> Option<[f32; 16]> {
        let body = match self.state {
            PropState::Standing => return Some(IDENTITY),
            PropState::Gone => return None,
            PropState::Loose(body) => body,
        };
        let x = rotate(body.rotation, [1.0, 0.0, 0.0]);
        let y = rotate(body.rotation, [0.0, 1.0, 0.0]);
        let z = rotate(body.rotation, [0.0, 0.0, 1.0]);
        let origin = self.place([0.0; 3]);
        Some([
            x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, origin[0],
            origin[1], origin[2], 1.0,
        ])
    }

    /// Where it is now and how far it reaches, for culling.
    pub fn bounds(&self) -> ([f32; 3], f32) {
        (self.centre(), self.radius)
    }

    fn centre(&self) -> [f32; 3] {
        match self.state {
            PropState::Loose(body) => body.centre,
            _ => self.rest_centre,
        }
    }

    fn rotation(&self) -> [f32; 4] {
        match self.state {
            PropState::Loose(body) => body.rotation,
            _ => [1.0, 0.0, 0.0, 0.0],
        }
    }

    fn corners_now(&self) -> [[f32; 3]; 8] {
        self.corners.map(|corner| self.place(corner))
    }

    /// The inverse world inertia applied to `vector`.
    fn inverse_inertia(
        &self,
        params: &PropParams,
        rotation: [f32; 4],
        vector: [f32; 3],
    ) -> [f32; 3] {
        let mut out = [0.0f32; 3];
        for axis in 0..3 {
            let direction = rotate(rotation, self.rest_axes[axis]);
            let along = dot(direction, vector) / params.inertia[axis];
            for component in 0..3 {
                out[component] += direction[component] * along;
            }
        }
        out
    }
}

/// The car as the props see it: the box of its body and how it moves.
#[derive(Clone, Copy, Debug)]
pub struct CarBody {
    /// The centre of the body's box, world.
    pub centre: [f32; 3],
    /// Unit heading in the ground plane.
    pub forward: [f32; 2],
    /// Half the box along forward, left and up.
    pub half: [f32; 3],
    /// World, in the ground plane.
    pub velocity: [f32; 2],
    pub vertical_speed: f32,
    pub yaw_rate: f32,
    /// Kilograms.
    pub mass: f32,
    /// About the vertical, kg m^2.
    pub yaw_inertia: f32,
}

/// One prop struck from standing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub record: usize,
    pub prop: usize,
    pub model_key: u32,
    /// How fast the car closed on it, m/s.
    pub closing_speed: f32,
    /// What the car lost along the contact, m/s.
    pub car_delta_v: f32,
    /// An anchor gave way.
    pub came_loose: bool,
    /// The pool was full, so it vanished instead.
    pub vanished: bool,
}

/// What the car takes from one step's contacts.
#[derive(Clone, Debug, Default)]
pub struct CarResponse {
    /// World, in the ground plane.
    pub delta_velocity: [f32; 2],
    /// Upwards only.
    pub delta_vertical_speed: f32,
    pub delta_yaw_rate: f32,
    /// How far to move the car out of props that held.
    pub push: [f32; 2],
    /// Anchored props that held like walls this step.
    pub held: usize,
    pub strikes: Vec<Strike>,
    /// Every prop the car met this step, for the sounds.
    pub hits: Vec<PropHit>,
    /// Every traffic car it met (`traffic`'s strike), for the sounds.
    pub car_hits: Vec<CarHit>,
    /// Loose props a special car passed through (its reset ghost or its
    /// race over, `0x5AEEA0`): the pair stamps both bodies' `+0x13C` and
    /// answers nothing (`0x5B5204`, a struck prop's body and the car both
    /// carrying `+0x12`).
    pub ghost_overlaps: usize,
}

/// A traffic car the player's met with the cars' contact off, as the
/// contact's sound reads it: the impulse's length, tonne metres a second,
/// the slide along the contact, and the other car's place and heading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarHit {
    pub index: usize,
    pub impulse: f32,
    pub slide: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub position: [f32; 3],
    pub heading: f32,
}

/// A prop the car met, as its contact's sound reads it (N82,
/// `contact_sound`): the impulse's length times the prop's inverse mass
/// (`0x47A550`, the CRigid's `+0x168`), its change of speed, and the
/// slide along the contact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropHit {
    pub record: usize,
    pub prop: usize,
    pub material: u32,
    /// The prop's collision surface's hash (`+0xD4`).
    pub surface: u32,
    /// Metres a second.
    pub change: f32,
    pub slide: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    /// What the car took of it, tonne metres a second: its change of
    /// velocity at its own mass, `0x5A0B00`'s scaled impulse, for its damage
    /// (item 192).
    pub car_impulse: f32,
    /// The pair's impulse, tonne metres a second: the change times the
    /// prop's mass (`+0x164`; the change is the impulse times `+0x168`, its
    /// inverse), the length `0x5A9620` shakes the pad by. 0 for a prop gone
    /// with the pool full: the original makes no body of it (`0x5B1390`
    /// failing), so no pair and no shake.
    pub impulse: f32,
}

/// The car's side of one step's contacts: how it moves as they change it,
/// and what each impulse does to it.
struct CarSide {
    velocity: [f32; 3],
    yaw_rate: f32,
    centre: [f32; 3],
    effective_mass: f32,
    /// What of an impulse the car takes, per `0x5A0B00`.
    share: f32,
    yaw_inertia: f32,
}

impl CarSide {
    fn point_velocity(&self, point: [f32; 3]) -> [f32; 3] {
        let arm = [point[0] - self.centre[0], point[1] - self.centre[1]];
        [
            self.velocity[0] - self.yaw_rate * arm[1],
            self.velocity[1] + self.yaw_rate * arm[0],
            self.velocity[2],
        ]
    }

    /// The car's resistance along `normal` at `point`, as it takes an impulse.
    fn resistance(&self, point: [f32; 3], normal: [f32; 3]) -> f32 {
        let arm = [point[0] - self.centre[0], point[1] - self.centre[1]];
        1.0 / self.effective_mass
            + CAR_ANGULAR_SHARE * self.share * cross2(arm, [normal[0], normal[1]]).powi(2)
                / self.yaw_inertia
    }

    /// The car takes `impulse`'s reaction, given to a prop at `point`.
    fn take(&mut self, point: [f32; 3], impulse: [f32; 3]) {
        let arm = [point[0] - self.centre[0], point[1] - self.centre[1]];
        self.velocity[0] -= impulse[0] / self.effective_mass;
        self.velocity[1] -= impulse[1] / self.effective_mass;
        // A quarter of the lift, and never pressed down.
        self.velocity[2] += (-impulse[2] * CAR_VERTICAL_SHARE).max(0.0) / self.effective_mass;
        self.yaw_rate -= CAR_ANGULAR_SHARE * self.share * cross2(arm, [impulse[0], impulse[1]])
            / self.yaw_inertia;
    }
}

/// The struck props a replay snapshot keeps ([`PropWorld::checkpoint`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checkpoint {
    records: Vec<(usize, Vec<(usize, PropState)>)>,
}

/// Every resident record's props.
#[derive(Default)]
pub struct PropWorld {
    records: BTreeMap<usize, Vec<Prop>>,
    models: HashMap<u32, (PropParams, String)>,
    loose: usize,
}

impl PropWorld {
    pub fn new(models: &[PropModel]) -> Self {
        Self {
            records: BTreeMap::new(),
            models: models
                .iter()
                .map(|model| {
                    (
                        model.key,
                        (PropParams::from_model(model), model.name.clone()),
                    )
                })
                .collect(),
            loose: 0,
        }
    }

    pub fn model_name(&self, key: u32) -> &str {
        self.models.get(&key).map_or("?", |(_, name)| name.as_str())
    }

    /// Whether any resident record has props.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Lets go of every record `keep` refuses, as its visuals leave.
    pub fn retain(&mut self, mut keep: impl FnMut(usize) -> bool) {
        let gone = self
            .records
            .keys()
            .copied()
            .filter(|&record| !keep(record))
            .collect::<Vec<_>>();
        for record in gone {
            self.remove_record(record);
        }
    }

    #[cfg(test)]
    fn has_record(&self, record: usize) -> bool {
        self.records.contains_key(&record)
    }

    /// A record's props arrive standing, whatever happened to them the last
    /// time it was resident: the original's "until its section reloads".
    pub fn insert_record(&mut self, record: usize, cooked: &[CookedProp]) {
        self.remove_record(record);
        if cooked.is_empty() {
            return;
        }
        let props = cooked
            .iter()
            .map(|prop| {
                Prop::new(
                    prop,
                    self.models.get(&prop.model_key).map(|(params, _)| *params),
                )
            })
            .collect();
        self.records.insert(record, props);
    }

    pub fn remove_record(&mut self, record: usize) {
        if let Some(props) = self.records.remove(&record) {
            self.loose -= props
                .iter()
                .filter(|prop| matches!(prop.state, PropState::Loose(_)))
                .count();
        }
    }

    pub fn prop(&self, record: usize, index: usize) -> Option<&Prop> {
        self.records.get(&record)?.get(index)
    }

    /// The props as a replay snapshot holds them (item 175, R3; N50's
    /// `n50_world_pop_spec.json`, `0x417980`): a standing prop is nothing,
    /// a struck or gone one its state, by record.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            records: self
                .records
                .iter()
                .map(|(&record, props)| {
                    let moved = props
                        .iter()
                        .enumerate()
                        .filter(|(_, prop)| prop.state != PropState::Standing)
                        .map(|(index, prop)| (index, prop.state))
                        .collect::<Vec<_>>();
                    (record, moved)
                })
                .filter(|(_, moved)| !moved.is_empty())
                .collect(),
        }
    }

    /// Back to a snapshot: every resident record's props standing, then the
    /// snapshot's states on the records it shares with the world now; a
    /// record not resident now comes in standing when it loads, as one
    /// reloaded does.
    pub fn restore(&mut self, checkpoint: &Checkpoint) {
        for props in self.records.values_mut() {
            for prop in props.iter_mut() {
                prop.state = PropState::Standing;
            }
        }
        for (record, moved) in &checkpoint.records {
            if let Some(props) = self.records.get_mut(record) {
                for &(index, state) in moved {
                    if let Some(prop) = props.get_mut(index) {
                        prop.state = state;
                    }
                }
            }
        }
        self.loose = self
            .records
            .values()
            .flatten()
            .filter(|prop| matches!(prop.state, PropState::Loose(_)))
            .count();
    }

    pub fn loose(&self) -> usize {
        self.loose
    }

    /// Resident props, and how many are gone.
    pub fn counts(&self) -> (usize, usize) {
        self.records.values().fold((0, 0), |(total, gone), props| {
            (
                total + props.len(),
                gone + props
                    .iter()
                    .filter(|prop| prop.state == PropState::Gone)
                    .count(),
            )
        })
    }

    /// The car against every prop it overlaps: what each prop takes, and
    /// what the car loses, as the original's contact solver has it.
    pub fn strike(&mut self, car: &CarBody) -> CarResponse {
        self.strike_special(car, false)
    }

    /// [`Self::strike`] for a car that may be `special` (its reset ghost or
    /// its race over, `0x5AEEA0`): it passes through loose props, struck
    /// props' bodies (kind 1, `0x5B3240`, `+0x12` set; `0x5B5204`), and
    /// meets standing ones, their proxies (kind 2, `0x5AD8F0`, `+0x12`
    /// clear), as any car does.
    pub fn strike_special(&mut self, car: &CarBody, special: bool) -> CarResponse {
        let mut response = CarResponse::default();
        let effective_mass = car.mass.max(CAR_MASS_FLOOR_KG);
        let mut side = CarSide {
            velocity: [car.velocity[0], car.velocity[1], car.vertical_speed],
            yaw_rate: car.yaw_rate,
            centre: car.centre,
            effective_mass,
            share: (car.mass / effective_mass).min(1.0),
            yaw_inertia: car.yaw_inertia.max(1.0),
        };
        let reach = car.half[0].hypot(car.half[1]);
        let mut loose = self.loose;

        for (&record, props) in self.records.iter_mut() {
            for (index, prop) in props.iter_mut().enumerate() {
                let Some(params) = prop.params else {
                    continue;
                };
                if prop.state == PropState::Gone {
                    continue;
                }
                let centre = prop.centre();
                if (centre[0] - car.centre[0]).hypot(centre[1] - car.centre[1])
                    > reach + prop.radius
                {
                    continue;
                }
                let prop_axes = prop.rest_axes.map(|axis| rotate(prop.rotation(), axis));
                let Some((normal, depth, contact)) =
                    car_overlap(car, &prop.corners_now(), &prop_axes)
                else {
                    continue;
                };
                if special && prop.state != PropState::Standing {
                    response.ghost_overlaps += 1;
                    continue;
                }

                let moving = |state: &PropState| match state {
                    PropState::Loose(body) => body.velocity,
                    _ => [0.0; 3],
                };
                let before = moving(&prop.state);
                // The slide: the car's point against the prop's, off the
                // normal.
                let relative = sub(side.point_velocity(contact), before);
                let slide = length(sub(relative, scale(normal, dot(relative, normal))));
                let mut hit = PropHit {
                    record,
                    prop: index,
                    material: params.material,
                    surface: params.surface,
                    change: 0.0,
                    slide,
                    point: contact,
                    normal,
                    car_impulse: 0.0,
                    impulse: 0.0,
                };
                let velocity_before = side.velocity;
                let taken = |side: &CarSide| {
                    length(sub(side.velocity, velocity_before)) * car.mass / 1_000.0
                };
                if prop.state != PropState::Standing {
                    let closed = resolve_loose(prop, &params, contact, normal, car.mass, &mut side);
                    if let PropState::Loose(body) = &mut prop.state {
                        if closed {
                            body.asleep = false;
                            body.still = 0.0;
                        }
                        body.centre = add(body.centre, scale(normal, depth));
                    }
                    if closed {
                        hit.change = length(sub(moving(&prop.state), before));
                        hit.car_impulse = taken(&side);
                        hit.impulse = hit.change * params.mass / TONNE;
                        response.hits.push(hit);
                    }
                    continue;
                }

                let closing = dot(side.point_velocity(contact), normal);
                if closing <= 0.0 {
                    continue;
                }
                let mut came_loose = None::<([f32; 3], f32)>;
                if params.anchor > 0.0 {
                    // Anchored, the prop is fixed: the impulse measured is the
                    // first the original's solver gives against it, with the
                    // car at its own mass.
                    let arm = [contact[0] - car.centre[0], contact[1] - car.centre[1]];
                    let first_k = 1.0 / car.mass
                        + cross2(arm, [normal[0], normal[1]]).powi(2) / side.yaw_inertia;
                    let first = scale(normal, (1.0 + params.restitution) * closing / first_k);
                    let measure =
                        length(first).max(length(cross(sub(contact, prop.origin), first)));
                    if measure < params.anchor {
                        // Held: the car stops against it as against a wall.
                        let j =
                            (1.0 + params.restitution) * closing / side.resistance(contact, normal);
                        side.take(contact, scale(normal, j));
                        response.push[0] -= normal[0] * depth;
                        response.push[1] -= normal[1] * depth;
                        response.held += 1;
                        hit.change = j / params.mass;
                        hit.car_impulse = taken(&side);
                        hit.impulse = hit.change * params.mass / TONNE;
                        response.hits.push(hit);
                        continue;
                    }
                    came_loose = Some((first, params.anchor / measure));
                }
                let speed_before = dot(side.velocity, normal);
                let mut strike = Strike {
                    record,
                    prop: index,
                    model_key: prop.model_key,
                    closing_speed: closing,
                    car_delta_v: 0.0,
                    came_loose: came_loose.is_some(),
                    vanished: false,
                };
                if loose >= POOL {
                    prop.state = PropState::Gone;
                    strike.vanished = true;
                    response.strikes.push(strike);
                    hit.change = closing;
                    hit.car_impulse = taken(&side);
                    response.hits.push(hit);
                    continue;
                }
                loose += 1;
                let mut body = Body {
                    rotation: [1.0, 0.0, 0.0, 0.0],
                    centre: add(prop.rest_centre, [0.0, 0.0, WAKE_LIFT]),
                    velocity: [0.0; 3],
                    spin: [0.0; 3],
                    age: 0.0,
                    still: 0.0,
                    asleep: false,
                };
                if let Some((first, fraction)) = came_loose {
                    // What tore it loose, at its base; the car pays the same.
                    let impulse = scale(first, fraction);
                    side.take(contact, impulse);
                    let arm = sub(add(prop.origin, [0.0, 0.0, WAKE_LIFT]), body.centre);
                    apply_to_body(prop, &params, &mut body, arm, impulse);
                }
                prop.state = PropState::Loose(body);
                resolve_loose(prop, &params, contact, normal, car.mass, &mut side);
                if let PropState::Loose(body) = &mut prop.state {
                    body.centre = add(body.centre, scale(normal, depth));
                }
                strike.car_delta_v = speed_before - dot(side.velocity, normal);
                response.strikes.push(strike);
                hit.change = length(moving(&prop.state));
                hit.car_impulse = taken(&side);
                hit.impulse = hit.change * params.mass / TONNE;
                response.hits.push(hit);
            }
        }
        self.loose = loose;
        response.delta_velocity = [
            side.velocity[0] - car.velocity[0],
            side.velocity[1] - car.velocity[1],
        ];
        response.delta_vertical_speed = side.velocity[2] - car.vertical_speed;
        response.delta_yaw_rate = side.yaw_rate - car.yaw_rate;
        response
    }

    /// One step of every loose prop: gravity, the ground, damping, sleep,
    /// lifetime. `ground` is the highest drive surface at a point that is no
    /// more than `GROUND_REACH` above the height given.
    pub fn step(&mut self, dt: f32, ground: &mut dyn FnMut([f32; 2], f32) -> Option<f32>) {
        let mut gone = 0usize;
        for props in self.records.values_mut() {
            for prop in props.iter_mut() {
                let Some(params) = prop.params else {
                    continue;
                };
                let PropState::Loose(mut body) = prop.state else {
                    continue;
                };
                body.age += dt;
                if params.lifetime > 0.0 && body.age >= params.lifetime {
                    prop.state = PropState::Gone;
                    gone += 1;
                    continue;
                }
                if !body.asleep {
                    settle(prop, &params, &mut body, dt, ground);
                }
                if body.centre[2] < prop.rest_centre[2] - FALL_LIMIT {
                    prop.state = PropState::Gone;
                    gone += 1;
                    continue;
                }
                prop.state = PropState::Loose(body);
            }
        }
        self.loose -= gone;
    }

    /// Every resident prop that is drawn, with its record and index.
    #[cfg(test)]
    fn drawn(&self) -> impl Iterator<Item = (usize, usize, &Prop)> {
        self.records.iter().flat_map(|(&record, props)| {
            props
                .iter()
                .enumerate()
                .filter(|(_, prop)| prop.state != PropState::Gone)
                .map(move |(index, prop)| (record, index, prop))
        })
    }
}

/// One step of a loose prop's motion against the ground.
fn settle(
    prop: &Prop,
    params: &PropParams,
    body: &mut Body,
    dt: f32,
    ground: &mut dyn FnMut([f32; 2], f32) -> Option<f32>,
) {
    body.velocity[2] -= GRAVITY * dt;
    body.centre = add(body.centre, scale(body.velocity, dt));
    body.rotation = integrate_rotation(body.rotation, body.spin, dt);

    let up = [0.0, 0.0, 1.0];
    let mut touching = false;
    let mut deepest = 0.0f32;
    let points = prop.corners.map(|corner| {
        add(
            rotate(body.rotation, sub(corner, prop.rest_centre)),
            body.centre,
        )
    });
    let lowest = points
        .iter()
        .map(|point| point[2])
        .fold(f32::INFINITY, f32::min);
    // One query under the centre stands for every corner: a prop is small
    // beside the ground's changes, and the query is the cost.
    let ground_height = ground([body.centre[0], body.centre[1]], lowest).or_else(|| {
        let away =
            (body.centre[0] - prop.rest_centre[0]).hypot(body.centre[1] - prop.rest_centre[1]);
        (away < REST_FLOOR_REACH && lowest + GROUND_REACH >= prop.rest_floor)
            .then_some(prop.rest_floor)
    });
    for point in points {
        let Some(height) = ground_height else {
            break;
        };
        if point[2] >= height {
            continue;
        }
        touching = true;
        deepest = deepest.max(height - point[2]);
        let arm = sub(point, body.centre);
        let point_velocity = add(body.velocity, cross(body.spin, arm));
        if point_velocity[2] >= 0.0 {
            continue;
        }
        let k = 1.0 / params.mass
            + dot(
                cross(
                    prop.inverse_inertia(params, body.rotation, cross(arm, up)),
                    arm,
                ),
                up,
            );
        let j = -(1.0 + params.restitution) * point_velocity[2] / k;
        let mut impulse = [0.0, 0.0, j];
        let slide = [point_velocity[0], point_velocity[1], 0.0];
        let slide_speed = length(slide);
        if slide_speed > 1.0e-4 {
            // Never more than stops the slide at this corner.
            let friction = (params.friction * j * (slide_speed / FULL_FRICTION_SLIDE).min(1.0))
                .min(slide_speed / k);
            impulse = sub(impulse, scale(slide, friction / slide_speed));
        }
        apply_to_body(prop, params, body, arm, impulse);
    }
    if deepest > 0.0 {
        body.centre[2] += deepest * GROUND_CORRECTION;
    }
    body.velocity = scale(body.velocity, (1.0 - LINEAR_DAMPING * dt).max(0.0));
    body.spin = scale(body.spin, (1.0 - ANGULAR_DAMPING * dt).max(0.0));
    if touching && length(body.velocity) < SLEEP_SPEED && length(body.spin) < SLEEP_SPIN {
        body.still += dt;
        if body.still >= SLEEP_AFTER {
            body.asleep = true;
            body.velocity = [0.0; 3];
            body.spin = [0.0; 3];
        }
    } else {
        body.still = 0.0;
    }
}

/// The car against a loose prop until they stop closing. Whether they were
/// closing at all.
fn resolve_loose(
    prop: &mut Prop,
    params: &PropParams,
    contact: [f32; 3],
    normal: [f32; 3],
    car_mass: f32,
    side: &mut CarSide,
) -> bool {
    let PropState::Loose(mut body) = prop.state else {
        return false;
    };
    let mut closed = false;
    for _ in 0..CONTACT_PASSES {
        let arm = sub(contact, body.centre);
        let prop_velocity = add(body.velocity, cross(body.spin, arm));
        let relative = sub(prop_velocity, side.point_velocity(contact));
        let along = dot(relative, normal);
        if along >= 0.0 {
            break;
        }
        closed = true;
        let k = side.resistance(contact, normal)
            + 1.0 / params.mass
            + dot(
                cross(
                    prop.inverse_inertia(params, body.rotation, cross(arm, normal)),
                    arm,
                ),
                normal,
            );
        let j = (-(1.0 + params.restitution) * along / k)
            .max(MINIMUM_SEPARATION * params.mass.min(car_mass));
        let mut impulse = scale(normal, j);
        let slide = sub(relative, scale(normal, along));
        let slide_speed = length(slide);
        if slide_speed > 1.0e-4 {
            let friction = params.friction * j * (slide_speed / FULL_FRICTION_SLIDE).min(1.0);
            impulse = sub(impulse, scale(slide, friction / slide_speed));
        }
        apply_to_body(prop, params, &mut body, arm, impulse);
        side.take(contact, impulse);
    }
    prop.state = PropState::Loose(body);
    closed
}

fn apply_to_body(
    prop: &Prop,
    params: &PropParams,
    body: &mut Body,
    arm: [f32; 3],
    impulse: [f32; 3],
) {
    body.velocity = add(body.velocity, scale(impulse, 1.0 / params.mass));
    body.spin = add(
        body.spin,
        prop.inverse_inertia(params, body.rotation, cross(arm, impulse)),
    );
}

/// Whether the car's box meets the prop's, by separating axes over both
/// boxes' own: the normal from the car to the prop, how deep, and where they
/// touch.
fn car_overlap(
    car: &CarBody,
    corners: &[[f32; 3]; 8],
    prop_axes: &[[f32; 3]; 3],
) -> Option<([f32; 3], f32, [f32; 3])> {
    let forward = [car.forward[0], car.forward[1], 0.0];
    let left = [-car.forward[1], car.forward[0], 0.0];
    let car_axes = [forward, left, [0.0, 0.0, 1.0]];
    let middle = corners
        .iter()
        .fold([0.0f32; 3], |sum, corner| add(sum, scale(*corner, 0.125)));
    let mut best = None::<([f32; 3], f32)>;
    for axis in car_axes.iter().chain(prop_axes.iter()) {
        if dot(*axis, *axis) < 0.5 {
            continue;
        }
        let car_middle = dot(car.centre, *axis);
        let car_extent = (0..3)
            .map(|index| car.half[index] * dot(car_axes[index], *axis).abs())
            .sum::<f32>();
        let (low, high) =
            corners
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), corner| {
                    let along = dot(*corner, *axis);
                    (low.min(along), high.max(along))
                });
        let overlap = (car_middle + car_extent).min(high) - (car_middle - car_extent).max(low);
        if overlap <= 0.0 {
            return None;
        }
        if best.is_none_or(|(_, depth)| overlap < depth) {
            let towards = dot(sub(middle, car.centre), *axis);
            let normal = if towards < 0.0 {
                scale(*axis, -1.0)
            } else {
                *axis
            };
            best = Some((normal, overlap));
        }
    }
    let (normal, depth) = best?;
    // Where they touch: the middle of what the two share along the car's
    // axes, which span the space.
    let mut contact = [0.0f32; 3];
    for (index, axis) in car_axes.iter().enumerate() {
        let car_middle = dot(car.centre, *axis);
        let (low, high) =
            corners
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), corner| {
                    let along = dot(*corner, *axis);
                    (low.min(along), high.max(along))
                });
        let from = (car_middle - car.half[index]).max(low);
        let to = (car_middle + car.half[index]).min(high);
        contact = add(contact, scale(*axis, 0.5 * (from + to)));
    }
    Some((normal, depth, contact))
}

fn integrate_rotation(rotation: [f32; 4], spin: [f32; 3], dt: f32) -> [f32; 4] {
    let [w, x, y, z] = rotation;
    let [a, b, c] = spin;
    let half = 0.5 * dt;
    let next = [
        w + half * (-a * x - b * y - c * z),
        x + half * (a * w + b * z - c * y),
        y + half * (b * w + c * x - a * z),
        z + half * (c * w + a * y - b * x),
    ];
    let length =
        (next[0] * next[0] + next[1] * next[1] + next[2] * next[2] + next[3] * next[3]).sqrt();
    if length <= 1.0e-9 {
        [1.0, 0.0, 0.0, 0.0]
    } else {
        next.map(|value| value / length)
    }
}

fn rotate(rotation: [f32; 4], vector: [f32; 3]) -> [f32; 3] {
    let [w, x, y, z] = rotation;
    let axis = [x, y, z];
    let t = scale(cross(axis, vector), 2.0);
    add(add(vector, scale(t, w)), cross(axis, t))
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

fn cross2(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The records as `0x34026` ships them, the fields that matter here.
    fn model(
        name: &str,
        key: u32,
        mass: f32,
        inertia: [f32; 3],
        com_z: f32,
        anchor: f32,
        lifetime: f32,
    ) -> PropModel {
        PropModel {
            key,
            name: name.to_string(),
            mass,
            inertia,
            centre_of_mass: [0.0, 0.0, com_z],
            lifetime,
            anchor,
            restitution: 0.1,
            friction: 0.1,
            material: 0,
            surface: 0,
        }
    }

    const BARREL: u32 = 0x7D0C_5A26;
    const SIGN: u32 = 0x1111_2222;
    const DOOR: u32 = 0x3333_4444;

    fn world() -> PropWorld {
        PropWorld::new(&[
            model(
                "ZCS_Barrel_A",
                BARREL,
                0.9,
                [0.417, 0.4603, 0.3035],
                0.95,
                0.0,
                0.0,
            ),
            model(
                "CS_STREETSIGN_B",
                SIGN,
                0.005,
                [0.0063, 0.0069, 0.0006],
                1.95,
                0.2,
                0.0,
            ),
            model(
                "ZCS_XO_GreenHDoor_00",
                DOOR,
                0.2,
                [0.98, 0.54, 0.45],
                0.0,
                0.0,
                0.1,
            ),
        ])
    }

    fn placed(key: u32, at: [f32; 2], half: [f32; 2], height: f32) -> CookedProp {
        CookedProp {
            model_key: key,
            section: 104,
            instance: 7,
            origin: [at[0], at[1], 0.0],
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            local_min: [-half[0], -half[1], 0.0],
            local_max: [half[0], half[1], height],
        }
    }

    /// A 240SX-sized body heading along x with its front face at `front_at`.
    fn car(speed: f32, front_at: f32) -> CarBody {
        CarBody {
            centre: [front_at - 2.2, 0.0, 0.75],
            forward: [1.0, 0.0],
            half: [2.2, 0.85, 0.6],
            velocity: [speed, 0.0],
            vertical_speed: 0.0,
            yaw_rate: 0.0,
            mass: 1_250.0,
            yaw_inertia: 1_250.0 * (4.4f32.powi(2) + 1.7f32.powi(2)) / 12.0,
        }
    }

    fn flat(_: [f32; 2], _: f32) -> Option<f32> {
        Some(0.0)
    }

    /// Drives `body` on for `steps` physics steps with the props answering.
    fn drive(world: &mut PropWorld, body: &mut CarBody, steps: usize) -> Vec<Strike> {
        let mut strikes = Vec::new();
        for _ in 0..steps {
            body.centre[0] += body.velocity[0] / 120.0;
            body.centre[1] += body.velocity[1] / 120.0;
            let response = world.strike(body);
            body.velocity[0] += response.delta_velocity[0];
            body.velocity[1] += response.delta_velocity[1];
            body.centre[0] += response.push[0];
            body.centre[1] += response.push[1];
            strikes.extend(response.strikes);
            world.step(1.0 / 120.0, &mut flat);
        }
        strikes
    }

    #[test]
    fn the_spawn_clamps_are_applied() {
        let params = PropParams::from_model(&model("B", 1, 0.9, [0.4; 3], 0.95, 0.2, 0.0));
        assert_eq!(params.mass, 900.0);
        assert_eq!(params.restitution, RESTITUTION_CAP);
        assert_eq!(params.friction, FRICTION_FLOOR);
        assert_eq!(params.anchor, 200.0);
    }

    /// The reported "speed dampening": a 0.9 t barrel met head-on at 30 m/s.
    /// All but inelastic, the car counting as 1.85 t: the first contact
    /// takes about 9 m/s off it, and the car goes on pushing the barrel for
    /// as long as it stays in front.
    #[test]
    fn a_barrel_takes_speed_off_the_car() {
        let mut world = world();
        world.insert_record(5, &[placed(BARREL, [10.0, 0.0], [0.35, 0.35], 1.2)]);
        let mut body = car(30.0, 9.6);
        let strikes = drive(&mut world, &mut body, 1);
        assert_eq!(strikes.len(), 1, "{strikes:?}");
        assert!(!strikes[0].vanished && !strikes[0].came_loose);
        let first = strikes[0].car_delta_v;
        assert!(
            (7.0..11.0).contains(&first),
            "the first contact took {first} m/s"
        );
        assert!((30.0 - body.velocity[0] - first).abs() < 1.0e-3);

        assert!(drive(&mut world, &mut body, 60).is_empty(), "struck once");
        let lost = 30.0 - body.velocity[0];
        assert!((first..14.0).contains(&lost), "the car lost {lost} m/s");
        assert_eq!(world.loose(), 1);
    }

    /// A 5 kg sign on a 0.2 t m/s anchor: the anchor gives way to anything
    /// faster than a crawl, the car pays about 0.1 m/s, and the sign, kicked
    /// at its base, leaves fast with its top falling back towards the car.
    /// A snapshot keeps the struck sign and nothing of the standing
    /// barrel; put back, the sign is loose again and a record loaded since
    /// stands.
    #[test]
    fn a_snapshot_puts_the_struck_props_back() {
        let mut world = world();
        world.insert_record(1, &[placed(SIGN, [10.0, 0.0], [0.05, 0.3], 2.4)]);
        world.insert_record(2, &[placed(BARREL, [50.0, 0.0], [0.35, 0.35], 1.2)]);
        let mut body = car(20.0, 9.8);
        drive(&mut world, &mut body, 1);
        let struck = world.prop(1, 0).unwrap().state;
        assert!(matches!(struck, PropState::Loose(_)));
        let checkpoint = world.checkpoint();
        assert_eq!(checkpoint.records.len(), 1);
        assert_eq!(world.loose(), 1);
        // Later: the sign gone, the barrel struck.
        if let Some(props) = world.records.get_mut(&1) {
            props[0].state = PropState::Gone;
        }
        let mut body = car(20.0, 49.8);
        drive(&mut world, &mut body, 1);
        assert!(matches!(
            world.prop(2, 0).unwrap().state,
            PropState::Loose(_)
        ));
        world.restore(&checkpoint);
        assert_eq!(world.prop(1, 0).unwrap().state, struck);
        assert_eq!(world.prop(2, 0).unwrap().state, PropState::Standing);
        assert_eq!(world.loose(), 1);
    }

    #[test]
    fn a_street_sign_costs_the_car_almost_nothing() {
        let mut world = world();
        world.insert_record(1, &[placed(SIGN, [10.0, 0.0], [0.05, 0.3], 2.4)]);
        let mut body = car(20.0, 9.8);
        let strikes = drive(&mut world, &mut body, 1);
        assert_eq!(strikes.len(), 1);
        assert!(strikes[0].came_loose);
        assert!(strikes[0].car_delta_v < 0.3, "{strikes:?}");
        let PropState::Loose(sign) = world.prop(1, 0).unwrap().state else {
            panic!("the sign is loose");
        };
        assert!(sign.velocity[0] > 20.0, "{sign:?}");
        assert!(sign.spin[1] < 0.0, "{sign:?}");
    }

    /// A car in its reset ghost passes through a loose prop (`0x5B5204`)
    /// and still strikes a standing one.
    #[test]
    fn a_ghost_passes_through_loose_props_alone() {
        let mut world = world();
        world.insert_record(
            1,
            &[
                placed(BARREL, [10.0, 0.0], [0.35, 0.35], 1.2),
                placed(BARREL, [10.0, 20.0], [0.35, 0.35], 1.2),
            ],
        );
        let mut body = car(15.0, 9.7);
        assert_eq!(drive(&mut world, &mut body, 1).len(), 1);
        let PropState::Loose(before) = world.prop(1, 0).unwrap().state else {
            panic!("the barrel is loose");
        };
        // Overlapping the loose barrel again, in the ghost: nothing taken.
        let mut ghost = car(15.0, 0.0);
        ghost.centre = [before.centre[0], before.centre[1], 0.75];
        let response = world.strike_special(&ghost, true);
        assert_eq!(response.ghost_overlaps, 1);
        assert!(response.hits.is_empty() && response.strikes.is_empty());
        assert_eq!(response.delta_velocity, [0.0, 0.0]);
        assert_eq!(world.prop(1, 0).unwrap().state, PropState::Loose(before));
        // Out of the ghost, the same overlap pushes the barrel out.
        let response = world.strike_special(&ghost, false);
        assert_eq!(response.ghost_overlaps, 0);
        assert_ne!(world.prop(1, 0).unwrap().state, PropState::Loose(before));
        // A standing barrel is struck in the ghost too.
        let mut ghost = car(15.0, 9.7);
        ghost.centre[1] = 20.0;
        let response = world.strike_special(&ghost, true);
        assert_eq!(response.strikes.len(), 1);
        assert_eq!(response.ghost_overlaps, 0);
    }

    /// Below the anchor the prop is a wall.
    #[test]
    fn an_anchor_holds_against_a_crawl() {
        let mut world = world();
        world.insert_record(1, &[placed(SIGN, [10.0, 0.0], [0.05, 0.3], 2.4)]);
        let response = world.strike(&car(0.05, 9.97));
        assert!(response.strikes.is_empty());
        assert_eq!(response.held, 1);
        assert!(
            (0.05 + response.delta_velocity[0]).abs() < 0.01,
            "{:?}",
            response.delta_velocity
        );
        assert!(response.push[0] < 0.0);
        assert_eq!(world.prop(1, 0).unwrap().state, PropState::Standing);
    }

    #[test]
    fn a_prop_the_car_does_not_reach_is_left_alone() {
        let mut world = world();
        world.insert_record(1, &[placed(BARREL, [10.0, 0.0], [0.35, 0.35], 1.2)]);
        let response = world.strike(&car(30.0, 9.5));
        assert!(response.strikes.is_empty() && response.held == 0);
        assert_eq!(response.delta_velocity, [0.0, 0.0]);
        // Nor one the car passes over.
        let mut high = car(30.0, 9.75);
        high.centre[2] = 2.5;
        assert!(world.strike(&high).strikes.is_empty());
    }

    /// Struck off-centre by the car's corner, it spins away, lands, slides
    /// and lies still on the ground.
    #[test]
    fn a_struck_barrel_comes_to_rest_on_the_ground() {
        let mut world = world();
        world.insert_record(1, &[placed(BARREL, [10.0, 0.0], [0.35, 0.35], 1.2)]);
        let mut body = car(15.0, 9.6);
        body.centre[1] = -0.8;
        let strikes = drive(&mut world, &mut body, 1);
        assert_eq!(strikes.len(), 1);
        let PropState::Loose(barrel) = world.prop(1, 0).unwrap().state else {
            panic!("struck");
        };
        assert!(
            barrel.spin[2] > 0.0,
            "hit right of its centre, it turns left: {barrel:?}"
        );
        // The car drives off; the barrel is left to itself.
        for _ in 0..(120 * 8) {
            world.step(1.0 / 120.0, &mut flat);
        }
        let prop = world.prop(1, 0).unwrap();
        let PropState::Loose(barrel) = prop.state else {
            panic!("the barrel lies where it fell");
        };
        assert!(barrel.asleep, "{barrel:?}");
        assert!(barrel.centre[0] > 11.0, "it went somewhere: {barrel:?}");
        let lowest = prop
            .corners_now()
            .iter()
            .map(|corner| corner[2])
            .fold(f32::INFINITY, f32::min);
        assert!(
            lowest.abs() < 0.05,
            "resting on the ground, lowest corner {lowest}"
        );
        assert_eq!(world.loose(), 1, "lifetime 0 keeps it");
    }

    /// With no drive surface under it, a prop near where it stood lands on
    /// the floor it stood on; one knocked well away falls, and is given up
    /// on once it has fallen far enough.
    #[test]
    fn with_no_ground_a_prop_keeps_the_floor_it_stood_on() {
        let mut world = world();
        world.insert_record(1, &[placed(BARREL, [10.0, 0.0], [0.35, 0.35], 1.2)]);
        let mut body = car(4.0, 9.64);
        drive(&mut world, &mut body, 1);
        let mut nothing = |_: [f32; 2], _: f32| None;
        for _ in 0..(120 * 4) {
            world.step(1.0 / 120.0, &mut nothing);
        }
        let PropState::Loose(barrel) = world.prop(1, 0).unwrap().state else {
            panic!("it is still there");
        };
        assert!(barrel.centre[2] > 0.3, "on its old floor: {barrel:?}");

        let mut world = self::world();
        world.insert_record(1, &[placed(BARREL, [10.0, 0.0], [0.35, 0.35], 1.2)]);
        let mut body = car(30.0, 9.6);
        drive(&mut world, &mut body, 1);
        for _ in 0..(120 * 6) {
            world.step(1.0 / 120.0, &mut nothing);
        }
        assert_eq!(world.prop(1, 0).unwrap().state, PropState::Gone);
        assert_eq!(world.loose(), 0);
    }

    #[test]
    fn a_lifetime_deletes_the_prop() {
        let mut world = world();
        world.insert_record(1, &[placed(DOOR, [10.0, 0.0], [0.05, 0.6], 2.0)]);
        world.strike(&car(10.0, 10.0));
        assert_eq!(world.loose(), 1);
        for _ in 0..24 {
            world.step(1.0 / 120.0, &mut flat);
        }
        assert_eq!(world.prop(1, 0).unwrap().state, PropState::Gone);
        assert_eq!(world.loose(), 0);
        assert!(world.prop(1, 0).unwrap().model_matrix().is_none());
        assert_eq!(world.drawn().count(), 0);
    }

    /// A hit's impulse (`0x5A9620`'s, tonne metres a second) is the prop's
    /// momentum from rest: its speed times its mass; a prop gone with the
    /// pool full gives none.
    #[test]
    fn a_hits_impulse_is_the_props_momentum() {
        let mut world = world();
        world.insert_record(1, &[placed(BARREL, [10.0, 0.0], [0.35, 0.35], 1.2)]);
        let response = world.strike(&car(10.0, 9.75));
        let hit = response.hits[0];
        let prop = world.prop(1, 0).unwrap();
        let PropState::Loose(barrel) = prop.state else {
            panic!("it stands");
        };
        let mass = prop.params.unwrap().mass;
        assert!(hit.impulse > 0.0);
        assert!(
            (hit.impulse - length(barrel.velocity) * mass / TONNE).abs() < 1e-5,
            "{hit:?} {barrel:?}"
        );

        let row = (0..=POOL)
            .map(|index| placed(BARREL, [10.0, index as f32 * 10.0], [0.35, 0.35], 1.2))
            .collect::<Vec<_>>();
        let mut world = self::world();
        world.insert_record(1, &row);
        let mut last = None;
        for index in 0..=POOL {
            let mut body = car(20.0, 9.75);
            body.centre[1] = index as f32 * 10.0;
            last = world.strike(&body).hits.last().copied();
        }
        let gone = last.unwrap();
        assert!(gone.change > 0.0);
        assert_eq!(gone.impulse, 0.0);
    }

    /// 32 loose at once; the 33rd struck vanishes, and a record that reloads
    /// brings its props back standing and gives the pool back.
    #[test]
    fn the_pool_holds_thirty_two() {
        let mut world = world();
        let row = (0..33)
            .map(|index| placed(BARREL, [10.0, index as f32 * 10.0], [0.35, 0.35], 1.2))
            .collect::<Vec<_>>();
        world.insert_record(1, &row);
        let mut vanished = 0;
        for index in 0..33 {
            let mut body = car(20.0, 9.75);
            body.centre[1] = index as f32 * 10.0;
            vanished += world
                .strike(&body)
                .strikes
                .iter()
                .filter(|strike| strike.vanished)
                .count();
        }
        assert_eq!(world.loose(), POOL);
        assert_eq!(vanished, 1);
        assert_eq!(world.prop(1, 32).unwrap().state, PropState::Gone);
        assert_eq!(world.counts(), (33, 1));
        world.insert_record(1, &row);
        assert_eq!(world.loose(), 0);
        assert_eq!(world.prop(1, 32).unwrap().state, PropState::Standing);
        world.remove_record(1);
        assert!(world.prop(1, 0).is_none());
        assert!(world.is_empty());
    }

    /// Records leave with their visuals, and take their loose props out of
    /// the pool with them.
    #[test]
    fn retain_lets_records_go_and_frees_their_pool() {
        let mut world = world();
        world.insert_record(1, &[placed(BARREL, [10.0, 0.0], [0.35, 0.35], 1.2)]);
        world.insert_record(2, &[placed(BARREL, [40.0, 0.0], [0.35, 0.35], 1.2)]);
        world.strike(&car(20.0, 9.75));
        assert_eq!(world.loose(), 1);
        assert_eq!(world.model_name(BARREL), "ZCS_Barrel_A");
        world.retain(|record| record == 2);
        assert!(!world.has_record(1) && world.has_record(2));
        assert_eq!(world.loose(), 0);
        assert_eq!(world.drawn().count(), 1);
    }

    /// The draw matrix takes the standing geometry to where the body is.
    #[test]
    fn the_matrix_carries_the_standing_geometry() {
        let mut world = world();
        world.insert_record(1, &[placed(BARREL, [10.0, 4.0], [0.35, 0.35], 1.2)]);
        assert_eq!(world.prop(1, 0).unwrap().model_matrix(), Some(IDENTITY));
        let mut body = car(12.0, 9.75);
        body.centre[1] = 4.3;
        world.strike(&body);
        for _ in 0..30 {
            world.step(1.0 / 120.0, &mut flat);
        }
        let prop = world.prop(1, 0).unwrap();
        let PropState::Loose(barrel) = prop.state else {
            panic!("struck");
        };
        assert!(barrel.rotation[0] < 0.99999, "it turned: {barrel:?}");
        let matrix = prop.model_matrix().unwrap();
        for point in [[10.35, 4.35, 1.2], [9.65, 3.65, 0.0], [10.0, 4.0, 0.6]] {
            let moved = prop.place(point);
            let by_matrix: [f32; 3] = std::array::from_fn(|row| {
                matrix[row] * point[0]
                    + matrix[4 + row] * point[1]
                    + matrix[8 + row] * point[2]
                    + matrix[12 + row]
            });
            for axis in 0..3 {
                assert!(
                    (moved[axis] - by_matrix[axis]).abs() < 1.0e-4,
                    "{moved:?} {by_matrix:?}"
                );
            }
        }
    }
}
