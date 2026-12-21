//! The engine sound's acceleration transient (items 37 and 160's S13 step 5;
//! `tools/research-opponents/S13_STEP5.md` Task 3,
//! `s13_step5_accel_trans.py`): `SFXCTL_AccelTrans` (pool 1, id 4,
//! descriptor `0x7ED2D4`, constructor `0x45C9C0`, vtable `0x789FB8`), which
//! the engine's controller asks for (`0x45C670`) for the player and every
//! racer alike. It runs after the gear change (id 3) and before the engine
//! (id 5), the controllers sorted by id (`0x464A10`), so it reads this
//! update's physics and the engine reads its result in the same update.
//!
//! - **A launch** (`0x45CD30`, `0x45CC30`): the gas coming on at 15 mph or
//!   under, the throttle up 30 or more since the last update, first gear, no
//!   change, `x` 1,500 or under, not the dyno (`0x89E7B0` 8, `0x45CD99`;
//!   a drag launches as every race) and the race intro not holding the
//!   engine: the sound's `x` up by the record's rise over its rise time
//!   on the squared taper (state 2), then onto the physics over its settle
//!   time (state 3).
//! - **A stab** (`0x470030`, `0x45CB70`): the gas coming on with the
//!   throttle up 30, no change, `x` from 3,000 to the gear's change-up point
//!   less 250 (the point in rpm against `x` on the sound's scale, as the
//!   original compares them), 2 s since the last trigger, in second gear or
//!   higher for the player and any gear for a racer: `x` 1,000 over the
//!   physics, falling onto it over 0.5 s (state 1).
//! - **A release** (`0x47C2C5`): the gas off in either, `x` from the
//!   engine's last output onto the physics over the record's release time
//!   (state 4).
//!
//! While it holds (`+0xC8` not 0) the engine's controller takes fader A as
//! its `x` (`0x46F7D0`) and fills its load average with fader C, the raw
//! load (`0x45C710`); the player's rate limit is not armed (`0x46F9EC`) and
//! the player's mixers take their accel targets, the share gate down in a
//! stab (`0x47063D`, `0x470279`): [`crate::aems::Mixer`].
//!
//! Computed and read by nothing (`S13_STEP5.md`: every `+0xA4` and `+0xD8`
//! load in `0x456000..0x488000` checked): fader B and the lift pulse
//! (`0x45CDC0`). Not built: the engine's second average (`+0x58`,
//! `0x46F8CD`), which nothing in the port reads.

use crate::gear_change::Fader;

/// One of `0x7F3248`'s twelve 20-byte records: fader B's top (a float), the
/// launch's rise on the sound's scale, and its rise, settle and release
/// times, ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    pub b_top: f32,
    pub rise: i32,
    pub rise_ms: i32,
    pub settle_ms: i32,
    pub release_ms: i32,
}

const fn record(b_top: f32, rise: i32, rise_ms: i32, settle_ms: i32, release_ms: i32) -> Record {
    Record {
        b_top,
        rise,
        rise_ms,
        settle_ms,
        release_ms,
    }
}

/// `0x7F3248`: the records, the player's by its engine row's
/// `accel_from_idle_id` (`0x45CABF`), a racer's 3 or 6 (`0x7F3284`,
/// `0x7F32C0`).
pub const RECORDS: [Record; 12] = [
    record(0.2, 3_500, 500, 800, 1_200),
    record(0.3, 5_000, 500, 1_200, 1_200),
    record(0.4, 6_500, 400, 2_500, 1_200),
    record(0.5, 7_000, 350, 3_000, 1_500),
    record(0.5, 4_000, 500, 800, 1_200),
    record(0.4, 5_000, 500, 1_000, 1_200),
    record(0.5, 6_500, 400, 2_500, 1_500),
    record(0.6, 6_000, 325, 2_500, 1_200),
    record(0.5, 4_500, 800, 1_000, 1_200),
    record(0.5, 5_000, 750, 750, 1_200),
    record(0.7, 6_000, 600, 3_000, 1_800),
    record(0.7, 7_000, 600, 3_000, 1_800),
];

