//! A LAN game's Outrun (item 203, mode 8): its rules, the same on every
//! console and the server.
//!
//! **The original's**:
//! - **The race**: on one of the outrun tracks 4091 to 4094 (`0x79AA3C`,
//!   drawn by `0x4FEF50`), from the grid and a countdown as any race, the
//!   roads free roam's. At the go the pole's car leads.
//! - **The judge** (`0x5F9CD0`), the host's console alone, every frame, the
//!   leader changes and losses told to the others (GETAWAYLEADER `0xF`,
//!   GETAWAYLOST `0x10`): a leader gone, the first racer still in leads; at
//!   the time limit every racer still in loses at that time, the leader
//!   ahead of them; a racer farther than 300 m (304.9 in the other units,
//!   `0x5EEEA0`) from the leader, in a straight line, loses; of the rest,
//!   the farthest ahead of the leader along its road takes the lead, not
//!   within 2 s of the last change (`0x5FA2D5`); no one left but the leader,
//!   it wins (`0x5F9C80`).
//! - **Ahead of the leader**: within 30 m (`0x7A56B0`) of the road's point
//!   the leader is on. A leader at 10 m/s or more (`0x7A56A8`): the racer at
//!   10 or more too, moving the way the leader takes the road and its place
//!   along that way past the leader's. A slower one: the racer moving the
//!   leader's way and past the road's point.
//! - **Places** from the last up: the first to lose is last. Result 6 won,
//!   7 lost.
//! - **The series**: 10, 6 and 3 points for the first three (`0x7A547B`);
//!   over when one player alone at the top has the points to win
//!   (`0x5027B0`: 10, 20, 30, 40, 50, 100 or Unlimited), else 15 s after the
//!   results the next outrun (`0x609360`) on another of the four tracks
//!   (`0x5FE380`), the winner on the pole and the others shuffled
//!   (`0x5F92C0`), all by the race's seed.
//!
//! **Ours**: the server keeps the leader, the results and the points
//! (`net_session::Lobby`) and tells every console by the room; the leader
//! gone it settles itself, with no wait for the host's judge. The race's
//! seed moves on at each race of the series, so the draws do.

use crate::native_math::bounded;

/// `0x79AA3C`: the outruns' tracks.
pub const TRACKS: [u32; 4] = [4091, 4092, 4093, 4094];
/// `0x7A547B`: a place's points.
const POINTS: [u8; 4] = [10, 6, 3, 0];
/// `0x7992CC`: the points to win, by the game's setting; the last Unlimited.
const TARGETS: [u8; 6] = [10, 20, 30, 40, 50, 100];
/// `0x7A5474`: the time limit in minutes, by the game's setting; 0 none.
const MINUTES: [u32; 5] = [0, 2, 5, 8, 10];
/// The lead's next change after one, ms (`0x5FA2D5`: 8000 ticks).
const LEAD_HELD_MS: u32 = 2000;
/// `0x7A56A8`, m/s: a car on the move.
const MOVING: f32 = 10.0;
/// `0x7A56B0`, m: near the leader's road point.
const NEAR_ROAD: f32 = 30.0;
/// `0x7A635C`: the leader's speed along its road past which the way it goes
/// is its velocity's, else its heading's.
const ROAD_WAY: f32 = 1.388_889;
/// `0x7A6364`: the squared speed under which a slow leader's way is its
/// heading's.
const STANDING_SQUARED: f32 = 1.929_012_4;

/// The track of a series' next outrun (`0x5FE380`): not the last one's, in
/// ten draws.
pub fn next_track(seed: u32, last: u32) -> u32 {
    let mut state = seed ^ 0x1FE6_D397;
    let mut track = last;
    for _ in 0..10 {
        let (next, drawn) = bounded(state, 0x7FFF_FFFF);
        state = next;
        track = TRACKS[(drawn & 3) as usize];
        if track != last {
            break;
        }
    }
    track
}

