//! Which of the original's `0x0200` polygons stamp a car that strikes them
//! in the port, and which stand in the cook's own walls instead?
//!
//! `0x5B5050` stamps a car struck by a track polygon whose flags carry
//! `0x0200` (`0x592ED0`, kind 3). The port stamps one only when the cook
//! took the polygon itself (`original_collision`, its flags kept). This
//! counts every `0x0200` polygon in the region's `0x34134` by class (the
//! fence `0x0400`, the race barriers of a group, the solid walls `0x1214`
//! and the posts, the rest of group 0) and by flags, gathers the posts (the
//! faces within 0.6 m in plan, a lamp post a 0.25 m hexagonal prism of flags
//! `0x121A`) and asks the cooked physics what stands at each one's centre
//! within 0.5 m: an original wall (stamps), only the cook's stand-in chassis
//! walls of the drawn world (does not stamp), or nothing (the car passes
//! through).
//!
//! Reads an existing cook, or with `memory` for `<cooked-dir>` this tree's
//! own cooked in memory (the fingerprint then anything); writes nothing.
//!
//! What it showed (Bayview): of 39,487 `0x0200` polygons 21,699 are fence
//! faces, 12,049 race barriers, 4,156 solid walls and 1,583 the faces of
//! 370 posts. `cooked-v24` left the posts' faces out: 70 posts had another
//! original wall within 0.5 m, 298 only the drawn world's stand-in walls,
//! which no car meets since 2026-12-11 (Drawn walls: No one), and two
//! nothing at all (`0x121C`, trucks at -1300.4,-1396.1 and
//! -1264.4,-1397.7). The posts are 207 of `0x121A` (street lights, gas
//! pumps, a gas station's supports), 77 of `0x1200` (park lamps, planters,
//! obelisks, palms), 10 of `0x121C` (the cement and construction trucks)
//! and 4 of `0x1201` (terrain) among those 298. Schema 23 takes them all.
//!
//! Usage:
//!   stampcensus <L4RA.BUN> <STREAML4RA.BUN> <cooked-dir> <fingerprint-hex>

#![allow(dead_code)]

#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../collision_source.rs"]
mod collision_source;
#[path = "../cook_driver.rs"]
mod cook_driver;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../drivable_sections.rs"]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../dyno_rollers.rs"]
mod dyno_rollers;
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
#[path = "../scenery_woosh.rs"]
mod scenery_woosh;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../texture_anim.rs"]
mod texture_anim;
#[path = "../track_region.rs"]
mod track_region;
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
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;

const USAGE: &str = "Usage: stampcensus <L4RA.BUN> <STREAML4RA.BUN> <cooked-dir> <fingerprint-hex>";
/// The `0x0200` bit of a polygon's flags word (`0x5D3450`, `0x592ED0`).
const STAMP_FLAG: u16 = 0x0200;
/// The solid walls' flags: high byte `0x12`, surface 20.
const SOLID_WALL: u16 = 0x1214;
/// Faces within this of a post's first face, in plan, are the same post.
const POST_JOIN: f32 = 0.6;
/// How near a cooked chassis wall must come to a post's centre, in plan.
const STAND_IN: f32 = 0.5;

#[derive(Default)]
struct Post {
    flags: u16,
    sum: [f32; 2],
    faces: usize,
}

impl Post {
    fn centre(&self) -> [f32; 2] {
        [
            self.sum[0] / self.faces as f32,
            self.sum[1] / self.faces as f32,
        ]
    }
}

