//! A racer's actions (item 180, research notes N57b B01 and N57a in
//! `tools/research-next/NEXT.md`): the racer controller's action stack
//! (`0x42ABD0`'s full planning, R4 in `tools/research-races/RACES.md`)
//! joined over the scalar pieces `ai_actions` holds, for one car among the
//! others about it.
//!
//! - **The context rows** (`0x6148E0`): each car within the racer's radius
//!   (its horizon of 3 s times its speed, at least 125 m) or closing on it,
//!   projected onto its collection; at most 15 others and its own row,
//!   sorted by the signed squared gap, farthest ahead first.
//! - **The obstruction** (`0x428CE0`, `0x428DF0`, `0x4275E0`): a planned
//!   path's first predicted collision with any eligible row's car, both cars
//!   stepped along their paths (`ai_actions::predict`).
//! - **The stack** (`0x403120`, `0x401990`, `0x402360`): each full planning
//!   the current action's completion, abort and timeout (the later true
//!   wins); a finished one is replaced by the road goal's choice, a running
//!   one only by a candidate of strictly higher priority.
//! - **The road goal's candidates** (`0x42D0F0`), in order: Get Unstuck (9),
//!   I just got hit! (`0xB`), Avoid Avoidable (1), the rollover (`0xD`),
//!   Block (4) and Pass (0); else the default, JustDrive (6).
//! - **Each action's execution** (`virtual8`): JustDrive's ordinary request
//!   (`0x42B570`, `0x42B340`), Pass's planned offset past its target
//!   (`0x42B940`, `0x429890`), Block's lateral on its target (`0x423A10`),
//!   Avoid's offset search and its slow or accelerate controls (`0x42F330`,
//!   `0x428FD0`), Get Unstuck's reverse to a point three elements on
//!   (`0x420940`), the rollover's five seconds then a reset (`0x424210`) and
//!   I just got hit!'s step aside or hold (`0x423E20`).
//! - **The binding** (`0x420810`): the action's path to the driver, then
//!   the road goal's controls (`0x41C5E0`) from the action's fields.
//!
//! - **A drag's goal** (goal 2, `0x42D470`), in order: Get Unstuck (9),
//!   the wall (`0xF`, 300), the hit (`0xC`, 400, `0x402AE0`'s pick at
//!   8.3333), Avoid Avoidable (1, no `K.virtual9C` permit); else the
//!   default (7, `0x4242D0`). Avoid in a drag searches lanes (`0x42BF00`)
//!   and ends with no obstruction ahead (`0x42BA80`'s drag branch); every
//!   lane change passes the track's lanes, their ends and its exclusion
//!   rows (`0x412500`, `0x40B110`, `ai_actions::LanePermit`).
//!
//! Dead in retail, so not built: action `0x12`, Pick route to avoid
//! animation (its gate, the controller's `+0x780`..`+0x78C`, has only the
//! constructors' zeros as writers, `0x4205A4`/`0x4205AA`,
//! `0x4261BF`/`0x4261C5`, and its own exit `0x40EE90` clearing it; `Q+0x3E8`
//! is set only at `0x418BFF` for a type-9 connection, and none of the 60,414
//! connections in the 226 route files is type 9); goal 4 / action `0x15`,
//! the rolling start (its speed `0x89E7B8` comes only from `0x864FE0`,
//! written only as 0 at `0x53FF67` in the debug branch, `0x8650B0`).
//!
//! Ours: the cars' ids (the player 0, the racers by their index from 1,
//! traffic from 100) stand for the object list's (`0x8A2CA4`); the
//! player's own planned path (its controller, kind 1, `0x4266D0`) is
//! `player_tracker`'s, a drag's its lanes' (`player_tracker::player_row`);
//! with no tracker made the caller hands the player's row no path, and a
//! racer predicts no collision with the player's car (it is still a row:
//! passed, blocked and avoided as the rows decide).

use crate::ai_actions::{self as act, Touch};
use crate::ai_collection::{Collection, Network};
use crate::ai_planner::{
    bounds as bounds_of, closing, extent, heading16, other_acceleration, projection_tangent,
    rotate, Bounds,
};
use crate::ai_planner_tables as t;
use crate::ai_racer::{RaceView, Racer, RacerCar, RacerWorld};
use crate::ai_route::{self, own_row, OwnRow, Path, PlanCar, RaceModes, Request};
use crate::ai_steering::f32w;

fn c(value: f32) -> f64 {
    f64::from(value)
}

fn f(value: f64) -> f64 {
    f32w(value)
}

/// Pass (`0x7856D8`).
pub const PASS: i32 = 0;
/// Avoid Avoidable (`0x785858`).
pub const AVOID: i32 = 1;
/// Block (`0x785728`).
pub const BLOCK: i32 = 4;
/// JustDrive, the road goal's default (`0x785684`).
pub const DRIVE: i32 = 6;
/// A drag's default (`0x4242D0`).
pub const DRAG_DRIVE: i32 = 7;
/// Get Unstuck (`0x785784`).
pub const UNSTUCK: i32 = 9;
/// I just got hit! (`0x7857D8`).
pub const HIT: i32 = 0xB;
/// The rollover (`0x7857E8`).
pub const ROLLOVER: i32 = 0xD;
/// Drive at offset (`0x785A18`'s name), goal 9's default.
pub const DRIVE_OFFSET: i32 = 0x13;
/// Stop driving (`0x427060`, vtable `0x78591C`), the Park goal's one action.
pub const STOP: i32 = 0x10;
/// Stop driving's priority (`0x427060`).
const STOP_PRIORITY: i32 = 600;

/// A scripted goal over the road goal (`K+0x6FC`; S13,
/// `tools/research-opponents/S13_GOALS.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// Goal 9 (`0x428630(target, param, offset, time)`, vtable `0x784BF8`):
    /// the pace beside `target`, `param` metres along (10) and `offset`
    /// across; its candidates Get Unstuck, I just got hit!, Avoid Avoidable
    /// and the rollover (`0x42DA70`), then Drive at offset (`0x426F20`); the
    /// through road only (`0x41BDA0`); the cap `0x40DC00`.
    Pace {
        target: i32,
        param: f32,
        offset: f32,
    },
    /// Goal 6 (`0x428510(target)`, vtable `0x784BA8`): an outrun's leader,
    /// `target` the race's second car, its chaser: the road goal's
    /// candidates and default (`0x42EFE0`, `0x428250`), its cap and controls;
    /// at a junction `0x413F50` (`ai_route::lead_takes`).
    Lead { target: i32 },
    /// Goal 5 (`0x4285A0(target)`, vtable `0x784B58`): an outrun's chaser of
    /// `target`, the leader: the road goal's candidates, JustDrive by
    /// default (`0x42D6F0`, `0x4269E0`); the through road only (`0x41BDA0`).
    /// Its hook `0x41E540` pins the leader's way through the junctions
    /// (`ai_chase`, called in `chase_hook`).
    Chase { target: i32 },
    /// Goal 11 (`0x40CB80`, vtable `0x784968`): past the finish. Its
    /// `+0x38` (`0x402780`) only calls `+0x3C` (`0x427060`), Stop driving,
    /// so no Get Unstuck, Pass, Block or Avoid runs once a racer is parked
    /// (`tools/research-ai-behaviour/REPORT.md` fix 2; run 0265's parked
    /// racers took Get Unstuck every 6 s).
    Park,
}

/// Whether a racer whose route context failed asks a reset (`0x42AF5B`):
/// its goal's `virtual1C` (`0x40CA10`) is its kind (`virtual0C`) equal to
/// 3, the road goal's, Lead's and Chase's (`0x40CA50`); Park's and Pace's
/// is 4 (`0x40CBB0`); and never in an outrun (`0x89E7B0` 7).
pub fn lost_route_resets(goal: Option<Goal>, race_type: i32) -> bool {
    race_type != 7 && !matches!(goal, Some(Goal::Park | Goal::Pace { .. }))
}

/// Drive at offset's band (`0x42BC50`): close within 30 m of its place
/// (`0x7835B4`), lost past 50 (`0x7835B8`); the request's slope there
/// (`0x783760`); the plan kept within 1.5 m of the racer's lateral
/// (`0x7E8D94`), trimmed to the speed by 0.75 (`0x783764`) up to 30 m
/// (`0x783768`); the speed matched within 2 m (`0x78376C`) by 2 m/s
/// (`0x783770`); a racer never under 60 mph (`0x7835C4`).
const OFFSET_CLOSE: f64 = 30.0;
const OFFSET_LOST: f64 = 50.0;
const OFFSET_SLOPE: f32 = 0.150_000_005_960_464_48;
const OFFSET_KEEP: f64 = 1.5;
const OFFSET_TRIM: f64 = 0.75;
const OFFSET_TRIM_MOST: f64 = 30.0;
const OFFSET_MATCH: f64 = 2.0;
const OFFSET_STEP: f64 = 2.0;
const PACE_RACER_LEAST: f32 = 26.821_636;

/// `0x40DC00`'s floors and its curve (`0x81E378`, five points at
/// `0x7E9BC8` in `SPEED2.EXE`'s `.data`, `0x77A640`).
const PACE_FLOOR: f32 = 30.0;
const PACE_RACER_NEAR: f32 = 100.0;
const PACE_RACER_FAR_FLOOR: f32 = 17.881_09;
const PACE_CURVE: [[f32; 2]; 5] = [
    [0.0, 1.1],
    [20.0, 1.0],
    [50.0, 0.8],
    [100.0, 0.5],
    [150.0, 0.1],
];

/// Drive at offset's close flag (`0x42BC50`): from clear, set within 30 m
/// of its place (`d`, the gap along the road plus the parameter, negated);
/// from set, cleared past 50.
pub fn offset_close(close: bool, d: f64) -> bool {
    if close {
        d.abs() <= OFFSET_LOST
    } else {
        d.abs() < OFFSET_CLOSE
    }
}

/// Drive at offset's speed close to its place: the target's within 2 m,
/// 2 m/s less while it is ahead of its place and more while behind, never
/// under 0, a racer never under 60 mph.
pub fn offset_speed(d: f64, target_speed: f32, racer: bool) -> f32 {
    let t = f64::from(target_speed);
    let mut speed = if d.abs() < OFFSET_MATCH {
        t
    } else if d >= 0.0 {
        t - OFFSET_STEP
    } else {
        t + OFFSET_STEP
    } as f32;
    speed = speed.max(0.0);
    if racer && speed <= PACE_RACER_LEAST {
        speed = PACE_RACER_LEAST;
    }
    speed
}

/// `0x40DC00` off a race route (`0x88F2BE` clear): the player's speed times
/// the curve on the two cars' distance across the ground, at least 30 m/s;
/// for a racer at least 26.82 within 100 m, else 17.88.
pub fn pace_cap(racer: bool, distance: f32, target_speed: f32) -> f32 {
    let floor = if racer {
        if distance <= PACE_RACER_NEAR {
            PACE_RACER_LEAST
        } else {
            PACE_RACER_FAR_FLOOR
        }
    } else {
        PACE_FLOOR
    };
    let scale = crate::ai_pace::xy(&PACE_CURVE, f64::from(distance));
    let cap = (scale * f64::from(target_speed)) as f32;
    if cap > floor {
        cap
    } else {
        floor
    }
}
/// No action (`0x426230`'s type, `0x4275E0`'s absent action).
pub const ABSENT: i32 = 0x16;

/// The candidates' and the planner's horizon (`0x783670`).
const HORIZON: f32 = 3.0;
/// The controller's speed cap (`K.virtual7C`, `0x5A9F50`: `0x784550`).
pub const SPEED_CAP: f32 = 1000.0;
/// Get Unstuck's cooldown (`K.virtual94`, `0x4083A0`: `0x783B50`).
const UNSTUCK_COOLDOWN: f64 = 6.0;
/// Get Unstuck's own durations (`K.virtual98`, `0x4083E0`).
const UNSTUCK_SHORT: f32 = 1.299_999_952_316_284_2;
const UNSTUCK_LONG: f32 = 1.600_000_023_841_858;
/// The slow window's mean that lengthens it (`0x7E9574`).
const UNSTUCK_SLOW_MEAN: f32 = 0.200_000_002_980_232_24;
/// The base duration Get Unstuck and Pass are built with (`0x783628`).
const ACTION_SECONDS: f32 = 5.0;
/// How long a refused target stays refused (`0x408280`'s `0x783B44`).
const REFUSAL_SECONDS: f64 = 1.0;
/// The rollover's wait before its reset (`0x783720`).
const ROLLOVER_WAIT: f64 = 5.0;
/// Upright: the body's up z past this (`0x403380`, `0x78371C`).
const UPRIGHT: f64 = 0.707_000_017_166_137_7;
/// Block's speed gate (`0x7836AC`) and the floor its lane speed takes
/// (`0x784358`).
const BLOCK_RATIO: f64 = 0.800_000_011_920_929;
/// Avoid's second flag: the car under this signed speed (`0x783734`).
const AVOID_SLOW_SPEED: f32 = 11.175_682;
/// The rows' and the passing gap's eligibility margin for a human
/// (`0x783790`).
const HUMAN_MARGIN: f64 = -0.5;
/// Pass: the race's first seconds (`0x42B5B0`).
const PASS_START: f64 = 5.0;
/// Pass's lifetime gates (`0x42B7F0`, `0x40E4A0`): 3 s in, 10 m past.
const PASS_AGE: f64 = 3.0;
const PASS_CLEAR: f64 = 10.0;
/// I just got hit!'s score (`0x403320`) and its execution's numbers
/// (`0x423E20`): the room kept to the hitter's side, the step's slope, the
/// hold's slope behind it, the overlap of the two cars' lengths, the speed
/// floor and the seconds from the go before it, and the off-road brake's
/// seconds.
const HIT_SCORE: i32 = 400;
const HIT_ROOM: f64 = 5.0;
const HIT_SLOPE: f32 = 0.25;
const HIT_HOLD_SLOPE: f32 = 0.050_000_000_745_058_06;
const HIT_OVERLAP: f64 = 2.799_999_952_316_284;
const HIT_FLOOR: f32 = 20.0;
const HIT_FLOOR_AFTER: f64 = 10.0;
const HIT_BRAKE_SECONDS: f32 = 0.200_000_002_980_232_24;
/// `0x402940`: the follow's speed less this (`0x783708`), its time's still
/// relative speed (`0x78425C`), the time then (`0x47C34F80`) and its least
/// (`0x784358`).
const FOLLOW_LESS: f64 = 0.0;
const FOLLOW_STILL: f64 = 0.009_999_999_776_482_582;
const FOLLOW_NEVER: f32 = 100_000.0;
const FOLLOW_LEAST: f32 = 0.100_000_001_490_116_12;
/// `0x7FBEF0`: gravity, which `0x40DEE0`'s brake reads.
const GRAVITY: f64 = 9.800_000_190_734_863;

/// Block's default scalar (`0x7E9BF4`).
const BLOCK_SCALAR: f32 = 0.150_000_005_960_464_48;
/// Get Unstuck's path's slope (`0x420940`) and its tolerance.
const UNSTUCK_SLOPE: f32 = 0.150_000_005_960_464_48;
/// The reset request's half second of offset grace (`0x428FD0`).
const OFFSET_GRACE: f64 = 0.5;

// ------------------------------------------------------------------ inputs

/// A car about the racer, as the controller reads it: an object of the
/// world's list (`0x8A2CA4`) with its car.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Other {
    /// `object+0x08` (ours: see the module's header).
    pub id: i32,
    /// The descriptor's type (`+0x14`, `+4`): 1 a human's, 2 a racer's, 3
    /// traffic's.
    pub descriptor: i32,
    /// The car's controller kind (`+0x24`): 1 a human's, 3 a racer's, 4
    /// traffic's.
    pub controller: i32,
    /// A race participant (`car+0x1C`, `0x60BEA0`).
    pub participant: bool,
    /// `+0x60`, `+0x70`, the heading's unit vector `+0x90` and the
    /// acceleration `+0x80`.
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub heading: [f32; 3],
    pub accel: [f32; 3],
    /// `+0x42C`, `+0x430`.
    pub signed_speed: f32,
    pub speed: f32,
    /// `+0x8FC`: its race coordinate, 0 with none.
    pub route: f32,
    /// Its local bounds (`0x5EC250`, `0x614840`).
    pub bounds: Option<Bounds>,
    /// Its driver's planned path (`D+0x10`, `0x60BE10`), shared rather
    /// than copied into each racer's list (ours, item 62).
    pub path: std::sync::Arc<[[f32; 3]]>,
    /// Its controller's node (`[car+0x2C]+0xC`, `0x5EC0B0`), which goal 5's
    /// chase aims at (`0x41E540`); none with none.
    pub node: Option<(i32, i32)>,
    /// Its controller's action type (`+0x204`).
    pub action: Option<i32>,
    /// Its reset ghost runs (`0x5EBFA0`).
    pub ghost: bool,
    /// Its race is over (`+0x998`, `0x5EC060`): an AI car out of a Lap KO
    /// or done in an outrun.
    pub race_over: bool,
}

impl Other {
    fn heading_word(&self) -> u16 {
        heading16(self.heading[0], self.heading[1])
    }

    fn human(&self) -> bool {
        self.descriptor == 1
    }
}

/// One of the car's contacts (`0x5A0820` over the collision pairs): its
/// record's first and last ticks (`+0x08`, `+0x0C`), its point (`+0x30`)
/// and whether it is against another car (`0x592C60`, with that car's id
/// and speed) or the world's wall (`0x5A0160`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touching {
    pub start: u32,
    pub last: u32,
    pub point: [f32; 3],
    pub car: Option<(i32, f32)>,
    /// The record's severity (`+0x60`), which a drag's hit reads
    /// (`0x403410`).
    pub severity: f32,
    /// The record's pair is the world's and `0x5A0160` holds for it: an
    /// upright face (the wall readers' test, `0x403450`, `0x4034A0`,
    /// `0x421895`); Get Unstuck reads every record.
    pub wall: bool,
}

/// A drag's hit (`0x424560(400, -1, target)`, vtable `0x78588C`, its
/// execution `0x4246B0`, `drag_lanes::Lanes::contact`'s rule).
pub const HIT_DRAG: i32 = 0xC;
/// A drag's wall (`0x4234A0(0xF, 300, -1)`, vtable `0x7858D4`, its
/// execution `0x4249C0`: back to the nearest lane).
pub const WALL_DRAG: i32 = 0xF;
pub const HIT_DRAG_SCORE: i32 = 400;
pub const WALL_DRAG_SCORE: i32 = 300;
/// `0x403410`'s threshold (`0x78373C`), 8.3333, at or past which a car's
/// contact starts the hit.
pub const HIT_DRAG_SEVERITY: f32 = f32::from_bits(0x4105_5532);

/// `0x42D470`, goal 2's choice against the current action's type and
/// priority, in its order: Get Unstuck (`unstuck`, run only when the
/// current is not 9 and its priority at most 500); the wall (`0x403450`,
/// 300, no gate); the hit on `hit` (`0x403410`, 400, no gate); Avoid
/// Avoidable on `avoid`'s target and time (`0x42BA20`, 300, run only when
/// the current is not 1 and its priority at most 300; no `K.virtual9C`
/// permit); else the default (`0x426EC0`, 7). Action `0x12` (600) sits
/// between Get Unstuck and the wall in the original and is dead in retail.
#[allow(clippy::too_many_arguments)]
pub fn drag_pick(
    current: i32,
    priority: i32,
    unstuck: impl FnOnce() -> Option<Action>,
    wall: bool,
    hit: Option<i32>,
    avoid: impl FnOnce() -> Option<(i32, f32)>,
    now: i64,
) -> Action {
    if current != UNSTUCK && priority <= 500 {
        if let Some(action) = unstuck() {
            return action;
        }
    }
    if wall {
        return Action::new(WALL_DRAG, WALL_DRAG_SCORE, -1.0, now);
    }
    if let Some(target) = hit {
        let mut action = Action::new(HIT_DRAG, HIT_DRAG_SCORE, -1.0, now);
        action.target = Some(target);
        return action;
    }
    if current != AVOID && priority <= 300 {
        if let Some((target, time)) = avoid() {
            return Action::avoid(300, target, time, now);
        }
    }
    Action::new(DRAG_DRIVE, 0, -1.0, now)
}

