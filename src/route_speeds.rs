//! The driving lines' speeds as the original builds them when a race or
//! free roam loads (`tools/research-ai-line/REPORT.md` task 2): every node's
//! lane-0 speed byte (`+0x2C` forward, `+0x2D` reverse) rewritten from the
//! line's curvature and the field's braking and grip, then smoothed by ten
//! rounds of braking and acceleration envelopes. The files' own bytes (100
//! on every node of Street X) are never what a racer reads.
//!
//! - `0x57A650` -> `0x5E9E80(track)` -> `0x5DDFC0`, then `0x5E8780(0x32)`.
//! - **The level** (`0x5DE042`): the lowest class over the race's AI
//!   participants (`0x5B5330`, 0 the best), over the humans with none, 3
//!   with neither ([`level`]).
//! - **Braking and grip** (`0x5D4C30`): the track type's row
//!   (`0x7A4660 + 0x20 type`, the type from the track's flags `+0x94`,
//!   [`track_type`]) times the level's braking `[12, 10.6, 9.3, 8]` and grip
//!   `[3.7, 3.4, 3.1, 2.8]`, an SUV's `[10, 9, 8, 6]` and `[3, 3, 3, 2]` when
//!   any AI participant is one.
//! - **The level's curve** (`0x5A78E0`, GLOBALB chunk `0x34A33`): the top
//!   speed and 64 accelerations over 0 to it ([`LevelCurve`]).
//! - **The records** (`0x5E8780`, `0x5D4A20`): a `0x190`-byte record for
//!   each node of a route whose `+0x70` has bit 6 and not bit 9, in the
//!   routes' order; per direction up to three `0x40`-byte entries
//!   (`rec + 0x10 + (3 dir + k) 0x40`, the counts at `+4` and `+6`), each
//!   with its own next and previous entry (`+0x20`, `+0x24`). Entry 0 is
//!   linked to the nodes either side along the route, the reverse
//!   direction backward. The speed byte is the node's (`+0x2C + dir`),
//!   shared by all the direction's entries. The line point is the lane's
//!   offset across the node (`0x5E3EA0`; `0x5DD360` forward, `0x5DD490`
//!   reverse, whose direction and grade are the node before's, `0x401AA0`,
//!   `0x40D310` through `0x5D89F0`; the racing-line optimiser `0x5E39D0` is
//!   off, `0x4679` = 0).
//! - **The junctions** (`0x5E8AF5`..`0x5E8EB1`), every connection in id
//!   order (`link_junctions`). Never linked: types 7 and 8, bit 26, a
//!   route (either end) whose `+0x70` has bit 9 or 10, and an end in the
//!   source's own route, which type 3 always is (`0x5D86D0` leads a type 3
//!   by its source's pair). `d` = bit 18, the far end's `d'` = bit 23 ^ bit
//!   18; the source node's flag bit (`d` ? 11 : 18) and the destination's
//!   (`d'` ? 11 : 18) must be set. When the connection back from the
//!   destination to the source (`0x5D8760`) is a type 2, the destination's
//!   entry 0 loses its previous entry and that record's `d'` entries their
//!   next. A type 2 continues: the source's old next record's `d` entries
//!   lose their previous entry, and entry 0 leads to the destination's
//!   entry 0, or to a new copy of its last entry (`0x5D4CE0`) when entry 0
//!   is already entered. Any other type branches: the source gains a copy
//!   of its last entry, which leads to the destination's entry 0, or to a
//!   new copy of the destination's last entry when entry 0 is entered.
//! - **The byte** (`0x5D4AD0`, `0x5D4770`, `0x5D8F00`): per entry, the
//!   curvature of the circle through the first points 30 m behind and
//!   ahead along its own links (`0x5E5AA0`, `0x876D24` = 900, at most ten
//!   steps), 0 without a next or a previous entry; the byte is the lowest
//!   over the direction's entries of `trunc(sqrt(9.8 grip / max(|k|, 9.8
//!   grip / top^2)))`, so a fork takes its slowest way.
//! - **The envelopes** (`0x5D4B80`, `0x5D9070`): with each entry's
//!   neighbours 1 m away, ten rounds of `v <= sqrt(v_next^2 + 2 d braking)`
//!   and `v <= sqrt(v_prev^2 + 2 d a(v_prev))` on the shared bytes, `d` the
//!   3D distance between the points, each stored truncated: the records
//!   first to last, braking in reverse and accelerating forward, then last
//!   to first, braking forward and accelerating in reverse (`0x5E9250`..
//!   `0x5E92BE`).
//!
//! Ours: each round's connection pass (`0x5E90B0`..`0x5E923A`: for every
//! connection past the linker's route tests, `0x5D8FC0` on the source's
//! record and `0x5D9140` on the destination's, with their inner walks) is
//! left out; it changes no byte in any of the 226 route files
//! (`tools/research-ai-line/junctions/j8_sweep.py`).

