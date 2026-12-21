//! Which of the original's own `0x34134` collision walls stand near a point?
//!
//! The runtime takes its chassis walls from the rendered world and none from
//! the original collision (`supplies_free_roam_chassis_wall` is false), so
//! "is this solid in the original" needs the original's walls listed on
//! their own. Every upright polygon within the radius, from every record,
//! with its flags, surface, material, height span and its corners
//! with their heights (a wall's top can climb: run 0131 mark 9).
//!
//! What it showed for run 0035: a lamp post is a 0.25 m hexagonal prism of
//! flags `0x121A` at the pole, and a median has a wall line of flags `0x1214`
//! along its outer kerb. Both are extruded through the whole world height
//! (z -125 to 157), which is why they cannot simply be switched on as walls.
//!
//! `--census` counts every upright polygon on the map by flags instead: how
//! many, how much length, how many are extruded through the whole world
//! (z +-4064), and how many a free-roam route crosses. A class of wall no
//! route crosses is a class the original fences drivable space with.
//!
//! `--facing` asks which way the group-0 upright polygons face, the
//! normal `0x5D7F10` gives them (`cross(s1 - s0, s2 - s0)`, a flag-4
//! polygon's slots stood to -2048, 2048, 2048, -2048), which is the normal
//! `0x593DF0` uses for a group-0 polygon whatever side the car is on: toward
//! the nearest free-roam route (within 25 m in plan), and toward the side
//! with the original's own ground at the wall's foot (1 m out each way, a
//! ground polygon within 0.6 m of the foot's height).
//!
//! Usage:
//!   origwalls <L4RA.BUN> <STREAML4RA.BUN> <x,y> [x,y ...] [--radius 2]
//!   origwalls <L4RA.BUN> <STREAML4RA.BUN> --census <RoutesFreeRoam.bin>
//!   origwalls <L4RA.BUN> <STREAML4RA.BUN> --facing <RoutesFreeRoam.bin>

#![allow(dead_code)]

#[path = "../route_network.rs"]
mod route_network;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_topology.rs"]
mod world_topology;

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;

fn segments_cross(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    let cross = |o: [f32; 2], p: [f32; 2], q: [f32; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    (cross(c, d, a) > 0.0) != (cross(c, d, b) > 0.0)
        && (cross(a, b, c) > 0.0) != (cross(a, b, d) > 0.0)
}

/// An upright polygon's line in plan: its longest edge.
fn plan_line(v: &[[f32; 3]; 4]) -> ([f32; 2], [f32; 2]) {
    (0..4)
        .map(|i| ([v[i][0], v[i][1]], [v[(i + 1) % 4][0], v[(i + 1) % 4][1]]))
        .max_by(|x, y| {
            (x.1[0] - x.0[0])
                .hypot(x.1[1] - x.0[1])
                .total_cmp(&(y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1]))
        })
        .unwrap()
}

fn is_upright(v: &[[f32; 3]; 4]) -> bool {
    let ab = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
    let ac = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    length > 1.0e-6 && (n[2] / length).abs() <= 0.55
}

#[derive(Default)]
struct Class {
    count: usize,
    length: f32,
    extruded: usize,
    crossed: usize,
    crossed_length: f32,
}

