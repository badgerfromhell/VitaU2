//! The GPS (item 71, research note O5c, `tools/research-open/OPEN.md`): the
//! original's search for a way over Bayview's roads from the car to a place
//! picked on the World Map, and the way ahead along what it found.
//!
//! The roads are `RoutesFreeRoam.bin`'s, the traffic's (`traffic_lanes`). A
//! request (`0x413120`, `0x40C440`) seeds from every road whose bounds hold
//! the car (`0x422B90`): one point a road, the first whose footprint, widened
//! by 5 m, holds the car within 4 m of its height, facing either way. Each
//! seed walks on (`0x420270`) to its next junction, the target or a dead
//! end. The search (`0x422F90`) then pops the cheapest node, the last of a
//! list kept sorted from dearest to cheapest (`0x40C4D0`), and walks each of
//! its ways out (`0x41AE40`, `0x41AD40`), keeping only a cheaper arrival at
//! a point and direction already known. The list holds 159 and the points
//! done 1,279. A node's cost is the road walked and its estimate the straight
//! distance left. What it finds is the first point, its direction, and one
//! word a junction passed: the connection's index, with bit 13 on the one
//! taken (`0x41AD40`), which the guidance replays (`0x41AF90`).
//!
//! The arithmetic is the research's (`o5_gps_solver.py`): binary64 where the
//! original keeps its wide intermediates and f32 where it stores, so the
//! search pops what the research's 54 searches pop.
//!
//! The way ahead is the player's tracker's second collection
//! (`player_tracker::GpsWay`, `0x42A360`): from where [`Path::replay`]
//! finds the car (`0x41AF90`) the shared route geometry (`0x428030`) laid
//! along the route, its forks taken by the route's own words (`0x418960`),
//! and the arrow's point on it (`0x5F3CB0`, `0x419D20`). [`ahead`], the
//! route's points joined by straight lines, stays for a frame with no
//! tracker (a drag, a reset waiting).
//!
//! Ours: the search runs to a time budget the caller sets, where the
//! original yields 0.6 ms into its update (`0x783D4C`, `0x783D50`).

use crate::traffic_lanes::{Network, Point};

/// The direction's scale: `1 / 32767` stored as an f32 (`0x81E7FC`, written
/// at `0x77A620` from `0x784250` over `0x783490`).
const SCALE: f64 = (1.0f32 / 32_767.0f32) as f64;
/// The seed's footprint widened by this, metres, its edges included
/// (`0x783D3C`).
const SEED_MARGIN: f64 = 5.0;
/// A point's height within this of the car's or the target's (`0x783D44`).
const HEIGHT: f64 = 4.0;
/// The seed's stride along a road: a point's distance from the car times
/// this, at least one point (`0x7851C0`, 0.02 as an f32).
const STRIDE: f64 = 0.02f32 as f64;
/// A walk gives up past this much road from where it began (`0x784500`).
const WALK_LIMIT: f64 = 10_000.0;
/// The estimate of a node with nowhere to go (`0x47C34F80`).
const NOWHERE: f32 = 99_999.0;
/// The open list's and the closed list's room (`0x42321D`, `0x423267`).
const OPEN_ROOM: usize = 159;
const CLOSED_ROOM: usize = 1_279;
/// The path's words are appended while there are fewer than this
/// (`0x41ADA1`).
const WORDS: usize = 63;
/// A walk's points at most (ours: the original has no guard, and no walk of
/// the research's found a loop that does not progress).
const STEP_GUARD: usize = 100_000;
/// The replay finds the car at the first point whose footprint holds it
/// within this, metres (`0x41AF90`).
const ON_ROUTE: f64 = 5.0;
/// Arrival: the car within this of the target across the ground, and in
/// height (`0x42A360`, `0x783C54`, `0x783C58`).
pub const ARRIVAL: f32 = 30.0;
pub const ARRIVAL_HEIGHT: f32 = 4.0;
/// The arrow's look ahead: the car's speed times 1.5, at least 100 m
/// (`0x5F3CB0`, `0x40A2A0`, `0x783C48`, `0x783C4C`).
const LOOK_GAIN: f32 = 1.5;
const LOOK_LEAST: f32 = 100.0;
/// The player's selector: `0x413120` gives a car whose driver is the
/// human's (kind 1) selector 2.
pub const HUMAN: u8 = 2;

/// Which points a selector may use (`0x5D8BB0`): bit 11, 25 or 27.
fn point_allowed(flags: u32, selector: u8) -> bool {
    match selector {
        0 => flags >> 11 & 1 != 0,
        1 => flags >> 25 & 1 != 0,
        2 => flags >> 27 & 1 != 0,
        _ => false,
    }
}

/// How a selector takes a connection: across without a choice
/// (`0x5DCBE0`), or not at all (`0x5DCB90`, `0x5DCC30`). The kind is the
/// low nibble, selector 1's the next.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Policy {
    automatic: bool,
    skip: bool,
}

fn policy(flags: u32, selector: u8) -> Policy {
    if selector > 2 {
        return Policy {
            automatic: false,
            skip: false,
        };
    }
    let kind = flags >> if selector == 1 { 4 } else { 0 } & 15;
    Policy {
        automatic: kind == 2 || selector == 2 && kind == 8,
        skip: kind == 7 || selector == 0 && kind == 8 || kind == 5 || kind == 10,
    }
}

/// A road point: its route's index in the network and its own in the route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ref {
    pub route: usize,
    pub point: usize,
}

/// A way out of a node (`0x41AE40`): the point, the direction it is
/// driven, and the connection taken, `u16::MAX` for none to choose.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Successor {
    point: Ref,
    forward: bool,
    connection: u16,
}

