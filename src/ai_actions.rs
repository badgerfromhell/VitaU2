//! An opponent's goals and actions (item 160, S4 of
//! `tools/research-opponents/OPPONENTS.md`), as the race run reads them
//! (`tools/research-races/RACES.md` R4).
//!
//! - The planning cadence (`0x42ABD0`): a racer plans when its slot of 8
//!   frames (4 on a drag) comes round and 0.2 s have passed; the road
//!   goal's ordinary request (`0x42B340`).
//! - The action candidates (`0x42D0F0`): recovery, Get Unstuck, pass,
//!   rollover, block and avoid in order, each by its priority threshold;
//!   blocking (`0x423A10`), passing's scan, side and offset (`0x429890`),
//!   and each action's lifetime (`0x42B940`, `0x42B7F0`, `0x42F330`).
//! - The lane fallback (`0x420ED0`, `0x40F4A0`): the nearest available lane
//!   and the request it makes.
//! - The obstruction (`0x4275E0`): two cars' predicted paths (`0x425910` ..
//!   `0x425A40`: straight or inertial), swept boxes along them (`0x4040A0` ..
//!   `0x4044C0`) and the first collision's time.
//! - The avoid search (`0x428FD0`, `0x42BF00`): lane transitions with a
//!   drag's exclusions, the lane and offset searches and the fallback.
//! - Get Unstuck (`0x40E7C0`, `0x414440`, `0x40DF50`) and the racer's
//!   recovery (`0x42C0C0`): contacts, departures, the slow-progress reset
//!   and the race routes' reset ranges.
//!
//! The arithmetic follows the research's transliterations
//! (`r4_action_*`, `r4_lane_fallback`, `r4_obstruction`, `r4_prediction`,
//! `r4_avoid_search`, `r4_unstuck`, `r4_racer_recovery`): wide
//! intermediates, `f32` stores where the instructions store.

use crate::ai_collection::random;
use crate::ai_driver::sine16;
use crate::ai_planner::{heading16, path_append, segment, PathCar};
use crate::ai_planner_tables as t;
use crate::ai_steering::f32w;

fn c(value: f32) -> f64 {
    f64::from(value)
}

fn f(value: f64) -> f64 {
    f32w(value)
}

/// A tick's seconds (`0x784268`).
fn tick() -> f64 {
    c(t::TICK_SECONDS)
}

/// The signed ticks between two times.
pub fn signed(v: i64) -> i64 {
    i64::from((v & 0xFFFF_FFFF) as u32 as i32)
}

/// Seconds since a start (`race.int14`'s ticks).
pub fn age(now: i64, start: i64) -> f64 {
    signed(now - start) as f64 * tick()
}

/// A timer is running unless 0 or the unset `0x7FFFFFFF`.
pub fn timer_active(start: i64) -> bool {
    start != 0 && start != 0x7FFF_FFFF
}

// ---------------------------------------------------------------- schedule

#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    pub full: bool,
    pub cycle: Option<i64>,
    pub slot_match: bool,
    pub age: f64,
    pub timer: f32,
    pub stored_last: i64,
}

/// Whether a controller plans this frame (`0x42ABD0`): a human's kind 1
/// controller 2 always; a racer's or traffic's slot (of 8, 4 for a drag's
/// racer off the belt) and 0.2 s since its last; others by their countdown.
#[allow(clippy::too_many_arguments)]
pub fn schedule(
    kind: i32,
    frame: i64,
    now: i64,
    last: i64,
    car_slot: i64,
    car_count: i64,
    drag: bool,
    special_drag: bool,
    mover: i32,
    controller: i32,
    countdown: f32,
    dt: f32,
    has_action: bool,
) -> Schedule {
    let age = age(now, last);
    let mut slot_match = false;
    let mut cycle = None;
    let timer = f(c(countdown) - c(dt));
    let mut full;
    if kind == 1 && controller == 2 {
        full = true;
    } else if kind == 1 || kind == 2 {
        let n = if kind == 2 && (drag || special_drag) && mover != 4 {
            4
        } else {
            8
        };
        cycle = Some(n);
        let slot = frame - (frame / n) * n;
        slot_match = slot == car_slot && (kind == 1 || slot < car_count);
        full = age >= f(0.2) && slot_match;
    } else {
        full = timer <= 0.0;
    }
    full = full || !has_action;
    Schedule {
        full,
        cycle,
        slot_match,
        age,
        timer: if full { f(timer + f(0.1)) } else { timer } as f32,
        stored_last: if full { now } else { last },
    }
}

/// An action's two-second pause.
pub fn paused(now: i64, start: i64) -> bool {
    timer_active(start) && age(now, start) < 2.0
}

/// A row ahead as the road goal reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AheadRow {
    pub coordinate: f32,
    pub relative_speed: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DefaultPlan {
    pub minimum: f32,
    pub attempt: bool,
    pub accepted: bool,
    /// The request as the action's words hold it: the lane, `+4` the
    /// target lateral and `+8` the slope in metres a metre, which the
    /// planner hands `0x41D530` as its target and its slope (`0x420D40`,
    /// `0x40FC80`; R4's text named the two the other way round,
    /// `tools/research-ai-behaviour/REPORT.md` fix 1).
    pub request: (i32, f32, f32),
    pub temporary_path: bool,
}

/// The road goal's ordinary request (`0x42B340`): lane 0, the target
/// lateral 0 (the lane's line), back to it at 0.05 m a metre (0.2 on Street
/// X, `0x783680`); an optimised plan tried when it changes the request and
/// no car closes within 0.75 s.
pub fn default_plan(
    rows: &[AheadRow],
    active_coordinate: f32,
    current: (i32, f32, f32),
    street: bool,
    optimizer_ok: bool,
) -> DefaultPlan {
    let slope = f(if street { 0.2 } else { 0.05 });
    let mut minimum = f(99999.0);
    for row in rows {
        let delta = f(c(row.coordinate) - c(active_coordinate));
        let rate = c(row.relative_speed);
        let candidate = if rate.abs() <= f(0.1) {
            99999.0
        } else {
            (-1.0 / rate) * delta
        };
        if candidate > 0.0 && candidate < minimum {
            minimum = f(candidate);
        }
    }
    let (lane, target, current_slope) = current;
    let eps = c(t::EPSILON);
    let changed = lane != 0 || c(target).abs() > eps || (c(current_slope) - slope).abs() > eps;
    let attempt = minimum > f(0.75) && changed;
    let accepted = attempt && optimizer_ok;
    let copied = accepted || lane != 0;
    DefaultPlan {
        minimum: minimum as f32,
        attempt,
        accepted,
        request: if copied {
            (0, 0.0, slope as f32)
        } else {
            current
        },
        temporary_path: accepted,
    }
}

/// The obstruction wrapper: a plan stands when nothing is hit within the
/// horizon.
pub fn obstruction_clear(plan_ok: bool, object_found: bool, time: f32, horizon: f32) -> bool {
    plan_ok && (!object_found || time > horizon)
}

// ------------------------------------------------------------------- goals

/// A goal's kind by id (`0x42AB10`'s jump table `0x42ABA0`): its
/// constructor, or the ambient goal (type 8) when none.
pub fn goal_constructor(goal_id: i64, table: &[u32; 11]) -> Option<u32> {
    let index = (goal_id - 1) as u32;
    let destination = if index <= 10 {
        table[index as usize]
    } else {
        0x42_AB40
    };
    match destination {
        0x42_AA3D => Some(0x40_CA20),
        0x42_AA64 => Some(0x40_CA70),
        0x42_AA8C => Some(0x40_CAB0),
        0x42_AAB4 => Some(0x40_CAF0),
        0x42_AAD4 => Some(0x40_CB30),
        0x42_AAF5 => Some(0x40_CB80),
        0x42_AB16 => Some(0x40_DAF0),
        _ => None,
    }
}

// -------------------------------------------------------------- candidates

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub typ: Option<i32>,
    pub score: i32,
    pub called: Vec<usize>,
    pub replace: bool,
    pub request_mutated: bool,
}

/// The action candidates in order (`0x42D0F0`): recovery (9), Get Unstuck
/// (11), pass (1), rollover (13), block (4), avoid (0), each skipped when
/// current or over its threshold; else drive (6).
#[allow(clippy::too_many_arguments)]
pub fn choose(
    current: i32,
    priority: i32,
    behavior: usize,
    street: bool,
    scores: &[i32; 6],
    permit: (bool, bool),
    allow_recovery: bool,
    rollover: bool,
    allocation: bool,
) -> Candidate {
    let thresholds = [500, 400, 300, 500, [200, 200, 400][behavior], 100];
    let types = [9, 11, 1, 13, 4, 0];
    let mut called = Vec::new();
    for i in 0..6 {
        let typ = types[i];
        if current == typ
            || priority > thresholds[i]
            || (i == 0 && !allow_recovery)
            || (i == 4 && street)
        {
            continue;
        }
        called.push(i);
        let score = if i == 3 && rollover {
            500
        } else if i != 3 {
            scores[i]
        } else {
            -1
        };
        if score <= -1 || (i == 2 && !permit.0) || (i == 5 && !permit.1) {
            continue;
        }
        return Candidate {
            typ: allocation.then_some(typ),
            score,
            called,
            replace: allocation && score > priority,
            request_mutated: i == 5,
        };
    }
    Candidate {
        typ: allocation.then_some(6),
        score: 0,
        called,
        replace: allocation && 0 > priority,
        request_mutated: false,
    }
}