/// The player's record, by its engine row's `accel_from_idle_id`
/// (`0x45CABF`: `[[receiver+0x80]+0x18]`). Every row's is 0 to 11; one past
/// the table takes the last (ours: the original reads past it).
pub fn player_record(accel_from_idle_id: u32) -> Record {
    RECORDS[(accel_from_idle_id as usize).min(RECORDS.len() - 1)]
}

/// A racer's record (`0x45CADC`): a draw `0x43C1C0(2)` nonzero gives 3,
/// zero 6.
pub fn racer_record(draw: u32) -> Record {
    RECORDS[if draw != 0 { 3 } else { 6 }]
}

/// `+0xC8`'s states.
pub const IDLE: i32 = 0;
pub const STAB: i32 = 1;
pub const RISING: i32 = 2;
pub const SETTLING: i32 = 3;
pub const RELEASE: i32 = 4;

/// The physics gear's first (`+0x50`: reverse 0, neutral 1, first 2), the
/// only one a launch is taken in, and the player's least for a stab
/// (second).
const FIRST_GEAR: i32 = 2;
const STAB_LEAST_GEAR: i32 = 3;

/// `0x787AF4`, `0x788618`, `0x789FDC`: a launch's most mph, the throttle's
/// least rise in an update, a launch's most `x`.
const LAUNCH_MPH: f32 = 15.0;
const THROTTLE_RISE: f32 = 30.0;
const LAUNCH_X: f32 = 1_500.0;
/// `0x78429C`, `0x78759C`, `0x7844C0`: a stab's room under the change-up
/// point, its least `x` and the least time since the last trigger, s.
const STAB_BELOW_CHANGE_UP: f32 = 250.0;
const STAB_X: f32 = 3_000.0;
const STAB_SPACING_S: f32 = 2.0;
/// `0x789FE0`: the lift pulse's least `x`.
const LIFT_X: f32 = 6_000.0;
/// `0x45CB70`'s stores: the flare over `x` (`0x788614`) and its time, fader
/// B's start (`0x788610`) and time, and the load's 100 held an instant.
const STAB_FLARE: f32 = 1_000.0;
const STAB_S: f32 = 0.5;
const STAB_B: f32 = 0.8;
const STAB_B_S: f32 = 0.2;
const STAB_LOAD: f32 = 100.0;
const INSTANT_S: f32 = 0.01;
/// The squared taper (`0x468160` mode 2), fader A's curve.
const TAPER: i32 = 6;

/// What the transient reads of its receiver and controllers each update.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// The receiver's gas byte (`+0x4C`): the player's throttle over 30
    /// (`SFXCTL_Physics +0xBC`, `0x484D55`), a racer's sound-only gas.
    pub gas: bool,
    /// The throttle, 0 to 100 (`+0x54`), and the physics controller's of the
    /// last update (`+0x90`, `0x484D0C`, `0x47C61C`).
    pub throttle: f32,
    pub throttle_last: f32,
    /// The physics `x` on the sound's 1,000 to 10,000 scale (`+0x48`) and the
    /// load, 0 to 100 (`+0x44`).
    pub x: f32,
    pub load: f32,
    /// The physics gear (`+0x50`: reverse 0, neutral 1, first 2).
    pub gear: i32,
    /// The car's speed, mph (`C+0x430` x 2.237).
    pub mph: f32,
    /// A gear change runs (`SFXCTL_Shifting +0x78` not 0, `0x45C090`).
    pub shifting: bool,
    /// The gear's change-up point, rpm (`0x5ECD30`): the full car's gearbox
    /// table (`+0x84`, `0x5947B0`), the mellow mover's (`+0x19C`); 0 on any
    /// other mover, which takes no stab.
    pub change_up_rpm: f32,
    /// A racer (`+0x14`'s role 2): the stab in any gear.
    pub racer: bool,
    /// The dyno (`0x89E7B0` 8, `0x45CD99`: `cmp [0x89E7B0], 8`), whose
    /// rollers take no launch. A drag is `0x89E7D8`, which `0x45CD30` never
    /// reads: a drag's start launches as any race's (until 2026-12-11 the
    /// port read 8 as a drag and held a drag's launch).
    pub dyno: bool,
    /// The physics controller's `+0xD8` (the receiver's `+0x40`, set by
    /// `0x45D4F0`): the race intro's or the dyno's sound control
    /// (`0x46FA30`) plays the engine (`0x484CD4`, `0x47C583`); no launch.
    pub held: bool,
    /// The engine's `x` output of the last update (`+0x128`, its `+0x34`),
    /// where a release starts.
    pub engine_x_last: f32,
}

