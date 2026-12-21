//! The screen-effects manager and what reads its layers (N60 of
//! `tools/research-next/NEXT.md`, the packets `n60_handover_spec.json`,
//! `n60_flash_spec.json` and `n60_nitrous_spec.json`; `RULINGS-CANON.md`
//! I3). Addresses are virtual addresses in `SPEED2.EXE`.
//!
//! **The manager** (`view+0x60`, built by `0x5E0260`): nine layers of 22
//! words from `+0x70` (`0x58` bytes a layer: colour `+0x70..+0x78`, alpha
//! `+0x7C`, intensity `+0x80`, callback `+0x84`, style `+0x88`), a state of
//! three words each from `+4` (mode, counter, active), a weight each at
//! `+0x388` and a clock at `+0x3AC`. Each layer is a [`Slot`], the type the
//! rain's tint already keeps for layer 2 (`rain_tint`).
//!
//! **A write** (`0x5D75E0` with a copy, the path every caller here takes):
//! the 22 words copied, the weight 1, the layer on and its counter back to 0
//! once past 5; then, with no callback or a layer already in mode 3, the
//! mode is the caller's, otherwise the callback runs at once (and sets the
//! mode itself); a layer not in mode 3 whose intensity is under 0.01
//! (`0x78425C`) goes off again. The weighted write (no copy) has no caller
//! in the port. **A preset** (`0x5D7720`) is a count, its layers, their 22
//! words and their modes; `0x5DBDD0` writes the three there are:
//!
//! | Preset | Layers (mode, callback) | Who applies it |
//! |---|---|---|
//! | 0, nitrous (`0x8768B8`) | 1 (1, intensity 1), 4 (2, `0x5D7770`), 5 (2, `0x5D7770`) | `0x5DBE80` each frame while the nitrous boosts and the car goes forward |
//! | 1, the flash (`0x8769DC`) | 0 (3, `0x5D7A60`, style 0) | an intro's `SCREEN_FLASH` (`0x5DBD70(1)`); the photo shoot's Take Picture (`0x4CF460` -> `0x501250`) |
//! | 2, Enhanced Contrast's (`0x876B00`) | 3 (2, intensity 0.5, `0x5D77F0`) | `0x5DBE80` every frame |
//!
//! `RULINGS-CANON.md` I3 has preset 2 fired once by `0x883E30`: the
//! instructions at `0x5DBEB3`..`0x5DBEDB` apply preset **1** when that flag
//! is set (nothing writes it nonzero) and preset 2 every frame.
//!
//! **The frame's end** (`0x5DBE80`, after the post effects at `0x5CBADC`):
//! the update `0x5D7580(1/30)` (the clock moves; each layer on counts up, a
//! mode 0 or 2 layer goes off, a mode 3 layer's callback runs), preset 2,
//! then the player's nitrous: stage (`0x59FA30`) 1 to 3, boosting rather
//! than purging (`0x5ECDB0` 0) and the forward speed (`+0x42C`) over 0
//! applies preset 0; boosting otherwise leaves it; not firing or purging
//! turns its layers off (`0x5DBD90(0)`).
//!
//! **The callbacks** (`0x5D7770`..`0x5D7AD0`):
//! - `0x5D7A60`, the flash: mode 3; at counter `c` under 6 the intensity
//!   and colour from `.data`'s tables (`0x800E54`, `0x800E6C`, `0x800E84`,
//!   `0x800E9C`, `4 (6 style + c)`), alpha 128; from 6 the intensity 0 and
//!   the layer off. Style 0 is 1, 1, 1, 0.7, 0.3, 0.1, all white.
//! - `0x5D7770`, the nitrous's layers 4 and 5: mode 2; the intensity
//!   `(x - 0.85) / (2 - 0.85)` over 0.85 (`0x800EC8`, `0x7844C0`), else 0,
//!   `x` the bottle's fill (`0x5925B0`, `car_nitrous::Bottle::fill`).
//! - `0x5D77F0`, layer 3's: mode 2, and its colour, alpha 128, intensity
//!   and FilterBlend (`+0x1C4..+0x1CC`) from the zones' row
//!   (`screen_contrast::Zones`, N89), which Enhanced Contrast reads.
//!
//! **The readers**: layers 0 and 2, the tint (`0x5C7860`, `rain_tint`;
//! option Tinting `0x870D04`); layer 1, Motion Blur (`0x5CC460`, option
//! `0x870CDC`): [`Blur`]; layer 3, Enhanced Contrast (`0x5C68D0`, not
//! `screen_contrast`); layer 4, Over Bright's strength and cutoff (`0x5BC180`):
//! [`Glow`]; layer 5 has no reader.

