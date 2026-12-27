//! The chase camera kept out of the world (N73; the kernels are research note
//! O7, `tools/research-open/OPEN.md` "O7 installed camera final outputs" and
//! `o7_camera_finish_spec.json`).
//!
//! **The original's**: the car camera's mover (`0x453570`) runs, for the
//! chase views (POVs 0, 1 and 5, not the bumper or the hood), `0x444530`
//! and then `0x44B040` on the view before it commits it (`0x447280`):
//! - **The target**: the car's position plus its model's centre turned by
//!   its orientation (`+0x110`), or the position with no model.
//! - **The query**: the world's collision polygons in the sphere about the
//!   eye and the target's middle, of radius half their distance plus a half
//!   (`0x5E6FA0`).
//! - **The segment** (`0x5D39F0` mode 1, `0x5D37F0`, `0x5D36F0`): from the
//!   target to the eye, the closest polygon it crosses strictly (the two
//!   ends' plane distances of opposite signs, the crossing inside the
//!   polygon, `0x5D35B0`), within the segment's box grown by 0.7 at the
//!   eye; the eye then stands that far less 0.7 (`0x7870A0`) from the
//!   target along the segment.
//! - **The push** (`0x444190`): up to three passes; each polygon the eye
//!   projects inside, not of a surface the camera passes through (the
//!   surface table's `+0xD`, `0x800EED`: glass, the see-through walls,
//!   plants, posts, pillars, grates, metal, chain link, cars) and nearer
//!   than 0.7 (`0x78709C`) in front, pushes it out along its normal by what
//!   is missing; the pushes averaged, until none.
//! - **The car itself** (`0x444530`'s end): an eye closer to the target
//!   than the model's half-diagonal plus 1 (`0x78708C`) is raised to that
//!   sphere.
//! - **The framing** (`0x444390`): looked at again from the new eye so the
//!   target stands where it stood on the screen.
//!
//! - **Over the other cars** (`0x44B040`, `0x44AC10`): the eye lifted over
//!   each car whose sphere it is in, in the vehicle list's order, until
//!   none; then framed again about the car's own position (`+0x50`). The
//!   chase views pass the class filter (`0x453570`'s 1), so only traffic
//!   (descriptor type 3, `+0x14 -> +4`) lifts them; the instant replay's
//!   authored cameras (`replay_shots`) take every car.
//!
//! **Not built**: a polygon flagged `+0xA & 2`, whose radius is its owner's
//! virtual `+0x30`, takes 0.7 here (no static world polygon is an owner's);
//! the anchor's own collision ids (`+0x8B4`) excluded. `0x7EB5C0`, the last
//! lifted car's id, has no reader.

use crate::chassis_contact::Polygon;

type P = [f32; 3];

/// `0x7870A0`: how far short of the crossing the eye stops.
pub const SEGMENT_BACKOFF: f32 = 0.7;
/// `0x78709C`: the push's reach.
pub const PUSH_RADIUS: f32 = 0.7;
/// `0x444190`: the push's passes.
pub const PUSH_PASSES: usize = 3;
/// `0x78708C`: the car's sphere past its half-diagonal.
pub const MODEL_MARGIN: f32 = 1.0;
/// `0x5D39F0`: the closest crossing's start.
pub const FAR: f32 = 999_999.0;

/// The surfaces the camera passes through (`0x800EE0 + 0x98 i + 0xD`, read
/// from `SPEED2.EXE`): glass, see-through wall, plant, post, pillar, metal
/// grate, metal, chain link and car.
pub const PASSES_THROUGH: [u8; 9] = [19, 21, 22, 23, 24, 25, 26, 27, 28];

/// One polygon as the camera's query takes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CamPoly {
    pub slots: [P; 4],
    pub count: usize,
    pub normal: P,
    /// The surface kind (`+0xB`), whose camera byte skips it.
    pub kind: u8,
}

/// A shop's shut roll-up door's half width and height over its marker,
/// metres (ours: the original's collision has no face across a doorway, so
/// after a shop's exit scene the chase camera stood inside the garage,
/// after v75).
pub const DOOR_HALF_WIDTH: f32 = 3.0;
pub const DOOR_HEIGHT: f32 = 4.5;
/// The surface a door face stands for: `SOLID_WALL`, which the camera does
/// not pass through.
const SOLID_WALL: u8 = 20;

