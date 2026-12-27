//! The traffic's sweep (items 84, 97, 142, 168): free roam's traffic driven
//! on the host on the original's ground and walls out of the shipped cook,
//! the player parked at or driven from each Teleport target for a fixed
//! span, and each traffic car flagged for what the Author's runs have shown
//! of it: stuck away from a yield, sinking or floating off its ground,
//! through a wall, turned round mid-road (item 168), off its road or every
//! drivable section, held at a yield, a lane change, a hit with other
//! traffic or the player, and a struck car (items 97, 142) that never
//! settles, rests low or falls out of the world.
//!
//! What the harness gives the traffic, as `main.rs` gives it in free roam:
//! - free roam's network (`RoutesFreeRoam.bin`), its zones
//!   (`PathsFreeRoam.bin`), the 16 cars of track 4000 at level 3 and the
//!   models' boxes from their meshes (`load_traffic`);
//! - a driving car's ground: the drive grid's highest original ground under
//!   a ceiling (`main.rs`'s `top_at` closure, the grid on the original's
//!   ground as the runtime builds it);
//! - a struck car's world (`TrafficStruckWorld`): its wheels' ground through
//!   `world_ground::under` with its own context, its pairs' records, its
//!   hull's contact with the world after every mover
//!   (`chassis_contact::step_together`); no props;
//! - the player against traffic before the traffic's frame and traffic
//!   against traffic after the world's contact (`car_contact::step`, N10 c,
//!   N80), a touch waking a car onto the mellow mover.
//!
//! What it does not (the report weighs a finding against these):
//! - the player is kinematic (ours, a harness's): parked at the target, or
//!   driven along free roam's lanes from the nearest point at
//!   [`PLAYER_SPEED`], never braking, its body never moved by a hit (the
//!   350Z's hull and rigid body as its shape). A driven player rams the
//!   traffic it catches, which is how the sweep makes struck cars;
//! - every record of the region resident at once, the props absent.
//!
//! The checks, each against the original's own query: a car's height is
//! measured against `0x5F49F0`'s fit on `0x5E72E0` (`world_ground::under`
//! in the car's own context, each wheel's point at its own height, the
//! ceiling 1 m over it); "sinking" is the origin under that fit by more than
//! the record's upper travel clamp, "floating" over it by more than the
//! lower's (`car_suspension`, `+0x14`, `+0x18`), for a car within
//! `traffic::FIT_REACH` of the player (one farther stands level, ours);
//! "off road" is the origin
//! past the place's route point's half width (`+0x14`, `+0x16`) and, a car
//! on its collection, past its element's road edge on its side too (the
//! raw bounds, `0x40ADA0`): on a join's chord the car is on the road it
//! enters, which the place does not reach until the node.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive traffic_sweep -- --ignored --nocapture`
//! (`TSWEEP_SECONDS=n`, 120 by default, each spot's span; `TSWEEP_SPOTS=0,3`
//! some Teleport targets by index; `TSWEEP_MODE=parked` or `driven`, both by
//! default; `SWEEP_THREADS=n`, 4 by default; `TSWEEP_TRACE=car,from,to`
//! prints those cars' states (`4+5`) each frame between those seconds;
//! `TSWEEP_NO_COLLECTION` drives the lane walk's points, not the cars'
//! collections, for a before; `TSWEEP_PLACE_MEASURE` measures "off road"
//! on the place's road alone, the measure before 2026-12-10;
//! `TSWEEP_PLANNER` plans the cars' paths, `Traffic::planner` On;
//! `TSWEEP_LANE` prints a traced car's collection lane points and planned
//! offsets; `TSWEEP_DRAWN_WALLS` gives struck traffic the port's drawn
//! walls too, the runtime's Drawn walls Everyone, its contact the original's
//! polygons alone without it, the default Racers only). The cook is
//! the build's or, with `SWEEP_COOK=memory`, this tree's own
//! (`racer_sweep::cooked_files`), and the game `../nfsu2/`, beside the
//! checkout.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::car_contact::{self, TRAFFIC_PAIR_KEY};
use crate::car_hull::{BodyShape, RigidBody};
use crate::chassis_contact::{self, CarState, ContactWorld, PortBody};
use crate::original_ground::Recent;
use crate::racer_sweep::{game_file, load_region, RaceWorld, RegionData, DT};
use crate::traffic::{self, Car, Model, Player, State, StruckHit, StruckTurn, Traffic};
use crate::traffic_lanes::{Network, Place};

/// The driven player's speed, m/s (ours, the harness's).
const PLAYER_SPEED: f32 = 20.0;
/// The harness's thresholds (ours). Stuck: a driving car under this speed,
/// m/s, this long, s, holding no place at an intersection.
const STUCK_SPEED: f32 = 0.5;
const STUCK_SECONDS: f32 = 10.0;
/// Held at a yield this long, s (N59b's test: none for 30 s).
const HELD_SECONDS: f32 = 30.0;
/// Turned round: its heading against its lane's way this long, s.
const TURNED_SECONDS: f32 = 0.5;
/// A struck car at rest: under these, m/s and rad/s, this long, s.
const REST_SPEED: f32 = 0.3;
const REST_SPIN: f32 = 0.2;
const REST_SECONDS: f32 = 2.0;
/// A struck car stopped this long, s, still moving past these is unsettled.
const SETTLE_SECONDS: f32 = 3.0;
const UNSETTLED_SPEED: f32 = 0.5;
/// A struck car this far under its ground, m, has left the world.
const FELL: f32 = 2.0;
/// How many lines of each kind a car keeps.
const KEEP: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Parked,
    Driven,
}

/// One car slot's flags over a spot's span.
#[derive(Clone, Debug, Default)]
struct Flags {
    models: Vec<String>,
    placed: u32,
    driving: f32,
    hidden: f32,
    struck: u32,
    /// The largest height off the original's fit, driving and struck.
    worst_sink: f32,
    worst_float: f32,
    sink_frames: u32,
    float_frames: u32,
    no_ground: u32,
    stuck: Vec<String>,
    turned: Vec<String>,
    off_road_frames: u32,
    off_road: Vec<String>,
    off_section_frames: u32,
    through: Vec<String>,
    behind: Vec<String>,
    held: Vec<String>,
    longest_hold: f32,
    lane_player: u32,
    lane_other: u32,
    lane_end: u32,
    lane_lines: Vec<String>,
    traffic_hits: u32,
    hit_lines: Vec<String>,
    player_hits: u32,
    unsettled_frames: u32,
    unsettled: Vec<String>,
    low: Vec<String>,
    struck_float: Vec<String>,
    fell: Vec<String>,
    sinks: Vec<String>,
    floats: Vec<String>,
}

fn keep(list: &mut Vec<String>, line: impl FnOnce() -> String) {
    if list.len() < KEEP {
        list.push(line());
    } else {
        list.push(String::new());
    }
}

fn count(list: &[String]) -> usize {
    list.len()
}

/// One car's running state between frames.
#[derive(Default)]
struct Watch {
    recent: Recent,
    last_centre: Option<[f32; 3]>,
    last_place: Option<Place>,
    slow_since: Option<f32>,
    stuck_logged: bool,
    turned_run: f32,
    turned_logged: bool,
    /// The route its place stood on, the way there at its last frame, and,
    /// after its place crossed to another route, the old road's way until
    /// the car lies along the new one (a fork's turn is not a turn-round).
    way_route: Option<usize>,
    way: Option<[f32; 2]>,
    came: Option<[f32; 2]>,
    hold: f32,
    hold_logged: bool,
    struck_since: Option<f32>,
    rest: f32,
    low_logged: bool,
    float_logged: bool,
    fell_logged: bool,
    stopped_for: f32,
    unsettled_logged: bool,
    was_shown: bool,
}

impl Watch {
    fn reset(&mut self) {
        let recent = std::mem::take(&mut self.recent);
        *self = Watch::default();
        self.recent = recent;
        self.recent.clear();
    }
}

/// A struck car's world (`main.rs`'s `TrafficStruckWorld`, no props).
struct SweepWorld<'a> {
    world: &'a RaceWorld<'a>,
    bodies: &'a [Option<(BodyShape, RigidBody)>],
    models: Vec<usize>,
    recents: Vec<RefCell<Recent>>,
    contacts: Vec<Option<ContactWorld>>,
    previous_wheels: Vec<usize>,
    severities: Vec<Vec<f32>>,
    outs: Vec<(usize, chassis_contact::StepOut)>,
    events: u32,
    /// `0x604740`'s rule for traffic on (`TSWEEP_NO_GROUND=off` only counts
    /// the cars it would ask, as before it was built).
    no_ground: bool,
    /// The cars it found off every polygon, and the first places.
    off_seen: std::cell::Cell<u32>,
    off_at: RefCell<Vec<String>>,
}

