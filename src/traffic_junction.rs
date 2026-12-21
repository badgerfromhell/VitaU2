//! Traffic at the intersections (N59b): the original's "Obey traffic
//! intersections" (action type 17, `0x425150`) and its yield, as the research read
//! them out of the executable (`tools/research-next/n59_junction_spec.json`,
//! `tools/research-traffic/TRAFFIC.md` T2.5).
//!
//! **The original's**:
//! - A route point names its intersection in its flags (`0x5D8950`:
//!   `(flags >> 19) & 63`, 63 none); a car whose roads ahead hold one runs
//!   the action at priority 600 (`0x4149E0`), over Avoid Cars' 300, until
//!   the intersection leaves them (`0x41CE30`).
//! - Its side is the crossing route it drives (`+0x04` side 0, `+0x06`
//!   side 1). May it go (`0x4109A0`): only types 1 and 2 ever; its side
//!   owning the right of way, yes; the other side owning it, no; free, yes
//!   on side 0, and on side 1 only with side 0's leader 3 s or more from
//!   its stop line (`0x408F80`, 99,999 with no leader). A car that may go
//!   claims the crossing (`0x410A10`). All 38 of Bayview's are type 1,
//!   yields with side 0 first, and nothing keeps a light's time.
//! - The queue (`0x417890` each think, into `0x410B50`): a car's slot holds
//!   its stop line's distance (`+8`) and its time to it (`+0xC`): 0 at or
//!   past the line, 99,999 under 0.001 m/s, else the distance over its
//!   speed. A side's leader is its car of the least time (`0x410B50`,
//!   `0x408FB0`).
//! - The owner side is let go when none of its cars is within 12 m of its
//!   stop line or past it (`0x409110`: the line's distance under 12).
//! - The action's speed (`0x425150`): the top speed; an obstruction in the
//!   lane within 30 m or 1.5 s (the lane's scan at the car's offset, reach
//!   30) holds it to 0 within 15 m, else 6 m/s. A waiting car is held to
//!   6 m/s within 30 m of its stop line and to 0 past it, where under 0.5 m/s
//!   it counts as stopped (type 3's latch). Type 3 and type 2's side 1 wait
//!   until stopped before they may ask.
//! - The stop line (`0x412170`): the crossing's coordinate less the
//!   crossing road's near edge on the car's way (`0x410800`: both edges of
//!   the other route at its crossing point, projected on the car's route's
//!   way there), less 12 m, the car's coordinate and its half length.
//!
//! - A car's intersection (`0x418AE0`, the collection's `+0xC4`): the first
//!   element from the one it stands at (`+0xAD`, `0x428030`: the locator
//!   `0x4198C0`, nearest by plan and height) whose node names one; the
//!   action runs while there is one (`0x4149E0`).
//!
//! **Ours**: the car's walk stands for its collection; the leader is the
//! side's least time when asked, not kept between thinks.

use crate::traffic_avoid::{scan, Hit, Own, Row};
use crate::traffic_lanes::Network;

/// `0x783B94`: the stop line's distance before the crossing road, and a
/// side's busy reach.
pub const BACK: f32 = 12.0;
/// `0x783B98`: side 0's leader keeps a free crossing from side 1 within
/// this time of its stop line, seconds.
const LEADER_CLEAR: f32 = 3.0;
/// `0x78435C`: a car under this speed has no time to its line, m/s.
const ETA_MOVING: f32 = 0.001;
/// `0x784360`: that "no time", and the leader's when a side has none.
const NO_TIME: f32 = 99_999.0;
/// `0x783754`: a waiting car is held within this of its line.
const WAIT_REACH: f32 = 30.0;
/// `0x7859D0`: and to this speed.
const WAIT_SPEED: f32 = 6.0;
/// `0x783758`: the obstruction scan's reach and its gap gate.
const OBSTACLE_REACH: f32 = 30.0;
/// `0x783744`, `0x78374C`.
const OBSTACLE_TTC: f32 = 1.5;
const OBSTACLE_STOP: f32 = 15.0;
const OBSTACLE_CREEP: f32 = 6.0;
/// `0x784260`.
const STOPPED: f32 = 0.5;
/// `(flags >> 19) & 63` naming no intersection.
const NO_JUNCTION: u32 = 63;
/// `0x81E7FC`: the routes' way's scale.
const WAY_SCALE: f32 = f32::from_bits(0x3800_0100);

