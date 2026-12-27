//! The career's outruns (item 160's S13; R5 in
//! `tools/research-races/RACES.md` "R5 outrun and random encounters" and
//! the sections after it, with `r5_encounter_vectors.json`,
//! `r5_outrun_vectors.json` and `r5_encounter_join_vectors.json`).
//!
//! **The original's**: career free roam (`0x5404A0`) builds three ambient
//! racers (ids 100 to 102, `0x53F000`) that the RandomEncounterManager
//! (`0x42EDF0`) places ahead of the player, paces beside it and offers as an
//! outrun:
//! - **Readiness** (`0x513D30`, `0x513DB0`, the container at the career
//!   root's `+0x4230`, `0x85EF70`): in free roam the cooldown runs down;
//!   past stage 5 always ready, else no task running (`0x85B948`), the
//!   cooldown under 0, the stage's outruns won under its cap (`+0x40`, -1
//!   none) and not stage 0 with either first-night byte set. Ready from
//!   status 0 makes it 1. The cooldown is 30 s from the career's reset
//!   (`0x532830`, a new career or a profile loaded, [`CAREER_COOLDOWN`]),
//!   0 again at an encounter's clear (`0x500CA0`), and never saved.
//! - **The manager** ([`step`]): 0 resets and polls; 1 polls the career
//!   (`0x500CB0`: status 1, not the career's stage 0 with `0x86347E`) and
//!   goes to 3; 3 probes, spawns ([`spawn`]), offers ([`candidates`]),
//!   paces ([`pace`]) and recycles; 4 runs the race's goals; 5 retires
//!   the cars and, none left, clears the encounter and starts again.
//! - **The offer** (`0x40C030`, `0x500D20`): the first car, three passes
//!   over the three, ahead of the player's way within 0 to 30 m (-10 to 40
//!   when it was the last offered), 5 m in height, at 30 mph or more,
//!   within 10 mph of the player's (15) and 10 degrees of its way (20);
//!   status 2 with a car that `0x513E00` lets through (the poll's stage-0
//!   rule and no task running), 3 without. Engaging (`0x602E09`, the engage
//!   button with no race prompt taken) needs status 2.
//! - **The race** (kind 7, `0x607180`): the challenged car and the player
//!   race; every other ambient car is finished with result 7. A car falls
//!   out when its gap behind the leader passes 300 (304.9 in the other
//!   units, [`loss_gap`]); the last one left wins (result 6). The gap is
//!   `0x5FC510`'s ([`gap`]).
//! - **The end** (`0x5F8490`, `0x541320`): back to free roam; in the career
//!   a win adds the stage's `+0x02` cash and counts a win (which the cap
//!   reads), a loss takes it away, never under 0 ([`award`]). Its last
//!   step (`0x5F85A7` into `0x42EFB0`) puts every placed car back on the
//!   road goal (`0x42CD60`), the Park its result gave it (`0x60710C`)
//!   undone, and the manager to its state 5 ([`Encounter::end`]).
//! - **No replay**: the recorder never arms for kind 0 or 7 (`0x57AAD0`,
//!   `replay::recorder_arms`), so an outrun's pause shows Replay greyed,
//!   and its result is the HUD's (`0x4C7F00`) with no post-race pages.

use crate::ai_planner::asin16;

/// `0x784268`: a tick in seconds.
pub const TICK: f32 = 0.000_250_000_01;
/// `0x78426C`: metres a second to miles an hour.
const MPH: f32 = 2.237;
/// `0x784248`: an angle word in degrees.
const WORD_DEGREES: f64 = 0.005_493_164_062_5;

/// The ambient racers' first names (`0x7F6CD0`'s 53 pointers, read from
/// `SPEED2.EXE`'s `.data` by `r5_outrun_vectors.py`), drawn eight unique by
/// `0x4FE970`.
pub const NAMES: [&str; 53] = [
    "Phil", "Scott", "Kristian", "Carl", "Steve", "Stefan", "Jason", "Greg", "Marc", "Audrey",
    "Ben", "Mike", "Vlad", "Russ", "Neil", "Mario", "Al", "Carla", "Frank", "Carol", "Serena",
    "Bill", "Antonio", "Michelle", "Vince", "Amy", "Matt", "Bryce", "Clarence", "Ryan", "Eric",
    "Daryl", "Stan", "Brent", "Dana", "Hector", "Stacey", "Alex", "Simon", "Timmy", "Terry",
    "Jackie", "Alden", "Jared", "Paul", "Arnel", "Jamey", "Brian", "Gary", "Lola", "Kirby", "Don",
    "Marcel",
];

/// The career container's status (`+0x1AE8`).
pub mod status {
    pub const NONE: i32 = 0;
    pub const READY: i32 = 1;
    pub const OFFERED: i32 = 2;
    pub const NO_CANDIDATE: i32 = 3;
}

/// The outrun's race kind (`0x89E7B0`) and its results (`+0x10`).
pub const KIND: i32 = 7;
pub const WON: i32 = 6;
pub const LOST: i32 = 7;

fn within(value: f32, low: f32, high: f32) -> bool {
    value.max(low).min(high) == value
}

// ---------------------------------------------------------------- the career

/// `0x532830`, the career's reset (a new career, `0x4F3780`; a profile
/// loaded, `0x5344D0`; one made, `0x5346F0`): `0x41F00000` at the root's
/// `+0x5D14`, the container's cooldown (`+0x4230 + 0x1AE4`), so the first
/// outrun waits 30 s of free roam. The career's save (`0x514530`) does not
/// hold it: it lives the run, from race to race.
pub const CAREER_COOLDOWN: f32 = 30.0;

/// The cooldown a start of the runtime's own begins with: the one the run
/// carried (`boot_request::Carried::outrun_cooldown`) when it is the same
/// career's (`key`, its save's), else the career reset's 30 s; a new
/// career's opening is a reset of its own (`0x4F3780`).
pub fn start_cooldown(carried: Option<(u32, f32)>, key: u32, new_career: bool) -> f32 {
    match carried {
        Some((of, seconds)) if of == key && !new_career => seconds,
        _ => CAREER_COOLDOWN,
    }
}

/// `0x513D30`: whether the stage may offer an outrun. Stage 0 refuses
/// with either of its gates, `[0x86347D, 0x86347E]`: the career has a car
/// of its own (`career_garage::has_own_car`), or its opening races are
/// counted to their third. Below stage 6 a running task refuses too
/// (`0x513D7C`: `0x85B948`, the task's row, `0x85B940 + 8`, the career's
/// `+0xC08`, `objective_task`).
pub fn ready(
    stage: i32,
    first_night: [bool; 2],
    task: bool,
    wins: i32,
    cap: i32,
    cooldown: f32,
) -> bool {
    if stage > 5 {
        return true;
    }
    let allowed = !(stage == 0 && (first_night[0] || first_night[1]));
    !task && allowed && (wins < cap || cap == -1) && cooldown < 0.0
}

/// `0x513E00`, the offer's gate (`0x413060`, the candidate pushed and
/// unread): not the career's (mode 1) stage 0 with `0x86347E` set
/// (`0x513E12`), and no task running (`0x513E20`: `0x85B948`, at every
/// stage). Refused, the candidate goes on to `+0x250` raw but the
/// container gets none, status 3, so the flag set or a task started during
/// an encounter stops its offers there and then.
pub fn available(career: bool, stage: i32, flag7e: bool, task: bool) -> bool {
    !(career && stage == 0 && flag7e) && !task
}

