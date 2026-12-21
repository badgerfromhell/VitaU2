//! Does the original NFSU2 world data mark emissive/animated surfaces?
//!
//! The Vita runtime currently decides what glows by substring-matching asset
//! names ("SIGN", "NEON", "GLOW", "WINDOW", a catch-all on "LIGHT"). That
//! misclassifies ordinary billboards, shop signs and building windows as
//! additive lights, which is the source of the reported render artifacts.
//!
//! This probe answers whether the game's own files carry that information.
//! It walks every solid in every streamed record, dumps the complete 60-byte
//! material record rather than the five fields the runtime parses, and
//! correlates each field against texture names that are known-emissive by
//! convention (`SFX_`, `GLOW`, `NEON`, `FLARE`, `CORONA`, `ANM_`) versus
//! ordinary road and architecture names (`RDP_`, `ARC_`, `TRN_`).
//!
//! A field whose value separates those two populations is the authored
//! emission flag. If no field separates them, name matching is all the data
//! supports and the current lighting implementation should be removed rather
//! than tuned.
//!
//! Usage:
//!   materialprobe <L4RA.BUN> <STREAML4RA.BUN> [max-records]

#[path = "../track_streamer.rs"]
mod track_streamer;

use std::collections::BTreeMap;
use std::env;
use std::fs;

const MATERIAL_STRIDE: usize = 60;

fn u32le(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
}

fn u16le(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes(b.try_into().unwrap()))
}

#[derive(Clone, Copy)]
struct Chunk {
    id: u32,
    at: usize,
    size: usize,
}

fn chunks(data: &[u8], start: usize, len: usize) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut p = start;
    let end = (start + len).min(data.len());
    while p + 8 <= end {
        let Some(id) = u32le(data, p) else { break };
        let Some(size) = u32le(data, p + 4) else {
            break;
        };
        let size = size as usize;
        if p + 8 + size > end {
            break;
        }
        out.push(Chunk {
            id,
            at: p + 8,
            size,
        });
        p += 8 + size;
    }
    out
}

/// Textures the community naming convention marks as light effects.
fn is_effect_name(name: &str) -> bool {
    const NEEDLES: [&str; 8] = [
        "SFX_", "GLOW", "FLARE", "CORONA", "NEON", "ANM_", "LIGHT", "BEAM",
    ];
    NEEDLES.iter().any(|n| name.contains(n))
}

/// Textures that are unambiguously ordinary surfaces.
fn is_plain_name(name: &str) -> bool {
    const PREFIXES: [&str; 4] = ["RDP_", "ARC_", "TRN_", "XW_"];
    PREFIXES.iter().any(|p| name.starts_with(p)) && !is_effect_name(name)
}

#[derive(Default)]
struct FieldStats {
    /// value -> (effect-name count, plain-name count, other count)
    values: BTreeMap<u32, (usize, usize, usize)>,
}