/// `SFXCTL_AccelTrans`.
#[derive(Clone, Debug, PartialEq)]
pub struct AccelTrans {
    /// `+0xD4`.
    pub record: Record,
    /// `+0xC8`: [`IDLE`], [`STAB`], [`RISING`], [`SETTLING`], [`RELEASE`].
    pub state: i32,
    /// `+0x5C`, s: the clock, on from the reset; `+0xCC` the last trigger's.
    clock: f32,
    stamp: f32,
    /// `+0xD0`, `+0xD1`: the gas this update and the last.
    gas_now: bool,
    gas_last: bool,
    /// `+0xD8`: the lift pulse, one update.
    pub lift: bool,
    /// `+0x74` the sound's `x`, `+0x90` B (0 to the record's top), `+0xAC`
    /// the load.
    pub a: Fader,
    pub b: Fader,
    pub c: Fader,
}

impl AccelTrans {
    /// Made and reset (`0x45CB10`): idle, the stamp at 0, so no stab in the
    /// first 2 s.
    pub fn new(record: Record) -> Self {
        Self {
            record,
            state: IDLE,
            clock: 0.0,
            stamp: 0.0,
            gas_now: false,
            gas_last: false,
            lift: false,
            a: Fader::default(),
            b: Fader::default(),
            c: Fader::default(),
        }
    }

    /// `0x45CB10`: idle, the stamp and the edges cleared; the clock runs on.
    pub fn reset(&mut self) {
        self.state = IDLE;
        self.stamp = 0.0;
        self.gas_now = false;
        self.gas_last = false;
        self.lift = false;
    }

    /// The engine takes its `x` and load from it (`+0xC8` not 0).
    pub fn holding(&self) -> bool {
        self.state != IDLE
    }

    /// `0x45CD30`.
    fn launches(&self, r: &Reading) -> bool {
        r.mph <= LAUNCH_MPH
            && r.throttle - r.throttle_last >= THROTTLE_RISE
            && !r.held
            && self.state == IDLE
            && !r.shifting
            && r.gear == FIRST_GEAR
            && !r.dyno
            && r.x <= LAUNCH_X
    }

    /// `0x470030`.
    fn stabs(&self, r: &Reading) -> bool {
        r.throttle - r.throttle_last >= THROTTLE_RISE
            && self.state == IDLE
            && !r.shifting
            && r.change_up_rpm - STAB_BELOW_CHANGE_UP >= r.x
            && r.x >= STAB_X
            && self.clock - self.stamp >= STAB_SPACING_S
            && (r.racer || r.gear >= STAB_LEAST_GEAR)
    }

    /// `0x45CDC0`.
    fn lifts(&self, r: &Reading) -> bool {
        self.state == IDLE && !r.shifting && r.x >= LIFT_X && r.gear >= STAB_LEAST_GEAR
    }

