//! The intro cameras (item 157, research note O7: `o7_camera_lookup_spec.json`,
//! `o7_camera_curves_spec.json`, `o7_camera_finish_spec.json`).
//!
//! **The files.** The authored cameras are in `GLOBAL/InGameRace.bun`, a
//! container `0x8003B201` of 38 groups (`0x3B210`), one a scene, found by
//! the scene's name hash (`0x442980`); `InGameCommon.bun` holds the
//! generic six (`0x8003B202`, mode 2). A group has tracks named
//! `Track <n>` (`0x7880C0`, first match), a track has keys of 136 bytes.
//!
//! **The lookup** (`0x44FE80`): the track is `Track <camera>` of the scene's
//! group; the time is `elapsed / scene30` and outside `[0, 1]` the camera is
//! gone (the race's own takes over); the key is the last whose time is not
//! past it (`0x442AE0`), the key's end the next key's time or 1.
//!
//! **The curves** (`0x450040`, `0x574830`, `0x4462A0`): a key runs from a
//! start to an end for the eye, the look and the lens, with the ends'
//! tangents (the neighbouring key's blended in when it continues the curve),
//! in `u = (t - start) / (end - start)`: a cubic `((c3 u + c2) u + c1) u
//! + c0` where the key says cubic, a linear blend where not. The lens is a
//! 16-bit angle word, `2 * atan(lens / (1.33 * 12))`, curved as words.
//!
//! **The finish** (`0x453F50`): the eye and look in the key's space (0 the
//! car's, 1 the world's, 2 the car's translation, 3 the scene's `E0`), a
//! look-at with the world's up, the noise rotation (`0x441340`), the near
//! plane, the letterbox, and the depth of field.
//!
//! **The other modes.** The same format holds the instant replay's
//! cameras: the generic groups (mode 2) and the regions' own, one a road of
//! the race route's file (`0x8003B200` in `TRACKS/L4R?.BUN`, mode 1). Their
//! choice, their time, the captured orientation, the lag and the
//! constraints against the world and the cars (`0x444190`, `0x44AC10`,
//! `camera_constraint`) are `replay_shots`'. None of the race intros'
//! keys (mode 0) asks for a constraint.
//!
//! Left out, as no installed key asks for them: the smooth entry (every
//! key's is 0) and the FX call (every intensity is 0). Not built: the
//! committed readback's derivatives (`0x447280`).

use crate::ai_driver::sine16;
use crate::ai_planner::{asin16, heading16};
use crate::nis_bundle::{f32_at, u32_at, walk};
use crate::nis_cars::{point, product, Matrix};

fn f(x: f64) -> f64 {
    f64::from(x as f32)
}

fn w(x: f32) -> f64 {
    f64::from(x)
}

/// The game's scene-space constants (`o7_camera_curves.py`, `_finish.py`).
const TOLERANCE: f64 = 9.999_999_747_378_752e-6; // 0x7845A0
const EPSILON64: f64 = 1.0e-6; // 0x7862E0
const PHYSICAL: f64 = 1.330_000_042_915_344_2; // 0x7870A8
const SENSOR: f64 = 12.0; // 0x7870AC
const HUNDREDTH: f64 = 0.009_999_999_776_482_582; // 0x78425C
const LETTERBOX: f64 = 0.125; // 0x7870A4

/// Where the cameras are, and what a track is called.
pub const TRACK_NAME: &str = "Track ";

/// One 136-byte key (`0x442340`'s fields).
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub kind: u8,
    pub smooth_entry: u8,
    pub eye_interpolation: u8,
    pub look_interpolation: u8,
    pub eye_space: u8,
    pub look_space: u8,
    pub constrain_to_cars: u8,
    pub constrain_to_world: u8,
    pub ignore_orientation: u8,
    pub car_space_lag: u8,
    pub time: f32,
    pub start_tangent: f32,
    pub end_tangent: f32,
    pub start_eye: [f32; 3],
    pub end_eye: [f32; 3],
    pub start_look: [f32; 3],
    pub end_look: [f32; 3],
    pub start_lens: f32,
    pub end_lens: f32,
    pub start_near: f32,
    pub end_near: f32,
    pub start_noise_mag: f32,
    pub end_noise_mag: f32,
    pub start_noise_freq: f32,
    pub end_noise_freq: f32,
    pub start_focal: f32,
    pub end_focal: f32,
    pub start_aperture: u8,
    pub end_aperture: u8,
    pub start_letterbox: u8,
    pub end_letterbox: u8,
    pub start_fx: u8,
    pub end_fx: u8,
    pub start_tint: [u8; 3],
    pub end_tint: [u8; 3],
    pub start_gain: [u8; 2],
    pub end_gain: [u8; 2],
    pub start_bloom: u8,
    pub end_bloom: u8,
}

/// The size of a key.
pub const KEY_BYTES: usize = 136;

