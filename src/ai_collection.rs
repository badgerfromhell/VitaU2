//! An opponent's collection (item 160, S3 of
//! `tools/research-opponents/OPPONENTS.md`): its next stretch of road laid
//! out as up to 40 elements along the original's driving-line nodes, as the
//! race run reads it (`tools/research-races/RACES.md` R4, `0x428030`).
//!
//! Each element sits on a node at a coordinate (metres along the
//! collection) with five lateral offsets, the centre line's and lanes 2 to
//! 5's, and five speeds. The refresh prunes the elements behind the racer
//! (`0x419670`) and the zero-length tail (`0x40A620`), extends the
//! collection along the network (`0x422220`: node steps and connections
//! `0x41EC20`, the admission and gap fillers `0x418C50`, `0x418DA0`, a
//! special connection's turn `0x41EE20`), bridges the filled gaps with
//! Hermite curves (`0x41A180`), seeds and propagates the speeds
//! (`0x40A8C0`, `0x40A6E0`), builds each corner's record (`0x422780`,
//! `0x41F8E0`, `0x419000`) and the lateral bounds (`0x41FD50`).
//!
//! The arithmetic follows the research's transliterations
//! (`r4_collection_*_vectors.py`, `r4_connection_vectors.py`,
//! `r4_corner_vectors.py`): wide intermediates, `f32` stores where the
//! instructions store. Two places follow the executable over the
//! transliteration (the worklog, 2026-10-05): the speed seeder starts at the
//! first element whose speed is unset, and the bridge's lane loops end at
//! `b - 1` like the centre's (the slot it reads, `S+0x18`, is rewritten by
//! `0x41A85F` with a push outstanding).

use std::collections::BTreeMap;

use crate::ai_planner::{geometry, lane_slot, mapped, projection_tangent, scale, Curve, Node};
use crate::ai_planner_tables as t;
use crate::ai_steering::f32w;

fn c(value: f32) -> f64 {
    f64::from(value)
}

/// The collection's capacity (`0x40AA20`).
pub const CAPACITY: usize = 40;

/// The logical lanes with offsets: the centre line and lanes 2 to 5.
pub const LANES: [i32; 5] = [0, 2, 3, 4, 5];

/// The `i8` a byte reads as.
pub fn i8_of(x: i64) -> i64 {
    ((x + 128) & 255) - 128
}

/// One element of the collection (0x80 bytes in the original).
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub node: Node,
    /// The node before, for a reversed element's direction.
    pub previous: Option<Node>,
    /// `+0x54`: metres along the collection.
    pub coord: f32,
    /// `+0x58`: metres past the node.
    pub along: f32,
    pub reverse: bool,
    pub segment: i32,
    pub index: i32,
    /// The five lanes' own lateral offsets.
    pub extra: [f32; 5],
    /// `+0x74`: a gap filler's mark, bridged by `0x41A180`.
    pub flag74: u8,
    /// `+0x60`: the connection taken onto this element.
    pub connection: i32,
    /// `+0x40`: the five lanes' speeds, `-1` unset.
    pub speeds: [f32; 5],
    /// `+0x18` .. `+0x3C`: the envelope's lateral bounds by lane
    /// (`0x41FD50`), the lateral step's limits.
    pub bounds: LaneBounds,
}

impl Element {
    /// `0x418A50`'s constructor.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        node: Node,
        coord: f32,
        along: f32,
        reverse: bool,
        segment: i32,
        index: i32,
        extra: [f32; 5],
        connection: i32,
    ) -> Element {
        Element {
            node,
            previous: None,
            coord,
            along,
            reverse,
            segment,
            index,
            extra,
            flag74: 0,
            connection,
            speeds: [t::SPEED_UNSET; 5],
            bounds: [[0.0; 2]; 5],
        }
    }

    pub fn extra_of(&self, lane: i32) -> f64 {
        lane_slot(lane).map_or(0.0, |slot| c(self.extra[slot]))
    }

    /// The length to the next node, a reversed element's the previous
    /// node's.
    pub fn length(&self) -> f64 {
        let source = if self.reverse {
            self.previous.as_ref().unwrap_or(&self.node)
        } else {
            &self.node
        };
        f64::from(source.length) / 256.0
    }

    /// A point `coord` along the collection and `offset` across a lane.
    pub fn point(&self, coord: f32, offset: f32, lane: i32) -> [f32; 3] {
        let along = f32w((c(coord) + c(self.along)) - c(self.coord)) as f32;
        geometry(
            &self.node,
            along,
            offset,
            lane,
            self.extra_of(lane),
            self.reverse,
            self.previous.as_ref(),
        )
        .point
    }

    /// The element's own point on a lane.
    pub fn lane_point(&self, lane: i32) -> [f32; 2] {
        let p = geometry(
            &self.node,
            self.along,
            0.0,
            lane,
            self.extra_of(lane),
            self.reverse,
            self.previous.as_ref(),
        )
        .point;
        [p[0], p[1]]
    }

    /// An XY's coordinate along the collection (`0x40AE30`).
    pub fn projection(&self, xy: [f32; 2]) -> f64 {
        let direction = projection_tangent(&self.node, self.previous.as_ref(), self.reverse);
        let delta = [c(xy[0]) - c(self.node.xy[0]), c(xy[1]) - c(self.node.xy[1])];
        (c(self.coord) - c(self.along)) + (delta[0] * direction[0] + delta[1] * direction[1])
    }

    /// An XY's offset from a lane's line (`0x4123C0`).
    pub fn offset(&self, xy: [f64; 2], lane: i32) -> f64 {
        let n = &self.node;
        let tangent = projection_tangent(n, self.previous.as_ref(), self.reverse);
        let raw =
            f32w((f32w(xy[0]) - c(n.xy[0])) * tangent[1] - (f32w(xy[1]) - c(n.xy[1])) * tangent[0]);
        let slot = if self.reverse && lane == 0 {
            1
        } else if self.reverse {
            lane + 4
        } else {
            lane
        };
        raw - (n.lane_base(slot as usize) + self.extra_of(lane))
    }

    /// A lane's raw lateral bounds (`0x40B1F0` .. `0x40B840`): the node's
    /// widths less the lane's line; lane -1 reads the slope byte as its
    /// lane, as the getter's unclamped index does.
    pub fn raw_bounds(&self, lane: i32) -> [f64; 2] {
        let n = &self.node;
        let slot = mapped(self.reverse, lane);
        let byte = if slot == -1 {
            n.slopes[1]
        } else {
            n.lanes[slot as usize]
        };
        let base = f64::from(byte) * f64::from(n.widths[0].max(n.widths[1])) / 32768.0;
        let extra = if LANES.contains(&lane) {
            self.extra_of(lane)
        } else {
            0.0
        };
        let (mut left, mut right) = (
            f64::from(n.widths[0]) / 256.0,
            f64::from(n.widths[1]) / 256.0,
        );
        if self.reverse {
            std::mem::swap(&mut left, &mut right);
        }
        [-left - (base + extra), right - (base + extra)]
    }

    /// [`Element::raw_bounds`] of the five lanes, the node's widths read
    /// once.
    pub fn lanes_raw_bounds(&self) -> [[f64; 2]; 5] {
        let n = &self.node;
        let wider = f64::from(n.widths[0].max(n.widths[1]));
        let (mut left, mut right) = (
            f64::from(n.widths[0]) / 256.0,
            f64::from(n.widths[1]) / 256.0,
        );
        if self.reverse {
            std::mem::swap(&mut left, &mut right);
        }
        std::array::from_fn(|slot| {
            let byte = n.lanes[mapped(self.reverse, LANES[slot]) as usize];
            let line = f64::from(byte) * wider / 32768.0 + c(self.extra[slot]);
            [-left - line, right - line]
        })
    }

    /// The element's tangent, at its start or end (`0x4122C0`'s axis).
    pub fn virtual_tangent(&self, start: bool) -> [f32; 2] {
        if start != self.reverse {
            let source = self.previous.as_ref().unwrap_or(&self.node);
            [
                f32w(-f64::from(source.direction[0]) * scale()) as f32,
                f32w(-f64::from(source.direction[1]) * scale()) as f32,
            ]
        } else {
            [
                f32w(f64::from(self.node.direction[0]) * scale()) as f32,
                f32w(f64::from(self.node.direction[1]) * scale()) as f32,
            ]
        }
    }
}

/// A corner's record (0x80 bytes): its element index `+0x74`, side `+0x7D`,
/// coordinate `+0x5C`, points and the intervals' element bytes.
pub type Record = [u8; 0x80];

pub fn record_f32(r: &Record, at: usize) -> f32 {
    f32::from_le_bytes(r[at..at + 4].try_into().unwrap())
}

pub fn put_f32(r: &mut Record, at: usize, value: f64) {
    r[at..at + 4].copy_from_slice(&(value as f32).to_le_bytes());
}

fn record_xy(r: &Record, at: usize) -> [f32; 2] {
    [record_f32(r, at), record_f32(r, at + 4)]
}

/// The collection: its elements, the active and selected indices (`AD`,
/// `AE`), the special builder's coordinate `+0x354` and the corners'
/// records.
#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    pub elements: Vec<Element>,
    pub ad: i64,
    pub ae: i64,
    pub special_coord: f32,
    pub records: Vec<Record>,
}

/// The typed copy keeps the destination's two padding bytes.
fn copy_record(destination: &mut Record, source: &Record) {
    destination[..0x7E].copy_from_slice(&source[..0x7E]);
}

