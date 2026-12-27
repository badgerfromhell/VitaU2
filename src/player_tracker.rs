//! The player's tracker (item 160, N87 c of
//! `tools/research-push/S13_ACTIONS.md` 3): the human's controller,
//! `RealController` (kind 1, built at `0x4266D0`, 0x820 bytes, vtable
//! `0x785230`), whose update (`0x42CAA0`, slot 3) runs each frame while
//! `0x82A3A4` is under 1. It keeps the player's route node and way, a
//! collection along the road ahead and the driver's path, which the racers'
//! obstruction steps the player along (`0x60BE10`, `0x4275E0`), the reset
//! starts from (`0x6009A0`: the node `K+0xC`, the way `K+0x10`) and goal 5's
//! chase aims at (`0x41E540`).
//!
//! In order, as `0x42CAA0` runs them:
//!
//! - **The way** (`0x40A390`): the car's heading (`+0x90`) at 10 mph or
//!   less (`+0x430` times 2.237, `0x78426C`, `0x784560`), its velocity
//!   normalised above, against the node's tangent (the previous node's
//!   negated when backwards); a dot under -0.707 (`0x7846E8`) flips the way
//!   and clears the collection (`0x411BE0`) and the cache words' low two
//!   bits.
//! - **The cache** (`0x41D0E0`), as a racer's (`Racer::cache_cleanup`).
//! - **A stacked section** (`0x418620`): over the connections' stacked ends
//!   (`0x883DB0`), those the car is past by a race coordinate under 300 m
//!   (`0x7852A8`; a backward race's the other way, `0x89E7A4`) and behind
//!   both ends of, the end best aligned with the velocity over 1 m/s; on
//!   another route than the node's, that route's nearest node ahead
//!   (`0x5E2E40`, mask 1) with the car inside its road (`0x40CD00`) and
//!   within 5 m of its height (`0x7843E8`) becomes the node (`virtual18`),
//!   the collection and the words' low bits cleared. Free roam's file
//!   carries no race coordinates, so only a race reaches it.
//! - **The context** (`0x42A190`): the car still on its collection (its
//!   coordinate from 50 m before the first element to the last, `0x785B80`,
//!   and outside its element's lane by no more than its half width,
//!   `0x40ADA0`) takes that element's node and way; otherwise the node is
//!   sought again (`virtual30(1)`, `0x411490`) and the collection cleared.
//!   The collection is then refreshed (`0x428030`) to `max(125, 2 v)`
//!   (`0x7E8E60`; `virtual60` is `0x40A240`, 2.0).
//! - **The GPS's way** (`0x42A360`, [`Tracker::gps_update`]): with a place
//!   picked, the car strictly within 30 m of it across the ground and 4 m of
//!   its height (`0x783C54`, `0x783C58`) arrives and the GPS is cleared
//!   (`0x4131F0`). Otherwise the car still on the second collection (the
//!   context's test: from 50 m before its first element to its last, and
//!   outside its element's lane by no more than its half width, `0x5EC250`)
//!   keeps it from that element; off it, the route is replayed from the car
//!   (`0x41AF90`, [`crate::gps::Path::replay`]) for the node and the way,
//!   and the collection cleared; no way asks a new search (`0x4188C0`). The
//!   collection is then refreshed (`0x428030`) from the node to `30 + max(100,
//!   1.5 v)` (`0x783C50`, `0x783C4C`, `0x783C48`). It is a collection of mode
//!   1 (`+0xAC`, set by the constructor `0x4266D0`): at a connection the
//!   human's `virtual44` takes types 2 and 8, and the cache, in a mode other
//!   than 0, answers `virtual64` (`0x418960`): type 2 taken, 5, 7 and 10 not,
//!   else the route's word naming the connection with its bit 13, so the
//!   collection follows the route's forks, not the driver's rules; and no
//!   way-mismatch clear (`0x428030` tests `+0xAC` 0). The arrow's point is on
//!   it ([`Tracker::gps_arrow`], `0x5F3CB0`, `0x419D20`).
//! - **The path** (to the driver, `virtual3C`): with no collection, under
//!   10 m/s forward (`0x783C34`) the straight five points (`0x404910`,
//!   `0x420A60`), else the inertial path (`0x4259C0`); with one, under 10 m/s
//!   the same straight path (`0x425910`), else one point an element along
//!   the road from the car's element at the car's lateral (`0x4221F0`,
//!   `0x41E860`), at most 20.
//!
//! **The node** (`0x411490`, `virtual30`): the cache words' low bits
//! cleared; a held node refined to its own route's nearest node within 50 m
//! (`0x783C20`; `0x5E2E40` with the human's mask `0x420`: nodes flagged
//! `0x8000000`, by the race metric on an active race route) and dropped when
//! either of its laterals passes 5 m (`0x783C24`); with none, the selector
//! (`0x40F180`) with `0x420 | 0x28C0`, then `0x420` (`0x460` for an argument
//! 0). The way is left as it was: the next frame's test turns it.
//!
//! **The connections** ([`HumanPolicy`]): the human's `virtual44`
//! (`0x40CAE0`) takes types 2 and 8 outright; the cache (`0x41CFA0`, every
//! answer kept, `virtual5C` = `0x403210`) asks `virtual54` (`0x418910`) on a
//! miss, which also takes type 0.
//!
//! **Who reads it.** The runtime runs [`Tracker::update`] after the player's
//! physics each frame, on free roam's routes or the race's own file (none in
//! a drag, whose player's controller is kind 2), and not while a reset waits
//! for its destination (the original has no such frames); [`player_row`]
//! hands its path and node to the racers' rows, a drag's its lanes' path
//! ([`follow`]); the reset reads its node and way
//! (`car_reset::Held::Tracker`) and hands the placed node back where the car
//! lands ([`Handover`], [`Tracker::place`]); goal 5's chase aims at its node
//! (`ai_chase::aim`). A replay's snapshot holds it. The race HUD's place,
//! progress, wrong way and splits are `race_route`'s and `race_board`'s
//! (`0x5D9E30`, `0x5F7C30`, `0x600710`, R3), not the tracker's: it gives
//! the race nothing and only takes the race's coordinate (`+0x8FC`). Its Developer switch
//! (v75's, to compare with v74) is removed: the game always runs it;
//! [`follow`]'s `on` stays for the tests of v74's row.
//!
//! Not built: the tail that lengthens a fast path
//! (`0x81CBB0`, 0 in retail); the debug record for a car whose `+0x0A` is -1
//! (`0x414BF0`, `0x414D20`). `0x4116A0`'s lane is a drag's (`0x40F4A0`), and
//! the human's drag controller is kind 2, not this one: the tracker's lane is
//! 0. The decay's override (`0x89E7E3`, `0x89010C`) is left off, as the
//! racers' refresh leaves it.

use crate::ai_actions as act;
use crate::ai_collection::{
    cache_cleanup, cached, i8_of, Collection, Connection, ConnectionPolicy, Element, Network,
};
use crate::ai_planner::{path_append, scale, Node, PathCar, PATH_CAPACITY};
use crate::ai_route::{
    clearance, locate_elements, nearest_node, nearest_node_on, node_position, outside_across,
    outside_along, project, refresh_collection, reset_collection, travel, CollectionTuning, Path,
    PathMeta, RaceCoord, RaceModes, RefreshInput, Route, Stack, NODE_AHEAD,
};
use crate::car_reset::Walls;

fn c(value: f32) -> f64 {
    f64::from(value)
}

/// `0x78426C`: metres a second to miles an hour.
pub const MPH: f32 = crate::car_reset::MPH;
/// `0x784560`: at or under this many miles an hour the heading stands for
/// the car's way.
pub const SLOW_MPH: f32 = 10.0;
/// `0x7846E8`: the dot under which the way flips.
pub const FLIP_DOT: f32 = f32::from_bits(0xBF34_FDF4);
/// `0x783C20`: how far a held node is refined.
pub const REFINE_DISTANCE: f32 = 50.0;
/// `0x783C24`: either lateral past this drops a held node.
pub const DROP_LATERAL: f32 = 5.0;
/// `0x7852A8`: how far past a connection the car may be for its stacked
/// section.
pub const STACK_REACH: f32 = 300.0;
/// `0x7843E8`: a stacked section's node's height window.
pub const STACK_HEIGHT: f32 = 5.0;
/// `0x47C34F80`: the stacked section's search distance.
pub const STACK_SEARCH: f32 = 99_999.0;
/// `0x784250`: the speed over which a stacked section is taken.
pub const STACK_SPEED: f32 = 1.0;
/// `0x7E8E60`: the least reach of the collection and the straight path.
pub const REACH_MIN: f32 = 125.0;
/// `virtual60` (`0x40A240`, `0x783C38`): the human's horizon, seconds.
pub const HORIZON: f32 = 2.0;
/// `0x783C34`: under this forward speed the path is straight.
pub const ROAD_SPEED: f32 = 10.0;
/// `0x785B80`: how far before its first element the car still lies on the
/// collection.
pub const BEHIND_FIRST: f32 = 50.0;
/// `0x783C3C`: the lateral rate's blend.
pub const RATE_BLEND: f32 = f32::from_bits(0x3D4C_CCCD);
/// `0x7843EC`: the least frame time the lateral rate divides by.
pub const RATE_DT: f32 = f32::from_bits(0x38D1_B717);

/// `0x40F180`'s flags: the race metric on an active race route (also the
/// node search's own branch, `0x5E2E40`).
pub const SELECT_RACE: u32 = 0x20;
/// The car inside the node's road, across and along.
pub const SELECT_INSIDE: u32 = 0x40;
/// Only routes with a lane (`0x5D4460`).
pub const SELECT_LANES: u32 = 0x80;
/// Only routes with none.
pub const SELECT_NO_LANES: u32 = 0x100;
/// Nodes flagged `0x8000000` (the node search's own mask bit).
pub const SELECT_HUMAN: u32 = 0x400;
/// The best starts at 100 m (else 999,999).
pub const SELECT_NEAR: u32 = 0x800;
/// The walls' line and sphere tests (`0x5E7ED0`, `0x5E8110`) under 90.
pub const SELECT_WALLS: u32 = 0x1000;
/// The node's height within 4 m of the car's (`0x78378C`).
pub const SELECT_HEIGHT: u32 = 0x2000;
/// `0x411490`'s first ask, over its base (`0x420`, or `0x460`).
pub const ACQUIRE_STRICT: u32 = 0x28C0;
/// `0x411490`'s base: the race metric and the human's nodes.
pub const ACQUIRE_BASE: u32 = SELECT_RACE | SELECT_HUMAN;
/// `0x78378C`.
const HEIGHT_WINDOW: f32 = 4.0;
/// `0x800`'s first best.
const NEAR_BEST: f32 = 100.0;

/// The race as the tracker reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Race {
    /// `0x88F2BE`: a race route is active.
    pub route: bool,
    /// `0x88F2BC`, `0x88F2B0`: the race route's length when it loops.
    pub looped: Option<f32>,
    /// `0x89E7A4`: the race runs backward.
    pub backward: bool,
}

impl Race {
    /// The car's coordinate as the node search reads it, on an active race
    /// route only.
    fn coord(&self, coord: f32) -> Option<RaceCoord> {
        self.route.then_some(RaceCoord {
            coord,
            looped: self.looped,
        })
    }
}

/// The player's car as its controller reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackerCar {
    /// `+0x60`.
    pub position: [f32; 3],
    /// `+0x70`.
    pub velocity: [f32; 3],
    /// `+0x80`.
    pub accel: [f32; 3],
    /// `+0x90`, `+0x94`: the heading's unit vector.
    pub heading: [f32; 2],
    /// `+0x40C`: the heading's word.
    pub heading_word: u16,
    /// `+0x42C`: the signed forward speed.
    pub forward_speed: f32,
    /// `+0x430`.
    pub speed: f32,
    /// Half the bounds across (`0x5EC250`: `(+0xF4 - +0xE4) * 0.5`).
    pub half_width: f32,
    /// `+0x8FC`: the race coordinate, 0 with none.
    pub coord: f32,
}

impl TrackerCar {
    /// The car as `0x404CD0` reads it (`+0x430`'s 1 m/s, `0x4036E0`).
    fn path_car(&self) -> PathCar {
        PathCar {
            position: self.position,
            velocity: [self.velocity[0], self.velocity[1]],
            body: self.heading,
            speed: self.speed,
        }
    }

    /// The car as the predicted paths read it (`0x425910`, `0x4259C0`),
    /// with the human's horizon; their points are offered with no car
    /// (`0x420A60`, `0x420B80`).
    fn predicted(&self) -> act::Predicted {
        act::Predicted {
            position: self.position,
            velocity: self.velocity,
            direction: [self.heading[0], self.heading[1], 0.0],
            accel: self.accel,
            heading: i64::from(self.heading_word),
            descriptor: 1,
            signed_speed: self.forward_speed,
            speed430: self.speed,
            controller_kind: 1,
            controller: Some((HORIZON, self.speed)),
            action: None,
            car: true,
            path_car: None,
        }
    }
}

/// What the tracker shares with the world: the route file (its network in
/// load order, `0x88A320`'s list), the player's car's collection tuning and
/// the race.
pub struct TrackerWorld<'a> {
    pub network: &'a Network,
    pub order: &'a [i32],
    /// The routes' bounds in `order`'s order (ours, for the search's time
    /// only: the same node with it or without).
    pub index: Option<&'a RouteIndex>,
    pub intersections: &'a [[i16; 2]],
    pub endpoints: &'a [[i16; 2]],
    pub stacks: &'a [Stack],
    pub collection: &'a CollectionTuning,
    pub modes: RaceModes,
    pub race: Race,
}

