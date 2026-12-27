//! The weather (item 38 and N7 of `tools/research-next/NEXT.md`, W6 of
//! `tools/research-open/OPEN.md`): when and where it rains, how hard, and
//! what the rain's sound does with it. Everything else about the rain (the
//! drops on the lens, the streaks in the air, the fog, the wet road) reads
//! the one number this makes, the weather's intensity, `+0x1F0` of the view's
//! weather object (`0x61E150`, `0x5C2F90`).
//!
//! **Source** (`0x61E380`, `0x6134E0`): the camera's x and y find a row of
//! the `Rain` resource (`regional_grid`, `L4RA.BUN`'s `0x1CFB0`: seven rows
//! of `(intensity, threshold)`, no interpolation between them). An
//! oscillator of the game's seconds and the camera's x,
//! `|cos(x / 50 + seconds)| * 0.5 + 0.5` with the angle in degrees through
//! the game's polynomial (`0x43C2B0`), gates the row: its intensity where
//! `threshold >= oscillator`, else 0. So the same place goes wet and dry on a
//! six minute cycle, and the places on it drift 50 m a degree.
//!
//! **Intensity** (`0x61F120` at `0x61F349`): the target is recomputed
//! each frame where the resource exists (`0x8A1F34`), times 0.125 on the
//! quality setting's 3 and up (`0x5B98A0`); the stored intensity then moves
//! `(target - old) / (1 / dt)` of the way, to 0 under 0.01 on a target of 0
//! and no higher than 1. It is not run in a frame of 9 ms or less, nor
//! outside the driving state, and `g_RainEnable`'s twin `0x7FAA50` at 0
//! forces it to 0. The visual fade `+0x509C` (the wet road's projected
//! effects, `0x490920`) rises 0.05 and falls 0.0015 a frame to 1 while the
//! previous intensity was not 0.
//!
//! **Sound** (`0x474770`, `0x461750`, `0x461840`, `0x4618C0`): the rain's
//! sound controller reads the intensity each tick; above 0.001 it starts the
//! `FX_Weather` event, at or under it asks for a deferred stop that releases
//! after 10 s; above 0.25, every 25 to 44 s of game time and 33 ticks later,
//! the `THUNDERSTRM` speech, variant 1 under 0.5 and 2 above. Rain is not
//! positioned, and the intensity picks the trigger, not the event's gain.
//!
//! Arithmetic follows `tools/research-open/w6_weather.py`: wide (`f64`)
//! intermediates with an `f32` store wherever the instructions store.

use crate::ai_driver::sine16;
use crate::regional_grid::Grid;
use crate::sky::bstring_hash;

/// The resource's name (`0x7A9408`) and `bStringHash`.
pub const RAIN_NAME: &str = "Rain";
pub const RAIN_HASH: u32 = 0x001C_8929;

/// `0x7A67BC`: the camera's x over this is the oscillator's phase offset in
/// degrees; `0x7A67B8`: the game's seconds over this, the other part.
const X_DIVISOR: f64 = 50.0;
const TIME_DIVISOR: f64 = 1.0;
/// `0x784238`: degrees to an angle word is this over 360 (`0x401020`).
const WORD_SCALE: f64 = 65_536.0;
/// `0x7A8734`: a frame this short or shorter runs no weather.
const MIN_DT: f64 = 0.008_999_999_612_569_809;
/// `0x788164`: the target's scale on the lowest detail.
const LOW_DETAIL_SCALE: f64 = 0.125;
/// `0x78425C`: the intensity under which a target of 0 lands on 0.
const SNAP: f64 = 0.009_999_999_776_482_582;
/// `0x78435C`: above this the rain's sound starts.
const SOUND_START: f64 = 0.001_000_000_047_497_451_3;
/// `0x78B020`, `0x7864E0` (doubles): the thunder's least intensity and the
/// variant split.
const THUNDER_MIN: f64 = 0.25;
const THUNDER_SPLIT: f64 = 0.5;
/// `0x7A67C0`, `0x7A67C4`: the fade's rates up and down.
const FADE_RISE: f64 = 0.050_000_000_745_058_06;
const FADE_FALL: f64 = 0.001_500_000_013_038_516;
/// `0x784268`: the game clock's tick, seconds.
const TICK_SECONDS: f64 = 0.000_250_000_011_874_362_8;
/// The quality setting (`0x5B98A0`, `0x8707DC`) from which the original
/// draws less rain: 3 and up.
pub const LOW_DETAIL_QUALITY: i32 = 3;

