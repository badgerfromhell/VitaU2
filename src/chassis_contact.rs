//! The original's car-against-track contact (research note O1c, the final
//! build order in `tools/research-open/OPEN.md`): the car's hull or bounds box
//! against the collision polygons' prisms through the closest-simplex
//! solver (`chassis_simplex`), with the original's candidate gates, pair
//! cache, contact band, event timing, overlap displacement, material
//! response, impulse caps and frame schedule.
//!
//! What is the original's is cited at each rule. What is the port's:
//! - the polygons come from the cooked records' triangles, a quad's two
//!   halves reunited by their shared edge (the cook splits `0, 1, 2` and
//!   `0, 2, 3`); the drawn world's walls, which the original does not have,
//!   are taken as two-sided triangles;
//! - the body is the port's Euler state (heading, pitch, roll and their
//!   rates, the origin's height and vertical speed, the centre's planar
//!   velocity), bridged to and from the original's position, rotation,
//!   momentum and angular momentum each step;
//! - the solver runs once a 1/120 s physics step after the vehicle's step,
//!   the step being the interval the original's frame is; after an event
//!   the car is carried forward from the event's pose by the remaining time
//!   with its new velocity, where the original re-runs the vehicle's own
//!   physics for it (`0x6012B0`), (I);
//! - a step's iteration guard, and the live track-body pool's size.

use crate::car_hull::{transform, BodyShape, BoxShape, Mat, RigidBody, IDENTITY};
use crate::chassis_simplex::{
    self, cross, difference, dot, normalize, same_point, witness, Shape, Side, TrackShape,
    WitnessPath, WitnessState, TRACK_THICKNESS, XZY, ZYX,
};
use crate::region_geometry::{PhysicsTri, Triangles};

type P = [f32; 3];

fn d(x: f32) -> f64 {
    f64::from(x)
}

// Constants read out of the executable (`o1_chassis_spec.json` has each
// one's file offset).

/// `0x784358`: the restitution default, the broadphase pad and the lowest
/// wall normal height.
pub const RESTITUTION: f32 = 0.1;
/// `0x78758C`: the friction default.
pub const FRICTION: f32 = 0.3;
/// `0x7844D8`: the normal height from which a polygon is ground.
pub const GROUND_NORMAL_Z: f32 = 0.7;
/// `0x7A188C`: the wall's restitution multiplier.
pub const WALL_RESTITUTION_SCALE: f32 = 0.5;
/// `0x7A1890`: the wall's friction multiplier.
pub const WALL_FRICTION_SCALE: f32 = 0.3;
/// `0x7A1898`: the friction's slope on the wheels off the ground.
pub const MISSING_CONTACT_SLOPE: f32 = 0.17;
/// `0x7A1894`: the slope on the previous count, 0.
pub const PREVIOUS_CONTACT_SLOPE: f32 = 0.0;
/// `0x7FBF24`: the least normal impulse, over the larger inverse mass.
pub const MINIMUM_IMPULSE: f32 = 0.3;
/// `0x7FBF30`: the tangent speed under which the friction ramps down.
pub const FRICTION_RAMP_SPEED: f32 = 1.0;
/// `0x7845A0`: the tangent speed at or under which there is no friction.
pub const FRICTION_SPEED_FLOOR: f32 = 1.0e-5;
/// `0x7A1AE0`: the linear impulse cap, tonne metres a second.
pub const LINEAR_IMPULSE_CAP: f32 = 1000.0;
/// `0x7A1AE4`: the angular impulse cap.
pub const ANGULAR_IMPULSE_CAP: f32 = 10.0;
/// `0x7A24FC`: the acknowledgement that aborts a response.
pub const ACK_SENTINEL: f32 = -57575.0;
/// `0x7A1928`: the gap at or under which a pair is in the contact band.
pub const CONTACT_BAND: f32 = 0.001;
/// `0x7A192C`: the gap at or under which a pair touches.
pub const TOUCH_BAND: f32 = 1.0e-5;
/// `0x787594`: the interval under which a prediction copies the current
/// state, and the closest-point separation under which the normal falls
/// back to the bodies' positions.
pub const TINY: f32 = 1.0e-6;
/// `0x7A189C`: the displacement's vertical clamp, metres.
pub const DISPLACEMENT_Z_CAP: f32 = 0.15;
/// `0x78425C`: the displacement step's growth.
pub const DISPLACEMENT_STEP_GROWTH: f32 = 0.01;
/// `0x5B42F0`: the first displacement step.
pub const DISPLACEMENT_FIRST_STEP: f32 = 0.005;
/// `0x5B42F0`: at most this many displacement tries.
pub const DISPLACEMENT_TRIES: usize = 20;
/// `0x5B4BE0`: the time bracket's bisections.
pub const BRACKET_STEPS: usize = 8;
/// `0x784554`, `0x78BAFC`, `0x787ADC`: the velocity margin on the query
/// rectangle, a fifth of the speed within three metres.
pub const VELOCITY_MARGIN_SCALE: f32 = 0.2;
pub const VELOCITY_MARGIN_CAP: f32 = 3.0;
/// `0x5AE930`: at most this many candidates a query.
pub const MAX_CANDIDATES: usize = 48;
/// `0x802080`: at most this many events resolved a frame, for the whole
/// world ([`EventBudget`]).
pub const MAX_EVENTS: usize = 20;
/// `0x802084`: at most this many revisits of a witness a frame.
pub const MAX_REVISITS: u32 = 2;
/// `0x7FBF10`: the event comparator's threshold, negative in the image, so
/// the score path never runs and events order by time.
pub const EVENT_TIME_THRESHOLD: f32 = -5.000_100_135_803_223;
/// `0x784550`: the track's remaining interval, seconds.
pub const TRACK_REMAINING: f32 = 1000.0;
/// `0x7FBF18` and `0x7FBF14`: a group-0 polygon's normal is its own
/// (`fixed_one_side`), and a side once decided is remembered.
pub const FIXED_ONE_SIDE: bool = true;
pub const REMEMBER_SIDE: bool = true;
/// How far short of a wall's face a push leaves a hull's centre (ours,
/// [`ContactWorld::settle`]), metres.
pub const SHORT_OF_WALL: f32 = 0.05;
/// The live track bodies the pool holds (ours: the original's pool size is
/// not read).
pub const TRACK_POOL: usize = 96;
/// The polygon flags' quad bit, in the flags word's high byte
/// (`0x5D7F10`: count 4 with it, 3 without).
pub const QUAD_FLAG: u16 = 0x1000;
/// The polygon flags' extrusion bit: its slots' heights become -2048,
/// 2048, 2048, -2048 (`0x5D7F10`).
pub const EXTRUDED_FLAG: u16 = 0x0400;
/// The polygon flags' bit that forbids the interior shortcut of the XY
/// distance (`0x5D3450`, byte `+0xA` mask 2).
pub const NO_INTERIOR_FLAG: u16 = 0x0200;

/// `0x5A0BE0` and `0x5A0C90`: the car's friction and restitution against
/// a track polygon by its normal's height: a wall within 0.1 of upright
/// takes 0.09 and 0.05, a slope 0.3 and 0.1, the ground
/// `min(1, 0.3 (1 + 0.17 (4 - contacts)))` and 0.1. `contacts` is the
/// car's wheels in contact (`+0x424`), `previous` the last frame's (its
/// slope is 0). The thresholds are the executable's f32s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub friction: f64,
    pub friction_f32: f32,
    pub restitution: f32,
    pub wall: bool,
}

pub fn material(normal_z: f32, contacts: i32, previous: i32) -> Material {
    let nz = d(normal_z).abs();
    let mut mu = d(FRICTION);
    let mut e = d(RESTITUTION);
    if nz > d(GROUND_NORMAL_Z) {
        let factor = (f64::from(4 - contacts) * d(MISSING_CONTACT_SLOPE)
            + f64::from(4 - previous) * d(PREVIOUS_CONTACT_SLOPE))
            + 1.0;
        mu = (factor * mu).min(1.0);
    } else if nz < d(RESTITUTION) {
        mu *= d(WALL_FRICTION_SCALE);
    }
    let wall = nz < d(RESTITUTION);
    if wall {
        e *= d(WALL_RESTITUTION_SCALE);
    }
    Material {
        friction: mu,
        friction_f32: mu as f32,
        restitution: e as f32,
        wall,
    }
}

/// `0x5AF0E0`'s result: the impulse on B, its negative on A.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub vn: f32,
    pub applied: bool,
    pub denominator: f32,
    pub j: f32,
    pub effective_j: f32,
    pub tangent_speed: f32,
    pub friction: P,
    pub to_b: P,
}

/// `0x5AF0E0`: the one-pass response at a contact with normal `n` from A
/// to B, the relative velocity `v` (B's point less A's), the arms, the
/// inverse masses and the callback tensors (`0x593A40`, applied as they
/// are to the world arms, no rotation inserted). A non-closing contact
/// (`vn >= 0`) applies nothing. The normal impulse is at least 0.3 over the
/// larger inverse mass; the friction ramps with the tangent speed under 1
/// m/s and is nothing at 1e-5. The acknowledgements are both 1 for a car
/// against the track (`0x5AA060`); a negative one negates its own side
/// only and the sentinel aborts.
#[allow(clippy::too_many_arguments)]
pub fn response(
    n: P,
    v: P,
    arm_a: P,
    arm_b: P,
    inverse_a: f32,
    inverse_b: f32,
    tensor_a: &Mat,
    tensor_b: &Mat,
    restitution: f32,
    friction: f64,
    ack_a: f32,
    ack_b: f32,
) -> Response {
    let vn_wide = dot(v, n, XZY);
    let vn = vn_wide as f32;
    let tangent: P = std::array::from_fn(|h| (d(v[h]) + -d(vn) * d(n[h])) as f32);
    let none = |vn: f32| Response {
        vn,
        applied: false,
        denominator: 0.0,
        j: 0.0,
        effective_j: 0.0,
        tangent_speed: 0.0,
        friction: [0.0; 3],
        to_b: [0.0; 3],
    };
    if vn >= 0.0 {
        return none(vn);
    }
    let product = |r: P, m: &Mat| -> [f64; 3] {
        let c = cross(transform(m, cross(r, n)), r);
        std::array::from_fn(|h| d(n[h]) * d(c[h]))
    };
    let pa = product(arm_a, tensor_a);
    let pb = product(arm_b, tensor_b);
    // `0x5AF3F0`: B's inverse plus A's, then A's x, z and y terms, stored;
    // `0x5AF477`: B's x, z and y terms plus the stored sum, stored.
    let d1 = d(((((d(inverse_b) + d(inverse_a)) + pa[0]) + pa[2]) + pa[1]) as f32);
    let denominator = (((pb[0] + pb[2]) + pb[1]) + d1) as f32;
    let numerator = (-((d(restitution) + 1.0) * d(vn))) as f32;
    let raw = d(numerator) / d(denominator);
    let minimum = d(MINIMUM_IMPULSE) / d(inverse_a.max(inverse_b));
    let j = raw.max(minimum) as f32;
    if ack_a == ACK_SENTINEL || ack_b == ACK_SENTINEL {
        return Response { j, ..none(vn) };
    }
    let (mut a, mut b) = (ack_a, ack_b);
    if a < 0.0 {
        a = -a;
    } else if b < 0.0 {
        b = -b;
    }
    let ack = a.min(b);
    let effective = (d(ack) * d(j)) as f32;
    let speed = dot(tangent, tangent, XZY).sqrt() as f32;
    let mut magnitude = friction * d(effective);
    if speed < FRICTION_RAMP_SPEED {
        magnitude = magnitude / d(FRICTION_RAMP_SPEED) * d(speed);
    }
    let friction_j: P = if speed <= FRICTION_SPEED_FLOOR {
        [0.0; 3]
    } else {
        let scale = (-magnitude / d(speed)) as f32;
        std::array::from_fn(|h| (d(scale) * d(tangent[h])) as f32)
    };
    let normal_j: P = std::array::from_fn(|h| (d(n[h]) * d(effective)) as f32);
    let to_b: P = std::array::from_fn(|h| (d(normal_j[h]) + d(friction_j[h])) as f32);
    Response {
        vn,
        applied: true,
        denominator,
        j,
        effective_j: effective,
        tangent_speed: speed,
        friction: friction_j,
        to_b,
    }
}

/// `0x5A0B00` and `0x59BD80`'s result: the momentum and angular momentum
/// after the impulse, and what was added.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub linear_scale: f32,
    pub j: P,
    pub delta_l: P,
    pub p_out: P,
    pub l_out: P,
}

/// `0x5A0B00`: the linear impulse scaled by `min(1, (1/1.85) / inverse
/// mass)`, then `0x59BD80`: capped at 1000 and added to the momentum; its
/// moment about `arm` capped at 10, scaled by 0.4 in the normal movement
/// modes (1 in mode 1), and added to the angular momentum.
pub fn apply_impulse(inverse_mass: f32, impulse: P, arm: P, mode_one: bool, p: P, l: P) -> Applied {
    let cap_inverse = (1.0 / d(crate::car_hull::COLLISION_MIN_MASS)) as f32;
    let factor = (d(cap_inverse) / d(inverse_mass)).min(1.0);
    let mut j: P = std::array::from_fn(|h| (d(impulse[h]) * factor) as f32);
    let length = dot(j, j, ZYX).sqrt();
    if length > d(LINEAR_IMPULSE_CAP) {
        let scale = d(LINEAR_IMPULSE_CAP) / length;
        j = std::array::from_fn(|h| (d(j[h]) * scale) as f32);
    }
    let tau = cross(arm, j);
    let mut tau_wide = tau.map(d);
    let size = dot(tau, tau, chassis_simplex::XYZ).sqrt();
    if size > d(ANGULAR_IMPULSE_CAP) {
        let scale = d(ANGULAR_IMPULSE_CAP) / size;
        tau_wide[0] = d((tau_wide[0] * scale) as f32);
        tau_wide[1] = d((tau_wide[1] * scale) as f32);
        tau_wide[2] *= scale;
    }
    let angular_scale = if mode_one {
        1.0
    } else {
        d(crate::car_hull::COLLISION_TENSOR_SCALE)
    };
    let delta_l: P = [
        (tau_wide[0] * angular_scale) as f32,
        (tau_wide[1] * angular_scale) as f32,
        (tau_wide[2] * angular_scale) as f32,
    ];
    let p_out: P = std::array::from_fn(|h| (d(p[h]) + d(j[h])) as f32);
    let l_out: P = std::array::from_fn(|h| (d(l[h]) + d(delta_l[h])) as f32);
    Applied {
        linear_scale: factor as f32,
        j,
        delta_l,
        p_out,
        l_out,
    }
}

/// `0x5AF77D`: a heavy car-against-car event projects a four-contact car's
/// arm off its up vector. Not the track's rule; kept for its vector.
pub fn project_arm(arm: P, up: P, heavy_event: bool, contacts: i32) -> P {
    if !heavy_event || contacts != 4 {
        return arm;
    }
    let s = dot(up, arm, XZY) as f32;
    let mut p: [f64; 3] = std::array::from_fn(|h| d(up[h]) * d(s));
    p[0] = d(p[0] as f32);
    std::array::from_fn(|h| (d(arm[h]) - p[h]) as f32)
}

/// `0x5A0A80`: a fresh car-against-track pair takes the car's bounds box
/// only with exactly four wheels in contact and a driver not of type 1;
/// else its hull.
pub fn select_box(contacts: usize, driver_type_one: bool, box_present: bool) -> bool {
    !driver_type_one && box_present && contacts == 4
}

/// `0x43CE50`: an edge's ground-plane direction, divided by its stored
/// length; a zero length gives `(1, 0)`.
pub fn normalize_xy(edge: [f32; 2]) -> [f32; 2] {
    let (x, y) = (d(edge[0]), d(edge[1]));
    let norm = (y * y + x * x).sqrt();
    if norm == 0.0 {
        return [1.0, 0.0];
    }
    let inverse = 1.0 / d(norm as f32);
    [(inverse * x) as f32, (inverse * y) as f32]
}

/// `0x5D3330`: how a polygon's edges see a point from above: the largest
/// edge cross, stopping at the first positive. The slots are tested in the
/// order 0-1, 1-2, 3-0 and then 2-3 only for a quad, so slot 3 is read for
/// a triangle too (a triangle's slot 3 repeats its slot 2).
pub fn polygon_side(slots: &[P; 4], point: [f32; 2], count: usize) -> f32 {
    let mut maximum = -1.0f32;
    let pairs: &[(usize, usize)] = if count == 4 {
        &[(0, 1), (1, 2), (3, 0), (2, 3)]
    } else {
        &[(0, 1), (1, 2), (3, 0)]
    };
    for &(i, j) in pairs {
        let (a, b) = (slots[i], slots[j]);
        let c = ((d(b[1]) - d(a[1])) * (d(point[0]) - d(a[0]))
            - (d(point[1]) - d(a[1])) * (d(b[0]) - d(a[0]))) as f32;
        maximum = maximum.max(c);
        if maximum > 0.0 {
            break;
        }
    }
    maximum
}

/// `0x5D3450`'s result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XyDistance {
    pub distance: f32,
    pub edge: Option<usize>,
    pub interior: bool,
}