fn compact(records: &mut Vec<Record>, remove: impl Fn(&Record) -> bool) {
    let mut n = records.len();
    let mut i = 0;
    while i < n {
        if remove(&records[i]) {
            for j in i..n - 1 {
                let next = records[j + 1];
                copy_record(&mut records[j], &next);
            }
            n -= 1;
        } else {
            i += 1;
        }
    }
    records.truncate(n);
}

/// The elements before `remove` dropped (`0x419670`): the rest's
/// coordinates and the records' coordinates rebased, the indices and the
/// records' element bytes shifted, a record left behind removed.
pub fn prune(collection: &mut Collection, remove: usize) {
    if remove >= collection.elements.len() {
        return;
    }
    let base = f32w(c(collection.elements[remove].coord));
    collection.elements.drain(..remove);
    for e in &mut collection.elements {
        e.coord = (f32w(c(e.coord)) - base) as f32;
    }
    let r = remove as i64;
    let count = collection.elements.len() as i64;
    collection.ad = i8_of((i8_of(collection.ad) - r).max(0));
    collection.ae = i8_of((i8_of(collection.ae) - r).max(0));
    let shifted = c(collection.special_coord) - base;
    collection.special_coord = if shifted >= 0.0 {
        shifted as f32
    } else {
        -99999.0
    };
    for row in &mut collection.records {
        row[0x74] = (i64::from(row[0x74]) - r) as u8;
        for at in [0x5C, 0x28, 0x2C, 0x30, 0x34, 0x38] {
            let value = c(record_f32(row, at)) - base;
            put_f32(row, at, value);
        }
        for at in 0x75..0x7D {
            row[at] = ((count - 1).min(i8_of(i64::from(row[at]) - r).max(0)) & 255) as u8;
        }
    }
    compact(&mut collection.records, |row| {
        i8_of(i64::from(row[0x74])) < 0
    });
}

/// The tail's gap fillers dropped (`0x40A620`), and any record past the
/// new end: from the last element back, each whose `along` (`+0x58`) is
/// more than 0.001 from 0 is deleted, the walk stopping at the first node
/// element (`fabs; fcomp 0x78435C; test ah,0x41; jnp` at `0x40A638`..
/// `0x40A648`). Until 2026-11-29 the port kept the fillers and popped the
/// node elements, so at a junction with fillers each plan re-made the
/// next road's first node from a filler, carrying its line's offset round
/// and round (item 180: the racers 7.5 m off lane 0 at the drift's 309).
pub fn cleanup(collection: &mut Collection) {
    while collection
        .elements
        .last()
        .is_some_and(|e| c(e.along).abs() > c(t::EPSILON))
    {
        collection.elements.pop();
    }
    let n = collection.elements.len() as i64;
    compact(&mut collection.records, |row| {
        i8_of(i64::from(row[0x74])) >= n
    });
}

/// One step of the speed propagation.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeedStep {
    pub index: usize,
    pub neighbor: usize,
    pub distance: f32,
    pub acceleration: f64,
    pub speeds: [f32; 5],
}

/// [`propagate`]'s steps listed.
#[cfg(test)]
pub fn speed_limits(
    elements: &mut [Element],
    start: i64,
    forward: bool,
    braking: f32,
    curve: &Curve,
) -> Vec<SpeedStep> {
    let mut steps = Vec::new();
    propagate(elements, start, forward, braking, curve, |step| {
        steps.push(step);
    });
    steps
}

/// The speeds propagated from `start` (`0x40A6E0`): forward each element's
/// centre speed at most what the acceleration curve reaches from its
/// neighbour's, backward what the braking does; the lanes' by a slope.
/// Each step to `each` (ours, item 62: every car's collection is refreshed
/// every frame, and the lists of its steps were read by the tests alone).
fn propagate(
    elements: &mut [Element],
    start: i64,
    forward: bool,
    braking: f32,
    curve: &Curve,
    mut each: impl FnMut(SpeedStep),
) {
    let n = elements.len() as i64;
    let mut j = (n - 1).min((if forward { start - 1 } else { start + 1 }).max(0));
    let mut i = start;
    while 0 <= i && i < n {
        let neighbor = elements[j as usize].speeds;
        let d = f32w(c(elements[i as usize].coord) - c(elements[j as usize].coord));
        let v = c(neighbor[0]);
        let a = if forward { curve.at(v) } else { -c(braking) };
        let radicand = v * v + (a * d) * 2.0;
        // The original takes the root of what it has; a negative radicand
        // never arises on the route's own speeds.
        let mut candidates = [radicand.max(0.0).sqrt(); 5];
        let slope = c(if forward {
            t::SPEED_RISE
        } else {
            t::SPEED_FALL
        });
        for k in 1..5 {
            candidates[k] = c(neighbor[k]) + slope * d;
        }
        let e = &mut elements[i as usize];
        for k in 0..5 {
            e.speeds[k] = c(e.speeds[k]).min(candidates[k]) as f32;
        }
        each(SpeedStep {
            index: i as usize,
            neighbor: j as usize,
            distance: d as f32,
            acceleration: a,
            speeds: e.speeds,
        });
        j = i;
        i += if forward { 1 } else { -1 };
    }
}

/// The new elements' speeds seeded from their nodes (`0x40A8C0`): from the
/// first element whose centre speed is unset, each lane's node byte, then
/// propagated forward. Returns that first element.
pub fn seed_speeds(elements: &mut [Element], curve: &Curve) -> usize {
    let first = elements
        .iter()
        .position(|e| (c(e.speeds[0]) - c(t::SPEED_UNSET)).abs() <= c(t::EPSILON))
        .unwrap_or(elements.len());
    for e in &mut elements[first..] {
        let reverse = e.reverse;
        e.speeds[0] = f32::from(e.node.speeds[usize::from(reverse)]);
        for k in 2..6 {
            e.speeds[k - 1] = f32::from(e.node.speeds[mapped(reverse, k as i32) as usize]);
        }
    }
    if first < elements.len() {
        propagate(elements, first as i64, true, 0.0, curve, |_| {});
    }
    first
}

/// What `0x418AE0` summarises of the collection's lanes.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneProgress {
    /// Each lane's end: the coordinate where it stops being available.
    pub ends: [f32; 5],
    pub intersection: i64,
    pub connection9: i64,
    pub flag21: bool,
}

/// An element's facts `0x418AE0` reads from its segment and connections.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProgressInput {
    /// The centre line's availability, forward and reversed.
    pub side: [bool; 2],
    /// The segment's lane bytes (`+0x82 + lane`, 0 to 9 unmapped), which
    /// lanes 2 to 5 read by the element's direction.
    pub lanes: [bool; 10],
    pub intersection_active: bool,
    pub connection_flags: Vec<u32>,
}

/// What `0x418AE0` asks of an element by its index, each fact only where it
/// is read (ours, item 62: the facts were worked out for every element of
/// every car every frame, a list for each and one of them all).
pub trait ProgressFacts {
    /// [`ProgressInput`]'s `side` and `lanes`: at the first element and at
    /// each of another segment than the one before.
    fn lanes(&mut self, at: usize, e: &Element) -> ([bool; 2], [bool; 10]);
    /// Its `intersection_active`, until one is.
    fn intersection(&mut self, at: usize, e: &Element) -> bool;
    /// Its `connection_flags`, in their order.
    fn connections(&mut self, at: usize, e: &Element, each: &mut dyn FnMut(u32));
}

impl ProgressFacts for &[ProgressInput] {
    fn lanes(&mut self, at: usize, _: &Element) -> ([bool; 2], [bool; 10]) {
        (self[at].side, self[at].lanes)
    }

    fn intersection(&mut self, at: usize, _: &Element) -> bool {
        self[at].intersection_active
    }

    fn connections(&mut self, at: usize, _: &Element, each: &mut dyn FnMut(u32)) {
        self[at]
            .connection_flags
            .iter()
            .for_each(|flags| each(*flags));
    }
}

pub fn lane_progress(
    elements: &[Element],
    mut facts: impl ProgressFacts,
    active: i64,
) -> LaneProgress {
    let mut ends = [99999.0f32; 5];
    let mut intersection = -1;
    let mut connection9 = -1;
    let mut flag21 = false;
    let start = i8_of(active).max(0) as usize;
    for i in start..elements.len() {
        let e = &elements[i];
        if i == start || e.segment != elements[i - 1].segment {
            let coord = if i > 0 { elements[i - 1].coord } else { 0.0 };
            let (side, lanes) = facts.lanes(i, e);
            let mut available = [side[usize::from(e.reverse)]; 5];
            for k in 2..6 {
                available[k - 1] = lanes[mapped(e.reverse, k as i32) as usize];
            }
            for (end, open) in ends.iter_mut().zip(available) {
                if !open {
                    *end = end.min(coord);
                }
            }
        }
        if intersection == -1 && facts.intersection(i, e) {
            intersection = i as i64;
        }
        if connection9 == -1 || !flag21 {
            facts.connections(i, e, &mut |flags| {
                if connection9 == -1 && flags & 15 == 9 {
                    connection9 = i as i64;
                }
                if flags & (1 << 21) != 0 {
                    flag21 = true;
                }
            });
        }
    }
    LaneProgress {
        ends,
        intersection,
        connection9,
        flag21,
    }
}

/// The lanes' bounds: `[lower, upper]` for each of the five.
pub type LaneBounds = [[f32; 2]; 5];

