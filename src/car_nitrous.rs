//! Nitrous: the bottle, its stages and what firing it adds
//! (`tools/research-run43/BODYSHOP_NOS.md` section B). Addresses are virtual
//! addresses in `SPEED2.EXE`, logic and compiled constants; the
//! bottle's size is the car's record, upgraded by the Performance page's
//! nitrous part (`car_upgrades`).
//!
//! The player's button fires on its press and while it is held (`0x7FBEDC`
//! is 1, so `0x592500` stops it on release), and only with something in the
//! bottle (`0x59FAF0`): the input sends the action only when the button
//! changes (`0x571C70`, the NOS mapping's detector, which compares the
//! value with the last one sent), and the press (`0x602BD0`'s `0xA3`) is
//! the one place the player's bottle is engaged, so a bottle emptied with
//! the button held, then refilled, waits for the next press
//! ([`Bottle::button`]). A racer's controller asks every frame (`0x420810`,
//! [`Bottle::step`]). Firing
//! drains a second a second (`0x592480`), boosting or purging alike, and stops
//! at empty (`0x59FA30`). The stage is 1, 2 or 3 as the fill passes 0, 1.4 and
//! 1.7 (`0x7A1790`), so a bottle filled to its capacity is always stage 1:
//! the engine's torque gains `table x throttle x factor x [1, 1.4, 1.7]`,
//! the table the same nine points for every car (`0x7FBF38`, 150 to 500 N m
//! from idle to the redline; `car_driveline::DrivelineSpec::nitrous_at`,
//! `tools/research-run46-51/SHOPS2.md` 1.6) and not the car's own curve
//! (`0x594300`), and each wheel's grip is multiplied by `[1, 1.4, 1.7]`
//! (`0x5A4D80`), which is nothing at stage 1.
//!
//! The bottle is full when the car is built and whenever its capacity
//! changes (`0x591CD0`); a reset does not refill it (`0x59F880` fills only
//! a bottle with no capacity yet). The refill is the style points'
//! (`0x592640` from `0x6016A0`, `car_style`), on unless the race turns it
//! off (`0x89E7E7`: 1 from `0x5ED5F0`, 0 in a drift and Street X,
//! `0x53F830`, `0x53F370`), free roam included.
//!
//! The flame and the purge (CARFX 10 and 13), the tail-lamp trails, the
//! camera shake and the banks' sounds are `main.rs`'s.

/// `0x7A178C`: the refill's factor past a full bottle.
pub const OVERFILL_FACTOR: f32 = 1.0;

/// The fills over which the stages start (`0x7A1790`).
pub const STAGE_FILLS: [f32; 3] = [0.0, 1.4, 1.7];
/// The torque multipliers by stage (`0x7A1798`).
pub const TORQUE_STAGES: [f32; 3] = [1.0, 1.4, 1.7];
/// The grip multipliers by stage (`0x7A17A4`).
pub const GRIP_STAGES: [f32; 3] = [1.0, 1.4, 1.7];
/// Firing counts as boosting over this throttle (`0x78435C`) and this speed,
/// 5 mph (`0x7A5660`); otherwise it purges.
pub const BOOST_THROTTLE: f32 = 0.001;
pub const BOOST_SPEED: f32 = 5.0 / 2.237;

/// The record's lanes, as `car_upgrades` leaves them: the capacity in seconds
/// (`+0x3B0`, moved toward `+0x690` by the fitted part's amount) and the
/// torque factor (`+0x3BC`, set to `+0x69C` by the part).
const CAPACITY_AT: usize = 0x3B0;
const FACTOR_AT: usize = 0x3BC;

/// A car's bottle and torque factor, out of its (upgraded) record.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Setup {
    /// Seconds of firing a full bottle holds: 2, 4 or 6 with the Street, Pro
    /// or Extreme part, 0 with none.
    pub capacity: f32,
    pub factor: f32,
}

