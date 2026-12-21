//! The opponents' nitrous (item 89, `tools/research-races/RACES.md` R4
//! "nitrous request policy" and "refill and outstanding-item audit"): when a
//! racer's controller fires its car's bottle and when it lets go.
//!
//! - **The tuning** per skill row (`0x538 + 0x68 * skill`, the AI tuning
//!   `ai_pace` decodes): the cooldown (`+0x568`), the last lap's (`+0x56C`),
//!   the least left to fire with (`+0x570`), the longest a burst runs
//!   (`+0x574`), the drag's least gear (`+0x588`, plus one) and the reserve
//!   flag (`+0x589`).
//! - **Eligibility** (`0x40D850`): enough in the bottle or already firing, all
//!   four wheels down, no classified contact, the driven wheels' slip average
//!   at most 2 m/s (`0x402660`), the gear at least the least (2, or the drag's
//!   by skill) and the revs inside the transmission's window (`0x402590`: from
//!   the change-down point to 95% of the way to the change-up one,
//!   `0x5946E0`, `0x594670`).
//! - **The request** (`0x416F70`, the controller's virtual `+0xA0`): in a
//!   drag, eligibility alone; elsewhere also the reserve kept back until the
//!   last quarter of the last lap, a burst's time limit, the cooldown since
//!   the last release (none near the finish) and, unless the car is under 80%
//!   of its lane's speed or in lanes 2 to 5, the lane speeds ahead
//!   (`0x412220`) not falling for a second.
//! - **The controller** (`0x42ABD0`): an active burst is let go when it is no
//!   longer eligible (every frame, `0x40D850`) or no longer requested (a full
//!   planning frame, `0x416F70`), stamping `K+0x7AC` (`0x41E500`); the action
//!   (`0x40E390`, then `0x420810`) fires an inactive bottle the request
//!   asks for, stamping `K+0x7A8` (`0x41E4F0`).
//!
//! The arithmetic follows the research's transliteration
//! (`r4_nitrous_policy_vectors.py`, 232 cases pinned below): `f32` stores
//! where the instructions store, wide intermediates, the clock's tick the
//! compiled `0x784268`.
//!
//! Ours, where the port lacks the original's input: the share past the start
//! (`0x5D5D10` of the car's route coordinate and the start checkpoint) and the
//! last lap come from the entrant's route and laps (`career_field`); the
//! contact is a wall's (`0x5A0160` on each of the body's records: a type-3
//! body whose normal's height is under 0.1, the racer's world contact's
//! wall; a car pair's record is none); the transmission's
//! change-up and change-down points are the port's own tables
//! (`car_driveline::DrivelineSpec::shift_up`, `shift_down`, the per-shift
//! draw) with the second draw (`T+0x7C`) taken as zero; every action that
//! drives the road asks for the boost each frame (`0x40E390`).
//!
//! The bottle's refill by the race's progress (`0x6016A0`, item 180, N57b
//! B12) is [`refill`]'s, its caller the entrant's (`career_field`). Not here:
//! the Outrun mode and the debug globals.

use crate::ai_pace::AiTuning;
use crate::car_nitrous::Bottle;

fn c(value: f32) -> f64 {
    f64::from(value)
}

/// `0x784268`: the race clock's tick in seconds (`1 / 4000`, slightly
/// over).
const TICK: f32 = crate::ai_planner_tables::TICK_SECONDS;
/// `0x7E8D90`'s original image: the least gear in an ordinary race (2 is
/// first; 0 is reverse and 1 neutral).
pub const ORDINARY_MINIMUM_GEAR: i32 = 2;
/// The wheels down for all four (`C+0x424`).
const WHEELS_DOWN: i32 = 4;
/// `0x402660`: the driven wheels' slip average a burst is refused over.
const TRACTION_LIMIT: f32 = 2.0;
/// `0x783538`: how far up the window's span the effective upper bound sits.
const WINDOW_SHARE: f32 = 0.95;
/// `0x7FBED8`'s resting value: the debug rpm is off.
pub const DEBUG_RPM_OFF: f32 = 100.0;
/// `0x78425C`, `0x783B58`, `0x783B5C`: near the finish is more than 75%
/// of the route's percent past the start; the reserve is one second.
const NEAR_SCALE: f32 = 0.01;
const NEAR_LIMIT: f32 = 0.75;
const RESERVE: f32 = 1.0;
/// `0x78435C`, `0x783B60`, `0x783B68`: the lane speed under which a lane
/// counts as unlimited, the car's share of its lane's speed under which
/// condition A holds (`0x783B64`'s 1 in Outrun) and a burst's second of
/// straight road for condition B.
const LIMIT_EPSILON: f32 = 0.001;
const SPEED_SHARE: f32 = 0.8;
const STRAIGHT_SECONDS: f64 = 1.0;

