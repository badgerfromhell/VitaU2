//! Which terrain faces does the free-roam route keep open, and what are they?
//!
//! `close_terrain_steps` shuts a terrain face with ground at two heights
//! either side (a step) or on one side only (an edge), unless a free-roam
//! centreline crosses it or passes within 0.9 m of its middle. Run 0035's
//! driver went into medians and corner islands, and the first suspicion was
//! that the routes run down the median and keep its kerbs open.
//!
//! They do not. Over the whole map the route keeps 126 steps and 51 edges
//! open and **none of them is a median**: the median kerbs the car went
//! through read as seams, because the road runs on underneath the median
//! (see `region_cook::face_sides`).
//!
//! This cooks every record's sources with the closure off, measures each
//! provisionally opened face the way the cook does, and for the steps and
//! edges a route keeps open prints what they are: the object, the ground at
//! 0.6 and 1.2 m either side, the step once each side is extrapolated to the
//! face (a slope extrapolates to no step at all), and the angle the route
//! meets the face at.
//!
//! Usage:
//!   routeopen <L4RA.BUN> <STREAML4RA.BUN> <game-root> [--jobs N] [--list N]
//!             [--records A-B]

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

use collision_source::CollisionSourceNames;
use region_cook::{FaceSides, GroundGrid};
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const USAGE: &str =
    "Usage: routeopen <L4RA.BUN> <STREAML4RA.BUN> <game-root> [--jobs N] [--list N] [--records A-B]";

/// One face a route keeps open.
struct Face {
    record: usize,
    object: String,
    texture: String,
    sides: FaceSides,
    /// Ground at 0.6 and 1.2 m out, left then right.
    left: [Option<f32>; 2],
    right: [Option<f32>; 2],
    low: f32,
    high: f32,
    middle: [f32; 2],
    /// |sin| of the angle between the face and the route segment that
    /// crosses it or passes nearest its middle; 1 is square across.
    square: f32,
    crosses: bool,
    /// `region_cook::step_is_passable` for a step; an edge is kept open.
    passable: bool,
}

fn wall_line(p: &[[f32; 3]; 3]) -> ([f32; 2], [f32; 2]) {
    [(0usize, 1usize), (1, 2), (2, 0)]
        .iter()
        .map(|&(i, j)| ([p[i][0], p[i][1]], [p[j][0], p[j][1]]))
        .max_by(|x, y| {
            let a = (x.1[0] - x.0[0]).hypot(x.1[1] - x.0[1]);
            let b = (y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1]);
            a.total_cmp(&b)
        })
        .unwrap()
}

