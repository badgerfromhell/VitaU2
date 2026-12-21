//! Contact between two cars (research note N10 c,
//! `tools/research-next/NEXT.md` "N10"; the packets
//! `n10_pair_boundary_spec.json`, `n10_pair_state_spec.json`,
//! `n10_pair_effects_spec.json` and the joined
//! `n10_contact_handover_spec.json`).
//!
//! Every car is one body kind (`0x7A2470`, byte 11 zero): the player's, an
//! opponent's on either mover and traffic's alike, whose kinematic mover
//! becomes a mellow rigid body before the response (TRAFFIC.md T5,
//! `0x408ED0`) with its real mass and tensor. A pair meets through O1's
//! generic machinery, settled and reused (`chassis_contact`,
//! `chassis_simplex`): both bodies prepared and advanced (`0x5B2610`), the
//! hulls' witness (`0x5B3390`), the event's time by bisecting the step over
//! both predicted poses (`0x5B4BE0`), an overlap displaced along the pair's
//! normal, A back and B on as each allows (`0x5B42F0`, `0x5AEE80`), the point
//! and normal between the closest points (`contact_point_normal`), and the
//! one-pass response (`0x5AF0E0`) at the cars' material: restitution 0.1
//! (`0x784358`), friction 0.3 (`0x78758C`), both acknowledgements 1
//! (`0x784250`).
//!
//! The pair keeps a record (`0x5A9B10`, K) from its first impulse: the
//! impulse and its length summed, the last tick, point and speed, and the
//! direction when the view is near (`0x5A9620`); it lives while its last
//! contact is under 0.3 s old at 4,000 ticks a second (`0x592BD0`). A hit of
//! 30 or more (its impulse's length held to 40, `0x59FB70`) gives each car
//! its extras before the main impulses, a sideways one when the hit meets
//! the car's own way nearly head on and a lift on an arm the car's frame
//! bends (`0x43C1C0`'s draw flipping it head on), latches the car's contact
//! state (`+0x38`) and sets the record's flag, with which a car on four
//! wheels takes its main arm off its up (`0x5AF77D`). The player's view
//! shakes by the impulse, scaled down past 1.3 t.
//!
//! A racer the player touches asks for full physics for 5 s (`0x402450`:
//! `+0x734` 20,000 ticks), which the racer update's mover takes
//! (`0x42C0C0`, `ai_test_race`'s switch, `a0e7bed`); the impulse lands on
//! the body it has at the contact.
//!
//! The port's: the event is searched once a frame over each car's pose at
//! the frame's start and end, the original's frame being its step; after the
//! event both cars are carried on by the remaining time with their new
//! velocities, as `chassis_contact` carries the player (I).

use crate::car_hull::{self, body_matrices, BodyShape, Mat, RigidBody};
use crate::chassis_contact::{
    apply_impulse, body_frame_point, contact_point_normal, displacement_schedule, gap_flags,
    mat3_apply, predict, project_arm, rates_of_omega, response, rotate_tensor, wrap, CarState,
    Impact, BRACKET_STEPS, TRACK_REMAINING,
};
use crate::chassis_simplex::{
    cross, difference, dot, normalize, witness, Shape, Side, WitnessState, XYZ, XZY,
};

type P = [f32; 3];

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// `0x784358`, `0x78758C`, `0x784250`: the cars' material.
pub const RESTITUTION: f32 = 0.1;
pub const FRICTION: f32 = 0.3;
pub const ACK: f32 = 1.0;
/// `0x784264`, `0x784260`: the clock's ticks a second and the rounding.
pub const TICKS_PER_SECOND: f32 = 4000.0;
/// `0x784268`: a tick in seconds.
pub const TICK: f32 = 0.000_25;
/// `0x7FBEE0`: a record lives while its last contact is younger.
pub const RECORD_LIFE: f32 = 0.3;
/// `0x78349C`, `0x783510`: a racer's full-physics and belt timers, seconds.
pub const FULL_SECONDS: f32 = 5.0;
pub const BELT_SECONDS: f32 = 2.0;
/// `0x7A182C`, `0x7A1828`: the view's and the sound's reach, metres.
pub const VIEW_REACH: f32 = 50.0;
pub const SOUND_REACH: f32 = 100.0;
/// `0x7A1830`: the mass the player's shake scales down past, tonnes.
pub const SHAKE_MASS: f32 = 1.3;
/// `0x7A1868`, `0x7A1858`: a heavy hit's least strength and the cap.
pub const HEAVY: f32 = 30.0;
pub const STRENGTH_CAP: f32 = 40.0;
/// `0x7A1854`: the dot under which the hit is head on.
pub const HEAD_ON: f32 = -0.97;
/// `0x7A1838`, `0x7A1840`: the sideways and the vertical extras' shares.
pub const SIDEWAYS: f32 = 0.2;
pub const VERTICAL: f32 = 0.1;
/// `0x7A183C`: the vertical extra's limit before its gain.
pub const VERTICAL_LIMIT: f32 = 4.1;
/// `0x7A185C`, `0x7A1860`: the gain, and the special car's.
pub const GAIN: f32 = 1.1;
pub const SPECIAL_GAIN: f32 = 1.2;
/// `0x7A184C`, `0x7A1850`, `0x784554`: head on, the arm's x flipped and
/// grown, and its y shrunk past 0.13.
pub const FLIP: f32 = 1.1;
pub const SHRINK_PAST: f32 = 0.13;
pub const SHRINK: f32 = 0.2;
/// `0x7A1844`, `0x7A1848`: the arm's y and x scales otherwise.
pub const ARM_Y: f32 = 1.19;
pub const ARM_X: f32 = 1.0;
/// `0x7844D8`: a type-3 contact's normal z that holds a car up.
pub const RESTING_NORMAL: f32 = 0.7;

/// The port's keys and ids (ours): a pair of cars is kept under its two
/// cars' keys, the player 0, a racer its slot (1 on) and traffic car `k`
/// `TRAFFIC_PAIR_KEY + k`; a racer's controller names the same traffic car
/// `TRAFFIC_OTHER_ID + k` among the cars about it (`ai_controller::Other`).
pub const TRAFFIC_PAIR_KEY: usize = 1000;
pub const TRAFFIC_OTHER_ID: i32 = 100;

