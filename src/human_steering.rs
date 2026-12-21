//! The human driver's steering on a pad or a keyboard (`0x41DFC0` into
//! `0x416BB0`): the stick into the steering word (`D+0x1E0`, the steering
//! object `D+0x220`'s `+0x7C`, a turn in 65,536).
//!
//! `0x41DFC0` steers by `0x4061C0` only when the player's DirectInput device
//! is a driving wheel (`0x5C1000`: `0x86E5BC`, set by `0x5CD3AB` for device
//! type 0x16, DI8DEVTYPE_DRIVING); a gamepad, a joystick or the keyboard
//! steers by `0x416BB0`, which this is. The wheel's path stays in
//! `car_tyre::steering_angle`, for Pad steering Off.
//!
//! - **The stick's curve** (`0x7E9E4C + 20 mode`): mode 4, `0x7E9E9C`, in a
//!   drift that is not a drag (`0x89E7D9`, `0x890104`; `0x890114`, never
//!   set) or the alternate mode (`0x89E7E2`, no retail race); else mode 1,
//!   `0x7E9E60`.
//! - **The scale**: the chassis' steering (`+0x270`); in a drift, times
//!   `0x7E9F50` of the yaw's acceleration (`car+0x128`) when the curved stick
//!   asks the way the car is already turning harder.
//! - **The lock** (`0x405DC0`): `0x7E9ED8` of the forward speed, times one
//!   plus `0x7E9F14` of it times the pedals' share
//!   `1 - ((gas + 1) - (brake + handbrake) / 2) / 2`, times `0x7E9F00` of
//!   the stick's 0.55 s mean. Outside a drift, within 1 s
//!   (`0x783AF8`) of a strike (the body's `+0x140`, stamped by
//!   `0x5B5266`: a car, a prop or a flagged track polygon), times `g + (1 - f)(1 - g)`, `g` the time on `0x81E5B0`
//!   and `f` the speed over 0.7 of the top speed (`0x5B5930`). Into a slide
//!   (the curved stick against the body's slip), when the latch is set (15
//!   degrees at 13.41 m/s, let go under 5) or the slip passes the lock, the
//!   lock is the slip times `0x7E9EB0` (a drift's `0x7E9EC4`) of the stick,
//!   at most 45 times it; otherwise, the mean stick at 0.5 or more, the last
//!   frame's lock is kept if larger (less 0 a second, `0x783AF0`). At most
//!   45 degrees.
//! - **The target** `lock x scale x stick`, held to 45 degrees.
//! - **The rate** (`0x4060E0`): `0x7E9F28` of the stick's speed, averaged
//!   over 0.15 s, times `0x7E9F14` of the speed, times 180 degrees a second
//!   (110 in mode 4's races), times `0x7E9F3C` of the mean stick, times the
//!   scale: the word moves toward the target by at most that.
//! - The 0.55 s mean of the curved stick (`0x576AA0` on `+0x14`) and the
//!   last curved stick (`+0x84`) are kept after (`0x41DFC0`).
//!
//! Not built: the wheel's force feedback (`0x406460`, a wheel's). The
//! strike's stamp is the one `stability_control` reads, the body's `+0x140`
//! (`vita_vehicle::VehicleState::stability`).

use crate::car_tyre::table;

