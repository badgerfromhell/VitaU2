//! The original's vibration, behind Player > Feedback (`MU_PAUSE_VIBRATION_PC`
//! "Feedback:", the profile's `0x83AA64 + 40 * player + 4`, On by default;
//! `tools/research-run44/MENUS.md` 3.3), sent to an external controller's
//! motors (`sceCtrlSetActuator`, `main.rs`). The handheld has no motor.
//!
//! The PC build carries the console's rumble whole and only its last call
//! is empty: the effects are dispatched (`0x5727B0`), mixed (`0x5726D0`,
//! `0x572390`, `0x572470`), rationed (`0x572520`) and their level handed
//! each frame to `0x4022C0(port, level, level)` (`0x572610`), which on the
//! PC is a bare `ret`. The port hands that level to the controller's two
//! motors, as the call passes it to both. Everything before is the
//! original's:
//!
//! - **The effects** ([`EFFECTS`], the table at `0x7FB7D8`, sixteen bytes
//!   each; decoded from the reference 1.2 executable's `.data`, which is
//!   the only place it exists; its floats checked equal to the literals
//!   here bit for bit): a
//!   ration slot, a priority, an enable byte (effects 4 and 5 are off), a
//!   curve of (seconds, level) keys and a range taking the effect's value to
//!   a scale. The scale multiplies the curve's level and stretches its time
//!   alike (`t += dt / scale`).
//! - **The mix** ([`Rumble::trigger`], [`Rumble::update`]): three slots on
//!   the motor (`0x8653B0 + 0x60 * port`; the second motor at `+0x30` is
//!   updated but never filled, so the PC sends the first's level twice). An
//!   effect takes an empty slot, else the lowest-priority one it outranks,
//!   else, at equal priority, a weaker one; the level is the strongest
//!   slot's, truncated, 0 to 255. A slot ends when its time leaves its
//!   curve.
//! - **The ration** (`0x572520`): an effect retriggered within a quarter
//!   second of its last insertion runs a clock; at ten seconds it is barred
//!   for four (`0x79DD3C`, `0x79DD40`, `0x79DD44`), then recovers; left
//!   alone the clock runs back to zero.
//! - **The sources** ([`Rumble::car_frame`], `0x5F6350`, each frame of the
//!   player's car; [`Rumble::impact`], `0x5A9620`; [`Rumble::nitrous`],
//!   `0x6034B6`), each sent only with Feedback on (`0x83AA68`).
//!
//! The inputs `0x5F6350` reads off the car (`C`), traced to their writers:
//!
//! - **Effect 1, the road**: `C+0x360 + 4i` is wheel `i`'s `W+0x168` while
//!   it is down (`W+0x11C`), else 0 (the copy loop `0x5A5780..0x5A58DE`,
//!   storing at `[+0x58] + 0x2E8 + 0x38 + 4i`, `[+0x58]` the car's `+0x40`);
//!   `W+0x168` is the ground's roughness under the wheel's mount
//!   (`0x59D250` storing `0x5D3CA0`, [`road_noise`]), metres. Their sum,
//!   times the speed's curve.
//! - **Effect 2, the ride**: `C+0x88` is the body's vertical acceleration
//!   and `C+0x120`, `+0x124` its angular acceleration about x and y, each
//!   the change of `C+0x78` (the velocity's z) and `C+0x110`, `+0x114` (the
//!   spin) since the last update over its time (`0x604740`, the previous
//!   kept by `0x5FBBE0`; [`RideRates`]).
//! - **Effect 11, wheel slip**: gated on `C+0x46C`, which nothing in the
//!   car's class writes: every store at that offset in `.text` is another
//!   class's (`0x44BFA3`, a sound object; `0x591ED6`, `0x591F7C`, a matrix
//!   at `+0x440` where the car keeps its engine's speed). The PC never sends
//!   it, and neither does the port ([`CarFrame::wheel_slip`]).

/// The original's tick (`0x784268`): 4,000 a second.
pub const TICK_SECONDS: f32 = 0.000_25;
/// The ration (`0x572520`): an insertion within this many seconds of the
/// last keeps the effect's clock running (`0x79DD44`).
pub const RETRIGGER_SECONDS: f32 = 0.25;
/// The clock's most before the effect is barred (`0x79DD3C`).
pub const RATION_SECONDS: f32 = 10.0;
/// How long it is barred (`0x79DD40`).
pub const BARRED_SECONDS: f32 = 4.0;
/// The slots on a motor (`0x572390`).
pub const SLOTS: usize = 3;

/// The effects by their number, `0x5727B0`'s first argument.
pub const IMPACT: usize = 0;
pub const ROAD: usize = 1;
pub const RIDE: usize = 2;
pub const BOTTOM_OUT: usize = 3;
pub const GRATE_SLOW: usize = 4;
pub const GRATE_FAST: usize = 5;
pub const HEAT: usize = 6;
pub const MISSED_SHIFT: usize = 7;
pub const NITROUS: usize = 8;
pub const COUNTDOWN: usize = 9;
pub const SLIDE: usize = 10;
pub const WHEEL_SLIP: usize = 11;
pub const EFFECT_COUNT: usize = 12;

