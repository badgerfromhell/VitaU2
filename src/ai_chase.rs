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
//!
//!   Among the City Core's junctions a leader some 200 m on costs tens of
//!   thousands of nodes, the same stretch again for each way to it: 64 to
//!   147 ms of a frame on the device (run 0434, item 62). So the walk goes
//!   over tables made once with the network ([`Roads`]: ours, the same
//!   answer to the bit), a stretch between two junctions one step, and a
//!   walk grown long first asks whether the aim is in reach at all.
//! - **The pin** (`0x41E687`..`0x41E6FA`): every word's bits 0 and 1
//!   cleared, then each choice into the first word with bit 0 clear: bits 4
//!   to 16 the connection's id, bit 3 taken, bits 0 to 2 set; the teardown
//!   (`0x404970`, slot 18) drops each word with bit 2 whole (`& !7`).

use std::collections::BTreeSet;

use crate::ai_collection::{Connection, Network, Segment};
use crate::ai_planner::Node;

/// `0x43C80000`: the hook's budget, metres of road.
pub const BUDGET: f32 = 400.0;

/// `0x81E7FC`: a direction word to a unit.
const DIR_SCALE: f32 = 1.0 / 32767.0;

/// The most junction choices a state holds (`0x41B230`).
const CHOICES: usize = 15;
/// The ring's states: with every push at its front (`0x40C7E0`, the
/// chase's), a stack that drops a push when it is full.
const STATES: usize = 100;

/// A way's junction choices, bits 0 to 12 a connection's id, bit 13 taken,
/// in place (ours, item 62: a state is copied at every push and pop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    list: [u16; CHOICES],
    count: u8,
}

impl Choices {
    fn record(&mut self, id: i32, taken: bool) {
        if let Some(slot) = self.list.get_mut(usize::from(self.count)) {
            *slot = (id as u16 & 0x1FFF) | if taken { 0x2000 } else { 0 };
            self.count += 1;
        }
    }
}

impl std::ops::Deref for Choices {
    type Target = [u16];

    fn deref(&self) -> &[u16] {
        &self.list[..usize::from(self.count)]
    }
}

/// A way the search found (`0x40C610`): its start and end nodes and ways,
/// the metres walked and the junction choices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    pub start: (i32, i32),
    pub start_forward: bool,
    pub end: (i32, i32),
    pub end_forward: bool,
    pub metres: f32,
    pub choices: Choices,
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
fn stretch_test(road: &Segment, index: i32, n: &Node, s: f32) -> f32 {
    if s > 0.0 {
        return s - length(n);
    }
    let previous = usize::try_from(index - 1)
        .ok()
        .and_then(|index| road.nodes.get(index))
        .unwrap_or(n);
    -(length(previous) + s)
}

/// `0x5D8BF0` forward (flags bit 11, 25 or 27) or `0x5D8C40` backward
/// (18, 26 or 28).
fn way_ok(n: &Node, forward: bool) -> bool {
    let bits: [u32; 3] = if forward { [11, 25, 27] } else { [18, 26, 28] };
    bits.iter().any(|&b| n.flags >> b & 1 != 0)
}

/// The route's box (`+0x60`, `+0x68`): min x, y then max x, y.
fn box_of(availability: &[u8]) -> [f32; 4] {
    [0x60, 0x64, 0x68, 0x6C].map(|at: usize| {
        availability
            .get(at..at + 4)
            .map_or(f32::NAN, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    })
}

fn in_box([min_x, min_y, max_x, max_y]: &[f32; 4], p: [f32; 3]) -> bool {
    *min_x <= p[0] && p[0] <= *max_x && *min_y <= p[1] && p[1] <= *max_y
}

/// A state of the walk (`0x41B230`'s 0x38 bytes).
#[derive(Clone, Copy, Debug, Default)]
struct State {
    node: (i32, i32),
    remaining: f32,
    dir: u32,
    choices: Choices,
}

/// [`State`] over the tables ([`Roads`]): its node by its place in them, its
/// choices by the junction they end at ([`Taken`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    at: u32,
    dir: u32,
    remaining: f32,
    taken: Option<std::num::NonZeroU32>,
}

/// A junction on a walk's way: the choices before it, and its turn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Taken {
    before: Option<std::num::NonZeroU32>,
    turn: u16,
}

/// The end `end` of the junction [`Scratch::taken`] holds at `at`, as a
/// [`Place`] keeps it.
fn taken_at(at: usize, end: usize) -> Option<std::num::NonZeroU32> {
    std::num::NonZeroU32::new(((at as u32 + 1) << 2) | end as u32)
}

/// A place the aim is looked for from.
#[derive(Clone, Copy, Debug)]
struct Ahead {
    remaining: f32,
    at: u32,
    dir: u32,
}

