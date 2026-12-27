//! The sweep of the original's upright faces it does not flag as walls
//! (`region_geometry::is_original_face`): the pillars under the freeway's
//! deck, the dividers, the docks' edges, the kerbs' risers. The original's
//! collision takes them (`0x5E0D30` lists every polygon of group 0,
//! `0x5AE930` gates by reach alone, `0x5AA070` and `0x593980` refuse none by
//! its class), the port's since 2026-12-26. What do they change on a road?
//!
//! - **faces**: each once, its copies in the neighbours' records counted
//!   with it: its class, the side its normal looks to and the ground on
//!   either side;
//! - **slid**: a stock car's hull carried along every road of free roam's
//!   and of every race's files, both ways, on lines across the road's whole
//!   width, at several speeds, on the ground its four wheels find: each
//!   frame's contact made with the faces and without, and every difference
//!   kept by the face it came from;
//! - **driven**: the player's own physics driven along the lines that pass
//!   within a car's width of a face, with the faces and without: where the
//!   two part, the speed lost, the car thrown, turned over or stopped.
//!
//! - **struck**: the same physics driven at every face a car can stand
//!   before, across its width, past both its corners and aslant, with the
//!   faces and without, and at the flagged walls of the same size beside
//!   them: through it or not, the most a frame moves the car past its own
//!   speed, thrown up, turned over.
//!
//! A line far from every face meets the same polygons either way, so only
//! the stretches within [`NEAR`] of one are walked.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive upright_sweep -- --ignored --nocapture`
//! (`UPRIGHT_PARTS=faces,struck,slid,driven`; `SWEEP_THREADS=n`, 8 by default;
//! `UPRIGHT_CAR=NAME`, the 240SX by default; `UPRIGHT_REGION=L4RB`, Bayview
//! by default; `UPRIGHT_AT=x,y,reach` lists the
//! original's polygons about a place; `UPRIGHT_TRACE=n` prints face n's
//! contacts; `UPRIGHT_ALL=1` every struck run and not the 20 worst of a kind;
//! `UPRIGHT_PATHS=file` drives the paths of that file again and nothing else).
//! The cook is the build's (`racer_sweep::cooked_files`).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::chassis_contact::{ContactWorld, Polygon, PortBody};
use crate::original_ground::Recent;
use crate::player_physics::{original_wheel_heights, wheel_surfaces, WheelQueryStats};
use crate::player_sweep::PlayerCar;
use crate::race_barriers::setup_names;
use crate::racer_sweep::{contact_world, game_file, load_region, RaceWorld};
use crate::region_geometry::is_original_face;
use crate::test_track::Mode;
use crate::traffic_lanes::Network;
use crate::vita_vehicle::{self, DriveInput, VehicleState};

/// How far from a face, in plan, a line is still walked, metres.
const NEAR: f32 = 6.0;
const CELL: f32 = 8.0;
/// The lines across a road, as shares of its half width on their side.
const SHARES: [f32; 11] = [0.0, -0.2, 0.2, -0.4, 0.4, -0.6, 0.6, -0.8, 0.8, -1.0, 1.0];
/// The slides' speeds, metres a second: 29 to 216 km/h.
const SPEEDS: [f32; 4] = [8.0, 20.0, 40.0, 60.0];
const DT: f32 = 1.0 / 60.0;

/// One face of the original's, its copies in the neighbours' records as one.
struct Face {
    polygon: Polygon,
    records: Vec<usize>,
    low: f32,
    high: f32,
}

impl Face {
    fn centre(&self) -> [f32; 3] {
        let n = self.polygon.count as f32;
        std::array::from_fn(|k| {
            self.polygon.slots[..self.polygon.count]
                .iter()
                .map(|p| p[k])
                .sum::<f32>()
                / n
        })
    }

    /// How far `p` is from it in plan, by its bounds.
    fn off(&self, p: [f32; 2]) -> f32 {
        let gap = |k: usize| {
            (self.polygon.min[k] - p[k])
                .max(p[k] - self.polygon.max[k])
                .max(0.0)
        };
        gap(0).hypot(gap(1))
    }

    fn describe(&self) -> String {
        let c = self.centre();
        let n = self.polygon.normal;
        format!(
            "flags {:04X} records {:?} at [{:.1}, {:.1}] {:.2} m tall, z {:.1}..{:.1} normal [{:.2}, {:.2}, {:.2}] {:.1} x {:.1} m",
            self.polygon.flags,
            self.records,
            c[0],
            c[1],
            stature(&self.polygon),
            self.low,
            self.high,
            n[0],
            n[1],
            n[2],
            self.polygon.max[0] - self.polygon.min[0],
            self.polygon.max[1] - self.polygon.min[1],
        )
    }
}

/// The faces of a world and where they are.
struct FaceMap {
    faces: Vec<Face>,
    /// Each triangle of a face, to it.
    of: HashMap<usize, usize>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

impl FaceMap {
    fn of(world: &RaceWorld) -> FaceMap {
        let indices: Vec<usize> = (0..world.triangles.len())
            .filter(|&index| is_original_face(&world.triangles[index]))
            .collect();
        let mut polygons = Vec::new();
        Polygon::collect(&world.triangles, &indices, &mut polygons);
        let mut faces = Vec::<Face>::new();
        let mut of = HashMap::new();
        let mut known = HashMap::<Vec<i32>, usize>::new();
        for polygon in polygons {
            // A quad with a half a wheel stands on was met before.
            let first = &world.triangles[polygon.key];
            let halves = [Some(first), world.triangles.get(polygon.key + 1)];
            if polygon.count == 4
                && halves.iter().flatten().any(|half| {
                    half.collision_flags == first.collision_flags
                        && !is_original_face(half)
                        && half.p[0] == first.p[0]
                        && half.p[1] == first.p[2]
                })
            {
                continue;
            }
            let place: Vec<i32> = polygon.slots[..polygon.count]
                .iter()
                .flat_map(|p| p.map(|v| (v * 256.0).round() as i32))
                .collect();
            let at = *known.entry(place).or_insert_with(|| {
                let heights = polygon.slots[..polygon.count].iter().map(|p| p[2]);
                faces.push(Face {
                    records: Vec::new(),
                    low: heights.clone().fold(f32::MAX, f32::min),
                    high: heights.fold(f32::MIN, f32::max),
                    polygon: polygon.clone(),
                });
                faces.len() - 1
            });
            faces[at].records.extend(world.record_of(polygon.key));
            of.insert(polygon.key, at);
            if polygon.count == 4 {
                of.insert(polygon.key + 1, at);
            }
        }
        let mut cells = HashMap::<(i32, i32), Vec<usize>>::new();
        for (at, face) in faces.iter().enumerate() {
            let cell = |v: f32| (v / CELL).floor() as i32;
            for x in cell(face.polygon.min[0] - NEAR)..=cell(face.polygon.max[0] + NEAR) {
                for y in cell(face.polygon.min[1] - NEAR)..=cell(face.polygon.max[1] + NEAR) {
                    cells.entry((x, y)).or_default().push(at);
                }
            }
        }
        FaceMap { faces, of, cells }
    }

