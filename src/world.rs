use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;

const CHUNK_SOLID_LIST: u32 = 0x8013_4000;
const CHUNK_SOLID: u32 = 0x8013_4010;
const CHUNK_SOLID_HEADER: u32 = 0x0013_4011;
const CHUNK_SOLID_TEXTURES: u32 = 0x0013_4012;

const CHUNK_PLATFORM: u32 = 0x8013_4100;
const CHUNK_MESH_DESC: u32 = 0x0013_4900;
const CHUNK_VERTEX_BUFFER: u32 = 0x0013_4B01;
const CHUNK_MATERIALS: u32 = 0x0013_4B02;
const CHUNK_INDICES: u32 = 0x0013_4B03;

const CHUNK_SCENERY: u32 = 0x8003_4100;
const CHUNK_SCENERY_HEADER: u32 = 0x0003_4101;
const CHUNK_SCENERY_INFO: u32 = 0x0003_4102;
const CHUNK_SCENERY_INSTANCES: u32 = 0x0003_4103;
/// The preculler's masks, 128 bytes each (item 155, `0x5D6570`).
const CHUNK_SCENERY_MASKS: u32 = 0x0003_4106;

#[derive(Debug)]
pub struct WorldError(String);

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for WorldError {}

type Result<T> = std::result::Result<T, WorldError>;

fn err(message: impl Into<String>) -> WorldError {
    WorldError(message.into())
}

#[derive(Debug, Clone, Copy)]
struct Chunk {
    offset: usize,
    id: u32,
    payload: usize,
    size: usize,
}

impl Chunk {
    fn end(self) -> usize {
        self.payload + self.size
    }
}

#[derive(Debug, Clone)]
pub struct SceneryDef {
    pub name: String,
    /// `+0x20`: the high slot (`runtime+0x30`), the mesh this runtime draws.
    pub solid_hash: u32,
    /// `+0x24`, `+0x28`: the normal and the reflection slots (`+0x34`,
    /// `+0x38`; N64): the main view's mesh below World Detail 2 or under
    /// the high score, and the reflections'.
    pub normal_hash: u32,
    pub reflection_hash: u32,
    pub radius: f32,
    pub hierarchy_key: u32,
}

#[derive(Debug, Clone)]
pub struct SceneryInstance {
    pub info_index: u16,
    pub flags: u16,
    pub preculler_index: i32,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub position: [f32; 3],
    pub rotation: [[f32; 3]; 3],
}

pub fn scenery_visible_in_free_roam(flags: u16) -> bool {
    // A census of the original L4RA stream maps this
    // bit exclusively to the three TrackBarrier models.
    flags & 0x0200 == 0
}

/// Whether the original's player view draws a placed instance at all
/// (item 50). `0x4888A0` builds every view's cull mask with `0x10` and the
/// two player views' with `0x02` as well, and `0x5D6570` skips an instance
/// when `mask & (flags ^ 0x60)` is non-zero; only the prop pool ever clears
/// `0x10` on a placed instance. So the race start/finish graphics, the shop
/// beams, the spotlights, three street posts and the traffic lights and
/// banners the reflections alone draw are never seen, and an animated part's
/// static copy is drawn by world animation instead (item 31), which the cook
/// asks about before this. The test takes the flags' low byte alone (`(byte)
/// flags ^ 0x60`), so `0x0200`, the track barriers' bit, hides nothing: a
/// race's barriers draw once its switch clears their `0x10` (runs 0140 and
/// 0155, "flying blind"), and twelve of Bayview's player barriers that carry
/// `0x0200` without `0x10` draw in free roam.
pub fn original_player_view_draws(flags: u16) -> bool {
    flags & 0x0012 == 0
}

#[derive(Debug, Clone)]
pub struct WorldVertex {
    pub position: [f32; 3],
    pub colour: u32,
    pub uv: [f32; 2],
}

#[derive(Debug, Clone)]
pub struct WorldMaterialRange {
    pub texture_hash: u32,
    pub shader: u32,
    pub flags: u32,

    pub index_offset: usize,
    pub index_count: usize,
}

