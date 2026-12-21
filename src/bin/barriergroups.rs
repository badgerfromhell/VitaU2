//! Which collision polygons the original makes solid, by barrier group.
//!
//! A `0x34134` polygon's first byte is its barrier group, an index into the
//! region bundle's `0x3412F` table (32-byte records, the name hash at +0).
//! The collision query (`0x5E0D30`) and the surface query (`0x5E72E0`) take a
//! polygon only when that byte is 0 or its group's runtime byte +8 is set;
//! the streamer starts every group but 0 off (`0x5D8350`) and race setup
//! (`0x578060`) turns on `BARRIERS_<track>` and `PLAYER_BARRIERS_<track>`,
//! free roam `BARRIERS_CAREER<stage>` (`tools/research-races/RACES.md` R1,
//! R2). This counts every section's polygons by group, beside the flags the
//! runtime's free-roam rule reads (`0x0200` dropped, `0x0400` fences).
//!
//! It also counts the placed instances the runtime's player view draws that
//! carry a direction bit: `0x4888A0` adds `0x08` to every view's cull mask
//! when the race runs forward (`0x89E7A4` 0) and `0x04` when backward, so an
//! instance flagged `0x08` shows only backward and one flagged `0x04` only
//! forward. Beside them, the members a switch shows (`0x10`) that carry one,
//! which the cook tags by direction (`race_barriers`, item 184), and every
//! instance flagged `0x0200`, which a backward race mirrors (`0x5DB4B0`).
//!
//! Usage: barriergroups <L4R?.BUN> <STREAML4R?.BUN>

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../world.rs"]
mod world;
#[path = "../world_collision.rs"]
mod world_collision;

use std::collections::BTreeMap;
use std::env;
use std::fs;

const BARRIER_GROUPS: u32 = 0x0003_412F;
const GROUP_SIZE: usize = 0x20;

fn bstring_hash(name: &str) -> u32 {
    name.bytes().fold(0xFFFF_FFFF, |hash: u32, byte| {
        hash.wrapping_mul(33).wrapping_add(byte as u32)
    })
}

fn top_chunk(data: &[u8], id: u32) -> Option<&[u8]> {
    let mut at = 0usize;
    while at + 8 <= data.len() {
        let chunk = u32::from_le_bytes(data[at..at + 4].try_into().ok()?);
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().ok()?) as usize;
        let end = at + 8 + size;
        if end > data.len() {
            return None;
        }
        if chunk == id {
            return Some(&data[at + 8..end]);
        }
        at = end;
    }
    None
}

/// Every name the groups are known to take.
fn known_names() -> BTreeMap<u32, String> {
    let mut names = BTreeMap::new();
    let mut add = |name: String| {
        names.insert(bstring_hash(&name), name);
    };
    for track in 4000..5000 {
        add(format!("BARRIERS_{track}"));
        add(format!("PLAYER_BARRIERS_{track}"));
    }
    for stage in 0..10 {
        add(format!("BARRIERS_CAREER{stage}"));
    }
    for name in ["FREE_ROAM", "FREE_ROAM_STAGE0", "FREE_ROAM_STAGE0A"] {
        add(name.to_string());
    }
    names
}

#[derive(Default)]
struct Tally {
    polygons: usize,
    flag_0200: usize,
    fence_0400: usize,
    skirt_0800: usize,
    sections: usize,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let region_path = args
        .next()
        .ok_or("Usage: barriergroups <L4R?.BUN> <STREAML4R?.BUN>")?;
    let stream_path = args.next().ok_or("missing STREAML4R?.BUN")?;
    let region = fs::read(&region_path)?;
    let stream = fs::read(&stream_path)?;

    let names = known_names();
    let table = top_chunk(&region, BARRIER_GROUPS).ok_or("no 0x3412F chunk")?;
    let hashes: Vec<u32> = table
        .chunks_exact(GROUP_SIZE)
        .map(|record| u32::from_le_bytes(record[0..4].try_into().unwrap()))
        .collect();
    println!(
        "0x3412F: {} bytes, {} groups ({} named)",
        table.len(),
        hashes.len(),
        hashes
            .iter()
            .filter(|hash| names.contains_key(hash))
            .count()
    );