    /// The faces within [`NEAR`] of `p` a car on the ground at its height
    /// could reach.
    fn near(&self, p: [f32; 3]) -> impl Iterator<Item = usize> + '_ {
        let cell = |v: f32| (v / CELL).floor() as i32;
        self.cells
            .get(&(cell(p[0]), cell(p[1])))
            .into_iter()
            .flatten()
            .copied()
            .filter(move |&at| {
                let face = &self.faces[at];
                face.off([p[0], p[1]]) < NEAR && face.low < p[2] + 4.0 && face.high > p[2] - 3.0
            })
    }
}

/// A line along a road: its points a metre apart or nearer, what road.
struct Way {
    name: String,
    share: f32,
    points: Vec<[f32; 3]>,
    along: Vec<f32>,
}

impl Way {
    fn new(name: String, share: f32, points: Vec<[f32; 3]>) -> Way {
        let mut along = vec![0.0f32];
        for pair in points.windows(2) {
            let step = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            along.push(along[along.len() - 1] + step);
        }
        Way {
            name,
            share,
            points,
            along,
        }
    }

    fn total(&self) -> f32 {
        self.along[self.along.len() - 1]
    }

    fn back(&self) -> Way {
        let mut points = self.points.clone();
        points.reverse();
        Way::new(format!("{} back", self.name), self.share, points)
    }

    /// The place and the way at `s` along.
    fn at(&self, s: f32) -> ([f32; 3], [f32; 2]) {
        let k = self
            .along
            .partition_point(|&a| a <= s)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[k - 1], self.points[k]);
        let len = (self.along[k] - self.along[k - 1]).max(1e-4);
        let t = ((s - self.along[k - 1]) / len).clamp(0.0, 1.0);
        (
            std::array::from_fn(|h| a[h] + t * (b[h] - a[h])),
            [(b[0] - a[0]) / len, (b[1] - a[1]) / len],
        )
    }
}

/// Every line of `network`'s roads not yet in `seen`, by its points.
fn ways(network: &Network, what: &str, seen: &mut HashSet<Vec<i32>>) -> Vec<Way> {
    let mut out = Vec::new();
    for route in &network.routes {
        let points = &network.points[route.first..route.first + route.count];
        for run in [points] {
            if run.len() < 2 {
                continue;
            }
            let key: Vec<i32> = run
                .iter()
                .flat_map(|p| {
                    [
                        p.position[0],
                        p.position[1],
                        p.position[2],
                        p.widths[0],
                        p.widths[1],
                    ]
                })
                .map(|v| (v * 16.0).round() as i32)
                .collect();
            if !seen.insert(key) {
                continue;
            }
            for share in SHARES {
                let line = run
                    .iter()
                    .map(|p| {
                        let offset = share * p.widths[usize::from(share > 0.0)];
                        [
                            p.position[0] + p.tangent[1] * offset,
                            p.position[1] - p.tangent[0] * offset,
                            p.position[2],
                        ]
                    })
                    .collect();
                let way = Way::new(
                    format!("{what} {} (kind {})", route.name, route.kind),
                    share,
                    line,
                );
                if way.total() > 1.0 {
                    out.push(way);
                }
            }
        }
    }
    out
}

fn seen_at(world: &RaceWorld, recent: &RefCell<Recent>, p: [f32; 3]) -> Option<f32> {
    crate::world_ground::original_height(
        &world.triangles,
        &world.drive,
        &mut recent.borrow_mut(),
        Some(&world.data.sections),
        &|section| world.span(section),
        p,
    )
}

/// How far behind a face's middle a flagged wall that faces the same car
/// stands, half a metre over `foot`: the wall the car met without the face
/// (0 in its plane, less than 0 before it).
fn wall_behind(world: &RaceWorld, face: &Face, foot: f32) -> Option<f32> {
    let c = face.centre();
    let n = face.polygon.normal;
    let flat = n[0].hypot(n[1]).max(1e-3);
    let at = |d: f32| [c[0] - n[0] / flat * d, c[1] - n[1] / flat * d, foot + 0.5];
    let mut from = -1.0f32;
    while from < 6.0 {
        if let Some((_, hit, false)) = world.wall_crossed(at(from), at(from + 0.25)) {
            return Some(-((hit[0] - c[0]) * n[0] + (hit[1] - c[1]) * n[1]) / flat);
        }
        from += 0.25;
    }
    None
}

/// Whether a car at `p` is over a section whose collision `face` is in.
fn own_record(world: &RaceWorld, p: [f32; 2], face: &Face) -> bool {
    let sections = &world.data.sections;
    let Some(record) = sections
        .at(p)
        .map(|section| sections.collision_section(section))
        .and_then(|section| world.data.section_records.get(&section))
    else {
        return false;
    };
    face.records.contains(record)
}

/// Every polygon of the original's about a place (`UPRIGHT_AT=x,y,reach`).
fn around(world: &RaceWorld, map: &FaceMap) {
    let Some(at) = std::env::var("UPRIGHT_AT").ok() else {
        return;
    };
    let at: Vec<f32> = at.split(',').filter_map(|v| v.parse().ok()).collect();
    let [x, y, reach] = at[..] else {
        return;
    };
    let section = world.data.sections.at([x, y]);
    println!(
        "at [{x}, {y}]: section {section:?}, collision in record {:?}",
        section
            .map(|s| world.data.sections.collision_section(s))
            .and_then(|s| world.data.section_records.get(&s))
    );
    let indices: Vec<usize> = (0..world.triangles.len())
        .filter(|&index| {
            let t = &world.triangles[index];
            let bound = |k: usize, high: bool| {
                let all = t.p.iter().map(|p| p[k]);
                if high {
                    all.fold(f32::MIN, f32::max)
                } else {
                    all.fold(f32::MAX, f32::min)
                }
            };
            t.original_collision
                && bound(0, false) < x + reach
                && bound(0, true) > x - reach
                && bound(1, false) < y + reach
                && bound(1, true) > y - reach
        })
        .collect();
    let mut polygons = Vec::new();
    Polygon::collect(&world.triangles, &indices, &mut polygons);
    for polygon in &polygons {
        println!(
            "NEAR record {:?} flags {:04X} surface {} normal {:.2?} face {:?} {:.1?}",
            world.record_of(polygon.key),
            polygon.flags,
            world.triangles[polygon.key].collision_surface,
            polygon.normal,
            map.of.get(&polygon.key),
            &polygon.slots[..polygon.count]
        );
    }
}

