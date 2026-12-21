//! What the rims are, out of the data (item 18, SHOPS2.md 7): the parts
//! database's rims by brand and level, the ones a car is offered (its record's
//! tyre class `+0xDC` and largest rim `+0xDE`), and for one rim its model in
//! `CARS/WHEELS/GEOMETRY_<BRAND>.BIN` (size, width, materials, markers) and
//! the textures it names in `CARS/WHEELS/TEXTURES.BIN`, beside the car's own
//! stock wheel. Answers "what does fitting a rim have to read and draw?".
//!
//! Usage: rimprobe <game-root> [CAR] [RIM-PART-NAME]
//!
//! e.g. `rimprobe <nfsu2> 240SX BBS_STYLE01_17_24`

#![allow(dead_code)]

#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_suspension.rs"]
mod car_suspension;

use car_parts_db::{attr, bstring_hash, kind, slot, PartsDatabase};
use std::collections::BTreeMap;

const BRANDS: [&str; 24] = [
    "5ZIGEN",
    "ADVAN",
    "AVUS",
    "BBS",
    "DAVIN",
    "DONZ",
    "ENKEI",
    "FOXX",
    "GIANELLE",
    "GIOVANNA",
    "KAIZER",
    "KONIG",
    "LEXANI",
    "LOWENHART",
    "MOMO",
    "NFSU",
    "OASIS",
    "OZ",
    "RACINGHART",
    "ROTA",
    "SPINNER",
    "VOLK",
    "WELDWHEEL",
    "WORK",
];

fn read(root: &str, name: &str) -> Vec<u8> {
    let raw = std::fs::read(format!("{root}/{name}")).unwrap_or_else(|e| panic!("{name}: {e}"));
    if raw.starts_with(b"JDLZ") {
        gizmo_nfs::compression::decompress(&raw).expect("JDLZ")
    } else {
        raw
    }
}

