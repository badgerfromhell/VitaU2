//! Look Back at a racer close behind (`0x5FABC0`, its mover `0x4519E0`,
//! `0x44EBB0` and `0x44E320`; `tools/research-canoncam2/NOTES.md`).
//!
//! **When** (`0x5FABC0`, each frame from `0x6005F0` while the race
//! coordinator `*0x8900D8` is in state 4, racing, or 5, the replay; the
//! mode `0x7EBEC0` is 2, a constant):
//! - the player's chased car (`+0x130`) is dropped, with Look Back's latch
//!   (`+0x249`) and the chase mover's look back, once it fails [`STAY`];
//! - while the latch is clear, every 5 s (`0x7A552C`) from the last pick
//!   (`+0x134`), or with none picked, the cars (`0x890080`'s array: the
//!   players, then the racers, then traffic, `0x5F0D20`) are walked and the
//!   first but the chased one that passes [`ENTER`] is chased;
//! - with a car chased and the latch set, the camera is this module's
//!   ([`Camera`], mover type 0x13), else the chase mover (`0x5FA820(0)`, a
//!   new one, taking over from where the camera is: `car_camera::Rig`'s
//!   `take_over`).
//!
//! **The test** (`0x5FAA60`): only in the replay, or for a car whose
//! descriptor is type 4 (`+0x14 -> +4`), which no offline car is
//! (`0x6373E0`'s callers build 1, 2 and 3; `0x5F0D20` lists no other); so
//! in a live race the camera never comes, and it shows in a replay of a
//! race where Look Back was held (the recorded event `0x7E`). Then the
//! speeds (`+0x430`, `|v|`) within the gate's gap, the directions of travel
//! within its alignment, and the car in the player's level frame
//! (`0x5ECC00`) behind and beside it as [`placement`] maps it.
//!
//! **The camera** (`0x44E320`, mode 2): a frame on the chased car looking
//! along the line to the player; the eye from the tables `0x7EC740` (across
//! the frame by the car's side) and `0x7EC754` (back and the field of view
//! by its distance), the look-at the player's car, every channel 0.7 s
//! (`0x787220` to `0x787228`), each built from the camera as it stood
//! (`0x4519E0`).
//!
//! Addresses are virtual addresses in `SPEED2.EXE`.

use crate::car_camera::{Channel, Shot};

type P = [f32; 3];

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: P, k: f32) -> P {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: P) -> f32 {
    dot(a, a).sqrt()
}

/// `0x43CF10`: unit length, `(1, 0, 0)` for nothing.
fn unit(a: P) -> P {
    let l = length(a);
    if l > 0.0 {
        scale(a, 1.0 / l)
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// `0x43CF90`: `a` at length `k`, `(k, 0, 0)` for nothing.
fn set_length(a: P, k: f32) -> P {
    let l = length(a);
    if l > 0.0 {
        scale(a, k / l)
    } else {
        [k, 0.0, 0.0]
    }
}

/// A rigid frame, the original's 4x4 with row vectors: its axes as rows
/// and its origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub axes: [P; 3],
    pub origin: P,
}

impl Frame {
    /// A point of the frame in the world (`0x441000`).
    pub fn to_world(&self, local: P) -> P {
        add(
            self.origin,
            add(
                add(scale(self.axes[0], local[0]), scale(self.axes[1], local[1])),
                scale(self.axes[2], local[2]),
            ),
        )
    }

    /// A world point in the frame (`0x5BAF90`'s inverse, then `0x441000`).
    pub fn to_local(&self, world: P) -> P {
        let d = sub(world, self.origin);
        [
            dot(d, self.axes[0]),
            dot(d, self.axes[1]),
            dot(d, self.axes[2]),
        ]
    }

    /// A direction of the world in the frame.
    pub fn turn_in(&self, world: P) -> P {
        [
            dot(world, self.axes[0]),
            dot(world, self.axes[1]),
            dot(world, self.axes[2]),
        ]
    }
}

/// A car as the camera reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// `+0x60`.
    pub position: P,
    /// `+0x70`, metres a second.
    pub velocity: P,
    /// Its matrix's rows (`+0x90`, `+0xA0`, `+0xB0`): forward, left, up.
    pub axes: [P; 3],
}

