//! A region's panorama, its sections' visibility, and its preculler masks.
//!
//! Region G's hills and skyline are `TRN_PANARAMA_AIRPORT` (section 141,
//! record A41) and `TRN_PANARAMAB_01` (241, B41), each a ring or sheet some
//! 9 km across, mostly upward faces 200 m to 1.3 km up. On the device they
//! stood over the drift track as a sheet of hills (runs 0105 and 0107),
//! where the PC shows `PAN_Skyline` (199, A99) on the horizon.
//!
//! The answer is the region bundle's visible sections (`0x80034150`):
//! `0x34152` gives each drivable section's boundary polygon, `0x34153` the
//! sections drawn from inside it. From the test-track area (101) the
//! original draws 101, 121 (A21), 199 (A99), 2401 and 2501; 141 only from
//! the other area's sections, and 241 and 242 from none.
//!
//! Each placed instance also names a 128-byte preculler mask in its scenery
//! container's `0x34106` (`0x5D6570`: a set bit hides it from the view's
//! cell); every mask in Region G is empty.
//!
//! Usage:
//!   panoramaprobe <L4Rx.BUN> <STREAML4Rx.BUN> <name-substring> <x> <y> <z>
//!   panoramaprobe <L4Rx.BUN> <STREAML4Rx.BUN> --record <NAME>
//!   panoramaprobe <L4Rx.BUN> <STREAML4Rx.BUN> --visible
//!   panoramaprobe <L4Rx.BUN> <STREAML4Rx.BUN> --masks
//!   panoramaprobe <L4Rx.BUN> <STREAML4Rx.BUN> --at <x> <y>

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world.rs"]
mod world;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;

fn u16le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn f32le(bytes: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// A section number as the records name it: 141 is A41, 2501 Y1.
fn section_name(section: u32) -> String {
    if section >= 100 {
        let letter = (b'A' + (section / 100) as u8 - 1) as char;
        format!("{letter}{}", section % 100)
    } else {
        section.to_string()
    }
}

/// The chunks directly inside `bytes[start..end]`: id, payload start, size.
fn chunks(bytes: &[u8], start: usize, end: usize) -> Vec<(u32, usize, usize)> {
    let mut out = Vec::new();
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (u32le(bytes, at), u32le(bytes, at + 4)) else {
            break;
        };
        let size = size as usize;
        out.push((id, at + 8, size.min(end.saturating_sub(at + 8))));
        at += 8 + size;
    }
    out
}

/// `--visible`: the region bundle's boundaries (`0x34152`, each record a list
/// node, the section, the point count, the box, the centre and the points)
/// and visible lists (`0x34153`, 164 bytes each: a node, the section, a
/// count at +16 and the sections from +20).
fn visible(directory_bytes: &[u8]) {
    for (id, start, size) in chunks(directory_bytes, 0, directory_bytes.len()) {
        if id != 0x8003_4150 {
            continue;
        }
        for (child, at, length) in chunks(directory_bytes, start, start + size) {
            let body = &directory_bytes[at..at + length];
            match child {
                0x0003_4152 => {
                    println!("boundaries (0x34152):");
                    let mut q = 0;
                    while q + 36 <= body.len() {
                        let section = u16le(body, q + 8).unwrap_or(0) as u32;
                        let points = u16le(body, q + 10).unwrap_or(0) as usize;
                        let b: Vec<f32> =
                            (0..6).filter_map(|i| f32le(body, q + 12 + 4 * i)).collect();
                        println!(
                            "  {section:5} {:4}: {points:2} points, box ({:.0}, {:.0}) .. ({:.0}, {:.0})",
                            section_name(section),
                            b[0],
                            b[1],
                            b[2],
                            b[3]
                        );
                        q += 36 + 8 * points;
                    }
                }
                0x0003_4153 => {
                    println!("visible from each drivable section (0x34153):");
                    let mut q = 0;
                    while q + 20 <= body.len() {
                        let section = u16le(body, q + 8).unwrap_or(0) as u32;
                        let count = u32le(body, q + 16).unwrap_or(0) as usize;
                        let list: Vec<String> = (0..count.min(72))
                            .filter_map(|i| u16le(body, q + 20 + 2 * i))
                            .map(|seen| format!("{seen}({})", section_name(seen as u32)))
                            .collect();
                        println!(
                            "  {section:5} {:4}: {}",
                            section_name(section),
                            list.join(" ")
                        );
                        q += 164;
                    }
                }
                _ => {}
            }
        }
    }
}