/// Each car's role on the grid, from 1, in `slots`' order (`0x5F92C0`): the
/// last outrun's winner on the pole and the others behind it shuffled by the
/// seed, or in a series' first outrun (`pole` none) each on its own slot
/// (`race_grid::online_roles`).
pub fn grid(seed: u32, slots: &[u8], pole: Option<u8>) -> Vec<u8> {
    let Some(pole) = pole.filter(|pole| slots.contains(pole)) else {
        return slots.iter().map(|slot| slot.saturating_add(1)).collect();
    };
    let others = slots.len() - 1;
    let mut places: Vec<u8> = (0..others as u8).collect();
    let mut state = seed ^ 0xE593_14F2;
    for _ in 1..others {
        let (next, a) = bounded(state, others as u32);
        let (next, b) = bounded(next, others as u32);
        state = next;
        places.swap(a as usize, b as usize);
    }
    // The places go to the slots from the lowest.
    let mut in_turn: Vec<u8> = slots.iter().copied().filter(|&s| s != pole).collect();
    in_turn.sort_unstable();
    slots
        .iter()
        .map(|slot| match in_turn.iter().position(|s| s == slot) {
            Some(turn) => places[turn] + 2,
            None => 1,
        })
        .collect()
}

/// The points a place earns, from 1.
pub fn points(place: u8) -> u8 {
    POINTS
        .get(usize::from(place).wrapping_sub(1))
        .copied()
        .unwrap_or(0)
}

/// The points to win, none for Unlimited.
pub fn target(setting: u8) -> Option<u8> {
    TARGETS.get(usize::from(setting)).copied()
}

/// Whether the series is over (`0x5027B0`): the most points at the target or
/// past it and one player's alone.
pub fn series_over(points: impl Iterator<Item = u8> + Clone, setting: u8) -> bool {
    let most = points.clone().max().unwrap_or(0);
    target(setting).is_some_and(|target| most >= target)
        && points.filter(|&held| held == most).count() == 1
}

/// Whether a series that has reached its points goes on for a tie at the top
/// alone (`0x502840`): the standings' Overtime.
pub fn overtime(points: impl Iterator<Item = u8> + Clone, setting: u8) -> bool {
    let most = points.clone().max().unwrap_or(0);
    target(setting).is_some_and(|target| most >= target) && !series_over(points, setting)
}

/// The race's time limit, ms; none without one.
pub fn limit_ms(setting: u8) -> Option<u32> {
    MINUTES
        .get(usize::from(setting))
        .filter(|&&minutes| minutes != 0)
        .map(|minutes| minutes * 60_000)
}

/// A racer as the judge reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    pub slot: u8,
    pub position: [f32; 3],
    /// Its signed forward speed (`+0x42C`), m/s.
    pub forward: f32,
    pub velocity: [f32; 3],
    /// Its heading's unit vector.
    pub heading: [f32; 2],
}

/// The road the leader is on: its driver's node and the way along it, ahead
/// by the route's own direction (`0x401B20`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Road {
    pub point: [f32; 3],
    pub way: [f32; 2],
}

/// What the judge says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// This slot leads.
    Leads(u8),
    /// This slot has lost.
    Lost(u8),
}

/// The host console's judge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Judge {
    /// The slots it has said lost, by bit: the room says so a pump later.
    lost: u8,
    /// The slot it last said leads, and until when no other may.
    led: Option<(u8, u32)>,
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let square = |k: usize| f64::from(a[k] - b[k]) * f64::from(a[k] - b[k]);
    (square(0) + square(1) + square(2)).sqrt() as f32
}