fn census(
    polygons: &[(usize, world_collision::CollisionPolygon)],
    routes: &route_network::RouteNetwork,
) {
    const CELL: f32 = 16.0;
    let cell = |p: [f32; 2]| ((p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32);
    let mut grid = HashMap::<(i32, i32), Vec<([f32; 2], [f32; 2])>>::new();
    for route in &routes.routes {
        for pair in route.points.windows(2) {
            let (a, b) = (pair[0].position, pair[1].position);
            let (lo, hi) = (
                cell([a[0].min(b[0]), a[1].min(b[1])]),
                cell([a[0].max(b[0]), a[1].max(b[1])]),
            );
            for cy in lo.1..=hi.1 {
                for cx in lo.0..=hi.0 {
                    grid.entry((cx, cy)).or_default().push((a, b));
                }
            }
        }
    }
    // By flags, and whether the polygon is in a race barrier group (its first
    // byte, `race_barriers`): the group-0 walls are the ones always standing.
    let mut classes = BTreeMap::<(u16, bool), Class>::new();
    for (_, polygon) in polygons {
        let v = &polygon.vertices;
        if !is_upright(v) {
            continue;
        }
        let (a, b) = plan_line(v);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let low = v.iter().map(|q| q[2]).fold(f32::INFINITY, f32::min);
        let high = v.iter().map(|q| q[2]).fold(f32::NEG_INFINITY, f32::max);
        let (lo, hi) = (
            cell([a[0].min(b[0]), a[1].min(b[1])]),
            cell([a[0].max(b[0]), a[1].max(b[1])]),
        );
        let mut crossed = false;
        'search: for cy in lo.1..=hi.1 {
            for cx in lo.0..=hi.0 {
                if let Some(segments) = grid.get(&(cx, cy)) {
                    if segments.iter().any(|&(c, d)| segments_cross(a, b, c, d)) {
                        crossed = true;
                        break 'search;
                    }
                }
            }
        }
        let class = classes
            .entry((polygon.flags, polygon.surface & 0xFF != 0))
            .or_default();
        class.count += 1;
        class.length += length;
        class.extruded += usize::from(low <= -4000.0 && high >= 4000.0);
        if crossed {
            class.crossed += 1;
            class.crossed_length += length;
        }
    }
    println!("upright polygons by flags: count, plan length, extruded, crossed by a route");
    let mut rows = classes.into_iter().collect::<Vec<_>>();
    rows.sort_by(|x, y| y.1.count.cmp(&x.1.count));
    for ((flags, grouped), class) in rows {
        println!(
            "  {flags:04X}{}  {:6}  {:9.0} m  extruded {:6}  crossed {:5} ({:7.0} m)",
            if grouped { " grouped" } else { "        " },
            class.count,
            class.length,
            class.extruded,
            class.crossed,
            class.crossed_length
        );
    }
}

/// The slots as `0x5D7F10` stands them, and their normal.
fn original_slots(polygon: &world_collision::CollisionPolygon) -> ([[f32; 3]; 4], [f32; 3]) {
    let mut v = polygon.vertices;
    if polygon.flags & 0x0400 != 0 {
        v[0][2] = -2048.0;
        v[1][2] = 2048.0;
        v[2][2] = 2048.0;
        v[3][2] = -2048.0;
    }
    let ab = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
    let ac = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1.0e-9);
    (v, [n[0] / l, n[1] / l, n[2] / l])
}

/// A ground polygon's height at a plan point, when the point is inside it.
fn ground_height(polygon: &world_collision::CollisionPolygon, p: [f32; 2]) -> Option<f32> {
    let v = &polygon.vertices;
    let count = if polygon.flags & 0x1000 != 0 { 4 } else { 3 };
    let mut sign = 0.0f32;
    for i in 0..count {
        let a = v[i];
        let b = v[(i + 1) % count];
        let c = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        if c.abs() < 1.0e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = c.signum();
        } else if c.signum() != sign {
            return None;
        }
    }
    let (_, n) = original_slots(polygon);
    if n[2].abs() < 0.5 {
        return None;
    }
    // The plane through slot 0.
    Some(v[0][2] - (n[0] * (p[0] - v[0][0]) + n[1] * (p[1] - v[0][1])) / n[2])
}

#[derive(Default)]
struct Facing {
    count: usize,
    route_toward: usize,
    route_away: usize,
    ground_front: usize,
    ground_back: usize,
    ground_both: usize,
    ground_none: usize,
}

