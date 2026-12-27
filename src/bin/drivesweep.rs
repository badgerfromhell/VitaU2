//! How does every car drive? For each player car, stock, at each level of
//! every performance package, with each unique part and with every tuning
//! setting at both ends, the car is built by the port's own code
//! (`car_upgrades`, `car_tuning`, `player_physics::car_vehicle_config`, as
//! `main.rs` builds it) and driven by the port's own step
//! (`vita_vehicle::step` at `physics_step`'s steps, `human_pedals`), and
//! asked:
//!
//! - `--only build`: whether what the physics is handed is the record's
//!   (mass, tensor, torque with the turbo's, gearbox, grips, brakes, aero,
//!   nitrous), and what each part moves of it;
//! - `--only drive`: 0 to 100 and 160 km/h, 400 m, the top speed and its
//!   gear, 100 to 0 km/h, a steady corner's grip, beside the dyno's times
//!   and the shop's bars;
//! - `--only state`: the automatic and the manual, the limiter, reverse,
//!   neutral, a blown engine, standing on slopes, a jump;
//! - `--only long`: a long drive of changing pedals and steering at frames of
//!   16 to 100 ms, nothing infinite or running away;
//! - `--only frames`: the same drive at 60, 30, 20 and 10 frames a second.
//!
//! Usage: `drivesweep [--only build,drive,state,long,frames] [--csv FILE]
//! [CAR ...]`, from the folder holding `nfsu2/`.

#![allow(dead_code)]

// modules
#[path = "../accel_trans.rs"]
mod accel_trans;
#[path = "../aems.rs"]
mod aems;
#[path = "../aems_data.rs"]
mod aems_data;
#[path = "../ai_actions.rs"]
mod ai_actions;
#[path = "../ai_alternative.rs"]
mod ai_alternative;
#[path = "../ai_belt.rs"]
mod ai_belt;
#[path = "../ai_chase.rs"]
mod ai_chase;
#[path = "../ai_collection.rs"]
mod ai_collection;
#[path = "../ai_controller.rs"]
mod ai_controller;
#[path = "../ai_driver.rs"]
mod ai_driver;
#[path = "../ai_driver_tables.rs"]
mod ai_driver_tables;
#[path = "../ai_mellow.rs"]
mod ai_mellow;
#[path = "../ai_nitrous.rs"]
mod ai_nitrous;
#[path = "../ai_opponent_car.rs"]
mod ai_opponent_car;
#[path = "../ai_pace.rs"]
mod ai_pace;
#[path = "../ai_planner.rs"]
mod ai_planner;
#[path = "../ai_planner_tables.rs"]
mod ai_planner_tables;
#[path = "../ai_racer.rs"]
mod ai_racer;
#[path = "../ai_route.rs"]
mod ai_route;
#[path = "../ai_steering.rs"]
mod ai_steering;
#[path = "../ai_test_race.rs"]
mod ai_test_race;
#[path = "../car_aero.rs"]
mod car_aero;
#[path = "../car_audio.rs"]
mod car_audio;
#[path = "../car_body.rs"]
mod car_body;
#[path = "../car_carbon.rs"]
mod car_carbon;
#[path = "../car_contact.rs"]
mod car_contact;
#[path = "../car_damage.rs"]
mod car_damage;
#[path = "../car_decals.rs"]
mod car_decals;
#[path = "../car_draft.rs"]
mod car_draft;
#[path = "../car_driveline.rs"]
mod car_driveline;
#[path = "../car_dyno.rs"]
mod car_dyno;
#[path = "../car_hood.rs"]
mod car_hood;
#[path = "../car_hull.rs"]
mod car_hull;
#[path = "../car_hydraulics.rs"]
mod car_hydraulics;
#[path = "../car_launch_grip.rs"]
mod car_launch_grip;
#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_lod.rs"]
mod car_lod;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_nitrous.rs"]
mod car_nitrous;
#[path = "../car_openings.rs"]
mod car_openings;
#[path = "../car_paint.rs"]
mod car_paint;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_rating.rs"]
mod car_rating;
#[path = "../car_ratings.rs"]
mod car_ratings;
#[path = "../car_rims.rs"]
mod car_rims;
#[path = "../car_shadow.rs"]
mod car_shadow;
#[path = "../car_surface.rs"]
mod car_surface;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_trunk_audio.rs"]
mod car_trunk_audio;
#[path = "../car_tuning.rs"]
mod car_tuning;
#[path = "../car_tyre.rs"]
mod car_tyre;
#[path = "../car_upgrades.rs"]
mod car_upgrades;
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../career.rs"]
mod career;
#[path = "../career_field.rs"]
mod career_field;
#[path = "../career_race.rs"]
mod career_race;
#[path = "../cash_hud.rs"]
mod cash_hud;
#[path = "../chassis_contact.rs"]
mod chassis_contact;
#[path = "../chassis_ground.rs"]
mod chassis_ground;
#[path = "../chassis_simplex.rs"]
mod chassis_simplex;
#[path = "../drag_lanes.rs"]
mod drag_lanes;
#[path = "../drag_rules.rs"]
mod drag_rules;
#[path = "../drawn_walls.rs"]
mod drawn_walls;
#[path = "../drivable_sections.rs"]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../dyno.rs"]
mod dyno;
#[path = "../dyno_hold.rs"]
mod dyno_hold;
#[path = "../dyno_run.rs"]
mod dyno_run;
#[path = "../dyno_setup.rs"]
mod dyno_setup;
#[path = "../engine_audio.rs"]
mod engine_audio;
#[path = "../feng.rs"]
mod feng;
#[path = "../fork_join.rs"]
mod fork_join;
#[path = "../front_end.rs"]
mod front_end;
#[path = "../g_meter.rs"]
mod g_meter;
#[path = "../gear_change.rs"]
mod gear_change;
#[path = "../geometry_pieces.rs"]
mod geometry_pieces;
#[path = "../human_pedals.rs"]
mod human_pedals;
#[path = "../language.rs"]
mod language;
#[path = "../movie_player.rs"]
mod movie_player;
#[path = "../movie_queue.rs"]
mod movie_queue;
#[path = "../music_tap.rs"]
mod music_tap;
#[path = "../native_math.rs"]
mod native_math;
#[path = "../nis_cars.rs"]
mod nis_cars;
#[path = "../nis_frames.rs"]
mod nis_frames;
#[path = "../nis_mover.rs"]
mod nis_mover;
#[path = "../no_ground.rs"]
mod no_ground;
#[path = "../original_ground.rs"]
mod original_ground;
#[path = "../pad_bindings.rs"]
mod pad_bindings;
#[path = "../physics_step.rs"]
mod physics_step;
#[path = "../player_car.rs"]
mod player_car;
#[path = "../player_physics.rs"]
mod player_physics;
#[path = "../props.rs"]
mod props;
#[path = "../quick_race.rs"]
mod quick_race;
#[path = "../race_board.rs"]
mod race_board;
#[path = "../race_hud.rs"]
mod race_hud;
#[path = "../race_knockout.rs"]
mod race_knockout;
#[path = "../race_modes.rs"]
mod race_modes;
#[path = "../race_route.rs"]
mod race_route;
#[path = "../rear_zones.rs"]
mod rear_zones;
#[path = "../region_geometry.rs"]
mod region_geometry;
#[path = "../reset_ghost.rs"]
mod reset_ghost;
#[path = "../reverb_fx.rs"]
mod reverb_fx;
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../shops.rs"]
mod shops;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../sms_data.rs"]
mod sms_data;
#[path = "../sound_bank.rs"]
mod sound_bank;
#[path = "../sound_tables.rs"]
mod sound_tables;
#[path = "../stability_control.rs"]
mod stability_control;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../test_panel.rs"]
mod test_panel;
#[path = "../test_track.rs"]
mod test_track;
#[path = "../traffic.rs"]
mod traffic;
#[path = "../traffic_avoid.rs"]
mod traffic_avoid;
#[path = "../traffic_collection.rs"]
mod traffic_collection;
#[path = "../traffic_drag.rs"]
mod traffic_drag;
#[path = "../traffic_driver.rs"]
mod traffic_driver;
#[path = "../traffic_horn.rs"]
mod traffic_horn;
#[path = "../traffic_junction.rs"]
mod traffic_junction;
#[path = "../traffic_lanes.rs"]
mod traffic_lanes;
#[path = "../traffic_race.rs"]
mod traffic_race;
#[path = "../traffic_struck.rs"]
mod traffic_struck;
#[path = "../vecmath.rs"]
mod vecmath;
#[path = "../vita_vehicle.rs"]
mod vita_vehicle;
#[path = "../voice_pool.rs"]
mod voice_pool;
#[path = "../wall_contact.rs"]
mod wall_contact;
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;
// end of modules

