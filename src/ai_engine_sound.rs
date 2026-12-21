//! The racers' engines (item 160's S13; `tools/research-opponents/
//! S13_STEP4.md` Task 1, `s13_step4_ai_engine.py`): what the original builds
//! for an AI car's engine and how it is fed.
//!
//! - **What sounds** (`0x476B50`, `CARSFX_AIEngine` `0x473CE0`, `0x461300`):
//!   the AEMS layer of the racer's own car's row (the player's map, its
//!   fitted engine package's level), no Ginsu recording.
//! - **What feeds it** (`SFXCTL_AIPhysics`, `0x47C490`): not the racer's
//!   physics rpm but a sound-only engine: a drive state over five
//!   hysteresis detectors (`0x45B4C0`, `0x46D620`), a slew rate by gear and
//!   mode (`0x45D560`), the gas (`0x45D670`: the nitrous firing, or the
//!   drive state 3), the sound rpm `x` (`0x470D50`), the load (`0x470EE0`)
//!   and a sound gear from the speed (`0x45D7E0`, `0x45D720`).
//! - **Under a race intro** (`0x47C490`'s test, `+0xD8`; `0x46FA30`): the
//!   scene's sound control (`nis_actions::RevControl`) plays every AI car's
//!   engine as the player's, the requests going to each car's receiver
//!   (`0x4392E0`, `0x459550`) with no test of which car it is; only the
//!   clock runs of the sound-only engine, and the transient's launch is
//!   held (`0x45CD6C`). The race plays it until the go (main.rs).
//! - **The engine controller** (`SFXCTL_Engine` for an AI car, the port's
//!   `aems::Mixer::step_ai`): the gear change on record 17 with the gear
//!   before that the physics forces, the acceleration transient
//!   (`accel_trans`, S13 step 5) on record 3 or 6, so each racer flares at
//!   GO, no launch rate limit, no cruise blip, no `HybridMotor` (no shares,
//!   Ginsu, limiter or loop).
//! - **The inputs** (`0x4610F0`): IN1 over the row's range, IN3 the load,
//!   the engine's level the master, and IN16 the detune (`0x82CB4C`: -200,
//!   -100, 0, +100, +200, -300 ... per AI engine made) times the Doppler
//!   (`0x45E1F0`: four updates' average of `343 / (343 + dd / dt)` on the
//!   whole-metre distance to the listener, 1 when either distance is 0),
//!   `f = 1 + (dop - 1) x 0.6` held to 0.8..1.2.
//! - **The level** is the mix maps' opponent family's engine object
//!   (`0x40020000`), channel 0, inside the graph's IN4/IN5 as
//!   `(E[+0xE0] x channel0 >> 15) - 32767` (`0x46113B`..`0x461198`; the
//!   racer's [`aems::Mixer::set_channel`]), and the options' scale on its
//!   voices; the racers add into the engine's f32 grain, which goes on into
//!   the one sum of every sound before its one clip (MIX G1, G7). Until
//!   2026-10-20 they played at full channel inside the graph and were added
//!   into the player's clipped buffer at their gain over the player's,
//!   which ran several times full scale whenever the player's engine
//!   channel fell.

use std::sync::{Arc, Mutex};

use crate::aems;

/// The racers' mode, which picks the rate and the gear's pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Normal,
    StreetX,
    Drift,
}

/// `0x45D560`'s base, gear table and off-throttle factor by mode
/// (`0x788628`.., `0x788654`.., `0x788680`..).
fn rate_terms(mode: Mode) -> (f32, [f32; 9], f32) {
    match mode {
        Mode::Normal => (
            3.02,
            [40.0, 40.0, 40.5, 21.0, 12.0, 6.5, 3.6, 2.0, 1.0],
            2.5,
        ),
        Mode::StreetX => (4.0, [40.0, 40.0, 30.5, 12.5, 6.0, 3.5, 2.6, 1.5, 1.0], 1.5),
        Mode::Drift => (3.0, [40.0, 40.0, 40.5, 21.0, 12.0, 7.5, 3.6, 2.0, 1.0], 1.5),
    }
}

/// `0x45D720`'s factor by mode (`0x7886DC`, `0x7886E0`, `0x7886E4`).
fn pick_factor(mode: Mode) -> f32 {
    match mode {
        Mode::Normal => 1.22,
        Mode::StreetX => 1.25,
        Mode::Drift => 1.65,
    }
}

/// `0x7886AC`: the x under which a gear changes down, by gear.
pub const T_DOWN: [f32; 9] = [
    6000.0, 6000.0, 5700.0, 6200.0, 6650.0, 7000.0, 7300.0, 7400.0, 7500.0,
];
const MPH: f32 = 2.237;
/// `0x78A05C`, `0x78A060`, `0x7886E8`, `0x7886D8`, `0x784358`, `0x78BC00`.
const RATE_SCALE: f32 = 33.333_336;
const UP_X: f32 = 9300.0;
const JITTER: f32 = 700.0;
const SHARE_DIV: f32 = 0.180_000_01;
const SHARE_MIN: f32 = 0.1;
const STEER_DEG: f32 = 0.005_493_248;

/// `0x5768A0`'s moving average, its sum kept as the original keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Average {
    buf: Vec<f32>,
    count: usize,
    cur: usize,
    sum: f32,
    pub avg: f32,
}

impl Average {
    pub fn new(n: usize) -> Self {
        Self {
            buf: vec![0.0; n.max(1)],
            count: 0,
            cur: 0,
            sum: 0.0,
            avg: 0.0,
        }
    }

    /// `0x576970` then `0x576910`.
    pub fn push(&mut self, v: f32) {
        let n = self.buf.len();
        if self.count < n {
            self.count += 1;
        }
        self.buf[self.cur] = v;
        self.cur = (self.cur + 1) % n;
        let mut sum = 0.0f32;
        for x in &self.buf {
            sum += x;
        }
        self.sum = sum;
        self.avg = (1.0 / self.count.max(1) as f32) * sum;
    }
}

/// `0x45B4C0`: on at once over `hi`, or after `t_on` over `lo`; off after
/// `t_off` at or under `lo`, every comparison after the scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Detector {
    lo: f32,
    hi: f32,
    t_on: f32,
    t_off: f32,
    scale: f32,
    pub average: Average,
    pub on: bool,
    timer_on: f32,
    timer_off: f32,
}

impl Detector {
    fn new(lo: f32, hi: f32, t_on: f32, t_off: f32, scale: f32, n: usize) -> Self {
        Self {
            lo,
            hi,
            t_on,
            t_off,
            scale,
            average: Average::new(n),
            on: false,
            timer_on: t_on,
            timer_off: -1.0,
        }
    }