/// `x` as an `f32` stores it.
fn f(x: f64) -> f64 {
    f64::from(x as f32)
}

/// `0x57A192`: the game's seconds from its tick count, `F(ticks * 0.00025)`.
pub fn game_seconds(ticks: i32) -> f32 {
    f(f64::from(ticks) * TICK_SECONDS) as f32
}

/// The oscillator (`0x6134E0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oscillator {
    pub value: f64,
    /// The phase in degrees, where it was measured.
    pub degrees: Option<f64>,
    /// The angle word, where it was measured.
    pub angle: Option<u16>,
}

/// `0x6134E0`: 0 where `8A1D48` disables it (the rain then falls wherever
/// the grid has a row), 1 where `89E7E6` forces it (nowhere), else the
/// cycle.
pub fn oscillator(x: f64, time: f64, disabled: bool, forced: bool) -> Oscillator {
    if disabled {
        return Oscillator {
            value: 0.0,
            degrees: None,
            angle: None,
        };
    }
    if forced {
        return Oscillator {
            value: 1.0,
            degrees: None,
            angle: None,
        };
    }
    let degrees = f(f(x) / X_DIVISOR + f(time) / TIME_DIVISOR);
    // `_ftol` hands back the low word of its signed 64 bit truncation;
    // `0x401020` then divides it as a signed 32 bit number.
    let word = (degrees * WORD_SCALE).trunc() as i64 as i32;
    let angle = i64::from(word / 360);
    let value = f((sine16(angle + 16_384) * 0.5 + 0.5).abs());
    Oscillator {
        value,
        degrees: Some(degrees),
        angle: Some((angle & 0xFFFF) as u16),
    }
}

/// What `0x61E380` found at a point.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// The grid's row there.
    pub row: usize,
    pub oscillator: Oscillator,
    pub value: f64,
}

/// `0x61E380`: the grid's row at `(x, y)` gated by the oscillator.
pub fn target(grid: &Grid, x: f64, y: f64, time: f64, disabled: bool, forced: bool) -> Target {
    let found = grid.row_at(x, y);
    let oscillator = oscillator(x, time, disabled, forced);
    let row = grid.row(found);
    let value = if row[1] >= oscillator.value {
        row[0]
    } else {
        0.0
    };
    Target {
        row: found,
        oscillator,
        value,
    }
}

/// How the intensity step went.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Retain,
    Disabled,
    Update,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub intensity: f64,
    pub target: f64,
    pub wide: Option<f64>,
    pub action: Action,
}

/// What the intensity step reads besides the numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gates {
    /// `0x8654A4 == 6`.
    pub driving: bool,
    /// `0x571250`: the frozen branch.
    pub frozen: bool,
    /// `0x7FAA50`.
    pub enabled: bool,
    /// `0x8A1F34`: the resource exists.
    pub manager: bool,
    /// `0x5B98A0`.
    pub quality: i32,
    /// `0x803A10`, 1 as compiled.
    pub transition: f64,
}

impl Default for Gates {
    fn default() -> Self {
        Gates {
            driving: true,
            frozen: false,
            enabled: true,
            manager: true,
            quality: 1,
            transition: 1.0,
        }
    }
}

/// `0x61F120` from `0x61F349`: the stored intensity a frame later.
pub fn intensity_step(old: f64, target: f64, dt: f64, gates: Gates) -> Step {
    let (old, mut target, dt, transition) = (f(old), f(target), f(dt), f(gates.transition));
    if !gates.driving || gates.frozen || dt.abs() <= MIN_DT {
        return Step {
            intensity: old,
            target,
            wide: None,
            action: Action::Retain,
        };
    }
    if !gates.enabled {
        return Step {
            intensity: 0.0,
            target,
            wide: None,
            action: Action::Disabled,
        };
    }
    if gates.manager && gates.quality >= LOW_DETAIL_QUALITY {
        target = f(target * LOW_DETAIL_SCALE);
    }
    let wide = old + (target - old) / ((1.0 / dt) * transition);
    let mut stored = f(wide);
    if target == 0.0 && wide < SNAP {
        stored = 0.0;
    }
    if stored > 1.0 {
        stored = 1.0;
    }
    Step {
        intensity: stored,
        target,
        wide: Some(wide),
        action: Action::Update,
    }
}