/// The lateral envelope (`0x41FD50`): each element's raw bounds, narrowed
/// to its successor's widened by the distance (three times on the centre
/// line when the curve turns past `0x785368`/`0x7854E0`).
/// Written into the elements, from the last back.
pub fn envelope(elements: &mut [Element], curve_value: f64) {
    let Some(last) = elements.last_mut() else {
        return;
    };
    last.bounds = last
        .lanes_raw_bounds()
        .map(|raw| [raw[0] as f32, raw[1] as f32]);
    let f = f32w(curve_value);
    for i in (0..elements.len() - 1).rev() {
        let (coord, following) = (elements[i + 1].coord, elements[i + 1].bounds);
        let e = &mut elements[i];
        let d = f32w((c(coord) - c(e.coord)) * c(t::FAR));
        let raws = e.lanes_raw_bounds();
        for (slot, lane) in LANES.iter().enumerate() {
            let [lo_raw, hi_raw] = raws[slot];
            let (mut lo, mut hi) = (f32w(lo_raw), f32w(hi_raw));
            let (lower_step, upper_step) = if *lane == 0 {
                let width = f32w(hi_raw - lo);
                if lo > 1.0 && width >= c(t::FAR) {
                    lo = 0.0;
                }
                if hi < -1.0 && width >= c(t::FAR) {
                    hi = 0.0;
                }
                (
                    if f >= c(t::ENVELOPE_POSITIVE) {
                        3.0 * d
                    } else {
                        d
                    },
                    if f <= c(t::ENVELOPE_NEGATIVE) {
                        f32w(3.0 * d)
                    } else {
                        d
                    },
                )
            } else {
                (d, d)
            };
            let [a, b] = following[slot];
            e.bounds[slot] = [
                lo.max(c(a) - lower_step) as f32,
                hi.min(c(b) + upper_step) as f32,
            ];
        }
    }
}

/// The collection's turn (`0x419E10`): the cross product of the directions
/// start to middle and middle to end, by distance or halfway.
pub fn curve(
    coords: &[f64],
    points: &[[f32; 2]],
    start: usize,
    distance: f32,
) -> (f64, Option<[usize; 3]>) {
    turn(coords.len(), |i| coords[i], |i| points[i], start, distance)
}

/// [`curve`] over `count` places whose coordinates and points are worked
/// out where they are read: three points of a collection's forty.
pub fn turn(
    count: usize,
    coords: impl Fn(usize) -> f64,
    points: impl Fn(usize) -> [f32; 2],
    start: usize,
    distance: f32,
) -> (f64, Option<[usize; 3]>) {
    if count == 0 || count < start + 2 {
        return (0.0, None);
    }
    let mut chosen = None;
    if distance >= 0.0 {
        let half = f32w(c(distance) * 0.5);
        let midpoint = (start..count)
            .find(|&i| coords(i) - coords(start) >= half)
            .map_or(-1, |i| i as i64);
        // A missing midpoint starts the end's search at 0.
        let end =
            ((midpoint + 1) as usize..count).find(|&i| coords(i) - coords(start) >= c(distance));
        if let Some(end) = end {
            let middle = if midpoint < 0 {
                count - 1
            } else {
                midpoint as usize
            };
            chosen = Some((middle, end));
        }
    }
    let (middle, end) = chosen.unwrap_or((start + (count - start) / 2, count - 1));
    let (a, b, cc) = (points(start), points(middle), points(end));
    let norm = |v: [f64; 2]| {
        let v = [f32w(v[0]), f32w(v[1])];
        let length = f32w((v[0] * v[0] + v[1] * v[1]).sqrt());
        if length != 0.0 {
            [f32w(v[0] / length), f32w(v[1] / length)]
        } else {
            [1.0, 0.0]
        }
    };
    let u = norm([c(a[0]) - c(b[0]), c(a[1]) - c(b[1])]);
    let v = norm([c(b[0]) - c(cc[0]), c(b[1]) - c(cc[1])]);
    let z = f32w(u[0] * v[1] - u[1] * v[0]);
    let magnitude = (z * z).sqrt();
    (
        if z < 0.0 { magnitude } else { -magnitude },
        Some([start, middle, end]),
    )
}

/// The bridge's anchors (`0x41A180`): back from the old tail past two
/// unmarked elements, then each pair of unmarked elements with marked ones
/// between.
#[cfg(test)]
pub fn bridge_pairs(flags: &[u8], old_count_minus1: i64) -> (usize, Vec<[usize; 2]>) {
    let marked = |j: usize| flags[j] != 0;
    let begin = bridge_begin(flags.len(), marked, old_count_minus1);
    let mut pairs = Vec::new();
    let mut at = begin;
    while let Some((pair, next)) = bridge_pair(flags.len(), marked, at) {
        pairs.push(pair);
        at = next;
    }
    (begin, pairs)
}

/// Where the anchors are looked for from.
fn bridge_begin(count: usize, marked: impl Fn(usize) -> bool, old_count_minus1: i64) -> usize {
    let mut i = (count as i64 - 1).min(old_count_minus1.max(0));
    let mut zero = 0;
    while i >= 0 && zero < 2 {
        if !marked(i as usize) {
            zero += 1;
        }
        i -= 1;
    }
    i.max(0) as usize
}

/// The next pair from `at` on, and where the one after it is looked for.
fn bridge_pair(
    count: usize,
    marked: impl Fn(usize) -> bool,
    mut at: usize,
) -> Option<([usize; 2], usize)> {
    while at < count {
        let a = (at..count).find(|&j| !marked(j)).unwrap_or(count);
        let b = (a + 1..count).find(|&j| !marked(j)).unwrap_or(count);
        if a < count && b < count && b - a > 1 {
            return Some(([a, b], b));
        }
        at = b;
    }
    None
}

/// A vector scaled to `scale` (`0x43CEB0`), its components taken as the
/// dwords the callers store.
pub fn scale_vector(v: [f64; 2], scale: f32) -> [f32; 2] {
    let v = [f32w(v[0]), f32w(v[1])];
    let ratio_raw = (v[0] * v[0] + v[1] * v[1]).sqrt() / c(scale);
    let ratio = f32w(ratio_raw);
    if ratio_raw != 0.0 {
        [(v[0] / ratio) as f32, (v[1] / ratio) as f32]
    } else {
        [1.0, 0.0]
    }
}

/// A Hermite segment's cubic (`0x574830`, `0x574C30`).
pub fn hermite(p0: f32, m0: f32, p1: f32, m1: f32) -> [f32; 4] {
    let (p0, m0, p1, m1) = (c(p0), c(m0), c(p1), c(m1));
    let d = p1 - p0;
    [
        ((m0 + m1) - (d + d)) as f32,
        ((d * c(t::THREE) - m1) - (m0 + m0)) as f32,
        m0 as f32,
        p0 as f32,
    ]
}

pub fn evaluate(coefficients: &[f32; 4], t: f32) -> f32 {
    let [a, b, cc, d] = coefficients.map(c);
    let t = c(t);
    (((t * a + b) * t + cc) * t + d) as f32
}

/// One bridged element's lane updated.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeUpdate {
    pub lane: i32,
    pub index: usize,
    pub t: f32,
    pub xy: [f32; 2],
    pub new: f32,
}

/// [`bridge_with`]'s updates listed.
#[cfg(test)]
pub fn bridge(elements: &mut [Element], old_count_minus1: i64) -> Vec<BridgeUpdate> {
    let mut updates = Vec::new();
    bridge_with(elements, old_count_minus1, |update| updates.push(update));
    updates
}

/// The marked gap fillers bridged (`0x41A180`): for each pair, each lane's
/// Hermite curve from anchor to anchor (tangents from the neighbours, or
/// the elements' own), and every element between offset onto it. Each
/// update to `each` (ours, as [`propagate`]'s).
pub fn bridge_with(
    elements: &mut [Element],
    old_count_minus1: i64,
    mut each: impl FnMut(BridgeUpdate),
) {
    let n = elements.len();
    let mut at = bridge_begin(n, |j| elements[j].flag74 != 0, old_count_minus1);
    while let Some(([a, b], next)) = bridge_pair(n, |j| elements[j].flag74 != 0, at) {
        at = next;
        let span = f32w(c(elements[b].coord) - c(elements[a].coord));
        let tangent_scale = f32w(c(t::BRIDGE_TANGENT) * span) as f32;
        if span == 0.0 {
            return;
        }
        let inverse = f32w(1.0 / span);
        let after = (b + 1..n).find(|&j| elements[j].flag74 == 0);
        let mut curves = [[[0.0f32; 4]; 2]; 5];
        for (slot, lane) in LANES.iter().enumerate() {
            let p0 = elements[a].lane_point(*lane);
            let p1 = elements[b].lane_point(*lane);
            let m0 = if a > 0 {
                let before = elements[a - 1].lane_point(*lane);
                scale_vector(
                    [c(p0[0]) - c(before[0]), c(p0[1]) - c(before[1])],
                    tangent_scale,
                )
            } else {
                let v = elements[a].virtual_tangent(true);
                scale_vector([c(v[0]), c(v[1])], tangent_scale)
            };
            let m1 = match after {
                Some(after) => {
                    let next = elements[after].lane_point(*lane);
                    scale_vector(
                        [c(next[0]) - c(p1[0]), c(next[1]) - c(p1[1])],
                        tangent_scale,
                    )
                }
                None => {
                    let v = elements[b].virtual_tangent(false);
                    scale_vector([c(v[0]), c(v[1])], tangent_scale)
                }
            };
            for k in 0..2 {
                curves[slot][k] = hermite(p0[k], m0[k], p1[k], m1[k]);
            }
        }
        for (slot, lane) in LANES.iter().enumerate() {
            for j in a + 1..b {
                let e = &elements[j];
                let tt = f32w((c(e.coord) - c(elements[a].coord)) * inverse) as f32;
                let xy = [
                    evaluate(&curves[slot][0], tt),
                    evaluate(&curves[slot][1], tt),
                ];
                let old = c(e.extra[slot]);
                let new = (e.offset([c(xy[0]), c(xy[1])], *lane) + old) as f32;
                elements[j].extra[slot] = new;
                each(BridgeUpdate {
                    lane: *lane,
                    index: j,
                    t: tt,
                    xy,
                    new,
                });
            }
        }
    }
}

