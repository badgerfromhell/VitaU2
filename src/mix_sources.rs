//! The mix maps' sources (items 38 and 91, research note N1a,
//! `tools/research-next/NEXT.md` and `n1_sources_spec.json`): the sixteen
//! output lanes (`+4..+40`) of each controller and sound object a map record
//! reads, and how a record's code finds them.
//!
//! - **Binding** (`0x4809E0`, `0x480910`, `0x480420`; `n1_bindings`): a
//!   controller code is masked `E0FFFFF0`, an object's `E0FFFFFF`, and both
//!   take the instance in bits 11 to 15; the pool is bits 16 to 23, the
//!   subtype bits 4 to 10, the lane bits 0 to 3. A spatial record's header
//!   names its position controller the same way. A control whose source is
//!   missing keeps its old binding; a missing scale or watched source, or a
//!   code 0, reads the compiled 32,767 (`0x7EDE80`).
//! - **The controllers** (`n1_basic`): `SFXCTL_MasterVol` (`0x471970`, the
//!   options' volumes, the pause and two race flags), `SFXCTL_Physics`
//!   (`0x470A60`, the speed on four scales, the engine, the wheels, the
//!   camera's slew, the Jump Camera's modes and the last lap's progress),
//!   `SFXCTL_Shifting`'s volumes (`0x45C210`) and `SFXCTL_Skid` (`0x47BDF0`).
//! - **The objects' exports** (`n1_feedback`, `n1_aux_exports`,
//!   `n1_positions`): the gear change's state (`0x45E650`), the speech
//!   (`0x4751A0`), the drive-bys' pulse (`0x474A20`), traffic's volume and
//!   horn (`0x462240`, `0x4624C0`) and the NIS stream's flags (`0x475330`);
//!   a pulse is set by its trigger before the mix and cleared by its writer
//!   after it.
//! - **The position controllers** (`0x45DF00`): a source's whole metres and
//!   angle word from the car and from the camera, the angle by the
//!   executable's arcsine table (`0x43C490`, `ai_planner::asin16`).
//!
//! Every lane a callback does not write keeps its value; a lane starts at 0
//! (`0x45E350`).

use crate::sound_mix;

/// A controller's or an object's sixteen output lanes.
pub type Lanes = [i32; 16];

/// `0x789CF4`: 32,767.
const FULL: f32 = f32::from_bits(0x46FF_FE00);
/// `0x78426C`: metres a second to miles an hour.
const MPH: f32 = f32::from_bits(0x400F_2B02);
/// `0x786460`, `0x7875BC`, `0x78425C`, `0x78AABC`: Physics' four speed
/// scales, 1/30, 1/60, 1/100 and 1/140 mph.
const SPEED_SCALES: [f32; 4] = [
    f32::from_bits(0x3D08_8889),
    f32::from_bits(0x3C88_8889),
    f32::from_bits(0x3C23_D70A),
    f32::from_bits(0x3BEA_0EA1),
];
/// `0x784500`, `0x78A290`: the engine's top on the sound's scale, and
/// 1/9,000.
const ENGINE_TOP: f32 = f32::from_bits(0x461C_4000);
const ENGINE_SCALE: f32 = f32::from_bits(0x38E9_0453);
/// `0x78AAB8`: the last lap's progress scale, 32,797 (not 32,767).
const PROGRESS: f32 = f32::from_bits(0x4700_1D00);
/// `0x78A6C8`: 1/32,767.
const RECIPROCAL: f32 = f32::from_bits(0x3800_0100);
/// The camera's slew targets by view (`0x470B9A`): far, close, bumper,
/// the unused 3, hood, super far.
const VIEW_TARGETS: [i32; 6] = [32_000, 32_000, 0, 0, 4_000, 32_000];
/// The compiled fallback a missing scale or watched source reads
/// (`0x7EDE80`).
pub const FALLBACK: i32 = 32_767;

fn wrap(value: i64) -> i32 {
    value as i32
}

/// `0x468E70`: a step toward `target` of at most `step`, the rise capped
/// first.
pub fn slew(old: i32, target: i32, step: i32) -> i32 {
    let high = old.wrapping_add(step);
    let low = old.wrapping_sub(step);
    if target > high {
        high
    } else if target < low {
        low
    } else {
        target
    }
}

