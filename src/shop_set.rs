//! The shops' sets (item 65): inside a shop the car stands on a turntable in
//! a small 3D set, `FRONTEND/PLATFORMS/<name>.BIN`, the same for every shop of
//! a kind (`tools/research-run44/GARAGE.md` section 2): a solid list in the
//! car's own format (`PLATFORMBASE`, `DISC01..03`, `BACKDROP`,
//! `BACKDROP_FLOOR`) with the world's texture packs, each vertex carrying
//! its baked light.
//!
//! Every set draws its three discs (`0x4A7330`, no test of which shop):
//! `DISC01`, at (0, 5.44) in the set, under the car, and `DISC02` and
//! `DISC03` at (4.71, -2.72) and (-4.71, -2.72), the platform's three places
//! (`0x7F45AC`). The car lot and the crib turn them to swap cars ([`TURNS`],
//! `showroom::Platform`). In the other shops they stand still, and
//! `DISC02` and `DISC03` out of the picture: none of the original's 115
//! views (`garage_views`) shows either, and with the right stick's eye all
//! the way back (`garage_camera::EYE_Y_RANGE`) four show an edge.
//! *Corrected 2026-09-28*: this said the three were the same
//! disc at the same place, and the car stood at the set's origin, 5.4 m in
//! front of its disc and out of every view's frame (`garage_camera`). The
//! camera's views are `garage_views`; the set's lights are [`set_lights`].
//!
//! **The floor's solids** (the discs and `BACKDROP_FLOOR`) carry the mesh
//! header's flag `0x40` (`0x00134900` word 3), which `0x5C58A0` reads into
//! the solid's effect: `IDI_WORLDREFLECT_FX`, `rgb = 2 t0 v0 + t1 (t0.a
//! v0.a)`, where `t1` is the room mirrored (`floor_reflection`). Their
//! faces are kept apart from the room's in [`ShopSet::floor_triangles`], and
//! every vertex keeps its alpha, the reflectivity: `0xAARRGGBB` in
//! `vertex_light`.

use crate::car_light::{shade_split, Harmonic, KeyLight, LightMode, Surface};
use crate::car_materials::{CarMaterial, DEFAULT_MATERIAL, MISSING_SHADER};
use crate::floor_reflection;
use crate::region_geometry::SourceTri;
use crate::shops::ShopKind;
use crate::world_semantics::{PackBlend, WorldAlphaMode};
use crate::world_texture_decode::{self, DecodedWorldTexture};

/// The solids drawn in the frame beside the discs ([`DISCS`]):
/// `0x4A7330(msg, 0)` draws `BACKDROP`, `BACKDROP_FLOOR` and all three.
const DRAWN: [&str; 2] = ["BACKDROP", "BACKDROP_FLOOR"];

/// The solid drawn only in the floor's mirror: `0x4A7330(msg, 1)` draws
/// `BACKDROP` and `PLATFORMBASE` (`+0x70`, bound at `0x4A7190`) mirrored,
/// the base turned with the platform (`0x8363F0`); the frame's pass never
/// draws it. In every set it is the platform's side band, one opaque
/// material of 144 faces from 0.06 m under the floor to 0.08 to 0.20 m
/// over it.
pub const MIRRORED_ONLY: &str = "PLATFORMBASE";

/// The platform's three discs, which turn with the platform (`0x4A7330`;
/// GarageMain draws all three, `0x4EA900`): at (0, 5.4), (4.7, -2.7) and
/// (-4.7, -2.7) (`0x7F45AC`), a third of a turn apart about the set's
/// origin.
pub const DISCS: [&str; 3] = ["DISC01", "DISC02", "DISC03"];

/// The sets whose platform turns to swap cars: the car lot's and the
/// crib's, on GarageMain's own three discs (`0x4D82D0`). No other shop
/// changes the car.
pub const TURNS: [&str; 2] = ["CarLot01", "Crib01"];

/// Each solid's name and mesh header flags (`0x00134900` word 3, after its
/// leading filler), in file order, for the solids that have a mesh: what
/// `0x5C58A0` chooses a solid's effect by.
pub fn solid_flags(bytes: &[u8]) -> Vec<(String, u32)> {
    use gizmo_nfs::geometry::format::{MESH_HEADER, SOLID, SOLID_HEADER};
    let Ok(roots) = gizmo_nfs::chunk::ChunkNode::parse(bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for top in &roots {
        for solid in top.find_all(SOLID) {
            let (Some(header), Some(mesh)) = (solid.find(SOLID_HEADER), solid.find(MESH_HEADER))
            else {
                continue;
            };
            let name = gizmo_nfs::geometry::part_name(header.data(bytes));
            let mesh = gizmo_nfs::geometry::skip_leading_filler(mesh.data(bytes));
            if let Ok(flags) =
                gizmo_nfs::geometry::mesh_field(mesh, floor_reflection::MESH_FLAGS_FIELD)
            {
                out.push((name, flags));
            }
        }
    }
    out
}

/// The set a shop of `kind` shows: the shop record's `+0x40` (`GARAGE.md`
/// 2.1).
/// The set whose packs a set also takes its textures from: the Car
/// Specialties set's walls are `PRTSHP_WALLS` (`30CCAB02`), which only the
/// Parts Shop's `PartsShop01.BIN` ships, so run 0058's `garage_set` drew them
/// without it. How the original has that pack loaded then is not traced.
pub fn borrows(name: &str) -> Option<&'static str> {
    match name {
        "AudioShop01" => Some("PartsShop01"),
        _ => None,
    }
}

pub fn set_for(kind: ShopKind) -> Option<&'static str> {
    Some(match kind {
        ShopKind::Garage => "Crib01",
        ShopKind::CarLot => "CarLot01",
        ShopKind::Performance => "PerfShop01",
        ShopKind::Body => "PartsShop01",
        ShopKind::Graphics => "PaintShop01",
        ShopKind::Specialties => "AudioShop01",
        _ => return None,
    })
}

