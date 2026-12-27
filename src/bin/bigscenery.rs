//! Which large scenery does the original draw in Bayview's free roam that
//! the port never does? (Coal Harbour's cargo ships, `XO_CargoshipA_1a_00`,
//! runs 0365 to 0380's list.)
//!
//! For every placed instance of a region whose drawn mesh is at least
//! `--min` metres long (20 by default), and which the original's player view
//! draws in free roam (its flags against the view's cull mask, `0x4888A0`,
//! with the `FREE_ROAM` group on, and its container listed by a drivable
//! section, `0x34153`), this asks two questions.
//!
//! - **Is it in the cook?** Its mesh's triangles, placed as the cook places
//!   them, are looked up in the cooked records' vertices: how many are
//!   there, in which record and in how many batches.
//! - **From where is it drawn?** From every free-roam route point, as an eye:
//!   by the original while the point's drivable section lists the
//!   container, the instance's preculler mask does not hide it and its
//!   projected size (`0x5D64D0`, 256 / tan(35.76 degrees) by its radius over
//!   its distance) reaches 17 (`0x5D6570`), at any distance the 15 km far
//!   plane allows; by the port while one of its batches is within the view
//!   distance (`--far`, 300), its record inside the residency cone turned
//!   towards it and the batch's own mask does not hide it, or, for a far
//!   row, while the section lists it (`panorama_hold`). Neither asks what
//!   stands in the way.
//!
//! It prints the instances the cook lacks, those it has and the port draws
//! from no route point, and with `--all` or `--name` every one with both
//! counts and the nearest and farthest distances. `--at X Y` says for each
//! instance matched by `--name` what each engine does from there.
//!
//! `--sight N` then looks at what the lists hold from up to N of the route
//! points the original draws each from, turned towards it, with everything
//! else the original draws standing in the way: the most of the 960 by 544
//! picture it takes and from where. `--shot X Y Z HEADING OUT.png` (degrees,
//! 0 along +x, 90 along +y) writes one such picture twice, one above the
//! other: the stream's instances by the original's rules, and the cooked
//! batches by the port's. No sky, no fog, no lamps, the baked light doubled.
//!
//! The table of records wanted from their own camera sections too is that of
//! `region_scenes::apply_own`; `--every-own` makes it every record's
//! and `--plain` none's, as the port was before it.
//!
//! Reads an existing cook, or with `memory` for `<cooked-dir>` this tree's
//! own cooked in memory (the fingerprint then anything); writes nothing but
//! the picture asked for.
//!
//! Usage:
//!   bigscenery <L4R?.BUN> <STREAML4R?.BUN> <RoutesFreeRoam.bin>
//!              <cooked-dir> <fingerprint-hex> [--min 20] [--far 300]
//!              [--name NEEDLE] [--all] [--at X Y] [--sight N]
//!              [--shot X Y Z HEADING OUT.png]

#![allow(dead_code)]

#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../collision_source.rs"]
mod collision_source;
#[path = "../cook_driver.rs"]
mod cook_driver;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../drivable_sections.rs"]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../dyno_rollers.rs"]
mod dyno_rollers;
#[path = "../original_barriers.rs"]
mod original_barriers;
#[path = "../preculler.rs"]
mod preculler;
#[path = "../race_barriers.rs"]
mod race_barriers;
#[path = "../record_cook.rs"]
mod record_cook;
#[path = "../region_cook.rs"]
mod region_cook;
#[path = "../region_geometry.rs"]
mod region_geometry;
#[allow(dead_code)]
#[path = "../region_scenes.rs"]
mod region_scenes;
#[path = "../residency_policy.rs"]
mod residency_policy;
#[path = "../route_network.rs"]
mod route_network;
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../scenery_woosh.rs"]
mod scenery_woosh;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../texture_anim.rs"]
mod texture_anim;
#[path = "../track_region.rs"]
mod track_region;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vecmath.rs"]
mod vecmath;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../vita_supplements.rs"]
mod vita_supplements;
#[path = "../world.rs"]
mod world;
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_effects.rs"]
mod world_effects;
#[path = "../world_flares.rs"]
mod world_flares;
#[path = "../world_lights.rs"]
mod world_lights;
#[path = "../world_region.rs"]
mod world_region;
#[path = "../world_scene.rs"]
mod world_scene;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_topology.rs"]
mod world_topology;
#[path = "../world_tpk.rs"]
mod world_tpk;

use drivable_sections::DrivableSections;
use record_cook::Wants;
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;

const USAGE: &str = "Usage: bigscenery <L4R?.BUN> <STREAML4R?.BUN> <RoutesFreeRoam.bin> \
     <cooked-dir> <fingerprint-hex> [--min 20] [--far 300] [--name NEEDLE] [--all] [--at X Y] \
     [--sight N] [--shot X Y Z HEADING OUT.png] [--every-own] [--plain]";

/// Free roam's player view's cull mask (`0x4888A0`): the hidden, the
/// reflections' own and, running forward, the backward races'.
const FREE_ROAM_MASK: u8 = 0x10 | 0x02 | 0x08;
/// `0x5D6570`'s least projected size for a player view, and what it adds
/// to a definition's radius (`0x7A47CC`).
const LEAST_SIZE: f32 = 17.0;
const RADIUS_PAD: f32 = 6.0;
/// The residency's half-angle at rest (`residency_policy`).
const REST_HALF_ANGLE: f32 = 1.047_198;

/// A triangle's key: its three corners' bits, whichever corner is first.
fn key(p: &[[f32; 3]; 3]) -> u64 {
    let mut corners = p.map(|c| c.map(|v| (v + 0.0).to_bits()));
    corners.sort_unstable();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for value in corners.iter().flatten() {
        hash = (hash ^ u64::from(*value)).wrapping_mul(0x0000_0100_0000_01b3);
        hash ^= hash >> 29;
    }
    hash
}

/// One cooked batch.
struct Batch {
    record: usize,
    centre: [f32; 3],
    radius: f32,
    section: u16,
    barrier: u16,
    backdrop: bool,
    lod: u8,
    alpha: u8,
    textured: bool,
    mask: Option<[u8; 128]>,
}

/// One large placed instance.
struct Big {
    record: usize,
    record_name: String,
    container: u16,
    instance: usize,
    name: String,
    flags: u16,
    radius: f32,
    position: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
    length: f32,
    triangles: usize,
    cooked: usize,
    batches: Vec<u32>,
    mask: Option<[u8; 128]>,
    untextured: usize,
}

/// What one engine draws of an instance over the route points.
#[derive(Clone, Copy)]
struct Seen {
    points: usize,
    nearest: f32,
    farthest: f32,
}

impl Seen {
    fn none() -> Self {
        Self {
            points: 0,
            nearest: f32::INFINITY,
            farthest: 0.0,
        }
    }