/// A skill row's nitrous fields (`0x538 + 0x68 * skill`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// `+0x568`, `+0x56C`: seconds since the last release a burst waits, and
    /// on the last lap.
    pub cooldown: f32,
    pub last_lap_cooldown: f32,
    /// `+0x570`: the least in the bottle to start with, seconds.
    pub minimum_remaining: f32,
    /// `+0x574`: the longest a burst runs before the request lets go.
    pub duration_limit: f32,
    /// `+0x588` plus one: the drag's least gear.
    pub drag_minimum_gear: i32,
    /// `+0x589`: keep a second back until the last quarter of the last lap.
    pub reserve: bool,
}

impl Row {
    /// The row for `skill` (`K.virtual78`, at least 0; the port's ten rows
    /// are the most it holds).
    pub fn of(tuning: &AiTuning, skill: i32) -> Row {
        let at = usize::try_from(skill.max(0)).unwrap_or(0);
        let row = &tuning.rows[at.min(tuning.rows.len() - 1)];
        Row {
            cooldown: row.floats[12],
            last_lap_cooldown: row.floats[13],
            minimum_remaining: row.floats[14],
            duration_limit: row.floats[15],
            drag_minimum_gear: i32::from(row.drag_minimum_gear),
            reserve: row.reserve != 0,
        }
    }
}

/// Seconds from `then` to `now`: the signed 32-bit tick difference times the
/// tick, not an unsigned elapsed time.
fn age(now: i32, then: i32) -> f64 {
    f64::from(now.wrapping_sub(then)) * f64::from(TICK)
}

/// `0x78426C`: a car's speed (`+0x430`, m/s) to miles an hour.
pub const MPH: f32 = 2.237;
/// `0x7A5660`: the least speed a firing bottle boosts at, mph.
pub const BOOST_MPH: f32 = 5.0;

/// A car's speed in mph as `0x5ECDB0` reads it (and its inline copy at
/// `0x5F5F04`): `+0x430`, the length of its `velocity` (m/s), times
/// [`MPH`]; not the forward speed `+0x42C`, so a car sliding across its
/// heading is read at its whole speed. No `fabs`: only the pedal takes one.
pub fn mph(velocity: [f32; 3]) -> f32 {
    (velocity[0] * velocity[0] + velocity[1] * velocity[1] + velocity[2] * velocity[2]).sqrt() * MPH
}

/// `0x5ECDB0`: whether a car whose bottle fires at `stage` (`0x59FA30` on
/// `+0x40`, 0 when it does not) boosts rather than purges: its driver's
/// pedal (`D+0x20C`) over 0.001 either way (`0x78435C`) and the car at 5 mph
/// or more (`0x7A5660`). The original gives the stage when it purges and 0
/// when it boosts: the racers' boost and purge sounds (`car_sounds`), their
/// flame or purge at the exhausts (`0x5F5EF6..0x5F5F4A`) and their lamps'
/// trail (`0x61AE90`) all read it.
pub fn boosting(stage: usize, gas: f32, mph: f32) -> bool {
    stage != 0 && gas.abs() > crate::car_nitrous::BOOST_THROTTLE && mph >= BOOST_MPH
}

/// `0x401820`: a stamp is set unless it is 0 or `0x7FFFFFFF`.
pub fn timer_active(stamp: i32) -> bool {
    stamp != 0 && stamp != 0x7FFF_FFFF
}

/// `0x412220`: the lane speeds from `start` to the collection's end never
/// fall (each at least the one before). Empty, single or past the end is
/// true.
pub fn monotonic(speeds: impl IntoIterator<Item = f32>, start: usize) -> bool {
    let mut previous = None::<f32>;
    for speed in speeds.into_iter().skip(start) {
        if let Some(before) = previous {
            if !(speed >= before) {
                return false;
            }
        }
        previous = Some(speed);
    }
    true
}

/// An element's lane speed (`0x40AFC0`): lane 0 `+0x40`, lanes 2 to 5
/// `0x3C + 4 lane`, any other 0.
pub fn lane_speed(speeds: &[f32; 5], lane: i32) -> f32 {
    match lane {
        0 => speeds[0],
        2..=5 => speeds[lane as usize - 1],
        _ => 0.0,
    }
}

