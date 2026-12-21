//! Which pack holds each texture a car's stock parts ask for?
//!
//! The runtime decodes a car's textures out of that car's own
//! `CARS/<CAR>/TEXTURES.BIN` and nothing else, and `playercarprobe` reports
//! most of the 240SX's hashes as "NOT IN THIS PACK". Some of those are
//! shaded materials that were never meant to resolve - paint, chrome, glass
//! draw with no diffuse map. Others may be ordinary textures that live in the
//! global car pack, `CARS/TEXTURES.BIN` (`Global\CarTextures.tpk`), which the
//! runtime never opens. This says which is which, part by part.
//!
//! Usage:
//!   cartexowner <CARS dir> <GlobalB.lzc> [CAR ...]

#![allow(dead_code)]
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_suspension.rs"]
mod car_suspension;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;

/// Every texture in a pack by hash, with its name and size. The directory
/// carries neither, so each entry is decoded to read them.
fn directory(path: &str) -> BTreeMap<u32, (String, u32, u32)> {
    let Ok(bytes) = fs::read(path) else {
        return BTreeMap::new();
    };
    let Ok(entries) = gizmo_nfs::Tpk::directory(&bytes) else {
        return BTreeMap::new();
    };
    entries
        .iter()
        .map(|entry| {
            let described = gizmo_nfs::Tpk::decode_one(&bytes, entry)
                .map(|texture| (texture.name, texture.width, texture.height))
                .unwrap_or_else(|_| ("(undecodable)".to_string(), 0, 0));
            (entry.hash.0, described)
        })
        .collect()
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 {
        eprintln!("Usage: cartexowner <CARS dir> <GlobalB.lzc> [CAR ...]");
        std::process::exit(2);
    }
    let cars_dir = &args[0];
    let globalb_raw = fs::read(&args[1]).expect("GlobalB");
    let globalb = gizmo_nfs::compression::decompress(&globalb_raw).expect("decompress GlobalB");
    let cars = if args.len() > 2 {
        args[2..].to_vec()
    } else {
        vec!["240SX".to_string()]
    };
    let global = directory(&format!("{cars_dir}/TEXTURES.BIN"));
    println!("global car pack: {} textures", global.len());

    for car in cars {
        let own = directory(&format!("{cars_dir}/{car}/TEXTURES.BIN"));
        let geometry = fs::read(format!("{cars_dir}/{car}/GEOMETRY.BIN")).expect("geometry");
        let parts = gizmo_nfs::parse_geometry(&geometry).expect("parse geometry");
        let selected = gizmo_nfs::select_stock_car(&parts);
        let _ = &globalb;
        println!(
            "\n{car}: own pack {} textures, {} stock parts",
            own.len(),
            selected.len()
        );
        let mut unresolved = BTreeSet::new();
        for part in &selected {
            println!("  {:40} tris {:4}", part.name, part.indices.len() / 3);
            for material in &part.materials {
                let hash = material.hash.0;
                let place = if let Some((name, w, h)) = own.get(&hash) {
                    format!("own    {name} {w}x{h}")
                } else if let Some((name, w, h)) = global.get(&hash) {
                    format!("GLOBAL {name} {w}x{h}")
                } else {
                    unresolved.insert(hash);
                    "nowhere".to_string()
                };
                // Where the run sits on the car, so an unexplained surface can
                // be placed: height above the car's floor, and how much of it
                // faces up.
                let run = &part.indices
                    [material.index_offset..material.index_offset + material.index_count];
                let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
                let mut flat = 0usize;
                for triangle in run.chunks_exact(3) {
                    let p = [0, 1, 2].map(|k| part.positions[triangle[k] as usize]);
                    for point in &p {
                        low = low.min(point[2]);
                        high = high.max(point[2]);
                    }
                    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
                    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
                    let n = [
                        u[1] * v[2] - u[2] * v[1],
                        u[2] * v[0] - u[0] * v[2],
                        u[0] * v[1] - u[1] * v[0],
                    ];
                    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if length > 0.0 && (n[2] / length).abs() > 0.9 {
                        flat += 1;
                    }
                }
                println!(
                    "      texture {hash:08X} shader {:08X} tris {:4} z {low:5.2}..{high:5.2} flat {flat:3} -> {place}",
                    material.shader.0,
                    material.index_count / 3
                );
            }
        }
        println!("  unresolved anywhere: {:X?}", unresolved);
    }
}
