#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../spatial_residency.rs"]
mod spatial_residency;

#[path = "../world_topology.rs"]
mod world_topology;

#[path = "../world.rs"]
mod world;

#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

#[path = "../world_scene.rs"]
mod world_scene;

#[path = "../world_region.rs"]
mod world_region;

#[path = "../world_semantics.rs"]
mod world_semantics;

use std::env;
use std::fs;

const PROBE_HASH: u32 = 0x24A8_0D32;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra = fs::read(args.next().ok_or("missing L4RA.BUN")?)?;
    let stream = fs::read(args.next().ok_or("missing STREAML4RA.BUN")?)?;
    let y0 = fs::read(args.next().ok_or("missing Y0-stream.bin")?)?;
    let target: usize = args.next().unwrap_or_else(|| "243".into()).parse()?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let residents =
        spatial_residency::overlap_residents_with_margin(&directory, &stream, target, 64.0)?;
    let resident_inputs = residents
        .iter()
        .map(|record| record.stream_slice(&stream).map(|slice| (slice, 0usize)))
        .collect::<Result<Vec<_>, _>>()?;
    let auxiliary_inputs = directory
        .records
        .iter()
        .take(26)
        .filter(|record| record.name.starts_with('Y') && record.name != "Y0")
        .map(|record| record.stream_slice(&stream))
        .collect::<Result<Vec<_>, _>>()?;
    let region = world_region::build_world_region_with_auxiliary_textures(
        &resident_inputs,
        &y0,
        &auxiliary_inputs,
    )?;

    println!("P34 resident DXT1 candidates:");
    for texture in &region.textures {
        if texture.format == world_tpk::WorldTexFormat::Dxt1 {
            let tpk = world_tpk::parse_world_tpk(&y0)?;
            if let Some(entry) = tpk.entry(texture.hash) {
                println!(
                    "{:08X} {} {}x{} top={} chain={} {}",
                    texture.hash,
                    entry.format.name(),
                    texture.width,
                    texture.height,
                    entry.top_mip_size,
                    entry.image_chain_size,
                    texture.name,
                );
            } else {
                println!(
                    "{:08X} DXT1 {}x{} local/aux {}",
                    texture.hash, texture.width, texture.height, texture.name,
                );
            }
        }
    }

    println!("References to fixed probe {PROBE_HASH:08X}:");
    for section in &region.sections {
        for object in &section.objects {
            let mesh = &section.meshes[object.mesh_index];
            if mesh
                .materials
                .iter()
                .any(|material| material.texture_hash == PROBE_HASH)
            {
                println!(
                    "section {} object {} mesh {} visible={} local={} event={}",
                    section.section_number,
                    object.scenery_name,
                    mesh.name,
                    world::scenery_visible_in_free_roam(object.flags),
                    world_semantics::is_local_world_object(&object.scenery_name),
                    world_semantics::is_race_event_object(&object.scenery_name),
                );
            }
        }
    }

    println!("DXT1 references in target section:");
    let dxt1_hashes = region
        .textures
        .iter()
        .filter(|texture| texture.format == world_tpk::WorldTexFormat::Dxt1)
        .map(|texture| texture.hash)
        .collect::<std::collections::BTreeSet<_>>();
    let target_section = directory
        .record(target)
        .map(|record| record.section_number as i32);
    for section in &region.sections {
        if Some(section.section_number) != target_section {
            continue;
        }
        for object in &section.objects {
            let mesh = &section.meshes[object.mesh_index];
            for material in &mesh.materials {
                if dxt1_hashes.contains(&material.texture_hash) {
                    println!(
                        "{:08X} object {} mesh {}",
                        material.texture_hash, object.scenery_name, mesh.name,
                    );
                }
            }
        }
    }

    Ok(())
}