impl Key {
    pub fn parse(b: &[u8]) -> Option<Key> {
        let v3 = |at: usize| Some([f32_at(b, at)?, f32_at(b, at + 4)?, f32_at(b, at + 8)?]);
        let fl = |at: usize| f32_at(b, at);
        Some(Key {
            kind: *b.first()?,
            smooth_entry: *b.get(1)?,
            eye_interpolation: *b.get(2)?,
            look_interpolation: *b.get(3)?,
            eye_space: *b.get(4)?,
            look_space: *b.get(5)?,
            constrain_to_cars: *b.get(6)?,
            constrain_to_world: *b.get(7)?,
            ignore_orientation: *b.get(8)?,
            car_space_lag: *b.get(9)?,
            time: fl(0x0C)?,
            start_tangent: fl(0x10)?,
            end_tangent: fl(0x14)?,
            start_eye: v3(0x18)?,
            end_eye: v3(0x24)?,
            start_look: v3(0x30)?,
            end_look: v3(0x3C)?,
            start_lens: fl(0x48)?,
            end_lens: fl(0x4C)?,
            start_near: fl(0x50)?,
            end_near: fl(0x54)?,
            start_noise_mag: fl(0x58)?,
            end_noise_mag: fl(0x5C)?,
            start_noise_freq: fl(0x60)?,
            end_noise_freq: fl(0x64)?,
            start_focal: fl(0x68)?,
            end_focal: fl(0x6C)?,
            start_aperture: *b.get(0x70)?,
            end_aperture: *b.get(0x71)?,
            start_letterbox: *b.get(0x72)?,
            end_letterbox: *b.get(0x73)?,
            start_fx: *b.get(0x74)?,
            end_fx: *b.get(0x75)?,
            start_tint: [*b.get(0x76)?, *b.get(0x77)?, *b.get(0x78)?],
            end_tint: [*b.get(0x79)?, *b.get(0x7A)?, *b.get(0x7B)?],
            start_gain: [*b.get(0x7C)?, *b.get(0x7D)?],
            end_gain: [*b.get(0x7E)?, *b.get(0x7F)?],
            start_bloom: *b.get(0x80)?,
            end_bloom: *b.get(0x81)?,
        })
    }
}

/// A camera track: `Track <n>`.
#[derive(Clone, Debug, PartialEq)]
pub struct CamTrack {
    /// Where its header is in the file.
    pub offset: usize,
    pub name: String,
    /// `+0x0C`: how long a generic track lasts, seconds.
    pub length: f32,
    pub keys: Vec<Key>,
}

/// A scene's cameras.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Where its chunk is in the file.
    pub offset: usize,
    pub hash: u32,
    /// 0 the scenes' (`0x8003B201`), 1 `0x8003B200`'s, 2 the generic
    /// (`0x8003B202`).
    pub mode: u8,
    pub tracks: Vec<CamTrack>,
}

/// `0x44A6C0`: every camera group of a file's bytes.
pub fn parse_groups(bytes: &[u8]) -> Vec<Group> {
    let mut groups = Vec::new();
    walk(
        bytes,
        0,
        bytes.len(),
        &mut Vec::new(),
        &mut |id, at, size, path| {
            if id != 0x0003_B210 {
                return;
            }
            let mode = if path.contains(&0x8003_B201) {
                0
            } else if path.contains(&0x8003_B202) {
                2
            } else if path.contains(&0x8003_B200) {
                1
            } else {
                3
            };
            let (Some(hash), Some(count)) = (u32_at(bytes, at + 8), u32_at(bytes, at + 12)) else {
                return;
            };
            let end = at + 8 + size;
            let mut tracks = Vec::new();
            let mut p = at + 16;
            for _ in 0..count {
                let Some(&n) = bytes.get(p + 0x10) else {
                    return;
                };
                let keys_count = n as i8;
                if keys_count < 0 {
                    return;
                }
                let name_bytes = bytes.get(p + 0x12..p + 0x20).unwrap_or(&[]);
                let stop = name_bytes
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(name_bytes.len());
                let name = String::from_utf8_lossy(&name_bytes[..stop]).into_owned();
                let mut keys = Vec::new();
                for key in 0..keys_count as usize {
                    let k = p + 32 + KEY_BYTES * key;
                    match bytes.get(k..k + KEY_BYTES).and_then(Key::parse) {
                        Some(key) => keys.push(key),
                        None => return,
                    }
                }
                tracks.push(CamTrack {
                    offset: p,
                    name,
                    length: f32_at(bytes, p + 0x0C).unwrap_or(0.0),
                    keys,
                });
                p += 32 + KEY_BYTES * keys_count as usize;
            }
            if p == end {
                groups.push(Group {
                    offset: at,
                    hash,
                    mode,
                    tracks,
                });
            }
        },
    );
    groups
}

/// `0x442980`: the scene's group, the first of mode 0 with its hash.
pub fn find_group(groups: &[Group], hash: u32) -> Option<&Group> {
    groups.iter().find(|g| g.mode == 0 && g.hash == hash)
}

impl Group {
    /// `0x447C00`: `Track <n>`, the first exact match.
    pub fn track(&self, camera: u32) -> Option<&CamTrack> {
        let name = format!("{TRACK_NAME}{camera}");
        self.tracks.iter().find(|t| t.name == name)
    }
}

/// `0x442AE0`: the last key whose time is not past `t` (0 when none is,
/// -1 for no keys).
pub fn key_index(times: &[f32], t: f32) -> i32 {
    let mut i = times.len() as i32 - 1;
    while i > 0 && !(times[i as usize] <= t) {
        i -= 1;
    }
    i
}

/// `0x442D00`: key `i`'s time, 0 before the first and 1 past the last.
pub fn key_time(times: &[f32], i: i32) -> f32 {
    if i < 0 {
        0.0
    } else {
        times.get(i as usize).copied().unwrap_or(1.0)
    }
}

impl CamTrack {
    /// [`key_index`] on the track's own keys.
    pub fn index_at(&self, t: f32) -> i32 {
        let mut i = self.keys.len() as i32 - 1;
        while i > 0 && !(self.keys[i as usize].time <= t) {
            i -= 1;
        }
        i
    }

    /// [`key_time`] on the track's own keys.
    pub fn time_of(&self, i: i32) -> f32 {
        if i < 0 {
            0.0
        } else {
            self.keys.get(i as usize).map_or(1.0, |key| key.time)
        }
    }
}