/// One effect's row of the table at `0x7FB7D8`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effect {
    /// `+0x0`: its ration slot, its own number in every row.
    pub ration: u32,
    /// `+0x4`: a signed byte; an effect only takes a slot of its priority
    /// or lower.
    pub priority: i8,
    /// `+0x5`.
    pub enabled: bool,
    /// `+0x8`: its curve's (seconds, level) keys.
    pub curve: &'static [(f32, f32)],
    /// `+0xC`: the value's span, and the scale's at its two ends.
    pub value: (f32, f32),
    pub scale: (f32, f32),
}

const HIT: &[(f32, f32)] = &[(0.0, 255.0), (0.05, 200.0), (0.07, 80.0), (0.8, 0.0)];
/// Effect 1's curve (`0x7FB778`, port 1's `0x7FB780` the same): its first
/// level is rewritten by every dispatch ([`ROAD_FIRST_LEVEL`]); 80 in the
/// image.
const ROAD_CURVE: &[(f32, f32)] = &[(0.0, 80.0), (0.05, 15.0), (0.1, 0.0)];
/// Effect 1's first level from its value (`0x5727B0`, the range's `+0x10`
/// and `+0x14`), not clamped.
pub const ROAD_FIRST_LEVEL: (f32, f32) = (25.0, 85.0);

/// The table (`0x7FB7D8`), rows 0 to 11; row 12 on is not an effect.
pub const EFFECTS: [Effect; EFFECT_COUNT] = [
    Effect {
        ration: 0,
        priority: 8,
        enabled: true,
        curve: HIT,
        value: (2.0, 11.0),
        scale: (0.3, 2.0),
    },
    Effect {
        ration: 1,
        priority: 6,
        enabled: true,
        curve: ROAD_CURVE,
        value: (0.001, 0.025),
        scale: (1.1, 1.5),
    },
    Effect {
        ration: 2,
        priority: 5,
        enabled: true,
        curve: &[(0.0, 70.0), (0.05, 15.0), (0.1, 0.0)],
        value: (9.0, 40.0),
        scale: (0.95, 1.5),
    },
    Effect {
        ration: 3,
        priority: 9,
        enabled: true,
        curve: HIT,
        value: (1.0, 3.0),
        scale: (1.0, 2.0),
    },
    Effect {
        ration: 4,
        priority: 5,
        enabled: false,
        curve: &[(0.0, 140.0), (0.07, 0.0)],
        value: (0.0, 1.0),
        scale: (0.3, 2.0),
    },
    Effect {
        ration: 5,
        priority: 5,
        enabled: false,
        curve: &[(0.0, 255.0), (0.05, 0.0), (0.07, 255.0), (0.15, 0.0)],
        value: (0.0, 1.0),
        scale: (0.3, 2.0),
    },
    Effect {
        ration: 6,
        priority: 5,
        enabled: true,
        curve: &[(0.0, 45.0), (0.25, 35.0)],
        value: (0.0, 1.0),
        scale: (1.5, 3.0),
    },
    Effect {
        ration: 7,
        priority: 7,
        enabled: true,
        curve: &[(0.0, 255.0), (0.075, 20.0), (0.2, 0.0)],
        value: (0.0, 1.0),
        scale: (0.3, 3.0),
    },
    Effect {
        ration: 8,
        priority: 10,
        enabled: true,
        curve: &[(0.0, 70.0), (1.0, 1.0)],
        value: (0.0, 1.0),
        scale: (1.0, 1.9),
    },
    Effect {
        ration: 9,
        priority: 7,
        enabled: true,
        curve: &[(0.0, 45.0), (0.01, 1.0)],
        value: (0.3, 0.9),
        scale: (1.2, 2.75),
    },
    Effect {
        ration: 10,
        priority: 6,
        enabled: true,
        curve: &[(0.0, 45.0), (0.01, 0.0)],
        value: (5.0, 15.0),
        scale: (2.0, 2.5),
    },
    Effect {
        ration: 11,
        priority: 6,
        enabled: true,
        curve: &[(0.0, 55.0), (0.01, 15.0), (0.05, 0.0)],
        value: (1.0, 10.0),
        scale: (1.15, 1.9),
    },
];

/// Effect 1's speed curve (`0x89E798`, built at `0x77ED40` from
/// `0x802444`): none at 5 km/h, all at 50, clamped (`0x576790`).
pub const ROAD_SPEED: [(f32, f32); 2] = [(1.388_889, 0.0), (13.888_889, 1.0)];
/// `0x784D28`: effects 3's and 11's four wheels averaged.
pub const QUARTER: f32 = 0.25;
/// `0x7FBFF0`: the heat over which effect 6 runs.
pub const HEAT_FLOOR: f32 = 0.6;
/// `0x7A1824`: under this forward speed the slip angle is 0 (`0x59FA10`).
pub const SLIP_MIN_SPEED: f32 = 1.0;
/// `0x5A9620`'s player shake: the impulse times the lesser of 1 and this
/// over the car's mass in tonnes (`0x7A1830`; the mass the car record's
/// `+0x110`).
pub const IMPACT_MASS: f32 = 1.3;
/// `0x7A1834`: the shake's factor when the other body is of type 1 (its
/// `+0x11`): a struck prop's body, which `0x5B1390` makes of its type 2
/// proxy (`0x5AD8F0`) through `0x86AF90` (`0x5B41B0`, `0x5B3240`'s
/// `0x5A9CE0(.., 1, ..)`). A car is type 0 (`0x5AEC20`) and the track's
/// polygons type 3 (`0x5AA0B0`), shaken by their impulse alone.
pub const PROP_SHAKE: f32 = 10.0;

