//! The original's closest-point solver between two convex shapes, as its
//! car-against-track contact runs it (research note O1c): the track polygon's
//! prism (`0x5A1A90`) with its support and getter (`0x5A2060`, `0x5A2010`),
//! the closest-simplex reduction over at most four points a side
//! (`0x595040`) and the witness iteration that drives it from a cold or a
//! warm start (`0x5B3390`).
//!
//! Every branch follows the research's instruction-level reading
//! (`tools/research-open/OPEN.md`, O1c) and its vectors: the sum orders of
//! each dot product, which values are stored `f32` and which stay on the
//! x87 stack (`f64` here), strict against inclusive comparisons, and the
//! saved-candidate restore. A zero return means the shapes overlap and
//! leaves the closest slots as last written: the original has no
//! penetration depth, and none is invented here.

use crate::car_hull::{transform, BodyShape, BoxShape, Mat, Support};

/// `0x7A192C`: the squared gap at or under which a witness returns zero.
pub const SQUARED_CUTOFF: f32 = 1.0e-5;
/// `0x7A1D40`: the determinant under which two edges are parallel.
pub const PARALLEL_DETERMINANT: f64 = 1.000_000_013_351_432e-10;
/// `0x7A206C`: the track support's initial best.
pub const TRACK_SENTINEL: f32 = -9.160_000_137_128_778e36;
/// `0x7A1878`: the thickness of a track polygon's prism, metres.
pub const TRACK_THICKNESS: f32 = 1.0;
/// `0x5A1A90`: two slots within this of each other make a triangle.
pub const SLOT_TOLERANCE: f32 = 0.001;

type P = [f32; 3];

/// At most four values held inline: a side of the simplex (`0x595040` and
/// `0x5B3390` keep four slots a side) and its retained indices. Ours: the
/// port held each in a `Vec`, a heap call each, and the racers' contact made
/// about 24 of them a witness query (item 62; the yard run, 1.8 million
/// over 720 steps), each through newlib's one lock on the Vita. Only the
/// first `len` slots are the value: equality and `Debug` read those alone.
#[derive(Clone, Copy)]
pub struct Four<T: Copy + Default> {
    len: u8,
    items: [T; 4],
}

impl<T: Copy + Default> Default for Four<T> {
    fn default() -> Self {
        Self {
            len: 0,
            items: [T::default(); 4],
        }
    }
}

impl<T: Copy + Default> Four<T> {
    /// One value.
    pub fn one(value: T) -> Self {
        let mut four = Self::default();
        four.push(value);
        four
    }

    /// The values of `slice`, at most four.
    pub fn from_slice(slice: &[T]) -> Self {
        slice.iter().copied().collect()
    }

    /// `value` added; a fifth is the same fault the simplex's own bounds
    /// make (`closest_simplex` asserts at most four a side).
    pub fn push(&mut self, value: T) {
        assert!(self.len < 4, "a simplex side holds at most four");
        self.items[usize::from(self.len)] = value;
        self.len += 1;
    }
}

impl<T: Copy + Default> std::ops::Deref for Four<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.items[..usize::from(self.len)]
    }
}

impl<T: Copy + Default> FromIterator<T> for Four<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut four = Self::default();
        for value in iter {
            four.push(value);
        }
        four
    }
}

impl<'a, T: Copy + Default> IntoIterator for &'a Four<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<T: Copy + Default + PartialEq> PartialEq for Four<T> {
    fn eq(&self, other: &Self) -> bool {
        self[..] == other[..]
    }
}

impl<T: Copy + Default + std::fmt::Debug> std::fmt::Debug for Four<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// `a - b`, each lane stored f32 (the research's `difference`).
pub fn difference(a: P, b: P) -> P {
    std::array::from_fn(|axis| (d(a[axis]) - d(b[axis])) as f32)
}

/// `0x43D1E0`: the cross product, each lane stored f32.
pub fn cross(a: P, b: P) -> P {
    let a = a.map(d);
    let b = b.map(d);
    [
        (a[1] * b[2] - a[2] * b[1]) as f32,
        (a[2] * b[0] - a[0] * b[2]) as f32,
        (a[0] * b[1] - a[1] * b[0]) as f32,
    ]
}

/// The dot product summed in `order`, kept extended.
pub fn dot(a: P, b: P, order: [usize; 3]) -> f64 {
    let p: [f64; 3] = std::array::from_fn(|axis| d(a[axis]) * d(b[axis]));
    (p[order[0]] + p[order[1]]) + p[order[2]]
}

/// The instruction order most dot products take, x + z + y.
pub const XZY: [usize; 3] = [0, 2, 1];
pub const ZYX: [usize; 3] = [2, 1, 0];
pub const YXZ: [usize; 3] = [1, 0, 2];
pub const YZX: [usize; 3] = [1, 2, 0];
pub const XYZ: [usize; 3] = [0, 1, 2];
pub const ZXY: [usize; 3] = [2, 0, 1];

/// `0x43CF10`: normalised with an extended square root and reciprocal, each
/// lane stored f32; a zero vector gives `(1, 0, 0)`.
pub fn normalize(v: P) -> P {
    let norm = dot(v, v, XYZ).sqrt();
    if norm == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let reciprocal = 1.0 / norm;
    std::array::from_fn(|axis| (d(v[axis]) * reciprocal) as f32)
}