/// `0x5D3450`: a point's ground-plane distance from a polygon: zero inside
/// it unless its flags forbid the shortcut, else the **first** edge whose
/// distance is strictly under `supplied` (not the nearest), or `supplied`
/// itself when none is.
pub fn polygon_xy_distance(
    slots: &[P; 4],
    point: [f32; 2],
    supplied: f32,
    count: usize,
    no_interior: bool,
) -> XyDistance {
    let side = polygon_side(slots, point, count);
    if !no_interior && side <= 0.0 {
        return XyDistance {
            distance: 0.0,
            edge: None,
            interior: true,
        };
    }
    for i in 0..count {
        let a = slots[i];
        let b = slots[(i + 1) % count];
        let l = [
            (d(point[0]) - d(a[0])) as f32,
            (d(point[1]) - d(a[1])) as f32,
        ];
        let ey = d(b[1]) - d(a[1]);
        let ex = d((d(b[0]) - d(a[0])) as f32);
        let edge_length = d((ey * ey + ex * ex).sqrt() as f32);
        let [nx, ny] = normalize_xy([ex as f32, ey as f32]).map(d);
        let along = d((d(l[1]) * ny + d(l[0]) * nx) as f32);
        let perpendicular = -nx * d(l[1]) + d(l[0]) * ny;
        let distance = if along < 0.0 {
            (perpendicular * perpendicular + along * along).sqrt()
        } else if along > edge_length {
            let delta = along - edge_length;
            (delta * delta + perpendicular * perpendicular).sqrt()
        } else {
            perpendicular.abs()
        };
        if distance < d(supplied) {
            return XyDistance {
                distance: distance as f32,
                edge: Some(i),
                interior: false,
            };
        }
    }
    XyDistance {
        distance: supplied,
        edge: None,
        interior: false,
    }
}

/// `0x5937B0`'s result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub eligible: bool,
    pub plane_pass: bool,
    pub p: f32,
    pub t: f32,
    pub signed_distance: f64,
    pub extent: f32,
    pub bound: f64,
    pub xy: Option<XyDistance>,
}

/// `0x5937B0`: whether a polygon can reach the car: its plane within
/// `t x radius + |p| x extent` of the car's position, `p` the car's up
/// against the normal (clamped to 1 above only), `t` its sine, the extent
/// the padded reach above or below by the side the plane lies on; then the
/// ground-plane distance within the radius.
pub fn track_gate(shape: &BodyShape, position: P, up: P, polygon: &Polygon) -> Gate {
    let p = (dot(up, polygon.normal, ZYX) as f32).min(1.0);
    let t_wide = 1.0 - d(p) * d(p);
    if t_wide < 0.0 {
        return Gate {
            eligible: false,
            plane_pass: false,
            p,
            t: f32::NAN,
            signed_distance: 0.0,
            extent: 0.0,
            bound: 0.0,
            xy: None,
        };
    }
    let t = t_wide.sqrt() as f32;
    let signed = dot(position, polygon.normal, ZYX) - d(polygon.plane_distance);
    let extent = if d(p) * signed < 0.0 {
        shape.upper
    } else {
        shape.lower
    };
    let bound = d(p).abs() * d(extent) + d(t) * d(shape.radius);
    let plane_pass = signed.abs() < bound;
    let mut gate = Gate {
        eligible: false,
        plane_pass,
        p,
        t,
        signed_distance: signed,
        extent,
        bound,
        xy: None,
    };
    if !plane_pass {
        return gate;
    }
    let supplied = (d(shape.radius) + d(RESTITUTION)) as f32;
    let xy = polygon_xy_distance(
        &polygon.slots,
        [position[0], position[1]],
        supplied,
        polygon.count,
        polygon.no_interior,
    );
    gate.eligible = xy.distance <= shape.radius;
    gate.xy = Some(xy);
    gate
}

/// `0x5E7100`'s rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QueryRectangle {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

/// `0x5E7100`: the query rectangle over the car's bounds `lo` to `hi`,
/// kept when inside the previous one, else padded 0.1 m and extended by a
/// fifth of the planar velocity, within 3 m, on the side it moves to.
pub fn query_rectangle(
    lo: [f32; 2],
    hi: [f32; 2],
    velocity: Option<[f32; 2]>,
    previous: Option<QueryRectangle>,
) -> (QueryRectangle, bool) {
    if let Some(previous) = previous {
        if (0..2).all(|k| lo[k] >= previous.min[k] && hi[k] <= previous.max[k]) {
            return (previous, false);
        }
    }
    let pad = d(RESTITUTION);
    let mut low = [(d(lo[0]) - pad) as f32, (d(lo[1]) - pad) as f32];
    let mut high = [(d(hi[0]) + pad) as f32, (d(hi[1]) + pad) as f32];
    if let Some(velocity) = velocity {
        for k in 0..2 {
            let margin = d((d(velocity[k]) * d(VELOCITY_MARGIN_SCALE)) as f32)
                .max(-d(VELOCITY_MARGIN_CAP))
                .min(d(VELOCITY_MARGIN_CAP));
            if margin <= 0.0 {
                low[k] = (d(low[k]) + margin) as f32;
            } else {
                high[k] = (d(high[k]) + margin) as f32;
            }
        }
    }
    (
        QueryRectangle {
            min: low,
            max: high,
        },
        true,
    )
}

/// `0x592960`: two XY bounds overlap inclusively, B's grown by `margin`.
pub fn bounds_overlap(
    lo_a: [f32; 2],
    hi_a: [f32; 2],
    lo_b: [f32; 2],
    hi_b: [f32; 2],
    margin: f32,
) -> bool {
    (0..2).all(|k| d(hi_b[k]) + d(margin) >= d(lo_a[k]) && d(lo_b[k]) - d(margin) <= d(hi_a[k]))
}

/// `0x5A9DE0`: the body's cached world centre, its local bounds midpoint
/// through its rotation, plus its position. The rotation alone: the
/// callers' matrices carry the position in their translation lanes too,
/// and `transform` adds them (until 2026-10-11 the centre stood a whole
/// position off, and the side test put the car behind every wall).
pub fn cached_centre(local: P, rotation: &Mat, position: P) -> P {
    let mut turn = *rotation;
    turn[12] = 0.0;
    turn[13] = 0.0;
    turn[14] = 0.0;
    let rotated = transform(&turn, local);
    std::array::from_fn(|h| (d(rotated[h]) + d(position[h])) as f32)
}

/// `0x593280`: the state at `t` backward from the end of an interval: the
/// current state when the interval is under 1e-6, else start plus the
/// difference times `(interval - t) / interval`, each lane stored f32, no
/// normalisation.
pub fn predict(interval: f32, t: f32, start: &[f32], current: &[f32], out: &mut [f32]) {
    if interval < TINY {
        out.copy_from_slice(current);
        return;
    }
    let q = d(((d(interval) - d(t)) / d(interval)) as f32);
    for (lane, slot) in out.iter_mut().enumerate() {
        let delta = d((d(current[lane]) - d(start[lane])) as f32);
        *slot = (d(start[lane]) + delta * q) as f32;
    }
}

/// `0x5B42F0`'s tries: the distance grows by 0.005, 0.015, 0.025 ... (the
/// step growing 0.01 while under 0.1), each displacement the normal times
/// it with the height clamped to 0.15.
pub fn displacement_schedule(normal: P) -> Vec<(f32, P)> {
    let mut distance = 0.0f32;
    let mut step = DISPLACEMENT_FIRST_STEP;
    let mut out = Vec::with_capacity(DISPLACEMENT_TRIES);
    for _ in 0..DISPLACEMENT_TRIES {
        distance = (d(distance) + d(step)) as f32;
        if step < RESTITUTION {
            step = (d(step) + d(DISPLACEMENT_STEP_GROWTH)) as f32;
        }
        let xyz = [
            (d(normal[0]) * d(distance)) as f32,
            (d(normal[1]) * d(distance)) as f32,
            ((d(normal[2]) * d(distance)) as f32).clamp(-DISPLACEMENT_Z_CAP, DISPLACEMENT_Z_CAP),
        ];
        out.push((distance, xyz));
    }
    out
}

/// `0x5B3D20`'s flags over a gap: in the contact band (`+0x14`) and
/// touching (`+0x15`), both inclusive.
pub fn gap_flags(gap: f64) -> (bool, bool) {
    (gap <= d(CONTACT_BAND), gap <= d(TOUCH_BAND))
}

/// `0x5A0EB0`: the comparator's answer for a new event A against a queued
/// B: by time, inclusive, since the image's threshold is negative and the
/// score path never runs. True passes B by (`0x43BEE0` walks on), so A
/// goes before the first queued event it answers false to.
pub fn event_before(time_a: f32, time_b: f32) -> bool {
    let close = (d(time_a) - d(time_b)).abs() < d(EVENT_TIME_THRESHOLD);
    if close {
        return true;
    }
    time_a <= time_b
}

/// `0x593DF0`'s result: the plane's normal, or none when a remembered side
/// state is not 1 or 2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneNormal {
    pub normal: Option<P>,
    pub side_state: u8,
}

/// `0x593DF0`: the contact normal a track body gives: the polygon's own
/// when `fixed_one_side` holds and the polygon is of group 0; else the
/// side the other body's centre (or a type-1 object's probe) lies on,
/// against the top centre (the full centre with the back enabled),
/// remembered for a type-1 body as state 1 (own) or 2 (negated).
#[allow(clippy::too_many_arguments)]
pub fn plane_normal(
    normal: P,
    top_centre: P,
    full_centre: P,
    other_centre: P,
    track_side_flag: bool,
    back_enabled: bool,
    thickness: f32,
    other_type_one: bool,
    probe: Option<P>,
    side_state: u8,
) -> PlaneNormal {
    if FIXED_ONE_SIDE && !track_side_flag {
        return PlaneNormal {
            normal: Some(normal),
            side_state,
        };
    }
    let centre = if back_enabled && thickness > 0.0 {
        full_centre
    } else {
        top_centre
    };
    let point = match probe {
        Some(probe) if other_type_one => probe,
        _ => other_centre,
    };
    let state = if other_type_one && REMEMBER_SIDE {
        side_state
    } else {
        0
    };
    if REMEMBER_SIDE && (state == 1 || state == 2) {
        return PlaneNormal {
            normal: Some(if state == 1 {
                normal
            } else {
                [-normal[0], -normal[1], -normal[2]]
            }),
            side_state,
        };
    }
    if REMEMBER_SIDE && state != 0 {
        return PlaneNormal {
            normal: None,
            side_state,
        };
    }
    let delta: P = std::array::from_fn(|h| (d(point[h]) - d(centre[h])) as f32);
    let projection = {
        let p: [f64; 3] = std::array::from_fn(|h| (d(point[h]) - d(centre[h])) * d(normal[h]));
        (p[2] + p[1]) + p[0]
    };
    let _ = delta;
    let negative = projection < 0.0;
    let new_state = if REMEMBER_SIDE {
        if negative {
            2
        } else {
            1
        }
    } else {
        side_state
    };
    PlaneNormal {
        normal: Some(if negative {
            [-normal[0], -normal[1], -normal[2]]
        } else {
            normal
        }),
        side_state: new_state,
    }
}

/// `0x594000`'s result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactNormal {
    pub point: P,
    pub normal: Option<P>,
    pub fallback: bool,
}

/// `0x594000` for two movable bodies: the midpoint of the closest points
/// and their difference normalised, or the bodies' positions' difference
/// when it is under 1e-6.
pub fn contact_point_normal(
    closest_a: P,
    closest_b: P,
    position_a: P,
    position_b: P,
) -> ContactNormal {
    let mut point: P = std::array::from_fn(|h| ((d(closest_a[h]) + d(closest_b[h])) * 0.5) as f32);
    point[2] = (d((d(closest_a[2]) + d(closest_b[2])) as f32) * 0.5) as f32;
    let mut delta: [f64; 3] = std::array::from_fn(|h| d(closest_b[h]) - d(closest_a[h]));
    delta[0] = d(delta[0] as f32);
    delta[2] = d(delta[2] as f32);
    let norm = ((delta[2] * delta[2] + delta[1] * delta[1]) + delta[0] * delta[0]).sqrt();
    let fallback = norm < d(TINY);
    let normal = if fallback {
        normalize(difference(position_b, position_a))
    } else {
        let reciprocal = 1.0 / norm;
        std::array::from_fn(|h| (delta[h] * reciprocal) as f32)
    };
    ContactNormal {
        point,
        normal: Some(normal),
        fallback,
    }
}

/// A collision polygon as the chassis contact sees it: its slots in the
/// world, its normal and plane (`0x5D7F10`), its ground-plane bounds, and
/// what decides its gates.
#[derive(Clone, Debug, PartialEq)]
pub struct Polygon {
    /// The first cooked triangle's index: the sort key (the original sorts
    /// by the polygon's address, which is its file order) and the identity
    /// the pair keeps.
    pub key: usize,
    pub slots: [P; 4],
    pub count: usize,
    pub normal: P,
    pub plane_distance: f32,
    pub min: [f32; 2],
    pub max: [f32; 2],
    /// `track + 0x64`: the polygon's first byte, its barrier group, is not
    /// zero: the normal is then decided by side (`0x593DF0`); a group-0
    /// polygon gives its own normal, walls included. The port also sets it
    /// for the drawn walls, which the original does not have (ours).
    pub two_sided: bool,
    pub no_interior: bool,
    pub original: bool,
    pub flags: u16,
    /// The key triangle's first two corners as cooked: what the stale test
    /// (`0x592E60`'s "left the world", ours over the cook's array) finds
    /// at `key` while the polygon is still resident. The slots are not:
    /// an extruded polygon's heights and order are the original's, not the
    /// cook's band.
    pub identity: [P; 2],
}

impl Polygon {
    /// The polygon over its world slots (`0x5D7F10`): the normal from the
    /// first three, the plane through the first, the bounds over the
    /// slots it counts.
    pub fn new(
        key: usize,
        slots: [P; 4],
        count: usize,
        two_sided: bool,
        no_interior: bool,
        original: bool,
        flags: u16,
    ) -> Self {
        let u = difference(slots[1], slots[0]);
        let v = difference(slots[2], slots[0]);
        let normal = normalize(cross(u, v));
        let plane_distance = dot(slots[0], normal, ZYX) as f32;
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for slot in &slots[..count] {
            for k in 0..2 {
                min[k] = min[k].min(slot[k]);
                max[k] = max[k].max(slot[k]);
            }
        }
        Self {
            key,
            slots,
            count,
            normal,
            plane_distance,
            min,
            max,
            two_sided,
            no_interior,
            original,
            flags,
            identity: [slots[0], slots[1]],
        }
    }

    /// The polygons among `triangles[indices]`: an original quad's two
    /// halves reunited (consecutive, both with the quad flag, the second
    /// sharing the first's first and third corners), the rest as they are.
    /// A drawn wall, with no original flags, is two-sided (ours); an
    /// original polygon is two-sided only in a race barrier group.
    pub fn collect(
        triangles: &(impl Triangles + ?Sized),
        indices: &[usize],
        out: &mut Vec<Polygon>,
    ) {
        let mut taken = std::collections::HashSet::<usize>::new();
        for &index in indices {
            if taken.contains(&index) {
                continue;
            }
            let Some(triangle) = triangles.get(index) else {
                continue;
            };
            if !eligible(triangle) {
                continue;
            }
            let mut slots = [triangle.p[0], triangle.p[1], triangle.p[2], triangle.p[2]];
            let mut count = 3;
            // The polygon's first triangle: this one, or the first half of
            // its quad when only the second was among the indices.
            let mut key = index;
            if triangle.original_collision && triangle.collision_flags & QUAD_FLAG != 0 {
                // The other half, after or before this one.
                let second = triangles.get(index + 1).filter(|next| {
                    next.original_collision
                        && next.collision_flags == triangle.collision_flags
                        && next.collision_surface == triangle.collision_surface
                        && next.p[0] == triangle.p[0]
                        && next.p[1] == triangle.p[2]
                });
                if let Some(second) = second {
                    slots[3] = second.p[2];
                    count = 4;
                    taken.insert(index + 1);
                } else if index > 0 {
                    let first = &triangles[index - 1];
                    if first.original_collision
                        && first.collision_flags == triangle.collision_flags
                        && first.collision_surface == triangle.collision_surface
                        && first.p[0] == triangle.p[0]
                        && first.p[2] == triangle.p[1]
                        && !taken.contains(&(index - 1))
                    {
                        // The first half was not among the indices; take
                        // the whole quad from here.
                        slots = [first.p[0], first.p[1], first.p[2], triangle.p[2]];
                        count = 4;
                        taken.insert(index - 1);
                        key = index - 1;
                    }
                }
            }
            if triangle.original_collision && triangle.collision_flags & EXTRUDED_FLAG != 0 {
                // The cook keeps an extruded polygon (the original's fence,
                // `original_barriers`) as a band per level of ground, its
                // corners `A B B A` in plan (`fence_walls`: the plan line
                // `(A, B)` is the original's last longest edge, `v3 -> v0`,
                // of its `a a b b`). Turned back to the original's order
                // `a a b b` before the heights: in the band's order the
                // slots came out `A- B+ B+ A-`, two corners twice, and the
                // polygon was dropped as degenerate below, so no car met a
                // fence from 2026-10-03 (`2d343c7`) to 2026-12-11.
                let plan = |p: P| [p[0], p[1]];
                if count == 4
                    && plan(slots[1]) == plan(slots[2])
                    && plan(slots[0]) == plan(slots[3])
                    && plan(slots[0]) != plan(slots[1])
                {
                    slots.rotate_left(1);
                }
                slots[0][2] = -2048.0;
                slots[1][2] = 2048.0;
                slots[2][2] = 2048.0;
                slots[3][2] = -2048.0;
            }
            let normal = normalize(cross(
                difference(slots[1], slots[0]),
                difference(slots[2], slots[0]),
            ));
            if normal == [1.0, 0.0, 0.0]
                && cross(
                    difference(slots[1], slots[0]),
                    difference(slots[2], slots[0]),
                ) == [0.0; 3]
            {
                continue;
            }
            let group = triangle.collision_surface & 0xFF;
            // `0x593DF0` with `0x7FBF18` set (1 in the executable): a
            // group-0 polygon's normal is its own whichever side the car
            // is on, an upright wall's too; a race barrier's is the side
            // the car's centre is on. The walls face the road: 19,714 of
            // the 20,280 group-0 fences with a free-roam route within 25 m
            // face it, and 807 of the 891 solid walls with the original's
            // ground at their foot on one side only (`origwalls --facing`).
            let two_sided = !triangle.original_collision || group != 0;
            let no_interior =
                triangle.original_collision && triangle.collision_flags & NO_INTERIOR_FLAG != 0;
            // Until 2026-12-11 the key was `index - 1` whenever that index
            // was taken, which a quad's first half is when the quad before
            // it in the array took its own second half there: every such
            // quad keyed on its neighbour's triangle, failed the stale test
            // and was paired afresh at every event, its revisits (`0x802084`)
            // never counted (the racer sweep's thrown cars, a ledge's 20
            // events a frame).
            let identity = [triangles[key].p[0], triangles[key].p[1]];
            out.push(Polygon {
                identity,
                ..Polygon::new(
                    key,
                    slots,
                    count,
                    two_sided,
                    no_interior,
                    triangle.original_collision,
                    triangle.collision_flags,
                )
            });
            taken.insert(index);
        }
    }

