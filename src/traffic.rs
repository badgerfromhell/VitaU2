//! Traffic (item 84): the ordinary cars on Bayview's streets, in free roam
//! and its races, and on a drag strip's race file (`traffic_drag`, the
//! push's group 42), as `tools/research-traffic/TRAFFIC.md` read them out of
//! the executable, checked against it on 2026-09-29.
//!
//! The spacing is read at the race's traffic level (`0x418240` on
//! `0x89E7A8`): level 1 the zone's `+0x30`, 2 its `+0x34`, 3 its `+0x38`,
//! free roam's level 3. Free roam drives `RoutesFreeRoam.bin` with
//! `0x42E9F0` outside race-route mode (`traffic_race::place`, the walk along
//! the routes' point order); a race drives its own file ([`RaceFile`], the
//! push's groups 42 and 45): the world's start scatters the cars
//! (`0x42E2C0`, a drag's row `0x42E4A0`), and from the go the recycler
//! places by race coordinate, `0x42E9F0` in race-route mode
//! (`traffic_race`) or `0x42E620` in a drag (`traffic_drag`). The rows see
//! the racers (`0x6148E0` reads the world's object list).
//!
//! **The original's**:
//! - 16 cars in free roam: track 4000's record at traffic level 3
//!   (`0x540565`, `0x4FE9F0`), of the 15 records with `+0x844 = 2`
//!   ([`models`]); the ambulance, fire truck and bus have a cap of 0 in
//!   every region and never drive.
//! - The model streamer (`0x412950`), every 5 s: at most 7 models resident,
//!   each with one skin drawn when it loads, which all its cars wear; a model
//!   that has served more cars than `max(cap, 4)` goes once it is 6 s old and
//!   nobody drives it, unless the region keeps it.
//! - The recycler (`0x42F910`), every second: one car, round robin, that is
//!   not driving or is farther than 250 m from the player, placed again by
//!   walking 250 m along the roads from the player (ahead only when the
//!   player is at 55 mph; else ahead or behind, half each), point by point
//!   out to 500 m, never within 250 m of the player, keeping the region's
//!   spacing from every other car (`0x42E9F0`, `0x418110`, `0x418240`); half
//!   of them drive the walk's way. No zone under the player, no placing.
//! - The mover (`TrafficMover`, `0x408820`): a bicycle about the rear axle,
//!   the speed from the gas and brake tables, 55 mph at most; the steering
//!   moves at 360 degrees a second to 45 either way (`0x405990`).
//! - Following (`0x424CB0`): the top speed while the car ahead is more than
//!   30 m off, 6 m/s from there to 15 m, and a stop inside 15 m.
//! - The driver (`traffic_driver`, R4): the think every `2n` frames
//!   (`0x429D90`), the goal's controls (`0x41C380`) and the shared driver
//!   (`0x421030`) in the traffic mover's control mode 3, its steering word,
//!   gas and brake handed to the mover.
//! - A touch wakes a car onto the mellow mover (mover 3, `MeloMvr`, N80,
//!   `traffic_struck`): the full car's rigid body of its record's mass and
//!   tensor (1.8 t, the bus 6.5 t) on four wheels, in the world's, the
//!   props' and the other cars' contact, its controller and driver driving
//!   it on. A hit past 30, or a push to under 1 m/s while it wants more,
//!   stops it where it stands (target 0, the full brake, its lamps lit)
//!   until the recycler takes it: no timer gives it back its lane.
//! - The pose (`0x5F5010`, `0x5F49F0`): after each step the car stands on
//!   the ground under its four wheels, tilted to it ([`fit`]).
//!
//! **Ours**, and labelled so: the driver's path from the lane walk
//! (`traffic_driver`'s own list); behind Developer > Streaming > Traffic
//! driver, Ours, the port's earlier law, a pure pursuit toward a point ahead
//! on the lane and a band around the lane's speed; the distance
//! to the player measured straight rather than along the roads; with the
//! cars' contact switched off (Developer), the impulse between the player's
//! box and a car's, the player's side taken as the props take it
//! (`0x5A0B00`); a struck car's props met as the player's car meets them
//! (`props`); a struck car over a road not loaded held where it stands and
//! not drawn, as a driving one is; the following and the lane changes are
//! `traffic_avoid`'s (N59a), the
//! intersections' yields `traffic_junction`'s (N59b); the pose's fit only within
//! [`FIT_REACH`] of the player, a car farther off level on the road under its
//! middle.

use crate::ai_mellow::Mellow;
use crate::car_contact::Record;
use crate::car_shadow::Plane;
use crate::chassis_contact::CarState;
use crate::props::CarBody;
use crate::shops::Zone;
use crate::traffic_drag::Near;
use crate::traffic_horn::{Horn, HornCall};
use crate::traffic_lanes::{race_delta, Network, Place};
use crate::traffic_struck::Service;

/// 55 mph, `0x7845A4`.
pub const TOP_SPEED: f32 = 24.5865;
/// `0x7E95D0` and `0x7E95E0` (the tables at `0x7EA03C` and `0x7EA050`):
/// m/s2 at 0, 1/3, 2/3 and all of [`TOP_SPEED`], linear between.
const ACCELERATION: [f32; 4] = [3.5762, 2.6822, 2.0116, 1.3411];
const BRAKING: [f32; 4] = [6.7054, 13.4108, 20.1162, 26.8216];
/// A steer angle under this share of the wheelbase drives straight,
/// `0x78425C`.
const STRAIGHT: f32 = 0.01;
/// `0x78429C`: a car this far from the player is recycled, and none is
/// placed nearer.
pub const RECYCLE_DISTANCE: f32 = 250.0;
/// `0x7E9720`: how far the placement walks before it looks.
const PLACE_WALK: f32 = 250.0;
/// `0x783BA8`: how far out it looks.
const PLACE_REACH: f32 = 500.0;
/// The most points it looks at (`0x42E9F0`).
const PLACE_POINTS: usize = 100;
/// `0x783BA0`.
const RECYCLE_PERIOD: f32 = 1.0;
/// `0x783BBC`.
const STREAMER_PERIOD: f32 = 5.0;
/// `0x783CD8`.
const MODEL_AGE: f32 = 6.0;
/// `0x412950`: fewer than this resident, one more loads.
const MODELS_RESIDENT: usize = 7;
/// Free roam's track and traffic level (`0x540565`) and the most cars
/// (`0x4FE9F0`).
const FREE_ROAM_TRACK: i16 = 4000;
const FREE_ROAM_LEVEL: usize = 3;
pub const MOST_CARS: usize = 16;
/// The Traffic row's most (ours): the original holds its counts to
/// [`MOST_CARS`].
pub const MOST_CARS_SETTING: usize = 24;
/// The traffic regions' zones in `PathsFreeRoam.bin`.
pub const REGION_ZONE: u32 = 16;
/// The spacing pairs at `+0xA8C` of GLOBALB's AI block `0x34B00`.
const SPACING_CHUNK: u32 = 0x0003_4B00;
const SPACING_AT: usize = 0xA8C;
const TRACK_CHUNK: u32 = 0x0003_4201;
const TRACK_RECORD: usize = 0x128;

// Ours.
/// How far the road's surface may stand from the route's height and still
/// take a driving car.
const SNAP_REACH: f32 = 1.5;
/// Where nothing lies within [`SNAP_REACH`] of the route's height, the
/// nearer of the roads under and over it within this (ours). The routes'
/// lines stand 1.5 to 2.5 m off the drawn road in six places of Bayview
/// (`trafficground`: the hills in records 37 and 40, under record 56's
/// bridge deck, records 141, 145 and 203), and a car there stood on the
/// line, floating or sunk (run 0133 marks 1 and 4). Within 3 m every lane
/// of the network finds its road, and none moves where the first reach
/// finds one.
const SNAP_FALLBACK: f32 = 3.0;
/// A car the player drives straight at flashes its headlamps (ours; the
/// original's traffic sounds its horn, T5.3): off and on
/// four times in a second, the player within this reach and closing at
/// least this fast, the two paths passing within this much of each other
/// within the time, and not again for the rest.
const FLASH_REACH: f32 = 70.0;
const FLASH_CLOSING: f32 = 8.0;
const FLASH_MISS: f32 = 2.5;
const FLASH_WITHIN: f32 = 4.0;
pub const FLASH_SECONDS: f32 = 1.0;
const FLASH_PERIOD: f32 = 0.25;
const FLASH_REST: f32 = 6.0;
/// How far from the player a car is fitted to the ground under its four
/// wheels (ours: four ground queries a car a frame, for the cars near enough
/// for their tilt to show).
pub const FIT_REACH: f32 = 150.0;
/// `0x784D28`: the four wheels' mean.
const QUARTER: f32 = 0.25;
/// Before the player's tracker has a node ([`Traffic::player_point`]): the
/// reach of the nearest traffic point the placement starts from (ours).
const PLAYER_REACH: f32 = 60.0;

/// A traffic car's descriptor kind (`traffic_struck::TRAFFIC_KIND`).
const TRAFFIC_KIND: u32 = crate::traffic_struck::TRAFFIC_KIND;

/// A traffic model: its record's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub name: String,
    /// Its record's index in `CarTypeInfo` (`[[C+0x10]]`, the car type):
    /// the taxis' 0x1F and 0x22 play no stereo (`0x476580`).
    pub type_index: usize,
    /// `+0x880`, `+0xD9` of them: the skins it wears (`<CAR>_SKIN<k>`).
    pub skins: Vec<u8>,
    /// `+0x854 + region` and `+0x859 + region`.
    pub caps: [u8; 5],
    pub keep: [bool; 5],
    /// `+0x220`, tonnes, in kilograms.
    pub mass: f32,
    /// The wheels' `+0x00` (x) of the front left less the rear right's, and
    /// the rear's (`P[+0x10] - P[+0xA0]`, `P[+0xA0]`, `0x408820`).
    pub wheelbase: f32,
    pub rear: f32,
    /// Each wheel's x, lateral (`+0x1C`), radius (`+0x10`) and ride height
    /// (`+0x08`).
    pub wheels: [[f32; 4]; 4],
    /// Each wheel's point, `+0x00`, `+0x04` and `+0x08` of its block
    /// (`record+0x120 + 0x30 i`, the physics block's `+0x10 + 0x30 i`), the
    /// front left, front right, rear right and rear left, as the ground fit
    /// reads them (`0x5F49F0`).
    pub points: [[f32; 3]; 4],
    /// The centre of gravity, the physics block's first three floats
    /// (`record+0x110`).
    pub cog: [f32; 3],
    /// How far its origin stands above the road: the wheels' radius less
    /// their ride height, as the player's (`ground_offset_of`).
    pub lift: f32,
    /// The body's box, half extents and centre, in the car's frame; the
    /// runtime sets it from the model's faces.
    pub half: [f32; 3],
    pub centre: [f32; 3],
    /// The physics block's `+0x270` (`record+0x380`): the simple driver's
    /// scale on its steering word (`car.ptr20.float270`, `0x421E8C`; `ptr20`
    /// is the block at `record+0x110`, as its `+0x110` mass and `+0x260`
    /// drag show, R4's context acceleration). 1 on every traffic record,
    /// 1.15 to 1.25 on the racers'.
    pub steer_scale: f32,
    /// The mellow mover's lanes out of its record (`MeloMvr`'s `carinfo`,
    /// the stock gearbox), for a struck car (N80).
    pub mellow: Option<crate::ai_mellow::MellowSpec>,
    /// Its rating on 0 to 10 (`0x5B6990(1, -1)`), the mellow wheels'
    /// sliding grip.
    pub rating: f32,
    /// Its collection's tuning (`0x5D4650`, `0x5D4600`, the drive curve
    /// `0x5B5380`), made as a racer's from its record: its class, its SUV
    /// byte (`+0x88A`) and its stock drive curve. The lanes' speeds the goal
    /// reads do not depend on it (`0x422780`).
    pub tuning: Option<crate::ai_route::CollectionTuning>,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The payload of the first top-level chunk `id` of GLOBALB.
fn chunk(globalb: &[u8], id: u32) -> Option<(usize, usize)> {
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let (this, size) = (u32_at(globalb, at)?, u32_at(globalb, at + 4)? as usize);
        let next = at.checked_add(8)?.checked_add(size)?;
        if next > globalb.len() {
            return None;
        }
        if this == id {
            return Some((at + 8, size));
        }
        at = next;
    }
    None
}

/// The 15 traffic models, in record order.
pub fn models(globalb: &[u8]) -> Vec<Model> {
    let Some(base) = crate::car_suspension::car_table_base(globalb) else {
        return Vec::new();
    };
    let normalisers = crate::car_ratings::Normalisers::parse(globalb);
    let mut out = Vec::new();
    for index in 0..64 {
        let record = base + index * crate::car_suspension::RECORD_STRIDE;
        let Some(name) = globalb.get(record..record + 0x10) else {
            break;
        };
        let name = String::from_utf8_lossy(name.split(|&byte| byte == 0).next().unwrap_or(&[]))
            .into_owned();
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        {
            break;
        }
        if u32_at(globalb, record + 0x844) != Some(2) {
            continue;
        }
        let count = usize::from(globalb.get(record + 0xD9).copied().unwrap_or(1).max(1));
        let skins = (0..count)
            .filter_map(|k| globalb.get(record + 0x880 + k).copied())
            .collect();
        let byte = |at: usize| globalb.get(at).copied().unwrap_or(0);
        let wheel = |w: usize| {
            let entry = record + 0x120 + 0x30 * w;
            [
                f32_at(globalb, entry).unwrap_or(0.0),
                f32_at(globalb, entry + 0x1C).unwrap_or(0.0),
                f32_at(globalb, entry + 0x10).unwrap_or(0.3),
                f32_at(globalb, entry + 0x08).unwrap_or(0.0),
            ]
        };
        let wheels = [wheel(0), wheel(1), wheel(2), wheel(3)];
        let point = |w: usize| {
            let entry = record + 0x120 + 0x30 * w;
            std::array::from_fn(|axis| f32_at(globalb, entry + 4 * axis).unwrap_or(0.0))
        };
        let bytes = globalb.get(record..record + crate::car_suspension::RECORD_STRIDE);
        let mellow =
            bytes.and_then(|bytes| crate::ai_mellow::MellowSpec::from_record(bytes, 0x2C0));
        let readouts = match (bytes, normalisers.as_ref()) {
            (Some(bytes), Some(n)) => crate::car_ratings::readouts(bytes, 0x2C0, 0, n),
            _ => None,
        };
        let rating = match (readouts.as_ref(), normalisers.as_ref()) {
            (Some(r), Some(n)) => crate::car_ratings::rating_of_ten(r.rating, n) as f32,
            _ => 0.0,
        };
        let tuning = bytes.zip(readouts.as_ref()).and_then(|(bytes, r)| {
            let (values, end) = crate::car_ratings::drive_acceleration(bytes, 0x2C0)?;
            Some(crate::ai_racer::collection_tuning(
                usize::from(r.class),
                bytes.get(0x88A).is_some_and(|&byte| byte != 0),
                crate::ai_planner::Curve {
                    min: 0.0,
                    reciprocal: (63.0 / end) as f32,
                    values: values.iter().map(|&v| v as f32).collect(),
                },
            ))
        });
        let half_length = 0.5 * (wheels[0][0] - wheels[3][0]) + 1.0;
        let half_width = wheels.iter().map(|w| w[1].abs()).fold(0.0f32, f32::max) + 0.05;
        out.push(Model {
            name,
            type_index: index,
            skins,
            caps: std::array::from_fn(|r| byte(record + 0x854 + r)),
            keep: std::array::from_fn(|r| byte(record + 0x859 + r) != 0),
            mass: f32_at(globalb, record + 0x220).unwrap_or(1.8) * 1000.0,
            wheelbase: wheels[0][0] - wheels[3][0],
            rear: wheels[3][0],
            lift: wheels.iter().map(|w| w[2] - w[3]).sum::<f32>() / 4.0,
            wheels,
            points: [point(0), point(1), point(2), point(3)],
            cog: std::array::from_fn(|axis| {
                f32_at(globalb, record + 0x110 + 4 * axis).unwrap_or(0.0)
            }),
            half: [half_length, half_width, 0.75],
            centre: [0.5 * (wheels[0][0] + wheels[3][0]), 0.0, 0.75],
            steer_scale: f32_at(globalb, record + 0x110 + 0x270).unwrap_or(1.0),
            mellow,
            rating,
            tuning,
        });
    }
    out
}

/// Free roam's traffic count: track 4000's `+0xEC + direction + 2 level`,
/// at level 3 and direction 0, held to [`MOST_CARS`] (`0x4FE9F0`).
pub fn free_roam_count(globalb: &[u8]) -> Option<usize> {
    table_count(globalb, FREE_ROAM_TRACK, FREE_ROAM_LEVEL, false)
}

/// A race's traffic count (`0x4FE9F0`, R5): none at setting 0, without
/// reading the track; else the track's signed byte at `+0xEC + 2 setting +
/// direction`, a negative none, held to [`MOST_CARS`]. Run 0146 ("feels like
/// its too much"): every race ran free roam's count until this.
pub fn race_count(globalb: &[u8], track: i16, setting: u8, backward: bool) -> Option<usize> {
    if setting == 0 {
        return Some(0);
    }
    table_count(globalb, track, usize::from(setting), backward)
}

fn table_count(globalb: &[u8], track: i16, level: usize, backward: bool) -> Option<usize> {
    let record = track_record(globalb, track)?;
    let count = *globalb.get(record + 0xEC + 2 * level + usize::from(backward))? as i8;
    Some(usize::try_from(count).unwrap_or(0).min(MOST_CARS))
}

/// Track `track`'s record in GLOBALB's `0x34201`.
fn track_record(globalb: &[u8], track: i16) -> Option<usize> {
    let (payload, size) = chunk(globalb, TRACK_CHUNK)?;
    let mut record = payload;
    while record + TRACK_RECORD <= payload + size {
        let number =
            i16::from_le_bytes(globalb.get(record + 0x8A..record + 0x8C)?.try_into().ok()?);
        if number == track {
            return Some(record);
        }
        record += TRACK_RECORD;
    }
    None
}

/// A race's own routes file as the traffic places on it (the push's groups
/// 42 and 45): the share placed against the race (`+0x108 + 4 level`,
/// `0x42E664`); whether it is a drag (`0x89E7D8`); whether the pre-go rule
/// applies (`(i8) +0xF4 + dir == 0`), its reach past the start
/// (`+0xF8 + 4 dir`) and the start scatter's spacing (`+0x100 + 4 dir`),
/// from the track record (`0x418110`, `0x42E2C0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceFile {
    pub oncoming: f32,
    pub drag: bool,
    pub pre_go: bool,
    pub go_reach: f32,
    pub scatter: f32,
}

impl RaceFile {
    /// The recycler's period (`0x4098D0`): 0.3 s in a drag, else 1.0.
    pub fn period(&self) -> f32 {
        if self.drag {
            crate::traffic_drag::PERIOD
        } else {
            RECYCLE_PERIOD
        }
    }
}

/// Track `track`'s [`RaceFile`] at `level` and way, `drag` false (the
/// caller sets it). 4001: 0.5, the pre-go rule, 500 m, 31 m; 4201: 100 m.
pub fn track_traffic(globalb: &[u8], track: i16, level: usize, backward: bool) -> Option<RaceFile> {
    let record = track_record(globalb, track)?;
    let dir = usize::from(backward);
    Some(RaceFile {
        oncoming: f32_at(globalb, record + 0x108 + 4 * level)?,
        drag: false,
        pre_go: *globalb.get(record + 0xF4 + dir)? as i8 == 0,
        go_reach: f32_at(globalb, record + 0xF8 + 4 * dir)?,
        scatter: f32_at(globalb, record + 0x100 + 4 * dir)?,
    })
}

/// The nine spacing pairs, metres (`0x418240`).
pub fn spacing(globalb: &[u8]) -> Option<[[f32; 2]; 9]> {
    let (payload, _) = chunk(globalb, SPACING_CHUNK)?;
    let at = payload + SPACING_AT;
    let mut out = [[0.0f32; 2]; 9];
    for (index, pair) in out.iter_mut().enumerate() {
        *pair = [
            f32_at(globalb, at + 8 * index)?,
            f32_at(globalb, at + 8 * index + 4)?,
        ];
    }
    Some(out)
}

/// The acceleration or braking table at `speed` (`0x5764D0`).
fn table(values: &[f32; 4], speed: f32) -> f32 {
    let x = (speed / TOP_SPEED * 3.0).clamp(0.0, 3.0);
    let index = (x.floor() as usize).min(2);
    let t = x - index as f32;
    values[index] + (values[index + 1] - values[index]) * t
}

/// The kinematic traffic car, `TrafficMover::Update` (`0x408820`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mover {
    pub position: [f32; 2],
    pub heading: f32,
    pub speed: f32,
}

impl Mover {
    /// One step: the position about the rear axle on the steer, then the
    /// speed from the gas and brake, held to 0 and [`TOP_SPEED`]. Returns the
    /// yaw rate.
    pub fn step(
        &mut self,
        steer: f32,
        gas: f32,
        brake: f32,
        wheelbase: f32,
        rear: f32,
        dt: f32,
    ) -> f32 {
        let distance = self.speed * dt;
        let (sin, cos) = self.heading.sin_cos();
        let mut turned = 0.0;
        if steer.abs() < STRAIGHT * wheelbase {
            self.position[0] += cos * distance;
            self.position[1] += sin * distance;
        } else {
            let rear_axle = [self.position[0] + cos * rear, self.position[1] + sin * rear];
            let radius = wheelbase / steer;
            let centre = [rear_axle[0] - sin * radius, rear_axle[1] + cos * radius];
            turned = distance / radius;
            let (turn_sin, turn_cos) = turned.sin_cos();
            let from = [self.position[0] - centre[0], self.position[1] - centre[1]];
            self.position = [
                centre[0] + turn_cos * from[0] - turn_sin * from[1],
                centre[1] + turn_sin * from[0] + turn_cos * from[1],
            ];
            self.heading += turned;
        }
        self.speed +=
            gas * table(&ACCELERATION, self.speed) * dt - brake * table(&BRAKING, self.speed) * dt;
        self.speed = self.speed.clamp(0.0, TOP_SPEED);
        if dt > 0.0 {
            turned / dt
        } else {
            0.0
        }
    }
}

/// What a car is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// Not placed, or parked: not drawn.
    Idle,
    Driving,
    /// Struck (N80): on the mellow mover, its body in [`Traffic::struck`];
    /// its velocity and spin as its body last left them.
    Struck {
        velocity: [f32; 3],
        spin: [f32; 3],
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    pub model: usize,
    pub skin: u8,
    pub place: Place,
    pub position: [f32; 3],
    pub heading: f32,
    pub speed: f32,
    pub steer: f32,
    pub state: State,
    pub braking: bool,
    /// The body's axes in the world, forward, left and up (`car+0x90`'s
    /// rows, `0x5F49F0`): level at its heading, or fitted to the ground
    /// under its wheels.
    pub axes: [[f32; 3]; 3],
    /// Whether the road under it is loaded. A car whose road is not
    /// resident drives on its route's line and is not drawn ([`Car::drawn`]),
    /// as the road it would stand on is not (ours; run 0133 mark 1, "Floating
    /// car ... right here above me").
    pub on_road: bool,
    /// Seconds left of its headlamps' flash, and before it may flash again
    /// ([`FLASH_SECONDS`], ours).
    pub flash: f32,
    pub flash_rest: f32,
    /// `+0x948`: the tick of the pedal's last brake past 0.05, which
    /// [`Car::braking`] (`+0x944`) is read from (`traffic_struck::brake_lamp`).
    pub brake_stamp: u32,
    /// Its race coordinate on a race's own file (the push's group 42): its
    /// place's points' `+0x08`, interpolated (`Network::coord`). Ours: it
    /// stands for the car's `+0x8FC` from the race route's projection
    /// (`0x5DA410`), exact at the points; 0 on free roam's file.
    pub coord: f32,
}

impl Car {
    fn idle() -> Self {
        Self {
            model: 0,
            skin: 1,
            place: Place {
                route: 0,
                segment: 0,
                along: 0.0,
                forward: true,
                lane: 2,
            },
            position: [0.0; 3],
            heading: 0.0,
            speed: 0.0,
            steer: 0.0,
            state: State::Idle,
            braking: false,
            axes: level(0.0),
            on_road: false,
            flash: 0.0,
            flash_rest: 0.0,
            brake_stamp: 0,
            coord: 0.0,
        }
    }

    pub fn shown(&self) -> bool {
        self.state != State::Idle
    }

    /// Shown, and on a road that is loaded: what the views draw.
    pub fn drawn(&self) -> bool {
        self.shown() && self.on_road
    }

    /// Whether its headlamps are lit now: always but in a flash's dark
    /// quarters, off first.
    pub fn headlamps_lit(&self) -> bool {
        self.flash <= 0.0 || ((FLASH_SECONDS - self.flash) / (FLASH_PERIOD * 0.5)) as i32 % 2 == 1
    }

    /// Its velocity in the ground plane.
    pub fn velocity(&self) -> [f32; 2] {
        match self.state {
            State::Struck { velocity, .. } => [velocity[0], velocity[1]],
            _ => [
                self.heading.cos() * self.speed,
                self.heading.sin() * self.speed,
            ],
        }
    }

