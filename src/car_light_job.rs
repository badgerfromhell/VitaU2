//! A car's light pass as its worker runs it (items 40, 16 and 14): each
//! part's vertices once, lit from the harmonic and the eye a job hands over,
//! and only what changed sent back for the car's vertex buffers. The player's
//! car runs one; since N41 each racer runs its own too, the original drawing
//! a racer through the player's renderer (`0x620AE0`) with the same lighting
//! (`0x48ED60`, `0x48F660`, the key-light set `0x7F3F00`) and cube (N23).
//!
//! A racer's worker holds its B, C and D as well (item 160, `car_lod`),
//! each part tagged by its level, and a pass lights the levels the views
//! drew, the main view's and the rearview mirror's: a level never drawn is
//! never lit, and holds no lit arrays (ours, the device's heap).
//!
//! The worker thread itself, its placement on the Vita's cores and the
//! buffers' writes stay in `main.rs`; what it computes is here, so the host
//! can test it and a probe can time it (`racerlight`).

use std::sync::Arc;

use crate::car_light;

/// Which of a car's retained parts a light part lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarPart {
    Body,
    Wheel,
    Brake,
    RearBrake,
    /// A fitted spinner's disc (`car_rims::Spinner`).
    Spinner,
    /// The decals (`car_decals`).
    Decals,
    /// The decals riding the hood, the trunk and the doors
    /// (`PlayerCarAsset::opening_decal_models`).
    HoodDecals,
    TrunkDecals,
    LeftDoorDecals,
    RightDoorDecals,
    /// The hood, apart from the body so it can open (`car_hood`).
    Hood,
    /// A split hood's second half (row 1), apart so it opens on its own.
    HoodHalf,
    /// The trunk audio with the positions' empty meshes, and with the
    /// fitted components (`car_trunk_audio`).
    Audio,
    AudioFitted,
    /// The engine an open hood shows.
    Engine,
    /// The trunk and the doors, apart from the body so they can open
    /// (`car_openings`): the player's car's only.
    Trunk,
    LeftDoor,
    RightDoor,
}

impl CarPart {
    /// Whether a racer draws it: the body, its hood shut, the wheels, their
    /// spinners (`0x620AE0` draws slot 29's second model for every car),
    /// the brakes and the decals its look fits (`racer_dress`, a preset's).
    /// Its engine never shows (the hood stays shut).
    pub fn racer_draws(self) -> bool {
        matches!(
            self,
            CarPart::Body
                | CarPart::Wheel
                | CarPart::Spinner
                | CarPart::Brake
                | CarPart::RearBrake
                | CarPart::Decals
                | CarPart::Hood
        )
    }
}

/// The levels of detail a car's light parts are tagged with: A, the
/// player's car's only, and a racer's B, C and D (`car_lod::LEVELS`).
pub const LEVELS: usize = 4;

/// A level's bit in [`CarLightJob::levels`], A the lowest.
pub fn level_bit(level: usize) -> u8 {
    1 << level.min(LEVELS - 1)
}

/// The level to draw for `wanted` among the levels a pass has lit (`lit`, a
/// bit a level): `wanted` once lit; until then the nearest lit one, the
/// nearer to A on a tie, or `wanted` where none is. Ours, a racer's in the
/// main view and in the rearview mirror: its light job asks for the level
/// wanted, so a level its size or a step of the frame rate's bias moved it
/// to comes in lit, a few frames late, and one colour (`racer_colour`) is
/// left to a car no pass has reached yet.
pub fn nearest_lit(lit: u8, wanted: usize) -> usize {
    if lit & level_bit(wanted) != 0 {
        return wanted;
    }
    (0..LEVELS)
        .filter(|&level| lit & level_bit(level) != 0)
        .min_by_key(|&level| (level.abs_diff(wanted), level))
        .unwrap_or(wanted)
}

/// One car part's vertices, each once, for `car_light`.
pub struct CarPartLight {
    pub part: CarPart,
    /// The level of detail it is drawn at: 0 A, 1 to 3 a racer's B, C and
    /// D (item 160, `car_lod`).
    pub level: u8,
    /// The untextured buffer's, whose colours are rewritten.
    pub colored: car_light::LitMesh,
    /// The textured buffer's, averaged into each textured batch's tint.
    pub textured: car_light::LitMesh,
    /// Each textured batch: its index, first vertex and vertex count.
    pub textured_batches: Vec<(usize, usize, usize)>,
    pub batch_count: usize,
    /// The colour last handed over for each untextured slot, so a pass
    /// sends only what changed; empty until the first.
    pub published: Vec<u32>,
    /// Likewise each textured slot's light for the light pass, and its
    /// specular, and which way the last pass split them.
    pub published_lights: Vec<u32>,
    pub published_speculars: Vec<u32>,
    pub published_split: Option<bool>,
    /// Each textured vertex whose every slot the light pass draws, so the
    /// environment pass can take its reflection per pixel (item 14).
    pub pixel_env: Vec<bool>,
    /// Each textured slot's weight and vector last handed over, zero until
    /// the first.
    pub published_env: Vec<[u32; 2]>,
    /// The untextured slots of the damageable windows' glass, in their
    /// batches' order (item 192, `car_damage`); empty but on the body.
    pub glass_slots: Vec<u32>,
}

/// What lights the car, `IDI_CAR_FX`'s way (items 40 and 16), in the parts'
/// order: body, wheel, brake.
pub struct CarLight {
    /// What each vertex is made of; the parts share them.
    pub surfaces: Vec<car_light::Surface>,
    pub parts: Vec<CarPartLight>,
}

/// A front end car's wheel as its seen side has it, for each part that
/// rides with the wheels ([`car_light::Stand`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandingWheels {
    pub rim: car_light::Stand,
    pub spinner: car_light::Stand,
    pub brake: car_light::Stand,
}

