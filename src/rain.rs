//! The rain as a frame (N7 of `tools/research-next/NEXT.md`, the packet
//! `n7_handover_spec.json`): the weather, the drops on the lens, the
//! precipitation, the fog's colour, the tint and the sound's requests, joined
//! in the order the original runs them, for the one view this runtime has.
//!
//! **The original's frame** (`0x5CAAD0`): the fog's destination is made before
//! the scene (`0x614300`, from the intensity the last frame left); the scene
//! is drawn; `0x61F120` then runs the weather: the camera drops step on the
//! previous intensity and shelter (`0x6140F0`), the intensity moves to the
//! `Rain` grid's target at the camera (`0x61F349`), the population follows it
//! (`0x6139B0`, `0x61E700`) and the particles move, the screen-effects
//! manager's slot 2 takes the fog's colour and the intensity, and the
//! precipitation is drawn (`0x613A70`); the camera drops (`0x5C7AB0`) and the
//! tint (`0x5C7860`) are drawn after, and the manager's slot expires
//! (`0x5CBADC`); the sky's clock steps last (`0x60FAA0`). A frame of 9 ms or
//! less runs none of `0x61F120`; a frozen one (the pause) keeps the weather
//! and the drops but refreshes the slot and draws the precipitation.
//!
//! **Ours**: the particles' update runs on a fixed 50 Hz clock (the original
//! has no `dt` in it: its fall is a step's, and its correction for the car's
//! motion, `-0.02` of the velocity, is a step of 20 ms), so the rain stands in
//! the world at the Vita's frame rate as it did at the original's, and a
//! setting restores one step a frame; the update is skipped while the
//! intensity is 0 and nothing is left to draw; the car's pose is its own
//! orientation (`car+0xD0`), the camera's velocity (`+0x1E0`) its car's; the
//! covers are the path file's of the region (`PathsFreeRoam.bin`); the
//! thunder and the rain sound are the caller's to play.

use crate::native_math::f;
use crate::rain_camera::{self, Splats, StepInput};
use crate::rain_fog::{self, Clock, ClockInput, Destination};
use crate::rain_precip::{self, Cover, DrawGates, FrameInputs, Precip, Vertex, WindShared, HIDDEN};
use crate::rain_render;
use crate::rain_tint::{self, Slot};
use crate::regional_grid::{self, Grid, Smoother};
use crate::weather::{self, Frame as WeatherFrame, Gates, Lifecycle, Ran, Sound, Weather};

/// `RAINDROP`'s and `WHITE16X16_NOALPHA`'s hashes in `GLOBALB.BUN`
/// (`bStringHash` of the names; `n7_precip_draw_spec.json`,
/// `n7_tint_spec.json`).
pub const RAINDROP_HASH: u32 = 0x7415_EA5E;
pub const WHITE_HASH: u32 = 0x1F3B_DB88;
/// `RAINDROPPC`'s (`n7_camera_render_spec.json`).
pub const RAINDROP_PC_HASH: u32 = 0xD13A_0471;

/// The shared generator's state the original starts with (`0x7EA624`).
pub const SEED: u32 = 0x1234_5678;
/// One particle step, seconds (`0x803A14`'s `0.02`).
pub const STEP: f32 = 0.02;
/// Steps a frame at most (a long frame does not run the rain's clock on).
pub const MAX_STEPS: u32 = 4;
/// `0x7A8734`: a frame this short or shorter runs no weather.
const MIN_DT: f32 = 0.009;
/// The sound's tick, seconds (`0x724C3D`, `[0x8B4054]` = 20 ms): the rain's
/// sound controller (`0x474770`) runs on it.
pub const SOUND_TICK: f32 = 0.02;
/// Sound ticks a frame at most (a long frame does not run the clock on).
const MAX_SOUND_TICKS: u32 = 10;

/// How many sound ticks a frame of `dt` runs after `owed` seconds the last
/// ones left, and what this one leaves owed.
pub fn sound_ticks(owed: f32, dt: f32) -> (u32, f32) {
    let owed = owed + dt;
    let ticks = ((owed / SOUND_TICK).floor() as u32).min(MAX_SOUND_TICKS);
    let left = owed - ticks as f32 * SOUND_TICK;
    (ticks, if left > SOUND_TICK { 0.0 } else { left })
}

/// The region's regional resources, read from its `L4RA.BUN`-shaped bundle.
#[derive(Clone, Debug, Default)]
pub struct Resources {
    pub rain: Option<Grid>,
    pub wind: Option<Grid>,
    /// `Normal Fog`, `Night Normal Fog`, `Night Raining Fog`, `Fog Blend
    /// Distance`.
    pub fog: [Option<Grid>; 4],
}

impl Resources {
    pub fn from_bundle(bundle: &[u8]) -> Self {
        let grids = regional_grid::parse_bundle(bundle);
        let find = |name: &str| regional_grid::find(&grids, name).cloned();
        Resources {
            rain: find(weather::RAIN_NAME),
            wind: find("Wind"),
            fog: rain_fog::NAMES.map(find),
        }
    }
}

