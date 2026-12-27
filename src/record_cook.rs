//! Cooking one stream record on its own: the unit of per-record residency.
//!
//! A neighbourhood cook (`region_cook`) rebuilds eight overlapping records
//! every time the car crosses into a new one, and every cooked neighbourhood
//! stores the same records again. A cooked *record* is cooked once and holds
//! exactly the geometry that record owns, so the resident world can be a set
//! of records added and evicted one at a time, and the whole map fits on the
//! card once instead of eight times.
//!
//! # Ownership
//!
//! A record is cooked with its overlapping neighbours as **inputs**, because
//! a scenery definition may reference a solid a neighbour owns
//! (`world_region::build_world_region_impl` resolves solids across every
//! section it is given), but only the record's own sections are **emitted**.
//! A supplement object (a record above index 280, with no topology) belongs
//! to the record whose rectangle contains the centre of its bounds, decided
//! by `VitaResidencyIndex::target_record_at_position`; an object no
//! rectangle contains goes to the lowest-indexed record its bounds touch,
//! and a stray, whose bounds touch none, to the nearest record, which draws
//! it and lets nothing collide with it ([`stray_owner`]). Every triangle on
//! the map is therefore in exactly one file.
//!
//! A held record's are not (item 90, N5, [`cook_held`]): a panorama and a
//! far row's world objects are drawn from their own record, which the
//! runtime holds by the car's drivable section. A far row's objects still
//! collide in the record owning them, which cooks their faces for its
//! physics and leaves them out of its batches.
//!
//! # Textures
//!
//! A record's textures are referenced by hash and tiered by where the Vita
//! can find them at load time:
//!
//! - `Shared`: in `Y0`, the world's shared pool, which is resident for the
//!   whole session. Not stored.
//! - `Bank`: in an auxiliary bank (`X*`/`Y*` record) or a global pack, all
//!   resident for the whole session. Not stored.
//! - `Local`: in this record's own TPK or a neighbour's. Stored, compressed
//!   as the file ships it (DXT chain or P8 indices plus palette); RGBA only
//!   when there is nothing better, because `rgba_for_upload` regenerates it.
//!
//! # The file
//!
//! `cooked/v3/rec-NNN-<fingerprint>.vrec`: a header, then a **section
//! table** of `(id, offset, bytes, crc32)`, so a loader can read one section
//! straight into its destination and check it alone. The vertex, batch and
//! physics sections are raw `#[repr(C)]` arrays whose layouts are pinned by
//! tests, so a cached load is a read and a copy, not a decode.

use crate::collision_source::{CollisionSourceNames, COLLISION_SOURCE_NAME_LIMIT};
use crate::crc32;
use crate::original_barriers::{self, FenceCensus};
use crate::race_barriers;
use crate::region_cook::{
    self, ColorVertex, PrepareInputs, PreparedRetainedWorld, RetainedBatch, TextureVertex,
};
use crate::region_geometry::{build_physics_triangles, PhysicsTri, SourceTri};
use crate::vita_stream;
use crate::world;
use crate::world_region::{self, RegionTextureSource};
use crate::world_scene;
use crate::world_semantics;
use crate::world_texture_decode::{self, DecodedWorldTexture};
use crate::world_tpk;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::mem;
use std::time::Instant;

pub const COOKED_RECORD_MAGIC: &[u8; 8] = b"N2VREC10";
pub const COOKED_RECORD_VERSION: u32 = 1;
/// Where the device looks for cooked records.
///
/// `v12` for the build after v55: the garage beam's colour
/// (`world_semantics::GARAGE_BEAM_SCALE`).
///
/// `v11` for v55: `FREE_ROAM` enabled, and the shop beams, spotlights and
/// street posts it holds drawn (item 50).
///
/// `v10` for v54: the scenery the original's player view never draws is left
/// out, and the animated parts' copies are batched and listed on their own
/// (`ANIM_PARTS`) for world animation.
///
/// `v9` for v53: the original's breakable props are cooked on their own,
/// with a `PROPS` section, and the 87 unspawned members of `SMOKEABLE` stand.
///
/// `v8` for v52: the original's fence and breakable list change the physics
/// of every record.
///
/// `v7` for v51 as packaged: medians, standing terrain faces and light
/// fixtures change the physics of most records again.
///
/// `v6` for v51 before it was packaged: `close_terrain_steps` changes the physics of every record
/// holding terrain, which is nearly all of them.
///
/// Moved again to `v5` for v49, for the same reason: the neon collision
/// exclusion changes what every record holding a sign cooks to.
///
/// `v13` for the build after v56: the vertices' baked light (item 60).
///
/// `v14` for the build after v58: solid terrain steps a route crosses are
/// closed (item 79).
///
/// `v15` for the build after v60: the roads' reflectivity (item 57) and
/// the circuit's barriers (item 90).
///
/// `v17` for v66: the visible sections' panoramas (item 90).
///
/// `v16` for the build after v61: the original collision's heights read
/// right and its solid walls standing (item 106).
///
/// `v18` for v68: the preculler's masks (item 155).
///
/// `v19` for the build after v69: a cat's eye is no chassis wall (run 0133
/// mark 2).
///
/// `v20` for the build after v70: a race's barriers drawn and the stadium's
/// beams no walls.
///
/// `v21` for the build after v71: free roam's groups cooked apart, the
/// career's barriers switched by its stage (N21).
///
/// `v22` for the build after v72: each panorama and each far row a record of
/// its own, held by the car's drivable section (item 90, N5).
///
/// `v23` for the build after v73: the barriers' direction and the track
/// barriers' mirrors (item 184).
///
/// `v24` for the build after v75: Region B's trams as animated parts
/// (item 31, group 55).
///
/// `v25` for the build after v91.4: the scenery and the posts no record
/// held, and the cutouts in one band (`COOKED_SCHEMA_VERSION` 23). Its
/// stream excerpt holds the scenery's wooshes too.
///
/// Moved from `v3` to `v4` for v48. `COOKED_SCHEMA_VERSION` 2 already makes
/// the fingerprint, and so the filename, different, so v47's files would
/// simply never be matched. Moving the directory as well means the old set
/// can be deleted as a folder instead of leaving 279 MiB of unreachable
/// files sitting beside the new ones.
pub const COOKED_RECORD_DIRECTORY: &str = concat!(env!("NFSU2_DATA_ROOT"), "/cooked/v25");
/// A record is a few megabytes; anything past this is a corrupt length.
pub const COOKED_RECORD_MAXIMUM_BYTES: usize = 64 * 1024 * 1024;
/// How far past the record's own rectangle the neighbours it resolves solids
/// against are taken from. The same margin the neighbourhood cook uses.
pub const RESOLVE_MARGIN: f32 = 48.0;

/// Section ids in the file's table.
pub mod section {
    pub const META: u32 = 1;
    pub const PHYSICS: u32 = 2;
    pub const TEXTURED_VERTS: u32 = 3;
    pub const COLORED_VERTS: u32 = 4;
    pub const BATCHES: u32 = 5;
    pub const TEXTURE_REFS: u32 = 6;
    pub const LOCAL_TEXTURES: u32 = 7;
    pub const NAMES: u32 = 8;
    /// The breakable props. Optional: a file without it has none.
    pub const PROPS: u32 = 9;
    /// The animated parts' static copies. Optional: a file without it has
    /// none.
    pub const ANIM_PARTS: u32 = 10;
    /// The lamp coronas. Optional: a file without it has none.
    pub const FLARES: u32 = 11;
    /// The street lamps the car's light gathers. Optional: a file without
    /// it has none.
    pub const LAMPS: u32 = 12;
    /// The world effects' placements, raw. Optional: a file without it has
    /// none.
    pub const EFFECTS: u32 = 13;
    /// Each textured vertex's baked light, RGBA8 (item 60).
    pub const VERTEX_LIGHTS: u32 = 14;
    /// The preculler's masks, each batch's and each flare's (item 155).
    /// Optional: a file without it hides nothing.
    pub const PRECULL: u32 = 15;
}

/// Who cooked the file, for the run log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookedBy {
    Pc = 0,
    Vita = 1,
}

/// Where a texture the record binds is found at load time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureTier {
    /// The shared `Y0` pool.
    Shared = 0,
    /// An auxiliary bank or a global pack.
    Bank = 1,
    /// Stored in this file.
    Local = 2,
}

impl TextureTier {
    fn from_raw(raw: u8) -> Result<Self, String> {
        match raw {
            0 => Ok(Self::Shared),
            1 => Ok(Self::Bank),
            2 => Ok(Self::Local),
            other => Err(format!("cooked record texture tier {other} unknown")),
        }
    }
}

/// One texture slot the record's batches index.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureRef {
    pub hash: u32,
    pub tier: TextureTier,
    /// Whether the slot is uploaded with its alpha kept (cutouts, blends,
    /// and the roads, whose alpha is their reflectivity).
    pub preserve_alpha: bool,
    /// A road texture, blend 0 with the test byte 2: its alpha is the
    /// reflectivity the mirrored coronas are weighed by, and it draws opaque
    /// (`world_texture_decode::is_reflective`, item 57).
    pub reflective: bool,
    pub format: world_tpk::WorldTexFormat,
    pub width: u16,
    pub height: u16,
    pub name: String,
}

/// A record cooked and ready to encode, or decoded and ready to load.
pub struct CookedRecord {
    pub record: usize,
    pub name: String,
    pub section_number: u32,
    /// The record's topology rectangle, for the residency policy.
    pub rect: ([f32; 2], [f32; 2]),
    /// The records whose sections were inputs for solid resolution.
    pub neighbours: Vec<usize>,
    /// The supplement records that contributed objects.
    pub supplements: Vec<usize>,
    pub physics: Vec<PhysicsTri>,
    pub original_collision_triangles: usize,
    pub names: CollisionSourceNames,
    pub retained: PreparedRetainedWorld,
    pub texture_refs: Vec<TextureRef>,
    /// Payloads for the `Local` refs, keyed by slot.
    pub local_textures: Vec<(usize, DecodedWorldTexture)>,
    pub render_triangle_count: usize,
    /// How many of those came from the record's own sections rather than
    /// from supplements.
    pub primary_triangles: usize,
    pub textured_triangles: usize,
    pub cook_millis: u64,
    pub cooked_by: CookedBy,
    /// The breakable props whose faces are in `retained`, each batch naming
    /// its prop. See `smokeables`.
    pub props: Vec<crate::smokeables::CookedProp>,
    /// The animated parts whose faces are in `retained`, each batch naming
    /// its part. See `world_anim`.
    pub anim_parts: Vec<crate::world_anim::CookedAnimPart>,
    /// The record's own section's lamp coronas. See `world_flares`.
    pub flares: Vec<crate::world_flares::Flare>,
    /// Each flare's preculler mask, in step with `flares`: a light marker's
    /// is its instance's (`0x5D6862`), an index into
    /// `retained.precull_masks`; a lamp's is
    /// [`region_cook::NO_BATCH_PRECULL`] (`0x491860` reads no mask).
    pub flare_precull: Vec<u16>,
    /// The record's own section's street lamps, which light the car. See
    /// `car_light`.
    pub lamps: Vec<crate::car_light::Lamp>,
    /// The record's own sections' effect placements, raw `0xD0`-byte
    /// records as the stream holds them. See `world_effects`.
    pub effects: Vec<u8>,
}

impl CookedRecord {
    /// GPU bytes the two vertex buffers will take.
    pub fn gpu_vertex_bytes(&self) -> usize {
        self.retained.textured_vertices.len() * mem::size_of::<TextureVertex>()
            + self.retained.vertex_lights.len() * mem::size_of::<u32>()
            + self.retained.colored_vertices.len() * mem::size_of::<ColorVertex>()
    }

    /// CPU bytes the physics triangles take once resident.
    pub fn physics_bytes(&self) -> usize {
        self.physics.len() * mem::size_of::<PhysicsTri>()
    }

    /// Bytes of texture payload stored in the file.
    pub fn local_texture_bytes(&self) -> usize {
        self.local_textures
            .iter()
            .map(|(_, texture)| {
                texture.rgba.len()
                    + texture
                        .compressed
                        .as_ref()
                        .map_or(0, |compressed| compressed.payload.len())
                    + texture.paletted.as_ref().map_or(0, |paletted| {
                        paletted.indices.len() + paletted.palette_rgba.len()
                    })
            })
            .sum()
    }

    /// The preserve-alpha slots as the uploader wants them.
    pub fn preserve_alpha_slots(&self) -> BTreeSet<usize> {
        self.texture_refs
            .iter()
            .enumerate()
            .filter(|(_, reference)| reference.preserve_alpha)
            .map(|(slot, _)| slot)
            .collect()
    }
}

/// The physics triangle as the file stores it: the same fields as
/// `PhysicsTri`, in a fixed order with explicit padding, 56 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CookedPhysicsTri {
    pub p: [[f32; 3]; 3],
    pub collision_source: u32,
    pub collision_surface: u16,
    pub collision_flags: u16,
    pub collision_material: u16,
    pub collision_reference_flags: u16,
    pub drive_surface: u8,
    pub drive_surface_priority: u8,
    pub body_collision: u8,
    pub body_one_sided: u8,
    pub body_ledge_departure: u8,
    pub original_collision: u8,
    /// The race barriers' set, 0 for the static world (item 90).
    pub barrier: u16,
}

const _: () = assert!(mem::size_of::<CookedPhysicsTri>() == 56);
const _: () = assert!(mem::size_of::<TextureVertex>() == 20);
const _: () = assert!(mem::size_of::<ColorVertex>() == 16);

impl From<&PhysicsTri> for CookedPhysicsTri {
    fn from(triangle: &PhysicsTri) -> Self {
        Self {
            p: triangle.p,
            collision_source: triangle.collision_source,
            collision_surface: triangle.collision_surface,
            collision_flags: triangle.collision_flags,
            collision_material: triangle.collision_material,
            collision_reference_flags: triangle.collision_reference_flags,
            drive_surface: triangle.drive_surface as u8,
            drive_surface_priority: triangle.drive_surface_priority,
            body_collision: triangle.body_collision as u8,
            body_one_sided: triangle.body_one_sided as u8,
            body_ledge_departure: triangle.body_ledge_departure as u8,
            original_collision: triangle.original_collision as u8,
            barrier: triangle.barrier,
        }
    }
}

impl CookedPhysicsTri {
    fn into_physics(self) -> PhysicsTri {
        PhysicsTri {
            p: self.p,
            drive_surface: self.drive_surface != 0,
            drive_surface_priority: self.drive_surface_priority,
            body_collision: self.body_collision != 0,
            body_one_sided: self.body_one_sided != 0,
            body_ledge_departure: self.body_ledge_departure != 0,
            collision_source: self.collision_source,
            original_collision: self.original_collision != 0,
            collision_surface: self.collision_surface,
            collision_flags: self.collision_flags,
            collision_material: self.collision_material,
            collision_reference_flags: self.collision_reference_flags,
            barrier: self.barrier,
        }
    }
}

