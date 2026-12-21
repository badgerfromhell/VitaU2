//! Traffic's collection (item 168; the traffic sweep's P34 turn-round, the
//! join 1013:34 to 1026:6): the road a traffic car drives, as the
//! original's traffic controller (vtable `0x785428`) builds it on its
//! context's collection (`context+0x31C`) and reads it.
//!
//! **The original's**:
//! - Each think the controller refreshes its collection (`0x428030`,
//!   [`ai_route::refresh_collection`]): the car located and the elements
//!   behind it pruned (the controller's `virtual28`, `0x404800`, false:
//!   none kept), extended to its reach (`0x422220`) at mode 0
//!   (`0x41C31F`), the speeds seeded (`0x40A8C0`), the gaps bridged
//!   (`0x41A180`) and the corners processed (`0x422780`).
//! - A connection on the way (`0x41EC20`) is taken when the controller's
//!   `virtual44` allows it (`0x41BEF0`: the goal's `virtual2C`, `0x40CB70`,
//!   `0x5DCBE0(connection, 1)`, a forced join), else when the goal's
//!   `virtual28` decides it (`0x41BD60`, `0x413BB0`,
//!   [`traffic_lanes::traffic_takes`]).
//! - A special connection (bit 26) is the special turn (`0x41EE20`,
//!   [`ai_collection::special`]): the collection trimmed back to where the
//!   turn begins, 3 m copies up to it, the far route's element advanced to
//!   the turn's exit, and the corner's record; `0x422780` puts each lane's
//!   speed at the corner at 6 m/s, rising 0.2 m/s a metre either side. A
//!   join whose far point lies behind its near one (bit 23's 1013:34 to
//!   1026:6, 5 m back) is driven as a chord across the corner, slowed.
//! - The goal's controls (`0x41C380`, [`goal_speed`]) read the collection:
//!   the car's element and coordinate (`0x419BC0`), the steepest fall of
//!   the elements' turn values within the reach (`0x411FA0`, each element's
//!   `virtual24`: `0x40D0B0`, `0x40D300` reversed), and the lane's speed at
//!   the car and ahead of it (`0x411DD0`, [`ai_pace::route_speed`]).
//!
//! - The route context (`0x428720`, [`refresh`]): a car keeps its
//!   collection while its coordinate lies on it (traffic's `virtual8C`,
//!   `0x570A60`, keeps a car aside of its lane), or with none while it
//!   stands on its node; otherwise `virtual30(1)` (`0x42CDC0`,
//!   [`reacquire`]) clears it and searches a node (`0x413590`) on the road
//!   list, its way kept, and asks the nearest lane there (`0x4233E0`); no
//!   node stops the car (`0x429E76`).
//!
//! **Ours**, and labelled so: the collection is kept per car and refreshed
//! at each think; a placed car's is seeded at its own point as `0x42C950`
//! gives it (one placed past a route's last point passes that point's
//! connections). The walk, the port's place, is put on a reacquired node
//! and follows the car from there. The
//! connections the policy answers are kept per car ([`Decisions`], standing
//! in for the controller's connection cache, `0x41CFA0`), each fork drawn
//! as the walk draws it (`traffic_driver::fork_draw`), and the walk, the
//! port's place, follows them ([`CarForks`]; a placed car's from the point
//! it stands on, [`Lanes::turn_here`]), so the place runs the road the
//! collection drives.
//!
//! - **The path** (`0x420D40`, from Drive Traffic Lane `0x4242D0` and Avoid
//!   Cars `0x424CB0`; [`plan`]): the request ([`request`]: the lane, its
//!   line and 0.151 m a metre, `0x405410` and `0x4053B0`) planned on the
//!   collection. The driver's path is kept to `max(0.5 v, 30)` m while it
//!   is valid (`+0x1D9`, cleared by `virtual30`) and extended from its
//!   last point, each element's lateral stepped toward the request's
//!   lane, a lane the element lacks the nearest it carries; so a lane
//!   change starts past the kept path, a reacquired car's from where it
//!   stands. Built, and held Off (`Traffic::planner`): at a join's chord
//!   the car's row moves to the next road's first element before the car
//!   reaches it, its lateral there passes the type-3 refresh's 10 m and
//!   the path is planned that far off, parallel to the next road, through
//!   the corner (the sweep, 2026-12-10). Off, the car drives the
//!   collection's lane points ([`path`], [`shifted`], ours).

use crate::ai_collection::{Connection, ConnectionPolicy, Element};
use crate::ai_route::{
    on_node, own_row, project, refresh_collection, still_on_by, CollectionTuning, PlanCar,
    RaceModes, RefreshInput, Request, Route, RouteFile,
};
use crate::traffic_lanes::{Forks, Network as Lanes, Place};

/// The most decisions a car keeps (ours): a collection's 40 elements meet
/// at most two connections a node.
const DECIDED: usize = 128;

/// The connections a car's collection has met, each taken or not, the
/// newest last: what the walk follows ([`CarForks`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decisions(Vec<(u16, bool)>);

impl Decisions {
    pub fn get(&self, connection: u16) -> Option<bool> {
        self.0
            .iter()
            .rev()
            .find(|(id, _)| *id == connection)
            .map(|(_, take)| *take)
    }

    fn put(&mut self, connection: u16, take: bool) {
        self.0.retain(|(id, _)| *id != connection);
        self.0.push((connection, take));
        if self.0.len() > DECIDED {
            self.0.remove(0);
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// A car's forks on the walk: its collection's decisions, else the draw
/// keyed by its seed and the point (`traffic_driver::fork_draw`).
pub struct CarForks<'a> {
    pub seed: u32,
    pub decisions: &'a Decisions,
}

impl Forks for CarForks<'_> {
    fn draw(&mut self, route: usize, point: usize) -> f32 {
        crate::traffic_driver::fork_draw(self.seed, route, point)
    }

    fn decided(&self, connection: u16) -> Option<bool> {
        self.decisions.get(connection)
    }
}

/// Who answers the extension's connections for a traffic car, keeping each
/// answer: every connection the node step weighs is first offered to
/// [`ConnectionPolicy::allows`], so one the step passes over unasked (a
/// special connection within 30 m of the last, `0x41EC20`) is kept as not
/// taken.
pub struct Policy<'a> {
    pub lanes: &'a Lanes,
    /// The car's lane on its own way, 2 to 5.
    pub lane: usize,
    /// The car's fork key (`traffic_driver::fork_draw`).
    pub seed: u32,
    pub decisions: &'a mut Decisions,
    /// Connections the car has already driven past (ours: a car placed
    /// past a route's last point), never taken.
    pub passed: &'a [u16],
}

impl Policy<'_> {
    fn passed(&mut self, connection: &Connection) -> Option<u16> {
        let id = u16::try_from(connection.id).ok()?;
        self.passed.contains(&id).then(|| {
            self.decisions.put(id, false);
            id
        })
    }
}