    fn add(&mut self, distance: f32) {
        self.points += 1;
        self.nearest = self.nearest.min(distance);
        self.farthest = self.farthest.max(distance);
    }

    fn show(&self) -> String {
        if self.points == 0 {
            "no point".to_string()
        } else {
            format!(
                "{} points, {:.0} to {:.0} m",
                self.points, self.nearest, self.farthest
            )
        }
    }
}

fn section_name(section: u16) -> String {
    let letter = char::from(b'A' + (section / 100).clamp(1, 26) as u8 - 1);
    format!("{letter}{}", section % 100)
}

/// The distance in plan from `p` to the instance's box.
fn box_distance(big: &Big, p: [f32; 2]) -> f32 {
    let dx = (big.min[0] - p[0]).max(p[0] - big.max[0]).max(0.0);
    let dy = (big.min[1] - p[1]).max(p[1] - big.max[1]).max(0.0);
    dx.hypot(dy)
}

/// An eye: a point of a route, its drivable section and preculler cell.
struct Eye {
    at: [f32; 2],
    section: Option<u16>,
    cell: Option<u16>,
}

/// What the original does with an instance from an eye: `Ok` drawn, or why
/// not.
fn original_draws(big: &Big, eye: &Eye, visible: &DrivableSections) -> Result<(), String> {
    let Some(section) = eye.section else {
        return Err("outside every drivable section".into());
    };
    if !visible
        .visible_from(section)
        .is_some_and(|seen| seen.contains(&big.container))
    {
        return Err(format!("{} does not list it", section_name(section)));
    }
    if let (Some(mask), Some(cell)) = (&big.mask, eye.cell) {
        if preculler::hides(mask, cell) {
            return Err(format!("its mask hides it from cell {cell}"));
        }
    }
    let radius = big.radius + RADIUS_PAD;
    let distance = (big.position[0] - eye.at[0]).hypot(big.position[1] - eye.at[1]) - radius;
    let scale = 256.0 / 35.76f32.to_radians().tan();
    let size = if distance > radius {
        scale * radius / distance
    } else {
        scale
    };
    if size < LEAST_SIZE {
        return Err(format!("its size is {size:.1}, under {LEAST_SIZE}"));
    }
    Ok(())
}

/// How often the port leaves out what the original draws, by why.
#[derive(Clone, Copy, Default)]
struct Lost {
    masked: usize,
    absent: usize,
    far: usize,
    /// What it draws for the record wanted from its own section too.
    own: usize,
}

/// Where a record is wanted from: its rectangle, or with its own camera
/// section's box where `region_scenes::apply_own` joins it.
fn wanted_from(
    own: &HashMap<usize, ([f32; 2], [f32; 2])>,
    rects: &HashMap<usize, ([f32; 2], [f32; 2])>,
    record: usize,
) -> ([f32; 2], [f32; 2]) {
    own.get(&record).copied().unwrap_or(rects[&record])
}

/// Why the port leaves a cooked batch out, the least of what it would take
/// to have it first.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Why {
    Masked(u16),
    NotResident(f32),
    Far(f32),
    Unlisted,
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Masked(cell) => write!(f, "the batch's mask hides it from cell {cell}"),
            Self::NotResident(away) => write!(f, "its record is not resident, {away:.0} m away"),
            Self::Far(away) => write!(f, "{away:.0} m away"),
            Self::Unlisted => write!(f, "its far row is not listed"),
        }
    }
}

/// What the port does with a cooked batch from an eye turned towards it.
fn port_draws(
    batch: &Batch,
    rect: ([f32; 2], [f32; 2]),
    eye: &Eye,
    visible: &DrivableSections,
    far: f32,
) -> Result<(), Why> {
    if batch.section != 0 {
        // Held and drawn by the section's list, at any distance.
        let listed = eye
            .section
            .and_then(|section| visible.visible_from(section))
            .is_some_and(|seen| seen.contains(&batch.section));
        if !listed {
            return Err(Why::Unlisted);
        }
    } else if !batch.backdrop {
        let to = [batch.centre[0] - eye.at[0], batch.centre[1] - eye.at[1]];
        let away = to[0].hypot(to[1]);
        if away - batch.radius > far {
            return Err(Why::Far(away - batch.radius));
        }
        let direction = if away > 1.0 {
            [to[0] / away, to[1] / away]
        } else {
            [1.0, 0.0]
        };
        let rect = residency_policy::RecordRect {
            record: batch.record,
            min: rect.0,
            max: rect.1,
        };
        if !residency_policy::sector_intersects_rect(&rect, eye.at, direction, REST_HALF_ANGLE, far)
            && rect.distance(eye.at) > residency_policy::TAIL_M
        {
            return Err(Why::NotResident(rect.distance(eye.at)));
        }
    }
    if let (Some(mask), Some(cell)) = (&batch.mask, eye.cell) {
        if preculler::hides(mask, cell) {
            return Err(Why::Masked(cell));
        }
    }
    Ok(())
}

/// The picture `--sight` and `--shot` take: the device's, at its default
/// field of view (63.16 degrees up and down).
const WIDE: usize = 960;
const HIGH: usize = 544;
const HALF_UP: f32 = 0.5512;
const NEAR: f32 = 0.35;

/// Every texture pack the world reads, and which holds each texture.
struct Textures {
    packs: Vec<(Vec<u8>, world_tpk::WorldTpk)>,
    at: HashMap<u32, (usize, usize)>,
    decoded: std::sync::Mutex<HashMap<u32, Option<std::sync::Arc<Picture>>>>,
}

/// A decoded texture, and whether the alpha test cuts it out or it is added.
struct Picture {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    tested: bool,
    added: bool,
}

impl Textures {
    fn new(packs: Vec<Vec<u8>>) -> Self {
        let packs = packs
            .into_iter()
            .filter_map(|bytes| {
                let tpk = world_tpk::parse_world_tpk(&bytes).ok()?;
                Some((bytes, tpk))
            })
            .collect::<Vec<_>>();
        let mut at = HashMap::new();
        for (pack, (_, tpk)) in packs.iter().enumerate() {
            for (entry, texture) in tpk.entries.iter().enumerate() {
                at.entry(texture.hash).or_insert((pack, entry));
            }
        }
        Self {
            packs,
            at,
            decoded: std::sync::Mutex::default(),
        }
    }

    fn get(&self, hash: u32) -> Option<std::sync::Arc<Picture>> {
        let mut decoded = self.decoded.lock().expect("the textures");
        decoded
            .entry(hash)
            .or_insert_with(|| {
                let &(pack, entry) = self.at.get(&hash)?;
                let (bytes, tpk) = &self.packs[pack];
                let texture =
                    world_texture_decode::decode_world_texture(bytes, tpk, &tpk.entries[entry])
                        .ok()?;
                let rgba = texture.rgba_for_upload().ok()?.into_owned();
                Some(std::sync::Arc::new(Picture {
                    width: usize::from(texture.width),
                    height: usize::from(texture.height),
                    tested: texture.alpha_test != 0 && !texture.reflective() || texture.blend == 1,
                    added: matches!(texture.blend, 2..=4),
                    rgba,
                }))
            })
            .clone()
    }
}