/// The id the cars about a racer give the car under the pair key `key`
/// (ours): traffic's from [`TRAFFIC_OTHER_ID`], any other its key.
pub fn other_id(key: usize) -> i32 {
    match key.checked_sub(TRAFFIC_PAIR_KEY) {
        Some(k) => TRAFFIC_OTHER_ID + k as i32,
        None => key as i32,
    }
}

/// `0x5B2610`'s preparation: A moved back by the displacement and B on by
/// it, each only as it allows (`0x5AEE80`).
pub fn prepare(a: P, b: P, delta: P, allow_a: bool, allow_b: bool) -> (P, P) {
    let a = if allow_a {
        std::array::from_fn(|h| (d(a[h]) - d(delta[h])) as f32)
    } else {
        a
    };
    let b = if allow_b {
        std::array::from_fn(|h| (d(b[h]) + d(delta[h])) as f32)
    } else {
        b
    };
    (a, b)
}

/// `0x402450`: what a racer's controller asks on a contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wake {
    pub requested_mode: u8,
    /// `+0x734`, ticks: full physics this long.
    pub timer734: Option<u32>,
    /// `+0x730`, ticks: a belt racer's.
    pub timer730: Option<u32>,
    pub request_changed: bool,
}

fn ticks(seconds: f32) -> u32 {
    (d(seconds) * d(TICKS_PER_SECOND) + 0.5) as u32
}

/// `0x402450`: a contact with the player (or a forced one) asks for mode 1,
/// full physics, for 5 s; any other the default mover (`0x5F4400`); a belt
/// racer (mode 4) also restarts its 2 s; a car with no physics record is
/// asked mode 4.
pub fn racer_wake(
    old_mode: u8,
    other_player: bool,
    force: bool,
    has_physics: bool,
    default_mode: u8,
) -> Wake {
    let woken = other_player || force;
    let mut requested_mode = if woken { 1 } else { default_mode };
    if !has_physics {
        requested_mode = 4;
    }
    Wake {
        requested_mode,
        timer734: woken.then(|| ticks(FULL_SECONDS)),
        timer730: (old_mode == 4).then(|| ticks(BELT_SECONDS)),
        request_changed: requested_mode != old_mode,
    }
}

/// `0x593940` with no controller: modes 1 and 3 stay; any other wakes to 1
/// for the car's own player, else 3.
pub fn no_controller_wake(old_mode: u8, own_player: bool) -> u8 {
    match old_mode {
        1 | 3 => old_mode,
        _ if own_player => 1,
        _ => 3,
    }
}

/// The pair's record (`0x5A9B10`, K).
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// `+0x08`, `+0x0C`.
    pub start_tick: u32,
    pub last_tick: u32,
    /// `+0x10`: set by a heavy hit.
    pub flags: u32,
    /// `+0x20`: the first contact's point, for its sound.
    pub initial_point: P,
    /// `+0x30`, `+0x40`: the last response's point and speed (not set by
    /// the constructor).
    pub point: Option<P>,
    pub speed: Option<f32>,
    /// `+0x50`, `+0x60`: the impulses to A summed, and their lengths.
    pub impulse: P,
    pub severity: f32,
    /// `+0x70`: the last impulse's direction, kept while the view is far.
    pub direction: P,
    pub sound_registered: bool,
    /// The driver types 1 and 4 met (`0x20004`).
    pub driver_notice: bool,
}

/// What a record's update dispatched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dispatch {
    pub view_effects: bool,
    pub sound: bool,
}

impl Record {
    /// `0x5A9430`: a fresh record at `now`.
    pub fn new(now: u32, point: Option<P>, driver_a: u8, driver_b: u8) -> Self {
        Self {
            start_tick: now,
            last_tick: now,
            flags: 0,
            initial_point: point.unwrap_or([0.0; 3]),
            point: None,
            speed: None,
            impulse: [0.0; 3],
            severity: 0.0,
            direction: [0.0; 3],
            sound_registered: point.is_some(),
            driver_notice: matches!((driver_a, driver_b), (1, 4) | (4, 1)),
        }
    }

    /// `0x5A9620`: the impulse to A summed and its length (x, z, y, kept
    /// extended) added to the severity; the tick, point and speed taken; the
    /// direction only with the view under 50 m, and the sound under 100 m
    /// as well.
    pub fn update(
        &mut self,
        j: P,
        point: P,
        now: u32,
        speed: f32,
        view_distance: f32,
        sound_distance: f32,
    ) -> Dispatch {
        let magnitude = dot(j, j, XZY).sqrt();
        self.impulse = std::array::from_fn(|h| (d(self.impulse[h]) + d(j[h])) as f32);
        self.severity = (d(self.severity) + magnitude) as f32;
        self.last_tick = now;
        self.point = Some(point);
        self.speed = Some(speed);
        let close = d(view_distance) < d(VIEW_REACH);
        if close {
            self.direction = normalize(j);
        }
        Dispatch {
            view_effects: close,
            sound: close && d(sound_distance) < d(SOUND_REACH),
        }
    }

    /// `0x592BD0`: kept while the ticks since its last contact, signed, are
    /// under 0.3 s.
    pub fn retained(&self, now: u32) -> bool {
        let age = now.wrapping_sub(self.last_tick) as i32;
        f64::from(age) * d(TICK) < d(RECORD_LIFE)
    }
}

/// `0x5ED220`: a car is held up by a wheel down or a type-3 contact whose
/// normal's z is past 0.7 either way; a car alone never.
pub fn resting(wheels: i32, contacts: &[(u8, f32)]) -> bool {
    wheels > 0
        || contacts
            .iter()
            .any(|&(kind, z)| kind == 3 && d(z).abs() > d(RESTING_NORMAL))
}

