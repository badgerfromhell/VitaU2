//! Traffic in a race (item 84, the push's group 45): the world's start
//! scatter (`0x42E2C0`) and the recycler's placement in race-route mode
//! (`0x42F800`'s non-drag path, `0x42E9F0`), on the race's own routes file
//! (`Routes<id>F/B.bin`, `0x57F4F0`) with the race pass's bits as cooked.
//!
//! **The original's**:
//! - The scatter (`0x6065B0` at the world's start, each traffic descriptor
//!   through `0x42F7A0`): up to [`SCATTER_TRIES`] tries a car of a random
//!   point of the road list ([`scatter_point`], `0x411110`) carrying bits
//!   25 and 26, refused before the go within the track's reach past the
//!   start ([`before_go`], `0x418110`'s first branch) and by the clearance
//!   at the track's scatter spacing with no player test; a car whose tries
//!   all fail is never made.
//! - The placement ([`place`], `0x42E9F0`): the walk's way from the player's
//!   speed and wrong-way flag ([`walk_forward`]), turned by the player's
//!   route's bit 1; the branches beside the player's road ([`branches`],
//!   `0x417D80`), stepped round by the teleporter's cursor before one is
//!   walked; [`PLACE_WALK`] along it (`Network::walk_queue`, `0x415130`),
//!   then point by point, at most [`PLACE_POINTS`]: past [`PLACE_REACH`] the
//!   call fails; the lane, the way's placement bit and the clearance, else a
//!   step on by the larger of the segment and the spacing; a driving car is
//!   moved only nearer ([`nearer`]).
//!
//! The same placement is free roam's with race-route mode (`0x88F2BE`)
//! off ([`Query::race`], `tools/research-drag-shift/FREE_ROAM_PLACE.md`):
//! no bit-1 turn, so the walk's way is the route's point order; the walk's
//! forks drawn at 0.5 (`0x4153C7`); every distance straight (`0x5DCC80` is
//! false outside the mode); no nearer rule (`0x42ED5A`).
//!
//! **Ours**: the player's route and point, the nearest traffic point within
//! the caller's reach where the original reads the controller's current
//! point (`0x5EC0B0`); and the draws, the traffic's own xorshift.

use crate::traffic_lanes::{race_delta, Network, RoadPoint};

/// `0x7E9720`: the walk before the placement looks.
pub const PLACE_WALK: f32 = 250.0;
/// `0x783BA8`: past this from the player the call fails.
pub const PLACE_REACH: f32 = 500.0;
/// `0x42EBAE`: the most points a placement looks at.
pub const PLACE_POINTS: usize = 100;
/// `0x7845A4`: at this speed the walk goes the race's way unless wrong-way.
pub const FAST: f32 = 24.5865;
/// `0x784260`: slower, a draw at or past this walks forward.
pub const HALF: f32 = 0.5;
/// `0x42EB2B`: the most branches.
pub const BRANCHES: usize = 3;
/// `0x783BDC`: a branch's point within the larger of this and the player's
/// segment along the player's way.
pub const BRANCH_ALONG: f32 = 20.0;
/// `0x783BE0`, `0x783BE4`: its band beyond either edge of the player's
/// road; the box's margin is the far edge.
pub const BRANCH_NEAR: f32 = 2.0;
pub const BRANCH_FAR: f32 = 30.0;
/// `0x783BE8`: its way aligned with the player's past this either sign.
pub const BRANCH_ALIGN: f32 = 0.85;
/// `0x7851C0`: its scan's step per metre away.
pub const BRANCH_SKIP: f32 = 0.02;
/// `0x42E44A`, `0x42E5CA`: the scatter's tries a car.
pub const SCATTER_TRIES: usize = 100;

