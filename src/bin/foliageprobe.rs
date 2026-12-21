//! Is the world's alpha-cut geometry authored double-sided?
//!
//! The cutout pass draws with depth write disabled, so a hedge's far faces
//! paint over its near faces and you can see into it. Enabling back-face
//! culling would fix that outright, but only if every card in the mesh already
//! carries a back face of its own; if foliage is authored as single planes
//! that rely on two-sided rasterisation, culling would delete half of every
//! tree.
//!
//! This counts, per object, how many triangles have a twin with the same three
//! positions in the opposite winding. That is the whole question.

#![allow(dead_code)]

#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world.rs"]
mod world;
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

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;

const FIRST_PRIMARY: usize = 26;

/// Positions are quantised before comparison. The two halves of a card are
/// the same vertices in the source mesh, so this only has to survive f32
/// round-tripping, not authoring slop.
fn key(position: [f32; 3]) -> (i32, i32, i32) {
    let q = |value: f32| (value * 256.0).round() as i32;
    (q(position[0]), q(position[1]), q(position[2]))
}

#[derive(Default)]
struct Row {
    triangles: usize,
    twinned: usize,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra_path = args
        .next()
        .ok_or("Usage: foliageprobe <L4RA.BUN> <STREAML4RA.BUN> [name-substring ...]")?;
    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;
    let filters = args
        .map(|filter| filter.to_ascii_uppercase())
        .collect::<Vec<_>>();

    let l4ra = fs::read(l4ra_path)?;
    let stream = fs::read(stream_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let y0 = directory
        .find_name("Y0")
        .ok_or("Y0 record missing from the stream directory")?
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

    let mut rows = BTreeMap::<String, Row>::new();
    let mut seen_meshes = HashSet::<String>::new();
    let mut cutout_total = Row::default();

    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream).map(<[u8]>::to_vec) else {
            continue;
        };
        let Ok(scenery_count) = world::scenery_container_count(&bytes) else {
            continue;
        };
        let inputs = (0..scenery_count)
            .map(|index| (bytes.as_slice(), index))
            .collect::<Vec<_>>();
        let Ok(region) = world_region::build_world_region_allowing_missing_textures(
            &inputs,
            &y0,
            &auxiliary_inputs,
        ) else {
            continue;
        };

        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                // One instance of each distinct solid is enough; Bayview
                // places the same hedge hundreds of times.
                let identity = format!("{}/{}", object.scenery_name, mesh.name);
                if !seen_meshes.insert(identity) {
                    continue;
                }
                let upper = object.scenery_name.to_ascii_uppercase();
                let wanted =
                    filters.is_empty() || filters.iter().any(|filter| upper.contains(filter));

                for material in &mesh.materials {
                    let decoded = region.texture_for_section(section_index, material.texture_hash);
                    let texture_name = decoded.map(|texture| texture.name.as_str());
                    let mode = world_semantics::world_alpha_mode_for_material(
                        &object.scenery_name,
                        &mesh.name,
                        texture_name,
                        material.texture_hash,
                        material.shader,
                        material.flags,
                        world_semantics::TextureAlphaEvidence::from_shape(
                            decoded.map(|texture| texture.alpha_shape()),
                        ),
                    );
                    if mode != world_semantics::WorldAlphaMode::Cutout {
                        continue;
                    }
                    let start = material.index_offset;
                    let end = start.saturating_add(material.index_count);
                    let Some(indices) = mesh.indices.get(start..end) else {
                        continue;
                    };

                    // Index every triangle by its position set, then ask how
                    // many of them also appear wound the other way.
                    let mut forward = HashMap::<[(i32, i32, i32); 3], usize>::new();
                    let mut triangles = Vec::new();
                    for face in indices.chunks_exact(3) {
                        let Some(points) = face
                            .iter()
                            .map(|index| {
                                mesh.vertices.get(*index as usize).map(|v| key(v.position))
                            })
                            .collect::<Option<Vec<_>>>()
                        else {
                            continue;
                        };
                        let points = [points[0], points[1], points[2]];
                        triangles.push(points);
                        *forward.entry(canonical(points)).or_default() += 1;
                    }

                    let mut twinned = 0usize;
                    for points in &triangles {
                        let reversed = canonical([points[0], points[2], points[1]]);
                        if forward.contains_key(&reversed) && reversed != canonical(*points) {
                            twinned += 1;
                        }
                    }

                    let row = rows.entry(object.scenery_name.clone()).or_default();
                    row.triangles += triangles.len();
                    row.twinned += twinned;
                    cutout_total.triangles += triangles.len();
                    cutout_total.twinned += twinned;
                    let _ = wanted;
                }
            }
        }
    }

    println!("DOUBLE-SIDED CHECK over cutout materials, one instance per distinct solid");
    println!("=====================================================================");
    let mut listed = rows
        .iter()
        .filter(|(name, _)| {
            let upper = name.to_ascii_uppercase();
            filters.is_empty() || filters.iter().any(|filter| upper.contains(filter))
        })
        .collect::<Vec<_>>();
    listed.sort_by(|a, b| b.1.triangles.cmp(&a.1.triangles));
    for (name, row) in listed.iter().take(40) {
        println!(
            "  {:>7} tri  {:>5.1}% have a reversed twin   {name}",
            row.triangles,
            100.0 * row.twinned as f64 / row.triangles.max(1) as f64,
        );
    }

    println!();
    println!(
        "ALL cutout geometry: {} triangles, {:.1}% carry a reversed twin",
        cutout_total.triangles,
        100.0 * cutout_total.twinned as f64 / cutout_total.triangles.max(1) as f64,
    );
    println!();
    println!("A high percentage means back-face culling is safe in the cutout pass:");
    println!("every card already owns its own back face, so nothing disappears.");

    Ok(())
}

/// Rotates a triangle's three keys to a fixed starting point without changing
/// their order, so the same face written from any of its three vertices
/// compares equal while the opposite winding still does not.
fn canonical(points: [(i32, i32, i32); 3]) -> [(i32, i32, i32); 3] {
    let smallest = (0..3)
        .min_by_key(|index| points[*index])
        .unwrap_or_default();
    [
        points[smallest],
        points[(smallest + 1) % 3],
        points[(smallest + 2) % 3],
    ]
}
