//! The rain in the air (N7 of `tools/research-next/NEXT.md`, the packets
//! `n7_precip_init_spec.json`, `n7_particles_spec.json`,
//! `n7_precip_draw_spec.json`, `n7_pose_spec.json`): the original's 400
//! precipitation particles, `0x613050` to `0x613A70` and `0x61E700`.
//!
//! **Where they live**: in the player's frame, x along the car's heading
//! (`-2` to `18` m), y across it (`+-3.5`), z up from the car's origin (`0`
//! to `6`); the weather object keeps 400 records of two position histories,
//! a status, a type, a variant and a mark, and ten shared jitter vectors.
//! The draw pose is the planar yaw of the car's heading (`0x5BAC90`) at the
//! car's position; the inverse of the car's pose (`rain_pose`) takes the
//! camera's velocity and facing into the same frame.
//!
//! **Types**: 0 rain, 1 snow's slot, 2 and 3 two more streaks (the original's
//! unused ones draw nothing in free roam), 4 and 5 hidden. The intensity
//! sets how many are visible: `hidden = trunc((1 - intensity) 400)`, and
//! type 0 takes all of the visible ones (`0x6139B0`, `0x613A30`, `0x61E700`
//! asking types 1, 0, 4 for their weights); an unsigned repair makes the
//! desired counts add up to 400 as `0x61EBA0` does, whatever that leaves.
//!
//! **Update** (`0x61E700`, once a frame in state 6, after the weather's
//! intensity): the car's yaw and the change from the last frame's (clamped
//! to +-400 words) shear the whole cloud; each active particle
//! (status 0) takes its previous position, the camera's velocity as the car
//! moves under it (`-0.02` of it in the car's frame, its y dropped), the
//! jitter (which carries the fall: `z` about `-0.45` a step) and the wind,
//! scaled by the type's width; below the car's origin it retires (status 1)
//! and is re-seeded at the top (status 1 sets `z = 6`); past a box side it
//! wraps by the box's size, one side only and in the order x high, x low, y
//! high, y low; it is marked bright when it is within the cone `x / |p| >=
//! 0.96` ahead of the car. Status 1 and 2 particles first look for a type
//! that wants more of them. Under a cover (`0x61EC48`: the road's roofs, the
//! path files' kind 5 and 6 polygons, at the car and 9.5 m ahead) the
//! particle beyond or short of 9.5 m is hidden (type 5, status 2).
//!
//! **Wind** (`0x6136B0`, a shared mode): the `Wind` resource's row at the
//! camera (`regional_grid`) gives a direction in degrees, taken to the
//! car's frame through the inverse pose, times 0.01; a random target near it
//! is chosen every 1 to 5 s and the smoothed wind moves to it for one second
//! at the frame time's rate.
//!
//! **Draw** (`0x613A70`, from `0x61F120` at the end of its update): for the
//! types 0 to 3 in turn, the first `count` records of that type (one more if
//! the census disagrees) each make a quad centred on the particle: its side
//! `S` is the camera's facing in the car's frame crossed with the streak's
//! direction `L` (the previous position less the current, normalised, for
//! the types that have a direction; straight down for the others) times the
//! type's width, and `L` is scaled by the type's length (plus the camera
//! correction's extent `+0x5090` for the directional ones). The compiled
//! draw mode `0x803ABC` is **2**, the batch: four 24-byte vertices a quad,
//! `F((S + L) + P)`, `F((P - S) + L)`, `F((P - S) - L)`, `F((S + P) - L)`,
//! `UV (0,0) (1,0) (1,1) (0,1)`, colour `0x80808080` for a marked particle
//! and `0x1C646464` for the rest, drawn over `RAINDROP` (`GLOBALB.BUN`,
//! 64 x 64 `DXT3`, blend 1: `SRCALPHA / INVSRCALPHA`, no depth writes) under
//! `WORLD`'s first pass (depth `LESSEQUAL`, no culling). The mode 0 path, an
//! individual fan of quads with the corners in the other order, is the
//! value 0's; both are kept.
//!
//! The 7,198 cover records of the 61 Bayview path files are the packet's;
//! a run reads the active file's, free roam's `PathsFreeRoam.bin` (118).
//!
//! Arithmetic follows `tools/research-next/n7_precip_init.py`,
//! `n7_particles.py`, `n7_precip_draw.py`: wide (`f64`) intermediates, an
//! `f32` store wherever the instructions store, unsigned counts wrapping.

use crate::ai_driver::sine16;
use crate::ai_planner::asin16;
use crate::native_math::{bounded, cross, f, facing, normalize, scaled};
use crate::rain_pose;

// ---- the executable's constants, by address ----

