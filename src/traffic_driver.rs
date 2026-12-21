//! Traffic's driver (item 84): the original's law for a traffic car, as
//! R4 (`tools/research-races/RACES.md`) and `tools/research-traffic/
//! TRAFFIC.md` T4 read it, on the port's lane walk (`traffic_lanes`).
//!
//! **The original's**:
//! - The think (`TrafficController::Update`, `0x429D90`): with `n` traffic
//!   cars and the frame counter `0x7FB724`, `k = frame mod 2n`; an odd `k`
//!   lets car `k >> 1` decide ([`thinks`]); the others return at `0x42A03B`
//!   without running their action. One car every other frame, each once in
//!   `2n` frames.
//! - The action on a think: "Drive Traffic Lane" (type 7, `0x4242D0`): the
//!   path along the car's lane, the wanted speed the controller's top speed
//!   (`0x41E7A0`, 24.5865); "Avoid Cars as a traffic car" (type 2,
//!   `0x424CB0`) for a car ahead: the top speed past the kept 30 m, 6 m/s
//!   to 15 m, a stop within ([`action_speed`]).
//! - The goal's controls (`0x41C380`, "Be traffic car" `0x7848A0` slot 13,
//!   read here from the executable; the racers' are `0x41C5E0`): the least
//!   of the action's speed, the top speed slowed for a turn ahead
//!   (`0x411FA0` over `max(1.3 v, 20)` m: the steepest fall of the points'
//!   `+0x21` fraction, under -0.1, takes the top speed to 10 m/s within
//!   10 m of it and back by 40 m, the curve `0x7E9BC0`), the lane's speed at
//!   the car and `max(1.3 v, 8)` m on (`0x411DD0`) and the goal's own 55 mph
//!   (`0x40CB60`) ([`goal_speed`]); handed to the driver's setter
//!   (`0x4054A0`, `D+0x230`).
//! - The driver every frame (`0x421030`, `ai_driver`): the traffic mover
//!   (2) is control mode 3, the simple law (0.7 of the heading error's
//!   blend, 1.42 of its rate) slewed into the steering word, the word scaled
//!   by the record's `+0x270` (`car.ptr20`); descriptor 3 takes the speed
//!   law's linear branch to the gas and brake; the target point
//!   `max(0.55 v, 5)` m along the path (`0x415F80`, mode 3).
//! - The traffic mover (`traffic::Mover`, `0x408820`) takes the word as the
//!   front wheels' angle, and the gas and brake.
//!
//! **Ours**, and labelled so: the path is the lane walk's points
//! ([`traffic_lanes::Network::ahead`]; the original plans it on its
//! collection, `0x420D40`, whose Hermite bridges and lateral bounds the
//! walk has not), on the ground plane; the collection's coordinates are the
//! walk's from the point behind the car, as the collection's are after its
//! prune at each think; a fork's draw is keyed by the junction
//! ([`fork_draw`]) so the car and its path take the same branch; a placed
//! car thinks at once (the original's next think is up to `2n` frames on);
//! "Avoid Cars" (following and the lane changes around the player) is
//! `traffic_avoid`'s (N59a); the intersections' action (type 17)
//! `traffic_junction`'s (N59b).

use crate::ai_driver::{Driven, Driver, DriverInput};
use crate::ai_planner::heading16;
use crate::ai_route::{target, Path, PlanCar};
use crate::ai_steering::{f32w, xy, Frame};
use crate::traffic_lanes::Ahead;

