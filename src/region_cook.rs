//! Cooking a resident region: from stream records to the CPU-side forms the
//! Vita uploads, and the on-card cache of the result.
//!
//! This is the pipeline that used to live inline in `main.rs`, twice: once
//! for the boot region and once for the streaming worker. It moved here so
//! that it compiles for the host as well, which is what lets `pcdrive` test
//! it and lets a PC tool precook the map. Nothing in it touches GXM: every
//! output is a plain `Vec`, and the main thread does the uploading.
//!
//! A prepare runs these stages, each reported through the progress sink so
//! the run log can say where the time went:
//!
//! 1. the cooked-cache lookup (`cooked_lookup_begin`, then `cooked_hit`,
//!    `cooked_miss` or `cooked_invalid`);
//! 2. record and supplement IO from `STREAML4RA.BUN`;
//! 3. scene parse and texture decode (`world_region`);
//! 4. triangle extraction into `SourceTri`s (`triangle_extract`);
//! 5. physics triangles, texture compaction, the two spatial grids;
//! 6. the retained vertex image (`retained_build`);
//! 7. the cooked write.
//!
//! The cooked file is keyed by the source fingerprint and checksummed, so a
//! stale or corrupt file is recooked rather than trusted.

use crate::car_materials;
use crate::collision_source::{collision_source_hash, CollisionSourceNames};
use crate::region_geometry::SourceTri;
use crate::route_network;
use crate::surface_height;
use crate::track_streamer;
use crate::vecmath::{dot, triangle_normal};
use crate::vita_residency;
use crate::vita_stream;
use crate::vita_supplements;
use crate::world;
use crate::world_lights;
use crate::world_region;
use crate::world_scene;
use crate::world_semantics;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::mem;
use std::sync::Arc;
use std::time::Instant;

/// A draw call holds at most this many triangles.
pub const MAX_TRIANGLES_PER_DRAW: usize = 10_000;
/// The spatial cell a retained batch is bucketed by, metres.
///
/// 96 by 48 since v53, 32 by 24 before. Each draw carries one colour, so
/// every cell a texture spans and every light band inside it is another
/// draw: run 0034 averaged 13.2 triangles a draw (item 1). `drawreplay`
/// replays runs 0038 and 0039 through the runtime's own frustum test: a
/// 96 m cell takes a frame from 1,700 and 1,803 draws to 1,156 and 1,218
/// (-32%), for 29-30% more triangles submitted, off screen and clipped; and
/// since a bigger cell earns more light bands, the mean error of a face's
/// baked light against its draw's colour falls from 9.8 to 9.0 of 255.
pub const RETAINED_CHUNK_SIZE_XY: f32 = 96.0;
pub const RETAINED_CHUNK_SIZE_Z: f32 = 48.0;
/// The cell for alpha-cut faces, which stays at 32 by 24: see
/// `BatchPolicy::cutout_chunk_xy`. Growing it with the rest bought only 8%
/// more draws off.
pub const CUTOUT_CHUNK_SIZE_XY: f32 = 32.0;
pub const CUTOUT_CHUNK_SIZE_Z: f32 = 24.0;

/// How the retained world is cut into draws: the spatial cell the cull
/// tests a batch by, and how finely a cell's baked light is banded. Each
/// draw carries one colour, so the bands are what the per-vertex lighting
/// costs in draw calls (item 1). `drawreplay` prices a policy against a
/// run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatchPolicy {
    pub chunk_xy: f32,
    pub chunk_z: f32,
    /// The cell for alpha-cut faces. The cutout pass is drawn far to near by
    /// batch so a near card's clear texels never claim depth a far one
    /// wants; inside one batch the order is the mesh's, so a cutout cell
    /// that grows brings back the holes in trees that v37's order removed.
    pub cutout_chunk_xy: f32,
    pub cutout_chunk_z: f32,
    /// At most this many brightness bands in a cell. Only a car's faces and
    /// the untextured are still banded: the world's opaque faces and its
    /// cutouts read their vertices' light, one batch a texture in a cell
    /// (items 60 and 62).
    pub light_bands: u32,
    /// And one band per this many faces, so a scrap of geometry is not
    /// split as eagerly as a stretch of road.
    pub faces_per_band: usize,
}

/// The policy the cook uses.
pub const BATCH_POLICY: BatchPolicy = BatchPolicy {
    chunk_xy: RETAINED_CHUNK_SIZE_XY,
    chunk_z: RETAINED_CHUNK_SIZE_Z,
    cutout_chunk_xy: CUTOUT_CHUNK_SIZE_XY,
    cutout_chunk_z: CUTOUT_CHUNK_SIZE_Z,
    light_bands: world_lights::LIGHT_BANDS,
    faces_per_band: world_lights::FACES_PER_BAND,
};

impl BatchPolicy {
    /// The cell a face of this alpha mode is bucketed by, across and up.
    pub fn cell(&self, alpha_mode: u8) -> (f32, f32) {
        if alpha_mode == world_semantics::WorldAlphaMode::Cutout as u8 {
            (self.cutout_chunk_xy, self.cutout_chunk_z)
        } else {
            (self.chunk_xy, self.chunk_z)
        }
    }

    /// How many bands a cell of this many faces may split into.
    pub fn bands_for_group(&self, faces: usize) -> u32 {
        world_lights::bands_for_group_with(faces, self.faces_per_band, self.light_bands)
    }
}
/// The schema version fed into the source fingerprint.
///
/// 14 is the build after v61: the original collision's heights decoded as
/// `0x5D2CC0` decodes them, so every original triangle a record keeps moves
/// onto the drawn ground (the wheels' surface reads them, `car_surface`),
/// and the original's solid walls (`0x1214`, group 0) stand as chassis
/// walls (item 106). A 13 file would hand back the stone wall under the
/// freeway and a surface metres off its ground.
///
/// 13 is the build after v60: a road's palette alpha, its reflectivity, is
/// kept beside its palette and each vertex's own alpha in the light buffer
/// (item 57); and a region's race barriers are cooked apart, each face and
/// wall carrying its groups' bits, with the collision of a group no run
/// switches on left out (`race_barriers`, item 90). A 12 file would draw
/// no wet road and no barriers round the circuit.
///
/// 12 is the build after v58: a terrain step a free-roam route crosses is
/// closed when no car could cross it (`step_is_passable`, item 79), where
/// every route-crossed step stayed open. An 11 file would hand back the open
/// planter run 0056's Evo dropped into in record 114 and rolled over on.
///
/// 11 is the build after v56: every textured vertex carries its baked light
/// (the record's `VERTEX_LIGHTS` section) for the world's light pass, and a
/// cell's opaque faces are no longer split into light bands but kept one
/// batch a texture and one run of the vertex buffer (item 60). A 10 file
/// has no light to give the pass.
///
/// 10 is the build after v55: the player's garage beam is drawn at
/// `world_semantics::GARAGE_BEAM_SCALE` of its mesh's colour, raised
/// on request, so it reads as bright as the other shops' beams. A
/// 9 file would draw it at the original's dim purple.
///
/// 9 is v55: the career's free roam enables `FREE_ROAM`
/// (`scenery_groups::ENABLED_IN_FREE_ROAM`, item 50), so the 40 shop beams,
/// 11 spotlights and three street posts v54 left out are drawn again; a
/// material's pass is its texture's own pack bytes
/// (`world_semantics::PackBlend`), so the neon, the lit windows and the
/// spots add instead of standing as black cards and the banners blend, the
/// collision still following the names; an added material is drawn in its
/// mesh's own colour; and the traffic lights' and reflectors' marker flares
/// join the `FLARES` section as types 10 to 13. An 8 file would leave the
/// shops dark.
///
/// 8 is v54: the scenery the original's player view never draws is left out
/// (`world::original_player_view_draws`, item 50), and the animated parts'
/// static copies are batched on their own, each tagged with its part and
/// listed in a new `ANIM_PARTS` section, for world animation (item 31). The
/// shop doors' copies stand as scenery, since free roam never opens them. A
/// 7 file would draw the shop beams, the spotlights, the traffic lights the
/// reflections alone carry, and every plane, train and crane frozen.
///
/// 7 is v53: the original's breakable props. The 514 instances with a
/// spawner (`smokeables`) are batched on their own, one prop at a time, and
/// listed in a new `PROPS` section so the runtime can move them; the 87 other
/// members of `SMOKEABLE`, which the original never breaks, stand again. A 6
/// file would draw every prop welded into the static batches. Opaque and
/// additive faces batch by 96 m cells instead of 32 (item 1): a third fewer
/// draws a frame.
///
/// 6 is v52: the original's free-roam fence (`original_barriers`, 21,611
/// polygons as about 28,000 walls) stands in every record's physics, the
/// original's `SMOKEABLE` group decides what passes through instead of a list
/// of names, and a planter's pot is solid. A 5 file would hand back the
/// grass, stairs and ledges runs 0036-0038 drove onto.
///
/// 5 was v51 as packaged: `face_sides` finds the kerb that fronts a median
/// with the road running on beneath it, and a terrain face standing out of
/// level ground, about 2,300 faces over the map, closed whatever the route
/// does; and lamp posts, light poles and traffic lights collide again. A 4
/// file would hand back the medians run 0035 drove in under.
///
/// 4 was v51 before it was packaged: `close_terrain_steps` gives chassis collision back to every
/// terrain kerb, median, retaining wall and map rim that no free-roam route
/// crosses, about eight thousand faces over the map. A v50 file would hand
/// back the pass-through physics run 0035 drove into and fell through.
///
/// 3 is v49: `world_semantics::body_collision_role` now refuses an object
/// whose name contains `NEON`, and `region_cook` calls it while cooking, so
/// every record holding a neon sign cooks different physics. A v48 file
/// would parse and hand back the collision that stopped the car dead in the
/// middle of the road.
///
/// 1 was the per-record format as v47 shipped it. **2 is the same layout with
/// different contents**: `spatial_key` no longer chunks backdrop geometry by
/// world position, so the batch list a record cooks to changed for every
/// record holding distant `PAN_*` scenery. Nothing about the file would fail
/// to parse, which is exactly why the version has to move: a v47 file would
/// be read happily and draw the old batching. Bumping it changes the
/// fingerprint, so old files are no longer matched by name and are recooked.
///
/// 15 is v66: a record keeps only the supplement sections a drivable section
/// lists, and a panorama where its own drivable section lists it, each
/// panorama batch tagged with its section (item 90, `drivable_sections`);
/// the panoramas no longer collide or carry a wheel.
///
/// 16 is v68: each batch carries the preculler mask that hides all its
/// faces, and each light marker's flare its instance's own (item 155,
/// `precull_batches`), in a section of their own.
///
/// 17 is the build after v69: a cat's eye is no chassis wall
/// (`world_semantics::body_collision_role`, run 0133 mark 2).
///
/// 18 is the build after v70: a track barrier's `0x0200` hides nothing, so a
/// race's barriers draw (`world::original_player_view_draws`, runs 0140 and
/// 0155), and the stadium's beams and the runway lights are no walls (runs
/// 0151 and 0153).
///
/// 19 is the build after v71: free roam's groups are cooked apart like a
/// race's barriers, `FREE_ROAM` with its stage-0 copies and the career's
/// `BARRIERS_CAREER0` to `4`, their scenery and walls switched by the
/// career's stage (N21, `race_barriers::setup_names`).
///
/// 20 is the build after v72: a panorama, and a far row's world objects
/// (`M42`'s towers), are cooked into a record of their own
/// (`record_cook::cook_held`), held by the car's drivable section and drawn
/// by the camera's as the original's streamer does (item 90, N5,
/// `panorama_hold`); no primary record draws one any more, and a far row's
/// objects collide where they did. No build cooked 20 before the far rows
/// joined it, so it stays 20.
///
/// 21 is the build after v73: a race's members shown in one direction
/// alone carry it in their tag, and every track barrier (`0x0200`) is
/// cooked twice, as placed and mirrored for a backward race (item 184,
/// `0x4888A0`, `0x5DB4B0`).
///
/// 22 is the build after v75: Region B's animated scene reads (node types 0
/// and 2) and its `+0x3C` placement runs, so records B23 and B24 cook the
/// subway trams' 22 cars as animated parts rather than scenery (item 31,
/// the push's group 55); and a solid whose header carries the cube's bit
/// (`+0xE` `0x40`, `0x488EC0`) is batched apart and its batches flagged,
/// for the car's reflection cube to leave out (item 14). Neither had been
/// cooked, so both are 22.
///
/// 23 is the build after v91.4: a supplement's object past every record's
/// rectangle is drawn by the nearest record (`record_cook::stray_owner`:
/// forty of Bayview's, the test tracks' far ground) and the far shore by
/// its own (`RegionSection::distant_aggregates`); the original's posts
/// stand as its walls (`supplies_free_roam_chassis_wall`); and a cell's
/// cutouts are one batch a texture, no longer up to six by light
/// (`is_world_cutout`). A 22 file would leave out the scenery and let a car
/// through the lamp posts.
pub const COOKED_SCHEMA_VERSION: u32 = 23;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ColorVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub color: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TextureVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub u: f32,
    pub v: f32,
}

#[derive(Clone, Copy)]
pub struct RetainedBatch {
    pub texture: Option<usize>,
    pub alpha_mode: u8,
    /// Distant scenery: drawn first, through its own projection, writing no
    /// depth. Kept out of the batch key's alpha slot rather than folded into
    /// it, because overloading a field that already means something is how the
    /// tyre block came to be read as a spring rate.
    pub backdrop: bool,
    /// The authored hue this batch is drawn with in the additive pass.
    pub tint: u32,
    /// What this batch is, for the developer view. See `debug_class_of`.
    pub debug_class: u8,
    /// The breakable prop these faces belong to, an index into the record's
    /// props; `None` for the static world. See `SourceTri::prop`.
    pub prop: Option<u16>,
    /// The animated part these faces belong to, an index into the record's
    /// `anim_parts`. See `SourceTri::anim_part`.
    pub anim_part: Option<u16>,
    /// The race barriers' set these faces belong to; 0 for the static
    /// world. See `SourceTri::barrier`.
    pub barrier: u16,
    /// The world detail they are drawn at (`world_scene::lod_shown`, N64).
    pub lod: u8,
    /// A panorama's or a far row's section, 0 for everything else. See
    /// `SourceTri::section`.
    pub section: u16,
    /// The preculler mask that hides every face of the batch (item 155), an
    /// index into [`PreparedRetainedWorld::precull_masks`], or
    /// [`NO_BATCH_PRECULL`]. See [`precull_batches`].
    pub precull: u16,
    /// Left out of the car's reflection cube (`SourceTri::cube_hidden`,
    /// item 14).
    pub cube_hidden: bool,
    pub baked_light: u32,
    pub vertex_offset: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub center: [f32; 3],
    pub radius: f32,
}