    /// The matrix from its model to the world, column-major as the
    /// renderer's: on its axes, standing at its position.
    pub fn matrix(&self) -> [f32; 16] {
        let [forward, left, up] = self.axes;
        [
            forward[0],
            forward[1],
            forward[2],
            0.0,
            left[0],
            left[1],
            left[2],
            0.0,
            up[0],
            up[1],
            up[2],
            0.0,
            self.position[0],
            self.position[1],
            self.position[2],
            1.0,
        ]
    }
}

/// A car's axes standing level at `heading`.
pub fn level(heading: f32) -> [[f32; 3]; 3] {
    let (sin, cos) = heading.sin_cos();
    [[cos, sin, 0.0], [-sin, cos, 0.0], [0.0, 0.0, 1.0]]
}

/// The road under `point` for a car on a route's line at `line` (ours): the
/// highest surface within [`SNAP_REACH`] of the line, else the nearer of the
/// highest under it and the highest over it within [`SNAP_FALLBACK`]; `None`
/// where nothing that near is loaded. `ground` is
/// [`Traffic::update`]'s.
fn road_under(
    ground: &mut dyn FnMut([f32; 2], f32) -> Option<f32>,
    point: [f32; 2],
    line: f32,
) -> Option<f32> {
    let first = ground(point, line + SNAP_REACH);
    if let Some(surface) = first.filter(|surface| *surface >= line - SNAP_REACH) {
        return Some(surface);
    }
    let below = first.filter(|surface| *surface >= line - SNAP_FALLBACK);
    let above = ground(point, line + SNAP_FALLBACK).filter(|surface| *surface > line + SNAP_REACH);
    match (below, above) {
        (Some(below), Some(above)) => Some(if line - below <= above - line {
            below
        } else {
            above
        }),
        (below, above) => below.or(above),
    }
}

/// The original's fit of a car to the ground under its four wheels
/// (`0x5F49F0`, which `0x5F5010` runs after each traffic step, TRAFFIC.md
/// T4.2): each wheel's point turned by the heading about the centre of
/// gravity's place, the ground under each (`0x5E72E0`, here `ground`); with
/// all four found, forward is the two sides' front less rear, left the two
/// axles' left less right, each made unit, and up their cross; the centre of
/// gravity stands the wheels' mean ground and, over up's height, their mean
/// radius less height and its own height over it. The car is drawn at the
/// centre of gravity less its offset, unturned (`0x5F5010`). `origin` is
/// where it is drawn; the drawn origin's height and the axes, or `None` when
/// a wheel has no ground.
pub fn fit(
    model: &Model,
    origin: [f32; 2],
    heading: f32,
    ground: &mut dyn FnMut([f32; 2]) -> Option<f32>,
) -> Option<(f32, [[f32; 3]; 3])> {
    let radii = std::array::from_fn(|index| model.wheels[index][2]);
    fit_points(&model.points, radii, model.cog, origin, heading, ground)
}

/// [`fit`] on a body's own wheel points (`+0x10 + 0x30 i` of its physics
/// block), radii (`+0x20 + 0x30 i`) and centre of gravity (`+0x00`):
/// `0x5F49F0` for any car, a belt racer's resident pose too (`0x5F5010`
/// from `0x59EC80`, item 199).
pub fn fit_points(
    wheel_points: &[[f32; 3]; 4],
    radii: [f32; 4],
    cog: [f32; 3],
    origin: [f32; 2],
    heading: f32,
    ground: &mut dyn FnMut([f32; 2]) -> Option<f32>,
) -> Option<(f32, [[f32; 3]; 3])> {
    let (sin, cos) = heading.sin_cos();
    let centre = [origin[0] + cog[0], origin[1] + cog[1]];
    let mut points = [[0.0f32; 3]; 4];
    let mut sum_ground = 0.0;
    let mut sum_lift = 0.0;
    for (index, point) in wheel_points.iter().enumerate() {
        let at = [
            centre[0] + cos * point[0] - sin * point[1],
            centre[1] + sin * point[0] + cos * point[1],
        ];
        let height = ground(at)?;
        points[index] = [at[0], at[1], height];
        sum_ground += height;
        sum_lift += radii[index] - point[2];
    }
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let add = |a: [f32; 3], b: [f32; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
    let unit = |v: [f32; 3]| {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        (length > 1.0e-6).then(|| [v[0] / length, v[1] / length, v[2] / length])
    };
    let [front_left, front_right, rear_right, rear_left] = points;
    let forward = unit(add(
        sub(front_left, rear_left),
        sub(front_right, rear_right),
    ))?;
    let left = unit(add(
        sub(front_left, front_right),
        sub(rear_left, rear_right),
    ))?;
    let up = [
        forward[1] * left[2] - forward[2] * left[1],
        forward[2] * left[0] - forward[0] * left[2],
        forward[0] * left[1] - forward[1] * left[0],
    ];
    if up[2].abs() < 1.0e-3 {
        return None;
    }
    let centre_height = sum_ground * QUARTER + (sum_lift * QUARTER + cog[2]) / up[2].abs();
    Some((centre_height - cog[2], [forward, left, up]))
}

/// The road's plane under a car of `model` that [`fit`], or its level stand
/// under the middle, put at `position` on `axes`: [`fit_points`] read
/// backwards, the four wheels' mean point at their mean ground and the plane
/// across the up axis.
fn stand_of(model: &Model, position: [f32; 3], heading: f32, axes: &[[f32; 3]; 3]) -> Plane {
    let up = axes[2];
    let rise = up[2].abs().max(1.0e-3);
    let (sin, cos) = heading.sin_cos();
    let mean: [f32; 2] =
        std::array::from_fn(|axis| model.points.iter().map(|p| p[axis]).sum::<f32>() * QUARTER);
    Plane {
        point: [
            position[0] + model.cog[0] + cos * mean[0] - sin * mean[1],
            position[1] + model.cog[1] + sin * mean[0] + cos * mean[1],
            position[2] + model.cog[2] - (model.lift + model.cog[2]) / rise,
        ],
        slope: [-up[0] / rise, -up[1] / rise],
    }
}

/// A model the streamer has resident.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Resident {
    model: usize,
    skin: u8,
    loaded_at: f32,
    /// Cars that have taken it since it loaded (`+0x90C`).
    served: u32,
    marked: bool,
}

/// The player, as the traffic sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub position: [f32; 2],
    /// Its height, for the horn's reach in three dimensions (`0x475B30`).
    pub height: f32,
    pub velocity: [f32; 2],
    pub heading: f32,
    /// Its body's half length and width, as the rows read a car's bounds
    /// (`traffic_avoid`, `0x5AACD0`).
    pub half: [f32; 2],
}

/// What the world gives a struck car on the mellow mover (N80; items 97
/// and 142: run 0060's "cars hit go out of the world through collidable
/// objects" and run 0103's tyres in the road were the port's sliding box).
pub trait StruckWorld {
    /// The ground under `point` for car `index` (`0x5E72E0`, the query the
    /// wheels of every physical car make), its height and normal.
    fn under(&self, index: usize, point: [f32; 3]) -> Option<(f32, [f32; 3])>;
    /// The severities (`+0x60`) of the contact records car `index`'s pairs
    /// with the other cars keep now (N10 c, `car_contact::Record`).
    fn records(&self, index: usize, out: &mut Vec<f32>);
    /// The step's start, before the mover's frame (`0x593210`).
    fn begin(&mut self, index: usize, start: &CarState, wheels: usize, interval: f32);
    /// The world's contact for every struck car stepped this frame at
    /// once (`0x5FFA50`'s one list, `chassis_contact::step_together`), in
    /// `cars`' order, whatever parts of it may on `run`'s threads; then
    /// [`Self::contact`] takes each car's. None without a world.
    fn world_contact(&mut self, _cars: &[StruckTurn], _run: Runner<'_>) {}
    /// The car's contact with the world over the step (O1, `0x5FFA50`,
    /// the player's own `chassis_contact`), as [`Self::world_contact`]
    /// left it, and with the props.
    fn contact(
        &mut self,
        index: usize,
        state: &CarState,
        wheels: usize,
        body: &CarBody,
    ) -> StruckHit;
    /// Car `index` left the mellow mover (placed again, parked or taken
    /// off): its contact's pairs forgotten.
    fn release(&mut self, index: usize);
    /// `0x604740`'s test at car `index`'s place `at` (`no_ground`): the
    /// section's grid attached and no ground polygon of it at the place, a
    /// metre east of it nor a metre north. None without a world.
    fn off_every_polygon(&self, _index: usize, _at: [f32; 2]) -> bool {
        false
    }
    /// `0x5E7E80` at car `index`'s place `at`: a ground polygon of the
    /// section's grid there, at any height.
    fn polygon_at(&self, _index: usize, _at: [f32; 2]) -> bool {
        false
    }
    /// `0x5E72E0` from car `index`'s own point `at` (`0x5ECBA0`,
    /// `world_ground::original_height`): the height of the ground polygon
    /// the original's query takes there. None without a world.
    fn original_height(&self, _index: usize, _at: [f32; 3]) -> Option<f32> {
        None
    }
}

/// A struck car for the world's contact: its index, its state after its
/// mover's frame and its wheels down.
#[derive(Clone, Copy, Debug)]
pub struct StruckTurn {
    pub index: usize,
    pub state: CarState,
    pub wheels: usize,
}

/// The world's answer to a struck car's step.
#[derive(Clone, Copy, Debug, Default)]
pub struct StruckHit {
    /// The body's state after the world's events, when one acted.
    pub state: Option<CarState>,
    /// The last event's point, for its world record.
    pub point: Option<[f32; 3]>,
    /// What the props it struck gave back, as the player's car takes it.
    pub delta_velocity: [f32; 2],
    pub delta_yaw_rate: f32,
    pub push: [f32; 2],
    pub turn: f32,
}

/// No world: no ground under anything, no contact (the tests' and a frame
/// before the world is loaded).
pub struct NoWorld;

impl StruckWorld for NoWorld {
    fn under(&self, _: usize, _: [f32; 3]) -> Option<(f32, [f32; 3])> {
        None
    }
    fn records(&self, _: usize, _: &mut Vec<f32>) {}
    fn begin(&mut self, _: usize, _: &CarState, _: usize, _: f32) {}
    fn contact(&mut self, _: usize, _: &CarState, _: usize, _: &CarBody) -> StruckHit {
        StruckHit::default()
    }
    fn release(&mut self, _: usize) {}
}

/// The ground a struck car's wheels stand on.
struct CarGround<'a> {
    world: &'a dyn StruckWorld,
    index: usize,
}

impl crate::ai_mellow::Ground for CarGround<'_> {
    fn under(&self, point: [f32; 3]) -> Option<(f32, [f32; 3])> {
        self.world.under(self.index, point)
    }
}

/// A struck car's body and its controller's state (N80, `traffic_struck`).
#[derive(Clone, Debug, Default)]
pub struct StruckCar {
    /// Its body on the mellow mover; made at its first frame from
    /// [`StruckCar::woken`].
    pub body: Option<Mellow>,
    /// The state its pair left it in, until its body is made.
    pub woken: Option<CarState>,
    /// `+0x710`: stopped (`0x408DE0`), until it is placed again.
    pub stopped: bool,
    /// Its contact record with the world (ours, as the racers'
    /// `face_record`; `0x5A9430`), its ticks on the traffic's clock.
    pub world_record: Option<Record>,
    /// Its wheels down at its last step.
    pub wheels: usize,
}

/// What an update did, for the log.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub placed: u32,
    pub failed: u32,
    pub parked: u32,
    pub struck: u32,
    /// Struck cars stopped by their controller (`0x408DE0`).
    pub stopped: u32,
    /// Horns started (`traffic_horn`).
    pub horns: u32,
    /// Cars the world's start placed, and those it never made.
    pub scattered: u32,
    pub not_made: u32,
    /// A drag's failed placements by why (ours, item 84: run 0235's drag
    /// failed 547 to 2,123 with nothing saying which test): no spacing this
    /// tick, no point ahead (or its point not on the route), no lane, and
    /// the spot not clear of the cars.
    pub drag_misses: [u32; 4],
    /// Cars off every polygon (`0x604740`), spent by `0x6012B0`: re-placed
    /// on their lane (`0x409770`), and taken out of the world where the
    /// place they left had no ground (`0x409960`).
    pub no_ground: [u32; 2],
    /// Struck cars found under the ground (`0x5ECBA0`), their resets
    /// spent with `0x604740`'s (counted in [`Tally::no_ground`] too).
    pub under_ground: u32,
    /// Cars off their collection (`0x428720`): given a node by the search
    /// (`0x42CDC0`), and stopped where it found none (`0x429E76`).
    pub lost: [u32; 2],
}

/// [`Tally::drag_misses`]' names, in its order.
pub const DRAG_MISSES: [&str; 4] = ["spacing", "ahead", "lane", "clear"];

/// The world's start (`Traffic::scatter`), for the log: cars placed of the
/// cars there are, how many on race-branch points, and the least race
/// distance ahead of the start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScatterReport {
    pub placed: usize,
    pub of: usize,
    pub race_branch: usize,
    pub least_ahead: Option<f32>,
}

/// What the race shows the traffic each frame (the push's group 42): the
/// player's race coordinate (`+0x8FC`) and request lane, whether the race is
/// in stage 4 (`HCRACE_STAGE_RACING`, from the go), the player's speed and
/// the racers.
///
/// Also (group 45) the start's coordinate (the start checkpoint's share of
/// the route), the lap's length on a lap race, the player's wrong-way flag
/// and whether its place is on the route yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Race {
    pub coord: f32,
    pub lane: Option<i32>,
    pub racing: bool,
    pub speed: f32,
    pub racers: Vec<RaceCar>,
    pub start: f32,
    pub lap: Option<f32>,
    pub wrong_way: bool,
    pub on_route: bool,
}

/// A racer as the traffic sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RaceCar {
    pub position: [f32; 2],
    pub velocity: [f32; 2],
    pub heading: f32,
    pub half: [f32; 2],
    pub coord: f32,
    pub speed: f32,
    /// Its race over (`+0x998`, `0x5EC060`): the clearance's cars
    /// (`0x411060`, `0x410FC0`) and the rows (`0x6148E0`) leave it out; the
    /// stationary hold keeps it (`0x4112A0`).
    pub race_over: bool,
}

/// [`Traffic::checkpoint`]: what moves, the models and zones apart.
#[derive(Clone, Debug)]
pub struct Checkpoint {
    cars: Vec<Car>,
    resident: Vec<Resident>,
    clock: f32,
    recycle_timer: f32,
    streamer_timer: f32,
    cursor: usize,
    rng: u32,
    tally: Tally,
    brains: Vec<crate::traffic_driver::Brain>,
    frame: u64,
    crossings: crate::traffic_junction::Crossings,
    struck: Vec<Option<StruckCar>>,
    horns: Vec<Horn>,
    horn_shared: f32,
    horn_seed: u32,
    scatter_pending: bool,
    made: Vec<bool>,
    branch_cursor: usize,
}

pub struct Traffic {
    pub cars: Vec<Car>,
    pub models: Vec<Model>,
    /// The struck cars moved this frame and waiting on the world's
    /// contact ([`Traffic::update_moving`], [`Traffic::struck_finish`]).
    pending: Vec<StruckPending>,
    resident: Vec<Resident>,
    spacing: [[f32; 2]; 9],
    regions: Vec<Zone>,
    clock: f32,
    recycle_timer: f32,
    streamer_timer: f32,
    cursor: usize,
    rng: u32,
    pub tally: Tally,
    /// Whether a car the player drives straight at flashes its headlamps
    /// (Developer > Streaming > Traffic flashes its lamps, ours).
    pub flash_lamps: bool,
    /// Each car's driver, by its index.
    brains: Vec<crate::traffic_driver::Brain>,
    /// The frame counter the thinks rotate on (`0x7FB724`).
    frame: u64,
    /// The intersections' right of way and the cars' places at them
    /// (`traffic_junction`, N59b).
    crossings: crate::traffic_junction::Crossings,
    /// Each struck car's body and controller (N80), by its index.
    pub struck: Vec<Option<StruckCar>>,
    /// Each car's reset asked by `0x604740` (`+0x96C`, `no_ground`), spent
    /// by its next update.
    no_ground: Vec<bool>,
    /// Each car's horn (`traffic_horn`), the last horn of any car
    /// (`0x82BC50`) and the draws' state (ours).
    horns: Vec<Horn>,
    horn_shared: f32,
    horn_seed: u32,
    /// Which cars hold one of the traffic's sound voices, the horn's
    /// receiver (`R+0x3C`; `world_sounds`), set by the runtime.
    pub voiced: Vec<bool>,
    /// The race's traffic level, 1 to 3 (`0x89E7A8`); free roam's is 3.
    level: usize,
    /// The race's own file, which runs the start's scatter and the race's
    /// recycler and placement; None on free roam's file.
    race_file: Option<RaceFile>,
    /// The world's start still to run (`0x6065B0`), once the player's place
    /// is on the route.
    scatter_pending: bool,
    /// Whether each car was made: a car the start could not place has no
    /// car until a restart (`0x42F7A0`); every car on free roam's file.
    made: Vec<bool>,
    /// The teleporter's branch cursor (`+0x0C`, `0x42EB3B`).
    branch_cursor: usize,
    /// The last start's report, taken by the log.
    pub scatter_report: Option<ScatterReport>,
    /// Whether the network is a race file whose points carry race
    /// coordinates (never free roam's, whose `+0x08` are 0).
    coords: bool,
    /// What the race shows the traffic, set by the caller before each
    /// update.
    pub race: Race,
    /// The player's controller's route point (`0x5EC0B0`,
    /// `[car+0x2C]+0x0C`) on this network, a route and a point, set by the
    /// caller before each update: the human's tracker's node
    /// (`player_tracker`, its `0x411490` seeking from 999,999 m, so one is
    /// always found). The placement walks from it (`0x42E9F0`). None before
    /// the tracker's first update: the nearest point within
    /// [`PLAYER_REACH`] (ours).
    pub player_point: Option<(usize, usize)>,
    /// The world's frame count (`0x7FB724`), every car's, which
    /// `0x604740`'s 32nd frame reads, set by the caller before each
    /// update; None, with no world to count it (the tests), the traffic's
    /// own frames.
    pub world_frame: Option<u32>,
    /// The cars this update placed, in the recycler's order (the log and
    /// the tests).
    pub placed_now: Vec<usize>,
    /// The network's routes as the collections read them
    /// (`traffic_collection`), from the same file; none on a hand-built
    /// network, where the cars drive the lane walk's points.
    pub collection: Option<std::sync::Arc<crate::ai_route::RouteFile>>,
    /// The cars' paths planned on their collections (`0x420D40`), else the
    /// collection's lane points (ours, until the planner's corner cuts at
    /// the joins are answered; Off by default, a comparison switch).
    pub planner: bool,
}

/// Whether the player drives straight at `car` (ours, for its flash): within
/// [`FLASH_REACH`] and ahead of it, closing at [`FLASH_CLOSING`] or more, and
/// the two paths passing within [`FLASH_MISS`] of each other within
/// [`FLASH_WITHIN`] seconds.
pub fn head_on(car: &Car, player: &Player) -> bool {
    let r = [
        player.position[0] - car.position[0],
        player.position[1] - car.position[1],
    ];
    let distance = r[0].hypot(r[1]);
    if !(1.0..=FLASH_REACH).contains(&distance) {
        return false;
    }
    let forward = [car.heading.cos(), car.heading.sin()];
    if r[0] * forward[0] + r[1] * forward[1] <= 0.0 {
        return false;
    }
    let v = car.velocity();
    let w = [player.velocity[0] - v[0], player.velocity[1] - v[1]];
    let towards = -(r[0] * w[0] + r[1] * w[1]);
    if towards / distance < FLASH_CLOSING {
        return false;
    }
    let t = towards / (w[0] * w[0] + w[1] * w[1]);
    if t > FLASH_WITHIN {
        return false;
    }
    (r[0] + w[0] * t).hypot(r[1] + w[1] * t) <= FLASH_MISS
}

impl Traffic {
    /// `count` cars, at most [`MOST_CARS_SETTING`], none placed yet, of
    /// `models`, placed by `regions`' spacing.
    pub fn new(
        models: Vec<Model>,
        count: usize,
        spacing: [[f32; 2]; 9],
        regions: Vec<Zone>,
        seed: u32,
    ) -> Self {
        Self {
            cars: vec![Car::idle(); count.min(MOST_CARS_SETTING)],
            pending: Vec::new(),
            models,
            resident: Vec::new(),
            spacing,
            regions: regions
                .into_iter()
                .filter(|zone| zone.kind == REGION_ZONE)
                .collect(),
            clock: 0.0,
            recycle_timer: 0.0,
            streamer_timer: 0.0,
            cursor: 0,
            rng: seed.max(1),
            tally: Tally::default(),
            flash_lamps: true,
            brains: (0..count.min(MOST_CARS_SETTING))
                .map(|_| crate::traffic_driver::Brain::new(1))
                .collect(),
            frame: 0,
            crossings: crate::traffic_junction::Crossings::default(),
            struck: vec![None; count.min(MOST_CARS_SETTING)],
            no_ground: vec![false; count.min(MOST_CARS_SETTING)],
            horns: vec![Horn::default(); count.min(MOST_CARS_SETTING)],
            horn_shared: 0.0,
            horn_seed: seed.max(1),
            voiced: vec![false; count.min(MOST_CARS_SETTING)],
            level: FREE_ROAM_LEVEL,
            race_file: None,
            scatter_pending: false,
            made: vec![true; count.min(MOST_CARS_SETTING)],
            branch_cursor: 0,
            scatter_report: None,
            coords: false,
            race: Race::default(),
            player_point: None,
            world_frame: None,
            placed_now: Vec::new(),
            collection: None,
            planner: false,
        }
    }

    /// The cars' collections on `file`, the routes file the network was
    /// read from (`ai_route::parse_route_file`), without the chase's tables:
    /// only a racer chases.
    pub fn with_collection(mut self, file: Option<crate::ai_route::RouteFile>) -> Self {
        self.collection = file.map(|mut file| {
            file.roads = Default::default();
            std::sync::Arc::new(file)
        });
        self
    }

    /// The cars' paths planned on their collections (`0x420D40`, the
    /// original's), else their lane points (ours).
    pub fn with_planner(mut self, on: bool) -> Self {
        self.planner = on;
        self
    }

    /// At a race's traffic level (`0x89E7A8`), held to 1 to 3: the spacing
    /// index it reads in each zone (`0x418240`).
    pub fn with_level(mut self, level: usize) -> Self {
        self.level = level.clamp(1, 3);
        self
    }

    /// On a race's own file ([`track_traffic`], `drag` set by the caller):
    /// the points' race coordinates, the start's scatter pending and no car
    /// made, the recycler's countdown at its period (`0x4179F0`).
    pub fn with_race(mut self, file: RaceFile) -> Self {
        self.race_file = Some(file);
        self.coords = true;
        self.scatter_pending = true;
        self.made.iter_mut().for_each(|made| *made = false);
        self.recycle_timer = file.period();
        self
    }

    /// The race file, if the traffic drives one.
    pub fn race_file(&self) -> Option<RaceFile> {
        self.race_file
    }

    /// A restart (code 9 runs BeginGame again, `0x5819F0`, with a new
    /// teleporter, `0x4179F0`): every car off, the branch cursor at 0, and
    /// on a race file the start's scatter again, no car made until it
    /// places it. The Developer switch calls [`Self::clear`], which does
    /// not scatter.
    pub fn restart(&mut self) {
        self.clear();
        self.branch_cursor = 0;
        if self.race_file.is_some() {
            self.scatter_pending = true;
            self.made.iter_mut().for_each(|made| *made = false);
        }
    }

    /// Every car taken off the road (the Developer switch, a restart): the
    /// recycler's timer at its period and its cursor at 0, as `0x4179F0`
    /// makes a new teleporter.
    pub fn clear(&mut self) {
        self.pending.clear();
        for car in &mut self.cars {
            car.state = State::Idle;
        }
        for struck in &mut self.struck {
            *struck = None;
        }
        self.recycle_timer = self.race_file.map_or(RECYCLE_PERIOD, |file| file.period());
        self.cursor = 0;
    }

    /// Car `index`'s body as the pairs and the world take it: a struck car's
    /// body, or the state its pair left it in until its body is made.
    pub fn body_state(&self, index: usize) -> Option<CarState> {
        let struck = self.struck.get(index)?.as_ref()?;
        match &struck.body {
            Some(body) => Some(crate::traffic_struck::body_state(body)),
            None => struck.woken,
        }
    }

    /// Car `index` as a pair of cars takes it (N10 c): a struck car's body
    /// as it stands, or the traffic mover's car on its axes at its velocity
    /// over `rigid`'s centre; its step's start taken back along its velocity
    /// over `interval` (ours); its wheels down and whether it is grounded.
    pub fn pair_state(
        &self,
        index: usize,
        rigid: &crate::car_hull::RigidBody,
        interval: f32,
    ) -> (CarState, CarState, i32, bool) {
        let car = &self.cars[index];
        let end = self.body_state(index).unwrap_or_else(|| {
            let mut rotation = crate::car_hull::IDENTITY;
            for (axis, lanes) in car.axes.iter().enumerate() {
                rotation[axis * 4..axis * 4 + 3].copy_from_slice(lanes);
            }
            let lift = crate::car_hull::transform(&rotation, rigid.cog);
            let centre: [f32; 3] = std::array::from_fn(|h| car.position[h] + lift[h]);
            let [vx, vy] = car.velocity();
            crate::car_contact::state_of(centre, rotation, [vx, vy, 0.0], [0.0; 3])
        });
        let start = CarState {
            position: std::array::from_fn(|h| end.position[h] - end.velocity[h] * interval),
            ..end
        };
        let (wheels, grounded) = self.wheels(index);
        (start, end, wheels, grounded)
    }