impl CamPoly {
    /// A shop's shut door as a wall the camera stops at (ours): the quad
    /// across the doorway at its exit marker, `heading` out of the door.
    pub fn door(marker: P, heading: f32) -> Self {
        let (sin, cos) = heading.sin_cos();
        let side = [-sin * DOOR_HALF_WIDTH, cos * DOOR_HALF_WIDTH, 0.0];
        let low = [marker[0], marker[1], marker[2] - 0.5];
        let high = [marker[0], marker[1], marker[2] + DOOR_HEIGHT];
        CamPoly {
            slots: [
                sub(low, side),
                add(low, side),
                add(high, side),
                sub(high, side),
            ],
            count: 4,
            normal: [cos, sin, 0.0],
            kind: SOLID_WALL,
        }
    }

    pub fn from_polygon(polygon: &Polygon) -> Self {
        CamPoly {
            slots: polygon.slots,
            count: polygon.count,
            normal: polygon.normal,
            kind: (polygon.flags & 0xFF) as u8,
        }
    }

    fn passes_through(&self) -> bool {
        PASSES_THROUGH.contains(&self.kind)
    }
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: P, k: f32) -> P {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: P) -> f32 {
    dot(a, a).sqrt()
}

/// `0x5D35B0`: whether `point` lies inside the polygon seen along its
/// normal (every edge's `(v_i - p) x (v_i+1 - p)` along it, none under 0),
/// and its height over the polygon's plane, `-(v0 - p) . n`.
pub fn inside(point: P, poly: &CamPoly) -> Option<f32> {
    let count = poly.count.clamp(3, 4);
    let relative: [P; 4] = std::array::from_fn(|i| sub(poly.slots[i.min(count - 1)], point));
    for i in 0..count {
        let edge = cross(relative[i], relative[(i + 1) % count]);
        if dot(poly.normal, edge) < 0.0 {
            return None;
        }
    }
    Some(-dot(relative[0], poly.normal))
}

/// `0x5D36F0`: where the segment `start` to `end` crosses the polygon's
/// plane, its ends strictly either side, the crossing inside the polygon.
fn crossing(start: P, end: P, poly: &CamPoly) -> Option<P> {
    let d0 = dot(sub(start, poly.slots[0]), poly.normal);
    let d1 = dot(sub(end, poly.slots[0]), poly.normal);
    if d1 * d0 >= 0.0 {
        return None;
    }
    let t = d0.abs() / (d1.abs() + d0.abs());
    let point = add(start, scale(sub(end, start), t));
    inside(point, poly).map(|_| point)
}

/// The polygon's box against the segment's (`0x43D820`).
fn overlaps(poly: &CamPoly, low: P, high: P) -> bool {
    let count = poly.count.clamp(3, 4);
    (0..3).all(|axis| {
        let (mut min, mut max) = (poly.slots[0][axis], poly.slots[0][axis]);
        for slot in &poly.slots[1..count] {
            min = min.min(slot[axis]);
            max = max.max(slot[axis]);
        }
        min <= high[axis] && low[axis] <= max
    })
}

/// `0x5D39F0`'s search: the distance from `start` to the closest polygon
/// the segment to `end` crosses, either face (`0x5D37F0`'s two-sided byte,
/// 1 at every caller), within the box of `start` and `end` grown by `grow`
/// (`0x43D540`, `0x43D610`); [`FAR`] with none.
fn closest_crossing(start: P, end: P, grow: f32, polys: &[CamPoly]) -> f32 {
    let mut low = start;
    let mut high = start;
    for axis in 0..3 {
        low[axis] = low[axis].min(end[axis] - grow);
        high[axis] = high[axis].max(end[axis] + grow);
    }
    let mut closest = FAR;
    for poly in polys {
        if !overlaps(poly, low, high) {
            continue;
        }
        if let Some(point) = crossing(start, end, poly) {
            let distance = length(sub(point, start));
            if distance < closest {
                closest = distance;
            }
        }
    }
    closest
}

/// `0x5D3920`: whether the segment crosses a polygon, either face, the box
/// grown by `grow` (the replay's shot test asks it with [`PROBE_GROW`]).
pub fn crosses(start: P, end: P, grow: f32, polys: &[CamPoly]) -> bool {
    length(sub(end, start)) > closest_crossing(start, end, grow, polys)
}

/// `0x5D39F0` mode 1: the eye pulled in to `SEGMENT_BACKOFF` short of the
/// closest polygon the segment from `target` crosses; `None` with none
/// nearer than the eye.
pub fn segment(target: P, eye: P, polys: &[CamPoly]) -> Option<P> {
    let closest = closest_crossing(target, eye, SEGMENT_BACKOFF, polys);
    let along = sub(eye, target);
    let span = length(along);
    if span <= closest || span <= 0.0 {
        return None;
    }
    Some(add(
        target,
        scale(along, (closest - SEGMENT_BACKOFF) / span),
    ))
}