impl FieldStats {
    fn observe(&mut self, value: u32, class: u8) {
        let slot = self.values.entry(value).or_default();
        match class {
            0 => slot.0 += 1,
            1 => slot.1 += 1,
            _ => slot.2 += 1,
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra = args
        .next()
        .ok_or("Usage: materialprobe <L4RA.BUN> <STREAML4RA.BUN> [max-records]")?;
    let stream_path = args
        .next()
        .ok_or("Usage: materialprobe <L4RA.BUN> <STREAML4RA.BUN> [max-records]")?;
    let limit: usize = args
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);

    let directory_bytes = fs::read(&l4ra)?;
    let stream_bytes = fs::read(&stream_path)?;
    let directory = track_streamer::parse_track_streamer(&directory_bytes)?;

    // Texture hash -> name, gathered from every TPK directory encountered so
    // material fields can be correlated against the texture they bind.
    let mut texture_names: BTreeMap<u32, String> = BTreeMap::new();
    // Offset within the 60-byte record -> observed values.
    let mut fields: BTreeMap<usize, FieldStats> = BTreeMap::new();
    let mut materials_seen = 0usize;
    let mut records_walked = 0usize;
    let mut solids_walked = 0usize;

    // Pass 1: collect texture names from TPK directories (0x00033310 entries
    // inside 0x80033100 texture packs).
    for index in 0..directory.records.len().min(limit) {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(payload) = record.stream_slice(&stream_bytes) else {
            continue;
        };
        collect_texture_names(payload, 0, payload.len(), &mut texture_names, 0);
    }

    // Pass 2: walk solids and dump material records.
    for index in 0..directory.records.len().min(limit) {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(payload) = record.stream_slice(&stream_bytes) else {
            continue;
        };
        records_walked += 1;
        walk_solids(
            payload,
            0,
            payload.len(),
            0,
            &texture_names,
            &mut fields,
            &mut materials_seen,
            &mut solids_walked,
        );
    }

    println!("NFSU2 WORLD MATERIAL PROBE");
    println!("==========================");
    println!("Directory records walked : {records_walked}");
    println!("Solids walked            : {solids_walked}");
    println!("Material records         : {materials_seen}");
    println!("Texture names known      : {}", texture_names.len());
    println!();

    println!("Per-field value distribution across the 60-byte material record.");
    println!("'effect' = texture name contains SFX_/GLOW/FLARE/CORONA/NEON/ANM_/LIGHT/BEAM");
    println!("'plain'  = texture name starts RDP_/ARC_/TRN_/XW_ and is not an effect name");
    println!();
    println!(
        "{:>6}  {:>8}  {:>12}  {:>10}  {:>10}  {:>10}   {}",
        "offset", "distinct", "value", "effect", "plain", "other", "verdict"
    );

    for (offset, stats) in &fields {
        let distinct = stats.values.len();
        // A field that never varies carries no information.
        if distinct <= 1 {
            println!(
                "{:>6}  {:>8}  {:>12}  {:>10}  {:>10}  {:>10}   constant",
                format!("+0x{offset:02X}"),
                distinct,
                stats
                    .values
                    .keys()
                    .next()
                    .map(|v| format!("0x{v:08X}"))
                    .unwrap_or_default(),
                "",
                "",
                ""
            );
            continue;
        }
        // Too many distinct values to be a flag field (offsets, sizes, hashes).
        if distinct > 64 {
            println!(
                "{:>6}  {:>8}  {:>12}  {:>10}  {:>10}  {:>10}   high-cardinality, not a flag",
                format!("+0x{offset:02X}"),
                distinct,
                "",
                "",
                "",
                ""
            );
            continue;
        }

        let mut rows: Vec<(&u32, &(usize, usize, usize))> = stats.values.iter().collect();
        rows.sort_by_key(|(_, counts)| std::cmp::Reverse(counts.0 + counts.1 + counts.2));
        for (value, (effect, plain, other)) in rows.iter().take(12) {
            let verdict = separation_verdict(*effect, *plain);
            println!(
                "{:>6}  {:>8}  {:>12}  {:>10}  {:>10}  {:>10}   {}",
                format!("+0x{offset:02X}"),
                distinct,
                format!("0x{value:08X}"),
                effect,
                plain,
                other,
                verdict
            );
        }
        println!();
    }

    Ok(())
}

/// Labels how cleanly one field value separates effect textures from plain
/// ones. A value carried almost exclusively by one population is a candidate
/// authored flag.
fn separation_verdict(effect: usize, plain: usize) -> &'static str {
    let total = effect + plain;
    if total < 20 {
        return "too few samples";
    }
    let effect_share = effect as f64 / total as f64;
    if effect_share >= 0.90 {
        "*** EFFECT-ONLY ***"
    } else if effect_share <= 0.02 {
        "plain-only"
    } else if effect_share >= 0.60 {
        "effect-leaning"
    } else {
        "mixed, no signal"
    }
}