use crate::native_math::f;
use crate::rain_tint::{self, Slot};

/// The manager's layers.
pub const LAYERS: usize = 9;

/// `0x3D088889`: the update's step, 1/30 a call.
pub const STEP: f64 = 0.033_333_335_071_802_14;

/// `0x78425C`: a layer is on from this intensity.
const ACTIVE_FROM: f64 = 0.009_999_999_776_482_582;

/// The intensity's word.
const INTENSITY: usize = 4;
/// The alpha's word.
const ALPHA: usize = 3;

/// What runs on a layer's write and, in mode 3, its update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Callback {
    #[default]
    None,
    /// `0x5D7A60`.
    Flash,
    /// `0x5D7770`.
    Bottle,
    /// `0x5D77F0`.
    Zones,
}

/// The presets `0x5DBDD0` writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Nitrous = 0,
    Flash = 1,
    Zones = 2,
}

/// One layer of a preset.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PresetLayer {
    layer: usize,
    mode: u32,
    intensity: f64,
    callback: Callback,
}

impl Preset {
    /// `0x5DBDD0`'s writes; every other word is the table's zero.
    fn layers(self) -> &'static [PresetLayer] {
        const NITROUS: [PresetLayer; 3] = [
            PresetLayer {
                layer: 1,
                mode: 1,
                intensity: 1.0,
                callback: Callback::None,
            },
            PresetLayer {
                layer: 4,
                mode: 2,
                intensity: 0.0,
                callback: Callback::Bottle,
            },
            PresetLayer {
                layer: 5,
                mode: 2,
                intensity: 0.0,
                callback: Callback::Bottle,
            },
        ];
        const FLASH: [PresetLayer; 1] = [PresetLayer {
            layer: 0,
            mode: 3,
            intensity: 0.0,
            callback: Callback::Flash,
        }];
        const ZONES: [PresetLayer; 1] = [PresetLayer {
            layer: 3,
            mode: 2,
            intensity: 0.5,
            callback: Callback::Zones,
        }];
        match self {
            Preset::Nitrous => &NITROUS,
            Preset::Flash => &FLASH,
            Preset::Zones => &ZONES,
        }
    }
}

/// The flash's tables, style 0 (`0x800E54` the intensity, `0x800E6C`,
/// `0x800E84`, `0x800E9C` red, green and blue), the only style a preset
/// names.
const FLASH_INTENSITY: [f64; 6] = [
    1.0,
    1.0,
    1.0,
    0.699_999_988_079_071,
    0.300_000_011_920_929,
    0.100_000_001_490_116_12,
];
const FLASH_COLOUR: f64 = 255.0;

/// `0x800EC8`, `0x7844C0`: the bottle's fill over which layers 4 and 5
/// light, and its top.
const BOTTLE_FROM: f64 = 0.850_000_023_841_857_9;
const BOTTLE_TOP: f64 = 2.0;

/// What a callback reads of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct World {
    /// The player's bottle's fill (`0x5925B0`).
    pub fill: f32,
    /// The zones' row at the camera (`screen_contrast::Zones::update`): the
    /// tint's red, green and blue, the intensity and the three FilterBlend
    /// words; zeros with no table (`0x5D77F0`'s missing binding).
    pub zone: [f32; 7],
}

/// Layer 3's FilterBlend words (`+0xBC..+0xC4` of a layer).
pub const FILTER_BLEND: usize = 19;

/// The player's nitrous as `0x5DBE80` asks it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Nitrous {
    /// `0x59FA30`: 0 not firing, else 1 to 3.
    pub stage: usize,
    /// `0x5ECDB0` is 0: firing with the throttle and the speed to boost.
    pub boosting: bool,
    /// `+0x42C`: the forward speed.
    pub forward_speed: f32,
}