fn ground_under(
    world: &RaceWorld,
    recent: &mut Recent,
    point: [f32; 3],
) -> Option<(f32, [f32; 3])> {
    crate::world_ground::under(
        &world.triangles,
        &world.drive,
        recent,
        Some(&world.data.sections),
        &|section| world.span(section),
        point,
    )
}

impl traffic::StruckWorld for SweepWorld<'_> {
    fn under(&self, index: usize, point: [f32; 3]) -> Option<(f32, [f32; 3])> {
        let recent = self.recents.get(index)?;
        ground_under(self.world, &mut recent.borrow_mut(), point)
    }

    fn records(&self, index: usize, out: &mut Vec<f32>) {
        if let Some(severities) = self.severities.get(index) {
            out.extend_from_slice(severities);
        }
    }

    fn begin(&mut self, index: usize, start: &CarState, wheels: usize, interval: f32) {
        let Some(slot) = self.contacts.get_mut(index) else {
            return;
        };
        if slot.is_none() {
            let Some(Some((shape, rigid))) = self
                .models
                .get(index)
                .and_then(|&model| self.bodies.get(model))
            else {
                return;
            };
            *slot = Some(ContactWorld::new(shape.clone(), *rigid));
        }
        if let Some(world) = slot.as_mut() {
            // Traffic meets the original's polygons alone, as the runtime's
            // default (Drawn walls Racers only, `drawn_walls`);
            // `TSWEEP_DRAWN_WALLS` the drawn walls too (Everyone).
            world.set_drawn_walls(std::env::var_os("TSWEEP_DRAWN_WALLS").is_some());
            let previous = self.previous_wheels.get(index).copied().unwrap_or(0);
            world.begin_step(
                &PortBody::from_car_state(start, world.rigid.cog, wheels, previous),
                interval,
            );
        }
    }

    fn world_contact(&mut self, cars: &[StruckTurn], run: traffic::Runner<'_>) {
        self.outs.clear();
        let mut turns = Vec::with_capacity(cars.len());
        let mut indices = Vec::with_capacity(cars.len());
        for (k, slot) in self.contacts.iter_mut().enumerate() {
            let Some(turn) = cars.iter().find(|turn| turn.index == k) else {
                continue;
            };
            let Some(world) = slot.as_mut() else {
                continue;
            };
            let previous = self
                .previous_wheels
                .get_mut(k)
                .map_or(0, |slot| std::mem::replace(slot, turn.wheels));
            let port =
                PortBody::from_car_state(&turn.state, world.rigid.cog, turn.wheels, previous);
            turns.push((world, port));
            indices.push(k);
        }
        let world = self.world;
        let mut budget = chassis_contact::EventBudget::frame();
        let outs = chassis_contact::step_together(
            &mut turns,
            &world.triangles,
            &|low, high, drawn_walls, out| world.gather(low, high, drawn_walls, out),
            &mut budget,
            run,
        );
        self.outs = indices.into_iter().zip(outs).collect();
    }

    fn contact(
        &mut self,
        index: usize,
        state: &CarState,
        _wheels: usize,
        _body: &crate::props::CarBody,
    ) -> StruckHit {
        let mut hit = StruckHit::default();
        let out = self
            .outs
            .iter()
            .position(|(k, _)| *k == index)
            .map(|at| self.outs.swap_remove(at).1);
        if let (Some(world), Some(out)) =
            (self.contacts.get_mut(index).and_then(Option::as_mut), out)
        {
            let cog = world.rigid.cog;
            world.impacts.clear();
            if out.stats.events > 0 {
                hit.state = Some(out.body.car_state(cog));
                hit.point = Some(out.stats.last_point.unwrap_or(state.position));
                self.events += out.stats.events;
            }
        }
        hit
    }

    fn release(&mut self, index: usize) {
        if let Some(slot) = self.contacts.get_mut(index) {
            *slot = None;
        }
        if let Some(slot) = self.previous_wheels.get_mut(index) {
            *slot = 0;
        }
    }

    fn off_every_polygon(&self, index: usize, at: [f32; 2]) -> bool {
        let Some(recent) = self.recents.get(index) else {
            return false;
        };
        let off = crate::world_ground::off_every_polygon(
            &self.world.triangles,
            &self.world.drive,
            &mut recent.borrow_mut(),
            Some(&self.world.data.sections),
            &|section| self.world.span(section),
            at,
        );
        if off {
            self.off_seen.set(self.off_seen.get() + 1);
            let mut places = self.off_at.borrow_mut();
            if places.len() < KEEP * 2 {
                places.push(format!("car {index} at {:.1} {:.1}", at[0], at[1]));
            }
        }
        off && self.no_ground
    }

    fn original_height(&self, index: usize, at: [f32; 3]) -> Option<f32> {
        self.recents.get(index).and_then(|recent| {
            crate::world_ground::original_height(
                &self.world.triangles,
                &self.world.drive,
                &mut recent.borrow_mut(),
                Some(&self.world.data.sections),
                &|section| self.world.span(section),
                at,
            )
        })
    }

    fn polygon_at(&self, index: usize, at: [f32; 2]) -> bool {
        self.recents.get(index).is_some_and(|recent| {
            crate::world_ground::polygon_at(
                &self.world.triangles,
                &self.world.drive,
                &mut recent.borrow_mut(),
                Some(&self.world.data.sections),
                &|section| self.world.span(section),
                at,
            )
        })
    }
}

/// `0x5F49F0` on the original's ground: each wheel's point turned by the
/// heading about the centre of gravity at the car's own height, the ground
/// under each through `0x5E72E0` from that point (`world_ground::under`,
/// the ceiling 1 m over it); the drawn origin's height, or `None` when a
/// wheel finds none (the original then keeps the height it had).
fn canon_origin(world: &RaceWorld, recent: &mut Recent, model: &Model, car: &Car) -> Option<f32> {
    let (sin, cos) = car.heading.sin_cos();
    let centre = [
        car.position[0] + model.cog[0],
        car.position[1] + model.cog[1],
        car.position[2] + model.cog[2],
    ];
    let mut heights = [0.0f32; 4];
    let mut at = [[0.0f32; 2]; 4];
    for (index, point) in model.points.iter().enumerate() {
        let p = [
            centre[0] + cos * point[0] - sin * point[1],
            centre[1] + sin * point[0] + cos * point[1],
            centre[2] + point[2],
        ];
        heights[index] = ground_under(world, recent, p)?.0;
        at[index] = [p[0], p[1]];
    }
    let radii = std::array::from_fn(|index| model.wheels[index][2]);
    let mut k = 0;
    traffic::fit_points(
        &model.points,
        radii,
        model.cog,
        [car.position[0], car.position[1]],
        car.heading,
        &mut |p| {
            // The fit asks in the wheels' order.
            let found = at
                .iter()
                .position(|a| (a[0] - p[0]).abs() < 1e-3 && (a[1] - p[1]).abs() < 1e-3)
                .unwrap_or(k);
            k += 1;
            Some(heights[found])
        },
    )
    .map(|(height, _)| height)
}

/// The record's travel clamps, upper and lower (the deeper of the axles').
fn travel(globalb: &[u8], name: &str) -> (f32, f32) {
    crate::car_suspension::find_car(globalb, name).map_or((0.1, 0.1), |axles| {
        (
            axles[0].travel_max.max(axles[1].travel_max),
            (-axles[0].travel_min).max(-axles[1].travel_min),
        )
    })
}

/// A car's centre of gravity in the world.
fn centre_of(car: &Car, model: &Model) -> [f32; 3] {
    let [f, l, u] = car.axes;
    let c = model.cog;
    std::array::from_fn(|h| car.position[h] + f[h] * c[0] + l[h] * c[1] + u[h] * c[2])
}

/// Across its route's line at its place, metres right of the line, and the
/// road's half width on that side.
fn across(network: &Network, place: &Place, point: [f32; 2]) -> Option<(f32, f32)> {
    let a = network.point(place.route, place.segment)?;
    let b = network.point(place.route, place.segment + 1)?;
    let line = [b.position[0] - a.position[0], b.position[1] - a.position[1]];
    let length = line[0].hypot(line[1]).max(1e-3);
    let way = [line[0] / length, line[1] / length];
    let t = (place.along / network.segment_length(place.route, place.segment).max(1e-3))
        .clamp(0.0, 1.0);
    let reference = [a.position[0] + line[0] * t, a.position[1] + line[1] * t];
    let d = [point[0] - reference[0], point[1] - reference[1]];
    let right = d[0] * way[1] - d[1] * way[0];
    // `widths` are left and right of the line (`+0x14`, `+0x16`).
    let side = if right >= 0.0 { 1 } else { 0 };
    let width = a.widths[side] + (b.widths[side] - a.widths[side]) * t;
    Some((right, width))
}