/// `0x4418E0`: the address of key `i` of a track at `base` of `count` keys,
/// `None` unless `i` is `min(max(i, 0), count - 1)` (a track with no keys
/// and index -1 passes, as the original's literal compare does).
pub fn key_address(base: usize, count: i32, i: i32) -> Option<usize> {
    (i == i.max(0).min(count - 1)).then(|| (base as i64 + 32 + 136 * i64::from(i)) as usize)
}

/// What a lookup found (`0x44FE80`).
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved<'a> {
    /// The group is absent: no camera.
    NoGroup,
    /// The time is outside 0 to 1: no camera.
    OutOfRange,
    /// The named track.
    Track {
        track: &'a CamTrack,
        index: i32,
        start: f32,
        end: f32,
    },
    /// The group has no such track: the manual key (`0x7EC7B0`, one key at
    /// time 0).
    Manual { index: i32, start: f32, end: f32 },
}

/// The camera of scene `hash`, track `camera`, at the normalised time `t`.
pub fn resolve(groups: &[Group], hash: u32, camera: u32, t: f32) -> Resolved<'_> {
    let Some(group) = find_group(groups, hash) else {
        return Resolved::NoGroup;
    };
    if !(0.0..=1.0).contains(&t) {
        return Resolved::OutOfRange;
    }
    match group.track(camera) {
        Some(track) => {
            let index = track.index_at(t);
            Resolved::Track {
                track,
                index,
                start: track.time_of(index),
                end: track.time_of(index + 1),
            }
        }
        None => {
            let times = [0.0f32];
            let index = key_index(&times, t);
            Resolved::Manual {
                index,
                start: key_time(&times, index),
                end: key_time(&times, index + 1),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The curves
// ---------------------------------------------------------------------------

/// `0x43C490` by `ai_planner`.
pub fn asin_word(x: f32) -> u16 {
    asin16(x)
}

/// `0x43E6D0`: the angle word of `(a, b)` from the first axis. The research's
/// `atan_word(y, x)` is `heading16(y, x)` in the call order.
pub fn atan_word(a: f32, b: f32) -> u16 {
    heading16(a, b)
}

fn signed16(v: u16) -> i32 {
    i32::from(v as i16)
}

/// The lens' angle word, `2 * atan(lens / F(1.33 * 12))`, low 16 bits.
pub fn lens_angle(lens: f32) -> u16 {
    let focal = f(PHYSICAL * SENSOR) as f32;
    atan_word(lens, focal).wrapping_shl(1)
}

/// `0x443D80`: the lens tangent in words.
pub fn lens_tangent(lens: f32, tangent: f32) -> f32 {
    let a = signed16(lens_angle(lens));
    let b = signed16(lens_angle(f(w(lens) + w(tangent) * HUNDREDTH) as f32));
    f(f64::from(b - a) * 100.0) as f32
}

/// `0x574830`: a cubic's coefficients from its ends and their tangents.
pub fn coefficients(p0: f32, p1: f32, t0: f32, t1: f32) -> [f32; 4] {
    let d = w(p1) - w(p0);
    [
        f(w(t0) + w(t1) - 2.0 * d) as f32,
        f(3.0 * d - w(t1) - 2.0 * w(t0)) as f32,
        t0,
        p0,
    ]
}

/// `0x574870`: the cubic at `u`, stored.
pub fn cubic(c: &[f32; 4], u: f64) -> f32 {
    f(((u * w(c[0]) + w(c[1])) * u + w(c[2])) * u + w(c[3])) as f32
}

/// The cubic wide, for the scalars a consumer multiplies on.
fn cubic_wide(c: &[f32; 4], u: f64) -> f64 {
    ((u * w(c[0]) + w(c[1])) * u + w(c[2])) * u + w(c[3])
}

/// `0x446180`/`0x446210`: a component from its ends and tangents, cubic or
/// the linear blend.
pub fn motion(p0: f32, p1: f32, t0: f32, t1: f32, u: f64, cubic_flag: bool) -> f32 {
    if cubic_flag {
        cubic(&coefficients(p0, p1, t0, t1), u)
    } else {
        f(f(w(p0) * (1.0 - u)) + w(p1) * u) as f32
    }
}

/// The ground's delta for one end of a key (`0x4427C0`): the world's height
/// under the end less the scene's origin height, 0 without contact. The
/// research's fixtures hold one number for every end.
pub type GroundFn<'a> = &'a dyn Fn(&Key, bool, bool) -> f32;

/// An endpoint of a key's eye (`look` false) or look, mirrored in Y when
/// the world is, with the ground's delta added to Z in scene space
/// (`0x447A30`, `0x447A80`, `0x4427C0`).
pub fn endpoint(key: &Key, look: bool, end: bool, mirror: bool, ground: GroundFn) -> [f32; 3] {
    let (mut value, space) = match (look, end) {
        (false, false) => (key.start_eye, key.eye_space),
        (false, true) => (key.end_eye, key.eye_space),
        (true, false) => (key.start_look, key.look_space),
        (true, true) => (key.end_look, key.look_space),
    };
    if mirror {
        value[1] = -value[1];
    }
    if space == 3 {
        value[2] = f(w(value[2]) + w(ground(key, look, end))) as f32;
    }
    value
}

/// An end's tangents: the eye's, the look's and the lens'.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tangent {
    pub eye: [f32; 3],
    pub look: [f32; 3],
    pub lens: f32,
    pub blend: bool,
}

/// `0x44A160`/`0x4434F0`: whether the neighbour continues the curve at the
/// end `end` of `key` (its `nend`).
pub fn compatible(key: &Key, end: bool, next: &Key, nend: bool) -> bool {
    if key.kind != next.kind || key.eye_space != next.eye_space || key.look_space != next.look_space
    {
        return false;
    }
    let (tangent, lens, eye, look) = if end {
        (key.end_tangent, key.end_lens, key.end_eye, key.end_look)
    } else {
        (
            key.start_tangent,
            key.start_lens,
            key.start_eye,
            key.start_look,
        )
    };
    let (ntangent, nlens, neye, nlook) = if nend {
        (next.end_tangent, next.end_lens, next.end_eye, next.end_look)
    } else {
        (
            next.start_tangent,
            next.start_lens,
            next.start_eye,
            next.start_look,
        )
    };
    if tangent != ntangent || lens != nlens {
        return false;
    }
    (0..3).all(|j| {
        (w(eye[j]) - w(neye[j])).abs() <= TOLERANCE && (w(look[j]) - w(nlook[j])).abs() <= TOLERANCE
    })
}

fn delta3(key: &Key, look: bool, mirror: bool, ground: GroundFn) -> [f32; 3] {
    let a = endpoint(key, look, false, mirror, ground);
    let b = endpoint(key, look, true, mirror, ground);
    std::array::from_fn(|j| f(w(b[j]) - w(a[j])) as f32)
}

/// `0x450040`: the tangents at the start (`end` false) or the end of key
/// `i`.
pub fn tangents(track: &CamTrack, i: usize, end: bool, mirror: bool, ground: GroundFn) -> Tangent {
    let keys = &track.keys;
    let key = &keys[i];
    let j = i as i32 + if end { 1 } else { -1 };
    let next = (j >= 0).then(|| keys.get(j as usize)).flatten();
    let factor = if end {
        key.end_tangent
    } else {
        key.start_tangent
    };
    if key.kind == 0 {
        return Tangent {
            eye: [0.0; 3],
            look: [0.0; 3],
            lens: 0.0,
            blend: false,
        };
    }
    let delta_eye = delta3(key, false, mirror, ground);
    let delta_look = delta3(key, true, mirror, ground);
    let delta_lens = f(w(key.end_lens) - w(key.start_lens)) as f32;
    let blend = next.is_some_and(|n| n.kind != 0 && compatible(key, end, n, !end));
    if !blend {
        let scale = |d: [f32; 3]| -> [f32; 3] { d.map(|v| f(w(v) * w(factor)) as f32) };
        return Tangent {
            eye: scale(delta_eye),
            look: scale(delta_look),
            lens: f(w(delta_lens) * w(factor)) as f32,
            blend: false,
        };
    }
    let next = next.expect("a blend has a neighbour");
    let d = f(w(track.time_of(i as i32 + 1)) - w(track.time_of(i as i32)));
    let dn = w(track.time_of(j + 1)) - w(track.time_of(j));
    let mut r = d / (dn + d);
    let weight = 1.0 - r;
    if f(dn) > EPSILON64 {
        r = r / f(dn) * d;
    }
    let a = f(w(factor) * r);
    let b = f(w(factor) * weight);
    let next_eye = delta3(next, false, mirror, ground);
    let next_look = delta3(next, true, mirror, ground);
    let blend3 = |cur: [f32; 3], nxt: [f32; 3]| -> [f32; 3] {
        std::array::from_fn(|k| f(f(w(nxt[k]) * a) + w(cur[k]) * b) as f32)
    };
    let next_lens = f(w(next.end_lens) - w(next.start_lens));
    Tangent {
        eye: blend3(delta_eye, next_eye),
        look: blend3(delta_look, next_look),
        lens: f(a * next_lens + b * w(delta_lens)) as f32,
        blend: true,
    }
}

/// One key's channels at `u` (`o7_camera_curves.py`'s `channels`).
#[derive(Clone, Debug, PartialEq)]
pub struct Channels {
    pub eye: [f32; 3],
    pub look: [f32; 3],
    pub lens_word: u16,
    pub lens_coefficients: [f32; 4],
    pub eye_coefficients: [[f32; 4]; 3],
    pub look_coefficients: [[f32; 4]; 3],
    /// The scalars stay wide until their consumer's store.
    pub near: f64,
    pub noise_mag: f64,
    pub noise_freq: f64,
    pub focal: f64,
    pub aperture: f64,
    pub letterbox: f64,
    pub fx_intensity: f64,
    pub bloom: f64,
    pub gain0: f64,
    pub gain1: f64,
    pub tint: [f64; 3],
}

pub fn channels(track: &CamTrack, i: usize, u: f64, mirror: bool, ground: GroundFn) -> Channels {
    let key = &track.keys[i];
    let t0 = tangents(track, i, false, mirror, ground);
    let t1 = tangents(track, i, true, mirror, ground);
    let curve = |look: bool, t0: [f32; 3], t1: [f32; 3], cubic_flag: bool| {
        let a = endpoint(key, look, false, mirror, ground);
        let b = endpoint(key, look, true, mirror, ground);
        let value: [f32; 3] =
            std::array::from_fn(|k| motion(a[k], b[k], t0[k], t1[k], u, cubic_flag));
        let used: [[f32; 4]; 3] = std::array::from_fn(|k| coefficients(a[k], b[k], t0[k], t1[k]));
        (value, used)
    };
    let (eye, eye_coefficients) = curve(false, t0.eye, t1.eye, key.eye_interpolation != 0);
    let (look, look_coefficients) = curve(true, t0.look, t1.look, key.look_interpolation != 0);
    let la = lens_angle(key.start_lens);
    let lb = lens_angle(key.end_lens);
    let lens_c = coefficients(
        f32::from(la),
        f32::from(lb),
        lens_tangent(key.start_lens, t0.lens),
        lens_tangent(key.end_lens, t1.lens),
    );
    let lens = if key.eye_interpolation != 0 {
        cubic_wide(&lens_c, u)
    } else {
        f64::from(lb) * u + (1.0 - u) * f64::from(la)
    };
    let scalar = |a: f32, b: f32| cubic_wide(&coefficients(a, b, 0.0, 0.0), u);
    let byte = |a: u8, b: u8| scalar(f32::from(a), f32::from(b));
    Channels {
        eye,
        look,
        lens_word: (lens.trunc() as i64 & 0xFFFF) as u16,
        lens_coefficients: lens_c,
        eye_coefficients,
        look_coefficients,
        near: scalar(key.start_near, key.end_near),
        noise_mag: scalar(key.start_noise_mag, key.end_noise_mag),
        noise_freq: scalar(key.start_noise_freq, key.end_noise_freq),
        focal: scalar(key.start_focal, key.end_focal),
        aperture: byte(key.start_aperture, key.end_aperture),
        letterbox: byte(key.start_letterbox, key.end_letterbox),
        fx_intensity: byte(key.start_fx, key.end_fx),
        bloom: byte(key.start_bloom, key.end_bloom),
        gain0: byte(key.start_gain[0], key.end_gain[0]),
        gain1: byte(key.start_gain[1], key.end_gain[1]),
        tint: std::array::from_fn(|k| byte(key.start_tint[k], key.end_tint[k])),
    }
}

// ---------------------------------------------------------------------------
// The finish
// ---------------------------------------------------------------------------

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|j| f(w(a[j]) - w(b[j])) as f32)
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let [a0, a1, a2] = a.map(w);
    let [b0, b1, b2] = b.map(w);
    [
        f(a1 * b2 - a2 * b1) as f32,
        f(a2 * b0 - a0 * b2) as f32,
        f(a0 * b1 - a1 * b0) as f32,
    ]
}