/// `0x59FB70`'s arm in the car's frame: head on, a draw flips its x half the
/// time and shrinks a y past 0.13; otherwise its y is held to the car's
/// width (`geometry +0x14`, `+0x44`) times 1.19 and its x kept. Its z is
/// always dropped.
pub fn local_arm(
    dot_f32: f32,
    arm: P,
    seed: u32,
    bound14: f32,
    bound44: f32,
) -> (P, u32, Option<u32>) {
    let mut r = arm;
    r[2] = 0.0;
    if d(dot_f32) < d(HEAD_ON) {
        let (draw, seed) = crate::ai_opponent_car::draw(seed, 100);
        if draw >= 50 {
            r[0] = (-(d(r[0]) * d(FLIP))) as f32;
        }
        if d(r[1]).abs() > d(SHRINK_PAST) {
            r[1] = (d(r[1]) * d(SHRINK)) as f32;
        }
        (r, seed, Some(draw))
    } else {
        let bound = (d(bound14) - d(bound44)).abs() * d(ARM_Y) * 0.5;
        let value = d(r[1]) * d(ARM_Y);
        let mut stored = value as f32;
        if value > bound {
            stored = bound as f32;
        } else if d(stored) < -bound {
            stored = (-bound) as f32;
        }
        r[1] = stored;
        r[0] = (d(r[0]) * d(ARM_X)) as f32;
        (r, seed, None)
    }
}

/// An extra impulse a heavy hit gives a car, at its arm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extra {
    pub j: P,
    pub arm: P,
}

/// `0x59FB70`'s outcome for one car.
#[derive(Clone, Debug, PartialEq)]
pub struct Heavy {
    pub heavy: bool,
    pub strength: f32,
    pub extras: Vec<Extra>,
    /// `+0x548`: the human's stamp.
    pub stamp: Option<u32>,
    pub seed: u32,
}

/// `0x7A565C`: how long a hit's state waits on four wheels with the body
/// free before it clears.
pub const SETTLE_SECONDS: f32 = 0.1;

/// `0x5FC050`, first in every car's update (`0x6012B0`): the car's crash
/// state (`+0x38`), 0 clear, 1 latched by a heavy hit (`0x5F6BE0`, which
/// zeroes `stamp`), 2 the body touching. From 0 a body contact (the body's
/// count, `+0x3C -> +0x18`) makes it 2; 2 clears with the body free and
/// four wheels down (`+0x424`); 1 clears once those have held
/// [`SETTLE_SECONDS`], `stamp` (`+0x54C`, the game clock's seconds) 0 while
/// they do not.
pub fn crash_state(state: u8, body: bool, wheels_down: usize, now: f32, stamp: &mut f32) -> u8 {
    let settled = !body && wheels_down == 4;
    match state {
        0 if body => 2,
        1 if !settled => {
            *stamp = 0.0;
            1
        }
        1 if *stamp == 0.0 => {
            *stamp = now;
            1
        }
        1 if now - *stamp < SETTLE_SECONDS => 1,
        1 => 0,
        2 if settled => 0,
        other => other,
    }
}

/// The car's side of a heavy hit, `j` the impulse to A (negated for B).
#[derive(Clone, Copy, Debug)]
pub struct HeavyInput {
    pub j_to_a: P,
    pub point: P,
    pub position: P,
    pub velocity: P,
    pub rotation: Mat,
    pub state38: u8,
    pub descriptor_type: u8,
    pub flag900: bool,
    pub now: u32,
    pub seed: u32,
    pub special: bool,
    pub bound14: f32,
    pub bound44: f32,
    pub side_b: bool,
}

/// `0x59FB70`: the hit's strength, its impulse's length (x, y, z) held to
/// 40; under 30, or with the car's state latched, nothing. Else the
/// sideways extra when the hit meets the car's way head on, and always a
/// vertical one on the car-bent arm, held to 4.1 times the gain.
pub fn heavy(input: &HeavyInput) -> Heavy {
    let strength = dot(input.j_to_a, input.j_to_a, XYZ)
        .sqrt()
        .min(d(STRENGTH_CAP)) as f32;
    if d(strength) < d(HEAVY) || input.state38 == 1 {
        return Heavy {
            heavy: false,
            strength,
            extras: Vec::new(),
            stamp: None,
            seed: input.seed,
        };
    }
    let signed = if input.side_b {
        input.j_to_a.map(|x| -x)
    } else {
        input.j_to_a
    };
    let u = normalize(signed);
    let v = normalize(input.velocity);
    let dot_wide = dot(u, v, XZY);
    let dot_f32 = dot_wide as f32;
    let arm = difference(input.point, input.position);
    let mut extras = Vec::new();
    if dot_wide < d(HEAD_ON) {
        let projection: P = std::array::from_fn(|h| (d(v[h]) * d(dot_f32)) as f32);
        let perpendicular = normalize(difference(u, projection));
        let q = -(d(dot_f32).abs() * d(SIDEWAYS) * d(strength));
        extras.push(Extra {
            j: [
                (d(perpendicular[0]) * q) as f32,
                (d(perpendicular[1]) * q) as f32,
                0.0,
            ],
            arm,
        });
    }
    let inverse = car_hull::transpose(&input.rotation);
    let local = car_hull::transform(&inverse, arm);
    let (bent, seed, _) = local_arm(dot_f32, local, input.seed, input.bound14, input.bound44);
    let turned = car_hull::transform(&input.rotation, bent);
    let gain = if input.special { SPECIAL_GAIN } else { GAIN };
    let limit = (d(VERTICAL_LIMIT) * d(gain)) as f32;
    let value = (d(dot_f32).abs() * d(VERTICAL) * d(strength) * d(gain)) as f32;
    let vertical = value.clamp(-limit, limit);
    extras.push(Extra {
        j: [0.0, 0.0, vertical],
        arm: turned,
    });
    Heavy {
        heavy: true,
        strength,
        extras,
        stamp: (input.descriptor_type == 1 && !input.flag900).then_some(input.now),
        seed,
    }
}

/// The player's shake: the impulse's length (x, z, y), times 1.3 over the
/// mass past 1.3 t; dispatched for the player with the world running (its
/// state not 5).
pub fn shake(j: P, mass: f32, player: bool, world_state: Option<u8>, allowed: bool) -> (f32, bool) {
    let ratio = if d(mass) > d(SHAKE_MASS) {
        d(SHAKE_MASS) / d(mass)
    } else {
        1.0
    };
    let value = (dot(j, j, XZY).sqrt() * ratio) as f32;
    (
        value,
        player && world_state.is_some_and(|state| state != 5) && allowed,
    )
}

