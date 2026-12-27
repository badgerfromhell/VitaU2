//! The world's particle effects (item 55): the shops' holograms, rings and
//! smoke, and the factories' stacks, out of the original's emitter data.
//!
//! **Definitions**: 37 in `L4RA.BUN`'s `0x35021` (loader `0x491C70`,
//! version 4), `0x220` bytes each: the texture, the timing, the emission,
//! the motion, and a colour and a size curve as cubics in the particle's
//! age. **Placements**: 116 in `STREAML4RA.BUN`'s `0x35020` (version 6),
//! `0xD0` bytes each, in the section of the shop or plant they serve: the
//! definition's name hash, a state, a seed, a scenery-group hash that gates
//! it (`0x492E10` skips one whose group is not enabled, `0x5D7440`) and the
//! emitter's matrix. `tools/research-map-cars-shops/REPORT.md` section A
//! and `emitters.py` have the layouts.
//!
//! The cook copies each record's placements into its `EFFECTS` section as
//! they stand in the stream, and this decodes them on the device.

/// The definitions' chunk, in `L4RA.BUN`.
pub const DEFINITIONS_CHUNK: u32 = 0x0003_5021;
/// The placements' chunk, in the streamed sections.
pub const PLACEMENTS_CHUNK: u32 = 0x0003_5020;
pub const DEFINITION_BYTES: usize = 0x220;
pub const PLACEMENT_BYTES: usize = 0xD0;
const DEFINITIONS_VERSION: u32 = 4;
const PLACEMENTS_VERSION: u32 = 6;

/// `bStringHash` of `FREE_ROAM`, `FREE_ROAM_STAGE0` and `_STAGE0A`, the
/// groups a shop's placements carry, one copy per stage.
pub const GROUP_FREE_ROAM: u32 = 0xEA5E_404F;
pub const GROUP_FREE_ROAM_STAGE0: u32 = 0x8AB4_8F52;
pub const GROUP_FREE_ROAM_STAGE0A: u32 = 0xE146_79D3;

/// Whether a placement runs (`0x492E10`): it has no group, or its group is
/// one world setup switched on (`race_barriers::setup_names`' hashes).
pub fn group_enabled(group: u32, enabled: &[u32]) -> bool {
    group == 0 || enabled.contains(&group)
}

/// One placement: where an emitter stands and what it emits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// `+0x0C`: the definition's name hash (`0x48BC00` finds it).
    pub definition: u32,
    /// `+0x10`: 0 off, 1 on, 2 dead, 3 not traced.
    pub state: u32,
    /// `+0x14`: the time left in the state.
    pub timer: f32,
    /// `+0x24`: a random seed.
    pub seed: u32,
    /// `+0x2A`: the section's number.
    pub section: u16,
    /// `+0x2C`: the scenery group that gates it, or 0.
    pub group: u32,
    /// `+0x40`: the emitter's matrix, by rows; its position is row 3.
    pub matrix: [[f32; 4]; 4],
}

impl Placement {
    /// One raw `0xD0`-byte record.
    pub fn parse(record: &[u8]) -> Option<Self> {
        if record.len() < PLACEMENT_BYTES {
            return None;
        }
        Some(Placement {
            definition: u32_at(record, 0x0C)?,
            state: u32_at(record, 0x10)?,
            timer: f32_at(record, 0x14)?,
            seed: u32_at(record, 0x24)?,
            section: u16_at(record, 0x2A)?,
            group: u32_at(record, 0x2C)?,
            matrix: std::array::from_fn(|row| {
                std::array::from_fn(|column| {
                    f32_at(record, 0x40 + row * 16 + column * 4).unwrap_or(0.0)
                })
            }),
        })
    }

    pub fn position(&self) -> [f32; 3] {
        [self.matrix[3][0], self.matrix[3][1], self.matrix[3][2]]
    }
}

/// Every placement record in a streamed record's bytes, raw and in order,
/// `PLACEMENT_BYTES` each: what the cook stores.
pub fn raw_placements(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    walk(bytes, 0, bytes.len(), &mut |id, start, end| {
        if id == PLACEMENTS_CHUNK {
            if let Some((first, count)) =
                table(&bytes[start..end], PLACEMENTS_VERSION, PLACEMENT_BYTES)
            {
                out.extend_from_slice(
                    &bytes[start + first..start + first + count * PLACEMENT_BYTES],
                );
            }
        }
    });
    out
}

/// The placements in what [`raw_placements`] returned.
pub fn placements(raw: &[u8]) -> Vec<Placement> {
    raw.chunks_exact(PLACEMENT_BYTES)
        .filter_map(Placement::parse)
        .collect()
}

/// A chunk body holding a versioned table: the payload is aligned, so it
/// is found by its version at `+8`, the count at `+0xC` and the records
/// from `+0x10`. Returns the first record's offset and the count.
fn table(body: &[u8], version: u32, stride: usize) -> Option<(usize, usize)> {
    (0..16).step_by(4).find_map(|pad| {
        if u32_at(body, pad + 8)? != version {
            return None;
        }
        let count = u32_at(body, pad + 0xC)? as usize;
        let first = pad + 0x10;
        (first + count * stride <= body.len()).then_some((first, count))
    })
}

/// A definition's name, texture and group out of `L4RA.BUN`, with its
/// raw record for the fields the emitter reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    /// `+0x08`: `bStringHash` of the name, case kept.
    pub name_hash: u32,
    /// `+0x0C`: the texture's hash.
    pub texture_hash: u32,
    /// `+0x10`: the effect group's hash.
    pub group_hash: u32,
    /// `+0x180`, `+0x1C0`, `+0x1F0`.
    pub name: String,
    pub texture_name: String,
    pub group_name: String,
    /// The whole `0x220` bytes.
    pub raw: Vec<u8>,
}

/// Every definition in `L4RA.BUN`.
pub fn parse_definitions(l4ra: &[u8]) -> Vec<Definition> {
    let mut out = Vec::new();
    walk(l4ra, 0, l4ra.len(), &mut |id, start, end| {
        if id != DEFINITIONS_CHUNK {
            return;
        }
        let body = &l4ra[start..end];
        let Some((first, count)) = table(body, DEFINITIONS_VERSION, DEFINITION_BYTES) else {
            return;
        };
        for index in 0..count {
            let record =
                &body[first + index * DEFINITION_BYTES..first + (index + 1) * DEFINITION_BYTES];
            let text = |from: usize, to: usize| {
                let field = &record[from..to];
                let end = field
                    .iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(field.len());
                String::from_utf8_lossy(&field[..end]).into_owned()
            };
            out.push(Definition {
                name_hash: u32_at(record, 0x08).unwrap_or(0),
                texture_hash: u32_at(record, 0x0C).unwrap_or(0),
                group_hash: u32_at(record, 0x10).unwrap_or(0),
                name: text(0x180, 0x1C0),
                texture_name: text(0x1C0, 0x1F0),
                group_name: text(0x1F0, 0x210),
                raw: record.to_vec(),
            });
        }
    });
    out
}

// ---------------------------------------------------------------------------
// The emitters and their particles: `0x491E50` emits, `0x492E10` moves and
// ages, `0x48BDF0` draws. Read in the original's code (2026-09-25); what is this
// runtime's own is said where it is.
// ---------------------------------------------------------------------------

/// `0x7F3944`: a particle's width and height as shares of its size, by the
/// definition's `+0x1F`.
const ASPECTS: [[f32; 2]; 3] = [[1.0, 1.0], [1.0, 0.5], [0.5, 1.0]];
/// `0x78D768`: the largest a particle may be on the screen, pixels.
const MAX_PIXELS: f32 = 512.0;
/// The emission interval's bounds (`0x78DA30`) and its value for a rate of
/// nothing (`0x784358`).
const LONGEST_INTERVAL: f32 = 240.0;
const IDLE_INTERVAL: f32 = 0.1;