/// The model's place on the ground its wheels find about `p`, its nose along
/// `way`: origin, heading, pitch, roll.
fn stood(
    world: &RaceWorld,
    recent: &RefCell<Recent>,
    car: &PlayerCar,
    p: [f32; 3],
    way: [f32; 2],
) -> Option<([f32; 3], f32, f32, f32)> {
    let config = &car.configs[&(Mode::Circuit as u8)];
    let mut heights = [0.0f32; 4];
    for (height, wheel) in heights.iter_mut().zip(&config.wheels) {
        let at = [
            p[0] + way[0] * wheel.x - way[1] * wheel.y,
            p[1] + way[1] * wheel.x + way[0] * wheel.y,
            p[2] + 1.0,
        ];
        *height = seen_at(world, recent, at)?;
        // A wheel over another level: no car stands so.
        if (*height - p[2]).abs() > 1.0 {
            return None;
        }
    }
    let mean = |test: &dyn Fn(usize) -> bool, of: &dyn Fn(usize) -> f32| {
        let all: Vec<f32> = (0..4).filter(|&k| test(k)).map(of).collect();
        all.iter().sum::<f32>() / all.len().max(1) as f32
    };
    let height = |k: usize| heights[k];
    let x = |k: usize| config.wheels[k].x;
    let y = |k: usize| config.wheels[k].y;
    let (front, rear) = (|k: usize| x(k) > 0.0, |k: usize| x(k) <= 0.0);
    let (left, right) = (|k: usize| y(k) > 0.0, |k: usize| y(k) <= 0.0);
    let pitch = ((mean(&front, &height) - mean(&rear, &height))
        / (mean(&front, &x) - mean(&rear, &x)))
    .atan();
    let roll = ((mean(&left, &height) - mean(&right, &height))
        / (mean(&left, &y) - mean(&right, &y)))
    .atan();
    let middle = heights.iter().sum::<f32>() / 4.0;
    Some((
        [p[0], p[1], middle + car.ground_offset],
        way[1].atan2(way[0]),
        pitch,
        roll,
    ))
}

/// What a face did to the cars slid by it.
#[derive(Clone, Debug, Default)]
struct Slid {
    frames: usize,
    passes: usize,
    /// The most a frame's contact took off the speed and off the way up,
    /// and how far it moved the car, against the same frame without it.
    slowed: f32,
    thrown: f32,
    moved: f32,
    /// The least offset from the road's line, as a share.
    inner: f32,
    /// Frames whose car stood on a section whose collision is in another
    /// record (`0x5E68D0` lists one section's polygons): the original has
    /// no such contact.
    foreign: usize,
    worst: String,
    roads: HashSet<String>,
    foot: f32,
}

