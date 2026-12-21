//! Traffic on a drag strip (item 84, the push's groups 42 and 45): the
//! drag's recycler (`0x42F910`) and its placement (`0x42F800`, `0x42E620`),
//! on the race's own routes file (`Routes<id>F/B.bin`, `0x57F4F0`), and the
//! clearance and spacing every race's placement shares.
//!
//! **The original's**:
//! - The recycler runs from the go to the race's end (stage 4,
//!   `HCRACE_STAGE_RACING`), every [`PERIOD`] in a drag (`0x4098D0`), and
//!   takes up to [`CANDIDATES`] cars a tick, round robin (`0x42F9F4`). A car
//!   is a candidate when it is parked or no player lies within [`NEAR`] of
//!   race distance (`0x417BB0`, `0x409800`, `0x5F12A0`).
//! - The tick's spacing (`0x418240`): none (99999) with no traffic zone
//!   under the player, or while the player is under [`SLOW`] and any car
//!   within [`AHEAD`] of race distance stands under [`STOPPED`]
//!   (`0x4112A0`); else a draw in the zone's pair at the race's level.
//! - The placement (`0x42E620`): the same way as the race with the share
//!   `1 - track[+0x108 + 4 level]`; the nearest point at least [`AHEAD`]
//!   ahead in race coordinate that carries the way's placement bit
//!   (`0x417C60`, `0x5D8C90`); half the time the player's lane, else a drawn
//!   one the route carries (`0x410CA0`); the clearance by race distance or
//!   straight lines (`0x418110`, by the filed bits, [`race_branch`]); then
//!   on the route at the lane's speed (`0x42C950`).
//! - A drag's start row (`0x42E4A0`, the world's start) asks the same point
//!   with no position, `(k + try)` times the scatter's spacing ahead.
//! - Every race-distance difference is `0x5D5CD0`, wrapped on a lap
//!   ([`race_delta`]); a drag is a sprint.
//!
//! **Ours**: the one player's coordinate where `0x5F12A0` takes the least of
//! the players' (`+0xE4` has no writer read); and the draws, the traffic's
//! own xorshift where the original's `0x43C1C0` is the race's.

pub use crate::traffic_lanes::race_delta;
use crate::traffic_lanes::{Network, Point, Route};

/// `0x783BA4`: the recycler's period in a drag.
pub const PERIOD: f32 = 0.3;
/// `0x42FA16`: the candidates a tick takes in a drag.
pub const CANDIDATES: usize = 16;
/// `0x7E9720`: how far ahead a car is placed, and the stationary test's
/// reach.
pub const AHEAD: f32 = 250.0;
/// `0x785B80`: the race delta's slack in `0x5D8A80`.
pub const SLACK: f32 = 50.0;
/// `0x7852AC`: the skip's scale in `0x5D8C90`.
pub const SKIP: f32 = -0.02;
/// `0x78429C`: a player this near in race distance keeps a car.
pub const NEAR: f32 = 250.0;
/// `0x783BF4`: the player at this speed or more never holds the spacing.
pub const SLOW: f32 = 30.0;
/// `0x783BF0`: a car under this stands.
pub const STOPPED: f32 = 1.0;
/// `0x783BC8`: the share of placements in the player's lane.
pub const PLAYER_LANE: f32 = 0.5;
/// `0x410DA9`: the drawn lane's tries.
pub const LANE_TRIES: usize = 10;