/// Ours: the most particles one emitter keeps, and all of them together.
/// The original's pools (`0x82DA38`) are not read; the eight smelter stacks
/// alone would keep 480 at 15 a second for 4 s each. The car's own effects
/// take [`CAR_MAX_PER_EMITTER`]: the stock purge makes six particles a frame
/// at each hood nozzle (`tools/research-run46-51/SHOPS2.md` 2.4).
pub const MAX_PER_EMITTER: usize = 48;
pub const MAX_PARTICLES: usize = 640;
pub const CAR_MAX_PER_EMITTER: usize = 96;

/// A definition, decoded for the emitter.
#[derive(Clone, Debug, PartialEq)]
pub struct Emitter {
    pub name: String,
    pub texture_hash: u32,
    /// `+0x18`: 0 emits in every direction, otherwise within a cone.
    pub mode: u8,
    /// `+0x19`, `+0x1A`: log2 of the atlas's columns and rows.
    pub atlas_log2: [u8; 2],
    /// `+0x1B`: the atlas's frames a second, 0 for none: a frame lasts
    /// `ftol(1024 / fps)` of the particle's ticks (`dt x 1024`,
    /// `0x492FD3..0x492FF0`, `0x492E23`), wrapping (item 211's step 5).
    pub animated: bool,
    pub fps: u8,
    /// `+0x1D`: a particle's roll takes a random sign (`0x492B33..0x492B5B`).
    pub roll_sign: bool,
    /// `+0x4C` read as the roll's range at birth, degrees (`0x4920ED`,
    /// `0x492995`): uniform about 0.
    pub roll_range: f32,
    /// `+0x1C`: each particle starts on a random frame (`0x491E50`).
    pub random_frame: bool,
    /// `+0x1F`: an index into [`ASPECTS`].
    pub aspect: u8,
    /// `+0x20`: 0 faces the camera; 1 lies in the world's x-y plane, 2 in
    /// x-z and 3 in y-z (`0x48BDF0`'s second list).
    pub plane: u8,
    /// `+0x21`: born with the Particle System option off too (`0x492B8E`:
    /// with `g_ParticleSystemEnable` 0 a birth is skipped only where this
    /// is 0). The event markers' icons and rings and the shops' have it;
    /// smoke and the car's effects do not.
    pub always: bool,
    /// `+0x24`, `+0x28`: seconds a fired one runs (`0x48BC50`), and the
    /// share it varies by; 0 until it is stopped.
    pub duration: [f32; 2],
    /// `+0x34`, `+0x38`: particles a second, and the share it varies by.
    pub rate: [f32; 2],
    /// `+0x3C`, `+0x40`: seconds a particle lives, and its share.
    pub life: [f32; 2],
    /// `+0x44`, `+0x48`: metres a second at birth, and its share.
    pub speed: [f32; 2],
    /// `+0x4C`: the cone's width in degrees, for a mode other than 0.
    pub spread: f32,
    /// `+0x50`: mode 0's jitter, degrees: the frame's third row is turned
    /// about x, y and z by up to half of it each way (`0x491E50`).
    pub jitter: f32,
    /// `+0x54`, `+0x58`: how much of the carrier's velocity a particle
    /// takes, and the share it varies by; none with `+0x1E` set.
    pub push: [f32; 2],
    pub no_push: bool,
    /// `+0x10`: the effect group, what a car's effect list is built from
    /// (`0x48B8B0`).
    pub group_hash: u32,
    /// `+0x60`, `+0x70`: the birthplace's offset and the box it varies in,
    /// in the emitter's own frame.
    pub offset: [f32; 3],
    pub box_size: [f32; 3],
    /// `+0x80`: the emitter runs only within this of the camera.
    pub radius: f32,
    /// `+0x5C`: the car's attachment list a car effect is born at
    /// (`0x615CC0`, `0x638190`: 0 the origin, 2 the rear axle's middle;
    /// `collision_fx::attachment`).
    pub attachment: u32,
    /// `+0x84`, `+0x88`: gravity, down, and the quadratic drag.
    pub gravity: f32,
    pub drag: f32,
    /// `+0x100`, `+0x140`: `A t^3 + B t^2 + C t + D` in the particle's age
    /// as a share of its life, rows A to D: the colour's RGBA, 0 to 255, and
    /// the size's lane 0 in metres (`0x4881D0`).
    pub colour: [[f32; 4]; 4],
    pub size: [[f32; 4]; 4],
}

fn f32_or(raw: &[u8], at: usize) -> f32 {
    f32_at(raw, at)
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
}

impl Emitter {
    pub fn from_definition(definition: &Definition) -> Self {
        let raw = &definition.raw;
        let byte = |at: usize| raw.get(at).copied().unwrap_or(0);
        let rows = |at: usize| -> [[f32; 4]; 4] {
            std::array::from_fn(|row| {
                std::array::from_fn(|lane| f32_or(raw, at + row * 16 + lane * 4))
            })
        };
        Emitter {
            name: definition.name.clone(),
            texture_hash: definition.texture_hash,
            mode: byte(0x18),
            atlas_log2: [byte(0x19).min(4), byte(0x1A).min(4)],
            animated: byte(0x1B) != 0,
            fps: byte(0x1B),
            roll_sign: byte(0x1D) != 0,
            roll_range: f32_or(raw, 0x4C),
            random_frame: byte(0x1C) != 0,
            aspect: byte(0x1F).min(2),
            plane: byte(0x20) & 0x0F,
            always: byte(0x21) != 0,
            duration: [f32_or(raw, 0x24), f32_or(raw, 0x28)],
            rate: [f32_or(raw, 0x34), f32_or(raw, 0x38)],
            life: [f32_or(raw, 0x3C), f32_or(raw, 0x40)],
            speed: [f32_or(raw, 0x44), f32_or(raw, 0x48)],
            spread: f32_or(raw, 0x4C),
            jitter: f32_or(raw, 0x50),
            push: [f32_or(raw, 0x54), f32_or(raw, 0x58)],
            no_push: byte(0x1E) != 0,
            group_hash: definition.group_hash,
            offset: std::array::from_fn(|axis| f32_or(raw, 0x60 + axis * 4)),
            box_size: std::array::from_fn(|axis| f32_or(raw, 0x70 + axis * 4)),
            radius: f32_or(raw, 0x80),
            attachment: u32_at(raw, 0x5C).unwrap_or(0),
            gravity: f32_or(raw, 0x84),
            drag: f32_or(raw, 0x88),
            colour: rows(0x100),
            size: rows(0x140),
        }
    }

    /// A copy whose colour keys are moved by `shift` (`0x48B920`): the
    /// cubic read at the key times 0, 1/3, 2/3 and 1, each key's RGB moved
    /// through `shift` and its alpha kept, and the cubic fitted through the
    /// moved keys again (`0x487940`).
    pub fn recoloured(&self, shift: impl Fn([f32; 3]) -> [f32; 3]) -> Emitter {
        let times = [0.0f32, 1.0 / 3.0, 2.0 / 3.0, 1.0];
        let keys = times.map(|t| {
            let [r, g, b, a] = cubic(&self.colour, t);
            let [r, g, b] = shift([r, g, b]);
            [r, g, b, a]
        });
        let mut colour = [[0.0f32; 4]; 4];
        for lane in 0..4 {
            let [a, b, c, d] = fit_cubic(times, keys.map(|key| key[lane]));
            colour[0][lane] = a;
            colour[1][lane] = b;
            colour[2][lane] = c;
            colour[3][lane] = d;
        }
        Emitter {
            colour,
            ..self.clone()
        }
    }

    /// The colour at `t`, RGBA each held to 0..255.
    pub fn colour_at(&self, t: f32) -> [f32; 4] {
        cubic(&self.colour, t).map(|value| value.clamp(0.0, 255.0))
    }

    /// The size at `t`, metres across.
    pub fn size_at(&self, t: f32) -> f32 {
        cubic(&self.size, t)[0].max(0.0)
    }

    fn frames(&self) -> u32 {
        1 << (self.atlas_log2[0] + self.atlas_log2[1])
    }
}