    fn step(&mut self, value: f32, dt: f32) {
        self.average.push(value);
        let f = self.average.avg * self.scale;
        if !self.on {
            if f > self.hi * self.scale {
                self.on = true;
                self.timer_off = self.t_off;
            } else if f > self.lo * self.scale {
                self.timer_on -= dt;
                if self.timer_on < 0.0 {
                    self.on = true;
                    self.timer_off = self.t_off;
                }
            } else {
                self.timer_on = self.t_on;
            }
        } else if f > self.lo * self.scale {
            self.timer_off = self.t_off;
        } else {
            self.timer_off -= dt;
            if self.timer_off < 0.0 {
                self.on = false;
                self.timer_on = self.t_on;
            }
        }
    }
}

/// The sub-object at `+0xFC` (`0x47BCC0`, `0x46D620`): the states 0 and 1
/// not racing, 2 slow, 3 driving, 4 losing speed, 5 and 6 losing it while
/// steering right or left.
#[derive(Clone, Debug, PartialEq)]
pub struct DriveState {
    pub detectors: [Detector; 5],
    pub state: u8,
    since: f32,
}

impl Default for DriveState {
    fn default() -> Self {
        Self {
            detectors: [
                Detector::new(1.0, 3.0, 0.5, 0.5, 1.0, 15),
                Detector::new(-1.0, -3.0, 0.5, 0.5, -1.0, 15),
                Detector::new(0.0, 1.0, 0.4, 0.5, 1.0, 3),
                Detector::new(-0.1, -1.0, 0.1, 0.5, -1.0, 3),
                Detector::new(80.0, 30.0, 0.2, 0.5, -1.0, 2),
            ],
            state: 0,
            since: 0.0,
        }
    }
}

impl DriveState {
    fn set(&mut self, state: u8, now: f32) {
        self.since = now;
        self.state = state;
    }

    #[allow(clippy::too_many_arguments)]
    fn update(&mut self, dt: f32, now: f32, car: &Car, throttle: f32) {
        let mut y = (car.steer_word & 0xFFFF) as f32 * STEER_DEG;
        if y > 180.0 {
            y -= 360.0;
        }
        self.detectors[0].step(y, dt);
        self.detectors[1].step(y, dt);
        let gain = car.speed - car.prev_velocity_len;
        self.detectors[2].step(gain, dt);
        self.detectors[3].step(gain, dt);
        self.detectors[4].step(throttle, dt);
        let not_racing = matches!(car.stage, 0 | 2 | 3);
        let slow = car.speed * MPH < 5.0;
        let gaining = self.detectors[2].on;
        let losing = self.detectors[3].on;
        let right = losing && self.detectors[0].on;
        let left = losing && self.detectors[1].on;
        match self.state {
            0 => self.set(if not_racing { 1 } else { 3 }, now),
            1 => {
                if !not_racing {
                    self.set(3, now);
                }
            }
            2 => {
                if gaining {
                    self.set(3, now);
                }
            }
            3 => {
                if now - 1.0 < self.since {
                    return;
                }
                if right {
                    self.set(5, now);
                } else if left {
                    self.set(6, now);
                } else if losing {
                    self.set(4, now);
                } else if slow {
                    self.set(2, now);
                }
            }
            4 => {
                if self.since <= now - 0.5 {
                    if right {
                        self.set(5, now);
                    } else if left {
                        self.set(6, now);
                    } else if gaining && !losing {
                        self.set(3, now);
                    }
                }
            }
            _ => {
                if now - 0.5 < self.since {
                    return;
                }
                if gaining {
                    self.set(if losing { 4 } else { 3 }, now);
                } else if losing {
                    self.set(4, now);
                }
            }
        }
    }
}

/// What the sound-only engine reads of a racer's car each update.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Car {
    /// `C+0x430`, m/s, and the velocity's length the frame before
    /// (`C+0x520`).
    pub speed: f32,
    pub prev_velocity_len: f32,
    /// `D+0x1E0`: the driver's steering word.
    pub steer_word: i32,
    /// `C+0x434`: the car's gear, 0 reverse.
    pub car_gear: i32,
    /// `0x5B5930`: the car's top speed, m/s; its forward gears.
    pub top: f32,
    pub gears: i32,
    /// `0x59FA30`: its nitrous fires.
    pub nitrous: bool,
    /// `*0x890118`: the race's stage, 4 in free roam.
    pub stage: u8,
    /// What the transient reads (`accel_trans`): the dyno (`0x89E7B0` 8,
    /// never with racers; a drag's racers launch), and the change-up point
    /// by gear, rpm (`0x5ECD30`: the mellow mover's table, the full car's
    /// gearbox, 0 on the belt).
    pub dyno: bool,
    pub change_up: [f32; 9],
}

/// What the receiver gets (`+0x44` .. `+0x54`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Output {
    pub load: f32,
    pub x: f32,
    pub gas: bool,
    pub gear: i32,
    pub gear_prev: i32,
    pub throttle: f32,
    /// The throttle of the update before (`+0x90`, `0x47C61C`).
    pub throttle_last: f32,
    pub state: u8,
}

fn slew(value: f32, target: f32, step: f32) -> f32 {
    let up = value + step;
    if target > up {
        return up;
    }
    let down = value - step;
    if target < down {
        return down;
    }
    target
}

/// `SFXCTL_AIPhysics`'s simulated engine (`0x47C490` from `0x47C59D`).
#[derive(Clone, Debug, PartialEq)]
pub struct Physics {
    pub mode: Mode,
    seed: u32,
    pub drive: DriveState,
    time: f32,
    pub gear: i32,
    pub gear_prev: i32,
    pub x: f32,
    pub load: f32,
    pub throttle: f32,
    /// `+0x90`: the throttle before its own engine's last update
    /// (`0x47C61C`), which the scene's sound control leaves alone.
    throttle_last: f32,
    pub gas: bool,
    share: f32,
    jitter: f32,
}

impl Physics {
    /// At reset (`0x45D210`, `0x45D3F0`): x 1,000, gear 2, load 0; `seed`
    /// the jitter's draws (ours; the original's shared `0x7EA624`).
    pub fn new(mode: Mode, seed: u32) -> Self {
        Self {
            mode,
            seed: seed | 1,
            drive: DriveState::default(),
            time: 0.0,
            gear: 2,
            gear_prev: 2,
            x: 1000.0,
            load: 0.0,
            throttle: 0.0,
            throttle_last: 0.0,
            gas: false,
            share: 0.0,
            jitter: 0.0,
        }
    }

