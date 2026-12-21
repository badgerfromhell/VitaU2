#[path = "../drivable_sections.rs"]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../vita_supplements.rs"]
mod vita_supplements;
#[path = "../world.rs"]
mod world;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_topology.rs"]
mod world_topology;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra_path = args
        .next()
        .ok_or("Usage: vitasupplementcheck <L4RA.BUN> <STREAML4RA.BUN> <region>")?;
    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;
    let region_name = args.next().ok_or("missing region")?;

    let directory = track_streamer::parse_track_streamer(&fs::read(l4ra_path)?)?;
    let target = directory
        .find_name(&region_name)
        .ok_or_else(|| format!("region {} missing", region_name))?;
    let residency = vita_residency::VitaResidencyIndex::build(&directory, &stream_path)?;
    let residents = residency.overlap_record_indices_with_margin(target.index, 64.0)?;
    let supplement_index = vita_supplements::VitaSupplementIndex::build(&directory, &stream_path)?;
    let target_bounds = residency
        .section(target.index)
        .ok_or("target bounds missing")?
        .bounds();
    let supplements =
        supplement_index.load_for_bounds(&directory, &stream_path, target_bounds, 64.0)?;

    let mut primary_containers = 0usize;
    for &record_index in &residents {
        let record = directory.record(record_index).ok_or("resident missing")?;
        let bytes = vita_stream::read_stream_record(&stream_path, record)?;
        primary_containers += world::scenery_container_count(&bytes)?;
    }
    let supplemental_containers = supplements
        .iter()
        .map(|supplement| supplement.scenery_indices.len())
        .sum::<usize>();

    println!("VITA POPULATION INDEX CHECK");
    println!("Region: {} record {}", target.name, target.index);
    println!("Residents: {:?}", residents);
    println!("Primary scenery containers: {}", primary_containers);
    println!("Indexed supplemental records: {}", supplement_index.len());
    println!(
        "Selected supplements: {:?}",
        supplements
            .iter()
            .map(|supplement| { supplement.record_index })
            .collect::<Vec<_>>()
    );
    println!(
        "Selected supplemental containers: {}",
        supplemental_containers
    );
    println!("VITA POPULATION INDEX PASS");
    Ok(())
}