/// A search node (`0x4201D0`). `forward` is the travel along the route's
/// points.
#[derive(Clone, Debug)]
struct Node {
    first: Ref,
    initial: bool,
    current: Option<Ref>,
    forward: bool,
    cost: f32,
    estimate: f32,
    goal: bool,
    words: Vec<u16>,
    successors: Vec<Successor>,
}

impl Node {
    /// The sort's key, summed wide (`0x40C4D0`).
    fn total(&self) -> f64 {
        f64::from(self.cost) + f64::from(self.estimate)
    }
}

/// The two axes of a point's line, wide.
fn axes(point: &Point) -> (f64, f64) {
    (
        f64::from(point.direction[0]) * SCALE,
        f64::from(point.direction[1]) * SCALE,
    )
}

/// How far `at` lies outside a point's footprint, across and along
/// (`0x40CD00`, `0x40CE90`, `0x40CE10`), negative inside. The footprint runs
/// forward over the point's own segment and back over `back`.
fn outside(point: &Point, back: f64, at: [f32; 2]) -> (f64, f64) {
    let (nx, ny) = axes(point);
    let dx = f64::from(at[0]) - f64::from(point.position[0]);
    let dy = f64::from(at[1]) - f64::from(point.position[1]);
    let along = f64::from((dx * nx + dy * ny) as f32);
    let across = dx * ny - dy * nx;
    let [left, right] = point.widths.map(f64::from);
    let across = if across > 0.0 {
        across - right
    } else {
        -(across + left)
    };
    let length = f64::from(point.length);
    let along = if along > 0.0 {
        along - length
    } else {
        -(along + back)
    };
    (across, along)
}

/// The network as the search reads it.
struct Roads<'a> {
    net: &'a Network,
    selector: u8,
}