/// What the rain does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// `0x7FAA50` at 0: no weather, no rain.
    Off,
    /// The original's: the grid's rows gated by the oscillator.
    Weather,
    /// Ours: the oscillator off (`0x8A1D48`), so every row rains always.
    Always,
}

/// How much of the regional fog is drawn (ours: the original draws it
/// always).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FogMode {
    Off,
    /// The fog while it rains, as far as the rain's fog blends.
    Rain,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub mode: Mode,
    /// The original's Rain Splatter (`0x870D10`).
    pub splatter: bool,
    /// `g_ParticleSystemEnable` (`0x870CEC`): the post effects' gate.
    pub particles: bool,
    /// The tint's option (`0x870D04`).
    pub tint: bool,
    pub fog: FogMode,
    /// The quality setting (`0x5B98A0`): 3 and up draws less rain.
    pub quality: i32,
    /// Ours: the particles on a fixed 50 Hz clock (else a step a frame).
    pub fixed_steps: bool,
    /// The sky's PC option `0x870D14` equal to 1 (the clock's transitions).
    pub sky_morph: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: Mode::Weather,
            splatter: true,
            particles: true,
            tint: true,
            fog: FogMode::Rain,
            quality: 1,
            fixed_steps: true,
            sky_morph: false,
        }
    }
}

/// The player's car as the weather reads it (`0x61E700`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// `+0x50..+0x58`.
    pub position: [f32; 3],
    /// `+0xD0`: its orientation, rows the basis images, translation last.
    pub pose: [f32; 16],
    /// Its velocity in the world (the camera's `+0x1E0` tuple, ours).
    pub velocity: [f32; 3],
}

/// The camera's numbers (`view + 0x40`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// `+0x40`, `+0x44`: where it is.
    pub eye: [f32; 3],
    /// `+0x50..+0x58`: its facing.
    pub forward: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    pub dt: f32,
    /// The game's state 6 with this view: free roam or a test run, not a shop.
    pub driving: bool,
    /// `0x571250`: the pause.
    pub frozen: bool,
    pub car: Car,
    pub camera: Camera,
    pub settings: &'a Settings,
    /// `0x46C9A0` (`0x474864`): a NIS stream queued or playing, which holds
    /// the thunder off.
    pub speech_busy: bool,
    /// `0x46C790`: the NIS player idle, which the thunder's request asks
    /// first (`0x48530F`).
    pub speech_ready: bool,
    /// The race kind (`0x89E7B0`): the dyno's 8 asks for no thunder (the
    /// request `0x4852A0`, which `0x474770` calls, at `0x4852C6`).
    pub race_kind: i32,
}

/// One camera drop to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropDraw {
    pub vertices: [rain_camera::Vertex; 4],
    pub offset: [f32; 4],
    pub alpha: f32,
}

/// What the frame hands the renderer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub intensity: f32,
    /// The wet road's fade (`+0x509C`).
    pub fade: f32,
    /// The camera's drops, in the order drawn (those of a frame the gates
    /// allow).
    pub drops: Vec<DropDraw>,
    /// The tint's `0x00RRGGBB` where it is drawn.
    pub tint: Option<u32>,
    /// The screen-effects manager's layer 2 as the tint reads it, where the
    /// rain's gates let it be read (`screen_fx::Manager::tint` adds the
    /// flash's layer 0).
    pub layer2: Option<Slot>,
    /// The fog to draw: `FogValue` and the packed `FogColor`.
    pub fog: Option<FogDraw>,
    /// What the rain's sound controller asked, a 20 ms tick at a time.
    pub sound: Vec<Sound>,
    /// The sound controller after the frame: its event is meant to exist
    /// (`Lifecycle::event`) and its stop word (`fields[5]`), which
    /// `weather_sound` pushes to the event.
    pub sound_event: bool,
    pub sound_stop: i64,
}

/// The fog's draw as a pass takes it: `WORLD`'s `FogValue` and `FogColor`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogDraw {
    /// `0x7A27A0`.
    pub far: f32,
    /// The distance the fog starts at (`0x89E85C`).
    pub near: f32,
    /// `1 / (far - near)`.
    pub inverse: f32,
    /// The lowest factor of the surface's colour kept.
    pub lower: f32,
    /// `FogColor`'s red, green and blue as bytes (`0.75` of the destination's
    /// colour, truncated).
    pub colour: [u8; 3],
    /// How much of the fog is drawn: 1 whole (ours, less while the rain
    /// comes and goes under the Rain setting, so the fog fades with it).
    pub strength: f32,
}

