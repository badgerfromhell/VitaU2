//! The race's route-time table out of its roads (N16's Returned walk,
//! `tools/research-next/n16_route_walk_spec.json`; `0x5F6E70`).
//!
//! The race's table (`+0xC34`, `race_board::RouteTimes`) holds a progress
//! rate a 256th of a lap, which the board's gaps and a running racer's
//! projected finish sample. The original fills it by walking the race's own
//! roads (`Routes<track>F.bin` or `B`) from the start: the first road node
//! within 40 m of the start (`0x5E4080`), then node by node (`0x5DD550`).
//! At each node it projects the node onto the race's route; where the
//! road's side (`+0x70` bit 1) is open (`+0x74 + 8s` or `+0x75 + 8s`
//! nonzero) it projects the side's racing line a metre along the road
//! (`0x5DD2F0` forward, `0x5DD430` backward, `t` 0 and 1) and takes its
//! progress per second at the line's speed byte (`race_board::measure`).
//! The walk stops at a road's end, or past three quarters of the route
//! once the last projection is within 200 m past the finish, or after
//! 10,001 nodes. With no node near the start every bin takes the carried
//! `40 / scale`, the port's table until now.
//!
//! The side bit is the road file's own: the original re-votes it at race
//! setup from the road's projections (`0x5DD7E0`), which the port does not
//! run; the race's F and B files are authored for their way.

use crate::race_board::{Metric, RouteTimes};
use crate::race_route::{Checkpoints, Place, Progress, RaceRoute};
use crate::traffic_lanes::Network;

/// `0x88EA70` and `0x81E7FC`: `F(1 / 32767)`, the tangent words' scale
/// both ways (`0x7A4620`, `0x783490`).
const AXIS_SCALE: f32 = (1.0f64 / 32_767.0) as f32;
/// `0x7852AC`: the nearest search's skip factor.
const SKIP: f32 = -0.02;
/// `0x5E4080`'s radius from `0x5F6E70`.
pub const RADIUS: f32 = 40.0;
/// A node the walk may stand on (`+0x0C` bit 11).
const DRIVABLE: u32 = 0x800;
/// `0x5F6E70`'s stops: three quarters of the route (`0x785510`), the
/// finish's window (`0x78AAAC`) and the node cap.
const TRAVEL_SHARE: f64 = 0.75;
const FINISH_WINDOW: f32 = 200.0;
const NODE_CAP: u32 = 10_000;

fn f32_store(x: f64) -> f32 {
    x as f32
}

/// A node: its route's index in the network and its point within it.
pub type Node = (usize, usize);

/// `0x5E4080` through `0x5D9430` and `0x5E2E40`: the nearest drivable node
/// to `q` strictly within `radius`, its distance in 3D. The enabled roads
/// are searched by id, kind 0 first, each only while its box, grown by the
/// best distance so far, holds `q`; within a road a node far behind `q`
/// along its tangent skips the ones after it.
pub fn nearest(network: &Network, q: [f32; 3], radius: f32) -> Option<(Node, f32)> {
    let mut order: Vec<usize> = (0..network.routes.len())
        .filter(|&r| network.routes[r].header70 & 0x40 != 0)
        .collect();
    order.sort_by_key(|&r| (network.routes[r].kind != 0, network.routes[r].id));
    let mut best = radius;
    let mut owner = None;
    for r in order {
        let route = &network.routes[r];
        let [lx, ly, hx, hy] = route.bounds;
        let inside = |lo: f32, v: f32, hi: f32| {
            f64::from(lo) - f64::from(best) <= f64::from(v)
                && f64::from(v) <= f64::from(hi) + f64::from(best)
        };
        if !(inside(lx, q[0], hx) && inside(ly, q[1], hy)) {
            continue;
        }
        let mut local = best;
        let mut node = None;
        let mut i = 0usize;
        while i < route.count {
            let p = &network.points[route.first + i];
            let dx = f64::from(p.position[0]) - f64::from(q[0]);
            let dy = f64::from(p.position[1]) - f64::from(q[1]);
            let dz = f64::from(p.position[2]) - f64::from(q[2]);
            let d = (dx * dx + dy * dy + dz * dz).sqrt();
            let along = -((f64::from(q[0]) - f64::from(p.position[0]))
                * f64::from(p.direction[0])
                * f64::from(AXIS_SCALE)
                + (f64::from(q[1]) - f64::from(p.position[1]))
                    * f64::from(p.direction[1])
                    * f64::from(AXIS_SCALE));
            if d < f64::from(local) && p.flags & DRIVABLE != 0 {
                local = f32_store(d);
                node = Some(i);
            }
            let skip = (-2 - (along * f64::from(SKIP)).trunc() as i64).max(0) as usize;
            i += skip + 1;
        }
        if let Some(i) = node {
            owner = Some(((r, i), local));
            best = local;
        }
    }
    owner
}

