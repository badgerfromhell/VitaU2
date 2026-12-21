//! The Jump Camera's placement and view (item 56, research note N9 steps 5 and
//! 6, `n9_camera_spec.json`; `0x5F1FD0`, `0x41CE90`, `0x403DF0`, `0x573140`
//! through `0x573480`, `0x44BEA0`, `0x44C350`, `0x444CF0`, `0x4440D0`,
//! `0x5BA8B0`, `0x5BA9A0`).
//!
//! The camera `0x44BEA0` makes is an actual kind 7, whatever the request
//! (15 or 16); the chase camera it replaces is kept (`jump_flow::retain`).
//! The factory places its two points from the route:
//!
//! - **Request 15** takes the route element near the end of the recorded
//!   segment (`end - 2`) and two candidates across it, one lane width past
//!   each edge; it picks by the sign of the car's velocity against each
//!   (ties to A), validates by a chain of 2D segment intersections
//!   (`0x41CE90`: every element's two transverse endpoints against the car
//!   to eye segment) and on failure flips once without testing again. The
//!   eye and the far point gain one in Z, the eye going to the ground plus
//!   one only if the queried ground is strictly higher. An obstruction
//!   between the car and the eye (`0x5E7ED0`) makes the factory build the
//!   ordinary chase (`0x451660`) instead.
//! - **Request 16** keeps the far point's XY, takes the greater of its Z and
//!   the car's present Z (the ground plus one only if the ground is above),
//!   puts both eye points at the same place and negates the framing; its 32
//!   field-of-view samples fall from 20 by a quarter each.
//!
//! The view (`0x44C350`) is animated by the car's progress along the route,
//! not by time: position and field of view are Catmull-Rom splines
//! (`0x573480`) at the fraction the progress gives; the field of view word is
//! the first coordinate times `182.0444` truncated to 16 bits; the camera
//! looks from the eye at the car, the target moved sideways and up by the
//! tangent of half the field of view times the framing and the distance. A
//! filter of zero coefficients keeps the bias at zero. The up vector is the
//! zero-roll rotation (the polynomial `cos 0` is not exactly 1).
//!
//! The route points, widths, ground height and the ray are the settled R4
//! and collision queries' answers; here they are inputs.

use crate::ai_driver::sine16;
use crate::jump_trigger::{cross, norm_to};

/// Constants: the parallel threshold of the segment test (`0x78435C`), the
/// field of view's word scale and the fraction scale (`0x787D8C`,
/// `0x787D90`), the field of view's samples (`0x8020B8`, `0x8020BC`), the
/// view's half bound (`0x7870E8`) and the far plane.
pub const PARALLEL: f32 = 0.001_000_000_047_497_451_3;
pub const FOV_WORD_SCALE: f32 = 182.044_448_852_539_06;
pub const FOV_FRACTION_SCALE: f32 = 31.0;
pub const FOV_START: f32 = 20.0;
pub const FOV_STEP: f32 = 0.25;
pub const FOV_SAMPLES: usize = 32;
pub const VIEW_NEAR: f32 = 0.5;
pub const VIEW_FAR: f32 = 10_000.0;
/// The framing: vertical 0.2, horizontal 0.4 (sign by the side).
pub const FRAMING_VERTICAL: f32 = 0.200_000_002_980_232_24;
pub const FRAMING_HORIZONTAL: f32 = 0.400_000_005_960_464_5;

type V3 = [f32; 3];

fn f(x: f64) -> f32 {
    x as f32
}

/// A spline evaluation (`0x573480` with `0x5733A0`, mode 0: the index and
/// each control point's index clamped to the points).
#[derive(Clone, Debug, PartialEq)]
pub struct Spline {
    pub point: V3,
    pub weights: [f32; 4],
    pub indices: [usize; 4],
    pub floor: i64,
}