impl StandingWheels {
    /// The wheels at `rims`, `spinners` and `brakes` on the car at `car`,
    /// all model matrices, for an eye at `eye` in the car's space: the
    /// nearest wheel of the side the eye is on, moved along that side to
    /// stand as near the eye as its two wheels allow. Ours: the four wheels
    /// share one mesh's colours, so the side's two take one light, theirs
    /// halfway, and the far side's take it too, which no view shows.
    pub fn seen(
        car: &[f32; 16],
        eye: [f32; 3],
        rims: &[[f32; 16]; 4],
        spinners: &[[f32; 16]; 4],
        brakes: &[[f32; 16]; 4],
    ) -> Option<Self> {
        let (mut best, mut ends) = (None::<(f32, usize)>, [f32::MAX, f32::MIN]);
        for (k, rim) in rims.iter().enumerate() {
            let at = car_light::Stand::of(car, rim)?.origin;
            if (at[1] < 0.0) != (eye[1] < 0.0) {
                continue;
            }
            ends = [ends[0].min(at[0]), ends[1].max(at[0])];
            let away = (at[0] - eye[0]).abs();
            if best.is_none_or(|(least, _)| away < least) {
                best = Some((away, k));
            }
        }
        let k = best?.1;
        let place = |part: &[f32; 16]| {
            let mut stand = car_light::Stand::of(car, part)?;
            stand.origin[0] = eye[0].clamp(ends[0], ends[1]);
            Some(stand)
        };
        Some(Self {
            rim: place(&rims[k])?,
            spinner: place(&spinners[k])?,
            brake: place(&brakes[k])?,
        })
    }

    /// Where `part` stands, if it rides with the wheels.
    fn of(&self, part: CarPart) -> Option<&car_light::Stand> {
        match part {
            CarPart::Wheel => Some(&self.rim),
            CarPart::Spinner => Some(&self.spinner),
            CarPart::Brake | CarPart::RearBrake => Some(&self.brake),
            _ => None,
        }
    }
}

/// One pass's input: the harmonic and the eye, both in the car's space, and
/// the Lighting page's glass share.
pub struct CarLightJob {
    pub harmonic: car_light::Harmonic,
    pub eye: [f32; 3],
    pub glass: f32,
    /// The multiplier on the specular term, 1 the original's.
    pub specular: f32,
    /// Whether the textured faces take their specular in a pass of its own:
    /// the light pass then multiplies by the diffuse alone.
    pub split_specular: bool,
    /// What the car reflects per vertex, the turn from its space into that
    /// one's and the menu's strength (item 14); `None` with Car Reflection
    /// off.
    pub environment: Option<(Arc<car_light::Environment>, [[f32; 3]; 3], f32)>,
    /// Whether the environment pass takes the opaque faces' reflection per
    /// pixel (item 14, `car_envmap`); the rest stays per vertex.
    pub per_pixel: bool,
    /// Whether a window is shown damaged (item 192): its glass's terms
    /// are then handed over each pass.
    pub glass_damage: bool,
    /// The levels of detail to light (item 160), a bit a level
    /// ([`level_bit`]): those the views drew the car at, the main view's
    /// and the mirror's, A's alone for the player's car; only their parts
    /// are lit.
    pub levels: u8,
    /// The trunk audio's own harmonic (`car_trunk_audio::lighting`), for
    /// [`CarPart::Audio`] and [`CarPart::AudioFitted`]; `None` lights them
    /// with the car's.
    pub audio: Option<car_light::Harmonic>,
    /// A front end car's standing wheels; `None` on the road.
    pub wheels: Option<StandingWheels>,
}

/// The slots a pass keeps in one run past the last that changed (32 bytes
/// of a light): those between hold what the buffer already has, and copying
/// a few again costs the main thread less than starting a run.
const RUN_GAP: usize = 8;

/// The part of a vertex buffer a pass changed, as whole runs of it: the main
/// thread copies each run into the GPU's memory in one move, where a list of
/// slots took it a store a slot (3 ms a pass of the player's car on the
/// device, runs 0434 to 0449). The worker, holding all it last handed over,
/// fills the short gaps with what the buffer has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runs<T> {
    /// Each run's first slot and its length, in the buffer's order.
    pub spans: Vec<(u32, u32)>,
    /// The runs' values, one after the other.
    pub values: Vec<T>,
}

impl<T> Default for Runs<T> {
    fn default() -> Self {
        Self {
            spans: Vec::new(),
            values: Vec::new(),
        }
    }
}

impl<T: Copy> Runs<T> {
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Emptied for a pass over `slots`, with room for whatever it changes: no
    /// two runs are nearer than [`RUN_GAP`] and one, so a warmed pass never
    /// grows them.
    fn restart(&mut self, slots: usize) {
        self.spans.clear();
        self.values.clear();
        self.spans.reserve_exact(slots.div_ceil(RUN_GAP + 2));
        self.values.reserve_exact(slots);
    }

    /// Adds `slot`, over the last one added, where `published`, holding every
    /// slot's value as the buffer will have it, has just taken its new one.
    fn push(&mut self, slot: usize, published: &[T]) {
        if let Some((first, count)) = self.spans.last_mut() {
            let end = (*first + *count) as usize;
            if slot - end <= RUN_GAP {
                self.values.extend_from_slice(&published[end..=slot]);
                *count = slot as u32 + 1 - *first;
                return;
            }
        }
        self.spans.push((slot as u32, 1));
        self.values.push(published[slot]);
    }

    /// Copies the runs into the buffer they are for; what runs past its end
    /// is left out.
    pub fn put(&self, buffer: &mut [T]) {
        let mut values = &self.values[..];
        for &(first, count) in &self.spans {
            let (run, rest) = values.split_at(count as usize);
            values = rest;
            let Some(into) = buffer.get_mut(first as usize..) else {
                return;
            };
            let count = run.len().min(into.len());
            into[..count].copy_from_slice(&run[..count]);
        }
    }

