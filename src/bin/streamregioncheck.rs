#[path = "../track_streamer.rs"]
mod track_streamer;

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

    let l4ra_path = args
        .next()
        .ok_or("Usage: streamregioncheck <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin>")?;

    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let y0_path = args.next().ok_or("missing Y0-stream.bin")?;

    let l4ra = fs::read(&l4ra_path)?;

    let stream = fs::read(&stream_path)?;

    let y0 = fs::read(&y0_path)?;

    let directory = track_streamer::parse_track_streamer(&l4ra)?;

    // Temporary resident set.
    //
    // The loader now consumes TrackStreamer records,
    // not hardcoded section filenames or extracted files.
    // Later this index set will come from residency logic.
    let resident_indices = [82usize, 83usize, 84usize];

    let resident_records = resident_indices
        .iter()
        .map(|&index| {
            directory
                .record(index)
                .ok_or_else(|| format!("TrackStreamer record {} missing", index))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let resident_slices = resident_records
        .iter()
        .map(|record| record.stream_slice(&stream))
        .collect::<Result<Vec<_>, _>>()?;

    println!("NFSU2 STREAM-DRIVEN REGION CHECK");

    println!("===============================");

    println!();

    println!("TrackStreamer records: {}", directory.records.len());

    println!("STREAM bytes         : {}", stream.len());

    println!();

    for r in &resident_records {
        println!(
            "{}  rec={:3} sec={}  offset=0x{:08X} span=0x{:08X} ({})",
            r.name, r.index, r.section_number, r.stream_offset, r.stream_span, r.stream_span,
        );
    }

    println!();

    println!("Slices:");

    for (record, slice) in resident_records.iter().zip(resident_slices.iter()) {
        println!("  {}: {} bytes", record.name, slice.len());
    }

    let region_inputs = resident_slices
        .iter()
        .map(|slice| (*slice, 0usize))
        .collect::<Vec<_>>();

    let region = world_region::build_world_region(&region_inputs, &y0)?;

    println!();

    for section in &region.sections {
        println!(
            "Section {}: meshes={} objects={} V={} T={} mats={}",
            section.section_number,
            section.meshes.len(),
            section.objects.len(),
            section.total_vertices(),
            section.total_triangles(),
            section.total_material_ranges(),
        );
    }

    println!();

    println!("Resident sections: {}", region.sections.len());

    println!("Meshes           : {}", region.total_meshes());

    println!("Objects          : {}", region.total_objects());

    println!("Vertices         : {}", region.total_vertices());

    println!("Indices          : {}", region.total_indices());

    println!("Triangles        : {}", region.total_triangles());

    println!("Material ranges  : {}", region.total_material_ranges());

    println!("Shared textures  : {}", region.textures.len());

    println!("Decoded RGBA     : {} bytes", region.total_rgba_bytes());

    println!();

    // Golden regression for our current temporary
    // resident set. The loader above is generic; these
    // specific values only verify that nothing changed.
    let records_ok = resident_records.len() == 3
        && resident_slices.len() == 3
        && resident_records[0].index == 82
        && resident_records[0].name == "E26"
        && resident_records[0].section_number == 526
        && resident_slices[0].len() == 0x12010
        && resident_records[1].index == 83
        && resident_records[1].name == "E27"
        && resident_records[1].section_number == 527
        && resident_slices[1].len() == 0x26130
        && resident_records[2].index == 84
        && resident_records[2].name == "E28"
        && resident_records[2].section_number == 528
        && resident_slices[2].len() == 0x0B8A0;

    let region_ok = region.sections.len() == 3
        && region.total_meshes() == 34
        && region.total_objects() == 34
        && region.total_vertices() == 2733
        && region.total_indices() == 6102
        && region.total_triangles() == 2034
        && region.total_material_ranges() == 95
        && region.textures.len() == 25
        && region.total_rgba_bytes() == 5_521_408;

    println!("Directory regression: {}", records_ok);

    println!("Region regression   : {}", region_ok);

    println!("STREAM REGION PASS  : {}", records_ok && region_ok);

    Ok(())
}
