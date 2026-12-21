//! What a decal is on the car (item 73, `tools/research-decals-paint/READS.md`):
//! the car's decal layouts (database types 37 to 47, `0x61FF40`) with their
//! solids in its own geometry, each run's texture (`DUMMY_DECAL<n>`) and
//! material, and how far the solid stands off the body under it; and the
//! decals (type 52, owner `DECAL`) with their `<NAME>_RECT` and `_WIDE`
//! textures out of `CARS/TEXTURES.BIN`, decoded. Answers "what does fitting a
//! decal have to read and draw?".
//!
//! Usage: decalprobe <game-root> [CAR] [DECAL-DISPLAY-NAME]
//!
//! e.g. `decalprobe <nfsu2> 240SX BBS`

#![allow(dead_code)]

#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_parts_db.rs"]
mod car_parts_db;

use car_parts_db::{attr, bstring_hash, PartsDatabase};

fn read(root: &str, name: &str) -> Vec<u8> {
    let raw = std::fs::read(format!("{root}/{name}")).unwrap_or_else(|e| panic!("{name}: {e}"));
    if raw.starts_with(b"JDLZ") {
        gizmo_nfs::compression::decompress(&raw).expect("JDLZ")
    } else {
        raw
    }
}

/// `0x43DB80`: a hash continued from another's, as the executable builds
/// `<NAME>_RECT` from the decal's `NAME` hash.
fn continue_hash(seed: u32, suffix: &str) -> u32 {
    suffix.bytes().fold(seed, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

/// The shortest distance from a point to a triangle.
fn point_triangle(p: [f32; 3], t: [[f32; 3]; 3]) -> f32 {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let at = |q: [f32; 3]| {
        let d = sub(p, q);
        dot(d, d).sqrt()
    };
    let lerp =
        |u: [f32; 3], v: [f32; 3], s: f32| [u[0] + v[0] * s, u[1] + v[1] * s, u[2] + v[2] * s];
    if d1 <= 0.0 && d2 <= 0.0 {
        return at(a);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return at(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return at(lerp(a, ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return at(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return at(lerp(a, ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let bc = sub(c, b);
        return at(lerp(b, bc, (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    at([
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ])
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: decalprobe <game-root> [CAR] [DECAL-DISPLAY-NAME]");
        std::process::exit(1);
    }
    let root = &args[1];
    let car = args.get(2).map_or("240SX", String::as_str);
    let globalb = read(root, "GLOBAL/GLOBALB.BUN");
    let db = PartsDatabase::parse(&globalb).expect("parts database");

    // The car's geometry: its solids by full-name hash.
    let geometry = read(root, &format!("CARS/{car}/GEOMETRY.BIN"));
    let parts = gizmo_nfs::parse_geometry(&geometry).expect("geometry");
    let headers = car_markers::solid_headers(&geometry);
    println!("{car}: {} solids, {} headers", parts.len(), headers.len());
    let solid = |hash: u32| {
        let at = headers.iter().position(|header| header.hash == hash)?;
        let name = &headers[at].name;
        // The nth header of a name is the nth part of it.
        let nth = headers[..at].iter().filter(|h| &h.name == name).count();
        parts.iter().filter(|part| &part.name == name).nth(nth)
    };
    // The body under the decals: the stock kit's base, doors and quarters.
    let body: Vec<[[f32; 3]; 3]> = parts
        .iter()
        .filter(|part| {
            let upper = part.name.to_ascii_uppercase();
            upper.ends_with("_A")
                && !upper.contains("DECAL")
                && (upper.contains("KIT00") || upper.contains("_BASE"))
        })
        .flat_map(|part| {
            part.indices.chunks_exact(3).map(move |tri| {
                [
                    part.positions[tri[0] as usize],
                    part.positions[tri[1] as usize],
                    part.positions[tri[2] as usize],
                ]
            })
        })
        .collect();
    println!("body triangles for the lift: {}", body.len());

    let dummies: Vec<u32> = (1..=8)
        .map(|n| bstring_hash(&format!("DUMMY_DECAL{n}")))
        .collect();
    let owner = bstring_hash(car);
    for slot in 37u8..=47 {
        for part in db
            .in_slot(slot)
            .filter(|part| db.owner_hash(part) == Some(owner))
        {
            let lods: Vec<Option<u32>> = (0..4)
                .map(|lod| db.lod_hash(part, car, false, lod))
                .collect();
            println!(
                "type {slot} {:<40} level {} index {} {:?} SIZE {:08X?} SHAPE {:08X?} NUM_DECALS {:?}",
                db.name(part),
                part.level(),
                part.tier_index(),
                db.lod_name(part, car, false, 0),
                db.attribute(part, attr::SIZE),
                db.attribute(part, attr::SHAPE),
                db.attribute(part, attr::NUM_DECALS),
            );
            for (lod, hash) in lods.iter().enumerate() {
                let Some(hash) = hash else { continue };
                let Some(mesh) = solid(*hash) else {
                    println!("  lod {lod}: {hash:08X} not in the geometry");
                    continue;
                };
                println!(
                    "  lod {lod}: {} {} triangles, bbox {:?}..{:?}",
                    mesh.name,
                    mesh.triangle_count(),
                    mesh.bbox_min,
                    mesh.bbox_max
                );
                if lod > 0 {
                    continue;
                }
                for material in &mesh.materials {
                    let dummy = dummies.iter().position(|d| *d == material.hash.0);
                    let run = &mesh.indices
                        [material.index_offset..material.index_offset + material.index_count];
                    let mut lift = (f32::INFINITY, 0.0f32);
                    for &index in run {
                        let p = mesh.positions[index as usize];
                        let d = body
                            .iter()
                            .map(|tri| point_triangle(p, *tri))
                            .fold(f32::INFINITY, f32::min);
                        lift = (lift.0.min(d), lift.1.max(d));
                    }
                    let uvs: Vec<[f32; 2]> = run
                        .iter()
                        .filter_map(|&i| mesh.uvs.get(i as usize).copied())
                        .collect();
                    let (mut umin, mut umax, mut vmin, mut vmax) = (9f32, -9f32, 9f32, -9f32);
                    for uv in &uvs {
                        umin = umin.min(uv[0]);
                        umax = umax.max(uv[0]);
                        vmin = vmin.min(uv[1]);
                        vmax = vmax.max(uv[1]);
                    }
                    println!(
                        "    run texture {:08X} ({}) shader {:08X}: {} triangles, lift off the body {:.4}..{:.4} m, uv {umin:.3}..{umax:.3} x {vmin:.3}..{vmax:.3}",
                        material.hash.0,
                        dummy.map_or_else(|| "not a DUMMY_DECAL".to_string(), |n| format!("DUMMY_DECAL{}", n + 1)),
                        material.shader.0,
                        material.index_count / 3,
                        lift.0,
                        lift.1
                    );
                }
            }
        }
    }

    // The decals and their textures.
    let textures = read(root, "CARS/TEXTURES.BIN");
    let directory = gizmo_nfs::Tpk::directory(&textures).expect("CARS/TEXTURES.BIN");
    let decal_owner = bstring_hash("DECAL");
    let decals: Vec<_> = db
        .in_slot(52)
        .filter(|part| db.owner_hash(part) == Some(decal_owner))
        .collect();
    let mut both = 0;
    let mut main_variant = 0;
    for part in &decals {
        let name = db.attribute(part, attr::NAME).unwrap_or(0);
        let brand = db.attribute(part, attr::BRAND_NAME).unwrap_or(0);
        main_variant += usize::from(name == brand);
        let has = |suffix: &str| {
            let hash = continue_hash(name, suffix);
            directory.iter().any(|entry| entry.hash.0 == hash)
        };
        both += usize::from(has("_RECT") && has("_WIDE"));
    }
    println!(
        "{} decals, {main_variant} whose NAME is their BRAND_NAME, {both} with both _RECT and _WIDE",
        decals.len()
    );
    let wanted = args.get(3).map_or("BBS", String::as_str);
    for part in decals.iter().filter(|part| db.name(part) == wanted) {
        let name = db.attribute(part, attr::NAME).unwrap_or(0);
        println!(
            "{} level {} NAME {name:08X} BRAND {:08X?}",
            db.name(part),
            part.level(),
            db.attribute(part, attr::BRAND_NAME)
        );
        for suffix in ["_RECT", "_WIDE", "_SQUARE"] {
            let hash = continue_hash(name, suffix);
            match directory.iter().find(|entry| entry.hash.0 == hash) {
                Some(entry) => match gizmo_nfs::Tpk::decode_one(&textures, entry) {
                    Ok(texture) => {
                        let clear = texture.rgba.chunks_exact(4).filter(|p| p[3] == 0).count();
                        println!(
                            "  {suffix}: {hash:08X} {} {}x{}, {} of {} texels clear",
                            texture.name,
                            texture.width,
                            texture.height,
                            clear,
                            texture.rgba.len() / 4
                        );
                    }
                    Err(error) => println!("  {suffix}: {hash:08X} does not decode: {error}"),
                },
                None => println!("  {suffix}: {hash:08X} absent"),
            }
        }
    }
}