/// An element appended, if there is room.
pub fn append(elements: &mut Vec<Element>, incoming: Element) -> bool {
    if elements.len() >= CAPACITY {
        return false;
    }
    elements.push(incoming);
    true
}

/// Whether a node of another segment is admitted (`0x418C50`): a node with
/// no second connection and all of flags `0x1F80000` only when it projects
/// past the last element by `0x783C70` (`0x783C6C` on a drag).
pub fn admit(elements: &[Element], incoming: &Element, lane: i32, drag: bool) -> bool {
    let Some(last) = elements.last() else {
        return true;
    };
    let n = &incoming.node;
    if n.connections[1] != 0xFFFF
        || n.flags & 0x1F8_0000 != 0x1F8_0000
        || incoming.segment == last.segment
    {
        return true;
    }
    let lane = lane.max(0);
    let p = geometry(
        n,
        incoming.along,
        0.0,
        lane,
        incoming.extra_of(lane),
        incoming.reverse,
        incoming.previous.as_ref(),
    )
    .point;
    let gap = last.projection([p[0], p[1]]) - c(last.coord);
    gap > c(if drag { t::ADMIT_DRAG } else { t::ADMIT })
}

/// The gap before an incoming element filled every 8 m (`0x418DA0`):
/// copies of the last element, marked for the bridge. Returns how many.
pub fn fillers(elements: &mut Vec<Element>, incoming: &Element) -> usize {
    let Some(anchor) = elements.last().cloned() else {
        return 0;
    };
    let gap = f32w(c(incoming.coord) - c(anchor.coord));
    let requested = ((gap / c(t::FILL_STEP)).trunc() as i64 - 1).max(0);
    let mut accumulated = 0.0;
    let mut inserted = 0;
    for _ in 0..requested {
        if elements.len() >= CAPACITY {
            break;
        }
        accumulated = f32w(accumulated + c(t::FILL_STEP));
        let mut e = Element::new(
            anchor.node,
            (c(anchor.coord) + accumulated) as f32,
            (c(anchor.along) + accumulated) as f32,
            anchor.reverse,
            anchor.segment,
            anchor.index,
            [0.0; 5],
            0,
        );
        e.previous = anchor.previous;
        e.flag74 = 1;
        append(elements, e);
        inserted += 1;
    }
    inserted
}

/// The centre offset's decay toward 0 over a distance (`0x40AA20`'s
/// caller).
pub fn decay(old: f32, distance: f32, overridden: bool) -> f32 {
    let change = c(if overridden {
        t::DECAY_OVERRIDE
    } else {
        t::DECAY
    }) * c(distance);
    let old = c(old);
    let candidate = if old > 0.0 {
        old - change
    } else {
        old + change
    };
    let keep = if old > 0.0 {
        candidate > 0.0
    } else {
        candidate < 0.0
    };
    if keep {
        candidate as f32
    } else {
        0.0
    }
}

/// A new element's offsets clamped inside its road (`0x418A50`'s setup).
pub fn setup(e: &mut Element) {
    let n = e.node;
    let (mut left, mut right) = (
        f64::from(n.widths[0]) / 256.0,
        f64::from(n.widths[1]) / 256.0,
    );
    if e.reverse {
        std::mem::swap(&mut left, &mut right);
    }
    for (slot, lane) in LANES.iter().enumerate() {
        let base = n.lane_base(mapped(e.reverse, *lane) as usize);
        let margin = c(if *lane == 0 {
            t::SETUP_CENTRE
        } else {
            t::SETUP_LANE
        });
        let lo = f32w(margin - (left + base));
        let hi = f32w((right - base) - margin);
        e.extra[slot] = hi.min(c(e.extra[slot]).max(lo)) as f32;
    }
}

/// A connection out of a node (`0x41EC20`'s entries, `0x34122`'s records):
/// its flags (type in the low four bits, direction bit 18, a reversal bit
/// 23, special bit 26) and where it leads. `allow` and `decision` are fixed
/// answers for `Fixed`; a racer's answers are its goal's (`RoadPolicy`).
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub id: i32,
    pub flags: u32,
    pub segment: i32,
    pub index: i32,
    pub allow: bool,
    pub decision: bool,
}

/// Who answers a node step's connections: the controller's override
/// (`K.virtual44`, the goal's `virtual2C`) for each candidate, and on the
/// step's gate its cached decision (`0x41CFA0`, the goal's `virtual28` on a
/// miss).
pub trait ConnectionPolicy {
    fn allows(&mut self, connection: &Connection) -> bool;
    fn decides(&mut self, connection: &Connection, direction: u8, mode: u8) -> bool;
}

/// The connections' own fixed answers.
pub struct Fixed;

impl ConnectionPolicy for Fixed {
    fn allows(&mut self, connection: &Connection) -> bool {
        connection.allow
    }

    fn decides(&mut self, connection: &Connection, _direction: u8, _mode: u8) -> bool {
        connection.decision
    }
}

/// One route of the network: its nodes, the connections at each, and its
/// availability bytes (`+0x74`.. the lanes', `+0x82` and `+0x86` a
/// direction's).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Segment {
    pub nodes: Vec<Node>,
    pub connections: BTreeMap<i32, Vec<Connection>>,
    pub availability: Vec<u8>,
    /// `+0x70`: bit 6 enabled, bit 10 closed to the goal.
    pub flags: u32,
}

impl Segment {
    pub fn available(&self, at: usize) -> bool {
        self.availability.get(at).is_some_and(|b| *b != 0)
    }
}

pub type Network = BTreeMap<i32, Segment>;

/// The connection of id `id` a step from `e` took: the original reads it by
/// its number; here it is among the node's own, one id one connection
/// wherever it is listed, so the network is not looked through for it (item
/// 62: 855 routes at each junction a racer's collection crosses).
fn taken<'a>(network: &'a Network, e: &Element, id: Option<i32>) -> Option<&'a Connection> {
    let own = network.get(&e.segment)?.connections.get(&e.index);
    own.into_iter()
        .flatten()
        .find(|c| Some(c.id) == id)
        .or_else(|| find_connection(network, id))
}

fn find_connection(network: &Network, id: Option<i32>) -> Option<&Connection> {
    let id = id?;
    network
        .values()
        .flat_map(|segment| segment.connections.values().flatten())
        .find(|c| c.id == id)
}

/// A node step's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub segment: i32,
    pub index: i32,
    /// 1 forward, 0 reversed.
    pub direction: u8,
    pub connection: Option<i32>,
    pub success: bool,
    pub stamp: f32,
    pub policy_calls: usize,
}

/// One step along the network (`0x41EC20`): a type-3 connection the other
/// way stops it; a connection of the other direction is taken if allowed
/// (a special one is asked only past `0x783C64` of its last stamp); else on
/// to the next node.
#[allow(clippy::too_many_arguments)]
pub fn node_step(
    segment: i32,
    index: i32,
    direction: u8,
    count: usize,
    connections: &[Connection],
    last_coord: Option<f32>,
    stamp: f32,
    mode: u8,
    policy: &mut dyn ConnectionPolicy,
) -> Step {
    let mut policy_calls = 0;
    for connection in connections {
        let flags = connection.flags;
        let bit = ((flags >> 18) & 1) as u8;
        if flags & 15 == 3 && bit != direction {
            return Step {
                segment,
                index,
                direction,
                connection: None,
                success: false,
                stamp,
                policy_calls,
            };
        }
        if bit == direction {
            continue;
        }
        let mut allow = policy.allows(connection);
        let special = flags & (1 << 26) != 0;
        if !allow
            && (!special
                || mode != 0
                || last_coord.is_some_and(|last| c(last) - c(stamp) > c(t::SPECIAL_STAMP)))
        {
            policy_calls += 1;
            allow = policy.decides(connection, direction, mode);
        }
        if allow {
            return Step {
                segment: connection.segment,
                index: connection.index,
                direction: direction ^ ((flags >> 23) & 1) as u8,
                connection: Some(connection.id),
                success: true,
                stamp: if special {
                    last_coord.unwrap_or(0.0)
                } else {
                    stamp
                },
                policy_calls,
            };
        }
    }
    let index = index + if direction != 0 { 1 } else { -1 };
    let success = if direction != 0 {
        0 <= index && (index as usize) < count
    } else {
        index >= 0
    };
    Step {
        segment,
        index,
        direction,
        connection: None,
        success,
        stamp,
        policy_calls,
    }
}