impl FogDraw {
    pub fn of(destination: &Destination, strength: f32) -> Self {
        let near = destination.numbers[3];
        let density = destination.numbers[4];
        let uniforms =
            rain_render::fog_uniforms(f64::from(near), f64::from(density), destination.colour, 0.0);
        FogDraw {
            far: uniforms.value[0] as f32,
            near,
            inverse: uniforms.value[1] as f32,
            lower: uniforms.value[2] as f32,
            colour: [
                (uniforms.colour >> 16) as u8,
                (uniforms.colour >> 8) as u8,
                uniforms.colour as u8,
            ],
            strength,
        }
    }

    /// The fraction of a surface's colour the fog leaves at `distance`
    /// metres: `clamp((far - distance) / (far - near), lower, 1)`, taken
    /// `strength` of the way from 1.
    pub fn factor(&self, distance: f32) -> f32 {
        let whole = ((self.far - distance) * self.inverse).clamp(self.lower, 1.0);
        1.0 - (1.0 - whole) * self.strength
    }

    /// How much of the fog's colour `distance` metres of view depth carry.
    pub fn opacity(&self, distance: f32) -> f32 {
        1.0 - self.factor(distance)
    }

    /// The fog as depth layers (ours): quads across the view at fixed view
    /// depths, each blended over what lies behind it, so a surface takes
    /// the layers in front of it and the sum is the original's per-pixel
    /// factor in steps. The fog's factor is a function of the view's depth
    /// (`0x5BDDE0`'s vertex program: `viewZ`, not the distance), which a
    /// plane at one depth holds exactly. `steps` layers span the ramp from
    /// where the fog starts to where it reaches its lowest factor, each
    /// stepping to the opacity at its span's middle, and one more at the
    /// ramp's end for everything beyond, the sky included. A layer under a
    /// 256th of opacity is left out.
    pub fn slices(&self, steps: usize) -> Vec<Slice> {
        let start = self.near.max(1.0);
        let end = if self.inverse > 0.0 {
            (self.far - self.lower / self.inverse).max(start)
        } else {
            self.far
        }
        .min(MAX_SLICE_DEPTH);
        let top = self.opacity(end).clamp(0.0, 1.0);
        if top < 1.0 / 256.0 || steps == 0 {
            return Vec::new();
        }
        let step = (end - start) / steps as f32;
        let mut layers: Vec<(f32, f32)> = (0..steps)
            .map(|k| {
                let middle = start + (k as f32 + 0.5) * step;
                (
                    start + k as f32 * step,
                    self.opacity(middle).clamp(0.0, 1.0),
                )
            })
            .collect();
        layers.push((end, top));
        let mut out = Vec::with_capacity(layers.len());
        let mut cumulative = 0.0f32;
        for (distance, target) in layers {
            let target = target.max(cumulative);
            let alpha = if cumulative < 1.0 {
                1.0 - (1.0 - target) / (1.0 - cumulative)
            } else {
                0.0
            };
            if alpha >= 1.0 / 256.0 {
                out.push(Slice { distance, alpha });
                cumulative = target;
            }
        }
        out
    }
}

/// One layer of the fog's depth planes: where it lies in view depth and how
/// opaque it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    pub distance: f32,
    pub alpha: f32,
}

/// The farthest a layer lies: the world's far plane is 300 m.
pub const MAX_SLICE_DEPTH: f32 = 295.0;
/// The layers a ramp is cut into (ours).
pub const FOG_LAYERS: usize = 12;

/// `0x7A19E4`: the tyres' grip under a rain of 1.
const WET_GRIP: f32 = 0.975;

/// The rain.
#[derive(Clone, Debug)]
pub struct Rain {
    pub resources: Resources,
    pub covers: Vec<Cover>,
    pub weather: Weather,
    pub life: Lifecycle,
    pub splats: Splats,
    pub precip: Precip,
    pub shared: WindShared,
    pub slot: Slot,
    pub clock: Clock,
    pub destination: Destination,
    /// `+0x4EDC`, `+0x4EE0`, `+0x4EE4`.
    pub weather_colour: [u32; 3],
    pub seed: u32,
    /// The game's seconds (`0x7FB718`).
    pub seconds: f32,
    /// The last frame's setting, [`Rain::road_grip`]'s.
    mode: Mode,
    wind_smoother: Smoother,
    fog_states: [Smoother; 4],
    steps_owed: f32,
    sound_owed: f32,
    last_pose: Option<rain_precip::Pose>,
    vertices: Vec<Vertex>,
    drops_total: u32,
}