impl Roads<'_> {
    fn point(&self, at: Ref) -> &Point {
        &self.net.points[self.net.routes[at.route].first + at.point]
    }

    /// The next point along the route or the one before it, none at its
    /// ends (`0x5D8A40`).
    fn adjacent(&self, at: Ref, forward: bool) -> Option<Ref> {
        let point = if forward {
            at.point + 1
        } else {
            at.point.checked_sub(1)?
        };
        (point < self.net.routes[at.route].count).then_some(Ref {
            route: at.route,
            point,
        })
    }

    /// A point's connections in their stored order, those past the file's
    /// own passed (`0x5D4380`, `0x5D43C0`).
    fn linked(&self, at: Ref) -> impl Iterator<Item = usize> + '_ {
        let count = self.net.connections.len();
        self.point(at)
            .connections
            .into_iter()
            .map(usize::from)
            .filter(move |&index| index != usize::from(u16::MAX) && index < count)
    }

    /// Where a connection leads (`0x5D86D0`): a first nibble of 3 leads to
    /// the point it is stored on.
    fn destination(&self, index: usize) -> Option<Ref> {
        let connection = &self.net.connections[index];
        let (route, point) = if connection.flags & 15 == 3 {
            connection.at
        } else {
            connection.to
        };
        let route = self.net.route_index(route)?;
        let point = usize::from(point);
        (point < self.net.routes[route].count).then_some(Ref { route, point })
    }

    /// The segment behind a point's length, its own at the route's start.
    fn back(&self, at: Ref) -> f64 {
        let behind = self.adjacent(at, false).map_or(at, |behind| behind);
        f64::from(self.point(behind).length)
    }

    /// The goal (`0x413250`): the target strictly inside the point's
    /// footprint and within 4 m of its height.
    fn goal(&self, at: Ref, target: [f32; 3]) -> bool {
        let point = self.point(at);
        let (across, along) = outside(point, self.back(at), [target[0], target[1]]);
        across < 0.0
            && along < 0.0
            && (f64::from(point.position[2]) - f64::from(target[2])).abs() < HEIGHT
    }

    /// The seed's test of a point (`0x422B90`): the car within the footprint
    /// widened by 5 m, its edges included, and 4 m of the height, with the
    /// line not square to the car. Some(true) when the car faces along it.
    fn seed(point: &Point, start: [f32; 3], axis: [f32; 2]) -> Option<bool> {
        let (nx, ny) = axes(point);
        let dx = f64::from(start[0]) - f64::from(point.position[0]);
        let dy = f64::from(start[1]) - f64::from(point.position[1]);
        let dot = (nx * f64::from(axis[0]) + ny * f64::from(axis[1])) as f32;
        let along = f64::from((dx * nx + dy * ny) as f32);
        let across = f64::from((dx * ny - dy * nx) as f32);
        let [left, right] = point.widths.map(f64::from);
        let length = f64::from(point.length);
        let inside = (-SEED_MARGIN..=length + SEED_MARGIN).contains(&along)
            && (-left - SEED_MARGIN..=right + SEED_MARGIN).contains(&across);
        let level = (f64::from(point.position[2]) - f64::from(start[2])).abs() < HEIGHT;
        (dot.abs() > 0.0 && inside && level).then_some(dot > 0.0)
    }

    /// The distance from one point to another along the first's line, or
    /// against the line behind it (`0x40CBC0`).
    fn transition(&self, from: Ref, to: Ref, reverse: bool) -> f64 {
        let (p, q) = (self.point(from), self.point(to));
        let tangent = if reverse {
            self.point(self.adjacent(from, false).unwrap_or(from))
        } else {
            p
        };
        let (mut nx, mut ny) = axes(tangent);
        if reverse {
            nx = f64::from(-nx as f32);
            ny = f64::from(-ny as f32);
        }
        (f64::from(q.position[0]) - f64::from(p.position[0])) * nx
            + (f64::from(q.position[1]) - f64::from(p.position[1])) * ny
    }

    /// A node's ways out (`0x41AE40`): each connection that serves its
    /// direction (bit 18 against it) in stored order, one taken without a
    /// choice ending the list; then the next point along the route. A
    /// connection serving the other direction whose first nibble is 3 ends
    /// the list before that.
    fn successors(&self, node: &Node) -> Vec<Successor> {
        let mut out = Vec::new();
        let Some(at) = node.current.filter(|_| !node.goal) else {
            return out;
        };
        let forward = node.forward;
        for index in self.linked(at) {
            let flags = self.net.connections[index].flags;
            if (flags >> 18 & 1 != 0) == forward {
                if flags & 15 == 3 {
                    return out;
                }
                continue;
            }
            let policy = policy(flags, self.selector);
            let Some(point) = self.destination(index) else {
                continue;
            };
            let turned = forward ^ (flags >> 23 & 1 != 0);
            if policy.automatic {
                out.push(Successor {
                    point,
                    forward: turned,
                    connection: u16::MAX,
                });
                return out;
            }
            if !policy.skip {
                out.push(Successor {
                    point,
                    forward: turned,
                    connection: index as u16,
                });
            }
        }
        if let Some(point) = self.adjacent(at, forward) {
            out.push(Successor {
                point,
                forward,
                connection: u16::MAX,
            });
        }
        out
    }

    /// The straight distance left, 0 at the goal, 99,999 with nowhere to go.
    fn estimate(&self, node: &Node, target: [f32; 3]) -> f32 {
        match node.current {
            None => NOWHERE,
            Some(_) if node.goal => 0.0,
            Some(at) => {
                let point = self.point(at);
                (f64::from(point.position[0]) - f64::from(target[0]))
                    .hypot(f64::from(point.position[1]) - f64::from(target[1]))
                    as f32
            }
        }
    }

    /// A node walked on to its next choice (`0x420270`): it stops at the
    /// goal, at a junction with a choice, or gives up past 10 km, on a point
    /// its selector may not use, or where a connection serving its direction
    /// has a first nibble of 3. A connection taken without a choice is
    /// crossed, the route's way turned by bit 23.
    fn advance(&self, node: &mut Node, target: [f32; 3]) {
        let start = f64::from(node.cost);
        let mut steps = 0usize;
        while let Some(at) = node.current {
            steps += 1;
            if steps > STEP_GUARD {
                node.current = None;
                break;
            }
            let forward = node.forward;
            let point = self.point(at);
            if f64::from(node.cost) - start > WALK_LIMIT {
                node.current = None;
                break;
            }
            if self.goal(at, target) {
                node.goal = true;
                break;
            }
            if !point_allowed(point.flags, self.selector) {
                node.current = None;
                break;
            }
            let mut automatic = None;
            let mut stop = false;
            for index in self.linked(at) {
                let flags = self.net.connections[index].flags;
                if (flags >> 18 & 1 != 0) == forward {
                    continue;
                }
                if flags & 15 == 3 {
                    node.current = None;
                    stop = true;
                    break;
                }
                let policy = policy(flags, self.selector);
                if policy.automatic {
                    automatic = Some(index);
                    break;
                }
                if !policy.skip {
                    stop = true;
                    break;
                }
            }
            if stop {
                break;
            }
            let (delta, next) = match automatic {
                Some(index) => {
                    let Some(to) = self.destination(index) else {
                        node.current = None;
                        break;
                    };
                    let delta = self.transition(at, to, !forward);
                    node.forward ^= self.net.connections[index].flags >> 23 & 1 != 0;
                    (delta, Some(to))
                }
                None => {
                    let tangent = if forward {
                        point
                    } else {
                        self.point(self.adjacent(at, false).unwrap_or(at))
                    };
                    (f64::from(tangent.length), self.adjacent(at, forward))
                }
            };
            node.cost = (f64::from(node.cost) + delta) as f32;
            node.current = next;
        }
        node.estimate = self.estimate(node, target);
        node.successors = self.successors(node);
    }

    /// A seed's node, walked on (`0x4201D0`, `0x420270`).
    fn start(&self, at: Ref, forward: bool, target: [f32; 3]) -> Node {
        let mut node = Node {
            first: at,
            initial: forward,
            current: Some(at),
            forward,
            cost: 0.0,
            estimate: 0.0,
            goal: false,
            words: Vec::new(),
            successors: Vec::new(),
        };
        self.advance(&mut node, target);
        node
    }

    /// The node down a parent's way out `k` (`0x41AD40`): the transition's
    /// distance added, the unchosen ways' connections appended and the
    /// chosen one's with bit 13, then walked on.
    fn child(&self, parent: &Node, k: usize, target: [f32; 3]) -> Node {
        let way = parent.successors[k];
        let from = parent.current.unwrap_or(way.point);
        let mut words = parent.words.clone();
        for other in &parent.successors[..k] {
            if words.len() < WORDS {
                words.push(other.connection & 0x1FFF);
            }
        }
        if way.connection != u16::MAX && words.len() < WORDS {
            words.push(way.connection & 0x1FFF | 0x2000);
        }
        let mut node = Node {
            first: parent.first,
            initial: parent.initial,
            current: Some(way.point),
            forward: way.forward,
            cost: (f64::from(parent.cost) + self.transition(from, way.point, !parent.forward))
                as f32,
            estimate: 0.0,
            goal: false,
            words,
            successors: Vec::new(),
        };
        self.advance(&mut node, target);
        node
    }
}

/// What a search found: the route the guidance replays.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// The first point and whether it is driven along its route.
    pub first: Ref,
    pub forward: bool,
    /// One word a junction passed (`0x41AD40`).
    pub words: Vec<u16>,
    /// The point whose footprint holds the target, and the road to it.
    pub end: Ref,
    pub cost: f32,
    /// The selector it was found under, which the replay reads too.
    pub selector: u8,
}

/// A search's end (`0x4268A0`): found, status 2; seeded and not found,
/// status 3; nowhere to start, status 4.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Found(Path),
    Failed { seeded: bool },
}