/// The controller's top speed (`0x41E7A0`: `min(+0x79C, 0x7845A4)`), and
/// the goal's own (`0x40CB60`), 55 mph.
pub const TOP_SPEED: f32 = f32::from_bits(0x41C4_B127);
/// The mover, controller and descriptor kinds a traffic car's driver reads.
const MOVER: u8 = 2;
const CONTROLLER: u8 = 4;
pub const DESCRIPTOR: u8 = 3;
/// `0x41C380`'s turn search: its reach's gain on the speed and least
/// (`0x783564`, `0x783568`), the fall that counts (`0x78356C`) and the speed
/// it slows to (`0x783570`).
const TURN_GAIN: f32 = f32::from_bits(0x3FA6_6666);
const TURN_REACH: f32 = 20.0;
const TURN_FALL: f32 = f32::from_bits(0xBDCC_CCCD);
const TURN_SPEED: f32 = 10.0;
/// The curve `0x7E9BC0` (its rows at `0x7E8DB0`): the turn's distance to
/// its weight.
const TURN_CURVE: [[f32; 2]; 2] = [[10.0, 1.0], [40.0, 0.0]];
/// The lane's speed read this far on: the gain and least (`0x78355C`,
/// `0x783560`).
const AHEAD_GAIN: f32 = f32::from_bits(0x3FA6_6666);
const AHEAD_MIN: f32 = 8.0;
/// "Avoid Cars as a traffic car" (`0x424CB0`): the kept distance
/// (`0x783748`), the stop (`0x78374C`) and the creep between (`0x40C00000`).
pub const FOLLOW_KEEP: f32 = 30.0;
pub const FOLLOW_STOP: f32 = 15.0;
pub const FOLLOW_CREEP: f32 = 6.0;
/// `0x411FA0`'s starting best and place (`0x47C34F80`).
const UNSET: f32 = 99_999.0;
/// The collection's reach (`ai_route::reach`, `0x428A04`) bounds the walk;
/// the path keeps the planner's 20 points (`ai_planner::PATH_CAPACITY`).
pub const WALK_POINTS: usize = 40;

/// Whether traffic car `index` of `cars` thinks on frame `frame`
/// (`0x429D90`): the odd remainders of `frame mod 2 cars`, car `k >> 1`.
pub fn thinks(frame: u64, cars: usize, index: usize) -> bool {
    if cars == 0 {
        return false;
    }
    let k = frame % (2 * cars as u64);
    k % 2 == 1 && (k >> 1) as usize == index
}

/// `0x411FA0`: from point `from` on while a point's coordinate is within
/// `reach`, the least of the next point's turn value less its own, and the
/// coordinate of the point it starts at; 99,999 and 99,999 when none.
pub fn turn_drop(points: &[Ahead], from: usize, reach: f32) -> (f32, f32) {
    let (mut best, mut at) = (UNSET, UNSET);
    let mut i = from;
    while i + 1 < points.len() {
        if f64::from(points[i].coord) > f64::from(reach) {
            break;
        }
        let value = f64::from(points[i + 1].turn) - f64::from(points[i].turn);
        if value < f64::from(best) {
            best = value as f32;
            at = points[i].coord;
        }
        i += 1;
    }
    (best, at)
}

/// `0x411DD0` on the walk: the lane's speed at `coord`, linear between the
/// points about it; past the last, the last's.
pub fn lane_speed_at(points: &[Ahead], coord: f32) -> f32 {
    let Some(last) = points.last() else {
        return 0.0;
    };
    for pair in points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if coord >= a.coord && coord < b.coord {
            let span = f64::from(b.coord) - f64::from(a.coord);
            let t = if span > 0.0 {
                (f64::from(coord) - f64::from(a.coord)) / span
            } else {
                0.0
            };
            return (f64::from(a.speed) + (f64::from(b.speed) - f64::from(a.speed)) * t) as f32;
        }
    }
    if coord < points[0].coord {
        points[0].speed
    } else {
        last.speed
    }
}

/// The action's wanted speed (`+0x1F0`): Drive Traffic Lane's top speed with
/// nothing ahead, Avoid Cars' step with a car `gap` metres ahead.
pub fn action_speed(gap: f32) -> f32 {
    if gap >= FOLLOW_KEEP {
        TOP_SPEED
    } else if gap > FOLLOW_STOP {
        FOLLOW_CREEP
    } else {
        0.0
    }
}

/// The goal's controls (`0x41C380`): the target speed the driver is handed.
/// `points` are the lane's ahead from the point behind the car, `coord` the
/// car's distance past the first, `speed` its own; `action` the action's
/// wanted speed; `parked` the controller's `+0x77C`.
pub fn goal_speed(points: &[Ahead], coord: f32, speed: f32, action: f32, parked: bool) -> f32 {
    goal_on(
        &|reach| turn_drop(points, 0, reach),
        &|at| lane_speed_at(points, at),
        coord,
        speed,
        action,
        parked,
    )
}

