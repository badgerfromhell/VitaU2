//! What a shop set's materials carry that the original's lighting and floor
//! reflection read (item 65's rooms): for each drawn solid, each material
//! run's texture (its pack name, size, format and the blend, test and sort
//! bytes of its info record), the texture's alpha (a P8 palette's, a block
//! format's decoded texels), and the vertex colour and alpha of the faces
//! that wear it.
//!
//! The original draws every solid through `0x5C5930`, which with the road
//! reflection on gives each world material `IDI_WORLDREFLECT_FX`:
//! `rgb = 2 t0 v0 + t1 (t0.a v0.a)`, `t1` the mirrored room (`0x4A7330`'s
//! second pass, view 4). So the floor's, and everything else's, reflectivity
//! is the texture's alpha times the vertex's: this probe prints both.
//!
//! Usage: shoplightprobe <FRONTEND/PLATFORMS/PaintShop01.BIN> [--faces <TEXTURE_NAME>] [<GLOBALB.BUN> ...]
//!
//! With `--faces`, each face of the materials that wear that texture is
//! printed: its three positions and vertex colours.

#![allow(dead_code)]

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::BTreeMap;

use world_tpk::WorldTexFormat;

/// The pack's whole info record of a texture, `+0x44..+0x7C`, as the pack
/// holds it: the probe's evidence for which bytes are flags.
fn info_records(bytes: &[u8]) -> BTreeMap<u32, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![(0usize, bytes.len())];
    while let Some((start, end)) = stack.pop() {
        let mut at = start;
        while at + 8 <= end {
            let id = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            if at + 8 + size > end {
                break;
            }
            if id == 0x3331_0004 {
                for record in bytes[at + 8..at + 8 + size].chunks_exact(0x7C) {
                    let hash = u32::from_le_bytes(record[0x24..0x28].try_into().unwrap());
                    out.entry(hash).or_insert_with(|| record.to_vec());
                }
            } else if id & 0x8000_0000 != 0 && size > 0 {
                stack.push((at + 8, at + 8 + size));
            }
            at += 8 + size;
        }
    }
    out
}