/// The side a road's walk takes (`+0x70` bit 1): 0 its own way, 1 back.
pub fn side(network: &Network, route: usize) -> usize {
    (network.routes[route].header70 >> 1 & 1) as usize
}

/// Whether the walk samples a road's side (`+0x74 + 8s`, `+0x75 + 8s`).
pub fn side_open(network: &Network, route: usize, side: usize) -> bool {
    let sides = &network.routes[route].sides;
    sides[8 * side] != 0 || sides[8 * side + 1] != 0
}

/// A side's racing line's offset: its byte (`+0x22 + s`) over 128 of the
/// wider half-width, stored as a float.
pub fn lateral(network: &Network, (route, index): Node, side: usize) -> f32 {
    let p = &network.points[network.routes[route].first + index];
    let width = f64::from(p.widths[0].max(p.widths[1]));
    f32_store(f64::from(p.lane_offset[side]) / 128.0 * width)
}

/// `0x5DD2F0` (forward) and `0x5DD430` (back): the point `t` metres along
/// the node's tangent and `lateral` across it, each stage stored as a
/// float. Back takes the previous node's tangent turned round, and its
/// perpendicular the other way.
pub fn endpoint(
    network: &Network,
    (route, index): Node,
    back: bool,
    t: f32,
    lateral: f32,
) -> [f32; 2] {
    let first = network.routes[route].first;
    let node = &network.points[first + index];
    let source = if back && index > 0 {
        &network.points[first + index - 1]
    } else {
        node
    };
    let sign = if back { -1.0 } else { 1.0 };
    let axis = source
        .direction
        .map(|word| f32_store(sign * f64::from(word) * f64::from(AXIS_SCALE)));
    let perp = if back {
        [axis[1], -axis[0]]
    } else {
        [-axis[1], axis[0]]
    };
    let across = [0, 1]
        .map(|j| f32_store(f64::from(perp[j]) * f64::from(lateral) + f64::from(node.position[j])));
    [0, 1].map(|j| f32_store(f64::from(axis[j]) * f64::from(t) + f64::from(across[j])))
}

/// `0x5DD550` as the walk calls it (mode 0, no force, type 0 allowed): from
/// a drivable node, the first of its connections not of the walk's way
/// (bit 18 its way) and of kind 0 or 2 leads to its A end, bit 23 turning
/// the way round, unless it leads back to the node; otherwise the next node
/// the way goes, if there is one and it is drivable. `forward` is true for
/// the points' own order.
pub fn next_node(network: &Network, node: Node, forward: bool) -> Option<(Node, bool)> {
    let (route, index) = node;
    let first = network.routes[route].first;
    let point = &network.points[first + index];
    if point.flags & DRIVABLE == 0 {
        return None;
    }
    let mut target = node;
    let mut forward = forward;
    for &c in &point.connections {
        let Some(connection) = network.connections.get(usize::from(c)) else {
            continue;
        };
        let flags = connection.flags;
        if ((flags >> 18) & 1 != 0) == forward || !matches!(flags & 15, 0 | 2) {
            continue;
        }
        let Some(to) = network.route_index(connection.to.0) else {
            break;
        };
        target = (to, usize::from(connection.to.1));
        if flags & (1 << 23) != 0 {
            forward = !forward;
        }
        if target != node {
            return Some((target, forward));
        }
        break;
    }
    let (route, index) = target;
    let next = if forward {
        index.checked_add(1)
    } else {
        index.checked_sub(1)
    }?;
    let r = network.routes.get(route)?;
    if next >= r.count || network.points[r.first + next].flags & DRIVABLE == 0 {
        return None;
    }
    Some(((route, next), forward))
}

/// One projection's snapshot: the coordinate (`C24`), the lap's progress
/// at its share (`0x5EE9B0` of `C20 x 100`) and the road it fell on.
fn snapshot(route: &RaceRoute, checkpoints: &Checkpoints, place: &Place) -> (f32, f32, i32) {
    let percent = place.share * 100.0;
    (
        place.coordinate,
        Progress::fraction(route, checkpoints, percent),
        place.road(route),
    )
}