fn negate(v: P) -> P {
    [-v[0], -v[1], -v[2]]
}

/// `0x43D190` / `0x5AE930`: every corresponding lane within `tolerance`,
/// inclusive.
pub fn same_point(a: P, b: P, tolerance: f32) -> bool {
    (0..3).all(|axis| (d(a[axis]) - d(b[axis])).abs() <= d(tolerance))
}

/// What the closest-simplex routine returns: the gap and the points, or an
/// overlap with no valid points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    /// False on a zero return: the shapes overlap and the points below are
    /// not valid.
    pub valid: bool,
    /// The squared gap, extended; after a saved candidate's restore, its
    /// stored f32.
    pub squared: f64,
    pub closest_a: P,
    pub closest_b: P,
    /// The separating direction the routine used last.
    pub direction: P,
    /// Which input points each side keeps.
    pub retained_a: Four<usize>,
    pub retained_b: Four<usize>,
}

impl Closest {
    fn overlap(direction: P) -> Self {
        Self {
            valid: false,
            squared: 0.0,
            closest_a: [0.0; 3],
            closest_b: [0.0; 3],
            direction,
            retained_a: Four::default(),
            retained_b: Four::default(),
        }
    }

    /// The gap, the extended square root of the squared gap.
    pub fn gap(&self) -> f64 {
        self.squared.sqrt()
    }
}

/// A candidate kept while the loops go on: the strictly smallest stored
/// square wins at the end.
struct Best {
    saved: f32,
    out: Closest,
}

fn accept(best: &mut Option<Best>, out: Closest) {
    let squared = out.squared;
    if best.as_ref().is_none_or(|held| squared < d(held.saved)) {
        *best = Some(Best {
            saved: squared as f32,
            out,
        });
    }
}

fn restore(best: Option<Best>, direction: P) -> Closest {
    match best {
        Some(Best { saved, mut out }) => {
            out.squared = d(saved);
            out
        }
        None => Closest::overlap(direction),
    }
}

/// `0x59508B`: one point a side; x and z differences stored, y extended.
pub fn point_pair(a: P, b: P) -> Closest {
    let delta: [f64; 3] = std::array::from_fn(|axis| d(b[axis]) - d(a[axis]));
    let x = d(delta[0] as f32);
    let z = d(delta[2] as f32);
    let y = delta[1];
    Closest {
        valid: true,
        squared: (z * z + y * y) + x * x,
        closest_a: a,
        closest_b: b,
        direction: [delta[0] as f32, delta[1] as f32, delta[2] as f32],
        retained_a: Four::one(0),
        retained_b: Four::one(0),
    }
}

/// `0x595127` and `0x597626`: one A point against two to four B points.
pub fn point_simplex(a: P, b: &[P]) -> Closest {
    assert!((2..=4).contains(&b.len()));
    let mut best: Option<Best> = None;
    let mut direction = [0.0f32; 3];
    for i in 0..b.len() - 1 {
        let dd = difference(b[i], a);
        for j in i + 1..b.len() {
            let e = difference(b[j], b[i]);
            let denominator = dot(e, e, XZY);
            let t_wide = -dot(dd, e, XZY) / denominator;
            let mut t = t_wide as f32;
            if t_wide < 0.0 {
                t = 0.0;
                direction = difference(b[i], a);
            } else if t > 1.0 {
                t = 1.0;
                direction = difference(b[j], a);
            } else {
                direction = cross(e, cross(dd, e));
            }
            let pa = dot(a, direction, XZY);
            let mut minimum = dot(b[0], direction, XYZ);
            let mut chosen = 0;
            for (k, point) in b.iter().enumerate().skip(1) {
                let p = dot(*point, direction, XZY);
                if p < minimum {
                    minimum = d(p as f32);
                    chosen = k;
                }
            }
            if minimum <= pa {
                continue;
            }
            let closest: P =
                std::array::from_fn(|h| (d(b[i][h]) + d((d(e[h]) * d(t)) as f32)) as f32);
            let delta: [f64; 3] = std::array::from_fn(|h| d(closest[h]) - d(a[h]));
            let squared = (delta[2] * delta[2] + delta[1] * delta[1]) + delta[0] * delta[0];
            let retained = if t == 0.0 {
                Four::one(i)
            } else if t == 1.0 {
                Four::one(j)
            } else {
                Four::from_slice(&[i, j])
            };
            let out = Closest {
                valid: true,
                squared,
                closest_a: a,
                closest_b: closest,
                direction,
                retained_a: Four::one(0),
                retained_b: retained,
            };
            if chosen == i || chosen == j {
                return out;
            }
            accept(&mut best, out);
        }
    }
    for i in 0..b.len().saturating_sub(2) {
        for j in i + 1..b.len() - 1 {
            for k in j + 1..b.len() {
                let raw = normalize(cross(difference(b[j], b[i]), difference(b[k], b[i])));
                // The orientation dot takes the extended differences, B's
                // vertex less A, so the direction runs from A to the face.
                let orient = {
                    let p: [f64; 3] = std::array::from_fn(|h| (d(b[i][h]) - d(a[h])) * d(raw[h]));
                    (p[2] + p[1]) + p[0]
                };
                direction = if orient >= 0.0 { raw } else { negate(raw) };
                let base = dot(b[i], direction, ZYX);
                let mut minimum = base;
                let mut chosen = i;
                let other = 6 - i - j - k;
                if other < b.len() {
                    let projection = dot(b[other], direction, XZY);
                    if projection < d(base as f32) {
                        minimum = d(projection as f32);
                        chosen = other;
                    }
                }
                let pa = dot(a, direction, XZY);
                if minimum <= pa {
                    continue;
                }
                let outside = [(i, j), (j, k), (k, i)].iter().any(|&(from, to)| {
                    dot(
                        cross(raw, difference(b[to], b[from])),
                        difference(a, b[from]),
                        ZYX,
                    ) <= 0.0
                });
                if outside {
                    continue;
                }
                let gap = d(base as f32) - d(pa as f32);
                let mut shift: [f64; 3] = std::array::from_fn(|h| gap * d(direction[h]));
                shift[0] = d(shift[0] as f32);
                shift[1] = d(shift[1] as f32);
                let closest: P = std::array::from_fn(|h| (d(a[h]) + shift[h]) as f32);
                let squared = (shift[2] * shift[2] + shift[1] * shift[1]) + shift[0] * shift[0];
                let out = Closest {
                    valid: true,
                    squared,
                    closest_a: a,
                    closest_b: closest,
                    direction,
                    retained_a: Four::one(0),
                    retained_b: Four::from_slice(&[i, j, k]),
                };
                if chosen == i {
                    return out;
                }
                accept(&mut best, out);
            }
        }
    }
    restore(best, direction)
}

