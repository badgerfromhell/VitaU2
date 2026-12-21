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
//! prints every event's place). The cook is `../vita-build/cooked-v24`
//! (Region D's `cooked-v24-regiond`) and the game `../nfsu2/`, beside the
//! checkout; a race whose region has no cook there is left out.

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

fn mode_key(mode: Mode) -> u8 {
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

/// The player's car through one race: `race` on `world`, the circles
/// meeting the drawn walls when `drawn_walls`.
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
            vita_vehicle::step(&mut vehicle, &config, input, heights, FRAME / STEPS as f32);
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
        let body = crate::overturn_reset::Body::of(
            vehicle.pitch,
            vehicle.roll,
            [
                vehicle.longitudinal_speed,
                vehicle.lateral_speed,
                vehicle.vertical_speed,
            ],
            [vehicle.yaw_rate, vehicle.pitch_rate, vehicle.roll_rate],
        );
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
            let (p, way) = line.at_lane(ahead, lane);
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
    Some([
        drive_race(
            car, &world, true, race, &track, &line, setup.mode, pace, trace,
        ),
        drive_race(
            car, &world, false, race, &track, &line, setup.mode, pace, trace,
        ),
    ])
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