/// The in-car views' probe (`0x453570` at `0x453621`): a segment this far
/// up the car's up axis (`+0xB0`, `f32[0x78715C]`).
pub const PROBE_REACH: f32 = 2.0;
/// Its box grown by this (`0x4536B2`, `0x5D39F0`'s fifth argument).
pub const PROBE_GROW: f32 = 0.5;

/// Whether the bumper and the hood fall back to Far (`0x453570`, POVs 2
/// and 4): the segment from `start`, the car's model's centre turned by its
/// orientation (the position with no model), [`PROBE_REACH`] up its unit
/// `up` axis crosses a polygon of the world (`0x5D39F0(1, 1, start, end,
/// 0.5, 1)` on the car's own query, `+0x5C4`, true when the closest
/// crossing is nearer than the segment's end).
pub fn roofed(start: P, up: P, polys: &[CamPoly]) -> bool {
    crosses(start, add(start, scale(up, PROBE_REACH)), PROBE_GROW, polys)
}

/// What the world did to the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct World {
    pub eye: P,
    pub delta: P,
    pub segment_hit: bool,
}

/// `0x444190`: the segment, then up to three averaged pushes.
pub fn world(eye: P, target: P, polys: &[CamPoly]) -> World {
    let pulled = segment(target, eye, polys);
    let mut delta = pulled.map_or([0.0; 3], |point| sub(point, eye));
    for _ in 0..PUSH_PASSES {
        let point = add(eye, delta);
        let mut sum = [0.0; 3];
        let mut count = 0u32;
        for poly in polys.iter().filter(|poly| !poly.passes_through()) {
            let Some(distance) = inside(point, poly) else {
                continue;
            };
            if (0.0..PUSH_RADIUS).contains(&distance) {
                sum = add(sum, scale(poly.normal, PUSH_RADIUS - distance));
                count += 1;
            }
        }
        if count == 0 {
            break;
        }
        delta = add(delta, scale(sum, 1.0 / count as f32));
    }
    World {
        eye: add(eye, delta),
        delta,
        segment_hit: pulled.is_some(),
    }
}

/// `0x444530`'s end: an eye inside the car's sphere (`reach`, the model's
/// half-diagonal plus [`MODEL_MARGIN`]) about `target` raised onto it.
pub fn clear_of_car(eye: P, target: P, reach: f32) -> P {
    let d = sub(eye, target);
    let flat = d[0] * d[0] + d[1] * d[1];
    if (flat + d[2] * d[2]).sqrt() < reach {
        [eye[0], eye[1], (reach * reach - flat).sqrt() + target[2]]
    } else {
        eye
    }
}

/// `0x7870C8`: how near a car's position the eye must be for it to be asked.
pub const CAR_REACH: f32 = 12.0;
/// `0x7870C4`: the closing speed past which a car the player is not
/// heading for is passed over.
pub const CLOSING_SPEED: f32 = 15.0;
/// `0x7870C0`: the cosine the closing velocity must reach.
pub const HEADING_FOR: f32 = 0.8;
/// `0x787088`: the car's height interval's margin.
pub const HEIGHT_MARGIN: f32 = 0.5;
/// `0x784358`: added under the lift's root.
pub const LIFT_MARGIN: f32 = 0.1;
/// The descriptor type (`+0x14 -> +4`) the class filter keeps: traffic.
pub const TRAFFIC_CLASS: u32 = 3;
/// Ours: the lift's passes. Each puts the eye above the car it cleared, so
/// the original's loop (no cap) ends; this only bounds a broken input.
const LIFT_PASSES: usize = 64;

/// Another car, as `0x44AC10` reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OtherCar {
    /// Not the view's own car, enabled (`+0x550`) and in the view's mask
    /// (`+0x5B4`).
    pub eligible: bool,
    /// The descriptor type (`+0x14 -> +4`).
    pub class: u32,
    /// `+0x50`, `+0x70`.
    pub position: P,
    pub velocity: P,
    /// `+0x90`'s rows: the model's axes in the world.
    pub axes: [P; 3],
    /// The model's box (`0x5EC250`) and centre (`0x5EC240`, `+0x110`).
    pub low: P,
    pub high: P,
    pub centre: P,
}

/// The view's own car, for the closing speed's gate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Own {
    pub position: P,
    pub velocity: P,
}

