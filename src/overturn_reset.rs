//! The original's reset of a car left on its roof or side (`0x5A5E20`,
//! research note N71's recovery timer, `tools/research-next/N71_PHYSICS.md`).
//!
//! Every physics substep the rest classifier (`0x5992B0`) puts the car in
//! one of three states: 0 free, 1 settling, 2 held. In the held state a car
//! whose up axis has a height under 0.1 (`rigid+0x58`, `0x784358`), tipped
//! past about 84 degrees, stamps a timer at the game's clock (`0x86518C`),
//! and once the stamp is older than 1 s (`0x7A1A78`, ticks times
//! `0x784268`) it asks its reset (`0x5EBF60`: `+0x96C`); a held car standing
//! upright clears the timer. In the free and settling states the timer is
//! kept until the car moves faster than 0.8 m/s (`0x7850EC`). The car's next
//! update spends the request through the reset's placement (`0x6012B0`
//! calls `0x6009A0`, `car_reset`): the player's route node under the car,
//! the button's own reset with no admission.
//!
//! The player's car standing upright and held has the same timer while no
//! driven wheel is down (`0x5ED1B0`, a human's car alone: `descriptor+4 ==
//! 1`): beached on a wall or a ledge with its drive in the air, it is reset
//! after the same second. There the rest classifier's gates are read as the
//! original's ([`Stand::upright`]), since one shut leaves the car free and
//! its timer running: a hydraulic lift bouncing or moving, the gas past 0.3
//! in gear with a wheel down, a tilt past 0.15 with a wheel down, a reset's
//! own two seconds, nothing under the car.
//!
//! Ours, where the port has no counterpart:
//! - the port's car has no settling state, whose 5% a substep (`0x7A1A5C`)
//!   takes a car under 0.7 m/s and 0.7 rad/s to the held state's 0.25 in
//!   about a tenth of a second; so the settling range stands for the held
//!   state ([`AT_REST`]). Run 0365's car lay on its roof sliding at
//!   0.58 m/s, which the original would have held;
//! - the held state's other gates ([`Stand`]) are not read for a car on its
//!   roof: there the port's wheels can still report ground, and the
//!   original's cannot;
//! - a backstop: overturned for [`BACKSTOP_SECONDS`] together, at rest or
//!   not, asks the same reset. The v26 run ended on its roof with its
//!   contacts flickering and never still; the original's car always comes
//!   to rest, the port's may not.
//!
//! Until 2026-12-14 the port reset a car past 70 degrees of pitch or roll
//! for 2 s, moving or not, to its own remembered safe road: in run 0380 a
//! car tumbling down record 170's hill road at 86 km/h was put back 85 to
//! 98 m north, on the road the teleport had left it on.

/// `0x784358`: the up axis's height under which a held car is overturned.
pub const UP_LIMIT: f32 = 0.1;
/// `0x7A1A78`: the timer's age that asks the reset, seconds.
pub const SECONDS: f32 = 1.0;
/// `0x7850EC`: the speed past which the free and settling states drop the
/// timer, m/s.
pub const DROP_SPEED: f32 = 0.8;
/// The settling range (`0x5992B0`: free past 0.7 m/s or 0.7 rad/s), which
/// stands for the held state here (ours, see the module's notes).
pub const AT_REST: f32 = 0.7;

/// Overturned this long together, moving or not, asks the reset (ours, the
/// backstop).
pub const BACKSTOP_SECONDS: f32 = 10.0;

/// The timer and the backstop's count.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timer {
    /// The stamp's age in seconds, 0 for none (the original's 0 or
    /// `0x7FFFFFFF`).
    pub age: f32,
    /// How long the car has been overturned together.
    pub over: f32,
}

/// `0x78758C`: the gas past which a car in gear with a wheel down is free.
pub const FREE_GAS: f32 = 0.3;
/// `0x7A1A68`: the forward and left axes' heights past which a car with a
/// wheel down is free.
pub const FREE_TILT: f32 = 0.15;

