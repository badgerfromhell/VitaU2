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

use std::collections::BTreeSet;
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let l4ra_path = args.next().ok_or(
        "Usage: residenttexcheck <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin> <target-record>",
    )?;

    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let y0_path = args.next().ok_or("missing Y0-stream.bin")?;

    let target_index: usize = args.next().ok_or("missing target record")?.parse()?;

    let l4ra = fs::read(l4ra_path)?;

    let stream = fs::read(stream_path)?;

    let y0_bytes = fs::read(y0_path)?;

    let directory = track_streamer::parse_track_streamer(&l4ra)?;

    let y0 = world_tpk::parse_world_tpk(&y0_bytes)?;

    let residents = spatial_residency::tight_overlap_residents(&directory, &stream, target_index)?;

    println!("NFSU2 AUTO-RESIDENT TEXTURE CHECK");

    println!("================================");

    println!();

    println!("Resident sections: {}", residents.len());

    println!("Y0 entries       : {}", y0.entries.len());

    println!();

    let mut all_wanted = BTreeSet::<u32>::new();

    let mut all_missing = BTreeSet::<u32>::new();

    for record in &residents {
        let slice = record.stream_slice(&stream)?;

        let section = world::inspect_section(slice, 0)?;

        let local = world_tpk::parse_world_tpk(slice).ok();

        let mut wanted = BTreeSet::<u32>::new();

        for def in &section.scenery_defs {
            let solid = section
                .local_solids
                .iter()
                .find(|s| s.hash == def.solid_hash)
                .ok_or_else(|| format!("{} solid {:08X} missing", record.name, def.solid_hash))?;

            for material in &solid.material_ranges {
                wanted.insert(material.texture_hash);

                all_wanted.insert(material.texture_hash);
            }
        }

        let local_entries = local.as_ref().map(|t| t.entries.len()).unwrap_or(0);

        println!("{} / section {}", record.name, record.section_number);

        println!("  textures used : {}", wanted.len());

        println!("  local entries : {}", local_entries);

        let mut y0_only = 0usize;

        let mut local_only = 0usize;

        let mut both = 0usize;

        let mut missing = 0usize;

        for hash in wanted {
            let in_y0 = y0.entry(hash).is_some();

            let local_entry = local.as_ref().and_then(|t| t.entry(hash));

            let in_local = local_entry.is_some();

            match (in_y0, in_local) {
                (true, false) => {
                    y0_only += 1;
                }

                (false, true) => {
                    local_only += 1;

                    let entry = local_entry.unwrap();

                    println!(
                        "  LOCAL   {:08X}  {}  {}x{}  {}",
                        hash,
                        entry.format.name(),
                        entry.width,
                        entry.height,
                        entry.name,
                    );
                }

                (true, true) => {
                    both += 1;

                    let entry = local_entry.unwrap();

                    println!(
                        "  BOTH    {:08X}  {}  {}x{}  {}",
                        hash,
                        entry.format.name(),
                        entry.width,
                        entry.height,
                        entry.name,
                    );
                }

                (false, false) => {
                    missing += 1;
                    all_missing.insert(hash);

                    println!("  MISSING {:08X}", hash);
                }
            }
        }

        println!(
            "  Y0={} LOCAL={} BOTH={} MISSING={}",
            y0_only, local_only, both, missing,
        );

        println!();
    }

    println!("Unique textures across residents: {}", all_wanted.len());

    println!("Still unresolved globally       : {}", all_missing.len());

    if !all_missing.is_empty() {
        println!();

        for hash in all_missing {
            println!("  {:08X}", hash);
        }
    }

    Ok(())
}
