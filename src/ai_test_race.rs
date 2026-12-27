//! A second car in a test run (item 160, S10, S9 and S12 of
//! `tools/research-opponents/OPPONENTS.md`). Ours: the original's test runs
//! are solo, and a Developer row puts an opponent on the grid's second slot
//! to see the AI race (a request of 2026-10-05: an AI car in every
//! race type before the next build).
//!
//! - **The car** is the one `0x4FEAF0` would pick against the player's
//!   (`ai_opponent_car::pick_model`: the region's roster shuffled, the first
//!   within the doubling margin of the player's score, `allowSame` set),
//!   each model's score its first rating row's. Stock, with the
//!   race mode's changes to its record (`0x5B4DC0`, as the player's): its
//!   parts and looks are S6's next piece.
//! - **Its mover** (`0x5F4400`): full physics (1) in a drag or a drift
//!   (`0x401950`), the player's model as a second instance (`vita_vehicle`,
//!   [`FullCar`]); otherwise the mellow mover (3, `ai_mellow`), as the
//!   original's ordinary racer runs. Street X's friction circle is 2
//!   (`0x7A1974`).
//! - **Its driver** (`0x4260B0`): the alternative driver in a drift
//!   (`ai_alternative`, `0x416120`), otherwise the shared driver, a skill-5
//!   racer (`ai_racer`) on the track's route file, the collection tuned by
//!   the car's class and its drive curve (`car_ratings::drive_acceleration`,
//!   the performance's `+0x55C`). A drag's racer revs through the
//!   countdown's last seconds and keeps its lane (`ai_racer`).
//! - **For the draw**, the body's frame and each wheel's travel, steering
//!   and roll.
//! - **Its nitrous** (`ai_nitrous`, item 89): the bottle its record holds
//!   (`car_nitrous::Setup::from_record`: the nitrous part the caller fitted,
//!   none in a drift or Street X, whose race mode empties it), the
//!   controller's request each frame after the racer has planned, and what
//!   firing does: the full car's `DriveInput::nitrous`, the mellow mover's
//!   boost level, and the shared driver's gas latch.
//!
//! Not yet: a drag's wall and contact actions, the opponent's drift points,
//! its sound (S11), the bottle's refill by the race's progress.
//!
//! A career race carries several of these (`career_field`): each its own
//! [`Role`] in the field and [`Standings`] over all the racers.

use std::sync::Arc;

use crate::ai_alternative::Alternative;
use crate::ai_belt::{Belt, BeltCar, BeltWheel, Driving, Geometry, WheelSpec};
use crate::ai_collection::Network;
use crate::ai_mellow::{Car, Ground, Mellow, MellowSpec};
use crate::ai_nitrous;
use crate::ai_opponent_car::{pick_model_where, RatingTables};
use crate::ai_pace::AiTuning;
use crate::ai_planner::Curve;
use crate::ai_racer::{
    collection_tuning, mellow_car, steering_radians, RaceView, Racer, RacerCar, RacerWorld,
};
use crate::ai_route::{CollectionTuning, RaceModes, RouteFile};
use crate::car_nitrous::{Bottle, Setup};
use crate::chassis_ground::place_car_point;
use crate::test_track::Mode;
use crate::vita_vehicle::{self, DriveInput, VehicleConfig, VehicleState};

/// The racer's skill (`K.virtual78`, 0 to 9): the middle.
pub const SKILL: i32 = 5;

/// An opponent's place in the field and its driver's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Role {
    /// The racer's index among the race's cars, the player's 0: the frame of
    /// eight it plans on (`0x42ABD0`, `ai_actions::schedule`).
    pub slot: usize,
    /// How many cars the race holds.
    pub cars: usize,
    /// The driver's skill row, 0 to 9 (`K.virtual78`, the descriptor's byte
    /// `+0x901`: a career event's per-opponent byte, `career_field::skill`).
    pub skill: i32,
    /// The shared driver's pace (`0x783A28` by the event's driver table,
    /// `+0x22C`): 1 on a test run.
    pub pace: f32,
    /// The race has an active race route (`0x88F2BE`): a racer takes its
    /// direction from the route's segments (`0x40F750`) and so keeps it round
    /// a spin, where it would take the direction of its travel. Every race
    /// type builds one, a drag included (`0x57A6B1`..`0x57A6E2`); only free
    /// roam resets it (`0x5D9A60`).
    pub route: bool,
}

impl Default for Role {
    /// A test run's: the second of two cars, the middle skill, full pace.
    fn default() -> Role {
        Role {
            slot: 1,
            cars: 2,
            skill: SKILL,
            pace: 1.0,
            route: false,
        }
    }
}

/// The race clock's ticks a second (`0x86518C`).
const TICKS: f32 = 4000.0;
/// The full-physics car's step, the player's (`main.rs`'s
/// `FIXED_PHYSICS_STEP`).
const STEP: f32 = 1.0 / 120.0;
/// `0x4B18967F`: an unused human slot's distance (`0x609E71`), metres.
const NO_HUMAN: f32 = 9_999_999.0;

/// The opponent's model: its `CarTypeInfo` index and collection name.
pub fn pick(
    globalb: &[u8],
    player_model: usize,
    seed: u32,
    exists: &dyn Fn(&str) -> bool,
) -> Option<(usize, String)> {
    pick_among(globalb, player_model, seed, false, -1.0, exists)
}

/// An opponent's model as [`pick`] makes it (`0x4FEAF0`, item 180, N57c's
/// B19): from an SUV race's roster when `suv` (`0x7F6DDC`, the event's
/// byte), each opponent drawn on its own with `allowSame` set (`0x5260B0`),
/// so the player's model and another opponent's may come again. `wanted`
/// is the score the draw wants, 0 to 10 (a career slot's stage skill or the
/// player's car's current score, `0x5B6990`); negative takes the player's
/// model's own first row's (a test run's). Ours: a model whose files are
/// not on the card (`PEUGOT106`, `CORSA`) gives way to the next within the
/// margin, the install's constraint outside the picker.
pub fn pick_among(
    globalb: &[u8],
    player_model: usize,
    seed: u32,
    suv: bool,
    wanted: f64,
    exists: &dyn Fn(&str) -> bool,
) -> Option<(usize, String)> {
    pick_among_state(globalb, player_model, seed, suv, wanted, exists)
        .map(|(model, name, _)| (model, name))
}

/// [`pick_among`] with the generator's state after the draw
/// (`ModelPick::state`), which the car's look continues (`racer_dress`).
pub fn pick_among_state(
    globalb: &[u8],
    player_model: usize,
    seed: u32,
    suv: bool,
    wanted: f64,
    exists: &dyn Fn(&str) -> bool,
) -> Option<(usize, String, u32)> {
    let tables = RatingTables::from_globalb(globalb)?;
    let names = crate::car_suspension::player_car_names(globalb);
    let score = |model: usize| {
        tables
            .tables
            .get(model)
            .and_then(|rows| rows.first())
            .map_or(f64::MAX, |row| tables.score(row.rating))
    };
    let usable = |model: i32| {
        let model = usize::try_from(model).ok()?;
        let (_, name) = names.iter().find(|(index, _)| *index as usize == model)?;
        exists(name).then(|| (model, name.clone()))
    };
    let picked = pick_model_where(
        seed,
        player_model,
        &score,
        wanted,
        suv,
        0,
        true,
        0,
        &[-1; 6],
        &|model| usable(model).is_none(),
    );
    // The scan's own pick, else the shuffled order's first usable (when no
    // model came within the margin's 128 doublings).
    usable(picked.model)
        .or_else(|| picked.order.iter().find_map(|&model| usable(model)))
        .map(|(model, name)| (model, name, picked.state))
}

/// A car on full physics (mover 1): the player's model run for a second
/// car, its xy beside its state as the player's `test_position` is, its
/// wheels on what the `Ground` answers under each (`0x5E72E0` from the
/// hub, as the player's `original_wheel_heights` asks).
#[derive(Clone, Debug)]
pub struct FullCar {
    pub config: VehicleConfig,
    pub state: VehicleState,
    /// The model's origin, x and y; `state.z` is the ground it stands on.
    pub position: [f32; 2],
    /// From the ground the car stands on to its model's origin.
    pub ground_offset: f32,
}

impl FullCar {
    /// At rest on `grid`'s ground, facing its heading.
    pub fn new(
        config: VehicleConfig,
        ground_offset: f32,
        grid: ([f32; 3], f32),
        ground: &dyn Ground,
    ) -> FullCar {
        let (p, heading) = grid;
        let floor = ground
            .under([p[0], p[1], p[2] + 2.0])
            .map_or(p[2], |(z, _)| z);
        let state = VehicleState::at(floor, heading, config.idle_rpm);
        FullCar {
            config,
            state,
            position: [p[0], p[1]],
            ground_offset,
        }
    }

    /// The ground under each wheel of a car at `position`, asked from its
    /// hub.
    fn heights(
        config: &VehicleConfig,
        state: &VehicleState,
        position: [f32; 2],
        ground: &dyn Ground,
    ) -> [Option<f32>; 4] {
        std::array::from_fn(|k| {
            let wheel = config.wheels[k];
            let p = place_car_point(
                [wheel.x, wheel.y, 0.0],
                [position[0], position[1], state.z],
                state.heading,
                state.pitch,
                state.roll,
            );
            ground
                .under([p[0], p[1], p[2] + wheel.radius.max(0.0)])
                .map(|(height, _)| height)
        })
    }

    /// One fixed step, its origin moved as the player's is: by the body's
    /// velocity and its turn about the centre of gravity.
    pub fn step(&mut self, input: DriveInput, ground: &dyn Ground, dt: f32) {
        let (config, position) = (&self.config, self.position);
        let heights = Self::heights(config, &self.state, position, ground);
        vita_vehicle::step_over(
            &mut self.state,
            config,
            input,
            heights,
            &mut |state, moved| {
                let on = [position[0] + moved[0], position[1] + moved[1]];
                Self::heights(config, state, on, ground)
            },
            dt,
        );
        let v = self.state.origin_velocity(self.config.yaw_centre());
        self.position[0] += v[0] * dt;
        self.position[1] += v[1] * dt;
    }

    /// What a racer reads of it (`C+0x60`, `+0x70`, `+0x42C`, the wheels'
    /// contact and slips, the slip angle).
    pub fn racer_car(&self, half: [f32; 2]) -> RacerCar {
        let state = &self.state;
        let v = state.world_velocity();
        let slips = std::array::from_fn(|k| {
            let w = &state.wheels[k];
            let lateral = w.contact_speed * w.slip_angle.tan().clamp(-10.0, 10.0);
            (w.longitudinal_slip, lateral)
        });
        RacerCar {
            position: [self.position[0], self.position[1], state.z],
            velocity: [v[0], v[1], state.vertical_speed],
            heading: state.heading,
            forward_speed: state.longitudinal_speed,
            half_width: half[0],
            half_length: half[1],
            front_contact: state.wheels[0].in_contact || state.wheels[1].in_contact,
            wheel_contact: state.wheels.iter().any(|w| w.in_contact),
            slips,
            slip_angle: state.slip_angle,
            coord: 0.0,
            model_flag: false,
            mover: 1,
            participant: false,
        }
    }
}

/// How fast a racer's route may raise the ground under its car, m/s (ours):
/// a 10% grade at 40 m/s is 4, and a longer, steeper climb only lags (the
/// plane is under the car, not a surface it is seen on). Where two routes
/// join at different heights (a road under a bridge, a ramp onto one; the
/// step is a metre or two), the ground rises at this rate rather than all at
/// once, which threw the car at 30 m/s.
const LAG_RATE: f32 = 4.0;
/// The steepest grade a route's ground is given (ours): two nodes close
/// together at different heights are a slope, not a wall.
const GRADE_MAX: f32 = 0.4;
/// How many nodes either side of the racer's own its route's height is looked
/// for among (ours).
const REACH_NODES: usize = 8;

/// A plane of ground under a car (ours): its height at the car's place, `at`,
/// rising `grade` a metre along the unit vector `along`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plane {
    at: [f32; 2],
    z: f32,
    along: [f32; 2],
    grade: f32,
}

/// The ground where the world's has not been loaded (ours): a plane at the
/// height of the racer's own route (`Opponent::route_plane`). Bayview streams
/// its collision about the player (`residency_policy`: a halo of 48 m, a
/// disc of 120 m, a cone ahead), so an opponent a few hundred metres off it
/// finds no polygon under its wheels and would fall for ever. The routes'
/// nodes carry their height (`+0x12`, 1/8 m); the original's cars with no
/// physics body of their own take the belt mover (mover 4, `0x5F46A0`, N10 b:
/// not read), which this plane stands in for, ours.
struct RouteGround<'a> {
    world: &'a dyn Ground,
    plane: Option<Plane>,
}

impl Ground for RouteGround<'_> {
    /// The world's, never the route's plane.
    fn loaded(&self, point: [f32; 3]) -> bool {
        self.world.loaded(point)
    }

    /// The world's, never the route's plane.
    fn off_every_polygon(&self, at: [f32; 2]) -> bool {
        self.world.off_every_polygon(at)
    }

    /// The world's, never the route's plane.
    fn original_height(&self, point: [f32; 3]) -> Option<f32> {
        self.world.original_height(point)
    }

    fn under(&self, point: [f32; 3]) -> Option<(f32, [f32; 3])> {
        self.world.under(point).or_else(|| {
            let plane = self.plane?;
            let reach = (point[0] - plane.at[0]) * plane.along[0]
                + (point[1] - plane.at[1]) * plane.along[1];
            let scale = 1.0 / (1.0 + plane.grade * plane.grade).sqrt();
            Some((
                plane.z + plane.grade * reach,
                [
                    -plane.grade * plane.along[0] * scale,
                    -plane.grade * plane.along[1] * scale,
                    scale,
                ],
            ))
        })
    }
}

/// The mover the opponent runs.
#[derive(Clone, Debug)]
pub enum Body {
    Mellow(Mellow),
    Full(Box<FullCar>),
    Belt(Box<BeltBody>),
}

/// One wheel of a racer as the skid marks and the tyre smoke read it
/// (item 181, [`Opponent::wheel_traces`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelTrace {
    /// Where it meets the ground, world.
    pub contact: [f32; 3],
    /// The contact's velocity, world, horizontal, m/s.
    pub velocity: [f32; 2],
    /// Its axle, world, horizontal, unit.
    pub axle: [f32; 2],
    /// On the ground.
    pub down: bool,
    pub sliding: bool,
    /// The friction circle's share in use, 0 to 1, and the load, N.
    pub friction_use: f32,
    pub load: f32,
    /// The slip along the wheel while it slides, and the contact's speed
    /// across it, m/s: the smoke's slide.
    pub slide: f32,
    pub side: f32,
    /// The slip along the wheel as its sounds read it (`car+0x3B4 + 8i`):
    /// on full physics the slide above, on the mellow mover the slip itself
    /// at any size, the road's speed less the tread's (`0x5A2E99`).
    pub slip: f32,
    pub rear: bool,
}

/// A car on the belt mover (mover 4, `ai_belt`): the mover and the car's
/// fields it writes.
#[derive(Clone, Debug)]
pub struct BeltBody {
    pub belt: Belt,
    pub car: BeltCar,
}

/// The car's lanes the race reads beside the mover's.
#[derive(Clone)]
pub struct Opponent {
    pub model: usize,
    pub name: String,
    pub mode: Mode,
    /// The raced track's flags (`*0x883DAC + 0x94`, `career_race`'s
    /// `TrackInfo::flags`): its event friction (`0x2000`) the mellow
    /// mover's (`0x5A38E0`). 0 until the caller sets them.
    pub track_flags: u32,
    /// The raced track's group (`*0x883DAC + 0xF6`, `TrackInfo::group`):
    /// 1 lets I just got hit! run before the start's gate opens. 0 until
    /// the caller sets it.
    pub track_group: u8,
    /// The raced track's start hold (`*0x883DAC + 0xE4`), -1 for none,
    /// which the road goal reads (`0x413CC0`). -1 until the caller sets it.
    pub track_gate: f32,
    /// `T+0xE8` in a drag (`car_driveline::racer_travel`): the race's
    /// difficulty's outside the career, else 1. Set by
    /// [`Opponent::set_drag_travel`].
    drag_travel: f32,
    /// Its record's braking terms (`0x40DEE0`).
    brake: Option<crate::ai_controller::BrakeTerms>,
    /// The track's driving lines, one decode shared by a field's cars.
    file: Arc<RouteFile>,
    tuning: AiTuning,
    collection: CollectionTuning,
    /// The car's class, 0 the best (`0x5B4DC0`'s byte `+4`).
    level: u8,
    /// The model's SUV byte (`+0x88A`).
    suv: bool,
    /// Its rating on 0 to 10, the sliding grip's.
    rating: f32,
    spec: MellowSpec,
    /// The car's drive curve (`0x5B5380`), its grip inputs and wheels, for
    /// the belt mover.
    drive: Curve,
    geometry: Geometry,
    wheel_specs: [WheelSpec; 4],
    /// `car+0x5C0`: the world's ground is loaded under it.
    pub resident: bool,
    /// The full-physics car's config and its ground offset (`car+0x5CC`),
    /// and whether the race's own mover is full physics (a drag's or a
    /// drift's, `0x5F4400`).
    full: Option<(VehicleConfig, f32)>,
    default_full: bool,
    half: [f32; 2],
    grid: ([f32; 3], f32),
    seed: u32,
    pub role: Role,
    /// The height of the route's ground under it, which rises at most
    /// [`LAG_RATE`] (`route_plane`).
    lag: Option<f32>,
    pub racer: Racer,
    /// The alternative driver, in a drift.
    pub alternative: Option<Alternative>,
    /// Its last frame's output, for the sweep's trace.
    pub alternative_out: Option<crate::ai_alternative::Output>,
    pub body: Body,
    frame: i64,
    /// Each wheel's roll on the mellow mover, radians, for the draw.
    pub roll: [f32; 4],
    /// A LAN racer's hydraulics, lifted by the pressure its console sends
    /// (`remote_frame`), and whether its last frame's reset ghost ran.
    lift: crate::car_hydraulics::Lift,
    remote_ghost: bool,
    /// The last frame's handbrake and the clutch's flag, for the log.
    pub handbrake: f32,
    /// The last frame's steering word (`D+0x1E0`), for a drift's points
    /// (item 180: the car's `+0x118` from it).
    pub steering_word: u16,
    /// The last frame's gas pedal (`D+0x20C`), 0 to 1: the nitrous sound's
    /// classifier reads it (`0x5ECDB0`, S13 step 5).
    pub gas: f32,
    /// Past the line (N30): goal 11, Park (`0x40CB80`), its Stop driving
    /// action 16 (`0x42F6E0`): the target 0, gas 0, brake 1, the shared
    /// driver still steering its path. The caller sets it once the racer has
    /// a result (`0x606CB0`'s tail, `0x60710C`).
    pub parked: bool,
    /// Its nitrous (item 89): the bottle its record holds and the
    /// controller's stamps.
    pub nitrous: ai_nitrous::Controller,
    /// What the controller did this frame, for the caller to take.
    pub nitrous_event: Option<ai_nitrous::Event>,
    /// The lane speeds along the collection the controller reads, the list
    /// kept between frames (ours, item 62: no heap call a frame).
    nitrous_speeds: Vec<f32>,
    /// Against a wall (set by the caller from the racer's world contact): a
    /// record of the body's that `0x5A0160` holds for, a type-3 body whose
    /// normal's height is under 0.1, which `0x40D850` refuses; a car pair's
    /// record is none.
    pub contact: bool,
    /// Its body touching (set by the caller after the world's contact and
    /// the cars'): the collision body's count (`[car+0x3C]+0x18`) that
    /// `0x5FC050` and `0x5ECBA0` read in the next update, any face, wall or
    /// car met in the last contact.
    pub body_touching: bool,
    /// The race's finish as the request reads it (`career_field::Entrant`
    /// sets it).
    pub finish: ai_nitrous::Finish,
    /// Its draft (`+0x4DC`, `car_draft`), set by the caller each frame from
    /// the cars ahead: off the mellow mover's drag, the full car's aero and
    /// the belt's available acceleration.
    pub draft: f32,
    /// Its Stability Control On (`stability_control`): the first local
    /// player's at the race's setup (`0x403C20`), which the caller latches
    /// once; `None` drives On, the chassis before the option.
    pub stability_on: Option<bool>,
    /// The cars about it, its own among them by [`Self::id`] (item 180,
    /// `ai_controller::Other`), set by the caller each frame; none in a race
    /// of one.
    pub others: Vec<crate::ai_controller::Other>,
    /// Its object id among them (ours: its index among the race's cars,
    /// the player's 0).
    pub id: i32,
    /// Its contacts this frame (`ai_controller::Touching`), set by the
    /// caller.
    pub touching: Vec<crate::ai_controller::Touching>,
    /// The human cars' places (`0x5F1160`'s points), set by the caller.
    pub humans: Vec<[f32; 3]>,
    /// What the race tells its controller beyond the frame, set by the
    /// caller.
    pub standing: RaceStanding,
    /// Its reset ghost (`+0x974`, `+0x978`, N38's `reset_ghost`).
    pub ghost: crate::reset_ghost::Timer,
    /// Its race over (`+0x998`, `0x5EC060`): `0x606CB0`'s third argument,
    /// an AI car out of a Lap KO or done in an outrun. Its pairs are ghosts,
    /// it blinks for 2 s and then is not drawn.
    pub race_over: bool,
    /// The last frame's velocity, and the acceleration from it (`+0x80`;
    /// ours: the movers' own field is not read).
    velocity_before: Option<[f32; 3]>,
    pub accel: [f32; 3],
    /// A reset (`0x6012B0`) was consumed this frame, for the caller's log.
    pub was_reset: bool,
    /// The reset asked this frame: why, from where, and where it put the
    /// car (ours, for the runlog).
    pub reset_note: Option<ResetNote>,
    /// The full car's engine heat at its highest since the go, raised each
    /// frame of a drag (ours, for the runlog; zeroed by [`Self::reset`]).
    pub heat_peak: f32,
}

/// A reset as the runlog reads it (item 180): its cause, the car's place
/// and road node before, its place after, and whether the car was placed
/// (with no node the original spends the request and moves nothing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResetNote {
    pub cause: crate::ai_controller::ResetCause,
    pub from: [f32; 3],
    pub node: Option<(i32, i32)>,
    pub to: [f32; 3],
    pub placed: bool,
}

impl ResetNote {
    /// The runlog's words.
    pub fn line(&self) -> String {
        let node = self.node.map_or("none".to_string(), |(segment, index)| {
            format!("{segment}:{index}")
        });
        if self.placed {
            format!(
                "from {:.1} {:.1} {:.1} (node {node}) to {:.1} {:.1} {:.1}; {}",
                self.from[0],
                self.from[1],
                self.from[2],
                self.to[0],
                self.to[1],
                self.to[2],
                self.cause.line()
            )
        } else {
            format!(
                "asked at {:.1} {:.1} {:.1} with no road node, not moved; {}",
                self.from[0],
                self.from[1],
                self.from[2],
                self.cause.line()
            )
        }
    }
}

