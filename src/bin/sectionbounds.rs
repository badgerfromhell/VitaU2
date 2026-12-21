#[path = "../world.rs"]
mod world;

use std::collections::HashSet;
use std::env;
use std::fs;

fn nearly(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0001
}

fn zero_position(p: &[f32; 3]) -> bool {
    nearly(p[0], 0.0) && nearly(p[1], 0.0) && nearly(p[2], 0.0)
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

fn add_point(min: &mut [f32; 3], max: &mut [f32; 3], p: [f32; 3]) {
    for axis in 0..3 {
        min[axis] = min[axis].min(p[axis]);

        max[axis] = max[axis].max(p[axis]);
    }
}

fn print_box(title: &str, min: [f32; 3], max: [f32; 3]) {
    println!("{title}");

    println!("  min : {:10.3} {:10.3} {:10.3}", min[0], min[1], min[2]);

    println!("  max : {:10.3} {:10.3} {:10.3}", max[0], max[1], max[2]);

    println!(
        "  size: {:10.3} {:10.3} {:10.3}",
        max[0] - min[0],
        max[1] - min[1],
        max[2] - min[2]
    );
}

fn inspect(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = fs::read(path)?;

    let section = world::inspect_section(&bytes, 0)?;

    println!();
    println!("============================================================");
    println!("FILE: {path}");
    println!("SECTION: {}", section.section_number);
    println!("============================================================");

    println!(
        "defs={} instances={} resolved={}/{} vertices={} triangles={}",
        section.scenery_defs.len(),
        section.instances.len(),
        section.resolved_count,
        section.scenery_defs.len(),
        section.resolved_vertices,
        section.resolved_triangles,
    );

    let zero_instances = section
        .instances
        .iter()
        .filter(|x| zero_position(&x.position))
        .count();

    let identity_instances = section
        .instances
        .iter()
        .filter(|x| identity_rotation(&x.rotation))
        .count();

    println!(
        "zero positions    : {}/{}",
        zero_instances,
        section.instances.len()
    );

    println!(
        "identity rotations: {}/{}",
        identity_instances,
        section.instances.len()
    );

    println!();

    let mut all_min = [f32::INFINITY; 3];

    let mut all_max = [f32::NEG_INFINITY; 3];

    let mut road_min = [f32::INFINITY; 3];

    let mut road_max = [f32::NEG_INFINITY; 3];

    let mut have_road = false;

    let mut seen = HashSet::<u32>::new();

    for def in &section.scenery_defs {
        if !seen.insert(def.solid_hash) {
            continue;
        }

        let solid = section
            .local_solids
            .iter()
            .find(|s| s.hash == def.solid_hash)
            .ok_or_else(|| format!("missing solid {:08X}", def.solid_hash))?;

        let upper = solid.name.to_ascii_uppercase();

        let is_road = upper.contains("ROAD");

        let mut mesh_min = [f32::INFINITY; 3];

        let mut mesh_max = [f32::NEG_INFINITY; 3];

        for v in &solid.vertex_data {
            add_point(&mut mesh_min, &mut mesh_max, v.position);

            add_point(&mut all_min, &mut all_max, v.position);

            if is_road {
                have_road = true;

                add_point(&mut road_min, &mut road_max, v.position);
            }
        }

        if is_road {
            println!(
                "ROAD {:08X} {:3}V {:3}T  {}",
                solid.hash, solid.vertices, solid.triangles, solid.name
            );

            println!(
                "     min {:9.3} {:9.3} {:9.3}",
                mesh_min[0], mesh_min[1], mesh_min[2]
            );

            println!(
                "     max {:9.3} {:9.3} {:9.3}",
                mesh_max[0], mesh_max[1], mesh_max[2]
            );
        }
    }

    println!();

    print_box("ALL RESOLVED GEOMETRY", all_min, all_max);

    if have_road {
        println!();

        print_box("ROAD GEOMETRY ONLY", road_min, road_max);
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths: Vec<String> = env::args().skip(1).collect();

    if paths.is_empty() {
        return Err("Usage: sectionbounds <section.bin> [section.bin ...]".into());
    }

    for path in paths {
        inspect(&path)?;
    }

    Ok(())
}
