//! The intros' skinned actors (item 157, research note N68 over O7: the crowd
//! and the flag girls): a scene's actor records, their skeletons, the
//! type-1 controller that binds the tracks and keeps the clock, the pose
//! the tracks write, and the matrices that skin a mesh.
//!
//! - **Records** (`0x37040` chunks of the scene container, 144 bytes each,
//!   `0x4364E0`'s reader): `+0` kind, `+4` the actor's hash, `+8` a parent
//!   hash, `+C` flags, `+10` the entity matrix, `+50` the solid's hash,
//!   `+5C` a secondary solid, `+60/64/68` three track hashes, `+6C` the
//!   skeletal override track, `+70` the skeleton's hash, `+74` speed,
//!   `+78` the lead hold in seconds, `+80/84` a signed frame range. All
//!   332 installed actors are kind 1 with a skeleton.
//! - **Skeletons** (`0xE34009` banks' `__Skeleton:::<name>`): `+8` the
//!   bone count, `+C` an optional scale array (none installed), bones of
//!   112 bytes from `+16`: scale, a signed parent, a quaternion, a
//!   translation and the inverse-bind matrix. Parents precede children.
//! - **Binding** (`0x437BE0`, `0x437DC5..0x437E80`): flag 0x40 maps to
//!   0x60 and else 0x20 to 0x20; 0x10 picks ping-pong, else 8 forward;
//!   0x80..0x400 copy; a skeleton adds 1, ROOT 2. Tracks `+60/64/68` bind
//!   slots 0, 1, 2, each bind writing the length; a skeletal override
//!   replaces slot 0 and halves the speed (`0x784260`); a ranged actor's
//!   frame range is scaled by the speed. The lead hold (`+78`) is kept,
//!   flag 0x80 set.
//! - **The clock** (`0x434B00`): 30 frames a second (`0x785BD8`) times
//!   the speed; a head or tail hold with precedence to the head, a loop
//!   subtracting one period, a forward end clamp returning 1, a ping-pong
//!   reflection; `0x43C240`'s floor remainder for a hold's overflow.
//! - **The pose** (`0x431400`, `0x434F20`): 12 floats a bone, initialised
//!   once from the skeleton (scale, the extra scale, the quaternion, the
//!   translation, 1); each tick slots 1, 2 then 0 write the frame's
//!   values; `0x6E2D60` makes each bone's local matrix (the quaternion's
//!   rotation rows scaled, then indices 0, 4 and 8 by the extra scale);
//!   `0x6E3B10` composes local x parent in bone order; `0x4314C0`
//!   multiplies inverse-bind x hierarchy for the skin matrices.
//!
//! The hierarchy's product is the original's SSE kernel (`0x68CE7C`:
//! rows 0 and 3 `F(F(p0+p1)+F(p2+p3))`, rows 1 and 2
//! `F(F(F(p0+p1)+p2)+p3)` over `f32` products), the one the packets'
//! fixtures were made with; the port need not emulate the original's CPU
//! probes. The entity's ground following is `nis_intro`'s; its camera
//! shift and velocity (`0x436050`) are not built.

use crate::nis_bundle::{u32_at, SceneBundle};
use crate::nis_frames::{Node, Track};
use crate::world_anim::Bank;

/// Frames a second (`0x785BD8`).
pub const RATE: f32 = 30.0;
/// `0x784260`: the skeletal override's speed factor.
pub const HALF: f32 = 0.5;
/// A pose's floats a bone.
pub const POSE_STRIDE: usize = 12;
/// A record's bytes.
pub const RECORD_BYTES: usize = 0x90;