/// What the race tells a racer's controller beyond its frame (item 180).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RaceStanding {
    /// `0x89E7B0`: 0 free roam, 7 an outrun; any other a race (the caller's
    /// 1).
    pub race_type: i32,
    /// `+0x8FC`: its coordinate on the race's route, and the route's length
    /// on a loop (`0x5D5CD0`'s wrap).
    pub route: f32,
    pub looped: Option<f32>,
    /// `|participant+0x18| x 0x88F2B0`: its progress's speed along the
    /// route, m/s.
    pub progress_speed: Option<f32>,
    /// It has its result (`0x5EE250`).
    pub finished: bool,
    /// What its race's speed request reads (`0x4172D0`).
    pub catchup: crate::ai_controller::CatchUp,
    /// The career's stage, in the career (an outrun's road speed,
    /// `0x41C7E4`).
    pub career_stage: Option<i32>,
    /// The raced track (`*0x883DAC + 0x8A`) and its direction
    /// (`0x89E7A4`), for a drag's exclusion rows (`0x40B110`).
    pub track: i32,
    pub backward: bool,
}

/// The body for the draw: the model's origin in the world and its forward,
/// left and up axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub origin: [f32; 3],
    pub axes: [[f32; 3]; 3],
}

/// Whether the race runs a racer on full physics (`0x5F4400`: the drag
/// gate, or `0x401950`'s drift).
pub fn full_physics(mode: Mode) -> bool {
    matches!(mode, Mode::Drag | Mode::Drift)
}

/// Where a LAN racer's snapshots have its car this frame (item 203): the
/// drawn pose, its origin's velocity and its spin about the world's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemotePlace {
    pub pose: Pose,
    pub velocity: [f32; 3],
    pub spin: [f32; 3],
}

/// What a LAN racer's console sent of its car, as it stands this frame
/// (`0x5F8900`'s fields).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RemoteInput {
    /// None once its snapshots are too old to carry it.
    pub place: Option<RemotePlace>,
    /// `D+0x1E0`: the front wheels' angle, a word.
    pub steering_word: u16,
    /// `D+0x20C`, `D+0x214`, `D+0x210`.
    pub gas: f32,
    pub brake: f32,
    pub handbrake: f32,
    /// `C+0x434`: 0 reverse, 1 neutral, 2 first.
    pub gear: u8,
    /// `C+0x440`.
    pub rpm: f32,
    /// The hydraulics' pressure (`D+0x1FC..+0x208`).
    pub hydraulics: [f32; 4],
    /// Its nitrous firing, and the bottle's seconds.
    pub nitrous: bool,
    pub charge: f32,
    /// Its reset's ghost running.
    pub ghost: bool,
}

/// A LAN racer's brake once its snapshots stop (`0x5F8AF0`: 0.7 with the
/// gas, the handbrake and the steering at 0).
const REMOTE_LOST_BRAKE: f32 = 0.7;