use car_upgrades::{Category, Fitted, Levels, Shop, PART_COUNT, RECORD_BYTES};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use vita_vehicle::{DriveInput, VehicleConfig, VehicleState};

/// One frame at 60 fps.
const FRAME: f32 = 1.0 / 60.0;

/// The gizmo handling is the asset's; what the physics takes besides comes
/// from the bundle.
struct Car {
    name: String,
    index: usize,
    asset: player_car::PlayerCarAsset,
}

/// A build: what was fitted, its record in the original's form and the
/// physics' car.
struct Build {
    label: String,
    fitted: Fitted,
    /// The runtime's form of the record.
    record: Vec<u8>,
    config: VehicleConfig,
    nitrous: car_nitrous::Setup,
}

fn f(record: &[u8], at: usize) -> f32 {
    record
        .get(at..at + 4)
        .map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn gearbox(fitted: &Fitted) -> usize {
    match fitted.gearbox_tier() {
        tier @ 1..=3 => 0x420 + 0x40 * tier,
        _ => 0x2C0,
    }
}

/// As `main.rs`'s `car_info_at`, `car_vehicle_config` and `nitrous_setup`
/// build the player's car.
fn build(globalb: &[u8], car: &mut Car, label: &str, fitted: Fitted) -> Build {
    let bundle = fitted
        .is_upgraded()
        .then(|| car_upgrades::upgraded_bundle(globalb, &car.name, &fitted))
        .flatten();
    let bytes = bundle.as_deref().unwrap_or(globalb);
    let at = car_suspension::find_record(bytes, &car.name).expect("a record");
    let record = bytes[at..at + RECORD_BYTES].to_vec();
    car.asset.handling = gizmo_nfs::globalb::find_car(bytes, &car.name).expect("its handling");
    let mut config =
        player_physics::car_vehicle_config(&car.asset, &car.name, Some(globalb), Some(&fitted));
    config.drift = config.drift.map(|drift| drift.entrant(1, 0));
    Build {
        label: label.to_string(),
        nitrous: car_nitrous::Setup::find(bytes, &car.name).unwrap_or_default(),
        fitted,
        record,
        config,
    }
}

/// Everything the sweep fits: each package at each level alone, all of them
/// at each level, each unique part alone and over the full car, and every
/// tuning setting the full car offers at both ends.
fn builds(globalb: &[u8], shop: &Shop, table: &car_tuning::Table, car: &mut Car) -> Vec<Build> {
    let mut out = Vec::new();
    let mut add = |car: &mut Car, label: String, fitted: Fitted| {
        out.push(build(globalb, car, &label, fitted));
    };
    let stock = shop.fit_parts([false; PART_COUNT]);
    add(car, "stock".into(), stock.clone());
    for category in Category::ALL {
        for level in 1..=3 {
            let mut levels = Levels::default();
            levels.set(category, level);
            add(car, format!("{}{level}", category.log()), shop.fit(&levels));
        }
    }
    let all = |level: usize| {
        let mut levels = Levels::default();
        for category in Category::ALL {
            levels.set(category, level);
        }
        shop.fit(&levels)
    };
    for level in 1..=3 {
        add(car, format!("all{level}"), all(level));
    }
    for id in 0..PART_COUNT {
        let mut parts = [false; PART_COUNT];
        parts[id] = true;
        add(car, format!("part{id}"), shop.fit_parts(parts));
    }
    for unique in 0..car_upgrades::UNIQUE_FLAGS as u8 {
        add(
            car,
            format!("unique{unique}"),
            stock.clone().with_unique(&[unique]),
        );
        add(
            car,
            format!("all3+unique{unique}"),
            all(3).with_unique(&[unique]),
        );
    }
    add(
        car,
        "all3+uniques".into(),
        all(3).with_unique(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
    );
    for mode in [
        test_track::Mode::Drag,
        test_track::Mode::Drift,
        test_track::Mode::StreetX,
    ] {
        for (name, fitted) in [("stock", stock.clone()), ("all3", all(3))] {
            add(
                car,
                format!("{name}+{mode:?}"),
                fitted.with_race(Some(mode)),
            );
        }
    }
    let full = all(3);
    let tuner = car_tuning::Tuner::for_car(globalb, &car.name, &full, car_tuning::Setup::default());
    let _ = table;
    if let Some(tuner) = tuner {
        for setting in 0..car_tuning::SETTING_COUNT {
            if !tuner.available(setting) {
                continue;
            }
            for (end, byte) in [("lo", 0u8), ("hi", 200u8)] {
                let mut setup = car_tuning::Setup::default();
                set(&mut setup, setting, byte);
                add(
                    car,
                    format!(
                        "all3+{}:{end}",
                        car_tuning::SETTING_NAMES[setting].replace(' ', "_")
                    ),
                    full.clone().with_tuning(Some(setup)),
                );
            }
        }
    }
    out
}

fn set(setup: &mut car_tuning::Setup, setting: usize, byte: u8) {
    let points = if setting >= car_tuning::ECU_CURVE {
        car_tuning::CURVE_POINTS
    } else {
        1
    };
    let first = match setting {
        car_tuning::ECU_CURVE => car_tuning::SCALAR_COUNT,
        car_tuning::TURBO_CURVE => car_tuning::SCALAR_COUNT + car_tuning::CURVE_POINTS,
        k => k,
    };
    for byte_at in &mut setup.0[first..first + points] {
        *byte_at = byte;
    }
}

/// What the physics was handed against the record the parts made: the
/// original's `0x5B4DC0` form of it (`car_tuning::original_form`).
fn check_build(b: &Build, stock: &[u8]) -> Vec<String> {
    let mut wrong = Vec::new();
    let original = car_tuning::original_form(&b.record, b.fitted.gearbox_tier());
    let c = &b.config;
    let mut same = |what: &str, got: f32, want: f32| {
        if (got - want).abs() > 1.0e-4 * want.abs().max(1.0e-3) {
            wrong.push(format!("{what} {got} for {want}"));
        }
    };
    let mass = f(&original, 0x220);
    same("mass", c.mass / 1000.0, mass);
    match &c.rigid {
        Some(rigid) => {
            same("rigid mass", rigid.mass, mass);
            for k in 0..3 {
                same("cog", rigid.cog[k], f(&original, 0x110 + 4 * k));
            }
            // `0x5AC4F0`'s tail: the box's tensor of the mass the parts
            // leave, before the unique weight's bonus.
            let d: Vec<f32> = (0..3).map(|k| f(&original, 0x224 + 4 * k)).collect();
            let before = if b.fitted.unique[0] {
                mass / (1.0 - f(stock, 0x3C0))
            } else {
                mass
            };
            let box_of = |a: f32, b: f32| (a * a + b * b) * before / 12.0;
            same("roll inertia", rigid.inertia[0], box_of(d[1], d[2]));
            same("pitch inertia", rigid.inertia[1], box_of(d[0], d[2]));
            same("yaw inertia", rigid.inertia[2], box_of(d[0], d[1]));
        }
        None => same("no rigid", 0.0, 1.0),
    }
    if let Some(ch) = &c.chassis {
        same(
            "chassis yaw",
            ch.yaw_inertia,
            c.rigid.map_or(0.0, |r| r.inertia[2]),
        );
        same("grounded yaw", ch.yaw_inertia_grounded, f(&original, 0x270));
        same("engine inertia", ch.engine_inertia, f(&original, 0x30C));
        same("steering", ch.steering, f(&original, 0x380));
        same("brake", ch.brake, f(&original, 0x384));
        same("handbrake", ch.handbrake, f(&original, 0x388));
        same("brake share", ch.brake_rear_share, f(&original, 0x38C));
        same("governor", ch.governor, f(&original, 0x3A0));
    }
    let grip = vita_vehicle::grip_base(c.drift.is_some());
    for (axle, base) in [(0usize, 0x1E0usize), (1, 0x200)] {
        same("grip", c.grip[axle], f(&original, base + 0xC) * grip);
        same(
            "slide",
            c.sliding_grip[axle],
            f(&original, base + 0x10) * grip,
        );
    }
    if let Some(d) = &c.driveline {
        for k in 0..9 {
            same(
                "torque",
                d.torque_curve[k] / 1000.0,
                f(&original, 0x310 + 4 * k),
            );
        }
        for k in 0..3 {
            same(
                "engine brake",
                d.engine_braking[k] / 1000.0,
                f(&original, 0x358 + 4 * k),
            );
        }
        let rpm = car_driveline::RAD_S_TO_RPM;
        same("idle", d.idle * rpm, f(&original, 0x300));
        same("redline", d.redline * rpm, f(&original, 0x304));
        same("limiter", d.limit * rpm, f(&original, 0x308));
        same("rear bias", d.rear_bias, f(&original, 0x2D0));
        same("config bias", c.rear_drive, f(&original, 0x2D0));
        if d.rear_bias < 0.999 {
            same("front final", d.final_drive_front, f(&original, 0x2C8));
        }
        if d.rear_bias > 0.001 {
            same("rear final", d.final_drive_rear, f(&original, 0x2CC));
        }
        for (k, ratio) in d.gear_ratios.iter().enumerate() {
            same("ratio", ratio.abs(), f(&original, 0x2E0 + 4 * k).abs());
        }
        same("clutch", d.clutch_stiffness / 1000.0, f(&original, 0x2D4));
        same("shift speed", d.shift_speed, f(&original, 0x2DC));
    }
    if let Some(aero) = &c.aero {
        same("drag", aero.drag, f(&original, 0x370));
        same("front lift", aero.front, f(&original, 0x374));
        same("rear lift", aero.rear, f(&original, 0x378));
        same("preload", aero.preload, f(&original, 0x37C));
    }
    same("nitrous seconds", b.nitrous.capacity, f(&original, 0x3B0));
    same("nitrous factor", b.nitrous.factor, f(&original, 0x3BC));
    for (axle, base) in [(0usize, 0x280usize), (1, 0x2A0)] {
        if let Some(s) = c.axle_suspension.map(|s| s[axle]) {
            for (k, lane) in [
                s.progressive,
                s.rate,
                s.damper_positive,
                s.damper_negative,
                s.anti_roll,
                s.travel_max,
                s.travel_min,
            ]
            .into_iter()
            .enumerate()
            {
                same("axle", lane, f(&original, base + 4 * k));
            }
        }
    }
    wrong
}

/// The original's record of the same parts, each step as `0x5B4DC0` runs
/// it over the original's form (the tier's gearbox at `+0x2C0`, the turbo in
/// the torque): the unique parts' bonuses on that form.
fn unique_flags_apply(b: &Build, plain: &[u8], stock: &[u8]) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut want = car_tuning::original_form(plain, b.fitted.gearbox_tier());
    car_upgrades::unique_bonuses(&mut want, stock, &b.fitted.unique, false);
    let got = car_tuning::original_form(&b.record, b.fitted.gearbox_tier());
    for at in (0x110..0x3C0).step_by(4) {
        let (g, w) = (f(&got, at), f(&want, at));
        if (g - w).abs() > 1.0e-4 * w.abs().max(1.0e-3) {
            wrong.push(format!("+{at:X} {g} for {w}"));
        }
    }
    wrong
}

/// The car on a floor `ground(x, y)`, driven frame by frame.
struct Drive<'a> {
    config: &'a VehicleConfig,
    state: VehicleState,
    position: [f32; 2],
    pedals: human_pedals::Pedals,
    mode: human_pedals::Mode,
    nitrous: f32,
    class: u8,
    ground: Box<dyn Fn(f32, f32) -> f32 + 'a>,
    distance: f32,
    shift: i32,
    handbrake: f32,
    steer: f32,
    steer_angle: Option<f32>,
    held: bool,
    /// The road's rise a metre to the car's right.
    bank: f32,
}