/// `0x8039AC`, `0x8039B0`, `0x8039B4`, `0x8039B8`: the box's x, y and z size
/// and the x offset (the box is `[-2, 18]` in x).
const BOX_X: f64 = 20.0;
const BOX_Y: f64 = 7.0;
const BOX_Z: f64 = 6.0;
const BOX_X_OFFSET: f64 = 8.0;
/// `0x784260`, `0x787B5C`: plus and minus a half.
const HALF: f64 = 0.5;
/// `0x78A54C`: the particles, and the visible fraction's scale.
const TOTAL: f64 = 400.0;
/// `0x803968`: the intensity the debug forces.
const DEBUG_INTENSITY: f64 = 1.0;
/// `0x8039CC`..`0x8039D8`: each type's width, and its half.
const WIDTHS: [f32; 4] = [
    f32::from_bits(0x3E99_999A),
    f32::from_bits(0x3F80_0000),
    f32::from_bits(0x3ECC_CCCD),
    f32::from_bits(0x3E99_999A),
];
/// `0x8039DC`..`0x803A08`: a type's side and length scales (and a third).
const VELOCITY: [[f32; 3]; 5] = [
    [
        f32::from_bits(0x3CF5_C28F),
        f32::from_bits(0x3F33_3333),
        f32::from_bits(0x3D4C_CCCD),
    ],
    [
        f32::from_bits(0x3DCC_CCCD),
        f32::from_bits(0x3DCC_CCCD),
        f32::from_bits(0x3DCC_CCCD),
    ],
    [
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3D4C_CCCD),
    ],
    [
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3D4C_CCCD),
    ],
    [0.0; 3],
];
/// `0x80396C`..`0x8039A4`: a type's jitter ranges.
const JITTER_RANGES: [[f32; 3]; 5] = [
    [
        f32::from_bits(0x3CA3_D70A),
        f32::from_bits(0x3CA3_D70A),
        f32::from_bits(0x3CF5_C28F),
    ],
    [
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3CF5_C28F),
    ],
    [
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3CF5_C28F),
    ],
    [
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3CF5_C28F),
    ],
    [0.0; 3],
];
/// `0x803978`, `0x803988`, `0x803998`: the jitter's z bias for types 0..2.
const Z_BIAS: [f32; 3] = [
    f32::from_bits(0x3EE6_6666),
    f32::from_bits(0x3DCC_CCCD),
    f32::from_bits(0x3DCC_CCCD),
];
/// `0x803A84`: the wind's scale; `0x803A80` and `0x7A8514` the random
/// target's scale and half range.
const WIND_SCALE: f32 = f32::from_bits(0x3C23_D70A);
const TARGET_SCALE: f32 = f32::from_bits(0x41C8_0000);
const TARGET_HALF: f32 = f32::from_bits(0x3CCC_CCCD);
/// `0x784238`: degrees to an angle word over 360.
const WORD_SCALE: f64 = 65_536.0;
/// `0x7A67C8`: the yaw change's shear; `0x7A67CC` its clamp, in words;
/// `0x7A67D0` the probe's distance ahead and the cover's x split.
const SHEAR: f32 = f32::from_bits(0x3851_B717);
const YAW_CLAMP: f32 = f32::from_bits(0x43C8_0000);
const AHEAD: f32 = f32::from_bits(0x4118_0000);
/// `0x803A14`: the camera velocity's scale to the particle's frame.
const CORRECTION_SCALE: f32 = f32::from_bits(0xBCA3_D70A);
/// `0x803A70`: the bright cone's cosine.
const MARK_COSINE: f32 = f32::from_bits(0x3F75_C28F);
/// `0x7D7D3C`: zero.
const ZERO: f64 = 0.0;

/// The type of a hidden particle and a type's count.
pub const HIDDEN: usize = 5;
pub const TYPES: usize = 6;
pub const PARTICLES: usize = 400;
/// The shared jitter vectors (`+0x5120`, 16 bytes each).
pub const JITTER_SLOTS: usize = 10;

/// The width pair a type and variant select (`+0x4D4C`): `(w, F(w / 2))` for
/// the four streak types, `(0, 0)` hidden-4 and `(1, 1)` hidden-5.
pub fn width(kind: usize, variant: usize) -> f64 {
    match kind {
        0..=3 => {
            let w = f64::from(WIDTHS[kind]);
            if variant == 0 {
                w
            } else {
                f(w * 0.5)
            }
        }
        4 => 0.0,
        _ => 1.0,
    }
}

// ---- the state ----

/// One precipitation record (`0x30` bytes): two position histories, the
/// status (`+0x24`: 0 falling, 1 and 2 to be placed, more skipped), the
/// type (`+0x25`), the variant (`+0x26`) and the mark (`+0x27`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub histories: [[f32; 3]; 2],
    pub status: u8,
    pub kind: u8,
    pub variant: u8,
    pub mark: u8,
}

/// The wind's per-view memory (`+0x4EB0` smooth, `+0x4EC0` target, `+0x4ED0`
/// duration, `+0x4ED4` elapsed, `+0x5100` the wind in the car's frame).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    pub wind: [f32; 3],
    pub smooth: [f32; 3],
    pub target: [f32; 3],
    pub duration: f32,
    pub elapsed: f32,
}

impl Default for Wind {
    fn default() -> Self {
        Wind {
            wind: [0.0; 3],
            smooth: [0.0; 3],
            target: [0.0; 3],
            duration: 0.0,
            elapsed: 0.0,
        }
    }
}

/// The shared wind transition (`0x803E60`, `0x8A44E4`): the mode and the
/// transition's timer, one for both views.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindShared {
    pub mode: i32,
    pub timer: f32,
}

impl Default for WindShared {
    /// `0x803E60` is compiled 2: the first call chooses a target.
    fn default() -> Self {
        WindShared {
            mode: 2,
            timer: 0.0,
        }
    }
}

/// The weather object's precipitation part.
#[derive(Clone, Debug, PartialEq)]
pub struct Precip {
    pub records: Vec<Particle>,
    /// `+0x4D04`: how many of each type there are.
    pub current: [u32; TYPES],
    /// `+0x4D1C`: how many of each type are wanted.
    pub desired: [u32; TYPES],
    /// `+0x1F8`, `+0x1FC`: which history is the new one and which the old.
    pub history_indices: [usize; 2],
    pub jitter: [[f32; 3]; JITTER_SLOTS],
    pub wind: Wind,
    /// `+0x4D48`: each type's wanted fraction of the visible ones.
    pub fractions: [f32; TYPES],
    /// `+0x1E4`, `+0x1E8`: the car's and the point ahead's cover.
    pub car_cover: bool,
    pub ahead_cover: bool,
    /// `+0x5090`: the camera correction's extent.
    pub extent: f32,
    /// `0x8A44F4`: the last frame's yaw word.
    pub prior_yaw: u16,
}

/// What `0x613050` made.
#[derive(Clone, Debug, PartialEq)]
pub struct Initialized {
    pub seed: u32,
    pub precip: Precip,
}