    /// The prism (`0x5A1A90`) with the thickness 1.
    pub fn track_shape(&self) -> TrackShape {
        TrackShape::new(self.slots, self.normal, [0.0; 3], TRACK_THICKNESS)
    }
}

/// Which cooked triangles the contact takes (ours): the original's ground,
/// walls and unflagged upright faces, and the drawn world's walls. The
/// original's list refuses none by its slope (`0x5E0D30`, `0x5AE930`); the
/// `0x0800` class is left out (`region_geometry::is_original_face`).
pub fn eligible(triangle: &PhysicsTri) -> bool {
    triangle.body_collision
        || triangle.original_collision
            && triangle.collision_flags & crate::region_geometry::ORIGINAL_NOT_GROUND == 0
}

/// The car's body as the contact works on it: the original's rigid body
/// state, in the world, with the port's Euler angles beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarState {
    /// The centre of gravity in the world.
    pub position: P,
    pub rotation: Mat,
    /// The centre of gravity's velocity, metres a second.
    pub velocity: P,
    /// The angular velocity in the world, radians a second.
    pub omega: P,
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
}

impl CarState {
    /// Turned by `angle` about the world's up, its velocity left.
    pub fn turn(&mut self, angle: f32) {
        let (sin, cos) = angle.sin_cos();
        for lane in 0..3 {
            let [x, y] = [self.rotation[4 * lane], self.rotation[4 * lane + 1]];
            self.rotation[4 * lane] = x * cos - y * sin;
            self.rotation[4 * lane + 1] = x * sin + y * cos;
        }
        self.heading += angle;
    }
}

/// The port's rotation as the original's column-major lanes: the car's
/// forward, left and up axes in the world, as `chassis_ground::
/// place_car_point` turns a point (pitched about the car's left axis, then
/// rolled about its forward axis, then turned).
pub fn rotation_matrix(heading: f32, pitch: f32, roll: f32) -> Mat {
    let (sh, ch) = heading.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let (sr, cr) = roll.sin_cos();
    let forward = [ch * cp + sh * sr * sp, sh * cp - ch * sr * sp, cr * sp];
    let left = [-sh * cr, ch * cr, sr];
    let up = [-ch * sp + sh * sr * cp, -sh * sp - ch * sr * cp, cr * cp];
    [
        forward[0], forward[1], forward[2], 0.0, left[0], left[1], left[2], 0.0, up[0], up[1],
        up[2], 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

/// The world angular velocity of the port's Euler rates: the heading's
/// about the world's up, the roll's about the car's forward axis, the
/// pitch's about the rolled left axis, the sense `place_car_point` gives
/// each angle.
pub fn omega_of_rates(
    heading: f32,
    roll: f32,
    yaw_rate: f32,
    pitch_rate: f32,
    roll_rate: f32,
) -> P {
    let (sh, ch) = heading.sin_cos();
    let (sr, cr) = roll.sin_cos();
    [
        roll_rate * ch + pitch_rate * sh * cr,
        roll_rate * sh - pitch_rate * ch * cr,
        yaw_rate - pitch_rate * sr,
    ]
}

/// The Euler rates (yaw, pitch, roll) of a world angular velocity, the
/// inverse of [`omega_of_rates`]; damped near a roll of 90 degrees, where
/// the pitch and the heading turn about the same axis (ours).
pub fn rates_of_omega(heading: f32, roll: f32, omega: P) -> (f32, f32, f32) {
    let (sh, ch) = (d(heading).sin(), d(heading).cos());
    let (sr, cr) = (d(roll).sin(), d(roll).cos());
    // omega = yaw * (0, 0, 1) + roll * (ch, sh, 0) + pitch * (sh cr, -ch cr, -sr).
    let w = omega.map(d);
    let roll_rate = w[0] * ch + w[1] * sh;
    let residual = [w[0] - roll_rate * ch, w[1] - roll_rate * sh, w[2]];
    // residual = pitch * (sh cr, -ch cr, -sr) + yaw * (0, 0, 1).
    let pitch_axis = [sh * cr, -ch * cr, -sr];
    let along = residual[0] * pitch_axis[0] + residual[1] * pitch_axis[1];
    let planar = cr * cr;
    let pitch_rate = if planar > 0.0025 {
        along / planar
    } else {
        // Damped: the planar part is what pitch alone can give here.
        along / (planar + 0.0025)
    };
    let yaw_rate = residual[2] + pitch_rate * sr;
    (yaw_rate as f32, pitch_rate as f32, roll_rate as f32)
}

/// The height of the centre of gravity over the origin, the port's `lift`
/// (`vita_vehicle::canon_suspension`).
fn cog_lift(cog: P, heading: f32, pitch: f32, roll: f32) -> P {
    let rotation = rotation_matrix(heading, pitch, roll);
    transform(&rotation, cog)
}

/// The pair of a track polygon with the car (`0x5A0340`): its shape
/// choice, its witness, its cached positions and its flags.
#[derive(Clone, Debug)]
pub struct Pair {
    pub polygon: Polygon,
    pub track: TrackShape,
    pub use_box: bool,
    pub witness: WitnessState,
    pub cached_a: P,
    pub cached_b: P,
    pub dirty: bool,
    pub gap: f32,
    pub in_band: bool,
    pub touching: bool,
    pub revisits: u32,
    pub side_state: u8,
    /// The matrices of the last query.
    pub forward_a: Mat,
    pub inverse_a: Mat,
}

/// A queued event: the pair and its time backward from the interval's
/// end (`0x5B4F90`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    pub pair: usize,
    pub time: f32,
    pub displacement: P,
}

/// An impulse the car took, as its damage takes it (item 192,
/// `car_damage`): `0x5A0B00`'s length after its mass scale, before the cap,
/// at the contact point in the body's frame about the centre of gravity
/// (`0x593BF0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    pub local: P,
    pub impulse: f32,
}

/// `0x593BF0`'s point: `point - position` turned into the body's frame,
/// `rotation`'s lanes its forward, left and up.
pub fn body_frame_point(point: P, position: P, rotation: &Mat) -> P {
    let offset: P = std::array::from_fn(|h| point[h] - position[h]);
    std::array::from_fn(|axis| {
        rotation[4 * axis] * offset[0]
            + rotation[4 * axis + 1] * offset[1]
            + rotation[4 * axis + 2] * offset[2]
    })
}

/// What a step did, for the run log.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub candidates: u32,
    pub pairs: u32,
    pub queries: u32,
    pub events: u32,
    pub impulses: u32,
    pub displaced: u32,
    pub guard_failures: u32,
    pub max_impulse: f32,
    /// The largest response impulse's length before the body's scale and
    /// cap (`0x5AF0E0`'s, which the contact's record takes, `0x5A9620`):
    /// what `0x59FB70` holds to 40 and totals a car in a drag with at 30
    /// (`drag_rules::totaled`). `max_impulse` is the applied one, this
    /// times the mass over 1.85 t under 1.85 t (`0x5A0B00`), the same over.
    pub max_strength: f32,
    /// The same over the events on an upright face (`0x5A0160`): a wall's
    /// hit as the drift's record reads it (`0x56FB20`, `drift_score`).
    pub wall_strength: f32,
    pub max_displacement: f32,
    pub last_polygon: Option<usize>,
    pub last_normal_z: f32,
    pub wall_hits: u32,
    pub wall_into: f32,
    pub wall_along: f32,
    /// The last event's contact point in the world (a racer's contact
    /// record's `+0x30`, item 180).
    pub last_point: Option<P>,
    /// The sounds' contact event (N82, `contact_sound`): every applied
    /// impulse's length summed (`0x5A9620`'s `+0x60`), the last one's
    /// direction to the car (`+0x70`), and the fastest slide (`+0x40`, the
    /// response's tangent speed).
    pub impulse_sum: f32,
    pub direction: Option<P>,
    pub slide: f32,
    /// The events against an upright face (`0x5A0160`: the polygon's normal
    /// height under 0.1, the material's `wall`), applied or not, and the
    /// last one's point; the last other event's point. The racers keep a
    /// record for each kind (ours: the original keeps one for each polygon,
    /// `0x5AF11C`).
    pub wall_events: u32,
    pub wall_point: Option<P>,
    pub face_point: Option<P>,
    /// The queries (`0x5B5050`'s) that found a polygon flagged `0x0200`
    /// in the contact band (the record's byte `+3` bit 1, the track body's
    /// `+0x60` byte `+0x0A` that `0x592ED0` tests for kind 3): each stamps
    /// the car as struck (`0x5B5266`, the body's `+0x140`). Every race
    /// barrier and the fences, solid walls and lamp posts of group 0 carry
    /// it.
    pub struck: u32,
}

impl Stats {
    /// This step's counts added to a frame's or a period's.
    pub fn add(&mut self, other: &Stats) {
        self.candidates = self.candidates.max(other.candidates);
        self.pairs = self.pairs.max(other.pairs);
        self.queries += other.queries;
        self.events += other.events;
        self.struck += other.struck;
        self.impulses += other.impulses;
        self.displaced += other.displaced;
        self.guard_failures += other.guard_failures;
        self.max_impulse = self.max_impulse.max(other.max_impulse);
        self.max_strength = self.max_strength.max(other.max_strength);
        self.wall_strength = self.wall_strength.max(other.wall_strength);
        self.max_displacement = self.max_displacement.max(other.max_displacement);
        if other.last_polygon.is_some() {
            self.last_polygon = other.last_polygon;
            self.last_normal_z = other.last_normal_z;
        }
        if other.last_point.is_some() {
            self.last_point = other.last_point;
        }
        self.wall_hits += other.wall_hits;
        self.wall_into = self.wall_into.max(other.wall_into);
        self.wall_along = self.wall_along.max(other.wall_along);
        self.impulse_sum += other.impulse_sum;
        if other.direction.is_some() {
            self.direction = other.direction;
        }
        self.slide = self.slide.max(other.slide);
        self.wall_events += other.wall_events;
        if other.wall_point.is_some() {
            self.wall_point = other.wall_point;
        }
        if other.face_point.is_some() {
            self.face_point = other.face_point;
        }
    }

    /// The run log's line.
    pub fn line(&self) -> String {
        format!(
            "events {} impulses {} walls {} displaced {} failures {} max_j {:.2} max_disp {:.3} wall_into {:.1} wall_along {:.1} pairs {} candidates {} queries {} polygon {} nz {:.2}",
            self.events,
            self.impulses,
            self.wall_hits,
            self.displaced,
            self.guard_failures,
            self.max_impulse,
            self.max_displacement,
            self.wall_into,
            self.wall_along,
            self.pairs,
            self.candidates,
            self.queries,
            self.last_polygon.map_or(-1i64, |key| key as i64),
            self.last_normal_z,
        )
    }
}

/// [`ContactWorld::checkpoint`]'s state.
#[derive(Clone, Debug, Default)]
pub struct ContactCheckpoint {
    pairs: Vec<Pair>,
    rectangle: Option<QueryRectangle>,
    start: Option<CarState>,
    interval: f32,
    polygons: Vec<Polygon>,
}

/// The frame's events left to resolve. `0x5FFA50` keeps one event list for
/// the whole world, every awake body's pairs in it by time, and resolves at
/// most `[0x802080]` (20) events a frame from its head before it frees the
/// rest; each event re-queries only its own bodies' pairs. So
/// one budget is shared by every car's contact in a frame: the player's,
/// the racers' and struck traffic's. A car's contact takes events from it
/// in the order the frame steps the cars, where the original takes the
/// earliest across all of them (ours: the port steps each car's contact on
/// its own, and a lone car's twenty are the same either way).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventBudget {
    left: usize,
}

impl EventBudget {
    /// A frame's twenty.
    pub const fn frame() -> Self {
        Self { left: MAX_EVENTS }
    }

    /// The events still to resolve this frame.
    pub fn left(&self) -> usize {
        self.left
    }
}

impl Default for EventBudget {
    fn default() -> Self {
        Self::frame()
    }
}

/// The contact's state kept between steps: the car's shape and body, its
/// live pairs and the query rectangle.
pub struct ContactWorld {
    pub shape: BodyShape,
    pub boxed: BoxShape,
    pub rigid: RigidBody,
    pub pairs: Vec<Pair>,
    pub rectangle: Option<QueryRectangle>,
    /// The step's start state and interval, cached at `begin_step`.
    start: Option<CarState>,
    interval: f32,
    candidates: Vec<usize>,
    polygons: Vec<Polygon>,
    /// The gather's chosen polygons and the step's event queue, kept
    /// between steps (ours, item 62: a heap call each, every event).
    chosen: Vec<usize>,
    events: Vec<Event>,
    /// The step open between [`ContactWorld::open`] and
    /// [`ContactWorld::close`].
    turn: Option<Turn>,
    pub stats: Stats,
    /// The impulses taken since the caller last drained them (item 192).
    pub impacts: Vec<Impact>,
    /// The hull's name, for the run log.
    pub hull_name: String,
    /// Whether the run log has had the `chassis_contact_init` line.
    pub described: bool,
    /// Whether this car meets the port's drawn walls (ours, encyclopedia
    /// 36.7: the visible structures the original's polygons do not cover,
    /// which the original's hull never meets); off, its candidates are the
    /// original's polygons alone (`drawn_walls`, the Author's ruling of
    /// 2026-12-10). On from [`ContactWorld::new`].
    drawn_walls: bool,
    /// Each resolved event's line while `Some` (a probe's trace, the racer
    /// sweep's `SWEEP_TRACE`): its pair, normals, displacement, response
    /// and the pose before and after. `None` from [`ContactWorld::new`].
    pub event_log: Option<Vec<String>>,
}

/// A step's state between its stages: the car's state as the events
/// leave it, the interval's start the brackets read, and its impulses.
#[derive(Clone, Copy, Debug)]
struct Turn {
    current: CarState,
    start: CarState,
    impulses: u32,
}

/// How the port's state reaches the contact and takes its result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortBody {
    /// The model origin in the world.
    pub origin: P,
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
    pub yaw_rate: f32,
    pub pitch_rate: f32,
    pub roll_rate: f32,
    /// The origin's velocity in the world.
    pub origin_velocity: P,
    pub wheels_in_contact: usize,
    pub previous_contacts: usize,
}

impl PortBody {
    /// The original's state of this body.
    pub fn car_state(&self, cog: P) -> CarState {
        let rotation = rotation_matrix(self.heading, self.pitch, self.roll);
        let arm = transform(&rotation, cog);
        let omega = omega_of_rates(
            self.heading,
            self.roll,
            self.yaw_rate,
            self.pitch_rate,
            self.roll_rate,
        );
        let spin = cross(omega, arm);
        CarState {
            position: std::array::from_fn(|h| self.origin[h] + arm[h]),
            rotation,
            velocity: std::array::from_fn(|h| self.origin_velocity[h] + spin[h]),
            omega,
            heading: self.heading,
            pitch: self.pitch,
            roll: self.roll,
        }
    }

