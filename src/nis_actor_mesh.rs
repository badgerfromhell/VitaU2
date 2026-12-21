//! The intros' actor meshes (item 157, research note N68: `n68_geometry.py`,
//! `n68_mesh.py`, `n68_draw.py`): a scene bundle's solids and the skinning
//! the worldbone effect does with them.
//!
//! A solid is a `0x80134010` container: `0x134011` its header (aligned to
//! 16: the hash at `+0x10`, the name at `+0xA4`), `0x134900` the mesh
//! header (17 words: `[4]` the range count, `[9]` the triangles, `[13]`
//! the vertices), `0x134B01` the vertices (the payload aligned to 128;
//! `0x5D1E20`'s declaration: 60 bytes each, position at 0, normal at 12,
//! BGRA at 24, UV at 28, three weights at 36, three float palette indices
//! at 48), `0x134B03` the 16-bit indices (aligned to 16), `0x134B02` the
//! ranges (aligned to 16, 60 bytes each: `[13]` the first index, `[3]` the
//! index count, byte `0x1C` the texture table index, byte `0x20` the
//! material table index or `0xFF` for the default, bytes `0x21..0x31` the
//! sixteen bones of the palette, `[14]` the flags), `0x134012` the texture
//! hashes and `0x134013` the material hashes (8 bytes an entry).
//!
//! `0x5BDCD0` uploads a range's sixteen skin matrices by its palette;
//! the vertex program (`fx\worldbone.efx`, effect 4) blends the position
//! over the three bones `floor(index)` with the three stored weights in
//! its own order (the second times `w.y`, the first times `w.x` added, the
//! third times `w.z` added; no fourth weight, no normalisation) and
//! transforms the normal by the first bone alone. [`skin_position`] and
//! [`skin_normal`] are that model on the CPU, checked against the
//! packet's 27 bytecode fixtures; the device does the same on the GPU.

use crate::nis_actors::Matrix;
use crate::nis_bundle::{u16_at, u32_at, walk};

pub const CHUNK_SOLID: u32 = 0x8013_4010;
const CHUNK_SOLID_HEADER: u32 = 0x0013_4011;
const CHUNK_MESH_HEADER: u32 = 0x0013_4900;
const CHUNK_VERTICES: u32 = 0x0013_4B01;
const CHUNK_RANGES: u32 = 0x0013_4B02;
const CHUNK_INDICES: u32 = 0x0013_4B03;
const CHUNK_TEXTURES: u32 = 0x0013_4012;
const CHUNK_MATERIALS: u32 = 0x0013_4013;
/// A vertex's bytes.
pub const STRIDE: usize = 60;
/// A range's bytes.
pub const RANGE_BYTES: usize = 60;
/// The default material's table index.
pub const DEFAULT_MATERIAL: u8 = 0xFF;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub bgra: [u8; 4],
    pub uv: [f32; 2],
    pub weights: [f32; 3],
    /// The palette indices as stored, floats; `floor` picks the bone.
    pub indices: [f32; 3],
}

impl Vertex {
    /// The palette slots the shader uses.
    pub fn bones(&self) -> [usize; 3] {
        self.indices
            .map(|index| (index.floor().max(0.0) as usize).min(15))
    }
}

/// One drawn range of a mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub first_index: usize,
    pub index_count: usize,
    pub texture_index: u8,
    pub material_index: u8,
    pub palette: [u8; 16],
    pub flags: u32,
}

/// One solid.
#[derive(Clone, Debug, PartialEq)]
pub struct ActorMesh {
    pub name: String,
    pub hash: u32,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
    pub runs: Vec<Run>,
    pub texture_hashes: Vec<u32>,
    pub material_hashes: Vec<u32>,
    /// The file offsets of the ranges, for the packets' joins.
    pub range_offsets: Vec<usize>,
}

