//! The grip `0x5B6300` puts on each wheel every frame, on top of the
//! multiplier `0x5A4D80` has just written (`wheel + 0x180`, the `w180` the
//! friction circle and the sliding friction both take,
//! `tools/research-run43/PHYSICS.md` section 6): a drag's rated change, and
//! the squirm of a wheelspin at low speed. Addresses are virtual addresses
//! in `SPEED2.EXE`, logic and compiled constants;
//! read for a question on a race start's traction
//! (item 152, run 0287's mark at record 167), research in
//! `tools/research-start-traction/`.
//!
//! **The class's factor** `k` (`0x7FC2A8 + 0x144 layout + 4 class`, the
//! first four floats of the drive's parameter row, the row whose `+0x10` is
//! neutral's launch scale): by the drive layout (front, all, rear, as
//! `car_tyre::drive_layout`) and the car's performance class (`T+0xF0`,
//! `0x5B6139`; 0 the fastest, a stock car's 3).
//!
//! **A rated change** (`0x5B63D5..0x5B64B8`, every car, every mode): while
//! the driveline's quality (`T+0x68`, written only by a drag's rated change
//! up, `0x5A1700`) is positive, every wheel's grip is times
//! `1 + min(1, q / k)`. The quality lives from the request until half a
//! second into the clutch's lock (`0x5A1400`), so a drag's good launch out
//! of neutral (0.85) grips 1.85 to 2 times for that while on a rear- or
//! front-driven car and 1.2 times on an all-wheel-driven one.
//!
//! **The squirm** (`0x5B64C8..0x5B697F`). Its gate: the car's controller
//! kind (`vehicle + 0x24`) 1, 2 or 3, never traffic's; not in its reset
//! ghost window (`0x5EBFA0`); rolling forward (`vehicle + 0x42C` over 0);
//! not the alternate mode (`0x89E7E2`, `0x890100`, `0x890110`: Quick Race's
//! kind 11, which has no menu row, and the debug race setup, so no retail
//! race; `human_pedals`). Shut, none of the squirm runs and its state is
//! kept.
//!
//! - *Start*, with none running (`state + 0x42C` 0), the race at its stage
//!   4 (`*0x890118`: racing, or free roam) and the car under 15 mph
//!   (`0x7FC114`, `state + 0x3EC` x 2.237): each wheel's
//!   `x = min(s, s N / 3)`, `s` its slip (`+0x118`, `R w - v`, m/s), `N` its
//!   load (`+0x164`, kN; `0x7FC110`); the largest over 0.5 (`0x784260`, the
//!   first wheel on a tie) starts one. Its factor `V = c(x) / k`
//!   (`state + 0x434`), `c` the curve `0x7FC924` (six points at
//!   `0x7FC0CC`); its count (`+0x42C`) `trunc((1.5 - c) 6 + (i & 1))`
//!   (`0x785110`, `0x7FC11C`), `i` that wheel, 3 to 6; the half-second clock
//!   (`+0x430`) 0.5 (`0x7FC118`), the calm clock (`+0x438`) 0.
//! - *Running*: a body slip past 0.3 rad (`0x7FC108`; none under 1 m/s)
//!   ends it. Else while any wheel slips 2.5 m/s or more (`0x7FC104`) the
//!   calm clock is 0 and the half-second clock runs down, a count gone each
//!   time it passes under 0, when it is 0.5 again; with no wheel at 2.5 the
//!   calm clock runs up, and past 1 s (`0x7FC10C`) it ends.
//! - *Applied*, while the count is not 0: every wheel's grip times 1.0
//!   (`0x7FC100`) and then `1 - (1 - V) f`, `f` 0.35 (`0x7FC0FC`) on wheels
//!   0 and 3 and 0.65 on wheels 1 and 2 while the count is even, the other
//!   way round while it is odd: the diagonals trade every half second of
//!   wheelspin.
//!
//! What it does by class: a stock rear-driven car (`k` 1) has `V` at most
//! 1, a little less grip on its diagonals in turn, a wiggle; a class 0 one
//! (`k` 0.6) has `V` up to 1.67, up to 23% and 43% more grip (inferred:
//! what holds an upgraded car's launch); class 2 (0.85) is near even; an
//! all-wheel-driven car (`k` 4 to 5) has `V` about 0.2, half its grip on one
//! diagonal at a time.
//!
//! **Ours**: run per vehicle step (1/120 s) where the original's runs per
//! frame; the slip and load the last step's; the speed the body's, as the
//! port's line lock takes `state + 0x3EC`; a class past 3 held to 3; the
//! class the shop's rating (`car_ratings`), where the original rates it
//! for the mode (`0x5B4FC0`'s first argument).