/// `0x5D8C90`: the route's point to place at from `position` at race
/// coordinate `coord`, `ahead` metres on. Over the points in order, with
/// `delta = P.coord - coord` ([`race_delta`] on a lap),
/// `s = max(straight, |delta| - SLACK) - ahead` (`0x5D8A80`), or with no
/// position `delta - ahead` (`0x5D8CE0`'s null branch); the least `s >= 0`
/// of the points ahead (`delta > 0`) is kept, and after each point
/// `-2 - trunc(s x SKIP)` more are skipped when that is positive
/// (`0x75BED4` truncates). All in f32, as the x87 runs at 24 bits under
/// Direct3D 9: the skip's integer moves at exact multiples.
pub fn route_best(
    network: &Network,
    route: usize,
    position: Option<[f32; 2]>,
    coord: f32,
    ahead: f32,
    lap: Option<f32>,
) -> Option<usize> {
    let count = network.routes.get(route)?.count;
    let mut best: Option<(usize, f32)> = None;
    let mut index = 0usize;
    while index < count {
        let p = network.point(route, index)?;
        let delta = race_delta(p.coord, coord, lap);
        let s = match position {
            Some(position) => {
                let straight = (p.position[0] - position[0]).hypot(p.position[1] - position[1]);
                straight.max(delta.abs() - SLACK) - ahead
            }
            None => delta - ahead,
        };
        if s >= 0.0 && delta > 0.0 && best.is_none_or(|(_, least)| s < least) {
            best = Some((index, s));
        }
        let skip = -2 - (s * SKIP) as i32;
        index += 1 + usize::try_from(skip).unwrap_or(0);
    }
    best.map(|(index, _)| index)
}

/// `0x417C60`: the nearest point ahead to place a car at, over the enabled
/// roads (kind 0). A route's way is `same`, turned by its bit 1
/// ([`Route::reversed`]); the route must carry a lane that way
/// (`0x5D4480`), its [`route_best`] point must carry bit 25 when `same`,
/// else 26, and must not be its route's last point going its way nor its
/// first going against (`0x409520`). Of all routes, the least positive
/// race delta. Returns the route, the point and the way turned by bit 1
/// (`0x42E6D0`), which `0x410CA0` is asked with.
pub fn point_ahead(
    network: &Network,
    position: Option<[f32; 2]>,
    coord: f32,
    ahead: f32,
    same: bool,
    lap: Option<f32>,
) -> Option<(usize, usize, bool)> {
    let bit = if same { 1 << 25 } else { 1 << 26 };
    let mut best: Option<(usize, usize, bool, f32)> = None;
    for (index, route) in network.routes.iter().enumerate() {
        if !route.enabled || route.kind != 0 {
            continue;
        }
        let dir = same != route.reversed();
        if route.lanes_toward(dir).is_empty() {
            continue;
        }
        let Some(point) = route_best(network, index, position, coord, ahead, lap) else {
            continue;
        };
        let Some(p) = network.point(index, point) else {
            continue;
        };
        if p.flags & bit == 0 {
            continue;
        }
        if (dir && point + 1 == route.count) || (!dir && point == 0) {
            continue;
        }
        let delta = race_delta(p.coord, coord, lap);
        if delta > 0.0 && best.is_none_or(|(.., least)| delta < least) {
            best = Some((index, point, dir, delta));
        }
    }
    best.map(|(route, point, dir, _)| (route, point, dir))
}

/// `0x410CA0`'s drag branch: the lane a car is placed in on `route` going
/// `dir`. `draw` is asked once: under [`PLAYER_LANE`] the player's lane
/// (2 to 9) by its place in its class, in this way's class (base 2 with
/// `dir`, 6 without: lane 7 is 3 with `dir` and 7 without), when the route
/// carries it. Else `slot` is asked up to [`LANE_TRIES`] times for a slot
/// 0 to 3, and the first drawn the route carries is taken; with none, the
/// first slot it carries (4001F's 697:3, lanes 3 and 4, slots all 0: lane
/// 3). None when it carries no lane that way. Outside a drag there
/// is no player-lane draw (`0x410CBF`): pass no lane and a draw of 1.
pub fn lane(
    route: &Route,
    dir: bool,
    player_lane: Option<i32>,
    draw: &mut dyn FnMut() -> f32,
    slot: &mut dyn FnMut() -> usize,
) -> Option<usize> {
    let base = if dir { 2 } else { 6 };
    if draw() < PLAYER_LANE {
        if let Some(lane) = player_lane.filter(|lane| (2..=9).contains(lane)) {
            let class = (if lane < 6 { lane - 2 } else { lane - 6 }) as usize;
            if route.lanes[base + class] {
                return Some(base + class);
            }
        }
    }
    for _ in 0..LANE_TRIES {
        let lane = base + slot().min(3);
        if route.lanes[lane] {
            return Some(lane);
        }
    }
    (base..base + 4).find(|&lane| route.lanes[lane])
}