/// `0x417D80(branches, BRANCHES)`: branch 0 is `start`; then, over the road
/// list in order, a route other than branch 0's whose stored box
/// (`+0x60`/`+0x68`, [`crate::traffic_lanes::Route::bounds`]) holds the
/// start's point within its wider half-width and [`BRANCH_FAR`]
/// (`0x43D410`). Its points are scanned from 0, stepping
/// `max(1, trunc(distance x BRANCH_SKIP))`, and the first is taken whose
/// stored way is aligned with the start's past [`BRANCH_ALIGN`] either
/// sign, whose bit 25 (when `dir XOR (dot < 0)`) or 26 is set, which lies
/// within the larger of the start's segment and [`BRANCH_ALONG`] along the
/// start's way, and [`BRANCH_NEAR`] to [`BRANCH_FAR`] beyond either edge of
/// its road. Each such route gives `{route, Q, dir XOR (dot < 0)}`.
pub fn branches(network: &Network, start: RoadPoint) -> Vec<RoadPoint> {
    let mut out = vec![start];
    let Some(p0) = network.point(start.route, start.point) else {
        return out;
    };
    let way = p0.tangent;
    let right = [way[1], -way[0]];
    let margin = p0.half_width + BRANCH_FAR;
    let along_limit = p0.length.max(BRANCH_ALONG);
    for (index, route) in network.routes.iter().enumerate() {
        if out.len() >= BRANCHES {
            break;
        }
        if index == start.route || !route.enabled || route.kind != 0 {
            continue;
        }
        let [x0, y0, x1, y1] = route.bounds;
        if p0.position[0] < x0 - margin
            || p0.position[0] > x1 + margin
            || p0.position[1] < y0 - margin
            || p0.position[1] > y1 + margin
        {
            continue;
        }
        let mut k = 0usize;
        while k < route.count {
            let Some(q) = network.point(index, k) else {
                break;
            };
            let d = [
                q.position[0] - p0.position[0],
                q.position[1] - p0.position[1],
            ];
            let distance = d[0].hypot(d[1]);
            let dot = q.tangent[0] * way[0] + q.tangent[1] * way[1];
            let dir = start.forward != (dot < 0.0);
            let bit = if dir { 1 << 25 } else { 1 << 26 };
            let along = d[0] * way[0] + d[1] * way[1];
            let lateral = d[0] * right[0] + d[1] * right[1];
            let left_band =
                lateral < -p0.widths[0] - BRANCH_NEAR && lateral > -p0.widths[0] - BRANCH_FAR;
            let right_band =
                lateral > p0.widths[1] + BRANCH_NEAR && lateral < p0.widths[1] + BRANCH_FAR;
            if dot.abs() > BRANCH_ALIGN
                && q.flags & bit != 0
                && along.abs() <= along_limit
                && (left_band || right_band)
            {
                out.push(RoadPoint {
                    route: index,
                    point: k,
                    forward: dir,
                });
                break;
            }
            k += ((distance * BRANCH_SKIP) as usize).max(1);
        }
    }
    out
}

/// `0x42EAB3..0x42EB04`: whether the placement walks the race's way: at
/// [`FAST`] or more unless wrong-way; slower on a draw at or past [`HALF`],
/// which is asked only then.
pub fn walk_forward(speed: f32, wrong_way: bool, draw: &mut dyn FnMut() -> f32) -> bool {
    if speed >= FAST {
        !wrong_way
    } else {
        draw() >= HALF
    }
}

/// `0x42ED4C..0x42EDAF`: a driving car is moved only nearer: walking
/// forward with the car ahead (`delta > 0`) the point's `d` must not pass
/// it, walking backward with the car behind it must not fall below it;
/// any other case takes the point.
pub fn nearer(forward: bool, delta: f32, d: f32) -> bool {
    if forward && delta > 0.0 {
        d <= delta
    } else if !forward && delta < 0.0 {
        d >= delta
    } else {
        true
    }
}

/// What a placement asks with: the player's route point, position, race
/// coordinate, speed and wrong-way flag; the way drawn (`same`); the tick's
/// spacing; the lap (None on a sprint); and the car's race delta from the
/// player when it is driving (None when parked).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Query {
    pub route: usize,
    pub point: usize,
    pub position: [f32; 2],
    pub coord: f32,
    pub speed: f32,
    pub wrong_way: bool,
    pub same: bool,
    pub spacing: f32,
    pub lap: Option<f32>,
    pub delta: Option<f32>,
    /// Race-route mode (`0x88F2BE`); false is free roam.
    pub race: bool,
}

