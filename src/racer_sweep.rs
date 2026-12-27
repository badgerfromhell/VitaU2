//! The racers' sweep (item 180): every career race the racers drive, raced
//! on the host from the go to its finish (or a cap) on the original's ground
//! and walls out of the shipped cook, each racer flagged for what the
//! Author's runs have shown of them: thrown (a height change faster than a
//! car can move), stuck, reset and why, on the belt before the original's
//! rule allows, off the drivable sections, through a wall, never finishing,
//! a finish far from the others'.
//!
//! What the harness gives the racers, as `main.rs` gives them in a race:
//! - the race as the runtime builds it: the career event's setup
//!   (`test_track::career`), its grid (`Track::raced`), its driving lines
//!   (`Routes<n><F|B>.bin`) with their speeds built at the load as the
//!   original's (`route_speeds`, `0x5E8780`; `SWEEP_FILE_SPEEDS=1` leaves
//!   the files' own 100, the sweep before 2026-12-11), its race route on
//!   its own barrier groups (a drag's as its drag route), the track's
//!   flags, group and start hold (`career_race::track_info`);
//! - the ground: `world_ground::under` over the cook's physics, the
//!   collision of the section the drivable section holding the point is
//!   driven over (item 153), with each racer's own context;
//! - the race's barriers: the cook's physics kept by the run's groups
//!   (`race_barriers::On`, `record_cook::keep_barriers`);
//! - the world's contact once a frame after every mover
//!   (`chassis_contact::step_together`, `0x609CE0`/`0x5FFA50`) on each
//!   racer's hull (`<CAR>_CV`), its event's pose written back and its
//!   records for the controller (`main.rs`'s `racer_world_begin`,
//!   `racer_world_turn`, `racer_world_answer`, `racer_view`);
//! - the cars' contact between the racers after the world's
//!   (`racers_contact!`, `car_contact::step`), each pair's record in its
//!   controller's view;
//! - a racer off every polygon asking its reset after the world's contact
//!   (`0x604740`, `no_ground`), lost from its race's route past 5000 m
//!   (`0x604932`) and under the ground (`0x5ECBA0`, in its own update), on
//!   the world's one frame count (`0x7FB724`), each counted apart;
//! - every racer its full-physics model (`car+0x5CC`), which a drag and a
//!   drift race on and an ordinary racer takes while its controller's
//!   timer asks.
//!
//! What it does not (the report weighs a finding against these):
//! - the cars are stock: no fitted parts (`opponent_fit`), else as the
//!   runtime builds them (`racer_car`; the sweep before 2026-12-26 raced
//!   them on a stand-in body, which corners at half the grip);
//! - no player car on the road;
//! - the human: with `SWEEP_HUMAN` unset, beside each racer (each racer's
//!   own place as its nearest human, so the far belt `0x402180` and the
//!   slow window's reset `0x42C3F0`, which wait for the player 120 m and
//!   50 m off, never hold: every racer is on its race's own mover all the
//!   way, as the player sees the ones near him); `SWEEP_HUMAN=parked` puts
//!   it on the pole, as a player left at the start (a belt car inside
//!   the rule's reach is early only past one planning gap, `0x42ABD0`'s
//!   0.2 s and its slot of eight frames: the rule is read at the full
//!   planning alone);
//! - a drag's knock-outs as the runtime's: a racer totaled (a hit of 30 or
//!   more, `0x59FB70`) or with a blown engine is out and parked, "OUT" and
//!   no "DNF" (since 2026-12-26: before, one that met a barrier's end at
//!   170 km/h drove on against it to the cap and read as hung);
//! - a Lap KO is a Quick Race's circuit with the option on, never a career
//!   race, and an outrun has no route: neither is swept.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive racer_sweep -- --ignored --nocapture`
//! (`SWEEP_TRACKS=4014,4101` for some tracks; `SWEEP_HUMAN=parked`;
//! `SWEEP_THREADS=n`, 4 by default; `SWEEP_TRACE=from,to` prints every
//! racer's state each frame between those race seconds, with that frame's
//! contact events, wall events, displacement and last polygon, its
//! heading, steering and aim, and in a drift the alternative driver's
//! branch, slip and handbrake, then each contact event resolved (pair,
//! revisits, polygon, normals, displacement, impulse, the body before and
//! after); with it `SWEEP_TRACE_PAIRS=1` prints each live pair (polygon,
//! gap, band, revisits) and `SWEEP_TRACE_PATH=1` prints each
//! racer's planned path and its collection's points in the request's lane,
//! and `SWEEP_TRACE_SEGMENT=id` that route segment's nodes once;
//! `SWEEP_WALLS=x,y,r+x,y,r` lists the upright polygons the contact sees
//! within r of each point (the original's or drawn, group, side rule);
//! `SWEEP_TRIANGLES=from,to` the cooked triangles in that index range and
//! the polygons `Polygon::collect` makes of them;
//! `SWEEP_ORIGINAL_ONLY=1` gives the racers' contact the original's
//! polygons alone, none of the drawn walls the port stands from the
//! world's props (ours, encyclopedia 36.7), which the original's hull
//! never meets: the runtime's default since 2026-12-11 (Drawn walls: No
//! one), the sweep without it Drawn walls' Everyone and Racers only;
//! `SWEEP_FACES=off` leaves out the original's unflagged upright faces (the
//! pillars and dividers the contact takes since 2026-12-26);
//! `SWEEP_SEED=1,2` races each of those seeds; `SWEEP_HUMAN=60` keeps the
//! player 60 m from each racer and `SWEEP_HUMAN=leader` where the race's
//! leader is; `SWEEP_ROAM=seconds` lets each race's
//! field loose in free roam from its grid for that long instead, on the free
//! roads and with no barriers (`Entrant::roam`), its measure the TOTAL's
//! walls and kilometres;
//! `SWEEP_NO_GROUND=off` leaves `0x604740`'s resets out (off every polygon
//! and the lost route), to weigh them). The
//! cook is the build's, `../vita-build/cooked-vN` (Region D's
//! `cooked-vN-regiond`, [`cooked_files`]), with `SWEEP_COOK=memory` this
//! tree's own cooked in memory, before any is made, or with
//! `SWEEP_COOK=v24` an older build's; the game is
//! `../nfsu2/`, beside the checkout. A race whose region has no cook there
//! is left out.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use crate::ai_mellow::Ground;
use crate::ai_test_race::{Body, Opponent, Standings};
use crate::career::{bstring_hash, Catalogue};
use crate::career_field::{Car, Entrant, Frame, MOST};
use crate::career_race::Race;
use crate::chassis_contact::{self, CarState, ContactWorld, Polygon, PortBody};
use crate::cook_driver::CookedFiles;
use crate::drivable_sections::DrivableSections;
use crate::race_route::{Checkpoints, RaceRoute};
use crate::region_geometry::{self, CollisionGrid, DriveSurfaceGrid, PhysicsTri, SurfaceGrid};
use crate::test_track::{Mode, Track};
use crate::track_region::Region;
use crate::vita_vehicle::VehicleConfig;

pub(crate) const ROOT: &str = "..";
pub(crate) const DT: f32 = 1.0 / 60.0;
const COUNTDOWN: f32 = 3.0;
/// The sweep's own thresholds (ours, a harness's, not the game's).
/// A height change faster than this between two frames off the belt, m/s.
const THROWN: f32 = 15.0;
/// A belt car's height step, m.
const BELT_STEP: f32 = 1.0;
/// The longest a racer goes between full plannings (`0x42ABD0`): 0.2 s
/// since its last, then its slot of eight frames.
const PLANNING_GAP: f32 = 0.2 + 8.0 * DT;
/// Stuck: under this horizontal speed, m/s, for this long, s, from this long
/// after the go and before its finish.
const STUCK_SPEED: f32 = 2.0;
const STUCK_SECONDS: f32 = 5.0;
const STUCK_GRACE: f32 = 8.0;
/// A finish this far over the field's median.
const SLOW_FINISH: f32 = 1.25;

pub(crate) fn game_file(path: &str) -> Option<Vec<u8>> {
    std::fs::read(format!("{ROOT}/{path}")).ok()
}

fn exists(name: &str) -> bool {
    game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some()
}

/// A region's world from the cook: each record's physics, the race
/// barriers all kept, the drivable sections and each section's record.
pub(crate) struct RegionData {
    pub(crate) region: &'static Region,
    pub(crate) records: Vec<(usize, Vec<PhysicsTri>)>,
    pub(crate) sections: DrivableSections,
    pub(crate) section_records: HashMap<u16, usize>,
    pub(crate) barriers: Option<crate::race_barriers::RaceBarriers>,
    pub(crate) markers: Vec<u8>,
}