pub fn spline(points: &[V3], index: f32) -> Spline {
    let floor = f64::from(index).floor();
    let u = f64::from(index) - floor;
    let (u2, u3) = (u * u, u * u * u);
    let weights = [
        f(((u2 + u2) - u3 - u) * 0.5),
        f((3.0 * u3 - 5.0 * u2 + 2.0) * 0.5),
        f((4.0 * u2 - 3.0 * u3 + u) * 0.5),
        f((u3 - u2) * 0.5),
    ];
    let last = points.len() as i64 - 1;
    let indices: [usize; 4] =
        std::array::from_fn(|k| (floor as i64 + k as i64 - 1).clamp(0, last) as usize);
    let mut point = points[indices[0]].map(|v| f(f64::from(v) * f64::from(weights[0])));
    for k in 1..4 {
        let v = points[indices[k]];
        point = [
            f(f64::from(point[0]) + f64::from(v[0]) * f64::from(weights[k])),
            f(f64::from(point[1]) + f64::from(v[1]) * f64::from(weights[k])),
            f(f64::from(point[2]) + f64::from(v[2]) * f64::from(weights[k])),
        ];
    }
    Spline {
        point,
        weights,
        indices,
        floor: floor as i64,
    }
}

/// `0x403DF0`'s 2D segment intersection: the first parameter stored as a
/// float, the second kept wide; parallel under the threshold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intersection {
    pub hit: bool,
    pub parallel: bool,
    pub t: Option<f64>,
    pub u: Option<f64>,
}

pub fn intersection(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> Intersection {
    let w = |v: f32| f64::from(v);
    let dx = w(d[0]) - w(c[0]);
    let dy = f64::from(f(w(d[1]) - w(c[1])));
    let px = w(a[0]) - w(c[0]);
    let py = w(a[1]) - w(c[1]);
    let n1 = f64::from(f(py * dx - dy * px));
    let ax = f64::from(f(w(b[0]) - w(a[0])));
    let ay = f64::from(f(w(b[1]) - w(a[1])));
    let n2 = f64::from(f(ax * py - ay * px));
    let den = ax * dy - ay * dx;
    if den.abs() < f64::from(PARALLEL) {
        return Intersection {
            hit: false,
            parallel: true,
            t: None,
            u: None,
        };
    }
    let t = f64::from(f(n1 / den));
    let u = n2 / den;
    Intersection {
        hit: (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u),
        parallel: false,
        t: Some(t),
        u: Some(u),
    }
}

/// One element's transverse endpoints (`0x4122C0`, lane 0), in XY.
pub type Section = ([f32; 2], [f32; 2]);

/// `0x41CE90`: every element from `start` to `end` inclusive must cross the
/// car-to-eye segment. An invalid or reversed range fails.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub hit: bool,
    pub tests: Vec<(usize, Intersection)>,
}

pub fn route_chain(
    car: [f32; 2],
    eye: [f32; 2],
    sections: &[Section],
    start: i64,
    end: i64,
) -> Chain {
    if start < 0 || end < 0 || start > end {
        return Chain {
            hit: false,
            tests: Vec::new(),
        };
    }
    let mut tests = Vec::new();
    for i in start..=end {
        let Some(&(a, b)) = sections.get(i as usize) else {
            return Chain { hit: false, tests };
        };
        let test = intersection(a, b, car, eye);
        tests.push((i as usize, test));
        if !test.hit {
            return Chain { hit: false, tests };
        }
    }
    Chain { hit: true, tests }
}

/// `0x5F26CC`: a candidate's dot with the velocity; Y stays wide, X and Z are
/// stored first.
fn candidate_dot(point: V3, car: V3, velocity: V3) -> f64 {
    let x = f64::from(f(f64::from(point[0]) - f64::from(car[0])));
    let y = f64::from(point[1]) - f64::from(car[1]);
    let z = f64::from(f(f64::from(point[2]) - f64::from(car[2])));
    ((z * f64::from(velocity[2])) + y * f64::from(velocity[1])) + x * f64::from(velocity[0])
}

/// A placement: the eye, the far point and the framing, as the factory
/// leaves them.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub eye: V3,
    pub far: V3,
    /// Request 15's side, `true` for A.
    pub side_a: bool,
    pub horizontal: f32,
    pub vertical: f32,
    pub initial_dot: [f64; 2],
    pub validation: Option<Chain>,
    /// 7 unless the ray hit, which builds the chase (1) instead.
    pub actual_kind: u8,
    pub request: u32,
    pub fov_points: Vec<V3>,
}

