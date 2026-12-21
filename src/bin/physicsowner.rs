//! Which records' cooked physics hold anything near a world point?
//!
//! The run log names the record the car is *in*, and the residency policy
//! keeps records by their rectangles, but a record's geometry does not stop
//! at its rectangle: terrain chunks, supplements and big objects spill over.
//! When the car goes through a wall, the first question is whether the wall
//! was resident at all, and that needs the record that owns the wall, not
//! the record the car was standing in.
//!
//! For each point this prints every record whose cooked physics has a
//! drive-surface or chassis-wall triangle within the radius, with counts,
//! the z range and the object names, and the record rectangles that contain
//! the point.
//!
//! Usage:
//!   physicsowner <cooked-dir> <fingerprint-hex> <x,y> [x,y ...] [--radius 3] [--faces]
//!
//! `--faces` lists each triangle as well: drive or wall, its corners and its
//! normal's upward share, for reading a kerb or a planter's shape.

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
use std::collections::BTreeMap;
use std::env;
use std::fs;

const USAGE: &str =
    "Usage: physicsowner <cooked-dir> <fingerprint-hex> <x,y> [x,y ...] [--radius 3] [--faces]";

/// Shortest XY distance from `point` to a triangle, zero inside it.
fn distance_to_triangle(point: [f32; 2], p: &[[f32; 3]; 3]) -> f32 {
    let a = [p[0][0], p[0][1]];
    let b = [p[1][0], p[1][1]];
    let c = [p[2][0], p[2][1]];
    let side = |u: [f32; 2], v: [f32; 2]| {
        (v[0] - u[0]) * (point[1] - u[1]) - (v[1] - u[1]) * (point[0] - u[0])
    };
    let (d0, d1, d2) = (side(a, b), side(b, c), side(c, a));
    // A wall's footprint is a line, and a sliver's is a point: every side test
    // then reads zero and the point would be "inside" wherever it is. Only a
    // footprint with area can contain anything; the edges below still measure
    // a wall's distance.
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area.abs() > 1.0e-6
        && ((d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0))
    {
        return 0.0;
    }
    let segment = |u: [f32; 2], v: [f32; 2]| {
        let edge = [v[0] - u[0], v[1] - u[1]];
        let length = edge[0] * edge[0] + edge[1] * edge[1];
        let t = if length > 0.0 {
            (((point[0] - u[0]) * edge[0] + (point[1] - u[1]) * edge[1]) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest = [u[0] + edge[0] * t, u[1] + edge[1] * t];
        (point[0] - closest[0]).hypot(point[1] - closest[1])
    };
    segment(a, b).min(segment(b, c)).min(segment(c, a))
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let directory = &args[0];
    let fingerprint = u64::from_str_radix(&args[1], 16).expect("fingerprint hex");
    let mut radius = 3.0f32;
    let mut faces = false;
    let mut points = Vec::<[f32; 2]>::new();
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        if arg == "--faces" {
            faces = true;
            continue;
        }
        if arg == "--radius" {
            radius = rest
                .next()
                .and_then(|v| v.parse().ok())
                .expect("--radius N");
            continue;
        }
        let mut parts = arg.split(',').map(|v| v.trim().parse::<f32>());
        match (parts.next(), parts.next()) {
            (Some(Ok(x)), Some(Ok(y))) => points.push([x, y]),
            _ => {
                eprintln!("bad point {arg}\n{USAGE}");
                std::process::exit(2);
            }
        }
    }

    let mut records = Vec::new();
    for record in 0..400usize {
        let path = record_cook::record_path(directory, record, fingerprint);
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        match record_cook::decode_record_wants(&bytes, fingerprint, Wants::PHYSICS) {
            Ok(cooked) => records.push(cooked),
            Err(error) => eprintln!("{path}: {error}"),
        }
    }
    println!("{} cooked records read", records.len());

    for point in points {
        println!("\n({:.1}, {:.1}) within {radius} m", point[0], point[1]);
        let containing = records
            .iter()
            .filter(|r| {
                let (low, high) = r.rect;
                point[0] >= low[0]
                    && point[0] <= high[0]
                    && point[1] >= low[1]
                    && point[1] <= high[1]
            })
            .map(|r| format!("{} {}", r.record, r.name))
            .collect::<Vec<_>>();
        println!("  rectangles containing it: {}", containing.join(", "));
        for cooked in &records {
            // name -> (drive count, wall count, z low, z high)
            let mut found = BTreeMap::<String, (usize, usize, f32, f32)>::new();
            for triangle in &cooked.physics {
                if !triangle.drive_surface && !triangle.body_collision {
                    continue;
                }
                if distance_to_triangle(point, &triangle.p) > radius {
                    continue;
                }
                let name = cooked.names.lookup(triangle.collision_source);
                let entry = found.entry(name.to_string()).or_insert((
                    0,
                    0,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                ));
                if triangle.drive_surface {
                    entry.0 += 1;
                }
                if triangle.body_collision {
                    entry.1 += 1;
                }
                for p in &triangle.p {
                    entry.2 = entry.2.min(p[2]);
                    entry.3 = entry.3.max(p[2]);
                }
            }
            if found.is_empty() {
                continue;
            }
            let (low, high) = cooked.rect;
            println!(
                "  record {} {}  rect ({:.0},{:.0})..({:.0},{:.0})",
                cooked.record, cooked.name, low[0], low[1], high[0], high[1]
            );
            for (name, (drive, wall, z0, z1)) in found {
                println!("    drive {drive:4} wall {wall:4}  z {z0:7.2}..{z1:7.2}  {name}");
            }
            if !faces {
                continue;
            }
            for triangle in &cooked.physics {
                if (!triangle.drive_surface && !triangle.body_collision)
                    || distance_to_triangle(point, &triangle.p) > radius
                {
                    continue;
                }
                let [a, b, c] = triangle.p;
                let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let n = [
                    ab[1] * ac[2] - ab[2] * ac[1],
                    ab[2] * ac[0] - ab[0] * ac[2],
                    ab[0] * ac[1] - ab[1] * ac[0],
                ];
                let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
                let corners = triangle
                    .p
                    .iter()
                    .map(|p| format!("({:.2} {:.2} {:.2})", p[0], p[1], p[2]))
                    .collect::<Vec<_>>()
                    .join(" ");
                println!(
                    "      {}{} up {:+.2} {corners} {}",
                    if triangle.drive_surface { "D" } else { "-" },
                    if triangle.body_collision { "W" } else { "-" },
                    n[2] / length,
                    cooked.names.lookup(triangle.collision_source)
                );
            }
        }
    }
}