impl Body {
    /// `+0x430`.
    pub fn speed(&self) -> f32 {
        length(self.velocity)
    }

    /// `0x401340`: the car's own frame.
    pub fn frame(&self) -> Frame {
        Frame {
            axes: self.axes,
            origin: self.position,
        }
    }

    /// `0x5ECC00`: the car's level frame, x its nose on the level (its up
    /// axis's backward reach when the nose stands within 0.001 of
    /// straight up, `0x78435C`), z up, y to the left.
    pub fn level_frame(&self) -> Frame {
        let [forward, _, up] = self.axes;
        let flat = if (1.0 - forward[2]).abs() >= NOSE_UP {
            [forward[0], forward[1], 0.0]
        } else {
            [-up[0], -up[1], 0.0]
        };
        let x = unit(flat);
        let z = [0.0, 0.0, 1.0];
        Frame {
            axes: [x, cross(z, x), z],
            origin: self.position,
        }
    }
}

/// `0x78435C`.
pub const NOSE_UP: f32 = 0.001;

/// One of `0x5FAA60`'s gates (`0x8020F0`, `0x802108`): six floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    /// The two directions of travel's dot, at least.
    pub alignment: f32,
    /// The speeds' difference, at most, m/s.
    pub speed_gap: f32,
    /// The half width beside the player, metres, near and far.
    pub width: [f32; 2],
    /// The near and the far ends of the reach behind the player, metres
    /// along its level nose (negative behind).
    pub near: f32,
    pub far: f32,
}

/// `0x8020F0`: the gate a car is picked by.
pub const ENTER: Gate = Gate {
    alignment: 0.9,
    speed_gap: 10.0,
    width: [4.0, 12.0],
    near: -10.0,
    far: -20.0,
};

/// `0x802108`: the gate a chased car is kept by, and the camera's placing
/// (`0x446110`).
pub const STAY: Gate = Gate {
    alignment: 0.7,
    speed_gap: 16.0,
    width: [8.0, 20.0],
    near: -7.0,
    far: -30.0,
};

/// The ids the caller gives traffic, past the racers' indices (ours).
pub const TRAFFIC_IDS: u32 = 0x1_0000;

/// `0x7A552C`: seconds between the picks while one car is chased.
pub const RESCAN_SECONDS: f32 = 5.0;
/// `0x787220`, `0x787224`, `0x787228`: the field of view's, the eye's and
/// the look-at's channel times.
pub const CHANNEL_TIME: f32 = 0.7;
/// `0x5FA970`'s tables' ends.
const TABLE_ENDS: [f32; 2] = [-0.01, 1.01];

/// `0x5764D0`: a table of `values` spaced evenly from `x0` (`inv` their
/// count less one over the span): before the first or at and past the
/// last, the end's value; between, the two's mix.
fn lookup(x: f32, x0: f32, inv: f32, values: &[f32]) -> f32 {
    let (i, f) = place(x, x0, inv, values.len());
    match f {
        None => values[i],
        Some(f) => values[i + 1] * f + values[i] * (1.0 - f),
    }
}

/// `0x5764D0`'s index: `(i, None)` an end, `(i, Some(f))` between `i` and
/// `i + 1`.
fn place(x: f32, x0: f32, inv: f32, count: usize) -> (usize, Option<f32>) {
    let t = (x - x0) * inv;
    let i = t as i32;
    if i < 0 || t < 0.0 {
        (0, None)
    } else if i as usize >= count - 1 {
        (count - 1, None)
    } else {
        (i as usize, Some(t - i as f32))
    }
}