fn dot(a: [f32; 2], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

/// A racer's gap on the HUD in a network outrun (`0x5FC510`): the straight
/// distance to the leader, its own 0.
pub fn gap(car: [f32; 3], leader: [f32; 3]) -> f32 {
    distance(car, leader)
}

/// How far `car` is ahead of `leader` along the road, none when it is not.
fn ahead(car: &Car, leader: &Car, road: &Road) -> Option<f32> {
    if car.forward < MOVING && leader.forward >= MOVING {
        return None;
    }
    let from_point = distance(car.position, road.point);
    if from_point > NEAR_ROAD {
        return None;
    }
    if leader.forward < MOVING {
        let [vx, vy, _] = leader.velocity;
        let way = if vx * vx + vy * vy < STANDING_SQUARED {
            leader.heading
        } else {
            [vx, vy]
        };
        let to_point: [f32; 3] = std::array::from_fn(|k| road.point[k] - car.position[k]);
        let nearing: f32 = (0..3).map(|k| to_point[k] * car.velocity[k]).sum();
        return (dot(way, car.velocity) >= 0.0 && nearing < 0.0).then_some(from_point);
    }
    let along = dot(road.way, leader.velocity);
    let forward = if along < -ROAD_WAY {
        false
    } else if along > ROAD_WAY {
        true
    } else {
        road.way[0] * leader.heading[0] + road.way[1] * leader.heading[1] > 0.0
    };
    let way = if forward {
        road.way
    } else {
        road.way.map(|part| -part)
    };
    if dot(way, car.velocity) < 0.0 {
        return None;
    }
    let past = (car.position[0] - leader.position[0]) * way[0]
        + (car.position[1] - leader.position[1]) * way[1];
    (past >= 0.0).then_some(past)
}

impl Judge {
    /// The slot in the lead as the judge has it, `room`'s until it has said.
    pub fn leader(&self, room: u8) -> u8 {
        self.led.map_or(room, |(slot, _)| slot)
    }

    /// One frame `now` ms into the race: `leader` the room's, `racers` those
    /// still in it, `road` the leader's, `limit` the time limit
    /// ([`limit_ms`]), `far` the distance that loses
    /// (`career_outrun::loss_threshold`). The losses come in the order they
    /// are to be placed, the last place first.
    pub fn step(
        &mut self,
        now: u32,
        leader: u8,
        racers: &[Car],
        road: Option<Road>,
        limit: Option<u32>,
        far: f64,
    ) -> Vec<Verdict> {
        let mut said = Vec::new();
        let leader = self.leader(leader);
        let still_in = |judge: &Judge, car: &Car| judge.lost & (1 << car.slot) == 0;
        let Some(first) = racers
            .iter()
            .find(|car| car.slot == leader && still_in(self, car))
            .or_else(|| racers.iter().find(|car| still_in(self, car)))
            .copied()
        else {
            return said;
        };
        if first.slot != leader {
            self.led = Some((first.slot, self.led.map_or(0, |(_, until)| until)));
            said.push(Verdict::Leads(first.slot));
        }
        let mut lose = |judge: &mut Judge, slot: u8| {
            judge.lost |= 1 << slot;
            said.push(Verdict::Lost(slot));
        };
        if limit.is_some_and(|limit| now >= limit) {
            // The farthest back last (ours; the original's come in the
            // slots' order with one time).
            let mut left: Vec<&Car> = racers
                .iter()
                .filter(|car| car.slot != first.slot && still_in(self, car))
                .collect();
            let behind = |car: &Car| distance(car.position, first.position);
            left.sort_by(|a, b| behind(b).total_cmp(&behind(a)));
            for car in left {
                lose(self, car.slot);
            }
            return said;
        }
        let mut best: Option<(u8, f32)> = None;
        for car in racers.iter().filter(|car| car.slot != first.slot) {
            if !still_in(self, car) {
                continue;
            }
            if f64::from(distance(car.position, first.position)) > far {
                lose(self, car.slot);
                continue;
            }
            let past = road.and_then(|road| ahead(car, &first, &road));
            if let Some(past) = past.filter(|&past| best.is_none_or(|(_, held)| held < past)) {
                best = Some((car.slot, past));
            }
        }
        if let Some((slot, _)) = best {
            if self.led.is_none_or(|(_, until)| now > until) {
                self.led = Some((slot, now + LEAD_HELD_MS));
                said.push(Verdict::Leads(slot));
            }
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(slot: u8, x: f32, speed: f32) -> Car {
        Car {
            slot,
            position: [x, 0.0, 0.0],
            forward: speed,
            velocity: [speed, 0.0, 0.0],
            heading: [1.0, 0.0],
        }
    }

    const METRIC: f64 = 300.0;
    const ROAD: Road = Road {
        point: [100.0, 0.0, 0.0],
        way: [1.0, 0.0],
    };

    #[test]
    fn a_racer_300_m_back_loses_once() {
        let mut judge = Judge::default();
        let cars = [car(0, 400.0, 40.0), car(1, 99.0, 30.0), car(2, 150.0, 30.0)];
        assert_eq!(
            judge.step(5000, 0, &cars, None, None, METRIC),
            [Verdict::Lost(1)]
        );
        assert_eq!(judge.step(5016, 0, &cars, None, None, METRIC), []);
        // The other units' 304.9.
        assert_eq!(Judge::default().step(5000, 0, &cars, None, None, 304.9), []);
    }

    #[test]
    fn the_farthest_ahead_takes_the_lead_and_holds_it_two_seconds() {
        let mut judge = Judge::default();
        let cars = [
            car(0, 100.0, 40.0),
            car(1, 104.0, 45.0),
            car(2, 110.0, 45.0),
        ];
        assert_eq!(
            judge.step(5000, 0, &cars, Some(ROAD), None, METRIC),
            [Verdict::Leads(2)]
        );
        // The room still says 0: the judge knows who leads.
        let passed = [
            car(0, 100.0, 40.0),
            car(1, 112.0, 45.0),
            car(2, 110.0, 45.0),
        ];
        assert_eq!(judge.step(7000, 0, &passed, Some(ROAD), None, METRIC), []);
        assert_eq!(
            judge.step(7001, 2, &passed, Some(ROAD), None, METRIC),
            [Verdict::Leads(1)]
        );
    }

    #[test]
    fn ahead_is_near_the_road_and_going_its_way() {
        let lead = car(0, 100.0, 40.0);
        assert_eq!(ahead(&car(1, 106.0, 45.0), &lead, &ROAD), Some(6.0));
        // Behind; past the 30 m; slower than 10; coming the other way.
        assert_eq!(ahead(&car(1, 96.0, 45.0), &lead, &ROAD), None);
        assert_eq!(ahead(&car(1, 131.0, 45.0), &lead, &ROAD), None);
        assert_eq!(ahead(&car(1, 106.0, 9.0), &lead, &ROAD), None);
        assert_eq!(ahead(&car(1, 106.0, -45.0), &lead, &ROAD), None);
        // A leader driving the road backward: ahead is the other way.
        let back = Car {
            forward: 40.0,
            velocity: [-40.0, 0.0, 0.0],
            heading: [-1.0, 0.0],
            ..lead
        };
        let rival = Car {
            forward: 45.0,
            velocity: [-45.0, 0.0, 0.0],
            ..car(1, 94.0, 0.0)
        };
        assert_eq!(ahead(&rival, &back, &ROAD), Some(6.0));
        // A leader standing: past the road's point, going its heading's way.
        let still = car(0, 98.0, 0.0);
        assert_eq!(ahead(&car(1, 107.0, 5.0), &still, &ROAD), Some(7.0));
        assert_eq!(ahead(&car(1, 95.0, 5.0), &still, &ROAD), None);
    }

    #[test]
    fn a_leader_gone_and_the_time_limit() {
        let mut judge = Judge::default();
        let cars = [car(1, 50.0, 30.0), car(3, 90.0, 30.0)];
        assert_eq!(
            judge.step(9000, 0, &cars, None, None, METRIC),
            [Verdict::Leads(1)]
        );
        // The limit: the others lose, the farthest from the leader first.
        let cars = [car(0, 0.0, 9.0), car(1, 90.0, 9.0), car(3, 10.0, 9.0)];
        assert_eq!(
            Judge::default().step(120_000, 1, &cars, Some(ROAD), limit_ms(1), METRIC),
            [Verdict::Lost(0), Verdict::Lost(3)]
        );
        assert_eq!(limit_ms(0), None);
    }

    #[test]
    fn a_series_ends_with_one_player_at_the_points() {
        assert_eq!([1, 2, 3, 4, 0].map(points), [10, 6, 3, 0, 0]);
        let over = |held: &[u8], setting| series_over(held.iter().copied(), setting);
        assert!(over(&[10, 6], 0));
        assert!(!over(&[10, 6], 1));
        // A tie at the top goes on; Unlimited never ends.
        assert!(!over(&[20, 20], 1));
        assert!(over(&[30, 20], 1));
        let tied = |held: &[u8], setting| overtime(held.iter().copied(), setting);
        assert!(tied(&[20, 20], 1) && !tied(&[30, 20], 1));
        assert!(!tied(&[10, 10], 1) && !tied(&[250, 250], 6));
        assert!(!over(&[250, 6], 6));
    }

    #[test]
    fn the_next_outrun_is_on_another_track_the_winner_on_the_pole() {
        for seed in [1u32, 0x1234_5679, 0x8765_4321, 77] {
            for track in TRACKS {
                let next = next_track(seed, track);
                assert!(TRACKS.contains(&next) && next != track);
            }
            let slots = [2u8, 0, 1, 3];
            let roles = grid(seed, &slots, Some(1));
            assert_eq!(roles[2], 1);
            let mut sorted = roles.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, [1, 2, 3, 4]);
            // Another console's order of the same players: the same places.
            let other = grid(seed, &[1, 0, 2, 3], Some(1));
            assert_eq!(
                [other[2], other[1], other[0], other[3]],
                [roles[0], roles[1], roles[2], roles[3]]
            );
        }
        // The first race, or its winner gone: each on its own slot.
        assert_eq!(grid(9, &[0, 2], None), [1, 3]);
        assert_eq!(grid(9, &[0, 2], Some(1)), [1, 3]);
    }
}