/// Across the road its collection drives (the elements the car's route
/// context holds, a connection's chord included), metres from its lane's
/// line, and the road's edge on that side (`0x40ADA0`'s raw bounds); `None`
/// with no collection. The place's line ([`across`]) is the road the walk
/// stands on, which on a chord is still the road being left.
fn across_collection(route: &crate::ai_route::Route, car: &Car) -> Option<(f32, f32)> {
    let lane = car.place.lane - if car.place.forward { 0 } else { 4 };
    let (k, _, lateral) = crate::ai_route::project(&route.collection, car.position, lane as i32)?;
    let [lower, upper] = route.collection.elements.get(k)?.raw_bounds(lane as i32);
    let edge = if lateral >= 0.0 { upper } else { -lower };
    Some((lateral, edge as f32))
}

/// `0x41D530` replayed from a path's first `kept` points on the car's
/// collection, each step printed: the next element (`0x4198C0`, flags 1),
/// the element the last point's lateral is read on (flags 0), and each
/// element's step (a probe for the trace, `TSWEEP_LANE`).
fn explain_extension(
    route: &crate::ai_route::Route,
    network: &crate::ai_collection::Network,
    kept: usize,
    lane: i32,
    margin: f32,
) -> Vec<String> {
    use crate::ai_planner_tables as t;
    let elements = &route.collection.elements;
    let mut out = Vec::new();
    let Some(&last) = route.path.nodes.get(kept.saturating_sub(1)) else {
        return out;
    };
    let found = crate::ai_route::locate_elements(elements, lane, last, 1, t::NEXT_TOLERANCE, 0);
    if found.index < 0 {
        out.push("no next element".into());
        return out;
    }
    let previous =
        crate::ai_route::locate_elements(elements, lane, last, 0, 0.0, (found.index - 1).max(0));
    let mut old = elements[previous.index.max(0) as usize]
        .offset([f64::from(last[0]), f64::from(last[1])], lane) as f32;
    out.push(format!(
        "from {:.1},{:.1}: next {} previous {} old {old:.2} margin {margin:.2}",
        last[0], last[1], found.index, previous.index
    ));
    let mut lane = lane;
    let mut slope = crate::traffic_avoid::SLOPE;
    for k in found.index as usize..elements.len().min(found.index as usize + 8) {
        let e = &elements[k];
        if let Some(segment) = network.get(&e.segment) {
            let availability: [bool; 10] = std::array::from_fn(|m| segment.available(0x82 + m));
            let (chosen, _) =
                crate::ai_planner::lane_fallback(lane, &availability, e.reverse, false, old, 0.0);
            if chosen != lane {
                out.push(format!("  lane {lane} to {chosen}"));
                lane = chosen;
            }
        }
        let [lower, upper] = match lane {
            2..=5 => e.bounds[lane as usize - 1],
            0 => e.bounds[0],
            _ => [0.0, 0.0],
        };
        let length = crate::ai_route::step_length(elements, k);
        let step =
            crate::ai_planner::lane_step(old, 0.0, slope, length, lower, upper, margin, false);
        let point = e.point(e.coord, step.offset, lane);
        let on = e.point(e.coord, 0.0, lane);
        out.push(format!(
            "  {k} {}:{} coord {:.1} step {length:.1} bounds {lower:.1} {upper:.1} old {old:.2} new {:.2} point {:.1},{:.1} (lane point {:.1},{:.1})",
            e.segment, e.index, e.coord, step.offset, point[0], point[1], on[0], on[1]
        ));
        old = step.offset;
        slope = step.slope;
    }
    out
}

/// The driven player's place on free roam's lanes.
struct Driven {
    place: Place,
    seed: u32,
    last: [f32; 2],
    heading: f32,
}

impl Driven {
    fn start(network: &Network, at: [f32; 2], heading: f32) -> Option<Self> {
        let (route, point, _) = network.nearest(at, 400.0)?;
        let r = &network.routes[route];
        let segment = point.min(r.count.saturating_sub(2));
        let a = network.point(route, segment)?.position;
        let b = network.point(route, segment + 1)?.position;
        let way = (b[0] - a[0]) * heading.cos() + (b[1] - a[1]) * heading.sin() >= 0.0;
        // A one-way road: its own way, whatever the heading.
        let (forward, lane) = match r.lanes_toward(way).first() {
            Some(&lane) => (way, lane),
            None => (!way, *r.lanes_toward(!way).first()?),
        };
        Some(Driven {
            place: Place {
                route,
                segment,
                along: 0.0,
                forward,
                lane,
            },
            seed: 0x5EED_0001,
            last: at,
            heading,
        })
    }

    fn step(&mut self, network: &Network, distance: f32) {
        let seed = self.seed;
        let open = network.walk(&mut self.place, distance, &mut |route, point| {
            crate::traffic_driver::fork_draw(seed, route, point)
        });
        if !open {
            // The road ended: back the other way (ours).
            self.place.forward = !self.place.forward;
            if let Some(&lane) = network.routes[self.place.route]
                .lanes_toward(self.place.forward)
                .first()
            {
                self.place.lane = lane;
            }
            self.seed = self
                .seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
        }
    }
}

/// The player's body for the cars' contact: the 350Z's hull, rigid body
/// and its origin's lift over the road (its wheels' radius less ride
/// height, as a traffic model's).
struct PlayerBody {
    world: ContactWorld,
    lift: f32,
    half: [f32; 2],
}

fn player_body(globalb: &[u8]) -> Option<PlayerBody> {
    let name = "350Z";
    let world = crate::racer_sweep::contact_world(globalb, name)?;
    let record = crate::car_suspension::find_record(globalb, name)?;
    let f = |at: usize| f32::from_le_bytes(globalb[at..at + 4].try_into().unwrap());
    let lift = (0..4)
        .map(|w| f(record + 0x120 + 0x30 * w + 0x10) - f(record + 0x120 + 0x30 * w + 0x08))
        .sum::<f32>()
        / 4.0;
    let half = [
        0.5 * (f(record + 0x120) - f(record + 0x120 + 0x30 * 3)) + 1.0,
        1.0,
    ];
    Some(PlayerBody { world, lift, half })
}

/// One spot swept.
struct SpotSweep {
    label: String,
    flags: Vec<Flags>,
    tally: traffic::Tally,
    shown: f32,
    seconds: f32,
    off_seen: u32,
    off_at: Vec<String>,
    /// Every car's state each frame, to the bit ([`digest`]): the same
    /// number before and after a change that moves no car.
    digest: u64,
}

/// `into` with each car's whole state folded in (FNV-1a).
fn digest(into: u64, cars: &[traffic::Car]) -> u64 {
    let mut hash = into;
    let mut word = |value: u32| {
        hash = (hash ^ u64::from(value)).wrapping_mul(0x0000_0100_0000_01B3);
    };
    for car in cars {
        let (state, moving) = match car.state {
            State::Idle => (0, [0.0; 3]),
            State::Driving => (1, [0.0; 3]),
            State::Struck { velocity, .. } => (2, velocity),
        };
        word(state);
        for value in moving
            .into_iter()
            .chain(car.position)
            .chain(car.axes.into_iter().flatten())
            .chain([car.heading, car.speed, car.steer, car.place.along])
        {
            word(value.to_bits());
        }
        for value in [car.place.route, car.place.segment, car.place.lane] {
            word(value as u32);
        }
        word(u32::from(car.place.forward) << 2 | u32::from(car.braking) << 1);
        word(u32::from(car.on_road));
    }
    hash
}

