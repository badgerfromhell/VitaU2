//! The gear change's hold on the engine's sound (item 38, family E;
//! `tools/research-sound/SOUND3.md` section 8): `SFXCTL_Shifting`'s state
//! machine and its faders, and the terms the engine's controller takes of
//! it. The same machine runs twice: on the game thread for the change's
//! events (the gear change's sample, the sweetener's two events) and on the
//! engine's sound thread for its rpm, load and level, which is where a
//! change is heard as the revs falling, flaring and settling.
//!
//! The change (`0x483130` each update): the physics gear against last
//! update's; up (`0x46EC70`) only at 3,000 or more on the sound's scale,
//! down (`0x46EE60`) never into neutral. Three faders carry it
//! (`0x459990`, `0x46B100`): the rpm (`+0xC8`), the load (`+0xAC`) and a
//! level term (`+0xE4`); each state waits for the rpm fader to finish
//! (`0x482D50`):
//!
//! - up: 1 the revs fall by the record's `+0xC` over `+0x10` ms with the
//!   load lifted over 0.1 s; 2 they fall from `+0x14` above the new gear's
//!   onto it over `+0x18` ms, the load back at once, the level up by `+0x20`
//!   and back over `+0x1C` ms, and in the first three gears a wobble; 3 the
//!   wobble out, then done;
//! - down: 4 the revs fall by `+0x44` over `+0x48` ms, the load lifted over
//!   0.05 s; 5 a blip to `+0x4C` over the new gear's over `+0x50` ms, the
//!   load to 100 over 215 ms; 6 the revs down by `+0x54` over `+0x58` ms, the
//!   load back to 0; 7 onto the new gear's over up to 800 ms, the load back
//!   over 60 ms; then done.
//!
//! The engine (`0x46F7D0`, `0x45C710`, `0x45C6C0`, `0x45C7A0`): while a
//! change runs its rpm is the rpm fader's with no rate limit and the wobble
//! twice over, its load the load fader's (the average filled), its level
//! `32,767 + 32,767 x` the level term plus the second wobble; the limiter
//! stands aside.
//!
//! Read (research note N72): the change runs before the engine in an update
//! (the player's sound objects sorted by subtype, `0x47F660`: shifting 3
//! before the engine's 5), reading the engine's last two outputs; the sine the
//! original's polynomial (`0x43C2B0`, [`crate::ai_driver::sine16`]). Taken:
//! the owner as the player (`+0x64`, 1), where the original reads its
//! receiver's 0 to 3 from the car's flags `+0x350` (`0x4593B0`, not
//! supplied).

use crate::sound_tables::{GearRecord, TAPER};

/// The physics gear's neutral (`car state +0xC8`: reverse 0, neutral 1,
/// first 2).
pub const NEUTRAL: i32 = 1;

/// `0x7885C0`: an up change is taken only at or above this on the scale.
const UP_FROM_X: f32 = 3_000.0;
/// `0x78AAA0`: the lag fader's first end below the start.
const LAG_DROP: f32 = 1_200.0;
/// `0x7ED29C`, `0x7ED2A0`: the down change's blip of the load, and its time.
const BLIP_LOAD: f32 = 100.0;
const BLIP_MS: i32 = 215;
/// `0x7885C4`, `0x7885C8`: the wobble's share into second and third.
const WOBBLE_SECOND: f32 = 0.85;
const WOBBLE_THIRD: f32 = 0.7;
/// `0x7844D8`: a down change's times into first.
const INTO_FIRST: f32 = 0.7;
/// The oscillators' phase at rest (`0x45C815`).
const PHASE_REST: u16 = 0x4097;

/// `0x468160` mode 0: the taper at `x` of 0..32,767, interpolated as the
/// original does (only bits 1 to 4 of the remainder, so never more than half
/// way to the next entry).
fn taper(x: i32) -> i32 {
    let index = (x.clamp(0, 0x7FFF) >> 6) as usize;
    let a = TAPER[index];
    if a == 0 {
        return 0;
    }
    let b = TAPER[index + 1];
    let fraction = ((x & 0x1E) << 9) | 0x3FF;
    a + (((b - a) * fraction) >> 15)
}