/// A context row as Block reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockRow {
    pub eligible: bool,
    pub speed: f32,
    pub lateral: f32,
    pub lower: f32,
    pub upper: f32,
    pub gap: f32,
    pub lengths: f32,
    pub relative: f32,
    pub human: bool,
    pub coordinate: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blocked {
    pub index: usize,
    pub gap: f32,
    pub side: f32,
}

/// Block's target (`0x423A10`'s candidate): the first eligible row behind,
/// on the road, closing within 2 s (30 for a human) or a human within 35 m.
pub fn block(
    rows: &[BlockRow],
    active: usize,
    ratio: f32,
    start_gate: bool,
    first_coordinate: f32,
    add_lengths: bool,
) -> Option<Blocked> {
    if ratio <= f(0.8) as f32 || start_gate {
        return None;
    }
    for (index, r) in rows.iter().enumerate().skip(active + 1) {
        if !r.eligible || r.speed < 10.0 {
            continue;
        }
        let lateral = c(r.lateral);
        let side = f(if lateral > 0.0 {
            lateral - c(r.upper)
        } else {
            c(r.lower) - lateral
        });
        let mut gap = c(r.gap);
        if add_lengths {
            gap = f(c(r.lengths) + gap);
        }
        let rel = c(r.relative);
        if !(side < 0.0
            && gap < 0.0
            && c(first_coordinate) < c(r.coordinate)
            && gap > -50.0
            && rel > -5.0)
        {
            return None;
        }
        let mut candidate = false;
        if rel > f(0.001) {
            let time = (gap / rel).abs();
            candidate = time <= if r.human { 30.0 } else { 2.0 } && time < 99999.0;
        }
        if candidate || (r.human && gap > -35.0) {
            return Some(Blocked {
                index,
                gap: gap as f32,
                side: side as f32,
            });
        }
        return None;
    }
    None
}

/// A row as passing scans it.
#[derive(Clone, Debug, PartialEq)]
pub struct PassRow<R> {
    pub gap: f32,
    pub lengths: f32,
    pub eligible: bool,
    pub gap_gate: bool,
    pub relative: f32,
    pub planned: R,
    pub plan_ok: bool,
}

/// Passing's scan from the farthest row back: each row ahead to pass leaves
/// its planned request, the last that planned is the target.
pub fn pass_scan<R: Clone>(rows: &[PassRow<R>], current: R) -> (Option<usize>, R, i32) {
    let mut target = None;
    let mut request = current;
    for i in (0..rows.len()).rev() {
        let r = &rows[i];
        let gap = f(c(r.gap) - c(r.lengths));
        if !(gap > 0.0 && r.eligible && (r.gap_gate || gap < 10.0 && r.relative < 1.0)) {
            continue;
        }
        request = r.planned.clone();
        if r.plan_ok {
            target = Some(i);
        }
    }
    let score = if target.is_some() { 100 } else { -1 };
    (target, request, score)
}

/// Which side to pass on (`0x429890`): 1 either, 2 left, 3 right.
#[allow(clippy::too_many_arguments)]
pub fn pass_side(
    self_lateral: f32,
    target_lateral: f32,
    gap: f64,
    self_length: f32,
    target_length: f32,
    kind: i32,
    curve: f32,
    self_width: f32,
    target_width: f32,
    lower: f32,
    upper: f32,
) -> i32 {
    let (s, tl) = (c(self_lateral), c(target_lateral));
    let clear = gap - (5.0 + c(self_length) + c(target_length)) > 0.0;
    let mut selected = 3;
    if !(kind == 3 && tl < 5.0) {
        if s.abs() <= 1.0 && tl.abs() <= 1.0 && gap > 50.0 && c(curve).abs() >= f(0.12) {
            selected = if curve > 0.0 { 3 } else { 2 };
        } else if (s - tl).abs() < 2.0 && clear {
            selected = 1;
        } else {
            selected = if s > tl { 3 } else { 2 };
        }
    }
    let w = c(self_width) + c(target_width) + 5.0;
    let low = tl - w >= c(lower);
    let high = tl + w <= c(upper);
    if (selected == 1 || selected == 2) && !low {
        if high && clear {
            return 3;
        }
    } else if (selected == 1 || selected == 3) && !high && low && clear {
        return 2;
    }
    selected
}

/// Passing's lateral offset: past the target by both widths and 3 m, on the
/// chosen side; the request's second word 0.05.
pub fn pass_offset(
    selected: i32,
    lane: i32,
    self_lateral: f32,
    target_lateral: f32,
    old: f32,
    self_width: f32,
    target_width: f32,
) -> (f32, Option<f32>) {
    let (s, tl) = (c(self_lateral), c(target_lateral));
    let delta = f(tl - s);
    let w = f(c(self_width) + c(target_width) + 3.0);
    let mut new = c(old);
    if (tl - new).abs() < w.abs() {
        if selected == 2 || (selected == 1 && delta > 0.0) {
            new = f(tl - w);
        } else if selected == 3 || (selected == 1 && delta < 0.0) {
            new = f(tl + w);
        }
    }
    if lane == -1 {
        (old, None)
    } else {
        (new as f32, Some(f(0.05) as f32))
    }
}

/// The closing test (`0x403A40`) as passing reads it.
pub fn gap_gate(
    gap: f64,
    relative: f64,
    own_accel: f32,
    other_accel: f32,
    same_direction: bool,
    horizon: f64,
) -> (f64, bool) {
    let a = if same_direction {
        c(own_accel) - c(other_accel)
    } else {
        c(own_accel) + c(other_accel)
    };
    let threshold = -((horizon * a * 0.5 + relative) * horizon);
    (threshold, gap < threshold)
}

// --------------------------------------------------------------- lifetimes

/// Pass done (`0x42B940`): 3 s in and the target 10 m behind past both
/// lengths, or no row.
pub fn pass_complete(now: i64, start: i64, row: bool, gap: f32, lengths: f32) -> bool {
    age(now, start) >= 3.0 && (!row || c(gap) < -f(c(lengths) + 10.0))
}

/// Pass given up (`0x42B7F0`): no row, or 3 s in still 10 m behind it with
/// no prediction.
pub fn pass_abort(now: i64, start: i64, row: bool, gap: f32, prediction: bool) -> bool {
    !row || (age(now, start) > 3.0 && gap > 0.0 && !prediction && gap > 10.0)
}

