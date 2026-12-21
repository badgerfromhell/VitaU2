//! The drops on the lens (N7 of `tools/research-next/NEXT.md`, the packets
//! `n7_camera_spec.json` and `n7_camera_render_spec.json`): the original's
//! "Rain Splatter" (`OPT_RAIN`, `g_RainEnable` `0x870D10`), twenty small
//! lenses that appear on the screen while it rains.
//!
//! **State** (`0x614090`, `0x6140F0`): the weather object keeps a count and
//! twenty records, `x`, `y`, `timer`, `life`, `fall` and `size`, 24 bytes
//! each from `+4`. Initialisation draws each record's life, size and fall
//! from the shared generator (`native_math::scaled`: `0.3 + 1.5 r`,
//! `0.02 + 0.1 r`, `r`). Each frame, with the *previous* intensity and
//! shelter (`0x61F120` calls it before the new intensity), the count is 0
//! where the car is sheltered (`+0x1E4`, `particles`) or the intensity was 0,
//! else 10 on the quality setting's 3 and up and 20 below it. For each live
//! record the timer falls by `dt`; at or under 0 it reloads `life` and draws
//! a new `x` and `y` from the generator; otherwise `y` rises
//! `0.2 fall dt`, the drop retires (timer 0) once `y > 1` or `x` is outside
//! `[0, 1]`, and `x` moves along the normalised `(x - 0.5, y - 0.1, 0)`
//! scaled by `0.0001` times the camera's velocity (`+0x1E0`): a drop slides
//! away from the picture's middle as the car goes faster. No `dt` scales
//! that move.
//!
//! **Draw** (`0x5C7AB0`, from `0x5CAAD0` at `0x5CB999` when `0x8707D2` is
//! set: the game in state 6, `g_RainEnable` on and the particle system
//! (`0x870CEC`) on): a quad at the record's `x`, `y` in normalised device
//! space, `w = 0.12 size` wide and high, white, `(0,0) (1,0) (0,1) (1,1)`
//! as a strip, drawn in order over a snapshot of the frame taken before the
//! first (`0x5CC930`; every drop reads the same snapshot, while the blend
//! accumulates). `fx\rain_drop.efx`'s pixel shader (`IDI_RAIN_DROP_FX`, the
//! resource at `0x8E5638`) looks up `RAINDROPPC` (a 16 x 16 `A8R8G8B8` in
//! `GLOBALB.BUN`, base mip, linear, clamped) at the quad's UV, takes the
//! scene at `(g c0.z + c0.x, b c0.w + c0.y)` and writes it times 1.2 with
//! the texture's alpha times `RAINDROPALPHA` (`3 timer / life`, unclamped),
//! blended `SRCALPHA / INVSRCALPHA` into RGB only with no depth.
//! `RAINDROPOFFSET` is `(x - q, y + q, q, -q)`, `q = 0.25 w` kept wide.
//!
//! **Option** (`0x49C4C0`, `0x5BE870`): a PC row, present only where the
//! capability `0x876528` is set; toggles on three messages, defaults to On
//! above the preset 3 (`0x87099C`) and Off at or below.
//!
//! Arithmetic follows `tools/research-next/n7_camera.py` and
//! `n7_camera_render.py`: wide intermediates, an `f32` store at each of the
//! instructions' stores.

use crate::native_math::{f, normalize, scaled};

/// The records the weather object keeps (`0x614090`).
pub const RECORDS: usize = 20;
/// The quality setting from which only half are live (`0x5B98A0 >= 3`).
pub const LOW_DETAIL_QUALITY: i32 = 3;