/// Request 15's inputs (prepared by R4 and the collision queries).
pub struct Request15<'a> {
    pub car: V3,
    pub velocity: V3,
    pub near_a: V3,
    pub near_b: V3,
    pub far_a: V3,
    pub far_b: V3,
    pub sections: &'a [Section],
    pub start: i64,
    pub end: i64,
    pub ground: f32,
    pub ray_hit: bool,
}

/// The ordinary jump field of view: 32 samples at 20.
pub fn fov_points_normal() -> Vec<V3> {
    vec![[FOV_START, 0.0, 0.0]; FOV_SAMPLES]
}

/// Request 16's: 20 falling a quarter each.
pub fn fov_points_phase16() -> Vec<V3> {
    (0..FOV_SAMPLES)
        .map(|i| {
            [
                f(f64::from(FOV_START) - f64::from(FOV_STEP) * i as f64),
                0.0,
                0.0,
            ]
        })
        .collect()
}

pub fn place15(r: &Request15) -> Placement {
    let a = candidate_dot(r.near_a, r.car, r.velocity);
    let b = candidate_dot(r.near_b, r.car, r.velocity);
    let mut side_a = a <= b;
    let near = if side_a { r.near_a } else { r.near_b };
    let validation = route_chain(
        [r.car[0], r.car[1]],
        [near[0], near[1]],
        r.sections,
        r.start,
        r.end - 1,
    );
    if !validation.hit {
        side_a = !side_a;
    }
    let mut eye = if side_a { r.near_a } else { r.near_b };
    let mut far = if side_a { r.far_b } else { r.far_a };
    eye[2] = f(f64::from(eye[2]) + 1.0);
    far[2] = f(f64::from(far[2]) + 1.0);
    if f64::from(r.ground) > f64::from(eye[2]) {
        eye[2] = f(f64::from(r.ground) + 1.0);
    }
    Placement {
        eye,
        far,
        side_a,
        horizontal: if side_a {
            -FRAMING_HORIZONTAL
        } else {
            FRAMING_HORIZONTAL
        },
        vertical: FRAMING_VERTICAL,
        initial_dot: [a, b],
        validation: Some(validation),
        actual_kind: if r.ray_hit { 1 } else { 7 },
        request: 15,
        fov_points: fov_points_normal(),
    }
}

/// Request 16: the far point's XY and the greater of its Z and the car's, the
/// ground plus one only when the ground is above; the framing negated.
pub fn place16(
    far: V3,
    current_z: f32,
    ground: f32,
    old_horizontal: f32,
    ray_hit: bool,
) -> Placement {
    let mut z = f64::from(far[2]).max(f64::from(current_z));
    if f64::from(ground) > z {
        z = f64::from(ground) + 1.0;
    }
    let eye = [far[0], far[1], f(z)];
    Placement {
        eye,
        far: eye,
        side_a: false,
        horizontal: -old_horizontal,
        vertical: FRAMING_VERTICAL,
        initial_dot: [0.0; 2],
        validation: None,
        actual_kind: if ray_hit { 1 } else { 7 },
        request: 16,
        fov_points: fov_points_phase16(),
    }
}

/// `0x44C350`'s fractions: the progress against the animation's bounds,
/// clamped to 0 and 1; the position's is stored as a float first.
pub fn animation(progress: f32, origin: f32, end: f32, stored: bool) -> f64 {
    let mut r = (f64::from(progress) - f64::from(origin)) / (f64::from(end) - f64::from(origin));
    if stored {
        r = f64::from(r as f32);
    }
    r.clamp(0.0, 1.0)
}

