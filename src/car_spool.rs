//! The turbo's spool as the boost gauge reads it (item 93, run 0060's mark:
//! it starts on idle at zero and only goes down on a lift off the throttle
//! with the engine revved up): `0x5A0F30`, which `Engine::Update`
//! (`0x5AA760`) runs every step after the limiter, and whose `Engine+0x9C`
//! `0x5ECEC0` hands the HUD's dial (FENG.md 4.3). The turbo's torque is not
//! in it: the setup adds the whole turbo curve into the engine's
//! (`0x5A6E30`, `car_driveline::find_turbo_curve`), so the spool moves only
//! the needle.
//!
//! `Engine+0x98` is the turbo curve's peak in kN m (`0x457B00`, called by
//! `Engine::Init` `0x5AA5A0`); an engine whose peak is not above 0 runs no
//! spool, and `0x5ECEC0` hides the gauge. The spool's size is that peak over
//! 0.19 (`0x7A18E4`) and its vacuum a quarter of the size below zero
//! (`0x7A18E8`). Its three states (`Engine+0xA0`):
//!
//! - **0, off the throttle**: the vacuum in proportion to the revs, none at
//!   idle and all of it from half the rev range up. A throttle of 0.3
//!   (`0x7A18EC`) moves it to 1, the throttle being `0x5942E0`'s: the pedal
//!   times the clutch, none while the limiter is latched.
//! - **1, on it**: the boost climbs by twice the revs times the throttle a
//!   second (`0x7A18F0`), up to the size. Under 0.3 it goes to 2, unless the
//!   limiter holds it, when the boost stays.
//! - **2, let go**: the needle drops to the vacuum and flutters about it,
//!   `0.015 (released / size) / t cos(6.5 (t + 1.1)^4)` (`0x7A18FC`,
//!   `0x7A1900`, `0x787598`; the engine's sine at `x + pi/2`, `0x43C350`),
//!   held between twice the vacuum and the boost it had, `t` the seconds
//!   since. Back to 0 once a swing is under 0.15 (`0x7A18F4`) or after
//!   0.5 s (`0x7A18F8`).

/// `0x7A18E4`: the turbo's peak, kN m, that makes a size of 1.
pub const SIZE_PEAK: f32 = 0.19;
/// `0x7A18E8`: the vacuum's share of the size.
pub const VACUUM_SHARE: f32 = 0.25;
/// `0x7A18EC`: the throttle that spools.
pub const THROTTLE_ON: f32 = 0.3;
/// `0x7A18F0`: the climb, per second, times the revs and the throttle.
pub const CHARGE_RATE: f32 = 2.0;
/// `0x787598`, `0x7A1900`: the flutter's `6.5 (t + 1.1)^4`.
const FLUTTER_OFFSET: f32 = 1.1;
const FLUTTER_RATE: f32 = 6.5;
/// `0x7A18FC`: the flutter's height.
const FLUTTER_SCALE: f32 = 0.015;
/// `0x7A18F4`: the smallest swing that keeps it fluttering.
const FLUTTER_SETTLE: f32 = 0.15;
/// `0x7A18F8`: the longest flutter, seconds.
const FLUTTER_LONGEST: f32 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spool {
    /// `+0x9C`: what the gauge reads, -1 to 1 on its dial.
    boost: f32,
    /// `+0xA0`.
    state: u8,
    /// `+0xA4`: the boost when the throttle went.
    released: f32,
    /// `+0xA8`: seconds since, while it flutters.
    since: f32,
    /// `+0xAC`: the flutter's last swing's end, 0 before the first.
    extreme: f32,
}

impl Spool {
    /// The boost the gauge reads.
    pub fn boost(&self) -> f32 {
        self.boost
    }

