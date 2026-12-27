//! When the Jump Camera starts (item 56, research note N9 steps 2 and 3,
//! `n9_trigger_spec.json`; `0x604740`, `0x5EC3D0`, `0x5F1EE0`, `0x576790`,
//! `0x77ECC0` through `0x77ED31`).
//!
//! - **The severity curves** (step 2): four two-point curves of the option's
//!   byte factor (`jump_options::factor`, 127 for On): the clearance the
//!   predicted jump must exceed (2 to 0.5), the air time (1.5 to 0.3), the
//!   speed (40 to 20) and the prediction horizon (3 to 0.6 seconds).
//!   `0x576790` clamps to the end values and otherwise interpolates in the
//!   x87's wide registers; only the horizon is stored as a float before
//!   its use.
//! - **The predictor** (step 3, `0x5EC3D0`): not a test of the car's height
//!   but a ballistic walk over the terrain. From the mean of the four wheels'
//!   lowest points it takes `trunc(speed / 3 * horizon)` samples over the
//!   horizon; the clearance of each against the terrain's height gives the
//!   mean and maximum clearance and the air time. On the ground the walk
//!   follows the surface (the velocity is projected onto the terrain's plane
//!   and kept at the speed, with the rolling drag in the acceleration); in the
//!   air it falls at 9.8. A count below one leaves the outputs as the caller
//!   seeded them. Every `F` is a 32-bit store, every other value wide.
//! - **The recorded route** (`0x5F1EE0`): the start wants a segment of the
//!   route's elements from the nearest one that spans 75 along the route and
//!   holds at least five, and none of the three disabling flags set.
//! - **The start** (`0x604740`, `0x604A30` through `0x604D13`): every eighth
//!   frame, in the right mode, off the ground, over the speed, clearance and
//!   air time of the curves, with a recorded route, and then the late gates
//!   (no drift, `0x89E7D9` or `0x890104`; five seconds since the last
//!   start, main state 4, not two players, the option on, no other player
//!   busy).
//!
//! The terrain is the settled collision lookup (`0x5E7E70`): a provider that
//! answers a wide height and a normal. The route is R4's locator
//! (`0x4198C0`): the elements' distances along it.

/// The constants the code reads (`.rdata`/`.data`, `SPEED2.EXE`): the route
/// distance a start needs, the speed divisor of the sample count, the drag
/// scale, gravity, the interpolation's epsilon and the stamp tick scale.
pub const ROUTE_SPAN: f64 = 75.0;
pub const SAMPLE_DIVISOR: f64 = 3.0;
pub const DRAG_SCALE: f32 = 0.300_000_011_920_928_96;
pub const GRAVITY: f32 = 9.800_000_190_734_863;
pub const EPSILON: f32 = 9.999_999_974_752_427e-7;
pub const STAMP_SCALE: f32 = 0.000_250_000_011_874_362_8;
/// The five seconds between two starts, in the stamp's seconds.
pub const COOLDOWN_SECONDS: f64 = 5.0;
/// The route elements a start needs at least.
pub const MIN_ELEMENTS: usize = 5;

/// The curves (`0x802404`, `0x802414`, `0x802424`, `0x802434`): two points
/// each, (factor, value).
pub const CLEARANCE: [(f32, f32); 2] = [(0.0, 2.0), (255.0, 0.5)];
pub const AIRTIME: [(f32, f32); 2] = [(0.0, 1.5), (255.0, 0.300_000_011_920_928_96)];
pub const SPEED: [(f32, f32); 2] = [(0.0, 40.0), (255.0, 20.0)];
pub const HORIZON: [(f32, f32); 2] = [(0.0, 3.0), (255.0, 0.600_000_023_841_857_9)];

/// The byte tables of the modes (`0x8020E0`, `0x8020E8`), by player mode: a
/// start cancels modes 1 and 2 first, and is refused while another player is
/// in 3 to 7.
pub const CANCEL_CURRENT: [bool; 8] = [false, true, true, false, false, false, false, false];
pub const BLOCKS_OTHER_PLAYER: [bool; 8] = [false, false, false, true, true, true, true, true];

/// A 32-bit store.
fn f(x: f64) -> f32 {
    x as f32
}

