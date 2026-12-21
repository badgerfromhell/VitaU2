//! The AEMS layer: the engine's steady voices out of its `ENG_MB` bank, and
//! the original's engine mixer, which sets them and the two Ginsu recordings
//! against each other (item 37; `tools/research-run43/AEMS.md` and
//! `AEMS_PORT.md`).
//!
//! Three parts, each the original's:
//!
//! - **The samples**: the bank's BNKl slots, EA-XA v2 (`0x734BF4`), decoded
//!   once at load in the integer form of the executable's filter. Every slot
//!   loops over its whole length and its seam is stored as PCM, so a decoded
//!   slot wrapped at its loop end is exact.
//! - **The graph**: per voice, a window on the sound's rpm, eased, crossfaded
//!   by load, levelled by the master and the voice's gain, then gated and
//!   faded (the bank's compiled graph, traced into [`crate::aems_data`]).
//! - **The mixer**: the controller that turns the physics rpm and the pedal
//!   into the graph's inputs and the Ginsu's levels (`0x470540`, `0x4701A0`,
//!   `0x46F610`, `0x45D190`), with the rev limiter's own loop (slot 8), which
//!   is the original's answer to item 61.
//!
//! A gear change holds the rpm, the load and the level while it runs
//! ([`crate::gear_change`], `SFXCTL_Shifting`), as the engine's controller
//! takes them (`0x46F7D0`, `0x45C710`, `0x45C6C0`, `0x45C7A0`); the level it
//! gives scales both mixers' levels, over 32,767 in the dual one and 32,000
//! in the single (`0x470844`, `0x4704B1`).
//!
//! The acceleration transient ([`crate::accel_trans`], `SFXCTL_AccelTrans`,
//! S13 step 5) flares `x` at a launch and a throttle stab, for the player
//! and the racers: while it holds, the engine's `x` is its fader and the
//! load average its raw load (`0x46F7D0`, `0x45C710`), and the player's
//! mixers take their accel targets, the share gate down in a stab
//! (`0x4705FC`, `0x47063D`; `0x470208`, `0x470279`). The change of `x`
//! their shares are mixed by follows it too (`0x45D0A0`): the engine's own
//! change while it holds, the physics' filling the average in a stab, so a
//! launch is voiced with the moving mix the flare earns. The hybrid motor's
//! `+0x74` there is the transient (its attach `0x470150`: id 4) and the
//! `+0xC8` it reads the transient's state, which N72 had read as the
//! physics gear: the shares are not sent straight to their targets in
//! neutral. The player's rate limit on `x` (`0x46F9D0`, `0x46F7D0`) is
//! armed with the transient idle and the engine's last `x` at or under
//! 2,500, where until S13 step 5 this mixer held every fall over 2,500 to
//! 60 an update.
//!
//! Read since (research note N72): the graph's time unit is the millisecond
//! (its callbacks every 20 ms, `0x724C20`, `0x721DE6`); the engine channel's
//! gain is the engine object's channel 0 in the mix map (`0x473E78`); the
//! shifting controller runs before the engine's (`0x47F660`); a
//! fresh voice starts at its stream's first sample (`0x7331B8`), which is
//! every engine bank's loop start; the cruise blips' gate and draws; the
//! limiter free only with no change running, whatever the gear (`0x46F610`);
//! and a changed level ramped over its first 16 frames (`engine_audio::ramp`,
//! `0x728957`). A voice's samples are read through the mixer's linear
//! interpolator ([`lerp32`], `0x7337D0`), which its quality 25 installs on
//! every lane (`0x729DD2`, `0x72D369`); N72 read that branch the wrong way
//! round, and from 2026-10-20 to the push's group 34 the voices went through
//! the four-point cubic of quality 50 and over ([`cubic`], `0x733388`).
//!
//! The engine channel's gain goes into the levels before the one sum, as
//! the original's (MIX G1): the player's update `0x474310` writes IN4/IN5
//! as `(M * channel0 >> 15) - 32767` and IN25 as `lim_loop * channel0 >> 15`,
//! its Ginsu writers `0x473E60`/`0x474030` hand each recording
//! `(g * channel0 >> 15) >> 8`, and a racer's `0x4610F0` writes its IN4/IN5
//! from its own channel the same way ([`Mixer::set_channel`]). Until
//! 2026-10-20 the port took the channel as full here and applied it, with
//! Engine Volume, on the port after the engine's mix was clipped: the
//! measured clipping (run 0178).
//!
//! Taken, and so labelled: the controller at 60 Hz (the original updates on
//! each accepted sound tick past 15 ms with the frame's own dt, `0x483BD0`:
//! at the Vita's 30 fps half as often; the port keeps the PC's 60); the
//! share gate's and the targets' modes in a change (`0x4702EF`, `0x47068C`;
//! the gas picks the targets there) and with the car's gearbox changing
//! (`0x5ECD70`); the owner as 1 (`+0x64`, the receiver's 0 to 3 from the
//! car's flags, `0x4593B0`).

use crate::accel_trans::{self, AccelTrans};
use crate::aems_data::{self, Bank, Pitch, Role, Table};
use crate::car_audio::{DualGinsu, EngineData};
use crate::gear_change::{EngineTerms, GearChange, Reading};
use crate::sound_tables::GearRecord;

/// The controller's step, seconds (taken: the original's update rate is not
/// read).
pub const CONTROLLER_STEP_S: f32 = 1.0 / 60.0;

/// `x`, the engine's speed on the 1,000..10,000 scale, over which the limiter
/// state starts (`0x46F610`).
const LIMITER_X: f32 = 9_800.0;
/// The engine's last `x` at or under which the player's rate limit on `x` is
/// armed (`0x46F9D0`, `0x7885D0`).
const RATE_LIMIT_FROM_X: f32 = 2_500.0;
/// The most `x` may rise and fall in one update (`0x46F7D0`).
const RATE_LIMIT_UP: f32 = 999.0;
const RATE_LIMIT_DOWN: f32 = 60.0;
/// The tachometer's wobble at the limiter, on `x`'s scale (`0x78AAAC`), and
/// its step an update (`0x46F8F7`): `+0x124` climbs to it and falls back to
/// 0 by the step while the limiter holds (`0x46F8E1`..`0x46F967`).
const TACH_WOBBLE: f32 = 200.0;
const TACH_WOBBLE_STEP: f32 = 50.0;
/// `0x78A290`: one over `x`'s span, as an `f32`.
const X_SPAN_INVERSE: f32 = 1.0 / 9_000.0;
/// The most the smoothed load moves toward the pedal in one update.
const LOAD_STEP: f32 = 30.0;
/// The pedal, in percent, over which the mixer counts as on the throttle.
const ON_THROTTLE: f32 = 30.0;
/// The most a share moves toward its target in one update.
const SHARE_STEP: f32 = 0.2;
/// `0x788620`: the share of the physics' change of `x` that fills the
/// mixers' average as an up change's second phase starts (`0x45D148`).
const UP_SECOND_SHARE: f32 = 0.2;
/// The single mixer takes its shut-throttle shares at or under this.
const SINGLE_SHUT_THROTTLE: f32 = 5.0;
/// Where the limiter takes the engine and the limiter's loop (`0x7885EC..`).
const LIMITER_LEVEL: f32 = 0.15;
const LIMITER_LOOP: f32 = 0.85;
/// The limiter's fades, ms: in, down to its level and up to its loop, and
/// out again for each unit left to go.
const LIMITER_DUCK_MS: f32 = 450.0;
const LIMITER_LOOP_MS: f32 = 120.0;
const LIMITER_EXIT_MS: f32 = 50.0;
/// The engine channel's gain at full: the engine object's channel 0 (0 to
/// 32,767, `0x45E390`'s low 15 bits) without the mix maps (ours: the
/// original always has them).
pub const CHANNEL_FULL: i32 = 32_767;
/// A voice's pitch: 4,096 is its slot's own rate.
pub const PITCH_ONE: i32 = 4_096;

// ---------------------------------------------------------------- samples

const PCM_FRAME: u8 = 0xEE;
const PCM_FRAME_BYTES: usize = 1 + 2 * 2 + 28 * 2;
const XA_FRAME_BYTES: usize = 1 + 14;
const FRAME_SAMPLES: usize = 28;
/// The filter's coefficients, 256 times `0x819668` and `0x819678`.
const C1: [i32; 4] = [0, 240, 460, 392];
const C2: [i32; 4] = [0, 0, -208, -220];

/// `count` samples of EA-XA v2 from `offset`: a PCM frame (`0xEE`) sets the
/// history and gives 28 samples as stored; any other gives 28 from its
/// nibbles through the filter, each rounded to 16 bits and fed back.
pub fn decode(data: &[u8], offset: usize, count: usize) -> Option<Vec<i16>> {
    let mut out = Vec::with_capacity(count + FRAME_SAMPLES);
    decode_frames(data, offset, count, &mut History::default(), &mut out)?;
    Some(out)
}

/// EA-XA v2's filter history, which a stream's blocks carry from one to the
/// next (`nis_audio`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub y1: i32,
    pub y2: i32,
}

/// [`decode`]'s frames from `offset` into `out` until `count` more samples
/// are out, through `history`; the last frame's overflow is dropped. `None`
/// when a frame's bytes run out first, the frames before it kept.
pub fn decode_frames(
    data: &[u8],
    mut offset: usize,
    count: usize,
    history: &mut History,
    out: &mut Vec<i16>,
) -> Option<()> {
    let end = out.len() + count;
    while out.len() < end {
        let header = *data.get(offset)?;
        if header == PCM_FRAME {
            let frame = data.get(offset..offset + PCM_FRAME_BYTES)?;
            let word = |at: usize| i16::from_be_bytes([frame[at], frame[at + 1]]);
            history.y1 = i32::from(word(1));
            history.y2 = i32::from(word(3));
            out.extend((0..FRAME_SAMPLES).map(|index| word(5 + 2 * index)));
            offset += PCM_FRAME_BYTES;
            continue;
        }
        let frame = data.get(offset..offset + XA_FRAME_BYTES)?;
        let (k, shift) = (usize::from(header >> 4), u32::from(header & 0x0F));
        let (c1, c2) = (*C1.get(k)?, *C2.get(k)?);
        for index in 0..FRAME_SAMPLES {
            let byte = frame[1 + index / 2];
            let nibble = if index % 2 == 0 {
                byte >> 4
            } else {
                byte & 0x0F
            };
            let code = (i32::from(nibble) << 28) >> 28;
            let value = (((code << 20) >> shift) + c1 * history.y1 + c2 * history.y2 + 128) >> 8;
            let y = value.clamp(-32_768, 32_767);
            out.push(y as i16);
            history.y2 = history.y1;
            history.y1 = y;
        }
        offset += XA_FRAME_BYTES;
    }
    out.truncate(end);
    Some(())
}

/// One BNKl slot, decoded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slot {
    pub rate: u32,
    pub samples: Vec<i16>,
    pub loop_start: usize,
    /// Inclusive.
    pub loop_end: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The slots of an `ABKC` engine bank (`AEMS_PORT.md` section 1): the BNKl's