/// `0x43CF10`: the vector over its length, `[1, 0, 0]` for zero.
fn norm3(v: [f32; 3]) -> [f32; 3] {
    let d = dot3(v.map(w), v.map(w)).sqrt();
    if d == 0.0 {
        [1.0, 0.0, 0.0]
    } else {
        v.map(|x| f(w(x) / d) as f32)
    }
}

/// `0x5BA9A0`: the view matrix from an eye and a look-at point, `up` the
/// world's.
pub fn look_at(eye: [f32; 3], look: [f32; 3], up: [f32; 3]) -> Matrix {
    let forward = norm3(sub3(look, eye));
    let negative = up.map(|x| -x);
    let right0 = cross3(negative, forward);
    let vertical = norm3(cross3(forward, right0));
    let right = norm3(right0);
    let eye_back = eye.map(|x| -w(x));
    let translate = |axis: [f32; 3]| f(dot3(eye_back, axis.map(w))) as f32;
    [
        right[0],
        vertical[0],
        forward[0],
        0.0,
        right[1],
        vertical[1],
        forward[1],
        0.0,
        right[2],
        vertical[2],
        forward[2],
        0.0,
        translate(right),
        translate(vertical),
        translate(forward),
        1.0,
    ]
}

/// The car's matrix for the camera: its orientation with the position in
/// the translation row (`anchor + 0x90`, `+ 0x60`).
pub fn car_matrix(orientation: &Matrix, position: [f32; 3]) -> Matrix {
    let mut m = *orientation;
    m[12..15].copy_from_slice(&position);
    m[3] = 0.0;
    m[7] = 0.0;
    m[11] = 0.0;
    m[15] = 1.0;
    m
}