/// `0x7FC2A8 + 0x144 layout + 4 class`: the class's factor, front-, all-
/// and rear-wheel drive, classes 0 to 3.
pub const CLASS_FACTOR: [[f32; 4]; 3] = [
    [0.55, 0.7, 0.85, 1.0],
    [5.0, 4.6, 4.3, 4.0],
    [0.6, 0.7, 0.85, 1.0],
];

/// `0x7FC924`, six points at `0x7FC0CC`: the squirm's curve on the
/// largest wheel's slip, m/s.
pub const SLIP_CURVE: [(f32, f32); 6] = [
    (0.0, 1.0),
    (5.0, 0.8),
    (9.0, 0.9),
    (12.6, 0.833),
    (17.1, 0.72),
    (25.0, 0.65),
];

/// `0x7FC114`: the squirm starts under this, mph.
pub const START_MPH: f32 = 15.0;
/// `0x78426C`: m/s to mph.
pub const MPH_PER_MS: f32 = 2.237;
/// `0x7FC110`: the load, kN, over which a wheel's slip counts whole.
pub const LOAD_SCALE: f32 = 3.0;
/// `0x784260`: the slip that starts a squirm.
pub const START_SLIP: f32 = 0.5;
/// `0x785110`, `0x7FC11C`: the count's base and scale.
pub const COUNT_BASE: f32 = 1.5;
pub const COUNT_SCALE: i32 = 6;
/// `0x7FC118`: the half-second clock.
pub const HALF: f32 = 0.5;
/// `0x7FC104`: a wheel slipping this much, m/s, keeps the squirm counting.
pub const SPIN_SLIP: f32 = 2.5;
/// `0x7FC108`: a body slip past this, rad, ends it.
pub const BODY_SLIP: f32 = 0.3;
/// `0x7FC10C`: seconds without a wheel at [`SPIN_SLIP`] that end it.
pub const CALM: f32 = 1.0;
/// `0x7FC100`: the grip's first factor while it runs.
pub const BASE: f32 = 1.0;
/// `0x7FC0FC`: the share of `1 - V` a diagonal takes in its half second.
pub const SHARE: f32 = 0.35;

/// The class's factor `k` (`0x7FC2A8`); `layout` as
/// `car_tyre::drive_layout`, `class` the car's `T+0xF0`.
pub fn class_factor(layout: usize, class: u8) -> f32 {
    CLASS_FACTOR[layout.min(2)][usize::from(class.min(3))]
}

/// `0x5B63D5..0x5B64B8`: every wheel's grip factor while the driveline's
/// quality `quality` (`T+0x68`) is positive, else 1.
pub fn shift_grip(quality: f32, layout: usize, class: u8) -> f32 {
    if quality.is_nan() || quality <= 0.0 {
        return 1.0;
    }
    let gain = 1.0 / f64::from(class_factor(layout, class)) * f64::from(quality);
    (gain.min(1.0) + 1.0) as f32
}

/// `0x40C840` over [`SLIP_CURVE`]: the ends held, linear between, the
/// share stored as an `f32` (`0x576740`'s argument).
pub fn slip_curve(x: f32) -> f32 {
    let points = &SLIP_CURVE;
    if x <= points[0].0 {
        return points[0].1;
    }
    let last = points[points.len() - 1];
    if x >= last.0 {
        return last.1;
    }
    for pair in points.windows(2) {
        let ((a, b), (d, e)) = (pair[0], pair[1]);
        if a <= x && x < d {
            let t = ((f64::from(x) - f64::from(a)) / (f64::from(d) - f64::from(a))) as f32;
            return (f64::from(t) * f64::from(e) + (1.0 - f64::from(t)) * f64::from(b)) as f32;
        }
    }
    last.1
}

/// A wheel's share of its slip (`0x5B6639..0x5B6649`): `min(s, s N / 3)`,
/// the product stored as an `f32`; `load` in kN.
pub fn counted_slip(slip: f32, load: f32) -> f32 {
    let third = (1.0f64 / f64::from(LOAD_SCALE)) as f32;
    let product = (f64::from(load) * f64::from(third) * f64::from(slip)) as f32;
    if slip < product {
        slip
    } else {
        product
    }
}