    /// `0x45D560`: the slew's step for this update.
    pub fn rate(&self, dt: f32) -> f32 {
        let (base, table, slack) = rate_terms(self.mode);
        let gear = self.gear.clamp(0, 8) as usize;
        let mut r = base * table[gear] * if self.gas { 1.0 } else { slack };
        if self.gear <= 4 {
            r *= self.share;
        }
        dt * RATE_SCALE * r
    }

    /// `0x45D720`: the gear for the speed, held to 2 .. the gears plus 1.
    pub fn pick(&self, speed: f32, top: f32, gears: i32) -> i32 {
        let g = (speed / top.max(0.1) * pick_factor(self.mode) * 8.0) as i32;
        g.max(2).min(gears + 1)
    }

    /// One update of `dt` seconds, the gear change's state `shift_state`
    /// (0 none).
    pub fn update(&mut self, dt: f32, car: &Car, shift_state: u8) -> Output {
        self.time += dt;
        self.drive.update(dt, self.time, car, self.throttle);
        let rate = self.rate(dt);
        let v = self.drive.detectors[2].average.avg.abs() / SHARE_DIV;
        self.share = if v <= SHARE_MIN {
            SHARE_MIN
        } else {
            v.min(1.0)
        };
        let racing = !matches!(car.stage, 0 | 2 | 3);
        if racing && shift_state == 0 {
            self.gas = car.nitrous || self.drive.state == 3;
        }
        self.throttle_last = self.throttle;
        self.throttle = if self.gas { 100.0 } else { 0.0 };
        let mph = car.speed * MPH;
        let gear = self.gear.clamp(0, 8) as usize;
        if shift_state != 0 {
            self.x = if matches!(shift_state, 4..=7) {
                8000.0
            } else {
                T_DOWN[gear] + self.jitter + 100.0
            };
        } else if self.gas {
            let target = if self.drive.detectors[2].average.avg < 1.0 && mph < 5.0 {
                9000.0
            } else {
                10000.0
            };
            self.x = slew(self.x, target, rate);
        } else if mph < 3.0 {
            self.x = slew(self.x, 1000.0, 50.0);
        } else {
            self.x = slew(self.x, 4000.0, rate);
        }
        self.load = slew(self.load, if self.gas { 100.0 } else { 0.0 }, 50.0);
        self.gear_prev = self.gear;
        if racing {
            if car.car_gear == 0 {
                self.gear = 2;
            } else {
                let pick = self.pick(car.speed, car.top, car.gears);
                if (self.gear - pick).abs() >= 2 {
                    self.gear = pick;
                    self.gear_prev = pick;
                }
                if self.x > UP_X {
                    self.gear = pick.clamp(3, 7);
                    let (next, draw) = crate::native_math::scaled(self.seed, f64::from(JITTER));
                    self.seed = next;
                    self.jitter = draw as f32;
                    self.gear_prev = self.gear - 1;
                } else if self.x < T_DOWN[self.gear.clamp(0, 8) as usize] && self.gear > 2 {
                    self.gear = pick;
                    if self.gear == 2 && mph > 10.0 {
                        self.gear = 3;
                    }
                    self.gear_prev = self.gear + 1;
                }
            }
        }
        Output {
            load: self.load,
            x: self.x,
            gas: self.gas,
            gear: self.gear,
            gear_prev: self.gear_prev,
            throttle: self.throttle,
            throttle_last: self.throttle_last,
            state: self.drive.state,
        }
    }

    /// One update of `dt` seconds under a scene's sound control (`0x47C490`
    /// with a scene on, `+0xD8` set, then `0x46FA30`'s end, `0x46FE48` ..
    /// `0x46FF57`): the clock runs (`0x47C49B`), and nothing else of
    /// [`Physics::update`] does; the control's revs held to 1,000 .. 10,000
    /// (`0x784550`, `0x784500`) become `x`, its throttle held to 0 .. 100
    /// (`0x7D7D3C`, `0x784258`) the load and the throttle, and the gas the
    /// throttle over 30 (`0x784478`), strictly. The gear and the gear before
    /// are the physics' own, and the throttle before (`+0x90`) is left as
    /// its own engine last wrote it. Kept, so its own engine goes on from
    /// them after the scene.
    pub fn scene(&mut self, dt: f32, rpm: f32, throttle: f32) -> Output {
        self.time += dt;
        self.x = rpm.clamp(1000.0, 10_000.0);
        self.throttle = throttle.clamp(0.0, 100.0);
        self.load = self.throttle;
        self.gas = self.throttle > 30.0;
        Output {
            load: self.load,
            x: self.x,
            gas: self.gas,
            gear: self.gear,
            gear_prev: self.gear_prev,
            throttle: self.throttle,
            throttle_last: self.throttle_last,
            state: self.drive.state,
        }
    }
}

/// `0x473CE0`'s detune counter (`0x82CB4C`): `(c + 100) mod 600 - 300` per
/// AI engine made, the first -200; kept for the session, which is the
/// game's whole run: the count rides from start to start with the boot
/// request (`boot_request::Carried`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Detune(i32);

impl Detune {
    /// The count the last start left (`boot_request::Carried::detune`).
    pub fn carried(count: i32) -> Detune {
        Detune(count.rem_euclid(600))
    }

    /// The count for the next start.
    pub fn count(&self) -> i32 {
        self.0
    }

    pub fn next(&mut self) -> i32 {
        self.0 = (self.0 + 100) % 600;
        self.0 - 300
    }
}

/// `0x45E1F0`: the Doppler on the whole-metre distance to the listener.
#[derive(Clone, Debug, PartialEq)]
pub struct Doppler {
    average: Average,
    previous: i32,
}

impl Default for Doppler {
    fn default() -> Self {
        Self {
            average: Average::new(4),
            previous: 0,
        }
    }
}

impl Doppler {
    pub fn update(&mut self, distance: f32, dt: f32) -> f32 {
        let now = distance as i32;
        let v = if now > 0 && self.previous > 0 && dt > 0.0 {
            343.0 / ((now - self.previous) as f32 / dt + 343.0)
        } else {
            1.0
        };
        self.previous = now;
        self.average.push(v);
        self.average.avg
    }
}

/// `0x4610F0`'s IN16: the detune times the Doppler's share.
pub fn in16(detune: i32, doppler: f32) -> i32 {
    let f = (1.0 + (doppler - 1.0) * 0.6).clamp(0.8, 1.2);
    ((f * (detune + 16_000) as f32 - 16_000.0) as i32).clamp(-16_383, 16_383)
}

/// A racer's engine on the game's side: its sound-only physics, its engine
/// controller and its pitch terms, stepped at the controller's rate.
pub struct Engine {
    pub physics: Physics,
    pub mixer: aems::Mixer,
    pub record: &'static crate::sound_tables::GearRecord,
    pub detune: i32,
    pub doppler: Doppler,
    pending: f32,
}