/// `0x613050`: 400 records, each its variant, then its x, y and z from the
/// shared generator, both histories the same place; then ten jitter vectors.
/// `kind` is the type the records start as (the weather object makes them
/// hidden, 5, and `0x61E0F0` calls it for view 1 then view 2), `y_center` and
/// `z_base` the debug offsets `0x8A1D3C` and `0x8A1D40`, `retained_mark` the
/// byte `+0x27` the allocation held.
pub fn initialize(
    mut seed: u32,
    kind: usize,
    y_center: f64,
    z_base: f64,
    retained_mark: u8,
) -> Initialized {
    let (y_center, z_base) = (f(y_center), f(z_base));
    let mut records = Vec::with_capacity(PARTICLES);
    for _ in 0..PARTICLES {
        let (next, variant) = bounded(seed, 2);
        let (next, x) = scaled(next, BOX_X);
        let (next, y) = scaled(next, BOX_Y);
        let (next, z) = scaled(next, BOX_Z);
        seed = next;
        let place = [
            f(x - BOX_X * HALF + BOX_X_OFFSET) as f32,
            f(y - BOX_Y * HALF + y_center) as f32,
            f(z + z_base) as f32,
        ];
        records.push(Particle {
            histories: [place, place],
            status: 0,
            kind: kind as u8,
            variant: variant as u8,
            mark: retained_mark,
        });
    }
    let [rx, ry, rz] = JITTER_RANGES[0].map(f64::from);
    let mut jitter = [[0.0f32; 3]; JITTER_SLOTS];
    for slot in &mut jitter {
        let (next, x) = scaled(seed, rx);
        let (next, y) = scaled(next, ry);
        let (next, z) = scaled(next, rz);
        seed = next;
        *slot = [
            f(x - rx * HALF) as f32,
            f(y - ry * HALF) as f32,
            f(-z - f64::from(Z_BIAS[0])) as f32,
        ];
    }
    let mut current = [0u32; TYPES];
    current[kind] = PARTICLES as u32;
    Initialized {
        seed,
        precip: Precip {
            records,
            current,
            desired: [0; TYPES],
            history_indices: [0, 1],
            jitter,
            wind: Wind::default(),
            fractions: [0.0; TYPES],
            car_cover: false,
            ahead_cover: false,
            extent: 0.0,
            prior_yaw: 0,
        },
    }
}

// ---- the wind ----

/// The result of a wind step besides the states.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindStepped {
    pub seed: u32,
    /// The angle word, where the resource gave a direction (not wrapped).
    pub angle: Option<i64>,
    /// The timer or elapsed sum the comparison used, wide.
    pub wide_timer: Option<f64>,
}

/// `0x6136B0`: one view's wind. `regional_angle` is the `Wind` resource's
/// direction field in degrees at the camera, `None` where the resource is
/// missing (the prior wind is then scaled and taken again). `matrix` is the
/// inverse pose with its translation, `0x5050`.
pub fn wind_step(
    wind: &mut Wind,
    shared: &mut WindShared,
    mut seed: u32,
    dt: f32,
    matrix: &[f32; 16],
    regional_angle: Option<f64>,
) -> WindStepped {
    let dt = f(f64::from(dt));
    let mut angle = None;
    let mut v = wind.wind.map(f64::from);
    if let Some(degrees) = regional_angle {
        let phase = (f(degrees) * WORD_SCALE).trunc() as i64 as i32;
        let word = i64::from(phase / 360);
        angle = Some(word);
        v = [f(sine16(word)), f(sine16(word + 0x4000)), 0.0];
    }
    let scaled_wind = v.map(|a| f(a * f64::from(WIND_SCALE)));
    let m = matrix.map(f64::from);
    wind.wind = facing(scaled_wind, &m).map(|a| a as f32);
    let mut wide_timer = None;
    match shared.mode {
        2 => {
            let (next, r) = scaled(seed, 5.0);
            wind.duration = f(r + 1.0) as f32;
            wind.elapsed = 0.0;
            shared.mode = 1;
            let (next, x) = scaled(next, f(0.05));
            let (next, y) = scaled(next, f(0.05));
            seed = next;
            let half = f64::from(TARGET_HALF);
            let scale = f64::from(TARGET_SCALE);
            let target = [f((x - half) * scale), f((y - half) * scale), 0.0];
            for i in 0..3 {
                wind.target[i] = f(target[i] + f64::from(wind.wind[i])) as f32;
            }
        }
        1 => {
            for i in 0..2 {
                let smooth = f64::from(wind.smooth[i]);
                wind.smooth[i] = f((f64::from(wind.target[i]) - smooth) * dt + smooth) as f32;
            }
            let timer = f64::from(shared.timer) + dt;
            wide_timer = Some(timer);
            shared.timer = f(timer) as f32;
            if timer >= 1.0 {
                shared.mode = 0;
                shared.timer = 0.0;
            }
        }
        0 => {
            let elapsed = f64::from(wind.elapsed) + dt;
            wide_timer = Some(elapsed);
            wind.elapsed = f(elapsed) as f32;
            if elapsed >= f64::from(wind.duration) {
                shared.mode = 2;
            }
        }
        _ => {}
    }
    WindStepped {
        seed,
        angle,
        wide_timer,
    }
}

// ---- the population ----

/// What `0x6139B0` and `0x613A30` made of an intensity.
#[derive(Clone, Debug, PartialEq)]
pub struct Population {
    pub intensity: f64,
    pub hidden: i32,
    pub visible: u32,
    pub fractions: [f32; TYPES],
    pub desired: [u32; TYPES],
    pub repair_diff: u32,
    pub repair_index: Option<usize>,
}

/// `0x6139B0`, `0x613A30` and `0x61EBA0` for an `intensity`: the hidden
/// count, the visible ones shared out by the types' `weights` (types 1, 0
/// and 4; the debug keeps what they hold), and the unsigned repair. The
/// hidden fraction uses the previous call's fractions. `debug` is `0x8A1D38`,
/// which also forces the intensity to 1.
pub fn population(
    intensity: f32,
    fractions: [f32; TYPES],
    desired: [u32; TYPES],
    weights: [f32; TYPES],
    debug: bool,
) -> Population {
    let mut fractions = fractions.map(f64::from);
    let mut desired = desired;
    let rain = if debug {
        DEBUG_INTENSITY
    } else {
        f64::from(intensity)
    };
    let hidden = ((1.0 - rain) * TOTAL).trunc() as i64 as i32;
    let visible = (400i64 - i64::from(hidden)) as u32;
    desired[5] = hidden as u32;
    fractions[5] =
        f(1.0 - ((((fractions[0] + fractions[1]) + fractions[2]) + fractions[3]) + fractions[4]));
    if !debug {
        for kind in [1usize, 0, 4] {
            fractions[kind] = f(f64::from(weights[kind]));
            desired[kind] = (f64::from(visible) * fractions[kind]).trunc() as i64 as u32;
        }
    }
    let total: u64 = desired.iter().map(|&d| u64::from(d)).sum();
    let diff = (400u64.wrapping_sub(total)) as u32;
    let mut repair_index = None;
    if diff != 0 {
        for (i, d) in desired.iter_mut().enumerate() {
            if *d >= diff {
                *d = d.wrapping_sub(diff);
                repair_index = Some(i);
                break;
            }
        }
    } else {
        for (i, d) in desired.iter().enumerate() {
            if *d <= 400 {
                repair_index = Some(i);
                break;
            }
        }
    }
    Population {
        intensity: rain,
        hidden,
        visible,
        fractions: fractions.map(|v| v as f32),
        desired,
        repair_diff: diff,
        repair_index,
    }
}