/// `0x468160` mode 2: the taper squared.
fn taper_squared(x: i32) -> i32 {
    let t = taper(x);
    (t * t) >> 15
}

/// A fader (`0x459990` sets it, `0x46B100` steps it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fader {
    elapsed: f32,
    duration: f32,
    start: f32,
    end: f32,
    kind: i32,
    pub value: f32,
    pub done: bool,
}

impl Default for Fader {
    fn default() -> Self {
        Self {
            elapsed: 0.0,
            duration: 0.01,
            start: 0.0,
            end: 0.0,
            kind: 0,
            value: 0.0,
            done: false,
        }
    }
}

impl Fader {
    /// From `start` to `end` over `ms` (0.01 s when not above 0) by curve
    /// `kind`: 1 held, 2 easing in, 3 easing out, 6 the squared taper, any
    /// other straight.
    pub fn set(&mut self, start: f32, end: f32, ms: i32, kind: i32) {
        self.set_seconds(start, end, ms as f32 * 0.001, kind);
    }

    /// [`Fader::set`] over `seconds`, as the stores that set a fader's time
    /// directly take it (`0x45CB70`: 0.5, 0.2 and 0.01 s).
    pub fn set_seconds(&mut self, start: f32, end: f32, seconds: f32, kind: i32) {
        *self = Self {
            elapsed: 0.0,
            duration: if seconds > 0.0 { seconds } else { 0.01 },
            start,
            end,
            kind,
            value: start,
            done: false,
        };
    }

    pub fn step(&mut self, dt: f32) {
        if self.done {
            return;
        }
        self.elapsed += dt;
        if self.elapsed > self.duration {
            self.value = self.end;
            self.done = true;
            return;
        }
        let t = f64::from(self.elapsed) / f64::from(self.duration);
        let (start, span) = (f64::from(self.start), f64::from(self.end - self.start));
        let value = match self.kind {
            1 => return,
            2 => start + span * t * t,
            3 => start + span * (1.0 - (t - 1.0) * (t - 1.0)),
            6 => {
                let i = ((t * 32_767.0) as i32).clamp(0, 0x7FFF);
                let curve = f64::from(taper_squared(0x7FFF - i));
                start + curve * f64::from(1.0f32 / 32_767.0) * span
            }
            _ => start + span * t,
        };
        self.value = value as f32;
    }

    /// `0x47BF88`, `0x47BED0`: the end moved to `target` and a step, and
    /// `target` itself once done.
    pub fn chase(&mut self, dt: f32, target: f32) {
        self.end = target;
        self.step(dt);
        if self.done {
            self.value = target;
        }
    }
}

/// What the change reads of the car and of the engine's controller each
/// update.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// The physics gear (`+0xC8`).
    pub gear: i32,
    /// The physics rpm on the sound's scale, 1,000 at idle to 10,000 at the
    /// limiter (`+0x70`).
    pub x: f32,
    /// The stepped load, 0 to 100 (the car state's `+0x24` getter).
    pub load: f32,
    /// The engine's rpm output and the one before it (`+0x128`, `+0x12C`),
    /// and its load output (`+0x130`).
    pub engine_x: f32,
    pub engine_previous_x: f32,
    pub engine_load: f32,
    /// The gear before, when the physics controller sets it itself (an AI
    /// car's `SFXCTL_AIPhysics`, `+0xCC`, `0x483159`): it takes the place
    /// of the last update's.
    pub previous: Option<i32>,
}

/// What one update raised.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Raised {
    /// A change was taken this update; the engine's two rpm outputs trade
    /// places (`0x46ECDB`).
    pub started: bool,
    /// `+0x70`: the change's sample, at the record's delay.
    pub event: bool,
    /// `+0x71`: an up change taken, the sweetener's first event.
    pub first: bool,
    /// `+0x72`: an up change's second phase, the sweetener's second.
    pub second: bool,
}