/// The cook the sweeps and the real-ground tests read `region`'s records
/// from, and what to call it: the build's own (`cooked/vN` on the card is
/// `vita-build/cooked-vN`), the fingerprint whose records are `payload`, by
/// the most alike set (Jaccard over the record numbers), in the folder of
/// builds `builds`; or with
/// `SWEEP_COOK=memory` this tree's, cooked in memory once a run, or with
/// `SWEEP_COOK=v24` that build's, for a before.
pub(crate) fn cooked_files(
    region: &'static Region,
    payload: &std::collections::BTreeSet<usize>,
    builds: &str,
) -> Option<(Arc<CookedFiles>, String)> {
    let asked = std::env::var("SWEEP_COOK").ok();
    if asked.as_deref() == Some(CookedFiles::MEMORY) {
        type Cooks = std::sync::Mutex<HashMap<&'static str, Arc<CookedFiles>>>;
        static COOKS: std::sync::LazyLock<Cooks> = std::sync::LazyLock::new(Default::default);
        let mut cooks = COOKS.lock().unwrap();
        let bundle_name = region.bundle.rsplit('/').next()?;
        let files = match cooks.entry(region.name) {
            std::collections::hash_map::Entry::Occupied(files) => files.get().clone(),
            std::collections::hash_map::Entry::Vacant(place) => {
                let bundle = format!("{ROOT}/nfsu2/TRACKS/{bundle_name}");
                let files = CookedFiles::open(CookedFiles::MEMORY, "", &bundle)
                    .unwrap_or_else(|error| panic!("{}: {error}", region.name));
                place.insert(Arc::new(files)).clone()
            }
        };
        return Some((files, "memory".to_string()));
    }
    let version = asked.as_deref().unwrap_or_else(|| {
        crate::record_cook::COOKED_RECORD_DIRECTORY
            .rsplit('/')
            .next()
            .unwrap_or_default()
    });
    // Region D's organic drags are cooked apart (`cooked-vN-regiond`,
    // item 213): its records' numbers run over Bayview's, so its own
    // directory is the one read.
    let apart = if region.name == crate::track_region::ORGANIC_DRAGS.name {
        "-regiond"
    } else {
        ""
    };
    let directory = format!("{builds}/cooked-{version}{apart}");
    let mut sets = HashMap::<u64, std::collections::BTreeSet<usize>>::new();
    for entry in std::fs::read_dir(&directory)
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name
            .strip_suffix(".vrec")
            .and_then(|stem| stem.strip_prefix("rec-"))
        else {
            continue;
        };
        let Some((record, hex)) = stem.split_once('-') else {
            continue;
        };
        if let (Ok(record), Ok(fingerprint)) =
            (record.parse::<usize>(), u64::from_str_radix(hex, 16))
        {
            sets.entry(fingerprint).or_default().insert(record);
        }
    }
    let mut best: Option<(f32, u64)> = None;
    for (fingerprint, set) in sets {
        let common = set.intersection(payload).count() as f32;
        let all = set.union(payload).count().max(1) as f32;
        let alike = common / all;
        if best.is_none_or(|(b, _)| alike > b) {
            best = Some((alike, fingerprint));
        }
    }
    let (alike, fingerprint) = best?;
    if alike < 0.5 {
        println!("{}: no cook ({alike:.2})", region.name);
        return None;
    }
    let what = format!("{directory} ({fingerprint:016X}, {alike:.2} alike)");
    let files = CookedFiles::Folder {
        directory,
        fingerprint,
    };
    Some((Arc::new(files), what))
}

/// A region's world from its cook ([`cooked_files`]).
pub(crate) fn load_region(region: &'static Region) -> Option<RegionData> {
    let bundle_name = region.bundle.rsplit('/').next()?;
    let bundle = game_file(&format!("nfsu2/TRACKS/{bundle_name}"))?;
    let directory = crate::track_streamer::parse_track_streamer(&bundle).ok()?;
    let payload: std::collections::BTreeSet<usize> = directory
        .payload_records()
        .map(|record| record.index)
        .collect();
    let (files, what) = cooked_files(region, &payload, &format!("{ROOT}/vita-build"))?;
    let fingerprint = files.fingerprint();
    let mut records = Vec::new();
    for record in payload {
        let Some(bytes) = files.record(record) else {
            continue;
        };
        if let Ok(cooked) = crate::record_cook::decode_record_wants(
            &bytes,
            fingerprint,
            crate::record_cook::Wants::PHYSICS,
        ) {
            records.push((record, cooked.physics));
        }
    }
    let sections = DrivableSections::parse(&bundle)?;
    let section_records = directory
        .payload_records()
        .map(|record| (record.section_number as u16, record.index))
        .collect();
    let scenery = crate::scenery_groups::SceneryGroups::parse(&bundle).ok();
    let barriers = crate::race_barriers::RaceBarriers::build(&bundle, scenery.as_ref()).ok();
    let markers = game_file(&format!("nfsu2/{}/TrackPosMarkersAll.bin", region.routes))?;
    println!(
        "{}: {} records from {what}, {} triangles",
        region.name,
        records.len(),
        records.iter().map(|(_, t)| t.len()).sum::<usize>()
    );
    Some(RegionData {
        region,
        records,
        sections,
        section_records,
        barriers,
        markers,
    })
}

/// A race's world: the region's physics as the run keeps it, its grids as
/// the runtime's merge fills them (`record_residency`), the drive grid on
/// the original's ground (`DriveSurfaceGrid::insert` with `original_ground`
/// set, built by hand: that switch is a process-wide one other tests read).
pub(crate) struct RaceWorld<'a> {
    pub(crate) data: &'a RegionData,
    pub(crate) triangles: Vec<PhysicsTri>,
    spans: HashMap<usize, Range<usize>>,
    pub(crate) drive: DriveSurfaceGrid,
    pub(crate) collision: CollisionGrid,
    pub(crate) surface: SurfaceGrid,
    /// `SWEEP_ORIGINAL_ONLY`: the contact's and the wall checks' polygons
    /// the original's alone, the drawn walls left out.
    pub(crate) original_only: bool,
    /// Whether the contact takes the original's unflagged upright faces
    /// (`region_geometry::is_original_face`), as the game's does since
    /// 2026-12-26; `SWEEP_FACES=off` leaves them out, as before.
    pub(crate) faces: bool,
}

impl<'a> RaceWorld<'a> {
    pub(crate) fn new(data: &'a RegionData, on: &crate::race_barriers::On) -> Self {
        let mut triangles = Vec::new();
        let mut spans = HashMap::new();
        for (record, physics) in &data.records {
            let start = triangles.len();
            triangles.extend(
                physics
                    .iter()
                    .filter(|triangle| on.stands(triangle.barrier))
                    .cloned(),
            );
            spans.insert(*record, start..triangles.len());
        }
        let mut drive = DriveSurfaceGrid::default();
        let mut collision = CollisionGrid::default();
        let mut surface = SurfaceGrid::default();
        for (index, triangle) in triangles.iter().enumerate() {
            collision.insert(index, triangle);
            surface.insert(index, triangle);
            if !region_geometry::is_original_ground(triangle) {
                continue;
            }
            match region_geometry::grid_bin(&triangle.p) {
                region_geometry::GridBin::Global => drive.global_triangles.push(index),
                region_geometry::GridBin::Fine { x, y } => {
                    for cell in (y.0..=y.1).flat_map(|cy| (x.0..=x.1).map(move |cx| (cx, cy))) {
                        drive.cells.entry(cell).or_default().push(index);
                    }
                }
                region_geometry::GridBin::Coarse { x, y } => {
                    for cell in (y.0..=y.1).flat_map(|cy| (x.0..=x.1).map(move |cx| (cx, cy))) {
                        drive.coarse_cells.entry(cell).or_default().push(index);
                    }
                }
            }
            drive.triangle_count += 1;
        }
        RaceWorld {
            data,
            triangles,
            spans,
            drive,
            collision,
            surface,
            original_only: std::env::var_os("SWEEP_ORIGINAL_ONLY").is_some(),
            faces: std::env::var("SWEEP_FACES").map_or(true, |value| value != "off"),
        }
    }

    /// The record whose physics holds triangle `index`.
    pub(crate) fn record_of(&self, index: usize) -> Option<usize> {
        self.spans
            .iter()
            .find(|(_, span)| span.contains(&index))
            .map(|(&record, _)| record)
    }

    pub(crate) fn span(&self, section: u16) -> Option<Range<usize>> {
        self.data
            .section_records
            .get(&section)
            .and_then(|record| self.spans.get(record))
            .cloned()
    }

    /// `main.rs`'s `gather_contact_candidates`: the collision grid's and
    /// the surface grid's triangles under the box, the drawn walls among
    /// them when the car meets them (`drawn_walls`) and the sweep keeps
    /// them (not `SWEEP_ORIGINAL_ONLY`).
    pub(crate) fn gather(
        &self,
        low: [f32; 2],
        high: [f32; 2],
        drawn_walls: bool,
        out: &mut Vec<usize>,
    ) {
        region_geometry::gather_contact(
            &self.collision,
            &self.surface,
            low,
            high,
            drawn_walls && !self.original_only,
            out,
        );
        if !self.faces {
            out.retain(|&index| !region_geometry::is_original_face(&self.triangles[index]));
        }
    }

    /// The first solid wall (a polygon of the contact's within 0.1 of
    /// upright, `chassis_contact::material`'s wall) the segment from `a` to
    /// `b` crosses: its key, where, and whether it was a one-sided wall
    /// crossed from behind, which the original's contact pushes the car
    /// through to its face (`0x593DF0`'s own normal for group 0).
    pub(crate) fn wall_crossed(&self, a: [f32; 3], b: [f32; 3]) -> Option<(usize, [f32; 3], bool)> {
        let low = [a[0].min(b[0]), a[1].min(b[1])];
        let high = [a[0].max(b[0]), a[1].max(b[1])];
        let mut indices = Vec::new();
        self.collision
            .gather_walls(low, high, !self.original_only, &mut indices);
        let mut polygons = Vec::new();
        Polygon::collect(&self.triangles, &indices, &mut polygons);
        for polygon in &polygons {
            if polygon.normal[2].abs() >= chassis_contact::RESTITUTION {
                continue;
            }
            let n = polygon.normal;
            let side =
                |p: [f32; 3]| n[0] * p[0] + n[1] * p[1] + n[2] * p[2] - polygon.plane_distance;
            let (sa, sb) = (side(a), side(b));
            if sa * sb >= 0.0 {
                continue;
            }
            let t = sa / (sa - sb);
            let hit: [f32; 3] = std::array::from_fn(|k| a[k] + t * (b[k] - a[k]));
            let count = polygon.count.clamp(3, 4);
            let mut inside = true;
            let mut sign = 0.0f32;
            for k in 0..count {
                let p = polygon.slots[k];
                let q = polygon.slots[(k + 1) % count];
                let e = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                let h = [hit[0] - p[0], hit[1] - p[1], hit[2] - p[2]];
                let c = [
                    e[1] * h[2] - e[2] * h[1],
                    e[2] * h[0] - e[0] * h[2],
                    e[0] * h[1] - e[1] * h[0],
                ];
                let s = c[0] * n[0] + c[1] * n[1] + c[2] * n[2];
                if s.abs() < 1e-9 {
                    continue;
                }
                if sign == 0.0 {
                    sign = s.signum();
                } else if s.signum() != sign {
                    inside = false;
                    break;
                }
            }
            if inside {
                return Some((polygon.key, hit, !polygon.two_sided && sa < 0.0));
            }
        }
        None
    }
}

