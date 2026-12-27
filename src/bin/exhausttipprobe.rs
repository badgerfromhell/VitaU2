//! Where does each car draw its exhaust tips (item 147, run 0103 mark 21:
//! "Does the mustang have two exhaust? Is all exhaust on one side or both")?
//! The render build gathers every marker named `LEFT_EXHAUST`,
//! `RIGHT_EXHAUST`, `EXHAUST`, `EXHAUST_LEFT`, `CENTRE_EXHAUST` or
//! `EXHAUST_RIGHT` on the top level of detail of each shown slot's first
//! model into one list (`0x638190`, `0x6395A0` to `0x639833`), and the car's
//! draw puts the exhaust slot's models at every one of them (`0x620AE0`,
//! `0x6245B5`), each through the marker's frame after a quarter turn about y
//! (`0x5BADA0` with `0x4000`).
//!
//! For every car this prints, per rear bumper and per wide body (which hides
//! the bumpers, `0x61BCD0`), the exhaust markers its solid carries: name,
//! seat, whether the frame reflects, and the tip's frame when it is not the
//! plain one (`diag(1, +-1, 1)`); then any exhaust marker on another solid;
//! then the exhaust slot's tips, the car's own and the shared ones; and a
//! tally of the pipes a car draws per bumper.
//!
//! Usage: exhausttipprobe <game-root> [CAR ...]

#![allow(dead_code)]

#[path = "../car_body.rs"]
mod car_body;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../shop_prices.rs"]
mod shop_prices;