/// The human's answers at a connection: `virtual44` (`0x40CAE0`,
/// `0x5DCBE0(2)`: types 2 and 8); the cache (`0x41CFA0`) keeps every
/// answer (`virtual5C`, `0x403210`) and on a miss asks `virtual54`
/// (`0x418910`: `virtual44`'s, and type 0; types 5, 7 and 10 refused); in a
/// mode other than 0, `virtual64` (`0x418960`: type 2, else the second
/// collection's pinned list, empty here).
pub struct HumanPolicy<'a> {
    pub words: &'a mut [u32; 16],
    /// `0x827AB8`: the cache's overflows (a global in the original).
    pub overflow: &'a mut u32,
}

impl ConnectionPolicy for HumanPolicy<'_> {
    fn allows(&mut self, connection: &Connection) -> bool {
        matches!(connection.flags & 15, 2 | 8)
    }

    fn decides(&mut self, connection: &Connection, direction: u8, mode: u8) -> bool {
        let typ = connection.flags & 15;
        let result = cached(
            connection.flags,
            connection.id as u32,
            direction,
            mode,
            self.words,
            || u8::from(matches!(typ, 0 | 2 | 8)),
            true,
            u8::from(typ == 2),
            *self.overflow,
            false,
            -1,
        );
        *self.overflow = result.overflow_counter;
        result.value != 0
    }
}

/// What an update did, for the runlog (ours).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Changes {
    /// The node before the update.
    pub was: Option<(i32, i32)>,
    /// The way flipped (`0x40A390`).
    pub flipped: bool,
    /// A stacked section was taken (`0x418620`).
    pub stacked: bool,
    /// The car was off its collection and its node sought again
    /// (`0x42A190`'s `virtual30(1)`).
    pub sought: bool,
}

/// The human's controller's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Tracker {
    /// The collection (`K+0x68`), the node and way (`K+0xC`, `K+0x10`) and
    /// the driver's path (`D+0x10`).
    pub route: Route,
    /// The connection cache (`K+0x14` .. `K+0x50`).
    pub words: [u32; 16],
    /// `0x827AB8`.
    pub overflow: u32,
    /// `K+0x3D8`, `K+0x3DC`, `K+0x3E0`: the lateral last seen, its blended
    /// rate and the node it was seen on (stored by `0x42CAA0`; nothing the
    /// port has reads the rate).
    pub lateral: f32,
    pub lateral_rate: f32,
    pub lateral_node: Option<(i32, i32)>,
    /// The GPS's way and its collection (`0x42A360`).
    pub gps: GpsWay,
}

impl Default for Tracker {
    /// The base constructor (`0x40F630`): no node, the way forward, the
    /// words clear.
    fn default() -> Tracker {
        Tracker {
            route: Route::default(),
            words: [0; 16],
            overflow: 0,
            lateral: 0.0,
            lateral_rate: 0.0,
            lateral_node: None,
            gps: GpsWay::default(),
        }
    }
}

/// `0x5DCBE0`'s neighbour `0x5D4460`: whether a route has any lane
/// (`+0x84` .. `+0x8B`).
fn any_lane(segment: &crate::ai_collection::Segment) -> bool {
    (0..8).any(|k| segment.available(0x84 + k))
}

/// `0x401AA0`: the previous node's tangent negated (the node's own at a
/// route's first), each stored `f32`.
fn backward_tangent(n: &Node, previous: Option<&Node>) -> [f32; 2] {
    let source = previous.unwrap_or(n);
    [
        (-(f64::from(source.direction[0]) * scale())) as f32,
        (-(f64::from(source.direction[1]) * scale())) as f32,
    ]
}

fn width(w: u16) -> f64 {
    f64::from(u32::from(w) << 8) / 65536.0
}

/// `0x40CC40` then `0x401B70` (forward) or `0x401BC0` (backward): how far
/// a point lies outside the node's road across it, by the way's tangent,
/// the lateral stored `f32` between; stored `f32`.
pub fn outside_side(n: &Node, previous: Option<&Node>, p: [f32; 3], backward: bool) -> f32 {
    let dx = c(p[0]) - c(n.xy[0]);
    let dy = c(p[1]) - c(n.xy[1]);
    let lateral = if backward {
        let t = backward_tangent(n, previous);
        c((dx * c(t[1]) - dy * c(t[0])) as f32)
    } else {
        let s = scale();
        c((dx * (f64::from(n.direction[1]) * s) - dy * (f64::from(n.direction[0]) * s)) as f32)
    };
    let outside = if backward {
        if lateral < 0.0 {
            -(width(n.widths[1]) + lateral)
        } else {
            lateral - width(n.widths[0])
        }
    } else if lateral > 0.0 {
        lateral - width(n.widths[1])
    } else {
        -(width(n.widths[0]) + lateral)
    };
    outside as f32
}

/// `0x40CBC0` then `0x40CE10` (forward) or `0x40CEE0` (backward): how far a
/// point lies outside the node's span along the way, past the node's length
/// ahead or the previous node's behind (the node's own at a route's first),
/// the along stored `f32` between; wide.
pub fn outside_ends(n: &Node, previous: Option<&Node>, p: [f32; 3], backward: bool) -> f64 {
    let dx = c(p[0]) - c(n.xy[0]);
    let dy = c(p[1]) - c(n.xy[1]);
    let along = if backward {
        let t = backward_tangent(n, previous);
        c((dx * c(t[0]) + dy * c(t[1])) as f32)
    } else {
        let s = scale();
        c((dx * (f64::from(n.direction[0]) * s) + dy * (f64::from(n.direction[1]) * s)) as f32)
    };
    let length = |n: &Node| f64::from(u32::from(n.length) << 8) / 65536.0;
    let behind = previous.unwrap_or(n);
    if backward {
        if along < 0.0 {
            -(length(n) + along)
        } else {
            along - length(behind)
        }
    } else if along > 0.0 {
        along - length(n)
    } else {
        -(length(behind) + along)
    }
}

/// `0x40CD90`: how far a point lies outside the node's road across it by
/// the backward tangent; wide.
fn outside_across_backward(n: &Node, previous: Option<&Node>, p: [f32; 3]) -> f64 {
    let t = backward_tangent(n, previous);
    let lateral = (c(p[0]) - c(n.xy[0])) * c(t[1]) - (c(p[1]) - c(n.xy[1])) * c(t[0]);
    if lateral < 0.0 {
        -(width(n.widths[1]) + lateral)
    } else {
        lateral - width(n.widths[0])
    }
}

fn distance3(a: [f32; 3], b: [f32; 3]) -> f64 {
    let d = |k: usize| c(a[k]) - c(b[k]);
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// `0x40F180`: the node chosen among every loaded route in load order by
/// `flags`. Each route the lane filters pass (`0x80`, `0x100`) gives its
/// nearest node under the best so far (`0x5E2E40`, asked with the same
/// flags); its metric is the race's (`0x5D8B00`) for `0x20` on an active race
/// route, else the distance (`0x5D4410`), stored `f32`. `0x2000` refuses a
/// node 4 m or more off the car's height, `0x40` one whose road does not
/// hold the car strictly (a backward race by the backward tangent,
/// `0x40CD90`, `0x40CEE0`). A strictly better metric replaces the best; under
/// 90 with `0x1000` only when the walls let a line from the node to the car
/// and a 1.5 m sphere at it (`car_reset::replacement`'s case `0x1020`). The
/// best starts at 100 m for `0x800`, else 999,999.
#[allow(clippy::too_many_arguments)]
pub fn select(
    network: &Network,
    order: &[i32],
    position: [f32; 3],
    coord: f32,
    flags: u32,
    race: &Race,
    walls: Option<&dyn Walls>,
) -> Option<(i32, usize)> {
    let best = if flags & SELECT_NEAR != 0 {
        NEAR_BEST
    } else {
        crate::car_reset::SEARCH_BEST
    };
    let mut near = NearestRoute::new(position, coord, flags, race, best);
    for id in order {
        if let Some(segment) = network.get(id) {
            near.offer(*id, segment, walls);
        }
    }
    near.chosen
}

/// [`select`]'s state over the routes: the best metric so far and its node.
struct NearestRoute<'a> {
    position: [f32; 3],
    flags: u32,
    race: &'a Race,
    race_coord: Option<RaceCoord>,
    race_metric: bool,
    best: f32,
    chosen: Option<(i32, usize)>,
}

impl<'a> NearestRoute<'a> {
    fn new(position: [f32; 3], coord: f32, flags: u32, race: &'a Race, best: f32) -> Self {
        NearestRoute {
            position,
            flags,
            race,
            race_coord: race.coord(coord),
            race_metric: flags & SELECT_RACE != 0 && race.route,
            best,
            chosen: None,
        }
    }

    /// One route in its turn.
    fn offer(
        &mut self,
        id: i32,
        segment: &crate::ai_collection::Segment,
        walls: Option<&dyn Walls>,
    ) {
        let (position, flags, best) = (self.position, self.flags, self.best);
        if flags & SELECT_LANES != 0 && !any_lane(segment) {
            return;
        }
        if flags & SELECT_NO_LANES != 0 && any_lane(segment) {
            return;
        }
        let race_coord = self.race_coord.as_ref();
        let Some(k) = nearest_node_on(segment, position, best, flags, race_coord) else {
            return;
        };
        let n = &segment.nodes[k];
        let metric = match (self.race_metric, race_coord) {
            (true, Some(race)) => crate::ai_route::race_metric(n, position, race) as f32,
            _ => distance3(node_position(n), position) as f32,
        };
        let mut level = true;
        if flags & SELECT_HEIGHT != 0
            && c(HEIGHT_WINDOW) <= (c(position[2]) - f64::from(n.height) / 8.0).abs()
        {
            level = false;
        }
        if flags & SELECT_INSIDE != 0 {
            let previous = k.checked_sub(1).map(|j| &segment.nodes[j]);
            let xy = [position[0], position[1]];
            let (across, along) = if self.race.backward {
                (
                    outside_across_backward(n, previous, position) as f32,
                    outside_ends(n, previous, position, true),
                )
            } else {
                (outside_across(n, xy) as f32, outside_along(n, previous, xy))
            };
            if 0.0 <= across || 0.0 <= along {
                return;
            }
        }
        if !(level && metric < best) {
            return;
        }
        if metric < crate::car_reset::GEOMETRY_METRIC && flags & SELECT_WALLS != 0 {
            if let Some(walls) = walls {
                let point = node_position(n);
                if walls.line_blocked(point, position)
                    || walls.sphere_blocked(point, crate::car_reset::SPHERE_RADIUS)
                {
                    return;
                }
            }
        }
        self.best = metric;
        self.chosen = Some((id, k));
    }
}

/// The routes' header bounds in load order, kept together (ours): a node is
/// sought on hundreds of routes, each a map's lookup away, and all but a few
/// answer by their bounds alone.
#[derive(Clone, Debug, Default)]
pub struct RouteIndex {
    rows: Vec<(i32, [f32; 4])>,
    /// Whether every route's nodes lie in its bounds, so that a route whose
    /// bounds are past a distance has no node within it.
    holds: bool,
}

/// The distances [`RouteIndex::select`] starts its best at, one after
/// another, and the share of one a metric must lie under to be the answer
/// (the bounds are compared in `f32`).
const NEAR_STARTS: [f32; 2] = [100.0, 400.0];
const NEAR_SHARE: f32 = 0.999;

impl RouteIndex {
    pub fn new(network: &Network, order: &[i32]) -> RouteIndex {
        let mut index = RouteIndex {
            rows: Vec::with_capacity(order.len()),
            holds: true,
        };
        for id in order {
            let Some(segment) = network.get(id) else {
                continue;
            };
            let bounds = crate::ai_route::bounds(segment);
            let [x0, y0, x1, y1] = bounds;
            index.holds &= segment
                .nodes
                .iter()
                .all(|n| x0 <= n.xy[0] && n.xy[0] <= x1 && y0 <= n.xy[1] && n.xy[1] <= y1);
            index.rows.push((*id, bounds));
        }
        index
    }

    /// [`select`] with no walls, the same answer: the best started near and
    /// widened until something is found under it. The answer is the first
    /// route of the least metric whatever the best starts at, as long as it
    /// starts over that metric: a route's own search keeps its nearest node
    /// under any start over it, and a metric is never less than the distance
    /// (`race_metric`), so a route left out by its bounds could not have won.
    pub fn select(
        &self,
        network: &Network,
        position: [f32; 3],
        coord: f32,
        flags: u32,
        race: &Race,
    ) -> Option<(i32, usize)> {
        let full = if flags & SELECT_NEAR != 0 {
            NEAR_BEST
        } else {
            crate::car_reset::SEARCH_BEST
        };
        for start in NEAR_STARTS {
            if !self.holds || start >= full {
                break;
            }
            let found = self.under(network, position, coord, flags, race, start);
            if let Some((node, _)) = found.filter(|(_, metric)| *metric < start * NEAR_SHARE) {
                return Some(node);
            }
        }
        self.under(network, position, coord, flags, race, full)
            .map(|(node, _)| node)
    }

    fn under(
        &self,
        network: &Network,
        position: [f32; 3],
        coord: f32,
        flags: u32,
        race: &Race,
        start: f32,
    ) -> Option<((i32, usize), f32)> {
        let mut near = NearestRoute::new(position, coord, flags, race, start);
        for (id, bounds) in &self.rows {
            if crate::ai_route::in_bounds(bounds, position, near.best) {
                if let Some(segment) = network.get(id) {
                    near.offer(*id, segment, None);
                }
            }
        }
        near.chosen.map(|node| (node, near.best))
    }
}