#[allow(clippy::too_many_arguments)]
fn sweep_spot(
    globalb: &[u8],
    data: &RegionData,
    world: &RaceWorld,
    bodies: &[Option<(BodyShape, RigidBody)>],
    models: &[Model],
    target: &crate::pause_menu::TeleportTarget,
    mode: Mode,
    seconds: f32,
    trace: Option<(Vec<usize>, f32, f32)>,
) -> Option<SpotSweep> {
    let folder = data.region.routes;
    let routes_bytes = game_file(&format!("nfsu2/{folder}/RoutesFreeRoam.bin"))?;
    let network = Network::parse(&routes_bytes).ok()?;
    // The player's tracker on the same file, as the game's (`main.rs`):
    // its node is the controller's route point the placement walks from
    // (`0x5EC0B0`). A mid tuning, as the drag lanes' host test.
    let routes = crate::ai_route::parse_route_file(&routes_bytes).ok()?;
    let order: Vec<i32> = routes.network.keys().copied().collect();
    let tuning = crate::ai_racer::collection_tuning(
        0,
        false,
        crate::ai_planner::Curve {
            min: 0.0,
            reciprocal: 0.01,
            values: vec![3.0, 3.0],
        },
    );
    let tracker_world = crate::player_tracker::TrackerWorld {
        network: &routes.network,
        order: &order,
        index: None,
        intersections: &routes.intersections,
        endpoints: &routes.endpoints,
        stacks: &routes.stacks,
        collection: &tuning,
        modes: crate::ai_route::RaceModes {
            descriptor_type: 1,
            ..crate::ai_route::RaceModes::default()
        },
        race: crate::player_tracker::Race::default(),
    };
    let mut tracker: Option<crate::player_tracker::Tracker> = None;
    let zones =
        crate::shops::parse_zones(&game_file(&format!("nfsu2/{folder}/PathsFreeRoam.bin"))?);
    if let Ok(list) = std::env::var("TSWEEP_JUNCTIONS") {
        // The named intersections' crossing points and their routes'
        // points about them (a probe for the trace).
        for junction in list.split('+').filter_map(|j| j.parse::<usize>().ok()) {
            let Some(crossing) = network.intersections.get(junction) else {
                continue;
            };
            println!("junction {junction}: {crossing:?}");
            for side in 0..2 {
                let Some(route) = network.route_index(crossing.routes[side] as u16) else {
                    continue;
                };
                let at = crossing.points[side] as usize;
                for k in at.saturating_sub(4)..at + 5 {
                    if let Some(point) = network.point(route, k) {
                        println!(
                            "  side {side} route {} point {k}: {:.1} {:.1} names {:?}",
                            crossing.routes[side],
                            point.position[0],
                            point.position[1],
                            crate::traffic_junction::junction_of(point.flags)
                        );
                    }
                }
            }
        }
    }
    // The cars' collections on the same file (`traffic_collection`), as
    // `main.rs` gives them; `TSWEEP_NO_COLLECTION` drives the lane walk's
    // points instead, the port's path until 2026-12-10, for a before.
    let collection = std::env::var("TSWEEP_NO_COLLECTION")
        .is_err()
        .then(|| crate::ai_route::parse_route_file(&routes_bytes).ok())
        .flatten();
    // "Off road" against the place's line alone (the measure until
    // 2026-12-10), for a before.
    let no_collection_measure = std::env::var("TSWEEP_PLACE_MEASURE").is_ok();
    // The collection's lane points beside the planned path in a trace (a
    // probe).
    let mut last_paths: HashMap<usize, Vec<[f32; 3]>> = HashMap::new();
    let lane_file = std::env::var("TSWEEP_LANE")
        .is_ok()
        .then(|| crate::ai_route::parse_route_file(&routes_bytes).ok())
        .flatten();
    let mut traffic = Traffic::new(
        models.to_vec(),
        traffic::free_roam_count(globalb)?,
        traffic::spacing(globalb)?,
        zones,
        0x1234_5678,
    )
    .with_collection(collection)
    .with_planner(std::env::var("TSWEEP_PLANNER").is_ok());
    let count = traffic.cars.len();
    let travels: Vec<(f32, f32)> = models.iter().map(|m| travel(globalb, &m.name)).collect();
    let player_body = player_body(globalb)?;
    let mut driven = match mode {
        Mode::Driven => Some(Driven::start(
            &network,
            [target.x, target.y],
            target.heading,
        )?),
        Mode::Parked => None,
    };
    let mut sweep_world = SweepWorld {
        world,
        bodies,
        models: vec![0; count],
        recents: (0..count)
            .map(|_| RefCell::new(Recent::default()))
            .collect(),
        contacts: (0..count).map(|_| None).collect(),
        previous_wheels: vec![0; count],
        severities: vec![Vec::new(); count],
        outs: Vec::new(),
        events: 0,
        no_ground: std::env::var("TSWEEP_NO_GROUND").map_or(true, |value| value != "off"),
        off_seen: std::cell::Cell::new(0),
        off_at: RefCell::new(Vec::new()),
    };
    let mut watches: Vec<Watch> = (0..count).map(|_| Watch::default()).collect();
    let mut flags: Vec<Flags> = vec![Flags::default(); count];
    let mut car_pairs = car_contact::Pairs::new();
    let mut seed: u32 = 0x1234_5678;
    let mut player_recent = Recent::default();
    let mut player_z = target.ground;
    let mut last_player: Option<CarState> = None;
    let mut shown_sum = 0.0f32;
    let started = std::time::Instant::now();
    let frames = (seconds / DT).round() as usize;
    let drive_ground =
        |point: [f32; 2], ceiling: f32| world.drive.top_at(&world.triangles, point, ceiling);
    let inline: traffic::Runner<'_> = &|count, task| (0..count).for_each(task);
    let mut state_digest = 0xCBF2_9CE4_8422_2325;
    for frame in 0..frames {
        let game = frame as f32 * DT;
        let now = (game * car_contact::TICKS_PER_SECOND) as u32;
        // The player.
        let (position, heading, velocity) = match driven.as_mut() {
            Some(driven) => {
                driven.step(&network, PLAYER_SPEED * DT);
                let located = network.locate(&driven.place).or_else(|| {
                    // A place the walk left off its route: again from the
                    // nearest point to where it was (ours).
                    let (last, heading) = (driven.last, driven.heading);
                    *driven = Driven::start(&network, last, heading)?;
                    network.locate(&driven.place)
                });
                let Some((at, travel)) = located else {
                    return None;
                };
                driven.last = [at[0], at[1]];
                driven.heading = travel[1].atan2(travel[0]);
                (
                    [at[0], at[1], at[2]],
                    travel[1].atan2(travel[0]),
                    [travel[0] * PLAYER_SPEED, travel[1] * PLAYER_SPEED],
                )
            }
            None => (
                [target.x, target.y, target.ground],
                target.heading,
                [0.0, 0.0],
            ),
        };
        if let Some((height, _)) = ground_under(
            world,
            &mut player_recent,
            [position[0], position[1], player_z.max(position[2]) + 0.5],
        ) {
            player_z = height;
        }
        let player = Player {
            position: [position[0], position[1]],
            height: player_z,
            velocity,
            heading,
            half: player_body.half,
        };
        let tracker_car = crate::player_tracker::TrackerCar {
            position: [position[0], position[1], player_z],
            velocity: [velocity[0], velocity[1], 0.0],
            accel: [0.0; 3],
            heading: [heading.cos(), heading.sin()],
            heading_word: crate::car_reset::word(heading),
            forward_speed: velocity[0].hypot(velocity[1]),
            speed: velocity[0].hypot(velocity[1]),
            half_width: player_body.half[1],
            coord: 0.0,
        };
        let state = tracker.get_or_insert_with(|| {
            crate::player_tracker::Tracker::new(&tracker_world, &tracker_car)
        });
        state.update(&tracker_world, &tracker_car, game);
        // The world's frame count (`0x7FB724`), from 0 with the spot's world.
        traffic.world_frame = Some(frame as u32);
        traffic.player_point = state.node().and_then(|(id, k)| {
            Some((
                network.route_index(u16::try_from(id).ok()?)?,
                usize::try_from(k).ok()?,
            ))
        });
        let player_state = {
            let axes = traffic::level(heading);
            let mut rotation = crate::car_hull::IDENTITY;
            for (axis, lanes) in axes.iter().enumerate() {
                rotation[axis * 4..axis * 4 + 3].copy_from_slice(lanes);
            }
            let cog = player_body.world.rigid.cog;
            let lift = crate::car_hull::transform(&rotation, cog);
            let origin = [position[0], position[1], player_z + player_body.lift];
            car_contact::state_of(
                std::array::from_fn(|h| origin[h] + lift[h]),
                rotation,
                [velocity[0], velocity[1], 0.0],
                [0.0; 3],
            )
        };
        let player_start = last_player.unwrap_or(CarState {
            position: std::array::from_fn(|h| {
                player_state.position[h] - player_state.velocity[h] * DT
            }),
            ..player_state
        });
        last_player = Some(player_state);
        // The player against traffic, before the traffic's frame (ours:
        // the player not moved by it).
        for index in 0..count {
            let car = traffic.cars[index];
            if !car.drawn() {
                continue;
            }
            let Some((shape, rigid)) = bodies.get(car.model).and_then(Option::as_ref) else {
                continue;
            };
            let (start, end, wheels, grounded) = traffic.pair_state(index, rigid, DT);
            let a = car_contact::Car {
                shape: &player_body.world.shape,
                rigid: &player_body.world.rigid,
                start: player_start,
                end: player_state,
                grounded: true,
                wheels: 4,
                allow_displacement: true,
                state38: 0,
                human: true,
            };
            let b = car_contact::Car {
                shape,
                rigid,
                start,
                end,
                grounded,
                wheels,
                allow_displacement: true,
                state38: 0,
                human: false,
            };
            if !car_contact::near(&a, &b) {
                continue;
            }
            let pair = car_pairs.entry((0, TRAFFIC_PAIR_KEY + index)).or_default();
            let Some(hit) = car_contact::step(&a, &b, pair, DT, now, &mut seed, position) else {
                continue;
            };
            traffic.struck_by_pair(index, &hit.b);
            flags[index].player_hits += 1;
            watches[index].stopped_for = 0.0;
        }
        // Each car's pairs' records live now.
        for list in &mut sweep_world.severities {
            list.clear();
        }
        for (&(a, b), pair) in &car_pairs {
            let Some(record) = pair.record.as_ref().filter(|r| r.retained(now)) else {
                continue;
            };
            for key in [a, b] {
                if let Some(list) = key
                    .checked_sub(TRAFFIC_PAIR_KEY)
                    .and_then(|index| sweep_world.severities.get_mut(index))
                {
                    list.push(record.severity);
                }
            }
        }
        sweep_world.models = traffic.cars.iter().map(|car| car.model).collect();
        traffic.update_on(
            &network,
            &player,
            DT,
            &drive_ground,
            &mut sweep_world,
            inline,
        );
        state_digest = digest(state_digest, &traffic.cars);
        for &k in &traffic.placed_now {
            watches[k].reset();
            flags[k].placed += 1;
            sweep_world.recents[k].borrow_mut().clear();
        }
        // Traffic against traffic, after the world's contact.
        {
            let pair_car = |traffic: &Traffic, index: usize| {
                let car = traffic.cars.get(index).filter(|car| car.drawn())?;
                let (shape, rigid) = bodies.get(car.model)?.as_ref()?;
                let (start, end, wheels, grounded) = traffic.pair_state(index, rigid, DT);
                Some(car_contact::Car {
                    shape,
                    rigid,
                    start,
                    end,
                    grounded,
                    wheels,
                    allow_displacement: true,
                    state38: 0,
                    human: false,
                })
            };
            let bounds = |car: &car_contact::Car| {
                let reach = car.reach();
                let at = car.end.position;
                [at[0] - reach, at[1] - reach, at[0] + reach, at[1] + reach]
            };
            for first in 0..count {
                for second in first + 1..count {
                    let (Some(a), Some(b)) =
                        (pair_car(&traffic, first), pair_car(&traffic, second))
                    else {
                        continue;
                    };
                    if !crate::traffic_struck::bounds_touch(&bounds(&a), &bounds(&b)) {
                        continue;
                    }
                    let key = (TRAFFIC_PAIR_KEY + first, TRAFFIC_PAIR_KEY + second);
                    let pair = car_pairs.entry(key).or_default();
                    let Some(hit) = car_contact::step(&a, &b, pair, DT, now, &mut seed, position)
                    else {
                        continue;
                    };
                    let states = [traffic.cars[first].state, traffic.cars[second].state];
                    let speeds = [traffic.cars[first].speed, traffic.cars[second].speed];
                    let minds = [traffic.debug_state(first), traffic.debug_state(second)];
                    traffic.struck_by_pair(first, &hit.a);
                    traffic.struck_by_pair(second, &hit.b);
                    for k in [first, second] {
                        flags[k].traffic_hits += 1;
                        watches[k].stopped_for = 0.0;
                    }
                    let both_driving = states.iter().all(|s| *s == State::Driving);
                    let mut line = format!(
                        "{game:.1} s with car {second} at {:.1} {:.1}: closing {:.1} m/s, speeds {:.1} {:.1}, {}",
                        hit.point[0],
                        hit.point[1],
                        hit.closing,
                        speeds[0],
                        speeds[1],
                        if both_driving { "both driving" } else { "a struck car" },
                    );
                    if both_driving {
                        line += &format!("; car {first}: {}; car {second}: {}", minds[0], minds[1]);
                    }
                    keep(&mut flags[first].hit_lines, || line);
                }
            }
        }
        car_pairs.retain(|_, pair| pair.record.as_ref().is_some_and(|r| r.retained(now)));
        // The checks.
        shown_sum += traffic.shown() as f32 * DT;
        let player_at = [position[0], position[1]];
        for index in 0..count {
            let car = traffic.cars[index];
            let watch = &mut watches[index];
            let flag = &mut flags[index];
            if !car.shown() {
                if trace.as_ref().is_some_and(|(cars, from, to)| {
                    cars.contains(&index) && game >= *from && game <= *to
                }) {
                    println!("trace car {index} {game:.2} s: not shown");
                }
                if watch.was_shown {
                    watch.reset();
                }
                continue;
            }
            watch.was_shown = true;
            let model = &traffic.models[car.model];
            if !flag.models.contains(&model.name) {
                flag.models.push(model.name.clone());
            }
            let (up_travel, down_travel) = travels[car.model];
            let centre = centre_of(&car, model);
            let here = format!(
                "{game:.1} s at {:.1} {:.1} {:.1} route {} seg {} lane {} {}",
                car.position[0],
                car.position[1],
                car.position[2],
                network.routes[car.place.route].id,
                car.place.segment,
                car.place.lane,
                model.name
            );
            let player_away =
                (car.position[0] - player_at[0]).hypot(car.position[1] - player_at[1]);
            if trace.as_ref().is_some_and(|(cars, from, to)| {
                cars.contains(&index) && game >= *from && game <= *to
            }) {
                println!(
                    "trace car {index} {here}: state {:?} speed {:.2} heading {:.3} drawn {} player {player_away:.1} m, {}",
                    car.state,
                    car.speed,
                    car.heading,
                    car.drawn(),
                    traffic.debug_state(index),
                );
                if let Some(file) = &lane_file {
                    let lane = car.place.lane - if car.place.forward { 0 } else { 4 };
                    let route = traffic.debug_route(index);
                    let points: Vec<String> =
                        crate::traffic_collection::path(route, &file.network, lane)
                            .iter()
                            .take(8)
                            .map(|(p, coord)| format!("{:.1},{:.1}@{coord:.0}", p[0], p[1]))
                            .collect();
                    let offsets: Vec<String> = route
                        .path
                        .nodes
                        .iter()
                        .zip(&route.path.meta)
                        .take(8)
                        .map(|(n, m)| {
                            route
                                .collection
                                .elements
                                .iter()
                                .find(|e| e.segment == m.segment && e.index == m.index)
                                .map_or("?".to_string(), |e| {
                                    format!(
                                        "{:.2}l{}",
                                        e.offset([f64::from(n[0]), f64::from(n[1])], m.lane),
                                        m.lane
                                    )
                                })
                        })
                        .collect();
                    let (k, coord) = crate::traffic_collection::locate(route, car.position, lane);
                    // Where the path changed since the last frame: the
                    // extension replayed from the points kept.
                    let previous = last_paths.insert(index, route.path.nodes.clone());
                    if previous.is_none() {
                        // The first frame traced: each element's bounds on
                        // the lane, its lane point and its path point.
                        for (k, e) in route.collection.elements.iter().enumerate().take(8) {
                            let [lower, upper] = match lane {
                                2..=5 => e.bounds[lane as usize - 1],
                                0 => e.bounds[0],
                                _ => [0.0, 0.0],
                            };
                            let on = e.point(e.coord, 0.0, lane as i32);
                            let centre = e.point(e.coord, 0.0, 0);
                            println!(
                                "  element {k} {}:{}{} coord {:.1} bounds {lower:.1} {upper:.1} lane point {:.1},{:.1} centre {:.1},{:.1}",
                                e.segment,
                                e.index,
                                if e.reverse { " reversed" } else { "" },
                                e.coord,
                                on[0],
                                on[1],
                                centre[0],
                                centre[1]
                            );
                        }
                        // The car's row (`0x419BC0`: located on lane 0's
                        // points) and its offset on the lane.
                        let at = crate::ai_route::project(&route.collection, car.position, 0);
                        let on_lane =
                            crate::ai_route::project(&route.collection, car.position, lane as i32);
                        println!("  row on lane 0 {at:?}, on lane {lane} {on_lane:?}");
                    }
                    if let Some(previous) = previous.filter(|p| *p != route.path.nodes) {
                        let kept = route
                            .path
                            .nodes
                            .iter()
                            .zip(&previous)
                            .take_while(|(a, b)| a == b)
                            .count();
                        let shifted = previous
                            .iter()
                            .position(|n| route.path.nodes.first() == Some(n))
                            .unwrap_or(0);
                        let kept = if kept == 0 {
                            route
                                .path
                                .nodes
                                .iter()
                                .zip(previous.iter().skip(shifted))
                                .take_while(|(a, b)| a == b)
                                .count()
                        } else {
                            kept
                        };
                        let half = crate::ai_route::own_row(
                            &route.collection,
                            &crate::ai_route::PlanCar {
                                position: car.position,
                                velocity: [0.0; 3],
                                body: [car.heading.cos(), car.heading.sin()],
                                heading: crate::ai_planner::heading16(
                                    car.heading.cos(),
                                    car.heading.sin(),
                                ),
                                signed_speed: car.speed,
                                speed: car.speed,
                                half_width: model.half[1],
                                half_length: model.half[0],
                                child: false,
                            },
                        )
                        .map_or(0.0, |row| row.half_width);
                        println!("  path changed, {kept} kept");
                        if kept > 0 {
                            for line in explain_extension(
                                route,
                                &file.network,
                                kept,
                                lane as i32,
                                half + 1.0,
                            ) {
                                println!("  {line}");
                            }
                        }
                    }
                    println!(
                        "  lane {lane}: car element {k} coord {coord:.1} ad {} valid {} lane points {} planned offsets {}",
                        route.collection.ad,
                        route.path.valid,
                        points.join(" "),
                        offsets.join(" ")
                    );
                }
                if std::env::var("TSWEEP_WALK").is_ok() {
                    let walk = traffic.debug_walk(&network, index, &car.place);
                    let lane = car.place.lane - if car.place.forward { 0 } else { 4 };
                    let points: Vec<String> = walk
                        .iter()
                        .map(|a| {
                            format!(
                                "({:.0},{:.0} r{} p{} c{:.0})",
                                a.position[0],
                                a.position[1],
                                network.routes[a.route].id,
                                a.point,
                                a.coord
                            )
                        })
                        .collect();
                    println!("    walk {}", points.join(" "));
                    let own = crate::traffic_avoid::project(
                        &walk,
                        lane,
                        [car.position[0], car.position[1]],
                    );
                    println!("    own {:?}", own.map(|o| (o.coordinate, o.from_line)));
                    for (k, other) in traffic.cars.iter().enumerate() {
                        if k == index || !other.shown() {
                            continue;
                        }
                        if let Some(on) = crate::traffic_avoid::project(
                            &walk,
                            lane,
                            [other.position[0], other.position[1]],
                        ) {
                            if on.from_line.abs()
                                <= on.half_width + crate::traffic_avoid::ROW_MARGIN
                            {
                                println!(
                                    "    row car {k} at {:.1} {:.1}: coordinate {:.1} from line {:.1}",
                                    other.position[0], other.position[1], on.coordinate, on.from_line
                                );
                            }
                        }
                    }
                }
            }
            let canon = canon_origin(world, &mut watch.recent, model, &car);
            match car.state {
                State::Idle => {}
                State::Driving => {
                    flag.driving += DT;
                    if !car.drawn() {
                        flag.hidden += DT;
                        watch.last_centre = None;
                        watch.last_place = Some(car.place);
                        continue;
                    }
                    // A car past `FIT_REACH` of the player stands level on
                    // the road under its middle, not fitted (ours, for the
                    // frame rate; the original fits every car, `0x408820`):
                    // its height is not the fit's to measure.
                    let fitted = player_away <= traffic::FIT_REACH;
                    match canon {
                        _ if !fitted => {}
                        Some(canon) => {
                            let d = car.position[2] - canon;
                            if d < -up_travel {
                                flag.sink_frames += 1;
                                if d < flag.worst_sink {
                                    flag.worst_sink = d;
                                }
                                if flag.sink_frames == 1 || d < flag.worst_sink - 0.5 {
                                    keep(&mut flag.sinks, || format!("{d:.2} m {here}"));
                                }
                            } else if d > down_travel {
                                flag.float_frames += 1;
                                if flag.float_frames == 1 {
                                    keep(&mut flag.floats, || format!("+{d:.2} m {here}"));
                                }
                                flag.worst_float = flag.worst_float.max(d);
                            }
                        }
                        None => flag.no_ground += 1,
                    }
                    // Turned round: its heading against its lane's way and,
                    // just past a fork, against the road it came from too: a
                    // car mid-way round a fork's turn of over 90 degrees
                    // lies against the new road's way and along the old
                    // one's (run 0's tunnel, 1026 into 1013 at (85,-1756)).
                    if let Some((_, way)) = network.locate(&car.place) {
                        if watch.way_route != Some(car.place.route) {
                            watch.came = watch.way.filter(|_| watch.way_route.is_some());
                            watch.way_route = Some(car.place.route);
                        }
                        watch.way = Some(way);
                        let along =
                            |way: [f32; 2]| car.heading.cos() * way[0] + car.heading.sin() * way[1];
                        let dot = along(way);
                        if dot >= 0.0 {
                            watch.came = None;
                        }
                        if dot < 0.0 && watch.came.is_none_or(|came| along(came) < 0.0) {
                            watch.turned_run += DT;
                            if watch.turned_run >= TURNED_SECONDS && !watch.turned_logged {
                                watch.turned_logged = true;
                                keep(&mut flag.turned, || {
                                    format!(
                                        "{here}, {:.0} deg off its way",
                                        dot.acos().to_degrees()
                                    )
                                });
                            }
                        } else {
                            watch.turned_run = 0.0;
                            watch.turned_logged = false;
                        }
                    }
                    // Off its road (its collection's where it holds one),
                    // off every drivable section.
                    // Off the place's road and, on a collection, off its
                    // element's road too: on a join's chord the car is on
                    // the road it enters, not the one it leaves.
                    let place = across(&network, &car.place, [car.position[0], car.position[1]]);
                    let element = if no_collection_measure {
                        None
                    } else {
                        across_collection(traffic.debug_route(index), &car)
                    };
                    let off = |m: Option<(f32, f32)>| m.is_some_and(|(r, w)| r.abs() > w);
                    if let Some((right, width)) = place {
                        if off(place) && (element.is_none() || off(element)) {
                            flag.off_road_frames += 1;
                            if flag.off_road_frames == 1 {
                                let on_element = element.map_or(String::new(), |(r, w)| {
                                    format!(" (its element's {r:.1} of {w:.1})")
                                });
                                keep(&mut flag.off_road, || {
                                    format!(
                                        "{right:.1} m across, half width {width:.1}{on_element}, {here}"
                                    )
                                });
                            }
                        }
                    }
                    if data
                        .sections
                        .at([car.position[0], car.position[1]])
                        .is_none()
                    {
                        flag.off_section_frames += 1;
                    }
                    // Stuck, away from a yield.
                    let crossing = traffic.at_crossing(index);
                    if car.speed < STUCK_SPEED {
                        let from = *watch.slow_since.get_or_insert(game);
                        if game - from >= STUCK_SECONDS && !watch.stuck_logged && !crossing {
                            watch.stuck_logged = true;
                            // What stands ahead of it in its way.
                            let ahead = nearest_ahead(&traffic, index, player_at);
                            keep(&mut flag.stuck, || {
                                format!("from {from:.1} s, {here}, {ahead}")
                            });
                        }
                    } else {
                        watch.slow_since = None;
                        watch.stuck_logged = false;
                    }
                    if crossing && car.speed < STUCK_SPEED {
                        watch.hold += DT;
                        flag.longest_hold = flag.longest_hold.max(watch.hold);
                        if watch.hold >= HELD_SECONDS && !watch.hold_logged {
                            watch.hold_logged = true;
                            keep(&mut flag.held, || here.clone());
                        }
                    } else {
                        watch.hold = 0.0;
                        watch.hold_logged = false;
                    }
                    // A lane change on the same road.
                    if let Some(last) = watch.last_place {
                        if last.route == car.place.route
                            && last.forward == car.place.forward
                            && last.lane != car.place.lane
                        {
                            // The old lane ending on the walk: the route
                            // context's shift (`0x428A8D`), canon anywhere.
                            let walk = traffic.debug_walk(&network, index, &last);
                            let old = last.lane - if last.forward { 0 } else { 4 };
                            let (ends, end) = crate::traffic_avoid::lane_ends(&walk);
                            let ending = ends.get(old).is_some_and(|&at| at < end);
                            if ending {
                                flag.lane_end += 1;
                            } else if player_away < 60.0 {
                                flag.lane_player += 1;
                            } else {
                                flag.lane_other += 1;
                                keep(&mut flag.lane_lines, || {
                                    format!(
                                        "lane {} to {}, the player {player_away:.0} m off, {here}",
                                        last.lane, car.place.lane
                                    )
                                });
                            }
                        }
                    }
                    watch.last_place = Some(car.place);
                }
                State::Struck { velocity, spin } => {
                    if watch.struck_since.is_none() {
                        watch.struck_since = Some(game);
                        flag.struck += 1;
                    }
                    let speed = velocity[0].hypot(velocity[1]);
                    let spin_size = spin.iter().map(|s| s * s).sum::<f32>().sqrt();
                    let resting = speed < REST_SPEED && spin_size < REST_SPIN;
                    watch.rest = if resting { watch.rest + DT } else { 0.0 };
                    if let Some(canon) = canon {
                        let d = car.position[2] - canon;
                        if watch.rest >= REST_SECONDS {
                            if d < -up_travel && !watch.low_logged {
                                watch.low_logged = true;
                                keep(&mut flag.low, || format!("{d:.2} m at rest, {here}"));
                            }
                            if d > down_travel && !watch.float_logged {
                                watch.float_logged = true;
                                keep(&mut flag.struck_float, || {
                                    format!("+{d:.2} m at rest, {here}")
                                });
                            }
                        }
                        if d < -FELL && !watch.fell_logged {
                            watch.fell_logged = true;
                            keep(&mut flag.fell, || format!("{d:.2} m, {here}"));
                        }
                    }
                    if traffic.stopped(index) {
                        watch.stopped_for += DT;
                        let moving = speed > UNSETTLED_SPEED
                            || velocity[2].abs() > UNSETTLED_SPEED
                            || spin_size > UNSETTLED_SPEED;
                        if watch.stopped_for > SETTLE_SECONDS && moving {
                            flag.unsettled_frames += 1;
                            if !watch.unsettled_logged {
                                watch.unsettled_logged = true;
                                keep(&mut flag.unsettled, || {
                                    format!(
                                        "{speed:.2} m/s, vz {:.2}, spin {spin_size:.2}, {here}",
                                        velocity[2]
                                    )
                                });
                            }
                        }
                    }
                    watch.last_place = Some(car.place);
                }
            }
            // Through a wall: its centre of gravity across a solid wall.
            if let Some(a) = watch.last_centre {
                if let Some((key, hit, behind)) = world.wall_crossed(a, centre) {
                    let list = if behind {
                        &mut flag.behind
                    } else {
                        &mut flag.through
                    };
                    let state = match car.state {
                        State::Struck { .. } => "struck",
                        _ => "driving",
                    };
                    let source = world.triangles.get(key).map_or("?".to_string(), |t| {
                        format!(
                            "{} flags {:04X} barrier {}",
                            if t.original_collision {
                                "original"
                            } else {
                                "drawn"
                            },
                            t.collision_flags,
                            t.barrier
                        )
                    });
                    keep(list, || {
                        format!(
                            "polygon {key} ({source}) at {:.1} {:.1} {:.1}, {state}, {here}",
                            hit[0], hit[1], hit[2]
                        )
                    });
                }
            }
            watch.last_centre = Some(centre);
        }
    }
    let label = format!(
        "{} {} ({:?}, {:.0} s)",
        data.region.name, target.name, mode, seconds
    );
    Some(SpotSweep {
        label,
        flags,
        tally: traffic.tally,
        shown: shown_sum / seconds.max(1e-3),
        seconds: started.elapsed().as_secs_f32(),
        off_seen: sweep_world.off_seen.get(),
        off_at: sweep_world.off_at.take(),
        digest: state_digest,
    })
}