/// `0x576790`: the curve at x, wide. Clamps at the ends; between, the
/// interpolation, or the midpoint when the segment is narrower than the
/// epsilon.
pub fn curve(points: &[(f32, f32); 2], x: f32) -> f64 {
    let (x0, y0) = (f64::from(points[0].0), f64::from(points[0].1));
    let (x1, y1) = (f64::from(points[1].0), f64::from(points[1].1));
    let x = f64::from(x);
    if x <= x0 {
        return y0;
    }
    if x >= x1 {
        return y1;
    }
    let dx = x1 - x0;
    let dy = y1 - y0;
    if dx.abs() > f64::from(EPSILON) {
        y0 + ((x - x0) / dx) * dy
    } else {
        y0 + 0.5 * dy
    }
}

/// The four thresholds an option gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thresholds {
    pub factor: u8,
    pub speed: f64,
    pub clearance: f64,
    pub airtime: f64,
    /// Stored as a float (`0x604B13`).
    pub horizon: f64,
}

/// `0x604A30` through `0x604B13`.
pub fn thresholds(option: f32) -> Thresholds {
    let factor = crate::jump_options::factor(option);
    let x = f32::from(factor);
    Thresholds {
        factor,
        speed: curve(&SPEED, x),
        clearance: curve(&CLEARANCE, x),
        airtime: curve(&AIRTIME, x),
        horizon: f64::from(f(curve(&HORIZON, x))),
    }
}

type V3 = [f32; 3];

/// `0x441000`: a point through a 16-float matrix, the native sum order.
pub fn affine(m: &[f32; 16], p: V3) -> V3 {
    let w = |i: usize| f64::from(m[i]);
    let q = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
    [
        f(((w(8) * q[2] + w(4) * q[1]) + w(0) * q[0]) + w(12)),
        f(((w(9) * q[2] + w(1) * q[0]) + w(5) * q[1]) + w(13)),
        f(((w(10) * q[2] + w(2) * q[0]) + w(6) * q[1]) + w(14)),
    ]
}

pub fn madd(a: V3, b: V3, k: f64) -> V3 {
    [
        f(f64::from(a[0]) + f64::from(b[0]) * k),
        f(f64::from(a[1]) + f64::from(b[1]) * k),
        f(f64::from(a[2]) + f64::from(b[2]) * k),
    ]
}

pub fn cross(a: V3, b: V3) -> V3 {
    let (a, b) = (a.map(f64::from), b.map(f64::from));
    [
        f(a[1] * b[2] - a[2] * b[1]),
        f(a[2] * b[0] - a[0] * b[2]),
        f(a[0] * b[1] - a[1] * b[0]),
    ]
}

/// `0x43CF90`: the vector kept at a speed; a zero vector maps to
/// `(speed, 0, 0)`.
pub fn norm_to(a: V3, speed: f32) -> V3 {
    let a = a.map(f64::from);
    let length = ((a[0] * a[0] + a[1] * a[1]) + a[2] * a[2]).sqrt();
    if length == 0.0 {
        return [speed, 0.0, 0.0];
    }
    a.map(|x| f(x * f64::from(speed) / length))
}

/// The mean of the four wheels' lowest points (`0x5EC3D0`'s origin): each a
/// wheel matrix applied to `(0, 0, -radius)` and then the car's, summed with
/// a quarter each, every step stored.
pub fn support_origin(wheels: &[[f32; 16]], radii: &[f32], car: &[f32; 16]) -> V3 {
    let mut origin = [0.0f32; 3];
    for (matrix, &radius) in wheels.iter().zip(radii) {
        let p = affine(car, affine(matrix, [0.0, 0.0, -radius]));
        origin = madd(origin, p, 0.25);
    }
    origin
}

/// The settled terrain lookup (`0x5E7E70`): the wide height under a point and
/// the surface's normal.
pub trait Terrain {
    fn at(&self, p: V3) -> (f64, V3);
}

/// The car geometry the drag reads: `+264` and `+268` (rolling terms) and
/// `+110` (mass).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub rolling_a: f32,
    pub rolling_b: f32,
    pub mass: f32,
}

/// One sample of the walk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub index: usize,
    pub time: f32,
    pub dt: f32,
    pub position: V3,
    pub terrain_height: f64,
    pub clearance: f32,
    pub action: Action,
    pub velocity_after: Option<V3>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Air,
    Contact,
    StopFirstLanding,
}