/// `0x42E9F0` in race-route mode, canon 7's steps 4 to 10: the route,
/// point and lane to place a car at, or None. `cursor` is the teleporter's
/// branch cursor, stepped before it is read (`0x42EB3B..0x42EB4F`), so it
/// moves on every call. `clear(route, point, race_branch)` is `0x418110`;
/// `draw` the run's draws (the way, the walk's forks never in a race, the
/// lane's slots). The call fails rather than steps on past
/// [`PLACE_REACH`] and under [`nearer`].
pub fn place(
    network: &Network,
    query: &Query,
    cursor: &mut usize,
    clear: &mut dyn FnMut(usize, usize, bool) -> bool,
    draw: &mut dyn FnMut() -> f32,
) -> Option<(usize, usize, usize)> {
    let route = network.routes.get(query.route)?;
    let forward = walk_forward(query.speed, query.wrong_way, draw);
    // The bit-1 turn in race-route mode only (`0x42EB04`).
    let dir = forward != (query.race && route.reversed());
    let list = branches(
        network,
        RoadPoint {
            route: query.route,
            point: query.point,
            forward: dir,
        },
    );
    *cursor = (*cursor + 1) % list.len();
    let mut at = network.walk_queue(list[*cursor], PLACE_WALK, query.race, draw)?;
    for _ in 0..PLACE_POINTS {
        let point = network.point(at.route, at.point)?;
        let race_branch = query.race && crate::traffic_drag::race_branch(network, at.route, point);
        let d = if race_branch {
            race_delta(point.coord, query.coord, query.lap)
        } else {
            (point.position[0] - query.position[0]).hypot(point.position[1] - query.position[1])
        };
        if d > PLACE_REACH {
            return None;
        }
        let routes = &network.routes[at.route];
        let way = if query.same { at.forward } else { !at.forward };
        let mut slot = || (draw() * 4.0) as usize;
        let lane = crate::traffic_drag::lane(routes, way, None, &mut || 1.0, &mut slot)
            .or_else(|| crate::traffic_drag::lane(routes, !way, None, &mut || 1.0, &mut slot));
        let bit = if query.same { 1 << 25 } else { 1 << 26 };
        let passed =
            lane.is_some() && point.flags & bit != 0 && clear(at.route, at.point, race_branch);
        if let (true, Some(lane)) = (passed, lane) {
            if let Some(delta) = query.delta.filter(|_| query.race) {
                if !nearer(forward, delta, d) {
                    return None;
                }
            }
            return Some((at.route, at.point, lane));
        }
        let step = point.length.max(query.spacing);
        let next = network.walk_queue(at, step, query.race, draw)?;
        if next == at {
            return None;
        }
        at = next;
    }
    None
}

/// `0x409900`: the sum of the point counts of the road list's routes
/// (enabled, kind 0, in file order) with a lane 2 to 5, unturned: the
/// scatter's draw is in `0..` it.
pub fn scatter_total(network: &Network) -> usize {
    network
        .routes
        .iter()
        .filter(|route| route.enabled && route.kind == 0 && !route.lanes_toward(true).is_empty())
        .map(|route| route.count)
        .sum()
}

/// `0x411110` with `0x42E2C0`'s checks: over the road list in order, the
/// routes with a lane the way `same` asks turned by bit 1 summed by their
/// counts until the sum passes `r`; the point is index `sum - r` of that
/// route, taken when it carries bits 25 and 26 and lies at most at
/// `count - 2`.
pub fn scatter_point(network: &Network, same: bool, r: usize) -> Option<(usize, usize)> {
    let mut sum = 0usize;
    for (index, route) in network.routes.iter().enumerate() {
        if !route.enabled || route.kind != 0 {
            continue;
        }
        if route.lanes_toward(same != route.reversed()).is_empty() {
            continue;
        }
        sum += route.count;
        if sum > r {
            let point = sum - r;
            let p = network.point(index, point)?;
            let both = p.flags & (3 << 25) == 3 << 25;
            return (both && point + 2 <= route.count).then_some((index, point));
        }
    }
    None
}