use crate::ai_planner::{axes, geometry, Node};
use crate::ai_route::RouteFile;
use std::collections::HashMap;

/// GLOBALB's level curves (`0x599440` binds it).
pub const LEVEL_CURVES_CHUNK: u32 = 0x0003_4A33;
const LEVEL_RECORD: usize = 0x10C;
const LEVEL_VALUES: usize = 64;
const G: f64 = 9.800_000_190_734_863;
/// `0x876D24` for the byte's neighbours (`0x7A4788`), then the envelopes'.
const NEIGHBOUR_FAR: f64 = 900.0;
const NEIGHBOUR_NEAR: f64 = 1.0;
const NEIGHBOUR_STEPS: usize = 10;
const ROUNDS: usize = 10;

const BRAKING: [f64; 4] = [12.0, 10.6, 9.3, 8.0];
const BRAKING_SUV: [f64; 4] = [10.0, 9.0, 8.0, 6.0];
const GRIP: [f64; 4] = [3.7, 3.4, 3.1, 2.8];
const GRIP_SUV: [f64; 4] = [3.0, 3.0, 3.0, 2.0];
/// Each track type's row (`0x7A4660`): braking's factor, `row[6]`, 1 in
/// every row, and grip's, `row[7]`.
const TYPE_GRIP: [f64; 7] = [1.0, 0.7, 1.0, 1.0, 0.95, 1.25, 1.0];

/// One level's curve (`0x5A78E0`): its top speed and the acceleration at 64
/// even steps from 0 to it.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelCurve {
    pub top: f32,
    pub values: Vec<f32>,
}

impl LevelCurve {
    /// `0x5764D0`'s even lookup, held at its ends.
    pub fn at(&self, v: f64) -> f64 {
        let top = f64::from(self.top);
        let last = self.values.len() - 1;
        let x = v.clamp(0.0, top) * last as f64 / top;
        let i = (x as usize).min(last - 1);
        let t = x - i as f64;
        let (a, b) = (f64::from(self.values[i]), f64::from(self.values[i + 1]));
        a + (b - a) * t
    }
}