/// `0x800BF8`: the ground's roughness's sixteen levels (`0x5D3CA0`).
pub const NOISE: [f32; 16] = [
    -0.5, -0.2, 0.5, 0.2, -0.4, -0.1, 0.2, 0.5, -0.2, -0.5, 0.4, -0.3, 0.3, 0.0, -0.2, 0.1,
];

/// `0x5D3CA0`'s level at a lattice corner: `(-5ab - 3(a+1)(b+1)) & 15`.
fn noise_level(a: i32, b: i32) -> f32 {
    let hash = a.wrapping_mul(b).wrapping_mul(-5).wrapping_sub(
        a.wrapping_add(1)
            .wrapping_mul(b.wrapping_add(1))
            .wrapping_mul(3),
    );
    NOISE[(hash & 0xF) as usize]
}

/// `0x5D3CA0`: the ground's roughness at the world's `(x, y)`, metres: the
/// levels at the lattice of `rate` per metre (the surface's `+0x18`)
/// blended over the cell, times its `amplitude` (`+0x1C`, 0 on the road;
/// `car_surface`'s `shake_rate` and `shake`).
pub fn road_noise(x: f32, y: f32, rate: f32, amplitude: f32) -> f32 {
    let (fx, fy) = ((rate * x).floor(), (rate * y).floor());
    let (u, v) = (rate * x - fx, rate * y - fy);
    let (a, b) = (fx as i32, fy as i32);
    (noise_level(a, b) * (1.0 - u) * (1.0 - v)
        + noise_level(a + 1, b) * (1.0 - v) * u
        + noise_level(a, b + 1) * (1.0 - u) * v
        + noise_level(a + 1, b + 1) * v * u)
        * amplitude
}

/// Effect 2's measure (`0x604740`, once a frame from `0x609CE0` at the
/// frame's time): the body's vertical acceleration and its angular
/// acceleration about the world's x and y, from the change since the last
/// update over its time; held when no time passed. The first update after
/// [`RideRates::reset`] only takes the values (ours: the port's resets and
/// shop visits are not the original's frames).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RideRates {
    /// The velocity's z, m/s, and the spin about x and y, rad/s, as last
    /// read; `None` until the first update.
    before: Option<[f32; 3]>,
    /// `|C+0x88| + |(C+0x120, C+0x124)|`.
    measure: f32,
}

impl RideRates {
    /// One update of `dt` seconds with the body's vertical velocity and
    /// its spin about x and y now; the measure.
    pub fn update(&mut self, vertical: f32, spin: [f32; 2], dt: f32) -> f32 {
        if dt > 0.0 {
            let now = [vertical, spin[0], spin[1]];
            if let Some(before) = self.before {
                let rate = |k: usize| (now[k] - before[k]) / dt;
                self.measure = rate(0).abs() + rate(1).hypot(rate(2));
            }
            self.before = Some(now);
        }
        self.measure
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// A slot on the motor (`0x572390`'s object: curve `+0x0`, time `+0xC`,
/// scale `+0x18`, priority `+0x24`, three of each).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    effect: Option<usize>,
    time: f32,
    scale: f32,
    priority: i8,
}

impl Default for Slot {
    /// `0x572340`: everything 0, the priority too.
    fn default() -> Self {
        Self {
            effect: None,
            time: 0.0,
            scale: 0.0,
            priority: 0,
        }
    }
}

/// `0x5722A0`: a curve at `t`, 0 outside its first key to its last
/// (excluded), linear between.
pub fn curve_at(keys: &[(f32, f32)], t: f32) -> f32 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return 0.0;
    };
    if !(t >= first.0) || !(t < last.0) {
        return 0.0;
    }
    let after = keys.iter().position(|key| t < key.0).unwrap_or(keys.len());
    let at = after.saturating_sub(1);
    match keys.get(at + 1) {
        Some(next) => {
            let key = keys[at];
            (next.1 - key.1) / (next.0 - key.0) * (t - key.0) + key.1
        }
        None => keys[at].1,
    }
}

/// `0x576790`: a two-key curve at `x`, flat past both ends.
pub fn clamped_curve(keys: &[(f32, f32); 2], x: f32) -> f32 {
    let [(x0, y0), (x1, y1)] = *keys;
    if x <= x0 {
        y0
    } else if x >= x1 {
        y1
    } else {
        (y1 - y0) / (x1 - x0) * (x - x0) + y0
    }
}