/// The camera's class for a car (`0x4D82D0`, the type info's `+0x88A`): the
/// three SUVs take the wider views. Read here from the family `car_body`
/// excludes by, which names the same three (inferred to agree).
pub fn view_class(car: &str) -> usize {
    usize::from(["HUMMER", "NAVIGATOR", "ESCALADE"].contains(&car))
}

/// The front end's car lights (`FrontB.lzc` chunk `0x3B700`, loaded by
/// `0x48A280`, looked up by `0x48A2D0` with the set's name hashed in
/// capitals): three a set, in the in-game key lights' layout, which take
/// their place for the car in the set (`GARAGE.md` 2.3; the consumer,
/// `+0x904`, is not traced). Each record is the key, seven zero words and
/// three lights of a flag, two angles, a colour and a strength.
pub fn set_lights(frontb: &[u8]) -> Vec<(u32, [KeyLight; 3])> {
    const CHUNK: u32 = 0x0003_B700;
    const RECORD: usize = 0x74;
    let Some((payload, size)) = find_chunk(frontb, 0, frontb.len(), 0, CHUNK) else {
        return Vec::new();
    };
    let word = |at: usize| {
        frontb
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let float = |at: usize| word(at).map(f32::from_bits);
    let mut out = Vec::new();
    for record in (payload..payload + size.saturating_sub(RECORD - 1)).step_by(RECORD) {
        let Some(key) = word(record) else {
            break;
        };
        let light = |index: usize| -> Option<KeyLight> {
            let at = record + 0x20 + index * 0x1C;
            Some(KeyLight {
                camera: word(at)? == 1,
                azimuth: float(at + 4)?,
                elevation: float(at + 8)?,
                rgb: [float(at + 12)?, float(at + 16)?, float(at + 20)?],
                intensity: float(at + 24)?,
            })
        };
        if let (Some(a), Some(b), Some(c)) = (light(0), light(1), light(2)) {
            out.push((key, [a, b, c]));
        }
    }
    out
}

/// The lights of the set `name` (`PartsShop01`).
pub fn lights_for(table: &[(u32, [KeyLight; 3])], name: &str) -> Option<[KeyLight; 3]> {
    let key = crate::car_materials::bstring_hash(&name.to_ascii_uppercase());
    table
        .iter()
        .find(|(hash, _)| *hash == key)
        .map(|(_, lights)| *lights)
}

fn find_chunk(
    bytes: &[u8],
    start: usize,
    end: usize,
    depth: u32,
    want: u32,
) -> Option<(usize, usize)> {
    if depth > 8 {
        return None;
    }
    let mut at = start;
    while at + 8 <= end {
        let id = u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?);
        let size = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let payload = at + 8;
        if payload + size > end {
            return None;
        }
        if id == want {
            return Some((payload, size));
        }
        if id & 0x8000_0000 != 0 && size != 0 {
            if let Some(found) = find_chunk(bytes, payload, payload + size, depth + 1, want) {
                return Some(found);
            }
        }
        at = payload + size;
    }
    None
}

/// A set, ready for `prepare_retained_world`: its faces with texture slots
/// into `textures`.
pub struct ShopSet {
    pub name: String,
    /// The room: the backdrop, drawn through `IDI_WORLD_FX`, and with
    /// [`ShopSet::platform_base`] what the room's reflection mirrors.
    pub triangles: Vec<SourceTri>,
    /// The platform's base ([`MIRRORED_ONLY`]): drawn in the floor's mirror
    /// alone, turned with the platform.
    pub platform_base: Vec<SourceTri>,
    /// The floor: the discs and `BACKDROP_FLOOR`, the solids whose mesh flag
    /// `0x40` gives them `IDI_WORLDREFLECT_FX` (`0x5C58A0`). Their vertex
    /// alpha is the reflectivity.
    pub floor_triangles: Vec<SourceTri>,
    pub textures: Vec<DecodedWorldTexture>,
    /// Textures the faces name that neither its packs nor the global ones
    /// hold; those faces draw in their vertex colour alone.
    pub missing_textures: usize,
    /// Their hashes: three on the body shop's `BACKDROP` that no file in
    /// the install holds or names.
    pub missing: Vec<u32>,
    /// The top of `DISC01`, where the car's wheels stand: 0.16 m.
    pub disc_top: f32,
    /// `DISC01`'s centre in the set, where the original stands the car
    /// (`garage_camera::CAR_SPOT`, 3.8 cm from it).
    pub disc_centre: [f32; 2],
    /// Each of [`DISCS`]' faces apart, where they stand at rest, for a set
    /// whose platform turns (the showroom's); and whether each reflects.
    pub discs: [Vec<SourceTri>; 3],
    pub discs_reflect: [bool; 3],
    /// The floor without the discs (`BACKDROP_FLOOR`), for the same.
    pub floor_apart: Vec<SourceTri>,
    /// Each texture slot's place among the materials drawn over the room
    /// ([`over_rank`]).
    pub over_ranks: Vec<u8>,
    /// Each texture slot's hash.
    pub hashes: Vec<u32>,
    /// The textures that step through frames ([`Flipbook`]).
    pub flipbooks: Vec<Flipbook>,
}

/// One of a set's textures that steps through frames, as the city's do
/// (`texture_anim`): the front end renders through the same `0x5D2850`
/// (`0x5814D6`), and its clock `0x7FB720` runs on with the frame there
/// (`0x581459`, `0x57A0E0`). One set has one: the main menu's showroom, the
/// two orange lamps behind the car, `SFX_BLINKORANGELIGHT`'s 4 frames at 10
/// a second.
pub struct Flipbook {
    pub animation: crate::texture_anim::TextureAnimation,
    /// The texture slot it plays in, the first frame's.
    pub slot: usize,
    /// Every frame, the first with them.
    pub frames: Vec<DecodedWorldTexture>,
}