fn brand_of(db: &PartsDatabase, part: &car_parts_db::Part) -> String {
    let hash = db.attribute(part, attr::BRAND_NAME).unwrap_or(0);
    BRANDS
        .iter()
        .find(|brand| bstring_hash(brand) == hash)
        .map_or_else(|| format!("#{hash:08X}"), |brand| brand.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: rimprobe <game-root> [CAR] [RIM-PART-NAME]");
        std::process::exit(1);
    }
    let root = &args[1];
    let car = args.get(2).map_or("240SX", String::as_str);
    let globalb = read(root, "GLOBAL/GLOBALB.BUN");
    let db = PartsDatabase::parse(&globalb).expect("parts database");

    // The catalogue by brand and level, and what the rims' attributes are.
    let wheels = bstring_hash("WHEELS");
    let rims: Vec<_> = db
        .parts
        .iter()
        .filter(|part| db.owner_hash(part) == Some(wheels))
        .collect();
    let mut by_slot_kind = BTreeMap::new();
    for part in &rims {
        *by_slot_kind.entry((part.slot, part.kind)).or_insert(0usize) += 1;
    }
    println!("WHEELS parts by (slot, kind): {by_slot_kind:?}");
    let mut keys = BTreeMap::new();
    for part in &rims {
        for (key, _) in db.attributes_of(part) {
            *keys.entry(key).or_insert(0usize) += 1;
        }
    }
    println!("attribute keys on WHEELS parts (hash: count):");
    for (key, count) in &keys {
        println!("  {key:08X}: {count}");
    }
    let mut by_brand: BTreeMap<String, BTreeMap<u8, usize>> = BTreeMap::new();
    for part in &rims {
        *by_brand
            .entry(brand_of(&db, part))
            .or_default()
            .entry(part.level())
            .or_insert(0) += 1;
    }
    println!("rims by brand, level: count");
    for (brand, levels) in &by_brand {
        println!("  {brand:<12} {levels:?}");
    }
    let mut classes: BTreeMap<String, BTreeMap<(u32, u8), usize>> = BTreeMap::new();
    for part in &rims {
        *classes
            .entry(brand_of(&db, part))
            .or_default()
            .entry((
                db.attribute(part, attr::OUTER_RADIUS).unwrap_or(0),
                part.kind,
            ))
            .or_insert(0) += 1;
    }
    println!("rims by brand, (tyre class, kind): count");
    for (brand, counts) in &classes {
        println!("  {brand:<12} {counts:?}");
    }

    // The car's sizes and its offer: per brand and style, the largest rim
    // whose tyre class is the car's and whose diameter fits.
    let record = car_suspension::find_record(&globalb, car).expect("car record");
    let class = globalb[record + 0xDC];
    let largest = globalb[record + 0xDE];
    println!(
        "{car}: record +0xDC tyre class {class}, +0xDE largest rim {largest}, +0xDD {} +0xDF {}",
        globalb[record + 0xDD],
        globalb[record + 0xDF]
    );
    let mut offer: BTreeMap<(String, String), (u8, &car_parts_db::Part)> = BTreeMap::new();
    // Every size of the car's tyre class, per style: what `0x539B70` lets
    // through (brand and class only).
    let mut sizes: BTreeMap<(String, String), Vec<u8>> = BTreeMap::new();
    for part in &rims {
        if part.kind != kind::RIM {
            continue;
        }
        let inner = db.attribute(part, attr::INNER_RADIUS).unwrap_or(0) as u8;
        let outer = db.attribute(part, attr::OUTER_RADIUS).unwrap_or(0) as u8;
        if outer == class {
            let brand = brand_of(&db, part);
            let name = db.lod_name(part, &brand, false, 0).unwrap_or_default();
            let style = name.split('_').nth(1).unwrap_or("?").to_string();
            sizes.entry((brand, style)).or_default().push(inner);
        }
        if outer != class || inner > largest {
            continue;
        }
        let brand = brand_of(&db, part);
        let name = db.lod_name(part, &brand, false, 0).unwrap_or_default();
        let style = name.split('_').nth(1).unwrap_or("?").to_string();
        let entry = offer.entry((brand, style)).or_insert((inner, part));
        if inner > entry.0 {
            *entry = (inner, part);
        }
    }
    let mut size_sets: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
    for list in sizes.values() {
        *size_sets.entry(list.clone()).or_default() += 1;
    }
    println!("sizes of tyre class {class} per style (sizes: styles): {size_sets:?}");
    println!("{car} is offered {} styles:", offer.len());
    for ((brand, style), (inner, part)) in &offer {
        println!(
            "  {brand:<12} {style:<8} {inner}\" level {} {} tex {:08X?} spin {:08X?}",
            part.level(),
            db.name(part),
            db.attribute(part, attr::TEXTURE_NAME),
            db.attribute(part, attr::SPINNER_TEXTURE),
        );
    }

    // One rim in full.
    let wanted = args.get(3).cloned().unwrap_or_else(|| {
        offer
            .values()
            .next()
            .map(|(_, part)| {
                let brand = brand_of(&db, part);
                let name = db.lod_name(part, &brand, false, 0).unwrap_or_default();
                name.trim_end_matches("_A").to_string()
            })
            .unwrap_or_default()
    });
    let Some(part) = db.find(bstring_hash(&wanted)) else {
        println!("no part {wanted}");
        return;
    };
    let brand = brand_of(&db, part);
    println!(
        "\n{wanted}: brand {brand} level {} name {:?}",
        part.level(),
        db.name(part)
    );
    for (key, value) in db.attributes_of(part) {
        println!(
            "  attr {key:08X} = {value} ({value:08X}) f32 {}",
            f32::from_bits(value)
        );
    }
    let texture_name = db.attribute(part, attr::TEXTURE_NAME);
    for lod in 0..4 {
        println!(
            "  lod {lod}: {:?} {:08X?} / secondary {:?}",
            db.lod_name(part, &brand, false, lod),
            db.lod_hash(part, &brand, false, lod),
            db.lod_name(part, &brand, true, lod),
        );
    }
    let bundle = read(root, &format!("CARS/WHEELS/GEOMETRY_{brand}.BIN"));
    let parts = gizmo_nfs::parse_geometry(&bundle).expect("wheel geometry");
    let headers = car_markers::solid_headers(&bundle);
    println!(
        "GEOMETRY_{brand}.BIN: {} parts, {} headers",
        parts.len(),
        headers.len()
    );
    let lod_a = db.lod_hash(part, &brand, false, 0).unwrap_or(0);
    let at = headers.iter().position(|header| header.hash == lod_a);
    println!("  LOD A header at {at:?}");
    let spin_a = db.lod_hash(part, &brand, true, 0);
    let spin_at = spin_a.and_then(|hash| headers.iter().position(|header| header.hash == hash));
    println!("  secondary LOD A header at {spin_at:?}");
    let textures = read(root, "CARS/WHEELS/TEXTURES.BIN");
    let directory = gizmo_nfs::Tpk::directory(&textures).expect("wheel TPK");
    println!("WHEELS/TEXTURES.BIN: {} textures", directory.len());
    let car_textures = read(root, "CARS/TEXTURES.BIN");
    let car_directory = gizmo_nfs::Tpk::directory(&car_textures).expect("car TPK");
    let has = |hash: u32| {
        (
            directory.iter().any(|entry| entry.hash.0 == hash),
            car_directory.iter().any(|entry| entry.hash.0 == hash),
        )
    };
    for index in [at, spin_at].into_iter().flatten() {
        let header = &headers[index];
        if let Some(mesh) = parts.iter().find(|p| p.name == header.name) {
            let size = [
                mesh.bbox_max[0] - mesh.bbox_min[0],
                mesh.bbox_max[1] - mesh.bbox_min[1],
                mesh.bbox_max[2] - mesh.bbox_min[2],
            ];
            println!(
                "  mesh {:?}: {} triangles, bbox {:?}..{:?}, size {:?}",
                mesh.name,
                mesh.triangle_count(),
                mesh.bbox_min,
                mesh.bbox_max,
                size
            );
            for material in &mesh.materials {
                println!(
                    "    material texture {:08X} in (wheels, car pack) {:?}",
                    material.hash.0,
                    has(material.hash.0)
                );
            }
        }
    }
    for marker in car_markers::parse_markers(&bundle)
        .iter()
        .filter(|marker| marker.solid.starts_with(&wanted))
    {
        println!(
            "  marker {:08X} on {} at {:?}",
            marker.hash,
            marker.solid,
            marker.position()
        );
    }
    if let Some(base) = texture_name {
        for suffix in ["", "_WHEEL", "_WHEEL_INNER_MASK", "_MASK", "_TIRE"] {
            // `0x43DB80` continues the hash from the base's.
            let mut hash = base;
            for byte in suffix.bytes() {
                hash = hash.wrapping_mul(33).wrapping_add(u32::from(byte));
            }
            println!(
                "  TEXTURE_NAME{suffix}: {hash:08X} in (wheels, car pack) {:?}",
                has(hash)
            );
        }
    }
    if let Some(spinner) = db.attribute(part, attr::SPINNER_TEXTURE) {
        for suffix in ["", "_MASK"] {
            let mut hash = spinner;
            for byte in suffix.bytes() {
                hash = hash.wrapping_mul(33).wrapping_add(u32::from(byte));
            }
            println!(
                "  SPINNER_TEXTURE{suffix}: {hash:08X} in (wheels, car pack) {:?}",
                has(hash)
            );
        }
    }
    for name in [
        "DUMMY_WHEEL1",
        "DUMMY_SPINNER1",
        "DUMMY_SKIN1",
        "TIRE",
        "WHEEL",
    ] {
        println!("  {name}: {:?}", has(bstring_hash(name)));
    }
    // The car pack's textures whose names say wheel or spinner.
    for entry in &car_directory {
        if let Ok(texture) = gizmo_nfs::Tpk::decode_one(&car_textures, entry) {
            if texture.name.contains("SPIN")
                || texture.name.contains("WHEEL")
                || texture.name.contains("RIM")
            {
                println!(
                    "  car pack {:08X} {} {}x{} {:?}",
                    entry.hash.0,
                    texture.name,
                    texture.width,
                    texture.height,
                    texture.source_format
                );
            }
        }
    }
    let stock = read(root, &format!("CARS/{car}/GEOMETRY.BIN"));
    for mesh in gizmo_nfs::parse_geometry(&stock)
        .expect("car geometry")
        .iter()
        .filter(|mesh| mesh.name.contains("WHEEL") || mesh.name.contains("TIRE"))
    {
        println!(
            "stock {:?}: {} triangles, bbox {:?}..{:?}",
            mesh.name,
            mesh.triangle_count(),
            mesh.bbox_min,
            mesh.bbox_max
        );
        for material in &mesh.materials {
            println!("    material texture {:08X}", material.hash.0);
        }
    }
}
