//! The original's reset to the road (item 56, research note N38 build order 1
//! to 6 and 11: `tools/research-next/n38_admission_spec.json`,
//! `n38_reset_spec.json`, `n38_selector_spec.json`, `n38_placement_spec.json`,
//! `n38_history_spec.json`, `n38_data_spec.json`, `n38_lateral_spec.json`).
//! The ghosting that follows a reset is `reset_ghost`'s (steps 7 to 10).
//!
//! **Admission** (`0x5F3F00`, the button's `0x60345E`): the player's mode
//! not one `0x8020E8` blocks (3 to 7) unless it is the Jump Camera's 6 or 7;
//! the speed (`+0x430`) times `0x78426C` (2.237, miles an hour) at most 60;
//! not a race's first 3 s at its phase 4, an outrun (type 7) excepted; and
//! no reset ghost running. The button wants no modal dialog, its press, and
//! no human car whose controller holds its byte `+0x2B4`.
//!
//! **Where** (`0x6009A0`): a kind-4 trigger zone holding the car puts it at
//! the zone's centre facing its direction at 8 m/s. Otherwise the player's
//! current route node: its point a metre up is tested against the walls, a
//! line to the car and a 1.5 m sphere (`0x5E7ED0`, `0x5E8110`), and either
//! blocked asks the selector (`0x40F180`, flags `0x1020`) for the nearest
//! route node, each route's nearest under the best so far (`0x5E2E40`, its
//! own stride), the geometry tested only under a metric of 90, the first of
//! a tie kept; no replacement keeps the current node. The point taken lies
//! under 150 m from the car or the oldest of four stored poses is used at a
//! standstill. A node's place is `0x5DD360` along 0 and across the lateral
//! (0 in free roam), its height the node's own, its heading `0x43E6D0` of
//! the node's tangent, or the previous node's negated when the direction is
//! backwards; the speed kept is the forward speed along that direction,
//! never negative, at most 8 m/s.
//!
//! **The four poses** (`0x602ADE`): every 32nd tick, or while none is
//! stored, the car more than 16 m (strictly, x and y) from the last pose
//! over ground (`0x5E7E80`, any ground under its x and y) is stored with its
//! heading; the first store fills all four. A reset reads the oldest,
//! `(count + 1) % 4`.
//!
//! **The node** ([`Held::Tracker`], item 160, N87 c) is the player's
//! controller's (`[car+0x2C]+0xC`, its way `+0x10`: `player_tracker`'s). The
//! speed kept is read before any replacement (`0x600A26`..`0x600AC0`): along
//! the race route's way at the car (`+0x900`) on an active race route
//! (`0x88F2BE`), else the node's travel by its way (`0x401B20`), else the
//! heading (`+0x90`). The direction is the way (`0x600AEC`), on a race route
//! the route's own (`0x40F690`, `+0x70` bit 1); a replacement's is its
//! tangent's dot with the heading (`0x600CA5`), on a race route its route's
//! (`0x5D8990`). No node, the oldest pose. The placement then hands the node
//! to the controller (`0x5FBFFC`, `virtual18`), the caller's to do.
//!
//! Ours, where the port has no counterpart: the "rotated body probe" is the
//! car's body position; with [`Held::Search`] (no tracker made, and a
//! drag, whose controller is kind 2 and not the tracker) the player's current node is the human's search (`0x413590`'s
//! mask, nodes flagged `0x8000000`) over every free-roam route and its
//! forward byte the tangent's dot with the car's heading, as the
//! replacement's rule; the line and sphere tests are against the port's
//! collision triangles ([`segment_crosses`], [`within`]); a zone's height,
//! which the original leaves at 0 for the ground alignment to find, is the
//! zone's `+0x14`. The walls are the ones the player's car meets
//! ([`GridWalls`], Developer > Handling model > Drawn walls): the original's
//! polygons alone by default.

use crate::ai_collection::Network;
use crate::ai_planner::{heading16, Node};
use crate::ai_route::{nearest_node, node_position};
use crate::reset_ghost::Timer;
use crate::shops::Zone;

/// `0x78426C`: metres a second to miles an hour.
pub const MPH: f32 = f32::from_bits(0x400F_2B02);
/// The admission's speed, miles an hour.
pub const SPEED_LIMIT: f32 = 60.0;
/// A race's opening seconds with no reset.
pub const START_SECONDS: f64 = 3.0;
/// The race phase that runs the clock (`+0x00`).
pub const RACING: i32 = 4;
/// The outrun's race type (`0x89E7B0`), which a reset may open.
pub const OUTRUN: u8 = 7;
/// `0x8020E8`: the player modes that refuse a reset.
pub const MODE_BLOCKED: [bool; 8] = [false, false, false, true, true, true, true, true];
/// The Jump Camera's modes, which a reset cancels (`0x5FFE70(1)`).
pub const JUMP_MODES: [u8; 2] = [6, 7];
/// The kept speed's cap.
pub const SPEED_CAP: f32 = 8.0;
/// A reset zone's speed.
pub const ZONE_SPEED: f32 = 8.0;
/// The reset zones' kind.
pub const RESET_ZONE: u32 = 4;
/// The farthest a node's point may lie from the car.
pub const NODE_REACH: f64 = 150.0;
/// The selector's metric under which the geometry is tested.
pub const GEOMETRY_METRIC: f32 = 90.0;
/// `0x5E8110`'s radius at a node.
pub const SPHERE_RADIUS: f32 = 1.5;
/// `0x783498`: the selector's first best.
pub const SEARCH_BEST: f32 = 999_999.0;
/// The history's sampling period, ticks.
pub const SAMPLE_TICKS: u32 = 32;
/// The history's spacing, metres in x and y.
pub const SAMPLE_SPACING: f64 = 16.0;
/// `0x5D8B00`'s allowance along the race.
pub const PROGRESS_SLACK: f32 = 50.0;
/// `0x88EA70`, `0x89CF08`: a tangent word's scale, `F32(1 / 32767)`.
pub fn tangent_scale() -> f32 {
    (1.0f64 / 32767.0) as f32
}

