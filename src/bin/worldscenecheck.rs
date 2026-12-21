#[path = "../world.rs"]
mod world;

#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

#[path = "../world_scene.rs"]
mod world_scene;

use std::env;
use std::fs;

const SIDEWALK: u32 = 0xF91D258C;

fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash = 0xCBF29CE484222325u64;

    for &b in data {
        hash ^= b as u64;

        hash = hash.wrapping_mul(0x100000001B3);
    }

    hash
}

fn nearly(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0001
}

fn identity_rotation(r: &[[f32; 3]; 3]) -> bool {
    for row in 0..3 {
        for col in 0..3 {
            let expected = if row == col { 1.0 } else { 0.0 };

            if !nearly(r[row][col], expected) {
                return false;
            }
        }
    }

    true
}

fn zero_position(p: &[f32; 3]) -> bool {
    nearly(p[0], 0.0) && nearly(p[1], 0.0) && nearly(p[2], 0.0)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let world_path = args.next().ok_or(
        "Usage: worldscenecheck \
             <E26-stream.bin> \
             <Y0-stream.bin>",
    )?;

    let tpk_path = args.next().ok_or("missing Y0-stream.bin")?;

    let world_bytes = fs::read(&world_path)?;

    let tpk_bytes = fs::read(&tpk_path)?;

    let scene = world_scene::build_world_scene(&world_bytes, 0, &tpk_bytes)?;

    println!("NFSU2 WORLD SCENE CHECK");

    println!("=======================");

    println!();

    println!("Section          : {}", scene.section_number);

    println!("Definitions      : {}", scene.definition_count);

    println!("Scene meshes     : {}", scene.meshes.len());

    println!("Scene objects    : {}", scene.objects.len());

    println!("Scene textures   : {}", scene.textures.len());

    println!();

    println!("Vertices         : {}", scene.total_vertices());

    println!("Indices          : {}", scene.total_indices());

    println!("Triangles        : {}", scene.total_triangles());

    println!("Material ranges  : {}", scene.total_material_ranges());

    println!("Decoded RGBA     : {} bytes", scene.total_rgba_bytes());

    println!();

    let zero_instances = scene
        .objects
        .iter()
        .filter(|o| zero_position(&o.position))
        .count();

    let identity_instances = scene
        .objects
        .iter()
        .filter(|o| identity_rotation(&o.rotation))
        .count();

    println!(
        "Zero positions   : {}/{}",
        zero_instances,
        scene.objects.len()
    );

    println!(
        "Identity rotation: {}/{}",
        identity_instances,
        scene.objects.len()
    );

    println!();

    println!("=== OBJECTS ===");

    for (i, object) in scene.objects.iter().enumerate() {
        let mesh = &scene.meshes[object.mesh_index];

        println!(
            "{i:2}: info={:2} \
             mesh={:2} \
             {:08X} \
             V={:3} T={:3}  {}",
            object.info_index,
            object.mesh_index,
            object.solid_hash,
            mesh.vertices.len(),
            mesh.indices.len() / 3,
            object.scenery_name,
        );
    }

    println!();

    let sidewalk = scene.texture(SIDEWALK).ok_or("sidewalk texture missing")?;

    let sidewalk_fnv = fnv1a64(&sidewalk.rgba);

    println!("Sidewalk FNV     : {:016X}", sidewalk_fnv);

    println!();

    let checks = scene.section_number == 526
        && scene.definition_count == 11
        && scene.meshes.len() == 11
        && scene.objects.len() == 11
        && scene.textures.len() == 16
        && scene.total_vertices() == 775
        && scene.total_indices() == 1761
        && scene.total_triangles() == 587
        && scene.total_material_ranges() == 27
        && scene.total_rgba_bytes() == 3_932_160
        && zero_instances == 11
        && identity_instances == 11
        && sidewalk_fnv == 0xFD5A30FBCC8DB438;

    println!("FULL SCENE REGRESSION: {}", checks);

    Ok(())
}
