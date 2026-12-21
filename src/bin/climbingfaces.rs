//! Where did the chassis test's whole-face height stand walls in thin air?
//!
//! Chassis collision reads each solid face as a wall along its longest edge
//! in plan. Until 2026-09-24 it gave that wall the face's whole height, which
//! is right for a wall and wrong for a face that climbs: a diagonal beam, a
//! stair stringer, a brace. Item 35's two stop points beside the mill were
//! that: vent beams 10 to 27 m over the track corridor, standing as 40 m walls
//! across it. `surface_height::face_span_where_touched` takes the height the
//! face has where the body meets it instead.
//!
//! This cooks every record in memory as `cookall` does, writing nothing, and
//! asks what the chassis test asks. Along each solid face's line, half a
//! metre either side, a car resting on every drive surface found there: did
//! this face stop it under the old reading, and does any solid face near it
//! still reach its height under the new one? A wall is two triangles, and
//! each one alone covers only part of the height at a given point, so the
//! question has to be asked of all of them together, as the runtime does.
//! The places where nothing reaches the car any more are the walls the fix
//! takes away, counted by the face that stood them. The original's fence
//! keeps its whole span in the runtime, so it is read that way here too.
//!
//! `--at x,y,z` (repeatable) asks it of one car instead: every solid face
//! within 2.2 m of that point, whether it stood a wall at the car's height
//! over its whole span, and whether it does where the car meets it. For a
//! stop point out of a run log: the solver leaves the car a body radius
//! from the wall that stopped it, measured from whichever of the body's three
//! circles touched, and the front and rear ones are 1.15 m from the centre.
//!
//! Usage:
//!   climbingfaces <L4RA.BUN> <STREAML4RA.BUN> <game-root> [--top 40]
//!                 [--at x,y,z ...]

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

use std::collections::BTreeMap;
use std::env;
use std::fs;

const USAGE: &str =
    "Usage: climbingfaces <L4RA.BUN> <STREAML4RA.BUN> <game-root> [--top 40] [--at x,y,z ...]";

/// The chassis test's body: its radius, and its band above the car's height.
const BODY_RADIUS: f32 = 0.72;
const BODY_BELOW: f32 = 0.10;
const BODY_ABOVE: f32 = 1.45;
/// Where the body's centre is put either side of a face's line: inside the
/// body radius, so the face is one the chassis test would try.
const SIDE: f32 = 0.5;
/// Samples along each face's line.
const STATIONS: usize = 10;
/// The bucket for the faces' lines.
const CELL: f32 = 4.0;
/// How far from an `--at` point faces are listed: the body radius past the
/// front or rear body circle, 1.15 m out.
const AT_REACH: f32 = 2.2;
/// A kerb, as `surface_height::MOUNTABLE_LIP_HEIGHT`.
const LIP: f32 = surface_height::MOUNTABLE_LIP_HEIGHT;

#[derive(Default)]
struct Tally {
    faces: usize,
    records: std::collections::BTreeSet<usize>,
    example: Option<([f32; 3], f32, f32)>,
}