/// `0x595936`, `0x595730` and `0x596FC9`: two to four A points against one
/// B point, with their own store and sum orders.
pub fn simplex_point(a: &[P], b: P) -> Closest {
    assert!((2..=4).contains(&a.len()));
    let mut best: Option<Best> = None;
    let mut direction = [0.0f32; 3];
    for i in 0..a.len() - 1 {
        let dd = difference(b, a[i]);
        for j in i + 1..a.len() {
            let u = difference(a[j], a[i]);
            let denominator = dot(u, u, XZY);
            let t_wide = dot(u, dd, XZY) / denominator;
            let mut t = t_wide as f32;
            if t_wide < 0.0 {
                t = 0.0;
                direction = difference(b, a[i]);
            } else if t > 1.0 {
                t = 1.0;
                direction = difference(b, a[j]);
            } else {
                direction = cross(u, cross(dd, u));
            }
            let mut maximum = dot(a[0], direction, XZY);
            let mut chosen = 0;
            for (k, point) in a.iter().enumerate().skip(1) {
                let p = dot(*point, direction, XZY);
                if p > maximum {
                    maximum = d(p as f32);
                    chosen = k;
                }
            }
            let pb = dot(b, direction, ZYX);
            if pb <= maximum {
                continue;
            }
            let closest: P =
                std::array::from_fn(|h| (d(a[i][h]) + d((d(u[h]) * d(t)) as f32)) as f32);
            let delta: [f64; 3] = std::array::from_fn(|h| d(b[h]) - d(closest[h]));
            let squared = (delta[2] * delta[2] + delta[1] * delta[1]) + delta[0] * delta[0];
            let retained = if t == 0.0 {
                Four::one(i)
            } else if t == 1.0 {
                Four::one(j)
            } else {
                Four::from_slice(&[i, j])
            };
            let out = Closest {
                valid: true,
                squared,
                closest_a: closest,
                closest_b: b,
                direction,
                retained_a: retained,
                retained_b: Four::one(0),
            };
            if chosen == i || chosen == j {
                return out;
            }
            accept(&mut best, out);
        }
    }
    for i in 0..a.len().saturating_sub(2) {
        for j in i + 1..a.len() - 1 {
            for k in j + 1..a.len() {
                let raw = normalize(cross(difference(a[j], a[i]), difference(a[k], a[i])));
                let orient = {
                    let p: [f64; 3] = std::array::from_fn(|h| (d(b[h]) - d(a[i][h])) * d(raw[h]));
                    (p[2] + p[1]) + p[0]
                };
                direction = if orient >= 0.0 { raw } else { negate(raw) };
                let base = dot(a[i], direction, YXZ);
                let mut maximum = base;
                let mut chosen = i;
                let other = 6 - i - j - k;
                if other < a.len() {
                    let projection = dot(a[other], direction, XZY);
                    if projection > d(base as f32) {
                        maximum = d(projection as f32);
                        chosen = other;
                    }
                }
                let pb = dot(b, direction, ZYX);
                if pb <= maximum {
                    continue;
                }
                let outside = [(i, j), (j, k), (k, i)].iter().any(|&(from, to)| {
                    dot(
                        cross(raw, difference(a[to], a[from])),
                        difference(b, a[from]),
                        ZYX,
                    ) <= 0.0
                });
                if outside {
                    continue;
                }
                let gap = d(pb as f32) - d(base as f32);
                let mut shift: [f64; 3] = std::array::from_fn(|h| gap * d(direction[h]));
                shift[0] = d(shift[0] as f32);
                shift[1] = d(shift[1] as f32);
                let closest: P = std::array::from_fn(|h| (d(b[h]) - shift[h]) as f32);
                let squared = (shift[2] * shift[2] + shift[1] * shift[1]) + shift[0] * shift[0];
                let out = Closest {
                    valid: true,
                    squared,
                    closest_a: closest,
                    closest_b: b,
                    direction,
                    retained_a: Four::from_slice(&[i, j, k]),
                    retained_b: Four::one(0),
                };
                if chosen == i {
                    return out;
                }
                accept(&mut best, out);
            }
        }
    }
    restore(best, direction)
}