impl<'a> Drive<'a> {
    fn new(config: &'a VehicleConfig, ground: Box<dyn Fn(f32, f32) -> f32 + 'a>) -> Self {
        let mut drive = Drive {
            config,
            state: VehicleState::at(ground(0.0, 0.0), 0.0, config.idle_rpm),
            position: [0.0; 2],
            pedals: human_pedals::Pedals::default(),
            mode: human_pedals::Mode::default(),
            nitrous: 0.0,
            class: 3,
            ground,
            distance: 0.0,
            shift: 0,
            handbrake: 0.0,
            steer: 0.0,
            steer_angle: None,
            held: false,
            bank: 0.0,
        };
        // Settled on its wheels, along the ground under it.
        let wheels = config.wheels;
        let at = |index: usize| (drive.ground)(wheels[index].x, wheels[index].y);
        let rise = (at(0) - at(2)) / (wheels[0].x - wheels[2].x);
        drive.state.pitch = rise.atan();
        drive.handbrake = 1.0;
        for _ in 0..120 {
            drive.frame(0.0, 0.0, FRAME);
        }
        drive.handbrake = 0.0;
        drive.state.longitudinal_speed = 0.0;
        drive.state.lateral_speed = 0.0;
        drive.position = [0.0; 2];
        drive.distance = 0.0;
        drive
    }