impl Setup {
    /// From a car's record in an uncompressed `GLOBALB.BUN`, or out of
    /// `car_upgrades::upgraded_bundle`'s bundle of one.
    pub fn find(globalb: &[u8], car_name: &str) -> Option<Self> {
        let record = crate::car_suspension::find_record(globalb, car_name)?;
        Self::from_record(globalb.get(record..)?)
    }

    /// From a car's record itself, as the race builds it: an opponent's
    /// (`ai_nitrous`), a drift's or Street X's emptied (`test_track::race_mode`).
    pub fn from_record(record: &[u8]) -> Option<Self> {
        let f = |at: usize| {
            record
                .get(at..at + 4)
                .and_then(|bytes| bytes.try_into().ok())
                .map(f32::from_le_bytes)
        };
        let setup = Setup {
            capacity: f(CAPACITY_AT)?,
            factor: f(FACTOR_AT)?,
        };
        (setup.capacity.is_finite() && setup.factor.is_finite()).then_some(setup)
    }
}

/// The bottle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bottle {
    setup: Setup,
    /// Seconds left.
    charge: f32,
    firing: bool,
    /// The player's button as last read ([`Bottle::button`]): the value the
    /// input's detector compares the next with (`0x571C70`'s `+0x18`).
    held: bool,
}

impl Bottle {
    /// Full, as a car is built.
    pub fn new(setup: Setup) -> Self {
        Self {
            setup,
            charge: setup.capacity.max(0.0),
            firing: false,
            held: false,
        }
    }

    /// A new setup: a changed capacity fills the bottle (`0x5F6C20`), and
    /// anything else keeps what is left.
    pub fn refit(&mut self, setup: Setup) {
        if setup.capacity != self.setup.capacity {
            *self = Self::new(setup);
        } else {
            self.setup = setup;
        }
    }

    pub fn setup(&self) -> Setup {
        self.setup
    }

    /// Full again, as a race starts with the car built for it (a restart
    /// reloads the race; a reset's `0x59F880` fills only a bottle with no
    /// capacity yet). A test run's restart takes it (item 129, ours). Free
    /// roam's refill is the style points' ([`Bottle::refill_by`]).
    pub fn refill(&mut self) {
        *self = Self::new(self.setup);
    }

    /// `0x592640`: the fill moved by `delta`, a share of the bottle (style
    /// points' refill, `car_style`): up to full at factor 1, past it toward
    /// twice full at `0x7A178C`'s (1 in the image); down from over full to
    /// full, then toward empty. Each write is the remaining ticks
    /// `trunc((seconds + amount x factor x capacity) x 4000 + 0.5)`. No
    /// bottle, nothing.
    pub fn refill_by(&mut self, delta: f32) {
        let capacity = f64::from(self.setup.capacity.max(0.0));
        if capacity <= 0.0 || delta == 0.0 && self.fill() <= 1.0 {
            return;
        }
        let mut ratio = f64::from(self.fill());
        let mut left = f64::from(delta);
        let write = |charge: &mut f32, amount: f64, factor: f64| {
            let ticks = ((f64::from(*charge) + amount * factor * capacity) * 4000.0 + 0.5).trunc();
            *charge = (ticks / 4000.0).max(0.0) as f32;
        };
        if delta > 0.0 {
            if ratio < 1.0 {
                let amount = (1.0 - ratio).min(left);
                write(&mut self.charge, amount, 1.0);
                ratio += amount;
                left -= amount;
            }
            if left > 0.0 {
                write(
                    &mut self.charge,
                    (2.0 - ratio).min(f64::from(left as f32)),
                    f64::from(OVERFILL_FACTOR),
                );
            }
        } else {
            if ratio > 1.0 {
                let amount = (1.0 - ratio).max(left);
                write(&mut self.charge, amount, f64::from(OVERFILL_FACTOR));
                ratio += amount;
                left -= amount;
            }
            if left < 0.0 {
                write(&mut self.charge, (-ratio).max(f64::from(left as f32)), 1.0);
            }
        }
    }

