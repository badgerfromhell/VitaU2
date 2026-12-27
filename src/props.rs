//! The original's breakable props at run time (item 45).
//!
//! A prop stands where the cook put it until the car's body meets it. Then it
//! is struck with the impulse the original's contact solver would give it,
//! the car loses what it gave, and the prop flies, falls and lies where it
//! stops until its record is let go, and stands again when the world is made
//! anew.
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
//!   lifetime of 0 keeps it.
//! - **Once loose, never again standing** in the world as loaded: its bit in
//!   the map at `0x86AD78` is set (`0x5B1390`), and a section coming back
//!   stands only the props whose bits are clear (`0x5B0C30`). Its body goes
//!   with the section under it, within 128 frames (`0x5AD420`). The map is
//!   cleared with the world made anew (`0x5B4220`, out of `0x5FF490` and the
//!   load `0x57F2D0`), as a race's start, its Restart and its end do (codes
//!   9, 10 and 0x10 of `0x6037C0`, `0x5819F0`): [`PropWorld::stand`]. A
//!   car's reset touches none of it.
//! - Gravity 9.8 (`0x7FBEF0`). At most 32 props are loose at once
//!   (`0x5B4220`), and one struck with the pool full
//!   vanishes until its section reloads (`0x5B31F0`: its proxy is deleted,
//!   which hides it, `0x5ADA90`, and no body is made of it nor its bit set).
//! - **Room in the pool**, `0x59E350`, `0x5AD420` ([`PropWorld::make_room`]):
//!   with fewer than ten slots left, every 128th frame, the loose props at
//!   rest (`+0x506` clear) over 300 m from the nearest human car, or over
//!   120 m and struck more than 15 s ago, are deleted; with fewer than four,
//!   every frame, those over 20 m.
//! - **A loose prop is a body too**, `0x5ADF90` (`+0x19` set while awake): the
//!   broad phase runs for it as for a car (`0x5B23B0`), over the polygons
//!   (`0x5AE930`) and every body and standing prop ([`PropWorld::collide`]).
//!   So a barrel bounces off a wall and knocks the next one loose. A pair's
//!   restitution and friction are the larger of the two's (`0x5AF0E0`,
//!   `0x5941C0`). Ours: the box's corners against the wall's face, and an
//!   overlap eased out over the next steps.
//! - **It sleeps at once** when what it touches holds it slower than 0.1 m/s
//!   and 0.1 rad/s with no car on it lately ([`SLEEP_SPEED`], `0x5A8D90`):
//!   an awake one is never let go for room, so the pool lives by it.
//! - **A car meets it where it was** (`0x5FFA50`, once a frame): a pair that
//!   overlaps at the frame's end is stepped back to when it first touched,
//!   found by halving the frame (`0x5B4BE0`), answered, and stepped on with
//!   what that left ([`PropWorld::strike_over`]).
//! - **What it touches is heard** (`0x5A9B10`, class 2 of `0x459680`): each
//!   touch of the ground, a wall or another prop is noted ([`Touch`]) with
//!   the first impulse's speed off the prop, `contact_sound`'s to play.
//!
//! Every live body meets them, the racers' too (`racer_props`).
//!
//! **Not the original's**, and named so nobody takes them for data: the
//! integrator, the ground contact against this runtime's drive surfaces, the
//! damping, the sleep of a prop wedged in walls, and both bodies as boxes: the car as its
//! model's, the prop as its faces'. The original collides a model's own
//! volume out of `L4RA.BUN` `0x80034020`, not decoded.

use crate::smokeables::{CookedProp, PropModel};
use crate::vecmath::{cross, dot};
use std::collections::{BTreeMap, HashMap};

/// Loose props at once, the original's pool.
pub const POOL: usize = 32;
/// `0x59E350`, `0x5AD420`: fewer slots left than this lets the far and the
/// old ones go, looked at every 128th frame, at 60 a second (taken: a frame
/// here is not the original's).
const ROOM_LOW: usize = 10;
const ROOM_SWEEP_S: f32 = 128.0 / 60.0;
/// `0x5AD670`: fewer than this, and every frame looks.
const ROOM_SHORT: usize = 4;
/// `0x7852A8`, and `0x7850D8` with fewer than [`ROOM_SHORT`] left, metres.
const ROOM_FAR: f32 = 300.0;
const ROOM_FAR_SHORT: f32 = 20.0;
/// `0x787AF4` seconds since it was struck, and `0x78AF80` metres.
const ROOM_OLD_S: f32 = 15.0;
const ROOM_OLD_FAR: f32 = 120.0;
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
/// How many times a car's contact with one prop is answered in a frame at
/// most, and all of its contacts in one round (`0x802084`, `0x802080`, read
/// by `0x5FFA50`).
const ROUNDS: usize = 2;
const EVENTS: usize = 20;
/// Halvings of the frame that find when a car and a prop first touched
/// (`0x5B4BE0`), and the way between them that is not worth another, metres
/// (ours: they are nearly all of a strike's cost).
const HALVINGS: usize = 8;
const SPLIT: f32 = 0.01;
/// "No activity" (`0x5A8D90`): a loose prop that touches something and moves
/// slower than this, metres and radians a second (`0x7A1B3C`, `0x7A1B40`),
/// sleeps at once, this long after a car last touched it: `0x7A1B48`'s 0.1 s
/// after their contact ended, which is 0.3 s after its last touch (`0x592BD0`).
const SLEEP_SPEED: f32 = 0.1;
const SLEEP_SPIN: f32 = 0.1;
const SLEEP_AFTER_CAR: f32 = 0.4;

// Not the original's.
const LINEAR_DAMPING: f32 = 0.5;
const ANGULAR_DAMPING: f32 = 2.0;
/// How far a prop may fall below where it stood before it is given up on.
const FALL_LIMIT: f32 = 40.0;
/// How far above a corner the ground under it may be found.
pub const GROUND_REACH: f32 = 0.6;
const GROUND_CORRECTION: f32 = 0.8;
/// How far above that ([`GROUND_REACH`]) the ground may be over the ground a
/// prop was last on: a kerb's or a planter's step.
const FLOOR_STEP: f32 = 0.4;
/// A prop wedged in walls neither lies nor falls: one that has turned no
/// faster than it may sleep, this near one spot for this long, metres and
/// seconds, sleeps too.
const SPOT: f32 = 0.02;
const SPOT_S: f32 = 0.5;
/// A face leaning more than this is the ground's ([`settle`]), not a wall's.
const WALL_LEAN: f32 = 0.7;
/// How far past a wall's edge a corner still meets it, metres.
const WALL_EDGE: f32 = 0.02;
/// A loose prop slower than this, and moved less than [`STILL_STEP`] since it
/// was last clear, asks for no walls.
const STILL_SPEED: f32 = 0.2;
const STILL_STEP: f32 = 0.01;
/// How far a step eases a prop out of what it stood in, metres, beside what
/// it moved itself: some stand part way through the ground, a wall or each
/// other.
const EASE: f32 = 0.02;
/// Seconds between two [`PropWorld::collide`]s that do anything: about 120 a
/// second hold a prop at any speed a car gives it, and the cars' own steps
/// are finer.
const COLLIDE_EVERY: f32 = 1.0 / 130.0;
/// A prop at rest is woken by another closing on it faster than this; slower,
/// it is what the other lies on.
const WAKE_SPEED: f32 = 0.4;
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
    /// The effect groups it fires, by hash, 0 for none: at its first strike
    /// (`+0x88`, `0x5ADF90`) and when its anchor gives (`+0x84`,
    /// `0x5A8D50`).
    pub struck_effect: u32,
    pub torn_effect: u32,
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
            struck_effect: model.struck_effect,
            torn_effect: model.torn_effect,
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
    /// Seconds since a car last touched it.
    quiet: f32,
    /// It touched the ground or another prop in its last step.
    rests: bool,
    /// The spot it is about, and the seconds it has been.
    spot: [f32; 3],
    spot_s: f32,
    pub asleep: bool,
    /// Its splash heard (`+0x50C`, [`PropWorld::take_splash`]).
    splashed: bool,
    /// Where it was last clear of the walls: which side of one it is on.
    clear: [f32; 3],
    /// The ground under its centre at its last step.
    floor: Option<f32>,
}

impl Body {
    /// `0x5B1540`, `0x5ADE10`: `prop`'s as it comes loose, at rest.
    fn woken(prop: &Prop) -> Self {
        let centre = add(prop.rest_centre, [0.0, 0.0, WAKE_LIFT]);
        Body {
            rotation: [1.0, 0.0, 0.0, 0.0],
            centre,
            velocity: [0.0; 3],
            spin: [0.0; 3],
            age: 0.0,
            quiet: 0.0,
            rests: false,
            spot: centre,
            spot_s: 0.0,
            asleep: false,
            splashed: false,
            clear: centre,
            floor: None,
        }
    }

    /// Where it is `t` seconds on, or back (`0x593280`), as it moves now.
    fn moved(&self, t: f32) -> Self {
        if t == 0.0 {
            return *self;
        }
        Body {
            centre: add(self.centre, scale(self.velocity, t)),
            rotation: integrate_rotation(self.rotation, self.spin, t),
            ..*self
        }
    }

    /// The body's velocity at `arm` from its centre.
    fn at(&self, arm: [f32; 3]) -> [f32; 3] {
        add(self.velocity, cross(self.spin, arm))
    }
}

