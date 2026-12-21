//! What ground would the original put under a wheel at a point? Route A
//! (item 132): `original_ground::choose`, `0x5E72E0`'s rule, over the
//! original's collision triangles of every cooked record, beside the drawn
//! world's highest drive surface under the point for comparison.
//!
//! Usage:
//!   groundprobe <cooked-dir> <fingerprint-hex> [--walls R] <x,y,z> [x,y,z ...]
//!
//! Each point lists the original's polygons over it (height, flags, strictly
//! inside or on an edge, record), the one chosen, and the drawn world's.
//! With `--walls R`, also every chassis wall (`body_collision`) within R
//! metres of it in plan, drawn or original, with its corners: what the
//! chassis test meets there (run 0131 mark 3, item 140).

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
use std::env;
use std::fs;

const USAGE: &str =
    "Usage: groundprobe <cooked-dir> <fingerprint-hex> [--walls R] <x,y,z> [x,y,z ...]";

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let fingerprint = u64::from_str_radix(&args[1], 16).expect("fingerprint hex");
    let mut points = Vec::<[f32; 3]>::new();
    let mut walls = None::<f32>;
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        if arg == "--walls" {
            walls = rest.next().and_then(|value| value.parse().ok());
            continue;
        }
        let values: Vec<f32> = arg
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        if values.len() != 3 {
            eprintln!(
                "bad point {arg}
{USAGE}"
            );
            std::process::exit(2);
        }
        points.push([values[0], values[1], values[2]]);
    }
    // Every record's physics in one array, as the runtime merges them, its
    // records in order.
    let mut triangles = Vec::new();
    let mut owner = Vec::new();
    let mut names = std::collections::HashMap::<u32, String>::new();
    for record in 0..400usize {
        let path = record_cook::record_path(&args[0], record, fingerprint);
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        match record_cook::decode_record_wants(&bytes, fingerprint, Wants::PHYSICS) {
            Ok(cooked) => {
                for (hash, name) in cooked.names.entries {
                    names.entry(hash).or_insert(name);
                }
                for triangle in cooked.physics {
                    triangles.push(triangle);
                    owner.push(cooked.record);
                }
            }
            Err(error) => eprintln!("{path}: {error}"),
        }
    }
    println!("{} triangles", triangles.len());
    let contains = |t: &region_geometry::PhysicsTri, point: [f32; 3]| {
        let (lx, hx) =
            t.p.iter()
                .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[0]), h.max(p[0])));
        let (ly, hy) =
            t.p.iter()
                .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        point[0] >= lx && point[0] <= hx && point[1] >= ly && point[1] <= hy
    };
    for point in points {
        println!(
            "
({:.2}, {:.2}) at z {:.2}",
            point[0], point[1], point[2]
        );
        let candidates: Vec<usize> = (0..triangles.len())
            .filter(|&i| contains(&triangles[i], point))
            .collect();
        for &i in &candidates {
            let t = &triangles[i];
            if !region_geometry::is_original_ground(t) {
                continue;
            }
            let one = [i];
            let mut recent = original_ground::Recent::default();
            let alone = original_ground::choose(
                &mut recent,
                &triangles,
                &one,
                [point[0], point[1], -1.0e6],
            );
            if let Some(ground) = alone {
                println!(
                    "  original  {:8.3}  flags {:04X}  group {:02X}  record {}  triangle {}",
                    ground.height,
                    t.collision_flags,
                    t.collision_surface & 0xFF,
                    owner[i],
                    i
                );
            }
        }
        let mut recent = original_ground::Recent::default();
        match original_ground::choose(&mut recent, &triangles, &candidates, point) {
            Some(ground) => println!(
                "  chosen    {:8.3}  flags {:04X}  record {}",
                ground.height, triangles[ground.triangle].collision_flags, owner[ground.triangle]
            ),
            None => println!("  chosen    none"),
        }
        let drawn = candidates
            .iter()
            .filter(|&&i| triangles[i].drive_surface)
            .filter_map(|&i| {
                surface_height::triangle_height_at_xy(&triangles[i].p, [point[0], point[1]])
            })
            .filter(|&h| h <= point[2] + 1.0)
            .fold(None::<f32>, |best, h| Some(best.map_or(h, |b| b.max(h))));
        println!(
            "  drawn     {}",
            drawn.map_or("none".to_string(), |h| format!("{h:8.3}"))
        );
        let Some(reach) = walls else {
            continue;
        };
        for (i, t) in triangles.iter().enumerate() {
            if !t.body_collision {
                continue;
            }
            let near = (0..3)
                .map(|k| {
                    let a = t.p[k];
                    let b = t.p[(k + 1) % 3];
                    let e = [b[0] - a[0], b[1] - a[1]];
                    let l = e[0] * e[0] + e[1] * e[1];
                    let s = if l > 0.0 {
                        (((point[0] - a[0]) * e[0] + (point[1] - a[1]) * e[1]) / l).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    (point[0] - a[0] - e[0] * s).hypot(point[1] - a[1] - e[1] * s)
                })
                .fold(f32::INFINITY, f32::min);
            if near > reach {
                continue;
            }
            println!(
                "  wall {:5.2} m  {}  source {:08X} {}  flags {:04X}  barrier {}  record {}  triangle {}  ({:.2},{:.2},{:.2}) ({:.2},{:.2},{:.2}) ({:.2},{:.2},{:.2})",
                near,
                if t.original_collision { "original" } else { "drawn   " },
                t.collision_source,
                names.get(&t.collision_source).map_or("", String::as_str),
                t.collision_flags,
                t.barrier,
                owner[i],
                i,
                t.p[0][0], t.p[0][1], t.p[0][2],
                t.p[1][0], t.p[1][1], t.p[1][2],
                t.p[2][0], t.p[2][1], t.p[2][2],
            );
        }
    }
}
