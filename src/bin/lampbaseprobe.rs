//! Which texture does a fitted lamp's placeholder take (item 134, run 0103
//! mark 17: "None of the taillights show correctly; bar the stock one")?
//! The original's replacement table fills `HEADLIGHT_LEFT` ... and
//! `BRAKELIGHT_LEFT` ... with the fitted lamp part's `TEXTURE_NAME`
//! (`0x10C98090`, slot 14's for the headlights and slot 15's for the brake
//! lights, `0x4951F0`) continued with `_OFF` or `_GLASS_OFF` (`0x631E20`,
//! `0x638190`, `0x60C940`). The port built that base from the solid's name
//! cut at the lamp word, and a solid's name is clipped to 27 characters:
//! `MUSTANGGT_STYLE01_BRAKELIGH` has no lamp word left.
//!
//! For every car and each of its head and tail lamp parts this prints the
//! attribute, the base the clipped name gives, and whether each of their
//! `_OFF` and `_GLASS_OFF` is in the car's own `TEXTURES.BIN`; and a tally.
//!
//! Usage: lampbaseprobe <game-root> [CAR ...]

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
use car_parts_db::{OwnerTable, PartsDatabase};
use std::collections::HashSet;

fn continue_hash(seed: u32, suffix: &str) -> u32 {
    suffix.bytes().fold(seed, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: lampbaseprobe <game-root> [CAR ...]");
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
    // How many lamp parts take the right texture by each rule.
    let (mut parts_seen, mut by_attribute, mut by_name, mut no_attribute) = (0, 0, 0, 0);
    let mut wrong = Vec::<String>::new();
    for car in cars {
        let dir = format!("{root}/CARS/{car}");
        let (Ok(geometry), Ok(textures)) = (
            std::fs::read(format!("{dir}/GEOMETRY.BIN")),
            std::fs::read(format!("{dir}/TEXTURES.BIN")),
        ) else {
            continue;
        };
        let Ok(directory) = gizmo_nfs::Tpk::directory(&textures) else {
            continue;
        };
        let in_pack: HashSet<u32> = directory.iter().map(|entry| entry.hash.0).collect();
        let headers = car_markers::solid_headers(&geometry);
        let solids: HashSet<u32> = headers.iter().map(|header| header.hash).collect();
        let catalogue = Catalogue::build(&db, owners.as_ref(), &car, &solids);
        let clipped_of = |hash: u32| {
            headers
                .iter()
                .find(|header| header.hash == hash)
                .map(|header| header.name.clone())
        };
        println!("{car}:");
        for (slot, lamp) in [
            (BodySlot::Headlights, "HEADLIGHT"),
            (BodySlot::Taillights, "BRAKELIGHT"),
        ] {
            for option in catalogue.options(slot) {
                parts_seen += 1;
                let clipped = option
                    .pieces
                    .iter()
                    .flatten()
                    .find_map(|&hash| clipped_of(hash))
                    .unwrap_or_default();
                let named_base = clipped
                    .rfind(lamp)
                    .map(|at| car_materials::bstring_hash(&clipped[..at + lamp.len()]));
                let attribute = option.texture_name;
                let has = |base: Option<u32>, suffix: &str| {
                    base.is_some_and(|base| in_pack.contains(&continue_hash(base, suffix)))
                };
                let attribute_ok = has(attribute, "_OFF");
                let name_ok = has(named_base, "_OFF");
                if attribute.is_none() {
                    no_attribute += 1;
                }
                if attribute_ok {
                    by_attribute += 1;
                }
                if name_ok && named_base == attribute {
                    by_name += 1;
                } else {
                    wrong.push(format!("{car} {} {}", slot.log(), option.label));
                }
                println!(
                    "  {:<10} {:<12} level {} solid {:<28} TEXTURE_NAME {} _OFF {} _GLASS_OFF {} | name's base {} _OFF {} _GLASS_OFF {}",
                    slot.log(),
                    option.label,
                    option.level,
                    clipped,
                    attribute.map_or("none".to_string(), |h| format!("{h:08X}")),
                    attribute_ok,
                    has(attribute, "_GLASS_OFF"),
                    named_base.map_or("none".to_string(), |h| format!("{h:08X}")),
                    name_ok,
                    has(named_base, "_GLASS_OFF"),
                );
            }
        }
    }
    println!(
        "\n{parts_seen} lamp parts: TEXTURE_NAME's _OFF in the pack for {by_attribute}, none on \
         {no_attribute}; the clipped name gives the attribute's own base, its _OFF in the pack, \
         for {by_name}"
    );
    println!(
        "Parts the clipped name binds wrongly or not at all ({}):",
        wrong.len()
    );
    for line in &wrong {
        println!("  {line}");
    }
}