    fn frame(&mut self, accel: f32, brake: f32, dt: f32) {
        let out = self.pedals.frame(
            human_pedals::Pad {
                accel,
                brake,
                handbrake: self.handbrake,
            },
            human_pedals::Car {
                speed: self.state.longitudinal_speed,
                yaw_rate: self.state.yaw_rate,
                neutral: self.state.drive_train.gear == 1,
                rpm: self.state.engine_rpm,
                idle_rpm: self.config.idle_rpm,
            },
            self.mode,
            dt,
        );
        let mut input = DriveInput {
            throttle: out.gas,
            brake_reverse: out.brake,
            steer: self.steer,
            handbrake: out.handbrake,
            handbrake_clutch: true,
            nitrous: self.nitrous,
            manual: self.mode.manual,
            shift: std::mem::take(&mut self.shift),
            drag: self.mode.drag,
            drag_class: Some(self.class),
            steer_angle: self.steer_angle,
            held: self.held,
            gear_request: Some(out.request),
            ..DriveInput::default()
        };
        let (steps, h) = physics_step::plan(dt);
        for _ in 0..steps {
            let (sin, cos) = self.state.heading.sin_cos();
            let (position, config, bank) = (self.position, self.config, self.bank);
            let road = &self.ground;
            let mut under = |moved: [f32; 2]| {
                std::array::from_fn(|index| {
                    let wheel = config.wheels[index];
                    let x = position[0] + moved[0] + cos * wheel.x - sin * wheel.y;
                    let y = position[1] + moved[1] + sin * wheel.x + cos * wheel.y;
                    Some(road(x, y) - bank * wheel.y)
                })
            };
            let heights = under([0.0; 2]);
            vita_vehicle::step_over(
                &mut self.state,
                config,
                input,
                heights,
                &mut |_, moved| under(moved),
                h,
            );
            input.shift = 0;
            let v = self.state.origin_velocity(self.config.yaw_centre());
            self.position[0] += v[0] * h;
            self.position[1] += v[1] * h;
            self.distance += v[0].hypot(v[1]) * h;
        }
    }