/// A network step from an element, and the node it lands on with the one
/// before.
pub struct NetworkStep {
    pub step: Step,
    pub node: Option<(Node, Node)>,
}

pub fn network_step(
    e: &Element,
    network: &Network,
    elements: &[Element],
    stamp: f32,
    mode: u8,
    policy: &mut dyn ConnectionPolicy,
) -> NetworkStep {
    let segment = &network[&e.segment];
    let empty = Vec::new();
    let connections = segment.connections.get(&e.index).unwrap_or(&empty);
    let step = node_step(
        e.segment,
        e.index,
        u8::from(!e.reverse),
        segment.nodes.len(),
        connections,
        elements.last().map(|last| last.coord),
        stamp,
        mode,
        policy,
    );
    let node = step.success.then(|| {
        let nodes = &network[&step.segment].nodes;
        let index = step.index as usize;
        (nodes[index], nodes[index.saturating_sub(1)])
    });
    NetworkStep { step, node }
}

/// The special builder's summary, kept for the corner it records.
#[derive(Clone, Debug, PartialEq)]
pub struct Special {
    pub branch: SpecialBranch,
    pub m: f32,
    pub g: f32,
    pub h: f32,
    pub side: bool,
    pub selected_lane: i32,
    pub initial_t: f32,
    pub incoming_appended: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialBranch {
    EmptyAfterTrim,
    Record,
    /// Five records held: the turn built, no record written.
    RecordsFull,
    Cycle,
}

/// A special connection's turn (`0x41EE20`): the collection trimmed back to
/// where the turn begins (its radius off the nearer road edge), extended in
/// 3 m copies up to it, the incoming element advanced until it reaches the
/// turn's exit point, and the corner's record written: its coordinate, the
/// centre's and each lane's apex.
pub fn special(
    collection: &mut Collection,
    incoming: Element,
    network: &Network,
    record_image: Option<&Record>,
    stamp: &mut f32,
    mode: u8,
    policy: &mut dyn ConnectionPolicy,
) -> Special {
    let es = &mut collection.elements;
    let mut b = incoming;
    let a = es.last().unwrap().clone();
    let boundary = |e: &Element, side: usize| -> [f32; 2] {
        let n = &e.node;
        let base = n.lane_base(mapped(e.reverse, 2) as usize);
        let lateral = f32w((base + e.extra_of(2)) + f32w(e.raw_bounds(2)[side]));
        let along = f32w((c(e.coord) + c(e.along)) - c(e.coord)) as f32;
        let p = geometry(
            n,
            along,
            lateral as f32,
            -1,
            0.0,
            e.reverse,
            e.previous.as_ref(),
        )
        .point;
        [p[0], p[1]]
    };
    let edges = [
        boundary(&a, 0),
        boundary(&a, 1),
        boundary(&b, 0),
        boundary(&b, 1),
    ];
    let a_left = f32w(b.projection(edges[0]));
    let a_right = f32w(b.projection(edges[1]));
    let b_left = f32w(a.projection(edges[2]));
    let b_right = a.projection(edges[3]);
    let m = f32w(b_left.min(b_right));
    let side = a_left > a_right;
    let g = f32w((c(t::SPECIAL_RADIUS) * c(t::SPECIAL_RADIUS) * c(t::HALF)).sqrt());
    let mut md = c(t::FAR).min(g);
    let mut ds = [0.0f64; 4];
    for (k, lane) in (2..=5).enumerate() {
        let bound = a.raw_bounds(lane)[if side { 0 } else { 1 }];
        let d = f32w((bound.abs() * bound.abs() * c(t::HALF)).sqrt() + c(t::SPECIAL_LANE));
        ds[k] = d;
        md = md.min(d);
    }
    let h = f32w(md + m);
    let mut summary = Special {
        branch: SpecialBranch::Record,
        m: m as f32,
        g: g as f32,
        h: h as f32,
        side,
        selected_lane: -1,
        initial_t: 0.0,
        incoming_appended: false,
    };
    while es
        .last()
        .is_some_and(|last| c(last.coord) > h - c(t::SPECIAL_STEP))
    {
        es.pop();
    }
    if es.is_empty() {
        summary.incoming_appended = append(es, b);
        summary.branch = SpecialBranch::EmptyAfterTrim;
        return summary;
    }
    while c(es.last().unwrap().coord) < h - 2.0 * c(t::SPECIAL_STEP) && es.len() < CAPACITY {
        let a = es.last().unwrap();
        let mut copy = Element::new(
            a.node,
            (c(a.coord) + 3.0) as f32,
            (c(a.along) + 3.0) as f32,
            a.reverse,
            a.segment,
            a.index,
            a.extra,
            0,
        );
        copy.previous = a.previous;
        append(es, copy);
    }
    let a = es.last().unwrap().clone();
    let center_coord = f32w(g + m) as f32;
    let pick = if side { 0 } else { 1 };
    let bound = a.raw_bounds(0)[pick];
    let off = f32w(if side { bound + g } else { bound - g }) as f32;
    let center = a.point(center_coord, off, 0);
    let mut lane_points = [[0.0f32; 2]; 4];
    for (k, lane) in (2..=5).enumerate() {
        let bound = a.raw_bounds(lane)[pick];
        let d = ds[k];
        let p = a.point(
            f32w(d + m) as f32,
            f32w(if side { bound + d } else { bound - d }) as f32,
            lane,
        );
        lane_points[k] = [p[0], p[1]];
    }
    let availability = &network[&b.segment];
    let k = if side {
        -1
    } else {
        [5, 4, 3, 2]
            .into_iter()
            .find(|lane| availability.available(0x82 + mapped(b.reverse, *lane) as usize))
            .unwrap_or(-1)
    };
    summary.selected_lane = k;
    let selected = if k != -1 {
        lane_points[(k - 2) as usize]
    } else {
        [center[0], center[1]]
    };
    let mut tt = f32w((b.projection(selected) - c(b.coord)) + 3.0);
    summary.initial_t = tt as f32;
    let mut seen = Vec::new();
    while b.length() < tt {
        let key = (
            b.segment,
            b.index,
            b.reverse,
            b.coord.to_bits(),
            b.along.to_bits(),
        );
        if seen.contains(&key) {
            summary.branch = SpecialBranch::Cycle;
            return summary;
        }
        seen.push(key);
        let moved = network_step(&b, network, es, *stamp, mode, policy);
        *stamp = moved.step.stamp;
        let Some((node, previous)) = moved.node else {
            break;
        };
        let reverse = moved.step.direction == 0;
        if b.reverse != reverse {
            b = Element::new(
                node,
                b.coord,
                b.along,
                reverse,
                moved.step.segment,
                moved.step.index,
                [0.0; 5],
                0,
            );
        } else {
            b.node = node;
            b.segment = moved.step.segment;
            b.index = moved.step.index;
        }
        b.previous = Some(previous);
        b.coord = 0.0;
        b.along = 0.0;
        b.connection = moved.step.connection.unwrap_or(0);
        tt = f32w((b.projection(selected) - c(b.coord)) + 3.0);
    }
    b.along = tt as f32;
    b.coord = (h + 3.0) as f32;
    summary.incoming_appended = append(es, b);
    // Five records already (`0x41F81C`): the turn's elements stand and no
    // record is written. The call there, `0x41A090`, only walks the
    // elements (each one's point by `0x4122C0` and its connections by
    // `0x5D43C0`, nothing stored, `ret 8`): the debug draw, compiled out.
    // R4 read it as a clear, and until 2026-12-10 the collection was
    // emptied here: the racer's route lost, a reset (the racers' sweep,
    // 4141 IND Sprint #1 at node 1049:3).
    if collection.records.len() >= 5 {
        summary.branch = SpecialBranch::RecordsFull;
        return summary;
    }
    let mut raw = record_image.copied().unwrap_or([0u8; 0x80]);
    raw[0x74] = (collection.elements.len() as i64 - 2) as u8;
    raw[0x7D] = u8::from(side);
    put_f32(&mut raw, 0x5C, m);
    put_f32(&mut raw, 0x10, c(center[0]));
    put_f32(&mut raw, 0x14, c(center[1]));
    put_f32(&mut raw, 0x30, c(center_coord));
    for (k, p) in lane_points.iter().enumerate() {
        put_f32(&mut raw, 0x3C + 8 * k, c(p[0]));
        put_f32(&mut raw, 0x40 + 8 * k, c(p[1]));
    }
    collection.records.push(raw);
    summary
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtendStop {
    Capacity,
    Target,
    StepFailed,
    SkippedStepFailed,
    IterationLimitInSkip,
    TailClearedBySpecial,
    IterationLimit,
}

/// What an extension needs besides the collection.
#[derive(Clone, Debug)]
pub struct ExtendInput<'a> {
    pub network: &'a Network,
    pub target: f32,
    pub drag: bool,
    pub lane: i32,
    pub mode: u8,
    pub decay_override: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Extended {
    pub stop: ExtendStop,
    pub coord: f32,
    pub special_coord: f32,
    pub stamp: f32,
    pub iterations: usize,
}

/// The collection extended to the target (`0x422220`): node by node along
/// the network, at least ten elements and past any special turn; a
/// connection's distance by its projection (short ones skipped, or on a
/// drag the tail given back), a special one's straight and its turn built;
/// the centre offset decayed on the lanes' roads; each element admitted,
/// gap-filled and appended. The original's shared guard stops it at 101.
pub fn extend(
    collection: &mut Collection,
    input: &ExtendInput,
    stamp: f32,
    policy: &mut dyn ConnectionPolicy,
) -> Extended {
    let network = input.network;
    let mut stamp = stamp;
    let tail = collection.elements.last().unwrap().clone();
    let mut cursor = tail.clone();
    let mut coord = tail.coord;
    let mut extra = tail.extra;
    let mut special_coord = 0.0f32;
    let mut counter = 0;
    let adopt = |step: &Step, nodes: (Node, Node)| {
        let mut e = Element::new(
            nodes.0,
            0.0,
            0.0,
            step.direction == 0,
            step.segment,
            step.index,
            [0.0; 5],
            step.connection.unwrap_or(0),
        );
        e.previous = Some(nodes.1);
        e
    };
    loop {
        let done =
            |stop: ExtendStop, coord: f32, special_coord: f32, stamp: f32, counter: usize| {
                Extended {
                    stop,
                    coord,
                    special_coord,
                    stamp,
                    iterations: counter,
                }
            };
        let es = &mut collection.elements;
        if es.len() >= CAPACITY {
            return done(ExtendStop::Capacity, coord, special_coord, stamp, counter);
        }
        if coord > input.target && es.len() >= 10 && special_coord <= coord {
            return done(ExtendStop::Target, coord, special_coord, stamp, counter);
        }
        let old = cursor.clone();
        let moved = network_step(&cursor, network, es, stamp, input.mode, policy);
        stamp = moved.step.stamp;
        let Some(nodes) = moved.node else {
            return done(ExtendStop::StepFailed, coord, special_coord, stamp, counter);
        };
        cursor = adopt(&moved.step, nodes);
        let mut connection = taken(network, &old, moved.step.connection);
        let mut origin = old.clone();
        origin.coord = 0.0;
        origin.along = 0.0;
        let distance: f32;
        if let Some(found) = connection {
            if found.flags & (1 << 26) != 0 {
                extra = [0.0; 5];
                let dx = c(old.node.xy[0]) - c(cursor.node.xy[0]);
                let dy = c(old.node.xy[1]) - c(cursor.node.xy[1]);
                distance = (dx * dx + dy * dy).sqrt() as f32;
            } else {
                let mut d = origin.projection(cursor.node.xy) as f32;
                if !input.drag {
                    let mut compare = c(d);
                    while compare < 3.0 {
                        let skipped = network_step(&cursor, network, es, stamp, input.mode, policy);
                        stamp = skipped.step.stamp;
                        let Some(nodes) = skipped.node else {
                            return done(
                                ExtendStop::SkippedStepFailed,
                                coord,
                                special_coord,
                                stamp,
                                counter,
                            );
                        };
                        connection = taken(network, &cursor, skipped.step.connection);
                        cursor = adopt(&skipped.step, nodes);
                        compare = origin.projection(cursor.node.xy);
                        d = compare as f32;
                        counter += 1;
                        if counter > 100 {
                            return done(
                                ExtendStop::IterationLimitInSkip,
                                coord,
                                special_coord,
                                stamp,
                                counter,
                            );
                        }
                    }
                } else {
                    while c(d) < 3.0 && !es.is_empty() {
                        if es.len() >= 2 {
                            let delta = c(es[es.len() - 1].coord) - c(es[es.len() - 2].coord);
                            d = (c(d) + delta) as f32;
                            coord = (c(coord) - delta) as f32;
                        } else {
                            d = 0.0;
                            coord = 0.0;
                        }
                        es.pop();
                    }
                }
                distance = d;
            }
        } else {
            distance = match es.last() {
                Some(last) => (last.projection(cursor.node.xy) - c(last.coord)) as f32,
                None => old.length() as f32,
            };
            let segment = &network[&cursor.segment];
            let r = usize::from(cursor.reverse);
            if segment.available(0x74 + 8 * r) || segment.available(0x75 + 8 * r) {
                extra[0] = decay(extra[0], distance, input.decay_override);
            }
        }
        let mut incoming = Element::new(
            cursor.node,
            (c(distance) + c(coord)) as f32,
            0.0,
            cursor.reverse,
            cursor.segment,
            cursor.index,
            extra,
            cursor.connection,
        );
        incoming.previous = cursor.previous;
        setup(&mut incoming);
        if connection.is_some_and(|found| found.flags & (1 << 26) != 0) {
            special(
                collection, incoming, network, None, &mut stamp, input.mode, policy,
            );
            let Some(last) = collection.elements.last() else {
                return done(
                    ExtendStop::TailClearedBySpecial,
                    coord,
                    special_coord,
                    stamp,
                    counter,
                );
            };
            cursor = last.clone();
            coord = (c(cursor.coord) + c(distance)) as f32;
            special_coord = coord;
        } else if admit(&collection.elements, &incoming, input.lane, input.drag) {
            fillers(&mut collection.elements, &incoming);
            coord = incoming.coord;
            append(&mut collection.elements, incoming);
        }
        counter += 1;
        if counter > 100 {
            return done(
                ExtendStop::IterationLimit,
                coord,
                special_coord,
                stamp,
                counter,
            );
        }
    }
}

/// The corner interval's write (`0x41F8E0`).
pub fn interval(elements: &[Element], r: &mut Record, distance: f32, mode: u8) -> bool {
    let n = elements.len() as i64;
    let d = c(distance);
    let positive = d > 0.0;
    let b = i8_of(i64::from(r[0x74])) + i64::from(positive);
    if !(0..n).contains(&b) {
        return false;
    }
    let base = c(record_f32(r, 0x5C));
    let full = f32w(base + d);
    let half = f32w(base + d * c(t::HALF));
    let coord = |i: i64| c(elements[i as usize].coord);
    let mut m = b;
    let (starts, ends, far);
    if positive {
        while coord(m) < half && m < n - 1 {
            m += 1;
        }
        let mut f = m;
        while coord(f) < full && f < n - 1 {
            f += 1;
        }
        far = f;
        starts = [b, (m - 1).max(b)];
        ends = [m, (f - 1).max(m)];
    } else {
        while coord(m) > half && m > 0 {
            m -= 1;
        }
        let mut f = m;
        while coord(f) > full && f > 0 {
            f -= 1;
        }
        far = f;
        starts = [(f + 1).min(m), m];
        ends = [(m + 1).min(b), b];
    }
    let clamp = |v: i64| (n - 1).min(v.max(0)) as u8;
    if mode == 1 {
        let e = &elements[m as usize];
        let [lo, hi] = e.raw_bounds(0);
        let outward = r[0x7D] != 0;
        let wanted = f32w(
            (if outward {
                c(t::CORNER_OFFSET)
            } else {
                -c(t::CORNER_OFFSET)
            }) - c(e.extra[0]),
        );
        let off = f32w(if outward {
            wanted.min(hi - c(t::CORNER_MARGIN))
        } else {
            wanted.max(lo + c(t::CORNER_MARGIN))
        }) as f32;
        let mid = e.point(half as f32, off, 0);
        let fe = &elements[far as usize];
        let far_xy = fe.point(full as f32, -fe.extra[0], 0);
        let (mid_at, far_at, half_at, full_at, begin) = if positive {
            (0x18, 0x20, 0x34, 0x38, 0x77)
        } else {
            (0x08, 0x00, 0x2C, 0x28, 0x75)
        };
        put_f32(r, mid_at, c(mid[0]));
        put_f32(r, mid_at + 4, c(mid[1]));
        put_f32(r, far_at, c(far_xy[0]));
        put_f32(r, far_at + 4, c(far_xy[1]));
        put_f32(r, half_at, half);
        put_f32(r, full_at, full);
        r[begin] = clamp(starts[0]);
        r[begin + 1] = clamp(starts[1]);
        r[begin + 4] = clamp(ends[0]);
        r[begin + 5] = clamp(ends[1]);
    }
    true
}

fn element_tangent(e: &Element, start: bool) -> [f32; 2] {
    if e.segment != -1 && e.index != -1 {
        e.virtual_tangent(start)
    } else {
        [0.0, 1.0]
    }
}

/// The corner's centre line smoothed (`0x419000`): four Hermite segments
/// through the record's five points, each element of an interval offset
/// onto its segment.
pub fn smooth(elements: &mut [Element], r: &Record) -> Vec<BridgeUpdate> {
    let n = elements.len();
    let mut updates = Vec::new();
    if n == 0 {
        return updates;
    }
    let ps: Vec<[f32; 2]> = (0..5).map(|i| record_xy(r, 8 * i)).collect();
    let cs: Vec<f64> = (0..5).map(|i| c(record_f32(r, 0x28 + 4 * i))).collect();
    let ds: Vec<f64> = (0..4).map(|i| cs[i + 1] - cs[i]).collect();
    let spans: Vec<f64> = ds.iter().map(|d| f32w(*d)).collect();
    let raw: Vec<f64> = ds
        .iter()
        .map(|d| (d * c(t::BRIDGE_TANGENT)).max(1.0))
        .collect();
    let scales: Vec<f64> = raw.iter().map(|v| f32w(*v)).collect();
    let mut begin_scales = scales.clone();
    begin_scales[0] = f32w(scales[0] * c(t::CORNER_END_SCALE));
    let mut end_scales = scales.clone();
    end_scales[3] = f32w(raw[3] * c(t::CORNER_END_SCALE));
    let starts: Vec<i64> = (0x75..0x79).map(|at| i8_of(i64::from(r[at]))).collect();
    let ends: Vec<i64> = (0x79..0x7D).map(|at| i8_of(i64::from(r[at]))).collect();
    let mut end_tangents = Vec::new();
    for i in 0..3 {
        end_tangents.push(scale_vector(
            [
                f32w(c(ps[i + 2][0]) - c(ps[i + 1][0])),
                f32w(c(ps[i + 2][1]) - c(ps[i + 1][1])),
            ],
            end_scales[i] as f32,
        ));
    }
    let last = ends[3];
    let v = if 0 <= last && last <= n as i64 - 2 {
        let e = &elements[last as usize + 1];
        let p = e.point(e.coord, 0.0, 0);
        // Each difference stored to a dword before `0x43CEB0` (N57b B15;
        // `scale_vector` rounds its input too, so the store is explicit
        // here, not a change).
        [f32w(c(p[0]) - c(ps[4][0])), f32w(c(p[1]) - c(ps[4][1]))]
    } else {
        let v = element_tangent(&elements[n - 1], false);
        [c(v[0]), c(v[1])]
    };
    end_tangents.push(scale_vector(v, end_scales[3] as f32));
    for i in 0..4 {
        let (a, b) = (starts[i], ends[i]);
        let s = spans[i];
        if s <= c(t::STILL) || !(0..n as i64).contains(&a) || !(0..n as i64).contains(&b) {
            continue;
        }
        let v = if a > 0 {
            let e = &elements[a as usize - 1];
            let p = e.point(e.coord, 0.0, 0);
            // Stored to dwords before `0x43CEB0` (N57b B15).
            [f32w(c(ps[i][0]) - c(p[0])), f32w(c(ps[i][1]) - c(p[1]))]
        } else {
            let v = element_tangent(&elements[0], true);
            [c(v[0]), c(v[1])]
        };
        let m = scale_vector(v, begin_scales[i] as f32);
        let curves = [
            hermite(ps[i][0], m[0], ps[i + 1][0], end_tangents[i][0]),
            hermite(ps[i][1], m[1], ps[i + 1][1], end_tangents[i][1]),
        ];
        let inverse = f32w(1.0 / s);
        for j in a as usize..=b as usize {
            let tt = f32w((c(elements[j].coord) - cs[i]) * inverse) as f32;
            let xy = [evaluate(&curves[0], tt), evaluate(&curves[1], tt)];
            let old = c(elements[j].extra[0]);
            let new = (elements[j].offset([c(xy[0]), c(xy[1])], 0) + old) as f32;
            elements[j].extra[0] = new;
            updates.push(BridgeUpdate {
                lane: 0,
                index: j,
                t: tt,
                xy,
                new,
            });
        }
    }
    updates
}

/// Two lines' crossing (`0x5D46E0`).
pub fn intersection(a: [f32; 2], b: [f32; 2], cc: [f32; 2], d: [f32; 2]) -> Option<[f32; 2]> {
    let u = [c(b[0]) - c(a[0]), c(b[1]) - c(a[1])];
    let v = [c(d[0]) - c(cc[0]), c(d[1]) - c(cc[1])];
    let det = u[0] * v[1] - u[1] * v[0];
    if det == 0.0 {
        return None;
    }
    let tt = f32w(((c(a[1]) - c(cc[1])) * v[0] - (c(a[0]) - c(cc[0])) * v[1]) / det);
    Some([
        (c(a[0]) + f32w(u[0]) * tt) as f32,
        (c(a[1]) + f32w(u[1]) * tt) as f32,
    ])
}

/// The signed curvature through three points (`0x5D4770`): the crossing of
/// the two chords' perpendicular bisectors.
pub fn curvature(p: [f32; 2], q: [f32; 2], r: [f32; 2]) -> f64 {
    let u = [f32w(c(p[0]) - c(q[0])), f32w(c(p[1]) - c(q[1]))];
    let v = [f32w(c(r[0]) - c(q[0])), f32w(c(r[1]) - c(q[1]))];
    let a = [(c(q[0]) + u[0] * 0.5) as f32, (c(q[1]) + u[1] * 0.5) as f32];
    let cc = [(c(q[0]) + v[0] * 0.5) as f32, (c(q[1]) + v[1] * 0.5) as f32];
    let b = [(c(a[0]) + u[1]) as f32, (c(a[1]) - u[0]) as f32];
    let d = [(c(cc[0]) + v[1]) as f32, (c(cc[1]) - v[0]) as f32];
    let Some(center) = intersection(a, b, cc, d) else {
        return 0.0;
    };
    let dx = c(q[0]) - c(center[0]);
    let dy = c(q[1]) - c(center[1]);
    let radius = (dx * dx + dy * dy).sqrt().max(c(t::EPSILON));
    let k = 1.0 / radius;
    if v[1] * u[0] - v[0] * u[1] < 0.0 {
        -k
    } else {
        k
    }
}

/// A corner's speed (`0x5D46A0`): the grip over the curvature, at most the
/// cap.
pub fn corner_speed(grip: f32, k: f32, cap: f32) -> f32 {
    let mass = c(grip) * c(t::CORNER_GRIP);
    (mass / (mass / (c(cap) * c(cap))).max(c(k).abs())).sqrt() as f32
}

/// The highest a corner's speed goes (`0x422780`'s literal).
pub const CORNER_CAP: f32 = 60.0;
/// The lanes' speed at a corner (`0x422780`'s literal).
pub const CORNER_LANE_SPEED: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerStop {
    Completed,
    /// An empty collection: the smoothing reads its tail.
    RequiresTail,
    ElementOutOfRange,
    NegativeRoot,
}

/// The corners' records processed (`0x422780`): each record's intervals 75
/// and 10 m either side, the centre line smoothed through them, the
/// curvature's speed at the apex, and the speeds braked into and
/// accelerated out of it.
pub fn process_corners(
    elements: &mut [Element],
    records: &mut [Record],
    grip: f32,
    braking: f32,
    curve: &Curve,
) -> CornerStop {
    for r in records.iter_mut() {
        r[0x75..0x7D].fill(0xFF);
        for at in [0x28, 0x2C, 0x34, 0x38] {
            put_f32(r, at, -1.0);
        }
        let far = c(t::CORNER_FAR_DISTANCE) as f32;
        let near = c(t::CORNER_NEAR_DISTANCE) as f32;
        for (d, mode) in [(-far, 1), (far, 1), (-near, 2), (near, 2)] {
            interval(elements, r, d, mode);
        }
        if elements.is_empty() {
            return CornerStop::RequiresTail;
        }
        smooth(elements, r);
        let n = elements.len() as i64;
        let i = i8_of(i64::from(r[0x74]));
        let j = i + 1;
        let v = if i <= n - 2 {
            let k = curvature(record_xy(r, 8), record_xy(r, 0x10), record_xy(r, 0x18));
            corner_speed(grip, k as f32, CORNER_CAP)
        } else {
            CORNER_CAP
        };
        put_f32(r, 0x60, c(v));
        for at in (0x64..0x74).step_by(4) {
            put_f32(r, at, c(CORNER_LANE_SPEED));
        }
        for idx in [i, j] {
            if idx != -1 && !(0..n).contains(&idx) {
                return CornerStop::ElementOutOfRange;
            }
        }
        let base = c(record_f32(r, 0x5C));
        let dl = if i != -1 {
            f32w(c(elements[i as usize].coord) - base)
        } else {
            0.0
        };
        let dr = if j != -1 {
            f32w(c(elements[j as usize].coord) - base)
        } else {
            0.0
        };
        let square = f32w(c(v) * c(v));
        let acceleration = curve.at(c(v));
        let roots = [
            square - 2.0 * dl * c(braking),
            square + 2.0 * dr * acceleration,
        ];
        if roots[0].min(roots[1]) < 0.0 {
            return CornerStop::NegativeRoot;
        }
        let central = [f32w(roots[0].sqrt()), f32w(roots[1].sqrt())];
        let low = f32w(dl * c(t::SPEED_FALL));
        let high = dr * c(t::SPEED_RISE);
        let candidates = [
            [central[0], f32w(6.0 + low)],
            [central[1], f32w(6.0 + high)],
        ];
        for (idx, cand) in [(i, candidates[0]), (j, candidates[1])] {
            if idx == -1 {
                continue;
            }
            let e = &mut elements[idx as usize];
            e.speeds[0] = c(e.speeds[0]).min(cand[0]) as f32;
            for k in 1..5 {
                e.speeds[k] = c(e.speeds[k]).min(cand[1]) as f32;
            }
        }
        propagate(elements, i - 1, false, braking, curve, |_| {});
        propagate(elements, j + 1, true, braking, curve, |_| {});
    }
    CornerStop::Completed
}

/// The goal's random draw (`0x43C170`): the state's xorshift, and the old
/// state's draw in `[0, maximum)`.
pub fn random(old: u32, maximum: f32) -> (u32, f64) {
    let q = old ^ 0x1D87_2B41;
    let r = (q >> 5) ^ q;
    let state = (r << 27) ^ r ^ q;
    let draw = f64::from(old % 0x7FFF_FFFF) * c(t::RANDOM_SCALE) * c(maximum);
    (state, draw)
}

/// A lane connection's availability by the lane and direction bits
/// (`0x41D0E0`).
pub fn lane_policy(flags: u32, lane: i32, availability: &[u8]) -> (bool, usize) {
    let (lane, base) = if !(2..=9).contains(&lane) {
        (2, 0x82)
    } else if ((flags >> 23) ^ (flags >> 18)) & 1 != 0 {
        (lane, 0x86)
    } else {
        (lane, 0x82)
    };
    let at = base + lane as usize;
    (availability[at] != 0, at)
}

/// A skill's connection thresholds, GLOBALB.BUN's AI tuning (`+0x524` a row
/// of 0x68 bytes): game content, read from the data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thresholds {
    pub a: f32,
    pub b: f32,
    pub c: f32,
}

/// What the connection goal reads (`0x413CC0`).
#[derive(Clone, Debug, PartialEq)]
pub struct GoalInput {
    pub flags: u32,
    pub descriptor_type: i32,
    pub segment_flags: u32,
    pub track_gate: f32,
    pub race_ticks: i64,
    pub start_gate: bool,
    pub setup_mode: bool,
    pub lane: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalBranch {
    Forced,
    Restricted,
    Time,
    Lane,
    Type4,
    A,
    B,
    C,
    AboveC,
}

/// Whether to take a connection (`0x413CC0`): forced, restricted or held
/// by the race's start; a lane connection by availability while set up;
/// otherwise a draw, under a third or a half for type 4, against the
/// skill's thresholds for the rest. Returns the value, its branch and the
/// draw's new seed when one was drawn.
pub fn goal(
    input: &GoalInput,
    thresholds: &Thresholds,
    availability: &[u8],
    seed: u32,
    draw: Option<f64>,
) -> (bool, GoalBranch, Option<u32>) {
    let typ = input.flags & 15;
    if typ == 2 || (typ == 8 && input.descriptor_type == 1) {
        return (true, GoalBranch::Forced, None);
    }
    if input.segment_flags & (1 << 10) != 0
        || matches!(typ, 5 | 7 | 10)
        || input.flags & (1 << 20) != 0
    {
        return (false, GoalBranch::Restricted, None);
    }
    let gate = c(input.track_gate);
    if (gate == -1.0 && input.start_gate)
        || (gate != -1.0 && input.race_ticks as f64 * c(t::TICK_SECONDS) <= gate)
    {
        return (false, GoalBranch::Time, None);
    }
    if typ == 4 && input.setup_mode {
        let (value, _) = lane_policy(input.flags, input.lane, availability);
        return (value, GoalBranch::Lane, None);
    }
    let (state, sampled) = random(seed, 1.0);
    let d = draw.unwrap_or(sampled);
    if typ == 4 {
        let threshold = if input.flags & (1 << 27) != 0 {
            f64::from(0.333f32)
        } else {
            0.5
        };
        return (d < threshold, GoalBranch::Type4, Some(state));
    }
    let (value, branch) = if d <= c(thresholds.a) {
        (typ == 1, GoalBranch::A)
    } else if d <= c(thresholds.b) {
        (typ == 0, GoalBranch::B)
    } else if d <= c(thresholds.c) {
        (false, GoalBranch::C)
    } else {
        (typ == 0, GoalBranch::AboveC)
    };
    (value, branch, Some(state))
}

/// Goal 3's decision (`0x414070`, "Steer player in drag race", vtable
/// `0x784830`'s `+0x28` through `0x41BCA0`): types 2, 8 and 0 taken; 5, 7
/// and 10 refused; a type 4 by the request's lane on the destination
/// (`0x40DA10`, [`lane_policy`]); any other refused. No gate, no draw.
pub fn human_takes(flags: u32, lane: i32, availability: &[u8]) -> bool {
    match flags & 15 {
        2 | 8 | 0 => true,
        4 => lane_policy(flags, lane, availability).0,
        _ => false,
    }
}

/// The connection cache (`0x41CFA0`): 16 words of an id, its value, a
/// valid and a kept bit.
#[derive(Clone, Debug, PartialEq)]
pub struct Cached {
    pub value: u8,
    pub decision_calls: usize,
    pub callback58_calls: usize,
    pub explicit: i32,
    pub overflow_counter: u32,
    pub overflow_callbacks: bool,
    pub hit: Option<usize>,
    pub write_slot: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
pub fn cached(
    flags: u32,
    connection_id: u32,
    direction: u8,
    mode: u8,
    words: &mut [u32; 16],
    decision: impl FnOnce() -> u8,
    cache_enabled: bool,
    override64: u8,
    overflow_counter: u32,
    explicit_enabled: bool,
    explicit_old: i32,
) -> Cached {
    let id = connection_id & 0xFFFF;
    let mut result = Cached {
        value: 0,
        decision_calls: 0,
        callback58_calls: 0,
        explicit: explicit_old,
        overflow_counter,
        overflow_callbacks: false,
        hit: None,
        write_slot: None,
    };
    if u32::from(direction == 0) != (flags >> 18) & 1 || flags & 15 == 3 {
        return result;
    }
    if mode != 0 {
        result.value = override64;
        return result;
    }
    if cache_enabled {
        for (i, w) in words.iter().enumerate() {
            if w & 1 != 0 && (w >> 4) & 0x1FFF == id {
                result.value = ((w >> 3) & 1) as u8;
                result.hit = Some(i);
                return result;
            }
        }
    }
    let value = decision();
    result.value = value;
    result.decision_calls = 1;
    result.callback58_calls = usize::from(value != 0);
    if value != 0 && explicit_enabled && (flags >> 16) & 3 == 2 {
        result.explicit = id as i32;
    }
    if cache_enabled {
        let slot = match words.iter().position(|w| w & 1 == 0) {
            Some(slot) => slot,
            None => {
                result.overflow_counter = overflow_counter + 1;
                result.overflow_callbacks = overflow_counter < 10;
                0
            }
        };
        words[slot] =
            ((id & 0x1FFF) << 4) | ((u32::from(value) & 1) << 3) | (words[slot] & 0xFFFE_0003) | 3;
        result.write_slot = Some(slot);
    }
    result
}

/// The cache's entries for connections no longer present invalidated,
/// unless kept (`0x40DA10`).
pub fn cache_cleanup(words: &mut [u32; 16], present: &[u32]) {
    for w in words.iter_mut() {
        if *w & 1 != 0 && *w & 4 == 0 && !present.contains(&((*w >> 4) & 0x1FFF)) {
            *w &= 0xFFFF_FFFE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_curve() -> Curve {
        Curve {
            min: 0.0,
            reciprocal: 0.01,
            values: vec![2.0, 2.0],
        }
    }

    /// Pruning, the tail's cleanup, the speeds' propagation and the lanes'
    /// summary (`r4_collection_vectors`).
    #[test]
    fn the_cleanup_drops_the_tails_fillers() {
        let element = |along: f32, index: i32| {
            Element::new(Node::default(), 0.0, along, false, 1, index, [0.0; 5], -1)
        };
        let collection = |alongs: &[f32]| Collection {
            elements: alongs
                .iter()
                .enumerate()
                .map(|(k, &along)| element(along, k as i32))
                .collect(),
            ad: 0,
            ae: 0,
            special_coord: 0.0,
            records: Vec::new(),
        };
        // A node, two fillers 8 and 16 m past it: the fillers go.
        let mut tail = collection(&[0.0, 8.0, 16.0]);
        cleanup(&mut tail);
        assert_eq!(tail.elements.len(), 1);
        // The next road's nodes after them: nothing goes.
        let mut whole = collection(&[0.0, 8.0, 16.0, 0.0, 0.0]);
        cleanup(&mut whole);
        assert_eq!(whole.elements.len(), 5);
    }

    /// `0x40A8C0`: the scan stops at the first element whose centre speed is
    /// within `0x78435C` of `-1` (`test ah,41 / jnp` at `0x40A905` jumps on
    /// less or equal), seeds it and every later one from its node, then
    /// propagates forward from it (`0x40AA06`).
    #[test]
    fn the_speed_seeder_starts_at_the_first_unset_element() {
        let mut node = Node::default();
        node.speeds = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        let mut elements: Vec<Element> = (0..4)
            .map(|i| {
                let mut e = Element::new(node, 10.0 * i as f32, 5.0, false, i, 0, [0.0; 5], 0);
                e.speeds = [100.0; 5];
                e
            })
            .collect();
        elements[2].speeds[0] = -1.0;
        assert_eq!(seed_speeds(&mut elements, &default_curve()), 2);
        assert_eq!(elements[0].speeds, [100.0; 5]);
        assert_eq!(elements[1].speeds, [100.0; 5]);
        assert_eq!(elements[2].speeds, [0.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(elements[3].speeds, [0.0, 2.0, 3.0, 4.0, 5.0]);
        // A reversed element reads its lanes' mapped bytes; a speed an ulp
        // off -1 still counts as unset.
        elements[3].reverse = true;
        elements[3].speeds[0] = f32::from_bits((-1.0f32).to_bits() - 1);
        assert_eq!(seed_speeds(&mut elements, &default_curve()), 3);
        assert_eq!(elements[3].speeds[0], 1.0);
        for (k, seeded) in [6.0f64, 7.0, 8.0, 9.0].into_iter().enumerate() {
            let carried = f64::from(elements[2].speeds[k + 1]) + f64::from(t::SPEED_RISE) * 10.0;
            assert_eq!(elements[3].speeds[k + 1], seeded.min(carried) as f32);
        }
        let mut set = elements.clone();
        for e in &mut set {
            e.speeds[0] = 0.0;
        }
        assert_eq!(seed_speeds(&mut set, &default_curve()), 4);
    }
}