/// A retained batch as the file stores it, 48 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CookedBatch {
    /// `u32::MAX` for an untextured batch.
    pub texture: u32,
    pub vertex_offset: u32,
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub tint: u32,
    pub baked_light: u32,
    pub center: [f32; 3],
    pub radius: f32,
    pub alpha_mode: u8,
    pub backdrop: u8,
    pub debug_class: u8,
    /// 0 for the static world, else the prop's index plus one, so a file
    /// from before props reads as all static.
    pub prop: u8,
    /// 0, else the animated part's index plus one.
    pub anim_part: u8,
    /// The world detail it is drawn at (`world_scene::lod_shown`, N64).
    pub lod: u8,
    /// The race barriers' set, 0 for the static world (item 90).
    pub barrier: u16,
    /// A panorama's section, 0 for everything else (item 90).
    pub section: u16,
    /// 1 when the car's reflection cube leaves it out (item 14), in what
    /// was the struct's padding.
    pub cube_hidden: u8,
    pub reserved: u8,
}

const _: () = assert!(mem::size_of::<CookedBatch>() == 52);

impl CookedBatch {
    fn from_batch(batch: &RetainedBatch) -> Result<Self, String> {
        let narrow = |value: usize, what: &str| {
            u32::try_from(value).map_err(|_| format!("cooked batch {what} exceeds u32"))
        };
        Ok(Self {
            texture: batch
                .texture
                .map_or(Ok(u32::MAX), |slot| narrow(slot, "texture"))?,
            vertex_offset: narrow(batch.vertex_offset, "vertex offset")?,
            vertex_count: narrow(batch.vertex_count, "vertex count")?,
            triangle_count: narrow(batch.triangle_count, "triangle count")?,
            tint: batch.tint,
            baked_light: batch.baked_light,
            center: batch.center,
            radius: batch.radius,
            alpha_mode: batch.alpha_mode,
            backdrop: batch.backdrop as u8,
            debug_class: batch.debug_class,
            prop: match batch.prop {
                None => 0,
                Some(index) if index < 255 => index as u8 + 1,
                Some(index) => {
                    return Err(format!(
                        "cooked batch prop {index} exceeds the 254 a record can carry"
                    ))
                }
            },
            anim_part: match batch.anim_part {
                None => 0,
                Some(index) if index < 255 => index as u8 + 1,
                Some(index) => {
                    return Err(format!(
                        "cooked batch animated part {index} exceeds the 254 a record can carry"
                    ))
                }
            },
            lod: batch.lod,
            barrier: batch.barrier,
            section: batch.section,
            cube_hidden: u8::from(batch.cube_hidden),
            reserved: 0,
        })
    }

    fn into_batch(self) -> RetainedBatch {
        RetainedBatch {
            texture: (self.texture != u32::MAX).then_some(self.texture as usize),
            alpha_mode: self.alpha_mode,
            backdrop: self.backdrop != 0,
            tint: self.tint,
            debug_class: self.debug_class,
            prop: (self.prop != 0).then(|| (self.prop - 1) as u16),
            anim_part: (self.anim_part != 0).then(|| (self.anim_part - 1) as u16),
            barrier: self.barrier,
            lod: self.lod,
            section: self.section,
            precull: region_cook::NO_BATCH_PRECULL,
            cube_hidden: self.cube_hidden != 0,
            baked_light: self.baked_light,
            vertex_offset: self.vertex_offset as usize,
            vertex_count: self.vertex_count as usize,
            triangle_count: self.triangle_count as usize,
            center: self.center,
            radius: self.radius,
        }
    }
}

/// The bytes of a plain-old-data slice, as the file stores them.
fn pod_bytes<T: Copy>(values: &[T]) -> &[u8] {
    // Every T here is `#[repr(C)]` with no compiler padding (the layout
    // asserts above) and only integer and float fields, so its bytes are all
    // initialised and any bit pattern reads back as a valid value.
    unsafe { std::slice::from_raw_parts(values.as_ptr() as *const u8, mem::size_of_val(values)) }
}

/// A plain-old-data slice read back from the file, with the length checked.
fn pod_vec<T: Copy>(bytes: &[u8], count: usize, what: &str) -> Result<Vec<T>, String> {
    let size = mem::size_of::<T>();
    let expected = count
        .checked_mul(size)
        .ok_or_else(|| format!("cooked record {what} count overflow"))?;
    if bytes.len() != expected {
        return Err(format!(
            "cooked record {what} holds {} bytes for {} records of {}",
            bytes.len(),
            count,
            size
        ));
    }
    let mut out = Vec::<T>::new();
    out.try_reserve_exact(count)
        .map_err(|error| format!("cooked record {what} reserve failed: {error}"))?;
    // Same argument as `pod_bytes`: T is padding-free repr(C) of plain
    // fields, so copying the bytes in is a complete initialisation.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out.as_mut_ptr() as *mut u8, expected);
        out.set_len(count);
    }
    Ok(out)
}

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }
    fn u16(&mut self, value: u16) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn f32(&mut self, value: f32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    fn count(&mut self, value: usize, what: &str) -> Result<(), String> {
        self.u32(u32::try_from(value).map_err(|_| format!("cooked record {what} exceeds u32"))?);
        Ok(())
    }
    fn bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.count(bytes.len(), "byte block")?;
        self.0.extend_from_slice(bytes);
        Ok(())
    }
    fn string(&mut self, value: &str) -> Result<(), String> {
        self.bytes(value.as_bytes())
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(count)
            .ok_or_else(|| "cooked record read overflow".to_string())?;
        let bytes = self
            .bytes
            .get(self.at..end)
            .ok_or_else(|| "cooked record truncated".to_string())?;
        self.at = end;
        Ok(bytes)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, String> {
        let value = f32::from_le_bytes(self.take(4)?.try_into().unwrap());
        value
            .is_finite()
            .then_some(value)
            .ok_or_else(|| "cooked record contains a non-finite float".to_string())
    }
    fn bytes(&mut self, maximum: usize) -> Result<Vec<u8>, String> {
        let count = self.u32()? as usize;
        if count > maximum {
            return Err(format!("cooked record block {count} exceeds {maximum}"));
        }
        Ok(self.take(count)?.to_vec())
    }
    fn string(&mut self, maximum: usize) -> Result<String, String> {
        String::from_utf8(self.bytes(maximum)?)
            .map_err(|_| "cooked record contains invalid UTF-8".to_string())
    }
    fn done(&self) -> Result<(), String> {
        (self.at == self.bytes.len())
            .then_some(())
            .ok_or_else(|| "cooked record section has trailing bytes".to_string())
    }
}

fn format_raw(format: world_tpk::WorldTexFormat) -> u32 {
    match format {
        world_tpk::WorldTexFormat::P8 => 0x0000_0029,
        world_tpk::WorldTexFormat::Dxt1 => 0x3154_5844,
        world_tpk::WorldTexFormat::Dxt3 => 0x3354_5844,
        world_tpk::WorldTexFormat::Dxt5 => 0x3554_5844,
        world_tpk::WorldTexFormat::Unknown(raw) => raw,
    }
}

/// The file name a record is cooked under.
pub fn record_path(directory: &str, record: usize, fingerprint: u64) -> String {
    format!("{directory}/rec-{record:03}-{fingerprint:016X}.vrec")
}

/// A backward race turns every track barrier round (item 184, `0x5DB4B0`:
/// an instance flagged `0x0200` has its local X axis negated): each is
/// cooked both ways, as placed for a forward run and mirrored for a
/// backward one, and a run keeps its own (`race_barriers::On::stands`).
/// The copy keeps the instance's bounds, as the original's does.
fn mirror_track_barriers(region: &mut world_region::WorldRegion) {
    for section in &mut region.sections {
        let mut mirrored = Vec::new();
        for object in &mut section.objects {
            if object.flags & race_barriers::MIRRORED_BACKWARD == 0 {
                continue;
            }
            let mut copy = object.clone();
            object.barrier |= race_barriers::TAG_FORWARD;
            copy.barrier |= race_barriers::TAG_BACKWARD;
            copy.rotation[0] = copy.rotation[0].map(|axis| -axis);
            mirrored.push(copy);
        }
        section.objects.extend(mirrored);
    }
}

/// The world detail switch (N64): an instance whose definition's normal
/// mesh (`+0x24`) differs from its high one (`+0x20`) is cooked both ways,
/// the high copy drawn at the high detail and the normal copy at the low,
/// the normal copy never collided with nor a prop's or a running part's
/// (`region_cook`). The original's main view draws the high mesh at World
/// Detail 2 or 3 where the projected size scores high (O6) and the normal
/// one otherwise; the switch takes one or the other everywhere (ours).
fn world_detail_copies(region: &mut world_region::WorldRegion) {
    for section in &mut region.sections {
        let mut copies = Vec::new();
        for object in &mut section.objects {
            let Some(normal) = object.normal_mesh else {
                continue;
            };
            let mut copy = object.clone();
            copy.mesh_index = normal;
            copy.lod = world_scene::LOD_NORMAL;
            copy.normal_mesh = None;
            object.lod = world_scene::LOD_HIGH;
            copies.push(copy);
        }
        section.objects.extend(copies);
    }
}

/// Which record a supplement object belongs to: the one whose rectangle
/// holds the centre of its bounds, else the lowest-indexed one its bounds
/// touch.
fn supplement_owner(
    residency_index: &crate::vita_residency::VitaResidencyIndex,
    object: &world_scene::SceneObject,
) -> Option<usize> {
    let bounds = world_semantics::bounds_xy(object.bounds_min, object.bounds_max)?;
    let centre = [
        (bounds.0[0] + bounds.1[0]) * 0.5,
        (bounds.0[1] + bounds.1[1]) * 0.5,
    ];
    if let Some(owner) = residency_index.target_record_at_position(centre) {
        return Some(owner);
    }
    residency_index.records().find(|&record| {
        residency_index
            .section(record)
            .is_some_and(|section| world_semantics::bounds_intersect(section.bounds(), bounds))
    })
}

/// The record drawing a supplement object that touches no record's
/// rectangle ([`supplement_owner`] has none for it): the nearest one, the
/// lowest-indexed on a tie. Forty of Bayview's objects are strays, up to
/// 59 m off (four walls of trees, the Averson Hotel's sign, the casino's
/// searchlights and lit windows), and the grass, the concrete and the far
/// buildings round the test tracks; the original draws them, its sections'
/// visible lists naming their containers whatever their collision covers.
///
/// Nothing collides with one: past every record's collision rectangle the
/// original has no polygon, so no car of its stands there.
fn stray_owner(
    residency_index: &crate::vita_residency::VitaResidencyIndex,
    object: &world_scene::SceneObject,
) -> Option<usize> {
    let bounds = world_semantics::bounds_xy(object.bounds_min, object.bounds_max)?;
    residency_index
        .nearest_record(bounds)
        .filter(|&(_, away)| away > 0.0)
        .map(|(record, _)| record)
}

/// What a record is cooked from: its region, and every triangle it emits
/// with the terrain closure already applied. [`cook_record`] turns this into
/// the file; a probe reads it to see exactly what the cook saw.
pub struct RecordSources {
    pub rect: ([f32; 2], [f32; 2]),
    pub neighbours: Vec<usize>,
    pub target_bytes: Vec<u8>,
    pub supplements: Vec<crate::vita_supplements::LoadedSupplement>,
    pub region: world_region::WorldRegion,
    pub triangles: Vec<SourceTri>,
    pub names: CollisionSourceNames,
    /// How many of `triangles` came from the record's own sections; the
    /// supplement objects it owns follow them, and then the strays it draws
    /// ([`stray_owner`]).
    pub primary_triangles: usize,
    /// `region.sections[..own_sections]` are the record's own, and
    /// `[own_sections..resolve_sections]` its neighbours'; the supplements
    /// follow.
    pub own_sections: usize,
    pub resolve_sections: usize,
    /// The original's free-roam fence in this record's collision, stood on
    /// the ground beside it. See [`original_barriers`].
    pub fence_walls: Vec<PhysicsTri>,
    pub fence_census: FenceCensus,
    /// The breakable props this record owns. See `smokeables`.
    pub props: Vec<crate::smokeables::CookedProp>,
    /// The animated parts' static copies this record owns. See `world_anim`.
    pub anim_parts: Vec<crate::world_anim::CookedAnimPart>,
    /// The record's own section's lamp coronas. See `world_flares`.
    pub flares: Vec<crate::world_flares::Flare>,
    /// Each flare's preculler key (`SourceTri::precull`), in step with
    /// `flares`.
    pub flare_precull: Vec<u32>,
    /// The record's own section's street lamps. See `car_light`.
    pub lamps: Vec<crate::car_light::Lamp>,
    /// The record's own sections' effect placements. See `world_effects`.
    pub effects: Vec<u8>,
}

/// The street lamps in a section's own `0x135003` table that `0x4893A0`
/// gathers for the car: enabled (byte `+7` is 1) and a point or spot light
/// (type byte `+4` 2 or 3). Every one of Bayview's 2,234 is.
pub fn car_lamps(section: &[u8]) -> Vec<crate::car_light::Lamp> {
    crate::world_lights::parse_world_lights(section)
        .into_iter()
        .filter(|light| matches!(light.kind & 0xFF, 2 | 3) && light.kind >> 24 == 1)
        .map(|light| crate::car_light::Lamp {
            position: light.position,
            colour: light
                .colour
                .map(|value| (value * 255.0).round().clamp(0.0, 255.0) as u8),
            inner: light.inner_radius,
            outer: light.outer_radius,
        })
        .collect()
}

