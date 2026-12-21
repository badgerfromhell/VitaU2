//! The scene's cars (item 157, research note O7): the controller clock, a car
//! track's pose to the placement it gives the car, the scripted control the
//! original steers with, the eight role slots and the scene's anchor.
//!
//! - **The clock** (`0x434B00`, `o7_actor_clock.py`): 30 frames a second
//!   times the controller's speed (0.5 for a car's, `0x4364E0`), forward and
//!   not looping, so a track plays once and holds its last frame.
//! - **The pose** (`0x431400`): the track's `_q` then `_t` into the two-bone
//!   `ROOT` skeleton (both bones at the identity and the second the first's
//!   child), each bone's local matrix `0x6E2D60` and the second's product
//!   with the first.
//! - **The placement** (`0x4309D0`): that matrix by the scene's rotation and
//!   then its translation (`0x4013F0`), the car's X and Y from the product,
//!   its Z its own, its yaw `0x43E6D0`'s of the product's first two entries.
//! - **The control** (`0x5A40A0`): the target and the steering the original
//!   gives the car it drives along the track; its mover (`nis_mover`,
//!   NISMvr) pushes the car toward them. With Developer > Streaming > Intro
//!   cars driven off, the car is held on the placement itself.
//! - **The slots** (`0x4328B0`, `0x4307F0`): a car's role (1 to 8) picks the
//!   track it follows, `ZPM_Car<role>`.
//! - **The anchor** (`0x431990`): the start line's marker as the scene's
//!   origin, a rotation by the marker's angle and the translation to its
//!   place at the ground's height there.
//!
//! Matrices are the original's row-vector ones, 16 `f32` with the
//! translation in entries 12 to 14.

use crate::ai_driver::sine16;
use crate::ai_planner::{asin16, heading16};
use crate::nis_frames::Track;

pub type Matrix = [f32; 16];

pub const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// `x` as an `f32` stores it, held wide.
fn f(x: f64) -> f64 {
    f64::from(x as f32)
}

fn w(x: f32) -> f64 {
    f64::from(x)
}

/// `0x4013F0`'s product `a` then `b`: each entry the four products summed in
/// the order the instructions take them, wide, one store. The order of the
/// four `k`s for entry `4r + c` (`A[4r + k] * B[4k + c]`) is the packet's
/// (`product_4013f0`).
const PRODUCT_ORDER: [[usize; 4]; 16] = [
    [0, 3, 2, 1],
    [3, 1, 2, 0],
    [2, 0, 3, 1],
    [3, 2, 0, 1],
    [2, 3, 1, 0],
    [2, 0, 1, 3],
    [3, 2, 1, 0],
    [3, 2, 0, 1],
    [2, 3, 1, 0],
    [2, 0, 1, 3],
    [3, 2, 1, 0],
    [3, 2, 0, 1],
    [2, 3, 1, 0],
    [2, 0, 1, 3],
    [3, 2, 1, 0],
    [3, 2, 0, 1],
];

pub fn product(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| {
        let (row, column) = (i / 4, i % 4);
        let term = |k: usize| w(a[4 * row + k]) * w(b[4 * k + column]);
        let order = PRODUCT_ORDER[i];
        (((term(order[0]) + term(order[1])) + term(order[2])) + term(order[3])) as f32
    })
}