fn align(x: usize, n: usize) -> usize {
    (x + n - 1) & !(n - 1)
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

/// The solid in the container at `at` (its chunk header) of `bytes`.
pub fn parse_solid(bytes: &[u8], at: usize) -> Result<ActorMesh, String> {
    let size = u32_at(bytes, at + 4).ok_or("a short solid")? as usize;
    let end = at + 8 + size;
    // The header and the tables are the solid's own children; the mesh's
    // leaves sit in its `0x80134100` sub-container. The first of a kind
    // counts.
    let mut leaves = std::collections::BTreeMap::<u32, (usize, usize)>::new();
    walk(
        bytes,
        at + 8,
        end,
        &mut Vec::new(),
        &mut |kind, offset, size, _| {
            leaves.entry(kind).or_insert((offset + 8, size));
        },
    );
    let leaf = |kind: u32, what: &str| -> Result<(usize, usize), String> {
        leaves
            .get(&kind)
            .copied()
            .ok_or_else(|| format!("a solid without its {what}"))
    };
    let (header_at, header_size) = leaf(CHUNK_SOLID_HEADER, "header")?;
    let h = align(header_at, 16);
    let hash = u32_at(bytes, h + 0x10).ok_or("a short solid header")?;
    let name_bytes = bytes
        .get(h + 0xA4..header_at + header_size)
        .ok_or("a short solid name")?;
    let name =
        String::from_utf8_lossy(name_bytes.split(|&b| b == 0).next().unwrap_or(&[])).into_owned();
    let (mesh_at, _) = leaf(CHUNK_MESH_HEADER, "mesh header")?;
    let mut data = mesh_at;
    while bytes.get(data..data + 4) == Some(&[0x11; 4]) {
        data += 4;
    }
    let word = |index: usize| u32_at(bytes, data + 4 * index).ok_or("a short mesh header");
    let vertex_count = word(13)? as usize;
    let triangles = word(9)? as usize;
    let range_count = word(4)? as usize;
    let (vb_at, vb_size) = leaf(CHUNK_VERTICES, "vertices")?;
    let vo = align(vb_at, 128);
    if vb_at + vb_size < vo + STRIDE * vertex_count {
        return Err(format!(
            "{name}: {vertex_count} vertices do not fit their chunk"
        ));
    }
    let (ib_at, ib_size) = leaf(CHUNK_INDICES, "indices")?;
    let io = align(ib_at, 16);
    if ib_at + ib_size < io + 6 * triangles {
        return Err(format!(
            "{name}: {triangles} triangles do not fit their chunk"
        ));
    }
    let (rb_at, rb_size) = leaf(CHUNK_RANGES, "ranges")?;
    let ro = align(rb_at, 16);
    if rb_at + rb_size < ro + RANGE_BYTES * range_count {
        return Err(format!(
            "{name}: {range_count} ranges do not fit their chunk"
        ));
    }
    let table = |kind: u32| -> Vec<u32> {
        leaves
            .get(&kind)
            .map(|&(at, size)| {
                (0..size / 8)
                    .filter_map(|i| u32_at(bytes, at + 8 * i))
                    .collect()
            })
            .unwrap_or_default()
    };
    let texture_hashes = table(CHUNK_TEXTURES);
    let material_hashes = table(CHUNK_MATERIALS);
    let vertices = (0..vertex_count)
        .map(|i| {
            let v = vo + STRIDE * i;
            let f = |offset: usize| f32_at(bytes, v + offset).ok_or("a short vertex");
            Ok(Vertex {
                position: [f(0)?, f(4)?, f(8)?],
                normal: [f(12)?, f(16)?, f(20)?],
                bgra: [bytes[v + 24], bytes[v + 25], bytes[v + 26], bytes[v + 27]],
                uv: [f(28)?, f(32)?],
                weights: [f(36)?, f(40)?, f(44)?],
                indices: [f(48)?, f(52)?, f(56)?],
            })
        })
        .collect::<Result<Vec<_>, &str>>()?;
    let indices = (0..3 * triangles)
        .map(|i| u16_at(bytes, io + 2 * i).ok_or("a short index"))
        .collect::<Result<Vec<_>, _>>()?;
    let mut runs = Vec::with_capacity(range_count);
    let mut range_offsets = Vec::with_capacity(range_count);
    for i in 0..range_count {
        let r = ro + RANGE_BYTES * i;
        let w = |index: usize| u32_at(bytes, r + 4 * index).ok_or("a short range");
        let first_index = w(13)? as usize;
        let index_count = w(3)? as usize;
        if first_index + index_count > indices.len() || index_count % 3 != 0 {
            return Err(format!("{name}: range {i} runs past the indices"));
        }
        let mut palette = [0u8; 16];
        palette.copy_from_slice(&bytes[r + 0x21..r + 0x31]);
        runs.push(Run {
            first_index,
            index_count,
            texture_index: bytes[r + 0x1C],
            material_index: bytes[r + 0x20],
            palette,
            flags: w(14)?,
        });
        range_offsets.push(r);
    }
    Ok(ActorMesh {
        name,
        hash,
        vertices,
        indices,
        runs,
        texture_hashes,
        material_hashes,
        range_offsets,
    })
}

/// Every solid of `bytes` (a whole bundle, or its `0x80134000` chunk),
/// at any depth.
pub fn solids(bytes: &[u8]) -> Vec<ActorMesh> {
    let mut found = Vec::new();
    walk(
        bytes,
        0,
        bytes.len(),
        &mut Vec::new(),
        &mut |kind, offset, _, _| {
            if kind == CHUNK_SOLID {
                found.push(offset);
            }
        },
    );
    found
        .into_iter()
        .filter_map(|at| parse_solid(bytes, at).ok())
        .collect()
}

/// The top-level container the solids sit in (`read_chunks` reads it).
pub const CHUNK_SOLIDS: u32 = 0x8013_4000;

/// Every solid of a `0x80134000` chunk's `body` read from file offset
/// `offset` (its header's): the solids' headers and tables are aligned to
/// the file's 16 bytes (`parse_solid`), so the payload is laid at its own
/// alignment first. Handed the bare payload, as `nis_intro` did, every
/// solid of a race scene failed to parse and no actor was drawn, only its
/// shadow (item 157).
pub fn solids_placed(offset: u64, body: &[u8]) -> Vec<ActorMesh> {
    let lead = (offset % 16) as usize;
    let mut bytes = Vec::with_capacity(lead + 8 + body.len());
    bytes.resize(lead, 0);
    bytes.extend_from_slice(&CHUNK_SOLIDS.to_le_bytes());
    bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
    bytes.extend_from_slice(body);
    let mut found = Vec::new();
    walk(
        &bytes,
        lead,
        bytes.len(),
        &mut Vec::new(),
        &mut |kind, offset, _, _| {
            if kind == CHUNK_SOLID {
                found.push(offset);
            }
        },
    );
    found
        .into_iter()
        .filter_map(|at| parse_solid(&bytes, at).ok())
        .collect()
}

/// A row vector through a matrix (`[p, 1] x M`, the shader's `dp4`s in
/// `f32`).
fn transform(p: [f32; 4], m: &Matrix) -> [f32; 4] {
    std::array::from_fn(|j| {
        let mut sum = p[0] * m[j];
        sum += p[1] * m[4 + j];
        sum += p[2] * m[8 + j];
        sum += p[3] * m[12 + j];
        sum
    })
}

/// The worldbone vertex program's skinned position: the three bones'
/// transforms summed in its order (the second by `w.y`, the first by
/// `w.x` added, the third by `w.z` added), unfused.
pub fn skin_position(vertex: &Vertex, palette: &[Matrix; 16]) -> [f32; 4] {
    let bones = vertex.bones();
    let p = [
        vertex.position[0],
        vertex.position[1],
        vertex.position[2],
        1.0,
    ];
    let parts = bones.map(|bone| transform(p, &palette[bone]));
    let w = vertex.weights;
    std::array::from_fn(|j| {
        let mut sum = parts[1][j] * w[1];
        sum = parts[0][j] * w[0] + sum;
        parts[2][j] * w[2] + sum
    })
}

/// The program's normal: the first bone's transform alone, no weight.
pub fn skin_normal(vertex: &Vertex, palette: &[Matrix; 16]) -> [f32; 3] {
    let bone = vertex.bones()[0];
    let n = transform(
        [vertex.normal[0], vertex.normal[1], vertex.normal[2], 0.0],
        &palette[bone],
    );
    [n[0], n[1], n[2]]
}

/// `0x5BDCD0`: a range's sixteen matrices out of the actor's skin
/// matrices; a palette byte past the skeleton reads the identity.
pub fn palette_matrices(run: &Run, skin: &[Matrix]) -> [Matrix; 16] {
    std::array::from_fn(|slot| {
        skin.get(usize::from(run.palette[slot]))
            .copied()
            .unwrap_or(crate::nis_actors::IDENTITY)
    })
}

/// The vertices a run's indices reach, first and last, or none for a run
/// whose indices fall outside the solid's (bad data draws nothing).
pub fn run_span(solid: &ActorMesh, run: &Run) -> Option<(usize, usize)> {
    let indices = solid
        .indices
        .get(run.first_index..run.first_index.checked_add(run.index_count)?)?;
    let first = usize::from(*indices.iter().min()?);
    let last = usize::from(*indices.iter().max()?);
    (last < solid.vertices.len()).then_some((first, last))
}

/// A run's triangles skinned by its palette into `out` (position and UV a
/// vertex, as [`skin_position`] gives them): only the vertices of its span
/// skinned, once each, into `scratch`, where every run of the solid had
/// every vertex skinned before (item 62's frame rate). The same vertices.
pub fn skin_run_into(
    solid: &ActorMesh,
    run: &Run,
    span: (usize, usize),
    palette: &[Matrix; 16],
    scratch: &mut Vec<[f32; 4]>,
    out: &mut Vec<[f32; 5]>,
) {
    let (first, last) = span;
    let (Some(vertices), Some(indices)) = (
        solid.vertices.get(first..=last),
        solid
            .indices
            .get(run.first_index..run.first_index.saturating_add(run.index_count)),
    ) else {
        return;
    };
    scratch.clear();
    scratch.extend(vertices.iter().map(|v| skin_position(v, palette)));
    out.extend(indices.iter().filter_map(|&i| {
        let at = usize::from(i).checked_sub(first)?;
        let p = scratch.get(at)?;
        let uv = vertices[at].uv;
        Some([p[0], p[1], p[2], uv[0], uv[1]])
    }));
}

/// The solid's bind-pose bounds as a sphere, its centre and radius in the
/// solid's space, from its vertices; none for a solid with none.
pub fn bounding_sphere(solid: &ActorMesh) -> Option<([f32; 3], f32)> {
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    for vertex in &solid.vertices {
        for axis in 0..3 {
            let v = vertex.position[axis];
            if v.is_finite() {
                low[axis] = low[axis].min(v);
                high[axis] = high[axis].max(v);
            }
        }
    }
    if (0..3).any(|axis| low[axis] > high[axis]) {
        return None;
    }
    let centre = std::array::from_fn(|axis| (low[axis] + high[axis]) * 0.5);
    let half: [f32; 3] = std::array::from_fn(|axis| (high[axis] - low[axis]) * 0.5);
    Some((
        centre,
        (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scene 1's solids against the handover's census: every actor's
    /// solid found with its vertices, triangles and range offsets.
    /// Item 62's frame rate: a run skins only the vertices its indices
    /// reach, and draws what skinning every vertex for it drew; a run
    /// whose indices pass the vertices draws nothing and does not panic.
    #[test]
    fn a_run_skins_its_own_vertices_alone() {
        let vertex = |x: f32, bone: f32| Vertex {
            position: [x, 2.0 * x, -x],
            normal: [0.0, 0.0, 1.0],
            bgra: [255; 4],
            uv: [x * 0.1, 1.0 - x * 0.1],
            weights: [0.6, 0.3, 0.1],
            indices: [bone, 1.0, 2.0],
        };
        let run = |first_index: usize, index_count: usize, palette: [u8; 16]| Run {
            first_index,
            index_count,
            texture_index: 0,
            material_index: 0,
            palette,
            flags: 0,
        };
        let solid = ActorMesh {
            name: String::new(),
            hash: 0,
            vertices: (0..8).map(|i| vertex(i as f32, (i % 3) as f32)).collect(),
            indices: vec![0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7],
            runs: vec![
                run(0, 6, std::array::from_fn(|i| i as u8)),
                run(6, 6, std::array::from_fn(|i| (15 - i) as u8)),
                run(9, 6, [0; 16]),
            ],
            texture_hashes: vec![],
            material_hashes: vec![],
            range_offsets: vec![],
        };
        let skin: Vec<Matrix> = (0..16)
            .map(|b| {
                let mut m = crate::nis_actors::IDENTITY;
                m[0] = 1.0 + b as f32 * 0.01;
                m[12] = b as f32;
                m[13] = -0.5 * b as f32;
                m
            })
            .collect();
        let (mut scratch, mut out) = (Vec::new(), Vec::new());
        for run in &solid.runs[..2] {
            let palette = palette_matrices(run, &skin);
            let all: Vec<[f32; 4]> = solid
                .vertices
                .iter()
                .map(|v| skin_position(v, &palette))
                .collect();
            let wanted: Vec<[f32; 5]> = solid.indices
                [run.first_index..run.first_index + run.index_count]
                .iter()
                .map(|&i| {
                    let (p, uv) = (all[usize::from(i)], solid.vertices[usize::from(i)].uv);
                    [p[0], p[1], p[2], uv[0], uv[1]]
                })
                .collect();
            let span = run_span(&solid, run).expect("a span");
            out.clear();
            skin_run_into(&solid, run, span, &palette, &mut scratch, &mut out);
            assert_eq!(out, wanted);
            assert!(scratch.len() <= 4);
        }
        assert_eq!(run_span(&solid, &solid.runs[2]), None);
        let mut far = solid.clone();
        far.indices[11] = 40;
        assert_eq!(run_span(&far, &far.runs[1]), None);
        let (centre, radius) = bounding_sphere(&solid).expect("bounds");
        assert_eq!(centre, [3.5, 7.0, -3.5]);
        assert!((radius - (3.5f32 * 3.5 * 6.0).sqrt()).abs() < 1e-5);
    }
}