impl ConnectionPolicy for Policy<'_> {
    /// The controller's `virtual44` (`0x41BEF0`): the goal's `virtual2C`
    /// (`0x40CB70`), `0x5DCBE0(connection, 1)`: the second nibble 2.
    fn allows(&mut self, connection: &Connection) -> bool {
        if self.passed(connection).is_some() {
            return false;
        }
        let allowed = (connection.flags >> 4) & 0xF == 2;
        if let Ok(id) = u16::try_from(connection.id) {
            self.decisions.put(id, allowed);
        }
        allowed
    }

    /// The goal's `virtual28` (`0x41BD60`, `0x413BB0`), as the walk asks it
    /// at the connection's point ([`Lanes::takes`], the same draw).
    fn decides(&mut self, connection: &Connection, direction: u8, _mode: u8) -> bool {
        if self.passed(connection).is_some() {
            return false;
        }
        let Some(id) = u16::try_from(connection.id).ok() else {
            return false;
        };
        let Some(record) = self.lanes.connections.get(usize::from(id)) else {
            return false;
        };
        let Some(route) = self.lanes.route_index(record.at.0) else {
            return false;
        };
        let point = usize::from(record.at.1);
        let forward = direction != 0;
        let lane = self.lane + if forward { 0 } else { 4 };
        let seed = self.seed;
        let take = self.lanes.takes(route, forward, lane, record, &mut || {
            crate::traffic_driver::fork_draw(seed, route, point)
        });
        self.decisions.put(id, take);
        take
    }
}

/// What a refresh reads of the car.
#[derive(Clone, Copy, Debug)]
pub struct Car {
    pub position: [f32; 3],
    pub half_width: f32,
    pub speed: f32,
    /// Its race coordinate (`+0x8FC`): 0 on free roam's file
    /// (`traffic::Car::coord`).
    pub coord: f32,
}

fn clear(route: &mut Route) {
    let collection = &mut route.collection;
    collection.elements.clear();
    collection.records.clear();
    collection.ad = -1;
    collection.ae = -1;
    route.path.clear();
}

/// What the route context made of the car at a think (`0x428720`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refresh {
    /// Its collection holds elements; [`Reacquired`] where the car had
    /// left its collection and the search gave it a node.
    Held(Option<Reacquired>),
    /// Its collection holds none.
    Empty,
    /// The search found no node (`0x413590`'s two passes empty): the
    /// controller's node gone, the route context fails and the traffic
    /// update stops the car (`0x429E76`: `0x4023E0`, the handbrake, `+0x710`).
    Lost,
}

impl Refresh {
    pub fn held(&self) -> bool {
        matches!(self, Refresh::Held(_))
    }
}

/// A node the traffic's search gave a car off its collection (`0x42CDC0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reacquired {
    /// Its route's id and the node's index.
    pub node: (i32, i32),
    /// The controller's way, kept (`0x42CEF2`).
    pub forward: bool,
    /// The lane `0x4233E0` asks there, on the car's way, 2 to 5: the
    /// nearest the route carries to the car (`0x40F4A0`); none where it
    /// carries none that way.
    pub lane: Option<usize>,
}

/// The routes a traffic car's search walks, in its order: the controller's
/// `virtual70` and `virtual74` (`0x408CE0`, `0x408D10`) with no emitter
/// (`+0x7A0`, none in v1.2) and a goal not ambient (`virtual68`, the goal's
/// `virtual10`: category 2; "Be traffic car" answers 1, `0x40CB20`) read
/// the road list `0x88D218`, which the routes' load (`0x5D9430`) fills with
/// every enabled route (`+0x70` bit 6) of kind 0 (`+0x0C`) by id.
pub fn road_list(lanes: &Lanes) -> Vec<i32> {
    let mut ids: Vec<i32> = lanes
        .routes
        .iter()
        .filter(|route| route.enabled && route.kind == 0)
        .map(|route| i32::from(route.id))
        .collect();
    ids.sort_unstable();
    ids
}

/// The traffic controller's `virtual30(1)` (`0x42CDC0`, shared with the
/// racers) after its context was reset: the node by the search `0x413590`
/// at the controller's mode (`virtual6C`, `0x408CD0`: 2, a route with a
/// lane the controller's way), off-road nodes admitted in the second pass
/// (the argument 1), on the road list ([`road_list`]) and among the nodes
/// flagged `0x2000000` (the mask `0x200`: the traffic goal's `virtual1C`
/// and `virtual18` false, its `virtual14` true, `0x40C9D0`). The way is
/// kept: past the search, a descriptor of type 3 skips the racers' rewrite
/// from the velocity and heading (`0x42CEF2` to `0x42D0A7`). Then the mode
/// 2 call `0x4233E0`: the context reset, the nearest lane at the node
/// (`0x40F4A0`) becomes the request (`0x405410`).
pub fn reacquire(
    network: &crate::ai_collection::Network,
    order: &[i32],
    car: &Car,
    forward: bool,
) -> Option<Reacquired> {
    let search = crate::ai_route::SearchCar {
        position: car.position,
        coord: car.coord,
        velocity: [0.0; 2],
        heading: [1.0, 0.0],
        speed: car.speed,
    };
    let node = crate::ai_route::acquire(
        network,
        order,
        &search,
        2,
        true,
        crate::ai_route::NODE_FLAG_2000000,
        forward,
    )?;
    let lane = crate::ai_racer::drag_lane(network, node, forward, car.position)
        .and_then(|lane| usize::try_from(lane).ok())
        .filter(|lane| (2..=5).contains(lane));
    Some(Reacquired {
        node,
        forward,
        lane,
    })
}

/// The walk put on a reacquired node (ours: the port's place follows the
/// controller's node): on the node's point, its way kept, in the lane
/// `0x4233E0` asked (`lane`, the car's own on its way, where it asked
/// none), the nearest the route carries that way; then onto the road the
/// collection takes at the point ([`Lanes::turn_here`] forward; backward,
/// a place at the point's end of the segment it leaves meets the point's
/// junction first) and along it to where the car at `at` stands
/// ([`Lanes::locate_on_walk`] within `reach`).
pub fn walk_from(
    lanes: &Lanes,
    found: &Reacquired,
    lane: usize,
    at: [f32; 2],
    reach: f32,
    forks: &mut dyn crate::traffic_lanes::Forks,
) -> Option<Place> {
    let route = lanes.route_index(u16::try_from(found.node.0).ok()?)?;
    let k = usize::try_from(found.node.1).ok()?;
    let wanted = found.lane.unwrap_or(lane) + if found.forward { 0 } else { 4 };
    let carried = lanes.routes[route].lanes_toward(found.forward);
    let lane = *carried.iter().min_by_key(|lane| lane.abs_diff(wanted))?;
    let count = lanes.routes[route].count;
    let mut place = if k + 1 < count {
        Place {
            route,
            segment: k,
            along: 0.0,
            forward: found.forward,
            lane,
        }
    } else if k > 0 && k < count {
        Place {
            route,
            segment: k - 1,
            along: lanes.segment_length(route, k - 1),
            forward: found.forward,
            lane,
        }
    } else {
        return None;
    };
    lanes.turn_here(&mut place, forks);
    let progress = lanes.locate_on_walk(&place, at, reach, forks);
    lanes.walk(&mut place, progress, forks);
    Some(place)
}