/// The weather object's numbers (`0x61E150`, 20 KB in the original, of
/// which these four are the weather's): the intensity `+0x1F0`, the target
/// `+0x5094`, the visual fade `+0x509C` and its target `+0x5098`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub intensity: f32,
    pub target: f32,
    pub fade: f32,
    pub fade_target: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Weather {
            intensity: 0.0,
            target: 0.0,
            fade: 0.0,
            fade_target: 0.0,
        }
    }
}

/// One frame's inputs.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub dt: f32,
    /// The game's seconds (`0x7FB718`).
    pub seconds: f32,
    /// The camera's x and y (`0x5F0C50`).
    pub camera_xy: [f32; 2],
    /// The `Rain` resource, where this region has one.
    pub grid: Option<&'a Grid>,
    pub gates: Gates,
    /// `0x8A1D48` and `0x89E7E6`: the oscillator off, or forced on.
    pub oscillator_disabled: bool,
    pub oscillator_forced: bool,
}

/// What `update` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// Not the driving state, or a frame of 9 ms or less: nothing ran, and
    /// the original's `0x61F120` returns before the precipitation's draw.
    Skipped,
    /// `0x7FAA50` at 0: the intensity forced to 0 and the fade to 1.
    Disabled,
    /// A normal frame.
    Updated,
    /// The frozen branch: the weather and its animation retained.
    Frozen,
}

impl Weather {
    /// `0x61F120`'s weather part, once a frame. The camera drops' step
    /// (`0x6140F0`) must run before it, on the intensity it had.
    pub fn update(&mut self, frame: &Frame) -> Ran {
        let gates = frame.gates;
        if !gates.driving {
            return Ran::Skipped;
        }
        if gates.frozen {
            return Ran::Frozen;
        }
        if f64::from(frame.dt).abs() <= MIN_DT {
            return Ran::Skipped;
        }
        if !gates.enabled {
            self.intensity = 0.0;
            self.fade = 1.0;
            return Ran::Disabled;
        }
        // The fade's target from the intensity it was before this frame.
        self.fade_target = if self.intensity == 0.0 { 0.0 } else { 1.0 };
        let rate = if f64::from(self.fade) < f64::from(self.fade_target) {
            FADE_RISE
        } else {
            FADE_FALL
        };
        self.fade =
            f((f64::from(self.fade_target) - f64::from(self.fade)) * rate + f64::from(self.fade))
                as f32;
        if let Some(grid) = frame.grid {
            let found = target(
                grid,
                f64::from(frame.camera_xy[0]),
                f64::from(frame.camera_xy[1]),
                f64::from(frame.seconds),
                frame.oscillator_disabled,
                frame.oscillator_forced,
            );
            self.target = found.value as f32;
            if gates.quality >= LOW_DETAIL_QUALITY {
                self.target = f(f64::from(self.target) * LOW_DETAIL_SCALE) as f32;
            }
        }
        let step = intensity_step(
            f64::from(self.intensity),
            f64::from(self.target),
            f64::from(frame.dt),
            Gates {
                // The target above has taken the detail setting already.
                manager: false,
                ..gates
            },
        );
        self.intensity = step.intensity as f32;
        Ran::Updated
    }
}

/// `0x6139B0`'s caller's `0x61F349` store of the intensity: the rain's
/// intensity as the sound reads it (the same number, `0x474770` at
/// `0x4747A0`).
pub fn sound_intensity(weather: &Weather) -> f32 {
    weather.intensity
}

/// The rain sound controller's memory (`0x4746D0`, size `0xD4`): whether its
/// `FX_Weather` event exists, whether a stop is deferred and its countdown,
/// the event's six fields, the last two intensities, and the thunder's
/// clock.
#[derive(Clone, Debug, PartialEq)]
pub struct Lifecycle {
    pub event: bool,
    pub stopping: bool,
    pub countdown: f32,
    pub fields: [i64; 6],
    pub intensity: f32,
    pub previous: f32,
    pub elapsed: f32,
    pub next_time: f32,
    pub sequence: u32,
    pub requested: u32,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Lifecycle {
            event: false,
            stopping: false,
            countdown: 0.0,
            fields: [0; 6],
            intensity: 0.0,
            previous: 0.0,
            elapsed: 0.0,
            next_time: 0.0,
            sequence: 0,
            requested: 0,
        }
    }
}