/// offset at `+0x20`, its slot count at `B + 6`, each slot's self-relative
/// patch pointer at `B + 0x14 + 4i`, and the patch's tagged big-endian
/// records up to `0xFF`.
pub fn parse_bank(bytes: &[u8]) -> Option<Vec<Option<Slot>>> {
    if bytes.get(..4)? != b"ABKC" {
        return None;
    }
    let bnkl = u32_at(bytes, 0x20)? as usize;
    if bytes.get(bnkl..bnkl + 4)? != b"BNKl" {
        return None;
    }
    let count = usize::from(u16_at(bytes, bnkl + 6)?);
    let mut slots = Vec::with_capacity(count);
    for index in 0..count {
        let at = bnkl + 0x14 + 4 * index;
        let relative = u32_at(bytes, at)? as usize;
        if relative == 0 {
            slots.push(None);
            continue;
        }
        let patch = at + relative;
        if bytes.get(patch..patch + 4)? != b"PT\0\0" {
            return None;
        }
        let mut tags = [None::<u32>; 256];
        let mut q = patch + 4;
        loop {
            let tag = *bytes.get(q)?;
            if tag == 0xFF {
                break;
            }
            if tag == 0xFD {
                q += 1;
                continue;
            }
            let length = usize::from(*bytes.get(q + 1)?);
            let value = bytes
                .get(q + 2..q + 2 + length)?
                .iter()
                .fold(0u32, |value, byte| (value << 8) | u32::from(*byte));
            tags[usize::from(tag)] = Some(value);
            q += 2 + length;
        }
        let samples_count = tags[0x85]? as usize;
        let data = bnkl + tags[0x88]? as usize;
        let samples = decode(bytes, data, samples_count)?;
        let last = samples_count.checked_sub(1)?;
        let loop_start = (tags[0x86].unwrap_or(0) as usize).min(last);
        let loop_end = match tags[0x87] {
            Some(end) if end as usize > loop_start => (end as usize).min(last),
            _ => last,
        };
        slots.push(Some(Slot {
            rate: tags[0x84].unwrap_or(22_050),
            samples,
            loop_start,
            loop_end,
        }));
    }
    Some(slots)
}

// ------------------------------------------------------------------ graph

/// `0x7204F3`: `x` clamped and offset, then either the value at it or, with
/// a scale, the neighbours lerped at `f32(x * scale)` and rounded to nearest,
/// ties to even as the x87 does.
pub fn lookup(table: &Table, x: i32) -> i32 {
    let values = table.values;
    let last = values.len().saturating_sub(1);
    let x = x.clamp(table.x0, table.x1) - table.x0;
    if table.scale == 1.0 {
        return values[(x as usize).min(last)];
    }
    let position = f64::from((f64::from(x) * f64::from(table.scale)) as f32);
    let i = ((position - 0.5).round_ties_even() as i64).clamp(0, last as i64) as usize;
    let j = (i + 1).min(last);
    let value = f64::from(values[i]) + f64::from(values[j] - values[i]) * (position - i as f64);
    value.round_ties_even() as i32
}

/// The graph's `mul2s` (`0x720767`): `a b / 32767` through float32, rounded.
pub fn mul(a: i32, b: i32) -> i32 {
    let scale = f64::from(1.0f32 / 32_767.0);
    let product = (f64::from(a) * f64::from(b) * scale) as f32;
    f64::from(product).round_ties_even() as i32
}

/// What the graph reads each tick (`0x474310`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    /// The sound's rpm, the row's `min_rpm` to `max_rpm`.
    pub in1: i32,
    /// The load, 0 to 1,024.
    pub in3: i32,
    /// The AEMS level, 0 to 32,767 (`IN5 + 32767`).
    pub master: i32,
    /// The limiter loop's level.
    pub in25: i32,
    /// IN16, the pitch's detune and Doppler (-16,383 to 16,383): an AI
    /// engine's (`0x4610F0`); the player's 0.
    pub in16: i32,
}

/// One voice's standing between ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VoiceState {
    pub fade: f32,
    target: i32,
    /// Fade units a millisecond.
    rate: f32,
    pub playing: bool,
    /// Where in its slot the voice is, in samples.
    pub position: f64,
    /// This tick's level, 0 to 32,767, and pitch (4,096 is 1).
    pub level: i32,
    pub pitch: i32,
}

/// A voice's level before its gate (`V`): its window eased, its side of the
/// load crossfade, the master and its gain; the limiter's loop at its own.
pub fn voice_level(bank: &Bank, voice: &aems_data::Voice, inputs: Inputs) -> i32 {
    match voice.role {
        Role::Empty => 0,
        Role::Limiter => mul(inputs.in25, voice.gain),
        Role::Shut | Role::Open => {
            let [lo, peak, hi] = voice.window;
            let divide = |a: i32, b: i32| if b == 0 { 0 } else { a / b };
            let triangle = if inputs.in1 < peak {
                divide((inputs.in1 - lo) * 32_767, peak - lo).max(0)
            } else {
                (32_767 - divide((inputs.in1 - peak) * 32_767, hi - peak)).max(0)
            };
            let easing = &aems_data::EASING[usize::from(bank.easing).min(1)];
            let eased = lookup(easing, triangle);
            let shut = lookup(&aems_data::LOAD, inputs.in3);
            let side = if voice.role == Role::Shut {
                shut
            } else {
                (32_767 - shut).max(0)
            };
            mul(mul(mul(eased, side), inputs.master), voice.gain)
        }
    }
}

/// A voice's pitch, 4,096 its slot's own rate: `P = IN1 * 4096 / base` by
/// the voice's operation.
pub fn voice_pitch(bank: &Bank, voice: &aems_data::Voice, in1: i32) -> i32 {
    voice_pitch_at(bank, voice, in1, 0)
}

/// [`voice_pitch`] with IN16: `P = min(round((IN1 x 4096 / base) x (IN16 +
/// 16000) / 16000), 32767)` (`AEMS.md`).
pub fn voice_pitch_at(bank: &Bank, voice: &aems_data::Voice, in1: i32, in16: i32) -> i32 {
    let p = in1 * PITCH_ONE / bank.pitch_base_rpm.max(1);
    let p = if in16 == 0 {
        p
    } else {
        (f64::from(p) * f64::from(in16 + 16_000) / 16_000.0).round() as i32
    }
    .min(32_767);
    match voice.pitch {
        Pitch::Native => PITCH_ONE,
        Pitch::Mul(k) => p * k,
        Pitch::Div(k) => {
            if k == 0 {
                0
            } else {
                p / k
            }
        }
        Pitch::Const(k) => k,
    }
}

/// One graph tick of `ms`: every voice's level and pitch, its gate and its
/// fade, and whether it plays.
pub fn tick(bank: &Bank, voices: &mut [VoiceState; 8], inputs: Inputs, ms: f32) {
    for (voice, state) in bank.voices.iter().zip(voices.iter_mut()) {
        if voice.role == Role::Empty {
            *state = VoiceState::default();
            continue;
        }
        let level = voice_level(bank, voice, inputs);
        let target = if level >= aems_data::GATE_ON_LEVEL {
            32_767
        } else {
            0
        };
        if target != state.target {
            state.target = target;
            state.rate = (target as f32 - state.fade) / aems_data::FADE_TIME;
        }
        let reach = state.rate * ms;
        state.fade = if reach >= 0.0 {
            (state.fade + reach).min(target as f32)
        } else {
            (state.fade + reach).max(target as f32)
        };
        let fade = state.fade.round() as i32;
        if fade >= aems_data::PLAY_MIN_FADE {
            state.playing = true;
        } else {
            state.playing = false;
            state.position = 0.0;
        }
        state.level = if state.playing { mul(level, fade) } else { 0 };
        state.pitch = voice_pitch_at(bank, voice, inputs.in1, inputs.in16);
    }
}

// ------------------------------------------------------------------ mixer

/// What the mixer needs of a car, fixed while it runs.
#[derive(Clone, Copy)]
pub struct Setup {
    pub row: &'static EngineData,
    /// The decel row, when the row runs the dual mixer.
    pub dual: Option<&'static DualGinsu>,
    /// The engine's idle and limiter, rpm.
    pub idle: f32,
    pub limit: f32,
}

impl Setup {
    /// The dual mixer `0x470540` runs 41 of the 43 rows; the other two run the
    /// single `0x4701A0`.
    pub fn dual(&self) -> Option<&'static DualGinsu> {
        self.dual.filter(|_| self.row.use_dual_ginsu != 0)
    }
}

/// A linear fader (`0x46B100`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fader {
    value: f32,
    target: f32,
    /// Units a second.
    speed: f32,
}

impl Fader {
    fn at(value: f32) -> Self {
        Self {
            value,
            target: value,
            speed: 0.0,
        }
    }

    fn start(&mut self, target: f32, ms: f32) {
        self.target = target;
        if ms <= 0.0 {
            self.value = target;
            self.speed = 0.0;
        } else {
            self.speed = (target - self.value).abs() / (ms / 1000.0);
        }
    }

    fn advance(&mut self, seconds: f32) {
        let reach = self.speed * seconds;
        self.value = if self.target >= self.value {
            (self.value + reach).min(self.target)
        } else {
            (self.value - reach).max(self.target)
        };
    }
}

/// The target when within `most`, else `most` toward it.
/// A share toward its target (`0x4703C2`, `0x470727`): by at most 0.2 an
/// update with the gate up, else straight to it (`0x470494`, `0x4707B1`).
fn share_step(value: f32, target: f32, gate: bool) -> f32 {
    if gate {
        step_toward(value, target, SHARE_STEP)
    } else {
        target
    }
}

fn step_toward(value: f32, target: f32, most: f32) -> f32 {
    if (target - value).abs() <= most {
        target
    } else {
        value + most.copysign(target - value)
    }
}

/// The mixer's outputs after a step: the graph's inputs and the two Ginsu
/// levels, out of 32,767.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Levels {
    /// The sound's rpm, which the Ginsu players are steered by as well.
    pub in1: f32,
    pub inputs: Inputs,
    pub g_accel: i32,
    pub g_decel: i32,
}

/// The cruise blips (`0x470940`, `0x46F580`; research note N72,
/// `n72_cruise_spec.json`): an update is eligible over 30 mph with the
/// engine's `x` within 30 of itself and strictly more than 3 s since the
/// last update that was not (a speed or steadiness failure stamps the
/// clock; waiting does not). Each eligible update ticks a countdown that
/// starts at 0; at 0 it is reseeded `60 + rand(150)` and a blip starts:
/// `25 + rand(100)` ms, `25 + rand(100.0)` high, up and back down over that
/// time each through the squared taper. The draws are the original's
/// generator (`0x43C1C0`, `0x43C1F0`, `native_math`) on a state of the
/// blip's own (the original shares one state with every caller).
#[derive(Clone, Debug)]
pub struct CruiseBlip {
    /// Physics `+0x5C`, `+0x78`: seconds, and the last ineligible update's.
    elapsed: f32,
    last_ineligible: f32,
    /// Physics `+0xC2`.
    countdown: u32,
    phase: BlipPhase,
    amount: f32,
    duration_ms: i32,
    fader: crate::gear_change::Fader,
    seed: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlipPhase {
    Waiting,
    Rising,
    Falling,
}

/// The blip's thresholds (`0x470940`: `0x784478`, `0x787ADC`; `0x46F580`:
/// `0x7885E4`, `0x7885E8`).
const BLIP_SPEED_MPH: f32 = 30.0;
const BLIP_STEADY_DX: f32 = 30.0;
const BLIP_STEADY_S: f32 = 3.0;
const BLIP_COUNTDOWN: u32 = 60;
const BLIP_COUNTDOWN_RANGE: u32 = 150;
const BLIP_LEAST: f32 = 25.0;
const BLIP_RANGE: f32 = 100.0;

impl Default for CruiseBlip {
    fn default() -> Self {
        Self {
            elapsed: 0.0,
            last_ineligible: 0.0,
            countdown: 0,
            phase: BlipPhase::Waiting,
            amount: 0.0,
            duration_ms: 0,
            fader: crate::gear_change::Fader::default(),
            seed: 0x2545_F491,
        }
    }
}

impl CruiseBlip {
    /// `0x43C1C0(n)`.
    fn bounded(&mut self, n: u32) -> u32 {
        let (seed, value) = crate::native_math::bounded(self.seed, n);
        self.seed = seed;
        value
    }