/// The car's collection refreshed at a think (`0x428720`, `0x428030`).
/// `place` is the walk's, `lane` the car's on its own way (2 to 5),
/// `fresh` a placed or reset car's first think.
#[allow(clippy::too_many_arguments)]
pub fn refresh(
    route: &mut Route,
    file: &RouteFile,
    lanes: &Lanes,
    place: &Place,
    lane: usize,
    car: &Car,
    tuning: &CollectionTuning,
    fresh: bool,
    seed: u32,
    decisions: &mut Decisions,
) -> Refresh {
    let plan = PlanCar {
        position: car.position,
        velocity: [0.0; 3],
        body: [1.0, 0.0],
        heading: 0,
        signed_speed: car.speed,
        speed: car.speed,
        half_width: car.half_width,
        half_length: 0.0,
        child: false,
    };
    let mut lane = lane;
    // The route context (`0x428720`, at `0x429E6B`): a car still on its
    // collection keeps the element found, whose node and way become the
    // controller's and which the refresh prunes to (traffic's `virtual8C`
    // keeps a car aside of its lane's bounds: only its coordinate takes it
    // off); with none, a car still on its node (`0x42889E`) keeps the
    // node. Otherwise `virtual30(1)` ([`reacquire`]).
    let mut selected = None;
    let mut reacquired = None;
    let mut passed = Vec::new();
    if fresh {
        // A placed car: its own point, as `0x42C950` hands the controller
        // the point and its way (vtable `+0x18`, `+0x10`).
        clear(route);
        decisions.clear();
        let Some(id) = lanes.routes.get(place.route).map(|r| r.id) else {
            return Refresh::Empty;
        };
        let behind = if place.forward || place.along <= 0.0 {
            place.segment
        } else {
            place.segment + 1
        };
        route.node = Some((i32::from(id), behind as i32));
        route.forward = place.forward;
        // A car placed past its point (a route's last, ours) went straight
        // on there, so the point's connections on its way are passed. A
        // placed car on its point decides that point's forks, and the walk
        // follows ([`Lanes::turn_here`]).
        if let Some(point) = lanes
            .point(place.route, behind)
            .filter(|_| place.along > 0.0)
        {
            passed.extend(point.connections.iter().copied().filter(|&c| {
                lanes
                    .connections
                    .get(usize::from(c))
                    .is_some_and(|c| c.backward() != place.forward)
            }));
        }
    } else {
        let empty = route.collection.elements.is_empty();
        if !empty {
            selected = still_on_by(route, &plan, lane as i32, true);
        }
        let kept = selected.is_some()
            || (empty
                && route.node.is_some_and(|node| {
                    on_node(
                        &file.network,
                        node,
                        [car.position[0], car.position[1]],
                        car.half_width,
                    )
                }));
        if !kept {
            clear(route);
            decisions.clear();
            route.node = None;
            let order = road_list(lanes);
            let Some(found) = reacquire(&file.network, &order, car, route.forward) else {
                return Refresh::Lost;
            };
            route.node = Some(found.node);
            if let Some(new) = found.lane {
                lane = new;
            }
            reacquired = Some(found);
        }
    }
    let Some(node) = route.node else {
        return Refresh::Lost;
    };
    if file
        .network
        .get(&node.0)
        .is_none_or(|segment| usize::try_from(node.1).map_or(true, |i| i >= segment.nodes.len()))
    {
        return Refresh::Empty;
    }
    let mut policy = Policy {
        lanes,
        lane,
        seed,
        decisions,
        passed: &passed,
    };
    let input = RefreshInput {
        network: &file.network,
        intersections: &file.intersections,
        car: car.position,
        lane: lane as i32,
        selected,
        node,
        reverse: !route.forward,
        distance: crate::ai_route::reach(car.speed),
        modes: RaceModes::default(),
        // The traffic controller's `virtual28` (`0x404800`): none behind.
        keep_behind: false,
        decay_override: false,
        tuning,
    };
    refresh_collection(route, &input, &mut policy);
    if route.collection.elements.is_empty() {
        Refresh::Empty
    } else {
        Refresh::Held(reacquired)
    }
}

/// An element's turn value (its `virtual24`): its node's `+0x21` over 128
/// (`0x40D0B0`); a reversed element's the node before's, negated, its own
/// at the route's first (`0x40D300`, `0x5D89F0`).
pub fn turn(e: &Element) -> f32 {
    let node = if e.reverse {
        e.previous.as_ref().unwrap_or(&e.node)
    } else {
        &e.node
    };
    let value = f32::from(node.slopes[1]) / 128.0;
    if e.reverse {
        -value
    } else {
        value
    }
}

/// `0x411FA0`: from element `from` while an element's coordinate is within
/// `reach`, the least of the next element's turn value less its own and
/// the coordinate of the element it starts at; 99,999 and 99,999 when none.
pub fn turn_drop(elements: &[Element], from: usize, reach: f32) -> (f32, f32) {
    let unset = f32::from_bits(0x47C3_4F80);
    let (mut best, mut at) = (unset, unset);
    let mut i = from;
    while i + 1 < elements.len() {
        if f64::from(elements[i].coord) > f64::from(reach) {
            break;
        }
        let value = f64::from(turn(&elements[i + 1])) - f64::from(turn(&elements[i]));
        if value < f64::from(best) {
            best = value as f32;
            at = elements[i].coord;
        }
        i += 1;
    }
    (best, at)
}

/// The car's element and coordinate on its collection (`0x419BC0`), 0 and
/// 0 on none.
pub fn locate(route: &Route, position: [f32; 3], lane: usize) -> (usize, f32) {
    project(&route.collection, position, lane as i32)
        .map_or((0, 0.0), |(index, coord, _)| (index, coord))
}

/// The elements' points: each element's on the car's lane from the car's
/// element on, at most the planner's 20, with its coordinate. A lane an
/// element's route lacks is the nearest it carries, the higher first, kept
/// on (`0x420D40`'s `ai_planner::lane_fallback`). The car's path while
/// `Traffic::planner` is Off (ours); [`plan`]'s when On.
pub fn path(
    route: &Route,
    network: &crate::ai_collection::Network,
    lane: usize,
) -> Vec<([f32; 2], f32)> {
    let elements = &route.collection.elements;
    let start = usize::try_from(route.collection.ad).unwrap_or(0);
    let mut lane = lane as i32;
    elements
        .iter()
        .skip(start)
        .take(crate::ai_planner::PATH_CAPACITY)
        .map(|e| {
            if let Some(segment) = network.get(&e.segment) {
                let availability: [bool; 10] = std::array::from_fn(|m| segment.available(0x82 + m));
                lane = crate::ai_planner::lane_fallback(
                    lane,
                    &availability,
                    e.reverse,
                    false,
                    0.0,
                    0.0,
                )
                .0;
            }
            (e.lane_point(lane), e.coord)
        })
        .collect()
}

/// Traffic's request (`Q+0x30C`): lane `lane`, its line and the lateral's
/// change a metre, 0.151 (`0x7837D8`). `0x405410` sets these (the context's
/// first lane, `0x4233E0`, and Avoid Cars' change, `0x424CB0`); `0x4053B0`
/// (the context's lane shift, `0x428A8D`) changes only the lane and keeps
/// the offset and slope, which for traffic are never other than these.
pub fn request(lane: usize) -> Request {
    Request {
        lane: lane as i32,
        offset: 0.0,
        slope: crate::traffic_avoid::SLOPE,
    }
}