/// Builds a record's region and extracts what it emits. See the module doc
/// for the ownership rule.
pub fn record_sources(inputs: &PrepareInputs<'_>, record: usize) -> Result<RecordSources, String> {
    let directory = inputs.directory;
    let target = directory
        .record(record)
        .ok_or_else(|| format!("record {record} missing"))?;
    let rect = inputs
        .residency_index
        .section(record)
        .ok_or_else(|| format!("record {record} has no topology rectangle"))?
        .bounds();

    // Inputs: this record first, then every neighbour it may borrow a solid
    // from, then the supplements that reach into its rectangle or hold a
    // stray nearest it.
    let target_bytes = vita_stream::read_stream_record(inputs.stream_path, target)?;
    let neighbours = inputs
        .residency_index
        .overlap_record_indices_with_margin(record, RESOLVE_MARGIN)?
        .into_iter()
        .filter(|&other| other != record)
        .collect::<Vec<_>>();
    let mut neighbour_bytes = Vec::with_capacity(neighbours.len());
    for &other in &neighbours {
        let other_record = directory
            .record(other)
            .ok_or_else(|| format!("record {other} missing"))?;
        neighbour_bytes.push(vita_stream::read_stream_record(
            inputs.stream_path,
            other_record,
        )?);
    }
    let supplements = inputs.supplemental_index.load_for_record(
        directory,
        inputs.stream_path,
        inputs.residency_index,
        record,
        inputs.visible,
    )?;

    let mut region_inputs = Vec::<(&[u8], usize)>::new();
    let own_sections = world::scenery_container_count(&target_bytes).map_err(|e| e.to_string())?;
    for scenery_index in 0..own_sections {
        region_inputs.push((&target_bytes[..], scenery_index));
    }
    for bytes in &neighbour_bytes {
        let count = world::scenery_container_count(bytes).map_err(|e| e.to_string())?;
        for scenery_index in 0..count {
            region_inputs.push((&bytes[..], scenery_index));
        }
    }
    let resolve_sections = region_inputs.len();
    for supplement in &supplements {
        for &scenery_index in &supplement.scenery_indices {
            region_inputs.push((&supplement.bytes[..], scenery_index));
        }
    }

    let mut region = world_region::build_world_region_with_global_textures(
        &region_inputs,
        inputs.y0_bytes,
        inputs.auxiliary_tpk_bytes,
        inputs.global_tpk_bytes,
    )
    .map_err(|e| e.to_string())?;
    // The switchable groups as their switch leaves them, a race's barriers
    // and free roam's `FREE_ROAM` and career barriers, each carrying its
    // groups' tag for the runtime to keep or not (items 50 and 90, N21).
    if let Some(barriers) = inputs.barriers.filter(|barriers| !barriers.is_empty()) {
        for section in &mut region.sections {
            let number = section.section_number;
            for object in &mut section.objects {
                let (bits, flags) = barriers.instance(number, object.instance_index, object.flags);
                object.barrier = bits;
                object.flags = flags;
            }
        }
    }
    mirror_track_barriers(&mut region);
    world_detail_copies(&mut region);

    // What the original draws (item 90, `drivable_sections`): a supplement
    // section that no drivable section lists is never drawn (Region G's
    // `TRN_PANARAMAB_01`, which drew as a slope of hills over the drift
    // track). A panorama is never a primary record's: it is cooked on its
    // own ([`cook_held`]) and held by the car's drivable section, as
    // the original's streamer holds it (`panorama_hold`, N5).
    let numbers: Vec<u16> = region
        .sections
        .iter()
        .map(|section| section.section_number as u16)
        .collect();
    let listed = listed_sections(inputs.visible);
    // A far row's supplement sections (item 90, N5): their objects collide
    // here and are drawn from their own record ([`cook_held`]), so their
    // faces carry their scene for [`cook_record`] to leave out of the
    // batches.
    let far = far_sections(&numbers, resolve_sections, inputs.visible);
    let shown = |section_index: usize, object: &world_scene::SceneObject, own: bool| -> bool {
        if world_semantics::is_drawable_backdrop(&object.scenery_name) {
            return false;
        }
        let Some(&number) = numbers.get(section_index) else {
            return true;
        };
        own || inputs.visible.is_none() || listed.contains(&number)
    };
    // Ownership: own sections emit everything, neighbour sections emit
    // nothing, supplement sections emit the objects this record owns.
    let residency_index = inputs.residency_index;
    let admit_primary = |section_index: usize, object: &world_scene::SceneObject| {
        section_index < own_sections && shown(section_index, object, true)
    };
    let admit_supplement = |section_index: usize, object: &world_scene::SceneObject| {
        section_index >= resolve_sections
            && supplement_owner(residency_index, object) == Some(record)
            && shown(section_index, object, false)
    };
    // Not a far row's, which its own record draws ([`cook_held`]).
    let admit_stray = |section_index: usize, object: &world_scene::SceneObject| {
        section_index >= resolve_sections
            && !far[section_index]
            && stray_owner(residency_index, object) == Some(record)
            && shown(section_index, object, false)
    };
    let capacity =
        region_cook::placed_triangle_upper_bound(&region, &admit_primary, inputs.animation)?
            + region_cook::placed_triangle_upper_bound(
                &region,
                &admit_supplement,
                inputs.animation,
            )?
            + region_cook::placed_triangle_upper_bound(&region, &admit_stray, inputs.animation)?;
    let mut triangles = Vec::<SourceTri>::new();
    triangles.try_reserve_exact(capacity).map_err(|error| {
        format!(
            "record {record} triangle reserve failed count={capacity} bytes={} error={error}",
            capacity.saturating_mul(mem::size_of::<SourceTri>()),
        )
    })?;
    // The breakable props, out of the spawner packs in every record the
    // region was built from: a pack sits in its own record's bytes, and a
    // supplement's props are in the supplement's.
    let breakables = inputs.scenery.map(|groups| {
        let mut spawners = crate::smokeables::parse_spawners(&target_bytes);
        for bytes in &neighbour_bytes {
            spawners.extend(crate::smokeables::parse_spawners(bytes));
        }
        for supplement in &supplements {
            spawners.extend(crate::smokeables::parse_spawners(&supplement.bytes));
        }
        crate::smokeables::Breakables::resolve(spawners, groups)
    });
    let mut props = Vec::<crate::smokeables::CookedProp>::new();
    let mut anim_parts = Vec::<crate::world_anim::CookedAnimPart>::new();
    let mut names = CollisionSourceNames::default();
    let mut ignore = |_: usize, _: usize, _: u32| {};
    region_cook::extract_source_triangles(
        &region,
        &admit_primary,
        breakables.as_ref(),
        &mut triangles,
        &mut props,
        inputs.animation,
        &mut anim_parts,
        &mut names,
        &mut ignore,
    )?;
    // The primary geometry once: a world-detail copy (N64) is the same
    // instance's other mesh.
    let primary_triangles = triangles
        .iter()
        .filter(|triangle| triangle.lod != world_scene::LOD_NORMAL)
        .count();
    region_cook::extract_source_triangles_tagged(
        &region,
        &admit_supplement,
        &|section_index| far[section_index],
        breakables.as_ref(),
        &mut triangles,
        &mut props,
        inputs.animation,
        &mut anim_parts,
        &mut names,
        &mut ignore,
    )?;
    // The strays are drawn and no more.
    let strays = triangles.len();
    region_cook::extract_source_triangles(
        &region,
        &admit_stray,
        breakables.as_ref(),
        &mut triangles,
        &mut props,
        inputs.animation,
        &mut anim_parts,
        &mut CollisionSourceNames::default(),
        &mut ignore,
    )?;
    for triangle in &mut triangles[strays..] {
        triangle.drive_surface = false;
        triangle.drive_surface_priority = 0;
        triangle.body_collision = false;
        triangle.route_partition = false;
    }

    // Terrain faces the extraction opened provisionally are decided here,
    // against the ground on either side of each, and the original's fence is
    // stood on the same ground. The neighbours' ground is read too: a cap on
    // the record's edge has its other side in the next record, and without it
    // would read as the rim of the map and be closed across the road.
    let mut ground = region_cook::ground_of(&triangles);
    let admit_neighbour = move |section_index: usize, _: &world_scene::SceneObject| {
        section_index >= own_sections && section_index < resolve_sections
    };
    // Reserved to its bound and refused, never grown: run 0244's device cook
    // aborted doubling this from empty (2,031,616 bytes, item 193).
    let neighbour_capacity =
        region_cook::placed_triangle_upper_bound(&region, &admit_neighbour, inputs.animation)?;
    let mut neighbour_triangles = Vec::<SourceTri>::new();
    neighbour_triangles
        .try_reserve_exact(neighbour_capacity)
        .map_err(|error| {
            format!(
                "record {record} neighbour triangle reserve failed count={neighbour_capacity} bytes={} error={error}",
                neighbour_capacity.saturating_mul(mem::size_of::<SourceTri>()),
            )
        })?;
    let mut neighbour_names = CollisionSourceNames::default();
    region_cook::extract_source_triangles(
        &region,
        &admit_neighbour,
        None,
        &mut neighbour_triangles,
        &mut Vec::new(),
        inputs.animation,
        &mut Vec::new(),
        &mut neighbour_names,
        &mut ignore,
    )?;
    ground.extend(region_cook::ground_of(&neighbour_triangles));
    drop(neighbour_triangles);
    if triangles.iter().any(|triangle| triangle.route_partition) {
        region_cook::close_terrain_steps(&mut triangles, &ground, inputs.routes);
    }
    let grid = region_cook::GroundGrid::new(&ground);
    let ground_at = |point: [f32; 2]| grid.heights(point);
    let mut fence_walls = Vec::<PhysicsTri>::new();
    let mut fence_census = FenceCensus::default();
    // The original's solid walls' name, for the run log (item 106).
    names.record(
        crate::region_geometry::ORIGINAL_WALL_SOURCE,
        "ORIGINAL_WALL",
        "1214",
    );
    // A record with no `0x34134` has no fence; that is not this function's
    // error to raise, `build_physics_triangles` decides it.
    for bytes in std::iter::once(target_bytes.as_slice()).chain(
        supplements
            .iter()
            .map(|supplement| supplement.bytes.as_slice()),
    ) {
        if let Ok(census) =
            original_barriers::append_fence_walls(bytes, &ground_at, &mut names, &mut fence_walls)
        {
            fence_census.add(census);
        }
        // And the walls a race stands, which carry their groups' bits.
        if let Some(barriers) = inputs.barriers.filter(|barriers| !barriers.is_empty()) {
            let _ = original_barriers::append_barrier_walls(
                bytes,
                &|group| barriers.polygon_bits(group),
                &ground_at,
                &mut names,
                &mut fence_walls,
            );
        }
    }
    drop(grid);
    drop(ground);

    // The record's own section's lamp coronas, out of its own bytes.
    let mut flares = crate::world_flares::parse_flares(&target_bytes);
    let mut flare_precull = vec![crate::region_geometry::NO_PRECULL; flares.len()];
    // And the light markers' flares (the traffic lights, the reflectors):
    // one on each marker of every instance this record draws, as the
    // scenery culler spawns them, the solids out of every record the region
    // was built from.
    let mut marker_solids = std::collections::HashMap::new();
    for bytes in std::iter::once(target_bytes.as_slice())
        .chain(neighbour_bytes.iter().map(Vec::as_slice))
        .chain(
            supplements
                .iter()
                .map(|supplement| supplement.bytes.as_slice()),
        )
        .chain(inputs.auxiliary_tpk_bytes.iter().copied())
    {
        crate::world_flares::parse_marker_solids(bytes, &mut marker_solids);
    }
    if !marker_solids.is_empty() {
        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(solid) = marker_solids.get(&object.solid_hash) else {
                    continue;
                };
                // A race's barrier stands only when its race runs; a track
                // barrier of the static world spawns its markers as placed.
                if race_barriers::switched(object.barrier)
                    || object.barrier & race_barriers::TAG_BACKWARD != 0
                    || object.lod == world_scene::LOD_NORMAL
                {
                    continue;
                }
                let admitted = |admit: &dyn Fn(usize, &world_scene::SceneObject) -> bool| {
                    region_cook::object_is_placed(
                        &region,
                        section_index,
                        section,
                        object,
                        admit,
                        inputs.animation,
                    )
                    .map(|placed| placed.is_some())
                };
                if admitted(&admit_primary)?
                    || admitted(&admit_supplement)?
                    || admitted(&admit_stray)?
                {
                    flares.extend(crate::world_flares::marker_flares(
                        solid,
                        object.position,
                        object.rotation,
                    ));
                    // Spawned only for an instance the mask has passed
                    // (`0x5D6862`), so hidden with it.
                    flare_precull.resize(
                        flares.len(),
                        crate::region_geometry::precull_key(
                            section_index,
                            object.preculler_index,
                            &section.precull_masks,
                        ),
                    );
                }
            }
        }
    }
    let lamps = car_lamps(&target_bytes);
    // And its effect placements (item 55), raw.
    let effects = crate::world_effects::raw_placements(&target_bytes);
    Ok(RecordSources {
        rect,
        neighbours,
        target_bytes,
        supplements,
        region,
        triangles,
        names,
        primary_triangles,
        own_sections,
        resolve_sections,
        fence_walls,
        fence_census,
        props,
        anim_parts,
        flares,
        flare_precull,
        lamps,
        effects,
    })
}

/// Cooks one record. See the module doc for what is emitted and why.
pub fn cook_record(
    inputs: &PrepareInputs<'_>,
    record: usize,
    cooked_by: CookedBy,
) -> Result<CookedRecord, String> {
    let started = Instant::now();
    let target = inputs
        .directory
        .record(record)
        .ok_or_else(|| format!("record {record} missing"))?;
    let RecordSources {
        rect,
        neighbours,
        target_bytes,
        supplements,
        region,
        triangles,
        names,
        primary_triangles,
        fence_walls,
        props,
        anim_parts,
        flares,
        flare_precull,
        lamps,
        effects,
        ..
    } = record_sources(inputs, record)?;

    let supplement_collision = supplements
        .iter()
        .map(|supplement| supplement.bytes.as_slice())
        .collect::<Vec<_>>();
    let polygon_bits = |group: u8| {
        inputs
            .barriers
            .map_or(Some(0), |barriers| barriers.polygon_bits(group))
    };
    let (mut physics, original_collision_triangles) = build_physics_triangles(
        &triangles,
        std::slice::from_ref(&target_bytes),
        &supplement_collision,
        &polygon_bits,
    )?;
    let original_collision_triangles = original_collision_triangles + fence_walls.len();
    physics.extend(fence_walls);

    // A far row's faces collide here and are drawn from their own record
    // (item 90, N5, [`cook_held`]); its breakable props and animated parts
    // stay, since this record's runtime moves them.
    let mut triangles = triangles;
    keep_own_draws(&mut triangles);

    let VisualParts {
        retained,
        texture_refs,
        local_textures,
        textured_triangles,
        render_triangle_count,
        flare_precull,
    } = visual_parts(inputs, region, triangles, &flare_precull)?;

    Ok(CookedRecord {
        record,
        name: target.name.clone(),
        section_number: target.section_number,
        rect,
        neighbours,
        supplements: supplements
            .iter()
            .map(|supplement| supplement.record_index)
            .collect(),
        physics,
        original_collision_triangles,
        names,
        retained,
        texture_refs,
        local_textures,
        render_triangle_count,
        primary_triangles,
        textured_triangles,
        cook_millis: started.elapsed().as_millis() as u64,
        cooked_by,
        props,
        anim_parts,
        flares,
        flare_precull,
        lamps,
        effects,
    })
}

/// Which of a region's sections are a far row's supplement sections (item
/// 90, N5): from `from` on, each whose scene is a far row
/// ([`crate::drivable_sections::is_far_row`]). None without the visible
/// sections, which give the offset.
fn far_sections(
    numbers: &[u16],
    from: usize,
    visible: Option<&crate::drivable_sections::DrivableSections>,
) -> Vec<bool> {
    numbers
        .iter()
        .enumerate()
        .map(|(index, &number)| {
            index >= from
                && visible.is_some_and(|visible| {
                    crate::drivable_sections::is_far_row(number, visible.offset)
                })
        })
        .collect()
}

/// Leaves a far row's faces out of a primary record's batches (item 90,
/// N5): every face carrying a scene that is no breakable prop's or animated
/// part's, which the primary record's runtime moves and so keeps, untagged.
fn keep_own_draws(triangles: &mut Vec<SourceTri>) {
    triangles.retain_mut(|triangle| {
        if triangle.section == 0 || triangle.backdrop {
            return true;
        }
        if triangle.prop.is_some() || triangle.anim_part.is_some() {
            triangle.section = 0;
            return true;
        }
        false
    });
}

/// The sections some drivable section's visible list names (item 90).
fn listed_sections(
    visible: Option<&crate::drivable_sections::DrivableSections>,
) -> std::collections::HashSet<u16> {
    visible
        .map(|visible| {
            visible
                .visible
                .iter()
                .flat_map(|(_, seen)| seen.iter().copied())
                .collect()
        })
        .unwrap_or_default()
}