/// The walk's metrics from the node nearest `start`, or `None` with no node
/// within 40 m; `scale` the route's total.
pub fn metrics(
    network: &Network,
    route: &RaceRoute,
    checkpoints: &Checkpoints,
    start: [f32; 3],
    scale: f32,
) -> Option<Vec<Metric>> {
    let ((mut node, _), mut out) = (nearest(network, start, RADIUS)?, Vec::new());
    let mut place = Place::default();
    let mut travelled = 0.0f32;
    let finish = f32_store(f64::from(checkpoints.finish) * f64::from(0.01f32) * f64::from(scale));
    let mut counter = 0u32;
    loop {
        let (r, index) = node;
        let s = side(network, r);
        let first = network.routes[r].first;
        let here = network.points[first + index].position;
        route.project(&mut place, [here[0], here[1]]);
        if side_open(network, r, s) {
            let lat = lateral(network, node, s);
            let a = endpoint(network, node, s == 1, 0.0, lat);
            let b = endpoint(network, node, s == 1, 1.0, lat);
            route.project(&mut place, a);
            let (ca, pa, road_a) = snapshot(route, checkpoints, &place);
            route.project(&mut place, b);
            let (cb, pb, road_b) = snapshot(route, checkpoints, &place);
            out.push(Metric {
                progress_a: pa,
                progress_b: pb,
                chord_xy: f32_store(
                    (f64::from(a[0]) - f64::from(b[0])).hypot(f64::from(a[1]) - f64::from(b[1])),
                ),
                arc_delta: route.coordinate_delta(ca, cb),
                speed: network.points[first + index].lane_speed[s],
                road_a,
                road_b,
            });
        }
        let Some((next, _)) = next_node(network, node, s == 0) else {
            break;
        };
        let there = network.points[network.routes[next.0].first + next.1].position;
        let sum = f64::from(travelled)
            + (f64::from(here[0]) - f64::from(there[0]))
                .hypot(f64::from(here[1]) - f64::from(there[1]));
        travelled = f32_store(sum);
        if sum > f64::from(scale) * TRAVEL_SHARE {
            let delta = route.coordinate_delta(place.coordinate, finish);
            if (0.0..FINISH_WINDOW).contains(&delta) {
                break;
            }
        }
        let old = counter;
        counter += 1;
        if old > NODE_CAP {
            break;
        }
        node = next;
    }
    Some(out)
}

/// The race's table: the walk's, or the carried `40 / scale` in every bin
/// with no node near the start.
pub fn table(
    network: Option<&Network>,
    route: &RaceRoute,
    checkpoints: &Checkpoints,
    start: [f32; 3],
) -> Option<(RouteTimes, usize)> {
    let nodes = network
        .and_then(|network| metrics(network, route, checkpoints, start, route.total))
        .unwrap_or_default();
    RouteTimes::build(route.total, &nodes).map(|table| (table, nodes.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(file: &str) -> Option<Network> {
        let path = format!("../nfsu2/{file}");
        Network::parse(&std::fs::read(path).ok()?).ok()
    }

    /// A Bayview circuit's table from its roads: every bin a rate, most of
    /// them the roads' own rather than the carried start.
    #[test]
    fn a_circuits_table_comes_from_its_roads() {
        let Some(network) = network("TRACKS/ROUTESL4RA/Routes4014F.bin") else {
            return;
        };
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/Paths4014.bin") else {
            return;
        };
        let paths = crate::race_route::Paths::parse(&bytes).expect("paths");
        let route = RaceRoute::build(paths, 4014, &[]).expect("route");
        let start = [-227.290_85, 81.876_68, 7.179_691];
        let checkpoints = Checkpoints::of(&route, Some([start[0], start[1]]), None);
        let nodes = metrics(&network, &route, &checkpoints, start, route.total).expect("walk");
        assert!(nodes.len() > 100, "{}", nodes.len());
        let (table, _) = table(Some(&network), &route, &checkpoints, start).expect("table");
        let carried = (40.0f64 / f64::from(route.total)) as f32;
        let own = table.rates.iter().filter(|&&rate| rate != carried).count();
        assert!(own > 128, "{own} of 256 bins the roads'");
        assert!(table.period > 0.0 && table.period.is_finite());
    }
}
