//! A car's ghosting after a reset (N38, ours at 0.2; item 56): for two
//! seconds after a reset the car passes through the other cars, held so
//! while it still overlaps one, and blinks (`tools/research-next/`
//! `n38_timer_spec.json`, `n38_collision_spec.json`).
//!
//! **The timer** (`car+0x974` stamp, `+0x978` seconds): a reset sets it
//! (`0x5FBED0`'s fourth argument through `0x5EBF70`; a zero request is the
//! default 2.0 of `0x7A55C4`, a negative one is kept). It is running while
//! the stamp is valid (neither 0 nor `0x7FFFFFFF`) and the signed, wrapped
//! ticks since it times `0x784268` (an f32 a hair over 1/4000, so 8,000
//! ticks at 2.0 is past) stay under the seconds, with no floor: a stamp
//! ahead of the clock still runs (`0x5EBFA0`).
//!
//! **The hold** (`0x601525`): while it runs, past its last half second
//! (`0x8021D0`; the elapsed stored as an f32 first), a contact stamped
//! within the last half second pushes the stamp on by 2,000 ticks
//! (`0x4AE7B0`'s `trunc(0.5 x 4000 + 0.5)`). Expired, it stays expired.
//!
//! **What it skips** (`0x5AEEA0`, `0x5B5050`): at an overlap the pair's
//! physical response is skipped when either car's timer runs (or its byte
//! `+0x998`, the race-over ghost: `0x606CB0`'s third argument, an AI car
//! out of a Lap KO or done in an outrun) and both bodies are dynamic:
//! racers, traffic and props already loose. Both cars are stamped with the
//! clock (`+0x13C`), a prop is not. Fixed walls, the ground and resting
//! props keep their contact: nothing turns the world off.
//!
//! **The blink** (`0x5EBFF0`, `0x60D4F0`): a view whose bit is in `+0x5B0`
//! never blinks it; otherwise the timer running (or the view's bit in
//! `+0x5B8`) blinks the car with the frame counter's low bit while the
//! frame's time step is over 0.001 s (`0x78435C`): not while paused. A car
//! whose race is over (`+0x998`) is hidden once it stops blinking: it
//! blinks for its 2 s timer (`0x7A55C0`), then is not drawn.
//!
//! The clock is `0x86518C`'s 4,000 ticks a second, `car_contact`'s.

/// `0x784268`: seconds per tick, as the original's f32.
pub const SCALE: f32 = f32::from_bits(0x3983_126F);
/// `0x7A55C0`: the race-over ghost's timer, set with `+0x998`.
pub const RACE_OVER_SECONDS: f32 = 2.0;
/// `0x7A55C4`: a zero request's seconds.
pub const DEFAULT_SECONDS: f32 = 2.0;
/// `0x8021D0`: the hold's window.
pub const WINDOW_SECONDS: f32 = 0.5;
/// `0x4AE7B0` of the window: the hold's push.
pub const HOLD_TICKS: u32 = 2_000;
/// `0x78435C`: the time step under which nothing blinks.
pub const BLINK_STEP: f32 = f32::from_bits(0x3A83_126F);

const INVALID: u32 = 0x7FFF_FFFF;

fn valid(stamp: u32) -> bool {
    stamp != 0 && stamp != INVALID
}

/// The signed, wrapped ticks from `stamp` to `now`, in seconds, unrounded
/// (the x87's `FILD` and `FMUL`).
fn seconds(now: u32, stamp: u32) -> f64 {
    f64::from(now.wrapping_sub(stamp) as i32) * f64::from(SCALE)
}

/// A car's reset timer, `+0x974` and `+0x978`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timer {
    pub stamp: u32,
    pub seconds: f32,
}

impl Timer {
    /// `0x5EBF70`.
    pub fn set(&mut self, now: u32, request: f32) {
        self.stamp = now;
        self.seconds = if request == 0.0 {
            DEFAULT_SECONDS
        } else {
            request
        };
    }

    /// `0x5FBED0` with no ghost asked: the stamp cleared.
    pub fn clear(&mut self) {
        self.stamp = 0;
    }

    /// `0x5EBFA0`.
    pub fn running(&self, now: u32) -> bool {
        valid(self.stamp) && seconds(now, self.stamp) < f64::from(self.seconds)
    }

