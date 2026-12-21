//! A scene's life (item 157, research note O7: `o7_lifecycle.py`,
//! `o7_lifecycle_spec.json`): load, create, play, skip, strict end, free
//! (`0x435BE0`, `0x43B930`, `0x43AF20`, `0x5FA880`, `0x432540`).
//!
//! **Times.** The scene's header gives three frame counts and the clock
//! turns them to seconds at 1/30 (`0x437910`): the end (`scene + 0x34`,
//! "the full cleanup end"), the start (`scene + 0x30`, the camera and the
//! cars' tracks run to it) and the countdown frame, which with the start
//! gives the race's countdown interval (`race + 0xC`): the countdown's three
//! counts end on the countdown frame. A `StartCountdown` marker is added at
//! the start's time.
//!
//! **A tick** (`0x43ABC0`): the elapsed time on by `dt` (stored as a float);
//! the cars (`0x439240`) are updated while the scene's time is not past the
//! start, released when it is, strictly; the context-0 HUD is released, once,
//! when the time is at or past the start (or past the end), which is what
//! lets the race go on to its countdown (`0x603BC0`). The scene is over when
//! the time is past the end, strictly (`0x432540`), or, checked by the
//! manager (`0x43B4E0`), when the player's car is above 40 m/s.
//!
//! **A skip** (`0x5FA880`, `0x43B460`): the elapsed time to the marker's,
//! through a seek (`0x43AF80`) that puts every car's frame back to 0 and
//! ticks it by the whole time. A skip is not an end.

use crate::nis_bundle::Header;

fn f(x: f64) -> f32 {
    x as f32
}

/// The scene's times (`0x437910`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// `scene + 0x30`: the start frame in seconds.
    pub start: f32,
    /// `scene + 0x34`: the end frame in seconds.
    pub end: f32,
    /// The `StartCountdown` marker's time (the start's, unless one is
    /// already there).
    pub marker: f32,
    /// What the race's `+0xC` is set to when the scene starts the
    /// countdown: the interval of its three counts.
    pub race_c: Option<f32>,
}

/// `0x437910`: the times of a scene with `header`; `race` whether a race
/// is there to be set and `tag0` whether the scene is the race's intro.
pub fn activate(header: &Header, tag0: bool, race: bool, marker: Option<f32>) -> Timing {
    let rate = 1.0f64 / 30.0;
    let start = f(f64::from(header.start_frame) * rate);
    let end = f(f64::from(header.end_frame) * rate);
    let third = f64::from(f32::from_bits(0x3EAA_AAAB));
    Timing {
        start,
        end,
        marker: marker.unwrap_or(start),
        race_c: (tag0 && race)
            .then(|| f((f64::from(header.countdown_frame) / 30.0 - f64::from(start)) * third)),
    }
}

/// `0x43AA40` and after: a scene's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Stopped,
    Paused,
    Playing,
    /// Any other value (the original leaves it alone).
    Other(u32),
}

impl State {
    pub fn of(value: u32) -> State {
        match value {
            0 => State::Stopped,
            1 => State::Paused,
            2 => State::Playing,
            other => State::Other(other),
        }
    }

    pub fn value(self) -> u32 {
        match self {
            State::Stopped => 0,
            State::Paused => 1,
            State::Playing => 2,
            State::Other(v) => v,
        }
    }
}

/// What `0x439240` does to the cars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarMode {
    /// No car controllers (tag 1 absent).
    None,
    Update,
    /// The time is past the start: the cars are let go (`0x437A00`).
    Release,
}

/// `0x439240`'s test: the cars follow their tracks until the time is past
/// the start.
pub fn car_mode(elapsed: f32, start: f32, tracks: bool, release: bool) -> CarMode {
    if !tracks {
        CarMode::None
    } else if release && elapsed > start {
        CarMode::Release
    } else {
        CarMode::Update
    }
}

/// A scene operation (`0x43AA40`, `0x43AB20`, `0x439120`, `0x43B310`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Start,
    StartAll,
    Pause,
    Stop,
}

/// What an operation leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateOut {
    pub state: u32,
    pub elapsed: f32,
    pub active: bool,
    pub hud: bool,
    pub freed: bool,
}