/// One frame of the player's car as `0x5F6350` reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarFrame {
    /// Player > Feedback (`0x83AA68`): every effect below is sent only with
    /// it on.
    pub feedback: bool,
    /// `C+0x424`.
    pub wheels_down: usize,
    /// `C+0x430`, m/s; and the speed along the heading (`C+0x42C`).
    pub speed: f32,
    pub forward_speed: f32,
    /// The body's slip angle, radians (`0x59FA10`'s `0x591D90`).
    pub slip_angle: f32,
    /// Effect 2's `|C+0x88| + |(C+0x120, C+0x124)|` ([`RideRates`]).
    pub ride: Option<f32>,
    /// Effect 1's four wheels' `C+0x360` summed: each wheel down its
    /// ground's roughness ([`road_noise`]), metres.
    pub road: Option<f32>,
    /// Effect 11's four wheels' slips (`C+0x3B4 + 8i`), their lengths
    /// summed, when its gate `C+0x46C` holds: the gate is never set in the
    /// original (the module's head), so `None` is the original's.
    pub wheel_slip: Option<f32>,
    /// The four wheels' full-bump impulses this frame, summed (`C+0x370` to
    /// `+0x37C`, `vita_vehicle`'s `bottom_shock`).
    pub bottom_out: f32,
    /// The car driven by its physics (`C+0x28` 1): the transmission's and
    /// the engine's reads below are 0 otherwise.
    pub physics: bool,
    /// A missed shift showing (`T+0x5C > 0`, `T = *(*(car+0x34)+0x4C)`).
    pub missed_shift: bool,
    /// The engine's heat (`*(*(car+0x34)+0x48)+0x8C`), the drag's bar.
    pub heat: f32,
    /// The race at its countdown (`*0x890118` 3).
    pub countdown: bool,
    /// `C+0x440` over the car's limiter (`*(car+0x20)+0x1F8`, the record's
    /// third engine speed, `+0x308`).
    pub rpm: f32,
    pub limiter_rpm: f32,
    /// The player's race over in a race: its result set (`C+0x1C`'s
    /// `+0x10`) with the race kind (`0x89E7B0`) not 0. `0x5F6350` returns
    /// before any of the above, so the finish, a knock-out or a drag's
    /// failure leaves the motors to what is already playing.
    pub finished: bool,
}

/// The motor's mix and the effects' ration, one port's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rumble {
    slots: [Slot; SLOTS],
    /// `+0x28`, `+0x2C`: the level now and before.
    level: i32,
    /// Effect 1's curve's first level ([`ROAD_FIRST_LEVEL`]).
    road_first: f32,
    /// `0x864728`: each effect's ration clock, seconds; below 0 barred.
    ration: [f32; EFFECT_COUNT],
    /// `0x8651B0`: the tick of its last insertion, none cleared.
    inserted: [Option<u32>; EFFECT_COUNT],
    /// `0x8651AC`: the ticks.
    now: u32,
    /// The ticks' fraction carried.
    carry: f32,
}

impl Default for Rumble {
    fn default() -> Self {
        Self {
            slots: [Slot::default(); SLOTS],
            level: 0,
            road_first: ROAD_CURVE[0].1,
            ration: [0.0; EFFECT_COUNT],
            inserted: [None; EFFECT_COUNT],
            now: 0,
            carry: 0.0,
        }
    }
}

impl Rumble {
    pub fn new() -> Self {
        Self::default()
    }

    /// The level now, 0 to 255.
    pub fn level(&self) -> u8 {
        self.level.clamp(0, 255) as u8
    }

    /// An effect's curve, effect 1's with its first level as last set.
    fn level_at(&self, effect: usize, t: f32) -> f32 {
        if effect == ROAD {
            let mut keys = [(0.0, 0.0); 3];
            keys.copy_from_slice(ROAD_CURVE);
            keys[0].1 = self.road_first;
            curve_at(&keys, t)
        } else {
            curve_at(EFFECTS[effect].curve, t)
        }
    }

    /// `0x5727B0` then `0x5726D0`: an effect's value, taken into a slot
    /// when it is on, its value at least its span's start and its ration
    /// not barred; the span's end caps it. Whether it took a slot. The
    /// world's state gates (`0x8654A4`, `*0x8900D8`) are the caller's.
    pub fn trigger(&mut self, effect: usize, value: f32) -> bool {
        let Some(row) = EFFECTS.get(effect) else {
            return false;
        };
        let (low, high) = row.value;
        if effect == ROAD {
            let (first, last) = ROAD_FIRST_LEVEL;
            self.road_first = (value - low) / (high - low) * (last - first) + first;
        }
        // NaN passes the original's compare; ours stops it.
        if !row.enabled || !(value >= low) || self.ration[row.ration as usize] < 0.0 {
            return false;
        }
        let value = if value > high { high } else { value };
        let (scale_low, scale_high) = row.scale;
        let scale = (value - low) / (high - low) * (scale_high - scale_low) + scale_low;
        let taken = self.insert(effect, scale, row.priority);
        if taken {
            self.inserted[row.ration as usize] = Some(self.now);
        }
        taken
    }