/// `0x411490`'s held node: refined to its own route's nearest node within
/// 50 m by the human's mask (`0x420`), and dropped (`None`) when either
/// lateral by the way passes 5 m.
pub fn refine(
    network: &Network,
    race: &Race,
    car: &TrackerCar,
    node: (i32, i32),
    forward: bool,
) -> Option<(i32, i32)> {
    let segment = network.get(&node.0)?;
    let k = nearest_node_on(
        segment,
        car.position,
        REFINE_DISTANCE,
        ACQUIRE_BASE,
        race.coord(car.coord).as_ref(),
    )?;
    let n = &segment.nodes[k];
    let previous = k.checked_sub(1).map(|j| &segment.nodes[j]);
    let side = outside_side(n, previous, car.position, !forward);
    let ends = outside_ends(n, previous, car.position, !forward);
    if side > DROP_LATERAL || ends > c(DROP_LATERAL) {
        return None;
    }
    Some((node.0, k as i32))
}

/// `0x40A390` with `0x42CAA0`'s test: whether the way flips. The node's
/// tangent the way's (`0x401AA0` backwards); against it the heading at or
/// under 10 mph, else the velocity normalised (`0x43CE50`); a dot under
/// -0.707. No node, no flip.
pub fn flips(network: &Network, node: Option<(i32, i32)>, forward: bool, car: &TrackerCar) -> bool {
    let Some(t) = node.and_then(|node| travel(network, node, forward)) else {
        return false;
    };
    let u = if !(c(car.speed) * c(MPH) > c(SLOW_MPH)) {
        car.heading
    } else {
        unit2([car.velocity[0], car.velocity[1]])
    };
    c(u[0]) * c(t[0]) + c(u[1]) * c(t[1]) < c(FLIP_DOT)
}

/// `0x43CE50`: a vector's unit, `(1, 0)` for none.
fn unit2(v: [f32; 2]) -> [f32; 2] {
    let length = (c(v[0]) * c(v[0]) + c(v[1]) * c(v[1])).sqrt() as f32;
    if length == 0.0 {
        return [1.0, 0.0];
    }
    let k = (1.0 / c(length)) as f32;
    [(c(k) * c(v[0])) as f32, (c(k) * c(v[1])) as f32]
}

/// The collection's reach and the straight path's horizon (`0x42A190`,
/// `0x404910`): the human's horizon times the speed, at least 125 m,
/// stored `f32`.
pub fn reach(speed: f32) -> f32 {
    let scaled = c(HORIZON) * c(speed);
    if scaled > c(REACH_MIN) {
        scaled as f32
    } else {
        REACH_MIN
    }
}

/// `0x40AFF0` (an element's `virtual14`): to the next element, or for the
/// last its node's length past its own along.
fn ahead_length(elements: &[Element], k: usize) -> f64 {
    match elements.get(k + 1) {
        Some(next) => c(next.coord) - c(elements[k].coord),
        None => elements[k].length() - c(elements[k].along),
    }
}

/// `0x41E860`: the path along the collection's road. From the car's element
/// (the collection's `+0xAD`), or with points already the element past the
/// last point (`0x4198C0`, flag 1, 0.1 m), each element in turn gives one
/// point (`0x4122C0`) at its coordinate and the running lateral clamped to
/// its lane's bounds (`virtual0C`, `virtual10`), offered to the path with the
/// car (`0x404CD0`, the turn checked) with its route, node and lane; the
/// running lateral then steps from the clamped one toward `target` by `rate`
/// of the element's length ahead (`virtual14`), never past it. Until the
/// elements end or the path holds 20.
pub fn along_road(
    path: &mut Path,
    collection: &Collection,
    lane: i32,
    lateral: f32,
    target: f32,
    rate: f32,
    car: &PathCar,
) {
    let elements = &collection.elements;
    let start = match path.nodes.last() {
        None => i8_of(collection.ad),
        Some(&last) => {
            let start = i8_of(collection.ad) as i32;
            i64::from(locate_elements(elements, lane, last, 1, 0.1, start).index)
        }
    };
    let Ok(mut k) = usize::try_from(start) else {
        return;
    };
    let mut running = lateral;
    while k < elements.len() {
        let e = &elements[k];
        let [lower, upper] = e.raw_bounds(lane);
        let upper = upper as f32;
        let floor = if c(running) > lower {
            c(running)
        } else {
            lower
        };
        let clamped = if c(upper) < floor {
            upper
        } else {
            floor as f32
        };
        let point = e.point(e.coord, clamped, lane);
        if path_append(
            &mut path.nodes,
            point,
            Some(car),
            true,
            &mut path.first_flag,
        ) {
            path.meta.push(PathMeta {
                segment: e.segment,
                index: e.index,
                lane,
            });
        }
        let step = ahead_length(elements, k) * c(rate);
        running = if c(clamped) <= c(target) {
            let moved = (c(clamped) + step) as f32;
            if c(moved) < c(target) {
                moved
            } else {
                target
            }
        } else {
            let moved = (c(clamped) - step) as f32;
            if c(moved) > c(target) {
                moved
            } else {
                target
            }
        };
        k += 1;
        if path.nodes.len() >= PATH_CAPACITY {
            break;
        }
    }
}

/// The runlog's `tracker` line (ours): written when the node's route or the
/// way differs from the last line's, or the way flipped or a stacked section
/// was taken since, at most once a [`Log::PERIOD`]; it counts the node's
/// changes, the flips, the stacked sections and the seeks since the last
/// line and the updates' mean cost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Log {
    /// The route and way last written, and when.
    written: Option<(Option<i32>, bool)>,
    at: f64,
    nodes: u32,
    flips: u32,
    stacked: u32,
    sought: u32,
    micros: u64,
    updates: u32,
}

impl Log {
    /// The least seconds between two lines.
    pub const PERIOD: f64 = 1.0;

    /// One update's `changes` and its cost.
    pub fn note(&mut self, changes: &Changes, tracker: &Tracker, micros: u64) {
        self.nodes += u32::from(changes.was != tracker.node());
        self.flips += u32::from(changes.flipped);
        self.stacked += u32::from(changes.stacked);
        self.sought += u32::from(changes.sought);
        self.micros += micros;
        self.updates += 1;
    }

    /// The line due at `now` seconds, if any. A clock wound back past the
    /// last line (a replay's seek puts the cars' clock back) holds nothing.
    pub fn line(&mut self, now: f64, tracker: &Tracker) -> Option<String> {
        let state = (tracker.node().map(|(id, _)| id), tracker.forward());
        let changed = self.written != Some(state) || self.flips > 0 || self.stacked > 0;
        let held = self.written.is_some() && (0.0..Self::PERIOD).contains(&(now - self.at));
        if !changed || held {
            return None;
        }
        let node = tracker
            .node()
            .map_or("no node".to_string(), |(id, k)| format!("node {id}:{k}"));
        let line = format!(
            "{node} {}, {} node changes {} flips {} stacked {} sought since, path {} points, {} us mean over {} updates",
            if state.1 { "forward" } else { "backward" },
            self.nodes,
            self.flips,
            self.stacked,
            self.sought,
            tracker.path().len(),
            self.micros / u64::from(self.updates.max(1)),
            self.updates,
        );
        *self = Log {
            written: Some(state),
            at: now,
            ..Log::default()
        };
        Some(line)
    }
}

/// The player's row among the cars about a racer (item 180's
/// `racer_others`): its car as the controllers read it (descriptor 1,
/// controller 1, a participant), its box `extent` about its centre, its race
/// coordinate, and its driver's path (`D+0x10`, `0x60BE10`) and controller's
/// node (`0x5EC0B0`): the tracker's, or a drag's lanes' path with no node.
/// `on` false (v74's row, kept for the tests) hands no path and no node, so
/// no racer predicts the player's car (`0x4275E0`).
pub fn player_row(
    car: &TrackerCar,
    extent: [f32; 3],
    ghost: bool,
    path: Vec<[f32; 3]>,
    node: Option<(i32, i32)>,
) -> crate::ai_controller::Other {
    crate::ai_controller::Other {
        id: 0,
        descriptor: 1,
        controller: 1,
        participant: true,
        position: car.position,
        velocity: car.velocity,
        heading: [car.heading[0], car.heading[1], 0.0],
        accel: car.accel,
        signed_speed: car.forward_speed,
        speed: car.speed,
        route: car.coord,
        bounds: Some(crate::ai_planner::Bounds::Box {
            center: [0.0; 3],
            extent,
        }),
        path: path.into(),
        node,
        action: None,
        ghost,
        race_over: false,
    }
}

/// The player's driver's path and controller's node as the racers read them
/// ([`player_row`]'s `path` and `node`): with Developer > Streaming > Player
/// tracker `on`, a drag's `lanes`' path at the car's `position` while they
/// hold the car (its controller is the drag's, kind 2, with no node of the
/// tracker's, `drag_lanes::Lanes::path`), else the `tracker`'s; Off, or no
/// tracker made, none, as v74.
pub fn follow(
    on: bool,
    tracker: Option<&Tracker>,
    lanes: Option<&crate::drag_lanes::Lanes>,
    position: [f32; 2],
) -> (Vec<[f32; 3]>, Option<(i32, i32)>) {
    if !on {
        return (Vec::new(), None);
    }
    if let Some(lanes) = lanes {
        return (lanes.path(position), None);
    }
    tracker.map_or((Vec::new(), None), |tracker| {
        (tracker.path().to_vec(), tracker.node())
    })
}

/// A reset's node waiting with its queued placement (ours: the port's reset
/// waits for its destination's physics, where the original's places the car
/// and hands its controller the node in one step, `0x5FBED0`: `0x5F52C0`,
/// then `virtual18` at `0x5FBFFC`). Handed over where the queued reset
/// lands, and only for the place it was queued for, so the next update finds
/// the placed node and the car on it together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handover {
    /// The placement's position.
    pub at: [f32; 2],
    /// The placement's node.
    pub node: (i32, i32),
}

impl Handover {
    /// The queued reset landed the car at `landed`: the node placed in the
    /// `tracker` when that is the place it was queued for. Whether it was.
    pub fn land(self, landed: [f32; 2], tracker: Option<&mut Tracker>) -> bool {
        match tracker {
            Some(tracker) if self.at == landed => {
                tracker.place(self.node);
                true
            }
            _ => false,
        }
    }
}

impl Tracker {
    /// The constructor's `0x411490(1)` (`0x418470`): a tracker with its node
    /// sought where the car stands.
    pub fn new(world: &TrackerWorld, car: &TrackerCar) -> Tracker {
        let mut tracker = Tracker::default();
        tracker.acquire(world, car, true);
        tracker
    }

    /// `K+0xC`: the node, a route and an index.
    pub fn node(&self) -> Option<(i32, i32)> {
        self.route.node
    }

    /// `K+0x10`: the way, true along the route's direction.
    pub fn forward(&self) -> bool {
        self.route.forward
    }

    /// The driver's path (`D+0x10`), what `0x60BE10` gives a racer for the
    /// player's car.
    pub fn path(&self) -> &[[f32; 3]] {
        &self.route.path.nodes
    }

    /// `virtual18` (`0x40A1A0`, its stamps `K+0x54`, `K+0x5C` aside): the
    /// node, as the reset's placement hands it over (`0x5FBFFC`); the way and
    /// the collection are left for the next update to turn and to find the
    /// car off.
    pub fn place(&mut self, node: (i32, i32)) {
        self.route.node = Some(node);
    }

    /// The flip's and `virtual18`'s clear: the collection, and the cache
    /// words' low two bits.
    fn clear(&mut self) {
        reset_collection(&mut self.route.collection);
        for w in &mut self.words {
            *w &= !3;
        }
    }

    /// `0x411490` (`virtual30`).
    pub fn acquire(&mut self, world: &TrackerWorld, car: &TrackerCar, argument: bool) {
        for w in &mut self.words {
            *w &= !3;
        }
        if let Some(node) = self.route.node {
            self.route.node = refine(world.network, &world.race, car, node, self.route.forward);
        }
        if self.route.node.is_none() {
            let base = if argument {
                ACQUIRE_BASE
            } else {
                ACQUIRE_BASE | SELECT_INSIDE
            };
            let select = |flags: u32| match world.index {
                Some(index) => {
                    index.select(world.network, car.position, car.coord, flags, &world.race)
                }
                None => select(
                    world.network,
                    world.order,
                    car.position,
                    car.coord,
                    flags,
                    &world.race,
                    None,
                ),
            };
            self.route.node = select(base | ACQUIRE_STRICT)
                .or_else(|| select(base))
                .map(|(id, k)| (id, k as i32));
        }
    }

    /// `0x41D0E0`: a valid entry not kept (bit 2) stays only while the
    /// collection holds an element on its connection's raw second end
    /// (`0x5D3F80`, `0x411C80`).
    fn cache_cleanup(&mut self, endpoints: &[[i16; 2]]) {
        let elements = &self.route.collection.elements;
        let present: Vec<u32> = self
            .words
            .iter()
            .filter(|w| *w & 1 != 0 && *w & 4 == 0)
            .map(|w| (w >> 4) & 0x1FFF)
            .filter(|&id| {
                endpoints.get(id as usize).is_some_and(|&[route, node]| {
                    route >= 0
                        && elements
                            .iter()
                            .any(|e| e.segment == i32::from(route) && e.index == i32::from(node))
                })
            })
            .collect();
        cache_cleanup(&mut self.words, &present);
    }