/// `0x418110`'s first branch: the point refused before the go, within
/// `reach` (the track's `+0xF8`) past the start in race distance; on a
/// circuit, half a lap behind the start too. The caller asks it only when
/// the track's `+0xF4` byte is 0 and the race clock has not run.
pub fn before_go(point_coord: f32, start: f32, reach: f32, lap: Option<f32>) -> bool {
    race_delta(point_coord, start, lap) < reach
}

#[cfg(test)]
mod tests {
    use super::*;

    const L4RA: &str = "../nfsu2/TRACKS/ROUTESL4RA";

    fn network(name: &str) -> Option<Network> {
        Network::parse(&std::fs::read(format!("{L4RA}/{name}")).ok()?).ok()
    }

    fn at(net: &Network, id: u16, point: usize, forward: bool) -> RoadPoint {
        RoadPoint {
            route: net.route_index(id).unwrap(),
            point,
            forward,
        }
    }

    fn named(net: &Network, at: RoadPoint) -> (u16, usize, bool) {
        (net.routes[at.route].id, at.point, at.forward)
    }

    fn never() -> f32 {
        panic!("no draw in a race's walk")
    }

    #[test]
    fn the_walk_on_4001_forward() {
        let Some(net) = network("Routes4001F.bin") else {
            return;
        };
        for (from, distance, expected) in [
            (at(&net, 351, 0, true), 250.0, (351, 6, true)),
            (at(&net, 400, 10, true), 250.0, (400, 15, true)),
            (at(&net, 400, 10, true), 400.0, (526, 3, true)),
            (at(&net, 400, 10, false), 300.0, (400, 3, false)),
            (at(&net, 400, 16, true), 100.0, (526, 2, true)),
            (at(&net, 400, 5, false), 100.0, (525, 6, false)),
        ] {
            let found = net.walk_queue(from, distance, true, &mut never);
            assert_eq!(
                found.map(|f| named(&net, f)),
                Some(expected),
                "{:?} {distance}",
                named(&net, from)
            );
        }
    }

    #[test]
    fn the_branches_on_4001_forward() {
        let Some(net) = network("Routes4001F.bin") else {
            return;
        };
        for (from, expected) in [
            (
                at(&net, 400, 10, false),
                vec![(400, 10, false), (411, 11, true)],
            ),
            (
                at(&net, 400, 10, true),
                vec![(400, 10, true), (411, 11, false)],
            ),
            (
                at(&net, 351, 3, true),
                vec![(351, 3, true), (352, 7, false)],
            ),
            (
                at(&net, 526, 2, false),
                vec![(526, 2, false), (500, 3, true), (527, 5, true)],
            ),
            (
                at(&net, 402, 5, true),
                vec![(402, 5, true), (420, 12, false)],
            ),
        ] {
            let found: Vec<_> = branches(&net, from)
                .into_iter()
                .map(|b| named(&net, b))
                .collect();
            assert_eq!(found, expected, "{:?}", named(&net, from));
        }
    }

    /// Two routes of six points 10 m apart, route 2 beside route 1's point
    /// 1; `connections` on route 1's point 1, which carries `flags`.
    fn fork_network(flags: u32, connections: &[u32], gap: Option<usize>) -> Network {
        use crate::traffic_lanes::{Connection, Point, Route, LANES};
        let point = |x: f32, y: f32, flags: u32| Point {
            position: [x, y, 0.0],
            flags,
            half_width: 6.0,
            widths: [6.0; 2],
            length: 10.0,
            direction: [32_767, 0],
            tangent: [1.0, 0.0],
            connections: [u16::MAX; 2],
            lane_offset: [0; LANES],
            lane_speed: [17; LANES],
            fractions: [0; 2],
            coord: 0.0,
        };
        let mut net = Network::default();
        for k in 0..6 {
            let bits = if Some(k) == gap { 0 } else { 1 << 11 | 1 << 25 };
            net.points.push(point(
                10.0 * k as f32,
                0.0,
                if k == 1 { flags } else { bits },
            ));
        }
        for k in 0..6 {
            net.points
                .push(point(10.0 + 10.0 * k as f32, 50.0, 1 << 11 | 1 << 25));
        }
        for (slot, &bits) in connections.iter().enumerate() {
            net.points[1].connections[slot] = slot as u16;
            net.connections.push(Connection {
                at: (1, 1),
                to: (2, 0),
                flags: bits,
            });
        }
        let mut lanes = [false; LANES];
        lanes[2] = true;
        let route = |id: u16, first: usize| Route {
            id,
            name: String::new(),
            first,
            count: 6,
            lanes,
            enabled: true,
            kind: 0,
            bounds: [0.0; 4],
            header70: 0x40,
            sides: [0; 16],
        };
        net.routes = vec![route(1, 0), route(2, 6)];
        net.index_routes();
        net
    }

