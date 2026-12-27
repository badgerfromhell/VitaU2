//! The player's sweep: the player's car driven by a scripted pad through the
//! original's human driver (`human_pedals`, `0x407A30`; `human_steering`,
//! `0x416BB0`) along every career race's route at a steady pace, on the
//! original's ground out of the shipped cook, its step the runtime's own
//! (`player_physics`, moved out of `main.rs` for this): each wheel's ground
//! by `original_wheel_heights` (`0x59D250` asking `0x5E72E0` in the
//! section's collision), the body's circles against the walls
//! (`resolve_chassis_collision`) with the original's response
//! (`wall_contact`), the body against the ground
//! (`resolve_chassis_ground_contact`), and after each frame the original's
//! resets on the world's frame count (`no_ground`: off every polygon,
//! `0x604740`; under the ground, `0x5ECBA0`) and the port's own recoveries
//! (overturned, depth limit, fall timeout, `main.rs`'s constants).
//!
//! Counted per race: resets by cause, wall hits (a frame's circles meeting a
//! wall after a frame clear of one; the original's polygons apart from the
//! drawn walls the port stands from the world's props, ours), airborne
//! frames (no wheel in contact), sunk frames (the original's polygon over
//! the centre of gravity by more than `no_ground::UNDER`, whatever the
//! body touches), thrown frames (a height change over 15 m/s), stuck
//! intervals (under 2 m/s for 5 s).
//!
//! Each race is driven twice, through the runtime's own filter
//! (`drawn_walls`): with the drawn walls kept (Drawn walls Everyone, the
//! runtime until 2026-12-10), and with the original's polygons alone (Racers
//! only, the player's default since the Author's ruling of 2026-12-10).
//! Each frame also counts the circles' query's candidates at the car (the
//! chassis query's box, `chassis_query_box`) with and without the drawn
//! walls, the CPU's proxy.
//!
//! The harness's own (the report weighs a finding against these):
//! - the pad: the stick toward a point ahead on the race route's line
//!   (`RaceRoute::lines`, one lap of a circuit), the gas and brake holding a
//!   pace (`PLAYER_SWEEP_PACE`, 28 m/s by default) slowed for the bends
//!   ahead; the automatic gearbox in every race, a drag's included (no
//!   lanes, no manual changes), no nitrous, no handbrake;
//! - the car stock (`PLAYER_SWEEP_CAR`, the 240SX by default) with the
//!   race's mode (`Shop::fit_parts`, `with_race`), untuned;
//! - no countdown, racers, traffic or props;
//! - a reset (the original's or the port's) puts the car back on the line
//!   at its place, standing (the original's N38 placement, `0x6009A0`, is
//!   not run); a stuck car is put there too, as a player presses the reset.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive player_sweep -- --ignored --nocapture`
//! (`SWEEP_TRACKS=4014,4101`; `SWEEP_THREADS=n`, 4 by default;
//! `PLAYER_SWEEP_PACE=m/s`; `PLAYER_SWEEP_CAR=NAME`; `PLAYER_SWEEP_TRACE=1`
//! prints every event's place, what a stuck car stands against and where the
//! game's own reset would take it; `PLAYER_SWEEP_RESET=game` puts a stuck
//! car there, `posts` only one stuck against a post, the race's line driven
//! on). The cook is the build's or, with
//! `SWEEP_COOK=memory`, this tree's own (`racer_sweep::cooked_files`), and
//! the game `../nfsu2/`, beside the checkout; a race whose region has no
//! cook there is left out.

use std::collections::BTreeMap;

use crate::career::Catalogue;
use crate::career_race::Race;
use crate::chassis_ground::{place_car_point, resolve_chassis_ground_contact};
use crate::human_pedals::{self, Pedals};
use crate::human_steering::{self, Steering};
use crate::original_ground::Recent;
use crate::player_physics::{
    chassis_query_box, original_wheel_heights, resolve_chassis_collision, wheel_surfaces,
    ChassisFace, WheelQueryStats,
};
use crate::race_route::RaceRoute;
use crate::racer_sweep::{game_file, load_region, races, RaceWorld, RegionData};
use crate::test_track::{Mode, Track};
use crate::track_region::Region;
use crate::vita_vehicle::{self, DriveInput, VehicleConfig, VehicleState};
use crate::{car_surface, no_ground, wall_contact, world_ground};

/// A frame, s: two physics steps of `main.rs`'s 1/120.
const FRAME: f32 = 1.0 / 60.0;
const STEPS: usize = 2;
/// `main.rs`'s recoveries: overturned at rest for 1 s (`overturn_reset`,
/// the original's); no wheel down 75 m under the safe road and falling 10 s
/// and 3 m under it (ours).
const EXCESSIVE_FALL_METRES: f32 = 75.0;
const LOST_CAR_SECONDS: f32 = 10.0;
/// The harness's thresholds (ours): thrown is a rise faster than this.
const THROWN: f32 = 15.0;
const STUCK_SPEED: f32 = 2.0;
const STUCK_SECONDS: f32 = 5.0;
/// The scripted driver's: the grip it asks in a bend, m/s^2, and the
/// braking it plans with.
const BEND_GRIP: f32 = 7.0;
const PLANNED_BRAKING: f32 = 6.0;

/// The player's car as built once for every race.
pub(crate) struct PlayerCar {
    pub name: String,
    pub configs: BTreeMap<u8, VehicleConfig>,
    pub ground_offset: f32,
    pub bounds: ([f32; 3], [f32; 3]),
    pub rigid: crate::car_hull::RigidBody,
}

pub(crate) fn mode_key(mode: Mode) -> u8 {
    mode as u8
}

impl PlayerCar {
    pub(crate) fn load(globalb: &[u8], name: &str) -> Option<PlayerCar> {
        let root = format!("{}/nfsu2", crate::racer_sweep::ROOT);
        let asset = crate::player_car::PlayerCarAsset::load(
            &format!("{root}/CARS/{name}/GEOMETRY.BIN"),
            &format!("{root}/CARS/{name}/TEXTURES.BIN"),
            &format!("{root}/GLOBAL/GlobalB.lzc"),
            name,
        )
        .ok()?;
        let shop = crate::car_upgrades::Shop::parse(globalb)?;
        let stock = shop.fit_parts([false; crate::car_upgrades::PART_COUNT]);
        let mut configs = BTreeMap::new();
        for mode in [Mode::Circuit, Mode::Drag, Mode::Drift, Mode::StreetX] {
            let fitted = stock.clone().with_race(Some(mode));
            configs.insert(
                mode_key(mode),
                crate::player_physics::car_vehicle_config(
                    &asset,
                    name,
                    Some(globalb),
                    Some(&fitted),
                ),
            );
        }
        let rigid = crate::racer_sweep::contact_world(globalb, name)?.rigid;
        Some(PlayerCar {
            name: name.to_string(),
            configs,
            ground_offset: crate::player_physics::ground_offset_of(&asset.handling),
            bounds: (asset.body_bounds_min, asset.body_bounds_max),
            rigid,
        })
    }
}

/// The race route's line, one lap, and its length along.
struct Line {
    points: Vec<[f32; 2]>,
    along: Vec<f32>,
    looped: bool,
}

impl Line {
    fn of(route: &RaceRoute) -> Option<Line> {
        let mut points: Vec<[f32; 2]> = Vec::new();
        for line in route.lines() {
            for p in line {
                if points
                    .last()
                    .is_none_or(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 0.05)
                {
                    points.push(p);
                }
            }
        }
        if points.len() < 2 {
            return None;
        }
        let mut along = vec![0.0f32];
        for k in 1..points.len() {
            let (a, b) = (points[k - 1], points[k]);
            along.push(along[k - 1] + (b[0] - a[0]).hypot(b[1] - a[1]));
        }
        Some(Line {
            points,
            along,
            looped: route.looped,
        })
    }

    fn total(&self) -> f32 {
        *self.along.last().unwrap()
    }

    /// The nearest point to `p` on the segments from `from - 2` to
    /// `from + 60`: its segment and its distance along.
    fn project(&self, p: [f32; 2], from: usize) -> (usize, f32) {
        let lo = from.saturating_sub(2);
        let hi = (from + 60).min(self.points.len() - 1);
        let mut best = (f32::INFINITY, from, self.along[from]);
        for k in lo..hi {
            let (a, b) = (self.points[k], self.points[k + 1]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let len2 = (e[0] * e[0] + e[1] * e[1]).max(1e-6);
            let t = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / len2).clamp(0.0, 1.0);
            let q = [a[0] + t * e[0], a[1] + t * e[1]];
            let d = (p[0] - q[0]).hypot(p[1] - q[1]);
            if d < best.0 {
                best = (d, k, self.along[k] + t * len2.sqrt());
            }
        }
        (best.1, best.2)
    }

    /// [`Self::at`] moved `lateral` metres to the line's right: a drag's
    /// lane, which the original holds the player's car in with no
    /// steering (`drag_lanes`), the lateral `(q - p) x t` as `0x40D1B0`'s.
    fn at_lane(&self, s: f32, lateral: f32) -> ([f32; 2], [f32; 2]) {
        let (p, way) = self.at(s);
        ([p[0] + lateral * way[1], p[1] - lateral * way[0]], way)
    }

    /// The point and direction at distance `s` along.
    fn at(&self, s: f32) -> ([f32; 2], [f32; 2]) {
        let s = s.clamp(0.0, self.total());
        let k = self
            .along
            .partition_point(|&a| a <= s)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[k - 1], self.points[k]);
        let len = (self.along[k] - self.along[k - 1]).max(1e-4);
        let t = (s - self.along[k - 1]) / len;
        (
            [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])],
            [(b[0] - a[0]) / len, (b[1] - a[1]) / len],
        )
    }

    /// The pace the script holds at `s` going `speed`: `pace`, slowed for
    /// the bends within its braking distance.
    fn pace_at(&self, s: f32, speed: f32, pace: f32) -> f32 {
        let reach = speed * speed / (2.0 * PLANNED_BRAKING) + 30.0;
        let mut allowed = pace;
        let mut d = 0.0;
        while d < reach {
            let (_, a) = self.at(s + d);
            let (_, b) = self.at(s + d + 10.0);
            let turn = (a[0] * b[1] - a[1] * b[0])
                .atan2(a[0] * b[0] + a[1] * b[1])
                .abs();
            if turn > 1e-3 {
                let bend = (BEND_GRIP * 10.0 / turn).sqrt();
                allowed = allowed.min((bend * bend + 2.0 * PLANNED_BRAKING * d).sqrt());
            }
            d += 5.0;
        }
        allowed.max(6.0)
    }
}

