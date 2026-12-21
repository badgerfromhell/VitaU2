//! What is actually in the panorama and sky records, and what it would take to
//! draw them.
//!
//! The runtime discards both families: all three region builders test
//! `world_semantics::is_local_world_object` before anything else and skip
//! `PAN_*` and `SKYDOME`/`SKY_*` outright. That was a deliberate choice, and
//! this is what settles whether the choice is still the right one: whether the
//! geometry parses, whether its textures resolve, how much of it there is, and
//! where it sits relative to the driving.

#![allow(dead_code)]

#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world.rs"]
mod world;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_region.rs"]
mod world_region;
#[path = "../world_scene.rs"]
mod world_scene;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_topology.rs"]
mod world_topology;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::BTreeMap;
use std::env;
use std::fs;

const FIRST_PRIMARY: usize = 26;

#[derive(Default)]
struct Family {
    objects: usize,
    triangles: usize,
    materials: usize,
    missing_textures: usize,
    records: std::collections::BTreeSet<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra_path = args
        .next()
        .ok_or("Usage: skyprobe <L4RA.BUN> <STREAML4RA.BUN>")?;
    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let l4ra = fs::read(l4ra_path)?;
    let stream = fs::read(stream_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let y0 = directory
        .find_name("Y0")
        .ok_or("Y0 record missing")?
        .stream_slice(&stream)?
        .to_vec();
    let auxiliary_bytes = directory
        .records
        .iter()
        .take(FIRST_PRIMARY)
        .filter(|record| {
            record.name != "Y0" && (record.name.starts_with('X') || record.name.starts_with('Y'))
        })
        .map(|record| record.stream_slice(&stream).map(<[u8]>::to_vec))
        .collect::<Result<Vec<_>, _>>()?;
    let auxiliary_inputs = auxiliary_bytes
        .iter()
        .map(Vec::as_slice)
        .collect::<Vec<_>>();

    // Which records carry a collision container.
    //
    // `build_physics_triangles` is strict about its primary records and
    // tolerant about its supplemental ones, so a record with no collision at
    // all has to be on the supplemental side. The panorama records are exactly
    // that, and admitting them as primary is what produced
    // "collision chunk 0x80034130 not found" 41 times in run 0026 and then
    // stopped v43 booting.
    {
        const LAST_PRIMARY: usize = 280;
        let (mut primary_ok, mut primary_missing) = (0usize, Vec::new());
        let (mut backdrop_ok, mut backdrop_missing) = (0usize, 0usize);
        for record in directory.payload_records() {
            let Ok(bytes) = record.stream_slice(&stream) else {
                continue;
            };
            let has_collision = world_collision::parse_world_collision(bytes).is_ok();
            if record.index <= LAST_PRIMARY {
                if has_collision {
                    primary_ok += 1;
                } else {
                    primary_missing.push(record.name.clone());
                }
            } else if has_collision {
                backdrop_ok += 1;
            } else {
                backdrop_missing += 1;
            }
        }
        println!("COLLISION CONTAINER CENSUS");
        println!("==========================");
        println!("records 0..={LAST_PRIMARY} with collision   : {primary_ok}");
        println!(
            "records 0..={LAST_PRIMARY} without           : {} {:?}",
            primary_missing.len(),
            &primary_missing[..primary_missing.len().min(12)],
        );
        println!("records above {LAST_PRIMARY} with collision  : {backdrop_ok}");
        println!("records above {LAST_PRIMARY} without         : {backdrop_missing}");
        println!();
    }

    let mut families = BTreeMap::<&'static str, Family>::new();
    let mut by_object = BTreeMap::<String, (usize, usize)>::new();
    let mut extents: Option<[[f32; 3]; 2]> = None;
    let mut local_extents: Option<[[f32; 3]; 2]> = None;
    let mut textures_seen = BTreeMap::<String, usize>::new();
    let mut placements = Vec::<(String, [f32; 3], [[f32; 3]; 2], [f32; 3], [f32; 3])>::new();
    let (mut gate_flags, mut gate_event, mut gate_family, mut survived) = (0usize, 0, 0, 0);
    let mut by_record = BTreeMap::<(String, usize), usize>::new();

    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream).map(<[u8]>::to_vec) else {
            continue;
        };
        let Ok(count) = world::scenery_container_count(&bytes) else {
            continue;
        };
        let inputs = (0..count)
            .map(|index| (bytes.as_slice(), index))
            .collect::<Vec<_>>();
        let Ok(region) = world_region::build_world_region_allowing_missing_textures(
            &inputs,
            &y0,
            &auxiliary_inputs,
        ) else {
            continue;
        };

        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                let family = match world_semantics::object_family(&object.scenery_name) {
                    world_semantics::ObjectFamily::Panorama => "PAN panorama",
                    world_semantics::ObjectFamily::Sky => "sky",
                    _ => {
                        // Track where the ordinary world sits, so the sky's
                        // placement can be compared against something.
                        let bounds = local_extents.get_or_insert([[f32::MAX; 3], [f32::MIN; 3]]);
                        for axis in 0..3 {
                            bounds[0][axis] = bounds[0][axis].min(object.position[axis]);
                            bounds[1][axis] = bounds[1][axis].max(object.position[axis]);
                        }
                        continue;
                    }
                };

                // Exactly the gates the region builders apply, so this says
                // which one is keeping the horizon off the screen.
                if !world::scenery_visible_in_free_roam(object.flags) {
                    gate_flags += 1;
                    continue;
                }
                if world_semantics::is_race_event_object(&object.scenery_name) {
                    gate_event += 1;
                    continue;
                }
                if !world_semantics::is_drawable_backdrop(&object.scenery_name) {
                    gate_family += 1;
                    continue;
                }
                survived += 1;
                *by_record
                    .entry((
                        format!("{} idx {}", record.name, record.index),
                        section_index,
                    ))
                    .or_insert(0usize) += 1;