    fn sane(&self) -> bool {
        let s = &self.state;
        [
            s.longitudinal_speed,
            s.lateral_speed,
            s.vertical_speed,
            s.yaw_rate,
            s.pitch,
            s.roll,
            s.heading,
            s.z,
            s.engine_rpm,
        ]
        .iter()
        .all(|v| v.is_finite())
            && s.speed() < 150.0
            && s.wheel_rotation
                .iter()
                .all(|w| w.angular_velocity.is_finite() && w.angular_velocity.abs() < 2000.0)
    }
}

/// A launch: seconds to 100 and 160 km/h, to 400 m and the speed there.
#[derive(Clone, Copy, Debug, Default)]
struct Launch {
    to_100: f32,
    to_160: f32,
    quarter: f32,
    quarter_speed: f32,
    top: f32,
    top_gear: usize,
    gears: usize,
    rpm: f32,
}

fn launch(config: &VehicleConfig, class: u8, seconds: f32) -> Launch {
    let mut drive = Drive::new(config, Box::new(|_, _| 0.0));
    drive.class = class;
    drive.pedals.go(drive.mode);
    let mut out = Launch::default();
    let mut t = 0.0;
    while t < seconds {
        drive.frame(1.0, 0.0, FRAME);
        t += FRAME;
        let kmh = drive.state.longitudinal_speed * 3.6;
        if out.to_100 == 0.0 && kmh >= 100.0 {
            out.to_100 = t;
        }
        if out.to_160 == 0.0 && kmh >= 160.0 {
            out.to_160 = t;
        }
        if out.quarter == 0.0 && drive.distance >= 400.0 {
            (out.quarter, out.quarter_speed) = (t, kmh);
        }
        if kmh > out.top {
            (out.top, out.top_gear) = (kmh, drive.state.drive_train.gear);
        }
        out.gears = out.gears.max(drive.state.drive_train.gear);
        out.rpm = drive.state.engine_rpm;
    }
    out
}

/// 100 to 0 km/h, metres and seconds.
fn braking(config: &VehicleConfig) -> (f32, f32) {
    let mut drive = Drive::new(config, Box::new(|_, _| 0.0));
    let mut t = 0.0;
    while drive.state.longitudinal_speed < 28.5 && t < 60.0 {
        drive.frame(1.0, 0.0, FRAME);
        t += FRAME;
    }
    if t >= 60.0 {
        return (f32::NAN, f32::NAN);
    }
    let mut from = None;
    t = 0.0;
    while drive.state.longitudinal_speed > 0.3 && t < 30.0 {
        drive.frame(0.0, 1.0, FRAME);
        t += FRAME;
        if from.is_none() && drive.state.longitudinal_speed <= 27.78 {
            from = Some((drive.distance, t));
        }
    }
    let (d, t0) = from.unwrap_or((drive.distance, t));
    (drive.distance - d, t - t0)
}

/// The steady cornering acceleration at about 80 km/h, g: the best over the
/// wheel's angles, the speed held.
fn corner(config: &VehicleConfig) -> f32 {
    corner_on(config, 0.0)
}

/// [`corner`] on a road rising `bank` a metre toward the corner's outside.
fn corner_on(config: &VehicleConfig, bank: f32) -> f32 {
    let mut best = 0.0f32;
    for angle in [0.03f32, 0.05, 0.07, 0.09, 0.12] {
        let mut drive = Drive::new(config, Box::new(|_, _| 0.0));
        let mut t = 0.0;
        while drive.state.longitudinal_speed < 22.2 && t < 60.0 {
            drive.frame(1.0, 0.0, FRAME);
            t += FRAME;
        }
        drive.steer_angle = Some(angle);
        drive.bank = bank;
        let (mut sum, mut n) = (0.0f32, 0);
        for k in 0..240 {
            let short = 22.2 - drive.state.speed();
            let before = drive.state.world_velocity();
            drive.frame((short * 0.5).clamp(0.0, 1.0), 0.0, FRAME);
            let after = drive.state.world_velocity();
            if k >= 120 {
                // The path's own curve, not the car's spin.
                let cross = before[0] * after[1] - before[1] * after[0];
                sum += cross.abs() / (before[0].hypot(before[1]).max(1.0) * FRAME) / 9.81;
                n += 1;
            }
        }
        best = best.max(sum / n as f32);
    }
    best
}

/// Standing on a slope with no pedal and with the brake: metres moved in ten
/// seconds, down positive.
fn slope(config: &VehicleConfig, grade: f32, brake: f32) -> (f32, f32) {
    let mut drive = Drive::new(config, Box::new(move |x, _| x * grade));
    drive.position = [0.0; 2];
    for _ in 0..600 {
        drive.frame(0.0, brake, FRAME);
    }
    (-drive.position[0], drive.state.longitudinal_speed)
}

/// Where the car sits on a slope: its pitch and the wheels down.
fn seat(config: &VehicleConfig, grade: f32) -> (f32, usize) {
    let drive = Drive::new(config, Box::new(move |x, _| x * grade));
    (drive.state.pitch, drive.state.wheel_contacts())
}

struct Shared {
    lines: Mutex<Vec<(usize, String)>>,
}

