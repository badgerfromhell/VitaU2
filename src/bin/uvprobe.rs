//! Is the world's texture stretched here? Item 98: run 0060's first mark,
//! "stretched texture under car at this spot", where the car stood still.
//!
//! For every render triangle within the radius of a point and near its
//! height, in the records around it built as `cookall` builds them, this
//! measures how the texture maps onto the face: the texels per metre along
//! the face's most and least stretched directions (the singular values of
//! the map from the face's plane to the texture), and prints each object's
//! worst, with the triangles past a stretch of 8 to 1.
//!
//! With `--census` in place of the point, every record, and the faces whose
//! texture collapses to a line (past 1000 to 1), by object and texture.
//!
//! Usage:
//!   uvprobe <L4RA.BUN> <STREAML4RA.BUN> <game-root> <x> <y> <z> [radius=4]
//!   uvprobe <L4RA.BUN> <STREAML4RA.BUN> <game-root> --census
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
    "Usage: uvprobe <L4RA.BUN> <STREAML4RA.BUN> <game-root> <x> <y> <z> [radius=4] | --census";
/// A face whose texture has all but collapsed to a line, for the census.
const COLLAPSED: f32 = 1000.0;

/// Faces this far below or above the point are not under a car standing there.
const REACH_Z: f32 = 3.0;
/// A face whose texture runs this many times faster one way than the other.
const STRETCHED: f32 = 8.0;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Texels per metre along the face's most and least stretched directions:
/// the singular values of the map from the face's plane to the texture.
fn texel_density(points: [[f32; 3]; 3], uvs: [[f32; 2]; 3], size: [f32; 2]) -> Option<(f32, f32)> {
    let e1 = sub(points[1], points[0]);
    let e2 = sub(points[2], points[0]);
    let length = dot(e1, e1).sqrt();
    let normal = cross(e1, e2);
    let area2 = dot(normal, normal).sqrt();
    if length < 1.0e-5 || area2 < 1.0e-8 {
        return None;
    }
    // The face's plane: u along e1, v across it.
    let u = [e1[0] / length, e1[1] / length, e1[2] / length];
    let n = [normal[0] / area2, normal[1] / area2, normal[2] / area2];
    let v = cross(n, u);
    let (x1, y1) = (dot(e1, u), dot(e1, v));
    let (x2, y2) = (dot(e2, u), dot(e2, v));
    let det = x1 * y2 - x2 * y1;
    if det.abs() < 1.0e-8 {
        return None;
    }
    let t1 = [
        (uvs[1][0] - uvs[0][0]) * size[0],
        (uvs[1][1] - uvs[0][1]) * size[1],
    ];
    let t2 = [
        (uvs[2][0] - uvs[0][0]) * size[0],
        (uvs[2][1] - uvs[0][1]) * size[1],
    ];
    // J = [t1 t2] * inverse([[x1 x2] [y1 y2]]).
    let (i11, i12, i21, i22) = (y2 / det, -x2 / det, -y1 / det, x1 / det);
    let j = [
        [t1[0] * i11 + t2[0] * i21, t1[0] * i12 + t2[0] * i22],
        [t1[1] * i11 + t2[1] * i21, t1[1] * i12 + t2[1] * i22],
    ];
    // The singular values of a 2 by 2.
    let a = j[0][0] * j[0][0] + j[1][0] * j[1][0];
    let b = j[0][0] * j[0][1] + j[1][0] * j[1][1];
    let c = j[0][1] * j[0][1] + j[1][1] * j[1][1];
    let mean = 0.5 * (a + c);
    let spread = (0.25 * (a - c) * (a - c) + b * b).sqrt();
    Some((
        (mean + spread).max(0.0).sqrt(),
        (mean - spread).max(0.0).sqrt(),
    ))
}

fn distance_xy(point: [f32; 2], triangle: &[[f32; 3]; 3]) -> f32 {
    let centre = [
        (triangle[0][0] + triangle[1][0] + triangle[2][0]) / 3.0,
        (triangle[0][1] + triangle[1][1] + triangle[2][1]) / 3.0,
    ];
    let mut nearest = (centre[0] - point[0]).hypot(centre[1] - point[1]);
    for p in triangle {
        nearest = nearest.min((p[0] - point[0]).hypot(p[1] - point[1]));
    }
    nearest
}

#[derive(Default)]
struct Worst {
    faces: usize,
    stretched: usize,
    worst_ratio: f32,
    least_density: f32,
    most_density: f32,
    texture: String,
    size: [f32; 2],
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let census = args.get(3).is_some_and(|arg| arg == "--census");
    if args.len() < if census { 4 } else { 6 } {
        return Err(USAGE.into());
    }
    let (l4ra_path, stream_path, game_root) = (&args[0], &args[1], &args[2]);
    let number =
        |i: usize| -> Result<f32, String> { args[i].parse::<f32>().map_err(|_| USAGE.to_string()) };
    let (point, radius) = if census {
        ([0.0; 3], f32::INFINITY)
    } else {
        (
            [number(3)?, number(4)?, number(5)?],
            if args.len() > 6 { number(6)? } else { 4.0 },
        )
    };
    // The census's faces, once each however many records build them.
    let mut seen = std::collections::HashSet::<[u32; 9]>::new();
    let mut collapsed = BTreeMap::<(String, String), (usize, f32)>::new();
    let mut total = 0usize;