/// Which direction branch two edges' parameters select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeBranch {
    BothInterior,
    AEndpoint,
    BEndpointAInterior,
    BothEndpoints,
}

/// `0x595F54` and `0x596716`: the two edges' interpolation parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeParameters {
    pub u: P,
    pub v: P,
    pub w: P,
    pub t_a: f32,
    pub t_b: f32,
    pub near_parallel: bool,
    pub branch: EdgeBranch,
}

pub fn edge_parameters(a: [P; 2], b: [P; 2]) -> EdgeParameters {
    let u = difference(a[1], a[0]);
    let v = difference(b[1], b[0]);
    let w = difference(b[0], a[0]);
    let aa = d(dot(u, u, XZY) as f32);
    let aw = d(dot(u, w, XZY) as f32);
    let uv = d(dot(u, v, XZY) as f32);
    let vv = dot(v, v, XZY);
    let vw = dot(v, w, XZY);
    let determinant = aa * vv - uv * uv;
    let numerator = aw * vv - uv * vw;
    let near_parallel = determinant.abs() <= PARALLEL_DETERMINANT;
    let mut t_a = if near_parallel {
        if numerator * determinant > 0.0 {
            1.0f32
        } else {
            0.0
        }
    } else {
        ((numerator / determinant) as f32).clamp(0.0, 1.0)
    };
    let mut t_b = ((uv * d(t_a) - vw) / vv) as f32;
    if t_b <= 0.0 || t_b >= 1.0 {
        t_b = if t_b > 0.0 { 1.0 } else { 0.0 };
        let wide = (uv * d(t_b) + aw) / aa;
        t_a = wide as f32;
        if wide <= 0.0 {
            t_a = 0.0;
        } else if t_a >= 1.0 {
            t_a = 1.0;
        }
    }
    let branch = if 0.0 < t_a && t_a < 1.0 && 0.0 < t_b && t_b < 1.0 {
        EdgeBranch::BothInterior
    } else if 0.0 < t_b && t_b < 1.0 {
        EdgeBranch::AEndpoint
    } else if 0.0 < t_a && t_a < 1.0 {
        EdgeBranch::BEndpointAInterior
    } else {
        EdgeBranch::BothEndpoints
    };
    EdgeParameters {
        u,
        v,
        w,
        t_a,
        t_b,
        near_parallel,
        branch,
    }
}

/// What one edge pair gives the general loop.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentOut {
    pub parameters: EdgeParameters,
    pub direction: P,
    /// Which of the three competing directions won in the both-interior
    /// branch: 0 the edges' normal, 1 the perpendicular from B's edge, 2
    /// the perpendicular from A's; 3 the endpoints' difference.
    pub chosen_direction: u8,
    pub extreme_a: usize,
    pub extreme_b: usize,
    pub closest: Closest,
}

