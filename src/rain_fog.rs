//! The regional fog and the sky's clock (N7 of `tools/research-next/NEXT.md`,
//! the packet `n7_fog_spec.json`): `0x614300`, `0x614?` (the rain's fog),
//! `0x613020`, `0x60F740` and `0x60FAA0`.
//!
//! **Fog** (`0x614300`, called at `0x5CB02D` before a frame's scene with the
//! destination `0x89E850`): four resources of `L4RA.BUN` (`regional_grid`):
//! `Normal Fog` and `Night Normal Fog`, eight `f32` fields a row (`0`
//! density, `1` the near distance, `2` to `4` the colour's red, green and
//! blue, `5` to `7` three more), the first 17 rows over 474 nodes, the second
//! 16 over 460; `Night Raining Fog`, two rows over eight bit nodes; and `Fog
//! Blend Distance`, one row and no tree, whose first field, 50, is the radius
//! the rain's query smooths over. The camera's x and y select a row in each
//! of the first two (`0x5FA660`, radius 50, each wrapper smoothing its own
//! row) and the clock's phase `p` blends them: `t = p` where the night flag
//! (`0x8A1C90`) is set, else `1 - p`, `b[k] = F(normal[k] t + F(night[k]
//! (1 - t)))`. The destination takes `b[5]`, `b[6]`, `b[7]`, `b[1]`, `b[0]`
//! and the colour packed as `0x80000000 | b[4] << 16 | b[3] << 8 | b[2]`.
//! Where the weather's intensity `r` is above 0 and `Night Raining Fog`
//! exists, its row (queried at the distance resource's radius) is blended in:
//! `F((1 - r) b + r rain)` for the five numbers, and the three colour
//! components as `trunc(rain r + (1 - r) b)` (the sums wide, no clamp), stored
//! to the weather object's colour words (`+0x4EDC`, `+0x4EE0`, `+0x4EE4`)
//! that the tint reads. Without either normal resource the destination and
//! the colours are left as they were; the debug (`0x8A1D70`) copies its own
//! numbers.
//!
//! **Clock** (`0x60FAA0`, at the end of a frame's scene, in state 6 once
//! enabled by `0x60F680`): the game's seconds, truncated, modulo 300 equal to
//! 60 turn mode 0 into 2 (so a transition every five minutes). With
//! transitions compiled on (`0x802958`) the first call asks for the sky
//! dome's assets; and only where the PC option `0x870D14` is exactly 1 the
//! modes run: 2 picks the next texture pair of the ring (two on, modulo 8)
//! and starts mode 4; 1 and 4 count up `elapsed` (stored `f32`, compared
//! wide) over 20 s (`0x802954`), the phase `0.5 q` (mode 1) or `0.5 q + 0.5`
//! (mode 4), `q = min(1, elapsed / 20)`; past 20 s mode 1 becomes 2 and mode 4
//! ends the transition: phase 0, mode 0, the night flag toggled.
//!
//! Arithmetic follows `tools/research-next/n7_fog.py`: wide intermediates, an
//! `f32` store at each of the instructions' stores.

use crate::native_math::f;
use crate::regional_grid::{regional, Grid, Query, Smoother};

/// The four resources, in the order the research and the native code read
/// them.
pub const NAMES: [&str; 4] = [
    "Normal Fog",
    "Night Normal Fog",
    "Night Raining Fog",
    "Fog Blend Distance",
];
/// The radius a regional query smooths over (`0x7A?`: `50`).
pub const DEFAULT_RADIUS: f64 = 50.0;

/// `0x800E18`, `0x800E1C`, `0x800E20`, `0x800E28`, `0x800E24`: what the
/// debug writes in place of the five numbers, and `0x800E34`, `0x800E30`,
/// `0x800E2C` its colour's channels.
const DEBUG_NUMBERS: [f32; 5] = [
    f32::from_bits(0x3F1E_B852),
    f32::from_bits(0x3E9E_B852),
    f32::from_bits(0x3FA6_6666),
    f32::from_bits(0x4354_0000),
    f32::from_bits(0x3F3D_70A4),
];
const DEBUG_COLOUR: [u32; 3] = [110, 105, 75];

/// `0x802954`: a transition's seconds. `0x7A83F0` (a double) the alpha's
/// scale.
const TRANSITION_SECONDS: f64 = 20.0;
const ALPHA_SCALE: f64 = 128.0;

/// `0x89E850`..`0x89E864`: the fog's destination: five numbers and the
/// packed colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Destination {
    /// `b[5]`, `b[6]`, `b[7]`, `b[1]` (the near distance), `b[0]` (the
    /// density).
    pub numbers: [f32; 5],
    pub colour: u32,
}