/// The wheels whose slip the traction gate averages (`0x592870`): the drive's
/// by the rear's share of the torque (`+0x2D0`): the front pair under 0.2,
/// all four to 0.8, the rear pair past it.
pub fn driven_wheels(rear_bias: f32) -> [bool; 4] {
    if rear_bias < 0.2 {
        [true, true, false, false]
    } else if rear_bias <= 0.8 {
        [true; 4]
    } else {
        [false, false, true, true]
    }
}

/// `0x402660`: the average of the included wheels' absolute slips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traction {
    pub average: f32,
    pub reject: bool,
}

/// The wheels' slips along (`C+0x3B4 + 8 i`), the `included` ones summed as
/// `f32`s and averaged; over 2 refuses a burst, no wheel at all passes.
pub fn traction(values: &[f32; 4], included: &[bool; 4]) -> Traction {
    let mut total = 0.0f32;
    let mut count = 0u32;
    for (value, included) in values.iter().zip(included) {
        if *included {
            total += value.abs();
            count += 1;
        }
    }
    let average = if count > 0 {
        total / count as f32
    } else {
        total
    };
    Traction {
        average,
        reject: average > TRACTION_LIMIT,
    }
}

/// `0x402590`: the revs' window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub reject: bool,
    /// The effective upper bound, for a mover that has one.
    pub upper: Option<f32>,
    pub rpm: f32,
}

/// The revs' gate for a mover (1 full physics, 3 the mellow mover; any other
/// is not held to it): the rpm must be from `lower` to `lower + (upper -
/// lower) * 0.95` (both ends pass). `debug` is `0x7FBED8`, 100 when off.
pub fn rpm_window(mover: u8, rpm: f32, lower: f32, upper: f32, debug: f32) -> Window {
    if mover != 1 && mover != 3 {
        return Window {
            reject: false,
            upper: None,
            rpm,
        };
    }
    let effective = (c(lower) + (c(upper) - c(lower)) * c(WINDOW_SHARE)) as f32;
    let rpm = if debug == DEBUG_RPM_OFF { rpm } else { debug };
    Window {
        reject: rpm != effective.min(lower.max(rpm)),
        upper: Some(effective),
        rpm,
    }
}

/// `0x5946E0`, `0x594670`: the full transmission's bounds for a gear
/// (boolean argument 0): the lower is `T+0x7C` plus the gear's `T+0xA8`
/// entry; the upper is `T+0x80` (gear 3) or `T+0x78` plus the gear's `T+0x84`
/// entry, at most the engine's `cap`. Each sum stored as an `f32`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub lower: f32,
    pub upper: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn transmission(
    gear: i32,
    base78: f32,
    base80: f32,
    lower7c: f32,
    gear84: f32,
    gear_a8: f32,
    cap: f32,
) -> Bounds {
    let base = if gear == 3 { base80 } else { base78 };
    Bounds {
        lower: (c(lower7c) + c(gear_a8)) as f32,
        upper: ((c(base) + c(gear84)) as f32).min(cap),
    }
}

/// What `0x40D850` reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eligibility {
    /// `0x592480`: seconds left in the bottle.
    pub remaining: f32,
    /// `0x59FA30`: firing now.
    pub active: bool,
    /// `C+0x424`: wheels down.
    pub state: i32,
    /// A classified contact on the body: one of its records `0x5A0160`
    /// holds for, a wall.
    pub contact: bool,
    pub traction_reject: bool,
    /// `C+0x434`.
    pub gear: i32,
    pub drag: bool,
    pub rpm_reject: bool,
}

impl Default for Eligibility {
    fn default() -> Eligibility {
        Eligibility {
            remaining: 5.0,
            active: false,
            state: WHEELS_DOWN,
            contact: false,
            traction_reject: false,
            gear: 6,
            drag: false,
            rpm_reject: false,
        }
    }
}

/// `0x40D850`: whether the car may fire (or keep firing).
pub fn eligible(row: &Row, input: &Eligibility) -> bool {
    if input.remaining < row.minimum_remaining && !input.active {
        return false;
    }
    let least = if input.drag {
        row.drag_minimum_gear
    } else {
        ORDINARY_MINIMUM_GEAR
    };
    input.state == WHEELS_DOWN
        && !input.contact
        && !input.traction_reject
        && input.gear >= least
        && !input.rpm_reject
}