    pub fn firing(&self) -> bool {
        self.firing
    }

    /// Seconds left.
    pub fn charge(&self) -> f32 {
        self.charge
    }

    /// The charge over the capacity (`0x5925B0`); 0 with no bottle.
    pub fn fill(&self) -> f32 {
        if self.setup.capacity > 0.0 {
            self.charge / self.setup.capacity
        } else {
            0.0
        }
    }

    /// One frame of a racer's controller, `held` its request: it engages
    /// an inactive bottle whenever asked with something left (`0x420810`'s
    /// `0x59FAF0`), lets go when not asked, and drains while it fires.
    pub fn step(&mut self, held: bool, dt: f32) {
        if held && !self.firing && self.charge > 0.0 {
            self.firing = true;
        } else if !held {
            self.firing = false;
        }
        self.drain(dt);
    }

    /// One frame of the player's button, `held` as the pad reads it: the
    /// input sends the action only when the button changes (`0x571C70`), so
    /// the bottle engages on the press with something left (`0x602BD0`'s
    /// `0xA3`: `0x5EB560`, then `0x59FAF0`), stops on the release
    /// (`0x592500`) and drains while it fires. Held on past an empty
    /// bottle, a refill does not fire it again before the next press.
    /// True on the frame a press engages it: the press's own moment, where
    /// the original awards the purge's style (`0x56ED10(0xF)` when
    /// `0x5ECDB0` reads purging).
    pub fn button(&mut self, held: bool, dt: f32) -> bool {
        let pressed = held && !self.held;
        self.held = held;
        let engaged = pressed && !self.firing && self.charge > 0.0;
        if engaged {
            self.firing = true;
        } else if !held {
            self.firing = false;
        }
        self.drain(dt);
        engaged
    }

    /// The drain while firing (`0x592480`), stopped at empty (`0x59FA30`).
    fn drain(&mut self, dt: f32) {
        if self.firing {
            self.charge -= dt.max(0.0);
            if self.charge <= 0.0 {
                self.charge = 0.0;
                self.firing = false;
            }
        }
    }

    /// A LAN racer's bottle as its console sends it (`0x5F8900`: stopped,
    /// `0x592500`, its seconds left written, fired again while its flag is
    /// up, `0x59FAF0`): `charge` seconds, at most twice full.
    pub fn remote(&mut self, firing: bool, charge: f32) {
        self.charge = if charge.is_finite() {
            charge.clamp(0.0, 2.0 * self.setup.capacity.max(0.0))
        } else {
            0.0
        };
        self.firing = firing && self.charge > 0.0;
    }

    /// 0 when not firing, else 1 to 3 by the fill (`0x59FA30`).
    pub fn stage(&self) -> usize {
        if !self.firing {
            return 0;
        }
        let fill = self.fill();
        STAGE_FILLS.iter().filter(|&&from| fill > from).count()
    }

    /// What firing multiplies the nitrous's torque table by: `factor x [1,
    /// 1.4, 1.7]`, 0 when not firing.
    pub fn torque_boost(&self) -> f32 {
        match self.stage() {
            0 => 0.0,
            stage => self.setup.factor * TORQUE_STAGES[stage - 1],
        }
    }

    /// The wheels' grip multiplier (`0x5A4D80`), 1 unless a bottle filled
    /// past 1.4 of its size, which the style points' refill does, fires.
    pub fn grip_scale(&self) -> f32 {
        match self.stage() {
            0 => 1.0,
            stage => GRIP_STAGES[stage - 1],
        }
    }

    /// Whether firing boosts rather than purges (`0x5ECDB0`): `throttle` the
    /// driver's gas (`D+0x20C`, the reverse pedal when reversing), over
    /// 0.001 either way, and `speed` the car's (`C+0x430`) at 5 mph or
    /// more.
    pub fn boosting(&self, throttle: f32, speed: f32) -> bool {
        self.firing && throttle.abs() > BOOST_THROTTLE && speed >= BOOST_SPEED
    }
}