#[derive(Debug, Clone)]
pub struct SolidSummary {
    pub hash: u32,
    pub name: String,
    pub vertices: usize,
    pub triangles: usize,
    pub stride: usize,
    pub materials: usize,
    pub texture_hashes: Vec<u32>,
    /// The header's byte `+0xE` bit `0x40` (`0x488EC0`): a placed instance
    /// of it is left out of the car's reflection cube, views 16 to 21
    /// (`0x5D6AD0`; item 14). The roadside props carry it.
    pub cube_hidden: bool,

    pub vertex_data: Vec<WorldVertex>,
    pub index_data: Vec<u16>,
    pub material_ranges: Vec<WorldMaterialRange>,
}

#[derive(Debug)]
pub struct SectionSummary {
    pub section_number: i32,

    pub scenery_defs: Vec<SceneryDef>,
    pub instances: Vec<SceneryInstance>,
    /// The container's preculler masks (`0x34106`), 128 bytes each, which an
    /// instance's `preculler_index` names; empty when it ships none.
    pub precull_masks: Vec<u8>,

    pub solid_list_count: usize,
    pub local_solids: Vec<SolidSummary>,

    pub resolved_count: usize,
    pub resolved_vertices: usize,
    pub resolved_triangles: usize,

    pub instance_indices_sane: bool,
    pub mesh_checks_sane: bool,

    pub unreferenced_solids: Vec<SolidSummary>,
}

/// Parse every solid-list payload in a stream record without requiring that
/// the record also contain a scenery container. Bayview's auxiliary records
/// can own geometry referenced by ordinary primary sections while carrying no
/// instances of their own.
pub fn inspect_solids(data: &[u8]) -> Result<Vec<SolidSummary>> {
    let roots = parse_chunks(data, 0, data.len())?;

    let solid_lists = roots
        .iter()
        .copied()
        .filter(|chunk| chunk.id == CHUNK_SOLID_LIST)
        .collect::<Vec<_>>();

    let mut solids = Vec::new();

    for list in solid_lists {
        for solid in parse_chunks(data, list.payload, list.size)? {
            if solid.id != CHUNK_SOLID {
                continue;
            }

            let Some((summary, mesh_ok)) = parse_solid(data, solid)? else {
                continue;
            };

            if !mesh_ok {
                return Err(err(format!("{} failed mesh checks", summary.name,)));
            }

            solids.push(summary);
        }
    }

    Ok(solids)
}

pub fn scenery_container_count(data: &[u8]) -> Result<usize> {
    Ok(parse_chunks(data, 0, data.len())?
        .iter()
        .filter(|chunk| chunk.id == CHUNK_SCENERY)
        .count())
}

fn need(data: &[u8], offset: usize, size: usize) -> Result<&[u8]> {
    data.get(offset..offset + size)
        .ok_or_else(|| err(format!("read outside buffer: 0x{offset:X}+0x{size:X}")))
}