/// `0x45C210`: the shifting controller's volume lanes. With the options'
/// seven volumes (master, speech and movies, menu music, game music,
/// effects, engine, tyres) lanes 0, 1, 3, 4 and 5 are the speech, menu
/// music, effects, engine and tyres times the master; without them 32,767.
/// Lane 2 copies the global export (`0x7ED344`), lane 6 its complement.
pub fn shifting(out: &mut Lanes, volume: Option<&[f32; 7]>, export: i32) {
    for (lane, field) in [(0, 1), (1, 2), (3, 4), (4, 5), (5, 6)] {
        out[lane] = match volume {
            None => 32_767,
            Some(v) => {
                (f64::from(v[field]) * f64::from(v[0]) * f64::from(FULL)).trunc() as i64 as i32
            }
        };
    }
    out[2] = export;
    out[6] = 32_767i32.wrapping_sub(export).clamp(0, 32_767);
}

/// The race's last-lap fields Physics' lane 9 reads (`0x89E7B0`,
/// `0x89E7C0`..`0x89E7CC`, `0x890118`, the player's descriptor).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Race {
    pub active: bool,
    pub counts: [i32; 4],
    pub pointer: bool,
    pub lap: i32,
    pub lap_count: i32,
    pub completed: i32,
}

/// What `0x470A60` reads of the player's car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Physics {
    /// Metres a second (`car +0x430`).
    pub speed: f32,
    /// The engine on the sound's 1,000 to 10,000 scale (the common
    /// receiver's `+0x48`).
    pub engine: f32,
    /// The share of the wheels on the ground (`0x5EC1F0`), 0 to 1.
    pub contacts: f32,
    /// The camera's view (`0x502500`).
    pub view: i32,
    /// The player's mode (`player +0x58`) and its camera's state word
    /// (`+0x238 +0xC`), none where there is no camera.
    pub mode: i32,
    pub state: Option<i32>,
    pub race: Race,
}

/// `0x470A60`: Physics' lanes 0 to 9. A final-lap race whose counts sum to
/// zero divides by zero in the original; it is refused (`Err`) and the
/// lanes so far kept.
pub fn physics(out: &mut Lanes, input: &Physics) -> Result<(), ()> {
    let mph = (f64::from(input.speed) * f64::from(MPH)).abs();
    for (lane, scale) in SPEED_SCALES.iter().enumerate() {
        out[lane] = ((mph * f64::from(*scale) * 32_767.0).trunc() as i64).clamp(0, 32_767) as i32;
    }
    out[4] =
        (((f64::from(ENGINE_TOP) - f64::from(input.engine)) * f64::from(ENGINE_SCALE) * 32_767.0)
            .trunc() as i64)
            .clamp(0, 32_767) as i32;
    out[5] = i32::from(input.contacts < 1.0);
    let target = usize::try_from(input.view)
        .ok()
        .and_then(|view| VIEW_TARGETS.get(view))
        .copied()
        .unwrap_or(0);
    out[6] = slew(out[6], target, 16_383);
    out[7] = 0;
    out[8] = 0;
    if matches!(input.mode, 6 | 7) {
        out[if input.state == Some(1) { 8 } else { 7 }] = 1;
    }
    let race = &input.race;
    if !race.active {
        out[9] = 0;
    } else {
        let total = race
            .counts
            .iter()
            .fold(0i32, |acc, &count| acc.wrapping_add(count));
        if total == 1 {
            out[9] = 0;
        } else if race.pointer && race.lap == race.lap_count.wrapping_sub(1) {
            if total == 0 {
                return Err(());
            }
            let numerator = total.wrapping_sub(race.completed);
            let target = (f64::from(numerator) / f64::from(total) * f64::from(PROGRESS)).trunc()
                as i64 as i32;
            out[9] = slew(out[9], target, 491);
        }
    }
    Ok(())
}

/// `0x47BDF0`: the skid controller's lanes 0 to 2, each pair of the right
/// and left sides averaged (the slide, the drift and the scrub, `+0x194`
/// with `+0x1A0` and on), and lane 3 the most of them times 32, to 32,767.
pub fn skid(out: &mut Lanes, values: &[i32; 6]) {
    for lane in 0..3 {
        out[lane] = values[lane].wrapping_add(values[lane + 3]) >> 1;
    }
    let most = out[0].max(out[1]).max(out[2]);
    out[3] = wrap(i64::from(most) << 5).clamp(0, 32_767);
}