    /// Car `index`'s wheels down and whether it is on the ground, as a pair
    /// reads them: a struck car's body's; the traffic mover's car stands on
    /// all four (`0x5F5010`).
    pub fn wheels(&self, index: usize) -> (i32, bool) {
        match self
            .struck
            .get(index)
            .and_then(Option::as_ref)
            .and_then(|struck| struck.body.as_ref())
        {
            Some(body) => (body.contacts as i32, body.rigid.grounded),
            None => (4, true),
        }
    }

    /// Car `index`'s wheels down, in the original's order, and its up
    /// axis's height, for the sound of its landings: a struck car's body's,
    /// all four on the traffic mover.
    pub fn stance(&self, index: usize) -> ([bool; 4], f32) {
        let body = self
            .struck
            .get(index)
            .and_then(Option::as_ref)
            .and_then(|struck| struck.body.as_ref());
        match body {
            Some(body) => (body.wheels.contact, body.rigid.matrix[10]),
            None => ([true; 4], 1.0),
        }
    }

    /// Whether struck car `index`'s controller has stopped it.
    pub fn stopped(&self, index: usize) -> bool {
        self.struck
            .get(index)
            .and_then(Option::as_ref)
            .is_some_and(|struck| struck.stopped)
    }

    pub fn shown(&self) -> usize {
        self.cars.iter().filter(|car| car.shown()).count()
    }

    /// The road's plane under car `index`, as its stand found it this frame
    /// (`car_shadow`'s ground, no query asked again). `None` for a struck
    /// car, which its mover stands.
    pub fn stand(&self, index: usize) -> Option<Plane> {
        let car = self.cars.get(index)?;
        let model = self.models.get(car.model)?;
        (car.state == State::Driving).then(|| stand_of(model, car.position, car.heading, &car.axes))
    }

    /// Whether car `index` holds a place at an intersection's queue
    /// (`traffic_junction`), for the sweep (`traffic_sweep`).
    pub fn at_crossing(&self, index: usize) -> bool {
        self.crossings
            .slots
            .get(index)
            .is_some_and(|slot| slot.is_some())
    }

    /// Car `index`'s walk as its think takes it from `place` (the sweep's
    /// trace).
    pub fn debug_walk(
        &self,
        network: &Network,
        index: usize,
        place: &Place,
    ) -> Vec<crate::traffic_lanes::Ahead> {
        let car = &self.cars[index];
        let reach = crate::ai_route::reach(car.speed);
        network.ahead(
            place,
            reach,
            crate::traffic_driver::WALK_POINTS,
            &mut self.brains[index].forks(),
        )
    }

    /// Car `index`'s route context (the sweep measures its road on it).
    pub fn debug_route(&self, index: usize) -> &crate::ai_route::Route {
        &self.brains[index].route
    }

    /// Car `index`'s driver as the sweep's trace prints it: its target,
    /// its Avoid Cars, its lane shift and request, its intersection's place
    /// and that intersection's owner.
    pub fn debug_state(&self, index: usize) -> String {
        let brain = &self.brains[index];
        let slot = self.crossings.slots.get(index).copied().flatten();
        let path: Vec<String> = brain
            .path
            .nodes
            .iter()
            .take(6)
            .map(|n| format!("{:.1},{:.1}", n[0], n[1]))
            .collect();
        format!(
            "target {:.2} avoid {:?} shift {:.2} request {} slot {:?} owner {:?} along {:.1} path {}",
            brain.target,
            brain.avoid,
            brain.shift,
            brain.request.lane,
            slot,
            slot.and_then(|slot| self.crossings.owner.get(slot.junction).copied().flatten()),
            self.cars[index].place.along,
            path.join(" "),
        )
    }

    /// A car struck through the cars' contact (N10 c, `car_contact`), left
    /// in the state the pair's event carried it to (its centre of mass,
    /// rotation, velocity and spin). A car driving is woken onto the mellow
    /// mover (`0x408ED0`, N80), its body made at its next frame; a struck
    /// car's body takes the state. Whether it was driving.
    pub fn struck_by_pair(&mut self, index: usize, state: &CarState) -> bool {
        let Some(car) = self.cars.get(index).copied() else {
            return false;
        };
        let Some(spec) = self
            .models
            .get(car.model)
            .and_then(|model| model.mellow.as_ref())
        else {
            return false;
        };
        let driving = match car.state {
            State::Idle => return false,
            State::Driving => crate::traffic_struck::wake(true).is_some(),
            State::Struck { .. } => false,
        };
        let struck = self.struck[index].get_or_insert_with(StruckCar::default);
        match struck.body.as_mut() {
            Some(body) => crate::traffic_struck::set_body_state(body, &spec.body, state),
            None => struck.woken = Some(*state),
        }
        let lift = crate::car_hull::transform(&state.rotation, spec.body.cog);
        let m = &state.rotation;
        let car = &mut self.cars[index];
        car.position = std::array::from_fn(|h| state.position[h] - lift[h]);
        car.axes = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
        car.heading = m[1].atan2(m[0]);
        car.speed = state.velocity[0].hypot(state.velocity[1]);
        car.state = State::Struck {
            velocity: state.velocity,
            spin: state.omega,
        };
        if driving {
            self.tally.struck += 1;
        }
        driving
    }