fn longest_edge(p: &[[f32; 3]; 3]) -> ([f32; 2], [f32; 2]) {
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut positional = Vec::new();
    let mut top = 40usize;
    let mut at = Vec::<[f32; 3]>::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--at" => {
                let point = rest
                    .next()
                    .map(|v| {
                        v.split(',')
                            .filter_map(|n| n.trim().parse::<f32>().ok())
                            .collect::<Vec<_>>()
                    })
                    .filter(|v| v.len() == 3)
                    .ok_or("--at needs x,y,z")?;
                at.push([point[0], point[1], point[2]]);
            }
            "--top" => {
                top = rest
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("--top needs a number")?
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
    let inputs = region_cook::PrepareInputs {
        directory: &directory,
        residency_index: &residency_index,
        supplemental_index: &supplemental_index,
        stream_path,
        y0_bytes: &y0_bytes,
        auxiliary_tpk_bytes: &auxiliary_inputs,
        global_tpk_bytes: &global_inputs,
        routes: Some(&routes),
        scenery: Some(&scenery),
        animation: Some(&animation),
        barriers: None,
        visible: None,
    };

    // Every record's solid faces and drive surfaces, the whole map at once,
    // so ground across a record boundary is found.
    let mut ground = Vec::<[[f32; 3]; 3]>::new();
    let mut solid = Vec::<([[f32; 3]; 3], String, usize, bool)>::new();
    let mut cooked = 0usize;
    for record in vita_residency::FIRST_PRIMARY_RECORD..=vita_residency::LAST_PRIMARY_RECORD {
        let record_cooked =
            match record_cook::cook_record(&inputs, record, record_cook::CookedBy::Pc) {
                Ok(record_cooked) => record_cooked,
                Err(error) => {
                    eprintln!("record {record}: {error}");
                    continue;
                }
            };
        cooked += 1;
        for triangle in &record_cooked.physics {
            if triangle.drive_surface {
                ground.push(triangle.p);
            }
            if triangle.body_collision {
                let name = record_cooked
                    .names
                    .lookup(triangle.collision_source)
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .to_string();
                solid.push((triangle.p, name, record, triangle.original_collision));
            }
        }
    }
    let grid = region_cook::GroundGrid::new(&ground);
    println!(
        "{cooked} records, {} solid faces, {} drive faces",
        solid.len(),
        ground.len()
    );
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    for q in ground.iter().flatten() {
        for axis in 0..3 {
            low[axis] = low[axis].min(q[axis]);
            high[axis] = high[axis].max(q[axis]);
        }
    }
    println!(
        "drive surfaces span x {:.0}..{:.0}, y {:.0}..{:.0}, z {:.1}..{:.1}",
        low[0], high[0], low[1], high[1], low[2], high[2]
    );

    // Every solid face's line, bucketed, so the faces near a point can be
    // asked together.
    struct Face {
        a: [f32; 2],
        b: [f32; 2],
        low: f32,
        high: f32,
        /// The original's fence, which the runtime reads over its whole span.
        fence: bool,
    }
    let faces = solid
        .iter()
        .map(|(p, _, _, fence)| {
            let (a, b) = longest_edge(p);
            let (low, high) = p.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |s, q| {
                (s.0.min(q[2]), s.1.max(q[2]))
            });
            Face {
                a,
                b,
                low,
                high,
                fence: *fence,
            }
        })
        .collect::<Vec<_>>();
    let cell = |x: f32| (x / CELL).floor() as i32;
    let mut buckets = std::collections::HashMap::<(i32, i32), Vec<usize>>::new();
    let mut everywhere = Vec::<usize>::new();
    for (index, face) in faces.iter().enumerate() {
        let (x0, x1) = (face.a[0].min(face.b[0]), face.a[0].max(face.b[0]));
        let (y0, y1) = (face.a[1].min(face.b[1]), face.a[1].max(face.b[1]));
        let (cx0, cx1, cy0, cy1) = (cell(x0), cell(x1), cell(y0), cell(y1));
        if (cx1 - cx0 + 1) * (cy1 - cy0 + 1) > 2500 {
            everywhere.push(index);
            continue;
        }
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                buckets.entry((cx, cy)).or_default().push(index);
            }
        }
    }
    // Does any solid face reach a car resting at `centre` on `height`, the
    // way the chassis test reads faces: within the body radius of its line,
    // not a lip, and at the car's height either over its whole span (old) or
    // where the body meets it (new)?
    let blocked = |centre: [f32; 2], height: f32, local: bool| -> bool {
        let (band_low, band_high) = (height - BODY_BELOW, height + BODY_ABOVE);
        let mut near = Vec::new();
        for cy in cell(centre[1] - BODY_RADIUS)..=cell(centre[1] + BODY_RADIUS) {
            for cx in cell(centre[0] - BODY_RADIUS)..=cell(centre[0] + BODY_RADIUS) {
                if let Some(held) = buckets.get(&(cx, cy)) {
                    near.extend(held.iter().copied());
                }
            }
        }
        near.extend(everywhere.iter().copied());
        near.sort_unstable();
        near.dedup();
        near.into_iter().any(|index| {
            let face = &faces[index];
            if face.high < band_low || face.low > band_high || face.high <= height + LIP {
                return false;
            }
            let line = [face.b[0] - face.a[0], face.b[1] - face.a[1]];
            let length_squared = line[0] * line[0] + line[1] * line[1];
            let t = if length_squared > 1.0e-8 {
                (((centre[0] - face.a[0]) * line[0] + (centre[1] - face.a[1]) * line[1])
                    / length_squared)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let closest = [face.a[0] + line[0] * t, face.a[1] + line[1] * t];
            if (centre[0] - closest[0]).hypot(centre[1] - closest[1]) >= BODY_RADIUS {
                return false;
            }
            if !local || face.fence {
                return true;
            }
            let (low, high) = surface_height::face_span_where_touched(
                &solid[index].0,
                face.a,
                face.b,
                centre,
                centre,
                BODY_RADIUS,
            );
            high >= band_low && low <= band_high
        })
    };

    if !at.is_empty() {
        for point in &at {
            let (band_low, band_high) = (point[2] - BODY_BELOW, point[2] + BODY_ABOVE);
            let centre = [point[0], point[1]];
            println!(
                "car at ({:.1}, {:.1}, {:.2}), body {:.2}..{:.2}",
                point[0], point[1], point[2], band_low, band_high
            );
            let mut near = Vec::new();
            for cy in cell(centre[1] - AT_REACH)..=cell(centre[1] + AT_REACH) {
                for cx in cell(centre[0] - AT_REACH)..=cell(centre[0] + AT_REACH) {
                    if let Some(held) = buckets.get(&(cx, cy)) {
                        near.extend(held.iter().copied());
                    }
                }
            }
            near.extend(everywhere.iter().copied());
            near.sort_unstable();
            near.dedup();
            let (mut old_walls, mut new_walls) = (0usize, 0usize);
            for index in near {
                let face = &faces[index];
                let line = [face.b[0] - face.a[0], face.b[1] - face.a[1]];
                let length_squared = line[0] * line[0] + line[1] * line[1];
                let t = if length_squared > 1.0e-8 {
                    (((centre[0] - face.a[0]) * line[0] + (centre[1] - face.a[1]) * line[1])
                        / length_squared)
                        .clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let closest = [face.a[0] + line[0] * t, face.a[1] + line[1] * t];
                let distance = (centre[0] - closest[0]).hypot(centre[1] - closest[1]);
                if distance >= AT_REACH || face.high <= point[2] + LIP {
                    continue;
                }
                let old = face.high >= band_low && face.low <= band_high;
                let (low, high) = if face.fence {
                    (face.low, face.high)
                } else {
                    surface_height::face_span_where_touched(
                        &solid[index].0,
                        face.a,
                        face.b,
                        centre,
                        centre,
                        BODY_RADIUS,
                    )
                };
                let new = high >= band_low && low <= band_high;
                if !old && !new {
                    continue;
                }
                old_walls += usize::from(old);
                new_walls += usize::from(new);
                println!(
                    "  {:.2} m  whole {:6.2}..{:6.2}  here {:6.2}..{:6.2}  old {}  new {}  {}",
                    distance,
                    face.low,
                    face.high,
                    low,
                    high,
                    if old { "wall" } else { "-   " },
                    if new { "wall" } else { "-   " },
                    solid[index].1
                );
            }
            println!("  walls at the car's height: {old_walls} whole-span, {new_walls} where met");
        }
        return Ok(());
    }

    let mut by_object = BTreeMap::<String, Tally>::new();
    let mut phantom_faces = 0usize;
    let mut climbing = 0usize;
    for (index, (p, name, record, _)) in solid.iter().enumerate() {
        let face = &faces[index];
        if face.fence {
            continue;
        }
        let line = [face.b[0] - face.a[0], face.b[1] - face.a[1]];
        let length = line[0].hypot(line[1]);
        if length < 1.0 || face.high - face.low < BODY_BELOW + BODY_ABOVE {
            continue;
        }
        climbing += 1;
        let across = [-line[1] / length, line[0] / length];
        let mut found = None::<([f32; 3], f32, f32)>;
        'stations: for step in 0..STATIONS {
            let s = (step as f32 + 0.5) / STATIONS as f32;
            let on_line = [face.a[0] + line[0] * s, face.a[1] + line[1] * s];
            for side in [-SIDE, SIDE] {
                let centre = [on_line[0] + across[0] * side, on_line[1] + across[1] * side];
                for height in grid.heights(centre) {
                    let (band_low, band_high) = (height - BODY_BELOW, height + BODY_ABOVE);
                    // This face stopped the car under the old reading...
                    if face.high < band_low || face.low > band_high || face.high <= height + LIP {
                        continue;
                    }
                    // ...and nothing near it reaches the car under the new.
                    if blocked(centre, height, true) {
                        continue;
                    }
                    let local = surface_height::face_span_where_touched(
                        p,
                        face.a,
                        face.b,
                        centre,
                        centre,
                        BODY_RADIUS,
                    );
                    found = Some(([centre[0], centre[1], height], local.0, local.1));
                    break 'stations;
                }
            }
        }
        let Some(example) = found else {
            continue;
        };
        phantom_faces += 1;
        let tally = by_object.entry(name.clone()).or_default();
        tally.faces += 1;
        tally.records.insert(*record);
        tally.example.get_or_insert(example);
    }

    println!(
        "{climbing} solid faces taller than a car; {phantom_faces} of them stopped a car \
         resting beside them where no solid face reaches it any more"
    );
    let mut ranked = by_object.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|x, y| y.1.faces.cmp(&x.1.faces).then(x.0.cmp(&y.0)));
    println!("{} objects; the top {top}:", ranked.len());
    for (name, tally) in ranked.into_iter().take(top) {
        let (point, low, high) = tally.example.unwrap();
        println!(
            "  {:5} faces  {:3} records  {name:40}  e.g. car at ({:.1}, {:.1}, {:.2}), face there {:.1}..{:.1}",
            tally.faces,
            tally.records.len(),
            point[0],
            point[1],
            point[2],
            low,
            high
        );
    }
    Ok(())
}