/// `0x6E2D60` with `0x6E3C21`'s scaling of entries 0, 4 and 8 by the pose's
/// fourth float: the local matrix of one bone's twelve pose floats (scale
/// XYZ, the scalar, the quaternion XYZW, the translation, 1). No
/// quaternion is normalised.
pub fn local_matrix(pose: &[f32]) -> Matrix {
    let [sx, sy, sz] = [w(pose[0]), w(pose[1]), w(pose[2])];
    let [x, y, z, q] = [w(pose[4]), w(pose[5]), w(pose[6]), w(pose[7])];
    let t = [pose[8], pose[9], pose[10]];
    // The entries' own stores, `F(2z)` and `F(2x)` where the instructions
    // spill them.
    let (z2, x2) = (f(z + z), f(x + x));
    let y2 = y + y;
    let one = 1.0;
    let m0 = f((one - (z2 * z + y2 * y)) * sx);
    let m1 = f((f(x * y2) + f(z2 * q)) * sx);
    let m2 = f((f(z2 * x) - f(q * y2)) * sx);
    let m4 = f((f(x * y2) - f(z2 * q)) * sy);
    let m5 = f((one - (z2 * z + f(x2 * x))) * sy);
    let m6 = f((z2 * y + f(x2 * q)) * sy);
    let m8 = f((f(z2 * x) + f(q * y2)) * sz);
    let m9 = f((z2 * y - f(x2 * q)) * sz);
    let m10 = f((one - (y2 * y + f(x2 * x))) * sz);
    let scalar = w(pose[3]);
    [
        f(m0 * scalar) as f32,
        m1 as f32,
        m2 as f32,
        0.0,
        f(m4 * scalar) as f32,
        m5 as f32,
        m6 as f32,
        0.0,
        f(m8 * scalar) as f32,
        m9 as f32,
        m10 as f32,
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// `ROOT`'s two bones at the identity (`GLOBALB.BUN`'s skeleton, scale 1,
/// quaternion `(0, 0, 0, 1)`, translation 0): one bone's twelve floats.
pub const ROOT_BONE: [f32; 12] = [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

/// The skeleton's pose before a track writes it.
pub fn root_pose() -> [f32; 24] {
    let mut pose = [0.0; 24];
    pose[..12].copy_from_slice(&ROOT_BONE);
    pose[12..].copy_from_slice(&ROOT_BONE);
    pose
}

/// The second bone's hierarchy matrix (`0x6E3B10`): its local times its
/// parent's, the parent being the first bone's local.
pub fn bone_matrix(pose: &[f32; 24]) -> Matrix {
    let parent = local_matrix(&pose[..12]);
    let local = local_matrix(&pose[12..]);
    std::array::from_fn(|i| {
        let (row, column) = (i / 4, i % 4);
        let p = |k: usize| w(local[4 * row + k]) * w(parent[4 * k + column]);
        ((p(0) + p(2)) + (p(1) + p(3))) as f32
    })
}

/// What a car's track gives its car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub first: Matrix,
    pub last: Matrix,
    pub position: [f32; 3],
    /// A 16-bit angle word.
    pub yaw: u16,
}

/// `0x4309D0`: the bone's matrix by the scene's rotation then its
/// translation; the car keeps its own Z.
pub fn place(bone: &Matrix, rotation: &Matrix, translation: &Matrix, z: f32) -> Placement {
    let first = product(bone, rotation);
    let last = product(&first, translation);
    Placement {
        first,
        last,
        position: [last[12], last[13], z],
        yaw: heading16(last[0], last[1]),
    }
}

/// The word's angle in degrees (`0x784248`, 360 / 65536).
const WORD_DEGREES: f64 = 0.005_493_164_062_5;

/// `0x434B00`'s controller clock (the fields of `o7_actor_clock.py`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub flags: u32,
    pub speed: f32,
    pub length: f32,
    pub frame: f32,
    pub lead_clock: f32,
    pub tail_clock: f32,
    pub lead_seconds: f32,
    pub tail_seconds: f32,
    pub range_low: f32,
    pub range_high: f32,
    pub direction: i32,
}

/// What a clock step ended in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockStep {
    /// The clock's return code: 1 on reaching its end without a loop.
    pub ended: bool,
}

/// `0x785BD8`.
const RATE: f64 = 30.0;

/// `0x43C240`: the floor remainder.
fn remainder(a: f64, b: f64) -> f64 {
    let q = a / b.abs();
    let mut i = q.trunc();
    if i > q {
        i -= 1.0;
    }
    (q - i) * b.abs()
}

