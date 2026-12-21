//! Which materials the runtime classifies as cutout or blend, and how much of
//! the world that is.
//!
//! The cutout pass draws with depth write disabled, so anything that lands in
//! it stops occluding the scenery behind it and stops occluding its own back
//! faces. That is only correct for genuine alpha-cut cards. This walks every
//! record and reports what actually ends up there, by triangle count, so a
//! name needle that matches more than it meant to is visible rather than
//! inferred.
//!
//! VERTEX ALPHA counts the vertex alpha the original multiplies into a
//! blended or alpha-tested material's texel (`a = tex.a vc.a`), which the
//! alpha test at 95/255 reads too (item 60's rest, `world_lit`): blend 0 is
//! the alpha-tested set.
//!
//! Its last section, TRANSLUCENT, lists the textures whose pack blend byte
//! is 1, 3 or 4 that the cook sends to the cutout pass: the original draws
//! them with no depth write (`0x5BCC30`), which the port's cutout pass,
//! writing depth since item 172, does not; `world_semantics::
//! TRANSLUCENT_TEXTURES` is that list for every region.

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

use std::collections::BTreeMap;
use std::env;
use std::fs;

const FIRST_PRIMARY: usize = 26;

/// The name needles [`world_semantics::world_alpha_mode`] tests for cutout,
/// repeated here so the census can say which one matched. Keeping a copy is
/// deliberate: if the two drift, the census stops explaining the runtime and
/// the difference shows up as an unattributed row.
const CUTOUT_NEEDLES: [&str; 9] = [
    "CHAINLINK",
    "FENCE",
    "GRATE",
    "LEAF",
    "TREE",
    "BUSH",
    "SHRUB",
    "PLANT",
    "PALM",
];