impl Outcome {
    pub fn status(&self) -> u8 {
        match self {
            Outcome::Found(_) => 2,
            Outcome::Failed { seeded: true } => 3,
            Outcome::Failed { seeded: false } => 4,
        }
    }
}

/// A search under way (`0x40C440`'s request, `0x422B90`, `0x422F90`).
#[derive(Clone, Debug)]
pub struct Search {
    selector: u8,
    target: [f32; 3],
    open: Vec<Node>,
    closed: Vec<(Option<Ref>, bool, f32)>,
    /// Nodes the seeds made (`+0x16CC`).
    pub seeded: usize,
    pub popped: usize,
    pub rejected: usize,
    pub reopened: usize,
    pub overflow: usize,
    outcome: Option<Outcome>,
}

impl Search {
    /// A request from the car at `start`, facing `axis`, to `target`, its
    /// seeds made at once (the original yields between roads too).
    pub fn new(
        net: &Network,
        start: [f32; 3],
        axis: [f32; 2],
        target: [f32; 3],
        selector: u8,
    ) -> Self {
        let roads = Roads { net, selector };
        let mut open = Vec::new();
        for (route_index, route) in net.routes.iter().enumerate() {
            let [x0, y0, x1, y1] = route.bounds;
            if route.kind != 0 || !(x0..=x1).contains(&start[0]) || !(y0..=y1).contains(&start[1]) {
                continue;
            }
            let mut index = 0usize;
            while index < route.count {
                let at = Ref {
                    route: route_index,
                    point: index,
                };
                let point = roads.point(at);
                if let (Some(facing), true) = (
                    Roads::seed(point, start, axis),
                    point_allowed(point.flags, selector),
                ) {
                    open.push(roads.start(at, facing, target));
                    open.push(roads.start(at, !facing, target));
                    break;
                }
                let away = (f64::from(point.position[0]) - f64::from(start[0]))
                    .hypot(f64::from(point.position[1]) - f64::from(start[1]));
                index += ((away * STRIDE).trunc() as usize).max(1);
            }
        }
        open.sort_by(|a, b| b.total().total_cmp(&a.total()));
        let seeded = open.len();
        Self {
            selector,
            target,
            open,
            closed: Vec::new(),
            seeded,
            popped: 0,
            rejected: 0,
            reopened: 0,
            overflow: 0,
            outcome: None,
        }
    }

    /// Pops on until the search ends or `out_of_time` says to yield, asked
    /// before each pop after the first. The outcome once it has ended.
    pub fn run(
        &mut self,
        net: &Network,
        mut out_of_time: impl FnMut() -> bool,
    ) -> Option<&Outcome> {
        if self.outcome.is_some() {
            return self.outcome.as_ref();
        }
        let roads = Roads {
            net,
            selector: self.selector,
        };
        let mut first = true;
        while let Some(node) = self.open.last() {
            if !first && out_of_time() {
                return None;
            }
            first = false;
            let node = node.clone();
            self.open.pop();
            self.popped += 1;
            if node.goal {
                if let Some(end) = node.current {
                    self.outcome = Some(Outcome::Found(Path {
                        first: node.first,
                        forward: node.initial,
                        words: node.words.clone(),
                        end,
                        cost: node.cost,
                        selector: self.selector,
                    }));
                    return self.outcome.as_ref();
                }
            }
            for k in 0..node.successors.len() {
                let child = roads.child(&node, k, self.target);
                let same = |current: Option<Ref>, forward: bool| {
                    current == child.current && forward == child.forward
                };
                let (mut open_at, mut closed_at, mut reject) = (None, None, false);
                for (index, old) in self.open.iter().enumerate() {
                    if same(old.current, old.forward) {
                        open_at = Some(index);
                        if child.cost >= old.cost {
                            reject = true;
                            break;
                        }
                    }
                }
                if !reject {
                    for (index, old) in self.closed.iter().enumerate() {
                        if same(old.0, old.1) {
                            closed_at = Some(index);
                            if child.cost >= old.2 {
                                reject = true;
                                break;
                            }
                        }
                    }
                }
                if reject {
                    self.rejected += 1;
                    continue;
                }
                if let Some(index) = closed_at {
                    self.closed.remove(index);
                    self.reopened += 1;
                }
                if let Some(index) = open_at {
                    self.open[index] = child;
                } else if self.open.len() < OPEN_ROOM {
                    self.open.push(child);
                } else {
                    self.overflow += 1;
                }
                self.open.sort_by(|a, b| b.total().total_cmp(&a.total()));
            }
            if self.closed.len() < CLOSED_ROOM {
                self.closed.push((node.current, node.forward, node.cost));
            }
        }
        self.outcome = Some(Outcome::Failed {
            seeded: self.seeded > 0,
        });
        self.outcome.as_ref()
    }
}

impl Path {
    /// The route's points as `0x41AF90` replays them, from the first to the
    /// one whose footprint holds the target across the ground (or the road's
    /// end): at each point a connection serving the travel is crossed when
    /// taken without a choice, or when the next word names it with bit 13; a
    /// word naming it without is passed; one serving the other way with a
    /// first nibble of 3 ends the look at the connections.
    pub fn trail(&self, net: &Network, target: [f32; 3]) -> Vec<Ref> {
        self.walk(net, target)
            .into_iter()
            .map(|(at, _)| at)
            .collect()
    }