/// The 164 bytes the factory copies from the player (`+268`), by the fields
/// the view reads (`0x44BEA0`, `0x5F23xx..0x5F2604`). The bytes at `+A0`
/// are allocated and never read by this update: not a zero default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// `+0C`, `+10`: the field of view's animation bounds.
    pub fov_origin: f32,
    pub fov_end: f32,
    /// `+28`, `+2C`: the position's.
    pub position_origin: f32,
    pub position_end: f32,
    /// `+20`.
    pub one: f32,
    pub near: f32,
    pub far: f32,
    /// `+50`: the position spline's point count.
    pub position_count: u32,
    pub vertical: f32,
    pub horizontal: f32,
}

impl Params {
    /// The ordinary route animation: 0 at the start of the recorded segment
    /// to 1 at its end.
    pub fn normal(horizontal: f32) -> Self {
        Self {
            fov_origin: 0.0,
            fov_end: 1.0,
            position_origin: 0.0,
            position_end: 1.0,
            one: 1.0,
            near: VIEW_NEAR,
            far: VIEW_FAR,
            position_count: 2,
            vertical: FRAMING_VERTICAL,
            horizontal,
        }
    }

    /// The movie branch (`88F2BE`): the car's progress at both origins and the
    /// projected end point's at both ends.
    pub fn movie(horizontal: f32, current: f32, projected_end: f32) -> Self {
        Self {
            fov_origin: current,
            fov_end: projected_end,
            position_origin: current,
            position_end: projected_end,
            ..Self::normal(horizontal)
        }
    }
}

/// `0x444CF0`: the filter's step; the X velocity product stays wide, the
/// others are stored.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub output: V3,
    pub velocity: V3,
    pub bias: V3,
}

pub fn filter_step(bias: V3, velocity: V3, k60: f32, k64: f32) -> Filter {
    let mut output = [0.0f32; 3];
    for j in 0..3 {
        let mut v = f64::from(k64) * f64::from(velocity[j]);
        if j != 0 {
            v = f64::from(f(v));
        }
        let p = f64::from(f(f64::from(k60) * f64::from(bias[j])));
        output[j] = f(p + v);
    }
    let velocity = [0, 1, 2].map(|j| f(f64::from(velocity[j]) - f64::from(output[j])));
    let bias = [0, 1, 2].map(|j| f(f64::from(bias[j]) + f64::from(velocity[j])));
    Filter {
        output,
        velocity,
        bias,
    }
}

/// `0x4440D0`, `0x5BA8B0` and `0x5BA9A0`: the zero-roll view basis from the
/// eye to the target, and the 16 floats of the matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct Basis {
    pub up: V3,
    pub right: V3,
    pub up_normal: V3,
    pub direction: V3,
    pub matrix: [f32; 16],
}

pub fn basis(eye: V3, target: V3) -> Basis {
    let direction = norm_to(
        [0, 1, 2].map(|j| f(f64::from(target[j]) - f64::from(eye[j]))),
        1.0,
    );
    let (x, y, z) = (
        f64::from(direction[0]),
        f64::from(direction[1]),
        f64::from(direction[2]),
    );
    let c = f64::from(f(sine16(0x4000)));
    let s = f64::from(f(sine16(0)));
    let q = 1.0 - c;
    let up = [f(x * z * q - y * s), f(y * z * q + x * s), f(c + z * z * q)];
    let right = cross(up.map(|v| -v), direction);
    let up_normal = cross(direction, right);
    let right = norm_to(right, 1.0);
    let up_normal = norm_to(up_normal, 1.0);
    let rows = [right, up_normal, direction];
    let mut matrix = [0.0f32; 16];
    for i in 0..3 {
        for j in 0..3 {
            matrix[i * 4 + j] = rows[j][i];
        }
    }
    for (k, row) in rows.iter().enumerate() {
        matrix[12 + k] = f(((-f64::from(eye[2]) * f64::from(row[2]))
            + (-f64::from(eye[1]) * f64::from(row[1])))
            + (-f64::from(eye[0]) * f64::from(row[0])));
    }
    matrix[15] = 1.0;
    Basis {
        up,
        right,
        up_normal,
        direction,
        matrix,
    }
}