/// Block's scalar (`0x41CC40`): by the time to the target on the compiled
/// curve `0x7E9BF0`, its default under 10 m or no closing.
pub fn block_scalar(gap: f64, relative: f64) -> f32 {
    let points = [
        [t::BLOCK_CURVE[0], t::BLOCK_CURVE[1]],
        [t::BLOCK_CURVE[2], t::BLOCK_CURVE[3]],
    ];
    let default = t::BLOCK_CURVE[1];
    if gap < 10.0 || relative.abs() <= f(0.001) {
        return default;
    }
    let x = f(gap / relative);
    if x <= c(points[0][0]) {
        return points[0][1];
    }
    if x >= c(points[1][0]) {
        return points[1][1];
    }
    let [a, b] = points;
    f(c(a[1]) + (c(b[1]) - c(a[1])) * (x - c(a[0])) / (c(b[0]) - c(a[0]))) as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvoidBranch {
    Slow,
    Accelerate,
    Ordinary,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvoidControls {
    pub branch: AvoidBranch,
    pub target: f32,
    pub field1f4: f32,
    pub field1f8: f32,
    pub automatic: bool,
    pub boost_call: bool,
    pub aux_call: bool,
    pub predicted: Option<f64>,
}

/// Avoid's controls (`0x42F330`): with no plan, slow behind a car that
/// will still be over 3 m ahead, or accelerate past it.
#[allow(clippy::too_many_arguments)]
pub fn avoid_controls(
    speed: f32,
    relative: f32,
    gap: f32,
    time: f32,
    accel: f32,
    cap: f32,
    drag: bool,
    special: bool,
    plan: bool,
    target_flag: bool,
    target_kind3: bool,
    old_target: f32,
) -> AvoidControls {
    let (mut slow, mut fast) = (false, false);
    let mut predicted = None;
    if !plan && !target_flag && !target_kind3 {
        if c(time).abs() <= f(0.001) {
            slow = gap > 0.0;
        } else {
            let p = (c(accel) * c(time) * 0.5 + c(relative)) * c(time) + c(gap);
            predicted = Some(p);
            slow = p > 3.0;
            fast = !slow;
        }
    }
    if slow && !special {
        let target = f((c(speed) + c(relative).min(0.0) * -0.25).max(20.0));
        return AvoidControls {
            branch: AvoidBranch::Slow,
            target: target as f32,
            field1f4: time,
            field1f8: 2.0,
            automatic: false,
            boost_call: false,
            aux_call: false,
            predicted,
        };
    }
    if fast {
        return AvoidControls {
            branch: AvoidBranch::Accelerate,
            target: f(2.0 * c(cap)) as f32,
            field1f4: 0.0,
            field1f8: 0.0,
            automatic: false,
            boost_call: true,
            aux_call: true,
            predicted,
        };
    }
    AvoidControls {
        branch: AvoidBranch::Ordinary,
        target: if drag { cap } else { old_target },
        field1f4: 0.0,
        field1f8: 2.0,
        automatic: !drag,
        boost_call: false,
        aux_call: true,
        predicted,
    }
}

/// Avoid done (`0x42BA80`): no row or target; a drag's when nothing new is
/// hit; on a route's lane change, past the widths; else nothing hit and,
/// for a type-3 target, 10 m clear; then the time limit. A new hit retargets
/// and shortens its time to 0.25 s.
#[allow(clippy::too_many_arguments)]
pub fn avoid_complete<T: Clone>(
    age_seconds: f64,
    limit: f64,
    row: bool,
    target: bool,
    drag: bool,
    hit: Option<T>,
    drag_gate: bool,
    route: Option<f32>,
    width: f32,
    self_length: f32,
    kind3: bool,
    gap: f32,
    time: f32,
) -> (bool, Option<T>, f32) {
    if !row || !target {
        return (true, None, time);
    }
    let permit = if drag {
        hit.is_none() || !drag_gate
    } else if let Some(delta) = route {
        -(c(width) + c(self_length)) > c(delta)
    } else {
        hit.is_none() && (!kind3 || gap < -10.0)
    };
    let done = permit && (drag || age_seconds >= limit);
    if done {
        (true, None, time)
    } else {
        let retime = if hit.is_none() { time } else { 0.25 };
        (false, hit, retime)
    }
}

// ------------------------------------------------------------ lane fallback

/// A node's reversed tangent (`0x401AA0`): the previous node's, negated.
fn tangent(packed: [i16; 2], previous: Option<[i16; 2]>, reverse: bool) -> [f64; 2] {
    let scale = f(1.0 / 32767.0);
    let source = if reverse {
        previous.unwrap_or(packed)
    } else {
        packed
    };
    let sign = if reverse { -1.0 } else { 1.0 };
    [
        f(sign * f64::from(source[0]) * scale),
        f(sign * f64::from(source[1]) * scale),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct NearestLane {
    pub lane: i32,
    pub lateral: Option<f32>,
    pub trials: Vec<(i32, f64, f64, bool)>,
}

/// The nearest available lane to a point (`0x40F4A0`), the reversed
/// direction's 6 to 9 (handed back as 2 to 5 only for direction 1), outside
/// an excluded interval.
#[allow(clippy::too_many_arguments)]
pub fn nearest_lane(
    point: [f32; 2],
    node_position: [f32; 2],
    packed: [i16; 2],
    previous: Option<[i16; 2]>,
    reverse: i32,
    widths: [u16; 2],
    lane_bytes: &[i8; 10],
    available: &[bool; 10],
    exclude: (i32, i32),
    node: bool,
) -> NearestLane {
    if !node {
        return NearestLane {
            lane: -1,
            lateral: None,
            trials: Vec::new(),
        };
    }
    let [dx, dy] = if reverse != 0 {
        tangent(packed, previous, true)
    } else {
        let scale = f(1.0 / 32767.0);
        [f64::from(packed[0]) * scale, f64::from(packed[1]) * scale]
    };
    let lateral =
        f((c(point[0]) - c(node_position[0])) * dy - (c(point[1]) - c(node_position[1])) * dx);
    let shift = |bound: i32| {
        if reverse != 0 && bound != 255 {
            bound + 4
        } else {
            bound
        }
    };
    let (lower, upper) = (shift(exclude.0), shift(exclude.1));
    let unrestricted = lower == 255 || upper == 255;
    let mut best = -1;
    let mut distance = f(9e9);
    let mut trials = Vec::new();
    let lanes = if reverse != 0 { 6..10 } else { 2..6 };
    for lane in lanes {
        if !available[lane as usize] || (!unrestricted && lower <= lane && lane <= upper) {
            continue;
        }
        let base = f64::from(lane_bytes[lane as usize]) * f64::from(widths[0].max(widths[1]))
            / 256.0
            / 128.0;
        let delta = (base - lateral).abs();
        let take = delta < distance;
        trials.push((lane, base, delta, take));
        if take {
            best = lane;
            distance = f(delta);
        }
    }
    NearestLane {
        lane: if best != -1 && reverse == 1 {
            best - 4
        } else {
            best
        },
        lateral: Some(lateral as f32),
        trials,
    }
}

/// A request: lane, offset, slope (gain), timestamp.
pub type LaneRequest = (i32, f32, f32, i64);

/// A fresh request on a lane (`0x405410`): the timestamp kept running only
/// with the unset slope.
pub fn initialize(old: LaneRequest, lane: i32, now: i64, gain: f32, live999: f32) -> LaneRequest {
    let timer = if (c(gain) - c(live999)).abs() > c(t::EPSILON) {
        0
    } else if timer_active(old.3) {
        old.3
    } else {
        now
    };
    (lane, 0.0, gain, timer)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fallback {
    pub result: bool,
    pub request: LaneRequest,
    pub geometry_reset: bool,
}

/// The lane fallback (`0x420ED0`): a lane 2 to 5 stands; else the nearest
/// lane's trial; else, when the request's lane is invalid here, lane 0.
pub fn lane_request_fallback(
    request: LaneRequest,
    nearest: i32,
    trial_success: bool,
    collection_permission: bool,
) -> Fallback {
    if (2..=5).contains(&request.0) {
        return Fallback {
            result: true,
            request,
            geometry_reset: false,
        };
    }
    if nearest != -1 {
        let trial = initialize(
            (-1, 0.0, 0.0, 0),
            nearest,
            100_001,
            t::AVOID_GAIN_MAX,
            t::UNSET_999,
        );
        if trial_success {
            return Fallback {
                result: true,
                request: trial,
                geometry_reset: false,
            };
        }
    }
    let valid = request.0 != -1 && (matches!(request.0, 0..=2) || collection_permission);
    if valid {
        Fallback {
            result: false,
            request,
            geometry_reset: false,
        }
    } else {
        Fallback {
            result: false,
            request: initialize(request, 0, 100_001, t::AVOID_GAIN_MAX, t::UNSET_999),
            geometry_reset: true,
        }
    }
}

// -------------------------------------------------------------- obstruction

fn dot2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn sub2(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [f(a[0] - b[0]), f(a[1] - b[1])]
}

/// A vector at a speed (`0x43CEB0`).
pub fn normalize(v: [f64; 2], speed: f64) -> [f64; 2] {
    let div = f(v[0].hypot(v[1]) / speed);
    if div != 0.0 {
        [f(v[0] / div), f(v[1] / div)]
    } else {
        [1.0, 0.0]
    }
}

/// When a point moving at `v` is within `r` of the axis's origin.
pub fn interval(v: f64, p: f64, r: f64) -> [f64; 2] {
    let (v, p, r) = (f(v), f(p), f(r));
    if v.abs() >= c(t::AXIS_EPSILON) {
        let lo = f(-(p + r) / v);
        let hi = f((r - p) / v);
        if v < 0.0 {
            [hi, lo]
        } else {
            [lo, hi]
        }
    } else if p.abs() > r {
        [9999.0, 9999.0]
    } else {
        [-9999.0, 9999.0]
    }
}

/// Two intervals' overlap, as the original's sort reads it.
pub fn intersect(a: [f64; 2], b: [f64; 2]) -> Option<[f64; 2]> {
    let mut values = [a[0], a[1], b[0], b[1]];
    values.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let (lo, hi) = (values[1], values[2]);
    (a[0] <= lo && lo < a[1] && b[0] <= lo && lo < b[1]).then_some([lo, hi])
}

/// An oriented box: its two axes and half extents.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweptBox {
    pub axes: [[f64; 2]; 2],
    pub extent: [f64; 2],
}

impl SweptBox {
    pub fn new(axis: [f64; 2], extent: [f64; 2]) -> SweptBox {
        let a = [f(axis[0]), f(axis[1])];
        SweptBox {
            axes: [a, [-a[1], a[0]]],
            extent: [f(extent[0]), f(extent[1])],
        }
    }
}

/// Two boxes' first contact as one moves against the other (`0x4043F0`):
/// the separating axes' intervals intersected.
pub fn swept(
    a: &SweptBox,
    b: &SweptBox,
    position: [f64; 2],
    velocity: [f64; 2],
) -> (f64, [[f64; 2]; 4]) {
    let none = c(t::FAR);
    let intervals = [(a, b, 1), (a, b, 0), (b, a, 1), (b, a, 0)].map(|(owner, other, index)| {
        let axis = owner.axes[index];
        let projected: f64 = other
            .axes
            .iter()
            .zip(other.extent)
            .map(|(o, e)| f(dot2(axis, *o) * e).abs())
            .sum();
        let radius = f(owner.extent[index].abs() + projected);
        interval(f(dot2(velocity, axis)), f(dot2(position, axis)), radius)
    });
    let mut combined = Some(intervals[0]);
    for entry in &intervals[1..] {
        combined = combined.and_then(|c| intersect(c, *entry));
        if combined.is_none() {
            return (none, intervals);
        }
    }
    let [lo, hi] = combined.unwrap();
    let time = if lo > 0.0 {
        lo
    } else if lo < 0.0 && 0.0 < hi {
        0.0
    } else {
        none
    };
    (time, intervals)
}

/// A car as the obstruction predicts it along its path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mover {
    pub position: [f64; 2],
    pub speed: f64,
    pub velocity: [f64; 2],
    pub axis: [f64; 2],
    pub extent: [f64; 2],
    pub accel: f64,
}

/// The first collision's time of two cars along their paths within the
/// horizon (`0x4275E0`): each car stepped node to node at its speed, the
/// boxes swept at each step; `FAR` for none.
pub fn predict(
    path_a: &[[f64; 2]],
    path_b: &[[f64; 2]],
    a0: &Mover,
    b0: &Mover,
    horizon: f64,
) -> (bool, f64) {
    let path_a: Vec<[f64; 2]> = path_a.iter().map(|p| [f(p[0]), f(p[1])]).collect();
    let path_b: Vec<[f64; 2]> = path_b.iter().map(|p| [f(p[0]), f(p[1])]).collect();
    let three = |p: &[f64; 2]| [p[0] as f32, p[1] as f32, 0.0];
    let nodes_a: Vec<[f32; 3]> = path_a.iter().map(three).collect();
    let nodes_b: Vec<[f32; 3]> = path_b.iter().map(three).collect();
    predict_on(
        &nodes_a,
        |i| path_a[i],
        &nodes_b,
        |i| path_b[i],
        a0,
        b0,
        horizon,
    )
}

/// [`predict`] over the planner's own paths, read in place (ours, item 62:
/// no lists built): an `f32` point widened is what `predict` rounds it to,
/// and the segment search reads the points' XY alone.
pub fn predict_points(
    path_a: &[[f32; 3]],
    path_b: &[[f32; 3]],
    a0: &Mover,
    b0: &Mover,
    horizon: f64,
) -> (bool, f64) {
    let wide = |p: [f32; 3]| [c(p[0]), c(p[1])];
    predict_on(
        path_a,
        |i| wide(path_a[i]),
        path_b,
        |i| wide(path_b[i]),
        a0,
        b0,
        horizon,
    )
}

/// The node `i`'s swept box along a path read by `point`: the first along
/// `first`, a later one along the span from the node before.
fn box_at(
    point: &impl Fn(usize) -> [f64; 2],
    i: usize,
    first: [f64; 2],
    extent: [f64; 2],
) -> SweptBox {
    let axis = if i == 0 {
        first
    } else {
        normalize(sub2(point(i - 1), point(i)), 1.0)
    };
    SweptBox::new(axis, extent)
}

/// [`predict`]'s stepping, each path its points for the segment search
/// (their XY) and its rounded points by index.
fn predict_on(
    nodes_a: &[[f32; 3]],
    point_a: impl Fn(usize) -> [f64; 2],
    nodes_b: &[[f32; 3]],
    point_b: impl Fn(usize) -> [f64; 2],
    a0: &Mover,
    b0: &Mover,
    horizon: f64,
) -> (bool, f64) {
    let none = c(t::FAR);
    let eps = c(t::EPSILON);
    let three = |p: &[f64; 2]| [p[0] as f32, p[1] as f32, 0.0];
    let (count_a, count_b) = (nodes_a.len(), nodes_b.len());
    let mut ia = segment(
        nodes_a,
        three(&a0.position),
        [a0.velocity[0] as f32, a0.velocity[1] as f32],
        a0.speed as f32,
    );
    let mut ib = segment(
        nodes_b,
        three(&b0.position),
        [b0.velocity[0] as f32, b0.velocity[1] as f32],
        dot2(b0.velocity, b0.axis) as f32,
    );
    let mut a = [f(a0.position[0]), f(a0.position[1])];
    let mut b = [f(b0.position[0]), f(b0.position[1])];
    let mut sa = f(a0.speed).max(eps);
    let mut sb = f(b0.speed).max(eps);
    let mut elapsed = 0.0;
    let mut result = none;
    let mut frames = 0;
    // A span's box stands while the car is on it.
    let mut boxes = (ia < count_a && ib < count_b).then(|| {
        (
            box_at(&point_a, ia, a0.axis, a0.extent),
            box_at(&point_b, ib, b0.axis, b0.extent),
        )
    });
    while let Some((box_a, box_b)) = boxes.as_mut().filter(|_| elapsed <= horizon) {
        let da = sub2(point_a(ia), a);
        let db = sub2(point_b(ib), b);
        let la = f(da[0].hypot(da[1]));
        let lb = f(db[0].hypot(db[1]));
        let ta = f(la / sa);
        let step = f(ta.min(lb / sb));
        let va = normalize(da, sa);
        let vb = normalize(db, sb);
        let (collision, _) = swept(box_a, box_b, sub2(b, a), sub2(vb, va));
        frames += 1;
        if 0.0 <= collision && collision <= step {
            result = f(elapsed + collision);
            break;
        }
        for (pos, delta, length, speed) in [(&mut a, da, la, sa), (&mut b, db, lb, sb)] {
            let q = if length.abs() > c(t::DIST_EPSILON) {
                f(step * speed / length)
            } else {
                0.0
            };
            for j in 0..2 {
                pos[j] = f(pos[j] + delta[j] * q);
            }
        }
        sa = f(step * f(a0.accel) + sa).max(eps);
        sb = f(step * f(b0.accel) + sb).max(eps);
        if (ta - step).abs() <= eps {
            ia += 1;
            if ia >= count_a {
                break;
            }
            *box_a = box_at(&point_a, ia, a0.axis, a0.extent);
        } else {
            ib += 1;
            if ib >= count_b {
                break;
            }
            *box_b = box_at(&point_b, ib, b0.axis, b0.extent);
        }
        elapsed = f(elapsed + step);
        if frames > 40 {
            break;
        }
    }
    (result < horizon && (result - none).abs() > eps, result)
}

/// A car's body axis from its heading word.
pub fn body(heading: i64) -> [f64; 3] {
    [f(sine16(heading + 0x4000)), f(sine16(heading)), 0.0]
}

/// The car a predicted path's first point is measured from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PredictCar {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub heading: i64,
    pub signed_speed: f32,
}

fn append_point(
    path: &mut Vec<[f32; 3]>,
    p: [f32; 3],
    car: Option<&PredictCar>,
    flag: bool,
) -> bool {
    let path_car = car.map(|car| {
        let b = body(car.heading);
        PathCar {
            position: car.position,
            velocity: [car.velocity[0], car.velocity[1]],
            body: [b[0] as f32, b[1] as f32],
            speed: car.signed_speed,
        }
    });
    let mut first = false;
    path_append(path, p, path_car.as_ref(), flag, &mut first)
}

fn normalized3(v: [f64; 3]) -> [f64; 3] {
    let v = [f(v[0]), f(v[1]), f(v[2])];
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length != 0.0 {
        [f(v[0] / length), f(v[1] / length), f(v[2] / length)]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// A straight predicted path (`0x425910`, `0x425980`): five points along
/// the velocity (the body's heading under 1 m/s), a fifth of the distance
/// apart.
pub fn straight(
    distance: f32,
    velocity: [f32; 3],
    position: [f32; 3],
    heading: i64,
    car: Option<&PredictCar>,
) -> Vec<[f32; 3]> {
    let v = velocity.map(c);
    let u = if (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() >= 1.0 {
        normalized3(v)
    } else {
        body(heading)
    };
    let spacing = f(c(distance) * c(t::SPEED_RISE));
    let mut path = Vec::new();
    for i in 0..5 {
        let d = f(f64::from(i) * spacing);
        let p = [
            f(c(position[0]) + u[0] * d) as f32,
            f(c(position[1]) + u[1] * d) as f32,
            f(c(position[2]) + u[2] * d) as f32,
        ];
        append_point(&mut path, p, car, false);
    }
    path
}

/// An inertial predicted path (`0x4259C0`, `0x425A40`): stepped 0.1 s at a
/// time under the acceleration, until it turns back, reaches the distance
/// or 20 points; straight when the acceleration outweighs the velocity.
pub fn inertial(
    distance: f32,
    velocity: [f32; 3],
    position: [f32; 3],
    accel: [f32; 3],
    heading: i64,
    car: Option<&PredictCar>,
) -> (Vec<[f32; 3]>, bool) {
    let mut v = [c(velocity[0]), c(velocity[1])];
    let mut p = [c(position[0]), c(position[1])];
    let a = [c(accel[0]), c(accel[1])];
    let original = v;
    if v[0].hypot(v[1]) * c(t::INERTIAL_ACCEL) < a[0].hypot(a[1]) {
        return (straight(distance, velocity, position, heading, car), true);
    }
    let mut path = Vec::new();
    let mut accumulated = 0.0;
    let dt = c(t::INERTIAL_DT);
    if distance > 0.0 {
        for _ in 0..20 {
            let nv = [f(v[0] + a[0] * dt), f(v[1] + a[1] * dt)];
            let np = [f(p[0] + nv[0] * dt), f(p[1] + nv[1] * dt)];
            append_point(&mut path, [np[0] as f32, np[1] as f32, 0.0], car, true);
            accumulated = f(accumulated + (p[0] - np[0]).hypot(p[1] - np[1]));
            let d = nv[0] * original[0] + nv[1] * original[1];
            p = np;
            v = nv;
            if d < 0.0 || accumulated >= c(distance) || path.len() >= 20 {
                break;
            }
        }
    }
    (path, false)
}

/// A prediction's horizon (`0x404910`): the controller's horizon times its
/// speed, or twice the velocity's, at least 125 m.
pub fn horizon(velocity: [f32; 3], controller: Option<(f32, f32)>) -> f64 {
    let least = c(t::CONTEXT_RADIUS);
    match controller {
        Some((horizon, speed)) => least.max(c(horizon) * c(speed)),
        None => {
            let v = velocity.map(c);
            least.max((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() * c(t::PREDICT_SPEED_SCALE))
        }
    }
}

/// A car as the obstruction's dispatch reads it (`0x4275E0`'s prelude).
#[derive(Clone, Debug, PartialEq)]
pub struct Predicted {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub direction: [f32; 3],
    pub accel: [f32; 3],
    pub heading: i64,
    pub descriptor: i32,
    pub signed_speed: f32,
    pub speed430: f32,
    pub controller_kind: i32,
    /// The controller's horizon (`virtual60`) and speed (`+0x430`).
    pub controller: Option<(f32, f32)>,
    pub action: Option<i32>,
    pub car: bool,
    pub path_car: Option<PredictCar>,
}

/// A predicted path's wrapper (`0x425910` straight self, `0x425980`
/// straight other, `0x4259C0` inertial self, `0x425A40` inertial other);
/// `None` when a self wrapper has no controller.
pub fn wrapper(name: u32, obj: &Predicted) -> Option<Vec<[f32; 3]>> {
    let other = matches!(name, 0x42_5980 | 0x42_5A40);
    let heading = if other {
        heading_of([obj.direction[0], obj.direction[1]])
    } else {
        obj.heading
    };
    if !other && obj.controller.is_none() {
        return None;
    }
    let distance = f(horizon(obj.velocity, obj.controller)) as f32;
    let car = obj.path_car.as_ref();
    Some(if matches!(name, 0x42_59C0 | 0x42_5A40) {
        inertial(
            distance,
            obj.velocity,
            obj.position,
            obj.accel,
            heading,
            car,
        )
        .0
    } else {
        straight(distance, obj.velocity, obj.position, heading, car)
    })
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub struct ObstructionSetup<'a> {
    /// The two paths, borrowed unless a wrapper replaced one (ours, item
    /// 62: no copies).
    pub path_a: std::borrow::Cow<'a, [[f32; 3]]>,
    pub path_b: std::borrow::Cow<'a, [[f32; 3]]>,
    pub calls: Vec<u32>,
    pub speeds: [f64; 2],
    pub scales: [f64; 2],
    pub other_dot: f64,
}

/// One car's side of the obstruction's prelude ([`obstruction_setup`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ObstructionSide<'a> {
    pub path: std::borrow::Cow<'a, [[f32; 3]]>,
    /// The wrappers run: the fast car's, the reversing car's.
    #[cfg_attr(not(test), allow(dead_code))]
    pub calls: [Option<u32>; 2],
    pub speed: f64,
    pub scale: f64,
}

fn reversing_action(action: Option<i32>) -> bool {
    matches!(action.unwrap_or(0x16), 9 | 0x16 | 0x0D)
}

fn obstruction_side<'a>(
    path: &'a [[f32; 3]],
    car: &Predicted,
    // The wrapper of a fast car and whether this is one, then a reversing
    // car's and whether this is one with its path empty or not.
    (fast, is_fast): (u32, bool),
    (back, goes_back): (u32, impl Fn(bool) -> bool),
    speed: f64,
    mut scale: f64,
) -> ObstructionSide<'a> {
    let mut path = std::borrow::Cow::Borrowed(path);
    let mut calls = [None; 2];
    if is_fast {
        if let Some(points) = wrapper(fast, car) {
            path = std::borrow::Cow::Owned(points);
        }
        calls[0] = Some(fast);
    }
    let mut speed = speed;
    if goes_back(path.is_empty()) {
        if let Some(points) = wrapper(back, car) {
            path = std::borrow::Cow::Owned(points);
        }
        calls[1] = Some(back);
        speed = f(speed.abs());
        scale = c(t::PREDICT_REVERSE_SCALE);
    }
    speed = speed.max(c(t::EPSILON));
    if speed < c(t::PREDICT_SLOW) {
        scale = c(t::PREDICT_SLOW_SCALE);
    }
    ObstructionSide {
        path,
        calls,
        speed,
        scale,
    }
}

/// The planning car's side: a fast type-3 car's path predicted inertially, a
/// reversing car's straight, its speed and its scale.
pub fn own_side<'a>(own: &Predicted, path: &'a [[f32; 3]]) -> ObstructionSide<'a> {
    let fast = own.descriptor == 3 && c(own.signed_speed) > c(t::REVERSING);
    let back = |empty| own.signed_speed < 0.0 && (reversing_action(own.action) || empty);
    let scale = if own.controller_kind == 4 {
        1.0
    } else {
        c(t::PREDICT_SCALE)
    };
    let (fast, back) = ((0x42_59C0, fast), (0x42_5910, back));
    obstruction_side(path, own, fast, back, c(own.speed430), scale)
}

/// The other car's side, met by a car of the controller kind `own_kind`: the
/// same whatever path is planned.
pub fn other_side<'a>(
    own_kind: i32,
    other: &Predicted,
    path: &'a [[f32; 3]],
) -> ObstructionSide<'a> {
    let fast = other.car && other.descriptor == 3 && c(other.signed_speed) > c(t::REVERSING);
    let allowed = other.car && other.controller.is_some() && matches!(other.controller_kind, 2..=4);
    let backward = other_dot(other) < 0.0 && matches!(other.descriptor, 2 | 3) && allowed;
    let back = |empty| backward && (reversing_action(other.action) || empty);
    let v = other.velocity.map(c);
    let speed = f(v.iter().map(|x| f(*x) * f(*x)).sum::<f64>().sqrt());
    let scale = match other.descriptor {
        1 if other.car => c(t::PREDICT_KIND1_SCALE),
        3 if other.car && own_kind != 4 => c(t::PREDICT_KIND3_SCALE),
        _ => c(t::PREDICT_SCALE),
    };
    let (fast, back) = ((0x42_5A40, fast), (0x42_5980, back));
    obstruction_side(path, other, fast, back, speed, scale)
}

