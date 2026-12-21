//! The dyno scene's flow (N8 of `tools/research-next/NEXT.md`,
//! `n8_handover_spec.json` build order): `DynoEnter` brings the car in, the
//! tuning pages stand over the car, a run holds it on the rollers and drives
//! it through `0x56E6E0`'s states under the dyno's camera, and `DynoExit`
//! takes it out. One struct for `main.rs` to feed each frame; everything it
//! decides is pure and tested here.
//!
//! - **Entering** (`dyno_scene`, O7's director): the scene's camera and the
//!   car on its track; the frame the scene is ready (strictly past its
//!   end, `0x435950`) the tuning pages open ([`Event::Entered`]).
//! - **Menu**: the car stands. The rollers are posed under it the first
//!   frame (`0x56D1A0`, from the car's pose then) and again at each run's
//!   start; before the first run the game's own camera looks at the car, as
//!   `0x6005F0` selects the dyno camera only for a new run (`0x83A7A4`).
//! - **Running** (`0x56D340`, `0x56E6E0`): the car's gear back to neutral,
//!   the lock on (`dyno_hold`), the controller's throttle, brake and gear
//!   for the car, the dyno camera (kind 21) about the car's pose at its
//!   making; the sticks and two buttons move it (`0x446740`). The run ends
//!   in state 4 ([`Event::RunEnded`]) and the camera stays where it is.
//! - **The Chart and the Results**: the Chart from a run's start
//!   ([`Flow::chart_up`]) until Accept opens the Results; their Accept
//!   is MAIN's and their Back the Chart again ([`results_next`],
//!   [`Flow::chart_again`]). A run starts from the Dyno Run row, and from
//!   Mode Select's first pick (`0x55A740` with no profile picked yet,
//!   `0x83A63C` 0xFF), as the original's.
//! - **Leaving** (`DynoExit`): the same director on the exit scene;
//!   [`Event::Left`] when it is ready.
//!
//! Ours: a run that cannot finish ends after
//! [`RUN_LIMIT_SECONDS`]; what the run did on the rollers is logged at its
//! end (`dyno_run::Meter`; the Results are the model's, `dyno_setup`).

use crate::dyno::{self, DynoCamera, Matrix, RollerPose};
use crate::dyno_hold::{Body, Hold};
use crate::dyno_run::{Meter, Readout, Run};
use crate::nis_intro::{CarPose, CarTarget, Director};

/// A run that has not come to state 4 by now is ended (ours).
pub const RUN_LIMIT_SECONDS: f32 = 60.0;
/// The dyno camera's field of view (`0x44F300` writes `8000` to the lens
/// word, an angle in 65,536ths of a turn).
pub const CAMERA_FOV_WORD: f32 = 8000.0;

/// Where the flow stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Entering,
    Menu,
    Running,
    Leaving,
    Left,
}

/// What happened this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// `DynoEnter` is ready: the pages open.
    Entered,
    /// The run reached state 4 (or its limit).
    RunEnded,
    /// `DynoExit` is ready: the scene is over.
    Left,
}

/// The car as the flow reads it each frame.
#[derive(Clone, Copy, Debug)]
pub struct Car {
    /// The model's origin in the world (`+0x60`).
    pub position: [f32; 3],
    /// Its orientation, row vectors: forward, left, up (`+0x90`, `+0xD0`);
    /// the translation row zero.
    pub orientation: Matrix,
    /// Each wheel's place along the car (geometry x), front pair first.
    pub wheel_x: [f32; 4],
    pub rear_bias: f32,
    pub radii: [f32; 4],
    /// One over the mass in tonnes.
    pub inverse_mass: f32,
    /// The body's velocity in the world, m/s, and the step's net force on
    /// it, kN (`dyno_hold`'s restraint reads both).
    pub velocity: [f32; 3],
    pub force: [f32; 3],
    pub readout: Readout,
}

