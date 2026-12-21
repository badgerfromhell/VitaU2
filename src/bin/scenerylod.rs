//! How much lighter is the world on its normal meshes? (N64, the scenery's
//! levels of detail.)
//!
//! Each scenery definition names three meshes (`0x34102`, 68 bytes): the
//! high slot (`+0x20`), the normal (`+0x24`) and the reflection (`+0x28`).
//! The original's main view draws the high one only at World Detail 2 or 3
//! and only where the projected size scores high (O6), the normal one
//! otherwise; this runtime draws the high one everywhere. This totals, over
//! every placed instance the player view draws (`world::original_player_view_draws`),
//! the triangles and vertices of each slot's mesh, the solids looked up
//! across every record of the stream.
//!
//! Usage: scenerylod <L4RA.BUN> <STREAML4RA.BUN>

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world.rs"]
mod world;

use std::collections::HashMap;
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        return Err("Usage: scenerylod <L4RA.BUN> <STREAML4RA.BUN>".into());
    }
    let bundle = fs::read(&args[1])?;
    let stream = fs::read(&args[2])?;
    let directory = track_streamer::parse_track_streamer(&bundle)?;
    let mut solids = HashMap::<u32, (usize, usize)>::new();
    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        if let Ok(list) = world::inspect_solids(bytes) {
            for solid in list {
                solids
                    .entry(solid.hash)
                    .or_insert((solid.triangles, solid.vertices));
            }
        }
    }
    let (mut instances, mut distinct) = (0usize, 0usize);
    let mut high = (0usize, 0usize);
    let mut normal = (0usize, 0usize);
    let mut missing = [0usize; 2];
    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(count) = world::scenery_container_count(bytes) else {
            continue;
        };
        for scenery in 0..count {
            let Ok(section) = world::inspect_section(bytes, scenery) else {
                continue;
            };
            for placed in &section.instances {
                if !world::original_player_view_draws(placed.flags) {
                    continue;
                }
                let Some(def) = section.scenery_defs.get(placed.info_index as usize) else {
                    continue;
                };
                instances += 1;
                distinct += usize::from(def.normal_hash != def.solid_hash);
                match solids.get(&def.solid_hash) {
                    Some(&(t, v)) => {
                        high.0 += t;
                        high.1 += v;
                    }
                    None => missing[0] += 1,
                }
                match solids.get(&def.normal_hash) {
                    Some(&(t, v)) => {
                        normal.0 += t;
                        normal.1 += v;
                    }
                    None => missing[1] += 1,
                }
            }
        }
    }
    println!(
        "solids {} instances drawn {instances} with a distinct normal mesh {distinct}",
        solids.len()
    );
    println!(
        "high slot   triangles {:>9} vertices {:>9} (unresolved {})",
        high.0, high.1, missing[0]
    );
    println!(
        "normal slot triangles {:>9} vertices {:>9} (unresolved {})",
        normal.0, normal.1, missing[1]
    );
    println!(
        "normal / high: triangles {:.3} vertices {:.3}",
        normal.0 as f64 / high.0.max(1) as f64,
        normal.1 as f64 / high.1.max(1) as f64
    );
    Ok(())
}