/// `SFXCTL_Shifting`.
#[derive(Clone, Debug, PartialEq)]
pub struct GearChange {
    /// `+0x5C`.
    elapsed: f32,
    /// `+0x78`: 0 none, 1 to 3 up, 4 to 7 down.
    pub state: i32,
    /// `+0x98`, `+0xA0`: the change's sample waiting for its time.
    pending: bool,
    deadline: f32,
    /// `+0xA8`: the engine's rpm the change started from.
    pub start_x: f32,
    pub load: Fader,
    pub rpm: Fader,
    pub level: Fader,
    /// `+0x13C`, `+0x104`, `+0x120`: the wobble after an up change.
    wobble: bool,
    wobble_rpm: Fader,
    wobble_level: Fader,
    /// `+0x140`: the lag channel, its value (`+0x154`) the tachometer's
    /// through an up change's first two states (`0x46F977`,
    /// [`crate::aems::Mixer::tach_rpm`]).
    lag: Fader,
    /// `+0x80`, `+0x84`, `+0x90`, `+0x94`: the wobble's amplitudes and
    /// periods, ms, the level's and the rpm's.
    pub level_wobble: (i32, i32),
    pub rpm_wobble: (i32, i32),
    previous_gear: Option<i32>,
}

impl Default for GearChange {
    fn default() -> Self {
        Self {
            elapsed: 0.0,
            state: 0,
            pending: false,
            deadline: 0.0,
            start_x: 0.0,
            load: Fader::default(),
            rpm: Fader::default(),
            level: Fader::default(),
            wobble: false,
            wobble_rpm: Fader::default(),
            wobble_level: Fader::default(),
            lag: Fader::default(),
            level_wobble: (0, 0),
            rpm_wobble: (0, 0),
            previous_gear: None,
        }
    }
}

/// A record word as the int the code reads it as.
fn int(record: &GearRecord, offset: usize) -> i32 {
    record.words[(offset - 4) / 4] as i32
}

fn float(record: &GearRecord, offset: usize) -> f32 {
    record.words[(offset - 4) / 4]
}

impl GearChange {
    /// Whether a change holds the engine (`+0x78` other than 0).
    pub fn active(&self) -> bool {
        self.state != 0
    }

    /// The lag channel's value (`+0x154`): from the engine's `x` at an up
    /// change down toward 1,200 under it, chasing the physics.
    pub fn lag(&self) -> f32 {
        self.lag.value
    }

    /// `0x45C430`: the change over.
    fn end(&mut self) {
        self.wobble = false;
        self.level_wobble = (0, 0);
        self.rpm_wobble = (0, 0);
        self.state = 0;
    }

    /// `0x483130`: one update of `dt` seconds.
    pub fn update(&mut self, dt: f32, reading: &Reading, record: &GearRecord) -> Raised {
        let mut raised = Raised::default();
        self.elapsed += dt;
        let previous = self.previous_gear.replace(reading.gear);
        if let Some(previous) = reading.previous.or(previous) {
            if reading.gear > previous {
                raised.started = self.start_up(reading, record);
                raised.first = raised.started;
            } else if reading.gear < previous {
                raised.started = self.start_down(reading, record);
            }
        }
        let (event, second) = self.phases(dt, reading, record);
        raised.event = event;
        raised.second = second;
        raised
    }

    /// The fields every start clears (`0x46EC7A`).
    fn clear(&mut self) {
        self.end();
    }

    /// `0x46EC70`.
    fn start_up(&mut self, reading: &Reading, record: &GearRecord) -> bool {
        self.clear();
        if reading.x < UP_FROM_X {
            return false;
        }
        self.state = 1;
        self.start_x = reading.engine_previous_x;
        self.load.set(reading.load, 0.0, 100, 0);
        let a8 = self.start_x;
        self.rpm
            .set(a8, a8 - int(record, 0xC) as f32, int(record, 0x10), 0);
        self.level.set(0.0, 0.0, 1, 0);
        self.lag
            .set(a8, a8 - LAG_DROP, int(record, 0x10) + int(record, 0x18), 6);
        self.pending = true;
        self.deadline = self.elapsed + float(record, 0x8);
        true
    }

    /// `0x46EE60`: never into neutral.
    fn start_down(&mut self, reading: &Reading, record: &GearRecord) -> bool {
        if reading.gear == NEUTRAL {
            return false;
        }
        self.clear();
        self.state = 4;
        self.start_x = reading.engine_previous_x;
        self.load.set(reading.load, 0.0, 50, 0);
        let a8 = self.start_x;
        let low = a8 - int(record, 0x44) as f32;
        let low = if low > 1_000.0 {
            low.min(10_000.0)
        } else {
            1_000.0
        };
        self.rpm.set(a8, low, int(record, 0x48), 0);
        self.level.set(0.0, 0.0, 1, 0);
        self.pending = true;
        self.deadline = self.elapsed + float(record, 0x40);
        true
    }