/// The goal's controls (`0x41C380`) on a road's two reads: `drop(reach)`,
/// the steepest fall of the turn values within `reach` and where it starts
/// (`0x411FA0`), and `lane(coord)`, the lane's speed there (`0x411DD0`).
/// `coord` is the car's on that road.
pub fn goal_on(
    drop: &dyn Fn(f32) -> (f32, f32),
    lane: &dyn Fn(f32) -> f32,
    coord: f32,
    speed: f32,
    action: f32,
    parked: bool,
) -> f32 {
    let mut top = TOP_SPEED;
    let scaled = f64::from(TURN_GAIN) * f64::from(speed);
    let reach = if scaled > f64::from(TURN_REACH) {
        scaled as f32
    } else {
        TURN_REACH
    };
    let (fall, at) = drop(reach);
    if f64::from(fall) < f64::from(TURN_FALL) {
        let weight = xy(&TURN_CURVE, at);
        top =
            f32w((f64::from(top) - f64::from(TURN_SPEED)) * (1.0 - weight) + f64::from(TURN_SPEED))
                as f32;
    }
    let scaled = f64::from(AHEAD_GAIN) * f64::from(speed);
    let ahead = if f64::from(AHEAD_MIN) > scaled {
        AHEAD_MIN
    } else {
        scaled as f32
    };
    let here = lane(coord);
    let on = lane((f64::from(ahead) + f64::from(coord)) as f32);
    let mut goal = top.min(here).min(on);
    if parked {
        goal = 0.0;
    }
    action.min(goal).min(TOP_SPEED)
}