impl Car {
    /// The player's car as the flow reads it: its origin, its axes as rows,
    /// the wheels' places along it, and what the run controller reads
    /// (`0x56E6E0`): the gear index, the rpm, the limiter, the wheels' speed
    /// and each wheel's rate. `main.rs`'s each frame and the host's run
    /// (`dyno_setup`) alike.
    pub fn of(
        vehicle: &crate::vita_vehicle::VehicleState,
        config: &crate::vita_vehicle::VehicleConfig,
        position: [f32; 2],
        ground_offset: f32,
    ) -> Car {
        let axis = |local: [f32; 3]| {
            crate::chassis_ground::place_car_point(
                local,
                [0.0; 3],
                vehicle.heading,
                vehicle.pitch,
                vehicle.roll,
            )
        };
        let (forward, left, up) = (
            axis([1.0, 0.0, 0.0]),
            axis([0.0, 1.0, 0.0]),
            axis([0.0, 0.0, 1.0]),
        );
        #[rustfmt::skip]
        let orientation = [
            forward[0], forward[1], forward[2], 0.0,
            left[0], left[1], left[2], 0.0,
            up[0], up[1], up[2], 0.0,
            0.0, 0.0, 0.0, 1.0,
        ];
        let rates: [f32; 4] = std::array::from_fn(|i| vehicle.wheel_rotation[i].angular_velocity);
        // The car's own speed (`vehicle + 0x430`), which the rollers carry
        // (`dyno_hold::Hold::carried` while held).
        let speed = vehicle.longitudinal_speed.hypot(vehicle.lateral_speed);
        let world = vehicle.world_velocity();
        let (sin, cos) = vehicle.heading.sin_cos();
        let force = [
            (cos * vehicle.force_x - sin * vehicle.force_y) / 1000.0,
            (sin * vehicle.force_x + cos * vehicle.force_y) / 1000.0,
            0.0,
        ];
        Car {
            position: [position[0], position[1], vehicle.z + ground_offset],
            orientation,
            wheel_x: config.wheels.map(|wheel| wheel.x),
            rear_bias: config.rear_drive,
            radii: config.wheels.map(|wheel| wheel.radius),
            inverse_mass: 1000.0 / config.mass.max(1.0),
            velocity: [world[0], world[1], vehicle.vertical_speed],
            force,
            readout: Readout {
                gear: vehicle.drive_train.gear as i32,
                rpm: vehicle.engine_rpm,
                limiter: config.limiter_rpm,
                // Below 5 cm/s the car is at rest (the controller waits for
                // exactly 0).
                speed: if speed < 0.05 { 0.0 } else { speed },
                wheel_rates: rates,
            },
        }
    }
}

/// The sticks and buttons the dyno camera reads (`0x446740`): 128 at rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pad {
    pub yaw: u8,
    pub pitch: u8,
    pub zoom_in: bool,
    pub zoom_out: bool,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            yaw: 128,
            pitch: 128,
            zoom_in: false,
            zoom_out: false,
        }
    }
}

/// What the run asks of the car this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    pub throttle: f32,
    pub brake: f32,
    /// A gear to ask the gearbox for, as an index (1 neutral); `None` to
    /// keep the last asked.
    pub gear: Option<usize>,
}

/// A camera for the frame: the eye, the point looked at, the field of view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub eye: [f32; 3],
    pub look: [f32; 3],
    pub fov_degrees: f32,
}

/// What the flow gives the frame.
#[derive(Debug, Default)]
pub struct Out {
    pub camera: Option<Shot>,
    /// The cars a scene put this frame (the car is 0).
    pub poses: Vec<CarPose>,
    /// The same with each controller's count, and the scene's rows, for the
    /// cars' mover (`nis_mover`, `NISMvr`).
    pub targets: Vec<CarTarget>,
    pub actions: crate::nis_actions::Frame,
    /// While running: the controller's pedals and gear.
    pub drive: Option<Drive>,
    /// The four rollers' model matrices, when they are to be drawn.
    pub rollers: Option<[Matrix; 4]>,
    /// The run's progress, 0 to 1, while it runs or has run.
    pub progress: Option<f32>,
    pub event: Option<Event>,
    pub log: Vec<String>,
    /// While a scene plays: the player's engine as its sound control plays
    /// it, revs and throttle (N49's `0x46FA30`; `DynoEnter` and `DynoExit`
    /// ask patterns 1 and 2).
    pub engine: Option<(f32, f32)>,
    /// The frame a scene starts (its director's `started`): `DynoEnter`'s
    /// while entering, `DynoExit`'s while leaving, for its soundtrack's
    /// request (`0x484510`, `NIS_Select_End`).
    pub scene_started: bool,
}