/// `0x43CF10`: a zero vector is `[1, 0, 0]`.
fn normalised(a: P) -> P {
    let l = length(a);
    if l == 0.0 {
        [1.0, 0.0, 0.0]
    } else {
        scale(a, 1.0 / l)
    }
}

/// `0x44AC10`: the first car, in order, whose sphere holds the eye and
/// whose height (its box's eight corners in the world, widened by
/// [`HEIGHT_MARGIN`]) spans the eye's: its index and squared radius. `own`
/// is `None` with no car of the view's own, or while paused (`0x571250`).
pub fn car_in_the_way(
    eye: P,
    cars: &[OtherCar],
    own: Option<Own>,
    traffic_only: bool,
) -> Option<(usize, f32)> {
    for (index, car) in cars.iter().enumerate() {
        if !car.eligible || (traffic_only && car.class != TRAFFIC_CLASS) {
            continue;
        }
        let toward = sub(car.position, eye);
        let distance = dot(toward, toward);
        if distance >= CAR_REACH * CAR_REACH {
            continue;
        }
        if let Some(own) = own {
            let closing = sub(own.velocity, car.velocity);
            if dot(closing, closing) > CLOSING_SPEED * CLOSING_SPEED {
                let closing = normalised(closing);
                // `0x401250`: the other car less the view's own.
                let ahead = normalised(sub(car.position, own.position));
                if dot(normalised(toward), closing) < HEADING_FOR
                    && dot(ahead, closing) < HEADING_FOR
                {
                    continue;
                }
            }
        }
        let reach = length(sub(car.high, car.centre)) + MODEL_MARGIN;
        let radius_squared = reach * reach;
        if distance >= radius_squared {
            continue;
        }
        let (mut lowest, mut highest) = (f32::MAX, f32::MIN);
        for corner in 0..8 {
            let x = if corner & 4 != 0 {
                car.high[0]
            } else {
                car.low[0]
            };
            let y = if corner & 2 != 0 {
                car.high[1]
            } else {
                car.low[1]
            };
            let z = if corner & 1 != 0 {
                car.high[2]
            } else {
                car.low[2]
            };
            let height =
                z * car.axes[2][2] + y * car.axes[1][2] + x * car.axes[0][2] + car.position[2];
            lowest = lowest.min(height);
            highest = highest.max(height);
        }
        let held = eye[2]
            .max(lowest - HEIGHT_MARGIN)
            .min(highest + HEIGHT_MARGIN);
        if held == eye[2] {
            return Some((index, radius_squared));
        }
    }
    None
}

/// `0x44B040`: the eye lifted over every car in its way, each time to
/// just above that car's sphere; the cars lifted over, in order.
pub fn lift_over_cars(
    eye: P,
    cars: &[OtherCar],
    own: Option<Own>,
    traffic_only: bool,
) -> (P, Vec<usize>) {
    let mut lifted = Vec::new();
    let eye = lift(eye, cars, own, traffic_only, &mut |car| lifted.push(car));
    (eye, lifted)
}

/// [`lift_over_cars`] with each car lifted over handed to `each`: no heap.
pub fn lift(
    eye: P,
    cars: &[OtherCar],
    own: Option<Own>,
    traffic_only: bool,
    each: &mut dyn FnMut(usize),
) -> P {
    let mut eye = eye;
    for _ in 0..LIFT_PASSES {
        let Some((index, radius_squared)) = car_in_the_way(eye, cars, own, traffic_only) else {
            break;
        };
        let centre = cars[index].position;
        let (dx, dy) = (eye[0] - centre[0], eye[1] - centre[1]);
        eye[2] = (radius_squared + LIFT_MARGIN - (dx * dx + dy * dy)).sqrt() + centre[2];
        each(index);
    }
    eye
}

/// The sphere about the polygons the query takes (`0x5E6FA0`): the eye's and
/// the target's middle, half their distance plus a half.
pub fn query_sphere(eye: P, target: P) -> (P, f32) {
    let middle = scale(add(eye, target), 0.5);
    (middle, (length(sub(target, eye)) + 1.0) * 0.5)
}