/// The intersection a route point names, if any (`0x5D8950`).
pub fn junction_of(flags: u32) -> Option<usize> {
    let index = (flags >> 19) & 63;
    (index != NO_JUNCTION).then_some(index as usize)
}

/// `0x410800`: the distance from the crossing point back to the crossing
/// road's near edge along the car's way, on `side`, travelling against the
/// route when `reverse`.
pub fn crossing_margin(
    network: &Network,
    junction: usize,
    side: usize,
    reverse: bool,
) -> Option<f64> {
    let crossing = network.intersections.get(junction)?;
    let own_route = network.route_index(u16::try_from(crossing.routes[side]).ok()?)?;
    let other_route = network.route_index(u16::try_from(crossing.routes[1 - side]).ok()?)?;
    let own_index = usize::try_from(crossing.points[side]).ok()?;
    let other_index = usize::try_from(crossing.points[1 - side]).ok()?;
    let own = network.point(own_route, own_index)?;
    let other = network.point(other_route, other_index)?;
    // The other route's two edges at its point (`0x5DD2F0`, along 0).
    let way = |point: &crate::traffic_lanes::Point| {
        [
            f32::from(point.direction[0]) * WAY_SCALE,
            f32::from(point.direction[1]) * WAY_SCALE,
        ]
    };
    let t = way(other);
    // On the way's left, `(-y, x)`, each sum stored once (N16's endpoint).
    let edge = |lateral: f32| {
        let along = |axis: f32, origin: f32| {
            (f64::from(axis) * f64::from(lateral) + f64::from(origin)) as f32
        };
        [
            along(-t[1], other.position[0]),
            along(t[0], other.position[1]),
        ]
    };
    let edges = [edge(-other.widths[0]), edge(other.widths[1])];
    // The car's way: forward, x stored and y kept wide; against the route,
    // the previous point's way turned (`0x401AA0`).
    let axis: [f64; 2] = if reverse {
        let previous = own_index
            .checked_sub(1)
            .and_then(|previous| network.point(own_route, previous))
            .unwrap_or(own);
        let back = way(previous);
        [-f64::from(back[0]), -f64::from(back[1])]
    } else {
        [
            f64::from(f32::from(own.direction[0]) * WAY_SCALE),
            f64::from(own.direction[1]) * f64::from(WAY_SCALE),
        ]
    };
    let project = |p: [f32; 2]| {
        (f64::from(p[0]) - f64::from(own.position[0])) * axis[0]
            + (f64::from(p[1]) - f64::from(own.position[1])) * axis[1]
    };
    let first = f64::from(project(edges[0]) as f32);
    let second = project(edges[1]);
    Some(-first.min(second))
}

/// `0x412170`: the stop line's distance ahead of the car.
pub fn stop_line(crossing: f32, margin: f64, coordinate: f32, half_length: f32) -> f32 {
    ((((f64::from(crossing) - margin) - f64::from(BACK)) - f64::from(coordinate))
        - f64::from(half_length)) as f32
}

/// `0x4109A0`: whether a car on `side` may go; `owner` the side holding the
/// right of way, `leader` side 0's leader's time to its stop line.
pub fn permission(kind: u32, side: usize, owner: Option<usize>, leader: f32) -> bool {
    if !(1..=2).contains(&kind) || side > 1 {
        return false;
    }
    match owner {
        Some(owner) if owner == side => true,
        Some(_) => false,
        None => side == 0 || leader >= LEADER_CLEAR,
    }
}

/// What the action decides on a think.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outcome {
    pub speed: f32,
    pub waiting: bool,
    pub owner: Option<usize>,
    pub stopped: bool,
}