impl Rain {
    /// A weather object made as `0x61E150` makes it: dry, the drops and the
    /// 400 particles initialised from the shared generator, every particle
    /// hidden.
    pub fn new(resources: Resources, covers: Vec<Cover>) -> Self {
        let mut seed = SEED;
        let splats = rain_camera::initialize(seed);
        seed = splats.seed;
        let made = rain_precip::initialize(seed, HIDDEN, 0.0, 0.0, 0);
        seed = made.seed;
        let wind_smoother = Smoother::new(
            resources
                .wind
                .as_ref()
                .map_or(0, |g| g.rows.first().map_or(0, Vec::len)),
        );
        let fog_states = std::array::from_fn(|i| {
            Smoother::new(
                resources.fog[i]
                    .as_ref()
                    .map_or(0, |g| g.rows.first().map_or(0, Vec::len)),
            )
        });
        Rain {
            resources,
            covers,
            weather: Weather::default(),
            life: Lifecycle::default(),
            splats,
            precip: made.precip,
            shared: WindShared::default(),
            slot: Slot::empty(),
            clock: Clock::new(),
            destination: Destination {
                numbers: [0.0; 5],
                colour: 0,
            },
            weather_colour: [0; 3],
            seed,
            seconds: 0.0,
            mode: Mode::Off,
            wind_smoother,
            fog_states,
            steps_owed: 0.0,
            sound_owed: 0.0,
            last_pose: None,
            vertices: Vec::new(),
            drops_total: 0,
        }
    }

    /// The precipitation's triangles of the last frame, world space, six a
    /// quad, in the order drawn.
    pub fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    /// The camera drops drawn so far (for the run log).
    pub fn drops_drawn(&self) -> u32 {
        self.drops_total
    }

    /// What the rain leaves of the player's tyres' grip at `(x, y)`
    /// (`0x5A4D80` through `0x5ED5D0`): the weather's own query of the
    /// region's grid there (`0x61E380`), at most a 40th off at a row of 1
    /// (`0x7A19E4`, 0.975). Whole with the rain off (ours) or none here.
    pub fn road_grip(&self, x: f32, y: f32) -> f32 {
        let Some(grid) = self.resources.rain.as_ref() else {
            return 1.0;
        };
        if self.mode == Mode::Off {
            return 1.0;
        }
        let always = self.mode == Mode::Always;
        let seconds = f64::from(self.seconds);
        let rain = crate::weather::target(grid, f64::from(x), f64::from(y), seconds, always, false);
        (1.0 - (1.0 - f64::from(WET_GRIP)) * rain.value) as f32
    }

    /// The game's seconds the weather runs on, for a replay's snapshot.
    pub fn clock(&self) -> f32 {
        self.seconds
    }

    /// That clock put back with the snapshot.
    pub fn set_clock(&mut self, seconds: f32) {
        self.seconds = seconds;
    }

    fn has_rain(&self) -> bool {
        self.precip.current[..4].iter().any(|&count| count != 0)
    }