/// The manager.
#[derive(Clone, Debug, PartialEq)]
pub struct Manager {
    /// Each layer's words and state (`mode`, `age` the counter, `active`,
    /// `count` the weight).
    pub layers: [Slot; LAYERS],
    pub callbacks: [Callback; LAYERS],
    pub styles: [u32; LAYERS],
    /// `+0x3AC`.
    pub clock: f64,
}

impl Default for Manager {
    fn default() -> Self {
        Self::new()
    }
}

impl Manager {
    /// Nothing written: every layer off.
    pub fn new() -> Self {
        let mut empty = Slot::empty();
        empty.data[ALPHA] = 0.0;
        Manager {
            layers: std::array::from_fn(|_| empty.clone()),
            callbacks: [Callback::None; LAYERS],
            styles: [0; LAYERS],
            clock: 0.0,
        }
    }

    /// `0x5D75E0(layer, words, 1, mode)`: the words copied, the layer on.
    pub fn write(
        &mut self,
        layer: usize,
        words: [f64; 22],
        callback: Callback,
        style: u32,
        mode: u32,
        world: &World,
    ) {
        let slot = &mut self.layers[layer];
        slot.data = words;
        slot.count = 1;
        slot.active = 1;
        if slot.age > 5 {
            slot.age = 0;
        }
        self.callbacks[layer] = callback;
        self.styles[layer] = style;
        if callback == Callback::None || self.layers[layer].mode == 3 {
            self.layers[layer].mode = mode;
        } else {
            self.run(layer, world);
        }
        let slot = &mut self.layers[layer];
        if slot.mode != 3 && slot.data[INTENSITY] < ACTIVE_FROM {
            slot.active = 0;
        }
    }

    /// `0x5D7720`: each of a preset's layers written.
    pub fn apply(&mut self, preset: Preset, world: &World) {
        for entry in preset.layers() {
            let mut words = [0.0; 22];
            words[INTENSITY] = entry.intensity;
            self.write(entry.layer, words, entry.callback, 0, entry.mode, world);
        }
    }

    /// `0x5DBD90`: a preset's layers off.
    pub fn clear(&mut self, preset: Preset) {
        for entry in preset.layers() {
            self.layers[entry.layer].active = 0;
        }
    }

    /// `0x5D7580(dt)`: the clock, and each layer on counted, ended in mode 0
    /// or 2, called back in mode 3.
    pub fn update(&mut self, dt: f64, world: &World) {
        self.clock = f(self.clock + dt);
        for layer in 0..LAYERS {
            let slot = &mut self.layers[layer];
            if slot.active != 1 {
                continue;
            }
            slot.age = slot.age.wrapping_add(1);
            match slot.mode {
                0 | 2 => slot.active = 0,
                3 => self.run(layer, world),
                _ => {}
            }
        }
    }

    /// `0x5DBE80` for the player's view.
    pub fn frame_end(&mut self, nitrous: Nitrous, world: &World) {
        self.update(STEP, world);
        self.apply(Preset::Zones, world);
        if nitrous.stage != 0 && nitrous.boosting {
            if (1..=3).contains(&nitrous.stage) && nitrous.forward_speed > 0.0 {
                self.apply(Preset::Nitrous, world);
            }
        } else {
            self.clear(Preset::Nitrous);
        }
    }

    /// A layer's callback.
    fn run(&mut self, layer: usize, world: &World) {
        match self.callbacks[layer] {
            Callback::None => {}
            Callback::Flash => {
                let style = self.styles[layer] as usize;
                let slot = &mut self.layers[layer];
                slot.mode = 3;
                let c = slot.age as usize;
                if c < 6 && style == 0 {
                    slot.data[INTENSITY] = FLASH_INTENSITY[c];
                    slot.data[0] = FLASH_COLOUR;
                    slot.data[1] = FLASH_COLOUR;
                    slot.data[2] = FLASH_COLOUR;
                    slot.data[ALPHA] = 128.0;
                } else {
                    slot.data[INTENSITY] = 0.0;
                    slot.active = 0;
                }
            }
            Callback::Bottle => {
                let slot = &mut self.layers[layer];
                slot.mode = 2;
                let x = f64::from(world.fill);
                slot.data[INTENSITY] = if x > BOTTLE_FROM {
                    f((x - BOTTLE_FROM) / f(BOTTLE_TOP - BOTTLE_FROM))
                } else {
                    0.0
                };
            }
            Callback::Zones => {
                let slot = &mut self.layers[layer];
                slot.mode = 2;
                let row = world.zone.map(f64::from);
                slot.data[..3].copy_from_slice(&row[..3]);
                slot.data[ALPHA] = 128.0;
                slot.data[INTENSITY] = row[3];
                slot.data[FILTER_BLEND..FILTER_BLEND + 3].copy_from_slice(&row[4..7]);
            }
        }
    }

