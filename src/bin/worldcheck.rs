#[path = "../world.rs"]
mod world;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("Usage: worldcheck <E26-stream.bin>")?;

    let bytes = fs::read(&path)?;

    println!("NFSU2 WORLD CHECK");
    println!("=================");
    println!("File : {}", path);
    println!("Bytes: {}", bytes.len());
    println!();

    // E26 contains two scenery containers.
    // Container zero is the 11-def / 11-instance
    // section we've reconstructed in Blender.
    let s = world::inspect_section(&bytes, 0)?;

    println!("Section number      : {}", s.section_number);

    println!("Scenery definitions : {}", s.scenery_defs.len());

    println!("Scenery instances   : {}", s.instances.len());

    println!("Solid-list chunks   : {}", s.solid_list_count);

    println!("Local solid objects : {}", s.local_solids.len());

    println!(
        "Resolved solids     : {}/{}",
        s.resolved_count,
        s.scenery_defs.len()
    );

    println!("Resolved vertices   : {}", s.resolved_vertices);

    println!("Resolved triangles  : {}", s.resolved_triangles);

    println!("Instance indices OK : {}", s.instance_indices_sane);

    println!("Mesh checks OK      : {}", s.mesh_checks_sane);

    println!();
    println!("=== RESOLVED ===");

    for def in &s.scenery_defs {
        let solid = s.local_solids.iter().find(|x| x.hash == def.solid_hash);

        match solid {
            Some(x) => {
                println!(
                    "{:08X}  V={:3} T={:3} stride={:2} mats={:2}  {}",
                    x.hash, x.vertices, x.triangles, x.stride, x.materials, def.name
                );
            }

            None => {
                println!("{:08X}  MISSING  {}", def.solid_hash, def.name);
            }
        }
    }

    println!();
    println!("=== LOCAL BUT UNREFERENCED ===");

    if s.unreferenced_solids.is_empty() {
        println!("none");
    } else {
        for x in &s.unreferenced_solids {
            println!(
                "{:08X}  V={} T={}  {}",
                x.hash, x.vertices, x.triangles, x.name
            );
        }
    }

    Ok(())
}