fn collect_texture_names(
    data: &[u8],
    start: usize,
    len: usize,
    out: &mut BTreeMap<u32, String>,
    depth: u32,
) {
    if depth > 6 {
        return;
    }
    for chunk in chunks(data, start, len) {
        match chunk.id {
            // TPK info table: 0x7C-byte records, name at +0x0C (0x18 bytes),
            // texture hash at +0x24. Layout taken from world_tpk.rs, which is
            // the validated parser.
            0x3331_0004 => {
                let mut p = chunk.at;
                while p + 0x7C <= chunk.at + chunk.size {
                    if let Some(hash) = u32le(data, p + 0x24) {
                        if let Some(raw) = data.get(p + 0x0C..p + 0x0C + 0x18) {
                            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                            let name = String::from_utf8_lossy(&raw[..end])
                                .trim()
                                .to_ascii_uppercase();
                            if !name.is_empty() {
                                out.entry(hash).or_insert(name);
                            }
                        }
                    }
                    p += 0x7C;
                }
            }
            id if id & 0x8000_0000 != 0
                || matches!(id, 0xB330_0000 | 0xB331_0000 | 0xB332_0000) =>
            {
                collect_texture_names(data, chunk.at, chunk.size, out, depth + 1)
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_solids(
    data: &[u8],
    start: usize,
    len: usize,
    depth: u32,
    texture_names: &BTreeMap<u32, String>,
    fields: &mut BTreeMap<usize, FieldStats>,
    materials_seen: &mut usize,
    solids_walked: &mut usize,
) {
    if depth > 6 {
        return;
    }
    for chunk in chunks(data, start, len) {
        if chunk.id == 0x8013_4010 {
            *solids_walked += 1;
            dump_solid_materials(data, chunk, texture_names, fields, materials_seen);
        }
        if chunk.id & 0x8000_0000 != 0 {
            walk_solids(
                data,
                chunk.at,
                chunk.size,
                depth + 1,
                texture_names,
                fields,
                materials_seen,
                solids_walked,
            );
        }
    }
}

fn dump_solid_materials(
    data: &[u8],
    solid: Chunk,
    texture_names: &BTreeMap<u32, String>,
    fields: &mut BTreeMap<usize, FieldStats>,
    materials_seen: &mut usize,
) {
    let children = chunks(data, solid.at, solid.size);

    // 0x00134012 is the solid's texture-reference table: material records
    // index into it rather than naming a texture directly.
    let mut texture_refs: Vec<u32> = Vec::new();
    for child in &children {
        if child.id == 0x0013_4012 {
            let mut p = child.at;
            while p + 4 <= child.at + child.size {
                if let Some(hash) = u32le(data, p) {
                    texture_refs.push(hash);
                }
                p += 8;
            }
        }
    }

    for platform in children.iter().filter(|c| c.id == 0x8013_4100) {
        for mesh in chunks(data, platform.at, platform.size) {
            // 0x00134B02 holds the material ranges.
            if mesh.id != 0x0013_4B02 {
                continue;
            }
            // world.rs aligns the material array to 16 bytes inside the
            // chunk payload before striding. Skipping that shifts every field
            // by 8 bytes and truncates the record tail.
            let aligned = (mesh.at + 0x0F) & !0x0F;
            let end = mesh.at + mesh.size;
            if aligned >= end {
                continue;
            }
            let count = (end - aligned) / MATERIAL_STRIDE;
            for i in 0..count {
                let base = aligned + i * MATERIAL_STRIDE;
                if base + MATERIAL_STRIDE > data.len() {
                    break;
                }
                *materials_seen += 1;

                let texture_index = u32le(data, base + 0x1C).unwrap_or(0) as usize;
                let name = texture_refs
                    .get(texture_index)
                    .and_then(|hash| texture_names.get(hash))
                    .map(String::as_str)
                    .unwrap_or("");
                let class = if name.is_empty() {
                    2
                } else if is_effect_name(name) {
                    0
                } else if is_plain_name(name) {
                    1
                } else {
                    2
                };

                // Every u32-aligned slot, plus the u16 halves, so a 16-bit
                // flag field packed beside another value is still visible.
                let mut offset = 0;
                while offset + 4 <= MATERIAL_STRIDE {
                    if let Some(value) = u32le(data, base + offset) {
                        fields.entry(offset).or_default().observe(value, class);
                    }
                    offset += 4;
                }
                for half in [0x20usize, 0x22, 0x38, 0x3A, 0x28, 0x2A] {
                    if let Some(value) = u16le(data, base + half) {
                        fields
                            .entry(0x100 | half)
                            .or_default()
                            .observe(value as u32, class);
                    }
                }
            }
        }
    }
}