    /// [`Path::trail`]'s points, each with the way it is travelled: along
    /// its route or against it (`0x41AF90`'s local flag, turned at each
    /// crossed connection's bit 23).
    pub fn walk(&self, net: &Network, target: [f32; 3]) -> Vec<(Ref, bool)> {
        let roads = Roads {
            net,
            selector: self.selector,
        };
        let mut out = Vec::new();
        let (mut at, mut forward, mut word) = (Some(self.first), self.forward, 0usize);
        while let Some(here) = at {
            out.push((here, forward));
            if out.len() > STEP_GUARD {
                break;
            }
            let (across, along) =
                outside(roads.point(here), roads.back(here), [target[0], target[1]]);
            if across < 0.0 && along < 0.0 {
                break;
            }
            let mut crossed = None;
            for index in roads.linked(here) {
                let flags = net.connections[index].flags;
                if (flags >> 18 & 1 != 0) == forward {
                    if flags & 15 == 3 {
                        break;
                    }
                    continue;
                }
                let policy = policy(flags, self.selector);
                if policy.automatic {
                    crossed = Some(index);
                    break;
                }
                if policy.skip {
                    continue;
                }
                if let Some(&next) = self.words.get(word) {
                    if usize::from(next & 0x1FFF) == index {
                        word += 1;
                        if next & 0x2000 != 0 {
                            crossed = Some(index);
                            break;
                        }
                    }
                }
            }
            at = match crossed {
                Some(index) => {
                    forward ^= net.connections[index].flags >> 23 & 1 != 0;
                    roads.destination(index)
                }
                None => roads.adjacent(here, forward),
            };
        }
        out
    }
}

impl Path {
    /// `0x41AF90`, the guidance's replay: the point of the route where the
    /// car is ([`locate`]) and the way it is travelled there, which the
    /// tracker's second collection starts from (`0x42A360`'s `+0x3E8`,
    /// `+0x3EC`); none past the target's point or off the route.
    pub fn replay(&self, net: &Network, target: [f32; 3], car: [f32; 2]) -> Option<(Ref, bool)> {
        let walk = self.walk(net, target);
        let refs: Vec<Ref> = walk.iter().map(|&(at, _)| at).collect();
        locate(net, &refs, target, car).map(|found| walk[found])
    }

    /// `0x418960` (`virtual64`, a collection of mode 1's answer at a
    /// connection): type 2 taken, types 5, 7 and 10 not; else the route's
    /// word naming the connection, wherever it stands, taken when its bit 13
    /// is set; none, not taken.
    pub fn takes(&self, connection: u32, flags: u32) -> bool {
        match flags & 15 {
            2 => true,
            5 | 7 | 10 => false,
            _ => self
                .words
                .iter()
                .find(|&&word| u32::from(word & 0x1FFF) == connection & 0xFFFF)
                .is_some_and(|&word| word & 0x2000 != 0),
        }
    }
}

/// The car's place on a trail (`0x41AF90`): the first point whose footprint
/// holds it within 5 m, unless the target's comes first; then the guidance
/// asks for a new route (`0x42A360`, `0x4188C0`).
pub fn locate(net: &Network, trail: &[Ref], target: [f32; 3], car: [f32; 2]) -> Option<usize> {
    let roads = Roads {
        net,
        selector: HUMAN,
    };
    for (index, &at) in trail.iter().enumerate() {
        let (point, back) = (roads.point(at), roads.back(at));
        let (across, along) = outside(point, back, [target[0], target[1]]);
        if across < 0.0 && along < 0.0 {
            return None;
        }
        let (across, along) = outside(point, back, car);
        if across < ON_ROUTE && along < ON_ROUTE {
            return Some(index);
        }
    }
    None
}

/// Arrival (`0x42A360`): within 30 m across the ground and 4 m in height.
pub fn arrived(car: [f32; 3], target: [f32; 3]) -> bool {
    (car[0] - target[0]).hypot(car[1] - target[1]) < ARRIVAL
        && (car[2] - target[2]).abs() < ARRIVAL_HEIGHT
}

/// The arrow's look ahead at a speed in metres a second (`0x40A2A0`).
pub fn look_ahead(speed: f32) -> f32 {
    (speed.abs() * LOOK_GAIN).max(LOOK_LEAST)
}

