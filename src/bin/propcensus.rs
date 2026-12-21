//! Which props break, and what are they made of?
//!
//! Reads the original's prop models (`L4RA.BUN` `0x34026`) and every spawner
//! pack (`STREAML4RA.BUN` `0x34027`) the way `smokeables` does, resolves each
//! spawner through the scenery overrides, and checks the result against the
//! `SMOKEABLE` group: every spawner should resolve, every resolved instance
//! should be in the group, and the group's other members are the ones that
//! never break and should stand.
//!
//! Then which streaming records own the packs, the densest first, with where
//! their props stand: somewhere to drive to find one. Name a record and every
//! prop in its pack is listed with where it stands and which way it faces;
//! name a point `x,y` and the props nearest it are, with their records.
//!
//! Usage:
//!   propcensus <L4RA.BUN> <STREAML4RA.BUN> [record-name | x,y]

#![allow(dead_code)]

#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../track_streamer.rs"]
mod track_streamer;

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if !(2..=3).contains(&args.len()) {
        return Err("Usage: propcensus <L4RA.BUN> <STREAML4RA.BUN> [record-name | x,y]".into());
    }
    let l4ra = fs::read(&args[0])?;
    let stream = fs::read(&args[1])?;
    let models = smokeables::parse_models(&l4ra)?;
    let groups = scenery_groups::SceneryGroups::parse(&l4ra)?;
    let spawners = smokeables::parse_spawners(&stream);
    let sections = spawners
        .iter()
        .map(|(section, _)| *section)
        .collect::<HashSet<_>>();
    println!(
        "{} prop models, {} spawners in {} section packs",
        models.len(),
        spawners.len(),
        sections.len()
    );

    let by_key = models
        .iter()
        .map(|model| (model.key, model))
        .collect::<BTreeMap<_, _>>();
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut unknown = 0usize;
    for (_, spawner) in &spawners {
        match by_key.get(&spawner.model_key) {
            Some(model) => *counts.entry(model.name.as_str()).or_default() += 1,
            None => unknown += 1,
        }
    }
    let mut ranked = counts.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    for (name, count) in ranked {
        let model = models.iter().find(|model| model.name == name).unwrap();
        println!(
            "  {count:4} {name:26} mass {:6.3} t  anchor {:4.2}  lifetime {:4.1} s  e {:4.2}  mu {:4.2}  \
             I ({:.4}, {:.4}, {:.4})  com ({:.2}, {:.2}, {:.2})",
            model.mass,
            model.anchor,
            model.lifetime,
            model.restitution,
            model.friction,
            model.inertia[0],
            model.inertia[1],
            model.inertia[2],
            model.centre_of_mass[0],
            model.centre_of_mass[1],
            model.centre_of_mass[2]
        );
    }
    println!("spawners naming no model: {unknown}");

    let resolved = smokeables::Breakables::resolve(spawners.clone(), &groups);
    let smokeable = groups.instances(scenery_groups::SMOKEABLE);
    let in_group = spawners
        .iter()
        .filter_map(|(_, spawner)| groups.overrides.get(spawner.override_index as usize))
        .filter(|entry| smokeable.contains(&(entry.section, entry.instance)))
        .count();
    println!(
        "resolved to an instance: {} of {}; of those in SMOKEABLE: {}; SMOKEABLE members: {}, \
         without a spawner: {}",
        resolved.len(),
        spawners.len(),
        in_group,
        smokeable.len(),
        smokeable.len().saturating_sub(in_group)
    );

    // Per record: a pack lives in its own record's bytes.
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let mut owners = Vec::new();
    for record in directory.payload_records() {
        let spawners = smokeables::parse_spawners(record.stream_slice(&stream)?);
        if !spawners.is_empty() {
            owners.push((record.index, record.name.clone(), spawners));
        }
    }
    owners.sort_by(|a, b| b.2.len().cmp(&a.2.len()).then(a.0.cmp(&b.0)));
    println!(
        "records owning props: {} (props {})",
        owners.len(),
        owners.iter().map(|owner| owner.2.len()).sum::<usize>()
    );
    for (index, name, spawners) in owners.iter().take(12) {
        let mut mix = BTreeMap::<&str, usize>::new();
        for (_, spawner) in spawners {
            let name = by_key
                .get(&spawner.model_key)
                .map_or("?", |model| model.name.as_str());
            *mix.entry(name).or_default() += 1;
        }
        let first = spawners[0].1.matrix[3];
        println!(
            "  record {index:3} {name:5} {:3} props, first at ({:.1}, {:.1}, {:.1}): {}",
            spawners.len(),
            first[0],
            first[1],
            first[2],
            mix.iter()
                .map(|(name, count)| format!("{name} {count}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    // A point instead of a record: the nearest props, with their records.
    let point = args.get(2).and_then(|text| {
        let (x, y) = text.split_once(',')?;
        Some([x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?])
    });
    if let Some([x, y]) = point {
        let mut near = owners
            .iter()
            .flat_map(|(index, name, spawners)| {
                spawners
                    .iter()
                    .map(move |(_, spawner)| (index, name, spawner))
            })
            .map(|(index, name, spawner)| {
                let at = spawner.matrix[3];
                ((at[0] - x).hypot(at[1] - y), index, name, spawner)
            })
            .collect::<Vec<_>>();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (distance, index, name, spawner) in near.iter().take(12) {
            let at = spawner.matrix[3];
            println!(
                "  {distance:6.1} m  record {index} {name}  {} at ({:.1}, {:.1}, {:.2})",
                by_key
                    .get(&spawner.model_key)
                    .map_or("?", |model| model.name.as_str()),
                at[0],
                at[1],
                at[2]
            );
        }
        return Ok(());
    }
    if let Some(wanted) = args.get(2) {
        let (index, _, spawners) = owners
            .iter()
            .find(|(_, name, _)| name.eq_ignore_ascii_case(wanted))
            .ok_or_else(|| format!("record {wanted} owns no props"))?;
        println!("record {index} {wanted}:");
        for (_, spawner) in spawners {
            let name = by_key
                .get(&spawner.model_key)
                .map_or("?", |model| model.name.as_str());
            let at = spawner.matrix[3];
            let facing = spawner.matrix[0][1].atan2(spawner.matrix[0][0]);
            println!(
                "  {name:26} at ({:.1}, {:.1}, {:.2}) facing {:.2} rad, box z {:.2}..{:.2}",
                at[0], at[1], at[2], facing, spawner.aabb_min[2], spawner.aabb_max[2]
            );
        }
    }
    Ok(())
}