/// `0x613020`'s packing of three channels: the colour word the destination
/// and the weather's words carry, `0x80000000 | c << 16 | b << 8 | a` with
/// each channel's low 32 bits.
pub fn pack(channels: [u32; 3]) -> u32 {
    let [a, b, c] = channels;
    (((c | 0xFFFF_8000) << 8 | b) << 8) | a
}

/// What `blend` made.
#[derive(Clone, Debug, PartialEq)]
pub struct Blended {
    /// The destination was written.
    pub success: bool,
    pub destination: Destination,
    /// The weather object's three colour words, rewritten only by the
    /// rain's blend.
    pub weather_colour: [u32; 3],
    /// The normal and night rows blended, where they were.
    pub normal_fields: Option<[f64; 8]>,
    pub normal_weight: Option<f64>,
    pub night_weight: Option<f64>,
}

/// Everything `0x614300` reads, besides the destination's old value.
#[derive(Clone, Copy, Debug)]
pub struct BlendInput<'a> {
    pub normal: Option<&'a [f64]>,
    pub night: Option<&'a [f64]>,
    /// The clock's phase (`0x8A1C88`).
    pub phase: f64,
    /// The night flag (`0x8A1C90`).
    pub night_flag: bool,
    /// The weather's intensity `+0x1F0`.
    pub intensity: f64,
    pub rain: Option<&'a [f64]>,
    /// The debug (`0x8A1D70`).
    pub debug: bool,
}

fn truncated(x: f64) -> u32 {
    x.trunc() as i64 as u32
}

/// `0x614300` and `0x613020`: the fog's destination from the two rows (and
/// the rain's), keeping `prior` and `prior_colour` where it cannot.
pub fn blend(input: &BlendInput, prior: Destination, prior_colour: [u32; 3]) -> Blended {
    if input.debug {
        return Blended {
            success: true,
            destination: Destination {
                numbers: DEBUG_NUMBERS,
                colour: 0x8000_0000
                    | (DEBUG_COLOUR[0] << 16)
                    | (DEBUG_COLOUR[1] << 8)
                    | DEBUG_COLOUR[2],
            },
            weather_colour: prior_colour,
            normal_fields: None,
            normal_weight: None,
            night_weight: None,
        };
    }
    let (Some(normal), Some(night)) = (input.normal, input.night) else {
        return Blended {
            success: false,
            destination: prior,
            weather_colour: prior_colour,
            normal_fields: None,
            normal_weight: None,
            night_weight: None,
        };
    };
    let t = if input.night_flag {
        f(input.phase)
    } else {
        f(1.0 - f(input.phase))
    };
    let u = f(1.0 - t);
    let b: [f64; 8] = std::array::from_fn(|k| f(f(normal[k]) * t + f(f(night[k]) * u)));
    let mut numbers = [b[5], b[6], b[7], b[1], b[0]];
    let mut colour = pack([truncated(b[2]), truncated(b[3]), truncated(b[4])]);
    let mut weather_colour = prior_colour;
    let r = f(input.intensity);
    if r > 0.0 {
        if let Some(rain) = input.rain {
            let v = f(1.0 - r);
            for (j, k) in [5usize, 6, 7, 1, 0].into_iter().enumerate() {
                numbers[j] = f(v * numbers[j] + r * f(rain[k]));
            }
            weather_colour = [2usize, 3, 4].map(|k| truncated(f(rain[k]) * r + v * b[k]));
            colour = pack(weather_colour);
        }
    }
    Blended {
        success: true,
        destination: Destination {
            numbers: numbers.map(|v| v as f32),
            colour,
        },
        weather_colour,
        normal_fields: Some(b),
        normal_weight: Some(t),
        night_weight: Some(u),
    }
}

/// What a fog query did, for the tests.
#[derive(Clone, Debug, PartialEq)]
pub struct FogQueries {
    /// The rain's radius (`Fog Blend Distance`'s row 0 field 0, else 50).
    pub rain_radius: f64,
    pub distance_query: Option<Query>,
}