    /// Whether a layer is on (its state's third word).
    pub fn active(&self, layer: usize) -> bool {
        self.layers[layer].active != 0
    }

    /// A layer's intensity.
    pub fn intensity(&self, layer: usize) -> f64 {
        self.layers[layer].data[INTENSITY]
    }

    /// `0x5C7860` with `0x5CB7B0`'s gate: the tint's `0x00RRGGBB` from the
    /// rain's layer 2 (`rain_tint`, kept by `rain`) and this layer 0, where
    /// either is on and Tinting (`0x870D04`) is.
    pub fn tint(&self, rain: Option<&Slot>, tinting: bool) -> Option<u32> {
        let empty = Slot::empty();
        let layer2 = rain.unwrap_or(&empty);
        rain_tint::tint_gate(layer2, &self.layers[0], u32::from(tinting))
            .then(|| rain_tint::tint_color(layer2, &self.layers[0]).packed)
    }
}

/// `0x7FF7C0`, `0x7FF7C4`: Motion Blur's transition up and down a call.
const BLUR_UP: f64 = 0.200_000_002_980_232_24;
const BLUR_DOWN: f64 = 0.100_000_001_490_116_12;
/// `0x7A4070` (a double): the gap the transition moves past.
const BLUR_GAP: f64 = 0.003_921_568_627_450_98;
/// `0x7FF7B0`, `0x7FF7B4`: the speeds the rate runs between.
const BLUR_SLOW: f64 = 25.0;
const BLUR_FAST: f64 = 125.0;
/// `0x7A4068` (a double): the transition's share of the amount.
const BLUR_SHARE: f64 = 1.1;
/// `0x7FF7B8`: the amount's cap.
const BLUR_CAP: f64 = 0.649_999_976_158_142_1;
/// `0x7FF7BC`, `0x78A0EC`: the offsets' scale.
const BLUR_SCALE: f64 = 0.006_250_000_093_132_257_5;
const BLUR_STRETCH: f64 = 1.200_000_047_683_715_8;
/// `0x7A4060` (a double): the second pass's offsets.
const BLUR_SECOND: f64 = 4.0;
/// `0x784548`: 1/255, the least amount drawn.
const ONE_OVER_255: f64 = 0.003_921_568_859_368_563;
/// `0x7845A0`: under this speed the view has no direction.
const STILL: f64 = 9.999_999_747_378_752e-6;

/// What `0x5CC460` draws this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlurDraw {
    /// The transition after this call (`0x870900`).
    pub transition: f64,
    pub amount: f64,
    /// At least 1/255.
    pub draw: bool,
    /// The first pass's four offsets, then the second's (four times them).
    pub first: [f64; 4],
    pub second: [f64; 4],
    /// `floor(amount 255)`, the composite's blend factor's byte.
    pub factor: u32,
}

/// Motion Blur's state (`0x870900`), the one global `0x5CC460` keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blur {
    pub transition: f64,
}