impl Clock {
    /// A car's controller: forward (flag 8) at half speed (`0x4364E0`,
    /// `0x43ACF0`) along a track of `length` frames.
    pub fn car(length: f32) -> Clock {
        Clock {
            flags: 8,
            speed: 0.5,
            length,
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

    /// On by `dt` seconds.
    pub fn tick(&mut self, dt: f32) -> ClockStep {
        let dt = w(dt);
        let speed = w(self.speed);
        let step = f(RATE * dt * speed);
        let lead = f(RATE * w(self.lead_clock) * speed);
        let lead_limit = f(RATE * w(self.lead_seconds));
        let tail = f(RATE * w(self.tail_clock) * speed);
        let tail_limit = f(RATE * w(self.tail_seconds));
        let ranged = self.flags & 0x40 != 0;
        let low = if ranged { w(self.range_low) } else { 0.0 };
        let high = if ranged {
            w(self.range_high)
        } else {
            w(self.length)
        };
        let period = if ranged {
            f(high - low)
        } else {
            w(self.length)
        };
        let mut forward = self.flags & 8 != 0;
        let mut ping = self.flags & 16 != 0;
        let looping = self.flags & 32 != 0;
        if forward && ping {
            self.flags &= !16;
            ping = false;
        } else if !forward && !ping {
            self.flags |= 8;
            forward = true;
        }
        let frame_now = w(self.frame);
        let head_active = self.flags & 0x80 != 0 && lead < lead_limit && frame_now < high;
        let tail_active = self.flags & 0x100 != 0 && tail < tail_limit && frame_now < high;
        let mut frame = frame_now;
        let mut ended = false;
        if head_active || tail_active {
            let (value, limit) = if head_active {
                (lead, lead_limit)
            } else {
                (tail, tail_limit)
            };
            let wide = value + step;
            let stored = f(wide);
            if wide > limit {
                frame = remainder(stored, limit) + frame_now;
            }
            let clock = f((1.0 / speed / RATE) * stored) as f32;
            if head_active {
                self.lead_clock = clock;
            } else {
                self.tail_clock = clock;
            }
        } else if forward {
            frame += step;
            if frame > high {
                if looping {
                    frame -= period;
                    self.tail_clock = 0.0;
                } else {
                    frame = high;
                    ended = true;
                }
            }
        } else if ping {
            if self.direction == 0 {
                frame += step;
                if frame > high {
                    self.direction = 1;
                    frame = high - (frame - high);
                }
            } else if self.direction == 1 {
                frame -= step;
                if frame < low {
                    frame = low;
                    self.direction = 0;
                    self.tail_clock = 0.0;
                }
            }
        }
        self.frame = frame as f32;
        ClockStep { ended }
    }
}

/// One car's controller on a scene (`0x43ACF0`): its `_t` and `_q` tracks and
/// the clock they share.
#[derive(Clone, Debug)]
pub struct Controller {
    pub t: Option<Track>,
    pub q: Option<Track>,
    pub clock: Clock,
    pose: [f32; 24],
}

impl Controller {
    /// `None` without either track (`0x43ACF0` rejects a controller that
    /// binds neither); the length is the last bound track's (`q`'s).
    pub fn new(t: Option<Track>, q: Option<Track>) -> Option<Controller> {
        let length = q.as_ref().or(t.as_ref())?.length();
        Some(Controller {
            t,
            q,
            clock: Clock::car(length),
            pose: root_pose(),
        })
    }

    /// The pose at the clock's frame (`0x431400`: `_q` then `_t`; the pose
    /// buffer is kept between calls) and the second bone's matrix.
    pub fn bone(&mut self) -> Matrix {
        let frame = self.clock.frame;
        if let Some(q) = self.q.as_mut() {
            q.evaluate(frame, &mut self.pose);
        }
        if let Some(t) = self.t.as_mut() {
            t.evaluate(frame, &mut self.pose);
        }
        bone_matrix(&self.pose)
    }

    /// `0x43AF80`'s car side: the frame back to 0 before the seek's tick.
    pub fn rewind(&mut self) {
        self.clock.frame = 0.0;
    }
}

// ---------------------------------------------------------------------------
// The scripted control
// ---------------------------------------------------------------------------

/// `0x3A83126F`: the target's equality tolerance.
const TARGET_EPSILON: f64 = 0.001_000_000_047_497_451_3;

/// A car's scripted controller (`car + 0x24`'s target and steering state).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scripted {
    pub target70: [f32; 3],
    pub target80: [f32; 3],
    pub heading90: f32,
    pub steer_word: u16,
}

/// What one call of `0x5A40A0` came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    /// The position or the angle is too far off: the car is put on the
    /// placement (`0x5FBD60`).
    Teleport,
    /// The target and the heading are the car's already.
    Unchanged,
    /// The target moved and the steering was worked out.
    Update,
}

/// What the car gives the adapter.
#[derive(Clone, Copy, Debug)]
pub struct CarInputs {
    pub xy: [f32; 2],
    /// The car's first row (forward axis).
    pub axis: [f32; 2],
    pub velocity: [f32; 3],
    pub direction: [f32; 3],
    pub dt: f32,
    /// The car's kind after the teleport (`0x5F46A0`): only kind 5, the
    /// scripted one, takes the new target.
    pub kind: u8,
}