// ---- the pose, the covers and the update ----

/// The camera velocity's correction (`0x61E700`): the vector added to each
/// particle's position and the extent the streaks lengthen by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Correction {
    pub vector: [f64; 3],
    pub field5090: f64,
    pub wide_length: Option<f64>,
}

/// `0x61E700`'s camera correction: where `projection_active` (the car's
/// `+0x18 -> +0x238` exists and its `+0xC` is 1), the velocity in the car's
/// frame times `-0.02`, its y dropped, held to a length of 1; else zero and
/// the extent kept.
pub fn camera_correction(
    camera_vector: [f32; 3],
    inverse_pose: &[f32; 16],
    projection_active: bool,
    prior_extent: f32,
) -> Correction {
    if !projection_active {
        return Correction {
            vector: [0.0; 3],
            field5090: f(f64::from(prior_extent)),
            wide_length: None,
        };
    }
    let [x, y, z] = camera_vector.map(f64::from);
    let m = inverse_pose.map(f64::from);
    let local = [
        f((z * m[8] + y * m[4]) + x * m[0] + m[12]),
        f((z * m[9] + y * m[5]) + x * m[1] + m[13]),
        f((z * m[10] + y * m[6]) + x * m[2] + m[14]),
    ];
    let mut v = local.map(|a| f(a * f64::from(CORRECTION_SCALE)));
    v[1] = 0.0;
    let length = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
    let mut factor = f(length);
    if length > 1.0 {
        factor = 1.0;
        v = normalize(v);
    }
    Correction {
        vector: v,
        field5090: factor,
        wide_length: Some(length),
    }
}

/// What `0x61E700` makes of the car before the particles move.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub forward: [f64; 3],
    pub angle_input: f64,
    pub asin_word: u16,
    pub yaw_word: u16,
    pub yaw_delta: f64,
    /// `+0x5010`, the planar draw pose.
    pub draw_pose: [f32; 16],
    /// `+0x5050`, the inverse of the car's pose.
    pub inverse_pose: [f32; 16],
    pub determinant: f64,
    pub correction: Correction,
}

/// `0x61E700`'s pose: the inverse of the car's `source_pose` (its
/// translation zeroed, `m15` 1), the heading's yaw word from the forward
/// vector (`0x43C490`'s arcsine, `yaw = 0x4000 - angle`, and `0xFBB4 - yaw`
/// where `forward.y < 0`, as the instructions have it), the change from the
/// last frame's word clamped to +-400, and the planar pose at `position`.
/// `None` where the pose has no inverse.
pub fn pose(
    source_pose: &[f32; 16],
    position: [f32; 3],
    forward: [f32; 3],
    prior_yaw: u16,
    camera_vector: [f32; 3],
    projection_active: bool,
    prior_extent: f32,
) -> Option<Pose> {
    let mut source = *source_pose;
    source[12..16].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
    let (determinant, inverse) = rain_pose::inverse(&source)?;
    let fwd = normalize(forward.map(f64::from));
    let angle_input = f((fwd[2] + fwd[1]) * ZERO + fwd[0]);
    let asin_word = asin16(angle_input as f32);
    let mut yaw = 0x4000i64 - i64::from(asin_word);
    if fwd[1] < 0.0 {
        yaw = 0xFBB4 - yaw;
    }
    let mut delta = ((i64::from(prior_yaw) - yaw) & 0xFFFF) as i64;
    if delta >= 32_768 {
        delta -= 65_536;
    }
    let clamp = f64::from(YAW_CLAMP);
    let delta = f((delta as f64).clamp(-clamp, clamp));
    let c = f(sine16(yaw + 0x4000));
    let s = sine16(yaw);
    let draw_pose = [
        c as f32,
        f(s) as f32,
        0.0,
        0.0,
        f(-s) as f32,
        c as f32,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        position[0],
        position[1],
        position[2],
        1.0,
    ];
    Some(Pose {
        forward: fwd,
        angle_input,
        asin_word,
        yaw_word: (yaw & 0xFFFF) as u16,
        yaw_delta: delta,
        draw_pose,
        inverse_pose: inverse,
        determinant,
        correction: camera_correction(camera_vector, &inverse, projection_active, prior_extent),
    })
}

/// A cover polygon (`0x5D9BF0`): the path files' zone records of kind 5 and
/// 6, the roofs the rain does not fall under.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    pub kind: u32,
    /// `+0x14`: the cover's height; a car under it is covered.
    pub height: f32,
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub polygon: Vec<[f32; 2]>,
}

/// The kinds of cover (`+0x00` of a zone record).
pub const COVER_KINDS: [u32; 2] = [5, 6];

/// The covers among a path file's zones, in file order.
pub fn covers_of(zones: &[crate::shops::Zone]) -> Vec<Cover> {
    zones
        .iter()
        .filter(|zone| COVER_KINDS.contains(&zone.kind))
        .map(|zone| Cover {
            kind: zone.kind,
            height: zone.height,
            min: zone.box_min,
            max: zone.box_max,
            polygon: zone.polygon.clone(),
        })
        .collect()
}

/// `0x5D9BF0`'s test: the half-open box (`+0x20`, `+0x28`), then the even-odd
/// polygon with the intersection `((y - b)(c - a)) / (d - b) + a` wide.
pub fn contains(cover: &Cover, point: [f64; 2]) -> bool {
    let (x, y) = (f(point[0]), f(point[1]));
    let (lo, hi) = (cover.min.map(f64::from), cover.max.map(f64::from));
    if !(lo[0] <= x && x < hi[0] && lo[1] <= y && y < hi[1]) {
        return false;
    }
    let vertices = &cover.polygon;
    let mut inside = false;
    let Some(mut j) = vertices.len().checked_sub(1) else {
        return false;
    };
    for (k, vertex) in vertices.iter().enumerate() {
        let (a, b) = (f64::from(vertex[0]), f64::from(vertex[1]));
        let (c, d) = (f64::from(vertices[j][0]), f64::from(vertices[j][1]));
        if (b > y) != (d > y) {
            let intersection = ((y - b) * (c - a)) / (d - b) + a;
            if x < intersection {
                inside = !inside;
            }
        }
        j = k;
    }
    inside
}