/// What the admission reads of a race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceClock {
    /// `+0x00`.
    pub phase: i32,
    /// `+0x14`: the race's ticks.
    pub ticks: u32,
    /// `0x89E7B0`.
    pub race_type: u8,
}

/// `0x5F3F00`'s inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Admission {
    /// The player's mode (`+0x58`).
    pub mode: u8,
    /// `+0x430`, m/s.
    pub speed: f32,
    pub race: Option<RaceClock>,
    pub timer: Timer,
    pub now: u32,
}

/// `0x5F3F00`.
pub fn admitted(a: &Admission) -> bool {
    let blocked = MODE_BLOCKED
        .get(usize::from(a.mode))
        .copied()
        .unwrap_or(true);
    let mode = !blocked || JUMP_MODES.contains(&a.mode);
    let speed = f64::from(a.speed) * f64::from(MPH) <= f64::from(SPEED_LIMIT);
    let starting = a.race.is_some_and(|race| {
        race.phase == RACING
            && f64::from(race.ticks as i32) * f64::from(crate::reset_ghost::SCALE) < START_SECONDS
            && race.race_type != OUTRUN
    });
    mode && speed && !starting && !a.timer.running(a.now)
}

/// `0x60345E`: the button's own gate before the admission.
pub fn button(modal: bool, pressed: bool, held_controller: bool, admitted: bool) -> bool {
    !modal && pressed && !held_controller && admitted
}

/// A reset asked while the car is in the dyno (race kind 8, `0x89E7B0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynoAsk {
    /// The button's press or hold.
    Button,
    /// The car's own (`no_ground`, the rule resets `0x6012B0` spends).
    Rule,
    /// The runtime's recoveries: the depth limit, a fall's timeout, a car
    /// overturned or an invalid pose (ours).
    Lost,
}

/// What a reset in the dyno becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InDyno {
    /// Not taken: the car stays where the dyno holds it.
    Refused,
    /// The car back where the dyno put it, on the rollers.
    Rollers,
}

/// The dyno takes no reset. Race kind 8 never hands the car to its
/// driver: its race update runs the rollers' controller in the race's place
/// (`0x6016A0` calls `0x56E6E0`, not `0x5F7C30`), its scene ends with the
/// tuning pages over the car (`0x603EB0` case 3) and its run with the Chart,
/// so the button (`0x60345E`) is never reached, and the car, pinned by the
/// lock (`0x599200`) or standing on the rollers, never leaves the ground
/// for a rule reset. Run 0337 took a reset in the dyno to the tracker's
/// node 107 m off and 4 m up, the lock let it fall through the room's
/// floor and every later run was on the test track. The runtime's own
/// recoveries (ours) put a lost car back on the rollers, where the dyno
/// started it, never on a road outside the room.
pub fn in_dyno(asked: DynoAsk) -> InDyno {
    match asked {
        DynoAsk::Button | DynoAsk::Rule => InDyno::Refused,
        DynoAsk::Lost => InDyno::Rollers,
    }
}

/// `0x600A03..0x600AC0`: the speed a reset keeps, the forward speed
/// (`+0x42C`) along the chosen direction, each product stored as an f32.
pub fn kept_speed(forward_speed: f32, along: f32) -> f32 {
    let speed = forward_speed.max(0.0) * along.max(0.0);
    speed.min(SPEED_CAP)
}

/// `0x5D8B00`: a node's metric in a race with progress, the distance or
/// how far off along the race past 50 m, the larger. `length` wraps a
/// circuit.
pub fn progress_metric(distance: f32, node_along: f32, car_along: f32, length: Option<f32>) -> f32 {
    let mut delta = node_along - car_along;
    if let Some(length) = length {
        let half = length * 0.5;
        if delta < -half {
            delta += length;
        } else if delta > half {
            delta -= length;
        }
    }
    distance.max(delta.abs() - PROGRESS_SLACK)
}

/// A route node by its route and index.
pub type NodeRef = (i32, usize);

fn node(network: &Network, at: NodeRef) -> Option<&Node> {
    network.get(&at.0)?.nodes.get(at.1)
}

/// A node's tangent, `F32` per component.
fn tangent(n: &Node) -> [f32; 2] {
    let scale = tangent_scale();
    [
        f32::from(n.direction[0]) * scale,
        f32::from(n.direction[1]) * scale,
    ]
}

/// `0x401AA0`: the previous node's tangent negated, the node's own at a
/// route's first.
fn reverse_tangent(network: &Network, at: NodeRef) -> Option<[f32; 2]> {
    let nodes = &network.get(&at.0)?.nodes;
    let source =
        at.1.checked_sub(1)
            .and_then(|k| nodes.get(k))
            .or(nodes.get(at.1))?;
    let t = tangent(source);
    Some([-t[0], -t[1]])
}