fn other_dot(other: &Predicted) -> f64 {
    other
        .velocity
        .iter()
        .zip(other.direction)
        .map(|(x, y)| c(*x) * c(y))
        .sum()
}

/// The obstruction's prelude (`0x4275E0`): a fast type-3 car's path
/// predicted inertially, a reversing car's straight, the two speeds and
/// their scales by the cars' kinds.
#[cfg(test)]
pub fn obstruction_setup<'a>(
    own: &Predicted,
    other: &Predicted,
    path_a: &'a [[f32; 3]],
    path_b: &'a [[f32; 3]],
) -> ObstructionSetup<'a> {
    let a = own_side(own, path_a);
    let b = other_side(own.controller_kind, other, path_b);
    ObstructionSetup {
        calls: [a.calls[0], b.calls[0], a.calls[1], b.calls[1]]
            .into_iter()
            .flatten()
            .collect(),
        path_a: a.path,
        path_b: b.path,
        speeds: [a.speed, b.speed],
        scales: [a.scale, b.scale],
        other_dot: other_dot(other),
    }
}

// ------------------------------------------------------------ avoid search

/// A drag lane change's exclusion row: from, to, the interval, the AI's
/// extension, direction.
pub type Exclusion = (i32, i32, f32, f32, bool, i32);