    /// The port's state of the original's.
    pub fn from_car_state(
        state: &CarState,
        cog: P,
        wheels_in_contact: usize,
        previous_contacts: usize,
    ) -> Self {
        let rotation = rotation_matrix(state.heading, state.pitch, state.roll);
        let arm = transform(&rotation, cog);
        let spin = cross(state.omega, arm);
        let (yaw_rate, pitch_rate, roll_rate) =
            rates_of_omega(state.heading, state.roll, state.omega);
        Self {
            origin: std::array::from_fn(|h| state.position[h] - arm[h]),
            heading: state.heading,
            pitch: state.pitch,
            roll: state.roll,
            yaw_rate,
            pitch_rate,
            roll_rate,
            origin_velocity: std::array::from_fn(|h| state.velocity[h] - spin[h]),
            wheels_in_contact,
            previous_contacts,
        }
    }
}

/// What one step returns to the port.
#[derive(Clone, Debug, PartialEq)]
pub struct StepOut {
    pub body: PortBody,
    pub impulses: u32,
    pub stats: Stats,
}

impl ContactWorld {
    /// This step's impacts, drained (`0x593BF0` reads each once): every
    /// car's world is drained each frame, or its list grows for its life.
    pub fn take_impacts(&mut self) -> Vec<Impact> {
        std::mem::take(&mut self.impacts)
    }

    pub fn new(shape: BodyShape, rigid: RigidBody) -> Self {
        let boxed = BoxShape {
            centre: shape.box_centre,
            half: shape.box_half,
        };
        Self {
            shape,
            boxed,
            rigid,
            pairs: Vec::new(),
            rectangle: None,
            start: None,
            interval: 0.0,
            candidates: Vec::new(),
            polygons: Vec::new(),
            chosen: Vec::with_capacity(MAX_CANDIDATES),
            events: Vec::new(),
            turn: None,
            stats: Stats::default(),
            impacts: Vec::new(),
            hull_name: String::new(),
            described: false,
            drawn_walls: true,
            event_log: None,
        }
    }

    /// Whether this car meets the port's drawn walls (`drawn_walls`). A
    /// change drops the gathered polygons and the pairs, so the next
    /// gather is made under the new rule.
    pub fn set_drawn_walls(&mut self, on: bool) {
        if self.drawn_walls != on {
            self.drawn_walls = on;
            self.polygons.clear();
            self.pairs.clear();
        }
    }

    pub fn drawn_walls(&self) -> bool {
        self.drawn_walls
    }

    /// The `chassis_contact_init` line: the hull, its bounds about the
    /// centre of gravity, its extents and the body.
    pub fn describe(&self) -> String {
        format!(
            "hull {} vertices {} box centre {:.3},{:.3},{:.3} half {:.3},{:.3},{:.3} radius {:.3} horizontal {:.3} lower {:.3} upper {:.3} cog {:.3},{:.3},{:.3} mass_t {:.3} inertia {:.3},{:.3},{:.3} grounded_yaw {:.2}",
            self.hull_name,
            self.shape.raw.len(),
            self.shape.box_centre[0],
            self.shape.box_centre[1],
            self.shape.box_centre[2],
            self.shape.box_half[0],
            self.shape.box_half[1],
            self.shape.box_half[2],
            self.shape.radius,
            self.shape.horizontal,
            self.shape.lower,
            self.shape.upper,
            self.rigid.cog[0],
            self.rigid.cog[1],
            self.rigid.cog[2],
            self.rigid.mass,
            self.rigid.tensor[0],
            self.rigid.tensor[5],
            self.rigid.tensor[10],
            self.rigid.grounded_yaw,
        )
    }

    /// Forgets every pair: after a teleport or a car change.
    pub fn clear(&mut self) {
        self.pairs.clear();
        self.rectangle = None;
        self.polygons.clear();
        self.start = None;
        self.events.clear();
        self.turn = None;
    }

    /// The world's records changed: the next gather asks it again. The
    /// pairs stay, since a resident record's triangles keep their numbers
    /// (`record_residency::MergedPhysics`) and one whose polygon has left
    /// goes at the next step (`delete_stale`).
    pub fn world_changed(&mut self) {
        self.polygons.clear();
    }

    /// What a replay snapshot keeps of the contact between steps (item
    /// 175, R3, ours: the whole of it, so a replay from the snapshot meets
    /// the walls as the race did): the live pairs, the query's rectangle and
    /// its polygons, the step's start.
    pub fn checkpoint(&self) -> ContactCheckpoint {
        ContactCheckpoint {
            pairs: self.pairs.clone(),
            rectangle: self.rectangle,
            start: self.start,
            interval: self.interval,
            polygons: self.polygons.clone(),
        }
    }

    pub fn restore(&mut self, checkpoint: &ContactCheckpoint) {
        self.pairs.clone_from(&checkpoint.pairs);
        self.rectangle = checkpoint.rectangle;
        self.start = checkpoint.start;
        self.interval = checkpoint.interval;
        self.polygons.clone_from(&checkpoint.polygons);
    }

    /// The car's state at the start of the step's interval, before the
    /// vehicle's physics move it (`0x593210` caches it).
    pub fn begin_step(&mut self, body: &PortBody, interval: f32) {
        self.start = Some(body.car_state(self.rigid.cog));
        self.interval = interval;
    }

    /// The car's bounds in the ground plane (`0x5A0680`): its position plus
    /// and minus its full radius.
    fn xy_bounds(&self, position: P) -> ([f32; 2], [f32; 2]) {
        let r = d(self.shape.radius);
        (
            [(d(position[0]) - r) as f32, (d(position[1]) - r) as f32],
            [(d(position[0]) + r) as f32, (d(position[1]) + r) as f32],
        )
    }

    /// `0x592E60`: a pair whose polygon's bounds no longer touch the car's
    /// is deleted; so is one whose polygon has left the world, and then the
    /// polygons gathered with it are of a world that is gone too: the next
    /// gather asks again ([`Self::world_changed`], for a car nobody told).
    fn delete_stale(&mut self, position: P, triangles: &(impl Triangles + ?Sized)) {
        let (lo, hi) = self.xy_bounds(position);
        let mut left = false;
        self.pairs.retain(|pair| {
            let present = triangles.get(pair.polygon.key).is_some_and(|triangle| {
                triangle.p[0] == pair.polygon.identity[0]
                    && triangle.p[1] == pair.polygon.identity[1]
            });
            left |= !present;
            present && bounds_overlap(lo, hi, pair.polygon.min, pair.polygon.max, 0.0)
        });
        if left {
            self.world_changed();
        }
    }

    /// `0x5E7100`, `0x5AE930`: the candidate polygons in the query
    /// rectangle that pass the gates, at most 48, sorted by key, the ones
    /// already paired left out; a pair for each new one, with its shape
    /// chosen now (`0x5A0A80`) and kept. `gather` is the world's:
    /// `(low, high, drawn_walls, out)`, the triangles under the box sorted
    /// and without repeats, the drawn walls among them only when asked.
    fn gather(
        &mut self,
        state: &CarState,
        body: &PortBody,
        triangles: &(impl Triangles + ?Sized),
        gather: &mut dyn FnMut([f32; 2], [f32; 2], bool, &mut Vec<usize>),
    ) {
        let (lo, hi) = self.xy_bounds(state.position);
        let (rectangle, rebuilt) = query_rectangle(
            lo,
            hi,
            Some([state.velocity[0], state.velocity[1]]),
            self.rectangle,
        );
        self.rectangle = Some(rectangle);
        if rebuilt || self.polygons.is_empty() {
            self.candidates.clear();
            // The world's gather is told whether this car meets the drawn
            // walls (`region_geometry::gather_contact`): without them it
            // reads the original's polygons alone and never walks the
            // drawn ones. The filter stays for a gather that ignores the
            // flag (the tests' and probes' own); over a list already the
            // original's it keeps every entry in its order.
            gather(
                rectangle.min,
                rectangle.max,
                self.drawn_walls,
                &mut self.candidates,
            );
            if !self.drawn_walls {
                crate::drawn_walls::keep_original(&mut self.candidates, triangles);
            }
            self.polygons.clear();
            Polygon::collect(triangles, &self.candidates, &mut self.polygons);
        }
        let up = [state.rotation[8], state.rotation[9], state.rotation[10]];
        let mut chosen = std::mem::take(&mut self.chosen);
        chosen.clear();
        for (index, polygon) in self.polygons.iter().enumerate() {
            let overlap = rectangle.min[0] <= polygon.max[0]
                && polygon.min[0] <= rectangle.max[0]
                && rectangle.min[1] <= polygon.max[1]
                && polygon.min[1] <= rectangle.max[1];
            if !overlap {
                continue;
            }
            if !track_gate(&self.shape, state.position, up, polygon).eligible {
                continue;
            }
            if chosen.len() >= MAX_CANDIDATES {
                break;
            }
            chosen.push(index);
        }
        self.stats.candidates += chosen.len() as u32;
        chosen.sort_by_key(|&index| self.polygons[index].key);
        let use_box = select_box(body.wheels_in_contact, false, true);
        for &index in &chosen {
            let polygon = &self.polygons[index];
            // `0x43D190`: the same vertex count and every corresponding
            // vertex within 0.001 is the same track body.
            let paired = self.pairs.iter().any(|pair| {
                pair.polygon.count == polygon.count
                    && (0..polygon.count).all(|h| {
                        same_point(
                            pair.polygon.slots[h],
                            polygon.slots[h],
                            chassis_simplex::SLOT_TOLERANCE,
                        )
                    })
            });
            if paired || self.pairs.len() >= TRACK_POOL {
                continue;
            }
            self.pairs.push(Pair {
                polygon: polygon.clone(),
                track: polygon.track_shape(),
                use_box,
                witness: WitnessState::default(),
                cached_a: [0.0; 3],
                cached_b: [0.0; 3],
                dirty: true,
                gap: 0.0,
                in_band: false,
                touching: false,
                revisits: 0,
                side_state: 0,
                forward_a: IDENTITY,
                inverse_a: IDENTITY,
            });
        }
        self.chosen = chosen;
        self.stats.pairs = self.pairs.len() as u32;
    }

    /// `0x598620` and `0x5B3D20`: the witness refreshed when dirty or the
    /// car has moved over a millimetre on any axis, queried, and its gap
    /// flags set. The car is body A and the track body B (I).
    fn query(&mut self, index: usize, position: P, rotation: &Mat) -> f64 {
        let pair = &mut self.pairs[index];
        let moved = (0..3).any(|h| {
            (d(position[h]) - d(pair.cached_a[h])).abs() > d(chassis_simplex::SLOT_TOLERANCE)
        });
        if pair.dirty || moved {
            let (forward, inverse) = crate::car_hull::body_matrices(rotation, position);
            pair.forward_a = forward;
            pair.inverse_a = inverse;
            pair.cached_a = position;
            pair.dirty = false;
        }
        let a = Side {
            shape: if pair.use_box {
                Shape::Box(self.boxed)
            } else {
                Shape::Hull(&self.shape)
            },
            forward: pair.forward_a,
            inverse: pair.inverse_a,
        };
        let b = Side {
            shape: Shape::Track(&pair.track),
            forward: IDENTITY,
            inverse: IDENTITY,
        };
        let out = witness(&a, &b, Some(&pair.witness), pair.witness.cached_vector);
        if out.path == WitnessPath::Guard {
            self.stats.guard_failures += 1;
        }
        self.stats.queries += 1;
        pair.witness = out.state;
        pair.gap = out.gap as f32;
        let (in_band, touching) = gap_flags(out.gap);
        pair.in_band = in_band;
        pair.touching = touching;
        // `0x5B5050`'s stamp on the car, in the band (`+0x14`).
        if in_band && pair.polygon.no_interior {
            self.stats.struck += 1;
        }
        out.gap
    }

    /// The witness query at a predicted pose, for the bracket and the
    /// displacement tries (`0x598620` with the predicted matrices, dirty).
    fn query_at(&mut self, index: usize, forward: &Mat) -> f64 {
        let pair = &mut self.pairs[index];
        let inverse = crate::car_hull::transpose(forward);
        let a = Side {
            shape: if pair.use_box {
                Shape::Box(self.boxed)
            } else {
                Shape::Hull(&self.shape)
            },
            forward: *forward,
            inverse,
        };
        let b = Side {
            shape: Shape::Track(&pair.track),
            forward: IDENTITY,
            inverse: IDENTITY,
        };
        let out = witness(&a, &b, Some(&pair.witness), pair.witness.cached_vector);
        if out.path == WitnessPath::Guard {
            self.stats.guard_failures += 1;
        }
        self.stats.queries += 1;
        pair.witness = out.state;
        pair.gap = out.gap as f32;
        let (in_band, touching) = gap_flags(out.gap);
        pair.in_band = in_band;
        pair.touching = touching;
        pair.forward_a = *forward;
        pair.inverse_a = inverse;
        pair.cached_a = [forward[12], forward[13], forward[14]];
        out.gap
    }

    /// The forward matrix at `t` backward from the interval's end
    /// (`0x593280` over the start and current states, then `0x598620`'s
    /// translation).
    fn predicted_matrix(&self, start: &CarState, current: &CarState, t: f32) -> Mat {
        let mut matrix = [0.0f32; 16];
        predict(
            self.interval,
            t,
            &start.rotation,
            &current.rotation,
            &mut matrix,
        );
        let mut position = [0.0f32; 3];
        predict(
            self.interval,
            t,
            &start.position,
            &current.position,
            &mut position,
        );
        matrix[12] = position[0];
        matrix[13] = position[1];
        matrix[14] = position[2];
        matrix[15] = 1.0;
        matrix
    }

    /// `0x5B4BE0`: the event's time backward from the interval's end: zero
    /// unless the pair touches; else eight bisections of the interval,
    /// each querying the predicted pose, settling on a pose in the contact
    /// band, the earliest clear one, or the overlap displacement at the
    /// last pose tried (`0x5B42F0`, which the car alone takes).
    fn bracket(&mut self, index: usize, start: &CarState, current: &CarState) -> (f32, P) {
        if !self.pairs[index].touching {
            return (0.0, [0.0; 3]);
        }
        let mut hi = self.interval.min(TRACK_REMAINING);
        let mut lo = 0.0f32;
        let mut clear = -1.0f32;
        let mut t = 0.0f32;
        for _ in 0..BRACKET_STEPS {
            t = ((d(hi) - d(lo)) * 0.5 + d(lo)) as f32;
            let matrix = self.predicted_matrix(start, current, t);
            self.query_at(index, &matrix);
            let pair = &self.pairs[index];
            if pair.touching {
                lo = t;
            } else if pair.in_band {
                return (t, [0.0; 3]);
            } else {
                hi = t;
                if clear == -1.0 || t < clear {
                    clear = t;
                }
            }
        }
        if clear > 0.0 {
            return (clear, [0.0; 3]);
        }
        (t, self.displace(index, start, current, t))
    }

    /// `0x5B42F0`: the car shifted against the polygon's normal (oriented
    /// from A to B, so the car moves out of the track) by growing
    /// distances until the pair no longer both touches and sits in the
    /// band, at most twenty tries; the last displacement is the event's.
    fn displace(&mut self, index: usize, start: &CarState, current: &CarState, t: f32) -> P {
        let normal = self.oriented_normal(index, start, current, t);
        // The car is A: the direction is A to B, the car's own normal
        // negated (`0x5B42F0` with B of type 3).
        let direction = [-normal[0], -normal[1], -normal[2]];
        let base = self.predicted_matrix(start, current, t);
        let mut last = [0.0f32; 3];
        for (_, displacement) in displacement_schedule(direction) {
            let mut matrix = base;
            matrix[12] = (d(base[12]) - d(displacement[0])) as f32;
            matrix[13] = (d(base[13]) - d(displacement[1])) as f32;
            matrix[14] = (d(base[14]) - d(displacement[2])) as f32;
            self.query_at(index, &matrix);
            last = displacement;
            let pair = &self.pairs[index];
            if !(pair.in_band && pair.touching) {
                break;
            }
        }
        last
    }

    /// The polygon's normal as the plane helper gives the car (A to B
    /// being car to track, the track body B negates it): the authored
    /// normal of a one-sided polygon, else the side the car's cached centre
    /// lies on.
    fn oriented_normal(&mut self, index: usize, start: &CarState, current: &CarState, t: f32) -> P {
        let matrix = self.predicted_matrix(start, current, t);
        let centre = cached_centre(
            self.shape.box_centre,
            &matrix,
            [matrix[12], matrix[13], matrix[14]],
        );
        let pair = &mut self.pairs[index];
        let plane = plane_normal(
            pair.polygon.normal,
            pair.track.top_centre,
            pair.track.full_centre,
            centre,
            pair.polygon.two_sided,
            pair.track.back_enabled,
            pair.track.thickness,
            false,
            None,
            pair.side_state,
        );
        pair.side_state = plane.side_state;
        plane.normal.unwrap_or(pair.polygon.normal)
    }