/// What the player's car did in one race.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tally {
    pub finished: Option<f32>,
    pub seconds: f32,
    pub frames: usize,
    pub resets: BTreeMap<&'static str, usize>,
    pub original_hits: usize,
    pub drawn_hits: usize,
    pub airborne: usize,
    pub longest_air: f32,
    pub sunk: usize,
    pub thrown: usize,
    pub stuck: usize,
    pub places: Vec<String>,
    /// The circles' queries counted (one a frame) and their candidates,
    /// every body collision and the original's alone.
    pub queries: usize,
    pub candidates_all: usize,
    pub candidates_original: usize,
}

impl Tally {
    fn note(&mut self, trace: bool, line: String) {
        if trace || self.places.len() < 12 {
            self.places.push(line);
        }
    }

    pub(crate) fn resets(&self) -> usize {
        self.resets.values().sum()
    }
}

/// The game's own reset (`car_reset::place`) on a race's or free roam's
/// routes, the player's node the nearest (the tracker's own node is not
/// followed here).
struct GameReset {
    file: crate::ai_route::RouteFile,
    order: Vec<i32>,
    race: Option<(RaceRoute, bool)>,
}

impl GameReset {
    fn load(path: &str, race: Option<(RaceRoute, bool)>) -> Option<GameReset> {
        let file = crate::ai_route::parse_route_file(&game_file(path)?).ok()?;
        let order = file.network.keys().copied().collect();
        Some(GameReset { file, order, race })
    }

    /// Where a car standing at `at`, facing `heading`, is put; no stored
    /// pose, so a place from one shows as [`crate::car_reset::Source::Pose`].
    /// `walls` are the reset's own tests' ([`game_walls`]).
    fn place(
        &self,
        walls: &dyn crate::car_reset::Walls,
        at: [f32; 3],
        heading: f32,
    ) -> crate::car_reset::Placement {
        use crate::{car_reset, player_tracker};
        let mut place = crate::race_route::Place::default();
        let (reset, race) = match self.race.as_ref() {
            Some((route, backward)) => {
                route.project(&mut place, [at[0], at[1]]);
                let looped = route.looped.then_some(route.total);
                (
                    Some(car_reset::RaceReset {
                        tangent: place.tangent,
                        coord: place.coordinate,
                        looped,
                        backward: *backward,
                    }),
                    player_tracker::Race {
                        route: true,
                        looped,
                        backward: *backward,
                    },
                )
            }
            None => (None, player_tracker::Race::default()),
        };
        let node = player_tracker::select(
            &self.file.network,
            &self.order,
            at,
            place.coordinate,
            player_tracker::SELECT_RACE,
            &race,
            None,
        );
        car_reset::place(
            &car_reset::Car {
                position: at,
                forward: [heading.cos(), heading.sin()],
                forward_speed: 0.0,
            },
            &[],
            Some(&self.file.network),
            &car_reset::History::default(),
            walls,
            car_reset::Held::Tracker {
                node: node.map(|node| (node, true)),
                race: reset,
            },
        )
    }
}

/// The walls the game's reset tests against: the original's polygons, as
/// the player's car meets them.
fn game_walls<'a>(
    world: &'a RaceWorld,
) -> crate::car_reset::GridWalls<'a, Vec<crate::region_geometry::PhysicsTri>> {
    crate::car_reset::GridWalls {
        grid: &world.collision,
        triangles: &world.triangles,
        drawn_walls: false,
    }
}

/// [`game_walls`] without the posts, for what the posts change.
struct WithoutPosts<'a>(&'a RaceWorld<'a>);

impl WithoutPosts<'_> {
    fn any(&self, low: [f32; 2], high: [f32; 2], test: impl Fn(&[[f32; 3]; 3]) -> bool) -> bool {
        let mut near = Vec::new();
        self.0.collision.gather_original(low, high, &mut near);
        near.iter().any(|&index| {
            let t = &self.0.triangles[index];
            !is_post(t) && crate::car_reset::steep_wall(t) && test(&t.p)
        })
    }
}

impl crate::car_reset::Walls for WithoutPosts<'_> {
    fn line_blocked(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.any(
            [from[0].min(to[0]), from[1].min(to[1])],
            [from[0].max(to[0]), from[1].max(to[1])],
            |t| crate::car_reset::segment_crosses(from, to, t),
        )
    }

    fn sphere_blocked(&self, at: [f32; 3], radius: f32) -> bool {
        self.any(
            [at[0] - radius, at[1] - radius],
            [at[0] + radius, at[1] + radius],
            |t| crate::car_reset::within(at, t, radius),
        )
    }
}

/// One of the posts' own polygons (`supplies_free_roam_chassis_wall` beside
/// the solid walls `0x1214`): street lights, gas pumps, planters, trucks.
fn is_post(t: &crate::region_geometry::PhysicsTri) -> bool {
    t.original_collision
        && t.body_collision
        && t.barrier == 0
        && t.collision_flags & 0x0600 == 0x0200
        && t.collision_flags != 0x1214
}

/// The original's upright faces a car's box (`bounds`, its half width and
/// length, grown by `grow`) touches at `at` facing `heading`: those in its
/// height over the wheels' ground, as the circles read them
/// (`resolve_chassis_collision`: 1.45 m up, a kerb's lip let be).
fn walls_touching(
    world: &RaceWorld,
    bounds: ([f32; 3], [f32; 3]),
    grow: f32,
    at: [f32; 3],
    heading: f32,
) -> Vec<usize> {
    let (sin, cos) = heading.sin_cos();
    let low = [bounds.0[0] - grow, bounds.0[1] - grow];
    let high = [bounds.1[0] + grow, bounds.1[1] + grow];
    let reach = low
        .iter()
        .chain(&high)
        .fold(0.0f32, |m, v| m.max(v.abs()))
        .hypot(1.5);
    let mut near = Vec::new();
    world.collision.gather_original(
        [at[0] - reach, at[1] - reach],
        [at[0] + reach, at[1] + reach],
        &mut near,
    );
    near.retain(|&index| {
        let t = &world.triangles[index];
        if !crate::car_reset::steep_wall(t) {
            return false;
        }
        let min_z = t.p.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let max_z = t.p.iter().map(|v| v[2]).fold(f32::NEG_INFINITY, f32::max);
        if max_z < at[2] - 0.10
            || min_z > at[2] + 1.45
            || crate::surface_height::face_is_mountable_lip(max_z, at[2], true)
        {
            return false;
        }
        let local = t.p.map(|v| {
            let d = [v[0] - at[0], v[1] - at[1]];
            [cos * d[0] + sin * d[1], -sin * d[0] + cos * d[1]]
        });
        (0..3).any(|k| crosses_box(local[k], local[(k + 1) % 3], low, high))
    });
    near
}

/// Whether the segment from `a` to `b` meets the box from `low` to `high`.
fn crosses_box(a: [f32; 2], b: [f32; 2], low: [f32; 2], high: [f32; 2]) -> bool {
    let (mut from, mut to) = (0.0f32, 1.0f32);
    for k in 0..2 {
        let d = b[k] - a[k];
        if d.abs() < 1e-9 {
            if a[k] < low[k] || a[k] > high[k] {
                return false;
            }
            continue;
        }
        let (mut near, mut far) = ((low[k] - a[k]) / d, (high[k] - a[k]) / d);
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        from = from.max(near);
        to = to.min(far);
    }
    from <= to
}

/// What a car at `at` stands against, a line a face.
fn stands_against(
    world: &RaceWorld,
    bounds: ([f32; 3], [f32; 3]),
    at: [f32; 3],
    heading: f32,
) -> Vec<String> {
    walls_touching(world, bounds, 0.35, at, heading)
        .into_iter()
        .map(|index| {
            let t = &world.triangles[index];
            let corner = |v: [f32; 3]| format!("({:.1}, {:.1}, {:.1})", v[0], v[1], v[2]);
            format!(
                "        against {} {:04X} of record {:?}: {}",
                if is_post(t) { "a post" } else { "a wall" },
                t.collision_flags,
                world.record_of(index),
                t.p.map(corner).join(" "),
            )
        })
        .collect()
}