/// Whether a drag lane change is allowed at a position (`0x40B110`): not
/// inside any of its track's intervals for that change and direction (an
/// AI's interval reaching 80 m further back).
pub fn exclusions(
    rows: &[Exclusion],
    source: i32,
    dest: i32,
    position: f64,
    direction: i32,
    ai: bool,
) -> bool {
    for &(from, to, lower, upper, extend, dir) in rows {
        let lower = c(lower)
            - if ai && extend {
                c(t::DRAG_EXTENSION)
            } else {
                0.0
            };
        if (source, dest, direction) == (from, to, dir)
            && position == c(upper).min(lower.max(position))
        {
            return false;
        }
    }
    true
}

/// A lane's availability on a road (`0x40AE90`): the centre and racing
/// lines by their direction's bytes, lanes 2 to 9 by theirs.
pub fn lane_available(lane: i32, reverse: bool, road: &dyn Fn(usize) -> bool) -> bool {
    if lane == -1 {
        return false;
    }
    let mapped = if reverse && lane == 0 {
        1
    } else if reverse && (2..=5).contains(&lane) {
        lane + 4
    } else {
        lane
    };
    if (0..=1).contains(&lane) {
        return road(0x74 + 8 * mapped as usize) || road(0x75 + 8 * mapped as usize);
    }
    if (2..=9).contains(&lane) {
        return road(0x82 + mapped as usize);
    }
    false
}

fn progress(end: f64, lane: i32, ends: &[f64; 10]) -> bool {
    matches!(lane, 0 | 2 | 3 | 4 | 5) && end <= ends[lane as usize]
}

fn difference(new: i32, old: i32, ends: &[f64; 10], threshold: f64) -> bool {
    !((2..=9).contains(&new) && (2..=9).contains(&old))
        || ends[new as usize] - ends[old as usize] >= threshold
}

/// A lane change's permission (`0x412500`) on one collection element: the
/// element's lanes, their ends, the collection's end and, in a drag, the
/// raced track's exclusion rows at the race route's coordinate (car+0x8FC).
/// `kind` is the car's controller (`car+0x24`): a racer 3, with the AI's
/// 80 m lead in a drag; the player 2, which skips the ends' 25 m check;
/// traffic 4.
pub struct LanePermit<'a> {
    pub allowed: [bool; 10],
    /// The race is a drag (`0x89E7D8`): the single steps' checks.
    pub drag: bool,
    pub ends: [f64; 10],
    pub end: f64,
    pub kind: i32,
    pub rows: &'a [Exclusion],
    pub position: f64,
    pub direction: i32,
    pub ai: bool,
}

