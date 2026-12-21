//! Which world solids the original draws with `IDI_WORLDREFLECT_FX`, by the
//! flag its own loader reads (item 57, item 65): `0x5C58A0` chooses a mesh's
//! effect from its header's flag word (`0x00134900` word 3), bit `0x40` the
//! reflective one, and the shops' floors have it. The runtime's roads were
//! taken for reflective by their textures' pack bytes (blend 0, alpha test
//! 2, `world_texture_decode::is_reflective`), "inferred: the solids' effect
//! is not traced". This walks every solid of every Bayview record and says
//! how the two readings agree.
//!
//! Usage: meshflagprobe <L4RA.BUN> <STREAML4RA.BUN> [max-records]

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::BTreeMap;

use gizmo_nfs::geometry::format::{MESH_HEADER, SOLID, SOLID_HEADER};

/// A solid's name and mesh header flags, in file order.
fn solid_flags(bytes: &[u8]) -> Vec<(String, u32)> {
    let Ok(roots) = gizmo_nfs::chunk::ChunkNode::parse(bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for top in &roots {
        for solid in top.find_all(SOLID) {
            let (Some(header), Some(mesh)) = (solid.find(SOLID_HEADER), solid.find(MESH_HEADER))
            else {
                continue;
            };
            let name = gizmo_nfs::geometry::part_name(header.data(bytes));
            let mesh = gizmo_nfs::geometry::skip_leading_filler(mesh.data(bytes));
            if let Ok(flags) = gizmo_nfs::geometry::mesh_field(mesh, 3) {
                out.push((name, flags));
            }
        }
    }
    out
}

#[derive(Default)]
struct Tally {
    solids: usize,
    flagged: usize,
    /// (flag 0x40, a material the pack bytes call reflective) -> solids.
    cross: [[usize; 2]; 2],
    /// Solids whose texture the record's own pack did not resolve.
    unresolved: usize,
    flagged_names: BTreeMap<String, usize>,
    disagree_flagged_only: BTreeMap<String, usize>,
    disagree_pack_only: BTreeMap<String, usize>,
    flag_values: BTreeMap<u32, usize>,
}

fn stem(name: &str) -> String {
    name.chars().take(14).collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "Usage: meshflagprobe <L4RA.BUN> <STREAML4RA.BUN> [max-records]";
    let l4ra = args.next().ok_or(usage)?;
    let stream = args.next().ok_or(usage)?;
    let limit: usize = args
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);
    let directory = track_streamer::parse_track_streamer(&std::fs::read(&l4ra)?)?;
    let stream_bytes = std::fs::read(&stream)?;
    let mut tally = Tally::default();
    for index in 0..directory.records.len().min(limit) {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(payload) = record.stream_slice(&stream_bytes) else {
            continue;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(payload) else {
            continue;
        };
        let flags = solid_flags(payload);
        let tpk = world_tpk::parse_world_tpk(payload).ok();
        // Parts skip a meshless solid and the flags list only solids with a
        // mesh header: pair by name where the counts differ.
        let flag_of = |position: usize, name: &str| -> Option<u32> {
            if flags.len() == parts.len() {
                return flags.get(position).map(|(_, flags)| *flags);
            }
            flags
                .iter()
                .find(|(found, _)| found == name)
                .map(|(_, flags)| *flags)
        };
        for (position, part) in parts.iter().enumerate() {
            let Some(flag) = flag_of(position, &part.name) else {
                continue;
            };
            tally.solids += 1;
            *tally.flag_values.entry(flag).or_default() += 1;
            let reflective_flag = flag & 0x40 != 0;
            if reflective_flag {
                tally.flagged += 1;
                *tally.flagged_names.entry(stem(&part.name)).or_default() += 1;
            }
            let mut resolved = false;
            let mut pack_reflective = false;
            for material in &part.materials {
                if let Some(entry) = tpk.as_ref().and_then(|tpk| tpk.entry(material.hash.0)) {
                    resolved = true;
                    pack_reflective |=
                        world_texture_decode::is_reflective(entry.blend, entry.alpha_test);
                }
            }
            if !resolved {
                tally.unresolved += 1;
                continue;
            }
            tally.cross[usize::from(reflective_flag)][usize::from(pack_reflective)] += 1;
            if reflective_flag && !pack_reflective {
                *tally
                    .disagree_flagged_only
                    .entry(stem(&part.name))
                    .or_default() += 1;
            }
            if !reflective_flag && pack_reflective {
                *tally
                    .disagree_pack_only
                    .entry(stem(&part.name))
                    .or_default() += 1;
            }
        }
    }
    println!("solids {} (flag 0x40: {})", tally.solids, tally.flagged);
    println!("mesh flag words: {:#X?}", tally.flag_values);
    println!(
        "against the pack bytes (blend 0, test 2), {} solids unresolved:",
        tally.unresolved
    );
    println!("                      pack not reflective   pack reflective");
    println!(
        "  flag 0x40 clear     {:>10}            {:>10}",
        tally.cross[0][0], tally.cross[0][1]
    );
    println!(
        "  flag 0x40 set       {:>10}            {:>10}",
        tally.cross[1][0], tally.cross[1][1]
    );
    let top = |map: &BTreeMap<String, usize>, label: &str| {
        let mut rows: Vec<_> = map.iter().collect();
        rows.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
        println!("{label}:");
        for (name, count) in rows.into_iter().take(20) {
            println!("  {count:>6}  {name}");
        }
    };
    top(
        &tally.flagged_names,
        "solids with the flag, by name's first 14",
    );
    top(
        &tally.disagree_flagged_only,
        "flag set, pack bytes not reflective",
    );
    top(
        &tally.disagree_pack_only,
        "pack bytes reflective, flag clear",
    );
    Ok(())
}