    /// `0x43C1F0(range)`, wide.
    fn scaled(&mut self, range: f32) -> f64 {
        let (seed, value) = crate::native_math::scaled(self.seed, f64::from(range));
        self.seed = seed;
        value
    }

    /// `0x470940`'s gate and countdown for one update: whether a blip is
    /// asked for (the engine's `+0x152`).
    fn countdown(&mut self, dt: f32, speed_mph: f32, dxa: f32) -> bool {
        self.elapsed += dt;
        if !(speed_mph > BLIP_SPEED_MPH && dxa.abs() < BLIP_STEADY_DX) {
            self.last_ineligible = self.elapsed;
            return false;
        }
        if f64::from(self.elapsed) <= f64::from(self.last_ineligible) + f64::from(BLIP_STEADY_S) {
            return false;
        }
        let mut blip = false;
        if self.countdown == 0 {
            self.countdown = BLIP_COUNTDOWN + self.bounded(BLIP_COUNTDOWN_RANGE);
            blip = true;
        }
        self.countdown -= 1;
        blip
    }

    /// One update at `speed_mph` with the engine's mean change of `x`;
    /// returns what to add to `x`.
    pub fn step(&mut self, dt: f32, speed_mph: f32, dxa: f32) -> f32 {
        if self.countdown(dt, speed_mph, dxa) {
            // `0x46F580`: the length first, then the height.
            self.duration_ms = BLIP_LEAST as i32 + self.bounded(BLIP_RANGE as u32) as i32;
            self.amount = (f64::from(BLIP_LEAST) + self.scaled(BLIP_RANGE)) as f32;
            self.fader.set(0.0, self.amount, self.duration_ms, 6);
            self.phase = BlipPhase::Rising;
            return self.fader.value;
        }
        match self.phase {
            BlipPhase::Waiting => {}
            BlipPhase::Rising => {
                self.fader.step(dt);
                if self.fader.done {
                    self.fader.set(self.amount, 0.0, self.duration_ms, 6);
                    self.phase = BlipPhase::Falling;
                }
            }
            BlipPhase::Falling => {
                self.fader.step(dt);
                if self.fader.done {
                    self.phase = BlipPhase::Waiting;
                }
            }
        }
        match self.phase {
            BlipPhase::Waiting => 0.0,
            _ => self.fader.value,
        }
    }
}

/// `HybridMotor +0xC4`: the four-update average of the change of `x` that
/// both mixers share by and the cruise blip's steadiness reads (its mean,
/// `+0xD0`). Made full of zeros (`0x579F20(4)`, `0x576A10(0)` at
/// `0x45CE89`), so its count is always 4: a push (`0x576970`) replaces the
/// oldest slot, a fill (`0x576A10`) sets all four and keeps the cursor, and
/// the mean is the slots summed in order over 4 (`0x576910`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct DeltaAverage {
    slots: [f32; 4],
    cursor: usize,
}

impl DeltaAverage {
    fn push(&mut self, sample: f32) {
        self.slots[self.cursor] = sample;
        self.cursor = (self.cursor + 1) % self.slots.len();
    }

    fn fill(&mut self, sample: f32) {
        self.slots = [sample; 4];
    }

    fn mean(&self) -> f32 {
        self.slots.iter().fold(0.0f32, |sum, slot| sum + slot) * 0.25
    }
}

/// The engine controller's `+0xB8`, the tachometer's average
/// (`0x579F20(2)` at `0x46F21A`): two slots made zero, a count that grows
/// to 2 with each push (`0x576970`), and the mean the slots summed in order
/// times one over the count (`0x576910`, its `+0xC4`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct TachAverage {
    slots: [f32; 2],
    count: u8,
    cursor: usize,
}

impl TachAverage {
    fn push(&mut self, sample: f32) {
        self.count = (self.count + 1).min(2);
        self.slots[self.cursor] = sample;
        self.cursor = (self.cursor + 1) % self.slots.len();
    }

    fn mean(&self) -> Option<f32> {
        (self.count > 0).then(|| {
            let sum = self.slots.iter().fold(0.0f32, |sum, slot| slot + sum);
            (1.0 / f32::from(self.count)) * sum
        })
    }
}

/// The engine's sound controller: the pedal's load, the engine's `x`, the
/// shares of AEMS and Ginsu, and the limiter.
#[derive(Clone)]
pub struct Mixer {
    setup: Setup,
    load_step: f32,
    loads: [f32; 3],
    loads_filled: usize,
    x_prev: Option<f32>,
    /// The physics `x` of the last update (`HybridMotor +0xF4`, 0 from the
    /// constructor `0x45CEA9`).
    x_raw_prev: Option<f32>,
    deltas: DeltaAverage,
    aems_share: f32,
    ginsu_share: f32,
    limiting: bool,
    limiter_level: Fader,
    limiter_loop: Fader,
    /// Seconds not yet stepped.
    pending: f32,
    pub levels: Levels,
    /// The rpm output before the last (`+0x12C`); `x_prev` is the last
    /// (`+0x128`).
    x_prev_prev: Option<f32>,
    /// The load output (`+0x130`).
    load_out: f32,
    /// The physics gear (`+0xC8`; `i32::MIN` until known) and the gear
    /// change's record, which the car's gearbox chooses.
    gear: i32,
    record: Option<&'static GearRecord>,
    pub change: GearChange,
    terms: EngineTerms,
    /// The car's speed, mph, for the cruise blips (item 37) and the
    /// transient's launch.
    speed_mph: f32,
    blip: CruiseBlip,
    /// The blip this update added to `x`.
    blip_x: f32,
    /// `SFXCTL_AccelTrans`: the player's record by the row's
    /// `accel_from_idle_id`, a racer's set by its maker.
    pub accel: AccelTrans,
    /// The pedal of the last step, 0 to 100 (the physics controller's
    /// `+0x90`).
    pedal_last: f32,
    /// What the transient reads of the player's car: the gear's change-up
    /// point, rpm, the dyno (`0x89E7B0` 8) and the intro's or the dyno's
    /// hold on the engine (the physics controller's `+0xD8`).
    change_up_rpm: f32,
    dyno: bool,
    held: bool,
    /// The engine object's channel 0, 0 to 32,767 (`[vtable+0x38]`,
    /// `0x473E78`, `0x474048`, `0x461139`), which the inputs and the Ginsu
    /// levels carry.
    channel: i32,
    /// The tachometer's average of `x` (`+0xB8`, [`Mixer::tach_rpm`]), and
    /// its wobble at the limiter: `+0x124` and whether it climbs (`+0x120`).
    tach: TachAverage,
    tach_wobble: f32,
    tach_wobble_up: bool,
}

/// What an AI car's engine controller reads each step: `SFXCTL_AIPhysics`'s
/// outputs on the receiver (`+0x44` .. `+0x54`), the gear before that it
/// forces, and what the transient reads of the car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiInput {
    pub x: f32,
    pub load: f32,
    pub gear: i32,
    pub previous: i32,
    pub gas: bool,
    /// 0 to 100, this update's and the last's.
    pub throttle: f32,
    pub throttle_last: f32,
    pub mph: f32,
    /// The racer's mover's change-up point for `gear`, rpm (0 on the belt).
    pub change_up_rpm: f32,
    /// The dyno (`0x89E7B0` 8): never a racer's.
    pub dyno: bool,
    /// `SFXCTL_AIPhysics +0xD8` (`0x47C583`): a scene's sound control plays
    /// the engine (`0x46FA30`), which the transient's launch reads through
    /// the receiver's `+0x40` (`0x45CD6C`, `0x45D4F0`).
    pub held: bool,
}

impl Mixer {
    pub fn new(setup: Setup) -> Self {
        Self {
            setup,
            load_step: 0.0,
            loads: [0.0; 3],
            loads_filled: 0,
            x_prev: None,
            x_raw_prev: None,
            deltas: DeltaAverage::default(),
            aems_share: 0.0,
            ginsu_share: 0.0,
            limiting: false,
            limiter_level: Fader::at(1.0),
            limiter_loop: Fader::at(0.0),
            pending: 0.0,
            levels: Levels::default(),
            x_prev_prev: None,
            load_out: 0.0,
            gear: i32::MIN,
            record: None,
            change: GearChange::default(),
            terms: EngineTerms::default(),
            speed_mph: 0.0,
            blip: CruiseBlip::default(),
            blip_x: 0.0,
            accel: AccelTrans::new(accel_trans::player_record(setup.row.accel_from_idle_id)),
            pedal_last: 0.0,
            change_up_rpm: 0.0,
            dyno: false,
            held: false,
            channel: CHANNEL_FULL,
            tach: TachAverage::default(),
            tach_wobble: 0.0,
            tach_wobble_up: false,
        }
    }

    /// The rpm the player's tachometer shows (`0x4C690F`, the car's sound
    /// object's `+0x58`): the engine's `x` the HUD reads, averaged over its
    /// last two updates and put back on the rpm scale by the engine's idle
    /// and limiter (`0x46F99A`..`0x46F9BF`). What goes into the average each
    /// update (`0x46F8B5`..`0x46F981`): through an up change's first two
    /// states the change's lag channel (`+0x154`); in a throttle stab the
    /// physics' `x`; while the limiter holds (as the last update left it)
    /// the engine's `x` less a wobble climbing to 200 and back by 50 an
    /// update; else the engine's `x` before the change's wobble and the
    /// cruise blip. None before the first update.
    pub fn tach_rpm(&self) -> Option<f32> {
        let x = self.tach.mean()?;
        let (idle, limit) = (f64::from(self.setup.idle), f64::from(self.setup.limit));
        let share = (f64::from(x) - 1_000.0) * f64::from(X_SPAN_INVERSE);
        Some((share * (limit - idle) + idle) as f32)
    }

    /// The engine channel's gain, 0 to 32,767, for the steps that follow:
    /// the player's engine object's channel 0 each buffer (`0x474310`), a
    /// racer's own opponent engine object's each frame (`0x4610F0`).
    pub fn set_channel(&mut self, channel: i32) {
        self.channel = channel.clamp(0, CHANNEL_FULL);
    }

    /// The engine channel's gain the steps read, for the Ginsu's levels
    /// ([`ginsu_gain`]).
    pub fn channel(&self) -> i32 {
        self.channel
    }

    /// What the transient reads of the player's car: the change-up point of
    /// the physics gear, rpm; the dyno (`0x89E7B0` 8); the race intro or
    /// the dyno playing the engine.
    pub fn set_accel(&mut self, change_up_rpm: f32, dyno: bool, held: bool) {
        self.change_up_rpm = change_up_rpm;
        self.dyno = dyno;
        self.held = held;
    }

    /// The car's speed, m/s, for the cruise blips.
    pub fn set_speed(&mut self, metres_per_second: f32) {
        self.speed_mph = metres_per_second.abs() * 2.237;
    }

    /// The physics gear (`i32::MIN` for none) and the gear change's record.
    pub fn set_drive(&mut self, gear: i32, record: Option<&'static GearRecord>) {
        self.gear = gear;
        self.record = record;
    }

    #[cfg(test)]
    pub fn limiting(&self) -> bool {
        self.limiting
    }

    /// The load output (`+0x130`, `0x45C540`): the three-update average,
    /// filled with the change's load while one runs and with the
    /// transient's while it holds (`0x45C710`). A racer's turbo reads it
    /// (S13 step 5, `0x47CAD0`).
    pub fn load_average(&self) -> f32 {
        self.load_out
    }

    /// The engine's idle and limiter the mixer puts the rpm on its scale by.
    pub fn limits(&self) -> (f32, f32) {
        (self.setup.idle, self.setup.limit)
    }