/// `0x78758C`: a life's base, seconds.
const LIFE_BASE: f64 = 0.300_000_011_920_928_96;
/// `0x7A8518` (a double): a size's base.
const SIZE_BASE: f64 = 0.02;
/// `0x803AC4`: the camera's velocity to a drop's sideways move.
const SPEED_SCALE: f64 = 9.999_999_747_378_752e-5;
/// `0x803AC0`: a drop's fall, a frame's.
const FALL_SCALE: f64 = 0.200_000_002_980_232_24;
/// `0x784358`: the radial direction's y offset.
const RADIAL_BIAS: f64 = 0.100_000_001_490_116_12;
/// `0x785368`: a size to the quad's width, normalised device units.
const SIZE_TO_WIDTH: f64 = 0.119_999_997_317_790_98;
/// `0x784D28`: the quarter `RAINDROPOFFSET` carries.
const QUARTER: f64 = 0.25;
/// `0x787ADC`: `RAINDROPALPHA` over the life fraction.
const ALPHA_SCALE: f64 = 3.0;
/// `0x7FF778`'s shader constant `c2.x`: the scene's gain (`0x3F99999A`).
const SCENE_GAIN: f64 = 1.200_000_047_683_715_8;

/// One drop on the lens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Splat {
    pub x: f32,
    pub y: f32,
    pub timer: f32,
    pub life: f32,
    pub fall: f32,
    pub size: f32,
}

/// The weather object's drop state: the live count, the records and the
/// shared generator's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Splats {
    pub count: u32,
    pub records: [Splat; RECORDS],
    pub seed: u32,
}

/// `0x614090`: twenty records, each life, size and fall drawn in that
/// order from `seed`.
pub fn initialize(mut seed: u32) -> Splats {
    let mut records = [Splat::default(); RECORDS];
    for record in &mut records {
        let (next, draw) = scaled(seed, 1.5);
        seed = next;
        record.life = f(draw + LIFE_BASE) as f32;
        let (next, draw) = scaled(seed, f64::from(0.1f32));
        seed = next;
        record.size = f(draw + SIZE_BASE) as f32;
        let (next, draw) = scaled(seed, 1.0);
        seed = next;
        record.fall = f(draw) as f32;
    }
    Splats {
        count: 0,
        records,
        seed,
    }
}

/// What a record did in a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// The timer ran out: it reloaded and drew a new place.
    Reset,
    /// Out of bounds: the timer set to 0.
    Retire,
    /// Fell, then moved sideways.
    Move,
}

/// What a step did.
#[derive(Clone, Debug, PartialEq)]
pub struct Stepped {
    pub count: u32,
    pub speed_factor: f64,
    pub actions: Vec<Action>,
}

/// The step's inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepInput {
    pub dt: f32,
    /// The camera's velocity (`+0x1E0`, `+0x1E4`, `+0x1E8`).
    pub camera_vector: [f32; 3],
    /// The previous frame's intensity (`+0x1F0`).
    pub intensity: f32,
    /// The previous frame's shelter (`+0x1E4` of the weather object).
    pub sheltered: bool,
    /// `0x5B98A0`.
    pub quality: i32,
    /// `0x8A1D58`: timers held (the debug's pause), motion still runs.
    pub hold_timers: bool,
}

/// `0x6140F0`: one step over the live records.
pub fn step(state: &mut Splats, input: &StepInput) -> Stepped {
    let dt = f(f64::from(input.dt));
    let intensity = f(f64::from(input.intensity));
    let [vx, vy, vz] = input.camera_vector.map(f64::from);
    // `0x6140F0` sums z*z + x*x + y*y, retains the square root, then stores
    // the scaled factor.
    let speed = f((vz * vz + vx * vx + vy * vy).sqrt() * SPEED_SCALE);
    let count = if input.sheltered || intensity == 0.0 {
        0
    } else if input.quality >= LOW_DETAIL_QUALITY {
        10
    } else {
        20
    };
    let mut actions = Vec::with_capacity(count);
    let mut seed = state.seed;
    for record in state.records.iter_mut().take(count) {
        if !input.hold_timers {
            record.timer = f(f64::from(record.timer) - dt) as f32;
        }
        if f64::from(record.timer) <= 0.0 {
            record.timer = record.life;
            let (next, x) = scaled(seed, 1.0);
            let (next, y) = scaled(next, 1.0);
            seed = next;
            record.x = f(x) as f32;
            record.y = f(y) as f32;
            actions.push(Action::Reset);
        } else {
            record.y = f(FALL_SCALE * f64::from(record.fall) * dt + f64::from(record.y)) as f32;
            if f64::from(record.y) > 1.0 || f64::from(record.x) > 1.0 || f64::from(record.x) < 0.0 {
                record.timer = 0.0;
                actions.push(Action::Retire);
            } else {
                let direction = normalize([
                    f(f64::from(record.x) - 0.5),
                    f(f64::from(record.y) - RADIAL_BIAS),
                    0.0,
                ]);
                record.x = f(direction[0] * speed + f64::from(record.x)) as f32;
                actions.push(Action::Move);
            }
        }
    }
    state.count = count as u32;
    state.seed = seed;
    Stepped {
        count: count as u32,
        speed_factor: speed,
        actions,
    }
}