/// `0x7E9E60`: the stick's curve, 21 samples over -1..1 (mode 1).
const STICK: [f32; 21] = [
    -1.0, -0.712, -0.453, -0.303, -0.216, -0.148, -0.116, -0.08, -0.061, -0.034, 0.0, 0.034, 0.061,
    0.08, 0.116, 0.148, 0.216, 0.303, 0.453, 0.712, 1.0,
];
/// `0x7E9E9C`: a drift's (mode 4).
const STICK_DRIFT: [f32; 21] = [
    -1.0, -1.0, -0.688, -0.492, -0.319, -0.228, -0.16, -0.123, -0.085, -0.05, 0.0, 0.05, 0.085,
    0.123, 0.16, 0.228, 0.319, 0.492, 0.688, 1.0, 1.0,
];
/// `0x7E9ED8`: the lock, degrees, over 0..160 m/s forward.
const LOCK: [f32; 10] = [40.0, 20.0, 10.0, 5.0, 3.5, 3.1, 2.9, 2.9, 2.9, 2.9];
/// `0x7E9F14`: the pedals' lift and the rate's fall, over 0..160 m/s.
const LIFT: [f32; 10] = [1.0, 0.92, 0.78, 0.64, 0.54, 0.48, 0.42, 0.38, 0.34, 0.32];
/// `0x7E9F00`: the lock by the mean stick, over 0..1.
const HELD_LOCK: [f32; 6] = [1.0, 1.0, 1.1, 1.2, 1.25, 1.35];
/// `0x7E9EB0`, `0x7E9EC4`: the slip's share into a slide, by the stick,
/// over 0..1; a drift's.
const INTO_SLIDE: [f32; 5] = [0.5, 0.6, 0.7, 0.8, 0.95];
const INTO_SLIDE_DRIFT: [f32; 5] = [0.2, 0.3, 0.5, 0.7, 1.0];
/// `0x7E9F28`: the rate's gain by the stick's speed, over 0..10 a second.
const STICK_SPEED: [f32; 6] = [1.0, 1.05, 1.1, 1.5, 2.2, 3.1];
/// `0x7E9F3C`: the rate's gain by the mean stick, over 0..1.
const HELD_RATE: [f32; 6] = [1.0, 1.05, 1.1, 1.2, 1.3, 1.4];
/// `0x7E9F50` (points at `0x7E9384`): a drift's scale by the yaw's
/// acceleration, over 0..5 rad/s^2.
const YAW_GAIN: [f32; 6] = [1.0, 1.1, 1.2, 1.25, 1.3, 1.35];
/// `0x81E5B0` (`0x77A7E0` from `0x7E9F58`): after a touch, by the seconds.
const CONTACT: [(f32, f32); 4] = [(0.0, 0.2), (0.2, 0.5), (0.5, 0.7), (0.7, 1.0)];
/// `0x783AE4`, `0x783AE8`: the rate, degrees a second; mode 4's.
const RATE: f32 = 180.0;
const RATE_DRIFT: f32 = 110.0;
/// `0x7844D4`: every lock and target is held to this, degrees.
const LIMIT: f32 = 45.0;
/// `0x783AEC`: the mean stick from which the lock is kept.
const KEEP_MEAN: f32 = 0.5;
/// `0x783AF8`: a touch counts this long, seconds.
const CONTACT_SECONDS: f32 = 1.0;
/// `0x7844D8`: of the top speed.
const CONTACT_SPEED_SHARE: f32 = 0.7;
/// `0x7E9130`, `0x7E9134`, `0x7E9138`: the latch's slip on and off,
/// degrees, and its speed, m/s.
const LATCH_ON: f32 = 15.0;
const LATCH_OFF: f32 = 5.0;
const LATCH_SPEED: f32 = 13.410_818;
/// `0x783AD8`, `0x783ADC` at `0x783AD4` slots a second: the means' windows.
const STICK_WINDOW: f32 = 0.55;
const RATE_WINDOW: f32 = 0.15;
const STICK_SLOTS: usize = 66;
const RATE_SLOTS: usize = 18;
/// The word's turn (`0x784238`, `0x784248`).
const WORD_TURN: f32 = 65536.0;

/// `0x81E5B0`'s points (`0x576790`): clamped at both ends, linear between.
fn points(curve: &[(f32, f32)], x: f32) -> f32 {
    let (first, last) = (curve[0], curve[curve.len() - 1]);
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    for pair in curve.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if x0 <= x && x < x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    first.1
}

/// The mean over a window of seconds (`0x579F80`, `0x576AA0`): a ring of
/// values with their times; an entry older than the window is dropped as
/// the next is added, and the mean is of those left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window<const N: usize> {
    values: [f32; N],
    stamps: [f64; N],
    /// `+6`, `+7`, `+0x2C`.
    count: u8,
    write: usize,
    oldest: usize,
    /// `+8`, `+0xC`.
    sum: f32,
    pub mean: f32,
    seconds: f32,
}

impl<const N: usize> Window<N> {
    fn new(seconds: f32) -> Self {
        Window {
            values: [0.0; N],
            stamps: [0.0; N],
            count: 0,
            write: 0,
            oldest: 0,
            sum: 0.0,
            mean: 0.0,
            seconds,
        }
    }

    /// `0x576AA0`: `value` at `now` seconds.
    fn push(&mut self, value: f32, now: f64) {
        let slot = self.write;
        if self.values[slot] == 0.0 && self.stamps[slot] == 0.0 {
            self.count += 1;
        } else {
            self.sum -= self.values[slot];
        }
        self.sum += value;
        self.values[slot] = value;
        self.stamps[slot] = now;
        while f64::from(self.seconds) < now - self.stamps[self.oldest] {
            if self.stamps[self.oldest] > 0.0 {
                self.sum -= self.values[self.oldest];
                self.values[self.oldest] = 0.0;
                self.stamps[self.oldest] = 0.0;
                self.count -= 1;
            }
            self.oldest = (self.oldest + 1) % N;
        }
        self.write = (slot + 1) % N;
        self.mean = self.sum / f32::from(self.count);
    }
}