/// The flipbooks of `bytes`, a set's file, whose first frame is one of
/// `hashes`, the set's texture slots; none with a frame missing (`0x494EA0`
/// plays an animation only with all of them).
fn flipbooks(bytes: &[u8], packs: &[&[u8]], hashes: &[u32]) -> Vec<Flipbook> {
    crate::texture_anim::parse(bytes)
        .into_iter()
        .filter_map(|animation| {
            let slot = hashes.iter().position(|&hash| hash == animation.base)?;
            let frames = animation
                .frames
                .iter()
                .map(|&hash| world_texture_decode::find_in_packs(packs, hash))
                .collect::<Option<Vec<_>>>()?;
            Some(Flipbook {
                animation,
                slot,
                frames,
            })
        })
        .collect()
}

/// Where a texture's faces come among the ones that blend over with no depth
/// written (pack blend 1, 3 and 4), 0 for every other. With no depth to sort
/// them their order is the picture, and the original's is its queue's
/// (`0x5CEB30`, `0x5CF420`): the pack's layer upward, the textures of its
/// second array after all of the first's. The sets' soft shadows are layer 3
/// and lie under the glass and the glows of layer 5.
fn over_rank(entry: &crate::world_tpk::WorldTextureEntry) -> u8 {
    if !matches!(entry.blend, 1 | 3 | 4) {
        return 0;
    }
    1 + entry.layer.clamp(0, 7) as u8 + if entry.late { 8 } else { 0 }
}

/// The padlock a locked slot's disc shows in the crib's Car Select
/// (`career_car_select::Turntable::Empty`): the solid `LOCK`, which no set
/// holds; it is the front end's own, in `FRONTEND/FrontB.lzc` beside the
/// race markers, with one texture, `TXT_FELOCK`. Drawn as its vertices
/// stand, a metre high: its record's own matrix (scale 0.07) is not used,
/// as the discs' is not. Its mesh flag `0x80` gives it the
/// cars' effect, `IDI_CAR_FX` (`0x5C58A0`): the set's lights light it, and
/// its vertices carry no baked light.
pub struct Lock {
    part: gizmo_nfs::NfsMeshPart,
    pub texture: Option<DecodedWorldTexture>,
}

impl Lock {
    /// Out of the front end's bundle, decompressed.
    pub fn parse(frontb: &[u8]) -> Option<Self> {
        const SOLIDS: u32 = 0x8013_4000;
        let part = top_chunks(frontb)
            .filter(|&(id, _)| id == SOLIDS)
            .find_map(|(_, solids)| {
                gizmo_nfs::parse_geometry(solids)
                    .ok()?
                    .into_iter()
                    .find(|part| part.name.eq_ignore_ascii_case("LOCK"))
            })?;
        let wanted: Vec<u32> = part.materials.iter().map(|run| run.hash.0).collect();
        let texture = top_chunks(frontb)
            .filter(|&(id, _)| id == crate::region_cook::CHUNK_TPK_CONTAINER)
            .find_map(|(_, pack)| {
                let tpk = crate::world_tpk::parse_world_tpk(pack).ok()?;
                let entry = wanted.iter().find_map(|&hash| tpk.entry(hash))?;
                world_texture_decode::decode_world_texture(pack, &tpk, entry).ok()
            });
        Some(Self { part, texture })
    }

    /// Its faces in its own space, `texture` the slot of its texture, lit
    /// by `harmonic` through its runs' materials for an eye at `eye` (both
    /// in its own space): what `0x4A7330` lights once for the discs'
    /// padlocks alike, at the set's origin.
    ///
    /// Ours: the light is stored in the vertices, as the set's is, for the
    /// pose and the view of the moment, where the original lights it again
    /// each frame; and the specular term, which the car's effect adds over
    /// the texture, is divided by the texture's mean colour, since the
    /// set's draw multiplies by the texture.
    pub fn triangles(
        &self,
        harmonic: &Harmonic,
        materials: &[CarMaterial],
        eye: [f32; 3],
        specular: f32,
        texture: Option<usize>,
    ) -> Vec<SourceTri> {
        let mean = self.texture.as_ref().map_or([1.0; 3], |texture| {
            let texels = (texture.rgba.len() / 4).max(1) as f32;
            [0, 1, 2].map(|channel| {
                let sum: f32 = texture
                    .rgba
                    .chunks_exact(4)
                    .map(|texel| f32::from(texel[channel]))
                    .sum();
                (sum / texels / 255.0).max(0.05)
            })
        });
        let shader_of = |hash: u32| {
            materials
                .iter()
                .find(|material| material.hash == hash)
                .or_else(|| {
                    materials
                        .iter()
                        .find(|material| material.hash == DEFAULT_MATERIAL)
                })
                .map_or(MISSING_SHADER, CarMaterial::shader)
        };
        let part = &self.part;
        let mut out = Vec::with_capacity(part.indices.len() / 3);
        for run in &part.materials {
            let surface = Surface {
                shader: shader_of(run.shader.0),
                base: [1.0; 3],
                texture_alpha: 1.0,
                translucent: false,
                alpha_per_texel: false,
                envmap: false,
            };
            // The set's draw doubles a vertex's light, so half of it.
            let light = |index: usize| -> u32 {
                let point = part.positions[index];
                let normal = part.normals.get(index).copied().unwrap_or([0.0, 0.0, 1.0]);
                let to_eye: [f32; 3] = std::array::from_fn(|axis| eye[axis] - point[axis]);
                let length = to_eye.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
                let (diffuse, added, _) = shade_split(
                    harmonic,
                    &surface,
                    normal,
                    to_eye.map(|v| v / length),
                    LightMode::Full,
                    specular,
                );
                let byte = |channel: usize| {
                    let value = diffuse[channel] + added[channel] / mean[channel];
                    (value * 0.5 * 255.0 + 0.5).clamp(0.0, 255.0) as u32
                };
                0xFF00_0000 | (byte(0) << 16) | (byte(1) << 8) | byte(2)
            };
            let end = run.index_offset + run.index_count;
            for tri in part
                .indices
                .get(run.index_offset..end)
                .unwrap_or_default()
                .chunks_exact(3)
            {
                let at = [0, 1, 2].map(|k| tri[k] as usize);
                if at.iter().any(|&index| index >= part.positions.len()) {
                    continue;
                }
                out.push(plain_triangle(
                    at.map(light),
                    at.map(|index| part.positions[index]),
                    at.map(|index| part.uvs.get(index).copied().unwrap_or([0.0; 2])),
                    texture,
                    WorldAlphaMode::OpaqueOrCutout,
                ));
            }
        }
        out
    }
}