/// One of the quad's four vertices as `0x5C7AB0` builds them: stride 24, a
/// position, an `ARGB` colour and a UV.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub colour: u32,
    pub u: f32,
    pub v: f32,
}

/// What the pixel shader and the quad take from a record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawInputs {
    pub life_fraction: f32,
    /// `RAINDROPALPHA`.
    pub alpha: f32,
    /// `RAINDROPOFFSET`.
    pub offset: [f32; 4],
    pub width: f32,
    /// A strip: `(X, Y) (X + w, Y) (X, Y + w) (X + w, Y + w)`.
    pub vertices: [Vertex; 4],
}

/// `0x5C7AB0`'s numbers for a record (`0x6142C0` hands them over).
pub fn draw_inputs(record: &Splat) -> DrawInputs {
    let (x, y, timer, life, size) = (
        f64::from(record.x),
        f64::from(record.y),
        f64::from(record.timer),
        f64::from(record.life),
        f64::from(record.size),
    );
    let ratio = f(timer / life);
    // The width is stored; `RAINDROPOFFSET` keeps the wide product.
    let wide_size = size * SIZE_TO_WIDTH;
    let width = f(wide_size);
    let quarter = wide_size * QUARTER;
    let left = f(2.0 * x - 1.0);
    let top = f(1.0 - 2.0 * y);
    let right = f(left + width);
    let bottom = f(top + width);
    let vertex = |x: f64, y: f64, u: f32, v: f32| Vertex {
        x: x as f32,
        y: y as f32,
        z: 0.0,
        colour: 0xFFFF_FFFF,
        u,
        v,
    };
    DrawInputs {
        life_fraction: ratio as f32,
        alpha: f(ratio * ALPHA_SCALE) as f32,
        offset: [
            f(x - quarter) as f32,
            f(y + quarter) as f32,
            f(quarter) as f32,
            f(-quarter) as f32,
        ],
        width: width as f32,
        vertices: [
            vertex(left, top, 0.0, 0.0),
            vertex(right, top, 1.0, 0.0),
            vertex(left, bottom, 0.0, 1.0),
            vertex(right, bottom, 1.0, 1.0),
        ],
    }
}

/// The drops to draw this frame, in the order drawn (ascending, including
/// those whose alpha is 0), as `0x5C7AB0` takes them: none where the count
/// is 0.
pub fn visible(state: &Splats) -> &[Splat] {
    &state.records[..(state.count as usize).min(RECORDS)]
}

/// The three messages that toggle the option (`0x49C4C0`).
pub const TOGGLE_MESSAGES: [u32; 3] = [0x0C40_7210, 0x9120_409E, 0xB597_1BF1];
/// The value text's hashes: On and Off (`0x63C`, `0xCCFA`).
pub const ON_HASH: u32 = 0x63C;
pub const OFF_HASH: u32 = 0xCCFA;
/// `OPT_RAIN`'s language key hash, the row's label ("Rain Splatter" in
/// `English.bin`), `0x4CDDBEBB`.
pub const LABEL_HASH: u32 = 0x4CDD_BEBB;