/// The career's encounter container (`0x85EF70`: `+0x1AE0` the type,
/// `+0x1AE4` the cooldown, `+0x1AE8` the status).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Container {
    pub kind: i32,
    pub cooldown: f32,
    pub status: i32,
}

impl Container {
    /// `0x513DB0`, in free roam (world state 6, race kind 0) only: the
    /// cooldown down by the frame, and from status 0 ready makes it 1.
    pub fn update(&mut self, dt: f32, free_roam: bool, ready: impl Fn(f32) -> bool) {
        if !free_roam {
            return;
        }
        self.cooldown -= dt;
        if self.status == status::NONE && ready(self.cooldown) {
            self.status = status::READY;
            self.kind = KIND;
        }
    }

    /// `0x500CA0`: the career's encounter cleared, from the manager's state
    /// 5 with no car left: the cooldown 0 and the status 0, so the next
    /// frame of free roam finds it ready again.
    pub fn clear(&mut self) {
        self.cooldown = 0.0;
        self.status = status::NONE;
    }

    /// `0x500CB0`: the manager's poll: status 1, unless the career's (mode
    /// 1) stage 0 has `0x86347E` set.
    pub fn poll(&self, career: bool, stage: i32, flag7e: bool) -> bool {
        if career && stage == 0 && flag7e {
            return false;
        }
        self.status == status::READY
    }

    /// `0x500D20`: the prompt for a candidate, status 2, or none, 3.
    /// `0x413030` hands it a candidate only past [`available`].
    pub fn offer(&mut self, candidate: bool) {
        self.status = if candidate {
            status::OFFERED
        } else {
            status::NO_CANDIDATE
        };
    }
}

// ---------------------------------------------------------------- the offer

/// A car as the offer reads it: its place (`+0x60`), its velocity and
/// facing across the ground (`+0x70`, `+0x90`), its speed (`+0x430`) and
/// whether it is live (`0x5ED430`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OfferCar {
    pub position: [f32; 3],
    pub velocity: [f32; 2],
    pub facing: [f32; 2],
    pub speed: f32,
    pub active: bool,
}

/// One car's test (`0x40C030`'s body).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OfferTest {
    pub accepted: bool,
    pub dot: f32,
    pub angle_deg: f64,
    pub forward_projection: f64,
    pub distance: f32,
    pub height: f64,
    pub mph: f32,
    pub delta_mph: f32,
}

/// `0x43CE50` on the velocity, the facing under 1 m/s; a zero vector
/// `[1, 0]`.
fn way(velocity: [f32; 2], facing: [f32; 2]) -> [f32; 2] {
    let mut v = velocity;
    if f64::from(v[0]).hypot(f64::from(v[1])) < 1.0 {
        v = facing;
    }
    let length = f64::from(v[0]).hypot(f64::from(v[1])) as f32;
    if length == 0.0 {
        return [1.0, 0.0];
    }
    [
        (f64::from(v[0]) / f64::from(length)) as f32,
        (f64::from(v[1]) / f64::from(length)) as f32,
    ]
}

/// `0x40C030`'s gates on one car, wider when it was the last offered.
pub fn offer(player: &OfferCar, opponent: &OfferCar, previous: bool) -> OfferTest {
    let a = way(player.velocity, player.facing);
    let b = way(opponent.velocity, opponent.facing);
    let delta = [
        opponent.position[0] - player.position[0],
        opponent.position[1] - player.position[1],
    ];
    let dot = (f64::from(a[0]) * f64::from(b[0]) + f64::from(a[1]) * f64::from(b[1])) as f32;
    let angle_deg = f64::from(0x4000u16.wrapping_sub(asin16(dot))) * WORD_DEGREES;
    let forward_projection =
        f64::from(delta[0]) * f64::from(b[0]) + f64::from(delta[1]) * f64::from(b[1]);
    let distance = f64::from(delta[0]).hypot(f64::from(delta[1])) as f32;
    let height = f64::from(opponent.position[2]) - f64::from(player.position[2]);
    let mph = opponent.speed * MPH;
    let delta_mph = (f64::from(mph) - f64::from(player.speed) * f64::from(MPH)) as f32;
    let (near, far, slower, faster, cone) = if previous {
        (-10.0, 40.0, -15.0, 15.0, 20.0)
    } else {
        (0.0, 30.0, -10.0, 10.0, 10.0)
    };
    let accepted = opponent.active
        && forward_projection > 0.0
        && within(distance, near, far)
        && height.abs() <= 5.0
        && mph >= 30.0
        && within(delta_mph, slower, faster)
        && angle_deg < cone;
    OfferTest {
        accepted,
        dot,
        angle_deg,
        forward_projection,
        distance,
        height,
        mph,
        delta_mph,
    }
}

/// `0x40C030`: three passes over the three ambient cars, each car's flag
/// cleared before its test; the first accepted is the candidate and its
/// flag set, though later passes clear it again.
pub fn candidates(
    player: &OfferCar,
    opponents: &[Option<OfferCar>; 3],
    flags: &mut [bool; 3],
) -> Option<usize> {
    let mut selected = None;
    for _ in 0..3 {
        for (index, opponent) in opponents.iter().enumerate() {
            let previous = flags[index];
            flags[index] = false;
            if let (Some(opponent), None) = (opponent, selected) {
                if offer(player, opponent, previous).accepted {
                    selected = Some(index);
                    flags[index] = true;
                }
            }
        }
    }
    selected
}

// ---------------------------------------------------------------- the pace

/// `0x42A860`'s answer for one car: its pace state and the goal it asks
/// (`0x428630(player, 10, offset, duration)`, type 9).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub state: i32,
    pub offset: f32,
    pub duration: f32,
}

/// The pace goal's speed parameter.
pub const PACE_SPEED: f32 = 10.0;

/// `0x42A860`: beside the player within 20 m (30 m from state 1) a car takes
/// its side, 5 m off, keeping it until the player passes 2 m across; else
/// state 1, no offset. The goal's time counts down from 7 s since its spawn.
pub fn pace(state: i32, longitudinal: f32, lateral: f32, ticks: i32) -> Pace {
    let mut state = state;
    let mut offset = 0.0;
    if (state == 1 && longitudinal.abs() >= 30.0) || (state != 1 && longitudinal.abs() >= 20.0) {
        state = 1;
    } else if state == 1 {
        state = if lateral >= 0.0 { 3 } else { 2 };
        offset = if state == 3 { 5.0 } else { -5.0 };
    } else if state == 3 {
        if lateral < -2.0 {
            state = 2;
            offset = -5.0;
        } else {
            offset = 5.0;
        }
    } else if lateral > 2.0 {
        state = 3;
        offset = 5.0;
    } else {
        offset = -5.0;
    }
    Pace {
        state,
        offset,
        duration: (7.0 - f64::from(ticks) * f64::from(TICK)) as f32,
    }
}

/// `0x40C3C0`'s and the spawn's and recycle's timers: a stamp set (neither 0
/// nor `i32::MAX`) and more than `threshold` seconds past.
pub fn timer_passed(threshold: f32, stamp: i32, elapsed_ticks: i32) -> bool {
    stamp != 0
        && stamp != i32::MAX
        && f64::from(elapsed_ticks) * f64::from(TICK) > f64::from(threshold)
}