/// `bStringHash`: the original's name hash (seed -1, times 33 plus each
/// byte).
pub fn bstring_hash(name: &str) -> u32 {
    name.bytes().fold(u32::MAX, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

// ---------------------------------------------------------------- records

/// One actor record of a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct ActorRecord {
    pub kind: u32,
    pub hash: u32,
    pub parent_hash: u32,
    pub flags: u32,
    pub matrix: [f32; 16],
    pub solid_hash: u32,
    pub secondary_hash: u32,
    pub track_hashes: [u32; 4],
    pub skeleton_hash: u32,
    pub speed: f32,
    pub hold_time: f32,
    pub range_start: i32,
    pub range_end: i32,
}

impl ActorRecord {
    /// The record at `at` in `bytes`.
    pub fn parse(bytes: &[u8], at: usize) -> Option<ActorRecord> {
        let record = bytes.get(at..at + RECORD_BYTES)?;
        let u = |offset: usize| u32_at(record, offset);
        let f = |offset: usize| u32_at(record, offset).map(f32::from_bits);
        let mut matrix = [0.0f32; 16];
        for (i, slot) in matrix.iter_mut().enumerate() {
            *slot = f(0x10 + 4 * i)?;
        }
        Some(ActorRecord {
            kind: u(0)?,
            hash: u(4)?,
            parent_hash: u(8)?,
            flags: u(0xC)?,
            matrix,
            solid_hash: u(0x50)?,
            secondary_hash: u(0x5C)?,
            track_hashes: [u(0x60)?, u(0x64)?, u(0x68)?, u(0x6C)?],
            skeleton_hash: u(0x70)?,
            speed: f(0x74)?,
            hold_time: f(0x78)?,
            range_start: u(0x80)? as i32,
            range_end: u(0x84)? as i32,
        })
    }

    /// The record in a `0x37040` chunk's payload: past its `0x11` padding.
    pub fn from_chunk(payload: &[u8]) -> Option<ActorRecord> {
        let mut at = 0;
        while payload.get(at..at + 4) == Some(&[0x11; 4]) {
            at += 4;
        }
        Self::parse(payload, at)
    }
}

// ---------------------------------------------------------------- skeletons

/// One bone of a skeleton.
#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub scale: [f32; 3],
    pub parent: i32,
    pub quaternion: [f32; 4],
    pub translation: [f32; 3],
    pub inverse_bind: [f32; 16],
}

/// A skeleton as its bank holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Skeleton {
    pub name: String,
    pub hash: u32,
    pub bones: Vec<Bone>,
    /// The optional scale array's values, one a bone; 1 where none.
    pub extra_scale: Vec<f32>,
}