/// A vertex as the picture takes it: where, its texture's and its light.
#[derive(Clone, Copy)]
struct Corner {
    at: [f32; 3],
    uv: [f32; 2],
    light: [f32; 3],
}

/// The picture as it is drawn: the colour, the depth and whose each texel is.
struct Canvas {
    eye: [f32; 3],
    forward: [f32; 3],
    right: [f32; 3],
    colour: Vec<[f32; 3]>,
    depth: Vec<f32>,
    owner: Vec<u32>,
    /// Which texels an added material of `watched` lit.
    watched: u32,
    lit: Vec<bool>,
}

impl Canvas {
    fn new(eye: [f32; 3], heading: f32, pitch: f32) -> Self {
        let (sin, cos) = heading.sin_cos();
        Self {
            eye,
            forward: [cos * pitch.cos(), sin * pitch.cos(), pitch.sin()],
            right: [sin, -cos, 0.0],
            colour: vec![[24.0, 28.0, 44.0]; WIDE * HIGH],
            depth: vec![f32::INFINITY; WIDE * HIGH],
            owner: vec![u32::MAX; WIDE * HIGH],
            watched: u32::MAX,
            lit: vec![false; WIDE * HIGH],
        }
    }

    fn triangle(&mut self, corners: [Corner; 3], texture: Option<&Picture>, owner: u32) {
        let up = [
            self.right[1] * self.forward[2] - self.right[2] * self.forward[1],
            self.right[2] * self.forward[0] - self.right[0] * self.forward[2],
            self.right[0] * self.forward[1] - self.right[1] * self.forward[0],
        ];
        let turn = |corner: &Corner| {
            let to = [0, 1, 2].map(|axis| corner.at[axis] - self.eye[axis]);
            (
                [
                    vecmath::dot(to, self.right),
                    vecmath::dot(to, up),
                    vecmath::dot(to, self.forward),
                ],
                corner.uv,
                corner.light,
            )
        };
        type Turned = ([f32; 3], [f32; 2], [f32; 3]);
        let turned = [turn(&corners[0]), turn(&corners[1]), turn(&corners[2])];
        if turned.iter().all(|corner| corner.0[2] < NEAR) {
            return;
        }
        // What is past the near plane alone.
        let mut kept = Vec::<Turned>::with_capacity(4);
        for i in 0..3 {
            let (a, b) = (turned[i], turned[(i + 1) % 3]);
            if a.0[2] >= NEAR {
                kept.push(a);
            }
            if (a.0[2] >= NEAR) != (b.0[2] >= NEAR) {
                let t = (NEAR - a.0[2]) / (b.0[2] - a.0[2]);
                let mix = |p: f32, q: f32| p + (q - p) * t;
                kept.push((
                    [0, 1, 2].map(|k| mix(a.0[k], b.0[k])),
                    [0, 1].map(|k| mix(a.1[k], b.1[k])),
                    [0, 1, 2].map(|k| mix(a.2[k], b.2[k])),
                ));
            }
        }
        let scale = HIGH as f32 * 0.5 / HALF_UP.tan();
        let screen = |p: &Turned| {
            [
                WIDE as f32 * 0.5 + p.0[0] / p.0[2] * scale,
                HIGH as f32 * 0.5 - p.0[1] / p.0[2] * scale,
            ]
        };
        for k in 1..kept.len().saturating_sub(1) {
            let part = [kept[0], kept[k], kept[k + 1]];
            let s = [screen(&part[0]), screen(&part[1]), screen(&part[2])];
            let area = (s[1][0] - s[0][0]) * (s[2][1] - s[0][1])
                - (s[2][0] - s[0][0]) * (s[1][1] - s[0][1]);
            if area.abs() < 1.0e-6 || !area.is_finite() {
                continue;
            }
            let low = |axis: usize, most: usize| {
                s.iter()
                    .map(|p| p[axis])
                    .fold(f32::INFINITY, f32::min)
                    .clamp(0.0, most as f32) as usize
            };
            let high = |axis: usize, most: usize| {
                (s.iter()
                    .map(|p| p[axis])
                    .fold(f32::NEG_INFINITY, f32::max)
                    .clamp(-1.0, most as f32 - 1.0)
                    + 1.0) as usize
            };
            for y in low(1, HIGH)..high(1, HIGH) {
                for x in low(0, WIDE)..high(0, WIDE) {
                    let at = [x as f32 + 0.5, y as f32 + 0.5];
                    let side = |a: [f32; 2], b: [f32; 2]| {
                        ((b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])) / area
                    };
                    let w = [side(s[1], s[2]), side(s[2], s[0]), side(s[0], s[1])];
                    if w.iter().any(|&value| value < 0.0) {
                        continue;
                    }
                    let over = [0, 1, 2].map(|k| w[k] / part[k].0[2]);
                    let depth = 1.0 / (over[0] + over[1] + over[2]);
                    let index = y * WIDE + x;
                    if depth >= self.depth[index] {
                        continue;
                    }
                    let mix = |value: &dyn Fn(&Turned) -> f32| {
                        (0..3).map(|k| over[k] * value(&part[k])).sum::<f32>() * depth
                    };
                    let light = [0, 1, 2].map(|k| mix(&|p| p.2[k]));
                    let mut texel = [128.0, 128.0, 128.0, 255.0];
                    if let Some(texture) = texture {
                        let wrap = |value: f32, size: usize| {
                            ((value.rem_euclid(1.0) * size as f32) as usize).min(size - 1)
                        };
                        let u = wrap(mix(&|p| p.1[0]), texture.width);
                        let v = wrap(mix(&|p| p.1[1]), texture.height);
                        let from = (v * texture.width + u) * 4;
                        if let Some(rgba) = texture.rgba.get(from..from + 4) {
                            texel = [0, 1, 2, 3].map(|k| f32::from(rgba[k]));
                        }
                        if texture.tested && texel[3] < 95.0 {
                            continue;
                        }
                    }
                    let lit = [0, 1, 2].map(|k| (texel[k] * light[k] * 2.0 / 255.0).min(255.0));
                    if texture.is_some_and(|texture| texture.added) {
                        for k in 0..3 {
                            self.colour[index][k] =
                                (self.colour[index][k] + lit[k] * texel[3] / 255.0).min(255.0);
                        }
                        if owner == self.watched
                            && lit[0].max(lit[1]).max(lit[2]) * texel[3] > 2550.0
                        {
                            self.lit[index] = true;
                        }
                        continue;
                    }
                    self.colour[index] = lit;
                    self.depth[index] = depth;
                    self.owner[index] = owner;
                }
            }
        }
    }

    fn rgb(&self) -> Vec<u8> {
        self.colour
            .iter()
            .flat_map(|texel| texel.map(|value| value as u8))
            .collect()
    }
}