/// The predictor's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Prediction {
    /// `trunc(speed / 3 * horizon)`.
    pub count: i64,
    pub average: f64,
    pub maximum: f32,
    pub airtime: f32,
    pub samples: Vec<Sample>,
    /// A count below one: the outputs are the caller's seeds.
    pub early: bool,
    pub step: f32,
    pub initial_clearance: f32,
    pub deceleration: f32,
}

/// `0x5EC3D0`. `seed` are the maximum and air time the caller passed, which a
/// count below one leaves.
pub fn predict(
    speed: f32,
    horizon: f32,
    origin: V3,
    velocity: V3,
    geometry: Geometry,
    terrain: &dyn Terrain,
    stop_at_first_landing: bool,
    seed: (f32, f32),
) -> Prediction {
    let mut samples = Vec::new();
    let walked = walk(
        speed,
        horizon,
        origin,
        velocity,
        geometry,
        terrain,
        stop_at_first_landing,
        seed,
        &mut |sample| samples.push(sample),
    );
    Prediction { samples, ..walked }
}

/// [`predict`] with each sample handed to `each` and none kept: no heap.
#[allow(clippy::too_many_arguments)]
pub fn walk(
    speed: f32,
    horizon: f32,
    origin: V3,
    velocity: V3,
    geometry: Geometry,
    terrain: &dyn Terrain,
    stop_at_first_landing: bool,
    seed: (f32, f32),
    each: &mut dyn FnMut(Sample),
) -> Prediction {
    let count = ((f64::from(speed) / SAMPLE_DIVISOR) * f64::from(horizon)) as i64;
    if count < 1 {
        return Prediction {
            count,
            average: 0.0,
            maximum: seed.0,
            airtime: seed.1,
            samples: Vec::new(),
            early: true,
            step: 0.0,
            initial_clearance: 0.0,
            deceleration: 0.0,
        };
    }
    let mut p = origin;
    let mut v = velocity;
    let (height, _) = terrain.at(p);
    let clear = f((f64::from(p[2]) - height).max(0.0));
    let mut total = clear;
    let mut maximum = clear;
    let step = f(f64::from(horizon) / count as f64);
    let mut air = if clear > 0.0 { step } else { 0.0 };
    let mut last = if clear > 0.0 { -step } else { 0.0 };
    let decel = f(
        ((f64::from(geometry.rolling_a) + f64::from(geometry.rolling_b))
            * f64::from(DRAG_SCALE)
            * f64::from(speed))
            / f64::from(geometry.mass),
    );
    let gravity = f64::from(GRAVITY);
    let mut a = [
        0.0f32,
        0.0,
        f(-(gravity + if clear <= 0.0 { f64::from(decel) } else { 0.0 })),
    ];
    let mut i = 1i64;
    while i < count {
        let t = i as f64 * f64::from(step);
        let dt_wide = t - f64::from(last);
        let dt = f(dt_wide);
        let halfway = madd(v, a, f(dt_wide * 0.5).into());
        let q = madd(p, halfway, f64::from(dt));
        let (height, normal) = terrain.at(q);
        let c_wide = f64::from(q[2]) - height;
        let c = f(c_wide);
        let mut row = Sample {
            index: i as usize,
            time: f(t),
            dt,
            position: q,
            terrain_height: height,
            clearance: c,
            action: Action::Air,
            velocity_after: None,
        };
        if c_wide > 0.0 {
            total = f(f64::from(total) + f64::from(c));
            maximum = maximum.max(c);
            air = air.max(dt);
            a[2] = f(-gravity);
        } else {
            if stop_at_first_landing && air > 0.0 {
                air = dt;
                row.action = Action::StopFirstLanding;
                each(row);
                break;
            }
            p = [q[0], q[1], f(height)];
            a[2] = f(-(gravity + f64::from(decel)));
            v = norm_to(cross(cross(normal, v), normal), speed);
            last = f(t);
            row.action = Action::Contact;
            row.velocity_after = Some(v);
        }
        each(row);
        i += 1;
    }
    Prediction {
        count,
        average: f64::from(total) / i as f64,
        maximum,
        airtime: air,
        samples: Vec::new(),
        early: false,
        step,
        initial_clearance: clear,
        deceleration: decel,
    }
}

/// `0x5F1EE0`'s scan: from the nearest element, the first whose distance is
/// at least 75 past it; the segment is taken when it holds five elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub ok: bool,
    pub start: i64,
    pub end: i64,
}

