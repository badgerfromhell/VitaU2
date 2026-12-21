//! Do the world's vertex colours carry the night lighting?
//!
//! The runtime discards them on everything but additive materials and paints
//! ordinary scenery a flat grey, then modulates each 32x32x24 retained batch
//! by one authored-light value. A lamp post's pool is 30 units across, which
//! is the size of the batch, so the pool is smeared into a uniform wash and
//! reads as "no light".
//!
//! If the shipped vertex colours vary with distance to the authored lights,
//! then the lighting is already in the file at vertex resolution and the
//! runtime is throwing it away. That is what this measures.
//!
//! Usage:
//!   vertexlightprobe <L4RA.BUN> <STREAML4RA.BUN> <record> [X Y Z RADIUS]

#![allow(dead_code)]

#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world.rs"]
mod world;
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

const FIRST_PRIMARY: usize = 26;

fn luma(colour: u32) -> f32 {
    let b = colour.to_le_bytes();
    (b[0] as f32 * 0.299 + b[1] as f32 * 0.587 + b[2] as f32 * 0.114) / 255.0
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: vertexlightprobe <L4RA.BUN> <STREAML4RA.BUN> <record> [X Y Z RADIUS]";
    let l4ra = fs::read(args.next().ok_or(usage)?)?;
    let stream = fs::read(args.next().ok_or(usage)?)?;
    let want: usize = args.next().ok_or(usage)?.parse()?;
    let focus: Vec<f32> = args.filter_map(|v| v.parse().ok()).collect();
    let focus = if focus.len() >= 4 {
        Some(([focus[0], focus[1], focus[2]], focus[3]))
    } else {
        None
    };

    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let y0 = directory
        .find_name("Y0")
        .ok_or("Y0 record missing")?
        .stream_slice(&stream)?
        .to_vec();
    let auxiliary_bytes = directory
        .records
        .iter()
        .take(FIRST_PRIMARY)
        .filter(|record| {
            record.name != "Y0" && (record.name.starts_with('X') || record.name.starts_with('Y'))
        })
        .map(|record| record.stream_slice(&stream).map(<[u8]>::to_vec))
        .collect::<Result<Vec<_>, _>>()?;
    let auxiliary_inputs = auxiliary_bytes
        .iter()
        .map(Vec::as_slice)
        .collect::<Vec<_>>();

    // Every light on the map, so a vertex can be scored against the nearest
    // one wherever it happens to live.
    let mut lights = Vec::new();
    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(payload) = record.stream_slice(&stream) else {
            continue;
        };
        lights.extend(
            world_lights::parse_world_lights(payload)
                .into_iter()
                .filter(|light| !light.is_global()),
        );
    }
    println!("{} placed lights on the map", lights.len());

    let record = directory.record(want).ok_or("no such record")?;
    let bytes = record.stream_slice(&stream)?.to_vec();
    let count = world::scenery_container_count(&bytes)?;
    let inputs = (0..count)
        .map(|index| (bytes.as_slice(), index))
        .collect::<Vec<_>>();
    let region =
        world_region::build_world_region_allowing_missing_textures(&inputs, &y0, &auxiliary_inputs)
            .map_err(|e| format!("{e:?}"))?;

    // Vertex luma bucketed by how far the vertex is from the nearest lamp. If
    // the colours are baked lighting the near buckets are brighter.
    let mut by_distance: BTreeMap<i64, (f64, usize, f32, f32)> = BTreeMap::new();
    let mut histogram: BTreeMap<u32, usize> = BTreeMap::new();
    let mut focused: Vec<(f32, u32, [f32; 3], String)> = Vec::new();
    let mut total = 0usize;

    for section in &region.sections {
        for object in &section.objects {
            let Some(mesh) = section.meshes.get(object.mesh_index) else {
                continue;
            };
            for vertex in &mesh.vertices {
                let point = world_scene::transform_scene_position(
                    vertex.position,
                    object.position,
                    object.rotation,
                );
                let nearest = lights
                    .iter()
                    .map(|light| {
                        ((light.position[0] - point[0]).powi(2)
                            + (light.position[1] - point[1]).powi(2)
                            + (light.position[2] - point[2]).powi(2))
                        .sqrt()
                    })
                    .fold(f32::MAX, f32::min);
                let value = luma(vertex.colour);
                total += 1;
                *histogram.entry(vertex.colour).or_default() += 1;
                let bucket = ((nearest / 5.0).floor() as i64).min(12);
                let entry = by_distance
                    .entry(bucket)
                    .or_insert((0.0, 0, f32::MAX, f32::MIN));
                entry.0 += value as f64;
                entry.1 += 1;
                entry.2 = entry.2.min(value);
                entry.3 = entry.3.max(value);
                if let Some((centre, reach)) = focus {
                    let d = ((centre[0] - point[0]).powi(2)
                        + (centre[1] - point[1]).powi(2)
                        + (centre[2] - point[2]).powi(2))
                    .sqrt();
                    if d <= reach {
                        focused.push((d, vertex.colour, point, object.scenery_name.clone()));
                    }
                }
            }
        }
    }

    println!("record {want}: {total} vertices");

    // Is this runtime reading the world inside out?
    //
    // Fair question after three builds of flipping things. Two measurements
    // answer it. How many placed instances are mirrored, which is what
    // `preserve_winding_after_transform` exists for; and which way the
    // near-horizontal faces point once placed. If the convention were globally
    // inverted, roads would read as ceilings everywhere rather than on a
    // minority of instances.
    {
        let (mut mirrored, mut upright) = (0usize, 0usize);
        let (mut up, mut down) = (0usize, 0usize);
        for section in &region.sections {
            for object in &section.objects {
                if world_scene::rotation_determinant(object.rotation) < 0.0 {
                    mirrored += 1;
                } else {
                    upright += 1;
                }
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for face in mesh.indices.chunks_exact(3) {
                    let mut p = [[0.0f32; 3]; 3];
                    let mut ok = true;
                    for (slot, &i) in p.iter_mut().zip(face) {
                        match mesh.vertices.get(i as usize) {
                            Some(vertex) => {
                                *slot = world_scene::transform_scene_position(
                                    vertex.position,
                                    object.position,
                                    object.rotation,
                                )
                            }
                            None => ok = false,
                        }
                    }
                    if !ok {
                        continue;
                    }
                    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
                    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
                    let nz = u[0] * v[1] - u[1] * v[0];
                    let length = ((u[1] * v[2] - u[2] * v[1]).powi(2)
                        + (u[2] * v[0] - u[0] * v[2]).powi(2)
                        + nz * nz)
                        .sqrt();
                    if length <= 1e-6 {
                        continue;
                    }
                    // Near-horizontal only: a wall says nothing about up.
                    if (nz / length).abs() < 0.85 {
                        continue;
                    }
                    if nz > 0.0 {
                        up += 1;
                    } else {
                        down += 1;
                    }
                }
            }
        }
        println!("HANDEDNESS");
        println!("==========");
        println!(
            "placed instances    : {} upright, {} mirrored ({:.1}% mirrored)",
            upright,
            mirrored,
            100.0 * mirrored as f64 / (upright + mirrored).max(1) as f64
        );
        println!(
            "near-flat faces     : {up} facing up, {down} facing down ({:.1}% up)",
            100.0 * up as f64 / (up + down).max(1) as f64
        );
        println!();
    }

    // What splitting the retained batches by a quantised vertex colour costs,
    // counted the way the runtime counts: the same admission gates, the same
    // key, and across a resident set rather than one record.
    {
        const CHUNK_XY: f32 = 32.0;
        const CHUNK_Z: f32 = 24.0;
        let mut faces: Vec<([f32; 3], u32, [f32; 3])> = Vec::new();
        for section in &region.sections {
            for object in &section.objects {
                // Exactly the runtime's admission test.
                if !world::scenery_visible_in_free_roam(object.flags)
                    || world_semantics::is_race_event_object(&object.scenery_name)
                    || !world_semantics::is_local_world_object(&object.scenery_name)
                {
                    continue;
                }
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                let texture_names = mesh
                    .materials
                    .iter()
                    .filter_map(|material| {
                        region
                            .texture_for_section(0, material.texture_hash)
                            .map(|texture| texture.name.as_str())
                    })
                    .collect::<Vec<_>>();
                if world_semantics::is_distant_lod_aggregate(
                    &object.scenery_name,
                    &mesh.name,
                    &texture_names,
                ) {
                    continue;
                }
                for material in &mesh.materials {
                    let range = material.index_offset
                        ..(material.index_offset + material.index_count).min(mesh.indices.len());
                    for face in mesh.indices[range].chunks_exact(3) {
                        let mut centre = [0.0f32; 3];
                        let mut rgb = [0.0f32; 3];
                        let mut ok = true;
                        for &i in face {
                            let Some(vertex) = mesh.vertices.get(i as usize) else {
                                ok = false;
                                break;
                            };
                            let point = world_scene::transform_scene_position(
                                vertex.position,
                                object.position,
                                object.rotation,
                            );
                            for axis in 0..3 {
                                centre[axis] += point[axis] / 3.0;
                            }
                            let b = vertex.colour.to_be_bytes();
                            for channel in 0..3 {
                                rgb[channel] += b[channel + 1] as f32 / 3.0;
                            }
                        }
                        if ok {
                            faces.push((centre, material.texture_hash, rgb));
                        }
                    }
                }
            }
        }
        println!("{} admitted faces", faces.len());

        let group = |centre: [f32; 3], texture: u32| -> (i32, i32, i32, u32) {
            (
                (centre[0] / CHUNK_XY).floor() as i32,
                (centre[1] / CHUNK_XY).floor() as i32,
                (centre[2] / CHUNK_Z).floor() as i32,
                texture,
            )
        };
        let luma = |rgb: [f32; 3]| rgb[0] * 0.299 + rgb[1] * 0.587 + rgb[2] * 0.114;

        // How many faces each spatial group holds, which is what decides how
        // many bands it can afford.
        let mut sizes: BTreeMap<(i32, i32, i32, u32), usize> = BTreeMap::new();
        for (centre, texture, _) in &faces {
            *sizes.entry(group(*centre, *texture)).or_default() += 1;
        }
        println!(
            "{} spatial groups, {:.1} faces each on average",
            sizes.len(),
            faces.len() as f64 / sizes.len() as f64
        );
        println!();
        println!("  scheme                          batches   x base   mean err   faces/batch");

        let mut measure = |name: String, bands_for: &dyn Fn(usize) -> u32| {
            let mut groups: BTreeMap<((i32, i32, i32, u32), u32), (usize, [f64; 3])> =
                BTreeMap::new();
            let band_of = |rgb: [f32; 3], bands: u32| -> u32 {
                if bands <= 1 {
                    0
                } else {
                    ((luma(rgb) / 255.0).clamp(0.0, 1.0) * (bands - 1) as f32).round() as u32
                }
            };
            for (centre, texture, rgb) in &faces {
                let key = group(*centre, *texture);
                let bands = bands_for(sizes[&key]);
                let entry = groups.entry((key, band_of(*rgb, bands))).or_default();
                entry.0 += 1;
                for channel in 0..3 {
                    entry.1[channel] += rgb[channel] as f64;
                }
            }
            let mut error = 0.0f64;
            for (centre, texture, rgb) in &faces {
                let key = group(*centre, *texture);
                let bands = bands_for(sizes[&key]);
                let (n, sum) = groups[&(key, band_of(*rgb, bands))];
                for channel in 0..3 {
                    error += ((sum[channel] / n as f64) as f32 - rgb[channel]).abs() as f64;
                }
            }
            println!(
                "  {name:<28} {:>8}   {:>5.2}x   {:>8.1}   {:>8.1}",
                groups.len(),
                groups.len() as f64 / sizes.len() as f64,
                error / (faces.len() * 3) as f64,
                faces.len() as f64 / groups.len() as f64,
            );
        };

        measure("flat, one tint per chunk".to_string(), &|_| 1);
        for bands in [2u32, 4, 6] {
            measure(format!("fixed {bands} bands"), &move |_| bands);
        }
        // Adaptive: a group may only split into as many bands as it has faces
        // to keep each batch worth a draw call.
        for floor in [8usize, 12, 16, 24, 32] {
            measure(format!("adaptive, floor {floor} faces"), &move |n| {
                ((n / floor) as u32).clamp(1, 6)
            });
        }
    }
    println!();
    let mut rows: Vec<(&u32, &usize)> = histogram.iter().collect();
    rows.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    println!("{} distinct vertex colours; commonest:", histogram.len());
    for (colour, n) in rows.iter().take(12) {
        let b = colour.to_le_bytes();
        println!(
            "  {:08X}  rgba {:3} {:3} {:3} {:3}   {n}",
            colour, b[0], b[1], b[2], b[3]
        );
    }

    if !focused.is_empty() {
        focused.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        println!();
        println!("{} vertices around the focus point:", focused.len());
        for (d, colour, point, name) in focused.iter().take(30) {
            let b = colour.to_le_bytes();
            println!(
                "  d {d:6.2}  {:08X} rgba {:3} {:3} {:3} {:3}  ({:8.2},{:8.2},{:7.2})  {name}",
                colour, b[0], b[1], b[2], b[3], point[0], point[1], point[2]
            );
        }
    }

    Ok(())
}