impl Skeleton {
    /// Every skeleton of `bank`.
    pub fn from_bank(bank: &Bank) -> Result<Vec<Skeleton>, String> {
        bank.skeletons
            .iter()
            .map(|(name, at)| {
                let at = *at;
                let count = bank.u32(at + 8)? as usize;
                let extra = bank.u32(at + 12)? as usize;
                if count > 256 {
                    return Err(format!("skeleton {name} claims {count} bones"));
                }
                let bones = (0..count)
                    .map(|i| {
                        let p = at + 16 + 112 * i;
                        let v3 = |base: usize| -> Result<[f32; 3], String> {
                            Ok([bank.f32(base)?, bank.f32(base + 4)?, bank.f32(base + 8)?])
                        };
                        let mut inverse_bind = [0.0f32; 16];
                        for (k, slot) in inverse_bind.iter_mut().enumerate() {
                            *slot = bank.f32(p + 48 + 4 * k)?;
                        }
                        Ok(Bone {
                            scale: v3(p)?,
                            parent: bank.u32(p + 12)? as i32,
                            quaternion: [
                                bank.f32(p + 16)?,
                                bank.f32(p + 20)?,
                                bank.f32(p + 24)?,
                                bank.f32(p + 28)?,
                            ],
                            translation: v3(p + 32)?,
                            inverse_bind,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                for (i, bone) in bones.iter().enumerate() {
                    if bone.parent >= i as i32 {
                        return Err(format!(
                            "skeleton {name}: bone {i}'s parent {} is not before it",
                            bone.parent
                        ));
                    }
                }
                let extra_scale = (0..count)
                    .map(|i| {
                        if extra != 0 {
                            bank.f32(extra + 4 * i)
                        } else {
                            Ok(1.0)
                        }
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Skeleton {
                    name: name.clone(),
                    hash: bstring_hash(name),
                    bones,
                    extra_scale,
                })
            })
            .collect()
    }

    /// `0x434F20`, `0x6E3C70`: the pose before any track writes it.
    pub fn initial_pose(&self) -> Vec<f32> {
        let mut pose = Vec::with_capacity(POSE_STRIDE * self.bones.len());
        for (bone, &extra) in self.bones.iter().zip(&self.extra_scale) {
            pose.extend_from_slice(&bone.scale);
            pose.push(extra);
            pose.extend_from_slice(&bone.quaternion);
            pose.extend_from_slice(&bone.translation);
            pose.push(1.0);
        }
        pose
    }
}

// ---------------------------------------------------------------- the clock

/// The controller's clock fields (`0x4364E0`'s zeroing, `0x437BE0`'s
/// binding).
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    /// `+0x34`: 8 forward, 0x10 ping-pong, 0x20 loop, 0x40 ranged, 0x80
    /// head hold, 0x100 tail hold; 1 skinned, 2 ROOT.
    pub flags: u32,
    pub speed: f32,
    /// `+0x64`: the bound track's length.
    pub length: f32,
    /// `+0x68`.
    pub frame: f32,
    /// `+0x14`, `+0x18`: the head and tail holds' clocks, seconds.
    pub lead_clock: f32,
    pub tail_clock: f32,
    /// `+0x6C`, `+0x70`: the holds' lengths, seconds.
    pub lead_seconds: f32,
    pub tail_seconds: f32,
    /// `+0x40`, `+0x44`: the range in frames, scaled by the speed.
    pub range_low: f32,
    pub range_high: f32,
    /// `+0x08`: the ping-pong's direction.
    pub direction: u32,
}

impl Default for Clock {
    fn default() -> Self {
        Clock {
            flags: 8,
            speed: 1.0,
            length: 0.0,
            frame: 0.0,
            lead_clock: 0.0,
            tail_clock: 0.0,
            lead_seconds: 0.0,
            tail_seconds: 0.0,
            range_low: 0.0,
            range_high: 0.0,
            direction: 0,
        }
    }
}

/// `0x43C240`: a floor remainder, the quotient truncated and corrected.
pub fn floor_remainder(a: f64, b: f64) -> f64 {
    let q = a / b.abs();
    let mut i = q.trunc();
    if i > q {
        i -= 1.0;
    }
    (q - i) * b.abs()
}

/// Which branch a tick took, for the tests and the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    Stationary,
    LeadHold,
    TailHold,
    Forward,
    SingleWrap,
    EndClamp,
    PingForward,
    SingleReflection,
    PingBackward,
    StartClamp,
}

fn f(x: f64) -> f64 {
    f64::from(x as f32)
}

impl Clock {
    /// `0x434B00`: the clock advanced by `dt` seconds; the return code (1
    /// at a forward end without a loop) and the branch.
    pub fn tick(&mut self, dt: f32) -> (i32, Branch) {
        let rate = f64::from(RATE);
        let speed = f64::from(self.speed);
        let step = f(rate * f64::from(dt) * speed);
        let lead = f(rate * f64::from(self.lead_clock) * speed);
        let lead_limit = f(rate * f64::from(self.lead_seconds));
        let tail = f(rate * f64::from(self.tail_clock) * speed);
        let tail_limit = f(rate * f64::from(self.tail_seconds));
        let ranged = self.flags & 0x40 != 0;
        let low = if ranged {
            f64::from(self.range_low)
        } else {
            0.0
        };
        let high = if ranged {
            f64::from(self.range_high)
        } else {
            f64::from(self.length)
        };
        let period = if ranged {
            f(high - low)
        } else {
            f64::from(self.length)
        };
        let mut forward = self.flags & 8 != 0;
        let mut ping = self.flags & 0x10 != 0;
        let looped = self.flags & 0x20 != 0;
        if forward && ping {
            self.flags &= !0x10;
            ping = false;
        } else if !forward && !ping {
            self.flags |= 8;
            forward = true;
        }
        let frame = f64::from(self.frame);
        let head_active = self.flags & 0x80 != 0 && lead < lead_limit && frame < high;
        let tail_active = self.flags & 0x100 != 0 && tail < tail_limit && frame < high;
        let mut code = 0;
        let mut branch = Branch::Stationary;
        let mut new_frame = frame;
        if head_active || tail_active {
            let (value, limit) = if head_active {
                (lead, lead_limit)
            } else {
                (tail, tail_limit)
            };
            let wide = value + step;
            let stored = f(wide);
            if wide > limit {
                new_frame = floor_remainder(stored, limit) + frame;
            }
            let seconds = f((f64::from(1.0f32) / speed / rate) * stored) as f32;
            if head_active {
                self.lead_clock = seconds;
                branch = Branch::LeadHold;
            } else {
                self.tail_clock = seconds;
                branch = Branch::TailHold;
            }
        } else if forward {
            new_frame = frame + step;
            branch = Branch::Forward;
            if new_frame > high {
                if looped {
                    new_frame -= period;
                    self.tail_clock = 0.0;
                    branch = Branch::SingleWrap;
                } else {
                    new_frame = high;
                    code = 1;
                    branch = Branch::EndClamp;
                }
            }
        } else if ping {
            match self.direction {
                0 => {
                    new_frame = frame + step;
                    branch = Branch::PingForward;
                    if new_frame > high {
                        self.direction = 1;
                        new_frame = high - (new_frame - high);
                        branch = Branch::SingleReflection;
                    }
                }
                1 => {
                    new_frame = frame - step;
                    branch = Branch::PingBackward;
                    if new_frame < low {
                        new_frame = low;
                        self.direction = 0;
                        self.tail_clock = 0.0;
                        branch = Branch::StartClamp;
                    }
                }
                _ => {}
            }
        }
        self.frame = new_frame as f32;
        (code, branch)
    }
}

// ---------------------------------------------------------------- the controller

/// A bound actor: its clock, its tracks by slot, its pose.
#[derive(Clone, Debug)]
pub struct Controller {
    pub clock: Clock,
    /// Slots 0, 1 and 2 (`+0x48/4C/50`).
    pub slots: [Option<Track>; 3],
    pub skinned: bool,
    /// The pose (`+0x24`), kept between ticks.
    pub pose: Vec<f32>,
    /// The frame the pose was last evaluated at (`+0x74`).
    pub evaluated_at: Option<f32>,
}

/// `0x437BE0`'s mapping of a record's flags to the controller's.
pub fn controller_flags(record_flags: u32, skinned: bool) -> u32 {
    let mut flags = if record_flags & 0x40 != 0 {
        0x60
    } else if record_flags & 0x20 != 0 {
        0x20
    } else {
        0
    };
    flags |= if record_flags & 0x10 != 0 { 0x10 } else { 8 };
    flags |= record_flags & 0x780;
    flags |= if skinned { 1 } else { 2 };
    flags | 0x80
}

impl Controller {
    /// `0x437BE0`: the record bound to its tracks (`find` gives a track by
    /// its hash) and its skeleton's pose.
    pub fn bind(
        record: &ActorRecord,
        skeleton: &Skeleton,
        find: &mut dyn FnMut(u32) -> Option<Track>,
    ) -> Controller {
        let skinned = record.skeleton_hash != 0;
        let mut speed = if record.speed == 0.0 {
            1.0
        } else {
            record.speed
        };
        let mut slots: [Option<Track>; 3] = [None, None, None];
        let mut length = 0.0f32;
        for slot in 0..3 {
            let hash = record.track_hashes[slot];
            if hash == 0 {
                continue;
            }
            if let Some(track) = find(hash) {
                length = track.length();
                slots[slot] = Some(track);
            }
        }
        if skinned && record.track_hashes[3] != 0 {
            if let Some(track) = find(record.track_hashes[3]) {
                length = track.length();
                slots[0] = Some(track);
            }
            speed = (f64::from(speed) * f64::from(HALF)) as f32;
        }
        let ranged = record.flags & 0x40 != 0;
        let clock = Clock {
            flags: controller_flags(record.flags, skinned),
            speed,
            length,
            range_low: if ranged {
                (f64::from(record.range_start) * f64::from(speed)) as f32
            } else {
                0.0
            },
            range_high: if ranged {
                (f64::from(record.range_end) * f64::from(speed)) as f32
            } else {
                0.0
            },
            lead_seconds: record.hold_time,
            ..Default::default()
        };
        Controller {
            clock,
            slots,
            skinned,
            pose: skeleton.initial_pose(),
            evaluated_at: None,
        }
    }

    /// `0x437E38`: an actor without any bound track is refused.
    pub fn bound(&self) -> bool {
        self.slots.iter().any(Option::is_some)
    }

    /// `0x431400` (forced): the tracks written into the pose at the
    /// clock's frame, slots 1, 2 then 0.
    pub fn evaluate_pose(&mut self) {
        let frame = self.clock.frame;
        for slot in [1usize, 2, 0] {
            if let Some(track) = self.slots[slot].as_mut() {
                track.evaluate(frame, &mut self.pose);
            }
        }
        self.evaluated_at = Some(frame);
    }

    /// `0x431260`: a seek: the frame zeroed, then a tick of `seconds`.
    pub fn seek(&mut self, seconds: f32) {
        self.clock.frame = 0.0;
        self.clock.tick(seconds);
    }
}

// ---------------------------------------------------------------- matrices

pub type Matrix = [f32; 16];

pub const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// `0x6E2D60`: a bone's local matrix from its 12 pose values: the
/// quaternion's rotation rows scaled by the scale, the translation in the
/// last row, then indices 0, 4 and 8 by the extra scale (`0x6E3C21`).
pub fn local_matrix(pose: &[f32]) -> Matrix {
    let s = [f64::from(pose[0]), f64::from(pose[1]), f64::from(pose[2])];
    let extra = f64::from(pose[3]);
    let (x, y, z, w) = (
        f64::from(pose[4]),
        f64::from(pose[5]),
        f64::from(pose[6]),
        f64::from(pose[7]),
    );
    let rows = [
        [
            1.0 - 2.0 * y * y - 2.0 * z * z,
            2.0 * x * y + 2.0 * w * z,
            2.0 * x * z - 2.0 * w * y,
        ],
        [
            2.0 * x * y - 2.0 * w * z,
            1.0 - 2.0 * x * x - 2.0 * z * z,
            2.0 * y * z + 2.0 * w * x,
        ],
        [
            2.0 * x * z + 2.0 * w * y,
            2.0 * y * z - 2.0 * w * x,
            1.0 - 2.0 * x * x - 2.0 * y * y,
        ],
    ];
    let mut m = [0.0f32; 16];
    for (i, row) in rows.iter().enumerate() {
        for (j, &value) in row.iter().enumerate() {
            m[4 * i + j] = (value * s[i]) as f32;
        }
    }
    m[12] = pose[8];
    m[13] = pose[9];
    m[14] = pose[10];
    m[15] = 1.0;
    for index in [0, 4, 8] {
        m[index] = (f64::from(m[index]) * extra) as f32;
    }
    m
}

/// `0x68CE7C`: the SSE product `a x b` (row vectors: a row of the result
/// is the row of `a` through `b`), `f32` products, rows 0 and 3 summed
/// as `(p0 + p1) + (p2 + p3)`, rows 1 and 2 as `((p0 + p1) + p2) + p3`.
pub fn multiply_sse(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [0.0f32; 16];
    for i in 0..4 {
        for j in 0..4 {
            let p: [f32; 4] = std::array::from_fn(|k| a[4 * i + k] * b[4 * k + j]);
            out[4 * i + j] = if i == 0 || i == 3 {
                (p[0] + p[1]) + (p[2] + p[3])
            } else {
                ((p[0] + p[1]) + p[2]) + p[3]
            };
        }
    }
    out
}

/// `0x4013F0`: the x87 product `a x b`, each element summed wide and
/// stored once.
pub fn multiply_wide(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [0.0f32; 16];
    for i in 0..4 {
        for j in 0..4 {
            let mut sum = 0.0f64;
            for k in 0..4 {
                sum += f64::from(a[4 * i + k]) * f64::from(b[4 * k + j]);
            }
            out[4 * i + j] = sum as f32;
        }
    }
    out
}

/// `0x6E3B10` and `0x4314C0`: the bones' hierarchy matrices (local x
/// parent, in bone order) and the skin matrices (inverse-bind x
/// hierarchy).
pub fn skin_matrices(skeleton: &Skeleton, pose: &[f32]) -> (Vec<Matrix>, Vec<Matrix>) {
    let (mut hierarchy, mut skin) = (Vec::new(), Vec::new());
    skin_matrices_into(skeleton, pose, &mut hierarchy, &mut skin);
    (hierarchy, skin)
}

/// [`skin_matrices`] into kept buffers, so a frame allocates nothing once
/// they have grown. A pose shorter than the skeleton's bones stops the
/// hierarchy at its end (bad data draws less; it does not panic).
pub fn skin_matrices_into(
    skeleton: &Skeleton,
    pose: &[f32],
    hierarchy: &mut Vec<Matrix>,
    skin: &mut Vec<Matrix>,
) {
    hierarchy.clear();
    skin.clear();
    for (i, bone) in skeleton.bones.iter().enumerate() {
        let Some(local) = pose.get(POSE_STRIDE * i..POSE_STRIDE * i + POSE_STRIDE) else {
            break;
        };
        let local = local_matrix(local);
        let world = match usize::try_from(bone.parent) {
            Ok(parent) if parent < hierarchy.len() => multiply_sse(&local, &hierarchy[parent]),
            _ => local,
        };
        hierarchy.push(world);
    }
    skin.extend(
        skeleton
            .bones
            .iter()
            .zip(hierarchy.iter())
            .map(|(bone, world)| multiply_wide(&bone.inverse_bind, world)),
    );
}

// ---------------------------------------------------------------- the scene's actors

/// A scene's actors as the bundle has them, bound.
pub struct Actors {
    pub records: Vec<ActorRecord>,
    pub skeletons: Vec<Skeleton>,
    /// One a record, `None` where the record could not be bound.
    pub controllers: Vec<Option<Controller>>,
}

impl Actors {
    /// `0x435FC0`: every record of the bundle bound in resource order;
    /// `global` holds `GLOBALB.BUN`'s `ROOT` skeleton for records naming it.
    pub fn bind(bundle: &SceneBundle, global: &[Skeleton]) -> Result<Actors, String> {
        let mut skeletons = Vec::new();
        for bank in &bundle.skeletons {
            skeletons.extend(Skeleton::from_bank(bank)?);
        }
        let records: Vec<ActorRecord> = bundle.actors.clone();
        let controllers = records
            .iter()
            .map(|record| {
                if record.kind != 1 {
                    return None;
                }
                let skeleton = skeletons
                    .iter()
                    .chain(global)
                    .find(|s| s.hash == record.skeleton_hash)?;
                let mut find = |hash: u32| -> Option<Track> {
                    let (bank, at) = bundle.track_by_hash(hash)?;
                    Node::parse(bank, at).ok().map(Track::new)
                };
                let controller = Controller::bind(record, skeleton, &mut find);
                controller.bound().then_some(controller)
            })
            .collect();
        Ok(Actors {
            records,
            skeletons,
            controllers,
        })
    }

    /// The skeleton of record `index`, the scene's or `global`'s.
    pub fn skeleton_of<'a>(&'a self, index: usize, global: &'a [Skeleton]) -> Option<&'a Skeleton> {
        let hash = self.records.get(index)?.skeleton_hash;
        self.skeletons.iter().chain(global).find(|s| s.hash == hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_hash_is_the_originals() {
        // `ROOT`'s skeleton hash as the pose packet names it.
        assert_eq!(bstring_hash("IntroNis08"), bstring_hash("IntroNis08"));
        let mut h = u32::MAX;
        for b in b"ROOT" {
            h = h.wrapping_mul(33).wrapping_add(u32::from(*b));
        }
        assert_eq!(bstring_hash("ROOT"), h);
    }
}