/// `0x471970`'s volume pass (W1's `global_volume`): the options' seven
/// volumes as lanes 0 to 5 (inverted, `1 - v master curve`) and 8 to 13
/// (direct), in the volumes' order 2, 3, 1, 4, 6, 5.
pub fn global_volume(values: &[f32; 7]) -> ([i32; 6], [i32; 6]) {
    let master = f64::from(values[0]);
    let factor = master_curve(master);
    let order = [2, 3, 1, 4, 6, 5];
    let inverted =
        order.map(|i| ((1.0 - f64::from(values[i]) * master * factor) * 32_767.0).trunc() as i32);
    let direct = order.map(|i| (f64::from(values[i]) * master * 32_767.0).trunc() as i32);
    (inverted, direct)
}

/// The master's curve in the inverted lanes (`0x471970`): shape 0 at the
/// master's complement, over 32,767.
fn master_curve(master: f64) -> f64 {
    let point = 32_767 - (master * 32_767.0).trunc() as i32;
    f64::from(sound_mix::shape0(point)) * f64::from(RECIPROCAL)
}

/// What an option at `option` moves a channel by with Master Volume at
/// `master` (both 0 to 1): the inverted lane's product, the option times the
/// master times the master's curve, which the controls carry into their
/// level (`0x471970`, W1's control). Every channel the four maps give an
/// option is linear in it (N35: Effects 0.25 gives the NIS channel 1,541
/// against 6,157 at 1.0); the master is not (0.5 gives about 0.353, 0.25
/// about 0.095). Ours where it is used: the level of a sound no channel
/// carries (the front end's, and every sound with the mix maps off), so the
/// master moves it as it moves the rest.
pub fn option_scale(master: f32, option: f32) -> f32 {
    let master = f64::from(master.clamp(0.0, 1.0));
    (f64::from(option.clamp(0.0, 1.0)) * master * master_curve(master)) as f32
}