/// The start line's backfire (item 115, `0x5F5730`: flame
/// puffs and pops when doing some blips): a car in neutral with the turbo
/// at Pro or better (`0x5995E0(4)`, at least `0x7844C0`'s 2.0) arms while
/// its revs are at or under half of its limiter less its idle (`0x7A5630`),
/// and fires once as they reach three quarters of it (`0x7A562C`): car
/// effect 10, the nitrous's flame, at the turbo's level times `0x7A5D34`'s
/// 0.2857, and the car's sound request 9 (its bank not traced). Not in
/// neutral the arming is kept, as the original's `+0x924` is. The flag at
/// `+0x10 -> +0x328` that adds 0.5 to the level is not read, taken as clear.
///
/// And a gear change's, on the same turbo with the same flame and request
/// ([`Backfire::change`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Backfire {
    armed: bool,
    change: Option<LastChange>,
}

/// What a car's last update left for its gear change's flame: its gear
/// (`+0x4D0`), its clutch (`+0x4D4`) and the seconds since its gear last
/// changed (`+0x9D8`, the original's a stamp of the game's clock).
#[derive(Clone, Copy, Debug, PartialEq)]
struct LastChange {
    gear: i32,
    clutch: bool,
    since: f32,
}

/// What a gear change's flame reads of a car each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChangeReading {
    /// `car+0x434`: 0 reverse, 1 neutral, 2 first.
    pub gear: i32,
    /// The clutch in (`car+0x448`, `DriveTrain::clutched`) on full physics
    /// (`car+0x28` 1); none on another mover, which keeps it in
    /// (`0x5A2B60` writes 1).
    pub clutch: Option<bool>,
    /// Held in neutral before the go. The original's gearbox is built in
    /// neutral and stays there until then; the port's is built in first, so
    /// its change into the hold's neutral is no change of the original's.
    pub held: bool,
}

/// `0x7844C0`, `0x7A5630`, `0x7A562C`, `0x7A5D34`.
pub const BACKFIRE_LEVEL: f32 = 2.0;
pub const BACKFIRE_ARM: f32 = 0.5;
pub const BACKFIRE_FIRE: f32 = 0.75;
pub const BACKFIRE_INTENSITY: f32 = 0.285_714_3;
/// `0x7A5618`: off full physics, the seconds past which a change after the
/// last flames.
pub const BACKFIRE_CHANGE_SECONDS: f32 = 0.5;

impl Backfire {
    /// One frame: the flame's intensity when it fires.
    pub fn step(
        &mut self,
        neutral: bool,
        turbo_level: f32,
        rpm: f32,
        idle: f32,
        limiter: f32,
    ) -> Option<f32> {
        if !neutral || turbo_level < BACKFIRE_LEVEL {
            return None;
        }
        let span = limiter - idle;
        if !self.armed {
            self.armed = rpm <= span * BACKFIRE_ARM;
            return None;
        }
        if span * BACKFIRE_FIRE <= rpm {
            self.armed = false;
            return Some(turbo_level * BACKFIRE_INTENSITY);
        }
        None
    }