/// An operation on a scene in `state` at `elapsed`, `active` (its cars and
/// the player are tied to it) and with its HUD pending (`hud`).
pub fn state_change(
    op: Op,
    state: u32,
    elapsed: f32,
    active: bool,
    hud: bool,
    free: bool,
) -> StateOut {
    let mut out = StateOut {
        state,
        elapsed,
        active,
        hud,
        freed: false,
    };
    match op {
        Op::Start | Op::StartAll => match State::of(state) {
            State::Stopped => {
                out.elapsed = 0.0;
                out.state = 2;
                if !active {
                    out.active = true;
                    out.hud = true;
                }
            }
            State::Paused => out.state = 2,
            _ => {}
        },
        Op::Pause => {
            if state == 2 {
                out.state = 1;
            }
        }
        Op::Stop => {
            if state == 1 || state == 2 {
                out.state = 0;
                out.elapsed = 0.0;
                if active {
                    out.hud = false;
                    out.active = false;
                }
            }
            out.freed = free;
        }
    }
    out
}

/// What a tick came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    pub elapsed: f32,
    pub car: CarMode,
    /// The HUD was released this tick (once): the race may count down.
    pub hud_released: bool,
    /// The time is past the end.
    pub done: bool,
}

/// A scene as it plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub timing: Timing,
    pub state: State,
    pub elapsed: f32,
    /// Its cars are tied to it (`player0 + 0x234` set, tag 0 active).
    pub active: bool,
    /// The HUD release is pending (`scene + 0x50`).
    pub hud: bool,
    /// Tags 1 and 2: the cars have tracks, and are let go past the start.
    pub tracks: bool,
    pub release: bool,
}

impl Scene {
    /// A created scene, stopped (`0x43B000`, `0x43AA40`'s state 0).
    pub fn new(timing: Timing) -> Scene {
        Scene {
            timing,
            state: State::Stopped,
            elapsed: 0.0,
            active: false,
            hud: false,
            tracks: true,
            release: true,
        }
    }

    /// `0x43AA40`: stopped to playing, the HUD pending.
    pub fn start(&mut self) {
        let out = state_change(
            Op::Start,
            self.state.value(),
            self.elapsed,
            self.active,
            self.hud,
            false,
        );
        self.state = State::of(out.state);
        self.elapsed = out.elapsed;
        self.active = out.active;
        self.hud = out.hud;
    }

    /// `0x43ABC0`: the clock on by `dt`; nothing for a scene not playing.
    pub fn tick(&mut self, dt: f32) -> Tick {
        if matches!(self.state, State::Stopped | State::Paused) {
            return Tick {
                elapsed: self.elapsed,
                car: CarMode::None,
                hud_released: false,
                done: self.elapsed > self.timing.end,
            };
        }
        let now = f(f64::from(self.elapsed) + f64::from(dt));
        self.elapsed = now;
        let mut hud_released = false;
        if self.hud && (now >= self.timing.start || now > self.timing.end) {
            self.hud = false;
            hud_released = true;
        }
        Tick {
            elapsed: now,
            car: car_mode(now, self.timing.start, self.tracks, self.release),
            hud_released,
            done: now > self.timing.end,
        }
    }

    /// `0x43AF80`: the clock to `seconds`. The cars' mode is the old
    /// elapsed time's, and every car's frame starts again from 0.
    pub fn seek(&mut self, seconds: f32) -> CarMode {
        let car = car_mode(self.elapsed, self.timing.start, self.tracks, self.release);
        self.elapsed = seconds;
        car
    }

    /// `0x5FA880` to `0x43B460`: the input skips to the marker. `auto` is
    /// the race's own (`0x43B9A0`), which does nothing once past the
    /// marker. `Some(seconds)` where the clock was moved.
    pub fn skip(&mut self, auto: bool) -> Option<f32> {
        if auto && self.elapsed > self.timing.marker {
            return None;
        }
        let marker = self.timing.marker;
        self.seek(marker);
        Some(marker)
    }

    /// `0x432540` and `0x43B4E0`: the scene is over when it is past its end,
    /// or the player's car is faster than 40 m/s (`0x7864D8`).
    pub fn over(&self, speed: f32) -> bool {
        !matches!(self.state, State::Stopped | State::Paused)
            && (self.elapsed > self.timing.end || speed > 40.0)
    }