fn distance3(a: [f32; 3], b: [f32; 3]) -> f64 {
    let d = |k: usize| f64::from(a[k]) - f64::from(b[k]);
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// The world's obstruction tests (`0x5E7ED0`, `0x5E8110`).
pub trait Walls {
    fn line_blocked(&self, from: [f32; 3], to: [f32; 3]) -> bool;
    fn sphere_blocked(&self, at: [f32; 3], radius: f32) -> bool;
}

/// `0x40F180` with flags `0x1020`: the nearest route node to `car` whose
/// point, where its metric is under 90, has a clear line to the car and no
/// wall within 1.5 m. Routes in their order, each its nearest node under the
/// best so far; strictly better replaces, a tie keeps the first.
pub fn replacement(network: &Network, car: [f32; 3], walls: &dyn Walls) -> Option<NodeRef> {
    let mut best = SEARCH_BEST;
    let mut chosen = None;
    for (&id, segment) in network.iter() {
        let Some(k) = nearest_node(segment, car, best, 0) else {
            continue;
        };
        let point = node_position(&segment.nodes[k]);
        let metric = distance3(point, car) as f32;
        if !(metric < best) {
            continue;
        }
        if metric < GEOMETRY_METRIC
            && (walls.line_blocked(point, car) || walls.sphere_blocked(point, SPHERE_RADIUS))
        {
            continue;
        }
        best = metric;
        chosen = Some((id, k));
    }
    chosen
}

/// The player's current node: the human's search over every route, nodes
/// flagged `0x8000000` (ours, [`Held::Search`]: the tracker not read).
pub fn current_node(network: &Network, car: [f32; 3]) -> Option<NodeRef> {
    let mut best = SEARCH_BEST;
    let mut chosen = None;
    for (&id, segment) in network.iter() {
        let Some(k) = nearest_node(segment, car, best, crate::ai_route::NODE_FLAG_8000000) else {
            continue;
        };
        let d = distance3(node_position(&segment.nodes[k]), car) as f32;
        if d < best {
            best = d;
            chosen = Some((id, k));
        }
    }
    chosen
}

/// `0x5DD360`: a point `along` the node's tangent and `lateral` across it,
/// the bank and grade lifting it.
pub fn road_point(n: &Node, along: f32, lateral: f32) -> [f32; 3] {
    let scale = tangent_scale();
    let base = [n.xy[0], n.xy[1], f32::from(n.height) / 8.0];
    let t = [
        f32::from(n.direction[0]) * scale,
        f32::from(n.direction[1]) * scale,
        f32::from(n.slopes[1]) / 128.0,
    ];
    let right = [t[1], -t[0], f32::from(n.slopes[0]) / 128.0];
    let mut out = [0.0f32; 3];
    for k in 0..3 {
        let across = base[k] + right[k] * lateral;
        out[k] = across + t[k] * along;
    }
    out
}

/// The four stored poses (`+0xBC` count, `+0xC0` poses, `+0x100` headings).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct History {
    pub count: u32,
    pub poses: [[f32; 4]; 4],
    pub headings: [u16; 4],
}

impl History {
    /// `0x602ADE..0x602BC9`, once a tick: `ground` is `0x5E7E80`, ground
    /// under the car's x and y. The slots written, in order.
    pub fn sample(
        &mut self,
        tick: u32,
        position: [f32; 3],
        heading: u16,
        ground: impl FnOnce() -> bool,
    ) -> Vec<usize> {
        if tick % SAMPLE_TICKS != 0 && self.count != 0 {
            return Vec::new();
        }
        let last = self.poses[(self.count % 4) as usize];
        let dx = f64::from(position[0]) - f64::from(last[0]);
        let dy = f64::from(position[1]) - f64::from(last[1]);
        if (dx * dx + dy * dy).sqrt() <= SAMPLE_SPACING || !ground() {
            return Vec::new();
        }
        let times = if self.count == 0 { 4 } else { 1 };
        let mut written = Vec::with_capacity(times);
        for _ in 0..times {
            self.count = self.count.wrapping_add(1);
            let slot = (self.count % 4) as usize;
            self.poses[slot] = [position[0], position[1], position[2], 0.0];
            self.headings[slot] = heading;
            written.push(slot);
        }
        written
    }

    /// `0x600DC4..0x600DF1`: the oldest pose's slot.
    pub fn oldest(&self) -> usize {
        (self.count.wrapping_add(1) % 4) as usize
    }
}

/// Where the reset came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Zone,
    /// The current node, or its replacement.
    Node {
        at: NodeRef,
        replaced: bool,
    },
    Pose(usize),
}

/// A reset's placement, before the ground alignment (N26 b).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub position: [f32; 3],
    /// `0x43E6D0`'s word.
    pub heading: u16,
    pub speed: f32,
    pub source: Source,
}

/// The car as the reset reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// `+0x60`, the body.
    pub position: [f32; 3],
    /// `+0x90`, `+0x94`: the heading's unit vector.
    pub forward: [f32; 2],
    /// `+0x42C`.
    pub forward_speed: f32,
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(v: [f32; 2]) -> [f32; 2] {
    let length = v[0].hypot(v[1]);
    if length > 0.0 {
        [v[0] / length, v[1] / length]
    } else {
        v
    }
}

/// An active race route as the reset reads it (`0x88F2BE`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceReset {
    /// `+0x900`: the race route's way at the car (`race_route::Place`'s
    /// tangent).
    pub tangent: [f32; 2],
    /// `+0x8FC`: the car's race coordinate, the selector's race metric's.
    pub coord: f32,
    /// `0x88F2BC`, `0x88F2B0`: the route's length when it loops.
    pub looped: Option<f32>,
    /// `0x89E7A4`: the race runs backward.
    pub backward: bool,
}

/// Where the reset takes the player's node from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Held {
    /// The player's controller's node and way (`[car+0x2C]+0xC`, `+0x10`:
    /// `player_tracker`), none with no node; `race` on an active race route.
    Tracker {
        node: Option<(NodeRef, bool)>,
        race: Option<RaceReset>,
    },
    /// Ours (see the module's header): [`current_node`], the way by the
    /// tangent's dot with the heading.
    Search,
}

/// `0x40F750` (`0x40F690`, `0x5D8990`): a race route's way, along it unless
/// its route's flag `+0x70` bit 1.
fn route_forward(network: &Network, at: NodeRef) -> bool {
    network
        .get(&at.0)
        .is_none_or(|segment| (segment.flags >> 1) & 1 == 0)
}

/// `0x401B20`: the node's travel by its way, the previous node's tangent
/// negated backwards.
fn travel(network: &Network, at: NodeRef, n: &Node, forward: bool) -> [f32; 2] {
    if forward {
        tangent(n)
    } else {
        reverse_tangent(network, at).unwrap_or(tangent(n))
    }
}