    /// The traffic's moving state, for the race replay's checkpoint (item
    /// 175, N50: the original's checkpoint holds every active car, traffic
    /// included, `0x5FF890`).
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            cars: self.cars.clone(),
            resident: self.resident.clone(),
            clock: self.clock,
            recycle_timer: self.recycle_timer,
            streamer_timer: self.streamer_timer,
            cursor: self.cursor,
            rng: self.rng,
            tally: self.tally,
            brains: self.brains.clone(),
            frame: self.frame,
            crossings: self.crossings.clone(),
            struck: self.struck.clone(),
            horns: self.horns.clone(),
            horn_shared: self.horn_shared,
            horn_seed: self.horn_seed,
            scatter_pending: self.scatter_pending,
            made: self.made.clone(),
            branch_cursor: self.branch_cursor,
        }
    }

    /// Back to a checkpoint.
    pub fn restore(&mut self, checkpoint: &Checkpoint) {
        self.cars = checkpoint.cars.clone();
        self.resident = checkpoint.resident.clone();
        self.clock = checkpoint.clock;
        self.recycle_timer = checkpoint.recycle_timer;
        self.streamer_timer = checkpoint.streamer_timer;
        self.cursor = checkpoint.cursor;
        self.rng = checkpoint.rng;
        self.tally = checkpoint.tally;
        self.brains = checkpoint.brains.clone();
        self.frame = checkpoint.frame;
        self.crossings = checkpoint.crossings.clone();
        self.struck = checkpoint.struck.clone();
        // `0x604740`'s requests live a frame.
        self.no_ground.iter_mut().for_each(|asked| *asked = false);
        self.horns = checkpoint.horns.clone();
        self.horn_shared = checkpoint.horn_shared;
        self.horn_seed = checkpoint.horn_seed;
        self.scatter_pending = checkpoint.scatter_pending;
        self.made = checkpoint.made.clone();
        self.branch_cursor = checkpoint.branch_cursor;
    }

    /// How many traffic regions the zones gave.
    pub fn regions(&self) -> usize {
        self.regions.len()
    }

    fn random(&mut self) -> f32 {
        // xorshift32 (ours; the original's is `0x43C1C0`).
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    fn pick(&mut self, count: usize) -> usize {
        ((self.random() * count as f32) as usize).min(count.saturating_sub(1))
    }

    /// The region under `position` and its spacing index at the level:
    /// level 1 the zone's `+0x30` (`name_hash`), 2 its `+0x34`, 3 its
    /// `+0x38` (`0x418240`); `None` outside every region.
    fn zone_index(&self, position: [f32; 2]) -> Option<(usize, usize)> {
        let zone = self.regions.iter().find(|zone| zone.contains(position))?;
        let index = match self.level {
            1 => zone.name_hash,
            2 => zone.words[0],
            _ => zone.words[1],
        };
        Some(((zone.words[2] as usize).min(4), index as usize))
    }

    /// The region under `position` and its spacing at the level, or `None`
    /// outside every region (no placing, `0x418240`).
    fn region(&self, position: [f32; 2]) -> Option<(usize, [f32; 2])> {
        let (region, index) = self.zone_index(position)?;
        Some((region, *self.spacing.get(index)?))
    }

    /// The streamer's pass (`0x412950`).
    fn stream(&mut self, region: usize) {
        let now = self.clock;
        for index in 0..self.resident.len() {
            let resident = self.resident[index];
            let model = &self.models[resident.model];
            let limit = u32::from(model.caps[region]).max(4);
            if now - resident.loaded_at > MODEL_AGE
                && resident.served > limit
                && !model.keep[region]
            {
                self.resident[index].marked = true;
            }
        }
        let in_use: Vec<usize> = self
            .cars
            .iter()
            .filter(|car| car.shown())
            .map(|car| car.model)
            .collect();
        self.resident.retain(|resident| {
            !(resident.marked
                && now - resident.loaded_at > MODEL_AGE
                && !in_use.contains(&resident.model))
        });
        if self.resident.len() < MODELS_RESIDENT && self.resident.len() < self.models.len() {
            let unloaded: Vec<usize> = (0..self.models.len())
                .filter(|&model| self.resident.iter().all(|resident| resident.model != model))
                .collect();
            let model = unloaded[self.pick(unloaded.len())];
            if self.models[model].caps[region] >= 1 {
                let skins = self.models[model].skins.clone();
                let skin = skins.get(self.pick(skins.len())).copied().unwrap_or(1);
                self.resident.push(Resident {
                    model,
                    skin,
                    loaded_at: now,
                    served: 0,
                    marked: false,
                });
            }
        }
    }

    /// A resident model with room under its cap in `region`, else any.
    fn choose_model(&mut self, region: usize) -> Option<(usize, u8)> {
        let counts: Vec<usize> = self
            .resident
            .iter()
            .map(|resident| {
                self.cars
                    .iter()
                    .filter(|car| car.shown() && car.model == resident.model)
                    .count()
            })
            .collect();
        let roomy: Vec<usize> = (0..self.resident.len())
            .filter(|&index| {
                counts[index] < usize::from(self.models[self.resident[index].model].caps[region])
            })
            .collect();
        let index = if roomy.is_empty() {
            if self.resident.is_empty() {
                return None;
            }
            self.pick(self.resident.len())
        } else {
            roomy[self.pick(roomy.len())]
        };
        self.resident[index].served += 1;
        Some((self.resident[index].model, self.resident[index].skin))
    }

    /// `0x4112A0` on free roam (`0x418240` reads it in every mode): the
    /// player under 30 m/s and a car of the list under 1 m/s, not a parked
    /// traffic car, within 250 m of race distance. On free roam every
    /// car's race coordinate (`+0x8FC`) is 0: its tracker's search on the
    /// race route (`0x5D9E30`, `0x5D57A0` over `0x88F298`) finds no element
    /// there and writes `+0x24` (`car+0x8D8+0x24`) 0. So every distance is
    /// 0 and any car standing holds it: the player, a racer, or a traffic
    /// car driving or struck.
    fn free_roam_stationary(&self, player: &Player) -> bool {
        let speed = player.velocity[0].hypot(player.velocity[1]);
        let mut moving: Vec<(f32, f32)> = vec![(0.0, speed)];
        moving.extend(self.race.racers.iter().map(|racer| (0.0, racer.speed)));
        moving.extend(
            self.cars
                .iter()
                .filter(|car| car.shown())
                .map(|car| (0.0, car.speed)),
        );
        crate::traffic_drag::stationary(speed, 0.0, &moving, None)
    }

    /// The point the placement walks from (`0x5EC0B0`, its route by
    /// `0x40F690`): [`Traffic::player_point`] while it names a point of
    /// `network`, else the nearest within [`PLAYER_REACH`] (ours).
    fn player_point(&self, network: &Network, player: &Player) -> Option<(usize, usize)> {
        self.player_point
            .filter(|&(route, point)| network.point(route, point).is_some())
            .or_else(|| {
                network
                    .nearest(player.position, PLAYER_REACH)
                    .map(|(route, point, _)| (route, point))
            })
    }

    /// Free roam's placement of car `index` (`0x42F800`, `0x42E9F0` with
    /// race-route mode off, `FREE_ROAM_PLACE.md`): the tick's `spacing`
    /// (None fails, `0x42F8A7`); the same way as the player's at 0.5; the
    /// walk along the route's point order from the player's point, its
    /// branches and forks (`traffic_race::place`); the clearance straight,
    /// a player within 250 m and any other car within the spacing, the
    /// racers too (`0x409840`, `0x410FC0`); then on the route at the lane's
    /// speed (`0x42C950`).
    fn place_free(
        &mut self,
        network: &Network,
        player: &Player,
        index: usize,
        spacing: Option<f32>,
    ) -> bool {
        use crate::traffic_drag::clear;
        let Some(spacing) = spacing else {
            return false;
        };
        let same = self.random() < 0.5;
        let Some((route, point)) = self.player_point(network, player) else {
            return false;
        };
        let query = crate::traffic_race::Query {
            route,
            point,
            position: player.position,
            coord: 0.0,
            speed: player.velocity[0].hypot(player.velocity[1]),
            wrong_way: false,
            same,
            spacing,
            lap: None,
            delta: None,
            race: false,
        };
        let me = Near {
            position: player.position,
            coord: 0.0,
            traffic: false,
        };
        let cars = self.near_cars(player, index, false);
        let mut passes = |route: usize, point: usize, _: bool| {
            network
                .point(route, point)
                .is_some_and(|p| clear(false, p, spacing, Some(&me), &cars, None))
        };
        let seed = std::cell::Cell::new(self.rng);
        let mut next = || {
            let mut x = seed.get();
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            seed.set(x);
            (x >> 8) as f32 / (1u32 << 24) as f32
        };
        let found = crate::traffic_race::place(
            network,
            &query,
            &mut self.branch_cursor,
            &mut passes,
            &mut next,
        );
        self.rng = seed.get();
        let Some((route, point, lane)) = found else {
            return false;
        };
        self.put(network, player, index, route, point, lane)
    }

    /// Car `index` on the road at `place`, standing at `spot` heading
    /// `travel` at `speed`, of a resident model with room in `region`: a
    /// fresh driver, its first think due (`0x42A050` installs Drive Traffic
    /// Lane).
    #[allow(clippy::too_many_arguments)]
    fn install(
        &mut self,
        network: &Network,
        index: usize,
        place: Place,
        spot: [f32; 3],
        travel: [f32; 2],
        speed: f32,
        region: usize,
    ) -> bool {
        let Some((model, skin)) = self.choose_model(region) else {
            return false;
        };
        let lift = self.models[model].lift;
        let heading = travel[1].atan2(travel[0]);
        self.cars[index] = Car {
            model,
            skin,
            place,
            position: [spot[0], spot[1], spot[2] + lift],
            heading,
            speed,
            steer: 0.0,
            state: State::Driving,
            braking: false,
            axes: level(heading),
            // Its first step, this frame, finds it.
            on_road: false,
            flash: 0.0,
            flash_rest: 0.0,
            brake_stamp: 0,
            coord: if self.coords {
                network.coord(&place, self.race.lap)
            } else {
                0.0
            },
        };
        self.random();
        self.brains[index] = crate::traffic_driver::Brain::new(self.rng);
        self.placed_now.push(index);
        true
    }

    /// The cars a placement's clearance looks at (`0x411060`, `0x410FC0`):
    /// the racers, every shown traffic car but `except`, and the player
    /// when `with_player` (before the go the players are cars, not tested
    /// at 250 m).
    fn near_cars(&self, player: &Player, except: usize, with_player: bool) -> Vec<Near> {
        let me = Near {
            position: player.position,
            coord: self.race.coord,
            traffic: false,
        };
        with_player
            .then_some(me)
            .into_iter()
            .chain(
                self.race
                    .racers
                    .iter()
                    .filter(|racer| !racer.race_over)
                    .map(|racer| Near {
                        position: racer.position,
                        coord: racer.coord,
                        traffic: false,
                    }),
            )
            .chain(
                self.cars
                    .iter()
                    .enumerate()
                    .filter(|&(other, car)| other != except && car.shown())
                    .map(|(_, car)| Near {
                        position: [car.position[0], car.position[1]],
                        coord: car.coord,
                        traffic: true,
                    }),
            )
            .collect()
    }

    /// Car `index` on `route`'s point `point` in `lane`, at the lane's
    /// speed (`0x42C950`, `0x42C670`): its forward flag `2 <= lane < 6`.
    fn put(
        &mut self,
        network: &Network,
        player: &Player,
        index: usize,
        route: usize,
        point: usize,
        lane: usize,
    ) -> bool {
        let forward = (2..6).contains(&lane);
        let Some(place) = network.place_at(route, point, forward, lane) else {
            return false;
        };
        let Some((spot, travel)) = network.locate(&place) else {
            return false;
        };
        let Some(speed) = network
            .point(route, point)
            .map(|p| p.lane_speed(lane).min(TOP_SPEED))
        else {
            return false;
        };
        let region = self
            .zone_index(player.position)
            .map_or(0, |(region, _)| region);
        self.install(network, index, place, spot, travel, speed, region)
    }

    /// A drag's placement of car `index` (`0x42F800`'s drag path and
    /// `0x42E620`, the push's group 42): the tick's `spacing` (None, 99999,
    /// fails); the same way as the race on a draw under `1 - oncoming`; the
    /// point ahead (`0x417C60`); the lane with the way, then against it
    /// (`0x410CA0`); the clearance (`0x418110`); then on the route at the
    /// lane's speed (`0x42C950`), its forward flag `2 <= lane < 6`. The
    /// model and skin are [`Self::choose_model`]'s (ours: the original's car
    /// keeps the model `0x412BE0` gave it).
    fn place_drag(
        &mut self,
        network: &Network,
        player: &Player,
        index: usize,
        spacing: Option<f32>,
        file: RaceFile,
    ) -> bool {
        use crate::traffic_drag::{clear, point_ahead, race_branch, AHEAD};
        let Some(spacing) = spacing else {
            self.tally.drag_misses[0] += 1;
            return false;
        };
        let lap = self.race.lap;
        let same = self.random() < 1.0 - file.oncoming;
        let Some((route, point, dir)) = point_ahead(
            network,
            Some(player.position),
            self.race.coord,
            AHEAD,
            same,
            lap,
        ) else {
            self.tally.drag_misses[1] += 1;
            return false;
        };
        let Some(chosen) = self.drag_lane(network, route, dir) else {
            self.tally.drag_misses[2] += 1;
            return false;
        };
        let Some(at) = network.point(route, point) else {
            self.tally.drag_misses[1] += 1;
            return false;
        };
        let me = Near {
            position: player.position,
            coord: self.race.coord,
            traffic: false,
        };
        let cars = self.near_cars(player, index, false);
        if !clear(
            race_branch(network, route, at),
            at,
            spacing,
            Some(&me),
            &cars,
            lap,
        ) {
            self.tally.drag_misses[3] += 1;
            return false;
        }
        self.put(network, player, index, route, point, chosen)
    }

    /// `0x410CA0`'s drag branch on `route`, `dir` then `!dir`, with the
    /// player's request lane and the traffic's draws.
    fn drag_lane(&mut self, network: &Network, route: usize, dir: bool) -> Option<usize> {
        let seed = std::cell::Cell::new(self.rng);
        let next = || {
            let mut x = seed.get();
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            seed.set(x);
            (x >> 8) as f32 / (1u32 << 24) as f32
        };
        let routes = &network.routes[route];
        let player_lane = self.race.lane;
        let chosen =
            crate::traffic_drag::lane(routes, dir, player_lane, &mut || next(), &mut || {
                (next() * 4.0) as usize
            })
            .or_else(|| {
                crate::traffic_drag::lane(routes, !dir, player_lane, &mut || next(), &mut || {
                    (next() * 4.0) as usize
                })
            });
        self.rng = seed.get();
        chosen
    }

    /// A race's placement of car `index` outside a drag (`0x42F800`'s other
    /// path, `0x42E9F0` in race-route mode, the push's group 45): the tick's
    /// `spacing` (None fails); `same` on a draw; the player's route point
    /// (ours: the nearest traffic point within [`PLAYER_REACH`]); the car's
    /// race delta from the player when it is shown; `traffic_race::place`
    /// with the teleporter's branch cursor and the clearance; then on the
    /// route at the lane's speed.
    fn place_race(
        &mut self,
        network: &Network,
        player: &Player,
        index: usize,
        spacing: Option<f32>,
        file: RaceFile,
    ) -> bool {
        use crate::traffic_drag::clear;
        let Some(spacing) = spacing else {
            return false;
        };
        let lap = self.race.lap;
        let same = self.random() < 1.0 - file.oncoming;
        let Some((route, point)) = self.player_point(network, player) else {
            return false;
        };
        let car = self.cars[index];
        let query = crate::traffic_race::Query {
            route,
            point,
            position: player.position,
            coord: self.race.coord,
            speed: self.race.speed,
            wrong_way: self.race.wrong_way,
            same,
            spacing,
            lap,
            delta: car
                .shown()
                .then(|| race_delta(car.coord, self.race.coord, lap)),
            race: true,
        };
        let me = Near {
            position: player.position,
            coord: self.race.coord,
            traffic: false,
        };
        let cars = self.near_cars(player, index, false);
        let mut passes = |route: usize, point: usize, race_branch: bool| {
            network
                .point(route, point)
                .is_some_and(|p| clear(race_branch, p, spacing, Some(&me), &cars, lap))
        };
        let seed = std::cell::Cell::new(self.rng);
        let mut next = || {
            let mut x = seed.get();
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            seed.set(x);
            (x >> 8) as f32 / (1u32 << 24) as f32
        };
        let found = crate::traffic_race::place(
            network,
            &query,
            &mut self.branch_cursor,
            &mut passes,
            &mut next,
        );
        self.rng = seed.get();
        let Some((route, point, lane)) = found else {
            return false;
        };
        self.put(network, player, index, route, point, lane)
    }

    /// The world's start (the push's group 45): each car in index order
    /// (`0x6065B0`'s descriptors), up to `traffic_race::SCATTER_TRIES`
    /// tries. Outside a drag `0x42E2C0`: a random point of the road list
    /// carrying bits 25 and 26 (`scatter_point`); in a drag `0x42E4A0`: the
    /// first point past `(k + try)` times the scatter's spacing of race
    /// coordinate (`point_ahead` with no position). Either refused before
    /// the go within the track's reach past the start (`before_go`, when its
    /// `+0xF4` byte is 0) and by the clearance at the scatter's spacing with
    /// the player a car, not tested at 250 m; the lane with the way turned
    /// by bit 1, then against it. A car whose tries all fail is never made
    /// (`0x42F7A0`'s only caller links only a car it returns).
    fn scatter(&mut self, network: &Network, player: &Player) {
        use crate::traffic_drag::{clear, point_ahead, race_branch};
        use crate::traffic_race::{before_go, scatter_point, scatter_total, SCATTER_TRIES};
        let Some(file) = self.race_file else {
            return;
        };
        let lap = self.race.lap;
        let total = scatter_total(network);
        let mut report = ScatterReport {
            of: self.cars.len(),
            ..ScatterReport::default()
        };
        for k in 0..self.cars.len() {
            for attempt in 0..SCATTER_TRIES {
                let same = self.random() < 1.0 - file.oncoming;
                let found = if file.drag {
                    point_ahead(
                        network,
                        None,
                        0.0,
                        (k + attempt) as f32 * file.scatter,
                        same,
                        lap,
                    )
                } else if total > 0 {
                    let r = self.pick(total);
                    scatter_point(network, same, r).map(|(route, point)| {
                        (route, point, same != network.routes[route].reversed())
                    })
                } else {
                    None
                };
                let Some((route, point, dir)) = found else {
                    continue;
                };
                let Some(p) = network.point(route, point).copied() else {
                    continue;
                };
                if file.pre_go
                    && !self.race.racing
                    && before_go(p.coord, self.race.start, file.go_reach, lap)
                {
                    continue;
                }
                let on_race = race_branch(network, route, &p);
                let cars = self.near_cars(player, k, true);
                if !clear(on_race, &p, file.scatter, None, &cars, lap) {
                    continue;
                }
                let lane = if file.drag {
                    self.drag_lane(network, route, dir)
                } else {
                    let routes = &network.routes[route];
                    let mut slot = || (self.random() * 4.0) as usize;
                    crate::traffic_drag::lane(routes, dir, None, &mut || 1.0, &mut slot).or_else(
                        || crate::traffic_drag::lane(routes, !dir, None, &mut || 1.0, &mut slot),
                    )
                };
                let Some(lane) = lane else {
                    continue;
                };
                if self.put(network, player, k, route, point, lane) {
                    self.made[k] = true;
                    report.placed += 1;
                    report.race_branch += usize::from(on_race);
                    let ahead = race_delta(p.coord, self.race.start, lap);
                    report.least_ahead = Some(
                        report
                            .least_ahead
                            .map_or(ahead, |least: f32| least.min(ahead)),
                    );
                    break;
                }
            }
            if !self.made[k] {
                self.tally.not_made += 1;
            }
        }
        self.tally.scattered += report.placed as u32;
        self.scatter_report = Some(report);
    }

    /// The race's recycler's tick (`0x42F910`): the tick's spacing once
    /// (`0x418240`, held by `0x4112A0` over the player, the racers and every
    /// shown car), then from the cursor up to its candidates (16 in a drag,
    /// else 1, `0x4018F0`) by `0x417BB0` (the players' race distance for
    /// `0x409800` and `0x410DE0`), each placed (`place_drag` or
    /// `place_race`) or parked; a car never made is passed over; the cursor
    /// left on the last car examined.
    fn race_tick(
        &mut self,
        network: &Network,
        player: &Player,
        file: RaceFile,
        world: &mut dyn StruckWorld,
    ) {
        use crate::traffic_drag::{CANDIDATES, NEAR};
        let lap = self.race.lap;
        let mut moving: Vec<(f32, f32)> = vec![(self.race.coord, self.race.speed)];
        moving.extend(
            self.race
                .racers
                .iter()
                .map(|racer| (racer.coord, racer.speed)),
        );
        moving.extend(
            self.cars
                .iter()
                .filter(|car| car.shown())
                .map(|car| (car.coord, car.speed)),
        );
        let stationary =
            crate::traffic_drag::stationary(self.race.speed, self.race.coord, &moving, lap);
        let draw = self.random();
        let spacing = crate::traffic_drag::spacing(
            self.zone_index(player.position).map(|(_, index)| index),
            &self.spacing,
            stationary,
            draw,
        );
        let most = if file.drag { CANDIDATES } else { 1 };
        let count = self.cars.len();
        let start = self.cursor % count.max(1);
        let mut taken = 0;
        for step in 0..count {
            if taken >= most {
                break;
            }
            let index = (start + step) % count;
            if !self.made[index] {
                continue;
            }
            self.cursor = index;
            let car = self.cars[index];
            let near = race_delta(car.coord, self.race.coord, lap).abs() < NEAR;
            let candidate =
                crate::traffic_struck::recycle_candidate(true, !car.shown(), false, &mut |_| near);
            if !candidate {
                continue;
            }
            taken += 1;
            if self.struck[index].take().is_some() {
                world.release(index);
            }
            let placed = if file.drag {
                self.place_drag(network, player, index, spacing, file)
            } else {
                self.place_race(network, player, index, spacing, file)
            };
            if placed {
                self.tally.placed += 1;
            } else {
                self.cars[index].state = State::Idle;
                self.tally.failed += 1;
            }
        }
    }

    /// One frame: the streamer, the recycler, every car's driving or its
    /// body's frame, and the horns. `ground(point, ceiling)` is the world's
    /// highest drive surface under `point` at or under `ceiling`, if any is
    /// loaded there; `world` what a struck car meets.
    pub fn update(
        &mut self,
        network: &Network,
        player: &Player,
        dt: f32,
        ground: &Ground<'_>,
        world: &mut dyn StruckWorld,
    ) {
        self.update_on(network, player, dt, ground, world, &|count, task| {
            (0..count).for_each(task)
        });
    }

    /// [`Traffic::update`] with the driving cars' moves handed to `run`,
    /// which calls its task for every index below its count, in any order
    /// and on any thread (`fork_join`, the Vita's spare cores). The picture
    /// is the same as in order: each car's controls (its think, the
    /// intersections it claims, the shared driver) and the struck cars'
    /// step stay in order on the caller's thread, and a move reads only its
    /// own car, its controls and the world.
    pub fn update_on(
        &mut self,
        network: &Network,
        player: &Player,
        dt: f32,
        ground: &Ground<'_>,
        world: &mut dyn StruckWorld,
        run: Runner<'_>,
    ) {
        self.update_moving(network, player, dt, ground, world, run);
        let turns = self.struck_turns();
        if !turns.is_empty() {
            world.world_contact(&turns, run);
        }
        self.struck_finish(network, world);
        self.ask_no_ground(world);
    }

    /// `0x604740` after the world's contact (`no_ground`): on its 32nd
    /// frame, each car with a mover (driving or struck; a parked car has
    /// none) off every polygon of the section's collision at its place asks
    /// its reset, spent by its next update.
    pub fn ask_no_ground(&mut self, world: &dyn StruckWorld) {
        let frame = self.world_frame.map_or(self.frame as i64, i64::from);
        if !crate::no_ground::due(frame) {
            return;
        }
        self.no_ground.resize(self.cars.len(), false);
        for (index, car) in self.cars.iter().enumerate() {
            if car.shown()
                && crate::no_ground::asks_reset(frame, true, &mut || {
                    world.off_every_polygon(index, [car.position[0], car.position[1]])
                })
            {
                self.no_ground[index] = true;
            }
        }
    }

    /// `0x6012B0`'s role 3 for each car whose reset `0x604740` asked:
    /// whether a polygon holds the place it is at (`0x5E7E80`); re-placed
    /// on its lane (`0x409770`: `0x5FBED0` at its controller's point, the
    /// lane's offset, its way and the top speed, on the traffic mover);
    /// where the place had no ground, out of the world (`0x409960`: no
    /// mover, hidden, parked), for the recycler.
    fn spend_no_ground(&mut self, network: &Network, world: &mut dyn StruckWorld) {
        self.no_ground.resize(self.cars.len(), false);
        for index in 0..self.cars.len() {
            if !std::mem::take(&mut self.no_ground[index]) {
                continue;
            }
            let car = self.cars[index];
            if !car.shown() {
                continue;
            }
            let found = world.polygon_at(index, [car.position[0], car.position[1]]);
            if self.struck[index].take().is_some() {
                world.release(index);
            }
            if found && self.replace_on_lane(network, index) {
                self.tally.no_ground[0] += 1;
            } else {
                self.cars[index].state = State::Idle;
                self.tally.no_ground[1] += 1;
                self.tally.parked += 1;
            }
        }
    }

    /// `0x409770`: car `index` put at its controller's point (the point its
    /// place's segment leaves from on its way), in its lane, facing its way,
    /// at the top speed (`0x41E7A0`), driving.
    fn replace_on_lane(&mut self, network: &Network, index: usize) -> bool {
        let car = self.cars[index];
        let point = if car.place.forward {
            car.place.segment
        } else {
            car.place.segment + 1
        };
        let Some(place) =
            network.place_at(car.place.route, point, car.place.forward, car.place.lane)
        else {
            return false;
        };
        let Some((spot, travel)) = network.locate(&place) else {
            return false;
        };
        let lift = self.models[car.model].lift;
        let heading = travel[1].atan2(travel[0]);
        let car = &mut self.cars[index];
        car.place = place;
        car.position = [spot[0], spot[1], spot[2] + lift];
        car.heading = heading;
        car.axes = level(heading);
        car.speed = TOP_SPEED;
        car.steer = 0.0;
        car.state = State::Driving;
        car.on_road = false;
        self.brains[index].fresh = true;
        true
    }

    /// [`Traffic::update_on`] up to the world's contact: every car's
    /// think and mover, the struck cars' mellow movers too, their contact
    /// with the world and its answer left for the frame's one contact
    /// (`0x609CE0` moves every car, then `0x5FFA50` meets them all):
    /// [`Traffic::struck_turns`], then [`Traffic::struck_finish`]. A
    /// frame's struck cars never finished are finished first, with no
    /// world's answer.
    pub fn update_moving(
        &mut self,
        network: &Network,
        player: &Player,
        dt: f32,
        ground: &Ground<'_>,
        world: &mut dyn StruckWorld,
        run: Runner<'_>,
    ) {
        if !self.pending.is_empty() {
            self.struck_finish(network, world);
        }
        if self.cars.is_empty() || self.models.is_empty() || dt <= 0.0 {
            return;
        }
        self.spend_no_ground(network, world);
        self.clock += dt;
        self.frame = self.frame.wrapping_add(1);
        self.placed_now.clear();
        let region = self.region(player.position).map_or(0, |(region, _)| region);
        self.streamer_timer -= dt;
        if self.streamer_timer <= 0.0 || self.resident.is_empty() {
            self.streamer_timer = STREAMER_PERIOD;
            // At the start the world fills its models at once (`0x412BE0`).
            let passes = if self.resident.is_empty() {
                MODELS_RESIDENT * 3
            } else {
                1
            };
            for _ in 0..passes {
                if self.resident.len() >= MODELS_RESIDENT {
                    break;
                }
                self.stream(region);
            }
        }
        // The world's start, once the player's place is on the route
        // (`0x6065B0`, after the models' first fill).
        if self.scatter_pending && self.race.on_route {
            self.scatter_pending = false;
            self.scatter(network, player);
        }
        // A race's recycler runs, its countdown too, in stage 4 alone
        // (`0x42F96D` before `0x42F9C1`), every 0.3 s in a drag and 1.0 s
        // else (`0x4098D0`); free roam's every second.
        if self.race_file.is_none() || self.race.racing {
            self.recycle_timer -= dt;
        }
        if let Some(file) = self.race_file {
            if self.race.racing && self.recycle_timer <= 0.0 {
                self.recycle_timer = file.period();
                self.race_tick(network, player, file, world);
            }
        } else if self.recycle_timer <= 0.0 {
            self.recycle_timer = RECYCLE_PERIOD;
            // One spacing a tick for the player (`0x42F910`, `0x42FA35`),
            // 99999 while `0x4112A0` holds.
            let stationary = self.free_roam_stationary(player);
            let draw = self.random();
            let spacing = crate::traffic_drag::spacing(
                self.zone_index(player.position).map(|(_, index)| index),
                &self.spacing,
                stationary,
                draw,
            );
            let count = self.cars.len();
            let forward = player.velocity[0] * player.heading.cos()
                + player.velocity[1] * player.heading.sin();
            for step in 0..count {
                let index = (self.cursor + step) % count;
                let car = self.cars[index];
                let away = (car.position[0] - player.position[0])
                    .hypot(car.position[1] - player.position[1]);
                // `0x417BB0`: a car not shown stands for a parked one (and
                // one not placed yet); `+0x798` is never set (ours: its
                // setter reads the car's emitter); the road's distance is
                // the straight one (ours).
                let candidate = crate::traffic_struck::recycle_candidate(
                    true,
                    !car.shown(),
                    false,
                    &mut |service| match service {
                        Service::NoSlowNear => {
                            crate::traffic_struck::no_slow_near(&[(forward, away)])
                        }
                        Service::NearRoute => crate::traffic_struck::near_route(away),
                        Service::NearInactive => away < RECYCLE_DISTANCE,
                    },
                );
                if !candidate {
                    continue;
                }
                self.cursor = (index + 1) % count;
                if self.struck[index].take().is_some() {
                    world.release(index);
                }
                if self.place_free(network, player, index, spacing) {
                    // `0x42A050`: activated, its flags cleared, on the traffic
                    // mover again (`0x42CA90`); its plan is the walk the
                    // placement found.
                    self.tally.placed += 1;
                } else {
                    // `0x42F800` failing: parked and hidden once (`0x4020D0`).
                    self.cars[index].state = State::Idle;
                    self.tally.failed += 1;
                }
                break;
            }
        }
        // The intersections' queues: a car not driving holds no place (a
        // struck car its controller drives on keeps its own, N80), and an
        // owner side with no car within 12 m lets the crossing go
        // (`0x409110`).
        if self.crossings.owner.len() != network.intersections.len()
            || self.crossings.slots.len() != self.cars.len()
        {
            self.crossings = crate::traffic_junction::Crossings::new(
                network.intersections.len(),
                self.cars.len(),
            );
        }
        for ((slot, car), struck) in self
            .crossings
            .slots
            .iter_mut()
            .zip(&self.cars)
            .zip(&self.struck)
        {
            let stopped = struck.as_ref().is_some_and(|struck| struck.stopped);
            if car.state == State::Idle || stopped {
                *slot = None;
            }
        }
        self.crossings.release();
        // Every car on the roads as the others' rows read it, the player
        // last (`traffic_avoid`).
        let models = &self.models;
        let others: Vec<crate::traffic_avoid::Other> = self
            .cars
            .iter()
            .enumerate()
            .filter(|(_, car)| car.shown())
            .map(|(id, car)| crate::traffic_avoid::Other {
                id,
                position: [car.position[0], car.position[1]],
                velocity: car.velocity(),
                heading: car.heading,
                half: [models[car.model].half[0], models[car.model].half[1]],
                human: false,
            })
            .chain(std::iter::once(crate::traffic_avoid::Other {
                id: self.cars.len(),
                position: player.position,
                velocity: player.velocity,
                heading: player.heading,
                half: player.half,
                human: true,
            }))
            // The racers: `0x6148E0` reads the world's object list.
            .chain(
                self.race
                    .racers
                    .iter()
                    .enumerate()
                    .filter(|(_, racer)| !racer.race_over)
                    .map(|(k, racer)| crate::traffic_avoid::Other {
                        id: self.cars.len() + 1 + k,
                        position: racer.position,
                        velocity: racer.velocity,
                        heading: racer.heading,
                        half: racer.half,
                        human: false,
                    }),
            )
            .collect();
        // Each driving car's think on its turn, in order (the intersections'
        // queues are shared); the struck cars' step.
        let mut struck = Vec::new();
        for index in 0..self.cars.len() {
            match self.cars[index].state {
                State::Idle => {}
                State::Driving => self.think(network, index, &others),
                State::Struck { .. } => {
                    if let Some(pending) = self.struck_before(network, index, &others, dt, world) {
                        struck.push(pending);
                    }
                }
            }
        }
        // The struck cars wait on the world's contact, which meets every
        // body at once after every mover (`0x5FFA50`).
        self.pending = struck;
        // Each driving car's driver (its own `Brain` alone), its move, its
        // place along its lane and its stand on the ground, on `run`'s
        // threads; then written back in order.
        let moves = {
            let mover = Movers {
                network,
                cars: &self.cars,
                models: &self.models,
                dt,
                clock: self.clock,
            };
            let brains = crate::fork_join::Hands::new(&mut self.brains);
            let slots: Vec<std::sync::OnceLock<Moved>> = (0..self.cars.len())
                .map(|_| std::sync::OnceLock::new())
                .collect();
            let cars = &self.cars;
            run(self.cars.len(), &|index| {
                let car = &cars[index];
                if car.state != State::Driving {
                    return;
                }
                let Some(brain) = brains.take(index) else {
                    return;
                };
                let controls = mover.controls(index, brain);
                let fitted = (car.position[0] - player.position[0])
                    .hypot(car.position[1] - player.position[1])
                    <= FIT_REACH;
                let mut query = |point: [f32; 2], ceiling: f32| ground(point, ceiling);
                let _ = slots[index].set(mover.moved(index, brain, controls, fitted, &mut query));
            });
            slots
        };
        for (index, moved) in moves.into_iter().enumerate() {
            let Some(moved) = moved.into_inner() else {
                continue;
            };
            if !self.write_move(index, moved) {
                self.cars[index].state = State::Idle;
                self.tally.parked += 1;
            }
        }
        if self.coords {
            let lap = self.race.lap;
            for car in self.cars.iter_mut().filter(|car| car.shown()) {
                car.coord = network.coord(&car.place, lap);
            }
        }
        self.horns(player, dt);
        // A car the player drives straight at flashes its headlamps (ours).
        for car in self.cars.iter_mut() {
            car.flash = (car.flash - dt).max(0.0);
            car.flash_rest = (car.flash_rest - dt).max(0.0);
            if self.flash_lamps
                && car.state == State::Driving
                && car.flash_rest <= 0.0
                && head_on(car, player)
            {
                car.flash = FLASH_SECONDS;
                car.flash_rest = FLASH_REST;
            }
        }
    }

    /// Each car's horn (`traffic_horn`, `0x47E6E0`) while it holds a traffic
    /// voice, against the player.
    fn horns(&mut self, player: &Player, dt: f32) {
        struct Senses<'a> {
            player: &'a Player,
            car: &'a Car,
            seed: &'a mut u32,
        }
        impl crate::traffic_horn::Senses for Senses<'_> {
            fn first_human_fast(&mut self) -> bool {
                let p = self.player;
                p.velocity[0] * p.heading.cos() + p.velocity[1] * p.heading.sin()
                    > crate::traffic_horn::FAST
            }
            fn spatial(&mut self) -> bool {
                let p = self.player;
                let v = match self.car.state {
                    State::Struck { velocity, .. } => velocity,
                    _ => {
                        let [x, y] = self.car.velocity();
                        [x, y, 0.0]
                    }
                };
                crate::traffic_horn::spatial(
                    self.car.position,
                    v,
                    [p.position[0], p.position[1], p.height],
                    // Its forward axis level (ours).
                    [p.heading.cos(), p.heading.sin(), 0.0],
                    false,
                )
            }
            fn unit(&mut self, range: f32) -> f64 {
                let (seed, value) = crate::native_math::scaled(*self.seed, f64::from(range));
                *self.seed = seed;
                value
            }
            fn draw(&mut self, n: u32) -> u32 {
                let (seed, value) = crate::native_math::bounded(*self.seed, n);
                *self.seed = seed;
                value
            }
            fn envelope(&mut self, envelope: &mut crate::traffic_horn::Envelope, dt: f32) {
                envelope.step(dt);
            }
        }
        for index in 0..self.cars.len() {
            let car = self.cars[index];
            let active = car.shown() && self.voiced.get(index).copied().unwrap_or(false);
            let mut senses = Senses {
                player,
                car: &car,
                seed: &mut self.horn_seed,
            };
            let tally = &mut self.tally;
            crate::traffic_horn::update(
                &mut self.horns[index],
                &mut self.horn_shared,
                active,
                true,
                self.clock,
                dt,
                &mut senses,
                &mut |call| {
                    if let HornCall::Start(_) = call {
                        tally.horns += 1;
                    }
                },
            );
        }
    }

    /// Car `index`'s horn now: the variant sounding, if any.
    pub fn horn(&self, index: usize) -> Option<u32> {
        self.horns.get(index).and_then(|horn| horn.event)
    }

    /// Car `index`'s horn as its sound reads it: the variant sounding and
    /// its envelope's level (`+0xE4`).
    pub fn horn_sound(&self, index: usize) -> Option<(u32, f32)> {
        let horn = self.horns.get(index)?;
        horn.event.map(|variant| (variant, horn.envelope.level()))
    }

    /// One struck car's frame (N80): its body made at its first; held where
    /// no ground is loaded under it (ours, as a driving car's road); the
    /// controller's stop (`0x408DE0`) on its records; its think on its turn,
    /// or a stopped car's hold (`0x429F2B`); the shared driver on the
    /// mellow body; the mover's frame between the world's contact; its
    /// place along its lane, its pose and its brake lamp. False where its
    /// road ends.
    /// The struck cars waiting on the world's contact, in index order.
    pub fn struck_turns(&self) -> Vec<StruckTurn> {
        self.pending
            .iter()
            .map(|pending| StruckTurn {
                index: pending.index,
                state: pending.after,
                wheels: pending.wheels,
            })
            .collect()
    }

    /// Each waiting struck car's answer from the world's contact
    /// ([`StruckWorld::contact`]), in index order: its record, its pose and
    /// its place; a car whose road ended parked.
    pub fn struck_finish(&mut self, network: &Network, world: &mut dyn StruckWorld) {
        let pending = std::mem::take(&mut self.pending);
        for pending in &pending {
            if !self.struck_after(network, pending, world) {
                // Its road ended (`0x40ABB0`): parked and hidden.
                let index = pending.index;
                self.cars[index].state = State::Idle;
                self.struck[index] = None;
                world.release(index);
                self.tally.parked += 1;
            }
        }
    }

    fn struck_before(
        &mut self,
        network: &Network,
        index: usize,
        others: &[crate::traffic_avoid::Other],
        dt: f32,
        world: &mut dyn StruckWorld,
    ) -> Option<StruckPending> {
        use crate::traffic_struck as struck;
        let car = self.cars[index];
        let Some(spec) = self.models[car.model].mellow.clone() else {
            return None;
        };
        let (rating, half, steer_scale) = {
            let model = &self.models[car.model];
            (model.rating, model.half, model.steer_scale)
        };
        let tick = ticks(self.clock);
        let state = self.struck[index].get_or_insert_with(StruckCar::default);
        if state.body.is_none() {
            let start = state.woken.take().unwrap_or_else(|| car_state(&car, &spec));
            let ground = CarGround {
                world: &*world,
                index,
            };
            state.body = Some(struck::wake_body(&spec, rating, &start, tick, &ground));
        }
        let Some(body) = state.body.as_ref() else {
            return None;
        };
        // Its road not loaded: held and not drawn (ours).
        if world.under(index, body.rigid.position).is_none() {
            self.cars[index].on_road = false;
            return None;
        }
        let seen = crate::ai_racer::mellow_car(body, half[1], half[0]);
        // `0x408DE0`: the pairs' records and its own with the world.
        let mut severities = Vec::new();
        world.records(index, &mut severities);
        if let Some(record) = state.world_record.as_ref() {
            if record.retained(tick) {
                severities.push(record.severity);
            }
        }
        let was_stopped = state.stopped;
        let mut ahead = false;
        struck::contact_stop(
            &severities,
            seen.speed(),
            &mut self.brains[index].target,
            &mut state.stopped,
            &mut |call| ahead |= call == struck::StopCall::Ahead,
        );
        if state.stopped && !was_stopped {
            self.tally.stopped += 1;
        }
        let stopped = state.stopped;
        let one_ahead = [
            seen.position[0] + seen.heading.cos(),
            seen.position[1] + seen.heading.sin(),
        ];
        if ahead {
            let brain = &mut self.brains[index];
            brain.ahead = Some(one_ahead);
            brain.driver.brake_lock = 0.0;
        }
        if !stopped {
            self.think(network, index, others);
        } else if crate::traffic_driver::thinks(self.frame, self.cars.len(), index) {
            // `0x429F2B`: each think of a stopped car holds it so.
            let brain = &mut self.brains[index];
            brain.ahead = Some(one_ahead);
            brain.target = 0.0;
            brain.driver.brake_lock = 0.0;
        }
        let driven = self.brains[index].frame_on(
            &crate::traffic_driver::FrameCar {
                position: [seen.position[0], seen.position[1]],
                heading: seen.heading,
                speed: seen.speed(),
                travel: seen.velocity[1].atan2(seen.velocity[0]),
                steer_scale,
                half_width: half[1],
                half_length: half[0],
            },
            Some(&crate::traffic_driver::MellowFrame {
                velocity: seen.velocity,
                forward: seen.forward_speed,
                front: seen.front_contact,
                wheel_contact: seen.wheel_contact,
                slip: seen.slip_angle,
                pairs: seen.slips,
            }),
            dt,
            self.clock,
        );
        let controls = crate::ai_racer::mellow_controls(&driven);
        let Some(state) = self.struck[index].as_mut() else {
            return None;
        };
        let Some(body) = state.body.as_mut() else {
            return None;
        };
        // The step: its start for the world's contact, the mover's frame,
        // then the world and the props over it.
        let start = struck::body_state(body);
        world.begin(index, &start, state.wheels, dt);
        body.frame(
            dt,
            &controls,
            &crate::ai_mellow::Car {
                tick,
                ..crate::ai_mellow::Car::default()
            },
            &CarGround {
                world: &*world,
                index,
            },
        );
        Some(StruckPending {
            index,
            car,
            tick,
            steer: crate::ai_racer::steering_radians(driven.steering_word),
            brake: driven.brake,
            wheels: body.contacts,
            after: struck::body_state(body),
        })
    }

    /// A struck car's step after the world's contact: the world's and the
    /// props' answer taken, its record, its pose and its place along its
    /// lane; false where its road ended.
    fn struck_after(
        &mut self,
        network: &Network,
        pending: &StruckPending,
        world: &mut dyn StruckWorld,
    ) -> bool {
        use crate::traffic_struck as struck;
        let StruckPending {
            index,
            car,
            tick,
            steer,
            brake,
            wheels,
            after,
        } = *pending;
        let Some(spec) = self.models[car.model].mellow.clone() else {
            return true;
        };
        let Some(state) = self.struck[index].as_mut() else {
            return true;
        };
        let Some(body) = state.body.as_mut() else {
            return true;
        };
        let hit = world.contact(
            index,
            &after,
            wheels,
            &struck_body(&self.models[car.model], body),
        );
        if let Some(moved) = hit.state {
            struck::set_body_state(body, &spec.body, &moved);
        }
        if hit.delta_velocity != [0.0, 0.0] || hit.delta_yaw_rate != 0.0 || hit.push != [0.0, 0.0] {
            let mut changed = struck::body_state(body);
            changed.velocity[0] += hit.delta_velocity[0];
            changed.velocity[1] += hit.delta_velocity[1];
            changed.omega[2] += hit.delta_yaw_rate;
            changed.position[0] += hit.push[0];
            changed.position[1] += hit.push[1];
            changed.turn(hit.turn);
            struck::set_body_state(body, &spec.body, &changed);
        }
        state.wheels = wheels;
        // Its world record (ours, as the racers'): kept 0.3 s past its last
        // event (`0x592BD0`).
        if let Some(point) = hit.point {
            match state.world_record.as_mut() {
                Some(record) if record.retained(tick) => {
                    record.last_tick = tick;
                    record.point = Some(point);
                }
                _ => state.world_record = Some(Record::new(tick, Some(point), 3, 0)),
            }
        }
        if state
            .world_record
            .as_ref()
            .is_some_and(|record| !record.retained(tick))
        {
            state.world_record = None;
        }
        // Its pose off the body (`0x5A2B60`), its place following it along
        // its lane as a driving car's does.
        let (origin, axes) = struck::pose(body);
        let velocity = body.rigid.velocity;
        let spin = body.rigid.spin;
        let heading = axes[0][1].atan2(axes[0][0]);
        // `0x5ECBA0` in the car's update (`0x6012B0`), after the mover's
        // step: the body touching (an event of the world's or the props'
        // contact this step; ours: its touches with the other cars are not
        // counted here), four wheels down and the original's ground from
        // the centre of gravity (the mellow body's `rigid.position`, `+0x60`)
        // over it by more than 0.25 m ask the reset (`+0x96C`), spent by
        // the next update as `0x604740`'s is (role 3).
        let cog = body.rigid.position;
        if crate::no_ground::under_the_ground(hit.point.is_some(), wheels, cog[2], &mut || {
            world.original_height(index, cog)
        }) {
            self.no_ground.resize(self.cars.len(), false);
            self.no_ground[index] = true;
            self.tally.under_ground += 1;
        }
        let mut forks = self.brains[index].forks();
        let progress = network.locate_on_walk(
            &car.place,
            [origin[0], origin[1]],
            crate::ai_route::reach(car.speed),
            &mut forks,
        );
        let mut place = car.place;
        let open = network.walk(&mut place, progress, &mut forks);
        let brain = &mut self.brains[index];
        brain.shift = crate::traffic_avoid::shifted(brain.shift, progress);
        let car = &mut self.cars[index];
        car.place = place;
        car.position = origin;
        car.axes = axes;
        car.heading = heading;
        car.speed = velocity[0].hypot(velocity[1]);
        car.steer = steer;
        car.braking = struck::brake_lamp(TRAFFIC_KIND, Some(brake), &mut car.brake_stamp, tick);
        car.on_road = true;
        car.state = State::Struck { velocity, spin };
        open
    }

    /// A move written back to its car; false where its road ended.
    fn write_move(&mut self, index: usize, moved: Moved) -> bool {
        self.brains[index].shift = moved.shift;
        let tick = ticks(self.clock);
        let car = &mut self.cars[index];
        car.place = moved.place;
        car.position = moved.position;
        car.axes = moved.axes;
        car.heading = moved.heading;
        car.speed = moved.speed;
        car.steer = moved.steer;
        car.braking = crate::traffic_struck::brake_lamp(
            TRAFFIC_KIND,
            Some(moved.brake),
            &mut car.brake_stamp,
            tick,
        );
        car.on_road = moved.on_road;
        moved.open
    }

    /// One driving car's whole step, its think, its controls and its move;
    /// false where its road ends (the tests'; `update_on` thinks in order
    /// and runs the rest on its runner).
    #[cfg(test)]
    fn drive(
        &mut self,
        network: &Network,
        index: usize,
        others: &[crate::traffic_avoid::Other],
        dt: f32,
        fitted: bool,
        ground: &mut dyn FnMut([f32; 2], f32) -> Option<f32>,
    ) -> bool {
        self.think(network, index, others);
        let mover = Movers {
            network,
            cars: &self.cars,
            models: &self.models,
            dt,
            clock: self.clock,
        };
        let brain = &mut self.brains[index];
        let controls = mover.controls(index, brain);
        let moved = mover.moved(index, brain, controls, fitted, ground);
        self.write_move(index, moved)
    }

    /// The car's think on its turn (`0x429D90`): the lane's points ahead,
    /// Avoid Cars or the lane's drive (`traffic_avoid`), the intersections
    /// (`traffic_junction`), a lane change's request, and the goal's
    /// controls into the driver's target.
    fn think(&mut self, network: &Network, index: usize, others: &[crate::traffic_avoid::Other]) {
        use crate::traffic_avoid as avoid;
        use crate::traffic_driver as law;
        let mut car = self.cars[index];
        let half = self.models[car.model].half;
        if !(self.brains[index].fresh || law::thinks(self.frame, self.cars.len(), index)) {
            return;
        }
        let reach = crate::ai_route::reach(car.speed);
        let one_ahead = [
            car.position[0] + car.heading.cos(),
            car.position[1] + car.heading.sin(),
        ];
        if self.brains[index].stopped {
            // `0x429F2B`: each think of a stopped car holds it so.
            let brain = &mut self.brains[index];
            brain.ahead = Some(one_ahead);
            brain.target = 0.0;
            brain.driver.brake_lock = 0.0;
            return;
        }
        // The lane counted on the car's own way, 2 to 5.
        let mut lane = car.place.lane - if car.place.forward { 0 } else { 4 };
        // The route context (`0x428720`) and its refresh (`0x428030`) before
        // the action, which decides the forks the walk then follows
        // (`traffic_collection`); the walk's own where no collection (a
        // hand-built network).
        let refreshed = match (&self.collection, &self.models[car.model].tuning) {
            (Some(file), Some(tuning)) => {
                let brain = &mut self.brains[index];
                Some(crate::traffic_collection::refresh(
                    &mut brain.route,
                    file,
                    network,
                    &car.place,
                    lane,
                    &crate::traffic_collection::Car {
                        position: car.position,
                        half_width: half[1],
                        speed: car.speed,
                        coord: car.coord,
                    },
                    tuning,
                    brain.fresh,
                    brain.seed,
                    &mut brain.decisions,
                ))
            }
            _ => None,
        };
        if refreshed == Some(crate::traffic_collection::Refresh::Lost) {
            // No node (`0x429E76`): `0x4023E0`'s point a metre ahead, the
            // handbrake, and `+0x710`, until it is placed again.
            let brain = &mut self.brains[index];
            brain.stopped = true;
            brain.fresh = false;
            brain.ahead = Some(one_ahead);
            brain.target = 0.0;
            brain.driver.brake_lock = 0.0;
            self.tally.lost[1] += 1;
            return;
        }
        let collection = refreshed.is_some_and(|r| r.held());
        // A car the search gave a node (`0x42CDC0`): the walk put on it, in
        // the lane `0x4233E0` asked there (ours: the place follows the
        // controller's node).
        let mut reacquired = false;
        if let Some(crate::traffic_collection::Refresh::Held(Some(found))) = refreshed {
            self.tally.lost[0] += 1;
            if let Some(place) = crate::traffic_collection::walk_from(
                network,
                &found,
                lane,
                [car.position[0], car.position[1]],
                reach,
                &mut self.brains[index].forks(),
            ) {
                car.place = place;
                self.cars[index].place = place;
                lane = place.lane - if place.forward { 0 } else { 4 };
                reacquired = true;
            }
        }
        // A placed car's collection decides the forks of the point it
        // stands on; its place follows onto the road taken there.
        if collection
            && self.brains[index].fresh
            && network.turn_here(&mut car.place, &mut self.brains[index].forks())
        {
            self.cars[index].place = car.place;
            lane = car.place.lane - if car.place.forward { 0 } else { 4 };
        }
        let walk = |brain: &law::Brain, place: &Place| {
            network.ahead(place, reach, law::WALK_POINTS, &mut brain.forks())
        };
        let mut points = walk(&self.brains[index], &car.place);
        if reacquired {
            // The request on the new lane plans from where the car stands
            // (`0x405410`, the context's path cleared).
            let on = avoid::project(&points, lane, [car.position[0], car.position[1]]);
            let offset = on.map_or(0.0, |on| on.against()[lane - 2]);
            self.brains[index].shift = if offset.is_finite() { offset } else { 0.0 };
        }
        // The route context's lane shift (`0x428A8D`, every think through
        // `0x429E6B`): a lane the car's road lacks, or one ending within
        // the walk, moves to the first permitted within 3, else the
        // nearest (descriptor 3); through N59's lane change.
        {
            let carried = points
                .first()
                .map_or([false; 4], |first| first.lanes.map(f32::is_finite));
            let (ends, end) = avoid::lane_ends(&points);
            let mut allowed = [false; 10];
            allowed[2..6].copy_from_slice(&carried);
            let permit = crate::ai_actions::LanePermit {
                allowed,
                drag: false,
                ends,
                end,
                kind: 4,
                rows: &[],
                position: 0.0,
                direction: 0,
                ai: false,
            };
            let position = [car.position[0], car.position[1]];
            let on = avoid::project(&points, lane, position);
            let brain = &mut self.brains[index];
            let state = &mut brain.shift_seed;
            let mut draw = || {
                let (next, value) = crate::ai_collection::random(*state, 1.0);
                *state = next;
                value
            };
            let nearest = || {
                on.and_then(|on| avoid::nearest_lane(&on.against(), carried))
                    .map(|l| l as i32)
            };
            let shifted =
                crate::ai_actions::lane_shift(lane as i32, &permit, &mut draw, 3, &nearest)
                    .and_then(|l| usize::try_from(l).ok())
                    .filter(|&l| l != lane && (2..=5).contains(&l));
            if let (Some(new), Some(on)) = (shifted, on) {
                let offset = on.against()[new - 2];
                brain.shift = if offset.is_finite() { offset } else { 0.0 };
                let car = &mut self.cars[index];
                car.place.lane = new + if car.place.forward { 0 } else { 4 };
                points = walk(brain, &car.place);
                lane = new;
            }
        }
        let me = avoid::Other {
            id: index,
            position: [car.position[0], car.position[1]],
            velocity: car.velocity(),
            heading: car.heading,
            half: [half[0], half[1]],
            human: false,
        };
        // Drive Traffic Lane's speed, the controller's top
        // (`0x41E7A0`), unless Avoid Cars runs.
        let mut action = law::TOP_SPEED;
        let rows = avoid::rows(&points, lane, &me, others);
        let junction = rows.as_ref().and_then(|_| {
            crate::traffic_junction::find(network, &points, car.position, car.place.forward)
        });
        if junction.is_none() {
            if let Some(slot) = self.crossings.slots.get_mut(index) {
                *slot = None;
            }
        }
        if let (Some((own, rows)), Some(ahead)) = (&rows, junction) {
            // An intersection on the car's roads: "Obey traffic
            // intersections" at 600 over Avoid Cars' 300 (`0x426C20`).
            self.brains[index].avoid = None;
            action = crate::traffic_junction::think(
                &mut self.crossings,
                network,
                index,
                &ahead,
                own,
                rows,
                lane,
                law::TOP_SPEED,
            );
        } else if let Some((own, rows)) = rows {
            let carried = points
                .first()
                .map_or([false; 4], |first| first.lanes.map(f32::is_finite));
            let brain = &mut self.brains[index];
            let decision = avoid::think(
                &mut brain.avoid,
                &avoid::Scene {
                    own,
                    rows: &rows,
                    carried,
                    lane,
                    top: law::TOP_SPEED,
                },
            );
            action = decision.speed;
            if decision.lane != lane {
                // The request `[lane, 0, 0.151, 0]`: the path from where
                // the car stands to the new lane's line.
                brain.shift = own.lane(decision.lane);
                let car = &mut self.cars[index];
                car.place.lane = decision.lane + if car.place.forward { 0 } else { 4 };
                points = walk(brain, &car.place);
            }
        }
        let shift = self.brains[index].shift;
        if collection {
            // The action's path on the collection, in the lane the action
            // left the car in: with the planner On its request planned
            // (`0x420D40`: the driver's path kept, then stepped toward the
            // lane), Off the lane points; the goal's controls on its speeds
            // (`0x41C380`).
            let place = self.cars[index].place;
            let lane = place.lane - if place.forward { 0 } else { 4 };
            let nodes: Vec<[f32; 2]> = if self.planner {
                let drag = self.race_file.is_some_and(|file| file.drag);
                let velocity = car.velocity();
                let body = [car.heading.cos(), car.heading.sin()];
                let plan_car = crate::ai_route::PlanCar {
                    position: car.position,
                    velocity: [velocity[0], velocity[1], 0.0],
                    body,
                    heading: crate::ai_planner::heading16(body[0], body[1]),
                    signed_speed: car.speed,
                    speed: car.speed,
                    half_width: half[1],
                    half_length: half[0],
                    child: false,
                };
                let brain = &mut self.brains[index];
                brain.request = crate::traffic_collection::request(lane);
                if let Some(file) = &self.collection {
                    crate::traffic_collection::plan(
                        &mut brain.route,
                        &file.network,
                        &brain.request,
                        &plan_car,
                        drag,
                    );
                }
                brain
                    .route
                    .path
                    .nodes
                    .iter()
                    .map(|n| [n[0], n[1]])
                    .collect()
            } else {
                // Ours: the collection's lane points from the car's element,
                // off the lane by the shift as it closes.
                let brain = &self.brains[index];
                let (_, coord) =
                    crate::traffic_collection::locate(&brain.route, car.position, lane);
                let path = self.collection.as_ref().map_or_else(Vec::new, |file| {
                    crate::traffic_collection::path(&brain.route, &file.network, lane)
                });
                crate::traffic_collection::shifted(&path, coord, shift)
            };
            let brain = &self.brains[index];
            let target = crate::traffic_collection::goal_speed(
                &brain.route,
                car.position,
                lane,
                car.speed,
                action,
                false,
            );
            self.brains[index].think_on(&nodes, target);
            return;
        }
        // The path's points off the lane by the shift as it closes.
        let length = network.segment_length(car.place.route, car.place.segment);
        let coord = if car.place.forward {
            car.place.along
        } else {
            length - car.place.along
        };
        let walked: Vec<([f32; 2], f32)> = points
            .iter()
            .map(|point| ([point.position[0], point.position[1]], point.coord))
            .collect();
        for (point, by) in points
            .iter_mut()
            .zip(crate::traffic_collection::shifted(&walked, coord, shift))
        {
            point.position[0] = by[0];
            point.position[1] = by[1];
        }
        self.brains[index].think(
            &points,
            &law::ThinkCar {
                coord,
                speed: car.speed,
                action,
                parked: false,
            },
        );
    }
}