/// The player's car through one race: `race` on `world`, the circles
/// meeting the drawn walls when `drawn_walls`; a stuck car's reset the
/// game's own with `game_resets` (with `only_posts`, one against a post's),
/// else the harness's.
fn drive_race(
    car: &PlayerCar,
    world: &RaceWorld,
    drawn_walls: bool,
    race: &Race,
    track: &Track,
    line: &Line,
    mode: Mode,
    pace: f32,
    trace: bool,
    reset: Option<&GameReset>,
    game_resets: bool,
    only_posts: bool,
) -> Tally {
    let config = car.configs[&mode_key(mode)].clone();
    // A sprint's or a drag's finish line (its marker), where the route's
    // line runs on past it.
    let finish = track.finish;
    let mut finish_side: Option<f32> = None;
    let data: &RegionData = world.data;
    let sections = Some(&data.sections);
    let span = |section: u16| world.span(section);
    let mut tally = Tally::default();
    let mut recent = Recent::default();
    let mut hints = [None::<usize>; 4];
    let mut stats = WheelQueryStats::default();
    let mut candidates = Vec::new();
    let mut faces = Vec::<ChassisFace>::with_capacity(256);
    let (grid_point, grid_heading) = track.grid[0];
    let stand = |recent: &mut Recent, at: [f32; 2], from: f32| -> Option<f32> {
        [2.0f32, 6.0, 20.0].into_iter().find_map(|up| {
            world_ground::under(
                &world.triangles,
                &world.drive,
                recent,
                sections,
                &span,
                [at[0], at[1], from + up],
            )
            .map(|(z, _)| z)
        })
    };
    let Some(floor) = stand(&mut recent, [grid_point[0], grid_point[1]], grid_point[2]) else {
        tally.note(true, "no ground at the grid".into());
        return tally;
    };
    let mut vehicle = VehicleState::at(floor, grid_heading, config.idle_rpm);
    let mut position = [grid_point[0], grid_point[1]];
    // A drag's player keeps the pole's lane: its lateral from the line at
    // the grid; every other race drives the line itself.
    let lane = if mode == Mode::Drag {
        let (_, s0) = line.project(position, 0);
        let (p, way) = line.at(s0);
        (position[0] - p[0]) * way[1] - (position[1] - p[1]) * way[0]
    } else {
        0.0
    };
    let mut pedals = Pedals::default();
    let mut steering = Steering::default();
    let pedal_mode = human_pedals::Mode {
        manual: false,
        drag: false,
        alternate: false,
    };
    pedals.go(pedal_mode);
    let total = line.total();
    let (mut segment, mut progress) = line.project(position, 0);
    let mut safe_height = floor;
    let mut unsupported = 0.0f32;
    let mut overturned = crate::overturn_reset::Timer::default();
    let mut slow = 0.0f32;
    let mut clear_of_walls = f32::INFINITY;
    let mut air = 0.0f32;
    let mut last_z = vehicle.z;
    let cap = 60.0 + total / (pace * 0.4);
    let mut t = 0.0f32;
    let mut world_frame: i64 = 0;
    let forcing = car_surface::Forcing {
        drag: mode == Mode::Drag,
        street_x: false,
    };
    while t < cap {
        // The pad.
        let speed = vehicle.longitudinal_speed;
        let look = (0.5 * speed.abs() + 6.0).clamp(8.0, 30.0);
        let (target, _) = line.at_lane(progress + look, lane);
        let (sin, cos) = vehicle.heading.sin_cos();
        let d = [target[0] - position[0], target[1] - position[1]];
        let local = [cos * d[0] + sin * d[1], -sin * d[0] + cos * d[1]];
        let stick = (2.5 * local[1].atan2(local[0])).clamp(-1.0, 1.0);
        let wanted = line.pace_at(progress, speed.max(0.0), pace);
        let error = wanted - speed;
        let (accel, brake) = if error > 0.0 {
            ((0.4 * error).clamp(0.15, 1.0), 0.0)
        } else if error < -1.5 {
            (0.0, (0.3 * -error).clamp(0.0, 1.0))
        } else {
            (0.0, 0.0)
        };
        let out = pedals.frame(
            human_pedals::Pad {
                accel,
                brake,
                handbrake: 0.0,
            },
            human_pedals::Car {
                speed: vehicle.longitudinal_speed,
                yaw_rate: vehicle.yaw_rate,
                neutral: vehicle.drive_train.gear == 1,
                rpm: vehicle.engine_rpm,
                idle_rpm: config.idle_rpm,
            },
            pedal_mode,
            FRAME,
        );
        let steer_angle = config.chassis.as_ref().map(|chassis| {
            steering.frame(
                stick,
                FRAME,
                human_steering::Car {
                    speed: vehicle.longitudinal_speed,
                    velocity: vehicle.speed(),
                    slip: vita_vehicle::body_slip(&vehicle),
                    yaw_rate: vehicle.yaw_rate,
                    scale: chassis.steering,
                    top_speed: crate::camera_shake::DEFAULT_TOP_SPEED,
                    since_contact: Some(vehicle.stability.since_hit).filter(|t| t.is_finite()),
                },
                human_steering::Pedals {
                    gas: out.gas,
                    brake: out.brake,
                    handbrake: out.handbrake,
                },
                human_steering::Mode {
                    drag: false,
                    drift: mode == Mode::Drift,
                    alternate: false,
                },
            )
        });
        let input = DriveInput {
            throttle: out.gas,
            brake_reverse: out.brake,
            steer: stick,
            handbrake: out.handbrake,
            handbrake_clutch: true,
            drag_class: Some(3),
            steer_angle,
            gear_request: Some(out.request),
            ..DriveInput::default()
        };
        // The frame's steps, as `main.rs`'s loop with the original's
        // chassis contact Off.
        let mut chassis_contacts = 0usize;
        let mut wall_triangle = None::<usize>;
        for _ in 0..STEPS {
            let previous_position = position;
            let previous_pose = [vehicle.z, vehicle.heading, vehicle.pitch, vehicle.roll];
            let heights = original_wheel_heights(
                &world.triangles,
                &world.drive,
                position,
                &vehicle,
                &config,
                &mut recent,
                &mut stats,
                sections,
                &mut hints,
                &span,
            );
            vehicle.wheel_surfaces = if car_surface::full_wheel(0, forcing) == car_surface::ROAD {
                [car_surface::ROAD; 4]
            } else {
                wheel_surfaces(
                    &world.surface,
                    &world.triangles,
                    position,
                    &vehicle,
                    &config,
                    heights,
                )
            };
            vita_vehicle::step_over(
                &mut vehicle,
                &config,
                input,
                heights,
                &mut |vehicle, moved| {
                    original_wheel_heights(
                        &world.triangles,
                        &world.drive,
                        [position[0] + moved[0], position[1] + moved[1]],
                        vehicle,
                        &config,
                        &mut recent,
                        &mut stats,
                        sections,
                        &mut hints,
                        &span,
                    )
                },
                FRAME / STEPS as f32,
            );
            let h = FRAME / STEPS as f32;
            let velocity = vehicle.origin_velocity(config.yaw_centre());
            let movement = [velocity[0] * h, velocity[1] * h];
            let distance = movement[0].hypot(movement[1]);
            let movement_steps = (distance / 0.40).ceil().clamp(1.0, 4.0) as usize;
            let mut wall_normal = [0.0f32; 2];
            let mut wall_point = wall_contact::ContactPoint::default();
            let mut step_contacts = 0usize;
            let (support_total, support_count) = vehicle
                .wheels
                .iter()
                .filter(|wheel| wheel.grounded)
                .fold((0.0f32, 0usize), |(total, count), wheel| {
                    (total + wheel.contact_height, count + 1)
                });
            let support_height = if support_count == 0 {
                vehicle.z
            } else {
                support_total / support_count as f32
            };
            let mut step_triangle = None;
            for _ in 0..movement_steps {
                let from_position = position;
                let step = [
                    movement[0] / movement_steps as f32,
                    movement[1] / movement_steps as f32,
                ];
                position[0] += step[0];
                position[1] += step[1];
                step_contacts += resolve_chassis_collision(
                    &mut position,
                    from_position,
                    step,
                    vehicle.z,
                    previous_pose[0],
                    support_height,
                    vehicle.grounded,
                    vehicle.heading,
                    &world.triangles,
                    &world.drive,
                    &world.collision,
                    drawn_walls,
                    &mut candidates,
                    &mut faces,
                    &mut wall_normal,
                    &mut step_triangle,
                    &mut wall_point,
                );
            }
            chassis_contacts += step_contacts;
            if step_contacts > 0 {
                wall_triangle = step_triangle.or(wall_triangle);
                if let Some(point) = wall_point.point() {
                    let normal_z = step_triangle
                        .and_then(|index| world.triangles.get(index))
                        .map_or(0.0, |triangle| wall_contact::face_normal_z(&triangle.p));
                    let wheels = vehicle.wheels_in_contact();
                    wall_contact::respond(
                        &mut vehicle,
                        &car.rigid,
                        config.yaw_centre(),
                        position,
                        point,
                        wall_normal,
                        normal_z,
                        wheels,
                        wheels,
                    );
                }
            }
            chassis_contacts += resolve_chassis_ground_contact(
                &world.triangles,
                &world.drive,
                position,
                previous_position,
                previous_pose,
                &mut vehicle,
                &config,
                car.ground_offset,
                car.bounds,
            );
        }
        t += FRAME;
        tally.frames += 1;
        world_frame += 1;
        // The circles' query at the car, with and without the drawn walls.
        {
            let (low, high) = chassis_query_box(position, vehicle.heading);
            let mut gathered = Vec::new();
            world.collision.gather(low, high, &mut gathered);
            tally.queries += 1;
            tally.candidates_all += gathered.len();
            crate::drawn_walls::keep_original(&mut gathered, &world.triangles);
            // The original's own lists give the filtered list exactly,
            // every query of the sweep (`CollisionGrid::gather_original`).
            let mut original = Vec::new();
            world.collision.gather_original(low, high, &mut original);
            assert_eq!(original, gathered, "original walls at ({low:?}, {high:?})");
            tally.candidates_original += gathered.len();
        }
        let at3 = [position[0], position[1], vehicle.z];
        let place = |what: &str, t: f32| {
            format!(
                "{t:6.1} s {what} at ({:.1}, {:.1}, {:.1})",
                at3[0], at3[1], at3[2]
            )
        };

        // Walls: a hit after half a second clear of every wall.
        if let Some(index) = wall_triangle {
            if clear_of_walls >= 0.5 {
                let triangle = &world.triangles[index];
                let what = format!(
                    "{} wall {:04X} source {} at {:.1} m/s, {:.1} m off the line",
                    if triangle.original_collision {
                        "original"
                    } else {
                        "drawn"
                    },
                    triangle.collision_flags,
                    triangle.collision_source,
                    vehicle.speed(),
                    {
                        let (p, _) = line.at_lane(progress, lane);
                        (p[0] - position[0]).hypot(p[1] - position[1])
                    },
                );
                if triangle.original_collision {
                    tally.original_hits += 1;
                    if trace {
                        tally.note(trace, place(&what, t));
                    }
                } else {
                    tally.drawn_hits += 1;
                    tally.note(trace, place(&what, t));
                }
            }
            clear_of_walls = 0.0;
        } else {
            clear_of_walls += FRAME;
        }
        // Air.
        let wheels = vehicle.wheels_in_contact();
        if wheels == 0 {
            tally.airborne += 1;
            air += FRAME;
            tally.longest_air = tally.longest_air.max(air);
        } else {
            air = 0.0;
        }
        // Thrown.
        let rate = (vehicle.z - last_z) / FRAME;
        if rate > THROWN {
            tally.thrown += 1;
            tally.note(trace, place(&format!("thrown {rate:.0} m/s"), t));
        }
        last_z = vehicle.z;
        // Progress.
        (segment, progress) = line.project(position, segment);
        // Over a sprint's or a drag's finish line (its marker's).
        let side = finish.map(|f| {
            let d = [position[0] - f.point[0], position[1] - f.point[1]];
            (
                d[0] * f.forward[0] + d[1] * f.forward[1],
                (d[0] * f.along[0] + d[1] * f.along[1]).abs(),
            )
        });
        let at_finish = !line.looped
            && progress > 0.3 * total
            && side
                .zip(finish_side)
                .is_some_and(|((now, across), before)| before < 0.0 && now >= 0.0 && across < 30.0);
        finish_side = side.map(|(now, _)| now);
        if progress >= total - 15.0 || at_finish {
            tally.finished = Some(t);
            break;
        }
        // The centre of gravity and the original's queries at it.
        let cog = place_car_point(
            car.rigid.cog,
            [position[0], position[1], vehicle.z + car.ground_offset],
            vehicle.heading,
            vehicle.pitch,
            vehicle.roll,
        );
        let over = world_ground::original_height(
            &world.triangles,
            &world.drive,
            &mut recent,
            sections,
            &span,
            cog,
        );
        if over.is_some_and(|h| h > cog[2] + no_ground::UNDER) {
            tally.sunk += 1;
        }
        let mut cause: Option<&'static str> = None;
        let mut game_place: Option<([f32; 3], f32)> = None;
        if no_ground::asks_reset(world_frame, true, &mut || {
            world_ground::off_every_polygon(
                &world.triangles,
                &world.drive,
                &mut recent,
                sections,
                &span,
                [cog[0], cog[1]],
            )
        }) {
            cause = Some("off every polygon");
            if trace {
                // What the section's grid and the other records hold here.
                let mut hint = None;
                let drivable = data.sections.at_from(&mut hint, [cog[0], cog[1]]);
                let collision = drivable.map(|d| data.sections.collision_section(d));
                let resident = collision.and_then(|c| world.span(c));
                let anywhere = world_ground::under(
                    &world.triangles,
                    &world.drive,
                    &mut Recent::default(),
                    None,
                    &span,
                    [cog[0], cog[1], cog[2] + 2.0],
                );
                tally.note(
                    trace,
                    format!(
                        "        drivable {drivable:?} collision {collision:?} resident {resident:?}, every record's ground {anywhere:?}, wheels {wheels}, z {:.2}",
                        vehicle.z
                    ),
                );
            }
        } else if no_ground::under_the_ground(chassis_contacts > 0, wheels, cog[2], &mut || over) {
            cause = Some("under the ground");
        }
        // The port's own recoveries.
        if wheels >= 3 {
            safe_height = vehicle.z;
        }
        if wheels == 0 {
            unsupported += FRAME;
        } else {
            unsupported = 0.0;
        }
        let mut body = crate::overturn_reset::Body::of(
            vehicle.pitch,
            vehicle.roll,
            [
                vehicle.longitudinal_speed,
                vehicle.lateral_speed,
                vehicle.vertical_speed,
            ],
            [vehicle.yaw_rate, vehicle.pitch_rate, vehicle.roll_rate],
        );
        body.stand = Some(crate::overturn_reset::Stand {
            down: vehicle.wheels.map(|wheel| wheel.in_contact),
            driven: crate::ai_nitrous::driven_wheels(config.rear_drive),
            body_down: chassis_contacts > 0,
            gas: out.gas,
            neutral: vehicle.drive_train.gear == 1,
            tilt: crate::overturn_reset::tilt(vehicle.pitch, vehicle.roll),
            lifting: false,
            resetting: false,
        });
        let beached = body.up_z >= crate::overturn_reset::UP_LIMIT;
        let turned_over = matches!(
            overturned.step(FRAME, body),
            crate::overturn_reset::Step::Asked | crate::overturn_reset::Step::Backstop
        );
        let finite = position.iter().all(|v| v.is_finite()) && vehicle.z.is_finite();
        if cause.is_none() {
            cause = if !finite {
                Some("invalid pose")
            } else if wheels == 0 && vehicle.z < safe_height - EXCESSIVE_FALL_METRES {
                Some("depth limit")
            } else if turned_over && beached {
                Some("no driven wheel down")
            } else if turned_over {
                Some("overturned")
            } else if unsupported >= LOST_CAR_SECONDS
                && vehicle.vertical_speed < -0.15
                && vehicle.z < safe_height - 3.0
            {
                Some("fall timeout")
            } else {
                None
            };
        }
        // Stuck.
        if vehicle.speed() < STUCK_SPEED && t > 8.0 {
            slow += FRAME;
        } else {
            slow = 0.0;
        }
        if cause.is_none() && slow >= STUCK_SECONDS {
            tally.stuck += 1;
            tally.note(trace, place("stuck", t));
            cause = Some("");
            if let Some(reset) = reset {
                let put = reset.place(&game_walls(world), at3, vehicle.heading);
                let without = reset.place(&WithoutPosts(world), at3, vehicle.heading);
                let way = crate::car_reset::radians(put.heading);
                if trace {
                    for line in stands_against(world, car.bounds, at3, vehicle.heading) {
                        tally.note(trace, line);
                    }
                    let touching = walls_touching(world, car.bounds, 0.0, put.position, way);
                    tally.note(
                        trace,
                        format!(
                            "        heading {:.2}; the game's reset: {:?} at ({:.1}, {:.1}, {:.1}) heading {way:.2}, {:.1} m off, touching {} walls{}",
                            vehicle.heading,
                            put.source,
                            put.position[0],
                            put.position[1],
                            put.position[2],
                            (put.position[0] - at3[0]).hypot(put.position[1] - at3[1]),
                            touching.len(),
                            if without == put {
                                String::new()
                            } else {
                                format!(
                                    "; without the posts {:?} {:.1} m off",
                                    without.source,
                                    (without.position[0] - at3[0])
                                        .hypot(without.position[1] - at3[1])
                                )
                            },
                        ),
                    );
                }
                let asked = game_resets
                    && (!only_posts
                        || walls_touching(world, car.bounds, 0.35, at3, vehicle.heading)
                            .iter()
                            .any(|&index| is_post(&world.triangles[index])));
                if asked && matches!(put.source, crate::car_reset::Source::Node { .. }) {
                    game_place = Some((put.position, way));
                }
            }
        }
        if let Some(cause) = cause {
            if !cause.is_empty() {
                *tally.resets.entry(cause).or_default() += 1;
                tally.note(trace, place(cause, t));
            }
            // Back on the line at its place, standing (the harness's).
            // The first place on the line from here (10 m on for a stuck
            // car) over the original's polygon in its section's grid,
            // as a reset's placement stands the car on ground.
            let from = if cause.is_empty() {
                progress + 10.0
            } else {
                progress
            };
            recent.clear();
            hints = [None; 4];
            let mut ahead = from;
            while ahead < from + 300.0 {
                let (p, _) = line.at_lane(ahead, lane);
                if world_ground::polygon_at(
                    &world.triangles,
                    &world.drive,
                    &mut recent,
                    sections,
                    &span,
                    p,
                ) {
                    break;
                }
                ahead += 2.0;
            }
            recent.clear();
            let (mut p, mut way) = line.at_lane(ahead, lane);
            if let Some((at, heading)) = game_place {
                p = [at[0], at[1]];
                way = [heading.cos(), heading.sin()];
                safe_height = at[2];
            }
            let z = stand(&mut recent, p, safe_height).unwrap_or(safe_height);
            position = p;
            vehicle = VehicleState::at(z, way[1].atan2(way[0]), config.idle_rpm);
            pedals = Pedals::default();
            pedals.go(pedal_mode);
            steering = Steering::default();
            (segment, progress) = line.project(position, segment);
            last_z = vehicle.z;
            safe_height = z;
            unsupported = 0.0;
            overturned = crate::overturn_reset::Timer::default();
            slow = 0.0;
            air = 0.0;
            clear_of_walls = f32::INFINITY;
        }
    }
    tally.seconds = t;
    let _ = race;
    tally
}