    let directory = track_streamer::parse_track_streamer(&region)?;
    let mut tallies = BTreeMap::<u8, Tally>::new();
    // Group 0's 0x0200 polygons that are not fences, by flags: the class
    // the original always takes and the runtime's free-roam rule drops.
    let mut ungrouped_walls = BTreeMap::<u16, (usize, usize)>::new();
    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(collision) = world_collision::parse_world_collision(bytes) else {
            continue;
        };
        let mut seen = std::collections::BTreeSet::new();
        for polygon in &collision.polygons {
            let group = (polygon.surface & 0xFF) as u8;
            let tally = tallies.entry(group).or_default();
            tally.polygons += 1;
            tally.flag_0200 += usize::from(polygon.flags & 0x0200 != 0);
            tally.fence_0400 += usize::from(polygon.flags & 0x0400 != 0);
            tally.skirt_0800 += usize::from(polygon.flags & 0x0800 != 0);
            if group == 0 && polygon.flags & 0x0200 != 0 && polygon.flags & 0x0400 == 0 {
                let (low, high) = polygon
                    .vertices
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(low, high), vertex| {
                        (low.min(vertex[2]), high.max(vertex[2]))
                    });
                let entry = ungrouped_walls.entry(polygon.flags).or_default();
                entry.0 += 1;
                entry.1 += usize::from(high - low > 100.0);
            }
            if seen.insert(group) {
                tally.sections += 1;
            }
        }
    }

    println!("group  name                      polygons  0x0200  0x0400  0x0800  sections");
    for (group, tally) in &tallies {
        let name = match hashes.get(*group as usize) {
            Some(0) => "(none)".to_string(),
            Some(hash) => names
                .get(hash)
                .cloned()
                .unwrap_or_else(|| format!("0x{hash:08X}")),
            None => "(outside the table)".to_string(),
        };
        println!(
            "{group:5}  {name:24}  {:8}  {:6}  {:6}  {:6}  {:8}",
            tally.polygons, tally.flag_0200, tally.fence_0400, tally.skirt_0800, tally.sections
        );
    }
    let grouped = tallies
        .iter()
        .filter(|(group, _)| **group != 0)
        .fold((0, 0), |(all, flagged), (_, tally)| {
            (all + tally.polygons, flagged + tally.flag_0200)
        });
    let ungrouped = tallies
        .get(&0)
        .map_or((0, 0), |tally| (tally.polygons, tally.flag_0200));
    println!(
        "grouped: {} polygons, {} with 0x0200; group 0: {} polygons, {} with 0x0200",
        grouped.0, grouped.1, ungrouped.0, ungrouped.1
    );
    // The instances the runtime's player view draws, by direction bit.
    let mut directional = BTreeMap::<(u16, String), usize>::new();
    let mut switched = BTreeMap::<(u16, String), usize>::new();
    let mut mirrored = BTreeMap::<String, usize>::new();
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
                if placed.flags & 0x0200 != 0 {
                    let name = section
                        .scenery_defs
                        .get(placed.info_index as usize)
                        .map_or_else(|| "?".to_string(), |def| def.name.clone());
                    *mirrored.entry(name).or_default() += 1;
                }
                if placed.flags & 0x000C == 0 {
                    continue;
                }
                let tally = if world::original_player_view_draws(placed.flags) {
                    &mut directional
                } else if placed.flags & 0x0012 == 0x0010 {
                    &mut switched
                } else {
                    continue;
                };
                let name = section
                    .scenery_defs
                    .get(placed.info_index as usize)
                    .map_or_else(|| "?".to_string(), |def| def.name.clone());
                *tally.entry((placed.flags & 0x000C, name)).or_default() += 1;
            }
        }
    }
    println!("drawn instances with a direction bit (0x04 forward only, 0x08 backward only):");
    for ((bits, name), count) in &directional {
        println!("  0x{bits:02X}  {count:5}  {name}");
    }
    println!("switched-on instances (0x10) with a direction bit:");
    for ((bits, name), count) in &switched {
        println!("  0x{bits:02X}  {count:5}  {name}");
    }
    println!("instances flagged 0x0200, mirrored on a backward race:");
    for (name, count) in &mirrored {
        println!("  {count:5}  {name}");
    }
    println!("group 0, 0x0200 and not 0x0400, by flags: polygons, spanning over 100 m");
    for (flags, (count, tall)) in &ungrouped_walls {
        println!("  0x{flags:04X}  {count:6}  {tall:6}");
    }
    Ok(())
}