#[derive(Default)]
struct Found {
    original: bool,
    stand_in: BTreeMap<String, usize>,
}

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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 4 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let l4ra = fs::read(&args[0])?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let stream = fs::read(&args[1])?;
    let files = cook_driver::CookedFiles::open(&args[2], &args[3], &args[0])?;
    let fingerprint = files.fingerprint();

    // Every 0x0200 polygon by class, and the posts of those the cook left.
    let mut classes = BTreeMap::<(&str, u16), usize>::new();
    let mut posts = Vec::<Post>::new();
    let cell = |p: [f32; 2]| ((p[0] / 2.0).floor() as i32, (p[1] / 2.0).floor() as i32);
    let mut post_grid = HashMap::<(i32, i32), Vec<usize>>::new();
    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(collision) = world_collision::parse_world_collision(bytes) else {
            continue;
        };
        for polygon in &collision.polygons {
            if polygon.flags & STAMP_FLAG == 0 {
                continue;
            }
            let class = if original_barriers::is_fence(polygon) {
                "fence, taken"
            } else if polygon.surface & 0xFF != 0 {
                "race barrier, taken in its race"
            } else if polygon.flags == SOLID_WALL {
                "solid wall, taken"
            } else {
                "post"
            };
            *classes.entry((class, polygon.flags)).or_default() += 1;
            if class != "post" {
                continue;
            }
            let v = &polygon.vertices;
            let centre = [
                (v[0][0] + v[1][0] + v[2][0] + v[3][0]) / 4.0,
                (v[0][1] + v[1][1] + v[2][1] + v[3][1]) / 4.0,
            ];
            let (cx, cy) = cell(centre);
            let mut joined = None;
            'search: for dy in -1..=1 {
                for dx in -1..=1 {
                    for &at in post_grid.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                        let post = &posts[at];
                        let c = post.centre();
                        if post.flags == polygon.flags
                            && (c[0] - centre[0]).hypot(c[1] - centre[1]) <= POST_JOIN
                        {
                            joined = Some(at);
                            break 'search;
                        }
                    }
                }
            }
            let at = joined.unwrap_or_else(|| {
                posts.push(Post {
                    flags: polygon.flags,
                    ..Post::default()
                });
                post_grid.entry((cx, cy)).or_default().push(posts.len() - 1);
                posts.len() - 1
            });
            posts[at].sum[0] += centre[0];
            posts[at].sum[1] += centre[1];
            posts[at].faces += 1;
        }
    }
    println!("0x0200 polygons by class and flags:");
    for ((class, flags), count) in &classes {
        println!("  {class:32} {flags:#06x} {count:7}");
    }

    // The cook's chassis walls near each post.
    let mut centres = HashMap::<(i32, i32), Vec<usize>>::new();
    for (at, post) in posts.iter().enumerate() {
        centres.entry(cell(post.centre())).or_default().push(at);
    }
    let mut found = (0..posts.len())
        .map(|_| Found::default())
        .collect::<Vec<_>>();
    let mut read = 0;
    for record in 0..400usize {
        let Some(bytes) = files.record(record) else {
            continue;
        };
        let cooked = match record_cook::decode_record_wants(&bytes, fingerprint, Wants::PHYSICS) {
            Ok(cooked) => cooked,
            Err(error) => {
                eprintln!("record {record}: {error}");
                continue;
            }
        };
        read += 1;
        for triangle in cooked.physics.iter().filter(|t| t.body_collision) {
            let low = [
                triangle
                    .p
                    .iter()
                    .map(|p| p[0])
                    .fold(f32::INFINITY, f32::min)
                    - STAND_IN,
                triangle
                    .p
                    .iter()
                    .map(|p| p[1])
                    .fold(f32::INFINITY, f32::min)
                    - STAND_IN,
            ];
            let high = [
                triangle
                    .p
                    .iter()
                    .map(|p| p[0])
                    .fold(f32::NEG_INFINITY, f32::max)
                    + STAND_IN,
                triangle
                    .p
                    .iter()
                    .map(|p| p[1])
                    .fold(f32::NEG_INFINITY, f32::max)
                    + STAND_IN,
            ];
            let (l, h) = (cell(low), cell(high));
            if (h.0 - l.0) * (h.1 - l.1) > 400 {
                continue;
            }
            for cy in l.1..=h.1 {
                for cx in l.0..=h.0 {
                    for &at in centres.get(&(cx, cy)).into_iter().flatten() {
                        if distance_to_triangle(posts[at].centre(), &triangle.p) > STAND_IN {
                            continue;
                        }
                        let stamps = triangle.original_collision
                            && triangle.collision_flags & STAMP_FLAG != 0;
                        if stamps {
                            found[at].original = true;
                        } else {
                            let name = cooked.names.lookup(triangle.collision_source);
                            *found[at].stand_in.entry(name.to_string()).or_default() += 1;
                        }
                    }
                }
            }
        }
    }
    println!("\n{read} cooked records read");

    // Per flags: posts, with an original wall, with only stand-ins, open.
    let mut tally = BTreeMap::<u16, [usize; 4]>::new();
    let mut names = BTreeMap::<u16, BTreeMap<String, usize>>::new();
    for (post, found) in posts.iter().zip(&found) {
        let row = tally.entry(post.flags).or_default();
        row[0] += 1;
        if found.original {
            row[1] += 1;
        } else if !found.stand_in.is_empty() {
            row[2] += 1;
            let family = names.entry(post.flags).or_default();
            for name in found.stand_in.keys() {
                let short = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
                *family.entry(short.to_string()).or_default() += 1;
            }
        } else {
            row[3] += 1;
            let c = post.centre();
            println!("open post {:#06x} at {:.1},{:.1}", post.flags, c[0], c[1]);
        }
    }
    println!("\nposts: flags, posts, an original wall there, only stand-ins, open");
    for (flags, row) in &tally {
        println!(
            "  {flags:#06x} {:6} {:6} {:6} {:6}",
            row[0], row[1], row[2], row[3]
        );
        let mut family = names
            .remove(flags)
            .unwrap_or_default()
            .into_iter()
            .collect::<Vec<_>>();
        family.sort_by(|a, b| b.1.cmp(&a.1));
        for (name, count) in family.into_iter().take(8) {
            println!("        {count:6}  {name}");
        }
    }
    Ok(())
}