/// A point in the key's space put in the world's (`0x453F50`).
pub fn space(v: [f32; 3], kind: u8, car: &Matrix, scene: &Matrix) -> [f32; 3] {
    match kind {
        0 => point(car, v),
        2 => std::array::from_fn(|j| f(w(v[j]) + w(car[12 + j])) as f32),
        3 => point(scene, v),
        _ => v,
    }
}

/// `0x4411B0`: one octave's lattice value.
fn lattice(n: i64) -> f64 {
    let n = n as i32 as u32;
    let h = n ^ (n << 13);
    let q = h
        .wrapping_mul(h)
        .wrapping_mul(0x3D73)
        .wrapping_add(0x000C_0AE5)
        .wrapping_mul(h)
        .wrapping_sub(0x2DF7_22F3)
        & 0x7FFF_FFFF;
    1.0 - f64::from(q) * 9.313_225_746_154_785e-10
}

/// The smooth noise at `x`.
pub fn noise(x: f32) -> f64 {
    let x = w(x);
    let mut n = x.trunc() as i64;
    if (n as f64) > x {
        n -= 1;
    }
    let u = x - n as f64;
    (1.0 - u) * lattice(n) + u * lattice(n + 1)
}

/// `0x441270`: six octaves, frequency doubling and amplitude halving.
pub fn fractal(x: f32) -> f32 {
    let x = f(w(x));
    let (mut frequency, mut amplitude, mut total) = (1.0f64, 1.0f64, 0.0f64);
    for _ in 0..6 {
        total = f(total + noise(f(frequency * x) as f32) * amplitude);
        frequency = f(frequency * 2.0);
        amplitude = f(amplitude * 0.5);
    }
    total as f32
}

/// The default field of view's word (`0x7EC1F0`).
pub const DEFAULT_FOV_WORD: u16 = 10_922;