/// What the rest classifier (`0x5992B0`) and the driven wheels' test
/// (`0x5ED1B0`) read of the player's car beside its speeds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// The wheels in the original's contact (`+0x390`), front left first.
    pub down: [bool; 4],
    /// The wheels the drive turns (`0x592870`, `ai_nitrous::driven_wheels`).
    pub driven: [bool; 4],
    /// The body on the ground or a wall (`0x5ED220`'s contacts).
    pub body_down: bool,
    pub gas: f32,
    /// In neutral (`+0x434 == 1`).
    pub neutral: bool,
    /// The heights of the body's forward and left axes (`rigid+0x38`,
    /// `+0x48`).
    pub tilt: [f32; 2],
    /// A hydraulic bounce asked (`+0x1EC..0x1F8`) or a corner's lift rising
    /// or falling (`0x5ED470`'s 2 and 3).
    pub lifting: bool,
    /// Inside a reset's own seconds (`0x5EBFA0`).
    pub resetting: bool,
}

/// What an upright car at rest is to the timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upright {
    /// A gate leaves it free: the timer is kept.
    Free,
    /// Held on a driven wheel: the timer is cleared.
    Standing,
    /// Held with no driven wheel down: as one overturned.
    Beached,
}

impl Stand {
    /// `0x5992B0`'s gates, then `0x5ED1B0`; `held` whether the car was held
    /// already, which stands for its support.
    pub fn upright(&self, held: bool) -> Upright {
        let down = self.down.contains(&true);
        let driving = self.gas > FREE_GAS && !self.neutral && down;
        let tilted = down && self.tilt.iter().any(|height| height.abs() > FREE_TILT);
        let supported = down || self.body_down || held;
        if self.lifting || driving || tilted || self.resetting || !supported {
            return Upright::Free;
        }
        if (0..4).any(|wheel| self.down[wheel] && self.driven[wheel]) {
            Upright::Standing
        } else {
            Upright::Beached
        }
    }
}

/// The heights of the forward and left axes of a body at `pitch` and
/// `roll`.
pub fn tilt(pitch: f32, roll: f32) -> [f32; 2] {
    [pitch.sin(), pitch.cos() * roll.sin()]
}

/// The car this step: its up axis's height and how fast it moves and turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub up_z: f32,
    /// m/s.
    pub speed: f32,
    /// rad/s.
    pub spin: f32,
    /// Its wheels and gates, none where nothing reads them (a car standing
    /// upright then clears the timer).
    pub stand: Option<Stand>,
}

impl Body {
    /// The port's car: its Euler pitch and roll (the up axis's height is
    /// their cosines' product), its three speeds and three rates.
    pub fn of(pitch: f32, roll: f32, speeds: [f32; 3], rates: [f32; 3]) -> Self {
        let length = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        Self {
            up_z: pitch.cos() * roll.cos(),
            speed: length(speeds),
            spin: length(rates),
            stand: None,
        }
    }

    /// The held state as the port reads it ([`AT_REST`]).
    pub fn at_rest(&self) -> bool {
        self.speed <= AT_REST && self.spin <= AT_REST
    }
}

/// What a step did with the timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Idle,
    /// Stamped this step.
    Started,
    /// Older than [`SECONDS`]: the reset is asked, the timer cleared.
    Asked,
    /// Dropped: upright at rest, or moving past [`DROP_SPEED`].
    Dropped,
    /// The backstop's: overturned [`BACKSTOP_SECONDS`] and never at rest.
    Backstop,
}

impl Timer {
    /// One step of `seconds` for `body`.
    pub fn step(&mut self, seconds: f32, body: Body) -> Step {
        if body.up_z < UP_LIMIT {
            self.over += seconds;
        } else {
            self.over = 0.0;
        }
        let step = stamp(&mut self.age, seconds, body);
        if step == Step::Asked {
            self.over = 0.0;
        } else if self.over >= BACKSTOP_SECONDS {
            *self = Timer::default();
            return Step::Backstop;
        }
        step
    }
}