    let l4ra = fs::read(l4ra_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let scenery = scenery_groups::SceneryGroups::parse(&l4ra)?;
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

    let mut worst = BTreeMap::<(usize, String, String), Worst>::new();
    let mut listed = 0usize;
    for record in vita_residency::FIRST_PRIMARY_RECORD..=vita_residency::LAST_PRIMARY_RECORD {
        let Some(section) = residency_index.section(record) else {
            continue;
        };
        let (low, high) = section.bounds();
        let reach = radius + 48.0;
        if !census
            && (point[0] < low[0] - reach
                || point[0] > high[0] + reach
                || point[1] < low[1] - reach
                || point[1] > high[1] + reach)
        {
            continue;
        }
        let sources = match record_cook::record_sources(&inputs, record) {
            Ok(sources) => sources,
            Err(error) => {
                eprintln!("record {record}: {error}");
                continue;
            }
        };
        let region = &sources.region;
        for section in &region.sections {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                let determinant = world_scene::rotation_determinant(object.rotation);
                for material in &mesh.materials {
                    let texture = section
                        .texture_binding(material.texture_hash)
                        .and_then(|binding| region.textures.get(binding.texture_index));
                    let (name, size) = texture.map_or(
                        (format!("{:08X}", material.texture_hash), [256.0, 256.0]),
                        |texture| {
                            (
                                texture.name.clone(),
                                [texture.width as f32, texture.height as f32],
                            )
                        },
                    );
                    let end =
                        (material.index_offset + material.index_count).min(mesh.indices.len());
                    for corner in (material.index_offset..end).step_by(3) {
                        if corner + 2 >= end {
                            break;
                        }
                        let [a, b, c] = [
                            mesh.indices[corner] as usize,
                            mesh.indices[corner + 1] as usize,
                            mesh.indices[corner + 2] as usize,
                        ];
                        let (Some(va), Some(vb), Some(vc)) = (
                            mesh.vertices.get(a),
                            mesh.vertices.get(b),
                            mesh.vertices.get(c),
                        ) else {
                            continue;
                        };
                        let place = |p: [f32; 3]| {
                            world_scene::transform_scene_position(
                                p,
                                object.position,
                                object.rotation,
                            )
                        };
                        let mut points =
                            [place(va.position), place(vb.position), place(vc.position)];
                        let mut uvs = [va.uv, vb.uv, vc.uv];
                        world_scene::preserve_winding_after_transform(
                            &mut points,
                            &mut uvs,
                            determinant,
                        );
                        if census {
                            let key: [u32; 9] =
                                std::array::from_fn(|i| points[i / 3][i % 3].to_bits());
                            if !seen.insert(key) {
                                continue;
                            }
                            total += 1;
                            if let Some((most, least)) = texel_density(points, uvs, size) {
                                if most > 0.5 && most / least.max(1.0e-6) > COLLAPSED {
                                    let entry = collapsed
                                        .entry((object.scenery_name.clone(), name.clone()))
                                        .or_insert((0, 0.0));
                                    entry.0 += 1;
                                    let e1 = sub(points[1], points[0]);
                                    let e2 = sub(points[2], points[0]);
                                    let n = cross(e1, e2);
                                    entry.1 += 0.5 * dot(n, n).sqrt();
                                }
                            }
                            continue;
                        }
                        let z_low = points.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
                        let z_high = points
                            .iter()
                            .map(|p| p[2])
                            .fold(f32::NEG_INFINITY, f32::max);
                        if z_high < point[2] - REACH_Z || z_low > point[2] + REACH_Z {
                            continue;
                        }
                        if distance_xy([point[0], point[1]], &points) > radius {
                            continue;
                        }
                        let entry = worst
                            .entry((record, object.scenery_name.clone(), name.clone()))
                            .or_insert_with(|| Worst {
                                least_density: f32::INFINITY,
                                texture: name.clone(),
                                size,
                                ..Worst::default()
                            });
                        entry.faces += 1;
                        let Some((most, least)) = texel_density(points, uvs, size) else {
                            continue;
                        };
                        let ratio = most / least.max(1.0e-6);
                        entry.worst_ratio = entry.worst_ratio.max(ratio);
                        entry.least_density = entry.least_density.min(least);
                        entry.most_density = entry.most_density.max(most);
                        if ratio > STRETCHED {
                            entry.stretched += 1;
                            if listed < 40 {
                                listed += 1;
                                println!(
                                    "  stretched {ratio:.1}:1 ({most:.2} and {least:.3} texels/m) record {record} {} {} points {:?} uvs {:?}",
                                    object.scenery_name, name, points, uvs
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    if census {
        let faces: usize = collapsed.values().map(|entry| entry.0).sum();
        let area: f32 = collapsed.values().map(|entry| entry.1).sum();
        println!(
            "{total} render faces, {faces} with their texture collapsed past {COLLAPSED}:1 ({area:.0} m2), in {} object and texture pairs; the 40 largest by area:",
            collapsed.len()
        );
        let mut rows = collapsed.into_iter().collect::<Vec<_>>();
        rows.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
        for ((object, texture), (count, area)) in rows.into_iter().take(40) {
            println!("  {area:8.1} m2 {count:5} faces {object} {texture}");
        }
        return Ok(());
    }
    println!(
        "within {radius} m of ({:.1}, {:.1}, {:.1}): object, texture (size), faces, stretched past {STRETCHED}:1, worst stretch, texels per metre",
        point[0], point[1], point[2]
    );
    for ((record, object, _), entry) in &worst {
        println!(
            "  record {record} {object} {} ({}x{}) faces {} stretched {} worst {:.1}:1 density {:.3}..{:.2}",
            entry.texture,
            entry.size[0],
            entry.size[1],
            entry.faces,
            entry.stretched,
            entry.worst_ratio,
            entry.least_density,
            entry.most_density
        );
    }
    Ok(())
}