/// What stands nearest ahead of car `index` within 30 m: the player or a
/// car, its distance and speed.
fn nearest_ahead(traffic: &Traffic, index: usize, player: [f32; 2]) -> String {
    let car = traffic.cars[index];
    let way = [car.heading.cos(), car.heading.sin()];
    let mut best: Option<(f32, String)> = None;
    let mut consider = |at: [f32; 2], what: String| {
        let d = [at[0] - car.position[0], at[1] - car.position[1]];
        let along = d[0] * way[0] + d[1] * way[1];
        let side = (d[0] * way[1] - d[1] * way[0]).abs();
        if along > 0.0
            && along < 30.0
            && side < 3.0
            && best.as_ref().is_none_or(|(b, _)| along < *b)
        {
            best = Some((along, what));
        }
    };
    consider(player, "the player".to_string());
    for (k, other) in traffic.cars.iter().enumerate() {
        if k != index && other.shown() {
            consider(
                [other.position[0], other.position[1]],
                format!(
                    "car {k} ({}, {:.1} m/s)",
                    match other.state {
                        State::Struck { .. } => "struck",
                        State::Driving => "driving",
                        State::Idle => "idle",
                    },
                    other.speed
                ),
            );
        }
    }
    best.map_or("nothing ahead within 30 m".to_string(), |(d, what)| {
        format!("{what} {d:.1} m ahead")
    })
}