    /// `0x46F080`: the wobble after an up change, in the first three gears.
    fn start_wobble(&mut self, gear: i32, record: &GearRecord) {
        if gear >= 5 {
            return;
        }
        let share = match gear {
            3 => WOBBLE_SECOND,
            4 => WOBBLE_THIRD,
            _ => 1.0,
        };
        self.wobble = true;
        self.wobble_rpm
            .set(share * int(record, 0x30) as f32, 0.0, int(record, 0x38), 0);
        self.wobble_level
            .set(int(record, 0x24) as f32, 0.0, int(record, 0x2C), 0);
    }

    /// `0x46F000`: the wobble's faders, and its outputs.
    fn step_wobble(&mut self, dt: f32, record: &GearRecord) {
        if !self.wobble {
            return;
        }
        self.wobble_rpm.step(dt);
        self.wobble_level.step(dt);
        if self.wobble_rpm.done {
            self.end();
            return;
        }
        self.rpm_wobble = (self.wobble_rpm.value as i32, int(record, 0x34));
        self.level_wobble = (self.wobble_level.value as i32, int(record, 0x28));
    }

    /// `0x482D50`: the sample's time, the faders and the next state.
    fn phases(&mut self, dt: f32, reading: &Reading, record: &GearRecord) -> (bool, bool) {
        let mut event = false;
        if self.elapsed > self.deadline && self.pending {
            event = true;
            self.pending = false;
        }
        if self.state == 0 {
            return (event, false);
        }
        // 0x47BF20: the lag chases the physics; the rpm and the load are
        // stepped in 1, 4, 5 and 6 and chase it in 2, 3 and 7 (0x47BEA0).
        if !self.lag.done {
            self.lag.chase(dt, reading.x);
        }
        let chasing = matches!(self.state, 2 | 3 | 7);
        if chasing {
            self.rpm.chase(dt, reading.x);
            self.load.chase(dt, reading.load);
        } else {
            self.rpm.step(dt);
            self.load.step(dt);
        }
        self.level.step(dt);
        self.step_wobble(dt, record);
        if !self.rpm.done {
            return (event, false);
        }
        let mut second = false;
        match self.state {
            1 => {
                self.state = 2;
                let high = (reading.x + int(record, 0x14) as f32).clamp(1_000.0, 10_000.0);
                self.rpm.set(high, reading.x, int(record, 0x18), 0);
                // 0x7885A0, 0x7885B0: by gear, 1.0 and 0 ms in every gear.
                self.load.set(reading.load, reading.load, 0, 0);
                self.level
                    .set(float(record, 0x20), 0.0, int(record, 0x1C), 0);
                self.start_wobble(reading.gear, record);
                self.step_wobble(dt, record);
                second = true;
            }
            2 => self.state = 3,
            3 => {
                let settled = self.wobble_rpm.done && self.wobble_level.done;
                if settled || !self.wobble {
                    self.end();
                }
            }
            4 => {
                self.state = 5;
                let mut ms = int(record, 0x50);
                if reading.gear < 3 {
                    ms = (ms as f32 * INTO_FIRST) as i32;
                }
                let high = (reading.x + int(record, 0x4C) as f32).clamp(1_000.0, 10_000.0);
                self.rpm.set(reading.engine_x, high, ms, 6);
                self.load.set(reading.engine_load, BLIP_LOAD, BLIP_MS, 0);
            }
            5 => {
                self.state = 6;
                let mut ms = int(record, 0x58);
                if reading.gear < 3 {
                    ms = (ms as f32 * INTO_FIRST) as i32;
                }
                let x = reading.engine_x;
                self.rpm.set(x, x - int(record, 0x54) as f32, ms, 0);
                self.load.set(BLIP_LOAD, 0.0, BLIP_MS, 0);
            }
            6 => {
                self.state = 7;
                let gap = ((reading.engine_x - reading.x) * float(record, 0x5C)).abs();
                let ms = gap.clamp(0.0, 800.0) as i32;
                self.rpm.set(reading.engine_x, reading.x, ms, 6);
                self.load.set(0.0, reading.load, 60, 0);
            }
            7 => self.end(),
            _ => {}
        }
        (event, second)
    }
}