impl Opponent {
    /// `name` at `grid` (its place on the ground and heading) on the track
    /// whose route file is `file`, raced in `mode`: `record` its
    /// `CarTypeInfo` record as the race builds it, `half` its half width
    /// and length, `full` its full-physics config and ground offset.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        globalb: &[u8],
        record: &[u8],
        model: usize,
        name: &str,
        mode: Mode,
        file: Arc<RouteFile>,
        grid: ([f32; 3], f32),
        half: [f32; 2],
        normalisers: &crate::car_ratings::Normalisers,
        full: Option<(VehicleConfig, f32)>,
        seed: u32,
        role: Role,
        ground: &dyn Ground,
    ) -> Option<Opponent> {
        let tuning = AiTuning::from_globalb(globalb)?;
        let readouts = crate::car_ratings::readouts(record, 0x2C0, 0, normalisers)?;
        let (values, end) = crate::car_ratings::drive_acceleration(record, 0x2C0)?;
        let drive = Curve {
            min: 0.0,
            reciprocal: (63.0 / end) as f32,
            values: values.iter().map(|&v| v as f32).collect(),
        };
        // The model's SUV byte (`+0x88A`, N57b B08): an SUV's own braking
        // and grip rows (`0x5D4650`) and the driver's parameter family.
        let suv = record.get(0x88A).is_some_and(|&byte| byte != 0);
        let collection = collection_tuning(usize::from(readouts.class), suv, drive.clone());
        let geometry = Geometry::from_record(record)?;
        let wheel_specs = WheelSpec::from_record(record)?;
        let spec = MellowSpec::from_record(record, 0x2C0)?;
        let rating = crate::car_ratings::rating_of_ten(readouts.rating, normalisers) as f32;
        // Every racer keeps its full-physics model (`car+0x5CC`): a drag's
        // and a drift's run on it, an ordinary racer's takes it while its
        // controller's timer asks (`0x42C0C0`, N57b B04).
        let default_full = full_physics(mode);
        let nitrous = ai_nitrous::Controller::new(
            ai_nitrous::Row::of(&tuning, role.skill),
            Bottle::new(Setup::from_record(record).unwrap_or_default()),
        );
        let body = place(
            &spec,
            rating,
            full.as_ref().filter(|_| default_full),
            grid,
            ground,
        );
        let resident = ground.loaded(grid.0);
        let mut opponent = Opponent {
            model,
            name: name.to_string(),
            mode,
            track_flags: 0,
            track_group: 0,
            track_gate: -1.0,
            drag_travel: 1.0,
            brake: crate::ai_controller::BrakeTerms::from_record(record),
            file,
            tuning,
            collection,
            level: readouts.class,
            suv,
            rating,
            spec,
            drive,
            geometry,
            wheel_specs,
            resident,
            full,
            default_full,
            half,
            grid,
            seed,
            role,
            lag: None,
            racer: Racer::new(role.skill, role.pace, seed),
            alternative: (mode == Mode::Drift).then(Alternative::new),
            alternative_out: None,
            body,
            frame: 0,
            roll: [0.0; 4],
            lift: crate::car_hydraulics::Lift::default(),
            remote_ghost: false,
            handbrake: 0.0,
            steering_word: 0,
            gas: 0.0,
            parked: false,
            nitrous,
            nitrous_event: None,
            nitrous_speeds: Vec::new(),
            contact: false,
            body_touching: false,
            finish: ai_nitrous::Finish::default(),
            draft: 0.0,
            stability_on: None,
            others: Vec::new(),
            id: role.slot as i32,
            touching: Vec::new(),
            humans: Vec::new(),
            standing: RaceStanding::default(),
            ghost: crate::reset_ghost::Timer::default(),
            race_over: false,
            velocity_before: None,
            accel: [0.0; 3],
            was_reset: false,
            reset_note: None,
            heat_peak: 0.0,
        };
        opponent.fit_drivetrain();
        Some(opponent)
    }

    /// A drag racer's shift ranges (PhysMov's constructor,
    /// `0x5B618E..0x5B625A`): in a drag, a racer's (descriptor type 2) skill
    /// `K.virtual78` clamped to 0..9 and compared with itself, so a skill of
    /// 0 to 9 takes its row of the AI tuning
    /// (`ai_pace::SkillRow::drag_shift_ranges`) and a negative one, or one
    /// over 9, keeps the constructor's (`jne` at `0x5B6202`).
    fn drag_ranges(&self) -> Option<[[f32; 2]; 3]> {
        if self.mode != Mode::Drag {
            return None;
        }
        let skill = usize::try_from(self.role.skill).ok().filter(|&s| s <= 9)?;
        self.tuning
            .rows
            .get(skill)
            .map(|row| row.drag_shift_ranges())
    }

    /// The ranges written into a full body's transmission, as every new
    /// PhysMov copies them (`0x5B5CC0`); a body on another mover, or a race
    /// not a drag, keeps the constructor's.
    /// In a drag its clutch travel's scale too (`T+0xE8`,
    /// `0x5B618E..0x5B61DE`, before the skill's check).
    fn fit_drivetrain(&mut self) {
        if self.mode != Mode::Drag {
            return;
        }
        let ranges = self.drag_ranges();
        if let Body::Full(car) = &mut self.body {
            car.state.drive_train.travel_scale = self.drag_travel;
            if let Some(ranges) = ranges {
                car.state.drive_train.ranges = ranges;
            }
        }
    }

    /// A drag racer's clutch travel at the race's difficulty
    /// (`car_driveline::racer_travel`), kept for every body it gets.
    pub fn set_drag_travel(&mut self, travel: f32) {
        self.drag_travel = travel;
        self.fit_drivetrain();
    }

    /// Back on its grid slot, as a test run's restart puts every racer
    /// (`0x603EB0` case 1).
    pub fn reset(&mut self, ground: &dyn Ground) {
        self.body = place(
            &self.spec,
            self.rating,
            self.full.as_ref().filter(|_| self.default_full),
            self.grid,
            ground,
        );
        let at = self.grid.0;
        self.resident = ground.loaded(at);
        self.racer = Racer::new(self.role.skill, self.role.pace, self.seed);
        self.alternative = (self.mode == Mode::Drift).then(Alternative::new);
        self.frame = 0;
        self.roll = [0.0; 4];
        self.lag = None;
        // The car built again: a full bottle, the controller's stamps clear.
        self.nitrous.reset();
        self.nitrous_event = None;
        self.contact = false;
        self.finish = ai_nitrous::Finish::default();
        self.ghost = crate::reset_ghost::Timer::default();
        // `0x5F6D50` clears `+0x998` whenever a car is activated again.
        self.race_over = false;
        self.velocity_before = None;
        self.accel = [0.0; 3];
        self.was_reset = false;
        self.reset_note = None;
        self.heat_peak = 0.0;
        // A new PhysMov (`0x5B5CC0`): its engine's heat -1 (`0x5AA684`), its
        // skill's ranges copied again.
        self.fit_drivetrain();
    }

    /// The body set moving at `speed` along `heading`, its wheels rolling
    /// with it (`0x5F52C0`'s speed, as the reset's).
    fn set_moving(&mut self, heading: f32, speed: f32) {
        let (sine, cosine) = heading.sin_cos();
        match &mut self.body {
            Body::Mellow(car) => {
                car.rigid
                    .set_motion([cosine * speed, sine * speed, 0.0], 0.0);
                car.forward_speed = speed;
                for k in 0..4 {
                    car.wheels.spin[k] = speed / car.spec.radius[k];
                }
            }
            Body::Full(car) => {
                car.state.longitudinal_speed = speed;
                for k in 0..4 {
                    let radius = car.config.wheels[k].radius.max(0.1);
                    car.state.wheel_rotation[k].angular_velocity = speed / radius;
                }
            }
            Body::Belt(_) => {}
        }
    }

    /// Placed at `grid`, its place and heading, moving at `speed` along it,
    /// as the encounter's spawn places an ambient racer (`0x5FBED0`,
    /// `0x5F52C0`, S13): its slot made `grid` and the car built again as a
    /// test run's restart builds it ([`Opponent::reset`]: a fresh racer, so
    /// its road, action and goal are found anew, a full bottle).
    pub fn place_at(&mut self, grid: ([f32; 3], f32), speed: f32, ground: &dyn Ground) {
        self.grid = grid;
        self.reset(ground);
        self.set_moving(grid.1, speed);
        // The placement's `0x59F880` (`0x5F52DC`, on `car+0x40`): four wheels
        // down (`+0x424`, `+0x428`) and every wheel's contact set, whatever
        // is under it, so the first planning after a spawn may take the
        // far belt at once (item 199).
        if let Body::Mellow(mellow) = &mut self.body {
            mellow.contacts = 4;
            mellow.wheels.contact = [true; 4];
        }
    }

    /// Put at rest on `grid`, its place and heading, with its racer left as
    /// it is: an intro scene's track puts the car there each frame (item 157,
    /// `nis_cars`). The body is made afresh on the ground under the place.
    pub fn put(&mut self, grid: ([f32; 3], f32), ground: &dyn Ground) {
        self.body = place(
            &self.spec,
            self.rating,
            self.full.as_ref().filter(|_| self.default_full),
            grid,
            ground,
        );
        let at = grid.0;
        self.resident = ground.loaded(at);
        self.fit_drivetrain();
    }

    /// Its rating on 0 to 10, the sliding grip's.
    pub fn rating(&self) -> f32 {
        self.rating
    }

    /// The body a race intro's mover drives (item 157, `nis_mover`): the
    /// mellow mover's own, since `NISMvr` is built over the same `CRigid`
    /// and `Melov8r`; made from the full car's or the belt's state where the
    /// race runs another (the switch's new mover reads the car's state,
    /// `0x5A2A60`).
    pub fn intro_body(&mut self, ground: &dyn Ground) -> Option<&mut Mellow> {
        match &self.body {
            Body::Mellow(_) => {}
            Body::Belt(_) => self.to_mellow(ground),
            Body::Full(car) => {
                let state = crate::nis_mover::vehicle_state(
                    &car.state,
                    &car.config,
                    car.position,
                    car.ground_offset,
                    self.spec.body.cog,
                );
                let mut mellow = Mellow::new(
                    self.spec.clone(),
                    self.rating,
                    state.position,
                    state.heading,
                    &Car::default(),
                    ground,
                );
                crate::nis_mover::sync(
                    &mut mellow,
                    state.position,
                    &state.rotation,
                    state.velocity,
                    state.omega,
                );
                for k in 0..4 {
                    mellow.wheels.spin[k] = car.state.wheel_rotation[k].angular_velocity;
                }
                self.body = Body::Mellow(mellow);
            }
        }
        match &mut self.body {
            Body::Mellow(car) => Some(car),
            _ => None,
        }
    }

    /// The intro's release for this car (`0x5F6D50`: the race's own mover,
    /// `0x5F46A0(0x5F4400())`, from the car's state): full physics again in
    /// a drag or a drift; otherwise the mellow body goes on as it is (the
    /// belt's residency test takes it from there).
    pub fn end_intro(&mut self, ground: &dyn Ground) {
        if self.default_full {
            self.mellow_to_full(ground);
        }
    }

    /// The mellow car put on full physics (`0x5F46A0` to mover 1): a full
    /// car made from the body's state (`0x5A2A60`), its wheels spinning on.
    fn mellow_to_full(&mut self, ground: &dyn Ground) {
        let (Some((config, offset)), Body::Mellow(car)) = (self.full.as_ref(), &self.body) else {
            return;
        };
        let state = crate::nis_mover::body_state(&car.rigid);
        let mut full = FullCar::new(
            config.clone(),
            *offset,
            (state.position, state.heading),
            ground,
        );
        let mut position = full.position;
        crate::nis_mover::write_vehicle(
            &mut full.state,
            &full.config,
            &mut position,
            full.ground_offset,
            &state,
            self.spec.body.cog,
            car.contacts,
        );
        full.position = position;
        for k in 0..4 {
            full.state.wheel_rotation[k].angular_velocity = car.wheels.spin[k];
        }
        self.body = Body::Full(Box::new(full));
        // A new PhysMov: the heat -1 and the skill's ranges copied again.
        self.fit_drivetrain();
    }

    /// The racer update's mover (`0x42C0C0`'s prefix, N57b B04): its
    /// controller's timer (`K+0x734`) held at 5 s while the race is not live
    /// and counted down once it is; while it runs, or once the racer has
    /// its result, full physics; run out with all four wheels down, the
    /// race's own mover (`0x5F4400`), else a second more. A car off the
    /// world's loaded ground takes the belt (`0x5F46A0`'s `+0x5C0` gate).
    fn racer_mover(&mut self, live: bool, dt: f32, ground: &dyn Ground) {
        if self.mode == Mode::Drag || self.full.is_none() {
            return;
        }
        let drift = self.mode == Mode::Drift;
        let mover = i32::from(self.mover());
        let prefix = crate::ai_actions::update_prefix(
            0.0,
            false,
            0.0,
            0.0,
            if live { 4 } else { 3 },
            0.0,
            self.racer.contact_timer,
            dt,
            true,
            mover,
            true,
            self.parked,
            self.wheels_down() as i32,
            if drift { 1 } else { 3 },
        );
        self.racer.contact_timer = prefix.timer;
        match prefix.mover_request {
            Some(1) if self.resident => match self.body {
                Body::Mellow(_) => self.mellow_to_full(ground),
                Body::Belt(_) => {
                    self.to_mellow(ground);
                    self.mellow_to_full(ground);
                }
                Body::Full(_) => {}
            },
            Some(3) if matches!(self.body, Body::Full(_)) => {
                self.intro_body(ground);
            }
            _ => {}
        }
    }

    /// The plane of the racer's route under the car (ours, `RouteGround`):
    /// the nearest stretch of its route between the nodes about the racer's
    /// own, at the line of the two nodes' heights, its grade held to
    /// [`GRADE_MAX`]; the height eases to the route's at [`LAG_RATE`].
    /// `None` before the racer has a node.
    fn route_plane(&mut self, dt: f32) -> Option<Plane> {
        let (id, at) = self.racer.route.node?;
        let here = self.position();
        let nodes = &self.file.network.get(&id)?.nodes;
        let at = usize::try_from(at).ok()?.min(nodes.len().checked_sub(1)?);
        let (from, to) = (
            at.saturating_sub(REACH_NODES),
            (at + REACH_NODES).min(nodes.len() - 1),
        );
        let mut best = None::<(f32, usize, f32)>;
        for k in from..to {
            let (a, b) = (&nodes[k], &nodes[k + 1]);
            let d = [b.xy[0] - a.xy[0], b.xy[1] - a.xy[1]];
            let length2 = d[0] * d[0] + d[1] * d[1];
            if length2 < 1.0e-6 {
                continue;
            }
            let r = [here[0] - a.xy[0], here[1] - a.xy[1]];
            let t = ((r[0] * d[0] + r[1] * d[1]) / length2).clamp(0.0, 1.0);
            let off = (r[0] - t * d[0]).hypot(r[1] - t * d[1]);
            if best.is_none_or(|(nearest, ..)| off < nearest) {
                best = Some((off, k, t));
            }
        }
        let (_, k, t) = best?;
        let (a, b) = (&nodes[k], &nodes[k + 1]);
        let (za, zb) = (f32::from(a.height) / 8.0, f32::from(b.height) / 8.0);
        let length = (b.xy[0] - a.xy[0]).hypot(b.xy[1] - a.xy[1]);
        let raw = za + (zb - za) * t;
        let z = match self.lag {
            Some(z) => z + (raw - z).clamp(-LAG_RATE * dt, LAG_RATE * dt),
            None => raw,
        };
        self.lag = Some(z);
        Some(Plane {
            at: [here[0], here[1]],
            z,
            along: [(b.xy[0] - a.xy[0]) / length, (b.xy[1] - a.xy[1]) / length],
            grade: ((zb - za) / length).clamp(-GRADE_MAX, GRADE_MAX),
        })
    }

    pub fn network(&self) -> &Network {
        &self.file.network
    }

    /// One frame of `dt` seconds at the race clock's `seconds`: the racer
    /// plans and drives, the mover moves. `stage` is the race's (3 the
    /// countdown, 4 racing), `countdown` the countdown's seconds left (or
    /// the seconds since the go, negated).
    pub fn frame(&mut self, dt: f32, seconds: f32, stage: u8, countdown: f32, ground: &dyn Ground) {
        let world = RacerWorld {
            network: &self.file.network,
            extents: &self.file.extents,
            intersections: &self.file.intersections,
            tuning: &self.tuning,
            thresholds: &self.tuning.thresholds,
            collection: &self.collection,
            level: f32::from(self.level),
            endpoints: &self.file.endpoints,
            roads: &self.file.roads,
        };
        let tick = (seconds.max(0.0) * TICKS) as u32;
        let street = self.mode == Mode::StreetX;
        let drift = self.mode == Mode::Drift;
        // The race's start (`0x5EEFF0`, the grid's ids from 100, ours by
        // slot), on the raced track, whose 1099 never holds.
        let started = (stage == 4).then(|| -f64::from(countdown));
        let start_gate = crate::ai_actions::start_gate(
            100 + self.role.slot as i32,
            started.unwrap_or(-1.0),
            self.mode == Mode::Drag,
            self.standing.track,
        );
        let race = RaceView {
            tick,
            dt,
            frame: self.frame,
            slot: self.role.slot as i64,
            cars: self.role.cars as i64,
            stage,
            race_route: self.role.route,
            // A racer's descriptor (type 2, N57b B17); the race's kind
            // (`0x89E7B0`) is not mapped from the port's modes.
            modes: RaceModes {
                drag: self.mode == Mode::Drag,
                drift,
                descriptor_type: 2,
                ..RaceModes::default()
            },
            street,
            countdown,
            track: self.standing.track,
            backward: self.standing.backward,
            start_gate,
            track_gate: self.track_gate,
        };
        let mut view = match &self.body {
            Body::Mellow(car) => mellow_car(car, self.half[0], self.half[1]),
            Body::Full(car) => car.racer_car(self.half),
            Body::Belt(body) => belt_car(&body.car, self.half),
        };
        // Its race coordinate (`+0x8FC`, N57b B17), which the node's
        // reacquisition searches first (`0x413590`), and the model's SUV
        // byte (`+0x88A`, B08), on every mover.
        view.coord = self.standing.route;
        view.model_flag = self.suv;
        // Its race entry (`+0x1C`): a racer's car is one of the race's.
        view.participant = true;
        // What its controller reads beyond its car (item 180): the cars
        // about it, its contacts and the race's start (`0x5EEFF0`, the
        // grid's ids from 100, ours by slot).
        self.was_reset = false;
        self.reset_note = None;
        let up = self.pose().axes[2];
        let wheels = self.wheels_down() as i32;
        let surroundings = crate::ai_controller::Surroundings {
            others: &self.others,
            me: self.id,
            position: view.position,
            accel: self.accel,
            up,
            wheels,
            contacts: &self.touching,
            route: self.standing.route,
            looped: self.standing.looped,
            race_type: self.standing.race_type,
            started,
            start_gate,
            track_group: self.track_group,
            brake: self.brake,
            humans: &self.humans,
            progress_speed: self.standing.progress_speed,
            // Every racer's DriverInfo +0x902 is 1: a career slot's twelfth
            // byte (0x5261EB, 1 in all 679), Quick Race's and free roam's
            // (0x53EF65, 0x53F0C2); its row (200, 1) is selector 0's too.
            behavior: 1,
            ghost: self.ghost.running(tick),
            finished: self.standing.finished || self.parked,
            catchup: self.standing.catchup,
            career_stage: self.standing.career_stage,
            track: self.standing.track,
            backward: self.standing.backward,
        };
        // The driver's fields: the steering word, gas, brake, handbrake, the
        // gear's request and the clutch's flag.
        // Past the line, the Park goal (`0x40CB80`), its Stop driving the
        // one action; back to the race's goal when it is let go.
        let park = Some(crate::ai_controller::Goal::Park);
        if self.parked && self.racer.goal != park {
            self.racer.set_goal(park);
        } else if !self.parked && self.racer.goal == park {
            self.racer.set_goal(None);
        }
        // The controller's half (`0x42ABD0`).
        self.racer.plan_frame(&world, &view, &race, &surroundings);
        // Its nitrous (item 89, `ai_nitrous`) between the controller and
        // the driver (`0x420810`, N57b B11): after the racer has planned, so
        // the route and the request it reads are this frame's, a bottle
        // fired only on a full planning whose action asked the boost
        // (`0x40E390`), and the shared driver's latch takes this frame's
        // stage (`0x421F4E`).
        let mut speeds = std::mem::take(&mut self.nitrous_speeds);
        let inputs = self.nitrous_inputs(&view, &mut speeds);
        let nitrous_frame = ai_nitrous::Frame {
            now: tick as i32,
            dt,
            drag: self.mode == Mode::Drag,
            // A free-roam racer has a participant only in its outrun.
            racing: stage == 4 && self.standing.race_type != 0,
            parked: self.parked,
            full: self.racer.replanned,
            asked: self.racer.boost_asked(),
            motion: inputs.motion,
            last_lap: self.finish.last_lap,
            delta: self.finish.delta,
            lane: inputs.lane,
            speed: view.speed(),
            limit: inputs.limit,
            speeds: &speeds,
            index: inputs.index,
            outrun: self.standing.race_type == 7,
            participant: self.standing.race_type != 0,
        };
        self.nitrous_event = self.nitrous.step(&nitrous_frame);
        self.nitrous_speeds = speeds;
        let boost_stage = self.nitrous.bottle.stage();
        let boost = self.nitrous.bottle.torque_boost();
        self.racer.nitrous_band = boost_stage as u8;
        // The driver's half and its fields: the steering word, gas, brake,
        // handbrake, the gear's request and the clutch's flag.
        let (word, gas, brake, handbrake, selector, clutch) =
            if let Some(driver) = self.alternative.as_mut() {
                let out = self.racer.drive_alternative(&view, &race, driver);
                self.alternative_out = Some(out);
                (
                    out.steering_word,
                    out.gas,
                    out.brake,
                    out.handbrake,
                    out.selector,
                    out.clutch,
                )
            } else {
                let driven = self.racer.drive_frame(&world, &view, &race, &surroundings);
                (
                    driven.steering_word,
                    driven.gas,
                    driven.brake,
                    f32::from(driven.handbrake),
                    driven.selector,
                    false,
                )
            };
        self.handbrake = handbrake;
        self.steering_word = word;
        // Parked (N30): the zero target the movers follow and the pedals the
        // full car's take.
        let (gas, brake) = if self.parked {
            self.racer.target_speed = 0.0;
            (0.0, 1.0)
        } else {
            (gas, brake)
        };
        self.gas = gas;
        // The racer update's mover (`0x42C0C0`, N57b B04).
        self.racer_mover(stage == 4, dt, ground);
        // The full planning's mover (`0x42B259..0x42B2B5` under `0x7E8D70`,
        // item 199): a racer whose drive geometry is loaded rides the belt
        // while it is far from every human (`0x402180`); a belt car whose
        // drive geometry is loaded and that is not goes back to the race's
        // own mover (`0x5F4400`: the mellow mover here). So a free roam
        // racer spawned 250 m on at its route point's 100 m/s rides the belt
        // until it comes within 120 m of the player. Ours: after the
        // driver's half, beside the update's own mover; a full car is not
        // put on the belt, as the residency's belt takes the mellow mover
        // alone; the crest timer (`K+0x730`) holds it off.
        // The crest timer (`K+0x730`, `0x42ABF8..0x42AC42`): while it runs a
        // resident belt car takes the race's own mover (`0x5F4400`, the
        // mellow mover here) every frame, and it counts down (`0x577310`).
        if crate::ai_actions::timer_active(self.racer.crest_timer) {
            if self.resident && matches!(self.body, Body::Belt(_)) {
                self.to_mellow(ground);
            }
            self.racer.crest_timer = crate::ai_actions::decrement(self.racer.crest_timer, dt).0;
        }
        if self.racer.full_plan && self.resident && crate::ai_belt::FAR_BELT_ON {
            let at = view.position;
            let nearest_human = self.humans.iter().fold(NO_HUMAN, |nearest, human| {
                let d: [f32; 3] = std::array::from_fn(|k| human[k] - at[k]);
                nearest.min((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt())
            });
            let far = crate::ai_belt::far_belt(&crate::ai_belt::FarBelt {
                drag: self.mode == Mode::Drag,
                drift,
                path_points: self.racer.route.path.nodes.len(),
                crest_timer: crate::ai_actions::timer_active(self.racer.crest_timer),
                contact_timer: crate::ai_actions::timer_active(self.racer.contact_timer),
                forward_speed: view.forward_speed,
                wheels_down: self.wheels_down(),
                action: self.racer.action.as_ref().map(|action| action.kind),
                nearest_human,
                clock: (f64::from(tick) * 0.000_25) as f32,
                result: self.standing.finished,
            });
            match (far, &self.body) {
                (true, Body::Mellow(_)) => self.to_belt(),
                (false, Body::Belt(_)) => self.to_mellow(ground),
                _ => {}
            }
        }
        // The drive geometry under the car (`0x5F6CD0`): a mellow car that
        // loses it goes onto the belt. A belt car that finds it again is
        // only marked in the world (the controller's `0x4022D0`:
        // `0x5ED5C0(car, 1)`); its next full planning takes it back (above).
        // A full car stays as it is (ours: a drag's and a drift's cars race
        // beside the player, whose ground is loaded). Loaded is the section's
        // collision grid at the car's place (`0x5E68D0` at `+0x60`), not a
        // polygon under it: a crack in the collision is loaded ground.
        let world = ground;
        let present = world.loaded(self.position());
        let notice = crate::ai_belt::residency(
            self.resident,
            present,
            matches!(self.body, Body::Mellow(_)),
            false,
            true,
        );
        self.resident = notice.resident;
        if notice.belt {
            self.to_belt();
        }
        // The world's ground, where it is loaded; the racer's route's where it
        // is not.
        let plane = self.route_plane(dt);
        let ground = RouteGround {
            world: ground,
            plane,
        };
        let ground = &ground;
        match &mut self.body {
            Body::Mellow(car) => {
                let controls = crate::ai_mellow::Controls {
                    steering_word: word,
                    gas,
                    brake,
                    handbrake,
                    selector,
                };
                // The catch-up's scale on the mover (`+0x468`, `0x4172D0`),
                // the reset ghost's wait (`0x5EBFA0`) and the track's event
                // friction (`0x5A38E0`, N57b B10).
                let state = Car {
                    tick,
                    friction: crate::ai_mellow::friction(street, self.track_flags),
                    drift,
                    drag_share: self.draft,
                    scale: self.racer.car468,
                    resetting: self.ghost.running(tick),
                    ..Car::default()
                };
                car.wheels.boost_level = boost_stage;
                car.frame(dt, &controls, &state, ground);
                for (roll, spin) in self.roll.iter_mut().zip(car.wheels.spin) {
                    *roll = (*roll + spin * dt) % std::f32::consts::TAU;
                }
            }
            Body::Full(car) => {
                let mut input = full_input(word, gas, brake, handbrake, selector, clutch, boost);
                // A drag's flag at every stage, the countdown's included
                // (`0x5A1700`'s rating, `0x594670`'s cap at the limiter),
                // and the window by the car's class (`T+0xF0` at scale 1,
                // `0x5B6139`): every car's in the original, no driver gate.
                let drag = self.mode == Mode::Drag;
                input.drag = drag;
                input.drag_class = Some(self.level);
                // `0x5A49A0`'s tail (`0x5A4B6B`), every frame before the
                // substeps: at stage 4 of a drag a heat still off comes on.
                // The engine is the new PhysMov's from its build (`0x5AA5A0`,
                // heat -1), where the port's state makes it at its first step:
                // made here so a rebuilt car's heat comes on this frame.
                if drag && stage == 4 {
                    if let Some(spec) = car.config.driveline.as_ref() {
                        let engine = car
                            .state
                            .engine
                            .get_or_insert_with(|| crate::car_driveline::Engine::at_idle(spec));
                        engine.heat = crate::drag_rules::heat_on(engine.heat);
                    }
                }
                car.state.draft = self.draft;
                car.state.stability.on = self.stability_on.unwrap_or(true);
                let steps = (dt / STEP).ceil().max(1.0);
                for _ in 0..steps as usize {
                    car.step(input, ground, dt / steps);
                }
                if drag {
                    if let Some(engine) = car.state.engine.as_ref() {
                        self.heat_peak = self.heat_peak.max(engine.heat);
                    }
                }
            }
            Body::Belt(body) => {
                let (drive, spec, draft) = (&self.drive, &self.spec, self.draft);
                let scale = self.racer.car468;
                let available = |speed: f32, derivative: [f32; 3]| {
                    available_acceleration(drive, spec, draft, scale, speed, derivative)
                };
                let total = self.racer.route.path.total();
                let mut driving = Driving {
                    nodes: &mut self.racer.route.path.nodes,
                    total,
                    target: self.racer.target_speed,
                    time: self.racer.driver.brake_lock,
                    available: &available,
                };
                // The action's path bound to the driver refreshes the belt's
                // route (`0x422150`): the port binds on its planning frames.
                if self.racer.replanned {
                    body.belt.refresh(&body.car, &mut driving);
                }
                let wheel_ground = |p: [f32; 3]| {
                    world
                        .under([p[0], p[1], p[2] + 2.0])
                        .map(|(z, normal)| (z, normal, 0))
                };
                // Resident (`+0x5CC`), the crest predictor runs and the car
                // stands on the ground by the traffic's own fit
                // (`0x5F5010`, `0x5F49F0`; item 199).
                let specs = self.wheel_specs;
                let cog = body.car.cog;
                let fit = |centre: [f32; 3], heading: u16| {
                    let angle = f32::from(heading) * (std::f32::consts::TAU / 65_536.0);
                    crate::traffic::fit_points(
                        &specs.map(|spec| spec.xyz),
                        specs.map(|spec| spec.radius),
                        cog,
                        [centre[0] - cog[0], centre[1] - cog[1]],
                        angle,
                        &mut |p: [f32; 2]| {
                            world.under([p[0], p[1], centre[2] + 2.0]).map(|(z, _)| z)
                        },
                    )
                    .map(|(drawn, rows)| (drawn + cog[2], rows))
                };
                let resident = self
                    .resident
                    .then_some(crate::ai_belt::Resident::Ground(&fit));
                let trace = body.belt.frame(
                    &mut body.car,
                    dt,
                    &mut driving,
                    &self.geometry,
                    &self.wheel_specs,
                    word,
                    resident,
                    street || self.mode == Mode::Drag,
                    &wheel_ground,
                );
                // A rise over 1 m ahead asks 1 s of the race's own mover
                // (`0x591540`, `0x59ED79`).
                if let Some(ticks) = trace.prediction.and_then(|p| p.controller730) {
                    self.racer.crest_timer = i64::from(ticks);
                }
            }
        }
        self.frame += 1;
        // Its acceleration over the frame (ours, `+0x80`).
        let velocity = self.velocity();
        if let Some(before) = self.velocity_before.filter(|_| dt > 0.0) {
            self.accel = std::array::from_fn(|k| (velocity[k] - before[k]) / dt);
        }
        self.velocity_before = Some(velocity);
        // `0x5ECBA0` in the car's update, after its mover's step and before
        // the request is spent (`no_ground::under_the_ground`): the body
        // touching, four wheels down and the ground over its centre of
        // gravity.
        if let Some(cog) = self.centre_of_gravity() {
            if crate::no_ground::under_the_ground(
                self.body_touching,
                self.wheels_down(),
                cog[2],
                &mut || ground.original_height(cog),
            ) {
                self.racer
                    .recovery
                    .ask(crate::ai_controller::ResetCause::UnderGround);
            }
        }
        // The reset its controller asked (`0x5EBF60`), consumed by the car's
        // update (`0x6012B0`).
        if let Some(cause) = self.racer.recovery.take() {
            let from = (self.position(), self.racer.route.node);
            self.consume_reset(tick, world);
            self.reset_note = Some(ResetNote {
                cause,
                from: from.0,
                node: from.1,
                to: self.position(),
                placed: self.was_reset,
            });
        }
        self.racer.share_path();
    }

    /// The car's reset (`0x6012B0`, `0x5FBED0`): onto its controller's road
    /// node, along the node's way (`0x401B20`), at its forward speed along
    /// that way, never negative and at most 8 m/s (`0x8021CC`), across the
    /// road 0 (a drag's lane offset not read); its reset ghost two seconds
    /// (`0x5EBF70`, `0x7A55C4`), the reset's stamp (`+0x9C0`), the driver's
    /// state reset (`0x5F52C0`); the controller keeps its route and action.
    /// With no node nothing moves (the request is spent). Ours: a race
    /// route's own way (`+0x900`) is the node's.
    fn consume_reset(&mut self, tick: u32, ground: &dyn Ground) {
        self.racer.last_reset = tick;
        let Some(node) = self.racer.route.node else {
            return;
        };
        let forward = self.racer.route.forward;
        let network = &self.file.network;
        let (Some(way), Some(n)) = (
            crate::ai_route::travel(network, node, forward),
            network
                .get(&node.0)
                .and_then(|segment| segment.nodes.get(usize::try_from(node.1).ok()?))
                .copied(),
        ) else {
            return;
        };
        let heading_now = match &self.body {
            Body::Mellow(car) => car.heading(),
            Body::Full(car) => car.state.heading,
            Body::Belt(body) => body.car.rotation[1].atan2(body.car.rotation[0]),
        };
        let speed = crate::ai_controller::reset_speed(
            self.speed(),
            [heading_now.cos(), heading_now.sin()],
            way,
        );
        let word = crate::ai_planner::heading16(way[0], way[1]);
        let heading = (f64::from(word) * std::f64::consts::TAU / 65536.0) as f32;
        let at = [n.xy[0], n.xy[1], f32::from(n.height) * 0.125];
        self.body = place(
            &self.spec,
            self.rating,
            self.full.as_ref().filter(|_| self.default_full),
            (at, heading),
            ground,
        );
        // `0x5F52C0`'s mover switch builds a new PhysMov: the heat -1
        // (`0x5AA684`), on again at the next stage-4 frame (`0x5A4B6B`), and
        // the skill's ranges copied again.
        self.fit_drivetrain();
        self.set_moving(heading, speed);
        self.resident = ground.loaded(at);
        self.lag = None;
        self.roll = [0.0; 4];
        self.ghost.set(tick, 0.0);
        self.racer.driver = crate::ai_driver::Driver::new(self.racer.driver.longitudinal.pace);
        self.velocity_before = None;
        self.accel = [0.0; 3];
        self.was_reset = true;
    }

    /// The mellow car put on the belt (`0x5F46A0`, mover 4, `0x5A9030`):
    /// the car's place, heading, velocity, speeds, yaw rate and wheels as
    /// the mellow mover left them on the car.
    fn to_belt(&mut self) {
        let Body::Mellow(car) = &self.body else {
            return;
        };
        let rigid = &car.rigid;
        let m = rigid.matrix;
        let mut rotation = [0.0f32; 16];
        rotation[..12].copy_from_slice(&m[..12]);
        rotation[15] = 1.0;
        let heading = crate::ai_driver::velocity_heading(m[0], m[1]);
        let v = rigid.velocity;
        let mut belt_car = BeltCar::new(
            rigid.position,
            heading,
            (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
            rigid.spin[2],
            rigid.cog,
        );
        belt_car.velocity = v;
        belt_car.omega = rigid.spin;
        belt_car.forward_speed = car.forward_speed;
        belt_car.rotation = rotation;
        belt_car.gear = car.wheels.gear as i32;
        belt_car.rpm = car.wheels.rpm;
        for k in 0..4 {
            belt_car.wheels[k] = BeltWheel {
                spin: car.wheels.spin[k],
                angle: self.roll[k],
                ..BeltWheel::default()
            };
        }
        let (drive, spec, draft) = (&self.drive, &self.spec, self.draft);
        let scale = self.racer.car468;
        let available = |speed: f32, derivative: [f32; 3]| {
            available_acceleration(drive, spec, draft, scale, speed, derivative)
        };
        let total = self.racer.route.path.total();
        let mut driving = Driving {
            nodes: &mut self.racer.route.path.nodes,
            total,
            target: self.racer.target_speed,
            time: self.racer.driver.brake_lock,
            available: &available,
        };
        let belt = Belt::new(&belt_car, &mut driving);
        self.body = Body::Belt(Box::new(BeltBody {
            belt,
            car: belt_car,
        }));
    }

    /// The belt car back on the mellow mover (`0x5A92F0`, then
    /// `0x5B6D00`): the belt's hand-back velocity (`0x59EB90`) on a mellow
    /// body at the belt's place and turn, its centre over the ground with
    /// the travel at zero, its wheels spinning with the road and its gear
    /// the belt's.
    fn to_mellow(&mut self, ground: &dyn Ground) {
        let Body::Belt(body) = &self.body else {
            return;
        };
        let car = &body.car;
        let (velocity, forward) = match body.belt.hand_back() {
            Some((velocity, forward, _)) => (velocity, forward),
            None => (car.velocity, car.forward_speed),
        };
        let p = car.position;
        let spec = &self.spec;
        let rise = spec.radius[0] - (spec.wheels[0][2] - spec.body.cog[2]);
        let floor = ground
            .under([p[0], p[1], p[2] + 2.0])
            .map_or(p[2] - rise, |(z, _)| z);
        let heading = car.rotation[1].atan2(car.rotation[0]);
        let mut mellow = Mellow::new(
            spec.clone(),
            self.rating,
            [p[0], p[1], floor + rise],
            heading,
            &Car::default(),
            ground,
        );
        mellow.rigid.set_motion(velocity, car.omega[2]);
        mellow.forward_speed = forward;
        for k in 0..4 {
            mellow.wheels.spin[k] = forward / spec.radius[k];
        }
        if car.gear >= 2 {
            mellow.wheels.gear = (car.gear as usize).min(spec.top_gear.max(1) as usize + 1);
        }
        self.body = Body::Mellow(mellow);
    }

    /// The bump stops' impulses since the last call, t m/s: the mellow
    /// mover's (`0x5A3E80`) or the full car's (`0x59E1A0`), none on the
    /// belt; the racers' bottom-out (`0x5F5730`, item 211).
    pub fn take_bottom_shock(&mut self) -> f32 {
        match &mut self.body {
            Body::Mellow(car) => std::mem::take(&mut car.bottom_shock),
            Body::Full(car) => std::mem::take(&mut car.state.bottom_shock),
            Body::Belt(_) => 0.0,
        }
    }

    /// Its wheels in the drawn car's frame ([`Opponent::pose`]'s origin),
    /// front left, front right, rear right, rear left: the record's
    /// `+0x120 + 0x30 i` about its centre (`+0x110`); the bottom-out's
    /// attachments (`collision_fx::attachment`).
    pub fn wheel_seats(&self) -> [[f32; 3]; 4] {
        let cog = self.spec.body.cog;
        self.wheel_specs
            .map(|spec| std::array::from_fn(|axis| cog[axis] + spec.xyz[axis]))
    }

    /// A LAN racer's frame of `dt` seconds (item 203, `0x5F8AF0` after its
    /// mover's step): on the mellow mover in every mode, a drag and a drift
    /// too (`0x5F46A0(3)`), its wheels turned, steered and geared by what its
    /// console sent; while its snapshots carry it the body is held
    /// (`+0x138`) and put where they have it, else its mover carries it, the
    /// brake at 0.7. Before the go the brake is held (`0x5F8AF0`'s first
    /// lines). None of its controller runs.
    ///
    /// Ours: off the loaded ground with no snapshot the car stays where it
    /// is rather than fall.
    pub fn remote_frame(
        &mut self,
        dt: f32,
        seconds: f32,
        racing: bool,
        input: &RemoteInput,
        ground: &dyn Ground,
    ) {
        let tick = (seconds.max(0.0) * TICKS) as u32;
        let street = self.mode == Mode::StreetX;
        let drift = self.mode == Mode::Drift;
        let friction = crate::ai_mellow::friction(street, self.track_flags);
        let was = self.position();
        self.was_reset = false;
        self.reset_note = None;
        self.nitrous_event = None;
        self.resident = ground.loaded(was);
        // Its reset's ghost begun: two seconds of its own (`0x5EBF70`), the
        // trail and the stats begun again.
        if input.ghost && !self.remote_ghost {
            self.ghost.set(tick, 0.0);
            self.was_reset = true;
        }
        self.remote_ghost = input.ghost;
        let live = input.place.is_some();
        let (word, gas, mut brake, handbrake) = if live {
            (input.steering_word, input.gas, input.brake, input.handbrake)
        } else {
            (0, 0.0, REMOTE_LOST_BRAKE, 0.0)
        };
        if !racing {
            brake = 1.0;
        }
        self.steering_word = word;
        self.gas = gas;
        self.handbrake = handbrake;
        // What its brake lamps read.
        self.racer.driver.longitudinal.brake = brake;
        // Its bottle as sent, the stage from the fill (`0x59FA30`): the
        // flame, the purge, the engine's sound and the trails read it.
        self.nitrous
            .bottle
            .remote(live && input.nitrous, input.charge);
        let stage = self.nitrous.bottle.stage();
        self.racer.nitrous_band = stage as u8;
        self.lift.step(dt, [0.0; 4], input.hydraulics);
        let extension = self.lift.extension;
        let resident = self.resident;
        let resetting = self.ghost.running(tick);
        let state = Car {
            tick,
            friction,
            drift,
            resetting,
            ..Car::default()
        };
        if self.intro_body(ground).is_none() {
            return;
        }
        let Body::Mellow(car) = &mut self.body else {
            return;
        };
        if live || resident {
            // The gear as sent (reverse 0, neutral 1, first 2), held while
            // the snapshots last; its mover's own automatic after.
            let selector = if live {
                let top = car.spec.top_gear.max(1) as usize + 1;
                car.wheels.gear = usize::from(input.gear).min(top);
                car.wheels.gear as i32
            } else {
                -1
            };
            car.wheels.held = live;
            car.wheels.boost_level = stage;
            car.wheels.hydraulics = crate::vita_vehicle::Hydraulics {
                extension,
                ..Default::default()
            };
            let controls = crate::ai_mellow::Controls {
                steering_word: word,
                gas,
                brake,
                handbrake,
                selector,
            };
            car.frame(dt, &controls, &state, ground);
            for (roll, spin) in self.roll.iter_mut().zip(car.wheels.spin) {
                *roll = (*roll + spin * dt) % std::f32::consts::TAU;
            }
            if let Some(place) = input.place {
                let axes = place.pose.axes;
                let cog = car.rigid.cog;
                let arm: [f32; 3] = std::array::from_fn(|i| {
                    axes[0][i] * cog[0] + axes[1][i] * cog[1] + axes[2][i] * cog[2]
                });
                let w = place.spin;
                let turn = [
                    w[1] * arm[2] - w[2] * arm[1],
                    w[2] * arm[0] - w[0] * arm[2],
                    w[0] * arm[1] - w[1] * arm[0],
                ];
                let mut matrix = [0.0f32; 16];
                for (row, axis) in axes.iter().enumerate() {
                    matrix[row * 4..row * 4 + 3].copy_from_slice(axis);
                }
                matrix[15] = 1.0;
                car.place(
                    std::array::from_fn(|i| place.pose.origin[i] + arm[i]),
                    &matrix,
                    std::array::from_fn(|i| place.velocity[i] + turn[i]),
                    w,
                    &state,
                    ground,
                );
                // In neutral the wheels turn no engine: its revs as sent
                // (`0x5F8900` writes `C+0x440`).
                if car.wheels.gear == 1 {
                    car.wheels.rpm = input.rpm.clamp(car.spec.idle, car.spec.limiter);
                }
            }
        }
        self.frame += 1;
        let velocity = self.velocity();
        if let Some(before) = self.velocity_before.filter(|_| dt > 0.0) {
            self.accel = std::array::from_fn(|k| (velocity[k] - before[k]) / dt);
        }
        self.velocity_before = Some(velocity);
        // Put somewhere else at once (its console's reset or a snap past
        // 5 m): no step of the road between.
        let now = self.position();
        let moved = (now[0] - was[0]).hypot(now[1] - was[1]);
        let speed = velocity[0].hypot(velocity[1]);
        if moved > 5.0 + 2.0 * speed * dt {
            self.was_reset = true;
        }
    }

    /// The mellow body's pose and motion as a LAN racer's snapshots give
    /// them, for `net_remote_car` to blend from (`0x5F8D40`); none on another
    /// mover.
    pub fn remote_place(&self) -> Option<RemotePlace> {
        let Body::Mellow(car) = &self.body else {
            return None;
        };
        let pose = self.pose();
        let body = &car.rigid;
        let arm: [f32; 3] = std::array::from_fn(|i| body.position[i] - pose.origin[i]);
        let w = body.spin;
        let turn = [
            w[1] * arm[2] - w[2] * arm[1],
            w[2] * arm[0] - w[0] * arm[2],
            w[0] * arm[1] - w[1] * arm[0],
        ];
        Some(RemotePlace {
            pose,
            velocity: std::array::from_fn(|i| body.velocity[i] - turn[i]),
            spin: w,
        })
    }

    /// The body's frame for the draw.
    pub fn pose(&self) -> Pose {
        match &self.body {
            // The centre of mass less the record's centre (`+0x110`) turned
            // into the world.
            Body::Mellow(car) => {
                let body = &car.rigid;
                let m = &body.matrix;
                let axes = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
                let cog = body.cog;
                let origin = std::array::from_fn(|i| {
                    body.position[i]
                        - (axes[0][i] * cog[0] + axes[1][i] * cog[1] + axes[2][i] * cog[2])
                });
                Pose { origin, axes }
            }
            // The belt's origin (`+0x50`) and its rows (`+0x90`).
            Body::Belt(body) => {
                let r = &body.car.rotation;
                Pose {
                    origin: body.car.origin,
                    axes: [[r[0], r[1], r[2]], [r[4], r[5], r[6]], [r[8], r[9], r[10]]],
                }
            }
            // As the player's car is drawn: its origin over the ground it
            // stands on, turned by its heading, pitch and roll.
            Body::Full(car) => {
                let s = &car.state;
                let axis = |v: [f32; 3]| place_car_point(v, [0.0; 3], s.heading, s.pitch, s.roll);
                Pose {
                    origin: [car.position[0], car.position[1], s.z + car.ground_offset],
                    axes: [
                        axis([1.0, 0.0, 0.0]),
                        axis([0.0, 1.0, 0.0]),
                        axis([0.0, 0.0, 1.0]),
                    ],
                }
            }
        }
    }

    /// Wheel `k` for the draw: its travel up from its ride height, metres;
    /// its steering, radians as the player's car turns them; its roll.
    pub fn wheel(&self, k: usize) -> (f32, f32, f32) {
        match &self.body {
            // The mellow mover's springs hold the static load at zero travel.
            Body::Mellow(car) => {
                let steer = if k < 2 {
                    steering_radians(car.wheels.steering_word)
                } else {
                    0.0
                };
                (car.wheels.travel[k], steer, self.roll[k])
            }
            Body::Full(car) => {
                let wheel = &car.state.wheels[k];
                (wheel.suspension_offset, wheel.steer_angle, wheel.rotation)
            }
            // The belt rolls each wheel and turns the front pair; no travel
            // (`car+0x380` 0).
            Body::Belt(body) => {
                let wheel = &body.car.wheels[k];
                let steer = if k < 2 {
                    steering_radians(wheel.steering)
                } else {
                    0.0
                };
                (0.0, steer, wheel.angle % std::f32::consts::TAU)
            }
        }
    }

    /// Wheel `k`'s spin, rad/s (`CarState+0x2F0`, `0x59CB90`'s `w`, from
    /// the belt and from the mellow write-back `0x5A2B60`): its own wheel's,
    /// which its spinner lags (`0x5ECAC0`, `S13_LOOKS_SOUNDS.md` 2).
    pub fn wheel_spin(&self, k: usize) -> f32 {
        match &self.body {
            Body::Mellow(car) => car.wheels.spin[k],
            Body::Full(car) => car.state.wheels[k].angular_speed,
            Body::Belt(body) => body.car.wheels[k].spin,
        }
    }

    /// Its speed along its heading, m/s.
    pub fn speed(&self) -> f32 {
        match &self.body {
            Body::Mellow(car) => car.forward_speed,
            Body::Full(car) => car.state.longitudinal_speed,
            Body::Belt(body) => body.car.forward_speed,
        }
    }

    /// Its velocity (`+0x70`): the mellow mover's and the belt's own, the
    /// full car's over the ground and its rise.
    pub fn velocity(&self) -> [f32; 3] {
        match &self.body {
            Body::Mellow(car) => car.rigid.velocity,
            Body::Full(car) => {
                let v = car.state.world_velocity();
                [v[0], v[1], car.state.vertical_speed]
            }
            Body::Belt(body) => body.car.velocity,
        }
    }

    /// Struck (`0x5B5050`'s stamp, `stability_control`): by a car, a prop
    /// or a flagged track polygon. A full car's Stability Control Off takes
    /// its rear stability back for the hit curve's two seconds. The other
    /// movers have no chassis.
    pub fn struck(&mut self) {
        if let Body::Full(car) = &mut self.body {
            car.state.stability.struck();
        }
    }

    /// What the draft reads of it (`car_draft`): its centre, velocity and
    /// speed (`+0x60`, `+0x70`, `+0x430`).
    pub fn draft_car(&self) -> crate::car_draft::Car {
        let velocity = self.velocity();
        crate::car_draft::Car {
            position: self.position(),
            velocity,
            speed: (velocity[0] * velocity[0]
                + velocity[1] * velocity[1]
                + velocity[2] * velocity[2])
                .sqrt(),
        }
    }

    /// Where it is: the mellow mover's centre of mass, the full car's origin
    /// over its ground.
    pub fn position(&self) -> [f32; 3] {
        match &self.body {
            Body::Mellow(car) => car.rigid.position,
            Body::Full(car) => [car.position[0], car.position[1], car.state.z],
            Body::Belt(body) => body.car.position,
        }
    }

    /// Its velocity at the frame's start (`C+0x520`), once a frame has run.
    pub fn velocity_before(&self) -> Option<[f32; 3]> {
        self.velocity_before
    }

    /// Its gear (the mellow mover's 0 reverse and 1 neutral; the full car's
    /// own count).
    pub fn gear(&self) -> i32 {
        match &self.body {
            Body::Mellow(car) => car.wheels.gear as i32,
            Body::Full(car) => car.state.gear,
            Body::Belt(body) => body.car.gear,
        }
    }

    /// Its mover's change-up point by gear, rpm (`0x5ECD30`, the engine
    /// sound's transient reads it): the mellow mover's table (`+0x19C`), the
    /// full car's gearbox (`+0x84`, `0x5947B0`); 0 on the belt, which has
    /// none.
    pub fn change_up_rpm(&self) -> [f32; 9] {
        match &self.body {
            Body::Mellow(car) => car.wheels.up,
            Body::Full(car) => {
                let mut up = [0.0; 9];
                if let Some(spec) = car.config.driveline.as_ref() {
                    for (slot, point) in up.iter_mut().zip(&spec.shift_up) {
                        *slot = point * crate::car_driveline::RAD_S_TO_RPM;
                    }
                }
                up
            }
            Body::Belt(_) => [0.0; 9],
        }
    }

    /// Its engine's rpm.
    pub fn rpm(&self) -> f32 {
        match &self.body {
            Body::Mellow(car) => car.wheels.rpm,
            Body::Full(car) => car.state.engine_rpm,
            Body::Belt(body) => body.car.rpm,
        }
    }

    /// `0x604740` after the world's contact (`no_ground`): on a frame of the
    /// world's count (`0x7FB724`, `frame`, every car's), with no ground
    /// polygon at its place (its centre of gravity, `+0x60`; a belt car's
    /// line), a metre east nor a metre north in the grid attached there,
    /// its reset asked (`+0x96C`), which its next update spends
    /// (`0x6012B0`, `consume_reset`). Every mover has a body (`+0x28`).
    /// Whether it asked.
    pub fn no_ground(&mut self, frame: i64, ground: &dyn Ground) -> bool {
        let at = self.centre_of_gravity().unwrap_or_else(|| self.position());
        let asked = crate::no_ground::asks_reset(frame, true, &mut || {
            ground.off_every_polygon([at[0], at[1]])
        });
        if asked {
            self.racer
                .recovery
                .ask(crate::ai_controller::ResetCause::NoGround);
        }
        asked
    }

    /// Its centre of gravity in the world, the original's `+0x60`: the
    /// mellow mover's rigid position; the full car's origin (its ground and
    /// the model's offset over it) with the record's centre (`+0x110`)
    /// turned by its pose, as the contact places it
    /// (`chassis_contact::PortBody::car_state`); none on the belt.
    pub fn centre_of_gravity(&self) -> Option<[f32; 3]> {
        match &self.body {
            Body::Mellow(car) => Some(car.rigid.position),
            Body::Full(car) => Some(crate::chassis_ground::place_car_point(
                self.spec.body.cog,
                [
                    car.position[0],
                    car.position[1],
                    car.state.z + car.ground_offset,
                ],
                car.state.heading,
                car.state.pitch,
                car.state.roll,
            )),
            Body::Belt(_) => None,
        }
    }

    /// Its wheels on the ground.
    pub fn wheels_down(&self) -> usize {
        match &self.body {
            Body::Mellow(car) => car.contacts,
            Body::Full(car) => car.state.wheels_in_contact(),
            Body::Belt(body) => body.car.contacts as usize,
        }
    }

    /// Its wheels as the skid marks and the tyre smoke read them (item 181):
    /// on the mellow mover, what its write-back leaves on the car's wheels
    /// (`0x5A2B60`: each wheel's contact `+0x11C`, its slip pair `+0x100`,
    /// `+0x104` and its slide `+0x160`, the mover's `+0xB0`) for `0x59DBB0`
    /// and `0x5F5730`; on full physics, the wheels as the player's are read.
    /// The write-back leaves the full model's friction use and load
    /// (`+0x164`, `+0x170`) alone, so a mellow racer marks only while it
    /// slides. None on the belt, which keeps no slip.
    pub fn wheel_traces(&self) -> Option<[WheelTrace; 4]> {
        match &self.body {
            Body::Mellow(car) => {
                let body = &car.rigid;
                let m = &body.matrix;
                let (forward, left, up) = ([m[0], m[1]], [m[4], m[5]], [m[8], m[9], m[10]]);
                Some(std::array::from_fn(|k| {
                    let wheels = &car.wheels;
                    let drop = wheels.travel[k] - car.spec.radius[k];
                    let contact = std::array::from_fn(|i| wheels.probe[k][i] + up[i] * drop);
                    let arm: [f32; 3] = std::array::from_fn(|i| contact[i] - body.position[i]);
                    let (w, v) = (body.spin, body.velocity);
                    let velocity = [
                        v[0] + w[1] * arm[2] - w[2] * arm[1],
                        v[1] + w[2] * arm[0] - w[0] * arm[2],
                    ];
                    let steer = if k < 2 {
                        steering_radians(wheels.steering_word)
                    } else {
                        0.0
                    };
                    let (sin_s, cos_s) = steer.sin_cos();
                    let axle = [
                        -forward[0] * sin_s + left[0] * cos_s,
                        -forward[1] * sin_s + left[1] * cos_s,
                    ];
                    let reach = axle[0].hypot(axle[1]).max(1.0e-6);
                    WheelTrace {
                        contact,
                        velocity,
                        axle: [axle[0] / reach, axle[1] / reach],
                        down: wheels.contact[k],
                        sliding: wheels.sliding[k],
                        friction_use: 0.0,
                        load: wheels.load[k] * 1000.0,
                        slide: if wheels.sliding[k] {
                            wheels.slip[k][0]
                        } else {
                            0.0
                        },
                        side: wheels.slip[k][1],
                        slip: wheels.slip[k][0],
                        rear: k >= 2,
                    }
                }))
            }
            Body::Full(car) => {
                let s = &car.state;
                let (sin_h, cos_h) = s.heading.sin_cos();
                Some(std::array::from_fn(|k| {
                    let wheel = &s.wheels[k];
                    let spec = car.config.wheels[k];
                    let centre = place_car_point(
                        [spec.x, spec.y, 0.0],
                        [car.position[0], car.position[1], s.z],
                        s.heading,
                        s.pitch,
                        s.roll,
                    );
                    let body_x = s.longitudinal_speed - s.yaw_rate * spec.y;
                    let body_y = s.lateral_speed + s.yaw_rate * (spec.x - car.config.yaw_centre());
                    let (sin_s, cos_s) = wheel.steer_angle.sin_cos();
                    WheelTrace {
                        contact: [centre[0], centre[1], wheel.contact_height],
                        velocity: [
                            cos_h * body_x - sin_h * body_y,
                            sin_h * body_x + cos_h * body_y,
                        ],
                        axle: [
                            -cos_h * sin_s - sin_h * cos_s,
                            -sin_h * sin_s + cos_h * cos_s,
                        ],
                        down: wheel.in_contact && wheel.grounded,
                        sliding: wheel.sliding,
                        friction_use: wheel.friction_use,
                        load: wheel.normal_load,
                        slide: if wheel.sliding {
                            wheel.longitudinal_slip
                        } else {
                            0.0
                        },
                        side: -sin_s * body_x + cos_s * body_y,
                        slip: s.slip_pair(&car.config, k)[0],
                        rear: spec.rear,
                    }
                }))
            }
            Body::Belt(_) => None,
        }
    }

    /// The racer as one of the cars about the others (item 180,
    /// `ai_controller::Other`): its object id, a racer's descriptor (2) and
    /// controller (3), its car's state, its race coordinate, its bounds by
    /// its half width and length, its driver's path and its action.
    /// `0x607122..0x607141`: the race over, with a 2 s reset ghost from
    /// `tick` (the racer's clock), written straight.
    pub fn end_race(&mut self, tick: u32) {
        self.race_over = true;
        self.ghost = crate::reset_ghost::Timer {
            stamp: tick,
            seconds: crate::reset_ghost::RACE_OVER_SECONDS,
        };
    }

    pub fn as_other(&self, tick: u32) -> crate::ai_controller::Other {
        let velocity = self.velocity();
        let forward = self.pose().axes[0];
        let flat = forward[0].hypot(forward[1]).max(1.0e-6);
        crate::ai_controller::Other {
            id: self.id,
            descriptor: 2,
            controller: 3,
            participant: true,
            position: self.position(),
            velocity,
            heading: [forward[0] / flat, forward[1] / flat, 0.0],
            accel: self.accel,
            signed_speed: self.speed(),
            speed: (velocity[0] * velocity[0]
                + velocity[1] * velocity[1]
                + velocity[2] * velocity[2])
                .sqrt(),
            route: self.standing.route,
            bounds: Some(crate::ai_planner::Bounds::Box {
                center: [0.0; 3],
                extent: [self.half[1], self.half[0], 0.7],
            }),
            path: self.racer.shared_path(),
            node: self.racer.route.node,
            action: self.racer.action.as_ref().map(|action| action.kind),
            ghost: self.ghost.running(tick),
            race_over: self.race_over,
        }
    }

    /// The mover: 1 full physics, 3 the mellow mover, 4 the belt.
    pub fn mover(&self) -> u8 {
        match &self.body {
            Body::Mellow(_) => 3,
            Body::Full(_) => 1,
            Body::Belt(_) => 4,
        }
    }

    /// Its gear as the gates read it (`C+0x434`): 0 reverse, 1 neutral, 2
    /// first, on every mover.
    pub fn nitrous_gear(&self) -> i32 {
        match &self.body {
            Body::Full(car) => car.state.drive_train.gear as i32,
            _ => self.gear(),
        }
    }

    /// What the start line's backfire reads of it (`0x5F5F4F..0x5F602D`,
    /// `car_nitrous::Backfire`): in neutral (`C+0x434` 1), its engine's rpm
    /// and its config's idle and limiter. The full car's alone: a drag's or
    /// a drift's sits in neutral with the gas full through the countdown
    /// (stage 3: gas 1, selector 1), while the mellow mover's gear is the
    /// Melov8r's (`0x5A2B60`), which its automatic keeps at 2 or more, so it
    /// never reads neutral, and the belt carries only a mellow car off the
    /// loaded ground.
    pub fn backfire_reading(&self) -> Option<(bool, f32, f32, f32)> {
        match &self.body {
            Body::Full(car) => Some((
                self.nitrous_gear() == 1,
                car.state.engine_rpm,
                car.config.idle_rpm,
                car.config.limiter_rpm,
            )),
            _ => None,
        }
    }

    /// What a gear change's flame reads of it (`0x5EBE00`,
    /// `car_nitrous::Backfire::change`). The mellow mover's gear is its
    /// automatic's (`0x5AB190`, `ai_mellow`), left on the car once an update
    /// after the substeps (`0x5A2B60`), as here once a frame.
    pub fn change_reading(&self) -> crate::car_nitrous::ChangeReading {
        let (clutch, held) = match &self.body {
            Body::Full(car) => (Some(car.state.drive_train.clutched), car.state.race_held),
            _ => (None, false),
        };
        crate::car_nitrous::ChangeReading {
            gear: self.shift_reading().0,
            clutch,
            held,
        }
    }

    /// `0x5ECE00`: the full car model (mover 1) whose engine's heat is
    /// blown (`0x5942C0`, exactly 2); never on the mellow or belt movers.
    /// Its stream is the player's alone (`0x484E9D`), the race's result 8
    /// every car's (`0x6076D0`).
    pub fn engine_blown(&self) -> bool {
        self.heat().is_some_and(crate::drag_rules::blown)
    }

    /// The full car's engine heat (`E+0x8C`; -1 before the port's state
    /// makes its engine, as a new PhysMov's, `0x5AA684`), none on another
    /// mover.
    pub fn heat(&self) -> Option<f32> {
        match &self.body {
            Body::Full(car) => Some(
                car.state
                    .engine
                    .as_ref()
                    .map_or(crate::drag_rules::HEAT_OFF, |engine| engine.heat),
            ),
            _ => None,
        }
    }

    /// What Race Stats' shift counter reads of it (`0x5F7659`): its gear as
    /// `C+0x434` keeps it (the gates' reading, a full car in reverse 0 as
    /// the player's), whether it is the full car model (`car+0x28` 1) and
    /// that model's transmission's last change's quality (`T+0x68`); the
    /// movers have none to rate a change.
    pub fn shift_reading(&self) -> (i32, bool, f32) {
        match &self.body {
            Body::Full(car) => (
                if car.state.reverse_mode {
                    0
                } else {
                    car.state.drive_train.gear as i32
                },
                true,
                car.state.drive_train.quality,
            ),
            _ => (self.gear(), false, 0.0),
        }
    }

    /// The speed byte of the lane on the node it is on (`0x4024F0`), m/s;
    /// 0 with no node or lane.
    fn default_lane_speed(&self, lane: i32) -> f32 {
        let speed = || {
            let (segment, index) = self.racer.route.node?;
            let node = self
                .file
                .network
                .get(&segment)?
                .nodes
                .get(usize::try_from(index).ok()?)?;
            node.speeds.get(usize::try_from(lane).ok()?).copied()
        };
        speed().map_or(0.0, f32::from)
    }

    /// What the nitrous gates read of the car (`0x40D850`): its wheels down,
    /// the driven wheels' slip, its gear and its revs against the
    /// transmission's window (`0x402590`). The mellow mover's window is its
    /// shift table's (`+0x1C0` .. `+0x19C`); the full car's is the
    /// gearbox's own table (`0x5946E0`, `0x594670`): the mapped change-down
    /// point with `T+0x7C`, the change-up point with `T+0x78` (`+0x80` in
    /// second, N76 G05), at most the redline (the limiter in a drag).
    fn nitrous_motion(&self, view: &RacerCar) -> ai_nitrous::Motion {
        let mover = self.mover();
        let off = ai_nitrous::DEBUG_RPM_OFF;
        let no_window = ai_nitrous::Window {
            reject: true,
            upper: None,
            rpm: self.rpm(),
        };
        let window = match &self.body {
            Body::Mellow(car) => {
                let wheels = &car.wheels;
                match (wheels.down.get(wheels.gear), wheels.up.get(wheels.gear)) {
                    (Some(&lower), Some(&upper)) => {
                        ai_nitrous::rpm_window(mover, wheels.rpm, lower, upper, off)
                    }
                    _ => no_window,
                }
            }
            Body::Full(car) => {
                let train = &car.state.drive_train;
                let spec = car.config.driveline.as_ref();
                match spec.filter(|spec| train.gear < spec.gear_ratios.len()) {
                    Some(spec) => {
                        let native = spec.native();
                        let [base78, lower7c, base80] = train.offsets;
                        let bounds = ai_nitrous::transmission(
                            train.gear as i32,
                            base78,
                            base80,
                            lower7c,
                            native.up(train.gear),
                            native.mapped(train.gear),
                            spec.shift_cap(self.mode == Mode::Drag),
                        );
                        ai_nitrous::rpm_window(
                            mover,
                            car.state.engine_rpm,
                            bounds.lower,
                            bounds.upper,
                            off,
                        )
                    }
                    None => no_window,
                }
            }
            Body::Belt(_) => ai_nitrous::rpm_window(mover, self.rpm(), 0.0, 0.0, off),
        };
        ai_nitrous::Motion {
            mover,
            state: self.wheels_down() as i32,
            contact: self.contact,
            traction: ai_nitrous::traction(
                &view.slips.map(|(along, _)| along),
                &ai_nitrous::driven_wheels(self.spec.rear_bias),
            ),
            gear: self.nitrous_gear(),
            window,
        }
    }

    /// What its nitrous reads this frame (`ai_nitrous::Controller::step`):
    /// the lane's speed limit from the collection's active element (the
    /// node's own byte with none) and the lane speeds along its collection
    /// from the element it lies on (a drag's policy is eligibility alone,
    /// which reads neither).
    fn nitrous_inputs(&self, view: &RacerCar, speeds: &mut Vec<f32>) -> NitrousInputs {
        let drag = self.mode == Mode::Drag;
        let motion = self.nitrous_motion(view);
        let lane = self.racer.request.lane;
        let collection = &self.racer.route.collection;
        speeds.clear();
        if !drag {
            speeds.extend(
                collection
                    .elements
                    .iter()
                    .map(|element| ai_nitrous::lane_speed(&element.speeds, lane)),
            );
        }
        let limit = match usize::try_from(collection.ad)
            .ok()
            .and_then(|active| collection.elements.get(active))
        {
            Some(element) => ai_nitrous::lane_speed(&element.speeds, lane),
            None => self.default_lane_speed(lane),
        };
        NitrousInputs {
            motion,
            lane,
            limit,
            index: self
                .racer
                .row_index
                .and_then(|index| usize::try_from(index).ok())
                .unwrap_or(0),
        }
    }
}

/// What a racer's nitrous reads beside its frame and its speeds along the
/// collection: the car's motion, the lane, the lane's limit and the
/// element.
struct NitrousInputs {
    motion: ai_nitrous::Motion,
    lane: i32,
    limit: f32,
    index: usize,
}

/// The driver's fields as the full-physics car takes them
/// (`ai_racer::drive_input`'s, with the alternative driver's handbrake and
/// its clutch's flag: the clutch held in state 1, its travel kept, while
/// the handbrake is past 0.8, `0x5A1400`'s `+0x74`, N76 C01; the shared
/// driver writes none).
fn full_input(
    word: u16,
    gas: f32,
    brake: f32,
    handbrake: f32,
    selector: i32,
    clutch: bool,
    nitrous: f32,
) -> DriveInput {
    DriveInput {
        throttle: gas,
        brake_reverse: brake,
        steer: 0.0,
        handbrake,
        nitrous,
        manual: false,
        shift: 0,
        handbrake_clutch: false,
        clutch_flag: Some(clutch),
        held: selector == 1,
        drag: false,
        drag_class: None,
        steer_angle: Some(steering_radians(word)),
        gear_request: Some(selector),
    }
}

/// The racers' standings: the order (`0x5EEC80`, its comparator `0x5EEC00`
/// for a race other than kind 7), each racer's finish ordinal (`+0x0C`,
/// `0x5EEF70`) and result (`+0x10`, `0x606CB0`), and the most laps each has
/// made (`+9`). Racer 0 is the player's, the rest the opponents' in grid
/// order.
#[derive(Clone, Debug, PartialEq)]
pub struct Standings {
    /// The racers by standing, the leader first (the race's array,
    /// `+0xBD0`).
    order: Vec<usize>,
    /// Each racer's finish ordinal, 0 until it finishes.
    pub finish: Vec<u8>,
    /// Each racer's result, 0 until it has one: 1 finished, 3 knocked out,
    /// 8 a blown engine, 9 totaled, `0xB` time up.
    result: Vec<u8>,
    /// The progress each is ranked on (`+0x20`): the running value, kept as
    /// it stood once the racer has finished (`0x606CB0` stores `+0x14`
    /// there).
    progress: Vec<f32>,
    /// The most laps each has made as the race last read them (`+9`; a
    /// new most is the lap counter's `+0x0D`, [`Self::laps_made`]).
    laps: Vec<i32>,
    /// Each racer finished by [`Self::finished`] since the last sort. The
    /// original's update sorts (`0x60791A`) and knocks out (`0x6079AF`)
    /// before it gives a finish (`0x608C48`), where the port gives the
    /// finish first: the next sort still takes such a racer's progress, on
    /// the lap it has just made, and keeps it from there. Its ordinal
    /// counts (ours: against another finisher the original's sort would
    /// read the progress for that one update).
    fresh: Vec<bool>,
}

/// `0x5EEC00`, a race other than kind 7: whether `b` goes ahead of `a`:
/// both finished, the lower ordinal; else the greater progress (`+0x20`).
/// A tie keeps the order.
pub fn swaps(a: (u8, f32), b: (u8, f32)) -> bool {
    if a.0 != 0 && b.0 != 0 {
        b.0 < a.0
    } else {
        a.1 < b.1
    }
}

impl Standings {
    /// `racers` on the line, in order of their numbers, none finished.
    pub fn new(racers: usize) -> Standings {
        Standings {
            order: (0..racers).collect(),
            finish: vec![0; racers],
            result: vec![0; racers],
            progress: vec![0.0; racers],
            laps: vec![0; racers],
            fresh: vec![false; racers],
        }
    }

    /// How many racers the race holds.
    pub fn racers(&self) -> usize {
        self.order.len()
    }

    /// The racers by standing, the leader first.
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    /// A racer's result, 0 for none yet.
    pub fn result(&self, racer: usize) -> u8 {
        self.result.get(racer).copied().unwrap_or(0)
    }

    /// How many racers have a result (`race+0x28`, which `0x606CB0` counts
    /// up at each).
    pub fn results(&self) -> u32 {
        self.result.iter().filter(|&&code| code != 0).count() as u32
    }

    /// `0x606CB0` with a place of its own (a knockout's, a time-up's, a Lap
    /// KO's close): the ordinal `place` and the result `code`, once; false
    /// for a racer that has its result already.
    pub fn assign(&mut self, racer: usize, place: u8, code: u8) -> bool {
        if racer >= self.order.len() || self.has_finished(racer) || self.result[racer] != 0 {
            return false;
        }
        self.finish[racer] = place;
        self.result[racer] = code;
        true
    }

    /// `0x5EEFB0`: from the back of the standings, the place of the last
    /// racer with no ordinal; with none, the first ordinal free
    /// (`0x5EEF70`, which can then run one past the racers).
    pub fn last_unranked(&self) -> u8 {
        match self
            .order
            .iter()
            .rposition(|&racer| self.finish[racer] == 0)
        {
            Some(at) => at as u8 + 1,
            None => (1..=u8::MAX)
                .find(|n| !self.finish.contains(n))
                .unwrap_or(u8::MAX),
        }
    }

    /// The lap counter's news for each racer (`0x5F7C30`'s `+0x0D`): which
    /// have made more laps than they had (`+9`, `laps` by racer), the most
    /// kept. A car back over the line and on again makes none.
    pub fn laps_made(&mut self, laps: &[i32]) -> Vec<bool> {
        laps.iter()
            .take(self.laps.len())
            .enumerate()
            .map(|(racer, &now)| {
                let made = now > self.laps[racer];
                if made {
                    self.laps[racer] = now;
                }
                made
            })
            .collect()
    }

    /// The most laps a racer has made (`+9`), as [`Self::laps_made`] last
    /// read them.
    pub fn laps(&self, racer: usize) -> i32 {
        self.laps.get(racer).copied().unwrap_or(0)
    }

    /// The racer in front.
    pub fn leader(&self) -> usize {
        self.order.first().copied().unwrap_or(0)
    }

    /// Whether a racer has finished.
    pub fn has_finished(&self, racer: usize) -> bool {
        self.finish.get(racer).is_some_and(|&ordinal| ordinal != 0)
    }

    /// The sort on each racer's progress (lap and share since the start),
    /// `progress` by racer: adjacent pairs swapped by the comparator, pass
    /// on pass until one swaps none (`0x5EEC80`; ours, at most one pass a
    /// racer, since a comparator that sets finished racers by ordinal and
    /// the rest by progress need not be a total order).
    pub fn sort(&mut self, progress: &[f32]) {
        for (racer, &value) in progress.iter().enumerate().take(self.order.len()) {
            if self.finish[racer] == 0 || self.fresh[racer] {
                self.progress[racer] = value;
            }
        }
        for _ in 0..self.order.len() {
            let mut swapped = false;
            for at in 0..self.order.len().saturating_sub(1) {
                let (a, b) = (self.order[at], self.order[at + 1]);
                if swaps(
                    (self.finish[a], self.progress[a]),
                    (self.finish[b], self.progress[b]),
                ) {
                    self.order.swap(at, at + 1);
                    swapped = true;
                }
            }
            if !swapped {
                break;
            }
        }
        self.fresh.iter_mut().for_each(|fresh| *fresh = false);
    }

    /// `0x5EEF70`: a racer's finish, the first ordinal no racer holds, and
    /// its result 1 (`0x606CB0`'s code 1); kept once given.
    pub fn finished(&mut self, racer: usize) -> u8 {
        if self.finish[racer] == 0 {
            let racers = self.finish.len() as u8;
            self.finish[racer] = (1..=racers)
                .find(|n| !self.finish.contains(n))
                .unwrap_or(racers);
            self.fresh[racer] = true;
            if self.result[racer] == 0 {
                self.result[racer] = 1;
            }
        }
        self.finish[racer]
    }

    /// A racer's place, from 1 (`+0x0A`).
    pub fn place(&self, racer: usize) -> u32 {
        self.order
            .iter()
            .position(|&each| each == racer)
            .map_or(self.order.len() as u32, |at| at as u32 + 1)
    }
}

/// The laps a racer has made since the go, its progress then
/// `at_go` and its lap now: a car on the grid behind a circuit's line
/// (past half a lap) makes its first crossing into the race (ours: the
/// original counts its laps from its own start). A sprint's grid is behind
/// its start line, a share under 0 (`race_route::Progress::fraction`), and
/// its one lap runs to the finish line: the laps are the lap count. Until
/// 2026-10-07 `floor` took the negative share for a lap behind, and an
/// opponent finished a sprint at the go.
pub fn laps_done(at_go: f32, lap: i32) -> i32 {
    if at_go < 0.0 {
        return lap;
    }
    let behind = at_go.fract() > 0.5;
    lap - at_go.floor() as i32 - i32::from(behind)
}

/// Metres along the strip from the start line at `p`: ours, as
/// [`strip_progress`], for a drag whose paths give no route.
pub fn strip_metres(track: &crate::test_track::Track, p: [f32; 2]) -> f32 {
    let start = &track.start;
    (p[0] - start.point[0]) * start.forward[0] + (p[1] - start.point[1]) * start.forward[1]
}

/// A drag's progress at `p`: the share of the strip from the start line to
/// the finish line, 0 at the start. Ours, for a drag whose paths give no
/// route; the race reads the drag's route's coordinate as the original
/// (`race_route::RaceRoute::build` on its `Paths` file, N84).
pub fn strip_progress(track: &crate::test_track::Track, p: [f32; 2]) -> f32 {
    let start = &track.start;
    let Some(finish) = track.finish.as_ref() else {
        return 0.0;
    };
    let along = |q: [f32; 2]| {
        (q[0] - start.point[0]) * start.forward[0] + (q[1] - start.point[1]) * start.forward[1]
    };
    let total = along(finish.point);
    if total.abs() < 1.0 {
        return 0.0;
    }
    along(p) / total
}

/// A belt car as its racer reads it: its wheels down (`+0x390`), the
/// belt's slips, mover 4.
fn belt_car(car: &BeltCar, half: [f32; 2]) -> RacerCar {
    RacerCar {
        position: car.position,
        velocity: car.velocity,
        heading: car.rotation[1].atan2(car.rotation[0]),
        forward_speed: car.forward_speed,
        half_width: half[0],
        half_length: half[1],
        front_contact: car.wheels[0].contact || car.wheels[1].contact,
        wheel_contact: car.wheels.iter().any(|w| w.contact),
        slips: std::array::from_fn(|k| (car.wheels[k].long_slip, car.wheels[k].lateral_slip)),
        slip_angle: crate::ai_driver::slip_angle(
            car.forward_speed,
            i64::from(car.heading),
            car.velocity[0],
            car.velocity[1],
        ),
        coord: 0.0,
        model_flag: false,
        mover: 4,
        participant: false,
    }
}

/// The car's available acceleration at `speed` along the belt's line
/// (`0x4038D0` with the belt's derivative, `ai_planner::acceleration`): its
/// drive curve at the speed over the catch-up's scale (`car+0x468`, the
/// racer's, N57b B18), the drag (`+0x370`) over the mass (`+0x220`) less
/// the draft (`1 - C+0x4DC`). Ours: the performance's cutoff
/// (`*(car+0x10) + 0x20`) has no writer read yet, so none caps the curve.
fn available_acceleration(
    drive: &Curve,
    spec: &MellowSpec,
    draft: f32,
    scale: f32,
    speed: f32,
    derivative: [f32; 3],
) -> f64 {
    crate::ai_planner::acceleration(
        speed,
        scale,
        drive,
        draft,
        spec.aero.drag,
        spec.body.mass,
        0.0,
        [0.0; 3],
        [0.0; 3],
        true,
        derivative,
        2,
    )
    .result
}

/// The car at rest on its grid slot: on full physics at the ground under
/// the slot; on the mellow mover its centre of mass over the ground with
/// the travel at zero.
fn place(
    spec: &MellowSpec,
    rating: f32,
    full: Option<&(VehicleConfig, f32)>,
    grid: ([f32; 3], f32),
    ground: &dyn Ground,
) -> Body {
    if let Some((config, offset)) = full {
        return Body::Full(Box::new(FullCar::new(
            config.clone(),
            *offset,
            grid,
            ground,
        )));
    }
    let (p, heading) = grid;
    let floor = ground
        .under([p[0], p[1], p[2] + 2.0])
        .map_or(p[2], |(z, _)| z);
    let z = floor + spec.radius[0] - (spec.wheels[0][2] - spec.body.cog[2]);
    Body::Mellow(Mellow::new(
        spec.clone(),
        rating,
        [p[0], p[1], z],
        heading,
        &Car::default(),
        ground,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_route::parse_route_file;
    use crate::test_track::{parse_markers, Track};

    fn game_file(path: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("../{path}")).ok()
    }

    struct Flat(f32);

    impl Ground for Flat {
        fn under(&self, _point: [f32; 3]) -> Option<(f32, [f32; 3])> {
            Some((self.0, [0.0, 0.0, 1.0]))
        }
    }

    /// A LAN racer on the wheel, 15 m/s through a bend from its grid: its
    /// place at `t` seconds, its spin and its velocity.
    fn bend(from: Pose, t: f32) -> RemotePlace {
        const SPEED: f32 = 15.0;
        const TURN: f32 = 0.3;
        let start = from.axes[0][1].atan2(from.axes[0][0]);
        let heading = start + TURN * t;
        let radius = SPEED / TURN;
        let origin = [
            from.origin[0] + radius * (heading.sin() - start.sin()),
            from.origin[1] - radius * (heading.cos() - start.cos()),
            from.origin[2],
        ];
        let (s, c) = heading.sin_cos();
        RemotePlace {
            pose: Pose {
                origin,
                axes: [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]],
            },
            velocity: [SPEED * c, SPEED * s, 0.0],
            spin: [0.0, 0.0, TURN],
        }
    }

    /// Item 203: a LAN racer in every race's mode, a drag and a drift from
    /// their full physics too, is on the mellow mover where its snapshots
    /// have it, its wheels rolling at its speed, steered, geared and turning
    /// its engine; with none it brakes to a stop on its own mover.
    #[test]
    fn a_lan_racer_is_where_its_snapshots_have_it_in_every_mode() {
        for (mode, track) in [
            (Mode::Circuit, 4705),
            (Mode::Drag, 4709),
            (Mode::Drift, 4708),
            (Mode::StreetX, 4705),
        ] {
            let Some((mut opponent, _track, ground)) = the_240sx(mode, track) else {
                eprintln!("skipped: no {mode:?} files");
                return;
            };
            let dt = 1.0 / 30.0;
            // Its own bottle, a Pro part's.
            opponent.nitrous.bottle = crate::car_nitrous::Bottle::new(crate::car_nitrous::Setup {
                capacity: 4.0,
                factor: 1.7,
            });
            // The countdown: held at its grid by its own snapshots.
            let start = opponent.pose();
            let still = RemoteInput {
                place: Some(RemotePlace {
                    pose: start,
                    velocity: [0.0; 3],
                    spin: [0.0; 3],
                }),
                gear: 1,
                rpm: 4000.0,
                gas: 1.0,
                ..Default::default()
            };
            for _ in 0..30 {
                opponent.remote_frame(dt, 0.0, false, &still, &ground);
            }
            assert!(matches!(opponent.body, Body::Mellow(_)), "{mode:?}");
            let rest = opponent.pose();
            assert!((rest.origin[0] - start.origin[0]).abs() < 1e-3);
            assert!((opponent.rpm() - 4000.0).abs() < 1.0, "revving in neutral");
            assert!(opponent.racer.driver.longitudinal.brake == 1.0);
            // Driving: 60 frames of the bend, steering left in third.
            let mut input = RemoteInput {
                steering_word: 1000,
                gas: 0.7,
                gear: 4,
                rpm: 5000.0,
                nitrous: true,
                charge: 2.0,
                ..Default::default()
            };
            let roll = opponent.wheel(0).2;
            for k in 1..=60 {
                let t = k as f32 * dt;
                input.place = Some(bend(start, t));
                opponent.remote_frame(dt, t, true, &input, &ground);
                let (at, place) = (opponent.pose(), bend(start, t));
                let off: f32 = (0..3)
                    .map(|i| (at.origin[i] - place.pose.origin[i]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                assert!(off < 0.01, "{mode:?} {k}: {off}");
            }
            assert!((opponent.speed() - 15.0).abs() < 0.1);
            assert!((opponent.velocity()[2]).abs() < 0.1);
            let radius = match &opponent.body {
                Body::Mellow(car) => car.spec.radius[2],
                _ => unreachable!(),
            };
            let spin = opponent.wheel_spin(2) * radius;
            assert!((12.0..22.0).contains(&spin), "{mode:?}: {spin}");
            assert!(opponent.wheel(0).2 != roll);
            assert!((opponent.wheel(0).1 - steering_radians(1000)).abs() < 1e-3);
            assert_eq!(opponent.gear(), 4);
            assert!(opponent.rpm() > 1000.0, "{}", opponent.rpm());
            assert!(opponent.nitrous.bottle.firing());
            assert!(opponent.racer.nitrous_band > 0);
            assert_eq!(opponent.wheels_down(), 4);
            let traces = opponent.wheel_traces().expect("its wheels' traces");
            assert!(traces.iter().all(|trace| trace.down));
            // A hit to its reset: the ghost runs its two seconds once.
            input.ghost = true;
            opponent.remote_frame(dt, 2.1, true, &input, &ground);
            assert!(opponent.was_reset);
            assert!(opponent.ghost.running((2.2 * TICKS) as u32));
            opponent.remote_frame(dt, 2.2, true, &input, &ground);
            assert!(!opponent.was_reset);
            // Its snapshots stop: no gas, the brake, its own mover.
            let from = opponent.pose().origin;
            let lost = RemoteInput::default();
            for k in 0..240 {
                opponent.remote_frame(dt, 2.2 + k as f32 * dt, true, &lost, &ground);
            }
            let to = opponent.pose().origin;
            let ran = (to[0] - from[0]).hypot(to[1] - from[1]);
            assert!((2.0..80.0).contains(&ran), "{mode:?}: {ran}");
            assert!(opponent.speed().abs() < 0.5, "{}", opponent.speed());
            assert!(!opponent.nitrous.bottle.firing());
        }
    }

    /// `r2_progress.py standings-vectors`: progress 0.4 against 0.6 swaps;
    /// finished 2 against 1 swaps whatever the progress; a tie keeps the
    /// order. The first to finish takes 1.
    #[test]
    fn a_totaled_racer_takes_the_last_unranked_place() {
        let mut standings = Standings::new(3);
        standings.sort(&[0.9, 0.8, 0.7]);
        assert!(standings.assign(0, 1, 1));
        let place = standings.last_unranked();
        assert!(standings.assign(2, place, 9));
        assert_eq!(standings.result(2), 9);
        assert_eq!(standings.place(2), place as u32);
        assert!(!standings.assign(2, place, 9));
    }

    #[test]
    fn the_standings() {
        assert!(swaps((0, 0.4), (0, 0.6)));
        assert!(!swaps((0, 0.6), (0, 0.4)));
        assert!(!swaps((0, 0.5), (0, 0.5)));
        assert!(swaps((2, 9.0), (1, 0.0)));
        let mut standings = Standings::new(2);
        standings.sort(&[0.97, 0.98]);
        assert_eq!((standings.place(0), standings.place(1)), (2, 1));
        assert_eq!(standings.finished(1), 1);
        assert_eq!(standings.finished(0), 2);
        assert_eq!(standings.finished(1), 1);
        standings.sort(&[12.0, 11.0]);
        assert_eq!(standings.place(1), 1);
        // From behind the line: its first crossing is not a lap.
        assert_eq!(laps_done(0.97, 1), 0);
        assert_eq!(laps_done(0.97, 11), 10);
        assert_eq!(laps_done(0.02, 10), 10);
        // A sprint's grid is behind its start line: a share under 0, and no
        // lap made until it crosses the finish line.
        assert_eq!(laps_done(-0.03, 0), 0);
        assert_eq!(laps_done(-0.03, 1), 1);
    }

    /// Four racers: the order bubbled to rest on the progress, a tie keeping
    /// the order it had, the finish ordinals handed out first free and kept,
    /// finished racers ranked by ordinal whatever their progress.
    #[test]
    fn four_racers_are_ordered_by_progress_and_finish() {
        let mut standings = Standings::new(4);
        assert_eq!(standings.racers(), 4);
        assert_eq!(
            [0, 1, 2, 3].map(|racer| standings.place(racer)),
            [1, 2, 3, 4]
        );
        standings.sort(&[0.10, 0.40, 0.30, 0.20]);
        assert_eq!(
            [0, 1, 2, 3].map(|racer| standings.place(racer)),
            [4, 1, 2, 3]
        );
        assert_eq!(standings.leader(), 1);
        // A tie keeps the order the racers stand in.
        standings.sort(&[0.10, 0.40, 0.40, 0.40]);
        assert_eq!(
            [1, 2, 3, 0].map(|racer| standings.place(racer)),
            [1, 2, 3, 4]
        );
        // The player (0) passes everyone at once.
        standings.sort(&[0.90, 0.40, 0.45, 0.41]);
        assert_eq!(
            [0, 2, 3, 1].map(|racer| standings.place(racer)),
            [1, 2, 3, 4]
        );
        // The last of two laps: racer 2 crosses first, then 0, then 3, each
        // ordinal kept once given and its progress with it.
        standings.sort(&[1.99, 1.45, 2.01, 1.95]);
        assert!(!standings.has_finished(2));
        assert_eq!(standings.finished(2), 1);
        standings.sort(&[2.01, 1.50, 2.30, 1.99]);
        assert_eq!(standings.finished(0), 2);
        standings.sort(&[2.30, 1.55, 2.60, 2.01]);
        assert_eq!(standings.finished(3), 3);
        assert_eq!(standings.finished(2), 1);
        assert!(standings.has_finished(2) && !standings.has_finished(1));
        // Finished racers rank by ordinal whatever they run on, ahead of the
        // one still racing.
        standings.sort(&[9.0, 1.9, 9.0, 9.0]);
        assert_eq!(
            [2, 0, 3, 1].map(|racer| standings.place(racer)),
            [1, 2, 3, 4]
        );
        // The last to finish takes the last ordinal.
        assert_eq!(standings.finished(1), 4);
        assert_eq!(standings.finish, vec![2, 4, 1, 3]);
    }

    /// The player's finish place in a field of four: behind whoever had
    /// finished before it, ahead of whoever has not; the first across takes
    /// 1 whatever the others are doing.
    #[test]
    fn the_players_finish_is_its_place_among_all() {
        let mut standings = Standings::new(4);
        standings.sort(&[1.99, 1.97, 1.5, 1.2]);
        assert_eq!(standings.finished(0), 1);
        let mut behind = Standings::new(4);
        behind.sort(&[1.99, 2.0, 2.0, 1.2]);
        assert_eq!(behind.finished(1), 1);
        assert_eq!(behind.finished(2), 2);
        assert_eq!(behind.finished(0), 3);
        // The one still racing is behind the finished.
        behind.sort(&[2.5, 2.2, 2.1, 1.9]);
        assert_eq!([1, 2, 0, 3].map(|racer| behind.place(racer)), [1, 2, 3, 4]);
    }

    /// A comparator that mixes ordinals and progress is not a total order
    /// (a finished 1 beats a finished 2, which beats a runner's progress,
    /// which beats the 1): the sort still comes to rest.
    #[test]
    fn a_cycle_in_the_comparator_comes_to_rest() {
        let mut standings = Standings::new(3);
        standings.sort(&[4.0, 5.0, 4.5]);
        standings.finish = vec![1, 2, 0];
        standings.sort(&[4.0, 5.0, 4.5]);
        let places = [0, 1, 2].map(|racer| standings.place(racer));
        let mut sorted = places;
        sorted.sort_unstable();
        assert_eq!(sorted, [1, 2, 3], "{places:?}");
    }

    /// The opponent against the canon 240SX (3): a model with a `CARS`
    /// folder, never the player's own.
    #[test]
    fn the_pick_is_another_car() {
        let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let exists = |name: &str| {
            std::path::Path::new(&format!("../nfsu2/CARS/{name}/GEOMETRY.BIN")).exists()
        };
        for seed in [1u32, 0x1234_5678, 0xDEAD_BEEF] {
            let (model, name) = pick(&globalb, 3, seed, &exists).expect("a pick");
            println!("seed {seed:#x}: {model} {name}");
            assert!(exists(&name));
        }
    }

    /// A field's cars are each drawn on their own (`allowSame`, N57c's
    /// B19): every pick a car on the card, the same seed the same car; an
    /// SUV race draws from the three SUVs (Hummer, Navigator, Escalade: 8,
    /// 9, 10), the player's among them.
    #[test]
    fn a_field_draws_each_car_on_its_own() {
        let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let exists = |name: &str| game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some();
        for seed in [1u32, 0x1234_5678, 0xDEAD_BEEF, 7, 99, 12_345] {
            for k in 0..3u32 {
                let at = seed.wrapping_add((k + 1).wrapping_mul(0x9E37_79B9)) | 1;
                let (model, name) = pick_among(&globalb, 3, at, false, -1.0, &exists)
                    .expect("a car for each of three");
                println!("seed {seed:#x} slot {k}: {model} {name}");
                assert!(exists(&name));
                assert_eq!(
                    pick_among(&globalb, 3, at, false, -1.0, &exists),
                    Some((model, name))
                );
            }
        }
        // An SUV race, the player in the Navigator (9).
        for k in 0..3u32 {
            let at = 5u32.wrapping_add((k + 1).wrapping_mul(0x9E37_79B9)) | 1;
            let (model, _) = pick_among(&globalb, 9, at, true, -1.0, &exists).expect("an SUV");
            assert!([8, 9, 10].contains(&model), "{model}");
        }
    }

    /// The drive curve the collection seeds on: the 240SX's first point is
    /// first gear's pull, a few m/s², and it falls to zero at its end.
    #[test]
    fn the_drive_curve() {
        let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let at = crate::car_suspension::find_record(&globalb, "240SX").unwrap();
        let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
        let (values, end) = crate::car_ratings::drive_acceleration(record, 0x2C0).unwrap();
        println!("end {end:.1} m/s, {:?}", &values[..8]);
        assert_eq!(values.len(), 64);
        assert!(values[0] > 2.0 && values[0] < 10.0, "{}", values[0]);
        assert_eq!(values[63], 0.0);
        assert!(end > 50.0 && end < 130.0, "{end}");
    }

    /// A test track's files: GLOBALB, its route file and its markers.
    fn track_files(track: u32) -> Option<(Vec<u8>, RouteFile, Track)> {
        let globalb = game_file("nfsu2/GLOBAL/GLOBALB.BUN")?;
        let routes = game_file(&format!("nfsu2/TRACKS/ROUTESL4RG/Routes{track}F.bin"))?;
        let markers = game_file("nfsu2/TRACKS/ROUTESL4RG/TrackPosMarkersAll.bin")?;
        let track = Track::from_markers(&parse_markers(&markers), track).expect("its markers");
        Some((globalb, parse_route_file(&routes).unwrap(), track))
    }

    /// Where a point stands on a network's roads: how far outside the
    /// nearest stretch's width on its side (negative on it, the widths
    /// interpolated between its two nodes), and its offset across that
    /// stretch's centre line, positive to the right.
    fn road(network: &Network, p: [f32; 2]) -> (f64, f64) {
        let c = |v: f32| f64::from(v);
        let width = |w: u16| f64::from(w) / 256.0;
        let mut best = (f64::MAX, f64::MAX, 0.0);
        for segment in network.values() {
            for pair in segment.nodes.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                let d = [c(b.xy[0]) - c(a.xy[0]), c(b.xy[1]) - c(a.xy[1])];
                let length2 = d[0] * d[0] + d[1] * d[1];
                if length2 < 1e-6 {
                    continue;
                }
                let r = [c(p[0]) - c(a.xy[0]), c(p[1]) - c(a.xy[1])];
                let t = ((r[0] * d[0] + r[1] * d[1]) / length2).clamp(0.0, 1.0);
                let q = [r[0] - t * d[0], r[1] - t * d[1]];
                let gap = q[0].hypot(q[1]);
                let across = (q[0] * d[1] - q[1] * d[0]) / length2.sqrt();
                let right = across > 0.0;
                let lerp = |k: usize| width(a.widths[k]) * (1.0 - t) + width(b.widths[k]) * t;
                let outside = gap - if right { lerp(1) } else { lerp(0) };
                if gap < best.1 {
                    best = (outside.min(best.0), gap, across);
                } else {
                    best.0 = best.0.min(outside);
                }
            }
        }
        (best.0, best.2)
    }

    /// The canon 240SX as the opponent, raced in `mode` from `track`'s second
    /// grid slot on flat ground at the slot's height, on full physics when
    /// the mode runs it.
    fn the_240sx(mode: Mode, number: u32) -> Option<(Opponent, Track, Flat)> {
        the_240sx_as(mode, number, Role::default())
    }

    /// [`the_240sx`] in `role`.
    fn the_240sx_as(mode: Mode, number: u32, role: Role) -> Option<(Opponent, Track, Flat)> {
        the_240sx_with(mode, number, role, 0)
    }

    /// A record with the nitrous package of `tier` (0 none, 1 Street, 2 Pro,
    /// 3 Extreme) fitted, as the player's page leaves it
    /// (`car_upgrades::upgrade_record`).
    fn with_nitrous(globalb: &[u8], record: &mut [u8], tier: usize) {
        let shop = crate::car_upgrades::Shop::parse(globalb).expect("the shop");
        let mut levels = crate::car_upgrades::Levels::default();
        levels.set(crate::car_upgrades::Category::Nitrous, tier);
        crate::car_upgrades::upgrade_record(record, &shop.fit(&levels));
    }

    /// [`the_240sx_as`] with a nitrous package of `tier` in its record.
    fn the_240sx_with(
        mode: Mode,
        number: u32,
        role: Role,
        tier: usize,
    ) -> Option<(Opponent, Track, Flat)> {
        let (globalb, file, track) = track_files(number)?;
        assert!(track.grid.len() >= 2, "{}", track.grid.len());
        let grid = track.grid[1];
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let at = crate::car_suspension::find_record(&globalb, "240SX").unwrap();
        let mut record = globalb[at..at + crate::car_suspension::RECORD_STRIDE].to_vec();
        if tier > 0 {
            with_nitrous(&globalb, &mut record, tier);
        }
        // A drift's car as the race builds it (N76 P01).
        let config = if mode == Mode::Drift {
            drift_raced(&globalb, &mut record).expect("the raced record")
        } else {
            vita_vehicle::tests::canon_config()
        };
        let ground = Flat(grid.0[2]);
        let opponent = Opponent::new(
            &globalb,
            &record,
            3,
            "240SX",
            mode,
            Arc::new(file),
            grid,
            [0.85, 2.2],
            &normalisers,
            Some((config, 0.0)),
            0x1234_5678,
            role,
            &ground,
        )
        .expect("the opponent");
        Some((opponent, track, ground))
    }

    /// The canon 240SX as a drift race builds it (item 180, N76 P01): its
    /// record with the mode's changes (`0x5B4DC0`,
    /// `car_upgrades::upgraded_bundle`: the rear's share 0.85, the inertia
    /// recomputed, no nitrous), and the full car's model on that record as
    /// the live loader takes it (`main.rs`'s `car_vehicle_config`): the
    /// driveline and the chassis's lanes out of it, the grip base whole
    /// (`vita_vehicle::grip_base`) and the drift's own physics (`0x5AC260`)
    /// for an AI entrant (descriptor 2) at a test run's difficulty, 0. The
    /// suspension stays the canon fixture's. Until N76 the drift tests drove
    /// `canon_config`, a free-roam car with no drift physics.
    fn drift_raced(globalb: &[u8], record: &mut Vec<u8>) -> Option<VehicleConfig> {
        let shop = crate::car_upgrades::Shop::parse(globalb)?;
        let fitted = shop
            .fit(&crate::car_upgrades::Levels::default())
            .with_race(Some(Mode::Drift));
        let bundle = crate::car_upgrades::upgraded_bundle(globalb, "240SX", &fitted)?;
        let at = crate::car_suspension::find_record(&bundle, "240SX")?;
        *record = bundle[at..at + crate::car_suspension::RECORD_STRIDE].to_vec();
        let spec = crate::car_driveline::spec_from_record(record, 0)?;
        let share = spec.rear_bias;
        let mut config = vita_vehicle::tests::canon_config();
        config.rear_drive = share;
        config.driveline = Some(spec);
        if let Some(chassis) = crate::car_tyre::Chassis::find(&bundle, "240SX") {
            config.chassis = Some(chassis);
        }
        let tyres = crate::car_suspension::find_tyres(&bundle, "240SX")?;
        let base = vita_vehicle::grip_base(true);
        config.grip = [tyres[0].grip * base, tyres[1].grip * base];
        config.sliding_grip = [tyres[0].sliding_grip * base, tyres[1].sliding_grip * base];
        config.drift = Some(crate::car_tyre::DriftPhysics::new(share, 0).entrant(2, 0));
        Some(config)
    }

    /// An ordinary racer with its full-physics model (`0x42C0C0`, N57b B04):
    /// on full physics through the countdown and the race's first five
    /// seconds (`K+0x734`), then, all four wheels down, the race's own
    /// mover, the mellow one; a contact with the player (`0x402450`'s five
    /// seconds) puts it back on full physics until its timer runs out.
    #[test]
    fn a_racer_takes_full_physics_while_its_timer_runs() {
        let Some((globalb, file, track)) = track_files(4705) else {
            return;
        };
        let grid = track.grid[1];
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let at = crate::car_suspension::find_record(&globalb, "240SX").unwrap();
        let record = globalb[at..at + crate::car_suspension::RECORD_STRIDE].to_vec();
        let ground = crate::ai_racer::route_surface::RouteSurface::of(&file);
        let mut opponent = Opponent::new(
            &globalb,
            &record,
            3,
            "240SX",
            Mode::Circuit,
            Arc::new(file),
            grid,
            [0.85, 2.2],
            &normalisers,
            Some((vita_vehicle::tests::canon_config(), 0.0)),
            0x1234_5678,
            Role::default(),
            &ground,
        )
        .expect("the opponent");
        assert_eq!(opponent.mover(), 3, "placed on the race's own mover");
        // Its race over (`0x607122..0x607141`): the flag and a 2 s ghost,
        // carried to its Other; a reset clears both (`0x5F6D50`).
        {
            let mut over = opponent.clone();
            over.end_race(10_000);
            assert!(over.race_over);
            assert!(over.ghost.running(17_999) && !over.ghost.running(18_000));
            assert!(over.as_other(17_000).race_over);
            over.reset(&ground);
            assert!(!over.race_over && !over.ghost.running(10_001));
        }
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        assert_eq!(opponent.mover(), 1, "the countdown's full physics");
        // Held at 20,000 ticks before the go, then counted down by the
        // frame's own 1/60 s (66 ticks).
        assert_eq!(opponent.racer.contact_timer, 20_000 - 66);
        let mut handed = None;
        for frame in 0..(60 * 8) {
            let t = frame as f32 * dt;
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            if handed.is_none() && opponent.mover() == 3 {
                handed = Some(t);
            }
        }
        let handed = handed.expect("back on the mellow mover");
        assert!((4.9..6.5).contains(&handed), "{handed}");
        // A contact with the player.
        opponent.racer.contact_timer = 20_000;
        opponent.frame(dt, 11.0, 4, -8.0, &ground);
        assert_eq!(opponent.mover(), 1);
        for frame in 0..(60 * 7) {
            let t = 11.0 + frame as f32 * dt;
            opponent.frame(dt, t, 4, 3.0 - t, &ground);
        }
        assert_eq!(opponent.mover(), 3);
        assert!(opponent.speed() > 10.0, "{}", opponent.speed());
    }

    /// A drag's racer through a race intro (item 157, I4): its full car made
    /// a mellow body for the scene's mover, held on its slot by the mover for
    /// two seconds, then full physics again at the release, where it stood,
    /// at rest, and its countdown's frames leave it there.
    #[test]
    fn a_drag_racer_goes_through_an_intro() {
        let Some((mut opponent, _track, ground)) = the_240sx(Mode::Drag, 4709) else {
            return;
        };
        let before = opponent.pose();
        let heading = before.axes[0][1].atan2(before.axes[0][0]);
        let yaw = (heading / std::f32::consts::TAU * 65_536.0).round() as i64 as u16;
        let rating = opponent.rating();
        let centre = opponent.position();
        let body = opponent.intro_body(&ground).expect("a mellow body");
        let xy = [body.rigid.position[0], body.rigid.position[1]];
        let mut mover = None;
        let dt = 1.0 / 30.0;
        for count in 0..60u32 {
            let body = opponent.intro_body(&ground).unwrap();
            crate::nis_mover::drive(
                &mut mover,
                body,
                rating,
                xy,
                yaw,
                count,
                std::iter::empty(),
                dt,
                &ground,
            );
        }
        assert_eq!(opponent.mover(), 3);
        opponent.end_intro(&ground);
        assert_eq!(opponent.mover(), 1);
        let after = opponent.pose();
        let moved = (after.origin[0] - before.origin[0]).hypot(after.origin[1] - before.origin[1]);
        println!(
            "centre {centre:?}, moved {moved:.3} m, speed {:.3}",
            opponent.speed()
        );
        assert!(moved < 0.3, "{moved}");
        assert!(opponent.speed().abs() < 0.5, "{}", opponent.speed());
        for frame in 0..60 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        let held = opponent.pose();
        let drift = (held.origin[0] - before.origin[0]).hypot(held.origin[1] - before.origin[1]);
        assert!(drift < 0.5, "{drift}");
    }

    /// On a race route (`0x88F2BE`) the drift's alternative driver still
    /// takes the track round: the route's direction in place of its travel's
    /// changes none of its running on the drift track (4708), where it keeps
    /// to the road for the 40 seconds.
    #[test]
    fn an_opponent_drifts_on_a_race_route() {
        let role = Role {
            route: true,
            ..Role::default()
        };
        let Some((mut opponent, _track, ground)) = the_240sx_as(Mode::Drift, 4708, role) else {
            return;
        };
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        let mut travelled = 0.0f32;
        let mut nodes = Vec::new();
        for frame in 0..(60 * 40) {
            let before = opponent.position();
            let t = frame as f32 * dt;
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            let p = opponent.position();
            travelled += (p[0] - before[0]).hypot(p[1] - before[1]);
            if let Some(node) = opponent.racer.route.node {
                if nodes.last() != Some(&node) {
                    nodes.push(node);
                }
            }
        }
        println!("{travelled:.0} m in 40 s through {} nodes", nodes.len());
        assert!(travelled > 350.0, "{travelled}");
        assert!(nodes.len() >= 10, "{}", nodes.len());
    }

    /// The speedway's (4705) second grid slot, the picked car on flat ground
    /// at the grid's height, on the mellow mover: held through a
    /// three-second countdown, then round the track node to node.
    #[test]
    fn an_opponent_races_the_speedway() {
        let Some((globalb, file, track)) = track_files(4705) else {
            return;
        };
        let grid = track.grid[1];
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let exists = |name: &str| game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some();
        let (model, name) = pick(&globalb, 3, 0x1234_5678, &exists).unwrap();
        let at = crate::car_suspension::find_record(&globalb, &name).unwrap();
        let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
        // The route's own heights under the car (item 180: the racer's
        // locator weighs a height ten times a metre across).
        let ground = crate::ai_racer::route_surface::RouteSurface::of(&file);
        let mut opponent = Opponent::new(
            &globalb,
            record,
            model,
            &name,
            Mode::Circuit,
            Arc::new(file),
            grid,
            [0.9, 2.2],
            &normalisers,
            None,
            0x1234_5678,
            Role::default(),
            &ground,
        )
        .expect("the opponent");
        assert_eq!(opponent.mover(), 3);
        let start = opponent.position();
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        let held = opponent.position();
        let crept = (held[0] - start[0]).hypot(held[1] - start[1]);
        println!("{name}: crept {crept:.2} m in the countdown");
        assert!(crept < 0.5, "{crept}");
        let mut travelled = 0.0f32;
        let mut top = 0.0f32;
        let mut nodes = Vec::new();
        for frame in 0..(60 * 30) {
            let before = opponent.position();
            let t = frame as f32 * dt;
            // A human beside it, as a race has, so it keeps the mellow
            // mover past the race's 30 s (`0x402180`).
            opponent.humans = vec![before];
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            let p = opponent.position();
            travelled += (p[0] - before[0]).hypot(p[1] - before[1]);
            top = top.max(opponent.speed());
            if let Some(node) = opponent.racer.route.node {
                if nodes.last() != Some(&node) {
                    nodes.push(node);
                }
            }
        }
        let pose = opponent.pose();
        println!(
            "{name}: {travelled:.0} m in 30 s, top {top:.1} m/s, origin {:?}",
            pose.origin
        );
        // The Peugeot 206 the seed picks, stock: 901 m, 42 m/s at most, on
        // its route's own heights.
        assert!(travelled > 500.0, "{travelled}");
        assert!(top > 20.0, "{top}");
        assert!(nodes.len() >= 20, "{}", nodes.len());
        // The body's up stays up on flat ground.
        assert!(pose.axes[2][2] > 0.95, "{:?}", pose.axes);
        // Its wheels for the marks and the smoke (item 181): down on the
        // ground, the rears' axles across the body, their contacts' speed
        // across them the mover's slip.
        let traces = opponent.wheel_traces().expect("the mellow mover's wheels");
        let forward = pose.axes[0];
        for (k, trace) in traces.iter().enumerate() {
            assert!(trace.down, "{k}");
            let floor = ground.under(trace.contact).map_or(f32::NAN, |(z, _)| z);
            assert!(
                (trace.contact[2] - floor).abs() < 0.1,
                "{k} {:?} over {floor}",
                trace.contact
            );
            if trace.rear {
                let along = trace.axle[0] * forward[0] + trace.axle[1] * forward[1];
                assert!(along.abs() < 0.05, "{k} {along}");
                // The contact's speed across the wheel is the mover's own
                // slip across (`+0x94`), which the smoke reads.
                let across = trace.velocity[0] * trace.axle[0] + trace.velocity[1] * trace.axle[1];
                assert!((across - trace.side).abs() < 0.25, "{k} {across} {trace:?}");
            }
        }
        // Its wheels' spin is the rate its roll turns at (the spinners'
        // `w`, `0x5ECAC0`), a frame on (after the traces, which are the
        // pose's frame).
        let rolled = opponent.roll;
        opponent.frame(dt, 33.0, 4, -30.0, &ground);
        for k in 0..4 {
            let spin = opponent.wheel_spin(k);
            assert!(spin > 10.0, "{k} {spin}");
            let turned = (opponent.roll[k] - rolled[k]).rem_euclid(std::f32::consts::TAU);
            assert!((turned - spin * dt).abs() < 1e-4, "{k} {turned} {spin}");
        }
        // A reset puts it back on its slot.
        opponent.reset(&ground);
        let back = opponent.position();
        assert!((back[0] - start[0]).hypot(back[1] - start[1]) < 0.01);
    }

    /// The belt's available acceleration reads the speed over the catch-up's
    /// scale (`0x4038D0`'s `speed / car+0x468`, N57b B18): at twice the
    /// scale, twice the speed answers as the speed did at 1.
    #[test]
    fn the_belts_acceleration_reads_the_catchups_scale() {
        let Some((opponent, _, _)) = the_240sx(Mode::Circuit, 4705) else {
            return;
        };
        let (drive, spec) = (&opponent.drive, &opponent.spec);
        let up = [0.6, 0.0, 0.1];
        let at =
            |scale: f32, speed: f32| available_acceleration(drive, spec, 0.0, scale, speed, up);
        assert_eq!(at(2.0, 40.0), at(1.0, 20.0));
        assert!(at(1.25, 40.0) > at(1.0, 40.0));
    }

    /// The belt mover's round trip: a racer on the speedway's mellow mover
    /// loses the ground under it and goes onto the belt (`0x5F6CD0`,
    /// `0x5F46A0`), which carries it along its planned path; the ground
    /// back, it returns to the mellow mover at the belt's speed
    /// (`0x59EB90`) and races on.
    #[test]
    fn an_opponent_takes_the_belt_where_the_ground_is_gone() {
        let Some((globalb, file, track)) = track_files(4705) else {
            return;
        };
        let grid = track.grid[1];
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let exists = |name: &str| game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some();
        let (model, name) = pick(&globalb, 3, 0x1234_5678, &exists).unwrap();
        let at = crate::car_suspension::find_record(&globalb, &name).unwrap();
        let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
        let ground = Flat(grid.0[2]);
        let mut opponent = Opponent::new(
            &globalb,
            record,
            model,
            &name,
            Mode::Circuit,
            Arc::new(file),
            grid,
            [0.9, 2.2],
            &normalisers,
            None,
            0x1234_5678,
            Role::default(),
            &ground,
        )
        .expect("the opponent");
        struct Void;
        impl Ground for Void {
            fn under(&self, _point: [f32; 3]) -> Option<(f32, [f32; 3])> {
                None
            }
        }
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        fn run(
            opponent: &mut Opponent,
            t: &mut f32,
            seconds: f32,
            world: &dyn Ground,
        ) -> (f32, Vec<u8>) {
            let dt = 1.0 / 60.0;
            let mut travelled = 0.0f32;
            let mut movers = Vec::new();
            for _ in 0..(seconds / dt) as usize {
                let before = opponent.position();
                opponent.frame(dt, *t, 4, 3.0 - *t, world);
                *t += dt;
                let p = opponent.position();
                travelled += (p[0] - before[0]).hypot(p[1] - before[1]);
                if movers.last() != Some(&opponent.mover()) {
                    movers.push(opponent.mover());
                }
            }
            (travelled, movers)
        }
        let mut t = 3.0f32;
        let (on_ground, movers) = run(&mut opponent, &mut t, 10.0, &ground);
        assert_eq!(movers, [3]);
        let speed_before = opponent.speed();
        let (on_belt, movers) = run(&mut opponent, &mut t, 5.0, &Void);
        assert_eq!(movers, [4], "the belt from the first frame without ground");
        assert!(!opponent.resident);
        // The ground back: the car is only marked in the world (`0x4022D0`);
        // its next full planning takes it back to the race's own mover
        // (`0x42B28C`), within a planning's cycle.
        let mut belt_speed = opponent.speed();
        let mut frames = 0;
        while opponent.mover() == 4 && frames < 30 {
            belt_speed = opponent.speed();
            opponent.frame(dt, t, 4, 3.0 - t, &ground);
            t += dt;
            frames += 1;
        }
        assert_eq!(opponent.mover(), 3, "back on the mellow mover");
        assert!(opponent.resident);
        let handed = opponent.speed();
        let (after, movers) = run(&mut opponent, &mut t, 10.0, &ground);
        assert_eq!(movers, [3]);
        println!(
            "{name}: {on_ground:.0} m on the ground (leaving at {speed_before:.1} m/s), \
             {on_belt:.0} m on the belt (leaving at {belt_speed:.1} m/s, handed {handed:.1}), \
             {after:.0} m after"
        );
        assert!(on_belt > 50.0, "{on_belt}");
        assert!(
            (handed - belt_speed).abs() < 3.0,
            "{handed} against {belt_speed}"
        );
        assert!(after > 150.0, "{after}");
        // The body's up stays up on flat ground after the hand-back.
        assert!(opponent.pose().axes[2][2] > 0.95);
        opponent.reset(&ground);
        assert!(opponent.resident && opponent.mover() == 3);
    }

    /// The full planning's mover (item 199, `0x42B259..0x42B2B5`,
    /// `0x402180`): on loaded ground, a racer with a human beside it keeps
    /// the mellow mover past the race's 30 s; the human 300 m off, its next
    /// full planning puts it on the belt, the ground still loaded; the
    /// human beside it again, the next takes it back to the mellow mover.
    /// A free roam racer placed at its route point's 100 m/s, 250 m or more
    /// on from the player, rides the belt from its first full planning
    /// whose car has a wheel down.
    #[test]
    fn a_racer_far_from_every_human_rides_the_belt_on_loaded_ground() {
        let Some((globalb, file, track)) = track_files(4705) else {
            return;
        };
        let grid = track.grid[1];
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let exists = |name: &str| game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some();
        let (model, name) = pick(&globalb, 3, 0x1234_5678, &exists).unwrap();
        let at = crate::car_suspension::find_record(&globalb, &name).unwrap();
        let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
        let ground = Flat(grid.0[2]);
        let mut opponent = Opponent::new(
            &globalb,
            record,
            model,
            &name,
            Mode::Circuit,
            Arc::new(file),
            grid,
            [0.9, 2.2],
            &normalisers,
            None,
            0x1234_5678,
            Role::default(),
            &ground,
        )
        .expect("the opponent");
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        let mut t = 3.0f32;
        let step = |opponent: &mut Opponent, t: &mut f32, away: f32| {
            let p = opponent.position();
            opponent.humans = vec![[p[0] + away, p[1], p[2]]];
            opponent.frame(dt, *t, 4, 3.0 - *t, &ground);
            *t += dt;
        };
        // Beside a human past the race's 30 s, until it is under way.
        let mut movers = vec![opponent.mover()];
        for _ in 0..(57 * 60) {
            step(&mut opponent, &mut t, 0.0);
            if movers.last() != Some(&opponent.mover()) {
                movers.push(opponent.mover());
            }
            if t > 31.0 && opponent.speed() > 10.0 {
                break;
            }
        }
        assert_eq!(movers, [3], "the mellow mover beside a human");
        assert!(opponent.speed() > 10.0, "{}", opponent.speed());
        let mut frames = 0;
        while opponent.mover() != 4 && frames < 30 {
            step(&mut opponent, &mut t, 300.0);
            frames += 1;
        }
        assert_eq!(opponent.mover(), 4, "the belt 300 m from the human");
        assert!(opponent.resident, "on loaded ground");
        // It stays on the belt while the human is far.
        for _ in 0..60 {
            step(&mut opponent, &mut t, 300.0);
            assert_eq!(opponent.mover(), 4);
        }
        let mut frames = 0;
        while opponent.mover() != 3 && frames < 30 {
            step(&mut opponent, &mut t, 0.0);
            frames += 1;
        }
        assert_eq!(opponent.mover(), 3, "the mellow mover beside the human");

        // Placed as free roam's spawn places it: at 100 m/s, the player
        // 300 m off. Its first full planning (no action yet) finds no wheel
        // down on the new body; its next has one, and puts it on the belt.
        let forward = opponent.pose().axes[0];
        let place = opponent.position();
        opponent.place_at((place, forward[1].atan2(forward[0])), 100.0, &ground);
        assert_eq!(opponent.mover(), 3);
        let mut frames = 0;
        while opponent.mover() != 4 && frames < 30 {
            step(&mut opponent, &mut t, 300.0);
            frames += 1;
        }
        assert_eq!(opponent.mover(), 4, "the spawned racer on the belt");
        assert!(opponent.speed() > 50.0, "{}", opponent.speed());
    }

    /// The drag strip (4709) on full physics, the canon 240SX from the
    /// second slot: its start delay drawn from skill 5's row (-2.9 to
    /// -1.8 s), held on the line through the countdown, revving for its
    /// last seconds, then down its lane to the finish line.
    #[test]
    fn an_opponent_runs_the_drag_strip() {
        let Some((mut opponent, track, ground)) = the_240sx(Mode::Drag, 4709) else {
            return;
        };
        assert_eq!(opponent.mover(), 1);
        let start = opponent.position();
        let finish = track.finish.expect("the drag's finish line");
        let dt = 1.0 / 60.0;
        let mut revved = 0.0f32;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
            revved = revved.max(opponent.rpm());
        }
        let held = opponent.position();
        let crept = (held[0] - start[0]).hypot(held[1] - start[1]);
        println!(
            "delay {:.2} s, crept {crept:.2} m, revved to {revved:.0} rpm, lane {}",
            opponent.racer.delay, opponent.racer.request.lane
        );
        assert!(
            opponent.racer.delay < -1.79 && opponent.racer.delay > -2.91,
            "{}",
            opponent.racer.delay
        );
        assert!(crept < 0.5, "{crept}");
        assert!(revved > 3000.0, "{revved}");
        let mut crossed = None;
        let mut outside = f64::MIN;
        let (mut lowest, mut highest) = (f64::MAX, f64::MIN);
        // The full car's wheels' rolled angles (`Wheel+0x24`'s integral).
        let rotation = |opponent: &Opponent| -> [f32; 4] {
            let Body::Full(car) = &opponent.body else {
                panic!("the full car");
            };
            std::array::from_fn(|k| car.state.wheels[k].rotation)
        };
        for frame in 0..(60 * 25) {
            let before = opponent.position();
            let rolled = rotation(&opponent);
            let t = frame as f32 * dt;
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            if frame == 60 * 10 {
                // Its wheels' spin is the full car's own wheels' angular
                // speed (the spinners' `w`, `CarState+0x2F0`, `0x5ECAC0`):
                // the rate its drawn roll turns at over the frame, its
                // sub-steps' share under 0.1% at 36 m/s.
                let (turned, Body::Full(car)) = (rotation(&opponent), &opponent.body) else {
                    panic!("the full car");
                };
                for k in 0..4 {
                    let spin = opponent.wheel_spin(k);
                    assert_eq!(spin, car.state.wheels[k].angular_speed, "{k}");
                    let by = (turned[k] - rolled[k] + std::f32::consts::PI)
                        .rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI;
                    println!(
                        "wheel {k}: {spin:.3} rad/s, turned {by:.5} rad against {:.5}",
                        spin * dt
                    );
                    assert!(spin > 10.0, "{k} {spin}");
                    assert!(
                        (by - spin * dt).abs() < 0.002 * spin * dt,
                        "{k} {by} {spin}"
                    );
                }
            }
            let p = opponent.position();
            let (out, across) = road(opponent.network(), [p[0], p[1]]);
            if crossed.is_none() {
                outside = outside.max(out);
            }
            if t > 2.0 && t < 14.0 {
                lowest = lowest.min(across);
                highest = highest.max(across);
            }
            if crossed.is_none()
                && finish.crossing([before[0], before[1]], [p[0], p[1]]) == Some(true)
            {
                crossed = Some(t);
            }
            if frame % 120 == 0 {
                println!(
                    "{t:>4.1} s: {:>5.1} m/s gear {} rpm {:.0} across {across:.2} m, outside {out:.2} m, progress {:.2}, node {:?} heading {:.3}",
                    opponent.speed(),
                    opponent.gear(),
                    opponent.rpm(),
                    strip_progress(&track, [p[0], p[1]]),
                    opponent.racer.route.node,
                    opponent.pose().axes[0][1].atan2(opponent.pose().axes[0][0]),
                );
            }
        }
        println!(
            "finish at {crossed:?} s, across {lowest:.2} to {highest:.2} m, outside {outside:.2} m, lane {}",
            opponent.racer.request.lane
        );
        // On the strip to the finish, in 18.6 s at 47 m/s; in its lane (4)
        // down the straight, 1.7 m right of the road's centre within a
        // quarter metre. The strip's bend at 15 s it cuts by 5 m at 45 m/s:
        // the ground here is flat, with no walls.
        assert!(crossed.is_some_and(|t| t < 20.0), "{crossed:?}");
        assert!(outside < 0.0, "{outside}");
        assert!(highest - lowest < 0.5, "{lowest} {highest}");
        assert!((2..=5).contains(&opponent.racer.request.lane));
    }

    /// One run down the drag strip: the finish line's time, the top speed,
    /// and the nitrous's events (the clock, whether it began, the gear and
    /// the fill it did so at).
    fn run_the_strip(
        tier: usize,
    ) -> Option<(Option<f32>, f32, Vec<(f32, ai_nitrous::Event, i32)>)> {
        let (mut opponent, track, ground) =
            the_240sx_with(Mode::Drag, 4709, Role::default(), tier)?;
        // A race's racer (its participant, `0x416F70`).
        opponent.standing.race_type = 1;
        let finish = track.finish.expect("the drag's finish line");
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
            assert_eq!(opponent.nitrous_event, None, "nothing in the countdown");
        }
        let (mut crossed, mut top, mut events) = (None, 0.0f32, Vec::new());
        for frame in 0..(60 * 25) {
            let before = opponent.position();
            let t = frame as f32 * dt;
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            let p = opponent.position();
            top = top.max(opponent.speed());
            if let Some(event) = opponent.nitrous_event {
                events.push((t, event, opponent.nitrous_gear()));
            }
            if crossed.is_none()
                && finish.crossing([before[0], before[1]], [p[0], p[1]]) == Some(true)
            {
                crossed = Some(t);
            }
        }
        Some((crossed, top, events))
    }

    /// The start line's backfire on a racer (`S13_LOOKS_SOUNDS.md` 5,
    /// `0x5F5F4F..0x5F602D`): the drag's full-physics 240SX holds neutral
    /// with the gas full through the countdown (stage 3: gas 1, selector
    /// 1), so with a Pro turbo (level 2) its revs pop the flame once as they
    /// pass three quarters of the span (4,650 of idle 800 to limiter 7,000,
    /// at 0.75 s) and stay over it on the limiter; with a Street one (1)
    /// never.
    #[test]
    fn a_drag_racers_countdown_pops_a_pro_turbo_once() {
        let pops = |turbo_level: f32| -> Option<(usize, f32)> {
            let (mut opponent, _track, ground) = the_240sx(Mode::Drag, 4709)?;
            assert_eq!(opponent.mover(), 1);
            let mut backfire = crate::car_nitrous::Backfire::default();
            let (mut pops, mut top, mut first_neutral) = (0, 0.0f32, None);
            let dt = 1.0 / 60.0;
            for frame in 0..180 {
                let t = frame as f32 * dt;
                opponent.frame(dt, t, 3, 3.0 - t, &ground);
                let (neutral, rpm, idle, limiter) =
                    opponent.backfire_reading().expect("the full car's");
                // Placed in first, the hold's neutral once its change ends.
                if neutral && first_neutral.is_none() {
                    first_neutral = Some(t);
                }
                assert!(neutral || first_neutral.is_none(), "neutral at {t:.2} s");
                top = top.max(rpm);
                if let Some(intensity) = backfire.step(neutral, turbo_level, rpm, idle, limiter) {
                    println!(
                        "level {turbo_level}: a pop at {t:.2} s, {rpm:.0} rpm (idle {idle:.0}, limiter {limiter:.0}), intensity {intensity:.3}"
                    );
                    assert!((intensity - turbo_level * 0.285_714_3).abs() < 1e-5);
                    pops += 1;
                }
            }
            assert_eq!(opponent.gas, 1.0, "the countdown's full gas");
            let first_neutral = first_neutral.expect("neutral in the countdown");
            println!("neutral from {first_neutral:.2} s");
            assert!(first_neutral < 0.5, "{first_neutral}");
            Some((pops, top))
        };
        let Some((pro, top)) = pops(2.0) else {
            return;
        };
        println!("revved to {top:.0} rpm");
        assert_eq!(pro, 1);
        assert_eq!(pops(1.0).map(|(pops, _)| pops), Some(0));
    }

    /// A gear change's flame on the racers (`0x5EBE00`), each read once a
    /// frame as `main.rs` reads it. The drag's full-physics 240SX: nothing in
    /// the countdown, the go's first as its gear changes, then each change up
    /// as its clutch comes in. The circuit's, once off the line and on the
    /// mellow mover: a change up whose revs fall back under its change down
    /// hunts within a few frames (the original's automatic, `0x5AB190`), and
    /// the half second keeps that to one flame, at 60 frames a second and at
    /// 30.
    #[test]
    fn a_racers_gear_changes_pop_as_the_originals() {
        // When, the gear, and whether on full physics.
        type Seen = Vec<(f32, i32, bool)>;
        let run = |mode: Mode, number: u32, dt: f32, seconds: f32| -> Option<(Seen, Seen)> {
            let (mut opponent, _track, ground) = the_240sx(mode, number)?;
            opponent.standing.race_type = 1;
            let mut backfire = crate::car_nitrous::Backfire::default();
            let (mut gears, mut pops) = (Vec::new(), Vec::new());
            let mut gear = opponent.change_reading().gear;
            for frame in 0..((3.0 + seconds) / dt) as usize {
                let t = frame as f32 * dt;
                let stage = if t < 3.0 { 3 } else { 4 };
                opponent.frame(dt, t, stage, 3.0 - t, &ground);
                let reading = opponent.change_reading();
                if reading.gear != gear {
                    gear = reading.gear;
                    gears.push((t, gear, reading.clutch.is_some()));
                }
                if backfire.change(reading, 2.0, dt).is_some() {
                    pops.push((t, gear, reading.clutch.is_some()));
                }
            }
            Some((gears, pops))
        };
        let Some((gears, pops)) = run(Mode::Drag, 4709, 1.0 / 60.0, 12.0) else {
            return;
        };
        println!("the drag's gears {gears:?}\n  pops {pops:?}");
        assert!(pops.iter().all(|pop| pop.0 >= 3.0), "{pops:?}");
        let ups: Seen = gears.into_iter().filter(|g| g.0 >= 3.0).collect();
        assert_eq!(ups.first().map(|up| up.1), Some(2));
        assert_eq!(pops.first(), ups.first(), "first at its gear");
        assert_eq!(pops.len(), ups.len(), "{ups:?} {pops:?}");
        for (up, pop) in ups.iter().zip(&pops).skip(1) {
            assert_eq!(up.1, pop.1);
            assert!(pop.0 > up.0 && pop.0 < up.0 + 1.0, "{up:?} {pop:?}");
        }
        for dt in [1.0 / 60.0, 1.0 / 30.0] {
            let (gears, pops) = run(Mode::Circuit, 4705, dt, 20.0).expect("the same files");
            println!("the circuit's at {dt:.4}: gears {gears:?}\n  pops {pops:?}");
            // On the mellow mover, exactly the changes more than half a
            // second after the car's last, whichever mover made that one.
            let want: Seen = gears
                .windows(2)
                .filter(|pair| !pair[1].2 && pair[1].0 - pair[0].0 > 0.5 + 0.5 * dt)
                .map(|pair| pair[1])
                .collect();
            let mellow: Seen = pops.into_iter().filter(|pop| !pop.2).collect();
            assert!(!mellow.is_empty());
            assert_eq!(mellow, want);
            let hunted = gears.iter().filter(|change| !change.2).count();
            assert!(hunted > want.len() || dt > 0.02, "{gears:?}");
        }
    }

    /// The nitrous on the strip (item 89): a stock 240SX has no bottle and
    /// fires nothing; with a Pro package it fires in a drag on eligibility
    /// alone, from the skill's least gear, and gets to the line sooner.
    #[test]
    fn an_opponent_fires_its_nitrous_on_the_strip() {
        let Some((stock_time, stock_top, stock_events)) = run_the_strip(0) else {
            return;
        };
        let (time, top, events) = run_the_strip(2).expect("the same files");
        println!("stock {stock_time:?} s, top {stock_top:.1}; Pro {time:?} s, top {top:.1}");
        for (t, event, gear) in &events {
            println!("  {t:.2} s: {event:?} in gear {gear}");
        }
        assert!(stock_events.is_empty(), "{stock_events:?}");
        assert!(
            events
                .iter()
                .any(|(_, event, _)| *event == ai_nitrous::Event::Started),
            "{events:?}"
        );
        // Skill 5's drag gate: the fourth gear (5), never lower.
        for (_, event, gear) in &events {
            if *event == ai_nitrous::Event::Started {
                assert!(*gear >= 5, "{events:?}");
            }
        }
        let (stock, boosted) = (
            stock_time.expect("stock finish"),
            time.expect("boosted finish"),
        );
        assert!(boosted < stock, "{boosted} against {stock}");
        assert!(top > stock_top, "{top} against {stock_top}");
    }

    /// The speedway (4705) for 30 s on the mellow mover with a nitrous
    /// package of `tier` in the picked car's record: the metres made, the top
    /// speed, the highest boost level the mover ran at and the nitrous's
    /// events (the clock, what, the gear).
    #[allow(clippy::type_complexity)]
    fn run_the_speedway(
        tier: usize,
    ) -> Option<(f32, f32, usize, Vec<(f32, ai_nitrous::Event, i32)>)> {
        let (globalb, file, track) = track_files(4705)?;
        let grid = track.grid[1];
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let exists = |name: &str| game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some();
        let (model, name) = pick(&globalb, 3, 0x1234_5678, &exists).unwrap();
        let at = crate::car_suspension::find_record(&globalb, &name).unwrap();
        let mut record = globalb[at..at + crate::car_suspension::RECORD_STRIDE].to_vec();
        if tier > 0 {
            with_nitrous(&globalb, &mut record, tier);
        }
        // The route's own heights under the car (item 180: the racer's
        // locator weighs a height ten times a metre across).
        let ground = crate::ai_racer::route_surface::RouteSurface::of(&file);
        let mut opponent = Opponent::new(
            &globalb,
            &record,
            model,
            &name,
            Mode::Circuit,
            Arc::new(file),
            grid,
            [0.9, 2.2],
            &normalisers,
            None,
            0x1234_5678,
            Role::default(),
            &ground,
        )
        .expect("the opponent");
        // A race's racer (its participant, `0x416F70`).
        opponent.standing.race_type = 1;
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
            assert_eq!(opponent.nitrous_event, None);
        }
        let (mut travelled, mut top, mut level, mut events) = (0.0f32, 0.0f32, 0, Vec::new());
        for frame in 0..(60 * 30) {
            let before = opponent.position();
            let t = frame as f32 * dt;
            // A human beside it, as a race has (`0x402180`).
            opponent.humans = vec![before];
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            let p = opponent.position();
            travelled += (p[0] - before[0]).hypot(p[1] - before[1]);
            top = top.max(opponent.speed());
            if let Body::Mellow(car) = &opponent.body {
                level = level.max(car.wheels.boost_level);
            }
            if let Some(event) = opponent.nitrous_event {
                events.push((t, event, opponent.nitrous_gear()));
            }
        }
        Some((travelled, top, level, events))
    }

    /// The nitrous on the mellow mover (item 89): an ordinary race's policy.
    /// The picked car (a front-driven Peugeot 206) fires from the clock's
    /// sixth second (the cooldown from its zero stamps), the boost level
    /// reaches the mover, and each burst is cut within a few frames: the
    /// boost's torque takes the driven tyres' slip past the traction gate's
    /// 2 m/s (`0x402660`), which starts the cooldown, six seconds, again.
    #[test]
    fn an_opponent_fires_its_nitrous_on_the_speedway() {
        let Some((stock, _, stock_level, stock_events)) = run_the_speedway(0) else {
            return;
        };
        let (travelled, _, level, events) = run_the_speedway(2).expect("the same files");
        println!("stock {stock:.0} m; Pro {travelled:.0} m, level {level}");
        for (t, event, gear) in &events {
            println!("  {t:.2} s: {event:?} in gear {gear}");
        }
        assert!(
            stock_events.is_empty() && stock_level == 0,
            "{stock_events:?}"
        );
        assert!(level >= 1, "{level}");
        let starts: Vec<f32> = events
            .iter()
            .filter(|(_, event, _)| *event == ai_nitrous::Event::Started)
            .map(|(t, ..)| *t)
            .collect();
        assert!(starts.len() >= 2, "{events:?}");
        // 3 s of the race clock's 6 are gone in the countdown here.
        assert!(starts[0] >= 2.99 && starts[0] < 3.5, "{events:?}");
        // Each release is followed by its six seconds, a start only after.
        let mut stopped = None::<f32>;
        for (t, event, _) in &events {
            match event {
                ai_nitrous::Event::Started => {
                    assert!(stopped.is_none_or(|stop| *t - stop > 5.99), "{events:?}");
                }
                ai_nitrous::Event::Stopped => stopped = Some(*t),
            }
        }
        // The Peugeot's bursts carry it on: on its route's heights the Pro
        // run goes 961 m to the stock run's 901.
        assert!(travelled > stock + 20.0, "{travelled} against {stock}");
    }

    /// The drift's car as the race builds it (N76 P01): the 240SX's rear
    /// share cut to 0.85 by the mode (still rear-wheel drive), its
    /// driveline the record's, the grip base whole and the drift's physics
    /// an AI entrant's at a test run's difficulty: the rear-drive row's
    /// -15 kN m a rad/s and the racers' curve.
    #[test]
    fn a_drift_race_builds_its_own_car() {
        let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let at = crate::car_suspension::find_record(&globalb, "240SX").unwrap();
        let mut record = globalb[at..at + crate::car_suspension::RECORD_STRIDE].to_vec();
        let config = drift_raced(&globalb, &mut record).expect("the raced car");
        let spec = config.driveline.as_ref().unwrap();
        assert!((spec.rear_bias - 0.85).abs() < 1e-6, "{}", spec.rear_bias);
        assert!((spec.redline * crate::car_driveline::RAD_S_TO_RPM - 6500.0).abs() < 0.01);
        assert_eq!(spec.gear_ratios[2], 3.321);
        assert!(spec.final_drive_front > 0.0, "the front takes its 15%");
        let drift = config.drift.expect("the drift's physics");
        assert!(drift.racer);
        assert_eq!((drift.layout, drift.damper), (2, -15.0));
        let tyres = crate::car_suspension::find_tyres(&globalb, "240SX").unwrap();
        assert_eq!(config.grip[0], tyres[0].grip, "the grip base whole");
        // No nitrous in a drift (`+0x3B0`).
        assert_eq!(&record[0x3B0..0x3B4], &[0, 0, 0, 0]);
    }

    /// The drift track (4708) on full physics and the alternative driver,
    /// the 240SX as the drift builds it (N76 P01) from the second slot:
    /// held through the countdown, then round the track under the 70 mph
    /// its target allows, sliding.
    #[test]
    fn an_opponent_drifts() {
        let Some((mut opponent, _track, ground)) = the_240sx(Mode::Drift, 4708) else {
            return;
        };
        assert_eq!(opponent.mover(), 1);
        assert!(opponent.alternative.is_some());
        let start = opponent.position();
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        let held = opponent.position();
        let crept = (held[0] - start[0]).hypot(held[1] - start[1]);
        assert!(crept < 0.5, "{crept}");
        let mut travelled = 0.0f32;
        let mut top = 0.0f32;
        let mut nodes = Vec::new();
        let mut handbrake = 0usize;
        let mut slip = 0.0f32;
        for frame in 0..(60 * 40) {
            let before = opponent.position();
            let t = frame as f32 * dt;
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            let p = opponent.position();
            travelled += (p[0] - before[0]).hypot(p[1] - before[1]);
            top = top.max(opponent.speed());
            if opponent.handbrake > 0.0 {
                handbrake += 1;
            }
            if let Body::Full(car) = &opponent.body {
                slip = slip.max(car.state.slip_angle.abs());
            }
            if let Some(node) = opponent.racer.route.node {
                if nodes.last() != Some(&node) {
                    nodes.push(node);
                }
            }
            if frame % 120 == 0 {
                println!(
                    "{t:>4.1} s: {:>5.1} m/s gear {} node {:?} handbrake {:.2} target {:.1} rpm {:.0} at {:?}",
                    opponent.speed(),
                    opponent.gear(),
                    opponent.racer.route.node,
                    opponent.handbrake,
                    opponent.racer.target_speed,
                    opponent.rpm(),
                    [p[0] as i32, p[1] as i32]
                );
            }
        }
        println!(
            "{travelled:.0} m in 40 s, top {top:.1} m/s, {} nodes, handbrake {handbrake} frames, slip {slip:.2} rad",
            nodes.len()
        );
        assert!(travelled > 350.0, "{travelled}");
        assert!(top < crate::ai_alternative::TARGET_LIMIT + 3.0, "{top}");
        assert!(nodes.len() >= 10, "{}", nodes.len());
    }

    /// A drifting racer scores its own driving (item 180, `0x802228`): the
    /// 240SX on the drift track (4708) for 60 s through its own manager at
    /// normal difficulty, the slip angles it holds and what it banks. A
    /// probe of the alternative driver's drifting as much as a check.
    #[test]
    fn a_drifting_opponent_scores_its_driving() {
        let Some((mut opponent, _track, ground)) = the_240sx(Mode::Drift, 4708) else {
            return;
        };
        let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let styles = crate::drift_score::styles(&globalb).expect("the styles");
        let mut drift = crate::drift_score::Drift::racer(&styles, 2, 1).expect("a manager");
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        let (mut fed, mut over_15, mut over_30, mut frames) = (0usize, 0usize, 0usize, 0usize);
        let mut progress = 0.0f32;
        for frame in 0..(60 * 60) {
            let t = frame as f32 * dt;
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            let pose = opponent.pose();
            let heading = pose.axes[0][1].atan2(pose.axes[0][0]);
            let word = ((heading.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU
                * 65536.0) as u32
                & 0xFFFF) as u16;
            let v = opponent.velocity();
            let along = opponent.speed();
            let angle = crate::feng::hud::drift_radians(word, [v[0], v[1]], along);
            progress += 1.0e-4;
            let car = crate::drift_score::Car {
                angle,
                speed: v[0].hypot(v[1]),
                forward: along,
                steering: (steering_radians(opponent.steering_word) / std::f32::consts::FRAC_PI_4)
                    .clamp(-1.0, 1.0),
                wrong_way: false,
                progress,
                off_road: 0,
                top_speed: 60.0,
                wall: false,
            };
            let out = drift.frame(&car, &[], 3.0 + t, dt);
            frames += 1;
            if out.input > 0.0 {
                fed += 1;
            }
            if angle.abs() > 15f32.to_radians() {
                over_15 += 1;
            }
            if angle.abs() > 30f32.to_radians() {
                over_30 += 1;
            }
        }
        drift.finish();
        println!(
            "60 s: {:.0} points, scoring {:.0}% of frames, past 15 degrees {:.0}%, past 30 {:.0}%, x{}",
            drift.total(),
            100.0 * fed as f32 / frames as f32,
            100.0 * over_15 as f32 / frames as f32,
            100.0 * over_30 as f32 / frames as f32,
            drift.multiplier
        );
        assert!(drift.total() > 0.0, "the racer scored nothing");
    }

    /// Row 5's ranges, skill 5's (`0x5B6204`).
    const ROW5: [[f32; 2]; 3] = [[-290.0, 85.0], [0.0, 0.01], [-290.0, 85.0]];
    const PLAIN: [[f32; 2]; 3] = [[-100.0, 0.0]; 3];

    fn ranges_of(opponent: &Opponent) -> [[f32; 2]; 3] {
        let Body::Full(car) = &opponent.body else {
            panic!("the full car");
        };
        car.state.drive_train.ranges
    }

    fn set_heat(opponent: &mut Opponent, heat: f32) {
        let Body::Full(car) = &mut opponent.body else {
            panic!("the full car");
        };
        car.state.engine.as_mut().unwrap().heat = heat;
    }

    /// A drag racer runs the drag's rules (group 47): its skill's ranges,
    /// the heat -1 through the countdown and on from the first stage-4
    /// frame, the change into first at GO rated -1, the change from first
    /// to second rated (not 0: the probe's 0.85; here -1, late, the stock
    /// car's first gear held over the redline while its wheels slip, as
    /// [`the_extreme_240sxs_launch_heats_and_the_stocks_does_not`] records).
    #[test]
    fn a_drag_racer_runs_the_drags_rules() {
        let Some((mut opponent, _, ground)) = the_240sx(Mode::Drag, 4709) else {
            return;
        };
        assert_eq!(ranges_of(&opponent), ROW5);
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
            assert_eq!(opponent.heat(), Some(-1.0), "frame {frame}");
        }
        let mut first_quality = None;
        let mut second = None;
        for frame in 0..(60 * 12) {
            let gear = opponent.shift_reading().0;
            let t = frame as f32 * dt;
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
            assert!(opponent.heat().unwrap() >= 0.0, "frame {frame}");
            let (now, full, quality) = opponent.shift_reading();
            assert!(full);
            if first_quality.is_none() && quality != 0.0 {
                first_quality = Some(quality);
            }
            if second.is_none() && gear == 2 && now == 3 {
                second = Some(quality);
            }
        }
        println!(
            "first {first_quality:?}, second {second:?}, heat peak {:.2}",
            opponent.heat_peak
        );
        assert_eq!(first_quality, Some(-1.0));
        assert!(second.is_some_and(|q| q != 0.0), "{second:?}");
        assert!(!opponent.engine_blown());
    }

    /// The skill's gate is a clamp to 0..9 compared with the skill
    /// (`0x5B61EC..0x5B6202`): 0 takes row 0; -1 and 10 keep the
    /// constructor's ranges.
    #[test]
    fn a_drag_racers_ranges_by_its_skill() {
        for (skill, want) in [
            (0, [[-900.0, 300.0], [0.0, 0.01], [-900.0, 300.0]]),
            (-1, PLAIN),
            (10, PLAIN),
        ] {
            let role = Role {
                skill,
                ..Role::default()
            };
            let Some((opponent, _, _)) = the_240sx_as(Mode::Drag, 4709, role) else {
                return;
            };
            assert_eq!(ranges_of(&opponent), want, "skill {skill}");
        }
    }

    /// A drift's racers are on full physics too, and outside a drag the heat
    /// stays off (`0x5A4BB5`) and the ranges the constructor's.
    #[test]
    fn a_drift_racer_neither_heats_nor_takes_ranges() {
        let Some((mut opponent, _, ground)) = the_240sx(Mode::Drift, 4708) else {
            return;
        };
        let dt = 1.0 / 60.0;
        for frame in 0..600 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 4, -t, &ground);
            if let Some(heat) = opponent.heat() {
                assert_eq!(heat, -1.0, "frame {frame}");
            }
        }
        if matches!(opponent.body, Body::Full(_)) {
            assert_eq!(ranges_of(&opponent), PLAIN);
        }
        assert_eq!(opponent.heat_peak, 0.0);
    }

    /// A reset's note for the runlog (item 180): a racer on the speedway and
    /// one on the drag strip, each asked a reset by a cause once racing,
    /// is put on its road node by the car's update and the note names the
    /// cause, the node it held and where it was before and after.
    #[test]
    fn a_racers_reset_is_noted_with_its_cause() {
        for (mode, track) in [(Mode::Circuit, 4705), (Mode::Drag, 4709)] {
            let Some((mut opponent, _, ground)) = the_240sx(mode, track) else {
                return;
            };
            let dt = 1.0 / 60.0;
            for frame in 0..420 {
                let t = frame as f32 * dt;
                let stage = if t < 3.0 { 3 } else { 4 };
                opponent.frame(dt, t, stage, 3.0 - t, &ground);
                assert_eq!(opponent.reset_note, None, "{mode:?} frame {frame}");
            }
            let node = opponent.racer.route.node;
            assert!(node.is_some(), "{mode:?}");
            opponent
                .racer
                .recovery
                .ask(crate::ai_controller::ResetCause::Rollover);
            opponent.frame(dt, 7.0, 4, -4.0, &ground);
            let note = opponent.reset_note.expect("the reset's note");
            assert!(opponent.was_reset && note.placed, "{mode:?}");
            assert_eq!(note.node, node);
            assert_eq!(note.cause, crate::ai_controller::ResetCause::Rollover);
            assert_eq!(note.to, opponent.position());
            println!("{mode:?}: {}", note.line());
            opponent.frame(dt, 7.0 + dt, 4, -4.0 - dt, &ground);
            assert_eq!(opponent.reset_note, None);
        }
    }

    /// `0x604740` for a racer (`no_ground`): on the speedway with polygons
    /// under it nothing is asked; with none (the world says its place is off
    /// every polygon) the test asks on the next of its frames, 25 past a
    /// multiple of 32, and no other, and its next update puts it on its
    /// road node with the cause noted.
    #[test]
    fn a_racer_off_every_polygon_is_put_on_its_road() {
        let Some((mut opponent, _, ground)) = the_240sx(Mode::Circuit, 4705) else {
            return;
        };
        struct Off<'a>(&'a Flat);
        impl Ground for Off<'_> {
            fn under(&self, point: [f32; 3]) -> Option<(f32, [f32; 3])> {
                self.0.under(point)
            }
            fn off_every_polygon(&self, _at: [f32; 2]) -> bool {
                true
            }
        }
        let dt = 1.0 / 60.0;
        // The world's frames (`0x7FB724`), counted by the caller.
        let mut world = 0i64;
        for frame in 0..420 {
            let t = frame as f32 * dt;
            let stage = if t < 3.0 { 3 } else { 4 };
            world += 1;
            opponent.frame(dt, t, stage, 3.0 - t, &ground);
            assert!(!opponent.no_ground(world, &ground), "frame {frame}");
        }
        let node = opponent.racer.route.node;
        assert!(node.is_some());
        let off = Off(&ground);
        let mut frames = 0;
        loop {
            world += 1;
            let t = 7.0 + frames as f32 * dt;
            opponent.frame(dt, t, 4, 3.0 - t, &ground);
            assert_eq!(opponent.reset_note, None);
            if opponent.no_ground(world, &off) {
                break;
            }
            frames += 1;
            assert!(frames < 32, "asked within 32 frames");
        }
        assert_eq!((world + 7) % 32, 0);
        world += 1;
        opponent.frame(dt, 8.0, 4, -5.0, &ground);
        let note = opponent.reset_note.expect("the reset's note");
        assert!(opponent.was_reset && note.placed);
        assert_eq!(note.cause, crate::ai_controller::ResetCause::NoGround);
        assert_eq!(note.node, node);
        println!("{}", note.line());
        // Not again until the world's next 32nd frame.
        for _ in 0..31 {
            assert!(!opponent.no_ground(world, &off));
            world += 1;
            opponent.frame(dt, 8.0, 4, -5.0, &ground);
        }
        assert!(opponent.no_ground(world, &off));
    }

    /// `0x5ECBA0` for a racer (`no_ground`): on the speedway, its body
    /// touching and four wheels down, the ground the original's query takes
    /// over its centre of gravity by more than 0.25 m asks its reset in the
    /// same update, which puts it on its road with the cause noted; a
    /// quarter metre or less, the body free or a wheel up, nothing.
    #[test]
    fn a_racer_under_the_ground_is_put_on_its_road() {
        let Some((mut opponent, _, ground)) = the_240sx(Mode::Circuit, 4705) else {
            return;
        };
        struct Over<'a>(&'a Flat, f32);
        impl Ground for Over<'_> {
            fn under(&self, point: [f32; 3]) -> Option<(f32, [f32; 3])> {
                self.0.under(point)
            }
            fn original_height(&self, point: [f32; 3]) -> Option<f32> {
                Some(point[2] + self.1)
            }
        }
        let dt = 1.0 / 60.0;
        for frame in 0..420 {
            let t = frame as f32 * dt;
            let stage = if t < 3.0 { 3 } else { 4 };
            opponent.frame(dt, t, stage, 3.0 - t, &ground);
        }
        assert_eq!(opponent.wheels_down(), 4, "on its wheels");
        let cog = opponent.centre_of_gravity().expect("a body");
        let floor = ground.0;
        // The full car's centre some 0.24 m over the road (the model's
        // offset over the ground and the record's centre, `+0x110`).
        assert!(
            cog[2] > floor && cog[2] < floor + 1.0,
            "{cog:?} over {floor}"
        );
        // Where the contact puts it (`PortBody::car_state`).
        if let Body::Full(car) = &opponent.body {
            let port = crate::chassis_contact::PortBody {
                origin: [
                    car.position[0],
                    car.position[1],
                    car.state.z + car.ground_offset,
                ],
                heading: car.state.heading,
                pitch: car.state.pitch,
                roll: car.state.roll,
                yaw_rate: 0.0,
                pitch_rate: 0.0,
                roll_rate: 0.0,
                origin_velocity: [0.0; 3],
                wheels_in_contact: 4,
                previous_contacts: 4,
            };
            let contact = port.car_state(opponent.spec.body.cog).position;
            for axis in 0..3 {
                assert!(
                    (contact[axis] - cog[axis]).abs() < 1e-3,
                    "{contact:?} {cog:?}"
                );
            }
        }
        let node = opponent.racer.route.node;
        let mut t = 7.0;
        for (touching, lift) in [(true, 0.2), (false, 0.5)] {
            opponent.body_touching = touching;
            t += dt;
            opponent.frame(dt, t, 4, 3.0 - t, &Over(&ground, lift));
            assert_eq!(opponent.reset_note, None, "{touching} {lift}");
        }
        opponent.body_touching = true;
        t += dt;
        opponent.frame(dt, t, 4, 3.0 - t, &Over(&ground, 0.5));
        let note = opponent.reset_note.expect("the reset's note");
        assert!(opponent.was_reset && note.placed);
        assert_eq!(note.cause, crate::ai_controller::ResetCause::UnderGround);
        assert_eq!(note.node, node);
        println!("{}", note.line());
    }

    /// A reset builds a new PhysMov (`0x5F52C0`'s mover switch): the heat
    /// -1 and the skill's ranges copied again, the heat on at the next
    /// stage-4 frame. The intro's hand-back (`0x5F6D50`) keeps the ranges
    /// too. `engine_blown` is a heat of exactly 2.
    #[test]
    fn a_drag_racers_reset_and_intro_build_it_again() {
        let Some((mut opponent, _, ground)) = the_240sx(Mode::Drag, 4709) else {
            return;
        };
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            opponent.frame(dt, t, 3, 3.0 - t, &ground);
        }
        for frame in 0..240 {
            let t = frame as f32 * dt;
            opponent.frame(dt, 3.0 + t, 4, -t, &ground);
        }
        set_heat(&mut opponent, 2.0);
        assert!(opponent.engine_blown());
        set_heat(&mut opponent, 1.99);
        assert!(!opponent.engine_blown());
        set_heat(&mut opponent, 0.9);
        assert!(opponent.racer.route.node.is_some());
        opponent.racer.recovery.request = true;
        opponent.frame(dt, 7.0, 4, -4.0, &ground);
        assert!(opponent.was_reset);
        assert_eq!(opponent.heat(), Some(-1.0));
        assert_eq!(ranges_of(&opponent), ROW5);
        opponent.frame(dt, 7.0 + dt, 4, -4.0 - dt, &ground);
        let heat = opponent.heat().unwrap();
        assert!((0.0..0.05).contains(&heat), "{heat}");
        // The intro's hand-back.
        assert!(opponent.intro_body(&ground).is_some());
        opponent.end_intro(&ground);
        assert_eq!(ranges_of(&opponent), ROW5);
        assert_eq!(opponent.heat(), Some(-1.0));
    }

    /// The 240SX with every package Extreme but nitrous, as
    /// `push/g47_probe.rs` builds it: the bundle's record, its driveline at
    /// the fitted gearbox tier, its mass, chassis and tyres on the canon
    /// config.
    fn extreme_240sx(globalb: &[u8]) -> Option<(VehicleConfig, Vec<u8>)> {
        let shop = crate::car_upgrades::Shop::parse(globalb)?;
        let mut levels = crate::car_upgrades::Levels::default();
        for category in crate::car_upgrades::Category::ALL {
            let level = if category == crate::car_upgrades::Category::Nitrous {
                0
            } else {
                3
            };
            levels.set(category, level);
        }
        let fitted = shop.fit(&levels);
        let bundle = crate::car_upgrades::upgraded_bundle(globalb, "240SX", &fitted)?;
        let at = crate::car_suspension::find_record(&bundle, "240SX")?;
        let record = bundle[at..at + crate::car_suspension::RECORD_STRIDE].to_vec();
        let spec = crate::car_driveline::spec_from_record(&record, fitted.gearbox_tier())?;
        let mut config = vita_vehicle::tests::canon_config();
        config.mass = f32::from_le_bytes(record[0x220..0x224].try_into().ok()?) * 1000.0;
        config.rear_drive = spec.rear_bias;
        config.idle_rpm = spec.idle * crate::car_driveline::RAD_S_TO_RPM;
        config.limiter_rpm = spec.limit * crate::car_driveline::RAD_S_TO_RPM;
        config.driveline = Some(spec);
        if let Some(chassis) = crate::car_tyre::Chassis::find(&bundle, "240SX") {
            config.chassis = Some(chassis);
        }
        if let Some(tyres) = crate::car_suspension::find_tyres(&bundle, "240SX") {
            let base = vita_vehicle::grip_base(false);
            config.grip = [tyres[0].grip * base, tyres[1].grip * base];
            config.sliding_grip = [tyres[0].sliding_grip * base, tyres[1].sliding_grip * base];
        }
        Some((config, record))
    }

    /// The finding pinned (group 47's probe): the Extreme 240SX at skill 5
    /// spins its launch on the limiter long enough to heat to about 1.0,
    /// never blown, and finishes 4709 within 16 s (probe 14.67 s, 1.00;
    /// here 14.73 s, 1.00). The stock car's peak was 0.06 in the probe's
    /// tree (29d2301) and is 0.30 here: its first gear runs over the redline
    /// for about half a second before the gearbox takes second (the change
    /// refused while the driven wheels slip, `0x5AAA70`, in the port's tyre
    /// model), so the change rates -1 where the probe's rated 0.85. The
    /// class's window is not the cause (row 3 gives the same 0.30); the
    /// bound is 0.4 for that reason.
    #[test]
    fn the_extreme_240sxs_launch_heats_and_the_stocks_does_not() {
        let Some((globalb, file, track)) = track_files(4709) else {
            return;
        };
        let file = Arc::new(file);
        let grid = track.grid[1];
        let ground = Flat(grid.0[2]);
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let at = crate::car_suspension::find_record(&globalb, "240SX").unwrap();
        let stock = globalb[at..at + crate::car_suspension::RECORD_STRIDE].to_vec();
        let (extreme, extreme_record) = extreme_240sx(&globalb).expect("the Extreme 240SX");
        let finish = track.finish.expect("the drag's finish line");
        for (name, config, record) in [
            ("stock", vita_vehicle::tests::canon_config(), stock),
            ("extreme", extreme, extreme_record),
        ] {
            let mut opponent = Opponent::new(
                &globalb,
                &record,
                3,
                "240SX",
                Mode::Drag,
                file.clone(),
                grid,
                [0.85, 2.2],
                &normalisers,
                Some((config, 0.0)),
                0x1234_5678,
                Role::default(),
                &ground,
            )
            .expect("the opponent");
            let dt = 1.0 / 60.0;
            for frame in 0..180 {
                let t = frame as f32 * dt;
                opponent.frame(dt, t, 3, 3.0 - t, &ground);
            }
            let mut crossed = None;
            for frame in 0..(60 * 20) {
                let before = opponent.position();
                let t = frame as f32 * dt;
                opponent.frame(dt, 3.0 + t, 4, -t, &ground);
                let p = opponent.position();
                if crossed.is_none()
                    && finish.crossing([before[0], before[1]], [p[0], p[1]]) == Some(true)
                {
                    crossed = Some(t);
                }
                assert!(!opponent.engine_blown(), "{name} blown at {t:.2} s");
            }
            println!(
                "{name}: finish {crossed:?} s, heat peak {:.2}",
                opponent.heat_peak
            );
            if name == "stock" {
                // 0.30 until first gear's reaction and a late change's
                // slow clutch (DRAG_SHIFTS A and D), 0.50 since.
                assert!(opponent.heat_peak < 0.6, "{}", opponent.heat_peak);
            } else {
                assert!(crossed.is_some_and(|t| t < 16.0), "{crossed:?}");
                // About 1.0 until the launch grip (`0x5B6300`, 2026-11-30):
                // a rated change's grip spins it less; 0.82 since.
                assert!(
                    (0.7..1.15).contains(&opponent.heat_peak),
                    "{}",
                    opponent.heat_peak
                );
            }
        }
    }
}