    /// A new idle and limiter for the same row, as an ECU upgrade moves them
    /// (item 64). The `x` history is moved onto the new scale at the rpm it
    /// stood for, so the change is no step in `x` and no false rev in its
    /// deltas; the limiter's own state then follows the next step's `x`.
    pub fn retune(&mut self, idle: f32, limit: f32) {
        if !(idle.is_finite() && limit.is_finite()) || (idle, limit) == self.limits() {
            return;
        }
        let old_span = (self.setup.limit - self.setup.idle).max(1.0);
        let new_span = (limit - idle).max(1.0);
        let (old_idle, new_idle) = (self.setup.idle, idle);
        let rebase = |x: f32| {
            let rpm = old_idle + (x - 1_000.0) * old_span / 9_000.0;
            1_000.0 + 9_000.0 * (rpm - new_idle) / new_span
        };
        self.x_prev = self.x_prev.map(rebase);
        self.x_prev_prev = self.x_prev_prev.map(rebase);
        self.x_raw_prev = self.x_raw_prev.map(rebase);
        let pushed = usize::from(self.tach.count);
        for slot in self.tach.slots.iter_mut().take(pushed) {
            *slot = rebase(*slot);
        }
        let scale = old_span / new_span;
        for delta in &mut self.deltas.slots {
            *delta *= scale;
        }
        self.setup.idle = idle;
        self.setup.limit = limit;
    }

    /// Runs the whole steps `seconds` holds, at `rpm` and `throttle` (0 to 1).
    pub fn advance(&mut self, seconds: f32, rpm: f32, throttle: f32) {
        self.pending += seconds.max(0.0);
        if self.x_prev.is_none() {
            self.step(rpm, throttle);
        }
        while self.pending >= CONTROLLER_STEP_S {
            self.pending -= CONTROLLER_STEP_S;
            self.step(rpm, throttle);
        }
    }

    /// An AI car's `SFXCTL_Engine` (S13, `CARSFX_AIEngine`'s `0x4610F0`):
    /// `seconds` on at the controller's step, each step [`Mixer::step_ai`]
    /// on the sound-only engine's outputs.
    pub fn advance_ai(&mut self, seconds: f32, input: &AiInput, record: &GearRecord) {
        self.pending += seconds.max(0.0);
        if self.x_prev.is_none() {
            self.step_ai(input, record);
        }
        while self.pending >= CONTROLLER_STEP_S {
            self.pending -= CONTROLLER_STEP_S;
            self.step_ai(input, record);
        }
    }

    /// One AI step: the given `x` in place of the rpm's (no rate limit, no
    /// cruise blip, `0x46F9D0` being a human's), the given load into the
    /// three-update average, the gear change on its record (17, `0x7F2EC0`)
    /// with the previous gear `SFXCTL_AIPhysics` forces, then the transient
    /// (any gear's stab, which reads no `+0xD8`, `0x470030`; no launch while
    /// the AI physics' `+0xD8` is set, `0x45CD6C`, as a race intro's sound
    /// control sets it, `0x47C583`); the engine's level the master; `in1`
    /// the row's range over `x` unclamped first; no shares, Ginsu, limiter
    /// or loop (`HybridMotor` is the player's).
    pub fn step_ai(&mut self, input: &AiInput, record: &GearRecord) {
        let row = self.setup.row;
        let AiInput { x, load, gear, .. } = *input;
        self.load_step = load;
        let reading = Reading {
            gear,
            x,
            load,
            engine_x: self.x_prev.unwrap_or(x),
            engine_previous_x: self.x_prev_prev.or(self.x_prev).unwrap_or(x),
            engine_load: self.load_out,
            previous: Some(input.previous),
        };
        let raised = self.change.update(CONTROLLER_STEP_S, &reading, record);
        if raised.started {
            std::mem::swap(&mut self.x_prev, &mut self.x_prev_prev);
        }
        self.accel.update(
            CONTROLLER_STEP_S,
            &accel_trans::Reading {
                gas: input.gas,
                throttle: input.throttle,
                throttle_last: input.throttle_last,
                x,
                load,
                gear,
                mph: input.mph,
                shifting: self.change.active(),
                change_up_rpm: input.change_up_rpm,
                racer: true,
                dyno: input.dyno,
                held: input.held,
                engine_x_last: self.x_prev.unwrap_or(x),
            },
        );
        self.terms.step(CONTROLLER_STEP_S, &self.change);
        let shifting = self.change.active();
        let holding = self.accel.holding();
        // 0x46F7D0: the change's rpm, else the transient's while it holds.
        let x_out = if shifting {
            self.change.rpm.value
        } else if holding {
            self.accel.a.value
        } else {
            x
        } + self.terms.rpm();
        self.x_prev_prev = self.x_prev;
        self.x_prev = Some(x_out);
        // 0x45C710: the average filled with the change's load, else with
        // the transient's (the raw load) while it holds.
        if shifting {
            self.loads = [self.change.load.value; 3];
            self.loads_filled = 3;
        } else if holding {
            self.loads = [self.accel.c.value; 3];
            self.loads_filled = 3;
        } else {
            self.loads.rotate_right(1);
            self.loads[0] = load;
            self.loads_filled = (self.loads_filled + 1).min(3);
        }
        let average =
            self.loads[..self.loads_filled].iter().sum::<f32>() / self.loads_filled as f32;
        self.load_out = average;
        let level = self.terms.level(&self.change);
        let in1 = (f64::from(row.min_rpm)
            + (f64::from(x_out) - 1_000.0)
                * (1.0 / 9_000.0)
                * (f64::from(row.max_rpm) - f64::from(row.min_rpm)))
        .trunc() as i32;
        self.levels = Levels {
            in1: in1 as f32,
            inputs: Inputs {
                in1: in1.clamp(0, 10_000),
                in3: ((10.24 * average).trunc() as i32).clamp(0, 1_024),
                // 0x461153: IN5 + 32767, IN5 held to -32767..0.
                master: ((level as i32).wrapping_mul(self.channel) >> 15).clamp(0, 32_767),
                in25: 0,
                in16: self.levels.inputs.in16,
            },
            g_accel: 0,
            g_decel: 0,
        };
    }

    /// `0x45D0A0`, the first thing `HybridMotor`'s tick does (`0x47C3D0`),
    /// before either mixer: the physics' change of `x` this update
    /// (`+0xEC`, the receiver's `+0x48` less `+0xF4`) and the engine's
    /// (`+0xF0`, its `+0x128` less `+0x12C`, this update's output, the
    /// engine's id 5 running before the motor's 6), and which of them goes
    /// into the average by who holds the engine: under the intro's or the
    /// dyno's hold the engine's pushed; in a stab the physics' fills it, so
    /// the flare is all in the mean at once; in the transient's other states
    /// (the launch's rise and settle, a release) the engine's pushed, the
    /// flare's own change; with neither, the physics' pushed, but in a down
    /// change's blip (state 5) the engine's fills it and as an up change's
    /// second phase begins a fifth of the physics' fills it (`0x788620`).
    /// The first update's physics change is against the constructor's 0, as
    /// the original's, a quarter of `x` in the mean for four updates; the
    /// engine's change is 0 until it has two outputs (ours).
    fn sample_deltas(&mut self, x_raw: f32, up_second: bool) {
        let physics = x_raw - self.x_raw_prev.unwrap_or(0.0);
        self.x_raw_prev = Some(x_raw);
        let engine = match (self.x_prev, self.x_prev_prev) {
            (Some(last), Some(before)) => last - before,
            _ => 0.0,
        };
        if self.held {
            self.deltas.push(engine);
        } else if self.accel.state == accel_trans::STAB {
            self.deltas.fill(physics);
        } else if self.accel.holding() {
            self.deltas.push(engine);
        } else if !self.change.active() {
            self.deltas.push(physics);
        } else if self.change.state == 5 {
            self.deltas.fill(engine);
        } else if up_second {
            self.deltas.fill(physics * UP_SECOND_SHARE);
        } else {
            self.deltas.push(physics);
        }
    }