/// `0x5D9C70`: the first cover whose kind is in `mask` (kind bits 0 to 20,
/// ascending) holding `point`, continuing after `previous` when one is given:
/// the search starts at its kind, after it in that kind and from the start
/// of the later ones. Returns the cover's index.
pub fn query(
    covers: &[Cover],
    point: [f64; 2],
    mask: u32,
    previous: Option<usize>,
) -> Option<usize> {
    let mut previous = previous;
    let start = previous.map_or(0, |index| covers[index].kind);
    for kind in start..21 {
        if (mask >> kind) == 0 {
            return None;
        }
        if mask & (1 << kind) == 0 {
            previous = None;
            continue;
        }
        // `previous` is of this kind here: the kinds start at its own.
        let first = previous.map_or(0, |index| index + 1);
        for (index, cover) in covers.iter().enumerate().skip(first) {
            if cover.kind == kind && contains(cover, point) {
                return Some(index);
            }
        }
        previous = None;
    }
    None
}

/// The four probes of `0x61EC48` and what they set.
#[derive(Clone, Debug, PartialEq)]
pub struct Probes {
    pub car_cover: bool,
    pub ahead_cover: bool,
    /// `0x8A4D4C`, kept for view 2.
    pub global: u32,
    pub ahead: [f64; 2],
    /// Each probe: the point, the mask, the cover continued from and the
    /// cover found.
    pub trace: [([f64; 2], u32, Option<usize>, Option<usize>); 4],
}

/// `0x61EC48`..`0x61ED67`: the car's xy for kinds 5 then 6 (the second
/// continuing after the first's result), and the point 9.5 m ahead likewise;
/// a cover found counts only where its height is strictly above the car's z.
pub fn cover_probes(
    covers: &[Cover],
    position: [f32; 3],
    forward: [f32; 3],
    view_id: i32,
    prior_global: u32,
) -> Probes {
    let p = position.map(f64::from);
    let fwd = normalize(forward.map(f64::from));
    let ahead = [
        f(p[0] + fwd[0] * f64::from(AHEAD)),
        f(p[1] + fwd[1] * f64::from(AHEAD)),
    ];
    let mut current: Option<usize> = None;
    let mut flags = [false; 2];
    let mut trace = [([0.0; 2], 0, None, None); 4];
    for (probe, (which, point, mask)) in [
        (0usize, [p[0], p[1]], 0x20u32),
        (0, [p[0], p[1]], 0x40),
        (1, ahead, 0x20),
        (1, ahead, 0x40),
    ]
    .into_iter()
    .enumerate()
    {
        let previous = current;
        current = query(covers, point, mask, previous);
        if let Some(index) = current {
            if f64::from(covers[index].height) > p[2] {
                flags[which] = true;
            }
        }
        trace[probe] = (point, mask, previous, current);
    }
    Probes {
        car_cover: flags[0],
        ahead_cover: flags[1],
        global: if view_id == 1 {
            u32::from(flags[0])
        } else {
            prior_global
        },
        ahead,
        trace,
    }
}

/// What a particle's update did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    BottomRetire,
    WrapXHigh,
    WrapXLow,
    WrapYHigh,
    WrapYLow,
    /// A status 1 or 2 particle moved to type `.0`.
    Retype(u8),
    ResetHistories,
    CoverHide,
}

/// Who is told what the particles did: nobody in the game (a list each for
/// 400 particles was most of a covered frame's rain, item 62), the tests
/// their list.
pub trait Told {
    fn push(&mut self, what: Move);
}

impl Told for () {
    fn push(&mut self, _: Move) {}
}

/// What `0x61E700`'s loop reads for one particle besides its record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    pub indices: [usize; 2],
    pub yaw_delta: f64,
    pub correction: [f64; 3],
    pub smooth: [f64; 3],
    pub jitter: [f64; 3],
    pub y_center: f64,
    pub z_base: f64,
    pub car_cover: bool,
    pub ahead_cover: bool,
}