/// `main.rs`'s `WorldGround` for one racer: its own context.
pub(crate) struct RacerGround<'a> {
    world: &'a RaceWorld<'a>,
    recent: RefCell<crate::original_ground::Recent>,
    voids: Cell<usize>,
}

impl<'a> RacerGround<'a> {
    pub(crate) fn new(world: &'a RaceWorld<'a>) -> Self {
        RacerGround {
            world,
            recent: Default::default(),
            voids: Default::default(),
        }
    }
}

impl Ground for RacerGround<'_> {
    fn under(&self, point: [f32; 3]) -> Option<(f32, [f32; 3])> {
        let found = crate::world_ground::under(
            &self.world.triangles,
            &self.world.drive,
            &mut self.recent.borrow_mut(),
            Some(&self.world.data.sections),
            &|section| self.world.span(section),
            point,
        );
        if found.is_none() {
            self.voids.set(self.voids.get() + 1);
        }
        found
    }

    fn loaded(&self, point: [f32; 3]) -> bool {
        crate::world_ground::loaded(
            &mut self.recent.borrow_mut(),
            Some(&self.world.data.sections),
            &|section| self.world.span(section),
            point,
        )
        .unwrap_or(false)
    }

    fn off_every_polygon(&self, at: [f32; 2]) -> bool {
        crate::world_ground::off_every_polygon(
            &self.world.triangles,
            &self.world.drive,
            &mut self.recent.borrow_mut(),
            Some(&self.world.data.sections),
            &|section| self.world.span(section),
            at,
        )
    }

    fn original_height(&self, point: [f32; 3]) -> Option<f32> {
        crate::world_ground::original_height(
            &self.world.triangles,
            &self.world.drive,
            &mut self.recent.borrow_mut(),
            Some(&self.world.data.sections),
            &|section| self.world.span(section),
            point,
        )
    }
}

/// `main.rs`'s `contact_port_body`.
fn port_body(
    vehicle: &crate::vita_vehicle::VehicleState,
    config: &VehicleConfig,
    position: [f32; 2],
    ground_offset: f32,
    previous_contacts: usize,
) -> PortBody {
    let velocity = vehicle.origin_velocity(config.yaw_centre());
    PortBody {
        origin: [position[0], position[1], vehicle.z + ground_offset],
        heading: vehicle.heading,
        pitch: vehicle.pitch,
        roll: vehicle.roll,
        yaw_rate: vehicle.yaw_rate,
        pitch_rate: vehicle.pitch_rate,
        roll_rate: vehicle.roll_rate,
        origin_velocity: [velocity[0], velocity[1], vehicle.vertical_speed],
        wheels_in_contact: vehicle.wheels_in_contact(),
        previous_contacts,
    }
}

/// `main.rs`'s `opponent_pair_state`: the racer's body as the contact
/// takes it, its wheels down and whether it is on the ground; none on the
/// belt.
fn pair_state(
    drive: &Opponent,
    rigid: &crate::car_hull::RigidBody,
) -> Option<(CarState, i32, bool)> {
    Some(match &drive.body {
        Body::Mellow(mellow) => {
            let body = &mellow.rigid;
            let mut rotation = body.matrix;
            rotation[12] = 0.0;
            rotation[13] = 0.0;
            rotation[14] = 0.0;
            rotation[15] = 1.0;
            (
                crate::car_contact::state_of(body.position, rotation, body.velocity, body.spin),
                if body.grounded { 4 } else { 0 },
                body.grounded,
            )
        }
        Body::Full(full) => {
            let wheels = full.state.wheels_in_contact();
            let port = port_body(
                &full.state,
                &full.config,
                full.position,
                full.ground_offset,
                wheels,
            );
            (port.car_state(rigid.cog), wheels as i32, wheels > 0)
        }
        Body::Belt(_) => return None,
    })
}

/// `main.rs`'s `set_opponent_pair_state`.
fn set_pair_state(drive: &mut Opponent, rigid: &crate::car_hull::RigidBody, state: &CarState) {
    match &mut drive.body {
        Body::Mellow(mellow) => {
            let body = &mut mellow.rigid;
            let (momentum, angular) = crate::car_contact::momenta(rigid, state, body.grounded);
            body.position = state.position;
            let translation = [
                body.matrix[12],
                body.matrix[13],
                body.matrix[14],
                body.matrix[15],
            ];
            body.matrix = state.rotation;
            body.matrix[12..16].copy_from_slice(&translation);
            body.velocity = state.velocity;
            body.spin = state.omega;
            body.momentum = momentum;
            body.angular_momentum = angular;
        }
        Body::Full(full) => {
            let wheels = full.state.wheels_in_contact();
            let port = PortBody::from_car_state(state, rigid.cog, wheels, wheels);
            let centre = full.config.yaw_centre();
            let vehicle = &mut full.state;
            full.position = [port.origin[0], port.origin[1]];
            vehicle.z = port.origin[2] - full.ground_offset;
            vehicle.heading = port.heading;
            vehicle.pitch = port.pitch;
            vehicle.roll = port.roll;
            vehicle.yaw_rate = port.yaw_rate;
            vehicle.pitch_rate = port.pitch_rate;
            vehicle.roll_rate = port.roll_rate;
            let (sin, cos) = vehicle.heading.sin_cos();
            let velocity = port.origin_velocity;
            vehicle.longitudinal_speed = cos * velocity[0] + sin * velocity[1];
            vehicle.lateral_speed =
                (-sin * velocity[0] + cos * velocity[1]) + vehicle.yaw_rate * centre;
            vehicle.vertical_speed = velocity[2];
        }
        Body::Belt(_) => {}
    }
}

/// A racer's car as the runtime builds it (`player_physics::car_vehicle_config`
/// on its own record and model, `main.rs`'s `prepare_player_car`): its body,
/// wheels, downforce and rigid body beside its driveline and tyres, its parts
/// stock, with its model origin's height over the ground. Loaded once a run.
fn racer_car(globalb: &[u8], name: &str, mode: Mode) -> Option<(VehicleConfig, f32)> {
    use crate::player_sweep::{mode_key, PlayerCar};
    static CARS: std::sync::Mutex<Vec<(String, Arc<PlayerCar>)>> =
        std::sync::Mutex::new(Vec::new());
    let mut cars = CARS.lock().ok()?;
    let car = match cars.iter().find(|(known, _)| known == name) {
        Some((_, car)) => Arc::clone(car),
        None => {
            let car = Arc::new(PlayerCar::load(globalb, name)?);
            cars.push((name.to_string(), Arc::clone(&car)));
            car
        }
    };
    Some((car.configs[&mode_key(mode)].clone(), car.ground_offset))
}

/// The car's hull and rigid body, as `main.rs`'s `car_contact_world` with
/// no body parts.
pub(crate) fn contact_world(globalb: &[u8], name: &str) -> Option<ContactWorld> {
    let bytes = game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN"))?;
    let hulls = crate::car_hull::read_hulls(&bytes);
    let rigid = crate::car_hull::RigidBody::read(globalb, name)?;
    let hull = crate::car_hull::select_hull(&hulls, name, None)?;
    Some(ContactWorld::new(
        crate::car_hull::BodyShape::new(hull, rigid.cog),
        rigid,
    ))
}

/// What one racer did in its race.
#[derive(Clone, Debug, Default)]
struct Flags {
    driver: String,
    car: String,
    finish: Option<f32>,
    /// A drag's knock-out (`0x6076D0`, `drag_rules::out_code`): its code (8 a
    /// blown engine, 9 totaled), when, the hardest hit by then, where, the
    /// speed before it and the last polygon it met.
    out: Option<(u8, f32, f32, String)>,
    laps: Vec<f32>,
    /// The fastest height change off the belt, m/s, and how many frames
    /// passed [`THROWN`], with the first's place and time.
    quickest: f32,
    thrown: Vec<String>,
    thrown_frames: usize,
    belt_step: f32,
    /// Frames on the belt, and those the original's rules would not have
    /// put there (a human within the far belt's reach, the ground loaded).
    belt_frames: usize,
    early_belt: Vec<String>,
    /// Seconds on the belt within the rule's reach so far, unbroken.
    early_run: f32,
    /// Frames off every drivable section.
    off_frames: usize,
    off: Vec<String>,
    stuck: Vec<String>,
    resets: Vec<String>,
    reset_count: usize,
    walls_through: Vec<String>,
    /// One-sided walls crossed from behind, toward their face: the
    /// original's own (`wall_crossed`).
    walls_behind: Vec<String>,
    wall_hits: u32,
    /// Seconds of the race against a wall.
    wall_time: f32,
    /// How far it has driven, metres (free roam's measure, `SWEEP_ROAM`).
    driven: f32,
    world_events: u32,
    /// Hits with the other racers.
    car_hits: u32,
    voids: usize,
    /// Resets spent by cause: off every polygon (`0x604740`), under the
    /// ground (`0x5ECBA0`) and the lost route (`0x604932`), `no_ground`.
    no_ground: usize,
    under_ground: usize,
    lost_route: usize,
    actions: HashMap<i32, usize>,
}

/// One racer's harness side: its contact and records, as `main.rs`'s
/// `RacingOpponent` keeps them.
struct Side {
    contact: Option<ContactWorld>,
    world_wheels: usize,
    face_record: Option<crate::car_contact::Record>,
    wall_touch: Option<crate::car_contact::Record>,
    last: Option<([f32; 3], u8)>,
    last_centre: Option<[f32; 3]>,
    slow_since: Option<f32>,
    stuck_logged: bool,
    laps_seen: i32,
    lap_start: f32,
    flags: Flags,
    /// This frame's world contact, for the trace.
    stats: chassis_contact::Stats,
    /// The hardest hit so far, what a drag's Totaled reads (`0x59FB70`), as
    /// `main.rs`'s `RacingOpponent::hit_size`: the world's and the cars'.
    hit_size: f32,
}