/// `0x614300`'s whole: the regional queries at `xy` (the camera's x and y)
/// through the four wrappers' memories `states` and the blend. Without both normal resources nothing is queried and the
/// destination stays. The rain's resources are asked only above intensity 0:
/// the distance by a plain query (no smoothing history), the rain row
/// through its own wrapper at that radius. `available` and `buffers` say
/// whether each wrapper has its resource and its row buffer.
#[allow(clippy::too_many_arguments)]
pub fn fog_at(
    grids: [Option<&Grid>; 4],
    states: &mut [Smoother; 4],
    xy: [f64; 2],
    phase: f64,
    night_flag: bool,
    intensity: f64,
    prior: Destination,
    prior_colour: [u32; 3],
    available: [bool; 4],
    buffers: [bool; 4],
) -> (Blended, FogQueries) {
    let none = FogQueries {
        rain_radius: DEFAULT_RADIUS,
        distance_query: None,
    };
    let (Some(normal), Some(night)) = (grids[0], grids[1]) else {
        return (
            blend(
                &BlendInput {
                    normal: None,
                    night: None,
                    phase,
                    night_flag,
                    intensity,
                    rain: None,
                    debug: false,
                },
                prior,
                prior_colour,
            ),
            none,
        );
    };
    if !available[0] || !available[1] {
        return (
            blend(
                &BlendInput {
                    normal: None,
                    night: None,
                    phase,
                    night_flag,
                    intensity,
                    rain: None,
                    debug: false,
                },
                prior,
                prior_colour,
            ),
            none,
        );
    }
    let normal_row = regional(
        normal,
        &mut states[0],
        xy[0],
        xy[1],
        DEFAULT_RADIUS,
        true,
        buffers[0],
    )
    .getter_values;
    let night_row = regional(
        night,
        &mut states[1],
        xy[0],
        xy[1],
        DEFAULT_RADIUS,
        true,
        buffers[1],
    )
    .getter_values;
    let mut rain_row = None;
    let mut queries = none;
    if f(intensity) > 0.0 {
        if let (Some(distance), true) = (grids[3], available[3]) {
            let found = distance.query(f(xy[0]), f(xy[1]));
            queries.rain_radius = f(distance.row(found.row)[0]);
            queries.distance_query = Some(found);
        }
        if let (Some(raining), true) = (grids[2], available[2]) {
            rain_row = Some(
                regional(
                    raining,
                    &mut states[2],
                    xy[0],
                    xy[1],
                    queries.rain_radius,
                    true,
                    buffers[2],
                )
                .getter_values,
            );
        }
    }
    let blended = blend(
        &BlendInput {
            normal: Some(&normal_row),
            night: Some(&night_row),
            phase,
            night_flag,
            intensity,
            rain: rain_row.as_deref(),
            debug: false,
        },
        prior,
        prior_colour,
    );
    (blended, queries)
}

/// The ring of eight texture hashes the clock walks two at a time
/// (`0x60F690`, from the names at `0x7A844C` and after): the sunrise band and
/// cap, the night's, the sunset's, then the night's again.
pub fn ring() -> [u32; 8] {
    use crate::sky::bstring_hash;
    [
        bstring_hash("SKY_SUNRISE_A"),
        bstring_hash("SKY_SUNRISE_A_CAP"),
        bstring_hash("SKY_NIGHT_A"),
        bstring_hash("SKY_NIGHT_A_CAP"),
        bstring_hash("SKY_SUNSET_A"),
        bstring_hash("SKY_SUNSET_A_CAP"),
        bstring_hash("SKY_NIGHT_A"),
        bstring_hash("SKY_NIGHT_A_CAP"),
    ]
}

/// The clock's memory (`0x8A1C88`..`0x8A1CA4` and `0x60F740`'s fields).
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    /// `+0x8C`: 0 idle, 1 and 4 counting, 2 to pick a pair, 3 held.
    pub mode: i32,
    /// `+0x88`: the phase the fog blends by.
    pub phase: f32,
    /// `+0x90`: the night flag's count, 0 or 1.
    pub night: i32,
    /// `+0x9C`: the transition's seconds so far.
    pub elapsed: f32,
    /// `+0x94`: the ring's index.
    pub texture_index: usize,
    /// `+0x80`, `+0x7C`, `+0x98`: the assets asked for, the first-call
    /// switch, and its latch.
    pub initialized: bool,
    pub initialize: bool,
    pub assets_latched: bool,
    /// `+0xA0`, `+0xA4`: the pair picked, 0 when none.
    pub selected: [u32; 2],
    /// `0x8A44E0`: the game's seconds modulo 300.
    pub remainder: i32,
    pub hashes: [u32; 8],
}