/// One placed instance of the stream, for the original's picture.
struct Placed {
    container: u16,
    instance: usize,
    solid: u32,
    flags: u16,
    radius: f32,
    position: [f32; 3],
    rotation: [[f32; 3]; 3],
    mask: Option<[u8; 128]>,
}

/// Draws what the original draws from the eye, each texel `(container,
/// instance)`'s index in `placed`.
fn original_picture(
    canvas: &mut Canvas,
    eye: &Eye,
    placed: &[Placed],
    visible: &DrivableSections,
    solids: &HashMap<u32, (String, world::SolidSummary)>,
    textures: &Textures,
) {
    let seen = eye
        .section
        .and_then(|section| visible.visible_from(section))
        .unwrap_or_default();
    // The added materials last, over what stands behind them.
    for added in [false, true] {
        for (index, object) in placed.iter().enumerate() {
            if FREE_ROAM_MASK & object.flags as u8 != 0 || !seen.contains(&object.container) {
                continue;
            }
            if let (Some(mask), Some(cell)) = (&object.mask, eye.cell) {
                if preculler::hides(mask, cell) {
                    continue;
                }
            }
            let Some((_, solid)) = solids.get(&object.solid) else {
                continue;
            };
            let radius = object.radius + RADIUS_PAD;
            let to = [0, 1, 2].map(|axis| object.position[axis] - canvas.eye[axis]);
            let distance = vecmath::dot(to, to).sqrt() - radius;
            if vecmath::dot(to, canvas.forward) < -radius
                || (distance > radius
                    && 256.0 / 35.76f32.to_radians().tan() * radius / distance < LEAST_SIZE)
            {
                continue;
            }
            let corners = solid
                .vertex_data
                .iter()
                .map(|vertex| Corner {
                    at: world_scene::transform_scene_position(
                        vertex.position,
                        object.position,
                        object.rotation,
                    ),
                    uv: vertex.uv,
                    light: [16, 8, 0].map(|shift| ((vertex.colour >> shift) & 0xFF) as f32),
                })
                .collect::<Vec<_>>();
            for range in &solid.material_ranges {
                let texture = textures.get(range.texture_hash);
                if texture.as_ref().is_some_and(|texture| texture.added) != added {
                    continue;
                }
                let run =
                    &solid.index_data[range.index_offset..range.index_offset + range.index_count];
                for corner in run.chunks_exact(3) {
                    canvas.triangle(
                        [0, 1, 2].map(|k| corners[usize::from(corner[k])]),
                        texture.as_deref(),
                        index as u32,
                    );
                }
            }
        }
    }
}

