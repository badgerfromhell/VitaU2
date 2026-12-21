#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::BTreeMap;
use std::env;
use std::fs;

const E26_TEXTURES: [u32; 16] = [
    0xF91D258C, 0xD1C901EF, 0xD1C98E50, 0x7AA659FF, 0x1ADA178B, 0xD43E8733, 0x14F90AE0, 0x05DBF74D,
    0xF73D059A, 0x24A80D32, 0x05DBF751, 0x05DBF74F, 0x5671B2B3, 0x76DAF5A9, 0x026FB3B1, 0x56122898,
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args().nth(1).ok_or(
        "Usage: worldtpkcheck \
             <Y0-stream.bin>",
    )?;

    let bytes = fs::read(&path)?;

    let tpk = world_tpk::parse_world_tpk(&bytes)?;

    println!("NFSU2 WORLD TPK CHECK");
    println!("=====================");
    println!("File : {}", path);
    println!("Bytes: {}", bytes.len());
    println!();

    println!("Directory entries : {}", tpk.entries.len());

    println!("Pixel pool offset : 0x{:08X}", tpk.pixel_payload_offset);

    println!("Pixel pool bytes  : {}", tpk.pixel_payload_size);

    println!();

    let mut found = 0usize;
    let mut formats: BTreeMap<String, usize> = BTreeMap::new();

    println!("=== E26 TEXTURES ===");

    for hash in E26_TEXTURES {
        match tpk.entry(hash) {
            Some(e) => {
                found += 1;

                *formats.entry(e.format.name()).or_default() += 1;

                println!(
                    "{:08X} idx={:4} \
                     {:4}x{:<4} {:5} {}",
                    e.hash,
                    e.index,
                    e.width,
                    e.height,
                    e.format.name(),
                    e.name,
                );
            }

            None => {
                println!("{hash:08X} MISSING");
            }
        }
    }

    println!();

    println!(
        "Resolved E26 textures: \
         {found}/{}",
        E26_TEXTURES.len()
    );

    println!();
    println!("=== E26 FORMAT COUNTS ===");

    for (format, count) in formats {
        println!("{format:5}: {count}");
    }

    Ok(())
}