impl Blur {
    /// `0x5CC460`'s controls: layer 1 `active` drives the transition toward
    /// 1 (0.2 a call up, 0.1 down, no clamp), the view's `speed` the rate
    /// between 25 and 125, and `spread` ([`spread`]) the offsets.
    pub fn step(&mut self, active: bool, speed: f64, spread: [f64; 4]) -> BlurDraw {
        let target = if active { 1.0 } else { 0.0 };
        let mut q = f(self.transition);
        let speed = f(speed);
        if (q - target).abs() > BLUR_GAP {
            q = if q <= target {
                f(q + BLUR_UP)
            } else {
                f(q - BLUR_DOWN)
            };
        }
        self.transition = q;
        let rate = if speed <= BLUR_SLOW {
            0.0
        } else if speed >= BLUR_FAST {
            1.0
        } else {
            (speed - BLUR_SLOW) / (BLUR_FAST - BLUR_SLOW)
        };
        let wide = q * BLUR_SHARE + rate;
        let amount = if wide > BLUR_CAP { BLUR_CAP } else { f(wide) };
        let scale = (q * 0.5 + 1.0) * amount * BLUR_SCALE;
        let first = spread.map(|x| f(f(x) * scale * BLUR_STRETCH));
        let second = first.map(|x| f(x * BLUR_SECOND));
        BlurDraw {
            transition: q,
            amount,
            draw: amount >= ONE_OVER_255,
            first,
            second,
            factor: (amount * 255.0).trunc() as u32,
        }
    }
}

/// `0x5CC460`'s view vector: the view's velocity (`view+0x40`'s
/// `+0x1E0..+0x1E8`) through its matrix as a four-vector with no
/// translation, normalised as four (`0x43D010`, no divide by w), and the
/// offsets' shape `[x + z, y + z, x - z, y - z]`; nothing under 1e-5.
/// `matrix` is row-vector, `out[j] = x m[j] + y m[4 + j] + z m[8 + j]`.
pub fn spread(velocity: [f64; 3], matrix: &[f64; 16]) -> ([f64; 4], f64) {
    let [x, y, z] = velocity.map(f);
    let speed = f((y * y + x * x + z * z).sqrt());
    let m = matrix.map(f);
    let q: [f64; 4] = std::array::from_fn(|j| f(z * m[8 + j] + y * m[4 + j] + x * m[j]));
    let length = (q[1] * q[1] + q[0] * q[0] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let n = if length == 0.0 {
        [1.0, 0.0, 0.0]
    } else {
        let inverse = 1.0 / length;
        [f(q[0] * inverse), f(q[1] * inverse), f(q[2] * inverse)]
    };
    let shape = if speed > STILL {
        [
            f(n[0] + n[2]),
            f(n[1] + n[2]),
            f(n[0] - n[2]),
            f(n[1] - n[2]),
        ]
    } else {
        [0.0; 4]
    };
    (shape, speed)
}

/// `0x5C5C00`'s four UV sets as a stretch and a shift of the quad's own
/// UVs, tap `j`: TL `(-j o0, -j o1)` to BR `(1 - j o2, 1 - j o3)`, so `u' =
/// u (1 + j (o0 - o2)) - j o0`, `v' = v (1 + j (o1 - o3)) - j o1`. Each
/// `[su, sv, ou, ov]`.
pub fn taps(offsets: [f64; 4]) -> [[f32; 4]; 4] {
    std::array::from_fn(|j| {
        let j = j as f64;
        [
            (1.0 + j * (offsets[0] - offsets[2])) as f32,
            (1.0 + j * (offsets[1] - offsets[3])) as f32,
            (-j * offsets[0]) as f32,
            (-j * offsets[1]) as f32,
        ]
    })
}

/// `0x7FF0FC`, `0x7FF100`: the glow's target at factor 0 and 1.
const GLOW_LOW: f64 = 0.200_000_002_980_232_24;
const GLOW_HIGH: f64 = 1.0;
/// `0x800B90`: the accumulator's share of the target a call.
const GLOW_SHARE: f64 = 0.200_000_002_980_232_24;
/// `0x7FF7C8`, `0x7A20A8`: the factor in the debug view and out of game.
const GLOW_DEBUG: f64 = 0.200_000_002_980_232_24;
const GLOW_FRONT_END: f64 = 0.449_999_988_079_071;
/// `0x7FF118`, `0x7FF11C`: the strength's byte at 0 and 1; `0x7FF120`,
/// `0x7FF124`: the cutoff's.
const BRIGHT_LOW: i32 = 10;
const BRIGHT_HIGH: i32 = 72;
const CUTOFF_LOW: i32 = 216;
const CUTOFF_HIGH: i32 = 62;

/// What `0x5BC100` leaves for the next frame's Over Bright.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlowOut {
    pub factor: f64,
    pub target: f64,
    pub accumulator: f64,
    /// `0x7FF114`: the strength's byte, in game the add's blend factor
    /// (`0x5CCB49`).
    pub brightness: i32,
    /// `0x7FF10C`: the cutoff's byte (`0x5C641B`).
    pub cutoff: i32,
    /// The bright pass's offset, `cutoff / 255 x 0.5`.
    pub shader_cutoff: f64,
}