/// A car as a pair takes it: its hull and body, its pose at the step's
/// start and end, and what its side of the rules reads.
#[derive(Clone, Copy)]
pub struct Car<'a> {
    pub shape: &'a BodyShape,
    pub rigid: &'a RigidBody,
    pub start: CarState,
    pub end: CarState,
    pub grounded: bool,
    pub wheels: i32,
    /// `0x5AEE80`: whether the displacement may move it.
    pub allow_displacement: bool,
    /// `+0x38`: a heavy hit latched.
    pub state38: u8,
    /// The descriptor's type 1, a human driver.
    pub human: bool,
}

impl Car<'_> {
    fn matrix(&self, interval: f32, t: f32) -> Mat {
        let mut rotation = [0.0f32; 16];
        predict(
            interval,
            t,
            &self.start.rotation,
            &self.end.rotation,
            &mut rotation,
        );
        let mut position = [0.0f32; 3];
        predict(
            interval,
            t,
            &self.start.position,
            &self.end.position,
            &mut position,
        );
        body_matrices(&rotation, position).0
    }

    /// The width the arm's y is held to: the hull's box across.
    fn bounds_y(&self) -> (f32, f32) {
        (
            self.shape.box_centre[1] - self.shape.box_half[1],
            self.shape.box_centre[1] + self.shape.box_half[1],
        )
    }

    /// The radius about its centre that holds the hull.
    pub fn reach(&self) -> f32 {
        self.shape
            .relative
            .iter()
            .map(|v| dot(*v, *v, XYZ).sqrt() as f32)
            .fold(0.0, f32::max)
    }
}

/// A pair's state between frames: the witness and the record.
#[derive(Clone, Debug, Default)]
pub struct Pair {
    pub witness: WitnessState,
    pub record: Option<Record>,
}

/// The cars' pairs by their two slots, in the order they were made: the
/// original keeps one list of collision pairs (`0x86B490`), each new one
/// appended at its tail (`0x86B494`, `0x5A03CC..0x5A03E2`), and a car's
/// contacts are read walking it from the head (`0x5A0820`), so the oldest
/// pair's record comes first wherever a reader takes the first that
/// qualifies (`0x42175D`'s steering, `0x402AE0`'s pick between equals). A
/// hashed map walked them in an order of its own, different each run.
#[derive(Clone, Debug, Default)]
pub struct Pairs {
    list: Vec<((usize, usize), Pair)>,
}

/// A slot in [`Pairs`], as a map's entry.
pub struct PairEntry<'a> {
    pairs: &'a mut Pairs,
    key: (usize, usize),
}

impl<'a> PairEntry<'a> {
    /// The pair under the key, a new one appended at the list's tail if
    /// there was none.
    pub fn or_default(self) -> &'a mut Pair {
        let list = &mut self.pairs.list;
        let at = match list.iter().position(|(key, _)| *key == self.key) {
            Some(at) => at,
            None => {
                list.push((self.key, Pair::default()));
                list.len() - 1
            }
        };
        &mut list[at].1
    }
}

impl Pairs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entry(&mut self, key: (usize, usize)) -> PairEntry<'_> {
        PairEntry { pairs: self, key }
    }

    pub fn get(&self, key: &(usize, usize)) -> Option<&Pair> {
        self.list
            .iter()
            .find(|(held, _)| held == key)
            .map(|(_, pair)| pair)
    }

    /// Keeps the pairs `keep` holds, the rest of the list in its order.
    pub fn retain(&mut self, mut keep: impl FnMut(&(usize, usize), &mut Pair) -> bool) {
        self.list.retain_mut(|(key, pair)| keep(key, pair));
    }

    pub fn keys(&self) -> impl Iterator<Item = &(usize, usize)> + '_ {
        self.list.iter().map(|(key, _)| key)
    }

    /// The pairs from the oldest.
    pub fn iter(&self) -> impl Iterator<Item = (&(usize, usize), &Pair)> + '_ {
        self.list.iter().map(|(key, pair)| (key, pair))
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

impl<'a> IntoIterator for &'a Pairs {
    type Item = (&'a (usize, usize), &'a Pair);
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, ((usize, usize), Pair)>,
        fn(&'a ((usize, usize), Pair)) -> (&'a (usize, usize), &'a Pair),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.list.iter().map(|(key, pair)| (key, pair))
    }
}

/// What a pair's step did.
#[derive(Clone, Debug)]
pub struct Hit {
    /// Backward from the step's end.
    pub time: f32,
    pub point: P,
    /// From A to B.
    pub normal: P,
    /// The main impulse to A (B took its negative).
    pub to_a: P,
    /// Each car's end state after it.
    pub a: CarState,
    pub b: CarState,
    pub closing: f32,
    /// The slide along the contact, the response's tangent speed (the
    /// event's `+0x40`, `0x5AF5F1`; N82's `contact_sound`).
    pub slide: f32,
    pub displaced: bool,
    pub heavy: [Heavy; 2],
    pub dispatch: Dispatch,
    /// What each car's damage takes (item 192): every impulse it took,
    /// the extras and the main.
    pub impacts: [Vec<Impact>; 2],
}

fn query(a: &Car, b: &Car, forward_a: &Mat, forward_b: &Mat, pair: &mut Pair) -> (bool, bool) {
    let side_a = Side {
        shape: Shape::Hull(a.shape),
        forward: *forward_a,
        inverse: car_hull::transpose(forward_a),
    };
    let side_b = Side {
        shape: Shape::Hull(b.shape),
        forward: *forward_b,
        inverse: car_hull::transpose(forward_b),
    };
    let out = witness(
        &side_a,
        &side_b,
        Some(&pair.witness),
        pair.witness.cached_vector,
    );
    pair.witness = out.state;
    gap_flags(out.gap)
}

fn position(m: &Mat) -> P {
    [m[12], m[13], m[14]]
}

fn with_position(m: &Mat, p: P) -> Mat {
    let mut out = *m;
    out[12] = p[0];
    out[13] = p[1];
    out[14] = p[2];
    out
}

fn momentum(rigid: &RigidBody, rotation: &Mat, grounded: bool, state: &CarState) -> (P, P) {
    let p: P = std::array::from_fn(|h| (d(state.velocity[h]) * d(rigid.mass)) as f32);
    let l = mat3_apply(
        &rotate_tensor(rotation, &rigid.source_tensor(grounded)),
        state.omega,
    );
    (p, l)
}