/// `0x40DEE0`'s terms from the car's record as the race built it (`C+0x20`,
/// the block at `+0x110`): the front's and the rear's grip (`+0x1EC`,
/// `+0x20C`), the two aero terms (`+0x374`, `+0x378`) and the mass
/// (`+0x220`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BrakeTerms {
    pub grip: [f32; 2],
    pub aero: [f32; 2],
    pub mass: f32,
}

impl BrakeTerms {
    pub fn from_record(record: &[u8]) -> Option<BrakeTerms> {
        let at = |o: usize| -> Option<f32> {
            Some(f32::from_le_bytes(record.get(o..o + 4)?.try_into().ok()?))
        };
        Some(BrakeTerms {
            grip: [at(0x1EC)?, at(0x20C)?],
            aero: [at(0x374)?, at(0x378)?],
            mass: at(0x220)?,
        })
    }

    /// `0x40DEE0`: the speed after `seconds` of the car's hardest braking
    /// from `speed`, its grip's mean on its weight and the aero by speed.
    pub fn brake_speed(&self, speed: f32, seconds: f32) -> f32 {
        let aero = (c(self.aero[1]) + c(self.aero[0])) * c(speed).abs() * 0.5;
        let weight = GRAVITY * c(self.mass);
        let grip = (c(self.grip[1]) + c(self.grip[0])) * 0.5;
        f(-((grip * (weight + aero)) / c(self.mass)) * c(seconds) + c(speed)) as f32
    }
}

/// `0x402AE0(Q, -1, 1)`: of the car's contacts with cars of the race
/// (`others`' participants) that have a row, a human's before any other's;
/// between two of a kind, the later when the earlier is behind and it
/// ahead, or when its gap is the smaller. The controller's `virtual84` (a
/// scripted goal's car, `K+0x6FC`) excludes none in a race.
pub fn hit_pick(context: &Context, contacts: &[Touching], others: &[Other]) -> Option<i32> {
    let object = |id: i32| others.iter().find(|o| o.id == id);
    let human = |row: &Row| object(row.id).is_some_and(Other::human);
    let mut best: Option<Row> = None;
    for touch in contacts {
        let Some((id, _)) = touch.car else {
            continue;
        };
        let Some(row) = context.row_of(id).copied() else {
            continue;
        };
        if !object(id).is_some_and(|o| o.participant) {
            continue;
        }
        let take = match best.as_ref() {
            None => true,
            Some(held) if human(&row) && !human(held) => true,
            Some(held) if human(&row) != human(held) => false,
            Some(held) => {
                let (was, gap) = (context.gap(held), context.gap(&row));
                (was < 0.0 && gap > 0.0) || gap < was
            }
        };
        if take {
            best = Some(row);
        }
    }
    best.map(|row| row.id)
}

/// I just got hit!'s request (`0x423E20`'s first half).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitStep {
    pub offset: f32,
    pub slope: f32,
    /// The hitter ahead past the two half lengths less 2.8, or behind.
    pub ahead: bool,
    pub behind: bool,
}

/// `0x423E20`'s request with the hitter's `row`: to the side away from it,
/// its lateral 5 m past the two half widths (`current` kept if already
/// further) at slope 0.25, or `current` held at 0.05 with it behind; with
/// none, 0 at 0.25.
pub fn hit_step(context: &Context, row: Option<&Row>, lane: i32, current: f32) -> HitStep {
    let mut step = HitStep {
        offset: 0.0,
        slope: HIT_SLOPE,
        ahead: false,
        behind: false,
    };
    let (Some(row), Some(own)) = (row, context.own()) else {
        return step;
    };
    let lateral = c(row.lateral(lane));
    // `0x60C010`: the hitter's side.
    let clear = if context.side(row, lane) < 0.0 {
        let room = f(HIT_ROOM + c(own.half_width) + c(row.half_width) + lateral);
        if c(current) > room {
            current
        } else {
            room as f32
        }
    } else {
        let room = f(lateral - c(row.half_width) - c(own.half_width) - HIT_ROOM);
        if c(current) < room {
            current
        } else {
            room as f32
        }
    };
    let gap = context.gap(row);
    let lengths = c(row.half_length) + c(own.half_length);
    step.ahead = lengths - HIT_OVERLAP < gap;
    step.behind = HIT_OVERLAP - lengths > gap;
    if step.behind {
        step.offset = current;
        step.slope = HIT_HOLD_SLOPE;
    } else {
        step.offset = clear;
    }
    step
}

/// What a racer's frame reads of the race beyond its own car.
#[derive(Clone, Copy, Debug)]
pub struct Surroundings<'a> {
    /// Every car (the racer's own among them), in the world list's order.
    pub others: &'a [Other],
    /// The racer's own id, and its car's place (`+0x60`).
    pub me: i32,
    pub position: [f32; 3],
    /// The car's acceleration (`+0x80`) and the body's up axis (`+0xB0`).
    pub accel: [f32; 3],
    pub up: [f32; 3],
    /// Its wheels down (`+0x424`).
    pub wheels: i32,
    /// Its contacts.
    pub contacts: &'a [Touching],
    /// Its race coordinate (`+0x8FC`) and the race route's length on a loop
    /// (`0x5D5CD0`'s wrap).
    pub route: f32,
    pub looped: Option<f32>,
    /// The race's type (`0x89E7B0`): 0 free roam, 7 an outrun.
    pub race_type: i32,
    /// Seconds since the race's start (`raceManager+4`), none before.
    pub started: Option<f64>,
    /// `0x5EEFF0`: the start's gate holds the grid's cars.
    pub start_gate: bool,
    /// The raced track's `+0xF6` (`*0x883DAC`): 1 for Bayview's ordinary
    /// races, where I just got hit! needs no start passed (`0x403320`).
    pub track_group: u8,
    /// Its car's braking terms (`0x40DEE0`).
    pub brake: Option<BrakeTerms>,
    /// The human cars' places (`0x5F1160`'s points, `0x609D31`).
    pub humans: &'a [[f32; 3]],
    /// Its progress along the race's route, metres a second
    /// (`|participant+0x18| x 0x88F2B0`); none off a race route.
    pub progress_speed: Option<f32>,
    /// The DriverInfo's behaviour (`+0x902`, written only by its
    /// constructor `0x6373E0`), Block's priority selector (`0x4143D1`):
    /// 1 for every racer, 0 for the humans and traffic.
    pub behavior: usize,
    /// Its reset ghost runs (`0x5EBFA0`).
    pub ghost: bool,
    /// The racer has its result (`0x5EE250`: its participant's `+0x10`).
    pub finished: bool,
    /// What the race's speed request reads (`0x4172D0`, `0x4084A0`).
    pub catchup: CatchUp,
    /// The career's stage in an outrun's road speed (`0x41C7E4`: 0
    /// outside the career, `0x500B60`), none outside the career.
    pub career_stage: Option<i32>,
    /// The raced track (`*0x883DAC + 0x8A`) and its direction
    /// (`0x89E7A4`): a drag's exclusion rows (`0x40B110`).
    pub track: i32,
    pub backward: bool,
}

/// The race as the catch-up reads it (`0x4172D0`, `0x4084A0`, N57b B02).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CatchUp {
    /// `0x89E7F8`: the race's catch-up option.
    pub enabled: bool,
    /// The race's laps (`0x89E7BC`), a sprint (`0x89E7B4`), its traffic
    /// setting (`0x89E7A8`) and its route's length (`0x88F2B0`).
    pub laps: i32,
    pub sprint: bool,
    pub traffic: i32,
    pub length: f32,
    /// The racer's participant: its progress (`+0x14`, laps) and place
    /// (`+0x0A`, from 1).
    pub progress: f32,
    pub place: i32,
    /// The reference human (one human's, `0x8900B4`).
    pub human: Option<HumanReference>,
}

/// The reference human's participant and controller as the catch-up reads
/// them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HumanReference {
    /// `+0x14`, `+0x0A`, and its car's speed (`+0x430`).
    pub progress: f32,
    pub place: i32,
    pub speed: f32,
    /// `0x89E7FC[controller+0x10]`: its scale on the gap's pace.
    pub scale: f32,
    /// `0x5EB200`: its controller's `+0xA0`'s `+0x0C`.
    pub value: f32,
}

impl Default for Surroundings<'_> {
    fn default() -> Self {
        Surroundings {
            others: &[],
            me: 1,
            position: [0.0; 3],
            accel: [0.0; 3],
            up: [0.0, 0.0, 1.0],
            wheels: 4,
            contacts: &[],
            route: 0.0,
            looped: None,
            race_type: 0,
            started: None,
            start_gate: false,
            track_group: 0,
            brake: None,
            humans: &[],
            progress_speed: None,
            behavior: 0,
            ghost: false,
            finished: false,
            catchup: CatchUp::default(),
            career_stage: None,
            track: 0,
            backward: false,
        }
    }
}

/// The free-roam racer's speed request (`0x4172D0`, race kind 0).
const FREE_ROAM_PACE: f32 = 0.75;

/// The ticks a recovery window's countdown restarts from (`0x7E9578`,
/// `0x7834A4`: 1.5 s).
const WINDOW_TICKS: i64 = 6000;
/// The human points' unused value (`0x609E87`'s `0x4B18967F`).
const NO_HUMAN: f64 = 9_999_999.0;

/// The recovery's state: the reset asked (`C+0x96C`, `0x5EBF60`), consumed
/// by the car's update (`0x6012B0`); the controller's countdown and its
/// ten-sample window of the progress's speed (`K+0x738`, `K+0x73C`,
/// `0x420617`), and the racer's own of five (`K+0x7A0`, `K+0x7A4`,
/// `0x4260C0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Recovery {
    pub request: bool,
    /// Which of the original's writers asked it (ours, for the runlog: the
    /// original keeps only the word).
    pub cause: Option<ResetCause>,
    pub timer: i64,
    pub window: act::Window,
    pub racer_timer: i64,
    pub racer: act::Window,
}

impl Default for Recovery {
    fn default() -> Self {
        Recovery {
            request: false,
            cause: None,
            timer: WINDOW_TICKS,
            window: act::Window::new(10),
            racer_timer: WINDOW_TICKS,
            racer: act::Window::new(5),
        }
    }
}

impl Recovery {
    /// `0x5EBF60`: the reset asked; the first cause of the frame is kept.
    pub fn ask(&mut self, cause: ResetCause) {
        if !self.request {
            self.cause = Some(cause);
        }
        self.request = true;
    }

    /// The car's update consumes the word (`0x6012B0`); the cause with it.
    pub fn take(&mut self) -> Option<ResetCause> {
        if std::mem::take(&mut self.request) {
            Some(self.cause.take().unwrap_or(ResetCause::Asked))
        } else {
            self.cause = None;
            None
        }
    }
}

/// Why a racer's reset (`C+0x96C`) was asked: each of the original's
/// writers that reaches an AI racer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResetCause {
    /// `0x42C3F0..0x42C44D`: a race's ten-sample window of the progress's
    /// speed full and its mean under 0.2 m/s, no ghost, the nearest human
    /// at least 50 m off.
    SlowProgress { mean: f32, human: f64 },
    /// `0x424210`: the rollover five seconds on.
    Rollover,
    /// `0x42AF4E`: the route context failed (`0x428720`), not an outrun.
    NoRoute,
    /// `0x604740` (`no_ground`): on its 32nd frame, no ground polygon at
    /// its place, a metre east nor a metre north, in the grid of the
    /// section holding it; the original's every car's.
    NoGround,
    /// `0x5ECBA0` (`no_ground`): its body touching on four wheels, the
    /// ground over its centre of gravity by more than 0.25 m.
    UnderGround,
    /// `0x60496D` (`no_ground`): its place on the race's route more than
    /// 5000 m from the route's point.
    LostRoute,
    /// A request with no cause (ours: a test's).
    Asked,
}

impl ResetCause {
    /// The runlog's words for it.
    pub fn line(&self) -> String {
        match self {
            ResetCause::SlowProgress { mean, human } => format!(
                "slow progress: a mean of {mean:.2} m/s over 15 s (under 0.2), the nearest human {human:.0} m off (50 or more)"
            ),
            ResetCause::Rollover => "rolled over: five seconds not upright on under two wheels".into(),
            ResetCause::NoRoute => "lost its route: no road node found".into(),
            ResetCause::NoGround => {
                "off every polygon: no ground at its place, a metre east or a metre north".into()
            }
            ResetCause::UnderGround => {
                "under the ground: touching on four wheels, the ground over its centre".into()
            }
            ResetCause::LostRoute => "lost its route: over 5000 m from the race route".into(),
            ResetCause::Asked => "asked".into(),
        }
    }
}

/// A window's stored mean (`+0x0C`).
fn mean(window: &act::Window) -> f32 {
    if window.count == 0 {
        0.0
    } else {
        f(window.total / window.count as f64) as f32
    }
}

/// The manager's points (`0x609D31` .. `0x609E87`): the human cars'
/// places in their queue's order, the unused of six at `0x4B18967F`.
pub fn manager_points(humans: &[[f32; 3]]) -> [[f32; 3]; 6] {
    std::array::from_fn(|k| humans.get(k).copied().unwrap_or([NO_HUMAN as f32; 3]))
}

/// `0x5F1160`: the nearest of the manager's points, the first two for one
/// human (a single player's race), four or six by the humans' count
/// (`act::nearest_point`).
pub fn nearest_human(humans: &[[f32; 3]], p: [f32; 3]) -> f64 {
    let points = manager_points(humans);
    let distances: [f64; 6] = std::array::from_fn(|k| {
        let h = points[k];
        let d = [c(h[0]) - c(p[0]), c(h[1]) - c(p[1]), c(h[2]) - c(p[2])];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    });
    act::nearest_point(&distances, humans.len() > 1, humans.len() as i32)
}

/// The rollover's step (`0x424210`): five seconds after it began
/// (`0x783720`) the reset asked once (`0x5EBF60`). Returns whether it asks
/// now and whether it has asked.
pub fn rollover_step(now: i64, begun: i64, asked: bool) -> (bool, bool) {
    let request = !asked && act::age(now, begun) >= ROLLOVER_WAIT;
    (request, asked || request)
}

/// The rollover's completion (`0x4033D0`): its reset asked, or all four
/// wheels down (`+0x424`) and upright (`0x403380`).
pub fn rollover_complete(asked: bool, wheels: i32, up: [f32; 3]) -> bool {
    asked || (wheels == 4 && upright(up))
}

/// The reset's speed (`0x6012B0`): the forward speed (`+0x42C`), never
/// negative, along the road's way (its dot with the heading `+0x90`, never
/// negative), the product held at 8 m/s (`0x8021CC`) from 8 up.
pub fn reset_speed(forward: f32, heading: [f32; 2], way: [f32; 2]) -> f32 {
    let dot = (c(way[0]) * c(heading[0]) + c(way[1]) * c(heading[1])).max(0.0);
    let product = c(forward.max(0.0)) * dot;
    if product >= 8.0 {
        8.0
    } else {
        product as f32
    }
}

// --------------------------------------------------------------- the rows

/// A context row (`Q+8+0x30*i`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// `+0x2C`: the object's id.
    pub id: i32,
    /// `+0x00`, `+0x04`: its velocity less the racer's in the route's
    /// frame, across and along.
    pub across: f32,
    pub relative: f32,
    /// `+0x08`, `+0x0C`.
    pub half_width: f32,
    pub half_length: f32,
    /// `+0x10`: its coordinate on the collection; `+0x14` its lateral from
    /// the centre line, `+0x18` .. `+0x24` from lanes 2 to 5.
    pub coord: f32,
    pub lat0: f32,
    pub lanes: [f32; 4],
    /// `+0x28`: its element.
    pub element: usize,
    pub key: f32,
}

impl Row {
    /// `0x60BFA0`: its lateral for a lane.
    pub fn lateral(&self, lane: i32) -> f32 {
        match lane {
            0 => self.lat0,
            2..=5 => self.lanes[lane as usize - 2],
            _ => 0.0,
        }
    }
}

/// The rows and the racer's own (`Q+4`, `Q+0x308`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Context {
    pub rows: Vec<Row>,
    pub active: Option<usize>,
}

impl Context {
    fn own(&self) -> Option<&Row> {
        self.active.and_then(|i| self.rows.get(i))
    }

    /// `0x60BFF0`: a row's coordinate less the racer's, unrounded.
    fn gap(&self, row: &Row) -> f64 {
        self.own().map_or(0.0, |own| c(row.coord) - c(own.coord))
    }

    /// `0x60C010`: a row's lateral for a lane less the racer's.
    fn side(&self, row: &Row, lane: i32) -> f64 {
        self.own()
            .map_or(0.0, |own| c(row.lateral(lane)) - c(own.lateral(lane)))
    }

    /// `0x60C120`: the first row of an object.
    fn row_of(&self, id: i32) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// `0x41C100`'s first branch (the encounter's pace, S13): object `id`'s
    /// place against the racer's along the road and across it on `lane`,
    /// both negated (`-0x60BFF0`, `-0x60C010`), so positive where the racer
    /// is ahead of it and to its side; `None` with no row of it (the
    /// original then projects both cars, or takes the race route's
    /// distance).
    pub fn relative(&self, id: i32, lane: i32) -> Option<(f32, f32)> {
        let row = self.row_of(id)?;
        self.own()?;
        Some((-self.gap(row) as f32, -self.side(row, lane) as f32))
    }
}

/// An element's tangent's heading word (`0x40ADD0`, `0x43E6D0`).
fn tangent_word(collection: &Collection, index: usize) -> i64 {
    let e = &collection.elements[index];
    let tangent = projection_tangent(&e.node, e.previous.as_ref(), e.reverse);
    i64::from(heading16(tangent[0] as f32, tangent[1] as f32))
}

/// `0x5D5CD0`: a coordinate's difference, wrapped by a loop's length.
fn wrapped(a: f32, b: f32, looped: Option<f32>) -> f64 {
    let d = c(a) - c(b);
    match looped {
        Some(total) if d < -0.5 * c(total) => d + c(total),
        Some(total) if 0.5 * c(total) < d => d - c(total),
        _ => d,
    }
}