    /// `0x5B2610`: the event resolved: the car at its event pose less the
    /// displacement, the contact's midpoint and normal, the response, the
    /// impulse into its momentum, and the car carried on by the remaining
    /// time. Returns the new current state and whether an impulse landed.
    fn resolve(
        &mut self,
        event: Event,
        start: &CarState,
        current: &mut CarState,
        body: &PortBody,
    ) -> bool {
        let t = event.time;
        let mut position = [0.0f32; 3];
        predict(
            self.interval,
            t,
            &start.position,
            &current.position,
            &mut position,
        );
        let mut rotation = [0.0f32; 16];
        predict(
            self.interval,
            t,
            &start.rotation,
            &current.rotation,
            &mut rotation,
        );
        let mut velocity = [0.0f32; 3];
        predict(
            self.interval,
            t,
            &start.velocity,
            &current.velocity,
            &mut velocity,
        );
        // The angles at the event, by the same interpolation (I).
        let q = if self.interval < TINY {
            1.0
        } else {
            (self.interval - t) / self.interval
        };
        let heading = start.heading + wrap(current.heading - start.heading) * q;
        let pitch = start.pitch + wrap(current.pitch - start.pitch) * q;
        let roll = start.roll + wrap(current.roll - start.roll) * q;
        // The car is A: its position less the displacement (`0x5B2610`).
        position = std::array::from_fn(|h| (d(position[h]) - d(event.displacement[h])) as f32);
        rotation[12] = position[0];
        rotation[13] = position[1];
        rotation[14] = position[2];
        rotation[15] = 1.0;
        self.query_at(event.pair, &rotation);
        let normal = {
            let centre = cached_centre(self.shape.box_centre, &rotation, position);
            let pair = &mut self.pairs[event.pair];
            let plane = plane_normal(
                pair.polygon.normal,
                pair.track.top_centre,
                pair.track.full_centre,
                centre,
                pair.polygon.two_sided,
                pair.track.back_enabled,
                pair.track.thickness,
                false,
                None,
                pair.side_state,
            );
            pair.side_state = plane.side_state;
            // Static B negates the plane's normal, keeping A to B.
            let n = plane.normal.unwrap_or(pair.polygon.normal);
            [-n[0], -n[1], -n[2]]
        };
        let pair = &self.pairs[event.pair];
        let point = contact_point_normal(
            pair.witness.closest_a,
            pair.witness.closest_b,
            position,
            [0.0; 3],
        )
        .point;
        let arm_a = difference(point, position);
        let arm_b = point;
        let spin = cross(current.omega, arm_a);
        let point_velocity: P = std::array::from_fn(|h| (d(velocity[h]) + d(spin[h])) as f32);
        let relative: P = [-point_velocity[0], -point_velocity[1], -point_velocity[2]];
        let grounded = body.previous_contacts != 0;
        let material = material(
            pair.polygon.normal[2],
            body.wheels_in_contact as i32,
            body.previous_contacts as i32,
        );
        let tensor = self.rigid.collision_tensor(grounded, false);
        let out = response(
            normal,
            relative,
            arm_a,
            arm_b,
            self.rigid.collision_inverse_mass(),
            0.0,
            &tensor,
            &[0.0; 16],
            material.restitution,
            d(material.friction_f32),
            1.0,
            1.0,
        );
        self.stats.events += 1;
        self.stats.last_polygon = Some(pair.polygon.key);
        self.stats.last_normal_z = pair.polygon.normal[2];
        self.stats.last_point = Some(point);
        if material.wall {
            self.stats.wall_events += 1;
            self.stats.wall_point = Some(point);
        } else {
            self.stats.face_point = Some(point);
        }
        if event.displacement != [0.0; 3] {
            self.stats.displaced += 1;
            let size =
                dot(event.displacement, event.displacement, chassis_simplex::XYZ).sqrt() as f32;
            self.stats.max_displacement = self.stats.max_displacement.max(size);
        }
        // The event pose stands even without an impulse: the displacement
        // moved the car out of the track.
        let mut new_velocity = velocity;
        let mut new_omega = current.omega;
        if out.applied {
            let to_a = [-out.to_b[0], -out.to_b[1], -out.to_b[2]];
            let mass = self.rigid.mass;
            let p: P = std::array::from_fn(|h| (d(velocity[h]) * d(mass)) as f32);
            let inertia_world = self.world_tensor(&rotation, grounded);
            let l = mat3_apply(&inertia_world, current.omega);
            let applied = apply_impulse(self.rigid.inverse_mass(), to_a, arm_a, false, p, l);
            let inverse_mass = d(self.rigid.inverse_mass());
            new_velocity = std::array::from_fn(|h| (d(applied.p_out[h]) * inverse_mass) as f32);
            let inverse_world = self.world_inverse_tensor(&rotation, grounded);
            new_omega = mat3_apply(&inverse_world, applied.l_out);
            self.stats.impulses += 1;
            let size = dot(applied.j, applied.j, chassis_simplex::XYZ).sqrt() as f32;
            self.stats.max_impulse = self.stats.max_impulse.max(size);
            let strength = dot(to_a, to_a, chassis_simplex::XYZ).sqrt() as f32;
            self.stats.max_strength = self.stats.max_strength.max(strength);
            self.stats.impulse_sum += size;
            if size > 0.0 {
                self.stats.direction = Some(applied.j.map(|x| x / size));
            }
            self.stats.slide = self.stats.slide.max(out.tangent_speed);
            self.impacts.push(Impact {
                local: body_frame_point(point, position, &rotation),
                impulse: dot(to_a, to_a, chassis_simplex::XYZ).sqrt() as f32 * applied.linear_scale,
            });
            if material.wall {
                self.stats.wall_hits += 1;
                self.stats.wall_strength = self.stats.wall_strength.max(strength);
                self.stats.wall_into = self.stats.wall_into.max(-out.vn);
                self.stats.wall_along = self.stats.wall_along.max(out.tangent_speed);
            }
        }
        // `0x593210` and `0x6012B0`: the event pose is the new start, with
        // the remaining time as the interval, and the car carried through
        // it with its new velocity (kinematic, ours).
        let (yaw_rate, pitch_rate, roll_rate) = rates_of_omega(heading, roll, new_omega);
        let new_start = CarState {
            position,
            rotation,
            velocity: new_velocity,
            omega: new_omega,
            heading,
            pitch,
            roll,
        };
        let moved: P = std::array::from_fn(|h| (d(position[h]) + d(new_velocity[h]) * d(t)) as f32);
        let heading_after = wrap(heading + yaw_rate * t);
        let pitch_after = wrap(pitch + pitch_rate * t);
        let roll_after = wrap(roll + roll_rate * t);
        *current = CarState {
            position: moved,
            rotation: rotation_matrix(heading_after, pitch_after, roll_after),
            velocity: new_velocity,
            omega: new_omega,
            heading: heading_after,
            pitch: pitch_after,
            roll: roll_after,
        };
        if let Some(log) = self.event_log.as_mut() {
            let pair = &self.pairs[event.pair];
            log.push(format!(
                "event t {:.5} pair {} of {} revisits {} candidates {} poly {} n ({:.2} {:.2} {:.2}) used ({:.2} {:.2} {:.2}) box {} wall {} disp ({:.3} {:.3} {:.3}) point ({:.2} {:.2} {:.2}) vn {:.2} j {:.1} applied {} pos ({:.3} {:.3} {:.3}) -> ({:.3} {:.3} {:.3}) v ({:.2} {:.2} {:.2}) -> ({:.2} {:.2} {:.2})",
                t,
                event.pair,
                self.pairs.len(),
                pair.revisits,
                self.stats.candidates,
                pair.polygon.key,
                pair.polygon.normal[0],
                pair.polygon.normal[1],
                pair.polygon.normal[2],
                -normal[0],
                -normal[1],
                -normal[2],
                pair.use_box,
                material.wall,
                event.displacement[0],
                event.displacement[1],
                event.displacement[2],
                point[0],
                point[1],
                point[2],
                out.vn,
                out.j,
                out.applied,
                position[0],
                position[1],
                position[2],
                current.position[0],
                current.position[1],
                current.position[2],
                velocity[0],
                velocity[1],
                velocity[2],
                new_velocity[0],
                new_velocity[1],
                new_velocity[2],
            ));
        }
        self.start = Some(new_start);
        self.interval = t;
        out.applied
    }

    /// The body's inertia tensor in the world, `R I R^T` over the first
    /// three lanes of each column.
    fn world_tensor(&self, rotation: &Mat, grounded: bool) -> [[f64; 3]; 3] {
        let source = self.rigid.source_tensor(grounded);
        rotate_tensor(rotation, &source)
    }

    fn world_inverse_tensor(&self, rotation: &Mat, grounded: bool) -> [[f64; 3]; 3] {
        let inverse = self.rigid.inverse_tensor(grounded);
        rotate_tensor(rotation, &inverse)
    }

    /// `0x5FFA50` for the car against the track, once a step after the
    /// vehicle's physics: stale pairs deleted, candidates paired, every
    /// pair queried and its event queued by time, the earliest resolved,
    /// the queue rebuilt over the car's pairs while their revisits allow,
    /// at most twenty events. Returns the port's body after it. The car
    /// alone in its frame: [`Self::step_within`] a frame's budget.
    pub fn step(
        &mut self,
        body: &PortBody,
        triangles: &(impl Triangles + ?Sized),
        gather: &mut dyn FnMut([f32; 2], [f32; 2], bool, &mut Vec<usize>),
    ) -> StepOut {
        self.step_within(body, triangles, gather, &mut EventBudget::frame())
    }

    /// [`Self::step`] resolving at most the events `budget` has left, and
    /// taking them from it: the frame's one list for the whole world
    /// (`0x802080`). The pairs are kept and queried with none left, as the
    /// original queries every pair before its first event.
    pub fn step_within(
        &mut self,
        body: &PortBody,
        triangles: &(impl Triangles + ?Sized),
        gather: &mut dyn FnMut([f32; 2], [f32; 2], bool, &mut Vec<usize>),
        budget: &mut EventBudget,
    ) -> StepOut {
        self.open(body, triangles, gather);
        while self.head().is_some() && budget.left > 0 {
            self.resolve_next(body, triangles, gather);
            budget.left -= 1;
        }
        self.close(body)
    }

    /// The car where the contact between the cars pushed it, `from` its
    /// state before, set out of the walls it was pushed into. The
    /// original's cars and walls are one list of events (`0x5FFA50`): after
    /// each, the pairs of both its bodies are made and queried again, so a
    /// car another pushes into a wall meets it in the same step. The port's
    /// contact between the cars comes after its step with the world, and a
    /// car it pushed takes one more, of no length.
    ///
    /// Ours: the push never carries the hull's centre through a wall's face.
    /// A race barrier's side is the one that centre is on (`0x593DF0`), so in
    /// the original a car set 1.4 m off over the line stays beyond it.
    pub fn settle(
        &mut self,
        from: &CarState,
        body: &PortBody,
        triangles: &(impl Triangles + ?Sized),
        gather: &mut dyn FnMut([f32; 2], [f32; 2], bool, &mut Vec<usize>),
        budget: &mut EventBudget,
    ) -> StepOut {
        let mut body = *body;
        let middle = |state: &CarState| {
            cached_centre(self.shape.box_centre, &state.rotation, state.position)
        };
        let from = middle(from);
        let to = middle(&body.car_state(self.rigid.cog));
        let share = self.short_of_walls(from, to);
        if share < 1.0 {
            for h in 0..3 {
                body.origin[h] -= ((d(to[h]) - d(from[h])) * (1.0 - share)) as f32;
            }
        }
        self.begin_step(&body, 0.0);
        self.step_within(&body, triangles, gather, budget)
    }

    /// How much of the way from `from` to `to` the hull's centre goes before
    /// it is [`SHORT_OF_WALL`] of the first wall's face it would cross, of
    /// the polygons about it at its last step.
    fn short_of_walls(&self, from: P, to: P) -> f64 {
        let mut share = 1.0f64;
        for polygon in &self.polygons {
            if d(polygon.normal[2]).abs() > d(GROUND_NORMAL_Z) {
                continue;
            }
            let off = |p: P| {
                dot(
                    difference(p, polygon.slots[0]),
                    polygon.normal,
                    chassis_simplex::XYZ,
                )
            };
            let (a, b) = (off(from), off(to));
            // A one-sided wall is crossed from its face alone: it pushes a
            // car behind it out by itself.
            if (a > 0.0) == (b > 0.0) || (a < 0.0 && !polygon.two_sided) {
                continue;
            }
            let at = a / (a - b);
            let point: P =
                std::array::from_fn(|h| (d(from[h]) + (d(to[h]) - d(from[h])) * at) as f32);
            let slots = &polygon.slots[..polygon.count];
            let inside = slots.iter().enumerate().all(|(k, &corner)| {
                let edge = difference(slots[(k + 1) % slots.len()], corner);
                dot(
                    cross(edge, difference(point, corner)),
                    polygon.normal,
                    chassis_simplex::XYZ,
                ) >= 0.0
            });
            if inside {
                let short = (a.abs() - d(SHORT_OF_WALL)) / (a - b).abs();
                share = share.min(short.max(0.0));
            }
        }
        share
    }

    /// The step's first half (`0x5FFA50` before its loop): stale pairs
    /// deleted, candidates paired, every pair queried and its event queued
    /// by time. The step's state is kept for [`Self::resolve_next`] and
    /// [`Self::close`].
    pub fn open(
        &mut self,
        body: &PortBody,
        triangles: &(impl Triangles + ?Sized),
        gather: &mut dyn FnMut([f32; 2], [f32; 2], bool, &mut Vec<usize>),
    ) {
        self.stats = Stats::default();
        let cog = self.rigid.cog;
        let current = body.car_state(cog);
        let start = match self.start {
            Some(start) => start,
            None => {
                self.start = Some(current);
                self.interval = 0.0;
                current
            }
        };
        self.delete_stale(current.position, triangles);
        self.gather(&current, body, triangles, gather);
        for pair in &mut self.pairs {
            pair.revisits = 0;
        }
        let mut events = std::mem::take(&mut self.events);
        events.clear();
        for index in 0..self.pairs.len() {
            self.query(index, current.position, &current.rotation);
            if self.pairs[index].in_band {
                let (time, displacement) = self.bracket(index, &start, &current);
                insert_event(
                    &mut events,
                    Event {
                        pair: index,
                        time,
                        displacement,
                    },
                );
            }
        }
        self.events = events;
        self.turn = Some(Turn {
            current,
            start,
            impulses: 0,
        });
    }

    /// The time of the car's earliest queued event, the head of its share
    /// of the world's list; `None` with none queued or no step open.
    pub fn head(&self) -> Option<f32> {
        self.turn.as_ref()?;
        self.events.first().map(|event| event.time)
    }

    /// One turn of `0x5FFA50`'s loop for this car: its earliest event
    /// resolved (`0x5B2610`), its pair's revisits counted, its queued
    /// events dropped (`0x5AF090`), its pairs made again (`0x5B23B0`) and
    /// queried again while their revisits allow (`0x5B5050`). Nothing
    /// without an open step or a queued event.
    pub fn resolve_next(
        &mut self,
        body: &PortBody,
        triangles: &(impl Triangles + ?Sized),
        gather: &mut dyn FnMut([f32; 2], [f32; 2], bool, &mut Vec<usize>),
    ) {
        let Some(mut turn) = self.turn.take() else {
            return;
        };
        let mut events = std::mem::take(&mut self.events);
        if let Some(event) = events.first().copied() {
            events.clear();
            if self.resolve(event, &turn.start, &mut turn.current, body) {
                turn.impulses += 1;
            }
            self.pairs[event.pair].revisits += 1;
            turn.start = self.start.unwrap_or(turn.current);
            // The car moved: its pairs are made again and queried again
            // while their revisits allow.
            let current = turn.current;
            let start = turn.start;
            self.delete_stale(current.position, triangles);
            self.gather(&current, body, triangles, gather);
            for index in 0..self.pairs.len() {
                if self.pairs[index].revisits >= MAX_REVISITS {
                    continue;
                }
                self.query(index, current.position, &current.rotation);
                if self.pairs[index].in_band {
                    let (time, displacement) = self.bracket(index, &start, &current);
                    insert_event(
                        &mut events,
                        Event {
                            pair: index,
                            time,
                            displacement,
                        },
                    );
                }
            }
        }
        self.events = events;
        self.turn = Some(turn);
    }

    /// The step's end: the port's body after the events resolved, the rest
    /// of its queue left (`0x5FFA50` frees it). With no step open, `body`
    /// as it came.
    pub fn close(&mut self, body: &PortBody) -> StepOut {
        let cog = self.rigid.cog;
        let (current, impulses) = match self.turn.take() {
            Some(turn) => (turn.current, turn.impulses),
            None => (body.car_state(cog), 0),
        };
        let out = PortBody::from_car_state(
            &current,
            cog,
            body.wheels_in_contact,
            body.previous_contacts,
        );
        StepOut {
            body: out,
            impulses,
            stats: self.stats,
        }
    }
}