/// What the view reads each frame.
pub struct ViewInputs<'a> {
    pub points: &'a [V3],
    pub fov_points: &'a [V3],
    /// The car's progress along the route (`car + 8F8`).
    pub progress: f32,
    pub car: V3,
    pub horizontal: f32,
    pub vertical: f32,
    pub origin: f32,
    pub end: f32,
    /// The car's translation offset (`+D78`), zero for the jump.
    pub translation: V3,
    pub bias: V3,
    pub velocity: V3,
    pub k60: f32,
    pub k64: f32,
}

impl<'a> ViewInputs<'a> {
    pub fn new(
        points: &'a [V3],
        fov_points: &'a [V3],
        progress: f32,
        car: V3,
        horizontal: f32,
    ) -> Self {
        Self {
            points,
            fov_points,
            progress,
            car,
            horizontal,
            vertical: FRAMING_VERTICAL,
            origin: 0.0,
            end: 1.0,
            translation: [0.0; 3],
            bias: [0.0; 3],
            velocity: [0.0; 3],
            k60: 0.0,
            k64: 0.0,
        }
    }
}

/// The view `0x44C350` builds.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub eye: V3,
    pub eye_spline: Spline,
    pub fov_spline: Spline,
    pub fov_word: u16,
    pub half_word: u16,
    pub tangent: f64,
    pub distance_clamped: f32,
    pub target: V3,
    pub filter: Filter,
    /// The view's `+B0` (the eye's distance), `+BC` (0.5), the far plane.
    pub distance: f32,
    pub basis: Basis,
}

pub fn view(i: &ViewInputs) -> View {
    let r = animation(i.progress, i.origin, i.end, true);
    let eye_spline = spline(i.points, r as f32);
    let eye = eye_spline.point;
    let r_fov = animation(i.progress, i.origin, i.end, false);
    let fov_spline = spline(i.fov_points, f(r_fov * f64::from(FOV_FRACTION_SCALE)));
    let word = ((f64::from(fov_spline.point[0]) * f64::from(FOV_WORD_SCALE)).trunc() as i64
        & 0xFFFF) as u16;
    let half = word >> 1;
    let tangent = f64::from(f(sine16(i64::from(half)))) / sine16(i64::from(half) + 0x4000);
    let dx = f64::from(f(f64::from(eye[0]) - f64::from(i.car[0])));
    let dy = f64::from(eye[1]) - f64::from(i.car[1]);
    let dz = f64::from(eye[2]) - f64::from(i.car[2]);
    let distance = f(((dz * dz + dy * dy) + dx * dx).sqrt()).max(1.0);
    let rel = [0, 1, 2].map(|j| f(f64::from(eye[j]) - f64::from(i.car[j])));
    let u = rel.map(|v| f(f64::from(v) / f64::from(distance)));
    let side = cross(u, [0.0, 0.0, 1.0]);
    let h = f((tangent * f64::from(i.horizontal)) * f64::from(distance));
    let mut target = [
        f(f64::from(i.car[0]) + f64::from(side[0]) * f64::from(h)),
        f(f64::from(i.car[1]) + f64::from(side[1]) * f64::from(h)),
        f((tangent * f64::from(i.vertical)) * f64::from(distance) + f64::from(i.car[2])),
    ];
    target = [0, 1, 2].map(|j| f(f64::from(target[j]) + f64::from(i.translation[j])));
    let mut direction = norm_to(
        [0, 1, 2].map(|j| f(f64::from(target[j]) - f64::from(eye[j]))),
        1.0,
    );
    let filter = filter_step(i.bias, i.velocity, i.k60, i.k64);
    direction = [0, 1, 2].map(|j| f(f64::from(direction[j]) + f64::from(filter.bias[j])));
    let target = [0, 1, 2].map(|j| f(f64::from(eye[j]) + f64::from(direction[j])));
    let actual = f([0, 1, 2]
        .iter()
        .map(|&j| (f64::from(eye[j]) - f64::from(i.car[j])).powi(2))
        .sum::<f64>()
        .sqrt());
    View {
        eye,
        eye_spline,
        fov_spline,
        fov_word: word,
        half_word: half,
        tangent,
        distance_clamped: distance,
        target,
        filter,
        distance: actual,
        basis: basis(eye, target),
    }
}