/// `0x425150`: the action's think; `hit` the lane's scan (relevant), the
/// rest the intersection's and the car's.
#[allow(clippy::too_many_arguments)]
pub fn update(
    kind: u32,
    side: usize,
    mut owner: Option<usize>,
    leader: f32,
    mut stopped: bool,
    stop_distance: f32,
    speed: f32,
    top: f32,
    hit: &Hit,
) -> Outcome {
    let mut wanted = top;
    if hit.object.is_some() && (hit.time < OBSTACLE_TTC || hit.distance < OBSTACLE_REACH) {
        wanted = wanted.min(if hit.distance <= OBSTACLE_STOP {
            0.0
        } else {
            OBSTACLE_CREEP
        });
    }
    let must_stop = !stopped && (kind == 3 || (kind == 2 && side == 1));
    let allowed = !must_stop && permission(kind, side, owner, leader);
    if allowed && owner != Some(1 - side.min(1)) {
        owner = Some(side);
    }
    if !allowed {
        if stop_distance <= WAIT_REACH {
            wanted = wanted.min(WAIT_SPEED);
        }
        if stop_distance < 0.0 {
            wanted = wanted.min(0.0);
            if speed < STOPPED {
                stopped = true;
            }
        }
    }
    Outcome {
        speed: wanted,
        waiting: !allowed,
        owner,
        stopped,
    }
}

/// A traffic car's place at its intersection (`0x410B50`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub junction: usize,
    pub side: usize,
    /// Its stop line's distance ahead, negative past it (`+8`).
    pub stop: f32,
    /// Its time to the line (`+0xC`, [`eta`]).
    pub eta: f32,
    /// Type 3's latch (`+0x214`).
    pub stopped: bool,
}

/// `0x417890`: a car's time to its stop line `stop` metres on at `speed`:
/// 0 at or past it, [`NO_TIME`] when standing, else `0x401050`'s larger of
/// the quotient and 0.
pub fn eta(stop: f32, speed: f32) -> f32 {
    if stop <= 0.0 {
        0.0
    } else if speed <= ETA_MOVING {
        NO_TIME
    } else {
        (stop / speed).max(0.0)
    }
}

/// The intersections' right of way and every car's place (`+0x10`,
/// `+0x14 + 16 k`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crossings {
    pub owner: Vec<Option<usize>>,
    pub slots: Vec<Option<Slot>>,
}

impl Crossings {
    pub fn new(junctions: usize, cars: usize) -> Self {
        Self {
            owner: vec![None; junctions],
            slots: vec![None; cars],
        }
    }

    /// `0x409110`: an owner side none of whose cars is within [`BACK`] of
    /// its stop line or past it lets the right of way go.
    pub fn release(&mut self) {
        for (junction, owner) in self.owner.iter_mut().enumerate() {
            let Some(side) = *owner else {
                continue;
            };
            let busy = self
                .slots
                .iter()
                .flatten()
                .any(|slot| slot.junction == junction && slot.side == side && slot.stop < BACK);
            if !busy {
                *owner = None;
            }
        }
    }

    /// Side 0's leader's time at `junction` (`0x408F80`): its least
    /// (`0x408FB0`), but `car`'s own; [`NO_TIME`] with none.
    pub fn leader(&self, junction: usize, car: usize) -> f32 {
        self.slots
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != car)
            .filter_map(|(_, slot)| *slot)
            .filter(|slot| slot.junction == junction && slot.side == 0)
            .map(|slot| slot.eta)
            .fold(NO_TIME, f32::min)
    }
}

/// The intersection a think finds on the car's walk: its index, the car's
/// side, the crossing's coordinate along the walk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ahead {
    pub junction: usize,
    pub side: usize,
    pub coordinate: f32,
    pub reverse: bool,
}