use car_body::{BodySlot, Catalogue};
use car_markers::Marker;
use car_parts_db::{OwnerTable, PartsDatabase};
use std::collections::{BTreeMap, HashSet};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: exhausttipprobe <game-root> [CAR ...]");
        std::process::exit(1);
    }
    let root = &args[1];
    let raw = std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")).expect("GLOBALB");
    let globalb = if raw.starts_with(b"JDLZ") {
        gizmo_nfs::compression::decompress(&raw).expect("JDLZ")
    } else {
        raw
    };
    let db = PartsDatabase::parse(&globalb).expect("parts database");
    let owners = OwnerTable::parse(&globalb);
    let names = car_markers::EXHAUSTS;
    println!("The six exhaust markers:");
    for name in names {
        println!("  {name:<15} {:08X}", car_markers::marker_hash(name));
    }
    let exhaust_hashes: Vec<u32> = names.iter().map(|n| car_markers::marker_hash(n)).collect();
    let name_of = |hash: u32| {
        names
            .iter()
            .zip(&exhaust_hashes)
            .find(|(_, h)| **h == hash)
            .map_or("?", |(n, _)| n)
    };
    let cars: Vec<String> = if args.len() > 2 {
        args[2..].to_vec()
    } else {
        let mut names: Vec<String> = std::fs::read_dir(format!("{root}/CARS"))
            .expect("CARS")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().join("GEOMETRY.BIN").exists())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    // Per car, how many rear bumpers draw one, two, ... pipes.
    let mut tally = BTreeMap::<String, BTreeMap<usize, usize>>::new();
    let mut odd_frames = 0;
    for car in cars {
        let dir = format!("{root}/CARS/{car}");
        let Ok(geometry) = std::fs::read(format!("{dir}/GEOMETRY.BIN")) else {
            continue;
        };
        let headers = car_markers::solid_headers(&geometry);
        let solids: HashSet<u32> = headers.iter().map(|header| header.hash).collect();
        let catalogue = Catalogue::build(&db, owners.as_ref(), &car, &solids);
        let bumpers = catalogue.options(BodySlot::RearBumper);
        if bumpers.is_empty() {
            continue;
        }
        let markers: Vec<Marker> = car_markers::parse_markers(&geometry)
            .into_iter()
            .filter(|marker| exhaust_hashes.contains(&marker.hash))
            .collect();
        let clipped = |hash: u32| {
            headers
                .iter()
                .find(|header| header.hash == hash)
                .map_or_else(|| format!("{hash:08X}"), |header| header.name.clone())
        };
        println!("\n{car}:");
        let mut accounted = HashSet::<u32>::new();
        let mut show = |label: String, hash: u32, accounted: &mut HashSet<u32>| -> usize {
            accounted.insert(hash);
            let seats: Vec<&Marker> = markers.iter().filter(|m| m.solid_hash == hash).collect();
            let mut line = format!("  {label:<34} {:<28}", clipped(hash));
            if seats.is_empty() {
                line.push_str(" no exhaust marker");
            }
            for marker in &seats {
                let at = marker.position();
                let frame = car_markers::exhaust_frame(marker);
                let plain = (0..3).all(|row| {
                    (0..3).all(|column| {
                        let want = match (row, column) {
                            (0, 0) | (2, 2) => 1.0,
                            (1, 1) => frame[1][1].signum(),
                            _ => 0.0,
                        };
                        (frame[row][column] - want).abs() < 0.01
                    })
                });
                line.push_str(&format!(
                    "  {} ({:.3}, {:.3}, {:.3}){}",
                    name_of(marker.hash),
                    at[0],
                    at[1],
                    at[2],
                    if marker.mirrored() { " mirrored" } else { "" }
                ));
                if !plain {
                    odd_frames += 1;
                    line.push_str(&format!(
                        " frame [{:.2?}, {:.2?}, {:.2?}]",
                        &frame[0][..3],
                        &frame[1][..3],
                        &frame[2][..3]
                    ));
                }
            }
            println!("{line}");
            seats.len()
        };
        for option in bumpers {
            let Some(&[top, ..]) = option.pieces.first() else {
                continue;
            };
            let count = show(
                format!("rear bumper {} (level {})", option.label, option.level),
                top,
                &mut accounted,
            );
            *tally
                .entry(car.clone())
                .or_default()
                .entry(count)
                .or_default() += 1;
            // A second model row of a rear bumper, which the gathering skips.
            for piece in option.pieces.iter().skip(1) {
                if markers.iter().any(|m| m.solid_hash == piece[0]) {
                    println!("    its second model carries exhaust markers too");
                }
            }
        }
        for option in catalogue.options(BodySlot::Widebody) {
            if option.level == 0 {
                continue;
            }
            let Some(&[top, ..]) = option.pieces.first() else {
                continue;
            };
            show(format!("wide body {}", option.label), top, &mut accounted);
        }
        // Exhaust markers anywhere else, top level of detail or not.
        let mut others = BTreeMap::<String, usize>::new();
        for marker in &markers {
            if !accounted.contains(&marker.solid_hash) {
                *others
                    .entry(format!(
                        "{} {}",
                        clipped(marker.solid_hash),
                        name_of(marker.hash)
                    ))
                    .or_default() += 1;
            }
        }
        if !others.is_empty() {
            println!("  elsewhere (lower levels of detail and other solids):");
            for (what, count) in others {
                println!("    {what} x{count}");
            }
        }
        // The tips: the exhaust slot's options, the car's own stock first.
        let tips = catalogue.options(BodySlot::ExhaustTip);
        let tip_names: Vec<String> = tips
            .iter()
            .map(|option| {
                format!(
                    "{}{} ({} model row{})",
                    option.label,
                    option
                        .folder
                        .as_deref()
                        .map_or(String::new(), |folder| format!(" in {folder}")),
                    option.pieces.len(),
                    if option.pieces.len() == 1 { "" } else { "s" }
                )
            })
            .collect();
        println!("  tips: {}", tip_names.join(", "));
    }
    println!("\nPipes a rear bumper draws, per car (pipes: bumpers):");
    for (car, counts) in &tally {
        let counts: Vec<String> = counts
            .iter()
            .map(|(pipes, bumpers)| format!("{pipes}: {bumpers}"))
            .collect();
        println!("  {car:<12} {}", counts.join(", "));
    }
    println!("Exhaust frames other than the plain one: {odd_frames}");
}
