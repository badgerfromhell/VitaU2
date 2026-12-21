#[path = "../world.rs"]
mod world;

use std::collections::HashSet;
use std::env;
use std::fs;

const ROAD_R0: u32 = 0x0E3F4072;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("Usage: worldmeshcheck <E26-stream.bin>")?;

    let bytes = fs::read(&path)?;

    let section = world::inspect_section(&bytes, 0)?;

    let resolved: Vec<_> = section
        .scenery_defs
        .iter()
        .map(|def| {
            section
                .local_solids
                .iter()
                .find(|s| s.hash == def.solid_hash)
                .expect("resolved solid vanished")
        })
        .collect();

    let actual_vertices: usize = resolved.iter().map(|s| s.vertex_data.len()).sum();

    let actual_indices: usize = resolved.iter().map(|s| s.index_data.len()).sum();

    let material_ranges: usize = resolved.iter().map(|s| s.material_ranges.len()).sum();

    let unique_textures: HashSet<u32> = resolved
        .iter()
        .flat_map(|s| s.material_ranges.iter().map(|m| m.texture_hash))
        .collect();

    println!("NFSU2 WORLD MESH CHECK");
    println!("======================");
    println!();

    println!("Section         : {}", section.section_number);

    println!("Resolved meshes : {}", resolved.len());

    println!("Actual vertices : {}", actual_vertices);

    println!("Actual indices  : {}", actual_indices);

    println!("Actual triangles: {}", actual_indices / 3);

    println!("Material ranges : {}", material_ranges);

    println!("Unique textures : {}", unique_textures.len());

    println!();

    let road = section
        .local_solids
        .iter()
        .find(|s| s.hash == ROAD_R0)
        .ok_or("RoadA R0 missing")?;

    let mut min = [f32::INFINITY; 3];

    let mut max = [f32::NEG_INFINITY; 3];

    for v in &road.vertex_data {
        for axis in 0..3 {
            min[axis] = min[axis].min(v.position[axis]);

            max[axis] = max[axis].max(v.position[axis]);
        }
    }

    println!("=== ROADA R0 ===");

    println!("Name     : {}", road.name);

    println!("Hash     : {:08X}", road.hash);

    println!("Vertices : {}", road.vertex_data.len());

    println!("Indices  : {}", road.index_data.len());

    println!("Triangles: {}", road.index_data.len() / 3);

    println!("Materials: {}", road.material_ranges.len());

    println!("BBox min : {:.3}, {:.3}, {:.3}", min[0], min[1], min[2]);

    println!("BBox max : {:.3}, {:.3}, {:.3}", max[0], max[1], max[2]);

    println!();
    println!("Materials:");

    for (i, m) in road.material_ranges.iter().enumerate() {
        println!(
            "  M{i}: tex={:08X} offset={} count={} tris={}",
            m.texture_hash,
            m.index_offset,
            m.index_count,
            m.index_count / 3,
        );
    }

    println!();

    let checks = resolved.len() == 11
        && actual_vertices == 775
        && actual_indices == 1761
        && actual_indices / 3 == 587
        && material_ranges == 27
        && unique_textures.len() == 16
        && road.vertex_data.len() == 185
        && road.index_data.len() == 444
        && road.material_ranges.len() == 5;

    println!("Regression check: {}", checks);

    Ok(())
}