impl LanePermit<'_> {
    pub fn permits(&self, from: i32, to: i32) -> bool {
        transition(
            from,
            to,
            &self.allowed,
            &self.ends,
            self.end,
            true,
            self.kind,
            self.drag,
            false,
            self.rows,
            self.position,
            self.direction,
            self.ai,
        )
        .0
    }

    /// Whether the rows alone refuse a single step (for a log).
    pub fn excluded(&self, from: i32, to: i32) -> bool {
        !exclusions(self.rows, from, to, self.position, self.direction, self.ai)
    }

    /// `0x40AA90`: lane `lane` runs at or past the collection's end.
    pub fn runs_on(&self, lane: i32) -> bool {
        progress(self.end, lane, &self.ends)
    }

    /// `0x40AE90`: the element carries lane `lane`.
    pub fn carries(&self, lane: i32) -> bool {
        (0..10).contains(&lane) && self.allowed[lane as usize]
    }
}

/// A raced track's exclusion rows (`0x40B110`: 4211 to 4213), else none.
pub fn drag_rows(track: i32) -> &'static [Exclusion] {
    t::DRAG_EXCLUSIONS
        .iter()
        .find(|(id, _)| *id == track)
        .map_or(&[], |(_, rows)| rows)
}

/// A lane transition's permission (`0x412500`): the destination allowed and
/// its lane running far enough (25 m more than the source's), and on a drag
/// or special change each lane between allowed, not ending sooner and not
/// excluded.
#[allow(clippy::too_many_arguments)]
pub fn transition(
    source: i32,
    dest: i32,
    allowed: &[bool; 10],
    ends: &[f64; 10],
    end: f64,
    car: bool,
    kind: i32,
    drag: bool,
    special: bool,
    rows: &[Exclusion],
    position: f64,
    direction: i32,
    ai: bool,
) -> (bool, Vec<[i32; 2]>) {
    let mut steps = Vec::new();
    let open = |lane: i32| (0..10).contains(&lane) && allowed[lane as usize];
    if !matches!(dest, 0 | 2 | 3 | 4 | 5) || !open(dest) {
        return (false, steps);
    }
    if car
        && kind != 2
        && !progress(end, dest, ends)
        && !difference(dest, source, ends, c(t::LANE_PROGRESS))
    {
        return (false, steps);
    }
    if matches!(source, 2..=5) && matches!(dest, 2..=5) && (drag || special) && open(source) {
        let mut current = source;
        while current != dest {
            let next = current + if dest > current { 1 } else { -1 };
            steps.push([current, next]);
            if !open(next)
                || !difference(next, current, ends, f(-0.1))
                || !exclusions(rows, current, next, position, direction, ai)
            {
                return (false, steps);
            }
            current = next;
        }
    }
    (true, steps)
}

/// The avoid search's lane trial (`0x42BF00`): lanes out to 3 away, one
/// side first, each reached through permitted single steps and accepted by
/// its planned path.
pub fn lane_search(
    lane: i32,
    lower_first: bool,
    permitted: &dyn Fn(i32, i32) -> bool,
    accepts: &mut dyn FnMut(i32) -> bool,
    resolved_fallback: Option<i32>,
) -> (Option<i32>, Vec<(i32, bool)>) {
    let mut trials = Vec::new();
    let mut lane = lane;
    if !(2..=5).contains(&lane) {
        match resolved_fallback {
            Some(fallback) => lane = fallback,
            None => return (None, trials),
        }
    }
    for distance in 1..=3 {
        let pair = if lower_first {
            [lane - distance, lane + distance]
        } else {
            [lane + distance, lane - distance]
        };
        for candidate in pair {
            if !(2..=5).contains(&candidate) {
                continue;
            }
            let step = if candidate > lane { 1 } else { -1 };
            let mut ok = true;
            let mut x = lane;
            while x != candidate {
                if !permitted(x, x + step) {
                    ok = false;
                }
                x += step;
            }
            trials.push((candidate, ok));
            if ok && accepts(candidate) {
                return (Some(candidate), trials);
            }
        }
    }
    (None, trials)
}

/// The route context's lane shift (`0x428A8D`..`0x428C45`), after the
/// collection's refresh, on the active element's `permit`: none when the
/// request's lane is carried and either the car's controller is kind 2 or
/// the lane runs to the collection's end; none for a lane off 2 to 9; else
/// one draw (`0x5EA500`, under 0.5 the lower side first) and, out to 3
/// lanes away, the first of 2 to 5 that `0x412500` permits. With none
/// permitted, a human's or traffic's car (`descriptor` 1 or 3) takes the
/// nearest lane at its node (`0x40F4A0`), or lane 2 with none; a racer
/// (2) keeps its request. The new lane, its offset and slope kept
/// (`0x4053B0`), or none for no change.
pub fn lane_shift(
    lane: i32,
    permit: &LanePermit,
    draw: &mut dyn FnMut() -> f64,
    descriptor: i32,
    nearest: &dyn Fn() -> Option<i32>,
) -> Option<i32> {
    if permit.carries(lane) && (permit.kind == 2 || permit.runs_on(lane)) {
        return None;
    }
    if !(2..=9).contains(&lane) {
        return None;
    }
    let lower_first = draw() < 0.5;
    for distance in 1..=3 {
        let pair = if lower_first {
            [lane - distance, lane + distance]
        } else {
            [lane + distance, lane - distance]
        };
        for candidate in pair {
            if (2..=5).contains(&candidate) && permit.permits(lane, candidate) {
                return Some(candidate);
            }
        }
    }
    matches!(descriptor, 1 | 3).then(|| nearest().unwrap_or(2))
}

/// The avoid search's offset trial (`0x428FD0`): offsets stepped out either
/// side of the original by a tenth of the road (at least 1 m), the gain
/// raised 0.05 a round to 0.151; the first the planner accepts. A
/// just-started avoid's half second passes as accepted.
#[allow(clippy::too_many_arguments)]
pub fn offset_search(
    lower: f64,
    upper: f64,
    original: f64,
    lower_first: bool,
    accept_at: Option<usize>,
    initial: bool,
    active: bool,
    age_seconds: f64,
) -> (bool, Vec<(bool, f32, f32)>) {
    if initial || (active && age_seconds < 0.5) {
        return (true, Vec::new());
    }
    let step = f(((upper - lower) * c(t::STILL)).max(1.0));
    let mut gain = c(t::DEFAULT_OFFSET);
    let mut trials = Vec::new();
    while gain <= c(t::AVOID_GAIN_MAX) {
        let mut distance = step;
        loop {
            let mut options = [
                (false, original - distance, original - distance > lower),
                (true, original + distance, original + distance < upper),
            ];
            if !lower_first {
                options.reverse();
            }
            if !options.iter().any(|o| o.2) {
                break;
            }
            for (upper_side, offset, enabled) in options {
                if !enabled {
                    continue;
                }
                trials.push((upper_side, f(offset) as f32, gain as f32));
                if Some(trials.len() - 1) == accept_at {
                    return (true, trials);
                }
            }
            distance = f(distance + step);
        }
        gain = f(gain + c(t::AVOID_GAIN_STEP));
    }
    (false, trials)
}

/// One side's request from the avoid fallback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SideRequest {
    pub side: usize,
    pub offset: f32,
    pub cost: f64,
}

/// The avoid fallback (`0x428E70`): both sides past the target by the
/// widths and 5 m, costed by the side the racer is on (by distance on
/// contact), a side off the road at 99999; the cheaper, the upper on a tie.
#[allow(clippy::too_many_arguments)]
pub fn avoid_fallback(
    self_lateral: f32,
    target_lateral: f32,
    original: f32,
    self_width: f32,
    target_width: f32,
    bounds: &[[f32; 2]],
    check_bounds: bool,
    contact: bool,
    initial_hit: bool,
    vetoed: bool,
) -> (Vec<SideRequest>, Option<SideRequest>) {
    if !initial_hit || vetoed {
        return (Vec::new(), None);
    }
    let (s, tl, o) = (c(self_lateral), c(target_lateral), c(original));
    let width = f(c(self_width) + c(target_width));
    let expanded = f(c(self_width) + c(target_width) + 5.0);
    let mut low = f(tl - expanded);
    let mut up = f(tl + expanded);
    if tl < o {
        up = f(up.max(o));
    } else {
        low = f(low.min(o));
    }
    let delta = f(s - o) - (tl - o);
    let mut cost = [0.0, 1.0];
    let lower_cheaper = if delta.abs() <= 2.0 {
        tl < o
    } else {
        delta > 0.0
    };
    if lower_cheaper {
        cost = [1.0, 0.0];
    }
    if contact {
        let dl = f((low - s).abs());
        let du = (up - s).abs();
        if (dl - du).abs() > 2.0 {
            cost = [dl, f(du)];
        }
    }
    if check_bounds {
        let clear = [f(tl - width), f(tl + width)];
        for &[lo, hi] in bounds {
            for side in 0..2 {
                let value = clear[side];
                if value != c(hi).min(c(lo).max(value)) {
                    cost[side] = 99999.0;
                }
            }
        }
    }
    let requests: Vec<SideRequest> = [low, up]
        .iter()
        .enumerate()
        .filter(|(i, _)| (cost[*i] - 99999.0).abs() > 0.001)
        .map(|(i, v)| SideRequest {
            side: i,
            offset: *v as f32,
            cost: cost[i],
        })
        .collect();
    let chosen = requests.iter().copied().min_by(|a, b| {
        a.cost
            .partial_cmp(&b.cost)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.side.cmp(&a.side))
    });
    (requests, chosen)
}