/// The point `look` metres on from the car along the trail's points, its
/// end the target (ours: the chords between the road's points, the car
/// projected onto the one leaving the point it was found at).
pub fn ahead(
    net: &Network,
    trail: &[Ref],
    found: usize,
    target: [f32; 3],
    car: [f32; 2],
    look: f32,
) -> [f32; 3] {
    let roads = Roads {
        net,
        selector: HUMAN,
    };
    let mut line: Vec<[f32; 3]> = trail[found.min(trail.len())..]
        .iter()
        .map(|&at| roads.point(at).position)
        .collect();
    line.push(target);
    let mut left = look;
    if line.len() >= 2 {
        let (a, b) = (line[0], line[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = dx.hypot(dy);
        if length > 1e-3 {
            left += ((car[0] - a[0]) * dx + (car[1] - a[1]) * dy) / length;
        }
    }
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        if left <= length && length > 1e-3 {
            let t = left.max(0.0) / length;
            return [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ];
        }
        left -= length;
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTES: &str = "../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin";

    fn network() -> Option<Network> {
        Network::parse(&std::fs::read(ROUTES).ok()?).ok()
    }

    /// The research's 54 searches (`o5_gps_solver.json`, derived from the
    /// instructions on the original roads): start, axis, target, selector;
    /// status, seeds, pops, rejected, reopened; and what was found: the
    /// first and last points by route id, the first's direction, the cost
    /// and the words.
    #[allow(clippy::type_complexity)]
    const SEARCHES: [(
        [f64; 3],
        [f64; 2],
        [f64; 3],
        u8,
        u8,
        usize,
        usize,
        usize,
        usize,
        Option<((u16, usize), (u16, usize), u8, f64, usize)>,
    ); 54] = [
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 263.0],
            0,
            2,
            4,
            1,
            0,
            0,
            Some(((150, 0), (150, 0), 0, 0.0, 0)),
        ),
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 266.8999938964844],
            0,
            2,
            4,
            1,
            0,
            0,
            Some(((150, 0), (150, 0), 0, 0.0, 0)),
        ),
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 267.1000061035156],
            0,
            2,
            4,
            1,
            0,
            0,
            Some(((150, 0), (150, 0), 0, 0.0, 0)),
        ),
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 263.0],
            1,
            2,
            2,
            1,
            0,
            0,
            Some(((101, 30), (101, 31), 1, 10.48828125, 0)),
        ),
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 266.8999938964844],
            1,
            2,
            2,
            1,
            0,
            0,
            Some(((101, 30), (101, 31), 1, 10.48828125, 0)),
        ),
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 267.1000061035156],
            1,
            2,
            2,
            1,
            0,
            0,
            Some(((101, 30), (101, 32), 1, 20.16796875, 0)),
        ),
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 263.0],
            2,
            2,
            4,
            1,
            0,
            0,
            Some(((150, 0), (150, 0), 0, 0.0, 0)),
        ),
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 266.8999938964844],
            2,
            2,
            4,
            1,
            0,
            0,
            Some(((150, 0), (150, 0), 0, 0.0, 0)),
        ),
        (
            [-3006.04638671875, 2354.8017578125, 263.0],
            [0.43156224209815264, 0.9020661022514105],
            [-3006.04638671875, 2354.8017578125, 267.1000061035156],
            2,
            2,
            4,
            1,
            0,
            0,
            Some(((150, 0), (150, 0), 0, 0.0, 0)),
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 33.5],
            0,
            2,
            2,
            12,
            2,
            0,
            Some(((111, 40), (263, 2), 1, 1642.2479248046875, 8)),
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 37.400001525878906],
            0,
            2,
            2,
            12,
            2,
            0,
            Some(((111, 40), (263, 2), 1, 1642.2479248046875, 8)),
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 37.599998474121094],
            0,
            3,
            2,
            1120,
            1319,
            0,
            None,
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 33.5],
            1,
            3,
            2,
            201,
            197,
            0,
            None,
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 37.400001525878906],
            1,
            3,
            2,
            201,
            197,
            0,
            None,
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 37.599998474121094],
            1,
            3,
            2,
            201,
            197,
            0,
            None,
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 33.5],
            2,
            2,
            2,
            12,
            2,
            0,
            Some(((111, 40), (263, 2), 1, 1642.2479248046875, 8)),
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 37.400001525878906],
            2,
            2,
            2,
            12,
            2,
            0,
            Some(((111, 40), (263, 2), 1, 1642.2479248046875, 8)),
        ),
        (
            [-1091.9051513671875, 1433.4566650390625, 110.125],
            [-0.23056733887642622, -0.9730216367170215],
            [-948.8612060546875, 699.3497924804688, 37.599998474121094],
            2,
            3,
            2,
            1120,
            1319,
            0,
            None,
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 20.375],
            0,
            2,
            4,
            22,
            9,
            0,
            Some(((263, 2), (696, 8), 1, 1007.0213012695312, 8)),
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 24.274999618530273],
            0,
            2,
            4,
            22,
            9,
            0,
            Some(((263, 2), (696, 8), 1, 1007.0213012695312, 8)),
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 24.475000381469727],
            0,
            2,
            4,
            28,
            11,
            0,
            Some(((263, 2), (696, 9), 1, 1046.212646484375, 8)),
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 20.375],
            1,
            4,
            0,
            0,
            0,
            0,
            None,
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 24.274999618530273],
            1,
            4,
            0,
            0,
            0,
            0,
            None,
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 24.475000381469727],
            1,
            4,
            0,
            0,
            0,
            0,
            None,
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 20.375],
            2,
            2,
            4,
            22,
            9,
            0,
            Some(((263, 2), (696, 8), 1, 1007.0213012695312, 8)),
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 24.274999618530273],
            2,
            2,
            4,
            22,
            9,
            0,
            Some(((263, 2), (696, 8), 1, 1007.0213012695312, 8)),
        ),
        (
            [-948.8612060546875, 699.3497924804688, 33.5],
            [0.9833674114197493, -0.1815240941941738],
            [-290.86383056640625, 361.8000793457031, 24.475000381469727],
            2,
            2,
            4,
            28,
            11,
            0,
            Some(((263, 2), (696, 9), 1, 1046.212646484375, 8)),
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 31.375],
            0,
            2,
            4,
            15,
            1,
            3,
            Some(((487, 3), (1012, 8), 1, 748.0651245117188, 11)),
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 35.275001525878906],
            0,
            2,
            4,
            15,
            1,
            3,
            Some(((487, 3), (1012, 8), 1, 748.0651245117188, 11)),
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 35.474998474121094],
            0,
            3,
            4,
            1124,
            1323,
            3,
            None,
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 31.375],
            1,
            2,
            4,
            5,
            0,
            0,
            Some(((487, 3), (1012, 8), 1, 748.1621704101562, 4)),
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 35.275001525878906],
            1,
            2,
            4,
            5,
            0,
            0,
            Some(((487, 3), (1012, 8), 1, 748.1621704101562, 4)),
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 35.474998474121094],
            1,
            3,
            4,
            210,
            208,
            0,
            None,
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 31.375],
            2,
            2,
            4,
            15,
            1,
            3,
            Some(((487, 3), (1012, 8), 1, 748.0651245117188, 11)),
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 35.275001525878906],
            2,
            2,
            4,
            15,
            1,
            3,
            Some(((487, 3), (1012, 8), 1, 748.0651245117188, 11)),
        ),
        (
            [171.48486328125, -899.305908203125, 16.75],
            [0.3398846397176385, -0.9404583871364594],
            [382.34716796875, -1612.2626953125, 35.474998474121094],
            2,
            3,
            4,
            1124,
            1323,
            3,
            None,
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 13.75],
            0,
            2,
            10,
            76,
            69,
            0,
            Some(((568, 4), (1016, 31), 0, 2071.51708984375, 14)),
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 17.649999618530273],
            0,
            2,
            10,
            76,
            69,
            0,
            Some(((568, 4), (1016, 31), 0, 2071.51708984375, 14)),
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 17.850000381469727],
            0,
            3,
            10,
            1123,
            1321,
            0,
            None,
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 13.75],
            1,
            3,
            6,
            203,
            199,
            0,
            None,
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 17.649999618530273],
            1,
            3,
            6,
            203,
            199,
            0,
            None,
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 17.850000381469727],
            1,
            3,
            6,
            203,
            199,
            0,
            None,
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 13.75],
            2,
            2,
            10,
            76,
            69,
            0,
            Some(((568, 4), (1016, 31), 0, 2071.51708984375, 14)),
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 17.649999618530273],
            2,
            2,
            10,
            76,
            69,
            0,
            Some(((568, 4), (1016, 31), 0, 2071.51708984375, 14)),
        ),
        (
            [-567.220947265625, -843.8372192382812, 30.0],
            [-0.2118289740756154, 0.9772942280396819],
            [285.9698791503906, -1889.45068359375, 17.850000381469727],
            2,
            3,
            10,
            1123,
            1321,
            0,
            None,
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 207.5],
            0,
            2,
            14,
            1062,
            1245,
            2,
            Some(((1004, 2), (133, 4), 0, 5953.0908203125, 36)),
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 211.39999389648438],
            0,
            2,
            14,
            1062,
            1245,
            2,
            Some(((1004, 2), (133, 4), 0, 5953.0908203125, 36)),
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 211.60000610351562],
            0,
            2,
            14,
            1062,
            1245,
            2,
            Some(((1004, 2), (133, 4), 0, 5953.0908203125, 36)),
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 207.5],
            1,
            2,
            6,
            141,
            120,
            0,
            Some(((1004, 2), (133, 4), 0, 7864.998046875, 8)),
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 211.39999389648438],
            1,
            2,
            6,
            141,
            120,
            0,
            Some(((1004, 2), (133, 4), 0, 7864.998046875, 8)),
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 211.60000610351562],
            1,
            2,
            6,
            141,
            120,
            0,
            Some(((1004, 2), (133, 4), 0, 7864.998046875, 8)),
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 207.5],
            2,
            2,
            14,
            1062,
            1245,
            2,
            Some(((1004, 2), (133, 4), 0, 5953.0908203125, 36)),
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 211.39999389648438],
            2,
            2,
            14,
            1062,
            1245,
            2,
            Some(((1004, 2), (133, 4), 0, 5953.0908203125, 36)),
        ),
        (
            [262.3658447265625, -1169.2843017578125, 30.625],
            [-0.5685903495177627, -0.8225959036499262],
            [-1225.5889892578125, 2005.102783203125, 211.60000610351562],
            2,
            2,
            14,
            1062,
            1245,
            2,
            Some(((1004, 2), (133, 4), 0, 5953.0908203125, 36)),
        ),
    ];

    #[test]
    fn the_scale_is_the_originals() {
        assert_eq!(SCALE, 0.000030518509447574615);
        assert_eq!(STRIDE, 0.019999999552965164);
    }

    #[test]
    fn the_policies_are_the_originals() {
        // Selector 2 crosses kinds 2 and 8 without a choice; 7, 5 and 10 are
        // passed; selector 0 passes 8 too; selector 1 reads the next nibble.
        assert!(policy(2, 2).automatic && policy(8, 2).automatic);
        assert!(!policy(8, 1).automatic && policy(0x80, 0).skip == false);
        assert!(policy(8, 0).skip && !policy(8, 2).skip);
        assert!(policy(0x20, 1).automatic && policy(0x70, 1).skip);
        assert!(policy(5, 2).skip && policy(10, 0).skip && !policy(4, 2).skip);
        assert!(point_allowed(1 << 27, 2) && !point_allowed(1 << 25, 2));
        assert!(point_allowed(1 << 11, 0) && point_allowed(1 << 25, 1));
    }

    /// Each search pops, rejects and reopens what the research's does, and
    /// finds the same route at the same cost.
    #[test]
    fn the_searches_are_the_researchs() {
        let Some(net) = network() else {
            return;
        };
        let id = |at: Ref| (net.routes[at.route].id, at.point);
        let mut found = 0;
        for (
            row,
            &(start, axis, target, selector, status, seeds, pops, rejected, reopened, result),
        ) in SEARCHES.iter().enumerate()
        {
            let f = |v: f64| v as f32;
            let (start, target) = (start.map(f), target.map(f));
            let mut search = Search::new(&net, start, axis.map(f), target, selector);
            let outcome = search.run(&net, || false).cloned().expect("ran to its end");
            assert_eq!(outcome.status(), status, "search {row}");
            assert_eq!(
                (
                    search.seeded,
                    search.popped,
                    search.rejected,
                    search.reopened
                ),
                (seeds, pops, rejected, reopened),
                "search {row}"
            );
            match (outcome, result) {
                (Outcome::Found(path), Some((first, end, forward, cost, words))) => {
                    assert_eq!(id(path.first), first, "search {row}");
                    assert_eq!(id(path.end), end, "search {row}");
                    assert_eq!(u8::from(path.forward), forward, "search {row}");
                    assert_eq!(path.cost, cost as f32, "search {row}");
                    assert_eq!(path.words.len(), words, "search {row}");
                    // The replay ends where the target lies in the footprint
                    // across the ground, the height left out (`0x41AF90`).
                    let trail = path.trail(&net, target);
                    let roads = Roads {
                        net: &net,
                        selector: HUMAN,
                    };
                    let last = *trail.last().expect("a trail");
                    let (across, along) =
                        outside(roads.point(last), roads.back(last), [target[0], target[1]]);
                    assert!(across < 0.0 && along < 0.0, "search {row}");
                    found += 1;
                }
                (Outcome::Failed { .. }, None) => {}
                (outcome, result) => panic!("search {row}: {outcome:?} against {result:?}"),
            }
        }
        assert_eq!(found, 38);
        // The words themselves, on four of them.
        for (row, words) in [
            (
                9,
                &[0x203E, 0x56, 0x22A, 0x2224, 0x84, 0xA19, 0x20A6, 0x11C][..],
            ),
            (30, &[0x3F2, 0x3E2, 0xBF7, 0xBF9][..]),
            (
                36,
                &[
                    0x27DF, 0x2410, 0x23E5, 0x703, 0x1C0, 0xBF5, 0x2BF7, 0x9B5, 0xAF8, 0xAFA,
                    0x2AD5, 0x2ACA, 0x2AC5, 0xABD,
                ][..],
            ),
            (
                27,
                &[
                    0x23DC, 0x3FC, 0x3FE, 0x3EC, 0x3EE, 0x1C0, 0xBF5, 0xBF7, 0xBF9, 0xBFB, 0xBFF,
                ][..],
            ),
        ] {
            let (start, axis, target, selector, ..) = SEARCHES[row];
            let f = |v: f64| v as f32;
            let mut search = Search::new(&net, start.map(f), axis.map(f), target.map(f), selector);
            let Some(Outcome::Found(path)) = search.run(&net, || false).cloned() else {
                panic!("search {row} found nothing");
            };
            assert_eq!(path.words, words, "search {row}");
        }
    }

    /// A search yields when told and ends the same.
    #[test]
    fn a_search_yields_and_resumes() {
        let Some(net) = network() else {
            return;
        };
        let (start, axis, target, selector, ..) = SEARCHES[36];
        let f = |v: f64| v as f32;
        let mut search = Search::new(&net, start.map(f), axis.map(f), target.map(f), selector);
        let mut calls = 0;
        loop {
            let mut budget = 3;
            calls += 1;
            if search
                .run(&net, || {
                    budget -= 1;
                    budget == 0
                })
                .is_some()
            {
                break;
            }
        }
        assert!(calls > 10);
        assert_eq!(search.popped, 76);
        assert_eq!(search.run(&net, || true).map(Outcome::status), Some(2));
    }

    /// The guidance: the car found on its route, the way ahead along it,
    /// lost off it, and arrival.
    #[test]
    fn the_guidance_follows_the_route() {
        let Some(net) = network() else {
            return;
        };
        let (start, axis, target, selector, ..) = SEARCHES[36];
        let f = |v: f64| v as f32;
        let (start, target) = (start.map(f), target.map(f));
        let mut search = Search::new(&net, start, axis.map(f), target, selector);
        let Some(Outcome::Found(path)) = search.run(&net, || false).cloned() else {
            panic!("found nothing");
        };
        let trail = path.trail(&net, target);
        assert!(trail.len() > 20);
        let found = locate(&net, &trail, target, [start[0], start[1]]).expect("on the route");
        assert!(found < 3);
        // The way ahead is on the route, about the look ahead off.
        let point = ahead(&net, &trail, found, target, [start[0], start[1]], 100.0);
        let off = (point[0] - start[0]).hypot(point[1] - start[1]);
        assert!((50.0..=150.0).contains(&off), "{off}");
        // Half way along, the car is found further on.
        let middle = net.points
            [net.routes[trail[trail.len() / 2].route].first + trail[trail.len() / 2].point]
            .position;
        let later = locate(&net, &trail, target, [middle[0], middle[1]]).expect("on the route");
        assert!(later > found);
        // A kilometre off the road it is lost.
        assert_eq!(
            locate(&net, &trail, target, [start[0] + 1000.0, start[1] + 1000.0]),
            None
        );
        assert!(arrived(
            [target[0] + 20.0, target[1], target[2] + 3.0],
            target
        ));
        assert!(!arrived([target[0] + 30.0, target[1], target[2]], target));
        assert!(!arrived([target[0], target[1], target[2] + 4.0], target));
        assert_eq!(look_ahead(10.0), 100.0);
        assert_eq!(look_ahead(80.0), 120.0);
    }

    /// Run 0364's two failures on the way to the special event (82.5 s,
    /// 84.5 s): the car off every road's footprint, even widened by 5 m,
    /// so the original's seed (`0x422B90`) finds no start either, status 4,
    /// "Unable to contact satellite", and asks again as the car moves
    /// (`0x42A360`, `0x4188C0`); the same search found its way from the
    /// places either side of them. No point of any road takes the car,
    /// whatever the stride.
    #[test]
    fn run_0364s_failures_are_no_road_at_the_car() {
        let Some(net) = network() else { return };
        let target = [-933.0f32, -321.0, 21.0];
        let cases: [([f32; 3], f32, usize); 5] = [
            ([-231.149, 303.277, -0.204], -155.99, 2),
            ([-230.615, 303.741, -0.164], 167.88, 0),
            ([-231.031, 304.830, -0.100], 138.52, 2),
            ([-231.189, 305.562, -0.005], 122.11, 0),
            ([-231.325, 305.904, 0.000], 119.18, 2),
        ];
        let roads = Roads {
            net: &net,
            selector: HUMAN,
        };
        for (start, heading, seeds) in cases {
            let axis = [heading.to_radians().cos(), heading.to_radians().sin()];
            let search = Search::new(&net, start, axis, target, HUMAN);
            assert_eq!(search.seeded, seeds, "{start:?}");
            let any = net.routes.iter().enumerate().any(|(route, r)| {
                r.kind == 0
                    && (0..r.count).any(|point| {
                        let at = Ref { route, point };
                        let p = roads.point(at);
                        Roads::seed(p, start, axis).is_some() && point_allowed(p.flags, HUMAN)
                    })
            });
            assert_eq!(any, seeds > 0, "{start:?}");
            if seeds == 0 {
                let mut search = search;
                assert_eq!(search.run(&net, || false).map(Outcome::status), Some(4));
            }
        }
    }
}