/// `0x5FA970`: the car at `local` in the player's level frame placed in
/// the gate, `(k, g)`: `g` 0 at the near end of the reach to 1 at the far,
/// `k` 0 at the half width to the left to 1 at the half width to the
/// right (the half width the gate's near to far by `g`); each runs 0.01
/// past its ends.
pub fn placement(gate: &Gate, local: P) -> (f32, f32) {
    let f = lookup(
        local[0],
        gate.far,
        1.0 / (gate.near - gate.far),
        &TABLE_ENDS,
    );
    let g = 1.0 - f;
    let half = lookup(g, 0.0, 1.0, &gate.width);
    let k = lookup(-local[1], -half, 1.0 / (2.0 * half), &TABLE_ENDS);
    (k, g)
}

/// `0x5FAA60`: whether `car` passes `gate` against the player. Only in the
/// replay (`*0x8900D8 == 5`; the other way in, a type 4 descriptor, is no
/// offline car's).
pub fn passes(gate: &Gate, player: &Body, car: &Body, replay: bool) -> bool {
    if !replay {
        return false;
    }
    if (player.speed() - car.speed()).abs() > gate.speed_gap {
        return false;
    }
    if dot(unit(car.velocity), unit(player.velocity)) < gate.alignment {
        return false;
    }
    let (k, g) = placement(gate, player.level_frame().to_local(car.position));
    (0.0..=1.0).contains(&k) && (0.0..=1.0).contains(&g)
}

/// The player's part of `0x5FABC0`: the chased car, its pick's time and
/// Look Back's latch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trigger {
    /// Look Back's latch (`+0x249`): set and cleared by the button's
    /// event (`0x7E`), cleared too when the chased car is dropped.
    pub latch: bool,
    /// The button as its last event left it.
    held: bool,
    /// `+0x130`: the chased car's id.
    pub chased: Option<u32>,
    /// `+0x134`: the pick's time, seconds of [`Trigger::clock`].
    picked: Option<f32>,
    /// The game's clock, seconds (`0x86518C` over 4000).
    clock: f32,
}

impl Trigger {
    /// Look Back's event (`0x602BD0` case `0x7E`): the latch the button's
    /// state, on each change.
    pub fn look_back(&mut self, held: bool) {
        if held != self.held {
            self.held = held;
            self.latch = held;
        }
    }

    /// One frame (`0x5FABC0`): `cars` in the array's order, each with its
    /// id. The chased car's id while its camera is the one drawn.
    pub fn step(
        &mut self,
        player: &Body,
        cars: &[(u32, Body)],
        replay: bool,
        dt: f32,
    ) -> Option<u32> {
        self.clock += dt;
        if let Some(id) = self.chased {
            let kept = cars
                .iter()
                .find(|(car, _)| *car == id)
                .is_some_and(|(_, body)| passes(&STAY, player, body, replay));
            if !kept {
                self.chased = None;
                self.latch = false;
            }
        }
        let due = self
            .picked
            .is_none_or(|at| self.clock - at >= RESCAN_SECONDS);
        if due && !self.latch {
            if let Some((id, _)) = cars
                .iter()
                .find(|(id, body)| self.chased != Some(*id) && passes(&ENTER, player, body, replay))
            {
                self.chased = Some(*id);
                self.picked = Some(self.clock);
            }
        }
        self.chased.filter(|_| self.latch)
    }
}

/// `0x7EC740`: the eye in the car's frame by its side `k`, five rows.
pub const EYES: [P; 5] = [
    [-2.0, -3.0, 1.2],
    [-2.0, -2.5, 1.3],
    [-2.0, 0.0, 1.5],
    [-2.0, 2.5, 1.3],
    [-2.0, 3.0, 1.2],
];
/// `0x7EC754`: the eye's reach back and the field of view (65536 a turn)
/// by the car's distance `g`, near and far.
pub const REACH_FOV: [[f32; 2]; 2] = [[2.0, 12000.0], [6.0, 6000.0]];

/// What `0x44E320` aims the channels at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// The chased car's frame (`R`): its x along the line to the player.
    pub car: Frame,
    /// The player's own (`P`).
    pub player: Frame,
    /// The eye in `car`.
    pub eye: P,
    /// The field of view, 65536 a turn.
    pub fov: f32,
}

