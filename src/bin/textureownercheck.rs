#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../world_tpk.rs"]
mod world_tpk;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let l4ra_path = args
        .next()
        .ok_or("Usage: textureownercheck <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin> <hash>")?;

    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let y0_path = args.next().ok_or("missing Y0-stream.bin")?;

    let hash_text = args.next().ok_or("missing texture hash")?;

    let hash = u32::from_str_radix(hash_text.trim_start_matches("0x"), 16)?;

    let l4ra = fs::read(l4ra_path)?;
    let stream = fs::read(stream_path)?;
    let y0_bytes = fs::read(y0_path)?;

    let directory = track_streamer::parse_track_streamer(&l4ra)?;

    let y0 = world_tpk::parse_world_tpk(&y0_bytes)?;

    if let Some(entry) = y0.entry(hash) {
        println!(
            "SHARED Y0 {:08X} {} {}x{} image=0x{:X} chain=0x{:X} top=0x{:X} palette=0x{:X}+0x{:X} {}",
            hash,
            entry.format.name(),
            entry.width,
            entry.height,
            entry.image_placement,
            entry.image_chain_size,
            entry.top_mip_size,
            entry.palette_placement,
            entry.palette_size,
            entry.name,
        );
    }

    let mut owners = 0usize;

    for record in directory.payload_records() {
        let slice = record.stream_slice(&stream)?;

        let Ok(tpk) = world_tpk::parse_world_tpk(slice) else {
            continue;
        };

        if let Some(entry) = tpk.entry(hash) {
            owners += 1;

            println!(
                "LOCAL rec={} name={} section={} {:08X} {} {}x{} image=0x{:X} chain=0x{:X} top=0x{:X} palette=0x{:X}+0x{:X} {}",
                record.index,
                record.name,
                record.section_number,
                hash,
                entry.format.name(),
                entry.width,
                entry.height,
                entry.image_placement,
                entry.image_chain_size,
                entry.top_mip_size,
                entry.palette_placement,
                entry.palette_size,
                entry.name,
            );
        }
    }

    println!("Local owners: {}", owners);

    Ok(())
}
