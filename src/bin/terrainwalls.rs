//! What the cook's "route partition" rule opens, and what it should.
//!
//! `region_cook` takes chassis collision off every near-vertical terrain face
//! whose names do not say WALL, TUNNEL, BRIDGE, RAIL, FENCE or BARRIER. Its
//! comment says the rule exists for streaming caps that cross the free-roam
//! route; the PC collision model it came from opened such a face only where a
//! `RoutesFreeRoam` centreline crossed it with road at the same height on both
//! sides. The Vita cook opens all of them, so a median's kerb, a retaining
//! wall and the lip of a raised lawn are all pass-through, and run 0035's
//! car drove into them and fell through.
//!
//! This counts every such face in the cooked map and sorts it by what is on
//! either side of it:
//!
//! - **seam**: drive surface on both sides within 0.33 m of each other - a cap
//!   between two chunks of the same ground, which nothing should hit;
//! - **step**: drive surface on both sides at different heights - a kerb, a
//!   median, a retaining wall;
//! - **edge**: drive surface on one side only - a cliff or the map's rim;
//! - **free**: none on either side within reach.
//!
//! and says, for each, how many cross a free-roam route centreline.
//!
//! Usage:
//!   terrainwalls <cooked-dir> <fingerprint-hex> <RoutesFreeRoam.bin> [--list N]
//!                [--before <cooked-dir> <fingerprint-hex>]
//!
//! `--before` names an earlier cook, so the faces this one closed can be told
//! from walls that were always solid.

#![allow(dead_code)]

#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../collision_source.rs"]
mod collision_source;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../drivable_sections.rs"]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../original_barriers.rs"]
mod original_barriers;
#[path = "../race_barriers.rs"]
mod race_barriers;
#[path = "../record_cook.rs"]
mod record_cook;
#[path = "../region_cook.rs"]
mod region_cook;
#[path = "../region_geometry.rs"]
mod region_geometry;
#[path = "../route_network.rs"]
mod route_network;
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vecmath.rs"]
mod vecmath;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../vita_supplements.rs"]
mod vita_supplements;
#[path = "../world.rs"]
mod world;
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_effects.rs"]
mod world_effects;
#[path = "../world_flares.rs"]
mod world_flares;
#[path = "../world_lights.rs"]
mod world_lights;
#[path = "../world_region.rs"]
mod world_region;
#[path = "../world_scene.rs"]
mod world_scene;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_topology.rs"]
mod world_topology;
#[path = "../world_tpk.rs"]
mod world_tpk;

use record_cook::Wants;
use region_geometry::PhysicsTri;
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;

const USAGE: &str =
    "Usage: terrainwalls <cooked-dir> <fingerprint-hex> <RoutesFreeRoam.bin> [--list N]";

/// How far either side of a face to look for ground, metres.
const PROBE_OFFSET: f32 = 0.6;
/// Two sides closer than this are one surface.
const SEAM_TOLERANCE: f32 = 0.33;
/// How far a route centreline may pass from a face and still cross it.
const ROUTE_REACH: f32 = 0.9;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kind {
    Seam,
    Step,
    Edge,
    Free,
}

fn is_wall(triangle: &PhysicsTri) -> Option<([f32; 2], [f32; 2], f32, f32)> {
    let p = &triangle.p;
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length < 1e-4 || (n[2] / length).abs() >= surface_height::DRIVE_SURFACE_MIN_UP {
        return None;
    }
    let low = p.iter().map(|q| q[2]).fold(f32::INFINITY, f32::min);
    let high = p.iter().map(|q| q[2]).fold(f32::NEG_INFINITY, f32::max);
    if high - low <= 0.18 {
        return None;
    }
    // The longest edge in plan is the wall's line, as the chassis test takes it.
    let edges = [(0usize, 1usize), (1, 2), (2, 0)];
    let (a, b) = edges
        .iter()
        .map(|&(i, j)| ([p[i][0], p[i][1]], [p[j][0], p[j][1]]))
        .max_by(|x, y| {
            let dx = (x.1[0] - x.0[0]).hypot(x.1[1] - x.0[1]);
            let dy = (y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1]);
            dx.total_cmp(&dy)
        })?;
    if (b[0] - a[0]).hypot(b[1] - a[1]) < 0.05 {
        return None;
    }
    Some((a, b, low, high))
}