/// `0x595F54`, `0x596260` and `0x59687D`: two points a side, the direction
/// competition, and the extreme check over `all_a` and `all_b` (the edge's
/// own points when the caller gives none).
pub fn segment_simplex(
    a: [P; 2],
    b: [P; 2],
    all_a: Option<&[P]>,
    all_b: Option<&[P]>,
) -> SegmentOut {
    let parameters = edge_parameters(a, b);
    let EdgeParameters {
        u, v, w, t_a, t_b, ..
    } = parameters;
    let fused =
        |p: P, e: P, t: f32| -> P { std::array::from_fn(|h| (d(p[h]) + d(e[h]) * d(t)) as f32) };
    // `0x5962D1` / `0x59664E`: x product stored, y retained, z product
    // stored; the x and y sums stored, z retained, which the difference
    // then rounds.
    let ap: P = [
        (d(a[0][0]) + d((d(u[0]) * d(t_a)) as f32)) as f32,
        (d(a[0][1]) + d(u[1]) * d(t_a)) as f32,
        (d(a[0][2]) + d((d(u[2]) * d(t_a)) as f32)) as f32,
    ];
    let av = difference(b[0], ap);
    let bp = fused(b[0], v, t_b);
    let perpendicular_v = cross(v, cross(av, v));
    let perpendicular_u = cross(u, cross(difference(bp, a[0]), u));
    let (mut n, chosen_direction) = match parameters.branch {
        EdgeBranch::BothInterior => {
            let mut n = normalize(cross(u, v));
            if dot(w, n, YXZ) < 0.0 {
                n = negate(n);
            }
            let local_gap = |q: P, a_orders: [[usize; 3]; 2], b_orders: [[usize; 3]; 2]| -> f64 {
                let mut amin = dot(a[1], q, a_orders[0]);
                let new = dot(a[0], q, a_orders[1]);
                if new < amin {
                    amin = d(new as f32);
                }
                let mut bmin = dot(b[1], q, b_orders[0]);
                let new = dot(b[0], q, b_orders[1]);
                if new < bmin {
                    bmin = d(new as f32);
                }
                bmin - amin
            };
            let mut g0 = local_gap(n, [ZYX, ZYX], [ZYX, ZYX]);
            let gv = local_gap(perpendicular_v, [YZX, YZX], [ZYX, YZX]);
            let gu = local_gap(perpendicular_u, [YZX, YZX], [YZX, YZX]);
            let mut chosen = 0u8;
            if gv > g0 {
                n = perpendicular_v;
                g0 = d(gv as f32);
                chosen = 1;
            }
            if gu > g0 {
                n = perpendicular_u;
                chosen = 2;
            }
            (n, chosen)
        }
        EdgeBranch::AEndpoint => (perpendicular_v, 1),
        EdgeBranch::BEndpointAInterior => (perpendicular_u, 2),
        EdgeBranch::BothEndpoints => (difference(bp, fused(a[0], u, t_a)), 3),
    };
    let full_a = all_a.unwrap_or(&a);
    let full_b = all_b.unwrap_or(&b);
    let mut maximum = dot(full_a[0], n, XZY);
    let mut extreme_a = 0;
    for (i, p) in full_a.iter().enumerate().skip(1) {
        let projection = dot(*p, n, XZY);
        if projection > maximum {
            maximum = d(projection as f32);
            extreme_a = i;
        }
    }
    let mut minimum = dot(full_b[0], n, YXZ);
    let mut extreme_b = 0;
    for (i, p) in full_b.iter().enumerate().skip(1) {
        let projection = dot(*p, n, XZY);
        if projection < minimum {
            minimum = d(projection as f32);
            extreme_b = i;
        }
    }
    if minimum <= maximum {
        n = n.map(|x| x);
        return SegmentOut {
            parameters,
            direction: n,
            chosen_direction,
            extreme_a,
            extreme_b,
            closest: Closest::overlap(n),
        };
    }
    let final_point = |p: P, e: P, t: f32| -> P {
        std::array::from_fn(|h| (d(p[h]) + d((d(e[h]) * d(t)) as f32)) as f32)
    };
    let closest_a = final_point(a[0], u, t_a);
    let closest_b = final_point(b[0], v, t_b);
    let delta: [f64; 3] = std::array::from_fn(|h| d(closest_b[h]) - d(closest_a[h]));
    let squared = (delta[2] * delta[2] + delta[1] * delta[1]) + delta[0] * delta[0];
    let retained = |t: f32| -> Four<usize> {
        if t == 0.0 {
            Four::one(0)
        } else if t == 1.0 {
            Four::one(1)
        } else {
            Four::from_slice(&[0, 1])
        }
    };
    SegmentOut {
        parameters,
        direction: n,
        chosen_direction,
        extreme_a,
        extreme_b,
        closest: Closest {
            valid: true,
            squared,
            closest_a,
            closest_b,
            direction: n,
            retained_a: retained(t_a),
            retained_b: retained(t_b),
        },
    }
}

/// One face loop's candidate: rejected (no points) or a candidate with
/// whether the loop returns it at once.
#[derive(Clone, Copy, Default)]
struct FaceCandidate {
    direction: P,
    out: Option<(Closest, bool)>,
}

/// `0x595730` and `0x5976D0`: every face of one side against the other's
/// points, in the enumeration order.
fn face_candidates(a: &[P], b: &[P], side_a: bool) -> Four<FaceCandidate> {
    let (face, opposing) = if side_a { (a, b) } else { (b, a) };
    let mut out = Four::default();
    for i in 0..face.len().saturating_sub(2) {
        for j in i + 1..face.len() - 1 {
            for k in j + 1..face.len() {
                let raw = normalize(cross(
                    difference(face[j], face[i]),
                    difference(face[k], face[i]),
                ));
                let (left, right) = if side_a {
                    (face[i], opposing[0])
                } else {
                    (opposing[0], face[i])
                };
                let orient = {
                    let p: [f64; 3] =
                        std::array::from_fn(|h| (d(right[h]) - d(left[h])) * d(raw[h]));
                    (p[2] + p[1]) + p[0]
                };
                let n = if orient >= 0.0 { raw } else { negate(raw) };
                let base = dot(face[i], n, if side_a { YXZ } else { ZYX });
                let mut extreme = base;
                let mut face_chosen = i;
                let other = 6 - i - j - k;
                if other < face.len() {
                    let projection = dot(face[other], n, XZY);
                    let better = if side_a {
                        projection > d(base as f32)
                    } else {
                        projection < d(base as f32)
                    };
                    if better {
                        extreme = d(projection as f32);
                        face_chosen = other;
                    }
                }
                let mut op_extreme = dot(opposing[0], n, if side_a { ZYX } else { XZY });
                let mut op_chosen = 0;
                for (h, point) in opposing.iter().enumerate().skip(1) {
                    let projection = dot(*point, n, XZY);
                    let better = if side_a {
                        projection < op_extreme
                    } else {
                        projection > op_extreme
                    };
                    if better {
                        op_extreme = d(projection as f32);
                        op_chosen = h;
                    }
                }
                let (minimum, maximum) = if side_a {
                    (op_extreme, extreme)
                } else {
                    (extreme, op_extreme)
                };
                if minimum <= maximum {
                    out.push(FaceCandidate {
                        direction: n,
                        out: None,
                    });
                    continue;
                }
                let point = opposing[op_chosen];
                let outside = [(i, j), (j, k), (k, i)].iter().any(|&(from, to)| {
                    dot(
                        cross(raw, difference(face[to], face[from])),
                        difference(point, face[from]),
                        ZYX,
                    ) <= 0.0
                });
                if outside {
                    out.push(FaceCandidate {
                        direction: n,
                        out: None,
                    });
                    continue;
                }
                let gap = if side_a {
                    d(op_extreme as f32) - d(base as f32)
                } else {
                    d(base as f32) - d(op_extreme as f32)
                };
                let mut shift: [f64; 3] = std::array::from_fn(|h| gap * d(n[h]));
                shift[0] = d(shift[0] as f32);
                shift[1] = d(shift[1] as f32);
                let closest: P = std::array::from_fn(|h| {
                    if side_a {
                        (d(point[h]) - shift[h]) as f32
                    } else {
                        (d(point[h]) + shift[h]) as f32
                    }
                });
                let squared = (shift[2] * shift[2] + shift[1] * shift[1]) + shift[0] * shift[0];
                let closest = Closest {
                    valid: true,
                    squared,
                    closest_a: if side_a { closest } else { point },
                    closest_b: if side_a { point } else { closest },
                    direction: n,
                    retained_a: if side_a {
                        Four::from_slice(&[i, j, k])
                    } else {
                        Four::one(op_chosen)
                    },
                    retained_b: if side_a {
                        Four::one(op_chosen)
                    } else {
                        Four::from_slice(&[i, j, k])
                    },
                };
                out.push(FaceCandidate {
                    direction: n,
                    out: Some((closest, face_chosen == i)),
                });
            }
        }
    }
    out
}