/// One race's two drives: the drawn walls kept (Everyone), then the
/// original's alone (Racers only, the default).
fn sweep_race(
    globalb: &[u8],
    car: &PlayerCar,
    data: &RegionData,
    race: &Race,
    pace: f32,
    trace: bool,
) -> Option<[Tally; 2]> {
    let number = race.track.track as u32;
    let backward = race.backward;
    let setup = crate::test_track::career(
        race.race_type,
        race.category == 2,
        number,
        race.laps,
        race.sprint(),
        backward,
    );
    let dir = format!("nfsu2/{}", data.region.routes);
    let paths = game_file(&format!("{dir}/Paths{number}.bin"))?;
    let track = Track::raced(
        &crate::test_track::parse_markers(&data.markers),
        number,
        backward,
    )?;
    let active = crate::race_barriers::group_names(number as u16)
        .map(|name| crate::career::bstring_hash(&name));
    let built = RaceRoute::build_way(
        crate::race_route::Paths::parse(&paths)?,
        number as u16,
        &active,
        backward,
    )?;
    let line = Line::of(&built)?;
    let on = data
        .barriers
        .as_ref()
        .map_or(crate::race_barriers::On::none(), |barriers| {
            barriers.on_names(&crate::race_barriers::group_names(number as u16), backward)
        });
    let world = RaceWorld::new(data, &on);
    let _ = globalb;
    let resets = std::env::var("PLAYER_SWEEP_RESET").unwrap_or_default();
    let (only_posts, game_resets) = (resets == "posts", matches!(&*resets, "game" | "posts"));
    let reset = (trace || game_resets)
        .then(|| {
            let way = if backward { "B" } else { "F" };
            GameReset::load(
                &format!("{dir}/Routes{number}{way}.bin"),
                Some((built, backward)),
            )
        })
        .flatten();
    let drive = |drawn_walls: bool| {
        drive_race(
            car,
            &world,
            drawn_walls,
            race,
            &track,
            &line,
            setup.mode,
            pace,
            trace,
            reset.as_ref(),
            game_resets,
            only_posts,
        )
    };
    Some([drive(true), drive(false)])
}