/// Why the request came out as it did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// A tracked mover (kind 4) or no participant.
    Early,
    /// A drag: eligibility alone.
    Drag,
    Reserve,
    Duration,
    Cooldown,
    /// Condition A or B held: the eligibility's answer.
    Eligibility,
    /// Neither did.
    SpeedTimer,
}

impl Verdict {
    /// The research's name for it.
    pub fn name(self) -> &'static str {
        match self {
            Verdict::Early => "early",
            Verdict::Drag => "drag eligibility",
            Verdict::Reserve => "reserve",
            Verdict::Duration => "duration",
            Verdict::Cooldown => "cooldown",
            Verdict::Eligibility => "eligibility",
            Verdict::SpeedTimer => "speed/timer",
        }
    }
}

/// What `0x416F70` reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Policy<'a> {
    /// The race clock, ticks (`0x86518C`).
    pub now: i32,
    /// `K+0x7A8`, `+0x7AC`, `+0x7B0`.
    pub start: i32,
    pub stop: i32,
    pub straight: i32,
    pub active: bool,
    /// `0x592480`.
    pub remaining: f32,
    pub last_lap: bool,
    /// `0x5D5D10` of the car's route percent and the start checkpoint.
    pub delta: f32,
    /// Race kind 7 (not in the port).
    pub outrun: bool,
    pub drag: bool,
    /// The mover kind (`C+0x28`).
    pub mover: u8,
    /// The car has a race participant (`C+0x1C`).
    pub participant: bool,
    /// The request's lane (`Q+0x30C`).
    pub lane: i32,
    /// `C+0x430`.
    pub speed: f32,
    /// The lane's speed limit (`0x4024F0`, or `0x40AFC0` on the collection's
    /// active element).
    pub limit: f32,
    /// The collection's elements' lane speeds, and the car's own element.
    pub speeds: &'a [f32],
    pub index: usize,
    /// `0x40D850`'s answer.
    pub available: bool,
}

impl Default for Policy<'_> {
    fn default() -> Self {
        Policy {
            now: 100_000,
            start: 1,
            stop: 1,
            straight: 0,
            active: false,
            remaining: 5.0,
            last_lap: false,
            delta: 50.0,
            outrun: false,
            drag: false,
            mover: 1,
            participant: true,
            lane: 0,
            speed: 10.0,
            limit: 20.0,
            speeds: &[10.0, 20.0],
            index: 0,
            available: true,
        }
    }
}

/// What `0x416F70` answered and what it left behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decision {
    pub request: bool,
    /// `K+0x7B0` after the call.
    pub straight: i32,
    pub near_finish: bool,
    pub verdict: Verdict,
    pub condition_a: bool,
    pub condition_b: bool,
}

/// `0x416F70`: whether an action may ask for the boost.
pub fn policy(row: &Row, p: &Policy) -> Decision {
    let mut decision = Decision {
        request: false,
        straight: p.straight,
        near_finish: false,
        verdict: Verdict::Early,
        condition_a: false,
        condition_b: false,
    };
    if p.mover == 4 || !p.participant {
        return decision;
    }
    if p.drag {
        decision.verdict = Verdict::Drag;
        decision.request = p.available;
        return decision;
    }
    let delta = if p.delta < 0.0 {
        c(p.delta) + 100.0
    } else {
        c(p.delta)
    };
    let near = p.last_lap && delta * c(NEAR_SCALE) > c(NEAR_LIMIT);
    decision.near_finish = near;
    if row.reserve && p.remaining <= RESERVE && !near && !p.outrun {
        decision.verdict = Verdict::Reserve;
        return decision;
    }
    let limit = if p.outrun { 2.0 } else { c(row.duration_limit) };
    if p.active && age(p.now, p.start) >= limit {
        decision.verdict = Verdict::Duration;
        return decision;
    }
    let cooldown = if near {
        0.0
    } else if p.last_lap {
        c(row.last_lap_cooldown)
    } else {
        c(row.cooldown)
    };
    if !p.active && age(p.now, p.stop) <= cooldown {
        decision.verdict = Verdict::Cooldown;
        return decision;
    }
    let share = if p.outrun { 1.0 } else { c(SPEED_SHARE) };
    let a =
        (2..=5).contains(&p.lane) || p.limit <= LIMIT_EPSILON || c(p.speed) / c(p.limit) < share;
    let mut straight = p.straight;
    if !monotonic(p.speeds.iter().copied(), p.index) {
        straight = 0;
    } else if !timer_active(straight) {
        straight = p.now;
    }
    let b = timer_active(straight) && age(p.now, straight) > STRAIGHT_SECONDS;
    decision.straight = straight;
    decision.condition_a = a;
    decision.condition_b = b;
    decision.verdict = if a || b {
        Verdict::Eligibility
    } else {
        Verdict::SpeedTimer
    };
    decision.request = p.available && (a || b);
    decision
}

