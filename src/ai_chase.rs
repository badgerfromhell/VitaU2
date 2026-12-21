//! An outrun's chaser following the leader's road (item 160's S13;
//! `tools/research-opponents/S13_STEP4.md` Task 2,
//! `s13_step4_road_search.py`): goal 5's hook (`0x420910` into `0x41E540`)
//! asks the road search `0x41B820` for the shortest way along the driving
//! lines from the chaser to the leader, at most 400 m of road, and pins the
//! way's junction choices into the chaser's sixteen cache words, so at each
//! junction on it the cache answers before the goal's through-road rule.
//!
//! - **The search** (`0x41B820`): each route in order whose box holds the
//!   car (inclusive) is scanned from node 0 at a stride of `max(1,
//!   trunc(0.02 x distance))` for the first node within 4 m of height,
//!   inside its widths (`0x40CD00` at or under 0) and its stretch
//!   (`0x40CE10` at or under 0); only that node is walked from, forward
//!   when its way leans along the car's; after six ways found the scan
//!   stops; the least metres wins, the first of equals.
//! - **The walk** (`0x41B230`): depth first on a ring of 100 states (push
//!   front `0x40C7E0`, back `0x40C780`, pop at the head, a push dropped
//!   when full), each node's length off the budget; a node holding the aim
//!   (strictly inside its widths and stretch, under 4 m of height) ends it;
//!   at a node's connections against the walk's way (bit 18): type 3 ends
//!   the branch; at a node flagged bit 11 types 7, 5 and 10 are passed and
//!   type 2 followed in place (its way turned by bit 23); any other a
//!   branch: the taken copy pushed front (back on a race route unless type
//!   0), the refusal recorded on the walk's own, and after the last
//!   connection the road's own continuation pushed front after it. A node
//!   that refuses the start's way (`0x5D8BF0`, `0x5D8C40`) pops; more pops
//!   than connections, or more nodes than the routes times 1,024, fails.
//! - **The pin** (`0x41E687`..`0x41E6FA`): every word's bits 0 and 1
//!   cleared, then each choice into the first word with bit 0 clear: bits 4
//!   to 16 the connection's id, bit 3 taken, bits 0 to 2 set; the teardown
//!   (`0x404970`, slot 18) drops each word with bit 2 whole (`& !7`).

use std::collections::BTreeSet;

use crate::ai_collection::{Connection, Network};
use crate::ai_planner::Node;

/// `0x43C80000`: the hook's budget, metres of road.
pub const BUDGET: f32 = 400.0;

/// `0x81E7FC`: a direction word to a unit.
const DIR_SCALE: f32 = 1.0 / 32767.0;

/// A way the search found (`0x40C610`): its start and end nodes and ways,
/// the metres walked and the junction choices (bits 0 to 12 the
/// connection's id, bit 13 taken).
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub start: (i32, i32),
    pub start_forward: bool,
    pub end: (i32, i32),
    pub end_forward: bool,
    pub metres: f32,
    pub choices: Vec<u16>,
}

fn node(network: &Network, key: (i32, i32)) -> Option<&Node> {
    network.get(&key.0)?.nodes.get(usize::try_from(key.1).ok()?)
}

fn unit(n: &Node) -> [f32; 2] {
    [
        f32::from(n.direction[0]) * DIR_SCALE,
        f32::from(n.direction[1]) * DIR_SCALE,
    ]
}

fn length(n: &Node) -> f32 {
    f32::from(n.length) / 256.0
}

fn height(n: &Node) -> f32 {
    f32::from(n.height) / 8.0
}

/// `0x40CD00`: past that side's width, at or under 0 inside.
fn width_test(n: &Node, p: [f32; 3]) -> f32 {
    let [dx, dy] = unit(n);
    let lat = (p[0] - n.xy[0]) * dy - (p[1] - n.xy[1]) * dx;
    if lat > 0.0 {
        lat - f32::from(n.widths[1]) / 256.0
    } else {
        -(lat + f32::from(n.widths[0]) / 256.0)
    }
}

fn along(n: &Node, p: [f32; 3]) -> f32 {
    let [dx, dy] = unit(n);
    (p[1] - n.xy[1]) * dy + (p[0] - n.xy[0]) * dx
}

/// `0x40CE10`: past the node's length ahead, or the node before's behind
/// (its own at a route's first).
fn stretch_test(network: &Network, key: (i32, i32), n: &Node, s: f32) -> f32 {
    if s > 0.0 {
        return s - length(n);
    }
    let previous = node(network, (key.0, key.1 - 1)).unwrap_or(n);
    -(length(previous) + s)
}