/// The context rows (`0x6148E0`) for `me` among `objects`.
pub fn context_rows(
    collection: &Collection,
    objects: &[Other],
    me: &Other,
    lane: i32,
    looped: Option<f32>,
) -> Context {
    let elements = &collection.elements;
    if elements.is_empty() {
        return Context::default();
    }
    // `0x404910` on the racer: its horizon (`0x408240`, 3) times its speed.
    let radius = f(c(t::CONTEXT_RADIUS).max(c(HORIZON) * c(me.speed)));
    let Some((own_index, own_coord, own_lateral)) =
        ai_route::project(collection, me.position, lane)
    else {
        return Context::default();
    };
    let own_rotated = rotate(me.velocity, tangent_word(collection, own_index));
    let own_accel = f(c(me.accel[0]) * c(me.heading[0])
        + c(me.accel[1]) * c(me.heading[1])
        + c(me.accel[2]) * c(me.heading[2])) as f32;
    let body = i64::from(me.heading_word());
    let mut limit = 15;
    let mut rows = Vec::new();
    // The racer's own car is always among the world's objects.
    let alone = (!objects.iter().any(|o| o.id == me.id)).then_some(me);
    for o in objects.iter().chain(alone) {
        let own = o.id == me.id;
        if own {
            limit = 16;
        }
        // Another car whose race is over has no row (`0x614B14..0x614B3C`,
        // `0x614C46`); the racer's own is never gated (`0x614B04`).
        if !own && o.race_over {
            continue;
        }
        if rows.len() >= limit {
            continue;
        }
        let dx = f(c(o.position[0]) - c(me.position[0]));
        let dy = c(o.position[1]) - c(me.position[1]);
        let dz = c(o.position[2]) - c(me.position[2]);
        let distance = f((dx * dx + dy * dy + dz * dz).sqrt()) as f32;
        let dv = [
            f(c(o.velocity[0]) - c(me.velocity[0])),
            f(c(o.velocity[1]) - c(me.velocity[1])),
            f(c(o.velocity[2]) - c(me.velocity[2])),
        ];
        let mut relative = f((dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt());
        let dot = c(me.heading[0]) * c(o.heading[0]) + c(me.heading[1]) * c(o.heading[1]);
        if dot < 0.0 {
            relative = -relative;
        }
        let delta = f(wrapped(o.route, me.route, looped).abs());
        let (_, closes) = closing(
            distance,
            relative as f32,
            own_accel,
            other_acceleration(o.velocity, o.accel),
            dot,
            HORIZON,
        );
        if !(c(distance) <= radius || closes) || delta > 3.0 * radius {
            continue;
        }
        let Some((index, coord, lat0)) = ai_route::project(collection, o.position, 0) else {
            continue;
        };
        let e = &elements[index];
        let xy = [c(o.position[0]), c(o.position[1])];
        let lanes = std::array::from_fn(|k| e.offset(xy, k as i32 + 2) as f32);
        let rotated = rotate(o.velocity, tangent_word(collection, index));
        let [half_width, half_length] =
            extent(o.bounds.as_ref(), i64::from(o.heading_word()), body);
        let mut row = Row {
            id: o.id,
            across: f(c(rotated[0]) - c(own_rotated[0])) as f32,
            relative: f(c(rotated[1]) - c(own_rotated[1])) as f32,
            half_width,
            half_length,
            coord,
            lat0,
            lanes,
            element: index,
            key: 0.0,
        };
        let gap = f(c(row.coord) - c(own_coord));
        let across = c(row.lateral(lane)) - c(own_lateral);
        let squared = gap * gap + across * across;
        row.key = f(if gap < 0.0 { -squared } else { squared }) as f32;
        rows.push(row);
    }
    // Stable, descending: ties keep the list's order.
    rows.sort_by(|a, b| {
        b.key
            .partial_cmp(&a.key)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let active = rows.iter().rposition(|row| row.id == me.id);
    Context { rows, active }
}

// ------------------------------------------------------------ obstruction

/// A car's half extents along and across (`0x4040A0`: `|(max - min) / 2|`
/// times the scale).
fn half_extents(bounds: Option<&Bounds>, scale: f64) -> [f64; 2] {
    let [lo, hi] = bounds_of(bounds);
    [
        f(((c(hi[0]) - c(lo[0])) * 0.5).abs() * scale),
        f(((c(hi[1]) - c(lo[1])) * 0.5).abs() * scale),
    ]
}

/// A heading word's axis (`0x43C390`: cosine, sine).
fn axis_of(word: u16) -> [f64; 2] {
    let (sine, cosine) = ai_route::sine_cosine(word);
    [c(cosine), c(sine)]
}

fn predicted(o: &Other, own: bool) -> act::Predicted {
    act::Predicted {
        position: o.position,
        velocity: o.velocity,
        direction: o.heading,
        accel: o.accel,
        heading: i64::from(o.heading_word()),
        descriptor: o.descriptor,
        signed_speed: o.signed_speed,
        speed430: o.speed,
        controller_kind: o.controller,
        // `0x404910`: a racer's horizon (`0x408240`, 3) on its speed; a car
        // with no controller of the AI's, twice its velocity's.
        controller: (own || matches!(o.controller, 2..=4)).then_some((HORIZON, o.speed)),
        action: o.action,
        car: true,
        path_car: Some(act::PredictCar {
            position: o.position,
            velocity: o.velocity,
            heading: i64::from(o.heading_word()),
            signed_speed: o.signed_speed,
        }),
    }
}

/// The planning racer as `0x4275E0` reads it, whatever path it tries.
struct Planner<'a> {
    me: &'a Other,
    predicted: act::Predicted,
    axis: [f64; 2],
    accel: f64,
}

impl<'a> Planner<'a> {
    fn new(me: &'a Other) -> Self {
        Self {
            me,
            predicted: predicted(me, true),
            axis: axis_of(me.heading_word()),
            // `0x5EC3A0`: the acceleration along the heading.
            accel: f(c(me.accel[0]) * c(me.heading[0])
                + c(me.accel[1]) * c(me.heading[1])
                + c(me.accel[2]) * c(me.heading[2])),
        }
    }
}

/// A car in the way as `0x4275E0` reads it: its own path or the one
/// predicted for it, the same for every path the racer tries (ours, item 62:
/// predicted once, not once a path).
struct Obstacle<'a> {
    id: i32,
    path: std::borrow::Cow<'a, [[f32; 3]]>,
    mover: act::Mover,
}

impl<'a> Obstacle<'a> {
    fn new(planner: &Planner, other: &'a Other) -> Self {
        let side = act::other_side(
            planner.predicted.controller_kind,
            &predicted(other, false),
            &other.path,
        );
        Self {
            id: other.id,
            mover: act::Mover {
                position: [c(other.position[0]), c(other.position[1])],
                speed: side.speed,
                velocity: [c(other.velocity[0]), c(other.velocity[1])],
                axis: axis_of(other.heading_word()),
                extent: half_extents(other.bounds.as_ref(), side.scale),
                // `0x60BE30`.
                accel: other_acceleration(other.velocity, other.accel),
            },
            path: side.path,
        }
    }

    /// The cars of the rows that can obstruct the racer, in the rows' order.
    fn among<'b>(
        planner: &'b Planner<'b>,
        context: &'b Context,
        objects: &'a [Other],
    ) -> impl Iterator<Item = Obstacle<'a>> + 'b
    where
        'a: 'b,
    {
        context.rows.iter().filter_map(move |row| {
            let object = objects.iter().find(|o| o.id == row.id)?;
            eligible(context, row, planner.me.id, object).then(|| Obstacle::new(planner, object))
        })
    }
}

/// `0x4275E0`: the first collision of the racer along `path` with `other`
/// along its own, within the horizon; the time, `None` for none.
fn obstruction(
    planner: &Planner,
    path: &[[f32; 3]],
    other: &Obstacle,
    horizon: f32,
) -> Option<f64> {
    let me = planner.me;
    let side = act::own_side(&planner.predicted, path);
    let a = act::Mover {
        position: [c(me.position[0]), c(me.position[1])],
        speed: side.speed,
        velocity: [c(me.velocity[0]), c(me.velocity[1])],
        axis: planner.axis,
        extent: half_extents(me.bounds.as_ref(), side.scale),
        accel: planner.accel,
    };
    let (hit, time) = act::predict_points(&side.path, &other.path, &a, &other.mover, c(horizon));
    hit.then_some(time)
}

/// `0x403820`: whether a row's car can obstruct the racer: not its own and
/// not wholly behind it (a human's half a metre more).
fn eligible(context: &Context, row: &Row, me: i32, object: &Other) -> bool {
    let Some(own) = context.own() else {
        return false;
    };
    if row.id == me {
        return false;
    }
    let margin = if object.human() { HUMAN_MARGIN } else { 0.0 };
    context.gap(row) > -(c(own.half_length) + c(row.half_length) + margin)
}

/// `0x428CE0`: the earliest obstruction of a path among the rows; none for
/// a path of no points or more than 20.
pub fn first_obstruction(
    context: &Context,
    objects: &[Other],
    me: &Other,
    path: &[[f32; 3]],
    horizon: f32,
) -> Option<(i32, f32)> {
    if path.is_empty() || path.len() > 20 {
        return None;
    }
    let planner = Planner::new(me);
    let mut best: Option<(i32, f32)> = None;
    for other in Obstacle::among(&planner, context, objects) {
        if let Some(time) = obstruction(&planner, path, &other, horizon) {
            if best.is_none_or(|(_, t)| time < c(t)) {
                best = Some((other.id, time as f32));
            }
        }
    }
    best
}

/// Whether [`first_obstruction`] finds none, over cars made once: an
/// obstruction is always within the horizon, so the first found answers, and
/// the car it was with is asked first of the next path.
fn unobstructed(planner: &Planner, others: &mut [Obstacle], path: &[[f32; 3]]) -> bool {
    if path.is_empty() || path.len() > 20 {
        return true;
    }
    let hit = others
        .iter()
        .position(|other| obstruction(planner, path, other, HORIZON).is_some());
    if let Some(hit) = hit {
        others.swap(0, hit);
    }
    hit.is_none()
}

/// `0x428DF0`'s acceptance: planned, and nothing hit or hit past the
/// horizon (an object exactly at it rejects).
fn clear_of(hit: Option<(i32, f32)>, horizon: f32) -> bool {
    hit.is_none_or(|(_, time)| time > horizon)
}

// ------------------------------------------------------------------ actions

/// An action (`0x4234A0`'s base, 0x228 bytes and more by type).
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// `+0x204`, `+0x200`.
    pub kind: i32,
    pub priority: i32,
    /// `+0x04`, `+0x08`, `+0x0C`: the base timer, enabled for a
    /// non-negative duration (`0x40C960`).
    pub timed: bool,
    pub start: i64,
    pub duration: f32,
    /// `+0x10`: 1 complete, 2 aborted, 3 timed out (`0x403120`).
    pub state: u8,
    /// `+0x1F0` .. `+0x1FF`: the target speed, the brake-lock, the third,
    /// the automatic speed, the controls on, the catch-up's eligibility and
    /// the boost's request.
    pub speed: f32,
    pub second: f32,
    pub third: f32,
    pub automatic: bool,
    pub enabled: bool,
    pub catchup: bool,
    pub boost: bool,
    /// `+0x20`: the path its execution planned, bound to the driver after.
    pub path: Option<Path>,
    /// `+0x218`: its target's id (types 0, 1, 4 and `0xB`).
    pub target: Option<i32>,
    /// Pass's `+0x21C` and the timed types' `+0x210`: a start tick.
    pub stamp: i64,
    /// Avoid's collision time (`+0x21C`), Get Unstuck's own duration
    /// (`+0x214`).
    pub time: f32,
    /// Get Unstuck's own timer on (`+0x218`), the rollover's reset asked
    /// (`+0x214`).
    pub flag: bool,
    /// Avoid's `+0x228` and its limit `+0x22C`.
    pub begun: i64,
    pub limit: f32,
}

impl Action {
    /// `0x4234A0` with `0x40C960`.
    pub fn new(kind: i32, priority: i32, duration: f32, now: i64) -> Action {
        Action {
            kind,
            priority,
            timed: duration >= 0.0,
            start: now,
            duration,
            state: 0,
            speed: 0.0,
            second: 0.0,
            third: 0.0,
            automatic: true,
            enabled: true,
            catchup: true,
            boost: false,
            path: None,
            target: None,
            stamp: 0,
            time: 0.0,
            flag: false,
            begun: 0,
            limit: 0.0,
        }
    }

    /// Stop driving (`0x427060`): priority 600, no end, never complete or
    /// aborted.
    pub fn stop(now: i64) -> Action {
        Action::new(STOP, STOP_PRIORITY, -1.0, now)
    }

    /// JustDrive (`0x4269E0`).
    pub fn drive(now: i64) -> Action {
        Action::new(DRIVE, 0, -1.0, now)
    }

    /// Pass (`0x423610`): its timestamp now.
    pub fn pass(score: i32, target: i32, now: i64) -> Action {
        let mut action = Action::new(PASS, score, ACTION_SECONDS, now);
        action.target = Some(target);
        action.stamp = now;
        action
    }

    /// Block (`0x4238C0`).
    pub fn block(score: i32, target: i32, now: i64) -> Action {
        let mut action = Action::new(BLOCK, score, -1.0, now);
        action.target = Some(target);
        action
    }

    /// Avoid Avoidable (`0x4243B0`): the collision time, its limit two
    /// seconds past (`0x783728`), begun now.
    pub fn avoid(score: i32, target: i32, time: f32, now: i64) -> Action {
        let mut action = Action::new(AVOID, score, -1.0, now);
        action.target = Some(target);
        action.time = time;
        action.limit = f(c(time) + 2.0) as f32;
        action.begun = now;
        action
    }

    /// Get Unstuck (`0x423C30`): the base five seconds and its own timer.
    pub fn unstuck(score: i32, duration: f32, now: i64) -> Action {
        let mut action = Action::new(UNSTUCK, score, ACTION_SECONDS, now);
        action.stamp = now;
        action.time = duration;
        action.flag = (c(duration) + 1.0).abs() > c(t::EPSILON);
        action
    }

    /// I just got hit! (`0x423CC0`): untimed, on the car that touched.
    pub fn hit(score: i32, target: i32, now: i64) -> Action {
        let mut action = Action::new(HIT, score, -1.0, now);
        action.target = Some(target);
        action
    }

    /// Drive at offset (`0x426F20`: `0x4234A0(0x13, 0, -1)`): `+0x210` the
    /// target, `+0x214` the parameter, `+0x218` the offset and `+0x21C` its
    /// close flag, here `time`, `limit` and `flag`.
    pub fn drive_at_offset(target: i32, param: f32, offset: f32, now: i64) -> Action {
        let mut action = Action::new(DRIVE_OFFSET, 0, -1.0, now);
        action.target = Some(target);
        action.time = param;
        action.limit = offset;
        action.flag = false;
        action
    }

    /// The rollover (`0x4241C0`).
    pub fn rollover(now: i64) -> Action {
        let mut action = Action::new(ROLLOVER, 500, -1.0, now);
        action.stamp = now;
        action
    }

    /// The common timeout (`0x403250`, Pass's `0x4031D0`): enabled and its
    /// age past its duration.
    pub fn timed_out(&self, now: i64) -> bool {
        self.timed && act::age(now, self.start) > c(self.duration)
    }

    /// `0x401990`: done when complete or aborted, or timed out with its
    /// timer on.
    pub fn done(&self) -> bool {
        matches!(self.state, 1 | 2) || (self.state == 3 && self.timed)
    }
}

/// `0x403120`: the state from the completion, abort and timeout tests in
/// that order, a later true overriding.
pub fn state(complete: bool, abort: bool, timeout: bool) -> u8 {
    let mut state = 0;
    if timeout {
        state = 3;
    }
    if abort {
        state = 2;
    }
    if complete {
        state = 1;
    }
    state
}

/// `0x402360`'s comparison: a candidate replaces a running action only on a
/// strictly higher priority.
pub fn preempts(candidate: i32, current: i32) -> bool {
    candidate > current
}

// --------------------------------------------------------------- geometry

/// `0x40CC40`: a point's lateral from a node's line, the previous node's
/// direction negated when reversed (`0x401AA0`).
fn node_lateral(network: &Network, node: (i32, i32), p: [f32; 2], reverse: bool) -> Option<f64> {
    let segment = network.get(&node.0)?;
    let k = usize::try_from(node.1).ok()?;
    let n = segment.nodes.get(k)?;
    let scale = crate::ai_planner::scale();
    let tangent = if reverse {
        let source = k
            .checked_sub(1)
            .and_then(|j| segment.nodes.get(j))
            .unwrap_or(n);
        [
            f(-f64::from(source.direction[0]) * scale),
            f(-f64::from(source.direction[1]) * scale),
        ]
    } else {
        [
            f64::from(n.direction[0]) * scale,
            f64::from(n.direction[1]) * scale,
        ]
    };
    Some((c(p[0]) - c(n.xy[0])) * tangent[1] - (c(p[1]) - c(n.xy[1])) * tangent[0])
}

/// A node's two widths (`+0x14`, `+0x16`, eighths of a metre over 32).
fn widths(network: &Network, node: (i32, i32)) -> Option<(f64, f64)> {
    let n = network
        .get(&node.0)?
        .nodes
        .get(usize::try_from(node.1).ok()?)?;
    Some((
        f64::from(n.widths[0]) / 256.0,
        f64::from(n.widths[1]) / 256.0,
    ))
}

/// `0x40D4F0` (`K.virtual2C`): how far the car stands outside its node's
/// road (`0x401B70`, `0x401BC0`), 0 with no node.
fn excursion(network: &Network, node: Option<(i32, i32)>, forward: bool, p: [f32; 2]) -> f64 {
    let Some(node) = node else {
        return 0.0;
    };
    let (Some(lateral), Some((a, b))) = (
        node_lateral(network, node, p, !forward),
        widths(network, node),
    ) else {
        return 0.0;
    };
    act::road_clearance(f(lateral), a, b, !forward)
}

/// `0x40DF50(C, flag)`: the car leaving its road, 0 none, 1 forward off it,
/// 2 reversing off it facing away. `target` is the driver's target point
/// (`D+0x224`, `0x405BC0`) for the first-point gate (`0x4036E0`).
fn departure(
    network: &Network,
    node: (i32, i32),
    forward: bool,
    car: &RacerCar,
    flag: bool,
    target: [f32; 3],
) -> i32 {
    let Some((a, b)) = widths(network, node) else {
        return 0;
    };
    let p = [car.position[0], car.position[1]];
    let speed = car.speed();
    let body = [car.heading.cos(), car.heading.sin()];
    // `0x4036E0`: the target ahead of the car's way (its velocity from
    // 1 m/s) by more than 0.5.
    let first_dot = {
        let way = if speed >= 1.0 {
            [c(car.velocity[0]), c(car.velocity[1])]
        } else {
            [c(body[0]), c(body[1])]
        };
        let to = [c(target[0]) - c(p[0]), c(target[1]) - c(p[1])];
        let unit = |v: [f64; 2]| {
            let length = v[0].hypot(v[1]);
            if length != 0.0 {
                [v[0] / length, v[1] / length]
            } else {
                [1.0, 0.0]
            }
        };
        let (u, v) = (unit(way), unit(to));
        u[0] * v[0] + u[1] * v[1]
    };
    if c(speed).abs() > 1.0 {
        let future = [
            f(c(p[0]) + c(car.velocity[0]) * 0.100_000_001_490_116_12) as f32,
            f(c(p[1]) + c(car.velocity[1]) * 0.100_000_001_490_116_12) as f32,
        ];
        let (Some(current), Some(ahead)) = (
            node_lateral(network, node, p, !forward),
            node_lateral(network, node, future, !forward),
        ) else {
            return 0;
        };
        // The heading against the node's own tangent (`+0x18`), reversing.
        let dot = network
            .get(&node.0)
            .and_then(|s| s.nodes.get(node.1 as usize))
            .map_or(0.0, |n| {
                let tangent = [
                    f64::from(n.direction[0]) / 32767.0,
                    f64::from(n.direction[1]) / 32767.0,
                ];
                let length = tangent[0].hypot(tangent[1]).max(1e-9);
                (c(body[0]) * tangent[0] + c(body[1]) * tangent[1]) / length
            });
        act::departure_fast(
            f(current),
            f(ahead),
            a,
            b,
            !forward,
            c(car.forward_speed),
            dot,
            flag,
            first_dot,
        )
        .code
    } else {
        let future = [
            (c(p[0]) + 2.0 * c(body[0])) as f32,
            (c(p[1]) + 2.0 * c(body[1])) as f32,
        ];
        let (Some(current), Some(ahead)) = (
            node_lateral(network, node, p, false),
            node_lateral(network, node, future, false),
        ) else {
            return 0;
        };
        // The lateral is on the node's own tangent here (`0x40E261`), not on
        // the racer's way, so the widths stand as filed whichever way it
        // runs (`+0x14` at `0x40E22A`, `+0x16` at `0x40E23C`).
        act::departure_slow(f(current), ahead, a, b, flag, first_dot).code
    }
}