/// What the car is doing, as the gates read it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// The mover kind: 1 full physics, 3 the mellow mover, 4 the belt.
    pub mover: u8,
    /// `C+0x424`: the wheels down.
    pub state: i32,
    pub contact: bool,
    pub traction: Traction,
    /// `C+0x434`, 2 first.
    pub gear: i32,
    pub window: Window,
}

/// One frame of a racer, as its nitrous controller reads it.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// The race clock, ticks.
    pub now: i32,
    pub dt: f32,
    pub drag: bool,
    /// The race is on (stage 4).
    pub racing: bool,
    /// The racer has its result and is parked.
    pub parked: bool,
    /// A full planning frame (`0x42ABD0`), when the policy lets go a burst;
    /// the rest check eligibility alone.
    pub full: bool,
    /// The racer's action asked the boost on this full planning (`0x40E390`
    /// in its execution, `+0x1FF`): only then is an inactive bottle fired
    /// (`0x420810`, N57b B11).
    pub asked: bool,
    pub motion: Motion,
    pub last_lap: bool,
    pub delta: f32,
    pub lane: i32,
    pub speed: f32,
    pub limit: f32,
    pub speeds: &'a [f32],
    pub index: usize,
    /// Race kind 7, an outrun: no reserve, a 2 s burst, the lane share 1
    /// (`0x416F70`).
    pub outrun: bool,
    /// The car has a race participant (`C+0x1C`): a race's racer, or free
    /// roam's from its outrun's start to its end (S13_STEP4 Task 6).
    pub participant: bool,
}

/// What the race tells a racer of the finish: whether it runs its last lap
/// and `0x5D5D10` of its route percent and the start checkpoint (ours:
/// `career_field::Entrant::step` sets both from its place and laps).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Finish {
    pub last_lap: bool,
    pub delta: f32,
}

/// `0x7A56A0`, `0x7A56A4`: the share of the bottle an AI racer's progress
/// refills by, ordinary and in a drag (`0x6016A0`).
const REFILL_AMOUNT: f32 = 0.5;
const REFILL_DRAG: f32 = 0.0;
/// `0x7A569C`: the refill's cadence, seconds, strictly past.
const REFILL_SECONDS: f64 = 1.0;
/// `0x78425C`: a percent's share.
const PERCENT: f32 = 0.01;

/// The shared racer update's refill for an AI racer (`0x6016A0`, its
/// non-style branch, `r4_refill_vectors`' caller): on while the race's
/// byte `0x89E7E7` is, for a racer's descriptor (type 2) with its last tick
/// (`racer+0x28`) set and more than a second gone, the route's percent
/// gained since (`0x5D5D10`, wrapped; no less than 0, `0x401050` a max)
/// times 0.01, times 0.5 (0 in a drag). The share to refill by, or `None`
/// with no call; the caller then stores the percent and the tick.
pub fn refill(
    enabled: bool,
    descriptor_type: i32,
    last: u32,
    now: u32,
    wrapped_delta: f32,
    drag: bool,
) -> Option<f32> {
    if !enabled || descriptor_type != 2 || last == 0 || last == 0x7FFF_FFFF {
        return None;
    }
    let age = f64::from(now.wrapping_sub(last) as i32) * c(TICK);
    if !(age > REFILL_SECONDS) {
        return None;
    }
    let share = (c(wrapped_delta.max(0.0)) * c(PERCENT)) as f32;
    let amount = if drag { REFILL_DRAG } else { REFILL_AMOUNT };
    Some((c(share) * c(amount)) as f32)
}

/// A burst begun or let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Started,
    Stopped,
}

/// A racer's nitrous: the bottle and the controller's three stamps
/// (`K+0x7A8` the last start, `+0x7AC` the last release, `+0x7B0` since when
/// the road has been straight), all 0 as the constructor leaves them
/// (`0x4260B0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Controller {
    pub row: Row,
    pub bottle: Bottle,
    start: i32,
    stop: i32,
    straight: i32,
}

impl Controller {
    pub fn new(row: Row, bottle: Bottle) -> Controller {
        Controller {
            row,
            bottle,
            start: 0,
            stop: 0,
            straight: 0,
        }
    }