fn summary(tally: &Tally) -> String {
    let resets: Vec<String> = tally
        .resets
        .iter()
        .map(|(cause, n)| format!("{n} {cause}"))
        .collect();
    format!(
        "{} {:>6.1} s, resets {} [{}], walls {} original + {} drawn, air {} frames (longest {:.2} s), sunk {}, thrown {}, stuck {}",
        if tally.finished.is_some() {
            "done"
        } else {
            "CAP "
        },
        tally.seconds,
        tally.resets(),
        resets.join(", "),
        tally.original_hits,
        tally.drawn_hits,
        tally.airborne,
        tally.longest_air,
        tally.sunk,
        tally.thrown,
        tally.stuck,
    )
}

/// The sweep. `#[ignore]`d: it drives every career race twice (minutes).
#[test]
#[ignore]
fn player_sweep() {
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
    let threads: usize = std::env::var("SWEEP_THREADS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(4);
    let pace: f32 = std::env::var("PLAYER_SWEEP_PACE")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(28.0);
    let name = std::env::var("PLAYER_SWEEP_CAR").unwrap_or_else(|_| "240SX".into());
    let trace = std::env::var_os("PLAYER_SWEEP_TRACE").is_some();
    let Some(car) = PlayerCar::load(&globalb, &name) else {
        println!("no car {name}");
        return;
    };
    let list = races(&globalb, &catalogue, &only);
    println!(
        "{} races; the {} at {pace} m/s, ground offset {:.3} m",
        list.len(),
        car.name,
        car.ground_offset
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
    let jobs: Vec<(usize, &RegionData, &Race)> = list
        .iter()
        .enumerate()
        .filter_map(|(k, (region, race))| {
            worlds
                .iter()
                .find(|(r, _)| r == region)
                .map(|(_, data)| (k, data, race))
        })
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::<(usize, String, Option<[Tally; 2]>)>::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(k, data, race)) = jobs.get(at) else {
                    break;
                };
                let label = format!(
                    "{} {} ({}, {})",
                    race.track.track,
                    race.name,
                    data.region.name,
                    if race.backward { "B" } else { "F" }
                );
                let swept = sweep_race(&globalb, &car, data, race, pace, trace);
                if let Some(both) = swept.as_ref() {
                    let mut lines = vec![label.clone()];
                    for (title, tally) in ["  drawn walls kept", "  original only   "]
                        .iter()
                        .zip(both.iter())
                    {
                        lines.push(format!("{title}: {}", summary(tally)));
                        for place in &tally.places {
                            lines.push(format!("      {place}"));
                        }
                    }
                    println!("{}", lines.join("\n"));
                }
                results.lock().unwrap().push((k, label, swept));
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(k, _, _)| *k);
    println!("\n==== the player's sweep: {} races ====", results.len());
    let mut totals = [Tally::default(), Tally::default()];
    for (_, label, swept) in &results {
        let Some(both) = swept else {
            println!("{label}: not driven");
            continue;
        };
        println!(
            "{label}\n  kept: {}\n  orig: {}",
            summary(&both[0]),
            summary(&both[1])
        );
        for (total, tally) in totals.iter_mut().zip(both.iter()) {
            total.frames += tally.frames;
            if tally.finished.is_some() {
                total.seconds += 1.0;
            }
            for (cause, n) in &tally.resets {
                *total.resets.entry(cause).or_default() += n;
            }
            total.original_hits += tally.original_hits;
            total.drawn_hits += tally.drawn_hits;
            total.airborne += tally.airborne;
            total.longest_air = total.longest_air.max(tally.longest_air);
            total.sunk += tally.sunk;
            total.thrown += tally.thrown;
            total.stuck += tally.stuck;
            total.queries += tally.queries;
            total.candidates_all += tally.candidates_all;
            total.candidates_original += tally.candidates_original;
        }
    }
    for (title, total) in ["drawn walls kept", "original only"].iter().zip(&totals) {
        let resets: Vec<String> = total
            .resets
            .iter()
            .map(|(cause, n)| format!("{n} {cause}"))
            .collect();
        println!(
            "{title}: {} of {} finished, {} frames; resets {} [{}]; walls {} original + {} drawn; air {} frames (longest {:.2} s); sunk {}; thrown {}; stuck {}",
            total.seconds as usize,
            results.len(),
            total.frames,
            total.resets(),
            resets.join(", "),
            total.original_hits,
            total.drawn_hits,
            total.airborne,
            total.longest_air,
            total.sunk,
            total.thrown,
            total.stuck
        );
        let queries = total.queries.max(1) as f32;
        println!(
            "  circles' query at the car: {} queries, {:.1} candidates each with the drawn walls, {:.1} the original's alone ({:.0}% fewer)",
            total.queries,
            total.candidates_all as f32 / queries,
            total.candidates_original as f32 / queries,
            100.0 * (1.0 - total.candidates_original as f32 / total.candidates_all.max(1) as f32),
        );
    }
}

/// A car nose to nose with a post is freed by the game's reset: from each
/// face of every post in Bayview a car can stand against, free roam's reset
/// lands on a route's node, clear of every post by more than the car stood
/// off the first. And no node of free roam's routes or of a race's stands a
/// car in a post, whichever way it faces, so a race's reset does not either.
#[test]
fn a_car_against_a_post_is_freed_by_the_reset() {
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    let Some(data) = load_region(&crate::track_region::BAYVIEW) else {
        return;
    };
    let car = PlayerCar::load(&globalb, "240SX").expect("the car");
    let world = RaceWorld::new(&data, &crate::race_barriers::On::none());
    let posts: Vec<usize> = (0..world.triangles.len())
        .filter(|&index| {
            let t = &world.triangles[index];
            is_post(t) && crate::car_reset::steep_wall(t)
        })
        .collect();
    let routes = format!("{}/nfsu2/{}", crate::racer_sweep::ROOT, data.region.routes);
    let free_roam = GameReset::load(
        &format!("nfsu2/{}/RoutesFreeRoam.bin", data.region.routes),
        None,
    )
    .expect("free roam's routes");
    let post_at = |grow: f32, at: [f32; 3], heading: f32| {
        walls_touching(&world, car.bounds, grow, at, heading)
            .into_iter()
            .find(|&index| is_post(&world.triangles[index]))
    };

    let (mut stood, mut replaced, mut nearest) = (0usize, 0usize, f32::INFINITY);
    // The stored pose, no clear node within 150 m, and the places the posts
    // send a car elsewhere, by how far.
    let (mut poses, mut moved) = (Vec::new(), Vec::new());
    // The squares of 2 m with a post, and the cars that stood against it.
    let mut places = BTreeMap::<(i32, i32), usize>::new();
    for &index in &posts {
        let t = &world.triangles[index];
        let n = crate::vecmath::normalize(crate::vecmath::triangle_normal(&t.p));
        let flat = n[0].hypot(n[1]);
        let foot = t.p.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let place = places
            .entry((
                (t.p[0][0] / 2.0).round() as i32,
                (t.p[0][1] / 2.0).round() as i32,
            ))
            .or_default();
        for side in [1.0f32, -1.0] {
            let out = [side * n[0] / flat, side * n[1] / flat];
            let off = car.bounds.1[0] + 0.05;
            let at: [f32; 2] =
                std::array::from_fn(|k| (t.p[0][k] + t.p[1][k] + t.p[2][k]) / 3.0 + off * out[k]);
            let heading = (-out[1]).atan2(-out[0]);
            let Some(z) = ground_near(&world, at, foot, 4.0) else {
                continue;
            };
            let at = [at[0], at[1], z];
            // Where a car can stand: in none of the original's walls.
            if !walls_touching(&world, car.bounds, 0.0, at, heading).is_empty() {
                continue;
            }
            if post_at(0.35, at, heading).is_none() {
                continue;
            }
            stood += 1;
            *place += 1;
            let put = free_roam.place(&game_walls(&world), at, heading);
            let without = free_roam.place(&WithoutPosts(&world), at, heading);
            let away = |p: &crate::car_reset::Placement| {
                (p.position[0] - at[0]).hypot(p.position[1] - at[1])
            };
            let crate::car_reset::Source::Node {
                replaced: other, ..
            } = put.source
            else {
                poses.push((at, without));
                continue;
            };
            replaced += usize::from(other);
            if put.source != without.source {
                moved.push((away(&without), away(&put), at));
            }
            let way = crate::car_reset::radians(put.heading);
            assert_eq!(post_at(0.35, put.position, way), None, "{at:?} to {put:?}");
            nearest = nearest.min(away(&put));
        }
    }
    // Only where no node is clear with the posts left out either.
    for (at, without) in &poses {
        assert_eq!(without.source, crate::car_reset::Source::Pose(1), "{at:?}");
    }
    moved.sort_by(|a, b| (b.1 - b.0).total_cmp(&(a.1 - a.0)));
    println!(
        "{} faces of posts, {stood} cars against them in {} of {} squares; {replaced} put on another node than the nearest, the shortest move {nearest:.1} m; {} on a stored pose, no node clear within 150 m; {} elsewhere than without the posts, the farthest {:?}",
        posts.len(),
        places.values().filter(|&&n| n > 0).count(),
        places.len(),
        poses.len(),
        moved.len(),
        moved.first()
    );

    // The places the sweep's car stuck against a park lamp of Bayview's
    // circuits 4003 and 4084, both run backward, with the race's own reset.
    for (track, at, heading) in [
        (4003, [-686.9f32, -224.4, 28.9], -0.76f32),
        (4003, [-670.1, -244.4, 28.6], -0.88),
        (4084, [-686.0, -225.5, 28.9], -0.85),
        (4084, [-670.1, -244.4, 28.6], -0.87),
    ] {
        let dir = format!("nfsu2/{}", data.region.routes);
        let paths = game_file(&format!("{dir}/Paths{track}.bin")).expect("the paths");
        let active =
            crate::race_barriers::group_names(track).map(|name| crate::career::bstring_hash(&name));
        let route = crate::race_route::Paths::parse(&paths)
            .and_then(|paths| RaceRoute::build_way(paths, track, &active, true))
            .expect("the race's route");
        let race = GameReset::load(&format!("{dir}/Routes{track}B.bin"), Some((route, true)))
            .expect("the race's routes");
        assert!(post_at(0.35, at, heading).is_some(), "{track} {at:?}");
        let put = race.place(&game_walls(&world), at, heading);
        let way = crate::car_reset::radians(put.heading);
        assert!(
            matches!(put.source, crate::car_reset::Source::Node { .. }),
            "{track} {at:?} {put:?}"
        );
        assert!(
            walls_touching(&world, car.bounds, 0.35, put.position, way).is_empty(),
            "{track} {at:?} {put:?}"
        );
    }

    let (mut files, mut nodes, mut held) = (0usize, 0usize, Vec::new());
    for entry in std::fs::read_dir(&routes).expect("the routes").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("Routes") || !name.ends_with(".bin") {
            continue;
        }
        let Ok(bytes) = std::fs::read(entry.path()) else {
            continue;
        };
        let Ok(file) = crate::ai_route::parse_route_file(&bytes) else {
            continue;
        };
        files += 1;
        for (id, segment) in &file.network {
            for (k, node) in segment.nodes.iter().enumerate() {
                nodes += 1;
                let at = crate::ai_route::node_position(node);
                let way = f32::from(node.direction[1]).atan2(f32::from(node.direction[0]));
                if let Some(post) = post_at(0.0, at, way) {
                    held.push(format!(
                        "{name} {id}:{k} at {at:?}: {:04X} at {:?}",
                        world.triangles[post].collision_flags, world.triangles[post].p[0]
                    ));
                }
            }
        }
    }
    println!(
        "{files} route files, {nodes} nodes, {} in a post",
        held.len()
    );
    assert!(stood > 500 && files > 100, "{stood} {files}");
    assert!(held.is_empty(), "{:?}", &held[..held.len().min(5)]);
}