    fn walk(net: &Network) -> Option<(u16, usize)> {
        let from = RoadPoint {
            route: 0,
            point: 0,
            forward: true,
        };
        net.walk_queue(from, 25.0, true, &mut never)
            .map(|at| (net.routes[at.route].id, at.point))
    }

    #[test]
    fn the_walks_queue_on_made_up_roads() {
        let bits = 1 << 11 | 1 << 25;
        // A fork whose first nibble is 0 is walked before the straight; 7 after.
        assert_eq!(walk(&fork_network(bits, &[0x40], None)), Some((2, 1)));
        assert_eq!(walk(&fork_network(bits, &[0x47], None)), Some((1, 2)));
        // A dead end arrives at its own point.
        assert_eq!(walk(&fork_network(bits, &[0x23], None)), Some((1, 1)));
        // A join at a bit-25 point; without bit 25 it is a fork, the branch
        // at the back.
        assert_eq!(walk(&fork_network(bits, &[0x22], None)), Some((2, 1)));
        assert_eq!(walk(&fork_network(1 << 11, &[0x22], None)), Some((1, 2)));
        // A fork ends the path though the next connection is a join.
        assert_eq!(walk(&fork_network(bits, &[0x47, 0x22], None)), Some((1, 2)));
        // A point lacking bits 11, 25 and 27 drops the path; the queue empty.
        assert_eq!(walk(&fork_network(bits, &[], Some(2))), None);
    }

    #[test]
    fn the_walks_way() {
        let mut asked = false;
        assert!(walk_forward(FAST, false, &mut || {
            asked = true;
            0.0
        }));
        assert!(!asked);
        assert!(!walk_forward(FAST, true, &mut never));
        assert!(walk_forward(10.0, false, &mut || 0.5));
        assert!(!walk_forward(10.0, false, &mut || 0.49));
        assert!(walk_forward(30.0, false, &mut never));
    }

    #[test]
    fn the_nearer_rule() {
        assert!(nearer(true, 300.0, 300.0));
        assert!(!nearer(true, 300.0, 300.01));
        assert!(nearer(false, -300.0, -300.0));
        assert!(!nearer(false, -300.0, -300.01));
        assert!(nearer(true, -5.0, 1000.0));
        assert!(nearer(false, 5.0, -1000.0));
    }

    /// Free roam (`FREE_ROAM_PLACE.md`): `0x5DCC80` never holds outside
    /// race-route mode, and a fast player's walk runs along the route's
    /// point order, whatever bit 1 says.
    #[test]
    fn free_roam_walks_point_order_with_no_race_rules() {
        let Some(net) = network("RoutesFreeRoam.bin") else {
            return;
        };
        let ungated = (0..net.routes.len())
            .flat_map(|r| (0..net.routes[r].count).map(move |p| (r, p)))
            .filter(|&(r, p)| {
                net.point(r, p)
                    .is_some_and(|point| crate::traffic_drag::race_branch(&net, r, point))
            })
            .count();
        println!("race_branch alone on free roam's file: {ungated} points");
        let (mut tried, mut ahead, mut reversed) = (0, 0, 0);
        for (r, route) in net.routes.iter().enumerate() {
            if !route.enabled || route.kind != 0 || route.count < 40 {
                continue;
            }
            let point = route.count / 2;
            let start = RoadPoint {
                route: r,
                point,
                forward: true,
            };
            if branches(&net, start).len() != 1 {
                continue;
            }
            let p = net.point(r, point).unwrap();
            let query = Query {
                route: r,
                point,
                position: [p.position[0], p.position[1]],
                coord: 0.0,
                speed: 30.0,
                wrong_way: false,
                same: true,
                spacing: 30.0,
                lap: None,
                delta: None,
                race: false,
            };
            let mut cursor = 0;
            let found = place(
                &net,
                &query,
                &mut cursor,
                &mut |_, _, race_branch| {
                    assert!(!race_branch);
                    true
                },
                &mut || 0.99,
            );
            if let Some((_, fp, _)) = found.filter(|&(fr, _, _)| fr == r) {
                tried += 1;
                ahead += usize::from(fp > point);
                reversed += usize::from(route.reversed());
            }
            if tried >= 20 {
                break;
            }
        }
        println!("{tried} placements on their own route, {reversed} of them bit 1");
        assert!(tried > 0);
        assert_eq!(ahead, tried);
    }