#[derive(Default)]
struct Tally {
    triangles: usize,
    materials: usize,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra_path = args
        .next()
        .ok_or("Usage: alphacensus <L4RA.BUN> <STREAML4RA.BUN>")?;
    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let l4ra = fs::read(l4ra_path)?;
    let stream = fs::read(stream_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    // The shared texture bank is a record in the stream, not a file beside it.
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

    let mut by_mode = BTreeMap::<u8, Tally>::new();
    let mut cutout_rows = BTreeMap::<(String, String, String), usize>::new();
    let mut blend_rows = BTreeMap::<(String, String), usize>::new();
    let mut records_walked = 0usize;
    let mut cutout_alpha_bearing = 0usize;
    let mut cutout_opaque = 0usize;
    let mut demoted = 0usize;
    let mut demoted_rows = BTreeMap::<(String, String, String), usize>::new();
    let mut unclaimed = 0usize;
    let mut unclaimed_rows = BTreeMap::<(String, String, String), usize>::new();
    let mut p8_translucent = 0usize;
    let mut vertex_alpha = BTreeMap::<(u8, &str), usize>::new();
    let mut vertex_alpha_rows = BTreeMap::<(u8, String, String, u32), usize>::new();
    let mut translucent = BTreeMap::<u32, (String, u8)>::new();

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
        records_walked += 1;

        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for material in &mesh.materials {
                    let decoded = region.texture_for_section(section_index, material.texture_hash);
                    let texture_name = decoded.map(|texture| texture.name.as_str());
                    let transparent = decoded.is_some_and(|texture| texture.carries_transparency());
                    let evidence = world_semantics::TextureAlphaEvidence::from_shape(
                        decoded.map(|texture| texture.alpha_shape()),
                    );
                    let proposed = world_semantics::world_alpha_mode(
                        &object.scenery_name,
                        &mesh.name,
                        texture_name,
                        material.shader,
                        material.flags,
                    );
                    // The pass as the cook takes it: the pack's own bytes when
                    // the texture resolved (2026-09-25), the names otherwise.
                    let pack = decoded.map(|texture| world_semantics::PackBlend {
                        blend: texture.blend,
                        alpha_test: texture.alpha_test,
                    });
                    let mode = world_semantics::world_alpha_mode_for_texture(
                        &object.scenery_name,
                        &mesh.name,
                        texture_name,
                        material.texture_hash,
                        material.shader,
                        material.flags,
                        evidence,
                        pack,
                    );
                    if let (Some(pack), Some(texture)) = (pack, decoded) {
                        if matches!(pack.blend, 1 | 3 | 4)
                            && mode == world_semantics::WorldAlphaMode::Cutout
                        {
                            translucent
                                .entry(material.texture_hash)
                                .or_insert((texture.name.clone(), pack.blend));
                        }
                    }
                    let triangles = material.index_count / 3;
                    // A blended or alpha-tested material's vertex alpha,
                    // which the original multiplies into its texture's (`a =
                    // tex.a vc.a`) and tests at 95/255.
                    if let Some(pack) = pack.filter(|pack| pack.blend != 0 || pack.alpha_test == 1)
                    {
                        let start = material.index_offset;
                        let run = mesh
                            .indices
                            .get(start..start + material.index_count)
                            .unwrap_or(&[]);
                        let alphas = run
                            .iter()
                            .filter_map(|index| mesh.vertices.get(*index as usize))
                            .map(|vertex| vertex.colour >> 24)
                            .collect::<Vec<_>>();
                        if !alphas.is_empty() {
                            let mean = alphas.iter().sum::<u32>() / alphas.len() as u32;
                            let bucket = match mean {
                                0 => "0",
                                1..=63 => "1-63",
                                64..=127 => "64-127",
                                128..=191 => "128-191",
                                192..=254 => "192-254",
                                _ => "255",
                            };
                            *vertex_alpha.entry((pack.blend, bucket)).or_default() += triangles;
                            if mean < 255 {
                                *vertex_alpha_rows
                                    .entry((
                                        pack.blend,
                                        object.scenery_name.clone(),
                                        texture_name.unwrap_or("<missing>").to_string(),
                                        mean,
                                    ))
                                    .or_default() += triangles;
                            }
                        }
                    }
                    if proposed == world_semantics::WorldAlphaMode::Cutout
                        && mode != world_semantics::WorldAlphaMode::Cutout
                    {
                        demoted += triangles;
                        *demoted_rows
                            .entry((
                                object.scenery_name.clone(),
                                texture_name.unwrap_or("<missing>").to_string(),
                                decoded.map_or_else(
                                    || "?".to_string(),
                                    |texture| texture.format.name(),
                                ),
                            ))
                            .or_default() += triangles;
                    }
                    let tally = by_mode.entry(mode as u8).or_default();
                    tally.triangles += triangles;
                    tally.materials += 1;

                    let texture = texture_name.unwrap_or("<missing>");
                    match mode {
                        world_semantics::WorldAlphaMode::Cutout => {
                            let combined =
                                format!("{} {} {}", object.scenery_name, mesh.name, texture)
                                    .to_ascii_uppercase();
                            let why = if matches!(
                                world_semantics::object_family(&object.scenery_name),
                                world_semantics::ObjectFamily::Vegetation
                            ) {
                                "XT_ family".to_string()
                            } else {
                                CUTOUT_NEEDLES
                                    .iter()
                                    .find(|needle| combined.contains(**needle))
                                    .map(|needle| (*needle).to_string())
                                    .unwrap_or_else(|| "?".to_string())
                            };
                            if transparent {
                                cutout_alpha_bearing += triangles;
                            } else {
                                cutout_opaque += triangles;
                            }
                            *cutout_rows
                                .entry((
                                    why,
                                    object.scenery_name.clone(),
                                    format!(
                                        "{texture} [{}]",
                                        match (decoded.is_some(), transparent) {
                                            (false, _) => "unresolved",
                                            (true, true) => "alpha",
                                            (true, false) => "OPAQUE",
                                        }
                                    ),
                                ))
                                .or_default() += triangles;
                        }
                        world_semantics::WorldAlphaMode::Blend => {
                            *blend_rows
                                .entry((object.scenery_name.clone(), texture.to_string()))
                                .or_default() += triangles;
                        }
                        world_semantics::WorldAlphaMode::OpaqueOrCutout => {
                            // The mirror image of the demotion question: a
                            // material the name rules never proposed as a
                            // cutout, bound to a texture that demonstrably
                            // carries transparency. OpaqueOrCutout forces
                            // alpha to 255 on upload, so every one of these
                            // has its holes filled in with whatever RGB sits
                            // under them, which for a cut texture is black.
                            if transparent {
                                unclaimed += triangles;
                                if decoded.is_some_and(|texture| {
                                    texture.format == world_tpk::WorldTexFormat::P8
                                }) {
                                    p8_translucent += triangles;
                                }
                                *unclaimed_rows
                                    .entry((
                                        object.scenery_name.clone(),
                                        texture.to_string(),
                                        decoded.map_or_else(
                                            || "?".to_string(),
                                            |texture| texture.format.name(),
                                        ),
                                    ))
                                    .or_default() += triangles;
                            }
                        }
                    }
                }
            }
        }
    }

    println!("ALPHA MODE CENSUS over {records_walked} records");
    println!("=======================================");
    let total: usize = by_mode.values().map(|tally| tally.triangles).sum();
    for (mode, tally) in &by_mode {
        let label = match mode {
            0 => "OpaqueOrCutout",
            1 => "Cutout",
            _ => "Blend",
        };
        println!(
            "{label:<16} {:>9} triangles ({:>5.2}%)  {:>6} materials",
            tally.triangles,
            100.0 * tally.triangles as f64 / total.max(1) as f64,
            tally.materials,
        );
    }

    println!();
    println!("Demoted out of the cutout pass by their own texture: {demoted} triangles");

    let cutout_total = (cutout_alpha_bearing + cutout_opaque).max(1);
    println!();
    println!(
        "Of the cutout triangles, {cutout_alpha_bearing} ({:.1}%) use a texture that can          actually be transparent; the other {cutout_opaque} ({:.1}%) resolved nowhere, so          nothing about them is proved and they keep the name's answer.",
        100.0 * cutout_alpha_bearing as f64 / cutout_total as f64,
        100.0 * cutout_opaque as f64 / cutout_total as f64,
    );

    println!();
    println!("CUTOUT, by what matched, largest first");
    let mut rows = cutout_rows.into_iter().collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    for ((why, object, texture), triangles) in rows.iter().take(45) {
        println!("  {triangles:>7}  [{why}] {object} / {texture}");
    }

    println!();
    println!(
        "OPAQUE-CLASSIFIED but the texture carries transparency: {unclaimed} triangles          (of which {p8_translucent} are P8, whose upload ignores the classification entirely)"
    );
    let mut rows = unclaimed_rows.clone().into_iter().collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    for ((object, texture, format), triangles) in rows.iter().take(40) {
        println!("  {triangles:>7}  {object} / {texture} ({format})");
    }

    println!();
    println!("DEMOTED out of cutout by an opaque texture, largest first");
    let mut rows = demoted_rows.into_iter().collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    for ((object, texture, format), triangles) in rows.iter().take(60) {
        println!("  {triangles:>7}  {object} / {texture} ({format})");
    }

    println!();
    println!("BLEND, largest first");
    let mut rows = blend_rows.into_iter().collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    for ((object, texture), triangles) in rows.iter().take(20) {
        println!("  {triangles:>7}  {object} / {texture}");
    }

    println!();
    println!(
        "VERTEX ALPHA of the blended and alpha-tested materials (pack blend, 0 the          tested; mean vc.a): triangles"
    );
    for ((blend, bucket), triangles) in &vertex_alpha {
        println!("  blend {blend}  vc.a {bucket:<8} {triangles:>8}");
    }
    let mut rows = vertex_alpha_rows.into_iter().collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    println!("  under 255, largest first:");
    for ((blend, object, texture, mean), triangles) in rows.iter().take(30) {
        println!("  {triangles:>7}  blend {blend} vc.a {mean:>3}  {object} / {texture}");
    }

    println!();
    println!("TRANSLUCENT (pack blend 1, 3 or 4 in the cutout pass): hash, blend, name");
    for (hash, (name, blend)) in &translucent {
        println!("  0x{hash:08X} {blend} {name}");
    }

    Ok(())
}