/// The search's lists, kept between searches so that one makes no heap call
/// (ours, item 62).
#[derive(Default)]
struct Scratch {
    stack: Vec<Place>,
    /// The junctions on the way to the state walked and to those waiting.
    taken: Vec<Taken>,
    starts: Vec<Start>,
    aims: Vec<u32>,
    /// The most metres left each of [`Roads::ends`] was reached with, and in
    /// which of [`Scratch::marks`].
    reached: Vec<(u32, f32)>,
    /// First in, first out: a junction can give metres back, and the most
    /// metres first would go round such a loop for ever.
    ahead: std::collections::VecDeque<Ahead>,
    /// What [`Scratch::reached`] is good for, by the walk's way: the starts
    /// since the last one the aim was in reach of.
    marks: [u32; 2],
    last_mark: u32,
    /// The states this search's walks took back.
    states: u32,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = const {
        std::cell::RefCell::new(Scratch {
            stack: Vec::new(),
            taken: Vec::new(),
            starts: Vec::new(),
            aims: Vec::new(),
            reached: Vec::new(),
            ahead: std::collections::VecDeque::new(),
            marks: [0; 2],
            last_mark: 0,
            states: 0,
        })
    };
}

impl Scratch {
    /// A new search (one aim) over `ends` turnings.
    fn begin(&mut self, ends: usize) {
        self.stack.reserve(STATES);
        self.states = 0;
        if self.reached.len() < ends || self.last_mark > u32::MAX - 64 {
            self.reached.clear();
            self.reached.resize(ends, (0, 0.0));
            self.last_mark = 0;
        }
        self.mark(0);
        self.mark(1);
    }

    fn mark(&mut self, forward: usize) {
        self.last_mark += 1;
        self.marks[forward] = self.last_mark;
    }
}

#[cfg(test)]
thread_local! {
    /// What the searches of this thread did: stretches walked, and looked
    /// along for whether the aim is in reach (`outrun_sweep`).
    pub static WORK: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
fn worked(walked: u64, reached: u64) {
    WORK.with(|w| {
        let (a, b) = w.get();
        w.set((a + walked, b + reached));
    });
}

/// `0x41B230`, the chase's (`arg6` 1, no race route: every push at the
/// front): the state that reached the aim.
///
/// Every way through the junctions within the metres left is tried, the same
/// stretch again for each way to it. [`Roads::walk`] comes to the same
/// quicker; this one answers where its tables cannot.
fn walk(
    network: &Network,
    connection_count: usize,
    start: (i32, i32),
    aim: [f32; 3],
    budget: f32,
    forward: bool,
) -> Option<State> {
    let start_node = node(network, start)?;
    let mut s = State {
        node: start,
        remaining: if forward {
            budget
        } else {
            length(start_node) + budget
        },
        dir: u32::from(forward),
        choices: Choices::default(),
    };
    let limit = network.len() << 10;
    // The states taken back and the nodes looked at.
    let (mut popped, mut looked) = (0usize, 0usize);
    let mut stack: Vec<State> = Vec::with_capacity(STATES);
    // A state pushed at the front (`0x40C7E0`), dropped when the ring is
    // full.
    let push = |stack: &mut Vec<State>, state: State| {
        if stack.len() < STATES {
            stack.push(state);
        }
    };
    let mut segment = network.get(&start.0);
    loop {
        looked += 1;
        if looked > limit {
            return None;
        }
        let mut go_on = false;
        let key = s.node;
        let road = segment?;
        let n = road.nodes.get(usize::try_from(key.1).ok()?)?;
        // A node's list is its own two connections' (`+0x1C`).
        let list: &[Connection] = if n.connections == [0xFFFF; 2] {
            &[]
        } else {
            road.connections.get(&key.1).map_or(&[], Vec::as_slice)
        };
        s.remaining -= length(n);
        if holds(road, key.1, n, aim) {
            return Some(s);
        }
        if s.remaining >= 0.0 {
            let mut fall = true;
            let mut branched = false;
            let mut next = Some(key);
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
                let left =
                    length(n) + s.remaining - ((d.xy[0] - n.xy[0]) * ux + (d.xy[1] - n.xy[1]) * uy);
                if follow {
                    s.remaining = left;
                    next = Some(dest);
                    s.dir ^= c.flags >> 23 & 1;
                    break;
                }
                let mut t = s;
                t.node = dest;
                t.dir = (c.flags >> 23 & 1) ^ s.dir;
                t.remaining = left;
                t.choices.record(c.id, true);
                s.choices.record(c.id, false);
                push(&mut stack, t);
                if i == list.len() - 1 {
                    let step = if s.dir == 1 { key.1 + 1 } else { key.1 - 1 };
                    if on_road(road, step) {
                        push(
                            &mut stack,
                            State {
                                node: (key.0, step),
                                ..s
                            },
                        );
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
                    on_road(road, step).then_some((key.0, step))
                });
            }
            if let Some(next) = next {
                if next.0 != key.0 {
                    segment = network.get(&next.0);
                }
                s.node = next;
                go_on = segment
                    .and_then(|segment| segment.nodes.get(usize::try_from(next.1).ok()?))
                    .is_some_and(|n| way_ok(n, forward));
            }
        }
        if !go_on {
            s = stack.pop()?;
            segment = network.get(&s.node.0);
            popped += 1;
            if popped > connection_count {
                return None;
            }
        }
    }
}