/// The four levels' curves out of GLOBALB (chunk `0x34A33`, four records of
/// `0x10C` bytes: the top at `+0`, the 64 values from `+0xC`).
pub fn level_curves(globalb: &[u8]) -> Option<Vec<LevelCurve>> {
    let chunk = crate::ai_pace::find_chunk(globalb, LEVEL_CURVES_CHUNK)?;
    let f = |at: usize| -> Option<f32> {
        Some(f32::from_le_bytes(chunk.get(at..at + 4)?.try_into().ok()?))
    };
    let curves: Vec<LevelCurve> = (0..chunk.len() / LEVEL_RECORD)
        .map(|level| {
            let at = level * LEVEL_RECORD;
            Some(LevelCurve {
                top: f(at)?,
                values: (0..LEVEL_VALUES)
                    .map(|i| f(at + 0xC + 4 * i))
                    .collect::<Option<Vec<f32>>>()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (curves.len() >= 4 && curves.iter().all(|curve| curve.top > 0.0)).then_some(curves)
}

/// The track's type (`0x5E9E80`, from its flags `+0x94`): bit 0 or 2 is 2,
/// bit 1 is 0, bit 3 is 1, bit 11 or 12 is 4, bit 13 is 5 on tracks 4701 to
/// 4705 and 6 on the rest, none of these 3.
pub fn track_type(flags: u32, track: i32) -> usize {
    if flags & 0b101 != 0 {
        2
    } else if flags & 0b10 != 0 {
        0
    } else if flags & 0b1000 != 0 {
        1
    } else if flags & 0x1800 != 0 {
        4
    } else if flags & 0x2000 != 0 {
        if (4701..=4705).contains(&track) {
            5
        } else {
            6
        }
    } else {
        3
    }
}

/// The builder's level (`0x5DE042`): the lowest class of the race's AI
/// racers, else of its humans, else 3.
pub fn level(racers: &[u8], humans: &[u8]) -> usize {
    racers
        .iter()
        .min()
        .or_else(|| humans.iter().min())
        .map_or(3, |&class| usize::from(class).min(3))
}

/// What the build reads beside the network.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub level: usize,
    pub track_type: usize,
    /// Any AI racer an SUV (its car info's `+0x88A`).
    pub suv: bool,
}

/// What a build did, for the run log.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Built {
    /// The nodes given speeds, each in both directions.
    pub nodes: usize,
    /// The type-2 connections linked, merges included.
    pub links: usize,
    /// The type-2 links into an entered node, each given a second entry
    /// there (`0x5E8DA8`).
    pub merges: usize,
    /// The other types' links, each a copied entry at its source
    /// (`0x5E8DED`).
    pub branches: usize,
    /// The lowest forward byte, and the top's.
    pub lowest: u8,
    pub top: u8,
}

type Key = (i32, usize);

/// One entry of a node's record in one direction (`0x40` bytes).
#[derive(Clone)]
struct Entry {
    key: Key,
    /// The node and direction's byte, `2 record + dir`.
    slot: usize,
    /// The node's own point, where `0x40CBC0` measures along from.
    origin: [f64; 2],
    point: [f64; 3],
    /// The direction of travel there, a unit vector in the plane.
    tangent: [f64; 2],
    next: Option<usize>,
    prev: Option<usize>,
}

/// The records: every entry, each record's entries per direction (`+4`,
/// `+6` their counts) and each node's record.
struct Records {
    entries: Vec<Entry>,
    slots: Vec<[Vec<usize>; 2]>,
    record_of: HashMap<Key, usize>,
}

impl Records {
    fn record(&self, entry: usize) -> usize {
        self.entries[entry].slot / 2
    }

    /// `0x5D4CE0`: a copy of the direction's last entry in its next place.
    fn copy_last(&mut self, record: usize, dir: usize) -> usize {
        let last = *self.slots[record][dir].last().unwrap();
        let copy = self.entries[last].clone();
        self.entries.push(copy);
        let at = self.entries.len() - 1;
        self.slots[record][dir].push(at);
        at
    }
}

/// The node's line point and travel direction in one direction.
fn line_point(node: &Node, previous: Option<&Node>, reverse: bool) -> ([f64; 3], [f64; 2]) {
    let p = geometry(node, 0.0, 0.0, 0, 0.0, reverse, previous).point;
    let (tangent, _) = axes(node, previous, reverse);
    let length = (tangent[0] * tangent[0] + tangent[1] * tangent[1]).sqrt();
    let unit = if length > 0.0 {
        [tangent[0] / length, tangent[1] / length]
    } else {
        [1.0, 0.0]
    };
    ([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])], unit)
}

