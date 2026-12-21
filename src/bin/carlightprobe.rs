//! What the original's car lighting reads, out of the data: each stock
//! material run's shader parameters and draw flags, the car's stored
//! normals, and the lamp records the harmonic gathers (items 40 and 16).
//!
//! `0x5C5930` hands each run's dword at `+0x38` to `0x5BD4A0` as its flags:
//! `0x100` binds the environment map, and with it `0x80` clear the diffuse
//! and specular are zeroed. `0x4893A0` takes a lamp record's type at `+4`,
//! its enable byte at `+7`, colour `+0xC`, position `+0x10`, outer radius
//! `+0x1C`, intensity `+0x2C` and inner radius `+0x30`.
//!
//! Usage:
//!   carlightprobe <GEOMETRY.BIN> <GlobalB.lzc> [STREAML4RA.BUN]

#[allow(dead_code)]
#[path = "../car_markers.rs"]
mod car_markers;
#[allow(dead_code)]
#[path = "../car_materials.rs"]
mod car_materials;
#[allow(dead_code)]
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[allow(dead_code)]
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;

const CHUNK_SOLID: u32 = 0x8013_4010;
const CHUNK_SOLID_HEADER: u32 = 0x0013_4011;
const CHUNK_SOLID_SHADERS: u32 = 0x0013_4013;
const CHUNK_MATERIALS: u32 = 0x0013_4B02;
const CHUNK_LAMPS: u32 = 0x0013_5003;
const RUN_STRIDE: usize = 60;
const LAMP_STRIDE: usize = 0x60;

fn u32le(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32le(data: &[u8], at: usize) -> Option<f32> {
    u32le(data, at).map(f32::from_bits)
}

/// Every chunk under `start..end` as `(id, payload, size)`, depth first.
fn chunks(data: &[u8], start: usize, end: usize, depth: u32, out: &mut Vec<(u32, usize, usize)>) {
    if depth > 8 {
        return;
    }
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (u32le(data, at), u32le(data, at + 4)) else {
            return;
        };
        let size = size as usize;
        let payload = at + 8;
        if payload + size > end {
            return;
        }
        out.push((id, payload, size));
        if id & 0x8000_0000 != 0 {
            chunks(data, payload, payload + size, depth + 1, out);
        }
        at = payload + size;
    }
}

/// One solid's name and, per run, its shader hash, index count and flags.
struct SolidRuns {
    name: String,
    runs: Vec<(u32, usize, u32)>,
    /// Per run, the texture hash out of `0x00134012` at the run's `+0x1C`.
    textures: Vec<u32>,
}

const CHUNK_SOLID_TEXTURES: u32 = 0x0013_4012;