/// A hull along `way` at `speed`; each frame made both ways.
fn slide(
    world: &RaceWorld,
    map: &FaceMap,
    car: &PlayerCar,
    contacts: &mut [ContactWorld; 2],
    way: &Way,
    speed: f32,
    met: &mut BTreeMap<usize, Slid>,
) -> usize {
    let recent = RefCell::new(Recent::default());
    let mut frames = 0;
    let mut last = None::<([f32; 3], f32, f32, f32)>;
    let mut passed = HashSet::new();
    let mut s = 0.0f32;
    while s < way.total() {
        let (p, tangent) = way.at(s);
        if map.near(p).next().is_none() {
            last = None;
            s += (speed * DT).max(1.0);
            continue;
        }
        let ground = seen_at(world, &recent, [p[0], p[1], p[2] + 1.0]).unwrap_or(p[2]);
        let Some(pose) = stood(world, &recent, car, [p[0], p[1], ground], tangent) else {
            last = None;
            s += speed * DT;
            continue;
        };
        let Some(from) = last.replace(pose) else {
            for contact in contacts.iter_mut() {
                contact.clear();
            }
            s += speed * DT;
            continue;
        };
        let turn = (pose.1 - from.1 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        // A step in the line (a road's bend, a level's change) is no car's.
        if turn.abs() > 0.2 || (pose.0[2] - from.0[2]).abs() > 0.5 {
            for contact in contacts.iter_mut() {
                contact.clear();
            }
            s += speed * DT;
            continue;
        }
        let velocity: [f32; 3] = std::array::from_fn(|k| (pose.0[k] - from.0[k]) / DT);
        let body = |pose: ([f32; 3], f32, f32, f32)| PortBody {
            origin: pose.0,
            heading: pose.1,
            pitch: pose.2,
            roll: pose.3,
            yaw_rate: 0.0,
            pitch_rate: 0.0,
            roll_rate: 0.0,
            origin_velocity: velocity,
            wheels_in_contact: 4,
            previous_contacts: 4,
        };
        frames += 1;
        let mut out = Vec::new();
        for (contact, faces) in contacts.iter_mut().zip([false, true]) {
            contact.event_log = Some(Vec::new());
            contact.begin_step(&body(from), DT);
            let step = contact.step(&body(pose), &world.triangles, &mut |low, high, _, out| {
                crate::region_geometry::gather_contact(
                    &world.collision,
                    &world.surface,
                    low,
                    high,
                    false,
                    out,
                );
                if !faces {
                    out.retain(|&index| !is_original_face(&world.triangles[index]));
                }
            });
            out.push((step, contact.event_log.take().unwrap_or_default()));
        }
        let (without, with) = (&out[0].0.body, &out[1].0.body);
        let size = |v: [f32; 3]| v[0].hypot(v[1]);
        let slowed = size(without.origin_velocity) - size(with.origin_velocity);
        let thrown = with.origin_velocity[2] - without.origin_velocity[2];
        let moved = (0..3)
            .map(|k| (with.origin[k] - without.origin[k]).powi(2))
            .sum::<f32>()
            .sqrt();
        for line in &out[1].1 {
            let key: Option<usize> = line
                .split_once(" poly ")
                .and_then(|(_, rest)| rest.split(' ').next()?.parse().ok());
            let Some(&at) = key.and_then(|key| map.of.get(&key)) else {
                continue;
            };
            let slid = met.entry(at).or_insert_with(|| Slid {
                inner: 9.0,
                foot: ground,
                ..Slid::default()
            });
            if std::env::var("UPRIGHT_TRACE").is_ok_and(|n| n.parse() == Ok(at)) && slid.frames < 6
            {
                println!(
                    "TRACE {at} {} share {} {speed} m/s pose {pose:.2?} from {from:.2?}",
                    way.name, way.share
                );
                for (what, out) in ["off", "on"].iter().zip(&out) {
                    println!(
                        "  {what} -> {:.2?} v {:.2?}",
                        out.0.body.origin, out.0.body.origin_velocity
                    );
                    for line in &out.1 {
                        println!("    {line}");
                    }
                }
            }
            slid.frames += 1;
            slid.foreign += usize::from(!own_record(world, [pose.0[0], pose.0[1]], &map.faces[at]));
            slid.passes += usize::from(passed.insert(at));
            slid.inner = slid.inner.min(way.share.abs());
            slid.roads
                .insert(way.name.split(' ').nth(1).unwrap_or_default().to_string());
            if slowed.abs() + thrown.abs() + moved
                > slid.slowed.abs() + slid.thrown.abs() + slid.moved
                || slid.worst.is_empty()
            {
                (slid.slowed, slid.thrown, slid.moved) = (slowed, thrown, moved);
                slid.foot = ground;
                slid.worst = format!(
                    "{} share {} at {speed:.0} m/s, [{:.1}, {:.1}, {ground:.1}] heading {:.2}",
                    way.name, way.share, p[0], p[1], pose.1
                );
            }
        }
        s += speed * DT;
    }
    frames
}

/// A drive past a face, one way.
#[derive(Clone, Debug, Default)]
struct Driven {
    trail: Vec<[f32; 3]>,
    slowest: f32,
    end_speed: f32,
    climbed: f32,
    tipped: f32,
    done: bool,
    faces: Vec<usize>,
    walls: usize,
    /// The most a frame moved the car past what its speed carries it, and
    /// where that frame began.
    jump: f32,
    jumped_at: [f32; 3],
    /// The most polygons a step's gather gave the contact
    /// (`chassis_contact::MAX_CANDIDATES` is the original's cap).
    listed: u32,
    /// The longest with no wheel down, seconds.
    aloft: f32,
}

/// The player's physics (`main.rs`'s step with the original's chassis
/// contact) from `from` along `way` to `to`, holding `pace`.
fn drive(
    world: &RaceWorld,
    map: &FaceMap,
    car: &PlayerCar,
    contact: &mut ContactWorld,
    faces: bool,
    way: &Way,
    [from, to]: [f32; 2],
    pace: f32,
) -> Option<Driven> {
    let config = &car.configs[&(Mode::Circuit as u8)];
    let recent = RefCell::new(Recent::default());
    let (p, tangent) = way.at(from);
    let floor = seen_at(world, &recent, [p[0], p[1], p[2] + 1.0])?;
    let mut vehicle = VehicleState::at(floor, tangent[1].atan2(tangent[0]), config.idle_rpm);
    vehicle.longitudinal_speed = pace;
    for (rotation, wheel) in vehicle.wheel_rotation.iter_mut().zip(&config.wheels) {
        rotation.angular_velocity = pace / wheel.radius.max(0.1);
    }
    let mut position = [p[0], p[1]];
    let mut wheel_recent = Recent::default();
    let mut hints = [None::<usize>; 4];
    let mut stats = WheelQueryStats::default();
    let span = |section: u16| world.span(section);
    // Set down on the ground as it lies: level on a slope, the wheels it
    // stands in throw the car before it meets anything.
    let under = original_wheel_heights(
        &world.triangles,
        &world.drive,
        position,
        &vehicle,
        config,
        &mut wheel_recent,
        &mut stats,
        Some(&world.data.sections),
        &mut hints,
        &span,
    );
    if let [Some(a), Some(b), Some(c), Some(d)] = under {
        let z = [a, b, c, d];
        let slope = |axis: fn(&crate::vita_vehicle::WheelConfig) -> f32| {
            let mean = config.wheels.iter().map(axis).sum::<f32>() / 4.0;
            let (mut rise, mut run) = (0.0f32, 0.0f32);
            for (z, wheel) in z.iter().zip(&config.wheels) {
                rise += z * (axis(wheel) - mean);
                run += (axis(wheel) - mean).powi(2);
            }
            rise / run
        };
        vehicle.pitch = slope(|w| w.x).atan();
        vehicle.roll = slope(|w| w.y).atan();
        vehicle.z += z.iter().sum::<f32>() / 4.0 - floor;
    }
    let mut previous_wheels = 4usize;
    contact.clear();
    let mut off_ground = 0.0f32;
    let mut out = Driven {
        slowest: f32::MAX,
        ..Driven::default()
    };
    let mut progress = from;
    let h = 1.0 / 120.0;
    let cap = ((to - from) / pace * 3.0 + 3.0) / DT;
    for _ in 0..cap as usize {
        // The nearest place on the line about the last.
        let mut best = (f32::MAX, progress);
        let mut s = progress - 2.0;
        while s < progress + 4.0 {
            let (q, _) = way.at(s);
            let d = (q[0] - position[0]).hypot(q[1] - position[1]);
            if d < best.0 {
                best = (d, s);
            }
            s += 0.25;
        }
        progress = best.1;
        if progress >= to {
            out.done = true;
            break;
        }
        let look = (0.5 * vehicle.longitudinal_speed.abs() + 6.0).clamp(8.0, 30.0);
        let (target, _) = way.at(progress + look);
        let (sin, cos) = vehicle.heading.sin_cos();
        let d = [target[0] - position[0], target[1] - position[1]];
        let local = [cos * d[0] + sin * d[1], -sin * d[0] + cos * d[1]];
        let error = pace - vehicle.longitudinal_speed;
        let input = DriveInput {
            throttle: (0.4 * error).clamp(0.0, 1.0),
            brake_reverse: (-0.3 * (error + 1.5)).clamp(0.0, 1.0),
            steer: (2.5 * local[1].atan2(local[0])).clamp(-1.0, 1.0),
            ..DriveInput::default()
        };
        let (began, went) = (position, vehicle.speed());
        contact.event_log = Some(Vec::new());
        let mut budget = crate::chassis_contact::EventBudget::frame();
        for _ in 0..2 {
            let heights = original_wheel_heights(
                &world.triangles,
                &world.drive,
                position,
                &vehicle,
                config,
                &mut wheel_recent,
                &mut stats,
                Some(&world.data.sections),
                &mut hints,
                &span,
            );
            vehicle.wheel_surfaces = wheel_surfaces(
                &world.surface,
                &world.triangles,
                position,
                &vehicle,
                config,
                heights,
            );
            let body = |vehicle: &VehicleState, position: [f32; 2]| {
                let velocity = vehicle.origin_velocity(config.yaw_centre());
                PortBody {
                    origin: [position[0], position[1], vehicle.z + car.ground_offset],
                    heading: vehicle.heading,
                    pitch: vehicle.pitch,
                    roll: vehicle.roll,
                    yaw_rate: vehicle.yaw_rate,
                    pitch_rate: vehicle.pitch_rate,
                    roll_rate: vehicle.roll_rate,
                    origin_velocity: [velocity[0], velocity[1], vehicle.vertical_speed],
                    wheels_in_contact: vehicle.wheels_in_contact(),
                    previous_contacts: previous_wheels,
                }
            };
            contact.begin_step(&body(&vehicle, position), h);
            vita_vehicle::step_over(
                &mut vehicle,
                config,
                input,
                heights,
                &mut |vehicle, moved| {
                    original_wheel_heights(
                        &world.triangles,
                        &world.drive,
                        [position[0] + moved[0], position[1] + moved[1]],
                        vehicle,
                        config,
                        &mut wheel_recent,
                        &mut stats,
                        Some(&world.data.sections),
                        &mut hints,
                        &span,
                    )
                },
                h,
            );
            let velocity = vehicle.origin_velocity(config.yaw_centre());
            position[0] += velocity[0] * h;
            position[1] += velocity[1] * h;
            let step = contact.step_within(
                &body(&vehicle, position),
                &world.triangles,
                &mut |low, high, _, out| {
                    crate::region_geometry::gather_contact(
                        &world.collision,
                        &world.surface,
                        low,
                        high,
                        false,
                        out,
                    );
                    if !faces {
                        out.retain(|&index| !is_original_face(&world.triangles[index]));
                    }
                },
                &mut budget,
            );
            out.listed = out
                .listed
                .max(step.stats.candidates / (step.stats.events as u32 + 1));
            if step.stats.events > 0 {
                position = [step.body.origin[0], step.body.origin[1]];
                vehicle.z = step.body.origin[2] - car.ground_offset;
                vehicle.heading = step.body.heading;
                vehicle.pitch = step.body.pitch;
                vehicle.roll = step.body.roll;
                vehicle.yaw_rate = step.body.yaw_rate;
                vehicle.pitch_rate = step.body.pitch_rate;
                vehicle.roll_rate = step.body.roll_rate;
                let (sin, cos) = vehicle.heading.sin_cos();
                let v = step.body.origin_velocity;
                vehicle.longitudinal_speed = cos * v[0] + sin * v[1];
                vehicle.lateral_speed =
                    (-sin * v[0] + cos * v[1]) + vehicle.yaw_rate * config.yaw_centre();
                vehicle.vertical_speed = v[2];
                out.walls += step.stats.wall_hits as usize;
            }
            previous_wheels = vehicle.wheels_in_contact();
            off_ground = if previous_wheels == 0 {
                off_ground + h
            } else {
                0.0
            };
            out.aloft = out.aloft.max(off_ground);
        }
        for line in contact.event_log.take().unwrap_or_default() {
            let at = line
                .split_once(" poly ")
                .and_then(|(_, rest)| rest.split(' ').next()?.parse::<usize>().ok())
                .and_then(|key| map.of.get(&key));
            if let Some(&at) = at {
                if !out.faces.contains(&at) {
                    out.faces.push(at);
                }
            }
        }
        let jump =
            (position[0] - began[0]).hypot(position[1] - began[1]) - went.max(vehicle.speed()) * DT;
        if jump > out.jump {
            out.jump = jump;
            out.jumped_at = [began[0], began[1], vehicle.z];
        }
        out.trail.push([position[0], position[1], vehicle.z]);
        out.slowest = out.slowest.min(vehicle.speed());
        out.climbed = out.climbed.max(vehicle.vertical_speed);
        out.tipped = out.tipped.max(vehicle.pitch.abs().max(vehicle.roll.abs()));
        out.end_speed = vehicle.speed();
    }
    Some(out)
}

/// How tall an upright polygon stands, on the mean along its foot: a kerb's
/// riser along a slope spans the slope's height and stands 10 cm.
fn stature(polygon: &Polygon) -> f32 {
    let slots = &polygon.slots[..polygon.count];
    let area: f32 = (2..slots.len())
        .map(|k| {
            let [a, b, c] = [slots[0], slots[k - 1], slots[k]];
            let u: [f32; 3] = std::array::from_fn(|h| b[h] - a[h]);
            let v: [f32; 3] = std::array::from_fn(|h| c[h] - a[h]);
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            n.iter().map(|x| x * x).sum::<f32>().sqrt() / 2.0
        })
        .sum();
    area / (polygon.max[0] - polygon.min[0])
        .hypot(polygon.max[1] - polygon.min[1])
        .max(1e-3)
}

/// The faces lower than this are kerbs, metres.
const KERB: f32 = 0.3;

/// One run at a face: over its foot's line at `off` from its middle, `turn`
/// off its normal.
struct Run {
    face: usize,
    way: Way,
    pace: f32,
    off: f32,
    turn: f32,
    /// The way's length to the face.
    reach: f32,
}

/// The runs at `polygons`, from the side each looks to, where the ground
/// carries a car up to it: across its width and past both ends, straight and
/// aslant, at three speeds.
fn runs(world: &RaceWorld, polygons: &[Polygon]) -> Vec<Run> {
    let recent = RefCell::new(Recent::default());
    let mut out = Vec::new();
    for (face, polygon) in polygons.iter().enumerate() {
        let slots = &polygon.slots[..polygon.count];
        let flat = polygon.normal[0].hypot(polygon.normal[1]).max(1e-3);
        let n = [polygon.normal[0] / flat, polygon.normal[1] / flat];
        let u = [-n[1], n[0]];
        let across = |p: &[f32; 3]| p[0] * u[0] + p[1] * u[1];
        let (left, right) = (
            slots.iter().map(across).fold(f32::MAX, f32::min),
            slots.iter().map(across).fold(f32::MIN, f32::max),
        );
        let low = slots.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
        let high = slots.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        let on = slots[0][0] * n[0] + slots[0][1] * n[1];
        let place = |a: f32, d: f32| [u[0] * a + n[0] * (on + d), u[1] * a + n[1] * (on + d)];
        let middle = place((left + right) / 2.0, 1.5);
        let Some(foot) = seen_at(
            world,
            &recent,
            [middle[0], middle[1], low.max(-900.0) + 1.0],
        ) else {
            continue;
        };
        if low > foot + 0.6 || high < foot + if stature(polygon) < KERB { 0.03 } else { 0.5 } {
            continue;
        }
        let half = (right - left) / 2.0;
        for off in [
            -half - 0.9,
            -half - 0.4,
            -half + 0.1,
            -half * 0.5,
            0.0,
            half * 0.5,
            half - 0.1,
            half + 0.4,
            half + 0.9,
        ] {
            let at = place((left + right) / 2.0 + off, 0.0);
            for turn in [0.0f32, -0.5, 0.5, -1.0, 1.0] {
                let (sine, cosine) = turn.sin_cos();
                let to = [
                    -(n[0] * cosine - n[1] * sine),
                    -(n[0] * sine + n[1] * cosine),
                ];
                // Back along the way while the ground goes on.
                let (mut back, mut height) = (1.5f32, foot);
                let mut points = vec![[at[0], at[1], foot]];
                while back < 30.0 {
                    let p = [at[0] - to[0] * back, at[1] - to[1] * back];
                    let Some(ground) = seen_at(world, &recent, [p[0], p[1], height + 1.0])
                        .filter(|ground| (ground - height).abs() < 0.4)
                    else {
                        break;
                    };
                    points.push([p[0], p[1], ground]);
                    height = ground;
                    back += 1.0;
                }
                if points.len() < 12 {
                    continue;
                }
                points.pop();
                points.reverse();
                points.push([at[0] + to[0] * 15.0, at[1] + to[1] * 15.0, foot]);
                for pace in [10.0f32, 25.0, 45.0] {
                    let way = Way::new(String::new(), 0.0, points.clone());
                    out.push(Run {
                        face,
                        reach: way.total() - 15.0,
                        way,
                        pace,
                        off,
                        turn,
                    });
                }
            }
        }
    }
    out
}

/// What the runs at one kind of face came to.
#[derive(Clone, Debug, Default)]
struct Struck {
    runs: usize,
    met: usize,
    through: usize,
    jumps: [usize; 3],
    thrown: usize,
    turned: usize,
    listed: u32,
    lines: Vec<(f32, String)>,
}

/// The player's physics at `polygons`, with the faces or without.
fn strike(
    world: &RaceWorld,
    map: &FaceMap,
    car: &PlayerCar,
    globalb: &[u8],
    name: &str,
    threads: usize,
    polygons: &[Polygon],
    faces: bool,
) -> Struck {
    let runs = runs(world, polygons);
    let next = AtomicUsize::new(0);
    let total = Mutex::new(Struck::default());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut contact = contact_world(globalb, name).expect("a hull");
                let mut sum = Struck::default();
                while let Some(run) = runs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let ends = [0.0, run.way.total() - 0.5];
                    let Some(out) = drive(
                        world,
                        map,
                        car,
                        &mut contact,
                        faces,
                        &run.way,
                        ends,
                        run.pace,
                    ) else {
                        continue;
                    };
                    // Something else met on the way there.
                    let from = run.way.at(0.0).0;
                    let early = out.trail.iter().any(|p| {
                        let gone = (p[0] - from[0]).hypot(p[1] - from[1]);
                        gone < run.reach - 4.0 && (p[2] - from[2]).abs() > 3.0
                    }) || out.jump > 0.0
                        && (out.jumped_at[0] - from[0]).hypot(out.jumped_at[1] - from[1])
                            < run.reach - 5.0
                        && out.jump > 0.3;
                    if early {
                        continue;
                    }
                    let polygon = &polygons[run.face];
                    // Its middle crossed the face between its ends, from the
                    // side it looks to.
                    let through = out.trail.windows(2).any(|pair| {
                        let side = |p: &[f32; 3]| {
                            (p[0] - polygon.slots[0][0]) * polygon.normal[0]
                                + (p[1] - polygon.slots[0][1]) * polygon.normal[1]
                        };
                        let (a, b) = (side(&pair[0]), side(&pair[1]));
                        a > 0.0
                            && b <= 0.0
                            && polygon.min[0] - 0.1 <= pair[1][0]
                            && pair[1][0] <= polygon.max[0] + 0.1
                            && polygon.min[1] - 0.1 <= pair[1][1]
                            && pair[1][1] <= polygon.max[1] + 0.1
                    });
                    sum.runs += 1;
                    sum.listed = sum.listed.max(out.listed);
                    sum.met += usize::from(out.slowest < run.pace - 2.0);
                    sum.through += usize::from(through);
                    for (count, least) in sum.jumps.iter_mut().zip([0.5f32, 1.0, 2.0]) {
                        *count += usize::from(out.jump > least);
                    }
                    sum.thrown += usize::from(out.climbed > 5.0);
                    sum.turned += usize::from(out.tipped > 1.2);
                    sum.lines.push((
                        out.jump,
                        format!(
                            "{:04X} {:.2} m tall at [{:.1}, {:.1}] off {:+.1} turned {:+.1} at {:.0} m/s: \
                             through {through} jump {:.2} m at {:.1?} up {:.1} m/s tipped {:.2} \
                             slowest {:.1}",
                            polygon.flags,
                            stature(polygon),
                            (polygon.min[0] + polygon.max[0]) / 2.0,
                            (polygon.min[1] + polygon.max[1]) / 2.0,
                            run.off,
                            run.turn,
                            run.pace,
                            out.jump,
                            out.jumped_at,
                            out.climbed,
                            out.tipped,
                            out.slowest,
                        ),
                    ));
                }
                let mut total = total.lock().unwrap();
                total.runs += sum.runs;
                total.listed = total.listed.max(sum.listed);
                total.met += sum.met;
                total.through += sum.through;
                for (all, some) in total.jumps.iter_mut().zip(sum.jumps) {
                    *all += some;
                }
                total.thrown += sum.thrown;
                total.turned += sum.turned;
                total.lines.extend(sum.lines);
            });
        }
    });
    let mut total = total.into_inner().unwrap();
    total
        .lines
        .sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    total
}

