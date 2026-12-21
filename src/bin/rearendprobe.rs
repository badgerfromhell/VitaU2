//! The two things run 0029 left: which side the tailpipe is on, and what the
//! rear light panel is actually made of.
//!
//! The 240SX's rear lamp cluster is not one lens. The retail car has a red
//! brake and tail section, an amber indicator, a white reversing cutout and
//! panels between them. If the runtime paints all four the same colour the
//! shape is right and everything that makes it a tail light is missing, which
//! is what was reported.
//!
//! The exhaust is the one asymmetric thing on the car, which makes it the only
//! part that can show a lateral mirror. Everything else on a 240SX is
//! symmetric enough to hide one.
//!
//! Usage:
//!   rearendprobe <CAR dir> <GlobalB.lzc>

#![allow(dead_code)]

#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_suspension.rs"]
mod car_suspension;

use std::collections::BTreeMap;
use std::env;
use std::fs;

use gizmo_nfs::Grp;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: rearendprobe <CAR dir> <GlobalB.lzc>";
    let car_dir = args.next().ok_or(usage)?;
    let globalb_path = args.next().ok_or(usage)?;

    let geometry = fs::read(format!("{car_dir}/GEOMETRY.BIN"))?;
    let all_parts = gizmo_nfs::parse_geometry(&geometry)
        .map_err(|error| format!("geometry parse failed: {error}"))?;
    let selected = gizmo_nfs::select_stock_car(&all_parts);

    let bundle = gizmo_nfs::compression::decompress(&fs::read(&globalb_path)?)
        .map_err(|error| format!("GlobalB decompress failed: {error}"))?;
    let table = car_materials::parse_material_table(&bundle);
    let by_hash: BTreeMap<u32, &car_materials::CarMaterial> = table
        .iter()
        .map(|material| (material.hash, material))
        .collect();

    // Which way round is the car? Measure the whole body first, so the parts
    // can be read against its own middle rather than against an assumption.
    let mut body_min = f32::MAX;
    let mut body_max = f32::MIN;
    for part in &selected {
        if gizmo_nfs::group_of(&part.name) == Grp::Wheel {
            continue;
        }
        body_min = body_min.min(part.bbox_min[1]);
        body_max = body_max.max(part.bbox_max[1]);
    }
    println!("BODY LATERAL SPAN (y)");
    println!(
        "  {body_min:.3} to {body_max:.3}, middle {:.3}",
        (body_min + body_max) * 0.5
    );
    println!();

    println!("ASYMMETRIC PARTS - what a lateral mirror would show");
    println!(
        "  {:<38} {:>9} {:>9} {:>9}",
        "part", "y min", "y max", "y centre"
    );
    for part in &selected {
        let centre = (part.bbox_min[1] + part.bbox_max[1]) * 0.5;
        println!(
            "  {:<38} {:>9.3} {:>9.3} {:>9.3}  {}",
            part.name,
            part.bbox_min[1],
            part.bbox_max[1],
            centre,
            if centre > 0.0 { "+y" } else { "-y" }
        );
    }

    println!();
    println!("PART PLACEMENT - bbox is local until the transform is applied");
    for part in &selected {
        let centroid = gizmo_nfs::placement::part_centroid(part);
        let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
        let placed = gizmo_nfs::placement::place_point(&part.transform, centroid, apply);
        println!(
            "  {:<38} centroid y={:>8.3}  place={:<5} -> y={:>8.3}",
            part.name, centroid[1], apply, placed[1]
        );
    }

    // The muffler can be centred while the tip pokes out one side, so the
    // bounding box says nothing. Look at where the rear-most metal actually
    // is: x is forward, so the tip is the minimum x.
    println!();
    println!("WHERE THE TAILPIPE ACTUALLY IS");
    for part in &selected {
        if !part.name.to_ascii_uppercase().contains("EXHAUST") {
            continue;
        }
        let centroid = gizmo_nfs::placement::part_centroid(part);
        let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
        let placed: Vec<[f32; 3]> = part
            .positions
            .iter()
            .map(|position| gizmo_nfs::placement::place_point(&part.transform, *position, apply))
            .collect();
        let rear = placed.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        let front = placed.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        // The last tenth of the pipe, which is the tip.
        let cut = rear + (front - rear) * 0.10;
        let tip: Vec<&[f32; 3]> = placed.iter().filter(|p| p[0] <= cut).collect();
        let mean_y = tip.iter().map(|p| p[1]).sum::<f32>() / tip.len().max(1) as f32;
        let min_y = tip.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let max_y = tip.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        println!("  {} ({} vertices)", part.name, placed.len());
        println!(
            "    raw bbox   x {:.3}..{:.3}  y {:.3}..{:.3}  z {:.3}..{:.3}",
            part.bbox_min[0],
            part.bbox_max[0],
            part.bbox_min[1],
            part.bbox_max[1],
            part.bbox_min[2],
            part.bbox_max[2]
        );
        println!("    transform  {:?}", part.transform);
        println!("    should_place = {apply}");
        println!("    x from {rear:.3} (rear) to {front:.3} (front)");
        println!(
            "    tip: {} vertices, y from {min_y:.3} to {max_y:.3}, mean {mean_y:.3}  -> {}",
            tip.len(),
            if mean_y > 0.02 {
                "LEFT of centre (+y)"
            } else if mean_y < -0.02 {
                "RIGHT of centre (-y)"
            } else {
                "centred"
            }
        );
    }

    // No car's exhaust transform carries a translation, so the position is
    // not in the geometry at all. The car record is 0x890 bytes and only
    // 0x220 of it is accounted for; look for a triple that would seat a
    // tailpipe under the rear bumper.
    println!();
    println!("CAR RECORD - float triples that could be an attachment point");
    if let Some(record) = car_suspension::find_record(&bundle, "240SX") {
        println!("  record at 0x{record:X}, stride 0x890");
        let f = |at: usize| -> f32 {
            let b = &bundle[record + at..record + at + 4];
            f32::from_le_bytes([b[0], b[1], b[2], b[3]])
        };
        // A tailpipe sits behind the rear axle (x < -1.0), off the centreline
        // by less than half the body, and low (z under half a metre).
        for at in (0..0x890 - 12).step_by(4) {
            let (x, y, z) = (f(at), f(at + 4), f(at + 8));
            let plausible = (-2.6..-0.9).contains(&x)
                && y.abs() > 0.05
                && y.abs() < 0.95
                && (-0.4..0.8).contains(&z);
            if plausible {
                println!("  +0x{at:03X}  [{x:>8.3} {y:>8.3} {z:>8.3}]");
            }
        }
    } else {
        println!("  240SX record not found");
    }

    println!();
    println!("MOUNT POINTS - where the origin-modelled parts are meant to go");
    let mut mounts = 0usize;
    for part in &all_parts {
        if let gizmo_nfs::PartRole::MountPoint { name } = &part.role {
            mounts += 1;
            let t = &part.transform;
            println!(
                "  {:<34} name={:<22} translation [{:>7.3} {:>7.3} {:>7.3}]  verts={}",
                part.name,
                name,
                t[3][0],
                t[3][1],
                t[3][2],
                part.positions.len()
            );
        }
    }
    if mounts == 0 {
        println!(
            "  none in this geometry ({} parts scanned)",
            all_parts.len()
        );
    }

    println!();
    println!("PARTS THAT ASK TO BE PLACED - and what their transform offers");
    for part in &selected {
        let centroid = gizmo_nfs::placement::part_centroid(part);
        if !gizmo_nfs::placement::should_place(&part.transform, &centroid) {
            continue;
        }
        let t = &part.transform;
        let identity = t[0] == [1.0, 0.0, 0.0, 0.0]
            && t[1] == [0.0, 1.0, 0.0, 0.0]
            && t[2] == [0.0, 0.0, 1.0, 0.0]
            && t[3] == [0.0, 0.0, 0.0, 1.0];
        println!(
            "  {:<32} bbox x {:>7.3}..{:<7.3} y {:>7.3}..{:<7.3} z {:>7.3}..{:<7.3}  {}",
            part.name,
            part.bbox_min[0],
            part.bbox_max[0],
            part.bbox_min[1],
            part.bbox_max[1],
            part.bbox_min[2],
            part.bbox_max[2],
            if identity {
                "TRANSFORM IS IDENTITY - nothing places it"
            } else {
                "has a real transform"
            }
        );
    }

    println!();
    println!("MATERIAL_REFS vs THE PER-RUN HASH - which one finds a texture");
    {
        let bytes = fs::read(format!("{car_dir}/TEXTURES.BIN"))?;
        let directory = gizmo_nfs::Tpk::directory(&bytes).unwrap_or_default();
        let mut names = BTreeMap::new();
        for entry in &directory {
            if let Ok(texture) = gizmo_nfs::Tpk::decode_one(&bytes, entry) {
                names.insert(entry.hash.0, (texture.name, texture.width, texture.height));
            }
        }
        for part in &selected {
            let upper = part.name.to_ascii_uppercase();
            if !upper.contains("BRAKELIGHT") && !upper.contains("HEADLIGHT") {
                continue;
            }
            println!("  {}", part.name);
            print!("    material_refs:");
            for reference in &part.material_refs {
                match names.get(&reference.0) {
                    Some((name, w, h)) => print!("  0x{:08X}={name} {w}x{h}", reference.0),
                    None => print!("  0x{:08X}=-", reference.0),
                }
            }
            println!();
            print!("    per-run hash: ");
            for material in &part.materials {
                match names.get(&material.hash.0) {
                    Some((name, ..)) => print!("  0x{:08X}={name}", material.hash.0),
                    None => print!("  0x{:08X}=-", material.hash.0),
                }
            }
            println!();
        }
    }

    println!();
    println!("EVERY TEXTURE IN THE CAR PACK");
    {
        let bytes = fs::read(format!("{car_dir}/TEXTURES.BIN"))?;
        if let Ok(directory) = gizmo_nfs::Tpk::directory(&bytes) {
            for entry in directory.iter() {
                match gizmo_nfs::Tpk::decode_one(&bytes, entry) {
                    Ok(texture) => println!(
                        "  0x{:08X}  {:<34} {}x{}",
                        entry.hash.0, texture.name, texture.width, texture.height
                    ),
                    Err(error) => {
                        println!("  0x{:08X}  <did not decode: {error}>", entry.hash.0)
                    }
                }
            }
        }
    }
    println!();
    println!("DO THE LAMP TEXTURES EXIST IN THE CAR PACK?");
    let texture_bytes = fs::read(format!("{car_dir}/TEXTURES.BIN"))?;
    let present: Vec<u32> = gizmo_nfs::Tpk::directory(&texture_bytes)
        .map(|directory| directory.iter().map(|entry| entry.hash.0).collect())
        .unwrap_or_default();
    println!("  the pack holds {} textures", present.len());
    for part in &selected {
        let upper = part.name.to_ascii_uppercase();
        if !upper.contains("BRAKELIGHT") {
            continue;
        }
        for material in &part.materials {
            let hash = material.hash.0;
            println!(
                "    0x{hash:08X}  {}",
                if present.contains(&hash) {
                    "in the pack"
                } else {
                    "NOT in the pack"
                }
            );
        }
    }

    println!();
    println!("LAMP CLUSTERS: what each material run is");
    for part in &selected {
        let upper = part.name.to_ascii_uppercase();
        if !upper.contains("BRAKELIGHT") && !upper.contains("HEADLIGHT") {
            continue;
        }
        println!("  {} ({} material runs)", part.name, part.materials.len());
        for material in &part.materials {
            let shader = material.shader.0;
            let named = by_hash.get(&shader);
            let class = named
                .map(|found| found.class())
                .or_else(|| car_materials::untabled_class(shader));
            println!(
                "     texture 0x{:08X}  shader 0x{shader:08X}  {:<24} {:?}  indices={}",
                material.hash.0,
                named.map(|m| m.name.as_str()).unwrap_or("(not in table)"),
                class,
                material.index_count,
            );
            // Where this run physically sits, and what UVs it carries. Two
            // runs of one shader are either the two colours of one lens or
            // the left and right clusters, and the geometry settles which.
            {
                let end = material.index_offset + material.index_count;
                let mut y = (f32::MAX, f32::MIN);
                let mut z = (f32::MAX, f32::MIN);
                let mut u = (f32::MAX, f32::MIN);
                let mut v = (f32::MAX, f32::MIN);
                for index in part
                    .indices
                    .get(material.index_offset..end)
                    .unwrap_or_default()
                {
                    if let Some(p) = part.positions.get(*index as usize) {
                        y = (y.0.min(p[1]), y.1.max(p[1]));
                        z = (z.0.min(p[2]), z.1.max(p[2]));
                    }
                    if let Some(t) = part.uvs.get(*index as usize) {
                        u = (u.0.min(t[0]), u.1.max(t[0]));
                        v = (v.0.min(t[1]), v.1.max(t[1]));
                    }
                }
                println!(
                    "        sits at y {:.3}..{:.3}  z {:.3}..{:.3}   uv u {:.3}..{:.3} v {:.3}..{:.3}",
                    y.0, y.1, z.0, z.1, u.0, u.1, v.0, v.1
                );
            }

            // The run's own vertex colours. The lamp cluster's red, amber and
            // white are not in the name table and not in a texture, so if
            // they are anywhere they are here.
            let end = material.index_offset + material.index_count;
            let mut sum = [0u64; 4];
            let mut count = 0u64;
            let mut distinct = std::collections::BTreeSet::new();
            for index in part
                .indices
                .get(material.index_offset..end)
                .unwrap_or_default()
            {
                if let Some(colour) = part.colours.get(*index as usize) {
                    for channel in 0..4 {
                        sum[channel] += colour[channel] as u64;
                    }
                    count += 1;
                    distinct.insert(*colour);
                }
            }
            if count > 0 {
                let mean: Vec<u64> = sum.iter().map(|total| total / count).collect();
                println!(
                    "        vertex colour mean rgba {:?}  ({} distinct over {count} verts)",
                    mean,
                    distinct.len()
                );
                for colour in distinct.iter().take(4) {
                    println!("           {colour:?}");
                }
            } else {
                println!("        no vertex colours on this run");
            }
        }
    }
    Ok(())
}
