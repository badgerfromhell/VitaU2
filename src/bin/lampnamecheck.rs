//! Does every lamp part in the game resolve to a texture that is really in
//! its own car's pack?
//!
//! The lamp clusters bind by the hash of a name built from the part name, and
//! part names are truncated to 27 characters on disk, so the side and the LOD
//! letter arrive cut anywhere: `_L`, `_LE`, `_LEF`, `_LEFT`, `_LEFT_`. A rule
//! that strips suffixes quietly produces a name nothing answers to, and the
//! part draws untextured - which is what the 240SX's left headlight did in
//! v46 while its right headlight, one character shorter, worked.
//!
//! Two questions, and the answers are what `car_materials::lamp_texture_name`
//! is built on:
//!
//! - cutting the name at the lamp word resolves **every** lamp part;
//! - of the parts that name a side, **not one** resolves with the side kept,
//!   so no car ships a per-side lamp texture and cutting loses nothing.
//!
//! Usage:
//!   lampnamecheck <CARS dir>

#![allow(dead_code)]

#[path = "../car_materials.rs"]
mod car_materials;

use std::collections::BTreeSet;
use std::env;
use std::fs;

use car_materials::SurfaceClass;

/// What the part name says after the lamp word, with the LOD letter and any
/// trailing underscore taken off. Only used to build the losing candidate.
fn sided(name: &str) -> Option<String> {
    let upper = name.to_ascii_uppercase();
    let token = ["HEADLIGHT", "BRAKELIGHT"]
        .into_iter()
        .find(|token| upper.contains(token))?;
    let mut tail = &upper[upper.rfind(token)? + token.len()..];
    for lod in ["_A", "_B", "_C"] {
        if let Some(trimmed) = tail.strip_suffix(lod) {
            tail = trimmed;
            break;
        }
    }
    Some(format!(
        "{}{}",
        &upper[..upper.rfind(token)? + token.len()],
        tail.trim_end_matches('_')
    ))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cars = env::args()
        .nth(1)
        .ok_or("Usage: lampnamecheck <CARS dir>")?;
    let mut folders = fs::read_dir(&cars)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    folders.sort();

    let (mut parts_seen, mut cut_resolved) = (0usize, 0usize);
    let (mut sided_seen, mut sided_resolved) = (0usize, 0usize);
    let mut unparsed = Vec::new();
    let mut tails = BTreeSet::new();
    let mut lengths = BTreeSet::new();
    let mut unresolved = Vec::new();
    let mut cars_seen = 0usize;

    for folder in &folders {
        let (Ok(geometry), Ok(pack)) = (
            fs::read(folder.join("GEOMETRY.BIN")),
            fs::read(folder.join("TEXTURES.BIN")),
        ) else {
            continue;
        };
        let (Ok(parts), Ok(directory)) = (
            gizmo_nfs::parse_geometry(&geometry),
            gizmo_nfs::Tpk::directory(&pack),
        ) else {
            unparsed.push(
                folder
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
            );
            continue;
        };
        cars_seen += 1;
        let present = directory
            .iter()
            .map(|entry| entry.hash.0)
            .collect::<BTreeSet<_>>();
        let car = folder.file_name().unwrap_or_default().to_string_lossy();

        let holds = |base: &str| {
            [
                car_materials::bstring_hash(&format!("{base}_OFF")),
                car_materials::bstring_hash(&format!("{base}_GLASS_OFF")),
            ]
            .iter()
            .any(|hash| present.contains(hash))
        };

        for part in &parts {
            let upper = part.name.to_ascii_uppercase();
            if !upper.contains("HEADLIGHT") && !upper.contains("BRAKELIGHT") {
                continue;
            }
            parts_seen += 1;
            lengths.insert(part.name.len());
            let token = if upper.contains("HEADLIGHT") {
                "HEADLIGHT"
            } else {
                "BRAKELIGHT"
            };
            tails.insert(upper[upper.rfind(token).unwrap_or(0) + token.len()..].to_string());

            // What the runtime asks for, minus the `_OFF` the helper appends.
            let asked_base =
                car_materials::lamp_texture_name(&part.name, SurfaceClass::LampReflector)
                    .map(|name| name.trim_end_matches("_OFF").to_string());
            match asked_base.as_deref() {
                Some(base) if holds(base) => cut_resolved += 1,
                _ => unresolved.push(format!("{car}/{}", part.name)),
            }
            // The negative control, over the parts that name a side at all:
            // a part with only a LOD letter would build the same name either
            // way and would not be telling us anything.
            if let Some(base) = sided(&part.name) {
                if !asked_base.as_deref().is_some_and(|cut| cut == base) {
                    sided_seen += 1;
                    if holds(&base) {
                        sided_resolved += 1;
                    }
                }
            }
        }
    }

    println!(
        "{parts_seen} lamp parts over {cars_seen} folders that parsed, {} that did not",
        unparsed.len()
    );
    println!("  the cut name resolves   {cut_resolved}");
    println!("  of {sided_seen} that name a side, a sided name resolves {sided_resolved}");
    println!("  nothing resolves        {}", unresolved.len());
    for miss in unresolved.iter().take(25) {
        println!("    {miss}");
    }
    println!("\npart-name lengths seen: {lengths:?}");
    println!("what follows the lamp word: {tails:?}");
    println!("folders whose geometry or pack did not parse: {unparsed:?}");
    Ok(())
}