// ---------------------------------------------------------------- the spawn

/// One step of the walk from the player's route point (`0x415130`, 250 m
/// then 50 m at a time): whether it went, its point, its distance from the
/// nearest player, its spawn bit (`0x800`) and whether the place is clear
/// (`0x410FC0(point, 30, 300, car)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkStep<P> {
    pub ok: bool,
    pub point: Option<P>,
    pub distance: f32,
    pub spawn_bit: bool,
    pub clear: bool,
}

/// `0x42A5E0`: 5 s past the last spawn, the first car not live (in slot
/// order) is placed at the first step at least 250 m from every player with
/// its spawn bit and clear, the walk ending at a failed or repeated step or
/// at 500 m. `opponents` is each slot's car (`None` for none) and whether
/// it is live, with its own clearance. The slot and the point.
pub fn spawn<P: Copy + PartialEq>(
    stamps: [i32; 3],
    now: i32,
    opponents: &[Option<(bool, bool)>; 3],
    steps: &[WalkStep<P>],
) -> Option<(usize, P)> {
    let last = stamps.iter().copied().fold(0, i32::max);
    if f64::from(now.wrapping_sub(last)) * f64::from(TICK) <= 5.0 {
        return None;
    }
    for (slot, opponent) in opponents.iter().enumerate() {
        let Some((false, clear_for_car)) = *opponent else {
            continue;
        };
        let mut total = 250.0f32;
        let mut previous = None;
        for step in steps {
            let Some(point) = step.point.filter(|_| step.ok) else {
                break;
            };
            if previous == Some(point) || total >= 500.0 {
                break;
            }
            previous = Some(point);
            if step.distance >= 250.0 && step.spawn_bit && step.clear && clear_for_car {
                return Some((slot, point));
            }
            total += 50.0;
        }
    }
    None
}

/// A point the spawn's walk reached (`0x415130`) on the traffic's network,
/// and how the spawn places a car there (`0x5FBED0`): on the route's line
/// at the point (lane 0, no lateral), along the walk's way (`+1` with the
/// route, `-1` against), at the point's speed byte for that way (`+0x2C`
/// with the route, `+0x2D` against: lanes 0 and 1, the racing lines), as
/// metres a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnPoint {
    pub route: usize,
    pub point: usize,
    pub forward: bool,
    pub position: [f32; 3],
    pub heading: f32,
    pub speed: f32,
}

/// `0x410FC0(point, 30, 300, car)`: no car within its reach of the point,
/// metres across the ground: any car's 30 (`0x783D14`), a racer's 300
/// (`0x783D18`).
pub const SPAWN_CLEARANCE: f32 = 30.0;
pub const SPAWN_RACER_CLEARANCE: f32 = 300.0;

/// A car as the spawn's clearance reads it (`0x410FC0` over the cars' list
/// `0x890080`): where it stands, whether its descriptor is a racer's (type
/// 2, `+0x14`'s `+4`), and whether it is passed over: its race over
/// (`0x5EC060`) or its controller parked (`+0x77C`, for controller kinds 2
/// to 4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearCar {
    pub position: [f32; 3],
    pub racer: bool,
    pub out: bool,
}

/// `0x410FC0(point, 30, 300, car)` refused: no car (but the one being
/// placed, which the caller leaves out) nearer the point across the ground,
/// x and y alone, than a racer's 300 m or any other car's 30 m.
pub fn spawn_clear(point: [f32; 3], cars: &[NearCar]) -> bool {
    cars.iter().all(|car| {
        let reach = if car.racer {
            SPAWN_RACER_CLEARANCE
        } else {
            SPAWN_CLEARANCE
        };
        car.out || (car.position[0] - point[0]).hypot(car.position[1] - point[1]) >= reach
    })
}

/// The player's controller's node (`K+0xC`, `player_tracker`'s, a route id
/// and its point in the routes file) and its way (`K+0x10`) as the traffic
/// network's road point: the network reads the same file
/// (`RoutesFreeRoam.bin`), its routes by the same id (`+0x0A`).
pub fn road_point(
    network: &crate::traffic_lanes::Network,
    node: (i32, i32),
    forward: bool,
) -> Option<crate::traffic_lanes::RoadPoint> {
    let route = network.route_index(u16::try_from(node.0).ok()?)?;
    let point = usize::try_from(node.1).ok()?;
    network.point(route, point)?;
    Some(crate::traffic_lanes::RoadPoint {
        route,
        point,
        forward,
    })
}

/// The spawn's walk (`0x42A5E0` over `0x415130`,
/// `traffic_lanes::Network::walk_roads`): from the player's controller's
/// node the way it keeps (`0x415130(.., 250, K+0x10, ..)`, [`road_point`]),
/// 250 m along the road, then 50 m at a time, six steps (the spawn stops at
/// 500). Each step's point, its straight distance from the `player`, its
/// spawn bit (flag bit 11, `0x800`) and whether `clear` holds there. The
/// forks are `draw`'s.
pub fn spawn_walk(
    network: &crate::traffic_lanes::Network,
    start: crate::traffic_lanes::RoadPoint,
    player: [f32; 3],
    clear: &dyn Fn([f32; 3]) -> bool,
    draw: &mut dyn FnMut() -> f32,
) -> Vec<WalkStep<SpawnPoint>> {
    let mut at = start;
    let mut steps = Vec::new();
    for k in 0..6 {
        let walked = network.walk_roads(at, if k == 0 { 250.0 } else { 50.0 }, draw);
        let reached = walked.and_then(|walked| {
            let point = network.point(walked.route, walked.point)?;
            let way = if walked.forward {
                point.tangent
            } else {
                [-point.tangent[0], -point.tangent[1]]
            };
            Some((
                SpawnPoint {
                    route: walked.route,
                    point: walked.point,
                    forward: walked.forward,
                    position: point.position,
                    heading: way[1].atan2(way[0]),
                    speed: point.lane_speed(if walked.forward { 0 } else { 1 }),
                },
                point.flags & 0x800 != 0,
            ))
        });
        let distance = reached.map_or(0.0, |(spawn, _)| {
            let d: [f32; 3] = std::array::from_fn(|axis| spawn.position[axis] - player[axis]);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        });
        steps.push(WalkStep {
            ok: reached.is_some(),
            point: reached.map(|(spawn, _)| spawn),
            distance,
            spawn_bit: reached.is_some_and(|(_, bit)| bit),
            clear: reached.is_some_and(|(spawn, _)| clear(spawn.position)),
        });
        match walked {
            Some(walked) => at = walked,
            None => break,
        }
    }
    steps
}

// ---------------------------------------------------------------- the manager

/// One ambient car as the encounter keeps it: live (`0x5ED430`, placed in
/// the world), its spawn's tick (`+0x1B10 + 0x10 slot`), its pace state
/// (1 to 3), its selected byte (`+8`, the last offered), its race over
/// (the car's `+0x998`, `0x5EC060`) and whether it is parked: the Park
/// goal (11) its result in an outrun gave it (`0x60710C`: a controller of
/// kind 3, `0x42B330`), the road goal again at the outrun's end
/// ([`Encounter::end`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slot {
    pub live: bool,
    pub spawned: i32,
    pub pace: i32,
    pub selected: bool,
    pub finished: bool,
    pub parked: bool,
}