/// The Master Volume whose [`option_scale`] at a full option is `heard`, 0
/// to 1 (ours): an older settings file's Master Volume, a straight multiply,
/// carried onto the original's curve so its level stays in every channel
/// (`settings_store`). What reads Master straight, as the original's
/// movies and [`sfx_volume`] do, hears it louder: `heard` 0.5 is about
/// 0.611, +1.7 dB.
pub fn master_for(heard: f32) -> f32 {
    let heard = heard.clamp(0.0, 1.0);
    if option_scale(1.0, 1.0) <= heard {
        return 1.0;
    }
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..40 {
        let middle = 0.5 * (low + high);
        if option_scale(middle, 1.0) < heard {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

/// What `0x471970` reads beyond the volumes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MasterFlags {
    /// `0x89E7D8`, `0x890108`, `0x89E7D9`, `0x890104`: a drag, a drift.
    pub drag: bool,
    pub other: bool,
    pub drift: bool,
    pub force: bool,
    /// `0x82B9C8` and its `+0x98` word.
    pub music_pointer: bool,
    pub music98: i32,
    /// The sound manager's pause byte (`+0x13`).
    pub manager13: bool,
    /// The game's flow state (`0x8900D8`'s word) and its gates.
    pub main_kind: Option<i32>,
    pub scene_finished: bool,
    pub career_pointer: bool,
    pub career14: i32,
    /// `0x89E7D8`'s movie: enabled, present and its kind.
    pub movie_enabled: bool,
    pub movie_pointer: bool,
    pub movie_kind: i32,
    /// `0x89E7B0`, `0x890118` and its mode, the three players' flags.
    pub race_kind: i32,
    pub race_pointer: bool,
    pub race_class: i32,
    pub players: [i32; 3],
}

/// `0x471970`: MasterVol's lanes. With the volumes, lanes 0 to 5 and 8 to
/// 13 are the volume pass's, lane 14 full in a drag or a drift (or with
/// the music's mute) and else lane 1, which is also the export
/// (`0x7ED344`, returned); without them those lanes and the export keep.
/// Lane 6 is the pause, lane 15 a movie of kind 30 to 34, lane 7 a race of
/// kind 8 and class 4 with no player's flag.
pub fn mastervol(out: &mut Lanes, volume: Option<&[f32; 7]>, flags: &MasterFlags) -> Option<i32> {
    let mut export = None;
    if let Some(values) = volume {
        let (inverted, direct) = global_volume(values);
        out[..6].copy_from_slice(&inverted);
        out[8..14].copy_from_slice(&direct);
        let override_ = flags.drag
            || flags.other
            || flags.drift
            || flags.force
            || (flags.music_pointer && flags.music98 == 0);
        out[14] = if override_ { 32_767 } else { out[1] };
        export = Some(out[14]);
    }
    let pause = flags.manager13
        || flags.main_kind == Some(1)
        || (flags.main_kind == Some(7) && flags.scene_finished)
        || (flags.main_kind == Some(5) && flags.career_pointer && flags.career14 != 0);
    out[6] = i32::from(pause);
    out[15] = i32::from(
        flags.movie_enabled && flags.movie_pointer && (30..=34).contains(&flags.movie_kind),
    );
    out[7] = i32::from(
        flags.race_kind == 8
            && flags.race_pointer
            && flags.race_class == 4
            && (flags.players[0] | flags.players[1] | flags.players[2]) == 0,
    );
    export
}

/// `0x45E650`: the gear change object's lane 6, the shifting controller's
/// state (`+0x78`) being 1.
pub fn shift_export(out: &mut Lanes, state: i32) {
    out[6] = i32::from(state == 1);
}

/// `0x4751A0`: the speech's lanes 0 and 1. A blocked manager or wrapper, or
/// no stream in state 2, clears both; otherwise lane 0 (mode 3) or lane 1
/// is set and the other kept.
pub fn speech_exports(
    out: &mut Lanes,
    manager5d: bool,
    wrapper_pointer: bool,
    wrapper4c: i32,
    stream_index: i32,
    stream_state: i32,
    mode: i32,
) {
    let busy = stream_index >= 0 && stream_state == 2;
    if manager5d || (wrapper_pointer && wrapper4c == 1) || !busy {
        out[0] = 0;
        out[1] = 0;
    } else {
        out[if mode == 3 { 0 } else { 1 }] = 1;
    }
}

/// `0x474A20`: the drive-by's lane 5, set when an entry or an exit is
/// accepted with a free slot of its two.
pub fn driveby_export(
    out: &mut Lanes,
    enter: bool,
    leave: bool,
    enter_slots: [bool; 2],
    leave_slots: [bool; 2],
) {
    let accepted =
        (enter && !enter_slots.iter().all(|&s| s)) || (leave && !leave_slots.iter().all(|&s| s));
    if accepted {
        out[5] = 1;
    }
}

/// The objects whose writers clear their pulses after the mix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pulse {
    /// `0x47F100`: the bottoming out's lanes 0 and 1.
    Bottom,
    /// `0x47E0D0`: the drive-by's lane 5.
    DriveBy,
    /// `0x47E8D0`: traffic's woosh's lane 2.
    TrafficWoosh,
    /// `0x47E2C0`: a woosh's lane 6.
    Woosh,
}

/// A writer's clear of its pulse lanes.
pub fn clear_exports(out: &mut Lanes, pulse: Pulse) {
    let lanes: &[usize] = match pulse {
        Pulse::Bottom => &[0, 1],
        Pulse::DriveBy => &[5],
        Pulse::TrafficWoosh => &[2],
        Pulse::Woosh => &[6],
    };
    for &lane in lanes {
        out[lane] = 0;
    }
}

/// `0x462240`'s volume, and any object's effects volume (`V10 V0 32,767`):
/// 32,767 without the options' volumes.
pub fn sfx_volume(volume: Option<&[f32; 7]>) -> i32 {
    match volume {
        None => 32_767,
        Some(v) => (f64::from(v[4]) * f64::from(v[0]) * f64::from(FULL)).trunc() as i32,
    }
}

/// `0x462240`: traffic's engine's lane 3, the effects volume, written before
/// its receiver is tested.
pub fn traffic_engine(out: &mut Lanes, volume: Option<&[f32; 7]>) {
    out[3] = sfx_volume(volume);
}

/// `0x461B60`: a collision receiver's object (N1a, N82). Lanes 0 to 2
/// cleared each update; on the first update after its source is bound
/// (`+0xBC`) with the receiver active (`+0x3C`), lane 4 the strength times
/// 255, and by the kind's trigger (`0x461CC8`, the hit not yet finished,
/// `+0x132`) lane 0 or 1 set with lane 5 or 6 the level, or lane 2 set: the
/// level the strength times the distance's attenuation (the nearest
/// player within 40 m, none 0) times 255, then the effects volume, each
/// product's top 17 bits.
#[allow(clippy::too_many_arguments)]
pub fn collision(
    out: &mut Lanes,
    active: bool,
    first: bool,
    strength: i32,
    nearest: Option<f32>,
    volume: Option<&[f32; 7]>,
    new_hit: bool,
    kind: i32,
) {
    out[0] = 0;
    out[1] = 0;
    out[2] = 0;
    if !(active && first) {
        return;
    }
    out[4] = strength.wrapping_mul(255);
    let attenuation = nearest.map_or(0, |distance| {
        let held = f64::from(distance.clamp(0.0, 40.0));
        ((1.0 - held / 40.0) * 32_767.0) as i32
    });
    let level = strength.wrapping_mul(attenuation).wrapping_mul(255) >> 15;
    let level = level.wrapping_mul(sfx_volume(volume)) >> 15;
    let trigger = if new_hit && (0..=8).contains(&kind) {
        crate::contact_sound::TRIGGER[kind as usize]
    } else {
        3
    };
    match trigger {
        0 | 1 => {
            out[usize::from(trigger)] = 1;
            out[5 + usize::from(trigger)] = level;
        }
        2 => out[2] = 1,
        _ => {}
    }
}

/// `0x4624C0`: traffic's horn's lane 1, its event held.
pub fn traffic_horn(out: &mut Lanes, event_present: bool) {
    out[1] = i32::from(event_present);
}

/// `0x475330`, `0x475494`: the NIS stream's lane 5, a race of kind 2, and
/// lane 6, the flow's state 7.
pub fn nis(
    out: &mut Lanes,
    race_pointer: bool,
    race_kind: i32,
    main_pointer: bool,
    main_kind: i32,
) {
    out[5] = i32::from(race_pointer && race_kind == 2);
    out[6] = i32::from(main_pointer && main_kind == 7);
}

/// `0x401150`: the whole metres between two points in the ground plane, the
/// differences of the `f32`s taken wide.
pub fn distance(source: [f32; 2], listener: [f32; 2]) -> i32 {
    let dx = f64::from(source[0]) - f64::from(listener[0]);
    let dy = f64::from(source[1]) - f64::from(listener[1]);
    (dy * dy + dx * dx).sqrt().trunc() as i32
}

/// `0x45DE60`: the angle word of a source round a listener along its axis:
/// a quarter turn less the arcsine of the cosine (`0x43C490`), mirrored on
/// the listener's other side; a source on the listener is straight ahead.
pub fn pan(source: [f32; 2], listener: [f32; 2], axis: [f32; 2]) -> i32 {
    let dx = source[0] - listener[0];
    let dy = source[1] - listener[1];
    let wide = (f64::from(dy) * f64::from(dy) + f64::from(dx) * f64::from(dx)).sqrt();
    let length = wide as f32;
    let (nx, ny) = if wide == 0.0 {
        (1.0f32, 0.0f32)
    } else {
        (
            (f64::from(dx) / f64::from(length)) as f32,
            (f64::from(dy) / f64::from(length)) as f32,
        )
    };
    let dot = (f64::from(nx) * f64::from(axis[0]) + f64::from(ny) * f64::from(axis[1])) as f32;
    let mut value = (16_384 - i32::from(crate::ai_planner::asin16(dot))) & 0xFFFF;
    if f64::from(nx) * f64::from(axis[1]) - f64::from(ny) * f64::from(axis[0]) < 0.0 {
        value = 65_535 - value;
    }
    value
}

/// A listener: a place in the ground plane and its heading there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Listener {
    pub position: [f32; 2],
    pub axis: [f32; 2],
}