/// The car's contacts as Get Unstuck reads them (`0x402A40`'s classes, in
/// the car's motion frame `0x591FC0`, against its bounds' width).
fn touches(car: &RacerCar, contacts: &[Touching], now: u32) -> Vec<Touch> {
    let word = i64::from(heading16(car.heading.cos(), car.heading.sin()));
    contacts
        .iter()
        .map(|touch| {
            let local = crate::ai_driver::contact_local(
                car.velocity,
                car.forward_speed,
                word,
                [touch.point[0], touch.point[1]],
                [car.position[0], car.position[1]],
            );
            Touch {
                class: act::contact_class(
                    c(local[0]),
                    c(local[1]),
                    -c(car.half_width),
                    c(car.half_width),
                ),
                age8: act::age(i64::from(now), i64::from(touch.start)),
                agec: act::age(i64::from(now), i64::from(touch.last)),
            }
        })
        .collect()
}

/// `0x403380`: the body's up axis upright (its normalized z past 0.707).
fn upright(up: [f32; 3]) -> bool {
    let length = (c(up[0]) * c(up[0]) + c(up[1]) * c(up[1]) + c(up[2]) * c(up[2])).sqrt();
    let z = if length != 0.0 {
        f(c(up[2]) / length)
    } else {
        0.0
    };
    z > UPRIGHT
}

// ------------------------------------------------------------- the frame

/// What one full planning reads, gathered once.
struct Frame<'a> {
    network: &'a Network,
    car: &'a RacerCar,
    plan: PlanCar,
    modes: RaceModes,
    street: bool,
    now: i64,
    tick: u32,
    s: &'a Surroundings<'a>,
    me: Other,
    tuning: &'a crate::ai_pace::AiTuning,
}

impl Frame<'_> {
    fn object(&self, id: i32) -> Option<&Other> {
        self.s.others.iter().find(|o| o.id == id)
    }

    /// The drift's or Street X's special mode (`0x890104`, `0x89010C`).
    fn special(&self) -> bool {
        self.modes.drift || self.street
    }

    /// `0x60BEA0`: a race participant's car.
    fn participant(&self, id: i32) -> bool {
        self.object(id).is_some_and(|o| o.participant)
    }
}

impl Racer {
    /// The race's speed request (`0x4172D0`, the controller's `virtual80`
    /// at its binding, N57b B02): every 0.3 s (`+0xAD8`, strictly past)
    /// once its warm-up (`+0x580`) is over and its action asks the
    /// catch-up (`+0x1FE`), the gap-based pace against the reference human
    /// (`0x4084A0`) and the catch-up's factor and progress fade
    /// (`0x4174C5`) into the controller's `+0x770` and the car's `+0x468`;
    /// a drag's or a drift's racer, or one with no participant, 1; free
    /// roam 0.75; an outrun's leader 1.
    pub(crate) fn speed_request(
        &mut self,
        race: &RaceView,
        s: &Surroundings,
        car: &RacerCar,
        tuning: &crate::ai_pace::AiTuning,
    ) {
        let now = i64::from(race.tick);
        let c = &s.catchup;
        if race.modes.drag || race.modes.drift {
            self.pace = 1.0;
            self.car468 = 1.0;
            return;
        }
        let direct = match s.race_type {
            0 => Some(FREE_ROAM_PACE),
            7 if c.place == 1 => Some(1.0),
            _ => None,
        };
        if let Some(pace) = direct {
            self.pace = pace;
            self.car468 = pace.max(1.0);
            return;
        }
        let skill = self.skill.max(0);
        let row = &tuning.rows[(skill as usize).min(tuning.rows.len() - 1)];
        let warmup = s
            .started
            .is_none_or(|seconds| seconds < f64::from(row.warmup()));
        if !(act::age(now, self.catchup_at) > f64::from(tuning.cadence)) {
            return;
        }
        self.catchup_at = now;
        let catchup = self.action.as_ref().is_none_or(|a| a.catchup);
        let reference = c.human.filter(|_| catchup && !warmup);
        let (pace, car468) = match reference {
            Some(human) => {
                let street = race.street;
                let gap = crate::ai_pace::gap_pace(
                    tuning,
                    &crate::ai_pace::PaceInput {
                        gap: f32w(
                            (f64::from(c.progress) - f64::from(human.progress))
                                * f64::from(c.length),
                        ) as f32,
                        skill,
                        sprint: c.sprint,
                        laps: c.laps,
                        traffic: c.traffic,
                        street,
                        outrun: s.race_type == 7,
                        self_rank: c.place,
                        human_rank: human.place,
                        // `+0x42C` on the belt, else `+0x430`.
                        self_speed: if car.mover == 4 {
                            car.forward_speed
                        } else {
                            car.speed()
                        },
                        human_speed: human.speed,
                        enabled: c.enabled,
                    },
                );
                let scale = if street && tuning.street_flags[1] == 0 {
                    1.0
                } else {
                    f64::from(human.scale)
                };
                let initial = 1.0 + scale * f64::from(gap.pace) + f64::from(gap.placement);
                crate::ai_pace::finish(
                    tuning,
                    &crate::ai_pace::FinishInput {
                        pace: initial as f32,
                        skill,
                        // Ours: the pairs' six rows held to the last.
                        reference_rank: usize::try_from(human.place).unwrap_or(0).min(5),
                        reference_scale: f64::from(human.value),
                        progress: c.progress,
                        laps: c.laps,
                        street,
                        enabled: c.enabled,
                        action: catchup,
                        reference: true,
                    },
                )
            }
            None => (1.0, 1.0),
        };
        self.pace = pace;
        self.car468 = car468;
    }

    /// The slow-progress recovery (`0x42C2E3` .. `0x42C44D`): on a race's
    /// route (not free roam, not an outrun) every 1.5 s the progress's speed
    /// into the racer's five-sample window, and with an action and no
    /// result into the controller's ten; that one full, its mean under
    /// 0.2 m/s, no ghost and the nearest human 50 m off asks a reset.
    pub(crate) fn recovery_windows(&mut self, race: &RaceView, s: &Surroundings) {
        if !(race.race_route && s.race_type != 0 && s.race_type != 7) {
            return;
        }
        let measure = s.progress_speed.unwrap_or(0.0).abs();
        let r = &mut self.recovery;
        if act::timer_active(r.racer_timer) {
            let (next, running) = act::decrement(r.racer_timer, race.dt);
            r.racer_timer = next;
            if !running {
                r.racer_timer = WINDOW_TICKS;
                r.racer.push(measure);
            }
        }
        let acting = self.action.as_ref().is_some_and(|a| a.kind != 8);
        if !acting || s.finished || !act::timer_active(r.timer) {
            return;
        }
        let (next, running) = act::decrement(r.timer, race.dt);
        r.timer = next;
        if running {
            return;
        }
        r.timer = WINDOW_TICKS;
        r.window.push(measure);
        let distance = nearest_human(s.humans, s.position);
        let full = r.window.count == r.window.slots.len();
        let average = mean(&r.window);
        if act::reset_gate(s.ghost, full, average, distance) {
            r.ask(ResetCause::SlowProgress {
                mean: average,
                human: distance,
            });
        }
    }

    /// `K.virtual9C` (`0x408280`): an action against `target` is permitted
    /// by the skill's chance (`+0x530`), a refused target refused again for
    /// a second.
    fn permit(&mut self, target: i32, tuning: &crate::ai_pace::AiTuning, now: i64) -> bool {
        if let Some((_, at)) = self.refused {
            if !(act::age(now, at) < REFUSAL_SECONDS) {
                self.refused = None;
            }
        }
        if self.refused.is_some_and(|(id, _)| id == target) {
            return false;
        }
        let (state, draw) = crate::ai_collection::random(self.seed, 1.0);
        self.seed = state;
        let chance = tuning
            .permit
            .get(self.skill.max(0) as usize)
            .copied()
            .unwrap_or(1.0);
        if (draw as f32) < chance {
            true
        } else {
            self.refused = Some((target, now));
            false
        }
    }

    /// The racer's own row.
    fn own_row(&self, frame: &Frame) -> Option<OwnRow> {
        own_row(&self.route.collection, &frame.plan)
    }

    /// `0x420D40` for a request into a path of the action's.
    fn plan_request(&mut self, frame: &Frame, request: &Request) -> Option<Path> {
        self.work.paths += 1;
        let row = self.own_row(frame)?;
        Some(ai_route::plan_copy(
            &mut self.route,
            frame.network,
            &row,
            request,
            &frame.plan,
            &frame.modes,
            true,
            false,
        ))
    }

    /// `0x428DF0`: the request planned and clear of obstruction.
    fn plan_clear(
        &mut self,
        frame: &Frame,
        request: &Request,
    ) -> (bool, Option<Path>, Option<(i32, f32)>) {
        let Some(path) = self.plan_request(frame, request) else {
            return (false, None, None);
        };
        let hit = first_obstruction(
            &self.context,
            frame.s.others,
            &frame.me,
            &path.nodes,
            HORIZON,
        );
        (clear_of(hit, HORIZON), Some(path), hit)
    }

    /// `0x429890`: a pass's offset past the target row on its side, then
    /// the plan and its obstruction (`0x428DF0`).
    fn pass_plan(
        &mut self,
        frame: &Frame,
        request: &mut Request,
        row: &Row,
    ) -> (bool, Option<Path>) {
        let Some(own) = self.context.own().copied() else {
            return (false, None);
        };
        let lane = request.lane;
        let s = own.lateral(lane);
        let target = row.lateral(lane);
        let elements = &self.route.collection.elements;
        // `0x419E10` from the racer's element on the request's lane.
        let coords: Vec<f64> = elements.iter().map(|e| c(e.coord)).collect();
        let points: Vec<[f32; 2]> = elements.iter().map(|e| e.lane_point(lane.max(0))).collect();
        let (curve, _) = crate::ai_collection::curve(&coords, &points, own.element, -1.0);
        let e = &elements[row.element.min(elements.len() - 1)];
        let (lower, upper) = crate::ai_planner::lane_slot(lane)
            .map_or((0.0, 0.0), |slot| (e.bounds[slot][0], e.bounds[slot][1]));
        let side = act::pass_side(
            s,
            target,
            self.context.gap(row),
            own.half_length,
            row.half_length,
            2,
            f(curve) as f32,
            own.half_width,
            row.half_width,
            lower,
            upper,
        );
        let (offset, slope) = act::pass_offset(
            side,
            lane,
            s,
            target,
            request.offset,
            own.half_width,
            row.half_width,
        );
        if let Some(slope) = slope {
            request.offset = offset;
            request.slope = slope;
        }
        let (ok, path, _) = self.plan_clear(frame, request);
        (ok, path)
    }

    /// `0x42B5B0`: Pass's candidate: the rows ahead from the farthest, each
    /// closing on the racer or slow and near, planned past; the target the
    /// last that planned, the request the last tried.
    fn pass_candidate(&mut self, frame: &Frame) -> Option<(i32, Request)> {
        // The start gate, but on a group-1 track (`0x42B5C2`).
        if frame.s.start_gate && frame.s.track_group != 1 {
            return None;
        }
        if !frame.s.started.is_some_and(|seconds| seconds > PASS_START) {
            return None;
        }
        let own = *self.context.own()?;
        let own_accel = f(c(frame.me.accel[0]) * c(frame.me.heading[0])
            + c(frame.me.accel[1]) * c(frame.me.heading[1])
            + c(frame.me.accel[2]) * c(frame.me.heading[2])) as f32;
        let mut target = None;
        let mut request = self.request;
        for index in (0..self.context.rows.len()).rev() {
            let row = self.context.rows[index];
            let gap = f(self.context.gap(&row) - c(row.half_length) - c(own.half_length));
            if !(gap > 0.0 && frame.participant(row.id)) {
                continue;
            }
            let Some(object) = frame.object(row.id) else {
                continue;
            };
            // `0x403A40` on the gap and the closing speed.
            let same = c(frame.me.heading[0]) * c(object.heading[0])
                + c(frame.me.heading[1]) * c(object.heading[1])
                > 0.0;
            let (_, closes) = act::gap_gate(
                gap,
                c(row.relative),
                own_accel,
                other_acceleration(object.velocity, object.accel) as f32,
                same,
                c(HORIZON),
            );
            if !(closes || (gap < 10.0 && row.relative < 1.0)) {
                continue;
            }
            request = self.request;
            let (ok, _) = self.pass_plan(frame, &mut request, &row);
            if ok {
                target = Some(row.id);
            }
        }
        target.map(|id| (id, request))
    }

    /// `0x414130`: Block's candidate: the first car behind, on the road,
    /// closing within 2 s (30 for a human) or a human within 35 m.
    fn block_candidate(&self, frame: &Frame, lane_speed: f32) -> Option<i32> {
        let ratio = c(frame.car.speed()) / c(t::STILL).max(c(lane_speed));
        if !(ratio > BLOCK_RATIO) || frame.s.start_gate {
            return None;
        }
        let active = self.context.active?;
        let own = self.context.own()?;
        let elements = &self.route.collection.elements;
        let first = elements.first().map_or(0.0, |e| e.coord);
        let (_, add) = frame.tuning.behaviors[frame.s.behavior.min(2)];
        let rows: Vec<act::BlockRow> = self
            .context
            .rows
            .iter()
            .map(|row| {
                let object = frame.object(row.id);
                let e = &elements[row.element.min(elements.len() - 1)];
                act::BlockRow {
                    eligible: frame.participant(row.id),
                    speed: object.map_or(0.0, |o| {
                        f((c(o.velocity[0]) * c(o.velocity[0])
                            + c(o.velocity[1]) * c(o.velocity[1])
                            + c(o.velocity[2]) * c(o.velocity[2]))
                        .sqrt()) as f32
                    }),
                    lateral: row.lateral(0),
                    lower: e.bounds[0][0],
                    upper: e.bounds[0][1],
                    gap: f(self.context.gap(row)) as f32,
                    lengths: f(c(row.half_length) + c(own.half_length)) as f32,
                    relative: row.relative,
                    human: object.is_some_and(Other::human),
                    coordinate: row.coord,
                }
            })
            .collect();
        let blocked = act::block(&rows, active, ratio as f32, false, first, add != 0)?;
        Some(self.context.rows[blocked.index].id)
    }

    /// `0x40E7C0`: Get Unstuck's score: off its road by 20 m, slow and
    /// leaving it, or held against something.
    fn unstuck_score(&self, frame: &Frame, touches: &[Touch]) -> i32 {
        let p = [frame.car.position[0], frame.car.position[1]];
        let node = self.route.node;
        let excursion = excursion(frame.network, node, self.route.forward, p);
        let speed = frame.car.speed();
        let departure = match node {
            Some(node) if !frame.special() && speed <= 25.0 => {
                let target = self.target_point;
                departure(
                    frame.network,
                    node,
                    self.route.forward,
                    frame.car,
                    true,
                    target,
                )
            }
            _ => 0,
        };
        act::unstuck_score(
            speed,
            3,
            node.is_some(),
            excursion,
            departure,
            frame.special(),
            frame.s.start_gate,
            self.car_age(frame.now),
            frame.s.wheels >= 3,
            touches,
        )
    }

    /// `0x5ED580`: seconds since the car's last reset (`+0x9C0`), 99999
    /// with none.
    pub(crate) fn car_age(&self, now: i64) -> f64 {
        if act::timer_active(i64::from(self.last_reset)) {
            act::age(now, i64::from(self.last_reset))
        } else {
            99999.0
        }
    }

    /// `K.virtual98` (`0x4083E0`): Get Unstuck's own duration, longer off
    /// the road with the racer's window full and slow.
    fn unstuck_duration(&self, frame: &Frame) -> f32 {
        let p = [frame.car.position[0], frame.car.position[1]];
        let outside = excursion(frame.network, self.route.node, self.route.forward, p) > 0.0;
        let window = &self.recovery.racer;
        let full = window.count == window.slots.len();
        if outside && full && mean(window) < UNSTUCK_SLOW_MEAN {
            UNSTUCK_LONG
        } else {
            UNSTUCK_SHORT
        }
    }

    /// `0x42D0F0`: the road goal's choice against the current action's type
    /// and priority; JustDrive when none applies.
    fn choose(&mut self, frame: &Frame, current: i32, priority: i32, lane_speed: f32) -> Action {
        if frame.modes.drag {
            return self.choose_drag(frame, current, priority);
        }
        let now = frame.now;
        // 1: Get Unstuck.
        if let Some(action) = self.unstuck_candidate(frame, current, priority) {
            return action;
        }
        // 2: I just got hit! (`0x403320`): a car of the race touching,
        // once past the start's gate unless the track's group is 1
        // (`*0x883DAC + 0xF6`). The original also asks a pulse of the
        // lamps and the horn at a human hitter (`0x40D5C0` into
        // `0x5EC160`), but the pulse runs only while the car's byte
        // `+0x925` is set (`0x5F6190`) and nothing sets it: its writes are
        // all of 0 (`0x5F61D1`, `0x5F629C`, `0x6045B3`). So no racer of
        // the original's answers a hit with either, and none does here.
        if current != HIT
            && priority <= HIT_SCORE
            && (frame.s.track_group == 1 || !frame.s.start_gate)
        {
            if let Some(target) = self.hit_target(frame) {
                return Action::hit(HIT_SCORE, target, now);
            }
        }
        // 3: Avoid Avoidable (`0x42BA20`): the first obstruction on the
        // driver's path within 3 s, permitted (`K.virtual9C`).
        if current != AVOID && priority <= 300 {
            let path = &self.route.path.nodes;
            if let Some((target, time)) =
                first_obstruction(&self.context, frame.s.others, &frame.me, path, HORIZON)
            {
                if self.permit(target, frame.tuning, now) {
                    return Action::avoid(300, target, time, now);
                }
            }
        }
        // 4: the rollover: under two wheels and not upright.
        if current != ROLLOVER && priority <= 500 && frame.s.wheels < 2 && !upright(frame.s.up) {
            return Action::rollover(now);
        }
        // A pace's candidates end here (`0x42DA70`): its default, Drive at
        // offset.
        if let Some(Goal::Pace {
            target,
            param,
            offset,
        }) = self.goal
        {
            return Action::drive_at_offset(target, param, offset, now);
        }
        // 5: Block, off Street X, by the behaviour's priority.
        let (block_priority, _) = frame.tuning.behaviors[frame.s.behavior.min(2)];
        if !frame.street && current != BLOCK && priority <= block_priority {
            if let Some(target) = self.block_candidate(frame, lane_speed) {
                return Action::block(block_priority, target, now);
            }
        }
        // 6: Pass: its request copied before the action is made.
        if current != PASS && priority <= 100 {
            if let Some((target, request)) = self.pass_candidate(frame) {
                if self.permit(target, frame.tuning, now) {
                    self.request = request;
                    return Action::pass(100, target, now);
                }
            }
        }
        Action::drive(now)
    }

    /// Get Unstuck's candidate (`0x40E7C0` under the goals' gates), its
    /// cooldown (`K.virtual94`) six seconds.
    fn unstuck_candidate(&mut self, frame: &Frame, current: i32, priority: i32) -> Option<Action> {
        let now = frame.now;
        if current != UNSTUCK
            && priority <= 500
            && act::age(now, self.unstuck_at) > UNSTUCK_COOLDOWN
        {
            let touches = touches(frame.car, frame.s.contacts, frame.tick);
            let score = self.unstuck_score(frame, &touches);
            if score > -1 {
                self.unstuck_at = now;
                let duration = self.unstuck_duration(frame);
                return Some(Action::unstuck(score, duration, now));
            }
        }
        None
    }