/// What `0x49C4C0` answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionResult {
    pub value: u32,
    pub toggled: bool,
    pub value_text_hash: u32,
}

/// `0x49C4C0`: a toggle on one of the three messages, only where the
/// capability is set; the value text refreshes either way.
pub fn option(old: u32, message: u32, available: bool) -> OptionResult {
    let toggled = available && TOGGLE_MESSAGES.contains(&message);
    let value = if toggled { old ^ 1 } else { old };
    OptionResult {
        value,
        toggled,
        value_text_hash: if value != 0 { ON_HASH } else { OFF_HASH },
    }
}

/// `0x5BE870`: the option's default from the preset (`0x87099C`): off
/// through 3, on above.
pub fn option_default(preset: i32) -> bool {
    preset > 3
}

/// `0x5BE690`: the option's value clamped to the capability's maximum
/// (`0x876528`).
pub fn option_clamp(value: u32, maximum: u32) -> u32 {
    value.min(maximum)
}

/// `0x5CAAD0`'s `0x8707D2`: the camera drops are drawn in the game's state
/// 6 with the option and the particle system (`0x870CEC`) on.
pub fn post_gate(game_state: i32, rain_option: bool, particle_system: bool) -> bool {
    game_state == 6 && rain_option && particle_system
}

/// The drop shader's reference (`IDI_RAIN_DROP_FX`, the pixel program at
/// resource offset 1932): what the GPU program computes, kept as the
/// research evaluates it, for the tests and the program's source to be
/// held against.
pub mod reference {
    use super::{f, SCENE_GAIN};

    /// `RAINDROPPC` at `uv`: base mip, linear, clamped, texel centres at
    /// `(i + 0.5) / n`; each component stored.
    pub fn bilinear(rgba: &[u8], width: usize, height: usize, uv: [f64; 2]) -> [f64; 4] {
        let x = f(uv[0]) * width as f64 - 0.5;
        let y = f(uv[1]) * height as f64 - 0.5;
        let (ix, iy) = (x.floor(), y.floor());
        let (fx, fy) = (x - ix, y - iy);
        let (ix, iy) = (ix as i64, iy as i64);
        let texel = |a: i64, b: i64| -> [f64; 4] {
            let a = a.clamp(0, width as i64 - 1) as usize;
            let b = b.clamp(0, height as i64 - 1) as usize;
            std::array::from_fn(|k| f64::from(rgba[(b * width + a) * 4 + k]) / 255.0)
        };
        let q = [
            texel(ix, iy),
            texel(ix + 1, iy),
            texel(ix, iy + 1),
            texel(ix + 1, iy + 1),
        ];
        std::array::from_fn(|k| {
            f(q[0][k] * (1.0 - fx) * (1.0 - fy)
                + q[1][k] * fx * (1.0 - fy)
                + q[2][k] * (1.0 - fx) * fy
                + q[3][k] * fx * fy)
        })
    }

    /// What the shader makes of the displacement texel, the two uniforms
    /// and the scene lookup: the scene's UV and the raw RGBA (before the
    /// target's clamp and the blend).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Shaded {
        pub scene_uv: [f64; 2],
        pub raw_rgba: [f64; 4],
    }

    pub fn shader(
        displacement: [f64; 4],
        offset: [f64; 4],
        alpha: f64,
        scene: &dyn Fn([f64; 2]) -> [f64; 4],
    ) -> Shaded {
        let d = displacement.map(f);
        let o = offset.map(f);
        let alpha = f(alpha);
        let scene_uv = [f(d[1] * o[2] + o[0]), f(d[2] * o[3] + o[1])];
        let c = scene(scene_uv);
        Shaded {
            scene_uv,
            raw_rgba: [
                f(c[0] * f(SCENE_GAIN)),
                f(c[1] * f(SCENE_GAIN)),
                f(c[2] * f(SCENE_GAIN)),
                f(d[3] * alpha),
            ],
        }
    }

    /// The blend into the normalised `A8R8G8B8` target: the source clamped
    /// to `[0, 1]` by the format, `SRCALPHA / INVSRCALPHA` on RGB, the
    /// destination's alpha kept (write mask 7).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Blended {
        pub source: [f64; 4],
        pub rgba: [f64; 4],
        pub rgb_u8: [u32; 3],
    }

    pub fn blend(raw_rgba: [f64; 4], destination: [f64; 4]) -> Blended {
        let source = raw_rgba.map(|v| f(v).clamp(0.0, 1.0));
        let d = destination.map(f);
        let a = source[3];
        let rgb: [f64; 3] =
            std::array::from_fn(|k| f(source[k] * a + d[k] * (1.0 - a)).clamp(0.0, 1.0));
        Blended {
            source,
            rgba: [rgb[0], rgb[1], rgb[2], d[3]],
            rgb_u8: rgb.map(|c| (c * 255.0 + 0.5).floor() as u32),
        }
    }
}