    /// Back at the line: a full bottle and the stamps cleared.
    pub fn reset(&mut self) {
        *self = Controller::new(self.row, Bottle::new(self.bottle.setup()));
    }

    fn request(&mut self, frame: &Frame, active: bool, available: bool) -> bool {
        let decision = policy(
            &self.row,
            &Policy {
                now: frame.now,
                start: self.start,
                stop: self.stop,
                straight: self.straight,
                active,
                remaining: self.bottle.charge(),
                last_lap: frame.last_lap,
                delta: frame.delta,
                outrun: frame.outrun,
                drag: frame.drag,
                mover: frame.motion.mover,
                participant: frame.participant,
                lane: frame.lane,
                speed: frame.speed,
                limit: frame.limit,
                speeds: frame.speeds,
                index: frame.index,
                available,
            },
        );
        self.straight = decision.straight;
        decision.request
    }

    fn available(&self, frame: &Frame, active: bool) -> bool {
        let m = &frame.motion;
        eligible(
            &self.row,
            &Eligibility {
                remaining: self.bottle.charge(),
                active,
                state: m.state,
                contact: m.contact,
                traction_reject: m.traction.reject,
                gear: m.gear,
                drag: frame.drag,
                rpm_reject: m.window.reject,
            },
        )
    }

    /// One frame: an active burst let go when it is no longer eligible (or,
    /// on a full planning frame, requested), an inactive bottle fired when
    /// the policy asks, then the bottle drains. A racer not racing or parked
    /// fires nothing.
    pub fn step(&mut self, frame: &Frame) -> Option<Event> {
        let active = self.bottle.firing();
        let mut held = active;
        let mut event = None;
        if active {
            let available = self.available(frame, true);
            let keep = frame.racing
                && !frame.parked
                && if frame.full {
                    self.request(frame, true, available)
                } else {
                    available
                };
            if !keep {
                held = false;
                self.stop = frame.now;
                event = Some(Event::Stopped);
            }
        }
        if !held && frame.racing && !frame.parked && frame.asked {
            let available = self.available(frame, false);
            if self.request(frame, false, available) && self.bottle.charge() > 0.0 {
                self.start = frame.now;
                held = true;
                event = Some(Event::Started);
            }
        }
        self.bottle.step(held, frame.dt);
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_nitrous::Setup;

    /// `0x5ECDB0`'s edges: the pedal strictly over 0.001 either way, 5 mph
    /// and over, and only while the bottle fires; the speed the velocity's
    /// length (`+0x430`), so a car sliding at 3 m/s 50 degrees across its
    /// heading boosts (6.7 mph) where its forward speed (1.93 m/s, 4.3 mph)
    /// would purge.
    #[test]
    fn boosting_is_the_pedal_over_a_thousandth_from_5_mph() {
        assert!(!boosting(1, 0.001, 30.0));
        assert!(boosting(1, 0.0011, 30.0));
        assert!(boosting(1, -0.0011, 30.0));
        assert!(!boosting(1, 1.0, 4.99));
        assert!(boosting(1, 1.0, 5.0));
        assert!(!boosting(0, 1.0, 30.0));
        assert!(!boosting(3, 1.0, mph([2.2, 0.0, 0.0])));
        assert!(boosting(3, 1.0, mph([-2.3, 0.0, 0.0])));
        let (across, along) = 50f32.to_radians().sin_cos();
        let sliding = [3.0 * along, 3.0 * across, 0.0];
        assert!(boosting(3, 1.0, mph(sliding)));
        assert!(!boosting(3, 1.0, sliding[0] * MPH));
    }

    /// `0x592870`: the drive's wheels by the rear's share, and the traction
    /// average over them only.
    #[test]
    fn the_driven_wheels_are_the_drives() {
        assert_eq!(driven_wheels(0.0), [true, true, false, false]);
        assert_eq!(driven_wheels(0.19), [true, true, false, false]);
        assert_eq!(driven_wheels(0.2), [true; 4]);
        assert_eq!(driven_wheels(0.5), [true; 4]);
        assert_eq!(driven_wheels(0.8), [true; 4]);
        assert_eq!(driven_wheels(1.0), [false, false, true, true]);
        // A rear-driven car lighting its rear tyres is refused; the idle
        // front pair does not dilute it.
        let slips = [0.1, 0.1, 3.0, 2.0];
        let rear = traction(&slips, &driven_wheels(1.0));
        assert!(rear.reject, "{rear:?}");
        let all = traction(&slips, &[true; 4]);
        assert!(!all.reject, "{all:?}");
    }

    fn row() -> Row {
        // Skill 5: the cooldowns 6 and 3, 1.5 s to start with, 3.5 s a
        // burst, the fourth gear in a drag, a reserve kept.
        Row {
            cooldown: 6.0,
            last_lap_cooldown: 3.0,
            minimum_remaining: 1.5,
            duration_limit: 3.5,
            drag_minimum_gear: 5,
            reserve: true,
        }
    }

    fn controller(seconds: f32) -> Controller {
        Controller::new(
            row(),
            Bottle::new(Setup {
                capacity: seconds,
                factor: 1.0,
            }),
        )
    }

    fn motion(gear: i32) -> Motion {
        Motion {
            mover: 1,
            state: 4,
            contact: false,
            traction: Traction {
                average: 0.0,
                reject: false,
            },
            gear,
            window: Window {
                reject: false,
                upper: Some(6000.0),
                rpm: 4000.0,
            },
        }
    }

    fn frame(now: i32, speeds: &[f32]) -> Frame<'_> {
        Frame {
            now,
            dt: 1.0 / 60.0,
            drag: false,
            racing: true,
            parked: false,
            full: true,
            asked: true,
            motion: motion(4),
            last_lap: false,
            delta: 10.0,
            lane: 0,
            speed: 10.0,
            limit: 20.0,
            speeds,
            index: 0,
            outrun: false,
            participant: true,
        }
    }