/// The walk's point the car stands at (`0x428030`'s `+0xAD`: the locator
/// `0x4198C0` with no stepping, from the first): the least of the
/// distance in plan (to [`FAR`](crate::ai_planner_tables::FAR)) and ten
/// times the height's difference, the first of equals; past each point it
/// skips `-2 - trunc(-0.02 d)` more when that is positive.
pub fn nearest(walk: &[crate::traffic_lanes::Ahead], position: [f32; 3]) -> Option<usize> {
    use crate::ai_planner_tables as t;
    let c = f64::from;
    let mut best: Option<(usize, f64)> = None;
    let mut i = 0;
    while i < walk.len() {
        let p = walk[i].position;
        let xy = (c(position[0]) - c(p[0])).hypot(c(position[1]) - c(p[1])) as f32;
        let xy = c(xy.clamp(0.0, t::FAR));
        let score = xy + c(t::HEIGHT_WEIGHT) * c((c(p[2]) - c(position[2])).abs() as f32);
        if best.is_none_or(|(_, least)| score < least) {
            best = Some((i, c(score as f32)));
        }
        i += 1 + (-2 - (xy * c(t::LOCATOR_SKIP)).trunc() as i64).max(0) as usize;
    }
    best.map(|(index, _)| index)
}

/// The first intersection on `walk` from the point the car stands at on
/// ([`nearest`]; `0x418AE0`'s `+0xC4`, the first element from `+0xAD`
/// whose node names one): a point naming one whose crossing routes hold
/// the point's route.
pub fn find(
    network: &Network,
    walk: &[crate::traffic_lanes::Ahead],
    position: [f32; 3],
    forward: bool,
) -> Option<Ahead> {
    let from = nearest(walk, position)?;
    walk[from..].iter().find_map(|ahead| {
        let point = network.point(ahead.route, ahead.point)?;
        let junction = junction_of(point.flags)?;
        let crossing = network.intersections.get(junction)?;
        let id = i16::try_from(network.routes.get(ahead.route)?.id).ok()?;
        let side = crossing.routes.iter().position(|&route| route == id)?;
        // Its own route's crossing point (`0x410800` matches the route).
        (usize::try_from(crossing.points[side]).ok() == Some(ahead.point)).then_some(Ahead {
            junction,
            side,
            coordinate: ahead.coord,
            reverse: !forward,
        })
    })
}