fn stats(values: impl Iterator<Item = u8>) -> String {
    let (mut low, mut high, mut sum, mut count) = (255u8, 0u8, 0u64, 0u64);
    for value in values {
        low = low.min(value);
        high = high.max(value);
        sum += u64::from(value);
        count += 1;
    }
    if count == 0 {
        return "-".into();
    }
    format!("{low}..{high} mean {:.0}", sum as f64 / count as f64)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: shoplightprobe <FRONTEND/PLATFORMS/<name>.BIN> [--faces NAME] [GLOBALB.BUN ...]");
        std::process::exit(2);
    };
    let bytes = std::fs::read(&path).expect("the set");
    let mut faces_of = None::<String>;
    let mut extra: Vec<Vec<u8>> = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--faces" {
            faces_of = args.next().map(|name| name.to_ascii_uppercase());
        } else if let Ok(pack) = std::fs::read(&arg) {
            extra.push(pack);
        }
    }
    let parts = gizmo_nfs::parse_geometry(&bytes).expect("the set's solids");
    let mut packs: Vec<&[u8]> = vec![&bytes];
    packs.extend(extra.iter().map(Vec::as_slice));
    let tpks: Vec<_> = packs
        .iter()
        .map(|pack| (*pack, world_tpk::parse_world_tpk(pack).ok()))
        .collect();
    let infos: Vec<_> = packs.iter().map(|pack| info_records(pack)).collect();
    for part in &parts {
        println!(
            "== {} verts {} indices {} materials {} colour layout {}",
            part.name,
            part.positions.len(),
            part.indices.len(),
            part.materials.len(),
            if part.normals.iter().any(|n| *n != [0.0; 3]) {
                "36 (normals)"
            } else {
                "24"
            },
        );
        for (index, material) in part.materials.iter().enumerate() {
            let end = material.index_offset + material.index_count;
            let run = &part.indices[material.index_offset..end];
            let mut vertices: Vec<usize> = run.iter().map(|&i| i as usize).collect();
            vertices.sort_unstable();
            vertices.dedup();
            let colour = |channel: usize| {
                vertices
                    .iter()
                    .filter_map(|&v| part.colours.get(v))
                    .map(move |c| c[channel])
            };
            let mut low = [f32::MAX; 3];
            let mut high = [f32::MIN; 3];
            for &v in &vertices {
                for axis in 0..3 {
                    low[axis] = low[axis].min(part.positions[v][axis]);
                    high[axis] = high[axis].max(part.positions[v][axis]);
                }
            }
            let uv_low = vertices.iter().fold([f32::MAX; 2], |acc, &v| {
                let uv = part.uvs.get(v).copied().unwrap_or([0.0; 2]);
                [acc[0].min(uv[0]), acc[1].min(uv[1])]
            });
            let uv_high = vertices.iter().fold([f32::MIN; 2], |acc, &v| {
                let uv = part.uvs.get(v).copied().unwrap_or([0.0; 2]);
                [acc[0].max(uv[0]), acc[1].max(uv[1])]
            });
            println!(
                "  [{index}] tex {:08X} shader {:08X} tris {} box {:.1?}..{:.1?} uv {:.2?}..{:.2?}",
                material.hash.0,
                material.shader.0,
                run.len() / 3,
                low,
                high,
                uv_low,
                uv_high,
            );
            println!(
                "      vertex colour r {} g {} b {} a {}",
                stats(colour(0)),
                stats(colour(1)),
                stats(colour(2)),
                stats(colour(3)),
            );
            let mut found = false;
            for ((pack, tpk), info) in tpks.iter().zip(&infos) {
                let Some(tpk) = tpk else { continue };
                let Some(entry) = tpk.entry(material.hash.0) else {
                    continue;
                };
                found = true;
                let record = info.get(&material.hash.0);
                let tail = record.map_or(String::new(), |r| {
                    r[0x44..0x7C]
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                });
                println!(
                    "      '{}' {}x{} {} blend {} test {} scroll {} info[0x44..]: {tail}",
                    entry.name,
                    entry.width,
                    entry.height,
                    match entry.format {
                        WorldTexFormat::P8 => "P8".to_string(),
                        other => other.name(),
                    },
                    entry.blend,
                    entry.alpha_test,
                    entry.scroll_kind,
                );
                if let Ok(texture) = world_texture_decode::decode_world_texture(pack, tpk, entry) {
                    let alpha = if let Some(paletted) = &texture.paletted {
                        let used: Vec<u8> = {
                            let mut seen = [false; 256];
                            for &i in paletted
                                .indices
                                .iter()
                                .take(usize::from(texture.width) * usize::from(texture.height))
                            {
                                seen[usize::from(i)] = true;
                            }
                            (0..256)
                                .filter(|&i| seen[i])
                                .map(|i| paletted.palette_rgba[i * 4 + 3])
                                .collect()
                        };
                        format!(
                            "P8 palette alpha (used entries {}) {} reflectivity {}",
                            used.len(),
                            stats(used.iter().copied()),
                            paletted
                                .reflectivity
                                .as_ref()
                                .map_or("none".to_string(), |r| stats(r.iter().copied())),
                        )
                    } else {
                        format!(
                            "texel alpha {}",
                            stats(texture.rgba.chunks_exact(4).map(|t| t[3]))
                        )
                    };
                    let mean = |channel: usize| {
                        let rgba = texture.rgba_for_upload().unwrap_or_default();
                        let n = (rgba.len() / 4).max(1) as f64;
                        rgba.chunks_exact(4)
                            .map(|t| f64::from(t[channel]))
                            .sum::<f64>()
                            / n
                    };
                    println!(
                        "      {alpha}; mean rgb ({:.0} {:.0} {:.0})",
                        mean(0),
                        mean(1),
                        mean(2),
                    );
                }
                break;
            }
            if !found {
                println!("      (texture not in the given packs)");
            }
            let named = tpks
                .iter()
                .find_map(|(_, tpk)| tpk.as_ref()?.entry(material.hash.0))
                .map(|entry| entry.name.to_ascii_uppercase());
            if let (Some(want), Some(name)) = (&faces_of, named) {
                if name == *want {
                    for tri in run.chunks_exact(3) {
                        let at = |k: usize| tri[k] as usize;
                        println!(
                            "      face {:.2?} {:.2?} {:.2?} colours {:?} {:?} {:?}",
                            part.positions[at(0)],
                            part.positions[at(1)],
                            part.positions[at(2)],
                            part.colours.get(at(0)),
                            part.colours.get(at(1)),
                            part.colours.get(at(2)),
                        );
                    }
                }
            }
        }
    }
}