impl Engine {
    pub fn new(
        setup: aems::Setup,
        record: &'static crate::sound_tables::GearRecord,
        mode: Mode,
        seed: u32,
        detune: i32,
    ) -> Self {
        // The transient's record (`0x45CADC`): `0x43C1C0(2)` nonzero gives 3,
        // zero 6. Drawn on the racer's own state moved on once (ours: the
        // original's is the shared `0x7EA624`, and a racer's seed is odd).
        let (seed, draw) = crate::native_math::bounded(crate::native_math::advance(seed), 2);
        let mut mixer = aems::Mixer::new(setup);
        mixer.accel = crate::accel_trans::AccelTrans::new(crate::accel_trans::racer_record(draw));
        Self {
            physics: Physics::new(mode, seed),
            mixer,
            record,
            detune,
            doppler: Doppler::default(),
            pending: 0.0,
        }
    }

    /// The frame's `dt`: each controller step the physics then the engine
    /// controller; the Doppler on `distance` to the listener. The AEMS
    /// inputs. `scene` is the race intro's sound control on this car, its
    /// revs and throttle (0 to 100), while a scene is on (`0x47C490`'s
    /// test, `+0xD8`): each step plays it ([`Physics::scene`]) in place of
    /// the physics' own engine, and holds the transient's launch.
    pub fn frame(
        &mut self,
        dt: f32,
        car: &Car,
        distance: f32,
        scene: Option<(f32, f32)>,
    ) -> aems::Inputs {
        self.pending += dt.max(0.0);
        let step = aems::CONTROLLER_STEP_S;
        while self.pending >= step {
            self.pending -= step;
            let out = match scene {
                Some((rpm, throttle)) => self.physics.scene(step, rpm, throttle),
                None => {
                    let shifting = self.mixer.change.state.clamp(0, 255) as u8;
                    self.physics.update(step, car, shifting)
                }
            };
            let input = aems::AiInput {
                x: out.x,
                load: out.load,
                gear: out.gear,
                previous: out.gear_prev,
                gas: out.gas,
                throttle: out.throttle,
                throttle_last: out.throttle_last,
                // `C+0x430`, the velocity's length: the speed along the
                // heading's here.
                mph: car.speed.abs() * MPH,
                change_up_rpm: usize::try_from(out.gear)
                    .ok()
                    .and_then(|gear| car.change_up.get(gear).copied())
                    .unwrap_or(0.0),
                dyno: car.dyno,
                held: scene.is_some(),
            };
            self.mixer.step_ai(&input, self.record);
            let doppler = self.doppler.update(distance, step);
            self.mixer.levels.inputs.in16 = in16(self.detune, doppler);
        }
        self.mixer.levels.inputs
    }

    /// One frame's feed for the engine thread (`0x4610F0`): the racer's own
    /// opponent engine object's channel 0 into its mixer first, then its
    /// frame, its inputs carrying that channel in their master; `options`
    /// beside them, never a share of the player's channel. `scene` as
    /// [`Engine::frame`]'s.
    pub fn feed(
        &mut self,
        dt: f32,
        car: &Car,
        distance: f32,
        channel: i32,
        options: f32,
        scene: Option<(f32, f32)>,
    ) -> Feed {
        self.mixer.set_channel(channel);
        Feed {
            inputs: self.frame(dt, car, distance, scene),
            options,
        }
    }
}

/// What the engine thread plays for one racer this buffer: its inputs, its
/// own engine channel inside their master (`0x4610F0`), and the options'
/// scale, 0 to 1: 1, the channel carrying Master and Sound Effects Volume
/// from the maps' MasterVol (N35); Master times Engine Volume until the
/// push's group 33.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feed {
    pub inputs: aems::Inputs,
    pub options: f32,
}

/// A racer's AEMS layer and voices on the engine thread.
pub struct Voice {
    pub layer: aems::Layer,
    voices: [aems::VoiceState; 8],
    last: [f32; 8],
    /// The last feed it played, for its fade when the feed is taken away.
    fed: Option<Feed>,
}

impl Voice {
    pub fn new(layer: aems::Layer) -> Self {
        Self {
            layer,
            voices: [aems::VoiceState::default(); 8],
            last: [0.0; 8],
            fed: None,
        }
    }

    /// The feed taken away while its voices still sound: one more buffer
    /// on the last feed at no level, each voice's level ramped down over
    /// 16 frames ([`crate::engine_audio::ramp`], `0x728957`), as a stopped
    /// lane's carry takes it away (`0x728FD2`, `0x72886C`); none once
    /// silent. Until 2026-10-20 the racer's sound stopped dead.
    pub fn fade_out(&mut self, rate: u32, out: &mut [f32]) {
        if self.last.iter().all(|&level| level <= 0.0) {
            return;
        }
        if let Some(feed) = self.fed {
            self.render(
                &Feed {
                    options: 0.0,
                    ..feed
                },
                rate,
                out,
            );
        }
    }

    /// One buffer added into `out` (mono, at `rate` Hz): the graph ticked
    /// on the feed, each voice at its level times the options' scale, a
    /// change ramped over its first 16 frames, as the player's. The voices
    /// that sound.
    pub fn render(&mut self, feed: &Feed, rate: u32, out: &mut [f32]) -> u8 {
        self.fed = Some(*feed);
        let seconds = out.len() as f32 / rate as f32;
        aems::tick(
            self.layer.bank,
            &mut self.voices,
            feed.inputs,
            seconds * 1000.0,
        );
        let most = 4.0 * 44_100.0 / f64::from(rate);
        let mut targets = [0.0f32; 8];
        let mut steps: [Option<(&aems::Slot, f64)>; 8] = [None; 8];
        let mut sounding = 0u8;
        for (index, (voice, state)) in self.layer.bank.voices.iter().zip(&self.voices).enumerate() {
            targets[index] = state.level as f32 / 32_767.0 * feed.options;
            if state.playing {
                sounding += 1;
            }
            if targets[index] <= 0.0 && self.last[index] <= 0.0 {
                continue;
            }
            if let Some(slot) = self.layer.slot(voice.slot) {
                let step = f64::from(state.pitch) / f64::from(aems::PITCH_ONE)
                    * f64::from(slot.rate)
                    / f64::from(rate);
                steps[index] = Some((slot, step.clamp(0.0, most)));
            }
        }
        for (n, sample) in out.iter_mut().enumerate() {
            for (index, entry) in steps.iter().enumerate() {
                if let Some((slot, step)) = entry {
                    let gain = crate::engine_audio::ramp(self.last[index], targets[index], n);
                    let position = &mut self.voices[index].position;
                    *sample += aems::read(slot, *position) * gain;
                    aems::advance(slot, position, *step);
                }
            }
        }
        self.last = targets;
        sounding
    }
}