/// `0x45C7A0`'s oscillators: a phase of 16 bits stepped by the update's share
/// of the period, times the amplitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oscillator {
    phase: u16,
    pub value: f32,
}

impl Default for Oscillator {
    fn default() -> Self {
        Self {
            phase: PHASE_REST,
            value: 0.0,
        }
    }
}

impl Oscillator {
    /// One update: nothing moves while the amplitude is 0 (the value holds).
    pub fn step(&mut self, dt: f32, amplitude: i32, period_ms: i32) {
        if amplitude == 0 {
            return;
        }
        let period = period_ms.clamp(1, 10_000) as f32 * 0.001;
        let step = (dt / period * -65_535.0) as i32;
        let phase = (i32::from(self.phase).wrapping_sub(step) as u16 as i32) % 0xFFFF;
        self.phase = phase as u16;
        self.value =
            (crate::ai_driver::sine16(i64::from(self.phase)) * f64::from(amplitude)) as f32;
    }

    pub fn rest(&mut self) {
        *self = Self::default();
    }
}

/// The engine controller's share of a change: the rpm's and the level's
/// wobbles, the level term (`+0xE0`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineTerms {
    /// `+0x144`: added twice to the rpm (`0x46F88A`, `0x46F8A9`).
    pub rpm_wobble: Oscillator,
    /// `+0x140`: added to the level.
    pub level_wobble: Oscillator,
}

impl EngineTerms {
    /// `0x45C7A0`, before the rpm is taken.
    pub fn step(&mut self, dt: f32, change: &GearChange) {
        if change.active() {
            self.rpm_wobble
                .step(dt, change.rpm_wobble.0, change.rpm_wobble.1);
            self.level_wobble
                .step(dt, change.level_wobble.0, change.level_wobble.1);
        } else {
            self.rpm_wobble.rest();
            self.level_wobble.rest();
        }
    }

    /// `0x46F7D0`: the rpm the change adds.
    pub fn rpm(&self) -> f32 {
        self.rpm_wobble.value + self.rpm_wobble.value
    }