/// `0x4412E0`: the noise rotation in words for `degrees` at `fov`.
pub fn noise_angle(degrees: f32, fov: u16) -> u16 {
    let angle = (w(degrees) * 65_536.0).trunc() as i64 / 360;
    let half = f(sine16(i64::from(fov >> 1)));
    let v = f(sine16(angle) * half);
    let ratio = f(v / sine16(i64::from(DEFAULT_FOV_WORD >> 1)));
    asin_word(ratio as f32)
}

fn axis(axis_id: usize, angle: u16) -> Matrix {
    let c = f(sine16(i64::from(angle) + 0x4000)) as f32;
    let s = f(sine16(i64::from(angle))) as f32;
    match axis_id {
        0 => [
            1.0, 0.0, 0.0, 0.0, 0.0, c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        _ => [
            c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    }
}

/// `0x441340`'s result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    pub amplitude: f32,
    pub frequencies: [f32; 2],
    pub time: f32,
    pub rotations: [f32; 2],
    pub angles: [u16; 2],
    pub view: Matrix,
}

/// The noise applied to `view`: `clock` the game's ticks (4000 a second),
/// `fov` the lens word, `mode` the manager's (the noise is suppressed above
/// 0 unless `allow` or 5, `0x441920`).
pub fn noise_matrix(
    view: &Matrix,
    mag: f64,
    freq: f64,
    clock: i32,
    fov: u16,
    mode: i32,
    allow: bool,
) -> Noise {
    let mut amplitude = f(mag * 100.0) as f32;
    if mode > 0 && !allow && mode != 5 {
        amplitude = 0.0;
    }
    let scale = [
        f64::from(f32::from_bits(0x3F1E_353F)),
        f64::from(f32::from_bits(0x3EC3_9581)),
    ];
    let frequencies: [f32; 2] = scale.map(|s| f(freq * 1000.0 * s) as f32);
    let time = f(f64::from(clock) * f64::from(f32::from_bits(0x3983_126F))) as f32;
    let rotations: [f32; 2] = std::array::from_fn(|k| {
        f(w(fractal(f(w(frequencies[k]) * w(time)) as f32)) * w(amplitude)) as f32
    });
    let angles = rotations.map(|r| noise_angle(r, fov));
    let shake = product(&axis(0, angles[0]), &axis(1, angles[1]));
    Noise {
        amplitude,
        frequencies,
        time,
        rotations,
        angles,
        view: product(view, &shake),
    }
}

/// `0x443DF0`'s thirty-seven apertures, the f-stops: 2 to the `i` over 6.
pub const APERTURES: [u32; 37] = [
    0x3F80_0000,
    0x3F8F_ACD6,
    0x3FA1_4518,
    0x3FB5_04F3,
    0x3FCB_2FF5,
    0x3FE4_11F0,
    0x4000_0000,
    0x400F_ACD6,
    0x4021_4518,
    0x4035_04F3,
    0x404B_2FF5,
    0x4064_11F0,
    0x4080_0000,
    0x408F_ACD6,
    0x40A1_4518,
    0x40B5_04F3,
    0x40CB_2FF5,
    0x40E4_11F0,
    0x4100_0000,
    0x410F_ACD6,
    0x4121_4518,
    0x4135_04F3,
    0x414B_2FF5,
    0x4164_11F0,
    0x4180_0000,
    0x418F_ACD6,
    0x41A1_4518,
    0x41B5_04F3,
    0x41CB_2FF5,
    0x41E4_11F0,
    0x4200_0000,
    0x420F_ACD6,
    0x4221_4518,
    0x4235_04F3,
    0x424B_2FF5,
    0x4264_11F0,
    0x4280_0000,
];

/// The aperture row for a value (`trunc(v + 0.5)` clamped to 0 to 36).
pub fn aperture_value(value: f32) -> f32 {
    let index = ((w(value) + 0.5).trunc() as i64).clamp(0, 36) as usize;
    f32::from_bits(APERTURES[index])
}

/// The depth of field's centre and width (`0x453F50`), `None` for an
/// aperture of 37 or more, which turns it off.
pub fn depth_of_field(aperture: f64, focal: f64, lens: u16) -> Option<(f32, f32)> {
    if aperture >= 37.0 {
        return None;
    }
    let focus = f(focal.max(HUNDREDTH) * 1000.0);
    let half = i64::from(lens >> 1);
    let physical = (PHYSICAL / (f(sine16(half)) / sine16(half + 0x4000))) * SENSOR;
    let p = f(physical);
    let square = f(physical * p);
    let h = square / (w(aperture_value(f(aperture) as f32)) * 0.029_999_999_329_447_746) + p;
    let numerator = f((h - p) * focus);
    let low = f(numerator / (focus + h - 2.0 * p) * 0.001_000_000_047_497_451_3);
    let high = if h - focus > TOLERANCE {
        f(numerator / (h - focus) * 0.001_000_000_047_497_451_3)
    } else {
        100_000.0
    };
    Some((f((high + low) * 0.5) as f32, f(high - low) as f32))
}

/// `0x4462A0`-then-`0x453F50`: the letterbox, a fraction of the screen's
/// height (`key letterbox * 0.125 * 0.01`).
pub fn letterbox(value: f64) -> f32 {
    f(value * LETTERBOX * HUNDREDTH) as f32
}

/// The camera as a frame uses it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub matrix: Matrix,
    pub eye: [f32; 3],
    /// The eye plus the forward over the distance to the look-at point.
    pub look: [f32; 3],
    pub forward: [f32; 3],
    /// The view's own up axis (the second column).
    pub up: [f32; 3],
    pub distance: f32,
    /// The lens as a 16-bit angle word; the field of view is `word * 360 /
    /// 65536` degrees.
    pub fov_word: u16,
    pub near: f32,
    pub letterbox: f32,
    pub dof: Option<(f32, f32)>,
}