/// The request planned into the car's path (`0x420D40` on a type-3
/// descriptor, `0x89E7D8` in a drag): the path kept while valid (the
/// driver's `+0x1D9`; [`clear`] and a placement leave it invalid), then
/// extended on the collection (`ai_route::plan`). The driver's path after
/// (`0x405910`) is `route.path`. False, the path cleared, with no row.
pub fn plan(
    route: &mut Route,
    network: &crate::ai_collection::Network,
    request: &Request,
    car: &PlanCar,
    drag: bool,
) -> bool {
    let Some(row) = own_row(&route.collection, car) else {
        route.path.clear();
        return false;
    };
    let modes = RaceModes {
        drag,
        descriptor_type: i32::from(crate::traffic_driver::DESCRIPTOR),
        ..RaceModes::default()
    };
    let active = route.path.valid;
    crate::ai_route::plan(route, network, &row, request, car, &modes, active, false);
    true
}

/// The walk's points off the lane by `shift` as it closes
/// (`traffic_avoid::shifted`) over each point's distance past the car's
/// `coord`: each moved on the way's right, the way the line from it to the
/// next (the last's from the one before). Ours, the lane change of a car
/// without the planner ([`plan`]).
pub fn shifted(points: &[([f32; 2], f32)], coord: f32, shift: f32) -> Vec<[f32; 2]> {
    (0..points.len())
        .map(|k| {
            let (point, at) = points[k];
            if shift == 0.0 {
                return point;
            }
            let (a, b) = if k + 1 < points.len() {
                (points[k].0, points[k + 1].0)
            } else if k > 0 {
                (points[k - 1].0, points[k].0)
            } else {
                return point;
            };
            let way = [b[0] - a[0], b[1] - a[1]];
            let length = way[0].hypot(way[1]).max(1e-6);
            let right = [way[1] / length, -way[0] / length];
            let offset = crate::traffic_avoid::shifted(shift, at - coord);
            [point[0] + right[0] * offset, point[1] + right[1] * offset]
        })
        .collect()
}