    /// Goal 2's choice (`0x42D470`, [`drag_pick`]): the wall a wall record
    /// (`0x403450`, `0x5A0160`); the hit `0x402AE0`'s pick of the contacts at
    /// or past 8.3333 (`0x403410`); Avoid the first obstruction on the
    /// driver's path within 3 s (`0x42BA20`).
    fn choose_drag(&mut self, frame: &Frame, current: i32, priority: i32) -> Action {
        let now = frame.now;
        let wall = frame.s.contacts.iter().any(|touch| touch.wall);
        let strong: Vec<Touching> = frame
            .s
            .contacts
            .iter()
            .filter(|touch| touch.severity >= HIT_DRAG_SEVERITY)
            .cloned()
            .collect();
        let hit = hit_pick(&self.context, &strong, frame.s.others);
        // Unstuck asked first under `drag_pick`'s own gate: it changes only
        // its stamp, and only when it is taken, so Avoid then reads the
        // context and the path in place (ours, item 62: no copies).
        let unstuck = if current != UNSTUCK && priority <= 500 {
            self.unstuck_candidate(frame, current, priority)
        } else {
            None
        };
        drag_pick(
            current,
            priority,
            || unstuck,
            wall,
            hit,
            || {
                first_obstruction(
                    &self.context,
                    frame.s.others,
                    &frame.me,
                    &self.route.path.nodes,
                    HORIZON,
                )
            },
            now,
        )
    }

    /// `0x403120`: the current action's tests (`virtual18`, `virtual1C`,
    /// `virtual20`).
    fn evaluate(&mut self, frame: &Frame, action: &mut Action, lane_speed: f32) {
        let now = frame.now;
        let (complete, abort) = match action.kind {
            PASS => self.pass_lifetime(frame, action),
            BLOCK => {
                // `0x41CC40`: done when no candidate remains, else retargeted.
                let complete = match self.block_candidate(frame, lane_speed) {
                    None => true,
                    Some(target) => {
                        action.target = Some(target);
                        false
                    }
                };
                // `0x40E5D0`: the target alongside or past.
                let abort = match action.target.and_then(|id| self.context.row_of(id)) {
                    Some(row) => self.context.own().is_some_and(|own| {
                        self.context.gap(row) + c(row.half_length) + c(own.half_length) > 0.0
                    }),
                    None => false,
                };
                (complete, abort)
            }
            AVOID if frame.modes.drag => (self.avoid_complete_drag(frame, action), false),
            AVOID => (self.avoid_complete(frame, action), false),
            UNSTUCK => self.unstuck_lifetime(frame, action),
            // `0x4034A0`: done once no wall record remains (`0x5A0160`).
            WALL_DRAG => (!frame.s.contacts.iter().any(|touch| touch.wall), false),
            // `0x41CC90`: `0x402AE0`'s pick at -1, done with none, else
            // retargeted.
            HIT_DRAG => match hit_pick(&self.context, frame.s.contacts, frame.s.others) {
                None => (true, false),
                Some(target) => {
                    action.target = Some(target);
                    (false, false)
                }
            },
            // `0x41CC90`: done when no car touches, else on the one that
            // does; `0x403170` never aborts.
            HIT => match self.hit_target(frame) {
                None => (true, false),
                Some(target) => {
                    action.target = Some(target);
                    (false, false)
                }
            },
            ROLLOVER => (
                rollover_complete(action.flag, frame.s.wheels, frame.s.up),
                false,
            ),
            _ => (false, false),
        };
        let timeout = action.timed_out(now);
        action.state = state(complete, abort, timeout);
    }

    /// Pass's completion (`0x42B7F0`, retargeting first) and abort
    /// (`0x40E4A0`).
    fn pass_lifetime(&mut self, frame: &Frame, action: &mut Action) -> (bool, bool) {
        let now = frame.now;
        if let Some(first) = self.context.rows.first() {
            if Some(first.id) != action.target {
                if let Some((target, request)) = self.pass_candidate(frame) {
                    if Some(target) != action.target {
                        self.request = request;
                        action.target = Some(target);
                        action.stamp = now;
                    }
                }
            }
        }
        let age = act::age(now, action.stamp);
        let row = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied();
        let own = self.context.own().copied();
        let complete = if age < PASS_AGE {
            false
        } else {
            match (row, own) {
                (Some(row), Some(own)) => {
                    self.context.gap(&row)
                        < -f(c(own.half_length) + c(row.half_length) + PASS_CLEAR)
                }
                _ => true,
            }
        };
        let abort = match (row, own) {
            (Some(row), Some(_)) => {
                let gap = self.context.gap(&row);
                let closes = frame.object(row.id).is_some_and(|object| {
                    let own_accel = f(c(frame.me.accel[0]) * c(frame.me.heading[0])
                        + c(frame.me.accel[1]) * c(frame.me.heading[1])
                        + c(frame.me.accel[2]) * c(frame.me.heading[2]))
                        as f32;
                    let same = c(frame.me.heading[0]) * c(object.heading[0])
                        + c(frame.me.heading[1]) * c(object.heading[1])
                        > 0.0;
                    act::gap_gate(
                        gap,
                        c(row.relative),
                        own_accel,
                        other_acceleration(object.velocity, object.accel) as f32,
                        same,
                        c(HORIZON),
                    )
                    .1
                });
                age > PASS_AGE && gap > 0.0 && !closes && gap > PASS_CLEAR
            }
            _ => true,
        };
        (complete, abort)
    }

    /// Avoid's completion (`0x42BA80`): no target or row, else nothing hit
    /// on the driver's path (a type-3 target 10 m behind) once its time is
    /// up; a new hit retargets and keeps its time.
    fn avoid_complete(&mut self, frame: &Frame, action: &mut Action) -> bool {
        let Some(row) = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied()
        else {
            return true;
        };
        let timeout = act::age(frame.now, action.begun) >= c(action.limit);
        let path = &self.route.path.nodes;
        let hit = first_obstruction(&self.context, frame.s.others, &frame.me, path, HORIZON);
        let kind3 = frame.object(row.id).is_some_and(|o| o.descriptor == 3);
        let permit = hit.is_none() && (!kind3 || self.context.gap(&row) < -10.0);
        if permit && timeout {
            return true;
        }
        if let Some((id, time)) = hit {
            action.target = Some(id);
            action.time = time;
        }
        false
    }

    /// Avoid's completion in a drag (`0x42BA80`'s drag branch): no target
    /// or row, or nothing hit on the driver's path, is done (no two-second
    /// limit); a new hit retargets and takes its time. Its `0x4140E0` gate
    /// always holds on a drag strip: it refuses only a traffic car at an
    /// intersection element, and no drag route has one.
    fn avoid_complete_drag(&mut self, frame: &Frame, action: &mut Action) -> bool {
        if action
            .target
            .and_then(|id| self.context.row_of(id))
            .is_none()
        {
            return true;
        }
        let path = &self.route.path.nodes;
        match first_obstruction(&self.context, frame.s.others, &frame.me, path, HORIZON) {
            None => true,
            Some((id, time)) => {
                action.target = Some(id);
                action.time = time;
                false
            }
        }
    }

    /// Get Unstuck's completion (`0x4143F0`) and abort (`0x40E9F0`).
    fn unstuck_lifetime(&mut self, frame: &Frame, action: &Action) -> (bool, bool) {
        let touches = touches(frame.car, frame.s.contacts, frame.tick);
        let elapsed = act::age(frame.now, action.stamp);
        let speed = frame.car.speed();
        // The heading on the target point three elements on (`0x4032A0`).
        let dot = match self.unstuck_target(frame) {
            Some(point) => {
                let to = [
                    f(c(point[0]) - c(frame.car.position[0])),
                    f(c(point[1]) - c(frame.car.position[1])),
                ];
                let length = to[0].hypot(to[1]);
                let u = if length != 0.0 {
                    [to[0] / length, to[1] / length]
                } else {
                    [1.0, 0.0]
                };
                u[0] * c(frame.car.heading.cos()) + u[1] * c(frame.car.heading.sin())
            }
            None => 0.0,
        };
        let complete = act::unstuck_complete(
            speed,
            self.car_age(frame.now),
            action.flag,
            elapsed,
            c(action.time),
            dot,
            &touches,
        );
        let departure = match self.route.node {
            Some(node) => departure(
                frame.network,
                node,
                self.route.forward,
                frame.car,
                true,
                self.target_point,
            ),
            None => 0,
        };
        let abort = act::unstuck_abort(
            speed,
            self.route.node.is_some(),
            frame.s.wheels >= 3,
            action.flag,
            elapsed,
            c(action.time),
            departure,
            &touches,
        );
        (complete, abort)
    }

    /// `0x4032A0` and `0x4122C0`: Get Unstuck's point, three elements past
    /// the racer's own (one in a drift or Street X) on the request's lane.
    fn unstuck_target(&self, frame: &Frame) -> Option<[f32; 3]> {
        let elements = &self.route.collection.elements;
        if elements.is_empty() {
            return None;
        }
        let own = self.context.own()?;
        let step = if frame.special() { 1 } else { 3 };
        let e = &elements[(own.element + step).min(elements.len() - 1)];
        Some(e.point(e.coord, 0.0, self.request.lane))
    }

    /// The action's execution (`virtual8`). `0x40E390` clears the boost's
    /// request (`+0x1FF`) each execution; the executions that call it set
    /// it, for the caller's policy (`K.virtualA0`) to fire the bottle at the
    /// binding (`0x420810`, N57b B11).
    fn execute(&mut self, frame: &Frame, action: &mut Action) {
        action.boost = false;
        match action.kind {
            PASS => self.execute_pass(frame, action),
            BLOCK => self.execute_block(frame, action),
            AVOID if frame.modes.drag => self.execute_avoid_drag(frame, action),
            AVOID => self.execute_avoid(frame, action),
            UNSTUCK => self.execute_unstuck(frame, action),
            WALL_DRAG => self.execute_wall_drag(frame, action),
            HIT_DRAG => self.execute_hit_drag(frame, action),
            DRAG_DRIVE => self.execute_drag_drive(frame, action),
            HIT => self.execute_hit(frame, action),
            DRIVE_OFFSET => self.execute_drive_at_offset(frame, action),
            ROLLOVER => self.execute_rollover(frame, action),
            STOP => self.execute_stop(frame, action),
            _ => self.execute_drive(frame, action),
        }
    }

    /// Stop driving's execution (`0x42F6E0`): the target speed, the
    /// brake-lock and the third 0, no automatic speed, the controls on and
    /// the catch-up eligible (`+0x1F0` to `+0x1FE`), on the path of the
    /// request it has. Ours: `0x428CE0`'s obstruction test and its search
    /// aside (`0x428FD0`) are not run for a car standing still.
    fn execute_stop(&mut self, frame: &Frame, action: &mut Action) {
        let request = self.request;
        action.path = self.plan_request(frame, &request);
        action.speed = 0.0;
        action.second = 0.0;
        action.third = 0.0;
        action.automatic = false;
        action.enabled = true;
        action.catchup = true;
    }

    /// JustDrive (`0x42B570`, `0x42B340`): back to the ordinary request when
    /// no car closes within 0.75 s and its plan is clear.
    fn execute_drive(&mut self, frame: &Frame, action: &mut Action) {
        action.path = self.drive_plan(frame);
        // `0x42B570`: the boost's request every execution.
        action.boost = true;
        action.automatic = true;
        action.third = 0.0;
        action.enabled = true;
        action.catchup = true;
    }

    /// `0x42B340`: JustDrive's plan. It asks for the lane's own line (lane
    /// 0, 0 m off it) whatever the racer's request was, and takes it when
    /// that way is clear for 3 s (`0x428DF0`), its path the action's; else
    /// it plans the request it has.
    fn drive_plan(&mut self, frame: &Frame) -> Option<Path> {
        let rows: Vec<act::AheadRow> = match self.context.active {
            Some(active) => self.context.rows[..active]
                .iter()
                .map(|row| act::AheadRow {
                    coordinate: row.coord,
                    relative_speed: row.relative,
                })
                .collect(),
            None => Vec::new(),
        };
        let active_coordinate = self.context.own().map_or(0.0, |row| row.coord);
        // The action's words: `+4` the target lateral, `+8` the slope.
        let current = (self.request.lane, self.request.offset, self.request.slope);
        // The request were its plan clear: the line's, not the current one.
        let first = act::default_plan(&rows, active_coordinate, current, frame.street, true);
        let desired = Request {
            lane: 0,
            offset: first.request.1,
            slope: first.request.2,
        };
        if first.attempt {
            let (clear, planned, _) = self.plan_clear(frame, &desired);
            if clear {
                self.request = desired;
                self.stamp = 0;
                return planned;
            }
        }
        if self.request.lane != 0 {
            self.request = desired;
            self.stamp = 0;
        }
        let request = self.request;
        self.plan_request(frame, &request)
    }

    /// Drive at offset's execution (`0x42BC50`): close to its place, `param`
    /// metres off the target along the road (`0x60BFF0`), it plans to the
    /// target's lane-0 lateral plus the offset and matches the target's
    /// speed; far, JustDrive's plan uncapped.
    fn execute_drive_at_offset(&mut self, frame: &Frame, action: &mut Action) {
        let param = c(action.time);
        let row = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied();
        let place = |gap: f64| -(gap + param);
        match row {
            None => action.flag = false,
            Some(row) => action.flag = offset_close(action.flag, place(self.context.gap(&row))),
        }
        match row.filter(|_| action.flag) {
            Some(row) => {
                let lateral = f(c(row.lateral(0)) + c(action.limit)) as f32;
                self.request = Request {
                    lane: 0,
                    offset: lateral,
                    slope: OFFSET_SLOPE,
                };
                let request = self.request;
                let own = self.context.own().map_or(0.0, |own| c(own.lateral(0)));
                let (planned, _) =
                    ai_route::planned(&self.route.path, &self.route.collection.elements, 0);
                action.path = if (planned - own).abs() < OFFSET_KEEP {
                    self.own_row(frame).map(|own_row| {
                        let mut path = self.route.path.clone();
                        let reach = (c(frame.car.speed()) * OFFSET_TRIM).min(OFFSET_TRIM_MOST);
                        ai_route::retain(&mut path, &frame.plan, reach as f32);
                        ai_route::extend_path(
                            &mut path,
                            &self.route.collection,
                            frame.network,
                            &own_row,
                            &request,
                            1.0,
                            &frame.plan,
                            &frame.modes,
                        );
                        path
                    })
                } else {
                    self.plan_request(frame, &request)
                };
                let target_speed = frame.object(row.id).map_or(0.0, |o| o.speed);
                action.speed = offset_speed(
                    place(self.context.gap(&row)),
                    target_speed,
                    frame.me.descriptor == 2,
                );
                action.automatic = false;
            }
            None => {
                action.path = self.drive_plan(frame);
                action.speed = SPEED_CAP;
                action.automatic = true;
            }
        }
        action.second = 0.0;
        action.third = 2.0;
        action.enabled = true;
        action.catchup = true;
    }

    /// Pass's execution (`0x42B940`): past the target ahead, the request
    /// kept when its plan is clear.
    fn execute_pass(&mut self, frame: &Frame, action: &mut Action) {
        let row = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied();
        let ahead = row.filter(|row| self.context.gap(row) > 0.0);
        // `0x42B940`: the boost asked past a target ahead closing at most
        // 5 m/s.
        action.boost = ahead.is_some_and(|row| c(row.relative).abs() <= 5.0);
        let mut planned = None;
        if let Some(row) = ahead {
            let mut local = self.request;
            let (ok, path) = self.pass_plan(frame, &mut local, &row);
            if ok {
                self.request = local;
                planned = path;
            }
        }
        if planned.is_none() {
            let request = self.request;
            planned = self.plan_request(frame, &request);
        }
        action.path = planned;
        action.automatic = true;
        action.enabled = true;
        action.catchup = true;
    }

    /// Block's execution (`0x423A10`): onto the target's lateral, the
    /// request's slope by the time to it.
    fn execute_block(&mut self, frame: &Frame, action: &mut Action) {
        let mut lateral = 0.0f32;
        let mut scalar = BLOCK_SCALAR;
        if let Some(row) = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied()
        {
            lateral = row.lateral(self.request.lane);
            let gap = f(self.context.gap(&row));
            scalar = act::block_scalar(gap, c(row.relative));
        }
        if self.request.lane != -1 {
            self.request.offset = lateral;
            self.request.slope = scalar;
        }
        let request = self.request;
        action.path = self.plan_request(frame, &request);
        action.speed = SPEED_CAP;
        action.automatic = true;
        action.second = 0.0;
        action.third = 2.0;
        action.enabled = true;
        action.catchup = true;
    }

    /// Avoid's execution (`0x42F330`): the offset search (`0x428FD0`, the
    /// road goal's mode 1), and with no plan the slow or accelerate
    /// controls.
    fn execute_avoid(&mut self, frame: &Frame, action: &mut Action) {
        action.enabled = true;
        action.catchup = true;
        let row = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied();
        // The start gate holds it but on a group-1 track (`0x42F38C`: `cmp
        // byte [ecx+0xF6],1`), Bayview's ordinary races, where it steers
        // round a neighbour from the go.
        let Some(row) = row.filter(|_| !(frame.s.start_gate && frame.s.track_group != 1)) else {
            let request = self.request;
            action.path = self.plan_request(frame, &request);
            return;
        };
        let lower_first = row.across > 0.0;
        let check_bounds = frame.car.forward_speed < AVOID_SLOW_SPEED;
        let (planned, path) = self.offset_search(frame, lower_first, check_bounds);
        action.path = path;
        let target = frame.object(row.id);
        let own_accel = f(c(frame.me.accel[0]) * c(frame.me.heading[0])
            + c(frame.me.accel[1]) * c(frame.me.heading[1])
            + c(frame.me.accel[2]) * c(frame.me.heading[2])) as f32;
        let controls = act::avoid_controls(
            frame.car.speed(),
            row.relative,
            f(self.context.gap(&row)) as f32,
            action.time,
            own_accel,
            SPEED_CAP,
            frame.modes.drag,
            frame.special(),
            planned,
            target.is_some_and(|o| o.ghost),
            target.is_some_and(|o| o.descriptor == 3),
            action.speed,
        );
        action.speed = controls.target;
        // `0x42F330`'s accelerate branch asks the boost.
        action.boost = controls.boost_call;
        action.second = controls.field1f4;
        action.third = controls.field1f8;
        action.automatic = controls.automatic;
    }