fn velocities(rigid: &RigidBody, rotation: &Mat, grounded: bool, p: P, l: P) -> (P, P) {
    let inverse = d(rigid.inverse_mass());
    let v: P = std::array::from_fn(|h| (d(p[h]) * inverse) as f32);
    let omega = mat3_apply(&rotate_tensor(rotation, &rigid.inverse_tensor(grounded)), l);
    (v, omega)
}

/// The rest of the step after the event, `t`, with the new velocities: the
/// position on by `v t`, the angles by their rates (ours, as
/// `chassis_contact` carries the player). The angles are read back off the
/// event's matrix as `rotation_matrix` builds it: the left axis's z is the
/// roll's sine, its x and y the heading's, the forward's and up's z the
/// pitch's.
fn carried(event: &Mat, velocity: P, omega: P, t: f32) -> CarState {
    let (heading, pitch, roll) = angles(event);
    let (yaw_rate, pitch_rate, roll_rate) = rates_of_omega(heading, roll, omega);
    let heading = wrap(heading + yaw_rate * t);
    let pitch = wrap(pitch + pitch_rate * t);
    let roll = wrap(roll + roll_rate * t);
    let at = position(event);
    CarState {
        position: std::array::from_fn(|h| (d(at[h]) + d(velocity[h]) * d(t)) as f32),
        rotation: crate::chassis_contact::rotation_matrix(heading, pitch, roll),
        velocity,
        omega,
        heading,
        pitch,
        roll,
    }
}

/// The angles of a rotation as `rotation_matrix` builds it: the left
/// axis's z the roll's sine, its x and y the heading's, the forward's and
/// up's z the pitch's.
fn angles(m: &Mat) -> (f32, f32, f32) {
    let roll = m[6].clamp(-1.0, 1.0).asin();
    let heading = (-m[4]).atan2(m[5]);
    let pitch = m[2].atan2(m[10]);
    (heading, pitch, roll)
}

/// A body's state from its centre of mass, rotation, velocity and spin.
pub fn state_of(position: P, rotation: Mat, velocity: P, omega: P) -> CarState {
    let (heading, pitch, roll) = angles(&rotation);
    CarState {
        position,
        rotation,
        velocity,
        omega,
        heading,
        pitch,
        roll,
    }
}

/// A state's momenta: the velocity times the mass, the spin through the
/// tensor turned into the world.
pub fn momenta(rigid: &RigidBody, state: &CarState, grounded: bool) -> (P, P) {
    momentum(rigid, &state.rotation, grounded, state)
}

/// Where the pair stands: whether it is worth a query (the hulls' reaches
/// overlap at the step's end, or the sweep from the start came within them).
pub fn near(a: &Car, b: &Car) -> bool {
    near_by(a, b, a.reach() + b.reach())
}

/// [`near`] over the two reaches' sum `reach`.
fn near_by(a: &Car, b: &Car, reach: f32) -> bool {
    let ends = difference(a.end.position, b.end.position);
    dot(ends, ends, XYZ).sqrt() <= d(reach) + 1.0
}

/// Every pair `(i, j)` of a car of `left` and one of `right` that is
/// [`near`], in order, each car's reach taken once (ours: the port's broad
/// phase, as `near` is; the original sweeps every moving body's
/// neighbours, `0x5B23B0`).
pub fn near_pairs(left: &[Option<Car>], right: &[Option<Car>]) -> Vec<(usize, usize)> {
    let reaches: Vec<Option<f32>> = right.iter().map(|car| car.map(|car| car.reach())).collect();
    let mut pairs = Vec::new();
    for (i, a) in left.iter().enumerate() {
        let Some(a) = a else {
            continue;
        };
        let own = a.reach();
        for (j, b) in right.iter().enumerate() {
            if let (Some(b), Some(reach)) = (b, reaches[j]) {
                if near_by(a, b, own + reach) {
                    pairs.push((i, j));
                }
            }
        }
    }
    pairs
}

/// The pair's gap at the step's end, metres, and whether it touches: the
/// witness's distance, which the original keeps at the pair's `+0x10` and
/// the style's near miss reads (N47, `0x56F170`).
pub fn gap(a: &Car, b: &Car, pair: &mut Pair, interval: f32) -> (f32, bool) {
    let end_a = a.matrix(interval, 0.0);
    let end_b = b.matrix(interval, 0.0);
    let side_a = Side {
        shape: Shape::Hull(a.shape),
        forward: end_a,
        inverse: car_hull::transpose(&end_a),
    };
    let side_b = Side {
        shape: Shape::Hull(b.shape),
        forward: end_b,
        inverse: car_hull::transpose(&end_b),
    };
    let out = witness(
        &side_a,
        &side_b,
        Some(&pair.witness),
        pair.witness.cached_vector,
    );
    pair.witness = out.state;
    (out.gap as f32, gap_flags(out.gap).1)
}

/// Whether `a` and `b` touch at the step's end: the collector's overlap
/// alone, its response skipped, as for a reset's ghost (N38, `0x5B51CC`).
pub fn touching(a: &Car, b: &Car, pair: &mut Pair, interval: f32) -> bool {
    let end_a = a.matrix(interval, 0.0);
    let end_b = b.matrix(interval, 0.0);
    query(a, b, &end_a, &end_b, pair).1
}