fn on_road(road: &Segment, index: i32) -> bool {
    usize::try_from(index).is_ok_and(|index| index < road.nodes.len())
}

/// The connections the file holds (`0x883DB4`): its distinct ids.
pub fn connection_count(network: &Network) -> usize {
    network
        .values()
        .flat_map(|segment| segment.connections.values().flatten().map(|c| c.id))
        .collect::<BTreeSet<_>>()
        .len()
}

/// A node of the tables.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Post {
    /// The lengths of its route's nodes before it, 1/256 m.
    before: u32,
    /// How many nodes a walk goes on along the route from here with nothing
    /// to choose, by its way and its start's.
    stretch: [[u16; 2]; 2],
    /// Its turn by the walk's way, [`NO_TURN`] for none.
    turns: [u16; 2],
}

const NO_TURN: u16 = u16::MAX;

/// What a walk does at a node with a connection against its way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    first: u32,
    count: u8,
    kind: TurnKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TurnKind {
    /// Its ends pushed in order.
    Branch,
    /// Its one end followed in place.
    Follow,
    /// The walk's end (a type-3 connection).
    Stop,
}

/// Where a turn leads.
#[derive(Clone, Copy, Debug, PartialEq)]
struct End {
    to: u32,
    dir: u8,
    /// Whether `to` takes a walk by its start's way ([`way_ok`]).
    open: [bool; 2],
    /// The connection taken; `None` the road's own continuation.
    id: Option<u16>,
    /// The way to `to` along the node's direction, metres.
    metres: f32,
}