/// What the steering reads of the car this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    /// `car+0x42C`: the forward speed, m/s.
    pub speed: f32,
    /// `car+0x70`'s length: the speed, m/s.
    pub velocity: f32,
    /// `0x59FA10`: the body's slip, radians (the port's `body_slip`).
    pub slip: f32,
    /// `car+0x118`: the spin about the world's up, rad/s.
    pub yaw_rate: f32,
    /// The chassis' steering (`+0x20` then `+0x270`).
    pub scale: f32,
    /// `0x5B5930`: the top speed, m/s.
    pub top_speed: f32,
    /// Seconds since the body was last struck (`+0x140`, `0x5B5266`: by a
    /// car, a prop or a flagged track polygon).
    pub since_contact: Option<f32>,
}

/// The driver's pedals this frame, as `human_pedals` gave them (`D+0x20C`,
/// `+0x214`, `+0x210`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pedals {
    pub gas: f32,
    pub brake: f32,
    pub handbrake: f32,
}

/// The race's modes as the steering reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mode {
    /// `0x89E7D8`, `0x890108`.
    pub drag: bool,
    /// `0x89E7D9`, `0x890104`.
    pub drift: bool,
    /// `0x89E7E2`, `0x890100`, `0x890110`: no retail race.
    pub alternate: bool,
}

impl Mode {
    /// Not a drag and a drift (`0x890114` is never set).
    fn drifting(self) -> bool {
        !self.drag && self.drift
    }

    /// Mode 4 (`0x416BB0`, `0x4060E0`).
    fn four(self) -> bool {
        self.drifting() || self.alternate
    }
}

/// The steering object (`D+0x220`, `0x405C60`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steering {
    /// The original's clock, seconds (`0x86518C` x `0x784268`).
    clock: f64,
    /// `+0x7C`: the word, a turn in 65,536.
    pub word: u16,
    /// `+0x80`: the last lock, degrees.
    lock: f32,
    /// `+0x84`: the last curved stick.
    last: f32,
    /// `+0x10`: the slide's latch.
    latch: bool,
    /// `+0x14`: the curved stick's mean over 0.55 s.
    held: Window<STICK_SLOTS>,
    /// `+0x48`: the rate's gain's mean over 0.15 s.
    speed: Window<RATE_SLOTS>,
    /// The yaw rate a frame ago, for its acceleration (`0x604740`).
    last_yaw_rate: f32,
}

impl Default for Steering {
    fn default() -> Self {
        Steering {
            clock: 0.0,
            word: 0,
            lock: LIMIT,
            last: 0.0,
            latch: false,
            held: Window::new(STICK_WINDOW),
            speed: Window::new(RATE_WINDOW),
            last_yaw_rate: 0.0,
        }
    }
}

impl Steering {
    /// The word in degrees, signed.
    pub fn degrees(&self) -> f32 {
        f32::from(self.word as i16) * 360.0 / WORD_TURN
    }

    /// The word in radians.
    pub fn radians(&self) -> f32 {
        self.degrees().to_radians()
    }

    /// `0x405DC0`: the lock, degrees, for the curved stick `y`.
    fn lock(&mut self, y: f32, car: Car, pedals: Pedals, mode: Mode) -> f32 {
        let v = car.speed;
        let share = 1.0 - 0.5 * ((pedals.gas + 1.0) - 0.5 * (pedals.handbrake + pedals.brake));
        let mut lock = table(&LOCK, 0.0, 160.0, v) * (1.0 + table(&LIFT, 0.0, 160.0, v) * share);
        lock *= table(&HELD_LOCK, 0.0, 1.0, self.held.mean.abs());
        if !mode.drift {
            if let Some(t) = car.since_contact.filter(|&t| t < CONTACT_SECONDS) {
                let f = if car.top_speed > 0.0 {
                    (v / (car.top_speed * CONTACT_SPEED_SHARE)).min(1.0)
                } else {
                    1.0
                };
                let g = points(&CONTACT, t);
                lock *= g + (1.0 - f) * (1.0 - g);
            }
        }
        let slide = car.slip.to_degrees().abs();
        let into = y * car.slip < 0.0;
        if self.latch {
            if slide < LATCH_OFF {
                self.latch = false;
            }
        } else if slide > LATCH_ON && car.velocity >= LATCH_SPEED {
            self.latch = true;
        }
        if into && (self.latch || slide > lock) {
            let share = table(
                if mode.drifting() {
                    &INTO_SLIDE_DRIFT
                } else {
                    &INTO_SLIDE
                },
                0.0,
                1.0,
                y.abs(),
            );
            lock = (slide * share).min(LIMIT * share);
        } else if self.held.mean.abs() >= KEEP_MEAN {
            lock = lock.max(self.lock);
        }
        lock = lock.min(LIMIT);
        self.lock = lock;
        lock
    }