    /// One controller step.
    pub fn step(&mut self, rpm: f32, throttle: f32) {
        let row = self.setup.row;
        let rpm = if rpm.is_finite() { rpm } else { 0.0 };
        let pedal = throttle.clamp(0.0, 1.0) * 100.0;
        self.load_step = step_toward(self.load_step, pedal, LOAD_STEP);
        let on_throttle = pedal > ON_THROTTLE;

        let span = (self.setup.limit - self.setup.idle).max(1.0);
        let x_raw = 1_000.0 + 9_000.0 * (rpm - self.setup.idle) / span;
        // The gear change first, on the engine's last two outputs; a change
        // taken trades them (`0x46ECDB`). An up change's second phase begun
        // this update is its `+0x7C` 2 (`0x482DEA`, with `+0x72`).
        let mut up_second = false;
        if let (Some(record), true) = (self.record, self.gear != i32::MIN) {
            let reading = Reading {
                gear: self.gear,
                x: x_raw,
                load: self.load_step,
                engine_x: self.x_prev.unwrap_or(x_raw),
                engine_previous_x: self.x_prev_prev.or(self.x_prev).unwrap_or(x_raw),
                engine_load: self.load_out,
                previous: None,
            };
            let raised = self.change.update(CONTROLLER_STEP_S, &reading, record);
            if raised.started {
                std::mem::swap(&mut self.x_prev, &mut self.x_prev_prev);
            }
            up_second = raised.second;
        }
        // The transient after the change and before the engine (`0x464A10`
        // sorts the controllers by id): this update's change, the engine's
        // last output; the stab from second gear up.
        self.accel.update(
            CONTROLLER_STEP_S,
            &accel_trans::Reading {
                gas: on_throttle,
                throttle: pedal,
                throttle_last: self.pedal_last,
                x: x_raw,
                load: self.load_step,
                gear: self.gear,
                mph: self.speed_mph,
                shifting: self.change.active(),
                change_up_rpm: self.change_up_rpm,
                racer: false,
                dyno: self.dyno,
                held: self.held,
                engine_x_last: self.x_prev.unwrap_or(x_raw),
            },
        );
        self.pedal_last = pedal;
        self.terms.step(CONTROLLER_STEP_S, &self.change);
        let shifting = self.change.active();
        let holding = self.accel.holding();
        // 0x46F7D0: the change's rpm while it runs, else the transient's
        // while it holds, else the physics'.
        let base = if shifting {
            self.change.rpm.value
        } else if holding {
            self.accel.a.value
        } else {
            x_raw
        };
        // `0x46F9D0`'s launch flag: with the transient idle and the engine's
        // last `x` at or under 2,500, the physics `x` held to 60 under and
        // 999 over it (`0x46F82F`), a change aside. The cruise blip rides on
        // `x` before `in1` (`0x46F7D0`), last update's steadiness deciding
        // it.
        let x_held = match self.x_prev {
            Some(previous) if !shifting && !holding && previous <= RATE_LIMIT_FROM_X => {
                x_raw.clamp(previous - RATE_LIMIT_DOWN, previous + RATE_LIMIT_UP)
            }
            _ => base,
        };
        let x = x_held + self.terms.rpm() + self.blip_x;
        self.x_prev_prev = self.x_prev;
        self.x_prev = Some(x);
        // `0x46F8B5`..`0x46F98E`: the tachometer's sample, by the change's
        // state, the transient's and the limiter as the last update left it
        // (`0x46F610` runs after this, `0x47C190`).
        let tach = if matches!(self.change.state, 1 | 2) {
            self.change.lag()
        } else if self.accel.state == accel_trans::STAB {
            x_raw
        } else if self.limiting {
            let target = if self.tach_wobble_up {
                TACH_WOBBLE
            } else {
                0.0
            };
            self.tach_wobble = step_toward(self.tach_wobble, target, TACH_WOBBLE_STEP);
            if self.tach_wobble == target {
                self.tach_wobble_up = !self.tach_wobble_up;
            }
            x_held - self.tach_wobble
        } else {
            x_held
        };
        self.tach.push(tach);

        // 0x45C710: the change's load fills the average (0x576A10), else the
        // transient's, the raw load, while it holds.
        if shifting {
            self.loads = [self.change.load.value; 3];
            self.loads_filled = 3;
        } else if holding {
            self.loads = [self.accel.c.value; 3];
            self.loads_filled = 3;
        } else {
            self.loads.rotate_right(1);
            self.loads[0] = self.load_step;
            self.loads_filled = (self.loads_filled + 1).min(3);
        }
        let load = self.loads[..self.loads_filled].iter().sum::<f32>() / self.loads_filled as f32;
        self.load_out = load;
        // 0x45C6C0: the engine's level, which the mixers scale by.
        let engine_level = f64::from(self.terms.level(&self.change));

        self.sample_deltas(x_raw, up_second);
        let dxa = self.deltas.mean();
        self.blip_x = if shifting {
            0.0
        } else {
            self.blip.step(CONTROLLER_STEP_S, self.speed_mph, dxa)
        };

        // `0x46F610`: the limiter stands aside while a change runs, the
        // wobble out (state 3) included, not for the gear. It starts only in
        // state 0 (`0x46F635`: 3 and any other state skip the start) and
        // ends in any other (`0x46F72D`: 3 ends it, 0 keeps it, the rest end
        // it). N72's "0 and 3" was a derived vector, not the branches.
        let free = self.change.state == 0;
        if !self.limiting && free && x > LIMITER_X {
            self.limiting = true;
            // `0x46F6F5`: the tachometer's wobble starts climbing from 0.
            self.tach_wobble_up = true;
            self.tach_wobble = 0.0;
            let level = self.limiter_level.value;
            let bed = self.limiter_loop.value;
            self.limiter_level
                .start(LIMITER_LEVEL, LIMITER_DUCK_MS * level);
            self.limiter_loop
                .start(LIMITER_LOOP, LIMITER_LOOP_MS * (1.0 - bed));
        } else if self.limiting && (x < LIMITER_X || !free) {
            self.limiting = false;
            let level = self.limiter_level.value;
            let bed = self.limiter_loop.value;
            self.limiter_level
                .start(1.0, LIMITER_EXIT_MS * (1.0 - level));
            self.limiter_loop.start(0.0, LIMITER_EXIT_MS * bed);
        }
        self.limiter_level.advance(CONTROLLER_STEP_S);
        self.limiter_loop.advance(CONTROLLER_STEP_S);
        let limiter_level = self.limiter_level.value;

        let in1 = row.min_rpm
            + (row.max_rpm - row.min_rpm) * (x.clamp(1_000.0, 10_000.0) - 1_000.0) / 9_000.0;
        let threshold = row.accel_delta_rpm_threshold.max(1e-3);
        // The x87 keeps its intermediates wider than a float and stores the
        // shares back as floats, so the arithmetic runs in f64 here and the
        // shares are held as f32.
        let mix = |steady: f32, moving: f32, m: f32| {
            (f64::from(steady) + (f64::from(moving) - f64::from(steady)) * f64::from(m)) as f32
        };
        // The targets (`0x4705FC`, `0x470208`): the intro's or the dyno's
        // hold, or the transient holding with no change running, take the
        // accel targets whatever the gas (`0x47063F`, `0x470275`); else the
        // gas picks. The shares' step gate (`0x4701C0`, `0x470567`): down in
        // a stab with no change running (`0x47063D`, `0x470279`), where the
        // shares take their targets at once; the hold passes it by. The
        // original's other modes that clear it (`0x4702EF`, `0x47068C`) are
        // not built.
        let accel_targets = self.held || (!shifting && holding);
        let gate = self.held || shifting || self.accel.state != accel_trans::STAB;
        let (m_share, g_accel, g_decel, bed_base) = match self.setup.dual() {
            Some(dual) => {
                // Stored as a float (`0x47085C`), so full scale is 1.0.
                let v = f64::from((engine_level * f64::from(1.0f32 / 32_767.0)) as f32);
                let m = (dxa.abs() / threshold).clamp(0.0, 1.0);
                let md = (dxa.abs() / dual.unknown[2].max(1e-3)).clamp(0.0, 1.0);
                let (aems_target, ginsu_target) = if on_throttle || accel_targets {
                    (
                        mix(row.aems_mix_s_rpm, row.aems_mix_l_rpm, m),
                        mix(row.ginsu_mix_s_rpm, row.ginsu_mix_l_rpm, m),
                    )
                } else {
                    (
                        mix(dual.unknown[6], dual.unknown[4], md),
                        mix(dual.unknown[7], dual.unknown[5], md),
                    )
                };
                let a = share_step(self.aems_share, aems_target, gate);
                let g = share_step(self.ginsu_share, ginsu_target, gate);
                let load = f64::from(load);
                let l = load / 100.0;
                let f = l + (1.0 - l) * f64::from(decel_curve(dual, in1));
                self.aems_share = ((1.0 - f) + f * f64::from(a)) as f32;
                self.ginsu_share = (f * f64::from(g)) as f32;
                let (a, g) = (f64::from(self.aems_share), f64::from(self.ginsu_share));
                let vol_low = f64::from(dual.vol_low);
                let aems = (vol_low + (load * (f64::from(row.aems_vol) - vol_low) / 100.0).trunc())
                    * a
                    * v;
                let g_accel = (load * f64::from(row.ginsu_accel_vol) * v * g / 100.0).trunc();
                let g_decel = ((1.0 - l) * f64::from(dual.vol_high) * v * g).trunc();
                let bed_base = (f64::from(row.aems_vol) * v).trunc();
                (aems.trunc(), g_accel, g_decel, bed_base)
            }
            None => {
                let v = engine_level * f64::from(1.0f32 / 32_000.0);
                let m = (dxa / threshold).clamp(0.0, 1.0);
                let (aems_target, ginsu_target) = if pedal <= SINGLE_SHUT_THROTTLE && !accel_targets
                {
                    (row.unk_float_1, row.unk_float_2)
                } else {
                    (
                        mix(row.aems_mix_s_rpm, row.aems_mix_l_rpm, m),
                        mix(row.ginsu_mix_s_rpm, row.ginsu_mix_l_rpm, m),
                    )
                };
                self.aems_share = share_step(self.aems_share, aems_target, gate);
                self.ginsu_share = share_step(self.ginsu_share, ginsu_target, gate);
                let aems = (f64::from(row.aems_vol) * f64::from(self.aems_share) * v).trunc();
                let g_accel =
                    (f64::from(row.ginsu_accel_vol) * f64::from(self.ginsu_share) * v).trunc();
                let bed_base = (f64::from(row.aems_vol) * v).trunc();
                (aems, g_accel, 0.0, bed_base)
            }
        };
        let limiter_level = f64::from(limiter_level);
        let m_level = (m_share * limiter_level).trunc() as i32;
        let loop_level = (f64::from(self.limiter_loop.value) * bed_base).trunc() as i32;
        self.levels = Levels {
            in1,
            inputs: Inputs {
                in1: (in1.trunc() as i32).clamp(0, 10_000),
                in3: ((10.24 * load).trunc() as i32).clamp(0, 1_024),
                // 0x474361..0x4743FC: IN5 + 32767 (IN5 held to
                // -32767..0) and IN25 held to 0..32767.
                master: (m_level.wrapping_mul(self.channel) >> 15).clamp(0, 32_767),
                in25: (loop_level.wrapping_mul(self.channel) >> 15).clamp(0, 32_767),
                in16: 0,
            },
            g_accel: (g_accel * limiter_level).trunc() as i32,
            g_decel: (g_decel * limiter_level).trunc() as i32,
        };
    }
}

/// `0x45CF90`: the decel recording's trapezoid over the sound's rpm, 0 at its
/// `rpm_low`, 1 from `rpm_low + u1 span` to `rpm_high - u0 span`, 0 at its
/// `rpm_high`.
pub fn decel_curve(dual: &DualGinsu, rpm: f32) -> f32 {
    let (low, high) = (dual.rpm_low as f32, dual.rpm_high as f32);
    let span = high - low;
    let (rise, fall) = (low + dual.unknown[1] * span, high - dual.unknown[0] * span);
    if rpm <= low || rpm >= high {
        0.0
    } else if rpm < rise {
        (rpm - low) / (rise - low).max(1e-3)
    } else if rpm <= fall {
        1.0
    } else {
        (high - rpm) / (high - fall).max(1e-3)
    }
}

/// A Ginsu voice's level as the original hands it on, 7 bits of
/// `(g * channel) >> 15` held to 0..127 (`0x473E9B`..`0x473F08`), as a
/// share of full scale; `channel` the engine object's channel 0.
pub fn ginsu_gain(level: i32, channel: i32) -> f32 {
    let seven_bits = ((level.wrapping_mul(channel) >> 15) >> 8).clamp(0, 127);
    seven_bits as f32 / 127.0
}

// ------------------------------------------------------------------ layer

/// A car's AEMS layer: its bank's voices and their decoded slots.
pub struct Layer {
    pub bank: &'static Bank,
    pub slots: Vec<Option<Slot>>,
}

impl Layer {
    /// The bank `file` (`ENGINE_DATA`'s `main_ram_bank`) out of its bytes.
    pub fn load(file: &str, bytes: &[u8]) -> Option<Self> {
        let bank = aems_data::bank(file)?;
        let slots = parse_bank(bytes)?;
        Some(Self { bank, slots })
    }

    pub fn slot(&self, index: u8) -> Option<&Slot> {
        self.slots.get(usize::from(index))?.as_ref()
    }

    /// Decoded samples across the bank.
    pub fn samples(&self) -> usize {
        self.slots
            .iter()
            .flatten()
            .map(|slot| slot.samples.len())
            .sum()
    }
}

/// `0x7D1EFC`: the cubic's phase scale, a little under 1/65,536.
#[cfg(test)]
pub const CUBIC_PHASE: f32 = f32::from_bits(0x377F_FC9C);

/// `0x733388`: the mixer's four-point cubic over `p[-1]`, `p0`, `p1`, `p2`
/// at the 16-bit phase `phase` past `p0`: Catmull-Rom. It is the branch the
/// mixer's quality 50 and over selects (`0x729DD2`: `cmp [0x8B47FE], 0x32;
/// jb` leaves `edi` 0 below 50, and `0x72D369` installs the cubic only for
/// `edi` nonzero), which the game never sets: the quality is 25 for the
/// whole run (`0x724A79`, its only writer `0x728DEF`). Kept for N72's
/// fixtures; the voices read through [`lerp32`]. N72 (2026-10-14) read the
/// branch the wrong way round, and from 2026-10-20 to the push's group 34
/// the voices went through this.
#[cfg(test)]
pub fn cubic(points: [f32; 4], phase: u32) -> f64 {
    let x = f64::from(phase) * f64::from(CUBIC_PHASE);
    let [m, p0, p1, p2] = points.map(f64::from);
    p0 + 0.5 * (p1 - m) * x
        + (m + 2.0 * p1 - 2.5 * p0 - 0.5 * p2) * x * x
        + 0.5 * (-m + 3.0 * p0 - 3.0 * p1 + p2) * x * x * x
}