/// The sweep. `#[ignore]`d: minutes, and it reads the region's cook.
#[test]
#[ignore]
fn upright_sweep() {
    let part = |name: &str| {
        std::env::var("UPRIGHT_PARTS").map_or(true, |list| list.split(',').any(|p| p == name))
    };
    let threads: usize = std::env::var("SWEEP_THREADS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(8);
    let name = std::env::var("UPRIGHT_CAR").unwrap_or_else(|_| "240SX".into());
    let region = match std::env::var("UPRIGHT_REGION") {
        Ok(name) => crate::track_region::held(&name).expect("a region"),
        Err(_) => &crate::track_region::BAYVIEW,
    };
    let (Some(data), Some(globalb)) = (load_region(region), game_file("nfsu2/GLOBAL/GLOBALB.BUN"))
    else {
        return;
    };
    let car = PlayerCar::load(&globalb, &name).expect("a car");
    let folder = format!("nfsu2/{}", region.routes);
    // Free roam at the last stage: no gate stands, every road is open.
    let names = setup_names(4000, false, 5, true, 1, 0);
    let on = data
        .barriers
        .as_ref()
        .map_or(crate::race_barriers::On::none(), |barriers| {
            barriers.on_names(&names, false)
        });
    let mut world = RaceWorld::new(&data, &on);
    world.original_only = true;
    let world = &world;
    let map = FaceMap::of(world);
    let recent = RefCell::new(Recent::default());

    let mut seen = HashSet::new();
    let mut all = Vec::new();
    let mut files = vec!["RoutesFreeRoam".to_string()];
    for track in data.barriers.iter().flat_map(|b| b.tracks.iter()) {
        files.push(format!("Routes{track}F"));
        files.push(format!("Routes{track}B"));
    }
    let mut read = 0;
    for file in &files {
        let Some(network) =
            game_file(&format!("{folder}/{file}.bin")).and_then(|f| Network::parse(&f).ok())
        else {
            continue;
        };
        read += 1;
        all.extend(ways(&network, file, &mut seen));
    }
    println!(
        "{} faces, {read} road files, {} lines, {:.0} km",
        map.faces.len(),
        all.len(),
        all.iter().map(Way::total).sum::<f32>() / 1000.0
    );
    // The lines that pass a face, and where.
    let stretches: Vec<Vec<[f32; 2]>> = all
        .iter()
        .map(|way| {
            let mut out: Vec<[f32; 2]> = Vec::new();
            let mut s = 0.0;
            while s < way.total() {
                let (p, _) = way.at(s);
                let close = map.near(p).next().is_some();
                if close {
                    match out.last_mut() {
                        Some(last) if s - last[1] < 40.0 => last[1] = s,
                        _ => out.push([s, s]),
                    }
                }
                s += 1.0;
            }
            out
        })
        .collect();
    println!(
        "{} lines pass within {NEAR} m of a face, {} stretches",
        stretches.iter().filter(|s| !s.is_empty()).count(),
        stretches.iter().map(Vec::len).sum::<usize>()
    );

    around(world, &map);
    if part("faces") {
        for (at, face) in map.faces.iter().enumerate() {
            let c = face.centre();
            let n = face.polygon.normal;
            let flat = n[0].hypot(n[1]).max(1e-3);
            let side = |d: f32| {
                seen_at(
                    world,
                    &recent,
                    [
                        c[0] + n[0] / flat * d,
                        c[1] + n[1] / flat * d,
                        face.low + 1.5,
                    ],
                )
            };
            println!(
                "FACE {at} {} ground before {:.1?} behind {:.1?}",
                face.describe(),
                side(1.0),
                side(-1.0)
            );
        }
    }

    // Drives out of run logs, `name|speed|logged up|logged roll|x,y,z;...`
    // (`tools/agents-2026-12-26/kerb_paths.py`), driven again.
    if let Ok(file) = std::env::var("UPRIGHT_PATHS") {
        let text = std::fs::read_to_string(&file).expect("the paths");
        for line in text.lines() {
            let field: Vec<&str> = line.split('|').collect();
            let points: Vec<[f32; 3]> = field[4]
                .split(';')
                .map(|p| {
                    let v: Vec<f32> = p.split(',').map(|v| v.parse().unwrap()).collect();
                    [v[0], v[1], v[2]]
                })
                .collect();
            let pace: f32 = field[1].parse().unwrap();
            if pace < 8.0 {
                continue;
            }
            let mut out = format!(
                "PATH {:<11} {:>4} m/s logged {:>4} {:>5} |",
                field[0], field[1], field[2], field[3]
            );
            let (mut up, mut tip, mut air) = (0.0f32, 0.0f32, 0.0f32);
            for off in [-0.6f32, -0.3, 0.0, 0.3, 0.6] {
                let moved: Vec<[f32; 3]> = (0..points.len())
                    .map(|k| {
                        let (a, p) = (points[k.saturating_sub(1)], points[k]);
                        let b = points[(k + 1).min(points.len() - 1)];
                        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-3);
                        [
                            p[0] - (b[1] - a[1]) / l * off,
                            p[1] + (b[0] - a[0]) / l * off,
                            p[2],
                        ]
                    })
                    .collect();
                let way = Way::new(String::new(), 0.0, moved);
                let mut contact = contact_world(&globalb, &name).expect("a hull");
                let stretch = [0.5, way.total() - 0.5];
                let Some(d) = drive(world, &map, &car, &mut contact, true, &way, stretch, pace)
                else {
                    continue;
                };
                (up, tip, air) = (up.max(d.climbed), tip.max(d.tipped), air.max(d.aloft));
            }
            out += &format!(
                " up {up:.1} m/s, tipped {:.1} deg, {air:.2} s in the air",
                tip.to_degrees()
            );
            println!("{out}");
        }
        return;
    }
    if part("struck") {
        let (kerbs, faces): (Vec<Polygon>, Vec<Polygon>) = map
            .faces
            .iter()
            .map(|face| face.polygon.clone())
            .partition(|polygon| stature(polygon) < KERB);
        println!(
            "struck: {} faces lower than {KERB} m, {} taller",
            kerbs.len(),
            faces.len()
        );
        // The control: the original's flagged walls that stand from a floor
        // (not through the world's height) and are no wider than a face.
        let indices: Vec<usize> = (0..world.triangles.len())
            .filter(|&index| {
                let t = &world.triangles[index];
                t.original_collision
                    && t.body_collision
                    && t.collision_flags & 0x0600 == 0x0200
                    && t.collision_surface & 0xFF == 0
            })
            .collect();
        let mut walls = Vec::new();
        Polygon::collect(&world.triangles, &indices, &mut walls);
        let mut known = HashSet::new();
        walls.retain(|wall| {
            let place = wall.slots.map(|p| p.map(|v| (v * 16.0).round() as i32));
            let wide = (wall.max[0] - wall.min[0]).hypot(wall.max[1] - wall.min[1]);
            wide < 12.0 && known.insert(place)
        });
        let every = (walls.len() / 600).max(1);
        let walls: Vec<Polygon> = walls.into_iter().step_by(every).collect();
        let shown = if std::env::var_os("UPRIGHT_ALL").is_some() {
            usize::MAX
        } else {
            20
        };
        for (what, polygons, faces) in [
            ("kerbs, without", &kerbs, false),
            ("kerbs, with", &kerbs, true),
            ("faces, without", &faces, false),
            ("faces, with", &faces, true),
            ("flagged walls", &walls, true),
        ] {
            let struck = strike(world, &map, &car, &globalb, &name, threads, polygons, faces);
            let share = |n: usize| 100.0 * n as f32 / struck.runs.max(1) as f32;
            println!(
                "struck, {what}: {} runs, {} slowed, {} through ({:.1}%), moved over 0.5, 1 and 2 m in a frame {:?} ({:.1}%, {:.1}%, {:.1}%), {} thrown up ({:.1}%), {} on their side ({:.1}%), at most {} polygons a gather",
                struck.runs,
                struck.met,
                struck.through,
                share(struck.through),
                struck.jumps,
                share(struck.jumps[0]),
                share(struck.jumps[1]),
                share(struck.jumps[2]),
                struck.thrown,
                share(struck.thrown),
                struck.turned,
                share(struck.turned),
                struck.listed,
            );
            for (_, line) in struck.lines.iter().take(shown) {
                println!("STRUCK {what}: {line}");
            }
        }
    }

    let both: Vec<Way> = all
        .iter()
        .zip(&stretches)
        .filter(|(_, s)| !s.is_empty())
        .flat_map(|(way, _)| {
            [
                Way::new(way.name.clone(), way.share, way.points.clone()),
                way.back(),
            ]
        })
        .collect();
    if part("slid") {
        let next = AtomicUsize::new(0);
        let total = Mutex::new((0usize, BTreeMap::<usize, Slid>::new()));
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    let mut contacts =
                        [0, 1].map(|_| contact_world(&globalb, &name).expect("a hull"));
                    let mut met = BTreeMap::new();
                    let mut frames = 0;
                    while let Some(way) = both.get(next.fetch_add(1, Ordering::Relaxed)) {
                        for speed in SPEEDS {
                            frames += slide(world, &map, &car, &mut contacts, way, speed, &mut met);
                        }
                    }
                    let mut total = total.lock().unwrap();
                    total.0 += frames;
                    for (at, slid) in met {
                        let sum = total.1.entry(at).or_insert_with(|| Slid {
                            inner: 9.0,
                            ..Slid::default()
                        });
                        sum.frames += slid.frames;
                        sum.passes += slid.passes;
                        sum.foreign += slid.foreign;
                        sum.inner = sum.inner.min(slid.inner);
                        sum.roads.extend(slid.roads);
                        if slid.slowed.abs() + slid.thrown.abs() + slid.moved
                            > sum.slowed.abs() + sum.thrown.abs() + sum.moved
                            || sum.worst.is_empty()
                        {
                            (sum.slowed, sum.thrown, sum.moved) =
                                (slid.slowed, slid.thrown, slid.moved);
                            sum.worst = slid.worst;
                            sum.foot = slid.foot;
                        }
                    }
                });
            }
        });
        let (frames, met) = total.into_inner().unwrap();
        println!(
            "slid: {frames} frames beside a face, {} faces touched",
            met.len()
        );
        for (at, slid) in &met {
            let face = &map.faces[*at];
            println!(
                "SLID {at} {} | {} passes {} frames ({} foreign) on {} roads, from share {:.1}; most: {:.1} m/s off, {:+.1} m/s up, {:.2} m moved; stands {:+.1}..{:+.1} over the road; a flagged wall behind it {:.1?}; {}",
                face.describe(),
                slid.passes,
                slid.frames,
                slid.foreign,
                slid.roads.len(),
                slid.inner,
                slid.slowed,
                slid.thrown,
                slid.moved,
                face.low - slid.foot,
                face.high - slid.foot,
                wall_behind(world, face, slid.foot),
                slid.worst
            );
        }
    }
    if part("driven") {
        let mut jobs = Vec::new();
        for way in &both {
            let mut s = 0.0;
            let mut near: Vec<[f32; 2]> = Vec::new();
            while s < way.total() {
                let (p, _) = way.at(s);
                let close = map.near(p).any(|at| map.faces[at].off([p[0], p[1]]) < 2.0);
                if close {
                    match near.last_mut() {
                        Some(last) if s - last[1] < 60.0 => last[1] = s,
                        _ => near.push([s, s]),
                    }
                }
                s += 1.0;
            }
            for [a, b] in near {
                for pace in [12.0f32, 25.0, 45.0] {
                    jobs.push((
                        way,
                        [(a - 60.0).max(0.0), (b + 50.0).min(way.total() - 0.5)],
                        pace,
                    ));
                }
            }
        }
        let next = AtomicUsize::new(0);
        let lines = Mutex::new(Vec::<(f32, String)>::new());
        let counts = Mutex::new([0usize; 6]);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    let mut contact = contact_world(&globalb, &name).expect("a hull");
                    while let Some((way, stretch, pace)) =
                        jobs.get(next.fetch_add(1, Ordering::Relaxed))
                    {
                        let mut one = |faces: bool| {
                            drive(world, &map, &car, &mut contact, faces, way, *stretch, *pace)
                        };
                        let (Some(before), Some(after)) = (one(false), one(true))
                        else {
                            continue;
                        };
                        let part = before
                            .trail
                            .iter()
                            .zip(&after.trail)
                            .position(|(a, b)| a != b)
                            .or_else(|| {
                                (before.trail.len() != after.trail.len())
                                    .then_some(before.trail.len().min(after.trail.len()) - 1)
                            });
                        let mut counts = counts.lock().unwrap();
                        counts[0] += 1;
                        counts[1] += usize::from(before.done);
                        counts[2] += usize::from(after.done);
                        let Some(part) = part else {
                            continue;
                        };
                        counts[3] += 1;
                        counts[4] += usize::from(after.slowest + 2.0 < before.slowest);
                        counts[5] += usize::from(after.slowest > before.slowest + 2.0);
                        drop(counts);
                        let at = after.trail[part.min(after.trail.len() - 1)];
                        // A drive the road carried through before.
                        let clean = before.done && before.tipped < 0.8 && before.climbed < 5.0;
                        let line = format!(
                            "DRIVEN {}{} share {} at {pace:.0} m/s parts at [{:.1}, {:.1}, {:.1}] on faces {:?}: slowest {:.1} -> {:.1} m/s, up {:.1} -> {:.1} m/s, tipped {:.2} -> {:.2}, end {:.1} -> {:.1} m/s, there {} -> {}, wall hits {} -> {}",
                            if clean { "CLEAN " } else { "" },
                            way.name,
                            way.share,
                            at[0],
                            at[1],
                            at[2],
                            after.faces,
                            before.slowest,
                            after.slowest,
                            before.climbed,
                            after.climbed,
                            before.tipped,
                            after.tipped,
                            before.end_speed,
                            after.end_speed,
                            before.done,
                            after.done,
                            before.walls,
                            after.walls,
                        );
                        lines
                            .lock()
                            .unwrap()
                            .push((before.slowest - after.slowest, line));
                    }
                });
            }
        });
        let mut lines = lines.into_inner().unwrap();
        lines.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, line) in &lines {
            println!("{line}");
        }
        let [drives, before, after, parted, slower, faster] = counts.into_inner().unwrap();
        println!(
            "driven: {drives} drives past a face, there {before} -> {after}; {parted} part, {slower} slower by 2 m/s, {faster} faster"
        );
    }
}