/// The retained world before it reaches the GPU: vertex arrays and the
/// batches that index them.
#[derive(Default)]
pub struct PreparedRetainedWorld {
    pub textured_vertices: Vec<TextureVertex>,
    /// Each textured vertex's baked light as RGBA8, in the same order: what
    /// the light pass multiplies the opaque world by (item 60).
    pub vertex_lights: Vec<u32>,
    pub colored_vertices: Vec<ColorVertex>,
    pub batches: Vec<RetainedBatch>,
    pub triangles: usize,
    /// The preculler masks the batches name, 128 bytes each (item 155).
    pub precull_masks: Vec<[u8; PRECULL_MASK_BYTES]>,
}

/// A batch no preculler mask hides.
pub const NO_BATCH_PRECULL: u16 = u16::MAX;

/// A preculler mask's bytes: 1,024 view cells (`0x34106`).
pub const PRECULL_MASK_BYTES: usize = 128;

/// A record's preculler masks, each kept once (item 155).
#[derive(Default)]
pub struct PrecullTable {
    pub masks: Vec<[u8; PRECULL_MASK_BYTES]>,
    index: HashMap<[u8; PRECULL_MASK_BYTES], u16>,
}

impl PrecullTable {
    /// The index of `mask` in the table, added if new; [`NO_BATCH_PRECULL`]
    /// for a mask that hides nothing, the wrong size, or a full table.
    pub fn intern(&mut self, mask: &[u8]) -> u16 {
        let Ok(mask) = <[u8; PRECULL_MASK_BYTES]>::try_from(mask) else {
            return NO_BATCH_PRECULL;
        };
        if mask.iter().all(|&byte| byte == 0) {
            return NO_BATCH_PRECULL;
        }
        if let Some(&index) = self.index.get(&mask) {
            return index;
        }
        let Ok(index) = u16::try_from(self.masks.len()) else {
            return NO_BATCH_PRECULL;
        };
        if index == NO_BATCH_PRECULL {
            return NO_BATCH_PRECULL;
        }
        self.masks.push(mask);
        self.index.insert(mask, index);
        index
    }
}

/// Gives each batch the preculler mask that hides all of its faces (item
/// 155): the AND of its faces' instances' masks, so a batch goes only from a
/// cell every one of its instances is skipped from (`0x5D6570` skips an
/// instance whose bit is set). A face with no mask keeps its batch drawn.
/// Ours: the original culls each instance, and a batch holds many; split by
/// mask, a batch would take twice the draws (`preculprobe`).
pub fn precull_batches<'a>(
    prepared: &mut PreparedRetainedWorld,
    order: &SourceOrder,
    triangles: &[SourceTri],
    table: &mut PrecullTable,
    mask_of: impl Fn(u32) -> Option<&'a [u8]>,
) {
    for batch in &mut prepared.batches {
        batch.precull = NO_BATCH_PRECULL;
        let buffer = if batch.texture.is_some() {
            &order.textured
        } else {
            &order.colored
        };
        let first = batch.vertex_offset / 3;
        let Some(sources) = buffer.get(first..first + batch.triangle_count) else {
            continue;
        };
        let mut hides = [0xFFu8; PRECULL_MASK_BYTES];
        let mut last = None;
        let mut any = !sources.is_empty();
        for &source in sources {
            let Some(triangle) = triangles.get(source as usize) else {
                any = false;
                break;
            };
            if last == Some(triangle.precull) {
                continue;
            }
            last = Some(triangle.precull);
            let Some(mask) =
                mask_of(triangle.precull).filter(|mask| mask.len() == PRECULL_MASK_BYTES)
            else {
                any = false;
                break;
            };
            for (bits, byte) in hides.iter_mut().zip(mask) {
                *bits &= byte;
            }
            if hides.iter().all(|&byte| byte == 0) {
                any = false;
                break;
            }
        }
        if any {
            batch.precull = table.intern(&hides);
        }
    }
    prepared.precull_masks = table.masks.clone();
}

/// One stage breadcrumb from a prepare, as the run log records it.
#[allow(dead_code)] // host-side reference for the per-record cook tests
pub struct RegionPrepareProgress {
    pub stage: &'static str,
    pub elapsed_millis: u64,
    pub detail: Option<(usize, usize, u32)>,
}

/// Where stage reports go. The worker sends them over a channel; the boot
/// path and the host tools discard or print them.
#[allow(dead_code)] // host-side reference for the per-record cook tests
pub type ProgressSink<'a> = &'a mut dyn FnMut(RegionPrepareProgress);

#[allow(dead_code)] // host-side reference for the per-record cook tests
struct Progress<'a> {
    sink: ProgressSink<'a>,
    started: Instant,
}

#[allow(dead_code)] // host-side reference for the per-record cook tests
impl Progress<'_> {
    fn stage(&mut self, stage: &'static str) {
        (self.sink)(RegionPrepareProgress {
            stage,
            elapsed_millis: self.started.elapsed().as_millis() as u64,
            detail: None,
        });
    }

    fn object(&mut self, section_index: usize, object_index: usize, solid_hash: u32) {
        (self.sink)(RegionPrepareProgress {
            stage: "triangle_extract_progress",
            elapsed_millis: self.started.elapsed().as_millis() as u64,
            detail: Some((section_index, object_index, solid_hash)),
        });
    }
}

/// Packs a batch's driveability and collision role into one byte for the
/// developer view. Bits 0-1 drive priority, 2 body collision, 3 original
/// (unrendered) collision.
pub fn debug_class_of(triangle: &SourceTri) -> u8 {
    let priority = triangle.drive_surface_priority.min(3);
    let drive = if triangle.drive_surface { priority } else { 0 };
    drive | u8::from(triangle.body_collision) << 2 | u8::from(triangle.original_collision) << 3
}

/// Whether a face is one of the world's cutouts, drawn with its vertices'
/// own light (`world_lit`). A car's are not: a car part's cutout batch takes
/// its vertices' mean.
pub fn is_world_cutout(triangle: &SourceTri) -> bool {
    triangle.texture.is_some()
        && triangle.alpha_mode == world_semantics::WorldAlphaMode::Cutout as u8
        && triangle.car_surface.is_none()
}

/// A `0x00RRGGBB` colour in the packing the draw calls take.
/// Whether a face is lit per vertex by the world's light pass (item 60):
/// a textured face of the opaque pass in the static world. Props and animated
/// parts move with matrices of their own and keep one colour a draw; the
/// backdrop has its own projection; cutouts and blends cannot be lit after
/// the fact, since what shows through them is lit already.
pub fn takes_light_pass(triangle: &SourceTri) -> bool {
    triangle.texture.is_some()
        && triangle.alpha_mode == world_semantics::WorldAlphaMode::OpaqueOrCutout as u8
        && !triangle.backdrop
        && triangle.prop.is_none()
        && triangle.anim_part.is_none()
}

/// The same test on a batch, which carries what decided it.
pub fn batch_takes_light_pass(batch: &RetainedBatch) -> bool {
    batch.texture.is_some()
        && batch.alpha_mode == world_semantics::WorldAlphaMode::OpaqueOrCutout as u8
        && !batch.backdrop
        && batch.prop.is_none()
        && batch.anim_part.is_none()
}

/// Whether a batch takes the headlamps' pool through its program, and after
/// which pass (items 57 and 92): the original swaps the headlight effect in
/// for every world solid view 9 reaches, a standing prop too, while a
/// material with blend byte 2, an added glow, becomes `worldnofog` and never
/// takes it (`0x5C5930`, HEADLIGHT.md 5.2 and 5.4). `Some(false)` after the
/// opaque pass; `Some(true)` after the cutout pass, the pool weighed by the
/// texel's alpha as the cutout's own blend weighs it. The backdrop and the
/// animated parts, whose draw is not traced, take none; the caller has left
/// out the props that are loose.
pub fn batch_pool_pass(batch: &RetainedBatch) -> Option<bool> {
    if batch.texture.is_none() || batch.backdrop || batch.anim_part.is_some() {
        return None;
    }
    match batch.alpha_mode {
        mode if mode == world_semantics::WorldAlphaMode::OpaqueOrCutout as u8 => Some(false),
        mode if mode == world_semantics::WorldAlphaMode::Cutout as u8 => Some(true),
        _ => None,
    }
}

/// A mesh colour, `0xAARRGGBB`, as the vertex buffers' RGBA8, alpha kept.
pub fn rgba8_from_argb(argb: u32) -> u32 {
    let bytes = argb.to_be_bytes();
    rgba8(bytes[1], bytes[2], bytes[3], bytes[0])
}

pub fn rgba8_from_rgb(rgb: u32) -> u32 {
    let bytes = rgb.to_be_bytes();
    rgba8(bytes[1], bytes[2], bytes[3], 255)
}

pub fn rgba8(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((a as u32) << 24) | ((b as u32) << 16) | ((g as u32) << 8) | r as u32
}

/// Flat shading for untextured world triangles, from the face normal.
pub fn shade(a: [f32; 3], b: [f32; 3], c: [f32; 3], base: [u8; 3]) -> u32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];

    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];

    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];

    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();

    let light = if len > 0.00001 {
        ((n[0] / len) * -0.40 + (n[1] / len) * 0.80 + (n[2] / len) * 0.45)
            .abs()
            .clamp(0.0, 1.0)
    } else {
        0.0
    };

    let k = 0.32 + light * 0.68;

    rgba8(
        (base[0] as f32 * k) as u8,
        (base[1] as f32 * k) as u8,
        (base[2] as f32 * k) as u8,
        255,
    )
}

/// FNV-1a over the schema version, the shared texture sources and every
/// payload record's directory fields: what a cooked file must have been
/// built from to be trusted.
pub fn cooked_fingerprint(
    directory: &track_streamer::TrackStreamer,
    y0_bytes: &[u8],
    auxiliary_tpk_bytes: &[&[u8]],
    global_tpk_bytes: &[&[u8]],
) -> u64 {
    let marks = auxiliary_tpk_bytes
        .iter()
        .map(|bytes| (bytes.len(), *bytes))
        .collect::<Vec<_>>();
    cooked_fingerprint_marked(directory, y0_bytes, &marks, global_tpk_bytes)
}

/// How much of a pack's start [`cooked_fingerprint`] reads.
const FINGERPRINT_HEAD: usize = 1024;