    /// The bytes its allocations hold.
    pub fn held(&self) -> usize {
        held(&self.spans) + held(&self.values)
    }
}

/// One part's pass: the untextured slots whose colour changed, every
/// batch's tint, and the textured slots whose light for the light pass
/// changed.
pub struct CarPartColours {
    pub part: CarPart,
    /// Its part's level ([`CarPartLight::level`]).
    pub level: u8,
    pub changed: Vec<(u32, u32)>,
    pub tints: Vec<u32>,
    pub lights: Runs<u32>,
    pub speculars: Runs<u32>,
    /// The textured slots whose environment changed: weight and vector.
    pub envmap: Runs<[u32; 2]>,
    /// The damageable windows' glass, [`CarPartLight::glass_slots`]' order:
    /// each vertex's light at its alpha and its added specular (item 192).
    pub glass: Vec<(u32, u32)>,
}

impl CarPartColours {
    /// A part's lists, none allocated, for a pass to fill
    /// ([`light_car_part_into`]).
    pub fn empty(part: CarPart, level: u8) -> Self {
        Self {
            part,
            level,
            changed: Vec::new(),
            tints: Vec::new(),
            lights: Runs::default(),
            speculars: Runs::default(),
            envmap: Runs::default(),
            glass: Vec::new(),
        }
    }
}

pub struct CarLightResult {
    pub parts: Vec<CarPartColours>,
    pub micros: u32,
    /// The levels the pass lit ([`CarLightJob::levels`]) and each one's
    /// microseconds.
    pub levels: u8,
    pub level_micros: [u32; LEVELS],
}

/// White, RGBA8 in the draw's packing.
const WHITE: u32 = 0xFFFF_FFFF;

/// A lit colour as the light pass takes it: the pass draws `2 x light x
/// what is there` (item 60), so half of it.
pub fn half_light(colour: u32) -> u32 {
    ((colour >> 1) & 0x007F_7F7F) | 0xFF00_0000
}

/// The bytes a vector's allocation holds.
fn held<T>(vector: &Vec<T>) -> usize {
    vector.capacity() * std::mem::size_of::<T>()
}

fn mesh_bytes(mesh: &car_light::LitMesh) -> usize {
    held(&mesh.vertices)
        + held(&mesh.slots)
        + held(&mesh.colours)
        + held(&mesh.diffuses)
        + held(&mesh.speculars)
        + held(&mesh.env_weights)
        + held(&mesh.env_vectors)
}

impl CarLight {
    /// Only the parts a racer draws (N41: [`CarPart::racer_draws`]), the
    /// rest let go before its worker starts; and its levels below A hold no
    /// terms until each is first lit ([`car_light::LitMesh::release_terms`],
    /// ours).
    pub fn for_racer(mut self) -> Self {
        self.parts.retain(|part| part.part.racer_draws());
        self.parts.shrink_to_fit();
        for part in self.parts.iter_mut().filter(|part| part.level > 0) {
            part.colored.release_terms();
            part.textured.release_terms();
        }
        self
    }

    /// Its size: its distinct vertices and its vertex buffers' slots over
    /// every part, the heap it holds now, and what it holds once lit, the
    /// first pass adding each slot's last published colour, light, specular
    /// and environment ([`light_car_part`]) and each vertex's terms where
    /// they were let go. Its worker's results in flight are not counted.
    pub fn size(&self) -> LightSize {
        let mut size = self.size_at(None);
        let shared = held(&self.surfaces) + held(&self.parts);
        size.held += shared;
        size.lit += shared;
        size
    }

    /// One level's share of [`CarLight::size`], its parts' alone; `None`
    /// sums every level's.
    pub fn size_at(&self, level: Option<u8>) -> LightSize {
        let mut size = LightSize::default();
        let mut published = 0;
        for part in self
            .parts
            .iter()
            .filter(|part| level.is_none_or(|level| part.level == level))
        {
            size.vertices += part.colored.vertices.len() + part.textured.vertices.len();
            size.slots += part.colored.slots.len() + part.textured.slots.len();
            size.held += mesh_bytes(&part.colored)
                + mesh_bytes(&part.textured)
                + held(&part.textured_batches)
                + held(&part.published)
                + held(&part.published_lights)
                + held(&part.published_speculars)
                + held(&part.pixel_env)
                + held(&part.published_env);
            let slots = part.textured.slots.len();
            if part.published.is_empty() {
                published += part.colored.slots.len() * std::mem::size_of::<u32>();
            }
            if part.published_lights.is_empty() {
                published += slots * 2 * std::mem::size_of::<u32>();
            }
            if part.published_env.is_empty() {
                published += slots * std::mem::size_of::<[u32; 2]>();
            }
            for mesh in [&part.colored, &part.textured] {
                if !mesh.holds_terms() {
                    published += mesh.vertices.len() * TERMS * std::mem::size_of::<u32>();
                }
            }
        }
        size.lit = size.held + published;
        size
    }
}

/// The words a lit mesh holds a vertex once lit: its colour, diffuse,
/// specular and environment's two (`car_light::LitMesh`).
const TERMS: usize = 5;

/// What a car's light worker holds ([`CarLight::size`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightSize {
    pub vertices: usize,
    pub slots: usize,
    /// Bytes of heap now, and once lit.
    pub held: usize,
    pub lit: usize,
}

/// Lights every part of `light` at the levels `job` asks for, a level at a
/// time, each in its parts' order; the other levels' parts are left as they
/// are.
pub fn light_car(light: &mut CarLight, job: &CarLightJob) -> Vec<CarPartColours> {
    (0..LEVELS)
        .filter(|&level| job.levels & level_bit(level) != 0)
        .flat_map(|level| light_level(light, job, level))
        .collect()
}

/// Lights every part of `light` at `level` for `job`, in its parts' order
/// ([`light_car`]'s, one level of it, for a worker that times each).
pub fn light_level(light: &mut CarLight, job: &CarLightJob, level: usize) -> Vec<CarPartColours> {
    let mut out = Vec::new();
    light_level_into(light, job, level, &mut out, &mut Vec::new());
    out
}