/// The squirm's state (`state + 0x42C..0x438`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Squirm {
    /// `+0x42C`: the half seconds left, 0 when none runs.
    pub count: i32,
    /// `+0x430`: the half-second clock.
    pub clock: f32,
    /// `+0x434`: `V`.
    pub factor: f32,
    /// `+0x438`: the calm clock.
    pub calm: f32,
}

/// One frame's reading for the squirm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// The gate: a human's or a racer's car, out of its reset ghost
    /// window, rolling forward, not the alternate mode.
    pub gate: bool,
    /// The race at its stage 4, racing or free roam.
    pub racing: bool,
    /// The car's speed, m/s (`state + 0x3EC`).
    pub speed: f32,
    /// The body's slip angle, rad, 0 under 1 m/s (`0x591D90`).
    pub body_slip: f32,
    /// Each wheel's slip `R w - v`, m/s (`+0x118`).
    pub slip: [f32; 4],
    /// Each wheel's load, kN (`+0x164`).
    pub load: [f32; 4],
    pub layout: usize,
    pub class: u8,
    pub dt: f32,
}

/// A squirm's start, for the run log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub wheel: usize,
    /// The wheel's counted slip, m/s.
    pub slip: f32,
    pub curve: f32,
    pub factor: f32,
    pub count: i32,
    pub speed: f32,
}

impl Squirm {
    /// One frame (`0x5B64C8..0x5B697F`): the squirm started, run or ended
    /// and each wheel's grip factor, all 1 when none runs or the gate is
    /// shut. A start is returned with them.
    pub fn frame(&mut self, reading: &Reading) -> ([f32; 4], Option<Start>) {
        if !reading.gate {
            return ([1.0; 4], None);
        }
        let mut start = None;
        if self.count != 0 {
            let spinning = reading.slip.iter().any(|&slip| slip >= SPIN_SLIP);
            if reading.body_slip.abs() > BODY_SLIP {
                self.count = 0;
            } else if spinning {
                self.calm = 0.0;
                self.clock -= reading.dt;
                if self.clock < 0.0 {
                    self.count -= 1;
                    self.clock = HALF;
                }
            } else {
                self.calm += reading.dt;
                if self.calm > CALM {
                    self.count = 0;
                }
            }
        } else if reading.racing && reading.speed * MPH_PER_MS < START_MPH {
            let mut best = 0.0f32;
            let mut wheel = 0usize;
            for index in 0..4 {
                let counted = counted_slip(reading.slip[index], reading.load[index]);
                if counted > best {
                    best = counted;
                    wheel = index;
                }
            }
            if best > START_SLIP {
                let curve = slip_curve(best);
                let k = class_factor(reading.layout, reading.class);
                self.factor = (1.0 / f64::from(k) * f64::from(curve)) as f32;
                self.count = ((f64::from(COUNT_BASE) - f64::from(curve)) * f64::from(COUNT_SCALE)
                    + (wheel & 1) as f64) as i32;
                self.clock = HALF;
                self.calm = 0.0;
                start = Some(Start {
                    wheel,
                    slip: best,
                    curve,
                    factor: self.factor,
                    count: self.count,
                    speed: reading.speed,
                });
            }
        }
        (self.grips(), start)
    }

    /// Each wheel's factor while the count runs (`0x5B67DC..0x5B697F`).
    pub fn grips(&self) -> [f32; 4] {
        if self.count == 0 {
            return [1.0; 4];
        }
        let even = self.count % 2 == 0;
        let odd = self.count % 2 == 1;
        let share = f64::from(SHARE);
        let lost = 1.0 - f64::from(self.factor);
        std::array::from_fn(|index| {
            let first = if index == 0 || index == 3 { even } else { odd };
            let f = if first { share } else { 1.0 - share };
            (f64::from(BASE) * (1.0 - lost * f)) as f32
        })
    }
}