/// `0x5DCC80`, the race mode the caller's: whether the clearance measures
/// race distance at `point` of `route`: the route without bit 9
/// ([`Route::straight`]) and the point with bit 29 ([`Point::on_race`]).
/// A race file carries the race pass's bits as cooked (`0x5E41A0`), read as
/// filed. On 4201 routes 1 to 4 have bit 9, so every placement point of the
/// strip is straight. `0x5DCC80` is false outside race-route mode
/// (`0x5DCC80..0x5DCC87`): the caller gates it.
pub fn race_branch(network: &Network, route: usize, point: &Point) -> bool {
    network
        .routes
        .get(route)
        .is_some_and(|route| !route.straight())
        && point.on_race()
}

/// A car the clearance looks at: where it is, its race coordinate, and
/// whether it is traffic (descriptor 3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    pub position: [f32; 2],
    pub coord: f32,
    pub traffic: bool,
}

/// `0x418110` after its pre-go branch: whether `point` is clear to place
/// at. `cars` holds every other active car not parked (the racers and the
/// shown traffic but the one placed; before the go the player too). With
/// `race_branch` (`0x5DCC80`), the player within [`NEAR`] of race distance
/// refuses it (`0x409890`), and so does any car too near (`0x411060`):
/// traffic at `|delta| < spacing`, the player or a racer when the point is
/// `0 < point - its coord < spacing` ahead of it. Else straight lines: the
/// player within [`NEAR`] (`0x409840`), or any car within the spacing
/// either side (`0x410FC0`). Before the go the players are not tested
/// (`0x409845`, `0x409895`): `player` None.
pub fn clear(
    race_branch: bool,
    point: &Point,
    spacing: f32,
    player: Option<&Near>,
    cars: &[Near],
    lap: Option<f32>,
) -> bool {
    let at = [point.position[0], point.position[1]];
    let mut all = player.into_iter().chain(cars);
    if race_branch {
        if player.is_some_and(|player| race_delta(player.coord, point.coord, lap).abs() < NEAR) {
            return false;
        }
        !all.any(|car| {
            let delta = race_delta(point.coord, car.coord, lap);
            if car.traffic {
                delta.abs() < spacing
            } else {
                0.0 < delta && delta < spacing
            }
        })
    } else {
        let straight = |car: &Near| (car.position[0] - at[0]).hypot(car.position[1] - at[1]);
        if player.is_some_and(|player| straight(player) < NEAR) {
            return false;
        }
        !all.any(|car| straight(car) < spacing)
    }
}

/// `0x4112A0`: whether the spacing is held: the player under [`SLOW`] and
/// any car of `cars` (coord, speed), the player included by the caller and
/// parked traffic left out, under [`STOPPED`] within [`AHEAD`] of the
/// player's race coordinate.
pub fn stationary(
    player_speed: f32,
    player_coord: f32,
    cars: &[(f32, f32)],
    lap: Option<f32>,
) -> bool {
    player_speed < SLOW
        && cars.iter().any(|&(coord, speed)| {
            speed < STOPPED && race_delta(coord, player_coord, lap).abs() < AHEAD
        })
}