/// `0x5FFA50` for several cars at once, as its one list holds every awake
/// body's pairs: each car's step opened (`0x592E60`, `0x5B23B0`, then
/// `0x5B5050` over every pair, before the loop), then while the frame's
/// `budget` (`[0x802080]`) lasts the head of the whole list resolved
/// (`0x5B2610`), its car's events dropped (`0x5AF090`) and its pairs made
/// and queried again (`0x5B23B0`, `0x5B5050` under `[0x802084]`), the rest
/// left where they were; then each car's step closed. The list is by time
/// backward from the frame's end, the largest first (`0x43BEE0` with
/// `0x5A0EB0`, whose threshold never holds: [`insert_event`]): the earliest
/// contact is the head, and of equal times the first queued. A car's
/// events are queued together, at its open in `cars`' order and at each
/// of its turns, so the head is the earliest of the cars' heads, the car
/// queued first of equal ones.
/// The opens run on `run`'s threads (each touches its own car alone);
/// the turns and closes in order. One car alone is
/// [`ContactWorld::step_within`] exactly.
pub fn step_together(
    cars: &mut [(&mut ContactWorld, PortBody)],
    triangles: &(impl Triangles + ?Sized),
    gather: &(dyn Fn([f32; 2], [f32; 2], bool, &mut Vec<usize>) + Sync),
    budget: &mut EventBudget,
    run: &dyn Fn(usize, &(dyn Fn(usize) + Sync)),
) -> Vec<StepOut> {
    {
        let bodies: Vec<PortBody> = cars.iter().map(|(_, body)| *body).collect();
        let worlds: Vec<std::sync::Mutex<&mut ContactWorld>> = cars
            .iter_mut()
            .map(|(world, _)| std::sync::Mutex::new(&mut **world))
            .collect();
        run(worlds.len(), &|k| {
            if let (Some(world), Some(body)) = (worlds.get(k), bodies.get(k)) {
                if let Ok(mut world) = world.lock() {
                    world.open(body, triangles, &mut |low, high, drawn_walls, out| {
                        gather(low, high, drawn_walls, out)
                    });
                }
            }
        });
    }
    let mut queued: Vec<u64> = (0..cars.len() as u64).collect();
    let mut clock = cars.len() as u64;
    while budget.left > 0 {
        let mut pick: Option<(usize, f32)> = None;
        for (k, (world, _)) in cars.iter().enumerate() {
            let Some(time) = world.head() else {
                continue;
            };
            let first = match pick {
                None => true,
                Some((best, best_time)) => {
                    time > best_time || (time == best_time && queued[k] < queued[best])
                }
            };
            if first {
                pick = Some((k, time));
            }
        }
        let Some((k, _)) = pick else {
            break;
        };
        let (world, body) = &mut cars[k];
        world.resolve_next(body, triangles, &mut |low, high, drawn_walls, out| {
            gather(low, high, drawn_walls, out)
        });
        budget.left -= 1;
        queued[k] = clock;
        clock += 1;
    }
    cars.iter_mut()
        .map(|(world, body)| world.close(body))
        .collect()
}

/// `0x43BEE0` with `0x5A0EB0`: the list walked from its head while the
/// comparator answers true (`0x43BEF6`: `test eax, eax; je` inserts before
/// the held event), so the event goes before the first queued one whose
/// time is under its own, and after every equal one. The times run
/// backward from the interval's end (`0x593280`), so the head is the
/// earliest contact and equal times keep their queued order. Until
/// 2026-12-11 the port inserted before the first held event the
/// comparator answered true to, which turned the list over: the latest
/// contact resolved first, from its deepest pose, and the newest of equal
/// times first.
fn insert_event(events: &mut Vec<Event>, event: Event) {
    let at = events
        .iter()
        .position(|held| !event_before(event.time, held.time))
        .unwrap_or(events.len());
    events.insert(at, event);
}

pub(crate) fn wrap(angle: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut a = angle % tau;
    if a > std::f32::consts::PI {
        a -= tau;
    } else if a < -std::f32::consts::PI {
        a += tau;
    }
    a
}

/// `R M R^T` over a column-major matrix's upper 3 x 3.
pub(crate) fn rotate_tensor(rotation: &Mat, m: &Mat) -> [[f64; 3]; 3] {
    let r = |row: usize, col: usize| d(rotation[col * 4 + row]);
    let t = |row: usize, col: usize| d(m[col * 4 + row]);
    let mut rm = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            rm[i][j] = (0..3).map(|k| r(i, k) * t(k, j)).sum();
        }
    }
    let mut out = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = (0..3).map(|k| rm[i][k] * r(j, k)).sum();
        }
    }
    out
}

pub(crate) fn mat3_apply(m: &[[f64; 3]; 3], v: P) -> P {
    std::array::from_fn(|i| (m[i][0] * d(v[0]) + m[i][1] * d(v[1]) + m[i][2] * d(v[2])) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_hull::{read_hulls, BodyShape, RigidBody};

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

    /// The Euler bridge: the matrix is `place_car_point`'s, the rates and
    /// the angular velocity invert each other, and a body's state goes to
    /// the original's and back unchanged.
    #[test]
    fn the_euler_bridge_round_trips() {
        for (heading, pitch, roll) in [
            (0.3, 0.1, -0.2),
            (2.5, -0.4, 0.9),
            (-1.2, 0.05, 2.9),
            (0.0, 0.0, 0.0),
        ] {
            let rotation = rotation_matrix(heading, pitch, roll);
            for point in [
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.9, -0.8, 1.1],
            ] {
                let placed =
                    crate::chassis_ground::place_car_point(point, [0.0; 3], heading, pitch, roll);
                let through = transform(&rotation, point);
                for axis in 0..3 {
                    assert!(
                        (placed[axis] - through[axis]).abs() < 1e-5,
                        "{heading} {pitch} {roll} {point:?}: {placed:?} against {through:?}"
                    );
                }
            }
            let rates = (0.7f32, -0.3f32, 0.5f32);
            let omega = omega_of_rates(heading, roll, rates.0, rates.1, rates.2);
            let back = rates_of_omega(heading, roll, omega);
            assert!(
                (back.0 - rates.0).abs() < 1e-4
                    && (back.1 - rates.1).abs() < 1e-4
                    && (back.2 - rates.2).abs() < 1e-4,
                "{heading} {pitch} {roll}: {back:?}"
            );
            // The angular velocity moves a point as the angle rates do.
            let cog = [0.25, 0.0, 0.28];
            let lift = |p: f32, r: f32| cog_lift(cog, heading, p, r)[2];
            let step = 1e-3;
            let numeric = (lift(pitch + rates.1 * step, roll + rates.2 * step)
                - lift(pitch - rates.1 * step, roll - rates.2 * step))
                / (2.0 * step);
            let arm = transform(&rotation, cog);
            let spin = cross(omega, arm);
            assert!(
                (spin[2] - numeric).abs() < 1e-3,
                "{heading} {pitch} {roll}: {} against {numeric}",
                spin[2]
            );
            let body = PortBody {
                origin: [3.0, -4.0, 10.0],
                heading,
                pitch,
                roll,
                yaw_rate: rates.0,
                pitch_rate: rates.1,
                roll_rate: rates.2,
                origin_velocity: [12.0, 3.0, -0.5],
                wheels_in_contact: 4,
                previous_contacts: 4,
            };
            let state = body.car_state(cog);
            let back = PortBody::from_car_state(&state, cog, 4, 4);
            for axis in 0..3 {
                assert!((back.origin[axis] - body.origin[axis]).abs() < 1e-4);
                assert!(
                    (back.origin_velocity[axis] - body.origin_velocity[axis]).abs() < 1e-3,
                    "{back:?}"
                );
            }
            assert!(
                (back.yaw_rate - rates.0).abs() < 1e-4
                    && (back.pitch_rate - rates.1).abs() < 1e-4
                    && (back.roll_rate - rates.2).abs() < 1e-4
            );
        }
    }

    fn road_triangles(z: f32, half: f32) -> Vec<PhysicsTri> {
        let corner = |x: f32, y: f32| [x, y, z];
        let make = |p: [P; 3]| PhysicsTri {
            p,
            original_collision: true,
            collision_flags: 0x1001,
            collision_surface: 0,
            ..PhysicsTri::inert()
        };
        vec![
            make([
                corner(-half, -half),
                corner(half, -half),
                corner(half, half),
            ]),
            make([
                corner(-half, -half),
                corner(half, half),
                corner(-half, half),
            ]),
        ]
    }

    fn stock_240sx() -> Option<(BodyShape, RigidBody)> {
        let globalb = globalb()?;
        let bytes = geometry("240SX")?;
        let hulls = read_hulls(&bytes);
        let hull = hulls.iter().find(|h| h.name == "240SX_CV")?;
        let body = RigidBody::read(&globalb, "240SX")?;
        Some((BodyShape::new(hull, body.cog), body))
    }

    /// The cook's two halves of a quad are one polygon with the quad's
    /// four slots; a triangle keeps its third slot twice.
    #[test]
    fn a_quads_halves_are_one_polygon() {
        let triangles = road_triangles(2.0, 10.0);
        let mut polygons = Vec::new();
        Polygon::collect(&triangles, &[0, 1], &mut polygons);
        assert_eq!(polygons.len(), 1);
        let polygon = &polygons[0];
        assert_eq!(polygon.count, 4);
        assert_eq!(polygon.slots[3], [-10.0, 10.0, 2.0]);
        assert!((polygon.normal[2] - 1.0).abs() < 1e-6);
        assert!((polygon.plane_distance - 2.0).abs() < 1e-6);
        assert!(!polygon.two_sided);
        let mut polygons = Vec::new();
        Polygon::collect(&triangles, &[1], &mut polygons);
        assert_eq!(polygons.len(), 1);
        assert_eq!(polygons[0].count, 4, "the second half finds the first");
        let mut single = triangles.clone();
        single[0].collision_flags = 0x0001;
        single[1].collision_flags = 0x0001;
        let mut polygons = Vec::new();
        Polygon::collect(&single, &[0, 1], &mut polygons);
        assert_eq!(polygons.len(), 2);
        assert_eq!(polygons[0].count, 3);
        assert_eq!(polygons[0].slots[3], polygons[0].slots[2]);
    }

    /// Two quads one after the other in the cook's array, as the ledges and
    /// kerbs of the city lie (record 152's ledge, triangles 1378757 to
    /// 1378760): each keyed on its own first triangle, its identity what
    /// stands there. Until 2026-12-11 the second keyed on the first's second
    /// half, failed the stale test and was paired afresh at every event, so
    /// its revisits (`0x802084`) never counted: twenty events a frame on one
    /// ledge, lifting a racer onto it.
    #[test]
    fn consecutive_quads_keep_their_own_keys() {
        let mut triangles = road_triangles(0.0, 5.0);
        let mut next = road_triangles(0.5, 5.0);
        for triangle in &mut next {
            for p in &mut triangle.p {
                p[0] += 10.0;
            }
        }
        triangles.extend(next);
        let mut polygons = Vec::new();
        Polygon::collect(&triangles, &[0, 1, 2, 3], &mut polygons);
        assert_eq!(polygons.len(), 2);
        assert_eq!(polygons[0].key, 0);
        assert_eq!(polygons[1].key, 2, "the second quad's own first half");
        for polygon in &polygons {
            let at = &triangles[polygon.key];
            assert_eq!(polygon.identity, [at.p[0], at.p[1]]);
            assert_eq!(polygon.slots[0], at.p[0]);
        }
        // Only the second half among the indices: the quad from its first.
        let mut polygons = Vec::new();
        Polygon::collect(&triangles, &[3], &mut polygons);
        assert_eq!(polygons.len(), 1);
        assert_eq!(polygons[0].key, 2);
        assert_eq!(polygons[0].count, 4);
    }

    /// A car dropped on its roof onto a road of many quads, one after the
    /// other in the array, keeps its pairs from step to step: each keyed on
    /// its own quad's first half, none deleted by the stale test while its
    /// polygon is resident, so no pair is resolved more often in a step
    /// than its revisits allow (`0x802084`).
    #[test]
    fn a_cars_pairs_outlive_the_step() {
        let Some((shape, rigid)) = stock_240sx() else {
            return;
        };
        // A road of eight quads in a row along x, each 4 m long.
        let mut triangles = Vec::new();
        for k in 0..8 {
            let mut quad = road_triangles(0.0, 2.0);
            for triangle in &mut quad {
                for p in &mut triangle.p {
                    p[0] += 4.0 * k as f32 - 14.0;
                }
            }
            triangles.extend(quad);
        }
        let roof = shape
            .raw
            .iter()
            .map(|v| v[2])
            .fold(f32::NEG_INFINITY, f32::max);
        let mut world = ContactWorld::new(shape, rigid);
        let mut body = PortBody {
            origin: [0.0, 0.0, roof + 0.3],
            heading: 0.0,
            pitch: 0.0,
            roll: std::f32::consts::PI,
            yaw_rate: 0.0,
            pitch_rate: 0.0,
            roll_rate: 0.0,
            origin_velocity: [0.0; 3],
            wheels_in_contact: 0,
            previous_contacts: 0,
        };
        let all: Vec<usize> = (0..triangles.len()).collect();
        let dt = 1.0 / 60.0;
        let (mut events, mut most) = (0, 0usize);
        for _ in 0..120 {
            world.begin_step(&body, dt);
            body.origin_velocity[2] -= 9.8 * dt;
            body.origin[2] += body.origin_velocity[2] * dt;
            let out = world.step(&body, &triangles, &mut |_, _, _, out| {
                out.clear();
                out.extend_from_slice(&all);
            });
            events += out.stats.events;
            body = out.body;
            let keys: Vec<usize> = world.pairs.iter().map(|pair| pair.polygon.key).collect();
            assert!(keys.iter().all(|key| key % 2 == 0), "{keys:?}");
            assert!(
                out.stats.events as usize <= keys.len() * MAX_REVISITS as usize,
                "{} events over {} pairs",
                out.stats.events,
                keys.len()
            );
            most = most.max(keys.len());
        }
        assert!(events > 0, "the car meets the road");
        assert!(most > 1, "the roof over more than one quad");
    }

    /// A record out of the world and in again may take another place, so its
    /// triangles take other numbers. A car at rest on it, whose rectangle
    /// asks for nothing new, takes the numbers there are now all the same,
    /// told of the change or not: a racer's and a struck traffic car's
    /// contact is not told, nor one a replay's snapshot puts back
    /// ([`ContactWorld::restore`]). Until 2026-12-26 its polygons kept the
    /// old numbers for as long as it lay still, every pair made of them gone
    /// at the next event, its revisits (`0x802084`) with it: the frame's
    /// twenty events (`0x802080`), every car's, on the one road.
    #[test]
    fn a_car_at_rest_takes_its_roads_new_numbers() {
        let Some((shape, rigid)) = stock_240sx() else {
            return;
        };
        let road = road_triangles(0.0, 40.0);
        // The same road six numbers on, nothing where it was.
        let mut moved = vec![PhysicsTri::inert(); 6];
        moved.extend(road.iter().cloned());
        let roof = shape
            .raw
            .iter()
            .map(|v| v[2])
            .fold(f32::NEG_INFINITY, f32::max);
        let mut world = ContactWorld::new(shape, rigid);
        let mut body = PortBody {
            origin: [0.0, 0.0, roof + 0.05],
            heading: 0.0,
            pitch: 0.0,
            roll: std::f32::consts::PI,
            yaw_rate: 0.0,
            pitch_rate: 0.0,
            roll_rate: 0.0,
            origin_velocity: [0.0; 3],
            wheels_in_contact: 0,
            previous_contacts: 0,
        };
        let dt = 1.0 / 60.0;
        let mut step = |world: &mut ContactWorld, triangles: &[PhysicsTri], first: usize| {
            world.begin_step(&body, dt);
            body.origin_velocity[2] -= 9.8 * dt;
            body.origin[2] += body.origin_velocity[2] * dt;
            let out = world.step(&body, triangles, &mut |_, _, _, out| {
                out.clear();
                out.extend([first, first + 1]);
            });
            body = out.body;
            assert!(out.stats.events <= MAX_REVISITS, "{}", out.stats.line());
            world
                .pairs
                .iter()
                .map(|pair| pair.polygon.key)
                .collect::<Vec<_>>()
        };
        for _ in 0..120 {
            step(&mut world, &road, 0);
        }
        assert_eq!(step(&mut world, &road, 0), vec![0], "it lies on the road");
        let snapshot = world.checkpoint();
        for k in 0..10 {
            assert_eq!(step(&mut world, &moved, 6), vec![6], "step {k}");
        }
        // The snapshot's own numbers are the old ones.
        world.restore(&snapshot);
        for k in 0..10 {
            assert_eq!(step(&mut world, &moved, 6), vec![6], "restored, {k}");
        }
    }

    /// A 240SX dropped onto its roof on a flat road is held by its hull:
    /// after two seconds of steps it rests on the road rather than falling
    /// through it, and a car dropped on its wheels' side is never caught
    /// (the hull's floor stands over the road).
    #[test]
    fn a_car_on_its_roof_is_held_by_the_road() {
        let Some((shape, rigid)) = stock_240sx() else {
            return;
        };
        let triangles = road_triangles(0.0, 40.0);
        let cog = rigid.cog;
        let roof = shape
            .raw
            .iter()
            .map(|v| v[2])
            .fold(f32::NEG_INFINITY, f32::max);
        for roll in [std::f32::consts::PI, std::f32::consts::PI - 0.15, -2.95] {
            let mut world = ContactWorld::new(shape.clone(), rigid);
            // The origin high enough for the roof to start 0.3 m over the road.
            let origin_z = roof + 0.3;
            let mut body = PortBody {
                origin: [0.0, 0.0, origin_z],
                heading: 0.4,
                pitch: 0.05,
                roll,
                yaw_rate: 0.0,
                pitch_rate: 0.0,
                roll_rate: 0.2,
                origin_velocity: [0.0; 3],
                wheels_in_contact: 0,
                previous_contacts: 0,
            };
            let dt = 1.0 / 120.0;
            let mut lowest = f32::INFINITY;
            let mut impulses = 0;
            for _ in 0..240 {
                world.begin_step(&body, dt);
                // Gravity on the centre of gravity, then the step.
                body.origin_velocity[2] -= 9.8 * dt;
                body.origin[2] += body.origin_velocity[2] * dt;
                body.pitch += body.pitch_rate * dt;
                body.roll += body.roll_rate * dt;
                let out = world.step(&body, &triangles, &mut |_, _, _, out| {
                    out.clear();
                    out.extend([0usize, 1]);
                });
                impulses += out.impulses;
                body = out.body;
                let rotation = rotation_matrix(body.heading, body.pitch, body.roll);
                for v in &shape.raw {
                    let world_point = transform(&rotation, *v);
                    lowest = lowest.min(body.origin[2] + world_point[2]);
                }
                let _ = cog;
            }
            assert!(impulses > 0, "roll {roll}: no impulse");
            assert!(lowest > -0.2, "roll {roll}: a hull vertex reached {lowest}");
            assert!(
                body.origin_velocity[2].abs() < 1.5,
                "roll {roll}: still moving at {}",
                body.origin_velocity[2]
            );
        }
    }

    /// The hull lowered onto the road alone: events, none against an
    /// upright face, the face's point kept (`0x5A0160` fails on the road).
    #[test]
    fn the_road_is_a_face_not_a_wall() {
        let Some((shape, rigid)) = stock_240sx() else {
            return;
        };
        let triangles = road_triangles(0.0, 40.0);
        let floor = shape.raw.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let mut world = ContactWorld::new(shape.clone(), rigid);
        let mut body = PortBody {
            origin: [0.0, 0.0, -floor + 0.05],
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
            yaw_rate: 0.0,
            pitch_rate: 0.0,
            roll_rate: 0.0,
            origin_velocity: [0.0, 0.0, -1.0],
            wheels_in_contact: 0,
            previous_contacts: 0,
        };
        let dt = 1.0 / 60.0;
        let mut stats = Stats::default();
        for _ in 0..30 {
            world.begin_step(&body, dt);
            body.origin[2] += body.origin_velocity[2] * dt;
            let out = world.step(&body, &triangles, &mut |_, _, _, out| {
                out.clear();
                out.extend(0..2usize);
            });
            stats.add(&out.stats);
            body = out.body;
        }
        assert!(stats.events > 0);
        assert_eq!(stats.wall_events, 0);
        assert!(stats.face_point.is_some() && stats.wall_point.is_none());
    }

    /// The original's upright faces it does not flag as walls, the pillars
    /// under the freeway's deck (`0x4101`) and the low dividers: a car
    /// driven at one stops at it as at a wall, one coming from behind the
    /// one-sided face goes on through it, a kerb's 10 cm riser passes under
    /// the hull, and the `0x0800` class is met by no car.
    #[test]
    fn an_unflagged_upright_stops_the_car_that_faces_it() {
        let Some((shape, rigid)) = stock_240sx() else {
            return;
        };
        let floor = shape.raw.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let front = shape
            .raw
            .iter()
            .map(|v| v[0])
            .fold(f32::NEG_INFINITY, f32::max);
        // The face at x = 8 looking to -x, driven at from `side` at 20 m/s:
        // how far past it the nose comes and the speed kept.
        let drive = |flags: u16, height: f32, side: f32| {
            let mut triangles = road_triangles(0.0, 40.0);
            for p in [
                [[8.0, -3.0, 0.0], [8.0, 3.0, height], [8.0, 3.0, 0.0]],
                [[8.0, -3.0, 0.0], [8.0, -3.0, height], [8.0, 3.0, height]],
            ] {
                triangles.push(PhysicsTri {
                    p,
                    original_collision: true,
                    collision_flags: flags,
                    ..PhysicsTri::inert()
                });
            }
            let mut world = ContactWorld::new(shape.clone(), rigid);
            let mut body = PortBody {
                origin: [8.0 + side * 8.0, 0.0, -floor + 0.15],
                heading: if side < 0.0 {
                    0.0
                } else {
                    std::f32::consts::PI
                },
                pitch: 0.0,
                roll: 0.0,
                yaw_rate: 0.0,
                pitch_rate: 0.0,
                roll_rate: 0.0,
                origin_velocity: [-20.0 * side, 0.0, 0.0],
                wheels_in_contact: 4,
                previous_contacts: 4,
            };
            let dt = 1.0 / 60.0;
            let mut past = f32::NEG_INFINITY;
            for _ in 0..60 {
                world.begin_step(&body, dt);
                for axis in 0..2 {
                    body.origin[axis] += body.origin_velocity[axis] * dt;
                }
                let out = world.step(&body, &triangles, &mut |_, _, _, out| {
                    out.clear();
                    out.extend(0..4usize);
                });
                body = out.body;
                body.origin_velocity[2] = 0.0;
                past = past.max((8.0 - body.origin[0]) * side + front);
            }
            (past, body.origin_velocity[0] * -side)
        };
        let (past, speed) = drive(0x4101, 5.0, -1.0);
        assert!(past < 0.3 && speed < 2.0, "{past} m past at {speed} m/s");
        let (past, speed) = drive(0x0001, 1.0, -1.0);
        assert!(past < 0.3 && speed < 2.0, "{past} m past at {speed} m/s");
        for (flags, height, side) in [(0x4101, 5.0, 1.0), (0x0010, 0.1, -1.0), (0x0801, 5.0, -1.0)]
        {
            let (past, speed) = drive(flags, height, side);
            assert!(
                past > 5.0 && speed > 19.0,
                "{flags:04X} {height} m from {side}: {past} m past at {speed} m/s"
            );
        }
    }

    /// A racer's cadence (item 180): one contact step a 1/60 s frame after
    /// its mover, the mover carrying the body on at 20 m/s into a wall.
    /// The hull stops at the wall instead of passing through it, and the
    /// body comes away no faster than it went in.
    #[test]
    fn a_racer_driven_into_a_wall_stops_at_it() {
        let Some((shape, rigid)) = stock_240sx() else {
            return;
        };
        let mut triangles = road_triangles(0.0, 40.0);
        let wall_x = 8.0;
        let wall = |p: [P; 3]| PhysicsTri {
            p,
            original_collision: true,
            body_collision: true,
            collision_flags: 0x1001,
            collision_surface: 0,
            ..PhysicsTri::inert()
        };
        // Wound to face the car coming from -x.
        triangles.push(wall([
            [wall_x, -20.0, -1.0],
            [wall_x, 20.0, 4.0],
            [wall_x, 20.0, -1.0],
        ]));
        triangles.push(wall([
            [wall_x, -20.0, -1.0],
            [wall_x, -20.0, 4.0],
            [wall_x, 20.0, 4.0],
        ]));
        let front = shape
            .raw
            .iter()
            .map(|v| v[0])
            .fold(f32::NEG_INFINITY, f32::max);
        let floor = shape.raw.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let mut world = ContactWorld::new(shape.clone(), rigid);
        let mut body = PortBody {
            origin: [0.0, 0.0, -floor + 0.15],
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
            yaw_rate: 0.0,
            pitch_rate: 0.0,
            roll_rate: 0.0,
            origin_velocity: [20.0, 0.0, 0.0],
            wheels_in_contact: 4,
            previous_contacts: 4,
        };
        let dt = 1.0 / 60.0;
        let mut events = 0;
        let mut walls = 0;
        let mut wall_events = 0;
        let mut wall_point = None;
        let mut impulses = 0;
        let mut drained = 0;
        let mut farthest = f32::NEG_INFINITY;
        for _ in 0..90 {
            world.begin_step(&body, dt);
            // The mover's frame: on along its velocity, held off the road.
            for axis in 0..2 {
                body.origin[axis] += body.origin_velocity[axis] * dt;
            }
            let out = world.step(&body, &triangles, &mut |_, _, _, out| {
                out.clear();
                out.extend(0..4usize);
            });
            events += out.stats.events;
            walls += out.stats.wall_hits;
            wall_events += out.stats.wall_events;
            wall_point = out.stats.wall_point.or(wall_point);
            impulses += out.stats.impulses;
            drained += world.take_impacts().len() as u32;
            assert!(world.impacts.is_empty());
            body = out.body;
            body.origin_velocity[2] = 0.0;
            farthest = farthest.max(body.origin[0] + front);
        }
        assert!(walls > 0, "the wall never met ({events} events)");
        assert!(wall_events > 0 && wall_events <= events);
        assert_eq!(drained, impulses, "one impact an impulse");
        assert!(
            (wall_point.unwrap()[0] - wall_x).abs() < 0.5,
            "{wall_point:?}"
        );
        assert!(farthest < wall_x + 0.3, "the nose reached {farthest}");
        let speed = body.origin_velocity[0].hypot(body.origin_velocity[1]);
        assert!(speed <= 20.0, "came away at {speed}");
    }

    /// `0x5B5050`'s stamp: a wall flagged `0x0200` (a barrier, a fence, a
    /// solid wall) strikes the car; one without the flag does not.
    #[test]
    fn a_flagged_wall_stamps_the_car_as_struck() {
        let Some((shape, rigid)) = stock_240sx() else {
            return;
        };
        let floor = shape.raw.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let struck = |flags: u16| {
            let mut triangles = road_triangles(0.0, 40.0);
            let wall = |p: [P; 3]| PhysicsTri {
                p,
                original_collision: true,
                body_collision: true,
                collision_flags: flags,
                collision_surface: 0,
                ..PhysicsTri::inert()
            };
            triangles.push(wall([
                [8.0, -20.0, -1.0],
                [8.0, 20.0, 4.0],
                [8.0, 20.0, -1.0],
            ]));
            triangles.push(wall([
                [8.0, -20.0, -1.0],
                [8.0, -20.0, 4.0],
                [8.0, 20.0, 4.0],
            ]));
            let mut world = ContactWorld::new(shape.clone(), rigid);
            let mut body = PortBody {
                origin: [0.0, 0.0, -floor + 0.15],
                heading: 0.0,
                pitch: 0.0,
                roll: 0.0,
                yaw_rate: 0.0,
                pitch_rate: 0.0,
                roll_rate: 0.0,
                origin_velocity: [20.0, 0.0, 0.0],
                wheels_in_contact: 4,
                previous_contacts: 4,
            };
            let dt = 1.0 / 60.0;
            let (mut struck, mut walls) = (0, 0);
            for _ in 0..60 {
                world.begin_step(&body, dt);
                for axis in 0..2 {
                    body.origin[axis] += body.origin_velocity[axis] * dt;
                }
                let out = world.step(&body, &triangles, &mut |_, _, _, out| {
                    out.clear();
                    out.extend(0..4usize);
                });
                struck += out.stats.struck;
                walls += out.stats.wall_events;
                body = out.body;
                body.origin_velocity[2] = 0.0;
            }
            assert!(walls > 0, "the wall never met");
            struck
        };
        assert!(struck(0x1001 | NO_INTERIOR_FLAG) > 0);
        assert_eq!(struck(0x1001), 0);
    }
}

