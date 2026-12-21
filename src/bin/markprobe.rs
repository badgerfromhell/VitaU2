//! What was around the car at each marked place, and is it solid?
//!
//! A mark is a time and a position out of the run log: a `mark` event, or on
//! a run before v51 the `overlay` toggle SELECT made, pressed twice a mark.
//! The question each one asks is "what is this, and why did the car go into
//! it". For every mark this takes the records whose rectangle reaches it,
//! builds them exactly as `cookall` does (`record_cook::record_sources`,
//! terrain closure included), and prints every object with geometry within
//! the radius and near the car's height: its family, its collision role,
//! how many of its faces there are wall-shaped, how many of those the cook
//! made solid, and why the rest are not.
//!
//! The summary at the end counts, per object name, the marks it is open at.
//!
//! Usage:
//!   markprobe <L4RA.BUN> <STREAML4RA.BUN> <game-root> <runlog.csv>
//!             [--radius 5] [--from S] [--to S] [--quiet]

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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;

const USAGE: &str = "Usage: markprobe <L4RA.BUN> <STREAML4RA.BUN> <game-root> <runlog.csv> \
[--radius 5] [--from S] [--to S] [--quiet]";

/// Two SELECT presses this close in time and space are one mark.
const PAIR_SECONDS: f32 = 3.0;
const PAIR_METRES: f32 = 6.0;
/// Geometry this far below or above the car's logged height is not what it
/// drove into.
const BELOW_CAR: f32 = 3.0;
const ABOVE_CAR: f32 = 4.0;
/// The cook's wall test: a face steeper than this that rises more than
/// [`WALL_RISE`] can stop the chassis.
const WALL_UP_LIMIT: f32 = 0.55;
const WALL_RISE: f32 = 0.18;

struct Mark {
    seconds: f32,
    position: [f32; 3],
    speed: f32,
    record: Option<usize>,
    note: String,
}

/// What one source name (object / mesh / texture) is near one mark.
#[derive(Default)]
struct Near {
    triangles: usize,
    steep: usize,
    walls: usize,
    solid: usize,
    route_open: usize,
    /// The open ones by what lies either side: seam, step, edge, unsupported.
    open_sides: [usize; 4],
    drive: usize,
    blend: usize,
    distance: f32,
    z_low: f32,
    z_high: f32,
}

#[derive(Clone)]
struct SourceName {
    object: String,
    mesh: String,
    texture: String,
    texture_hash: u32,
}