    /// One frame: the order of `0x5CAAD0`.
    pub fn frame(&mut self, input: &Input) -> Output {
        let settings = input.settings;
        self.mode = settings.mode;
        let mut out = Output::default();
        self.vertices.clear();
        let prior_intensity = f64::from(self.weather.intensity);

        // `0x614300` before the scene, on the intensity of the last frame.
        let grids: [Option<&Grid>; 4] = std::array::from_fn(|i| self.resources.fog[i].as_ref());
        let eye = [
            f64::from(input.camera.eye[0]),
            f64::from(input.camera.eye[1]),
        ];
        if grids[0].is_some() && grids[1].is_some() {
            let (blended, _) = rain_fog::fog_at(
                grids,
                &mut self.fog_states,
                eye,
                f64::from(self.clock.phase),
                self.clock.night != 0,
                prior_intensity,
                self.destination,
                self.weather_colour,
                [true; 4],
                [true; 4],
            );
            if blended.success {
                self.destination = blended.destination;
                self.weather_colour = blended.weather_colour;
            }
        }

        // `0x61F120`.
        let gates = Gates {
            driving: input.driving,
            frozen: input.frozen,
            enabled: settings.mode != Mode::Off,
            manager: self.resources.rain.is_some(),
            quality: settings.quality,
            transition: 1.0,
        };
        let live = input.driving && !input.frozen && input.dt > MIN_DT;
        if live {
            rain_camera::step(
                &mut self.splats,
                &StepInput {
                    dt: input.dt,
                    camera_vector: input.car.velocity,
                    intensity: self.weather.intensity,
                    sheltered: self.precip.car_cover,
                    quality: settings.quality,
                    hold_timers: false,
                },
            );
        }
        let ran = self.weather.update(&WeatherFrame {
            dt: input.dt,
            seconds: self.seconds,
            camera_xy: [input.camera.eye[0], input.camera.eye[1]],
            grid: self.resources.rain.as_ref(),
            gates,
            oscillator_disabled: settings.mode == Mode::Always,
            oscillator_forced: false,
        });
        match ran {
            Ran::Updated => {
                let steps = self.steps_this_frame(input.dt, settings.fixed_steps);
                let step_seconds = if settings.fixed_steps { STEP } else { input.dt };
                if self.weather.intensity != 0.0 || self.has_rain() {
                    for _ in 0..steps {
                        self.step_particles(input, step_seconds);
                    }
                }
            }
            Ran::Disabled | Ran::Frozen | Ran::Skipped => {}
        }
        if matches!(ran, Ran::Updated | Ran::Frozen) {
            // The slot of the tint: the fog's colour words and the intensity.
            self.slot = rain_tint::rain_slot(
                self.weather_colour,
                f64::from(self.weather.intensity),
                self.slot.age,
                [0.0; 16],
            );
        }
        out.intensity = self.weather.intensity;
        out.fade = self.weather.fade;

        // `0x613A70`: the precipitation, where the rain is on and the post
        // effects' gate is open.
        let drawing = input.driving && settings.mode != Mode::Off && settings.particles;
        if drawing && matches!(ran, Ran::Updated | Ran::Frozen) {
            if let Some(pose) = &self.last_pose {
                let facing = rain_precip::camera_facing(input.camera.forward, &pose.inverse_pose);
                rain_precip::vertices(
                    &self.precip,
                    facing,
                    &pose.draw_pose,
                    &DrawGates::default(),
                    &mut self.vertices,
                );
            }
        }

        // `0x5C7AB0`: the camera's drops, after the precipitation.
        if rain_camera::post_gate(6, settings.splatter, settings.particles)
            && input.driving
            && settings.mode != Mode::Off
        {
            let visible = rain_camera::visible(&self.splats);
            out.drops.reserve_exact(visible.len());
            for splat in visible {
                let inputs = rain_camera::draw_inputs(splat);
                out.drops.push(DropDraw {
                    vertices: inputs.vertices,
                    offset: inputs.offset,
                    alpha: inputs.alpha,
                });
            }
            self.drops_total += out.drops.len() as u32;
        }

        // `0x5C7860`, after the drops: the tint.
        let none = Slot::empty();
        if settings.mode != Mode::Off && settings.particles {
            out.layer2 = Some(self.slot.clone());
            if rain_tint::tint_gate(&self.slot, &none, u32::from(settings.tint)) {
                out.tint = Some(rain_tint::tint_color(&self.slot, &none).packed);
            }
        }
        // `0x5D7580`: the slot's end of frame.
        self.slot = rain_tint::end_frame_slot(&self.slot);

        // The fog the scene is drawn with, as the destination holds it.
        let raining = self.weather.intensity > 0.0;
        let fog_on = match settings.fog {
            FogMode::Off => false,
            FogMode::Rain => raining,
            FogMode::Always => true,
        };
        if input.driving && fog_on && self.destination.numbers[4] != 0.0 {
            let strength = if settings.fog == FogMode::Rain {
                self.weather.intensity.clamp(0.0, 1.0)
            } else {
                1.0
            };
            out.fog = Some(FogDraw::of(&self.destination, strength));
        }

        // `0x474770`'s sound controller, on the sound's 20 ms tick (ours: the
        // ticks the frame owes run here, each on the intensity as it stands).
        let (ticks, owed) = sound_ticks(self.sound_owed, input.dt);
        self.sound_owed = owed;
        for _ in 0..ticks {
            let asked = self.life.step(
                self.weather.intensity,
                SOUND_TICK,
                &weather::Context {
                    speech_busy: input.speech_busy,
                    speech_ready: input.speech_ready,
                    special: input.race_kind,
                    ..weather::Context::default()
                },
                &mut self.seed,
            );
            out.sound.extend(asked);
        }
        out.sound_event = self.life.event;
        out.sound_stop = self.life.fields[5];

        // `0x60FAA0`, last of the frame.
        if input.driving && !input.frozen {
            self.seconds = f(f64::from(self.seconds) + f64::from(input.dt)) as f32;
            rain_fog::clock_step(
                &mut self.clock,
                &ClockInput {
                    seconds: self.seconds,
                    dt: input.dt,
                    game_driving: true,
                    enabled: true,
                    transitions: true,
                    option_one: settings.sky_morph,
                },
            );
        }
        out
    }

    /// How many particle steps this frame runs: one, or the 50 Hz clock's.
    fn steps_this_frame(&mut self, dt: f32, fixed: bool) -> u32 {
        if !fixed {
            return 1;
        }
        self.steps_owed += dt;
        let steps = ((self.steps_owed / STEP).floor() as u32).min(MAX_STEPS);
        self.steps_owed -= steps as f32 * STEP;
        if self.steps_owed > STEP {
            self.steps_owed = 0.0;
        }
        steps
    }