/// A struck car's body as the props read a car's (`props::CarBody`): its
/// model's box about its body's centre, its velocity, spin and mass.
/// A struck car between its mover's frame and the world's contact: the
/// car as the step began, the step's tick, its controls' steering and
/// brake, and the body's wheels and state after the mover.
#[derive(Clone, Copy, Debug)]
struct StruckPending {
    index: usize,
    car: Car,
    tick: u32,
    steer: f32,
    brake: f32,
    wheels: usize,
    after: CarState,
}

fn struck_body(model: &Model, body: &Mellow) -> CarBody {
    let m = &body.rigid.matrix;
    let (origin, _) = crate::traffic_struck::pose(body);
    let forward = {
        let length = m[0].hypot(m[1]).max(1.0e-6);
        [m[0] / length, m[1] / length]
    };
    let centre = crate::car_hull::transform(m, model.centre);
    CarBody {
        centre: std::array::from_fn(|h| origin[h] + centre[h]),
        forward,
        half: model.half,
        velocity: [body.rigid.velocity[0], body.rigid.velocity[1]],
        vertical_speed: body.rigid.velocity[2],
        yaw_rate: body.rigid.spin[2],
        mass: model.mass,
        yaw_inertia: model.mass
            * (4.0 * model.half[0] * model.half[0] + 4.0 * model.half[1] * model.half[1])
            / 12.0,
    }
}

/// A car's state as its pose and its velocity stand (the traffic mover's
/// car as `0x5A2A60` reads it): its centre of mass on its axes.
fn car_state(car: &Car, spec: &crate::ai_mellow::MellowSpec) -> CarState {
    let mut rotation = crate::car_hull::IDENTITY;
    for (axis, lanes) in car.axes.iter().enumerate() {
        rotation[axis * 4..axis * 4 + 3].copy_from_slice(lanes);
    }
    let lift = crate::car_hull::transform(&rotation, spec.body.cog);
    let (velocity, omega) = match car.state {
        State::Struck { velocity, spin } => (velocity, spin),
        _ => {
            let [x, y] = car.velocity();
            ([x, y, 0.0], [0.0; 3])
        }
    };
    crate::car_contact::state_of(
        std::array::from_fn(|h| car.position[h] + lift[h]),
        rotation,
        velocity,
        omega,
    )
}

/// The world's highest drive surface under a point at or under a ceiling,
/// if any is loaded there; shared by the moves' threads.
pub type Ground<'a> = dyn Fn([f32; 2], f32) -> Option<f32> + Sync + 'a;

/// Runs a task for every index below a count, in any order and on any
/// thread, returning when all are done (`fork_join::ForkJoin::run`).
pub type Runner<'a> = &'a dyn Fn(usize, &(dyn Fn(usize) + Sync));

/// A driving car's move this frame, as [`Movers::moved`] computes it and
/// [`Traffic::update_on`] writes it back.
struct Moved {
    place: Place,
    position: [f32; 3],
    axes: [[f32; 3]; 3],
    heading: f32,
    speed: f32,
    steer: f32,
    brake: f32,
    /// The brain's lane-change offset as its road closes it.
    shift: f32,
    on_road: bool,
    /// False where its road ends.
    open: bool,
}

/// What a move reads: its own car, the models, its brain, the world.
struct Movers<'a> {
    network: &'a Network,
    cars: &'a [Car],
    models: &'a [Model],
    dt: f32,
    clock: f32,
}

impl Movers<'_> {
    /// The original's driver (`traffic_driver`) each frame: the shared
    /// driver's steering word, gas and brake toward what the car's last
    /// think left in its `brain`. Returns the front wheels' angle, the gas
    /// and the brake for the mover. It reads and writes its own car's brain
    /// alone, so the cars' run in any order (item 62).
    fn controls(&self, index: usize, brain: &mut crate::traffic_driver::Brain) -> (f32, f32, f32) {
        let car = &self.cars[index];
        let model = &self.models[car.model];
        let driven = brain.frame(
            &crate::traffic_driver::FrameCar {
                position: [car.position[0], car.position[1]],
                heading: car.heading,
                speed: car.speed,
                // The mover's step runs along the heading (ours: its chord
                // turns half the step's angle more).
                travel: car.heading,
                steer_scale: model.steer_scale,
                half_width: model.half[1],
                half_length: model.half[0],
            },
            self.dt,
            self.clock,
        );
        (
            crate::ai_racer::steering_radians(driven.steering_word),
            driven.gas,
            driven.brake,
        )
    }

    /// One driving car's move by its controls: the mover's step, its place
    /// along its lane, and its stand on the ground (`brain` read for its
    /// forks and its lane change).
    fn moved(
        &self,
        index: usize,
        brain: &crate::traffic_driver::Brain,
        (steer, gas, brake): (f32, f32, f32),
        fitted: bool,
        ground: &mut dyn FnMut([f32; 2], f32) -> Option<f32>,
    ) -> Moved {
        let network = self.network;
        let car = self.cars[index];
        let model = &self.models[car.model];
        let mut mover = Mover {
            position: [car.position[0], car.position[1]],
            heading: car.heading,
            speed: car.speed,
        };
        mover.step(
            steer,
            gas,
            brake,
            model.wheelbase.max(1.0),
            model.rear,
            self.dt,
        );
        // The place: where the car now stands on its lane's walk, as the
        // collection's refresh locates it (`0x428030`, `0x4198C0`), over
        // the forks its collection took (`traffic_collection`).
        let mut forks = brain.forks();
        let progress = network.locate_on_walk(
            &car.place,
            mover.position,
            crate::ai_route::reach(car.speed),
            &mut forks,
        );
        let mut place = car.place;
        // A lane change's offset closes with the road run
        // (`traffic_avoid::shifted`).
        let shift = crate::traffic_avoid::shifted(brain.shift, progress);
        let open = network.walk(&mut place, progress, &mut forks);
        let lift = model.lift;
        // The route's height is in eighths of a metre; the road's own, where
        // it is loaded and near it, stands the car (ours).
        let road = network
            .locate(&place)
            .map_or(car.position[2] - lift, |(position, _)| position[2]);
        let mut near_road = |point: [f32; 2]| road_under(&mut *ground, point, road);
        let heading = wrap(mover.heading);
        // Near the player, on the ground under its four wheels and tilted to
        // it, as the original stands a traffic car after its step
        // (`0x5F5010`; run 0131 mark 4: level, the cars "floating in the
        // hills"); else level on the road under its middle.
        let pose = if fitted {
            fit(model, mover.position, heading, &mut near_road)
        } else {
            None
        };
        let middle = match pose {
            Some(_) => None,
            None => near_road(mover.position),
        };
        let on_road = pose.is_some() || middle.is_some();
        let (height, axes) =
            pose.unwrap_or_else(|| (middle.unwrap_or(road) + lift, level(heading)));
        Moved {
            place,
            position: [mover.position[0], mover.position[1], height],
            axes,
            heading,
            speed: mover.speed,
            steer,
            brake,
            shift,
            on_road,
            open,
        }
    }
}

/// Free roam's seconds as the contact's ticks (4,000 a second).
fn ticks(clock: f32) -> u32 {
    (f64::from(clock) * f64::from(crate::car_contact::TICKS_PER_SECOND)) as u32
}