/// `0x75BED4`-then-`0x5A4372`'s division by 360 (a signed magic multiply),
/// toward zero.
fn quotient(n: i64) -> i64 {
    let high = (n * i64::from(0xB60B_60B7u32 as i32)) >> 32;
    let shift = ((high + n) as i32) >> 8;
    i64::from(shift) + i64::from(shift < 0)
}

impl Scripted {
    pub fn new(position: [f32; 3], heading: f32) -> Scripted {
        Scripted {
            target70: position,
            target80: position,
            heading90: heading,
            steer_word: 0,
        }
    }

    /// `0x5A40A0` for a car at `position` asked for `yaw`, on its `count`th
    /// tick (`count` is the controller's tick count `+0x60`).
    pub fn control(
        &mut self,
        position: [f32; 3],
        yaw: u16,
        count: u32,
        car: &CarInputs,
    ) -> Control {
        let degrees = f(f64::from(yaw) * WORD_DEGREES);
        let current_word = heading16(car.axis[0], car.axis[1]);
        let old_angle = f64::from(current_word) * WORD_DEGREES;
        let mut delta = f(degrees - old_angle);
        if -delta > 180.0 {
            delta = f((360.0 - old_angle) + degrees);
        } else if -delta < -180.0 {
            delta = f((degrees - 360.0) - old_angle);
        }
        let dx = f(w(position[0]) - w(car.xy[0]));
        let dy = f(w(position[1]) - w(car.xy[1]));
        let distance = (dy * dy + dx * dx).sqrt();
        if distance > f64::from(1.100_000_023_841_858_f32) || delta.abs() > 15.0 {
            if car.kind == 5 {
                self.target70 = position;
                self.target80 = position;
                self.heading90 = degrees as f32;
            }
            return Control::Teleport;
        }
        if (0..3).all(|j| (w(self.target70[j]) - w(position[j])).abs() <= TARGET_EPSILON)
            && w(self.heading90) == degrees
        {
            return Control::Unchanged;
        }
        let target: [f32; 3] = if count <= 3 {
            position
        } else {
            let keep = f(1.0 - 0.75);
            std::array::from_fn(|j| (f(w(self.target80[j]) * keep) + w(position[j]) * 0.75) as f32)
        };
        let mut previous = f64::from(self.steer_word) * WORD_DEGREES;
        if previous >= 180.0 {
            previous -= 360.0;
        }
        let dt = w(car.dt);
        let low = f(previous - dt * 65.0);
        let high = f(previous + dt * 65.0);
        let mut candidate = f(f(delta * 25.0).max(low).min(high));
        let [vx, vy, vz] = car.velocity.map(w);
        let speed = ((vx * vx + vy * vy) + vz * vz).sqrt();
        if speed > f64::from(3.200_000_047_683_716_f32) {
            let [dx, dy, dz] = car.direction.map(w);
            let dot = f((dz * vz + dy * vy) + dx * vx);
            let length = f(((dx * dx + dy * dy) + dz * dz).sqrt());
            let cosine = f(dot / (speed * length));
            let word = (16_384 - i64::from(asin16(cosine as f32))) & 0xFFFF;
            candidate = f(f(word as f64 * WORD_DEGREES).max(low).min(high));
        }
        let clamped = candidate.clamp(-45.0, 45.0);
        let integer = (clamped * 65_536.0).trunc() as i64;
        self.steer_word = (quotient(integer) & 0xFFFF) as u16;
        self.target70 = target;
        self.target80 = position;
        self.heading90 = degrees as f32;
        Control::Update
    }
}

// ---------------------------------------------------------------------------
// The slots
// ---------------------------------------------------------------------------

/// A role slot (`0x827B98 + 0x14 * i`): which of the race's cars follows
/// the track, with the controller's last place and tick count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub previous_xy: [f32; 2],
    pub count: u32,
    /// The car's index in the race, -1 for none.
    pub car: i32,
}

pub const SLOTS: usize = 8;

/// `0x4328B0` for context 0: every slot cleared to no car, then each car's
/// role (the descriptor's signed byte, 1 to 8) names its slot; the latest
/// car with a role wins. The other fields stay.
pub fn by_role(old: &[Slot; SLOTS], roles: &[i8]) -> [Slot; SLOTS] {
    let mut slots = *old;
    for slot in &mut slots {
        slot.car = -1;
    }
    for (index, &role) in roles.iter().enumerate() {
        if (1..=SLOTS as i8).contains(&role) {
            slots[role as usize - 1].car = index as i32;
        }
    }
    slots
}