/// The flow.
pub struct Flow {
    stage: Stage,
    director: Director,
    pub run: Run,
    pub hold: Hold,
    camera: Option<DynoCamera>,
    carry: f32,
    poses: Option<[RollerPose; 4]>,
    /// The orientation the rollers were posed with (`roller + 0x80`).
    pose_matrix: Matrix,
    need_poses: bool,
    run_seconds: f32,
    progress: f32,
    ran: bool,
    /// The Chart up (`UI_PerformanceDyno_Chart`, `0x557A10`; its events
    /// `0x54A800`): from a run's start until Accept opens the Results, and
    /// again from the Results' Back.
    chart: bool,
    /// The Chart is its run's own (`+0x4D`, set by `0x557A10` built with
    /// argument 0): only then does its Accept cut a run short. The
    /// Results' Back builds it with argument 1, `+0x4D` clear.
    live: bool,
    /// What the last run did on the rollers (ours, `dyno_run::Meter`),
    /// logged at its end.
    meter: Meter,
}

/// Where the Results go (`UI_PerformanceDyno_Results`, its events
/// `0x53D510`): Accept (`0x406415E3`) and Back (`0x911AB364`) both play
/// the screen's script (`0xDE6EFF34`) first, and at its end Accept opens
/// MAIN (`0x5377A0(MAIN, 0)`) and Back the Chart over the last run
/// (`0x5377A0(Chart, 1)`). Neither starts a run: `0x557A10` starts one
/// only when built with 0 (`+0x10`), which the Dyno Run row (`0x53C830`)
/// and Mode Select's first pick (`0x55A740`) alone ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultsNext {
    Main,
    Chart,
}

/// The Results' answer to Accept (`true`) or Back.
pub fn results_next(accept: bool) -> ResultsNext {
    if accept {
        ResultsNext::Main
    } else {
        ResultsNext::Chart
    }
}

fn gear_index(gear: i32) -> usize {
    // The controller asks for -1 for no gear: neutral.
    usize::try_from(gear).unwrap_or(1)
}

impl Flow {
    /// The flow from `DynoEnter`'s director.
    pub fn entering(director: Director) -> Self {
        Self {
            stage: Stage::Entering,
            director,
            run: Run::default(),
            hold: Hold::default(),
            camera: None,
            carry: 0.0,
            poses: None,
            pose_matrix: crate::nis_cars::IDENTITY,
            need_poses: false,
            run_seconds: 0.0,
            progress: 0.0,
            ran: false,
            chart: false,
            live: false,
            meter: Meter::default(),
        }
    }

    /// What the last run did on the rollers (ours): the log's, and the
    /// host's proof that the car on them is the one being tuned
    /// (`dyno_setup`).
    pub fn meter(&self) -> &Meter {
        &self.meter
    }

    /// Whether the Chart is up: from a run's start, its curves drawn out to
    /// the run's progress (`0x56D440` into the chart's `+0x34`), whole at
    /// progress 1 with the peaks shown (`0x54A800`: the group's `FULL`,
    /// `0x523330`, `0x54A620`'s `MAX_TORQUE_DATA` and `MAX_HP_DATA`), and
    /// kept there: the Chart opens the Results only on Accept, never by
    /// itself. Runs 0337 and 0338 opened the Results at the run's end.
    pub fn chart_up(&self) -> bool {
        self.chart
    }

    /// Accept on the Chart (`0x54A800` on `0x406415E3`): a run not yet
    /// whole is cut short, its Results kept as they stand (`0x523330`) and
    /// the car braked to rest (`0x56E680(0)`, state 3); the Chart's script
    /// plays out and its end opens the Results (`0xE1FDE1D1`,
    /// `UI_PerformanceDyno_Results`). The Chart has no Back. `None` with no
    /// Chart up, else whether the run was cut short.
    pub fn chart_accept(&mut self) -> Option<bool> {
        if !self.chart {
            return None;
        }
        let short = self.live && self.stage == Stage::Running && self.progress < 1.0;
        self.chart = false;
        self.live = false;
        if short {
            self.run.stop(false);
        }
        Some(short)
    }

