//! The dyno's roller model (N8 of `tools/research-next/NEXT.md`,
//! `n8_roller_asset.json`): `XO_DYNOROLLERA_1A_01` (`0xE48A7361`, string
//! `0x79DC1C`), the solid the four rollers are drawn with, and its texture
//! `ARC_METALROLLER_VC` (`0xB53E1F6F`), both read from `STREAML4RG.BUN` where
//! the section `A21` (stream record 6) holds them. Two small reads of the
//! original's file: the solid's 2,712 bytes and the texture's 10,912-byte
//! chain, no cook.
//!
//! The solid has 74 vertices at 24 bytes and 68 triangles in one material;
//! its flags (`0x16`) give it no lighting (`0x488EC0` reads the mesh's bit
//! `0x40` as 0, `0x61D44D` queues it unlit), so it is drawn as the GPS
//! arrow is: its vertex colour (`0x414141`) doubled over the texture. The
//! cylinder is 2.47 m along model y and 0.52 m across (the header's `max.X`,
//! 0.26, is the radius `0x56D080` reads).

use crate::region_geometry::SourceTri;
use crate::world::{self, SolidSummary};

/// The solid's hash and its texture's.
pub const SOLID_HASH: u32 = 0xE48A_7361;
pub const TEXTURE_HASH: u32 = 0xB53E_1F6F;
/// Where the original keeps them in `STREAML4RG.BUN`.
pub const SOLID_OFFSET: u64 = 7_635_920;
/// The `0x80134010` chunk's eight bytes and its 2,704.
pub const SOLID_BYTES: usize = 2_712;
pub const TEXTURE_OFFSET: u64 = 5_933_824;
/// The texture's DXT1 chain of eight levels from 128 by 128.
pub const TEXTURE_BYTES: usize = 10_912;
pub const TEXTURE_SIDE: usize = 128;

/// The roller as the runtime draws it.
pub struct Asset {
    pub name: String,
    pub triangles: Vec<SourceTri>,
    /// The vertex colour the draw doubles (RGB).
    pub tint: [u8; 3],
    pub vertices: usize,
    /// The texture's top level, RGBA.
    pub rgba: Vec<u8>,
}

fn read_range(path: &str, offset: u64, bytes: usize) -> Result<Vec<u8>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = crate::vita_stream::open(path)?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|e| format!("{path}: {e}"))?;
    let mut out = vec![0u8; bytes];
    file.read_exact(&mut out)
        .map_err(|e| format!("{path} at {offset}: {e}"))?;
    Ok(out)
}

/// The roller out of `STREAML4RG.BUN` at `path`.
pub fn read(path: &str) -> Result<Asset, String> {
    let solid = read_range(path, SOLID_OFFSET, SOLID_BYTES)?;
    let chain = read_range(path, TEXTURE_OFFSET, TEXTURE_BYTES)?;
    parse(&solid, &chain)
}

/// The roller out of its solid's chunk and the texture's chain.
pub fn parse(solid: &[u8], chain: &[u8]) -> Result<Asset, String> {
    // The solid is one `0x80134010` among a list's, and the world's parser
    // aligns by where a chunk lies in its file (to 16 for the header, to
    // 128 for the vertices): the solid is laid at the same place modulo 128
    // that the stream has it, after an empty chunk, in a list of its own.
    let mut list = Vec::with_capacity(solid.len() + 96);
    list.extend_from_slice(&0u32.to_le_bytes());
    list.extend_from_slice(&((SOLID_OFFSET % 128 - 16) as u32).to_le_bytes());
    list.resize(SOLID_OFFSET as usize % 128 - 8, 0);
    list.extend_from_slice(&0x8013_4000u32.to_le_bytes());
    list.extend_from_slice(&(solid.len() as u32).to_le_bytes());
    list.extend_from_slice(solid);
    let solids = world::inspect_solids(&list).map_err(|e| e.to_string())?;
    let part: &SolidSummary = solids
        .iter()
        .find(|part| part.hash == SOLID_HASH)
        .ok_or_else(|| format!("no solid {SOLID_HASH:08X}"))?;
    let top = chain
        .get(..TEXTURE_SIDE * TEXTURE_SIDE / 2)
        .ok_or("the texture's chain is short")?;
    let rgba = gizmo_nfs::texture::dxt::decode_dxt1(top, TEXTURE_SIDE, TEXTURE_SIDE);
    if rgba.len() != TEXTURE_SIDE * TEXTURE_SIDE * 4 {
        return Err("the texture did not decode".to_string());
    }
    let mut sums = ([0u64; 3], 0u64);
    let mut triangles = Vec::new();
    for material in &part.material_ranges {
        let end = material.index_offset + material.index_count;
        let Some(run) = part.index_data.get(material.index_offset..end) else {
            continue;
        };
        for tri in run.chunks_exact(3) {
            let vertex = |k: usize| part.vertex_data.get(usize::from(tri[k]));
            let (Some(a), Some(b), Some(c)) = (vertex(0), vertex(1), vertex(2)) else {
                continue;
            };
            let corners = [a, b, c];
            let colours = corners.map(|v| v.colour & 0x00FF_FFFF);
            for colour in colours {
                sums.0[0] += u64::from((colour >> 16) & 0xFF);
                sums.0[1] += u64::from((colour >> 8) & 0xFF);
                sums.0[2] += u64::from(colour & 0xFF);
                sums.1 += 1;
            }
            triangles.push(SourceTri {
                tint: 0x00FF_FFFF,
                light: crate::world_lights::face_light(colours),
                vertex_light: colours,
                p: corners.map(|v| v.position),
                uv: corners.map(|v| v.uv),
                texture: Some(0),
                base_color: [128, 128, 128],
                car_surface: None,
                preserve_alpha: false,
                alpha_mode: 0,
                backdrop: false,
                drive_surface: false,
                drive_surface_priority: 0,
                body_collision: false,
                body_one_sided: false,
                body_ledge_departure: false,
                collision_source: 0,
                original_collision: false,
                route_partition: false,
                prop: None,
                anim_part: None,
                barrier: 0,
                lod: 0,
                section: 0,
                precull: crate::region_geometry::NO_PRECULL,
                cube_hidden: false,
            });
        }
    }
    let count = sums.1.max(1);
    Ok(Asset {
        name: part.name.clone(),
        vertices: part.vertices,
        tint: sums.0.map(|total| (total / count) as u8),
        triangles,
        rgba,
    })
}
