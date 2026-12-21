//! Why the chassis query costs about 8.5 ms a step at the dyno's anchor
//! (runs 0337, 0338: `chassis_query_ms` 51 over 6 steps with the car held
//! on the rollers, against 0.5 a step on the test track 107 m away): the
//! collision grid's candidates in the chassis box at each point, how many
//! are the original's polygons, how many come from the global list and the
//! coarse cells, and the sources that fill it; and the same box through
//! the grid's own lists of the original's polygons (`gather_original`,
//! what a car reads with Drawn walls No one).
//!
//! Usage: dynochassis <cooked-dir> <fingerprint-hex> <x,y,heading-deg> [x,y,heading-deg ...]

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
use std::collections::HashMap;
use std::env;
use std::fs;
use std::time::Instant;

const USAGE: &str = "Usage: dynochassis <cooked-dir> <fingerprint-hex> <x,y,heading-deg> [...]";

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let fingerprint = u64::from_str_radix(&args[1], 16).expect("fingerprint hex");
    let mut triangles = Vec::new();
    let mut names = HashMap::<u32, String>::new();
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
                triangles.extend(cooked.physics);
            }
            Err(error) => eprintln!("{path}: {error}"),
        }
    }
    let grid = region_geometry::build_collision_grid(&triangles);
    println!(
        "{} triangles, {} global, {} fine cells, {} coarse cells",
        triangles.len(),
        grid.global_triangles.len(),
        grid.cells.len(),
        grid.coarse_cells.len()
    );
    for arg in &args[2..] {
        let v: Vec<f32> = arg
            .split(',')
            .filter_map(|s| s.trim().parse().ok())
            .collect();
        if v.len() != 3 {
            eprintln!("bad point {arg}\n{USAGE}");
            std::process::exit(2);
        }
        let heading = v[2].to_radians();
        let forward = [heading.cos(), heading.sin()];
        // `player_physics::chassis_query_box`: the body's reach and the pad.
        let ex = forward[0].abs() * 1.15 + 0.72 + 1.5;
        let ey = forward[1].abs() * 1.15 + 0.72 + 1.5;
        let low = [v[0] - ex, v[1] - ey];
        let high = [v[0] + ex, v[1] + ey];
        let mut out = Vec::new();
        let started = Instant::now();
        for _ in 0..100 {
            grid.gather(low, high, &mut out);
        }
        let gather_us = started.elapsed().as_secs_f64() * 1.0e6 / 100.0;
        let original = out
            .iter()
            .filter(|&&i| triangles[i].original_collision)
            .count();
        // The grid's own lists of the original's polygons, what a car that
        // meets no drawn wall reads (`CollisionGrid::gather_original`).
        let mut own = Vec::new();
        let started = Instant::now();
        for _ in 0..100 {
            grid.gather_original(low, high, &mut own);
        }
        let own_us = started.elapsed().as_secs_f64() * 1.0e6 / 100.0;
        assert_eq!(own.len(), original, "the original's lists at {arg}");
        let fine: usize = {
            let mut n = 0;
            for (key, held) in &grid.cells {
                let x0 = (low[0] / 12.0).floor() as i32;
                let x1 = (high[0] / 12.0).floor() as i32;
                let y0 = (low[1] / 12.0).floor() as i32;
                let y1 = (high[1] / 12.0).floor() as i32;
                if (x0..=x1).contains(&key.0) && (y0..=y1).contains(&key.1) {
                    n += held.len();
                }
            }
            n
        };
        println!(
            "\n({:.1}, {:.1}) heading {:.0}: {} candidates, {} original, {} from fine cells, gather {:.0} us on this host, the original's lists {:.1} us",
            v[0], v[1], v[2], out.len(), original, fine, gather_us, own_us
        );
        let mut by_source = HashMap::<(u32, bool, bool), usize>::new();
        for &i in &out {
            let t = &triangles[i];
            *by_source
                .entry((
                    t.collision_source,
                    t.original_collision,
                    grid.global_triangles.contains(&i),
                ))
                .or_default() += 1;
        }
        let mut rows: Vec<_> = by_source.into_iter().collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1));
        for ((source, original, global), count) in rows.into_iter().take(12) {
            println!(
                "  {count:6}  {source:08X} {:32} {} {}",
                names.get(&source).map_or("", String::as_str),
                if original { "original" } else { "drawn" },
                if global { "global" } else { "" }
            );
        }
    }
}