    /// `0x45C6C0`: the engine's level of 32,767 (more while the change lifts
    /// it), which scales the mixer's levels.
    pub fn level(&self, change: &GearChange) -> i32 {
        let mut level = 32_767;
        if change.active() {
            level = 32_767 - (change.level.value * -32_767.0) as i32;
        }
        level + self.level_wobble.value as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::sound_tables::GEAR_RECORDS;

    const STEP: f32 = 1.0 / 60.0;

    fn run(change: &mut GearChange, reading: &Reading, seconds: f32) -> Vec<(i32, Raised)> {
        let record = &GEAR_RECORDS[0];
        let mut out = Vec::new();
        for _ in 0..(seconds / STEP).round() as usize {
            let raised = change.update(STEP, reading, record);
            out.push((change.state, raised));
        }
        out
    }

    #[test]
    fn the_taper_squared_runs_from_0_to_full() {
        assert_eq!(taper_squared(0x7FFF), 0);
        // The remainder's low bits are always set, so even the first entry
        // is interpolated a step toward the next: 32,766, squared 32,764.
        assert_eq!(taper(0), 32_766);
        assert_eq!(taper_squared(0), 32_764);
        let mut fader = Fader::default();
        fader.set(1_000.0, 2_000.0, 1_000, 6);
        let mut last = fader.value;
        for _ in 0..70 {
            fader.step(STEP);
            assert!(fader.value >= last, "{} after {last}", fader.value);
            last = fader.value;
        }
        assert!(fader.done && fader.value == 2_000.0);
    }

    /// An up change at 6,000 on the scale onto 4,500: the revs fall from
    /// where they were, the sample at 0.22 s, the second phase after the
    /// first fader's 0.6 s, the level lifted by 10% and the wobble, then
    /// done.
    #[test]
    fn an_up_change_runs_its_phases() {
        let mut change = GearChange::default();
        let cruise = Reading {
            gear: 3,
            x: 6_000.0,
            load: 100.0,
            engine_x: 6_000.0,
            engine_previous_x: 6_000.0,
            engine_load: 100.0,
            previous: None,
        };
        run(&mut change, &cruise, 0.1);
        assert!(!change.active());
        let after = Reading {
            gear: 4,
            x: 4_500.0,
            ..cruise
        };
        let states = run(&mut change, &after, 3.0);
        let started = states
            .iter()
            .position(|(_, raised)| raised.started)
            .unwrap();
        assert_eq!(started, 0);
        assert!(states[0].1.first);
        let event = states.iter().position(|(_, raised)| raised.event).unwrap();
        assert_eq!(event, 14, "past 0.22 s at 60 Hz");
        let second = states.iter().position(|(_, raised)| raised.second).unwrap();
        assert!((35..=37).contains(&second), "second at {second}");
        assert_eq!(states[second].0, 2);
        assert!(states.iter().any(|(state, _)| *state == 3));
        assert_eq!(states.last().unwrap().0, 0, "done by 3 s");
    }

    #[test]
    fn a_change_holds_the_engine_rpm_and_level() {
        let mut change = GearChange::default();
        let record = &GEAR_RECORDS[0];
        let mut terms = EngineTerms::default();
        let mut reading = Reading {
            gear: 2,
            x: 7_000.0,
            load: 100.0,
            engine_x: 7_000.0,
            engine_previous_x: 7_000.0,
            engine_load: 100.0,
            previous: None,
        };
        change.update(STEP, &reading, record);
        reading.gear = 3;
        reading.x = 5_000.0;
        change.update(STEP, &reading, record);
        assert_eq!(change.state, 1);
        // The revs fall from 7,000 by 2,000 over 0.6 s.
        assert!(change.rpm.value > 6_900.0);
        let mut lifted = false;
        let mut wobbled = false;
        for _ in 0..120 {
            change.update(STEP, &reading, record);
            terms.step(STEP, &change);
            if change.state == 2 {
                lifted |= terms.level(&change) > 32_767;
                wobbled |= terms.rpm().abs() > 1.0;
                assert!(change.rpm.value >= 5_000.0);
            }
        }
        assert!(lifted, "the level term");
        assert!(wobbled, "the wobble into second");
        for _ in 0..240 {
            change.update(STEP, &reading, record);
            terms.step(STEP, &change);
        }
        assert!(!change.active());
        assert_eq!(terms.level(&change), 32_767);
        assert_eq!(terms.rpm(), 0.0);
    }

    /// A down change blips: the revs fall, rise past the new gear's, fall
    /// and settle onto it, the load to 100 and back.
    #[test]
    fn a_down_change_blips() {
        let mut change = GearChange::default();
        let record = &GEAR_RECORDS[0];
        let mut reading = Reading {
            gear: 4,
            x: 4_000.0,
            load: 0.0,
            engine_x: 4_000.0,
            engine_previous_x: 4_000.0,
            engine_load: 0.0,
            previous: None,
        };
        change.update(STEP, &reading, record);
        reading.gear = 3;
        reading.x = 5_500.0;
        let mut states = Vec::new();
        let mut peak_load = 0.0f32;
        for _ in 0..180 {
            change.update(STEP, &reading, record);
            reading.engine_x = change.rpm.value;
            reading.engine_load = change.load.value;
            peak_load = peak_load.max(change.load.value);
            if states.last() != Some(&change.state) {
                states.push(change.state);
            }
        }
        assert_eq!(states, vec![4, 5, 6, 7, 0]);
        assert!(peak_load > 90.0, "the blip's load {peak_load}");
    }

    #[test]
    fn neutral_takes_no_change() {
        let mut change = GearChange::default();
        let record = &GEAR_RECORDS[0];
        let mut reading = Reading {
            gear: 2,
            x: 5_000.0,
            ..Reading::default()
        };
        change.update(STEP, &reading, record);
        reading.gear = NEUTRAL;
        let raised = change.update(STEP, &reading, record);
        assert!(!raised.started && !change.active());
        reading.gear = 2;
        reading.x = 2_000.0;
        let raised = change.update(STEP, &reading, record);
        assert!(!raised.started, "under 3,000 an up change is not taken");
    }
}