    /// A drag fires on eligibility alone: from the drag's least gear, with
    /// the tyres hooked up, and lets go when the revs leave the window.
    #[test]
    fn a_drag_fires_on_eligibility_alone() {
        let mut nitrous = controller(4.0);
        let mut f = Frame {
            drag: true,
            ..frame(10_000, &[])
        };
        // Fourth gear is under skill 5's fifth (gear 5).
        f.motion = motion(4);
        assert_eq!(nitrous.step(&f), None);
        f.motion = motion(5);
        f.motion.traction = Traction {
            average: 3.0,
            reject: true,
        };
        assert_eq!(nitrous.step(&f), None, "spinning wheels");
        f.motion.traction.reject = false;
        assert_eq!(nitrous.step(&f), Some(Event::Started));
        assert!(nitrous.bottle.firing());
        assert_eq!(nitrous.step(&f), None);
        // Revs out of the window: let go on any frame, full or not.
        f.full = false;
        f.motion.window.reject = true;
        assert_eq!(nitrous.step(&f), Some(Event::Stopped));
        assert!(!nitrous.bottle.firing());
        // And it can start again at once: a drag has no cooldown.
        f.motion.window.reject = false;
        assert_eq!(nitrous.step(&f), Some(Event::Started));
        // A bottle fires only when the racer's action asked it on a full
        // planning (`0x40E390`, `0x420810`, N57b B11).
        let mut unasked = controller(4.0);
        f.asked = false;
        assert_eq!(unasked.step(&f), None);
        f.asked = true;
        assert_eq!(unasked.step(&f), Some(Event::Started));
    }

    /// The bottle drains a second a second and ends at empty; an empty
    /// bottle (or one under the least) never fires.
    #[test]
    fn the_bottle_runs_out() {
        let mut nitrous = controller(2.0);
        let mut f = Frame {
            drag: true,
            ..frame(10_000, &[])
        };
        f.motion = motion(5);
        assert_eq!(nitrous.step(&f), Some(Event::Started));
        let mut frames = 0;
        while nitrous.bottle.firing() && frames < 600 {
            f.now += 67;
            assert_eq!(nitrous.step(&f), None);
            frames += 1;
        }
        assert!(!nitrous.bottle.firing());
        assert!((115..=125).contains(&frames), "{frames}");
        assert_eq!(nitrous.bottle.charge(), 0.0);
        assert_eq!(nitrous.step(&f), None, "empty");
        // A bottle under the row's least never starts.
        let mut small = controller(1.0);
        assert_eq!(small.step(&f), None);
    }