/// A glowing tube from `start` to `end` as the neon draws one (`0x60D7F0`):
/// a band `half_width` either side of the line, turned to the eye, the
/// texture's middle column across it so its glow falls off to both edges.
/// `None` behind the eye.
pub fn tube_quad(
    start: [f32; 3],
    end: [f32; 3],
    half_width: f32,
    eye: [f32; 3],
    forward: [f32; 3],
    colour: [u8; 4],
    texture: u32,
) -> Option<EffectQuad> {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let mid: [f32; 3] = std::array::from_fn(|axis| (start[axis] + end[axis]) * 0.5);
    let depth = (0..3)
        .map(|axis| (mid[axis] - eye[axis]) * forward[axis])
        .sum::<f32>();
    if depth <= 0.0 {
        return None;
    }
    let (along, view) = (sub(end, start), sub(eye, mid));
    let across = [
        along[1] * view[2] - along[2] * view[1],
        along[2] * view[0] - along[0] * view[2],
        along[0] * view[1] - along[1] * view[0],
    ];
    let length = (across[0] * across[0] + across[1] * across[1] + across[2] * across[2]).sqrt();
    if !(length > 1e-6) {
        return None;
    }
    let w = across.map(|value| value / length * half_width);
    let offset = |p: [f32; 3], sign: f32| std::array::from_fn(|axis| p[axis] + sign * w[axis]);
    Some(EffectQuad {
        corners: [
            offset(start, 1.0),
            offset(end, 1.0),
            offset(end, -1.0),
            offset(start, -1.0),
        ],
        uv: [0.5, 0.0, 0.5, 1.0],
        colour,
        texture,
        depth,
    })
}

/// The cubic `a t^3 + b t^2 + c t + d` through four points (Lagrange's form
/// expanded).
fn fit_cubic(t: [f32; 4], y: [f32; 4]) -> [f32; 4] {
    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let others: Vec<f32> = (0..4).filter(|&j| j != i).map(|j| t[j]).collect();
        let denominator: f32 = others.iter().map(|&tj| t[i] - tj).product();
        let (p, q, r) = (others[0], others[1], others[2]);
        // (t - p)(t - q)(t - r) = t^3 - (p+q+r) t^2 + (pq+pr+qr) t - pqr
        let scale = y[i] / denominator;
        out[0] += scale;
        out[1] -= scale * (p + q + r);
        out[2] += scale * (p * q + p * r + q * r);
        out[3] -= scale * p * q * r;
    }
    out
}

/// `0x4881D0`, as the x87 runs it (`tools/research-next/n31_vectors.py`,
/// every float bit of the 28 marker emitters' cubics): `t` squared kept
/// wide and its cube stored to a float; lane 0 sums `(t^2 B + t C) + t^3 A
/// + D`, lanes 1 to 3 `(t^2 B + t^3 A) + t C + D`, each rounded to a float
/// at the end. Rows A to D are the `t^3`, `t^2`, `t` and constant terms.
pub fn cubic(rows: &[[f32; 4]; 4], t: f32) -> [f32; 4] {
    let t = f64::from(t);
    let square = t * t;
    let cube = f64::from((square * t) as f32);
    std::array::from_fn(|lane| {
        let [a, b, c, d] =
            [rows[0][lane], rows[1][lane], rows[2][lane], rows[3][lane]].map(f64::from);
        let sum = if lane == 0 {
            (square * b + t * c) + cube * a + d
        } else {
            (square * b + cube * a) + t * c + d
        };
        sum as f32
    })
}

/// The original's generator, a xorshift (`0x491E50`, and `0x7F3940` for a
/// placement with no seed), on a share 0 to 1 the way it scales one
/// (`& 0x7FFFFFFF` times `0x78D864`).
#[derive(Clone, Copy, Debug)]
struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 17;
        x ^= x >> 13;
        x ^= x << 5;
        self.0 = x;
        (x & 0x7FFF_FFFF) as f32 * 4.656_613e-10
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub age: f32,
    pub life: f32,
    pub frame: u32,
    /// Its roll at birth in 65536ths of a turn, bit 0 the sign the roll
    /// curve turns it by (`0x492B33..0x492B5B`).
    pub roll: i32,
}

/// One running placement.
#[derive(Clone, Debug)]
struct Live {
    emitter: usize,
    matrix: [[f32; 4]; 4],
    /// Seconds until the next particle.
    next_in: f32,
    random: Random,
    particles: Vec<Particle>,
    /// Seen this step; one no longer in range emits nothing, and goes once
    /// its particles have.
    in_range: bool,
}

/// Every running placement's particles.
#[derive(Clone, Debug)]
pub struct Effects {
    emitters: Vec<Emitter>,
    live: std::collections::HashMap<(usize, usize), Live>,
    /// The caps, [`MAX_PER_EMITTER`] and [`MAX_PARTICLES`] unless set.
    per_emitter: usize,
    total: usize,
    /// The share of its life a particle is kept for, and of the caps, 1 the
    /// original's (`frame_hold`, ours: a sagging frame rate keeps the smoke
    /// shorter and thinner before it goes).
    retention: f32,
    /// The groups world setup switched on, by hash: `FREE_ROAM` unless set.
    groups: Vec<u32>,
    /// `g_ParticleSystemEnable` (`0x870CEC`), Display > Particle System.
    particle_system: bool,
    /// Emitters held only by the whole pool ([`Effects::pool`]).
    pooled: Vec<usize>,
}

impl Default for Effects {
    fn default() -> Self {
        Self::new(&[])
    }
}

/// One particle as a quad: its four corners in the world, the atlas
/// frame's UVs, its colour and alpha, and its texture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectQuad {
    pub corners: [[f32; 3]; 4],
    pub uv: [f32; 4],
    pub colour: [u8; 4],
    pub texture: u32,
    /// The view distance, for the order they are drawn in.
    pub depth: f32,
}

impl Effects {
    pub fn new(definitions: &[Definition]) -> Self {
        Effects {
            emitters: definitions.iter().map(Emitter::from_definition).collect(),
            live: Default::default(),
            per_emitter: MAX_PER_EMITTER,
            total: MAX_PARTICLES,
            retention: 1.0,
            groups: vec![GROUP_FREE_ROAM],
            particle_system: true,
            pooled: Vec::new(),
        }
    }

    /// Display > Particle System (`g_ParticleSystemEnable`, `0x870CEC`):
    /// off, a birth is skipped unless its definition's `+0x21` is set
    /// (`0x492B83..0x492BB2`, beside the pool's full test `0x43CD10`). The
    /// rate's clock runs on, and particles already born live out their
    /// life and are drawn: nothing is cleared.
    pub fn set_particle_system(&mut self, on: bool) {
        self.particle_system = on;
    }

    /// The groups world setup switched on (`race_barriers::setup_names`), by
    /// hash: a shop's placements carry `FREE_ROAM` or a stage-0 copy, and a
    /// race switches on neither.
    pub fn set_groups(&mut self, groups: Vec<u32>) {
        self.groups = groups;
    }

    /// Keeps each particle for `share` of its life from the next step on,
    /// its colour and size still running over the whole of it, so the
    /// oldest, largest and faintest go first, and holds the caps to the same
    /// share, so an emitter at its cap thins too (ours, `frame_hold`).
    ///
    /// Only what Particle System Off would stop (`+0x21` 0, the smoke and
    /// the car's effects): an emitter born either way, the shops' and the
    /// markers' icons and rings, keeps its whole life and caps
    /// (2026-11-11, on the markers: race holograms are not culled either;
    /// 2026-12-03, the shops' ring on the ground not seen in a while).
    pub fn set_retention(&mut self, share: f32) {
        self.retention = share.clamp(0.0, 1.0);
    }

    /// The caps at the retention's share.
    fn caps(&self) -> (usize, usize) {
        let share = |cap: usize| (cap as f32 * self.retention).ceil() as usize;
        (share(self.per_emitter), share(self.total))
    }

    /// Other caps (ours), for the car's own effects.
    pub fn with_caps(mut self, per_emitter: usize, total: usize) -> Self {
        self.per_emitter = per_emitter;
        self.total = total;
        self
    }