    /// `0x4060E0`: the rate, degrees a second, before the scale.
    fn rate(&mut self, y: f32, car: Car, dt: f32, mode: Mode) -> f32 {
        let moved = ((y - self.last) / dt).abs();
        self.speed
            .push(table(&STICK_SPEED, 0.0, 10.0, moved), self.clock);
        let rate = if mode.four() { RATE_DRIFT } else { RATE };
        table(&LIFT, 0.0, 160.0, car.speed)
            * rate
            * self.speed.mean
            * table(&HELD_RATE, 0.0, 1.0, self.held.mean.abs())
    }

    /// One frame (`0x41DFC0` on a pad): `stick` the pad's, -1..1, positive
    /// to the left; returns the word in radians. `dt` must be over 0.
    pub fn frame(&mut self, stick: f32, dt: f32, car: Car, pedals: Pedals, mode: Mode) -> f32 {
        self.clock += f64::from(dt);
        let yaw_acceleration = (car.yaw_rate - self.last_yaw_rate) / dt;
        self.last_yaw_rate = car.yaw_rate;
        let y = table(
            if mode.four() { &STICK_DRIFT } else { &STICK },
            -1.0,
            1.0,
            stick.clamp(-1.0, 1.0),
        );
        let mut previous = f32::from(self.word) * (360.0 / WORD_TURN);
        if previous >= 180.0 {
            previous -= 360.0;
        }
        let mut scale = car.scale;
        if mode.drifting() && y * yaw_acceleration > 0.0 {
            scale *= table(&YAW_GAIN, 0.0, 5.0, yaw_acceleration.abs());
        }
        let target = (self.lock(y, car, pedals, mode) * scale * y).clamp(-LIMIT, LIMIT);
        let step = self.rate(y, car, dt, mode) * scale * dt;
        let out = target.max(previous - step).min(previous + step);
        self.word = ((out * WORD_TURN) as i32 / 360) as u16;
        self.held.push(y, self.clock);
        self.last = y;
        self.radians()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 30.0;

    fn car(speed: f32) -> Car {
        Car {
            speed,
            velocity: speed.abs(),
            scale: 1.0,
            top_speed: 70.0,
            ..Car::default()
        }
    }

    /// The mean keeps only the window's seconds.
    #[test]
    fn the_mean_keeps_its_window() {
        let mut window = Window::<4>::new(0.15);
        window.push(1.0, 0.1);
        window.push(0.0, 0.2);
        assert_eq!(window.mean, 0.5);
        window.push(0.5, 0.3);
        // 0.1 is older than 0.15 at 0.3.
        assert_eq!(window.mean, 0.25);
        window.push(0.5, 0.4);
        window.push(0.5, 0.5);
        window.push(0.5, 0.6);
        assert_eq!(window.mean, 0.5);
    }

    /// The word is a turn in 65,536, truncated, and reads back signed.
    #[test]
    fn the_word_is_a_signed_turn() {
        let mut steering = Steering::default();
        steering.word = ((-10.0 * WORD_TURN) as i32 / 360) as u16;
        assert_eq!(steering.word, (65536 - 1820) as u16);
        assert!((steering.degrees() + 10.0).abs() < 0.01);
    }

    /// A full stick held at rest: the wheels go to 45 degrees at the
    /// rate's limit, not at once.
    #[test]
    fn a_full_stick_turns_at_the_rate() {
        let mut steering = Steering::default();
        let first = steering.frame(1.0, DT, car(0.0), Pedals::default(), Mode::default());
        // 180 a second, times the stick's speed's gain (3.1 a frame from
        // rest), its mean over the first frame alone: 18.6 degrees.
        assert!((first.to_degrees() - 180.0 * 3.1 * DT).abs() < 0.01);
        let mut angle = first;
        for _ in 0..30 {
            angle = steering.frame(1.0, DT, car(0.0), Pedals::default(), Mode::default());
        }
        assert!((angle.to_degrees() - 45.0).abs() < 0.01);
    }

    /// At speed the lock falls: 20 m/s, no pedals, a full stick held is
    /// 18.75 x (1 + 0.90 x 0.5) x 1.35, about 37 degrees.
    #[test]
    fn the_lock_falls_with_speed() {
        let mut steering = Steering::default();
        let mut angle = 0.0;
        for _ in 0..90 {
            angle = steering.frame(1.0, DT, car(20.0), Pedals::default(), Mode::default());
        }
        let base = table(&LOCK, 0.0, 160.0, 20.0);
        let lift = table(&LIFT, 0.0, 160.0, 20.0);
        let want = base * (1.0 + lift * 0.5) * 1.35;
        assert!(
            (angle.to_degrees() - want).abs() < 0.02,
            "{}",
            angle.to_degrees()
        );
        // The gas held takes the pedals' share to 0: the lock is the base,
        // but the lock kept while the stick is held stays.
        for _ in 0..30 {
            angle = steering.frame(
                1.0,
                DT,
                car(20.0),
                Pedals {
                    gas: 1.0,
                    ..Pedals::default()
                },
                Mode::default(),
            );
        }
        assert!((angle.to_degrees() - want).abs() < 0.02);
        // Let go and taken again, the gas held: the base times 1.35.
        for _ in 0..30 {
            steering.frame(0.0, DT, car(20.0), Pedals::default(), Mode::default());
        }
        for _ in 0..90 {
            angle = steering.frame(
                1.0,
                DT,
                car(20.0),
                Pedals {
                    gas: 1.0,
                    ..Pedals::default()
                },
                Mode::default(),
            );
        }
        assert!((angle.to_degrees() - base * 1.35).abs() < 0.02);
    }

    /// Into a slide past the lock the stick may steer the slip's share.
    #[test]
    fn into_a_slide_the_slip_is_the_lock() {
        let mut steering = Steering::default();
        let sliding = Car {
            slip: -30f32.to_radians(),
            ..car(20.0)
        };
        let mut angle = 0.0;
        for _ in 0..60 {
            angle = steering.frame(1.0, DT, sliding, Pedals::default(), Mode::default());
        }
        // The slip's 30 times 0.95: past 45 x 0.95 no, so 28.5.
        assert!(
            (angle.to_degrees() - 28.5).abs() < 0.02,
            "{}",
            angle.to_degrees()
        );
        // A drift's share at the full stick is 1.
        let mut steering = Steering::default();
        let drift = Mode {
            drift: true,
            ..Mode::default()
        };
        for _ in 0..60 {
            angle = steering.frame(1.0, DT, sliding, Pedals::default(), drift);
        }
        assert!(
            (angle.to_degrees() - 30.0).abs() < 0.02,
            "{}",
            angle.to_degrees()
        );
    }

    /// Just after touching another car at speed the lock is a fifth,
    /// coming back over 0.7 s; not in a drift.
    #[test]
    fn a_touch_takes_the_lock() {
        let run = |since: Option<f32>, mode: Mode| {
            let mut steering = Steering::default();
            let mut angle = 0.0;
            for _ in 0..90 {
                angle = steering.frame(
                    1.0,
                    DT,
                    Car {
                        since_contact: since,
                        ..car(60.0)
                    },
                    Pedals::default(),
                    mode,
                );
            }
            angle
        };
        let free = run(None, Mode::default());
        let touched = run(Some(0.0), Mode::default());
        // f = 60 / 49 held to 1: the lock times g, 0.2.
        assert!((touched / free - 0.2).abs() < 0.01, "{}", touched / free);
        let drift = Mode {
            drift: true,
            ..Mode::default()
        };
        assert_eq!(run(Some(0.0), drift), run(None, drift));
    }

    /// The stick's sign is the car's turn: positive to the left, and the
    /// car's yaw then grows positive, so a drift's gain on the yaw's
    /// acceleration is for a stick asking the way the car is turning.
    #[test]
    fn a_left_stick_turns_the_car_left() {
        use crate::vita_vehicle::{self, tests::*, DriveInput};
        let config = canon_config();
        let mut state = rolling(&config, 15.0);
        let ground = [Some(-0.30f32); 4];
        let mut steering = Steering::default();
        let mut gained = false;
        for _ in 0..30 {
            let before = state.yaw_rate;
            let angle = steering.frame(
                1.0,
                DT,
                Car {
                    speed: state.longitudinal_speed,
                    velocity: state.speed(),
                    yaw_rate: state.yaw_rate,
                    scale: 1.0,
                    top_speed: 70.0,
                    ..Car::default()
                },
                Pedals::default(),
                Mode::default(),
            );
            let input = DriveInput {
                steer_angle: Some(angle),
                ..DriveInput::default()
            };
            for _ in 0..4 {
                vita_vehicle::step(&mut state, &config, input, ground, DT / 4.0);
            }
            gained |= state.yaw_rate > before;
        }
        assert!(state.yaw_rate > 0.1, "{}", state.yaw_rate);
        assert!(gained);
    }
}
