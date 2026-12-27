#![allow(dead_code)]

#[path = "../car_body.rs"]
mod car_body;
#[allow(dead_code)]
#[path = "../car_carbon.rs"]
mod car_carbon;
#[allow(dead_code)]
#[path = "../car_damage.rs"]
mod car_damage;
#[path = "../car_decals.rs"]
mod car_decals;
#[allow(dead_code)]
#[path = "../car_hood.rs"]
mod car_hood;
#[path = "../car_hull.rs"]
#[allow(dead_code)]
mod car_hull;
#[path = "../car_light.rs"]
#[allow(dead_code)]
mod car_light;
#[allow(dead_code)]
#[path = "../car_lod.rs"]
mod car_lod;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_openings.rs"]
#[allow(dead_code)]
mod car_openings;
#[path = "../car_paint.rs"]
mod car_paint;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[allow(dead_code)]
#[path = "../car_rating.rs"]
mod car_rating;
#[path = "../car_rims.rs"]
mod car_rims;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_trunk_audio.rs"]
#[allow(dead_code)]
mod car_trunk_audio;
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../geometry_pieces.rs"]
mod geometry_pieces;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../player_car.rs"]
mod player_car;
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../sky.rs"]
#[allow(dead_code)]
mod sky;
#[allow(dead_code)]
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_texture_decode.rs"]
#[allow(dead_code)]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
#[allow(dead_code)]
mod world_tpk;

use std::env;

fn main() {
    let args = env::args().collect::<Vec<_>>();

    if args.len() != 4 && args.len() != 5 {
        eprintln!("Usage: playercarprobe <GEOMETRY.BIN> <TEXTURES.BIN> <GlobalB.lzc> [CAR]");
        std::process::exit(1);
    }
    // The CarTypeInfo name the files belong to. The loader takes it for the
    // handling record, the material table's car index and the names it
    // builds (`<CAR>_SHADOWIG`, `<CAR>_KIT00_REAR_BUMPER_A`), so a second
    // car is a question of whether all of those resolve for it too.
    let car_name = args.get(4).map(String::as_str).unwrap_or("240SX");

    let car = player_car::PlayerCarAsset::load(&args[1], &args[2], &args[3], car_name)
        .unwrap_or_else(|error| panic!("player car build failed: {}", error));

    println!("NFSU2 PLAYER CAR RUNTIME PROBE");
    println!("================================");
    println!("Car: {}", car.name);
    {
        // What the car is actually made of, out of the game's material table.
        let raw = std::fs::read(&args[3]).unwrap_or_default();
        let bundle = gizmo_nfs::compression::decompress(&raw).unwrap_or_default();
        let index = car_suspension::car_index(&bundle, car_name).unwrap_or_default();
        let lookup = player_car::MaterialLookup::new(Some(&bundle), index);
        let (colour, name) = lookup.stock_paint();
        println!("Car index: {index}");
        println!("Materials resolved: {}", lookup.len());
        println!("Stock paint: {} -> {:?}", name.unwrap_or("none"), colour);
        let mut by_class = std::collections::BTreeMap::new();
        for triangle in &car.triangles {
            *by_class
                .entry(format!("{:?}", triangle.surface))
                .or_insert(0usize) += 1;
        }
        println!("Triangles by surface class:");
        for (class, count) in &by_class {
            println!("   {class:<16} {count}");
        }
    }
    println!("Selected source parts: {}", car.selected_parts);
    println!("Body triangles: {}", car.body_triangles);
    println!("Instanced wheel triangles: {}", car.wheel_triangles);
    println!("Runtime triangles: {}", car.triangles.len());
    println!("Textured triangles: {}", car.textured_triangles);
    println!("Lens art fallbacks: {} triangles", car.lens_art_fallbacks);
    println!("Decoded referenced textures: {}", car.textures.len());
    println!(
        "Body bounds: {:?} to {:?}",
        car.body_bounds_min, car.body_bounds_max
    );
    for slot in car_body::BodySlot::ALL {
        println!(
            "Slot box {:?}: {:?}",
            slot,
            car.slot_boxes[slot.index()].map(|(low, high)| (
                low.map(|v| (v * 100.0).round() / 100.0),
                high.map(|v| (v * 100.0).round() / 100.0)
            ))
        );
    }
    println!("Original mass: {:.1} kg", car.handling.mass_kg);
    println!(
        "Original steering ratio: {:.3}",
        car.handling.handling.steer_ratio
    );
    println!(
        "Original limiter: {:.0} rpm",
        car.handling.handling.engine.limiter_rpm
    );

    for (index, wheel) in car.handling.wheels.iter().enumerate() {
        println!(
            "Wheel {}: fore/aft={:.3} lateral={:.3} ride={:.3} radius={:.3}",
            index, wheel.fore_aft, wheel.lateral, wheel.ride_height, wheel.radius,
        );
    }

    for texture in &car.textures {
        println!(
            "Texture {:08X}: {} {}x{}",
            texture.hash.0, texture.name, texture.width, texture.height
        );
    }

    // Which parts the stock selection kept, what each one binds, and whether
    // that binding found a texture. The lamp glow work needs the head-lamp and
    // brake-light parts to reach their own artwork, and this is where a part
    // that binds a hash the pack does not carry becomes visible.
    let geometry = std::fs::read(&args[1]).expect("geometry");
    let texture_bytes = std::fs::read(&args[2]).expect("textures");
    let all = gizmo_nfs::parse_geometry(&geometry).expect("parse");
    let directory = gizmo_nfs::Tpk::directory(&texture_bytes).expect("tpk");
    let names: std::collections::BTreeMap<u32, String> = directory
        .iter()
        .filter_map(|entry| {
            gizmo_nfs::Tpk::decode_one(&texture_bytes, entry)
                .ok()
                .map(|t| (entry.hash.0, t.name))
        })
        .collect();

    println!();
    println!("SELECTED PARTS");
    println!("==============");
    for part in gizmo_nfs::select_stock_car(&all) {
        let group = gizmo_nfs::group_of(&part.name);
        println!(
            "{:<38} {:?} tris={} materials={}",
            part.name,
            group,
            part.triangle_count(),
            part.materials.len()
        );
        for material in &part.materials {
            match names.get(&material.hash.0) {
                Some(name) => println!("    {:08X} -> {}", material.hash.0, name),
                None => println!("    {:08X} -> NOT IN THIS PACK", material.hash.0),
            }
        }
    }
}