/// A cook's drawable half: its textures by tier and its retained world.
struct VisualParts {
    retained: PreparedRetainedWorld,
    texture_refs: Vec<TextureRef>,
    local_textures: Vec<(usize, DecodedWorldTexture)>,
    textured_triangles: usize,
    render_triangle_count: usize,
    /// The flares' preculler masks, in step with the keys given.
    flare_precull: Vec<u16>,
}

/// Turns a region's emitted triangles into the drawable half of a cooked
/// record: each bound texture's tier, the local ones' payloads, the batches
/// and their preculler masks. `flare_keys` are the flares' preculler keys.
fn visual_parts(
    inputs: &PrepareInputs<'_>,
    mut region: world_region::WorldRegion,
    mut triangles: Vec<SourceTri>,
    flare_keys: &[u32],
) -> Result<VisualParts, String> {
    // Every decoded texture's origin, before compaction changes the slots.
    let mut sources = vec![None::<RegionTextureSource>; region.textures.len()];
    for section in &region.sections {
        for binding in &section.texture_bindings {
            if let Some(source) = sources.get_mut(binding.texture_index) {
                source.get_or_insert(binding.source);
            }
        }
    }
    let bank_tpks = inputs
        .auxiliary_tpk_bytes
        .iter()
        .chain(inputs.global_tpk_bytes.iter())
        .filter_map(|bytes| world_tpk::parse_world_tpk(bytes).ok())
        .collect::<Vec<_>>();
    let remap = region_cook::compact_texture_slots(&mut triangles, region.textures.len());
    let preserve_alpha = triangles
        .iter()
        .filter(|triangle| triangle.preserve_alpha)
        .filter_map(|triangle| triangle.texture)
        .collect::<BTreeSet<_>>();
    let mut texture_refs = Vec::new();
    let mut local_textures = Vec::new();
    for (old_slot, texture) in mem::take(&mut region.textures).into_iter().enumerate() {
        let Some(slot) = remap[old_slot] else {
            continue;
        };
        let tier = match sources[old_slot] {
            Some(RegionTextureSource::Shared) => TextureTier::Shared,
            Some(RegionTextureSource::Local) => TextureTier::Local,
            Some(RegionTextureSource::Auxiliary) | None => {
                if bank_tpks
                    .iter()
                    .any(|tpk| tpk.entry(texture.hash).is_some())
                {
                    TextureTier::Bank
                } else {
                    TextureTier::Local
                }
            }
        };
        let reflective = texture.reflective();
        texture_refs.push(TextureRef {
            hash: texture.hash,
            tier,
            preserve_alpha: preserve_alpha.contains(&slot) || reflective,
            reflective,
            format: texture.format,
            width: texture.width,
            height: texture.height,
            name: texture.name.clone(),
        });
        if tier == TextureTier::Local {
            local_textures.push((slot, slim_texture(texture)));
        }
    }
    // The preculler's masks outlive the region: the batches and flares
    // take theirs after it goes (item 155).
    let section_masks = region
        .sections
        .iter_mut()
        .map(|section| mem::take(&mut section.precull_masks))
        .collect::<Vec<_>>();
    drop(region);

    let (mut retained, order) = region_cook::prepare_retained_world_ordered(&triangles)?;
    let mask_of = |key| {
        crate::region_geometry::precull_mask(key, |section| {
            section_masks.get(section).map_or(&[][..], Vec::as_slice)
        })
    };
    let mut precull = region_cook::PrecullTable::default();
    region_cook::precull_batches(&mut retained, &order, &triangles, &mut precull, mask_of);
    let flare_precull = flare_keys
        .iter()
        .map(|&key| mask_of(key).map_or(region_cook::NO_BATCH_PRECULL, |mask| precull.intern(mask)))
        .collect::<Vec<_>>();
    retained.precull_masks = precull.masks;
    drop(order);
    let textured_triangles = triangles
        .iter()
        .filter(|triangle| triangle.texture.is_some())
        .count();
    let render_triangle_count = triangles.len();
    Ok(VisualParts {
        retained,
        texture_refs,
        local_textures,
        textured_triangles,
        render_triangle_count,
        flare_precull,
    })
}

/// Cooks a held record on its own (item 90, N5): every panorama object its
/// containers place, batched as the backdrop, and every world object of a
/// far row, batched as world; each face tagged with its scene and nothing
/// to collide with (a far row's objects collide in the primary record
/// owning them). The runtime holds it while the car's drivable section
/// asks for it and draws it while the camera's lists it (`panorama_hold`),
/// whichever primary records are resident.
///
/// A scene no drivable section lists is left out: the original never draws
/// it (Bayview's `J99`). A far row's breakable props and animated parts are
/// left to the primary records owning them, whose runtime moves them.
pub fn cook_held(
    inputs: &PrepareInputs<'_>,
    record: usize,
    cooked_by: CookedBy,
) -> Result<CookedRecord, String> {
    let started = Instant::now();
    let target = inputs
        .directory
        .record(record)
        .ok_or_else(|| format!("held record {record} missing"))?;
    let bytes = vita_stream::read_stream_record(inputs.stream_path, target)?;
    let count = world::scenery_container_count(&bytes).map_err(|e| e.to_string())?;
    let region_inputs = (0..count)
        .map(|scenery_index| (&bytes[..], scenery_index))
        .collect::<Vec<_>>();
    let mut region = world_region::build_world_region_with_global_textures(
        &region_inputs,
        inputs.y0_bytes,
        inputs.auxiliary_tpk_bytes,
        inputs.global_tpk_bytes,
    )
    .map_err(|e| e.to_string())?;
    // The switchable groups, as a primary record's cook tags them.
    if let Some(barriers) = inputs.barriers.filter(|barriers| !barriers.is_empty()) {
        for section in &mut region.sections {
            let number = section.section_number;
            for object in &mut section.objects {
                let (bits, flags) = barriers.instance(number, object.instance_index, object.flags);
                object.barrier = bits;
                object.flags = flags;
            }
        }
    }
    mirror_track_barriers(&mut region);
    world_detail_copies(&mut region);
    let listed = listed_sections(inputs.visible);
    let numbers: Vec<u16> = region
        .sections
        .iter()
        .map(|section| section.section_number as u16)
        .collect();
    let far = far_sections(&numbers, 0, inputs.visible);
    // A far row's own aggregate of distant materials is drawn as the
    // original draws it, where a visible list names it: Bayview's `Object01`
    // (`C97`), the far shore across the water, a kilometre wide. A primary
    // record still leaves one out: drawn from there it stood as a sheet over
    // `D24`'s garden path.
    for (section, &far) in region.sections.iter_mut().zip(&far) {
        section.distant_aggregates = far;
    }
    let admit = |section_index: usize, object: &world_scene::SceneObject| {
        (world_semantics::is_drawable_backdrop(&object.scenery_name)
            || (far[section_index] && world_semantics::is_local_world_object(&object.scenery_name)))
            && (inputs.visible.is_none()
                || numbers
                    .get(section_index)
                    .is_some_and(|number| listed.contains(number)))
    };
    let capacity = region_cook::placed_triangle_upper_bound(&region, &admit, inputs.animation)?;
    let mut triangles = Vec::<SourceTri>::new();
    triangles.try_reserve_exact(capacity).map_err(|error| {
        format!("held record {record} triangle reserve failed count={capacity} error={error}")
    })?;
    // The breakable props, as the primary records owning them find them:
    // theirs to move and draw.
    let breakables = held_breakables(inputs, &region, &bytes, &far)?;
    let mut names = CollisionSourceNames::default();
    let mut ignore = |_: usize, _: usize, _: u32| {};
    region_cook::extract_source_triangles_tagged(
        &region,
        &admit,
        &|section_index| far[section_index],
        breakables.as_ref(),
        &mut triangles,
        &mut Vec::new(),
        inputs.animation,
        &mut Vec::new(),
        &mut names,
        &mut ignore,
    )?;
    triangles.retain(|triangle| triangle.prop.is_none() && triangle.anim_part.is_none());
    // The primary geometry once: a world-detail copy (N64) is the same
    // instance's other mesh.
    let primary_triangles = triangles
        .iter()
        .filter(|triangle| triangle.lod != world_scene::LOD_NORMAL)
        .count();
    let VisualParts {
        retained,
        texture_refs,
        local_textures,
        textured_triangles,
        render_triangle_count,
        ..
    } = visual_parts(inputs, region, triangles, &[])?;
    Ok(CookedRecord {
        record,
        name: target.name.clone(),
        section_number: target.section_number,
        rect: ([0.0; 2], [0.0; 2]),
        neighbours: Vec::new(),
        supplements: Vec::new(),
        physics: Vec::new(),
        original_collision_triangles: 0,
        names,
        retained,
        texture_refs,
        local_textures,
        render_triangle_count,
        primary_triangles,
        textured_triangles,
        cook_millis: started.elapsed().as_millis() as u64,
        cooked_by,
        props: Vec::new(),
        anim_parts: Vec::new(),
        flares: Vec::new(),
        flare_precull: Vec::new(),
        lamps: Vec::new(),
        effects: Vec::new(),
    })
}

/// The breakable props among a held record's far rows (item 90, N5), found
/// as the primary records owning its objects find them: out of the held
/// record's own spawners and those of each owner and the neighbours it
/// resolves against. A prop that a primary record moves and draws is so
/// never drawn standing here too: Bayview's two in far rows are spawned
/// from primary records' packs, `C59`'s instance 4 from `C32`'s and
/// `E49`'s instance 0 from `F34`'s (`panoramahold --check`).
fn held_breakables(
    inputs: &PrepareInputs<'_>,
    region: &world_region::WorldRegion,
    own_bytes: &[u8],
    far: &[bool],
) -> Result<Option<crate::smokeables::Breakables>, String> {
    let Some(groups) = inputs.scenery else {
        return Ok(None);
    };
    let mut owners = BTreeSet::new();
    for (index, section) in region.sections.iter().enumerate() {
        if !far.get(index).copied().unwrap_or(false) {
            continue;
        }
        for object in &section.objects {
            if let Some(owner) = supplement_owner(inputs.residency_index, object) {
                owners.insert(owner);
            }
        }
    }
    let mut read = BTreeSet::new();
    for &owner in &owners {
        read.insert(owner);
        read.extend(
            inputs
                .residency_index
                .overlap_record_indices_with_margin(owner, RESOLVE_MARGIN)?,
        );
    }
    let mut spawners = crate::smokeables::parse_spawners(own_bytes);
    for record in read {
        let entry = inputs
            .directory
            .record(record)
            .ok_or_else(|| format!("record {record} missing"))?;
        spawners.extend(crate::smokeables::parse_spawners(
            &vita_stream::read_stream_record(inputs.stream_path, entry)?,
        ));
    }
    Ok(Some(crate::smokeables::Breakables::resolve(
        spawners, groups,
    )))
}

/// Cooks whichever a record is: a held record, a panorama's or a far
/// row's, on its own ([`cook_held`]), any other as a primary record
/// ([`cook_record`]).
pub fn cook_any(
    inputs: &PrepareInputs<'_>,
    record: usize,
    cooked_by: CookedBy,
) -> Result<CookedRecord, String> {
    if inputs.supplemental_index.is_held(record, inputs.visible) {
        cook_held(inputs, record, cooked_by)
    } else {
        cook_record(inputs, record, cooked_by)
    }
}

/// Keeps what a run stands of a record's race barriers (item 90): the
/// batches and the physics whose tag is 0, the static world, or a set
/// holding a group the run's track switches on (`race_barriers`).
/// Returns how many batches and triangles of barriers it kept.
pub fn keep_barriers(record: &mut CookedRecord, on: &crate::race_barriers::On) -> (usize, usize) {
    record
        .retained
        .batches
        .retain(|batch| on.stands(batch.barrier));
    record
        .physics
        .retain(|triangle| on.stands(triangle.barrier));
    (
        record
            .retained
            .batches
            .iter()
            .filter(|batch| batch.barrier != 0)
            .count(),
        record
            .physics
            .iter()
            .filter(|triangle| triangle.barrier != 0)
            .count(),
    )
}

/// Drops the RGBA copy when the texture carries its compressed or paletted
/// original: the uploader prefers those, and `rgba_for_upload` rebuilds the
/// RGBA if it ever has to fall back.
fn slim_texture(mut texture: DecodedWorldTexture) -> DecodedWorldTexture {
    if texture.compressed.is_some() || texture.paletted.is_some() {
        texture.rgba = Vec::new();
    }
    texture
}

fn encode_texture_payload(out: &mut Writer, texture: &DecodedWorldTexture) -> Result<(), String> {
    if let Some(compressed) = &texture.compressed {
        out.u8(1);
        out.u32(format_raw(compressed.format));
        out.u32(compressed.mip_levels);
        out.bytes(&compressed.payload)?;
    } else if let Some(paletted) = &texture.paletted {
        out.u8(2);
        out.u32(paletted.mip_levels);
        out.bytes(&paletted.indices)?;
        out.bytes(&paletted.palette_rgba)?;
        out.bytes(paletted.reflectivity.as_deref().unwrap_or(&[]))?;
    } else {
        out.u8(3);
        out.bytes(&texture.rgba)?;
    }
    Ok(())
}

fn decode_texture_payload(
    input: &mut Reader<'_>,
    reference: &TextureRef,
) -> Result<DecodedWorldTexture, String> {
    let mut texture = DecodedWorldTexture {
        hash: reference.hash,
        name: reference.name.clone(),
        width: reference.width,
        height: reference.height,
        format: reference.format,
        rgba: Vec::new(),
        compressed: None,
        paletted: None,
        blend: 0,
        // The road's pack bytes, which the ref keeps (item 57).
        alpha_test: if reference.reflective { 2 } else { 0 },
    };
    match input.u8()? {
        1 => {
            texture.compressed = Some(world_texture_decode::CompressedWorldTexture {
                format: world_tpk::WorldTexFormat::from_raw(input.u32()?),
                mip_levels: input.u32()?,
                payload: input.bytes(16 * 1024 * 1024)?,
            })
        }
        2 => {
            texture.paletted = Some(world_texture_decode::PalettedWorldTexture {
                mip_levels: input.u32()?,
                indices: input.bytes(16 * 1024 * 1024)?,
                palette_rgba: input.bytes(4096)?,
                reflectivity: Some(input.bytes(1024)?).filter(|alpha| !alpha.is_empty()),
            })
        }
        3 => texture.rgba = input.bytes(16 * 1024 * 1024)?,
        other => {
            return Err(format!(
                "cooked record texture payload kind {other} unknown"
            ))
        }
    }
    Ok(texture)
}