/// `0x61ED83`..`0x61F107` for one particle. `counts` is the live census
/// (moved where a particle retypes or hides) and `desired` what the types
/// want (equal to `counts` where the whole census agreed before the loop).
/// Returns whether its type changed; `moves` hears the rest.
pub fn particle(
    record: &mut Particle,
    counts: &mut [u32; TYPES],
    desired: &[u32; TYPES],
    input: &Inputs,
    moves: &mut impl Told,
) -> bool {
    let [a, b] = input.indices;
    let mut h: [[f64; 3]; 2] = record.histories.map(|p| p.map(f64::from));
    let mut kind = usize::from(record.kind);
    let status = record.status;
    let mut changed = false;
    if status == 0 {
        let shear = f(input.yaw_delta) * f64::from(SHEAR);
        h[a][1] = f(shear * h[a][0] + h[a][1]);
        let previous_y = shear * h[b][0] + h[b][1];
        h[b][1] = f(previous_y);
        let w = width(kind, usize::from(record.variant));
        let [sx, sy, sz] = input.smooth.map(f);
        let [jx, jy, jz] = input.jitter.map(f);
        let [cx, cy, cz] = input.correction.map(f);
        let mx = f(f(w * sx) + jx);
        let my = f(jy + sy * w);
        let mz = f(jz + f(sz * w));
        h[a] = [
            f(f(cx + h[b][0]) + mx),
            f(f(previous_y + cy) + my),
            f((h[b][2] + cz) + mz),
        ];
        let bx = f64::from(BOX_X as f32);
        let by = f64::from(BOX_Y as f32);
        let ox = f64::from(BOX_X_OFFSET as f32);
        if h[a][2] < 0.0 {
            record.status = 1;
            moves.push(Move::BottomRetire);
        } else if h[a][0] > f(bx * 0.5 + ox) {
            h[a][0] = f(h[a][0] - bx);
            h[b][0] = f(h[b][0] - bx);
            moves.push(Move::WrapXHigh);
        } else if h[a][0] < f(bx * -0.5 + ox) {
            h[a][0] = f(h[a][0] + bx);
            h[b][0] = f(h[b][0] + bx);
            moves.push(Move::WrapXLow);
        } else if h[a][1] > f(by * 0.5 + f(input.y_center)) {
            h[a][1] = f(h[a][1] - by);
            h[b][1] = f(h[b][1] - by);
            moves.push(Move::WrapYHigh);
        } else if h[a][1] < f(by * -0.5 + f(input.y_center)) {
            h[a][1] = f(h[a][1] + by);
            h[b][1] = f(h[b][1] + by);
            moves.push(Move::WrapYLow);
        }
        record.mark = u8::from(h[a][0] >= 0.0 && normalize(h[a])[0] >= f64::from(MARK_COSINE));
    } else if status == 1 || status == 2 {
        if counts != desired {
            for t in 0..TYPES {
                if t != kind && counts[t] < desired[t] {
                    counts[kind] = counts[kind].wrapping_sub(1);
                    record.kind = t as u8;
                    counts[t] = counts[t].wrapping_add(1);
                    kind = t;
                    changed = true;
                    moves.push(Move::Retype(t as u8));
                    break;
                }
            }
        }
        if kind != 4 && kind != 5 {
            record.mark = 0;
            // `0x61EDF5`: only a status 1 particle (one that landed) is set
            // back to the top of the box and has its histories made one
            // (`0x61EDFF`..`0x61EE3E`); a status 2 one (one a roof hid) goes
            // straight to status 0 at `0x61EE41`. The packet's python copies
            // the histories for both.
            if status == 1 {
                h[a][2] = f(BOX_Z + f(input.z_base));
                h[b] = h[a];
            }
            record.status = 0;
            moves.push(Move::ResetHistories);
        }
    }
    let split = f64::from(AHEAD);
    let hide = (input.ahead_cover && h[a][0] > split) || (input.car_cover && h[a][0] <= split);
    if hide {
        let kind = usize::from(record.kind);
        counts[kind] = counts[kind].wrapping_sub(1);
        record.kind = HIDDEN as u8;
        counts[HIDDEN] = counts[HIDDEN].wrapping_add(1);
        record.status = 2;
        moves.push(Move::CoverHide);
    }
    record.histories = h.map(|p| p.map(|v| v as f32));
    changed
}

/// One whole update's inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInputs {
    pub yaw_delta: f64,
    pub correction: [f64; 3],
    pub y_center: f64,
    pub z_base: f64,
    pub car_cover: bool,
    pub ahead_cover: bool,
}

/// `0x61E700`'s particle loop for `precip`: the histories' roles swap, the
/// population's equality is read once, and each of the 400 records is
/// updated in order with its jitter slot (`index % 10`).
pub fn frame(precip: &mut Precip, desired: &[u32; TYPES], input: &FrameInputs) {
    precip.history_indices.reverse();
    let all_equal = precip.current == *desired;
    let mut counts = precip.current;
    let smooth = precip.wind.smooth.map(f64::from);
    for (i, record) in precip.records.iter_mut().enumerate() {
        let wanted = if all_equal { counts } else { *desired };
        particle(
            record,
            &mut counts,
            &wanted,
            &Inputs {
                indices: precip.history_indices,
                yaw_delta: input.yaw_delta,
                correction: input.correction,
                smooth,
                jitter: precip.jitter[i % JITTER_SLOTS].map(f64::from),
                y_center: input.y_center,
                z_base: input.z_base,
                car_cover: input.car_cover,
                ahead_cover: input.ahead_cover,
            },
            &mut (),
        );
    }
    precip.current = counts;
}

// ---- the draw ----

/// The types that have a direction (`+0x4E88`): the streak follows the
/// motion for 0 and 2; 1 and 3 point straight down.
pub const DIRECTIONAL: [bool; 4] = [true, false, true, false];

/// A quad's two axes (`0x613C89`..`0x613DD8`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axes {
    pub length: [f64; 3],
    pub side: [f64; 3],
}

/// The camera's facing in the car's frame (`0x613A70`'s first lines): the
/// camera's `+0x50..+0x58` through the inverse pose. The sums run Z, Y, X for
/// the first component and X, Z, Y for the other two.
pub fn camera_facing(facing_vector: [f32; 3], inverse_pose: &[f32; 16]) -> [f64; 3] {
    facing(facing_vector.map(f64::from), &inverse_pose.map(f64::from))
}

/// A particle's quad axes: `side = cross(camera, length) * velocity.x`,
/// `length` the previous position less the current normalised (or straight
/// down) times `velocity.y` plus the correction's extent for a directional
/// type; none for a status other than 0.
pub fn axes(
    current: [f32; 3],
    previous: [f32; 3],
    camera: [f64; 3],
    kind: usize,
    status: u8,
    extent: f32,
    directional: [bool; 4],
) -> Axes {
    if status != 0 {
        return Axes {
            length: [0.0; 3],
            side: [0.0; 3],
        };
    }
    let velocity = VELOCITY
        .get(kind)
        .copied()
        .unwrap_or([0.0; 3])
        .map(f64::from);
    let mut length = if directional[kind] {
        normalize(std::array::from_fn(|i| {
            f(f(f64::from(previous[i])) - f(f64::from(current[i])))
        }))
    } else {
        [0.0, 0.0, -1.0]
    };
    let side = cross(camera.map(f), length).map(|a| f(a * velocity[0]));
    let reach = if directional[kind] {
        velocity[1] + f(f64::from(extent))
    } else {
        velocity[1]
    };
    length = length.map(|a| f(a * reach));
    Axes { length, side }
}

/// The compiled draw mode (`0x803ABC`): 0 individual fans, 2 the batch.
pub const DRAW_MODE: u32 = 2;

/// `0x61E150`'s vertex colours: `0x80808080` for a marked particle,
/// `0x1C646464` for the others (`ARGB`).
pub fn colour(mark: bool) -> u32 {
    if mark {
        0x8080_8080
    } else {
        0x1C64_6464
    }
}