    /// `emitter` held only by the whole pool, as every emitter is in the
    /// original: its particles come from one pool of 1,000
    /// (`AcidParticleSlotPool`, `0x488730`; 300 at its low setting), the
    /// pool's full test (`0x43CD10`) the only gate, so no one emitter is
    /// capped. Ours keeps [`MAX_PER_EMITTER`]'s caps for the rest; the
    /// collision effects take this, since a scrape refused at 96 sparks came
    /// in pulses (item 211, the Author's test 11 in run 0381: "barely
    /// visible").
    pub fn pool(&mut self, emitter: usize) {
        if !self.pooled.contains(&emitter) {
            self.pooled.push(emitter);
        }
    }

    /// Another emitter, a recoloured copy (a purge part's): its index.
    pub fn add_emitter(&mut self, emitter: Emitter) -> usize {
        self.emitters.push(emitter);
        self.emitters.len() - 1
    }

    pub fn emitter(&self, index: usize) -> Option<&Emitter> {
        self.emitters.get(index)
    }

    /// The emitters a car's effect is made of, with each one's frame: every
    /// template whose definition's group is `group` (`0x48B8B0`), the frame
    /// its matrix (`0x48B830`). `templates` name their definitions by hash,
    /// `definitions` finds each one's emitter.
    pub fn group(
        &self,
        templates: &[Placement],
        definitions: &std::collections::HashMap<u32, usize>,
        group: u32,
    ) -> Vec<(usize, [[f32; 4]; 4])> {
        templates
            .iter()
            .filter_map(|template| {
                let &index = definitions.get(&template.definition)?;
                (self.emitters.get(index)?.group_hash == group).then_some((index, template.matrix))
            })
            .collect()
    }

    /// The textures the emitters draw with.
    pub fn textures(&self) -> Vec<u32> {
        let mut hashes = self
            .emitters
            .iter()
            .map(|emitter| emitter.texture_hash)
            .collect::<Vec<_>>();
        hashes.sort_unstable();
        hashes.dedup();
        hashes
    }

    pub fn particle_count(&self) -> usize {
        self.live.values().map(|live| live.particles.len()).sum()
    }

    /// Every particle let go, the emitters kept: a replay snapshot's
    /// restore drains the particle owner rather than keep its particles
    /// (`0x5FF890`: `0x8357E0` through `0x491E10`, `0x491C50`); they come
    /// again as the emitters run.
    pub fn clear_particles(&mut self) {
        for live in self.live.values_mut() {
            live.particles.clear();
        }
    }

    /// Frees the running emitter kept under `key` with its particles, as
    /// a freed emitter clone goes (`0x602220`: `0x494690`, `0x48BD70`,
    /// then the clone's memory; inferred that its particles go with it).
    pub fn release(&mut self, key: (usize, usize)) {
        self.live.remove(&key);
    }

    /// Every emitter of the effect group `group_hash` (a surface's tyre
    /// effects, `car_surface`).
    pub fn emitters_in_group(&self, group_hash: u32) -> Vec<usize> {
        (0..self.emitters.len())
            .filter(|&index| self.emitters[index].group_hash == group_hash)
            .collect()
    }

    /// The index of the emitter built from the definition named `name_hash`.
    pub fn emitter_named(&self, name: &str) -> Option<usize> {
        self.emitters
            .iter()
            .position(|emitter| emitter.name == name)
    }

    /// `count` particles of emitter `emitter` at once, from `matrix`, kept
    /// under `key`: the car's effects (`0x615CC0` hands `0x491E50` minus the
    /// intensity for its time, which emits at once), pushed by `carrier`,
    /// the car's velocity (`0x615CC0` sets the emitter's to it).
    /// [`Self::step`] ages them with the rest.
    pub fn emit_at(
        &mut self,
        key: (usize, usize),
        emitter: usize,
        matrix: [[f32; 4]; 4],
        count: usize,
        carrier: [f32; 3],
    ) {
        let Some(definition) = self.emitters.get(emitter) else {
            return;
        };
        let (per_emitter, cap) = if definition.always {
            (self.per_emitter, self.total)
        } else if self.pooled.contains(&emitter) {
            let (_, total) = self.caps();
            (total, total)
        } else {
            self.caps()
        };
        let mut total = self.particle_count();
        let live = self.live.entry(key).or_insert_with(|| Live {
            emitter,
            matrix,
            next_in: 0.0,
            random: Random(0x2545_F491 ^ (key.0 as u32).wrapping_mul(2_654_435_761) ^ key.1 as u32),
            particles: Vec::new(),
            in_range: true,
        });
        live.matrix = matrix;
        live.in_range = true;
        if !self.particle_system && !definition.always {
            return;
        }
        for _ in 0..count {
            if live.particles.len() >= per_emitter || total >= cap {
                break;
            }
            live.particles
                .push(emit(definition, &live.matrix, &mut live.random, carrier));
            total += 1;
        }
    }

    /// One step of `dt` seconds with the camera at `eye`. `placements` are
    /// the resident ones, each keyed by its record and index so it keeps its
    /// particles from step to step; `definitions` finds each one's emitter.
    pub fn step<'a>(
        &mut self,
        dt: f32,
        eye: [f32; 3],
        placements: impl Iterator<Item = ((usize, usize), &'a Placement)>,
        definitions: &std::collections::HashMap<u32, usize>,
    ) {
        let dt = dt.clamp(0.0, 0.1);
        let (per_emitter, cap) = self.caps();
        for live in self.live.values_mut() {
            live.in_range = false;
        }
        let mut total = self.particle_count();
        for (key, placement) in placements {
            // `0x492E10` runs an emitter whose group is enabled and whose
            // state is on (1); `0x491E50` only within its radius of a view.
            if placement.state != 1 || !group_enabled(placement.group, &self.groups) {
                continue;
            }
            let Some(&emitter_index) = definitions.get(&placement.definition) else {
                continue;
            };
            let emitter = &self.emitters[emitter_index];
            let [x, y, z] = placement.position();
            let distance =
                ((x - eye[0]).powi(2) + (y - eye[1]).powi(2) + (z - eye[2]).powi(2)).sqrt();
            if !(distance < emitter.radius) {
                continue;
            }
            let live = self.live.entry(key).or_insert_with(|| Live {
                emitter: emitter_index,
                matrix: placement.matrix,
                next_in: 0.0,
                random: Random(if placement.seed != 0 {
                    placement.seed
                } else {
                    0x2545_F491 ^ (key.0 as u32).wrapping_mul(2_654_435_761) ^ key.1 as u32
                }),
                particles: Vec::new(),
                in_range: true,
            });
            live.in_range = true;
            // `0x491E50`: particles at the rate while the step's time lasts,
            // the remainder carried to the next.
            let (per_emitter, cap) = if emitter.always {
                (self.per_emitter, self.total)
            } else {
                (per_emitter, cap)
            };
            let mut budget = dt;
            while live.next_in <= budget {
                budget -= live.next_in;
                if live.particles.len() < per_emitter
                    && total < cap
                    && (self.particle_system || emitter.always)
                {
                    live.particles
                        .push(emit(emitter, &live.matrix, &mut live.random, [0.0; 3]));
                    total += 1;
                }
                let varied =
                    emitter.rate[0] - live.random.next() * emitter.rate[0] * emitter.rate[1];
                live.next_in = if varied > 0.0 {
                    (1.0 / varied).clamp(0.0, LONGEST_INTERVAL)
                } else {
                    IDLE_INTERVAL
                };
                if live.next_in <= 0.0 {
                    break;
                }
            }
            live.next_in -= budget;
        }
        // `0x492E10`: age, and move under gravity and a quadratic drag.
        let retention = self.retention;
        for live in self.live.values_mut() {
            let emitter = &self.emitters[live.emitter];
            let retention = if emitter.always { 1.0 } else { retention };
            live.particles.retain_mut(|particle| {
                particle.age += dt;
                if particle.age >= particle.life * retention {
                    return false;
                }
                let mut acceleration = particle
                    .velocity
                    .map(|v| -v.signum() * v * v * emitter.drag);
                acceleration[2] -= emitter.gravity;
                for axis in 0..3 {
                    particle.position[axis] +=
                        (particle.velocity[axis] + acceleration[axis] * dt) * dt;
                    particle.velocity[axis] += acceleration[axis] * dt;
                }
                true
            });
        }
        self.live
            .retain(|_, live| live.in_range || !live.particles.is_empty());
    }