impl View {
    pub fn fov_degrees(&self) -> f32 {
        f32::from(self.fov_word) * 360.0 / 65_536.0
    }
}

/// `0x447280`'s readback: the eye from the view's inverse (the rotation's
/// transpose through the translation row), the forward axis, and the
/// look-at point `distance` along it.
pub fn recover(view: &Matrix, distance: f32) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let t = [w(view[12]), w(view[13]), w(view[14])];
    let eye: [f32; 3] = std::array::from_fn(|j| {
        -(f((t[0] * w(view[4 * j]) + t[1] * w(view[4 * j + 1])) + t[2] * w(view[4 * j + 2])) as f32)
    });
    let forward = norm3([view[2], view[6], view[10]]);
    let look: [f32; 3] =
        std::array::from_fn(|j| f(f(w(forward[j]) * w(distance)) + w(eye[j])) as f32);
    (eye, forward, look)
}

/// What the camera is given each frame.
pub struct Inputs<'a> {
    /// The car's matrix (orientation and position): the camera's anchor.
    pub car: Matrix,
    /// The scene's `E0`.
    pub scene: Matrix,
    /// The game's clock in ticks (`0x86518C`, 4000 a second).
    pub clock: i32,
    /// Whether the world is mirrored (`0x828649`).
    pub mirror: bool,
    /// The ground's height at a world point, the surface under it, or
    /// `None` for no contact (`0x5E7E70`).
    pub ground: &'a dyn Fn([f32; 3]) -> Option<f32>,
}

/// The FX call a key asks for (`0x5D75E0`), when its intensity is above 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxCall {
    /// 3 with a positive first gain, 0 without.
    pub mode: u8,
    pub tint: [f64; 3],
    pub intensity: f32,
    /// The second gain's word (beside a 0.5), with a positive first gain.
    pub gain: Option<f32>,
}

/// `0x453F50`'s effects: the near plane, the letterbox, the lens word, the
/// depth of field and the FX call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effects {
    pub near: f32,
    pub letterbox: f32,
    pub lens_word: u16,
    pub dof: Option<(f32, f32)>,
    pub fx: Option<FxCall>,
}

pub fn fx_outputs(ch: &Channels) -> Effects {
    let fx = (ch.fx_intensity > 0.0).then(|| FxCall {
        mode: if ch.gain0 > 0.0 { 3 } else { 0 },
        tint: ch.tint,
        intensity: f(ch.fx_intensity * HUNDREDTH) as f32,
        gain: (ch.gain0 > 0.0).then(|| f(ch.gain1 * HUNDREDTH) as f32),
    });
    Effects {
        near: f(ch.near) as f32,
        letterbox: letterbox(ch.letterbox),
        lens_word: ch.lens_word,
        dof: depth_of_field(ch.aperture, ch.focal, ch.lens_word),
        fx,
    }
}

/// The eye and look in their spaces, the view, the noise and the effects of
/// key channels.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub eye: [f32; 3],
    pub look: [f32; 3],
    pub view: Matrix,
    pub noise: Noise,
    pub effects: Effects,
    /// The eye-to-look distance after the spaces (`+0xB0`).
    pub distance: f32,
}

/// The finish of a key's channels (`0x453F50`).
pub fn finish(
    ch: &Channels,
    key: &Key,
    car: &Matrix,
    scene: &Matrix,
    clock: i32,
    mode: i32,
) -> Finished {
    finish_at(
        ch,
        space(ch.eye, key.eye_space, car, scene),
        space(ch.look, key.look_space, car, scene),
        clock,
        mode,
    )
}

/// The finish from the eye and look in the world's space (the driving
/// cameras' lag is taken off them first, `replay_shots`).
pub fn finish_at(ch: &Channels, eye: [f32; 3], look: [f32; 3], clock: i32, mode: i32) -> Finished {
    let between = sub3(look, eye).map(w);
    let distance = f(dot3(between, between).sqrt()) as f32;
    let view = look_at(eye, look, [0.0, 0.0, 1.0]);
    let noise = noise_matrix(
        &view,
        ch.noise_mag,
        ch.noise_freq,
        clock,
        ch.lens_word,
        mode,
        true,
    );
    Finished {
        eye,
        look,
        view,
        noise,
        effects: fx_outputs(ch),
        distance,
    }
}

/// How far `t` is through key `i`, from its start to the next's (`+0x6C`,
/// `+0x70`).
pub fn share(track: &CamTrack, i: usize, t: f32) -> f64 {
    let start = w(track.time_of(i as i32));
    let end = w(track.time_of(i as i32 + 1));
    if end > start {
        f((w(t) - start) / (end - start))
    } else {
        0.0
    }
}

impl Finished {
    /// The camera as the frame uses it (`0x447280`).
    pub fn view(&self) -> View {
        let (eye, forward, look) = recover(&self.noise.view, self.distance);
        View {
            matrix: self.noise.view,
            eye,
            look,
            forward,
            up: [self.noise.view[1], self.noise.view[5], self.noise.view[9]],
            distance: self.distance,
            fov_word: self.effects.lens_word,
            near: self.effects.near,
            letterbox: self.effects.letterbox,
            dof: self.effects.dof,
        }
    }
}