/// A face's identity across two cooks: its nine coordinates, bit for bit.
fn face_key(triangle: &PhysicsTri) -> [u32; 9] {
    let p = &triangle.p;
    [
        p[0][0].to_bits(),
        p[0][1].to_bits(),
        p[0][2].to_bits(),
        p[1][0].to_bits(),
        p[1][1].to_bits(),
        p[1][2].to_bits(),
        p[2][0].to_bits(),
        p[2][1].to_bits(),
        p[2][2].to_bits(),
    ]
}

struct DriveGrid {
    cells: HashMap<(i32, i32), Vec<(usize, usize)>>,
}

impl DriveGrid {
    fn build(records: &[(usize, Vec<PhysicsTri>)]) -> Self {
        let mut cells = HashMap::<(i32, i32), Vec<(usize, usize)>>::new();
        for (slot, (_, triangles)) in records.iter().enumerate() {
            for (index, triangle) in triangles.iter().enumerate() {
                if !triangle.drive_surface {
                    continue;
                }
                let xs = triangle.p.map(|q| q[0]);
                let ys = triangle.p.map(|q| q[1]);
                let low = region_geometry::fine_cell([
                    xs.iter().copied().fold(f32::INFINITY, f32::min),
                    ys.iter().copied().fold(f32::INFINITY, f32::min),
                ]);
                let high = region_geometry::fine_cell([
                    xs.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                    ys.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                ]);
                if (high.0 - low.0 + 1) * (high.1 - low.1 + 1) > 400 {
                    continue;
                }
                for cy in low.1..=high.1 {
                    for cx in low.0..=high.0 {
                        cells.entry((cx, cy)).or_default().push((slot, index));
                    }
                }
            }
        }
        Self { cells }
    }