/// `0x44E320` in mode 2.
pub fn target(player: &Body, car: &Body) -> Target {
    let p = player.frame();
    let d = sub(player.position, car.position);
    let side = cross([0.0, 0.0, 1.0], d);
    let r = Frame {
        axes: [unit(d), unit(side), unit(cross(d, side))],
        origin: car.position,
    };
    let (k, g) = placement(&STAY, player.level_frame().to_local(car.position));
    let (i, f) = place(k, 0.0, 4.0, EYES.len());
    let e = match f {
        None => EYES[i],
        Some(f) => add(scale(EYES[i + 1], f), scale(EYES[i], 1.0 - f)),
    };
    let reach = lookup(g, 0.0, 1.0, &[REACH_FOV[0][0], REACH_FOV[1][0]]);
    let fov = lookup(g, 0.0, 1.0, &[REACH_FOV[0][1], REACH_FOV[1][1]]);
    let mut eye = add(e, set_length(sub(e, r.to_local(player.position)), reach));
    // Kept on the chased car's side of the player: the eye in the
    // player's frame against the car's position put through the same
    // matrix as a point of the car's frame (`0x44E320` passes the world
    // position, so this reads as the original reads it).
    let in_player = p.to_local(r.to_world(eye));
    let car_side = p.to_local(r.to_world(car.position));
    if car_side[1] * in_player[1] < 0.0 {
        eye = r.to_local(p.to_world([in_player[0], 0.0, in_player[2]]));
    }
    Target {
        car: r,
        player: p,
        eye,
        fov,
    }
}

/// The camera on a chased car (mover type 0x13): the eye in the car's
/// frame, the look-at in the player's, the field of view, each a channel.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub chased: u32,
    eye: [Channel; 3],
    look: [Channel; 3],
    fov: Channel,
}

/// A camera as it stands and moves, world axes: what a new mover starts
/// from (`0x444910`, `0x444980`, `0x444A70`: the view's `+0x40`, `+0x60`,
/// `+0xC4` and their speeds `+0x1E0`, `+0x200`, `+0x264`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    pub shot: Shot,
    pub eye_velocity: P,
    pub look_velocity: P,
    /// Degrees.
    pub fov: f32,
}

/// The camera's movement from frame to frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Follow {
    last: Option<(Shot, f32)>,
    velocity: [P; 2],
}

impl Follow {
    /// The frame's camera drawn, `dt` after the last.
    pub fn observe(&mut self, shot: Shot, fov: f32, dt: f32) {
        if let Some((last, _)) = self.last.filter(|_| dt > 0.0) {
            self.velocity = [
                scale(sub(shot.eye, last.eye), 1.0 / dt),
                scale(sub(shot.look_at, last.look_at), 1.0 / dt),
            ];
        }
        self.last = Some((shot, fov));
    }

    pub fn moving(&self) -> Option<Moving> {
        self.last.map(|(shot, fov)| Moving {
            shot,
            eye_velocity: self.velocity[0],
            look_velocity: self.velocity[1],
            fov,
        })
    }
}

/// Degrees from the original's angle, 65536 a turn.
pub fn degrees(angle: f32) -> f32 {
    angle * 360.0 / 65536.0
}

impl Camera {
    /// `0x4519E0`: each channel from the camera as it stands a frame on
    /// (`+ velocity dt`), its rate its speed against the car it is held
    /// to, over the channel's time.
    pub fn start(chased: u32, from: &Moving, player: &Body, car: &Body, dt: f32) -> Self {
        let aim = target(player, car);
        let t = CHANNEL_TIME;
        let eye = aim
            .car
            .to_local(add(from.shot.eye, scale(from.eye_velocity, dt)));
        let eye_rate = aim.car.turn_in(sub(from.eye_velocity, car.velocity));
        let look = aim
            .player
            .to_local(add(from.shot.look_at, scale(from.look_velocity, dt)));
        let look_rate = aim.player.turn_in(sub(from.look_velocity, player.velocity));
        Self {
            chased,
            eye: std::array::from_fn(|i| Channel::moving(eye[i], eye_rate[i], t)),
            look: std::array::from_fn(|i| Channel::moving(look[i], look_rate[i], t)),
            fov: Channel::at(from.fov * 65536.0 / 360.0),
        }
    }