    /// Every particle as a quad for a camera at `eye` looking along
    /// `forward` with `right` and `up`: `0x48BDF0`.
    pub fn quads(
        &self,
        eye: [f32; 3],
        right: [f32; 3],
        up: [f32; 3],
        forward: [f32; 3],
        pixel_scale: f32,
    ) -> Vec<EffectQuad> {
        let mut out = Vec::with_capacity(self.particle_count());
        for live in self.live.values() {
            let emitter = &self.emitters[live.emitter];
            let columns = 1u32 << emitter.atlas_log2[0];
            let [du, dv] = [
                1.0 / columns as f32,
                1.0 / (1u32 << emitter.atlas_log2[1]) as f32,
            ];
            let aspect = ASPECTS[usize::from(emitter.aspect)];
            let (axis_a, axis_b) = match emitter.plane {
                1 => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                2 => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                3 => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
                _ => (right, up),
            };
            for particle in &live.particles {
                let t = (particle.age / particle.life).clamp(0.0, 1.0);
                let colour = emitter.colour_at(t);
                if colour[3] < 0.5 {
                    continue;
                }
                let depth = (0..3)
                    .map(|axis| (particle.position[axis] - eye[axis]) * forward[axis])
                    .sum::<f32>();
                // `0x48BDF0` submits a particle at any depth and leaves it to
                // the clip, skipping only the clamp at 0 or less: a flat one
                // centred behind the eye can reach in front of it, a
                // billboard there is wholly behind.
                if depth <= 0.0 && emitter.plane == 0 {
                    continue;
                }
                // Held to 512 pixels on the screen at the view's scale.
                let mut size = emitter.size_at(t);
                if depth > 0.0 && size / depth * pixel_scale > MAX_PIXELS {
                    size = depth / pixel_scale * MAX_PIXELS;
                }
                let half = [size * aspect[0] * 0.5, size * aspect[1] * 0.5];
                if !(half[0] > 0.0 && half[1] > 0.0) {
                    continue;
                }
                // Its roll (`0x48C50C..0x48C51E`): the birth's, less or more
                // the size's lane 1 at `t` (the roll curve, 65536ths) by bit
                // 0, turning the quad's two axes.
                let curve = cubic(&emitter.size, t)[1] as i32;
                let turn = if particle.roll & 1 != 0 {
                    (particle.roll & !1) - curve
                } else {
                    particle.roll + curve
                };
                let (axis_a, axis_b) = if turn & 0xFFFE == 0 {
                    (axis_a, axis_b)
                } else {
                    let angle = (turn & 0xFFFF) as f32 * (std::f32::consts::TAU / 65_536.0);
                    let (sin, cos) = angle.sin_cos();
                    (
                        std::array::from_fn::<f32, 3, _>(|axis| {
                            axis_a[axis] * cos + axis_b[axis] * sin
                        }),
                        std::array::from_fn::<f32, 3, _>(|axis| {
                            axis_b[axis] * cos - axis_a[axis] * sin
                        }),
                    )
                };
                let corner = |a: f32, b: f32| {
                    std::array::from_fn(|axis| {
                        particle.position[axis]
                            + axis_a[axis] * a * half[0]
                            + axis_b[axis] * b * half[1]
                    })
                };
                let frame = particle_frame(emitter, particle);
                let u0 = (frame % columns) as f32 * du;
                let v0 = (frame / columns) as f32 * dv;
                out.push(EffectQuad {
                    corners: [
                        corner(-1.0, 1.0),
                        corner(1.0, 1.0),
                        corner(1.0, -1.0),
                        corner(-1.0, -1.0),
                    ],
                    uv: [u0, v0, u0 + du, v0 + dv],
                    colour: colour.map(|value| (value + 0.5) as u8),
                    texture: emitter.texture_hash,
                    depth,
                });
            }
        }
        out
    }
}

/// The quads at `own` kept in their order and the rest let go: a shop's
/// view, which is the set and the car, keeps the car's of the frame's.
pub fn keep<T>(quads: &mut Vec<T>, own: std::ops::Range<usize>) {
    quads.truncate(own.end);
    quads.drain(..own.start.min(quads.len()));
}

/// The atlas frame a particle shows (`0x492FD3..0x492FF0`): its birth's,
/// on one every `ftol(1024 / fps)` of its ticks (`age x 1024`), wrapping;
/// still with no frame rate.
pub fn particle_frame(emitter: &Emitter, particle: &Particle) -> u32 {
    let frames = emitter.frames();
    if emitter.fps == 0 {
        return particle.frame % frames;
    }
    let per_frame = ((1024.0 / f32::from(emitter.fps)) as u32).max(1);
    let ticks = (particle.age.max(0.0) * 1024.0) as u32;
    (particle.frame + ticks / per_frame) % frames
}

/// `0x491E50`'s particle: born in the emitter's box, moving at its speed
/// along the emitter's third row turned by the jitter for mode 0
/// (`0x5BACF0`, `0x5BADA0`, `0x5BAE60`: about x, y and z, each uniform over
/// the jitter centred on 0; `tools/research-run46-51/SHOPS2.md` 2.4), or
/// within the cone about it otherwise, whose sampling is ours; pushed by
/// the carrier's velocity unless `+0x1E` is set; on a random frame when the
/// atlas asks for one.
fn emit(
    emitter: &Emitter,
    matrix: &[[f32; 4]; 4],
    random: &mut Random,
    carrier: [f32; 3],
) -> Particle {
    let local: [f32; 3] = std::array::from_fn(|axis| {
        emitter.offset[axis] + (random.next() - 0.5) * emitter.box_size[axis]
    });
    let position = std::array::from_fn(|axis| {
        matrix[0][axis] * local[0]
            + matrix[1][axis] * local[1]
            + matrix[2][axis] * local[2]
            + matrix[3][axis]
    });
    let speed = emitter.speed[0] - random.next() * emitter.speed[0] * emitter.speed[1];
    let local_direction = if emitter.mode == 0 {
        let mut angle = || (random.next() * emitter.jitter - emitter.jitter * 0.5).to_radians();
        let (a, b, c) = (angle(), angle(), angle());
        // (0, 0, 1) about x by a, then y by b, then z by c.
        let v = [0.0, -a.sin(), a.cos()];
        let v = [
            v[0] * b.cos() + v[2] * b.sin(),
            v[1],
            -v[0] * b.sin() + v[2] * b.cos(),
        ];
        [
            v[0] * c.cos() - v[1] * c.sin(),
            v[0] * c.sin() + v[1] * c.cos(),
            v[2],
        ]
    } else {
        let half_angle = (emitter.spread * 0.5).clamp(0.0, 180.0).to_radians();
        let cos_theta = 1.0 - random.next() * (1.0 - half_angle.cos());
        let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
        let phi = random.next() * std::f32::consts::TAU;
        [sin_theta * phi.cos(), sin_theta * phi.sin(), cos_theta]
    };
    let direction: [f32; 3] = std::array::from_fn(|axis| {
        matrix[0][axis] * local_direction[0]
            + matrix[1][axis] * local_direction[1]
            + matrix[2][axis] * local_direction[2]
    });
    let life = emitter.life[0] - random.next() * emitter.life[0] * emitter.life[1];
    let frame = if emitter.random_frame {
        (random.next() * emitter.frames() as f32) as u32 % emitter.frames()
    } else {
        0
    };
    // `+0x4C` degrees in 65536ths (x 182.044), about 0 (`0x492995`), even;
    // bit 0 a random sign where `+0x1D` asks (`0x492B33..0x492B5B`).
    let range = emitter.roll_range * 182.044;
    let mut roll = ((random.next() * range - range * 0.5) as i32) & 0xFFFE;
    if emitter.roll_sign && random.next() < 0.5 {
        roll |= 1;
    }
    let push = if emitter.no_push {
        0.0
    } else {
        (emitter.push[0] - random.next() * emitter.push[0] * emitter.push[1]).clamp(0.0, 1.0)
    };
    Particle {
        position,
        velocity: std::array::from_fn(|axis| direction[axis] * speed + carrier[axis] * push),
        age: 0.0,
        life: life.max(0.01),
        frame,
        roll,
    }
}