/// What a sweep of one race found.
struct RaceSweep {
    label: String,
    length: f32,
    racers: Vec<Flags>,
    capped: f32,
    seconds: f32,
}

/// Where the racers' rules read the player to be (`0x5F1160`): beside each
/// racer, so no rule that waits for the player to be away ever acts; on the
/// pole all race; that many metres from each racer; or where the race's
/// leader is, as a player racing at the front.
#[derive(Clone, Copy, PartialEq)]
enum Human {
    Beside,
    Parked,
    Away(f32),
    Leader,
}

impl Human {
    /// `SWEEP_HUMAN`: `parked`, `leader`, the metres from each racer, or
    /// nothing.
    fn from_env() -> Self {
        let text = std::env::var("SWEEP_HUMAN").unwrap_or_default();
        match text.parse() {
            Ok(metres) => Human::Away(metres),
            Err(_) if text == "parked" => Human::Parked,
            Err(_) if text == "leader" => Human::Leader,
            Err(_) => Human::Beside,
        }
    }
}

/// Seeds from a comma-separated variable, the sweeps' own without one.
pub(crate) fn seeds(variable: &str) -> Vec<u32> {
    let list: Vec<u32> = std::env::var(variable)
        .unwrap_or_default()
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    if list.is_empty() {
        vec![0x1234_5678]
    } else {
        list
    }
}

/// Races swept, summed, to set one build's against another's.
#[derive(Clone, Copy, Default)]
pub(crate) struct Totals {
    races: usize,
    racers: usize,
    finished: usize,
    /// Drag racers totaled or with a blown engine.
    out: usize,
    finish: f64,
    laps: usize,
    lap: f64,
    stuck: usize,
    resets: usize,
    unstuck: usize,
    wall_hits: u64,
    wall_time: f64,
    driven: f64,
    through: usize,
}

impl Totals {
    fn of(sweep: &RaceSweep) -> Self {
        let mut out = Self {
            races: 1,
            racers: sweep.racers.len(),
            ..Self::default()
        };
        for racer in &sweep.racers {
            if let Some(finish) = racer.finish {
                out.finished += 1;
                out.finish += f64::from(finish);
            }
            out.out += usize::from(racer.out.is_some());
            out.laps += racer.laps.len();
            out.lap += racer.laps.iter().map(|&lap| f64::from(lap)).sum::<f64>();
            out.stuck += racer.stuck.len();
            out.resets += racer.reset_count;
            out.unstuck += racer
                .actions
                .get(&crate::ai_controller::UNSTUCK)
                .copied()
                .unwrap_or(0);
            out.wall_hits += u64::from(racer.wall_hits);
            out.wall_time += f64::from(racer.wall_time);
            out.driven += f64::from(racer.driven);
            out.through += racer.walls_through.len();
        }
        out
    }

    pub(crate) fn add(&mut self, other: &Self) {
        self.races += other.races;
        self.racers += other.racers;
        self.finished += other.finished;
        self.out += other.out;
        self.finish += other.finish;
        self.laps += other.laps;
        self.lap += other.lap;
        self.stuck += other.stuck;
        self.resets += other.resets;
        self.unstuck += other.unstuck;
        self.wall_hits += other.wall_hits;
        self.wall_time += other.wall_time;
        self.driven += other.driven;
        self.through += other.through;
    }

    pub(crate) fn line(&self) -> String {
        format!(
            "TOTAL {} races: finished {}/{}, out {}, mean finish {:.2} s, {} laps of {:.2} s, stuck {}, resets {}, Get Unstuck {}, wall hits {}, against walls {:.1} s, through {}, driven {:.1} km",
            self.races,
            self.finished,
            self.racers,
            self.out,
            self.finish / self.finished.max(1) as f64,
            self.laps,
            self.lap / self.laps.max(1) as f64,
            self.stuck,
            self.resets,
            self.unstuck,
            self.wall_hits,
            self.wall_time,
            self.through,
            self.driven / 1000.0,
        )
    }
}

fn kind_name(race: &Race) -> &'static str {
    match race.race_type {
        0 if race.category == 2 => "URL circuit",
        0 => "circuit",
        1 => "sprint",
        2 => "street x",
        4 => "drag",
        5 => "drift",
        _ => "other",
    }
}

