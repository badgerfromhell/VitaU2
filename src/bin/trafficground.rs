//! Where would a traffic car float (item 84, run 0133 marks 1 and 4: "Floating
//! car in this instance right here above me", "Just passed another floating
//! car")? A driving car stands on the drawn world's highest drive surface
//! under it within `SNAP_REACH` (1.5 m) of its route's height, and on the
//! route's height when there is none (`traffic::Traffic::drive`). This walks
//! every lane the traffic drives, every 2 m, over every cooked record's
//! physics at once (as if all were resident), and counts where that query
//! finds nothing: there the car is drawn at the route's line, and how far
//! that line stands over the road under it is printed.
//!
//! With circles `x,y,r`, the records whose ground carries the lanes inside
//! them are counted, to set against the run's resident records (a car whose
//! road is not resident is drawn on its route's line over nothing), and every
//! miss inside them is listed with the record under it.
//!
//! Usage:
//!   trafficground <cooked-dir> <fingerprint-hex> <RoutesFreeRoam.bin> [--reach R] [x,y,r ...]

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
#[path = "../original_ground.rs"]
mod original_ground;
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
#[path = "../traffic_lanes.rs"]
mod traffic_lanes;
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
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;

const USAGE: &str =
    "Usage: trafficground <cooked-dir> <fingerprint-hex> <RoutesFreeRoam.bin> [--reach R] [x,y,r ...]";