/// The route segment that crosses the face, or passes nearest its middle
/// within 0.9 m: (|sin| of the angle, crosses).
fn route_meeting(p: &[[f32; 3]; 3], routes: &route_network::RouteNetwork) -> Option<(f32, bool)> {
    let (a, b) = wall_line(p);
    let middle = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let face = [b[0] - a[0], b[1] - a[1]];
    let face_length = face[0].hypot(face[1]);
    let reach = 0.9 + face_length;
    let cross = |o: [f32; 2], p: [f32; 2], q: [f32; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let mut best: Option<(f32, bool, f32)> = None;
    for route in &routes.routes {
        if !(route.bounds_min[0] - reach <= middle[0]
            && middle[0] <= route.bounds_max[0] + reach
            && route.bounds_min[1] - reach <= middle[1]
            && middle[1] <= route.bounds_max[1] + reach)
        {
            continue;
        }
        for pair in route.points.windows(2) {
            let (c, d) = (pair[0].position, pair[1].position);
            let crosses = (cross(c, d, a) > 0.0) != (cross(c, d, b) > 0.0)
                && (cross(a, b, c) > 0.0) != (cross(a, b, d) > 0.0);
            let e = [d[0] - c[0], d[1] - c[1]];
            let l = e[0] * e[0] + e[1] * e[1];
            let t = if l > 0.0 {
                (((middle[0] - c[0]) * e[0] + (middle[1] - c[1]) * e[1]) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let distance = (middle[0] - c[0] - e[0] * t).hypot(middle[1] - c[1] - e[1] * t);
            if !crosses && distance > 0.9 {
                continue;
            }
            let square = if l > 0.0 && face_length > 0.0 {
                ((face[0] * e[1] - face[1] * e[0]) / (face_length * l.sqrt())).abs()
            } else {
                0.0
            };
            let rank = if crosses { -1.0 } else { distance };
            if best.is_none_or(|(_, _, r)| rank < r) {
                best = Some((square, crosses, rank));
            }
        }
    }
    best.map(|(square, crosses, _)| (square, crosses))
}

fn profile(p: &[[f32; 3]; 3], grid: &GroundGrid<'_>) -> ([Option<f32>; 2], [Option<f32>; 2]) {
    let (a, b) = wall_line(p);
    let length = (b[0] - a[0]).hypot(b[1] - a[1]).max(1.0e-6);
    let low = p.iter().map(|q| q[2]).fold(f32::INFINITY, f32::min);
    let high = p.iter().map(|q| q[2]).fold(f32::NEG_INFINITY, f32::max);
    let middle = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let across = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
    let at = |distance: f32| {
        grid.highest(
            [
                middle[0] + across[0] * distance,
                middle[1] + across[1] * distance,
            ],
            low - 1.0,
            high + 0.3,
        )
    };
    ([at(0.6), at(1.2)], [at(-0.6), at(-1.2)])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut positional = Vec::new();
    let mut jobs = 8usize;
    let mut list = 60usize;
    let mut span = (
        vita_residency::FIRST_PRIMARY_RECORD,
        vita_residency::LAST_PRIMARY_RECORD,
    );
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--jobs" => jobs = rest.next().and_then(|v| v.parse().ok()).ok_or(USAGE)?,
            "--list" => list = rest.next().and_then(|v| v.parse().ok()).ok_or(USAGE)?,
            "--records" => {
                let value = rest.next().ok_or(USAGE)?;
                let (a, b) = value.split_once('-').ok_or(USAGE)?;
                span = (a.parse()?, b.parse()?);
            }
            other if other.starts_with("--") => return Err(format!("unknown {other}").into()),
            other => positional.push(other.to_string()),
        }
    }
    if positional.len() != 3 {
        return Err(USAGE.into());
    }
    let (l4ra_path, stream_path, game_root) = (&positional[0], &positional[1], &positional[2]);

    let l4ra = fs::read(l4ra_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let scenery = scenery_groups::SceneryGroups::parse(&l4ra)?;
    // The animated parts' static copies, so the cook draws them as the
    // device's does (`world_anim`, item 31).
    let animation = world_anim::AnimatedCopies::from_scene(&world_anim::Scene::parse(&l4ra)?);
    drop(l4ra);
    let residency_index = vita_residency::VitaResidencyIndex::build(&directory, stream_path)?;
    let supplemental_index = vita_supplements::VitaSupplementIndex::build(&directory, stream_path)?;
    let y0_bytes = region_cook::read_y0(&directory, stream_path)?;
    let auxiliary = region_cook::read_auxiliary_banks(&directory, stream_path)?;
    let (global, _) = region_cook::load_global_texture_packs(game_root);
    let auxiliary_inputs = auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let global_inputs = global.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let routes = route_network::parse_route_network(&fs::read(format!(
        "{game_root}/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin"
    ))?)?;
    // The closure off: every provisionally opened face comes back flagged.
    let inputs = region_cook::PrepareInputs {
        directory: &directory,
        residency_index: &residency_index,
        supplemental_index: &supplemental_index,
        stream_path,
        y0_bytes: &y0_bytes,
        auxiliary_tpk_bytes: &auxiliary_inputs,
        global_tpk_bytes: &global_inputs,
        routes: None,
        scenery: Some(&scenery),
        animation: Some(&animation),
        barriers: None,
        visible: None,
    };
    let targets = (span.0..=span.1)
        .filter(|&record| residency_index.section(record).is_some())
        .collect::<Vec<_>>();

    let next = AtomicUsize::new(0);
    let faces = Mutex::new(Vec::<Face>::new());
    let totals = Mutex::new(BTreeMap::<&'static str, usize>::new());
    let found_rises = Mutex::new(BTreeMap::<String, (usize, f32, f32)>::new());
    let fences = Mutex::new(original_barriers::FenceCensus::default());
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                let Some(&record) = targets.get(index) else {
                    break;
                };
                let sources = match record_cook::record_sources(&inputs, record) {
                    Ok(sources) => sources,
                    Err(error) => {
                        eprintln!("record {record}: {error}");
                        continue;
                    }
                };
                fences.lock().unwrap().add(sources.fence_census);
                let mut ground = region_cook::ground_of(&sources.triangles);
                let (own, resolve) = (sources.own_sections, sources.resolve_sections);
                let admit = move |section: usize, _: &world_scene::SceneObject| {
                    section >= own && section < resolve
                };
                let mut neighbour = Vec::new();
                let mut ignore = |_: usize, _: usize, _: u32| {};
                if region_cook::extract_source_triangles(
                    &sources.region,
                    &admit,
                    None,
                    &mut neighbour,
                    &mut Vec::new(),
                    None,
                    &mut Vec::new(),
                    &mut CollisionSourceNames::default(),
                    &mut ignore,
                )
                .is_ok()
                {
                    ground.extend(region_cook::ground_of(&neighbour));
                }
                drop(neighbour);
                let grid = GroundGrid::new(&ground);

                let mut names = HashMap::<u32, (String, String)>::new();
                for section in &sources.region.sections {
                    for object in &section.objects {
                        let Some(mesh) = section.meshes.get(object.mesh_index) else {
                            continue;
                        };
                        for material in &mesh.materials {
                            let texture = section
                                .texture_binding(material.texture_hash)
                                .and_then(|b| sources.region.textures.get(b.texture_index))
                                .map(|t| t.name.clone())
                                .unwrap_or_default();
                            names
                                .entry(collision_source::collision_source_hash(
                                    &object.scenery_name,
                                    &mesh.name,
                                    material.texture_hash,
                                ))
                                .or_insert((object.scenery_name.clone(), texture));
                        }
                    }
                }

                let mut local = Vec::new();
                let mut counts = BTreeMap::<&'static str, usize>::new();
                let mut rises = BTreeMap::<String, (usize, f32, f32)>::new();
                for triangle in sources.triangles.iter().filter(|t| t.route_partition) {
                    let sides = region_cook::face_sides(&triangle.p, &grid);
                    let kind = match sides {
                        FaceSides::Seam => "seam",
                        FaceSides::Standing => "standing",
                        FaceSides::Step => "step",
                        FaceSides::Edge => "edge",
                        FaceSides::Unsupported => "unsupported",
                    };
                    // The far look's own finds: near seam, step overall.
                    if sides == FaceSides::Standing {
                        let (left, right) = profile(&triangle.p, &grid);
                        if let ([Some(l), _], [Some(r), _]) = (left, right) {
                            if (l - r).abs() <= 0.33 {
                                let (object, texture) = names
                                    .get(&triangle.collision_source)
                                    .cloned()
                                    .unwrap_or_default();
                                let top = triangle
                                    .p
                                    .iter()
                                    .map(|q| q[2])
                                    .fold(f32::NEG_INFINITY, f32::max);
                                let entry = rises
                                    .entry(format!("{object} / {texture}"))
                                    .or_insert((0, f32::INFINITY, f32::NEG_INFINITY));
                                entry.0 += 1;
                                entry.1 = entry.1.min(top - l.min(r));
                                entry.2 = entry.2.max(top - l.min(r));
                            }
                        }
                    }
                    let meeting = route_meeting(&triangle.p, &routes);
                    let key: &'static str = match (kind, meeting.is_some()) {
                        ("step", true) => "step on route",
                        ("step", false) => "step",
                        ("edge", true) => "edge on route",
                        ("edge", false) => "edge",
                        ("seam", _) => "seam",
                        ("standing", true) => "standing on route",
                        ("standing", false) => "standing",
                        _ => "unsupported",
                    };
                    *counts.entry(key).or_default() += 1;
                    let Some((square, crosses)) = meeting else {
                        continue;
                    };
                    if matches!(
                        sides,
                        FaceSides::Seam | FaceSides::Standing | FaceSides::Unsupported
                    ) {
                        continue;
                    }
                    let (left, right) = profile(&triangle.p, &grid);
                    let (a, b) = wall_line(&triangle.p);
                    let (object, texture) = names
                        .get(&triangle.collision_source)
                        .cloned()
                        .unwrap_or_default();
                    local.push(Face {
                        record,
                        object,
                        texture,
                        sides,
                        left,
                        right,
                        low: triangle
                            .p
                            .iter()
                            .map(|q| q[2])
                            .fold(f32::INFINITY, f32::min),
                        high: triangle
                            .p
                            .iter()
                            .map(|q| q[2])
                            .fold(f32::NEG_INFINITY, f32::max),
                        middle: [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5],
                        square,
                        crosses,
                        passable: sides != FaceSides::Step
                            || region_cook::step_is_passable(&triangle.p, &grid),
                    });
                }
                eprintln!(
                    "record {record}: {} faces kept open by a route",
                    local.len()
                );
                faces.lock().unwrap().extend(local);
                let mut all_rises = found_rises.lock().unwrap();
                for (name, (count, low, high)) in rises {
                    let entry =
                        all_rises
                            .entry(name)
                            .or_insert((0, f32::INFINITY, f32::NEG_INFINITY));
                    entry.0 += count;
                    entry.1 = entry.1.min(low);
                    entry.2 = entry.2.max(high);
                }
                drop(all_rises);
                let mut totals = totals.lock().unwrap();
                for (key, count) in counts {
                    *totals.entry(key).or_default() += count;
                }
            });
        }
    });

    let totals = totals.into_inner().unwrap();
    let fences = fences.into_inner().unwrap();
    println!(
        "original fence: {} placed as {} walls, {} with no ground beside them, {} on more than one level",
        fences.placed, fences.walls, fences.no_ground, fences.levels_apart
    );
    println!(
        "provisionally opened terrain faces over records {}-{}:",
        span.0, span.1
    );
    for (key, count) in &totals {
        println!("  {count:6}  {key}");
    }

    let mut rises = found_rises
        .into_inner()
        .unwrap()
        .into_iter()
        .collect::<Vec<_>>();
    rises.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    println!(
        "
steps only the far look finds (one level at 0.6 m), by object / texture:"
    );
    println!("  faces  face top above the near ground");
    for (name, (count, low, high)) in rises.iter().take(40) {
        println!("  {count:5}  {low:5.2}..{high:5.2}  {name}");
    }
    println!(
        "  ... {} names, {} faces",
        rises.len(),
        rises.iter().map(|r| r.1 .0).sum::<usize>()
    );

    let mut faces = faces.into_inner().unwrap();
    faces.sort_by(|a, b| a.record.cmp(&b.record).then(a.object.cmp(&b.object)));
    let extrapolated = |face: &Face| match (face.left, face.right) {
        ([Some(l1), Some(l2)], [Some(r1), Some(r2)]) => Some((2.0 * l1 - l2) - (2.0 * r1 - r2)),
        _ => None,
    };
    let group = |object: &str| {
        let upper = object.to_ascii_uppercase();
        if upper.contains("MERIDIAN") {
            "median"
        } else if upper.contains("ROAD") {
            "road"
        } else if upper.contains("TERRAIN") {
            "terrain"
        } else {
            "other"
        }
    };
    let mut by_group = BTreeMap::<(&str, &str, bool), (usize, usize)>::new();
    for face in &faces {
        let kind = if face.sides == FaceSides::Step {
            "step"
        } else {
            "edge"
        };
        let entry = by_group
            .entry((group(&face.object), kind, face.crosses))
            .or_default();
        entry.0 += 1;
        entry.1 += usize::from(face.square >= 0.5);
    }
    println!("\nsteps and edges a route keeps open, by object group:");
    println!("  group    kind  crosses  faces  met at 30 deg or more");
    for ((group, kind, crosses), (count, square)) in &by_group {
        println!(
            "  {group:<8} {kind:<5} {:<8} {count:5}  {square:5}",
            crosses
        );
    }

    println!(
        "\nsteps a route crosses that no car could, closed since 2026-09-28: {} of {}",
        faces
            .iter()
            .filter(|face| face.sides == FaceSides::Step && !face.passable)
            .count(),
        faces
            .iter()
            .filter(|face| face.sides == FaceSides::Step)
            .count()
    );
    println!("\nfirst {list} of them:");
    for face in faces.iter().take(list) {
        let fmt = |v: Option<f32>| v.map_or("   -   ".to_string(), |v| format!("{v:7.2}"));
        println!(
            "  rec {:3} ({:8.1},{:8.1}) z {:6.2}..{:6.2} {:?} L {} {} R {} {} extrap {} sin {:.2} {} {} {} / {}",
            face.record,
            face.middle[0],
            face.middle[1],
            face.low,
            face.high,
            face.sides,
            fmt(face.left[0]),
            fmt(face.left[1]),
            fmt(face.right[0]),
            fmt(face.right[1]),
            fmt(extrapolated(face)),
            face.square,
            if face.crosses { "crosses" } else { "near   " },
            if face.passable { "keeps " } else { "CLOSES" },
            face.object,
            face.texture,
        );
    }
    Ok(())
}