fn wrap(angle: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut a = angle % tau;
    if a > std::f32::consts::PI {
        a -= tau;
    } else if a < -std::f32::consts::PI {
        a += tau;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test player rolling where it stands: over 1 m/s, so free roam's
    /// stationary hold (`0x4112A0`) leaves the recycler placing.
    const ROLLING: [f32; 2] = [2.0, 0.0];

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    const ROUTES: &str = "../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin";
    const PATHS: &str = "../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin";

    fn run(gas: f32, brake: f32, from: f32, seconds: f32) -> f32 {
        let mut mover = Mover {
            position: [0.0; 2],
            heading: 0.0,
            speed: from,
        };
        for _ in 0..(seconds * 60.0).round() as usize {
            mover.step(0.0, gas, brake, 2.662, -1.323, 1.0 / 60.0);
        }
        mover.speed
    }

    /// `TrafficMover`'s speed against TRAFFIC.md T4.2's vectors (dt 1/60).
    #[test]
    fn the_mover_speeds_as_the_original() {
        assert!((run(1.0, 0.0, 0.0, 1.0) - 3.3910).abs() < 0.001);
        assert!((run(1.0, 0.0, 0.0, 5.0) - 13.9671).abs() < 0.002);
        assert!((run(1.0, 0.0, 0.0, 10.0) - 23.0407).abs() < 0.003);
        assert!((run(1.0, 0.0, 0.0, 12.0) - TOP_SPEED).abs() < 1.0e-4);
        assert!((run(0.0, 1.0, TOP_SPEED, 1.0) - 6.1878).abs() < 0.002);
        assert!((run(0.0, 0.5, 20.0, 1.0) - 10.5072).abs() < 0.002);
    }

    /// One turning step of the 4DR_SEDAN, T4.2's vector.
    #[test]
    fn the_mover_turns_as_the_original() {
        let mut mover = Mover {
            position: [0.0; 2],
            heading: 0.0,
            speed: 10.0,
        };
        mover.step(0.1, 0.0, 0.0, 2.662, -1.323, 1.0 / 60.0);
        assert!(
            (mover.position[0] - 0.166_640).abs() < 1.0e-5,
            "{:?}",
            mover.position
        );
        assert!(
            (mover.position[1] - 0.008_805).abs() < 1.0e-5,
            "{:?}",
            mover.position
        );
        assert!(
            (mover.heading - 0.006_261).abs() < 1.0e-5,
            "{}",
            mover.heading
        );
    }

    /// The records, the count and the spacing as TRAFFIC.md reads them.
    #[test]
    fn the_data_reads() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let models = models(&globalb);
        assert_eq!(models.len(), 15);
        assert_eq!(models[0].name, "TAXI");
        let bus = models.iter().find(|model| model.name == "BUS").unwrap();
        assert_eq!(bus.caps, [0; 5]);
        assert!((bus.mass - 6500.0).abs() < 1.0);
        let sedan = models
            .iter()
            .find(|model| model.name == "4DR_SEDAN")
            .unwrap();
        assert_eq!(sedan.skins.len(), 8);
        // The fit's wheels and centre of gravity (`0x5F49F0`): the front
        // left first, the record's `+0x120` and `+0x110`.
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0e-5);
        assert!(
            near(sedan.points[0], [1.339, 0.774, 0.129]),
            "{:?}",
            sedan.points
        );
        assert!(
            near(sedan.points[2], [-1.323, -0.758, 0.129]),
            "{:?}",
            sedan.points
        );
        assert!(near(sedan.cog, [0.0, 0.0, 0.25]), "{:?}", sedan.cog);
        assert!(
            (sedan.wheelbase - 2.662).abs() < 0.01,
            "{}",
            sedan.wheelbase
        );
        assert_eq!(free_roam_count(&globalb), Some(16));
        // A race's (R5): setting 0 none; each setting and way its track's
        // byte, never over 16; print the career's circuit and sprint of run
        // 0140 and run 0147 for the record.
        assert_eq!(race_count(&globalb, 4164, 0, false), Some(0));
        for track in [4164i16, 4083, 4014] {
            let counts: Vec<_> = (1..=3u8)
                .flat_map(|setting| {
                    [false, true].map(|backward| race_count(&globalb, track, setting, backward))
                })
                .collect();
            println!("track {track}: {counts:?}");
            assert!(counts
                .iter()
                .all(|count| count.is_some_and(|c| c <= MOST_CARS)));
        }
        let pairs = spacing(&globalb).unwrap();
        assert_eq!(pairs[8], [20.0, 25.0]);
        assert_eq!(pairs[0], [240.0, 300.0]);
    }

    fn traffic() -> Option<(Traffic, Network)> {
        let globalb = std::fs::read(GLOBALB).ok()?;
        let network = Network::parse(&std::fs::read(ROUTES).ok()?).ok()?;
        let zones = crate::shops::parse_zones(&std::fs::read(PATHS).ok()?);
        Some((
            Traffic::new(
                models(&globalb),
                free_roam_count(&globalb)?,
                spacing(&globalb)?,
                zones,
                0x1234_5678,
            ),
            network,
        ))
    }

    /// The sedan's record as the fit reads it.
    /// Item 199: the fit on a body's own points, radii and centre of
    /// gravity is the model's (`0x5F49F0`).
    #[test]
    fn the_fit_on_points_is_the_models() {
        let model = sedan();
        let mut ground = |p: [f32; 2]| Some(0.25 + 0.05 * p[0] - 0.02 * p[1]);
        let whole = fit(&model, [3.0, -2.0], 0.7, &mut ground);
        let radii = std::array::from_fn(|index| model.wheels[index][2]);
        let parts = fit_points(
            &model.points,
            radii,
            model.cog,
            [3.0, -2.0],
            0.7,
            &mut ground,
        );
        assert!(whole.is_some());
        assert_eq!(whole, parts);
    }

    fn sedan() -> Model {
        let points = [
            [1.339, 0.774, 0.129],
            [1.339, -0.774, 0.129],
            [-1.323, -0.758, 0.129],
            [-1.323, 0.758, 0.129],
        ];
        let wheels = points.map(|p| [p[0], p[1], 0.325, p[2]]);
        Model {
            name: "4DR_SEDAN".to_string(),
            type_index: 0x28,
            skins: vec![1],
            caps: [2; 5],
            keep: [false; 5],
            mass: 1800.0,
            wheelbase: 2.662,
            rear: -1.323,
            wheels,
            points,
            cog: [0.0, 0.0, 0.25],
            lift: 0.196,
            half: [2.33, 0.83, 0.75],
            centre: [0.008, 0.0, 0.75],
            steer_scale: 1.0,
            mellow: None,
            rating: 0.0,
            tuning: None,
        }
    }

    /// On level ground the fit stands the car `lift` over the road on level
    /// axes; on a slope it tilts the car to the plane under its wheels and
    /// lifts its centre of gravity by the up's height (`0x5F49F0`); with a
    /// wheel off the ground there is no fit.
    #[test]
    fn a_car_stands_on_the_ground_under_its_wheels() {
        let model = sedan();
        let heading = 0.7f32;
        let (height, axes) = fit(&model, [10.0, 20.0], heading, &mut |_| Some(5.0)).unwrap();
        assert!((height - (5.0 + model.lift)).abs() < 1.0e-5, "{height}");
        for (axis, expected) in axes.iter().zip(level(heading)) {
            for (a, b) in axis.iter().zip(expected) {
                assert!((a - b).abs() < 1.0e-5, "{axes:?}");
            }
        }
        // A plane rising 0.1 forward and 0.05 to the left of a car facing
        // along x: pitched and rolled with it.
        let plane = |p: [f32; 2]| 0.1 * p[0] + 0.05 * p[1];
        let (height, [forward, left, up]) =
            fit(&model, [0.0, 0.0], 0.0, &mut |p| Some(plane(p))).unwrap();
        assert!(
            (forward[2] / forward[0] - 0.1).abs() < 1.0e-4,
            "{forward:?}"
        );
        assert!(forward[1].abs() < 1.0e-5, "{forward:?}");
        assert!((left[2] / left[1] - 0.05).abs() < 1.0e-4, "{left:?}");
        let normal = [-0.1f32, -0.05, 1.0];
        let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
        for axis in 0..3 {
            assert!((up[axis] - normal[axis] / length).abs() < 1.0e-3, "{up:?}");
        }
        let mean = model
            .points
            .iter()
            .map(|p| plane([p[0], p[1]]))
            .sum::<f32>()
            / 4.0;
        let expected = mean + (model.lift + 0.25) / up[2] - 0.25;
        assert!((height - expected).abs() < 1.0e-5, "{height} {expected}");
        assert!(height > model.lift);
        // The plane read back off the stand is the ground it stood on, all
        // over the footprint, whichever way the car faces.
        for turn in 0..8 {
            let heading = 0.8 * turn as f32;
            let origin = [12.0f32, -7.0];
            let (height, axes) = fit(&model, origin, heading, &mut |p| Some(plane(p))).unwrap();
            let stand = stand_of(&model, [origin[0], origin[1], height], heading, &axes);
            for (x, y) in [(-3.0, -1.0), (3.0, 1.0), (0.0, 0.0), (2.0, -3.0)] {
                let at = [origin[0] + x, origin[1] + y];
                assert!(
                    (stand.height(at) - plane(at)).abs() < 2.0e-3,
                    "{turn} {at:?}"
                );
            }
        }
        // One wheel over nothing.
        let mut count = 0;
        assert_eq!(
            fit(&model, [0.0, 0.0], 0.0, &mut |_| {
                count += 1;
                (count != 3).then_some(0.0)
            }),
            None
        );
    }

    /// Standing on route 101's line, a minute fills the roads: cars placed
    /// no nearer than 250 m, each on a lane, driving, and the whole run
    /// finite.
    /// `0x4112A0` on free roam over the whole list, every race distance 0:
    /// a rolling player with every traffic car parked places; one traffic
    /// car standing anywhere holds it; moving, it does not; nor at 30 m/s.
    #[test]
    fn a_standing_traffic_car_holds_free_roams_placement() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let start = network.point(route, 10).unwrap().position;
        let mut player = Player {
            position: [start[0], start[1]],
            height: 0.0,
            velocity: ROLLING,
            heading: 0.0,
            half: [2.3, 0.95],
        };
        assert!(traffic.cars.iter().all(|car| !car.shown()));
        assert!(!traffic.free_roam_stationary(&player));
        traffic.cars[0].state = State::Driving;
        traffic.cars[0].position = [start[0] + 2000.0, start[1], 0.0];
        traffic.cars[0].speed = 0.5;
        assert!(traffic.free_roam_stationary(&player));
        traffic.cars[0].speed = 5.0;
        assert!(!traffic.free_roam_stationary(&player));
        traffic.cars[0].speed = 0.5;
        player.velocity = [30.0, 0.0];
        assert!(!traffic.free_roam_stationary(&player));
    }

    /// `0x4112A0` on free roam: a player standing (under 1 m/s) is in its
    /// own list at a race distance of 0, so the spacing is 99999 and every
    /// candidate's placement fails; rolling, the roads fill.
    #[test]
    fn a_standing_player_holds_free_roams_placement() {
        let Some((mut standing, network)) = traffic() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let start = network.point(route, 10).unwrap().position;
        let mut player = Player {
            position: [start[0], start[1]],
            height: 0.0,
            velocity: [0.0, 0.0],
            heading: 0.0,
            half: [2.3, 0.95],
        };
        for _ in 0..600 {
            standing.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, h| Some(h),
                &mut NoWorld,
            );
        }
        assert_eq!(standing.tally.placed, 0, "{:?}", standing.tally);
        assert!(standing.tally.failed > 0, "{:?}", standing.tally);
        let Some((mut rolling, _)) = traffic() else {
            return;
        };
        player.velocity = ROLLING;
        for _ in 0..600 {
            rolling.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, h| Some(h),
                &mut NoWorld,
            );
        }
        assert!(rolling.tally.placed > 0, "{:?}", rolling.tally);
    }

    /// The placement walks from the player's controller's route point
    /// (`0x5EC0B0`) wherever the player stands: a player 200 m from any
    /// traffic point, past the port's old 60 m reach, still has traffic
    /// placed from its tracker's node; with no node it has none.
    #[test]
    fn the_placement_walks_from_the_players_route_point() {
        let Some((mut far, network)) = traffic() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let start = network.point(route, 10).unwrap().position;
        // Straight up the map from the point until no traffic point is
        // within the old reach.
        let mut position = [start[0], start[1]];
        while network.nearest(position, PLAYER_REACH).is_some() {
            position[1] += 10.0;
        }
        let player = Player {
            position,
            height: 0.0,
            velocity: ROLLING,
            heading: 0.0,
            half: [2.3, 0.95],
        };
        far.player_point = Some((route, 10));
        for _ in 0..600 {
            far.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, h| Some(h),
                &mut NoWorld,
            );
        }
        assert!(far.tally.placed > 0, "{:?}", far.tally);
        let Some((mut none, _)) = traffic() else {
            return;
        };
        for _ in 0..600 {
            none.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, h| Some(h),
                &mut NoWorld,
            );
        }
        assert_eq!(none.tally.placed, 0, "{:?}", none.tally);
    }

    #[test]
    fn a_minute_fills_the_roads() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let start = network.point(route, 10).unwrap().position;
        let player = Player {
            position: [start[0], start[1]],
            height: 0.0,
            velocity: ROLLING,
            heading: 0.0,
            half: [2.3, 0.95],
        };
        let mut nearest = f32::INFINITY;
        for step in 0..3_600 {
            let before: Vec<bool> = traffic.cars.iter().map(Car::shown).collect();
            traffic.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, height| Some(height),
                &mut NoWorld,
            );
            for (car, was) in traffic.cars.iter().zip(before) {
                if car.shown() && !was {
                    let away = (car.position[0] - player.position[0])
                        .hypot(car.position[1] - player.position[1]);
                    nearest = nearest.min(away);
                }
                assert!(car.position.iter().all(|v| v.is_finite()), "step {step}");
            }
        }
        assert!(
            traffic.shown() >= 6,
            "{} shown, {:?}",
            traffic.shown(),
            traffic.tally
        );
        // `0x409840` tests the route point; the car stands on its lane,
        // up to a lane's width nearer (247.6 m since free roam's placement
        // is `0x42E9F0`'s).
        assert!(
            nearest >= RECYCLE_DISTANCE - 6.0,
            "one placed {nearest} m off"
        );
        assert!(traffic
            .cars
            .iter()
            .filter(|car| car.shown())
            .all(|car| car.speed <= TOP_SPEED));
    }

    /// N59b in the city centre: three minutes of traffic round Bayview's
    /// first intersection, the player beside it; cars meet the yields, and
    /// none is held at one for long.
    #[test]
    fn the_yields_hold_no_car_for_long() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let crossing = network.intersections[0];
        let route = network
            .route_index(u16::try_from(crossing.routes[0]).unwrap())
            .unwrap();
        let point = network
            .point(route, usize::try_from(crossing.points[0]).unwrap())
            .unwrap();
        // Off every road, to the side: a player standing in a lane holds
        // it, as the action tries no lane and a one-lane road has none.
        let (at, way) = (point.position, point.tangent);
        let off = (1..40)
            .map(|step| step as f32 * 5.0)
            .flat_map(|reach| [reach, -reach])
            .map(|reach| [at[0] + way[1] * reach, at[1] - way[0] * reach])
            .find(|&[x, y]| {
                !network.on_road([x, y, at[2]]) && network.nearest([x, y], 30.0).is_none()
            })
            .expect("a place off the roads");
        let player = Player {
            position: off,
            height: 0.0,
            velocity: ROLLING,
            heading: 0.0,
            half: [2.3, 0.95],
        };
        let mut held = vec![0.0f32; traffic.cars.len()];
        let mut longest = 0.0f32;
        let mut met = 0usize;
        for _ in 0..(180 * 60) {
            traffic.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, height| Some(height),
                &mut NoWorld,
            );
            for (index, car) in traffic.cars.iter().enumerate() {
                let waiting = traffic.crossings.slots[index].is_some();
                if waiting {
                    met += 1;
                }
                if waiting && car.state == State::Driving && car.speed < 0.5 {
                    held[index] += 1.0 / 60.0;
                    longest = longest.max(held[index]);
                } else {
                    held[index] = 0.0;
                }
            }
        }
        assert!(met > 0, "no car met an intersection");
        assert!(longest < 30.0, "a car held {longest} s");
    }

    /// Two minutes of Bayview's traffic: how far a driving car strays from
    /// its lane's place, and how fast the cars go.
    fn lane_keeping() -> Option<(f32, f32, f32, usize)> {
        let (mut traffic, network) = traffic()?;
        let route = network.route_index(101).unwrap();
        let start = network.point(route, 10).unwrap().position;
        let player = Player {
            position: [start[0], start[1]],
            height: 0.0,
            velocity: ROLLING,
            heading: 0.0,
            half: [2.3, 0.95],
        };
        let (mut worst, mut sum, mut speed, mut samples, mut far) = (0.0f32, 0.0f32, 0.0f32, 0, 0);
        for step in 0..7_200 {
            traffic.update(
                &network,
                &player,
                1.0 / 30.0,
                &mut |_, height| Some(height),
                &mut NoWorld,
            );
            if step < 300 {
                continue;
            }
            for car in traffic
                .cars
                .iter()
                .filter(|car| car.state == State::Driving)
            {
                // Across the lane at its place: the along error is the
                // place's own.
                let (spot, travel) = network.locate(&car.place).unwrap();
                let d = [car.position[0] - spot[0], car.position[1] - spot[1]];
                let off = (d[0] * travel[1] - d[1] * travel[0]).abs();
                worst = worst.max(off);
                sum += off;
                speed += car.speed;
                samples += 1;
                if off > 3.0 {
                    far += 1;
                }
            }
        }
        let n = samples.max(1) as f32;
        Some((worst, sum / n, speed / n, far))
    }

    /// `0x604740` and `0x6012B0`'s role 3 (`no_ground`): on the 32nd
    /// frame each shown car off every polygon asks its reset; its next
    /// update re-places it on its lane where a polygon holds its place
    /// (`0x409770`), and takes it out of the world where none does
    /// (`0x409960`).
    #[test]
    fn a_car_off_every_polygon_is_re_placed_or_taken_out() {
        struct Hole {
            found: bool,
        }
        impl StruckWorld for Hole {
            fn under(&self, _: usize, _: [f32; 3]) -> Option<(f32, [f32; 3])> {
                None
            }
            fn records(&self, _: usize, _: &mut Vec<f32>) {}
            fn begin(&mut self, _: usize, _: &CarState, _: usize, _: f32) {}
            fn contact(&mut self, _: usize, _: &CarState, _: usize, _: &CarBody) -> StruckHit {
                StruckHit::default()
            }
            fn release(&mut self, _: usize) {}
            fn off_every_polygon(&self, _: usize, _: [f32; 2]) -> bool {
                true
            }
            fn polygon_at(&self, _: usize, _: [f32; 2]) -> bool {
                self.found
            }
        }
        for found in [true, false] {
            let Some((mut traffic, network)) = traffic() else {
                return;
            };
            let route = network.route_index(101).unwrap();
            let start = network.point(route, 10).unwrap().position;
            let player = Player {
                position: [start[0], start[1]],
                height: 0.0,
                velocity: ROLLING,
                heading: 0.0,
                half: [2.3, 0.95],
            };
            let ground = |_: [f32; 2], ceiling: f32| Some(0.0f32.min(ceiling));
            for _ in 0..300 {
                traffic.update(&network, &player, 1.0 / 30.0, &ground, &mut NoWorld);
            }
            let mut hole = Hole { found };
            let mut asked = Vec::new();
            for _ in 0..40 {
                traffic.update(&network, &player, 1.0 / 30.0, &ground, &mut hole);
                asked = (0..traffic.cars.len())
                    .filter(|&k| traffic.no_ground[k])
                    .collect();
                if !asked.is_empty() {
                    break;
                }
            }
            assert!(!asked.is_empty(), "no car asked in 32 frames");
            assert!(crate::no_ground::due(traffic.frame as i64));
            assert!(asked.iter().all(|&k| traffic.cars[k].shown()));
            let parked = traffic.tally.parked;
            let points: Vec<(usize, usize)> = asked
                .iter()
                .map(|&k| {
                    let place = traffic.cars[k].place;
                    let point = place.segment + usize::from(!place.forward);
                    (place.route, point)
                })
                .collect();
            traffic.spend_no_ground(&network, &mut hole);
            if found {
                assert_eq!(traffic.tally.no_ground, [asked.len() as u32, 0]);
                for (&k, &(route, point)) in asked.iter().zip(&points) {
                    let car = traffic.cars[k];
                    assert_eq!(car.state, State::Driving);
                    assert_eq!(car.speed, TOP_SPEED);
                    let (spot, _) = network.locate(&car.place).unwrap();
                    assert!((spot[0] - car.position[0]).abs() < 1e-3);
                    let at = network.point(route, point).unwrap().position;
                    let lane = (spot[0] - at[0]).hypot(spot[1] - at[1]);
                    assert!(lane < 12.0, "{lane} m from its point");
                }
            } else {
                assert_eq!(traffic.tally.no_ground, [0, asked.len() as u32]);
                assert_eq!(traffic.tally.parked, parked + asked.len() as u32);
                assert!(asked.iter().all(|&k| traffic.cars[k].state == State::Idle));
            }
            assert!(traffic.no_ground.iter().all(|&asked| !asked));
        }
    }

    /// The moves on other threads and in any order (`update_on`, the
    /// Vita's spare cores) give the same traffic as in order, to the bit:
    /// each car's think and the intersections stay in order, and a move
    /// reads only its own car.
    #[test]
    fn the_moves_on_helpers_match_the_moves_in_order() {
        let run = |runner: Runner<'_>| -> Option<Vec<Car>> {
            let (mut traffic, network) = traffic()?;
            let route = network.route_index(101).unwrap();
            let start = network.point(route, 10).unwrap().position;
            let player = Player {
                position: [start[0], start[1]],
                height: 0.0,
                velocity: ROLLING,
                heading: 0.0,
                half: [2.3, 0.95],
            };
            // A slope, so the fit's tilt is read too.
            let ground = |p: [f32; 2], ceiling: f32| Some((0.02 * p[0] - 0.01 * p[1]).min(ceiling));
            for _ in 0..900 {
                traffic.update_on(&network, &player, 1.0 / 30.0, &ground, &mut NoWorld, runner);
            }
            Some(traffic.cars.clone())
        };
        let Some(ordered) = run(&|count, task| (0..count).for_each(task)) else {
            return;
        };
        let pool = crate::fork_join::ForkJoin::new(2, 256 * 1024, std::sync::Arc::new(|_| {}));
        let helped = run(&|count, task| pool.run(count, task)).unwrap();
        let reversed = run(&|count, task| (0..count).rev().for_each(task)).unwrap();
        let driving = ordered
            .iter()
            .filter(|car| car.state == State::Driving)
            .count();
        assert!(driving > 4, "{driving} driving");
        for other in [&helped, &reversed] {
            for (a, b) in ordered.iter().zip(other.iter()) {
                assert_eq!(a.state, b.state);
                assert_eq!(a.position.map(f32::to_bits), b.position.map(f32::to_bits));
                assert_eq!(a.heading.to_bits(), b.heading.to_bits());
                assert_eq!(a.speed.to_bits(), b.speed.to_bits());
                assert_eq!(a.place, b.place);
            }
        }
        let took = pool.take_helped();
        eprintln!("{driving} driving at the end, {took} moves on the helpers");
        assert!(took > 0, "the helpers took no move");
    }

    /// The original's driver keeps its cars on their lanes (the place
    /// follows the car; a car off its lane shows here as the gap between
    /// them).
    #[test]
    fn the_originals_driver_keeps_to_its_lane() {
        let Some(original) = lane_keeping() else {
            return;
        };
        eprintln!(
            "original: worst {:.2} m, mean {:.3} m, speed {:.2} m/s, {} samples over 3 m",
            original.0, original.1, original.2, original.3
        );
        // 2026-10-10: a 0.30 m mean and 5.7 m worst.
        assert!(original.1 < 0.5, "{original:?}");
        assert!(original.0 < 8.0, "{original:?}");
        assert!(original.2 > 10.0, "{original:?}");
    }

    /// A world of flat ground for struck cars (N80): its pairs' records'
    /// severities for the first `frames` frames, a wall across the way at
    /// `wall` (a point, its normal toward the car and the car's half length
    /// in front of its centre), the cars released.
    struct Plain {
        height: f32,
        severities: Vec<f32>,
        frames: usize,
        wall: Option<([f32; 3], [f32; 3], f32)>,
        released: Vec<usize>,
    }

    impl Plain {
        fn at(height: f32) -> Self {
            Self {
                height,
                severities: Vec::new(),
                frames: 0,
                wall: None,
                released: Vec::new(),
            }
        }
    }

    impl StruckWorld for Plain {
        fn under(&self, _: usize, _: [f32; 3]) -> Option<(f32, [f32; 3])> {
            Some((self.height, [0.0, 0.0, 1.0]))
        }
        fn records(&self, _: usize, out: &mut Vec<f32>) {
            if self.frames > 0 {
                out.extend_from_slice(&self.severities);
            }
        }
        fn begin(&mut self, _: usize, _: &CarState, _: usize, _: f32) {}
        fn contact(&mut self, _: usize, state: &CarState, _: usize, _: &CarBody) -> StruckHit {
            self.frames = self.frames.saturating_sub(1);
            let Some((at, normal, half)) = self.wall else {
                return StruckHit::default();
            };
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let gap = dot(std::array::from_fn(|h| state.position[h] - at[h]), normal) - half;
            if gap >= 0.0 {
                return StruckHit::default();
            }
            let mut moved = *state;
            for h in 0..3 {
                moved.position[h] -= normal[h] * gap;
            }
            let into = dot(moved.velocity, normal);
            if into < 0.0 {
                for h in 0..3 {
                    moved.velocity[h] -= normal[h] * into;
                }
            }
            StruckHit {
                state: Some(moved),
                point: Some(state.position),
                ..StruckHit::default()
            }
        }
        fn release(&mut self, index: usize) {
            self.released.push(index);
        }
    }

    /// Car `index` of model `model` driving route 101's lane 4 from point
    /// `point` at `speed`, its origin `lift` over `road`; its way.
    fn driving(
        traffic: &mut Traffic,
        network: &Network,
        index: usize,
        model: usize,
        point: usize,
        speed: f32,
        road: f32,
    ) -> [f32; 2] {
        let route = network.route_index(101).unwrap();
        let place = network.place_at(route, point, true, 4).unwrap();
        let (spot, travel) = network.locate(&place).unwrap();
        let heading = travel[1].atan2(travel[0]);
        traffic.cars[index] = Car {
            model,
            skin: 1,
            place,
            position: [spot[0], spot[1], road + traffic.models[model].lift],
            heading,
            speed,
            steer: 0.0,
            state: State::Driving,
            braking: false,
            axes: level(heading),
            on_road: true,
            flash: 0.0,
            flash_rest: 0.0,
            brake_stamp: 0,
            coord: 0.0,
        };
        traffic.brains[index] = crate::traffic_driver::Brain::new(index as u32 + 1);
        travel
    }

    /// The player standing `away` metres to the side of car `index`.
    fn beside(traffic: &Traffic, index: usize, away: f32) -> Player {
        let car = traffic.cars[index];
        Player {
            position: [
                car.position[0] - car.heading.sin() * away,
                car.position[1] + car.heading.cos() * away,
            ],
            height: car.position[2],
            velocity: [0.0, 0.0],
            heading: car.heading,
            half: [2.3, 0.95],
        }
    }

    /// A car struck by the cars' contact, pushed on at 8 m/s: it wakes onto
    /// the mellow mover moving away; on its own four wheels its origin
    /// stands where it stood driving, not a wheel's height lower (item 142).
    #[test]
    fn a_struck_car_wakes_onto_its_wheels() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let road = 10.0;
        let travel = driving(&mut traffic, &network, 0, 9, 5, 0.0, road);
        let model = traffic.cars[0].model;
        let mut state = car_state(
            &traffic.cars[0],
            traffic.models[model].mellow.as_ref().unwrap(),
        );
        state.velocity = [travel[0] * 8.0, travel[1] * 8.0, 0.0];
        assert!(traffic.struck_by_pair(0, &state));
        let State::Struck { velocity, .. } = traffic.cars[0].state else {
            panic!("not struck");
        };
        assert!(
            velocity[0] * travel[0] + velocity[1] * travel[1] > 5.0,
            "{velocity:?}"
        );
        let standing = traffic.cars[0].position[2];
        let player = beside(&traffic, 0, 30.0);
        let mut world = Plain::at(road);
        for _ in 0..240 {
            traffic.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, _| Some(road),
                &mut world,
            );
        }
        let car = traffic.cars[0];
        assert!(matches!(car.state, State::Struck { .. }) && car.drawn());
        let body = traffic.struck[0].as_ref().unwrap().body.as_ref().unwrap();
        assert_eq!(body.contacts, 4, "on its wheels");
        eprintln!(
            "struck origin {:.3} against its driving {standing:.3}",
            car.position[2]
        );
        assert!(
            (car.position[2] - standing).abs() < 0.1,
            "{} against {standing}",
            car.position[2]
        );
        assert!(car.axes[2][2] > 0.99, "{:?}", car.axes);
    }

    /// One hit followed to its end (N80's timeline, the TAXI): a hit past 30
    /// stops it where it stands, the target 0 and the full brake, its lamps
    /// lit, never parked or hidden; the recycler leaves it while the player
    /// is near and takes it once the player is 250 m off, placing it again
    /// on the traffic mover with its body gone.
    #[test]
    fn a_hard_hit_stops_the_car_until_it_is_recycled() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let road = 10.0;
        driving(&mut traffic, &network, 0, 0, 20, 15.0, road);
        assert_eq!(traffic.models[0].name, "TAXI");
        let mut player = beside(&traffic, 0, 30.0);
        traffic.think(&network, 0, &[]);
        assert!(traffic.brains[0].target > 1.0);
        let state = car_state(&traffic.cars[0], traffic.models[0].mellow.as_ref().unwrap());
        assert!(traffic.struck_by_pair(0, &state));
        // The packet's hit at a closing of 60: its record's 55.3.
        let mut world = Plain {
            severities: vec![55.302_654],
            frames: 18,
            ..Plain::at(road)
        };
        let dt = 1.0 / 60.0;
        traffic.update(&network, &player, dt, &mut |_, _| Some(road), &mut world);
        assert!(traffic.stopped(0));
        assert_eq!(traffic.tally.stopped, 1);
        assert_eq!(traffic.brains[0].target, 0.0);
        assert!(traffic.brains[0].ahead.is_some());
        let mut lit = 0;
        for _ in 0..(8 * 60) {
            traffic.update(&network, &player, dt, &mut |_, _| Some(road), &mut world);
            let car = traffic.cars[0];
            assert!(
                matches!(car.state, State::Struck { .. }),
                "taken while near"
            );
            lit += usize::from(car.braking);
        }
        let car = traffic.cars[0];
        assert!(car.speed < 0.2, "still {} m/s", car.speed);
        assert!(lit > 8 * 60 - 5, "its brake lamps lit {lit} frames");
        assert!(traffic.stopped(0) && car.drawn());
        assert!(world.released.is_empty());
        // The player 300 m on: the recycler takes it within its round.
        let away = network
            .point(network.route_index(101).unwrap(), 60)
            .unwrap()
            .position;
        player.position = [away[0], away[1]];
        let far = (car.position[0] - away[0]).hypot(car.position[1] - away[1]);
        assert!(far >= RECYCLE_DISTANCE, "only {far} m");
        for _ in 0..(20 * 60) {
            traffic.update(&network, &player, dt, &mut |_, h| Some(h), &mut world);
            if !matches!(traffic.cars[0].state, State::Struck { .. }) {
                break;
            }
        }
        assert!(!matches!(traffic.cars[0].state, State::Struck { .. }));
        assert!(traffic.struck[0].is_none() && !traffic.stopped(0));
        assert_eq!(world.released, [0]);
    }

    /// A touch under 30 at speed does not stop the car (N80): on the mellow
    /// mover its driver drives it on along its lane.
    #[test]
    fn a_touched_car_drives_on() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let road = 10.0;
        driving(&mut traffic, &network, 0, 0, 20, 12.0, road);
        let player = beside(&traffic, 0, 40.0);
        traffic.think(&network, 0, &[]);
        let state = car_state(&traffic.cars[0], traffic.models[0].mellow.as_ref().unwrap());
        traffic.struck_by_pair(0, &state);
        let start = traffic.cars[0].position;
        let mut world = Plain {
            severities: vec![9.217_109],
            frames: 18,
            ..Plain::at(road)
        };
        let mut worst = 0.0f32;
        for frame in 0..(10 * 60) {
            traffic.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, _| Some(road),
                &mut world,
            );
            let car = traffic.cars[0];
            if frame > 120 {
                let (on, _) = network.locate(&car.place).unwrap();
                worst = worst.max((car.position[0] - on[0]).hypot(car.position[1] - on[1]));
            }
        }
        let car = traffic.cars[0];
        assert!(matches!(car.state, State::Struck { .. }));
        assert!(!traffic.stopped(0));
        let run = (car.position[0] - start[0]).hypot(car.position[1] - start[1]);
        eprintln!(
            "a touched car: {run:.1} m in 10 s, {:.1} m/s, worst {worst:.2} m off its lane",
            car.speed
        );
        assert!(run > 60.0, "{run}");
        assert!(car.speed > 5.0, "{}", car.speed);
        // 2026-10-13: 3.48 m at worst; the driver's own on the traffic
        // mover strays 5.7 m at worst (`the_originals_driver_keeps_to_its_lane`).
        assert!(worst < 6.0, "{worst}");
    }

    /// A struck car pushed against a wall while it wants to drive (item 97,
    /// `0x408DE0`): the world's contact holds it out of the wall, and with
    /// its world record live and under 1 m/s it stops.
    #[test]
    fn a_struck_car_held_by_a_wall_stops() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let road = 10.0;
        let travel = driving(&mut traffic, &network, 0, 0, 20, 8.0, road);
        let player = beside(&traffic, 0, 40.0);
        traffic.think(&network, 0, &[]);
        let state = car_state(&traffic.cars[0], traffic.models[0].mellow.as_ref().unwrap());
        traffic.struck_by_pair(0, &state);
        let start = traffic.cars[0].position;
        let at = [
            start[0] + travel[0] * 25.0,
            start[1] + travel[1] * 25.0,
            road,
        ];
        let mut world = Plain {
            wall: Some((at, [-travel[0], -travel[1], 0.0], 2.3)),
            ..Plain::at(road)
        };
        for _ in 0..(12 * 60) {
            traffic.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, _| Some(road),
                &mut world,
            );
            if traffic.stopped(0) {
                break;
            }
        }
        let car = traffic.cars[0];
        assert!(traffic.stopped(0), "not stopped: {} m/s", car.speed);
        let ahead = (car.position[0] - at[0]) * travel[0] + (car.position[1] - at[1]) * travel[1];
        assert!(ahead < 0.0, "through the wall: {ahead}");
    }

    /// Traffic against traffic (N80: no exclusion in the broad phase,
    /// `0x5B24A4`): two TAXIs driving into each other meet as the cars'
    /// contact meets (N10 c, their own hull and record), the pair keeps a
    /// record, both wake onto the mellow mover and drive on their wheels.
    #[test]
    fn traffic_meets_traffic() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let (Ok(globalb), Ok(geometry)) = (
            std::fs::read(GLOBALB),
            std::fs::read("../nfsu2/CARS/TAXI/GEOMETRY.BIN"),
        ) else {
            return;
        };
        let rigid = crate::car_hull::RigidBody::read(&globalb, "TAXI").unwrap();
        let hulls = crate::car_hull::read_hulls(&geometry);
        let hull = crate::car_hull::select_hull(&hulls, "TAXI", None).unwrap();
        let shape = crate::car_hull::BodyShape::new(hull, rigid.cog);
        let road = 10.0;
        let travel = driving(&mut traffic, &network, 0, 0, 20, 10.0, road);
        // The other TAXI 4.4 m on, facing back at 10 m/s: nose to nose.
        let mut other = traffic.cars[0];
        other.position[0] += travel[0] * 4.4;
        other.position[1] += travel[1] * 4.4;
        other.heading += std::f32::consts::PI;
        other.axes = level(other.heading);
        traffic.cars[1] = other;
        let dt = 1.0 / 60.0;
        let car = |traffic: &Traffic, index: usize| {
            let (start, end, wheels, grounded) = traffic.pair_state(index, &rigid, dt);
            crate::car_contact::Car {
                shape: &shape,
                rigid: &rigid,
                start,
                end,
                grounded,
                wheels,
                allow_displacement: true,
                state38: 0,
                human: false,
            }
        };
        let (a, b) = (car(&traffic, 0), car(&traffic, 1));
        let reach = |car: &crate::car_contact::Car| {
            let (r, at) = (car.reach(), car.end.position);
            [at[0] - r, at[1] - r, at[0] + r, at[1] + r]
        };
        assert!(crate::traffic_struck::bounds_touch(&reach(&a), &reach(&b)));
        let mut pair = crate::car_contact::Pair::default();
        let mut seed = 50;
        let hit = crate::car_contact::step(&a, &b, &mut pair, dt, 100, &mut seed, [0.0; 3])
            .expect("they meet");
        assert!(hit.closing > 15.0, "{}", hit.closing);
        let record = pair.record.as_ref().expect("a record");
        assert!(record.severity > 0.0);
        assert!(traffic.struck_by_pair(0, &hit.a) && traffic.struck_by_pair(1, &hit.b));
        assert_eq!(traffic.tally.struck, 2);
        // The impulses part them: each now moves less toward the other.
        let along = |v: [f32; 3]| v[0] * travel[0] + v[1] * travel[1];
        assert!(along(hit.a.velocity) < 10.0 && along(hit.b.velocity) > -10.0);
        let player = beside(&traffic, 0, 40.0);
        let mut world = Plain {
            severities: vec![record.severity],
            frames: 36,
            ..Plain::at(road)
        };
        for _ in 0..120 {
            traffic.update(&network, &player, dt, &mut |_, _| Some(road), &mut world);
        }
        for index in 0..2 {
            assert!(matches!(traffic.cars[index].state, State::Struck { .. }));
            let body = traffic.struck[index]
                .as_ref()
                .unwrap()
                .body
                .as_ref()
                .unwrap();
            assert_eq!(body.contacts, 4, "car {index} on its wheels");
        }
    }

    /// A struck car standing still while its target wants more, in contact
    /// with a record under 30 (`0x408DE0`'s slow rule), stops at once.
    #[test]
    fn a_slow_push_stops_the_car_at_once() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let road = 10.0;
        driving(&mut traffic, &network, 0, 0, 20, 0.0, road);
        let player = beside(&traffic, 0, 40.0);
        traffic.think(&network, 0, &[]);
        assert!(traffic.brains[0].target > 1.0);
        let state = car_state(&traffic.cars[0], traffic.models[0].mellow.as_ref().unwrap());
        traffic.struck_by_pair(0, &state);
        let mut world = Plain {
            severities: vec![0.0],
            frames: 1,
            ..Plain::at(road)
        };
        traffic.update(
            &network,
            &player,
            1.0 / 60.0,
            &mut |_, _| Some(road),
            &mut world,
        );
        assert!(traffic.stopped(0));
        assert_eq!(traffic.brains[0].target, 0.0);
    }

    /// A car ahead in the lane holds the one behind to a crawl, then a stop.
    /// N59a on Bayview's roads: a car closing on the player standing in
    /// its lane on a road of two lanes or more its way moves over to a lane
    /// clear of the player and passes it, where it would stop behind another
    /// traffic car.
    #[test]
    fn a_car_moves_over_for_the_player_standing_in_its_lane() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        // A road carrying two lanes or more its way, long enough.
        let (route, forward, lane) = network
            .routes
            .iter()
            .enumerate()
            .filter(|(_, route)| route.has_traffic() && route.count > 30)
            .find_map(|(index, route)| {
                [true, false].into_iter().find_map(|forward| {
                    let lanes = route.lanes_toward(forward);
                    (lanes.len() >= 2).then(|| (index, forward, lanes[0]))
                })
            })
            .expect("a road of two lanes");
        let start = if forward {
            10
        } else {
            network.routes[route].count - 10
        };
        let behind = network.place_at(route, start, forward, lane).unwrap();
        let mut ahead = behind;
        assert!(network.advance(&mut ahead, 40.0, &mut || 1.0));
        let (spot, travel) = network.locate(&behind).unwrap();
        traffic.cars[1] = Car {
            model: 9,
            skin: 1,
            place: behind,
            position: spot,
            heading: travel[1].atan2(travel[0]),
            speed: 15.0,
            steer: 0.0,
            state: State::Driving,
            braking: false,
            axes: level(travel[1].atan2(travel[0])),
            on_road: true,
            flash: 0.0,
            flash_rest: 0.0,
            brake_stamp: 0,
            coord: 0.0,
        };
        let (player_at, player_way) = network.locate(&ahead).unwrap();
        let player = crate::traffic_avoid::Other {
            id: traffic.cars.len(),
            position: [player_at[0], player_at[1]],
            velocity: [0.0, 0.0],
            heading: player_way[1].atan2(player_way[0]),
            half: [2.3, 0.95],
            human: true,
        };
        let mut closest = f32::INFINITY;
        let mut slowest = f32::INFINITY;
        for _ in 0..600 {
            traffic.frame += 1;
            traffic.drive(&network, 1, &[player], 1.0 / 60.0, true, &mut |_, _| None);
            let car = &traffic.cars[1];
            closest = closest.min(
                (car.position[0] - player.position[0]).hypot(car.position[1] - player.position[1]),
            );
            slowest = slowest.min(car.speed);
        }
        let car = &traffic.cars[1];
        assert_ne!(car.place.lane, lane, "it kept lane {lane}");
        // Past the player, never through it, never stopped behind it.
        let d = [
            car.position[0] - player.position[0],
            car.position[1] - player.position[1],
        ];
        assert!(
            d[0] * player_way[0] + d[1] * player_way[1] > 0.0,
            "not past"
        );
        assert!(closest > 1.5, "closest {closest}");
        assert!(slowest > 1.0, "slowest {slowest}");
    }

    #[test]
    fn a_car_follows_the_one_ahead() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let behind = network.place_at(route, 20, true, 4).unwrap();
        let mut ahead = behind;
        assert!(network.advance(&mut ahead, 25.0, &mut || 1.0));
        for (index, place) in [(0usize, ahead), (1, behind)] {
            let (spot, travel) = network.locate(&place).unwrap();
            traffic.cars[index] = Car {
                model: 9,
                skin: 1,
                place,
                position: spot,
                heading: travel[1].atan2(travel[0]),
                speed: 15.0,
                steer: 0.0,
                state: State::Driving,
                braking: false,
                axes: level(travel[1].atan2(travel[0])),
                on_road: true,
                flash: 0.0,
                flash_rest: 0.0,
                brake_stamp: 0,
                coord: 0.0,
            };
        }
        traffic.cars[0].speed = 0.0;
        let obstacles = vec![crate::traffic_avoid::Other {
            id: 0,
            position: [traffic.cars[0].position[0], traffic.cars[0].position[1]],
            velocity: [0.0, 0.0],
            heading: traffic.cars[0].heading,
            half: [traffic.models[0].half[0], traffic.models[0].half[1]],
            human: false,
        }];
        for _ in 0..600 {
            // `update`'s count, the thinks' rotation.
            traffic.frame += 1;
            traffic.drive(&network, 1, &obstacles, 1.0 / 60.0, true, &mut |_, _| None);
        }
        let after = (traffic.cars[0].position[0] - traffic.cars[1].position[0])
            .hypot(traffic.cars[0].position[1] - traffic.cars[1].position[1]);
        assert!(
            traffic.cars[1].speed < 0.5,
            "still {}",
            traffic.cars[1].speed
        );
        assert!(after > 4.0, "ran into it: {after}");
    }

    /// The world's ground as `update` asks it: the highest of `surfaces` at
    /// or under the ceiling.
    fn layers(surfaces: &[f32]) -> impl FnMut([f32; 2], f32) -> Option<f32> + '_ {
        move |_, ceiling| {
            surfaces
                .iter()
                .copied()
                .filter(|&surface| surface <= ceiling)
                .max_by(f32::total_cmp)
        }
    }

    /// Run 0133's floating cars: where the route's line stands 1.5 to 2.5 m
    /// off the road (`trafficground`), the nearer road within 3 m; within
    /// 1.5 m the highest, as before; farther than 3 m, none.
    #[test]
    fn a_route_line_off_the_road_finds_the_road() {
        let at = [0.0, 0.0];
        // The hills in record 37: the line 1.9 m over the road.
        assert_eq!(road_under(&mut layers(&[178.1]), at, 180.0), Some(178.1));
        // Under record 56's bridge: the deck 2.4 m over the line, the ground
        // far below.
        assert_eq!(
            road_under(&mut layers(&[182.4, 150.0]), at, 180.0),
            Some(182.4)
        );
        // Within 1.5 m the highest is the road, whatever lies past it.
        assert_eq!(
            road_under(&mut layers(&[181.0, 178.0, 182.9]), at, 180.0),
            Some(181.0)
        );
        // Both past 1.5 m: the nearer.
        assert_eq!(
            road_under(&mut layers(&[178.2, 182.0]), at, 180.0),
            Some(178.2)
        );
        assert_eq!(
            road_under(&mut layers(&[177.4, 181.8]), at, 180.0),
            Some(181.8)
        );
        // Nothing within 3 m: its road is not loaded.
        assert_eq!(road_under(&mut layers(&[176.0, 190.0]), at, 180.0), None);
        assert_eq!(road_under(&mut layers(&[]), at, 180.0), None);
    }

    /// A car flashes at a player coming straight at it, not at one passing a
    /// lane over, behind it or crossing far ahead; its lamps go off first
    /// and are lit again when the flash is over.
    #[test]
    fn a_car_flashes_at_a_player_coming_straight_at_it() {
        let mut car = Car::idle();
        car.state = State::Driving;
        car.heading = 0.0;
        car.speed = 10.0;
        let at = |position: [f32; 2], velocity: [f32; 2]| Player {
            position,
            height: 0.0,
            velocity,
            heading: velocity[1].atan2(velocity[0]),
            half: [2.3, 0.95],
        };
        assert!(head_on(&car, &at([50.0, 0.5], [-20.0, 0.0])));
        assert!(!head_on(&car, &at([50.0, 6.0], [-20.0, 0.0])));
        assert!(!head_on(&car, &at([-30.0, 0.0], [30.0, 0.0])));
        assert!(!head_on(&car, &at([150.0, 0.0], [-20.0, 0.0])));
        assert!(car.headlamps_lit());
        car.flash = FLASH_SECONDS;
        assert!(!car.headlamps_lit());
        car.flash = FLASH_SECONDS - FLASH_PERIOD * 0.75;
        assert!(car.headlamps_lit());
        car.flash = 0.0;
        assert!(car.headlamps_lit());
    }

    /// A car on a road 1.9 m under its route's line stands on the road; with
    /// no road loaded under it, it drives on but is not drawn.
    #[test]
    fn a_car_off_its_line_stands_on_the_road_and_one_over_nothing_is_hidden() {
        let Some((mut traffic, network)) = traffic() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let place = network.place_at(route, 20, true, 4).unwrap();
        let (spot, travel) = network.locate(&place).unwrap();
        let heading = travel[1].atan2(travel[0]);
        traffic.cars[0] = Car {
            model: 9,
            skin: 1,
            place,
            position: spot,
            heading,
            speed: 10.0,
            steer: 0.0,
            state: State::Driving,
            braking: false,
            axes: level(heading),
            on_road: true,
            flash: 0.0,
            flash_rest: 0.0,
            brake_stamp: 0,
            coord: 0.0,
        };
        let road = spot[2] - 1.9;
        let lift = traffic.models[9].lift;
        for fitted in [true, false] {
            let mut ground = layers(std::slice::from_ref(&road));
            traffic.drive(&network, 0, &[], 1.0 / 60.0, fitted, &mut ground);
            let car = traffic.cars[0];
            assert!(car.drawn(), "fitted {fitted}");
            assert!(
                (car.position[2] - (road + lift)).abs() < 0.05,
                "fitted {fitted}: {} against the road's {}",
                car.position[2],
                road + lift
            );
        }
        traffic.drive(&network, 0, &[], 1.0 / 60.0, true, &mut |_, _| None);
        assert!(traffic.cars[0].shown() && !traffic.cars[0].drawn());
    }
}