    /// One step of `dt` seconds for an engine whose turbo peaks at
    /// `peak` kN m, turning `revs` of the way from idle to the limiter, with
    /// `throttle` the pedal times the clutch and `limiter` latched.
    pub fn step(&mut self, peak: f32, revs: f32, throttle: f32, limiter: bool, dt: f32) {
        if !(peak > 0.0) || dt == 0.0 {
            return;
        }
        let revs = revs.clamp(0.0, 1.0);
        let size = peak / SIZE_PEAK;
        let vacuum = -(VACUUM_SHARE * size);
        // `0x5942E0`: nothing while the limiter is latched.
        let throttle = if limiter { 0.0 } else { throttle };
        match self.state {
            0 => {
                if throttle >= THROTTLE_ON {
                    self.state = 1;
                    return;
                }
                self.boost = (2.0 * revs).min(1.0) * vacuum;
            }
            1 => {
                if throttle >= THROTTLE_ON {
                    self.boost = size.min(revs * throttle.min(1.0) * CHARGE_RATE * dt + self.boost);
                    return;
                }
                if !limiter {
                    self.state = 2;
                    self.since = dt;
                    self.released = self.boost;
                }
            }
            _ => {
                let t = self.since;
                let wave = (FLUTTER_RATE * (t + FLUTTER_OFFSET).powi(4)).cos();
                let value = (self.released / size / t * FLUTTER_SCALE * wave + vacuum)
                    .max(vacuum + vacuum)
                    .min(self.released);
                let mut settled = false;
                if self.extreme == 0.0 {
                    self.extreme = value;
                } else if (self.boost < value && value < self.extreme)
                    || (value < self.boost && self.extreme < value)
                {
                    if (self.boost - self.extreme).abs() >= FLUTTER_SETTLE {
                        self.extreme = self.boost;
                    } else {
                        settled = true;
                    }
                }
                self.since += dt;
                self.boost = value;
                if settled || self.since > FLUTTER_LONGEST {
                    self.state = 0;
                    self.extreme = 0.0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn run(spool: &mut Spool, peak: f32, revs: f32, throttle: f32, seconds: f32) -> Vec<f32> {
        let mut out = Vec::new();
        let mut t = 0.0;
        while t < seconds {
            spool.step(peak, revs, throttle, false, DT);
            out.push(spool.boost());
            t += DT;
        }
        out
    }

    /// At idle off the throttle the needle rests at zero; revved off the
    /// throttle it sits in the vacuum, a quarter of the size, all of it from
    /// half the rev range.
    #[test]
    fn idle_reads_zero_and_revs_off_the_throttle_pull_a_vacuum() {
        let peak = 0.19;
        let mut spool = Spool::default();
        run(&mut spool, peak, 0.0, 0.0, 1.0);
        assert_eq!(spool.boost(), 0.0);
        run(&mut spool, peak, 0.25, 0.0, 0.1);
        assert!((spool.boost() + 0.125).abs() < 1e-6, "{}", spool.boost());
        run(&mut spool, peak, 0.8, 0.0, 0.1);
        assert!((spool.boost() + 0.25).abs() < 1e-6);
        // No turbo: no spool.
        let mut none = Spool::default();
        run(&mut none, 0.0, 0.8, 1.0, 1.0);
        assert_eq!(none.boost(), 0.0);
    }

    /// On the throttle it climbs at twice the revs a second to the size,
    /// slower than it falls: from the vacuum at three quarters of the revs
    /// it takes about 0.8 s to full.
    #[test]
    fn the_boost_charges_slower_than_it_drops() {
        let peak = 0.19;
        let mut spool = Spool::default();
        run(&mut spool, peak, 0.75, 0.0, 0.2);
        let climb = run(&mut spool, peak, 0.75, 1.0, 1.5);
        let full = climb.iter().position(|&b| b >= 1.0 - 1e-6).expect("full") as f32 * DT;
        assert!((0.75..0.9).contains(&full), "full after {full} s");
        assert!(climb.iter().all(|&b| b <= 1.0 + 1e-6));
        // Let go at full: it is down near the vacuum within a tenth of a
        // second, fluttering between twice the vacuum and what it had.
        let drop = run(&mut spool, peak, 0.75, 0.0, 0.6);
        assert!(drop[..6].iter().any(|&b| b < 0.0), "{:?}", &drop[..6]);
        assert!(drop
            .iter()
            .all(|&b| (-0.5 - 1e-6..=1.0 + 1e-6).contains(&b)));
        // Back to the vacuum the revs pull once the flutter settles.
        assert!(
            (drop.last().unwrap() + 0.25).abs() < 1e-6,
            "{:?}",
            drop.last()
        );
        assert_eq!(spool.state, 0);
    }

    /// The stock turbo cars' peaks, and so the dial's reach: a quarter to
    /// two thirds of full boost, and a quarter of that below zero at most.
    #[test]
    fn the_stock_turbos_reach_part_of_the_dial() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let peak = |car: &str| {
            crate::car_driveline::find_turbo_curve(&globalb, car)
                .expect("record")
                .iter()
                .fold(0.0f32, |peak, value| peak.max(*value))
                / 1000.0
        };
        assert_eq!(peak("240SX"), 0.0);
        for car in [
            "GOLF",
            "ECLIPSE",
            "3000GT",
            "SKYLINE",
            "LANCEREVO8",
            "RX7",
            "IMPREZAWRX",
        ] {
            let size = peak(car) / SIZE_PEAK;
            eprintln!(
                "{car}: peak {:.3} kN m, full boost {size:.2} on the dial",
                peak(car)
            );
            assert!(size > 0.1 && size <= 1.0, "{car} {size}");
        }
    }

    /// Latched on the limiter the throttle does not count, and the boost is
    /// held rather than dropped.
    #[test]
    fn the_limiter_holds_the_boost() {
        let peak = 0.12;
        let mut spool = Spool::default();
        run(&mut spool, peak, 1.0, 1.0, 2.0);
        let full = spool.boost();
        assert!((full - peak / SIZE_PEAK).abs() < 1e-6);
        for _ in 0..30 {
            spool.step(peak, 1.0, 1.0, true, DT);
        }
        assert_eq!(spool.boost(), full);
        assert_eq!(spool.state, 1);
    }
}