/// The RandomEncounterManager (`0x42EDF0`) and the career's container
/// (`0x85EF70`), as free roam keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Encounter {
    pub state: i32,
    pub load: i32,
    pub container: Container,
    pub slots: [Slot; AMBIENT],
    /// The car last offered, the local player's `+0x250` (`0x413030`
    /// writes it raw), which the engage starts the outrun against.
    pub candidate: Option<usize>,
}

impl Encounter {
    /// `0x412F90`, the manager's state 0: each slot's spawn stamp, pace and
    /// selected byte cleared, then the career's status (`0x413021`, a jump
    /// to `0x500D70`).
    pub fn reset(&mut self) {
        for slot in &mut self.slots {
            slot.spawned = 0;
            slot.pace = 0;
            slot.selected = false;
        }
        self.container.status = status::NONE;
    }

    /// `0x5F8490`'s close of an outrun, past its award: the local player's
    /// candidate cleared (`+0x250`), then `0x42EFB0` (`0x5F85A7`): every
    /// placed car whose goal is not the road goal put back on it
    /// (`0x42CD60`, `0x42AA20(1)`), the Park of a result undone, and the
    /// manager to its state 5. The slots whose cars take the road goal.
    pub fn end(&mut self) -> Vec<usize> {
        self.candidate = None;
        self.state = state::DEACTIVATE_OPPONENT;
        let mut road = Vec::new();
        for (index, slot) in self.slots.iter_mut().enumerate() {
            slot.parked = false;
            if slot.live {
                road.push(index);
            }
        }
        road
    }
}

/// The manager's states (`0x42EDF0`, names at `0x783D57..`).
pub mod state {
    pub const NONE: i32 = 0;
    pub const POLL_CAREER: i32 = 1;
    pub const LOADING_OPPONENTS: i32 = 2;
    pub const TRYING_TO_ENGAGE: i32 = 3;
    pub const RACING: i32 = 4;
    pub const DEACTIVATE_OPPONENT: i32 = 5;
}

/// What a manager step calls, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Reset,
    Poll,
    LoadTimer,
    LoadNext,
    ReferenceModels,
    DebugGoalRefresh,
    RefreshModels,
    Spawn,
    Offer,
    Pace,
    Recycle,
    RetargetRanked,
    RetargetFollowers,
    DeactivateNonRace,
    CountRemaining,
    ClearCareerEncounter,
}

/// `0x42EDF0`'s step: the next state, the load index and the calls.
pub fn step(
    state: i32,
    poll: bool,
    load_ready: bool,
    index: i32,
    debug: bool,
    kind: i32,
    remaining: i32,
) -> (i32, i32, Vec<Call>) {
    let mut index = index;
    let mut next = state;
    let calls = match state {
        state::NONE => {
            next = state::POLL_CAREER;
            vec![Call::Reset]
        }
        state::POLL_CAREER => {
            if poll {
                next = state::TRYING_TO_ENGAGE;
            }
            vec![Call::Poll]
        }
        state::LOADING_OPPONENTS => {
            let mut calls = vec![Call::LoadTimer];
            if load_ready {
                index += 1;
                if index >= 3 {
                    calls.push(Call::ReferenceModels);
                    next = state::TRYING_TO_ENGAGE;
                } else {
                    calls.push(Call::LoadNext);
                }
            }
            calls
        }
        state::TRYING_TO_ENGAGE if debug => vec![Call::DebugGoalRefresh],
        state::TRYING_TO_ENGAGE => vec![
            Call::RefreshModels,
            Call::Spawn,
            Call::Offer,
            Call::Pace,
            Call::Recycle,
        ],
        state::RACING if kind == KIND => vec![
            Call::RetargetRanked,
            Call::RetargetFollowers,
            Call::DeactivateNonRace,
        ],
        state::DEACTIVATE_OPPONENT => {
            let mut calls = vec![Call::DeactivateNonRace, Call::CountRemaining];
            if remaining == 0 {
                calls.push(Call::ClearCareerEncounter);
                next = state::NONE;
            }
            calls
        }
        _ => Vec::new(),
    };
    (next, index, calls)
}

/// `0x40BF60`, `0x40BFB0`, `0x40BEE0` on one live car: dropped when its
/// race is over (`+0x998`) and its reset timer has run out (`0x5EBFA0`);
/// kept by the count while its race is over or a player is within 250 m;
/// recycled 30 s past its spawn with no player within 250 m.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retirement {
    pub drop: bool,
    pub count_keep: bool,
    pub count_deactivate: bool,
    pub recycle: bool,
}

pub fn retirement(
    active: bool,
    finished: bool,
    reset_stamp: i32,
    now: i32,
    reset_duration: f32,
    distance: f32,
    spawn_stamp: i32,
) -> Retirement {
    let resetting = reset_stamp != 0
        && reset_stamp != i32::MAX
        && f64::from(now.wrapping_sub(reset_stamp)) * f64::from(TICK) < f64::from(reset_duration);
    Retirement {
        drop: active && finished && !resetting,
        count_keep: active && (finished || distance < 250.0),
        count_deactivate: active && !finished && distance >= 250.0,
        recycle: active
            && f64::from(now.wrapping_sub(spawn_stamp)) * f64::from(TICK) > 30.0
            && distance >= 250.0,
    }
}

// ---------------------------------------------------------------- the race

/// `0x602E09`: the engage button, its race prompt not taken, starts the
/// outrun in free roam with a candidate offered (status 2), in the career
/// not while a shoot's Control Car runs (`paused`, `0x5012C0(0x85EF50)`:
/// the shoot record's `+0x1C`, set by `0x529580` from the shoot screen's
/// `0x4B5D80`, cleared by `0x5295B0`). No press or release test.
pub fn engage(
    career: bool,
    event_taken: bool,
    paused: bool,
    kind: i32,
    candidate: bool,
    container_status: i32,
) -> bool {
    !event_taken
        && kind == 0
        && candidate
        && container_status == status::OFFERED
        && (!career || !paused)
}

/// `0x5FC510`'s inputs for one participant against the reference (the
/// first sorted): their places and forward speeds (`+0x42C`), the
/// reference driver's route point, the participant's velocity, the route's
/// way at that point and both projections on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GapInput {
    pub result: i32,
    pub kind: i32,
    pub network: bool,
    pub reference: bool,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub speed_a: f32,
    pub speed_b: f32,
    pub node: Option<[f32; 3]>,
    pub velocity: [f32; 3],
    pub direction: [f32; 2],
    pub projection_a: f32,
    pub projection_b: f32,
    pub previous: f32,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|k| f64::from(a[k]) - f64::from(b[k]));
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// `0x5FC510`: a participant's signed gap to the reference: kept once it
/// has a result outside free roam; 0 for the reference; else the distance,
/// or near the reference's route point the projections' difference along
/// the route when the reference moves and the participant goes its way, or
/// minus the distance to the point when the reference is still and the
/// participant has passed it.
pub fn gap(g: &GapInput) -> f32 {
    if g.result != 0 && g.kind != 0 {
        return g.previous;
    }
    if g.reference {
        return 0.0;
    }
    let mut value = dist(g.a, g.b) as f32;
    if !g.network && (g.speed_a > 10.0 || g.speed_b <= 10.0) {
        if let Some(node) = g.node {
            let raw = dist(g.a, node);
            if raw < 30.0 {
                if g.speed_b > 10.0 {
                    let along = f64::from(g.direction[0]) * f64::from(g.velocity[0])
                        + f64::from(g.direction[1]) * f64::from(g.velocity[1]);
                    if along > 0.0 {
                        value = g.projection_b - g.projection_a;
                    }
                } else {
                    let delta: [f32; 3] = std::array::from_fn(|k| node[k] - g.a[k]);
                    let along: f64 = (0..3)
                        .map(|k| f64::from(delta[k]) * f64::from(g.velocity[k]))
                        .sum();
                    if along < 0.0 {
                        value = -(raw as f32);
                    }
                }
            }
        }
    }
    value
}