    /// The drivable heights at a point, within a window, from every record.
    fn heights(
        &self,
        records: &[(usize, Vec<PhysicsTri>)],
        point: [f32; 2],
        low: f32,
        high: f32,
    ) -> Vec<f32> {
        let mut out = Vec::new();
        if let Some(held) = self.cells.get(&region_geometry::fine_cell(point)) {
            for &(slot, index) in held {
                let triangle = &records[slot].1[index];
                let p = &triangle.p;
                let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
                let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
                let nz = u[0] * v[1] - u[1] * v[0];
                let length = {
                    let nx = u[1] * v[2] - u[2] * v[1];
                    let ny = u[2] * v[0] - u[0] * v[2];
                    (nx * nx + ny * ny + nz * nz).sqrt()
                };
                if length < 1e-6 || (nz / length).abs() < surface_height::DRIVE_SURFACE_MIN_UP {
                    continue;
                }
                if let Some(height) = surface_height::triangle_height_at_xy(p, point) {
                    if height >= low && height <= high {
                        out.push(height);
                    }
                }
            }
        }
        out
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

fn segments_cross(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    let cross = |o: [f32; 2], p: [f32; 2], q: [f32; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let fingerprint = u64::from_str_radix(&args[1], 16).expect("fingerprint hex");
    let list = args
        .iter()
        .position(|a| a == "--list")
        .and_then(|at| args.get(at + 1))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let routes = route_network::parse_route_network(&fs::read(&args[2]).expect("routes"))
        .expect("parse routes");
    // Route segments, binned by 12 m cell.
    let mut route_cells = HashMap::<(i32, i32), Vec<([f32; 2], [f32; 2])>>::new();
    let mut route_segments = 0usize;
    for route in &routes.routes {
        for pair in route.points.windows(2) {
            let (a, b) = (pair[0].position, pair[1].position);
            route_segments += 1;
            let low = region_geometry::fine_cell([a[0].min(b[0]) - 1.0, a[1].min(b[1]) - 1.0]);
            let high = region_geometry::fine_cell([a[0].max(b[0]) + 1.0, a[1].max(b[1]) + 1.0]);
            for cy in low.1..=high.1 {
                for cx in low.0..=high.0 {
                    route_cells.entry((cx, cy)).or_default().push((a, b));
                }
            }
        }
    }

    // `--before DIR FP`: the faces an earlier cook left open, so the report
    // can single out the ones this cook closed.
    let before = args.iter().position(|a| a == "--before").map(|at| {
        let dir = args.get(at + 1).expect("--before DIR FP");
        let fp = u64::from_str_radix(args.get(at + 2).expect("--before DIR FP"), 16)
            .expect("--before fingerprint hex");
        let mut open = std::collections::HashSet::<[u32; 9]>::new();
        for record in 0..400usize {
            let Ok(bytes) = fs::read(record_cook::record_path(dir, record, fp)) else {
                continue;
            };
            if let Ok(cooked) = record_cook::decode_record_wants(&bytes, fp, Wants::PHYSICS) {
                for t in cooked.physics.iter().filter(|t| !t.body_collision) {
                    open.insert(face_key(t));
                }
            }
        }
        open
    });
    let mut records = Vec::<(usize, Vec<PhysicsTri>)>::new();
    let mut names = BTreeMap::<usize, collision_source::CollisionSourceNames>::new();
    for record in 0..400usize {
        let path = record_cook::record_path(&args[0], record, fingerprint);
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if let Ok(cooked) = record_cook::decode_record_wants(&bytes, fingerprint, Wants::PHYSICS) {
            names.insert(record, cooked.names);
            records.push((record, cooked.physics));
        }
    }
    let grid = DriveGrid::build(&records);
    println!(
        "{} records, {} route segments in {} routes",
        records.len(),
        route_segments,
        routes.routes.len()
    );

    let mut counts = BTreeMap::<(Kind, bool), usize>::new();
    let mut step_heights = Vec::<f32>::new();
    let mut by_object = BTreeMap::<String, (usize, usize)>::new();
    let mut listed = 0usize;
    // Closed terrain faces that the whole map's ground calls seams: the cook
    // saw less ground than this does, and each one is a candidate phantom
    // wall. What matters is how far its top stands above the ground it
    // separates, since the chassis rides over anything within 0.20 m.
    let mut closed_seams = Vec::<(f32, bool, usize, [f32; 2], String)>::new();
    for (record, triangles) in &records {
        let names = &names[record];
        for triangle in triangles {
            let newly_closed = before
                .as_ref()
                .is_none_or(|open| open.contains(&face_key(triangle)));
            if triangle.body_collision && triangle.drive_surface && newly_closed {
                let name = names.lookup(triangle.collision_source);
                let object = name.split('/').next().unwrap_or("");
                if world_semantics::object_family(object) == world_semantics::ObjectFamily::Terrain
                {
                    if let Some((a, b, low, high)) = is_wall(triangle) {
                        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                        let edge = [b[0] - a[0], b[1] - a[1]];
                        let length = edge[0].hypot(edge[1]);
                        let normal = [-edge[1] / length, edge[0] / length];
                        let side = |sign: f32| {
                            grid.heights(
                                &records,
                                [
                                    mid[0] + normal[0] * PROBE_OFFSET * sign,
                                    mid[1] + normal[1] * PROBE_OFFSET * sign,
                                ],
                                low - 1.0,
                                high + 0.3,
                            )
                            .into_iter()
                            .fold(None::<f32>, |best, h| Some(best.map_or(h, |b| b.max(h))))
                        };
                        if let (Some(l), Some(r)) = (side(1.0), side(-1.0)) {
                            if (l - r).abs() <= SEAM_TOLERANCE {
                                let crosses = route_cells
                                    .get(&region_geometry::fine_cell(mid))
                                    .is_some_and(|segments| {
                                        segments.iter().any(|&(c, d)| {
                                            segments_cross(a, b, c, d)
                                                || segment_distance(mid, c, d) <= ROUTE_REACH
                                        })
                                    });
                                closed_seams.push((
                                    high - l.max(r),
                                    crosses,
                                    *record,
                                    mid,
                                    name.to_string(),
                                ));
                            }
                        }
                    }
                }
                continue;
            }
            if triangle.body_collision || !triangle.drive_surface {
                continue;
            }
            let name = names.lookup(triangle.collision_source);
            let object = name.split('/').next().unwrap_or("");
            if world_semantics::object_family(object) != world_semantics::ObjectFamily::Terrain {
                continue;
            }
            let Some((a, b, low, high)) = is_wall(triangle) else {
                continue;
            };
            let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
            let edge = [b[0] - a[0], b[1] - a[1]];
            let length = edge[0].hypot(edge[1]);
            let normal = [-edge[1] / length, edge[0] / length];
            let side = |sign: f32| {
                let point = [
                    mid[0] + normal[0] * PROBE_OFFSET * sign,
                    mid[1] + normal[1] * PROBE_OFFSET * sign,
                ];
                grid.heights(&records, point, low - 1.0, high + 0.3)
                    .into_iter()
                    .fold(None::<f32>, |best, h| Some(best.map_or(h, |b| b.max(h))))
            };
            let (left, right) = (side(1.0), side(-1.0));
            let kind = match (left, right) {
                (Some(l), Some(r)) if (l - r).abs() <= SEAM_TOLERANCE => Kind::Seam,
                (Some(l), Some(r)) => {
                    step_heights.push((l - r).abs());
                    Kind::Step
                }
                (Some(_), None) | (None, Some(_)) => Kind::Edge,
                (None, None) => Kind::Free,
            };
            let crosses = route_cells
                .get(&region_geometry::fine_cell(mid))
                .is_some_and(|segments| {
                    segments.iter().any(|&(c, d)| {
                        segments_cross(a, b, c, d) || segment_distance(mid, c, d) <= ROUTE_REACH
                    })
                });
            *counts.entry((kind, crosses)).or_default() += 1;
            if kind == Kind::Step || kind == Kind::Edge {
                let entry = by_object.entry(object.to_string()).or_default();
                entry.0 += 1;
                if crosses {
                    entry.1 += 1;
                }
            }
            if listed < list && kind == Kind::Step && !crosses {
                listed += 1;
                println!(
                    "  step record {record:3} at ({:.1}, {:.1}) z {low:.2}..{high:.2} sides {:?}/{:?} {name}",
                    mid[0], mid[1], left, right
                );
            }
        }
    }
    println!("\nterrain faces the cook opens, by what is either side:");
    for kind in [Kind::Seam, Kind::Step, Kind::Edge, Kind::Free] {
        let off = counts.get(&(kind, false)).copied().unwrap_or(0);
        let on = counts.get(&(kind, true)).copied().unwrap_or(0);
        println!(
            "  {:6} {:7} faces, {:6} of them on a free-roam route",
            format!("{kind:?}"),
            off + on,
            on
        );
    }
    step_heights.sort_by(f32::total_cmp);
    if !step_heights.is_empty() {
        let q = |f: f32| step_heights[((step_heights.len() - 1) as f32 * f) as usize];
        println!(
            "  step heights: p10 {:.2} p50 {:.2} p90 {:.2} max {:.2} m",
            q(0.1),
            q(0.5),
            q(0.9),
            q(1.0)
        );
    }
    let standing = closed_seams.iter().filter(|seam| seam.0 > 0.20).count();
    let standing_on_route = closed_seams
        .iter()
        .filter(|seam| seam.0 > 0.20 && seam.1)
        .count();
    println!(
        "\nclosed terrain faces the whole map calls seams: {} ({} standing more than 0.20 m \
above the ground, {} of those on a free-roam route)",
        closed_seams.len(),
        standing,
        standing_on_route
    );
    closed_seams.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (above, on_route, record, at, name) in closed_seams.iter().take(list.max(10)) {
        println!(
            "  record {record:3} at ({:.1}, {:.1}) top {above:+.2} m{} {name}",
            at[0],
            at[1],
            if *on_route { " ON ROUTE" } else { "" }
        );
    }
    println!("\nsteps and edges by object (top 25):");
    let mut objects = by_object.into_iter().collect::<Vec<_>>();
    objects.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (object, (faces, on_route)) in objects.into_iter().take(25) {
        println!("  {faces:6} ({on_route:5} on a route)  {object}");
    }
}