impl End {
    /// The metres left there from a node `own` long past which `after` are
    /// left (`0x41B230`'s own sums).
    fn remaining(&self, own: f32, after: f32) -> f32 {
        if self.id.is_some() {
            own + after - self.metres
        } else {
            after
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Road {
    id: i32,
    /// Its first node in [`Roads::posts`], one more than its nodes there.
    first: u32,
    bounds: [f32; 4],
    /// A box about every place its nodes' own tests hold.
    reach: [f32; 4],
}

/// The road search's tables (ours, item 62), made once with the routes'
/// file: the original's walk looks at 10 to 40 thousand nodes for one plan
/// among the City Core's junctions (run 0434: 64 to 147 ms), most of them
/// the nodes between two junctions, and looks the same again for a start the
/// aim is out of reach of. Here the nodes up to the next junction are one
/// step, their lengths summed (whole 1/256 m, which an `f32` of the metres
/// left takes off without rounding, so one step comes to what the nodes one
/// by one do), and what each junction does by the walk's way is laid out.
/// Free roam's take some 300 KiB, so traffic, which never chases, lets its
/// own file's go.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roads {
    /// The connections the file holds ([`connection_count`]), the most
    /// states a walk takes back.
    connections: usize,
    roads: Vec<Road>,
    posts: Vec<Post>,
    turns: Vec<Turn>,
    ends: Vec<End>,
    /// Whether the tables hold all the walk does (a connection to no node is
    /// left to [`walk`]).
    whole: bool,
}

/// How a walk over the tables ended.
enum Walked {
    Found(Place),
    None,
    /// Past the states allowed, below the original's limit.
    Undecided,
    /// Past what the tables count for sure.
    Unsure,
}

/// The states taken back before [`Roads::reaches`] is asked: most walks end
/// under it.
const PATIENCE: usize = 48;

impl Roads {
    pub fn new(network: &Network) -> Self {
        let mut tables = Self {
            connections: connection_count(network),
            whole: true,
            ..Self::default()
        };
        let mut firsts = std::collections::BTreeMap::new();
        let mut total = 0u32;
        for (&id, segment) in network {
            firsts.insert(id, total);
            total += segment.nodes.len() as u32 + 1;
        }
        tables.posts = Vec::with_capacity(total as usize);
        tables.roads = Vec::with_capacity(network.len());
        for (&id, segment) in network {
            let first = tables.posts.len() as u32;
            let mut before = 0u32;
            let mut reach = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for (k, n) in segment.nodes.iter().enumerate() {
                let turns = [0u32, 1].map(|dir| {
                    match tables.turn(network, &firsts, segment, (id, k as i32), dir) {
                        Ok(turn) => turn,
                        Err(()) => {
                            tables.whole = false;
                            NO_TURN
                        }
                    }
                });
                tables.posts.push(Post {
                    before,
                    stretch: [[0; 2]; 2],
                    turns,
                });
                before += u32::from(n.length);
                // Past the tests' own bounds by a metre.
                let [ux, uy] = unit(n);
                let back = segment.nodes.get(k.wrapping_sub(1)).unwrap_or(n);
                for s in [-length(back) - 1.0, length(n) + 1.0] {
                    for lat in [
                        -f32::from(n.widths[0]) / 256.0 - 1.0,
                        f32::from(n.widths[1]) / 256.0 + 1.0,
                    ] {
                        let x = n.xy[0] + ux * s + uy * lat;
                        let y = n.xy[1] + uy * s - ux * lat;
                        reach = [
                            reach[0].min(x),
                            reach[1].min(y),
                            reach[2].max(x),
                            reach[3].max(y),
                        ];
                    }
                }
            }
            tables.posts.push(Post {
                before,
                stretch: [[0; 2]; 2],
                turns: [NO_TURN; 2],
            });
            let posts = &mut tables.posts[first as usize..];
            let count = segment.nodes.len();
            for forward in [false, true] {
                let f = usize::from(forward);
                for k in (0..count.saturating_sub(1)).rev() {
                    if posts[k].turns[1] == NO_TURN && way_ok(&segment.nodes[k + 1], forward) {
                        posts[k].stretch[1][f] = posts[k + 1].stretch[1][f] + 1;
                    }
                }
                for k in 1..count {
                    if posts[k].turns[0] == NO_TURN && way_ok(&segment.nodes[k - 1], forward) {
                        posts[k].stretch[0][f] = posts[k - 1].stretch[0][f] + 1;
                    }
                }
            }
            tables.roads.push(Road {
                id,
                first,
                bounds: box_of(&segment.availability),
                reach,
            });
        }
        tables
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(&self.roads[..])
            + std::mem::size_of_val(&self.posts[..])
            + std::mem::size_of_val(&self.turns[..])
            + std::mem::size_of_val(&self.ends[..])
    }

    /// The turn at a node for a walk in way `dir` ([`walk`]'s pass over its
    /// connections), added; an error where a connection leads to no node.
    fn turn(
        &mut self,
        network: &Network,
        firsts: &std::collections::BTreeMap<i32, u32>,
        segment: &Segment,
        key: (i32, i32),
        dir: u32,
    ) -> Result<u16, ()> {
        let n = &segment.nodes[key.1 as usize];
        let list = if n.connections == [0xFFFF; 2] {
            &[]
        } else {
            segment
                .connections
                .get(&key.1)
                .map_or(&[][..], Vec::as_slice)
        };
        let first = self.ends.len();
        let mut kind = None;
        for (i, c) in list.iter().enumerate() {
            if c.flags >> 18 & 1 == dir {
                continue;
            }
            let type_ = c.flags & 0xF;
            if type_ == 3 {
                kind = kind.or(Some(TurnKind::Stop));
                break;
            }
            let mut follow = false;
            if n.flags >> 11 & 1 != 0 {
                if matches!(type_, 7 | 5 | 10) {
                    continue;
                }
                follow = type_ == 2;
            }
            let dest = (c.segment, c.index);
            let d = node(network, dest).ok_or(())?;
            if follow && kind.is_some() {
                break;
            }
            let [ux, uy] = unit(n);
            self.ends.push(End {
                to: firsts[&dest.0] + dest.1 as u32,
                dir: ((c.flags >> 23 & 1) ^ dir) as u8,
                open: [false, true].map(|forward| way_ok(d, forward)),
                id: Some(c.id as u16),
                metres: (d.xy[0] - n.xy[0]) * ux + (d.xy[1] - n.xy[1]) * uy,
            });
            if follow {
                kind = Some(TurnKind::Follow);
                break;
            }
            kind = Some(TurnKind::Branch);
            if i == list.len() - 1 {
                let step = if dir == 1 { key.1 + 1 } else { key.1 - 1 };
                if on_road(segment, step) {
                    self.ends.push(End {
                        to: firsts[&key.0] + step as u32,
                        dir: dir as u8,
                        open: [true; 2],
                        id: None,
                        metres: 0.0,
                    });
                }
            }
        }
        let Some(kind) = kind else {
            return Ok(NO_TURN);
        };
        // More ends than [`Place::taken`] tells apart (no file has them).
        if self.ends.len() - first > 4 {
            return Err(());
        }
        self.turns.push(Turn {
            first: first as u32,
            count: (self.ends.len() - first) as u8,
            kind,
        });
        match u16::try_from(self.turns.len() - 1) {
            Ok(turn) if turn != NO_TURN => Ok(turn),
            _ => Err(()),
        }
    }

    /// The last node of the stretch from `at`, the metres of its nodes and
    /// the node itself's length.
    fn stretch(&self, at: u32, dir: u32, forward: usize) -> (u32, f32, f32) {
        let on = u32::from(self.posts[at as usize].stretch[dir as usize][forward]);
        let last = if dir == 1 { at + on } else { at - on };
        let own = self.posts[last as usize + 1].before - self.posts[last as usize].before;
        (last, self.metres(at, last, dir) + metres(own), metres(own))
    }

    /// The metres of the nodes from `at` to the one before `to`.
    fn metres(&self, at: u32, to: u32, dir: u32) -> f32 {
        metres(if dir == 1 {
            self.posts[to as usize].before - self.posts[at as usize].before
        } else {
            self.posts[at as usize + 1].before - self.posts[to as usize + 1].before
        })
    }

    /// The first of `aims` a walk meets on the stretch from `at` to `last`
    /// with `remaining` metres, and the metres left before its own length.
    fn meets(
        &self,
        aims: &[u32],
        at: u32,
        last: u32,
        dir: u32,
        remaining: f32,
    ) -> Option<(u32, f32)> {
        let (low, high) = (at.min(last), at.max(last));
        let mut on = aims.iter().copied().filter(|a| (low..=high).contains(a));
        let met = if dir == 1 { on.next() } else { on.last() }?;
        let left = remaining - self.metres(at, met, dir);
        (met == at || left >= 0.0).then_some((met, left))
    }

    /// The nodes that hold the aim, in order.
    fn aims(&self, network: &Network, aim: [f32; 3], out: &mut Vec<u32>) {
        out.clear();
        for road in &self.roads {
            if !in_box(&road.reach, aim) {
                continue;
            }
            let Some(segment) = network.get(&road.id) else {
                continue;
            };
            for (k, n) in segment.nodes.iter().enumerate() {
                if holds(segment, k as i32, n, aim) {
                    out.push(road.first + k as u32);
                }
            }
        }
    }

    fn key(&self, at: u32) -> (i32, i32) {
        let road = &self.roads[self.roads.partition_point(|road| road.first <= at) - 1];
        (road.id, (at - road.first) as i32)
    }

    /// [`walk`] over the tables, `most` states taken back at most.
    fn walk(&self, scratch: &mut Scratch, start: Place, forward: usize, most: usize) -> Walked {
        let limit = self.roads.len() << 10;
        let (mut popped, mut looked) = (0usize, 0usize);
        let mut s = start;
        scratch.stack.clear();
        scratch.taken.clear();
        loop {
            #[cfg(test)]
            worked(1, 0);
            let (last, all, own) = self.stretch(s.at, s.dir, forward);
            // As many nodes as the walk may look at, and the one a type 3
            // has it look at twice.
            looked += last.abs_diff(s.at) as usize + 2;
            if looked > limit {
                return Walked::Unsure;
            }
            if let Some((at, left)) = self.meets(&scratch.aims, s.at, last, s.dir, s.remaining) {
                let post = at as usize;
                s.at = at;
                s.remaining = left - metres(self.posts[post + 1].before - self.posts[post].before);
                return Walked::Found(s);
            }
            let mut go_on = false;
            let number = self.posts[last as usize].turns[s.dir as usize];
            let after = s.remaining - all;
            if number != NO_TURN && after >= 0.0 {
                let turn = self.turns[usize::from(number)];
                let ends = &self.ends[turn.first as usize..][..usize::from(turn.count)];
                match turn.kind {
                    TurnKind::Stop => {}
                    TurnKind::Follow => {
                        let end = &ends[0];
                        s.remaining = end.remaining(own, after);
                        s.at = end.to;
                        s.dir = u32::from(end.dir);
                        go_on = end.open[forward];
                    }
                    TurnKind::Branch => {
                        let junction = scratch.taken.len();
                        scratch.taken.push(Taken {
                            before: s.taken,
                            turn: number,
                        });
                        for (k, end) in ends.iter().enumerate() {
                            if scratch.stack.len() == STATES {
                                break;
                            }
                            scratch.stack.push(Place {
                                at: end.to,
                                dir: u32::from(end.dir),
                                remaining: end.remaining(own, after),
                                taken: taken_at(junction, k),
                            });
                        }
                    }
                }
            }
            if !go_on {
                let Some(state) = scratch.stack.pop() else {
                    return Walked::None;
                };
                s = state;
                // The junctions past this state's own are done with.
                let junctions = s.taken.map_or(0, |taken| taken.get() >> 2);
                scratch.taken.truncate(junctions as usize);
                popped += 1;
                scratch.states += 1;
                if popped > self.connections {
                    return Walked::None;
                }
                if popped > most {
                    return Walked::Undecided;
                }
            }
        }
    }

    /// The choices on the way to a state ([`walk`]'s): at each junction every
    /// connection before the one taken refused.
    fn choices(&self, junctions: &[Taken], last: Option<std::num::NonZeroU32>) -> Choices {
        let on_way = || {
            std::iter::successors(last, |taken| {
                junctions[(taken.get() >> 2) as usize - 1].before
            })
        };
        // Each records one choice at least, so the first ones fill the list.
        let mut way = [None; CHOICES];
        let count = on_way().count();
        for (k, taken) in on_way().enumerate() {
            if let Some(slot) = way.get_mut(count - 1 - k) {
                *slot = Some(taken.get());
            }
        }
        let mut choices = Choices::default();
        for taken in way.into_iter().flatten() {
            let junction = junctions[(taken >> 2) as usize - 1];
            let turn = self.turns[usize::from(junction.turn)];
            let ends = &self.ends[turn.first as usize..][..=(taken & 3) as usize];
            for (k, end) in ends.iter().enumerate() {
                if let Some(id) = end.id {
                    choices.record(i32::from(id), k == ends.len() - 1);
                }
            }
        }
        choices
    }

    /// Whether any way at all leads from `start` to an aim within its
    /// metres, the original's limits aside: each junction's end is looked
    /// along again only when reached with more metres left than before (a
    /// walk with fewer goes nowhere one with more does not, the sums'
    /// rounding included: it keeps their order). True also when it cannot
    /// tell.
    fn reaches(&self, scratch: &mut Scratch, start: Place, forward: usize) -> bool {
        let mark = scratch.marks[forward];
        scratch.ahead.clear();
        scratch.ahead.push_back(Ahead {
            remaining: start.remaining,
            at: start.at,
            dir: start.dir,
        });
        let mut looked = 0;
        while let Some(Ahead {
            mut remaining,
            mut at,
            mut dir,
        }) = scratch.ahead.pop_front()
        {
            looked += 1;
            if looked > LOOKED {
                scratch.mark(forward);
                return true;
            }
            for followed in 0.. {
                #[cfg(test)]
                worked(0, 1);
                let (last, all, own) = self.stretch(at, dir, forward);
                if followed > FOLLOWED
                    || self
                        .meets(&scratch.aims, at, last, dir, remaining)
                        .is_some()
                {
                    scratch.mark(forward);
                    return true;
                }
                let turn = self.posts[last as usize].turns[dir as usize];
                let after = remaining - all;
                if turn == NO_TURN || after < 0.0 {
                    break;
                }
                let turn = self.turns[usize::from(turn)];
                let places = turn.first as usize..turn.first as usize + usize::from(turn.count);
                match turn.kind {
                    TurnKind::Stop => break,
                    TurnKind::Follow => {
                        let end = &self.ends[places.start];
                        if !end.open[forward] {
                            break;
                        }
                        remaining = end.remaining(own, after);
                        at = end.to;
                        dir = u32::from(end.dir);
                    }
                    TurnKind::Branch => {
                        for place in places {
                            let end = &self.ends[place];
                            let left = end.remaining(own, after);
                            let reached = &mut scratch.reached[place];
                            if reached.0 == mark && reached.1 >= left {
                                continue;
                            }
                            *reached = (mark, left);
                            scratch.ahead.push_back(Ahead {
                                remaining: left,
                                at: end.to,
                                dir: u32::from(end.dir),
                            });
                        }
                        break;
                    }
                }
            }
        }
        false
    }

    /// The state [`walk`] comes to from node `at` of road `road`.
    fn search(
        &self,
        network: &Network,
        scratch: &mut Scratch,
        aim: [f32; 3],
        start: &Start,
        budget: f32,
        forward: bool,
    ) -> Option<State> {
        let plain = || walk(network, self.connections, start.node, aim, budget, forward);
        if !self.whole {
            return plain();
        }
        if scratch.aims.is_empty() {
            return None;
        }
        let post = start.at as usize;
        let own = metres(self.posts[post + 1].before - self.posts[post].before);
        let from = Place {
            at: start.at,
            remaining: if forward { budget } else { own + budget },
            dir: u32::from(forward),
            taken: None,
        };
        let way = usize::from(forward);
        let mut walked = self.walk(scratch, from, way, PATIENCE);
        if matches!(walked, Walked::Undecided) {
            if !self.reaches(scratch, from, way) {
                return None;
            }
            walked = self.walk(scratch, from, way, usize::MAX);
        }
        match walked {
            Walked::Found(place) => Some(State {
                node: self.key(place.at),
                remaining: place.remaining,
                dir: place.dir,
                choices: self.choices(&scratch.taken, place.taken),
            }),
            Walked::None => None,
            Walked::Undecided | Walked::Unsure => plain(),
        }
    }
}

/// The most roads [`Roads::reaches`] looks along, and the most followed in
/// place for one: past either it cannot tell.
const LOOKED: usize = 1 << 11;
const FOLLOWED: usize = 1 << 10;

/// 1/256 m to metres.
fn metres(length: u32) -> f32 {
    length as f32 / 256.0
}

/// Whether a node holds the aim (`0x41B230`): strictly inside its widths and
/// its stretch, under 4 m of height.
fn holds(road: &Segment, index: i32, n: &Node, aim: [f32; 3]) -> bool {
    width_test(n, aim) < 0.0
        && stretch_test(road, index, n, along(n, aim)) < 0.0
        && (height(n) - aim[2]).abs() < 4.0
}

/// A node the search walks from, and its road's way there.
#[derive(Clone, Copy, Debug)]
struct Start {
    node: (i32, i32),
    /// Its place in [`Roads::posts`].
    at: u32,
    unit: [f32; 2],
}

/// The search's start nodes about `pos`, in its order: each route whose box
/// holds it, its first node at the stride that does.
fn starts(network: &Network, roads: &Roads, pos: [f32; 3], out: &mut Vec<Start>) {
    out.clear();
    for road in &roads.roads {
        if !in_box(&road.bounds, pos) {
            continue;
        }
        let Some(segment) = network.get(&road.id) else {
            continue;
        };
        let mut k = 0usize;
        while k < segment.nodes.len() {
            let n = &segment.nodes[k];
            if (pos[2] - height(n)).abs() < 4.0
                && width_test(n, pos) <= 0.0
                && stretch_test(segment, k as i32, n, along(n, pos)) <= 0.0
            {
                out.push(Start {
                    node: (road.id, k as i32),
                    at: road.first + k as u32,
                    unit: unit(n),
                });
                break;
            }
            let step = ((n.xy[0] - pos[0]).hypot(n.xy[1] - pos[1]) * 0.02) as usize;
            k += step.max(1);
        }
    }
}

/// `0x41B820(out, pos, dir, aim, budget, 1, 0)`: the shortest way from a
/// start node about the car (`starts`), the way along `dir`, to `aim`; the
/// first of equals, no more looked for after six.
fn road_search(
    network: &Network,
    roads: &Roads,
    starts: &[Start],
    dir: [f32; 2],
    aim: [f32; 3],
    budget: f32,
    scratch: &mut Scratch,
) -> Option<Way> {
    let mut best: Option<Way> = None;
    let mut ways = 0;
    for start in starts {
        let forward = start.unit[0] * dir[0] + start.unit[1] * dir[1] > 0.0;
        let Some(state) = roads.search(network, scratch, aim, start, budget, forward) else {
            continue;
        };
        let way = Way {
            start: start.node,
            start_forward: forward,
            end: state.node,
            end_forward: state.dir == 1,
            metres: budget - state.remaining,
            choices: state.choices,
        };
        if best.as_ref().is_none_or(|b| way.metres < b.metres) {
            best = Some(way);
        }
        ways += 1;
        if ways > 5 {
            break;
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
/// 1 m/s; failing, the reverse. `roads` are the network's own tables. With
/// it how many states the walks took back.
pub fn chase(
    network: &Network,
    roads: &Roads,
    pos: [f32; 3],
    velocity: [f32; 2],
    forward: [f32; 2],
    speed: f32,
    aim: [f32; 3],
) -> (Option<Way>, u32) {
    if roads.roads.len() != network.len() {
        // A file whose tables were let go ([`Roads`]): made for this search.
        let roads = Roads::new(network);
        return chase(network, &roads, pos, velocity, forward, speed, aim);
    }
    let d = if speed < 1.0 { forward } else { velocity };
    let mut scratch = SCRATCH
        .try_with(|kept| std::mem::take(&mut *kept.borrow_mut()))
        .unwrap_or_default();
    scratch.begin(roads.ends.len());
    let mut from = std::mem::take(&mut scratch.starts);
    starts(network, roads, pos, &mut from);
    let mut aims = std::mem::take(&mut scratch.aims);
    roads.aims(network, aim, &mut aims);
    scratch.aims = aims;
    let mut search = |d: [f32; 2]| road_search(network, roads, &from, d, aim, BUDGET, &mut scratch);
    let way = search(d).or_else(|| search([-d[0], -d[1]]));
    scratch.starts = from;
    let states = scratch.states;
    let _ = SCRATCH.try_with(|kept| *kept.borrow_mut() = scratch);
    (way, states)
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

    fn network() -> Option<(Network, Roads)> {
        let bytes = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin").ok()?;
        let file = crate::ai_route::parse_route_file(&bytes).ok()?;
        Some((file.network, file.roads))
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
        let Some((network, roads)) = network() else {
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
            let way = chase(
                &network,
                &roads,
                pos,
                [d[0] * 20.0, d[1] * 20.0],
                d,
                20.0,
                aim,
            )
            .0
            .unwrap_or_else(|| panic!("{car:?} to {aim_key:?}"));
            assert_eq!(way.start, car, "{car:?} to {aim_key:?}");
            assert!(way.start_forward);
            assert_eq!(way.end, end, "{car:?} to {aim_key:?}");
            assert!((way.metres - metres).abs() < 0.01, "{}", way.metres);
            assert_eq!(way.choices[..], choices[..]);
            let mut words = [0u32; 16];
            pin(&mut words, &way.choices);
            assert_eq!(words[0], word);
            unpin(&mut words);
            assert!(words.iter().all(|&w| w & 7 == 0));
        }
        // Tables let go are made again, not taken for a network of no roads.
        let (pos, aim) = (at(&network, (101, 18)), at(&network, (142, 7)));
        let d = unit(node(&network, (101, 18)).unwrap());
        assert_eq!(
            chase(&network, &Roads::default(), pos, d, d, 5.0, aim),
            chase(&network, &roads, pos, d, d, 5.0, aim)
        );
        let pos = at(&network, (101, 0));
        let d = unit(node(&network, (101, 0)).unwrap());
        assert!(
            chase(&network, &roads, pos, d, d, 5.0, at(&network, (101, 62)))
                .0
                .is_none()
        );
    }

    /// The search over the tables comes to what the original's whole one
    /// does ([`walk`]), to the bit:
    /// from places along every road of free roam's, on it and beside it,
    /// each way, to aims at every distance up to past the budget, the
    /// original's limit of states met by some.
    #[test]
    fn the_quicker_search_finds_the_same_ways() {
        let Some((network, roads)) = network() else {
            return;
        };
        assert!(roads.whole);
        let plain = Roads {
            whole: false,
            ..roads.clone()
        };
        let keys: Vec<(i32, i32)> = network
            .iter()
            .flat_map(|(&id, segment)| (0..segment.nodes.len() as i32).map(move |k| (id, k)))
            .collect();
        let asked = std::env::var("CHASE_CASES")
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(4000usize);
        let mut seed = 7u64;
        let mut draw = |n: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % n
        };
        let (mut found, mut none) = (0, 0);
        let (mut walked, mut reached) = (0, 0);
        let mut done = 0;
        while done < asked {
            let from = keys[draw(keys.len())];
            let to = keys[draw(keys.len())];
            let (mut pos, aim) = (at(&network, from), at(&network, to));
            if (pos[0] - aim[0]).hypot(pos[1] - aim[1]) > 20.0 + draw(400) as f32 {
                continue;
            }
            done += 1;
            pos[0] += draw(9) as f32 - 4.0;
            pos[1] += draw(9) as f32 - 4.0;
            let d = unit(node(&network, from).unwrap());
            let d = if draw(2) == 0 { d } else { [-d[0], -d[1]] };
            let speed = [0.5, 30.0][draw(2)];
            WORK.with(|w| w.set((0, 0)));
            let (quick, _) = chase(&network, &roads, pos, d, d, speed, aim);
            let work = WORK.with(|w| w.get());
            let (whole, _) = chase(&network, &plain, pos, d, d, speed, aim);
            let bits = |way: &Option<Way>| way.as_ref().map(|way| way.metres.to_bits());
            assert_eq!(quick, whole, "{from:?} {pos:?} {d:?} to {to:?}");
            assert_eq!(bits(&quick), bits(&whole));
            found += usize::from(quick.is_some());
            none += usize::from(quick.is_none());
            walked += work.0;
            reached += work.1;
        }
        println!("{found} found, {none} not; {walked} stretches walked, {reached} looked along");
        assert!(found > asked / 4 && none > asked / 100);
    }

    /// The aim is the leader's controller's node where it has one (the
    /// player's tracker's, `0x5EC0B0`), the node's own height; with none, or
    /// a node not in the file, the leader's place.
    #[test]
    fn the_aim_is_the_leaders_node() {
        let Some((network, _)) = network() else {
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