/// The outrun's loss threshold (`0x607DC4`, `0x5EEEA0`): 300 in the
/// metric units, 304.9 in the other.
pub fn loss_threshold(metric: bool) -> f64 {
    300.0 + if metric { 0.0 } else { f64::from(4.9f32) }
}

/// `0x607DC4`'s check over the sorted participants' gaps, the first the
/// leader: unless the leader has a result, each other unfinished one whose
/// gap past the leader's is over the threshold loses (result 7); with under
/// two left the leader wins (6). The new gaps and results.
pub fn loss_gap(gaps: &mut [f32], results: &mut [i32], metric: bool) -> Vec<usize> {
    let mut losses = Vec::new();
    if results.first() != Some(&0) {
        return losses;
    }
    let baseline = gaps[0];
    gaps[0] = 0.0;
    let mut remaining = results.iter().filter(|&&r| r == 0).count();
    let threshold = loss_threshold(metric);
    for i in 1..gaps.len() {
        if results[i] != 0 {
            continue;
        }
        let delta = f64::from(gaps[i]) - f64::from(baseline);
        gaps[i] = delta as f32;
        if delta > threshold {
            results[i] = LOST;
            losses.push(i);
            remaining -= 1;
        }
    }
    if remaining < 2 {
        results[0] = WON;
    }
    losses
}

/// `0x541320` in the career (mode 1): a win adds the stage's cash to the
/// bank and counts a win, both wrapping as 32-bit words; a loss takes the
/// cash away, the bank held at 0. Outside the career, nothing.
pub fn award(career: bool, win: bool, money: i32, wins: i32, cash: i32) -> (i32, i32) {
    if !career {
        return (money, wins);
    }
    if win {
        (money.wrapping_add(cash), wins.wrapping_add(1))
    } else {
        (money.wrapping_sub(cash).max(0), wins)
    }
}

/// `0x4FED00`: the first skill whose cumulative threshold (`0x34B00 +
/// 0x9F4 + 0x28 difficulty`) reaches the draw, else 0.
pub fn skill(draw: f32, thresholds: &[f32; 10]) -> usize {
    thresholds.iter().position(|&t| draw <= t).unwrap_or(0)
}

/// Career free roam's ambient racers (`0x5404A0` asks `0x53F000` for
/// three), their first racer id (100, 101, 102) and the names the builder
/// draws before them (`0x4FE970(8)`).
pub const AMBIENT: usize = 3;
pub const FIRST_ID: i32 = 100;
pub const NAMES_DRAWN: usize = 8;

/// `0x4FE970`: `count` of the 53 [`NAMES`], none twice. Each slot draws
/// `0x43C1C0(53)` until a name not yet taken, giving up after 100 taken
/// ones and leaving the slot unset (`None`; the original's is
/// uninitialised). The indices and the generator's state after.
pub fn names(count: usize, mut seed: u32) -> (Vec<Option<usize>>, u32) {
    let mut taken = [false; NAMES.len()];
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut pick = None;
        for _ in 0..100 {
            let (next, at) = crate::native_math::bounded(seed, NAMES.len() as u32);
            seed = next;
            if !taken[at as usize] {
                pick = Some(at as usize);
                break;
            }
        }
        if let Some(at) = pick {
            taken[at] = true;
        }
        out.push(pick);
    }
    (out, seed)
}

/// `0x53F000`'s racers for career free roam: the eight names drawn
/// ([`names`]), then for each of `count` the racer `FIRST_ID + i` named
/// `name[i]`, on a car drawn as `0x4FEAF0` draws one with handling -1 (the
/// player's car's score `player_score`, the player's model allowed:
/// `ai_test_race::pick_among`) and its skill row by `0x4FED00` on
/// `thresholds` (the difficulty's row; 0 without one). Their parts are
/// matched to the player's car after (`0x532010(0)`), which is a career
/// slot's selector 1 (`career_field::opponent_parts`), as Quick Race's.
/// `seed` starts the names' and skills' generator; each car's draw takes
/// its `career_field::slot_seed` (ours: the original draws all from one
/// shared generator). A car that cannot be had is left out.
pub fn ambient_picks(
    globalb: &[u8],
    player_model: usize,
    player_score: f64,
    thresholds: Option<&[f32; 10]>,
    count: usize,
    seed: u32,
    exists: &dyn Fn(&str) -> bool,
) -> Vec<crate::career_field::Pick> {
    let (drawn, mut state) = names(NAMES_DRAWN, seed);
    let mut picks = Vec::new();
    for i in 0..count.min(AMBIENT) {
        let car_seed = crate::career_field::slot_seed(seed, i);
        let Some((model, car, look_seed)) = crate::ai_test_race::pick_among_state(
            globalb,
            player_model,
            car_seed,
            false,
            player_score,
            exists,
        ) else {
            continue;
        };
        let (next, unit) = crate::native_math::scaled(state, 1.0);
        state = next;
        let skill = thresholds.map_or(0, |rows| skill(unit as f32, rows)) as i32;
        picks.push(crate::career_field::Pick {
            slot: i,
            driver: drawn
                .get(i)
                .copied()
                .flatten()
                .map_or(String::new(), |at| NAMES[at].to_string()),
            model,
            car,
            skill,
            seed: car_seed,
            look_seed,
            preset: false,
            selector: 1,
            wanted: player_score,
        });
    }
    picks
}

/// `0x607180`'s roster outside a network session with the AI on: the
/// ambient cars first, then the local players; with a challenged car,
/// every other ambient car finished with result 7 at ranks from the
/// players' count plus 2. Each entry: its car, whether it is a human, its
/// result and rank.
pub fn start_roster(
    locals: &[i32],
    ambient: &[i32],
    candidate: Option<i32>,
) -> Vec<(i32, bool, i32, i32)> {
    let mut rows: Vec<(i32, bool, i32, i32)> = ambient
        .iter()
        .map(|&car| (car, false, 0, 0))
        .chain(locals.iter().map(|&car| (car, true, 0, 0)))
        .collect();
    if let Some(candidate) = candidate {
        let mut rank = locals.len() as i32 + 2;
        for row in rows.iter_mut().filter(|r| !r.1 && r.0 != candidate) {
            row.2 = LOST;
            row.3 = rank;
            rank += 1;
        }
    }
    rows
}

// ---------------------------------------------------------------- the race

/// A car of an outrun's roster: the player or an ambient slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Car {
    Player,
    Racer(usize),
}

/// An outrun's participant: its car, its signed gap behind the leader
/// (`+0x24`, `0x5FC510`), its result (`+0x10`: 6 won, 7 lost), its place
/// (`+0x0C`, 0 still racing) and its rank (`+0x0A`, one-based).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Participant {
    pub car: Car,
    pub gap: f32,
    pub result: i32,
    pub place: u8,
    pub rank: u8,
}