/// `traffic.rs`'s `SNAP_REACH`, and main's `+ 2.0` over the ceiling it asks.
const SNAP_REACH: f32 = 1.5;
const CEILING_EXTRA: f32 = 2.0;
const STEP: f32 = 2.0;
const CELL: f32 = 8.0;

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let fingerprint = u64::from_str_radix(&args[1], 16).expect("fingerprint hex");
    let network = traffic_lanes::Network::parse(&fs::read(&args[2]).expect("routes file"))
        .expect("routes parse");
    // `--reach R`: a wider snap to set against the runtime's, as the highest
    // surface under `R + 2` over the line within `R` of it, and as the
    // surface nearest the line within `R`.
    let mut wide = 3.0f32;
    if let Some(at) = args.iter().position(|arg| arg == "--reach") {
        wide = args
            .get(at + 1)
            .and_then(|v| v.parse().ok())
            .unwrap_or(wide);
    }
    let circles: Vec<[f32; 3]> = args[3..]
        .iter()
        .filter(|arg| arg.contains(','))
        .filter_map(|arg| {
            let v: Vec<f32> = arg
                .split(',')
                .filter_map(|v| v.trim().parse().ok())
                .collect();
            (v.len() == 3).then(|| [v[0], v[1], v[2]])
        })
        .collect();

    // Every record's drive surfaces, binned by 8 m cell.
    let mut triangles = Vec::new();
    let mut owner = Vec::new();
    for record in 0..400usize {
        let path = record_cook::record_path(&args[0], record, fingerprint);
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        match record_cook::decode_record_wants(&bytes, fingerprint, Wants::PHYSICS) {
            Ok(cooked) => {
                for triangle in cooked.physics {
                    if triangle.drive_surface {
                        triangles.push(triangle);
                        owner.push(cooked.record);
                    }
                }
            }
            Err(error) => eprintln!("{path}: {error}"),
        }
    }
    let mut grid = HashMap::<(i32, i32), Vec<usize>>::new();
    for (index, triangle) in triangles.iter().enumerate() {
        let (mut lx, mut ly, mut hx, mut hy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &triangle.p {
            lx = lx.min(p[0]);
            ly = ly.min(p[1]);
            hx = hx.max(p[0]);
            hy = hy.max(p[1]);
        }
        for cx in (lx / CELL).floor() as i32..=(hx / CELL).floor() as i32 {
            for cy in (ly / CELL).floor() as i32..=(hy / CELL).floor() as i32 {
                grid.entry((cx, cy)).or_default().push(index);
            }
        }
    }
    println!("{} drive-surface triangles", triangles.len());
    // The highest drive surface under a point at most `ceiling`, and its record.
    let top = |point: [f32; 2], ceiling: f32| -> Option<(f32, usize)> {
        let key = (
            (point[0] / CELL).floor() as i32,
            (point[1] / CELL).floor() as i32,
        );
        grid.get(&key)?
            .iter()
            .filter_map(|&i| {
                surface_height::triangle_height_at_xy(&triangles[i].p, point).map(|h| (h, owner[i]))
            })
            .filter(|&(h, _)| h <= ceiling)
            .max_by(|a, b| a.0.total_cmp(&b.0))
    };

    // Every drive surface's height under a point.
    let heights = |point: [f32; 2]| -> Vec<f32> {
        let key = (
            (point[0] / CELL).floor() as i32,
            (point[1] / CELL).floor() as i32,
        );
        grid.get(&key).map_or(Vec::new(), |cell| {
            cell.iter()
                .filter_map(|&i| surface_height::triangle_height_at_xy(&triangles[i].p, point))
                .collect()
        })
    };
    let (mut wide_moved, mut wide_misses, mut near_moved, mut near_misses) = (0usize, 0, 0, 0);
    let mut moved_listed = Vec::<String>::new();
    let mut samples = 0usize;
    let mut misses = 0usize;
    let mut no_road = 0usize;
    let mut by_route = BTreeMap::<String, (usize, usize, f32)>::new();
    let mut listed = Vec::<String>::new();
    // Inside the circles: the records whose drive surfaces carry the lanes,
    // with the samples' least and most height.
    let mut by_record = BTreeMap::<usize, (usize, f32, f32)>::new();
    for (route_index, route) in network.routes.iter().enumerate() {
        if !route.has_traffic() {
            continue;
        }
        for forward in [true, false] {
            for lane in route.lanes_toward(forward) {
                for segment in 0..route.count.saturating_sub(1) {
                    let length = network.segment_length(route_index, segment);
                    let steps = (length / STEP).ceil().max(1.0) as usize;
                    for step in 0..steps {
                        let place = traffic_lanes::Place {
                            route: route_index,
                            segment,
                            along: length * step as f32 / steps as f32,
                            forward,
                            lane,
                        };
                        let Some((position, _)) = network.locate(&place) else {
                            continue;
                        };
                        samples += 1;
                        let xy = [position[0], position[1]];
                        let road = position[2];
                        let snapped = top(xy, road + SNAP_REACH + CEILING_EXTRA)
                            .filter(|(h, _)| (h - road).abs() <= SNAP_REACH);
                        let inside = circles
                            .iter()
                            .any(|c| (position[0] - c[0]).hypot(position[1] - c[1]) <= c[2]);
                        let widened = top(xy, road + wide + CEILING_EXTRA)
                            .filter(|(h, _)| (h - road).abs() <= wide)
                            .map(|(h, _)| h);
                        let nearest = heights(xy)
                            .into_iter()
                            .filter(|h| (h - road).abs() <= wide)
                            .min_by(|a, b| (a - road).abs().total_cmp(&(b - road).abs()));
                        let now = snapped.map(|(h, _)| h);
                        for (rule, moved, missed) in [
                            (widened, &mut wide_moved, &mut wide_misses),
                            (nearest, &mut near_moved, &mut near_misses),
                        ] {
                            match (now, rule) {
                                (Some(a), Some(b)) if (a - b).abs() > 0.05 => {
                                    *moved += 1;
                                    if moved_listed.len() < 40 {
                                        moved_listed.push(format!(
                                            "  ({:8.1}, {:8.1}) {:<24} line {:7.2} now {:7.2} rule {:7.2}",
                                            position[0], position[1], route.name, road, a, b
                                        ));
                                    }
                                }
                                (_, None) => *missed += 1,
                                _ => {}
                            }
                        }
                        if let Some((height, record)) = snapped {
                            if inside {
                                let entry =
                                    by_record.entry(record).or_insert((0, f32::MAX, f32::MIN));
                                entry.0 += 1;
                                entry.1 = entry.1.min(height);
                                entry.2 = entry.2.max(height);
                            }
                            continue;
                        }
                        misses += 1;
                        // What is under it at all: the highest surface below
                        // the route's line, and any above it.
                        let below = top(xy, road);
                        let above = top(xy, road + 50.0).filter(|(h, _)| *h > road);
                        if below.is_none() && above.is_none() {
                            no_road += 1;
                        }
                        let gap = below.map_or(f32::NAN, |(h, _)| road - h);
                        let entry = by_route.entry(route.name.clone()).or_default();
                        entry.0 += 1;
                        if gap.is_finite() {
                            entry.2 = entry.2.max(gap);
                        }
                        if inside {
                            listed.push(format!(
                                "  ({:8.1}, {:8.1}) route {} {:<24} lane {} {}  line {:7.2}  below {}  above {}",
                                position[0],
                                position[1],
                                route.id,
                                route.name,
                                lane,
                                if forward { "fwd" } else { "back" },
                                road,
                                below.map_or("none".to_string(), |(h, r)| format!("{h:7.2} (record {r}, {:+.2})", h - road)),
                                above.map_or("none".to_string(), |(h, r)| format!("{h:7.2} (record {r}, {:+.2})", h - road)),
                            ));
                        }
                    }
                }
            }
        }
    }
    println!(
        "{samples} lane samples every {STEP} m; {misses} find no drive surface within {SNAP_REACH} m of the route's line ({no_road} none at all)"
    );
    println!(
        "Within {wide} m: the highest under the line + {} finds a different height (over 5 cm) at {wide_moved} samples where the runtime's finds one, and misses {wide_misses}; the nearest to the line, {near_moved} and {near_misses}",
        wide + CEILING_EXTRA
    );
    for line in &moved_listed {
        println!("{line}");
    }
    let mut worst: Vec<_> = by_route.into_iter().collect();
    worst.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    println!("Routes by misses (most first), and the most the line stands over the road below it:");
    for (name, (count, _, gap)) in worst.iter().take(40) {
        println!("  {count:5}  {name:<28} line up to {gap:.2} m over the road");
    }
    if !circles.is_empty() {
        println!("Inside the circles, the records under the lanes:");
        for (record, (count, low, high)) in &by_record {
            println!("  record {record:3}  {count:5} samples  z {low:7.1} .. {high:7.1}");
        }
        println!("Misses inside the circles: {}", listed.len());
        for line in listed.iter().take(400) {
            println!("{line}");
        }
    }
}