// ------------------------------------------------------------- Get Unstuck

/// A contact's class by where it touched (`0x402A40`): front (0 up, 1
/// down) inside the width, else back (2) or front corner (3).
pub fn contact_class(x: f64, y: f64, minimum_y: f64, maximum_y: f64) -> i32 {
    let scale = c(t::CONTACT_SCALE);
    if x < scale * maximum_y && x > scale * minimum_y {
        if y > 0.0 {
            0
        } else {
            1
        }
    } else if x <= 0.0 {
        2
    } else {
        3
    }
}

/// How far a lateral lies off the road's edges (`0x401C10`).
pub fn road_clearance(lateral: f64, a: f64, b: f64, reverse: bool) -> f64 {
    if reverse {
        if lateral < 0.0 {
            -(b + lateral)
        } else {
            lateral - a
        }
    } else if lateral > 0.0 {
        lateral - b
    } else {
        -(a + lateral)
    }
}

/// A contact as Get Unstuck reads it: its class and two ages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub class: i32,
    pub age8: f64,
    pub agec: f64,
}

/// Get Unstuck's score (`0x40E7C0`): 500 when the car is off its road
/// (20 m), slow and departing, or held against something.
#[allow(clippy::too_many_arguments)]
pub fn unstuck_score(
    speed: f32,
    kind: i32,
    node: bool,
    excursion: f64,
    departure: i32,
    special: bool,
    start_gate: bool,
    car_age: f64,
    row_eligible: bool,
    contacts: &[Touch],
) -> i32 {
    if start_gate || car_age <= c(t::UNSTUCK_CAR_AGE) || !row_eligible {
        return -1;
    }
    let speed = c(speed);
    let mut found = !special
        && ((node && excursion >= c(t::UNSTUCK_EXCURSION))
            || (((kind == 3 && speed <= c(t::UNSTUCK_KIND3_SPEED))
                || (kind == 4 && speed <= c(t::UNSTUCK_KIND4_SPEED)))
                && departure == 1));
    for touch in contacts {
        if found {
            break;
        }
        found = matches!(touch.class, 0 | 2 | 3)
            && touch.age8 >= c(t::UNSTUCK_CONTACT_AGE)
            && touch.agec < c(t::UNSTUCK_CONTACT_RECENT)
            && (speed < c(t::UNSTUCK_SPEED)
                || (speed - c(t::UNSTUCK_SPEED)).abs() <= c(t::EPSILON));
    }
    if found {
        500
    } else {
        -1
    }
}

/// Get Unstuck done (`0x420940`): the car old enough, its time served,
/// facing its road (0.9) and nothing holding its front.
pub fn unstuck_complete(
    speed: f32,
    car_age: f64,
    enabled: bool,
    elapsed: f64,
    duration: f64,
    dot: f64,
    contacts: &[Touch],
) -> bool {
    if car_age <= c(t::UNSTUCK_CAR_AGE) || (enabled && elapsed < duration) {
        return false;
    }
    dot >= c(t::UNSTUCK_HEADING)
        && !contacts.iter().any(|touch| {
            touch.class == 0
                && touch.age8 >= c(t::UNSTUCK_CONTACT_AGE)
                && c(speed) < c(t::UNSTUCK_SPEED)
        })
}