/// One think of a car at `ahead`: its place in the queue and the action's
/// speed. `own` and `rows` are the car's (`traffic_avoid::rows`), `lane` the
/// request's lane.
#[allow(clippy::too_many_arguments)]
pub fn think(
    crossings: &mut Crossings,
    network: &Network,
    car: usize,
    ahead: &Ahead,
    own: &Own,
    rows: &[Row],
    lane: usize,
    top: f32,
) -> f32 {
    let kind = network.intersections[ahead.junction].kind;
    let previous = crossings.slots.get(car).copied().flatten();
    let stopped = previous.is_some_and(|slot| slot.junction == ahead.junction && slot.stopped);
    let margin = crossing_margin(network, ahead.junction, ahead.side, ahead.reverse).unwrap_or(0.0);
    let line = stop_line(ahead.coordinate, margin, own.coordinate, own.half_length);
    let hit = scan(own, rows, lane, own.lane(lane), OBSTACLE_REACH);
    let leader = crossings.leader(ahead.junction, car);
    let owner = crossings.owner[ahead.junction];
    let outcome = update(
        kind, ahead.side, owner, leader, stopped, line, own.speed, top, &hit,
    );
    crossings.owner[ahead.junction] = outcome.owner;
    if let Some(slot) = crossings.slots.get_mut(car) {
        *slot = Some(Slot {
            junction: ahead.junction,
            side: ahead.side,
            stop: line,
            eta: eta(line, own.speed),
            stopped: outcome.stopped,
        });
    }
    outcome.speed
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTES: &str = "../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin";

    /// Two cars at one yield: side 0's goes and owns it; side 1's waits at
    /// its line until side 0's has left the queue, then goes.
    #[test]
    fn side_one_yields_to_side_zero() {
        let mut crossings = Crossings::new(1, 2);
        let hit = Hit::NONE;
        // Side 0's car 20 m out claims the crossing.
        let first = update(
            1,
            0,
            crossings.owner[0],
            99_999.0,
            false,
            8.0,
            10.0,
            24.5865,
            &hit,
        );
        assert!(!first.waiting);
        crossings.owner[0] = first.owner;
        crossings.slots[0] = Some(Slot {
            junction: 0,
            side: 0,
            stop: 8.0,
            eta: eta(8.0, 10.0),
            stopped: false,
        });
        // Side 1's car past its line waits and stops.
        let second = update(
            1,
            1,
            crossings.owner[0],
            crossings.leader(0, 1),
            false,
            -0.5,
            3.0,
            24.5865,
            &hit,
        );
        assert!(second.waiting);
        assert_eq!(second.speed, 0.0);
        // Side 0's car past its line keeps it.
        crossings.slots[0].as_mut().unwrap().stop = -13.0;
        crossings.release();
        assert_eq!(crossings.owner[0], Some(0));
        // Side 0's car gone from the queue: released, side 1 goes.
        crossings.slots[0] = None;
        crossings.release();
        assert_eq!(crossings.owner[0], None);
        let third = update(
            1,
            1,
            crossings.owner[0],
            crossings.leader(0, 1),
            false,
            -0.5,
            0.0,
            24.5865,
            &hit,
        );
        assert!(!third.waiting);
        assert_eq!(third.owner, Some(1));
    }

    #[test]
    fn a_point_names_its_intersection() {
        assert_eq!(junction_of(63 << 19), None);
        assert_eq!(junction_of(5 << 19 | 0x7FF), Some(5));
    }

    /// The traffic sweep, P34 spawn parked: at junction 3 (446, -54) a car
    /// on side 0 at 20 m/s, 19.6 m from the crossing point and so at its
    /// stop line, had the crossing taken from it by side 1, whose permission
    /// read side 0's leader as 19.6 m off, over the 3 it asks; the two met
    /// at 14.8 m/s. The original ranks the leader by its time to its line
    /// (`0x417890`), and 3 is seconds: side 1 waits.
    #[test]
    fn side_one_waits_for_side_zero_at_its_line() {
        let mut crossings = Crossings::new(1, 2);
        // The side 0 car's think: its line 2.8 m on at 20 m/s.
        crossings.slots[0] = Some(Slot {
            junction: 0,
            side: 0,
            stop: 2.8,
            eta: eta(2.8, 20.0),
            stopped: false,
        });
        crossings.release();
        assert_eq!(crossings.owner[0], None);
        let leader = crossings.leader(0, 1);
        assert!(leader < LEADER_CLEAR, "{leader}");
        assert!(!permission(1, 1, None, leader));
        // At or past its line its time is 0; standing, none.
        assert_eq!(eta(-1.0, 20.0), 0.0);
        assert_eq!(eta(5.0, 0.0), NO_TIME);
        // 3 s or more off, side 1 may take a free crossing.
        crossings.slots[0].as_mut().unwrap().eta = eta(61.0, 20.0);
        assert!(permission(1, 1, None, crossings.leader(0, 1)));
    }

    /// The traffic sweep, City lights: route 432 crosses the divided road at
    /// junction 5 (point 10, y -324.2) and junction 7 (point 13, y -303.8),
    /// 20 m apart, junction 7's stop line before junction 5's point. Held to
    /// junction 5 until 12 m past it, a car going north registered with
    /// junction 7 past its line and met side 0's car at 20 m/s. The
    /// original's car takes the first intersection from the element it
    /// stands at (`0x428030`, `0x418AE0`): junction 7 once point 11 is the
    /// nearer.
    #[test]
    fn the_intersection_from_the_point_the_car_stands_at() {
        let Ok(bytes) = std::fs::read(ROUTES) else {
            return;
        };
        let network = Network::parse(&bytes).expect("routes");
        let route = network.route_index(432).expect("route 432");
        let lane = *network.routes[route]
            .lanes_toward(true)
            .first()
            .expect("a lane");
        let place = network.place_at(route, 9, true, lane).expect("a place");
        let walk = network.ahead(&place, 125.0, 40, &mut |_, _| 0.0);
        let at = |y: f32| {
            let x = -316.7;
            let z = walk[1].position[2];
            find(&network, &walk, [x, y, z], true).map(|ahead| ahead.junction)
        };
        // Nearer point 10 than 11 (midpoint y -321.45): junction 5.
        assert_eq!(at(-322.5), Some(5));
        // Nearer point 11: junction 7, 2 m on from where the 12 m hold
        // would have let junction 5 go only at y -312.2.
        assert_eq!(at(-320.5), Some(7));
    }
}