/// [`cooked_fingerprint`] with each auxiliary bank as its length and its
/// bytes, or no more of them than its first [`FINGERPRINT_HEAD`]
/// ([`AuxiliaryBanks::marks`]).
pub fn cooked_fingerprint_marked(
    directory: &track_streamer::TrackStreamer,
    y0_bytes: &[u8],
    auxiliary: &[(usize, &[u8])],
    global_tpk_bytes: &[&[u8]],
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut feed = |bytes: &[u8]| {
        for &byte in bytes {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    feed(&COOKED_SCHEMA_VERSION.to_le_bytes());
    feed(&(y0_bytes.len() as u64).to_le_bytes());
    if let Some(sample) = y0_bytes.get(..y0_bytes.len().min(4096)) {
        feed(sample);
    }
    let global = global_tpk_bytes.iter().map(|bytes| (bytes.len(), *bytes));
    for (length, bytes) in global.chain(auxiliary.iter().copied()) {
        feed(&(length as u64).to_le_bytes());
        if let Some(sample) = bytes.get(..bytes.len().min(FINGERPRINT_HEAD)) {
            feed(sample);
        }
    }
    for record in directory.payload_records() {
        feed(&record.section_number.to_le_bytes());
        feed(&record.stream_offset.to_le_bytes());
        feed(&record.stream_span.to_le_bytes());
        feed(&record.raw_0c.to_le_bytes());
        feed(&record.raw_10.to_le_bytes());
    }
    hash
}

/// The slot remap that keeps only the texture slots the triangles still
/// reference, in their original order: `remap[old] = Some(new)`. Applies it
/// to the triangles.
pub fn compact_texture_slots(triangles: &mut [SourceTri], slot_count: usize) -> Vec<Option<usize>> {
    let used = triangles
        .iter()
        .filter_map(|triangle| triangle.texture)
        .collect::<BTreeSet<_>>();
    let mut remap = vec![None; slot_count];
    let mut next = 0usize;
    for (old_slot, slot) in remap.iter_mut().enumerate() {
        if used.contains(&old_slot) {
            *slot = Some(next);
            next += 1;
        }
    }
    for triangle in triangles {
        triangle.texture = triangle
            .texture
            .and_then(|slot| remap.get(slot).copied().flatten());
    }
    remap
}

/// The texture-only packs outside the world stream, relative to the game
/// root, in the order they are consulted and fingerprinted. The world binds
/// 17 hashes that no world TPK contains, across 544 materials; these resolve
/// 534 of them. Without them those materials render in the magenta
/// missing-texture colour, which is what the purple light cones are.
pub const GLOBAL_TEXTURE_PACK_NAMES: [&str; 3] = [
    "GLOBAL/GLOBALB.BUN",
    "GLOBAL/InGameCommon.bun",
    "GLOBAL/GlobalTexturesNA.bin",
];

/// A texture pack's bytes: a part of a file the run keeps whole, or its own.
#[derive(Clone)]
pub struct Pack {
    file: Arc<Vec<u8>>,
    part: std::ops::Range<usize>,
}

impl From<Vec<u8>> for Pack {
    fn from(bytes: Vec<u8>) -> Self {
        Pack {
            part: 0..bytes.len(),
            file: Arc::new(bytes),
        }
    }
}

impl std::ops::Deref for Pack {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.file[self.part.clone()]
    }
}

impl AsRef<[u8]> for Pack {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

/// A global pack the caller has read already ([`global_texture_packs`]).
pub enum Held<'a> {
    /// Kept for the run: its containers stay where they are in it.
    /// GLOBALB's are 7 of its 8 MB, and stood in the heap twice.
    Kept(&'a Arc<Vec<u8>>),
    /// Let go after: its containers are copied out.
    Read(&'a [u8]),
}

/// Reads the global texture packs under `game_root` and keeps only their TPK
/// containers, with one note per pack for the log. A missing or unreadable
/// pack degrades to magenta materials rather than a failure, since none of
/// this is required in order to drive. The Vita and the PC cook must call
/// this with equivalent roots, because the blocks feed the cooked
/// fingerprint.
pub fn load_global_texture_packs(game_root: &str) -> (Vec<Vec<u8>>, Vec<String>) {
    let (packs, notes) = global_texture_packs(game_root, &[]);
    (packs.iter().map(|pack| pack.to_vec()).collect(), notes)
}

/// [`load_global_texture_packs`], taking the bytes of any pack already read
/// (`held`, by its name in [`GLOBAL_TEXTURE_PACK_NAMES`]) rather than
/// reading it again: the Vita's boot read GLOBALB's 8 MB twice
/// (REPORT-cpu 2.14).
pub fn global_texture_packs(
    game_root: &str,
    held: &[(&str, Option<Held<'_>>)],
) -> (Vec<Pack>, Vec<String>) {
    let mut blocks = Vec::<Pack>::new();
    let mut notes = Vec::<String>::new();
    for name in GLOBAL_TEXTURE_PACK_NAMES {
        let path = format!("{game_root}/{name}");
        let given = held
            .iter()
            .find(|(each, _)| *each == name)
            .and_then(|(_, bytes)| bytes.as_ref());
        let before = blocks.len();
        let copied = |bytes: &[u8]| {
            tpk_containers(bytes)
                .map(|container| Pack::from(container.to_vec()))
                .collect::<Vec<_>>()
        };
        let length = match given {
            Some(Held::Kept(file)) => {
                blocks.extend(tpk_containers(file).map(|container| {
                    let at = container.as_ptr() as usize - file.as_ptr() as usize;
                    Pack {
                        file: Arc::clone(file),
                        part: at..at + container.len(),
                    }
                }));
                file.len()
            }
            Some(Held::Read(bytes)) => {
                blocks.append(&mut copied(bytes));
                bytes.len()
            }
            None => {
                let Ok(bytes) = fs::read(&path) else {
                    notes.push(format!("{} missing", path));
                    continue;
                };
                blocks.append(&mut copied(&bytes));
                bytes.len()
            }
        };
        notes.push(format!(
            "{} bytes={} tpk_blocks={}",
            path,
            length,
            blocks.len() - before
        ));
    }
    let total: usize = blocks.iter().map(|pack| pack.len()).sum();
    notes.push(format!(
        "loaded {} blocks totalling {} KiB",
        blocks.len(),
        total / 1024
    ));
    (blocks, notes)
}

/// The directory record holding Bayview's shared texture pool
/// (`Location4\\TempTextures.tpk`).
pub const Y0_RECORD_NAME: &str = "Y0";

/// The shared texture pool, read from the stream.
pub fn read_y0(
    directory: &track_streamer::TrackStreamer,
    stream_path: &str,
) -> Result<Vec<u8>, String> {
    let record = directory
        .find_name(Y0_RECORD_NAME)
        .ok_or_else(|| "TrackStreamer record Y0 missing".to_string())?;
    vita_stream::read_stream_record(stream_path, record)
}

/// The auxiliary asset banks: L4RA's `X*` records own shared scenery solids
/// and its small `Y1/Y2/...` records own auxiliary textures. Both classes
/// stay outside spatial residency and are inputs to every region build.
pub fn read_auxiliary_banks(
    directory: &track_streamer::TrackStreamer,
    stream_path: &str,
) -> Result<Vec<Vec<u8>>, String> {
    auxiliary_records(directory)
        .map(|record| vita_stream::read_stream_record(stream_path, record))
        .collect()
}

/// The auxiliary banks' directory records, in the order they are consulted.
fn auxiliary_records(
    directory: &track_streamer::TrackStreamer,
) -> impl Iterator<Item = &track_streamer::TrackStreamerRecord> {
    directory.records.iter().take(26).filter(|record| {
        record.name != Y0_RECORD_NAME
            && (record.name.starts_with('X') || record.name.starts_with('Y'))
    })
}

/// The auxiliary banks as a start reads them: the texture banks (`Y1`,
/// `Y2`, ...) whole and of the solids' (`X0`, ...) only the head the
/// fingerprint takes. The solids are for a cook alone, and with every
/// record cooked Bayview's 13.5 MB of them were read at each start and held
/// for the run for nothing.
pub struct AuxiliaryBanks {
    banks: Vec<(usize, Vec<u8>)>,
}

impl AuxiliaryBanks {
    pub fn read(
        directory: &track_streamer::TrackStreamer,
        stream_path: &str,
    ) -> Result<Self, String> {
        let banks = auxiliary_records(directory)
            .map(|record| {
                let length = record.stream_span as usize;
                let bytes = if record.name.starts_with('X') {
                    vita_stream::read_stream_head(stream_path, record, FINGERPRINT_HEAD)
                } else {
                    vita_stream::read_stream_record(stream_path, record)
                };
                bytes.map(|bytes| (length, bytes))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { banks })
    }

    /// Each bank's length and what is held of it, for
    /// [`cooked_fingerprint_marked`].
    pub fn marks(&self) -> Vec<(usize, &[u8])> {
        self.banks
            .iter()
            .map(|(length, bytes)| (*length, bytes.as_slice()))
            .collect()
    }

    /// The texture banks, for a run whose records are all cooked.
    pub fn textures(self) -> Vec<Vec<u8>> {
        self.banks
            .into_iter()
            .filter(|(length, bytes)| bytes.len() == *length)
            .map(|(_, bytes)| bytes)
            .collect()
    }
}

/// The records a region's runs load: its world sections and the held
/// records, panoramas and far rows, some visible list names. A cook makes
/// these (`cook_driver`), and with a file for each no load cooks.
pub fn records_loaded(
    primary: std::ops::RangeInclusive<usize>,
    residency_index: &vita_residency::VitaResidencyIndex,
    supplemental_index: &vita_supplements::VitaSupplementIndex,
    visible: Option<&crate::drivable_sections::DrivableSections>,
) -> Vec<usize> {
    let listed = visible.map(|visible| {
        visible
            .visible
            .iter()
            .flat_map(|(_, seen)| seen.iter().copied())
            .collect::<BTreeSet<u16>>()
    });
    primary
        .filter(|&record| residency_index.section(record).is_some())
        .chain(
            supplemental_index
                .held(visible)
                .into_iter()
                .filter(|held| {
                    listed
                        .as_ref()
                        .is_none_or(|listed| held.scenes.iter().any(|scene| listed.contains(scene)))
                })
                .map(|held| held.record_index),
        )
        .collect()
}

/// TPK container id, the one chunk a global pack holds that the world reads.
pub const CHUNK_TPK_CONTAINER: u32 = 0xB330_0000;

/// The TPK containers of a global pack, each as its own independently
/// parseable block. A pack is mostly data the world has no use for:
/// `GLOBALB.BUN` is 8 MB of which 7 MB is TPK, and only its first container
/// holds anything the world binds.
pub fn slice_tpk_containers(bytes: &[u8]) -> Vec<Vec<u8>> {
    tpk_containers(bytes).map(<[u8]>::to_vec).collect()
}

/// [`slice_tpk_containers`] where the pack stands, nothing copied.
pub fn tpk_containers(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut at = 0usize;
    std::iter::from_fn(move || loop {
        let header = bytes.get(at..at.checked_add(8)?)?;
        let id = u32::from_le_bytes(header[..4].try_into().unwrap());
        let size = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        let end = (at + 8).checked_add(size)?;
        let block = bytes.get(at..end)?;
        at = end;
        if id == CHUNK_TPK_CONTAINER {
            return Some(block);
        }
    })
}

pub fn bounds_for_triangle_indices(triangles: &[SourceTri], indices: &[usize]) -> ([f32; 3], f32) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for point in indices.iter().flat_map(|&index| triangles[index].p) {
        for axis in 0..3 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    let center = [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ];
    let radius = indices
        .iter()
        .flat_map(|&index| triangles[index].p)
        .map(|point| {
            let delta = [
                point[0] - center[0],
                point[1] - center[1],
                point[2] - center[2],
            ];
            dot(delta, delta).sqrt()
        })
        .fold(0.0f32, f32::max);
    (center, radius)
}

/// Lays the triangles out as the GPU will draw them: partitioned by spatial
/// cell and render state, three vertices per triangle, with one batch per
/// bucket (split at `MAX_TRIANGLES_PER_DRAW`).
pub fn prepare_retained_world(triangles: &[SourceTri]) -> Result<PreparedRetainedWorld, String> {
    prepare_retained_world_with(triangles, &BATCH_POLICY)
}

/// [`prepare_retained_world`] under another batching policy.
pub fn prepare_retained_world_with(
    triangles: &[SourceTri],
    policy: &BatchPolicy,
) -> Result<PreparedRetainedWorld, String> {
    prepare_retained_world_recording(triangles, policy, None)
}

/// Which source triangle each triangle of the two vertex buffers came from,
/// in buffer order: untextured, then textured. The car's light reads its
/// stored normals through this (`car_light`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceOrder {
    pub colored: Vec<u32>,
    pub textured: Vec<u32>,
}

/// [`prepare_retained_world`], and where each buffered triangle came from.
/// A car face's material class for the batch key, 0 for the world's.
fn car_surface_key(triangle: &SourceTri) -> u8 {
    triangle.car_surface.map_or(0, |surface| surface as u8 + 1)
}

pub fn prepare_retained_world_ordered(
    triangles: &[SourceTri],
) -> Result<(PreparedRetainedWorld, SourceOrder), String> {
    let mut order = SourceOrder::default();
    let prepared = prepare_retained_world_recording(triangles, &BATCH_POLICY, Some(&mut order))?;
    Ok((prepared, order))
}

fn prepare_retained_world_recording(
    triangles: &[SourceTri],
    policy: &BatchPolicy,
    mut order: Option<&mut SourceOrder>,
) -> Result<PreparedRetainedWorld, String> {
    // The two large buffers come first, before anything else allocates.
    //
    // Run 0028 failed twice with "retained memory reserve failed kind=textured
    // count=585918 bytes=11718360" while 171 MB was free, once in record 57
    // and once in record 53. Those are dense regions, about 195,000 triangles
    // against a normal 93,000, and 585,918 vertices at 20 bytes each wants
    // 11.7 MB **contiguous**. Free memory was never the problem.
    //
    // What this used to do was bucket every triangle first - a BTreeMap of
    // several thousand small `Vec`s, each growing by doubling - and only then
    // ask for the 11.7 MB. By that point the heap has been combed through by
    // thousands of small allocations. Asking for the big block first, while
    // the heap is as clean as it will get, is the whole fix.
    //
    // The vertex count does not depend on the bucketing: three vertices per
    // triangle either way. So this can be known up front.
    let textured_triangles = triangles
        .iter()
        .filter(|triangle| triangle.texture.is_some())
        .count();
    let colored_triangles = triangles.len().saturating_sub(textured_triangles);
    let textured_count = textured_triangles
        .checked_mul(3)
        .ok_or_else(|| "retained textured vertex count overflow".to_string())?;
    let colored_count = colored_triangles
        .checked_mul(3)
        .ok_or_else(|| "retained colored vertex count overflow".to_string())?;
    let mut textured_vertices = Vec::<TextureVertex>::new();
    textured_vertices
        .try_reserve_exact(textured_count)
        .map_err(|error| {
            format!(
                "retained memory reserve failed kind=textured count={} bytes={} error={}",
                textured_count,
                textured_count.saturating_mul(mem::size_of::<TextureVertex>()),
                error,
            )
        })?;
    let mut vertex_lights = Vec::<u32>::new();
    vertex_lights
        .try_reserve_exact(textured_count)
        .map_err(|error| {
            format!(
                "retained memory reserve failed kind=lights count={} error={}",
                textured_count, error,
            )
        })?;
    let mut colored_vertices = Vec::<ColorVertex>::new();
    colored_vertices
        .try_reserve_exact(colored_count)
        .map_err(|error| {
            format!(
                "retained memory reserve failed kind=colored count={} bytes={} error={}",
                colored_count,
                colored_count.saturating_mul(mem::size_of::<ColorVertex>()),
                error,
            )
        })?;

    // Then partition spatially, then by texture/material state. This keeps
    // culling useful without turning every object into its own draw call.
    // Its last slot is the world 0, the faces the cube leaves out 1 (item
    // 14), so a cell's two are batched apart, and the backdrop 2 and 3.
    type SpatialKey = (i32, i32, i32, i32, u8, u32, u8);
    let spatial_key = |triangle: &SourceTri| -> SpatialKey {
        // Backdrop geometry is not in the world and must not be chunked by
        // where it happens to sit. The sky dome is generated around the
        // origin at horizon radius and then translated onto the camera every
        // frame, so its triangles have no fixed world position to bucket by
        // and are never culled. Chunking it anyway spread 224 triangles over
        // 32-metre cells and produced, in run 0032, **448 batches of one
        // triangle each** for two textures. Collapsing the cell for backdrop
        // triangles leaves only texture, alpha mode and tint in the key, and
        // the dome draws as one batch per texture. A panorama's section is
        // kept apart (item 90): the runtime draws it only where the camera's
        // drivable section lists it.
        if triangle.backdrop {
            return (
                i32::from(triangle.section),
                0,
                0,
                triangle.texture.map(|slot| slot as i32).unwrap_or(-1),
                triangle.alpha_mode,
                triangle.tint,
                2 + u8::from(triangle.cube_hidden),
            );
        }
        // A prop moves as one piece, so it is not split by where it stands;
        // the bucket key below keeps each prop apart from the rest. An
        // animated part likewise.
        if triangle.prop.is_some() || triangle.anim_part.is_some() {
            return (
                0,
                0,
                0,
                triangle.texture.map(|slot| slot as i32).unwrap_or(-1),
                triangle.alpha_mode,
                triangle.tint,
                u8::from(triangle.cube_hidden),
            );
        }
        let center = [
            (triangle.p[0][0] + triangle.p[1][0] + triangle.p[2][0]) / 3.0,
            (triangle.p[0][1] + triangle.p[1][1] + triangle.p[2][1]) / 3.0,
            (triangle.p[0][2] + triangle.p[1][2] + triangle.p[2][2]) / 3.0,
        ];
        (
            (center[0] / policy.cell(triangle.alpha_mode).0).floor() as i32,
            (center[1] / policy.cell(triangle.alpha_mode).0).floor() as i32,
            (center[2] / policy.cell(triangle.alpha_mode).1).floor() as i32,
            triangle.texture.map(|slot| slot as i32).unwrap_or(-1),
            triangle.alpha_mode,
            triangle.tint,
            u8::from(triangle.cube_hidden),
        )
    };

    // How much geometry each spatial group holds, which decides how finely its
    // lighting may be banded. A group too small to fill a draw call gains
    // nothing from a split and costs a call, which is half of what made run
    // 0027 draw 15,506 batches at 12.4 fps.
    let mut group_sizes = BTreeMap::<SpatialKey, usize>::new();
    for triangle in triangles {
        *group_sizes.entry(spatial_key(triangle)).or_default() += 1;
    }

    let mut buckets =
        BTreeMap::<(u32, u16, u16, u16, i32, i32, i32, u8, u8, i32, u32, u32), Vec<usize>>::new();
    for (index, triangle) in triangles.iter().enumerate() {
        let spatial = spatial_key(triangle);
        // Only the passes that read the baked colour are banded. The additive
        // pass takes `emissive_tint` and the backdrop takes the world master,
        // neither with per-batch lighting, so banding them would buy draw
        // calls and nothing else. A prop is a few dozen faces drawn with its
        // own matrix, and one band keeps it one call per texture.
        // Nor are the faces the light pass lights per vertex (item 60), or
        // the world's cutouts since theirs read their vertices too
        // (`world_lit`): their draw takes no colour of its own, so a cell's
        // faces are one batch a texture.
        let bands = if triangle.backdrop
            || triangle.prop.is_some()
            || triangle.anim_part.is_some()
            || triangle.alpha_mode == world_semantics::WorldAlphaMode::Blend as u8
            || takes_light_pass(triangle)
            || is_world_cutout(triangle)
        {
            1
        } else {
            policy.bands_for_group(group_sizes.get(&spatial).copied().unwrap_or(0))
        };
        let key = (
            // A race's barriers first, so the static world is one run and a
            // group's faces never share a batch with it (item 90).
            // Then the world detail, so a switch keeps or drops whole
            // batches (N64).
            // Then a car face's material class, so a batch that takes its
            // vertices' mean light (the cutouts) is one material's: a rim
            // and its tyre share one texture, and the painted rim's pearl
            // tinted the tyre (run 0269's paint shop).
            u32::from(car_surface_key(triangle)) << 16
                | u32::from(triangle.barrier) << 8
                | u32::from(triangle.lod),
            // Then each prop's faces, contiguous and never sharing a batch
            // with the static world or another prop; an animated part's the
            // same.
            triangle.prop.unwrap_or(u16::MAX),
            triangle.anim_part.unwrap_or(u16::MAX),
            // Then each scene a far row's faces carry, so a batch is drawn
            // or not by one camera list (item 90, N5); 0 for the rest.
            triangle.section,
            spatial.0,
            spatial.1,
            spatial.2,
            // The pass before the texture, so a cell's opaque faces are one
            // run of the vertex buffer and the light pass draws them in one
            // call (item 60).
            spatial.4,
            spatial.6,
            spatial.3,
            spatial.5,
            // Last, so a chunk's bands sit next to each other in the vertex
            // buffer and a later pass can merge them back when the frame
            // budget is tight.
            world_lights::vertex_light_band(triangle.light, bands),
        );
        let bucket = buckets.entry(key).or_default();
        if bucket.len() == bucket.capacity() {
            bucket
                .try_reserve(bucket.capacity().max(4))
                .map_err(|error| {
                    format!(
                        "retained bucket memory reserve failed triangles={} error={}",
                        triangles.len(),
                        error,
                    )
                })?;
        }
        bucket.push(index);
    }

    let batch_count = buckets
        .values()
        .try_fold(0usize, |count, indices| {
            count.checked_add(indices.len().div_ceil(MAX_TRIANGLES_PER_DRAW))
        })
        .ok_or_else(|| "retained batch count overflow".to_string())?;
    let mut batches = Vec::<RetainedBatch>::new();
    batches.try_reserve_exact(batch_count).map_err(|error| {
        format!(
            "retained memory reserve failed kind=batches count={} bytes={} error={}",
            batch_count,
            batch_count.saturating_mul(mem::size_of::<RetainedBatch>()),
            error,
        )
    })?;

    for indices in buckets.values() {
        for chunk in indices.chunks(MAX_TRIANGLES_PER_DRAW) {
            let texture = triangles[chunk[0]].texture;
            let vertex_offset = if texture.is_some() {
                textured_vertices.len()
            } else {
                colored_vertices.len()
            };

            for &triangle_index in chunk {
                let triangle = &triangles[triangle_index];
                if let Some(order) = order.as_deref_mut() {
                    if texture.is_some() {
                        order.textured.push(triangle_index as u32);
                    } else {
                        order.colored.push(triangle_index as u32);
                    }
                }
                if texture.is_some() {
                    for vertex in 0..3 {
                        textured_vertices.push(TextureVertex {
                            x: triangle.p[vertex][0],
                            y: triangle.p[vertex][1],
                            z: triangle.p[vertex][2],
                            u: triangle.uv[vertex][0],
                            v: triangle.uv[vertex][1],
                        });
                        // With the vertex's own alpha, the road's `v0.a` in
                        // its reflectivity (item 57).
                        vertex_lights.push(rgba8_from_argb(triangle.vertex_light[vertex]));
                    }
                } else {
                    let color = match triangle.car_surface {
                        // The car is lit from its material class, because it
                        // carries no baked vertex lighting of its own.
                        Some(surface) => {
                            let lit =
                                car_materials::shade_car(triangle.p, triangle.base_color, surface);
                            // Glass is the one surface that is not opaque, and
                            // writing 255 here is what made the blend it is
                            // already routed through a no-op.
                            rgba8(
                                lit[0],
                                lit[1],
                                lit[2],
                                car_materials::surface_alpha(surface),
                            )
                        }
                        None => shade(
                            triangle.p[0],
                            triangle.p[1],
                            triangle.p[2],
                            triangle.base_color,
                        ),
                    };
                    for point in triangle.p {
                        colored_vertices.push(ColorVertex {
                            x: point[0],
                            y: point[1],
                            z: point[2],
                            color,
                        });
                    }
                }
            }

            let (center, radius) = bounds_for_triangle_indices(triangles, chunk);
            batches.push(RetainedBatch {
                texture,
                alpha_mode: triangles[chunk[0]].alpha_mode,
                backdrop: triangles[chunk[0]].backdrop,
                tint: triangles[chunk[0]].tint,
                debug_class: debug_class_of(&triangles[chunk[0]]),
                prop: triangles[chunk[0]].prop,
                anim_part: triangles[chunk[0]].anim_part,
                barrier: triangles[chunk[0]].barrier,
                lod: triangles[chunk[0]].lod,
                section: triangles[chunk[0]].section,
                precull: NO_BATCH_PRECULL,
                cube_hidden: triangles[chunk[0]].cube_hidden,
                baked_light: rgba8_from_rgb(world_lights::mean_vertex_light(
                    chunk.iter().map(|&index| triangles[index].light),
                )),
                vertex_offset,
                vertex_count: chunk.len() * 3,
                triangle_count: chunk.len(),
                center,
                radius,
            });
        }
    }

    Ok(PreparedRetainedWorld {
        textured_vertices,
        vertex_lights,
        colored_vertices,
        batches,
        triangles: triangles.len(),
        precull_masks: Vec::new(),
    })
}

/// Whether a placed object contributes triangles at all: the same filter the
/// counting pass and the extraction pass apply, in one place so they cannot
/// drift apart. The light markers' flares take it too: the original spawns
/// them for the instances its player views draw.
pub fn object_is_placed(
    region: &world_region::WorldRegion,
    section_index: usize,
    section: &world_region::RegionSection,
    object: &world_scene::SceneObject,
    admit: &dyn Fn(usize, &world_scene::SceneObject) -> bool,
    animated: Option<&crate::world_anim::AnimatedCopies>,
) -> Result<Option<&'static str>, String> {
    // An animated part's static copy carries `0x10` like everything else the
    // player view never draws, and is drawn all the same: a door's as the
    // scenery it is in free roam, a running part's through its motion.
    let animated_copy = animated
        .and_then(|copies| copies.find(object.solid_hash, object.position))
        .is_some();
    if !(animated_copy || world::original_player_view_draws(object.flags))
        || (world_semantics::is_race_event_object(&object.scenery_name)
            && !crate::race_barriers::switched(object.barrier))
        || !(world_semantics::is_local_world_object(&object.scenery_name)
            || world_semantics::is_drawable_backdrop(&object.scenery_name))
        || !admit(section_index, object)
    {
        return Ok(None);
    }
    let mesh = section
        .meshes
        .get(object.mesh_index)
        .ok_or_else(|| "bad WorldRegion mesh index".to_string())?;
    if section.distant_aggregates {
        return Ok(Some("placed"));
    }
    let material_texture_names = mesh
        .materials
        .iter()
        .filter_map(|material| {
            region
                .texture_for_section(section_index, material.texture_hash)
                .map(|texture| texture.name.as_str())
        })
        .collect::<Vec<_>>();
    if world_semantics::is_distant_lod_aggregate(
        &object.scenery_name,
        &mesh.name,
        &material_texture_names,
    ) {
        return Ok(None);
    }
    Ok(Some("placed"))
}

/// An upper bound on the triangles extraction will emit, so the output can
/// be reserved once. `WorldRegion::total_triangles` counts each decoded mesh
/// once, while extraction emits it once per placed object.
pub fn placed_triangle_upper_bound(
    region: &world_region::WorldRegion,
    admit: &dyn Fn(usize, &world_scene::SceneObject) -> bool,
    animated: Option<&crate::world_anim::AnimatedCopies>,
) -> Result<usize, String> {
    let mut count = 0usize;
    for (section_index, section) in region.sections.iter().enumerate() {
        for object in &section.objects {
            if object_is_placed(region, section_index, section, object, admit, animated)?.is_none()
            {
                continue;
            }
            let mesh = section
                .meshes
                .get(object.mesh_index)
                .ok_or_else(|| "bad WorldRegion mesh index during triangle count".to_string())?;
            for material in &mesh.materials {
                if material.index_count % 3 != 0 {
                    return Err("world material index count is not divisible by three".to_string());
                }
                let end = material.index_offset.saturating_add(material.index_count);
                if end > mesh.indices.len() {
                    return Err(
                        "world material index range invalid during triangle count".to_string()
                    );
                }
                count = count
                    .checked_add(material.index_count / 3)
                    .ok_or_else(|| "placed triangle count overflow".to_string())?;
            }
        }
    }
    Ok(count)
}

/// Every placed, free-roam-visible, local-world object the `admit` filter
/// accepts, as world-space `SourceTri`s with their render and collision roles
/// decided. `admit` sees the section index and the object; per-record
/// cooking supplies the ownership rule.
/// `breakables`, when given, are the original's breakable props
/// (`smokeables`): each one found is listed in `props`, its faces carry its
/// index there, and it collides with nothing static, because the runtime
/// moves it. `animated`, when given, finds the animated parts' static copies
/// (`world_anim`): a running part's is listed in `anim_parts` the same way.
#[allow(clippy::too_many_arguments)]
pub fn extract_source_triangles(
    region: &world_region::WorldRegion,
    admit: &dyn Fn(usize, &world_scene::SceneObject) -> bool,
    breakables: Option<&crate::smokeables::Breakables>,
    triangles: &mut Vec<SourceTri>,
    props: &mut Vec<crate::smokeables::CookedProp>,
    animated: Option<&crate::world_anim::AnimatedCopies>,
    anim_parts: &mut Vec<crate::world_anim::CookedAnimPart>,
    collision_source_names: &mut CollisionSourceNames,
    progress: &mut dyn FnMut(usize, usize, u32),
) -> Result<(), String> {
    extract_source_triangles_tagged(
        region,
        admit,
        &|_| false,
        breakables,
        triangles,
        props,
        animated,
        anim_parts,
        collision_source_names,
        progress,
    )
}

/// [`extract_source_triangles`], the faces of every section `tagged` names
/// (by its index) carrying their scene in `SourceTri::section` as a
/// panorama's do: a far row's (item 90, N5), which the runtime draws only
/// where the camera's list names it, and the cook keeps out of the primary
/// record that collides with it.
#[allow(clippy::too_many_arguments)]
pub fn extract_source_triangles_tagged(
    region: &world_region::WorldRegion,
    admit: &dyn Fn(usize, &world_scene::SceneObject) -> bool,
    tagged: &dyn Fn(usize) -> bool,
    breakables: Option<&crate::smokeables::Breakables>,
    triangles: &mut Vec<SourceTri>,
    props: &mut Vec<crate::smokeables::CookedProp>,
    animated: Option<&crate::world_anim::AnimatedCopies>,
    anim_parts: &mut Vec<crate::world_anim::CookedAnimPart>,
    collision_source_names: &mut CollisionSourceNames,
    progress: &mut dyn FnMut(usize, usize, u32),
) -> Result<(), String> {
    for (section_index, section) in region.sections.iter().enumerate() {
        let scene_tagged = tagged(section_index);
        for (object_index, object) in section.objects.iter().enumerate() {
            if object_index % 256 == 0 {
                progress(section_index, object_index, object.solid_hash);
            }
            if object_is_placed(region, section_index, section, object, admit, animated)?.is_none()
            {
                continue;
            }

            let object_determinant = world_scene::rotation_determinant(object.rotation);
            let transform_is_finite = object.position.iter().all(|value| value.is_finite())
                && object
                    .rotation
                    .iter()
                    .flatten()
                    .all(|value| value.is_finite())
                && object.bounds_min.iter().all(|value| value.is_finite())
                && object.bounds_max.iter().all(|value| value.is_finite());
            if !transform_is_finite {
                continue;
            }

            let mesh = section
                .meshes
                .get(object.mesh_index)
                .ok_or_else(|| "bad WorldRegion mesh index".to_string())?;

            // A breakable prop keeps its faces to itself: listed once, batched
            // on its own, colliding with nothing static.
            // A world-detail copy (N64) is the static world's alone: a prop
            // and a running part keep their high mesh at every detail.
            let special = breakables.is_some_and(|breakables| {
                breakables
                    .spawner(section.section_number, object.instance_index)
                    .is_some()
            }) || animated
                .and_then(|copies| copies.find(object.solid_hash, object.position))
                .is_some_and(|copy| copy.moves || copy.door);
            if special && object.lod == world_scene::LOD_NORMAL {
                continue;
            }
            let lod = if special {
                world_scene::LOD_BOTH
            } else {
                object.lod
            };
            let prop = match breakables.and_then(|breakables| {
                breakables.spawner(section.section_number, object.instance_index)
            }) {
                Some(spawner) => {
                    let index = u16::try_from(props.len())
                        .map_err(|_| "more than 65,535 props in one record".to_string())?;
                    props.push(crate::smokeables::CookedProp {
                        model_key: spawner.model_key,
                        section: section.section_number as u16,
                        instance: object.instance_index as u16,
                        origin: object.position,
                        axes: object.rotation,
                        local_min: [f32::INFINITY; 3],
                        local_max: [f32::NEG_INFINITY; 3],
                    });
                    Some(index)
                }
                None => None,
            };
            // A running animated part keeps its faces to itself the same way,
            // listed with where its copy stands, and so does a shop's door,
            // which the shop scenes open and shut (`shop_scene`).
            let anim_part = match animated
                .and_then(|copies| copies.find(object.solid_hash, object.position))
            {
                Some(copy) if (copy.moves || copy.door) && prop.is_none() => {
                    let index = u16::try_from(anim_parts.len())
                        .map_err(|_| "more than 65,535 animated parts in one record".to_string())?;
                    anim_parts.push(crate::world_anim::CookedAnimPart {
                        placement: copy.placement,
                        node: copy.node,
                        origin: object.position,
                        axes: object.rotation,
                    });
                    Some(index)
                }
                _ => None,
            };

            for material in &mesh.materials {
                let start = material.index_offset;
                let end = start.saturating_add(material.index_count);
                let run = mesh
                    .indices
                    .get(start..end)
                    .ok_or_else(|| "world material index range invalid".to_string())?;

                if run.len() % 3 != 0 {
                    return Err("world material index count is not divisible by three".to_string());
                }

                let texture_slot = section
                    .texture_binding(material.texture_hash)
                    .map(|binding| binding.texture_index);

                let is_backdrop = world_semantics::is_drawable_backdrop(&object.scenery_name);
                let object_mesh_name = format!("{} {}", object.scenery_name, mesh.name,);
                let decoded_texture = texture_slot.and_then(|slot| region.textures.get(slot));
                let texture_name = decoded_texture.map(|texture| texture.name.as_str());
                let drive_surface_priority =
                    surface_height::drive_surface_priority(&object_mesh_name, texture_name);
                let drive_surface = drive_surface_priority > 0;
                // What the name rules say, which the collision keeps: the lit
                // windows and the signs are facades, and what the car hits
                // must not follow how they are drawn.
                let named_alpha_mode = world_semantics::world_alpha_mode_for_material(
                    &object.scenery_name,
                    &mesh.name,
                    texture_name,
                    material.texture_hash,
                    material.shader,
                    material.flags,
                    world_semantics::TextureAlphaEvidence::from_shape(
                        decoded_texture.map(|texture| texture.alpha_shape()),
                    ),
                );
                // The pass by the texture's own pack bytes, as the original
                // decides it; by name only for a texture that resolved
                // nowhere.
                let alpha_mode = world_semantics::world_alpha_mode_for_texture(
                    &object.scenery_name,
                    &mesh.name,
                    texture_name,
                    material.texture_hash,
                    material.shader,
                    material.flags,
                    world_semantics::TextureAlphaEvidence::from_shape(
                        decoded_texture.map(|texture| texture.alpha_shape()),
                    ),
                    decoded_texture.map(|texture| world_semantics::PackBlend {
                        blend: texture.blend,
                        alpha_test: texture.alpha_test,
                    }),
                );
                // An emitter with no texture behind it is dropped entirely:
                // not drawn, and so not collided with either. Light cones and
                // beams bind two material hashes that no pack in the install
                // carries, so there is no artwork to draw and the alternative
                // is the opaque magenta cone that has been blocking the car
                // since v28. It comes back as a real emitter the day those
                // hashes are located.
                if texture_slot.is_none() && alpha_mode == world_semantics::WorldAlphaMode::Blend {
                    continue;
                }
                let collision_role = if prop.is_some() || anim_part.is_some() {
                    None
                } else {
                    world_semantics::body_collision_role_for_material(
                        &object.scenery_name,
                        &mesh.name,
                        texture_name,
                        material.texture_hash,
                    )
                };

                let base_color = if texture_slot.is_some() {
                    [96, 100, 108]
                } else {
                    [170, 80, 190]
                };
                // Only additive materials: the vertex colours on ordinary
                // scenery are baked lighting, which the batch's light carries.
                // An added material is drawn in its mesh's own colour, which
                // the world's doubling brings to `sat(2 tex vc)`.
                let tint = if alpha_mode == world_semantics::WorldAlphaMode::Blend {
                    world_semantics::added_tint(
                        &object.scenery_name,
                        world_semantics::mean_colour(
                            run.iter()
                                .filter_map(|index| mesh.vertices.get(*index as usize))
                                .map(|vertex| vertex.colour),
                        ),
                    )
                } else {
                    0x00FF_FFFF
                };

                for idx in run.chunks_exact(3) {
                    let a = idx[0] as usize;
                    let b = idx[1] as usize;
                    let c = idx[2] as usize;

                    if a >= mesh.vertices.len()
                        || b >= mesh.vertices.len()
                        || c >= mesh.vertices.len()
                    {
                        return Err("world triangle index out of range".to_string());
                    }

                    let va = &mesh.vertices[a];
                    let vb = &mesh.vertices[b];
                    let vc = &mesh.vertices[c];

                    let mut points = [
                        world_scene::transform_scene_position(
                            va.position,
                            object.position,
                            object.rotation,
                        ),
                        world_scene::transform_scene_position(
                            vb.position,
                            object.position,
                            object.rotation,
                        ),
                        world_scene::transform_scene_position(
                            vc.position,
                            object.position,
                            object.rotation,
                        ),
                    ];
                    let mut uvs = [va.uv, vb.uv, vc.uv];
                    // A mirrored instance reverses triangle facing when the
                    // transform is applied on the CPU, and every signed test
                    // downstream then gets the opposite answer. The PC viewer
                    // has done this since it was written; the Vita runtime did
                    // not, which left a tenth of the world's walls facing
                    // inward and every drive surface on a mirrored instance
                    // reading as a ceiling.
                    world_scene::preserve_winding_after_transform(
                        &mut points,
                        &mut uvs,
                        object_determinant,
                    );
                    if !points.iter().flatten().all(|value| value.is_finite())
                        || ![va.uv, vb.uv, vc.uv]
                            .iter()
                            .flatten()
                            .all(|value| value.is_finite())
                    {
                        continue;
                    }
                    // The night, as the solid ships it: each vertex's own
                    // for the light pass, in the winding the swap above
                    // left, and their mean for the passes that take one.
                    let mut vertex_light = [va.colour, vb.colour, vc.colour];
                    if object_determinant < 0.0 {
                        vertex_light.swap(1, 2);
                    }
                    let light = world_lights::face_light(vertex_light);
                    let normal = triangle_normal(&points);
                    let normal_length = dot(normal, normal).sqrt();
                    let vertical_span = points
                        .iter()
                        .map(|point| point[2])
                        .fold((f32::INFINITY, f32::NEG_INFINITY), |span, z| {
                            (span.0.min(z), span.1.max(z))
                        });
                    let family = world_semantics::object_family(&object.scenery_name);
                    let route_partition_face =
                        matches!(family, world_semantics::ObjectFamily::Terrain)
                            && world_semantics::is_route_opening_candidate(
                                &object.scenery_name,
                                &mesh.name,
                                texture_name,
                            );
                    // A named ramp/deck may have a steep but intentional
                    // support face. Keep only its near-upright skirt as a
                    // chassis wall so the same polygon cannot be both ground
                    // and an invisible barrier on the uphill approach.
                    let wall_up_limit = if drive_surface {
                        surface_height::DRIVE_SURFACE_MIN_UP
                    } else {
                        0.55
                    };
                    let wall_shaped = named_alpha_mode != world_semantics::WorldAlphaMode::Blend
                        && collision_role.is_some()
                        && normal_length > 0.0001
                        && normal[2].abs() / normal_length < wall_up_limit
                        && vertical_span.1 - vertical_span.0 > 0.18;
                    // Opened only provisionally: `close_terrain_steps` shuts
                    // every one that turns out to be a kerb, a median, a
                    // retaining wall or the rim of the map, once the ground
                    // either side of it is known.
                    let route_partition = wall_shaped && route_partition_face;
                    let body_collision = wall_shaped && !route_partition_face;
                    let body_ledge_departure =
                        matches!(
                            collision_role,
                            Some(world_semantics::BodyCollisionRole::Structural)
                        ) || world_semantics::is_driveable_deck(&object_mesh_name);

                    let collision_source = collision_source_hash(
                        &object.scenery_name,
                        &mesh.name,
                        material.texture_hash,
                    );
                    // Only faces that can actually be hit are worth naming.
                    if body_collision || drive_surface || route_partition {
                        collision_source_names.record(
                            collision_source,
                            &object.scenery_name,
                            &mesh.name,
                        );
                    }

                    if let Some(index) = prop {
                        let entry = &mut props[index as usize];
                        for point in points {
                            let local = entry.local(point);
                            for axis in 0..3 {
                                entry.local_min[axis] = entry.local_min[axis].min(local[axis]);
                                entry.local_max[axis] = entry.local_max[axis].max(local[axis]);
                            }
                        }
                    }
                    triangles.push(SourceTri {
                        tint,
                        light,
                        vertex_light,
                        p: points,
                        uv: uvs,
                        texture: texture_slot,
                        base_color,
                        car_surface: None,
                        preserve_alpha: matches!(
                            alpha_mode,
                            world_semantics::WorldAlphaMode::Cutout
                                | world_semantics::WorldAlphaMode::Blend
                        ),
                        alpha_mode: alpha_mode as u8,
                        backdrop: is_backdrop,
                        // A prop is never ground: it moves. Nor is an
                        // animated part, nor the horizon.
                        drive_surface: drive_surface
                            && prop.is_none()
                            && anim_part.is_none()
                            && !is_backdrop
                            && lod != world_scene::LOD_NORMAL,
                        drive_surface_priority: if prop.is_none()
                            && anim_part.is_none()
                            && !is_backdrop
                        {
                            drive_surface_priority
                        } else {
                            0
                        },
                        body_collision,
                        body_one_sided: matches!(
                            collision_role,
                            Some(world_semantics::BodyCollisionRole::Structural)
                        ),
                        body_ledge_departure,
                        collision_source,
                        original_collision: false,
                        route_partition,
                        prop,
                        anim_part,
                        barrier: object.barrier,
                        lod,
                        section: if is_backdrop || scene_tagged {
                            u16::try_from(section.section_number).unwrap_or(0)
                        } else {
                            0
                        },
                        precull: crate::region_geometry::precull_key(
                            section_index,
                            object.preculler_index,
                            &section.precull_masks,
                        ),
                        cube_hidden: mesh.cube_hidden,
                    });
                }
            }
        }
    }
    Ok(())
}

/// The shared inputs a prepare needs beyond the target: the directory, the
/// two spatial indices, the stream path and the texture sources every
/// region resolves against.
#[derive(Clone, Copy)]
pub struct PrepareInputs<'a> {
    pub directory: &'a track_streamer::TrackStreamer,
    pub residency_index: &'a vita_residency::VitaResidencyIndex,
    pub supplemental_index: &'a vita_supplements::VitaSupplementIndex,
    pub stream_path: &'a str,
    pub y0_bytes: &'a [u8],
    pub auxiliary_tpk_bytes: &'a [&'a [u8]],
    pub global_tpk_bytes: &'a [&'a [u8]],
    /// `TRACKS/ROUTESL4RA/RoutesFreeRoam.bin`, which is what says where a
    /// terrain cap may stay open. Without it every such face stays open, as
    /// it was before v51.
    pub routes: Option<&'a route_network::RouteNetwork>,
    /// The original's scenery groups out of `L4RA.BUN`, whose overrides turn
    /// each record's breakable-prop spawners into placed instances.
    /// Without it every one of them is solid.
    pub scenery: Option<&'a crate::scenery_groups::SceneryGroups>,
    /// The animated parts' static copies out of `L4RA.BUN` (`world_anim`).
    /// Without it they are left out with the rest of what the player view
    /// never draws, the shop doors included.
    pub animation: Option<&'a crate::world_anim::AnimatedCopies>,
    /// The race barriers the region's runs switch on (item 90,
    /// `race_barriers`): their scenery and walls are cooked apart, each face
    /// with its groups' bits, and the collision of any other group is left
    /// out. Without it the collision is taken whatever its group, as it was
    /// before.
    pub barriers: Option<&'a crate::race_barriers::RaceBarriers>,
    /// The region's visible sections (item 90, `drivable_sections`): a
    /// supplement section no drivable section lists is left out, and a
    /// panorama is kept only where the drivable section its record is
    /// driven over lists it. Without them every supplement object a record
    /// owns is kept and no panorama, as before v66.
    pub visible: Option<&'a crate::drivable_sections::DrivableSections>,
}

/// How far either side of a terrain face the cook looks for ground, metres.
const TERRAIN_SIDE_PROBE: f32 = 0.6;

/// The second look, twice as far out, for ground the first one was under.
/// See [`face_sides`].
const TERRAIN_FAR_PROBE: f32 = 1.2;

/// How far above a face the second look may find ground. A median stands up
/// to about a metre above the kerb that fronts it; a deck a car could drive
/// under is several metres up and stays out of reach.
const TERRAIN_FAR_REACH: f32 = 1.5;

/// Ground either side closer than this is one surface and the face between
/// them a seam. The wheels climb 0.33 m on their own, so a lip under this is
/// theirs to ride rather than the chassis's to hit.
const TERRAIN_SEAM_TOLERANCE: f32 = 0.33;

/// How close a free-roam centreline has to pass for a face to be on the route.
const TERRAIN_ROUTE_REACH: f32 = 0.9;

/// How far a deck has to stand over the ground beneath it for a car to go
/// under: the Hummer is under 2 m tall. Ours.
const TERRAIN_PASSAGE_CLEARANCE: f32 = 2.5;

/// A face's normal's upward share under which it counts as upright, within
/// about 17 degrees of vertical: a pillar's side, not an embankment's.
const TERRAIN_UPRIGHT_UP: f32 = 0.3;

/// What `close_terrain_steps` found, for the cook's report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerrainClosure {
    /// Ground at one height on both sides: a cap between chunks. Left open.
    pub seams: usize,
    /// Ground at one height on both sides, and the face stands clear of it or
    /// fronts a rise behind it: a median's kerb, a pillar, a wall. Closed
    /// whatever the route does, because a cap across a road is flush with it.
    pub standing: usize,
    /// A step or an edge that a free-roam route crosses. Left open, as the
    /// PC collision model left it, if a car could cross it: an edge, a ramp,
    /// or a step with the low ground running on beneath the high side.
    pub on_route: usize,
    /// A step a free-roam route crosses that no car could: closed, and counted
    /// in `closed` too. See [`step_is_passable`].
    pub solid_on_route: usize,
    /// No ground either side within reach. Left open.
    pub unsupported: usize,
    /// Kerbs, medians, retaining walls and the rim of the map: closed.
    pub closed: usize,
}