/// `0x6009A0`'s placement, free roam's and a race's (lateral 0, no replay).
pub fn place(
    car: &Car,
    zones: &[Zone],
    network: Option<&Network>,
    history: &History,
    walls: &dyn Walls,
    held: Held,
) -> Placement {
    let xy = [car.position[0], car.position[1]];
    if let Some(zone) = zones
        .iter()
        .find(|zone| zone.kind == RESET_ZONE && zone.contains(xy))
    {
        return Placement {
            position: [zone.centre[0], zone.centre[1], zone.height],
            heading: heading16(zone.direction[0], zone.direction[1]),
            speed: ZONE_SPEED,
            source: Source::Zone,
        };
    }
    let pose = || {
        let slot = history.oldest();
        let p = history.poses[slot];
        Placement {
            position: [p[0], p[1], p[2]],
            heading: history.headings[slot],
            speed: 0.0,
            source: Source::Pose(slot),
        }
    };
    let Some(network) = network else {
        return pose();
    };
    let Held::Tracker { node: held, race } = held else {
        return place_searched(car, network, walls, pose);
    };
    let Some((held_at, held_forward)) = held else {
        return pose();
    };
    let Some(held_node) = node(network, held_at) else {
        return pose();
    };
    // The speed kept, along the race's way or the held node's travel
    // (`0x600A26`), before the walls are asked.
    let way = race.map_or_else(
        || travel(network, held_at, held_node, held_forward),
        |race| race.tangent,
    );
    let speed = kept_speed(car.forward_speed, dot(way, car.forward));
    let raised = {
        let p = node_position(held_node);
        [p[0], p[1], p[2] + 1.0]
    };
    let blocked =
        walls.line_blocked(raised, car.position) || walls.sphere_blocked(raised, SPHERE_RADIUS);
    // `0x40F180(0x1020)` with the car's race coordinate (`+0x8FC`): the race
    // metric on an active race route, else the distance.
    let replaced = blocked
        .then(|| {
            let order: Vec<i32> = network.keys().copied().collect();
            let (coord, race) = race.map_or((0.0, crate::player_tracker::Race::default()), |r| {
                (
                    r.coord,
                    crate::player_tracker::Race {
                        route: true,
                        looped: r.looped,
                        backward: r.backward,
                    },
                )
            });
            crate::player_tracker::select(
                network,
                &order,
                car.position,
                coord,
                crate::player_tracker::SELECT_RACE | crate::player_tracker::SELECT_WALLS,
                &race,
                Some(walls),
            )
        })
        .flatten();
    let (at, point, forward, replaced) = match replaced {
        Some(at) => {
            let n = node(network, at).unwrap();
            let forward = if race.is_some() {
                route_forward(network, at)
            } else {
                // `0x600CA5`: its tangent's dot with the heading, 0 along.
                !(dot(tangent(n), car.forward) < 0.0)
            };
            (at, node_position(n), forward, true)
        }
        None => {
            let forward = if race.is_some() {
                route_forward(network, held_at)
            } else {
                held_forward
            };
            (held_at, raised, forward, false)
        }
    };
    if !(distance3(point, car.position) < NODE_REACH) {
        return pose();
    }
    let chosen = node(network, at).unwrap();
    let travel = travel(network, at, chosen, forward);
    let mut position = road_point(chosen, 0.0, 0.0);
    position[2] = f32::from(chosen.height) / 8.0;
    Placement {
        position,
        heading: heading16(travel[0], travel[1]),
        speed,
        source: Source::Node { at, replaced },
    }
}

/// [`place`] with [`Held::Search`]: the current node by [`current_node`],
/// its way and the kept speed's by the chosen node's tangent against the
/// heading (ours).
fn place_searched(
    car: &Car,
    network: &Network,
    walls: &dyn Walls,
    pose: impl Fn() -> Placement,
) -> Placement {
    let Some(current) = current_node(network, car.position) else {
        return pose();
    };
    let Some(current_node) = node(network, current) else {
        return pose();
    };
    let raised = {
        let p = node_position(current_node);
        [p[0], p[1], p[2] + 1.0]
    };
    let blocked =
        walls.line_blocked(raised, car.position) || walls.sphere_blocked(raised, SPHERE_RADIUS);
    let (at, point, replaced) = match blocked
        .then(|| replacement(network, car.position, walls))
        .flatten()
    {
        Some(at) => (at, node_position(node(network, at).unwrap()), true),
        None => (current, raised, false),
    };
    if !(distance3(point, car.position) < NODE_REACH) {
        return pose();
    }
    let chosen = node(network, at).unwrap();
    // The direction: the tangent's way when the car faces along it (the
    // forward byte, ours; the replacement's own rule), else backwards.
    let forward = dot(unit(tangent(chosen)), car.forward) >= 0.0;
    let travel = if forward {
        tangent(chosen)
    } else {
        reverse_tangent(network, at).unwrap_or(tangent(chosen))
    };
    let mut position = road_point(chosen, 0.0, 0.0);
    position[2] = f32::from(chosen.height) / 8.0;
    Placement {
        position,
        heading: heading16(travel[0], travel[1]),
        speed: kept_speed(car.forward_speed, dot(unit(travel), car.forward)),
        source: Source::Node { at, replaced },
    }
}

/// A heading word as the port's radians from +x.
pub fn radians(word: u16) -> f32 {
    f32::from(word) * std::f32::consts::TAU / 65536.0
}

/// The port's radians as a heading word (`+0x40C`).
pub fn word(radians: f32) -> u16 {
    let turns = radians / std::f32::consts::TAU;
    ((turns - turns.floor()) * 65536.0).round() as i64 as u16
}

