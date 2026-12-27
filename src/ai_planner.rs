//! An opponent's planner (item 160, S3 of
//! `tools/research-opponents/OPPONENTS.md`): the route the driver follows,
//! as the race run reads it (`tools/research-races/RACES.md` R4).
//!
//! The route is the original's driving-line nodes (`Routes*.bin`, chunk
//! `0x34121`, 0x38 bytes a node). The collection (`ai_collection`) lays a
//! racer's next stretch of road out as elements along those nodes, each with
//! five lateral offsets (the centre line and lanes 2 to 5), its speeds and
//! its corners. This module holds what stands on a node alone: its axes and
//! a point on it (`0x4122C0`, `0x4123C0`), a lane's lateral step
//! (`0x40FC80`) and fallback, the planned path's nodes (`0x415B70`,
//! `0x404CD0`), the target point along them at the look-ahead (`0x415F80`,
//! `0x415630`, `0x404EF0`) and when it is refreshed, the locator
//! (`0x4198C0`), and the context rows (`0x6148E0`): the cars about a racer,
//! projected onto its collection and sorted by their gap.
//!
//! The arithmetic follows the research's transliteration
//! (`r4_target_vectors.py`, `r4_planner_vectors.py`,
//! `r4_context_rows_vectors.py`): wide intermediates, `f32` stores where the
//! instructions store.

use crate::ai_driver::sine16;
use crate::ai_planner_tables as t;
use crate::ai_steering::{f32w, uniform};

fn c(value: f32) -> f64 {
    f64::from(value)
}

/// A node's direction word to a unit (`ONE / 0x783490`).
pub fn scale() -> f64 {
    f32w(c(t::ONE) / c(t::DIRECTION_SCALE))
}

/// The geometry's (`ONE / 0x7A4620`).
pub fn geometry_scale() -> f64 {
    f32w(c(t::ONE) / c(t::GEOMETRY_SCALE))
}

/// One driving-line node (0x38 bytes after a route's 0x8C-byte header).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Node {
    pub xy: [f32; 2],
    /// `+0x08`: the node's race coordinate, 0 in free roam's file; what the
    /// node search measures on an active race route (`0x5E2E40`,
    /// `0x5D8B00`).
    pub coord: f32,
    /// `+0x0C`.
    pub flags: u32,
    /// `+0x10`: the length to the next node, 1/256 m.
    pub length: u16,
    /// `+0x12`: 1/8 m.
    pub height: i16,
    /// `+0x14`: the left and right widths, 1/256 m.
    pub widths: [u16; 2],
    /// `+0x18`: the direction's words.
    pub direction: [i16; 2],
    /// `+0x1C`: the connections' ids, `0xFFFF` for none.
    pub connections: [u16; 2],
    /// `+0x20`: bank and grade, 1/128.
    pub slopes: [i8; 2],
    /// `+0x22`: each lane's offset, a fraction of the wider width over 128.
    pub lanes: [i8; 10],
    /// `+0x2C`: each lane's speed, m/s.
    pub speeds: [u8; 10],
}

impl Node {
    pub fn decode(bytes: &[u8]) -> Node {
        let f = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let mut lanes = [0i8; 10];
        let mut speeds = [0u8; 10];
        for k in 0..10 {
            lanes[k] = bytes[0x22 + k] as i8;
            speeds[k] = bytes[0x2C + k];
        }
        Node {
            xy: [f(0), f(4)],
            coord: f(8),
            flags: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            length: u16_at(0x10),
            height: u16_at(0x12) as i16,
            widths: [u16_at(0x14), u16_at(0x16)],
            direction: [u16_at(0x18) as i16, u16_at(0x1A) as i16],
            connections: [u16_at(0x1C), u16_at(0x1E)],
            slopes: [bytes[0x20] as i8, bytes[0x21] as i8],
            lanes,
            speeds,
        }
    }

    /// A lane's base offset: its byte over the wider width.
    pub fn lane_base(&self, mapped: usize) -> f64 {
        f64::from(self.lanes[mapped]) * f64::from(self.widths[0].max(self.widths[1])) / 32768.0
    }
}

/// A logical lane's slot in a reversed node: lane 0 is 1, lanes 2 to 5 are
/// 6 to 9.
pub fn mapped(reverse: bool, lane: i32) -> i32 {
    if reverse && (2..=5).contains(&lane) {
        lane + 4
    } else if reverse && lane == 0 {
        1
    } else {
        lane
    }
}

/// The node's tangent (with its grade) and its bank axis (`0x4122C0`): a
/// reversed element takes the previous node's direction, negated.
pub fn axes(node: &Node, previous: Option<&Node>, reverse: bool) -> ([f64; 3], [f64; 3]) {
    let source = previous.unwrap_or(node);
    let tangent = if reverse {
        [
            f32w(-f64::from(source.direction[0]) * scale()),
            f32w(-f64::from(source.direction[1]) * scale()),
        ]
    } else {
        [
            f32w(f64::from(node.direction[0]) * geometry_scale()),
            f32w(f64::from(node.direction[1]) * geometry_scale()),
        ]
    };
    let grade = if reverse {
        f32w(-f64::from(source.slopes[1]) / 128.0)
    } else {
        f32w(f64::from(node.slopes[1]) / 128.0)
    };
    let bank = if reverse {
        f32w(-f64::from(node.slopes[0]) / 128.0)
    } else {
        f32w(f64::from(node.slopes[0]) / 128.0)
    };
    (
        [tangent[0], tangent[1], grade],
        [tangent[1], -tangent[0], bank],
    )
}