/// What lies either side of a wall-shaped face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceSides {
    Seam,
    Standing,
    Step,
    Edge,
    Unsupported,
}

/// Up-facing drive surfaces, binned by the physics grid's own cell.
pub struct GroundGrid<'a> {
    ground: &'a [[[f32; 3]; 3]],
    cells: std::collections::HashMap<(i32, i32), Vec<usize>>,
}

impl<'a> GroundGrid<'a> {
    pub fn new(ground: &'a [[[f32; 3]; 3]]) -> Self {
        let mut cells = std::collections::HashMap::<(i32, i32), Vec<usize>>::new();
        for (index, p) in ground.iter().enumerate() {
            let low = region_geometry_cell(
                p.iter().map(|q| q[0]).fold(f32::INFINITY, f32::min),
                p.iter().map(|q| q[1]).fold(f32::INFINITY, f32::min),
            );
            let high = region_geometry_cell(
                p.iter().map(|q| q[0]).fold(f32::NEG_INFINITY, f32::max),
                p.iter().map(|q| q[1]).fold(f32::NEG_INFINITY, f32::max),
            );
            if (high.0 - low.0 + 1).saturating_mul(high.1 - low.1 + 1) > 400 {
                continue;
            }
            for cy in low.1..=high.1 {
                for cx in low.0..=high.0 {
                    cells.entry((cx, cy)).or_default().push(index);
                }
            }
        }
        Self { ground, cells }
    }