/// [`light_level`] onto `out`, each part's lists taken from `spare` where
/// it holds some (ours, the push's group 53): a worker hands each pass's
/// lists back to `spare` once the main thread has put them in, so a warmed
/// pass allocates nothing, and none of its pushes reallocs while holding
/// newlib's one heap lock (REPORT-cpu 1.7 and 2.9).
///
/// A spare is matched to its own part and level first: the spares come
/// back in the passes' order, so a bare `pop` would hand the body's lists
/// (thousands of slots) to the last part and the last part's to the body,
/// and within a few passes every part's would grow to the body's.
pub fn light_level_into(
    light: &mut CarLight,
    job: &CarLightJob,
    level: usize,
    out: &mut Vec<CarPartColours>,
    spare: &mut Vec<CarPartColours>,
) {
    let surfaces = &light.surfaces;
    for part in light
        .parts
        .iter_mut()
        .filter(|part| usize::from(part.level) == level)
    {
        let mut colours = match spare
            .iter()
            .rposition(|colours| colours.part == part.part && colours.level == part.level)
        {
            Some(index) => spare.swap_remove(index),
            None => spare
                .pop()
                .unwrap_or_else(|| CarPartColours::empty(part.part, part.level)),
        };
        light_car_part_into(part, surfaces, job, &mut colours);
        out.push(colours);
    }
}

pub fn light_car_part(
    part: &mut CarPartLight,
    surfaces: &[car_light::Surface],
    job: &CarLightJob,
) -> CarPartColours {
    let mut colours = CarPartColours::empty(part.part, part.level);
    light_car_part_into(part, surfaces, job, &mut colours);
    colours
}

/// One part's pass into `out`, whatever it held before: every list is
/// cleared and refilled, its allocations kept ([`light_level_into`]).
pub fn light_car_part_into(
    part: &mut CarPartLight,
    surfaces: &[car_light::Surface],
    job: &CarLightJob,
    out: &mut CarPartColours,
) {
    out.part = part.part;
    out.level = part.level;
    let environment = job
        .environment
        .as_ref()
        .map(|(environment, turn, strength)| car_light::EnvLookup {
            environment,
            turn: *turn,
            strength: *strength,
        });
    // A level's terms are made on its first pass (`CarLight::for_racer`).
    part.colored.ensure_terms();
    part.textured.ensure_terms();
    let harmonic = match (part.part, job.audio.as_ref()) {
        (CarPart::Audio | CarPart::AudioFitted, Some(audio)) => audio,
        _ => &job.harmonic,
    };
    let stand = job.wheels.as_ref().and_then(|wheels| wheels.of(part.part));
    let count = part.colored.vertices.len();
    part.colored.light_with(
        harmonic,
        surfaces,
        job.eye,
        job.glass,
        job.specular,
        environment.as_ref(),
        None,
        stand,
        0..count,
    );
    let first = part.published.is_empty();
    if first {
        part.published = vec![0; part.colored.slots.len()];
    }
    let changed = &mut out.changed;
    changed.clear();
    for (slot, published) in part.published.iter_mut().enumerate() {
        let colour = part.colored.slot_colour(slot);
        if first || colour != *published {
            *published = colour;
            changed.push((slot as u32, colour));
        }
    }
    let count = part.textured.vertices.len();
    part.textured.light_with(
        harmonic,
        surfaces,
        job.eye,
        job.glass,
        job.specular,
        environment.as_ref(),
        job.per_pixel.then_some(&part.pixel_env[..]),
        stand,
        0..count,
    );
    // A batch with no textured slots keeps white.
    let tints = &mut out.tints;
    tints.clear();
    tints.resize(part.batch_count, WHITE);
    for &(batch, offset, count) in &part.textured_batches {
        if count == 0 {
            continue;
        }
        let mut sum = [0u32; 4];
        for slot in offset..offset + count {
            let colour = part.textured.slot_colour(slot);
            for (channel, total) in sum.iter_mut().enumerate() {
                *total += (colour >> (channel * 8)) & 0xFF;
            }
        }
        let mean = sum.map(|total| total / count as u32);
        if let Some(tint) = tints.get_mut(batch) {
            *tint = (mean[3] << 24) | (mean[2] << 16) | (mean[1] << 8) | mean[0];
        }
    }
    // Each textured vertex's light for the light pass, and with the split
    // its specular for the pass after, where they changed; all of them when
    // the split changed.
    let first_lights =
        part.published_lights.is_empty() || part.published_split != Some(job.split_specular);
    if first_lights {
        part.published_lights = vec![0; part.textured.slots.len()];
        part.published_speculars = vec![0; part.textured.slots.len()];
        part.published_split = Some(job.split_specular);
    }
    let slots = part.published_lights.len();
    let lights = &mut out.lights;
    let speculars = &mut out.speculars;
    lights.restart(slots);
    speculars.restart(slots);
    for slot in 0..slots {
        let (colour, specular) = if job.split_specular {
            part.textured.slot_split(slot)
        } else {
            (half_light(part.textured.slot_colour(slot)), 0xFF00_0000)
        };
        if first_lights || colour != part.published_lights[slot] {
            part.published_lights[slot] = colour;
            lights.push(slot, &part.published_lights);
        }
        if first_lights || specular != part.published_speculars[slot] {
            part.published_speculars[slot] = specular;
            speculars.push(slot, &part.published_speculars);
        }
    }
    // Each textured slot's environment for the per-pixel pass, where it
    // changed: the buffer starts zero, and stays so without the pass.
    if part.published_env.len() != part.textured.slots.len() {
        part.published_env = vec![[0, 0]; part.textured.slots.len()];
    }
    let envmap = &mut out.envmap;
    envmap.restart(part.published_env.len());
    for slot in 0..part.published_env.len() {
        let (weight, vector) = part.textured.slot_env(slot);
        if [weight, vector] != part.published_env[slot] {
            part.published_env[slot] = [weight, vector];
            envmap.push(slot, &part.published_env);
        }
    }
    // The windows' glass, every slot each pass while one is shown damaged
    // (a few hundred words); none otherwise.
    out.glass.clear();
    if job.glass_damage {
        out.glass.extend(
            part.glass_slots
                .iter()
                .map(|&slot| part.colored.slot_split(slot as usize)),
        );
    }
}