/// `0x5D4770`: the signed curvature of the circle through `p`, `q`, `r`.
fn curvature(p: [f64; 3], q: [f64; 3], r: [f64; 3]) -> f64 {
    let u = [p[0] - q[0], p[1] - q[1]];
    let v = [r[0] - q[0], r[1] - q[1]];
    let a = [q[0] + u[0] / 2.0, q[1] + u[1] / 2.0];
    let b = [a[0] + u[1], a[1] - u[0]];
    let cc = [q[0] + v[0] / 2.0, q[1] + v[1] / 2.0];
    let d = [cc[0] + v[1], cc[1] - v[0]];
    let det = (b[0] - a[0]) * (d[1] - cc[1]) - (b[1] - a[1]) * (d[0] - cc[0]);
    if det == 0.0 {
        return 0.0;
    }
    let t = ((a[1] - cc[1]) * (d[0] - cc[0]) - (a[0] - cc[0]) * (d[1] - cc[1])) / det;
    let centre = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let radius = ((q[0] - centre[0]).powi(2) + (q[1] - centre[1]).powi(2))
        .sqrt()
        .max(0.001);
    let k = 1.0 / radius;
    if v[1] * u[0] - v[0] * u[1] < 0.0 {
        -k
    } else {
        k
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `0x5E5920`, `0x5E59E0`: from entry `i` along its own next (or previous)
/// links, the first entry strictly ahead (behind) of the node along its
/// direction (`0x40CBC0`, from the node's own point) whose distance along
/// it or in space reaches `limit2`'s root. An entry whose own link ends is
/// returned unchecked, as is the one after ten checked.
fn neighbour(entries: &[Entry], i: usize, ahead: bool, limit2: f64) -> Option<usize> {
    let here = &entries[i];
    let link = |e: &Entry| if ahead { e.next } else { e.prev };
    let mut at = link(here);
    for _ in 0..NEIGHBOUR_STEPS {
        let j = at?;
        let step = link(&entries[j]);
        if step.is_none() {
            return Some(j);
        }
        let p = entries[j].point;
        let along =
            (p[0] - here.origin[0]) * here.tangent[0] + (p[1] - here.origin[1]) * here.tangent[1];
        if (ahead && along > 0.0) || (!ahead && along < 0.0) {
            let d2 = (0..3).map(|k| (p[k] - here.point[k]).powi(2)).sum::<f64>();
            if along * along >= limit2 || d2 >= limit2 {
                return Some(j);
            }
        }
        at = step;
    }
    at
}

/// `ftol(x * 65536) >> 16` on a single: the byte's truncation.
fn stored(x: f64) -> f64 {
    ((x as f32 * 65536.0) as i64 >> 16) as f64
}

/// What the junction linker did.
#[derive(Default)]
struct Linked {
    links: usize,
    merges: usize,
    branches: usize,
}

/// `0x5E8AF5`..`0x5E8EB1`: every connection in id order linked across its
/// junction, as the module's header states the rule.
fn link_junctions(file: &RouteFile, records: &mut Records) -> Linked {
    let mut linked = Linked::default();
    // `0x5E8B49`..`0x5E8BCA`: a route that is there and whose `+0x70` has
    // neither bit 9 nor bit 10.
    let open = |route: i16| {
        route >= 0
            && file
                .network
                .get(&i32::from(route))
                .is_some_and(|s| s.flags & (1 << 9) == 0 && s.flags & (1 << 10) == 0)
    };
    // `0x5D86D0`: where a connection leads, a type 3 by its source's pair.
    let lead = |flags: u32, [point_a, point_b, route_a, route_b]: [i16; 4]| {
        if flags & 15 == 3 {
            (route_b, point_b)
        } else {
            (route_a, point_a)
        }
    };
    let node = |(route, point): (i16, i16)| {
        file.network
            .get(&i32::from(route))?
            .nodes
            .get(usize::try_from(point).ok()?)
    };
    let record = |records: &Records, (route, point): (i16, i16)| {
        let point = usize::try_from(point).ok()?;
        records.record_of.get(&(i32::from(route), point)).copied()
    };
    for &(flags, ends) in &file.links {
        let typ = flags & 15;
        let source = (ends[3], ends[1]);
        if typ == 7 || typ == 8 || flags & (1 << 26) != 0 || !open(source.0) {
            continue;
        }
        let target = lead(flags, ends);
        if !open(target.0) || target.0 == source.0 {
            continue;
        }
        let d = (flags >> 18) as usize & 1;
        let dp = ((flags >> 23) ^ (flags >> 18)) as usize & 1;
        let lane_bit = |dir: usize| if dir == 1 { 11 } else { 18 };
        let (Some(from), Some(to)) = (node(source), node(target)) else {
            continue;
        };
        // `0x5E8C2D`..`0x5E8C5B`: each end's flag for its direction.
        if from.flags >> lane_bit(d) & 1 == 0 || to.flags >> lane_bit(dp) & 1 == 0 {
            continue;
        }
        let (Some(s), Some(t)) = (record(records, source), record(records, target)) else {
            continue;
        };
        // `0x5D8760`: the destination's connection back to the source, the
        // other way (its bit 18 not `d'`); a type 2 there cuts the
        // destination's way in (`0x5E8CB7`..`0x5E8D22`).
        let back = to.connections.iter().find_map(|&id| {
            let &(f, e) = file.links.get(usize::from(id)).filter(|_| id != 0xFFFF)?;
            ((f >> 18) as usize & 1 != dp && lead(f, e) == source).then_some(f)
        });
        let t0 = records.slots[t][dp][0];
        if back.is_some_and(|f| f & 15 == 2) {
            if let Some(p) = records.entries[t0].prev.take() {
                let r = records.record(p);
                for k in records.slots[r][dp].clone() {
                    records.entries[k].next = None;
                }
            }
        }
        let s0 = records.slots[s][d][0];
        if typ == 2 {
            // `0x5E8D3C`..`0x5E8DE8`: the source's old way on cut, then on
            // to the destination's entry 0 or a merge's copy.
            if let Some(n) = records.entries[s0].next {
                let r = records.record(n);
                for k in records.slots[r][d].clone() {
                    records.entries[k].prev = None;
                }
            }
            let into = if records.entries[t0].prev.is_none() {
                t0
            } else {
                linked.merges += 1;
                records.copy_last(t, dp)
            };
            records.entries[s0].next = Some(into);
            records.entries[into].prev = Some(s0);
            linked.links += 1;
        } else {
            // `0x5E8DED`..`0x5E8E90`: a branch, a copy of the source's last
            // entry leading to the destination's entry 0 or a copy of its
            // last.
            let entered = records.entries[t0].prev.is_some();
            let branch = records.copy_last(s, d);
            let into = if entered {
                records.copy_last(t, dp)
            } else {
                t0
            };
            records.entries[branch].next = Some(into);
            records.entries[into].prev = Some(branch);
            linked.branches += 1;
        }
    }
    linked
}

/// Each node's lane-0 speed rewritten in both directions, `speeds[0]`
/// forward and `speeds[1]` reverse, as the original builds them for the
/// level, track type and SUV rows `setup` names, on `curves[setup.level]`.
pub fn build(file: &mut RouteFile, setup: &Setup, curves: &[LevelCurve]) -> Built {
    let Some(curve) = curves.get(setup.level.min(3)) else {
        return Built::default();
    };
    let level = setup.level.min(3);
    let top = f64::from(curve.top);
    let braking = if setup.suv { BRAKING_SUV } else { BRAKING }[level];
    let grip = TYPE_GRIP[setup.track_type.min(6)] * if setup.suv { GRIP_SUV } else { GRIP }[level];
    let ga = G * grip;
    let floor = ga / (top * top);
    // The records, in the network's order, both directions of each node.
    let eligible = |flags: u32| flags & (1 << 6) != 0 && flags & (1 << 9) == 0;
    let mut records = Records {
        entries: Vec::new(),
        slots: Vec::new(),
        record_of: HashMap::new(),
    };
    for (&id, segment) in &file.network {
        if !eligible(segment.flags) {
            continue;
        }
        let nodes = &segment.nodes;
        for (i, node) in nodes.iter().enumerate() {
            let r = records.slots.len();
            records.record_of.insert((id, i), r);
            let mut both: [Vec<usize>; 2] = Default::default();
            for (dir, reverse) in [false, true].into_iter().enumerate() {
                // `0x5D89F0`: the node before, none at the route's first.
                let previous = if reverse {
                    i.checked_sub(1).and_then(|j| nodes.get(j))
                } else {
                    None
                };
                let (point, tangent) = line_point(node, previous, reverse);
                both[dir].push(records.entries.len());
                records.entries.push(Entry {
                    key: (id, i),
                    slot: 2 * r + dir,
                    origin: [f64::from(node.xy[0]), f64::from(node.xy[1])],
                    point,
                    tangent,
                    next: None,
                    prev: None,
                });
            }
            records.slots.push(both);
        }
    }
    // `0x5D4A20`: along each route, forward to the next node, reverse to
    // the one before.
    for r in 0..records.slots.len() {
        let (id, i) = records.entries[records.slots[r][0][0]].key;
        let up = records.record_of.get(&(id, i + 1)).copied();
        let down = i
            .checked_sub(1)
            .and_then(|i| records.record_of.get(&(id, i)).copied());
        for dir in 0..2 {
            let (next, prev) = if dir == 1 { (down, up) } else { (up, down) };
            let e = records.slots[r][dir][0];
            records.entries[e].next = next.map(|n| records.slots[n][dir][0]);
            records.entries[e].prev = prev.map(|p| records.slots[p][dir][0]);
        }
    }
    let linked = link_junctions(file, &mut records);
    let Records { entries, slots, .. } = records;
    // The bytes: each entry's speed from the curvature through the points
    // 30 m away, the lowest of a direction's entries (`0x5D8F00`).
    let ks: Vec<f64> = (0..entries.len())
        .map(|i| {
            match (
                neighbour(&entries, i, false, NEIGHBOUR_FAR),
                neighbour(&entries, i, true, NEIGHBOUR_FAR),
            ) {
                (Some(a), Some(b)) => {
                    curvature(entries[a].point, entries[i].point, entries[b].point)
                }
                _ => 0.0,
            }
        })
        .collect();
    let mut v = vec![0.0f64; slots.len() * 2];
    for (r, both) in slots.iter().enumerate() {
        for (dir, list) in both.iter().enumerate() {
            let lowest = list
                .iter()
                .map(|&e| (ga / ks[e].abs().max(floor)).sqrt())
                .fold(f64::INFINITY, f64::min);
            v[2 * r + dir] = stored(lowest);
        }
    }
    // The envelopes on each entry's points 1 m away, on the shared bytes.
    let nexts: Vec<Option<usize>> = (0..entries.len())
        .map(|i| neighbour(&entries, i, true, NEIGHBOUR_NEAR))
        .collect();
    let prevs: Vec<Option<usize>> = (0..entries.len())
        .map(|i| neighbour(&entries, i, false, NEIGHBOUR_NEAR))
        .collect();
    let brake = |v: &mut Vec<f64>, i: usize| {
        if let Some(j) = nexts[i] {
            let (here, there) = (entries[i].slot, entries[j].slot);
            let cap = (v[there] * v[there]
                + 2.0 * distance(entries[i].point, entries[j].point) * braking)
                .sqrt();
            if v[here] > cap {
                v[here] = stored(cap);
            }
        }
    };
    let accelerate = |v: &mut Vec<f64>, i: usize| {
        if let Some(j) = prevs[i] {
            let (here, there) = (entries[i].slot, entries[j].slot);
            let a = curve.at(v[there]);
            let cap = (v[there] * v[there]
                + 2.0 * a * distance(entries[i].point, entries[j].point))
            .sqrt();
            if v[here] > cap {
                v[here] = stored(cap);
            }
        }
    };
    for _ in 0..ROUNDS {
        // First to last: braking in reverse, acceleration forward; last to
        // first: braking forward, acceleration in reverse (`0x5E9250`..
        // `0x5E92BE`), each over all the direction's entries
        // (`0x5D8FC0`, `0x5D9140`).
        for both in &slots {
            for &e in &both[1] {
                brake(&mut v, e);
            }
            for &e in &both[0] {
                accelerate(&mut v, e);
            }
        }
        for both in slots.iter().rev() {
            for &e in &both[0] {
                brake(&mut v, e);
            }
            for &e in &both[1] {
                accelerate(&mut v, e);
            }
        }
    }
    let mut built = Built {
        nodes: slots.len(),
        links: linked.links,
        merges: linked.merges,
        branches: linked.branches,
        lowest: u8::MAX,
        top: stored(top).clamp(0.0, 255.0) as u8,
    };
    for (r, both) in slots.iter().enumerate() {
        let (id, i) = entries[both[0][0]].key;
        let bytes = [0, 1].map(|dir| v[2 * r + dir].clamp(0.0, 255.0) as u8);
        if let Some(node) = file
            .network
            .get_mut(&id)
            .and_then(|segment| segment.nodes.get_mut(i))
        {
            node.speeds[0] = bytes[0];
            node.speeds[1] = bytes[1];
        }
        built.lowest = built.lowest.min(bytes[0]);
    }
    if built.nodes == 0 {
        built.lowest = 0;
    }
    built
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn route(region: &str, file: &str) -> Option<RouteFile> {
        let bytes = std::fs::read(format!("../nfsu2/TRACKS/ROUTESL4R{region}/{file}")).ok()?;
        Some(crate::ai_route::parse_route_file(&bytes).unwrap())
    }

    /// The levels' curves: tops 100.58, 97.90, 95.22 and 91.19 m/s.
    #[test]
    fn the_level_curves_read() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let curves = level_curves(&globalb).unwrap();
        let tops: Vec<f32> = curves
            .iter()
            .map(|c| (c.top * 100.0).round() / 100.0)
            .collect();
        assert_eq!(tops, [100.58, 97.9, 95.22, 91.19]);
        assert!((curves[0].at(0.0) - 7.29).abs() < 0.01);
    }

    /// The track types of Street X (0x800: 4), a circuit (0x71: 2) and the
    /// speedway 4705 (0x2010: 5).
    #[test]
    fn the_track_types() {
        assert_eq!(track_type(0x800, 4602), 4);
        assert_eq!(track_type(0x71, 4001), 2);
        assert_eq!(track_type(0x2010, 4705), 5);
        assert_eq!(track_type(0x2010, 4711), 6);
        assert_eq!(track_type(0, 4000), 3);
        assert_eq!(level(&[2, 1, 3], &[0]), 1);
        assert_eq!(level(&[], &[2]), 2);
        assert_eq!(level(&[], &[]), 3);
    }

    /// Free roam's whole network (Bayview's region A file), as each free
    /// roam load builds it: every node given a speed under the top, the
    /// bends well under it, in a time a load can take.
    #[test]
    fn free_roam_builds() {
        let (Ok(globalb), Some(raw)) = (std::fs::read(GLOBALB), route("A", "RoutesFreeRoam.bin"))
        else {
            return;
        };
        let curves = level_curves(&globalb).unwrap();
        let mut file = raw.clone();
        let started = std::time::Instant::now();
        let built = build(
            &mut file,
            &Setup {
                level: 3,
                track_type: 3,
                suv: false,
            },
            &curves,
        );
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let bytes: Vec<u8> = file
            .network
            .values()
            .flat_map(|s| s.nodes.iter().map(|n| n.speeds[0]))
            .collect();
        let under = |v: u8| bytes.iter().filter(|&&b| b < v).count();
        eprintln!(
            "free roam: {built:?} in {ms:.1} ms; {} bytes, {} under 30, {} under 60",
            bytes.len(),
            under(30),
            under(60)
        );
        assert!(built.nodes > 1000, "{built:?}");
        assert!(built.links > 100, "{built:?}");
        assert!(built.top <= 91 && built.lowest < 30, "{built:?}");
    }

    fn built_on(
        region: &str,
        name: &str,
        level: usize,
        track_type: usize,
    ) -> Option<(RouteFile, Built)> {
        let globalb = std::fs::read(GLOBALB).ok()?;
        let curves = level_curves(&globalb)?;
        let mut file = route(region, name)?;
        let built = build(
            &mut file,
            &Setup {
                level,
                track_type,
                suv: false,
            },
            &curves,
        );
        Some((file, built))
    }

    /// Free roam's junctions as `0x5E8AF5`..`0x5E8EB1` link them: 1,243
    /// continuations, 555 of them into an entered node, and 555 branches
    /// (533 of type 4, 17 of type 5, 5 of type 10). A fork takes its
    /// slowest way: 1025/14's way on is 55 m/s alone, its branch to 1067/2
    /// bends at 33 m; 507/7's branch to 471/2; 201/4 has three ways. A
    /// continuation cuts the overlap beyond it: 217/13 continues onto
    /// 307/0, so 217/14 has no way in and takes the top. A bit-10 route
    /// (396, 0x7FE541) is never linked, so 217/1's line runs along 217.
    #[test]
    fn the_junctions_link_as_the_original() {
        let Some((file, built)) = built_on("A", "RoutesFreeRoam.bin", 3, 3) else {
            return;
        };
        assert_eq!(
            (built.links, built.merges, built.branches),
            (1243, 555, 555),
            "{built:?}"
        );
        let at = |segment: i32, node: usize| file.network[&segment].nodes[node].speeds[0];
        assert!((27..=29).contains(&at(1025, 14)), "{}", at(1025, 14));
        assert!((43..=45).contains(&at(507, 7)), "{}", at(507, 7));
        assert!((38..=40).contains(&at(201, 4)), "{}", at(201, 4));
        assert_eq!(at(217, 14), 91);
        assert!((39..=41).contains(&at(217, 1)), "{}", at(217, 1));
        // A race's file: Bayview's 4001, 104 continuations, 36 of them
        // merges, 36 branches.
        let Some((_, race)) = built_on("A", "Routes4001F.bin", 3, 2) else {
            return;
        };
        assert_eq!((race.links, race.merges, race.branches), (104, 36, 36));
    }

    /// A reverse entry's line point and direction are the node before's
    /// (`0x5DD490`, `0x401AA0`, `0x5D89F0`): Street X's 101/15 and the
    /// speedway's hairpin at 105/28 in reverse, 30 each at level 3 (28 and
    /// 33 from the node after).
    #[test]
    fn a_reverse_line_runs_from_the_node_before() {
        let Some((street, _)) = built_on("F", "Routes4602F.bin", 3, 4) else {
            return;
        };
        let back = street.network[&101].nodes[15].speeds[1];
        assert!((29..=31).contains(&back), "{back}");
        let Some((speedway, _)) = built_on("G", "Routes4705F.bin", 3, 5) else {
            return;
        };
        let back = speedway.network[&105].nodes[28].speeds[1];
        assert!((29..=31).contains(&back), "{back}");
    }
}