/// `0x595040`: the closest points between two simplices of one to four
/// points each, the ordered edge and face loops, an immediate return where
/// the extreme points lie on the tested edge or face, else the strictly
/// smallest saved candidate; an overlap returns zero with no valid points.
pub fn closest_simplex(a: &[P], b: &[P]) -> Closest {
    assert!((1..=4).contains(&a.len()) && (1..=4).contains(&b.len()));
    if a.len() == 1 && b.len() == 1 {
        return point_pair(a[0], b[0]);
    }
    if a.len() == 1 {
        return point_simplex(a[0], b);
    }
    if b.len() == 1 {
        return simplex_point(a, b[0]);
    }
    let mut best: Option<Best> = None;
    let mut direction = [0.0f32; 3];
    for i in 0..a.len() - 1 {
        for j in i + 1..a.len() {
            for k in 0..b.len() - 1 {
                for l in k + 1..b.len() {
                    let out = segment_simplex([a[i], a[j]], [b[k], b[l]], Some(a), Some(b));
                    direction = out.direction;
                    if !out.closest.valid {
                        continue;
                    }
                    let mut closest = out.closest;
                    closest.retained_a = closest.retained_a.iter().map(|&h| [i, j][h]).collect();
                    closest.retained_b = closest.retained_b.iter().map(|&h| [k, l][h]).collect();
                    if (out.extreme_a == i || out.extreme_a == j)
                        && (out.extreme_b == k || out.extreme_b == l)
                    {
                        return closest;
                    }
                    accept(&mut best, closest);
                }
            }
        }
    }
    for side_a in [true, false] {
        for &candidate in face_candidates(a, b, side_a).iter() {
            direction = candidate.direction;
            let Some((closest, immediate)) = candidate.out else {
                continue;
            };
            if immediate {
                return closest;
            }
            accept(&mut best, closest);
        }
    }
    restore(best, direction)
}

/// A track polygon's prism (`0x5A1A90`, constructor `0x5AA0B0`): the upper
/// vertices, three or four, and the same again a thickness down the normal;
/// the top centre and the full centre.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackShape {
    pub vertices: Vec<P>,
    pub upper_count: usize,
    pub top_centre: P,
    pub full_centre: P,
    pub thickness: f32,
    /// Whether the lower vertices are in the support set (`+0x1D0`), which
    /// a car-against-track pair never enables (`0x592F00`).
    pub back_enabled: bool,
}