/// Whether the segment from `a` to `b` crosses the triangle (ours, for
/// `0x5E7ED0`): Möller and Trumbore, both faces.
pub fn segment_crosses(a: [f32; 3], b: [f32; 3], t: &[[f32; 3]; 3]) -> bool {
    let sub = |p: [f32; 3], q: [f32; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let cross = |p: [f32; 3], q: [f32; 3]| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let dot3 = |p: [f32; 3], q: [f32; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let d = sub(b, a);
    let e1 = sub(t[1], t[0]);
    let e2 = sub(t[2], t[0]);
    let p = cross(d, e2);
    let det = dot3(e1, p);
    if det.abs() < 1e-9 {
        return false;
    }
    let inv = 1.0 / det;
    let s = sub(a, t[0]);
    let u = dot3(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, e1);
    let v = dot3(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let along = dot3(e2, q) * inv;
    (0.0..=1.0).contains(&along)
}

/// Whether the triangle comes within `radius` of `p` (ours, for
/// `0x5E8110`).
pub fn within(p: [f32; 3], t: &[[f32; 3]; 3], radius: f32) -> bool {
    let closest = closest_point(p, t);
    let d = [closest[0] - p[0], closest[1] - p[1], closest[2] - p[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= radius * radius
}

/// The reset's obstruction tests over the merged world (ours for
/// `0x5E7ED0` and `0x5E8110`): a face of the collision grid steeper than 60
/// degrees, crossed by the line ([`segment_crosses`]) or within the sphere
/// ([`within`]). The faces are the ones the player's car meets
/// (`drawn_walls`, Developer > Handling model > Drawn walls,
/// [`CollisionGrid::gather_walls`]): with the drawn walls dropped, the
/// default, only the original's polygons, all the original's tests know,
/// so a reset is never refused or moved by a wall the car drives through.
/// The runtime to v87 tested every wall whatever the setting.
pub struct GridWalls<'a, T: crate::region_geometry::Triangles + ?Sized> {
    pub grid: &'a crate::region_geometry::CollisionGrid,
    pub triangles: &'a T,
    /// Whether the player's car meets the drawn walls
    /// (`DrawnWalls::player`).
    pub drawn_walls: bool,
}

impl<T: crate::region_geometry::Triangles + ?Sized> GridWalls<'_, T> {
    fn any(&self, low: [f32; 2], high: [f32; 2], test: impl Fn(&[[f32; 3]; 3]) -> bool) -> bool {
        let mut candidates = Vec::new();
        self.grid
            .gather_walls(low, high, self.drawn_walls, &mut candidates);
        candidates.iter().any(|&index| {
            self.triangles
                .get(index)
                .is_some_and(|triangle| steep_wall(triangle) && test(&triangle.p))
        })
    }
}

/// A collision face steeper than 60 degrees: what the reset's tests see.
pub fn steep_wall(triangle: &crate::region_geometry::PhysicsTri) -> bool {
    let [a, b, c] = triangle.p;
    let (u, v) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    triangle.body_collision && length > 0.0 && (n[2] / length).abs() < 0.5
}

impl<T: crate::region_geometry::Triangles + ?Sized> Walls for GridWalls<'_, T> {
    fn line_blocked(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.any(
            [from[0].min(to[0]), from[1].min(to[1])],
            [from[0].max(to[0]), from[1].max(to[1])],
            |triangle| segment_crosses(from, to, triangle),
        )
    }

    fn sphere_blocked(&self, at: [f32; 3], radius: f32) -> bool {
        self.any(
            [at[0] - radius, at[1] - radius],
            [at[0] + radius, at[1] + radius],
            |triangle| within(at, triangle, radius),
        )
    }
}

/// The point of a triangle nearest `p` (Ericson's regions).
fn closest_point(p: [f32; 3], t: &[[f32; 3]; 3]) -> [f32; 3] {
    let sub = |x: [f32; 3], y: [f32; 3]| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
    let dot3 = |x: [f32; 3], y: [f32; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let at = |o: [f32; 3], d: [f32; 3], s: f32| [o[0] + d[0] * s, o[1] + d[1] * s, o[2] + d[2] * s];
    let [a, b, c] = *t;
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot3(ab, ap), dot3(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot3(ab, bp), dot3(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return at(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot3(ab, cp), dot3(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return at(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return at(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    [
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run 0337: the dyno's resets. The button's and the rule's are not
    /// taken; a car lost to the depth limit goes back on the rollers.
    #[test]
    fn the_dyno_takes_no_reset() {
        assert_eq!(in_dyno(DynoAsk::Button), InDyno::Refused);
        assert_eq!(in_dyno(DynoAsk::Rule), InDyno::Refused);
        assert_eq!(in_dyno(DynoAsk::Lost), InDyno::Rollers);
    }
    use crate::ai_collection::Segment;
    use crate::spec_json::Json;

    fn b(json: &Json, key: &str) -> bool {
        match json.at(key) {
            Json::Bool(value) => *value,
            other => other.as_f64().unwrap() != 0.0,
        }
    }

    struct Open;
    impl Walls for Open {
        fn line_blocked(&self, _: [f32; 3], _: [f32; 3]) -> bool {
            false
        }
        fn sphere_blocked(&self, _: [f32; 3], _: f32) -> bool {
            false
        }
    }

    #[test]
    fn the_constants_are_the_executables() {
        assert_eq!(f64::from(MPH), 2.236999988555908);
        assert_eq!(tangent_scale().to_bits(), (1.0f32 / 32767.0).to_bits());
    }

    /// The outer selector's candidates: strictly better, the geometry under
    /// a metric of 90 only, the first of a tie.
    #[test]
    fn the_selector_keeps_n38s_order() {
        // Two routes of one node each, `metric` metres east of the car.
        fn network(metrics: &[f32]) -> Network {
            metrics
                .iter()
                .enumerate()
                .map(|(k, metric)| {
                    let mut segment = crate::ai_collection::Segment::default();
                    segment.nodes.push(Node {
                        xy: [*metric, 0.0],
                        direction: [32767, 0],
                        ..Node::default()
                    });
                    // The route's bounds (`+0x60` to `+0x6C`).
                    segment.availability = vec![0; 0x90];
                    for (at, v) in [(0x60, *metric), (0x64, 0.0), (0x68, *metric), (0x6C, 0.0)] {
                        segment.availability[at..at + 4].copy_from_slice(&f32::to_le_bytes(v));
                    }
                    (k as i32 + 1, segment)
                })
                .collect()
        }
        struct Blocked(Vec<(f32, bool, bool)>);
        impl Walls for Blocked {
            fn line_blocked(&self, from: [f32; 3], _: [f32; 3]) -> bool {
                self.0.iter().any(|(x, line, _)| *x == from[0] && *line)
            }
            fn sphere_blocked(&self, at: [f32; 3], _: f32) -> bool {
                self.0.iter().any(|(x, _, sphere)| *x == at[0] && *sphere)
            }
        }
        let car = [0.0, 0.0, 0.0];
        let pick = |metrics: &[f32], walls: Vec<(f32, bool, bool)>| {
            replacement(&network(metrics), car, &Blocked(walls)).map(|(id, _)| id)
        };
        assert_eq!(pick(&[20.0, 30.0], vec![]), Some(1));
        assert_eq!(pick(&[20.0, 30.0], vec![(20.0, true, false)]), Some(2));
        assert_eq!(pick(&[20.0, 30.0], vec![(20.0, false, true)]), Some(2));
        assert_eq!(
            pick(
                &[20.0, 30.0],
                vec![(20.0, true, false), (30.0, false, true)]
            ),
            None
        );
        assert_eq!(pick(&[30.0, 30.0], vec![]), Some(1));
        assert_eq!(pick(&[90.0, 100.0], vec![(90.0, true, true)]), Some(1));
        assert_eq!(pick(&[100.0, 110.0], vec![(100.0, true, false)]), Some(1));
    }

    /// A straight road on route `id`: `count` nodes 10 m apart from
    /// `origin` along the tangent word `direction`, 5 m each side, flagged
    /// for the human (`0x8000000`).
    fn road(id: i32, count: usize, origin: [f32; 2], direction: [i16; 2]) -> (i32, Segment) {
        let t = [
            f32::from(direction[0]) / 32767.0,
            f32::from(direction[1]) / 32767.0,
        ];
        let mut segment = Segment::default();
        for k in 0..count {
            segment.nodes.push(Node {
                xy: [
                    origin[0] + 10.0 * k as f32 * t[0],
                    origin[1] + 10.0 * k as f32 * t[1],
                ],
                flags: 0x0800_0000,
                length: 10 * 256,
                widths: [5 * 256, 5 * 256],
                direction,
                ..Node::default()
            });
        }
        let xs = segment.nodes.iter().map(|n| n.xy[0]);
        let ys = segment.nodes.iter().map(|n| n.xy[1]);
        let bounds = [
            xs.clone().fold(f32::MAX, f32::min),
            ys.clone().fold(f32::MAX, f32::min),
            xs.fold(f32::MIN, f32::max),
            ys.fold(f32::MIN, f32::max),
        ];
        segment.availability = vec![0; 0x90];
        for (k, v) in bounds.iter().enumerate() {
            segment.availability[0x60 + 4 * k..0x64 + 4 * k].copy_from_slice(&v.to_le_bytes());
        }
        (id, segment)
    }

    /// Route 1 along +x from the origin.
    fn straight_network(count: usize) -> Network {
        [road(1, count, [0.0, 0.0], [32767, 0])]
            .into_iter()
            .collect()
    }

    fn tracked(at: NodeRef, forward: bool) -> Held {
        Held::Tracker {
            node: Some((at, forward)),
            race: None,
        }
    }

    /// The walls refusing only the sphere at one point (a node's, a metre
    /// up).
    struct SphereAt([f32; 3]);
    impl Walls for SphereAt {
        fn line_blocked(&self, _: [f32; 3], _: [f32; 3]) -> bool {
            false
        }
        fn sphere_blocked(&self, at: [f32; 3], _: f32) -> bool {
            at == self.0
        }
    }

    /// The tracker's node (item 160, N87 c) against the search over free
    /// roam's routes: where the tracker holds the node the search finds,
    /// with the way the search would give it, the reset lands on the same
    /// node, place and heading, and keeps the same speed but for the unit
    /// the search's dot takes (ours; `0x600A79` takes the stored tangent);
    /// refused by the walls, both ask the same replacement, which the
    /// tracker's speed does not follow.
    #[test]
    fn a_trackers_node_resets_as_the_search_where_both_hold_it() {
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin") else {
            return;
        };
        let file = crate::ai_route::parse_route_file(&bytes).unwrap();
        let network = &file.network;
        let (mut compared, mut replaced) = (0, 0);
        for (_, segment) in network.iter().step_by(23) {
            let n = segment.nodes[segment.nodes.len() / 2];
            let t = unit(tangent(&n));
            for (dx, dy, back) in [(2.0, 1.0, false), (-6.0, 3.0, true), (15.0, -9.0, false)] {
                let p = [n.xy[0] + dx, n.xy[1] + dy, f32::from(n.height) / 8.0];
                let car = Car {
                    position: p,
                    forward: if back { [-t[0], -t[1]] } else { t },
                    forward_speed: 6.0,
                };
                let Some(current) = current_node(network, p) else {
                    continue;
                };
                let held = node(network, current).unwrap();
                let forward = dot(unit(tangent(held)), car.forward) >= 0.0;
                let raised = {
                    let q = node_position(held);
                    [q[0], q[1], q[2] + 1.0]
                };
                for walls in [&Open as &dyn Walls, &SphereAt(raised)] {
                    let place =
                        |held| place(&car, &[], Some(network), &History::default(), walls, held);
                    let searched = place(Held::Search);
                    let tracked = place(tracked(current, forward));
                    assert_eq!(tracked.source, searched.source, "{p:?}");
                    assert_eq!(tracked.position, searched.position, "{p:?}");
                    assert_eq!(tracked.heading, searched.heading, "{p:?}");
                    match tracked.source {
                        Source::Node { replaced: true, .. } => replaced += 1,
                        // The stored tangent's length is the words' over
                        // 32767 (route 134's node 7: 0.99997).
                        Source::Node { .. } => {
                            assert!(
                                (tracked.speed - searched.speed).abs() < 1e-3,
                                "{p:?} {tracked:?} {searched:?}"
                            );
                        }
                        Source::Pose(_) => assert_eq!(tracked, searched),
                        Source::Zone => unreachable!(),
                    }
                    compared += 1;
                }
            }
        }
        assert!(compared > 100 && replaced > 0, "{compared} {replaced}");
    }

    /// `0x6009A0` reads the tracker's way (`+0x10`), not the car's heading:
    /// after the car turned round on a road the tracker has flipped, the
    /// reset faces back down it with no speed kept along the way, where the
    /// search faces the car's heading.
    #[test]
    fn the_reset_faces_the_trackers_way() {
        let network = straight_network(6);
        let car = Car {
            position: [21.0, 1.0, 0.0],
            forward: [1.0, 0.0],
            forward_speed: 6.0,
        };
        let place = |held| place(&car, &[], Some(&network), &History::default(), &Open, held);
        let ahead = place(tracked((1, 2), true));
        assert_eq!(
            ahead.source,
            Source::Node {
                at: (1, 2),
                replaced: false
            }
        );
        assert_eq!((ahead.heading, ahead.speed), (0, 6.0));
        assert_eq!(ahead.position, [20.0, 0.0, 0.0]);
        let back = place(tracked((1, 2), false));
        assert_eq!((back.heading, back.speed), (32768, 0.0));
        assert_eq!(back.position, ahead.position);
        let searched = place(Held::Search);
        assert_eq!((searched.heading, searched.speed), (0, 6.0));
        // A node not in the file, or none held: the oldest pose.
        assert_eq!(place(tracked((7, 0), true)).source, Source::Pose(1));
        let none = Held::Tracker {
            node: None,
            race: None,
        };
        assert_eq!(place(none).source, Source::Pose(1));
    }

    /// A held node the walls refuse: the replacement's place and its way by
    /// its tangent's dot with the heading (`0x600CA5`), the speed kept along
    /// the held node's travel, read before the walls (`0x600A26`), where the
    /// search keeps the replacement's.
    #[test]
    fn the_kept_speed_is_the_held_nodes_through_a_replacement() {
        // Route 1 along +x; route 2 along +y, 3 m off the car's side.
        let network: Network = [
            road(1, 6, [0.0, 0.0], [32767, 0]),
            road(2, 6, [21.0, 4.0], [0, 32767]),
        ]
        .into_iter()
        .collect();
        let car = Car {
            position: [21.0, 1.0, 0.0],
            forward: [1.0, 0.0],
            forward_speed: 6.0,
        };
        // Every node of route 1 walled in.
        struct Route1;
        impl Walls for Route1 {
            fn line_blocked(&self, from: [f32; 3], _: [f32; 3]) -> bool {
                from[1].abs() < 0.5
            }
            fn sphere_blocked(&self, at: [f32; 3], _: f32) -> bool {
                at[1].abs() < 0.5
            }
        }
        let place = |held| {
            place(
                &car,
                &[],
                Some(&network),
                &History::default(),
                &Route1,
                held,
            )
        };
        let tracked = place(tracked((1, 2), true));
        assert_eq!(
            tracked.source,
            Source::Node {
                at: (2, 0),
                replaced: true
            }
        );
        assert_eq!(tracked.position, [21.0, 4.0, 0.0]);
        // Route 2's tangent is square to the heading: forward (0 is not
        // under 0), so +y.
        assert_eq!(tracked.heading, 16384);
        assert_eq!(tracked.speed, 6.0);
        let searched = place(Held::Search);
        assert_eq!(searched.source, tracked.source);
        assert_eq!((searched.heading, searched.speed), (16384, 0.0));
    }

    /// On an active race route (`0x88F2BE`) the speed is kept along the
    /// race's way at the car (`+0x900`) and the direction is the route's
    /// (`0x40F690`: `+0x70` bit 1 runs it backwards), whatever the tracker's
    /// way.
    #[test]
    fn a_race_resets_on_the_routes_way() {
        let mut network = straight_network(6);
        let car = Car {
            position: [21.0, 1.0, 0.0],
            forward: [1.0, 0.0],
            forward_speed: 6.0,
        };
        let race = |tangent: [f32; 2]| RaceReset {
            tangent,
            coord: 20.0,
            looped: None,
            backward: false,
        };
        let held = |forward: bool, tangent: [f32; 2]| Held::Tracker {
            node: Some(((1, 2), forward)),
            race: Some(race(tangent)),
        };
        let place = |network: &Network, held| {
            place(&car, &[], Some(network), &History::default(), &Open, held)
        };
        let along = place(&network, held(false, [0.6, 0.8]));
        assert_eq!(along.heading, 0, "the route's way, not the tracker's");
        assert!((along.speed - 3.6).abs() < 1e-6, "{}", along.speed);
        network.get_mut(&1).unwrap().flags = 2;
        let against = place(&network, held(true, [-1.0, 0.0]));
        assert_eq!((against.heading, against.speed), (32768, 0.0));
    }

    #[test]
    fn the_walls_tests_find_a_wall_and_miss_a_clear_way() {
        let wall = [[5.0, -5.0, -5.0], [5.0, 5.0, -5.0], [5.0, 0.0, 10.0]];
        assert!(segment_crosses([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], &wall));
        assert!(!segment_crosses([0.0, 0.0, 0.0], [4.0, 0.0, 0.0], &wall));
        assert!(within([4.0, 0.0, 0.0], &wall, 1.5));
        assert!(!within([3.0, 0.0, 0.0], &wall, 1.5));
    }

    /// The reset sees the walls the player's car meets ([`GridWalls`]): a
    /// drawn wall (no original polygon behind it) refuses the line and the
    /// sphere only with the drawn walls on; the original's wall refuses
    /// both either way.
    #[test]
    fn the_reset_sees_only_the_walls_the_car_meets() {
        use crate::region_geometry::{CollisionGrid, PhysicsTri};
        let wall = |x: f32, original: bool| {
            let mut triangle = PhysicsTri::inert();
            triangle.p = [[x, -5.0, -5.0], [x, 5.0, -5.0], [x, 0.0, 10.0]];
            triangle.body_collision = true;
            triangle.original_collision = original;
            triangle
        };
        let triangles = vec![wall(5.0, false), wall(-5.0, true)];
        let mut grid = CollisionGrid::default();
        for (index, triangle) in triangles.iter().enumerate() {
            grid.insert(index, triangle);
        }
        for drawn_walls in [false, true] {
            let walls = GridWalls {
                grid: &grid,
                triangles: &triangles,
                drawn_walls,
            };
            let at = |x: f32| [x, 0.0, 0.0];
            assert_eq!(walls.line_blocked(at(0.0), at(10.0)), drawn_walls);
            assert_eq!(walls.sphere_blocked(at(4.0), SPHERE_RADIUS), drawn_walls);
            assert!(walls.line_blocked(at(0.0), at(-10.0)));
            assert!(walls.sphere_blocked(at(-4.0), SPHERE_RADIUS));
            assert!(!walls.sphere_blocked(at(0.0), SPHERE_RADIUS));
        }
    }

    /// About (580, -340) on the shipped cook: every steep drawn wall's
    /// face, a line through it and a sphere a metre off it, and lines
    /// between those points, answer as a walk of every triangle does, the
    /// original's polygons alone with Drawn walls off and every wall with
    /// it on; and there a drawn prop refuses what the original's polygons
    /// let through.
    #[test]
    fn the_reset_at_a_drawn_prop_sees_only_the_original_s_walls() {
        use crate::region_geometry::PhysicsTri;
        let Some(data) = crate::racer_sweep::load_region(&crate::track_region::BAYVIEW) else {
            return;
        };
        let world = crate::racer_sweep::RaceWorld::new(&data, &crate::race_barriers::On::none());
        let triangles = &world.triangles;
        let centre = [580.0f32, -340.0];
        const REACH: f32 = 40.0;
        // The triangles that can reach the box, every one the samples (all
        // inside it, a sphere's 1.5 m) can meet: the walk's.
        let reach = |t: &PhysicsTri| {
            (0..2).all(|k| {
                let low = t.p.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min);
                let high = t.p.iter().map(|p| p[k]).fold(f32::NEG_INFINITY, f32::max);
                low < centre[k] + REACH + 2.0 && high > centre[k] - REACH - 2.0
            })
        };
        let local: Vec<&PhysicsTri> = triangles.iter().filter(|t| reach(t)).collect();
        let inside = |p: [f32; 3]| (0..2).all(|k| (p[k] - centre[k]).abs() < REACH - 4.0);
        let mid = |t: &PhysicsTri| [0, 1, 2].map(|k| (t.p[0][k] + t.p[1][k] + t.p[2][k]) / 3.0);
        let drawn: Vec<&PhysicsTri> = local
            .iter()
            .copied()
            .filter(|t| steep_wall(t) && !t.original_collision && inside(mid(t)))
            .collect();
        assert!(!drawn.is_empty(), "no drawn wall about {centre:?}");
        let mut spheres = Vec::new();
        let mut lines = Vec::new();
        for t in &drawn {
            let [a, b, c] = t.p;
            let mid = mid(t);
            let (u, v) = (
                [0, 1, 2].map(|k| b[k] - a[k]),
                [0, 1, 2].map(|k| c[k] - a[k]),
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let n = n.map(|x| x / length);
            let off = |d: f32| [0, 1, 2].map(|k| mid[k] + n[k] * d);
            spheres.push(off(1.0));
            spheres.push(off(-1.0));
            lines.push((off(3.0), off(-3.0)));
        }
        // Lines between some of those points, across the place.
        let points: Vec<[f32; 3]> = spheres
            .iter()
            .step_by((spheres.len() / 40).max(1))
            .copied()
            .collect();
        for (k, &a) in points.iter().enumerate() {
            for &b in points.iter().skip(k + 1).step_by(3) {
                lines.push((a, b));
            }
        }
        let walk = |drawn_walls: bool, test: &dyn Fn(&[[f32; 3]; 3]) -> bool| {
            local
                .iter()
                .any(|t| steep_wall(t) && (drawn_walls || t.original_collision) && test(&t.p))
        };
        let mut refused_by_drawn = 0;
        for drawn_walls in [false, true] {
            let walls = GridWalls {
                grid: &world.collision,
                triangles,
                drawn_walls,
            };
            for &at in &spheres {
                let blocked = walls.sphere_blocked(at, SPHERE_RADIUS);
                let walked = walk(drawn_walls, &|t| within(at, t, SPHERE_RADIUS));
                assert_eq!(
                    blocked, walked,
                    "sphere at {at:?}, drawn walls {drawn_walls}"
                );
                assert!(!drawn_walls || blocked, "{at:?}: a metre off a drawn wall");
            }
            for &(from, to) in &lines {
                let blocked = walls.line_blocked(from, to);
                let walked = walk(drawn_walls, &|t| segment_crosses(from, to, t));
                assert_eq!(
                    blocked, walked,
                    "{from:?} to {to:?}, drawn walls {drawn_walls}"
                );
            }
        }
        let original = GridWalls {
            grid: &world.collision,
            triangles,
            drawn_walls: false,
        };
        let everyone = GridWalls {
            drawn_walls: true,
            ..original
        };
        for &at in &spheres {
            if everyone.sphere_blocked(at, SPHERE_RADIUS)
                && !original.sphere_blocked(at, SPHERE_RADIUS)
            {
                refused_by_drawn += 1;
            }
        }
        println!(
            "about {centre:?}: {} triangles, {} steep drawn faces, {} spheres ({} refused by a drawn wall alone), {} lines",
            local.len(),
            drawn.len(),
            spheres.len(),
            refused_by_drawn,
            lines.len()
        );
        assert!(refused_by_drawn > 0);
    }

    #[test]
    fn a_heading_word_round_trips() {
        for w in [0u16, 16384, 32286, 40960, 65535] {
            assert_eq!(word(radians(w)), w);
        }
    }
}