fn csv_row(car: &Car, b: &Build, norm: &car_ratings::Normalisers) -> String {
    let level = (3.0 * b.fitted.amount(Category::Transmission) + 0.5) as usize;
    let gearbox = gearbox(&b.fitted);
    let bars = car_ratings::readouts(&b.record, gearbox, level, norm);
    let dyno = car_dyno::results(&b.record, gearbox, car.index);
    let class = bars.map_or(3, |bars| 3 - bars.class);
    let run = launch(&b.config, class, 75.0);
    let (stop, _) = braking(&b.config);
    let grip = corner(&b.config);
    let (bars, dyno) = (bars.expect("bars"), dyno.expect("dyno"));
    format!(
        "{},{},{:.0},{:.1},{:.0},{:.3},{:.0},{:.2},{:.2},{:.2},{:.1},{:.1},{},{},{:.0},{:.1},{:.3},{:.2},{:.2},{:.1},{:.3},{:.3},{:.3},{:.1},{}",
        car.name,
        b.label,
        b.config.mass,
        bars.power,
        b.config.limiter_rpm,
        b.config.rear_drive,
        f(&b.record, 0x3A0),
        run.to_100,
        run.to_160,
        run.quarter,
        run.quarter_speed,
        run.top,
        run.top_gear.saturating_sub(1),
        b.config.driveline.as_ref().map_or(0, |d| d.gear_ratios.iter().skip(2).filter(|r| **r != 0.0).count()),
        run.rpm,
        stop,
        grip,
        dyno.zero_to_60,
        dyno.zero_to_100,
        dyno.top_speed * 3.6,
        bars.handling,
        bars.acceleration,
        bars.top_speed,
        bars.rating,
        class,
    )
}

const CSV_HEAD: &str = "car,build,mass,kw,limiter,bias,governor,s100,s160,s400,v400,top,topgear,gears,rpm,stop100,cornerg,dyno60,dyno100,dynotop,handling,accel,topbar,rating,class";

fn states(car: &Car, b: &Build) -> Vec<String> {
    let mut out = Vec::new();
    let c = &b.config;
    let mut say = |text: String| out.push(format!("{} {}: {text}", car.name, b.label));
    // The automatic: every change's gear and speed, up then lifting down.
    let mut drive = Drive::new(c, Box::new(|_, _| 0.0));
    let mut gear = drive.state.drive_train.gear;
    let (mut ups, mut downs, mut hunt) = (Vec::new(), Vec::new(), 0);
    let mut last = 0.0f32;
    let mut t = 0.0f32;
    while t < 40.0 {
        drive.frame(1.0, 0.0, FRAME);
        t += FRAME;
        let now = drive.state.drive_train.gear;
        if now != gear {
            ups.push(format!(
                "{}@{:.0}",
                now as i32 - 1,
                drive.state.longitudinal_speed * 3.6
            ));
            if t - last < 0.5 {
                hunt += 1;
            }
            last = t;
            gear = now;
        }
    }
    while drive.state.longitudinal_speed > 1.0 && t < 120.0 {
        drive.frame(0.0, 0.2, FRAME);
        t += FRAME;
        let now = drive.state.drive_train.gear;
        if now != gear {
            downs.push(format!(
                "{}@{:.0}",
                now as i32 - 1,
                drive.state.longitudinal_speed * 3.6
            ));
            gear = now;
        }
    }
    say(format!(
        "auto up {} down {} hunts {hunt}",
        ups.join(" "),
        downs.join(" ")
    ));
    // The manual: first held to the limiter.
    let mut drive = Drive::new(c, Box::new(|_, _| 0.0));
    drive.mode.manual = true;
    drive.pedals.go(drive.mode);
    let (mut peak, mut low) = (0.0f32, f32::MAX);
    for k in 0..900 {
        drive.frame(1.0, 0.0, FRAME);
        if k > 600 {
            peak = peak.max(drive.state.engine_rpm);
            low = low.min(drive.state.engine_rpm);
        }
    }
    let first = drive.state.longitudinal_speed * 3.6;
    let held = drive.state.drive_train.gear;
    say(format!(
        "manual first {first:.0} km/h gear {} rpm {low:.0}..{peak:.0} limiter {:.0}",
        held as i32 - 1,
        c.limiter_rpm
    ));
    // Every gear up by the button, then down to first at speed.
    let mut reached = Vec::new();
    for _ in 0..6 {
        drive.shift = 1;
        for _ in 0..120 {
            drive.frame(1.0, 0.0, FRAME);
        }
        reached.push((drive.state.drive_train.gear as i32 - 1).to_string());
    }
    for _ in 0..7 {
        drive.shift = -1;
        for _ in 0..40 {
            drive.frame(0.0, 0.0, FRAME);
        }
        reached.push((drive.state.drive_train.gear as i32 - 1).to_string());
    }
    say(format!(
        "manual up then down gears {} rpm {:.0} at {:.0} km/h",
        reached.join(" "),
        drive.state.engine_rpm,
        drive.state.longitudinal_speed * 3.6
    ));
    // Reverse: the brake held from rest.
    let mut drive = Drive::new(c, Box::new(|_, _| 0.0));
    let mut back = 0.0f32;
    for _ in 0..1200 {
        drive.frame(0.0, 1.0, FRAME);
        back = back.min(drive.state.longitudinal_speed);
    }
    let gear = drive.state.drive_train.gear;
    let mut stop = 0.0f32;
    while drive.state.longitudinal_speed < 0.0 && stop < 20.0 {
        drive.frame(1.0, 0.0, FRAME);
        stop += FRAME;
    }
    say(format!(
        "reverse {:.0} km/h gear {} rpm {:.0}, forward again in {stop:.1} s",
        back * 3.6,
        gear as i32 - 1,
        drive.state.engine_rpm
    ));
    // Held in neutral at a countdown, the throttle down: revs, no motion,
    // and in a drag the engine's heat to its end.
    let mut drive = Drive::new(c, Box::new(|_, _| 0.0));
    drive.held = true;
    drive.mode.drag = true;
    let mut blown = None;
    let mut peak = 0.0f32;
    let mut early = 0.0f32;
    for k in 0..900 {
        if k == 60 {
            early = drive.position[0];
        }
        drive.frame(1.0, 0.0, FRAME);
        peak = peak.max(drive.state.engine_rpm);
        if let Some(engine) = drive.state.engine.as_mut() {
            engine.heat = drag_rules::heat_on(engine.heat);
            if blown.is_none() && drag_rules::blown(engine.heat) {
                blown = Some(k as f32 * FRAME);
            }
        }
    }
    say(format!(
        "neutral {peak:.0} rpm of {:.0}, moved {early:.2} m in 1 s and {:.2} in 15, blown at {blown:?} s",
        c.limiter_rpm, drive.position[0]
    ));
    // A corner on a banked road and on one that falls away.
    say(format!(
        "corner {:.3} g, banked 0.1 {:.3}, off 0.1 {:.3}",
        corner(c),
        corner_on(c, 0.1),
        corner_on(c, -0.1)
    ));
    // The nitrous fired through a launch.
    let plain = launch(c, 3, 20.0);
    let mut drive = Drive::new(c, Box::new(|_, _| 0.0));
    drive.nitrous = b.nitrous.factor;
    drive.pedals.go(drive.mode);
    let mut to_100 = 0.0f32;
    while to_100 < 20.0 && drive.state.longitudinal_speed * 3.6 < 100.0 {
        drive.frame(1.0, 0.0, FRAME);
        to_100 += FRAME;
    }
    say(format!(
        "nitrous x{:.2} for {:.1} s: 0-100 {to_100:.2} s, {:.2} without",
        b.nitrous.factor, b.nitrous.capacity, plain.to_100
    ));
    // Standing on slopes.
    for grade in [0.05f32, 0.1, 0.2, 0.35] {
        let (free, v) = slope(c, grade, 0.0);
        let mut drive = Drive::new(c, Box::new(move |x, _| x * grade));
        drive.handbrake = 1.0;
        drive.position = [0.0; 2];
        for _ in 0..600 {
            drive.frame(0.0, 0.0, FRAME);
        }
        let (pitch, down) = seat(c, grade);
        say(format!(
            "slope {grade:.2} (pitch {pitch:.2}, {down} down): free {free:.2} m ({v:.2} m/s), handbrake {:.2} m",
            -drive.position[0]
        ));
    }
    // A jump: a ramp of 0.12 over 25 m, then 2 m down to a flat.
    let mut drive = Drive::new(
        c,
        Box::new(|x, _| {
            if x < 200.0 {
                0.0
            } else if x < 225.0 {
                (x - 200.0) * 0.12
            } else {
                1.0
            }
        }),
    );
    let (mut air, mut pitch, mut roll, mut high) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut entry = 0.0f32;
    let mut t = 0.0;
    let mut settle = 0.0f32;
    let mut landed = None;
    while t < 40.0 {
        let want = 33.0;
        let on = if drive.position[0] < 225.0 {
            ((want - drive.state.longitudinal_speed) * 0.5).clamp(0.0, 1.0)
        } else {
            0.0
        };
        drive.frame(on, 0.0, FRAME);
        t += FRAME;
        if drive.position[0] < 200.0 {
            entry = drive.state.longitudinal_speed;
        } else {
            let down = drive.state.wheels.iter().filter(|w| w.grounded).count();
            if down == 0 {
                air += FRAME;
                landed = Some(t);
            }
            pitch = pitch.max(drive.state.pitch.abs());
            roll = roll.max(drive.state.roll.abs());
            high = high.max(drive.state.z);
            if let Some(at) = landed {
                if drive.state.vertical_speed.abs() > 0.1 {
                    settle = t - at;
                }
            }
        }
        if drive.position[0] > 400.0 {
            break;
        }
    }
    say(format!(
        "jump at {:.0} km/h: air {air:.2} s, pitch {pitch:.2}, roll {roll:.3}, highest {high:.2} m, settled {settle:.2} s after",
        entry * 3.6
    ));
    out
}