    /// `0x601525`: the hold, given the car body's last contact stamp
    /// (`+0x13C`). True when it pushed the stamp on.
    pub fn hold(&mut self, now: u32, contact: u32) -> bool {
        if !self.running(now) || !valid(contact) {
            return false;
        }
        let elapsed = seconds(now, self.stamp) as f32;
        if !(f64::from(self.seconds) - f64::from(WINDOW_SECONDS) < f64::from(elapsed)) {
            return false;
        }
        let age = seconds(now, contact);
        if !(0.0..f64::from(WINDOW_SECONDS)).contains(&age) {
            return false;
        }
        self.stamp = self.stamp.wrapping_add(HOLD_TICKS);
        true
    }

    /// `0x5AEEA0`: the body's special state, the timer or the result flag.
    pub fn special(&self, now: u32, flag998: bool) -> bool {
        self.running(now) || flag998
    }

    /// `0x5EBFF0`: whether `view` blinks the car (`mask` is `+0x5B0`,
    /// `force` `+0x5B8`).
    pub fn blinks_in(&self, now: u32, view: u32, mask: u32, force: u32) -> bool {
        let bit = 1u32.checked_shl(view).unwrap_or(0);
        if mask & bit != 0 {
            return false;
        }
        self.running(now) || force & bit != 0
    }
}

/// `0x60D4F0` from `0x60D527`: the car drawn this frame. `blinking` is
/// [`Timer::blinks_in`], `race_over` the car's `+0x998`, `frame` the frame
/// counter (`0x870818`), `step` the frame's time step (`0x865154`). While it
/// blinks an odd frame is hidden; otherwise the race-over flag hides it.
/// The head's online camera override (`+0x234`) is left out.
pub fn drawn(blinking: bool, race_over: bool, frame: u32, step: f32) -> bool {
    let hidden = if blinking && step.abs() > BLINK_STEP {
        frame & 1 == 1
    } else {
        race_over
    };
    !hidden
}

/// What a body is to the collector (`+0x11` its kind, `+0x12` dynamic).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    pub car: bool,
    pub dynamic: bool,
}

impl Body {
    pub const CAR: Body = Body {
        car: true,
        dynamic: true,
    };
    pub const LOOSE_PROP: Body = Body {
        car: false,
        dynamic: true,
    };
    pub const FIXED: Body = Body {
        car: false,
        dynamic: false,
    };
}

/// `0x5B51CC..0x5B5233` at an overlap: whether the response is skipped,
/// and the contact stamps written to the two bodies (`+0x13C`, a car's
/// only).
pub fn suppress(special: [bool; 2], bodies: [Body; 2], now: u32) -> (bool, [Option<u32>; 2]) {
    if !(special[0] || special[1]) || !(bodies[0].dynamic && bodies[1].dynamic) {
        return (false, [None, None]);
    }
    let stamp = |body: Body| body.car.then_some(now);
    (true, [stamp(bodies[0]), stamp(bodies[1])])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_constants_are_the_executables() {
        assert_eq!(f64::from(SCALE), 0.0002500000118743628);
        assert_eq!(f64::from(BLINK_STEP), 0.0010000000474974513);
        assert_eq!(
            (f64::from(WINDOW_SECONDS) * 4000.0 + 0.5).trunc() as u32,
            HOLD_TICKS
        );
    }

    #[test]
    fn a_reset_ghosts_two_seconds_and_a_held_overlap_keeps_it() {
        let mut timer = Timer::default();
        timer.set(10_000, 0.0);
        assert!(timer.running(17_999));
        assert!(!timer.running(18_000));
        // Still touching at 1.6 s: half a second more.
        assert!(timer.hold(16_400, 16_400));
        assert!(timer.running(19_999));
        assert!(!timer.running(20_000));
    }

    #[test]
    fn the_blink_is_every_other_frame_while_the_world_runs() {
        assert!(drawn(true, false, 2, 1.0 / 30.0));
        assert!(!drawn(true, false, 3, 1.0 / 30.0));
        assert!(drawn(true, false, 2, 0.0));
        assert!(drawn(false, false, 2, 1.0 / 30.0));
    }

    /// The race-over flag hides the car once it stops blinking, and while
    /// paused (`0x60D527..0x60D569`).
    #[test]
    fn a_race_over_car_blinks_then_hides() {
        assert!(!drawn(false, true, 2, 1.0 / 30.0));
        assert!(drawn(true, true, 2, 1.0 / 30.0));
        assert!(!drawn(true, true, 3, 1.0 / 30.0));
        assert!(!drawn(true, true, 2, 0.0));
        assert!(drawn(false, false, 3, 1.0 / 30.0));
    }
}