    /// A lap race waits out its cooldown from the last release, a shorter
    /// one on the last lap and none near the finish, and keeps a second back
    /// until the last quarter of the last lap.
    #[test]
    fn a_lap_race_keeps_its_cooldown_and_reserve() {
        let speeds = [20.0f32; 4];
        let mut nitrous = controller(6.0);
        // The stamps are 0: the clock's first six seconds (24,000 ticks)
        // are the cooldown.
        assert_eq!(nitrous.step(&frame(23_999, &speeds)), None);
        assert_eq!(nitrous.step(&frame(24_001, &speeds)), Some(Event::Started));
        // A full frame past the burst's 3.5 s lets go (the bottle held still).
        let mut f = frame(24_001 + 13_999, &speeds);
        f.dt = 0.0;
        assert_eq!(nitrous.step(&f), None);
        f.now += 2;
        assert_eq!(nitrous.step(&f), Some(Event::Stopped));
        // Released at `f.now`: six seconds again, three on the last lap, none
        // near the finish.
        let released = f.now;
        assert_eq!(nitrous.step(&frame(released + 23_999, &speeds)), None);
        let mut last = frame(released + 11_999, &speeds);
        last.last_lap = true;
        last.dt = 0.0;
        assert_eq!(nitrous.step(&last), None);
        last.now = released + 12_001;
        let mut again = nitrous.clone();
        assert_eq!(again.step(&last), Some(Event::Started));
        let mut near = last;
        near.now = released + 1;
        near.delta = 80.0;
        assert_eq!(nitrous.step(&near), Some(Event::Started));
        // Whatever is left under a second is the reserve, kept for the last
        // quarter of the last lap; and a bottle under the row's least to
        // start with does not start.
        let mut low = controller(4.0);
        low.bottle.step(true, 3.4);
        low.bottle.step(false, 0.0);
        assert!((low.bottle.charge() - 0.6).abs() < 1e-3);
        let mut f = frame(90_000, &speeds);
        assert_eq!(low.step(&f), None);
        f.last_lap = true;
        f.delta = 80.0;
        assert_eq!(low.step(&f), None);
        // With the least in the bottle the reserve is only what is left past
        // it: the row's 1.5 s least is over the reserve's second.
        let mut kept = controller(4.0);
        kept.bottle.step(true, 2.0);
        kept.bottle.step(false, 0.0);
        assert!(kept.bottle.charge() > 1.5);
        assert_eq!(kept.step(&frame(90_000, &speeds)), Some(Event::Started));
    }

    /// Under 80% of its lane's speed a car fires; at the limit it needs the
    /// road ahead to be rising or level for a second.
    #[test]
    fn a_car_at_its_limit_needs_a_second_of_straight() {
        let rising = [10.0f32, 12.0, 14.0, 16.0];
        let mut nitrous = controller(4.0);
        let mut f = frame(30_000, &rising);
        f.speed = 20.0;
        assert_eq!(nitrous.step(&f), None, "the timer starts");
        f.now += 3_999;
        assert_eq!(nitrous.step(&f), None);
        f.now += 2;
        assert_eq!(nitrous.step(&f), Some(Event::Started));
        // A road falling away clears the timer.
        let mut nitrous = controller(4.0);
        let falling = [16.0f32, 14.0, 12.0, 10.0];
        let mut f = frame(30_000, &rising);
        f.speed = 20.0;
        assert_eq!(nitrous.step(&f), None);
        f.speeds = &falling;
        f.now += 2_000;
        assert_eq!(nitrous.step(&f), None);
        f.speeds = &rising;
        f.now += 3_000;
        assert_eq!(nitrous.step(&f), None, "the timer began again");
        // Under 80% of the lane's speed, no wait.
        let mut slow = controller(4.0);
        let mut f = frame(30_000, &falling);
        f.speed = 15.0;
        assert_eq!(slow.step(&f), Some(Event::Started));
    }

    /// A parked racer, or one not racing, lets go and fires nothing; a
    /// burst on the belt (mover 4) ends on the next full frame.
    #[test]
    fn a_parked_racer_and_the_belt_fire_nothing() {
        let speeds = [20.0f32; 4];
        let mut nitrous = controller(4.0);
        let mut f = frame(30_000, &speeds);
        f.racing = false;
        assert_eq!(nitrous.step(&f), None);
        f.racing = true;
        assert_eq!(nitrous.step(&f), Some(Event::Started));
        f.parked = true;
        assert_eq!(nitrous.step(&f), Some(Event::Stopped));
        let mut belt = controller(4.0);
        let mut f = frame(30_000, &speeds);
        f.motion.mover = 4;
        assert_eq!(belt.step(&f), None);
        f.motion.mover = 1;
        assert_eq!(belt.step(&f), Some(Event::Started));
        f.motion.mover = 4;
        f.full = false;
        assert_eq!(belt.step(&f), None, "a fast frame checks eligibility only");
        f.full = true;
        assert_eq!(belt.step(&f), Some(Event::Stopped));
        belt.reset();
        assert_eq!(belt.bottle.charge(), 4.0);
    }
}