/// Get Unstuck given up (`0x414440`): no node or row; after its time, a
/// departure the other way or something holding its back.
#[allow(clippy::too_many_arguments)]
pub fn unstuck_abort(
    speed: f32,
    node: bool,
    row_eligible: bool,
    enabled: bool,
    elapsed: f64,
    duration: f64,
    departure: i32,
    contacts: &[Touch],
) -> bool {
    if !node || !row_eligible {
        return true;
    }
    if enabled && elapsed < duration {
        return false;
    }
    let speed = c(speed);
    departure == 2
        || contacts.iter().any(|touch| {
            touch.class == 1
                && touch.age8 >= c(t::UNSTUCK_CONTACT_AGE)
                && (speed.abs() < c(t::UNSTUCK_SPEED)
                    || (speed - c(t::UNSTUCK_SPEED)).abs() <= c(t::EPSILON))
        })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Departure {
    pub code: i32,
    pub clearances: [f64; 4],
    pub enters: bool,
}

/// Leaving the road at speed (`0x40DF50`'s fast branch): the edges' rate
/// over a step; 1 forward off it, 2 reversing off it facing away.
#[allow(clippy::too_many_arguments)]
pub fn departure_fast(
    current: f64,
    future: f64,
    a: f64,
    b: f64,
    reverse: bool,
    signed_speed: f64,
    dot: f64,
    flag: bool,
    first_dot: f64,
) -> Departure {
    let (a, b) = if reverse { (b, a) } else { (a, b) };
    let [l0, r0, l1, r1] = [f(a + current), f(b - current), f(a + future), f(b - future)];
    let rate = f((l1 - l0) / c(t::DEPARTURE_DT));
    let time = if rate > f(0.001) && r0 > 0.0 && l0 > 0.0 {
        r0 / rate
    } else {
        99999.0
    };
    let enters = time <= c(t::DEPARTURE_TIME) || (r0 < 0.0 && r1 < r0) || (l0 < 0.0 && l1 < l0);
    let mut code = 0;
    if enters {
        code = if signed_speed <= 0.0 {
            if dot <= c(t::DEPARTURE_DOT) {
                2
            } else {
                0
            }
        } else if flag && first_dot > c(t::DEPARTURE_FIRST_DOT) {
            0
        } else {
            1
        };
    }
    Departure {
        code,
        clearances: [l0, r0, l1, r1],
        enters,
    }
}

/// Leaving the road slowly (`0x40DF50`'s slow branch).
pub fn departure_slow(
    current: f64,
    future: f64,
    a: f64,
    b: f64,
    flag: bool,
    first_dot: f64,
) -> Departure {
    let (r1, l1) = (f(b - future), f(a + future));
    let (r0, l0) = (b - current, f(a + current));
    let enters = (r1 < 0.0 && r1 - r0 < 0.0) || (l1 < 0.0 && l1 - l0 < 0.0);
    Departure {
        code: if enters {
            if flag && first_dot > c(t::DEPARTURE_FIRST_DOT) {
                0
            } else {
                1
            }
        } else {
            0
        },
        enters,
        clearances: [l0, r0, l1, r1],
    }
}

/// Get Unstuck's reversing target speed (`0x40E9F0`).
pub fn unstuck_target(kind: i32) -> f32 {
    if kind == 3 {
        t::UNSTUCK_TARGET_KIND3
    } else {
        t::UNSTUCK_TARGET
    }
}

// --------------------------------------------------------------- recovery

/// A tick count for seconds, rounded (`0x5F1160`).
pub fn duration(seconds: f32) -> i64 {
    (c(seconds) * 4000.0 + 0.5) as i64
}

/// A countdown stepped by dt; whether it still runs.
pub fn decrement(timer: i64, dt: f32) -> (i64, bool) {
    if !timer_active(timer) {
        return (timer, false);
    }
    let result = signed(timer - (c(dt) * 4000.0) as i64).max(0);
    (result, timer_active(result))
}

/// The race is live: stage 4, or 3 with the flag set.
pub fn live(stage: i32, flag: f32) -> bool {
    stage == 4 || (flag > 0.0 && stage >= 3)
}

/// The start's gate (`0x5EEFF0`): the grid's cars 100 to 105 held their
/// first 12 s and a half second more each place back.
pub fn start_gate(car_id: i32, seconds: f64, drag: bool, track: i32) -> bool {
    !drag
        && track != 1099
        && (100..=105).contains(&car_id)
        && seconds <= 12.0 + f64::from(100 - car_id) * 0.5
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefix {
    pub early: bool,
    pub controls: Option<[f32; 4]>,
    pub clear: bool,
    pub timer: i64,
    pub mover_request: Option<i32>,
}

/// The racer update's prefix (`0x42C0C0`): a drag racer's start delay; the
/// pre-race hold; the full-physics timer and the mover it asks for.
#[allow(clippy::too_many_arguments)]
pub fn update_prefix(
    delay: f32,
    drag: bool,
    elapsed: f32,
    countdown: f32,
    stage: i32,
    live_flag: f32,
    timer: i64,
    dt: f32,
    physics: bool,
    mover: i32,
    participant: bool,
    participant_finished: bool,
    car_state: i32,
    default_mover: i32,
) -> Prefix {
    let mut timer = timer;
    if drag {
        if delay >= 0.0 && elapsed < delay {
            return Prefix {
                early: true,
                controls: Some([0.0, 0.0, 0.0, 0.0]),
                clear: true,
                timer,
                mover_request: None,
            };
        }
        if delay < 0.0 && countdown < -delay && stage != 4 {
            return Prefix {
                early: true,
                controls: Some([100.0, 0.0, 0.0, 1.0]),
                clear: true,
                timer,
                mover_request: None,
            };
        }
    }
    let active = live(stage, live_flag);
    let mut controls = None;
    let mut clear = false;
    if !active && !drag {
        controls = Some([0.0, 0.0, 0.0, 1.0]);
        clear = true;
        timer = 20000;
    }
    let mut request = None;
    if participant && participant_finished {
        if physics && mover != 1 {
            request = Some(1);
        }
    } else if timer_active(timer) {
        let (next, still) = decrement(timer, dt);
        timer = next;
        if still {
            if physics && mover != 1 {
                request = Some(1);
            }
        } else if car_state < 4 {
            timer = 4000;
        } else if physics {
            request = Some(default_mover);
        }
    }
    Prefix {
        early: false,
        controls,
        clear,
        timer,
        mover_request: request,
    }
}

/// A racer's rolling window (`0x576970`): the stored sum less the dropped
/// sample.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub slots: Vec<f64>,
    pub total: f64,
    pub count: usize,
    pub index: usize,
}

impl Window {
    pub fn new(capacity: usize) -> Window {
        Window {
            slots: vec![0.0; capacity],
            total: 0.0,
            count: 0,
            index: 0,
        }
    }

    pub fn push(&mut self, value: f32) -> f32 {
        let value = c(value);
        let capacity = self.slots.len();
        self.count = (self.count + 1).min(capacity);
        self.total = f(value + self.total - self.slots[self.index]);
        self.slots[self.index] = value;
        self.index = (self.index + 1) % capacity;
        f(self.total / self.count as f64) as f32
    }
}

/// The nearest of the managers' points (2, 4 or 6 by the cars), its sixth
/// distance unstored.
pub fn nearest_point(distances: &[f64; 6], multiple: bool, count: i32) -> f64 {
    let n = if !multiple || count <= 2 {
        2
    } else if count < 5 {
        4
    } else {
        6
    };
    distances[..n]
        .iter()
        .enumerate()
        .map(|(i, v)| if i < 5 { f(*v) } else { *v })
        .fold(f64::INFINITY, f64::min)
}

/// The slow-progress reset: the window full, its mean under 0.2 m/s and 50 m
/// from the nearest point.
pub fn reset_gate(flag: bool, full: bool, mean: f32, distance: f64) -> bool {
    !flag && full && mean < t::RECOVERY_MEAN && distance >= c(t::RECOVERY_DISTANCE)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RouteReset {
    Inside,
    NoLoadedRange,
    InvalidFirst,
    Reset {
        segment: i32,
        index: i32,
        forward: bool,
    },
}

/// The race routes' reset (`0x42C0C0`'s ranges `0x7E9580`): inside a loaded
/// range nothing; else to the first range's node by the car's place.
pub fn route_reset(
    records: &[[i32; 4]],
    loaded: &dyn Fn(i32) -> Option<i32>,
    segment: i32,
    index: i32,
    car_id: i32,
) -> RouteReset {
    let mut any = false;
    for &[route, low, high, _] in records {
        let Some(count) = loaded(route) else {
            continue;
        };
        any = true;
        if segment == route {
            let upper = (count - 1).min(high);
            if index == upper.min(low.max(0).max(index)) {
                return RouteReset::Inside;
            }
        }
    }
    if !any {
        return RouteReset::NoLoadedRange;
    }
    let [route, low, high, direction] = records[0];
    let Some(count) = loaded(route) else {
        return RouteReset::InvalidFirst;
    };
    let mut index = (count - 1).min((low - 200 + 2 * car_id).max(0));
    if direction == 0 {
        index = (count - 1).min((high + 2 * (100 - car_id)).max(0));
    }
    RouteReset::Reset {
        segment: route,
        index,
        forward: direction != 0,
    }
}

/// A drag racer's start delay (`0x42C0C0`): the skill row's range drawn.
pub fn drag_delay(seed: u32, low: f32, high: f32) -> (u32, f32) {
    let (state, draw) = random(seed, f(c(high) - c(low)) as f32);
    (state, f(draw + c(low) + f(0.001)) as f32)
}

/// A heading word for a direction, the arcsine's (`0x43E6D0`).
pub fn heading_of(direction: [f32; 2]) -> i64 {
    i64::from(heading16(direction[0], direction[1]))
}

/// Block given up: the target alongside or past (`0x423A10`'s abort).
pub fn block_abort(gap: f32, lengths: f32, row: bool) -> bool {
    row && c(gap) + c(lengths) > 0.0
}

#[cfg(test)]
mod lane_permit_tests {
    use super::*;

    fn permit(kind: i32, position: f64, direction: i32, track: i32) -> LanePermit<'static> {
        LanePermit {
            allowed: [true; 10],
            drag: true,
            ends: [99999.0; 10],
            end: 500.0,
            kind,
            rows: drag_rows(track),
            position,
            direction,
            ai: kind != 2,
        }
    }

    /// `0x40B110` on 4211's rows (847..874 forward): a racer's span starts
    /// 80 m sooner, ends included; the player's has no lead; each row its
    /// own pair and direction; 4709 has none.
    #[test]
    fn a_drags_rows_refuse_inside_their_spans() {
        for at in [860.0, 874.0, 767.0] {
            assert!(!permit(3, at, 0, 4211).permits(2, 3), "{at}");
        }
        for at in [766.9, 874.1] {
            assert!(permit(3, at, 0, 4211).permits(2, 3), "{at}");
        }
        assert!(permit(2, 800.0, 0, 4211).permits(2, 3));
        assert!(!permit(2, 847.0, 0, 4211).permits(2, 3));
        assert!(permit(2, 847.0, 0, 4211).excluded(2, 3));
        assert!(!permit(3, 860.0, 0, 4211).permits(4, 5));
        assert!(permit(3, 860.0, 0, 4211).permits(3, 2));
        assert!(permit(3, 860.0, 1, 4211).permits(2, 3));
        assert!(drag_rows(4709).is_empty());
        assert!(permit(3, 860.0, 0, 4709).permits(2, 3));
        // Two steps: each single step is asked (2 to 4 crosses 2 to 3).
        assert!(!permit(3, 860.0, 0, 4211).permits(2, 4));
    }

    /// `0x40AF30`: a step into a lane ending sooner than the one left by
    /// more than 0.1 m is refused, for both kinds; a racer's destination
    /// ending before the collection's end passes only running 25 m past the
    /// source's (`0x40AA90`, `0x40AF30(.., 25)`).
    #[test]
    fn a_drags_lane_ends_refuse_a_lane_that_stops() {
        for kind in [2, 3] {
            let mut p = permit(kind, 0.0, 0, 4709);
            p.ends[2] = 30.0;
            assert!(!p.permits(3, 2), "kind {kind}");
            assert!(p.permits(2, 3), "kind {kind}");
        }
        let mut p = permit(3, 0.0, 0, 4709);
        p.ends[2] = 100.0;
        p.ends[3] = 124.0;
        assert!(!p.permits(2, 3), "24 m past is short");
        p.ends[3] = 125.0;
        assert!(p.permits(2, 3), "25 m past passes");
        let mut player = permit(2, 0.0, 0, 4709);
        player.ends[2] = 100.0;
        player.ends[3] = 110.0;
        assert!(player.permits(2, 3), "the player skips the 25 m");
    }

    /// `0x428A8D`..`0x428C45`: no shift for a carried lane that runs on
    /// (or any carried lane for kind 2), with no draw; a racer's lane ending
    /// in the collection shifts; an uncarried lane by the draw's side; past
    /// a refused side to distance 2; lanes off 2 to 9 never, with no draw;
    /// none permitted, a human or traffic takes the nearest or 2, a racer
    /// keeps its request.
    #[test]
    fn the_lane_shift_follows_the_route_context() {
        let shift_permit = |kind: i32| {
            let mut p = permit(kind, 0.0, 0, 4709);
            p.drag = false;
            p
        };
        fn never() -> f64 {
            panic!("no draw")
        }
        for kind in [2, 3] {
            assert_eq!(
                lane_shift(3, &shift_permit(kind), &mut never, 2, &|| None),
                None
            );
        }
        let mut ending = shift_permit(3);
        ending.ends[3] = 300.0;
        let mut low = || 0.4;
        assert_eq!(lane_shift(3, &ending, &mut low, 2, &|| None), Some(2));
        let mut ending2 = shift_permit(2);
        ending2.ends[3] = 300.0;
        assert_eq!(lane_shift(3, &ending2, &mut never, 1, &|| None), None);
        let mut gone = shift_permit(3);
        gone.allowed[3] = false;
        assert_eq!(lane_shift(3, &gone, &mut low, 2, &|| None), Some(2));
        let mut high = || 0.6;
        assert_eq!(lane_shift(3, &gone, &mut high, 2, &|| None), Some(4));
        gone.allowed[2] = false;
        assert_eq!(lane_shift(3, &gone, &mut low, 2, &|| None), Some(4));
        gone.allowed[4] = false;
        assert_eq!(lane_shift(3, &gone, &mut low, 2, &|| None), Some(5));
        for lane in [0, 1, -1, 10] {
            let mut p = shift_permit(3);
            if (0..10).contains(&lane) {
                p.allowed[lane as usize] = false;
            }
            assert_eq!(
                lane_shift(lane, &p, &mut never, 1, &|| Some(4)),
                None,
                "{lane}"
            );
        }
        let mut none = shift_permit(3);
        none.allowed = [false; 10];
        assert_eq!(lane_shift(3, &none, &mut low, 1, &|| Some(4)), Some(4));
        assert_eq!(lane_shift(3, &none, &mut low, 3, &|| None), Some(2));
        assert_eq!(lane_shift(3, &none, &mut low, 2, &|| Some(4)), None);
    }
}