    /// `0x45CC30`.
    fn launch(&mut self, r: &Reading) {
        self.stamp = self.clock;
        self.state = RISING;
        let rec = self.record;
        self.a.set(r.x, r.x + rec.rise as f32, rec.rise_ms, TAPER);
        self.b.set(0.0, rec.b_top, rec.rise_ms, 0);
        self.c.set_seconds(r.load, r.load, INSTANT_S, 0);
    }

    /// `0x45CB70`.
    fn stab(&mut self, r: &Reading) {
        self.a.set_seconds(r.x + STAB_FLARE, r.x, STAB_S, TAPER);
        self.state = STAB;
        self.b.set_seconds(STAB_B, 0.0, STAB_B_S, 0);
        self.c.set_seconds(STAB_LOAD, STAB_LOAD, INSTANT_S, 0);
        self.stamp = self.clock;
    }

    /// `0x4831A0`: one update of `dt` seconds.
    pub fn update(&mut self, dt: f32, r: &Reading) {
        self.clock += dt;
        self.gas_last = self.gas_now;
        self.gas_now = r.gas;
        self.lift = false;
        if self.gas_now && !self.gas_last {
            if self.launches(r) {
                self.launch(r);
            } else if self.stabs(r) {
                self.stab(r);
            }
        }
        if !self.gas_now && self.gas_last && self.lifts(r) {
            self.lift = true;
        }
        self.ramps(dt, r);
    }