/// `0x418240`: the tick's spacing, None for 99999: no traffic zone under
/// the player (`zone_index` None), or [`stationary`]; else `draw` across the
/// zone's pair at the race's level.
pub fn spacing(
    zone_index: Option<usize>,
    pairs: &[[f32; 2]; 9],
    stationary: bool,
    draw: f32,
) -> Option<f32> {
    let pair = pairs.get(zone_index?)?;
    if stationary {
        return None;
    }
    Some(pair[0] + (pair[1] - pair[0]) * draw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traffic_lanes::LANES;

    const L4RB: &str = "../nfsu2/TRACKS/ROUTESL4RB";
    const L4RD: &str = "../nfsu2/TRACKS/ROUTESL4RD";

    fn network(dir: &str, name: &str) -> Option<Network> {
        Network::parse(&std::fs::read(format!("{dir}/{name}")).ok()?).ok()
    }

    fn point_at(position: [f32; 2], coord: f32, flags: u32) -> Point {
        Point {
            position: [position[0], position[1], 0.0],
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
            coord,
        }
    }

    fn route(id: u16, first: usize, count: usize, lanes: &[usize]) -> Route {
        let mut present = [false; LANES];
        for &lane in lanes {
            present[lane] = true;
        }
        Route {
            id,
            name: String::new(),
            first,
            count,
            lanes: present,
            enabled: true,
            kind: 0,
            bounds: [0.0; 4],
            header70: 0x40,
            sides: [0; 16],
        }
    }

    #[test]
    fn the_drag_files_with_placement_points() {
        for (dir, track) in [
            (L4RB, 4201),
            (L4RB, 4202),
            (L4RB, 4203),
            (L4RD, 4401),
            (L4RD, 4402),
            (L4RD, 4404),
        ] {
            for way in ["F", "B"] {
                let Some(net) = network(dir, &format!("Routes{track}{way}.bin")) else {
                    return;
                };
                assert!(net.has_placements(), "Routes{track}{way}");
            }
        }
        for track in [4211, 4212, 4213, 4221, 4222, 4223] {
            for way in ["F", "B"] {
                let net = network(L4RB, &format!("Routes{track}{way}.bin")).expect("the file");
                assert!(!net.has_placements(), "Routes{track}{way}");
            }
        }
        let free = network("../nfsu2/TRACKS/ROUTESL4RA", "RoutesFreeRoam.bin").expect("free roam");
        assert!(free.points.iter().all(|point| point.coord == 0.0));
        let f = network(L4RB, "Routes4201F.bin").expect("4201F");
        let one = f.route_index(1).expect("route 1");
        let r = &f.routes[one];
        let first = f.point(one, 0).unwrap().coord;
        let last = f.point(one, r.count - 1).unwrap().coord;
        assert!(
            (first - 18.7).abs() < 0.1 && (last - 1265.8).abs() < 0.1,
            "{first} {last}"
        );
    }

    /// The player at route point `point` of route id `id`, at its coord.
    fn from(net: &Network, id: u16, point: usize) -> ([f32; 2], f32) {
        let p = net.point(net.route_index(id).unwrap(), point).unwrap();
        ([p.position[0], p.position[1]], p.coord)
    }

    fn named(net: &Network, found: Option<(usize, usize, bool)>) -> Option<(u16, usize, bool)> {
        found.map(|(route, point, dir)| (net.routes[route].id, point, dir))
    }

    #[test]
    fn a_point_ahead_on_4201_forward() {
        let Some(net) = network(L4RB, "Routes4201F.bin") else {
            return;
        };
        for (point, expected) in [(0, (1, 7)), (5, (1, 11)), (20, (3, 0)), (24, (3, 5))] {
            let (position, coord) = from(&net, 1, point);
            let found = point_ahead(&net, Some(position), coord, AHEAD, true, None);
            assert_eq!(
                named(&net, found),
                Some((expected.0, expected.1, true)),
                "from 1:{point}"
            );
            assert_eq!(
                point_ahead(&net, Some(position), coord, AHEAD, false, None),
                None,
                "from 1:{point}"
            );
        }
        let (position, coord) = from(&net, 1, 0);
        let (route, point, _) =
            point_ahead(&net, Some(position), coord, AHEAD, true, None).unwrap();
        assert!((net.point(route, point).unwrap().coord - 305.2).abs() < 0.1);
    }

    #[test]
    fn a_point_ahead_on_4201_backward_and_none_on_4211() {
        let Some(net) = network(L4RB, "Routes4201B.bin") else {
            return;
        };
        let (position, coord) = from(&net, 1, 20);
        assert!((coord - 1313.5).abs() < 0.1, "{coord}");
        let found = point_ahead(&net, Some(position), coord, AHEAD, false, None);
        assert_eq!(named(&net, found), Some((1, 14, true)));
        let (route, point, _) = found.unwrap();
        assert!((net.point(route, point).unwrap().coord - 1608.4).abs() < 0.1);
        assert_eq!(
            point_ahead(&net, Some(position), coord, AHEAD, true, None),
            None
        );
        let (position, coord) = from(&net, 1, 5);
        assert!((coord - 2048.3).abs() < 0.1, "{coord}");
        assert_eq!(
            point_ahead(&net, Some(position), coord, AHEAD, false, None),
            None
        );
        assert_eq!(
            point_ahead(&net, Some(position), coord, AHEAD, true, None),
            None
        );
        let net = network(L4RB, "Routes4211F.bin").expect("4211F");
        let (position, coord) = from(&net, 204, 6);
        assert!((coord - 760.1).abs() < 0.1, "{coord}");
        assert_eq!(
            point_ahead(&net, Some(position), coord, AHEAD, false, None),
            None
        );
        assert_eq!(
            point_ahead(&net, Some(position), coord, AHEAD, true, None),
            None
        );
    }

    fn straight_route(coords: impl Fn(usize) -> f32) -> Network {
        let mut net = Network::default();
        net.points = (0..101)
            .map(|i| point_at([10.0 * i as f32, 0.0], coords(i), 1 << 25))
            .collect();
        net.routes = vec![route(1, 0, 101, &[2, 3])];
        net.index_routes();
        net
    }

    #[test]
    fn the_skip_runs_in_f32() {
        let net = straight_route(|i| 10.0 * i as f32);
        assert_eq!(
            route_best(&net, 0, Some([0.0, 0.0]), 0.0, AHEAD, None),
            Some(25)
        );
        for (at, expected) in [(92, Some(92)), (41, None), (93, None), (100, None)] {
            let net = straight_route(|i| if i == at { 1000.0 } else { 0.0 });
            assert_eq!(
                route_best(&net, 0, Some([0.0, 0.0]), 0.0, AHEAD, None),
                expected,
                "at {at}"
            );
        }
        // At 40, f32(150 x -0.02) is exactly -3: one skipped.
        assert_eq!((150.0f32 * SKIP) as i32, -3);
    }

    #[test]
    fn the_lane_as_0x410ca0() {
        let two = route(2, 0, 2, &[4, 5]);
        let mut never = || -> usize { panic!("no slot asked") };
        assert_eq!(lane(&two, true, Some(4), &mut || 0.4, &mut never), Some(4));
        let mut slots = [0, 0, 3].into_iter();
        assert_eq!(
            lane(&two, true, Some(3), &mut || 0.4, &mut || slots
                .next()
                .unwrap()),
            Some(5)
        );
        let mut asked = 0;
        let mut slot = || {
            asked += 1;
            1
        };
        // 0.6 takes no player lane: slot 1 is lane 3, not carried, ten
        // times; then the first carried, 4.
        assert_eq!(lane(&two, true, Some(4), &mut || 0.6, &mut slot), Some(4));
        assert_eq!(asked, LANE_TRIES);
        // Lane 7 maps to 3 with dir, not carried; slot 2 is lane 4.
        assert_eq!(lane(&two, true, Some(7), &mut || 0.4, &mut || 2), Some(4));
        let one = route(1, 0, 2, &[2, 3, 4, 5]);
        let mut count = 0;
        assert_eq!(
            lane(&one, false, Some(2), &mut || 0.4, &mut || {
                count += 1;
                0
            }),
            None
        );
        assert_eq!(count, LANE_TRIES);
    }

    /// The filed bits: routes 1 to 4 (bit 9) straight at every point,
    /// routes 100 to 103 (bit 29 on every point) by race distance.
    #[test]
    fn the_race_branch_on_4201() {
        for way in ["F", "B"] {
            let Some(net) = network(L4RB, &format!("Routes4201{way}.bin")) else {
                return;
            };
            for (id, expected) in [
                (1, false),
                (2, false),
                (3, false),
                (4, false),
                (100, true),
                (101, true),
                (102, true),
                (103, true),
            ] {
                let index = net.route_index(id).unwrap();
                for point in 0..net.routes[index].count {
                    let p = net.point(index, point).unwrap();
                    assert_eq!(race_branch(&net, index, p), expected, "{way} {id}:{point}");
                }
            }
        }
    }

    /// A drag's start row with no position (`0x42E4A0`'s call): the first
    /// point past `ahead` of race coordinate.
    #[test]
    fn the_null_position_takes_the_first_point_past_ahead() {
        let net = straight_route(|i| 10.0 * i as f32);
        assert_eq!(route_best(&net, 0, None, 0.0, 31.0, None), Some(4));
        assert_eq!(route_best(&net, 0, None, 0.0, 0.0, None), Some(1));
    }

    /// On a lap of 1,000 m a point at 990 lies 20 m behind one at 10.
    #[test]
    fn race_distance_wraps_on_a_lap() {
        assert_eq!(race_delta(990.0, 10.0, Some(1000.0)), -20.0);
        assert_eq!(race_delta(10.0, 990.0, Some(1000.0)), 20.0);
        assert_eq!(race_delta(990.0, 10.0, None), 980.0);
        let point = point_at([0.0, 0.0], 990.0, 1 << 29);
        let car = near([0.0, 0.0], 10.0, true);
        assert!(!clear(true, &point, 85.0, None, &[car], Some(1000.0)));
        assert!(clear(true, &point, 85.0, None, &[car], None));
    }

    fn near(position: [f32; 2], coord: f32, traffic: bool) -> Near {
        Near {
            position,
            coord,
            traffic,
        }
    }

    #[test]
    fn the_clearance_by_race_distance() {
        let point = point_at([1000.0, 0.0], 1000.0, 1 << 29);
        let player = |coord: f32| near([0.0, 0.0], coord, false);
        assert!(!clear(true, &point, 85.0, Some(&player(760.0)), &[], None));
        assert!(clear(true, &point, 85.0, Some(&player(740.0)), &[], None));
        for side in [-80.0, 80.0] {
            let car = near([0.0, 0.0], 1000.0 + side, true);
            assert!(!clear(true, &point, 85.0, Some(&player(0.0)), &[car], None));
        }
        let behind = near([0.0, 0.0], 940.0, false);
        assert!(!clear(
            true,
            &point,
            85.0,
            Some(&player(0.0)),
            &[behind],
            None
        ));
        let ahead = near([0.0, 0.0], 1060.0, false);
        assert!(clear(
            true,
            &point,
            85.0,
            Some(&player(0.0)),
            &[ahead],
            None
        ));
    }

    #[test]
    fn the_clearance_in_straight_lines() {
        let point = point_at([1000.0, 0.0], 1000.0, 0);
        let player = near([760.0, 0.0], -5000.0, false);
        assert!(!clear(false, &point, 85.0, Some(&player), &[], None));
        let player = near([0.0, 0.0], 990.0, false);
        assert!(clear(false, &point, 85.0, Some(&player), &[], None));
        let racer = near([1060.0, 0.0], 0.0, false);
        assert!(!clear(false, &point, 85.0, Some(&player), &[racer], None));
        let far = near([1000.0, 90.0], 1000.0, true);
        assert!(clear(false, &point, 85.0, Some(&player), &[far], None));
    }

    #[test]
    fn the_stationary_hold_and_the_spacing() {
        assert!(stationary(0.0, 100.0, &[(100.0, 0.0)], None));
        assert!(stationary(29.0, 0.0, &[(0.0, 29.0), (200.0, 0.5)], None));
        assert!(!stationary(29.0, 0.0, &[(0.0, 29.0), (300.0, 0.5)], None));
        assert!(!stationary(30.0, 0.0, &[(0.0, 30.0), (10.0, 0.0)], None));
        let mut pairs = [[0.0f32; 2]; 9];
        pairs[2] = [80.0, 95.0];
        assert_eq!(spacing(Some(2), &pairs, false, 0.5), Some(87.5));
        assert_eq!(spacing(None, &pairs, false, 0.5), None);
        assert_eq!(spacing(Some(2), &pairs, true, 0.5), None);
    }
}