    /// `0x44FE80`'s time: the elapsed time over the start, for the camera.
    pub fn camera_time(&self) -> f32 {
        f(f64::from(self.elapsed) / f64::from(self.timing.start))
    }
}

/// `0x438F30`: the next scene handle, 1 to 0xFFFF and then round again (the
/// comparison is signed).
pub fn next_handle(old: u32) -> u32 {
    let next = old.wrapping_add(1);
    if (next as i32) < 0x1_0000 {
        next
    } else {
        1
    }
}

/// `0x435BE0`: where the scene's files go in its buffer and whether the
/// load is allowed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadPlan {
    /// Each file's offset, the cumulative total aligned to 16 after each.
    pub offsets: Vec<usize>,
    pub total: usize,
    /// The general heap above 20,000 bytes; the small one at or below.
    pub large: bool,
    /// More than 1,600,000 bytes: refused.
    pub refused: bool,
}

/// The limit (`0x186A00`).
pub const LOAD_LIMIT: usize = 1_600_000;
/// The small heap's limit (`0x4E20`).
pub const SMALL_HEAP: usize = 20_000;

pub fn load_plan(lengths: &[usize]) -> LoadPlan {
    let mut total = 0usize;
    let mut offsets = Vec::new();
    for &length in lengths {
        offsets.push(total);
        total = (total + length + 15) & !15;
    }
    LoadPlan {
        offsets,
        total,
        large: total > SMALL_HEAP,
        refused: total > LOAD_LIMIT,
    }
}

/// `0x43B930`: the scene is made when its load is pending and finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Created {
    pub pending: bool,
    pub ready: u32,
    pub frozen: bool,
    pub manager61: i32,
    pub created: bool,
}

pub fn create_when_loaded(
    pending: bool,
    busy: bool,
    resource: bool,
    ready: u32,
    frozen: bool,
    world: bool,
    manager61: i32,
) -> Created {
    let mut out = Created {
        pending,
        ready,
        frozen,
        manager61,
        created: false,
    };
    if pending && !busy && resource {
        out.pending = false;
        out.ready = 0;
        out.frozen = false;
        out.created = true;
        if frozen && world {
            out.manager61 = 0;
        }
    }
    out
}

/// `0x43B570`: whether a cancel frees a live scene or a load.
pub fn cancel_clears(pending: bool, handle_present: bool) -> bool {
    pending || handle_present
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nis_bundle::game_file;

    #[test]
    fn the_scene_files_fit_the_loader() {
        // The 28 bundles are each below the limit, and the large heap's.
        for number in 1..=28 {
            let Some(path) = game_file(&format!("NIS/Scene_IntroNis{number:02}_BundleB.bun"))
            else {
                return;
            };
            let length = std::fs::metadata(path).unwrap().len() as usize;
            let plan = load_plan(&[length]);
            assert!(!plan.refused && plan.large, "scene {number}");
        }
    }

    #[test]
    fn a_scene_plays_to_its_start_and_lets_the_race_count_down() {
        let timing = activate(
            &Header {
                hash: 0,
                context: 0,
                end_frame: 429,
                countdown_frame: 260,
                start_frame: 180,
            },
            true,
            true,
            None,
        );
        assert_eq!(timing.start, 6.0);
        // The race's counts: (260 / 30 - 6) / 3 seconds each.
        assert!((timing.race_c.unwrap() - 0.8889).abs() < 1.0e-3);
        let mut scene = Scene::new(timing);
        scene.start();
        let mut released_at = None;
        for step in 0..1000 {
            let tick = scene.tick(1.0 / 30.0);
            if tick.hud_released && released_at.is_none() {
                released_at = Some((step, tick.elapsed));
            }
        }
        let (step, at) = released_at.unwrap();
        assert!(at >= 6.0 && at < 6.05, "released at {at} on step {step}");
        // A skip puts the clock on the marker; the next tick releases.
        let mut scene = Scene::new(timing);
        scene.start();
        scene.tick(0.5);
        assert_eq!(scene.skip(false), Some(6.0));
        assert!(scene.tick(1.0 / 30.0).hud_released);
        assert_eq!(scene.camera_time() > 1.0, true);
    }
}