/// A face of a set, or of the padlock in it, for `prepare_retained_world`:
/// lit by its vertices, colliding with nothing.
fn plain_triangle(
    vertex_light: [u32; 3],
    p: [[f32; 3]; 3],
    uv: [[f32; 2]; 3],
    texture: Option<usize>,
    mode: WorldAlphaMode,
) -> SourceTri {
    SourceTri {
        tint: 0x00FF_FFFF,
        light: crate::world_lights::face_light(vertex_light),
        vertex_light,
        p,
        uv,
        texture,
        base_color: [128, 128, 128],
        car_surface: None,
        preserve_alpha: mode != WorldAlphaMode::OpaqueOrCutout,
        alpha_mode: mode as u8,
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
        lod: 0,
        barrier: 0,
        section: 0,
        precull: crate::region_geometry::NO_PRECULL,
        cube_hidden: false,
    }
}

/// A bundle's top chunks: each one's id and its bytes with the header.
fn top_chunks(bytes: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let header = bytes.get(at..at.checked_add(8)?)?;
        let word =
            |k: usize| u32::from_le_bytes([header[k], header[k + 1], header[k + 2], header[k + 3]]);
        let end = at.checked_add(8)?.checked_add(word(4) as usize)?;
        let chunk = bytes.get(at..end)?;
        at = end;
        Some((word(0), chunk))
    })
}

/// A vertex colour as `0xAARRGGBB`: its alpha is the floor's reflectivity.
fn argb(colour: [u8; 4]) -> u32 {
    (u32::from(colour[3]) << 24)
        | (u32::from(colour[0]) << 16)
        | (u32::from(colour[1]) << 8)
        | u32::from(colour[2])
}

/// A set's file, read for [`ShopSet::parse_with`] in the parts it is made of
/// (ours, item 193): the solids' container, 0.1 to 0.2 MB, and each texture
/// pack, 2.1 MB the largest, where the file whole asks the heap for 2.9 to
/// 4.1 MB in one block.
#[derive(Default)]
pub struct SetFile {
    /// The solids' container and each pack, in the file's order, with their
    /// headers: each a file of its own.
    solids: Vec<u8>,
    packs: Vec<Vec<u8>>,
}

impl SetFile {
    /// `path` front to back; a set another borrows the packs of is read
    /// without its solids.
    pub fn read(path: impl AsRef<std::path::Path>, solids: bool) -> std::io::Result<Self> {
        use std::io::{Error, ErrorKind, Read, Seek, SeekFrom};
        /// The container of a file's solids, always its first chunk.
        const SOLIDS: u32 = 0x8013_4000;
        let mut file = std::fs::File::open(path)?;
        let mut left = file.metadata()?.len();
        let mut out = Self::default();
        while left >= 8 {
            let mut header = [0u8; 8];
            file.read_exact(&mut header)?;
            let id = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
            let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
            left -= 8;
            // A chunk past the file's end ends the walk, as the readers of
            // the whole do.
            if u64::from(size) > left {
                break;
            }
            left -= u64::from(size);
            let wanted = match id {
                SOLIDS => solids && out.solids.is_empty(),
                id => id == crate::region_cook::CHUNK_TPK_CONTAINER,
            };
            if !wanted {
                file.seek(SeekFrom::Current(i64::from(size)))?;
                continue;
            }
            let bytes = header.len() + size as usize;
            let mut chunk = Vec::new();
            chunk
                .try_reserve_exact(bytes)
                .map_err(|_| Error::new(ErrorKind::OutOfMemory, "out of memory"))?;
            chunk.extend_from_slice(&header);
            chunk.resize(bytes, 0);
            file.read_exact(&mut chunk[header.len()..])?;
            if id == SOLIDS {
                out.solids = chunk;
            } else {
                out.packs.push(chunk);
            }
        }
        Ok(out)
    }

    /// The set's own cube, its last pack, at `side` a side.
    pub fn cube(&self, side: usize) -> Option<crate::car_light::Environment> {
        self.packs
            .iter()
            .find_map(|pack| crate::car_light::cube_from_pack(pack, side))
    }
}

impl ShopSet {
    /// `global` is looked in after the set's own packs, as the original's
    /// lookup takes any loaded pack: the body shop's backdrop names
    /// `HEADLIGHTGLOW`, which only GLOBALB holds. `borrowed` is the set
    /// [`borrows`] names, its packs looked in after the set's own. `world`,
    /// the region's shared pool (`Y0`, `Location4\TempTextures.tpk`), loaded
    /// whenever the city is, last: the body shop's backdrop takes three of
    /// its textures from there (item 135).
    pub fn parse(
        name: &str,
        bytes: &[u8],
        borrowed: Option<&[u8]>,
        global: &[impl AsRef<[u8]>],
        world: Option<&[u8]>,
    ) -> Result<Self, String> {
        let mut textures = Vec::new();
        let packs: Vec<&[u8]> = [Some(bytes), borrowed]
            .into_iter()
            .flatten()
            .flat_map(crate::region_cook::tpk_containers)
            .collect();
        let mut take = |texture| {
            textures.push(texture);
            Ok(())
        };
        let mut set = Self::parse_parts(name, bytes, &packs, global, world, &mut take)?;
        set.textures = textures;
        set.flipbooks = flipbooks(bytes, &packs, &set.hashes);
        Ok(set)
    }

