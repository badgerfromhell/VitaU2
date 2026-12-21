#[path = "../world.rs"]
mod world;

#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::BTreeSet;
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let section_path = args
        .next()
        .ok_or("Usage: sectiontexcheck <section.bin> <Y0-stream.bin>")?;

    let shared_path = args.next().ok_or("missing Y0-stream.bin")?;

    let section_bytes = fs::read(&section_path)?;

    let shared_bytes = fs::read(&shared_path)?;

    let section = world::inspect_section(&section_bytes, 0)?;

    let shared = world_tpk::parse_world_tpk(&shared_bytes)?;

    // Primary sections we've examined contain a local
    // B3300000 too, so the same parser can inspect it.
    let local = world_tpk::parse_world_tpk(&section_bytes).ok();

    let mut wanted = BTreeSet::<u32>::new();

    for def in &section.scenery_defs {
        let solid = section
            .local_solids
            .iter()
            .find(|s| s.hash == def.solid_hash)
            .ok_or_else(|| format!("solid {:08X} missing", def.solid_hash))?;

        for material in &solid.material_ranges {
            wanted.insert(material.texture_hash);
        }
    }

    println!("NFSU2 SECTION TEXTURE CHECK");

    println!("===========================");

    println!();

    println!("Section       : {}", section.section_number);

    println!("Used textures : {}", wanted.len());

    println!("Y0 entries    : {}", shared.entries.len());

    println!(
        "Local entries : {}",
        local.as_ref().map(|t| t.entries.len()).unwrap_or(0)
    );

    println!();

    let mut shared_only = 0usize;

    let mut local_only = 0usize;

    let mut both = 0usize;

    let mut missing = 0usize;

    for hash in wanted {
        let s = shared.entry(hash);

        let l = local.as_ref().and_then(|t| t.entry(hash));

        let status = match (s.is_some(), l.is_some()) {
            (true, false) => {
                shared_only += 1;
                "Y0"
            }

            (false, true) => {
                local_only += 1;
                "LOCAL"
            }

            (true, true) => {
                both += 1;
                "BOTH"
            }

            (false, false) => {
                missing += 1;
                "MISSING"
            }
        };

        let entry = l.or(s);

        match entry {
            Some(e) => {
                println!(
                    "{hash:08X}  {:7}  {:4}x{:<4} {:5}  {}",
                    status,
                    e.width,
                    e.height,
                    e.format.name(),
                    e.name,
                );
            }

            None => {
                println!("{hash:08X}  MISSING");
            }
        }
    }

    println!();

    println!("Y0 only   : {shared_only}");

    println!("Local only: {local_only}");

    println!("Both      : {both}");

    println!("Missing   : {missing}");

    Ok(())
}