/// What a loose prop touches that is no car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Against {
    Ground,
    Wall,
    /// Another prop, by its record and index.
    Prop(usize, usize),
}

/// A loose prop's touch, once a pair until they are taken
/// ([`PropWorld::touches`]): the pair's first (`0x592D80`), its first
/// impulse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub record: usize,
    pub prop: usize,
    pub against: Against,
    /// The impulse by the prop's inverse mass (`0x47A550`), metres a second.
    pub change: f32,
    /// The slide along it, metres a second.
    pub slide: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    /// The prop's model's material (`+0xDC`).
    pub material: u32,
}

/// Touches held at most: far more than 32 loose props have at once.
const TOUCHES: usize = 96;

/// An impulse as a touch reads it: itself (kilogram-metres a second), the
/// slide it met, and where.
#[derive(Clone, Copy, Debug)]
struct Blow {
    impulse: [f32; 3],
    slide: f32,
    point: [f32; 3],
}

/// `blow` of `prop`'s, if the pair has none yet.
fn note(
    touches: &mut Vec<Touch>,
    (record, prop): (usize, usize),
    against: Against,
    params: &PropParams,
    blow: Option<Blow>,
) {
    let Some(blow) = blow else {
        return;
    };
    let had = |touch: &Touch| (touch.record, touch.prop, touch.against) == (record, prop, against);
    if touches.len() >= TOUCHES || touches.iter().any(had) {
        return;
    }
    let impulse = length(blow.impulse);
    touches.push(Touch {
        record,
        prop,
        against,
        change: impulse / params.mass,
        slide: blow.slide,
        point: blow.point,
        normal: scale(blow.impulse, 1.0 / impulse.max(1.0e-9)),
        material: params.material,
    });
}

