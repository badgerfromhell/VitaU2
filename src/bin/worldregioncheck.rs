#[path = "../world.rs"]
mod world;

#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

#[path = "../world_scene.rs"]
mod world_scene;

#[path = "../world_region.rs"]
mod world_region;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let e26_path = args
        .next()
        .ok_or("Usage: worldregioncheck <E26> <E27> <E28> <Y0>")?;

    let e27_path = args.next().ok_or("missing E27")?;

    let e28_path = args.next().ok_or("missing E28")?;

    let y0_path = args.next().ok_or("missing Y0")?;

    let e26 = fs::read(e26_path)?;

    let e27 = fs::read(e27_path)?;

    let e28 = fs::read(e28_path)?;

    let y0 = fs::read(y0_path)?;

    let region = world_region::build_world_region(&[(&e26, 0), (&e27, 0), (&e28, 0)], &y0)?;

    println!("NFSU2 WORLD REGION CHECK");

    println!("========================");

    println!();

    for section in &region.sections {
        println!(
            "Section {}: meshes={} objects={} V={} T={} mats={}",
            section.section_number,
            section.meshes.len(),
            section.objects.len(),
            section.total_vertices(),
            section.total_triangles(),
            section.total_material_ranges(),
        );
    }

    println!();

    println!("Resident sections: {}", region.sections.len());

    println!("Meshes           : {}", region.total_meshes());

    println!("Objects          : {}", region.total_objects());

    println!("Vertices         : {}", region.total_vertices());

    println!("Indices          : {}", region.total_indices());

    println!("Triangles        : {}", region.total_triangles());

    println!("Material ranges  : {}", region.total_material_ranges());

    println!("Shared textures  : {}", region.textures.len());

    println!("Decoded RGBA     : {} bytes", region.total_rgba_bytes());

    println!();

    let sections_ok = region.sections.len() == 3
        && region.sections[0].section_number == 526
        && region.sections[1].section_number == 527
        && region.sections[2].section_number == 528;

    let totals_ok = region.total_meshes() == 34
        && region.total_objects() == 34
        && region.total_vertices() == 2733
        && region.total_indices() == 6102
        && region.total_triangles() == 2034
        && region.total_material_ranges() == 95
        && region.textures.len() == 25
        && region.total_rgba_bytes() == 5_521_408;

    println!("Sections check : {}", sections_ok);

    println!("Totals check   : {}", totals_ok);

    println!("REGION REGRESSION: {}", sections_ok && totals_ok);

    Ok(())
}