    /// `0x44EBB0`: the channels on by `dt` to `0x44E320`'s targets, the
    /// look-at the player's car, up the world's; the field of view in
    /// degrees.
    pub fn step(&mut self, player: &Body, car: &Body, dt: f32) -> (Shot, f32) {
        let aim = target(player, car);
        let t = CHANNEL_TIME;
        for (channel, goal) in self.eye.iter_mut().zip(aim.eye) {
            channel.step(goal, t, dt);
        }
        for channel in &mut self.look {
            channel.step(0.0, t, dt);
        }
        self.fov.step(aim.fov, t, dt);
        let shot = Shot {
            eye: aim.car.to_world(self.eye.map(|channel| channel.value)),
            look_at: aim.player.to_world(self.look.map(|channel| channel.value)),
            up: [0.0, 0.0, 1.0],
        };
        // `ftol` into the view's u16.
        (shot, degrees((self.fov.value as i32 as u16) as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    fn body(position: P, velocity: P) -> Body {
        let forward = unit(velocity);
        let up = [0.0, 0.0, 1.0];
        Body {
            position,
            velocity,
            axes: [forward, cross(up, forward), up],
        }
    }

    /// A racer 15 m behind at the player's speed is picked, but only in
    /// the replay; beside, ahead, much slower or the other way it is not.
    #[test]
    fn the_gate_takes_a_racer_close_behind() {
        let player = body([0.0; 3], [30.0, 0.0, 0.0]);
        let behind = body([-15.0, 0.0, 0.0], [31.0, 0.0, 0.0]);
        assert!(passes(&ENTER, &player, &behind, true));
        assert!(!passes(&ENTER, &player, &behind, false));
        let ahead = body([15.0, 0.0, 0.0], [31.0, 0.0, 0.0]);
        assert!(!passes(&ENTER, &player, &ahead, true));
        let slow = body([-15.0, 0.0, 0.0], [15.0, 0.0, 0.0]);
        assert!(!passes(&ENTER, &player, &slow, true));
        let across = body([-15.0, 0.0, 0.0], [0.0, 31.0, 0.0]);
        assert!(!passes(&ENTER, &player, &across, true));
        let wide = body([-15.0, 9.0, 0.0], [31.0, 0.0, 0.0]);
        assert!(!passes(&ENTER, &player, &wide, true));
        assert!(passes(&STAY, &player, &wide, true));
        let close = body([-8.0, 0.0, 0.0], [31.0, 0.0, 0.0]);
        assert!(!passes(&ENTER, &player, &close, true));
        assert!(passes(&STAY, &player, &close, true));
    }

    /// The placement's ends: 0.01 past each, the half width by distance.
    #[test]
    fn the_placement_runs_past_its_ends() {
        let (k, g) = placement(&ENTER, [-10.0, 4.0, 0.0]);
        assert!(near(g, -0.01, 1e-5) && near(k, -0.01, 1e-5), "{k} {g}");
        let (k, g) = placement(&ENTER, [-20.0, -12.0, 0.0]);
        assert!(near(g, 1.01, 1e-5) && near(k, 1.01, 1e-5), "{k} {g}");
        let (k, g) = placement(&ENTER, [-15.0, 0.0, 0.0]);
        assert!(near(g, 0.5, 1e-5) && near(k, 0.5, 1e-5), "{k} {g}");
    }

    /// The trigger: a pick while the latch is clear, the camera while
    /// Look Back is held, dropped with the latch when the car falls out.
    #[test]
    fn look_back_follows_the_chased_racer() {
        let player = body([0.0; 3], [30.0, 0.0, 0.0]);
        let mut cars = vec![(7, body([-15.0, 0.0, 0.0], [30.0, 0.0, 0.0]))];
        let mut trigger = Trigger::default();
        let dt = 1.0 / 30.0;
        assert_eq!(trigger.step(&player, &cars, false, dt), None);
        assert_eq!(trigger.chased, None, "never in a live race");
        assert_eq!(trigger.step(&player, &cars, true, dt), None);
        assert_eq!(trigger.chased, Some(7));
        trigger.look_back(true);
        assert_eq!(trigger.step(&player, &cars, true, dt), Some(7));
        // Fallen 40 m back: dropped, and Look Back with it while held.
        cars[0].1.position = [-40.0, 0.0, 0.0];
        assert_eq!(trigger.step(&player, &cars, true, dt), None);
        assert!(!trigger.latch && trigger.chased.is_none());
        // Back in reach and picked again 5 s on, the button still held:
        // Look Back stays released until it is pressed again.
        cars[0].1.position = [-15.0, 0.0, 0.0];
        assert_eq!(trigger.step(&player, &cars, true, 5.0), None);
        assert_eq!(trigger.chased, Some(7));
        trigger.look_back(false);
        trigger.look_back(true);
        assert_eq!(trigger.step(&player, &cars, true, dt), Some(7));
        // With the latch set, nothing is picked.
        let mut held = Trigger::default();
        held.look_back(true);
        assert_eq!(held.step(&player, &cars, true, dt), None);
        assert_eq!(held.chased, None);
    }

    /// While a car is chased, another is picked only after 5 s, and not
    /// the chased one again.
    #[test]
    fn a_new_pick_waits_five_seconds() {
        let player = body([0.0; 3], [30.0, 0.0, 0.0]);
        let cars = vec![
            (1, body([-15.0, 2.0, 0.0], [30.0, 0.0, 0.0])),
            (2, body([-15.0, -2.0, 0.0], [30.0, 0.0, 0.0])),
        ];
        let mut trigger = Trigger::default();
        trigger.step(&player, &cars, true, 0.1);
        assert_eq!(trigger.chased, Some(1));
        for _ in 0..48 {
            trigger.step(&player, &cars, true, 0.1);
        }
        assert_eq!(trigger.chased, Some(1));
        trigger.step(&player, &cars, true, 0.3);
        assert_eq!(trigger.chased, Some(2));
    }

    /// The camera: behind the chased car on the far side of the line, the
    /// player's car in the middle of the shot, the field of view wider
    /// near and narrower far.
    #[test]
    fn the_camera_frames_the_racer_and_the_player() {
        let player = body([0.0; 3], [30.0, 0.0, 0.0]);
        let car = body([-7.5, 0.0, 0.0], [30.0, 0.0, 0.0]);
        let aim = target(&player, &car);
        let eye = aim.car.to_world(aim.eye);
        assert!(eye[0] < -7.5 - 2.0 - 1.9, "{eye:?}");
        assert!(eye[2] > 1.0, "{eye:?}");
        assert!(near(aim.fov, 12000.0, 100.0), "{}", aim.fov);
        let far = body([-29.0, 0.0, 0.0], [30.0, 0.0, 0.0]);
        assert!(target(&player, &far).fov < 7000.0);
        // Settled: the look-at the player's position.
        let from = Moving {
            shot: Shot {
                eye: [-6.0, 0.0, 2.0],
                look_at: [0.0, 0.0, 1.0],
                up: [0.0, 0.0, 1.0],
            },
            eye_velocity: [30.0, 0.0, 0.0],
            look_velocity: [30.0, 0.0, 0.0],
            fov: 71.52,
        };
        let mut camera = Camera::start(3, &from, &player, &car, 1.0 / 30.0);
        let mut last = None;
        for _ in 0..90 {
            last = Some(camera.step(&player, &car, 1.0 / 30.0));
        }
        let (shot, fov) = last.expect("stepped");
        assert!(
            length(sub(shot.look_at, player.position)) < 0.01,
            "{shot:?}"
        );
        assert!(length(sub(shot.eye, eye)) < 0.01, "{shot:?} {eye:?}");
        assert!(near(fov, degrees(aim.fov), 0.05), "{fov}");
    }
}