/// Over Bright's smoothing (`0x876848`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glow {
    pub accumulator: f64,
}

impl Glow {
    /// `0x5BC180` after the post effects: the factor (0.2 in the debug view,
    /// 0.45 out of game, layer 4's intensity while it is on, else 0), its
    /// target `0.2 + 0.8 factor`, the accumulator a fifth of the way to it,
    /// and the strength and cutoff from it (`0x5BC100`).
    pub fn step(&mut self, in_game: bool, debug: bool, layer4: Option<f64>) -> GlowOut {
        let factor = if debug {
            GLOW_DEBUG
        } else if !in_game {
            GLOW_FRONT_END
        } else {
            layer4.map_or(0.0, f)
        };
        let target = f((GLOW_HIGH - GLOW_LOW) * factor + GLOW_LOW);
        let value = f((1.0 - GLOW_SHARE) * f(self.accumulator) + GLOW_SHARE * target);
        self.accumulator = value;
        let brightness =
            (f64::from(BRIGHT_HIGH - BRIGHT_LOW) * value + f64::from(BRIGHT_LOW)).trunc() as i32;
        let cutoff =
            (f64::from(CUTOFF_HIGH - CUTOFF_LOW) * value + f64::from(CUTOFF_LOW)).trunc() as i32;
        GlowOut {
            factor,
            target,
            accumulator: value,
            brightness,
            cutoff,
            shader_cutoff: f(f64::from(cutoff) * ONE_OVER_255 * 0.5),
        }
    }