/// The camera at normalised time `t` of `track`; `None` outside 0 to 1.
pub fn evaluate(track: &CamTrack, t: f32, inputs: &Inputs) -> Option<View> {
    if !(0.0..=1.0).contains(&t) || track.keys.is_empty() {
        return None;
    }
    let i = track.index_at(t).max(0) as usize;
    let key = &track.keys[i];
    let u = share(track, i, t);
    // The scene-space ends follow the ground (`0x4427C0`): the world point
    // under each end, through the scene's matrix, less its origin's height.
    let origin = inputs.scene[14];
    let ground = |key: &Key, look: bool, end: bool| -> f32 {
        let space = if look { key.look_space } else { key.eye_space };
        if space != 3 {
            return 0.0;
        }
        let local = endpoint(key, look, end, inputs.mirror, &|_, _, _| 0.0);
        let world = point(&inputs.scene, local);
        (inputs.ground)(world).map_or(0.0, |height| f(w(height) - w(origin)) as f32)
    };
    let ch = channels(track, i, u, inputs.mirror, &ground);
    let done = finish(&ch, key, &inputs.car, &inputs.scene, inputs.clock, 0);
    Some(done.view())
}

// ---------------------------------------------------------------------------
// The lag
// ---------------------------------------------------------------------------

/// `0x446F10`: the ring of four anchor vectors and its averages.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub count: usize,
    pub index: usize,
    pub slots: [[f32; 3]; 4],
    pub sums: [f32; 3],
    pub average: [f32; 3],
}

impl Default for Ring {
    fn default() -> Ring {
        Ring {
            count: 0,
            index: 0,
            slots: [[0.0; 3]; 4],
            sums: [0.0; 3],
            average: [0.0; 3],
        }
    }
}

impl Ring {
    pub fn push(&mut self, v: [f32; 3]) {
        self.count = (self.count + 1).min(4);
        let i = self.index;
        for j in 0..3 {
            self.sums[j] = f(f(w(self.sums[j]) - w(self.slots[i][j])) + w(v[j])) as f32;
        }
        self.slots[i] = v;
        for j in 0..3 {
            self.average[j] = f(w(self.sums[j]) / self.count as f64) as f32;
        }
        self.index = (i + 1) % 4;
    }
}

/// One scalar filter (`0x5749E0`, a continually retargeted cubic).
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub position: f32,
    pub velocity: f32,
    pub target: f32,
    pub target_velocity: f32,
    pub phase: f32,
    pub duration: f32,
    pub limit: f32,
    pub state: u8,
    pub continuous: bool,
    pub coefficients: [f32; 4],
}

impl Filter {
    pub fn new(continuous: bool) -> Filter {
        Filter {
            position: 0.0,
            velocity: 0.0,
            target: 0.0,
            target_velocity: 0.0,
            phase: 0.0,
            duration: 1.0,
            limit: 1.0,
            state: 0,
            continuous,
            coefficients: [0.0; 4],
        }
    }

    pub fn tick(&mut self, target: f32, dt: f32) {
        self.target = target;
        if self.target != self.position {
            self.state = 2;
        }
        if self.state == 2 {
            self.phase = 0.0;
            if !self.continuous {
                self.state = 1;
            }
            self.coefficients = coefficients(
                self.position,
                self.target,
                self.velocity,
                self.target_velocity,
            );
        }
        if self.state == 1 || self.state == 2 {
            self.phase = if w(self.duration) > TOLERANCE {
                f(w(dt) / w(self.duration) + w(self.phase)) as f32
            } else {
                1.0
            };
            let t = w(self.phase);
            let [a, b, c, d] = self.coefficients.map(w);
            if t < w(self.limit) {
                self.position = f(((t * a + b) * t + c) * t + d) as f32;
                self.velocity = f((2.0 * b + t * a * 3.0) * t + c) as f32;
            } else {
                self.state = 0;
                if self.limit >= 1.0 {
                    self.position = self.target;
                    self.velocity = self.target_velocity;
                }
            }
        }
    }
}

/// The lag's offset from the three filters' positions: scaled and clamped
/// (`0x7EC770` to `0x7EC798`).
pub fn lag_offset(filtered: [f32; 3]) -> [f32; 3] {
    const LOW: [f32; 3] = [-1.0, -1.0, f32::from_bits(0xBE4C_CCCD)];
    const HIGH: [f32; 3] = [1.0, 1.0, 1.0];
    const SCALE: [f32; 3] = [
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3D4C_CCCD),
        f32::from_bits(0x3CA3_D70A),
    ];
    std::array::from_fn(|j| f(f(w(filtered[j]) * w(SCALE[j])).clamp(w(LOW[j]), w(HIGH[j]))) as f32)
}

/// What a change of key does to the camera's state (`0x453F50`'s head).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    pub rebuild: bool,
    pub reset_fx: bool,
    pub capture_orientation: bool,
    pub smooth_transfer: bool,
}

/// A change from `old` to `new` (`None` is no key) or a forced refresh;
/// `changed` is whether the key is another than the last frame's.
pub fn cut_state(old: Option<&Key>, new: Option<&Key>, forced: bool, changed: bool) -> Cut {
    if !forced && !changed {
        return Cut {
            rebuild: false,
            reset_fx: false,
            capture_orientation: false,
            smooth_transfer: false,
        };
    }
    let reset = match (old, new) {
        (Some(o), Some(n)) => !compatible(o, true, n, false),
        (None, Some(n)) => n.smooth_entry == 0,
        (Some(o), None) => o.smooth_entry == 0,
        (None, None) => false,
    };
    Cut {
        rebuild: new.is_some(),
        reset_fx: reset,
        capture_orientation: new.is_some() && reset,
        smooth_transfer: new.is_some_and(|n| changed && n.smooth_entry != 0),
    }
}