fn u16le(data: &[u8], offset: usize) -> Result<u16> {
    let b = need(data, offset, 2)?;

    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn i16le(data: &[u8], offset: usize) -> Result<i16> {
    let b = need(data, offset, 2)?;

    Ok(i16::from_le_bytes([b[0], b[1]]))
}

fn u32le(data: &[u8], offset: usize) -> Result<u32> {
    let b = need(data, offset, 4)?;

    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn i32le(data: &[u8], offset: usize) -> Result<i32> {
    let b = need(data, offset, 4)?;

    Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32le(data: &[u8], offset: usize) -> Result<f32> {
    Ok(f32::from_bits(u32le(data, offset)?))
}

fn align(value: usize, boundary: usize) -> usize {
    (value + boundary - 1) & !(boundary - 1)
}

fn parse_chunks(data: &[u8], start: usize, size: usize) -> Result<Vec<Chunk>> {
    let end = start
        .checked_add(size)
        .ok_or_else(|| err("chunk range overflow"))?;

    if end > data.len() {
        return Err(err(format!(
            "chunk range 0x{start:X}..0x{end:X} exceeds file"
        )));
    }

    let mut out = Vec::new();
    let mut p = start;

    while p < end {
        if end - p < 8 {
            return Err(err(format!("trailing {} bytes at 0x{p:X}", end - p)));
        }

        let id = u32le(data, p)?;
        let payload_size = u32le(data, p + 4)? as usize;

        let payload = p + 8;

        let chunk_end = payload
            .checked_add(payload_size)
            .ok_or_else(|| err("child chunk overflow"))?;

        if chunk_end > end {
            return Err(err(format!("chunk 0x{id:08X} at 0x{p:X} overruns parent")));
        }

        out.push(Chunk {
            offset: p,
            id,
            payload,
            size: payload_size,
        });

        p = chunk_end;
    }

    Ok(out)
}

fn child(data: &[u8], parent: Chunk, wanted: u32) -> Result<Chunk> {
    parse_chunks(data, parent.payload, parent.size)?
        .into_iter()
        .find(|c| c.id == wanted)
        .ok_or_else(|| err(format!("0x{:08X} missing child 0x{wanted:08X}", parent.id)))
}

fn c_string(data: &[u8], offset: usize, max_len: usize) -> Result<String> {
    let bytes = need(data, offset, max_len)?;

    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());

    Ok(String::from_utf8_lossy(&bytes[..end]).into_owned())
}

fn parse_scenery_defs(data: &[u8], info: Chunk) -> Result<Vec<SceneryDef>> {
    if info.size % 0x44 != 0 {
        return Err(err(format!("34102 size 0x{:X} is not /0x44", info.size)));
    }

    let mut out = Vec::new();

    for i in 0..info.size / 0x44 {
        let p = info.payload + i * 0x44;

        out.push(SceneryDef {
            name: c_string(data, p, 0x20)?,
            solid_hash: u32le(data, p + 0x20)?,
            normal_hash: u32le(data, p + 0x24)?,
            reflection_hash: u32le(data, p + 0x28)?,
            radius: f32le(data, p + 0x3C)?,
            hierarchy_key: u32le(data, p + 0x40)?,
        });
    }

    Ok(out)
}

fn parse_instances(data: &[u8], chunk: Chunk) -> Result<Vec<SceneryInstance>> {
    let start = align(chunk.payload, 0x10);

    if start > chunk.end() {
        return Err(err("34103 alignment exceeds payload"));
    }

    let bytes = chunk.end() - start;

    if bytes % 0x40 != 0 {
        return Err(err(format!("34103 aligned size 0x{bytes:X} is not /0x40")));
    }

    let mut out = Vec::new();

    for i in 0..bytes / 0x40 {
        let p = start + i * 0x40;

        let mut rotation = [[0.0f32; 3], [0.0f32; 3], [0.0f32; 3]];

        for row in 0..3 {
            for col in 0..3 {
                let q = (p + 0x2C + (row * 3 + col) * 2);

                rotation[row][col] = i16le(data, q)? as f32 / 8192.0;
            }
        }

        out.push(SceneryInstance {
            info_index: u16le(data, p + 0x18)?,
            flags: u16le(data, p + 0x1A)?,
            preculler_index: i32le(data, p + 0x1C)?,
            bounds_min: [
                f32le(data, p)?,
                f32le(data, p + 0x04)?,
                f32le(data, p + 0x08)?,
            ],
            bounds_max: [
                f32le(data, p + 0x0C)?,
                f32le(data, p + 0x10)?,
                f32le(data, p + 0x14)?,
            ],
            position: [
                f32le(data, p + 0x20)?,
                f32le(data, p + 0x24)?,
                f32le(data, p + 0x28)?,
            ],
            rotation,
        });
    }

    Ok(out)
}

fn parse_solid(data: &[u8], solid: Chunk) -> Result<Option<(SolidSummary, bool)>> {
    let header = child(data, solid, CHUNK_SOLID_HEADER)?;

    let textures_chunk = child(data, solid, CHUNK_SOLID_TEXTURES)?;

    let platform = child(data, solid, CHUNK_PLATFORM)?;

    let descriptor = child(data, platform, CHUNK_MESH_DESC)?;

    let vb = child(data, platform, CHUNK_VERTEX_BUFFER)?;

    let mats = child(data, platform, CHUNK_MATERIALS)?;

    let indices = child(data, platform, CHUNK_INDICES)?;

    let h = align(header.payload, 0x10);

    let hash = u32le(data, h + 0x10)?;

    let cube_hidden = u16le(data, h + 0x0E)? & 0x40 != 0;

    let name = c_string(data, h + 0xA4, 0x1C)?;

    let d = align(descriptor.payload, 0x10);

    let num_materials = u32le(data, d + 0x10)? as usize;

    let triangles = u32le(data, d + 0x24)? as usize;

    let vertices = u32le(data, d + 0x34)? as usize;

    if vertices == 0 {
        // Animated vista spotlights and similar helper
        // descriptors can intentionally contain no renderable
        // geometry. They are valid section data, but they do
        // not belong in the scenery mesh list.
        return Ok(None);
    }

    let vb_start = align(vb.payload, 0x80);

    if vb_start > vb.end() {
        return Err(err(format!("{name}: VB alignment exceeds chunk")));
    }

    let vb_bytes = vb.end() - vb_start;

    if vb_bytes % vertices != 0 {
        return Err(err(format!(
            "{name}: VB {vb_bytes} bytes not divisible by {vertices} vertices"
        )));
    }

    let stride = vb_bytes / vertices;

    let (colour_offset, uv_offset) = match stride {
        // Position + colour + UV.
        24 => (0x0C, 0x10),

        // Position + normal + colour + UV.
        // Bayview's XS_35FT_* scenery uses this form.
        36 => (0x18, 0x1C),

        _ => {
            return Err(err(format!(
                "{name}: actual vertex decode supports strides 24 and 36, got {stride}"
            )));
        }
    };

    let mut vertex_data = Vec::with_capacity(vertices);

    for i in 0..vertices {
        let p = vb_start + i * stride;

        vertex_data.push(WorldVertex {
            position: [
                f32le(data, p + 0x00)?,
                f32le(data, p + 0x04)?,
                f32le(data, p + 0x08)?,
            ],

            colour: u32le(data, p + colour_offset)?,

            uv: [f32le(data, p + uv_offset)?, f32le(data, p + uv_offset + 4)?],
        });
    }

    if textures_chunk.size % 8 != 0 {
        return Err(err(format!("{name}: texture table size is not /8")));
    }

    let mut texture_refs = Vec::new();

    for i in 0..textures_chunk.size / 8 {
        texture_refs.push(u32le(data, textures_chunk.payload + i * 8)?);
    }

    let mat_start = align(mats.payload, 0x10);

    if mat_start > mats.end() {
        return Err(err(format!("{name}: material alignment exceeds chunk")));
    }

    let mat_bytes = mats.end() - mat_start;

    if mat_bytes % 60 != 0 {
        return Err(err(format!(
            "{name}: material bytes 0x{mat_bytes:X} not /60"
        )));
    }

    let actual_materials = mat_bytes / 60;

    let mut used_indices = 0usize;
    let mut used_texture_hashes = Vec::new();

    let mut material_ranges = Vec::with_capacity(actual_materials);

    let mut mesh_ok = actual_materials == num_materials;

    for i in 0..actual_materials {
        let p = mat_start + i * 60;

        let length = u32le(data, p + 0x0C)? as usize;

        let texture_index = u32le(data, p + 0x1C)? as usize;

        let shader = u32le(data, p + 0x20)?;

        let index_offset = u32le(data, p + 0x34)? as usize;

        let flags = u32le(data, p + 0x38)?;

        if index_offset != used_indices {
            mesh_ok = false;
        }

        let Some(&texture_hash) = texture_refs.get(texture_index) else {
            return Err(err(format!(
                "{name}: material {i} has bad texture index {texture_index}"
            )));
        };

        used_texture_hashes.push(texture_hash);

        material_ranges.push(WorldMaterialRange {
            texture_hash,
            shader,
            flags,

            index_offset,
            index_count: length,
        });

        used_indices += length;
    }

    if used_indices != triangles * 3 {
        mesh_ok = false;
    }

    let index_start = align(indices.payload, 0x10);

    if index_start > indices.end() {
        return Err(err(format!("{name}: index alignment exceeds chunk")));
    }

    let required_bytes = used_indices * 2;

    if required_bytes > indices.end() - index_start {
        return Err(err(format!("{name}: index chunk too small")));
    }

    let mut index_data = Vec::with_capacity(used_indices);

    for i in 0..used_indices {
        let index = u16le(data, index_start + i * 2)?;

        if index as usize >= vertices {
            mesh_ok = false;
        }

        index_data.push(index);
    }

    Ok(Some((
        SolidSummary {
            hash,
            name,
            vertices,
            triangles,
            stride,
            materials: actual_materials,
            texture_hashes: used_texture_hashes,
            cube_hidden,

            vertex_data,
            index_data,
            material_ranges,
        },
        mesh_ok,
    )))
}

pub fn inspect_section(data: &[u8], scenery_index: usize) -> Result<SectionSummary> {
    let roots = parse_chunks(data, 0, data.len())?;

    let scenery_chunks: Vec<_> = roots
        .iter()
        .copied()
        .filter(|c| c.id == CHUNK_SCENERY)
        .collect();

    let scenery = *scenery_chunks
        .get(scenery_index)
        .ok_or_else(|| err(format!("scenery container #{scenery_index} not found")))?;

    let scenery_header = child(data, scenery, CHUNK_SCENERY_HEADER)?;

    let scenery_info = child(data, scenery, CHUNK_SCENERY_INFO)?;

    let scenery_instances = child(data, scenery, CHUNK_SCENERY_INSTANCES)?;

    let section_number = i32le(data, scenery_header.payload + 0x0C)?;

    let defs = parse_scenery_defs(data, scenery_info)?;

    let instances = parse_instances(data, scenery_instances)?;

    let precull_masks = child(data, scenery, CHUNK_SCENERY_MASKS)
        .map(|masks| data[masks.payload..masks.end()].to_vec())
        .unwrap_or_default();

    let instance_indices_sane = instances
        .iter()
        .all(|x| (x.info_index as usize) < defs.len());

    let solid_lists: Vec<_> = roots
        .iter()
        .copied()
        .filter(|c| c.id == CHUNK_SOLID_LIST)
        .collect();

    let mut local_solids = Vec::new();

    let mut mesh_checks_sane = true;

    for list in &solid_lists {
        for solid in parse_chunks(data, list.payload, list.size)? {
            if solid.id != CHUNK_SOLID {
                continue;
            }

            let Some((summary, mesh_ok)) = parse_solid(data, solid)? else {
                continue;
            };

            mesh_checks_sane &= mesh_ok;

            local_solids.push(summary);
        }
    }

    let by_hash: HashMap<u32, &SolidSummary> = local_solids.iter().map(|s| (s.hash, s)).collect();

    let mut resolved_count = 0;
    let mut resolved_vertices = 0;
    let mut resolved_triangles = 0;

    let referenced: HashSet<u32> = defs.iter().map(|d| d.solid_hash).collect();

    for def in &defs {
        if let Some(solid) = by_hash.get(&def.solid_hash) {
            resolved_count += 1;

            resolved_vertices += solid.vertices;

            resolved_triangles += solid.triangles;
        }
    }

    let unreferenced_solids = local_solids
        .iter()
        .filter(|s| !referenced.contains(&s.hash))
        .cloned()
        .collect();

    Ok(SectionSummary {
        section_number,
        scenery_defs: defs,
        instances,
        precull_masks,

        solid_list_count: solid_lists.len(),

        local_solids,

        resolved_count,
        resolved_vertices,
        resolved_triangles,

        instance_indices_sane,
        mesh_checks_sane,

        unreferenced_solids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_empty_chunk(data: &mut Vec<u8>, id: u32) {
        data.extend_from_slice(&id.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
    }

    #[test]
    fn counts_every_top_level_scenery_container() {
        let mut data = Vec::new();
        push_empty_chunk(&mut data, CHUNK_SCENERY);
        push_empty_chunk(&mut data, 0x0003_4104);
        push_empty_chunk(&mut data, CHUNK_SCENERY);

        assert_eq!(scenery_container_count(&data).unwrap(), 2,);
    }

    #[test]
    fn free_roam_hides_event_barrier_bit() {
        assert!(scenery_visible_in_free_roam(0x0000));
        assert!(scenery_visible_in_free_roam(0x0060));
        assert!(!scenery_visible_in_free_roam(0x0200));
        assert!(original_player_view_draws(0x0060));
        assert!(original_player_view_draws(0x0560));
        assert!(!original_player_view_draws(0x0010));
        assert!(!original_player_view_draws(0x0042));
        assert!(!original_player_view_draws(0x0014));
        // The cull reads the low byte: a barrier's `0x0200` hides nothing,
        // its `0x10` until the race's switch clears it.
        assert!(original_player_view_draws(0x0200));
        assert!(!original_player_view_draws(0x0210));
        assert!(!scenery_visible_in_free_roam(0x0210));
        assert!(scenery_visible_in_free_roam(0x0560));
    }
}