/// One race swept: `race` on `data`'s world.
fn sweep_race(
    globalb: &[u8],
    data: &RegionData,
    race: &Race,
    human: Human,
    seed: u32,
) -> Option<RaceSweep> {
    let number = race.track.track as u32;
    let backward = race.backward;
    let rule_a = std::env::var("SWEEP_NO_GROUND").as_deref() != Ok("off");
    let setup = crate::test_track::career(
        race.race_type,
        race.category == 2,
        number,
        race.laps,
        race.sprint(),
        backward,
    );
    // `SWEEP_ROAM`: the race's field in free roam from the race's grid.
    let roam: Option<f32> = std::env::var("SWEEP_ROAM")
        .ok()
        .and_then(|text| text.parse().ok());
    if roam.is_some() && data.region.name != crate::track_region::BAYVIEW.name {
        return None;
    }
    let dir = format!("nfsu2/{}", data.region.routes);
    let way = if backward { "B" } else { "F" };
    let routes = game_file(&if roam.is_some() {
        format!("{dir}/RoutesFreeRoam.bin")
    } else {
        format!("{dir}/Routes{number}{way}.bin")
    })?;
    let paths = game_file(&format!("{dir}/Paths{number}.bin"))?;
    let track = Track::raced(
        &crate::test_track::parse_markers(&data.markers),
        number,
        backward,
    )?;
    let active = crate::race_barriers::group_names(number as u16).map(|name| bstring_hash(&name));
    let built = RaceRoute::build_way(
        crate::race_route::Paths::parse(&paths)?,
        number as u16,
        &active,
        backward,
    )?;
    let drag = setup.mode == Mode::Drag;
    let checkpoints = Checkpoints::of(
        &built,
        Some(track.start.point),
        track.finish.map(|line| line.point),
    );
    let (route, drag_route) = if drag {
        (None, Some((&built, &checkpoints)))
    } else {
        (Some((&built, &checkpoints)), None)
    };
    let on = data
        .barriers
        .as_ref()
        .filter(|_| roam.is_none())
        .map_or(crate::race_barriers::On::none(), |barriers| {
            barriers.on_names(&crate::race_barriers::group_names(number as u16), backward)
        });
    let world = RaceWorld::new(data, &on);
    if let Ok(points) = std::env::var("SWEEP_WALLS") {
        walls_probe(&world, number, &points);
    }
    // `SWEEP_TRIANGLES=from,to`: the cooked triangles in that index range,
    // and the polygons `Polygon::collect` makes of them.
    if let Some((from, to)) = std::env::var("SWEEP_TRIANGLES").ok().and_then(|text| {
        let (a, b) = text.split_once(',')?;
        Some((
            a.trim().parse::<usize>().ok()?,
            b.trim().parse::<usize>().ok()?,
        ))
    }) {
        for k in from..to.min(world.triangles.len()) {
            let t = &world.triangles[k];
            println!(
                "triangle {k} flags {:04X} surface {:04X} original {} {:?}",
                t.collision_flags, t.collision_surface, t.original_collision, t.p
            );
        }
        let indices: Vec<usize> = (from..to.min(world.triangles.len())).collect();
        let mut polygons = Vec::new();
        Polygon::collect(&world.triangles, &indices, &mut polygons);
        for polygon in &polygons {
            println!(
                "polygon key {} count {} n.z {:.2} slots {:?}",
                polygon.key,
                polygon.count,
                polygon.normal[2],
                &polygon.slots[..polygon.count]
            );
        }
    }
    let normalisers = crate::car_ratings::Normalisers::parse(globalb)?;
    let picks = crate::career_field::choose(globalb, race, 3, -1.0, -1.0, seed, MOST, &exists);
    let info = i16::try_from(number)
        .ok()
        .and_then(|track| crate::career_race::track_info(globalb, track));
    // The driving lines' speeds as the original builds them at the race's
    // load (`0x57A650` to `0x5E9E80`, `0x5DDFC0`, `0x5E8780`), as `main.rs`
    // does: the field's lowest class (`0x5B5330` over the AI participants),
    // the SUV rows if any racer's `+0x88A` is set, the track's type from its
    // flags. Until 2026-12-11 the sweep raced on the files' own 100, which
    // no racer brakes for (every corner taken at the scale's top speed).
    let mut parsed = crate::ai_route::parse_route_file(&routes).ok()?;
    if std::env::var_os("SWEEP_FILE_SPEEDS").is_none() {
        let curves = crate::route_speeds::level_curves(globalb)?;
        let mut classes = Vec::new();
        let mut suv = false;
        for pick in &picks {
            let at = crate::car_suspension::find_record(globalb, &pick.car)?;
            let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
            classes.push(crate::car_ratings::readouts(record, 0x2C0, 0, &normalisers)?.class);
            suv |= record.get(0x88A).is_some_and(|&byte| byte != 0);
        }
        // Free roam's are its own track's, for the player's class (here the
        // field's, no player) and no racer's.
        let speeds_track = roam.map_or(number as i16, |_| crate::career_nis::TRACK as i16);
        let flags =
            crate::career_race::track_info(globalb, speeds_track).map_or(0, |info| info.flags);
        let setup = crate::route_speeds::Setup {
            level: crate::route_speeds::level(&classes, &[]),
            track_type: crate::route_speeds::track_type(flags, i32::from(speeds_track)),
            suv: suv && roam.is_none(),
        };
        crate::route_speeds::build(&mut parsed, &setup, &curves);
    }
    let file = Arc::new(parsed);
    let cars = picks.len() + 1;
    let pace = crate::career_field::pace(race.driver_table);
    let grounds: Vec<RacerGround> = picks
        .iter()
        .map(|_| RacerGround {
            world: &world,
            recent: Default::default(),
            voids: Default::default(),
        })
        .collect();
    let mut entrants: Vec<Entrant> = Vec::new();
    let mut sides: Vec<Side> = Vec::new();
    for (index, pick) in picks.iter().enumerate() {
        let at = crate::car_suspension::find_record(globalb, &pick.car)?;
        let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
        let mut entrant = Entrant::new(index + 1, pick);
        let grid = *track.grid.get(entrant.grid)?;
        let mode = if roam.is_some() {
            Mode::Circuit
        } else {
            setup.mode
        };
        let (mut config, ground_offset) = racer_car(globalb, &pick.car, mode)?;
        config.drift = config.drift.map(|drift| drift.entrant(2, race.difficulty));
        // The Weight Transfer row's default (`Settings::weight_transfer`).
        config.weight_transfer = mode != Mode::StreetX;
        let role = entrant.role(index + 1, cars, pace, roam.is_none());
        let made = entrant.make(
            globalb,
            &normalisers,
            Car {
                model: pick.model,
                name: &pick.car,
                record,
                half: [config.body[1] * 0.5, config.body[0] * 0.5],
                full: Some((config, ground_offset)),
            },
            setup.mode,
            Arc::clone(&file),
            grid,
            pick.seed,
            role,
            &grounds[index],
        );
        if !made {
            return None;
        }
        if let Some(drive) = entrant.drive.as_mut() {
            drive.track_flags = info.as_ref().map_or(0, |info| info.flags);
            drive.track_group = info.as_ref().map_or(0, |info| info.group);
            drive.track_gate = info
                .as_ref()
                .map_or(-1.0, |info| f32::from(info.start_hold));
            drive.set_drag_travel(crate::car_driveline::racer_travel(false, race.difficulty));
        }
        sides.push(Side {
            contact: contact_world(globalb, &pick.car).map(|mut world| {
                // The trace's per-event lines (`SWEEP_TRACE`).
                if std::env::var_os("SWEEP_TRACE").is_some() {
                    world.event_log = Some(Vec::new());
                }
                world
            }),
            world_wheels: 0,
            face_record: None,
            wall_touch: None,
            last: None,
            last_centre: None,
            slow_since: None,
            stuck_logged: false,
            laps_seen: 0,
            lap_start: 0.0,
            stats: Default::default(),
            hit_size: 0.0,
            flags: Flags {
                driver: pick.driver.clone(),
                car: pick.car.clone(),
                ..Flags::default()
            },
        });
        entrants.push(entrant);
    }
    let length = built.total;
    let laps = if setup.sprint() {
        1.0
    } else {
        f32::from(setup.laps)
    };
    // Ours, the harness's: 10 m/s over the race and a minute, at most 1500
    // s (900 until 2026-12-11: 4088's five laps of 7.3 km, about 920 s on
    // the built route speeds, ran out of it).
    let capped =
        COUNTDOWN + roam.unwrap_or_else(|| (length * laps / 10.0 + 60.0).clamp(60.0, 1500.0));
    let pole = track.pole().0;
    let mut standings = Standings::new(1 + entrants.len());
    let mut game = 0.0f32;
    let mut finished = 0usize;
    let mut budget_turns: Vec<(usize, Option<(CarState, PortBody)>, Option<[f32; 3]>)> = Vec::new();
    // The cars' pairs (`car_contact`, N10 c), racer k's slot k + 1 as
    // `main.rs` keys them, and each racer's latched heavy hit (`+0x38`).
    let mut car_pairs = crate::car_contact::Pairs::new();
    let mut state38 = vec![0u8; entrants.len()];
    let mut car_contact_seed: u32 = 0x1234_5678;
    // `SWEEP_TRACE=from,to`: every racer's line each frame between those
    // seconds after the go.
    let trace: Option<(f32, f32)> = std::env::var("SWEEP_TRACE").ok().and_then(|text| {
        let (from, to) = text.split_once(',')?;
        Some((from.trim().parse().ok()?, to.trim().parse().ok()?))
    });
    let started = std::time::Instant::now();
    // The world's events left of the frame's twenty, for the trace.
    let mut budget_left;
    // The world's frame count (`0x7FB724`), from 0 with the race's world
    // (`0x576CF0`), every car's.
    let mut world_frame = 0i64;
    while game < capped {
        world_frame += 1;
        let holding = roam.is_none() && game < COUNTDOWN;
        let frame = Frame {
            dt: DT,
            holding,
            countdown: holding.then(|| COUNTDOWN - game),
            elapsed: crate::race_board::race_ticks(game - COUNTDOWN),
            setup: &setup,
            track: &track,
            route,
            drag_route,
            catchup: crate::ai_controller::CatchUp::default(),
        };
        let tick = (entrants.first().map_or(0.0, |e| e.clock) * 4000.0) as u32;
        let about = crate::career_field::others(&entrants, None, tick);
        let contact_now = (game * crate::car_contact::TICKS_PER_SECOND) as u32;
        // The pairs' starts, before any racer moves (`opponent_pair_starts`).
        let starts: Vec<Option<CarState>> = entrants
            .iter()
            .zip(&sides)
            .map(|(entrant, side)| {
                let world = side.contact.as_ref()?;
                pair_state(entrant.drive.as_ref()?, &world.rigid).map(|(state, _, _)| state)
            })
            .collect();
        budget_turns.clear();
        let leader = entrants
            .iter()
            .max_by(|a, b| a.standing.total_cmp(&b.standing))
            .and_then(|entrant| entrant.drive.as_ref())
            .map_or(pole, |drive| drive.position());
        for (index, entrant) in entrants.iter_mut().enumerate() {
            let side = &mut sides[index];
            let racer_tick = ((entrant.clock + DT) * 4000.0) as u32;
            // `racer_view`: the others, its records, its pairs with the
            // other cars, the human.
            if let Some(drive) = entrant.drive.as_mut() {
                drive.others.clone_from(&about);
                let mut touching = Vec::new();
                for (record, wall) in [
                    (side.face_record.as_ref(), false),
                    (side.wall_touch.as_ref(), true),
                ] {
                    if let Some(record) = record {
                        touching.push(crate::ai_controller::Touching {
                            start: record.start_tick,
                            last: record.last_tick,
                            point: record.point.unwrap_or(record.initial_point),
                            car: None,
                            severity: record.severity,
                            wall,
                        });
                    }
                }
                let slot = index + 1;
                for (&(a, b), pair) in &car_pairs {
                    let Some(record) = pair.record.as_ref() else {
                        continue;
                    };
                    let other = if a == slot {
                        b
                    } else if b == slot {
                        a
                    } else {
                        continue;
                    };
                    let id = crate::car_contact::other_id(other);
                    let speed = about.iter().find(|o| o.id == id).map_or(0.0, |o| o.speed);
                    touching.push(crate::ai_controller::Touching {
                        start: racer_tick.wrapping_sub(contact_now.wrapping_sub(record.start_tick)),
                        last: racer_tick.wrapping_sub(contact_now.wrapping_sub(record.last_tick)),
                        point: record.point.unwrap_or(record.initial_point),
                        car: Some((id, speed)),
                        severity: record.severity,
                        wall: false,
                    });
                }
                drive.touching = touching;
                drive.humans.clear();
                drive.humans.push(match human {
                    Human::Beside => drive.position(),
                    Human::Parked => pole,
                    Human::Leader => leader,
                    Human::Away(metres) => {
                        let p = drive.position();
                        [p[0] + metres, p[1], p[2]]
                    }
                });
            }
            // `racer_world_begin`.
            let cog = side.contact.as_ref().map(|world| world.rigid.cog);
            if let (Some(cog), Some(drive), Some(world)) =
                (cog, entrant.drive.as_ref(), side.contact.as_mut())
            {
                if let Some((start, wheels, _)) = pair_state(drive, &world.rigid) {
                    world.begin_step(
                        &PortBody::from_car_state(
                            &start,
                            cog,
                            wheels.max(0) as usize,
                            side.world_wheels,
                        ),
                        DT,
                    );
                }
            }
            let step = if roam.is_some() {
                entrant.roam(DT, 0, 0, Some(4), false, false, &grounds[index])
            } else {
                entrant.step(&frame, index + 1, &mut standings, &grounds[index])
            };
            if let Some((kind, _)) = step.action {
                *side.flags.actions.entry(kind).or_default() += 1;
            }
            if let Some((_, ticks)) = step.finished {
                side.flags.finish = Some(crate::race_board::tick_seconds(ticks));
                finished += 1;
            }
            // `racer_world_turn`.
            let turn = match (cog, entrant.drive.as_ref(), side.contact.as_ref()) {
                (Some(cog), Some(drive), Some(world)) => {
                    pair_state(drive, &world.rigid).map(|(now, wheels, _)| {
                        let wheels = wheels.max(0) as usize;
                        let previous = std::mem::replace(&mut side.world_wheels, wheels);
                        (now, PortBody::from_car_state(&now, cog, wheels, previous))
                    })
                }
                _ => None,
            };
            budget_turns.push((index, turn, cog));
        }
        // The world's one contact after every mover (`0x5FFA50`).
        let outs = {
            let mut turns: Vec<(&mut ContactWorld, PortBody)> = Vec::new();
            let mut owners = Vec::new();
            for (side, (index, turn, _)) in sides.iter_mut().zip(&budget_turns) {
                if let (Some(world), Some((_, port))) = (side.contact.as_mut(), turn) {
                    turns.push((world, *port));
                    owners.push(*index);
                }
            }
            let mut budget = chassis_contact::EventBudget::frame();
            let outs = chassis_contact::step_together(
                &mut turns,
                &world.triangles,
                &|low, high, drawn_walls, out| world.gather(low, high, drawn_walls, out),
                &mut budget,
                &|count, task| (0..count).for_each(task),
            );
            budget_left = budget.left();
            owners.into_iter().zip(outs).collect::<Vec<_>>()
        };
        // `racer_world_answer`: the body's count (`[car+0x3C]+0x18`) from
        // this contact, its own update reading it (`0x5ECBA0`).
        for entrant in entrants.iter_mut() {
            if let Some(drive) = entrant.drive.as_mut() {
                drive.body_touching = false;
            }
        }
        for side in sides.iter_mut() {
            side.stats = Default::default();
        }
        for (index, out) in outs {
            let entrant = &mut entrants[index];
            let side = &mut sides[index];
            side.stats = out.stats;
            side.hit_size = side.hit_size.max(out.stats.max_strength);
            let racer_tick = (entrant.clock * 4000.0) as u32;
            let Some(cog) = budget_turns[index].2 else {
                continue;
            };
            let Some((now, _)) = budget_turns[index].1 else {
                continue;
            };
            // A flagged polygon (`0x0200`) in its band strikes it
            // (`0x5B5050`), as `main.rs`'s racers.
            if out.stats.struck > 0 {
                if let Some(drive) = entrant.drive.as_mut() {
                    drive.struck();
                }
            }
            if out.stats.events > 0 {
                let state = out.body.car_state(cog);
                if let (Some(drive), Some(world)) = (entrant.drive.as_mut(), side.contact.as_ref())
                {
                    set_pair_state(drive, &world.rigid, &state);
                    drive.body_touching = true;
                }
                side.flags.world_events += out.stats.events;
                side.flags.wall_hits += out.stats.wall_hits;
                let point = out.stats.last_point.unwrap_or(now.position);
                if out.stats.wall_events > 0 {
                    side.flags.wall_time += DT;
                    let at = out.stats.wall_point.unwrap_or(point);
                    match side.wall_touch.as_mut() {
                        Some(record) if record.retained(racer_tick) => {
                            record.last_tick = racer_tick;
                            record.point = Some(at);
                        }
                        _ => {
                            side.wall_touch =
                                Some(crate::car_contact::Record::new(racer_tick, Some(at), 2, 0));
                        }
                    }
                }
                if out.stats.events > out.stats.wall_events {
                    let at = out.stats.face_point.unwrap_or(point);
                    match side.face_record.as_mut() {
                        Some(record) if record.retained(racer_tick) => {
                            record.last_tick = racer_tick;
                            record.point = Some(at);
                        }
                        _ => {
                            side.face_record =
                                Some(crate::car_contact::Record::new(racer_tick, Some(at), 2, 0));
                        }
                    }
                }
            }
            if let Some(world) = side.contact.as_mut() {
                world.take_impacts();
            }
        }
        // The cars' contact after the world's (`racers_contact!`, no player).
        {
            let ends: Vec<Option<(CarState, i32, bool)>> = entrants
                .iter()
                .zip(&sides)
                .map(|(entrant, side)| {
                    let world = side.contact.as_ref()?;
                    pair_state(entrant.drive.as_ref()?, &world.rigid)
                })
                .collect();
            let ghosted = |entrant: &Entrant| {
                entrant.drive.as_ref().is_some_and(|drive| {
                    drive.race_over || drive.ghost.running((entrant.clock * 4000.0) as u32)
                })
            };
            let mut hits = Vec::new();
            for first in 0..entrants.len() {
                for second in first + 1..entrants.len() {
                    let car = |k: usize| -> Option<crate::car_contact::Car> {
                        let world = sides[k].contact.as_ref()?;
                        let (end, wheels, grounded) = ends[k]?;
                        Some(crate::car_contact::Car {
                            shape: &world.shape,
                            rigid: &world.rigid,
                            start: starts[k].unwrap_or(end),
                            end,
                            grounded,
                            wheels,
                            allow_displacement: true,
                            state38: state38[k],
                            human: false,
                        })
                    };
                    let (Some(a), Some(b)) = (car(first), car(second)) else {
                        continue;
                    };
                    if !crate::car_contact::near(&a, &b) {
                        continue;
                    }
                    if ghosted(&entrants[first]) || ghosted(&entrants[second]) {
                        continue;
                    }
                    let pair = car_pairs.entry((first + 1, second + 1)).or_default();
                    if let Some(hit) = crate::car_contact::step(
                        &a,
                        &b,
                        pair,
                        DT,
                        contact_now,
                        &mut car_contact_seed,
                        pole,
                    ) {
                        hits.push((first, second, hit));
                    }
                }
            }
            for (first, second, hit) in hits {
                for (k, state, heavy) in [
                    (first, &hit.a, &hit.heavy[0]),
                    (second, &hit.b, &hit.heavy[1]),
                ] {
                    if let (Some(drive), Some(world)) =
                        (entrants[k].drive.as_mut(), sides[k].contact.as_ref())
                    {
                        drive.struck();
                        drive.body_touching = true;
                        set_pair_state(drive, &world.rigid, state);
                    }
                    if heavy.heavy {
                        state38[k] = 1;
                    }
                    sides[k].hit_size = sides[k].hit_size.max(heavy.strength);
                    sides[k].flags.car_hits += 1;
                }
            }
            car_pairs.retain(|_, pair| {
                pair.record
                    .as_ref()
                    .is_some_and(|r| r.retained(contact_now))
            });
            for (k, latched) in state38.iter_mut().enumerate() {
                if !car_pairs.keys().any(|&(a, b)| a == k + 1 || b == k + 1) {
                    *latched = 0;
                }
            }
        }
        for (index, entrant) in entrants.iter_mut().enumerate() {
            let side = &mut sides[index];
            let racer_tick = (entrant.clock * 4000.0) as u32;
            if side
                .face_record
                .as_ref()
                .is_some_and(|record| !record.retained(racer_tick))
            {
                side.face_record = None;
            }
            if side
                .wall_touch
                .as_ref()
                .is_some_and(|record| !record.retained(racer_tick))
            {
                side.wall_touch = None;
            }
            let wall = side.wall_touch.is_some();
            let Some(drive) = entrant.drive.as_mut() else {
                continue;
            };
            drive.contact = wall;
            // `0x604740` after the world's contact (`no_ground`): off every
            // polygon, then the lost route.
            if rule_a {
                drive.no_ground(world_frame, &grounds[index]);
                if roam.is_none() {
                    entrant.route_check(world_frame);
                }
            }
            let Some(drive) = entrant.drive.as_mut() else {
                continue;
            };
            // The checks, on the frame's last word.
            let since_go = game - COUNTDOWN;
            let p = drive.position();
            let mover = drive.mover();
            let here = format!(
                "{:.1} s at {:.1} {:.1} {:.1} node {:?} mover {mover}",
                since_go, p[0], p[1], p[2], drive.racer.route.node
            );
            let done = standings.has_finished(index + 1);
            if drive.was_reset {
                if let Some(note) = drive.reset_note.as_ref() {
                    side.flags.reset_count += 1;
                    match note.cause {
                        crate::ai_controller::ResetCause::NoGround => side.flags.no_ground += 1,
                        crate::ai_controller::ResetCause::UnderGround => {
                            side.flags.under_ground += 1
                        }
                        crate::ai_controller::ResetCause::LostRoute => side.flags.lost_route += 1,
                        _ => {}
                    }
                    if side.flags.resets.len() < 6 {
                        side.flags
                            .resets
                            .push(format!("{since_go:.1} s: {}", note.line()));
                    }
                }
                side.last = None;
                side.last_centre = None;
            }
            let centre = side
                .contact
                .as_ref()
                .and_then(|world| pair_state(drive, &world.rigid))
                .map(|(state, _, _)| state.position);
            if !holding {
                // The height of its centre of gravity (the pair state's),
                // which runs on across a change between the full car and
                // the mellow mover, whose `position` is the ground under
                // the one and the centre of the other; a belt car's line.
                if let Some((before, before_mover)) = side.last {
                    if mover == 4 || before_mover == 4 {
                        side.flags.belt_step = side.flags.belt_step.max((p[2] - before[2]).abs());
                    } else if let (Some(a), Some(b)) = (side.last_centre, centre) {
                        let rate = ((b[2] - a[2]) / DT).abs();
                        side.flags.quickest = side.flags.quickest.max(rate);
                        if rate > THROWN {
                            side.flags.thrown_frames += 1;
                            if side.flags.thrown.len() < 3 {
                                side.flags.thrown.push(format!("{rate:.0} m/s {here}"));
                            }
                        }
                    }
                }
                if mover == 4 {
                    side.flags.belt_frames += 1;
                    let near = match human {
                        Human::Beside => true,
                        Human::Parked | Human::Leader => {
                            let human = if human == Human::Parked { pole } else { leader };
                            let d: [f32; 3] = std::array::from_fn(|k| human[k] - p[k]);
                            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
                                < crate::ai_belt::FAR_BELT_REACH
                        }
                        Human::Away(metres) => metres < crate::ai_belt::FAR_BELT_REACH,
                    };
                    let early = (entrant.clock < crate::ai_belt::FAR_BELT_CLOCK || near)
                        && grounds[index].loaded(p);
                    // The rule is read at the racer's full planning only
                    // (`0x42ABD0`: its slot of eight frames, 0.2 s or more
                    // since its last), so a belt car may run on that long
                    // inside the reach before it is taken back.
                    side.flags.early_run = if early {
                        side.flags.early_run + DT
                    } else {
                        0.0
                    };
                    if side.flags.early_run > PLANNING_GAP && side.flags.early_belt.len() < 3 {
                        side.flags.early_belt.push(here.clone());
                    }
                } else {
                    side.flags.early_run = 0.0;
                }
                if world.data.sections.at([p[0], p[1]]).is_none() {
                    side.flags.off_frames += 1;
                    if side.flags.off.len() < 3 {
                        side.flags.off.push(here.clone());
                    }
                }
                // Through a wall: its centre of gravity crossed a solid
                // wall between two frames, not at a reset.
                if let (Some(a), Some(b)) = (side.last_centre, centre) {
                    if let Some((key, hit, behind)) = world.wall_crossed(a, b) {
                        let list = if behind {
                            &mut side.flags.walls_behind
                        } else {
                            &mut side.flags.walls_through
                        };
                        if list.len() < 5 {
                            list.push(format!(
                                "{since_go:.1} s polygon {key} at {:.1} {:.1} {:.1}, mover {mover}, {:.0} km/h",
                                hit[0],
                                hit[1],
                                hit[2],
                                drive.speed() * 3.6
                            ));
                        } else {
                            list.push(String::new());
                        }
                    }
                }
                // Stuck.
                let v = drive.velocity();
                let flat = v[0].hypot(v[1]);
                side.flags.driven += flat * DT;
                if since_go > STUCK_GRACE && !done && flat < STUCK_SPEED {
                    let from = *side.slow_since.get_or_insert(since_go);
                    if since_go - from >= STUCK_SECONDS && !side.stuck_logged {
                        side.stuck_logged = true;
                        side.flags.stuck.push(format!("from {from:.1} s, {here}"));
                    }
                } else {
                    if let (Some(from), true) = (side.slow_since, side.stuck_logged) {
                        if let Some(last) = side.flags.stuck.last_mut() {
                            last.push_str(&format!(", for {:.1} s", since_go - from));
                        }
                    }
                    side.slow_since = None;
                    side.stuck_logged = false;
                }
                // Laps.
                if entrant.laps > side.laps_seen {
                    side.flags.laps.push(since_go - side.lap_start);
                    side.lap_start = since_go;
                    side.laps_seen = entrant.laps;
                }
            }
            if trace.is_some_and(|(from, to)| since_go >= from && since_go <= to) {
                let v = drive.velocity();
                let touching = drive.touching.len();
                let (action, gas, gear) = (
                    drive.racer.action.as_ref().map(|a| a.kind),
                    drive.gas,
                    drive.gear(),
                );
                let forward = drive.pose().axes[0];
                let steer = f32::from(drive.steering_word as i16) * 9.587_380_2e-5;
                let aim = drive.racer.target_point;
                if let Some(id) = std::env::var("SWEEP_TRACE_SEGMENT")
                    .ok()
                    .and_then(|text| text.parse::<i32>().ok())
                    .filter(|_| index == 0 && trace.is_some_and(|(from, _)| since_go - from < DT))
                {
                    if let Some(segment) = drive.network().get(&id) {
                        for (k, node) in segment.nodes.iter().enumerate() {
                            println!(
                                "segment {id} node {k}: ({:.1},{:.1}) widths {:.2} {:.2} lanes {:?} speeds {:?} flags {:#x} conn {:?}",
                                node.xy[0],
                                node.xy[1],
                                f32::from(node.widths[0]) / 256.0,
                                f32::from(node.widths[1]) / 256.0,
                                node.lanes,
                                node.speeds,
                                node.flags,
                                node.connections,
                            );
                        }
                    }
                }
                if std::env::var_os("SWEEP_TRACE_PATH").is_some() {
                    let nodes: Vec<String> = drive
                        .racer
                        .route
                        .path
                        .nodes
                        .iter()
                        .take(12)
                        .map(|n| format!("({:.1},{:.1})", n[0], n[1]))
                        .collect();
                    println!(
                        "path {} {:.3}: {}",
                        entrant.driver,
                        since_go,
                        nodes.join(" ")
                    );
                    let lane = drive.racer.request.lane;
                    let elements: Vec<String> = drive
                        .racer
                        .route
                        .collection
                        .elements
                        .iter()
                        .map(|e| {
                            let p = e.lane_point(lane);
                            format!("{}:{}@({:.1},{:.1})", e.segment, e.index, p[0], p[1])
                        })
                        .collect();
                    println!(
                        "elements {} {:.3} lane {lane} offset {:.2}: {}",
                        entrant.driver,
                        since_go,
                        drive.racer.request.offset,
                        elements.join(" ")
                    );
                }
                let alt = drive.alternative_out.map_or(String::new(), |out| {
                    format!(
                        " alt {:?} desired {:.1} brake {:.2}",
                        out.branch,
                        out.desired_slip.unwrap_or(0.0).to_degrees(),
                        out.brake
                    )
                });
                println!(
                    "trace {} {:.3} s: {} | action {:?} gas {:.2} gear {} fwd {:.2} {:.2} steer {:.1} aim {:.1} {:.1}{alt} | v {:.2} {:.2} {:.2} centre {:?} events {} walls {} touching {} budget left {} | frame events {} walls {} displaced {} polygon {:?} at {:?}",
                    entrant.driver,
                    since_go,
                    entrant.status(),
                    action,
                    gas,
                    gear,
                    forward[0],
                    forward[1],
                    steer.to_degrees(),
                    aim[0],
                    aim[1],
                    v[0],
                    v[1],
                    v[2],
                    centre.map(|c| [c[0], c[1], c[2]]),
                    side.flags.world_events,
                    side.flags.wall_hits,
                    touching,
                    budget_left,
                    side.stats.events,
                    side.stats.wall_events,
                    side.stats.displaced,
                    side.stats.last_polygon,
                    side.stats.last_point,
                );
                if let Some(log) = side.contact.as_ref().and_then(|w| w.event_log.as_ref()) {
                    for line in log {
                        println!("  {} {line}", entrant.driver);
                    }
                }
                // `SWEEP_TRACE_PAIRS=1`: the car's live pairs after the
                // frame's contact.
                if let Some(world) = side
                    .contact
                    .as_ref()
                    .filter(|_| std::env::var_os("SWEEP_TRACE_PAIRS").is_some())
                {
                    for (k, pair) in world.pairs.iter().enumerate() {
                        println!(
                            "  {} pair {k} poly {} n.z {:.2} gap {:.4} band {} revisits {} box {}",
                            entrant.driver,
                            pair.polygon.key,
                            pair.polygon.normal[2],
                            pair.gap,
                            pair.in_band,
                            pair.revisits,
                            pair.use_box
                        );
                    }
                }
            }
            if let Some(log) = side.contact.as_mut().and_then(|w| w.event_log.as_mut()) {
                log.clear();
            }
            side.last = Some((p, mover));
            side.last_centre = centre.filter(|_| mover != 4);
        }
        let mut values = vec![0.0];
        values.extend(entrants.iter().map(|entrant| entrant.standing));
        standings.sort(&values);
        // A drag's knock-outs, as `main.rs` takes them each frame: a racer
        // totaled (`0x59FB70`), else its engine blown (`0x607A7E`), with no
        // result yet gets its code at the last unranked place, which parks it.
        if setup.mode == Mode::Drag && roam.is_none() {
            for (index, side) in sides.iter_mut().enumerate() {
                let Some(drive) = entrants[index].drive.as_ref() else {
                    continue;
                };
                let Some(code) = crate::drag_rules::out_code(
                    crate::drag_rules::totaled(side.hit_size, 0.0),
                    drive.engine_blown(),
                ) else {
                    continue;
                };
                let place = standings.last_unranked();
                if standings.assign(index + 1, place, code) {
                    let p = drive.position();
                    let met = side
                        .stats
                        .last_polygon
                        .map_or("a car".to_string(), |polygon| {
                            format!("polygon {polygon:?}")
                        });
                    let place = format!("{:.0} {:.0} {:.0}, {met}", p[0], p[1], p[2]);
                    side.flags.out = Some((code, game - COUNTDOWN, side.hit_size, place));
                    finished += 1;
                }
            }
        }
        game += DT;
        if finished == entrants.len() {
            break;
        }
    }
    for (side, ground) in sides.iter_mut().zip(&grounds) {
        side.flags.voids = ground.voids.get();
        if let (Some(from), true) = (side.slow_since, side.stuck_logged) {
            if let Some(last) = side.flags.stuck.last_mut() {
                last.push_str(&format!(", to the cap ({:.1} s)", game - COUNTDOWN - from));
            }
        }
    }
    let label = format!(
        "{} {} ({}, {}, {} lap{}, {}{})",
        number,
        race.track.title(),
        race.name,
        kind_name(race),
        setup.laps,
        if setup.laps == 1 { "" } else { "s" },
        data.region.name,
        if backward { ", backward" } else { "" },
    );
    let _ = started;
    Some(RaceSweep {
        label,
        length,
        racers: sides.into_iter().map(|side| side.flags).collect(),
        capped: capped - COUNTDOWN,
        seconds: started.elapsed().as_secs_f32(),
    })
}