/// The goal's controls (`0x41C380`) on the car's collection: the car's
/// element and coordinate (`0x419BC0`), the turn values' steepest fall from
/// that element (`0x411FA0`) and the lane's speeds (`0x411DD0`).
pub fn goal_speed(
    route: &Route,
    position: [f32; 3],
    lane: usize,
    speed: f32,
    action: f32,
    parked: bool,
) -> f32 {
    let elements = &route.collection.elements;
    let (index, coord) = locate(route, position, lane);
    crate::traffic_driver::goal_on(
        &|reach| turn_drop(elements, index, reach),
        &|at| crate::ai_pace::route_speed(elements, f64::from(at), lane as i32) as f32,
        coord,
        speed,
        action,
        parked,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_route::parse_route_file;

    const ROUTES: &str = "../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin";

    fn files() -> Option<(RouteFile, Lanes)> {
        let bytes = std::fs::read(ROUTES).ok()?;
        Some((parse_route_file(&bytes).ok()?, Lanes::parse(&bytes).ok()?))
    }

    /// A racer's tuning of the least class (the lanes' speeds do not read
    /// it, `0x422780`).
    fn tuning() -> CollectionTuning {
        crate::ai_racer::collection_tuning(
            0,
            false,
            crate::ai_planner::Curve {
                min: 0.0,
                reciprocal: 0.01,
                values: vec![3.0, 3.0],
            },
        )
    }

    /// One refresh of a car at `place` (lane on its way from the place's).
    fn refreshed(
        file: &RouteFile,
        lanes: &Lanes,
        place: &Place,
        route: &mut Route,
        decisions: &mut Decisions,
        fresh: bool,
        speed: f32,
        seed: u32,
    ) -> Option<[f32; 3]> {
        let lane = place.lane - if place.forward { 0 } else { 4 };
        let (position, _) = lanes.locate(place)?;
        let car = Car {
            position,
            half_width: 0.9,
            speed,
            coord: 0.0,
        };
        refresh(
            route,
            file,
            lanes,
            place,
            lane,
            &car,
            &tuning(),
            fresh,
            seed,
            decisions,
        )
        .held()
        .then_some(position)
    }

    /// The sharpest turn between a path's legs, degrees, over legs of at
    /// least half a metre.
    fn sharpest(points: &[[f32; 2]]) -> f32 {
        let legs: Vec<[f32; 2]> = points
            .windows(2)
            .map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1]])
            .filter(|d| d[0].hypot(d[1]) >= 0.5)
            .collect();
        legs.windows(2)
            .map(|w| {
                let (a, b) = (w[0], w[1]);
                let cos = (a[0] * b[0] + a[1] * b[1]) / (a[0].hypot(a[1]) * b[0].hypot(b[1]));
                cos.clamp(-1.0, 1.0).acos().to_degrees()
            })
            .fold(0.0, f32::max)
    }

    /// The sweep's P34 turn-round (`trace-p34-14.txt`): at the join
    /// 1013:34 to 1026:6 (flags `0x04802222`: a forced join, special by bit
    /// 26, the way turned by bit 23), whose far point lies 5 m behind its
    /// near one, the lane walk's path doubles back (a 166 degree turn) and
    /// its speeds stay 20 m/s. On the collection the special turn
    /// (`0x41EE20`) cuts the corner from 1013 onto 1026 past its apex, no
    /// turn of the path past 120 degrees, and the corner's record
    /// (`0x422780`) slows the goal to its lanes' 6 m/s and the ramp.
    #[test]
    fn the_p34_join_is_a_slowed_chord() {
        let Some((file, lanes)) = files() else {
            return;
        };
        let route = lanes.route_index(1013).unwrap();
        let mut place = Place {
            route,
            segment: 28,
            along: 0.0,
            forward: true,
            lane: 4,
        };
        // The walk's own path from the segment before the join.
        let walk = lanes.ahead(
            &Place {
                segment: 33,
                along: 13.5,
                ..place
            },
            125.0,
            crate::traffic_driver::WALK_POINTS,
            &mut |route, point| crate::traffic_driver::fork_draw(15, route, point),
        );
        let walked: Vec<[f32; 2]> = walk
            .iter()
            .map(|a| [a.position[0], a.position[1]])
            .collect();
        assert!(sharpest(&walked) > 150.0, "{walked:?}");
        assert!(walk.iter().take(6).all(|a| a.speed == 20.0));
        let (mut r, mut decisions) = (Route::default(), Decisions::default());
        let (mut least, mut records, mut fresh, mut onto) = (f32::MAX, 0, true, false);
        for _ in 0..55 {
            let position = refreshed(
                &file,
                &lanes,
                &place,
                &mut r,
                &mut decisions,
                fresh,
                20.39,
                15,
            )
            .expect("a collection");
            fresh = false;
            let lane = 4;
            let points: Vec<[f32; 2]> = path(&r, &file.network, lane)
                .iter()
                .map(|(p, _)| *p)
                .collect();
            assert!(sharpest(&points) < 120.0, "at {position:?}: {points:?}");
            // The path the car is given, planned on them (`0x420D40`).
            let (_, way) = lanes.locate(&place).unwrap();
            let car = PlanCar {
                position,
                velocity: [way[0] * 20.39, way[1] * 20.39, 0.0],
                body: way,
                heading: crate::ai_planner::heading16(way[0], way[1]),
                signed_speed: 20.39,
                speed: 20.39,
                half_width: 0.9,
                half_length: 2.2,
                child: false,
            };
            assert!(plan(&mut r, &file.network, &request(lane), &car, false));
            let planned: Vec<[f32; 2]> = r.path.nodes.iter().map(|n| [n[0], n[1]]).collect();
            assert!(sharpest(&planned) < 120.0, "at {position:?}: {planned:?}");
            records = records.max(r.collection.records.len());
            onto |= r.collection.elements.iter().any(|e| e.segment == 1026);
            least = least.min(goal_speed(&r, position, lane, 20.39, f32::MAX, false));
            let mut forks = CarForks {
                seed: 15,
                decisions: &decisions,
            };
            if !lanes.walk(&mut place, 4.0, &mut forks) {
                break;
            }
        }
        assert!(onto && records == 1, "{records}");
        assert!(least < 8.0 && least >= 6.0, "{least}");
    }

    /// What the walk does against a car's collection from `place`.
    enum Against {
        /// Not refreshed (no collection).
        Skipped,
        /// The walk runs the collection's routes in order as far as both
        /// reach; the node points compared, their worst on the way and sum.
        Runs {
            worst: f32,
            sum: f32,
            count: usize,
        },
        /// The walk's road ends where the collection runs on: a join onto
        /// a way its route carries no lane, which the walk cannot enter.
        Ended,
        Strays(String),
    }

    /// A car at `place` with a fresh collection: `fresh`, placed there (its
    /// place onto the road its own point's forks take, [`Lanes::turn_here`]),
    /// else a car with none and no node, given one by the search
    /// ([`reacquire`]) and its walk put there ([`walk_from`]).
    fn against(file: &RouteFile, lanes: &Lanes, place: &Place, fresh: bool, seed: u32) -> Against {
        let (mut r, mut decisions) = (Route::default(), Decisions::default());
        let lane = place.lane - if place.forward { 0 } else { 4 };
        let Some((position, _)) = lanes.locate(place) else {
            return Against::Skipped;
        };
        let car = Car {
            position,
            half_width: 0.9,
            speed: 20.0,
            coord: 0.0,
        };
        let Refresh::Held(reacquired) = refresh(
            &mut r,
            file,
            lanes,
            place,
            lane,
            &car,
            &tuning(),
            fresh,
            seed,
            &mut decisions,
        ) else {
            return Against::Skipped;
        };
        let mut forks = CarForks {
            seed,
            decisions: &decisions,
        };
        let input = *place;
        let mut place = *place;
        if fresh {
            lanes.turn_here(&mut place, &mut forks);
        }
        if let Some(found) = reacquired {
            let at = [position[0], position[1]];
            match walk_from(lanes, &found, lane, at, 125.0, &mut forks) {
                Some(moved) => place = moved,
                None => return Against::Skipped,
            }
        }
        // The frame the node points are compared in: the walk's start.
        let place_before = if reacquired.is_some() { place } else { input };
        let walk = lanes.ahead(&place, 125.0, 40, &mut forks);
        let routes = |ids: &mut dyn Iterator<Item = i32>| {
            let mut out: Vec<i32> = Vec::new();
            for id in ids {
                if out.last() != Some(&id) {
                    out.push(id);
                }
            }
            out
        };
        let theirs = routes(&mut r.collection.elements.iter().map(|e| e.segment));
        let ours = routes(&mut walk.iter().map(|a| i32::from(lanes.routes[a.route].id)));
        let short = walk.len() < 40 && walk.last().is_some_and(|a| a.coord < 125.0);
        // A special turn at the car's node trims its collection away
        // (`0x41EE20`'s empty collection): it starts on the far route, the
        // walk's next. A placed car's place is already past the node's
        // connection the collection takes there ([`Lanes::turn_here`]).
        let theirs = match theirs.get(1) {
            Some(next) if (fresh || reacquired.is_some()) && ours.first() == Some(next) => {
                theirs[1..].to_vec()
            }
            _ => theirs,
        };
        let Some(from) = ours.iter().take(2).position(|id| *id == theirs[0]) else {
            return if short && !ours.contains(&theirs[0]) {
                Against::Ended
            } else {
                Against::Strays(format!("{theirs:?} {ours:?}"))
            };
        };
        let ours = &ours[from..];
        let n = theirs.len().min(ours.len());
        if theirs[..n] != ours[..n] {
            return Against::Strays(format!("{theirs:?} {ours:?}"));
        }
        if ours.len() < theirs.len() && short {
            return Against::Ended;
        }
        // The node elements' points on the lane against the walk's, on the
        // car's own route (past a connection each keeps its own rule for
        // the lane, the walk's nearest and the planner's fallback) and, for
        // the worst, its way (against it the element's axes are the node
        // before's, `0x4122C0`, the walk's the segment after: the same
        // lane, another frame).
        let start = place_before;
        let way = start.lane - if start.forward { 0 } else { 4 };
        let id = i32::from(lanes.routes[start.route].id);
        let (mut worst, mut sum, mut count) = (0.0f32, 0.0f32, 0);
        for e in r
            .collection
            .elements
            .iter()
            .filter(|e| e.along == 0.0 && e.segment == id)
        {
            if let Some(a) = walk.iter().find(|a| {
                i32::from(lanes.routes[a.route].id) == e.segment && a.point as i32 == e.index
            }) {
                let p = e.lane_point(way as i32);
                let d = (p[0] - a.position[0]).hypot(p[1] - a.position[1]);
                if !e.reverse {
                    worst = worst.max(d);
                }
                sum += d;
                count += 1;
            }
        }
        Against::Runs { worst, sum, count }
    }

    /// Every place the walk keeps runs the road its car's collection runs,
    /// the routes the walk passes with the collection's decisions
    /// ([`CarForks`]) the collection's own, in order, as far as both
    /// reach, and the collection's points on a node the walk's, the frame
    /// the lane change's shift is laid in: a car placed on any point with
    /// connections of free roam's network, each way its route carries
    /// (the sweep's 1004:3, `trace-lot-12.txt`, where the collection took
    /// the point's fork to 1008 and the walk, starting past it, kept 1004),
    /// and a car reseeded in the middle of every route.
    #[test]
    fn the_walk_runs_the_collections_road() {
        let Some((file, lanes)) = files() else {
            return;
        };
        let (mut runs, mut ended, mut worst, mut sum, mut compared) = (0, 0, 0.0f32, 0.0f32, 0);
        let mut strays = Vec::new();
        for (index, route) in lanes.routes.iter().enumerate() {
            if !route.has_traffic() || !file.network.contains_key(&i32::from(route.id)) {
                continue;
            }
            for forward in [true, false] {
                let Some(&lane) = route.lanes_toward(forward).first() else {
                    continue;
                };
                let seed = index as u32 * 2 + u32::from(forward) + 1;
                let mut places: Vec<(Place, bool)> = (0..route.count)
                    .filter(|&k| {
                        lanes
                            .point(index, k)
                            .is_some_and(|p| !p.connections.is_empty())
                    })
                    .filter_map(|k| lanes.place_at(index, k, forward, lane))
                    .map(|place| (place, true))
                    .collect();
                let middle = route.count / 2;
                if middle + 1 < route.count {
                    let along = 0.5 * lanes.segment_length(index, middle);
                    places.push((
                        Place {
                            route: index,
                            segment: middle,
                            along,
                            forward,
                            lane,
                        },
                        false,
                    ));
                }
                for (place, fresh) in places {
                    match against(&file, &lanes, &place, fresh, seed) {
                        Against::Skipped => {}
                        Against::Ended => ended += 1,
                        Against::Strays(text) => strays.push(format!(
                            "{}:{} forward {forward} fresh {fresh}: {text}",
                            route.id, place.segment
                        )),
                        Against::Runs {
                            worst: w,
                            sum: s,
                            count,
                        } => {
                            runs += 1;
                            worst = worst.max(w);
                            sum += s;
                            compared += count;
                        }
                    }
                }
            }
        }
        let mean = sum / compared.max(1) as f32;
        println!(
            "{runs} places run, {ended} walks ended first, {} stray; {compared} points, mean {mean:.3} m, worst with the way {worst:.3} m",
            strays.len()
        );
        assert!(strays.is_empty(), "{:#?}", &strays[..strays.len().min(20)]);
        assert!(runs > 2000, "{runs}");
        // The two lane frames part by up to 2.4 m at a bend (658:5, the
        // element's axes against the walk's segment); a lane on the wrong
        // side would stand off by twice its offset, 6 m and more.
        assert!(worst < 3.0 && mean < 0.5, "{worst} {mean}");
    }

    /// A probe: `DUMP_PLACE=route,segment,along,forward,lane[,seed]` (a
    /// route's id) prints the points about the place with their
    /// connections, a fresh collection's elements and decisions there and
    /// the walk's way on them.
    #[test]
    #[ignore]
    fn dump_place() {
        let Some((file, lanes)) = files() else {
            return;
        };
        let text = std::env::var("DUMP_PLACE").unwrap_or_else(|_| "1036,3,0,0,8,1".into());
        let v: Vec<f32> = text.split(',').map(|t| t.trim().parse().unwrap()).collect();
        let index = lanes.route_index(v[0] as u16).unwrap();
        let place = Place {
            route: index,
            segment: v[1] as usize,
            along: v[2],
            forward: v[3] != 0.0,
            lane: v[4] as usize,
        };
        let seed = v.get(5).map_or(1, |s| *s as u32);
        let show = |id: u16, from: usize, to: usize| {
            let r = lanes.route_index(id).unwrap();
            let count = lanes.routes[r].count;
            println!("route {id} count {count} lanes {:?}", lanes.routes[r].lanes);
            for k in from..to.min(count) {
                let p = lanes.point(r, k).unwrap();
                let conns: Vec<String> = p
                    .connections
                    .iter()
                    .filter_map(|&c| lanes.connections.get(usize::from(c)).map(|x| (c, x)))
                    .map(|(c, x)| format!("#{c} to {}:{} {:08x}", x.to.0, x.to.1, x.flags))
                    .collect();
                println!(
                    "  {id}:{k} ({:.1},{:.1}) {:?}",
                    p.position[0], p.position[1], conns
                );
            }
        };
        show(
            v[0] as u16,
            place.segment.saturating_sub(3),
            place.segment + 4,
        );
        let (mut r, mut decisions) = (Route::default(), Decisions::default());
        let at = refreshed(
            &file,
            &lanes,
            &place,
            &mut r,
            &mut decisions,
            true,
            6.0,
            seed,
        );
        println!("place at {at:?} node {:?} forward {}", r.node, r.forward);
        for e in &r.collection.elements {
            let p = e.lane_point(4);
            println!(
                "  {}:{} rev {} coord {:.2} along {:.2} conn {} lane4 ({:.1},{:.1})",
                e.segment, e.index, e.reverse, e.coord, e.along, e.connection, p[0], p[1]
            );
        }
        println!(
            "ad {} records {}",
            r.collection.ad,
            r.collection.records.len()
        );
        println!("decisions {decisions:?}");
        let mut forks = CarForks {
            seed,
            decisions: &decisions,
        };
        for a in lanes.ahead(&place, 60.0, 12, &mut forks) {
            println!(
                "  walk {}:{} coord {:.1} ({:.1},{:.1})",
                lanes.routes[a.route].id, a.point, a.coord, a.position[0], a.position[1]
            );
        }
    }

    /// A probe: `WALK_SEED=n` (1 by default) keys the draws; from the
    /// middle of every segment of every traffic route, each way and lane,
    /// a reseeded car, the places where the walk leaves its collection's
    /// road.
    #[test]
    #[ignore]
    fn walk_divergences() {
        let Some((file, lanes)) = files() else {
            return;
        };
        let salt: u32 = std::env::var("WALK_SEED").map_or(1, |v| v.parse().unwrap());
        let (mut places, mut bad, mut ended) = (0, 0, 0);
        for (index, route) in lanes.routes.iter().enumerate() {
            if !route.has_traffic() || !file.network.contains_key(&i32::from(route.id)) {
                continue;
            }
            for forward in [true, false] {
                for lane in route.lanes_toward(forward) {
                    for segment in 0..route.count.saturating_sub(1) {
                        let place = Place {
                            route: index,
                            segment,
                            along: 0.5 * lanes.segment_length(index, segment),
                            forward,
                            lane,
                        };
                        let seed = (index as u32 * 2 + u32::from(forward) + 1)
                            ^ salt.wrapping_mul(0x9E37_79B1);
                        match against(&file, &lanes, &place, false, seed) {
                            Against::Skipped => {}
                            Against::Runs { .. } => places += 1,
                            Against::Ended => ended += 1,
                            Against::Strays(text) => {
                                bad += 1;
                                if bad <= 25 {
                                    println!(
                                        "{}:{segment} fwd {forward} lane {lane}: {text}",
                                        route.id
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("{places} places run, {ended} ended, {bad} stray");
    }

    /// The route context's keep (`0x428720`): traffic's `virtual8C`
    /// (`0x785428+0x8C` = `0x570A60`, `mov al,1`) keeps a car 30 m aside of
    /// its lane on its collection, where a racer's (`0x404800`) drops it;
    /// the car past the collection's last element leaves it either way.
    #[test]
    fn a_traffic_car_leaves_its_collection_only_by_its_coordinate() {
        let Some((file, lanes)) = files() else {
            return;
        };
        let route = lanes.route_index(1013).unwrap();
        let place = Place {
            route,
            segment: 10,
            along: 0.0,
            forward: true,
            lane: 2,
        };
        let (mut r, mut decisions) = (Route::default(), Decisions::default());
        let at = refreshed(&file, &lanes, &place, &mut r, &mut decisions, true, 15.0, 3)
            .expect("a collection");
        let (_, travel) = lanes.locate(&place).unwrap();
        let right = [travel[1], -travel[0]];
        let plan = |p: [f32; 3]| PlanCar {
            position: p,
            velocity: [0.0; 3],
            body: [1.0, 0.0],
            heading: 0,
            signed_speed: 15.0,
            speed: 15.0,
            half_width: 0.9,
            half_length: 0.0,
            child: false,
        };
        let aside = [at[0] + right[0] * 30.0, at[1] + right[1] * 30.0, at[2]];
        assert!(still_on_by(&mut r.clone(), &plan(aside), 2, true).is_some());
        assert!(still_on_by(&mut r.clone(), &plan(aside), 2, false).is_none());
        let mut beyond = r.clone();
        beyond.collection.elements.truncate(3);
        let end = beyond.collection.elements[2].lane_point(2);
        let way = [end[0] - at[0], end[1] - at[1]];
        let length = way[0].hypot(way[1]);
        let off = [
            end[0] + way[0] / length * 40.0,
            end[1] + way[1] / length * 40.0,
            at[2],
        ];
        assert!(still_on_by(&mut beyond.clone(), &plan(off), 2, true).is_none());
    }

    /// The search a traffic car off its collection makes (`0x42CDC0`,
    /// `0x413590` at mode 2 with off-road nodes, mask `0x200`): over the
    /// middle of every route with traffic, each way it carries, the node
    /// found is flagged `0x2000000`, on a route with a lane the car's way,
    /// its way the car's kept (`0x42CEF2`: descriptor 3), and the lane asked
    /// one the route carries that way (`0x4233E0`, `0x40F4A0`); the node
    /// on the car's own road where that road's nearest admitted node holds
    /// it, and every refresh from it a collection.
    #[test]
    fn a_car_off_its_collection_is_given_the_searchs_node() {
        let Some((file, lanes)) = files() else {
            return;
        };
        let order = road_list(&lanes);
        assert!(order.windows(2).all(|w| w[0] < w[1]));
        let flagged: usize = file
            .network
            .values()
            .map(|s| {
                s.nodes
                    .iter()
                    .filter(|n| n.flags & 0x0200_0000 != 0)
                    .count()
            })
            .sum();
        let nodes: usize = file.network.values().map(|s| s.nodes.len()).sum();
        let (mut searched, mut own, mut held, mut turned, mut far) = (0, 0, 0, 0, 0.0f32);
        for (index, route) in lanes.routes.iter().enumerate() {
            if !route.has_traffic() || route.count < 3 {
                continue;
            }
            for forward in [true, false] {
                let Some(&lane) = route.lanes_toward(forward).first() else {
                    continue;
                };
                let middle = route.count / 2;
                let place = Place {
                    route: index,
                    segment: middle,
                    along: 0.5 * lanes.segment_length(index, middle),
                    forward,
                    lane,
                };
                let Some((position, _)) = lanes.locate(&place) else {
                    continue;
                };
                let car = Car {
                    position,
                    half_width: 0.9,
                    speed: 12.0,
                    coord: 0.0,
                };
                let found = reacquire(&file.network, &order, &car, forward)
                    .unwrap_or_else(|| panic!("{}:{middle} {forward}", route.id));
                searched += 1;
                assert_eq!(found.forward, forward);
                let segment = &file.network[&found.node.0];
                let node = &segment.nodes[found.node.1 as usize];
                assert!(node.flags & 0x0200_0000 != 0);
                assert!(crate::ai_route::has_lanes(segment, forward));
                let r = lanes.route_index(found.node.0 as u16).unwrap();
                let lane = found.lane.expect("a lane its way");
                let way = lane + if forward { 0 } else { 4 };
                assert!(lanes.routes[r].lanes_toward(forward).contains(&way));
                own += usize::from(found.node.0 == i32::from(route.id));
                let travel = crate::ai_route::travel(&file.network, found.node, forward).unwrap();
                let (_, mine) = lanes.locate(&place).unwrap();
                turned += usize::from(travel[0] * mine[0] + travel[1] * mine[1] < 0.0);
                let p = crate::ai_route::node_position(node);
                far = far.max((p[0] - position[0]).hypot(p[1] - position[1]));
                let mut route_state = Route::default();
                let mut decisions = Decisions::default();
                route_state.forward = forward;
                let result = refresh(
                    &mut route_state,
                    &file,
                    &lanes,
                    &place,
                    place.lane - if forward { 0 } else { 4 },
                    &car,
                    &tuning(),
                    false,
                    7,
                    &mut decisions,
                );
                if let Refresh::Held(Some(again)) = result {
                    assert_eq!(again, found);
                    held += 1;
                }
            }
        }
        println!(
            "{flagged} of {nodes} nodes flagged 0x2000000; {searched} cars searched, {own} on their own route, {turned} given a way against their travel, the farthest node {far:.1} m off, {held} held a collection"
        );
        assert!(searched > 700 && held == searched, "{held} {searched}");
    }

    /// No node within the search's reach (`0x5E2E40`'s bounds widened by
    /// 999,999 m) stops the car (`0x428720` false, `0x429E76`).
    #[test]
    fn a_car_the_search_cannot_place_is_lost() {
        let Some((file, lanes)) = files() else {
            return;
        };
        let route = lanes.route_index(1013).unwrap();
        let lane = lanes.routes[route].lanes_toward(true)[0];
        let place = lanes.place_at(route, 10, true, lane).unwrap();
        let car = Car {
            position: [3.0e6, 3.0e6, 0.0],
            half_width: 0.9,
            speed: 0.0,
            coord: 0.0,
        };
        let (mut r, mut decisions) = (Route::default(), Decisions::default());
        let result = refresh(
            &mut r,
            &file,
            &lanes,
            &place,
            lane,
            &car,
            &tuning(),
            false,
            1,
            &mut decisions,
        );
        assert_eq!(result, Refresh::Lost);
        assert!(r.node.is_none() && r.collection.elements.is_empty());
    }

    /// The policy's reading of the file holds on every routes file: each
    /// connection a node lists stands on that node (`+0x0A`, `+0x06`), so
    /// its point keys the walk's draw; none a car takes leads to a route
    /// without traffic, which the walk would refuse.
    #[test]
    fn every_connection_stands_on_its_node() {
        let Ok(folder) = std::fs::read_dir("../nfsu2/TRACKS/ROUTESL4RA") else {
            return;
        };
        let mut files = 0;
        for entry in folder {
            let path = entry.unwrap().path();
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let (Ok(file), Ok(lanes)) = (parse_route_file(&bytes), Lanes::parse(&bytes)) else {
                continue;
            };
            files += 1;
            for (id, segment) in &file.network {
                let Some(route) = lanes.route_index(*id as u16) else {
                    continue;
                };
                if !lanes.routes[route].has_traffic() {
                    continue;
                }
                for (index, list) in &segment.connections {
                    for c in list {
                        let record = &lanes.connections[c.id as usize];
                        assert_eq!(record.at, (*id as u16, *index as u16), "{path:?}");
                        if matches!((c.flags >> 4) & 0xF, 2 | 4) {
                            let target = lanes.route_index(record.to.0);
                            assert!(target.is_some_and(|t| lanes.routes[t].has_traffic()));
                        }
                    }
                }
            }
        }
        assert!(files > 0);
    }

    /// A point's offset from `lane`'s line at the element's coordinate
    /// (`0x4122C0`'s point is linear in the offset).
    fn offset_on(e: &Element, point: [f32; 3], lane: i32) -> f64 {
        let base = e.point(e.coord, 0.0, lane);
        let one = e.point(e.coord, 1.0, lane);
        let n = [f64::from(one[0] - base[0]), f64::from(one[1] - base[1])];
        let d = [f64::from(point[0] - base[0]), f64::from(point[1] - base[1])];
        (d[0] * n[0] + d[1] * n[1]) / (n[0] * n[0] + n[1] * n[1]).max(f64::MIN_POSITIVE)
    }

    /// A path node's element and offset from its lane's line there: of the
    /// elements its meta names (an element's steps along one segment share
    /// it), the one whose point (`0x4122C0`, linear in the offset) passes
    /// through the node.
    fn node_offset(route: &Route, k: usize) -> Option<(usize, f64)> {
        let meta = route.path.meta[k];
        let node = route.path.nodes[k];
        let mut best: Option<(f64, usize, f64)> = None;
        for (i, e) in route.collection.elements.iter().enumerate() {
            if e.segment != meta.segment || e.index != meta.index {
                continue;
            }
            let base = e.point(e.coord, 0.0, meta.lane);
            let one = e.point(e.coord, 1.0, meta.lane);
            let n = [f64::from(one[0] - base[0]), f64::from(one[1] - base[1])];
            let d = [f64::from(node[0] - base[0]), f64::from(node[1] - base[1])];
            let norm = n[0] * n[0] + n[1] * n[1];
            if norm == 0.0 {
                continue;
            }
            let offset = (d[0] * n[0] + d[1] * n[1]) / norm;
            let miss = (d[0] - offset * n[0]).hypot(d[1] - offset * n[1]);
            if best.is_none_or(|(m, _, _)| miss < m) {
                best = Some((miss, i, offset));
            }
        }
        best.filter(|&(miss, _, _)| miss < 0.01)
            .map(|(_, i, offset)| (i, offset))
    }

    /// The planner's lateral steps (`0x420D40`, `0x41D530`) on every
    /// route's middle with a second lane, each way: the car on lane A's
    /// line plans A, then asks B (`0x405410`). The path kept is unchanged
    /// out to `max(0.5 v, 30)` m (the driver's path valid, `+0x1D9`), and
    /// from there each element on B closes on its line by at most 0.151 m
    /// a metre of the route, unless held at the element's bounds less the
    /// car's row's half width and 1 m (`0x41D530`'s clamp), each point
    /// measured on the element it was planned on. A path invalid
    /// (`virtual30`) plans B from where the car stands.
    #[test]
    fn a_lane_change_steps_from_past_the_kept_path() {
        let Some((file, lanes)) = files() else {
            return;
        };
        let speed = 15.0f32;
        let (mut cars, mut changed, mut late, mut steps, mut clamped, mut at_once) =
            (0, 0, 0, 0, 0, 0);
        let mut unplaced = 0;
        let mut steep = Vec::new();
        let mut shortest = f32::MAX;
        for (index, road) in lanes.routes.iter().enumerate() {
            for forward in [true, false] {
                let carried = road.lanes_toward(forward);
                if carried.len() < 2 || road.count < 6 {
                    continue;
                }
                let segment = road.count / 2 - 1;
                let Some(place) = lanes.place_at(index, segment, forward, carried[0]) else {
                    continue;
                };
                let mut route = Route::default();
                let mut decisions = Decisions::default();
                let Some(position) = refreshed(
                    &file,
                    &lanes,
                    &place,
                    &mut route,
                    &mut decisions,
                    true,
                    speed,
                    1,
                ) else {
                    continue;
                };
                let Some((_, way)) = lanes.locate(&place) else {
                    continue;
                };
                let car = PlanCar {
                    position,
                    velocity: [way[0] * speed, way[1] * speed, 0.0],
                    body: way,
                    heading: crate::ai_planner::heading16(way[0], way[1]),
                    signed_speed: speed,
                    speed,
                    half_width: 0.9,
                    half_length: 2.2,
                    child: false,
                };
                let way_lane = |lane: usize| lane - if forward { 0 } else { 4 };
                let (a, b) = (way_lane(carried[0]), way_lane(carried[1]));
                assert!(plan(&mut route, &file.network, &request(a), &car, false));
                let before = route.path.nodes.clone();
                if before.len() < 8 {
                    continue;
                }
                // Its first point from B's line, on its own element.
                let Some((first, _)) = node_offset(&route, 0) else {
                    continue;
                };
                let gap = offset_on(
                    &route.collection.elements[first],
                    route.path.nodes[0],
                    b as i32,
                )
                .abs();
                if gap < 1.0 {
                    continue;
                }
                let mut fresh = route.clone();
                assert!(plan(&mut route, &file.network, &request(b), &car, false));
                cars += 1;
                let nodes = &route.path.nodes;
                let kept = nodes
                    .iter()
                    .zip(&before)
                    .take_while(|(x, y)| x == y)
                    .count();
                if kept < nodes.len() {
                    changed += 1;
                    let mut along = (nodes[0][0] - position[0]).hypot(nodes[0][1] - position[1]);
                    for k in 1..kept {
                        along +=
                            (nodes[k][0] - nodes[k - 1][0]).hypot(nodes[k][1] - nodes[k - 1][1]);
                    }
                    shortest = shortest.min(along);
                    late += usize::from(along >= 30.0);
                }
                let margin = f64::from(own_row(&route.collection, &car).unwrap().half_width) + 1.0;
                let elements = &route.collection.elements;
                for k in kept.max(1)..nodes.len() {
                    if route.path.meta[k - 1].lane != b as i32
                        || route.path.meta[k].lane != b as i32
                    {
                        continue;
                    }
                    let (Some((i, was)), Some((j, now))) =
                        (node_offset(&route, k - 1), node_offset(&route, k))
                    else {
                        unplaced += 1;
                        continue;
                    };
                    // The route's metres between them, the slope's unit:
                    // the elements' coordinates, a step refused by the
                    // append's spacing included.
                    let run = f64::from(elements[j].coord) - f64::from(elements[i].coord);
                    steps += 1;
                    if was.abs() - now.abs() <= 0.151 * run + 0.01 {
                        continue;
                    }
                    // Held at the element's bounds less the margin: the
                    // car's row's half width (`0x6148E0`'s extent) and the
                    // tolerance, 1 (`0x7837EC`).
                    let [lower, upper] = elements[j].bounds[b - 1];
                    let (lower, upper) = (
                        (f64::from(lower) + margin).min(0.0),
                        (f64::from(upper) - margin).max(0.0),
                    );
                    if (now - lower).abs() < 0.01 || (now - upper).abs() < 0.01 {
                        clamped += 1;
                    } else {
                        steep.push(format!(
                            "{} {forward} {k}: {was:.2} to {now:.2} in {run:.1} m, elements {i} {j}, the kept {kept}",
                            road.id
                        ));
                    }
                }
                // The driver's path invalid: planned afresh from the car.
                fresh.path.clear();
                assert!(plan(&mut fresh, &file.network, &request(b), &car, false));
                let first = node_offset(&fresh, 0).map_or(f64::MAX, |(_, o)| o.abs());
                at_once += usize::from(first < gap - 0.01);
            }
        }
        println!(
            "{cars} lane changes, {changed} changing the path: {late} from past 30 m (the nearest {shortest:.1} m); {steps} steps on B ({unplaced} points on no element), {clamped} held at its bounds, steeper than 0.151 a metre {steep:?}; {at_once} planned afresh closing from the car"
        );
        assert!(cars > 100, "{cars}");
        assert!(changed * 10 > cars * 9, "{changed} {cars}");
        assert_eq!(late, changed);
        assert!(steep.is_empty());
        assert!(steps > 1000 && unplaced == 0, "{steps} {unplaced}");
        assert!(at_once * 10 > cars * 9, "{at_once} {cars}");
    }
}
