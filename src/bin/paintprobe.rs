//! What is a body paint (item 73, run 0131 mark 7: "Pewrescent paint clips
//! thru the grafic")? Prints the base paints (owner `PAINT`, the brands
//! GLOSS, METAL and PEARL) whose names hold a needle: the colour the skin is
//! composed in, the swatch the screen shows, the gloss the skin carries as
//! its alpha, and the car material that lights it with that material's
//! `IDI_CAR_FX` parameters. Then, for each, what the shader makes of a white
//! texel and of an orange vinyl texel facing the eye and at a glance, before
//! the light: `texel x (DiffuseMin + DiffuseRange x d)`, the term that tints
//! whatever the skin holds, vinyl included.
//!
//! A needle of eight hex digits matches the part's hash, as a save's
//! `custom=63:<hash>` writes a base paint the names table lacks.
//!
//! Usage: paintprobe <game-root> [NAME-NEEDLE | HASH ...]
//!
//! e.g. `paintprobe <nfsu2> PEARL CUSTOMPAINT_14 METAL_L2_NEW_08`

#![allow(dead_code)]

#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_paint.rs"]
mod car_paint;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../shop_prices.rs"]
mod shop_prices;

use car_parts_db::PartsDatabase;

fn read(root: &str, name: &str) -> Vec<u8> {
    let raw = std::fs::read(format!("{root}/{name}")).unwrap_or_else(|_| panic!("{name}"));
    if raw.starts_with(b"JDLZ") {
        gizmo_nfs::compression::decompress(&raw).expect("JDLZ")
    } else {
        raw
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: paintprobe <game-root> [NAME-NEEDLE ...]");
        std::process::exit(1);
    }
    let root = &args[1];
    let needles: Vec<String> = args[2..].iter().map(|n| n.to_ascii_uppercase()).collect();
    let globalb = read(root, "GLOBAL/GLOBALB.BUN");
    let db = PartsDatabase::parse(&globalb).expect("parts database");
    let materials = car_materials::parse_material_table(&globalb);
    let paints = car_paint::Catalogue::build(&db);

    for brand in car_paint::Brand::BODY {
        for paint in paints.of_brand(brand) {
            let name = paint.name.to_ascii_uppercase();
            let hex = format!("{:08X}", paint.hash);
            if !needles.is_empty()
                && !needles
                    .iter()
                    .any(|needle| name.contains(needle) || hex == *needle)
            {
                continue;
            }
            let material = materials.iter().find(|m| m.hash == paint.material);
            println!(
                "{:<20} {} {:?} level {} rgb {:?} swatch {:?} gloss {:3} material {}",
                paint.name,
                hex,
                brand,
                paint.level,
                paint.rgb,
                paint.display,
                paint.gloss,
                material.map_or(format!("{:08X} not in the table", paint.material), |m| {
                    m.name.clone()
                }),
            );
            let Some(material) = material else { continue };
            let s = material.shader();
            println!(
                "    diffuse min {:.3?} range {:.3?}  spec min {:.3?} range {:.3?} power {:.1}  env min {:.3?} range {:.3?} power {:.2}",
                s.diffuse_min,
                s.diffuse_range,
                s.specular_min,
                s.specular_range,
                s.specular_power,
                s.envmap_min,
                s.envmap_range,
                s.envmap_power,
            );
            let skin = paint.rgb.map(|c| c as f32 / 255.0);
            let orange = [1.0f32, 0.55, 0.1];
            let white = [1.0f32; 3];
            for (label, d) in [("facing", 1.0f32), ("glance", 0.2)] {
                let tint: [f32; 3] = std::array::from_fn(|c| {
                    (s.diffuse_min[c] + s.diffuse_range[c] * d).clamp(0.0, 2.0)
                });
                let paint_out: [f32; 3] = std::array::from_fn(|c| skin[c] * tint[c]);
                let vinyl_out: [f32; 3] = std::array::from_fn(|c| orange[c] * tint[c]);
                let white_out: [f32; 3] = std::array::from_fn(|c| white[c] * tint[c]);
                println!(
                    "    {label}: material {:.2?}  the paint's own texel {:.2?}  an orange vinyl texel {:.2?}  a white one {:.2?}",
                    tint, paint_out, vinyl_out, white_out
                );
            }
        }
    }
}
