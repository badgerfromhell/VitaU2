#[path = "../world.rs"]
mod world;

#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

#[path = "../world_scene.rs"]
mod world_scene;

use std::collections::BTreeSet;
use std::env;
use std::fs;

fn add_point(min: &mut [f32; 3], max: &mut [f32; 3], p: [f32; 3]) {
    for axis in 0..3 {
        min[axis] = min[axis].min(p[axis]);

        max[axis] = max[axis].max(p[axis]);
    }
}

fn scene_bounds(scene: &world_scene::WorldScene) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];

    let mut max = [f32::NEG_INFINITY; 3];

    for mesh in &scene.meshes {
        for v in &mesh.vertices {
            add_point(&mut min, &mut max, v.position);
        }
    }

    (min, max)
}

fn print_bounds(name: &str, min: [f32; 3], max: [f32; 3]) {
    println!("{name}");

    println!("  min : {:10.3} {:10.3} {:10.3}", min[0], min[1], min[2],);

    println!("  max : {:10.3} {:10.3} {:10.3}", max[0], max[1], max[2],);

    println!(
        "  size: {:10.3} {:10.3} {:10.3}",
        max[0] - min[0],
        max[1] - min[1],
        max[2] - min[2],
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let e26_path = args
        .next()
        .ok_or("Usage: twosectioncheck <E26.bin> <E27.bin> <Y0.bin>")?;

    let e27_path = args.next().ok_or("missing E27.bin")?;

    let y0_path = args.next().ok_or("missing Y0.bin")?;

    let e26_bytes = fs::read(&e26_path)?;

    let e27_bytes = fs::read(&e27_path)?;

    let y0_bytes = fs::read(&y0_path)?;

    let e26 = world_scene::build_world_scene(&e26_bytes, 0, &y0_bytes)?;

    let e27 = world_scene::build_world_scene(&e27_bytes, 0, &y0_bytes)?;

    println!("NFSU2 TWO-SECTION CHECK");

    println!("=======================");

    println!();

    println!(
        "E26: sec={} meshes={} objects={} V={} T={} mats={} tex={}",
        e26.section_number,
        e26.meshes.len(),
        e26.objects.len(),
        e26.total_vertices(),
        e26.total_triangles(),
        e26.total_material_ranges(),
        e26.textures.len(),
    );

    println!(
        "E27: sec={} meshes={} objects={} V={} T={} mats={} tex={}",
        e27.section_number,
        e27.meshes.len(),
        e27.objects.len(),
        e27.total_vertices(),
        e27.total_triangles(),
        e27.total_material_ranges(),
        e27.textures.len(),
    );

    let total_meshes = e26.meshes.len() + e27.meshes.len();

    let total_objects = e26.objects.len() + e27.objects.len();

    let total_vertices = e26.total_vertices() + e27.total_vertices();

    let total_indices = e26.total_indices() + e27.total_indices();

    let total_triangles = e26.total_triangles() + e27.total_triangles();

    let total_materials = e26.total_material_ranges() + e27.total_material_ranges();

    let mut unique_textures = BTreeSet::<u32>::new();

    for t in &e26.textures {
        unique_textures.insert(t.hash);
    }

    for t in &e27.textures {
        unique_textures.insert(t.hash);
    }

    let shared_textures = e26
        .textures
        .iter()
        .filter(|a| e27.textures.iter().any(|b| a.hash == b.hash))
        .count();

    let naive_rgba = e26.total_rgba_bytes() + e27.total_rgba_bytes();

    let mut unique_rgba = 0usize;

    for hash in &unique_textures {
        let tex = e26
            .texture(*hash)
            .or_else(|| e27.texture(*hash))
            .expect("unique texture vanished");

        unique_rgba += tex.rgba.len();
    }

    println!();
    println!("=== COMBINED ===");

    println!("Meshes          : {}", total_meshes);

    println!("Objects         : {}", total_objects);

    println!("Vertices        : {}", total_vertices);

    println!("Indices         : {}", total_indices);

    println!("Triangles       : {}", total_triangles);

    println!("Material ranges : {}", total_materials);

    println!("Unique textures : {}", unique_textures.len());

    println!("Shared textures : {}", shared_textures);

    println!("Naive RGBA      : {} bytes", naive_rgba);

    println!("Deduped RGBA    : {} bytes", unique_rgba);

    println!("RGBA saved      : {} bytes", naive_rgba - unique_rgba);

    let (e26_min, e26_max) = scene_bounds(&e26);

    let (e27_min, e27_max) = scene_bounds(&e27);

    let combined_min = [
        e26_min[0].min(e27_min[0]),
        e26_min[1].min(e27_min[1]),
        e26_min[2].min(e27_min[2]),
    ];

    let combined_max = [
        e26_max[0].max(e27_max[0]),
        e26_max[1].max(e27_max[1]),
        e26_max[2].max(e27_max[2]),
    ];

    println!();

    print_bounds("E26", e26_min, e26_max);

    println!();

    print_bounds("E27", e27_min, e27_max);

    println!();

    print_bounds("COMBINED", combined_min, combined_max);

    println!();

    let regression = e26.section_number == 526
        && e27.section_number == 527
        && total_meshes == 26
        && total_objects == 26
        && total_vertices == 2093
        && total_indices == 4656
        && total_triangles == 1552
        && total_materials == 74
        && unique_textures.len() == 25
        && shared_textures == 13;

    println!("TWO-SECTION REGRESSION: {}", regression);

    Ok(())
}