/// The projection's tangent, unrounded forward (`0x4123C0`).
pub fn projection_tangent(node: &Node, previous: Option<&Node>, reverse: bool) -> [f64; 2] {
    if reverse {
        let source = previous.unwrap_or(node);
        [
            f32w(-f64::from(source.direction[0]) * scale()),
            f32w(-f64::from(source.direction[1]) * scale()),
        ]
    } else {
        [
            f64::from(node.direction[0]) * scale(),
            f64::from(node.direction[1]) * scale(),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub point: [f32; 3],
    pub lateral: f32,
    pub base: f64,
    pub recovered_offset: f32,
    pub along_projection: f32,
}

/// A point `along` the node and `offset` across from a lane's line
/// (`0x4122C0`): the lane's base and the element's own `extra` offset; lane
/// -1 is the node's centre.
pub fn geometry(
    node: &Node,
    along: f32,
    offset: f32,
    lane: i32,
    extra: f64,
    reverse: bool,
    previous: Option<&Node>,
) -> Point {
    let (tangent, bank) = axes(node, previous, reverse);
    let base = if lane != -1 {
        node.lane_base(mapped(reverse, lane) as usize)
    } else {
        0.0
    };
    let lateral = if lane != -1 {
        f32w(base + extra + f64::from(offset))
    } else {
        f32w(f64::from(offset))
    };
    let origin = [
        f64::from(node.xy[0]),
        f64::from(node.xy[1]),
        f64::from(node.height) / 8.0,
    ];
    let mut point = [0.0f32; 3];
    for k in 0..3 {
        let temp = f32w(origin[k] + bank[k] * lateral);
        point[k] = (temp + tangent[k] * f64::from(along)) as f32;
    }
    let delta = [
        f64::from(point[0]) - origin[0],
        f64::from(point[1]) - origin[1],
    ];
    let projection = projection_tangent(node, previous, reverse);
    let raw = f32w(delta[0] * projection[1] - delta[1] * projection[0]);
    Point {
        point,
        lateral: lateral as f32,
        base,
        recovered_offset: (raw - (base + extra)) as f32,
        along_projection: (delta[0] * projection[0] + delta[1] * projection[1]) as f32,
    }
}

/// A lane offset's step toward its target over `length` (`0x40FC80`): at
/// most `slope` a metre, inside the bounds less the margin (a special
/// connection's bounds meet in the middle; otherwise they always hold 0);
/// the slope is dropped once the step is held back from its target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaneStep {
    pub offset: f32,
    pub slope: f32,
    pub lower: f32,
    pub upper: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn lane_step(
    old: f32,
    target: f32,
    slope: f32,
    length: f64,
    lower: f32,
    upper: f32,
    margin: f32,
    special: bool,
) -> LaneStep {
    let (old, target, slope) = (c(old), c(target), c(slope));
    let proposal = if target <= old {
        target.max(old - length * slope)
    } else {
        target.min(old + length * slope)
    };
    let mut lower = f32w(c(lower) + c(margin));
    let mut upper = f32w(c(upper) - c(margin));
    if special {
        if lower > upper {
            let middle = f32w((lower + upper) / 2.0);
            lower = middle;
            upper = middle;
        }
    } else {
        lower = lower.min(0.0);
        upper = upper.max(0.0);
    }
    let value = f32w(upper.min(lower.max(proposal)));
    let toward = if target <= old { -slope } else { slope };
    let next = if (value - target).abs() > c(t::EPSILON) && (value - old) * toward < 0.0 {
        0.0
    } else {
        slope
    };
    LaneStep {
        offset: value as f32,
        slope: next as f32,
        lower: lower as f32,
        upper: upper as f32,
    }
}

/// A lane missing from the node: the nearest available one, the higher
/// first at each distance; the offset carried over by the new lane's own.
pub fn lane_fallback(
    lane: i32,
    availability: &[bool; 10],
    reverse: bool,
    has_path: bool,
    old: f32,
    new_lane_offset: f64,
) -> (i32, f32) {
    let open = |k: i32| availability[mapped(reverse, k) as usize];
    let mut result = lane;
    if (2..=5).contains(&lane) && !open(lane) {
        'search: for distance in 1..=3 {
            for k in [lane + distance, lane - distance] {
                if (2..=5).contains(&k) && open(k) {
                    result = k;
                    break 'search;
                }
            }
        }
    }
    let offset = if has_path && result != lane {
        (c(old) + new_lane_offset) as f32
    } else {
        old
    };
    (result, offset)
}

fn unit2(v: [f64; 2]) -> [f64; 2] {
    let length = v[0].hypot(v[1]);
    if length != 0.0 {
        [f32w(v[0] / length), f32w(v[1] / length)]
    } else {
        [1.0, 0.0]
    }
}

fn distance3(a: &[f32; 3], b: &[f32; 3]) -> f64 {
    let d = [c(a[0]) - c(b[0]), c(a[1]) - c(b[1]), c(a[2]) - c(b[2])];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// The planned path: up to 20 nodes the target point is sampled along.
pub const PATH_CAPACITY: usize = 20;

/// The car a first node is measured from.
#[derive(Clone, Copy, Debug)]
pub struct PathCar {
    pub position: [f32; 3],
    pub velocity: [f32; 2],
    pub body: [f32; 2],
    pub speed: f32,
}

/// `v`'s length (its `hypot`) against `limit`: told by the squares where they
/// are not within a part in 10^9 of each other, far more than either is out
/// by (ours, item 62: fifty paths of twenty nodes in a step).
fn length_to(v: [f64; 2], limit: f64) -> Option<std::cmp::Ordering> {
    let (squared, limit_squared) = (v[0] * v[0] + v[1] * v[1], limit * limit);
    if (squared - limit_squared).abs() > limit_squared * 1.0e-9 {
        squared.partial_cmp(&limit_squared)
    } else {
        v[0].hypot(v[1]).partial_cmp(&limit)
    }
}

/// A node offered to the path (`0x415B70`): a first one at least
/// `APPEND_MIN` from the car and ahead of it (by the velocity, or the body
/// under 1 m/s), or far enough behind; a later one `APPEND_MIN` from the
/// last and, when close and `turn_check`, not turning back. Returns whether
/// it was taken.
pub fn path_append(
    nodes: &mut Vec<[f32; 3]>,
    point: [f32; 3],
    car: Option<&PathCar>,
    turn_check: bool,
    first_flag: &mut bool,
) -> bool {
    let count = nodes.len();
    let mut accepted = false;
    if count < PATH_CAPACITY {
        if count == 0 {
            accepted = match car {
                None => true,
                Some(car) => {
                    let delta = [
                        f32w(c(point[0]) - c(car.position[0])),
                        f32w(c(point[1]) - c(car.position[1])),
                    ];
                    let d = delta[0].hypot(delta[1]);
                    let direction = if c(car.speed) >= c(t::ONE) {
                        unit2([c(car.velocity[0]), c(car.velocity[1])])
                    } else {
                        unit2([c(car.body[0]), c(car.body[1])])
                    };
                    let u = unit2(delta);
                    let forward = direction[0] * u[0] + direction[1] * u[1] > 0.0;
                    let back = if *first_flag {
                        t::APPEND_BACK_FLAGGED
                    } else {
                        t::APPEND_BACK
                    };
                    d >= c(t::APPEND_MIN) && (forward || f32w(d) > c(back))
                }
            };
            *first_flag = false;
        } else {
            let last = nodes[count - 1];
            let delta = [c(point[0]) - c(last[0]), c(point[1]) - c(last[1])];
            accepted = length_to(delta, c(t::APPEND_MIN)).is_some_and(std::cmp::Ordering::is_ge);
            let close = length_to(delta, c(t::APPEND_BACK)).is_some_and(std::cmp::Ordering::is_lt);
            let previous = if count >= 2 {
                Some(nodes[count - 2])
            } else {
                car.map(|car| car.position)
            };
            if let (true, true, true, Some(previous)) = (accepted, turn_check, close, previous) {
                let incoming = [
                    f32w(c(last[0]) - c(previous[0])),
                    f32w(c(last[1]) - c(previous[1])),
                ];
                let outgoing = [
                    f32w(c(point[0]) - c(last[0])),
                    f32w(c(point[1]) - c(last[1])),
                ];
                accepted = incoming[0] * outgoing[0] + incoming[1] * outgoing[1] >= 0.0;
            }
        }
    }
    if accepted {
        nodes.push(point);
    }
    accepted
}

/// The path's length, each span's added as an `f32`.
pub fn path_total(nodes: &[[f32; 3]]) -> f32 {
    let mut total = 0.0;
    for pair in nodes.windows(2) {
        total = f32w(total + distance3(&pair[0], &pair[1]));
    }
    total as f32
}

/// The path's retention (`0x404CD0`): the nodes behind the car dropped,
/// then those past `distance` from the selected segment on. `None` is the
/// path cleared and invalidated.
pub fn path_trim(
    nodes: &mut Vec<[f32; 3]>,
    distance: f32,
    valid: bool,
    position: [f32; 3],
    velocity: [f32; 2],
    speed: f32,
) -> bool {
    if nodes.is_empty() || c(distance).abs() <= c(t::EPSILON) || distance <= 0.0 || !valid {
        nodes.clear();
        return false;
    }
    let behind = |node: &[f32; 3]| {
        (c(node[0]) - c(position[0])) * c(velocity[0])
            + (c(node[1]) - c(position[1])) * c(velocity[1])
            <= 0.0
    };
    let prefix = nodes.iter().take_while(|node| behind(node)).count();
    nodes.drain(..prefix);
    if nodes.is_empty() {
        return valid;
    }
    let mut index = segment(nodes, position, velocity, speed);
    let mut accumulated =
        (c(nodes[index][0]) - c(position[0])).hypot(c(nodes[index][1]) - c(position[1]));
    while accumulated < c(distance) && index < nodes.len() {
        index += 1;
        if index == nodes.len() {
            break;
        }
        accumulated += (c(nodes[index][0]) - c(nodes[index - 1][0]))
            .hypot(c(nodes[index][1]) - c(nodes[index - 1][1]));
    }
    nodes.truncate((index + 1).min(nodes.len()));
    valid
}

/// The look-ahead (`0x415F80`): a full-physics, belt or ordinary mellow
/// racer's by its speed and level, otherwise the control mode's gain and
/// least (mode 4 for a mellow racer under controller 4, else 3).
pub fn lookahead(mover: u8, controller: u8, speed: f32, level: f32) -> f32 {
    let speed = speed as f32;
    if mover == 1 || mover == 4 || (mover == 3 && controller != 4) {
        let level_curve = if mover == 1 {
            &t::LOOKAHEAD_LEVEL_FULL
        } else {
            &t::LOOKAHEAD_LEVEL
        };
        return (f32w(uniform(&t::LOOKAHEAD_SPEED, speed)) * uniform(level_curve, level)) as f32;
    }
    let mode = if mover == 3 { 4 } else { 3 };
    (c(speed) * c(t::LOOKAHEAD_GAIN[mode])).max(c(t::LOOKAHEAD_MIN[mode])) as f32
}

/// The segment the car is on (`0x404EF0`): the first node ahead of the
/// velocity (its dot over `0x7837C4` or `0x7837C8`) and farther than the
/// least distance, else the last. The original caches it a tick.
pub fn segment(nodes: &[[f32; 3]], position: [f32; 3], velocity: [f32; 2], speed: f32) -> usize {
    if nodes.is_empty() {
        return 0;
    }
    let minimum = f32w(c(t::SEGMENT_DISTANCE) * c(t::SEGMENT_DISTANCE));
    let unit = |v: [f64; 2]| {
        let d = (v[0] * v[0] + v[1] * v[1]).sqrt();
        if d != 0.0 {
            [f32w(v[0] / d), f32w(v[1] / d)]
        } else {
            [1.0, 0.0]
        }
    };
    let v = unit([c(velocity[0]), c(velocity[1])]);
    let limit = if c(speed) > c(t::LINEAR_TARGET) {
        t::SEGMENT_DOT_FAST
    } else {
        t::SEGMENT_DOT_SLOW
    };
    for (i, node) in nodes.iter().enumerate() {
        let delta = [
            f32w(c(node[0]) - c(position[0])),
            f32w(c(node[1]) - c(position[1])),
        ];
        let u = unit(delta);
        if v[0] * u[0] + v[1] * u[1] > c(limit)
            && delta[0] * delta[0] + delta[1] * delta[1] > minimum
        {
            return i;
        }
    }
    nodes.len() - 1
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub point: [f32; 3],
    /// The node the point lies past, -1 before the first.
    pub index: i32,
    /// Each node's sampled length, from the segment on: listed by
    /// [`sample_traced`], empty from [`sample`].
    pub lengths: Vec<(usize, f32)>,
    pub fraction: Option<f32>,
}

fn toward(v: [f64; 3], length: f64) -> [f64; 3] {
    let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if d != 0.0 {
        [
            f32w(v[0] * length / d),
            f32w(v[1] * length / d),
            f32w(v[2] * length / d),
        ]
    } else {
        [f32w(length), 0.0, 0.0]
    }
}

/// The target point `length` along the path (`0x415630`): from the car to
/// its segment's node, then node to node, each corner's cut weighted by the
/// bend factor (7 early in a race, then 1); past the last node, on along
/// its last span.
pub fn sample(
    nodes: &[[f32; 3]],
    position: [f32; 3],
    velocity: [f32; 2],
    speed: f32,
    length: f32,
    race_elapsed: f32,
) -> Sample {
    sample_with(
        nodes,
        position,
        velocity,
        speed,
        length,
        race_elapsed,
        &mut |_, _| {},
    )
}

/// [`sample`] with each node's sampled length from the segment on listed
/// in [`Sample::lengths`], for the traces.
pub fn sample_traced(
    nodes: &[[f32; 3]],
    position: [f32; 3],
    velocity: [f32; 2],
    speed: f32,
    length: f32,
    race_elapsed: f32,
) -> Sample {
    let mut lengths = Vec::new();
    let mut got = sample_with(
        nodes,
        position,
        velocity,
        speed,
        length,
        race_elapsed,
        &mut |k, value| lengths.push((k, value)),
    );
    got.lengths = lengths;
    got
}

/// The sampler's walk; each node's length told to `trace` as it is worked
/// out, the lengths otherwise held only as the last two (ours, item 62: no
/// lists built; the same values in the same order).
fn sample_with(
    nodes: &[[f32; 3]],
    position: [f32; 3],
    velocity: [f32; 2],
    speed: f32,
    length: f32,
    race_elapsed: f32,
    trace: &mut dyn FnMut(usize, f32),
) -> Sample {
    let add = |a: [f32; 3], b: [f64; 3]| {
        [
            (c(a[0]) + b[0]) as f32,
            (c(a[1]) + b[1]) as f32,
            (c(a[2]) + b[2]) as f32,
        ]
    };
    let sub = |a: [f32; 3], b: [f32; 3]| {
        [
            f32w(c(a[0]) - c(b[0])),
            f32w(c(a[1]) - c(b[1])),
            f32w(c(a[2]) - c(b[2])),
        ]
    };
    if nodes.is_empty() {
        return Sample {
            point: position,
            index: -1,
            lengths: Vec::new(),
            fraction: None,
        };
    }
    if nodes.len() == 1 {
        let delta = toward(sub(nodes[0], position), c(length));
        return Sample {
            point: add(position, delta),
            index: 0,
            lengths: Vec::new(),
            fraction: None,
        };
    }
    let n = nodes.len();
    let i = segment(nodes, position, velocity, speed);
    let d = distance3(&position, &nodes[i]);
    // Node `j`'s length and node `j - 1`'s: the nodes from the segment on
    // are worked out in turn, each from the one before.
    let mut current = f32w(d);
    let mut before = 0.0f64;
    trace(i, current as f32);
    let mut j = i;
    let bend = c(if race_elapsed < t::BEND_TIME {
        t::BEND_EARLY
    } else {
        t::BEND_LATE
    });
    if d < c(length) {
        let mut previous_distance = f32w(d);
        let mut previous_point = position;
        j = i + 1;
        while j < n {
            let d = distance3(&nodes[j], &nodes[j - 1]);
            let direct = distance3(&nodes[j], &previous_point);
            let rounded = f32w(d + previous_distance);
            before = current;
            current = f32w((rounded - direct) * bend + before + f32w(d));
            trace(j, current as f32);
            if c(length) <= current {
                break;
            }
            j += 1;
            previous_distance = f32w(d);
            previous_point = nodes[j - 2];
        }
    }
    if j >= n {
        // The last node's length is the last worked out.
        let last = n - 1;
        let delta = toward(sub(nodes[last], nodes[last - 1]), f32w(c(length) - current));
        return Sample {
            point: add(nodes[last], delta),
            index: last as i32,
            lengths: Vec::new(),
            fraction: None,
        };
    }
    let (start, start_length, index) = if j > i {
        (nodes[j - 1], before, j as i32 - 1)
    } else {
        (position, 0.0, -1)
    };
    let fraction = f32w((c(length) - start_length) / (current - start_length));
    let delta = sub(nodes[j], start);
    Sample {
        point: [
            (c(start[0]) + delta[0] * fraction) as f32,
            (c(start[1]) + delta[1] * fraction) as f32,
            (c(start[2]) + delta[2] * fraction) as f32,
        ],
        index,
        lengths: Vec::new(),
        fraction: Some(fraction as f32),
    }
}

/// Whether the path is replanned: the lateral change past the type's
/// threshold and the room beside, the unset sentinel, an empty path or a
/// forced frame.
#[allow(clippy::too_many_arguments)]
pub fn refresh(
    difference: f32,
    available: f32,
    r2: f32,
    empty: bool,
    forced: bool,
    descriptor: i32,
    drift: bool,
    drag: bool,
) -> bool {
    let threshold = if descriptor == 3 {
        t::REFRESH_TYPE3
    } else if drift {
        t::REFRESH_DRIFT
    } else if drag {
        t::REFRESH_DRAG
    } else {
        t::REFRESH_NORMAL
    };
    let difference = c(difference).abs();
    (difference > c(threshold) && difference > c(available))
        || (c(r2) - c(t::UNSET_999)).abs() <= c(t::EPSILON)
        || empty
        || forced
}

#[derive(Clone, Debug, PartialEq)]
pub struct Located {
    pub index: i32,
    pub visited: Vec<usize>,
    pub adjusted: Vec<usize>,
    pub score: f32,
}

/// The nearest point by XY and weighted height (`0x4198C0`), skipping ahead
/// when far; then stepped forward (flag 1) or back (flag 2) while its
/// remaining length is short of, or past, the tolerance. With the indices
/// the walk visited and stepped through, for the traces.
pub fn locate(
    points: &[[f32; 3]],
    heights: &[i16],
    remaining: &[f32],
    query: [f32; 3],
    flags: u8,
    tolerance: f32,
    start: i32,
) -> Located {
    let mut visited = Vec::new();
    let mut adjusted = Vec::new();
    let found = locate_by(
        points.len(),
        |i| points[i],
        |i| heights[i],
        |k| remaining[k],
        query,
        flags,
        tolerance,
        start,
        |i| visited.push(i),
        |k| adjusted.push(k),
    );
    Located {
        index: found.index,
        visited,
        adjusted,
        score: found.score,
    }
}

/// The locator's answer: the index, -1 for none, and its score.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub index: i32,
    pub score: f32,
}

/// [`locate`] over `n` points, heights and remainders read by index, so a
/// caller works out only those the walk reads (ours, item 62: no lists
/// built, the same values read in the same order); each index visited and
/// stepped through told to `visit` and `adjust`.
#[allow(clippy::too_many_arguments)]
pub fn locate_by(
    n: usize,
    point: impl Fn(usize) -> [f32; 3],
    height: impl Fn(usize) -> i16,
    remaining: impl Fn(usize) -> f32,
    query: [f32; 3],
    flags: u8,
    tolerance: f32,
    start: i32,
    mut visit: impl FnMut(usize),
    mut adjust: impl FnMut(usize),
) -> Found {
    let mut best: i64 = -1;
    let mut score = 0.0f64;
    let mut i = start.max(0) as usize;
    while i < n {
        let p = point(i);
        let d = f32w((c(query[0]) - c(p[0])).hypot(c(query[1]) - c(p[1])));
        let xy = d.max(0.0).min(c(t::FAR));
        let new = xy + c(t::HEIGHT_WEIGHT) * f32w((f64::from(height(i)) / 8.0 - c(query[2])).abs());
        visit(i);
        if best == -1 || new < score {
            score = f32w(new);
            best = i as i64;
        }
        i += 1 + (-2 - (xy * c(t::LOCATOR_SKIP)).trunc() as i64).max(0) as usize;
    }
    while best >= 0 {
        adjust(best as usize);
        let k = best as usize;
        if flags & 1 != 0 && remaining(k) < tolerance {
            best += 1;
        } else if flags & 2 != 0 && remaining(k) > tolerance {
            best -= 1;
        } else {
            break;
        }
        if !(0..n as i64).contains(&best) {
            best = -1;
            break;
        }
    }
    Found {
        index: best as i32,
        score: score as f32,
    }
}

/// `0x43C490`'s arcsine to an angle word, by the band table `0x7EA628`.
pub fn asin16(value: f32) -> u16 {
    let negative = value < 0.0;
    let value = c(value.abs());
    if value >= 1.0 {
        return if negative { 0xC000 } else { 0x4000 };
    }
    let q = (value * c(t::WORD_SCALE)).trunc() as i64;
    let mut step: i64 = 0x8000;
    let mut upper: i64 = 0x8000;
    let mut band = 0;
    while q >= upper && band < 11 {
        step >>= 1;
        upper += step;
        band += 1;
    }
    let lower = upper - step;
    let cell = (q - lower) >> (11 - band);
    let anchor = lower + (step >> 4) * cell;
    let (angle, slope) = t::ARCSINE[(band * 16 + cell) as usize];
    let correction =
        ((value - anchor as f64 * c(t::WORD_STEP)) * c(slope) * c(t::ARCSINE_CORRECTION)).trunc()
            as i64;
    let result = (i64::from(angle) - correction) & 0xFFFF;
    (if negative { -result } else { result } & 0xFFFF) as u16
}

/// `0x43E6D0`: a vector's heading word by the arcsine, as the steering's
/// errors and the context rows read it (the slip angle's is
/// `ai_driver::velocity_heading`, `0x43C570`).
pub fn heading16(x: f32, y: f32) -> u16 {
    let signs = u8::from(x < 0.0) ^ if y < 0.0 { 3 } else { 0 };
    let total_raw = c(x) * c(x) + c(y) * c(y);
    let total = f32w(total_raw);
    let threshold = c(t::HEADING_EPSILON);
    let a = if c(x).abs() > c(y).abs() {
        let v = if total_raw > threshold && y != 0.0 {
            (c(y).abs() / total.sqrt()) as f32
        } else {
            0.0
        };
        i64::from(asin16(v))
    } else {
        let v = if total_raw > threshold && x != 0.0 {
            (c(x).abs() / total.sqrt()) as f32
        } else {
            0.0
        };
        0x4000 - i64::from(asin16(v))
    };
    ((match signs {
        0 => a,
        3 => -a,
        1 => 0x8000 - a,
        _ => 0x8000 + a,
    }) & 0xFFFF) as u16
}

/// What the context rows need of an element: its node, its own offsets
/// (the centre line and lanes 2 to 5) and its coordinate.
#[derive(Clone, Debug, PartialEq)]
pub struct RowElement {
    pub node: Node,
    pub along: f32,
    pub coord: f32,
    /// Stored as `f32`s; kept wide as the research's vectors hand them.
    pub extra: [f64; 5],
}

/// A logical lane's slot in the five offsets: 0 is the centre, 2 to 5 the
/// lanes; anything else has none.
pub fn lane_slot(lane: i32) -> Option<usize> {
    match lane {
        0 => Some(0),
        2..=5 => Some(lane as usize - 1),
        _ => None,
    }
}

fn extra_of(extra: &[f64; 5], lane: i32) -> f64 {
    lane_slot(lane).map_or(0.0, |slot| extra[slot])
}

#[derive(Clone, Debug, PartialEq)]
pub struct Projected {
    pub index: i32,
    pub coord: f32,
    pub lateral: f32,
    pub visited: Vec<usize>,
}

/// A position's coordinate along the elements and lateral from a lane's
/// line (`0x419B20`): the locator's nearest element, projected on its node.
pub fn projected(elements: &[RowElement], p: [f32; 3], lane: i32) -> Projected {
    let mut points = Vec::with_capacity(elements.len());
    let mut heights = Vec::with_capacity(elements.len());
    for e in elements {
        points.push(
            geometry(
                &e.node,
                e.along,
                0.0,
                lane,
                extra_of(&e.extra, lane),
                false,
                None,
            )
            .point,
        );
        heights.push(e.node.height);
    }
    let zeros = vec![0.0; elements.len()];
    let found = locate(&points, &heights, &zeros, p, 0, 0.0, 0);
    if found.index < 0 {
        return Projected {
            index: -1,
            coord: 0.0,
            lateral: 0.0,
            visited: found.visited,
        };
    }
    let e = &elements[found.index as usize];
    let n = &e.node;
    let tangent = [
        f64::from(n.direction[0]) * scale(),
        f64::from(n.direction[1]) * scale(),
    ];
    let dx = c(p[0]) - c(n.xy[0]);
    let dy = c(p[1]) - c(n.xy[1]);
    let along = dx * tangent[0] + dy * tangent[1];
    let raw = f32w(dx * tangent[1] - dy * tangent[0]);
    let base = n.lane_base(lane.max(0) as usize);
    Projected {
        index: found.index,
        coord: ((c(e.coord) - c(e.along)) + along) as f32,
        lateral: (raw - (base + extra_of(&e.extra, lane))) as f32,
        visited: found.visited,
    }
}

fn normalized(v: [f32; 3]) -> [f64; 3] {
    let v = [c(v[0]), c(v[1]), c(v[2])];
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length != 0.0 {
        [
            f32w(v[0] / length),
            f32w(v[1] / length),
            f32w(v[2] / length),
        ]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// A uniform curve held at run time (`0x5764D0`), as the tuning's tables.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub min: f32,
    pub reciprocal: f32,
    pub values: Vec<f32>,
}

impl Curve {
    pub fn at(&self, x: f64) -> f64 {
        let x = f32w(x);
        let at = f32w((x - c(self.min)) * c(self.reciprocal));
        if at < 0.0 {
            return c(self.values[0]);
        }
        let index = at.trunc() as usize;
        if index >= self.values.len() - 1 {
            return c(self.values[self.values.len() - 1]);
        }
        let fraction = at - index as f64;
        c(self.values[index]) * (1.0 - fraction) + c(self.values[index + 1]) * fraction
    }
}

/// A car's available acceleration (`0x5AACD0`): the curve at its
/// normalised speed, less the drag, capped at the cutoff, and gravity's
/// share along its motion (a belt car's along the spline's derivative).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acceleration {
    pub normalized_speed: f32,
    pub curve_value: f32,
    pub resistance: f32,
    pub capped: bool,
    pub grade: f64,
    pub result: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn acceleration(
    speed: f32,
    scale: f32,
    curve: &Curve,
    loss: f32,
    drag: f32,
    mass: f32,
    cutoff: f32,
    velocity: [f32; 3],
    heading: [f32; 3],
    belt: bool,
    derivative: [f32; 3],
    spline_count: usize,
) -> Acceleration {
    let s = f32w(c(speed) / c(scale));
    let mut a = f32w(curve.at(s));
    let resistance = f32w((1.0 - c(loss)) * c(drag) * s * s / c(mass));
    let capped = cutoff > 0.0 && s >= c(cutoff) && a > resistance;
    if capped {
        a = resistance;
    }
    let u = if belt {
        if spline_count >= 2 {
            normalized(derivative)
        } else {
            [1.0, 0.0, 0.0]
        }
    } else {
        normalized([
            (c(velocity[0]) + c(heading[0])) as f32,
            (c(velocity[1]) + c(heading[1])) as f32,
            (c(velocity[2]) + c(heading[2])) as f32,
        ])
    };
    let grade = -c(t::GRAVITY) * u[2];
    Acceleration {
        normalized_speed: s as f32,
        curve_value: a as f32,
        resistance: resistance as f32,
        capped,
        grade,
        result: a - resistance + grade,
    }
}

/// Another car's acceleration along its velocity (`0x4038D0`), its whole
/// size when still.
pub fn other_acceleration(velocity: [f32; 3], accel: [f32; 3]) -> f64 {
    let speed = f32w(
        (c(velocity[0]) * c(velocity[0])
            + c(velocity[1]) * c(velocity[1])
            + c(velocity[2]) * c(velocity[2]))
        .sqrt(),
    );
    if speed < c(t::STILL) {
        return (c(accel[0]) * c(accel[0]) + c(accel[1]) * c(accel[1]) + c(accel[2]) * c(accel[2]))
            .sqrt();
    }
    let u = normalized(velocity);
    c(accel[1]) * u[1] + c(accel[2]) * u[2] + c(accel[0]) * u[0]
}

/// The closing test over the horizon (`0x403A40`): admitted when the gap is
/// under what the relative speed and acceleration close in it.
pub fn closing(
    distance: f32,
    relative_speed: f32,
    own_accel: f32,
    other_accel: f64,
    heading_dot: f64,
    horizon: f32,
) -> (f64, bool) {
    let relative = if heading_dot > 0.0 {
        c(own_accel) - other_accel
    } else {
        c(own_accel) + other_accel
    };
    let h = c(horizon);
    let limit = -((h * relative * c(t::HALF) + c(relative_speed)) * h);
    (limit, c(distance) < limit)
}

/// A car's bounds (`0x5AACD0`): a box (3) its centre less and plus its
/// extent, a point (4), or a group (1) its members' corners.
#[derive(Clone, Debug, PartialEq)]
pub enum Bounds {
    Box {
        center: [f32; 3],
        extent: [f32; 3],
    },
    Point([f32; 3]),
    Members {
        members: Vec<[f32; 3]>,
        origin: Option<[f32; 3]>,
    },
}

pub fn bounds(b: Option<&Bounds>) -> [[f32; 3]; 2] {
    match b {
        None => [[0.0; 3]; 2],
        Some(Bounds::Box { center, extent }) => {
            let mut out = [[0.0; 3]; 2];
            for k in 0..3 {
                out[0][k] = (c(center[k]) - c(extent[k])) as f32;
                out[1][k] = (c(center[k]) + c(extent[k])) as f32;
            }
            out
        }
        Some(Bounds::Point(p)) => [*p, *p],
        Some(Bounds::Members { members, origin }) => {
            let points: Vec<[f32; 3]> = members
                .iter()
                .map(|p| match origin {
                    Some(o) => [
                        (c(p[0]) - c(o[0])) as f32,
                        (c(p[1]) - c(o[1])) as f32,
                        (c(p[2]) - c(o[2])) as f32,
                    ],
                    None => *p,
                })
                .collect();
            let mut out = [points[0], points[0]];
            for p in &points {
                for k in 0..3 {
                    out[0][k] = out[0][k].min(p[k]);
                    out[1][k] = out[1][k].max(p[k]);
                }
            }
            out
        }
    }
}

/// A car's half width and half length across the racer's heading
/// (`0x591620`): its bounds' halves blended by the squared cosine.
pub fn extent(b: Option<&Bounds>, object_heading: i64, self_heading: i64) -> [f32; 2] {
    let [lo, hi] = bounds(b);
    let hx = f32w((c(hi[0]) - c(lo[0])) * c(t::HALF));
    let hy = f32w((c(hi[1]) - c(lo[1])) * c(t::HALF));
    let cosine = sine16(object_heading - self_heading + 0x4000);
    let w = cosine * cosine;
    [
        (w * hy + (1.0 - w) * hx) as f32,
        ((1.0 - w) * hy + w * hx) as f32,
    ]
}

/// A vector turned into the route's frame.
pub fn rotate(v: [f32; 3], route_angle: i64) -> [f32; 2] {
    let a = (0x4000 - route_angle) & 0xFFFF;
    let cosine = f32w(sine16(a + 0x4000));
    let sine = f32w(sine16(a));
    [
        (cosine * c(v[0]) - sine * c(v[1])) as f32,
        (sine * c(v[0]) + cosine * c(v[1])) as f32,
    ]
}

/// A car about the racer, as the context rows read it.
#[derive(Clone, Debug, PartialEq)]
pub struct RowObject {
    pub id: i32,
    /// The car, `None` for an object without one.
    pub car: Option<i32>,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub heading: [f32; 3],
    pub accel: [f32; 3],
    pub route: f32,
    pub bounds: Option<Bounds>,
    /// `+0x998` set or `+0x550` clear: a car the rows pass over.
    pub flag998: bool,
    pub flag550: bool,
}

/// The racer itself.
#[derive(Clone, Debug, PartialEq)]
pub struct RowSelf {
    pub car: Option<i32>,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub heading: [f32; 3],
    pub accel: [f32; 3],
    pub speed: f32,
    pub body_angle: i64,
    pub route: f32,
    /// A lapped route: the route gap taken the short way round.
    pub wrap: Option<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i32,
    pub car: Option<i32>,
    /// The velocity's difference in the route's frame.
    pub dv: [f32; 2],
    pub halfwidth: f32,
    pub halflength: f32,
    pub coord: f32,
    pub lat0: f32,
    pub lanes: [f32; 4],
    pub index: i32,
    pub key: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    CarGate,
    Capacity,
    Distance,
    RouteGap,
    Accepted,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rows {
    pub rows: Vec<Row>,
    pub active: i32,
    pub limit: usize,
    pub radius: f32,
    pub admissions: Vec<(i32, Admission)>,
}

fn row_lateral(row: &Row, lane: i32) -> f64 {
    match lane {
        0 => c(row.lat0),
        2..=5 => c(row.lanes[lane as usize - 2]),
        _ => 0.0,
    }
}

/// The context rows (`0x6148E0`): each car within the radius (the horizon
/// times the racer's speed, at least `radius_min`) or closing on it, and
/// within three radii along the route, projected onto the collection; at
/// most 15 others, the racer's own row making 16; sorted by the signed
/// squared gap, farthest ahead first.
pub fn context_rows(
    elements: &[RowElement],
    objects: &[RowObject],
    me: &RowSelf,
    lane: i32,
    radius_min: f32,
    horizon: f32,
) -> Rows {
    if elements.is_empty() {
        return Rows {
            rows: Vec::new(),
            active: -1,
            limit: 15,
            radius: 0.0,
            admissions: Vec::new(),
        };
    }
    let own = projected(elements, me.position, lane);
    let own_index = own.index.max(0) as usize;
    let direction = elements[own_index].node.direction;
    let tangent = [
        f32w(f64::from(direction[0]) * scale()) as f32,
        f32w(f64::from(direction[1]) * scale()) as f32,
    ];
    let own_rot = rotate(me.velocity, i64::from(heading16(tangent[0], tangent[1])));
    let own_acc = f32w(
        c(me.accel[0]) * c(me.heading[0])
            + c(me.accel[1]) * c(me.heading[1])
            + c(me.accel[2]) * c(me.heading[2]),
    ) as f32;
    let radius = f32w(c(radius_min).max(f32w(c(horizon) * c(me.speed))));
    let mut rows = Vec::new();
    let mut admissions = Vec::new();
    let mut limit = 15;
    for o in objects {
        let is_self = o.car.is_some() && o.car == me.car;
        if is_self {
            limit = 16;
        }
        if o.car.is_some() && (o.flag998 || !o.flag550) && !is_self {
            admissions.push((o.id, Admission::CarGate));
            continue;
        }
        if rows.len() >= limit {
            admissions.push((o.id, Admission::Capacity));
            continue;
        }
        let d = [
            f32w(c(o.position[0]) - c(me.position[0])),
            c(o.position[1]) - c(me.position[1]),
            c(o.position[2]) - c(me.position[2]),
        ];
        let distance = f32w((d[1] * d[1] + d[2] * d[2] + d[0] * d[0]).sqrt()) as f32;
        let dv = [
            f32w(c(o.velocity[0]) - c(me.velocity[0])),
            f32w(c(o.velocity[1]) - c(me.velocity[1])),
            f32w(c(o.velocity[2]) - c(me.velocity[2])),
        ];
        let mut rv = f32w((dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt());
        let dot = c(o.heading[0]) * c(me.heading[0]) + c(o.heading[1]) * c(me.heading[1]);
        if dot < 0.0 {
            rv = -rv;
        }
        let mut delta = c(o.route) - c(me.route);
        if let Some((half_length, route_length)) = me.wrap {
            if delta < -c(half_length) {
                delta += c(route_length);
            } else if delta > c(half_length) {
                delta -= c(route_length);
            }
        }
        let delta = f32w(delta.abs());
        let (_, admit) = closing(
            distance,
            rv as f32,
            own_acc,
            other_acceleration(o.velocity, o.accel),
            dot,
            horizon,
        );
        if !(c(distance) <= radius || admit) {
            admissions.push((o.id, Admission::Distance));
            continue;
        }
        if delta > radius * c(t::THREE) {
            admissions.push((o.id, Admission::RouteGap));
            continue;
        }
        let pr = projected(elements, o.position, 0);
        let pe = &elements[pr.index.max(0) as usize];
        let ot = [
            f32w(f64::from(pe.node.direction[0]) * scale()) as f32,
            f32w(f64::from(pe.node.direction[1]) * scale()) as f32,
        ];
        let orot = rotate(o.velocity, i64::from(heading16(ot[0], ot[1])));
        let mut lanes = [0.0f32; 4];
        for (slot, k) in (2..=5).enumerate() {
            lanes[slot] = projected(std::slice::from_ref(pe), o.position, k).lateral;
        }
        let ext = extent(
            if o.car.is_some() {
                o.bounds.as_ref()
            } else {
                None
            },
            i64::from(heading16(o.heading[0], o.heading[1])),
            me.body_angle,
        );
        let mut row = Row {
            id: o.id,
            car: o.car,
            dv: [
                (c(orot[0]) - c(own_rot[0])) as f32,
                (c(orot[1]) - c(own_rot[1])) as f32,
            ],
            halfwidth: ext[0],
            halflength: ext[1],
            coord: pr.coord,
            lat0: pr.lateral,
            lanes,
            index: pr.index,
            key: 0.0,
        };
        let gap = f32w(c(row.coord) - c(own.coord));
        let lateral = row_lateral(&row, lane) - c(own.lateral);
        let squared = gap * gap + lateral * lateral;
        row.key = if gap < 0.0 { -squared } else { squared } as f32;
        rows.push(row);
        admissions.push((o.id, Admission::Accepted));
    }
    // A stable sort, descending, as the original's insertion leaves ties.
    rows.sort_by(|a, b| {
        b.key
            .partial_cmp(&a.key)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let active = rows
        .iter()
        .rposition(|r| r.car.is_some() && r.car == me.car)
        .map_or(-1, |i| i as i32);
    Rows {
        rows,
        active,
        limit,
        radius: radius as f32,
        admissions,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every word from 0 to 1 and its negative: `0x43C490` reads band 11's
    /// cells 16 to 31 past the 192nd (runs 0135 and 0136, v70: the rain's
    /// pose took a value within 16 words of 1 and the device died), and the
    /// angle never falls as the value rises.
    #[test]
    fn the_arcsine_takes_every_word_to_one() {
        let mut last = 0u16;
        for q in 0..=0x1_0000u32 {
            let value = q as f32 / 65536.0;
            let angle = asin16(value);
            assert!(angle >= last, "{q:#X}: {angle:#X} after {last:#X}");
            assert_eq!(asin16(-value), angle.wrapping_neg(), "{q:#X}");
            last = angle;
        }
        assert_eq!(asin16(1.0), 0x4000);
        assert_eq!(asin16(65535.0 / 65536.0) & 0xFF00, 0x3F00);
    }
}