/// The original's timer alone: one step of `seconds` for `body`, `timer`
/// the stamp's age.
pub fn stamp(timer: &mut f32, seconds: f32, body: Body) -> Step {
    let running = *timer > 0.0;
    if running {
        *timer += seconds;
    }
    if !body.at_rest() {
        if running && body.speed > DROP_SPEED {
            *timer = 0.0;
            return Step::Dropped;
        }
        return Step::Idle;
    }
    if body.up_z >= UP_LIMIT {
        match body.stand.map(|stand| stand.upright(running)) {
            Some(Upright::Beached) => {}
            Some(Upright::Free) => return Step::Idle,
            Some(Upright::Standing) | None => {
                *timer = 0.0;
                return if running { Step::Dropped } else { Step::Idle };
            }
        }
    }
    if !running {
        // A stamp's age starts above zero, so zero stays "none".
        *timer = f32::MIN_POSITIVE;
        return Step::Started;
    }
    if *timer > SECONDS {
        *timer = 0.0;
        return Step::Asked;
    }
    Step::Idle
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn roof(speed: f32) -> Body {
        Body::of(std::f32::consts::PI, 0.0, [speed, 0.0, 0.0], [0.0; 3])
    }

    /// Steps of `body` until the reset is asked, the seconds taken.
    fn until_asked(timer: &mut f32, body: Body, most: f32) -> Option<f32> {
        let mut t = 0.0;
        while t < most {
            t += DT;
            if stamp(timer, DT, body) == Step::Asked {
                return Some(t);
            }
        }
        None
    }

    /// On its roof at rest: asked a second after the stamp, as `0x5A5E20`.
    #[test]
    fn a_car_on_its_roof_at_rest_is_reset_after_a_second() {
        let mut timer = 0.0;
        let t = until_asked(&mut timer, roof(0.0), 5.0).expect("asked");
        assert!((1.0..1.0 + 2.0 * DT).contains(&t), "{t}");
        assert_eq!(timer, 0.0);
    }

    /// Run 0365: on its roof sliding at 0.58 m/s, which the original's
    /// settling state would have held; it is reset.
    #[test]
    fn a_slow_slide_on_the_roof_is_reset() {
        let mut timer = 0.0;
        assert!(until_asked(&mut timer, roof(0.58), 5.0).is_some());
    }

    /// Run 0380: tumbling down the hill road at 86 km/h is no reset; the
    /// timer waits for the car to stop.
    #[test]
    fn a_tumbling_car_is_not_reset_while_it_moves() {
        let mut timer = 0.0;
        let tumbling = Body::of(2.0, 1.5, [24.0, 0.0, -3.0], [0.0, 3.0, 2.0]);
        assert_eq!(until_asked(&mut timer, tumbling, 10.0), None);
        assert_eq!(timer, 0.0);
    }

    /// On its side (roll 90 degrees) at rest is overturned too: the up
    /// axis's height is 0.
    #[test]
    fn a_car_on_its_side_at_rest_is_reset() {
        let mut timer = 0.0;
        let side = Body::of(0.0, std::f32::consts::FRAC_PI_2, [0.0; 3], [0.0; 3]);
        assert!(until_asked(&mut timer, side, 5.0).is_some());
    }

    /// Tipped 80 degrees, its up axis 0.17 high, is not: the original's
    /// line is 0.1, about 84 degrees.
    #[test]
    fn eighty_degrees_is_not_overturned() {
        let mut timer = 0.0;
        let tipped = Body::of(0.0, 80f32.to_radians(), [0.0; 3], [0.0; 3]);
        assert_eq!(until_asked(&mut timer, tipped, 5.0), None);
    }

    /// Stamped at rest, then rocked a little (settling range left, under
    /// 0.8 m/s): the timer is kept and the reset asked once at rest again.
    #[test]
    fn the_timer_survives_a_rock_under_0_8() {
        let mut timer = 0.0;
        assert_eq!(stamp(&mut timer, DT, roof(0.0)), Step::Started);
        for _ in 0..90 {
            assert_eq!(stamp(&mut timer, DT, roof(0.75)), Step::Idle);
        }
        assert!(timer > 0.7);
        assert!(until_asked(&mut timer, roof(0.0), 0.5).is_some());
    }

    /// The backstop: on its roof and never still for 10 s.
    #[test]
    fn a_car_never_still_on_its_roof_is_reset_by_the_backstop() {
        let mut timer = Timer::default();
        let jitter = Body::of(std::f32::consts::PI, 0.0, [0.3, 0.0, 0.0], [0.0, 1.2, 0.0]);
        let mut t = 0.0;
        let step = loop {
            t += DT;
            match timer.step(DT, jitter) {
                Step::Idle => continue,
                other => break other,
            }
        };
        assert_eq!(step, Step::Backstop);
        assert!((10.0..10.0 + 2.0 * DT).contains(&t), "{t}");
        assert_eq!(timer, Timer::default());
    }

    /// The timer asks first at rest, and clears the backstop's count.
    #[test]
    fn at_rest_the_timer_asks_before_the_backstop() {
        let mut timer = Timer::default();
        let mut steps = Vec::new();
        for _ in 0..200 {
            let step = timer.step(DT, roof(0.0));
            if step != Step::Idle {
                steps.push(step);
            }
        }
        assert_eq!(steps, [Step::Started, Step::Asked, Step::Started]);
    }

    /// Moving off past 0.8 m/s drops it; so does standing upright at rest.
    #[test]
    fn the_timer_is_dropped_by_speed_or_standing_upright() {
        let mut timer = 0.0;
        stamp(&mut timer, DT, roof(0.0));
        assert_eq!(stamp(&mut timer, DT, roof(0.9)), Step::Dropped);
        assert_eq!(timer, 0.0);
        stamp(&mut timer, DT, roof(0.0));
        let upright = Body::of(0.0, 0.0, [0.0; 3], [0.0; 3]);
        assert_eq!(stamp(&mut timer, DT, upright), Step::Dropped);
        assert_eq!(timer, 0.0);
    }

    /// A front-driven car on the ground by its rear wheels alone, its nose
    /// over a ledge, the pedals let go.
    fn beached() -> Stand {
        Stand {
            down: [false, false, true, true],
            driven: [true, true, false, false],
            body_down: true,
            gas: 0.0,
            neutral: false,
            tilt: tilt(-0.05, 0.02),
            lifting: false,
            resetting: false,
        }
    }

    fn upright(stand: Stand) -> Body {
        Body {
            stand: Some(stand),
            ..Body::of(-0.05, 0.02, [0.0; 3], [0.0; 3])
        }
    }

    /// `0x5ED1B0`: at rest with its driven wheels in the air it is reset
    /// after the same second; on one of them it is not.
    #[test]
    fn a_car_at_rest_with_no_driven_wheel_down_is_reset() {
        let mut timer = 0.0;
        let t = until_asked(&mut timer, upright(beached()), 5.0).expect("asked");
        assert!((1.0..1.0 + 2.0 * DT).contains(&t), "{t}");
        let mut one = beached();
        one.down[0] = true;
        assert_eq!(until_asked(&mut timer, upright(one), 5.0), None);
        // The same wheels down on a rear-driven car.
        let mut rear = beached();
        rear.driven = [false, false, true, true];
        assert_eq!(until_asked(&mut timer, upright(rear), 5.0), None);
    }

    /// `0x5992B0`'s gates each leave the car free: no reset while shut, the
    /// timer kept, and asked as soon as the car is held again.
    #[test]
    fn a_free_car_keeps_its_timer() {
        let gates: [fn(&mut Stand); 4] = [
            |s| s.gas = 0.31,
            |s| s.tilt = tilt(-0.2, 0.0),
            |s| s.lifting = true,
            |s| s.resetting = true,
        ];
        for shut in gates {
            let mut timer = 0.0;
            assert_eq!(stamp(&mut timer, DT, upright(beached())), Step::Started);
            let mut free = beached();
            shut(&mut free);
            assert_eq!(until_asked(&mut timer, upright(free), 2.0), None);
            assert_eq!(stamp(&mut timer, DT, upright(beached())), Step::Asked);
        }
    }

    /// With no wheel down at all the gas and the tilt gate nothing (a car on
    /// its floor across a wall), but something must be under it.
    #[test]
    fn no_wheel_down_reads_the_bodys_contact() {
        let mut stand = beached();
        stand.down = [false; 4];
        stand.gas = 1.0;
        stand.tilt = tilt(0.4, 0.0);
        assert_eq!(stand.upright(false), Upright::Beached);
        stand.body_down = false;
        assert_eq!(stand.upright(false), Upright::Free);
        assert_eq!(stand.upright(true), Upright::Beached);
        // In neutral the gas gates nothing either.
        let mut neutral = beached();
        neutral.gas = 1.0;
        assert_eq!(neutral.upright(false), Upright::Free);
        neutral.neutral = true;
        assert_eq!(neutral.upright(false), Upright::Beached);
    }
}