/// An outrun under way (race kind 7): its participants in their sorted
/// order and the units its loss reads (`0x83AA1A`, metric 300 m).
#[derive(Clone, Debug, PartialEq)]
pub struct Race {
    pub participants: Vec<Participant>,
    pub metric: bool,
    /// The clock at its start (`0x607180` stamps the race's `+0x10` and
    /// each racer's lap start), in ticks, 4000 a second: the caller's
    /// clock, 0 until it sets it. The player's result less it is the
    /// outrun's record (`race_records::Run::outrun`).
    pub started: i32,
}

impl Race {
    /// `0x607180` with the player alone in a local session: the ambient
    /// cars placed (`live`, in slot order) ahead of the player, every one
    /// but the challenged finished with result 7 at places from 3
    /// ([`start_roster`]).
    pub fn start(live: &[usize], challenged: usize, metric: bool) -> Race {
        let ambient: Vec<i32> = live.iter().map(|&slot| slot as i32).collect();
        let rows = start_roster(&[-1], &ambient, Some(challenged as i32));
        let participants = rows
            .iter()
            .enumerate()
            .map(|(index, &(car, human, result, place))| Participant {
                car: if human {
                    Car::Player
                } else {
                    Car::Racer(car as usize)
                },
                gap: 0.0,
                result,
                place: place as u8,
                rank: index as u8 + 1,
            })
            .collect();
        Race {
            participants,
            metric,
            started: 0,
        }
    }

    /// `0x5EEC80` with kind 7's comparator (`0x5EEC00`): adjacent pairs
    /// swapped until none is, the later first when both are racing and its
    /// gap is smaller, or else when its place is lower; then the ranks.
    pub fn sort(&mut self) {
        let p = &mut self.participants;
        loop {
            let mut swapped = false;
            for i in 1..p.len() {
                let (a, b) = (p[i - 1], p[i]);
                let swap = if a.place == 0 && b.place == 0 {
                    b.gap < a.gap
                } else {
                    b.place < a.place
                };
                if swap {
                    p.swap(i - 1, i);
                    swapped = true;
                }
            }
            if !swapped {
                break;
            }
        }
        for (index, participant) in p.iter_mut().enumerate() {
            participant.rank = index as u8 + 1;
        }
    }

    /// The first of the race's order (`+0xBD0`'s first) when it is a racer
    /// (no human's player, `car+0x18` 0), its slot: `0x61AE90` draws its
    /// lamps' trail (`0x61B02F`).
    pub fn leading_racer(&self) -> Option<usize> {
        match self.participants.first()?.car {
            Car::Racer(slot) => Some(slot),
            Car::Player => None,
        }
    }

    /// The player's participant.
    pub fn player(&self) -> Option<&Participant> {
        self.participants.iter().find(|p| p.car == Car::Player)
    }

    /// One frame of the race (`0x6076D0`) after each racing participant's
    /// gap was set (`0x5FC510`, [`gap`], against the first sorted): sorted,
    /// then `0x607DC4`'s loss over the gaps ([`loss_gap`]: past 300 m, or
    /// 304.9 in the other units, behind the leader loses; under two left the
    /// leader wins), then `0x6078F4`'s close once the player has a result:
    /// each one still racing wins at rank 1, else loses. Each finished
    /// participant is given the next place. The cars that finished this
    /// frame.
    pub fn frame(&mut self) -> Vec<Car> {
        self.sort();
        let before: Vec<i32> = self.participants.iter().map(|p| p.result).collect();
        let mut gaps: Vec<f32> = self.participants.iter().map(|p| p.gap).collect();
        let mut results = before.clone();
        loss_gap(&mut gaps, &mut results, self.metric);
        for (participant, (gap, result)) in
            self.participants.iter_mut().zip(gaps.iter().zip(&results))
        {
            participant.gap = *gap;
            participant.result = *result;
        }
        if self.player().is_some_and(|p| p.result != 0) {
            for participant in &mut self.participants {
                if participant.result == 0 {
                    participant.result = if participant.rank == 1 { WON } else { LOST };
                }
            }
        }
        let mut finished = Vec::new();
        for (index, participant) in self.participants.iter().enumerate() {
            if before[index] == 0 && participant.result != 0 {
                finished.push(participant.car);
            }
        }
        // Each winner's place before the losers' (ours: the original's
        // finish bookkeeping orders them by its own calls).
        finished.sort_by_key(|car| {
            self.participants
                .iter()
                .find(|p| p.car == *car)
                .map_or(0, |p| u8::from(p.result != WON))
        });
        // The first place none holds (`0x607A1D`'s scan from 1): the others'
        // places start at 3, the pair's are 1 and 2.
        for car in &finished {
            let place = (1..=u8::MAX)
                .find(|&place| self.participants.iter().all(|p| p.place != place))
                .unwrap_or(0);
            if let Some(p) = self.participants.iter_mut().find(|p| p.car == *car) {
                p.place = place;
            }
        }
        finished
    }

    /// The race is over: the player has its result.
    pub fn over(&self) -> bool {
        self.player().is_some_and(|p| p.result != 0)
    }

    /// The player won (`0x5F8490`'s `result == 6`).
    pub fn won(&self) -> bool {
        self.player().is_some_and(|p| p.result == WON)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The career's reset (`0x532830`) writes 30.0 to the cooldown
    /// (`0x53288A`: `mov [esi+0x5D14], 0x41F00000`), and a profile's load
    /// (`0x5344D0`) calls it at once, whichever profile it is
    /// (`boot_request::Carried::career_reset`).
    #[test]
    fn a_load_resets_the_cooldown() {
        assert_eq!(start_cooldown(None, 1, false), CAREER_COOLDOWN);
        assert_eq!(start_cooldown(Some((1, 4.0)), 1, false), 4.0);
    }

    /// `0x410FC0(point, 30, 300, car)`: a racer 299 m off across the ground
    /// crowds the point and one 300 m off does not; a traffic car or the
    /// player 29.9 m off crowds it and 30 m off does not; the height is not
    /// read; a racer whose race is over or that is parked never counts.
    #[test]
    fn the_spawn_keeps_300_m_from_a_racer_and_30_from_any_car() {
        let point = [100.0, 50.0, 10.0];
        let at = |dx: f32, dz: f32, racer: bool, out: bool| NearCar {
            position: [point[0] + dx, point[1], point[2] + dz],
            racer,
            out,
        };
        assert!(spawn_clear(point, &[]));
        assert!(!spawn_clear(point, &[at(299.0, 0.0, true, false)]));
        assert!(spawn_clear(point, &[at(300.0, 0.0, true, false)]));
        assert!(spawn_clear(point, &[at(299.0, 0.0, true, true)]));
        assert!(!spawn_clear(point, &[at(29.9, 0.0, false, false)]));
        assert!(spawn_clear(point, &[at(30.0, 0.0, false, false)]));
        // Across the ground: 40 m under the point is 40 m off in height
        // alone, still on it.
        assert!(!spawn_clear(point, &[at(0.0, -40.0, false, false)]));
        assert!(!spawn_clear(
            point,
            &[at(500.0, 0.0, true, false), at(-200.0, 0.0, true, false)]
        ));
    }

    /// The stages' outrun cash and caps, from `GLOBALB.BUN`: 100 to 400, and
    /// 3 to 20 wins (R5).
    #[test]
    fn the_stages_carry_the_outruns() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let catalogue = crate::career::Catalogue::parse(&globalb).expect("catalogue");
        let cash: Vec<i16> = catalogue
            .stages
            .iter()
            .take(6)
            .map(|s| s.outrun_cash)
            .collect();
        let caps: Vec<i8> = catalogue
            .stages
            .iter()
            .take(6)
            .map(|s| s.outrun_cap)
            .collect();
        assert_eq!(cash, [100, 100, 100, 100, 250, 400]);
        assert_eq!(caps, [3, 5, 10, 15, 20, 20]);
    }