    /// A gear change's flame (`0x5EBE00`, once in each car's update): the
    /// flame's intensity when it fires, the start line's on the same turbo.
    /// On full physics a change into reverse, neutral or first fires as the
    /// gear changes, and in second or higher the clutch coming in again
    /// does, so there it is the change's end that pops (a stall's too, when
    /// the car pulls away). On another mover the gear's change fires, more
    /// than half a second after its last. No distance and no race's end
    /// gates it, where the start line's has both (`0x609CE0`).
    ///
    /// The first reading is taken as it is (ours): the original's car is
    /// built in neutral.
    pub fn change(&mut self, now: ChangeReading, turbo_level: f32, dt: f32) -> Option<f32> {
        let clutch = now.clutch.unwrap_or(true);
        let last = self.change.get_or_insert(LastChange {
            gear: now.gear,
            clutch,
            since: f32::INFINITY,
        });
        last.since += dt.max(0.0);
        let mut fires = false;
        if now.gear != last.gear {
            fires = now.clutch.is_some() || last.since > BACKFIRE_CHANGE_SECONDS;
            last.gear = now.gear;
            last.since = 0.0;
        }
        if now.clutch.is_some() && now.gear > 2 {
            fires = clutch && !last.clutch;
        }
        last.clutch = clutch;
        (fires && !now.held && turbo_level >= BACKFIRE_LEVEL)
            .then_some(turbo_level * BACKFIRE_INTENSITY)
    }
}

#[cfg(test)]
mod backfire_tests {
    use super::*;

    /// The Miata, idle 800 and limiter 8,500, an Extreme turbo, in neutral:
    /// armed at or under 3,850 rpm, a pop at 5,775 and only one a blip; no
    /// pop in gear or with a Street turbo.
    #[test]
    fn a_blip_in_neutral_pops_once() {
        let mut backfire = Backfire::default();
        let step = |b: &mut Backfire, rpm: f32| b.step(true, 3.0, rpm, 800.0, 8_500.0);
        assert_eq!(step(&mut backfire, 900.0), None);
        assert_eq!(step(&mut backfire, 5_000.0), None);
        let pop = step(&mut backfire, 6_000.0).expect("the pop");
        assert!((pop - 3.0 * 0.285_714_3).abs() < 1e-5);
        assert_eq!(step(&mut backfire, 8_000.0), None, "one a blip");
        assert_eq!(step(&mut backfire, 3_850.0), None);
        assert!(
            step(&mut backfire, 5_775.0).is_some(),
            "armed again at 3,850"
        );
        let mut street = Backfire::default();
        assert_eq!(street.step(true, 1.0, 900.0, 800.0, 8_500.0), None);
        assert_eq!(street.step(true, 1.0, 7_000.0, 800.0, 8_500.0), None);
        let mut in_gear = Backfire::default();
        assert_eq!(in_gear.step(false, 3.0, 900.0, 800.0, 8_500.0), None);
        assert_eq!(in_gear.step(false, 3.0, 7_000.0, 800.0, 8_500.0), None);
    }

    /// `0x5EBE00` on full physics: into first the gear itself, into second
    /// the clutch's return and not the gear, 0.57 Pro and 0.86 Extreme; none
    /// under Pro, in the countdown's hold or at the first reading.
    #[test]
    fn a_full_cars_change_pops_as_it_completes() {
        let dt = 1.0 / 60.0;
        let read = |gear: i32, clutch: bool| ChangeReading {
            gear,
            clutch: Some(clutch),
            held: false,
        };
        let mut car = Backfire::default();
        assert_eq!(car.change(read(2, false), 3.0, dt), None, "the first");
        assert_eq!(car.change(read(2, true), 3.0, dt), None, "first's lock");
        assert_eq!(car.change(read(2, false), 3.0, dt), None, "out");
        assert_eq!(car.change(read(3, false), 3.0, dt), None, "the ratio");
        let pop = car.change(read(3, true), 3.0, dt).expect("the lock");
        assert!((pop - 0.857).abs() < 1e-3, "{pop}");
        assert_eq!(car.change(read(3, true), 3.0, dt), None);
        // Down to first, neutral, reverse and first: each as it changes.
        for gear in [2, 1, 0, 2] {
            let pop = car.change(read(gear, false), 2.0, dt);
            assert!((pop.expect("the gear") - 0.571).abs() < 1e-3);
            assert_eq!(car.change(read(gear, true), 2.0, dt), None, "{gear}");
        }
        // A Street turbo's change is followed and pops nothing.
        assert_eq!(car.change(read(3, false), 1.0, dt), None);
        assert_eq!(car.change(read(3, true), 1.0, dt), None);
        assert_eq!(car.change(read(3, true), 3.0, dt), None);
        // The countdown's neutral pops nothing; the go's first does.
        let hold = ChangeReading {
            held: true,
            ..read(1, true)
        };
        assert_eq!(car.change(hold, 3.0, dt), None);
        assert!(car.change(read(2, false), 3.0, dt).is_some());
    }