/// Where the snapshot and the draws go (`0x5C7ADA`..`0x5C7B4D`): the
/// original keeps two render-target textures and a current index no draw
/// changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Backbuffer,
    Target(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Targets {
    pub draw: bool,
    /// `(source, destination)` of the copy that makes the snapshot, where
    /// one is made.
    pub copy: Option<(u32, u32)>,
    /// The texture the drops sample.
    pub sample: u32,
    pub output: Output,
    pub current_after: u32,
}

/// `0x5C7AB0`'s target plan for `count` drops.
pub fn targets(current: u32, last: bool, count: u32) -> Targets {
    if count == 0 {
        return Targets {
            draw: false,
            copy: None,
            sample: current,
            output: Output::Target(current),
            current_after: current,
        };
    }
    if last {
        return Targets {
            draw: true,
            copy: None,
            sample: current,
            output: Output::Backbuffer,
            current_after: current,
        };
    }
    let other = (current + 1) % 2;
    Targets {
        draw: true,
        copy: Some((current, other)),
        sample: other,
        output: Output::Target(current),
        current_after: current,
    }
}

/// `0x5C5F70`'s copy quad's half texel in a target of `width` by `height`
/// (`0x7A27CC`, `0x7A27D0`: -0.5 over the size, negated for the left and
/// top and taken from 1 for the right and bottom): left, top, right, bottom.
pub fn copy_half_texel(width: u32, height: u32) -> [f64; 4] {
    let hx = f(-0.5 / f64::from(width));
    let hy = f(-0.5 / f64::from(height));
    [f(-hx), f(-hy), f(1.0 - hx), f(1.0 - hy)]
}

#[cfg(test)]
mod tests {
    use super::reference::*;
    use super::*;

    /// A twenty drop frame as the weather runs it: nothing while dry or
    /// sheltered, ten drops on the lowest detail, all of them again once the
    /// rain has been seen, and a drop never outside the picture.
    #[test]
    fn a_rainy_run_keeps_its_drops_on_the_picture() {
        let mut state = initialize(0x1234_5678);
        let mut input = StepInput {
            dt: 0.033,
            camera_vector: [20.0, 0.0, 0.0],
            intensity: 0.0,
            sheltered: false,
            quality: 1,
            hold_timers: false,
        };
        assert_eq!(step(&mut state, &input).count, 0);
        input.intensity = 0.7;
        input.sheltered = true;
        assert_eq!(step(&mut state, &input).count, 0);
        input.sheltered = false;
        input.quality = LOW_DETAIL_QUALITY;
        assert_eq!(step(&mut state, &input).count, 10);
        input.quality = 1;
        for _ in 0..600 {
            assert_eq!(step(&mut state, &input).count, 20);
            for record in visible(&state) {
                assert!((-0.01..=1.01).contains(&record.x), "{record:?}");
                assert!(record.y >= 0.0 && record.y <= 1.0 + 0.2, "{record:?}");
            }
        }
        let live = visible(&state).iter().filter(|d| d.timer > 0.0).count();
        assert!(live > 0, "some drops are alive after ten seconds");
    }
}