/// `SWEEP_WALLS=x,y,r+x,y,r`: every upright polygon the racers' contact
/// takes within `r` of each point in plan, as the race keeps the world: its
/// key, the original's or a drawn wall's, its group (the collision
/// surface's low byte, a race barrier's when not 0), its race barrier tag,
/// one- or two-sided, its normal and its corners.
fn walls_probe(world: &RaceWorld, track: u32, points: &str) {
    for point in points.split('+') {
        let values: Vec<f32> = point
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        let [x, y, r] = values[..] else {
            continue;
        };
        let mut indices = Vec::new();
        world.gather([x - r, y - r], [x + r, y + r], true, &mut indices);
        let mut polygons = Vec::new();
        Polygon::collect(&world.triangles, &indices, &mut polygons);
        println!("walls {track} at ({x}, {y}) within {r} m:");
        for polygon in &polygons {
            if polygon.normal[2].abs() >= 0.7 {
                continue;
            }
            let triangle = &world.triangles[polygon.key];
            println!(
                "  {} {} group {:02X} tag {} {} n ({:.2} {:.2} {:.2}) flags {:04X} {:?}",
                polygon.key,
                if polygon.original { "orig" } else { "drawn" },
                triangle.collision_surface & 0xFF,
                triangle.barrier,
                if polygon.two_sided { "two" } else { "one" },
                polygon.normal[0],
                polygon.normal[1],
                polygon.normal[2],
                polygon.flags,
                polygon.slots[..polygon.count]
                    .iter()
                    .map(|p| format!("({:.2} {:.2} {:.2})", p[0], p[1], p[2]))
                    .collect::<Vec<_>>()
            );
        }
    }
}