#[cfg(test)]
mod report {
    use super::*;

    /// A player driving route 101's lane at 20 m/s for two minutes: how
    /// many cars stand near, and what the recycler did. `cargo test --bin
    /// pcdrive traffic_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn traffic_report() {
        let (Ok(globalb), Ok(routes), Ok(paths)) = (
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
            std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin"),
            std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin"),
        ) else {
            return;
        };
        let network = Network::parse(&routes).unwrap();
        let mut traffic = Traffic::new(
            models(&globalb),
            free_roam_count(&globalb).unwrap(),
            spacing(&globalb).unwrap(),
            crate::shops::parse_zones(&paths),
            7,
        );
        let route = network.route_index(101).unwrap();
        let mut me = network.place_at(route, 0, true, 4).unwrap();
        let mut chance = || 0.9;
        for second in 0..120 {
            for _ in 0..60 {
                let (position, travel) = network.locate(&me).unwrap();
                let player = Player {
                    position: [position[0], position[1]],
                    height: 0.0,
                    velocity: [travel[0] * 20.0, travel[1] * 20.0],
                    heading: travel[1].atan2(travel[0]),
                    half: [2.3, 0.95],
                };
                traffic.update(
                    &network,
                    &player,
                    1.0 / 60.0,
                    &mut |_, _| None,
                    &mut NoWorld,
                );
                if !network.advance(&mut me, 20.0 / 60.0, &mut chance) {
                    me = network.place_at(route, 0, true, 4).unwrap();
                }
            }
            if second % 10 == 9 {
                let (position, _) = network.locate(&me).unwrap();
                let near = traffic
                    .cars
                    .iter()
                    .filter(|car| car.shown())
                    .filter(|car| {
                        (car.position[0] - position[0]).hypot(car.position[1] - position[1]) < 250.0
                    })
                    .count();
                println!(
                    "{:>3} s on {:<16} shown {:>2} near {:>2} {:?}",
                    second + 1,
                    network.routes[me.route].name,
                    traffic.shown(),
                    near,
                    traffic.tally
                );
            }
        }
    }
}