impl TrackShape {
    /// Four slots, a normal, an origin and a thickness: two slots within
    /// [`SLOT_TOLERANCE`] of each other make a triangle. The sums follow
    /// the instruction stores: the top's x and z from the stored lanes, its
    /// y from the extended difference; the lower's x and y from the
    /// extended addition, its z from the stored lane.
    pub fn new(slots: [P; 4], normal: P, origin: P, thickness: f32) -> Self {
        let count = if same_point(slots[2], slots[3], SLOT_TOLERANCE) {
            3
        } else {
            4
        };
        let mut vertices = Vec::with_capacity(2 * count);
        let mut totals = [0.0f32; 3];
        for slot in &slots[..count] {
            let wide: [f64; 3] = std::array::from_fn(|h| d(slot[h]) - d(origin[h]));
            let p: P = std::array::from_fn(|h| wide[h] as f32);
            vertices.push(p);
            for h in 0..3 {
                let add = if h == 1 { wide[h] } else { d(p[h]) };
                totals[h] = (d(totals[h]) + add) as f32;
            }
        }
        let reciprocal = 1.0 / count as f64;
        let top_centre: P = std::array::from_fn(|h| (d(totals[h]) * reciprocal) as f32);
        let mut full = totals;
        if thickness > 0.0 {
            let shift: P = std::array::from_fn(|h| (-d(thickness) * d(normal[h])) as f32);
            for index in 0..count {
                let p = vertices[index];
                let wide: [f64; 3] = std::array::from_fn(|h| d(p[h]) + d(shift[h]));
                let new: P = std::array::from_fn(|h| wide[h] as f32);
                vertices.push(new);
                for h in 0..3 {
                    let add = if h == 2 { d(new[h]) } else { wide[h] };
                    full[h] = (d(full[h]) + add) as f32;
                }
            }
        }
        let reciprocal = 1.0 / vertices.len() as f64;
        let full_centre: P = std::array::from_fn(|h| (d(full[h]) * reciprocal) as f32);
        Self {
            vertices,
            upper_count: count,
            top_centre,
            full_centre,
            thickness,
            back_enabled: false,
        }
    }

    /// `0x5A2060`: the vertex furthest along `direction`, over the upper
    /// vertices only while the thickness is positive and the back is not
    /// enabled; the first slot of each four and the tail sum x + z + y,
    /// the others y + z + x; a strictly greater extended score replaces the
    /// stored best. `None` when nothing is eligible.
    pub fn support(&self, direction: P) -> Option<Support> {
        let count = if self.thickness > 0.0 && !self.back_enabled {
            self.vertices.len() / 2
        } else {
            self.vertices.len()
        };
        let full = count - count % 4;
        let mut best = TRACK_SENTINEL;
        let mut chosen = None;
        for (i, p) in self.vertices[..count].iter().enumerate() {
            let order = if i < full && i % 4 != 0 { YZX } else { XZY };
            let score = dot(*p, direction, order);
            if score > d(best) || best == TRACK_SENTINEL {
                best = score as f32;
                chosen = Some(i);
            }
        }
        chosen.map(|i| Support {
            id: i as i16,
            xyz: self.vertices[i],
        })
    }

    /// `0x5A2010`: the vertex by its id, in the world already.
    pub fn getter(&self, id: i16) -> Option<P> {
        self.vertices.get(usize::try_from(id).ok()?).copied()
    }
}

/// The two sides a witness holds, each with its matrices.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    /// Type 1: the car's hull about its centre of gravity.
    Hull(&'a BodyShape),
    /// Type 2: a track polygon's prism.
    Track(&'a TrackShape),
    /// Type 3: the car's bounds box.
    Box(BoxShape),
}

/// A shape with its forward and inverse matrices.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    pub shape: Shape<'a>,
    pub forward: Mat,
    pub inverse: Mat,
}

impl Side<'_> {
    /// The vertex `id` in the world. The track's vertices are in the world
    /// already; a cold start transforms them all the same (`0x5B3390`
    /// takes every side's getter through its matrix at the start).
    fn getter(&self, id: i16, cold: bool) -> Option<P> {
        match self.shape {
            Shape::Hull(hull) => hull.getter(&self.forward, id),
            Shape::Track(track) => {
                let local = track.getter(id)?;
                Some(if cold {
                    transform(&self.forward, local)
                } else {
                    local
                })
            }
            Shape::Box(shape) => Some(shape.getter(&self.forward, id)),
        }
    }

    fn support(&self, direction: P, seed: i16) -> Option<Support> {
        match self.shape {
            Shape::Hull(hull) => Some(hull.support(direction, seed, &self.forward, &self.inverse)),
            Shape::Track(track) => track.support(direction),
            Shape::Box(shape) => Some(shape.support(direction, &self.forward, &self.inverse)),
        }
    }
}

/// The simplex a witness keeps between queries (`witness + 0x40`): the
/// points and ids each side retains, the closest points, whether a cold
/// pass has initialised it, and the cached vector normalised at
/// convergence (`+0xE0`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct WitnessState {
    pub points_a: Four<P>,
    pub points_b: Four<P>,
    pub ids_a: Four<i16>,
    pub ids_b: Four<i16>,
    pub closest_a: P,
    pub closest_b: P,
    pub initialized: bool,
    pub cached_vector: P,
}

impl WitnessState {
    fn reduce(&mut self, result: &Closest) {
        if result.valid {
            self.points_a = result
                .retained_a
                .iter()
                .map(|&h| self.points_a[h])
                .collect();
            self.ids_a = result.retained_a.iter().map(|&h| self.ids_a[h]).collect();
            self.points_b = result
                .retained_b
                .iter()
                .map(|&h| self.points_b[h])
                .collect();
            self.ids_b = result.retained_b.iter().map(|&h| self.ids_b[h]).collect();
            self.closest_a = result.closest_a;
            self.closest_b = result.closest_b;
        }
    }
}

/// How a witness query ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WitnessPath {
    ColdSquaredCutoff,
    WarmSquaredCutoff,
    DuplicateIds,
    IteratedZero,
    NondecreaseRestore,
    /// The iteration guard (ours): the original has no cap here.
    Guard,
}