    /// `0x418620`. Whether a stacked section was taken.
    fn stacked(&mut self, world: &TrackerWorld, car: &TrackerCar) -> bool {
        let network = world.network;
        let wrap = RaceCoord {
            coord: car.coord,
            looped: world.race.looped,
        };
        let along = |end: (i32, usize)| {
            let n = &network[&end.0].nodes[end.1];
            let s = scale();
            (c(car.position[0]) - c(n.xy[0])) * (f64::from(n.direction[0]) * s)
                + (c(car.position[1]) - c(n.xy[1])) * (f64::from(n.direction[1]) * s)
        };
        let tangent = |end: (i32, usize)| {
            let n = &network[&end.0].nodes[end.1];
            [
                (f64::from(n.direction[0]) * scale()) as f32,
                (f64::from(n.direction[1]) * scale()) as f32,
            ]
        };
        let mut best = 0.0f32;
        let mut chosen = None;
        for stack in world.stacks {
            // The coordinate's window before the ends are looked up (ours:
            // the original looks them up first; nothing else differs, and
            // free roam's coordinates are all 0, so none is near).
            let mut d = wrap.wrap(c(car.coord) - c(stack.coord));
            if world.race.backward {
                d = -d;
            }
            if !(d > 0.0 && d < c(STACK_REACH)) {
                continue;
            }
            let (Some(first), Some(second)) = (
                Stack::end(network, stack.first),
                Stack::end(network, stack.second),
            ) else {
                continue;
            };
            let behind = along(first) < 0.0 && along(second) < 0.0;
            if !(behind && car.forward_speed > STACK_SPEED) {
                continue;
            }
            let u = unit2([car.velocity[0], car.velocity[1]]);
            let ts = tangent(second);
            let second_dot = (c(u[1]) * c(ts[1]) + c(u[0]) * c(ts[0])) as f32;
            let tf = tangent(first);
            let first_dot = c(u[1]) * c(tf[1]) + c(u[0]) * c(tf[0]);
            if first_dot > c(best) {
                best = first_dot as f32;
                chosen = Some(first);
            }
            if second_dot > best {
                best = second_dot;
                chosen = Some(second);
            }
        }
        let Some((route, _)) = chosen else {
            return false;
        };
        if self.route.node.map(|(id, _)| id) == Some(route) {
            return false;
        }
        let segment = &network[&route];
        let Some(k) = nearest_node(segment, car.position, STACK_SEARCH, NODE_AHEAD) else {
            return false;
        };
        let n = &segment.nodes[k];
        if !(outside_across(n, [car.position[0], car.position[1]]) < 0.0) {
            return false;
        }
        if !((f64::from(n.height) / 8.0 - c(car.position[2])).abs() <= c(STACK_HEIGHT)) {
            return false;
        }
        // `virtual18` (`0x40A1A0`): the node, its stamps aside.
        self.route.node = Some((route, k as i32));
        self.clear();
        true
    }

    /// `0x42A190`. Whether the node was sought again.
    fn context(&mut self, world: &TrackerWorld, car: &TrackerCar) -> bool {
        // `0x4116A0`: the lane, 0 (see the module's header).
        let lane = 0;
        let mut selected = None;
        if !self.route.collection.elements.is_empty() {
            if let Some((index, coord, lateral)) =
                project(&self.route.collection, car.position, lane)
            {
                let elements = &self.route.collection.elements;
                let first = c(elements[0].coord) - c(BEHIND_FIRST);
                let last = c(elements[elements.len() - 1].coord);
                let e = &elements[index];
                if first <= c(coord)
                    && c(coord) <= last
                    && clearance(e, lateral, lane) <= c(car.half_width)
                {
                    // `0x4120C0`'s flips at each crossed connection's bit 23
                    // (`virtual48`, `0x411720`) are overwritten by the
                    // element's own way (`virtual4`).
                    self.route.node = Some((e.segment, e.index));
                    self.route.forward = !e.reverse;
                    selected = Some(index);
                }
            }
        }
        let sought = selected.is_none();
        if sought {
            self.acquire(world, car, true);
            reset_collection(&mut self.route.collection);
        }
        let Some(node) = self.route.node else {
            reset_collection(&mut self.route.collection);
            return sought;
        };
        let input = RefreshInput {
            network: world.network,
            intersections: world.intersections,
            car: car.position,
            lane,
            selected,
            node,
            reverse: !self.route.forward,
            distance: reach(car.speed),
            modes: world.modes,
            // `virtual28` (`0x404800`): nothing kept behind.
            keep_behind: false,
            decay_override: false,
            tuning: world.collection,
        };
        let mut policy = HumanPolicy {
            words: &mut self.words,
            overflow: &mut self.overflow,
        };
        refresh_collection(&mut self.route, &input, &mut policy);
        sought
    }

    /// `0x42CAA0`'s path, from a fresh one (its local path zeroed, `0x41D160`).
    fn plan(&mut self, car: &TrackerCar, dt: f32) {
        let mut path = Path::default();
        let straight = !(car.forward_speed >= ROAD_SPEED);
        if self.route.collection.elements.is_empty() {
            let name = if straight { 0x42_5910 } else { 0x42_59C0 };
            path.nodes = act::wrapper(name, &car.predicted()).unwrap_or_default();
        } else {
            let lane = 0;
            let lateral = project(&self.route.collection, car.position, lane)
                .map_or(0.0, |(_, _, lateral)| lateral);
            let rate = if self.lateral_node == self.route.node {
                if c(dt) > c(RATE_DT) {
                    (c(lateral) - c(self.lateral)) / c(dt)
                } else {
                    0.0
                }
            } else {
                c(self.lateral_rate)
            };
            self.lateral_node = self.route.node;
            self.lateral = lateral;
            self.lateral_rate =
                (c(RATE_BLEND) * rate + (1.0 - c(RATE_BLEND)) * c(self.lateral_rate)) as f32;
            if straight {
                path.nodes = act::wrapper(0x42_5910, &car.predicted()).unwrap_or_default();
            } else {
                // `0x4221F0`: `0x41D160(0, 0)`, then `0x41E860` at the
                // car's lateral toward itself at no rate.
                along_road(
                    &mut path,
                    &self.route.collection,
                    lane,
                    lateral,
                    lateral,
                    0.0,
                    &car.path_car(),
                );
            }
        }
        if path.meta.len() < path.nodes.len() {
            path.meta.resize(
                path.nodes.len(),
                PathMeta {
                    segment: -1,
                    index: -1,
                    lane: -1,
                },
            );
        }
        self.route.path = path;
    }

    /// `0x42CAA0`, one frame of `dt` seconds.
    pub fn update(&mut self, world: &TrackerWorld, car: &TrackerCar, dt: f32) -> Changes {
        let mut changes = Changes {
            was: self.route.node,
            ..Changes::default()
        };
        if flips(world.network, self.route.node, self.route.forward, car) {
            self.clear();
            self.route.forward = !self.route.forward;
            changes.flipped = true;
        }
        self.cache_cleanup(world.endpoints);
        changes.stacked = self.stacked(world, car);
        changes.sought = self.context(world, car);
        self.plan(car, dt);
        changes
    }
}

/// `0x783C50`, `0x783C4C`, `0x783C48`: the GPS's collection runs this far
/// past the car's speed's reach.
pub const GPS_BASE: f32 = 30.0;
pub const GPS_LEAST: f32 = 100.0;
pub const GPS_GAIN: f32 = 1.5;

/// The GPS's collection's reach (`0x42A360`): 30 m plus the speed times 1.5,
/// at least 100 m, stored `f32`.
pub fn gps_reach(speed: f32) -> f32 {
    let scaled = (c(speed) * c(GPS_GAIN)) as f32;
    let scaled = if scaled <= GPS_LEAST {
        GPS_LEAST
    } else {
        scaled
    };
    (c(GPS_BASE) + c(scaled)) as f32
}

/// The GPS's way (`0x42A360`'s fields of the human's controller): its state
/// (`K+0x3E4`), the route's node where the car was found and the way it is
/// travelled there (`K+0x3E8`, `K+0x3EC`), the place picked (`K+0x400`) and
/// the second collection (`K+0x4B0`, its mode `+0xAC` 1, set at
/// construction, `0x4266D0`), with the arrow's point last drawn (the HUD's
/// `+0x120`, `0x5F3CB0`).
#[derive(Clone, Debug, PartialEq)]
pub struct GpsWay {
    /// 0 none; 1 laid (`0x42A360`'s end); 2 a place picked, not yet laid
    /// (I); 3 no route to replay (I: the original's state the search sets;
    /// the port's guidance holds no route while it searches).
    pub state: u8,
    pub way: Option<(i32, i32)>,
    pub forward: bool,
    pub target: [f32; 3],
    pub route: Route,
    pub arrow: Option<[f32; 3]>,
}

impl Default for GpsWay {
    fn default() -> GpsWay {
        GpsWay {
            state: 0,
            way: None,
            forward: true,
            target: [0.0; 3],
            route: Route {
                ac: 1,
                ..Route::default()
            },
            arrow: None,
        }
    }
}

/// What a frame of the GPS's way did (`0x42A360`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpsStep {
    /// Within 30 m of the place and 4 m of its height: the GPS is cleared
    /// (`0x4131F0`), once, by the caller.
    Arrived,
    /// The car still on its collection; refreshed from its element.
    Kept,
    /// Off it, the route replayed from the car and the collection laid
    /// afresh.
    Laid,
    /// No route to replay, or the car off it: a new search asked
    /// (`0x4188C0`), the collection cleared.
    Request,
}

/// The connections' answers for the GPS's collection (mode 1): the human's
/// `virtual44` (types 2 and 8) first, then the cache (`0x41CFA0`), which in
/// a mode other than 0 answers `virtual64` (`0x418960`, [`gps::Path::takes`]:
/// the route's words) and keeps nothing.
pub struct GpsPolicy<'a> {
    pub words: &'a mut [u32; 16],
    pub overflow: &'a mut u32,
    pub path: &'a crate::gps::Path,
}

impl ConnectionPolicy for GpsPolicy<'_> {
    fn allows(&mut self, connection: &Connection) -> bool {
        matches!(connection.flags & 15, 2 | 8)
    }

    fn decides(&mut self, connection: &Connection, direction: u8, mode: u8) -> bool {
        let typ = connection.flags & 15;
        let takes = self.path.takes(connection.id as u32, connection.flags);
        let result = cached(
            connection.flags,
            connection.id as u32,
            direction,
            mode,
            self.words,
            || u8::from(matches!(typ, 0 | 2 | 8)),
            true,
            u8::from(takes),
            *self.overflow,
            false,
            -1,
        );
        *self.overflow = result.overflow_counter;
        result.value != 0
    }
}

/// The GPS's route as [`Tracker::gps_update`] reads it: what the search
/// found and the roads it was found on (the traffic's network, whose route
/// indices map to the tracker network's ids).
#[derive(Clone, Copy)]
pub struct GpsRoute<'a> {
    pub path: &'a crate::gps::Path,
    pub roads: &'a crate::traffic_lanes::Network,
}

impl Tracker {
    /// `0x42A360`, the GPS's way, run in `0x42CAA0` after the context and
    /// before the path (the path reads only the first collection, so the
    /// caller runs it straight after [`Tracker::update`]): toward `target`
    /// with the guidance's `route` (none while it searches). Not run where
    /// the tracker is not (a drag, a reset waiting): the guidance keeps
    /// [`crate::gps::ahead`] then.
    pub fn gps_update(
        &mut self,
        world: &TrackerWorld,
        car: &TrackerCar,
        route: Option<GpsRoute>,
        target: [f32; 3],
    ) -> GpsStep {
        let gps = &mut self.gps;
        if gps.state == 0 || gps.target != target {
            // A place picked (I: the original's request sets the state).
            *gps = GpsWay {
                state: 2,
                target,
                ..GpsWay::default()
            };
        }
        if route.is_none() {
            gps.state = 3;
        }
        // Arrival, strictly under 30 m across and 4 m of height
        // (`0x783C54`, `0x783C58`).
        let dx = c(car.position[0]) - c(target[0]);
        let dy = c(car.position[1]) - c(target[1]);
        if (dx * dx + dy * dy).sqrt() < c(crate::gps::ARRIVAL)
            && (c(car.position[2]) - c(target[2])).abs() < c(crate::gps::ARRIVAL_HEIGHT)
        {
            gps.state = 0;
            gps.way = None;
            return GpsStep::Arrived;
        }
        // `0x4116A0`: the lane, 0 (the module's header).
        let lane = 0;
        let mut selected = None;
        let mut step = GpsStep::Kept;
        if gps.state == 3 {
            gps.way = None;
        } else {
            if !gps.route.collection.elements.is_empty() {
                if let Some((index, coord, lateral)) =
                    project(&gps.route.collection, car.position, lane)
                {
                    let elements = &gps.route.collection.elements;
                    let first = c(elements[0].coord) - c(BEHIND_FIRST);
                    let last = c(elements[elements.len() - 1].coord);
                    if first <= c(coord)
                        && c(coord) <= last
                        && clearance(&elements[index], lateral, lane) <= c(car.half_width)
                    {
                        selected = Some(index);
                    }
                }
            }
            if selected.is_none() {
                // `0x41AF90`, then `0x411BE0`.
                step = GpsStep::Laid;
                gps.way = None;
                if let Some(route) = route {
                    if let Some((at, forward)) =
                        route
                            .path
                            .replay(route.roads, target, [car.position[0], car.position[1]])
                    {
                        let id = route.roads.routes.get(at.route).map(|r| i32::from(r.id));
                        gps.way = id
                            .filter(|id| world.network.contains_key(id))
                            .map(|id| (id, at.point as i32));
                        gps.forward = forward;
                    }
                }
                reset_collection(&mut gps.route.collection);
            }
        }
        let (Some(node), Some(route)) = (gps.way, route) else {
            // `0x4188C0`, `0x411BE0`.
            reset_collection(&mut gps.route.collection);
            return GpsStep::Request;
        };
        let input = RefreshInput {
            network: world.network,
            intersections: world.intersections,
            car: car.position,
            lane,
            selected,
            node,
            reverse: !gps.forward,
            distance: gps_reach(car.speed),
            modes: world.modes,
            keep_behind: false,
            decay_override: false,
            tuning: world.collection,
        };
        let mut policy = GpsPolicy {
            words: &mut self.words,
            overflow: &mut self.overflow,
            path: route.path,
        };
        refresh_collection(&mut gps.route, &input, &mut policy);
        // `0x40F150` (I: a list's words cleared, its owner not traced).
        gps.state = 1;
        step
    }