/// A stress run of the contact for its speed work (ours, item 62): a car's
/// hull and box thrown at speed and spinning through a yard of bumps, kerbs,
/// posts and walls, as a racer meets the world when its contact spikes (runs
/// 0304 to 0316: `world_end` 50 to 241 ms). Every step's body, counts and
/// impacts fold into one checksum, so a change made for speed alone is shown
/// bit for bit the same; the timing is the probe's (`the_yard_run_timed`).
#[cfg(test)]
pub(crate) mod yard {
    use super::*;
    use crate::car_hull::{read_hulls, BodyShape, RigidBody};

    /// FNV-1a over 32-bit words.
    pub struct Fold(pub u64);

    impl Fold {
        pub fn new() -> Self {
            Self(0xcbf2_9ce4_8422_2325)
        }
        pub fn word(&mut self, word: u32) {
            for byte in word.to_le_bytes() {
                self.0 ^= u64::from(byte);
                self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
            }
        }
        pub fn f(&mut self, x: f32) {
            self.word(x.to_bits());
        }
        pub fn p(&mut self, p: P) {
            p.iter().for_each(|&x| self.f(x));
        }
        pub fn option(&mut self, p: Option<P>) {
            match p {
                Some(p) => {
                    self.word(1);
                    self.p(p);
                }
                None => self.word(0),
            }
        }
        pub fn stats(&mut self, s: &Stats) {
            for w in [
                s.candidates,
                s.pairs,
                s.queries,
                s.events,
                s.impulses,
                s.displaced,
                s.guard_failures,
                s.wall_hits,
                s.wall_events,
            ] {
                self.word(w);
            }
            for x in [
                s.max_impulse,
                s.max_displacement,
                s.last_normal_z,
                s.wall_into,
                s.wall_along,
                s.impulse_sum,
                s.slide,
            ] {
                self.f(x);
            }
            self.word(s.last_polygon.map_or(u32::MAX, |k| k as u32));
            self.option(s.last_point);
            self.option(s.direction);
            self.option(s.wall_point);
            self.option(s.face_point);
        }
        pub fn body(&mut self, b: &PortBody) {
            self.p(b.origin);
            for x in [
                b.heading,
                b.pitch,
                b.roll,
                b.yaw_rate,
                b.pitch_rate,
                b.roll_rate,
            ] {
                self.f(x);
            }
            self.p(b.origin_velocity);
        }
    }