/// A witness query's result: the gap (zero on overlap) and the state to
/// keep for the next query.
#[derive(Clone, Debug, PartialEq)]
pub struct WitnessOut {
    pub gap: f64,
    pub path: WitnessPath,
    pub state: WitnessState,
    pub direction: P,
    pub iterations: usize,
}

/// The iteration guard: the original has no cap, and a solver that does not
/// converge in this many support steps is logged as a failure (ours).
pub const ITERATION_GUARD: usize = 128;

/// `0x5B3390`: the gap between two shapes, from a cold start (both sides'
/// first vertex sets the direction, one support each) or the warm simplex
/// (each saved id's point rebuilt through the getter), then supports along
/// the current direction added while their ids are new, the simplex
/// reduced, and a stored square that no longer strictly decreases restoring
/// the backup. Returns zero at the squared cutoff, on an iterated zero, or
/// on overlap.
pub fn witness(a: &Side, b: &Side, warm: Option<&WitnessState>, cached_vector: P) -> WitnessOut {
    let mut seeds = [0i16; 2];
    let mut support = |side: &Side, which: usize, direction: P| -> Option<Support> {
        let out = side.support(direction, seeds[which])?;
        seeds[which] = out.id;
        Some(out)
    };
    let pack = |gap: f64,
                path: WitnessPath,
                mut state: WitnessState,
                direction: P,
                normalise: bool,
                iterations: usize| {
        if normalise {
            state.cached_vector = normalize(state.cached_vector);
        }
        WitnessOut {
            gap,
            path,
            state,
            direction,
            iterations,
        }
    };
    let mut state;
    let mut direction;
    let mut previous: f32;
    match warm.filter(|warm| warm.initialized) {
        None => {
            let (Some(first_b), Some(first_a)) = (b.getter(0, true), a.getter(0, true)) else {
                return pack(
                    0.0,
                    WitnessPath::Guard,
                    WitnessState::default(),
                    [0.0; 3],
                    false,
                    0,
                );
            };
            direction = difference(first_b, first_a);
            let (Some(sa), Some(sb)) = (support(a, 0, direction), support(b, 1, negate(direction)))
            else {
                return pack(
                    0.0,
                    WitnessPath::Guard,
                    WitnessState::default(),
                    direction,
                    false,
                    0,
                );
            };
            state = WitnessState {
                points_a: Four::one(sa.xyz),
                points_b: Four::one(sb.xyz),
                ids_a: Four::one(sa.id),
                ids_b: Four::one(sb.id),
                closest_a: sa.xyz,
                closest_b: sb.xyz,
                initialized: false,
                cached_vector,
            };
            direction = difference(state.closest_b, state.closest_a);
            let square = dot(direction, direction, XZY);
            previous = square as f32;
            if square <= d(SQUARED_CUTOFF) {
                return pack(
                    0.0,
                    WitnessPath::ColdSquaredCutoff,
                    state,
                    direction,
                    false,
                    0,
                );
            }
            state.initialized = true;
        }
        Some(warm) => {
            state = *warm;
            let rebuilt = |side: &Side, ids: &[i16]| -> Option<Four<P>> {
                ids.iter().map(|&id| side.getter(id, false)).collect()
            };
            let (Some(points_a), Some(points_b)) =
                (rebuilt(a, &state.ids_a), rebuilt(b, &state.ids_b))
            else {
                return pack(0.0, WitnessPath::Guard, state, [0.0; 3], false, 0);
            };
            state.points_a = points_a;
            state.points_b = points_b;
            let result = closest_simplex(&state.points_a, &state.points_b);
            state.reduce(&result);
            direction = result.direction;
            let square = result.squared;
            previous = square as f32;
            if square <= d(SQUARED_CUTOFF) {
                return pack(
                    0.0,
                    WitnessPath::WarmSquaredCutoff,
                    state,
                    direction,
                    false,
                    0,
                );
            }
        }
    }
    let mut backup = state;
    for iteration in 0..ITERATION_GUARD {
        let (Some(sa), Some(sb)) = (support(a, 0, direction), support(b, 1, negate(direction)))
        else {
            return pack(0.0, WitnessPath::Guard, state, direction, false, iteration);
        };
        let mut added = false;
        if !state.ids_a.contains(&sa.id) {
            state.ids_a.push(sa.id);
            state.points_a.push(sa.xyz);
            added = true;
        }
        if !state.ids_b.contains(&sb.id) {
            state.ids_b.push(sb.id);
            state.points_b.push(sb.xyz);
            added = true;
        }
        if !added {
            return pack(
                d(previous).sqrt(),
                WitnessPath::DuplicateIds,
                state,
                direction,
                true,
                iteration,
            );
        }
        let result = closest_simplex(&state.points_a, &state.points_b);
        state.reduce(&result);
        direction = result.direction;
        let square = result.squared;
        let stored = square as f32;
        if square == 0.0 {
            return pack(
                0.0,
                WitnessPath::IteratedZero,
                state,
                direction,
                false,
                iteration,
            );
        }
        if stored >= previous {
            return pack(
                d(previous).sqrt(),
                WitnessPath::NondecreaseRestore,
                backup,
                direction,
                true,
                iteration,
            );
        }
        previous = stored;
        backup = state;
    }
    pack(
        d(previous).sqrt(),
        WitnessPath::Guard,
        backup,
        direction,
        true,
        ITERATION_GUARD,
    )
}