fn print_spot(sweep: &SpotSweep) -> Vec<String> {
    let mut lines = vec![format!(
        "== {}: {:.1} shown on average, placed {} failed {} parked {} struck {} stopped {}, {:.1} s on the host, digest {:016x} ==",
        sweep.label,
        sweep.shown,
        sweep.tally.placed,
        sweep.tally.failed,
        sweep.tally.parked,
        sweep.tally.struck,
        sweep.tally.stopped,
        sweep.seconds,
        sweep.digest
    )];
    for place in &sweep.off_at {
        lines.push(format!("  off every polygon: {place}"));
    }
    lines.push(format!(
        "  {:>3} {:<24} {:>6} {:>5} {:>6} {:>6} {:>5} {:>5} {:>6} {:>4} {:>6} {:>5} {:>5} {:>5} {:>6} {:>5} {:>4} {:>4} {:>5} {:>4} {:>4}",
        "car",
        "models",
        "drive",
        "strk",
        "sink",
        "float",
        "stuck",
        "turn",
        "offrd",
        "thru",
        "behind",
        "held",
        "lnE",
        "lnP",
        "lnO",
        "tHit",
        "pHit",
        "low",
        "unset",
        "fell",
        "void"
    ));
    for (k, f) in sweep.flags.iter().enumerate() {
        lines.push(format!(
            "  {:>3} {:<24} {:>6.0} {:>5} {:>6.2} {:>6.2} {:>5} {:>5} {:>6} {:>4} {:>6} {:>5} {:>5} {:>5} {:>6} {:>5} {:>4} {:>4} {:>5} {:>4} {:>4}",
            k,
            f.models.join(",").chars().take(24).collect::<String>(),
            f.driving,
            f.struck,
            f.worst_sink,
            f.worst_float,
            count(&f.stuck),
            count(&f.turned),
            f.off_road_frames,
            count(&f.through),
            count(&f.behind),
            count(&f.held),
            f.lane_end,
            f.lane_player,
            f.lane_other,
            f.traffic_hits,
            f.player_hits,
            count(&f.low),
            f.unsettled_frames,
            count(&f.fell),
            f.no_ground,
        ));
        for (what, list) in [
            ("sink", &f.sinks),
            ("float", &f.floats),
            ("stuck", &f.stuck),
            ("turned", &f.turned),
            ("off road", &f.off_road),
            ("through", &f.through),
            ("behind", &f.behind),
            ("held", &f.held),
            ("lane", &f.lane_lines),
            ("hit", &f.hit_lines),
            ("low", &f.low),
            ("struck float", &f.struck_float),
            ("unsettled", &f.unsettled),
            ("fell", &f.fell),
        ] {
            for line in list.iter().filter(|line| !line.is_empty()) {
                lines.push(format!("      car {k} {what}: {line}"));
            }
        }
    }
    lines
}