/// `0x7337D0`: the mixer's linear interpolator, the one its quality 25
/// installs on every lane (`0x72D369`, the SSE path, bit 1 of
/// `[0x8B460F]`, on every machine the port stands for): `p0 + (p1 - p0)
/// x`, in f32, with `x` the 32-bit `phase` halved, converted and times
/// 2^-31 (`0x819180`). A call site's phase is the lane's 16-bit fraction in
/// the top half of the word (`0x72D2FB`, `shl eax,0x10`), its low 16 bits
/// 0. No fused multiply and add, as the SSE's `mulps` then `addps`.
#[inline]
pub fn lerp32(p0: f32, p1: f32, phase: u32) -> f32 {
    p0 + (p1 - p0) * ((phase >> 1) as f32 * f32::from_bits(0x3000_0000))
}

/// One sample of a slot at `position` through the original's linear read
/// ([`lerp32`]) on its 16-bit phase, the next sample wrapped at the loop.
pub fn read(slot: &Slot, position: f64) -> f32 {
    let samples = &slot.samples;
    if samples.is_empty() {
        return 0.0;
    }
    let last = samples.len() - 1;
    let index = (position.floor() as usize).min(last);
    let phase = ((position - position.floor()) * 65_536.0) as u32;
    let p1 = if index + 1 > slot.loop_end {
        slot.loop_start
    } else {
        index + 1
    };
    let at = |i: usize| f32::from(samples[i.min(last)]);
    lerp32(at(index), at(p1), phase << 16)
}