/// The drag strips' traffic (the push's group 42).
#[cfg(test)]
mod drag_tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    const L4RB: &str = "../nfsu2/TRACKS/ROUTESL4RB";

    /// The drag's traffic on 4201 (the push's group 42): its file, its
    /// track's zones, `race_count` at level 1 and the oncoming share.
    fn drag_traffic(way: &str) -> Option<(Traffic, Network)> {
        let globalb = std::fs::read(GLOBALB).ok()?;
        let network =
            Network::parse(&std::fs::read(format!("{L4RB}/Routes4201{way}.bin")).ok()?).ok()?;
        let zones =
            crate::shops::parse_zones(&std::fs::read(format!("{L4RB}/Paths4201.bin")).ok()?);
        let count = race_count(&globalb, 4201, 1, way == "B")?;
        let file = RaceFile {
            drag: true,
            ..track_traffic(&globalb, 4201, 1, way == "B")?
        };
        let traffic = Traffic::new(
            models(&globalb),
            count,
            spacing(&globalb)?,
            zones,
            0x2468_1357,
        )
        .with_level(1)
        .with_race(file);
        Some((traffic, network))
    }

    #[test]
    fn the_drag_tracks_traffic_data() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let share = |track, level| track_traffic(&globalb, track, level, false).map(|f| f.oncoming);
        assert_eq!(share(4201, 1), Some(0.5));
        let s4401 = share(4401, 1).unwrap();
        assert!((s4401 - 0.6).abs() < 1e-6 && (1.0 - s4401 - 0.4).abs() < 1e-6);
        assert_eq!(share(4202, 1), None);
        assert_eq!(race_count(&globalb, 4201, 1, false), Some(10));
        assert_eq!(race_count(&globalb, 4211, 1, true), Some(12));
        let f4001 = track_traffic(&globalb, 4001, 1, false).unwrap();
        assert_eq!(
            (f4001.oncoming, f4001.pre_go, f4001.go_reach, f4001.scatter),
            (0.5, true, 500.0, 31.0)
        );
        assert!(!track_traffic(&globalb, 4174, 2, false).unwrap().pre_go);
        assert!(track_traffic(&globalb, 4174, 2, true).unwrap().pre_go);
        let f4201 = track_traffic(&globalb, 4201, 1, false).unwrap();
        assert_eq!((f4201.go_reach, f4201.scatter), (100.0, 31.0));
        assert_eq!(race_count(&globalb, 4174, 2, false), Some(12));
        assert_eq!(race_count(&globalb, 4005, 0, false), Some(0));
    }

    /// Level 1 reads the zone's `+0x30`: index 2 on 4201's, 80 to 95 m.
    #[test]
    fn the_spacing_at_the_races_level() {
        let Some((traffic, network)) = drag_traffic("F") else {
            return;
        };
        let one = network.route_index(1).unwrap();
        let p = network.point(one, 5).unwrap().position;
        assert_eq!(traffic.zone_index([p[0], p[1]]), Some((1, 2)));
        assert_eq!(
            traffic.region([p[0], p[1]]).map(|(_, pair)| pair),
            Some([80.0, 95.0])
        );
    }

    /// The drag's `RaceRoute` projects routes 1 to 4 onto the file's `+0x08`
    /// (`0x5DD7E0` writes it at load; the file carries it cooked).
    #[test]
    fn the_drag_routes_coordinate_frame() {
        let Ok(paths) = std::fs::read(format!("{L4RB}/Paths4201.bin")) else {
            return;
        };
        for (way, backward) in [("F", false), ("B", true)] {
            let network =
                Network::parse(&std::fs::read(format!("{L4RB}/Routes4201{way}.bin")).unwrap())
                    .unwrap();
            let active =
                ["BARRIERS_4201", "PLAYER_BARRIERS_4201"].map(crate::car_materials::bstring_hash);
            let route = crate::race_route::RaceRoute::build_way(
                crate::race_route::Paths::parse(&paths).unwrap(),
                4201,
                &active,
                backward,
            )
            .expect("the drag's route");
            for id in 1..=4 {
                let index = network.route_index(id).unwrap();
                let mut place = crate::race_route::Place::default();
                let mut worst = (0.0f32, 0usize);
                for point in 0..network.routes[index].count {
                    let p = network.point(index, point).unwrap();
                    route.project(&mut place, [p.position[0], p.position[1]]);
                    let gap = (place.coordinate - p.coord).abs();
                    if gap > worst.0 {
                        worst = (gap, point);
                    }
                }
                assert!(
                    worst.0 < 2.0,
                    "{way} route {id}: {} m at point {}",
                    worst.0,
                    worst.1
                );
            }
        }
    }

    /// A polyline the player drives: each point's position and coord.
    fn strip(network: &Network, legs: &[(u16, bool)]) -> Vec<([f32; 2], f32)> {
        let mut out: Vec<([f32; 2], f32)> = Vec::new();
        for &(id, reversed) in legs {
            let index = network.route_index(id).unwrap();
            let mut points: Vec<usize> = (0..network.routes[index].count).collect();
            if reversed {
                points.reverse();
            }
            for point in points {
                let p = network.point(index, point).unwrap();
                let here = [p.position[0], p.position[1]];
                if out
                    .last()
                    .is_some_and(|&(last, _)| (last[0] - here[0]).hypot(last[1] - here[1]) < 0.5)
                {
                    continue;
                }
                out.push((here, p.coord));
            }
        }
        out
    }

    /// Where `distance` along the polyline is: the position, the way and
    /// the coord.
    fn along(line: &[([f32; 2], f32)], distance: f32) -> ([f32; 2], [f32; 2], f32) {
        let mut left = distance;
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let d = [b.0[0] - a.0[0], b.0[1] - a.0[1]];
            let length = d[0].hypot(d[1]).max(1e-3);
            let way = [d[0] / length, d[1] / length];
            if left <= length {
                let t = left / length;
                return (
                    [a.0[0] + d[0] * t, a.0[1] + d[1] * t],
                    way,
                    a.1 + (b.1 - a.1) * t,
                );
            }
            left -= length;
        }
        let (a, b) = (line[line.len() - 2], line[line.len() - 1]);
        let d = [b.0[0] - a.0[0], b.0[1] - a.0[1]];
        let length = d[0].hypot(d[1]).max(1e-3);
        (b.0, [d[0] / length, d[1] / length], b.1)
    }

    /// A 42 s drag on 4201, the player on `legs`: a second before the go,
    /// a second standing after it, 0 to 60 m/s over 4 s, then held. Checks
    /// group 42's placement rules and returns how many were placed.
    fn drag_run(way: &str, legs: &[(u16, bool)], rising: bool) -> Option<usize> {
        let (mut traffic, network) = drag_traffic(way)?;
        let line = strip(&network, legs);
        let dt = 1.0 / 60.0;
        let mut distance = 0.0f32;
        let mut placements = 0usize;
        let mut last_tick: Option<f32> = None;
        for frame in 0..(42.0 / dt) as usize {
            let time = frame as f32 * dt;
            let racing = time >= 1.0;
            let speed = if time < 2.0 {
                0.0
            } else {
                (60.0 * (time - 2.0) / 4.0).min(60.0)
            };
            distance += speed * dt;
            let (position, way_vec, coord) = along(&line, distance);
            let player = Player {
                position,
                height: 0.0,
                velocity: [way_vec[0] * speed, way_vec[1] * speed],
                heading: way_vec[1].atan2(way_vec[0]),
                half: [2.3, 0.95],
            };
            traffic.race = Race {
                coord,
                lane: Some(3),
                racing,
                speed,
                racers: Vec::new(),
                on_route: true,
                ..Race::default()
            };
            let before = traffic.cars.clone();
            traffic.update(
                &network,
                &player,
                dt,
                &mut |_, height| Some(height),
                &mut NoWorld,
            );
            let placed = traffic.placed_now.clone();
            // The world's start: the row, on the first frame alone.
            if frame == 0 {
                assert_eq!(placed.len(), traffic.tally.scattered as usize);
                continue;
            }
            if !placed.is_empty() {
                assert!(racing && speed >= 1.0, "placed at {time} s, speed {speed}");
                if let Some(last) = last_tick {
                    assert!(time - last >= 0.29, "ticks {last} and {time}");
                }
                last_tick = Some(time);
            }
            for (order, &k) in placed.iter().enumerate() {
                placements += 1;
                let car = traffic.cars[k];
                let id = network.routes[car.place.route].id;
                assert!((1..=4).contains(&id), "route {id}");
                assert!(
                    car.place.forward && (2..=5).contains(&car.place.lane),
                    "{car:?}"
                );
                let delta = car.coord - coord;
                assert!(
                    (250.0..=400.0).contains(&delta),
                    "delta {delta} at {time} s"
                );
                // The point it was put on, before its first frame's drive.
                let point = if car.place.along <= 1.0 {
                    car.place.segment
                } else {
                    car.place.segment + 1
                };
                let p = network.point(car.place.route, point).unwrap();
                let race_branch = crate::traffic_drag::race_branch(&network, car.place.route, p);
                assert!(!race_branch, "4201's routes 1 to 4 are straight");
                let at = p.position;
                for other in 0..before.len() {
                    if other == k {
                        continue;
                    }
                    // A car placed earlier in the tick where it stands now; one
                    // placed later saw this one; one parked this tick (a failed
                    // hop) may have gone before this placement.
                    let o = match placed.iter().position(|&p| p == other) {
                        Some(at) if at < order => traffic.cars[other],
                        Some(_) => continue,
                        None if !traffic.cars[other].shown() => continue,
                        None => before[other],
                    };
                    if !o.shown() {
                        continue;
                    }
                    let gap = if race_branch {
                        (o.coord - car.coord).abs()
                    } else {
                        (o.position[0] - at[0]).hypot(o.position[1] - at[1])
                    };
                    assert!(
                        gap >= 80.0 - 0.01,
                        "car {k} {gap} m from {other} at {time} s"
                    );
                }
            }
            assert!(traffic.shown() <= 10);
            for k in 0..before.len() {
                // Across a join the two routes' points differ in coord (the
                // port interpolates each route's own; ours, `Car::coord`).
                if placed.contains(&k)
                    || !before[k].shown()
                    || !traffic.cars[k].shown()
                    || before[k].place.route != traffic.cars[k].place.route
                {
                    continue;
                }
                let moved = traffic.cars[k].coord - before[k].coord;
                if rising {
                    assert!(moved >= -0.01, "car {k} fell {moved}");
                } else {
                    assert!(moved <= 0.01, "car {k} rose {moved}");
                }
            }
        }
        Some(placements)
    }

    #[test]
    fn a_drag_on_4201_forward_places_traffic_ahead() {
        let Some(placed) = drag_run("F", &[(1, false), (2, false)], true) else {
            return;
        };
        assert!(placed > 0, "nothing placed");
    }

    #[test]
    fn a_drag_on_4201_backward_places_oncoming_traffic() {
        let Some(placed) = drag_run("B", &[(1, true)], false) else {
            return;
        };
        assert!(placed > 0, "nothing placed");
    }

    #[test]
    fn a_restart_clears_the_drags_traffic() {
        let Some((mut traffic, _)) = drag_traffic("F") else {
            return;
        };
        traffic.cars[0].state = State::Driving;
        traffic.made[0] = true;
        traffic.scatter_pending = false;
        traffic.branch_cursor = 2;
        traffic.restart();
        assert_eq!(traffic.shown(), 0);
        assert_eq!(traffic.recycle_timer, crate::traffic_drag::PERIOD);
        assert_eq!(traffic.cursor, 0);
        assert_eq!(traffic.branch_cursor, 0);
        assert!(traffic.scatter_pending && traffic.made.iter().all(|&made| !made));
    }

    /// A drag's start row on 4201F (`0x42E4A0`), `same` held true and the
    /// start at 18.7: route 1's points 3, 4, 6 and 7 to 13.
    #[test]
    fn a_drags_start_row_on_4201() {
        let Some((traffic, network)) = drag_traffic("F") else {
            return;
        };
        let file = RaceFile {
            oncoming: 0.0,
            ..traffic.race_file().unwrap()
        };
        let mut traffic = traffic.with_race(file);
        let one = network.route_index(1).unwrap();
        let p = network.point(one, 0).unwrap();
        traffic.race = Race {
            coord: p.coord,
            start: p.coord,
            on_route: true,
            ..Race::default()
        };
        let player = Player {
            position: [p.position[0], p.position[1]],
            height: 0.0,
            velocity: [0.0; 2],
            heading: 0.0,
            half: [2.3, 0.95],
        };
        traffic.update(
            &network,
            &player,
            1.0 / 60.0,
            &mut |_, h| Some(h),
            &mut NoWorld,
        );
        let row: Vec<(u16, usize)> = traffic
            .placed_now
            .iter()
            .map(|&k| {
                let place = traffic.cars[k].place;
                let point = if place.along <= 1.0 {
                    place.segment
                } else {
                    place.segment + 1
                };
                (network.routes[place.route].id, point)
            })
            .collect();
        let expected: Vec<(u16, usize)> =
            [3, 4, 6, 7, 8, 9, 10, 11, 12, 13].map(|k| (1, k)).to_vec();
        assert_eq!(row, expected);
    }
}

/// Traffic in Bayview's races (the push's group 45).
#[cfg(test)]
mod race_tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    const TRACKS: &str = "../nfsu2/TRACKS";
    const L4RA: &str = "../nfsu2/TRACKS/ROUTESL4RA";

    /// Every race file carries the race pass's output (canon 2).
    #[test]
    fn the_race_files_carry_the_race_pass() {
        let (Ok(globalb), Ok(regions)) = (std::fs::read(GLOBALB), std::fs::read_dir(TRACKS)) else {
            return;
        };
        let (mut files, mut routes, mut bit7) = (0, 0, 0);
        for region in regions.flatten() {
            if !region
                .file_name()
                .to_string_lossy()
                .starts_with("ROUTESL4R")
            {
                continue;
            }
            for entry in std::fs::read_dir(region.path()).unwrap().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Some(rest) = name.strip_prefix("Routes4") else {
                    continue;
                };
                let track: i16 = format!("4{}", &rest[..3]).parse().unwrap();
                let net = Network::parse(&std::fs::read(entry.path()).unwrap()).unwrap();
                let sprint =
                    crate::career_race::track_info(&globalb, track).is_some_and(|t| t.sprint);
                let lap =
                    (!sprint).then(|| net.points.iter().map(|p| p.coord).fold(0.0f32, f32::max));
                files += 1;
                let mut last_id = None;
                for (index, route) in net.routes.iter().enumerate() {
                    routes += 1;
                    let bits = route.header70;
                    assert_eq!(route.kind, 0, "{name} {}", route.id);
                    assert!(
                        bits >> 6 & 1 == 1 && bits >> 10 & 1 == 0,
                        "{name} {}",
                        route.id
                    );
                    assert!(!(route.straight() && bits >> 6 & 1 == 0));
                    if bits >> 7 & 1 == 1 {
                        bit7 += 1;
                        assert!(sprint, "{name} {} has bit 7", route.id);
                    }
                    assert!(last_id.is_none_or(|last| last < route.id), "{name} order");
                    last_id = Some(route.id);
                    let (mut falls, mut rises) = (0u32, 0u32);
                    for k in 1..route.count {
                        let (a, b) = (
                            net.point(index, k - 1).unwrap(),
                            net.point(index, k).unwrap(),
                        );
                        if !b.on_race() {
                            continue;
                        }
                        let d = crate::traffic_lanes::race_delta(b.coord, a.coord, lap);
                        // A point level with the one before counts as rising
                        // (route 703 of 4001B: seven each way, bit 1 clear).
                        if d < 0.0 {
                            falls += 1;
                        } else {
                            rises += 1;
                        }
                    }
                    assert_eq!(route.reversed(), rises < falls, "{name} {} bit 1", route.id);
                    let both = 2 * falls.max(rises) <= falls * rises;
                    assert_eq!(bits >> 11 & 1 == 1, both, "{name} {} bit 11", route.id);
                }
            }
        }
        assert_eq!((files, routes, bit7), (210, 14_802, 386));
        let free =
            Network::parse(&std::fs::read(format!("{L4RA}/RoutesFreeRoam.bin")).unwrap()).unwrap();
        assert!(free.routes.iter().all(|route| !route.reversed()));
        assert!(free.points.iter().all(|point| point.coord == 0.0));
    }

    fn active(track: i16) -> [u32; 2] {
        [
            format!("BARRIERS_{track}"),
            format!("PLAYER_BARRIERS_{track}"),
        ]
        .map(|name| crate::car_materials::bstring_hash(&name))
    }

    fn race_route(track: i16, backward: bool) -> Option<crate::race_route::RaceRoute> {
        let paths = std::fs::read(format!("{L4RA}/Paths{track}.bin")).ok()?;
        crate::race_route::RaceRoute::build_way(
            crate::race_route::Paths::parse(&paths)?,
            track as u16,
            &active(track),
            backward,
        )
    }

    /// The race route against the cook: how many bit-29 points of a
    /// Bayview race file project more than 2 m from their `+0x08`
    /// (`coordinate_delta`). The runtime reads the filed value (the
    /// original's projection runs only in the tool build). With 4001's
    /// branch groups laid (`0x5E5BB0` past the first group when the
    /// layout's `+4` is set; 467 of 4001F's 1,230 and 472 of 4001B's before
    /// them, up to 134 m on route 413, `StadiumL02`) two are left each way,
    /// route 419's points 1 and 2 beside Q15, 3 to 6 m; 4102's and 4174's
    /// five are the cook's seed dropped after an off-race point, which this
    /// loop does not do (`coordgap`). Pinned so a change to `race_route`
    /// that moves them shows.
    #[test]
    fn the_races_coordinate_frame() {
        for (track, way, most) in [
            (4001, "F", 2),
            (4001, "B", 2),
            (4102, "F", 5),
            (4102, "B", 5),
            (4174, "F", 5),
        ] {
            let Ok(bytes) = std::fs::read(format!("{L4RA}/Routes{track}{way}.bin")) else {
                return;
            };
            let net = Network::parse(&bytes).unwrap();
            let route = race_route(track, way == "B").expect("the race's route");
            let mut over = 0;
            for (index, r) in net.routes.iter().enumerate() {
                let mut place = crate::race_route::Place::default();
                for k in 0..r.count {
                    let p = net.point(index, k).unwrap();
                    route.project(&mut place, [p.position[0], p.position[1]]);
                    if p.on_race() && route.coordinate_delta(place.coordinate, p.coord).abs() > 2.0
                    {
                        over += 1;
                    }
                }
            }
            assert!(over <= most, "{track}{way}: {over} points over 2 m");
        }
    }

    /// A Bayview race's traffic: the track's file and zones, its count at
    /// `level` and its race file.
    fn race_traffic(
        track: i16,
        way: &str,
        level: usize,
    ) -> Option<(Traffic, Network, crate::race_route::RaceRoute)> {
        let globalb = std::fs::read(GLOBALB).ok()?;
        let network =
            Network::parse(&std::fs::read(format!("{L4RA}/Routes{track}{way}.bin")).ok()?).ok()?;
        let zones =
            crate::shops::parse_zones(&std::fs::read(format!("{L4RA}/Paths{track}.bin")).ok()?);
        let backward = way == "B";
        let count = race_count(&globalb, track, level as u8, backward)?;
        let file = track_traffic(&globalb, track, level, backward)?;
        let traffic = Traffic::new(
            models(&globalb),
            count,
            spacing(&globalb)?,
            zones,
            0x1357_2468,
        )
        .with_level(level)
        .with_race(file);
        Some((traffic, network, race_route(track, backward)?))
    }

    fn start_of(route: &crate::race_route::RaceRoute) -> (f32, Option<f32>) {
        let checkpoints = crate::race_route::Checkpoints::of(route, None, None);
        (
            checkpoints.start * 0.01 * route.total,
            route.looped.then_some(route.total),
        )
    }

    /// The point a placed car stands on.
    fn stand(car: &Car) -> (usize, usize) {
        let point = if car.place.along <= 1.0 {
            car.place.segment
        } else {
            car.place.segment + 1
        };
        (car.place.route, point)
    }

    fn player_at(position: [f32; 2], velocity: [f32; 2]) -> Player {
        Player {
            position,
            height: 0.0,
            velocity,
            heading: velocity[1].atan2(velocity[0]),
            half: [2.3, 0.95],
        }
    }

    /// The scatter alone, the player on the race's point nearest the start:
    /// the cars made and their points.
    fn scatter_only(
        track: i16,
        way: &str,
        level: usize,
    ) -> Option<(Traffic, Network, f32, Option<f32>, [f32; 2], f32)> {
        let (mut traffic, network, route) = race_traffic(track, way, level)?;
        let (start, lap) = start_of(&route);
        let (pr, pk) = (0..network.routes.len())
            .flat_map(|r| (0..network.routes[r].count).map(move |k| (r, k)))
            .filter(|&(r, k)| network.point(r, k).unwrap().on_race())
            .min_by(|&a, &b| {
                let d = |(r, k): (usize, usize)| {
                    crate::traffic_lanes::race_delta(network.point(r, k).unwrap().coord, start, lap)
                        .abs()
                };
                d(a).total_cmp(&d(b))
            })?;
        let p = *network.point(pr, pk).unwrap();
        let position = [p.position[0], p.position[1]];
        traffic.race = Race {
            coord: p.coord,
            start,
            lap,
            on_route: true,
            ..Race::default()
        };
        traffic.update(
            &network,
            &player_at(position, [0.0; 2]),
            1.0 / 60.0,
            &mut |_, h| Some(h),
            &mut NoWorld,
        );
        Some((traffic, network, start, lap, position, p.coord))
    }

    #[test]
    fn a_sprint_scatters_nothing_behind_the_start() {
        let Some((traffic, network, start, lap, _, _)) = scatter_only(4102, "F", 1) else {
            return;
        };
        assert!(lap.is_none());
        assert!(traffic.tally.scattered > 0, "{:?}", traffic.tally);
        for &k in &traffic.placed_now {
            let (route, point) = stand(&traffic.cars[k]);
            let coord = network.point(route, point).unwrap().coord;
            assert!(coord - start >= 500.0, "car {k} at {coord}, start {start}");
        }
    }

    #[test]
    fn a_drift_has_no_pre_go_rule() {
        let Some((traffic, network, _, lap, position, coord)) = scatter_only(4174, "F", 2) else {
            return;
        };
        assert!(!traffic.race_file().unwrap().pre_go);
        assert!(traffic.tally.scattered > 0, "{:?}", traffic.tally);
        for &k in &traffic.placed_now {
            let (route, point) = stand(&traffic.cars[k]);
            let p = network.point(route, point).unwrap();
            if crate::traffic_drag::race_branch(&network, route, p) {
                let delta = crate::traffic_lanes::race_delta(p.coord, coord, lap);
                assert!(!(0.0 < delta && delta < 31.0), "car {k} {delta} m ahead");
            } else {
                let d = (p.position[0] - position[0]).hypot(p.position[1] - position[1]);
                assert!(d >= 31.0, "car {k} {d} m off");
            }
        }
    }

    /// STAGE_0_CIRCUIT_1: the scatter, then the player down route 400 from
    /// point 21 to 0 at 30 m/s, the go at 4 s.
    #[test]
    fn a_circuits_start_and_first_seconds_on_4001() {
        let Some((mut traffic, network, route)) = race_traffic(4001, "F", 1) else {
            return;
        };
        let (start, lap) = start_of(&route);
        let r400 = network.route_index(400).unwrap();
        let line: Vec<([f32; 2], f32)> = (0..=21)
            .rev()
            .map(|k| {
                let p = network.point(r400, k).unwrap();
                ([p.position[0], p.position[1]], p.coord)
            })
            .collect();
        let dt = 1.0 / 60.0;
        let mut distance = 0.0f32;
        let mut ticks: Vec<f32> = Vec::new();
        for frame in 0..(24.0 / dt) as usize {
            let time = frame as f32 * dt;
            let racing = time >= 4.0;
            distance += 30.0 * dt;
            // Along the line, the coord by the points' own, wrapped.
            let (mut left, mut position, mut coord, mut way) = (
                distance,
                line[line.len() - 1].0,
                line[line.len() - 1].1,
                [1.0, 0.0],
            );
            for pair in line.windows(2) {
                let d = [pair[1].0[0] - pair[0].0[0], pair[1].0[1] - pair[0].0[1]];
                let length = d[0].hypot(d[1]).max(1e-3);
                if left <= length {
                    let t = left / length;
                    position = [pair[0].0[0] + d[0] * t, pair[0].0[1] + d[1] * t];
                    coord = (pair[0].1
                        + crate::traffic_lanes::race_delta(pair[1].1, pair[0].1, lap) * t)
                        .rem_euclid(lap.unwrap());
                    way = [d[0] / length, d[1] / length];
                    break;
                }
                left -= length;
            }
            traffic.race = Race {
                coord,
                racing,
                speed: 30.0,
                start,
                lap,
                on_route: true,
                ..Race::default()
            };
            let before = traffic.cars.clone();
            traffic.update(
                &network,
                &player_at(position, [way[0] * 30.0, way[1] * 30.0]),
                dt,
                &mut |_, h| Some(h),
                &mut NoWorld,
            );
            let placed = traffic.placed_now.clone();
            if frame == 0 {
                assert_eq!(traffic.tally.scattered, 12, "{:?}", traffic.tally);
                for (order, &k) in placed.iter().enumerate() {
                    let (r, p) = stand(&traffic.cars[k]);
                    let point = network.point(r, p).unwrap();
                    let ahead = crate::traffic_lanes::race_delta(point.coord, start, lap);
                    assert!(ahead >= 500.0, "car {k} {ahead} m past the start");
                    let on_race = crate::traffic_drag::race_branch(&network, r, point);
                    for &j in &placed[..order] {
                        let o = traffic.cars[j];
                        let ok = if on_race {
                            crate::traffic_lanes::race_delta(point.coord, o.coord, lap).abs()
                                >= 31.0 - 1.0
                        } else {
                            (o.position[0] - point.position[0])
                                .hypot(o.position[1] - point.position[1])
                                >= 31.0 - 1.0
                        };
                        assert!(ok, "car {k} within 31 m of {j}");
                    }
                }
                continue;
            }
            if !placed.is_empty() {
                assert!(racing, "placed at {time} s before the go");
                assert_eq!(placed.len(), 1);
                assert!(time >= 4.0 + 1.0 - dt, "the first at {time} s");
                if let Some(&last) = ticks.last() {
                    assert!(time - last >= 1.0 - dt, "ticks {last} and {time}");
                }
                ticks.push(time);
                let car = traffic.cars[placed[0]];
                let (r, p) = stand(&car);
                let point = network.point(r, p).unwrap();
                let d = if crate::traffic_drag::race_branch(&network, r, point) {
                    crate::traffic_lanes::race_delta(point.coord, coord, lap).abs()
                } else {
                    (point.position[0] - position[0]).hypot(point.position[1] - position[1])
                };
                assert!(
                    (250.0 - 1.0..=500.0 + 1.0).contains(&d),
                    "placed {d} m off at {time} s"
                );
            }
            for (k, car) in traffic.cars.iter().enumerate() {
                if car.shown() {
                    assert!(
                        (0.0..lap.unwrap()).contains(&car.coord),
                        "car {k} at {}",
                        car.coord
                    );
                }
            }
            let _ = before;
        }
        assert!(
            !ticks.is_empty(),
            "nothing placed after the go: {:?}",
            traffic.tally
        );
    }

    /// A race network whose only placement points lie under 500 m past the
    /// start: no car made, none placed after the go, the scatter tried
    /// again at a restart.
    #[test]
    fn a_car_the_start_cannot_place_is_never_made() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut net = Network::default();
        net.points = (0..10)
            .map(|i| crate::traffic_lanes::Point {
                position: [10.0 * i as f32, 0.0, 0.0],
                flags: 1 << 25 | 1 << 26 | 1 << 29 | 1 << 11,
                half_width: 6.0,
                widths: [6.0; 2],
                length: 10.0,
                direction: [32_767, 0],
                tangent: [1.0, 0.0],
                connections: [u16::MAX; 2],
                lane_offset: [0; crate::traffic_lanes::LANES],
                lane_speed: [17; crate::traffic_lanes::LANES],
                fractions: [0; 2],
                coord: 10.0 * i as f32,
            })
            .collect();
        let mut lanes = [false; crate::traffic_lanes::LANES];
        lanes[2] = true;
        net.routes = vec![crate::traffic_lanes::Route {
            id: 1,
            name: String::new(),
            first: 0,
            count: 10,
            lanes,
            enabled: true,
            kind: 0,
            bounds: [0.0, 0.0, 90.0, 0.0],
            header70: 0x40,
            sides: [0; 16],
        }];
        net.index_routes();
        let file = RaceFile {
            oncoming: 0.0,
            drag: false,
            pre_go: true,
            go_reach: 500.0,
            scatter: 31.0,
        };
        let mut traffic = Traffic::new(
            models(&globalb),
            4,
            spacing(&globalb).unwrap(),
            Vec::new(),
            7,
        )
        .with_level(1)
        .with_race(file);
        let player = player_at([0.0, 0.0], [0.0; 2]);
        for frame in 0..240 {
            traffic.race = Race {
                coord: 0.0,
                racing: frame >= 60,
                speed: 30.0,
                on_route: true,
                ..Race::default()
            };
            traffic.update(&net, &player, 1.0 / 60.0, &mut |_, h| Some(h), &mut NoWorld);
        }
        assert_eq!(traffic.tally.scattered, 0);
        assert_eq!(traffic.tally.not_made, 4);
        assert_eq!((traffic.tally.placed, traffic.tally.failed), (0, 0));
        traffic.restart();
        assert!(traffic.scatter_pending);
    }
}