/// The tests' cars, shared with `pcdrive`'s counting test.
#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    use crate::car_light::{LightMode, LitMesh, LitVertex, Surface};

    pub(crate) fn surface() -> Surface {
        Surface {
            shader: crate::car_materials::CarShader {
                diffuse_min: [0.2; 4],
                diffuse_range: [0.8; 4],
                ..crate::car_materials::MISSING_SHADER
            },
            base: [1.0; 3],
            texture_alpha: 1.0,
            translucent: false,
            alpha_per_texel: false,
            envmap: false,
        }
    }

    /// A quad of two triangles, its four corners shared, facing up.
    pub(crate) fn quad() -> LitMesh {
        let corner = |x: f32, y: f32| LitVertex {
            position: [x, y, 0.0],
            normal: [0.0, 0.0, 1.0],
            surface: 0,
            mode: LightMode::Full,
        };
        LitMesh::build([
            corner(0.0, 0.0),
            corner(1.0, 0.0),
            corner(1.0, 1.0),
            corner(0.0, 0.0),
            corner(1.0, 1.0),
            corner(0.0, 1.0),
        ])
    }

    pub(crate) fn part(kind: CarPart) -> CarPartLight {
        let textured = quad();
        let vertices = textured.vertices.len();
        CarPartLight {
            part: kind,
            level: 0,
            colored: quad(),
            textured,
            textured_batches: vec![(0, 0, 6)],
            batch_count: 1,
            published: Vec::new(),
            published_lights: Vec::new(),
            published_speculars: Vec::new(),
            published_split: None,
            pixel_env: vec![true; vertices],
            published_env: Vec::new(),
            glass_slots: Vec::new(),
        }
    }

    pub(crate) fn job(eye: [f32; 3]) -> CarLightJob {
        let camera = car_light::Frame {
            forward: [1.0, 0.0, 0.0],
            left: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
        };
        CarLightJob {
            harmonic: car_light::car_harmonic(&camera, &camera, [0.0; 3], &[]),
            eye,
            glass: 1.0,
            specular: 1.0,
            split_specular: true,
            environment: None,
            per_pixel: false,
            glass_damage: false,
            levels: level_bit(0),
            audio: None,
            wheels: None,
        }
    }

    pub(crate) fn at(kind: CarPart, level: u8) -> CarPartLight {
        CarPartLight {
            level,
            ..part(kind)
        }
    }

    /// A surface that takes the environment per pixel.
    pub(crate) fn mirror_surface() -> Surface {
        let mut surface = surface();
        surface.envmap = true;
        surface.shader.envmap_min = [0.1; 3];
        surface.shader.envmap_range = [0.6; 3];
        surface
    }

    /// A part with `quads` quads in each buffer, every list of a pass
    /// filled: its glass the untextured slots, its textured slots one
    /// batch.
    pub(crate) fn wide_part(kind: CarPart, level: u8, quads: usize) -> CarPartLight {
        let many = || {
            let mut corners = Vec::new();
            for quad_index in 0..quads {
                let x = quad_index as f32;
                let corner = |cx: f32, cy: f32| {
                    let tilt = (cx - 0.5) * 0.3;
                    LitVertex {
                        position: [x + cx, cy, 0.0],
                        normal: [0.0, tilt.sin(), tilt.cos()],
                        surface: 0,
                        mode: LightMode::Full,
                    }
                };
                corners.extend([
                    corner(0.0, 0.0),
                    corner(1.0, 0.0),
                    corner(1.0, 1.0),
                    corner(0.0, 0.0),
                    corner(1.0, 1.0),
                    corner(0.0, 1.0),
                ]);
            }
            LitMesh::build(corners)
        };
        let textured = many();
        let colored = many();
        let vertices = textured.vertices.len();
        let slots = textured.slots.len();
        CarPartLight {
            part: kind,
            level,
            glass_slots: (0..colored.slots.len() as u32).collect(),
            colored,
            textured,
            textured_batches: vec![(0, 0, slots)],
            batch_count: 2,
            published: Vec::new(),
            published_lights: Vec::new(),
            published_speculars: Vec::new(),
            published_split: None,
            pixel_env: vec![true; vertices],
            published_env: Vec::new(),
        }
    }

    /// A job that fills every list: per pixel, the glass damaged, the car
    /// turned by `turn` radians about its up.
    pub(crate) fn full_job(eye: [f32; 3], turn: f32) -> CarLightJob {
        let camera = car_light::Frame {
            forward: [1.0, 0.0, 0.0],
            left: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
        };
        let car = car_light::Frame {
            forward: [turn.cos(), turn.sin(), 0.0],
            left: [-turn.sin(), turn.cos(), 0.0],
            up: [0.0, 0.0, 1.0],
        };
        CarLightJob {
            harmonic: car_light::car_harmonic(&camera, &car, [0.0; 3], &[]),
            per_pixel: true,
            glass_damage: true,
            ..job(eye)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    /// The first pass hands every slot over, an identical one nothing, and
    /// a moved eye only what it changed: a racer's buffers are written as
    /// the player's are.
    #[test]
    fn a_pass_sends_only_what_changed() {
        let mut light = CarLight {
            surfaces: vec![surface()],
            parts: vec![part(CarPart::Body)],
        };
        let first = light_car(&mut light, &job([0.0, 0.0, 5.0]));
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].part, CarPart::Body);
        assert_eq!(first[0].changed.len(), 6);
        assert_eq!(first[0].lights.spans, [(0, 6)]);
        assert_eq!(first[0].speculars.spans, [(0, 6)]);
        assert_eq!(first[0].tints.len(), 1);
        let again = light_car(&mut light, &job([0.0, 0.0, 5.0]));
        assert!(again[0].changed.is_empty());
        assert!(again[0].lights.is_empty());
        assert!(again[0].speculars.is_empty());
    }

    /// A racer keeps the body, hood, wheels, spinners, brakes and decals and
    /// lets the engine go; what it holds grows by the published slots once
    /// lit, as [`CarLight::size`] foretells.
    #[test]
    fn a_racer_keeps_what_it_draws_and_its_bytes_are_foretold() {
        let parts = [
            CarPart::Body,
            CarPart::Wheel,
            CarPart::Brake,
            CarPart::RearBrake,
            CarPart::Spinner,
            CarPart::Decals,
            CarPart::Hood,
            CarPart::Engine,
        ];
        let light = CarLight {
            surfaces: vec![surface()],
            parts: parts.iter().map(|&kind| part(kind)).collect(),
        };
        let mut racer = light.for_racer();
        let kept: Vec<CarPart> = racer.parts.iter().map(|part| part.part).collect();
        assert_eq!(
            kept,
            [
                CarPart::Body,
                CarPart::Wheel,
                CarPart::Brake,
                CarPart::RearBrake,
                CarPart::Spinner,
                CarPart::Decals,
                CarPart::Hood
            ]
        );
        let size = racer.size();
        assert_eq!((size.vertices, size.slots), (7 * 8, 7 * 12));
        assert!(size.lit > size.held);
        light_car(&mut racer, &job([0.0, 0.0, 5.0]));
        let after = racer.size();
        assert_eq!(after.held, size.lit);
        assert_eq!(after.lit, after.held);
    }

    /// A car with two levels lights only the one a job asks for: its
    /// parts alone come back, tagged with it, and the other level is left
    /// unlit (item 160).
    #[test]
    fn a_pass_lights_only_its_level() {
        let mut light = CarLight {
            surfaces: vec![surface()],
            parts: vec![
                at(CarPart::Body, 0),
                at(CarPart::Wheel, 0),
                at(CarPart::Body, 2),
                at(CarPart::Wheel, 2),
            ],
        };
        let far = light_car(
            &mut light,
            &CarLightJob {
                levels: level_bit(2),
                ..job([0.0, 0.0, 5.0])
            },
        );
        assert_eq!(far.len(), 2);
        assert!(far.iter().all(|colours| colours.level == 2));
        assert_eq!(
            far.iter().map(|colours| colours.part).collect::<Vec<_>>(),
            [CarPart::Body, CarPart::Wheel]
        );
        assert!(far.iter().all(|colours| colours.changed.len() == 6));
        assert!(light.parts[..2]
            .iter()
            .all(|part| part.published.is_empty() && part.published_lights.is_empty()));
        assert!(light.parts[2..]
            .iter()
            .all(|part| !part.published.is_empty() && !part.published_lights.is_empty()));
        // The near level's first pass hands all of its slots over.
        let near = light_car(&mut light, &job([0.0, 0.0, 5.0]));
        assert_eq!(near.len(), 2);
        assert!(near
            .iter()
            .all(|colours| colours.level == 0 && colours.changed.len() == 6));
    }

    /// A racer the main view draws at one level and the mirror at another
    /// is lit at both in the one pass, a level at a time, and the level
    /// neither drew is left unlit.
    #[test]
    fn a_pass_lights_every_level_asked() {
        let mut light = CarLight {
            surfaces: vec![surface()],
            parts: (0..LEVELS as u8)
                .map(|level| at(CarPart::Body, level))
                .collect(),
        }
        .for_racer();
        let both = light_car(
            &mut light,
            &CarLightJob {
                levels: level_bit(1) | level_bit(3),
                ..job([0.0, 0.0, 5.0])
            },
        );
        assert_eq!(
            both.iter().map(|colours| colours.level).collect::<Vec<_>>(),
            [1, 3]
        );
        assert!(both.iter().all(|colours| colours.changed.len() == 6));
        for part in &light.parts {
            let asked = part.level == 1 || part.level == 3;
            assert_eq!(!part.published.is_empty(), asked, "level {}", part.level);
        }
        assert_eq!(level_bit(3), 8);
        assert_eq!(level_bit(9), level_bit(3));
    }

    /// A view draws its own level once lit, the nearest lit one until then
    /// (A's side on a tie), and its own where none is lit.
    #[test]
    fn a_view_draws_the_nearest_lit_level() {
        let lit = |levels: &[usize]| {
            levels
                .iter()
                .fold(0, |bits, &level| bits | level_bit(level))
        };
        assert_eq!(nearest_lit(lit(&[0, 2]), 2), 2);
        assert_eq!(nearest_lit(lit(&[0, 2]), 3), 2);
        assert_eq!(nearest_lit(lit(&[0, 2]), 1), 0);
        assert_eq!(nearest_lit(lit(&[3]), 0), 3);
        assert_eq!(nearest_lit(0, 1), 1);
    }

    /// A racer coming nearer, or a step of the frame rate's bias either way,
    /// keeps the level it was drawn at until the next one's pass lands; one
    /// colour is left to a car no pass has reached at any level.
    #[test]
    fn a_level_waits_for_its_light() {
        // First seen at C, nothing lit: C, in one colour.
        let mut lit = 0;
        assert_eq!(nearest_lit(lit, 2), 2);
        assert_eq!(lit & level_bit(nearest_lit(lit, 2)), 0);
        lit |= level_bit(2);
        let mut drawn = vec![nearest_lit(lit, 2)];
        for wanted in [1, 0] {
            // The frames its pass is away, then lit.
            drawn.extend([nearest_lit(lit, wanted), nearest_lit(lit, wanted)]);
            lit |= level_bit(wanted);
            drawn.push(nearest_lit(lit, wanted));
        }
        assert_eq!(drawn, [2, 2, 2, 1, 1, 1, 0]);
        // Every one of them a level some pass has lit.
        assert!((0..LEVELS).all(|wanted| lit & level_bit(nearest_lit(lit, wanted)) != 0));
    }

    /// A racer seen only at A makes no lit arrays for B, C or D: their
    /// terms are let go at the worker's start and nothing published, and
    /// what each holds once lit is what [`CarLight::size_at`] foretold.
    #[test]
    fn a_level_never_drawn_holds_no_lit_arrays() {
        let light = CarLight {
            surfaces: vec![surface()],
            parts: (0..LEVELS as u8)
                .flat_map(|level| [at(CarPart::Body, level), at(CarPart::Wheel, level)])
                .collect(),
        };
        let mut racer = light.for_racer();
        let before: Vec<LightSize> = (0..LEVELS as u8)
            .map(|level| racer.size_at(Some(level)))
            .collect();
        for _ in 0..3 {
            light_car(&mut racer, &job([0.0, 0.0, 5.0]));
        }
        for part in racer.parts.iter().filter(|part| part.level > 0) {
            assert!(part.published.is_empty() && part.published_lights.is_empty());
            assert!(part.published_env.is_empty() && part.published_speculars.is_empty());
            assert!(!part.colored.holds_terms() && !part.textured.holds_terms());
            assert!(part.colored.colours.capacity() == 0);
        }
        for level in 1..LEVELS as u8 {
            let now = racer.size_at(Some(level));
            assert_eq!(now, before[usize::from(level)], "level {level}");
            assert!(now.lit > now.held);
        }
        // A's are lit, and so held what it was foretold.
        assert_eq!(racer.size_at(Some(0)).held, before[0].lit);
        // D drawn once: its parts lit, holding what was foretold.
        light_car(
            &mut racer,
            &CarLightJob {
                levels: level_bit(3),
                ..job([0.0, 0.0, 5.0])
            },
        );
        let d = racer.size_at(Some(3));
        assert_eq!(d.held, before[3].lit);
        assert_eq!(d.lit, d.held);
        assert_eq!(racer.size_at(Some(1)), before[1]);
        let total = racer.size();
        assert_eq!(
            total.vertices,
            (0..LEVELS as u8)
                .map(|level| racer.size_at(Some(level)).vertices)
                .sum::<usize>()
        );
    }

    /// Each list's allocation and length.
    fn shapes(colours: &CarPartColours) -> [(usize, usize, usize); 9] {
        fn shape<T>(list: &Vec<T>) -> (usize, usize, usize) {
            (list.as_ptr() as usize, list.capacity(), list.len())
        }
        [
            shape(&colours.changed),
            shape(&colours.tints),
            shape(&colours.glass),
            shape(&colours.lights.spans),
            shape(&colours.lights.values),
            shape(&colours.speculars.spans),
            shape(&colours.speculars.values),
            shape(&colours.envmap.spans),
            shape(&colours.envmap.values),
        ]
    }

    fn assert_same(a: &CarPartColours, b: &CarPartColours) {
        assert_eq!((a.part, a.level), (b.part, b.level));
        assert_eq!(a.changed, b.changed);
        assert_eq!(a.tints, b.tints);
        assert_eq!(a.lights, b.lights);
        assert_eq!(a.speculars, b.speculars);
        assert_eq!(a.envmap, b.envmap);
        assert_eq!(a.glass, b.glass);
    }

    /// A part lit twice into the same lists (group 53): the second pass is
    /// what a fresh pass gives, field by field, and every list keeps the
    /// allocation the first made.
    #[test]
    fn a_reused_pass_is_a_fresh_one_in_the_same_lists() {
        let surfaces = vec![mirror_surface()];
        let first = full_job([0.0, 0.0, 5.0], 0.0);
        let second = full_job([3.0, 1.0, 2.0], 0.7);
        let mut reused = wide_part(CarPart::Body, 0, 3);
        let mut fresh = wide_part(CarPart::Body, 0, 3);
        let mut out = CarPartColours::empty(CarPart::Wheel, 2);
        light_car_part_into(&mut reused, &surfaces, &first, &mut out);
        let warmed = shapes(&out);
        assert!(warmed.iter().all(|&(_, _, len)| len > 0), "{warmed:?}");
        assert_eq!((out.part, out.level), (CarPart::Body, 0));
        light_car_part(&mut fresh, &surfaces, &first);
        light_car_part_into(&mut reused, &surfaces, &second, &mut out);
        assert_same(&out, &light_car_part(&mut fresh, &surfaces, &second));
        assert!(!out.changed.is_empty());
        assert!(!out.lights.is_empty());
        assert!(!out.envmap.is_empty());
        for (before, after) in warmed.iter().zip(shapes(&out)) {
            assert_eq!((before.0, before.1), (after.0, after.1));
        }
    }

    /// The runs put into a buffer leave what a store at each changed slot
    /// left there, whatever changed: nothing, one slot, the ends, runs with
    /// gaps on both sides of [`RUN_GAP`], everything; and none starts within
    /// the gap of the last or outgrows the room made for it.
    #[test]
    fn runs_leave_what_a_store_a_slot_left() {
        const SLOTS: usize = 400;
        let mut random = 0x1234_5678u32;
        let mut next = || {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            random
        };
        let mut published = vec![0u32; SLOTS];
        let mut by_slot = published.clone();
        let mut by_run = published.clone();
        let mut runs = Runs::default();
        for pass in 0..600u32 {
            // From none of the slots to all of them, some clustered.
            let share = pass % 11;
            let stride = 1 + pass as usize % 13;
            runs.restart(SLOTS);
            let room = (runs.spans.capacity(), runs.values.capacity());
            for slot in 0..SLOTS {
                let whole = (slot / stride) % 3 != 1;
                if next() % 10 < share && whole {
                    let value = next();
                    if value != published[slot] {
                        published[slot] = value;
                        by_slot[slot] = value;
                        runs.push(slot, &published);
                    }
                }
            }
            runs.put(&mut by_run);
            assert_eq!(by_run, by_slot, "pass {pass}");
            assert_eq!((runs.spans.capacity(), runs.values.capacity()), room);
            for pair in runs.spans.windows(2) {
                assert!(pair[1].0 - (pair[0].0 + pair[0].1) > RUN_GAP as u32);
            }
            let held: u32 = runs.spans.iter().map(|&(_, count)| count).sum();
            assert_eq!(held as usize, runs.values.len());
        }
        // A buffer shorter than the runs takes what it holds.
        let mut short = vec![0u32; 7];
        runs.restart(SLOTS);
        for slot in [2, 3, 6, 9, 200] {
            runs.push(slot, &published);
        }
        runs.put(&mut short);
        assert_eq!(short[2..], published[2..7]);
        runs.put(&mut []);
    }

    /// A car lit pass after pass as it turns, the specular split off and
    /// joined again: buffers kept by the runs hold, slot by slot, what the
    /// pass published, which is what a store at each changed slot gave.
    #[test]
    fn a_turning_cars_buffers_hold_what_was_published() {
        let surfaces = vec![mirror_surface()];
        let mut part = wide_part(CarPart::Body, 0, 40);
        let slots = part.textured.slots.len();
        let mut lights = vec![0u32; slots];
        let mut speculars = vec![0u32; slots];
        let mut envmap = vec![[0u32; 2]; slots];
        let mut out = CarPartColours::empty(CarPart::Body, 0);
        let mut partial = false;
        for pass in 0..60 {
            let turn = pass as f32 * 0.013;
            let job = CarLightJob {
                split_specular: pass % 20 != 19,
                ..full_job([3.0 * turn.sin(), 1.0, 5.0], turn)
            };
            light_car_part_into(&mut part, &surfaces, &job, &mut out);
            out.lights.put(&mut lights);
            out.speculars.put(&mut speculars);
            out.envmap.put(&mut envmap);
            assert_eq!(lights, part.published_lights, "pass {pass}");
            assert_eq!(speculars, part.published_speculars, "pass {pass}");
            assert_eq!(envmap, part.published_env, "pass {pass}");
            for (slot, light) in lights.iter().enumerate() {
                let (split, specular) = if job.split_specular {
                    part.textured.slot_split(slot)
                } else {
                    (half_light(part.textured.slot_colour(slot)), 0xFF00_0000)
                };
                assert_eq!((*light, speculars[slot]), (split, specular));
                assert_eq!(envmap[slot], <[u32; 2]>::from(part.textured.slot_env(slot)));
            }
            partial |= !out.lights.is_empty() && out.lights.values.len() < slots;
        }
        assert!(partial, "no pass changed a part of it");
    }

    /// The same job again sends nothing that changed, its lists' room kept;
    /// the tints are every batch's and the glass is whole while damaged and
    /// empty once not.
    #[test]
    fn a_standing_pass_sends_nothing_and_keeps_its_room() {
        let surfaces = vec![mirror_surface()];
        let job = full_job([0.0, 0.0, 5.0], 0.0);
        let mut part = wide_part(CarPart::Body, 0, 2);
        let mut out = CarPartColours::empty(CarPart::Body, 0);
        light_car_part_into(&mut part, &surfaces, &job, &mut out);
        let warmed = shapes(&out);
        light_car_part_into(&mut part, &surfaces, &job, &mut out);
        assert!(out.changed.is_empty() && out.lights.is_empty());
        assert!(out.speculars.is_empty() && out.envmap.is_empty());
        assert_eq!(out.tints.len(), part.batch_count);
        // The second batch has no textured slots: white.
        assert_eq!(out.tints[1], WHITE);
        assert_eq!(out.glass.len(), part.glass_slots.len());
        for (before, after) in warmed.iter().zip(shapes(&out)) {
            assert_eq!((before.0, before.1), (after.0, after.1));
        }
        let mended = CarLightJob {
            glass_damage: false,
            ..full_job([0.0, 0.0, 5.0], 0.0)
        };
        light_car_part_into(&mut part, &surfaces, &mended, &mut out);
        assert!(out.glass.is_empty());
        assert_eq!(out.glass.capacity(), warmed[2].1);
    }

    /// Two parts of different sizes, their lists handed back between passes
    /// in either order: each part gets its own lists back.
    #[test]
    fn a_spare_goes_back_to_its_own_part() {
        for reversed in [false, true] {
            let mut light = CarLight {
                surfaces: vec![mirror_surface()],
                parts: vec![
                    wide_part(CarPart::Body, 0, 6),
                    wide_part(CarPart::Wheel, 0, 1),
                ],
            };
            let mut out = Vec::new();
            let mut spare = Vec::new();
            light_level_into(
                &mut light,
                &full_job([0.0, 0.0, 5.0], 0.0),
                0,
                &mut out,
                &mut spare,
            );
            let first: Vec<_> = out.iter().map(|colours| shapes(colours)).collect();
            if reversed {
                out.reverse();
            }
            spare.extend(out.drain(..));
            light_level_into(
                &mut light,
                &full_job([2.0, 0.0, 5.0], 0.3),
                0,
                &mut out,
                &mut spare,
            );
            assert!(spare.is_empty());
            assert_eq!(
                out.iter().map(|colours| colours.part).collect::<Vec<_>>(),
                [CarPart::Body, CarPart::Wheel]
            );
            for (colours, before) in out.iter().zip(&first) {
                let after = shapes(colours);
                for list in 0..after.len() {
                    assert_eq!(
                        after[list].0, before[list].0,
                        "{:?} list {list}",
                        colours.part
                    );
                }
            }
        }
    }
}