/// The record as bytes: header, section table, sections.
pub fn encode_record(record: &CookedRecord, fingerprint: u64) -> Result<Vec<u8>, String> {
    let mut sections: Vec<(u32, Vec<u8>)> = Vec::new();

    let mut meta = Writer(Vec::new());
    for value in [
        record.rect.0[0],
        record.rect.0[1],
        record.rect.1[0],
        record.rect.1[1],
    ] {
        meta.f32(value);
    }
    meta.count(record.render_triangle_count, "render triangles")?;
    meta.count(record.primary_triangles, "primary triangles")?;
    meta.count(record.textured_triangles, "textured triangles")?;
    meta.count(record.original_collision_triangles, "original collision")?;
    for list in [&record.neighbours, &record.supplements] {
        meta.count(list.len(), "record list")?;
        for &value in list {
            meta.count(value, "record index")?;
        }
    }
    sections.push((section::META, meta.0));

    let mut physics = Writer(Vec::new());
    physics.count(record.physics.len(), "physics triangles")?;
    let cooked_physics = record
        .physics
        .iter()
        .map(CookedPhysicsTri::from)
        .collect::<Vec<_>>();
    physics.0.extend_from_slice(pod_bytes(&cooked_physics));
    sections.push((section::PHYSICS, physics.0));

    let mut textured = Writer(Vec::new());
    textured.count(record.retained.textured_vertices.len(), "textured vertices")?;
    textured
        .0
        .extend_from_slice(pod_bytes(&record.retained.textured_vertices));
    sections.push((section::TEXTURED_VERTS, textured.0));

    let mut lights = Writer(Vec::new());
    lights.count(record.retained.vertex_lights.len(), "vertex lights")?;
    lights
        .0
        .extend_from_slice(pod_bytes(&record.retained.vertex_lights));
    sections.push((section::VERTEX_LIGHTS, lights.0));

    let mut colored = Writer(Vec::new());
    colored.count(record.retained.colored_vertices.len(), "colored vertices")?;
    colored
        .0
        .extend_from_slice(pod_bytes(&record.retained.colored_vertices));
    sections.push((section::COLORED_VERTS, colored.0));

    let mut batches = Writer(Vec::new());
    batches.count(record.retained.batches.len(), "batches")?;
    let cooked_batches = record
        .retained
        .batches
        .iter()
        .map(CookedBatch::from_batch)
        .collect::<Result<Vec<_>, _>>()?;
    batches.0.extend_from_slice(pod_bytes(&cooked_batches));
    sections.push((section::BATCHES, batches.0));

    let mut props = Writer(Vec::new());
    props.count(record.props.len(), "props")?;
    for prop in &record.props {
        props.u32(prop.model_key);
        props.u16(prop.section);
        props.u16(prop.instance);
        for value in prop
            .origin
            .iter()
            .chain(prop.axes.iter().flatten())
            .chain(prop.local_min.iter())
            .chain(prop.local_max.iter())
        {
            props.f32(*value);
        }
    }
    sections.push((section::PROPS, props.0));

    let mut parts = Writer(Vec::new());
    parts.count(record.anim_parts.len(), "animated parts")?;
    for part in &record.anim_parts {
        parts.u16(part.placement);
        parts.u16(part.node);
        for value in part.origin.iter().chain(part.axes.iter().flatten()) {
            parts.f32(*value);
        }
    }
    sections.push((section::ANIM_PARTS, parts.0));

    let mut flares = Writer(Vec::new());
    flares.count(record.flares.len(), "flares")?;
    for flare in &record.flares {
        for value in flare.position.iter().chain(flare.direction.iter()) {
            flares.f32(*value);
        }
        flares.u8(flare.kind as u8);
        flares.u8(flare.flags as u8);
    }
    sections.push((section::FLARES, flares.0));

    // The preculler's masks, then each batch's and each flare's index into
    // them (item 155).
    if record.flare_precull.len() != record.flares.len() {
        return Err("cooked record flare masks do not match its flares".to_string());
    }
    let mut precull = Writer(Vec::new());
    precull.count(record.retained.precull_masks.len(), "precull masks")?;
    for mask in &record.retained.precull_masks {
        precull.0.extend_from_slice(mask);
    }
    precull.count(record.retained.batches.len(), "precull batches")?;
    for batch in &record.retained.batches {
        precull.u16(batch.precull);
    }
    precull.count(record.flare_precull.len(), "precull flares")?;
    for &index in &record.flare_precull {
        precull.u16(index);
    }
    sections.push((section::PRECULL, precull.0));

    let mut lamps = Writer(Vec::new());
    lamps.count(record.lamps.len(), "lamps")?;
    for lamp in &record.lamps {
        for value in lamp.position {
            lamps.f32(value);
        }
        lamps.f32(lamp.inner);
        lamps.f32(lamp.outer);
        for byte in lamp.colour {
            lamps.u8(byte);
        }
        lamps.u8(0);
    }
    sections.push((section::LAMPS, lamps.0));

    let mut effects = Writer(Vec::new());
    effects.count(
        record.effects.len() / crate::world_effects::PLACEMENT_BYTES,
        "effects",
    )?;
    for byte in &record.effects {
        effects.u8(*byte);
    }
    sections.push((section::EFFECTS, effects.0));

    let mut refs = Writer(Vec::new());
    refs.count(record.texture_refs.len(), "texture refs")?;
    for reference in &record.texture_refs {
        refs.u32(reference.hash);
        refs.u8(reference.tier as u8);
        refs.u8(reference.preserve_alpha as u8);
        refs.u8(reference.reflective as u8);
        refs.u32(format_raw(reference.format));
        refs.u16(reference.width);
        refs.u16(reference.height);
        refs.string(&reference.name)?;
    }
    sections.push((section::TEXTURE_REFS, refs.0));

    let mut local = Writer(Vec::new());
    local.count(record.local_textures.len(), "local textures")?;
    for (slot, texture) in &record.local_textures {
        local.count(*slot, "texture slot")?;
        encode_texture_payload(&mut local, texture)?;
    }
    sections.push((section::LOCAL_TEXTURES, local.0));

    let mut names = Writer(Vec::new());
    names.count(record.names.entries.len(), "collision source names")?;
    for (hash, name) in &record.names.entries {
        names.u32(*hash);
        names.string(name)?;
    }
    sections.push((section::NAMES, names.0));

    let mut header = Writer(Vec::new());
    header.0.extend_from_slice(COOKED_RECORD_MAGIC);
    header.u32(COOKED_RECORD_VERSION);
    header.u64(fingerprint);
    header.count(record.record, "record")?;
    header.u32(record.section_number);
    header.string(&record.name)?;
    header.u8(record.cooked_by as u8);
    header.u64(record.cook_millis);
    header.count(sections.len(), "sections")?;
    let table_bytes = sections.len() * 24;
    let mut offset = header.0.len() + table_bytes;
    let mut table = Writer(Vec::new());
    for (id, bytes) in &sections {
        table.u32(*id);
        table.u64(offset as u64);
        table.u64(bytes.len() as u64);
        table.u32(crc32::checksum(bytes));
        offset += bytes.len();
    }
    let mut out = header.0;
    out.try_reserve(offset - out.len())
        .map_err(|error| format!("cooked record reserve failed: {error}"))?;
    out.extend_from_slice(&table.0);
    for (_, bytes) in &sections {
        out.extend_from_slice(bytes);
    }
    Ok(out)
}

/// One row of the section table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionEntry {
    pub id: u32,
    pub offset: usize,
    pub bytes: usize,
    pub crc: u32,
}

/// The header and table of a record file, read without touching the
/// sections, so a loader can pick the ones it wants.
pub struct RecordHeader {
    pub record: usize,
    pub section_number: u32,
    pub name: String,
    pub cooked_by: CookedBy,
    pub cook_millis: u64,
    pub sections: Vec<SectionEntry>,
}

impl RecordHeader {
    pub fn section(&self, id: u32) -> Option<SectionEntry> {
        self.sections.iter().copied().find(|entry| entry.id == id)
    }
}

/// Parses the header and table, checking magic, version and fingerprint.
pub fn decode_header(bytes: &[u8], fingerprint: u64) -> Result<RecordHeader, String> {
    let mut input = Reader { bytes, at: 0 };
    if input.take(8)? != COOKED_RECORD_MAGIC {
        return Err("cooked record magic mismatch".to_string());
    }
    if input.u32()? != COOKED_RECORD_VERSION {
        return Err("cooked record version mismatch".to_string());
    }
    if input.u64()? != fingerprint {
        return Err("cooked record source mismatch".to_string());
    }
    let record = input.u32()? as usize;
    let section_number = input.u32()?;
    let name = input.string(32)?;
    let cooked_by = match input.u8()? {
        0 => CookedBy::Pc,
        1 => CookedBy::Vita,
        other => return Err(format!("cooked record author {other} unknown")),
    };
    let cook_millis = input.u64()?;
    let count = input.u32()? as usize;
    if count > 64 {
        return Err("cooked record section count unreasonable".to_string());
    }
    let mut sections = Vec::with_capacity(count);
    for _ in 0..count {
        let id = input.u32()?;
        let offset = input.u64()? as usize;
        let length = input.u64()? as usize;
        let crc = input.u32()?;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > bytes.len())
        {
            return Err(format!("cooked record section {id} runs past the file"));
        }
        sections.push(SectionEntry {
            id,
            offset,
            bytes: length,
            crc,
        });
    }
    Ok(RecordHeader {
        record,
        section_number,
        name,
        cooked_by,
        cook_millis,
        sections,
    })
}

/// A section's bytes, checksummed.
pub fn section_bytes<'a>(bytes: &'a [u8], entry: SectionEntry) -> Result<&'a [u8], String> {
    let payload = bytes
        .get(entry.offset..entry.offset + entry.bytes)
        .ok_or_else(|| format!("cooked record section {} truncated", entry.id))?;
    let actual = crc32::checksum(payload);
    if actual != entry.crc {
        return Err(format!(
            "cooked record section {} checksum {:08X} != {:08X}",
            entry.id, actual, entry.crc
        ));
    }
    Ok(payload)
}

fn required<'a>(bytes: &'a [u8], header: &RecordHeader, id: u32) -> Result<&'a [u8], String> {
    let entry = header
        .section(id)
        .ok_or_else(|| format!("cooked record section {id} missing"))?;
    section_bytes(bytes, entry)
}

/// Which parts of a record a load wants. Physics is what the wheels need
/// and is small; the visual sections are the vertices, batches and textures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wants {
    pub physics: bool,
    pub visual: bool,
}

impl Wants {
    pub const ALL: Wants = Wants {
        physics: true,
        visual: true,
    };
    pub const PHYSICS: Wants = Wants {
        physics: true,
        visual: false,
    };
    pub const VISUAL: Wants = Wants {
        physics: false,
        visual: true,
    };
}

/// The whole record back from its bytes.
pub fn decode_record(bytes: &[u8], fingerprint: u64) -> Result<CookedRecord, String> {
    decode_record_wants(bytes, fingerprint, Wants::ALL)
}