/// The racers' engines shared with the engine thread: each racer's voice
/// and its feed, by the racers' order.
#[derive(Default)]
pub struct Shared {
    /// A racer's voice as the game adds it, at its sound slot; the engine
    /// thread moves it to its own [`Local`].
    pub voices: Vec<Option<Voice>>,
    pub feeds: Vec<Option<Feed>>,
}

pub type Racers = Arc<Mutex<Shared>>;

/// The engine thread's own side of the racers (MIX G7): their voices,
/// moved out of [`Shared`] as the game adds them, and the feeds as last
/// read. The thread renders from these every buffer, the lock or not.
#[derive(Default)]
pub struct Local {
    voices: Vec<Option<Voice>>,
    feeds: Vec<Option<Feed>>,
}

impl Local {
    /// Room for `racers` racers, made on the game's thread before the
    /// engine thread starts, so [`add_racers`] grows nothing (the push's
    /// group 34).
    pub fn with_capacity(racers: usize) -> Local {
        Local {
            voices: Vec::with_capacity(racers),
            feeds: Vec::with_capacity(racers),
        }
    }
}

/// The engine thread's end (a car switch, the push's group 34): every voice
/// it took back into its empty slot in [`Shared`], so nothing is freed on
/// the thread and the next engine thread plays the racers on. Until then
/// they went with the thread, and after a car switch with racers about
/// their engines were silent. Ours: the original's racers' engines
/// (`CARSFX_AIEngine`, `0x473CE0`) are their own objects, untouched by the
/// player's engine. A blocking lock: the thread's loop is over.
pub fn give_back(racers: &Racers, local: &mut Local) {
    let Ok(mut shared) = racers.lock() else {
        return;
    };
    for (mine, slot) in local.voices.iter_mut().zip(shared.voices.iter_mut()) {
        if slot.is_none() {
            *slot = mine.take();
        }
    }
}