/// A race's table.
fn print_race(sweep: &RaceSweep) -> Vec<String> {
    let mut lines = vec![format!(
        "== {}: route {:.0} m, cap {:.0} s, {:.1} s on the host ==",
        sweep.label, sweep.length, sweep.capped, sweep.seconds
    )];
    let times: Vec<f32> = sweep.racers.iter().filter_map(|r| r.finish).collect();
    let median = {
        let mut sorted = times.clone();
        sorted.sort_by(f32::total_cmp);
        sorted.get(sorted.len() / 2).copied()
    };
    lines.push(format!(
        "  {:<10} {:<12} {:>8} {:>6} {:>7} {:>5} {:>6} {:>5} {:>6} {:>5} {:>5} {:>6} {:>5} {:>5}",
        "driver",
        "car",
        "finish",
        "dz/dt",
        "thrown",
        "stuck",
        "resets",
        "belt",
        "early",
        "off",
        "thru",
        "walls",
        "cars",
        "voids"
    ));
    for racer in &sweep.racers {
        let slow = match (racer.finish, median) {
            (Some(finish), Some(median)) if finish > median * SLOW_FINISH => " SLOW",
            (None, _) if racer.out.is_some() => " OUT",
            (None, _) => " DNF",
            _ => "",
        };
        lines.push(format!(
            "  {:<10} {:<12} {:>8} {:>6.1} {:>7} {:>5} {:>6} {:>5} {:>6} {:>5} {:>5} {:>6} {:>5} {:>5}{}  laps {:?} actions {:?}",
            racer.driver,
            racer.car,
            racer
                .finish
                .map_or("-".to_string(), |finish| format!("{finish:.1}")),
            racer.quickest,
            racer.thrown_frames,
            racer.stuck.len(),
            racer.reset_count,
            racer.belt_frames,
            racer.early_belt.len(),
            racer.off_frames,
            racer.walls_through.len(),
            racer.wall_hits,
            racer.car_hits,
            racer.voids,
            slow,
            racer
                .laps
                .iter()
                .map(|lap| (lap * 10.0).round() / 10.0)
                .collect::<Vec<_>>(),
            {
                let mut actions: Vec<(i32, usize)> =
                    racer.actions.iter().map(|(&k, &n)| (k, n)).collect();
                actions.sort();
                actions
            }
        ));
        if let Some((code, at, size, place)) = &racer.out {
            lines.push(format!(
                "      {} out: {} at {at:.1} s, the hardest hit {size:.1}, at {place}",
                racer.driver,
                if *code == 9 {
                    "totaled"
                } else {
                    "a blown engine"
                }
            ));
        }
        for (what, list) in [
            ("thrown", &racer.thrown),
            ("stuck", &racer.stuck),
            ("reset", &racer.resets),
            ("early belt", &racer.early_belt),
            ("off", &racer.off),
            ("through", &racer.walls_through),
            ("behind", &racer.walls_behind),
        ] {
            for line in list.iter().filter(|line| !line.is_empty()) {
                lines.push(format!("      {} {what}: {line}", racer.driver));
            }
        }
    }
    lines
}