/// A quad as `0x5BB430` (the batch, `mode` 2) or `0x613A70` (the fans, `mode`
/// 0) lays it out.
#[derive(Clone, Debug, PartialEq)]
pub struct Quad {
    pub positions: [[f64; 3]; 4],
    /// `None` where the batch's alpha cut-off (`<= 20`) leaves the vertices
    /// unwritten.
    pub colour: Option<u32>,
    pub uv: [[f32; 2]; 4],
    pub degenerate: bool,
}

/// `mode` 0's corners in the order `0x613A70` writes them (`P - (L + S)`,
/// `P + (S - L)`, `P + (L + S)`, `P + (L - S)`, the first and third
/// keeping the wide sum in z, the others storing every difference but x), or
/// `mode` 2's (`(S + L) + P`, `(P - S) + L`, `(P - S) - L`, `(S + P) - L`),
/// each stored. `colour` overrides the mark's.
pub fn quad(
    position: [f64; 3],
    length: [f64; 3],
    side: [f64; 3],
    mark: bool,
    mode: u32,
    colour_override: Option<u32>,
) -> Option<Quad> {
    let p = position.map(f);
    let l = length.map(f);
    let s = side.map(f);
    let paint = colour_override.unwrap_or_else(|| colour(mark));
    let positions = match mode {
        0 => {
            let sums: [f64; 3] = std::array::from_fn(|i| l[i] + s[i]);
            [
                std::array::from_fn(|i| f(p[i] - if i < 2 { f(sums[i]) } else { sums[i] })),
                std::array::from_fn(
                    |i| f(p[i] + if i == 0 { s[i] - l[i] } else { f(s[i] - l[i]) }),
                ),
                std::array::from_fn(|i| f(p[i] + f(sums[i]))),
                std::array::from_fn(
                    |i| f(p[i] + if i == 0 { l[i] - s[i] } else { f(l[i] - s[i]) }),
                ),
            ]
        }
        2 => {
            if paint >> 24 <= 20 {
                return Some(Quad {
                    positions: [[0.0; 3]; 4],
                    colour: None,
                    uv: [[0.0; 2]; 4],
                    degenerate: true,
                });
            }
            [
                std::array::from_fn(|i| f((s[i] + l[i]) + p[i])),
                std::array::from_fn(|i| f((p[i] - s[i]) + l[i])),
                std::array::from_fn(|i| f((p[i] - s[i]) - l[i])),
                std::array::from_fn(|i| f((s[i] + p[i]) - l[i])),
            ]
        }
        _ => return None,
    };
    let degenerate = positions.iter().all(|v| *v == positions[0]);
    Some(Quad {
        positions,
        colour: Some(paint),
        uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        degenerate,
    })
}

/// A quad's vertices in world space and the triangles it is drawn as, for
/// the batch (`mode` 2): corners 0, 1, 2 and 0, 2, 3.
pub const QUAD_INDICES: [usize; 6] = [0, 1, 2, 0, 2, 3];

/// A local position through the draw pose (`0x5010`, row vectors): the
/// world position of a vertex.
pub fn to_world(local: [f64; 3], pose: &[f32; 16]) -> [f32; 3] {
    let m = pose.map(f64::from);
    let [x, y, z] = local;
    [
        (x * m[0] + y * m[4] + z * m[8] + m[12]) as f32,
        (x * m[1] + y * m[5] + z * m[9] + m[13]) as f32,
        (x * m[2] + y * m[6] + z * m[10] + m[14]) as f32,
    ]
}

/// The blend states `0x5BCC30` sets for a texture (`+0x55` alpha test, `+0x56`
/// blend): the five-word block `[alpha test, reference, blend enable, source,
/// destination]`, whether depth is written, and the cull.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureStates {
    pub block: [u32; 5],
    pub depth_write: bool,
    /// 1 none, 2 the back faces: written only for effect 5, else retained.
    pub cull: Option<u32>,
}

/// `0x5BCF80`'s jump table, the target for each blend 1 to 6.
const BLEND_TARGETS: [u32; 6] = [
    0x5B_CCE7, 0x5B_CCF3, 0x5B_CD10, 0x5B_CD10, 0x5B_CCFA, 0x5B_CD06,
];

/// `0x5BCC30`/`0x5BCB70`/`0x5BCBC0` for a texture's `alpha_test` and `blend`
/// bytes under `effect`: D3D's `SRCALPHA` 5, `INVSRCALPHA` 6, `ONE` 2,
/// `DESTALPHA` 7, `INVDESTALPHA` 8.
pub fn texture_states(alpha_test: u32, blend: u32, effect: u32) -> TextureStates {
    let target = if (1..=6).contains(&blend) {
        Some(BLEND_TARGETS[blend as usize - 1])
    } else {
        None
    };
    let (source, destination) = match target {
        Some(0x5B_CCE7) => (5, 6),
        Some(0x5B_CCF3) => (5, 2),
        Some(0x5B_CCFA) => (7, 8),
        Some(0x5B_CD06) => (7, 2),
        _ => (5, 6),
    };
    TextureStates {
        block: [
            u32::from(alpha_test == 1),
            if alpha_test == 1 { 95 } else { 0 },
            u32::from(blend != 0),
            source,
            destination,
        ],
        depth_write: blend == 0,
        cull: (effect == 5).then_some(if blend == 0 { 1 } else { 2 }),
    }
}

/// One type's draw, as `0x613A70` counts it.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub kind: usize,
    pub requested: u32,
    pub scan_limit: u32,
    /// The matching records' indices, in order.
    pub matches: Vec<usize>,
    pub submitted_individual: usize,
    pub reserved_vertices: u32,
    pub filled_quads: usize,
    pub submitted_batch_triangles: u32,
    pub unfilled_vertices: u32,
}

/// What `0x613A70` reads of the world besides the particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawGates {
    /// `0x7FAA50`.
    pub enabled: bool,
    /// `0x803A60`.
    pub draw_enabled: bool,
    /// `0x8654A4 == 6`.
    pub driving: bool,
    /// `0x401E80(1)`'s allocation worked.
    pub pose_allocated: bool,
    /// The batch buffer exists (`0x5BB3F0`).
    pub buffer: bool,
}

impl Default for DrawGates {
    fn default() -> Self {
        DrawGates {
            enabled: true,
            draw_enabled: true,
            driving: true,
            pose_allocated: true,
            buffer: true,
        }
    }
}

