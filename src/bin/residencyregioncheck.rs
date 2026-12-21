#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../world_topology.rs"]
mod world_topology;

#[path = "../spatial_residency.rs"]
mod spatial_residency;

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

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let l4ra_path =
        args.next().ok_or(
            "Usage: residencyregioncheck <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin> <target-record> [margin]"
        )?;

    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let y0_path = args.next().ok_or("missing Y0-stream.bin")?;

    let target_index: usize = args.next().ok_or("missing target record")?.parse()?;

    let margin: f32 = args
        .next()
        .map(|value| value.parse())
        .transpose()?
        .unwrap_or(0.0);

    let l4ra = fs::read(l4ra_path)?;

    let stream = fs::read(stream_path)?;

    let y0 = fs::read(y0_path)?;

    let directory = track_streamer::parse_track_streamer(&l4ra)?;

    let target = directory
        .record(target_index)
        .ok_or("target record missing")?;

    let residents = spatial_residency::overlap_residents_with_margin(
        &directory,
        &stream,
        target_index,
        margin,
    )?;

    println!("NFSU2 AUTO-RESIDENT REGION CHECK");

    println!("================================");

    println!();

    println!(
        "Target: rec={} name={} section={}",
        target.index, target.name, target.section_number,
    );

    println!("Residency margin: {:.1}", margin);

    println!("Selected residents: {}", residents.len());

    println!();

    // -----------------------------------------------------
    // Parse each selected section independently first.
    // This makes the first unsupported section obvious.
    // -----------------------------------------------------

    let mut slices = Vec::<&[u8]>::with_capacity(residents.len());

    for record in &residents {
        let slice = record.stream_slice(&stream)?;

        print!(
            "rec={:3} {:<4} sec={} bytes={:<7}  ",
            record.index,
            record.name,
            record.section_number,
            slice.len(),
        );

        match world::inspect_section(slice, 0) {
            Ok(section) => {
                println!(
                    "PASS defs={} solids={}/{} V={} T={}",
                    section.scenery_defs.len(),
                    section.resolved_count,
                    section.scenery_defs.len(),
                    section.resolved_vertices,
                    section.resolved_triangles,
                );
            }

            Err(e) => {
                println!("FAIL {}", e);

                return Err(format!(
                    "{} / section {} parse failed: {}",
                    record.name, record.section_number, e,
                )
                .into());
            }
        }

        slices.push(slice);
    }

    println!();
    println!("All selected section geometry parsed.");

    // -----------------------------------------------------
    // Build one region from the automatically selected set.
    // -----------------------------------------------------

    let region_inputs = slices
        .iter()
        .map(|slice| (*slice, 0usize))
        .collect::<Vec<_>>();

    println!("Building shared WorldRegion...");

    let auxiliary_inputs = directory
        .records
        .iter()
        .take(26)
        .filter(|record| record.name.starts_with('Y') && record.name != "Y0")
        .map(|record| record.stream_slice(&stream))
        .collect::<Result<Vec<_>, _>>()?;

    let region = match world_region::build_world_region_with_auxiliary_textures(
        &region_inputs,
        &y0,
        &auxiliary_inputs,
    ) {
        Ok(region) => region,

        Err(e) => {
            println!("WORLD REGION FAIL: {}", e);

            return Err(e.into());
        }
    };

    println!();
    println!("WORLD REGION PASS");

    println!();

    let mut shared_slots = std::collections::BTreeSet::<usize>::new();

    let mut local_slots = std::collections::BTreeSet::<usize>::new();

    let mut auxiliary_slots = std::collections::BTreeSet::<usize>::new();

    for (record, section) in residents.iter().zip(region.sections.iter()) {
        let mut shared = 0usize;

        let mut local = 0usize;

        let mut auxiliary = 0usize;

        for binding in &section.texture_bindings {
            match binding.source {
                world_region::RegionTextureSource::Shared => {
                    shared += 1;

                    shared_slots.insert(binding.texture_index);
                }

                world_region::RegionTextureSource::Local => {
                    local += 1;

                    local_slots.insert(binding.texture_index);
                }

                world_region::RegionTextureSource::Auxiliary => {
                    auxiliary += 1;

                    auxiliary_slots.insert(binding.texture_index);
                }
            }
        }

        println!(
            "rec={:3} {:<4} sec={} meshes={} objects={} V={} T={} mats={} tex={} shared={} local={} aux={}",
            record.index,
            record.name,
            section.section_number,
            section.meshes.len(),
            section.objects.len(),
            section.total_vertices(),
            section.total_triangles(),
            section.total_material_ranges(),
            section.texture_bindings.len(),
            shared,
            local,
            auxiliary,
        );

        let mut moved_objects = 0usize;

        let mut rotated_objects = 0usize;

        for object in &section.objects {
            let position_nonzero = object.position.iter().any(|&v| v.abs() > 0.0001);

            if position_nonzero {
                moved_objects += 1;
            }

            // Packed scenery rotations are already
            // decoded into the object's matrix/quaternion
            // representation by the existing parser.
            //
            // Print any object whose rotation differs
            // from the identity representation used by
            // our previously verified E26/E27/E28 data.
            let r = &object.rotation;

            let identity = (r[0][0] - 1.0).abs() < 0.0001
                && r[0][1].abs() < 0.0001
                && r[0][2].abs() < 0.0001
                && r[1][0].abs() < 0.0001
                && (r[1][1] - 1.0).abs() < 0.0001
                && r[1][2].abs() < 0.0001
                && r[2][0].abs() < 0.0001
                && r[2][1].abs() < 0.0001
                && (r[2][2] - 1.0).abs() < 0.0001;

            if !identity {
                rotated_objects += 1;
            }

            if position_nonzero || !identity {
                println!(
                    "    object={} pos=({:.3},{:.3},{:.3}) rot=[[{:.4},{:.4},{:.4}],[{:.4},{:.4},{:.4}],[{:.4},{:.4},{:.4}]]",
                    object.scenery_name,
                    object.position[0],
                    object.position[1],
                    object.position[2],
                    r[0][0], r[0][1], r[0][2],
                    r[1][0], r[1][1], r[1][2],
                    r[2][0], r[2][1], r[2][2],
                );
            }
        }

        println!(
            "    transforms: moved={} rotated={}",
            moved_objects, rotated_objects,
        );

        for binding in &section.texture_bindings {
            if binding.source == world_region::RegionTextureSource::Local {
                println!(
                    "    LOCAL {:08X} -> region texture slot {}",
                    binding.hash, binding.texture_index,
                );
            }
        }
    }

    println!();

    println!("Unique shared texture slots: {}", shared_slots.len());

    println!("Unique local texture slots : {}", local_slots.len());

    println!("Unique aux texture slots   : {}", auxiliary_slots.len());

    println!();

    println!("Resident sections: {}", region.sections.len());

    println!("Meshes           : {}", region.total_meshes());

    println!("Objects          : {}", region.total_objects());

    println!("Vertices         : {}", region.total_vertices());

    println!("Indices          : {}", region.total_indices());

    println!("Triangles        : {}", region.total_triangles());

    println!("Material ranges  : {}", region.total_material_ranges());

    println!("Unique textures  : {}", region.textures.len());

    println!("Decoded RGBA     : {} bytes", region.total_rgba_bytes());

    println!();

    println!("AUTO-RESIDENT REGION PASS: true");

    Ok(())
}