    /// A drag's lane permission on collection element `element`
    /// (`0x412500` for a racer, kind 3 with the AI's 80 m lead): the
    /// element's lanes (`0x40AE90`), the lanes' ends (`LaneProgress`, the
    /// centre line's to lane 0, lanes 2 to 5's to theirs), the collection's
    /// end and the raced track's rows at the race coordinate (`0x40B110`).
    fn drag_permit(&self, frame: &Frame, element: Option<usize>) -> act::LanePermit<'static> {
        self.lane_permit(
            frame.network,
            element,
            3,
            true,
            frame.s.track,
            frame.s.backward,
            c(frame.s.route),
        )
    }

    /// `0x412500`'s permission on the racer's collection element
    /// `element` (`ai_route::route_permit`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn lane_permit(
        &self,
        network: &Network,
        element: Option<usize>,
        kind: i32,
        drag: bool,
        track: i32,
        backward: bool,
        position: f64,
    ) -> act::LanePermit<'static> {
        ai_route::route_permit(
            &self.route,
            network,
            element,
            kind,
            drag,
            track,
            backward,
            position,
        )
    }

    /// A drag's lane at `position` on collection element `element`'s node
    /// (`0x40F4A0`), the racer's own direction.
    fn drag_lane_at(&self, frame: &Frame, element: usize, position: [f32; 3]) -> Option<i32> {
        let e = self.route.collection.elements.get(element)?;
        crate::ai_racer::drag_lane(
            frame.network,
            (e.segment, e.index),
            self.route.forward,
            position,
        )
    }

    /// The racer's own drag lane: at the car, on its own row's element.
    fn drag_own_lane(&self, frame: &Frame) -> Option<i32> {
        let own = self.own_row(frame)?;
        self.drag_lane_at(frame, usize::try_from(own.index).ok()?, frame.car.position)
    }

    /// The drag contact actions' controls (`0x4249C0`, `0x4246B0`): the
    /// cap, the second and third 0, not automatic, no boost.
    fn drag_contact_controls(action: &mut Action) {
        action.speed = SPEED_CAP;
        action.second = 0.0;
        action.third = 0.0;
        action.automatic = false;
        action.enabled = true;
        action.catchup = true;
        action.boost = false;
    }

    /// A drag's wall (`0x4249C0`): back to the nearest lane at the car, the
    /// request (lane, 0, 0.151) and its stamp 0 (`0x405410`: 0.151 is not
    /// the live 999), unchanged with no lane.
    fn execute_wall_drag(&mut self, frame: &Frame, action: &mut Action) {
        if let Some(lane) = self.drag_own_lane(frame) {
            self.request = Request {
                lane,
                offset: 0.0,
                slope: t::AVOID_GAIN_MAX,
            };
            self.stamp = 0;
        }
        let request = self.request;
        action.path = self.plan_request(frame, &request);
        Self::drag_contact_controls(action);
    }

    /// A drag's hit (`0x4246B0`): the own lane and the hitter's (each the
    /// nearest on its row's element, with the racer's own direction) into
    /// `drag_lanes::contact_lane`, permitted by the own row's element; the
    /// request (lane, 0, 0.151), stamp 0. No target, row or lane leaves the
    /// request as it is.
    fn execute_hit_drag(&mut self, frame: &Frame, action: &mut Action) {
        let hitter = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied();
        let own = self.context.own().copied();
        if let (Some(hitter), Some(own), Some(object)) =
            (hitter, own, action.target.and_then(|id| frame.object(id)))
        {
            let own_lane = self.drag_own_lane(frame);
            let other_lane = self.drag_lane_at(frame, hitter.element, object.position);
            if let (Some(own_lane), Some(other_lane)) = (own_lane, other_lane) {
                let permit = self.drag_permit(frame, Some(own.element));
                let lane = crate::drag_lanes::contact_lane(
                    own_lane,
                    other_lane,
                    self.context.side(&hitter, own_lane),
                    own.lateral(own_lane).abs(),
                    hitter.lateral(own_lane).abs(),
                    own.half_width,
                    hitter.half_width,
                    self.context.gap(&hitter),
                    object.human(),
                    &|a, b| permit.permits(a, b),
                );
                self.request = Request {
                    lane,
                    offset: 0.0,
                    slope: t::AVOID_GAIN_MAX,
                };
                self.stamp = 0;
            }
        }
        let request = self.request;
        action.path = self.plan_request(frame, &request);
        Self::drag_contact_controls(action);
    }

    /// A drag's default (`0x4242D0`): its lane's path, the cap, the third
    /// 2, not automatic, the boost asked. Its own `0x420ED0` for a request
    /// off lanes 2 to 9 is the route context's (`Racer::context_build`).
    fn execute_drag_drive(&mut self, frame: &Frame, action: &mut Action) {
        let request = self.request;
        action.path = self.plan_request(frame, &request);
        action.speed = SPEED_CAP;
        action.second = 0.0;
        action.third = 2.0;
        action.automatic = false;
        action.enabled = true;
        action.catchup = true;
        action.boost = true;
    }

    /// Avoid's execution in a drag (`0x42F330` with goal 2's mode,
    /// `0x42DEC0` to the lane search `0x42BF00`): skipped by the start's
    /// gate only off a group-1 track (`0x42F38C`); lanes out to 3 away, the
    /// lower first when the target's across is positive, each reached by
    /// permitted single steps on the active element (`0x428E70`) and taken
    /// when its plan is clear (`0x428DF0`, the request (lane, 0, 0.151),
    /// stamp 0); a lane off 2 to 5 first takes the nearest at the car
    /// (`0x420ED0`). Then Avoid's controls, and a request lane off 2 to 9
    /// the nearest at the car (`0x42F677`).
    fn execute_avoid_drag(&mut self, frame: &Frame, action: &mut Action) {
        action.enabled = true;
        action.catchup = true;
        let row = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied();
        let at_car = self.route.node.and_then(|node| {
            crate::ai_racer::drag_lane(frame.network, node, self.route.forward, frame.car.position)
        });
        let Some(row) = row.filter(|_| !(frame.s.start_gate && frame.s.track_group != 1)) else {
            let request = self.request;
            action.path = self.plan_request(frame, &request);
            return;
        };
        let lower_first = row.across > 0.0;
        let active = usize::try_from(self.route.collection.ad).ok();
        let permit = self.drag_permit(frame, active);
        let mut trial_path = None;
        let (found, _) = act::lane_search(
            self.request.lane,
            lower_first,
            &|a, b| permit.permits(a, b),
            &mut |lane| {
                let trial = Request {
                    lane,
                    offset: 0.0,
                    slope: t::AVOID_GAIN_MAX,
                };
                let (clear, planned, _) = self.plan_clear(frame, &trial);
                if clear {
                    trial_path = planned;
                }
                clear
            },
            at_car,
        );
        let planned = match found {
            Some(lane) => {
                self.request = Request {
                    lane,
                    offset: 0.0,
                    slope: t::AVOID_GAIN_MAX,
                };
                self.stamp = 0;
                action.path = trial_path;
                true
            }
            None => {
                let mut request = self.request;
                if !(2..=5).contains(&request.lane) {
                    if let Some(lane) = at_car {
                        request = Request {
                            lane,
                            offset: 0.0,
                            slope: t::AVOID_GAIN_MAX,
                        };
                    }
                }
                action.path = self.plan_request(frame, &request);
                if action.path.is_some() {
                    self.request = request;
                }
                false
            }
        };
        let target = frame.object(row.id);
        let own_accel = f(c(frame.me.accel[0]) * c(frame.me.heading[0])
            + c(frame.me.accel[1]) * c(frame.me.heading[1])
            + c(frame.me.accel[2]) * c(frame.me.heading[2])) as f32;
        let controls = act::avoid_controls(
            frame.car.speed(),
            row.relative,
            f(self.context.gap(&row)) as f32,
            action.time,
            own_accel,
            SPEED_CAP,
            frame.modes.drag,
            frame.special(),
            planned,
            target.is_some_and(|o| o.ghost),
            target.is_some_and(|o| o.descriptor == 3),
            action.speed,
        );
        action.speed = controls.target;
        action.boost = controls.boost_call;
        action.second = controls.field1f4;
        action.third = controls.field1f8;
        action.automatic = controls.automatic;
        if !(2..=9).contains(&self.request.lane) {
            if let Some(lane) = at_car {
                self.request = Request {
                    lane,
                    offset: 0.0,
                    slope: t::AVOID_GAIN_MAX,
                };
            }
        }
    }

    /// `0x428FD0`: the request's offset stepped out either side by a tenth
    /// of the road (at least 1 m), the gain raised a twentieth a round to
    /// 0.151, the first clear plan taken; failing all, a forced offset past
    /// a non-participant's car by both widths and 5 m (`0x4293EB`), its
    /// return false.
    fn offset_search(
        &mut self,
        frame: &Frame,
        lower_first: bool,
        check_bounds: bool,
    ) -> (bool, Option<Path>) {
        let request = self.request;
        let (ok, path, initial) = self.plan_clear(frame, &request);
        if ok {
            return (true, path);
        }
        if act::timer_active(self.stamp) && act::age(frame.now, self.stamp) < OFFSET_GRACE {
            return (true, path);
        }
        let Some(own) = self.context.own().copied() else {
            return (false, path);
        };
        let lane = request.lane;
        let (lower, upper) = {
            let elements = &self.route.collection.elements;
            let e = &elements[own.element.min(elements.len() - 1)];
            crate::ai_planner::lane_slot(lane).map_or((0.0, 0.0), |slot| {
                (c(e.bounds[slot][0]), c(e.bounds[slot][1]))
            })
        };
        let step = f(((upper - lower) * c(t::STILL)).max(1.0));
        let original = c(request.offset);
        // What the trials share, once: the path kept, the cars about.
        let row = self.own_row(frame);
        let trials = row.map(|row| {
            let (route, network) = (&self.route, frame.network);
            ai_route::Trials::new(route, network, &row, lane, &frame.plan, &frame.modes)
        });
        let planner = Planner::new(&frame.me);
        let mut others: Vec<Obstacle> =
            Obstacle::among(&planner, &self.context, frame.s.others).collect();
        let mut path_tried = Path::default();
        let mut gain = c(t::DEFAULT_OFFSET);
        while gain <= c(t::AVOID_GAIN_MAX) {
            let mut distance = step;
            loop {
                let mut options = [
                    (original - distance, original - distance > lower),
                    (original + distance, original + distance < upper),
                ];
                if !lower_first {
                    options.reverse();
                }
                if !options.iter().any(|o| o.1) {
                    break;
                }
                for (offset, enabled) in options {
                    if !enabled {
                        continue;
                    }
                    let trial = Request {
                        lane,
                        offset: f(offset) as f32,
                        slope: gain as f32,
                    };
                    let Some(trials) = &trials else {
                        continue;
                    };
                    self.work.paths += 1;
                    trials.plan(&trial, &mut path_tried);
                    if unobstructed(&planner, &mut others, &path_tried.nodes) {
                        self.request = trial;
                        self.stamp = 0;
                        return (true, Some(path_tried));
                    }
                }
                distance = f(distance + step);
            }
            gain = f(gain + c(t::AVOID_GAIN_STEP));
        }
        // The forced side, past a car not in the race only.
        let Some((hit, _)) = initial else {
            return (false, path);
        };
        if frame.participant(hit) {
            return (false, path);
        }
        let Some(hit_row) = self.context.row_of(hit).copied() else {
            return (false, path);
        };
        let elements = &self.route.collection.elements;
        let bounds: Vec<[f32; 2]> = if check_bounds {
            let (from, to) = (own.element, hit_row.element);
            (from..=to)
                .filter_map(|k| elements.get(k))
                .map(|e| {
                    crate::ai_planner::lane_slot(lane).map_or([0.0, 0.0], |slot| e.bounds[slot])
                })
                .collect()
        } else {
            Vec::new()
        };
        let contact = frame.s.contacts.iter().any(|touch| touch.car.is_some());
        let (_, chosen) = act::avoid_fallback(
            own.lateral(lane),
            hit_row.lateral(lane),
            request.offset,
            own.half_width,
            hit_row.half_width,
            &bounds,
            check_bounds,
            contact,
            true,
            false,
        );
        let Some(chosen) = chosen else {
            return (false, path);
        };
        let forced = Request {
            lane,
            offset: chosen.offset,
            slope: t::UNSET_999,
        };
        self.request = forced;
        self.stamp = frame.now;
        let planned = self.plan_request(frame, &forced);
        (false, planned)
    }

    /// Get Unstuck's execution (`0x420940`): reverse (-15 m/s) towards a
    /// point three elements on, on lane 2.
    fn execute_unstuck(&mut self, frame: &Frame, action: &mut Action) {
        action.automatic = false;
        action.catchup = false;
        action.enabled = true;
        action.third = 0.0;
        let Some(node) = self.route.node else {
            action.path = Some(Path::default());
            return;
        };
        let mut path = Path::default();
        if let Some(point) = self.unstuck_target(frame) {
            path.first_flag = frame.special();
            let mut first = path.first_flag;
            if crate::ai_planner::path_append(&mut path.nodes, point, None, false, &mut first) {
                path.meta.push(ai_route::PathMeta {
                    segment: node.0,
                    index: node.1,
                    lane: 2,
                });
            }
            path.first_flag = first;
            if let Some(row) = self.own_row(frame) {
                ai_route::extend_path(
                    &mut path,
                    &self.route.collection,
                    frame.network,
                    &row,
                    &Request {
                        lane: 2,
                        offset: 0.0,
                        slope: UNSTUCK_SLOPE,
                    },
                    1.0,
                    &frame.plan,
                    &frame.modes,
                );
            }
            path.valid = true;
        }
        action.path = Some(path);
        // `0x7836D8`: a racer's controller (kind 3).
        action.speed = act::unstuck_target(3);
    }

    /// `0x402AE0(Q, -1, 1)`: of the car's contacts with cars of the race
    /// that have a row, a human's before any other's; between two of a
    /// kind, the later when the earlier is behind and it ahead, or when its
    /// gap is the smaller. The controller's `virtual84` (a scripted goal's
    /// car, `K+0x6FC`) excludes none in a race.
    fn hit_target(&self, frame: &Frame) -> Option<i32> {
        hit_pick(&self.context, frame.s.contacts, frame.s.others)
    }

    /// I just got hit!'s execution (`0x423E20`). With its car's row: beside
    /// the racer, the request steps to the side away from it, its own
    /// lateral 5 m past the two half widths (the request's offset kept if
    /// already further), at slope 0.25; behind past the two half lengths
    /// less 2.8, the request holds at slope 0.05. Then the speed: off its
    /// road ahead of the hitter, 0.2 s of its hardest braking (`0x40DEE0`);
    /// a human's hit, the human ahead, its speed and the time to its tail
    /// (`0x402940`), behind, no cap, alongside, the automatic speed; any
    /// other, no cap. Drift and Street X, or no car, the automatic speed.
    /// Past 10 s from the go, never under 20 m/s.
    fn execute_hit(&mut self, frame: &Frame, action: &mut Action) {
        action.third = 0.0;
        action.automatic = false;
        action.enabled = true;
        let row = action
            .target
            .and_then(|id| self.context.row_of(id))
            .copied();
        let lane = self.request.lane;
        let step = hit_step(&self.context, row.as_ref(), lane, self.request.offset);
        let (ahead, behind) = (step.ahead, step.behind);
        if lane != -1 {
            self.request.offset = step.offset;
            self.request.slope = step.slope;
        }
        let request = self.request;
        action.path = self.plan_request(frame, &request);

        let (Some(row), Some(target)) = (row, action.target) else {
            action.automatic = true;
            return;
        };
        if frame.special() {
            action.automatic = true;
            return;
        }
        let gap = self.context.gap(&row);
        let leaving = self.route.node.map_or(0, |node| {
            departure(
                frame.network,
                node,
                self.route.forward,
                frame.car,
                false,
                self.target_point,
            )
        });
        if leaving == 1 && gap > 0.0 {
            if let Some(brake) = frame.s.brake {
                action.second = HIT_BRAKE_SECONDS;
                action.speed = brake.brake_speed(frame.car.speed(), HIT_BRAKE_SECONDS);
            } else {
                action.automatic = true;
            }
        } else {
            let human = frame.object(target).is_some_and(Other::human);
            // The racers' controller is never traffic's (descriptor 3),
            // whose own branches (`0x4240F7`) go unbuilt.
            if human && ahead {
                self.follow(frame, &row, action);
            } else if human && !behind {
                action.automatic = true;
            } else {
                action.speed = SPEED_CAP;
                action.second = 0.0;
            }
        }
        if !action.automatic
            && action.speed < HIT_FLOOR
            && frame.s.started.is_some_and(|go| go > HIT_FLOOR_AFTER)
        {
            action.speed = HIT_FLOOR;
        }
    }

    /// `0x402940`: the human ahead's speed, and the time to its tail at the
    /// two cars' closing speed, 10^5 when still, 0.1 at least.
    fn follow(&self, frame: &Frame, row: &Row, action: &mut Action) {
        let own = self.context.own().copied().unwrap_or(*row);
        let speed = frame.object(row.id).map_or(0.0, |o| c(o.speed));
        action.speed = (f(speed - FOLLOW_LESS) as f32).max(0.0);
        let time = if c(row.relative).abs() <= FOLLOW_STILL {
            FOLLOW_NEVER
        } else {
            f((self.context.gap(row) - c(own.half_length) - c(row.half_length)) / c(row.relative))
                as f32
        };
        action.second = if time > FOLLOW_LEAST {
            time
        } else {
            FOLLOW_LEAST
        };
    }

    /// The rollover's execution (`0x424210`): still, then after five
    /// seconds the reset asked once (`0x5EBF60`).
    fn execute_rollover(&mut self, frame: &Frame, action: &mut Action) {
        action.speed = 0.0;
        action.second = 0.0;
        action.third = 0.0;
        action.automatic = false;
        action.enabled = false;
        let (request, asked) = rollover_step(frame.now, action.stamp, action.flag);
        if request {
            self.recovery.ask(ResetCause::Rollover);
        }
        action.flag = asked;
        action.path = None;
    }
}

/// What the controller's full planning ran: whether it planned and why a
/// reset was asked.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thought {
    /// The route context stood (`0x428720`).
    pub context: bool,
    /// The action's type after the stack.
    pub action: i32,
}

impl Racer {
    /// `0x42ABD0`'s full planning for a road race: the route context
    /// (`0x428720`) and its rows, the stack, the execution and the binding
    /// (`0x420810`). Returns what ran.
    pub(crate) fn think(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
        s: &Surroundings,
        lane_speed: f32,
    ) -> Thought {
        let now = i64::from(race.tick);
        let plan_car = car.plan_car();
        let modes = race.modes;
        // `0x425910`: an empty driver path seeded straight along the car.
        let me = self.me(car, s);
        // `0x42AF40`: goal 5's hook (`0x420910` into `0x41E540`, S13): in
        // an outrun, a racer chasing pins the leader's way (`ai_chase`).
        if let (Some(Goal::Chase { target }), 7) = (self.goal, s.race_type) {
            self.chase_hook(world.network, world.roads, car, s, target);
        }
        // `0x42AF45`: the connection cache's cleanup (N57b B16).
        self.cache_cleanup(world.endpoints);
        let ok = self.context_build(world, car, race);
        if !ok {
            // `0x42AF4E`: the goal (`K+0x6FC`) asks a reset through its
            // `virtual1C` (`0x40CA10`, its kind `virtual0C` equal to 3),
            // unless an outrun's; its controls stop. The road goal, Lead
            // and Chase are kind 3 (`0x40CA50`); Park (`0x784968`) and Pace
            // (`0x784BF8`) kind 4 (`0x40CBB0`), so a racer parked past the
            // line, or pacing, is never reset for want of a route. Until
            // 2026-12-10 every goal asked (the racers' sweep: 47 of 58
            // resets came after a racer's own finish, past a sprint
            // route's end).
            if lost_route_resets(self.goal, s.race_type) {
                self.recovery.ask(ResetCause::NoRoute);
            }
            self.context = Context::default();
            self.target_speed = 0.0;
            self.enabled = true;
            return Thought {
                context: false,
                action: self.action.as_ref().map_or(ABSENT, |a| a.kind),
            };
        }
        self.context = context_rows(
            &self.route.collection,
            s.others,
            &me,
            self.request.lane,
            s.looped,
        );
        let frame = Frame {
            network: world.network,
            car,
            plan: plan_car,
            modes,
            street: race.street,
            now,
            tick: race.tick,
            s,
            me,
            tuning: world.tuning,
        };
        // The goal's default: a drag's (`0x426EC0`), else JustDrive.
        let default = if modes.drag { DRAG_DRIVE } else { DRIVE };
        let parked = matches!(self.goal, Some(Goal::Park));
        let mut action = match self.action.take() {
            // The Park goal: Stop driving, whatever ran before it.
            Some(action) if parked && action.kind == STOP => action,
            other if parked => {
                if let Some(old) = &other {
                    self.on_exit(old);
                }
                Action::stop(now)
            }
            None => Action::new(default, 0, -1.0, now),
            Some(mut action) => {
                self.evaluate(&frame, &mut action, lane_speed);
                if action.done() {
                    self.on_exit(&action);
                    self.choose(&frame, ABSENT, -1, lane_speed)
                } else {
                    let candidate = self.choose(&frame, action.kind, action.priority, lane_speed);
                    if candidate.kind != default && preempts(candidate.priority, action.priority) {
                        self.on_exit(&action);
                        candidate
                    } else {
                        action
                    }
                }
            }
        };
        self.execute(&frame, &mut action);
        if let Some(path) = action.path.take() {
            if path.nodes.len() <= 20 {
                self.route.path = path;
                self.bound_now(&frame);
            }
        }
        let kind = action.kind;
        self.action = Some(action);
        // `0x420810`: the controller's `virtual80` before the goal's
        // controls.
        self.speed_request(race, s, car, world.tuning);
        Thought {
            context: true,
            action: kind,
        }
    }

