//! What the car's surfaces are made of, and why so little of it is textured.
//!
//! Only three of the twenty-six texture hashes the 240SX's geometry references
//! resolve in the pack the runtime loads, and a whole-install byte search puts
//! twenty-three of them nowhere but the geometry that names them. The pack is
//! called `Global\Pipeline\CarTemplateTextures_240SX.tpk` and holds seventy
//! textures the geometry never asks for.
//!
//! That is not a lookup failure. A car's paint, glass and chrome are not
//! textured in Underground 2: they are shaded. What identifies them is the
//! **shader hash** at `0x00134013`, which is shared across every car, so the
//! value that marks glass on the 240SX marks glass on all of them.
//!
//! This censuses shader hash against part group, over as many cars as are
//! given, so the classification comes from the roster rather than from one
//! car's part names.
//!
//! Usage:
//!   carmaterialprobe <CARS dir> [CAR ...]

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let root = args
        .next()
        .ok_or("Usage: carmaterialprobe <CARS dir> [CAR ...]")?;
    let rest: Vec<String> = args.collect();
    let cars: Vec<String> = if rest.is_empty() {
        let mut found = Vec::new();
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            if entry.path().join("GEOMETRY.BIN").exists() {
                found.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        found.sort();
        found
    } else {
        rest
    };

    // shader hash -> group -> (runs, triangles, how many of those runs had a
    // texture that actually resolved)
    let mut by_shader: BTreeMap<u32, BTreeMap<String, (usize, usize, usize)>> = BTreeMap::new();
    let mut shader_cars: BTreeMap<u32, std::collections::BTreeSet<String>> = BTreeMap::new();
    let mut read = 0usize;

    for car in &cars {
        let geometry_path = format!("{root}/{car}/GEOMETRY.BIN");
        let Ok(geometry) = fs::read(&geometry_path) else {
            continue;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(&geometry) else {
            println!("{car}: geometry did not parse");
            continue;
        };
        let pack = fs::read(format!("{root}/{car}/TEXTURES.BIN"))
            .ok()
            .and_then(|bytes| gizmo_nfs::Tpk::parse(&bytes).ok());
        read += 1;

        let selected = gizmo_nfs::select_stock_car(&parts);
        for part in &selected {
            let group = format!("{:?}", gizmo_nfs::group_of(&part.name));
            for material in &part.materials {
                let resolved = pack
                    .as_ref()
                    .is_some_and(|tpk| tpk.texture(material.hash).is_some());
                let entry = by_shader
                    .entry(material.shader.0)
                    .or_default()
                    .entry(group.clone())
                    .or_default();
                entry.0 += 1;
                entry.1 += material.index_count / 3;
                entry.2 += usize::from(resolved);
                shader_cars
                    .entry(material.shader.0)
                    .or_default()
                    .insert(car.clone());
            }
        }
    }

    println!("NFSU2 CAR MATERIAL PROBE");
    println!("========================");
    println!("{read} cars read of {} offered", cars.len());
    println!();
    println!("Shader hashes are shared across cars, so a shader that appears on");
    println!("many cars against one part group is that group's material type.");
    println!();
    println!("shader    cars  runs   triangles  textured  part groups");

    let mut rows: Vec<(u32, usize, usize, usize, String)> = by_shader
        .iter()
        .map(|(shader, groups)| {
            let runs: usize = groups.values().map(|v| v.0).sum();
            let tris: usize = groups.values().map(|v| v.1).sum();
            let textured: usize = groups.values().map(|v| v.2).sum();
            let mut named: Vec<(&String, &(usize, usize, usize))> = groups.iter().collect();
            named.sort_by_key(|(_, v)| std::cmp::Reverse(v.1));
            let label = named
                .iter()
                .take(4)
                .map(|(name, v)| format!("{name} {}", v.1))
                .collect::<Vec<_>>()
                .join(", ");
            (*shader, runs, tris, textured, label)
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.2));

    for (shader, runs, tris, textured, label) in &rows {
        let cars = shader_cars.get(shader).map_or(0, |set| set.len());
        println!(
            "{shader:08X}  {cars:>4}  {runs:>4}  {tris:>9}  {:>7}%  {label}",
            if *runs == 0 { 0 } else { textured * 100 / runs }
        );
    }

    println!();
    println!("A shader with 0% textured runs draws with no diffuse map at all.");
    Ok(())
}