/// A repeatable noise.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

fn long(car: &Car, b: &Build) -> Vec<String> {
    let mut out = Vec::new();
    for ms in [16.0f32, 25.0, 33.3, 50.0, 100.0] {
        let bumps = |x: f32, y: f32| {
            0.4 * (x / 37.0).sin() * (y / 23.0).cos()
                + 0.03 * (x / 1.7).sin()
                + 1.5 * (x / 160.0).sin()
        };
        let mut drive = Drive::new(&b.config, Box::new(bumps));
        let mut noise = Noise(0x1234_5678 ^ car.index as u32 ^ (ms as u32) << 8);
        // The frame clamp's 0.05 s is `main.rs`'s; the step is asked past it.
        let dt = ms / 1000.0;
        let (mut gas, mut brake) = (1.0f32, 0.0f32);
        let mut t = 0.0f32;
        let mut next = 0.0f32;
        let (mut top, mut spin) = (0.0f32, 0.0f32);
        let mut broke = None;
        while t < 600.0 {
            if t >= next {
                next = t + 0.4 + 2.5 * noise.next();
                let which = noise.next();
                (gas, brake) = if which < 0.65 {
                    (0.3 + 0.7 * noise.next(), 0.0)
                } else if which < 0.8 {
                    (0.0, noise.next())
                } else if which < 0.87 {
                    (1.0, 1.0)
                } else {
                    (0.0, 0.0)
                };
                drive.steer_angle = Some((noise.next() - 0.5) * 0.6);
                drive.handbrake = if noise.next() < 0.08 { 1.0 } else { 0.0 };
                drive.nitrous = if noise.next() < 0.2 { 0.4 } else { 0.0 };
            }
            drive.frame(gas, brake, dt);
            t += dt;
            top = top.max(drive.state.speed());
            spin = spin.max(drive.state.yaw_rate.abs());
            if !drive.sane() {
                broke = Some(t);
                break;
            }
        }
        if let Some(at) = broke {
            out.push(format!(
                "{} {}: {ms} ms frames broke at {at:.1} s: v {} {} w {:?}",
                car.name,
                b.label,
                drive.state.longitudinal_speed,
                drive.state.lateral_speed,
                drive.state.wheel_rotation.map(|w| w.angular_velocity),
            ));
        } else {
            out.push(format!(
                "{} {}: {ms} ms top {:.0} km/h, spin {spin:.1} rad/s, overturned {}",
                car.name,
                b.label,
                top * 3.6,
                drive.state.roll.abs() > 1.5
            ));
        }
    }
    out
}

