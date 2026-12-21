#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../world_topology.rs"]
mod world_topology;

#[path = "../spatial_residency.rs"]
mod spatial_residency;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let l4ra_path = args
        .next()
        .ok_or("Usage: residencycheck <L4RA.BUN> <STREAML4RA.BUN> <target-record>")?;

    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let target_index: usize = args.next().ok_or("missing target record")?.parse()?;

    let l4ra = fs::read(l4ra_path)?;

    let stream = fs::read(stream_path)?;

    let directory = track_streamer::parse_track_streamer(&l4ra)?;

    let target = directory
        .record(target_index)
        .ok_or("target record missing")?;

    let residents = spatial_residency::tight_overlap_residents(&directory, &stream, target_index)?;

    println!("NFSU2 SPATIAL RESIDENCY CHECK");

    println!("=============================");

    println!();

    println!(
        "Target: rec={} name={} section={}",
        target.index, target.name, target.section_number,
    );

    println!();

    println!("Automatically selected residents:");

    for r in &residents {
        println!(
            "  rec={:3} name={:<4} section={} offset=0x{:08X} span=0x{:08X}",
            r.index, r.name, r.section_number, r.stream_offset, r.stream_span,
        );
    }

    let indices = residents.iter().map(|r| r.index).collect::<Vec<_>>();

    println!();

    println!("Resident count : {}", residents.len());

    println!("Record indices : {:?}", indices);

    // Golden E26 regression.
    //
    // These values are NOT used for selection.
    // They only prove the spatial selector reproduced
    // the independently observed E26 neighborhood.
    let regression =
        target_index == 82 && indices == vec![79usize, 80usize, 82usize, 83usize, 84usize, 85usize];

    println!("E26 RESIDENCY REGRESSION: {}", regression);

    Ok(())
}