    /// `0x47C290`: B stepped; A by state (`0x47C1A0`, table `0x47C20C`):
    /// stepped while rising, else chasing the physics (`0x47C1C1`,
    /// `0x47AAA0`); C chasing the load (`0x47C220`); then the release and
    /// the state's next (table `0x47C3BC`).
    fn ramps(&mut self, dt: f32, r: &Reading) {
        let rec = self.record;
        self.b.step(dt);
        match self.state {
            STAB | SETTLING | RELEASE => self.a.chase(dt, r.x),
            RISING => self.a.step(dt),
            _ => {}
        }
        if (STAB..=RELEASE).contains(&self.state) {
            self.c.chase(dt, r.load);
            if self.c.done {
                self.c.set(r.load, r.load, 0, 0);
            }
        }
        if self.state == IDLE {
            return;
        }
        if !r.gas && self.state != RELEASE {
            self.a.set(r.engine_x_last, r.x, rec.release_ms, TAPER);
            self.state = RELEASE;
            self.b.set(self.b.value, 0.0, rec.release_ms, 0);
        }
        match self.state {
            RISING => {
                if self.a.done {
                    self.state = SETTLING;
                    self.a.set(self.a.value, r.x, rec.settle_ms, 0);
                    self.b.set(self.b.value, 0.0, rec.settle_ms, 0);
                }
            }
            _ => {
                if self.a.done {
                    self.state = IDLE;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// The script's base reading: the player in first at idle, at rest.
    fn base() -> Reading {
        Reading {
            gas: false,
            throttle: 0.0,
            throttle_last: 0.0,
            x: 1_000.0,
            load: 0.0,
            gear: 2,
            mph: 0.0,
            shifting: false,
            change_up_rpm: 7_000.0,
            racer: false,
            dyno: false,
            held: false,
            engine_x_last: 1_000.0,
        }
    }

    /// Runs `steps` readings as the script does, the engine's `x` fed back as
    /// the next update's last output (`0x46F7D0`'s choice, no change): each
    /// update's state and engine `x`.
    fn run(record: usize, steps: &[Reading]) -> Vec<(i32, f32)> {
        let mut t = AccelTrans::new(RECORDS[record]);
        let mut last = None;
        steps
            .iter()
            .map(|r| {
                let r = Reading {
                    engine_x_last: last.unwrap_or(r.x),
                    ..*r
                };
                t.update(DT, &r);
                let out = if t.holding() { t.a.value } else { r.x };
                last = Some(out);
                (t.state, out)
            })
            .collect()
    }

    fn near(got: f32, want: f32, what: &str) {
        assert!((got - want).abs() < 1.0, "{what}: {got} for {want}");
    }

    /// `0x7F3248`'s words: the floats are 0.2 (`0x3E4CCCCD`) to 0.7
    /// (`0x3F333333`); the rows' ids pick within it; a racer's 3 or 6.
    #[test]
    fn the_records_are_the_tables() {
        assert_eq!(RECORDS[0].b_top.to_bits(), 0x3E4C_CCCD);
        assert_eq!(RECORDS[7].b_top.to_bits(), 0x3F19_999A);
        assert_eq!(RECORDS[11].b_top.to_bits(), 0x3F33_3333);
        assert_eq!(RECORDS[3], record(0.5, 7_000, 350, 3_000, 1_500));
        assert_eq!(racer_record(1), RECORDS[3]);
        assert_eq!(racer_record(0), RECORDS[6]);
        for row in &crate::car_audio::ENGINE_DATA {
            assert!((row.accel_from_idle_id as usize) < RECORDS.len());
        }
        assert_eq!(player_record(11), RECORDS[11]);
    }

    /// The script's racer at GO (record 3): its gas on at the tenth update,
    /// `x` from 1,000 climbing 1,130 a second: the launch at once, 1,362
    /// after 0.2 s, 6,695 at 0.4 s, settling from 0.6 s (7,802), 7,009 at
    /// 1 s, 5,555 at 2 s, 4,854 at 3 s, back on the physics at 3.6 s. Record
    /// 6: 7,399 at 0.6 s, 4,950 at 2 s, back at 3.2 s.
    #[test]
    fn a_racer_flares_at_go() {
        let mut steps = Vec::new();
        let (mut x, mut load) = (1_000.0f32, 0.0f32);
        for k in 0..300 {
            let gas = k >= 10;
            if gas {
                x = (x + 1_130.0 / 60.0).min(9_300.0);
                load = (load + 50.0).min(100.0);
            }
            steps.push(Reading {
                gas,
                throttle: if gas { 100.0 } else { 0.0 },
                throttle_last: if k > 10 { 100.0 } else { 0.0 },
                x,
                load,
                mph: if k < 12 { 0.0 } else { 10.0 },
                racer: true,
                ..base()
            });
        }
        let three = run(3, &steps);
        assert_eq!(three[10].0, RISING, "the launch at the gas's edge");
        assert_eq!(three[9].0, IDLE);
        near(three[12].1, 1_361.7, "0.2 s");
        near(three[24].1, 6_695.4, "0.4 s");
        assert_eq!(three[36].0, SETTLING);
        near(three[36].1, 7_801.8, "0.6 s");
        near(three[60].1, 7_009.1, "1 s");
        near(three[120].1, 5_554.7, "2 s");
        near(three[180].1, 4_853.6, "3 s");
        assert_eq!(three[204].0, SETTLING);
        assert_eq!(three[216].0, IDLE, "3.6 s");
        assert_eq!(three[216].1, steps[216].x);
        let six = run(6, &steps);
        near(six[36].1, 7_398.6, "record 6 at 0.6 s");
        near(six[120].1, 4_950.4, "record 6 at 2 s");
        assert_eq!(six[180].0, SETTLING);
        assert_eq!(six[192].0, IDLE, "record 6 at 3.2 s");
    }

    /// The player's stab in fourth at `x` 5,000, 2.5 s after the reset, its
    /// change-up point 7,000: 5,997 at once, 5,872 at 0.1 s, 5,448 at 0.25
    /// s, 5,067 at 0.4 s, back on the physics at 0.5 s. A lift at 6,500 with
    /// it idle sets the pulse for one update and nothing else.
    #[test]
    fn the_players_stab_at_speed() {
        let mut steps = Vec::new();
        for k in 0..260 {
            let gas = (150..220).contains(&k);
            steps.push(Reading {
                gas,
                throttle: if gas { 100.0 } else { 0.0 },
                throttle_last: if k > 150 && k < 221 { 100.0 } else { 0.0 },
                x: if k >= 200 { 6_500.0 } else { 5_000.0 },
                load: if gas { 100.0 } else { 0.0 },
                gear: 4,
                mph: 60.0,
                ..base()
            });
        }
        let out = run(3, &steps);
        assert_eq!(out[149].0, IDLE);
        assert_eq!(out[150].0, STAB);
        near(out[150].1, 5_997.4, "at once");
        near(out[156].1, 5_872.2, "0.1 s");
        near(out[165].1, 5_447.8, "0.25 s");
        near(out[174].1, 5_067.4, "0.4 s");
        assert_eq!(out[180], (IDLE, 5_000.0), "0.5 s");

        let mut t = AccelTrans::new(RECORDS[3]);
        let mut pulses = Vec::new();
        for (k, r) in steps.iter().enumerate() {
            t.update(DT, r);
            if t.lift {
                pulses.push(k);
            }
            if k > 180 {
                assert_eq!(t.state, IDLE);
            }
        }
        assert_eq!(pulses, vec![220]);
    }

    /// The player's launch lifted after 0.25 s (record 3): 6,677 at the
    /// lift, then 6,476, 5,820, 4,812, 3,641, 2,512 and 1,605 at 0.1 s
    /// steps, and 1,000 again 1.5 s after the lift.
    #[test]
    fn a_lift_releases_a_launch() {
        let steps: Vec<Reading> = (0..200)
            .map(|k| {
                let gas = (10..25).contains(&k);
                Reading {
                    gas,
                    throttle: if gas { 100.0 } else { 0.0 },
                    throttle_last: if k > 10 && k < 25 { 100.0 } else { 0.0 },
                    load: if gas { 100.0 } else { 0.0 },
                    ..base()
                }
            })
            .collect();
        let out = run(3, &steps);
        assert_eq!(out[24].0, RISING);
        near(out[24].1, 6_676.6, "0.4 s");
        assert_eq!(out[25].0, RELEASE);
        near(out[25].1, out[24].1, "the release from the last output");
        near(out[36].1, 6_475.8, "0.6 s");
        near(out[48].1, 5_819.9, "0.8 s");
        near(out[60].1, 4_811.5, "1 s");
        near(out[72].1, 3_640.9, "1.2 s");
        near(out[84].1, 2_511.9, "1.4 s");
        near(out[96].1, 1_605.1, "1.6 s");
        assert_eq!(out[114].0, RELEASE);
        assert_eq!(out[120], (IDLE, 1_000.0), "2 s");
    }

    /// A racer's gas back on at `x` 4,500 in its first gear (record 6, its
    /// mellow mover's change-up 6,800): the same flare of 1,000.
    #[test]
    fn a_racer_stabs_in_any_gear() {
        let steps: Vec<Reading> = (0..200)
            .map(|k| {
                let gas = k < 60 || k >= 150;
                Reading {
                    gas,
                    throttle: if gas { 100.0 } else { 0.0 },
                    throttle_last: if k < 61 || k > 150 { 100.0 } else { 0.0 },
                    x: 4_500.0,
                    load: if gas { 100.0 } else { 0.0 },
                    mph: 50.0,
                    racer: true,
                    change_up_rpm: 6_800.0,
                    ..base()
                }
            })
            .collect();
        let out = run(6, &steps);
        assert!(out[..150].iter().all(|(state, _)| *state == IDLE));
        assert_eq!(out[150].0, STAB);
        near(out[150].1, 5_497.4, "at once");
        near(out[165].1, 4_947.8, "0.25 s");
        assert_eq!(out[180], (IDLE, 4_500.0));
    }

    /// What each test refuses: the player's stab under second gear (a
    /// racer's is taken), inside 2 s of the reset, under 3,000, past the
    /// change-up point less 250 or with no change-up point (the belt); a
    /// launch out of first, over 1,500, over 15 mph, in the dyno, under the
    /// intro's hold or in a change; and a throttle rise under 30.
    #[test]
    fn the_tests_refuse() {
        let after = |r: Reading, seconds: f32| {
            let mut t = AccelTrans::new(RECORDS[3]);
            let idle = Reading {
                gas: false,
                throttle: 0.0,
                ..r
            };
            for _ in 0..(seconds / DT) as usize {
                t.update(DT, &idle);
            }
            t.update(DT, &r);
            t.state
        };
        let stab = Reading {
            gas: true,
            throttle: 100.0,
            x: 4_000.0,
            gear: 2,
            mph: 40.0,
            ..base()
        };
        assert_eq!(after(stab, 2.5), IDLE, "the player in first");
        assert_eq!(after(Reading { gear: 3, ..stab }, 2.5), STAB);
        assert_eq!(
            after(
                Reading {
                    racer: true,
                    ..stab
                },
                2.5
            ),
            STAB
        );
        assert_eq!(after(Reading { gear: 3, ..stab }, 1.0), IDLE, "inside 2 s");
        let third = Reading { gear: 3, ..stab };
        assert_eq!(
            after(
                Reading {
                    x: 2_999.0,
                    ..third
                },
                2.5
            ),
            IDLE
        );
        assert_eq!(
            after(
                Reading {
                    x: 6_751.0,
                    ..third
                },
                2.5
            ),
            IDLE
        );
        assert_eq!(
            after(
                Reading {
                    x: 6_750.0,
                    ..third
                },
                2.5
            ),
            STAB
        );
        assert_eq!(
            after(
                Reading {
                    change_up_rpm: 0.0,
                    racer: true,
                    ..third
                },
                2.5
            ),
            IDLE
        );
        assert_eq!(
            after(
                Reading {
                    throttle: 29.0,
                    ..third
                },
                2.5
            ),
            IDLE
        );
        assert_eq!(
            after(
                Reading {
                    shifting: true,
                    ..third
                },
                2.5
            ),
            IDLE
        );

        let launch = Reading {
            gas: true,
            throttle: 100.0,
            ..base()
        };
        assert_eq!(after(launch, 0.0), RISING);
        assert_eq!(after(Reading { gear: 1, ..launch }, 0.0), IDLE);
        assert_eq!(
            after(
                Reading {
                    x: 1_501.0,
                    ..launch
                },
                0.0
            ),
            IDLE
        );
        assert_eq!(
            after(
                Reading {
                    mph: 15.5,
                    ..launch
                },
                0.0
            ),
            IDLE
        );
        assert_eq!(
            after(
                Reading {
                    dyno: true,
                    ..launch
                },
                0.0
            ),
            IDLE
        );
        assert_eq!(
            after(
                Reading {
                    held: true,
                    ..launch
                },
                0.0
            ),
            IDLE
        );
        assert_eq!(
            after(
                Reading {
                    shifting: true,
                    ..launch
                },
                0.0
            ),
            IDLE
        );
    }

    /// While it holds, C is the raw load each update (the stab's 100 lasts
    /// under a tick), and a reset leaves it idle.
    #[test]
    fn the_load_is_the_raw_load_while_it_holds() {
        let mut t = AccelTrans::new(RECORDS[3]);
        let stab = Reading {
            gas: true,
            throttle: 100.0,
            x: 4_000.0,
            gear: 3,
            mph: 40.0,
            load: 37.0,
            ..base()
        };
        for _ in 0..150 {
            t.update(
                DT,
                &Reading {
                    gas: false,
                    throttle: 0.0,
                    ..stab
                },
            );
        }
        t.update(DT, &stab);
        assert_eq!((t.state, t.c.value), (STAB, 37.0));
        t.update(DT, &Reading { load: 64.0, ..stab });
        assert_eq!(t.c.value, 64.0);
        t.reset();
        assert!(!t.holding());
    }
}