/// Every cooked triangle holding each point in plan, with its flags, and
/// what the drive grid and `world_ground` answer there (a probe for the
/// sweep's findings). Usage: `PROBE_REGION=L4RB PROBE_AT=x,y+x,y cargo
/// +nightly test --release --bin pcdrive player_sweep::ground_probe --
/// --ignored --nocapture`.
#[test]
#[ignore]
fn ground_probe() {
    let region = std::env::var("PROBE_REGION").unwrap_or_else(|_| "L4RA".into());
    let region: &'static Region = crate::track_region::for_bundle(&format!("{region}.BUN"));
    let Some(data) = load_region(region) else {
        return;
    };
    let world = RaceWorld::new(&data, &crate::race_barriers::On::none());
    let points = std::env::var("PROBE_AT").unwrap_or_default();
    for point in points.split('+') {
        let v: Vec<f32> = point
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        let [x, y] = v[..] else {
            continue;
        };
        println!("at ({x}, {y}):");
        for (index, t) in world.triangles.iter().enumerate() {
            let Some(h) = crate::surface_height::triangle_height_at_xy(&t.p, [x, y]) else {
                continue;
            };
            println!(
                "  {index} h {h:.2} orig {} flags {:04X} surface {:04X} barrier {} drive {} body {} ground {} n_z {:.2}",
                t.original_collision,
                t.collision_flags,
                t.collision_surface,
                t.barrier,
                t.drive_surface,
                t.body_collision,
                crate::region_geometry::is_original_ground(t),
                crate::vecmath::normalize(crate::vecmath::triangle_normal(&t.p))[2],
            );
        }
        // A collision source's triangles within 15 m, as one box.
        if let Some(source) = std::env::var("PROBE_SOURCE")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
        {
            let mut lo = [f32::INFINITY; 3];
            let mut hi = [f32::NEG_INFINITY; 3];
            let mut count = 0;
            let mut upright = 0;
            for t in world
                .triangles
                .iter()
                .filter(|t| t.collision_source == source)
            {
                if t.p.iter().all(|v| (v[0] - x).hypot(v[1] - y) > 15.0) {
                    continue;
                }
                count += 1;
                if crate::vecmath::normalize(crate::vecmath::triangle_normal(&t.p))[2].abs() < 0.3 {
                    upright += 1;
                }
                for v in &t.p {
                    for k in 0..3 {
                        lo[k] = lo[k].min(v[k]);
                        hi[k] = hi[k].max(v[k]);
                    }
                }
            }
            println!("  source {source}: {count} triangles ({upright} upright) in {lo:?}..{hi:?}");
        }
        let mut hint = None;
        let drivable = data.sections.at_from(&mut hint, [x, y]);
        println!(
            "  drivable {drivable:?}, collision {:?}, resident {:?}",
            drivable.map(|d| data.sections.collision_section(d)),
            drivable.and_then(|d| world.span(data.sections.collision_section(d)))
        );
    }
}

/// The original's ground under `at` nearest `level` within `reach` (the
/// drive grid's triangles: the original's ground alone).
fn ground_near(world: &RaceWorld, at: [f32; 2], level: f32, reach: f32) -> Option<f32> {
    let grid = &world.drive;
    let mut held: Vec<usize> = Vec::new();
    if let Some(cell) = grid.cells.get(&crate::region_geometry::fine_cell(at)) {
        held.extend(cell.iter().copied());
    }
    if let Some(cell) = grid
        .coarse_cells
        .get(&crate::region_geometry::coarse_cell(at))
    {
        held.extend(cell.iter().copied());
    }
    held.extend(grid.global_triangles.iter().copied());
    held.iter()
        .filter_map(|&index| {
            crate::surface_height::triangle_height_at_xy(&world.triangles[index].p, at)
        })
        .filter(|h| (h - level).abs() <= reach)
        .min_by(|a, b| (a - level).abs().total_cmp(&(b - level).abs()))
}