    /// Where the accumulator settles at a held factor: the target.
    pub fn settled(in_game: bool, layer4: Option<f64>) -> GlowOut {
        let mut glow = Glow::default();
        let mut out = glow.step(in_game, false, layer4);
        for _ in 0..200 {
            out = glow.step(in_game, false, layer4);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flash lasts six frames, 1, 1, 1, 0.7, 0.3, 0.1. A second one
    /// while the layer is in mode 3 copies the preset's zero words and runs
    /// no callback: a frame at 0, then on from the counter it had, which
    /// restarts only once past 5.
    #[test]
    fn a_flash_lasts_six_frames() {
        let world = World::default();
        let mut manager = Manager::new();
        manager.apply(Preset::Flash, &world);
        let mut seen = Vec::new();
        while manager.active(0) {
            seen.push(manager.intensity(0) as f32);
            manager.frame_end(Nitrous::default(), &world);
        }
        assert_eq!(seen, [1.0, 1.0, 1.0, 0.7, 0.3, 0.1]);
        manager.apply(Preset::Flash, &world);
        assert_eq!(manager.layers[0].age, 0);
        assert_eq!(manager.intensity(0), 0.0);
        manager.update(STEP, &world);
        manager.update(STEP, &world);
        manager.apply(Preset::Flash, &world);
        assert_eq!(manager.layers[0].age, 2);
        assert_eq!(manager.intensity(0), 0.0);
        manager.update(STEP, &world);
        assert!((manager.intensity(0) - 0.7).abs() < 1e-6);
    }

    /// Preset 2 each frame leaves layer 3 on at its zone's intensity and in
    /// mode 2; the nitrous's layers come with the boost and go with the
    /// purge.
    #[test]
    fn the_frame_end_keeps_its_presets() {
        let world = World {
            fill: 1.0,
            zone: [0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0],
        };
        let mut manager = Manager::new();
        manager.frame_end(Nitrous::default(), &world);
        assert!(manager.active(3));
        assert_eq!(manager.layers[3].mode, 2);
        assert!((manager.intensity(3) - 0.5).abs() < 1e-9);
        let boost = Nitrous {
            stage: 1,
            boosting: true,
            forward_speed: 20.0,
        };
        manager.frame_end(boost, &world);
        assert!(manager.active(1));
        assert_eq!(manager.layers[1].mode, 1);
        // A full bottle: (1 - 0.85) / 1.15.
        assert!(!manager.active(4) || manager.intensity(4) > 0.13);
        assert!((manager.intensity(4) - 0.15 / 1.15).abs() < 1e-6);
        // Mode 1 holds through an update; the purge ends it.
        manager.update(STEP, &world);
        assert!(manager.active(1));
        assert!(!manager.active(4));
        let purge = Nitrous {
            boosting: false,
            ..boost
        };
        manager.frame_end(purge, &world);
        assert!(!manager.active(1));
        // Boosting backwards leaves the layer as it was.
        manager.frame_end(boost, &world);
        let backwards = Nitrous {
            forward_speed: -1.0,
            ..boost
        };
        manager.frame_end(backwards, &world);
        assert!(manager.active(1));
    }

    /// Under 0.85 of a bottle layer 4 stays off; an overfilled one lights it.
    /// N89: preset 2's callback writes the zones' row into layer 3, mode
    /// 2, alpha 128 (the subway underpass's Sunrise row,
    /// `n89_callback_spec.json`), and the layer is on for the next frame.
    #[test]
    fn the_zones_write_layer_three() {
        let mut manager = Manager::new();
        let world = World {
            fill: 0.0,
            zone: [175.0, 204.0, 150.0, 0.823, 0.4, 0.8, 0.15],
        };
        manager.frame_end(Nitrous::default(), &world);
        let slot = &manager.layers[3];
        assert!(manager.active(3) && slot.mode == 2);
        assert_eq!(
            slot.data[..5],
            [175.0, 204.0, 150.0, 128.0, f64::from(0.823f32)]
        );
        assert_eq!(
            slot.data[FILTER_BLEND..FILTER_BLEND + 3],
            [0.4f32, 0.8, 0.15].map(f64::from)
        );
        // No table: zeros, the intensity under 0.01, the layer off.
        manager.frame_end(Nitrous::default(), &World::default());
        assert!(!manager.active(3));
    }

    #[test]
    fn the_bottle_lights_layer_four_past_085() {
        let mut manager = Manager::new();
        manager.apply(
            Preset::Nitrous,
            &World {
                fill: 0.5,
                ..Default::default()
            },
        );
        assert!(!manager.active(4));
        manager.apply(
            Preset::Nitrous,
            &World {
                fill: 2.0,
                ..Default::default()
            },
        );
        assert!(manager.active(4));
        assert!((manager.intensity(4) - 1.0).abs() < 1e-6);
    }

    /// At rest in game the glow settles at strength 22 and cutoff 185, not
    /// the first frame's 170 and 205 (`.data`); in a shop's set the cutoff
    /// settles at 129 (its strength stays 80, `0x7875B8`).
    #[test]
    fn the_glow_settles_where_the_original_leaves_it() {
        let game = Glow::settled(true, None);
        assert_eq!((game.brightness, game.cutoff), (22, 185));
        let shop = Glow::settled(false, None);
        assert_eq!(shop.cutoff, 129);
        let full = Glow::settled(true, Some(1.0));
        assert_eq!((full.brightness, full.cutoff), (71, 62));
    }

    /// The taps' stretch reproduces `0x5C5C00`'s corners.
    #[test]
    fn the_taps_move_the_corners() {
        let o = [0.01, 0.02, -0.03, -0.04];
        let t = taps(o);
        assert_eq!(t[0], [1.0, 1.0, 0.0, 0.0]);
        for (j, tap) in t.iter().enumerate() {
            let j = j as f32;
            let corner = |u: f32, v: f32| [u * tap[0] + tap[2], v * tap[1] + tap[3]];
            let tl = corner(0.0, 0.0);
            let br = corner(1.0, 1.0);
            assert!((tl[0] + j * 0.01).abs() < 1e-6 && (tl[1] + j * 0.02).abs() < 1e-6);
            assert!((br[0] - (1.0 + j * 0.03)).abs() < 1e-6);
            assert!((br[1] - (1.0 + j * 0.04)).abs() < 1e-6);
        }
    }
}