fn facing(
    polygons: &[(usize, world_collision::CollisionPolygon)],
    routes: &route_network::RouteNetwork,
) {
    const CELL: f32 = 16.0;
    let cell = |p: [f32; 2]| ((p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32);
    let mut route_grid = HashMap::<(i32, i32), Vec<([f32; 2], [f32; 2])>>::new();
    for route in &routes.routes {
        for pair in route.points.windows(2) {
            let (a, b) = (pair[0].position, pair[1].position);
            let (lo, hi) = (
                cell([a[0].min(b[0]), a[1].min(b[1])]),
                cell([a[0].max(b[0]), a[1].max(b[1])]),
            );
            for cy in lo.1..=hi.1 {
                for cx in lo.0..=hi.0 {
                    route_grid.entry((cx, cy)).or_default().push((a, b));
                }
            }
        }
    }
    let mut ground_grid = HashMap::<(i32, i32), Vec<usize>>::new();
    for (index, (_, polygon)) in polygons.iter().enumerate() {
        if polygon.surface & 0xFF != 0 || is_upright(&polygon.vertices) {
            continue;
        }
        let v = &polygon.vertices;
        let lo = [
            v.iter().map(|q| q[0]).fold(f32::INFINITY, f32::min),
            v.iter().map(|q| q[1]).fold(f32::INFINITY, f32::min),
        ];
        let hi = [
            v.iter().map(|q| q[0]).fold(f32::NEG_INFINITY, f32::max),
            v.iter().map(|q| q[1]).fold(f32::NEG_INFINITY, f32::max),
        ];
        let (lo, hi) = (cell(lo), cell(hi));
        for cy in lo.1..=hi.1 {
            for cx in lo.0..=hi.0 {
                ground_grid.entry((cx, cy)).or_default().push(index);
            }
        }
    }
    let ground_at = |p: [f32; 2], z: f32| -> bool {
        ground_grid.get(&cell(p)).is_some_and(|list| {
            list.iter()
                .any(|&i| ground_height(&polygons[i].1, p).is_some_and(|h| (h - z).abs() <= 0.6))
        })
    };
    let mut classes = BTreeMap::<u16, Facing>::new();
    for (_, polygon) in polygons {
        if polygon.surface & 0xFF != 0 || !is_upright(&polygon.vertices) {
            continue;
        }
        let (_, n) = original_slots(polygon);
        let plan = [n[0], n[1]];
        let pl = plan[0].hypot(plan[1]);
        if pl < 0.5 {
            continue;
        }
        let plan = [plan[0] / pl, plan[1] / pl];
        let (a, b) = plan_line(&polygon.vertices);
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let class = classes.entry(polygon.flags).or_default();
        class.count += 1;
        // The nearest route point within 25 m.
        let mut best = (25.0f32, None::<[f32; 2]>);
        for cy in cell(mid).1 - 2..=cell(mid).1 + 2 {
            for cx in cell(mid).0 - 2..=cell(mid).0 + 2 {
                for &(c, d) in route_grid.get(&(cx, cy)).into_iter().flatten() {
                    let e = [d[0] - c[0], d[1] - c[1]];
                    let l = e[0] * e[0] + e[1] * e[1];
                    let t = if l > 0.0 {
                        (((mid[0] - c[0]) * e[0] + (mid[1] - c[1]) * e[1]) / l).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let q = [c[0] + e[0] * t, c[1] + e[1] * t];
                    let distance = (q[0] - mid[0]).hypot(q[1] - mid[1]);
                    if distance < best.0 {
                        best = (distance, Some(q));
                    }
                }
            }
        }
        if let Some(q) = best.1 {
            if (q[0] - mid[0]) * plan[0] + (q[1] - mid[1]) * plan[1] >= 0.0 {
                class.route_toward += 1;
            } else {
                class.route_away += 1;
            }
        }
        let foot = polygon
            .vertices
            .iter()
            .map(|q| q[2])
            .fold(f32::INFINITY, f32::min);
        let front = ground_at([mid[0] + plan[0], mid[1] + plan[1]], foot);
        let back = ground_at([mid[0] - plan[0], mid[1] - plan[1]], foot);
        match (front, back) {
            (true, true) => class.ground_both += 1,
            (true, false) => class.ground_front += 1,
            (false, true) => class.ground_back += 1,
            (false, false) => class.ground_none += 1,
        }
    }
    println!("group-0 upright polygons by flags: the normal toward the nearest route (25 m) or away; ground at the foot 1 m in front only, behind only, both, neither");
    let mut rows = classes.into_iter().collect::<Vec<_>>();
    rows.sort_by(|x, y| y.1.count.cmp(&x.1.count));
    for (flags, f) in rows {
        println!(
            "  {flags:04X}  {:6}  route toward {:6} away {:6}  ground front {:6} back {:6} both {:6} none {:6}",
            f.count, f.route_toward, f.route_away, f.ground_front, f.ground_back, f.ground_both, f.ground_none
        );
    }
}

fn segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let e = [b[0] - a[0], b[1] - a[1]];
    let l = e[0] * e[0] + e[1] * e[1];
    let t = if l > 0.0 {
        (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - e[0] * t).hypot(p[1] - a[1] - e[1] * t)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut radius = 2.0f32;
    let mut points = Vec::new();
    let mut census_routes = None::<String>;
    let mut facing_routes = None::<String>;
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        if arg == "--facing" {
            facing_routes = rest.next().cloned();
            continue;
        }
        if arg == "--census" {
            census_routes = rest.next().cloned();
            continue;
        }
        if arg == "--radius" {
            radius = rest.next().unwrap().parse()?;
            continue;
        }
        let (x, y) = arg.split_once(',').ok_or("x,y")?;
        points.push([x.parse::<f32>()?, y.parse::<f32>()?]);
    }
    let l4ra = fs::read(&args[0])?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let stream = fs::read(&args[1])?;
    let mut polygons = Vec::new();
    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        if let Ok(collision) = world_collision::parse_world_collision(bytes) {
            for polygon in collision.polygons {
                polygons.push((index, polygon));
            }
        }
    }
    println!("{} polygons", polygons.len());
    if let Some(path) = census_routes {
        let routes = route_network::parse_route_network(&fs::read(path)?)?;
        census(&polygons, &routes);
        return Ok(());
    }
    if let Some(path) = facing_routes {
        let routes = route_network::parse_route_network(&fs::read(path)?)?;
        facing(&polygons, &routes);
        return Ok(());
    }
    for point in points {
        println!("\n({:.1}, {:.1}) within {radius} m", point[0], point[1]);
        for (record, polygon) in &polygons {
            let v = polygon.vertices;
            let near = (0..4)
                .map(|i| {
                    let a = [v[i][0], v[i][1]];
                    let b = [v[(i + 1) % 4][0], v[(i + 1) % 4][1]];
                    segment_distance(point, a, b)
                })
                .fold(f32::INFINITY, f32::min);
            if near > radius {
                continue;
            }
            let low = v.iter().map(|q| q[2]).fold(f32::INFINITY, f32::min);
            let high = v.iter().map(|q| q[2]).fold(f32::NEG_INFINITY, f32::max);
            let ab = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
            let ac = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
            let n = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1.0e-6);
            if (n[2] / length).abs() > 0.55 {
                continue;
            }
            println!(
                "  rec {record:3} {near:5.2} m  flags {:04X} surface {:04X} material {:04X} unk {:04X} z {low:7.2}..{high:7.2}  ({:.2},{:.2},{:.2})-({:.2},{:.2},{:.2})-({:.2},{:.2},{:.2})-({:.2},{:.2},{:.2})",
                polygon.flags, polygon.surface, polygon.material, polygon.unknown,
                v[0][0], v[0][1], v[0][2], v[1][0], v[1][1], v[1][2], v[2][0], v[2][1], v[2][2], v[3][0], v[3][1], v[3][2],
            );
        }
    }
    Ok(())
}