    /// A fast frame's run of an action whose `virtual10` holds (Block's,
    /// `0x570A60`): the route context, the rows, its execution and the
    /// binding (`0x42AD8E` .. `0x42ADC9`).
    pub(crate) fn think_fast(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
        s: &Surroundings,
    ) {
        let me = self.me(car, s);
        if !self.context_build(world, car, race) {
            return;
        }
        self.context = context_rows(
            &self.route.collection,
            s.others,
            &me,
            self.request.lane,
            s.looped,
        );
        let frame = Frame {
            network: world.network,
            car,
            plan: car.plan_car(),
            modes: race.modes,
            street: race.street,
            now: i64::from(race.tick),
            tick: race.tick,
            s,
            me,
            tuning: world.tuning,
        };
        let Some(mut action) = self.action.take() else {
            return;
        };
        self.execute(&frame, &mut action);
        if let Some(path) = action.path.take() {
            if path.nodes.len() <= 20 {
                self.route.path = path;
                self.bound_now(&frame);
            }
        }
        self.action = Some(action);
    }

    /// `0x420810`: a path bound to the driver this frame (its stamp `+0x1E0`
    /// now) drops the steering's derivative sample (`D+0x250` = 4), but for
    /// a drift's or the alternative driver's participant outside a drag
    /// (`tools/research-ai-behaviour/REPORT.md` fix 5). Get Unstuck's exit
    /// (1) keeps its own.
    fn bound_now(&mut self, frame: &Frame) {
        let modes = &frame.modes;
        if self.driver_reset == 0 && (modes.drag || !(modes.drift || modes.alternate)) {
            self.driver_reset = 4;
        }
    }

    /// An action's exit (`virtual0C`): Get Unstuck's resets the steering's
    /// filters to the present errors (`0x40EB60`, the driver's `virtual60`).
    fn on_exit(&mut self, action: &Action) {
        if action.kind == UNSTUCK {
            self.driver_reset = 1;
        }
    }