/// Every career race the port holds, by region, in the catalogue's order.
pub(crate) fn races(
    globalb: &[u8],
    catalogue: &Catalogue,
    only: &Option<Vec<u32>>,
) -> Vec<(&'static Region, Race)> {
    let mut out = Vec::new();
    for index in 0..catalogue.events.len() {
        let rounds = catalogue.events[index].tracks.len().max(1);
        for round in 0..rounds {
            let Some(race) = Race::of_round(catalogue, globalb, index, round) else {
                continue;
            };
            if race.track.track == 4000 || race.slots.is_empty() {
                continue;
            }
            let Some(region) = crate::track_region::held(&race.track.region) else {
                continue;
            };
            if only
                .as_ref()
                .is_some_and(|only| !only.contains(&(race.track.track as u32)))
            {
                continue;
            }
            out.push((region, race));
        }
    }
    out
}

/// The sweep. `#[ignore]`d: it races every career race (minutes).
#[test]
#[ignore]
fn racer_sweep() {
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    let Some(catalogue) = Catalogue::parse(&globalb) else {
        return;
    };
    let only: Option<Vec<u32>> = std::env::var("SWEEP_TRACKS").ok().map(|list| {
        list.split(',')
            .filter_map(|n| n.trim().parse().ok())
            .collect()
    });
    let human = Human::from_env();
    let seeds = seeds("SWEEP_SEED");
    let threads: usize = std::env::var("SWEEP_THREADS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(4);
    let list = races(&globalb, &catalogue, &only);
    println!(
        "{} races, {} seeds; the human {}",
        list.len(),
        seeds.len(),
        match human {
            Human::Beside => "beside each racer".to_string(),
            Human::Parked => "parked on the pole".to_string(),
            Human::Leader => "where the leader is".to_string(),
            Human::Away(metres) => format!("{metres} m from each racer"),
        }
    );
    let mut regions: Vec<&'static Region> = Vec::new();
    for (region, _) in &list {
        if !regions.contains(region) {
            regions.push(region);
        }
    }
    let worlds: Vec<(&'static Region, RegionData)> = regions
        .iter()
        .filter_map(|&region| load_region(region).map(|data| (region, data)))
        .collect();
    let jobs: Vec<(usize, &RegionData, &Race, u32)> = seeds
        .iter()
        .flat_map(|&seed| list.iter().map(move |entry| (entry, seed)))
        .enumerate()
        .filter_map(|(k, ((region, race), seed))| {
            worlds
                .iter()
                .find(|(r, _)| r == region)
                .map(|(_, data)| (k, data, race, seed))
        })
        .collect();
    let totals = std::sync::Mutex::new(Totals::default());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<(usize, Option<Vec<String>>, String)>> =
        std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(k, data, race, seed)) = jobs.get(at) else {
                    break;
                };
                let swept = sweep_race(&globalb, data, race, human, seed);
                if let Some(swept) = swept.as_ref() {
                    totals.lock().unwrap().add(&Totals::of(swept));
                }
                let summary = swept.as_ref().map_or_else(
                    || format!("{} {}: not raced", race.track.track, race.name),
                    summary_line,
                );
                let lines = swept.as_ref().map(print_race);
                if let Some(lines) = lines.as_ref() {
                    println!("{}", lines.join("\n"));
                }
                results.lock().unwrap().push((k, lines, summary));
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(k, _, _)| *k);
    println!("\n==== the sweep: {} races ====", results.len());
    println!("track race (event, type, laps, region): finished/racers, thrown, stuck, resets (of them off every polygon, under the ground, the route lost), early belt, off, through walls, slow, one-sided walls crossed from behind");
    for (_, _, summary) in &results {
        println!("{summary}");
    }
    println!("{}", totals.into_inner().unwrap().line());
}

/// One race's racers driven, the human where `SWEEP_HUMAN` says, and its
/// summary line (`race_sweep`'s races no career event runs), each racer's own
/// lines and the race's totals.
pub(crate) fn driven(
    globalb: &[u8],
    data: &RegionData,
    race: &Race,
    seed: u32,
) -> Option<(String, String, Totals)> {
    sweep_race(globalb, data, race, Human::from_env(), seed).map(|sweep| {
        (
            summary_line(&sweep),
            print_race(&sweep).join("\n"),
            Totals::of(&sweep),
        )
    })
}

/// One line for a race: the counts over its racers.
fn summary_line(sweep: &RaceSweep) -> String {
    let count = |f: &dyn Fn(&Flags) -> usize| sweep.racers.iter().map(f).sum::<usize>();
    let finished = sweep.racers.iter().filter(|r| r.finish.is_some()).count();
    let times: Vec<f32> = sweep.racers.iter().filter_map(|r| r.finish).collect();
    let mut sorted = times.clone();
    sorted.sort_by(f32::total_cmp);
    let median = sorted.get(sorted.len() / 2).copied();
    let slow = sweep
        .racers
        .iter()
        .filter(|r| {
            r.finish
                .zip(median)
                .is_some_and(|(finish, median)| finish > median * SLOW_FINISH)
        })
        .count();
    format!(
        "{}: {finished}/{}, thrown {}, stuck {}, resets {} (no ground {}, under {}, lost {}), early belt {}, off {}, through {}, slow {}, behind {}",
        sweep.label,
        sweep.racers.len(),
        count(&|r| usize::from(!r.thrown.is_empty())),
        count(&|r| r.stuck.len()),
        count(&|r| r.reset_count),
        count(&|r| r.no_ground),
        count(&|r| r.under_ground),
        count(&|r| r.lost_route),
        count(&|r| usize::from(!r.early_belt.is_empty())),
        count(&|r| usize::from(r.off_frames > 0)),
        count(&|r| r.walls_through.len()),
        slow,
        count(&|r| r.walls_behind.len()),
    )
}

/// `0x604740` on the shipped cook (`no_ground`): the building blocks the
/// racers ran into are off every polygon in the original's ground, which the
/// cook keeps whole (every polygon of `0x34134` without `0x0200`), and the
/// roads beside them are not. XB_Shore_HotelH's footprint, where 4083's
/// racer ran in (section C02's grid C22, its 32 m cell empty), and the block
/// past fence C78F7213, where 4022's three did, against the road at each;
/// out of every section nothing is asked.
#[test]
fn the_building_blocks_the_racers_ran_into_are_off_every_polygon() {
    let Some(data) = load_region(&crate::track_region::BAYVIEW) else {
        return;
    };
    let world = RaceWorld::new(&data, &crate::race_barriers::On::none());
    let off = |at: [f32; 2]| {
        crate::world_ground::off_every_polygon(
            &world.triangles,
            &world.drive,
            &mut crate::original_ground::Recent::default(),
            Some(&data.sections),
            &|section| world.span(section),
            at,
        )
    };
    for at in [[-1545.8, 590.2], [-1520.0, 610.0], [-1640.0, 824.0]] {
        assert!(off(at), "{at:?}: a building block");
    }
    for at in [[-1580.0, 566.0], [-1600.0, 600.0], [-1650.0, 810.0]] {
        assert!(!off(at), "{at:?}: the road");
    }
    assert!(!off([-20_000.0, 20_000.0]), "out of every section");
}