    /// `0x572390`: the slot an effect takes, if any.
    fn insert(&mut self, effect: usize, scale: f32, priority: i8) -> bool {
        let mut chosen: Option<usize> = None;
        for index in 0..SLOTS {
            let slot = self.slots[index];
            if slot.priority > priority {
                continue;
            }
            let Some(playing) = slot.effect else {
                chosen = Some(index);
                break;
            };
            if let Some(best) = chosen {
                let held = self.slots[best];
                if slot.priority > held.priority {
                    continue;
                }
                if slot.priority == held.priority {
                    let held_level = match held.effect {
                        Some(effect) => (self.level_at(effect, held.time) * held.scale) as i32,
                        None => 0,
                    };
                    let level = (self.level_at(playing, slot.time) * slot.scale) as i32;
                    if level > held_level {
                        continue;
                    }
                }
            }
            if slot.priority < priority || slot.scale < scale {
                chosen = Some(index);
            }
        }
        let Some(index) = chosen else {
            return false;
        };
        self.slots[index] = Slot {
            effect: Some(effect),
            time: 0.0,
            scale,
            priority,
        };
        true
    }

    /// `0x572610` for one port: the slots run on `dt` seconds (`0x572470`),
    /// the level the strongest's; then the rations (`0x572520`). The level
    /// when it changed, for the motors.
    pub fn update(&mut self, dt: f32) -> Option<u8> {
        let before = self.level;
        let mut level = 0i32;
        for index in 0..SLOTS {
            let slot = self.slots[index];
            let Some(effect) = slot.effect else {
                continue;
            };
            let keys = EFFECTS[effect].curve;
            let (first, last) = (keys[0].0, keys[keys.len() - 1].0);
            if !(slot.time >= first) || !(slot.time < last) {
                self.slots[index].effect = None;
                self.slots[index].priority = -1;
                continue;
            }
            level = level.max((self.level_at(effect, slot.time) * slot.scale) as i32);
            self.slots[index].time = dt / slot.scale + slot.time;
        }
        self.level = level.clamp(0, 255);
        self.ration(dt);
        (self.level != before).then_some(self.level as u8)
    }

    /// `0x572520`: each effect's ration clock on `dt`.
    fn ration(&mut self, dt: f32) {
        let ticks = dt / TICK_SECONDS + self.carry;
        let whole = ticks.floor().max(0.0);
        self.carry = ticks - whole;
        self.now = self.now.wrapping_add(whole as u32);
        for index in 0..EFFECT_COUNT {
            let clock = self.ration[index];
            if clock < 0.0 {
                let next = dt + clock;
                self.ration[index] = if next > 0.0 { 0.0 } else { next };
                self.inserted[index] = None;
                continue;
            }
            let recent = self.inserted[index].is_some_and(|tick| {
                (self.now.wrapping_sub(tick) as i32) as f32 * TICK_SECONDS < RETRIGGER_SECONDS
            });
            if recent {
                let next = dt + clock;
                self.ration[index] = if next >= RATION_SECONDS {
                    -BARRED_SECONDS
                } else {
                    next
                };
            } else {
                let next = clock - dt;
                self.ration[index] = if next >= 0.0 { next } else { 0.0 };
                self.inserted[index] = None;
            }
        }
    }

    /// Every slot emptied, for leaving the game or a controller let go;
    /// the level 0 at once.
    pub fn stop(&mut self) {
        self.slots = [Slot::default(); SLOTS];
        self.level = 0;
    }

    /// `0x5F6350`: the player's car's effects for a frame, in its order.
    pub fn car_frame(&mut self, car: &CarFrame) {
        if !car.feedback || car.finished {
            return;
        }
        if car.wheels_down == 4 {
            if let Some(ride) = car.ride {
                self.trigger(RIDE, ride);
            }
            let slip = if car.forward_speed >= SLIP_MIN_SPEED {
                car.slip_angle
            } else {
                0.0
            };
            self.trigger(SLIDE, (slip.abs() * car.speed).abs());
            if let Some(slip) = car.wheel_slip {
                self.trigger(WHEEL_SLIP, (slip * QUARTER).abs());
            }
        }
        if let Some(road) = car.road {
            self.trigger(ROAD, clamped_curve(&ROAD_SPEED, car.speed) * road);
        }
        self.trigger(BOTTOM_OUT, car.bottom_out * QUARTER);
        // Effects 4 and 5, the wheels onto the metal grate (surface 25)
        // under 5 m/s and over 13, are off in the table.
        if car.physics && car.missed_shift {
            self.trigger(MISSED_SHIFT, 1.0);
        } else {
            let heat = if car.physics && car.heat > 0.0 {
                car.heat.min(1.0)
            } else {
                0.0
            };
            if heat > HEAT_FLOOR {
                self.trigger(HEAT, (heat - HEAT_FLOOR) / (1.0 - HEAT_FLOOR));
            }
        }
        if car.countdown && car.limiter_rpm > 0.0 {
            self.trigger(COUNTDOWN, car.rpm / car.limiter_rpm);
        }
    }