    /// Free roam's three racers on the install: three cars on the card,
    /// three names, none twice, selector 1, the same seed the same field.
    #[test]
    fn free_roam_has_three_racers() {
        let read = |path: &str| std::fs::read(format!("../{path}")).ok();
        let Some(globalb) = read("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let exists = |name: &str| read(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some();
        let tuning = crate::ai_pace::find_chunk(&globalb, 0x0003_4B00).unwrap();
        let rows = crate::quick_race::skill_thresholds(tuning, 1).unwrap();
        for seed in [1u32, 0x1234_5678, 0xDEAD_BEEF] {
            let picks = ambient_picks(&globalb, 3, 4.0, Some(&rows), AMBIENT, seed, &exists);
            assert_eq!(picks.len(), AMBIENT, "seed {seed:#x}");
            let mut seen: Vec<&str> = picks.iter().map(|p| p.driver.as_str()).collect();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), AMBIENT);
            for (i, pick) in picks.iter().enumerate() {
                assert_eq!(pick.slot, i);
                assert_eq!(pick.selector, 1);
                assert!(NAMES.contains(&pick.driver.as_str()));
                assert!((0..10).contains(&pick.skill));
                assert!(exists(&pick.car));
            }
            assert_eq!(
                picks,
                ambient_picks(&globalb, 3, 4.0, Some(&rows), AMBIENT, seed, &exists)
            );
        }
    }

    fn game_file(path: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("../{path}")).ok()
    }

    fn unit(seed: &mut u32) -> f32 {
        let (next, value) = crate::native_math::scaled(*seed, 1.0);
        *seed = next;
        value as f32
    }

    /// A test's start: the network's nearest point to `player` within 100 m,
    /// its way the one `facing` leans along (the runtime's is the tracker's
    /// node, [`road_point`]).
    fn nearest_start(
        network: &crate::traffic_lanes::Network,
        player: [f32; 3],
        facing: [f32; 2],
    ) -> crate::traffic_lanes::RoadPoint {
        let (route, point, _) = network.nearest([player[0], player[1]], 100.0).unwrap();
        let at = network.point(route, point).unwrap();
        crate::traffic_lanes::RoadPoint {
            route,
            point,
            forward: facing[0] * at.tangent[0] + facing[1] * at.tangent[1] >= 0.0,
        }
    }

    /// The controller's node and the traffic's point are one place: every
    /// route's every point of `RoutesFreeRoam.bin` read by both parsers
    /// lands on the same x and y.
    #[test]
    fn a_controller_node_is_its_road_point() {
        let Some(bytes) = game_file("nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin") else {
            return;
        };
        let network = crate::traffic_lanes::Network::parse(&bytes).unwrap();
        let file = crate::ai_route::parse_route_file(&bytes).unwrap();
        let mut checked = 0;
        for (&id, segment) in &file.network {
            for (index, node) in segment.nodes.iter().enumerate() {
                let at = road_point(&network, (id, index as i32), true)
                    .unwrap_or_else(|| panic!("route {id} point {index}"));
                let point = network.point(at.route, at.point).unwrap();
                assert!(
                    (point.position[0] - node.xy[0]).abs() < 1e-3
                        && (point.position[1] - node.xy[1]).abs() < 1e-3,
                    "route {id} point {index}"
                );
                checked += 1;
            }
        }
        assert!(checked > 1000, "{checked}");
        assert_eq!(road_point(&network, (-1, 0), true), None);
    }

    /// The spawn's walk on Bayview's roads from record 220's road: out
    /// along the road each way over its joins, a new point a step, the
    /// first the point past 250 m of road; each point placed on the route's
    /// line along the walk's way.
    #[test]
    fn the_spawn_walks_the_roads() {
        let Some(bytes) = game_file("nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin") else {
            return;
        };
        let network = crate::traffic_lanes::Network::parse(&bytes).expect("the routes");
        let player = [-235.0, -304.0, 22.3];
        let mut seed = 1u32;
        let mut flagged = 0;
        let mut walked = 0;
        for facing in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
            let start = nearest_start(&network, player, facing);
            let steps = spawn_walk(&network, start, player, &|_| true, &mut || unit(&mut seed));
            assert!(!steps.is_empty(), "{facing:?}");
            let first = steps[0];
            println!(
                "{facing:?}: first step ok {} at {:.0} m",
                first.ok, first.distance
            );
            // A road's end the way the player faces ends the walk there.
            if !first.ok {
                continue;
            }
            walked += 1;
            assert!(
                first.distance > 50.0 && first.distance <= 350.0,
                "{facing:?}: {}",
                first.distance
            );
            let mut previous = None;
            for step in steps.iter().filter(|step| step.ok) {
                let at = step.point.expect("a point");
                assert_ne!(previous, Some((at.route, at.point)), "{facing:?}");
                previous = Some((at.route, at.point));
                assert!(at.speed >= 0.0 && at.heading.is_finite());
                flagged += usize::from(step.spawn_bit);
                println!(
                    "{facing:?}: route {} point {} {} at {:.0} m, {:.1} m/s, spawn bit {}",
                    at.route, at.point, at.forward, step.distance, at.speed, step.spawn_bit
                );
            }
        }
        println!("{flagged} of the points carry the spawn bit");
        assert!(walked >= 2, "{walked}");
        assert!(flagged > 0);
    }

    /// An ambient racer placed on the spawn's point drives free roam's
    /// roads at the pace's floor with the player far behind (`0x40DC00`: a
    /// racer over 100 m off at least 17.88 m/s), its goal the pace and its
    /// stage live.
    #[test]
    fn a_free_roam_racer_drives_on() {
        let (Some(globalb), Some(routes)) = (
            game_file("nfsu2/GLOBAL/GLOBALB.BUN"),
            game_file("nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin"),
        ) else {
            return;
        };
        let exists = |name: &str| game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some();
        let network = crate::traffic_lanes::Network::parse(&routes).unwrap();
        let file = std::sync::Arc::new(crate::ai_route::parse_route_file(&routes).unwrap());
        let ground = crate::ai_racer::route_surface::RouteSurface::of(&file);
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let player = [-235.0, -304.0, 22.3];
        let mut seed = 7u32;
        let start = nearest_start(&network, player, [1.0, 0.0]);
        let steps = spawn_walk(&network, start, player, &|_| true, &mut || unit(&mut seed));
        let at = steps
            .iter()
            .filter(|step| step.ok)
            .filter_map(|step| step.point)
            .last()
            .expect("a point");
        let pick = ambient_picks(&globalb, 3, 4.0, None, 1, 0x1234_5678, &exists)
            .pop()
            .expect("a racer");
        let record_at = crate::car_suspension::find_record(&globalb, &pick.car).unwrap();
        let record = &globalb[record_at..record_at + crate::car_suspension::RECORD_STRIDE];
        let mut entrant = crate::career_field::Entrant::new(1, &pick);
        assert!(entrant.make(
            &globalb,
            &normalisers,
            crate::career_field::Car {
                model: pick.model,
                name: &pick.car,
                record,
                half: [0.9, 2.2],
                full: None,
            },
            crate::test_track::Mode::Circuit,
            std::sync::Arc::clone(&file),
            (at.position, at.heading),
            pick.seed,
            entrant.role(1, 2, 1.0, false),
            &ground,
        ));
        let drive = entrant.drive.as_mut().unwrap();
        drive.place_at((at.position, at.heading), at.speed, &ground);
        drive.racer.goal = Some(crate::ai_controller::Goal::Pace {
            target: 0,
            param: PACE_SPEED,
            offset: 0.0,
        });
        let start = drive.position();
        let dt = 1.0 / 60.0;
        let mut fastest = 0.0f32;
        for _ in 0..(60 * 20) {
            if let Some(drive) = entrant.drive.as_mut() {
                drive.others = vec![crate::ai_controller::Other {
                    id: 0,
                    descriptor: 1,
                    controller: 1,
                    participant: true,
                    position: player,
                    velocity: [0.0; 3],
                    heading: [1.0, 0.0, 0.0],
                    accel: [0.0; 3],
                    signed_speed: 0.0,
                    speed: 0.0,
                    route: 0.0,
                    bounds: None,
                    path: Default::default(),
                    node: None,
                    action: None,
                    ghost: false,
                    race_over: false,
                }];
                drive.humans = vec![player];
            }
            entrant.roam(dt, 0, 0, None, false, false, &ground);
            fastest = fastest.max(entrant.drive.as_ref().unwrap().speed());
        }
        let end = entrant.drive.as_ref().unwrap().position();
        let moved = (end[0] - start[0]).hypot(end[1] - start[1]);
        println!(
            "{} on {}: {moved:.0} m in 20 s, fastest {fastest:.1} m/s; {}",
            pick.driver,
            pick.car,
            entrant.status()
        );
        assert!(moved > 150.0, "{moved}");
        assert!(fastest >= 17.0, "{fastest}");
    }

    fn set_gap(race: &mut Race, car: Car, gap: f32) {
        race.participants
            .iter_mut()
            .find(|p| p.car == car)
            .unwrap()
            .gap = gap;
    }

    /// `0x607180`'s roster: the ambient cars ahead of the player, every one
    /// but the challenged lost at places from 3; sorted, the racing pair
    /// first by their gaps.
    #[test]
    fn an_outrun_starts_with_the_challenged_pair() {
        let mut race = Race::start(&[0, 1, 2], 1, true);
        let cars: Vec<Car> = race.participants.iter().map(|p| p.car).collect();
        assert_eq!(
            cars,
            [Car::Racer(0), Car::Racer(1), Car::Racer(2), Car::Player]
        );
        let results: Vec<(i32, u8)> = race
            .participants
            .iter()
            .map(|p| (p.result, p.place))
            .collect();
        assert_eq!(results, [(LOST, 3), (0, 0), (LOST, 4), (0, 0)]);
        set_gap(&mut race, Car::Player, 120.0);
        assert!(race.frame().is_empty());
        let order: Vec<Car> = race.participants.iter().map(|p| p.car).collect();
        assert_eq!(
            order,
            [Car::Racer(1), Car::Player, Car::Racer(0), Car::Racer(2)]
        );
        assert_eq!(race.player().unwrap().rank, 2);
        assert!(!race.over());
        // The leader whose lamps trail (`0x61AE90`): the racer ahead; none
        // with the player ahead.
        assert_eq!(race.leading_racer(), Some(1));
        set_gap(&mut race, Car::Racer(1), 40.0);
        set_gap(&mut race, Car::Player, 0.0);
        race.sort();
        assert_eq!(race.leading_racer(), None);
    }

    /// `0x500CB0` and `0x513E00` against their code: both refuse
    /// the career's stage 0 with `0x86347E` set, the gate a task too;
    /// a manager already trying to engage when the flag is set gets
    /// status 3 for its candidate, and the engage is refused.
    #[test]
    fn the_opening_flag_stops_the_offer() {
        for career in [false, true] {
            for stage in [0, 1, 6] {
                for flag in [false, true] {
                    for task in [false, true] {
                        let refused = career && stage == 0 && flag;
                        assert_eq!(
                            available(career, stage, flag, task),
                            !refused && !task,
                            "{career} {stage} {flag} {task}"
                        );
                        let container = Container {
                            status: status::READY,
                            ..Container::default()
                        };
                        assert_eq!(container.poll(career, stage, flag), !refused);
                    }
                }
            }
        }
        // Past the poll with the flag clear, then set: the next offer's
        // candidate is refused.
        let mut container = Container {
            status: status::READY,
            ..Container::default()
        };
        assert!(container.poll(true, 0, false));
        let (state, _, calls) = step(state::POLL_CAREER, true, false, 0, false, 0, 0);
        assert_eq!(state, state::TRYING_TO_ENGAGE);
        assert_eq!(calls, [Call::Poll]);
        let (_, _, calls) = step(state, false, false, 0, false, 0, 0);
        assert!(calls.contains(&Call::Offer));
        container.offer(available(true, 0, false, false));
        assert_eq!(container.status, status::OFFERED);
        container.offer(available(true, 0, true, false));
        assert_eq!(container.status, status::NO_CANDIDATE);
        assert!(!engage(true, false, false, 0, true, container.status));
        // A shoot's Control Car (`0x85EF50`'s `+0x1C`) holds the career's
        // outrun (`0x602E17`); a Free Run's session is not asked.
        assert!(engage(true, false, false, 0, true, status::OFFERED));
        assert!(!engage(true, false, true, 0, true, status::OFFERED));
        assert!(engage(false, false, true, 0, true, status::OFFERED));
    }

    /// The loss past 300 m behind the leader (304.9 in the other units),
    /// the leader then the winner, the pair's places 1 and 2.
    #[test]
    fn an_outrun_is_lost_past_300_m() {
        // The player 310 m behind: lost, the racer wins.
        let mut race = Race::start(&[0], 0, true);
        set_gap(&mut race, Car::Player, 310.0);
        let finished = race.frame();
        assert_eq!(finished, [Car::Racer(0), Car::Player]);
        assert!(race.over() && !race.won());
        let places: Vec<(Car, i32, u8)> = race
            .participants
            .iter()
            .map(|p| (p.car, p.result, p.place))
            .collect();
        assert_eq!(places, [(Car::Racer(0), WON, 1), (Car::Player, LOST, 2)]);
        // The player ahead and the racer 305 m behind: won.
        let mut race = Race::start(&[2], 2, true);
        set_gap(&mut race, Car::Racer(2), 305.0);
        set_gap(&mut race, Car::Player, 0.0);
        race.frame();
        assert!(race.over() && race.won());
        assert_eq!(race.player().unwrap().place, 1);
        // In the other units 304 m is not yet a loss, 305 is.
        let mut race = Race::start(&[0], 0, false);
        set_gap(&mut race, Car::Player, 304.0);
        race.frame();
        assert!(!race.over());
        set_gap(&mut race, Car::Player, 305.0);
        race.frame();
        assert!(race.over() && !race.won());
    }
}