impl Clock {
    /// `0x60F740`: everything 0, `initialize` 1, not yet enabled, the ring
    /// resolved.
    pub fn new() -> Self {
        Clock {
            mode: 0,
            phase: 0.0,
            night: 0,
            elapsed: 0.0,
            texture_index: 0,
            initialized: false,
            initialize: true,
            assets_latched: false,
            selected: [0; 2],
            remainder: 0,
            hashes: ring(),
        }
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

/// What the clock reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockInput {
    /// `0x7FB718`, the game's seconds.
    pub seconds: f32,
    pub dt: f32,
    /// `0x8654A4 == 6`.
    pub game_driving: bool,
    /// `0x60F680` has enabled it.
    pub enabled: bool,
    /// `0x802958`.
    pub transitions: bool,
    /// `0x5BF1B0`: the PC option `0x870D14` is exactly 1.
    pub option_one: bool,
}

/// What a clock step did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockStep {
    /// The value `0x60FAA0` returns and `0x5CBAE6` discards: 128, or the
    /// alpha the transition's `q` makes.
    pub return_value: i32,
    /// The first call asked for the dome's assets (`0x60F710`).
    pub loaded_assets: bool,
}

/// `0x60FAA0`.
pub fn clock_step(clock: &mut Clock, input: &ClockInput) -> ClockStep {
    let mut alpha = 128;
    let mut loaded_assets = false;
    if !input.game_driving || !input.enabled {
        return ClockStep {
            return_value: alpha,
            loaded_assets,
        };
    }
    let seconds = f(f64::from(input.seconds)).trunc() as i64 as i32;
    clock.remainder = seconds % 300;
    if clock.remainder == 60 && clock.mode == 0 {
        clock.mode = 2;
    }
    if !input.transitions {
        return ClockStep {
            return_value: alpha,
            loaded_assets,
        };
    }
    if !clock.initialized && clock.initialize {
        clock.initialized = true;
        clock.assets_latched = true;
        loaded_assets = true;
    }
    if !input.option_one {
        return ClockStep {
            return_value: alpha,
            loaded_assets,
        };
    }
    match clock.mode {
        2 => {
            let i = clock.texture_index;
            clock.selected = [clock.hashes[i], clock.hashes[(i + 1) & 7]];
            clock.texture_index = (i + 2) & 7;
            clock.mode = 4;
            alpha = 0;
        }
        3 => alpha = 0,
        1 | 4 => {
            let elapsed = f(f64::from(clock.elapsed)) + f(f64::from(input.dt));
            clock.elapsed = f(elapsed) as f32;
            let q = (elapsed / TRANSITION_SECONDS).min(1.0);
            clock.phase = f(if clock.mode == 1 {
                0.5 * q
            } else {
                0.5 * q + 0.5
            }) as f32;
            alpha = if clock.mode == 1 {
                128 - (q * ALPHA_SCALE).trunc() as i32
            } else {
                (q * ALPHA_SCALE).trunc() as i32
            };
            if elapsed > TRANSITION_SECONDS {
                clock.elapsed = 0.0;
                if clock.mode == 1 {
                    clock.mode = 2;
                } else {
                    clock.phase = 0.0;
                    clock.mode = 0;
                    if clock.selected[0] != 0 {
                        clock.selected = [0, 0];
                    }
                    clock.night += 1;
                    if clock.night == 2 {
                        clock.night = 0;
                    }
                }
            }
        }
        _ => {}
    }
    ClockStep {
        return_value: alpha,
        loaded_assets,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A day's clock: a transition at 60 s of each five minutes runs the
    /// pair's two halves and flips the night flag.
    #[test]
    fn a_transition_runs_to_the_night_flag() {
        let mut clock = Clock::new();
        clock.initialized = true;
        let mut input = ClockInput {
            seconds: 59.0,
            dt: 0.5,
            game_driving: true,
            enabled: true,
            transitions: true,
            option_one: true,
        };
        clock_step(&mut clock, &input);
        assert_eq!(clock.mode, 0);
        input.seconds = 60.0;
        let first = clock_step(&mut clock, &input);
        assert_eq!((clock.mode, first.return_value), (4, 0));
        assert_eq!(clock.selected, [ring()[0], ring()[1]]);
        assert_eq!(clock.texture_index, 2);
        let mut ticks = 0;
        while clock.mode == 4 {
            input.seconds = 61.0 + ticks as f32 * 0.5;
            clock_step(&mut clock, &input);
            ticks += 1;
            assert!(ticks < 100);
        }
        assert_eq!(clock.mode, 0);
        assert_eq!((clock.phase, clock.night), (0.0, 1));
        assert_eq!(clock.selected, [0, 0]);
        // 20 s at half a second, and the step that passes it.
        assert_eq!(ticks, 41);
    }
}