    /// `0x5A9620`: a contact's impulse to the player's car, tonne metres a
    /// second, shaken by the lesser of 1 and 1.3 over its mass in tonnes;
    /// with Feedback on.
    pub fn impact(&mut self, feedback: bool, impulse: f32, mass_tonnes: f32) {
        if feedback && mass_tonnes > 0.0 {
            self.trigger(IMPACT, impulse * (IMPACT_MASS / mass_tonnes).min(1.0));
        }
    }

    /// `0x5A9620` against a prop (the other body's type 1): the impulse the
    /// car took, tonne metres a second, shaken as [`Rumble::impact`] and
    /// then by [`PROP_SHAKE`].
    pub fn impact_prop(&mut self, feedback: bool, impulse: f32, mass_tonnes: f32) {
        self.impact(feedback, impulse * PROP_SHAKE, mass_tonnes);
    }

    /// `0x6034B6`: the nitrous button engaged the bottle; with Feedback on.
    pub fn nitrous(&mut self, feedback: bool) {
        if feedback {
            self.trigger(NITROUS, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    /// `0x5722A0`: 0 before the first key and from the last on, linear
    /// between.
    #[test]
    fn a_curve_reads_between_its_keys() {
        assert_eq!(curve_at(HIT, -0.01), 0.0);
        assert_eq!(curve_at(HIT, 0.0), 255.0);
        assert!((curve_at(HIT, 0.025) - 227.5).abs() < 1e-3);
        assert!((curve_at(HIT, 0.06) - 140.0).abs() < 1e-3);
        assert_eq!(curve_at(HIT, 0.8), 0.0);
        assert_eq!(clamped_curve(&ROAD_SPEED, 0.0), 0.0);
        assert!((clamped_curve(&ROAD_SPEED, 7.638_889) - 0.5).abs() < 1e-4);
        assert_eq!(clamped_curve(&ROAD_SPEED, 40.0), 1.0);
    }

    /// The table's facts the mix rests on: twelve rows numbered by their
    /// ration slot, 4 and 5 off, every curve starting at 0 seconds.
    #[test]
    fn the_table_is_the_originals() {
        for (index, row) in EFFECTS.iter().enumerate() {
            assert_eq!(row.ration as usize, index);
            assert_eq!(row.curve[0].0, 0.0);
            assert!(row.value.1 > row.value.0);
        }
        let off: Vec<usize> = (0..EFFECT_COUNT).filter(|&e| !EFFECTS[e].enabled).collect();
        assert_eq!(off, vec![GRATE_SLOW, GRATE_FAST]);
        assert_eq!(EFFECTS[NITROUS].priority, 10);
    }

    /// A hard hit: value 11 (the span's end) scales 2, so 255 x 2 caps at
    /// 255 and the hit lasts 0.8 x 2 seconds; the level is reported only as
    /// it changes, and 0 at the end.
    #[test]
    fn an_impact_rises_then_dies_away() {
        let mut rumble = Rumble::new();
        rumble.impact(true, 20.0, 1.3);
        assert_eq!(rumble.update(FRAME), Some(255));
        let mut last = 255u8;
        let mut seconds = FRAME;
        let mut reported = 0;
        while seconds < 2.0 {
            if let Some(level) = rumble.update(FRAME) {
                assert!(level <= last);
                last = level;
                reported += 1;
            }
            seconds += FRAME;
        }
        assert_eq!(rumble.level(), 0);
        assert!(reported > 10);
        // Under the span's start nothing; Feedback off nothing.
        let mut quiet = Rumble::new();
        quiet.impact(true, 1.9, 1.0);
        quiet.impact(false, 20.0, 1.0);
        quiet.nitrous(false);
        assert_eq!(quiet.update(FRAME), None);
        // A heavy car's impulse shakes less: 13 t-m/s on 2.6 t is 6.5.
        let mut heavy = Rumble::new();
        heavy.impact(true, 13.0, 2.6);
        let scale = (6.5 - 2.0) / 9.0 * (2.0 - 0.3) + 0.3;
        assert_eq!(heavy.update(FRAME), Some((255.0 * scale) as u8));
    }

    /// `0x572390`: three slots; a fourth effect of a priority no higher
    /// than all three finds none, one that outranks a slot takes the
    /// lowest it outranks.
    #[test]
    fn the_slots_go_by_priority() {
        let mut rumble = Rumble::new();
        assert!(rumble.trigger(SLIDE, 10.0));
        assert!(rumble.trigger(SLIDE, 10.0));
        assert!(rumble.trigger(SLIDE, 10.0));
        // Equal priority and no stronger: refused.
        assert!(!rumble.trigger(SLIDE, 10.0));
        // Equal priority, a larger scale: it replaces one.
        assert!(rumble.trigger(SLIDE, 15.0));
        // Higher priority: in.
        assert!(rumble.trigger(NITROUS, 1.0));
        assert_eq!(
            rumble
                .slots
                .iter()
                .filter(|s| s.effect == Some(NITROUS))
                .count(),
            1
        );
        // Lower priority than every slot: out.
        assert!(!rumble.trigger(HEAT, 1.0));
        // The nitrous's 70 x 1.9 is the strongest.
        assert_eq!(rumble.update(FRAME), Some(133));
    }

    /// `0x572520`: an effect that takes a slot every frame runs ten
    /// seconds, then is barred four; left alone it plays again. The clock
    /// runs on insertions, not tries: a long curve filling all three slots
    /// is refused at equal strength and never rationed, a slide's
    /// hundredth of a second ends each frame and is taken again.
    #[test]
    fn a_held_effect_is_rationed() {
        let mut rumble = Rumble::new();
        let mut seconds = 0.0f32;
        let mut first_refusal = None;
        while seconds < 20.0 {
            let took = rumble.trigger(SLIDE, 10.0);
            if !took && first_refusal.is_none() {
                assert!(rumble.ration[SLIDE] < 0.0);
                first_refusal = Some(seconds);
            }
            rumble.update(FRAME);
            seconds += FRAME;
            if first_refusal.is_some_and(|at| seconds > at + 1.0) {
                break;
            }
        }
        let at = first_refusal.expect("barred");
        assert!((9.9..10.1).contains(&at), "{at}");
        assert!(rumble.ration[SLIDE] < -2.5);
        // Four seconds on it plays again.
        for _ in 0..(4.0 / FRAME) as usize {
            rumble.update(FRAME);
        }
        assert_eq!(rumble.ration[SLIDE], 0.0);
        assert!(rumble.trigger(SLIDE, 10.0));
        // A hit's 1.6 seconds at the same strength: three slots, then
        // refused, and its clock never runs out.
        let mut held = Rumble::new();
        for _ in 0..(20.0 / FRAME) as usize {
            held.trigger(BOTTOM_OUT, 3.0);
            held.update(FRAME);
            assert!(held.ration[BOTTOM_OUT] >= 0.0);
        }
    }

    /// `0x5F6350`'s order and gates: the slide only with four wheels down
    /// and moving forward, heat over 0.6, the countdown's revs, the
    /// untraced inputs never fired, nothing with Feedback off.
    #[test]
    fn a_car_frame_sends_what_the_original_does() {
        let car = CarFrame {
            feedback: true,
            wheels_down: 4,
            speed: 30.0,
            forward_speed: 29.0,
            slip_angle: 0.4,
            physics: true,
            heat: 0.9,
            ..CarFrame::default()
        };
        let mut rumble = Rumble::new();
        rumble.car_frame(&car);
        let playing: Vec<Option<usize>> = rumble.slots.iter().map(|s| s.effect).collect();
        assert_eq!(playing, vec![Some(SLIDE), Some(HEAT), None]);
        // Three wheels down: no slide; heat at 0.6: none.
        let mut rumble = Rumble::new();
        rumble.car_frame(&CarFrame {
            wheels_down: 3,
            heat: 0.6,
            ..car
        });
        assert_eq!(rumble.update(FRAME), None);
        // A missed shift takes the heat's place.
        let mut rumble = Rumble::new();
        rumble.car_frame(&CarFrame {
            missed_shift: true,
            wheels_down: 0,
            ..car
        });
        assert_eq!(rumble.slots[0].effect, Some(MISSED_SHIFT));
        assert_eq!(rumble.slots[1].effect, None);
        // The countdown's revs at 90% of the limiter.
        let mut rumble = Rumble::new();
        rumble.car_frame(&CarFrame {
            feedback: true,
            countdown: true,
            rpm: 7_200.0,
            limiter_rpm: 8_000.0,
            ..CarFrame::default()
        });
        assert_eq!(rumble.slots[0].effect, Some(COUNTDOWN));
        assert_eq!(rumble.update(FRAME), Some((45.0 * 2.75) as u8));
        // Feedback off: nothing at all.
        let mut rumble = Rumble::new();
        rumble.car_frame(&CarFrame {
            feedback: false,
            ..car
        });
        assert_eq!(rumble.slots, [Slot::default(); SLOTS]);
        // The race over for the player (`0x5F6350`'s return): nothing.
        let mut rumble = Rumble::new();
        rumble.car_frame(&CarFrame {
            finished: true,
            ..car
        });
        assert_eq!(rumble.slots, [Slot::default(); SLOTS]);
    }

    /// `0x5D3CA0` by hand: at a lattice corner its level, at a cell's middle
    /// the four corners' mean, below zero the cell below (floor, not
    /// truncation), the amplitude scaling it and the rate the lattice.
    #[test]
    fn the_roads_roughness_is_the_originals_noise() {
        // (0, 0): (-0 - 3) & 15 = 13, level 0.0; (1, 0) and (0, 1): -6 & 15
        // = 10, 0.4; (1, 1): -17 & 15 = 15, 0.1.
        assert_eq!(road_noise(0.0, 0.0, 1.0, 1.0), 0.0);
        assert!((road_noise(1.0, 0.0, 1.0, 1.0) - 0.4).abs() < 1e-6);
        assert!((road_noise(0.5, 0.5, 1.0, 1.0) - 0.225).abs() < 1e-6);
        assert!((road_noise(0.5, 0.5, 1.0, 0.05) - 0.011_25).abs() < 1e-7);
        // Half the rate: (1, 1) m is the same cell's middle.
        assert!((road_noise(1.0, 1.0, 0.5, 1.0) - 0.225).abs() < 1e-6);
        // (-1, 0): 5 & 15... (-5*-1*0 - 3*0*1) = 0, level -0.5; x = -0.25
        // lies three quarters across from it to (0, 0)'s 0.0.
        assert!((road_noise(-1.0, 0.0, 1.0, 1.0) + 0.5).abs() < 1e-6);
        assert!((road_noise(-0.25, 0.0, 1.0, 1.0) + 0.125).abs() < 1e-6);
        // The road's amplitude is 0: nothing.
        assert_eq!(road_noise(12.3, -4.5, 1.0, 0.0), 0.0);
    }

    /// `0x604740`: the change over the update's time, held over a pause,
    /// nothing from the first update after a reset; a bump's measure fires
    /// effect 2.
    #[test]
    fn the_ride_is_the_bodys_accelerations() {
        let mut ride = RideRates::default();
        assert_eq!(ride.update(0.0, [0.0, 0.0], 0.1), 0.0);
        // 1 m/s up and a spin of (0.3, 0.4) in a tenth of a second: 10 m/s²
        // and 5 rad/s².
        let measure = ride.update(1.0, [0.3, 0.4], 0.1);
        assert!((measure - 15.0).abs() < 1e-4, "{measure}");
        assert_eq!(ride.update(5.0, [9.0, 9.0], 0.0), measure);
        assert!(ride.update(1.0, [0.3, 0.4], 0.1).abs() < 1e-4);
        ride.reset();
        assert_eq!(ride.update(7.0, [1.0, 1.0], 0.1), 0.0);
        assert!((ride.update(8.0, [1.3, 1.4], 0.1) - 15.0).abs() < 1e-4);
        let mut rumble = Rumble::new();
        rumble.car_frame(&CarFrame {
            feedback: true,
            wheels_down: 4,
            ride: Some(15.0),
            ..CarFrame::default()
        });
        assert_eq!(rumble.slots[0].effect, Some(RIDE));
        // Under its span's 9: none.
        let mut quiet = Rumble::new();
        quiet.car_frame(&CarFrame {
            feedback: true,
            wheels_down: 4,
            ride: Some(8.0),
            ..CarFrame::default()
        });
        assert_eq!(quiet.slots[0].effect, None);
    }

    /// Effect 11 sits inside `0x5F6350`'s four-wheels-down block, as the
    /// ride and the slide do.
    #[test]
    fn wheel_slip_needs_four_wheels_down() {
        let frame = |wheels_down| CarFrame {
            feedback: true,
            wheels_down,
            wheel_slip: Some(40.0),
            ..CarFrame::default()
        };
        let mut air = Rumble::new();
        air.car_frame(&frame(3));
        assert!(air.slots.iter().all(|slot| slot.effect != Some(WHEEL_SLIP)));
        let mut down = Rumble::new();
        down.car_frame(&frame(4));
        assert_eq!(
            down.slots
                .iter()
                .any(|slot| slot.effect == Some(WHEEL_SLIP)),
            EFFECTS[WHEEL_SLIP].enabled
        );
    }

    /// A prop's hit (`0x5A9620`, the other body's type 1): ten times the
    /// impulse a car or a wall would give, so a lamp post's 0.5 tonne
    /// metres a second shakes as a wall's 5.
    #[test]
    fn a_props_hit_is_ten_times_its_impulse() {
        let mut prop = Rumble::new();
        prop.impact_prop(true, 0.5, 1.3);
        let mut wall = Rumble::new();
        wall.impact(true, 5.0, 1.3);
        assert_eq!(prop.slots[0], wall.slots[0]);
        let mut small = Rumble::new();
        small.impact_prop(true, 0.19, 1.3);
        assert_eq!(small.slots[0].effect, None);
        small.impact_prop(false, 5.0, 1.3);
        assert_eq!(small.slots[0].effect, None);
    }

    /// Effect 1's dispatch rewrites its curve's first level from the value
    /// before any gate, as `0x5727B0` does, so a slot already playing it
    /// changes with it.
    #[test]
    fn the_roads_first_level_follows_its_value() {
        let mut rumble = Rumble::new();
        assert!(rumble.trigger(ROAD, 0.025));
        assert_eq!(rumble.road_first, 85.0);
        assert_eq!(rumble.update(FRAME), Some((85.0f32 * 1.5) as u8));
        // A value under its span takes no slot but still sets the level.
        assert!(!rumble.trigger(ROAD, 0.0));
        assert!(rumble.road_first < 25.0);
        rumble.stop();
        assert_eq!(rumble.level(), 0);
    }
}