                let triangles = mesh.indices.len() / 3;
                let entry = families.entry(family).or_default();
                entry.objects += 1;
                entry.triangles += triangles;
                entry.materials += mesh.materials.len();
                entry.records.insert(record.name.clone());
                for material in &mesh.materials {
                    match region.texture_for_section(section_index, material.texture_hash) {
                        Some(texture) => {
                            *textures_seen.entry(texture.name.clone()).or_default() += 1
                        }
                        None => {
                            entry.missing_textures += 1;
                            println!(
                                "  UNRESOLVED {:08X} on {} in record {}",
                                material.texture_hash, object.scenery_name, record.name
                            );
                        }
                    }
                }

                let row = by_object.entry(object.scenery_name.clone()).or_default();
                row.0 += 1;
                row.1 += triangles;

                let bounds = extents.get_or_insert([[f32::MAX; 3], [f32::MIN; 3]]);
                for axis in 0..3 {
                    bounds[0][axis] = bounds[0][axis].min(object.position[axis]);
                    bounds[1][axis] = bounds[1][axis].max(object.position[axis]);
                }

                // The instance origin is not where the geometry is. Place every
                // vertex the way the region builder would and report that.
                let mut placed = [[f32::MAX; 3], [f32::MIN; 3]];
                for vertex in &mesh.vertices {
                    let p = world_scene::transform_scene_position(
                        vertex.position,
                        object.position,
                        object.rotation,
                    );
                    for axis in 0..3 {
                        placed[0][axis] = placed[0][axis].min(p[axis]);
                        placed[1][axis] = placed[1][axis].max(p[axis]);
                    }
                }
                if mesh.vertices.len() > 32 {
                    placements.push((
                        object.scenery_name.clone(),
                        object.position,
                        placed,
                        object.bounds_min,
                        object.bounds_max,
                    ));
                }
            }
        }
    }

    println!(
        "GATES: {gate_flags} dropped by free-roam flags, {gate_event} by the event test,          {gate_family} by the family test, {survived} survive"
    );
    println!("surviving backdrops by record and section index:");
    for ((name, section), count) in &by_record {
        println!("  {name:<6} section {section:>2}  {count} objects");
    }
    println!();
    println!("WHAT IS IN THE SKY AND PANORAMA RECORDS");
    println!("=======================================");
    for (family, row) in &families {
        println!(
            "{family:<14} {:>6} objects  {:>8} triangles  {:>6} materials  \
             {:>5} unresolved textures  across {} records",
            row.objects,
            row.triangles,
            row.materials,
            row.missing_textures,
            row.records.len(),
        );
    }
    if families.is_empty() {
        println!("  nothing parsed at all");
    }

    println!();
    println!("Largest by triangle count:");
    let mut rows = by_object.into_iter().collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    for (name, (instances, triangles)) in rows.iter().take(20) {
        println!("  {triangles:>7} tri  {instances:>4} placements  {name}");
    }

    println!();
    if let Some([min, max]) = extents {
        println!(
            "Sky and panorama instances span x {:.0}..{:.0}  y {:.0}..{:.0}  z {:.0}..{:.0}",
            min[0], max[0], min[1], max[1], min[2], max[2]
        );
    }
    if let Some([min, max]) = local_extents {
        println!(
            "The driveable world spans   x {:.0}..{:.0}  y {:.0}..{:.0}  z {:.0}..{:.0}",
            min[0], max[0], min[1], max[1], min[2], max[2]
        );
    }

    println!();
    println!("Where the geometry actually lands once placed:");
    println!(
        "  {:<26} {:>22}  {:>26}",
        "object", "instance origin z", "placed z span"
    );
    placements.sort_by(|a, b| a.2[0][2].total_cmp(&b.2[0][2]));
    for (name, origin, placed, bmin, bmax) in placements.iter().take(14) {
        println!(
            "  {name:<26} {:>22.1}  {:>12.1} .. {:<12.1}  (record bounds z {:.1}..{:.1})",
            origin[2], placed[0][2], placed[1][2], bmin[2], bmax[2]
        );
    }
    // The low group all carry a  marker in the name. Count them apart.
    let (parked, live): (Vec<_>, Vec<_>) = placements
        .iter()
        .partition(|p| p.0.to_ascii_uppercase().contains("_Z"));
    for (label, group) in [("_Z named", &parked), ("everything else", &live)] {
        if group.is_empty() {
            continue;
        }
        let lo = group.iter().map(|p| p.2[0][2]).fold(f32::MAX, f32::min);
        let hi = group.iter().map(|p| p.2[1][2]).fold(f32::MIN, f32::max);
        println!(
            "  {label:<16} {:>3} objects, placed z {lo:.0} .. {hi:.0}",
            group.len()
        );
    }
    if let Some(lowest) = placements
        .iter()
        .map(|p| p.2[0][2])
        .fold(None, |a: Option<f32>, v| Some(a.map_or(v, |a| a.min(v))))
    {
        let highest = placements
            .iter()
            .map(|p| p.2[1][2])
            .fold(f32::MIN, f32::max);
        println!("  ALL placed panorama geometry spans z {lowest:.1} .. {highest:.1}");
    }

    println!();
    println!(
        "Distinct textures bound by this geometry: {}",
        textures_seen.len()
    );
    let mut textures = textures_seen.into_iter().collect::<Vec<_>>();
    textures.sort_by(|a, b| b.1.cmp(&a.1));
    for (name, uses) in textures.iter().take(14) {
        println!("  {uses:>5} bindings  {name}");
    }

    Ok(())
}