/// Whether `point` is inside the polygon `points` (even-odd).
fn contains(points: &[[f32; 2]], point: [f32; 2]) -> bool {
    let mut inside = false;
    let mut j = points.len().wrapping_sub(1);
    for i in 0..points.len() {
        let (a, b) = (points[i], points[j]);
        if (a[1] > point[1]) != (b[1] > point[1])
            && point[0] < (b[0] - a[0]) * (point[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// `--at X Y`: the drivable sections whose boundary (`0x34152`) holds the
/// point, and what each lists as visible.
fn at(directory_bytes: &[u8], point: [f32; 2]) {
    for (id, start, size) in chunks(directory_bytes, 0, directory_bytes.len()) {
        if id != 0x8003_4150 {
            continue;
        }
        for (child, at, length) in chunks(directory_bytes, start, start + size) {
            if child != 0x0003_4152 {
                continue;
            }
            let body = &directory_bytes[at..at + length];
            let mut q = 0;
            while q + 36 <= body.len() {
                let section = u16le(body, q + 8).unwrap_or(0) as u32;
                let count = u16le(body, q + 10).unwrap_or(0) as usize;
                let points: Vec<[f32; 2]> = (0..count)
                    .map(|i| {
                        [
                            f32le(body, q + 36 + 8 * i).unwrap_or(0.0),
                            f32le(body, q + 40 + 8 * i).unwrap_or(0.0),
                        ]
                    })
                    .collect();
                if contains(&points, point) {
                    println!(
                        "  inside {section} ({}), {count} points",
                        section_name(section)
                    );
                }
                q += 36 + 8 * count;
            }
        }
    }
}

/// `--masks`: each scenery container's preculler masks (`0x34106`, 128 bytes
/// an index), with any bit set.
fn masks(directory: &track_streamer::TrackStreamer, stream: &[u8]) {
    let (mut total, mut with_bits) = (0usize, 0usize);
    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(stream) else {
            continue;
        };
        for (id, start, size) in chunks(bytes, 0, bytes.len()) {
            if id != 0x8003_4100 {
                continue;
            }
            for (child, at, length) in chunks(bytes, start, start + size) {
                if child != 0x0003_4106 {
                    continue;
                }
                for (index, mask) in bytes[at..at + length].chunks(128).enumerate() {
                    total += 1;
                    let set = mask.iter().map(|byte| byte.count_ones()).sum::<u32>();
                    if set > 0 {
                        with_bits += 1;
                        println!("  {} mask {index}: {set} of 1024 bits set", record.name);
                    }
                }
            }
        }
    }
    println!("{total} masks, {with_bits} with a bit set");
}

/// `--record NAME`: that record's placed objects by name, with their bounds.
fn record_objects(
    directory: &track_streamer::TrackStreamer,
    stream: &[u8],
    wanted: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    for record in directory
        .payload_records()
        .filter(|record| record.name == wanted)
    {
        let bytes = record.stream_slice(stream)?;
        let count = world::scenery_container_count(bytes)?;
        let mut by_name = BTreeMap::<String, (usize, [f32; 3], [f32; 3])>::new();
        for scenery in 0..count {
            let section = world::inspect_section(bytes, scenery)?;
            for placed in &section.instances {
                let name = section
                    .scenery_defs
                    .get(placed.info_index as usize)
                    .map_or_else(|| "?".to_string(), |def| def.name.clone());
                let entry = by_name
                    .entry(name)
                    .or_insert((0, [f32::MAX; 3], [f32::MIN; 3]));
                entry.0 += 1;
                for axis in 0..3 {
                    entry.1[axis] = entry.1[axis].min(placed.bounds_min[axis]);
                    entry.2[axis] = entry.2[axis].max(placed.bounds_max[axis]);
                }
            }
        }
        for (name, (count, low, high)) in &by_name {
            println!("{count:4}  {name:40}  {low:.0?} .. {high:.0?}");
        }
    }
    Ok(())
}

/// The scene's convention: rows are basis vectors, `point * R + T`.
fn place(point: [f32; 3], position: [f32; 3], rotation: [[f32; 3]; 3]) -> [f32; 3] {
    std::array::from_fn(|axis| {
        position[axis]
            + rotation[0][axis] * point[0]
            + rotation[1][axis] * point[1]
            + rotation[2][axis] * point[2]
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = "Usage: panoramaprobe <L4Rx.BUN> <STREAML4Rx.BUN> \
                 (<name-substring> <x> <y> <z> | --record <NAME> | --visible | --masks)";
    if args.len() < 3 {
        return Err(usage.into());
    }
    let directory_bytes = fs::read(&args[0])?;
    let stream = fs::read(&args[1])?;
    let directory = track_streamer::parse_track_streamer(&directory_bytes)?;
    match args[2].as_str() {
        "--visible" => {
            visible(&directory_bytes);
            return Ok(());
        }
        "--masks" => {
            masks(&directory, &stream);
            return Ok(());
        }
        "--at" => {
            let x: f32 = args.get(3).ok_or(usage)?.parse()?;
            let y: f32 = args.get(4).ok_or(usage)?.parse()?;
            at(&directory_bytes, [x, y]);
            return Ok(());
        }
        "--record" => return record_objects(&directory, &stream, args.get(3).ok_or(usage)?),
        _ => {}
    }
    if args.len() < 6 {
        return Err(usage.into());
    }
    let wanted = args[2].to_ascii_uppercase();
    let eye = [3, 4, 5].map(|i| args[i].parse::<f32>().unwrap_or(0.0));

    // Every texture the region's records carry, by hash.
    let mut textures = HashMap::new();
    for record in directory.payload_records() {
        let Ok(slice) = record.stream_slice(&stream) else {
            continue;
        };
        if let Ok(tpk) = world_tpk::parse_world_tpk(slice) {
            for entry in tpk.entries {
                textures.entry(entry.hash).or_insert(entry);
            }
        }
    }

    // Every solid of the name, wherever it is defined.
    let mut solids = Vec::new();
    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(slice) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(list) = world::inspect_solids(slice) else {
            continue;
        };
        for solid in list {
            if !solid.name.to_ascii_uppercase().contains(&wanted) {
                continue;
            }
            println!(
                "solid {:08X} {} in record {}: {} vertices, {} triangles",
                solid.hash, solid.name, record.name, solid.vertices, solid.triangles
            );
            for range in &solid.material_ranges {
                let name = textures.get(&range.texture_hash).map_or_else(
                    || "?".to_string(),
                    |entry| {
                        format!(
                            "{} {}x{} {:?} blend {} test {}",
                            entry.name,
                            entry.width,
                            entry.height,
                            entry.format,
                            entry.blend,
                            entry.alpha_test
                        )
                    },
                );
                println!("    material {:08X}: {name}", range.texture_hash);
            }
            solids.push(solid);
        }
    }

    // Every placed instance of them, measured from the point.
    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(count) = world::scenery_container_count(bytes) else {
            continue;
        };
        for scenery in 0..count {
            let Ok(section) = world::inspect_section(bytes, scenery) else {
                continue;
            };
            for (slot, placed) in section.instances.iter().enumerate() {
                let Some(def) = section.scenery_defs.get(placed.info_index as usize) else {
                    continue;
                };
                let Some(solid) = solids.iter().find(|solid| solid.hash == def.solid_hash) else {
                    continue;
                };
                println!();
                println!(
                    "instance {slot} of section {} (record {}): {} flags 0x{:04X} preculler {} position {:.2?}",
                    section.section_number,
                    record.name,
                    def.name,
                    placed.flags,
                    placed.preculler_index,
                    placed.position
                );
                let mut rings = BTreeMap::<i32, (usize, f32, f32)>::new();
                for vertex in &solid.vertex_data {
                    let [x, y, z] = vertex.position;
                    let ring = ((x * x + y * y).sqrt() / 500.0) as i32;
                    let entry = rings.entry(ring).or_insert((0, f32::MAX, f32::MIN));
                    entry.0 += 1;
                    entry.1 = entry.1.min(z);
                    entry.2 = entry.2.max(z);
                }
                println!("  about its own origin, by 500 m of radius: vertices, local z");
                for (ring, (count, low, high)) in &rings {
                    println!(
                        "    {:5}..{:5} m: {count:5}  {low:8.1} .. {high:8.1}",
                        ring * 500,
                        ring * 500 + 500
                    );
                }
                let points: Vec<[f32; 3]> = solid
                    .vertex_data
                    .iter()
                    .map(|vertex| place(vertex.position, placed.position, placed.rotation))
                    .collect();
                let mut bands = BTreeMap::<i32, (usize, f32, f32)>::new();
                for point in &points {
                    let distance =
                        ((point[0] - eye[0]).powi(2) + (point[1] - eye[1]).powi(2)).sqrt();
                    let entry =
                        bands
                            .entry((distance / 250.0) as i32)
                            .or_insert((0, f32::MAX, f32::MIN));
                    entry.0 += 1;
                    entry.1 = entry.1.min(point[2] - eye[2]);
                    entry.2 = entry.2.max(point[2] - eye[2]);
                }
                println!("  from the point, by 250 m of distance: vertices, height over it");
                for (band, (count, low, high)) in bands.iter().take(8) {
                    println!(
                        "    {:5}..{:5} m: {count:5}  {low:8.1} .. {high:8.1}",
                        band * 250,
                        band * 250 + 250
                    );
                }
            }
        }
    }
    Ok(())
}