/// A fork's draw for car `seed` at point `point` of route `route`, in
/// `[0, 1)`: the same each time the car meets that junction (ours).
pub fn fork_draw(seed: u32, route: usize, point: usize) -> f32 {
    let mut x =
        seed ^ (route as u32).wrapping_mul(0x9E37_79B1) ^ (point as u32).wrapping_mul(0x85EB_CA77);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// A traffic car's driver and its last think: the path, the target speed
/// (`D+0x230`) and the fork key.
#[derive(Clone, Debug, PartialEq)]
pub struct Brain {
    pub driver: Driver,
    pub path: Path,
    pub target: f32,
    pub seed: u32,
    /// Its first think is due (a placed car's).
    pub fresh: bool,
    /// "Avoid Cars" running (`traffic_avoid`, N59a).
    pub avoid: Option<crate::traffic_avoid::Avoid>,
    /// The car's offset from its lane's line in a lane change, metres on
    /// the way's right, closing at `traffic_avoid::SLOPE` a route metre
    /// (ours); with `Traffic::planner` On, the planner's (`request`).
    pub shift: f32,
    /// Its request (`Q+0x30C`, `traffic_collection::request`): the lane
    /// its collection's path is planned to (`0x420D40`).
    pub request: crate::ai_route::Request,
    /// A stopped car's target point (`0x4023E0`: one metre ahead of it
    /// along its heading when its controller stopped it, N80), in place of
    /// the path's until it is placed again.
    pub ahead: Option<[f32; 2]>,
    /// The lane shift's draw state (`0x428A8D`'s `0x5EA500`). Ours: the
    /// original draws from the race's (race+0xF8); `seed` is the fork key
    /// the walk hashes and is never advanced.
    pub shift_seed: u32,
    /// Its collection (`context+0x31C`, `traffic_collection`), refreshed
    /// at each think, and the connections it has decided.
    pub route: crate::ai_route::Route,
    pub decisions: crate::traffic_collection::Decisions,
    /// `+0x710` set by its route context's failure (`0x429E76`, no node
    /// the search found): held stopped until it is placed again.
    pub stopped: bool,
}

/// What a think needs of the car.
#[derive(Clone, Copy, Debug)]
pub struct ThinkCar {
    /// Its distance past the walk's first point.
    pub coord: f32,
    pub speed: f32,
    /// The action's wanted speed (`+0x1F0`): Drive Traffic Lane's top
    /// speed, or Avoid Cars' (`traffic_avoid::think`).
    pub action: f32,
    pub parked: bool,
}

/// What a frame needs of the car.
#[derive(Clone, Copy, Debug)]
pub struct FrameCar {
    pub position: [f32; 2],
    /// Radians from +x toward +y.
    pub heading: f32,
    pub speed: f32,
    /// Its velocity's way, radians (the mover's last step's).
    pub travel: f32,
    /// The record's `+0x270` (`car.ptr20.float270`).
    pub steer_scale: f32,
    pub half_width: f32,
    pub half_length: f32,
}

/// What a frame reads of a car on the mellow mover (a struck car, N80), as
/// `ai_racer::mellow_car` reads a racer's: the body's velocity, the signed
/// forward speed (`+0x42C`), the front wheels' and any wheel's contact,
/// the slip angle and each wheel's slips. The traffic mover has none of
/// them: always on its wheels, no slip (`0x408820`).
#[derive(Clone, Copy, Debug)]
pub struct MellowFrame {
    pub velocity: [f32; 3],
    pub forward: f32,
    pub front: bool,
    pub wheel_contact: bool,
    pub slip: f32,
    pub pairs: [(f32, f32); 4],
}

impl Brain {
    pub fn new(seed: u32) -> Brain {
        Brain {
            // Pace 1: `+0x22C` is the table's only for a descriptor 2.
            driver: Driver::new(1.0),
            path: Path::default(),
            target: 0.0,
            seed,
            fresh: true,
            avoid: None,
            shift: 0.0,
            request: crate::traffic_collection::request(2),
            ahead: None,
            shift_seed: seed,
            route: crate::ai_route::Route::default(),
            decisions: crate::traffic_collection::Decisions::default(),
            stopped: false,
        }
    }

    /// A fork's answers for the walk: its collection's decisions, else
    /// its draw.
    pub fn forks(&self) -> crate::traffic_collection::CarForks<'_> {
        crate::traffic_collection::CarForks {
            seed: self.seed,
            decisions: &self.decisions,
        }
    }

    /// One think: the action and the goal's controls on the walk's points,
    /// and the path from them.
    pub fn think(&mut self, points: &[Ahead], car: &ThinkCar) {
        let target = goal_speed(points, car.coord, car.speed, car.action, car.parked);
        let nodes: Vec<[f32; 2]> = points
            .iter()
            .map(|ahead| [ahead.position[0], ahead.position[1]])
            .collect();
        self.think_on(&nodes, target);
    }

    /// One think's result: the path through `nodes` (the planner's first
    /// 20) and the target speed.
    pub fn think_on(&mut self, nodes: &[[f32; 2]], target: f32) {
        self.fresh = false;
        self.target = target;
        self.path.clear();
        self.path.nodes.extend(
            nodes
                .iter()
                .take(crate::ai_planner::PATH_CAPACITY)
                .map(|node| [node[0], node[1], 0.0]),
        );
        self.path.valid = !self.path.nodes.is_empty();
    }

    /// One frame of the driver (`0x421030`) on the path and the target.
    /// `clock` is free roam's seconds.
    pub fn frame(&mut self, car: &FrameCar, dt: f32, clock: f32) -> Driven {
        self.frame_on(car, None, dt, clock)
    }

    /// One frame of the driver on the traffic mover, or on the mellow
    /// mover with `mellow` (mover 3: the controller 4's simple steering,
    /// control mode 4, and the look-ahead by its own curve, as a racer's).
    pub fn frame_on(
        &mut self,
        car: &FrameCar,
        mellow: Option<&MellowFrame>,
        dt: f32,
        clock: f32,
    ) -> Driven {
        let body = [car.heading.cos(), car.heading.sin()];
        let (mover, velocity, forward) = match mellow {
            Some(m) => (crate::traffic_struck::MELLOW, m.velocity, m.forward),
            None => (
                MOVER,
                [
                    car.travel.cos() * car.speed,
                    car.travel.sin() * car.speed,
                    0.0,
                ],
                car.speed,
            ),
        };
        let plan_car = PlanCar {
            position: [car.position[0], car.position[1], 0.0],
            velocity,
            body,
            heading: heading16(body[0], body[1]),
            signed_speed: forward,
            speed: car.speed,
            half_width: car.half_width,
            half_length: car.half_length,
            child: false,
        };
        let point = match self.ahead {
            Some(ahead) => [ahead[0], ahead[1], 0.0],
            None => target(&mut self.path, &plan_car, mover, CONTROLLER, 0.0, clock).point,
        };
        let lateral = crate::ai_racer::path_lateral(&self.path.nodes, plan_car.position);
        let tick = (f64::from(clock) * crate::ai_racer::TICKS_PER_SECOND) as u32;
        let frame = Frame {
            tick,
            dt,
            mover,
            controller: CONTROLLER,
            speed: car.speed,
            forward,
            target_word: i64::from(heading16(
                (f64::from(point[0]) - f64::from(car.position[0])) as f32,
                (f64::from(point[1]) - f64::from(car.position[1])) as f32,
            )),
            body_word: i64::from(plan_car.heading),
            velocity_word: i64::from(heading16(velocity[0], velocity[1])),
            lateral_word: i64::from(heading16(5.0, lateral as f32)),
            // A traffic car stands on the road (`0x5F5010`).
            front: mellow.is_none_or(|m| m.front),
            slip: mellow.map_or(0.0, |m| m.slip),
            reset: 0,
            forced: false,
            model_flag: false,
            street: false,
            drag: false,
            alternate: false,
            drift: false,
            participant: false,
            vehicle_scale: car.steer_scale,
            negate: false,
            contact_steering: None,
        };
        self.driver.frame(&DriverInput {
            frame,
            target: self.target,
            traction_contact: mellow.is_none_or(|m| m.wheel_contact),
            descriptor: DESCRIPTOR,
            // Drive Traffic Lane's and Avoid Cars' `+0x1FD`.
            enabled: true,
            stage: 0,
            timer_band: 0,
            contact: None,
            traction: true,
            // The mover zeroes the wheels' slips (`0x408820`).
            pairs: mellow.map_or([(0.0, 0.0); 4], |m| m.pairs),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ahead(coord: f32, turn: f32, speed: f32) -> Ahead {
        Ahead {
            position: [coord, 0.0, 0.0],
            coord,
            turn,
            speed,
            route: 0,
            point: 0,
            lanes: [f32::NAN; 4],
            half_width: 6.0,
        }
    }

    #[test]
    fn the_constants_read_as_the_executable_stores_them() {
        assert_eq!(TOP_SPEED, 24.5865);
        assert_eq!(TURN_GAIN, 1.3);
        assert_eq!(TURN_FALL, -0.1);
        assert_eq!(AHEAD_GAIN, 1.3);
    }

    /// `0x429D90`'s rotation: 16 cars, each once in 32 frames, on the odd
    /// frames only.
    #[test]
    fn each_car_thinks_once_in_twice_the_count_of_frames() {
        let mut counts = [0usize; 16];
        for frame in 0..320u64 {
            let thinking: Vec<usize> = (0..16).filter(|&i| thinks(frame, 16, i)).collect();
            assert!(thinking.len() <= 1);
            if frame % 2 == 0 {
                assert!(thinking.is_empty());
            }
            for i in thinking {
                counts[i] += 1;
            }
        }
        assert_eq!(counts, [10; 16]);
        assert!(thinks(1, 16, 0) && thinks(3, 16, 1) && thinks(31, 16, 15));
        assert!(!thinks(1, 0, 0));
    }

    /// `0x411FA0`: the steepest fall within the reach, where it starts.
    #[test]
    fn the_turn_search_finds_the_steepest_fall_within_its_reach() {
        let points = [
            ahead(0.0, 0.0, 20.0),
            ahead(10.0, 0.05, 20.0),
            ahead(20.0, -0.2, 20.0),
            ahead(30.0, -0.25, 20.0),
            ahead(50.0, -0.9, 20.0),
        ];
        // Within 20 m: 10 -> 20 falls 0.25; 20 -> 30 is looked at too (20 is
        // within), 0.05; 30 is past.
        let (fall, at) = turn_drop(&points, 0, 20.0);
        assert!((fall + 0.25).abs() < 1e-6, "{fall}");
        assert_eq!(at, 10.0);
        // With 30 m the 30 -> 50 fall counts.
        let (fall, at) = turn_drop(&points, 0, 30.0);
        assert!((fall + 0.65).abs() < 1e-6, "{fall}");
        assert_eq!(at, 30.0);
        assert_eq!(turn_drop(&points[..1], 0, 100.0), (UNSET, UNSET));
    }

    /// `0x41C380`: the least of the action, the slowed top speed and the
    /// lane's speeds here and on.
    #[test]
    fn the_goal_speed_slows_for_a_turn_and_takes_the_lanes_speed() {
        let straight = [ahead(0.0, 0.0, 30.0), ahead(50.0, 0.0, 30.0)];
        assert_eq!(
            goal_speed(&straight, 5.0, 20.0, TOP_SPEED, false),
            TOP_SPEED
        );
        assert_eq!(goal_speed(&straight, 5.0, 20.0, TOP_SPEED, true), 0.0);
        assert_eq!(goal_speed(&straight, 5.0, 20.0, 6.0, false), 6.0);
        let slow = [ahead(0.0, 0.0, 15.0), ahead(50.0, 0.0, 15.0)];
        assert_eq!(goal_speed(&slow, 5.0, 20.0, TOP_SPEED, false), 15.0);
        // The lane slower 8 m on: 20 at the car, 10 at 50 m; at 0 m/s the
        // lane is read 8 m on.
        let falling = [ahead(0.0, 0.0, 20.0), ahead(50.0, 0.0, 10.0)];
        let got = goal_speed(&falling, 0.0, 0.0, TOP_SPEED, false);
        assert!((got - (20.0 - 10.0 * 8.0 / 50.0)).abs() < 1e-4, "{got}");
        // A turn starting 5 m on: 10 m/s; 25 m on: halfway; 45 m: none.
        for (start, expected) in [(5.0, 10.0), (25.0, 10.0 + (TOP_SPEED - 10.0) * 0.5)] {
            let turn = [
                ahead(0.0, 0.0, 30.0),
                ahead(start, 0.0, 30.0),
                ahead(start + 10.0, -0.2, 30.0),
                ahead(80.0, -0.2, 30.0),
            ];
            let got = goal_speed(&turn, 1.0, 20.0, TOP_SPEED, false);
            assert!((got - expected).abs() < 1e-4, "{start}: {got}");
        }
        // The fall under 0.1 does not count.
        let gentle = [
            ahead(0.0, 0.0, 30.0),
            ahead(5.0, 0.0, 30.0),
            ahead(15.0, -0.05, 30.0),
        ];
        assert_eq!(goal_speed(&gentle, 1.0, 20.0, TOP_SPEED, false), TOP_SPEED);
    }

    #[test]
    fn the_following_step_is_the_originals() {
        assert_eq!(action_speed(f32::INFINITY), TOP_SPEED);
        assert_eq!(action_speed(30.0), TOP_SPEED);
        assert_eq!(action_speed(20.0), FOLLOW_CREEP);
        assert_eq!(action_speed(15.0), 0.0);
    }

    #[test]
    fn a_forks_draw_is_the_junctions_own() {
        let a = fork_draw(7, 12, 30);
        assert_eq!(a, fork_draw(7, 12, 30));
        assert!((0.0..1.0).contains(&a));
        let spread: Vec<f32> = (0..200).map(|k| fork_draw(k, 3, 4)).collect();
        let under = spread.iter().filter(|&&d| d < 0.5).count();
        assert!((60..140).contains(&under), "{under}");
    }

    /// The driver on the traffic mover follows a lane round a bend: a 90
    /// degree left bend of 40 m radius after 60 m of straight, at the lane's
    /// 15 m/s, the car within a metre of the line and at the lane's speed.
    #[test]
    fn the_driver_follows_a_bend_on_the_mover() {
        let mut line: Vec<[f32; 2]> = (0..=6).map(|i| [i as f32 * 10.0, 0.0]).collect();
        for k in 1..=12 {
            let a = k as f32 / 12.0 * std::f32::consts::FRAC_PI_2;
            line.push([60.0 + 40.0 * a.sin(), 40.0 - 40.0 * a.cos()]);
        }
        for k in 1..=8 {
            line.push([100.0, 40.0 + k as f32 * 10.0]);
        }
        let mut coords = vec![0.0f32];
        for pair in line.windows(2) {
            let d = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            coords.push(coords.last().unwrap() + d);
        }
        let distance_to_line = |p: [f32; 2]| {
            line.windows(2)
                .map(|s| {
                    let (a, b) = (s[0], s[1]);
                    let ab = [b[0] - a[0], b[1] - a[1]];
                    let ap = [p[0] - a[0], p[1] - a[1]];
                    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1]))
                        .clamp(0.0, 1.0);
                    (ap[0] - ab[0] * t).hypot(ap[1] - ab[1] * t)
                })
                .fold(f32::INFINITY, f32::min)
        };
        let mut brain = Brain::new(1);
        let mut mover = crate::traffic::Mover {
            position: [0.0, 0.0],
            heading: 0.0,
            speed: 10.0,
        };
        let dt = 1.0 / 30.0;
        let mut worst = 0.0f32;
        let mut clock = 0.0f32;
        for frame in 0..900u64 {
            // The points from the one behind the car on.
            let behind = line
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    (
                        i,
                        (p[0] - mover.position[0]).hypot(p[1] - mover.position[1]),
                    )
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(0, |(i, _)| i.saturating_sub(1));
            let points: Vec<Ahead> = line[behind..]
                .iter()
                .zip(&coords[behind..])
                .map(|(p, c)| Ahead {
                    position: [p[0], p[1], 0.0],
                    coord: c - coords[behind],
                    turn: 0.0,
                    speed: 15.0,
                    route: 0,
                    point: 0,
                    lanes: [f32::NAN; 4],
                    half_width: 6.0,
                })
                .collect();
            if brain.fresh || thinks(frame, 16, 0) {
                brain.think(
                    &points,
                    &ThinkCar {
                        coord: (mover.position[0] - line[behind][0])
                            .hypot(mover.position[1] - line[behind][1]),
                        speed: mover.speed,
                        action: action_speed(f32::INFINITY),
                        parked: false,
                    },
                );
            }
            clock += dt;
            let driven = brain.frame(
                &FrameCar {
                    position: mover.position,
                    heading: mover.heading,
                    speed: mover.speed,
                    travel: mover.heading,
                    steer_scale: 1.0,
                    half_width: 0.9,
                    half_length: 2.3,
                },
                dt,
                clock,
            );
            let steer = crate::ai_racer::steering_radians(driven.steering_word);
            mover.step(steer, driven.gas, driven.brake, 2.662, -1.323, dt);
            if mover.position[1] > 100.0 {
                break;
            }
            if frame > 30 {
                worst = worst.max(distance_to_line(mover.position));
            }
        }
        assert!(mover.position[1] > 100.0, "{:?}", mover.position);
        assert!(worst < 1.0, "{worst}");
        assert!((mover.speed - 15.0).abs() < 1.0, "{}", mover.speed);
    }

    /// Behind a stopped car the driver stops short of it: the step to 6 m/s
    /// at 30 m and the stop within 15 m.
    #[test]
    fn the_driver_stops_behind_a_stopped_car() {
        let points: Vec<Ahead> = (0..=40)
            .map(|i| ahead(i as f32 * 10.0, 0.0, 20.0))
            .collect();
        let obstacle = 150.0f32;
        let mut brain = Brain::new(1);
        let mut mover = crate::traffic::Mover {
            position: [0.0, 0.0],
            heading: 0.0,
            speed: 20.0,
        };
        let dt = 1.0 / 30.0;
        let mut clock = 0.0;
        for frame in 0..900u64 {
            if brain.fresh || thinks(frame, 16, 3) {
                brain.think(
                    &points,
                    &ThinkCar {
                        coord: mover.position[0],
                        speed: mover.speed,
                        action: action_speed(obstacle - mover.position[0] - 4.6),
                        parked: false,
                    },
                );
            }
            clock += dt;
            let driven = brain.frame(
                &FrameCar {
                    position: mover.position,
                    heading: mover.heading,
                    speed: mover.speed,
                    travel: mover.heading,
                    steer_scale: 1.0,
                    half_width: 0.9,
                    half_length: 2.3,
                },
                dt,
                clock,
            );
            let steer = crate::ai_racer::steering_radians(driven.steering_word);
            mover.step(steer, driven.gas, driven.brake, 2.662, -1.323, dt);
        }
        let gap = obstacle - mover.position[0] - 4.6;
        assert!(mover.speed < 0.5, "{}", mover.speed);
        assert!(gap > 0.0 && gap <= FOLLOW_STOP + 1.0, "{gap}");
        assert!(mover.position[1].abs() < 0.2, "{:?}", mover.position);
    }
}