/// An effect's frame on the car, in the world (`0x615CC0`): the template's
/// rotation, its y column negated when the seat is flagged to mirror, at
/// `seat` in the car's frame, carried by the car's rows `car` (forward,
/// left, up, position).
pub fn seat_frame(
    template: &[[f32; 4]; 4],
    seat: [f32; 3],
    mirror: bool,
    car: &[[f32; 4]; 4],
) -> [[f32; 4]; 4] {
    let flip = if mirror { -1.0 } else { 1.0 };
    let axis = |row: usize| -> [f32; 4] {
        let local = [template[row][0], template[row][1] * flip, template[row][2]];
        let mut out = [0.0; 4];
        for k in 0..3 {
            for (lane, value) in out.iter_mut().enumerate().take(3) {
                *value += local[k] * car[k][lane];
            }
        }
        out
    };
    let mut position = [car[3][0], car[3][1], car[3][2], 1.0];
    for k in 0..3 {
        for (lane, value) in position.iter_mut().enumerate().take(3) {
            *value += seat[k] * car[k][lane];
        }
    }
    [axis(0), axis(1), axis(2), position]
}

fn walk(data: &[u8], start: usize, end: usize, visit: &mut dyn FnMut(u32, usize, usize)) {
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (u32_at(data, at), u32_at(data, at + 4)) else {
            return;
        };
        let size = size as usize;
        if size > end - at - 8 {
            return;
        }
        visit(id, at + 8, at + 8 + size);
        if id & 0x8000_0000 != 0 {
            walk(data, at + 8, at + 8 + size, visit);
        }
        at += 8 + size;
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32_at(data: &[u8], at: usize) -> Option<f32> {
    u32_at(data, at).map(f32::from_bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shop's view (item 74): the world's quads before the car's and the
    /// racers' after them go, the car's stay; a cover keeps none.
    #[test]
    fn a_shop_keeps_the_cars_own_quads() {
        let mut quads = vec!["icon", "ring", "purge", "tube", "halo", "racer"];
        keep(&mut quads, 2..5);
        assert_eq!(quads, ["purge", "tube", "halo"]);
        keep(&mut quads, 0..0);
        assert!(quads.is_empty());
        keep(&mut quads, 3..5);
        assert!(quads.is_empty());
    }

    /// Item 211's step 5: an atlas's frames at `+0x1B` a second, wrapping
    /// (`0x492FD3..0x492FF0`), not one pass over the life.
    #[test]
    fn the_frames_run_at_the_definitions_rate() {
        let definition = Definition {
            name_hash: 0,
            texture_hash: 0,
            group_hash: 0,
            name: "test".to_string(),
            texture_name: String::new(),
            group_name: String::new(),
            raw: {
                let mut raw = vec![0u8; 0x220];
                raw[0x19] = 2;
                raw[0x1A] = 1;
                raw[0x1B] = 22;
                raw
            },
        };
        let emitter = Emitter::from_definition(&definition);
        assert_eq!((emitter.fps, emitter.frames()), (22, 8));
        let at = |age: f32| {
            particle_frame(
                &emitter,
                &Particle {
                    position: [0.0; 3],
                    velocity: [0.0; 3],
                    age,
                    life: 0.5,
                    frame: 0,
                    roll: 0,
                },
            )
        };
        // 1024 / 22 is 46 ticks a frame.
        assert_eq!(at(0.0), 0);
        assert_eq!(at(45.0 / 1024.0), 0);
        assert_eq!(at(46.5 / 1024.0), 1);
        assert_eq!(at(8.0 * 46.0 / 1024.0 + 0.0001), 0);
    }

    /// A tube along x seen from above lies across y, `half_width` each way,
    /// and one behind the eye is not drawn.
    #[test]
    fn a_tube_turns_to_the_eye() {
        let quad = tube_quad(
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            0.045,
            [1.0, 0.0, 10.0],
            [0.0, 0.0, -1.0],
            [255, 0, 0, 128],
            7,
        )
        .expect("in front of the eye");
        let [a, b, c, d] = quad.corners;
        assert!((a[1].abs() - 0.045).abs() < 1e-5 && a[2].abs() < 1e-6);
        assert!(
            (a[1] + d[1]).abs() < 1e-6 && (b[0] - 2.0).abs() < 1e-6 && (c[1] - d[1]).abs() < 1e-6
        );
        assert!((quad.depth - 10.0).abs() < 1e-5);
        assert!(tube_quad(
            [0.0; 3],
            [2.0, 0.0, 0.0],
            0.045,
            [1.0, 0.0, 10.0],
            [0.0, 0.0, 1.0],
            [255; 4],
            7
        )
        .is_none());
    }

    /// A recolour through four keys lands on them: nothing moved leaves the
    /// cubic as it was, and a move of every key comes out at each key time.
    #[test]
    fn a_recolour_refits_through_the_moved_keys() {
        let raw = vec![0u8; 0x220];
        let definition = Definition {
            name_hash: 0,
            texture_hash: 0,
            group_hash: 0,
            name: "test".to_string(),
            texture_name: String::new(),
            group_name: String::new(),
            raw,
        };
        let mut emitter = Emitter::from_definition(&definition);
        emitter.colour = [
            [3.0, -2.0, 1.0, 0.0],
            [-6.0, 4.0, 2.0, 5.0],
            [10.0, 1.0, -3.0, 2.0],
            [130.0, 130.0, 135.0, 40.0],
        ];
        let same = emitter.recoloured(|rgb| rgb);
        for t in [0.0, 0.25, 0.5, 1.0] {
            let (a, b) = (emitter.colour_at(t), same.colour_at(t));
            assert!(
                a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3),
                "{a:?} {b:?}"
            );
        }
        let brighter = emitter.recoloured(|[r, g, b]| [r + 10.0, g + 10.0, b + 10.0]);
        for t in [0.0f32, 1.0 / 3.0, 2.0 / 3.0, 1.0] {
            let (a, b) = (emitter.colour_at(t), brighter.colour_at(t));
            assert!((b[0] - a[0] - 10.0).abs() < 1e-2 && (b[3] - a[3]).abs() < 1e-3);
        }
    }

    fn read(name: &str) -> Option<Vec<u8>> {
        [format!("../nfsu2/TRACKS/{name}")]
            .iter()
            .find_map(|path| std::fs::read(path).ok())
    }

    fn emitters() -> Option<(Vec<Definition>, Vec<Placement>)> {
        let (l4ra, stream) = (read("L4RA.BUN")?, read("STREAML4RA.BUN")?);
        Some((
            parse_definitions(&l4ra),
            placements(&raw_placements(&stream)),
        ))
    }

    /// The car lot's icon: its cubics give back the authored keys, alpha
    /// 0 to 125 and back and size 15 m to nothing over its one second, and
    /// it faces the camera at half its width in height.
    #[test]
    fn the_icon_fades_in_and_shrinks_into_focus() {
        let Some((definitions, _)) = emitters() else {
            return;
        };
        let icon = definitions
            .iter()
            .find(|definition| definition.name == "XEE_Event_CARLOT_IconA_01")
            .map(Emitter::from_definition)
            .expect("the car lot's icon");
        assert!(icon.colour_at(0.0)[3] < 1.0);
        assert!(icon.colour_at(1.0)[3] < 1.0);
        let peak = (0..=20)
            .map(|step| icon.colour_at(step as f32 / 20.0)[3])
            .fold(0.0f32, f32::max);
        assert!((115.0..135.0).contains(&peak), "{peak}");
        assert!((icon.size_at(0.0) - 15.0).abs() < 0.01);
        assert!(icon.size_at(1.0) < 0.1);
        assert_eq!((icon.plane, icon.aspect), (0, 1));
        assert_eq!(icon.rate, [2.0, 0.0]);
        let ring = definitions
            .iter()
            .find(|definition| definition.name == "XEE_Event_CARLOT_RingA_01")
            .map(Emitter::from_definition)
            .unwrap();
        assert_eq!(ring.plane, 1, "the ring lies on the ground");
        assert!(ring.random_frame && ring.atlas_log2 == [1, 1]);
    }

    /// Near the garage the icon, ring and smokes run at their rates and lie
    /// the way their definitions say; far off nothing runs.
    #[test]
    fn the_garage_emits_near_and_stays_dark_far_off() {
        let Some((definitions, placed)) = emitters() else {
            return;
        };
        let index = definitions
            .iter()
            .enumerate()
            .map(|(index, definition)| (definition.name_hash, index))
            .collect::<std::collections::HashMap<_, _>>();
        let mut effects = Effects::new(&definitions);
        let keyed = || placed.iter().enumerate().map(|(i, p)| ((0usize, i), p));
        let far = [5000.0, 5000.0, 0.0];
        effects.step(0.05, far, keyed(), &index);
        assert_eq!(effects.particle_count(), 0);
        let garage = [650.0, -100.0, 16.0];
        for _ in 0..40 {
            effects.step(0.05, garage, keyed(), &index);
        }
        assert!(
            effects.particle_count() > 10,
            "{}",
            effects.particle_count()
        );
        let quads = effects.quads(
            garage,
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0],
            500.0,
        );
        assert!(!quads.is_empty());
        for quad in &quads {
            assert!(quad.colour[3] > 0);
            assert!(quad.uv[0] < quad.uv[2] && quad.uv[1] < quad.uv[3]);
        }
        // Walked away, the particles live out their lives and go.
        for _ in 0..120 {
            effects.step(0.05, far, keyed(), &index);
        }
        assert_eq!(effects.particle_count(), 0);
    }

    /// The car's effects out of `GLOBALB.BUN` (`SHOPS2.md` 2.2 to 2.4): the
    /// stock purge's hood jet leaves within a few degrees of its template's
    /// third row and rides with the car; the flame goes straight back and is
    /// left behind; one frame's count is `1 + rate`.
    #[test]
    fn the_damage_engine_and_radiator_groups_are_empty() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let groups: Vec<u32> = parse_definitions(&globalb)
            .iter()
            .map(|definition| definition.group_hash)
            .collect();
        let hash = crate::car_materials::bstring_hash;
        // Effects 6 and 7 (`0x5F5E75..0x5F5EF1`) draw nothing in the
        // original either: no shipped definition carries their groups.
        assert_eq!(hash("CARFX_DAM_RADIATOR"), 0x7440_4859);
        assert_eq!(hash("CARFX_DAM_ENGINE"), 0x0180_BCF9);
        assert!(!groups.contains(&0x7440_4859) && !groups.contains(&0x0180_BCF9));
        // A positive control: the parse found the groups that are there.
        assert!(groups.contains(&hash("CARFX_NITRO")));
        assert!(groups.contains(&hash("CARFX_BREAK_WINDSHIELD")));
    }

    /// Particle System off (`0x492B83..0x492BB2`): a marker's icon (`+0x21`
    /// 1) is still born, its smoke (`+0x21` 0) and every car effect are
    /// not; what was born before lives on.
    #[test]
    fn the_particle_system_option_stops_only_what_it_may() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let definitions = parse_definitions(&globalb);
        let mut effects = Effects::new(&definitions);
        let icon = effects.emitter_named("XEE_Event_Street_IconA_01").unwrap();
        let smoke = effects.emitter_named("XEE_Event_SUV_SmokeA_01").unwrap();
        assert!(effects.emitter(icon).unwrap().always);
        assert!(!effects.emitter(smoke).unwrap().always);
        // Of the 92, the twelve markers' icons and rings (`XEE_`) alone; the
        // four markers' smoke and the 64 car effects not.
        let always: Vec<&str> = definitions
            .iter()
            .filter(|definition| Emitter::from_definition(definition).always)
            .map(|definition| definition.name.as_str())
            .collect();
        assert_eq!(always.len(), 24, "{always:?}");
        assert!(always
            .iter()
            .all(|name| name.starts_with("XEE_") && !name.to_ascii_lowercase().contains("smoke")));
        let at = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        effects.emit_at((0, 0), smoke, at, 2, [0.0; 3]);
        assert_eq!(effects.particle_count(), 2);
        effects.set_particle_system(false);
        effects.emit_at((0, 0), smoke, at, 2, [0.0; 3]);
        effects.emit_at((1, 0), smoke, at, 2, [0.0; 3]);
        assert_eq!(effects.particle_count(), 2);
        effects.emit_at((2, 0), icon, at, 2, [0.0; 3]);
        assert_eq!(effects.particle_count(), 4);
    }

    /// `0x48BDF0` submits a particle at any depth: a flat ring centred just
    /// behind the eye is kept, a billboard there is not; both seen ahead.
    #[test]
    fn a_flat_particle_behind_the_eye_is_kept() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let definitions = parse_definitions(&globalb);
        let identity = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let (right, up, forward) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        for (name, behind) in [
            ("XEE_Event_Street_RingA_01", true),
            ("XEE_Event_Street_IconA_01", false),
        ] {
            let mut effects = Effects::new(&definitions);
            let emitter = effects.emitter_named(name).unwrap();
            effects.emit_at((0, 0), emitter, identity, 1, [0.0; 3]);
            effects.step(
                0.3,
                [0.0; 3],
                std::iter::empty(),
                &std::collections::HashMap::new(),
            );
            let at = effects.live[&(0, 0)].particles[0].position;
            let ahead = [at[0], at[1] - 5.0, at[2]];
            let back = [at[0], at[1] + 0.1, at[2]];
            assert_eq!(
                effects.quads(ahead, right, up, forward, 500.0).len(),
                1,
                "{name}"
            );
            assert_eq!(
                effects.quads(back, right, up, forward, 500.0).len(),
                usize::from(behind),
                "{name}"
            );
        }
    }

    #[test]
    fn the_purge_jets_and_the_flame_streams() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let definitions = parse_definitions(&globalb);
        let templates = placements(&raw_placements(&globalb));
        assert_eq!(definitions.len(), 92);
        assert_eq!(templates.len(), 92);
        let index = definitions
            .iter()
            .enumerate()
            .map(|(index, definition)| (definition.name_hash, index))
            .collect::<std::collections::HashMap<_, _>>();
        let mut effects = Effects::new(&definitions).with_caps(CAR_MAX_PER_EMITTER, MAX_PARTICLES);
        let hood = effects.group(&templates, &index, 0xCA1A_73DC);
        let wheel = effects.group(&templates, &index, 0x0E74_5E27);
        let flame = effects.group(
            &templates,
            &index,
            crate::car_materials::bstring_hash("CARFX_NITRO"),
        );
        assert_eq!((hood.len(), wheel.len(), flame.len()), (1, 1, 1));
        let rate = |(emitter, _): (usize, [[f32; 4]; 4])| effects.emitter(emitter).unwrap().rate[0];
        assert_eq!(1 + rate(hood[0]) as usize, 6);
        assert_eq!(1 + rate(wheel[0]) as usize, 4);
        assert_eq!(1 + rate(flame[0]) as usize, 9);
        let (emitter, template) = hood[0];
        let axis = [template[2][0], template[2][1], template[2][2]];
        assert!(
            (axis[0] + 0.453).abs() < 0.01 && (axis[2] - 0.785).abs() < 0.01,
            "{axis:?}"
        );
        // A car at 20 m/s along +x, at rest in its own frame.
        let car = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [100.0, 50.0, 10.0, 1.0],
        ];
        let frame = seat_frame(&template, [0.958, -0.282, 0.622], true, &car);
        assert!((frame[3][0] - 100.958).abs() < 1e-4 && (frame[3][1] - 49.718).abs() < 1e-4);
        effects.emit_at((0, 0), emitter, frame, 6, [20.0, 0.0, 0.0]);
        assert_eq!(effects.particle_count(), 6);
        let jet = [axis[0], -axis[1], axis[2]];
        for particle in &effects.live[&(0, 0)].particles {
            let v = particle.velocity;
            // Less the car's push, the jet's own direction.
            let own = effects.emitter(emitter).unwrap();
            let pushed = [v[0] - 20.0 * own.push[0], v[1], v[2]];
            let length = (pushed[0].powi(2) + pushed[1].powi(2) + pushed[2].powi(2)).sqrt();
            let cos = (0..3).map(|k| pushed[k] * jet[k]).sum::<f32>() / length.max(1e-6);
            // Push varies by its share, so allow for it: the jet stays
            // within about ten degrees of its axis.
            assert!(cos > 0.95, "cos {cos} v {v:?}");
        }
        let (emitter, template) = flame[0];
        let frame = seat_frame(&template, [-2.1, 0.4, 0.3], false, &car);
        effects.emit_at((1, 0), emitter, frame, 9, [20.0, 0.0, 0.0]);
        for particle in &effects.live[&(1, 0)].particles {
            assert!(
                particle.velocity[0] < -1.0,
                "not backward: {:?}",
                particle.velocity
            );
            assert!(particle.velocity[1].abs() < 1e-3 && particle.velocity[2].abs() < 1e-3);
        }
    }

    /// A pooled emitter takes past the per-emitter cap, up to the pool's,
    /// which the hold's share still thins; the others stop at theirs.
    #[test]
    fn a_pooled_emitter_takes_from_the_whole_pool() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let definitions = parse_definitions(&globalb);
        let mut effects = Effects::new(&definitions).with_caps(CAR_MAX_PER_EMITTER, MAX_PARTICLES);
        let sparks = effects
            .emitter_named("XECS_SolidWall_SprksA")
            .expect("the wall's sparks");
        let glow = effects
            .emitter_named("XECS_SolidWall_GlowA")
            .expect("the wall's glow");
        let frame = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        effects.emit_at((0, sparks), sparks, frame, 300, [0.0; 3]);
        assert_eq!(effects.particle_count(), CAR_MAX_PER_EMITTER);
        effects.pool(sparks);
        effects.emit_at((0, sparks), sparks, frame, 300, [0.0; 3]);
        assert_eq!(effects.particle_count(), CAR_MAX_PER_EMITTER + 300);
        effects.emit_at((0, sparks), sparks, frame, 1000, [0.0; 3]);
        assert_eq!(effects.particle_count(), MAX_PARTICLES);
        let mut thinned = Effects::new(&definitions).with_caps(CAR_MAX_PER_EMITTER, MAX_PARTICLES);
        thinned.pool(sparks);
        thinned.set_retention(0.5);
        thinned.emit_at((0, sparks), sparks, frame, 1000, [0.0; 3]);
        thinned.emit_at((0, glow), glow, frame, 1000, [0.0; 3]);
        assert_eq!(
            thinned.particle_count(),
            MAX_PARTICLES / 2,
            "the pool's half, the glow refused at it"
        );
    }

    /// A share of the life kept drops the oldest particles first, and the
    /// ones kept still age over their whole life.
    #[test]
    fn a_shorter_retention_keeps_the_youngest() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let definitions = parse_definitions(&globalb);
        let mut effects = Effects::new(&definitions).with_caps(CAR_MAX_PER_EMITTER, MAX_PARTICLES);
        let smoke = effects
            .emitter_named("XETT_RoadSk_SmkA")
            .expect("the skid smoke");
        let frame = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let run = |effects: &mut Effects| {
            let mut counts = Vec::new();
            for _ in 0..200 {
                effects.emit_at((0, 0), smoke, frame, 2, [0.0; 3]);
                effects.step(0.02, [0.0; 3], std::iter::empty(), &Default::default());
                counts.push(effects.particle_count());
            }
            counts[150..].iter().sum::<usize>() as f32 / 50.0
        };
        let whole = run(&mut effects);
        effects.set_retention(1.0 / 3.0);
        let third = run(&mut effects);
        assert!(
            third < whole * 0.5 && third > whole * 0.2,
            "{third} of {whole}"
        );
        let oldest = effects.live[&(0, 0)]
            .particles
            .iter()
            .map(|particle| particle.age / particle.life)
            .fold(0.0f32, f32::max);
        assert!(oldest <= 1.0 / 3.0 + 1e-3, "{oldest}");
        effects.set_retention(0.0);
        effects.step(0.02, [0.0; 3], std::iter::empty(), &Default::default());
        assert_eq!(effects.particle_count(), 0);
    }

    /// The hold's smoke steps thin only what Particle System Off stops: a
    /// shop's ring (`+0x21` 1) keeps its particles at a retention of 0, its
    /// smoke does not.
    #[test]
    fn the_hold_keeps_the_shops_icons_and_rings() {
        let Some(l4ra) = read("L4RA.BUN") else {
            return;
        };
        let definitions = parse_definitions(&l4ra);
        let mut effects = Effects::new(&definitions);
        let ring = effects
            .emitter_named("XEE_Event_CARLOT_RingA_01")
            .expect("the car lot's ring");
        let smoke = effects
            .emitter_named("XEE_Event_CARLOT_SmokeA_01")
            .expect("the car lot's smoke");
        assert!(effects.emitters[ring].always && !effects.emitters[smoke].always);
        let frame = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        effects.emit_at((0, 0), ring, frame, 1, [0.0; 3]);
        effects.emit_at((0, 1), smoke, frame, 1, [0.0; 3]);
        effects.step(0.02, [0.0; 3], std::iter::empty(), &Default::default());
        effects.set_retention(0.0);
        effects.step(0.02, [0.0; 3], std::iter::empty(), &Default::default());
        assert_eq!(effects.live[&(0, 0)].particles.len(), 1);
        assert!(effects
            .live
            .get(&(0, 1))
            .is_none_or(|live| live.particles.is_empty()));
    }

    /// The 37 definitions and the 116 placements the report counts, every
    /// placement naming a definition, and the shops' gated by the
    /// free-roam groups.
    #[test]
    fn the_shipped_emitters_read_back() {
        let (Some(l4ra), Some(stream)) = (read("L4RA.BUN"), read("STREAML4RA.BUN")) else {
            return;
        };
        let definitions = parse_definitions(&l4ra);
        assert_eq!(definitions.len(), 37);
        let icon = definitions
            .iter()
            .find(|definition| definition.name == "XEE_Event_BODYSHOP_IconA_01")
            .expect("the body shop's icon");
        assert_eq!(icon.name_hash, 0xFD2D_0312);
        let raw = raw_placements(&stream);
        assert_eq!(raw.len() % PLACEMENT_BYTES, 0);
        let placed = placements(&raw);
        assert_eq!(placed.len(), 116);
        for placement in &placed {
            assert!(
                definitions
                    .iter()
                    .any(|definition| definition.name_hash == placement.definition),
                "{:08X} names no definition",
                placement.definition
            );
            assert!(matches!(
                placement.group,
                0 | GROUP_FREE_ROAM | GROUP_FREE_ROAM_STAGE0 | GROUP_FREE_ROAM_STAGE0A
            ));
        }
        // The garage by the spawn, at (655.8, -102.9).
        assert!(placed.iter().any(|placement| {
            let [x, y, _] = placement.position();
            group_enabled(placement.group, &[GROUP_FREE_ROAM])
                && (x - 655.8).abs() < 1.0
                && (y + 102.9).abs() < 1.0
        }));
        assert_eq!(
            placed
                .iter()
                .filter(|placement| placement.group == 0)
                .count(),
            12,
            "the factories' stacks always run"
        );
    }
}