fn solid_runs(geometry: &[u8]) -> Vec<SolidRuns> {
    let mut all = Vec::new();
    chunks(geometry, 0, geometry.len(), 0, &mut all);
    let mut solids = Vec::new();
    for (index, &(id, payload, size)) in all.iter().enumerate() {
        if id != CHUNK_SOLID {
            continue;
        }
        let end = payload + size;
        let inside = all[index + 1..]
            .iter()
            .take_while(|(_, at, _)| *at < end)
            .copied()
            .collect::<Vec<_>>();
        let find = |wanted: u32| inside.iter().find(|(id, ..)| *id == wanted).copied();
        let Some((_, header, _)) = find(CHUNK_SOLID_HEADER) else {
            continue;
        };
        let h = (header + 0xF) & !0xF;
        let name_bytes = geometry.get(h + 0xA4..h + 0xA4 + 0x1C).unwrap_or(&[]);
        let name_end = name_bytes
            .iter()
            .position(|b| *b == 0)
            .unwrap_or(name_bytes.len());
        let name = String::from_utf8_lossy(&name_bytes[..name_end]).to_string();
        let shaders = find(CHUNK_SOLID_SHADERS)
            .map(|(_, at, size)| {
                (0..size / 8)
                    .map(|i| u32le(geometry, at + i * 8).unwrap_or(0))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let texture_list = find(CHUNK_SOLID_TEXTURES)
            .map(|(_, at, size)| {
                (0..size / 8)
                    .map(|i| u32le(geometry, at + i * 8).unwrap_or(0))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let Some((_, runs_at, runs_size)) = find(CHUNK_MATERIALS) else {
            continue;
        };
        let count = runs_size / RUN_STRIDE;
        let start = runs_at + runs_size - count * RUN_STRIDE;
        let runs = (0..count)
            .map(|i| {
                let base = start + i * RUN_STRIDE;
                let indices = u32le(geometry, base + 0xC).unwrap_or(0) as usize;
                let shader_index = u32le(geometry, base + 0x20).unwrap_or(0) as usize;
                let flags = u32le(geometry, base + 0x38).unwrap_or(0);
                let shader = shaders.get(shader_index).copied().unwrap_or(0);
                (shader, indices, flags)
            })
            .collect();
        let textures = (0..count)
            .map(|i| {
                let index = u32le(geometry, start + i * RUN_STRIDE + 0x1C).unwrap_or(0) as usize;
                texture_list.get(index).copied().unwrap_or(0)
            })
            .collect();
        solids.push(SolidRuns {
            name,
            runs,
            textures,
        });
    }
    solids
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 {
        eprintln!("Usage: carlightprobe <GEOMETRY.BIN> <GlobalB.lzc> [STREAML4RA.BUN]");
        std::process::exit(1);
    }
    let geometry = fs::read(&args[0]).expect("geometry");
    let globalb_raw = fs::read(&args[1]).expect("GlobalB");
    let globalb = gizmo_nfs::compression::decompress(&globalb_raw).expect("GlobalB decompress");
    let materials = car_materials::parse_material_table(&globalb)
        .into_iter()
        .map(|material| (material.hash, material))
        .collect::<BTreeMap<_, _>>();

    let parts = gizmo_nfs::parse_geometry(&geometry).expect("geometry parse");
    let stock = gizmo_nfs::select_stock_car(&parts);
    let stock_names = stock
        .iter()
        .map(|part| part.name.clone())
        .collect::<BTreeSet<_>>();

    // What each stock run's texture is and where it lives: the car's own
    // pack, `GLOBALB.BUN`'s, or nowhere (a runtime texture such as the skin).
    let car_pack = std::path::Path::new(&args[0])
        .with_file_name("TEXTURES.BIN")
        .to_string_lossy()
        .to_string();
    let car_textures = fs::read(&car_pack).unwrap_or_default();
    let car_hashes = gizmo_nfs::Tpk::directory(&car_textures)
        .map(|entries| {
            entries
                .iter()
                .map(|entry| entry.hash.0)
                .collect::<BTreeSet<_>>()
        })
        .unwrap_or_default();
    let mut names = BTreeMap::<u32, String>::new();
    for source in [&globalb[..], &geometry[..]] {
        let mut at = 0;
        while at < source.len() {
            let end = source[at..]
                .iter()
                .position(|b| !(0x20..0x7F).contains(b))
                .map_or(source.len(), |n| at + n);
            if end - at >= 3 {
                let text = String::from_utf8_lossy(&source[at..end]).to_string();
                names
                    .entry(car_materials::bstring_hash(&text))
                    .or_insert(text);
            }
            at = end + 1;
        }
    }
    let in_globalb = |hash: u32| {
        let bytes = hash.to_le_bytes();
        globalb.windows(4).any(|window| window == bytes)
    };
    // The global textures the runs bind, and `WINDOW`, whose alpha the
    // glass takes: each one's mean colour.
    let bundle = std::path::Path::new(&args[1])
        .with_file_name("GLOBALB.BUN")
        .to_string_lossy()
        .to_string();
    let bundle = fs::read(&bundle).unwrap_or_default();
    let mut packs = Vec::new();
    let mut at = 0usize;
    while at + 8 <= bundle.len() {
        let id = u32le(&bundle, at).unwrap_or(0);
        let size = u32le(&bundle, at + 4).unwrap_or(0) as usize;
        if at + 8 + size > bundle.len() {
            break;
        }
        if id == 0xB330_0000 {
            packs.push(bundle[at..at + 8 + size].to_vec());
        }
        at += 8 + size;
    }
    let packs = packs
        .into_iter()
        .filter_map(|bytes| {
            world_tpk::parse_world_tpk(&bytes)
                .ok()
                .map(|tpk| (bytes, tpk))
        })
        .collect::<Vec<_>>();
    println!(
        "GLOBALB TEXTURE PACKS: {}, {} textures",
        packs.len(),
        packs
            .iter()
            .map(|(_, tpk)| tpk.entries.len())
            .sum::<usize>()
    );
    for name in [
        "WINDOW",
        "CARBOTTOM",
        "CHROME",
        "REAR_DEFROSTER",
        "BRAKE_STYLE00",
        "DRIVER",
        "HEADLIGHTFLAREINNER",
        "HEADLIGHTFLAREOUTER",
        "HEADLIGHTGLOW",
    ] {
        let hash = car_materials::bstring_hash(name);
        let Some((bytes, tpk, entry)) = packs
            .iter()
            .find_map(|(bytes, tpk)| tpk.entry(hash).map(|entry| (bytes, tpk, entry)))
        else {
            println!("  {name}: not in a GLOBALB pack");
            continue;
        };
        match world_texture_decode::decode_world_texture(bytes, tpk, entry) {
            Ok(texture) => {
                let pixels = texture.rgba.len() / 4;
                let mut sum = [0u64; 4];
                for pixel in texture.rgba.chunks_exact(4) {
                    for k in 0..4 {
                        sum[k] += u64::from(pixel[k]);
                    }
                }
                let mean = sum.map(|value| value / pixels.max(1) as u64);
                println!(
                    "  {name}: {}x{} mean RGBA {:?}",
                    texture.width, texture.height, mean
                );
            }
            Err(error) => println!("  {name}: decode failed: {error}"),
        }
    }
    println!();

    println!("STOCK RUNS BY MATERIAL AND TEXTURE (triangles)");
    let mut by_texture = BTreeMap::<(u32, u32), usize>::new();
    for solid in solid_runs(&geometry) {
        if !stock_names.contains(&solid.name) {
            continue;
        }
        for ((shader, indices, _), texture) in solid.runs.iter().zip(&solid.textures) {
            *by_texture.entry((*shader, *texture)).or_default() += indices / 3;
        }
    }
    for ((shader, texture), triangles) in &by_texture {
        let material = materials
            .get(shader)
            .map(|material| material.name.clone())
            .unwrap_or_else(|| format!("{shader:08X}"));
        let name = names
            .get(texture)
            .cloned()
            .unwrap_or_else(|| "?".to_string());
        let place = if car_hashes.contains(texture) {
            "car pack"
        } else if in_globalb(*texture) {
            "GLOBALB"
        } else {
            "nowhere"
        };
        println!("  {material:<18} {texture:08X} {name:<32} {place:<8} {triangles:>5}");
    }
    println!();

    // The lamp markers `0x6204D0` turns into the car's flares.
    println!("LAMP MARKERS (stock solids starred)");
    for marker in car_markers::parse_markers(&geometry) {
        let name = [
            "LEFT_HEADLIGHT",
            "RIGHT_HEADLIGHT",
            "CENTRE_HEADLIGHT",
            "LEFT_BRAKELIGHT",
            "RIGHT_BRAKELIGHT",
            "CENTRE_BRAKELIGHT",
        ]
        .into_iter()
        .find(|name| car_materials::bstring_hash(name) == marker.hash);
        let Some(name) = name else {
            continue;
        };
        let stock = if stock_names.contains(&marker.solid) {
            "*"
        } else {
            " "
        };
        println!(
            "  {stock} {:<30} {name:<18} at {:.3?} facing {:.3?}",
            marker.solid,
            marker.position(),
            marker.exit_direction()
        );
    }
    println!();

    // The runs of the stock parts, with their flags, by material.
    println!("STOCK RUNS BY MATERIAL (shader hash, name, flags -> triangles)");
    let mut by_material = BTreeMap::<(u32, u32), usize>::new();
    for solid in solid_runs(&geometry) {
        if !stock_names.contains(&solid.name) {
            continue;
        }
        for (shader, indices, flags) in solid.runs {
            *by_material.entry((shader, flags)).or_default() += indices / 3;
        }
    }
    let mut used = BTreeSet::new();
    for ((shader, flags), triangles) in &by_material {
        let name = materials
            .get(shader)
            .map(|material| material.name.as_str())
            .unwrap_or("(not in the table)");
        println!("  {shader:08X} {name:<18} flags {flags:08X}  {triangles:>5} triangles");
        used.insert(*shader);
    }

    println!();
    println!("SHADER PARAMETERS (0x5BD4A0)");
    for shader in &used {
        let Some(material) = materials.get(shader) else {
            continue;
        };
        let s = material.shader();
        println!("  {} ({:08X})", material.name, shader);
        println!("    lanes {:?}", material.params);
        println!(
            "    diffuse min {:.3?} range {:.3?}",
            s.diffuse_min, s.diffuse_range
        );
        println!(
            "    specular min {:.3?} range {:.3?} power {:.2}",
            s.specular_min, s.specular_range, s.specular_power
        );
        println!(
            "    envmap min {:.3?} range {:.3?} power {:.2}",
            s.envmap_min, s.envmap_range, s.envmap_power
        );
    }
    for name in [
        "METPAINTSILVER",
        "METPAINTBLUE",
        "METPAINTRED",
        "METPAINTBLACK",
    ] {
        let hash = car_materials::bstring_hash(name);
        if let Some(material) = materials.get(&hash) {
            let s = material.shader();
            println!(
                "  {name}: diffuse min {:.3?} range {:.3?}",
                s.diffuse_min, s.diffuse_range
            );
        }
    }

    // The stored normals, and how many distinct vertices the stock car has.
    println!();
    let mut vertices = 0usize;
    let mut distinct = 0usize;
    let mut zero_normals = 0usize;
    let mut off_unit = 0usize;
    for part in &stock {
        let mut seen = BTreeSet::new();
        for &index in &part.indices {
            vertices += 1;
            seen.insert(index);
        }
        distinct += seen.len();
        for index in seen {
            let n = part
                .normals
                .get(index as usize)
                .copied()
                .unwrap_or([0.0; 3]);
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if length < 1e-3 {
                zero_normals += 1;
            } else if (length - 1.0).abs() > 0.02 {
                off_unit += 1;
            }
        }
    }
    println!(
        "STOCK VERTICES: {vertices} drawn, {distinct} distinct; normals zero {zero_normals}, \
         off unit length {off_unit}"
    );

    // The lamps the harmonic gathers.
    let Some(stream) = args.get(2) else {
        return;
    };
    let stream = fs::read(stream).expect("stream bundle");
    let mut all = Vec::new();
    chunks(&stream, 0, stream.len(), 0, &mut all);
    let mut kinds = BTreeMap::<[u8; 4], usize>::new();
    let mut intensity = BTreeMap::<u32, usize>::new();
    let mut radii = BTreeMap::<(u32, u32), usize>::new();
    let mut colours = BTreeMap::<u32, usize>::new();
    let mut total = 0usize;
    for (id, payload, size) in all {
        if id != CHUNK_LAMPS || size <= 8 {
            continue;
        }
        let base = payload + 8;
        for index in 0..(size - 8) / LAMP_STRIDE {
            let at = base + index * LAMP_STRIDE;
            let kind = [
                stream[at + 4],
                stream[at + 5],
                stream[at + 6],
                stream[at + 7],
            ];
            total += 1;
            *kinds.entry(kind).or_default() += 1;
            let value = f32le(&stream, at + 0x2C).unwrap_or(f32::NAN);
            *intensity.entry(value.to_bits()).or_default() += 1;
            let outer = f32le(&stream, at + 0x1C).unwrap_or(f32::NAN);
            let inner = f32le(&stream, at + 0x30).unwrap_or(f32::NAN);
            *radii.entry((inner.to_bits(), outer.to_bits())).or_default() += 1;
            *colours
                .entry(u32le(&stream, at + 0xC).unwrap_or(0))
                .or_default() += 1;
            if outer >= 1000.0 {
                println!(
                    "GLOBAL LIGHT: kind {kind:02X?} colour {:08X} at ({:.0}, {:.0}, {:.0}) \
                     inner {inner} outer {outer} intensity {value}",
                    u32le(&stream, at + 0xC).unwrap_or(0),
                    f32le(&stream, at + 0x10).unwrap_or(0.0),
                    f32le(&stream, at + 0x14).unwrap_or(0.0),
                    f32le(&stream, at + 0x18).unwrap_or(0.0),
                );
            }
        }
    }
    println!("LAMPS: {total}");
    for (kind, count) in &kinds {
        println!("  type/sub/+6/enable {kind:02X?}: {count}");
    }
    for (bits, count) in &intensity {
        println!("  intensity {}: {count}", f32::from_bits(*bits));
    }
    for ((inner, outer), count) in &radii {
        println!(
            "  inner {} outer {}: {count}",
            f32::from_bits(*inner),
            f32::from_bits(*outer)
        );
    }
    for (colour, count) in &colours {
        println!("  colour {colour:08X}: {count}");
    }
}