/// A wall's triangle, as [`PropWorld::collide`] asks for them.
pub type Face = [[f32; 3]; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PropState {
    /// Where the cook put it, drawn in place and not simulated.
    Standing,
    Loose(Body),
    /// Deleted after its lifetime or for the pool's room, struck with the
    /// pool full, or fallen out of the world: not drawn and not hit.
    Gone,
}

/// A loose prop as its effects see it: its frame riding with it (its axes
/// and its centre of gravity, `0x5B1FDD`), the one it stood in (its model's
/// origin, `0x5ADB20`), and its velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub now: [[f32; 4]; 4],
    pub stood: [[f32; 4]; 4],
    pub velocity: [f32; 3],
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
    /// Gone with the pool full, no bit set: it stands when its record comes
    /// back.
    unmade: bool,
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
            unmade: false,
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

    /// A loose prop as its effects see it, `None` for one standing or gone
    /// (its body deleted, and its emitters with it, `0x48BD70`).
    pub fn seat(&self) -> Option<Seat> {
        let PropState::Loose(body) = self.state else {
            return None;
        };
        let frame = |axes: [[f32; 3]; 3], at: [f32; 3]| {
            let row = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
            [
                row(axes[0], 0.0),
                row(axes[1], 0.0),
                row(axes[2], 0.0),
                row(at, 1.0),
            ]
        };
        Some(Seat {
            now: frame(
                self.rest_axes.map(|axis| rotate(body.rotation, axis)),
                body.centre,
            ),
            stood: frame(self.rest_axes, self.origin),
            velocity: body.velocity,
        })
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

    /// It and the car `back` seconds ago, by separating axes over both
    /// boxes' own: the normal from the car to the prop, how deep, and where
    /// they touch.
    fn car_overlap(&self, car: &CarBody, back: f32) -> Option<([f32; 3], f32, [f32; 3])> {
        if back != 0.0 {
            let mut then = self.clone();
            if let PropState::Loose(body) = &mut then.state {
                *body = body.moved(-back);
            }
            return then.car_overlap(&car.moved(-back), 0.0);
        }
        let axes = self.rest_axes.map(|axis| rotate(self.rotation(), axis));
        car_overlap(car, &self.corners_now(), &axes)
    }

    /// How long ago, of the last `dt` seconds, it and the car it is in first
    /// touched (`0x5B4BE0`): the frame's start for a pair never apart in it.
    fn met_ago(&self, car: &CarBody, dt: f32) -> f32 {
        let (velocity, spin) = match self.state {
            PropState::Loose(body) => (body.velocity, body.spin),
            _ => ([0.0; 3], [0.0; 3]),
        };
        let speed = length(sub(
            [car.velocity[0], car.velocity[1], car.vertical_speed],
            velocity,
        )) + car.yaw_rate.abs() * car.half[0]
            + length(spin) * self.radius;
        let (mut touching, mut apart) = (0.0, dt);
        for _ in 0..HALVINGS {
            if (apart - touching) * speed < SPLIT {
                break;
            }
            let t = 0.5 * (touching + apart);
            if self.car_overlap(car, t).is_some() {
                touching = t;
            } else {
                apart = t;
            }
        }
        touching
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

impl CarBody {
    /// Where it is `t` seconds on, or back (`0x593280`), as it moves now.
    fn moved(&self, t: f32) -> Self {
        let (sin, cos) = (self.yaw_rate * t).sin_cos();
        let [x, y] = self.forward;
        CarBody {
            centre: [
                self.centre[0] + self.velocity[0] * t,
                self.centre[1] + self.velocity[1] * t,
                self.centre[2] + self.vertical_speed * t,
            ],
            forward: [x * cos - y * sin, x * sin + y * cos],
            ..*self
        }
    }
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
    /// How far to move the car: out of props that held, and by what it lost
    /// or gained since it met each within the frame ([`PropWorld::strike_over`]).
    pub push: [f32; 2],
    /// How far to turn it for the same, radians.
    pub turn: f32,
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

    /// `car` as its contact left it.
    fn onto(&self, car: &mut CarBody) -> CarBody {
        car.velocity = [self.velocity[0], self.velocity[1]];
        car.vertical_speed = self.velocity[2];
        car.yaw_rate = self.yaw_rate;
        *car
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
    /// The loose ones in the order struck, the order they are answered in
    /// ([`PropWorld::collide`]).
    loose: Vec<(usize, usize)>,
    looked: f32,
    uncollided: f32,
}

/// A resident record's props, and the box in the ground's plane they stand
/// and lie within, grown as its loose ones leave it: what a car's broad
/// phase asks first (ours, for the original's grid `0x5B23B0`).
struct Stand {
    props: Vec<Prop>,
    low: [f32; 2],
    high: [f32; 2],
}

impl Stand {
    fn new(props: Vec<Prop>) -> Self {
        let mut stand = Stand {
            props,
            low: [f32::INFINITY; 2],
            high: [f32::NEG_INFINITY; 2],
        };
        stand.fit();
        stand
    }

    /// The box about every prop where it is now.
    fn fit(&mut self) {
        for prop in &self.props {
            cover(&mut self.low, &mut self.high, prop);
        }
    }

    fn meets(&self, centre: [f32; 3], reach: f32) -> bool {
        (0..2).all(|k| centre[k] + reach >= self.low[k] && centre[k] - reach <= self.high[k])
    }
}

fn cover(low: &mut [f32; 2], high: &mut [f32; 2], prop: &Prop) {
    let (centre, radius) = prop.bounds();
    for k in 0..2 {
        low[k] = low[k].min(centre[k] - radius);
        high[k] = high[k].max(centre[k] + radius);
    }
}

/// Every resident record's props.
#[derive(Default)]
pub struct PropWorld {
    records: BTreeMap<usize, Stand>,
    /// The props not standing of the records not resident, by record.
    away: BTreeMap<usize, Vec<(usize, PropState)>>,
    models: HashMap<u32, (PropParams, String)>,
    /// The loose props, record and index, in the order struck: never more
    /// than the pool.
    loose: Vec<(usize, usize)>,
    /// Seconds since the pool's last look ([`Self::make_room`]).
    looked: f32,
    /// Seconds since [`Self::collide`] last did anything.
    uncollided: f32,
    /// The props other props knocked loose, until they are taken
    /// ([`Self::take_knocked`]), and the walls about one: kept for their room.
    knocked: Vec<Strike>,
    faces: Vec<Face>,
    /// What the loose ones touched ([`Self::touches`]).
    touches: Vec<Touch>,
}

impl PropWorld {
    pub fn new(models: &[PropModel]) -> Self {
        Self {
            records: BTreeMap::new(),
            away: BTreeMap::new(),
            models: models
                .iter()
                .map(|model| {
                    (
                        model.key,
                        (PropParams::from_model(model), model.name.clone()),
                    )
                })
                .collect(),
            loose: Vec::with_capacity(POOL),
            looked: 0.0,
            knocked: Vec::with_capacity(POOL),
            uncollided: 0.0,
            faces: Vec::with_capacity(64),
            touches: Vec::with_capacity(TOUCHES),
        }
    }

    pub fn model_name(&self, key: u32) -> &str {
        self.models.get(&key).map_or("?", |(_, name)| name.as_str())
    }

    /// The effect groups a strike fires and whether each rides the prop
    /// (`0x5ADF90`'s `+0x88`, `0x5A8D50`'s `+0x84`); a prop gone with the
    /// pool full has no body to fire them.
    pub fn effects(&self, strike: &Strike) -> impl Iterator<Item = (u32, bool)> {
        let params = self.models.get(&strike.model_key).map(|(params, _)| params);
        let fires = |group: u32, when: bool| (when && !strike.vanished).then_some(group);
        [
            (params.and_then(|p| fires(p.struck_effect, true)), true),
            (
                params.and_then(|p| fires(p.torn_effect, strike.came_loose)),
                false,
            ),
        ]
        .into_iter()
        .filter_map(|(group, rides)| Some((group.filter(|&group| group != 0)?, rides)))
    }

    /// Whether a loose prop's splash is still to be heard, once a body
    /// (`0x46AE33..0x46AE52`: struck, `+0x505`, and its `+0x50C` clear).
    pub fn take_splash(&mut self, record: usize, index: usize) -> bool {
        let prop = self
            .records
            .get_mut(&record)
            .and_then(|stand| stand.props.get_mut(index));
        match prop.map(|prop| &mut prop.state) {
            Some(PropState::Loose(body)) => !std::mem::replace(&mut body.splashed, true),
            _ => false,
        }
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

    /// A record's props arrive standing, but for those come loose since the
    /// world was made, which are gone (`0x5B0C30`).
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
        let mut stand = Stand::new(props);
        for (index, mut state) in self.away.remove(&record).unwrap_or_default() {
            let Some(prop) = stand.props.get_mut(index) else {
                continue;
            };
            if matches!(state, PropState::Loose(_)) {
                if self.loose.len() >= POOL {
                    state = PropState::Gone;
                } else {
                    self.loose.push((record, index));
                }
            }
            prop.state = state;
            cover(&mut stand.low, &mut stand.high, prop);
        }
        self.records.insert(record, stand);
    }

    /// Lets go of a record, its loose props gone with it (`0x5AD420`).
    pub fn remove_record(&mut self, record: usize) {
        let Some(stand) = self.records.remove(&record) else {
            return;
        };
        self.loose.retain(|&(of, _)| of != record);
        let down = stand
            .props
            .iter()
            .enumerate()
            .filter(|(_, prop)| prop.state != PropState::Standing && !prop.unmade)
            .map(|(index, _)| (index, PropState::Gone))
            .collect::<Vec<_>>();
        if !down.is_empty() {
            self.away.insert(record, down);
        }
    }

    /// The world made anew, as a race's Restart makes it (`0x5B4220`): every
    /// prop stands, those of the records not resident too.
    pub fn stand(&mut self) {
        self.restore(&Checkpoint::default());
        self.knocked.clear();
    }

    pub fn prop(&self, record: usize, index: usize) -> Option<&Prop> {
        self.records.get(&record)?.props.get(index)
    }

    /// The props as a replay snapshot holds them (item 175, R3; N50's
    /// `n50_world_pop_spec.json`, `0x417980`): a standing prop is nothing,
    /// a struck or gone one its state, by record.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            records: self
                .records
                .iter()
                .map(|(&record, stand)| {
                    let moved = stand
                        .props
                        .iter()
                        .enumerate()
                        .filter(|(_, prop)| prop.state != PropState::Standing)
                        .map(|(index, prop)| (index, prop.state))
                        .collect::<Vec<_>>();
                    (record, moved)
                })
                .filter(|(_, moved)| !moved.is_empty())
                .chain(
                    self.away
                        .iter()
                        .map(|(&record, down)| (record, down.clone())),
                )
                .collect(),
            loose: self.loose.clone(),
            looked: self.looked,
            uncollided: self.uncollided,
        }
    }

    /// Back to a snapshot: every resident record's props standing, then the
    /// snapshot's states, those of a record not resident now for when it
    /// loads.
    pub fn restore(&mut self, checkpoint: &Checkpoint) {
        for stand in self.records.values_mut() {
            for prop in stand.props.iter_mut() {
                (prop.state, prop.unmade) = (PropState::Standing, false);
            }
        }
        self.away.clear();
        for (record, moved) in &checkpoint.records {
            if let Some(stand) = self.records.get_mut(record) {
                for &(index, state) in moved {
                    if let Some(prop) = stand.props.get_mut(index) {
                        prop.state = state;
                    }
                }
                stand.fit();
            } else {
                self.away.insert(*record, moved.clone());
            }
        }
        self.looked = checkpoint.looked;
        self.uncollided = checkpoint.uncollided;
        self.touches.clear();
        let mut loose = std::mem::take(&mut self.loose);
        loose.clone_from(&checkpoint.loose);
        loose.retain(|&(record, index)| self.prop(record, index).is_some());
        // One the snapshot holds loose and not in its order: its record was
        // away when the snapshot was taken, after an earlier one put it back
        // there. It joins behind the rest, as [`Self::insert_record`] has it.
        for (record, moved) in &checkpoint.records {
            let Some(stand) = self.records.get_mut(record) else {
                continue;
            };
            for &(index, state) in moved {
                if !matches!(state, PropState::Loose(_)) || loose.contains(&(*record, index)) {
                    continue;
                }
                let Some(prop) = stand.props.get_mut(index) else {
                    continue;
                };
                if loose.len() < POOL {
                    loose.push((*record, index));
                } else {
                    prop.state = PropState::Gone;
                }
            }
        }
        self.loose = loose;
    }

    pub fn loose(&self) -> usize {
        self.loose.len()
    }

    /// Resident props, and how many are gone.
    pub fn counts(&self) -> (usize, usize) {
        self.records.values().fold((0, 0), |(total, gone), stand| {
            (
                total + stand.props.len(),
                gone + stand
                    .props
                    .iter()
                    .filter(|prop| prop.state == PropState::Gone)
                    .count(),
            )
        })
    }

    /// Whether `car` is over the box of any record's props: the cheap half
    /// of [`Self::strike`], for the cars that are nowhere near one.
    pub fn in_reach(&self, car: &CarBody) -> bool {
        let reach = car.half[0].hypot(car.half[1]);
        self.records
            .values()
            .any(|stand| stand.meets(car.centre, reach))
    }

    /// [`Self::strike_over`] for a car standing where it is.
    #[cfg(test)]
    pub fn strike(&mut self, car: &CarBody) -> CarResponse {
        self.strike_over(car, 0.0, false)
    }

    /// The car against every prop it overlaps now, having moved for `dt`
    /// seconds to be there: what each prop takes, and what the car loses, as
    /// the original's contact has it (`0x5FFA50`). Each pair is put back to
    /// when it first touched (`0x5B4BE0`, `0x593630`), the earliest first,
    /// answered there and carried on with what it then moves at
    /// (`0x5B2610`), so a frame's length does not decide which face the car
    /// met or whether it met one at all.
    ///
    /// A `special` car (its reset ghost or its race over, `0x5AEEA0`) passes
    /// through loose props, struck props' bodies (kind 1, `0x5B3240`, `+0x12`
    /// set; `0x5B5204`), and meets standing ones, their proxies (kind 2,
    /// `0x5AD8F0`, `+0x12` clear), as any car does.
    pub fn strike_over(&mut self, car: &CarBody, dt: f32, special: bool) -> CarResponse {
        let mut response = CarResponse::default();
        let mut now = *car;
        for round in 0..ROUNDS {
            let mut events = [((0usize, 0usize), 0.0f32); EVENTS];
            let mut count = 0;
            let reach = now.half[0].hypot(now.half[1]);
            for (&record, stand) in &self.records {
                if !stand.meets(now.centre, reach) {
                    continue;
                }
                for (index, prop) in stand.props.iter().enumerate() {
                    if prop.params.is_none() || prop.state == PropState::Gone {
                        continue;
                    }
                    let centre = prop.centre();
                    if (centre[0] - now.centre[0]).hypot(centre[1] - now.centre[1])
                        > reach + prop.radius
                        || prop.car_overlap(&now, 0.0).is_none()
                    {
                        continue;
                    }
                    if special && prop.state != PropState::Standing {
                        response.ghost_overlaps += usize::from(round == 0);
                        continue;
                    }
                    if count == EVENTS {
                        continue;
                    }
                    // The earliest first, else as they stand in the world.
                    let back = prop.met_ago(&now, dt);
                    let at = events[..count]
                        .iter()
                        .position(|&(_, other)| other < back)
                        .unwrap_or(count);
                    events.copy_within(at..count, at + 1);
                    events[at] = ((record, index), back);
                    count += 1;
                }
            }
            if count == 0 {
                break;
            }
            for &(who, back) in &events[..count] {
                self.answer(who, &mut now, back, &mut response);
            }
        }
        response.delta_velocity = [
            now.velocity[0] - car.velocity[0],
            now.velocity[1] - car.velocity[1],
        ];
        response.delta_vertical_speed = now.vertical_speed - car.vertical_speed;
        response.delta_yaw_rate = now.yaw_rate - car.yaw_rate;
        response.push = [now.centre[0] - car.centre[0], now.centre[1] - car.centre[1]];
        response.turn = cross2(car.forward, now.forward).clamp(-1.0, 1.0).asin();
        response
    }

    /// One contact of the car's, `back` seconds ago, `now` where it ended:
    /// the prop's side of it and the car's, both carried on to the present.
    fn answer(
        &mut self,
        (record, index): (usize, usize),
        now: &mut CarBody,
        mut back: f32,
        response: &mut CarResponse,
    ) {
        let loose = self.loose.len();
        let Some(Stand { props, low, high }) = self.records.get_mut(&record) else {
            return;
        };
        let Some(prop) = props.get_mut(index) else {
            return;
        };
        let Some(params) = prop.params else {
            return;
        };
        // An earlier contact may have changed the car's way since: then where
        // on it they touch, if they do.
        let (normal, depth, contact) = loop {
            if let Some(met) = prop.car_overlap(now, back) {
                break met;
            }
            if back == 0.0 {
                return;
            }
            let way = length([now.velocity[0], now.velocity[1], 0.0]) * back;
            back = if way < SPLIT { 0.0 } else { 0.5 * back };
        };
        let mut car = now.moved(-back);
        let car_mass = car.mass;
        if let PropState::Loose(body) = &mut prop.state {
            *body = body.moved(-back);
        }
        let effective_mass = car.mass.max(CAR_MASS_FLOOR_KG);
        let mut side = CarSide {
            velocity: [car.velocity[0], car.velocity[1], car.vertical_speed],
            yaw_rate: car.yaw_rate,
            centre: car.centre,
            effective_mass,
            share: (car.mass / effective_mass).min(1.0),
            yaw_inertia: car.yaw_inertia.max(1.0),
        };

        let moving = |state: &PropState| match state {
            PropState::Loose(body) => body.velocity,
            _ => [0.0; 3],
        };
        let before = moving(&prop.state);
        // The slide: the car's point against the prop's, off the normal.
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
        let taken =
            |side: &CarSide| length(sub(side.velocity, velocity_before)) * car_mass / 1_000.0;
        // Both out of each other and on to the present.
        let on = |prop: &mut Prop| {
            if let PropState::Loose(body) = &mut prop.state {
                body.centre = add(body.centre, scale(normal, depth));
                *body = body.moved(back);
            }
        };
        if prop.state != PropState::Standing {
            let closed = resolve_loose(prop, &params, contact, normal, car.mass, &mut side);
            if let PropState::Loose(body) = &mut prop.state {
                body.quiet = 0.0;
                body.asleep &= !closed;
            }
            on(prop);
            cover(low, high, prop);
            if closed {
                hit.change = length(sub(moving(&prop.state), before));
                hit.car_impulse = taken(&side);
                hit.impulse = hit.change * params.mass / TONNE;
                response.hits.push(hit);
                *now = side.onto(&mut car).moved(back);
            }
            return;
        }

        let closing = dot(side.point_velocity(contact), normal);
        if closing <= 0.0 {
            return;
        }
        let mut came_loose = None::<([f32; 3], f32)>;
        if params.anchor > 0.0 {
            // Anchored, the prop is fixed: the impulse measured is the
            // first the original's solver gives against it, with the
            // car at its own mass.
            let arm = [contact[0] - car.centre[0], contact[1] - car.centre[1]];
            let first_k =
                1.0 / car.mass + cross2(arm, [normal[0], normal[1]]).powi(2) / side.yaw_inertia;
            let first = scale(normal, (1.0 + params.restitution) * closing / first_k);
            let measure = length(first).max(length(cross(sub(contact, prop.origin), first)));
            if measure < params.anchor {
                // Held: the car stops against it as against a wall.
                let j = (1.0 + params.restitution) * closing / side.resistance(contact, normal);
                side.take(contact, scale(normal, j));
                car.centre[0] -= normal[0] * depth;
                car.centre[1] -= normal[1] * depth;
                response.held += 1;
                hit.change = j / params.mass;
                hit.car_impulse = taken(&side);
                hit.impulse = hit.change * params.mass / TONNE;
                response.hits.push(hit);
                *now = side.onto(&mut car).moved(back);
                return;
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
            (prop.state, prop.unmade) = (PropState::Gone, true);
            strike.vanished = true;
            response.strikes.push(strike);
            hit.change = closing;
            hit.car_impulse = taken(&side);
            response.hits.push(hit);
            return;
        }
        self.loose.push((record, index));
        let mut body = Body::woken(prop);
        if let Some((first, fraction)) = came_loose {
            // What tore it loose, at its base; the car pays the same.
            let impulse = scale(first, fraction);
            side.take(contact, impulse);
            let arm = sub(add(prop.origin, [0.0, 0.0, WAKE_LIFT]), body.centre);
            apply_to_body(prop, &params, &mut body, arm, impulse);
        }
        prop.state = PropState::Loose(body);
        resolve_loose(prop, &params, contact, normal, car.mass, &mut side);
        on(prop);
        cover(low, high, prop);
        strike.car_delta_v = speed_before - dot(side.velocity, normal);
        response.strikes.push(strike);
        hit.change = length(moving(&prop.state));
        hit.car_impulse = taken(&side);
        hit.impulse = hit.change * params.mass / TONNE;
        response.hits.push(hit);
        *now = side.onto(&mut car).moved(back);
    }

    /// One step of every loose prop: gravity, the ground, damping, sleep,
    /// lifetime. `ground` is the highest drive surface at a point that is no
    /// more than `GROUND_REACH` above the height given.
    pub fn step(&mut self, dt: f32, ground: &mut dyn FnMut([f32; 2], f32) -> Option<f32>) {
        let (records, touches) = (&mut self.records, &mut self.touches);
        self.loose.retain(|&(record, index)| {
            let Some(Stand { props, low, high }) = records.get_mut(&record) else {
                return false;
            };
            let Some(prop) = props.get_mut(index) else {
                return false;
            };
            let (Some(params), PropState::Loose(mut body)) = (prop.params, prop.state) else {
                return false;
            };
            body.age += dt;
            body.quiet += dt;
            if params.lifetime > 0.0 && body.age >= params.lifetime {
                prop.state = PropState::Gone;
                return false;
            }
            if !body.asleep {
                let blow = settle(prop, &params, &mut body, dt, ground);
                note(touches, (record, index), Against::Ground, &params, blow);
            }
            if body.centre[2] < prop.rest_centre[2] - FALL_LIMIT {
                prop.state = PropState::Gone;
                return false;
            }
            prop.state = PropState::Loose(body);
            cover(low, high, prop);
            true
        });
    }

    /// After each [`Self::step`]: the loose props awake against the walls and
    /// against every other prop (`0x5B23B0`, `0x5AE930`). `walls` gives the
    /// faces over a box of the ground's plane.
    pub fn collide(&mut self, dt: f32, walls: &mut dyn FnMut([f32; 2], [f32; 2], &mut Vec<Face>)) {
        self.uncollided += dt;
        if self.uncollided < COLLIDE_EVERY {
            return;
        }
        self.uncollided = 0.0;
        // One knocked loose here moves from the next step on.
        for n in 0..self.loose.len() {
            let (record, index) = self.loose[n];
            let Some(mut prop) = self.prop(record, index).cloned() else {
                continue;
            };
            let (Some(params), PropState::Loose(mut body)) = (prop.params, prop.state) else {
                continue;
            };
            if body.asleep {
                continue;
            }
            if length(body.velocity) > STILL_SPEED
                || length(sub(body.centre, body.clear)) > STILL_STEP
            {
                let blow = meet_walls(&prop, &params, &mut body, &mut self.faces, walls);
                note(
                    &mut self.touches,
                    (record, index),
                    Against::Wall,
                    &params,
                    blow,
                );
            }
            self.meet_props((record, index), &mut prop, &params, &mut body);
            if let Some(stand) = self.records.get_mut(&record) {
                if let Some(slot) = stand.props.get_mut(index) {
                    slot.state = PropState::Loose(body);
                    cover(&mut stand.low, &mut stand.high, slot);
                }
            }
        }
    }

    /// One awake loose prop (`body`, a copy of its own) against the others:
    /// the awake ones after it in order, those lying, and those standing,
    /// which it knocks loose as a car would or stops against.
    fn meet_props(
        &mut self,
        me: (usize, usize),
        prop: &mut Prop,
        params: &PropParams,
        body: &mut Body,
    ) {
        for (&record, stand) in self.records.iter_mut() {
            if !stand.meets(body.centre, prop.radius) {
                continue;
            }
            let Stand { props, low, high } = stand;
            for (index, other) in props.iter_mut().enumerate() {
                let who = (record, index);
                let Some(theirs) = other.params.filter(|_| who != me) else {
                    continue;
                };
                match other.state {
                    PropState::Gone => continue,
                    PropState::Loose(b) if !b.asleep && who < me => continue,
                    _ => {}
                }
                let apart = sub(other.centre(), body.centre);
                if dot(apart, apart) > (prop.radius + other.radius).powi(2) {
                    continue;
                }
                prop.state = PropState::Loose(*body);
                let Some((normal, depth, contact)) = props_overlap(prop, other) else {
                    continue;
                };
                body.rests = true;
                let arm = sub(contact, body.centre);
                let closing = dot(body.at(arm), normal);
                // The pair's first by their order, whichever moves.
                let (first, second, whose) = if me < who {
                    (me, who, params)
                } else {
                    (who, me, &theirs)
                };
                let pair = Against::Prop(second.0, second.1);
                let touches = &mut self.touches;
                let mut heard = |blow| note(touches, first, pair, whose, blow);
                let mut it = match other.state {
                    PropState::Loose(it) => it,
                    _ => {
                        if closing <= 0.0 {
                            continue;
                        }
                        let mut loosened = None;
                        if theirs.anchor > 0.0 {
                            let e = params.restitution.max(theirs.restitution);
                            let k = resistance(prop, params, body, arm, normal);
                            let first = scale(normal, (1.0 + e) * closing / k);
                            let measure =
                                length(first).max(length(cross(sub(contact, other.origin), first)));
                            if measure < theirs.anchor {
                                heard(bounce(prop, params, body, contact, scale(normal, -1.0)));
                                body.centre = sub(body.centre, scale(normal, depth.min(EASE)));
                                continue;
                            }
                            heard(Some(Blow {
                                impulse: first,
                                slide: length(sub(body.at(arm), scale(normal, closing))),
                                point: contact,
                            }));
                            loosened = Some(scale(first, theirs.anchor / measure));
                        }
                        let mut strike = Strike {
                            record,
                            prop: index,
                            model_key: other.model_key,
                            closing_speed: closing,
                            car_delta_v: 0.0,
                            came_loose: loosened.is_some(),
                            vanished: false,
                        };
                        if self.loose.len() >= POOL {
                            (other.state, other.unmade) = (PropState::Gone, true);
                            strike.vanished = true;
                            self.knocked.push(strike);
                            continue;
                        }
                        self.loose.push(who);
                        self.knocked.push(strike);
                        let mut woken = Body::woken(other);
                        // No car's (`+0x160`).
                        woken.quiet = SLEEP_AFTER_CAR;
                        if let Some(impulse) = loosened {
                            apply_to_body(prop, params, body, arm, scale(impulse, -1.0));
                            let base = sub(add(other.origin, [0.0, 0.0, WAKE_LIFT]), woken.centre);
                            apply_to_body(other, &theirs, &mut woken, base, impulse);
                        }
                        woken
                    }
                };
                if it.asleep && closing < WAKE_SPEED {
                    // Lying on or against it, as on the ground.
                    heard(bounce(prop, params, body, contact, scale(normal, -1.0)));
                    body.centre = sub(body.centre, scale(normal, depth.min(EASE)));
                    continue;
                }
                let part = scale(normal, (0.5 * depth).min(EASE));
                heard(trade(
                    (prop, params, body),
                    (other, &theirs, &mut it),
                    contact,
                    normal,
                ));
                body.centre = sub(body.centre, part);
                it.centre = add(it.centre, part);
                (it.asleep, it.rests) = (false, true);
                other.state = PropState::Loose(it);
                cover(low, high, other);
            }
        }
    }

    /// The props that others knocked loose since the last call, into `out`,
    /// for what a strike fires and logs.
    pub fn take_knocked(&mut self, out: &mut Vec<Strike>) {
        out.append(&mut self.knocked);
    }

    /// What the loose props touched since the last call, for their sounds.
    pub fn touches(&mut self) -> std::vec::Drain<'_, Touch> {
        self.touches.drain(..)
    }

    /// Once a frame, `0x59E350`: the pool's room, with `humans` the human
    /// cars' places (`0x5F1160`), so the prop struck next has a body. How
    /// many were let go.
    pub fn make_room(&mut self, dt: f32, humans: &[[f32; 3]]) -> usize {
        self.looked += dt;
        let left = POOL - self.loose.len();
        if left >= ROOM_SHORT {
            if self.looked < ROOM_SWEEP_S {
                return 0;
            }
            self.looked %= ROOM_SWEEP_S;
            if left >= ROOM_LOW {
                return 0;
            }
        }
        let far = if left < ROOM_SHORT {
            ROOM_FAR_SHORT
        } else {
            ROOM_FAR
        };
        let (records, before) = (&mut self.records, self.loose.len());
        self.loose.retain(|&(record, index)| {
            let Some(prop) = records
                .get_mut(&record)
                .and_then(|stand| stand.props.get_mut(index))
            else {
                return false;
            };
            let PropState::Loose(body) = prop.state else {
                return false;
            };
            let away = humans
                .iter()
                .map(|&car| length(sub(car, body.centre)))
                .fold(f32::INFINITY, f32::min);
            let goes = body.asleep && (away > far || body.age > ROOM_OLD_S && away > ROOM_OLD_FAR);
            if goes {
                prop.state = PropState::Gone;
            }
            !goes
        });
        before - self.loose.len()
    }

    /// How many loose props are awake.
    #[cfg(test)]
    pub fn awake(&self) -> usize {
        let awake = |&&(record, index): &&(usize, usize)| {
            let prop = self.prop(record, index);
            matches!(prop.map(|prop| &prop.state), Some(PropState::Loose(body)) if !body.asleep)
        };
        self.loose.iter().filter(awake).count()
    }

    /// Every resident prop that is drawn, with its record and index.
    #[cfg(test)]
    fn drawn(&self) -> impl Iterator<Item = (usize, usize, &Prop)> {
        self.records.iter().flat_map(|(&record, stand)| {
            stand
                .props
                .iter()
                .enumerate()
                .filter(|(_, prop)| prop.state != PropState::Gone)
                .map(move |(index, prop)| (record, index, prop))
        })
    }
}

/// One step of a loose prop's motion against the ground: the first blow of
/// it.
fn settle(
    prop: &Prop,
    params: &PropParams,
    body: &mut Body,
    dt: f32,
    ground: &mut dyn FnMut([f32; 2], f32) -> Option<f32>,
) -> Option<Blow> {
    let mut blow = None;
    // Judged before the step's own fall, by what the last one left.
    let rests = std::mem::take(&mut body.rests) && length(body.velocity) < SLEEP_SPEED;
    if length(sub(body.centre, body.spot)) > SPOT || length(body.spin) >= SLEEP_SPIN {
        (body.spot, body.spot_s) = (body.centre, 0.0);
    } else {
        body.spot_s += dt;
    }
    if (rests && length(body.spin) < SLEEP_SPIN || body.spot_s >= SPOT_S)
        && body.quiet > SLEEP_AFTER_CAR
    {
        body.asleep = true;
        body.velocity = [0.0; 3];
        body.spin = [0.0; 3];
        return None;
    }
    body.velocity[2] -= GRAVITY * dt;
    let moves = (length(body.velocity) + length(body.spin) * prop.radius) * dt;
    let most = (moves + EASE).min(GROUND_REACH);
    body.centre = add(body.centre, scale(body.velocity, dt));
    body.rotation = integrate_rotation(body.rotation, body.spin, dt);

    let up = [0.0, 0.0, 1.0];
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
    // beside the ground's changes, and the query is the cost. It looks from
    // the ground of the last step too, which a long sign's corner may be
    // deep under, and for one just loose from its centre, for a post let
    // into the ground: from either's foot there would be none.
    let under = [body.centre[0], body.centre[1]];
    let from = body
        .floor
        .map_or(lowest, |floor| lowest.max(floor + FLOOR_STEP));
    let mut found = ground(under, from);
    if found.is_none() && body.age <= dt {
        found = ground(under, body.centre[2]);
    }
    // Kept over a crack between its polygons, until the prop is down there.
    let off = |floor: &f32| body.centre[2] < floor - GROUND_REACH;
    body.floor = match body.floor.filter(|floor| !off(floor)) {
        Some(floor) => Some(found.map_or(floor, |found| found.max(floor))),
        None => found,
    };
    let ground_height = found.or_else(|| {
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
        body.rests = true;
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
        blow.get_or_insert(Blow {
            impulse,
            slide: slide_speed,
            point,
        });
    }
    if deepest > 0.0 {
        body.centre[2] += most.min(deepest * GROUND_CORRECTION);
    }
    body.velocity = scale(body.velocity, (1.0 - LINEAR_DAMPING * dt).max(0.0));
    body.spin = scale(body.spin, (1.0 - ANGULAR_DAMPING * dt).max(0.0));
    blow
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

/// `0x5AF0E0`'s `k` for one body: its inverse mass and its angular term at
/// `arm` along `normal`.
fn resistance(
    prop: &Prop,
    params: &PropParams,
    body: &Body,
    arm: [f32; 3],
    normal: [f32; 3],
) -> f32 {
    let turned = prop.inverse_inertia(params, body.rotation, cross(arm, normal));
    1.0 / params.mass + dot(cross(turned, arm), normal)
}

/// The friction against `slide` that goes with an impulse of `j`: `mu j`, less
/// under 1 m/s of slide, and never more than stops it.
fn drag(slide: [f32; 3], friction: f32, j: f32, k: f32) -> [f32; 3] {
    let speed = length(slide);
    if speed <= 1.0e-4 {
        return [0.0; 3];
    }
    let taken = (friction * j * (speed / FULL_FRICTION_SLIDE).min(1.0)).min(speed / k);
    scale(slide, -taken / speed)
}

/// A loose prop off something that does not move: a wall, a prop held by its
/// anchor or one lying still. `normal` is towards the prop. The blow, if they
/// were closing.
fn bounce(
    prop: &Prop,
    params: &PropParams,
    body: &mut Body,
    contact: [f32; 3],
    normal: [f32; 3],
) -> Option<Blow> {
    let arm = sub(contact, body.centre);
    let velocity = body.at(arm);
    let along = dot(velocity, normal);
    if along >= 0.0 {
        return None;
    }
    let k = resistance(prop, params, body, arm, normal);
    let j = -(1.0 + params.restitution) * along / k;
    let slide = sub(velocity, scale(normal, along));
    let impulse = add(scale(normal, j), drag(slide, params.friction, j, k));
    apply_to_body(prop, params, body, arm, impulse);
    Some(Blow {
        impulse,
        slide: length(slide),
        point: contact,
    })
}

/// Two loose props until they stop closing (`0x5AF0E0`), `normal` from the
/// first to the second. The first blow, if they were.
fn trade(
    (a, a_params, a_body): (&Prop, &PropParams, &mut Body),
    (b, b_params, b_body): (&Prop, &PropParams, &mut Body),
    contact: [f32; 3],
    normal: [f32; 3],
) -> Option<Blow> {
    let mut blow = None;
    let restitution = a_params.restitution.max(b_params.restitution);
    let friction = a_params.friction.max(b_params.friction);
    for _ in 0..CONTACT_PASSES {
        let (a_arm, b_arm) = (sub(contact, a_body.centre), sub(contact, b_body.centre));
        let relative = sub(b_body.at(b_arm), a_body.at(a_arm));
        let along = dot(relative, normal);
        if along >= 0.0 {
            break;
        }
        let k = resistance(a, a_params, a_body, a_arm, normal)
            + resistance(b, b_params, b_body, b_arm, normal);
        let j = -(1.0 + restitution) * along / k;
        let slide = sub(relative, scale(normal, along));
        let impulse = add(scale(normal, j), drag(slide, friction, j, k));
        apply_to_body(b, b_params, b_body, b_arm, impulse);
        apply_to_body(a, a_params, a_body, a_arm, scale(impulse, -1.0));
        blow.get_or_insert(Blow {
            impulse,
            slide: length(slide),
            point: contact,
        });
    }
    blow
}

/// A loose prop off the walls about it: each upright face that a corner is
/// behind, seen from where the prop was last clear, or that its centre has
/// come through since. The centre never goes through one. The first blow.
fn meet_walls(
    prop: &Prop,
    params: &PropParams,
    body: &mut Body,
    faces: &mut Vec<Face>,
    walls: &mut dyn FnMut([f32; 2], [f32; 2], &mut Vec<Face>),
) -> Option<Blow> {
    let mut blow = None;
    let (reach, clear) = (prop.radius, body.clear);
    let low: [f32; 3] = std::array::from_fn(|k| clear[k].min(body.centre[k]) - reach);
    let high: [f32; 3] = std::array::from_fn(|k| clear[k].max(body.centre[k]) + reach);
    faces.clear();
    walls([low[0], low[1]], [high[0], high[1]], faces);
    faces.retain(|[a, b, c]| {
        a[2].max(b[2]).max(c[2]) >= low[2] && a[2].min(b[2]).min(c[2]) <= high[2]
    });
    let arms = prop
        .corners
        .map(|corner| rotate(body.rotation, sub(corner, prop.rest_centre)));
    let came = body.centre;
    let most = length(sub(came, clear)) + EASE;
    for face in faces.iter() {
        let Some(across) = upright(face) else {
            continue;
        };
        let side = if dot(sub(clear, face[0]), across) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let normal = scale(across, side);
        let off = |point: [f32; 3]| dot(sub(point, face[0]), normal);
        let centre = off(body.centre);
        if centre >= reach {
            continue;
        }
        let (mut met, mut count, mut deepest) = ([0.0f32; 3], 0.0f32, 0.0f32);
        if through(face, across, clear, body.centre) {
            (met, count, deepest) = (body.centre, 1.0, centre);
        }
        for arm in arms {
            let point = add(body.centre, arm);
            let depth = off(point);
            if depth < 0.0 && on_face(face, across, sub(point, scale(normal, depth))) {
                met = add(met, point);
                count += 1.0;
                deepest = deepest.min(depth);
            }
        }
        if count > 0.0 {
            blow = blow.or(bounce(prop, params, body, scale(met, 1.0 / count), normal));
            body.centre = add(body.centre, scale(normal, most.min(-deepest)));
        }
    }
    // Out of many at once no further than out of one.
    let eased = sub(body.centre, came);
    if length(eased) > most {
        body.centre = add(came, scale(eased, most / length(eased)));
    }
    // Off one wall may be through the next: back to where it was clear, its
    // way gone with the step's.
    if faces
        .iter()
        .any(|face| upright(face).is_some_and(|across| through(face, across, clear, body.centre)))
    {
        (body.centre, body.velocity, body.spin) = (clear, [0.0; 3], [0.0; 3]);
    }
    body.clear = body.centre;
    blow
}

/// The unit normal of a face that is a wall's.
fn upright(face: &Face) -> Option<[f32; 3]> {
    let [a, b, c] = *face;
    let across = cross(sub(b, a), sub(c, a));
    let area = length(across);
    (area > 1.0e-6 && across[2].abs() <= WALL_LEAN * area).then(|| scale(across, 1.0 / area))
}

/// Whether the way from `from` to `to` goes through the face.
fn through(face: &Face, across: [f32; 3], from: [f32; 3], to: [f32; 3]) -> bool {
    let (before, after) = (
        dot(sub(from, face[0]), across),
        dot(sub(to, face[0]), across),
    );
    before * after < 0.0
        && on_face(
            face,
            across,
            add(from, scale(sub(to, from), before / (before - after))),
        )
}

/// Whether `point` of the face's plane is on it, or [`WALL_EDGE`] past its
/// edge; `across` its unit normal by its corners' order.
fn on_face(face: &Face, across: [f32; 3], point: [f32; 3]) -> bool {
    (0..3).all(|k| {
        let edge = sub(face[(k + 1) % 3], face[k]);
        dot(cross(edge, sub(point, face[k])), across) >= -WALL_EDGE * length(edge)
    })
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
    box_overlap(car.centre, car_axes, car.half, corners, prop_axes)
}

/// [`car_overlap`] for two props where they are, from the first to the second.
fn props_overlap(first: &Prop, second: &Prop) -> Option<([f32; 3], f32, [f32; 3])> {
    let axes = |prop: &Prop| prop.rest_axes.map(|axis| rotate(prop.rotation(), axis));
    let corners = first.corners_now();
    let first_axes = axes(first);
    let mut centre = [0.0f32; 3];
    let half = first_axes.map(|axis| {
        let (low, high) = span(&corners, axis);
        centre = add(centre, scale(axis, 0.5 * (low + high)));
        0.5 * (high - low)
    });
    box_overlap(
        centre,
        first_axes,
        half,
        &second.corners_now(),
        &axes(second),
    )
}

fn span(corners: &[[f32; 3]; 8], axis: [f32; 3]) -> (f32, f32) {
    corners
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), corner| {
            let along = dot(*corner, axis);
            (low.min(along), high.max(along))
        })
}

/// The box at `centre` against another's corners and axes, by separating axes
/// over both boxes' own.
fn box_overlap(
    centre: [f32; 3],
    car_axes: [[f32; 3]; 3],
    half: [f32; 3],
    corners: &[[f32; 3]; 8],
    prop_axes: &[[f32; 3]; 3],
) -> Option<([f32; 3], f32, [f32; 3])> {
    let middle = corners
        .iter()
        .fold([0.0f32; 3], |sum, corner| add(sum, scale(*corner, 0.125)));
    let mut best = None::<([f32; 3], f32)>;
    for axis in car_axes.iter().chain(prop_axes.iter()) {
        if dot(*axis, *axis) < 0.5 {
            continue;
        }
        let car_middle = dot(centre, *axis);
        let car_extent = (0..3)
            .map(|index| half[index] * dot(car_axes[index], *axis).abs())
            .sum::<f32>();
        let (low, high) = span(corners, *axis);
        let overlap = (car_middle + car_extent).min(high) - (car_middle - car_extent).max(low);
        if overlap <= 0.0 {
            return None;
        }
        if best.is_none_or(|(_, depth)| overlap < depth) {
            let towards = dot(sub(middle, centre), *axis);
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
        let car_middle = dot(centre, *axis);
        let (low, high) = span(corners, *axis);
        let from = (car_middle - half[index]).max(low);
        let to = (car_middle + half[index]).min(high);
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
            torn_effect: 0,
            struck_effect: 0,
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

    /// A heap struck from its last to its first, put back while it still
    /// moves, lies to the bit where it lay without the snapshot.
    #[test]
    fn a_snapshot_keeps_the_order_struck() {
        let run = |put_back: bool| {
            let mut world = world();
            let places = (0..6)
                .map(|k| placed(BARREL, [10.0 - 0.75 * k as f32, 0.0], [0.35, 0.35], 1.2))
                .collect::<Vec<_>>();
            world.insert_record(1, &places);
            let mut body = car(25.0, 5.5);
            for step in 0..240 {
                drive(&mut world, &mut body, 1);
                world.collide(1.0 / 120.0, &mut |_, _, _| {});
                if step == 60 {
                    assert!(world.awake() >= 4, "{}", world.awake());
                    assert_eq!(world.loose[0], (1, 5));
                    if put_back {
                        let checkpoint = world.checkpoint();
                        for index in 0..6 {
                            let stand = world.records.get_mut(&1).unwrap();
                            stand.props[index].state = PropState::Standing;
                        }
                        world.restore(&checkpoint);
                    }
                }
            }
            (0..6)
                .map(|index| world.prop(1, index).unwrap().state)
                .collect::<Vec<_>>()
        };
        assert_eq!(run(true), run(false));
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
        if let Some(stand) = world.records.get_mut(&1) {
            stand.props[0].state = PropState::Gone;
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

    /// A loose prop put back while its record was away, kept by a second
    /// snapshot, and put back again with the record in: it is one of the
    /// loose and moves on, not left hanging where it was.
    #[test]
    fn a_loose_prop_survives_a_snapshot_of_its_absent_record() {
        let mut world = world();
        let sign = [placed(SIGN, [10.0, 0.0], [0.05, 0.3], 2.4)];
        world.insert_record(1, &sign);
        let mut body = car(20.0, 9.8);
        drive(&mut world, &mut body, 1);
        let struck = world.prop(1, 0).unwrap().state;
        assert!(matches!(struck, PropState::Loose(_)));
        let first = world.checkpoint();
        world.remove_record(1);
        world.restore(&first);
        assert_eq!(world.loose(), 0);
        let second = world.checkpoint();
        world.insert_record(1, &sign);
        world.restore(&second);
        assert_eq!(world.prop(1, 0).unwrap().state, struck);
        assert_eq!(world.loose(), 1);
        world.restore(&second);
        assert_eq!(world.loose(), 1);
        drive(&mut world, &mut car(0.0, -50.0), 1);
        assert_ne!(world.prop(1, 0).unwrap().state, struck);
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
        let response = world.strike_over(&ghost, 0.0, true);
        assert_eq!(response.ghost_overlaps, 1);
        assert!(response.hits.is_empty() && response.strikes.is_empty());
        assert_eq!(response.delta_velocity, [0.0, 0.0]);
        assert_eq!(world.prop(1, 0).unwrap().state, PropState::Loose(before));
        // Out of the ghost, the same overlap pushes the barrel out.
        let response = world.strike_over(&ghost, 0.0, false);
        assert_eq!(response.ghost_overlaps, 0);
        assert_ne!(world.prop(1, 0).unwrap().state, PropState::Loose(before));
        // A standing barrel is struck in the ghost too.
        let mut ghost = car(15.0, 9.7);
        ghost.centre[1] = 20.0;
        let response = world.strike_over(&ghost, 0.0, true);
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

    /// A sign whose post is let 1.2 m into the ground, its middle under it
    /// too, and ground that has a crack and a step up of 0.7 m in it: it
    /// comes out no faster than it is eased, and lies on the ground.
    #[test]
    fn a_post_deep_in_the_ground_is_held() {
        let ground = |at: [f32; 2], height: f32| {
            let top = match at[0] {
                x if x < 10.5 => 1.2,
                x if x < 10.8 => -20.0,
                x if x < 13.0 => 1.2,
                _ => 1.9,
            };
            (top <= height + GROUND_REACH).then_some(top)
        };
        for speed in [6.0, 20.0] {
            let mut world = barrels(&[[90.0, 0.0]]);
            world.insert_record(2, &[placed(2, [10.0, 0.0], [0.3, 0.05], 2.0)]);
            let mut body = car(speed, 9.75);
            body.centre[2] = 1.95;
            assert_eq!(world.strike(&body).strikes.len(), 1);
            let mut before = world.prop(2, 0).unwrap().bounds().0[2];
            for step in 0..960 {
                world.step(1.0 / 120.0, &mut |at, height| ground(at, height));
                let prop = world.prop(2, 0).unwrap();
                let now = prop.bounds().0[2];
                assert!((now - before).abs() < 0.5, "{step}: {before} {now}");
                before = now;
            }
            let prop = world.prop(2, 0).unwrap();
            let at = prop.bounds().0;
            let floor = if at[0] < 13.0 { 1.2 } else { 1.9 };
            assert!(at[0] > 10.8 && (at[2] - floor).abs() < 0.6, "{at:?}");
            assert!(matches!(prop.state, PropState::Loose(body) if body.asleep));
        }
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
        // Its record back, only the one no body was made of stands.
        world.insert_record(1, &row);
        assert_eq!(world.counts(), (33, 32));
        assert_eq!(world.loose(), 0);
        assert_eq!(world.prop(1, 32).unwrap().state, PropState::Standing);
        world.remove_record(1);
        assert!(world.prop(1, 0).is_none());
        assert!(world.is_empty());
    }

    /// `0x59E350`, `0x5AD420`: with fewer than ten slots left the props at
    /// rest over 300 m off go, and those over 120 m struck over 15 s ago,
    /// looked at every 128th frame; with fewer than four, every frame and
    /// over 20 m. One still moving never goes, and the next struck stays.
    #[test]
    fn the_pool_lets_the_far_and_the_old_go() {
        let struck = |count: usize| {
            let mut world = world();
            let row = (0..40)
                .map(|index| placed(BARREL, [10.0, index as f32 * 10.0], [0.35, 0.35], 1.2))
                .collect::<Vec<_>>();
            world.insert_record(1, &row);
            for index in 0..count {
                let mut body = car(20.0, 9.75);
                body.centre[1] = index as f32 * 10.0;
                world.strike(&body);
            }
            world
        };
        let lie = |world: &mut PropWorld, age: f32| {
            for prop in &mut world.records.get_mut(&1).unwrap().props {
                if let PropState::Loose(body) = &mut prop.state {
                    (body.asleep, body.age) = (true, age);
                }
            }
        };
        const FRAME: f32 = 1.0 / 60.0;
        let look = |world: &mut PropWorld, at: [f32; 3], frames: usize| {
            (0..frames)
                .map(|_| world.make_room(FRAME, &[at]))
                .sum::<usize>()
        };
        // Ten left: none goes, however far.
        let mut world = struck(22);
        lie(&mut world, 60.0);
        assert_eq!(look(&mut world, [5_000.0, 0.0, 0.0], 300), 0);
        // Nine left, just struck: only past 300 m, and only at the 128th
        // frame.
        let mut world = struck(23);
        assert_eq!(look(&mut world, [5_000.0, 0.0, 0.0], 129), 0, "moving");
        lie(&mut world, 1.0);
        assert_eq!(look(&mut world, [240.0, 110.0, 0.0], 129), 0);
        assert_eq!(look(&mut world, [5_000.0, 0.0, 0.0], 100), 0);
        assert_eq!(look(&mut world, [5_000.0, 0.0, 0.0], 29), 23);
        assert_eq!(world.loose(), 0);
        assert_eq!(world.prop(1, 0).unwrap().state, PropState::Gone);
        assert_eq!(world.prop(1, 23).unwrap().state, PropState::Standing);
        // Struck 16 s ago: past 120 m, from the nearest human car.
        let mut world = struck(23);
        lie(&mut world, 16.0);
        assert_eq!(look(&mut world, [10.0, -5.0, 0.0], 129), 11);
        let mut world = struck(23);
        lie(&mut world, 16.0);
        for _ in 0..129 {
            assert_eq!(
                world.make_room(FRAME, &[[10.0, 0.0, 0.0], [10.0, 200.0, 0.0]]),
                0
            );
        }
        // Three left: at once, past 20 m; the next struck has its body.
        let mut world = struck(29);
        lie(&mut world, 1.0);
        assert_eq!(look(&mut world, [12.0, 285.0, 0.0], 1), 27);
        let mut body = car(20.0, 9.75);
        body.centre[1] = 290.0;
        assert!(!world.strike(&body).strikes[0].vanished);
    }

    /// A strike fires its model's `+0x88` riding the prop, its `+0x84` with
    /// it when the anchor gave, nothing when the pool was full; a loose
    /// prop's seat rides its centre of gravity, a standing or gone one has
    /// none, and its splash is heard once.
    #[test]
    fn a_struck_props_effects_ride_it() {
        let mut water = model(
            "ZCS_WaterBarrel",
            1,
            0.1,
            [0.0282, 0.0282, 0.022],
            0.72,
            0.1,
            0.0,
        );
        (water.torn_effect, water.struck_effect) = (0x95C9_F5FA, 0x95C9_F5FB);
        let mut glass = model(
            "ZCS_XO_GreenHDoor_00",
            2,
            0.2,
            [0.98, 0.54, 0.45],
            0.0,
            0.0,
            0.1,
        );
        glass.struck_effect = 0xE843_48EA;
        let mut world = PropWorld::new(&[water, glass]);
        world.insert_record(
            1,
            &[
                placed(1, [10.0, 0.0], [0.35, 0.35], 1.2),
                placed(2, [10.0, 10.0], [0.35, 0.35], 1.2),
            ],
        );
        assert!(world.prop(1, 0).unwrap().seat().is_none());
        assert!(!world.take_splash(1, 0));
        let strike = world.strike(&car(20.0, 9.75)).strikes[0];
        assert!(strike.came_loose);
        assert_eq!(
            world.effects(&strike).collect::<Vec<_>>(),
            [(0x95C9_F5FB, true), (0x95C9_F5FA, false)]
        );
        let full = Strike {
            vanished: true,
            ..strike
        };
        assert_eq!(world.effects(&full).count(), 0);
        let seat = world.prop(1, 0).unwrap().seat().unwrap();
        assert_eq!(seat.stood[3], [10.0, 0.0, 0.0, 1.0]);
        assert!((seat.now[3][2] - 0.77).abs() < 0.02, "{seat:?}");
        assert!(seat.velocity[0] > 5.0);
        assert!(world.take_splash(1, 0));
        assert!(!world.take_splash(1, 0));
        let mut body = car(20.0, 9.75);
        body.centre[1] = 10.0;
        let strike = world.strike(&body).strikes[0];
        assert_eq!(
            world.effects(&strike).collect::<Vec<_>>(),
            [(0xE843_48EA, true)]
        );
        // Its 0.1 s over, its body and its emitters go.
        for _ in 0..13 {
            world.step(1.0 / 120.0, &mut flat);
        }
        assert!(world.prop(1, 1).unwrap().seat().is_none());
    }

    /// An upright wall across x at `at`, `height` high, as two triangles.
    fn wall(at: f32, height: f32) -> [Face; 2] {
        let corner = |y: f32, z: f32| [at, y, z];
        [
            [corner(-6.0, 0.0), corner(6.0, 0.0), corner(6.0, height)],
            [corner(-6.0, 0.0), corner(6.0, height), corner(-6.0, height)],
        ]
    }

    fn barrels(places: &[[f32; 2]]) -> PropWorld {
        let barrel = model(
            "ZCS_Barrel_A",
            1,
            0.1,
            [0.0282, 0.0282, 0.022],
            0.72,
            0.0,
            0.0,
        );
        let sign = model("ZCS_Sign", 2, 0.005, [0.01, 0.01, 0.01], 1.0, 0.2, 0.0);
        let mut world = PropWorld::new(&[barrel, sign]);
        let cooked: Vec<_> = places
            .iter()
            .map(|&at| placed(1, at, [0.35, 0.35], 1.2))
            .collect();
        world.insert_record(1, &cooked);
        world
    }

    fn centre_of(world: &PropWorld, index: usize) -> [f32; 3] {
        world.prop(1, index).unwrap().bounds().0
    }

    /// A barrel struck into a wall stays on its side of it and comes back a
    /// little, at 120 steps a second and at one long one; with no walls it is
    /// far past where the wall stood.
    #[test]
    fn a_barrel_meets_a_wall() {
        for (dt, walled) in [
            (1.0 / 120.0, true),
            (1.0 / 20.0, true),
            (1.0 / 120.0, false),
        ] {
            let faces = wall(16.0, 3.0);
            let mut world = barrels(&[[12.0, 0.1]]);
            world.strike(&car(30.0, 11.75));
            let mut most = 0.0f32;
            for _ in 0..(6.0 / dt) as usize {
                world.step(dt, &mut flat);
                if walled {
                    world.collide(dt, &mut |_, _, out| out.extend(faces));
                }
                most = most.max(centre_of(&world, 0)[0]);
            }
            let lies = centre_of(&world, 0);
            if walled {
                assert!(most < 15.95 && lies[0] < most, "{dt} {most} {lies:?}");
                assert!((0.2..1.0).contains(&lies[2]), "{lies:?}");
            } else {
                assert!(lies[0] > 18.0, "{lies:?}");
            }
        }
    }

    /// Beside a wall's end a barrel goes on, and a ground's face is not a
    /// wall.
    #[test]
    fn a_barrel_misses_what_is_not_in_its_way() {
        let floor = [[-50.0, -50.0, 0.4], [50.0, -50.0, 0.4], [0.0, 90.0, 0.4]];
        let mut beside = wall(16.0, 3.0).to_vec();
        beside
            .iter_mut()
            .flatten()
            .for_each(|corner| corner[1] += 8.0);
        beside.push(floor);
        let mut world = barrels(&[[12.0, 0.0]]);
        world.strike(&car(30.0, 11.75));
        for _ in 0..720 {
            world.step(1.0 / 120.0, &mut flat);
            world.collide(1.0 / 120.0, &mut |_, _, out| out.extend_from_slice(&beside));
        }
        assert!(centre_of(&world, 0)[0] > 18.0);
    }

    /// A barrel knocks the next one loose and slows for it, the strike told
    /// for its effects and its log; the pair's momentum is what the first
    /// had. A sign's anchor holds against one barely moving.
    #[test]
    fn a_barrel_knocks_the_next() {
        let mut world = barrels(&[[12.0, 0.0], [13.2, 0.1]]);
        world.strike(&car(20.0, 11.75));
        let speed = |world: &PropWorld, index: usize| {
            world.prop(1, index).unwrap().seat().map(|s| s.velocity[0])
        };
        let (mut knocked, mut before) = (Vec::new(), 0.0);
        for _ in 0..120 {
            world.step(1.0 / 120.0, &mut |_, _| None);
            before = speed(&world, 0).unwrap();
            world.collide(1.0 / 120.0, &mut |_, _, _| {});
            world.take_knocked(&mut knocked);
            if !knocked.is_empty() {
                break;
            }
        }
        assert_eq!((knocked[0].record, knocked[0].prop), (1, 1));
        assert!(!knocked[0].vanished && knocked[0].closing_speed > 5.0);
        let (first, second) = (speed(&world, 0).unwrap(), speed(&world, 1).unwrap());
        assert!(
            second > 0.4 * before && first < 0.6 * before,
            "{before} {first} {second}"
        );
        assert!((first + second - before).abs() < 0.01 * before);
        assert_eq!(world.loose(), 2);
        // The sign, 0.2 t m/s of anchor, against 0.1 t at a metre a second.
        let mut world = barrels(&[[12.0, 0.0]]);
        world.insert_record(2, &[placed(2, [12.9, 0.0], [0.3, 0.3], 2.0)]);
        world.strike(&car(1.0, 11.75));
        for _ in 0..240 {
            world.step(1.0 / 120.0, &mut flat);
            world.collide(1.0 / 120.0, &mut |_, _, _| {});
        }
        assert_eq!(world.prop(2, 0).unwrap().state, PropState::Standing);
        assert!(centre_of(&world, 0)[0] < 12.6, "{:?}", centre_of(&world, 0));
    }

    /// Two dozen barrels driven into a wall lie still in ten seconds, none
    /// through it, and then cost nothing. Prints what they cost a step while
    /// they tumble.
    #[test]
    fn a_heap_of_barrels_comes_to_rest() {
        let places: Vec<_> = (0..24)
            .map(|k| [12.0 + (k / 6) as f32 * 0.9, (k % 6) as f32 * 0.8 - 2.0])
            .collect();
        let faces = wall(20.0, 3.0);
        let mut world = barrels(&places);
        let mut body = car(25.0, 11.5);
        let mut knocked = Vec::with_capacity(64);
        let (mut stepping, mut meeting) = (0.0f64, 0.0f64);
        for frame in 0..1200 {
            if frame < 30 {
                body.centre[0] += body.velocity[0] / 120.0;
                let response = world.strike(&body);
                body.velocity[0] += response.delta_velocity[0];
                body.velocity[1] += response.delta_velocity[1];
            }
            let started = std::time::Instant::now();
            world.step(1.0 / 120.0, &mut flat);
            let stepped = started.elapsed();
            world.collide(1.0 / 120.0, &mut |_, _, out| out.extend(faces));
            let met = started.elapsed() - stepped;
            if frame < 240 {
                stepping += stepped.as_secs_f64();
                meeting += met.as_secs_f64();
            }
            world.take_knocked(&mut knocked);
        }
        let mut still = 0;
        for index in 0..places.len() {
            let prop = world.prop(1, index).unwrap();
            assert!(prop.bounds().0[0] < 19.95, "{index} {:?}", prop.bounds());
            still += usize::from(match prop.state {
                PropState::Loose(body) => body.asleep,
                _ => true,
            });
        }
        println!(
            "{} loose, {} knocked by others, {still} still; a step {:.1} us and meeting {:.1} us over the first two seconds",
            world.loose(),
            knocked.len(),
            stepping * 1e6 / 240.0,
            meeting * 1e6 / 240.0
        );
        assert!(!knocked.is_empty());
        assert_eq!(still, places.len());
    }

    /// A struck prop goes with its record and is not there when that comes
    /// back, the rest stand; a snapshot puts it back where it was then. A
    /// race's restart stands them all, those of the records away too.
    #[test]
    fn a_struck_prop_stays_gone_until_the_world_is_made_again() {
        let row = [0.0, 30.0].map(|y| placed(BARREL, [10.0, y], [0.35, 0.35], 1.2));
        let mut world = world();
        world.insert_record(1, &row);
        world.strike(&car(20.0, 9.75));
        for _ in 0..30 {
            world.step(1.0 / 120.0, &mut flat);
        }
        let states = |world: &PropWorld| [0, 1].map(|k| world.prop(1, k).unwrap().state);
        let raced = world.checkpoint();
        let then = states(&world);
        assert!(matches!(then, [PropState::Loose(_), PropState::Standing]));
        world.remove_record(1);
        world.insert_record(1, &row);
        assert_eq!(states(&world), [PropState::Gone, PropState::Standing]);
        assert_eq!(world.loose(), 0);
        let away = world.checkpoint();
        world.stand();
        assert_eq!(states(&world), [PropState::Standing; 2]);
        // Its record away when the world is made again, and when a snapshot
        // is put back.
        world.restore(&away);
        world.remove_record(1);
        assert_eq!(world.checkpoint(), away);
        world.stand();
        world.insert_record(1, &row);
        assert_eq!(states(&world), [PropState::Standing; 2]);
        world.remove_record(1);
        world.restore(&raced);
        assert_eq!(world.loose(), 0);
        world.insert_record(1, &row);
        assert_eq!((states(&world), world.loose()), (then, 1));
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