/// What the controller asked of the sound system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// `0x461750`: the event made, its six fields zero.
    CreateWeather,
    /// `0x461840`: the deferred stop, the stop word (`IN5`) set.
    PushStop,
    /// `0x4852A0`: a `THUNDERSTRM` speech, variant 1 or 2.
    Thunder(u8),
    /// `0x474720`: the event released.
    Release,
}

/// What `0x474770` reads besides the intensity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// `0x8900D8`'s first word: 1 returns at once.
    pub mode: i32,
    /// `0x8A329C` and `0x88EC68`: either set holds the thunder off.
    pub gate_a: bool,
    pub gate_b: bool,
    /// `0x46C9A0`: the speech channel is busy.
    pub speech_busy: bool,
    /// `0x46C790 == 1`: the speech manager is ready.
    pub speech_ready: bool,
    /// `0x89E7B0`: 8 refuses the speech.
    pub special: i32,
}

impl Default for Context {
    fn default() -> Self {
        Context {
            mode: 4,
            gate_a: false,
            gate_b: false,
            speech_busy: false,
            speech_ready: true,
            special: 0,
        }
    }
}

/// The game's shared draw (`0x43C1C0`) for a bound: the old state's
/// remainder and the state moved on, the generator of `0x7EA624`.
pub fn random_one(seed: u32, bound: u32) -> (u32, u32) {
    let (next, drawn) = crate::native_math::bounded(seed, bound);
    (drawn, next)
}

impl Lifecycle {
    /// `0x474770` once a tick with the weather's `intensity` and the tick's
    /// `dt`. `seed` is the shared generator, moved on only where the thunder
    /// draws its next time. Returns what was asked of the sound system.
    pub fn step(
        &mut self,
        intensity: f32,
        dt: f32,
        context: &Context,
        seed: &mut u32,
    ) -> Vec<Sound> {
        let mut asked = Vec::new();
        if context.mode == 1 {
            return asked;
        }
        let dt = f(f64::from(dt));
        let intensity = f(f64::from(intensity));
        self.previous = self.intensity;
        self.intensity = intensity as f32;
        if intensity > SOUND_START {
            if !self.event {
                self.event = true;
                self.stopping = false;
                self.fields = [0; 6];
                asked.push(Sound::CreateWeather);
            }
        } else if self.event && !self.stopping {
            self.stopping = true;
            self.countdown = 10.0;
            self.fields[5] = 1;
            asked.push(Sound::PushStop);
        }
        self.elapsed = f(f64::from(self.elapsed) + dt) as f32;
        if intensity > THUNDER_MIN
            && !context.gate_a
            && !context.gate_b
            && f64::from(self.elapsed) > f64::from(self.next_time)
        {
            if self.sequence == 0 {
                self.elapsed = 0.0;
                if !context.speech_busy {
                    if self.requested == 1 {
                        self.requested = 0;
                    }
                    if self.requested != 1
                        && !matches!(context.mode, 2 | 3 | 7)
                        && context.special != 8
                        && context.speech_ready
                    {
                        self.requested = 1;
                        asked.push(Sound::Thunder(if intensity >= THUNDER_SPLIT {
                            2
                        } else {
                            1
                        }));
                    }
                    let (draw, next) = random_one(*seed, 20);
                    *seed = next;
                    self.next_time = f(25.0 + f64::from(draw)) as f32;
                    self.sequence += 1;
                }
            } else {
                self.sequence += 1;
                if self.sequence > 32 {
                    self.sequence = 0;
                }
            }
        }
        if self.stopping {
            let wide = f64::from(self.countdown) - dt;
            self.countdown = f(wide) as f32;
            if wide < 0.0 {
                self.event = false;
                self.stopping = false;
                asked.push(Sound::Release);
            }
        }
        asked
    }

    /// `0x461890`: the second exported number, `Rain2`: the event exists
    /// and no stop is deferred. The mix map's fades read it.
    pub fn rain2(&self) -> bool {
        self.event && !self.stopping
    }

    /// `0x461750`'s direct creation, as the research traces it (`0x474720`
    /// releasing an existing event first and not recreating it).
    pub fn create(&mut self, allocation: bool) -> &'static str {
        if self.event {
            self.event = false;
            self.stopping = false;
            return "release_existing_without_recreate";
        }
        self.event = allocation;
        self.stopping = false;
        if allocation {
            self.fields = [0; 6];
            "create_six_zero_fields"
        } else {
            "allocation_null"
        }
    }
}