/// The record back from its bytes, reading only the sections `wants` asks
/// for; the rest come back empty. The meta and name sections are always
/// read.
pub fn decode_record_wants(
    bytes: &[u8],
    fingerprint: u64,
    wants: Wants,
) -> Result<CookedRecord, String> {
    let header = decode_header(bytes, fingerprint)?;

    let mut meta = Reader {
        bytes: required(bytes, &header, section::META)?,
        at: 0,
    };
    let rect = ([meta.f32()?, meta.f32()?], [meta.f32()?, meta.f32()?]);
    let render_triangle_count = meta.u32()? as usize;
    let primary_triangles = meta.u32()? as usize;
    let textured_triangles = meta.u32()? as usize;
    let original_collision_triangles = meta.u32()? as usize;
    let mut lists = [Vec::new(), Vec::new()];
    for list in &mut lists {
        let count = meta.u32()? as usize;
        if count > 4096 {
            return Err("cooked record list count unreasonable".to_string());
        }
        for _ in 0..count {
            list.push(meta.u32()? as usize);
        }
    }
    meta.done()?;
    let [neighbours, supplements] = lists;

    let physics = if wants.physics {
        let physics_bytes = required(bytes, &header, section::PHYSICS)?;
        let mut physics_reader = Reader {
            bytes: physics_bytes,
            at: 0,
        };
        let physics_count = physics_reader.u32()? as usize;
        pod_vec::<CookedPhysicsTri>(&physics_bytes[4..], physics_count, "physics")?
            .into_iter()
            .map(CookedPhysicsTri::into_physics)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let (
        textured_vertices,
        vertex_lights,
        colored_vertices,
        mut batches,
        texture_refs,
        local_textures,
    ) = if wants.visual {
        decode_visual_sections(bytes, &header)?
    } else {
        (
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
    };
    let props = if wants.visual {
        decode_props(bytes, &header)?
    } else {
        Vec::new()
    };
    if batches
        .iter()
        .filter_map(|batch| batch.prop)
        .any(|index| index as usize >= props.len())
    {
        return Err("cooked record batch names a prop past the list".to_string());
    }
    let anim_parts = if wants.visual {
        decode_anim_parts(bytes, &header)?
    } else {
        Vec::new()
    };
    if batches
        .iter()
        .filter_map(|batch| batch.anim_part)
        .any(|index| index as usize >= anim_parts.len())
    {
        return Err("cooked record batch names an animated part past the list".to_string());
    }
    let flares = if wants.visual {
        decode_flares(bytes, &header)?
    } else {
        Vec::new()
    };
    let (precull_masks, flare_precull) = if wants.visual {
        decode_precull(bytes, &header, &mut batches, flares.len())?
    } else {
        (Vec::new(), Vec::new())
    };
    let lamps = if wants.visual {
        decode_lamps(bytes, &header)?
    } else {
        Vec::new()
    };
    let effects = if wants.visual {
        decode_effects(bytes, &header)?
    } else {
        Vec::new()
    };

    let mut names_reader = Reader {
        bytes: required(bytes, &header, section::NAMES)?,
        at: 0,
    };
    let name_count = names_reader.u32()? as usize;
    if name_count > COLLISION_SOURCE_NAME_LIMIT {
        return Err("cooked record name count unreasonable".to_string());
    }
    let mut names = CollisionSourceNames::default();
    for _ in 0..name_count {
        let hash = names_reader.u32()?;
        let name = names_reader.string(256)?;
        names.entries.push((hash, name));
    }
    names_reader.done()?;
    names.sort_for_lookup();

    Ok(CookedRecord {
        record: header.record,
        name: header.name,
        section_number: header.section_number,
        rect,
        neighbours,
        supplements,
        physics,
        original_collision_triangles,
        names,
        retained: PreparedRetainedWorld {
            triangles: render_triangle_count,
            textured_vertices,
            vertex_lights,
            colored_vertices,
            batches,
            precull_masks,
        },
        texture_refs,
        local_textures,
        render_triangle_count,
        primary_triangles,
        textured_triangles,
        cook_millis: header.cook_millis,
        cooked_by: header.cooked_by,
        props,
        anim_parts,
        flares,
        flare_precull,
        lamps,
        effects,
    })
}

/// The `PRECULL` section's masks and each flare's index into them.
type PrecullSection = (Vec<[u8; region_cook::PRECULL_MASK_BYTES]>, Vec<u16>);

/// The `PRECULL` section: the masks, set into each batch, and each flare's;
/// none hides anything when the file has no such section (item 155).
fn decode_precull(
    bytes: &[u8],
    header: &RecordHeader,
    batches: &mut [RetainedBatch],
    flares: usize,
) -> Result<PrecullSection, String> {
    let none = region_cook::NO_BATCH_PRECULL;
    let Some(entry) = header.section(section::PRECULL) else {
        return Ok((Vec::new(), vec![none; flares]));
    };
    let mut reader = Reader {
        bytes: section_bytes(bytes, entry)?,
        at: 0,
    };
    let count = reader.u32()? as usize;
    if count >= usize::from(none) {
        return Err("cooked record precull mask count unreasonable".to_string());
    }
    let mut masks = Vec::with_capacity(count);
    for _ in 0..count {
        let mut mask = [0u8; region_cook::PRECULL_MASK_BYTES];
        mask.copy_from_slice(reader.take(region_cook::PRECULL_MASK_BYTES)?);
        masks.push(mask);
    }
    let valid = |index: u16| index == none || usize::from(index) < count;
    if reader.u32()? as usize != batches.len() {
        return Err("cooked record precull batches do not match its batches".to_string());
    }
    for batch in batches.iter_mut() {
        batch.precull = reader.u16()?;
        if !valid(batch.precull) {
            return Err("cooked record batch names a precull mask past the table".to_string());
        }
    }
    if reader.u32()? as usize != flares {
        return Err("cooked record precull flares do not match its flares".to_string());
    }
    let mut flare_precull = Vec::with_capacity(flares);
    for _ in 0..flares {
        let index = reader.u16()?;
        if !valid(index) {
            return Err("cooked record flare names a precull mask past the table".to_string());
        }
        flare_precull.push(index);
    }
    reader.done()?;
    Ok((masks, flare_precull))
}

/// The `EFFECTS` section, or none when the file has no such section.
fn decode_effects(bytes: &[u8], header: &RecordHeader) -> Result<Vec<u8>, String> {
    let Some(entry) = header.section(section::EFFECTS) else {
        return Ok(Vec::new());
    };
    let mut reader = Reader {
        bytes: section_bytes(bytes, entry)?,
        at: 0,
    };
    let count = reader.u32()? as usize;
    if count > 1024 {
        return Err("cooked record effect count unreasonable".to_string());
    }
    let mut effects = Vec::with_capacity(count * crate::world_effects::PLACEMENT_BYTES);
    for _ in 0..count * crate::world_effects::PLACEMENT_BYTES {
        effects.push(reader.u8()?);
    }
    reader.done()?;
    Ok(effects)
}

/// The `LAMPS` section, or none when the file has no such section.
fn decode_lamps(
    bytes: &[u8],
    header: &RecordHeader,
) -> Result<Vec<crate::car_light::Lamp>, String> {
    let Some(entry) = header.section(section::LAMPS) else {
        return Ok(Vec::new());
    };
    let mut reader = Reader {
        bytes: section_bytes(bytes, entry)?,
        at: 0,
    };
    let count = reader.u32()? as usize;
    if count > 8192 {
        return Err("cooked record lamp count unreasonable".to_string());
    }
    let mut lamps = Vec::with_capacity(count);
    for _ in 0..count {
        let position = [reader.f32()?, reader.f32()?, reader.f32()?];
        let inner = reader.f32()?;
        let outer = reader.f32()?;
        let colour = [reader.u8()?, reader.u8()?, reader.u8()?];
        reader.u8()?;
        lamps.push(crate::car_light::Lamp {
            position,
            colour,
            inner,
            outer,
        });
    }
    reader.done()?;
    Ok(lamps)
}

/// The `FLARES` section, or none when the file has no such section.
fn decode_flares(
    bytes: &[u8],
    header: &RecordHeader,
) -> Result<Vec<crate::world_flares::Flare>, String> {
    let Some(entry) = header.section(section::FLARES) else {
        return Ok(Vec::new());
    };
    let mut reader = Reader {
        bytes: section_bytes(bytes, entry)?,
        at: 0,
    };
    let count = reader.u32()? as usize;
    if count > 8192 {
        return Err("cooked record flare count unreasonable".to_string());
    }
    let mut flares = Vec::with_capacity(count);
    for _ in 0..count {
        let mut values = [0.0f32; 6];
        for value in &mut values {
            *value = reader.f32()?;
        }
        let kind = reader.u8()? as i8;
        let flags = reader.u8()? as i8;
        flares.push(crate::world_flares::Flare {
            position: [values[0], values[1], values[2]],
            direction: [values[3], values[4], values[5]],
            kind,
            flags,
        });
    }
    reader.done()?;
    Ok(flares)
}

/// The `ANIM_PARTS` section, or none when the file has no such section.
fn decode_anim_parts(
    bytes: &[u8],
    header: &RecordHeader,
) -> Result<Vec<crate::world_anim::CookedAnimPart>, String> {
    let Some(entry) = header.section(section::ANIM_PARTS) else {
        return Ok(Vec::new());
    };
    let mut reader = Reader {
        bytes: section_bytes(bytes, entry)?,
        at: 0,
    };
    let count = reader.u32()? as usize;
    if count > 1024 {
        return Err("cooked record animated part count unreasonable".to_string());
    }
    let mut parts = Vec::with_capacity(count);
    for _ in 0..count {
        let placement = reader.u16()?;
        let node = reader.u16()?;
        let mut values = [0.0f32; 12];
        for value in &mut values {
            *value = reader.f32()?;
        }
        parts.push(crate::world_anim::CookedAnimPart {
            placement,
            node,
            origin: [values[0], values[1], values[2]],
            axes: [
                [values[3], values[4], values[5]],
                [values[6], values[7], values[8]],
                [values[9], values[10], values[11]],
            ],
        });
    }
    reader.done()?;
    Ok(parts)
}

/// The `PROPS` section, or none when the file has no such section.
fn decode_props(
    bytes: &[u8],
    header: &RecordHeader,
) -> Result<Vec<crate::smokeables::CookedProp>, String> {
    let Some(entry) = header.section(section::PROPS) else {
        return Ok(Vec::new());
    };
    let mut reader = Reader {
        bytes: section_bytes(bytes, entry)?,
        at: 0,
    };
    let count = reader.u32()? as usize;
    if count > 4096 {
        return Err("cooked record prop count unreasonable".to_string());
    }
    let mut props = Vec::with_capacity(count);
    for _ in 0..count {
        let model_key = reader.u32()?;
        let section = reader.u16()?;
        let instance = reader.u16()?;
        let mut values = [0.0f32; 18];
        for value in &mut values {
            *value = reader.f32()?;
        }
        props.push(crate::smokeables::CookedProp {
            model_key,
            section,
            instance,
            origin: [values[0], values[1], values[2]],
            axes: [
                [values[3], values[4], values[5]],
                [values[6], values[7], values[8]],
                [values[9], values[10], values[11]],
            ],
            local_min: [values[12], values[13], values[14]],
            local_max: [values[15], values[16], values[17]],
        });
    }
    reader.done()?;
    Ok(props)
}

type VisualSections = (
    Vec<TextureVertex>,
    Vec<u32>,
    Vec<ColorVertex>,
    Vec<RetainedBatch>,
    Vec<TextureRef>,
    Vec<(usize, DecodedWorldTexture)>,
);

fn decode_visual_sections(bytes: &[u8], header: &RecordHeader) -> Result<VisualSections, String> {
    let textured_bytes = required(bytes, header, section::TEXTURED_VERTS)?;
    let textured_count = Reader {
        bytes: textured_bytes,
        at: 0,
    }
    .u32()? as usize;
    let textured_vertices =
        pod_vec::<TextureVertex>(&textured_bytes[4..], textured_count, "textured vertices")?;

    let light_bytes = required(bytes, header, section::VERTEX_LIGHTS)?;
    let light_count = Reader {
        bytes: light_bytes,
        at: 0,
    }
    .u32()? as usize;
    if light_count != textured_count {
        return Err("cooked record vertex lights do not match its vertices".to_string());
    }
    let vertex_lights = pod_vec::<u32>(&light_bytes[4..], light_count, "vertex lights")?;

    let colored_bytes = required(bytes, header, section::COLORED_VERTS)?;
    let colored_count = Reader {
        bytes: colored_bytes,
        at: 0,
    }
    .u32()? as usize;
    let colored_vertices =
        pod_vec::<ColorVertex>(&colored_bytes[4..], colored_count, "colored vertices")?;

    let batch_bytes = required(bytes, header, section::BATCHES)?;
    let batch_count = Reader {
        bytes: batch_bytes,
        at: 0,
    }
    .u32()? as usize;
    let batches = pod_vec::<CookedBatch>(&batch_bytes[4..], batch_count, "batches")?
        .into_iter()
        .map(CookedBatch::into_batch)
        .collect::<Vec<_>>();
    let vertex_limit = |batch: &RetainedBatch| {
        let end = batch.vertex_offset.saturating_add(batch.vertex_count);
        if batch.texture.is_some() {
            end <= textured_vertices.len()
        } else {
            end <= colored_vertices.len()
        }
    };
    if !batches.iter().all(vertex_limit) {
        return Err("cooked record batch runs past its vertex buffer".to_string());
    }

    let mut refs = Reader {
        bytes: required(bytes, header, section::TEXTURE_REFS)?,
        at: 0,
    };
    let ref_count = refs.u32()? as usize;
    if ref_count > 16_384 {
        return Err("cooked record texture count unreasonable".to_string());
    }
    let mut texture_refs = Vec::with_capacity(ref_count);
    for _ in 0..ref_count {
        texture_refs.push(TextureRef {
            hash: refs.u32()?,
            tier: TextureTier::from_raw(refs.u8()?)?,
            preserve_alpha: refs.u8()? != 0,
            reflective: refs.u8()? != 0,
            format: world_tpk::WorldTexFormat::from_raw(refs.u32()?),
            width: refs.u16()?,
            height: refs.u16()?,
            name: refs.string(256)?,
        });
    }
    refs.done()?;
    if batches
        .iter()
        .filter_map(|batch| batch.texture)
        .any(|slot| slot >= texture_refs.len())
    {
        return Err("cooked record batch names a texture slot past the table".to_string());
    }

    let mut local = Reader {
        bytes: required(bytes, header, section::LOCAL_TEXTURES)?,
        at: 0,
    };
    let local_count = local.u32()? as usize;
    if local_count > ref_count {
        return Err("cooked record local texture count unreasonable".to_string());
    }
    let mut local_textures = Vec::with_capacity(local_count);
    for _ in 0..local_count {
        let slot = local.u32()? as usize;
        let reference = texture_refs
            .get(slot)
            .ok_or_else(|| "cooked record local texture slot out of range".to_string())?;
        local_textures.push((slot, decode_texture_payload(&mut local, reference)?));
    }
    local.done()?;

    Ok((
        textured_vertices,
        vertex_lights,
        colored_vertices,
        batches,
        texture_refs,
        local_textures,
    ))
}

/// Writes a record file atomically: temporary, sync, rename.
pub fn write_record_file(
    directory: &str,
    record: &CookedRecord,
    fingerprint: u64,
) -> Result<usize, String> {
    fs::create_dir_all(directory)
        .map_err(|error| format!("cooked record directory failed: {error}"))?;
    let path = record_path(directory, record.record, fingerprint);
    let temporary = format!("{path}.tmp");
    let bytes = encode_record(record, fingerprint)?;
    let _ = fs::remove_file(&temporary);
    let mut file = fs::File::create(&temporary)
        .map_err(|error| format!("cooked record temporary create failed: {error}"))?;
    file.write_all(&bytes)
        .map_err(|error| format!("cooked record write failed: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("cooked record sync failed: {error}"))?;
    drop(file);
    let _ = fs::remove_file(&path);
    fs::rename(&temporary, &path)
        .map_err(|error| format!("cooked record rename failed: {error}"))?;
    Ok(bytes.len())
}

/// Reads and decodes a record file, `None` when there is no such file.
pub fn read_record_file(path: &str, fingerprint: u64) -> Result<Option<CookedRecord>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cooked record read {path} failed: {error}")),
    };
    if bytes.len() > COOKED_RECORD_MAXIMUM_BYTES {
        return Err(format!("cooked record {path} implausibly large"));
    }
    decode_record(&bytes, fingerprint).map(Some)
}

/// Every texture slot of a record as the uploader takes it, with the shared
/// and bank tiers decoded from the resident packs and the local tier taken
/// from the file.
pub fn resolve_textures(
    record: &CookedRecord,
    y0_bytes: &[u8],
    auxiliary_tpk_bytes: &[&[u8]],
    global_tpk_bytes: &[&[u8]],
) -> Result<Vec<Option<DecodedWorldTexture>>, String> {
    let shared = world_tpk::parse_world_tpk(y0_bytes).map_err(|e| e.to_string())?;
    let banks = auxiliary_tpk_bytes
        .iter()
        .chain(global_tpk_bytes.iter())
        .filter_map(|bytes| {
            world_tpk::parse_world_tpk(bytes)
                .ok()
                .map(|tpk| (*bytes, tpk))
        })
        .collect::<Vec<_>>();
    let mut out = Vec::with_capacity(record.texture_refs.len());
    for (slot, reference) in record.texture_refs.iter().enumerate() {
        let texture = match reference.tier {
            TextureTier::Shared => {
                let entry = shared.entry(reference.hash).ok_or_else(|| {
                    format!(
                        "record {} texture {:08X} missing from Y0",
                        record.record, reference.hash
                    )
                })?;
                world_texture_decode::decode_world_texture(y0_bytes, &shared, entry)
                    .map_err(|e| e.to_string())?
            }
            TextureTier::Bank => {
                let (bytes, tpk, entry) = banks
                    .iter()
                    .find_map(|(bytes, tpk)| {
                        tpk.entry(reference.hash).map(|entry| (*bytes, tpk, entry))
                    })
                    .ok_or_else(|| {
                        format!(
                            "record {} texture {:08X} missing from every bank",
                            record.record, reference.hash
                        )
                    })?;
                world_texture_decode::decode_world_texture(bytes, tpk, entry)
                    .map_err(|e| e.to_string())?
            }
            TextureTier::Local => record
                .local_textures
                .iter()
                .find(|(local_slot, _)| *local_slot == slot)
                .map(|(_, texture)| texture.clone())
                .ok_or_else(|| {
                    format!(
                        "record {} texture {:08X} is local but not stored",
                        record.record, reference.hash
                    )
                })?,
        };
        out.push(Some(texture));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track_streamer;
    use crate::vita_residency;
    use crate::vita_supplements;

    const L4RA: &str = "../nfsu2/TRACKS/L4RA.BUN";
    const STREAM: &str = "../nfsu2/TRACKS/STREAML4RA.BUN";

    fn triangle(x: f32, textured: bool) -> SourceTri {
        SourceTri {
            tint: 0x00FF_FFFF,
            light: 0x0080_8080,
            vertex_light: [0x0080_8080; 3],
            p: [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]],
            uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            texture: textured.then_some(0),
            base_color: [96, 100, 108],
            car_surface: None,
            preserve_alpha: false,
            alpha_mode: 0,
            backdrop: false,
            drive_surface: true,
            drive_surface_priority: 2,
            body_collision: false,
            body_one_sided: false,
            body_ledge_departure: false,
            collision_source: 7,
            original_collision: false,
            route_partition: false,
            prop: None,
            anim_part: None,
            barrier: 0,
            lod: 0,
            section: 0,
            precull: crate::region_geometry::NO_PRECULL,
            cube_hidden: false,
        }
    }

    fn sample() -> CookedRecord {
        let mut triangles = (0..30)
            .map(|i| triangle(i as f32 * 3.0, i % 2 == 0))
            .collect::<Vec<_>>();
        // Two props among them, one textured and one not. A prop is never
        // ground, as extraction makes it.
        for (index, prop) in [(4, 0), (5, 1)] {
            triangles[index].prop = Some(prop);
            triangles[index].drive_surface = false;
        }
        let retained = region_cook::prepare_retained_world(&triangles).expect("retained");
        let (physics, original) =
            build_physics_triangles(&triangles, &[], &[], &|_| Some(0)).expect("physics");
        let mut names = CollisionSourceNames::default();
        names.record(7, "OBJECT", "MESH");
        CookedRecord {
            record: 243,
            name: "P34".to_string(),
            section_number: 1634,
            rect: ([600.0, -200.0], [800.0, 0.0]),
            neighbours: vec![242, 244],
            supplements: vec![300],
            physics,
            original_collision_triangles: original,
            names,
            retained,
            texture_refs: vec![
                TextureRef {
                    hash: 0x1234_5678,
                    tier: TextureTier::Local,
                    preserve_alpha: true,
                    reflective: false,
                    format: world_tpk::WorldTexFormat::Dxt1,
                    width: 4,
                    height: 4,
                    name: "ROAD".to_string(),
                },
                TextureRef {
                    hash: 0x9ABC_DEF0,
                    tier: TextureTier::Shared,
                    preserve_alpha: false,
                    reflective: false,
                    format: world_tpk::WorldTexFormat::P8,
                    width: 8,
                    height: 8,
                    name: "KERB".to_string(),
                },
            ],
            local_textures: vec![(
                0,
                DecodedWorldTexture {
                    hash: 0x1234_5678,
                    name: "ROAD".to_string(),
                    width: 4,
                    height: 4,
                    format: world_tpk::WorldTexFormat::Dxt1,
                    rgba: Vec::new(),
                    compressed: Some(world_texture_decode::CompressedWorldTexture {
                        format: world_tpk::WorldTexFormat::Dxt1,
                        mip_levels: 1,
                        payload: vec![1, 2, 3, 4, 5, 6, 7, 8],
                    }),
                    paletted: None,
                    blend: 0,
                    alpha_test: 0,
                },
            )],
            render_triangle_count: 30,
            primary_triangles: 28,
            textured_triangles: 15,
            cook_millis: 5,
            cooked_by: CookedBy::Pc,
            props: vec![
                crate::smokeables::CookedProp {
                    model_key: 0x7D0C_5A26,
                    section: 1614,
                    instance: 12,
                    origin: [612.0, -150.0, 15.5],
                    axes: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
                    local_min: [-0.3, -0.3, 0.0],
                    local_max: [0.3, 0.3, 0.9],
                },
                crate::smokeables::CookedProp {
                    model_key: 0x1111_2222,
                    section: 1614,
                    instance: 13,
                    origin: [615.0, -150.0, 15.5],
                    axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    local_min: [-0.05, -0.2, 0.0],
                    local_max: [0.05, 0.2, 2.1],
                },
            ],
            anim_parts: vec![crate::world_anim::CookedAnimPart {
                placement: 33,
                node: 40,
                origin: [232.3, -874.6, 30.2],
                axes: [[-0.992, 0.129, 0.0], [-0.129, -0.992, 0.0], [0.0, 0.0, 1.0]],
            }],
            flares: vec![crate::world_flares::Flare {
                position: [610.0, -140.0, 21.5],
                direction: [0.0, 0.0, -1.0],
                kind: 9,
                flags: 2,
            }],
            flare_precull: vec![region_cook::NO_BATCH_PRECULL],
            lamps: vec![crate::car_light::Lamp {
                position: [610.2, -140.1, 21.0],
                colour: [150, 150, 150],
                inner: 10.0,
                outer: 30.0,
            }],
            effects: (0..crate::world_effects::PLACEMENT_BYTES * 2)
                .map(|index| index as u8)
                .collect(),
        }
    }

    /// The raw arrays are what the GPU and the file both read; a changed
    /// field breaks them silently.
    #[test]
    fn the_raw_layouts_are_pinned() {
        assert_eq!(mem::size_of::<CookedPhysicsTri>(), 56);
        assert_eq!(mem::size_of::<CookedBatch>(), 52);
        assert_eq!(mem::size_of::<TextureVertex>(), 20);
        assert_eq!(mem::size_of::<ColorVertex>(), 16);
    }

    /// Item 57: a road's reflectivity and its flag cross the file, and the
    /// decoded texture says it is a road again.
    #[test]
    fn a_roads_reflectivity_round_trips() {
        let mut record = sample();
        record.texture_refs.push(TextureRef {
            hash: 0x0BAD_F00D,
            tier: TextureTier::Local,
            preserve_alpha: true,
            reflective: true,
            format: world_tpk::WorldTexFormat::P8,
            width: 4,
            height: 4,
            name: "TRN_ROADA".to_string(),
        });
        let reflectivity = (0..=255u8).map(|index| index / 2).collect::<Vec<_>>();
        record.local_textures.push((
            2,
            DecodedWorldTexture {
                hash: 0x0BAD_F00D,
                name: "TRN_ROADA".to_string(),
                width: 4,
                height: 4,
                format: world_tpk::WorldTexFormat::P8,
                rgba: Vec::new(),
                compressed: None,
                paletted: Some(world_texture_decode::PalettedWorldTexture {
                    mip_levels: 1,
                    indices: vec![7; 16],
                    palette_rgba: [10, 20, 30, 255].repeat(256),
                    reflectivity: Some(reflectivity.clone()),
                }),
                blend: 0,
                alpha_test: 2,
            },
        ));
        let bytes = encode_record(&record, 0xABCD).expect("encode");
        let decoded = decode_record(&bytes, 0xABCD).expect("decode");
        assert_eq!(decoded.texture_refs, record.texture_refs);
        let (slot, road) = &decoded.local_textures[1];
        assert_eq!(*slot, 2);
        assert!(road.reflective());
        let paletted = road.paletted.as_ref().unwrap();
        assert_eq!(paletted.reflectivity.as_deref(), Some(&reflectivity[..]));
        assert!(paletted
            .palette_rgba
            .chunks_exact(4)
            .all(|colour| colour[3] == 255));
        let upload = road.upload_palette().unwrap();
        assert_eq!(upload[7 * 4 + 3], 3);
        // A texture that is not a road keeps no reflectivity.
        let (_, dxt) = &decoded.local_textures[0];
        assert!(!dxt.reflective());
    }

    /// The preculler's masks and each batch's and flare's index survive the
    /// file, and an index past the table is refused (item 155).
    #[test]
    fn the_precull_masks_round_trip() {
        let mut record = sample();
        let mut mask = [0u8; region_cook::PRECULL_MASK_BYTES];
        mask[15] = 0x20;
        record.retained.precull_masks = vec![mask];
        record.retained.batches[1].precull = 0;
        record.flare_precull = vec![0];
        let bytes = encode_record(&record, 0xABCD).expect("encode");
        let decoded = decode_record(&bytes, 0xABCD).expect("decode");
        assert_eq!(decoded.retained.precull_masks, vec![mask]);
        let indices = |record: &CookedRecord| {
            record
                .retained
                .batches
                .iter()
                .map(|batch| batch.precull)
                .collect::<Vec<_>>()
        };
        assert_eq!(indices(&decoded), indices(&record));
        assert_eq!(decoded.flare_precull, vec![0]);

        record.retained.batches[0].precull = 1;
        let bytes = encode_record(&record, 0xABCD).expect("encode");
        assert!(decode_record(&bytes, 0xABCD).is_err());
    }

    /// Encode, decode, compare, and the same input encodes identically.
    #[test]
    fn a_record_round_trips_and_is_deterministic() {
        let record = sample();
        let bytes = encode_record(&record, 0xABCD).expect("encode");
        assert_eq!(bytes, encode_record(&record, 0xABCD).unwrap());
        let header = decode_header(&bytes, 0xABCD).expect("header");
        assert_eq!(header.record, 243);
        assert_eq!(header.name, "P34");
        assert_eq!(header.sections.len(), 15);
        assert!(header.section(section::VERTEX_LIGHTS).is_some());
        assert!(header.section(section::PRECULL).is_some());
        assert!(header.section(section::PHYSICS).is_some());
        assert!(header.section(section::PROPS).is_some());
        assert!(header.section(section::ANIM_PARTS).is_some());
        assert!(header.section(section::EFFECTS).is_some());
        let decoded = decode_record(&bytes, 0xABCD).expect("decode");
        assert_eq!(decoded.rect, record.rect);
        assert_eq!(decoded.neighbours, vec![242, 244]);
        assert_eq!(decoded.supplements, vec![300]);
        assert_eq!(decoded.physics.len(), record.physics.len());
        assert_eq!(decoded.physics[0].p, record.physics[0].p);
        assert_eq!(decoded.physics[0].collision_source, 7);
        assert!(decoded.physics[0].drive_surface);
        assert_eq!(
            decoded.retained.textured_vertices.len(),
            record.retained.textured_vertices.len()
        );
        assert_eq!(
            decoded.retained.vertex_lights,
            record.retained.vertex_lights
        );
        assert_eq!(
            decoded.retained.colored_vertices.len(),
            record.retained.colored_vertices.len()
        );
        assert_eq!(
            decoded.retained.batches.len(),
            record.retained.batches.len()
        );
        assert_eq!(
            decoded.retained.batches[0].center,
            record.retained.batches[0].center
        );
        assert_eq!(decoded.texture_refs, record.texture_refs);
        assert_eq!(decoded.local_textures.len(), 1);
        assert_eq!(
            decoded.local_textures[0]
                .1
                .compressed
                .as_ref()
                .unwrap()
                .payload,
            vec![1, 2, 3, 4, 5, 6, 7, 8]
        );
        assert_eq!(decoded.names.lookup(7), "OBJECT/MESH");
        assert_eq!(decoded.primary_triangles, 28);
        // The props and the animated parts, and which batches draw them.
        assert_eq!(decoded.props, record.props);
        assert_eq!(decoded.anim_parts, record.anim_parts);
        assert_eq!(decoded.flares, record.flares);
        assert_eq!(decoded.lamps, record.lamps);
        assert_eq!(decoded.effects, record.effects);
        let prop_batches = |record: &CookedRecord| {
            record
                .retained
                .batches
                .iter()
                .map(|batch| (batch.prop, batch.vertex_offset, batch.triangle_count))
                .collect::<Vec<_>>()
        };
        assert_eq!(prop_batches(&decoded), prop_batches(&record));
        assert_eq!(
            decoded
                .retained
                .batches
                .iter()
                .filter_map(|batch| batch.prop)
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([0, 1])
        );
        // A batch naming a prop the file does not list is refused.
        let mut stray = sample();
        stray.retained.batches[0].prop = Some(2);
        let stray_bytes = encode_record(&stray, 0xABCD).expect("encode");
        assert!(decode_record(&stray_bytes, 0xABCD).is_err());
        assert_eq!(
            decoded
                .preserve_alpha_slots()
                .into_iter()
                .collect::<Vec<_>>(),
            vec![0]
        );
        // A wrong fingerprint and a flipped byte are both refused.
        assert!(decode_record(&bytes, 0xABCE,).is_err());
        let mut damaged = bytes.clone();
        let last = damaged.len() - 1;
        damaged[last] ^= 0xFF;
        assert!(decode_record(&damaged, 0xABCD).is_err());
    }

    struct Fixture {
        directory: track_streamer::TrackStreamer,
        residency_index: vita_residency::VitaResidencyIndex,
        supplemental_index: vita_supplements::VitaSupplementIndex,
        y0_bytes: Vec<u8>,
        auxiliary: Vec<Vec<u8>>,
    }

    fn fixture() -> Option<Fixture> {
        let l4ra = fs::read(L4RA).ok()?;
        let directory = track_streamer::parse_track_streamer(&l4ra).expect("directory");
        let residency_index =
            vita_residency::VitaResidencyIndex::build(&directory, STREAM).expect("residency");
        let supplemental_index =
            vita_supplements::VitaSupplementIndex::build(&directory, STREAM).expect("supplements");
        let y0 = directory.find_name("Y0").expect("Y0");
        let y0_bytes = vita_stream::read_stream_record(STREAM, y0).expect("Y0 bytes");
        let auxiliary = directory
            .records
            .iter()
            .take(26)
            .filter(|record| {
                record.name != "Y0"
                    && (record.name.starts_with('X') || record.name.starts_with('Y'))
            })
            .map(|record| vita_stream::read_stream_record(STREAM, record).expect("aux"))
            .collect::<Vec<_>>();
        Some(Fixture {
            directory,
            residency_index,
            supplemental_index,
            y0_bytes,
            auxiliary,
        })
    }

    impl Fixture {
        fn inputs<'a>(&'a self, auxiliary: &'a [&'a [u8]]) -> PrepareInputs<'a> {
            PrepareInputs {
                directory: &self.directory,
                residency_index: &self.residency_index,
                supplemental_index: &self.supplemental_index,
                stream_path: STREAM,
                y0_bytes: &self.y0_bytes,
                auxiliary_tpk_bytes: auxiliary,
                global_tpk_bytes: &[],
                routes: None,
                scenery: None,
                animation: None,
                barriers: None,
                visible: None,
            }
        }
    }

    /// P34 cooks on its own from the shipping files, resolves its textures
    /// back from the packs, and comes back from its bytes.
    #[test]
    fn the_boot_record_cooks_on_its_own() {
        let Some(fixture) = fixture() else {
            return;
        };
        let auxiliary = fixture
            .auxiliary
            .iter()
            .map(|b| b.as_slice())
            .collect::<Vec<_>>();
        let inputs = fixture.inputs(&auxiliary);
        let record = cook_record(&inputs, 243, CookedBy::Pc).expect("P34 cooks");
        assert_eq!(record.name, "P34");
        assert_eq!(record.section_number, 1634);
        assert!(
            record.primary_triangles > 1_000,
            "{}",
            record.primary_triangles
        );
        assert!(record.render_triangle_count >= record.primary_triangles);
        assert!(!record.physics.is_empty());
        assert!(!record.neighbours.is_empty() && !record.neighbours.contains(&243));
        assert!(record
            .texture_refs
            .iter()
            .any(|r| r.tier == TextureTier::Shared));
        let textures = resolve_textures(&record, &fixture.y0_bytes, &auxiliary, &[])
            .expect("textures resolve");
        assert_eq!(textures.len(), record.texture_refs.len());
        assert!(textures.iter().all(Option::is_some));
        let fingerprint =
            region_cook::cooked_fingerprint(&fixture.directory, &fixture.y0_bytes, &auxiliary, &[]);
        let bytes = encode_record(&record, fingerprint).expect("encode");
        let decoded = decode_record(&bytes, fingerprint).expect("decode");
        assert_eq!(decoded.render_triangle_count, record.render_triangle_count);
        assert_eq!(decoded.physics.len(), record.physics.len());
        assert_eq!(
            decoded.retained.batches.len(),
            record.retained.batches.len()
        );
        assert!(bytes.len() < COOKED_RECORD_MAXIMUM_BYTES);
    }

    /// Item 90 (N5): a far row's world objects, `M42`'s towers (1342), are
    /// drawn from their own record and collide in the primary record owning
    /// them. The owner's cook takes their faces for its physics, every one
    /// that collides standing where it stood, and leaves them out of its
    /// batches; the far row's cook is those faces as world, tagged with
    /// their scene, with nothing to collide with, and the tag comes back
    /// from the file.
    #[test]
    fn a_far_row_draws_from_its_own_record_and_collides_where_it_stands() {
        let Some(fixture) = fixture() else {
            return;
        };
        let bundle = fs::read(L4RA).expect("bundle");
        let visible =
            crate::drivable_sections::DrivableSections::parse(&bundle).expect("visible sections");
        let auxiliary = fixture
            .auxiliary
            .iter()
            .map(|b| b.as_slice())
            .collect::<Vec<_>>();
        let mut inputs = fixture.inputs(&auxiliary);
        inputs.visible = Some(&visible);
        let m42 = fixture.directory.find_name("M42").expect("M42").index;
        assert!(fixture.supplemental_index.is_held(m42, Some(&visible)));
        assert!(!fixture.supplemental_index.is_held(m42, None));
        // The primary record owning M42's first placed object.
        let bytes = vita_stream::read_stream_record(STREAM, fixture.directory.record(m42).unwrap())
            .expect("M42's bytes");
        let section = world::inspect_section(&bytes, 0).expect("M42's container");
        assert_eq!(section.section_number, 1342);
        let owner = section
            .instances
            .iter()
            .find_map(|instance| {
                let bounds = world_semantics::bounds_xy(instance.bounds_min, instance.bounds_max)?;
                fixture.residency_index.target_record_at_position([
                    (bounds.0[0] + bounds.1[0]) * 0.5,
                    (bounds.0[1] + bounds.1[1]) * 0.5,
                ])
            })
            .expect("an owner");
        assert!(!fixture.supplemental_index.is_held(owner, Some(&visible)));

        let sources = record_sources(&inputs, owner).expect("the owner's sources");
        let far = sources
            .triangles
            .iter()
            .filter(|triangle| triangle.section == 1342)
            .collect::<Vec<_>>();
        assert!(!far.is_empty());
        let colliding = far
            .iter()
            .filter(|triangle| triangle.body_collision || triangle.drive_surface)
            .map(|triangle| triangle.p.map(|point| point.map(f32::to_bits)))
            .collect::<Vec<_>>();
        assert!(!colliding.is_empty());
        // Every far row's faces leave its batches, M42's and any other's.
        let total = sources.triangles.len();
        let far_count = far.len();
        let all_far = sources
            .triangles
            .iter()
            .filter(|triangle| triangle.section != 0)
            .count();
        assert!(all_far >= far_count);
        drop(sources);

        let cooked = cook_record(&inputs, owner, CookedBy::Pc).expect("the owner cooks");
        assert!(cooked
            .retained
            .batches
            .iter()
            .all(|batch| batch.section == 0));
        assert_eq!(cooked.render_triangle_count, total - all_far);
        let physics = cooked
            .physics
            .iter()
            .map(|triangle| triangle.p.map(|point| point.map(f32::to_bits)))
            .collect::<std::collections::HashSet<_>>();
        assert!(colliding.iter().all(|p| physics.contains(p)));

        let held = cook_any(&inputs, m42, CookedBy::Pc).expect("M42 cooks");
        assert!(held.physics.is_empty());
        assert!(held.render_triangle_count >= far_count);
        assert!(held
            .retained
            .batches
            .iter()
            .all(|batch| !batch.backdrop && batch.section == 1342));
        let bytes = encode_record(&held, 7).expect("encode");
        let decoded = decode_record(&bytes, 7).expect("decode");
        assert!(decoded
            .retained
            .batches
            .iter()
            .all(|batch| !batch.backdrop && batch.section == 1342));
        assert_eq!(decoded.render_triangle_count, held.render_triangle_count);
    }

    /// Region G's `A21` cooks the circuit's barriers apart (item 90): its
    /// models' faces and its stood walls carry `BARRIERS_4705`'s bit, the
    /// drift track's forward banner `BARRIERS_4708`'s, the bits come back
    /// from the file, and a drag run keeps none of the circuit's.
    #[test]
    fn region_g_cooks_the_circuit_barriers_apart() {
        const BUNDLE: &str = "../nfsu2/TRACKS/L4RG.BUN";
        const STREAM_G: &str = "../nfsu2/TRACKS/STREAML4RG.BUN";
        let Ok(bundle) = fs::read(BUNDLE) else {
            return;
        };
        let directory = track_streamer::parse_track_streamer(&bundle).expect("directory");
        let residency_index =
            vita_residency::VitaResidencyIndex::build_range(&directory, STREAM_G, 6..=31)
                .expect("index");
        let supplemental_index = vita_supplements::VitaSupplementIndex::build(&directory, STREAM_G)
            .expect("supplements");
        let y0_bytes = region_cook::read_y0(&directory, STREAM_G).expect("Y0");
        let auxiliary = region_cook::read_auxiliary_banks(&directory, STREAM_G).expect("banks");
        let auxiliary_inputs = auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let scenery = crate::scenery_groups::SceneryGroups::parse(&bundle).expect("groups");
        let barriers =
            crate::race_barriers::RaceBarriers::build(&bundle, Some(&scenery)).expect("barriers");
        let inputs = PrepareInputs {
            directory: &directory,
            residency_index: &residency_index,
            supplemental_index: &supplemental_index,
            stream_path: STREAM_G,
            y0_bytes: &y0_bytes,
            auxiliary_tpk_bytes: &auxiliary_inputs,
            global_tpk_bytes: &[],
            routes: None,
            scenery: Some(&scenery),
            animation: None,
            barriers: Some(&barriers),
            visible: None,
        };
        let mut record = cook_record(&inputs, 6, CookedBy::Pc).expect("A21 cooks");
        assert_eq!(record.name, "A21");
        let circuit_on = barriers.on(Some(4705), false);
        let circuit = |tag: u16| tag != 0 && circuit_on.stands(tag);
        let circuit_batches = record
            .retained
            .batches
            .iter()
            .filter(|batch| circuit(batch.barrier))
            .count();
        assert!(circuit_batches >= 10, "{circuit_batches}");
        let stood = record
            .physics
            .iter()
            .filter(|triangle| circuit(triangle.barrier) && triangle.original_collision)
            .count();
        let modelled = record
            .physics
            .iter()
            .filter(|triangle| circuit(triangle.barrier) && !triangle.original_collision)
            .count();
        assert!(stood > 0 && modelled > 0, "{stood} {modelled}");
        let drift_on = barriers.on(Some(4708), false);
        assert!(record
            .retained
            .batches
            .iter()
            .any(|batch| batch.barrier != 0 && drift_on.stands(batch.barrier)));
        let bytes = encode_record(&record, 7).expect("encode");
        let decoded = decode_record(&bytes, 7).expect("decode");
        let tagged = |record: &CookedRecord| {
            (
                record
                    .retained
                    .batches
                    .iter()
                    .filter(|batch| batch.barrier != 0)
                    .count(),
                record
                    .physics
                    .iter()
                    .filter(|triangle| triangle.barrier != 0)
                    .count(),
            )
        };
        assert_eq!(tagged(&decoded), tagged(&record));
        let statics = record.retained.batches.len() - tagged(&record).0;
        let drag_on = barriers.on(Some(4709), false);
        let (batches, walls) = keep_barriers(&mut record, &drag_on);
        assert_eq!(walls, 0);
        assert!(batches > 0);
        assert_eq!(record.retained.batches.len(), statics + batches);
        assert!(record
            .retained
            .batches
            .iter()
            .all(|batch| drag_on.stands(batch.barrier)));
    }

    /// Item 90 (N5): Region G's panoramas are records of their own, `A41`
    /// (the airport's ring, 141), `A99` (`PAN_Skyline`, 199) and `B41`
    /// (`TRN_PANARAMAB_01`, 241), and `A21`, the test tracks' record, keeps
    /// none of them. `A99` cooks as the horizon, its batches tagged with its
    /// section through the file; `B41`, which no section lists and which had
    /// drawn as a slope of hills over the drift track, cooks to nothing. No
    /// panorama face collides or carries a wheel, and `A21`'s physics is the
    /// same with the lists or without them.
    #[test]
    fn region_g_cooks_its_panoramas_apart() {
        const BUNDLE: &str = "../nfsu2/TRACKS/L4RG.BUN";
        const STREAM_G: &str = "../nfsu2/TRACKS/STREAML4RG.BUN";
        let Ok(bundle) = fs::read(BUNDLE) else {
            return;
        };
        let directory = track_streamer::parse_track_streamer(&bundle).expect("directory");
        let residency_index =
            vita_residency::VitaResidencyIndex::build_range(&directory, STREAM_G, 6..=31)
                .expect("index");
        let supplemental_index = vita_supplements::VitaSupplementIndex::build(&directory, STREAM_G)
            .expect("supplements");
        let panoramas = supplemental_index
            .panoramas()
            .iter()
            .map(|panorama| (panorama.name.as_str(), panorama.scenes.clone()))
            .collect::<Vec<_>>();
        assert_eq!(
            panoramas,
            vec![("A41", vec![141]), ("A99", vec![199]), ("B41", vec![241])]
        );
        let record_of = |name: &str| {
            supplemental_index
                .panoramas()
                .iter()
                .find(|panorama| panorama.name == name)
                .map(|panorama| panorama.record_index)
                .expect(name)
        };
        let y0_bytes = region_cook::read_y0(&directory, STREAM_G).expect("Y0");
        let auxiliary = region_cook::read_auxiliary_banks(&directory, STREAM_G).expect("banks");
        let auxiliary_inputs = auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let visible = crate::drivable_sections::DrivableSections::parse(&bundle).expect("visible");
        let cook = |visible: Option<&crate::drivable_sections::DrivableSections>, record: usize| {
            let inputs = PrepareInputs {
                directory: &directory,
                residency_index: &residency_index,
                supplemental_index: &supplemental_index,
                stream_path: STREAM_G,
                y0_bytes: &y0_bytes,
                auxiliary_tpk_bytes: &auxiliary_inputs,
                global_tpk_bytes: &[],
                routes: None,
                scenery: None,
                animation: None,
                barriers: None,
                visible,
            };
            cook_any(&inputs, record, CookedBy::Pc).expect("cooks")
        };
        let a21 = cook(Some(&visible), 6);
        assert!(a21.retained.batches.iter().all(|batch| !batch.backdrop));
        assert!(a21.physics.iter().all(|triangle| triangle.collision_source
            != crate::car_parts_db::bstring_hash("TRN_PANARAMAB_01")));
        assert_eq!(cook(None, 6).physics.len(), a21.physics.len());

        let skyline = cook(Some(&visible), record_of("A99"));
        assert!(skyline.physics.is_empty());
        assert!(!skyline.retained.batches.is_empty());
        assert!(skyline
            .retained
            .batches
            .iter()
            .all(|batch| batch.backdrop && batch.section == 199));
        let bytes = encode_record(&skyline, 7).expect("encode");
        let decoded = decode_record(&bytes, 7).expect("decode");
        let backdrop = |record: &CookedRecord| {
            record
                .retained
                .batches
                .iter()
                .map(|batch| (batch.backdrop, batch.section, batch.triangle_count))
                .collect::<Vec<_>>()
        };
        assert_eq!(backdrop(&decoded), backdrop(&skyline));
        assert_eq!(
            cook(Some(&visible), record_of("B41")).render_triangle_count,
            0
        );
        assert!(cook(Some(&visible), record_of("A41")).render_triangle_count > 0);
    }

    /// Region G's strays, the ground and the buildings round the test tracks
    /// that touch no record's rectangle: a supplement object has an owner or
    /// is a stray, never both, the nearest record reads the strays' sections
    /// and draws them, and nothing collides with one.
    #[test]
    fn region_g_draws_its_strays_from_the_nearest_record() {
        const BUNDLE: &str = "../nfsu2/TRACKS/L4RG.BUN";
        const STREAM_G: &str = "../nfsu2/TRACKS/STREAML4RG.BUN";
        let Ok(bundle) = fs::read(BUNDLE) else {
            return;
        };
        let directory = track_streamer::parse_track_streamer(&bundle).expect("directory");
        let residency_index =
            vita_residency::VitaResidencyIndex::build_range(&directory, STREAM_G, 6..=31)
                .expect("index");
        let supplemental_index = vita_supplements::VitaSupplementIndex::build(&directory, STREAM_G)
            .expect("supplements");
        let y0_bytes = region_cook::read_y0(&directory, STREAM_G).expect("Y0");
        let auxiliary = region_cook::read_auxiliary_banks(&directory, STREAM_G).expect("banks");
        let auxiliary_inputs = auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let visible = crate::drivable_sections::DrivableSections::parse(&bundle).expect("visible");
        let inputs = PrepareInputs {
            directory: &directory,
            residency_index: &residency_index,
            supplemental_index: &supplemental_index,
            stream_path: STREAM_G,
            y0_bytes: &y0_bytes,
            auxiliary_tpk_bytes: &auxiliary_inputs,
            global_tpk_bytes: &[],
            routes: None,
            scenery: None,
            animation: None,
            barriers: None,
            visible: Some(&visible),
        };
        // `R28`, the nearest to 8,321 faces of them.
        let sources = record_sources(&inputs, 14).expect("sources");
        let supplements = &sources.region.sections[sources.resolve_sections..];
        let mut strays = 0;
        for object in supplements.iter().flat_map(|section| &section.objects) {
            let stray = stray_owner(&residency_index, object);
            assert!(stray.is_none() || supplement_owner(&residency_index, object).is_none());
            strays += usize::from(stray == Some(14));
        }
        assert!(strays > 0);
        // They are the last of the record's faces.
        let last = &sources.triangles[sources.triangles.len() - 8000..];
        for triangle in last {
            let axis = |axis: usize, pick: fn(f32, f32) -> f32| {
                triangle
                    .p
                    .iter()
                    .map(|point| point[axis])
                    .reduce(pick)
                    .unwrap()
            };
            let bounds = (
                [axis(0, f32::min), axis(1, f32::min)],
                [axis(0, f32::max), axis(1, f32::max)],
            );
            let (_, away) = residency_index.nearest_record(bounds).expect("a record");
            assert!(away > 0.0);
            assert!(!triangle.drive_surface && !triangle.body_collision);
        }
    }

    /// Every primary triangle of a neighbourhood is in exactly one of its
    /// records' files: the per-record cooks of the P34 neighbourhood add up
    /// to the neighbourhood's own primary extraction.
    #[test]
    fn every_primary_triangle_is_cooked_exactly_once() {
        let Some(fixture) = fixture() else {
            return;
        };
        let auxiliary = fixture
            .auxiliary
            .iter()
            .map(|b| b.as_slice())
            .collect::<Vec<_>>();
        let inputs = fixture.inputs(&auxiliary);
        let hood = region_cook::build_neighbourhood(&inputs, 243, 48.0).expect("neighbourhood");
        let primary_only = |section_index: usize, _: &world_scene::SceneObject| {
            section_index < hood.primary_section_count
        };
        let mut triangles = Vec::new();
        let mut names = CollisionSourceNames::default();
        region_cook::extract_source_triangles(
            &hood.region,
            &primary_only,
            None,
            &mut triangles,
            &mut Vec::new(),
            None,
            &mut Vec::new(),
            &mut names,
            &mut |_, _, _| {},
        )
        .expect("extract");
        let neighbourhood_primary = triangles.len();
        drop(triangles);
        let per_record = hood
            .resident_records
            .iter()
            .map(|&record| {
                cook_record(&inputs, record, CookedBy::Pc)
                    .expect("record cooks")
                    .primary_triangles
            })
            .sum::<usize>();
        assert_eq!(per_record, neighbourhood_primary);
    }
}