/// The two together, as the vehicle carries them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaunchGrip {
    pub squirm: Squirm,
    /// The caller's part of the gate (on by default): out of the car's
    /// reset ghost window. The controller kind is a human's or a racer's
    /// for every car this vehicle steps; no retail race sets the alternate
    /// mode.
    pub allowed: bool,
    /// The race at its stage 4, racing or free roam (on by default): off
    /// in a countdown, an intro and on the dyno's rollers.
    pub racing: bool,
    /// The last squirm's start, for the caller's log.
    pub started: Option<Start>,
}

impl Default for LaunchGrip {
    fn default() -> Self {
        Self {
            squirm: Squirm::default(),
            allowed: true,
            racing: true,
            started: None,
        }
    }
}

impl LaunchGrip {
    /// One frame: each wheel's factor on its grip, the rated change's and
    /// the squirm's (`0x5B6300`). `forward` is the car's signed speed along
    /// its heading; the rest of `reading` but its gate is the caller's.
    pub fn frame(&mut self, quality: f32, forward: f32, reading: Reading) -> [f32; 4] {
        let shift = shift_grip(quality, reading.layout, reading.class);
        let reading = Reading {
            gate: self.allowed && forward > 0.0,
            racing: self.racing,
            ..reading
        };
        let (squirm, start) = self.squirm.frame(&reading);
        if start.is_some() {
            self.started = start;
        }
        squirm.map(|grip| (f64::from(shift) * f64::from(grip)) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rated_change_grips_by_class() {
        // Rear-wheel drive, a drag's coarse 0.85: stock 1.85, class 0 held
        // to twice; all-wheel drive's stock 1 + 0.85 / 4.
        assert_eq!(shift_grip(0.850_000_02, 2, 3), 1.85);
        assert_eq!(shift_grip(0.850_000_02, 2, 0), 2.0);
        assert!((shift_grip(0.850_000_02, 1, 3) - 1.2125).abs() < 1e-6);
        assert_eq!(shift_grip(0.5, 0, 3), 1.5);
        assert_eq!(shift_grip(0.0, 2, 0), 1.0);
        assert_eq!(shift_grip(-1.0, 2, 0), 1.0);
    }

    #[test]
    fn the_curve_holds_its_ends() {
        assert_eq!(slip_curve(-1.0), 1.0);
        assert_eq!(slip_curve(0.0), 1.0);
        assert!((slip_curve(2.5) - 0.9).abs() < 1e-6);
        assert!((slip_curve(7.0) - 0.85).abs() < 1e-6);
        assert_eq!(slip_curve(25.0), 0.65);
        assert_eq!(slip_curve(40.0), 0.65);
    }

    fn reading(slip: [f32; 4], class: u8) -> Reading {
        Reading {
            gate: true,
            racing: true,
            speed: 1.0,
            body_slip: 0.0,
            slip,
            load: [3.2, 3.2, 2.8, 2.8],
            layout: 2,
            class,
            dt: 1.0 / 64.0,
        }
    }

    /// A rear wheel slipping 5 m/s on 2.8 kN under 15 mph: `x = 5 x 2.8 / 3`,
    /// `c(x)`, `V = c / k`, the count `(1.5 - c) 6` and the wheel's parity;
    /// the diagonals' factors trade with the count.
    #[test]
    fn a_wheelspin_under_fifteen_mph_starts_a_squirm() {
        let mut squirm = Squirm::default();
        let (grips, start) = squirm.frame(&reading([0.0, 0.0, 5.0, 4.0], 0));
        let start = start.expect("started");
        let x = counted_slip(5.0, 2.8);
        assert!((x - 4.666_667).abs() < 1e-5);
        assert_eq!(start.wheel, 2);
        let curve = slip_curve(x);
        assert!((curve - 0.813_333_3).abs() < 1e-5);
        assert!((start.factor - curve / 0.6).abs() < 1e-5);
        // (1.5 - 0.8133) x 6 = 4.12, wheel 2's parity 0: 4, even.
        assert_eq!(start.count, 4);
        let lost = 1.0 - start.factor;
        assert!((grips[0] - (1.0 - lost * 0.35)).abs() < 1e-6);
        assert!((grips[3] - grips[0]).abs() < 1e-6);
        assert!((grips[1] - (1.0 - lost * 0.65)).abs() < 1e-6);
        assert!((grips[2] - grips[1]).abs() < 1e-6);
        // Class 0's 1.356: more grip, most on the diagonal at 0.65.
        assert!(grips[1] > grips[0] && grips[0] > 1.0, "{grips:?}");
        // Half a second of wheelspin later (the clock under 0 on the 33rd
        // step of 1/64 s) the count is odd, the diagonals traded.
        for _ in 0..33 {
            squirm.frame(&reading([0.0, 0.0, 5.0, 4.0], 0));
        }
        assert_eq!(squirm.count, 3);
        let traded = squirm.grips();
        assert!((traded[0] - grips[1]).abs() < 1e-6, "{traded:?}");
        assert!((traded[1] - grips[0]).abs() < 1e-6, "{traded:?}");
    }

    #[test]
    fn a_stock_rear_driven_car_loses_a_little_grip() {
        let mut squirm = Squirm::default();
        let (grips, start) = squirm.frame(&reading([0.0, 0.0, 0.0, 0.6], 3));
        let start = start.expect("started");
        // Wheel 3, odd: x = 0.56, c = 0.9776, count 3.13 + 1 = 4.
        assert_eq!(start.wheel, 3);
        assert_eq!(start.count, 4);
        assert!(
            grips.iter().all(|&grip| grip < 1.0 && grip > 0.98),
            "{grips:?}"
        );
    }

    #[test]
    fn it_needs_the_stage_the_speed_and_the_slip() {
        let mut squirm = Squirm::default();
        let mut slow = reading([0.0, 0.0, 5.0, 5.0], 3);
        slow.racing = false;
        assert_eq!(squirm.frame(&slow), ([1.0; 4], None));
        let mut fast = reading([0.0, 0.0, 5.0, 5.0], 3);
        fast.speed = 7.0;
        assert_eq!(squirm.frame(&fast).1, None);
        assert_eq!(squirm.frame(&reading([0.4, 0.4, 0.5, 0.5], 3)).1, None);
        let mut shut = reading([0.0, 0.0, 5.0, 5.0], 3);
        shut.gate = false;
        assert_eq!(squirm.frame(&shut), ([1.0; 4], None));
        assert_eq!(squirm.count, 0);
    }

    /// Running, it ends past 0.3 rad of body slip, after a second with no
    /// wheel at 2.5 m/s, or when its count has run down; it goes on past
    /// 15 mph.
    #[test]
    fn it_ends_as_the_original_ends_it() {
        let mut squirm = Squirm::default();
        squirm
            .frame(&reading([0.0, 0.0, 5.0, 5.0], 3))
            .1
            .expect("started");
        let mut sliding = reading([0.0, 0.0, 5.0, 5.0], 3);
        sliding.body_slip = 0.31;
        squirm.frame(&sliding);
        assert_eq!(squirm.count, 0);

        let mut squirm = Squirm::default();
        squirm
            .frame(&reading([0.0, 0.0, 5.0, 5.0], 3))
            .1
            .expect("started");
        let mut calm = reading([0.0, 0.0, 2.4, 2.4], 3);
        calm.speed = 20.0;
        for _ in 0..64 {
            squirm.frame(&calm);
        }
        assert_ne!(squirm.count, 0, "a second is not past it");
        squirm.frame(&calm);
        assert_eq!(squirm.count, 0);

        let mut squirm = Squirm::default();
        let start = squirm
            .frame(&reading([0.0, 0.0, 5.0, 5.0], 3))
            .1
            .expect("started");
        let mut spinning = reading([0.0, 0.0, 5.0, 5.0], 3);
        spinning.speed = 20.0;
        let mut frames = 0;
        while squirm.count != 0 {
            squirm.frame(&spinning);
            frames += 1;
            assert!(frames < 1000);
        }
        // About half a second a count.
        let seconds = frames as f32 / 64.0;
        assert!(
            (seconds - 0.5 * start.count as f32).abs() < 0.1,
            "{seconds} for {}",
            start.count
        );
    }

    #[test]
    fn launch_grip_takes_the_forward_gate() {
        let mut grip = LaunchGrip::default();
        let reading = reading([0.0, 0.0, 5.0, 5.0], 0);
        assert_eq!(grip.frame(0.0, -0.1, reading), [1.0; 4]);
        assert_eq!(grip.squirm.count, 0);
        let both = grip.frame(0.850_000_02, 0.1, reading);
        assert!(grip.started.is_some());
        let squirm = grip.squirm.grips();
        for index in 0..4 {
            assert!((both[index] - 2.0 * squirm[index]).abs() < 1e-5);
        }
    }
}