fn write_png(path: &str, width: usize, rgb: &[u8]) -> std::io::Result<()> {
    let height = rgb.len() / (width * 3);
    let mut raw = Vec::with_capacity((width * 3 + 1) * height);
    for row in rgb.chunks(width * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks = raw.len().div_ceil(65_535);
    for (index, block) in raw.chunks(65_535).enumerate() {
        zlib.push(u8::from(index == blocks - 1));
        let length = block.len() as u16;
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for byte in &raw {
        s1 = (s1 + u32::from(*byte)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        png.extend_from_slice(&body);
        png.extend_from_slice(&crc32::checksum(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &zlib);
    chunk(b"IEND", &[]);
    fs::write(path, png)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    let mut take = |flag: &str, count: usize| -> Option<Vec<String>> {
        let at = args.iter().position(|arg| arg == flag)?;
        if at + count >= args.len() + usize::from(count == 0) {
            return None;
        }
        let values = args.drain(at..=at + count).skip(1).collect();
        Some(values)
    };
    let least = take("--min", 1).map_or(Ok(20.0), |v| v[0].parse::<f32>())?;
    let far = take("--far", 1).map_or(Ok(300.0), |v| v[0].parse::<f32>())?;
    let needle = take("--name", 1).map(|v| v[0].to_ascii_uppercase());
    let all = take("--all", 0).is_some();
    let at = match take("--at", 2) {
        Some(v) => Some([v[0].parse::<f32>()?, v[1].parse::<f32>()?]),
        None => None,
    };
    let sight = take("--sight", 1).map_or(Ok(0), |v| v[0].parse::<usize>())?;
    let shot = take("--shot", 5);
    let every = take("--every-own", 0).is_some();
    let plain = take("--plain", 0).is_some();
    if args.len() < 5 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let bundle = fs::read(&args[0])?;
    let stream = fs::read(&args[1])?;
    let directory = track_streamer::parse_track_streamer(&bundle)?;
    let visible = DrivableSections::parse(&bundle).ok_or("no visible sections")?;
    let groups = scenery_groups::SceneryGroups::parse(&bundle)?;
    let free_roam = groups.instances(scenery_groups::FREE_ROAM);
    let routes = route_network::parse_route_network(&fs::read(&args[2])?)?;
    let files = cook_driver::CookedFiles::open(&args[3], &args[4], &args[0])?;
    let fingerprint = files.fingerprint();
    let script = fs::read(
        std::path::Path::new(&args[0])
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("PrecullerBooBooScript.hoo"),
    )
    .unwrap_or_default();
    let track = std::path::Path::new(&args[0])
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_ascii_uppercase())
        .unwrap_or_default();
    let corrections = preculler::Corrections::parse(&script, &track);
    let eye = |at: [f32; 2]| Eye {
        at,
        section: visible.at(at),
        cell: preculler::view_cell([at[0], at[1], 0.0], &corrections),
    };

    // The cook: every batch, and which hold each triangle.
    let mut batches = Vec::<Batch>::new();
    let mut rects = HashMap::<usize, ([f32; 2], [f32; 2])>::new();
    let mut held = Vec::<(u64, u32)>::new();
    let mut roads = Vec::<(u8, [[f32; 3]; 3])>::new();
    for record in 0..directory.records.len() {
        let Some(bytes) = files.record(record) else {
            continue;
        };
        let cooked = record_cook::decode_record_wants(&bytes, fingerprint, Wants::ALL)?;
        rects.insert(record, cooked.rect);
        if sight > 0 {
            roads.extend(
                cooked
                    .physics
                    .iter()
                    .filter(|triangle| triangle.drive_surface)
                    .map(|triangle| (triangle.drive_surface_priority, triangle.p)),
            );
        }
        for batch in &cooked.retained.batches {
            let index = batches.len() as u32;
            batches.push(Batch {
                record,
                centre: batch.center,
                radius: batch.radius,
                section: batch.section,
                barrier: batch.barrier,
                backdrop: batch.backdrop,
                lod: batch.lod,
                alpha: batch.alpha_mode,
                textured: batch.texture.is_some(),
                mask: cooked
                    .retained
                    .precull_masks
                    .get(usize::from(batch.precull))
                    .copied(),
            });
            let range = batch.vertex_offset..batch.vertex_offset + batch.vertex_count;
            let points = if batch.texture.is_some() {
                cooked.retained.textured_vertices[range]
                    .iter()
                    .map(|v| [v.x, v.y, v.z])
                    .collect::<Vec<_>>()
            } else {
                cooked.retained.colored_vertices[range]
                    .iter()
                    .map(|v| [v.x, v.y, v.z])
                    .collect::<Vec<_>>()
            };
            held.extend(
                points
                    .chunks_exact(3)
                    .map(|p| (key(&[p[0], p[1], p[2]]), index)),
            );
        }
    }
    held.sort_unstable();
    held.dedup();
    println!(
        "{} records cooked, {} batches, {} triangles",
        rects.len(),
        batches.len(),
        held.len()
    );

    // How far a primary record's batches stand outside its rectangle, which
    // is what it is kept resident by.
    println!("\nRecords with batches over 100 m outside their own rectangle:");
    for (&record, rect) in rects.iter().collect::<BTreeMap<_, _>>() {
        let outside = batches
            .iter()
            .filter(|batch| batch.record == record && batch.section == 0 && !batch.backdrop)
            .map(|batch| {
                let past = |axis: usize| {
                    (rect.0[axis] - batch.centre[axis])
                        .max(batch.centre[axis] - rect.1[axis])
                        .max(0.0)
                };
                past(0).hypot(past(1)) - batch.radius
            })
            .filter(|&past| past > 100.0)
            .collect::<Vec<_>>();
        if !outside.is_empty() {
            println!(
                "  record {record} ({:.0}, {:.0}) to ({:.0}, {:.0}): {} batches, the farthest {:.0} m",
                rect.0[0],
                rect.0[1],
                rect.1[0],
                rect.1[1],
                outside.len(),
                outside.iter().copied().fold(0.0, f32::max)
            );
        }
    }

    // Every solid of the stream, for a definition whose own record has none.
    let mut solids = HashMap::<u32, (String, world::SolidSummary)>::new();
    for record in directory.payload_records() {
        for solid in world::inspect_solids(record.stream_slice(&stream)?)? {
            solids
                .entry(solid.hash)
                .or_insert_with(|| (record.name.clone(), solid));
        }
    }

    // Each record's rectangle joined with its own sections' boxes.
    let mut own = HashMap::<usize, ([f32; 2], [f32; 2])>::new();
    for record in directory.payload_records() {
        let Some(&rect) = rects.get(&record.index) else {
            continue;
        };
        let scenes = world_topology::scenery_scenes(record.stream_slice(&stream)?);
        if let Some((wide, reach)) = region_scenes::own_box(&visible, &scenes, rect) {
            if !plain && wide != rect && (every || reach > region_scenes::OWN_SECTION_REACH) {
                own.insert(record.index, wide);
            }
        }
    }

    let mut placed_all = Vec::<Placed>::new();
    let mut bigs = Vec::<Big>::new();
    let mut hidden = BTreeMap::<String, usize>::new();
    let mut unlisted = BTreeMap::<String, usize>::new();
    let mut nowhere = BTreeMap::<String, usize>::new();
    for record in directory.payload_records() {
        let bytes = record.stream_slice(&stream)?;
        for container in 0..world::scenery_container_count(bytes)? {
            let section = world::inspect_section(bytes, container)?;
            let number = section.section_number as u16;
            let listed = visible
                .visible
                .iter()
                .any(|(_, seen)| seen.contains(&number));
            for (index, placed) in section.instances.iter().enumerate() {
                let Some(def) = section.scenery_defs.get(usize::from(placed.info_index)) else {
                    continue;
                };
                let mask: Option<[u8; 128]> =
                    usize::try_from(placed.preculler_index).ok().and_then(|at| {
                        section
                            .precull_masks
                            .get(at * 128..(at + 1) * 128)?
                            .try_into()
                            .ok()
                    });
                let mut flags = placed.flags;
                if free_roam.contains(&(number, index as u16)) {
                    flags &= !0x10;
                }
                if listed && !def.name.eq_ignore_ascii_case("SKYDOME") {
                    placed_all.push(Placed {
                        container: number,
                        instance: index,
                        solid: if solids.contains_key(&def.solid_hash) {
                            def.solid_hash
                        } else {
                            def.normal_hash
                        },
                        flags,
                        radius: def.radius,
                        position: placed.position,
                        rotation: placed.rotation,
                        mask,
                    });
                }
                if needle
                    .as_ref()
                    .is_some_and(|needle| !def.name.to_ascii_uppercase().contains(needle))
                {
                    continue;
                }
                let Some((_, solid)) = solids
                    .get(&def.solid_hash)
                    .or_else(|| solids.get(&def.normal_hash))
                else {
                    *nowhere.entry(def.name.clone()).or_default() += 1;
                    continue;
                };
                let (mut min, mut max) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
                let place = |i: u16| {
                    solid.vertex_data.get(usize::from(i)).map(|vertex| {
                        world_scene::transform_scene_position(
                            vertex.position,
                            placed.position,
                            placed.rotation,
                        )
                    })
                };
                let mut triangles = Vec::new();
                for corners in solid.index_data.chunks_exact(3) {
                    let (Some(a), Some(b), Some(c)) =
                        (place(corners[0]), place(corners[1]), place(corners[2]))
                    else {
                        continue;
                    };
                    for p in [a, b, c] {
                        for axis in 0..3 {
                            min[axis] = min[axis].min(p[axis]);
                            max[axis] = max[axis].max(p[axis]);
                        }
                    }
                    triangles.push([a, b, c]);
                }
                let length = (0..3).map(|a| max[a] - min[a]).fold(0.0, f32::max);
                if length < least {
                    continue;
                }
                let label = format!("{} ({:.0} m)", def.name, length);
                if FREE_ROAM_MASK & flags as u8 != 0 {
                    *hidden
                        .entry(format!("{label} flags {:04X}", placed.flags))
                        .or_default() += 1;
                    continue;
                }
                if !listed {
                    *unlisted
                        .entry(format!("{label} in {}", section_name(number)))
                        .or_default() += 1;
                    continue;
                }
                let mut cooked = 0;
                let mut untextured = 0;
                let mut within = Vec::new();
                for triangle in &triangles {
                    let wanted = key(triangle);
                    let from = held.partition_point(|&(key, _)| key < wanted);
                    let found = held[from..]
                        .iter()
                        .take_while(|&&(key, _)| key == wanted)
                        .map(|&(_, batch)| batch)
                        .filter(|&batch| batches[batch as usize].lod != world_scene::LOD_NORMAL)
                        .collect::<Vec<_>>();
                    cooked += usize::from(!found.is_empty());
                    untextured +=
                        usize::from(found.iter().any(|&batch| !batches[batch as usize].textured));
                    within.extend(found);
                }
                within.sort_unstable();
                within.dedup();
                bigs.push(Big {
                    record: record.index,
                    record_name: record.name.clone(),
                    container: number,
                    instance: index,
                    name: def.name.clone(),
                    flags,
                    radius: def.radius,
                    position: placed.position,
                    min,
                    max,
                    length,
                    triangles: triangles.len(),
                    cooked,
                    batches: within,
                    mask,
                    untextured,
                });
            }
        }
    }
    println!(
        "{} instances of {least} m and more drawn in free roam and listed",
        bigs.len()
    );
    for (what, list) in [
        ("hidden by their flags", &hidden),
        ("in containers no drivable section lists", &unlisted),
        ("whose solid is nowhere in the stream", &nowhere),
    ] {
        println!("\n{what}: {}", list.values().sum::<usize>());
        for (name, count) in list {
            println!("  {count:5} {name}");
        }
    }

    // From every route point.
    let eyes = routes
        .routes
        .iter()
        .flat_map(|route| &route.points)
        .map(|point| eye(point.position))
        .filter(|eye| eye.section.is_some())
        .collect::<Vec<_>>();
    println!("\n{} route points in a drivable section", eyes.len());
    let drawn = std::thread::scope(|scope| {
        let jobs = std::thread::available_parallelism().map_or(4, |n| n.get());
        let chunk = bigs.len().div_ceil(jobs).max(1);
        let workers = bigs
            .chunks(chunk)
            .map(|part| {
                let (eyes, visible, batches, rects, own) =
                    (&eyes, &visible, &batches, &rects, &own);
                scope.spawn(move || {
                    part.iter()
                        .map(|big| {
                            let mut both = [Seen::none(), Seen::none(), Seen::none()];
                            let mut lost = Lost::default();
                            for eye in eyes {
                                let away = box_distance(big, eye.at);
                                let original = original_draws(big, eye, visible).is_ok();
                                let mut why = Some(Why::Unlisted);
                                for &index in &big.batches {
                                    let batch = &batches[index as usize];
                                    match port_draws(
                                        batch,
                                        wanted_from(own, rects, batch.record),
                                        eye,
                                        visible,
                                        far,
                                    ) {
                                        Ok(()) => {
                                            why = None;
                                            break;
                                        }
                                        Err(other) if why.is_some_and(|why| other < why) => {
                                            why = Some(other);
                                        }
                                        Err(_) => {}
                                    }
                                }
                                let port = why.is_none();
                                let moved = big.batches.iter().any(|&index| {
                                    own.contains_key(&batches[index as usize].record)
                                });
                                if original && port && moved {
                                    let before = big.batches.iter().any(|&index| {
                                        let batch = &batches[index as usize];
                                        port_draws(batch, rects[&batch.record], eye, visible, far)
                                            .is_ok()
                                    });
                                    lost.own += usize::from(!before);
                                }
                                if original && !big.batches.is_empty() {
                                    match why {
                                        Some(Why::Masked(_)) => lost.masked += 1,
                                        Some(Why::NotResident(_)) => lost.absent += 1,
                                        Some(Why::Far(_)) => lost.far += 1,
                                        _ => {}
                                    }
                                }
                                if original {
                                    both[0].add(away);
                                }
                                if port {
                                    both[1].add(away);
                                }
                                if original && port {
                                    both[2].add(away);
                                }
                            }
                            (both, lost)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker"))
            .unzip::<_, _, Vec<_>, Vec<_>>()
    });
    let (drawn, lost) = drawn;

    let line = |big: &Big, seen: &[Seen; 3]| {
        let mut records = big
            .batches
            .iter()
            .map(|&index| batches[index as usize].record)
            .collect::<Vec<_>>();
        records.sort_unstable();
        records.dedup();
        println!(
            "  {} {:.0} m, record {} {} container {} instance {} flags {:04X} at ({:.1}, {:.1}, {:.1}): \
             cooked {}/{} triangles in {} batches of records {records:?}{}; \
             original {}; port {}; both {}",
            big.name,
            big.length,
            big.record,
            big.record_name,
            section_name(big.container),
            big.instance,
            big.flags,
            big.position[0],
            big.position[1],
            big.position[2],
            big.cooked,
            big.triangles,
            big.batches.len(),
            if big.untextured > 0 {
                format!(", {} untextured", big.untextured)
            } else {
                String::new()
            },
            seen[0].show(),
            seen[1].show(),
            seen[2].show(),
        );
    };
    let pairs = || bigs.iter().zip(&drawn);
    println!(
        "\nDrawn by the original from a route point and missing from the cook, whole or in part:"
    );
    for (big, seen) in
        pairs().filter(|(big, seen)| big.cooked < big.triangles && seen[0].points > 0)
    {
        line(big, seen);
        if big.cooked == 0 && !world_semantics::is_drawable_backdrop(&big.name) {
            // A record of no rectangle of its own hands its objects to the
            // primary records, each to the one holding its middle or else
            // touching its bounds.
            let gap = |(min, max): &([f32; 2], [f32; 2])| {
                let side = |axis: usize| {
                    (big.min[axis] - max[axis])
                        .max(min[axis] - big.max[axis])
                        .max(0.0)
                };
                side(0).hypot(side(1))
            };
            if let Some((record, away)) = rects
                .iter()
                .filter(|(_, rect)| rect.0 != rect.1)
                .map(|(record, rect)| (record, gap(rect)))
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(b.0)))
            {
                println!(
                    "      the nearest primary rectangle, record {record}'s, is {away:.1} m off"
                );
            }
        }
    }
    println!("\nCooked and drawn by the original, but by the port from no route point the original does:");
    for (big, seen) in
        pairs().filter(|(big, seen)| big.cooked > 0 && seen[0].points > 0 && seen[2].points == 0)
    {
        line(big, seen);
    }
    println!("\nListed and unhidden, but drawn by the original from no route point:");
    let mut never = BTreeMap::<String, usize>::new();
    for (big, _) in pairs().filter(|(_, seen)| seen[0].points == 0) {
        *never
            .entry(format!("{} in {}", big.name, section_name(big.container)))
            .or_default() += 1;
    }
    for (name, count) in &never {
        println!("  {count:5} {name}");
    }
    let points = pairs().fold([0usize; 2], |sum, (_, seen)| {
        [sum[0] + seen[0].points, sum[1] + seen[2].points]
    });
    println!(
        "\nInstance and point pairs the original draws: {}, of them the port: {}",
        points[0], points[1]
    );
    println!(
        "Of what the port leaves out: past its view distance {}, its record not resident {}, \
         hidden by a batch's mask {}",
        lost.iter().map(|lost| lost.far).sum::<usize>(),
        lost.iter().map(|lost| lost.absent).sum::<usize>(),
        lost.iter().map(|lost| lost.masked).sum::<usize>()
    );
    // What each record's own sections' box would give and cost: the pairs it
    // draws, and how often the residency policy wants the record, from every
    // route point heading each of eight ways.
    println!("\nWith a record wanted from its own sections too, by record:");
    let mut gains = BTreeMap::<usize, (usize, usize)>::new();
    for (big, lost) in bigs.iter().zip(&lost) {
        if let Some(&index) = big.batches.first() {
            let gain = gains.entry(batches[index as usize].record).or_default();
            gain.0 += lost.absent + lost.own;
            gain.1 += lost.own;
        }
    }
    let wanted = |record: usize, rect: ([f32; 2], [f32; 2])| {
        let bounds = residency_policy::RecordRect {
            record,
            min: rect.0,
            max: rect.1,
        };
        eyes.iter()
            .map(|eye| {
                if bounds.distance(eye.at) <= residency_policy::HALO_M {
                    return 8;
                }
                (0..8)
                    .filter(|&way| {
                        let (sin, cos) = (way as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                        residency_policy::sector_intersects_rect(
                            &bounds,
                            eye.at,
                            [cos, sin],
                            residency_policy::CONE_HALF_ANGLE,
                            far,
                        )
                    })
                    .count()
            })
            .sum::<usize>() as f32
            / (eyes.len() * 8) as f32
    };
    let mut all_records = [0.0f32; 2];
    let mut table = Vec::new();
    for (&record, &rect) in &rects {
        if rect.0 == rect.1 {
            continue;
        }
        let now = wanted(record, rect);
        let then = own.get(&record).map_or(now, |&wide| wanted(record, wide));
        all_records[0] += now;
        all_records[1] += then;
        let gain = gains.get(&record).copied().unwrap_or_default();
        if own.contains_key(&record) {
            table.push((gain.1, gain.0, record, now, then));
        }
    }
    table.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(&b.2)));
    println!(
        "  all: {:.2} records wanted at a time, {:.2} with them",
        all_records[0], all_records[1]
    );
    for (won, lost, record, now, then) in table {
        println!(
            "  record {record}: {won} of {lost} pairs drawn, wanted {:.2}% of the time, {:.2}% with it",
            now * 100.0,
            then * 100.0
        );
    }
    println!(
        "\nWithin the view distance and its record not resident, by instance, the most first:"
    );
    let mut absent = bigs
        .iter()
        .zip(&lost)
        .zip(&drawn)
        .filter(|((_, lost), _)| lost.absent > 0)
        .collect::<Vec<_>>();
    absent.sort_by_key(|((_, lost), _)| std::cmp::Reverse(lost.absent));
    for ((big, lost), seen) in absent {
        println!(
            "  {:5} of {:5} points {} {:.0} m, record {} {} container {} instance {} at ({:.0}, {:.0}, {:.0})",
            lost.absent,
            seen[0].points,
            big.name,
            big.length,
            big.record,
            big.record_name,
            section_name(big.container),
            big.instance,
            big.position[0],
            big.position[1],
            big.position[2],
        );
    }
    if all || needle.is_some() {
        println!("\nEvery one:");
        for (big, seen) in pairs() {
            line(big, seen);
        }
    }
    if let Some(at) = at {
        let eye = eye(at);
        println!(
            "\nFrom ({}, {}), section {}, cell {:?}:",
            at[0],
            at[1],
            eye.section.map_or("none".to_string(), section_name),
            eye.cell
        );
        for big in &bigs {
            println!(
                "  {} {:.0} m, {:.0} m away: original {}",
                big.name,
                big.length,
                box_distance(big, at),
                original_draws(big, &eye, &visible).map_or_else(|why| why, |()| "draws".into())
            );
            for &index in &big.batches {
                let batch = &batches[index as usize];
                println!(
                    "    batch of record {} centre ({:.0}, {:.0}, {:.0}) radius {:.0} alpha {} lod {} \
                     section {} barrier {:04X}: {}",
                    batch.record,
                    batch.centre[0],
                    batch.centre[1],
                    batch.centre[2],
                    batch.radius,
                    batch.alpha,
                    batch.lod,
                    batch.section,
                    batch.barrier,
                    port_draws(batch, wanted_from(&own, &rects, batch.record), &eye, &visible, far)
                        .map_or_else(|why| why.to_string(), |()| "draws".into())
                );
            }
        }
    }
    if sight == 0 && shot.is_none() {
        return Ok(());
    }

    let mut packs = Vec::new();
    for record in directory.payload_records() {
        packs.push(record.stream_slice(&stream)?.to_vec());
    }
    let game = std::path::Path::new(&args[0])
        .parent()
        .map(|tracks| tracks.join(".."))
        .unwrap_or_default();
    packs.extend(region_cook::load_global_texture_packs(&game.to_string_lossy()).0);
    let textures = Textures::new(packs);

    if sight > 0 {
        // The road under a route point: the highest road there, else the
        // highest ground.
        let mut grid = HashMap::<(i32, i32), Vec<usize>>::new();
        let cell = |value: f32| (value / 16.0).floor() as i32;
        for (index, (_, p)) in roads.iter().enumerate() {
            let span = |axis: usize| {
                let low = p.iter().map(|v| v[axis]).fold(f32::INFINITY, f32::min);
                let high = p.iter().map(|v| v[axis]).fold(f32::NEG_INFINITY, f32::max);
                cell(low)..=cell(high)
            };
            for y in span(1) {
                for x in span(0) {
                    grid.entry((x, y)).or_default().push(index);
                }
            }
        }
        let road = |at: [f32; 2]| {
            grid.get(&(cell(at[0]), cell(at[1])))
                .into_iter()
                .flatten()
                .filter_map(|&index| {
                    let (priority, p) = &roads[index];
                    let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1])
                        - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
                    let side = |a: &[f32; 3], b: &[f32; 3]| {
                        ((b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])) / area
                    };
                    let w = [side(&p[1], &p[2]), side(&p[2], &p[0]), side(&p[0], &p[1])];
                    (area.abs() > 1.0e-4 && w.iter().all(|&value| value >= 0.0))
                        .then(|| (*priority, (0..3).map(|k| w[k] * p[k][2]).sum::<f32>()))
                })
                .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
                .map(|(_, z)| z)
        };
        println!("\nThe most of the picture ({WIDE} by {HIGH}) each takes, from up to {sight} route points:");
        let wanted = pairs()
            .filter(|(big, seen)| {
                needle.is_some()
                    || (seen[0].points > 0 && (big.cooked < big.triangles || seen[2].points == 0))
            })
            .map(|(big, _)| big)
            .collect::<Vec<_>>();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let found = std::sync::Mutex::new(Vec::<(usize, String)>::new());
        std::thread::scope(|scope| {
            for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
                scope.spawn(|| loop {
                    let which = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(big) = wanted.get(which) else {
                        break;
                    };
                    let mut points = eyes
                        .iter()
                        .filter(|eye| original_draws(big, eye, &visible).is_ok())
                        .collect::<Vec<_>>();
                    points.sort_by(|a, b| {
                        box_distance(big, a.at).total_cmp(&box_distance(big, b.at))
                    });
                    let step = points.len().div_ceil(sight).max(1);
                    let own = placed_all
                        .iter()
                        .position(|placed| {
                            placed.container == big.container && placed.instance == big.instance
                        })
                        .map_or(u32::MAX - 1, |index| index as u32);
                    let mut taken = Vec::<(usize, [f32; 3], f32)>::new();
                    let mut looked = 0;
                    for point in points.iter().step_by(step) {
                        let Some(z) = road(point.at) else {
                            continue;
                        };
                        looked += 1;
                        let at = [point.at[0], point.at[1], z + 1.7];
                        let centre = [0, 1, 2].map(|k| (big.min[k] + big.max[k]) * 0.5);
                        let to = [centre[0] - at[0], centre[1] - at[1]];
                        let heading = to[1].atan2(to[0]);
                        let mut canvas = Canvas::new(at, heading, 0.0);
                        canvas.watched = own;
                        original_picture(
                            &mut canvas, point, &placed_all, &visible, &solids, &textures,
                        );
                        let texels = canvas
                            .owner
                            .iter()
                            .zip(&canvas.lit)
                            .filter(|&(&owner, &lit)| owner == own || lit)
                            .count();
                        if texels > 0 {
                            taken.push((texels, at, heading.to_degrees()));
                        }
                    }
                    taken.sort_by(|a, b| b.0.cmp(&a.0));
                    let best = taken
                        .iter()
                        .take(3)
                        .map(|(texels, at, heading)| {
                            format!(
                                "{texels} ({:.2}%) from ({:.0}, {:.0}, {:.0}) heading {heading:.0}",
                                *texels as f32 * 100.0 / (WIDE * HIGH) as f32,
                                at[0],
                                at[1],
                                at[2]
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("; ");
                    found.lock().expect("the finds").push((
                        which,
                        format!(
                            "  {} {:.0} m in {} instance {} at ({:.0}, {:.0}, {:.0}): seen from {} of {looked}{}{best}",
                            big.name,
                            big.length,
                            section_name(big.container),
                            big.instance,
                            big.position[0],
                            big.position[1],
                            big.position[2],
                            taken.len(),
                            if best.is_empty() { "" } else { ", " },
                        ),
                    ));
                });
            }
        });
        let mut found = found.into_inner().expect("the finds");
        found.sort();
        for (_, line) in found {
            println!("{line}");
        }
    }

    if let Some(shot) = shot {
        let at = [shot[0].parse::<f32>()?, shot[1].parse()?, shot[2].parse()?];
        let heading = shot[3].parse::<f32>()?.to_radians();
        let eye = eye([at[0], at[1]]);
        let mut original = Canvas::new(at, heading, 0.0);
        original_picture(
            &mut original,
            &eye,
            &placed_all,
            &visible,
            &solids,
            &textures,
        );
        let mut port = Canvas::new(at, heading, 0.0);
        let direction = [heading.cos(), heading.sin()];
        for added in [false, true] {
            for &record in rects.keys() {
                let rect = wanted_from(&own, &rects, record);
                let bounds = residency_policy::RecordRect {
                    record,
                    min: rect.0,
                    max: rect.1,
                };
                let resident = residency_policy::sector_intersects_rect(
                    &bounds,
                    eye.at,
                    direction,
                    REST_HALF_ANGLE,
                    far,
                ) || bounds.distance(eye.at) <= residency_policy::TAIL_M;
                let shown = batches
                    .iter()
                    .enumerate()
                    .filter(|(_, batch)| batch.record == record)
                    .filter(|(_, batch)| {
                        batch.lod != world_scene::LOD_NORMAL
                            && (batch.section != 0 || resident)
                            && batch.barrier & !0xC000 == 0
                            && port_draws(batch, rect, &eye, &visible, far).is_ok()
                    })
                    .map(|(index, _)| index)
                    .collect::<Vec<_>>();
                if shown.is_empty() {
                    continue;
                }
                let bytes = files.record(record).ok_or("a record gone")?;
                let cooked = record_cook::decode_record_wants(&bytes, fingerprint, Wants::VISUAL)?;
                let first = batches
                    .iter()
                    .position(|batch| batch.record == record)
                    .unwrap_or(0);
                for index in shown {
                    let batch = &cooked.retained.batches[index - first];
                    let Some(slot) = batch.texture else {
                        continue;
                    };
                    let texture = textures.get(cooked.texture_refs[slot].hash);
                    if (batch.alpha_mode == world_semantics::WorldAlphaMode::Blend as u8) != added {
                        continue;
                    }
                    let range = batch.vertex_offset..batch.vertex_offset + batch.vertex_count;
                    let corners = cooked.retained.textured_vertices[range.clone()]
                        .iter()
                        .zip(&cooked.retained.vertex_lights[range])
                        .map(|(vertex, light)| Corner {
                            at: [vertex.x, vertex.y, vertex.z],
                            uv: [vertex.u, vertex.v],
                            light: [0, 8, 16].map(|shift| ((light >> shift) & 0xFF) as f32),
                        })
                        .collect::<Vec<_>>();
                    for corner in corners.chunks_exact(3) {
                        port.triangle(
                            [corner[0], corner[1], corner[2]],
                            texture.as_deref(),
                            index as u32,
                        );
                    }
                }
            }
        }
        if needle.is_some() {
            println!(
                "\nTexels of the picture, the original's and the port's (of the batches it is in):"
            );
            for big in &bigs {
                let own = placed_all
                    .iter()
                    .position(|placed| {
                        placed.container == big.container && placed.instance == big.instance
                    })
                    .map_or(u32::MAX - 1, |index| index as u32);
                println!(
                    "  {} in {} instance {}: {} and {}",
                    big.name,
                    section_name(big.container),
                    big.instance,
                    original.owner.iter().filter(|&&owner| owner == own).count(),
                    port.owner
                        .iter()
                        .filter(|&&owner| big.batches.contains(&owner))
                        .count(),
                );
            }
        }
        let mut rgb = original.rgb();
        rgb.extend(vec![255u8; WIDE * 3 * 6]);
        rgb.extend(port.rgb());
        write_png(&shot[4], WIDE, &rgb)?;
        println!(
            "\nThe original's rules above, the port's below: {}",
            shot[4]
        );
    }
    Ok(())
}