    /// The racer as one of the cars (its own object).
    fn me(&self, car: &RacerCar, s: &Surroundings) -> Other {
        Other {
            id: s.me,
            descriptor: 2,
            controller: 3,
            participant: true,
            position: car.position,
            velocity: car.velocity,
            heading: [car.heading.cos(), car.heading.sin(), 0.0],
            accel: s.accel,
            signed_speed: car.forward_speed,
            speed: car.speed(),
            route: s.route,
            bounds: Some(Bounds::Box {
                center: [0.0; 3],
                extent: [car.half_length, car.half_width, 0.7],
            }),
            path: self.shared_path(),
            node: self.route.node,
            action: self.action.as_ref().map(|a| a.kind),
            ghost: s.ghost,
            race_over: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lost route asks a reset only of a kind 3 goal (`0x42AF5B`,
    /// `0x40CA10`): the road goal, Lead and Chase; a parked or pacing racer
    /// stays put, and an outrun never resets.
    #[test]
    fn a_lost_route_resets_by_the_goals_kind() {
        assert!(lost_route_resets(None, 1));
        assert!(lost_route_resets(Some(Goal::Lead { target: 1 }), 0));
        assert!(lost_route_resets(Some(Goal::Chase { target: 1 }), 0));
        assert!(!lost_route_resets(Some(Goal::Park), 1));
        let pace = Goal::Pace {
            target: 1,
            param: 10.0,
            offset: 0.0,
        };
        assert!(!lost_route_resets(Some(pace), 0));
        assert!(!lost_route_resets(None, 7));
    }

    /// `0x42D470`, goal 2's order: Get Unstuck (500) over a wall and a hit
    /// together, its closure not run at current 9 or priority 501; a wall
    /// over a hit; Avoid only with neither, at current not 1 and priority
    /// at most 300; else the default (7, 0), never `0x12`. The stack: a
    /// running Avoid (300) kept against a wall (300), a running wall giving
    /// way to Get Unstuck (500), a running hit (400) kept against Avoid.
    #[test]
    fn a_drags_goal_picks_in_order() {
        let unstuck = || Some(Action::unstuck(500, 1.3, 7));
        let avoid = || Some((4, 1.5f32));
        let pick = drag_pick(ABSENT, -1, unstuck, true, Some(3), avoid, 7);
        assert_eq!((pick.kind, pick.priority), (UNSTUCK, 500));
        for (current, priority) in [(UNSTUCK, 0), (ABSENT, 501)] {
            let pick = drag_pick(
                current,
                priority,
                || panic!("Get Unstuck's gate"),
                false,
                None,
                || None,
                7,
            );
            assert_eq!(pick.kind, DRAG_DRIVE);
        }
        let pick = drag_pick(ABSENT, -1, || None, true, Some(3), avoid, 7);
        assert_eq!(
            (pick.kind, pick.priority, pick.target),
            (WALL_DRAG, 300, None)
        );
        let pick = drag_pick(ABSENT, -1, || None, false, Some(3), avoid, 7);
        assert_eq!(
            (pick.kind, pick.priority, pick.target),
            (HIT_DRAG, 400, Some(3))
        );
        let pick = drag_pick(ABSENT, -1, || None, false, None, avoid, 7);
        assert_eq!(
            (pick.kind, pick.priority, pick.target),
            (AVOID, 300, Some(4))
        );
        assert_eq!(pick.time, 1.5);
        assert_eq!(pick.limit, 3.5);
        for (current, priority) in [(AVOID, 0), (ABSENT, 301)] {
            let pick = drag_pick(
                current,
                priority,
                || None,
                false,
                None,
                || panic!("Avoid's gate"),
                7,
            );
            assert_eq!(pick.kind, DRAG_DRIVE);
        }
        let pick = drag_pick(ABSENT, -1, || None, false, None, || None, 7);
        assert_eq!((pick.kind, pick.priority), (DRAG_DRIVE, 0));
        assert!(!preempts(WALL_DRAG_SCORE, 300), "Avoid kept against a wall");
        assert!(
            preempts(500, WALL_DRAG_SCORE),
            "a wall gives way to Get Unstuck"
        );
        assert!(!preempts(300, HIT_DRAG_SCORE), "a hit kept against Avoid");
    }

    /// The drag hit's target (`0x403410`, `0x402AE0`): of two racers'
    /// contacts at or past 8.3333 the pick's, not the harder; one ulp under
    /// starts none; the completion (`0x41CC90`) picks among every contact.
    #[test]
    fn a_drags_hit_takes_the_picks_target() {
        let collection = straight_collection();
        let me = car(1, 20.0, 20.0, 2);
        let objects = vec![car(2, 25.0, 15.0, 2), me.clone(), car(3, 15.0, 15.0, 2)];
        let context = context_rows(&collection, &objects, &me, 0, None);
        let touch = |id: i32, severity: f32| Touching {
            severity,
            start: 0,
            last: 0,
            point: [0.0; 3],
            car: Some((id, 0.0)),
            wall: false,
        };
        let strong = |contacts: &[Touching]| -> Vec<Touching> {
            contacts
                .iter()
                .filter(|t| t.severity >= HIT_DRAG_SEVERITY)
                .cloned()
                .collect()
        };
        let both = [touch(2, 30.0), touch(3, 9.0)];
        let picked = hit_pick(&context, &strong(&both), &objects);
        assert_eq!(picked, Some(3), "the pick by place, not the harder");
        let below = f32::from_bits(HIT_DRAG_SEVERITY.to_bits() - 1);
        assert_eq!(
            hit_pick(&context, &strong(&[touch(2, below)]), &objects),
            None
        );
        assert_eq!(
            hit_pick(&context, &strong(&[touch(2, HIT_DRAG_SEVERITY)]), &objects),
            Some(2)
        );
        assert_eq!(hit_pick(&context, &[touch(2, 0.1)], &objects), Some(2));
        assert_eq!(hit_pick(&context, &[], &objects), None);
    }

    /// A racer's traffic contacts (item 200): `0x402AE0(Q, -1, 1)` keeps
    /// only a car with a race entry (`0x402B8D..0x402BA5`, `0x60BEA0`), so
    /// a traffic car's touch under its own id, a row and all, is no hit,
    /// and a racer's beside it is picked; Get Unstuck classes every record
    /// by its point alike (`0x40E7C0`, `0x402A40`), traffic's as a racer's.
    #[test]
    fn a_traffic_touch_is_no_hit_but_counts_for_get_unstuck() {
        let collection = straight_collection();
        let me = car(1, 20.0, 20.0, 2);
        let id = crate::car_contact::other_id(crate::car_contact::TRAFFIC_PAIR_KEY + 3);
        assert_eq!(id, 103);
        let objects = vec![car(2, 19.0, 15.0, 2), me.clone(), car(id, 24.0, 10.0, 3)];
        let context = context_rows(&collection, &objects, &me, 0, None);
        assert!(context.row_of(id).is_some(), "{context:?}");
        let touch = |id: i32| Touching {
            severity: 0.0,
            start: 0,
            last: 0,
            point: [0.0; 3],
            car: Some((id, 0.0)),
            wall: false,
        };
        assert_eq!(hit_pick(&context, &[touch(id)], &objects), None);
        assert_eq!(
            hit_pick(&context, &[touch(id), touch(2)], &objects),
            Some(2)
        );
        let racer = racer_car(10.0);
        let at = |id: i32| Touching {
            start: 1_000,
            last: 3_000,
            point: [2.0, 1.0, 0.0],
            car: Some((id, 5.0)),
            severity: 4.0,
            wall: false,
        };
        assert_eq!(
            touches(&racer, &[at(id)], 4_000),
            touches(&racer, &[at(2)], 4_000)
        );
        assert_eq!(touches(&racer, &[at(id)], 4_000).len(), 1);
    }

    #[test]
    fn the_stacks_state_takes_the_last_true() {
        assert_eq!(state(false, false, false), 0);
        assert_eq!(state(false, false, true), 3);
        assert_eq!(state(false, true, true), 2);
        assert_eq!(state(true, true, true), 1);
        // `0x401990`: a timeout counts only with the timer on.
        let mut drive = Action::drive(100);
        drive.state = 3;
        assert!(!drive.done());
        let mut pass = Action::pass(100, 2, 100);
        pass.state = 3;
        assert!(pass.done());
        // `0x402360`: equal priority never preempts.
        assert!(!preempts(300, 300));
        assert!(preempts(301, 300));
    }

    /// I just got hit! (`0x402AE0`, `0x423E20`, `0x40DEE0`): a human's
    /// touch is picked over a racer's; the racer steps 5 m clear past the
    /// hitter's side, or holds behind it; the brake is the grip's mean on
    /// the weight and the aero by speed over 0.2 s.
    #[test]
    fn a_hit_steps_aside_from_the_hitter() {
        let collection = straight_collection();
        let me = car(1, 20.0, 20.0, 2);
        let objects = vec![car(0, 21.0, 25.0, 1), me.clone(), car(2, 19.0, 15.0, 2)];
        let context = context_rows(&collection, &objects, &me, 0, None);
        let touch = |id: i32| Touching {
            severity: 0.0,
            start: 0,
            last: 0,
            point: [0.0; 3],
            car: Some((id, 0.0)),
            wall: false,
        };
        assert_eq!(hit_pick(&context, &[touch(2), touch(0)], &objects), Some(0));
        assert_eq!(hit_pick(&context, &[touch(2)], &objects), Some(2));
        assert_eq!(hit_pick(&context, &[], &objects), None);
        // Traffic is no participant.
        let traffic = vec![car(3, 21.0, 25.0, 3), me.clone()];
        let rows = context_rows(&collection, &traffic, &me, 0, None);
        assert_eq!(hit_pick(&rows, &[touch(3)], &traffic), None);

        // Alongside on the same line: away to the positive side, 5 m past
        // the two half widths; a request already further stays.
        let row = *context.row_of(2).unwrap();
        let own = *context.own().unwrap();
        let step = hit_step(&context, Some(&row), 0, 0.0);
        assert!(
            !step.ahead && !step.behind && step.slope == 0.25,
            "{step:?}"
        );
        let room = row.lat0 + row.half_width + own.half_width + 5.0;
        let room_left = row.lat0 - row.half_width - own.half_width - 5.0;
        assert!(
            (step.offset - room).abs() < 1e-4 || (step.offset - room_left).abs() < 1e-4,
            "{step:?}"
        );
        let far = hit_step(&context, Some(&row), 0, step.offset * 3.0);
        assert!((far.offset - step.offset * 3.0).abs() < 1e-4);
        // Well behind: the request held at 0.05.
        let mut behind = row;
        behind.coord -= 30.0;
        let mut rows = context.clone();
        rows.rows
            .iter_mut()
            .filter(|r| r.id == 2)
            .for_each(|r| *r = behind);
        let held = hit_step(&rows, Some(&behind), 0, 1.5);
        assert!(held.behind && held.offset == 1.5 && held.slope == HIT_HOLD_SLOPE);
        assert_eq!(hit_step(&context, None, 0, 1.5).offset, 0.0);

        let terms = BrakeTerms {
            grip: [1.0, 1.2],
            aero: [0.1, 0.2],
            mass: 1200.0,
        };
        let want = 30.0 - (1.1 * (9.8 * 1200.0 + 0.3 * 30.0 * 0.5) / 1200.0) * 0.2;
        assert!((f64::from(terms.brake_speed(30.0, 0.2)) - want).abs() < 1e-4);
    }

    /// Goal 9 (`S13_GOALS.md`): Drive at offset's band, close inside 30 m
    /// and lost past 50; its speed the target's within 2 m, 2 m/s either
    /// way past it, a racer at 60 mph at least; the pace's cap the player's
    /// speed on the curve, never under its floors.
    #[test]
    fn the_pace_holds_beside_the_player() {
        assert!(offset_close(false, 29.999) && !offset_close(false, 30.0));
        assert!(offset_close(true, 50.0) && !offset_close(true, 50.001));
        assert_eq!(offset_speed(1.9, 30.0, true), 30.0);
        assert_eq!(offset_speed(2.0, 30.0, true), 28.0);
        assert_eq!(offset_speed(-2.0, 30.0, true), 32.0);
        assert_eq!(offset_speed(5.0, 10.0, true), PACE_RACER_LEAST);
        assert_eq!(offset_speed(5.0, 1.0, false), 0.0);
        assert!((pace_cap(true, 0.0, 40.0) - 44.0).abs() < 1e-4);
        assert!((pace_cap(true, 35.0, 40.0) - 36.0).abs() < 1e-4);
        assert_eq!(pace_cap(true, 50.0, 20.0), PACE_RACER_LEAST);
        assert_eq!(pace_cap(true, 120.0, 20.0), PACE_RACER_FAR_FLOOR);
        assert_eq!(pace_cap(false, 120.0, 20.0), PACE_FLOOR);
        let pace = Action::drive_at_offset(1, 10.0, 5.0, 0);
        assert_eq!(
            (pace.kind, pace.priority, pace.timed),
            (DRIVE_OFFSET, 0, false)
        );
    }

    /// Stop driving (`0x427060`), the Park goal's one action: type 0x10,
    /// priority 600, no end.
    #[test]
    fn stop_driving_never_ends() {
        let stop = Action::stop(0x10);
        assert_eq!((stop.kind, stop.priority, stop.timed), (STOP, 600, false));
        assert!(!stop.timed_out(0x10 + 4_000_000));
    }

    #[test]
    fn the_common_timeout_is_strictly_past() {
        let pass = Action::pass(100, 2, 0x10);
        // 5 s is 20,000 ticks; the tick's f32 is a hair over 1/4000.
        assert!(!pass.timed_out(0x10 + 19_999));
        assert!(pass.timed_out(0x10 + 20_000));
        let drive = Action::drive(0x10);
        assert!(!drive.timed_out(0x10 + 400_000));
    }

    /// A straight road along +x, an element every 10 m, 5 m each side.
    fn straight_collection() -> Collection {
        let node = |x: f32| crate::ai_planner::Node {
            xy: [x, 0.0],
            coord: 0.0,
            flags: 0,
            length: 10 * 256,
            height: 0,
            widths: [5 * 256, 5 * 256],
            direction: [32767, 0],
            connections: [0xFFFF, 0xFFFF],
            slopes: [0, 0],
            lanes: [0; 10],
            speeds: [30; 10],
        };
        let elements = (0..12)
            .map(|k| {
                let x = 10.0 * k as f32;
                let mut e =
                    crate::ai_collection::Element::new(node(x), x, 0.0, false, 1, k, [0.0; 5], 0);
                e.previous = Some(node((x - 10.0).max(0.0)));
                e.bounds = [[-5.0, 5.0]; 5];
                e
            })
            .collect();
        Collection {
            elements,
            ad: 0,
            ae: 0,
            special_coord: 0.0,
            records: Vec::new(),
        }
    }

    fn car(id: i32, x: f32, speed: f32, descriptor: i32) -> Other {
        Other {
            id,
            descriptor,
            controller: if descriptor == 3 { 4 } else { 3 },
            participant: descriptor != 3,
            position: [x, 0.0, 0.0],
            velocity: [speed, 0.0, 0.0],
            heading: [1.0, 0.0, 0.0],
            signed_speed: speed,
            speed,
            bounds: Some(Bounds::Box {
                center: [0.0; 3],
                extent: [2.2, 0.9, 0.7],
            }),
            ..Other::default()
        }
    }

    /// `0x6148E0`'s rows on a straight road: the cars ahead first by their
    /// gap, the racer's own row active, those behind last; the coordinate
    /// and the relative speed along the road its row's.
    #[test]
    fn the_rows_sort_ahead_first_and_find_the_racer() {
        let collection = straight_collection();
        let me = car(1, 20.0, 20.0, 2);
        let objects = vec![
            car(0, 10.0, 25.0, 1),
            me.clone(),
            car(2, 50.0, 15.0, 2),
            car(3, 40.0, 18.0, 2),
            car(4, 900.0, 0.0, 2),
        ];
        let context = context_rows(&collection, &objects, &me, 0, None);
        let ids: Vec<i32> = context.rows.iter().map(|row| row.id).collect();
        // 900 m off is past the radius (`max(125, 3 x 20)`) and not closing.
        assert_eq!(ids, [2, 3, 1, 0]);
        assert_eq!(context.active, Some(2));
        let own = context.own().unwrap();
        assert!((own.coord - 20.0).abs() < 1e-3, "{own:?}");
        let ahead = context.row_of(2).unwrap();
        assert!((context.gap(ahead) - 30.0).abs() < 1e-3);
        assert!((ahead.relative + 5.0).abs() < 1e-3, "{ahead:?}");
        // The racer's own car is always among the objects.
        let alone = context_rows(&collection, &[], &me, 0, None);
        assert_eq!(alone.rows.len(), 1);
        assert_eq!(alone.active, Some(0));
        // A car whose race is over has no row (`0x614B14`); the racer's own
        // race over still counts its own (`0x614B04`).
        let over = Other {
            race_over: true,
            ..car(2, 50.0, 15.0, 2)
        };
        let objects = vec![me.clone(), over, car(3, 40.0, 18.0, 2)];
        let ids: Vec<i32> = context_rows(&collection, &objects, &me, 0, None)
            .rows
            .iter()
            .map(|row| row.id)
            .collect();
        assert!(!ids.contains(&2) && ids.contains(&3) && ids.contains(&1));
        let mine = Other {
            race_over: true,
            ..me.clone()
        };
        let own = context_rows(&collection, &[mine.clone()], &mine, 0, None);
        assert_eq!(own.rows.len(), 1);
    }

    /// `0x428CE0` over the rows: a slow traffic car on the racer's path 30 m
    /// on, the racer at 20 m/s, is hit inside the 3 s horizon (its path the
    /// inertial prediction, `0x425A40`); the same car beside the road is
    /// not; a car wholly behind is not eligible (`0x403820`). A car standing
    /// still has no predicted path (its points all on it, `0x404CD0`'s first
    /// gate), so it is no obstruction.
    #[test]
    fn a_slow_car_ahead_obstructs_the_path() {
        let collection = straight_collection();
        let me = car(1, 20.0, 20.0, 2);
        let path: Vec<[f32; 3]> = (3..12).map(|k| [10.0 * k as f32, 0.0, 0.0]).collect();
        let still = car(100, 50.0, 0.0, 3);
        let objects = vec![me.clone(), still];
        let context = context_rows(&collection, &objects, &me, 0, None);
        assert_eq!(
            first_obstruction(&context, &objects, &me, &path, HORIZON),
            None
        );
        let stopped = car(100, 50.0, 5.0, 3);
        let objects = vec![me.clone(), stopped.clone()];
        let context = context_rows(&collection, &objects, &me, 0, None);
        let hit = first_obstruction(&context, &objects, &me, &path, HORIZON);
        let (id, time) = hit.expect("the stopped car");
        assert_eq!(id, 100);
        // 25.6 m between the boxes closing at 15 m/s, its path begun a
        // metre on (`0x404CD0`).
        assert!(time > 1.5 && time < 1.8, "{time}");
        assert!(!clear_of(hit, HORIZON));
        let mut aside = stopped.clone();
        aside.position = [50.0, 4.5, 0.0];
        let objects = vec![me.clone(), aside];
        let context = context_rows(&collection, &objects, &me, 0, None);
        assert_eq!(
            first_obstruction(&context, &objects, &me, &path, HORIZON),
            None
        );
        let behind = car(100, 5.0, 0.0, 3);
        let objects = vec![me.clone(), behind];
        let context = context_rows(&collection, &objects, &me, 0, None);
        assert_eq!(
            first_obstruction(&context, &objects, &me, &path, HORIZON),
            None
        );
        // No path, or one past 20 points, is not tested.
        assert_eq!(
            first_obstruction(&context, &objects, &me, &[], HORIZON),
            None
        );
    }

    /// The player's tracker (N87 c, `player_tracker`): a racer at 26 m/s
    /// 30 m behind the player's car at 12 m/s on a straight. With the
    /// player's path empty, as the port had it, the racer predicts no
    /// collision with it (`0x4275E0` steps both cars along their paths); with
    /// the tracker's path along the road (`0x41E860`) the player is the first
    /// obstruction inside the 3 s horizon, and the road goal's choice
    /// (`0x42D0F0`) is Avoid Avoidable on it.
    #[test]
    fn a_racer_avoids_a_slower_player_on_the_trackers_path() {
        let collection = straight_collection();
        let me = car(1, 20.0, 26.0, 2);
        let mut player = car(0, 50.0, 12.0, 1);
        player.controller = 1;
        let path: Vec<[f32; 3]> = (3..12).map(|k| [10.0 * k as f32, 0.0, 0.0]).collect();
        let objects = vec![me.clone(), player.clone()];
        let context = context_rows(&collection, &objects, &me, 0, None);
        assert!(context.row_of(0).is_some());
        assert_eq!(
            first_obstruction(&context, &objects, &me, &path, HORIZON),
            None
        );
        // The player's path as its tracker draws it at 12 m/s: one point an
        // element along the road from the car's element, at its lateral.
        let mut road = collection.clone();
        road.ad = 5;
        let mut tracked = Path::default();
        crate::player_tracker::along_road(
            &mut tracked,
            &road,
            0,
            0.0,
            0.0,
            0.0,
            &crate::ai_planner::PathCar {
                position: player.position,
                velocity: [12.0, 0.0],
                body: [1.0, 0.0],
                speed: 12.0,
            },
        );
        assert_eq!(tracked.nodes.first().map(|p| p[0]), Some(60.0));
        player.path = tracked.nodes.into();
        let objects = vec![me.clone(), player.clone()];
        let context = context_rows(&collection, &objects, &me, 0, None);
        let (id, time) =
            first_obstruction(&context, &objects, &me, &path, HORIZON).expect("the player");
        assert_eq!(id, 0);
        assert!(time > 0.0 && time < HORIZON, "{time}");
        let Some(tuning) = tuning() else {
            return;
        };
        // The racer's own path, each point on its element.
        let planned = Path {
            meta: (3..12)
                .map(|k| ai_route::PathMeta {
                    segment: 1,
                    index: k,
                    lane: 0,
                })
                .collect(),
            nodes: path,
            ..Path::default()
        };
        let rcar = RacerCar {
            position: me.position,
            ..racer_car(26.0)
        };
        let s = Surroundings {
            others: &objects,
            me: 1,
            position: rcar.position,
            up: [0.0, 0.0, 1.0],
            wheels: 4,
            race_type: 1,
            started: Some(30.0),
            ..Surroundings::default()
        };
        let network = Network::new();
        let now = 30 * 4000;
        let frame = Frame {
            network: &network,
            car: &rcar,
            plan: rcar.plan_car(),
            modes: RaceModes::default(),
            street: false,
            now,
            tick: now as u32,
            s: &s,
            me: me.clone(),
            tuning: &tuning,
        };
        let mut racer = Racer::new(9, 1.0, 0x1234_5678);
        racer.context = context;
        racer.route.collection = collection.clone();
        racer.route.path = planned.clone();
        let action = racer.choose(&frame, ABSENT, -1, 30.0);
        assert_eq!((action.kind, action.target), (AVOID, Some(0)));
        // The start gate (`0x5EEFF0`) holds Avoid's search but on a group-1
        // track (`0x42F38C`): there it steers off the plain request at once.
        for (group, searched) in [(1u8, true), (2, false)] {
            let s = Surroundings {
                start_gate: true,
                track_group: group,
                ..s
            };
            let frame = Frame {
                s: &s,
                me: frame.me.clone(),
                ..frame
            };
            let mut gated = racer.clone();
            let mut taken = action.clone();
            gated.execute_avoid(&frame, &mut taken);
            // The search's controls set (`0x42F330`), or the plain request
            // planned and the controls left.
            let controlled = (taken.speed, taken.second, taken.third, taken.automatic)
                != (action.speed, action.second, action.third, action.automatic);
            assert_eq!(controlled, searched, "group {group}");
        }
        // The player's path empty: no Avoid (Block or Pass may take it).
        let mut pathless = player.clone();
        pathless.path = Default::default();
        let objects = vec![me.clone(), pathless];
        let s = Surroundings {
            others: &objects,
            ..s
        };
        let frame = Frame { s: &s, ..frame };
        let mut racer = Racer::new(9, 1.0, 0x1234_5678);
        racer.context = context_rows(&collection, &objects, &me, 0, None);
        racer.route.collection = collection;
        racer.route.path = planned;
        assert_ne!(racer.choose(&frame, ABSENT, -1, 30.0).kind, AVOID);
    }

    /// JustDrive (`0x42B340`) takes the racer back to its lane's line from
    /// the lateral a pass or a hit left it asking for: lane 0, 0 m off it, at
    /// 0.05 m a metre (0.2 on Street X), once that way is clear for 3 s. With
    /// a slow traffic car on the line ahead, it keeps the lateral it has.
    #[test]
    fn just_drive_returns_to_the_line_when_it_is_clear() {
        let Some(tuning) = tuning() else {
            return;
        };
        let collection = straight_collection();
        let me = car(1, 20.0, 26.0, 2);
        let rcar = RacerCar {
            position: me.position,
            ..racer_car(26.0)
        };
        let network = Network::new();
        let now = 30 * 4000;
        let aside = Request {
            lane: 0,
            offset: 3.0,
            slope: 0.25,
        };
        let line = |slope| Request {
            lane: 0,
            offset: 0.0,
            slope,
        };
        for (blocked, street, wanted) in [
            (false, false, line(0.05)),
            (false, true, line(0.2)),
            (true, false, aside),
        ] {
            let mut objects = vec![me.clone()];
            if blocked {
                objects.push(car(100, 50.0, 5.0, 3));
            }
            let s = Surroundings {
                others: &objects,
                me: 1,
                position: rcar.position,
                up: [0.0, 0.0, 1.0],
                wheels: 4,
                race_type: 1,
                started: Some(30.0),
                ..Surroundings::default()
            };
            let frame = Frame {
                network: &network,
                car: &rcar,
                plan: rcar.plan_car(),
                modes: RaceModes::default(),
                street,
                now,
                tick: now as u32,
                s: &s,
                me: me.clone(),
                tuning: &tuning,
            };
            let mut racer = Racer::new(9, 1.0, 0x1234_5678);
            racer.context = context_rows(&collection, &objects, &me, 0, None);
            racer.route.collection = collection.clone();
            racer.request = aside;
            let mut action = Action::drive(now);
            racer.execute_drive(&frame, &mut action);
            assert_eq!(racer.request, wanted, "blocked {blocked} street {street}");
            assert!(action.path.is_some_and(|path| !path.nodes.is_empty()));
        }
    }

    fn tuning() -> Option<crate::ai_pace::AiTuning> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        crate::ai_pace::AiTuning::from_globalb(&globalb)
    }

    fn race_at(tick: u32) -> RaceView {
        RaceView {
            tick,
            dt: 1.0 / 60.0,
            frame: 0,
            slot: 1,
            cars: 2,
            stage: 4,
            race_route: true,
            modes: RaceModes::default(),
            street: false,
            countdown: -(tick as f32 / 4000.0),
            track: 0,
            backward: false,
            start_gate: false,
            track_gate: -1.0,
        }
    }

    fn racer_car(speed: f32) -> RacerCar {
        RacerCar {
            position: [0.0; 3],
            velocity: [speed, 0.0, 0.0],
            heading: 0.0,
            forward_speed: speed,
            half_width: 0.9,
            half_length: 2.2,
            front_contact: true,
            wheel_contact: true,
            slips: [(0.0, 0.0); 4],
            slip_angle: 0.0,
            coord: 0.0,
            model_flag: false,
            mover: 3,
            participant: false,
        }
    }

    /// `0x40DF50` for a car standing across a road 10 m wide on its first
    /// side (`+0x14`) and 3 m on its second (`+0x16`): 2 m ahead of it is
    /// off the road past the one or the other by where it stands, whichever
    /// way its race runs. At speed the lateral is on the racer's own way
    /// and the widths change sides with it. The codes are the original's
    /// own for these cars.
    #[test]
    fn a_standing_car_leaves_its_road_at_the_roads_own_widths() {
        let node = |x: f32| crate::ai_planner::Node {
            xy: [x, 0.0],
            coord: 0.0,
            flags: 0,
            length: 10 * 256,
            height: 0,
            widths: [10 * 256, 3 * 256],
            direction: [32767, 0],
            connections: [0xFFFF, 0xFFFF],
            slopes: [0, 0],
            lanes: [0; 10],
            speeds: [30; 10],
        };
        let network: Network = [(
            0,
            crate::ai_collection::Segment {
                nodes: vec![node(-10.0), node(0.0)],
                connections: Default::default(),
                availability: vec![1; 2],
                flags: 0,
            },
        )]
        .into_iter()
        .collect();
        let leaves = |forward: bool, up: bool, y: f32, speed: f32| {
            let way = if up { 1.0 } else { -1.0 };
            let car = RacerCar {
                position: [0.0, y, 0.0],
                velocity: [0.0, speed * way, 0.0],
                heading: way * std::f32::consts::FRAC_PI_2,
                ..racer_car(speed)
            };
            departure(&network, (0, 1), forward, &car, false, [0.0; 3]) == 1
        };
        for forward in [true, false] {
            for (up, y, off) in [
                (true, 9.0, true),
                (true, 7.0, false),
                (true, 2.0, false),
                (false, 0.0, false),
                (false, -2.0, true),
                (false, -7.0, true),
            ] {
                assert_eq!(leaves(forward, up, y, 0.0), off, "{forward} {up} {y}");
            }
        }
        for (forward, up, y, off) in [
            (true, true, 9.0, false),
            (true, true, 11.0, true),
            (true, false, -2.0, true),
            (false, true, 2.0, true),
            (false, false, -2.0, false),
            (false, false, -11.0, true),
        ] {
            assert_eq!(leaves(forward, up, y, 10.0), off, "{forward} {up} {y}");
        }
    }

    /// The race's speed request (`0x4172D0`, N57b B02): with the option on
    /// and a reference human 300 m ahead, past the warm-up, the gap's pace
    /// and the catch-up's factor (`0x4084A0`, `0x4174C5`) into `+0x770` and
    /// `+0x468`, as `ai_pace` computes them; held for 0.3 s; off, both 1; a
    /// drag's 1; free roam's 0.75.
    #[test]
    fn the_speed_request_follows_the_reference_human() {
        let Some(tuning) = tuning() else {
            return;
        };
        let skill = 5;
        let row = &tuning.rows[skill as usize];
        let warmup = f64::from(row.warmup());
        let tick = ((warmup + 10.0) * 4000.0) as u32;
        let human = HumanReference {
            progress: 0.5,
            place: 1,
            speed: 40.0,
            scale: 1.0,
            value: 1.0,
        };
        let catchup = CatchUp {
            enabled: true,
            laps: 2,
            sprint: false,
            traffic: 1,
            length: 3000.0,
            progress: 0.4,
            place: 2,
            human: Some(human),
        };
        let s = Surroundings {
            race_type: 1,
            started: Some(warmup + 10.0),
            catchup,
            ..Surroundings::default()
        };
        let car = racer_car(35.0);
        let mut racer = Racer::new(skill, 1.0, 0x1234);
        racer.speed_request(&race_at(tick), &s, &car, &tuning);
        let gap = crate::ai_pace::gap_pace(
            &tuning,
            &crate::ai_pace::PaceInput {
                gap: f32w((0.4f64 - 0.5) * 3000.0) as f32,
                skill,
                sprint: false,
                laps: 2,
                traffic: 1,
                street: false,
                outrun: false,
                self_rank: 2,
                human_rank: 1,
                self_speed: 35.0,
                human_speed: 40.0,
                enabled: true,
            },
        );
        let (pace, car468) = crate::ai_pace::finish(
            &tuning,
            &crate::ai_pace::FinishInput {
                pace: (1.0 + f64::from(gap.pace) + f64::from(gap.placement)) as f32,
                skill,
                reference_rank: 1,
                reference_scale: 1.0,
                progress: 0.4,
                laps: 2,
                street: false,
                enabled: true,
                action: true,
                reference: true,
            },
        );
        // The product takes the gap pace (`0x41766F`), whose last bit the
        // racer's own gap may round otherwise.
        assert!((racer.pace - pace).abs() < 1e-6, "{} {pace}", racer.pace);
        assert!(
            (racer.car468 - car468).abs() < 1e-6,
            "{} {car468}",
            racer.car468
        );
        assert!(racer.pace != 1.0, "{pace}");
        // Held until 0.3 s has strictly passed; then the progress's fade
        // (`+0x504`: past two thirds of the laps) takes it toward 1.
        let mut ahead = s;
        ahead.catchup.progress = 1.8;
        racer.speed_request(&race_at(tick + 1000), &ahead, &car, &tuning);
        assert!(
            (racer.pace - pace).abs() < 1e-6,
            "held: {} {pace}",
            racer.pace
        );
        racer.speed_request(&race_at(tick + 1300), &ahead, &car, &tuning);
        assert!(
            (racer.pace - pace).abs() > 1e-6,
            "faded: {} {pace}",
            racer.pace
        );
        // The option off: the gap's pace none, the factor none, the fade on
        // nothing: 1.
        let mut off = s;
        off.catchup.enabled = false;
        let mut racer = Racer::new(skill, 1.0, 0x1234);
        racer.speed_request(&race_at(tick), &off, &car, &tuning);
        assert_eq!((racer.pace, racer.car468), (1.0, 1.0));
        // In the warm-up no reference is taken.
        let mut early = s;
        early.started = Some(warmup * 0.5);
        let mut racer = Racer::new(skill, 1.0, 0x1234);
        racer.speed_request(&race_at(tick), &early, &car, &tuning);
        assert_eq!((racer.pace, racer.car468), (1.0, 1.0));
        // A drag's racer, and free roam.
        let mut drag = race_at(tick);
        drag.modes.drag = true;
        let mut racer = Racer::new(skill, 1.0, 0x1234);
        racer.speed_request(&drag, &s, &car, &tuning);
        assert_eq!(racer.pace, 1.0);
        let roam = Surroundings { race_type: 0, ..s };
        racer.speed_request(&race_at(tick), &roam, &car, &tuning);
        assert_eq!((racer.pace, racer.car468), (FREE_ROAM_PACE, 1.0));
    }

    /// `0x42C2E3..0x42C44D`: a race's racer making no progress (ten samples
    /// 1.5 s apart, `0x7834A4`, their mean under 0.2 m/s, `0x7834A0`) asks
    /// its reset at the tenth, 15 s on, with the human 50 m off or more
    /// (`0x783514`); at 49 m, at 0.2 m/s, in free roam (race type 0) or an
    /// outrun (7), off a race route (`0x88F2BE`) or in its ghost it does
    /// not. The cause carries the mean and the distance.
    #[test]
    fn a_racer_without_progress_fifteen_seconds_asks_its_reset() {
        let run = |route: bool, race_type: i32, speed: f32, human: f32, ghost: bool| {
            let humans = [[human, 0.0, 0.0]];
            let s = Surroundings {
                race_type,
                progress_speed: Some(speed),
                humans: &humans,
                ghost,
                ..Surroundings::default()
            };
            let mut racer = Racer::new(9, 1.0, 0x1234_5678);
            racer.action = Some(Action::new(DRIVE, 0, -1.0, 0));
            let mut asked = None;
            for frame in 0..(20 * 60u32) {
                let mut race = race_at(frame * 4000 / 60);
                race.race_route = route;
                racer.recovery_windows(&race, &s);
                if racer.recovery.request && asked.is_none() {
                    asked = Some((frame as f32 / 60.0, racer.recovery.cause));
                }
            }
            asked
        };
        let (at, cause) = run(true, 1, 0.1, 60.0, false).expect("asked");
        assert!((15.0..15.3).contains(&at), "{at}");
        assert!(
            matches!(cause, Some(ResetCause::SlowProgress { mean, human })
                if (mean - 0.1).abs() < 1.0e-6 && human == 60.0),
            "{cause:?}"
        );
        assert!(run(true, 1, 0.1, 50.0, false).is_some());
        assert!(run(true, 1, 0.1, 49.0, false).is_none());
        assert!(run(true, 1, 0.2, 60.0, false).is_none());
        assert!(run(true, 0, 0.1, 60.0, false).is_none());
        assert!(run(true, 7, 0.1, 60.0, false).is_none());
        assert!(run(false, 1, 0.1, 60.0, false).is_none());
        assert!(run(true, 1, 0.1, 60.0, true).is_none());
    }

    /// The first cause asked in a frame is the one the car's update
    /// consumes; a bare request reads as asked.
    #[test]
    fn a_resets_first_cause_is_kept() {
        let mut recovery = Recovery::default();
        assert_eq!(recovery.take(), None);
        recovery.ask(ResetCause::Rollover);
        recovery.ask(ResetCause::NoRoute);
        assert_eq!(recovery.take(), Some(ResetCause::Rollover));
        assert_eq!(recovery.take(), None);
        recovery.request = true;
        assert_eq!(recovery.take(), Some(ResetCause::Asked));
    }

    #[test]
    fn upright_is_strictly_past_the_cosine() {
        assert!(upright([0.0, 0.0, 1.0]));
        assert!(!upright([0.0, 0.0, -1.0]));
        assert!(!upright([0.0, 0.0, 0.0]));
        assert!(upright([1.0, 0.0, 1.0]));
        assert!(!upright([1.0, 0.0, 0.99]));
    }
}