/// One frame of `a` and `b` (`0x5B5050` and `0x5B2610` over the pair): the
/// pair queried at the step's end; touching, the event bisected back over
/// both trajectories, or the overlap displaced; then the record, each car's
/// heavy extras, the main impulses B first and both carried on. `now` is the
/// tick (4 kHz), `view` and `listener` where the camera and the sound are.
pub fn step(
    a: &Car,
    b: &Car,
    pair: &mut Pair,
    interval: f32,
    now: u32,
    seed: &mut u32,
    view: P,
) -> Option<Hit> {
    let end_a = a.matrix(interval, 0.0);
    let end_b = b.matrix(interval, 0.0);
    let (_, touching) = query(a, b, &end_a, &end_b, pair);
    if !touching {
        return None;
    }
    // `0x5B4BE0`: eight bisections of the step.
    let mut hi = interval.min(TRACK_REMAINING);
    let mut lo = 0.0f32;
    let mut clear = -1.0f32;
    let mut t = 0.0f32;
    let mut event: Option<(f32, Mat, Mat)> = None;
    for _ in 0..BRACKET_STEPS {
        t = ((d(hi) - d(lo)) * 0.5 + d(lo)) as f32;
        let (ma, mb) = (a.matrix(interval, t), b.matrix(interval, t));
        let (in_band, touching) = query(a, b, &ma, &mb, pair);
        if touching {
            lo = t;
        } else if in_band {
            event = Some((t, ma, mb));
            break;
        } else {
            hi = t;
            if clear == -1.0 || t < clear {
                clear = t;
            }
        }
    }
    let mut displaced = false;
    let (time, ma, mb) = match event {
        Some(found) => found,
        None if clear > 0.0 => {
            let (ma, mb) = (a.matrix(interval, clear), b.matrix(interval, clear));
            query(a, b, &ma, &mb, pair);
            (clear, ma, mb)
        }
        None => {
            // `0x5B42F0`: the pair shifted apart along A to B by growing
            // distances until it no longer touches.
            let (ma, mb) = (a.matrix(interval, t), b.matrix(interval, t));
            let direction = normalize(difference(position(&mb), position(&ma)));
            let mut found = (ma, mb);
            for (_, delta) in displacement_schedule(direction) {
                let (pa, pb) = prepare(
                    position(&ma),
                    position(&mb),
                    delta,
                    a.allow_displacement,
                    b.allow_displacement,
                );
                let (sa, sb) = (with_position(&ma, pa), with_position(&mb, pb));
                found = (sa, sb);
                let (_, touching) = query(a, b, &sa, &sb, pair);
                if !touching {
                    break;
                }
            }
            displaced = true;
            (t, found.0, found.1)
        }
    };
    let (pa, pb) = (position(&ma), position(&mb));
    let contact = contact_point_normal(pair.witness.closest_a, pair.witness.closest_b, pa, pb);
    let normal = contact.normal.unwrap_or([1.0, 0.0, 0.0]);
    let point = contact.point;
    let heavy_latched = pair.record.as_ref().is_some_and(|record| record.flags != 0);
    let up = |m: &Mat| [m[8], m[9], m[10]];
    let arm_a = project_arm(difference(point, pa), up(&ma), heavy_latched, a.wheels);
    let arm_b = project_arm(difference(point, pb), up(&mb), heavy_latched, b.wheels);
    let point_velocity = |car: &Car, arm: P| -> P {
        let spin = cross(car.end.omega, arm);
        std::array::from_fn(|h| (d(car.end.velocity[h]) + d(spin[h])) as f32)
    };
    let relative = difference(point_velocity(b, arm_b), point_velocity(a, arm_a));
    let tensor_a = a.rigid.collision_tensor(a.grounded, false);
    let tensor_b = b.rigid.collision_tensor(b.grounded, false);
    let out = response(
        normal,
        relative,
        arm_a,
        arm_b,
        a.rigid.collision_inverse_mass(),
        b.rigid.collision_inverse_mass(),
        &tensor_a,
        &tensor_b,
        RESTITUTION,
        d(FRICTION),
        ACK,
        ACK,
    );
    let (mut p_a, mut l_a) = momentum(a.rigid, &ma, a.grounded, &a.end);
    let (mut p_b, mut l_b) = momentum(b.rigid, &mb, b.grounded, &b.end);
    let mut heavy_out = [
        Heavy {
            heavy: false,
            strength: 0.0,
            extras: Vec::new(),
            stamp: None,
            seed: *seed,
        },
        Heavy {
            heavy: false,
            strength: 0.0,
            extras: Vec::new(),
            stamp: None,
            seed: *seed,
        },
    ];
    let mut dispatch = Dispatch {
        view_effects: false,
        sound: false,
    };
    let to_a: P = out.to_b.map(|x| -x);
    let mut impacts = [Vec::new(), Vec::new()];
    let length = |j: P| dot(j, j, XYZ).sqrt() as f32;
    if out.applied {
        let view_distance =
            dot(difference(point, view), difference(point, view), XYZ).sqrt() as f32;
        let record = pair
            .record
            .get_or_insert_with(|| Record::new(now, Some(point), 0, 0));
        dispatch = record.update(to_a, point, now, -out.vn, view_distance, view_distance);
        // `0x59FB70`, A then B: the extras through each car's own impulse
        // callback, before the main impulses.
        for (index, car) in [a, b].into_iter().enumerate() {
            let (m, p, l) = if index == 0 {
                (&ma, &mut p_a, &mut l_a)
            } else {
                (&mb, &mut p_b, &mut l_b)
            };
            let (bound14, bound44) = car.bounds_y();
            let heavy = heavy(&HeavyInput {
                j_to_a: to_a,
                point,
                position: position(m),
                velocity: car.end.velocity,
                rotation: *m,
                state38: car.state38,
                descriptor_type: if car.human { 1 } else { 2 },
                flag900: false,
                now,
                seed: *seed,
                special: false,
                bound14,
                bound44,
                side_b: index == 1,
            });
            *seed = heavy.seed;
            for extra in &heavy.extras {
                let applied =
                    apply_impulse(car.rigid.inverse_mass(), extra.j, extra.arm, false, *p, *l);
                *p = applied.p_out;
                *l = applied.l_out;
                let at = position(m);
                impacts[index].push(Impact {
                    local: body_frame_point(std::array::from_fn(|h| at[h] + extra.arm[h]), at, m),
                    impulse: length(extra.j) * applied.linear_scale,
                });
            }
            if heavy.heavy {
                record.flags |= 0x10;
            }
            heavy_out[index] = heavy;
        }
        // The main impulses, B's then A's (`VT50`).
        let applied_b = apply_impulse(b.rigid.inverse_mass(), out.to_b, arm_b, false, p_b, l_b);
        p_b = applied_b.p_out;
        l_b = applied_b.l_out;
        let applied_a = apply_impulse(a.rigid.inverse_mass(), to_a, arm_a, false, p_a, l_a);
        p_a = applied_a.p_out;
        l_a = applied_a.l_out;
        impacts[1].push(Impact {
            local: body_frame_point(point, position(&mb), &mb),
            impulse: length(out.to_b) * applied_b.linear_scale,
        });
        impacts[0].push(Impact {
            local: body_frame_point(point, position(&ma), &ma),
            impulse: length(to_a) * applied_a.linear_scale,
        });
    }
    let (v_a, w_a) = velocities(a.rigid, &ma, a.grounded, p_a, l_a);
    let (v_b, w_b) = velocities(b.rigid, &mb, b.grounded, p_b, l_b);
    Some(Hit {
        time,
        point,
        normal,
        to_a,
        a: carried(&ma, v_a, w_a, time),
        b: carried(&mb, v_b, w_b, time),
        closing: -out.vn,
        slide: out.tangent_speed,
        displaced,
        heavy: heavy_out,
        dispatch,
        impacts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pairs walk in the order they were made (`0x86B490`'s tail
    /// appends, `0x5A0820`'s walk from the head), a dropped one leaving the
    /// rest in theirs and a remade one going to the tail.
    #[test]
    fn the_pairs_walk_in_the_order_they_were_made() {
        let mut pairs = Pairs::new();
        for key in [(3, 4), (1, 2), (2, 5), (1, 3)] {
            pairs.entry(key).or_default();
        }
        pairs.entry((1, 2)).or_default().record = Some(Record::new(7, None, 2, 0));
        let keys = |pairs: &Pairs| pairs.keys().copied().collect::<Vec<_>>();
        assert_eq!(keys(&pairs), [(3, 4), (1, 2), (2, 5), (1, 3)]);
        assert!(pairs.get(&(1, 2)).is_some_and(|pair| pair.record.is_some()));
        pairs.retain(|&(a, _), _| a != 2);
        assert_eq!(keys(&pairs), [(3, 4), (1, 2), (1, 3)]);
        pairs.retain(|&key, _| key != (3, 4));
        pairs.entry((3, 4)).or_default();
        assert_eq!(keys(&pairs), [(1, 2), (1, 3), (3, 4)]);
        let walked: Vec<_> = (&pairs).into_iter().map(|(key, _)| *key).collect();
        assert_eq!(walked, keys(&pairs));
        assert_eq!(pairs.len(), 3);
    }

    fn car_body(name: &str) -> Option<(BodyShape, RigidBody)> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let geometry = std::fs::read(format!("../nfsu2/CARS/{name}/GEOMETRY.BIN")).ok()?;
        let rigid = RigidBody::read(&globalb, name)?;
        let hulls = car_hull::read_hulls(&geometry);
        let hull = car_hull::select_hull(&hulls, name, None)?;
        Some((BodyShape::new(hull, rigid.cog), rigid))
    }

    fn state(position: P, heading: f32, velocity: P) -> CarState {
        CarState {
            position,
            rotation: crate::chassis_contact::rotation_matrix(heading, 0.0, 0.0),
            velocity,
            omega: [0.0; 3],
            heading,
            pitch: 0.0,
            roll: 0.0,
        }
    }

    /// Two 240SXs head on at 20 m/s each, a frame of 1/30 s apart: the pair
    /// finds its event inside the frame, the cars part at a tenth of their
    /// closing speed, the momentum holds, and a hit this hard is heavy and
    /// sets the record's flag.
    #[test]
    fn two_cars_head_on_part_as_the_material_says() {
        let Some((shape, rigid)) = car_body("240SX") else {
            return;
        };
        let length = shape.box_half[0];
        let dt = 1.0 / 30.0;
        let gap = 2.0 * length - 0.3;
        let make = |x: f32, heading: f32, speed: f32| Car {
            shape: &shape,
            rigid: &rigid,
            start: state([x - speed * dt, 0.0, 0.5], heading, [speed, 0.0, 0.0]),
            end: state([x, 0.0, 0.5], heading, [speed, 0.0, 0.0]),
            grounded: true,
            wheels: 4,
            allow_displacement: true,
            state38: 0,
            human: false,
        };
        let a = make(-gap * 0.5, 0.0, 20.0);
        let b = make(gap * 0.5, std::f32::consts::PI, -20.0);
        // Not exactly in line: a head-on hit's sideways extra is taken
        // across the hit, which a perfectly straight one has none of.
        let a = Car {
            start: CarState {
                position: [a.start.position[0], -0.2, 0.5],
                ..a.start
            },
            end: CarState {
                position: [a.end.position[0], -0.2, 0.5],
                ..a.end
            },
            ..a
        };
        let b = Car {
            start: CarState {
                position: [b.start.position[0], 0.2, 0.5],
                ..b.start
            },
            end: CarState {
                position: [b.end.position[0], 0.2, 0.5],
                ..b.end
            },
            ..b
        };
        let mut pair = Pair::default();
        let mut seed = 49;
        let hit = step(&a, &b, &mut pair, dt, 1000, &mut seed, [0.0; 3]).expect("a hit");
        assert!(hit.time > 0.0 && hit.time < dt, "{}", hit.time);
        assert!(hit.normal[0] > 0.9, "{:?}", hit.normal);
        let after = hit.b.velocity[0] - hit.a.velocity[0];
        assert!(after > 0.0 && after < 40.0 * 0.3, "{after}");
        let total = d(hit.a.velocity[0]) + d(hit.b.velocity[0]);
        assert!(total.abs() < 0.5, "{total}");
        assert!(hit.heavy[0].heavy && hit.heavy[1].heavy);
        assert!(pair
            .record
            .as_ref()
            .is_some_and(|r| r.flags != 0 && r.severity > 30.0));
        // Apart, the next frame is clear.
        let a2 = Car {
            start: hit.a,
            end: CarState {
                position: [hit.a.position[0] - 1.0, 0.0, 0.5],
                ..hit.a
            },
            ..a
        };
        let b2 = Car {
            start: hit.b,
            end: CarState {
                position: [hit.b.position[0] + 1.0, 0.0, 0.5],
                ..hit.b
            },
            ..b
        };
        assert!(step(&a2, &b2, &mut pair, dt, 1100, &mut seed, [0.0; 3]).is_none());
    }

    /// The player's Miata into a standing taxi's rear corner at 56 km/h
    /// (run 0147's "a 180 when I hit a traffic car"): the hit takes most of
    /// the Miata's speed into the taxi, and its spin stays far from a turn
    /// round (the box strike gave 245 degrees a second).
    #[test]
    fn a_miata_into_a_taxi_does_not_spin_round() {
        let (Some((miata, miata_body)), Some((taxi, taxi_body))) =
            (car_body("MIATA"), car_body("TAXI"))
        else {
            return;
        };
        let dt = 1.0 / 30.0;
        let speed = 56.0 / 3.6;
        let reach = miata.box_half[0] + taxi.box_half[0] - 0.2;
        let a = Car {
            shape: &miata,
            rigid: &miata_body,
            start: state([-reach - speed * dt, 0.0, 0.5], 0.0, [speed, 0.0, 0.0]),
            end: state([-reach, 0.0, 0.5], 0.0, [speed, 0.0, 0.0]),
            grounded: true,
            wheels: 4,
            allow_displacement: true,
            state38: 0,
            human: true,
        };
        let b = Car {
            shape: &taxi,
            rigid: &taxi_body,
            start: state([0.0, 0.7, 0.5], 0.0, [0.0; 3]),
            end: state([0.0, 0.7, 0.5], 0.0, [0.0; 3]),
            grounded: true,
            wheels: 4,
            allow_displacement: true,
            state38: 0,
            human: false,
        };
        let mut pair = Pair::default();
        let mut seed = 49;
        let hit = step(&a, &b, &mut pair, dt, 500, &mut seed, [0.0; 3]).expect("a hit");
        let spin = hit.a.omega[2].to_degrees().abs();
        println!(
            "miata after {:?} m/s, {spin:.1} deg/s; taxi {:?} m/s, {:.1} deg/s",
            hit.a.velocity,
            hit.b.velocity,
            hit.b.omega[2].to_degrees()
        );
        assert!(hit.a.velocity[0] < speed * 0.8, "{:?}", hit.a.velocity);
        assert!(hit.b.velocity[0] > 2.0, "{:?}", hit.b.velocity);
        assert!(spin < 90.0, "{spin}");
    }

    /// A glancing touch along the side, slow: a hit, never heavy, the cars'
    /// sideways speeds pushed apart and no spin past a few degrees a second.
    #[test]
    fn a_side_touch_is_gentle() {
        let Some((shape, rigid)) = car_body("240SX") else {
            return;
        };
        let width = shape.box_half[1];
        let dt = 1.0 / 30.0;
        let make = |y: f32, vy: f32| Car {
            shape: &shape,
            rigid: &rigid,
            start: state([0.0, y - vy * dt, 0.5], 0.0, [15.0, vy, 0.0]),
            end: state([0.0, y, 0.5], 0.0, [15.0, vy, 0.0]),
            grounded: true,
            wheels: 4,
            allow_displacement: true,
            state38: 0,
            human: false,
        };
        let a = make(-width + 0.02, 1.0);
        let b = make(width - 0.02, -1.0);
        let mut pair = Pair::default();
        let mut seed = 7;
        let hit = step(&a, &b, &mut pair, dt, 10, &mut seed, [0.0; 3]).expect("a touch");
        assert!(!hit.heavy[0].heavy && !hit.heavy[1].heavy);
        assert!(hit.a.velocity[1] < 1.0 && hit.b.velocity[1] > -1.0);
        for car in [hit.a, hit.b] {
            assert!(car.omega[2].abs().to_degrees() < 20.0, "{:?}", car.omega);
        }
    }

    /// The port's keys and ids: a traffic pair key names its car from 100
    /// among the cars about a racer; the player's and a racer's keep theirs.
    #[test]
    fn a_traffic_key_maps_to_its_others_id() {
        assert_eq!(other_id(TRAFFIC_PAIR_KEY + 3), 103);
        assert_eq!(other_id(TRAFFIC_PAIR_KEY), TRAFFIC_OTHER_ID);
        assert_eq!(other_id(2), 2);
        assert_eq!(other_id(0), 0);
    }

    /// The broad phase over two lists: a racer at the origin and one 3 m
    /// from the far car, against traffic cars 3 m and 40 m off the origin
    /// and a None, gives each racer its near car, as `near` says pair by
    /// pair, in order.
    #[test]
    fn the_near_pairs_are_the_near_ones_in_order() {
        let Some((shape, rigid)) = car_body("240SX") else {
            return;
        };
        let make = |x: f32, y: f32| Car {
            shape: &shape,
            rigid: &rigid,
            start: state([x, y, 0.5], 0.0, [0.0; 3]),
            end: state([x, y, 0.5], 0.0, [0.0; 3]),
            grounded: true,
            wheels: 4,
            allow_displacement: true,
            state38: 0,
            human: false,
        };
        let racers = [Some(make(0.0, 0.0)), None, Some(make(40.0, 3.0))];
        let traffic = [Some(make(3.0, 0.0)), None, Some(make(40.0, 0.0))];
        let mut expected = Vec::new();
        for (i, a) in racers.iter().enumerate() {
            for (j, b) in traffic.iter().enumerate() {
                if let (Some(a), Some(b)) = (a, b) {
                    if near(a, b) {
                        expected.push((i, j));
                    }
                }
            }
        }
        assert_eq!(expected, vec![(0, 0), (2, 2)]);
        assert_eq!(near_pairs(&racers, &traffic), expected);
        assert!(near_pairs(&[None], &traffic).is_empty());
    }

    /// `0x5FC050`: a body contact latches 2 until four wheels and a free
    /// body; a heavy hit's 1 waits 0.1 s of those, restarted by a touch.
    #[test]
    fn the_crash_state_is_the_originals() {
        let mut stamp = 0.0;
        assert_eq!(crash_state(0, false, 2, 1.0, &mut stamp), 0);
        assert_eq!(crash_state(0, true, 4, 1.0, &mut stamp), 2);
        assert_eq!(crash_state(2, false, 3, 1.0, &mut stamp), 2);
        assert_eq!(crash_state(2, true, 4, 1.0, &mut stamp), 2);
        assert_eq!(crash_state(2, false, 4, 1.0, &mut stamp), 0);
        assert_eq!(crash_state(1, false, 4, 2.0, &mut stamp), 1);
        assert_eq!(stamp, 2.0);
        assert_eq!(crash_state(1, false, 4, 2.05, &mut stamp), 1);
        assert_eq!(crash_state(1, true, 4, 2.06, &mut stamp), 1);
        assert_eq!(stamp, 0.0);
        assert_eq!(crash_state(1, false, 4, 2.07, &mut stamp), 1);
        assert_eq!(crash_state(1, false, 4, 2.15, &mut stamp), 1);
        assert_eq!(crash_state(1, false, 4, 2.18, &mut stamp), 0);
    }
}
