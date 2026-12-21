//! Which objects does the original put in each scenery group?
//!
//! `TRACKS/L4RA.BUN` carries two chunks next to each other that nothing in
//! this runtime read before v51:
//!
//! - `0x00034107`, the scenery **overrides**: 8 bytes each, `u16` section
//!   number, `u16` instance index within that section's `0x00034103`,
//!   `u16` exclude flags and a `u16` the probe prints but does not name;
//! - `0x00034108`, the scenery **groups**: an 8-byte node, a 32-byte name, a
//!   `u32` name hash, a `u32`, a `u32` count and that many `u16` override
//!   indices, padded to four bytes.
//!
//! The groups are named: `SMOKEABLE`, which is the original's list of props
//! that break when hit (the executable's `VirginSmokeable`/`Smokeable` slot
//! pools), a `BARRIERS_nnnn` and `PLAYER_BARRIERS_nnnn` per race, and
//! `FREE_ROAM`. So "is a lamp post breakable" is a lookup, not a guess.
//!
//! Usage:
//!   scenerygroups <L4RA.BUN> <STREAML4RA.BUN> [GROUP ...] [--members]
//!
//! With no group names it lists every group. With names it resolves each
//! member to its object name and counts them; `--members` prints each
//! member's section, instance and position as well. `--census NEEDLE` counts
//! every placed instance whose object name holds NEEDLE, and how many of them
//! are smokeable (`--bare` lists those with `0x0200` and no `0x10`). `--where` prints, for each group, the stream record that
//! holds each member's section and whether that record is a primary one.

#![allow(dead_code)]

#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world.rs"]
mod world;

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let members_flag = args.iter().any(|a| a == "--members");
    let where_flag = args.iter().any(|a| a == "--where");
    let census = args
        .iter()
        .position(|a| a == "--census")
        .and_then(|at| args.get(at + 1))
        .map(|needle| needle.to_ascii_uppercase());
    let positional = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && !(*i > 0 && args[i - 1] == "--census"))
        .map(|(_, a)| a.clone())
        .collect::<Vec<_>>();
    if positional.len() < 2 {
        return Err(
            "Usage: scenerygroups <L4RA.BUN> <STREAML4RA.BUN> [GROUP ...] [--members]".into(),
        );
    }
    let l4ra = fs::read(&positional[0])?;
    let parsed = scenery_groups::SceneryGroups::parse(&l4ra)?;
    let overrides = parsed
        .overrides
        .iter()
        .map(|o| (o.section, o.instance, o.exclude, o.extra))
        .collect::<Vec<_>>();
    let groups = &parsed.groups;
    println!("{} overrides, {} groups", overrides.len(), groups.len());
    let wanted = &positional[2..];
    if wanted.is_empty() && census.is_none() {
        for group in groups {
            println!(
                "  {:<28} {:08X} {:08X} {:5} members",
                group.name,
                group.hash,
                group.word,
                group.members.len()
            );
        }
        return Ok(());
    }

    // Every scenery container in the stream, by section number.
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let stream = fs::read(&positional[1])?;
    let mut sections = HashMap::<u16, world::SectionSummary>::new();
    let mut holders = HashMap::<u16, (usize, String, u32, usize)>::new();
    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(count) = world::scenery_container_count(bytes) else {
            continue;
        };
        for scenery in 0..count {
            if let Ok(section) = world::inspect_section(bytes, scenery) {
                holders.insert(
                    section.section_number as u16,
                    (index, record.name.clone(), record.section_number, scenery),
                );
                sections.insert(section.section_number as u16, section);
            }
        }
    }

    if let Some(needle) = census {
        let smokeable = groups
            .iter()
            .find(|g| g.name == "SMOKEABLE")
            .map(|g| {
                g.members
                    .iter()
                    .filter_map(|&m| overrides.get(m as usize))
                    .map(|&(section, instance, _, _)| (section, instance))
                    .collect::<std::collections::HashSet<_>>()
            })
            .unwrap_or_default();
        let mut by_name = BTreeMap::<String, (usize, usize, usize, usize)>::new();
        for (&number, section) in &sections {
            for (index, placed) in section.instances.iter().enumerate() {
                let Some(def) = section.scenery_defs.get(placed.info_index as usize) else {
                    continue;
                };
                if !def.name.to_ascii_uppercase().contains(&needle) {
                    continue;
                }
                let entry = by_name.entry(def.name.clone()).or_default();
                entry.0 += 1;
                entry.1 += usize::from(smokeable.contains(&(number, index as u16)));
                entry.2 += usize::from(!world::scenery_visible_in_free_roam(placed.flags));
                entry.3 += usize::from(placed.flags & 0x0210 == 0x0200);
                if placed.flags & 0x0210 == 0x0200 && args.iter().any(|a| a == "--bare") {
                    println!(
                        "  bare {} section {number} instance {index} flags {:04X} ({:.1}, {:.1}, {:.1})",
                        def.name, placed.flags, placed.position[0], placed.position[1], placed.position[2]
                    );
                }
            }
        }
        println!(
            "
instances named *{needle}*: placed, smokeable, hidden in free roam, 0x0200 without 0x10"
        );
        for (name, (placed, smoke, hidden, bare)) in by_name {
            println!("  {placed:6} {smoke:6} {hidden:6} {bare:6}  {name}");
        }
    }

    for name in wanted {
        let Some(group) = groups.iter().find(|g| g.name.eq_ignore_ascii_case(name)) else {
            println!("\nno group {name}");
            continue;
        };
        let mut by_name = BTreeMap::<String, (usize, BTreeMap<u16, usize>)>::new();
        let mut unresolved = 0usize;
        println!("\n{} ({} members)", group.name, group.members.len());
        for &member in &group.members {
            let Some(&(section, instance, exclude, extra)) = overrides.get(member as usize) else {
                unresolved += 1;
                continue;
            };
            let resolved = sections.get(&section).and_then(|s| {
                let placed = s.instances.get(instance as usize)?;
                let def = s.scenery_defs.get(placed.info_index as usize)?;
                Some((def.name.clone(), placed.position, placed.flags))
            });
            let Some((object, position, flags)) = resolved else {
                unresolved += 1;
                continue;
            };
            if members_flag {
                println!(
                    "  override {member:5} section {section:4} instance {instance:4} exclude {exclude:04X} {extra:3} flags {flags:04X} ({:8.1},{:8.1},{:7.1}) {object}",
                    position[0], position[1], position[2]
                );
            }
            let entry = by_name.entry(object).or_default();
            entry.0 += 1;
            *entry.1.entry(exclude).or_default() += 1;
        }
        let mut rows = by_name.into_iter().collect::<Vec<_>>();
        rows.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(&b.0)));
        for (object, (count, excludes)) in rows {
            println!(
                "  {count:5}  {object:<40} exclude {}",
                excludes
                    .iter()
                    .map(|(e, n)| format!("{e:04X}x{n}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        if unresolved > 0 {
            println!("  {unresolved} members did not resolve");
        }
        if where_flag {
            let mut held = BTreeMap::<u16, usize>::new();
            for &member in &group.members {
                if let Some(&(section, ..)) = overrides.get(member as usize) {
                    *held.entry(section).or_default() += 1;
                }
            }
            for (section, count) in held {
                match holders.get(&section) {
                    Some((index, name, number, container)) => println!(
                        "  section {section:4}: {count:3} members, in record {index} {name} (section {number}), container {container}"
                    ),
                    None => println!("  section {section:4}: {count:3} members, in no record"),
                }
            }
        }
    }
    Ok(())
}