/// `0x444390`: the look moved so `target` keeps the screen place it had
/// from `old_eye` looking at `old_look` with `up`, seen now from `eye`.
pub fn reframe(old_eye: P, old_look: P, up: P, eye: P, target: P) -> P {
    let basis = |from: P, at: P| -> Option<[P; 3]> {
        let forward = sub(at, from);
        let l = length(forward);
        if l <= 1e-6 {
            return None;
        }
        let forward = scale(forward, 1.0 / l);
        let right = cross(forward, up);
        let lr = length(right);
        if lr <= 1e-6 {
            return None;
        }
        let right = scale(right, 1.0 / lr);
        let upward = cross(right, forward);
        Some([right, upward, forward])
    };
    let Some(old) = basis(old_eye, old_look) else {
        return old_look;
    };
    let seen = sub(target, old_eye);
    let depth = dot(seen, old[2]);
    if depth <= 1e-6 {
        return old_look;
    }
    let ratios = [dot(seen, old[0]) / depth, dot(seen, old[1]) / depth];
    let Some(new) = basis(eye, target) else {
        return old_look;
    };
    let depth = length(sub(target, eye));
    // The target at (0, 0, depth) from the eye; the look that puts it at
    // the ratios is offset the other way.
    add(
        target,
        add(
            scale(new[0], -depth * ratios[0]),
            scale(new[1], -depth * ratios[1]),
        ),
    )
}

#[cfg(test)]
mod tests {

    /// A camera behind a shut door is pulled out in front of it, short of
    /// it by the backoff; one in front is left.
    #[test]
    fn a_shut_door_keeps_the_camera_outside() {
        let door = CamPoly::door([0.0, 0.0, 0.0], 0.0);
        let target = [4.8, 0.0, 0.5];
        let inside = [-1.5, 0.0, 1.8];
        let pulled = world(inside, target, &[door]).eye;
        assert!(pulled[0] > 0.0, "{pulled:?}");
        let outside = [1.0, 0.0, 1.8];
        assert_eq!(world(outside, target, &[door]).eye, outside);
    }

    use super::*;

    /// A flat square face at `height`, 10 m across, facing up.
    fn ceiling(height: f32) -> CamPoly {
        CamPoly {
            slots: [
                [-5.0, -5.0, height],
                [5.0, -5.0, height],
                [5.0, 5.0, height],
                [-5.0, 5.0, height],
            ],
            count: 4,
            normal: [0.0, 0.0, 1.0],
            kind: 1,
        }
    }

    /// The in-car probe: a face less than 2 m over the car's centre along
    /// its up axis drops the view to Far, either face of it; one further,
    /// one under the car, or one off to the side does not; on its roof the
    /// car probes down, so the road under it counts.
    #[test]
    fn the_in_car_probe_is_two_metres_up_the_car() {
        let centre = [0.0, 0.0, 0.6];
        let up = [0.0, 0.0, 1.0];
        assert!(roofed(centre, up, &[ceiling(2.4)]));
        let mut under = ceiling(2.4);
        under.slots.reverse();
        under.normal = [0.0, 0.0, -1.0];
        assert!(roofed(centre, up, &[under]));
        assert!(!roofed(centre, up, &[ceiling(2.7)]));
        assert!(!roofed(centre, up, &[ceiling(0.0)]));
        let mut aside = ceiling(1.5);
        for slot in &mut aside.slots {
            slot[0] += 20.0;
        }
        assert!(!roofed(centre, up, &[aside]));
        assert!(roofed(centre, [0.0, 0.0, -1.0], &[ceiling(0.0)]));
        assert!(!roofed(centre, up, &[]));
    }

    /// A wall between the car and the eye brings the eye in front of it,
    /// and the car keeps its place on the screen.
    #[test]
    fn a_wall_brings_the_eye_in() {
        let wall = CamPoly {
            slots: [
                [-5.0, -3.0, -5.0],
                [-5.0, -3.0, 5.0],
                [5.0, -3.0, 5.0],
                [5.0, -3.0, -5.0],
            ],
            count: 4,
            normal: [0.0, 1.0, 0.0],
            kind: 20,
        };
        let target = [0.0, 0.0, 0.5];
        let eye = [0.0, -6.0, 2.0];
        let out = world(eye, target, &[wall]);
        assert!(out.segment_hit);
        assert!(out.eye[1] > -3.0 + 0.6, "{:?}", out.eye);
        let look = reframe(eye, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0], out.eye, target);
        assert!(look[1] > out.eye[1]);
        // Glass stops the segment too (`0x5D39F0` reads no surface) but
        // pushes nothing.
        let glass = CamPoly { kind: 19, ..wall };
        let through = world(eye, target, &[glass]);
        assert!(through.segment_hit);
        assert!(through.eye[1] < out.eye[1] && through.eye[1] > -3.0 + 0.6);
        let (_, radius) = query_sphere(eye, target);
        assert!(radius > 3.0);
    }
}