/// `blocked`: `89CF69` or `8669F4`/`866A14` forbids it. A start outside the
/// elements fails.
pub fn recorded_segment(distances: &[f32], start: i64, blocked: bool) -> Recorded {
    let none = Recorded {
        ok: false,
        start: -1,
        end: -1,
    };
    if blocked || start < 0 || start as usize >= distances.len() {
        return none;
    }
    let from = start as usize;
    for end in from..distances.len() {
        if f64::from(distances[end]) - f64::from(distances[from]) >= ROUTE_SPAN {
            return if end - from + 1 >= MIN_ELEMENTS {
                Recorded {
                    ok: true,
                    start,
                    end: end as i64,
                }
            } else {
                none
            };
        }
    }
    none
}

/// What the start reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StartInputs {
    pub option: f32,
    pub speed: f32,
    /// The predicted maximum clearance and air time.
    pub height: f32,
    pub time: f32,
    pub frame: i32,
    pub mode: u8,
    pub contacts: u32,
    pub disabled: bool,
    pub route: bool,
    pub main_state: u32,
    pub player_count: u32,
    /// `0x89E7D9` or `0x890104`, a drift race or the drift test run (N9's
    /// packets named them `replay` and `debug`).
    pub drift: bool,
    /// The last start's stamp, and now (`86518C`).
    pub stamp: u32,
    pub now: u32,
    pub other_busy: bool,
}

impl Default for StartInputs {
    fn default() -> Self {
        Self {
            option: 127.0,
            speed: 31.0,
            height: 2.0,
            time: 1.0,
            frame: 5,
            mode: 0,
            contacts: 0,
            disabled: false,
            route: true,
            main_state: 4,
            player_count: 1,
            drift: false,
            stamp: 0,
            now: 100_000,
            other_busy: false,
        }
    }
}

/// The start's decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    pub factor: u8,
    /// The early gates hold: the indices are cleared whether or not the
    /// late ones then refuse.
    pub candidate: bool,
    pub start: bool,
    /// Mode 6 and the camera request 15.
    pub mode_after: u8,
    pub camera_request: Option<u32>,
}

/// `0x604740`'s ordinary start.
pub fn start_gate(i: &StartInputs) -> Start {
    let t = thresholds(i.option);
    let candidate = (i.frame.wrapping_add(3)) % 8 == 0
        && i.mode != 6
        && i.mode != 7
        && i.contacts == 0
        && !i.disabled
        && f64::from(i.speed) > t.speed
        && f64::from(i.height) > t.clearance
        && f64::from(i.time) > t.airtime
        && i.route;
    let cooled = i.stamp == 0
        || i.stamp == 0x7FFF_FFFF
        || f64::from(i.now.wrapping_sub(i.stamp) as i32) * f64::from(STAMP_SCALE)
            >= COOLDOWN_SECONDS;
    let late = !i.drift
        && cooled
        && i.main_state == 4
        && i.player_count != 2
        && i.option != 0.0
        && !i.other_busy;
    let start = candidate && late;
    Start {
        factor: t.factor,
        candidate,
        start,
        mode_after: if start { 6 } else { i.mode },
        camera_request: start.then_some(15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The packet's terrain providers.
    struct Plane {
        z: f64,
        sx: f64,
        sy: f64,
    }

    struct Step {
        at_x: f64,
        high: f64,
        low: f64,
    }

    impl Terrain for Plane {
        fn at(&self, p: V3) -> (f64, V3) {
            let h = self.z + self.sx * f64::from(p[0]) + self.sy * f64::from(p[1]);
            let length = ((self.sx * self.sx + self.sy * self.sy) + 1.0).sqrt();
            (
                h,
                [f(-self.sx / length), f(-self.sy / length), f(1.0 / length)],
            )
        }
    }

    impl Terrain for Step {
        fn at(&self, p: V3) -> (f64, V3) {
            let h = if f64::from(p[0]) < self.at_x {
                self.high
            } else {
                self.low
            };
            (h, [0.0, 0.0, 1.0])
        }
    }

    /// A drift (`0x89E7D9`, `0x890104`) starts nothing; the same inputs
    /// otherwise do.
    #[test]
    fn a_drift_has_no_start() {
        assert!(start_gate(&StartInputs::default()).start);
        let drift = start_gate(&StartInputs {
            drift: true,
            ..StartInputs::default()
        });
        assert!(drift.candidate && !drift.start);
    }
}