/// `0x45DF00` through `0x45E100`: a position controller's lanes. Lane 0 is
/// the source's whole metres from the car, 1 from the camera, 2 its angle
/// round the car, 3 round the camera. With no source an ordinary tick keeps
/// every lane (`0x45E100`), a direct call writes -1, -1, 0, 0; so does no
/// camera. Modes 0 and 1 write the camera's lanes and the car's, 2 and 3
/// the car's only, any other neither; a clear `+0x74` clears lanes 5, 6 and
/// 10.
#[allow(clippy::too_many_arguments)]
pub fn spatial_exports(
    out: &mut Lanes,
    source: Option<[f32; 3]>,
    camera_gate: bool,
    mode: i32,
    field74: i32,
    car: Listener,
    camera: Listener,
    direct: bool,
) {
    let Some(source) = source else {
        if direct {
            out[..4].copy_from_slice(&[-1, -1, 0, 0]);
        }
        return;
    };
    if !camera_gate {
        out[..4].copy_from_slice(&[-1, -1, 0, 0]);
        return;
    }
    let at = [source[0], source[1]];
    if matches!(mode, 0 | 1) {
        out[1] = distance(at, camera.position);
        out[3] = pan(at, camera.position, camera.axis);
    }
    if (0..=3).contains(&mode) {
        out[0] = distance(at, car.position);
        out[2] = pan(at, car.position, car.axis);
    }
    if field74 == 0 {
        out[5] = 0;
        out[6] = 0;
        out[10] = 0;
    }
}