fn summary_line(sweep: &SpotSweep) -> String {
    let sum = |f: &dyn Fn(&Flags) -> usize| sweep.flags.iter().map(f).sum::<usize>();
    format!(
        "{}: shown {:.1}, placed {}, failed {}, struck {}, sink {} cars ({} frames), float {} cars ({} frames), stuck {}, turned {}, off road {} cars, through {}, behind {}, held {}, lanes {}+{}+{}, traffic hits {}, player hits {}, low {}, unsettled {} cars, fell {}, off every polygon {} (re-placed {}, out {}), under the ground {}, lost {} (stopped {})",
        sweep.label,
        sweep.shown,
        sweep.tally.placed,
        sweep.tally.failed,
        sweep.tally.struck,
        sum(&|f| usize::from(f.sink_frames > 0)),
        sum(&|f| f.sink_frames as usize),
        sum(&|f| usize::from(f.float_frames > 0)),
        sum(&|f| f.float_frames as usize),
        sum(&|f| f.stuck.len()),
        sum(&|f| f.turned.len()),
        sum(&|f| usize::from(f.off_road_frames > 0)),
        sum(&|f| f.through.len()),
        sum(&|f| f.behind.len()),
        sum(&|f| f.held.len()),
        sum(&|f| f.lane_end as usize),
        sum(&|f| f.lane_player as usize),
        sum(&|f| f.lane_other as usize),
        sum(&|f| f.traffic_hits as usize),
        sum(&|f| f.player_hits as usize),
        sum(&|f| f.low.len()),
        sum(&|f| usize::from(f.unsettled_frames > 0)),
        sum(&|f| f.fell.len()),
        sweep.off_seen,
        sweep.tally.no_ground[0],
        sweep.tally.no_ground[1],
        sweep.tally.under_ground,
        sweep.tally.lost[0],
        sweep.tally.lost[1],
    )
}