    /// The highest ground at `point` between `low` and `high`.
    pub fn highest(&self, point: [f32; 2], low: f32, high: f32) -> Option<f32> {
        self.cells
            .get(&region_geometry_cell(point[0], point[1]))?
            .iter()
            .filter_map(|&index| surface_height::triangle_height_at_xy(&self.ground[index], point))
            .filter(|height| *height >= low && *height <= high)
            .fold(None, |best: Option<f32>, height| {
                Some(best.map_or(height, |b| b.max(height)))
            })
    }

    /// Every ground height at `point`, in no particular order.
    pub fn heights(&self, point: [f32; 2]) -> Vec<f32> {
        self.cells
            .get(&region_geometry_cell(point[0], point[1]))
            .map(|held| {
                held.iter()
                    .filter_map(|&index| {
                        surface_height::triangle_height_at_xy(&self.ground[index], point)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn region_geometry_cell(x: f32, y: f32) -> (i32, i32) {
    crate::region_geometry::fine_cell([x, y])
}

/// The longest edge of a face in plan, which is the line the chassis test
/// treats the face as.
fn wall_line(p: &[[f32; 3]; 3]) -> ([f32; 2], [f32; 2]) {
    [(0usize, 1usize), (1, 2), (2, 0)]
        .iter()
        .map(|&(i, j)| ([p[i][0], p[i][1]], [p[j][0], p[j][1]]))
        .max_by(|x, y| {
            let a = (x.1[0] - x.0[0]).hypot(x.1[1] - x.0[1]);
            let b = (y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1]);
            a.total_cmp(&b)
        })
        .unwrap_or(([p[0][0], p[0][1]], [p[1][0], p[1][1]]))
}

/// How high a near-vertical face reaches straight up through the middle of
/// its line: the top of the face where the side probes stand, rather than its
/// highest corner, which on a long sliver down a slope is metres away.
fn top_at_middle(p: &[[f32; 3]; 3], a: [f32; 2], b: [f32; 2]) -> Option<f32> {
    let line = [b[0] - a[0], b[1] - a[1]];
    let length_squared = line[0] * line[0] + line[1] * line[1];
    if length_squared <= 1.0e-8 {
        return None;
    }
    let station =
        |q: [f32; 3]| ((q[0] - a[0]) * line[0] + (q[1] - a[1]) * line[1]) / length_squared;
    [(0usize, 1usize), (1, 2), (2, 0)]
        .iter()
        .filter_map(|&(i, j)| {
            let (ti, tj) = (station(p[i]) - 0.5, station(p[j]) - 0.5);
            if ti * tj > 0.0 || (ti - tj).abs() <= 1.0e-6 {
                return None;
            }
            Some(p[i][2] + (p[j][2] - p[i][2]) * (ti / (ti - tj)))
        })
        .fold(None, |top: Option<f32>, z| {
            Some(top.map_or(z, |t| t.max(z)))
        })
}

/// What lies either side of a wall-shaped face, looking
/// [`TERRAIN_SIDE_PROBE`] out from the middle of its line, and
/// [`TERRAIN_FAR_PROBE`] out when the first look finds one level.
///
/// One level at arm's length both sides is what a cap between two chunks of
/// the same ground looks like, and it is also what the edge of a median
/// looks like. Run 0035 drove along the inside of
/// `TRN_UC_MeridianA` for 150 m at road height: the road mesh runs on
/// underneath the median, the concrete band along its edge
/// (`ARC_MERIDIANA_RR`) is not a drive surface, and the grass on top starts
/// about a metre in. So the first look past the 0.25 m kerb found the road
/// again, called the kerb a seam and left it open, and the wheels rolled in
/// under the median. The original has a wall line along that kerb (`0x1214`
/// in `0x34134`, see `origwalls`).
///
/// The second look carries the line through the two near samples out to the
/// far ones, so a road on a slope still reads as a seam; ground well above
/// that line is a rise the face is the foot of.
///
/// And a cap between two chunks is flush with the ground it joins. A face
/// that stands more than a wheel's climb above the ground on both sides is a
/// wall on its own account, whatever is behind it: the rim of a round island
/// too small for the second look to land on its top, a pillar in the road.
pub fn face_sides(p: &[[f32; 3]; 3], ground: &GroundGrid<'_>) -> FaceSides {
    let (a, b) = wall_line(p);
    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
    if length < 1.0e-4 {
        return FaceSides::Unsupported;
    }
    let low = p.iter().map(|q| q[2]).fold(f32::INFINITY, f32::min);
    let high = p.iter().map(|q| q[2]).fold(f32::NEG_INFINITY, f32::max);
    let middle = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let across = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
    let probe = |distance: f32, reach: f32| {
        ground.highest(
            [
                middle[0] + across[0] * distance,
                middle[1] + across[1] * distance,
            ],
            low - 1.0,
            high + reach,
        )
    };
    match (
        probe(TERRAIN_SIDE_PROBE, 0.3),
        probe(-TERRAIN_SIDE_PROBE, 0.3),
    ) {
        (Some(left), Some(right)) if (left - right).abs() <= TERRAIN_SEAM_TOLERANCE => {
            let standing = top_at_middle(p, a, b)
                .is_some_and(|top| top > left.max(right) + TERRAIN_SEAM_TOLERANCE);
            let slope = (left - right) / (2.0 * TERRAIN_SIDE_PROBE);
            let rise_behind = [(1.0f32, left), (-1.0, right)]
                .into_iter()
                .any(|(sign, near)| {
                    let expected = near + slope * sign * (TERRAIN_FAR_PROBE - TERRAIN_SIDE_PROBE);
                    probe(sign * TERRAIN_FAR_PROBE, TERRAIN_FAR_REACH)
                        .is_some_and(|far| far - expected > TERRAIN_SEAM_TOLERANCE)
                });
            if standing || rise_behind {
                FaceSides::Standing
            } else {
                FaceSides::Seam
            }
        }
        (Some(_), Some(_)) => FaceSides::Step,
        (Some(_), None) | (None, Some(_)) => FaceSides::Edge,
        (None, None) => FaceSides::Unsupported,
    }
}

/// Whether a free-roam centreline crosses a face's line or passes within
/// [`TERRAIN_ROUTE_REACH`] of its middle.
pub fn face_on_route(p: &[[f32; 3]; 3], routes: &route_network::RouteNetwork) -> bool {
    let (a, b) = wall_line(p);
    let middle = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let reach = TERRAIN_ROUTE_REACH + (b[0] - a[0]).hypot(b[1] - a[1]);
    let cross = |o: [f32; 2], p: [f32; 2], q: [f32; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    routes.routes.iter().any(|route| {
        route.bounds_min[0] - reach <= middle[0]
            && middle[0] <= route.bounds_max[0] + reach
            && route.bounds_min[1] - reach <= middle[1]
            && middle[1] <= route.bounds_max[1] + reach
            && route.points.windows(2).any(|pair| {
                let (c, d) = (pair[0].position, pair[1].position);
                let crosses = (cross(c, d, a) > 0.0) != (cross(c, d, b) > 0.0)
                    && (cross(a, b, c) > 0.0) != (cross(a, b, d) > 0.0);
                let e = [d[0] - c[0], d[1] - c[1]];
                let l = e[0] * e[0] + e[1] * e[1];
                let t = if l > 0.0 {
                    (((middle[0] - c[0]) * e[0] + (middle[1] - c[1]) * e[1]) / l).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let near = (middle[0] - c[0] - e[0] * t).hypot(middle[1] - c[1] - e[1] * t)
                    <= TERRAIN_ROUTE_REACH;
                crosses || near
            })
    })
}

/// Whether a car could cross a step a free-roam route crosses: a ramp, whose
/// two sides climb alike and meet at the face, or a cap in front of a
/// passage, where the low side's ground runs on beneath the high side's.
///
/// A step that is neither is as solid on a route as off one. The wheels take
/// nothing more than [`TERRAIN_SEAM_TOLERANCE`] above them, so an open step
/// does not carry a car up; it lets the car in under its top. Run 0056's Evo
/// ran its right wheels off the road in record 114 into the footprint of a
/// 1.3 m planter a route line clips (`TRN_CN_TerrainA_NRND`, (-660.1, 259.5)),
/// found no floor within their reach, dropped that side and rolled over.
/// `routeopen` lists 88 route-kept steps over 1.2 m on the map and 18 between
/// 0.33 and 1.2: planters, pillars, a shop's patio.
pub fn step_is_passable(p: &[[f32; 3]; 3], ground: &GroundGrid<'_>) -> bool {
    let (a, b) = wall_line(p);
    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
    if length < 1.0e-4 {
        return true;
    }
    let low = p.iter().map(|q| q[2]).fold(f32::INFINITY, f32::min);
    let high = p.iter().map(|q| q[2]).fold(f32::NEG_INFINITY, f32::max);
    let middle = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let across = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
    let at = |distance: f32| {
        [
            middle[0] + across[0] * distance,
            middle[1] + across[1] * distance,
        ]
    };
    let probe = |distance: f32| ground.highest(at(distance), low - 1.0, high + 0.3);
    let (Some(left), Some(right)) = (probe(TERRAIN_SIDE_PROBE), probe(-TERRAIN_SIDE_PROBE)) else {
        return true;
    };
    // An upright face standing out of the ground on both sides is a wall, as
    // `face_sides` finds on level ground: a pillar on a ramp.
    let normal = triangle_normal(p);
    let normal_length = dot(normal, normal).sqrt();
    let upright = normal_length > 1.0e-6 && (normal[2] / normal_length).abs() < TERRAIN_UPRIGHT_UP;
    if upright
        && top_at_middle(p, a, b).is_some_and(|top| top > left.max(right) + TERRAIN_SEAM_TOLERANCE)
    {
        return false;
    }
    // A ramp: each side's rise away from the face the same, and the two met
    // at it once each is carried back to it.
    if let (Some(left_far), Some(right_far)) = (probe(TERRAIN_FAR_PROBE), probe(-TERRAIN_FAR_PROBE))
    {
        let left_rise = left_far - left;
        let right_rise = right - right_far;
        let at_face = (left - left_rise) - (right + right_rise);
        if (left_rise - right_rise).abs() <= TERRAIN_SEAM_TOLERANCE
            && at_face.abs() <= TERRAIN_SEAM_TOLERANCE
        {
            return true;
        }
    }
    // A passage: the high side a deck a car goes under, and the low side's
    // level found again beneath it. Ground under a planter's top is not one.
    let (low_level, top, high_side) = if left < right {
        (left, right, -TERRAIN_SIDE_PROBE)
    } else {
        (right, left, TERRAIN_SIDE_PROBE)
    };
    top - low_level >= TERRAIN_PASSAGE_CLEARANCE
        && ground
            .heights(at(high_side))
            .into_iter()
            .any(|height| (height - low_level).abs() <= TERRAIN_SEAM_TOLERANCE)
}

/// Shuts the terrain faces the cook opened provisionally, except where they
/// are what the opening was for.
///
/// The cook used to take chassis collision off **every** near-vertical
/// terrain face not named as a wall, on the grounds that terrain chunks carry
/// temporary caps at streaming boundaries and some of those cross the road.
/// The PC collision model that rule came from opened a face only where a
/// `RoutesFreeRoam` centreline crossed it; the Vita cook opened all of them,
/// and over the cooked map that is 5,996 steps with ground at two heights
/// either side, median p50 0.99 m and up to 10.1 m, and 2,251 faces with
/// ground on one side only. Run 0035 drove into a median's 1.1 m kerb at
/// (-1363.4, 532.8) and a 2.1 m retaining wall at (-1575.3, 301.8) and went
/// through both.
///
/// `ground` is every up-facing drive surface near the record, its neighbours'
/// included, because a cap at a record boundary has its other side in the
/// next record and would otherwise read as an edge.
pub fn close_terrain_steps(
    triangles: &mut [SourceTri],
    ground: &[[[f32; 3]; 3]],
    routes: Option<&route_network::RouteNetwork>,
) -> TerrainClosure {
    let mut summary = TerrainClosure::default();
    let Some(routes) = routes else {
        return summary;
    };
    let grid = GroundGrid::new(ground);
    for triangle in triangles.iter_mut().filter(|t| t.route_partition) {
        match face_sides(&triangle.p, &grid) {
            FaceSides::Seam => summary.seams += 1,
            FaceSides::Unsupported => summary.unsupported += 1,
            FaceSides::Standing => {
                triangle.body_collision = true;
                triangle.route_partition = false;
                summary.standing += 1;
            }
            sides @ (FaceSides::Step | FaceSides::Edge) => {
                let on_route = face_on_route(&triangle.p, routes);
                let solid =
                    on_route && sides == FaceSides::Step && !step_is_passable(&triangle.p, &grid);
                if on_route && !solid {
                    summary.on_route += 1;
                } else {
                    summary.solid_on_route += usize::from(solid);
                    triangle.body_collision = true;
                    triangle.route_partition = false;
                    summary.closed += 1;
                }
            }
        }
    }
    summary
}

/// The up-facing drive surfaces among `triangles`, as the ground
/// `close_terrain_steps` measures against.
pub fn ground_of(triangles: &[SourceTri]) -> Vec<[[f32; 3]; 3]> {
    triangles
        .iter()
        .filter(|t| t.drive_surface)
        .filter(|t| {
            let n = triangle_normal(&t.p);
            let length = dot(n, n).sqrt();
            length > 1.0e-6 && n[2] / length >= surface_height::DRIVE_SURFACE_MIN_UP
        })
        .map(|t| t.p)
        .collect()
}

/// A parsed neighbourhood: the target and its overlapping records, the
/// supplements that reach into the footprint, and the parsed scene of all
/// of them. The prepare and the per-record cook both start from this.
#[allow(dead_code)] // host-side reference for the per-record cook tests
pub struct Neighbourhood {
    pub region: world_region::WorldRegion,
    /// Sections `[0, primary_section_count)` of `region` come from the
    /// resident records, in `resident_records` order; the rest are
    /// supplements.
    pub primary_section_count: usize,
    pub resident_records: Vec<usize>,
    pub resident_bytes: Vec<Vec<u8>>,
    pub supplements: Vec<vita_supplements::LoadedSupplement>,
    /// The target rectangle grown by the margin: the footprint a supplement
    /// object must touch to be admitted.
    pub wanted_bounds: ([f32; 2], [f32; 2]),
}

/// Reads and parses the neighbourhood of `target_record`.
#[allow(dead_code)] // host-side reference for the per-record cook tests
pub fn build_neighbourhood(
    inputs: &PrepareInputs<'_>,
    target_record: usize,
    residency_margin: f32,
) -> Result<Neighbourhood, String> {
    let mut progress = Progress {
        sink: &mut |_| {},
        started: Instant::now(),
    };
    build_neighbourhood_with_progress(inputs, target_record, residency_margin, &mut progress)
}

#[allow(dead_code)] // host-side reference for the per-record cook tests
fn build_neighbourhood_with_progress(
    inputs: &PrepareInputs<'_>,
    target_record: usize,
    residency_margin: f32,
    progress: &mut Progress<'_>,
) -> Result<Neighbourhood, String> {
    let directory = inputs.directory;
    let target_name = directory
        .record(target_record)
        .ok_or_else(|| format!("target record {} missing", target_record))?
        .name
        .clone();
    let resident_indices = inputs
        .residency_index
        .overlap_record_indices_with_margin(target_record, residency_margin)?;

    let mut resident_bytes = Vec::<Vec<u8>>::with_capacity(resident_indices.len());
    progress.stage("record_io_begin");

    for &record_index in &resident_indices {
        let record = directory
            .record(record_index)
            .ok_or_else(|| format!("record {} missing", record_index))?;

        resident_bytes.push(vita_stream::read_stream_record(inputs.stream_path, record)?);
    }
    progress.stage("record_io");

    let mut region_inputs = Vec::<(&[u8], usize)>::new();
    for bytes in &resident_bytes {
        let scenery_count =
            world::scenery_container_count(bytes).map_err(|error| error.to_string())?;
        for scenery_index in 0..scenery_count {
            region_inputs.push((&bytes[..], scenery_index));
        }
    }
    let primary_section_count = region_inputs.len();
    let target_bounds = inputs
        .residency_index
        .section(target_record)
        .ok_or_else(|| format!("target record {} bounds missing", target_record))?
        .bounds();
    let wanted_bounds = (
        [
            target_bounds.0[0] - residency_margin,
            target_bounds.0[1] - residency_margin,
        ],
        [
            target_bounds.1[0] + residency_margin,
            target_bounds.1[1] + residency_margin,
        ],
    );
    progress.stage("supplement_io_begin");
    let loaded_supplements = inputs.supplemental_index.load_for_bounds(
        directory,
        inputs.stream_path,
        target_bounds,
        residency_margin,
    )?;
    progress.stage("supplement_io");
    for supplement in &loaded_supplements {
        for &scenery_index in &supplement.scenery_indices {
            region_inputs.push((&supplement.bytes[..], scenery_index));
        }
    }

    progress.stage("scene_parse_begin");
    let region = world_region::build_world_region_with_global_textures(
        &region_inputs,
        inputs.y0_bytes,
        inputs.auxiliary_tpk_bytes,
        inputs.global_tpk_bytes,
    )
    .map_err(|e| e.to_string())?;
    progress.stage("scene_parse");

    let expected_sections = resident_indices
        .iter()
        .map(|&record_index| {
            directory
                .record(record_index)
                .map(|record| record.section_number as i32)
                .ok_or_else(|| format!("resident record {} missing", record_index))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let region_ok = expected_sections.iter().all(|expected| {
        region
            .sections
            .iter()
            .any(|section| section.section_number == *expected)
    }) && region.sections.len() >= resident_indices.len()
        && !region.sections.is_empty()
        && region.total_triangles() > 0
        && !region.textures.is_empty();

    if !region_ok {
        return Err(format!(
            "{} region regression\nSec:{} Mesh:{} Obj:{} Tex:{}\nV:{} I:{} Tri:{} Mat:{} RGBA:{}",
            target_name,
            region.sections.len(),
            region.total_meshes(),
            region.total_objects(),
            region.textures.len(),
            region.total_vertices(),
            region.total_indices(),
            region.total_triangles(),
            region.total_material_ranges(),
            region.total_rgba_bytes(),
        ));
    }
    drop(region_inputs);

    Ok(Neighbourhood {
        region,
        primary_section_count,
        resident_records: resident_indices,
        resident_bytes,
        supplements: loaded_supplements,
        wanted_bounds,
    })
}

// What the `PAN_*` family turned out to be, kept here because three builds
// were spent on the opposite assumption.
//
// It is not a skybox. Measured against the install: the 31 panorama objects
// are placed at ordinary world coordinates spanning x -3670..2787,
// y -1643..3328, inside the drivable map's own footprint rather than ringing
// it, and they are named for districts - `PAN_Ocean`, `PAN_ShoreSide`,
// `PAN_Entertainment`, `PAN_Parkdrive`, `PAN_HillRidge`. They are the
// distant stand-in for a district seen from elsewhere, which is what
// `world_semantics::is_distant_lod_aggregate` was already written to reject.
//
// Drawing them as a backdrop layer - always resident, never culled, depth
// function ALWAYS, painted before the world - put the stand-in for the
// district you are standing in directly under your wheels, showing wherever
// no near geometry covered it. That is the horizon meeting the ground in run
// 0027.
//
// It also cost the frame. A `PAN_HillRidge` mesh is 2,792 triangles spread
// over kilometres, so in a 32x32x24 retained chunk almost every triangle
// lands in a bucket of its own: 17,636 panorama triangles became roughly
// 8,600 batches, all of them cull-exempt and drawn every frame. Run 0027
// reported 15,506 batches against run 0026's 3,417, and 12.4 fps against
// 58.6. Around 8,600 of that difference is this.
//
// The sky itself is `SKYDOME`, whose texture table is the undecoded
// `0x33310003` in `TRACKS/LOC4DYNTEX.BIN`. The panorama was never it.

#[cfg(test)]
mod tests {
    use super::*;

    /// The global packs out of a GLOBALB the run keeps are the ones read
    /// from the file, and take no room of their own.
    #[test]
    fn a_kept_files_packs_are_parts_of_it() {
        let root = "../nfsu2";
        let Ok(globalb) = fs::read(format!("{root}/{}", GLOBAL_TEXTURE_PACK_NAMES[0])) else {
            return;
        };
        let globalb = Arc::new(globalb);
        let (read, read_notes) = load_global_texture_packs(root);
        let held = [(GLOBAL_TEXTURE_PACK_NAMES[0], Some(Held::Kept(&globalb)))];
        let (packs, notes) = global_texture_packs(root, &held);
        assert_eq!(notes, read_notes);
        assert_eq!(packs.len(), read.len());
        for (pack, read) in packs.iter().zip(&read) {
            assert!(pack[..] == read[..]);
        }
        let within = globalb.as_ptr_range();
        let parts = packs
            .iter()
            .filter(|pack| within.contains(&pack.as_ptr()))
            .count();
        assert_eq!(parts, tpk_containers(&globalb).count());
        assert!(parts >= 2);
    }

    /// Item 57: the light buffer keeps the mesh colour's alpha, the road's
    /// `v0.a`, where it was opened to 255.
    #[test]
    fn a_vertex_keeps_its_alpha() {
        assert_eq!(rgba8_from_argb(0x8211_2233), rgba8(0x11, 0x22, 0x33, 0x82));
        assert_eq!(rgba8_from_rgb(0x8211_2233), rgba8(0x11, 0x22, 0x33, 0xFF));
    }

    /// Items 57 and 92: the pool's program takes every textured solid in the
    /// beam, a standing prop and a cutout included, and no added glow, no
    /// backdrop and no animated part.
    #[test]
    fn the_pool_takes_every_solid_but_the_glows() {
        let batch = |alpha: world_semantics::WorldAlphaMode| RetainedBatch {
            texture: Some(0),
            alpha_mode: alpha as u8,
            backdrop: false,
            tint: 0,
            debug_class: 0,
            prop: None,
            anim_part: None,
            barrier: 0,
            lod: 0,
            section: 0,
            precull: NO_BATCH_PRECULL,
            cube_hidden: false,
            baked_light: 0,
            vertex_offset: 0,
            vertex_count: 3,
            triangle_count: 1,
            center: [0.0; 3],
            radius: 1.0,
        };
        use world_semantics::WorldAlphaMode::{Blend, Cutout, OpaqueOrCutout};
        assert_eq!(batch_pool_pass(&batch(OpaqueOrCutout)), Some(false));
        assert_eq!(batch_pool_pass(&batch(Cutout)), Some(true));
        assert_eq!(batch_pool_pass(&batch(Blend)), None);
        let prop = RetainedBatch {
            prop: Some(3),
            ..batch(OpaqueOrCutout)
        };
        assert_eq!(batch_pool_pass(&prop), Some(false));
        assert!(!batch_takes_light_pass(&prop));
        for other in [
            RetainedBatch {
                backdrop: true,
                ..batch(OpaqueOrCutout)
            },
            RetainedBatch {
                anim_part: Some(0),
                ..batch(OpaqueOrCutout)
            },
            RetainedBatch {
                texture: None,
                ..batch(OpaqueOrCutout)
            },
        ] {
            assert_eq!(batch_pool_pass(&other), None);
        }
    }

    const L4RA: &str = "../nfsu2/TRACKS/L4RA.BUN";
    const STREAM: &str = "../nfsu2/TRACKS/STREAML4RA.BUN";

    /// The vertex layouts the GPU reads, and the cooked file stores: a
    /// changed field silently breaks both.
    #[test]
    fn the_vertex_layouts_are_what_the_gpu_expects() {
        assert_eq!(mem::size_of::<TextureVertex>(), 20);
        assert_eq!(mem::size_of::<ColorVertex>(), 16);
    }

    /// Item 14: the solids the original leaves out of the car's reflection
    /// cube (`0x5D6AD0`, `0x488EC0`: the header's byte `+0xE` bit `0x40`)
    /// are Region A's roadside props (and the ocean's panorama, the `TRN_*`
    /// and `XO_AIRPORT` sets), batched apart from the faces the cube draws.
    #[test]
    fn the_cube_leaves_out_the_roadside_props() {
        let (Ok(bundle), Ok(stream)) = (std::fs::read(L4RA), std::fs::read(STREAM)) else {
            return;
        };
        let directory = crate::track_streamer::parse_track_streamer(&bundle).unwrap();
        let (mut solids, mut hidden) = (0usize, 0usize);
        let mut names = std::collections::BTreeSet::new();
        for record in directory.payload_records() {
            let Ok(bytes) = record.stream_slice(&stream) else {
                continue;
            };
            for solid in crate::world::inspect_solids(bytes).unwrap_or_default() {
                solids += 1;
                if solid.cube_hidden {
                    hidden += 1;
                    names.insert(solid.name.split('_').take(2).collect::<Vec<_>>().join("_"));
                }
            }
        }
        // 10,704 with geometry; `inspect_solids` passes over the 31 without.
        assert_eq!((hidden, solids), (1_720, 10_704));
        for name in [
            "XS_MEDIANPOLE",
            "XS_SPEED35",
            "XS_CHEVRONA",
            "XS_ORANGEBUMPER",
            "PAN_OCEAN",
        ] {
            assert!(names.contains(name), "{name} {names:?}");
        }
        // Two faces of one cell and texture, one of them hidden, are two
        // batches.
        let face = |hidden| SourceTri {
            cube_hidden: hidden,
            ..spread_tri(0.0, Some(0), false)
        };
        let shown = |triangles: &[SourceTri]| {
            prepare_retained_world(triangles)
                .unwrap()
                .batches
                .iter()
                .map(|batch| batch.cube_hidden)
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&[face(false), face(false)]), [false]);
        assert_eq!(shown(&[face(false), face(true)]), [false, true]);
    }

    /// A terrain face along the y axis at x = 0, from `bottom` to `top`,
    /// opened provisionally as the extraction opens every terrain face.
    fn terrain_face(bottom: f32, top: f32) -> SourceTri {
        SourceTri {
            p: [[0.0, -2.0, bottom], [0.0, 2.0, bottom], [0.0, 0.0, top]],
            drive_surface: true,
            route_partition: true,
            ..spread_tri(0.0, None, false)
        }
    }

    /// Flat ground over x in `x0..x1`, y in -5..5, at `height`.
    fn slab(x0: f32, x1: f32, height: f32) -> [[[f32; 3]; 3]; 2] {
        [
            [[x0, -5.0, height], [x1, -5.0, height], [x0, 5.0, height]],
            [[x1, -5.0, height], [x1, 5.0, height], [x0, 5.0, height]],
        ]
    }

    fn route_across_x() -> route_network::RouteNetwork {
        route_network::RouteNetwork {
            routes: vec![route_network::RouteRecord {
                district: 0,
                route_id: 1,
                name: "across".to_string(),
                bounds_min: [-20.0, -1.0],
                bounds_max: [20.0, 1.0],
                points: vec![
                    route_network::RoutePoint {
                        position: [-20.0, 0.0],
                    },
                    route_network::RoutePoint {
                        position: [20.0, 0.0],
                    },
                ],
            }],
        }
    }

    fn route_far_away() -> route_network::RouteNetwork {
        let mut routes = route_across_x();
        for point in &mut routes.routes[0].points {
            point.position[1] += 300.0;
        }
        routes.routes[0].bounds_min[1] += 300.0;
        routes.routes[0].bounds_max[1] += 300.0;
        routes
    }

    /// The four things either side of a face can be, and what each does to it.
    #[test]
    fn a_terrain_face_is_closed_by_what_lies_either_side() {
        let far = route_far_away();
        let classify = |ground: Vec<[[f32; 3]; 3]>, face: SourceTri| {
            let mut faces = [face];
            let summary = close_terrain_steps(&mut faces, &ground, Some(&far));
            (summary, faces[0].body_collision)
        };
        let mut level = slab(-5.0, 0.0, 0.0).to_vec();
        level.extend(slab(0.0, 5.0, 0.1));
        let (summary, solid) = classify(level, terrain_face(-0.6, 0.1));
        assert_eq!(summary.seams, 1, "ground at one height is a seam");
        assert!(!solid, "a seam stays open");

        // Run 0035's median: road below, grass 0.85 m up, a 1.1 m kerb.
        let mut median = slab(-5.0, 0.0, 0.0).to_vec();
        median.extend(slab(0.0, 5.0, 0.85));
        let (summary, solid) = classify(median, terrain_face(-0.25, 0.85));
        assert_eq!(summary.closed, 1, "{summary:?}");
        assert!(solid, "a median's kerb is a wall");

        // A road that ends at a 2.1 m face with nothing behind it.
        let (summary, solid) = classify(slab(-5.0, 0.0, 6.94).to_vec(), terrain_face(6.94, 9.06));
        assert_eq!(summary.closed, 1, "{summary:?}");
        assert!(solid, "the rim of the map is a wall");

        let (summary, solid) = classify(Vec::new(), terrain_face(0.0, 2.0));
        assert_eq!(summary.unsupported, 1);
        assert!(!solid, "a face with no ground near it is left as it was");
    }

    /// Run 0035's median as it is built: the road runs on underneath it, and
    /// the grass starts a metre in, past the first look. The 0.25 m kerb at
    /// its foot read as a seam and the car rolled in under the median.
    #[test]
    fn a_median_over_the_road_it_hides_is_a_step() {
        let mut ground = slab(-5.0, 5.0, 0.0).to_vec();
        ground.extend(slab(1.0, 5.0, 0.76));
        let mut faces = [terrain_face(0.0, 0.25)];
        let summary = close_terrain_steps(&mut faces, &ground, Some(&route_across_x()));
        assert_eq!(summary.standing, 1, "{summary:?}");
        assert!(
            faces[0].body_collision,
            "the kerb in front of a median is a wall, on a route or not"
        );
    }

    /// The rim of a small round island stands 0.48 m out of the road on both
    /// sides, with its top too far in for the second look: a wall anyway.
    #[test]
    fn a_face_standing_out_of_level_ground_is_a_step() {
        let ground = slab(-5.0, 5.0, 0.0).to_vec();
        let mut faces = [terrain_face(-0.05, 0.96)];
        let summary = close_terrain_steps(&mut faces, &ground, Some(&route_across_x()));
        assert_eq!(summary.standing, 1, "{summary:?}");
        assert!(faces[0].body_collision);
    }

    /// And a cap flush with the road it joins is a seam however long it runs
    /// down a hill: measured at its middle, not at its highest corner.
    #[test]
    fn a_long_cap_down_a_hill_is_measured_at_its_middle() {
        let ground = vec![
            [[-5.0, -20.0, -2.0], [5.0, -20.0, -2.0], [-5.0, 20.0, 2.0]],
            [[5.0, -20.0, -2.0], [5.0, 20.0, 2.0], [-5.0, 20.0, 2.0]],
        ];
        let cap = SourceTri {
            p: [[0.0, -20.0, -2.3], [0.0, 20.0, 2.0], [0.0, -20.0, -2.0]],
            drive_surface: true,
            route_partition: true,
            ..spread_tri(0.0, None, false)
        };
        let mut faces = [cap];
        let summary = close_terrain_steps(&mut faces, &ground, Some(&route_far_away()));
        assert_eq!(summary.seams, 1, "{summary:?}");
        assert!(!faces[0].body_collision);
    }

    /// The second look follows the ground's own slope, so a cap across a road
    /// climbing at 20% is still a seam and stays open.
    #[test]
    fn a_cap_across_a_climbing_road_is_still_a_seam() {
        let ground = vec![
            [[-5.0, -5.0, -1.0], [5.0, -5.0, 1.0], [-5.0, 5.0, -1.0]],
            [[5.0, -5.0, 1.0], [5.0, 5.0, 1.0], [-5.0, 5.0, -1.0]],
        ];
        let mut faces = [terrain_face(-0.6, 0.05)];
        let summary = close_terrain_steps(&mut faces, &ground, Some(&route_far_away()));
        assert_eq!(summary.seams, 1, "{summary:?}");
        assert!(!faces[0].body_collision);
    }

    /// A step a free-roam route crosses is closed when no car could cross it,
    /// as off a route. Until 2026-09-28 every one stayed open, and run 0056's
    /// Evo dropped its right wheels into a 1.3 m planter a route line clips in
    /// record 114 and rolled over.
    #[test]
    fn a_solid_step_a_route_crosses_is_closed() {
        let close = |ground: Vec<[[f32; 3]; 3]>, face: SourceTri| {
            let mut faces = [face];
            let summary = close_terrain_steps(&mut faces, &ground, Some(&route_across_x()));
            (summary, faces[0].body_collision)
        };
        let mut step = slab(-5.0, 0.0, 0.0).to_vec();
        step.extend(slab(0.0, 5.0, 0.6));
        let (summary, solid) = close(step, terrain_face(-0.2, 0.6));
        assert_eq!(
            (summary.closed, summary.solid_on_route),
            (1, 1),
            "{summary:?}"
        );
        assert!(solid);

        // Record 114's planter, (-660.1, 259.5): the road at 3.29, the top at
        // 4.59, its side 3.20 to 4.51.
        let mut planter = slab(-5.0, 0.0, 3.29).to_vec();
        planter.extend(slab(0.0, 5.0, 4.59));
        let (summary, solid) = close(planter, terrain_face(3.20, 4.51));
        assert_eq!(summary.solid_on_route, 1, "{summary:?}");
        assert!(solid);

        // A planter on ground that runs on beneath it is no passage.
        let mut sitting = slab(-5.0, 5.0, 0.0).to_vec();
        sitting.extend(slab(0.0, 5.0, 1.3));
        let (summary, solid) = close(sitting, terrain_face(0.0, 1.3));
        assert_eq!(summary.solid_on_route, 1, "{summary:?}");
        assert!(solid);

        // A pillar's side on a ramp, 3 m over the ground either side.
        let ramp = vec![
            [[-5.0, -5.0, -2.0], [5.0, -5.0, 2.0], [-5.0, 5.0, -2.0]],
            [[5.0, -5.0, 2.0], [5.0, 5.0, 2.0], [-5.0, 5.0, -2.0]],
        ];
        let (summary, solid) = close(ramp, terrain_face(-0.3, 3.0));
        assert_eq!(summary.solid_on_route, 1, "{summary:?}");
        assert!(solid);
    }

    /// What the opening was for stays open on a route: a cap across a ramp
    /// too steep to read as one level, and a cap in front of a deck the road
    /// runs on under.
    #[test]
    fn a_ramp_or_a_passage_a_route_crosses_stays_open() {
        let keep = |ground: Vec<[[f32; 3]; 3]>, face: SourceTri| {
            let mut faces = [face];
            let summary = close_terrain_steps(&mut faces, &ground, Some(&route_across_x()));
            (summary, faces[0].body_collision)
        };
        // 40% across the face: 0.48 m between the two looks.
        let ramp = vec![
            [[-5.0, -5.0, -2.0], [5.0, -5.0, 2.0], [-5.0, 5.0, -2.0]],
            [[5.0, -5.0, 2.0], [5.0, 5.0, 2.0], [-5.0, 5.0, -2.0]],
        ];
        let (summary, solid) = keep(ramp, terrain_face(-0.3, 0.3));
        assert_eq!(summary.on_route, 1, "{summary:?}");
        assert!(!solid);

        let mut passage = slab(-5.0, 5.0, 0.0).to_vec();
        passage.extend(slab(0.0, 5.0, 3.0));
        let (summary, solid) = keep(passage, terrain_face(0.0, 3.0));
        assert_eq!(summary.on_route, 1, "{summary:?}");
        assert!(!solid);
    }

    /// Without the route file nothing is decided and every face stays open,
    /// which is how every build before this one cooked.
    #[test]
    fn without_routes_nothing_is_closed() {
        let mut ground = slab(-5.0, 0.0, 0.0).to_vec();
        ground.extend(slab(0.0, 5.0, 0.85));
        let mut faces = [terrain_face(-0.25, 0.85)];
        let summary = close_terrain_steps(&mut faces, &ground, None);
        assert_eq!(summary, TerrainClosure::default());
        assert!(!faces[0].body_collision);
        assert!(faces[0].route_partition);
    }

    /// A triangle spread far enough to land in its own 32-metre cell, used to
    /// tell spatial bucketing apart from texture bucketing.
    fn spread_tri(x: f32, texture: Option<usize>, backdrop: bool) -> SourceTri {
        SourceTri {
            tint: 0x00FF_FFFF,
            light: 0x00FF_FFFF,
            vertex_light: [0x00FF_FFFF; 3],
            p: [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]],
            uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            texture,
            base_color: [255, 255, 255],
            car_surface: None,
            preserve_alpha: false,
            alpha_mode: world_semantics::WorldAlphaMode::OpaqueOrCutout as u8,
            backdrop,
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
        }
    }

    /// A batch is hidden only from the cells every one of its faces'
    /// instances is (item 155): the AND of their masks, and none when a
    /// face carries no mask or the masks share no cell.
    #[test]
    fn a_batch_is_hidden_only_where_all_its_instances_are() {
        use crate::region_geometry::{precull_key, precull_mask, NO_PRECULL};
        let mut masks = vec![0u8; 3 * PRECULL_MASK_BYTES];
        masks[0] = 0b0000_0111;
        masks[PRECULL_MASK_BYTES] = 0b0000_0110;
        masks[2 * PRECULL_MASK_BYTES + 5] = 0xFF;
        let batched = |keys: [u32; 3]| {
            let triangles = keys
                .iter()
                .map(|&key| SourceTri {
                    precull: key,
                    ..spread_tri(0.0, Some(0), false)
                })
                .collect::<Vec<_>>();
            let (mut prepared, order) = prepare_retained_world_ordered(&triangles).unwrap();
            let mut table = PrecullTable::default();
            precull_batches(&mut prepared, &order, &triangles, &mut table, |key| {
                precull_mask(key, |_| masks.as_slice())
            });
            assert_eq!(prepared.batches.len(), 1);
            let batch = prepared.batches[0];
            (batch.precull != NO_BATCH_PRECULL)
                .then(|| prepared.precull_masks[usize::from(batch.precull)])
        };
        let [a, b, c] = [0, 1, 2].map(|index| precull_key(0, index, &masks));
        let hidden = batched([a, b, b]).expect("cells 1 and 2");
        assert_eq!(hidden[0], 0b0000_0110);
        assert!(hidden[1..].iter().all(|&byte| byte == 0));
        assert_eq!(batched([a, b, c]), None);
        assert_eq!(batched([a, b, NO_PRECULL]), None);
        assert_eq!(precull_key(0, 3, &masks), NO_PRECULL);
        assert_eq!(precull_key(0, -1, &masks), NO_PRECULL);
    }

    /// The car's light finds each buffered triangle's source through this,
    /// so every triangle has to come back where the buffers put it.
    #[test]
    fn the_source_order_names_each_buffered_triangle() {
        let triangles = [0.0, 500.0, 40.0, 1000.0, 520.0]
            .iter()
            .enumerate()
            .map(|(index, &x)| spread_tri(x, (index % 2 == 1).then_some(0), false))
            .collect::<Vec<_>>();
        let (prepared, order) = prepare_retained_world_ordered(&triangles).expect("prepares");
        assert_eq!(order.colored.len() * 3, prepared.colored_vertices.len());
        assert_eq!(order.textured.len() * 3, prepared.textured_vertices.len());
        for (slot, &source) in order.colored.iter().enumerate() {
            let vertex = prepared.colored_vertices[slot * 3];
            assert_eq!(
                [vertex.x, vertex.y, vertex.z],
                triangles[source as usize].p[0]
            );
        }
        for (slot, &source) in order.textured.iter().enumerate() {
            let vertex = prepared.textured_vertices[slot * 3];
            assert_eq!(
                [vertex.x, vertex.y, vertex.z],
                triangles[source as usize].p[0]
            );
        }
        let mut all = order
            .colored
            .iter()
            .chain(&order.textured)
            .copied()
            .collect::<Vec<_>>();
        all.sort_unstable();
        assert_eq!(all, (0..triangles.len() as u32).collect::<Vec<_>>());
    }

    /// The sky is generated around the origin at horizon radius and then
    /// translated onto the camera every frame, so it has no world position to
    /// bucket by and is never culled. Chunking it anyway is what made run
    /// 0032 draw the dome as 448 batches of one triangle for two textures.
    ///
    /// Backdrop triangles must therefore batch by texture alone, however far
    /// apart they sit, while ordinary world geometry must keep splitting by
    /// cell, because that split is what makes culling worth anything.
    #[test]
    fn the_backdrop_batches_by_texture_and_the_world_still_batches_by_cell() {
        let spread = [0.0, 500.0, 1000.0, 1500.0];

        let sky = spread
            .iter()
            .flat_map(|&x| [spread_tri(x, Some(0), true), spread_tri(x, Some(1), true)])
            .collect::<Vec<_>>();
        let prepared = prepare_retained_world(&sky).expect("sky prepares");
        assert_eq!(
            prepared.batches.len(),
            2,
            "eight backdrop triangles over two textures must be two batches, got {}",
            prepared.batches.len()
        );
        assert_eq!(
            prepared
                .batches
                .iter()
                .map(|b| b.triangle_count)
                .sum::<usize>(),
            8
        );
        assert!(prepared.batches.iter().all(|batch| batch.backdrop));

        let world = spread
            .iter()
            .map(|&x| spread_tri(x, Some(0), false))
            .collect::<Vec<_>>();
        let prepared = prepare_retained_world(&world).expect("world prepares");
        assert_eq!(
            prepared.batches.len(),
            spread.len(),
            "world geometry 500 m apart must stay in its own cells so culling works",
        );
    }

    /// A breakable prop is drawn with its own matrix once it moves, so its
    /// faces may never share a batch with the static world or with another
    /// prop, and one prop is one batch per texture wherever its faces sit.
    #[test]
    fn each_prop_batches_on_its_own() {
        let mut triangles = (0..6)
            .map(|i| spread_tri(i as f32 * 2.0, Some(0), false))
            .collect::<Vec<_>>();
        triangles[1].prop = Some(0);
        triangles[2].prop = Some(1);
        triangles[3].prop = Some(0);
        // Prop 0 again, in another 32 m cell and in another light band.
        let mut far = spread_tri(500.0, Some(0), false);
        far.prop = Some(0);
        far.light = 0x0010_1010;
        triangles.push(far);

        let prepared = prepare_retained_world(&triangles).expect("prepares");
        let mut summary = prepared
            .batches
            .iter()
            .map(|batch| (batch.prop, batch.triangle_count))
            .collect::<Vec<_>>();
        summary.sort();
        assert_eq!(summary, vec![(None, 3), (Some(0), 3), (Some(1), 1)]);

        // And each batch's vertices are exactly its own faces.
        for batch in &prepared.batches {
            let xs = prepared.textured_vertices
                [batch.vertex_offset..batch.vertex_offset + batch.vertex_count]
                .iter()
                .step_by(3)
                .map(|vertex| vertex.x as i32)
                .collect::<Vec<_>>();
            let expected = match batch.prop {
                None => vec![0, 8, 10],
                Some(0) => vec![2, 6, 500],
                Some(_) => vec![4],
            };
            let mut xs = xs;
            xs.sort();
            assert_eq!(xs, expected, "batch {:?}", batch.prop);
        }
    }

    /// A cell's cutouts are one batch a texture whatever their light, since
    /// the world's read their vertices' own (item 62); a car's keep a batch a
    /// band and material, theirs taking the vertices' mean.
    #[test]
    fn a_cells_cutouts_are_one_batch_a_texture_and_a_cars_a_band() {
        let cutouts = |car_surface| {
            let triangles = (0..400)
                .map(|index| {
                    let mut face = spread_tri(index as f32 * 0.05, Some(0), false);
                    face.alpha_mode = world_semantics::WorldAlphaMode::Cutout as u8;
                    face.car_surface = car_surface;
                    face.light = if index % 2 == 0 {
                        0x0008_0808
                    } else {
                        0x00F0_F0F0
                    };
                    face
                })
                .collect::<Vec<_>>();
            let prepared = prepare_retained_world(&triangles).expect("prepares");
            assert_eq!(prepared.textured_vertices.len(), 1200);
            prepared.batches.len()
        };
        assert_eq!(cutouts(None), 1);
        assert_eq!(cutouts(Some(car_materials::SurfaceClass::Paint)), 2);
    }
}