    /// `0x5F3CB0`, the arrow's point: while the way is laid or picked
    /// (states 1 and 2), the car's coordinate on the GPS's collection plus
    /// `look` (`gps::look_ahead`, `0x40A2A0`), the point there between the
    /// elements about it (`0x419D20`, below); when none is found, the point
    /// last drawn. In another state, none.
    pub fn gps_arrow(&mut self, car: [f32; 3], look: f32) -> Option<[f32; 3]> {
        let gps = &mut self.gps;
        if !matches!(gps.state, 1 | 2) {
            gps.arrow = None;
            return None;
        }
        let collection = &gps.route.collection;
        if let Some((index, coord, _)) = project(collection, car, 0) {
            let at = (c(look) + c(coord)) as f32;
            if let Some(point) = point_at(&collection.elements, at, index) {
                gps.arrow = Some(point);
            }
        }
        gps.arrow
    }
}

/// `0x419D20` at lateral 0 on the centre (lane -1): from `start`, the first
/// element at or past `coord` (`0x40AB10`, flag 1); the first itself, its
/// point at `coord`; else the line between the element before's own point
/// and its own, at `coord`'s share between their coordinates. None past
/// the last element.
pub fn point_at(elements: &[Element], coord: f32, start: usize) -> Option<[f32; 3]> {
    let k = (start..elements.len()).find(|&k| !(c(coord) > c(elements[k].coord)))?;
    let e = &elements[k];
    if k == 0 {
        return Some(e.point(coord, 0.0, -1));
    }
    let b = &elements[k - 1];
    let (pa, pb) = (e.point(e.coord, 0.0, -1), b.point(b.coord, 0.0, -1));
    let t = ((c(coord) - c(b.coord)) / (c(e.coord) - c(b.coord))) as f32;
    Some(std::array::from_fn(|i| {
        (c(pb[i]) + (c(pa[i]) - c(pb[i])) * c(t)) as f32
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_collection::Segment;
    use crate::ai_planner::Curve;
    use crate::ai_route::{parse_route_file, RouteFile};

    const ROUTE: i32 = 1;

    /// A straight road along +x: `count` nodes 10 m apart, 5 m each side,
    /// flagged for the human (`0x8000000`) on route 1, a lane its way.
    fn straight(count: usize) -> Network {
        spaced(count, 10)
    }

    /// [`straight`] with its nodes `spacing` metres apart (under 256, the
    /// length's `u16` in 256ths).
    fn spaced(count: usize, spacing: u16) -> Network {
        let mut segment = Segment::default();
        for k in 0..count {
            segment.nodes.push(Node {
                xy: [f32::from(spacing) * k as f32, 0.0],
                flags: 0x0800_0000 | ROUTE as u32,
                length: spacing * 256,
                widths: [5 * 256, 5 * 256],
                direction: [32767, 0],
                speeds: [30; 10],
                ..Node::default()
            });
        }
        let end = f32::from(spacing) * (count - 1) as f32;
        segment.availability = vec![0; 0x8C];
        for (at, v) in [(0x60, 0.0f32), (0x64, 0.0), (0x68, end), (0x6C, 0.0)] {
            segment.availability[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        segment.availability[0x84] = 1;
        let mut network = Network::new();
        network.insert(ROUTE, segment);
        network
    }

    fn tuning() -> CollectionTuning {
        crate::ai_racer::collection_tuning(
            0,
            false,
            Curve {
                min: 0.0,
                reciprocal: 0.01,
                values: vec![3.0, 3.0],
            },
        )
    }

    fn car(x: f32, y: f32, speed: f32) -> TrackerCar {
        TrackerCar {
            position: [x, y, 0.0],
            velocity: [speed, 0.0, 0.0],
            accel: [0.0; 3],
            heading: [1.0, 0.0],
            heading_word: 0,
            forward_speed: speed,
            speed: speed.abs(),
            half_width: 0.9,
            coord: 0.0,
        }
    }

    fn world<'a>(
        network: &'a Network,
        order: &'a [i32],
        tuning: &'a CollectionTuning,
    ) -> TrackerWorld<'a> {
        TrackerWorld {
            network,
            order,
            index: None,
            intersections: &[],
            endpoints: &[],
            stacks: &[],
            collection: tuning,
            modes: RaceModes::default(),
            race: Race::default(),
        }
    }

    /// The executable's constants.
    #[test]
    fn the_constants_are_the_executables() {
        assert_eq!(f64::from(FLIP_DOT), -0.7070000171661377);
        assert_eq!(f64::from(RATE_BLEND), 0.05000000074505806);
        assert_eq!(f64::from(RATE_DT), 9.999999747378752e-05);
        assert_eq!(ACQUIRE_BASE | ACQUIRE_STRICT, 0x2CE0);
    }

    /// `0x40A390`: the way flips at a dot strictly under -0.707 (its `f32`),
    /// not at it nor at -0.706; no node, no flip; backwards, the previous
    /// node's tangent negated.
    #[test]
    fn the_way_flips_strictly_under_the_dot() {
        let network = straight(4);
        let node = Some((ROUTE, 1));
        let at = |dot: f32| {
            let mut car = car(10.0, 0.0, 0.0);
            car.heading = [dot, (1.0 - dot * dot).sqrt()];
            car
        };
        let under = f32::from_bits(FLIP_DOT.to_bits() + 1);
        assert!(under < FLIP_DOT);
        assert!(flips(&network, node, true, &at(under)));
        assert!(!flips(&network, node, true, &at(FLIP_DOT)));
        assert!(!flips(&network, node, true, &at(-0.706)));
        assert!(!flips(&network, None, true, &at(-1.0)));
        // Backwards the tangent is -x: a car facing +x is the other way.
        assert!(flips(&network, node, false, &at(1.0)));
        assert!(!flips(&network, node, false, &at(-1.0)));
    }

    /// `0x40A390`'s switch: at or under 10 mph (`+0x430` times 2.237) the
    /// heading, above it the velocity: 4.4702 m/s is 9.9998 mph, 4.4704 is
    /// 10.0003.
    #[test]
    fn the_heading_stands_for_the_way_to_ten_mph() {
        let network = straight(4);
        let node = Some((ROUTE, 1));
        // Facing along the road, sliding back down it.
        let sliding = |speed: f32| TrackerCar {
            velocity: [-speed, 0.0, 0.0],
            speed,
            ..car(10.0, 0.0, 0.0)
        };
        assert!(c(4.4702f32) * c(MPH) <= 10.0);
        assert!(c(4.4704f32) * c(MPH) > 10.0);
        assert!(!flips(&network, node, true, &sliding(4.4702)));
        assert!(flips(&network, node, true, &sliding(4.4704)));
    }

    /// `0x411490`'s held node: refined to the nearest of its route within
    /// 50 m; kept at a lateral of exactly 5 m outside the road, dropped past
    /// it; none beyond 50 m.
    #[test]
    fn a_held_node_is_refined_within_50_m_and_dropped_past_5() {
        let network = straight(12);
        let race = Race::default();
        let held = (ROUTE, 0);
        // 31 m on, 1 m across: the node at 30 m.
        assert_eq!(
            refine(&network, &race, &car(31.0, 1.0, 0.0), held, true),
            Some((ROUTE, 3))
        );
        // The road's edge is 5 m out: 10 m across is 5 outside, kept;
        // 10.5 m is past.
        assert_eq!(
            refine(&network, &race, &car(31.0, 10.0, 0.0), held, true),
            Some((ROUTE, 3))
        );
        assert_eq!(
            refine(&network, &race, &car(31.0, 10.5, 0.0), held, true),
            None
        );
        // Beyond 50 m of every node: none.
        assert_eq!(
            refine(&network, &race, &car(31.0, 60.0, 0.0), held, true),
            None
        );
        // Backwards the laterals mirror: inside the road still holds.
        assert_eq!(
            refine(&network, &race, &car(31.0, 1.0, 0.0), held, false),
            Some((ROUTE, 3))
        );
    }

    /// `0x411490` with no held node: the strict ask (`0x2CE0`) wants the car
    /// inside a lane road within 100 m and 4 m of height; off the road the
    /// plain ask (`0x420`) still takes the nearest human node. The 100 m is
    /// [`select_near_starts_the_best_at_100_m`]'s.
    #[test]
    fn acquiring_takes_the_strict_ask_then_the_plain() {
        let network = straight(12);
        let order = [ROUTE];
        let race = Race::default();
        let strict = ACQUIRE_BASE | ACQUIRE_STRICT;
        let p = |x: f32, y: f32, z: f32| [x, y, z];
        assert_eq!(
            select(
                &network,
                &order,
                p(34.0, 1.0, 0.0),
                0.0,
                strict,
                &race,
                None
            ),
            Some((ROUTE, 3))
        );
        // Off the road (`0x40`) or 4 m too high (`0x2000`): refused by the
        // strict ask.
        for q in [p(34.0, 7.0, 0.0), p(34.0, 1.0, 4.0)] {
            assert_eq!(
                select(&network, &order, q, 0.0, strict, &race, None),
                None,
                "{q:?}"
            );
        }
        assert_eq!(
            select(
                &network,
                &order,
                p(34.0, 1.0, 3.9),
                0.0,
                strict,
                &race,
                None
            ),
            Some((ROUTE, 3))
        );
        // A route with no lane is refused by `0x80`, taken by `0x100`.
        let mut bare = network.clone();
        bare.get_mut(&ROUTE).unwrap().availability[0x84] = 0;
        assert_eq!(
            select(&bare, &order, p(34.0, 1.0, 0.0), 0.0, strict, &race, None),
            None
        );
        assert_eq!(
            select(
                &bare,
                &order,
                p(34.0, 1.0, 0.0),
                0.0,
                SELECT_NO_LANES,
                &race,
                None
            ),
            Some((ROUTE, 3))
        );
        let tuning = tuning();
        let world = world(&network, &order, &tuning);
        let mut tracker = Tracker::default();
        tracker.acquire(&world, &car(34.0, 7.0, 0.0), true);
        assert_eq!(tracker.node(), Some((ROUTE, 3)));
        // Argument 0 adds `0x40` to both asks: off the road, none.
        let mut tracker = Tracker::default();
        tracker.acquire(&world, &car(34.0, 7.0, 0.0), false);
        assert_eq!(tracker.node(), None);
    }

    /// The index's search (ours) gives the node the whole search gives, on
    /// free roam's roads and a race's, on the road, beside it and far from
    /// any, for each of the asks and each of the race's metrics.
    #[test]
    fn the_index_finds_the_node_the_whole_search_finds() {
        let mut seed = 0x2545_F491u32;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed) / f64::from(u32::MAX)
        };
        for (region, name) in [
            ("A", "RoutesFreeRoam.bin"),
            ("A", "Routes4001F.bin"),
            ("A", "Routes4014F.bin"),
        ] {
            let Some(file) = route_file(region, name) else {
                continue;
            };
            let network = &file.network;
            let order: Vec<i32> = network.keys().copied().collect();
            let index = RouteIndex::new(network, &order);
            assert!(index.holds, "{name}: a node outside its route's bounds");
            let nodes: Vec<&Node> = network.values().flat_map(|s| &s.nodes).collect();
            let races = [
                Race::default(),
                Race {
                    route: true,
                    looped: None,
                    backward: false,
                },
                Race {
                    route: true,
                    looped: Some(3000.0),
                    backward: true,
                },
            ];
            let (mut whole, mut near) = (0u128, 0u128);
            let (mut found, mut asks) = (0usize, 0usize);
            for turn in 0..3000 {
                let n = nodes[(random() * (nodes.len() - 1) as f64) as usize];
                let off = [0.0, 6.0, 60.0, 900.0][turn % 4];
                let mut p = node_position(n);
                p[0] += ((random() - 0.5) * off) as f32;
                p[1] += ((random() - 0.5) * off) as f32;
                p[2] += ((random() - 0.5) * 12.0) as f32;
                let race = &races[turn % races.len()];
                let coord = n.coord + ((random() - 0.5) * 400.0) as f32;
                for flags in [
                    ACQUIRE_BASE | ACQUIRE_STRICT,
                    ACQUIRE_BASE,
                    ACQUIRE_BASE | SELECT_INSIDE,
                    0,
                ] {
                    let started = std::time::Instant::now();
                    let all = select(network, &order, p, coord, flags, race, None);
                    whole += started.elapsed().as_nanos();
                    let started = std::time::Instant::now();
                    let by_index = index.select(network, p, coord, flags, race);
                    near += started.elapsed().as_nanos();
                    assert_eq!(by_index, all, "{name} {p:?} {flags:#x}");
                    asks += 1;
                    found += usize::from(all.is_some());
                }
            }
            assert!(found > asks / 2 && found < asks, "{found} of {asks}");
            eprintln!(
                "{name}: {} routes, {} nodes; an ask {:.1} us whole, {:.1} us by the index",
                order.len(),
                nodes.len(),
                whole as f64 / asks as f64 / 1000.0,
                near as f64 / asks as f64 / 1000.0
            );
        }
        // A car beside the roads all along, its node sought every frame:
        // the whole update with and without the index.
        let Some(file) = route_file("A", "RoutesFreeRoam.bin") else {
            return;
        };
        let order: Vec<i32> = file.network.keys().copied().collect();
        let index = RouteIndex::new(&file.network, &order);
        let tuning = tuning();
        let world = |index| TrackerWorld {
            index,
            intersections: &file.intersections,
            endpoints: &file.endpoints,
            stacks: &file.stacks,
            ..world(&file.network, &order, &tuning)
        };
        let (plain, indexed) = (world(None), world(Some(&index)));
        let at = |k: usize| car(300.0 + k as f32 * 0.7, -900.0 + k as f32 * 0.4, 20.0);
        let mut trackers = [Tracker::new(&plain, &at(0)), Tracker::new(&indexed, &at(0))];
        let mut took = [0u128; 2];
        let mut sought = 0usize;
        for k in 1..1500 {
            let mut changes = Vec::new();
            for (tracker, (world, took)) in trackers
                .iter_mut()
                .zip([&plain, &indexed].into_iter().zip(&mut took))
            {
                let started = std::time::Instant::now();
                changes.push(tracker.update(world, &at(k), 1.0 / 30.0));
                *took += started.elapsed().as_nanos();
            }
            assert_eq!(trackers[0].node(), trackers[1].node(), "{k}");
            assert_eq!(trackers[0].forward(), trackers[1].forward(), "{k}");
            assert_eq!(trackers[0].path(), trackers[1].path(), "{k}");
            sought += usize::from(changes[0].sought);
        }
        assert!(sought > 100, "{sought}");
        eprintln!(
            "an update {:.1} us whole, {:.1} us by the index, {sought} of 1499 sought",
            took[0] as f64 / 1499.0e3,
            took[1] as f64 / 1499.0e3
        );
    }

    /// `0x40F180`'s `0x800` (`0x40F1C5`): the best starts at 100 m
    /// (`0x42C80000`), else 999,999 (`0x497423F0`). On a road of nodes 250 m
    /// apart a car can stand inside a node's road, level with it, and more
    /// than 100 m from every node: every other test of the strict ask passes,
    /// so only `0x800` refuses it.
    #[test]
    fn select_near_starts_the_best_at_100_m() {
        let network = spaced(3, 250);
        let order = [ROUTE];
        let race = Race::default();
        let strict = ACQUIRE_BASE | ACQUIRE_STRICT;
        let loose = strict & !SELECT_NEAR;
        let select = |q: [f32; 3], flags: u32| select(&network, &order, q, 0.0, flags, &race, None);
        // 120 m on, a metre across: inside node 0's road, 120 m from it and
        // 130 m from node 1.
        let far = [120.0, 1.0, 0.0];
        assert_eq!(select(far, strict), None);
        assert_eq!(select(far, loose), Some((ROUTE, 0)));
        assert_eq!(select(far, SELECT_NEAR), None);
        assert_eq!(select(far, 0), Some((ROUTE, 0)));
        // Strictly under the best: 99.005 m taken, exactly 100 m refused.
        assert_eq!(select([99.0, 1.0, 0.0], strict), Some((ROUTE, 0)));
        assert_eq!(select([100.0, 0.0, 0.0], strict), None);
        assert_eq!(select([100.0, 0.0, 0.0], loose), Some((ROUTE, 0)));
        // `0x411490`'s plain ask, with no `0x800`, still takes it.
        let tuning = tuning();
        let world = world(&network, &order, &tuning);
        let mut tracker = Tracker::default();
        tracker.acquire(&world, &car(120.0, 1.0, 0.0), true);
        assert_eq!(tracker.node(), Some((ROUTE, 0)));
    }

    /// `0x40F180` and `0x5E2E40` with `0x20` on an active race route: two
    /// roads stacked one over the other, a metre apart in height, the upper
    /// 500 m further along the race. The race metric (`0x5D8B00`) takes the
    /// road whose race coordinate is the car's; with no race route the
    /// nearer by distance.
    #[test]
    fn the_race_metric_takes_the_races_own_level() {
        let mut network = straight(12);
        let mut upper = network[&ROUTE].clone();
        for (k, n) in upper.nodes.iter_mut().enumerate() {
            n.height = 8;
            n.flags = 0x0800_0000 | 2;
            n.coord = 500.0 + 10.0 * k as f32;
        }
        for (k, n) in network
            .get_mut(&ROUTE)
            .unwrap()
            .nodes
            .iter_mut()
            .enumerate()
        {
            n.coord = 10.0 * k as f32;
        }
        network.insert(2, upper);
        let order = [2, ROUTE];
        let race = Race {
            route: true,
            ..Race::default()
        };
        // The car on the upper road's height, at the lower road's race
        // coordinate.
        let p = [31.0, 0.0, 1.0];
        assert_eq!(
            select(&network, &order, p, 30.0, ACQUIRE_BASE, &race, None),
            Some((ROUTE, 3))
        );
        assert_eq!(
            select(
                &network,
                &order,
                p,
                30.0,
                ACQUIRE_BASE,
                &Race::default(),
                None
            ),
            Some((2, 3))
        );
        // Without `0x20` the race route does not matter.
        assert_eq!(
            select(&network, &order, p, 30.0, SELECT_HUMAN, &race, None),
            Some((2, 3))
        );
        // A refine by the race metric stays on the race's road.
        let car = TrackerCar {
            position: p,
            coord: 30.0,
            ..car(0.0, 0.0, 0.0)
        };
        assert_eq!(
            refine(&network, &race, &car, (ROUTE, 0), true),
            Some((ROUTE, 3))
        );
        assert_eq!(refine(&network, &race, &car, (2, 0), true), None);
    }

    /// `0x40F180`'s flags `0x1020` against `car_reset::replacement`, the
    /// reset's own port of the same case, over free roam's routes (no race
    /// route, so `0x20` is the distance): the same node at every place and
    /// wall, the line (`0x5E7ED0`) and the 1.5 m sphere (`0x5E8110`) each
    /// refusing nodes and changing the choice.
    #[test]
    fn the_selectors_reset_case_is_car_resets() {
        let Some(file) = route_file("A", "RoutesFreeRoam.bin") else {
            return;
        };
        use std::cell::Cell;
        // Walls about the place: a line from a node farther than `line` is
        // blocked, and a sphere whose centre lies within its radius of the
        // ring of radius `ring`.
        struct Ring {
            centre: [f32; 3],
            line: f32,
            ring: f32,
            spheres: Cell<u32>,
        }
        impl Walls for Ring {
            fn line_blocked(&self, from: [f32; 3], to: [f32; 3]) -> bool {
                (from[0] - to[0]).hypot(from[1] - to[1]) > self.line
            }
            fn sphere_blocked(&self, at: [f32; 3], radius: f32) -> bool {
                let out = (at[0] - self.centre[0]).hypot(at[1] - self.centre[1]);
                let blocked = (out - self.ring).abs() < radius;
                self.spheres.set(self.spheres.get() + u32::from(blocked));
                blocked
            }
        }
        let network = &file.network;
        let order: Vec<i32> = network.keys().copied().collect();
        let race = Race::default();
        let (mut compared, mut spheres, mut by_line, mut by_sphere) = (0, 0, 0, 0);
        for (id, segment) in network.iter().step_by(37) {
            let n = segment.nodes[segment.nodes.len() / 2];
            for (dx, dy) in [(3.0, 2.0), (-25.0, 14.0), (60.0, -80.0)] {
                let at = [n.xy[0] + dx, n.xy[1] + dy, f32::from(n.height) / 8.0];
                let walls = |line: f32, ring: f32| Ring {
                    centre: at,
                    line,
                    ring,
                    spheres: Cell::new(0),
                };
                let open = crate::car_reset::replacement(network, at, &walls(1.0e9, -1.0e9));
                // The sphere's ring through the open choice's node, so the
                // sphere refuses it where its metric is under 90.
                let ring = open.map_or(-1.0e9, |(id, k)| {
                    let p = node_position(&network[&id].nodes[k]);
                    (p[0] - at[0]).hypot(p[1] - at[1])
                });
                for (line, ring) in [(1.0e9, -1.0e9), (20.0, -1.0e9), (1.0e9, ring), (20.0, ring)] {
                    let (mine_walls, reset_walls) = (walls(line, ring), walls(line, ring));
                    let mine = select(network, &order, at, 0.0, 0x1020, &race, Some(&mine_walls));
                    let reset = crate::car_reset::replacement(network, at, &reset_walls);
                    assert_eq!(mine, reset, "route {id} {at:?} line {line} ring {ring}");
                    assert_eq!(
                        mine_walls.spheres.get(),
                        reset_walls.spheres.get(),
                        "route {id} {at:?} line {line} ring {ring}"
                    );
                    spheres += mine_walls.spheres.get();
                    if mine != open {
                        if ring < 0.0 {
                            by_line += 1;
                        } else if line > 1.0e8 {
                            by_sphere += 1;
                        }
                    }
                    compared += 1;
                }
            }
        }
        assert!(compared > 50, "{compared}");
        assert!(
            spheres > 0 && by_sphere > 0 && by_line > 0,
            "{spheres} {by_sphere} {by_line}"
        );
    }

    /// The reach and the straight path's horizon: `max(125, 2 v)`.
    #[test]
    fn the_reach_is_twice_the_speed_from_125() {
        assert_eq!(reach(0.0), 125.0);
        assert_eq!(reach(62.5), 125.0);
        assert_eq!(reach(70.0), 140.0);
        assert_eq!(reach(-80.0), 125.0);
    }

    /// The path's three branches: with no collection, five straight points
    /// along the velocity under 10 m/s and the inertial path from 10 m/s;
    /// with one, the straight path under 10 m/s and from 10 m/s one point an
    /// element along the road at the car's lateral, at most 20.
    #[test]
    fn the_path_takes_its_three_branches() {
        let tuning = tuning();
        let order = [ROUTE];
        // No route at all: no node, no collection.
        let empty = Network::new();
        let world = world(&empty, &order, &tuning);
        let mut tracker = Tracker::default();
        tracker.update(&world, &car(0.0, 0.0, 5.0), 1.0 / 60.0);
        assert!(tracker.route.collection.elements.is_empty());
        let path = tracker.path().to_vec();
        assert_eq!(path.len(), 5);
        // `0x420A60`'s spacing is the horizon (125 m) times 0.2.
        for (k, p) in path.iter().enumerate() {
            assert!((p[0] - 25.0 * k as f32).abs() < 1e-3, "{path:?}");
            assert_eq!(p[1], 0.0);
        }
        assert_eq!(tracker.route.path.meta.len(), 5);
        let mut fast = car(0.0, 0.0, 30.0);
        fast.accel = [0.0, 3.0, 0.0];
        tracker.update(&world, &fast, 1.0 / 60.0);
        let inertial = tracker.path().to_vec();
        // 0.1 s apart and curving toward +y.
        assert!(inertial.len() >= 15, "{inertial:?}");
        assert!((inertial[0][0] - 3.0).abs() < 1e-3, "{inertial:?}");
        assert!(inertial.last().unwrap()[1] > 0.0);

        // A long straight road: the collection reaches 125 m.
        let network = straight(40);
        let world = self::world(&network, &order, &tuning);
        let slow = car(21.0, 1.0, 5.0);
        let mut tracker = Tracker::new(&world, &slow);
        assert_eq!(tracker.node(), Some((ROUTE, 2)));
        tracker.update(&world, &slow, 1.0 / 60.0);
        assert!(tracker.route.collection.elements.len() >= 12);
        assert_eq!(tracker.path().len(), 5);
        assert!((tracker.path()[1][0] - 46.0).abs() < 1e-3);
        let quick = car(21.0, 1.0, 20.0);
        tracker.update(&world, &quick, 1.0 / 60.0);
        let road = tracker.path().to_vec();
        assert!(!road.is_empty() && road.len() <= 20, "{road:?}");
        // One point an element ahead of the car, on its lateral.
        for (k, p) in road.iter().enumerate() {
            assert!(p[0] > 21.0, "{road:?}");
            assert!((p[1] - 1.0).abs() < 1e-3, "{road:?}");
            if k > 0 {
                assert!((p[0] - road[k - 1][0] - 10.0).abs() < 1e-3, "{road:?}");
            }
        }
        assert_eq!(tracker.route.path.meta[0].segment, ROUTE);
    }

    /// `0x41E860` on a road longer than the path: at most 20 points; the
    /// lateral clamped into the lane's bounds; a rate walks it toward the
    /// target by the element's length.
    #[test]
    fn along_the_road_is_twenty_points_at_most() {
        let network = straight(60);
        let tuning = tuning();
        let order = [ROUTE];
        let world = world(&network, &order, &tuning);
        // 120 m/s reaches 240 m: 25 elements of 10 m.
        let fast = car(1.0, 0.0, 120.0);
        let mut tracker = Tracker::new(&world, &fast);
        tracker.update(&world, &fast, 1.0 / 60.0);
        let collection = &tracker.route.collection;
        assert!(
            collection.elements.len() > 20,
            "{}",
            collection.elements.len()
        );
        assert_eq!(tracker.path().len(), 20);
        let path_car = fast.path_car();
        // 9 m across a 5 m road (a lateral is positive to the road's right,
        // -y here): each point at the edge.
        let mut path = Path::default();
        along_road(&mut path, collection, 0, 9.0, 9.0, 0.0, &path_car);
        assert_eq!(path.nodes.len(), 20);
        assert!(path.nodes.iter().all(|p| (p[1] + 5.0).abs() < 1e-3));
        // From the edge toward the centre a metre an element (0.1 of 10 m);
        // the car's own element, a metre behind it, is not offered
        // (`0x404CD0`'s first gate), the lateral stepping on regardless.
        let mut path = Path::default();
        along_road(&mut path, collection, 0, 5.0, 0.0, 0.1, &path_car);
        assert!((path.nodes[0][0] - 10.0).abs() < 1e-3);
        let ys: Vec<f32> = path.nodes.iter().take(7).map(|p| p[1]).collect();
        for (k, y) in ys.iter().enumerate() {
            let want = -(4.0 - k as f32).max(0.0);
            assert!((y - want).abs() < 1e-3, "{ys:?}");
        }
    }

    /// The tracker on free roam's own roads: a car on a human node finds it,
    /// keeps it while it drives along, and its path rides ahead of it on the
    /// road. Turned round, the way flips.
    #[test]
    fn the_tracker_follows_free_roams_roads() {
        let Some(file) = route_file("A", "RoutesFreeRoam.bin") else {
            return;
        };
        let network = &file.network;
        let order: Vec<i32> = network.keys().copied().collect();
        let tuning = tuning();
        let world = TrackerWorld {
            network,
            order: &order,
            index: None,
            intersections: &file.intersections,
            endpoints: &file.endpoints,
            stacks: &file.stacks,
            collection: &tuning,
            modes: RaceModes::default(),
            race: Race::default(),
        };
        // The longest route's middle human node.
        let (&id, segment) = network
            .iter()
            .filter(|(_, s)| s.nodes.iter().any(|n| n.flags & 0x0800_0000 != 0))
            .max_by_key(|(_, s)| s.nodes.len())
            .unwrap();
        let k = segment
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.flags & 0x0800_0000 != 0)
            .map(|(k, _)| k)
            .nth(segment.nodes.len() / 4)
            .unwrap_or(0);
        let n = segment.nodes[k];
        let t = travel(network, (id, k as i32), true).unwrap();
        let heading = [t[0], t[1]];
        let at = |p: [f32; 3], speed: f32| TrackerCar {
            position: p,
            velocity: [t[0] * speed, t[1] * speed, 0.0],
            accel: [0.0; 3],
            heading,
            heading_word: crate::ai_planner::heading16(t[0], t[1]),
            forward_speed: speed,
            speed,
            half_width: 0.9,
            coord: 0.0,
        };
        let start = node_position(&n);
        let mut tracker = Tracker::new(&world, &at(start, 0.0));
        assert!(tracker.node().is_some());
        let mut p = start;
        let speed = 20.0;
        for _ in 0..60 {
            tracker.update(&world, &at(p, speed), 1.0 / 30.0);
            for j in 0..2 {
                p[j] += [t[0], t[1]][j] * speed / 30.0;
            }
        }
        assert!(tracker.forward());
        assert!(!tracker.route.collection.elements.is_empty());
        let path = tracker.path();
        assert!(!path.is_empty() && path.len() <= 20);
        // Ahead of the car.
        assert!(path
            .iter()
            .all(|q| (q[0] - p[0]) * t[0] + (q[1] - p[1]) * t[1] > 0.0));
        // Turned round and driving back: the way flips once.
        let back = TrackerCar {
            velocity: [-t[0] * speed, -t[1] * speed, 0.0],
            heading: [-heading[0], -heading[1]],
            ..at(p, speed)
        };
        let changes = tracker.update(&world, &back, 1.0 / 30.0);
        assert!(changes.flipped);
        assert!(!tracker.forward());
        let changes = tracker.update(&world, &back, 1.0 / 30.0);
        assert!(!changes.flipped);
    }

    /// A race's own file (`Routes4001F.bin`, the race route active): the
    /// human's nodes are there, the tracker takes one by the race metric
    /// where the car stands on the driving line, and its path runs ahead
    /// along the road as in free roam.
    #[test]
    fn the_tracker_follows_a_races_roads() {
        let Some(file) = route_file("A", "Routes4001F.bin") else {
            return;
        };
        let network = &file.network;
        let order: Vec<i32> = network.keys().copied().collect();
        let tuning = tuning();
        let world = TrackerWorld {
            network,
            order: &order,
            index: None,
            intersections: &file.intersections,
            endpoints: &file.endpoints,
            stacks: &file.stacks,
            collection: &tuning,
            modes: RaceModes::default(),
            race: Race {
                route: true,
                looped: None,
                backward: false,
            },
        };
        let human = |n: &Node| n.flags & 0x0800_0000 != 0;
        let count: usize = network
            .values()
            .map(|s| s.nodes.iter().filter(|n| human(n)).count())
            .sum();
        assert!(count > 0, "no human node in the race's file");
        let (&id, segment) = network
            .iter()
            .filter(|(_, s)| s.nodes.iter().filter(|n| human(n)).count() > 8)
            .max_by_key(|(_, s)| s.nodes.len())
            .unwrap();
        let k = (0..segment.nodes.len())
            .filter(|&k| human(&segment.nodes[k]))
            .nth(4)
            .unwrap();
        let n = segment.nodes[k];
        let t = travel(network, (id, k as i32), true).unwrap();
        let car = TrackerCar {
            position: node_position(&n),
            velocity: [t[0] * 20.0, t[1] * 20.0, 0.0],
            accel: [0.0; 3],
            heading: t,
            heading_word: crate::ai_planner::heading16(t[0], t[1]),
            forward_speed: 20.0,
            speed: 20.0,
            half_width: 0.9,
            coord: n.coord,
        };
        let mut tracker = Tracker::new(&world, &car);
        assert!(tracker.node().is_some());
        tracker.update(&world, &car, 1.0 / 30.0);
        let path = tracker.path();
        assert!(!path.is_empty() && path.len() <= 20, "{path:?}");
        let p = car.position;
        assert!(path
            .iter()
            .all(|q| (q[0] - p[0]) * t[0] + (q[1] - p[1]) * t[1] > 0.0));
    }

    /// `0x418620` on a race's file: a car past a stacked connection, behind
    /// both its ends and driving along one, is put on that end's route when
    /// its node is elsewhere; free roam's file (no race coordinates) never.
    #[test]
    fn a_stacked_section_is_taken_on_a_race_route() {
        let Some(file) = route_file("A", "Routes4001F.bin") else {
            return;
        };
        let network = &file.network;
        let order: Vec<i32> = network.keys().copied().collect();
        let tuning = tuning();
        let mut taken = 0;
        for stack in &file.stacks {
            // Each connection alone, so no other one is near.
            let alone = [*stack];
            let world = TrackerWorld {
                network,
                order: &order,
                index: None,
                intersections: &file.intersections,
                endpoints: &file.endpoints,
                stacks: &alone,
                collection: &tuning,
                modes: RaceModes::default(),
                race: Race {
                    route: true,
                    looped: None,
                    backward: false,
                },
            };
            let (Some(first), Some(_)) = (
                Stack::end(network, stack.first),
                Stack::end(network, stack.second),
            ) else {
                continue;
            };
            let n = network[&first.0].nodes[first.1];
            let t = travel(network, (first.0, first.1 as i32), true).unwrap();
            // Two metres behind the first end, on it, past the connection.
            let p = node_position(&n);
            let car = TrackerCar {
                position: [p[0] - 2.0 * t[0], p[1] - 2.0 * t[1], p[2]],
                velocity: [t[0] * 20.0, t[1] * 20.0, 0.0],
                accel: [0.0; 3],
                heading: [t[0], t[1]],
                heading_word: 0,
                forward_speed: 20.0,
                speed: 20.0,
                half_width: 0.9,
                coord: stack.coord + 10.0,
            };
            let mut tracker = Tracker {
                route: Route {
                    node: Some((-7, 0)),
                    ..Route::default()
                },
                ..Tracker::default()
            };
            if tracker.stacked(&world, &car) {
                taken += 1;
                assert_ne!(tracker.node().map(|(id, _)| id), Some(-7));
            }
            // Before the connection, or more than 300 m past it, none; nor a
            // backward race's past it.
            for coord in [stack.coord - 10.0, stack.coord + 301.0] {
                let mut early = Tracker::default();
                assert!(!early.stacked(&world, &TrackerCar { coord, ..car }));
            }
            let backward = TrackerWorld {
                race: Race {
                    backward: true,
                    ..world.race
                },
                ..world
            };
            assert!(!Tracker::default().stacked(&backward, &car));
        }
        assert!(taken > 0, "no stacked section taken");
        // Free roam's connections carry no coordinate: none is near.
        let Some(roam) = route_file("A", "RoutesFreeRoam.bin") else {
            return;
        };
        assert!(roam.stacks.is_empty());
    }

    /// The player's row (`racer_others`) from the switch ([`follow`]): with
    /// `on` false no path and no node,
    /// whatever holds the car, every other field the car's as v74's row
    /// built it; On the tracker's path and node, which a racer's obstruction
    /// step reads (`0x4275E0`) and goal 5's chase aims at (`0x41E540`), and
    /// nothing else changed; a drag's lanes' path with no node while they
    /// hold the car; none with no tracker made.
    #[test]
    fn the_players_row_carries_the_trackers_path_only_when_on() {
        let network = straight(40);
        let tuning = tuning();
        let order = [ROUTE];
        let world = world(&network, &order, &tuning);
        let quick = TrackerCar {
            accel: [0.5, 0.0, 0.0],
            coord: 12.0,
            ..car(21.0, 1.0, 20.0)
        };
        let mut tracker = Tracker::new(&world, &quick);
        tracker.update(&world, &quick, 1.0 / 60.0);
        let extent = [2.2, 0.9, 0.7];
        let v74 = crate::ai_controller::Other {
            id: 0,
            descriptor: 1,
            controller: 1,
            participant: true,
            position: [21.0, 1.0, 0.0],
            velocity: [20.0, 0.0, 0.0],
            heading: [1.0, 0.0, 0.0],
            accel: [0.5, 0.0, 0.0],
            signed_speed: 20.0,
            speed: 20.0,
            route: 12.0,
            bounds: Some(crate::ai_planner::Bounds::Box {
                center: [0.0; 3],
                extent,
            }),
            path: Default::default(),
            node: None,
            action: None,
            ghost: true,
            race_over: false,
        };
        let lanes = crate::drag_lanes::Lanes::new(crate::drag_lanes::tests::straight());
        let at = [quick.position[0], quick.position[1]];
        for lanes in [None, Some(&lanes)] {
            let (path, node) = follow(false, Some(&tracker), lanes, at);
            assert_eq!(player_row(&quick, extent, true, path, node), v74);
        }
        assert_eq!(follow(true, None, None, at), (Vec::new(), None));
        let (path, node) = follow(true, Some(&tracker), None, at);
        let on = player_row(&quick, extent, true, path, node);
        assert!(!on.path.is_empty() && on.path.len() <= 20);
        assert_eq!(on.path[..], tracker.path()[..]);
        assert_eq!(on.node, Some((ROUTE, 2)));
        assert_eq!(
            crate::ai_controller::Other {
                path: Default::default(),
                node: None,
                ..on
            },
            v74
        );
        let (path, node) = follow(true, Some(&tracker), Some(&lanes), at);
        assert!(!path.is_empty());
        assert_eq!(path, lanes.path(at));
        assert_eq!(node, None);
    }

    /// The reset's hand-over (`virtual18`, `0x5FBFFC`): the node placed, the
    /// way left; the next update finds the car off its old collection and
    /// refines the placed node where the car now stands.
    #[test]
    fn a_reset_hands_the_tracker_its_node() {
        let network = straight(60);
        let tuning = tuning();
        let order = [ROUTE];
        let world = world(&network, &order, &tuning);
        let start = car(21.0, 1.0, 20.0);
        let mut tracker = Tracker::new(&world, &start);
        tracker.update(&world, &start, 1.0 / 60.0);
        assert_eq!(tracker.node(), Some((ROUTE, 2)));
        tracker.place((ROUTE, 40));
        assert_eq!(tracker.node(), Some((ROUTE, 40)));
        assert!(tracker.forward());
        let placed = car(400.0, 0.0, 8.0);
        let changes = tracker.update(&world, &placed, 1.0 / 60.0);
        assert!(changes.sought);
        assert_eq!(tracker.node(), Some((ROUTE, 40)));
    }

    /// Two roads side by side: [`straight`]'s route 1 along y = 0 and a
    /// route 2 along y = 8, 5 m each side.
    fn parallel(count: usize) -> Network {
        let mut network = straight(count);
        let mut second = network[&ROUTE].clone();
        for n in &mut second.nodes {
            n.xy[1] = 8.0;
            n.flags = 0x0800_0000 | 2;
        }
        for at in [0x64, 0x6C] {
            second.availability[at..at + 4].copy_from_slice(&8.0f32.to_le_bytes());
        }
        network.insert(2, second);
        network
    }

    /// A queued reset's hand-over ([`Handover`]): the tracker on route 1,
    /// the reset placing (2, 2) on route 2 beside it. An update before the
    /// reset lands (the car still where it was; the runtime runs none then)
    /// keeps route 1; the node handed over where the car lands, the next
    /// updates keep route 2 under the car, as the original's one step
    /// (`0x5FBED0`: the car placed, then `virtual18`). A landing elsewhere,
    /// or no tracker, hands nothing.
    #[test]
    fn a_queued_resets_node_waits_for_the_car() {
        let network = parallel(40);
        let tuning = tuning();
        let order = [ROUTE, 2];
        let world = world(&network, &order, &tuning);
        let was = car(21.0, 0.0, 20.0);
        let mut tracker = Tracker::new(&world, &was);
        tracker.update(&world, &was, 1.0 / 60.0);
        assert_eq!(tracker.node(), Some((ROUTE, 2)));
        let handover = Handover {
            at: [20.0, 8.0],
            node: (2, 2),
        };
        tracker.update(&world, &was, 1.0 / 60.0);
        assert_eq!(tracker.node(), Some((ROUTE, 2)));
        // Placed at the press instead, the frame that still sees the car
        // where it was takes route 1's node back off the old collection, and
        // route 1 is refined under the car once it stands on route 2.
        let mut early = tracker.clone();
        early.place(handover.node);
        early.update(&world, &was, 1.0 / 60.0);
        early.update(&world, &car(20.0, 8.0, 8.0), 1.0 / 60.0);
        assert_eq!(early.node().map(|(id, _)| id), Some(ROUTE));
        let mut elsewhere = tracker.clone();
        assert!(!handover.land([300.0, 0.0], Some(&mut elsewhere)));
        assert_eq!(elsewhere, tracker);
        assert!(!handover.land([20.0, 8.0], None));
        assert!(handover.land([20.0, 8.0], Some(&mut tracker)));
        assert_eq!(tracker.node(), Some((2, 2)));
        let mut placed = car(20.0, 8.0, 8.0);
        for _ in 0..30 {
            tracker.update(&world, &placed, 1.0 / 60.0);
            assert_eq!(tracker.node().map(|(id, _)| id), Some(2));
            placed.position[0] += 8.0 / 60.0;
        }
    }

    /// A replay's seek winds the cars' clock back past the last line: the
    /// next line due is written then, not held until the clock passes the
    /// last line again.
    #[test]
    fn a_clock_wound_back_holds_no_line() {
        let network = straight(60);
        let tuning = tuning();
        let order = [ROUTE];
        let world = world(&network, &order, &tuning);
        let mut log = Log::default();
        let p = car(21.0, 1.0, 20.0);
        let mut tracker = Tracker::new(&world, &p);
        let changes = tracker.update(&world, &p, 1.0 / 30.0);
        log.note(&changes, &tracker, 100);
        assert!(log.line(90.0, &tracker).is_some());
        let back = TrackerCar {
            velocity: [-20.0, 0.0, 0.0],
            heading: [-1.0, 0.0],
            ..p
        };
        let changes = tracker.update(&world, &back, 1.0 / 30.0);
        assert!(changes.flipped);
        log.note(&changes, &tracker, 100);
        assert_eq!(log.line(90.5, &tracker), None);
        let line = log.line(12.0, &tracker).expect("the line after the seek");
        assert!(
            line.contains("backward") && line.contains(" 1 flips "),
            "{line}"
        );
    }

    /// The `tracker` line: the first update writes; a node change within the
    /// route waits; a flip writes at once only after a second; the counts
    /// are since the last line.
    #[test]
    fn the_tracker_line_is_rate_limited() {
        let network = straight(60);
        let tuning = tuning();
        let order = [ROUTE];
        let world = world(&network, &order, &tuning);
        let mut log = Log::default();
        let mut p = car(21.0, 1.0, 20.0);
        let mut tracker = Tracker::new(&world, &p);
        let changes = tracker.update(&world, &p, 1.0 / 30.0);
        log.note(&changes, &tracker, 100);
        let first = log.line(0.0, &tracker).expect("the first line");
        assert!(first.starts_with("node 1:2 forward"), "{first}");
        // On along the route: its node changes, no line.
        for k in 1..30 {
            p.position[0] = 21.0 + k as f32 * 20.0 / 30.0;
            let changes = tracker.update(&world, &p, 1.0 / 30.0);
            log.note(&changes, &tracker, 100);
            assert_eq!(log.line(f64::from(k) / 30.0, &tracker), None);
        }
        // Turned round: a flip, written once a second has passed.
        let back = TrackerCar {
            velocity: [-20.0, 0.0, 0.0],
            heading: [-1.0, 0.0],
            ..p
        };
        let changes = tracker.update(&world, &back, 1.0 / 30.0);
        assert!(changes.flipped);
        log.note(&changes, &tracker, 100);
        assert_eq!(log.line(0.5, &tracker), None);
        let line = log.line(1.0, &tracker).expect("the flip's line");
        assert!(line.contains("backward"), "{line}");
        assert!(line.contains(" 1 flips "), "{line}");
        assert!(line.contains("100 us mean over 30 updates"), "{line}");
        assert_eq!(log.line(5.0, &tracker), None);
    }

    /// Free roam's roads both ways (the traffic's for the search, the
    /// tracker's for the collection) and a search across town with 36
    /// junction words: from the research's searches (`gps.rs`), the human's
    /// selector.
    struct GpsCase {
        file: RouteFile,
        roads: crate::traffic_lanes::Network,
        path: crate::gps::Path,
        target: [f32; 3],
        tuning: CollectionTuning,
        order: Vec<i32>,
    }

    fn gps_case() -> Option<GpsCase> {
        let file = route_file("A", "RoutesFreeRoam.bin")?;
        let bytes = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin").ok()?;
        let roads = crate::traffic_lanes::Network::parse(&bytes).ok()?;
        let start = [262.365_84, -1_169.284_3, 30.625];
        let target = [-1_225.589, 2_005.102_8, 207.5];
        let mut search = crate::gps::Search::new(
            &roads,
            start,
            [-0.568_590_35, -0.822_595_9],
            target,
            crate::gps::HUMAN,
        );
        let crate::gps::Outcome::Found(path) = search.run(&roads, || false)?.clone() else {
            panic!("the search finds its way");
        };
        let order = file.network.keys().copied().collect();
        Some(GpsCase {
            file,
            roads,
            path,
            target,
            tuning: tuning(),
            order,
        })
    }

    impl GpsCase {
        fn world(&self) -> TrackerWorld<'_> {
            TrackerWorld {
                intersections: &self.file.intersections,
                endpoints: &self.file.endpoints,
                ..world(&self.file.network, &self.order, &self.tuning)
            }
        }

        fn route(&self) -> GpsRoute<'_> {
            GpsRoute {
                path: &self.path,
                roads: &self.roads,
            }
        }

        /// The car standing on the route's `k`th point, along its way.
        fn car_at(&self, k: usize, speed: f32) -> TrackerCar {
            let walk = self.path.walk(&self.roads, self.target);
            let (at, forward) = walk[k];
            let p = self.roads.point(at.route, at.point).unwrap();
            let sign = if forward { 1.0 } else { -1.0 };
            let heading = [p.tangent[0] * sign, p.tangent[1] * sign];
            TrackerCar {
                position: p.position,
                velocity: [heading[0] * speed, heading[1] * speed, 0.0],
                heading,
                ..car(0.0, 0.0, speed)
            }
        }

        /// The route's nodes by the tracker's ids.
        fn nodes(&self) -> Vec<(i32, i32)> {
            self.path
                .trail(&self.roads, self.target)
                .iter()
                .map(|at| (i32::from(self.roads.routes[at.route].id), at.point as i32))
                .collect()
        }
    }

    /// The GPS's collection follows the route's forks (`0x418960`, the
    /// route's words), not the driver's rules: laid from every tenth point
    /// of a route across town, every element's node is one of the route's;
    /// laid from where the car stands; kept the next frame; at least once
    /// the human's own collection (mode 0) leaves the route where the GPS's
    /// keeps to it.
    #[test]
    fn the_gps_collection_takes_the_routes_forks() {
        let Some(case) = gps_case() else {
            return;
        };
        let world = case.world();
        let nodes = case.nodes();
        assert!(nodes.len() > 100, "{}", nodes.len());
        assert!(case.path.words.len() >= 10, "{}", case.path.words.len());
        let (mut laid, mut parted) = (0, 0);
        for k in (0..nodes.len() - 20).step_by(10) {
            let car = case.car_at(k, 20.0);
            let mut tracker = Tracker::new(&world, &car);
            let step = tracker.gps_update(&world, &car, Some(case.route()), case.target);
            assert_eq!(step, GpsStep::Laid, "point {k}");
            let elements = &tracker.gps.route.collection.elements;
            assert!(!elements.is_empty(), "point {k}");
            for e in elements {
                assert!(
                    nodes.contains(&(e.segment, e.index)),
                    "point {k}: element {}:{} off the route",
                    e.segment,
                    e.index
                );
            }
            let reach = c(elements.last().unwrap().coord) - c(elements[0].coord);
            assert!(reach >= c(gps_reach(20.0)) - 60.0, "point {k}: {reach}");
            laid += 1;
            assert_eq!(
                tracker.gps_update(&world, &car, Some(case.route()), case.target),
                GpsStep::Kept,
                "point {k}"
            );
            tracker.update(&world, &car, 1.0 / 60.0);
            parted += usize::from(
                tracker
                    .route
                    .collection
                    .elements
                    .iter()
                    .any(|e| !nodes.contains(&(e.segment, e.index))),
            );
        }
        println!("{laid} laid, the human's own collection off the route at {parted}");
        assert!(laid >= 10);
        assert!(parted >= 1, "the driver's rules never part from the route");
    }

    /// Arrival strictly under 30 m across and 4 m of height: 29.9 m and
    /// 3.9 m arrive, 30.0 m or 4.0 m do not; the state is then 0.
    #[test]
    fn the_gps_arrives_strictly_under_30_m_and_4_m() {
        let network = straight(4);
        let order = [ROUTE];
        let tuning = tuning();
        let world = world(&network, &order, &tuning);
        let car = car(0.0, 0.0, 0.0);
        let step = |target: [f32; 3]| {
            let mut tracker = Tracker::default();
            let step = tracker.gps_update(&world, &car, None, target);
            (step, tracker.gps.state)
        };
        assert_eq!(step([29.9, 0.0, 3.9]), (GpsStep::Arrived, 0));
        assert_eq!(step([30.0, 0.0, 0.0]).0, GpsStep::Request);
        assert_eq!(step([0.0, 0.0, 4.0]).0, GpsStep::Request);
        assert_eq!(step([0.0, 29.9, -3.9]).0, GpsStep::Arrived);
    }

    /// The collection's place test: from 49 m before its first element it
    /// keeps the collection, from 51 m it lays it afresh; a lateral just
    /// inside the car's half width outside the lane keeps it, just outside
    /// lays it afresh.
    #[test]
    fn the_gps_collection_keeps_to_50_m_before_and_the_half_width() {
        let Some(case) = gps_case() else {
            return;
        };
        let world = case.world();
        let car = case.car_at(30, 0.0);
        let mut tracker = Tracker::new(&world, &car);
        assert_eq!(
            tracker.gps_update(&world, &car, Some(case.route()), case.target),
            GpsStep::Laid
        );
        let laid = tracker.clone();
        let elements = &laid.gps.route.collection.elements;
        let e0 = elements[0].clone();
        let at = |coord: f32, offset: f32| TrackerCar {
            position: e0.point(coord, offset, 0),
            ..car
        };
        let first = e0.coord;
        for (behind, expect) in [(49.0, GpsStep::Kept), (51.0, GpsStep::Laid)] {
            let mut t = laid.clone();
            let step = t.gps_update(
                &world,
                &at(first - behind, 0.0),
                Some(case.route()),
                case.target,
            );
            assert_eq!(step, expect, "{behind} m before");
        }
        // Across: the lateral outside the lane at which the found element's
        // clearance meets the half width, by bisection.
        let e = elements[elements.len() / 2].clone();
        let probe = |offset: f32| {
            let p = e.point(e.coord, offset, 0);
            let (index, _, lateral) = project(&laid.gps.route.collection, p, 0).unwrap();
            clearance(&elements[index], lateral, 0) - c(car.half_width)
        };
        let (mut inside, mut outside) = (0.0f32, 30.0f32);
        assert!(probe(inside) <= 0.0 && probe(outside) > 0.0);
        for _ in 0..40 {
            let mid = 0.5 * (inside + outside);
            if probe(mid) <= 0.0 {
                inside = mid;
            } else {
                outside = mid;
            }
        }
        for (offset, expect) in [
            (inside - 0.01, GpsStep::Kept),
            (outside + 0.01, GpsStep::Laid),
        ] {
            let mut t = laid.clone();
            let car = TrackerCar {
                position: e.point(e.coord, offset, 0),
                ..car
            };
            assert_eq!(
                t.gps_update(&world, &car, Some(case.route()), case.target),
                expect,
                "offset {offset}"
            );
        }
    }

    /// No way: with no route (the guidance searching) or the car off the
    /// route, a new search is asked and the collection cleared.
    #[test]
    fn no_way_asks_a_new_search() {
        let Some(case) = gps_case() else {
            return;
        };
        let world = case.world();
        let car = case.car_at(30, 0.0);
        let mut tracker = Tracker::new(&world, &car);
        tracker.gps_update(&world, &car, Some(case.route()), case.target);
        assert!(!tracker.gps.route.collection.elements.is_empty());
        let mut searching = tracker.clone();
        assert_eq!(
            searching.gps_update(&world, &car, None, case.target),
            GpsStep::Request
        );
        assert!(searching.gps.route.collection.elements.is_empty());
        assert_eq!(searching.gps.way, None);
        // 400 m off any of the route's points.
        let off = TrackerCar {
            position: [
                car.position[0] + 400.0,
                car.position[1] + 400.0,
                car.position[2],
            ],
            ..car
        };
        assert_eq!(
            tracker.gps_update(&world, &off, Some(case.route()), case.target),
            GpsStep::Request
        );
        assert!(tracker.gps.route.collection.elements.is_empty());
    }

    /// The arrow's point (`0x5F3CB0`, `0x419D20`): on the collection, its
    /// coordinate the car's plus the look ahead; held when the look runs
    /// past the collection; none with no way laid.
    #[test]
    fn the_arrow_points_along_the_gps_collection() {
        let Some(case) = gps_case() else {
            return;
        };
        let world = case.world();
        let car = case.car_at(30, 0.0);
        let mut tracker = Tracker::new(&world, &car);
        assert_eq!(tracker.gps_arrow(car.position, 100.0), None);
        tracker.gps_update(&world, &car, Some(case.route()), case.target);
        let collection = tracker.gps.route.collection.clone();
        let (_, coord, _) = project(&collection, car.position, 0).unwrap();
        let point = tracker.gps_arrow(car.position, 100.0).expect("a point");
        let (_, there, _) = project(&collection, point, 0).unwrap();
        assert!(
            (c(there) - (c(coord) + 100.0)).abs() < 1.0,
            "{there} {coord}"
        );
        let held = tracker.gps_arrow(car.position, 10_000.0);
        assert_eq!(held, Some(point));
    }

    fn route_file(region: &str, name: &str) -> Option<RouteFile> {
        let path = format!("nfsu2/TRACKS/ROUTESL4R{region}/{name}");
        let data = std::fs::read(format!("../{path}")).ok()?;
        Some(parse_route_file(&data).unwrap())
    }
}