/// What `0x4618C0` writes into the event's fields: the selector and channel
/// 1 for a context whose `+0xAC` is set and whose `+0xA8` is the second or
/// fourth view, else 0; the channel's gain clamped; pitch `IN3` 7000; the
/// stop word kept. `None` where the event is absent.
pub fn fields(
    context_ac: bool,
    context_view: i32,
    gains: [i32; 2],
    stop_word: i64,
    event: bool,
) -> Option<[i64; 6]> {
    if !event {
        return None;
    }
    let channel = usize::from(context_ac && matches!(context_view, 2 | 4));
    Some([
        channel as i64,
        0,
        i64::from(gains[channel].clamp(0, 32_767)),
        7_000,
        0,
        stop_word,
    ])
}

/// `0x475482`: the NIS stream's exported number 5, the rain mix's third
/// global external: 1 where the stream's first word is 2.
pub fn nis_stream_export(mode: Option<i32>) -> i32 {
    i32::from(mode == Some(2))
}

/// The name's `bStringHash` as `0x43DB50` computes it for `0x60B780`.
pub fn name_hash(name: &str) -> u32 {
    bstring_hash(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional_grid::test_support::{game_file, query_matches, rain_grid};

    /// The stateful frame against the packet's single steps: the fade's
    /// rates, the frozen and disabled frames, and a rain that comes and goes
    /// with the oscillator.
    #[test]
    fn the_weather_object_runs_a_frame() {
        let grid = Grid {
            hash: RAIN_HASH,
            bounds: [-100.0, -100.0, 100.0, 100.0],
            stride: 8,
            field_types: vec![0, 0],
            field_offsets: vec![0, 4],
            // A threshold above the oscillator's top (it reaches 1.0000018).
            rows: vec![vec![0.8, 2.0]],
            nodes: vec![[0, 0, 0, 0]],
        };
        let mut weather = Weather::default();
        let frame = |seconds: f32, gates: Gates| Frame {
            dt: 0.5,
            seconds,
            camera_xy: [0.0, 0.0],
            grid: Some(&grid),
            gates,
            oscillator_disabled: false,
            oscillator_forced: false,
        };
        // A row that always passes: the target is its intensity.
        assert_eq!(weather.update(&frame(0.0, Gates::default())), Ran::Updated);
        assert_eq!(weather.target, 0.8);
        assert!(weather.intensity > 0.0 && weather.intensity < 0.8);
        let first = weather.intensity;
        weather.update(&frame(1.0, Gates::default()));
        assert!(weather.intensity > first);
        assert!(weather.fade > 0.0);
        // The frozen branch keeps everything.
        let held = weather;
        let frozen = Gates {
            frozen: true,
            ..Gates::default()
        };
        assert_eq!(weather.update(&frame(2.0, frozen)), Ran::Frozen);
        assert_eq!(weather, held);
        // A frame of 9 ms or less runs nothing.
        let mut short = frame(2.0, Gates::default());
        short.dt = 0.009;
        assert_eq!(weather.update(&short), Ran::Skipped);
        assert_eq!(weather, held);
        // Disabled: the intensity 0, the fade 1.
        let off = Gates {
            enabled: false,
            ..Gates::default()
        };
        assert_eq!(weather.update(&frame(2.0, off)), Ran::Disabled);
        assert_eq!((weather.intensity, weather.fade), (0.0, 1.0));
        // The lowest detail takes an eighth of the target.
        let mut low = Weather::default();
        let detail = Gates {
            quality: 3,
            ..Gates::default()
        };
        low.update(&frame(0.0, detail));
        assert_eq!(low.target, 0.1);
    }

    /// The bundle's own Rain resource drives a plausible cycle at the
    /// first row's middle: wet in some seconds of a six minute cycle, dry in
    /// others, never more than the row's intensity.
    #[test]
    fn the_bundles_rain_cycles() {
        let Some(bundle) = game_file("nfsu2/TRACKS/L4RA.BUN") else {
            return;
        };
        let grids = crate::regional_grid::parse_bundle(&bundle);
        let grid = crate::regional_grid::find(&grids, RAIN_NAME).expect("Rain");
        let (mut wet, mut dry) = (0, 0);
        for second in 0..360 {
            let found = target(grid, -2000.0, -1000.0, f64::from(second), false, false);
            assert!(found.value <= 0.95 + 1e-9);
            if found.value > 0.0 {
                wet += 1;
            } else {
                dry += 1;
            }
        }
        assert!(wet > 0 && dry > 0, "wet {wet} dry {dry}");
    }
}