/// A record's role as its binder treats it (`n1_bindings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A control's private input (`0x4809E0`).
    ControllerInput,
    /// A control's or an external's scale (`0x480910`).
    Scale,
    /// An external's watched source (`0x480910`).
    WatchedOutput,
    /// A spatial record's header (`0x480420`).
    PositionController,
}

/// A code decoded for one instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decoded {
    pub effective: u32,
    /// `0x60000000` a controller, `0x40000000` an object, else neither.
    pub kind: u32,
    pub pool: u32,
    pub instance: u32,
    pub subtype: u32,
    pub lane: u32,
}

/// `0x4809E0`, `0x480910`, `0x480420`: a code with the instance's bits.
pub fn decode(code: u32, role: Role, instance: u32) -> Decoded {
    let mut kind = code & 0xE000_0000;
    let effective = if role == Role::PositionController {
        kind = 0x6000_0000;
        ((code | (instance << 11)) & 0x00FF_FFF0) | 0x6000_0000
    } else if kind == 0x4000_0000 || kind == 0x6000_0000 {
        let mask = if kind == 0x6000_0000 {
            0xE0FF_FFF0
        } else {
            0xE0FF_FFFF
        };
        (code & mask) | (instance << 11)
    } else {
        code
    };
    Decoded {
        effective,
        kind,
        pool: (effective >> 16) & 255,
        instance: (effective >> 11) & 31,
        subtype: (effective >> 4) & 127,
        lane: code & 15,
    }
}

/// One controller or object a receiver keeps (`0x468FE0`'s list entry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    pub pool: u32,
    pub instance: u32,
    pub kind: u32,
    pub subtype: u32,
}

/// A code's binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// A node's lane (a position controller's lane 0, its output block).
    Bound { node: usize, lane: usize },
    /// `0x4809E0` found nothing: the control keeps its old binding.
    Retained,
    /// `0x480910` found nothing, or the code is 0: the compiled 32,767.
    Fallback,
    /// A spatial record whose position controller is missing:
    /// `0x468430` dereferences it, outside the original's valid domain.
    Invalid,
}