    /// The stock 240SX's hull and body, from the install.
    pub fn stock(car: &str, hull: &str) -> Option<(BodyShape, RigidBody)> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let bytes = std::fs::read(format!("../nfsu2/CARS/{car}/GEOMETRY.BIN")).ok()?;
        let hulls = read_hulls(&bytes);
        let hull = hulls.iter().find(|h| h.name == hull)?;
        let body = RigidBody::read(&globalb, car)?;
        Some((BodyShape::new(hull, body.cog), body))
    }

    /// A small linear congruential generator, for the yard's layout.
    struct Lcg(u32);

    impl Lcg {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / (1u32 << 24) as f32
        }
    }

    fn quad(out: &mut Vec<PhysicsTri>, corners: [P; 4], flags: u16, surface: u16, body: bool) {
        let make = |p: [P; 3]| PhysicsTri {
            p,
            original_collision: true,
            body_collision: body,
            collision_flags: flags,
            collision_surface: surface,
            ..PhysicsTri::inert()
        };
        let [a, b, c, e] = corners;
        out.push(make([a, b, c]));
        out.push(make([a, c, e]));
    }

    /// The yard: 2 m quads of bumpy, sloping ground, kerbs, posts (two-sided
    /// walls of group 1) and the yard's four walls.
    pub fn triangles() -> Vec<PhysicsTri> {
        let mut out = Vec::new();
        let height = |x: f32, y: f32| 0.12 * (0.9 * x).sin() * (0.7 * y).cos() + 0.02 * x;
        let mut y = -24.0f32;
        while y < 24.0 {
            let mut x = -24.0f32;
            while x < 24.0 {
                let at = |x: f32, y: f32| [x, y, height(x, y)];
                quad(
                    &mut out,
                    [
                        at(x, y),
                        at(x + 2.0, y),
                        at(x + 2.0, y + 2.0),
                        at(x, y + 2.0),
                    ],
                    0x1001,
                    0,
                    false,
                );
                x += 2.0;
            }
            y += 2.0;
        }
        let mut lcg = Lcg(0x5EED);
        // Kerbs: 0.3 m ramps rising 0.15 m, along x.
        for _ in 0..12 {
            let x = lcg.next() * 36.0 - 18.0;
            let y = lcg.next() * 36.0 - 18.0;
            let z = |x: f32, y: f32| height(x, y);
            quad(
                &mut out,
                [
                    [x, y, z(x, y)],
                    [x + 4.0, y, z(x + 4.0, y)],
                    [x + 4.0, y + 0.3, z(x + 4.0, y) + 0.15],
                    [x, y + 0.3, z(x, y) + 0.15],
                ],
                0x1001,
                0,
                false,
            );
        }
        // Posts: 0.6 m square, 1.5 m tall, four faces each.
        for _ in 0..18 {
            let x = lcg.next() * 36.0 - 18.0;
            let y = lcg.next() * 36.0 - 18.0;
            let z = height(x, y) - 0.2;
            let corners = [[x, y], [x + 0.6, y], [x + 0.6, y + 0.6], [x, y + 0.6]];
            for k in 0..4 {
                let [ax, ay] = corners[k];
                let [bx, by] = corners[(k + 1) % 4];
                quad(
                    &mut out,
                    [
                        [ax, ay, z],
                        [bx, by, z],
                        [bx, by, z + 1.5],
                        [ax, ay, z + 1.5],
                    ],
                    0x1001,
                    1,
                    true,
                );
            }
        }
        // The yard's walls.
        let r = 22.0;
        let corners = [[-r, -r], [r, -r], [r, r], [-r, r]];
        for k in 0..4 {
            let [ax, ay] = corners[k];
            let [bx, by] = corners[(k + 1) % 4];
            quad(
                &mut out,
                [[ax, ay, -2.0], [ax, ay, 3.0], [bx, by, 3.0], [bx, by, -2.0]],
                0x1001,
                1,
                true,
            );
        }
        out
    }

    /// `runs` throws of `steps` 1/30 s steps each through the yard: the
    /// checksum of every step and the counts summed.
    pub fn run(
        shape: &BodyShape,
        rigid: RigidBody,
        triangles: &[PhysicsTri],
        runs: usize,
        steps: usize,
    ) -> (u64, Stats) {
        run_sharing(shape, rigid, triangles, runs, steps, MAX_EVENTS)
    }

    /// [`run`] with the car finding `share` of its frame's events left, the
    /// rest taken by the cars stepped before it.
    pub fn run_sharing(
        shape: &BodyShape,
        rigid: RigidBody,
        triangles: &[PhysicsTri],
        runs: usize,
        steps: usize,
        share: usize,
    ) -> (u64, Stats) {
        run_between(shape, rigid, triangles, runs, steps, share, &|_, _| ())
    }

    /// [`run_sharing`] with `between` called on the car's contact after
    /// each step.
    fn run_between(
        shape: &BodyShape,
        rigid: RigidBody,
        triangles: &[PhysicsTri],
        runs: usize,
        steps: usize,
        share: usize,
        between: &dyn Fn(usize, &mut ContactWorld),
    ) -> (u64, Stats) {
        let bounds: Vec<([f32; 2], [f32; 2])> = triangles
            .iter()
            .map(|t| {
                let lo = [0, 1].map(|k| t.p[0][k].min(t.p[1][k]).min(t.p[2][k]));
                let hi = [0, 1].map(|k| t.p[0][k].max(t.p[1][k]).max(t.p[2][k]));
                (lo, hi)
            })
            .collect();
        let mut gather =
            |low: [f32; 2], high: [f32; 2], _drawn_walls: bool, out: &mut Vec<usize>| {
                for (index, (lo, hi)) in bounds.iter().enumerate() {
                    if lo[0] <= high[0] && low[0] <= hi[0] && lo[1] <= high[1] && low[1] <= hi[1] {
                        out.push(index);
                    }
                }
            };
        let floor = shape.raw.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let mut fold = Fold::new();
        let mut total = Stats::default();
        let mut lcg = Lcg(0xC0FFEE);
        let dt = 1.0 / 30.0;
        for _ in 0..runs {
            let mut world = ContactWorld::new(shape.clone(), rigid);
            let x = lcg.next() * 24.0 - 12.0;
            let y = lcg.next() * 24.0 - 12.0;
            let heading = lcg.next() * std::f32::consts::TAU - std::f32::consts::PI;
            let speed = 18.0 + lcg.next() * 14.0;
            let mut body = PortBody {
                origin: [x, y, -floor + 0.05],
                heading,
                pitch: 0.02,
                roll: lcg.next() * 0.3 - 0.15,
                yaw_rate: lcg.next() * 4.0 - 2.0,
                pitch_rate: 0.0,
                roll_rate: lcg.next() * 1.0 - 0.5,
                origin_velocity: [speed * heading.cos(), speed * heading.sin(), -1.0],
                wheels_in_contact: 4,
                previous_contacts: 4,
            };
            for step in 0..steps {
                world.begin_step(&body, dt);
                body.origin_velocity[2] -= 9.81 * dt;
                for h in 0..3 {
                    body.origin[h] += body.origin_velocity[h] * dt;
                }
                body.heading += body.yaw_rate * dt;
                body.pitch += body.pitch_rate * dt;
                body.roll += body.roll_rate * dt;
                let mut budget = EventBudget::frame();
                budget.left = share;
                let out = world.step_within(&body, triangles, &mut gather, &mut budget);
                assert_eq!(budget.left() + out.stats.events as usize, share);
                fold.body(&out.body);
                fold.word(out.impulses);
                fold.stats(&out.stats);
                for impact in world.take_impacts() {
                    fold.p(impact.local);
                    fold.f(impact.impulse);
                }
                total.add(&out.stats);
                body = out.body;
                // The wheels' count as a racer's swings: the hull and the
                // box both met.
                let wheels = if (step / 10) % 2 == 0 { 4 } else { 0 };
                body.previous_contacts = body.wheels_in_contact;
                body.wheels_in_contact = wheels;
                let out_of_yard = body.origin[0].abs() > 30.0
                    || body.origin[1].abs() > 30.0
                    || body.origin[2] < -10.0
                    || body.origin[2] > 20.0;
                if out_of_yard {
                    body.origin = [0.0, 0.0, -floor + 0.5];
                    body.origin_velocity = [10.0, 0.0, 0.0];
                    world.clear();
                }
                between(step, &mut world);
            }
        }
        (fold.0, total)
    }

    /// A record in or out elsewhere in the city changes nothing of a car's
    /// contact, bit for bit, however often one does; forgetting the contact
    /// there, as the runtime did until 2026-12-26, did.
    #[test]
    fn a_change_of_the_worlds_records_leaves_the_contact_as_it_is() {
        let Some((shape, rigid)) = stock("240SX", "240SX_CV") else {
            return;
        };
        let triangles = triangles();
        let run = |between: &dyn Fn(usize, &mut ContactWorld)| {
            run_between(&shape, rigid, &triangles, 6, 120, MAX_EVENTS, between).0
        };
        let alone = run(&|_, _| ());
        assert_eq!(run(&|_, world| world.world_changed()), alone);
        assert_eq!(
            run(&|step, world| {
                if step % 7 == 3 {
                    world.world_changed()
                }
            }),
            alone
        );
        let forgotten = run(&|step, world| {
            if step % 7 == 3 {
                world.clear()
            }
        });
        assert_ne!(forgotten, alone);
    }

    /// Every result of the yard run as the contact gave it at `135b4fa`
    /// (before item 62's speed work): a change for speed keeps the sum; a
    /// change to what the contact does updates it, with its reason.
    #[test]
    fn the_yard_run_is_bit_for_bit() {
        let Some((shape, rigid)) = stock("240SX", "240SX_CV") else {
            return;
        };
        let triangles = triangles();
        let (sum, stats) = run(&shape, rigid, &triangles, 6, 120);
        println!(
            "yard: checksum {sum:016X} hull {} vertices: {}",
            shape.raw.len(),
            stats.line()
        );
        assert!(
            stats.events > 100 && stats.wall_hits > 0,
            "{}",
            stats.line()
        );
        assert_eq!(sum, YARD_CHECKSUM, "{sum:016X}");
    }

    /// The frame's one list (`0x802080`): a car whose frame has fewer
    /// events left resolves no more than are left, and takes them; with
    /// none left it keeps its pairs and is not moved.
    #[test]
    fn a_frames_events_are_the_whole_worlds() {
        let Some((shape, rigid)) = stock("240SX", "240SX_CV") else {
            return;
        };
        let triangles = triangles();
        let (whole, whole_stats) = run(&shape, rigid, &triangles, 6, 120);
        let (two, two_stats) = run_sharing(&shape, rigid, &triangles, 6, 120, 2);
        let (_, none) = run_sharing(&shape, rigid, &triangles, 6, 120, 0);
        println!(
            "yard with 20, 2 and 0 events a frame: {} {} {} events",
            whole_stats.events, two_stats.events, none.events
        );
        assert_eq!(none.events, 0);
        assert!(two_stats.events > 0 && two_stats.events < whole_stats.events);
        assert_ne!(two, whole);
    }

    /// `cars` cars thrown through the yard together, `steps` 1/30 s frames,
    /// their contact [`step_together`] with `budget` events a frame, the
    /// opens on threads when `threaded`: the checksum of every car's every
    /// step, and the events resolved each frame at most.
    fn run_together(
        shape: &BodyShape,
        rigid: RigidBody,
        triangles: &[PhysicsTri],
        cars: usize,
        steps: usize,
        budget: usize,
        threaded: bool,
    ) -> (u64, Stats, u32) {
        let bounds: Vec<([f32; 2], [f32; 2])> = triangles
            .iter()
            .map(|t| {
                let lo = [0, 1].map(|k| t.p[0][k].min(t.p[1][k]).min(t.p[2][k]));
                let hi = [0, 1].map(|k| t.p[0][k].max(t.p[1][k]).max(t.p[2][k]));
                (lo, hi)
            })
            .collect();
        let gather = |low: [f32; 2], high: [f32; 2], _drawn_walls: bool, out: &mut Vec<usize>| {
            for (index, (lo, hi)) in bounds.iter().enumerate() {
                if lo[0] <= high[0] && low[0] <= hi[0] && lo[1] <= high[1] && low[1] <= hi[1] {
                    out.push(index);
                }
            }
        };
        let serial = |count: usize, task: &(dyn Fn(usize) + Sync)| (0..count).for_each(task);
        let threads = |count: usize, task: &(dyn Fn(usize) + Sync)| {
            std::thread::scope(|scope| {
                for k in 0..count {
                    scope.spawn(move || task(k));
                }
            });
        };
        let floor = shape.raw.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let mut lcg = Lcg(0xC0FFEE);
        let mut worlds: Vec<ContactWorld> = (0..cars)
            .map(|_| ContactWorld::new(shape.clone(), rigid))
            .collect();
        let mut bodies: Vec<PortBody> = (0..cars)
            .map(|_| {
                let x = lcg.next() * 24.0 - 12.0;
                let y = lcg.next() * 24.0 - 12.0;
                let heading = lcg.next() * std::f32::consts::TAU - std::f32::consts::PI;
                let speed = 18.0 + lcg.next() * 14.0;
                PortBody {
                    origin: [x, y, -floor + 0.05],
                    heading,
                    pitch: 0.02,
                    roll: lcg.next() * 0.3 - 0.15,
                    yaw_rate: lcg.next() * 4.0 - 2.0,
                    pitch_rate: 0.0,
                    roll_rate: lcg.next() * 1.0 - 0.5,
                    origin_velocity: [speed * heading.cos(), speed * heading.sin(), -1.0],
                    wheels_in_contact: 4,
                    previous_contacts: 4,
                }
            })
            .collect();
        let dt = 1.0 / 30.0;
        let mut fold = Fold::new();
        let mut total = Stats::default();
        let mut most = 0u32;
        for step in 0..steps {
            for (world, body) in worlds.iter_mut().zip(bodies.iter_mut()) {
                world.begin_step(body, dt);
                body.origin_velocity[2] -= 9.81 * dt;
                for h in 0..3 {
                    body.origin[h] += body.origin_velocity[h] * dt;
                }
                body.heading += body.yaw_rate * dt;
                body.pitch += body.pitch_rate * dt;
                body.roll += body.roll_rate * dt;
            }
            let mut frame = EventBudget::frame();
            frame.left = budget;
            let outs = {
                let mut turn: Vec<(&mut ContactWorld, PortBody)> =
                    worlds.iter_mut().zip(bodies.iter().copied()).collect();
                if threaded {
                    step_together(&mut turn, triangles, &gather, &mut frame, &threads)
                } else {
                    step_together(&mut turn, triangles, &gather, &mut frame, &serial)
                }
            };
            let mut events = 0;
            for ((world, body), out) in worlds.iter_mut().zip(bodies.iter_mut()).zip(outs) {
                fold.body(&out.body);
                fold.word(out.impulses);
                fold.stats(&out.stats);
                for impact in world.take_impacts() {
                    fold.p(impact.local);
                    fold.f(impact.impulse);
                }
                events += out.stats.events;
                total.add(&out.stats);
                *body = out.body;
                body.previous_contacts = body.wheels_in_contact;
                body.wheels_in_contact = if (step / 10) % 2 == 0 { 4 } else { 0 };
                if body.origin[0].abs() > 30.0
                    || body.origin[1].abs() > 30.0
                    || body.origin[2] < -10.0
                    || body.origin[2] > 20.0
                {
                    body.origin = [0.0, 0.0, -floor + 0.5];
                    body.origin_velocity = [10.0, 0.0, 0.0];
                    world.clear();
                }
            }
            most = most.max(events);
        }
        (fold.0, total, most)
    }

    /// The world's one list for several cars (`0x5FFA50`): one car alone
    /// is the yard's run bit for bit; with fewer events a frame than the
    /// cars want, no frame resolves more; the opens on threads give the
    /// serial run's every bit.
    #[test]
    fn cars_together_take_the_worlds_list() {
        let Some((shape, rigid)) = stock("240SX", "240SX_CV") else {
            return;
        };
        let triangles = triangles();
        let (alone, _, _) = run_together(&shape, rigid, &triangles, 1, 120, MAX_EVENTS, false);
        let (single, _) = run(&shape, rigid, &triangles, 1, 120);
        assert_eq!(alone, single, "{alone:016X} {single:016X}");
        let (plenty, plenty_stats, _) =
            run_together(&shape, rigid, &triangles, 4, 120, 4 * MAX_EVENTS, false);
        let (six, six_stats, most) = run_together(&shape, rigid, &triangles, 4, 120, 6, false);
        let (six_threaded, _, _) = run_together(&shape, rigid, &triangles, 4, 120, 6, true);
        let (twenty, twenty_stats, twenty_most) =
            run_together(&shape, rigid, &triangles, 4, 120, MAX_EVENTS, false);
        let (twenty_threaded, _, _) =
            run_together(&shape, rigid, &triangles, 4, 120, MAX_EVENTS, true);
        println!(
            "yard, four cars: {} events at eighty a frame, {} at twenty a frame (at most {twenty_most}), {} at six (at most {most}); twenty {twenty:016X} threaded {twenty_threaded:016X}",
            plenty_stats.events, twenty_stats.events, six_stats.events
        );
        assert!(most <= 6 && twenty_most as usize <= MAX_EVENTS);
        assert!(six_stats.events < plenty_stats.events);
        assert_ne!(plenty, six);
        // The opens on threads, the serial run's every bit.
        assert_eq!(six_threaded, six);
        assert_eq!(twenty_threaded, twenty);
    }

    /// The yard run timed (ours): `cargo +nightly test --release --bin
    /// pcdrive yard_run_timed -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn the_yard_run_timed() {
        let Some((shape, rigid)) = stock("240SX", "240SX_CV") else {
            return;
        };
        let triangles = triangles();
        let started = std::time::Instant::now();
        let mut queries = 0;
        let mut steps = 0;
        for _ in 0..5 {
            let (_, stats) = run(&shape, rigid, &triangles, 6, 120);
            queries += stats.queries;
            steps += 6 * 120;
        }
        let elapsed = started.elapsed().as_secs_f64();
        println!(
            "yard timed: {steps} steps in {:.1} ms, {:.1} us a step, {queries} queries, {:.2} us a query",
            elapsed * 1000.0,
            elapsed * 1e6 / f64::from(steps),
            elapsed * 1e6 / f64::from(queries)
        );
    }

    /// The yard's sum. 2026-12-11: moved by two fixes to the original's
    /// order, nothing tuned: a quad keyed on its own first triangle (the
    /// stale test had dropped its pair each step, so `[0x802084]`'s two
    /// revisits never held), and the event list in `0x43BEE0`'s order, the
    /// earliest contact first ([`insert_event`]).
    pub const YARD_CHECKSUM: u64 = 0x4CC3_DF9F_17F6_21B1;

    /// The original's fence (`0x34134`, flags `0x1614`: `a a b b`, extruded)
    /// as the cook stands it, a band on the ground beside it: collected as
    /// the original's polygon, `a- a+ b+ b-` (`0x5D7F10`), its normal left
    /// of `a -> b`, where the band's own order gave two corners twice and
    /// the polygon was dropped (no car met a fence, 2026-10-03 to
    /// 2026-12-11; the racers' sweep's off-every-polygon resets).
    #[test]
    fn the_cooks_fence_band_is_the_originals_extruded_polygon() {
        let (a, b) = ([10.0f32, 5.0f32], [14.0f32, 8.0f32]);
        let fence = crate::world_collision::CollisionPolygon {
            surface: 0x5F00,
            flags: 0x1614,
            material: 0,
            unknown: 0xFFFF,
            vertices: [
                [a[0], a[1], -4064.0],
                [a[0], a[1], 4064.0],
                [b[0], b[1], 4064.0],
                [b[0], b[1], -4064.0],
            ],
        };
        let walls = crate::original_barriers::fence_walls(&fence, &|_| vec![1.0]);
        assert_eq!(walls.len(), 1);
        let triangles: Vec<PhysicsTri> = walls[0]
            .iter()
            .map(|&p| PhysicsTri {
                p,
                original_collision: true,
                body_collision: true,
                collision_flags: fence.flags,
                collision_surface: fence.surface,
                ..PhysicsTri::inert()
            })
            .collect();
        let mut polygons = Vec::new();
        Polygon::collect(&triangles, &[0, 1], &mut polygons);
        assert_eq!(polygons.len(), 1, "the band is one polygon, not dropped");
        let polygon = &polygons[0];
        assert_eq!(polygon.count, 4);
        let expected = [
            [a[0], a[1], -2048.0],
            [a[0], a[1], 2048.0],
            [b[0], b[1], 2048.0],
            [b[0], b[1], -2048.0],
        ];
        assert_eq!(polygon.slots, expected);
        // Left of a -> b, as the original's own slots give it.
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        let left = [-d[1] / length, d[0] / length];
        assert!(
            (polygon.normal[0] - left[0]).abs() < 1e-5,
            "{:?}",
            polygon.normal
        );
        assert!(
            (polygon.normal[1] - left[1]).abs() < 1e-5,
            "{:?}",
            polygon.normal
        );
        assert!(polygon.normal[2].abs() < 1e-5);
        // The band's own triangle stands at its key while it is resident,
        // so the stale test keeps the fence's pair (`0x592E60`).
        assert_eq!(polygon.identity, [triangles[0].p[0], triangles[0].p[1]]);
    }
}
