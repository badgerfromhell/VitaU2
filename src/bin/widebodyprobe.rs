//! What does a wide body cover (item 146)? The original hides the car's
//! front bumper, rear bumper, body, skirts, fenders and quarters while a
//! wide body is fitted (`0x61BCD0`: the visibility bytes `+0x838` of car
//! slots 1, 2, 5, 11, 23 and 24 cleared, slot 6's set), whatever those slots
//! hold. For each car with wide bodies this prints the extents of its stock
//! body, bumpers and skirts and of each kit's body solid, whether the kit's
//! body reaches as far fore and aft as the bumpers, and the exhaust and neon
//! markers the kit's body carries (item 147: the pipes and the underglow
//! move to it).
//!
//! Usage: widebodyprobe <CARS-dir> [CAR ...]

#![allow(dead_code)]

#[path = "../car_markers.rs"]
mod car_markers;

use std::collections::BTreeMap;

const EXHAUST: [&str; 2] = ["LEFT_EXHAUST", "RIGHT_EXHAUST"];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: widebodyprobe <CARS-dir> [CAR ...]");
        std::process::exit(1);
    }
    let dir = &args[1];
    let cars: Vec<String> = if args.len() > 2 {
        args[2..].to_vec()
    } else {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("CARS")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().join("GEOMETRY.BIN").exists())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    for car in cars {
        let Ok(bytes) = std::fs::read(format!("{dir}/{car}/GEOMETRY.BIN")) else {
            continue;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(&bytes) else {
            continue;
        };
        let has_kit = parts.iter().any(|part| part.name.contains("_KITW"));
        if !has_kit {
            continue;
        }
        // The top level of detail's extents, by clipped name.
        let mut extents = BTreeMap::<String, ([f32; 3], [f32; 3])>::new();
        for part in &parts {
            if !part.name.ends_with("_A") && !part.name.ends_with('_') {
                continue;
            }
            let entry = extents
                .entry(part.name.clone())
                .or_insert((part.bbox_min, part.bbox_max));
            for axis in 0..3 {
                entry.0[axis] = entry.0[axis].min(part.bbox_min[axis]);
                entry.1[axis] = entry.1[axis].max(part.bbox_max[axis]);
            }
        }
        let find = |token: &str| {
            extents
                .iter()
                .find(|(name, _)| name.contains(token))
                .map(|(name, extent)| (name.clone(), *extent))
        };
        println!("{car}:");
        let mut fore = f32::MIN;
        let mut aft = f32::MAX;
        for token in [
            "_KIT00_BODY",
            "_KIT00_FRONT_BUMPER",
            "_KIT00_REAR_BUMPER",
            "_KIT00_SKIRT",
        ] {
            if let Some((name, (min, max))) = find(token) {
                println!(
                    "  {name:<30} x {:7.3} .. {:7.3}  y {:7.3} .. {:7.3}",
                    min[0], max[0], min[1], max[1]
                );
                if token.contains("BUMPER") {
                    fore = fore.max(max[0]);
                    aft = aft.min(min[0]);
                }
            }
        }
        let markers = car_markers::parse_markers(&bytes);
        for kit in 1..=4 {
            let token = format!("_KITW0{kit}_BODY");
            let Some((name, (min, max))) = find(&token) else {
                continue;
            };
            let covers = max[0] >= fore - 0.05 && min[0] <= aft + 0.05;
            let on_kit = |marker: &str| {
                markers
                    .iter()
                    .filter(|m| {
                        m.hash == car_markers::marker_hash(marker)
                            && m.solid.contains(&format!("KITW0{kit}_BODY"))
                    })
                    .map(|m| m.position())
                    .collect::<Vec<_>>()
            };
            let exhausts: Vec<_> = EXHAUST.iter().flat_map(|name| on_kit(name)).collect();
            let neon = ["FRONT", "SIDE", "REAR"]
                .iter()
                .map(|place| on_kit(&format!("{place}_NEON_0_START")).len())
                .sum::<usize>();
            println!(
                "  {name:<30} x {:7.3} .. {:7.3}  y {:7.3} .. {:7.3}  covers the bumpers: {covers}  exhausts {:.3?}  neon starts {neon}",
                min[0], max[0], min[1], max[1], exhausts
            );
        }
    }
}