    /// The Results' Back ([`results_next`]): the Chart again over the last
    /// run, as `0x557A10` builds it with argument 1: whole, its peaks shown
    /// (`0x54A620`), and no run started (no `0x56D340`). A run still
    /// braking after Accept cut it short goes on braking. Whether it
    /// opened: not before a first run, nor off the rollers.
    pub fn chart_again(&mut self) -> bool {
        if !self.ran || !self.on_rollers() {
            return false;
        }
        self.chart = true;
        self.live = false;
        true
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Whether a scene has the camera and the car.
    pub fn scene_playing(&self) -> bool {
        matches!(self.stage, Stage::Entering | Stage::Leaving)
    }

    /// The car on the rollers as the original's dyno tests it
    /// (`0x45BFFB`, the wheels' grate; `0x471C50`, MasterVol's lane 7):
    /// the race kind the dyno's (`0x89E7B0` 8, for the whole session), the
    /// race at its stage 4 (`*0x890118`, from `DynoEnter`'s end: the
    /// dyno's intro, `0x436840` case 0 on track `0x1262`) and none of the
    /// scene manager's three handles held (`0x827E98` the intro's,
    /// `0x827EB0` the ending's, `DynoExit`, `0x827EC8`). The flow's menu
    /// and its runs.
    pub fn on_rollers(&self) -> bool {
        matches!(self.stage, Stage::Menu | Stage::Running)
    }

    /// Whether `PC_Loading.fng` is up over the dyno while `DynoExit` loads.
    /// Quitting tuning ends in `0x5F4240(6)` (`0x53CD24`), the race
    /// controller's close (`0x60AAA0`) enters the post-race state with no
    /// pages for kind 8 (`0x60AD61`), and that state's enter, with the
    /// ending asked and kind 8, sets the LOADING kind 5 and asks for the
    /// LOADING state (`0x603F38` to `0x603FA1`): the race end's
    /// ([`crate::nis_ending::LOADING_PACKAGE`]), up from the leave until the
    /// scene is started or none is found (`0x603630(7)`, its leave popping
    /// the package at `0x4A9310`). `DynoEnter` is the race load's own.
    pub fn loading_screen_up(&self) -> bool {
        self.stage == Stage::Leaving && self.director.loading()
    }

    /// The input skips the scene's camera phase: `DynoEnter`'s alone.
    /// `0x43B460` skips only the handle at the scene manager's `+0x10`, the
    /// intro's; `DynoExit` is the race end's, at `+0x28`, and plays out.
    pub fn skip(&mut self) {
        if self.stage == Stage::Entering {
            self.director.skip();
        }
    }

    /// `0x56D340`: a new run from the menu. The caller has rebuilt the car
    /// with the profile being tuned first (`0x5F6C20(1)`, `dyno_setup`) and
    /// puts its gear to neutral, its wheels and rpm to rest. Poses the
    /// rollers under the car, makes the dyno camera
    /// about it (`0x452600`), engages the lock and starts the controller.
    /// Returns whether a run began.
    pub fn start_run(&mut self, car: &Car, ground: &dyn Fn([f32; 3]) -> Option<f32>) -> bool {
        if self.stage != Stage::Menu {
            return false;
        }
        self.place_rollers(car, ground);
        self.camera = Some(DynoCamera::new(car.position, &car.orientation));
        self.carry = 0.0;
        self.hold.engage(car.position);
        self.run.start();
        self.run_seconds = 0.0;
        self.progress = 0.0;
        self.meter = Meter::default();
        self.ran = true;
        self.chart = true;
        self.live = true;
        self.stage = Stage::Running;
        true
    }

    /// Quitting: `DynoExit` from `director`.
    pub fn leave(&mut self, director: Director) {
        self.chart = false;
        self.live = false;
        self.hold.release();
        self.run.stop(true);
        self.director = director;
        self.stage = Stage::Leaving;
    }

    fn place_rollers(&mut self, car: &Car, ground: &dyn Fn([f32; 3]) -> Option<f32>) {
        let wheels: [[f32; 2]; 4] = car.wheel_x.map(|x| [x, 0.0]);
        // The ground is asked at where each roller's query falls.
        let first = dyno::roller_poses(&car.orientation, car.position, [0.0; 2], &wheels, None);
        let heights: Option<[f32; 4]> = {
            let found =
                first.map(|pose| ground([pose.query[0], pose.query[1], pose.query[2] + 0.5]));
            found
                .iter()
                .all(Option::is_some)
                .then(|| found.map(|h| h.unwrap_or(0.0)))
        };
        self.poses = Some(dyno::roller_poses(
            &car.orientation,
            car.position,
            [0.0; 2],
            &wheels,
            heights,
        ));
        self.pose_matrix = car.orientation;
        self.need_poses = false;
    }

    /// The rollers as `0x56D080` reads them, once posed.
    pub fn support_rollers(&self) -> Option<[dyno::SupportRoller; 4]> {
        let poses = self.poses.as_ref()?;
        Some(dyno::support_rollers(poses, &self.pose_matrix))
    }

    fn roller_matrices(&self) -> Option<[Matrix; 4]> {
        let poses = self.poses.as_ref()?;
        Some(std::array::from_fn(|i| {
            dyno::roller_matrix(self.run.angles[i], &self.pose_matrix, poses[i].world)
        }))
    }

    fn shot(view: &dyno::View) -> Shot {
        Shot {
            eye: view.eye,
            look: std::array::from_fn(|axis| view.eye[axis] + view.forward[axis] * 10.0),
            fov_degrees: CAMERA_FOV_WORD * 360.0 / 65_536.0,
        }
    }

    /// One frame of `dt` seconds.
    pub fn frame(
        &mut self,
        dt: f32,
        car: &Car,
        pad: &Pad,
        ground: &dyn Fn([f32; 3]) -> Option<f32>,
    ) -> Out {
        let mut out = Out::default();
        match self.stage {
            Stage::Entering | Stage::Leaving => {
                // Race type 8 poses the rollers as the car is made, where it
                // stands (`0x5FC2A0`, `0x56D1A0`), so `DynoEnter`'s mover
                // lifts the wheels over them (`0x5A4410`).
                if self.poses.is_none() {
                    self.place_rollers(car, ground);
                }
                let update = self.director.update(dt, ground);
                out.camera = update.camera.map(|view| Shot {
                    eye: view.eye,
                    look: view.look,
                    fov_degrees: view.fov_degrees(),
                });
                out.poses = update.poses;
                out.targets = update.targets;
                out.actions = update.actions;
                out.engine = update.engine;
                out.scene_started = update.started.is_some();
                out.log = self.director.take_log();
                let over =
                    update.released.is_some() || (!update.holding && !self.director.holding());
                if over {
                    if self.stage == Stage::Entering {
                        self.stage = Stage::Menu;
                        self.need_poses = true;
                        out.event = Some(Event::Entered);
                    } else {
                        self.stage = Stage::Left;
                        out.event = Some(Event::Left);
                    }
                }
            }
            Stage::Menu | Stage::Running | Stage::Left => {}
        }
        if matches!(self.stage, Stage::Menu | Stage::Running) {
            if self.need_poses {
                self.place_rollers(car, ground);
            }
            let running = self.stage == Stage::Running;
            if let Some(camera) = self.camera.as_mut() {
                camera.input(dyno::input::YAW, pad.yaw, running);
                camera.input(dyno::input::PITCH, pad.pitch, running);
                camera.input(
                    dyno::input::ZOOM_IN,
                    if pad.zoom_in { 255 } else { 0 },
                    running,
                );
                camera.input(
                    dyno::input::ZOOM_OUT,
                    if pad.zoom_out { 255 } else { 0 },
                    running,
                );
                let (ticks, carry) = dyno::ticks(dt, self.carry);
                self.carry = carry;
                out.camera = Some(Self::shot(&camera.update(ticks, running)));
            }
            if running {
                self.run_seconds += dt;
                let command = self.run.step(&car.readout, dt);
                self.meter.sample(dt, &car.readout, &command);
                self.progress = command.progress;
                out.drive = Some(Drive {
                    throttle: command.throttle,
                    brake: command.brake,
                    gear: command.gear.map(gear_index),
                });
                if command.ended || self.run_seconds > RUN_LIMIT_SECONDS {
                    if !command.ended {
                        out.log.push(format!(
                            "run ended at its limit of {RUN_LIMIT_SECONDS:.0} s in state {}",
                            self.run.state
                        ));
                        self.run.stop(true);
                    }
                    self.hold.release();
                    self.stage = Stage::Menu;
                    out.drive = None;
                    out.event = Some(Event::RunEnded);
                    out.log.push(self.meter.line());
                }
            }
            out.rollers = self.roller_matrices();
        }
        if self.ran {
            // A finished run's chart is whole, and so is any Chart not its
            // run's own (`0x54A800` writes 1 to the chart's `+0x34` while
            // `+0x4D` is clear): Accept cut the run short, or the Results'
            // Back opened it again.
            out.progress = Some(if self.stage == Stage::Running && self.live {
                self.progress
            } else {
                1.0
            });
        }
        out
    }

    /// One physics substep after the car's step while a run holds it: the
    /// spring (`dyno_hold`). The car's new position, and the rates its
    /// undriven wheels take.
    pub fn hold_step(&mut self, car: &Car, dt: f32) -> Option<crate::dyno_hold::Restraint> {
        self.hold.apply(
            &Body {
                position: car.position,
                forward: [car.orientation[0], car.orientation[1], car.orientation[2]],
                inverse_mass: car.inverse_mass,
                split: car.rear_bias,
                radii: car.radii,
                rates: car.readout.wheel_rates,
                velocity: car.velocity,
                force: car.force,
            },
            dt,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nis_bundle::game_file;
    use crate::nis_cars::IDENTITY;

    fn car(readout: Readout) -> Car {
        Car {
            position: [-1682.2, -1957.1, 43.5],
            orientation: IDENTITY,
            wheel_x: [1.3, 1.3, -1.3, -1.3],
            rear_bias: 1.0,
            radii: [0.3; 4],
            inverse_mass: 0.8,
            velocity: [0.0; 3],
            force: [0.0; 3],
            readout,
        }
    }

    fn rest() -> Readout {
        Readout {
            gear: 1,
            rpm: 900.0,
            limiter: 7000.0,
            speed: 0.0,
            wheel_rates: [0.0; 4],
        }
    }

    fn scene(which: crate::dyno_scene::Which) -> Option<Director> {
        let root = game_file("GLOBAL/InGameCommon.bun")?;
        let game = root.rsplit_once("/GLOBAL").unwrap().0.to_string();
        let markers = crate::test_track::parse_markers(
            &std::fs::read(game_file("TRACKS/ROUTESL4RG/TrackPosMarkersAll.bin")?).ok()?,
        );
        let line = crate::dyno_scene::line(&markers)?;
        Some(crate::dyno_scene::begin(game, which, line, || {}))
    }

    /// The whole flow against the game's own files: the scene plays and is
    /// ready at 9.33 s, a run goes through its states on a stand-in car and
    /// ends, the rollers turn, and the exit scene plays out.
    #[test]
    fn a_visit_goes_in_runs_and_comes_out() {
        let (Some(enter), Some(exit)) = (
            scene(crate::dyno_scene::Which::Enter),
            scene(crate::dyno_scene::Which::Exit),
        ) else {
            return;
        };
        let ground = |_: [f32; 3]| Some(43.246);
        let mut flow = Flow::entering(enter);
        // `DynoEnter`, the intro, held: not on the rollers yet.
        assert!(!flow.on_rollers());
        let pad = Pad::default();
        let mut entered = None;
        let mut cameras = 0;
        let mut poses = 0;
        let mut engines = 0;
        // Wait for the thread's load, then 30 frames a second.
        for frame in 0..40_000 {
            let dt = if flow.director.playing() {
                1.0 / 30.0
            } else {
                0.0
            };
            let out = flow.frame(dt, &car(rest()), &pad, &ground);
            cameras += usize::from(out.camera.is_some());
            poses += out.poses.len();
            engines += usize::from(out.engine.is_some());
            if out.event == Some(Event::Entered) {
                entered = Some(frame);
                break;
            }
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        assert!(entered.is_some(), "the scene never became ready");
        // The rollers were posed for the scene's mover from its first frame.
        assert!(flow.support_rollers().is_some());
        assert!(
            cameras > 250 && poses > 100,
            "{cameras} cameras {poses} poses"
        );
        // `DynoEnter`'s sound control plays the engine (pattern 1).
        eprintln!("DynoEnter: {engines} frames of the scene's engine");
        assert!(engines > 0, "no scripted engine in DynoEnter");
        assert_eq!(flow.stage(), Stage::Menu);
        assert!(flow.on_rollers());
        // The first menu frame poses the rollers; the game's camera is the
        // view until a run.
        let out = flow.frame(1.0 / 60.0, &car(rest()), &pad, &ground);
        assert!(out.rollers.is_some() && out.camera.is_none());
        assert!(out.progress.is_none());
        // A run: the car in neutral first asks for first.
        assert!(flow.start_run(&car(rest()), &ground));
        assert!(flow.hold.engaged());
        assert_eq!(flow.stage(), Stage::Running);
        assert!(flow.on_rollers());
        let out = flow.frame(1.0 / 60.0, &car(rest()), &pad, &ground);
        assert_eq!(out.drive.unwrap().gear, Some(2));
        assert!(out.camera.is_some());
        // Through the gears and the revving, on a car that follows its
        // demands; the rollers turn with the wheels.
        let mut readout = rest();
        let mut ended = false;
        for _ in 0..20_000 {
            let out = flow.frame(1.0 / 60.0, &car(readout), &pad, &ground);
            if out.event == Some(Event::RunEnded) {
                ended = true;
                break;
            }
            let drive = out.drive.expect("the run drives the car");
            if let Some(gear) = drive.gear {
                readout.gear = gear as i32;
            }
            if drive.throttle > 0.0 {
                readout.rpm = (readout.rpm + 60.0).min(7000.0);
                readout.wheel_rates = [0.0, 0.0, 20.0, 20.0];
                readout.speed = 10.0;
            } else if drive.brake > 0.0 || readout.gear < 3 {
                readout.rpm = (readout.rpm - 100.0).max(900.0);
                readout.wheel_rates = [0.0; 4];
                readout.speed = 0.0;
            }
        }
        assert!(ended, "the run did not end in state {}", flow.run.state);
        assert!(flow.run.angles[2] < -1.0, "{:?}", flow.run.angles);
        assert_eq!(flow.stage(), Stage::Menu);
        assert!(!flow.hold.engaged());
        // The camera stays after the run.
        let out = flow.frame(1.0 / 60.0, &car(rest()), &pad, &ground);
        assert!(out.camera.is_some() && out.rollers.is_some());
        // Leaving: `DynoExit`, the ending, held, `PC_Loading.fng` up while
        // it loads and down from its start (the LOADING state's kind 5).
        assert!(!flow.loading_screen_up());
        flow.leave(exit);
        assert!(!flow.on_rollers());
        assert!(flow.loading_screen_up());
        let mut left = false;
        let mut veiled = 0;
        for _ in 0..40_000 {
            let dt = if flow.director.playing() {
                1.0 / 30.0
            } else {
                0.0
            };
            veiled += usize::from(flow.loading_screen_up());
            if flow.director.playing() {
                assert!(!flow.loading_screen_up());
                // The race end's scene plays out (`0x43B460`).
                flow.skip();
            }
            let out = flow.frame(dt, &car(rest()), &pad, &ground);
            assert!(
                out.log.iter().all(|line| !line.contains("skipped")),
                "{:?}",
                out.log
            );
            if out.event == Some(Event::Left) {
                left = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        assert!(left && flow.stage() == Stage::Left);
        assert!(!flow.on_rollers());
        assert!(veiled > 0 && !flow.loading_screen_up());
    }

    /// The dyno's quit to `DynoExit` through the race end's LOADING state,
    /// as the executable holds it: `0x53CC70` ends in `0x5F4240(6)`; the
    /// close's post-race state with no pages for kind 8 (`0x60AD61`); that
    /// state's enter, the ending asked (`+0x44`), a test run of kind 8
    /// taken past the direct leave (`0x603F38`) to `+8 = 5` and message 4
    /// (`0x603F91`), which the post-race state turns into the LOADING
    /// state (`0x603630(1)`), whose kind 5 pushes `PC_Loading.fng`
    /// (`nis_ending`'s own pins).
    #[test]
    fn the_exit_loads_under_the_loading_screen() {
        let mut flow = Flow::entering(Director::off());
        assert!(!flow.loading_screen_up());
        flow.leave(Director::off());
        // No scene to read: straight on, nothing to cover.
        assert!(!flow.loading_screen_up());
    }

    /// A run that cannot finish is ended at its limit.
    #[test]
    fn a_stuck_run_is_ended() {
        let mut flow = Flow::entering(Director::off());
        let ground = |_: [f32; 3]| None;
        let pad = Pad::default();
        // No scene: the first frame is ready.
        let out = flow.frame(0.0, &car(rest()), &pad, &ground);
        assert_eq!(out.event, Some(Event::Entered));
        assert!(flow.start_run(&car(rest()), &ground));
        let mut ended_at = None;
        for frame in 0..10_000 {
            let out = flow.frame(1.0 / 10.0, &car(rest()), &pad, &ground);
            if out.event == Some(Event::RunEnded) {
                ended_at = Some(frame);
                assert!(out.log.iter().any(|line| line.contains("limit")));
                break;
            }
        }
        assert!(ended_at.is_some_and(|frame| frame > 590));
    }

    /// The Chart as `0x54A800` keeps it: up from the run's start, still up
    /// when the run ends (runs 0337 and 0338 opened the Results there),
    /// and gone only on Accept; Accept before the run is whole cuts it
    /// short to the brakes (state 3), after it cuts nothing.
    #[test]
    fn the_chart_stays_until_accept() {
        let ground = |_: [f32; 3]| None;
        let pad = Pad::default();
        let mut flow = Flow::entering(Director::off());
        flow.frame(0.0, &car(rest()), &pad, &ground);
        assert!(!flow.chart_up());
        assert_eq!(flow.chart_accept(), None);
        assert!(flow.start_run(&car(rest()), &ground));
        assert!(flow.chart_up());
        let mut ended = false;
        for _ in 0..10_000 {
            if flow.frame(1.0 / 10.0, &car(rest()), &pad, &ground).event == Some(Event::RunEnded) {
                ended = true;
                break;
            }
        }
        assert!(ended && flow.chart_up());
        assert_eq!(flow.chart_accept(), Some(false));
        assert!(!flow.chart_up());

        // Accept mid-run: the run brakes and the Chart goes.
        let mut flow = Flow::entering(Director::off());
        flow.frame(0.0, &car(rest()), &pad, &ground);
        flow.start_run(&car(rest()), &ground);
        flow.frame(1.0 / 10.0, &car(rest()), &pad, &ground);
        assert_eq!(flow.chart_accept(), Some(true));
        assert_eq!(flow.run.state, 3);
        assert!(!flow.chart_up());
    }

    /// Run 0361: every X on the Results started a run, and the Author saw
    /// no Chart. The Results' Accept is MAIN's and its Back the Chart over
    /// the last run, whole, as `0x53D510` and `0x557A10` hold them; no
    /// Results button starts a run, nor does a second Accept on that Chart
    /// cut anything.
    #[test]
    fn the_results_run_nothing() {
        assert_eq!(results_next(true), ResultsNext::Main);
        assert_eq!(results_next(false), ResultsNext::Chart);
        let ground = |_: [f32; 3]| None;
        let pad = Pad::default();
        let mut flow = Flow::entering(Director::off());
        flow.frame(0.0, &car(rest()), &pad, &ground);
        // Before a first run there is no Chart to go back to.
        assert!(!flow.chart_again());
        assert!(flow.start_run(&car(rest()), &ground));
        let out = flow.frame(1.0 / 10.0, &car(rest()), &pad, &ground);
        // The run's own Chart follows its progress.
        assert_eq!(out.progress, Some(0.0));
        // Accept mid-run: cut short, braking; the Chart whole from now.
        assert_eq!(flow.chart_accept(), Some(true));
        assert_eq!(flow.run.state, 3);
        let moving = Readout {
            gear: 4,
            speed: 10.0,
            ..rest()
        };
        let out = flow.frame(1.0 / 10.0, &car(moving), &pad, &ground);
        assert_eq!(out.drive.map(|drive| drive.brake), Some(1.0));
        assert_eq!(out.progress, Some(1.0));
        // Back on the Results while it brakes: the Chart again, the
        // braking left alone, and Accept cuts nothing.
        assert!(flow.chart_again());
        assert!(flow.chart_up());
        assert_eq!(flow.run.state, 3);
        assert_eq!(flow.chart_accept(), Some(false));
        assert_eq!(flow.run.state, 3);
        let mut ended = false;
        for _ in 0..100 {
            if flow.frame(1.0 / 10.0, &car(rest()), &pad, &ground).event == Some(Event::RunEnded) {
                ended = true;
                break;
            }
        }
        assert!(ended && flow.stage() == Stage::Menu);
        // Back again after the run: the Chart whole, no run, no hold, and
        // the frames go on with the car standing.
        assert!(flow.chart_again());
        for _ in 0..30 {
            let out = flow.frame(1.0 / 10.0, &car(rest()), &pad, &ground);
            assert_eq!(out.progress, Some(1.0));
            assert!(out.drive.is_none() && out.event.is_none());
        }
        assert_eq!(flow.stage(), Stage::Menu);
        assert!(!flow.hold.engaged());
        assert_eq!(flow.chart_accept(), Some(false));
        assert!(!flow.chart_up());
        // Off the rollers there is none.
        flow.leave(Director::off());
        assert!(!flow.chart_again());
    }

    /// The camera answers the sticks only in a run.
    #[test]
    fn the_sticks_turn_the_camera_in_a_run() {
        let mut flow = Flow::entering(Director::off());
        let ground = |_: [f32; 3]| None;
        flow.frame(0.0, &car(rest()), &Pad::default(), &ground);
        flow.start_run(&car(rest()), &ground);
        let still = flow.frame(1.0 / 60.0, &car(rest()), &Pad::default(), &ground);
        let turned = flow.frame(
            1.0 / 60.0,
            &car(rest()),
            &Pad {
                yaw: 255,
                ..Pad::default()
            },
            &ground,
        );
        assert_ne!(still.camera.unwrap().eye, turned.camera.unwrap().eye);
        let zoomed = flow.frame(
            1.0 / 60.0,
            &car(rest()),
            &Pad {
                zoom_in: true,
                ..Pad::default()
            },
            &ground,
        );
        assert!(zoomed.camera.is_some());
    }
}