fn distance_to_triangle(point: [f32; 2], p: &[[f32; 3]; 3]) -> f32 {
    let a = [p[0][0], p[0][1]];
    let b = [p[1][0], p[1][1]];
    let c = [p[2][0], p[2][1]];
    let side = |u: [f32; 2], v: [f32; 2]| {
        (v[0] - u[0]) * (point[1] - u[1]) - (v[1] - u[1]) * (point[0] - u[0])
    };
    let (d0, d1, d2) = (side(a, b), side(b, c), side(c, a));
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

fn up_of(p: &[[f32; 3]; 3]) -> f32 {
    let ab = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let ac = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length <= 1.0e-4 {
        1.0
    } else {
        n[2] / length
    }
}

/// The run log's marks. A `mark` event is one mark and the `mark_comment`
/// with its id is what was typed there; on runs before v51 the
/// `overlay` toggles are paired, because SELECT was pressed twice to
/// leave the overlay as it was.
fn read_marks(path: &str, from: f32, to: f32) -> Result<Vec<Mark>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut lines = text.lines();
    let header = lines.next().ok_or("empty run log")?;
    let columns = header.split(',').collect::<Vec<_>>();
    let column = |name: &str| {
        columns
            .iter()
            .position(|c| *c == name)
            .ok_or(format!("run log has no {name} column"))
    };
    let (seconds, kind, x, y, z, speed, record, message) = (
        column("seconds")?,
        column("kind")?,
        column("x")?,
        column("y")?,
        column("z")?,
        column("speed_kmh")?,
        column("record")?,
        column("message")?,
    );
    let mut marks = Vec::<Mark>::new();
    let mut last_overlay: Option<(f32, [f32; 2])> = None;
    for line in lines {
        let fields = line.splitn(columns.len(), ',').collect::<Vec<_>>();
        if fields.len() <= message {
            continue;
        }
        let kind = fields[kind];
        if kind == "mark_comment" {
            let comment = fields[message];
            let id = comment
                .strip_prefix("id=")
                .and_then(|rest| rest.split(' ').next())
                .map(|id| format!("id={id} "));
            if let Some(mark) =
                id.and_then(|id| marks.iter_mut().rev().find(|m| m.note.starts_with(&id)))
            {
                mark.note = format!("{}  | {}", mark.note, comment);
            }
            continue;
        }
        if kind != "mark" && kind != "overlay" {
            continue;
        }
        let number = |index: usize| fields[index].trim().parse::<f32>().ok();
        let (Some(t), Some(px), Some(py)) = (number(seconds), number(x), number(y)) else {
            continue;
        };
        if t < from || t > to {
            continue;
        }
        if kind == "overlay" {
            if let Some((previous, at)) = last_overlay {
                if t - previous <= PAIR_SECONDS && (px - at[0]).hypot(py - at[1]) <= PAIR_METRES {
                    last_overlay = None;
                    continue;
                }
            }
            last_overlay = Some((t, [px, py]));
        }
        marks.push(Mark {
            seconds: t,
            position: [px, py, number(z).unwrap_or(0.0)],
            speed: number(speed).unwrap_or(0.0),
            record: fields[record].trim().parse().ok(),
            note: fields[message].to_string(),
        });
    }
    Ok(marks)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut positional = Vec::new();
    let mut radius = 5.0f32;
    let mut from = f32::NEG_INFINITY;
    let mut to = f32::INFINITY;
    let mut quiet = false;
    // `--faces NEEDLE`: every wall-shaped face near a mark whose object name
    // holds NEEDLE, with its corners and what lies either side of it.
    let mut faces_of = None::<String>;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = |what: &str| -> Result<f32, String> {
            rest.next()
                .and_then(|v| v.parse().ok())
                .ok_or(format!("{what} needs a number"))
        };
        match arg.as_str() {
            "--radius" => radius = value("--radius")?,
            "--from" => from = value("--from")?,
            "--to" => to = value("--to")?,
            "--quiet" => quiet = true,
            "--faces" => faces_of = rest.next().map(|v| v.to_ascii_uppercase()),
            other if other.starts_with("--") => return Err(format!("unknown {other}").into()),
            other => positional.push(other.to_string()),
        }
    }
    if positional.len() != 4 {
        return Err(USAGE.into());
    }
    let (l4ra_path, stream_path, game_root, log_path) = (
        &positional[0],
        &positional[1],
        &positional[2],
        &positional[3],
    );

    let marks = read_marks(log_path, from, to)?;
    println!("{} marks", marks.len());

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

    // Every record whose rectangle, grown by the radius, holds a mark. A
    // record's objects spill past its rectangle, so its neighbours are asked
    // too; the cook's ownership rule keeps each triangle in one of them.
    let mut wanted = BTreeMap::<usize, Vec<usize>>::new();
    for (index, mark) in marks.iter().enumerate() {
        for record in vita_residency::FIRST_PRIMARY_RECORD..=vita_residency::LAST_PRIMARY_RECORD {
            let Some(section) = residency_index.section(record) else {
                continue;
            };
            let (low, high) = section.bounds();
            let reach = radius + 48.0;
            if mark.position[0] >= low[0] - reach
                && mark.position[0] <= high[0] + reach
                && mark.position[1] >= low[1] - reach
                && mark.position[1] <= high[1] + reach
            {
                wanted.entry(record).or_default().push(index);
            }
        }
    }

    let mut found = (0..marks.len())
        .map(|_| BTreeMap::<u32, Near>::new())
        .collect::<Vec<_>>();
    // The original's fence walls near each mark: (distance, z low, z high).
    let mut fences = (0..marks.len())
        .map(|_| Vec::<(f32, f32, f32)>::new())
        .collect::<Vec<_>>();
    let mut names = HashMap::<u32, SourceName>::new();
    for (&record, mark_indices) in &wanted {
        let sources = match record_cook::record_sources(&inputs, record) {
            Ok(sources) => sources,
            Err(error) => {
                eprintln!("record {record}: {error}");
                continue;
            }
        };
        let region = &sources.region;
        // The ground the closure measured against, neighbours included.
        let mut ground = region_cook::ground_of(&sources.triangles);
        let (own, resolve) = (sources.own_sections, sources.resolve_sections);
        let admit =
            move |section: usize, _: &world_scene::SceneObject| section >= own && section < resolve;
        let mut neighbour = Vec::new();
        let mut ignore = |_: usize, _: usize, _: u32| {};
        if region_cook::extract_source_triangles(
            region,
            &admit,
            None,
            &mut neighbour,
            &mut Vec::new(),
            None,
            &mut Vec::new(),
            &mut collision_source::CollisionSourceNames::default(),
            &mut ignore,
        )
        .is_ok()
        {
            ground.extend(region_cook::ground_of(&neighbour));
        }
        drop(neighbour);
        let grid = region_cook::GroundGrid::new(&ground);
        for (section_index, section) in region.sections.iter().enumerate() {
            let _ = section_index;
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for material in &mesh.materials {
                    let texture = section
                        .texture_binding(material.texture_hash)
                        .and_then(|binding| region.textures.get(binding.texture_index))
                        .map(|texture| texture.name.clone())
                        .unwrap_or_else(|| format!("{:08X}", material.texture_hash));
                    let hash = collision_source::collision_source_hash(
                        &object.scenery_name,
                        &mesh.name,
                        material.texture_hash,
                    );
                    names.entry(hash).or_insert_with(|| SourceName {
                        object: object.scenery_name.clone(),
                        mesh: mesh.name.clone(),
                        texture,
                        texture_hash: material.texture_hash,
                    });
                }
            }
        }
        for &index in mark_indices {
            let mark = &marks[index];
            let point = [mark.position[0], mark.position[1]];
            for wall in &sources.fence_walls {
                let distance = distance_to_triangle(point, &wall.p);
                let z_low = wall.p.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
                let z_high = wall
                    .p
                    .iter()
                    .map(|p| p[2])
                    .fold(f32::NEG_INFINITY, f32::max);
                if distance <= radius
                    && z_high >= mark.position[2] - BELOW_CAR
                    && z_low <= mark.position[2] + ABOVE_CAR
                {
                    fences[index].push((
                        distance,
                        z_low - mark.position[2],
                        z_high - mark.position[2],
                    ));
                }
            }
            for triangle in &sources.triangles {
                let z_low = triangle
                    .p
                    .iter()
                    .map(|p| p[2])
                    .fold(f32::INFINITY, f32::min);
                let z_high = triangle
                    .p
                    .iter()
                    .map(|p| p[2])
                    .fold(f32::NEG_INFINITY, f32::max);
                if z_high < mark.position[2] - BELOW_CAR || z_low > mark.position[2] + ABOVE_CAR {
                    continue;
                }
                let distance = distance_to_triangle(point, &triangle.p);
                if distance > radius {
                    continue;
                }
                let up = up_of(&triangle.p).abs();
                if let Some(needle) = &faces_of {
                    let named = names
                        .get(&triangle.collision_source)
                        .is_some_and(|name| name.object.to_ascii_uppercase().contains(needle));
                    if named && up < WALL_UP_LIMIT {
                        let sides = region_cook::face_sides(&triangle.p, &grid);
                        // The ground either side at 0.6 and 1.2 m, in the
                        // cook's window and in one 1.5 m taller.
                        let (a, b) = [(0usize, 1usize), (1, 2), (2, 0)]
                            .iter()
                            .map(|&(i, j)| {
                                (
                                    [triangle.p[i][0], triangle.p[i][1]],
                                    [triangle.p[j][0], triangle.p[j][1]],
                                )
                            })
                            .max_by(|x, y| {
                                (x.1[0] - x.0[0])
                                    .hypot(x.1[1] - x.0[1])
                                    .total_cmp(&(y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1]))
                            })
                            .unwrap();
                        let length = (b[0] - a[0]).hypot(b[1] - a[1]).max(1.0e-6);
                        let middle = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                        let across = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
                        let at = |d: f32, top: f32| {
                            grid.highest(
                                [middle[0] + across[0] * d, middle[1] + across[1] * d],
                                z_low - 1.0,
                                z_high + top,
                            )
                            .map_or("  -  ".to_string(), |h| format!("{h:.2}"))
                        };
                        println!(
                            "face mark {index} probe 0.3: L {} {} R {} {}  1.5: L {} {} R {} {}",
                            at(0.6, 0.3),
                            at(1.2, 0.3),
                            at(-0.6, 0.3),
                            at(-1.2, 0.3),
                            at(0.6, 1.5),
                            at(1.2, 1.5),
                            at(-0.6, 1.5),
                            at(-1.2, 1.5),
                        );
                        println!(
                            "face mark {index} {:?} solid {} open {} up {:+.2} ({:.2},{:.2},{:.2}) ({:.2},{:.2},{:.2}) ({:.2},{:.2},{:.2})",
                            sides,
                            triangle.body_collision,
                            triangle.route_partition,
                            up_of(&triangle.p),
                            triangle.p[0][0], triangle.p[0][1], triangle.p[0][2],
                            triangle.p[1][0], triangle.p[1][1], triangle.p[1][2],
                            triangle.p[2][0], triangle.p[2][1], triangle.p[2][2],
                        );
                    }
                }
                let entry = found[index]
                    .entry(triangle.collision_source)
                    .or_insert_with(|| Near {
                        distance: f32::INFINITY,
                        z_low: f32::INFINITY,
                        z_high: f32::NEG_INFINITY,
                        ..Near::default()
                    });
                entry.triangles += 1;
                if up < WALL_UP_LIMIT {
                    entry.steep += 1;
                    if z_high - z_low > WALL_RISE {
                        entry.walls += 1;
                    }
                }
                entry.solid += usize::from(triangle.body_collision);
                if triangle.route_partition && !triangle.body_collision {
                    entry.route_open += 1;
                    let side = match region_cook::face_sides(&triangle.p, &grid) {
                        region_cook::FaceSides::Seam => 0,
                        region_cook::FaceSides::Step | region_cook::FaceSides::Standing => 1,
                        region_cook::FaceSides::Edge => 2,
                        region_cook::FaceSides::Unsupported => 3,
                    };
                    entry.open_sides[side] += 1;
                }
                entry.drive += usize::from(triangle.drive_surface);
                entry.blend += usize::from(
                    triangle.alpha_mode == world_semantics::WorldAlphaMode::Blend as u8,
                );
                entry.distance = entry.distance.min(distance);
                entry.z_low = entry.z_low.min(z_low);
                entry.z_high = entry.z_high.max(z_high);
            }
        }
        eprintln!("record {record} done ({} marks)", mark_indices.len());
    }

    let why = |name: &SourceName, near: &Near| -> String {
        let role = world_semantics::body_collision_role_for_material(
            &name.object,
            &name.mesh,
            Some(&name.texture),
            name.texture_hash,
        );
        if near.walls == 0 {
            if near.steep > 0 {
                "steep, under 0.18 m".to_string()
            } else {
                "flat".to_string()
            }
        } else if near.solid >= near.walls {
            "solid".to_string()
        } else if role.is_none() {
            "no role".to_string()
        } else if near.route_open > 0 {
            format!(
                "open seam {} step {} edge {} none {}",
                near.open_sides[0], near.open_sides[1], near.open_sides[2], near.open_sides[3]
            )
        } else if near.blend > 0 {
            "blend".to_string()
        } else {
            format!("partly {}/{}", near.solid, near.walls)
        }
    };

    // Per object name: the marks it stands open at, and the reasons.
    let mut open_at = BTreeMap::<String, (BTreeSet<usize>, BTreeSet<String>, f32, f32)>::new();
    for (index, mark) in marks.iter().enumerate() {
        let mut rows = found[index]
            .iter()
            .map(|(hash, near)| {
                let name = names.get(hash).cloned().unwrap_or(SourceName {
                    object: format!("{hash:08X}"),
                    mesh: String::new(),
                    texture: String::new(),
                    texture_hash: 0,
                });
                (name, near)
            })
            .collect::<Vec<_>>();
        rows.sort_by(|a, b| a.1.distance.total_cmp(&b.1.distance));
        if !quiet {
            println!(
                "\nmark {index} t={:.1} at ({:.1}, {:.1}, {:.2}) {:.0} km/h record {} {}",
                mark.seconds,
                mark.position[0],
                mark.position[1],
                mark.position[2],
                mark.speed,
                mark.record.map(|r| r.to_string()).unwrap_or_default(),
                mark.note,
            );
        }
        if !quiet {
            let mut near = fences[index].clone();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let Some(&(distance, low, high)) = near.first() {
                println!(
                    "  {distance:5.2} m  z {low:+6.2}..{high:+6.2}  ORIGINAL FENCE, {} wall triangles within reach",
                    near.len()
                );
            }
        }
        for (name, near) in &rows {
            let reason = why(name, near);
            let family = world_semantics::object_family(&name.object);
            if reason != "solid" && reason != "flat" && near.steep > 0 {
                let entry = open_at.entry(name.object.clone()).or_insert((
                    BTreeSet::new(),
                    BTreeSet::new(),
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                ));
                entry.0.insert(index);
                entry.1.insert(reason.clone());
                entry.2 = entry.2.min(near.z_low - mark.position[2]);
                entry.3 = entry.3.max(near.z_high - mark.position[2]);
            }
            if quiet || (near.steep == 0 && near.drive > 0 && near.distance > 0.0) {
                continue;
            }
            println!(
                "  {:5.2} m  z {:+6.2}..{:+6.2}  tris {:4} steep {:4} wall {:4} solid {:4} drive {:4}  {:<16} {:<13} {} / {} / {}",
                near.distance,
                near.z_low - mark.position[2],
                near.z_high - mark.position[2],
                near.triangles,
                near.steep,
                near.walls,
                near.solid,
                near.drive,
                reason,
                family.label(),
                name.object,
                name.mesh,
                name.texture,
            );
        }
    }

    println!("\nopen near marks, by object:");
    let mut summary = open_at.into_iter().collect::<Vec<_>>();
    summary.sort_by(|a, b| b.1 .0.len().cmp(&a.1 .0.len()).then(a.0.cmp(&b.0)));
    for (object, (at, reasons, low, high)) in summary {
        println!(
            "  {:3} marks  z {:+6.2}..{:+6.2}  {:<40} {}  (marks {})",
            at.len(),
            low,
            high,
            object,
            reasons.into_iter().collect::<Vec<_>>().join(", "),
            at.iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    Ok(())
}