/// The same drive, a launch then a corner then a stop, at each frame rate.
fn frames(car: &Car, b: &Build) -> Vec<String> {
    let mut out = Vec::new();
    for fps in [120.0f32, 60.0, 30.0, 25.0, 20.0, 10.0] {
        let dt = 1.0 / fps;
        let mut drive = Drive::new(&b.config, Box::new(|_, _| 0.0));
        let mut t = 0.0f32;
        let mut to_100 = 0.0f32;
        let mut marks = Vec::new();
        for (until, gas, brake, steer) in [
            (12.0f32, 1.0f32, 0.0f32, 0.0f32),
            (15.0, 0.4, 0.0, 0.05),
            (17.0, 0.0, 0.0, -0.05),
            (20.0, 0.0, 1.0, 0.0),
        ] {
            drive.steer_angle = Some(steer);
            while t < until - 1.0e-4 {
                drive.frame(gas, brake, dt);
                t += dt;
                if to_100 == 0.0 && drive.state.longitudinal_speed * 3.6 >= 100.0 {
                    to_100 = t;
                }
            }
            marks.push(format!(
                "{:.1}m/{:.1}/{:.2}",
                drive.distance,
                drive.state.speed() * 3.6,
                drive.state.heading
            ));
        }
        out.push(format!(
            "{} {}: {fps} fps 0-100 {to_100:.2} s, {}",
            car.name,
            b.label,
            marks.join(" ")
        ));
    }
    out
}

fn main() {
    let started = std::time::Instant::now();
    let mut only: Option<Vec<String>> = None;
    let mut csv = None;
    let mut cars: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--only" => {
                only = args
                    .next()
                    .map(|list| list.split(',').map(str::to_string).collect())
            }
            "--csv" => csv = args.next(),
            _ => cars.push(arg.to_ascii_uppercase()),
        }
    }
    let wants = |what: &str| {
        only.as_ref()
            .is_none_or(|only| only.iter().any(|each| each == what))
    };
    let globalb = std::fs::read("nfsu2/GLOBAL/GLOBALB.BUN").expect("GLOBALB.BUN");
    let shop = Shop::parse(&globalb).expect("the shop's tables");
    let table = car_tuning::Table::parse(&globalb).expect("the tuning's table");
    let norm = car_ratings::Normalisers::parse(&globalb).expect("the normalisers");
    let names: Vec<(u32, String)> = car_suspension::player_car_names(&globalb)
        .into_iter()
        .filter(|(_, name)| cars.is_empty() || cars.contains(name))
        .collect();
    let shared = Shared {
        lines: Mutex::new(Vec::new()),
    };
    let rows = Mutex::new(Vec::<(usize, String)>::new());
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get() / 2)
        .clamp(1, 12);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some((index, name)) = names.get(k) else {
                    break;
                };
                let asset = player_car::PlayerCarAsset::load(
                    &format!("nfsu2/CARS/{name}/GEOMETRY.BIN"),
                    &format!("nfsu2/CARS/{name}/TEXTURES.BIN"),
                    "nfsu2/GLOBAL/GlobalB.lzc",
                    name,
                );
                let asset = match asset {
                    Ok(asset) => asset,
                    Err(error) => {
                        shared
                            .lines
                            .lock()
                            .unwrap()
                            .push((k, format!("{name}: not loaded: {error}")));
                        continue;
                    }
                };
                let mut car = Car {
                    name: name.clone(),
                    index: *index as usize,
                    asset,
                };
                let at = car_suspension::find_record(&globalb, name).unwrap();
                let stock = globalb[at..at + RECORD_BYTES].to_vec();
                let builds = builds(&globalb, &shop, &table, &mut car);
                let mut lines = Vec::new();
                if wants("build") {
                    for b in &builds {
                        for wrong in check_build(b, &stock) {
                            lines.push(format!("BUILD {} {}: {wrong}", car.name, b.label));
                        }
                        if b.fitted.unique.contains(&true) {
                            let mut plain = b.fitted.clone();
                            plain.unique = [false; car_upgrades::UNIQUE_FLAGS];
                            let plain = car_upgrades::upgraded_bundle(&globalb, name, &plain)
                                .map(|bundle| bundle[0x10..0x10 + RECORD_BYTES].to_vec())
                                .unwrap();
                            for wrong in unique_flags_apply(b, &plain, &stock) {
                                lines.push(format!("UNIQUE {} {}: {wrong}", car.name, b.label));
                            }
                        }
                        // A part fitted that leaves the car the stock one.
                        if b.label != "stock" && b.record == stock {
                            lines.push(format!("NOTHING {} {}", car.name, b.label));
                        }
                    }
                }
                if wants("drive") {
                    for b in builds.iter().filter(|b| !b.label.starts_with("part")) {
                        rows.lock().unwrap().push((k, csv_row(&car, b, &norm)));
                    }
                }
                for b in builds
                    .iter()
                    .filter(|b| b.label == "stock" || b.label == "all3")
                {
                    if wants("state") {
                        lines.extend(states(&car, b));
                    }
                    if wants("long") {
                        lines.extend(long(&car, b));
                    }
                    if wants("frames") {
                        lines.extend(frames(&car, b));
                    }
                }
                let mut all = shared.lines.lock().unwrap();
                all.extend(lines.into_iter().map(|line| (k, line)));
            });
        }
    });
    let mut lines = shared.lines.into_inner().unwrap();
    lines.sort_by_key(|(k, _)| *k);
    for (_, line) in lines {
        println!("{line}");
    }
    let mut rows = rows.into_inner().unwrap();
    rows.sort_by_key(|(k, _)| *k);
    if !rows.is_empty() {
        let text = std::iter::once(CSV_HEAD.to_string())
            .chain(rows.into_iter().map(|(_, row)| row))
            .collect::<Vec<_>>()
            .join("\n");
        match csv {
            Some(path) => std::fs::write(&path, text + "\n").expect("the csv"),
            None => println!("{text}"),
        }
    }
    eprintln!(
        "{} cars in {:.1} s",
        names.len(),
        started.elapsed().as_secs_f32()
    );
}