/// `0x468FE0`/`0x468F70`: the first node of the code's pool, instance, kind
/// and subtype.
pub fn resolve(code: u32, role: Role, instance: u32, nodes: &[Node]) -> Resolved {
    let d = decode(code, role, instance);
    let found = if d.kind == 0x4000_0000 || d.kind == 0x6000_0000 {
        nodes.iter().position(|n| {
            n.pool == d.pool
                && n.instance == d.instance
                && n.kind == d.kind
                && n.subtype == d.subtype
        })
    } else {
        None
    };
    match (found, role) {
        (Some(node), Role::PositionController) => Resolved::Bound { node, lane: 0 },
        (Some(node), _) => Resolved::Bound {
            node,
            lane: d.lane as usize,
        },
        (None, Role::PositionController) => Resolved::Invalid,
        (None, Role::ControllerInput) => Resolved::Retained,
        (None, _) => Resolved::Fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec_json::Json;

    /// MasterVol's lane 7 as the executable holds it (`0x471C50`): the
    /// race kind the dyno's (`cmp [0x89E7B0], 8`), the race object and its
    /// stage 4, the scene manager's three handles clear, then `+0x20` (lane
    /// 7, the lanes from `+4`) 1, else 0. A drag's byte is not read.
    #[test]
    fn lane_seven_is_the_dynos() {
        let dyno = MasterFlags {
            race_kind: 8,
            race_pointer: true,
            race_class: 4,
            ..MasterFlags::default()
        };
        let lane = |flags: &MasterFlags| {
            let mut out = [0; 16];
            mastervol(&mut out, None, flags);
            out[7]
        };
        assert_eq!(lane(&dyno), 1);
        assert_eq!(
            lane(&MasterFlags {
                players: [0, 1, 0],
                ..dyno
            }),
            0
        );
        assert_eq!(
            lane(&MasterFlags {
                race_class: 3,
                ..dyno
            }),
            0
        );
        assert_eq!(
            lane(&MasterFlags {
                race_kind: 1,
                drag: true,
                ..dyno
            }),
            0
        );
    }

    fn flags(json: &Json) -> MasterFlags {
        let i = |key: &str| json.at(key).i64() as i32;
        let b = |key: &str| json.at(key).bool();
        MasterFlags {
            drag: b("drag"),
            other: b("other"),
            drift: b("drift"),
            force: b("force"),
            music_pointer: b("music_pointer"),
            music98: i("music98"),
            manager13: b("manager13"),
            main_kind: (!json.at("main_kind").is_null()).then(|| i("main_kind")),
            scene_finished: b("scene_finished"),
            career_pointer: b("career_pointer"),
            career14: i("career14"),
            movie_enabled: b("movie_enabled"),
            movie_pointer: b("movie_pointer"),
            movie_kind: i("movie_kind"),
            race_kind: i("race_kind"),
            race_pointer: b("race_pointer"),
            race_class: i("race_class"),
            players: [i("player0"), i("player1"), i("player2")],
        }
    }

    /// An option moves a channel straight (N35: Effects 0.25, 1,541 of
    /// 6,157), the master by its curve (N35's master fixtures, the NIS
    /// channel 3: 585 at 0.25, 0 at 0, 6,157 at 1; 2,172 at 0.5 the port's
    /// map), and [`master_for`] undoes the master's.
    #[test]
    fn the_options_scale_by_the_masters_curve() {
        for option in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let scale = option_scale(1.0, option);
            assert!((scale - option).abs() < 1e-4, "{option}: {scale}");
        }
        assert!((option_scale(1.0, 0.25) * 6_157.0 - 1_541.0).abs() < 2.0);
        assert_eq!(option_scale(0.0, 1.0), 0.0);
        assert!((option_scale(0.25, 1.0) * 6_157.0 - 585.0).abs() < 2.0);
        assert!((option_scale(0.5, 1.0) * 6_157.0 - 2_172.0).abs() < 2.0);
        // An option at 0.5 under the master at 0.5: their product.
        let both = option_scale(0.5, 0.5) / option_scale(0.5, 1.0);
        assert!((both - 0.5).abs() < 1e-4, "{both}");
        let mut last = 0.0;
        for step in 0..=20 {
            let heard = step as f32 / 20.0;
            let master = master_for(heard);
            assert!(master >= last, "{heard}: {master} under {last}");
            last = master;
            if heard < 0.999 {
                assert!(
                    (option_scale(master, 1.0) - heard).abs() < 2e-3,
                    "{heard}: {master}"
                );
            } else {
                assert_eq!(master, 1.0);
            }
        }
        // An older file's Master 50 is about 61 on the curve; where Master
        // is read straight (the movies, `sfx_volume`'s lanes) that is
        // +1.7 dB over the old 50.
        assert!(
            (master_for(0.5) - 0.611).abs() < 0.002,
            "{}",
            master_for(0.5)
        );
        let straight = 20.0 * (master_for(0.5) / 0.5).log10();
        assert!((straight - 1.74).abs() < 0.02, "{straight}");
    }
}