/// The racers added into the engine's unclipped grain, `left` and `right`
/// (both channels, as the player's mono engine), which goes on into the one
/// sum and its one clip (`sound_bank::Output`, MIX G7): the voices sounding
/// and whether the lock was busy. The shared side is only tried, never waited on: busy,
/// the voices play on the feeds as last read (one frame's, 33 ms at most
/// older). Until 2026-10-20 a busy lock (the game takes it every frame to
/// write the feeds) dropped every racer for the whole 21 ms buffer.
pub fn add_racers(
    racers: &Racers,
    local: &mut Local,
    rate: u32,
    mono: &mut Vec<f32>,
    left: &mut [f32],
    right: &mut [f32],
) -> (u8, bool) {
    let missed = match racers.try_lock() {
        Ok(mut shared) => {
            if local.voices.len() < shared.voices.len() {
                local.voices.resize_with(shared.voices.len(), || None);
            }
            // A voice added where this side still holds one waits in
            // `Shared`, where the game frees it, rather than the held one
            // being dropped here (unreachable today: the game only appends).
            for (mine, added) in local.voices.iter_mut().zip(shared.voices.iter_mut()) {
                if added.is_some() && mine.is_none() {
                    *mine = added.take();
                }
            }
            local.feeds.clear();
            local.feeds.extend_from_slice(&shared.feeds);
            false
        }
        Err(_) => true,
    };
    let frames = left.len().min(right.len());
    mono.clear();
    mono.resize(frames, 0.0);
    let Local { voices, feeds } = local;
    let mut sounding = 0u8;
    let mut fading = false;
    for (voice, feed) in voices.iter_mut().zip(feeds.iter()) {
        match (voice.as_mut(), feed.as_ref()) {
            (Some(voice), Some(feed)) => {
                sounding = sounding.saturating_add(voice.render(feed, rate, mono));
            }
            (Some(voice), None) => {
                fading |= voice.last.iter().any(|&level| level > 0.0);
                voice.fade_out(rate, mono);
            }
            _ => {}
        }
    }
    if sounding > 0 || fading {
        for ((l, r), value) in left.iter_mut().zip(right.iter_mut()).zip(mono.iter()) {
            *l += value;
            *r += value;
        }
    }
    (sounding, missed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(speed: f32, prev: f32) -> Car {
        Car {
            speed,
            prev_velocity_len: prev,
            steer_word: 0,
            car_gear: 2,
            top: 70.0,
            gears: 6,
            nitrous: false,
            stage: 4,
            dyno: false,
            change_up: [0.0; 9],
        }
    }

    /// `0x473CE0`'s counter: -200, -100, 0, 100, 200, -300, -200 ...
    #[test]
    fn the_detune_steps_as_the_original() {
        let mut d = Detune::default();
        let got: Vec<i32> = (0..8).map(|_| d.next()).collect();
        assert_eq!(got, [-200, -100, 0, 100, 200, -300, -200, -100]);
        // Three engines a start, the count carried to the next: the run's
        // fourth is 100, as the original's.
        let mut first = Detune::default();
        let three: Vec<i32> = (0..3).map(|_| first.next()).collect();
        let mut second = Detune::carried(first.count());
        assert_eq!(three, [-200, -100, 0]);
        assert_eq!(second.next(), 100);
        assert_eq!(Detune::carried(-100).count(), 500);
    }

    /// The script's racer from rest at 3 m/s^2: driving (state 3) with the
    /// gas from the first update, x climbing in gear 2 and the gears
    /// stepping with the speed past 9,300; off the gas when it brakes.
    #[test]
    fn a_racer_is_heard_on_the_throttle() {
        let mut physics = Physics::new(Mode::Normal, 7);
        let dt = 1.0 / 60.0;
        let (mut speed, mut prev);
        speed = 0.0f32;
        let first = physics.update(dt, &car(0.05, 0.0), 0);
        assert_eq!(first.state, 3);
        assert!(first.gas);
        let mut top_gear = 2;
        for k in 0..(20 * 60) {
            prev = speed;
            speed = (speed + 3.0 * dt).min(55.0);
            let out = physics.update(dt, &car(speed, prev), 0);
            assert!(out.x >= 1000.0 && out.x <= 10_000.0, "{k}: {out:?}");
            top_gear = top_gear.max(out.gear);
        }
        assert!(top_gear >= 4, "{top_gear}");
        // Braking hard: the losing detector fires and the gas goes.
        let mut gas_off = false;
        for _ in 0..(3 * 60) {
            prev = speed;
            speed = (speed - 8.0 * dt).max(0.0);
            gas_off |= !physics.update(dt, &car(speed, prev), 0).gas;
        }
        assert!(gas_off);
    }

    /// `0x45D560`'s rate and `0x45D720`'s pick.
    #[test]
    fn the_rate_and_pick_are_the_originals() {
        let mut p = Physics::new(Mode::Normal, 1);
        p.share = 1.0;
        p.gear = 5;
        p.gas = true;
        let r = p.rate(1.0 / 60.0);
        assert!((r - 3.02 * 6.5 * 33.333_336 / 60.0).abs() < 1e-3, "{r}");
        p.gas = false;
        assert!((p.rate(1.0 / 60.0) - r * 2.5).abs() < 1e-3);
        assert_eq!(p.pick(0.0, 70.0, 6), 2);
        assert_eq!(p.pick(40.0, 70.0, 6), 5);
        assert_eq!(p.pick(70.0, 70.0, 6), 7);
    }

    /// `0x46FA30`'s end on the AI physics: the scene's revs and throttle
    /// held to 1,000 .. 10,000 and 0 .. 100, the load the throttle, the gas
    /// the throttle over 30, strictly; the gear, the gear before, the
    /// throttle before (`+0x90`) and the drive state as its own engine left
    /// them; of the rest only the clock runs (`0x47C49B`).
    #[test]
    fn a_scene_plays_the_sound_only_engine() {
        let mut p = Physics::new(Mode::Normal, 7);
        let dt = 1.0 / 60.0;
        let mut speed = 0.0f32;
        for _ in 0..(4 * 60) {
            let prev = speed;
            speed += 3.0 * dt;
            p.update(dt, &car(speed, prev), 0);
        }
        let (gear, gear_prev, throttle_last) = (p.gear, p.gear_prev, p.throttle_last);
        let (drive, time) = (p.drive.clone(), p.time);
        assert_eq!(throttle_last, 100.0, "on the gas");

        let out = p.scene(dt, 6000.0, 80.0);
        assert_eq!(
            (out.x, out.load, out.throttle, out.gas),
            (6000.0, 80.0, 80.0, true)
        );
        assert_eq!((p.x, p.load, p.throttle, p.gas), (6000.0, 80.0, 80.0, true));
        assert_eq!((out.gear, out.gear_prev), (gear, gear_prev));
        assert_eq!((p.gear, p.gear_prev), (gear, gear_prev));
        assert_eq!((out.throttle_last, p.throttle_last), (100.0, 100.0));
        assert_eq!(out.state, drive.state);
        assert_eq!(p.drive, drive);
        assert_eq!(p.time, time + dt);

        let out = p.scene(dt, 12_000.0, 120.0);
        assert_eq!((out.x, out.load, out.throttle), (10_000.0, 100.0, 100.0));
        assert!(!p.scene(dt, 5000.0, 30.0).gas, "strictly over 30");
        let out = p.scene(dt, 500.0, -5.0);
        assert_eq!(
            (out.x, out.load, out.throttle, out.gas),
            (1000.0, 0.0, 0.0, false)
        );
        assert_eq!(out.throttle_last, throttle_last);
        assert_eq!(p.drive, drive);
        assert_eq!((p.gear, p.gear_prev), (gear, gear_prev));
    }

    /// A racer on the grid (the race's stage 3) under a race intro's sound
    /// control: a rev from idle in first is no launch (the AI physics'
    /// `+0xD8`, `0x45CD6C`), and its engine's `x` is the scene's. After
    /// the scene its own engine goes on from the scene's revs, one slew
    /// step from them rather than from idle, and keeps the scene's gas,
    /// because `0x45D670` writes no gas at stages 0, 2 and 3: why the race
    /// plays the scene to the go.
    #[test]
    fn a_racer_plays_the_scenes_revs() {
        let setup = aems::Setup {
            row: &crate::car_audio::ENGINE_DATA[18],
            dual: None,
            idle: 800.0,
            limit: 7_000.0,
        };
        let record = &crate::sound_tables::GEAR_RECORDS[17];
        let mut engine = Engine::new(setup, record, Mode::Normal, 7, 0);
        let step = aems::CONTROLLER_STEP_S;
        let grid = Car {
            stage: 3,
            ..car(0.0, 0.0)
        };
        for _ in 0..60 {
            engine.frame(step, &grid, 10.0, None);
        }
        assert!(!engine.physics.gas);
        for _ in 0..30 {
            engine.frame(step, &grid, 10.0, Some((1000.0, 0.0)));
        }
        engine.frame(step, &grid, 10.0, Some((1000.0, 100.0)));
        assert!(engine.physics.gas);
        assert_eq!(engine.mixer.accel.state, crate::accel_trans::IDLE);
        for _ in 0..30 {
            engine.frame(step, &grid, 10.0, Some((6000.0, 80.0)));
        }
        assert_eq!((engine.physics.x, engine.physics.load), (6000.0, 80.0));
        let rate = engine.physics.rate(step);
        assert!(rate > 0.0 && rate < 100.0, "{rate}");
        engine.frame(step, &grid, 10.0, None);
        let x = engine.physics.x;
        assert!((x - (6000.0 + rate)).abs() < 1e-3, "{x} {rate}");
        assert!(engine.physics.gas, "the scene's gas, kept short of the go");
        assert_eq!(engine.physics.throttle, 100.0);
    }

    /// IN16 held to 0.8..1.2 of the detuned pitch; a closing source raises
    /// it.
    #[test]
    fn the_doppler_bends_the_pitch() {
        assert_eq!(in16(0, 1.0), 0);
        assert_eq!(in16(-200, 1.0), -200);
        let mut d = Doppler::default();
        let mut last = 1.0;
        for k in 0..8 {
            last = d.update(100.0 - k as f32, 1.0 / 60.0);
        }
        assert!(last > 1.0, "{last}");
        assert!(in16(0, last) > 0);
        assert_eq!(in16(0, 3.0), (0.2f32 * 16_000.0) as i32);
    }

    /// S13 step 5: each racer's engine flares at GO, its gas on with the
    /// race's stage at 4: the transient's launch at once, the engine's `x`
    /// thousands over the sound-only engine's within half a second, and the
    /// transient idle again within four. Its record is 3 or 6 by the draw at
    /// its make.
    #[test]
    fn a_racer_flares_at_go() {
        let setup = aems::Setup {
            row: &crate::car_audio::ENGINE_DATA[18],
            dual: None,
            idle: 800.0,
            limit: 7_000.0,
        };
        let record = &crate::sound_tables::GEAR_RECORDS[17];
        let make = |seed| Engine::new(setup, record, Mode::Normal, seed, 0);
        let records: Vec<_> = (0..16u32)
            .map(|k| make(k.wrapping_mul(0x9E37_79B9) | 1).mixer.accel.record)
            .collect();
        let three = crate::accel_trans::RECORDS[3];
        let six = crate::accel_trans::RECORDS[6];
        assert!(records.iter().all(|r| *r == three || *r == six));
        assert!(records.contains(&three) && records.contains(&six));

        let mut engine = make(7);
        let dt = 1.0 / 60.0;
        let at = |stage| Car {
            stage,
            ..car(0.0, 0.0)
        };
        for _ in 0..60 {
            engine.frame(dt, &at(3), 10.0, None);
        }
        assert!(!engine.mixer.accel.holding());
        engine.frame(dt, &at(4), 10.0, None);
        assert_eq!(engine.mixer.accel.state, crate::accel_trans::RISING);
        let mut over = 0.0f32;
        for _ in 0..30 {
            engine.frame(dt, &at(4), 10.0, None);
            over = over.max(engine.mixer.accel.a.value - engine.physics.x);
        }
        assert!(over > 4_000.0, "{over}");
        for _ in 0..(4 * 60) {
            engine.frame(dt, &at(4), 10.0, None);
        }
        assert!(!engine.mixer.accel.holding());
    }

    /// A racer at rest on the grid (the race's stage 3), its engine stepped
    /// a second: its graph's inputs.
    fn resting(channel: i32) -> aems::Inputs {
        let setup = aems::Setup {
            row: &crate::car_audio::ENGINE_DATA[18],
            dual: None,
            idle: 800.0,
            limit: 7_000.0,
        };
        let record = &crate::sound_tables::GEAR_RECORDS[17];
        let mut engine = Engine::new(setup, record, Mode::Normal, 7, 0);
        engine.mixer.set_channel(channel);
        let at = Car {
            stage: 3,
            ..car(0.0, 0.0)
        };
        let mut inputs = aems::Inputs::default();
        for _ in 0..60 {
            inputs = engine.frame(1.0 / 60.0, &at, 10.0, None);
        }
        inputs
    }

    /// MIX G1, `0x4610F0`: a racer's own engine channel is inside its IN4
    /// and IN5, `(E[+0xE0] x channel0 >> 15) - 32767`, the level 32,767
    /// outside a change.
    #[test]
    fn a_racers_channel_is_inside_its_master() {
        assert_eq!(resting(aems::CHANNEL_FULL).master, 32_766);
        assert_eq!(resting(16_384).master, 16_383);
        assert_eq!(resting(0).master, 0);
    }

    /// The player's engine for the grain's tests: the 240SX's row, its
    /// Ginsu pair and AEMS layer flat at `value`.
    fn player(value: i16) -> crate::engine_audio::EngineSound {
        use crate::engine_audio::tests::{flat_ginsu, flat_layer, sound};
        crate::engine_audio::EngineSound {
            aems: Some(flat_layer(value)),
            ..sound(flat_ginsu(value), Some(flat_ginsu(value)))
        }
    }

    fn racers(value: i16, inputs: aems::Inputs, options: f32) -> Racers {
        Arc::new(Mutex::new(Shared {
            voices: vec![Some(Voice::new(crate::engine_audio::tests::flat_layer(
                value,
            )))],
            feeds: vec![Some(Feed { inputs, options })],
        }))
    }

    const FRAMES: usize = crate::engine_audio::GRAIN_FRAMES;
    const RATE: u32 = crate::engine_audio::OUTPUT_RATE as u32;

    /// One grain of the engine as its thread makes it for the one sum's
    /// ring (MIX G7): the player's engine at `channel` and `options`, the
    /// racers added, unclipped. The player's sum alone, the whole grain, and
    /// the grain alone through the one sum's one saturation
    /// (`sound_bank::saturate`, interleaved as the sum's pairs).
    fn grain(
        sound: &crate::engine_audio::EngineSound,
        mix: &mut crate::engine_audio::Mix,
        channel: i32,
        options: f32,
        racers: &Racers,
    ) -> (Vec<f32>, Vec<f32>, Vec<i16>) {
        let (mut l, mut r) = (vec![0.0f32; FRAMES], vec![0.0f32; FRAMES]);
        mix.set_levels(channel, options);
        crate::engine_audio::fill_stereo(sound, mix, 4_000.0, 1.0, None, &mut l, &mut r);
        let alone = l.clone();
        let mut mono = Vec::new();
        let mut local = Local::default();
        add_racers(racers, &mut local, RATE, &mut mono, &mut l, &mut r);
        // The voices back where the next call finds them, as the thread's
        // own side would keep them.
        let mut shared = racers.lock().unwrap();
        for (at, voice) in local.voices.into_iter().enumerate() {
            if voice.is_some() {
                shared.voices[at] = voice;
            }
        }
        drop(shared);
        let pairs: Vec<f32> = l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect();
        let mut out = vec![0i16; 2 * FRAMES];
        crate::sound_bank::saturate(&pairs, 1.0, &mut out);
        (alone, l, out)
    }

    /// A racer whose feed is taken away (out of the mix maps, or gone)
    /// fades over the next buffer's first 16 frames and is silent after,
    /// where it stopped dead until 2026-10-20.
    #[test]
    fn a_racer_taken_away_fades() {
        let shared = racers(i16::MAX, resting(aems::CHANNEL_FULL), 1.0);
        let mut local = Local::default();
        let (mut mono, mut l, mut r) = (Vec::new(), vec![0.0f32; FRAMES], vec![0.0f32; FRAMES]);
        for _ in 0..20 {
            l.fill(0.0);
            r.fill(0.0);
            add_racers(&shared, &mut local, RATE, &mut mono, &mut l, &mut r);
        }
        let before = *l.last().unwrap();
        assert!(before.abs() > 1_000.0, "the racer sounds: {before}");
        shared.lock().unwrap().feeds[0] = None;
        l.fill(0.0);
        r.fill(0.0);
        add_racers(&shared, &mut local, RATE, &mut mono, &mut l, &mut r);
        assert!(
            (l[0] - before).abs() < before.abs() / 8.0,
            "no step at the cut: {before} to {}",
            l[0]
        );
        assert!(l[16..].iter().all(|v| *v == 0.0), "silent after 16 frames");
        l.fill(0.0);
        add_racers(&shared, &mut local, RATE, &mut mono, &mut l, &mut r);
        assert!(l.iter().all(|v| *v == 0.0));
    }

    /// MIX G7: a lock the game holds does not drop the racers: the engine
    /// thread plays its own voices on the feeds as last read, the same
    /// buffer as with the lock free, and says it missed.
    #[test]
    fn a_busy_lock_keeps_the_racers() {
        let render = |hold: bool| {
            let shared = racers(i16::MAX, resting(aems::CHANNEL_FULL), 1.0);
            let mut local = Local::default();
            let (mut mono, mut l, mut r) = (Vec::new(), vec![0.0f32; FRAMES], vec![0.0f32; FRAMES]);
            for _ in 0..10 {
                l.fill(0.0);
                r.fill(0.0);
                add_racers(&shared, &mut local, RATE, &mut mono, &mut l, &mut r);
            }
            l.fill(0.0);
            r.fill(0.0);
            let guard = hold.then(|| shared.lock().unwrap());
            let (sounding, missed) =
                add_racers(&shared, &mut local, RATE, &mut mono, &mut l, &mut r);
            drop(guard);
            (l, sounding, missed)
        };
        let (free, voices, missed) = render(false);
        assert!(!missed && voices > 0);
        assert!(free.iter().any(|v| v.abs() > 1_000.0), "the racer sounds");
        let (held, held_voices, missed) = render(true);
        assert!(missed, "the miss is counted");
        assert_eq!(held_voices, voices);
        assert_eq!(held, free, "the same buffer");
    }

    /// MIX G1: a racer's feed carries its own engine channel, set before
    /// its frame (`0x4610F0`), and the options as given: nothing in it
    /// reads the player's channel. Until 2026-10-20 a racer played at its
    /// gain over the player's, so a player's channel at an eighth (the
    /// views move it) made every racer eight times louder.
    #[test]
    fn a_racers_feed_is_its_own_channel() {
        let setup = aems::Setup {
            row: &crate::car_audio::ENGINE_DATA[18],
            dual: None,
            idle: 800.0,
            limit: 7_000.0,
        };
        let record = &crate::sound_tables::GEAR_RECORDS[17];
        let at = Car {
            stage: 3,
            ..car(0.0, 0.0)
        };
        let mut engine = Engine::new(setup, record, Mode::Normal, 7, 0);
        let mut feed = Feed::default();
        for _ in 0..60 {
            feed = engine.feed(1.0 / 60.0, &at, 10.0, 16_384, 0.4, None);
        }
        assert_eq!(feed.options, 0.4);
        assert_eq!(feed.inputs, resting(16_384));
        assert_eq!(feed.inputs.master, 16_383);
        // The channel is the one handed in, frame by frame.
        let feed = engine.feed(1.0 / 60.0, &at, 10.0, aems::CHANNEL_FULL, 0.4, None);
        assert_eq!(feed.inputs.master, 32_766);
    }

    /// MIX G1: the player's engine and a racer in phase at 0.6 of full scale
    /// each sum in f32 and clamp once, to 32,767, and never wrap.
    #[test]
    fn two_sources_in_phase_clamp_once() {
        let sound = player(i16::MAX);
        let inputs = resting(aems::CHANNEL_FULL);
        let silent = racers(i16::MAX, inputs, 0.0);
        // Each source's settled level at the options' 1.0.
        let mut mix = crate::engine_audio::Mix::new(&sound);
        let mut player_level = 0.0;
        // Long enough for the launch's transient to settle.
        for _ in 0..400 {
            player_level = *grain(&sound, &mut mix, aems::CHANNEL_FULL, 1.0, &silent)
                .0
                .last()
                .unwrap();
        }
        let probe = racers(i16::MAX, inputs, 1.0);
        let mut racer_level = 0.0;
        let mut quiet = crate::engine_audio::Mix::new(&sound);
        for _ in 0..400 {
            let (alone, sum, _) = grain(&sound, &mut quiet, 0, 0.0, &probe);
            racer_level = sum[FRAMES - 1] - alone[FRAMES - 1];
        }
        assert!(player_level > 1_000.0 && racer_level > 1_000.0);
        let shared = racers(i16::MAX, inputs, 0.6 * 32_767.0 / racer_level);
        let options = 0.6 * 32_767.0 / player_level;
        let mut result = None;
        // The fresh racer's voices through their fade in.
        for _ in 0..100 {
            result = Some(grain(
                &sound,
                &mut mix,
                aems::CHANNEL_FULL,
                options,
                &shared,
            ));
        }
        let (alone, sum, out) = result.unwrap();
        for (n, (a, s)) in alone.iter().zip(&sum).enumerate() {
            assert!((a - 0.6 * 32_767.0).abs() < 50.0, "{n}: the player at {a}");
            assert!((s - 1.2 * 32_767.0).abs() < 100.0, "{n}: the sum at {s}");
        }
        assert!(
            out.iter().all(|&v| v == i16::MAX),
            "clamped once, never wrapped"
        );
    }

    /// The push's group 34: the engine thread's end (a car switch) gives its
    /// racers' voices back, and a fresh thread's side plays the same racer on
    /// from where it stood, the buffer the old side would have made; until
    /// then the voices went with the thread and the next one heard nothing.
    #[test]
    fn a_local_given_back_plays_the_racer_on() {
        let run = |give: bool| {
            let shared = racers(i16::MAX, resting(aems::CHANNEL_FULL), 1.0);
            let mut first = Local::with_capacity(16);
            let (mut mono, mut l, mut r) = (
                Vec::with_capacity(FRAMES),
                vec![0.0f32; FRAMES],
                vec![0.0f32; FRAMES],
            );
            for _ in 0..20 {
                l.fill(0.0);
                r.fill(0.0);
                add_racers(&shared, &mut first, RATE, &mut mono, &mut l, &mut r);
            }
            // The next buffer as the old side would make it, on a twin.
            let mut next = if give {
                give_back(&shared, &mut first);
                Local::with_capacity(16)
            } else {
                first
            };
            l.fill(0.0);
            r.fill(0.0);
            let (sounding, _) = add_racers(&shared, &mut next, RATE, &mut mono, &mut l, &mut r);
            (l, sounding)
        };
        let (kept, voices) = run(false);
        assert!(voices > 0 && kept.iter().any(|v| v.abs() > 1_000.0));
        let (given, given_voices) = run(true);
        assert_eq!(given_voices, voices);
        assert_eq!(given, kept, "the same racer, on from where it stood");
        // Taken and not given back, a fresh side has nothing to play.
        let shared = racers(i16::MAX, resting(aems::CHANNEL_FULL), 1.0);
        let (mut mono, mut l, mut r) = (Vec::new(), vec![0.0f32; FRAMES], vec![0.0f32; FRAMES]);
        add_racers(
            &shared,
            &mut Local::default(),
            RATE,
            &mut mono,
            &mut l,
            &mut r,
        );
        let (sounding, _) = add_racers(
            &shared,
            &mut Local::default(),
            RATE,
            &mut mono,
            &mut l,
            &mut r,
        );
        assert_eq!(sounding, 0);
    }
}