    /// `0x5EBE00` on another mover: the gear's change, past half a second
    /// from the last, each change restarting it.
    #[test]
    fn a_movers_change_waits_half_a_second() {
        let read = |gear: i32| ChangeReading {
            gear,
            clutch: None,
            held: false,
        };
        let mut car = Backfire::default();
        assert_eq!(car.change(read(2), 2.0, 0.1), None);
        assert!(car.change(read(3), 2.0, 0.1).is_some(), "the first change");
        assert_eq!(car.change(read(2), 2.0, 0.4), None, "0.4 s after");
        assert_eq!(car.change(read(3), 2.0, 0.4), None, "0.4 s after that");
        assert_eq!(car.change(read(3), 2.0, 0.4), None);
        assert!(car.change(read(4), 2.0, 0.2).is_some(), "0.6 s after");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extreme() -> Setup {
        Setup {
            capacity: 6.0,
            factor: 0.5,
        }
    }

    /// `BODYSHOP_NOS.md` B.7, check 1: from full, half at 3 s and stopped at
    /// 6 s, stage 0.
    #[test]
    fn an_extreme_bottle_lasts_six_seconds() {
        let mut bottle = Bottle::new(extreme());
        let dt = 1.0 / 60.0;
        for _ in 0..180 {
            bottle.step(true, dt);
        }
        assert!((bottle.fill() - 0.5).abs() < 1e-3, "{}", bottle.fill());
        assert_eq!(bottle.stage(), 1);
        for _ in 0..181 {
            bottle.step(true, dt);
        }
        assert_eq!(bottle.fill(), 0.0);
        assert_eq!(bottle.stage(), 0);
        assert!(!bottle.firing());
        // Empty, the button does nothing.
        bottle.step(true, dt);
        assert!(!bottle.firing());
    }

    /// Check 3: at stage 1 the torque gains half its curve, and grip nothing;
    /// release takes it away in the same frame.
    #[test]
    fn stage_one_is_half_again_the_torque() {
        let mut bottle = Bottle::new(extreme());
        bottle.step(true, 0.01);
        assert_eq!(bottle.torque_boost(), 0.5);
        assert_eq!(bottle.grip_scale(), 1.0);
        bottle.step(false, 0.01);
        assert_eq!(bottle.torque_boost(), 0.0);
        assert!(!bottle.firing());
    }

    /// An overfilled bottle, as a race's points give, fires at the higher
    /// stages.
    #[test]
    fn the_stages_follow_the_fill() {
        let mut bottle = Bottle::new(extreme());
        bottle.charge = 6.0 * 1.8;
        bottle.step(true, 0.001);
        assert_eq!(bottle.stage(), 3);
        assert!((bottle.torque_boost() - 0.85).abs() < 1e-6);
        assert_eq!(bottle.grip_scale(), 1.7);
        bottle.charge = 6.0 * 1.5;
        assert_eq!(bottle.stage(), 2);
    }

    /// Check 4: slow or off the throttle it purges, and still drains.
    #[test]
    fn slow_it_purges() {
        let mut bottle = Bottle::new(extreme());
        bottle.step(true, 1.0);
        assert!(!bottle.boosting(1.0, 2.0));
        assert!(!bottle.boosting(0.0, 20.0));
        assert!(bottle.boosting(0.5, 20.0));
        assert!((bottle.charge() - 5.0).abs() < 1e-6);
    }

    /// The player's button (`0x571C70`, `0x602BD0`'s `0xA3`): a press fires,
    /// holding on keeps it firing to empty, and a refill while still held
    /// does not fire it again; the next press does. Pressed on an empty
    /// bottle, nothing, refilled or not, until pressed again. A racer's
    /// request (`step`) fires again as soon as there is something to fire.
    #[test]
    fn the_players_bottle_fires_on_the_press() {
        let mut bottle = Bottle::new(Setup {
            capacity: 2.0,
            factor: 0.5,
        });
        assert!(bottle.button(true, 0.1), "the press engages");
        assert!(bottle.firing());
        assert!(!bottle.button(true, 0.1), "held is no new press");
        for _ in 0..30 {
            bottle.button(true, 0.1);
        }
        assert_eq!(bottle.charge(), 0.0);
        assert!(!bottle.firing());
        // Style points pay a quarter of the bottle back, the button held.
        bottle.refill_by(0.25);
        assert!((bottle.charge() - 0.5).abs() < 1e-3);
        bottle.button(true, 0.1);
        assert!(!bottle.firing(), "held on, no new press");
        bottle.button(false, 0.1);
        assert!(bottle.button(true, 0.1), "the next press");
        assert!(bottle.firing());
        // Pressed empty, then refilled with the button still down.
        let mut empty = Bottle::new(Setup {
            capacity: 2.0,
            factor: 0.5,
        });
        empty.button(true, 3.0);
        empty.button(false, 0.0);
        assert_eq!(empty.charge(), 0.0);
        empty.button(true, 0.1);
        assert!(!empty.firing());
        empty.refill_by(0.5);
        empty.button(true, 0.1);
        assert!(!empty.firing(), "the press found it empty");
        // A racer's request fires the refill at once.
        let mut racer = empty;
        racer.step(true, 0.1);
        assert!(racer.firing());
    }

    /// A changed capacity fills the bottle; the same one keeps what is left.
    #[test]
    fn a_new_part_fills_the_bottle() {
        let mut bottle = Bottle::new(extreme());
        bottle.step(true, 2.0);
        bottle.refit(extreme());
        assert!((bottle.charge() - 4.0).abs() < 1e-6);
        bottle.refit(Setup {
            capacity: 4.0,
            factor: 0.5,
        });
        assert_eq!(bottle.charge(), 4.0);
        assert!(!bottle.firing());
    }

    /// A test run's restart (item 129): emptied while firing, the bottle is
    /// full again and not firing, with the same part.
    #[test]
    fn a_restart_refills_the_bottle() {
        let mut bottle = Bottle::new(extreme());
        bottle.step(true, 10.0);
        assert_eq!(bottle.charge(), 0.0);
        bottle.step(true, 0.1);
        bottle.refill();
        assert_eq!(bottle.charge(), 6.0);
        assert!(!bottle.firing());
        assert_eq!(bottle.setup(), extreme());
    }

    /// Check 2 through the upgrade: the 240SX's record holds no bottle stock,
    /// and 2, 4 and 6 s with the three parts.
    #[test]
    fn the_parts_give_two_four_and_six_seconds() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let stock = Setup::find(&globalb, "240SX").expect("240SX");
        assert_eq!(stock.capacity, 0.0);
        let Some(shop) = crate::car_upgrades::Shop::parse(&globalb) else {
            return;
        };
        for (level, seconds) in [(1, 2.0f32), (2, 4.0), (3, 6.0)] {
            let mut levels = crate::car_upgrades::Levels::default();
            levels.set(crate::car_upgrades::Category::Nitrous, level);
            let fitted = shop.fit(&levels);
            let bundle =
                crate::car_upgrades::upgraded_bundle(&globalb, "240SX", &fitted).expect("upgraded");
            let setup = Setup::find(&bundle, "240SX").expect("found");
            assert!(
                (setup.capacity - seconds).abs() < 1e-4,
                "{level}: {setup:?}"
            );
            assert!((setup.factor - 0.5).abs() < 1e-5, "{setup:?}");
        }
    }
}