    /// `0x61E700`: the car's pose, the wind, the population, the covers and the
    /// 400 particles.
    fn step_particles(&mut self, input: &Input, dt: f32) {
        let car = &input.car;
        let pose_row = [car.pose[0], car.pose[1], car.pose[2]];
        let Some(posed) = rain_precip::pose(
            &car.pose,
            car.position,
            pose_row,
            self.precip.prior_yaw,
            car.velocity,
            true,
            self.precip.extent,
        ) else {
            return;
        };
        // The wind of the `Wind` resource at the camera.
        let angle = self.resources.wind.as_ref().map(|grid| {
            regional_grid::regional(
                grid,
                &mut self.wind_smoother,
                f64::from(input.camera.eye[0]),
                f64::from(input.camera.eye[1]),
                rain_fog::DEFAULT_RADIUS,
                true,
                true,
            );
            self.wind_smoother
                .getter_values(true)
                .get(1)
                .copied()
                .unwrap_or(0.0)
        });
        let stepped = rain_precip::wind_step(
            &mut self.precip.wind,
            &mut self.shared,
            self.seed,
            dt,
            &posed.inverse_pose,
            angle,
        );
        self.seed = stepped.seed;
        let population = rain_precip::population(
            self.weather.intensity,
            self.precip.fractions,
            self.precip.desired,
            [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            false,
        );
        self.precip.desired = population.desired;
        self.precip.fractions = population.fractions;
        let probes = rain_precip::cover_probes(&self.covers, car.position, pose_row, 1, 0);
        self.precip.car_cover = probes.car_cover;
        self.precip.ahead_cover = probes.ahead_cover;
        self.precip.extent = posed.correction.field5090 as f32;
        self.precip.prior_yaw = posed.yaw_word;
        let desired = self.precip.desired;
        rain_precip::frame(
            &mut self.precip,
            &desired,
            &FrameInputs {
                yaw_delta: posed.yaw_delta,
                correction: posed.correction.vector,
                y_center: 0.0,
                z_base: 0.0,
                car_cover: probes.car_cover,
                ahead_cover: probes.ahead_cover,
            },
        );
        self.last_pose = Some(posed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional_grid::test_support::game_file;

    /// A car standing at `(x, y, z)` facing the +x axis, level.
    fn car_at(position: [f32; 3], velocity: [f32; 3]) -> Car {
        Car {
            position,
            pose: [
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                position[0],
                position[1],
                position[2],
                1.0,
            ],
            velocity,
        }
    }

    fn camera_behind(car: &Car) -> Camera {
        Camera {
            eye: [
                car.position[0] - 6.0,
                car.position[1],
                car.position[2] + 2.0,
            ],
            forward: [0.96, 0.0, -0.28],
        }
    }

    fn input<'a>(car: Car, settings: &'a Settings, frozen: bool) -> Input<'a> {
        Input {
            dt: 1.0 / 30.0,
            driving: true,
            frozen,
            car,
            camera: camera_behind(&car),
            settings,
            speech_busy: false,
            speech_ready: true,
            race_kind: 0,
        }
    }

    fn bayview() -> Option<(Resources, Vec<Cover>)> {
        let bundle = game_file("nfsu2/TRACKS/L4RA.BUN")?;
        let paths = game_file("nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin")?;
        Some((
            Resources::from_bundle(&bundle),
            rain_precip::covers_of(&crate::shops::parse_zones(&paths)),
        ))
    }

    /// Bayview's own resources are all found, and a region without them
    /// (the test tracks) makes dry weather.
    #[test]
    fn the_region_resources_come_out_of_the_bundle() {
        let Some((resources, covers)) = bayview() else {
            return;
        };
        assert!(resources.rain.is_some() && resources.wind.is_some());
        assert!(resources.fog.iter().all(Option::is_some));
        assert_eq!(covers.len(), 118);
        let mut dry = Rain::new(Resources::default(), Vec::new());
        let settings = Settings {
            mode: Mode::Always,
            ..Settings::default()
        };
        let car = car_at([0.0, 0.0, 1.0], [10.0, 0.0, 0.0]);
        for _ in 0..300 {
            let out = dry.frame(&input(car, &settings, false));
            assert_eq!(out.intensity, 0.0);
            assert!(out.sound.is_empty());
        }
        assert!(dry.vertices().is_empty());
    }

    /// A wet place in Bayview with the oscillator off: the intensity rises to
    /// the row's, the particles come down, the camera's drops draw, the tint
    /// and the fog follow it, and the sound is asked for once.
    #[test]
    fn it_rains_where_the_grid_says_and_draws_it() {
        let Some((resources, covers)) = bayview() else {
            return;
        };
        let (x, y) = (-2000.0, -1000.0);
        let row_intensity = f64::from({
            let grid = resources.rain.as_ref().unwrap();
            let found = grid.query(x, y);
            grid.row(found.row)[0] as f32
        });
        let settings = Settings {
            mode: Mode::Always,
            ..Settings::default()
        };
        let mut rain = Rain::new(resources, covers);
        let car = car_at([x as f32, y as f32, 20.0], [25.0, 0.0, 0.0]);
        let mut created = 0;
        let mut released = 0;
        let mut last = Output::default();
        let mut most_vertices = 0;
        let mut drops_seen = false;
        for _ in 0..900 {
            last = rain.frame(&input(car, &settings, false));
            created += last
                .sound
                .iter()
                .filter(|s| matches!(s, Sound::CreateWeather))
                .count();
            released += last
                .sound
                .iter()
                .filter(|s| matches!(s, Sound::Release))
                .count();
            most_vertices = most_vertices.max(rain.vertices().len());
            drops_seen |= !last.drops.is_empty();
        }
        assert!(
            (f64::from(last.intensity) - row_intensity).abs() < 0.02,
            "{} v {row_intensity}",
            last.intensity
        );
        assert_eq!((created, released), (1, 0));
        // The road under it is as wet as the row, and dry with no rain.
        let grip = f64::from(rain.road_grip(x as f32, y as f32));
        assert!(row_intensity > 0.0);
        assert!(
            (grip - (1.0 - 0.025 * row_intensity)).abs() < 1e-6,
            "{grip}"
        );
        // The visible particles are the intensity's share of 400, each a quad.
        let wanted = (row_intensity * 400.0) as usize;
        assert!(
            most_vertices / 6 > wanted / 2,
            "{} quads for {wanted}",
            most_vertices / 6
        );
        assert!(most_vertices / 6 <= wanted + 8);
        assert!(drops_seen);
        assert!(last.tint.is_some());
        let fog = last.fog.expect("fog under rain");
        assert!(fog.factor(10.0) > fog.factor(240.0));
        assert!(fog.strength > 0.5);
        // The weather switched off: the intensity is 0 and nothing is drawn.
        let dry = Settings {
            mode: Mode::Off,
            ..settings
        };
        for _ in 0..30 {
            last = rain.frame(&input(car, &dry, false));
        }
        assert_eq!(last.intensity, 0.0);
        assert!(rain.vertices().is_empty());
        assert_eq!(rain.road_grip(x as f32, y as f32), 1.0);
    }

    /// The rain on the road comes and goes by the game's seconds, so a
    /// replay from a snapshot reads the race's own grip only with the clock
    /// put back as well ([`Rain::set_clock`]).
    #[test]
    fn a_replay_with_its_clock_put_back_meets_the_same_rain() {
        let Some((resources, covers)) = bayview() else {
            return;
        };
        let (x, y) = (-2000.0f32, -1000.0f32);
        let settings = Settings {
            mode: Mode::Weather,
            ..Settings::default()
        };
        let car = car_at([x, y, 20.0], [25.0, 0.0, 0.0]);
        let mut rain = Rain::new(resources, covers);
        rain.frame(&input(car, &settings, false));
        let clock = rain.clock();
        let mut run = |rain: &mut Rain| -> Vec<u32> {
            (0..60 * 200)
                .map(|_| {
                    let grip = rain.road_grip(x, y);
                    rain.frame(&input(car, &settings, false));
                    grip.to_bits()
                })
                .collect()
        };
        let race = run(&mut rain);
        assert!(race.iter().any(|&grip| f32::from_bits(grip) < 1.0));
        assert!(race.iter().any(|&grip| f32::from_bits(grip) == 1.0));
        rain.set_clock(clock);
        assert_eq!(run(&mut rain), race);
    }

    /// The sound controller runs on the 20 ms tick whatever the frame: a
    /// second of frames of any length is 50 ticks, and a long frame runs a
    /// few and drops the rest.
    #[test]
    fn the_sound_runs_on_its_own_tick() {
        for frames_a_second in [20.0f32, 30.0, 45.0, 60.0, 120.0] {
            let dt = 1.0 / frames_a_second;
            let (mut owed, mut total) = (0.0, 0);
            for _ in 0..(frames_a_second as u32 * 10) {
                let (ticks, left) = sound_ticks(owed, dt);
                assert!(ticks <= 3, "{ticks} ticks at {frames_a_second} fps");
                owed = left;
                total += ticks;
            }
            assert!(
                (499..=500).contains(&total),
                "{total} at {frames_a_second} fps"
            );
        }
        let (ticks, left) = sound_ticks(0.0, 2.0);
        assert_eq!((ticks, left), (MAX_SOUND_TICKS, 0.0));
        let (ticks, left) = sound_ticks(0.012, 0.01);
        assert_eq!(ticks, 1);
        assert!((left - 0.002).abs() < 1e-6);
    }

    /// A frozen frame (the pause) keeps the intensity and the drops and
    /// still draws the rain; the frame of a shop (not driving) draws none.
    #[test]
    fn a_pause_keeps_the_rain_and_a_shop_hides_it() {
        let Some((resources, covers)) = bayview() else {
            return;
        };
        let settings = Settings {
            mode: Mode::Always,
            ..Settings::default()
        };
        let mut rain = Rain::new(resources, covers);
        let car = car_at([-2000.0, -1000.0, 20.0], [20.0, 0.0, 0.0]);
        for _ in 0..600 {
            rain.frame(&input(car, &settings, false));
        }
        let held = rain.weather;
        let splats = rain.splats.clone();
        let paused = rain.frame(&input(car, &settings, true));
        assert_eq!(rain.weather, held);
        assert_eq!(rain.splats, splats);
        assert!(!rain.vertices().is_empty());
        assert_eq!(paused.intensity, held.intensity);
        let shop = Input {
            driving: false,
            ..input(car, &settings, false)
        };
        let out = rain.frame(&shop);
        assert!(rain.vertices().is_empty() && out.drops.is_empty() && out.tint.is_none());
    }

    /// The camera velocity's correction keeps the rain in the world: the car
    /// drives a metre between two frames and the same quads' vertices do not
    /// move with it.
    #[test]
    fn the_rain_stands_in_the_world_as_the_car_drives() {
        let Some((resources, _)) = bayview() else {
            return;
        };
        let settings = Settings {
            mode: Mode::Always,
            ..Settings::default()
        };
        let mut rain = Rain::new(resources, Vec::new());
        let speed = 30.0f32;
        let mut x = -2000.0f32;
        let drive = |x: f32| car_at([x, -1000.0, 20.0], [speed, 0.0, 0.0]);
        for _ in 0..600 {
            rain.frame(&input(drive(x), &settings, false));
            x += speed / 30.0;
        }
        let world = |rain: &Rain| -> Vec<(usize, [f32; 3])> {
            let pose = rain.last_pose.as_ref().expect("a pose").draw_pose;
            let [now, _] = rain.precip.history_indices;
            rain.precip
                .records
                .iter()
                .enumerate()
                .filter(|(_, r)| r.status == 0 && r.kind == 0)
                .map(|(i, r)| {
                    (
                        i,
                        rain_precip::to_world(r.histories[now].map(f64::from), &pose),
                    )
                })
                .collect()
        };
        let before = world(&rain);
        rain.frame(&input(drive(x), &settings, false));
        let after = world(&rain);
        let mut moved_with_the_car = 0usize;
        let mut compared = 0usize;
        for (index, a) in &before {
            if let Some((_, b)) = after.iter().find(|(j, _)| j == index) {
                compared += 1;
                // The car moved a metre; a particle's own fall is under a
                // metre a step and its x does not move with the car.
                if (b[0] - a[0]).abs() > 0.9 {
                    moved_with_the_car += 1;
                }
            }
        }
        assert!(compared > 100, "{compared} particles in both frames");
        assert!(
            moved_with_the_car * 10 < compared,
            "{moved_with_the_car} of {compared} moved with the car"
        );
    }

    /// The fog's depth layers add up to the original's factor: every layer's
    /// alpha composed in front of a surface gives its opacity within a step of
    /// the ramp, the last holds the lowest factor for everything beyond.
    #[test]
    fn the_fog_layers_compose_to_the_originals_factor() {
        let dense = FogDraw {
            far: 250.0,
            near: 5.0,
            inverse: 1.0 / 245.0,
            lower: 0.0,
            colour: [110, 110, 110],
            strength: 1.0,
        };
        let layers = dense.slices(FOG_LAYERS);
        assert!(layers.len() >= FOG_LAYERS);
        assert!(layers
            .windows(2)
            .all(|pair| pair[0].distance < pair[1].distance));
        let behind = |distance: f32| {
            layers
                .iter()
                .filter(|layer| layer.distance <= distance)
                .fold(1.0f32, |kept, layer| kept * (1.0 - layer.alpha))
        };
        // A surface past the last layer keeps what the original keeps there.
        assert!((behind(280.0) - dense.factor(280.0)).abs() < 0.01);
        assert!(behind(2.0) == 1.0);
        for distance in [40.0, 90.0, 140.0, 200.0, 245.0] {
            // Within the layers' own step (about a twelfth of the ramp).
            assert!(
                (behind(distance) - dense.factor(distance)).abs() < 0.12,
                "{distance}: {} v {}",
                behind(distance),
                dense.factor(distance)
            );
        }
        // The normal fog: it starts at 200 m and keeps half at most.
        let normal = FogDraw {
            near: 200.0,
            inverse: 1.0 / 50.0,
            lower: 0.5,
            colour: [133, 186, 200],
            ..dense
        };
        let layers = normal.slices(FOG_LAYERS);
        assert!(!layers.is_empty() && layers[0].distance >= 200.0);
        let kept = layers
            .iter()
            .fold(1.0f32, |kept, layer| kept * (1.0 - layer.alpha));
        assert!((kept - 0.5).abs() < 0.01, "{kept}");
        // No fog, no layers; a faint one, none under a 256th.
        assert!(FogDraw {
            lower: 1.0,
            ..normal
        }
        .slices(FOG_LAYERS)
        .is_empty());
        assert!(FogDraw {
            strength: 0.0,
            ..normal
        }
        .slices(FOG_LAYERS)
        .is_empty());
    }

    /// The textures' names hash to the keys the packets found them by.
    #[test]
    fn the_textures_are_found_by_their_names_hashes() {
        use crate::sky::bstring_hash;
        assert_eq!(bstring_hash("RAINDROP"), RAINDROP_HASH);
        assert_eq!(bstring_hash("RAINDROPPC"), RAINDROP_PC_HASH);
        assert_eq!(bstring_hash("WHITE16X16_NOALPHA"), WHITE_HASH);
    }
}
