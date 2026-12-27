//! Why is a painted rim dark? (item 18: way too dark, it hardly
//! looked painted; the PC's Powder Coat yellow on the Gianelle
//! G-Oval, `tools/research-run98/screens/6.webp`.) Prints the rims' paints
//! (owner `PAINT_RIM`) with their colour, gloss and material and that
//! material's car-shader parameters; the rim faces' own materials
//! (`MAGSILVER`, `MAGCHROME`, `MAGGUNMETAL`); and, for one rim, its
//! `_WHEEL` and `_WHEEL_INNER_MASK` out of `CARS/WHEELS/TEXTURES.BIN`: each
//! channel's spread over the mask's covered texels, and the texel the
//! compose (`car_vinyls::paint_through_mask`, `0x612EE0`) makes there with a
//! paint.
//!
//! Usage: rimpaintprobe <game-root> [BRAND] [STYLE-NAME] [PAINT-NAME]
//!
//! e.g. `rimpaintprobe <nfsu2> GIANELLE G-OVAL RIMS_L1_COLOR04`

#![allow(dead_code)]

#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_paint.rs"]
mod car_paint;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_rims.rs"]
mod car_rims;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../crc32.rs"]
mod crc32;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../shop_prices.rs"]
mod shop_prices;

use car_parts_db::{bstring_hash, PartsDatabase};

fn read(root: &str, name: &str) -> Vec<u8> {
    let raw = std::fs::read(format!("{root}/{name}")).unwrap_or_else(|_| panic!("{name}"));
    if raw.starts_with(b"JDLZ") {
        gizmo_nfs::compression::decompress(&raw).expect("JDLZ")
    } else {
        raw
    }
}

