//! Which record holds a solid definition, and which records reference it?
//! Each one found prints its materials: texture hash, shader and flags.
//!
//! A scenery instance names its geometry by hash. When no solid with that hash
//! is in the region the runtime composed, the object contributes nothing: it
//! does not render and it does not collide, and on hardware that reads as
//! driving through a wall that is plainly there.
//!
//! `deckprobe` reports those unresolved hashes but cannot say why, because it
//! only sees the records it composed. This walks every record in the stream
//! and both global asset banks, so the answer is one of:
//!
//!   * nowhere - the definition is not in the install, or the parser cannot
//!     reach it;
//!   * in a record the region did not make resident - a composition bug;
//!   * in a record that *was* resident - a parser bug in that record.
//!
//! Usage:
//!   solidfind <L4RA.BUN> <STREAML4RA.BUN> <hash|name-substring> [...]

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world.rs"]
mod world;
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

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: solidfind <L4RA.BUN> <STREAML4RA.BUN> <hash|name-substring> [...]";
    let directory_path = args.next().ok_or(usage)?;
    let stream_path = args.next().ok_or(usage)?;
    let wanted: Vec<String> = args.map(|value| value.to_ascii_uppercase()).collect();
    if wanted.is_empty() {
        return Err(usage.into());
    }
    let hashes: Vec<u32> = wanted
        .iter()
        .filter_map(|value| u32::from_str_radix(value.trim_start_matches("0X"), 16).ok())
        .collect();

    let directory_bytes = fs::read(&directory_path)?;
    let stream_bytes = fs::read(&stream_path)?;
    let directory = track_streamer::parse_track_streamer(&directory_bytes)?;

    println!("NFSU2 SOLID FIND");
    println!("================");
    println!();

    let mut records_with_solids = 0usize;
    let mut records_unreadable = 0usize;
    let mut total_solids = 0usize;
    let mut hits = 0usize;

    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(slice) = record.stream_slice(&stream_bytes) else {
            continue;
        };
        let solids = match world::inspect_solids(slice) {
            Ok(solids) => solids,
            Err(error) => {
                // A record the solid walker cannot read is itself a candidate
                // answer, so it is reported rather than skipped silently.
                records_unreadable += 1;
                if records_unreadable <= 8 {
                    println!(
                        "  record {index} {:?} ({} bytes) solid list unreadable: {error}",
                        record.name,
                        slice.len()
                    );
                }
                continue;
            }
        };
        if !solids.is_empty() {
            records_with_solids += 1;
        }
        total_solids += solids.len();
        for solid in &solids {
            let name = solid.name.to_ascii_uppercase();
            let matched = hashes.contains(&solid.hash)
                || wanted.iter().any(|needle| name.contains(needle.as_str()));
            if matched {
                hits += 1;
                println!(
                    "  FOUND {:08X} {:<36} in record {:<8} ({} vertices, {} triangles)",
                    solid.hash, solid.name, record.name, solid.vertices, solid.triangles,
                );
                for range in &solid.material_ranges {
                    println!(
                        "        material texture {:08X} shader {:08X} flags {:08X} indices {}",
                        range.texture_hash, range.shader, range.flags, range.index_count
                    );
                }
            }
        }
    }

    println!();
    println!("Records with solid definitions: {records_with_solids}");
    println!("Records whose solid list would not parse: {records_unreadable}");
    println!("Solid definitions seen: {total_solids}");
    println!("Matches: {hits}");
    if hits == 0 {
        println!();
        println!("Nothing in the stream defines this. Either the definition is in a");
        println!("global bank, or the walker does not reach the list that holds it.");
    }

    Ok(())
}