/// The traffic models as `main.rs`'s `load_traffic` makes them: their
/// boxes from their meshes, and each one's hull and rigid body.
fn load_models(globalb: &[u8]) -> (Vec<Model>, Vec<Option<(BodyShape, RigidBody)>>) {
    let mut models = traffic::models(globalb);
    let mut bodies = Vec::with_capacity(models.len());
    for model in &mut models {
        let geometry = game_file(&format!("nfsu2/CARS/{}/GEOMETRY.BIN", model.name));
        bodies.push(geometry.as_ref().and_then(|geometry| {
            let rigid = RigidBody::read(globalb, &model.name)?;
            let hulls = crate::car_hull::read_hulls(geometry);
            let hull = crate::car_hull::select_hull(&hulls, &model.name, None)?;
            Some((BodyShape::new(hull, rigid.cog), rigid))
        }));
        if model.caps.iter().all(|&cap| cap == 0) {
            continue;
        }
        if let Some(mesh) = geometry.as_ref().and_then(|geometry| {
            crate::traffic_models::build(&model.name, geometry, &model.wheels, &|_| {
                crate::world_semantics::WorldAlphaMode::OpaqueOrCutout
            })
            .ok()
        }) {
            model.half = std::array::from_fn(|axis| 0.5 * (mesh.high[axis] - mesh.low[axis]));
            model.centre = std::array::from_fn(|axis| 0.5 * (mesh.high[axis] + mesh.low[axis]));
        }
    }
    (models, bodies)
}

/// `TSWEEP_GROUND=x,y,z+x,y,z`: at each point the drivable section and
/// the record holding its collision, `world_ground::under`'s answer from a
/// fresh context and the drive grid's `top_at` under a ceiling 1 m over the
/// point, then every original ground polygon over the point in plan with
/// its record, height and flags (a probe, for a finding's evidence).
fn ground_probe(world: &RaceWorld, points: &str) {
    let record_of = |index: usize| {
        world.data.section_records.values().copied().find(|record| {
            world
                .data
                .section_records
                .iter()
                .find(|(_, r)| **r == *record)
                .and_then(|(section, _)| world.span(*section))
                .is_some_and(|span| span.contains(&index))
        })
    };
    for point in points.split('+') {
        let v: Vec<f32> = point.split(',').filter_map(|n| n.parse().ok()).collect();
        let [x, y, z] = v[..] else {
            continue;
        };
        let sections = &world.data.sections;
        let drivable = sections.at([x, y]);
        let collision = drivable.map(|d| sections.collision_section(d));
        let span = collision.and_then(|c| world.span(c));
        let record = collision.and_then(|c| world.data.section_records.get(&c).copied());
        let mut recent = Recent::default();
        let under = ground_under(world, &mut recent, [x, y, z]);
        let top = world.drive.top_at(&world.triangles, [x, y], z + 1.0);
        println!(
            "ground at {x:.1} {y:.1} {z:.2}: drivable {drivable:?} collision {collision:?} record {record:?} span {span:?}; under {under:?}; top_at {top:?}"
        );
        for (index, triangle) in world.triangles.iter().enumerate() {
            if !crate::region_geometry::is_original_ground(triangle) {
                continue;
            }
            let Some(h) = crate::surface_height::triangle_height_at_xy(&triangle.p, [x, y]) else {
                continue;
            };
            println!(
                "  triangle {index} record {:?} height {h:.2} flags {:04X} surface {} in span {}",
                record_of(index),
                triangle.collision_flags,
                triangle.collision_surface,
                span.as_ref().is_some_and(|s| s.contains(&index)),
            );
        }
    }
}

/// The sweep. `#[ignore]`d: minutes of traffic at every Teleport target.
#[test]
#[ignore]
fn traffic_sweep() {
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    let seconds: f32 = std::env::var("TSWEEP_SECONDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(120.0);
    let only: Option<Vec<usize>> = std::env::var("TSWEEP_SPOTS").ok().map(|list| {
        list.split(',')
            .filter_map(|n| n.trim().parse().ok())
            .collect()
    });
    let modes: Vec<Mode> = match std::env::var("TSWEEP_MODE").as_deref() {
        Ok("parked") => vec![Mode::Parked],
        Ok("driven") => vec![Mode::Driven],
        _ => vec![Mode::Parked, Mode::Driven],
    };
    let threads: usize = std::env::var("SWEEP_THREADS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(4);
    let trace: Option<(Vec<usize>, f32, f32)> =
        std::env::var("TSWEEP_TRACE").ok().and_then(|text| {
            let mut parts = text.split(',').map(str::trim);
            Some((
                parts
                    .next()?
                    .split('+')
                    .filter_map(|k| k.parse().ok())
                    .collect(),
                parts.next()?.parse().ok()?,
                parts.next()?.parse().ok()?,
            ))
        });
    // Free roam's traffic is Bayview's alone (`main.rs`'s traffic source).
    let Some(data) = load_region(&crate::track_region::BAYVIEW) else {
        return;
    };
    let world = RaceWorld::new(&data, &crate::race_barriers::On::none());
    if let Ok(points) = std::env::var("TSWEEP_GROUND") {
        ground_probe(&world, &points);
        return;
    }
    if let Ok(routes) = std::env::var("TSWEEP_ROUTES") {
        // The named routes' points: place, height, widths, flags (a probe).
        let folder = data.region.routes;
        let network =
            Network::parse(&game_file(&format!("nfsu2/{folder}/RoutesFreeRoam.bin")).unwrap())
                .unwrap();
        for id in routes.split('+').filter_map(|r| r.parse::<u16>().ok()) {
            let Some(route) = network.route_index(id) else {
                continue;
            };
            let r = &network.routes[route];
            println!("route {id} ({}): lanes {:?}", r.name, r.lanes);
            for k in 0..r.count {
                let p = network.point(route, k).unwrap();
                let links: Vec<String> = p
                    .connections
                    .iter()
                    .filter_map(|&c| network.connections.get(usize::from(c)))
                    .map(|c| format!("to {}:{} flags {:08X}", c.to.0, c.to.1, c.flags))
                    .collect();
                println!(
                    "  {k}: {:.1} {:.1} {:.2} widths {:?} flags {:08X} offsets {:?} speeds {:?} fractions {:?} {links:?}",
                    p.position[0],
                    p.position[1],
                    p.position[2],
                    p.widths,
                    p.flags,
                    p.lane_offset,
                    p.lane_speed,
                    p.fractions,
                );
            }
        }
        return;
    }
    let (models, bodies) = load_models(&globalb);
    let jobs: Vec<(usize, Mode)> = crate::pause_menu::TELEPORTS
        .iter()
        .enumerate()
        .filter(|(k, _)| only.as_ref().is_none_or(|only| only.contains(k)))
        .flat_map(|(k, _)| modes.iter().map(move |&mode| (k, mode)))
        .collect();
    println!(
        "{} spots of {seconds:.0} s, free roam's traffic in {}",
        jobs.len(),
        data.region.name
    );
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<(usize, String)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(k, mode)) = jobs.get(at) else {
                    break;
                };
                let target = &crate::pause_menu::TELEPORTS[k];
                let swept = sweep_spot(
                    &globalb,
                    &data,
                    &world,
                    &bodies,
                    &models,
                    target,
                    mode,
                    seconds,
                    trace.clone(),
                );
                let summary = swept.as_ref().map_or_else(
                    || format!("{} {:?}: not swept", target.name, mode),
                    summary_line,
                );
                if let Some(swept) = swept.as_ref() {
                    println!("{}", print_spot(swept).join("\n"));
                }
                results.lock().unwrap().push((at, summary));
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(k, _)| *k);
    println!(
        "\n==== the traffic sweep: {} spots, drawn walls {} ====",
        results.len(),
        if std::env::var_os("TSWEEP_DRAWN_WALLS").is_some() {
            "met (Everyone)"
        } else {
            "left out (Racers only)"
        }
    );
    for (_, summary) in &results {
        println!("{summary}");
    }
}