    /// [`ShopSet::parse`] with each texture given to `take` as it is
    /// decoded, in the order the faces' slots count them, and none kept: a
    /// shop's textures go up one at a time, where the set's packs and every
    /// decoded texture stood on the heap together (item 193). An error from
    /// `take` ends the parse.
    pub fn parse_with(
        name: &str,
        file: &SetFile,
        borrowed: Option<&SetFile>,
        global: &[impl AsRef<[u8]>],
        world: Option<&[u8]>,
        take: &mut dyn FnMut(DecodedWorldTexture) -> Result<(), String>,
    ) -> Result<Self, String> {
        let packs: Vec<&[u8]> = [Some(file), borrowed]
            .into_iter()
            .flatten()
            .flat_map(|file| file.packs.iter().map(Vec::as_slice))
            .collect();
        Self::parse_parts(name, &file.solids, &packs, global, world, take)
    }

    /// The order to draw one of the set's worlds' batches in: as they were
    /// laid out, those that blend over the room last by [`over_rank`], and
    /// within a rank by the texture first met, as the original's queue keeps
    /// its nodes.
    pub fn draw_order(&self, batches: &[crate::region_cook::RetainedBatch]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..batches.len()).collect();
        order.sort_by_key(|&index| {
            let slot = batches[index].texture.unwrap_or(0);
            match self.over_ranks.get(slot).copied().unwrap_or(0) {
                0 => (0, 0),
                rank => (rank, slot),
            }
        });
        order
    }

    /// `solids`, a file or its solids' container alone, with its textures out
    /// of `packs` first.
    fn parse_parts(
        name: &str,
        solids: &[u8],
        packs: &[&[u8]],
        global: &[impl AsRef<[u8]>],
        world: Option<&[u8]>,
        take: &mut dyn FnMut(DecodedWorldTexture) -> Result<(), String>,
    ) -> Result<Self, String> {
        let parts = gizmo_nfs::parse_geometry(solids).map_err(|e| format!("{name}: {e}"))?;
        let mut taken = 0usize;
        let mut refused = None::<String>;
        let mut slots = std::collections::HashMap::<u32, Option<(usize, WorldAlphaMode)>>::new();
        let mut over_ranks = Vec::new();
        let mut hashes = Vec::new();
        let mut missing_textures = 0usize;
        let mut missing = Vec::new();
        let mut triangles = Vec::new();
        let mut floor_triangles = Vec::new();
        let mut platform_base = Vec::new();
        let flags = solid_flags(solids);
        let disc_top = parts
            .iter()
            .find(|part| part.name.eq_ignore_ascii_case("DISC01"))
            .map_or(0.0, |part| part.bbox_max[2]);
        let disc_centre = parts
            .iter()
            .find(|part| part.name.eq_ignore_ascii_case("DISC01"))
            .map_or([0.0; 2], |part| {
                let centroid = gizmo_nfs::placement::part_centroid(part);
                let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
                let middle =
                    std::array::from_fn(|axis| 0.5 * (part.bbox_min[axis] + part.bbox_max[axis]));
                let placed = gizmo_nfs::placement::place_point(&part.transform, middle, apply);
                [placed[0], placed[1]]
            });
        let mut discs: [Vec<SourceTri>; 3] = Default::default();
        let mut discs_reflect = [false; 3];
        let mut floor_apart = Vec::new();
        for part in parts.iter().filter(|part| {
            DRAWN
                .iter()
                .chain(&DISCS)
                .chain(&[MIRRORED_ONLY])
                .any(|drawn| part.name.eq_ignore_ascii_case(drawn))
        }) {
            let disc = DISCS
                .iter()
                .position(|disc| part.name.eq_ignore_ascii_case(disc));
            let drawn = disc.is_some()
                || DRAWN
                    .iter()
                    .any(|drawn| part.name.eq_ignore_ascii_case(drawn));
            let mirrored_only = part.name.eq_ignore_ascii_case(MIRRORED_ONLY);
            let centroid = gizmo_nfs::placement::part_centroid(part);
            let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
            let place =
                |point: [f32; 3]| gizmo_nfs::placement::place_point(&part.transform, point, apply);
            let reflective = flags
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&part.name))
                .is_some_and(|(_, flags)| floor_reflection::reflects(*flags));
            if let Some(disc) = disc {
                discs_reflect[disc] = reflective;
            }
            let into = if reflective {
                &mut floor_triangles
            } else {
                &mut triangles
            };
            for material in &part.materials {
                let hash = material.hash.0;
                let slot = *slots.entry(hash).or_insert_with(|| {
                    let found = packs
                        .iter()
                        .copied()
                        .chain(global.iter().map(AsRef::as_ref))
                        .chain(world)
                        .find_map(|pack| {
                            let tpk = crate::world_tpk::parse_world_tpk(pack).ok()?;
                            let entry = tpk.entry(hash)?;
                            let texture =
                                world_texture_decode::decode_world_texture(pack, &tpk, entry)
                                    .ok()?;
                            let mode = PackBlend {
                                blend: entry.blend,
                                alpha_test: entry.alpha_test,
                            }
                            .alpha_mode();
                            Some((texture, mode, over_rank(entry)))
                        });
                    match found {
                        Some((texture, mode, rank)) => {
                            over_ranks.push(rank);
                            hashes.push(hash);
                            if refused.is_none() {
                                refused = take(texture).err();
                            }
                            taken += 1;
                            Some((taken - 1, mode))
                        }
                        None => {
                            missing_textures += 1;
                            missing.push(hash);
                            None
                        }
                    }
                });
                if let Some(error) = refused {
                    return Err(format!("{name}: {error}"));
                }
                let end = material.index_offset + material.index_count;
                let Some(run) = part.indices.get(material.index_offset..end) else {
                    continue;
                };
                for tri in run.chunks_exact(3) {
                    let index = |k: usize| tri[k] as usize;
                    if (0..3).any(|k| index(k) >= part.positions.len()) {
                        continue;
                    }
                    let colour = |k: usize| {
                        part.colours
                            .get(index(k))
                            .copied()
                            .map_or(0x0080_8080, argb)
                    };
                    let vertex_light = [colour(0), colour(1), colour(2)];
                    let tri = plain_triangle(
                        vertex_light,
                        [0, 1, 2].map(|k| place(part.positions[index(k)])),
                        [0, 1, 2].map(|k| part.uvs.get(index(k)).copied().unwrap_or([0.0; 2])),
                        slot.map(|(slot, _)| slot),
                        slot.map_or(WorldAlphaMode::OpaqueOrCutout, |(_, mode)| mode),
                    );
                    if let Some(disc) = disc {
                        discs[disc].push(tri.clone());
                    } else if reflective && drawn {
                        floor_apart.push(tri.clone());
                    }
                    if mirrored_only {
                        platform_base.push(tri);
                    } else if drawn {
                        into.push(tri);
                    }
                }
            }
        }
        if triangles.is_empty() && floor_triangles.is_empty() {
            return Err(format!("{name}: no faces"));
        }
        Ok(Self {
            name: name.to_string(),
            triangles,
            platform_base,
            floor_triangles,
            textures: Vec::new(),
            missing_textures,
            missing,
            disc_top,
            disc_centre,
            discs,
            discs_reflect,
            floor_apart,
            over_ranks,
            hashes,
            flipbooks: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The padlock out of the front end's bundle: its box, its faces, its
    /// texture, and lit as a car is, brighter on the side the crib's lights
    /// come from.
    #[test]
    fn the_padlock_is_the_front_end_s() {
        let (Ok(raw), Ok(globalb)) = (
            std::fs::read("../nfsu2/FRONTEND/FrontB.lzc"),
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
        ) else {
            return;
        };
        let frontb = gizmo_nfs::compression::decompress(&raw).expect("FrontB");
        let lock = Lock::parse(&frontb).expect("LOCK");
        let part = &lock.part;
        assert_eq!((part.positions.len(), part.indices.len()), (4054, 3508 * 3));
        assert_eq!(part.materials.len(), 5);
        let top = part.positions.iter().fold(0.0f32, |top, p| top.max(p[2]));
        // Its record's box says 0.997, a centimetre wider all round.
        assert!((top - 0.987).abs() < 0.001, "{top}");
        let texture = lock.texture.as_ref().expect("TXT_FELOCK");
        assert_eq!(texture.hash, 0x97AC_E3F2);
        let materials = crate::car_materials::parse_material_table(&globalb);
        for run in &part.materials {
            assert!(
                materials
                    .iter()
                    .any(|material| material.hash == run.shader.0),
                "{:08X}",
                run.shader.0
            );
        }
        let lights = lights_for(&set_lights(&frontb), "Crib01").expect("the crib's lights");
        let frame = |forward, left| crate::car_light::Frame {
            forward,
            left,
            up: [0.0, 0.0, 1.0],
        };
        // The camera in front of the platform, looking back at it.
        let harmonic = crate::car_light::car_harmonic_keys(
            &lights,
            &frame([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
            &frame([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            [0.0; 3],
            &[],
            &crate::car_light::Scales::ORIGINAL,
        );
        let faces = lock.triangles(&harmonic, &materials, [0.0, 6.0, 1.0], 1.0, Some(3));
        assert_eq!(faces.len(), 3508);
        assert!(faces.iter().all(|face| face.texture == Some(3)));
        let green: Vec<u32> = faces
            .iter()
            .flat_map(|face| face.vertex_light)
            .map(|light| light >> 8 & 0xFF)
            .collect();
        let (low, high) = (*green.iter().min().unwrap(), *green.iter().max().unwrap());
        let mean = green.iter().sum::<u32>() as f32 / green.len() as f32;
        println!(
            "LOCK {}x{} light {low} to {high}, mean {mean:.0} of 128",
            texture.width, texture.height
        );
        assert!(low < 64 && high > 100 && mean > 16.0, "{low} {high} {mean}");
        // One texture, in the four grid cells that meet at its origin.
        let world = crate::region_cook::prepare_retained_world(&faces).expect("the padlock");
        assert_eq!(world.batches.len(), 4);
    }

    /// The Car Specialties set draws every texture it names once it takes
    /// the Parts Shop's packs too: `PRTSHP_WALLS` is only there.
    #[test]
    fn the_specialties_set_borrows_its_walls() {
        const PLATFORMS: &str = "../nfsu2/FRONTEND/PLATFORMS";
        let (Ok(bytes), Some(lender)) = (
            std::fs::read(format!("{PLATFORMS}/AudioShop01.BIN")),
            borrows("AudioShop01"),
        ) else {
            return;
        };
        let Ok(borrowed) = std::fs::read(format!("{PLATFORMS}/{lender}.BIN")) else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let alone = ShopSet::parse("AudioShop01", &bytes, None, &global, None).expect("the set");
        assert_eq!(alone.missing, [0x30CC_AB02]);
        let set =
            ShopSet::parse("AudioShop01", &bytes, Some(&borrowed), &global, None).expect("the set");
        assert!(set.missing.is_empty(), "{:08X?}", set.missing);
        assert_eq!(set.textures.len(), alone.textures.len() + 1);
    }

    /// Every set's textures of pack blend 1 are drawn over the room with no
    /// depth written, not tested at 95/255 as cut-outs, and in the
    /// original's order: `GFE_GLASSRAIL`, the crib's glass, is all but
    /// invisible to the test, and the floors' soft shadows lose their edges.
    #[test]
    fn the_sets_glass_shadows_and_glows_blend_over() {
        use crate::world_lit::LitProgram;
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let mut over = 0;
        for name in [
            "AudioShop01",
            "CarLot01",
            "Crib01",
            "MegaloShop01",
            "PaintShop01",
            "PartsShop01",
            "PerfShop01",
            "Showroom",
        ] {
            let read =
                |name: &str| std::fs::read(format!("../nfsu2/FRONTEND/PLATFORMS/{name}.BIN"));
            let Ok(bytes) = read(name) else {
                return;
            };
            let lender = borrows(name).and_then(|lender| read(lender).ok());
            let set =
                ShopSet::parse(name, &bytes, lender.as_deref(), &global, None).expect("the set");
            let discs: Vec<SourceTri> = set.discs.iter().flatten().cloned().collect();
            for (part, faces) in [
                ("room", &set.triangles),
                ("floor", &set.floor_apart),
                ("discs", &discs),
                ("base", &set.platform_base),
            ] {
                let world = crate::region_cook::prepare_retained_world(faces).expect("the faces");
                let order = set.draw_order(&world.batches);
                let mut sorted = order.clone();
                sorted.sort_unstable();
                assert!(sorted.into_iter().eq(0..world.batches.len()));
                let mut last = (0, "");
                for &index in &order {
                    let batch = &world.batches[index];
                    let Some(slot) = batch.texture else {
                        assert_eq!(last.0, 0, "{name} {part}: after the blended ones");
                        continue;
                    };
                    let texture = &set.textures[slot];
                    let translucent =
                        crate::world_semantics::draws_translucent(texture.hash, texture.blend);
                    let program = crate::world_lit::program_for(batch, translucent);
                    let blends = matches!(texture.blend, 1 | 3 | 4);
                    assert_eq!(
                        program == Some(LitProgram::Translucent),
                        blends,
                        "{name} {part} {}: {program:?}",
                        texture.name
                    );
                    let rank = set.over_ranks[slot];
                    assert_eq!(rank != 0, blends, "{name} {part} {}", texture.name);
                    assert!(
                        rank >= last.0,
                        "{name} {part} {} after {}",
                        texture.name,
                        last.1
                    );
                    if blends && last.1 != texture.name {
                        println!("{name} {part}: {} at {rank}", texture.name);
                        over += 1;
                    }
                    last = (rank, &texture.name);
                }
            }
        }
        assert!(over >= 30, "{over} materials blended over");
    }

    /// The body shop's set: its four drawn solids, textured out of its own
    /// packs, `DISC01` where the car stands.
    #[test]
    fn the_body_shops_set_reads() {
        let Ok(bytes) = std::fs::read("../nfsu2/FRONTEND/PLATFORMS/PartsShop01.BIN") else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let set = ShopSet::parse("PartsShop01", &bytes, None, &global, None).expect("the set");
        let faces = set.triangles.len() + set.floor_triangles.len();
        assert!(faces > 4000, "{faces} faces");
        if !global.is_empty() {
            // `HEADLIGHTGLOW` from GLOBALB; three backdrop textures are the
            // city's (v57's `garage_set` said "missing 4").
            assert_eq!(set.missing, [0xB81F_130B, 0xF91D_2588, 0x1FF1_71DF]);
            // Item 135: they are Bayview's shared pool's, `Y0`, the first
            // record of every region's stream (`tpkfind`).
            if let Ok(l4ra) = std::fs::read("../nfsu2/TRACKS/L4RA.BUN") {
                let directory =
                    crate::track_streamer::parse_track_streamer(&l4ra).expect("L4RA's directory");
                let world =
                    crate::region_cook::read_y0(&directory, "../nfsu2/TRACKS/STREAML4RA.BUN")
                        .expect("Y0");
                let whole = ShopSet::parse("PartsShop01", &bytes, None, &global, Some(&world))
                    .expect("the set");
                assert!(whole.missing.is_empty(), "{:08X?}", whole.missing);
                assert_eq!(whole.textures.len(), set.textures.len() + 3);
            }
        }
        assert!(set.textures.len() > 10, "{} textures", set.textures.len());
        let textured = set
            .triangles
            .iter()
            .chain(&set.floor_triangles)
            .filter(|t| t.texture.is_some())
            .count();
        assert!(textured * 10 > faces * 9, "{textured} textured");
        assert!(
            (set.disc_top - 0.16).abs() < 0.01,
            "disc top {}",
            set.disc_top
        );
        // The car stands on it, as `0x4A6670` stands it, not at the origin.
        let spot = crate::garage_camera::CAR_SPOT;
        assert!(
            (set.disc_centre[0] - spot[0]).abs() < 0.05
                && (set.disc_centre[1] - spot[1]).abs() < 0.05,
            "disc at {:?}",
            set.disc_centre
        );
        assert_eq!(set_for(ShopKind::Body), Some("PartsShop01"));
        assert_eq!(view_class("HUMMER"), 1);
        assert_eq!(view_class("240SX"), 0);
    }

    /// The set lights as GARAGE.md 2.3 reads them: the body shop's three
    /// white lights, and the garage's first with its flag clear.
    #[test]
    fn the_sets_lights_read() {
        let Ok(raw) = std::fs::read("../nfsu2/FRONTEND/FrontB.lzc") else {
            return;
        };
        let frontb = gizmo_nfs::compression::decompress(&raw).expect("FrontB decompresses");
        let table = set_lights(&frontb);
        assert_eq!(table.len(), 10);
        let parts = lights_for(&table, "PartsShop01").expect("the body shop's");
        assert!(parts
            .iter()
            .all(|light| light.camera && light.rgb == [1.0; 3]));
        assert_eq!((parts[0].azimuth, parts[0].elevation), (149.0, 100.0));
        assert!((parts[0].intensity - 0.3).abs() < 1e-6);
        assert!((parts[1].intensity - 0.55).abs() < 1e-6);
        let crib = lights_for(&table, "Crib01").expect("the garage's");
        assert!(!crib[0].camera && crib[1].camera);
        assert!((crib[0].rgb[2] - 0.75).abs() < 1e-6);
    }

    /// The three discs apart of every set whose platform turns ([`TURNS`]
    /// and the showroom's), each round its place in
    /// `0x7F45AC` (within 0.1 m) and reflecting as the floor does; the
    /// floor without them `BACKDROP_FLOOR` alone.
    #[test]
    fn the_turning_platforms_discs_stand_apart() {
        for name in TURNS.into_iter().chain(["Showroom"]) {
            discs_stand_apart(name);
        }
    }

    fn discs_stand_apart(name: &str) {
        let Ok(bytes) = std::fs::read(format!("../nfsu2/FRONTEND/PLATFORMS/{name}.BIN")) else {
            return;
        };
        let set = ShopSet::parse(name, &bytes, None, &[[0u8; 0]; 0], None).expect("the set");
        let spots = crate::showroom::DISC_SPOTS;
        for (disc, spot) in set.discs.iter().zip(spots) {
            assert!(!disc.is_empty());
            let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
            for tri in disc {
                for p in tri.p {
                    for axis in 0..2 {
                        low[axis] = low[axis].min(p[axis]);
                        high[axis] = high[axis].max(p[axis]);
                    }
                }
            }
            for axis in 0..2 {
                let centre = 0.5 * (low[axis] + high[axis]);
                assert!((centre - spot[axis]).abs() < 0.1, "{centre} {spot:?}");
            }
        }
        assert_eq!(set.discs_reflect, [true; 3]);
        assert_eq!(
            set.floor_apart.len() + set.discs.iter().map(Vec::len).sum::<usize>(),
            set.floor_triangles.len()
        );
    }

    /// Every set's floor solids, `DISC01` and `BACKDROP_FLOOR`, carry the
    /// mesh flag `0x5C58A0` gives `IDI_WORLDREFLECT_FX`, and its room, the
    /// backdrop and the platform's base, does not (`shoplightprobe`).
    #[test]
    fn the_floors_reflect_in_every_set() {
        const PLATFORMS: &str = "../nfsu2/FRONTEND/PLATFORMS";
        for name in [
            "AudioShop01",
            "CarLot01",
            "Crib01",
            "MegaloShop01",
            "PaintShop01",
            "PartsShop01",
            "PerfShop01",
            "Showroom",
        ] {
            let Ok(bytes) = std::fs::read(format!("{PLATFORMS}/{name}.BIN")) else {
                continue;
            };
            let flags = solid_flags(&bytes);
            let flag_of = |solid: &str| {
                flags
                    .iter()
                    .find(|(found, _)| found == solid)
                    .map(|(_, flags)| *flags)
            };
            assert!(
                flag_of("DISC01").is_some_and(floor_reflection::reflects),
                "{name}: DISC01 {:?}",
                flag_of("DISC01")
            );
            assert!(
                flag_of("BACKDROP_FLOOR").is_some_and(floor_reflection::reflects),
                "{name}: BACKDROP_FLOOR {:?}",
                flag_of("BACKDROP_FLOOR")
            );
            for room in ["BACKDROP", "PLATFORMBASE"] {
                if let Some(flags) = flag_of(room) {
                    assert!(!floor_reflection::reflects(flags), "{name}: {room}");
                }
            }
        }
    }

    /// `PLATFORMBASE` in every set: out of the room the frame draws, its
    /// 144 faces kept for the floor's mirror, one opaque material, the
    /// platform's side band about the floor (`0x4A7330`: the frame's pass
    /// draws `BACKDROP`, `BACKDROP_FLOOR` and the discs; the mirror's
    /// `BACKDROP` and `PLATFORMBASE`).
    #[test]
    fn the_platforms_base_is_drawn_only_in_the_mirror() {
        const PLATFORMS: &str = "../nfsu2/FRONTEND/PLATFORMS";
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        for name in [
            "AudioShop01",
            "CarLot01",
            "Crib01",
            "MegaloShop01",
            "PaintShop01",
            "PartsShop01",
            "PerfShop01",
            "Showroom",
        ] {
            let Ok(bytes) = std::fs::read(format!("{PLATFORMS}/{name}.BIN")) else {
                continue;
            };
            let set = ShopSet::parse(name, &bytes, None, &global, None).expect("the set");
            assert_eq!(set.platform_base.len(), 144, "{name}");
            assert!(
                set.platform_base
                    .iter()
                    .all(|tri| tri.alpha_mode == WorldAlphaMode::OpaqueOrCutout as u8
                        && tri.texture.is_some()
                        && tri.p.iter().all(|p| (-0.07..0.21).contains(&p[2]))),
                "{name}"
            );
            // None of its faces is left in the room's.
            let first = &set.platform_base[0];
            assert!(!set.triangles.iter().any(|tri| tri.p == first.p), "{name}");
        }
    }

    /// The Graphics Shop's set split by effect: the floor's 1,800 faces
    /// (the three discs 480 each, `BACKDROP_FLOOR` 360) apart from the
    /// room's 2,735 (`BACKDROP`) and the platform's base's 144, which only
    /// the mirror draws; 4,679 as `garage_set` logs, and every vertex keeping
    /// its alpha: the floor's 0 to 50, the disc's 115 and 0 to 115, the
    /// platform's 0.
    #[test]
    fn the_graphics_shops_floor_keeps_its_reflectivity() {
        const PATH: &str = "../nfsu2/FRONTEND/PLATFORMS/PaintShop01.BIN";
        let Ok(bytes) = std::fs::read(PATH) else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let set = ShopSet::parse("PaintShop01", &bytes, None, &global, None).expect("the set");
        assert_eq!(set.floor_triangles.len(), 1800);
        assert_eq!(set.discs.each_ref().map(Vec::len), [480; 3]);
        assert_eq!(set.triangles.len(), 2735);
        assert_eq!(set.platform_base.len(), 144);
        let alpha = |tri: &SourceTri, vertex: usize| (tri.vertex_light[vertex] >> 24) as u8;
        let floor_alphas = set
            .floor_triangles
            .iter()
            .flat_map(|tri| (0..3).map(move |v| alpha(tri, v)))
            .collect::<Vec<_>>();
        assert!(floor_alphas.iter().all(|&a| a <= 115), "the floor's alpha");
        assert!(floor_alphas.contains(&115), "the disc's top");
        assert!(floor_alphas.iter().filter(|&&a| a > 0 && a <= 50).count() > 500);
        // The platform's base is not reflective; the room's walls are
        // opaque and carry no reflection since their effect is the world's.
        assert!(set
            .platform_base
            .iter()
            .all(|tri| (0..3).all(|v| alpha(tri, v) == 0)));
        // The colours the light pass multiplies by are untouched.
        let tri = &set.floor_triangles[0];
        assert_eq!(tri.light, crate::world_lights::face_light(tri.vertex_light));
    }
}