    fn query(net: &Network, id: u16, point: usize, delta: Option<f32>) -> Query {
        let route = net.route_index(id).unwrap();
        let p = net.point(route, point).unwrap();
        Query {
            route,
            point,
            position: [p.position[0], p.position[1]],
            coord: p.coord,
            speed: 30.0,
            wrong_way: false,
            same: true,
            spacing: 85.0,
            lap: None,
            delta,
            race: true,
        }
    }

    /// `clear` passing all but the 250 m player test.
    fn player_test<'a>(net: &'a Network, q: &Query) -> impl FnMut(usize, usize, bool) -> bool + 'a {
        let (coord, position) = (q.coord, q.position);
        move |route, point, race_branch| {
            let p = net.point(route, point).unwrap();
            if race_branch {
                (p.coord - coord).abs() >= 250.0
            } else {
                (p.position[0] - position[0]).hypot(p.position[1] - position[1]) >= 250.0
            }
        }
    }

    #[test]
    fn the_placement_on_4001_forward() {
        let Some(net) = network("Routes4001F.bin") else {
            return;
        };
        for (id, point, cursor, expected) in [
            (400, 10, 0, (411, 22, 2)),
            (400, 10, 1, (400, 4, 2)),
            (351, 3, 1, (697, 3, 3)),
        ] {
            let q = query(&net, id, point, None);
            let mut cursor = cursor;
            let found = place(
                &net,
                &q,
                &mut cursor,
                &mut player_test(&net, &q),
                &mut || 0.0,
            );
            let found = found.map(|(route, point, lane)| (net.routes[route].id, point, lane));
            assert_eq!(found, Some(expected), "from {id}:{point}");
        }
        for cursor in [0, 1] {
            let q = query(&net, 400, 10, Some(260.0));
            let mut c = cursor;
            assert_eq!(
                place(&net, &q, &mut c, &mut player_test(&net, &q), &mut || 0.0),
                None
            );
            let q = query(&net, 400, 10, Some(600.0));
            let mut c = cursor;
            assert!(place(&net, &q, &mut c, &mut player_test(&net, &q), &mut || 0.0).is_some());
        }
    }

    #[test]
    fn the_scatters_pick_on_4001_forward() {
        let Some(net) = network("Routes4001F.bin") else {
            return;
        };
        assert_eq!(scatter_total(&net), 1892);
        let pick = |same, r| {
            scatter_point(&net, same, r).map(|(route, point)| (net.routes[route].id, point))
        };
        assert_eq!(pick(true, 5), Some((351, 7)));
        assert_eq!(pick(false, 5), Some((400, 17)));
        assert_eq!(pick(true, 11), Some((351, 1)));
        assert_eq!(pick(false, 11), Some((400, 11)));
        assert_eq!(pick(true, 1000), Some((698, 2)));
        assert_eq!(pick(false, 1000), Some((734, 7)));
        assert_eq!(pick(true, 0), None);
        assert_eq!(pick(false, 0), None);
        assert_eq!(pick(true, 1984), None);
    }

    #[test]
    fn the_pre_go_rule() {
        assert!(before_go(400.0, 0.0, 500.0, None));
        assert!(!before_go(500.0, 0.0, 500.0, None));
        assert!(before_go(-10.0, 0.0, 500.0, None));
        // On a lap of 3,000 m, 1,600 past the start is 1,400 behind it.
        assert!(before_go(1600.0, 0.0, 500.0, Some(3000.0)));
        assert!(!before_go(1400.0, 0.0, 500.0, Some(3000.0)));
    }
}