/// Whether one of the original's upright polygons stands across the plan
/// segment from `a` to `b` within the car's height over `floor` (its whole
/// height span, as the circles read the original's fences).
fn original_wall_across(world: &RaceWorld, a: [f32; 2], b: [f32; 2], floor: f32) -> bool {
    let low = [a[0].min(b[0]), a[1].min(b[1])];
    let high = [a[0].max(b[0]), a[1].max(b[1])];
    let mut indices = Vec::new();
    world.collision.gather_original(low, high, &mut indices);
    let crosses = |p: [f32; 2], q: [f32; 2]| {
        let d1 = [b[0] - a[0], b[1] - a[1]];
        let d2 = [q[0] - p[0], q[1] - p[1]];
        let den = d1[0] * d2[1] - d1[1] * d2[0];
        if den.abs() < 1e-9 {
            return false;
        }
        let w = [p[0] - a[0], p[1] - a[1]];
        let t = (w[0] * d2[1] - w[1] * d2[0]) / den;
        let u = (w[0] * d1[1] - w[1] * d1[0]) / den;
        (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
    };
    indices.iter().any(|&index| {
        let t = &world.triangles[index];
        if !t.original_collision {
            return false;
        }
        let min_z = t.p.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let max_z = t.p.iter().map(|v| v[2]).fold(f32::NEG_INFINITY, f32::max);
        if max_z < floor + 0.1 || min_z > floor + 1.45 {
            return false;
        }
        (0..3).any(|k| {
            let p = t.p[k];
            let q = t.p[(k + 1) % 3];
            crosses([p[0], p[1]], [q[0], q[1]])
        })
    })
}

/// Free roam's places where the drawn walls alone stop the car (task 5 of
/// the Author's ruling of 2026-12-10, `drawn_walls`): every drawn wall
/// (a body collision with no original polygon, `drawn_walls::is_drawn_wall`)
/// upright and standing in the car's height over the original's ground on
/// one side of it, with none of the original's polygons across a line from
/// 1.2 m before it to 4 m behind it. Classed by what is behind: the
/// original's ground at the same level (the car drives on into or under
/// the drawn structure, as the original lets it), or none (the car leaves
/// every polygon and the original resets it, `0x604740`). Clustered in 40 m
/// cells, the drawn triangles counted and their main source named by hash.
/// `PROBE_TALL=3` keeps only the faces whose top stands more than that many
/// metres over the ground at their foot (the buildings, not the rails, kerbs
/// and low props), and names what the original has behind each cell's: its
/// ground at the car's level (the car drives on into or under the drawn
/// structure), its ground at another level only (the car falls or climbs
/// onto it), or none (`0x604740` resets the car).
/// Usage: `PROBE_REGION=L4RA [PROBE_TALL=3] cargo +nightly test --release
/// --bin pcdrive player_sweep::drawn_wall_places -- --ignored --nocapture`.
#[test]
#[ignore]
fn drawn_wall_places() {
    let region = std::env::var("PROBE_REGION").unwrap_or_else(|_| "L4RA".into());
    let region: &'static Region = crate::track_region::for_bundle(&format!("{region}.BUN"));
    let Some(data) = load_region(region) else {
        return;
    };
    let world = RaceWorld::new(&data, &crate::race_barriers::On::none());
    let tall: f32 = std::env::var("PROBE_TALL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    // Behind a tall face: the original's ground at another level only.
    let mut other_level: BTreeMap<(i32, i32), usize> = BTreeMap::new();
    let mut short = 0usize;
    const CELL: f32 = 40.0;
    // A cell: its triangles, those with ground behind, those at the edge,
    // their sources and the lowest floor.
    type Cluster = (usize, usize, usize, BTreeMap<u32, usize>, f32);
    let mut cells: BTreeMap<(i32, i32), Cluster> = BTreeMap::new();
    let (mut drawn, mut upright, mut covered, mut floating) = (0usize, 0usize, 0usize, 0usize);
    for t in &world.triangles {
        if !crate::drawn_walls::is_drawn_wall(t) {
            continue;
        }
        drawn += 1;
        let n = crate::vecmath::normalize(crate::vecmath::triangle_normal(&t.p));
        if n[2].abs() >= 0.3 {
            continue;
        }
        upright += 1;
        let h = n[0].hypot(n[1]).max(1e-6);
        let side = [n[0] / h, n[1] / h];
        let min_z = t.p.iter().map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let max_z = t.p.iter().map(|v| v[2]).fold(f32::NEG_INFINITY, f32::max);
        let centre = [
            (t.p[0][0] + t.p[1][0] + t.p[2][0]) / 3.0,
            (t.p[0][1] + t.p[1][1] + t.p[2][1]) / 3.0,
        ];
        // Each side's ground near the face's foot.
        let mut found = None;
        for sign in [1.0f32, -1.0] {
            let near = [
                centre[0] + sign * 1.2 * side[0],
                centre[1] + sign * 1.2 * side[1],
            ];
            let Some(floor) = ground_near(&world, near, min_z, 2.0) else {
                continue;
            };
            // Standing in the car's height over that ground, and more than
            // a kerb.
            if max_z < floor + 0.3 || min_z > floor + 1.45 {
                continue;
            }
            found = Some((sign, near, floor));
            break;
        }
        let Some((sign, near, floor)) = found else {
            floating += 1;
            continue;
        };
        if tall > 0.0 && max_z - floor <= tall {
            short += 1;
            continue;
        }
        let far = [
            centre[0] - sign * 4.0 * side[0],
            centre[1] - sign * 4.0 * side[1],
        ];
        if original_wall_across(&world, near, far, floor) {
            covered += 1;
            continue;
        }
        let behind = [
            centre[0] - sign * 1.5 * side[0],
            centre[1] - sign * 1.5 * side[1],
        ];
        let through = ground_near(&world, behind, floor, 0.6).is_some();
        let key = (
            (centre[0] / CELL).floor() as i32,
            (centre[1] / CELL).floor() as i32,
        );
        let entry = cells
            .entry(key)
            .or_insert((0, 0, 0, BTreeMap::new(), f32::INFINITY));
        entry.0 += 1;
        if through {
            entry.1 += 1;
        } else {
            entry.2 += 1;
        }
        *entry.3.entry(t.collision_source).or_default() += 1;
        entry.4 = entry.4.min(floor);
        if !through && ground_near(&world, behind, floor, 1000.0).is_some() {
            *other_level.entry(key).or_default() += 1;
        }
    }
    if tall > 0.0 {
        println!(
            "{}: faces {tall} m tall or less over their foot left out: {short}",
            region.name
        );
    }
    let alone: usize = cells.values().map(|c| c.0).sum();
    let through: usize = cells.values().map(|c| c.1).sum();
    println!(
        "{}: {} drawn wall triangles, {} upright; {} with no ground at their foot; {} behind one of the original's walls; {} the only wall ({} with the original's ground behind, {} with none), in {} cells of {CELL} m",
        region.name,
        drawn,
        upright,
        floating,
        covered,
        alone,
        through,
        alone - through,
        cells.len()
    );
    let mut list: Vec<_> = cells.into_iter().collect();
    list.sort_by(|a, b| (b.1).1.cmp(&(a.1).1).then((b.1).0.cmp(&(a.1).0)));
    let top: usize = std::env::var("PROBE_TOP")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    for ((cx, cy), (count, through, edge, sources, floor)) in list.into_iter().take(top) {
        let mut by: Vec<_> = sources.into_iter().collect();
        by.sort_by(|a, b| b.1.cmp(&a.1));
        let names: Vec<String> = by
            .iter()
            .take(3)
            .map(|(s, n)| format!("{s:08X} x{n}"))
            .collect();
        let other = other_level.get(&(cx, cy)).copied().unwrap_or(0);
        println!(
            "  ({:.0}, {:.0}) .. +{CELL:.0}: {count} triangles, {through} with ground behind, {edge} at the ground's edge ({other} with the original's ground behind at another level only); floor {floor:.1}; sources {}",
            cx as f32 * CELL,
            cy as f32 * CELL,
            names.join(", ")
        );
    }
}

/// A steady turn on the flat takes the car round as the original's own step
/// takes its 240SX, out of gear, the front wheels held at an angle: the
/// path's bend, the yaw rate over the speed, a second and a half in. The
/// least steering used to be 2.86 degrees, which gave the 1 degree turn at
/// 40 m/s nearly three times its bend.
#[test]
fn a_held_wheel_turns_the_car_as_the_originals() {
    // Degrees, the speed set, the original's bend (1/m).
    const ORIGINAL: [(f32, f32, f32); 5] = [
        (1.0, 20.0, 0.00712),
        (5.0, 20.0, 0.0333),
        (15.0, 20.0, 0.0582),
        (1.0, 40.0, 0.00629),
        (2.0, 40.0, 0.0129),
    ];
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    let car = PlayerCar::load(&globalb, "240SX").expect("the car");
    let mut config = car.configs[&mode_key(Mode::Circuit)].clone();
    config.weight_transfer = true;
    let ground = [Some(-car.ground_offset); 4];
    for (degrees, speed, bend) in ORIGINAL {
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let mut run = |state: &mut VehicleState, input: DriveInput, frames: usize| {
            for _ in 0..frames {
                vita_vehicle::step_over(
                    state,
                    &config,
                    input,
                    ground,
                    &mut |_, _| ground,
                    1.0 / 60.0,
                );
            }
        };
        run(&mut state, DriveInput::default(), 120);
        state.longitudinal_speed = speed;
        for (rotation, wheel) in state.wheel_rotation.iter_mut().zip(&config.wheels) {
            rotation.angular_velocity = speed / wheel.radius;
        }
        let held = DriveInput {
            steer_angle: Some(degrees.to_radians()),
            gear_request: Some(1),
            ..DriveInput::default()
        };
        run(&mut state, held, 90);
        let ours = state.yaw_rate / state.speed();
        println!("{degrees} degrees at {speed} m/s: bend {ours:.5}, the original's {bend:.5}");
        assert!(
            (ours / bend - 1.0).abs() < 0.15,
            "{degrees} degrees at {speed} m/s: {ours} against {bend}"
        );
    }
}

/// A wheel swung side to side at speed: how far the car's yaw swings and how
/// far behind the wheel it runs, as the original's own step answers it.
#[test]
fn a_swung_wheel_is_answered_as_the_originals() {
    // The speed, the wheel's degrees and its period, then the original's yaw
    // rate (degrees a second) and how far behind it runs (degrees).
    const ORIGINAL: [(&str, [(f32, f32, f32, f32, f32); 6]); 2] = [
        (
            "240SX",
            [
                (47.0, 1.0, 1.0, 9.43, 53.0),
                (47.0, 1.0, 2.0, 12.68, 34.0),
                (47.0, 2.0, 2.0, 25.32, 31.0),
                (47.0, 3.0, 2.0, 36.08, 35.0),
                (47.0, 1.0, 4.0, 12.84, 19.0),
                (25.0, 2.0, 2.0, 15.87, 25.0),
            ],
        ),
        (
            "MIATA",
            [
                (47.0, 1.0, 1.0, 10.28, 46.0),
                (47.0, 1.0, 2.0, 12.49, 28.0),
                (47.0, 2.0, 2.0, 25.12, 24.0),
                (47.0, 3.0, 2.0, 35.09, 24.0),
                (47.0, 1.0, 4.0, 12.75, 16.0),
                (25.0, 2.0, 2.0, 17.38, 24.0),
            ],
        ),
    ];
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    for (name, waves) in ORIGINAL {
        let car = PlayerCar::load(&globalb, name).expect("the car");
        let mut config = car.configs[&mode_key(Mode::Circuit)].clone();
        config.weight_transfer = true;
        let ground = [Some(-car.ground_offset); 4];
        for (speed, degrees, period, swing, behind) in waves {
            let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
            let mut step = |state: &mut VehicleState, input: DriveInput| {
                vita_vehicle::step_over(
                    state,
                    &config,
                    input,
                    ground,
                    &mut |_, _| ground,
                    1.0 / 60.0,
                );
            };
            for _ in 0..120 {
                step(&mut state, DriveInput::default());
            }
            state.longitudinal_speed = speed;
            for (rotation, wheel) in state.wheel_rotation.iter_mut().zip(&config.wheels) {
                rotation.angular_velocity = speed / wheel.radius;
            }
            let turn = std::f32::consts::TAU / period;
            let (mut sine, mut cosine, mut count) = (0.0f32, 0.0f32, 0.0f32);
            for frame in 1..=(3.0 * period * 60.0) as usize {
                let at = frame as f32 / 60.0;
                let held = DriveInput {
                    steer_angle: Some(degrees.to_radians() * (turn * at).sin()),
                    gear_request: Some(1),
                    ..DriveInput::default()
                };
                step(&mut state, held);
                if at > period {
                    sine += state.yaw_rate.to_degrees() * (turn * at).sin();
                    cosine += state.yaw_rate.to_degrees() * (turn * at).cos();
                    count += 1.0;
                }
            }
            let ours = 2.0 / count * sine.hypot(cosine);
            let late = -cosine.atan2(sine).to_degrees();
            println!(
                "{name:<6} {speed} m/s, {degrees} deg every {period} s: yaw {ours:.2} deg/s, {late:.0} behind; the original's {swing:.2}, {behind:.0}"
            );
            assert!(
                (ours / swing - 1.0).abs() < 0.12 && (late - behind).abs() < 10.0,
                "{name} at {speed} m/s, {degrees} degrees every {period} s"
            );
        }
    }
}

/// A steady corner at a drag's speed on the throttle: the car on the record
/// a circuit and a drag build it turns as the original's own step turns it
/// on the same record, so a racer that runs wide in a drag's long bend runs
/// as wide as the original's.
#[test]
fn a_corner_at_speed_turns_as_the_originals() {
    const DEGREES: [f32; 3] = [2.0, 3.5, 5.2];
    // The original's yaw rate at each angle (degrees a second), on the
    // circuit's record and on the drag's.
    const ORIGINAL: [(&str, [f32; 3], [f32; 3]); 3] = [
        ("240SX", [25.26, 32.10, 35.20], [26.97, 34.82, 38.30]),
        ("PEUGOT", [24.93, 30.63, 30.35], [27.09, 35.88, 35.65]),
        ("MIATA", [25.62, 35.83, 39.52], [26.67, 34.70, 40.06]),
    ];
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    for (name, circuit, drag) in ORIGINAL {
        let car = PlayerCar::load(&globalb, name).expect("the car");
        for (mode, rates, most) in [(Mode::Circuit, circuit, 0.13), (Mode::Drag, drag, 0.07)] {
            let mut config = car.configs[&mode_key(mode)].clone();
            config.weight_transfer = true;
            let ground = [Some(-car.ground_offset); 4];
            for (degrees, rate) in DEGREES.into_iter().zip(rates) {
                let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
                let mut step = |state: &mut VehicleState, input: DriveInput| {
                    vita_vehicle::step_over(
                        state,
                        &config,
                        input,
                        ground,
                        &mut |_, _| ground,
                        1.0 / 60.0,
                    );
                };
                for _ in 0..120 {
                    step(&mut state, DriveInput::default());
                }
                state.longitudinal_speed = 46.0;
                for (rotation, wheel) in state.wheel_rotation.iter_mut().zip(&config.wheels) {
                    rotation.angular_velocity = 46.0 / wheel.radius;
                }
                for _ in 0..120 {
                    let held = DriveInput {
                        throttle: 0.93,
                        steer_angle: Some(degrees.to_radians()),
                        gear_request: Some(6),
                        ..DriveInput::default()
                    };
                    step(&mut state, held);
                }
                let ours = state.yaw_rate.to_degrees();
                println!(
                    "{name:<6} {mode:?} {degrees} deg: {ours:.2} deg/s, the original's {rate:.2}"
                );
                assert!(
                    (ours / rate - 1.0).abs() < most,
                    "{name} {mode:?} at {degrees} degrees"
                );
            }
        }
    }
}

/// A racer's driver through lane changes at speed, on the flat: its path
/// laid as a drag's request lays it (3 m across at 0.151 a metre, a node
/// every 15 m), each change `every` metres after the last. Its speed and
/// where it is across the road each frame from the first change.
fn lane_changes(car: &PlayerCar, times: usize, every: f32) -> Vec<(f32, f32)> {
    use crate::ai_racer;
    const NODE: f32 = 15.0;
    const FIRST: f32 = 1500.0;
    let mut config = car.configs[&mode_key(Mode::Circuit)].clone();
    config.weight_transfer = true;
    let ground = [Some(-car.ground_offset); 4];
    let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
    let mut step = |state: &mut VehicleState, input: DriveInput| {
        vita_vehicle::step_over(
            state,
            &config,
            input,
            ground,
            &mut |_, _| ground,
            1.0 / 60.0,
        );
    };
    for _ in 0..120 {
        step(&mut state, DriveInput::default());
    }
    state.longitudinal_speed = 40.0;
    for (rotation, wheel) in state.wheel_rotation.iter_mut().zip(&config.wheels) {
        rotation.angular_velocity = 40.0 / wheel.radius;
    }
    let mut driver = crate::ai_driver::Driver::new(1.0);
    let mut laid: Vec<f32> = Vec::new();
    let mut asked = 0.0f32;
    let mut out = Vec::new();
    let mut from = None;
    let mut place = [0.0f32; 2];
    for frame in 1..60 * 60 {
        let now = frame as f32 / 60.0;
        let position = [place[0], place[1], state.z];
        let wanted = if position[0] < FIRST {
            0.0
        } else {
            let k = ((position[0] - FIRST) / every) as usize;
            if k.min(times - 1) % 2 == 1 {
                0.0
            } else {
                3.0
            }
        };
        let first = (position[0] / NODE).max(0.0) as usize;
        if wanted != asked {
            asked = wanted;
            laid.truncate(first + 1);
        }
        while laid.len() < first + 20 {
            let y = laid.last().copied().unwrap_or(0.0);
            laid.push(y + (asked - y).clamp(-0.151 * NODE, 0.151 * NODE));
        }
        let mut path = crate::ai_route::Path::default();
        path.nodes = (first..first + 19)
            .map(|k| [k as f32 * NODE, laid[k], position[2]])
            .collect();
        let v = state.world_velocity();
        let body = [state.heading.cos(), state.heading.sin()];
        let speed = v[0].hypot(v[1]);
        let heading = crate::ai_planner::heading16(body[0], body[1]);
        let plan = crate::ai_route::PlanCar {
            position,
            velocity: [v[0], v[1], 0.0],
            body,
            heading,
            signed_speed: state.longitudinal_speed,
            speed,
            half_width: 0.9,
            half_length: 2.2,
            child: true,
        };
        let point = crate::ai_route::target(&mut path, &plan, 1, 3, 0.0, -1.0).point;
        let lateral = ai_racer::path_lateral(&path.nodes, position);
        let word = |x: f32, y: f32| i64::from(crate::ai_planner::heading16(x, y));
        let driven = driver.frame(&crate::ai_driver::DriverInput {
            frame: crate::ai_steering::Frame {
                tick: 4000 + (now * 4000.0) as u32,
                dt: 1.0 / 60.0,
                mover: 1,
                controller: 3,
                speed,
                forward: state.longitudinal_speed,
                target_word: word(point[0] - position[0], point[1] - position[1]),
                body_word: i64::from(heading),
                velocity_word: word(v[0], v[1]),
                lateral_word: word(5.0, lateral as f32),
                slip: state.slip_angle,
                drag: true,
                ..crate::ai_steering::Frame::default()
            },
            target: 1000.0,
            traction_contact: true,
            descriptor: 2,
            enabled: true,
            stage: 4,
            timer_band: 0,
            contact: None,
            traction: true,
            pairs: std::array::from_fn(|k| {
                let w = &state.wheels[k];
                (
                    w.longitudinal_slip,
                    w.contact_speed * w.slip_angle.tan().clamp(-10.0, 10.0),
                )
            }),
        });
        if position[0] >= FIRST {
            let from = *from.get_or_insert(now);
            if now - from >= 8.0 {
                break;
            }
            out.push((speed, position[1]));
        }
        step(&mut state, ai_racer::drive_input(&driven, false));
        let moved = state.origin_velocity(config.yaw_centre());
        place[0] += moved[0] / 60.0;
        place[1] += moved[1] / 60.0;
    }
    out
}

/// A racer's lane changes in a drag: the original's own driver on its own car
/// overshoots each lane and swings back, and ours does by no more. The
/// furthest out and the furthest back, in metres, for a 3 m change, one back
/// again after 100 m, and three 80 m apart.
#[test]
fn a_racers_lane_changes_run_as_the_originals() {
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    let car = PlayerCar::load(&globalb, "240SX").expect("the car");
    for (times, every, most, least, near) in [
        (1, 1e9, 3.71, 0.0, 0.2),
        (2, 100.0, 3.71, -0.49, 0.2),
        (3, 80.0, 4.37, -1.30, 0.9),
    ] {
        let run = lane_changes(&car, times, every);
        let out = run.iter().map(|&(_, y)| y).fold(f32::MIN, f32::max);
        let back = run.iter().map(|&(_, y)| y).fold(f32::MAX, f32::min);
        println!(
            "{times} change(s) at {:.1} m/s: out {out:.2}, back {back:.2}; the original's {most:.2}, {least:.2}",
            run[0].0
        );
        assert!(
            out > 3.0 && (out - most).abs() < near && (back - least).abs() < near,
            "{times} change(s)"
        );
    }
}

/// A full-throttle pull from 10 m/s in the automatic runs as the original's
/// own step: when each speed is reached, counted from 12 m/s, for three
/// stock cars.
#[test]
fn a_rolling_pull_runs_as_the_originals() {
    // The car, then a speed and the original's seconds to it.
    const ORIGINAL: [(&str, [(f32, f32); 8]); 3] = [
        (
            "240SX",
            [
                (15.0, 0.63),
                (20.0, 2.50),
                (25.0, 4.27),
                (30.0, 6.82),
                (35.0, 9.55),
                (40.0, 13.38),
                (45.0, 17.68),
                (50.0, 23.43),
            ],
        ),
        (
            "MIATA",
            [
                (15.0, 0.75),
                (20.0, 2.88),
                (25.0, 4.90),
                (30.0, 7.77),
                (35.0, 10.83),
                (40.0, 15.03),
                (45.0, 19.95),
                (50.0, 25.95),
            ],
        ),
        (
            "SKYLINE",
            [
                (15.0, 0.48),
                (20.0, 1.37),
                (25.0, 2.58),
                (30.0, 3.95),
                (35.0, 5.70),
                (40.0, 7.63),
                (45.0, 9.95),
                (50.0, 12.80),
            ],
        ),
    ];
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    for (name, marks) in ORIGINAL {
        let car = PlayerCar::load(&globalb, name).expect("the car");
        let mut config = car.configs[&mode_key(Mode::Circuit)].clone();
        config.weight_transfer = true;
        let ground = [Some(-car.ground_offset); 4];
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let gas = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        let mut step = |state: &mut VehicleState, input: DriveInput| {
            vita_vehicle::step_over(
                state,
                &config,
                input,
                ground,
                &mut |_, _| ground,
                1.0 / 60.0,
            );
        };
        for _ in 0..120 {
            step(&mut state, DriveInput::default());
        }
        state.longitudinal_speed = 10.0;
        for (rotation, wheel) in state.wheel_rotation.iter_mut().zip(&config.wheels) {
            rotation.angular_velocity = 10.0 / wheel.radius;
        }
        let mut from = None;
        let mut next = marks.iter().peekable();
        let mut gear = state.drive_train.gear;
        for frame in 0..60 * 60 {
            step(&mut state, gas);
            let now = frame as f32 / 60.0;
            if state.drive_train.gear != gear {
                println!(
                    "  {name} gear {gear} -> {} at {:.1} m/s, {now:.2} s",
                    state.drive_train.gear, state.longitudinal_speed
                );
                gear = state.drive_train.gear;
            }
            if now > 0.6 && from.is_none() && state.longitudinal_speed >= 12.0 {
                from = Some(now);
            }
            let Some(from) = from else { continue };
            while let Some((speed, seconds)) = next.next_if(|m| state.longitudinal_speed >= m.0) {
                let ours = now - from;
                println!("{name} {speed} m/s after {ours:.2} s, the original {seconds:.2}");
                assert!(
                    (ours - seconds).abs() < 0.12 + 0.02 * seconds,
                    "{name} {speed} m/s after {ours:.2} s, the original {seconds:.2}"
                );
            }
        }
        assert!(next.next().is_none(), "{name} never got there");
    }
}