/// Moves a voice's position on by `step` samples, wrapped into its loop.
pub fn advance(slot: &Slot, position: &mut f64, step: f64) {
    *position += step;
    let end = (slot.loop_end + 1) as f64;
    if *position >= end {
        let length = (end - slot.loop_start as f64).max(1.0);
        *position = slot.loop_start as f64 + (*position - end) % length;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BANK_240SX: &str = "../nfsu2/SOUND/ENGINE/CAR_18_ENG_MB_EE.abk";

    fn bank_240sx() -> &'static Bank {
        aems_data::bank("CAR_18_ENG_MB_EE.abk").expect("in the table")
    }

    fn setup_240sx() -> Setup {
        let row = &crate::car_audio::ENGINE_DATA[18];
        assert_eq!(row.main_ram_bank, "CAR_18_ENG_MB_EE.abk");
        Setup {
            row,
            dual: crate::car_audio::DUAL_GINSU.get(row.ginsu_decel_id as usize),
            idle: 800.0,
            limit: 7_000.0,
        }
    }

    /// Every slot of the 240SX's bank against `aems_vectors.txt`: the first
    /// and last samples, and the sums over the whole slot.
    #[test]
    fn the_decode_matches_the_vectors() {
        let Ok(bytes) = std::fs::read(BANK_240SX) else {
            return;
        };
        let slots = parse_bank(&bytes).expect("parses");
        assert_eq!(slots.len(), 9);
        assert!(slots[0].is_none());
        let wants: [(usize, u32, usize, [i16; 4], i64, i64); 3] = [
            (
                1,
                22_050,
                31_753,
                [136, 582, 973, 1356],
                4_914_555,
                6_748_542_917_955,
            ),
            (
                2,
                22_050,
                21_169,
                [49, 345, 634, 959],
                16_702_540,
                6_724_798_924_346,
            ),
            (
                4,
                22_050,
                21_608,
                [1199, 4817, 6554, 11104],
                11_868_120,
                6_181_650_076_504,
            ),
        ];
        for (index, rate, count, first, sum, squares) in wants {
            let slot = slots[index].as_ref().expect("slot");
            assert_eq!((slot.rate, slot.samples.len()), (rate, count));
            assert_eq!((slot.loop_start, slot.loop_end), (0, count - 1));
            assert_eq!(&slot.samples[..4], &first);
            let got_sum: i64 = slot.samples.iter().map(|&s| i64::from(s)).sum();
            let got_squares: i64 = slot
                .samples
                .iter()
                .map(|&s| i64::from(s) * i64::from(s))
                .sum();
            assert_eq!((got_sum, got_squares), (sum, squares), "slot {index}");
        }
        let last = &slots[1].as_ref().unwrap().samples;
        assert_eq!(&last[last.len() - 4..], &[-2587, -2287, -1814, -1189]);
        let limiter = slots[8].as_ref().unwrap();
        assert_eq!((limiter.rate, limiter.samples.len()), (24_000, 5_490));
    }

    #[test]
    fn the_load_table_reads_as_the_graph_does() {
        assert_eq!(lookup(&aems_data::LOAD, 512), 23_169);
        assert_eq!(lookup(&aems_data::LOAD, 0), 32_767);
        assert_eq!(lookup(&aems_data::LOAD, 1_024), 50);
        assert_eq!(lookup(&aems_data::LOAD, 5_000), 50);
    }

    /// The graph settled at one point: every voice's level and pitch.
    fn settle(inputs: Inputs) -> [VoiceState; 8] {
        let mut voices = [VoiceState::default(); 8];
        for _ in 0..20 {
            tick(bank_240sx(), &mut voices, inputs, 21.0);
        }
        voices
    }

    fn sounding(voices: &[VoiceState; 8]) -> Vec<(u8, i32, i32)> {
        bank_240sx()
            .voices
            .iter()
            .zip(voices)
            .filter(|(_, state)| state.level > 0)
            .map(|(voice, state)| (voice.slot, state.pitch, state.level))
            .collect()
    }

    /// `AEMS_PORT.md` section 5, checks 1 and 3 to 6.
    #[test]
    fn the_graph_matches_the_checks() {
        let at = |in1, in3, master, in25| {
            sounding(&settle(Inputs {
                in1,
                in3,
                master,
                in25,
                in16: 0,
            }))
        };
        let mut one = at(4_000, 1_024, 18_000, 0);
        one.sort();
        assert_eq!(one, vec![(6, 5_461, 18_057), (7, 2_730, 2_250)]);
        let mut three = at(5_500, 1_024, 18_000, 0);
        three.sort();
        assert_eq!(three, vec![(6, 7_509, 14_075), (7, 3_754, 15_286)]);
        assert_eq!(at(7_037, 1_024, 18_000, 0), vec![(7, 4_803, 18_021)]);
        assert_eq!(at(7_037, 0, 18_000, 0), vec![(4, 4_803, 16_355)]);
        let mut five = at(1_526, 0, 14_000, 0);
        five.sort();
        assert_eq!(five, vec![(1, 8_332, 3_399), (2, 4_166, 5_706)]);
        let mut six = at(7_037, 1_024, 2_294, 15_299);
        six.sort();
        assert_eq!(six, vec![(7, 4_803, 2_296), (8, PITCH_ONE, 12_583)]);
    }

    /// A voice fades in over 100 ms once over the gate and plays from the
    /// fade's 828; under the gate it fades out and stops.
    #[test]
    fn a_voice_is_gated_and_faded() {
        let bank = bank_240sx();
        let mut voices = [VoiceState::default(); 8];
        let loud = Inputs {
            in1: 4_000,
            in3: 1_024,
            master: 18_000,
            in25: 0,
            in16: 0,
        };
        tick(bank, &mut voices, loud, 1.0);
        // Slot 6 is voice 2: 1 ms in, its fade is 327, under 828.
        assert!(!voices[2].playing && voices[2].level == 0);
        tick(bank, &mut voices, loud, 20.0);
        assert!(voices[2].playing && voices[2].level > 0 && voices[2].level < 18_057);
        tick(bank, &mut voices, loud, 100.0);
        assert_eq!(voices[2].level, 18_057);
        let quiet = Inputs { master: 0, ..loud };
        tick(bank, &mut voices, quiet, 100.0);
        assert!(!voices[2].playing && voices[2].level == 0);
    }

    fn run(mixer: &mut Mixer, rpm: f32, throttle: f32, steps: usize) {
        for _ in 0..steps {
            mixer.step(rpm, throttle);
        }
    }

    /// The mixer settled, `AEMS_PORT.md` section 5's mixer lines.
    #[test]
    fn the_mixer_matches_the_checks() {
        // At idle, throttle shut: c = 0.2756, so A 0.9311 and G 0.0551.
        let mut mixer = Mixer::new(setup_240sx());
        run(&mut mixer, 800.0, 0.0, 120);
        let levels = mixer.levels;
        assert_eq!(levels.inputs.in1, 1_526);
        assert!(
            (mixer.aems_share - 0.9311).abs() < 1e-3,
            "{}",
            mixer.aems_share
        );
        assert!((mixer.ginsu_share - 0.0551).abs() < 1e-3);
        assert_eq!(levels.inputs.master, (13_035 * 32_767) >> 15);
        assert_eq!((levels.g_accel, levels.g_decel), (0, 909));

        // Full throttle, held at about 4,000 on the sound's scale.
        let mut mixer = Mixer::new(setup_240sx());
        run(&mut mixer, 3_900.0, 1.0, 120);
        assert!((mixer.aems_share - 0.85).abs() < 1e-5);
        assert_eq!(mixer.levels.inputs.master, (15_300 * 32_767) >> 15);
        assert_eq!(mixer.levels.inputs.in3, 1_024);
        assert_eq!((mixer.levels.g_accel, mixer.levels.g_decel), (4_275, 0));

        // Revving, 150 x-units a step and more: the Ginsu takes over.
        let mut mixer = Mixer::new(setup_240sx());
        run(&mut mixer, 1_000.0, 1.0, 30);
        let mut rpm = 1_000.0;
        for _ in 0..20 {
            rpm += 150.0;
            mixer.step(rpm, 1.0);
        }
        assert!((mixer.aems_share - 0.15).abs() < 1e-5);
        // 28,500 x 0.9 is 25,650 in decimals; the row stores 0.9 as the float
        // 0.899999976, and truncation takes it to 25,649, as the x87 would.
        assert!((25_649..=25_650).contains(&mixer.levels.g_accel));
        assert_eq!(mixer.levels.inputs.master, (2_700 * 32_767) >> 15);
    }

    /// A gear change holds the engine: its rpm is the change's, past the
    /// rate limit (the second phase starts 1,500 over the new gear's, a
    /// rise no update may otherwise make), its level lifted 10%, and the
    /// limiter stands aside; after it the engine is the physics' again.
    #[test]
    fn a_gear_change_holds_the_engine() {
        let record = &crate::sound_tables::GEAR_RECORDS[0];
        let mut mixer = Mixer::new(setup_240sx());
        mixer.set_drive(3, Some(record));
        run(&mut mixer, 6_000.0, 1.0, 60);
        let settled = mixer.levels.inputs.master;
        mixer.set_drive(4, Some(record));
        let mut last = mixer.x_prev.unwrap();
        let mut leapt = false;
        let mut lifted = false;
        for _ in 0..40 {
            mixer.step(4_500.0, 1.0);
            let x = mixer.x_prev.unwrap();
            leapt |= x - last > RATE_LIMIT_UP;
            last = x;
            if mixer.change.state == 2 {
                lifted |= mixer.levels.inputs.master > settled;
            }
        }
        assert!(leapt, "the second phase's start");
        run(&mut mixer, 4_500.0, 1.0, 120);
        assert!(lifted, "the level term");
        assert!(!mixer.change.active());
        let x = 1_000.0 + 9_000.0 * (4_500.0 - 800.0) / 6_200.0;
        assert!((mixer.x_prev.unwrap() - x).abs() < 1.0);
    }

    /// `0x46F610`: no limiter while a change runs, its wobble out (state 3)
    /// included (`0x46F635`, `0x46F72D`); it comes in once the change is
    /// done.
    #[test]
    fn the_limiter_waits_out_a_changes_wobble() {
        let record = &crate::sound_tables::GEAR_RECORDS[0];
        let mut mixer = Mixer::new(setup_240sx());
        mixer.set_drive(3, Some(record));
        run(&mut mixer, 6_000.0, 1.0, 60);
        mixer.set_drive(4, Some(record));
        let mut over = 0;
        for _ in 0..300 {
            mixer.step(7_000.0, 1.0);
            if mixer.change.state == 3 && mixer.x_prev.unwrap() > LIMITER_X {
                over += 1;
                assert!(!mixer.limiting(), "the wobble out holds it off");
            }
        }
        assert!(over > 0, "the wobble out ran over the limiter's x");
        assert!(!mixer.change.active());
        assert!(mixer.limiting(), "in once the change is done");
    }

    /// At the limit the engine ducks to 15% and the limiter's loop comes in
    /// at 85%: master 2,294 and IN25 15,299; and both go back after it.
    #[test]
    fn the_limiter_ducks_the_engine_under_its_loop() {
        let mut mixer = Mixer::new(setup_240sx());
        run(&mut mixer, 6_000.0, 1.0, 60);
        assert!(!mixer.limiting());
        run(&mut mixer, 7_000.0, 1.0, 60);
        assert!(mixer.limiting());
        assert_eq!(mixer.levels.inputs.in1, 7_037);
        assert_eq!(mixer.levels.inputs.master, 2_294);
        assert_eq!(mixer.levels.inputs.in25, 15_299);
        assert_eq!(mixer.levels.g_accel, (4_275.0f32 * 0.15).trunc() as i32);
        // Half-way in: 450 ms to duck, so 225 ms leaves it near 0.575.
        let mut entering = Mixer::new(setup_240sx());
        run(&mut entering, 6_000.0, 1.0, 60);
        run(&mut entering, 7_000.0, 1.0, 14);
        let level = entering.limiter_level.value;
        assert!(level > 0.5 && level < 0.65, "{level}");
        // Out again at 6,000: back within 50 ms.
        run(&mut mixer, 6_000.0, 1.0, 1);
        run(&mut mixer, 6_000.0, 1.0, 10);
        assert!(!mixer.limiting());
        assert_eq!(mixer.levels.inputs.in25, 0);
    }

    /// MIX G1, `0x474310`: the engine channel is inside the player's IN5
    /// and IN25 (`(level * channel0) >> 15`), the limiter's 2,295 and
    /// 15,300 at full giving 2,294 and 15,299; at half the channel they are
    /// halved; at none, nothing.
    #[test]
    fn the_channel_is_inside_the_players_inputs() {
        let limiting = |channel: i32| {
            let mut mixer = Mixer::new(setup_240sx());
            mixer.set_channel(channel);
            run(&mut mixer, 6_000.0, 1.0, 60);
            run(&mut mixer, 7_000.0, 1.0, 60);
            assert!(mixer.limiting());
            (mixer.levels.inputs.master, mixer.levels.inputs.in25)
        };
        assert_eq!(limiting(CHANNEL_FULL), (2_294, 15_299));
        assert_eq!(limiting(16_384), (2_295 / 2, 15_300 / 2));
        assert_eq!(limiting(0), (0, 0));
        let mut mixer = Mixer::new(setup_240sx());
        mixer.set_channel(40_000);
        assert_eq!(mixer.channel(), CHANNEL_FULL);
        mixer.set_channel(-1);
        assert_eq!(mixer.channel(), 0);
    }

    /// An ECU that raises the limiter moves the sound's limiter with it: the
    /// Mustang GT's 6,500 went to 7,500 in run 0057 and the sound kept 6,500,
    /// ducking under its loop from about 6,370. Retuned, the same rpm sits
    /// under the limit, and a steady rpm makes no delta.
    #[test]
    fn a_retune_moves_the_limiter_without_a_rev() {
        let mut stale = Mixer::new(Setup {
            idle: 800.0,
            limit: 6_500.0,
            ..setup_240sx()
        });
        run(&mut stale, 7_000.0, 1.0, 60);
        assert!(stale.limiting());

        let mut mixer = Mixer::new(Setup {
            idle: 800.0,
            limit: 6_500.0,
            ..setup_240sx()
        });
        run(&mut mixer, 6_000.0, 1.0, 60);
        let in1 = mixer.levels.in1;
        mixer.retune(800.0, 7_500.0);
        assert_eq!(mixer.limits(), (800.0, 7_500.0));
        mixer.step(6_000.0, 1.0);
        // x fell from 9,210 to 7,985: the same rpm on the new scale.
        assert!(mixer.levels.in1 < in1);
        assert!(mixer.deltas.slots.iter().all(|delta| delta.abs() < 1e-2));
        run(&mut mixer, 7_000.0, 1.0, 60);
        assert!(!mixer.limiting());
        run(&mut mixer, 7_450.0, 1.0, 60);
        assert!(mixer.limiting());

        // The same limits again change nothing.
        let before = mixer.x_prev;
        mixer.retune(800.0, 7_500.0);
        assert_eq!(mixer.x_prev, before);
    }

    /// `0x46F9D0`: the rate limit is armed with the engine's last `x` at or
    /// under 2,500 and the transient idle (the idle's `x <= 2500`), so a lift from
    /// the limit takes the physics' `x` at once and a fall from 2,400 is
    /// held to 60 an update. Until S13 step 5 the port armed it over 2,500.
    #[test]
    fn the_rate_limit_is_armed_at_or_under_2500() {
        let mut mixer = Mixer::new(setup_240sx());
        run(&mut mixer, 7_000.0, 1.0, 10);
        mixer.step(800.0, 0.0);
        assert_eq!(mixer.x_prev, Some(1_000.0));
        let rpm = 800.0 + (2_400.0 - 1_000.0) * 6_200.0 / 9_000.0;
        run(&mut mixer, rpm, 0.0, 10);
        let from = mixer.x_prev.unwrap();
        assert!((from - 2_400.0).abs() < 0.01, "{from}");
        mixer.step(800.0, 0.0);
        assert!((mixer.x_prev.unwrap() - (from - 60.0)).abs() < 0.01);
    }

    /// S13 step 5: a launch from rest in first flares the player's `x` by the
    /// 240SX's record 0 (3,500 over 0.5 s, `accel_from_idle_id` 0) with no
    /// rate limit, the load average the raw load, and settles it back onto
    /// the physics' over 0.8 s.
    #[test]
    fn a_launch_flares_the_players_engine() {
        let record = &crate::sound_tables::GEAR_RECORDS[0];
        let mut mixer = Mixer::new(setup_240sx());
        assert_eq!(mixer.accel.record, accel_trans::RECORDS[0]);
        mixer.set_drive(2, Some(record));
        mixer.set_accel(6_400.0, false, false);
        run(&mut mixer, 800.0, 0.0, 30);
        assert_eq!(mixer.x_prev, Some(1_000.0));
        mixer.step(800.0, 1.0);
        assert_eq!(mixer.accel.state, accel_trans::RISING);
        // The pedal's first step of 30, not its average with the two zeros
        // before.
        assert_eq!(mixer.load_out, 30.0);
        let mut peak = 0.0f32;
        for _ in 0..40 {
            mixer.step(800.0, 1.0);
            peak = peak.max(mixer.x_prev.unwrap());
        }
        assert!(peak > 4_400.0 && peak <= 4_500.0, "{peak}");
        assert_eq!(mixer.accel.state, accel_trans::SETTLING);
        run(&mut mixer, 800.0, 1.0, 60);
        assert_eq!(mixer.accel.state, accel_trans::IDLE);
        assert_eq!(mixer.x_prev, Some(1_000.0));

        // In the dyno, or with the intro playing the engine, no flare.
        for (dyno, held) in [(true, false), (false, true)] {
            let mut mixer = Mixer::new(setup_240sx());
            mixer.set_drive(2, Some(record));
            mixer.set_accel(6_400.0, dyno, held);
            run(&mut mixer, 800.0, 0.0, 30);
            run(&mut mixer, 800.0, 1.0, 30);
            assert_eq!(mixer.accel.state, accel_trans::IDLE);
        }
    }

    /// A racer's launch (`0x45CD30`): in first with the first before it, at
    /// idle and at rest, the gas coming on with the throttle from 0 to 100
    /// against a last of 0, not the dyno. Its own engine launches; under a
    /// race intro's sound control (the AI physics' `+0xD8`, `0x45CD6C`) it
    /// does not, as the player's under `set_accel`'s hold.
    #[test]
    fn a_racers_launch_is_held_under_a_scene() {
        let record = &crate::sound_tables::GEAR_RECORDS[17];
        let idle = AiInput {
            x: 1_000.0,
            load: 0.0,
            gear: 2,
            previous: 2,
            gas: false,
            throttle: 0.0,
            throttle_last: 0.0,
            mph: 0.0,
            change_up_rpm: 0.0,
            dyno: false,
            held: false,
        };
        for (held, state) in [(false, accel_trans::RISING), (true, accel_trans::IDLE)] {
            let mut mixer = Mixer::new(setup_240sx());
            mixer.accel = AccelTrans::new(accel_trans::racer_record(0));
            for _ in 0..30 {
                mixer.step_ai(&AiInput { held, ..idle }, record);
            }
            assert_eq!(mixer.accel.state, accel_trans::IDLE);
            mixer.step_ai(
                &AiInput {
                    gas: true,
                    throttle: 100.0,
                    held,
                    ..idle
                },
                record,
            );
            assert_eq!(mixer.accel.state, state, "held {held}");
        }
    }

    /// The average's newest slot.
    fn newest(mixer: &Mixer) -> f32 {
        mixer.deltas.slots[(mixer.deltas.cursor + 3) % 4]
    }

    /// `0x45D0A0`: while a launch rises the mixers' average takes the
    /// engine's own change, the flare, where the physics' stands still at
    /// idle: on the 240SX (row 18, its threshold 150) the mean reaches about
    /// 184 and is over 150 for 11 updates, so the dual mixer's shares go to
    /// the moving targets, AEMS 0.15 and Ginsu 0.9. Under the intro's or the
    /// dyno's hold the engine's change is pushed too: a jump of 4,000 the
    /// rate limit holds to 999 is 999 in the average, not 4,000.
    #[test]
    fn the_mixers_average_follows_the_transient() {
        let record = &crate::sound_tables::GEAR_RECORDS[0];
        let setup = setup_240sx();
        let row = setup.row;
        let mut mixer = Mixer::new(setup);
        mixer.set_drive(2, Some(record));
        mixer.set_accel(6_400.0, false, false);
        run(&mut mixer, 800.0, 0.0, 30);
        assert_eq!(mixer.deltas.mean(), 0.0);
        let (mut peak, mut over, mut moving) = (0.0f32, 0, false);
        while mixer.accel.state != accel_trans::SETTLING {
            mixer.step(800.0, 1.0);
            assert!(mixer.accel.holding());
            let engine = mixer.x_prev.unwrap() - mixer.x_prev_prev.unwrap();
            assert_eq!(newest(&mixer), engine);
            let mean = mixer.deltas.mean();
            peak = peak.max(mean);
            over += usize::from(mean > row.accel_delta_rpm_threshold);
            moving |=
                mixer.aems_share == row.aems_mix_l_rpm && mixer.ginsu_share == row.ginsu_mix_l_rpm;
        }
        assert!(peak > 180.0 && peak < 190.0, "{peak}");
        assert_eq!(over, 11);
        assert!(moving, "the moving targets");

        let jump = 800.0 + 4_000.0 * 6_200.0 / 9_000.0;
        for (held, sample) in [(true, 999.0), (false, 4_000.0)] {
            let mut mixer = Mixer::new(setup_240sx());
            mixer.set_accel(0.0, false, held);
            run(&mut mixer, 800.0, 0.0, 30);
            mixer.step(jump, 0.0);
            assert_eq!(mixer.x_prev, Some(1_999.0));
            assert!((newest(&mixer) - sample).abs() < 0.01, "{held}");
            assert!((mixer.deltas.mean() - sample / 4.0).abs() < 0.01);
        }
    }

    /// `0x45D0A0` in a gear change: the update an up change's second phase
    /// begins fills the average with a fifth of the physics' change
    /// (`0x788620`), and a down change's blip (state 5) fills it with the
    /// engine's; otherwise the physics' is pushed.
    #[test]
    fn a_gear_change_fills_the_average() {
        let record = &crate::sound_tables::GEAR_RECORDS[0];
        let mut mixer = Mixer::new(setup_240sx());
        mixer.set_drive(3, Some(record));
        run(&mut mixer, 5_000.0, 1.0, 60);
        mixer.set_drive(4, Some(record));
        let mut rpm = 5_000.0;
        let mut begun = 0;
        while mixer.change.state != 3 {
            let before = mixer.x_raw_prev.unwrap();
            rpm += 31.0;
            mixer.step(rpm, 1.0);
            let physics = mixer.x_raw_prev.unwrap() - before;
            if mixer.change.state == 2 && begun == 0 {
                begun += 1;
                let fifth = physics * UP_SECOND_SHARE;
                assert!(mixer.deltas.slots.iter().all(|slot| *slot == fifth));
            } else {
                assert_eq!(newest(&mixer), physics);
            }
        }
        assert_eq!(begun, 1);

        let mut mixer = Mixer::new(setup_240sx());
        mixer.set_drive(4, Some(record));
        run(&mut mixer, 4_000.0, 1.0, 60);
        mixer.set_drive(3, Some(record));
        let mut rising = 0;
        while mixer.change.state != 6 {
            mixer.step(4_000.0, 1.0);
            if mixer.change.state == 5 {
                let engine = mixer.x_prev.unwrap() - mixer.x_prev_prev.unwrap();
                assert!(engine >= 0.0);
                rising += usize::from(engine > 0.0);
                assert_eq!(mixer.deltas.slots, [engine; 4]);
            } else {
                assert_eq!(newest(&mixer), 0.0);
            }
        }
        assert!(rising > 1, "{rising}");
    }

    /// The single mixer: in a stab the shares go to their targets at once
    /// (`0x470279`), and in a release with the throttle shut they keep the
    /// accel targets (`0x470275`).
    #[test]
    fn a_stab_takes_the_shares_at_once() {
        let record = &crate::sound_tables::GEAR_RECORDS[0];
        let single = Setup {
            dual: None,
            ..setup_240sx()
        };
        let row = single.row;
        // 4,194 on the scale in third at 3,000 rpm, its change-up 6,400 rpm;
        // then a jump of 900 on the scale, to 5,094: a stab fills the
        // average with it (`0x45D107`), so the mean is 900 and the targets
        // the moving ones; with no stab it is pushed, a mean of 225.
        const STABBED: f32 = 3_000.0 + 900.0 * 6_200.0 / 9_000.0;
        let stab = |change_up: f32| {
            let mut mixer = Mixer::new(single);
            mixer.set_drive(4, Some(record));
            mixer.set_speed(30.0);
            mixer.set_accel(change_up, false, false);
            run(&mut mixer, 3_000.0, 0.0, 160);
            assert_eq!(mixer.aems_share, row.unk_float_1);
            mixer.step(STABBED, 1.0);
            mixer
        };
        let mut stabbed = stab(6_400.0);
        assert_eq!(stabbed.accel.state, accel_trans::STAB);
        assert!((stabbed.deltas.mean() - 900.0).abs() < 0.01);
        assert!(stabbed
            .deltas
            .slots
            .iter()
            .all(|slot| *slot == newest(&stabbed)));
        assert_eq!(stabbed.aems_share, row.aems_mix_l_rpm);
        let gated = stab(0.0);
        assert_eq!(gated.accel.state, accel_trans::IDLE);
        assert!((gated.deltas.mean() - 225.0).abs() < 0.01);
        assert!((gated.aems_share - (row.unk_float_1 - SHARE_STEP)).abs() < 1e-6);

        // Lifted in the stab: a release, the shut throttle's targets passed
        // by; the engine's own change pushed, the flare falling, so the
        // steady targets once the rev is out of the mean.
        stabbed.step(STABBED, 0.0);
        assert_eq!(stabbed.accel.state, accel_trans::RELEASE);
        for _ in 0..10 {
            stabbed.step(STABBED, 0.0);
            let engine = stabbed.x_prev.unwrap() - stabbed.x_prev_prev.unwrap();
            assert!(engine < 0.0);
            assert_eq!(newest(&stabbed), engine);
        }
        assert!(stabbed.accel.holding());
        assert_eq!(stabbed.aems_share, row.aems_mix_s_rpm);
    }

    #[test]
    fn the_decel_curve_is_the_rows() {
        let dual = &crate::car_audio::DUAL_GINSU[5];
        assert_eq!(decel_curve(dual, 1_120.0), 0.0);
        assert!((decel_curve(dual, 1_526.0) - 406.0 / 1_473.0).abs() < 1e-3);
        assert_eq!(decel_curve(dual, 4_000.0), 1.0);
        assert_eq!(decel_curve(dual, 7_100.0), 0.0);
    }

    #[test]
    fn a_ginsu_level_is_seven_bits() {
        assert_eq!(ginsu_gain(32_767, CHANNEL_FULL), 1.0);
        assert_eq!(ginsu_gain(0, CHANNEL_FULL), 0.0);
        assert!((ginsu_gain(4_275, CHANNEL_FULL) - 16.0 / 127.0).abs() < 1e-6);
        // MIX G1: the channel inside the level, before the sum.
        assert_eq!(ginsu_gain(32_767, 23_171), 90.0 / 127.0);
        assert_eq!(ginsu_gain(32_767, 0), 0.0);
        assert_eq!(ginsu_gain(-5, CHANNEL_FULL), 0.0);
    }

    #[test]
    fn a_voice_wraps_at_its_loop() {
        let slot = Slot {
            rate: 22_050,
            samples: vec![0, 100, 200, 300],
            loop_start: 1,
            loop_end: 3,
        };
        let mut position = 2.5;
        // The linear read between 200 and 300; then from 300 to the loop's
        // start, 100.
        assert_eq!(read(&slot, position), 250.0);
        advance(&slot, &mut position, 1.0);
        assert_eq!(position, 3.5);
        assert_eq!(read(&slot, position), 200.0);
        advance(&slot, &mut position, 1.0);
        assert_eq!(position, 1.5);
    }

    /// Every bank in the table names a bank a row uses, and every row's bank
    /// is in the table.
    #[test]
    fn every_row_has_its_bank() {
        for row in &crate::car_audio::ENGINE_DATA {
            let bank = aems_data::bank(row.main_ram_bank).expect(row.main_ram_bank);
            assert!(bank.pitch_base_rpm >= 3_000);
        }
    }

    /// Item 37: at a steady cruise over 30 mph the engine's `x` takes a blip
    /// of 25 to 125 every 60 to 209 updates after 3 s, and none at 25 mph.
    #[test]
    fn a_steady_cruise_blips_now_and_then() {
        let run = |mph: f32| {
            let mut blip = CruiseBlip::default();
            let mut blips = 0;
            let mut peak = 0.0f32;
            let mut was = 0.0f32;
            for _ in 0..(60 * 20) {
                let x = blip.step(CONTROLLER_STEP_S, mph, 3.0);
                if x > 0.0 && was == 0.0 {
                    blips += 1;
                }
                peak = peak.max(x);
                was = x;
            }
            (blips, peak)
        };
        let (blips, peak) = run(50.0);
        assert!(
            (3..=17).contains(&blips),
            "{blips} blips in 17 s of blipping"
        );
        assert!((25.0..=125.0).contains(&peak), "{peak}");
        assert_eq!(run(25.0), (0, 0.0));
        // Revving is not cruising.
        let mut blip = CruiseBlip::default();
        for _ in 0..(60 * 20) {
            assert_eq!(blip.step(CONTROLLER_STEP_S, 50.0, 40.0), 0.0);
        }
    }

    /// `0x7337D0`'s arithmetic: the phase halved, converted, times 2^-31,
    /// then `p0 + (p1 - p0) x` in f32.
    #[test]
    fn the_linear_read_is_0x7337d0s() {
        assert_eq!(lerp32(1_000.0, 3_000.0, 0x8000_0000), 2_000.0);
        assert_eq!(lerp32(-32_768.0, 32_767.0, 0x4000_0000), -16_384.25);
        assert_eq!(lerp32(5.0, -7.0, 0), 5.0);
        // 0x7FFF_FFFF rounds to 2^31 in f32: the top phases read p1.
        assert_eq!(lerp32(5.0, -7.0, 0xFFFF_FFFF), -7.0);
        // The shift drops the low bit.
        assert_eq!(lerp32(100.0, 200.0, 1), 100.0);
        assert_eq!(lerp32(0.0, 1.0, 2), f32::from_bits(0x3000_0000));
        // The last three pin the arithmetic only: a call site's phase has
        // its low 16 bits 0, and its top one, 0x7FFF_8000 halved, is exact.
        assert_eq!(lerp32(0.0, 1.0, 0xFFFF_0000), 1.0 - 1.0 / 65_536.0);
    }

    /// `0x46F7D0`'s tachometer: the engine's `x` into a ring of two, the
    /// mean back on the rpm scale by the idle and limiter (`0x46F99A`).
    #[test]
    fn the_tachometer_averages_the_engine_over_two_updates() {
        let mut mixer = Mixer::new(setup_240sx());
        assert_eq!(mixer.tach_rpm(), None);
        run(&mut mixer, 3_000.0, 0.0, 60);
        let settled = mixer.tach_rpm().expect("pushed");
        assert!((settled - 3_000.0).abs() < 0.5, "{settled}");
        // Over 2,500 on the scale, so no rate limit: half the jump shows.
        mixer.step(5_000.0, 0.0);
        let half = mixer.tach_rpm().unwrap();
        assert!((half - 4_000.0).abs() < 0.5, "{half}");
        mixer.step(5_000.0, 0.0);
        let full = mixer.tach_rpm().unwrap();
        assert!((full - 5_000.0).abs() < 0.5, "{full}");
        // An ECU's new idle and limiter keep the needle where it stood.
        mixer.retune(900.0, 7_500.0);
        let kept = mixer.tach_rpm().unwrap();
        assert!((kept - 5_000.0).abs() < 0.5, "{kept}");
    }

    /// At the limiter the needle wobbles: 50 an update down to 200 under
    /// the engine's `x` and back (`0x46F8E1`), from the update after the
    /// limiter starts (`0x46F610` runs after the tachometer, `0x47C190`).
    #[test]
    fn the_tachometer_wobbles_at_the_limiter() {
        let mut mixer = Mixer::new(setup_240sx());
        let mut steps = 0;
        while !mixer.limiting {
            mixer.step(7_000.0, 0.0);
            steps += 1;
            assert!(steps < 600, "the limiter never started");
        }
        let at_start = mixer.tach_rpm().unwrap();
        assert!((at_start - 7_000.0).abs() < 0.5, "{at_start}");
        let mut wobble = Vec::new();
        let mut lowest = f32::MAX;
        for _ in 0..9 {
            mixer.step(7_000.0, 0.0);
            assert!(mixer.limiting);
            wobble.push(mixer.tach_wobble);
            lowest = lowest.min(mixer.tach_rpm().unwrap());
        }
        assert_eq!(
            wobble,
            [50.0, 100.0, 150.0, 200.0, 150.0, 100.0, 50.0, 0.0, 50.0]
        );
        // The deepest mean, 175 under 10,000 on the scale.
        let want = 800.0 + (8_825.0 / 9_000.0) * 6_200.0;
        assert!((lowest - want).abs() < 0.5, "{lowest} against {want}");
    }
}