/// `0x613A70`'s selection: for each type 0 to 3 with a nonzero request
/// (`current[type] * factor`), the records of that type among the first
/// `count * factor` in order, stopping once the count before adding equals
/// the request (one more than asked where the census disagrees).
pub fn select(
    kinds: &[u8],
    current_counts: &[u32; TYPES],
    factor: f32,
    mode: u32,
    capacity: u32,
    gates: &DrawGates,
) -> Vec<Group> {
    if !(gates.enabled && gates.draw_enabled && gates.driving && gates.pose_allocated) {
        return Vec::new();
    }
    let factor = f(f64::from(factor));
    let limit = (kinds.len() as f64 * factor).trunc() as i64 as u32;
    let mut groups = Vec::with_capacity(4);
    for kind in 0..4usize {
        let requested = (f64::from(current_counts[kind]) * factor).trunc() as i64 as u32;
        if requested == 0 {
            continue;
        }
        let mut matches = Vec::with_capacity((requested as usize + 1).min(kinds.len()));
        for (index, record) in kinds.iter().take(limit as usize).enumerate() {
            if usize::from(*record) != kind {
                continue;
            }
            let before = matches.len();
            matches.push(index);
            if before as u32 == requested {
                break;
            }
        }
        let reserved = if mode == 2 {
            requested.wrapping_mul(4).min(capacity)
        } else {
            0
        };
        let filled = if mode == 2 && gates.buffer {
            matches.len().min((reserved / 4) as usize)
        } else {
            0
        };
        groups.push(Group {
            kind,
            requested,
            scan_limit: limit,
            submitted_individual: if mode == 0 { matches.len() } else { 0 },
            matches,
            reserved_vertices: reserved,
            filled_quads: filled,
            submitted_batch_triangles: if mode == 2 { reserved / 2 } else { 0 },
            unfilled_vertices: reserved - 4 * filled as u32,
        });
    }
    groups
}

/// One precipitation vertex as the batch lays it out: a world position, an
/// `ARGB` colour and a UV (stride 24).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub colour: u32,
    pub uv: [f32; 2],
}

/// Every visible quad of one frame as triangles' vertices (six a quad, the
/// batch's corner order), in world space: `0x613A70` for the types 0 to 3
/// over `precip` at the camera whose facing `camera_facing` already is in the
/// car's frame, `pose` being the draw pose. Quads the alpha cut-off leaves
/// unwritten and degenerate ones are dropped.
pub fn vertices(
    precip: &Precip,
    camera_facing: [f64; 3],
    pose: &[f32; 16],
    gates: &DrawGates,
    out: &mut Vec<Vertex>,
) {
    let kinds: Vec<u8> = precip.records.iter().map(|r| r.kind).collect();
    let groups = select(&kinds, &precip.current, 1.0, DRAW_MODE, u32::MAX, gates);
    let [now, before] = precip.history_indices;
    for group in groups {
        for &index in group.matches.iter().take(group.filled_quads) {
            let record = &precip.records[index];
            let position = record.histories[now];
            let axes = axes(
                position,
                record.histories[before],
                camera_facing,
                group.kind,
                record.status,
                precip.extent,
                DIRECTIONAL,
            );
            let Some(quad) = quad(
                position.map(f64::from),
                axes.length,
                axes.side,
                record.mark != 0,
                DRAW_MODE,
                None,
            ) else {
                continue;
            };
            let Some(colour) = quad.colour else {
                continue;
            };
            if quad.degenerate {
                continue;
            }
            let corners: [[f32; 3]; 4] = quad.positions.map(|local| to_world(local, pose));
            for corner in QUAD_INDICES {
                out.push(Vertex {
                    position: corners[corner],
                    colour,
                    uv: quad.uv[corner],
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Told for Vec<Move> {
        fn push(&mut self, what: Move) {
            Vec::push(self, what);
        }
    }

    // ---- initialisation, the generator, the wind, the population ----

    // ---- the pose, the covers, the particle ----

    // ---- the whole update's hash ----

    // ---- the draw ----

    /// The whole draw in one: a frame of the lifecycle's particles becomes
    /// triangles, in world space around the car, with the marked cone brighter.
    #[test]
    fn a_frame_of_rain_becomes_triangles_around_the_car() {
        let mut made = initialize(7, 5, 0.0, 0.0, 0).precip;
        let identity = [
            1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let desired = population(
            1.0,
            [0.0; TYPES],
            [0; TYPES],
            [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            false,
        )
        .desired;
        let posed = pose(
            &identity,
            [100.0, 200.0, 10.0],
            [1.0, 0.0, 0.0],
            0,
            [0.0; 3],
            false,
            0.0,
        )
        .unwrap();
        for _ in 0..40 {
            frame(
                &mut made,
                &desired,
                &FrameInputs {
                    yaw_delta: posed.yaw_delta,
                    correction: posed.correction.vector,
                    y_center: 0.0,
                    z_base: 0.0,
                    car_cover: false,
                    ahead_cover: false,
                },
            );
        }
        let facing = camera_facing([1.0, 0.0, 0.0], &posed.inverse_pose);
        let mut out = Vec::new();
        vertices(
            &made,
            facing,
            &posed.draw_pose,
            &DrawGates::default(),
            &mut out,
        );
        assert_eq!(out.len() % 6, 0);
        assert!(out.len() >= 6 * 300, "{} vertices", out.len());
        for vertex in &out {
            assert!((vertex.position[0] - 100.0).abs() < 25.0, "{vertex:?}");
            assert!((vertex.position[1] - 200.0).abs() < 8.0, "{vertex:?}");
            assert!(
                vertex.position[2] > 9.0 && vertex.position[2] < 17.0,
                "{vertex:?}"
            );
            assert!(vertex.colour == 0x8080_8080 || vertex.colour == 0x1C64_6464);
        }
        // A cover over the car hides what is short of 9.5 m.
        let mut covered = made.clone();
        frame(
            &mut covered,
            &desired,
            &FrameInputs {
                yaw_delta: 0.0,
                correction: [0.0; 3],
                y_center: 0.0,
                z_base: 0.0,
                car_cover: true,
                ahead_cover: false,
            },
        );
        assert!(covered.current[HIDDEN] > 0);
    }
}