fn shader_line(materials: &[car_materials::CarMaterial], hash: u32) -> String {
    match materials.iter().find(|m| m.hash == hash) {
        Some(material) => {
            let s = material.shader();
            format!(
                "{:<18} {:?} diffuse min {:.3?} range {:.3?} spec min {:.3?} range {:.3?} power {:.1} env {:.3?}+{:.3?}^{:.2}",
                material.name,
                material.class(),
                &s.diffuse_min[..3],
                &s.diffuse_range[..3],
                s.specular_min,
                s.specular_range,
                s.specular_power,
                s.envmap_min,
                s.envmap_range,
                s.envmap_power,
            )
        }
        None => format!("{hash:08X} not in the table"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: rimpaintprobe <game-root> [BRAND] [STYLE-NAME] [PAINT-NAME]");
        std::process::exit(1);
    }
    let root = &args[1];
    let brand = args.get(2).map_or("GIANELLE", String::as_str);
    let style_name = args.get(3).map_or("", String::as_str);
    let paint_name = args.get(4).map_or("RIMS_L1_COLOR04", String::as_str);
    let globalb = read(root, "GLOBAL/GLOBALB.BUN");
    let db = PartsDatabase::parse(&globalb).expect("parts database");
    let materials = car_materials::parse_material_table(&globalb);
    let paints = car_paint::Catalogue::build(&db);

    println!("The rims' paints (PAINT_RIM), database order:");
    for (index, paint) in paints.of_brand(car_paint::Brand::Rim).iter().enumerate() {
        println!(
            "  {index:2} {:<20} level {} rgb {:?} swatch {:?} gloss {:3}  {}",
            paint.name,
            paint.level,
            paint.rgb,
            paint.display,
            paint.gloss,
            shader_line(&materials, paint.material)
        );
    }
    println!("The rim faces' own materials:");
    for name in ["MAGSILVER", "MAGCHROME", "MAGGUNMETAL", "CHROME", "RUBBER"] {
        println!("  {}", shader_line(&materials, bstring_hash(name)));
    }
    // The paint screen refuses a rim of level 0 (`0x50F310`: car slot 29's
    // part above level 0); how many of the brands' rims are.
    let mut by_level = std::collections::BTreeMap::<u8, usize>::new();
    for brand in car_rims::ALL_BRANDS {
        for class in 10..=40 {
            for style in car_rims::styles(&db, brand, class) {
                for rim in &style.rims {
                    *by_level.entry(rim.level).or_default() += 1;
                }
            }
        }
    }
    println!("Rims by level, every brand and class: {by_level:?}");

    // One rim: the brand's first style whose name holds STYLE-NAME, its
    // largest size in any class.
    let styles: Vec<car_rims::Style> = (10..=40)
        .flat_map(|class| car_rims::styles(&db, brand, class))
        .collect();
    let Some(rim) = styles
        .iter()
        .find(|style| {
            style
                .name
                .to_ascii_uppercase()
                .contains(&style_name.to_ascii_uppercase())
        })
        .and_then(|style| style.rims.last().cloned())
    else {
        let mut names: Vec<&str> = styles.iter().map(|style| style.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        println!("\nNo {brand} style holds {style_name:?}; its styles: {names:?}");
        return;
    };
    println!(
        "\nRim {} {}\" ({}), _WHEEL {:08X}",
        rim.name,
        rim.size,
        rim.brand,
        rim.wheel_texture()
    );
    let pack = read(root, "CARS/WHEELS/TEXTURES.BIN");
    let directory = gizmo_nfs::Tpk::directory(&pack).expect("the wheels' pack");
    let decode = |hash: u32| {
        directory
            .iter()
            .find(|entry| entry.hash.0 == hash)
            .and_then(|entry| gizmo_nfs::Tpk::decode_one(&pack, entry).ok())
    };
    let wheel = decode(rim.wheel_texture()).expect("_WHEEL");
    let mask_hash = car_rims::continue_hash(rim.texture_name, "_WHEEL_INNER_MASK");
    let mask = decode(mask_hash).expect("_WHEEL_INNER_MASK");
    println!(
        "  _WHEEL {}x{}, mask {}x{} ({:08X})",
        wheel.width, wheel.height, mask.width, mask.height, mask_hash
    );
    let texels = car_vinyls::texels_of(&wheel.rgba);
    let mask_texels = car_vinyls::texels_of(&mask.rgba);
    // Each channel of the mask over the texels where any channel is set.
    let covered: Vec<usize> = (0..mask_texels.len())
        .filter(|&i| mask_texels[i] & 0x00FF_FFFF != 0)
        .collect();
    println!(
        "  mask: {} of {} texels carry a colour",
        covered.len(),
        mask_texels.len()
    );
    for (name, shift) in [("red", 16), ("green", 8), ("blue", 0), ("alpha", 24)] {
        let values: Vec<u32> = covered
            .iter()
            .map(|&i| (mask_texels[i] >> shift) & 0xFF)
            .collect();
        let mean = values.iter().sum::<u32>() as f32 / values.len().max(1) as f32;
        let full = values.iter().filter(|&&v| v == 255).count();
        let zero = values.iter().filter(|&&v| v == 0).count();
        println!("    {name:<5} mean {mean:6.1}  255 on {full}  0 on {zero}");
    }
    let mean_of = |texels: &[u32], at: &[usize]| -> [f32; 4] {
        let mut sum = [0f32; 4];
        for &i in at {
            for (k, shift) in [16, 8, 0, 24].into_iter().enumerate() {
                sum[k] += ((texels[i] >> shift) & 0xFF) as f32;
            }
        }
        sum.map(|s| s / at.len().max(1) as f32)
    };
    let blue_covered: Vec<usize> = (0..mask_texels.len())
        .filter(|&i| mask_texels[i] & 0xFF != 0)
        .collect();
    println!(
        "  _WHEEL's mean RGBA under the mask's blue: {:.0?} ({} texels)",
        mean_of(&texels, &blue_covered),
        blue_covered.len()
    );
    let paint = paints
        .paints
        .iter()
        .find(|paint| paint.name == paint_name)
        .expect("the paint");
    let colour = car_vinyls::texel_of([paint.rgb[0], paint.rgb[1], paint.rgb[2], paint.gloss]);
    let painted = car_vinyls::paint_through_mask(&texels, &mask_texels, colour).expect("sizes");
    println!(
        "  painted {} ({:08X}): mean RGBA there {:.0?}",
        paint.name,
        colour,
        mean_of(&painted, &blue_covered)
    );
    let white = car_vinyls::paint_through_mask(&texels, &mask_texels, 0xFFFF_FFFF).expect("sizes");
    println!(
        "  unpainted (white): mean RGBA there {:.0?}",
        mean_of(&white, &blue_covered)
    );
    // The rim's own faces and their materials, by run.
    let wheels = std::path::Path::new(root).join("CARS/WHEELS");
    let bundle = car_rims::Bundle::open(&wheels, rim.brand).expect("the brand's bundle");
    if let Some(alone) = bundle
        .best_lod(&rim.model)
        .and_then(|hash| bundle.solid(hash).ok())
    {
        if let Ok(parts) = gizmo_nfs::parse_geometry(&alone) {
            for part in &parts {
                println!("  solid {}:", part.name);
                for material in &part.materials {
                    println!(
                        "    {:5} indices, texture {:08X}, {}",
                        material.index_count,
                        material.hash.0,
                        shader_line(&materials, material.shader.0)
                    );
                }
            }
        }
    }
}