/// `0x5D8BF0` forward (flags bit 11, 25 or 27) or `0x5D8C40` backward
/// (18, 26 or 28).
fn way_ok(n: &Node, forward: bool) -> bool {
    let bits: [u32; 3] = if forward { [11, 25, 27] } else { [18, 26, 28] };
    bits.iter().any(|&b| n.flags >> b & 1 != 0)
}

/// The route's box (`+0x60`, `+0x68`): min x, y then max x, y.
fn in_box(availability: &[u8], p: [f32; 3]) -> bool {
    let f = |at: usize| {
        availability
            .get(at..at + 4)
            .map_or(f32::NAN, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let (min_x, min_y, max_x, max_y) = (f(0x60), f(0x64), f(0x68), f(0x6C));
    min_x <= p[0] && p[0] <= max_x && min_y <= p[1] && p[1] <= max_y
}

#[derive(Clone, Debug, Default)]
struct State {
    choices: Vec<u16>,
    node: Option<(i32, i32)>,
    remaining: f32,
    dir: u32,
}

impl State {
    fn record(&mut self, id: i32, taken: bool) {
        if self.choices.len() < 15 {
            self.choices
                .push((id as u16 & 0x1FFF) | if taken { 0x2000 } else { 0 });
        }
    }
}

struct Ring {
    buf: Vec<State>,
    head: usize,
    tail: usize,
    full: bool,
}

impl Ring {
    fn new() -> Self {
        Self {
            buf: vec![State::default(); 100],
            head: 0,
            tail: 0,
            full: false,
        }
    }

    fn push_back(&mut self, s: &State) {
        if self.full {
            return;
        }
        self.buf[self.tail] = s.clone();
        self.tail = (self.tail + 1) % 100;
        self.full = self.tail == self.head;
    }

    fn push_front(&mut self, s: &State) {
        if self.full {
            return;
        }
        self.head = if self.head == 0 { 99 } else { self.head - 1 };
        self.full = self.tail == self.head;
        self.buf[self.head] = s.clone();
    }

    fn pop(&mut self) -> Option<State> {
        if !self.full && self.head == self.tail {
            return None;
        }
        let s = self.buf[self.head].clone();
        self.head = (self.head + 1) % 100;
        self.full = false;
        Some(s)
    }
}

fn connections(network: &Network, key: (i32, i32)) -> &[Connection] {
    network
        .get(&key.0)
        .and_then(|segment| segment.connections.get(&key.1))
        .map_or(&[], Vec::as_slice)
}

/// `0x41B230`, the chase's (`arg6` 1): the state that reached the aim.
fn walk(
    network: &Network,
    connection_count: usize,
    start: (i32, i32),
    aim: [f32; 3],
    budget: f32,
    forward: bool,
    race_route: bool,
) -> Option<State> {
    let start_node = node(network, start)?;
    let mut ring = Ring::new();
    let mut s = State {
        choices: Vec::new(),
        node: Some(start),
        remaining: if forward {
            budget
        } else {
            length(start_node) + budget
        },
        dir: u32::from(forward),
    };
    let limit = network.len() << 10;
    let mut popped = 0usize;
    let mut iteration = 1usize;
    let mut at = Some(start);
    loop {
        let mut go_on = false;
        if let Some(key) = at {
            let Some(n) = node(network, key) else {
                return None;
            };
            s.remaining -= length(n);
            if width_test(n, aim) < 0.0
                && stretch_test(network, key, n, along(n, aim)) < 0.0
                && (height(n) - aim[2]).abs() < 4.0
            {
                s.node = Some(key);
                return Some(s);
            }
            if s.remaining >= 0.0 {
                let mut fall = true;
                let mut branched = false;
                let mut next = Some(key);
                let list = connections(network, key);
                for (i, c) in list.iter().enumerate() {
                    if c.flags >> 18 & 1 == s.dir {
                        continue;
                    }
                    fall = false;
                    let kind = c.flags & 0xF;
                    if kind == 3 {
                        s.remaining = -1.0;
                        break;
                    }
                    let mut follow = false;
                    if n.flags >> 11 & 1 != 0 {
                        if matches!(kind, 7 | 5 | 10) {
                            fall = true;
                            continue;
                        }
                        follow = kind == 2;
                    }
                    let dest = (c.segment, c.index);
                    let Some(d) = node(network, dest) else {
                        continue;
                    };
                    let [ux, uy] = unit(n);
                    let left = length(n) + s.remaining
                        - ((d.xy[0] - n.xy[0]) * ux + (d.xy[1] - n.xy[1]) * uy);
                    if follow {
                        s.remaining = left;
                        next = Some(dest);
                        s.dir ^= c.flags >> 23 & 1;
                        break;
                    }
                    let mut t = s.clone();
                    t.node = Some(dest);
                    t.dir = (c.flags >> 23 & 1) ^ s.dir;
                    t.remaining = left;
                    t.record(c.id, true);
                    s.record(c.id, false);
                    if !race_route || kind == 0 {
                        ring.push_front(&t);
                    } else {
                        ring.push_back(&t);
                    }
                    if i == list.len() - 1 {
                        let step = if s.dir == 1 { key.1 + 1 } else { key.1 - 1 };
                        if node(network, (key.0, step)).is_some() {
                            let mut u = s.clone();
                            u.node = Some((key.0, step));
                            ring.push_front(&u);
                        }
                    }
                    branched = true;
                }
                if branched {
                    next = None;
                }
                if fall {
                    next = next.and_then(|key| {
                        let step = if s.dir == 1 { key.1 + 1 } else { key.1 - 1 };
                        node(network, (key.0, step)).map(|_| (key.0, step))
                    });
                }
                s.node = next;
                at = next;
                if let Some(n) = next.and_then(|key| node(network, key)) {
                    go_on = way_ok(n, forward);
                }
            }
        }
        if !go_on {
            s = ring.pop()?;
            at = s.node;
            popped += 1;
            if popped > connection_count {
                return None;
            }
        }
        iteration += 1;
        if iteration > limit {
            return None;
        }
    }
}

/// The connections the file holds (`0x883DB4`): its distinct ids.
pub fn connection_count(network: &Network) -> usize {
    network
        .values()
        .flat_map(|segment| segment.connections.values().flatten().map(|c| c.id))
        .collect::<BTreeSet<_>>()
        .len()
}

/// `0x41B820(out, pos, dir, aim, budget, 1, 0)`: the shortest way from a
/// start node about `pos`, the way along `dir`, to `aim`.
pub fn road_search(
    network: &Network,
    pos: [f32; 3],
    dir: [f32; 2],
    aim: [f32; 3],
    budget: f32,
    race_route: bool,
) -> Option<Way> {
    let count = connection_count(network);
    let mut ways: Vec<Way> = Vec::new();
    'routes: for (&id, segment) in network {
        if !in_box(&segment.availability, pos) {
            continue;
        }
        let mut k = 0usize;
        while k < segment.nodes.len() {
            let n = &segment.nodes[k];
            let key = (id, k as i32);
            let [ux, uy] = unit(n);
            if (pos[2] - height(n)).abs() < 4.0
                && width_test(n, pos) <= 0.0
                && stretch_test(network, key, n, along(n, pos)) <= 0.0
            {
                let forward = ux * dir[0] + uy * dir[1] > 0.0;
                if let Some(state) = walk(network, count, key, aim, budget, forward, race_route) {
                    let end = state.node.unwrap_or(key);
                    ways.push(Way {
                        start: key,
                        start_forward: forward,
                        end,
                        end_forward: state.dir == 1,
                        metres: budget - state.remaining,
                        choices: state.choices,
                    });
                    if ways.len() > 5 {
                        break 'routes;
                    }
                }
                break;
            }
            let step = ((n.xy[0] - pos[0]).hypot(n.xy[1] - pos[1]) * 0.02) as usize;
            k += step.max(1);
        }
    }
    let mut best: Option<Way> = None;
    for way in ways {
        if best.as_ref().is_none_or(|b| way.metres < b.metres) {
            best = Some(way);
        }
    }
    best
}

/// `0x41E540`'s aim (`0x41E5B6`..`0x41E5F9`): the leader's controller's
/// node (`0x5EC0B0`) where it has one, its point and height; else the
/// leader's car's place (`+0x60`).
pub fn aim(network: &Network, node: Option<(i32, i32)>, position: [f32; 3]) -> [f32; 3] {
    node.and_then(|key| self::node(network, key))
        .map_or(position, |n| [n.xy[0], n.xy[1], height(n)])
}

/// `0x41E540`'s search: along the car's velocity, its body's forward under
/// 1 m/s; failing, the reverse.
pub fn chase(
    network: &Network,
    pos: [f32; 3],
    velocity: [f32; 2],
    forward: [f32; 2],
    speed: f32,
    aim: [f32; 3],
) -> Option<Way> {
    let d = if speed < 1.0 { forward } else { velocity };
    road_search(network, pos, d, aim, BUDGET, false)
        .or_else(|| road_search(network, pos, [-d[0], -d[1]], aim, BUDGET, false))
}

/// The pin (`0x41E687`): every word's bits 0 and 1 cleared, each choice
/// into the first word with bit 0 clear.
pub fn pin(words: &mut [u32; 16], choices: &[u16]) {
    for word in words.iter_mut() {
        *word &= !3;
    }
    for &choice in choices {
        let Some(slot) = words.iter().position(|w| w & 1 == 0) else {
            return;
        };
        let value = u32::from(choice >> 13 & 1) | (u32::from(choice & 0x1FFF) << 1);
        words[slot] = (value << 3) | (words[slot] & 0xFFFE_0007) | 7;
    }
}

/// `0x404970`: every pinned word dropped whole.
pub fn unpin(words: &mut [u32; 16]) {
    for word in words.iter_mut() {
        if *word & 4 != 0 {
            *word &= !7;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network() -> Option<Network> {
        let bytes = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin").ok()?;
        Some(crate::ai_route::parse_route_file(&bytes).ok()?.network)
    }

    fn at(network: &Network, key: (i32, i32)) -> [f32; 3] {
        let n = node(network, key).unwrap();
        [n.xy[0], n.xy[1], height(n)]
    }

    /// `s13_step4_road_search.py`'s derived ways on the free-roam file: the
    /// way across junction 68 to route 142 (one taken choice, its word
    /// `0x44F`), along route 101 past it (refused, `0x447`), over join 1859
    /// with nothing recorded, and none 1,356 m of road on.
    #[test]
    fn the_chase_finds_the_originals_ways() {
        let Some(network) = network() else {
            return;
        };
        let cases = [
            (
                (101, 18),
                (142, 7),
                (142, 7),
                222.099,
                vec![0x2044u16],
                0x44Fu32,
            ),
            (
                (101, 18),
                (101, 25),
                (101, 25),
                166.852,
                vec![0x0044],
                0x447,
            ),
            ((101, 52), (102, 11), (102, 11), 179.334, vec![], 0),
            ((101, 52), (101, 59), (102, 8), 149.729, vec![], 0),
        ];
        for (car, aim_key, end, metres, choices, word) in cases {
            let pos = at(&network, car);
            let d = unit(node(&network, car).unwrap());
            let aim = at(&network, aim_key);
            let way = chase(&network, pos, [d[0] * 20.0, d[1] * 20.0], d, 20.0, aim)
                .unwrap_or_else(|| panic!("{car:?} to {aim_key:?}"));
            assert_eq!(way.start, car, "{car:?} to {aim_key:?}");
            assert!(way.start_forward);
            assert_eq!(way.end, end, "{car:?} to {aim_key:?}");
            assert!((way.metres - metres).abs() < 0.01, "{}", way.metres);
            assert_eq!(way.choices, choices);
            let mut words = [0u32; 16];
            pin(&mut words, &way.choices);
            assert_eq!(words[0], word);
            unpin(&mut words);
            assert!(words.iter().all(|&w| w & 7 == 0));
        }
        let pos = at(&network, (101, 0));
        let d = unit(node(&network, (101, 0)).unwrap());
        assert!(chase(&network, pos, d, d, 5.0, at(&network, (101, 62))).is_none());
    }

    /// The aim is the leader's controller's node where it has one (the
    /// player's tracker's, `0x5EC0B0`), the node's own height; with none, or
    /// a node not in the file, the leader's place.
    #[test]
    fn the_aim_is_the_leaders_node() {
        let Some(network) = network() else {
            return;
        };
        let place = [1.0, 2.0, 3.0];
        assert_eq!(aim(&network, Some((142, 7)), place), at(&network, (142, 7)));
        assert_eq!(aim(&network, None, place), place);
        assert_eq!(aim(&network, Some((-5, 0)), place), place);
        assert_eq!(aim(&network, Some((142, 100_000)), place), place);
    }

    /// The pin clears a stale word's bits 0 and 1 (`s13_step2_pin.py`).
    #[test]
    fn the_pin_packs_as_the_original() {
        let mut words = [0u32; 16];
        words[0] = 0x123B;
        pin(&mut words, &[]);
        assert_eq!(words[0], 0x1238);
        words[1] = 0x4567;
        pin(&mut words, &[0x2044]);
        assert_eq!(words[0], 0x44F);
        unpin(&mut words);
        assert_eq!(words[1], 0x4560);
    }
}