/// `0x4307F0`: the last slot holding `car` swaps wholly with the slot of
/// `role` (1 to 8). `None` for a car in no slot.
pub fn swap(slots: &[Slot; SLOTS], car: i32, role: usize) -> Option<[Slot; SLOTS]> {
    if !(1..=SLOTS).contains(&role) {
        return None;
    }
    let source = (0..SLOTS)
        .rev()
        .find(|&i| slots[i].car != -1 && slots[i].car == car)?;
    let mut out = *slots;
    out.swap(source, role - 1);
    Some(out)
}

// ---------------------------------------------------------------------------
// The anchor
// ---------------------------------------------------------------------------

/// The cosine and sine of an angle word (`0x43C370`, `0x43C2B0`).
fn word_trig(word: u16) -> (f64, f64) {
    (sine16(i64::from(word) + 0x4000), sine16(i64::from(word)))
}

/// `0x43B000`'s flags to the anchor (`0x431990`'s `p4`, `p5`, `p6`) by the
/// scene header's context (`+0x18`): 3 (the shop door's way in) `(0, 1,
/// 1)`; 4 (CareerNis1, the shop's way out) `(1, 0, 0)` while the first
/// night's tutorial stands at 0 (`0x500AA0`), else `(0, 1, 0)`; 0 (the race
/// intros) and 2 (the dyno's and the generic scenes) `(1, 0, 0)`; any other,
/// 1 the race-end scenes, `(0, 0, 0)` (`0x43B07D`). With `p5` clear the
/// marker is `0x42FC60`'s, given `p4`: the finish line of a race run to one
/// (`0x89E7B4`) only when `p4` is clear, the start line otherwise.
pub fn scene_flags(context: i32, tutorial: bool) -> (bool, bool, bool) {
    match context {
        3 => (false, true, true),
        4 if tutorial => (true, false, false),
        4 => (false, true, false),
        0 | 2 => (true, false, false),
        _ => (false, false, false),
    }
}

/// The scene's matrices at a marker (`0x431990`, the installed intros'
/// flags `(1, 0, 0)`): the rotation by the marker's angle word, the
/// translation to its place with `height` for Z, and their product, the
/// scene's matrix (`scene + 0xE0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub rotation: Matrix,
    pub translation: Matrix,
    pub scene: Matrix,
}

impl Anchor {
    /// `angle` is the marker's word, `height` the ground's there.
    pub fn at(xy: [f32; 2], angle: u16, height: f32) -> Anchor {
        Self::flagged(xy, angle, height, true, false)
    }

    /// `0x431990`'s heading from the flags (`p4`, `p5`): the marker's word
    /// plus a quarter turn either way (`p5`), then a quarter turn either way
    /// (`p4`).
    pub fn flagged(xy: [f32; 2], angle: u16, height: f32, p4: bool, p5: bool) -> Anchor {
        let quarter = |back: bool| -> u16 {
            if back {
                0xC000
            } else {
                0x4000
            }
        };
        let heading = angle.wrapping_add(quarter(p5));
        let rotation_angle = heading.wrapping_add(quarter(p4));
        let (cosine, sine) = word_trig(rotation_angle);
        let (cosine, sine) = (f(cosine) as f32, f(sine) as f32);
        let rotation: Matrix = [
            cosine, sine, 0.0, 0.0, -sine, cosine, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let mut translation = IDENTITY;
        translation[12] = xy[0];
        translation[13] = xy[1];
        translation[14] = height;
        Anchor {
            rotation,
            translation,
            scene: product(&rotation, &translation),
        }
    }

    /// A point of the scene's space in the world's (`0x441000` through the
    /// scene matrix).
    pub fn point(&self, p: [f32; 3]) -> [f32; 3] {
        point(&self.scene, p)
    }
}

/// `0x441000`: a point through a row-vector matrix, no divide. Each
/// component's terms summed as the instructions do, one store.
pub fn point(m: &Matrix, v: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = v.map(w);
    let at = |i: usize| w(m[i]);
    [
        (((z * at(8) + y * at(4)) + x * at(0)) + at(12)) as f32,
        (((z * at(9) + x * at(1)) + y * at(5)) + at(13)) as f32,
        (((z * at(10) + x * at(2)) + y * at(6)) + at(14)) as f32,
    ]
}
