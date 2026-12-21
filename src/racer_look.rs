//! The racers drawn as the player's car is (research note N41, item 160).
//!
//! The original sends every car but traffic through one renderer,
//! `0x620AE0` (`0x6316D0` routes descriptor type 3 to `0x6162E0` and every
//! other to it, `0x631808..0x6318E5`), so a racer takes the player's paint
//! and material replacements, its lighting (`0x48ED60` then `0x48F660` and
//! `0x440FD0`, from the key-light set `0x7F3F00`, `0x6165F1` / `0x620FF3`) and
//! the one shared environment cube (N23). Nothing in that path picks a
//! cheaper look for a racer. What differs from the player is only what the
//! original leaves out of it: the world headlight projector, the trunk's
//! audio, and the levels of detail its projected size chooses (R6), which a
//! car near the camera, as the player's mostly is, never leaves.
//!
//! This module holds what a racer's light job is made of, so the host can
//! check it takes the player's inputs, and R6's projected size and level of
//! detail (`0x48ACB0`, `0x621149..0x621230`), which decide whether a racer
//! is drawn at all, at which of its levels (its body's B, C or D and its
//! wheels' to C, `car_lod`, item 160), and whether its brakes are (N17);
//! and the frame rate's bias on those levels (ours,
//! `frame_hold::RacerDetail`).

use crate::car_envmap;
use crate::car_light::{self, Frame, Harmonic, Lamp, Scales};

/// A racer's placement: its origin and its axes, forward, left and up (the
/// mover's pose, `ai_test_race::Pose`'s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub origin: [f32; 3],
    pub axes: [[f32; 3]; 3],
}

impl Pose {
    pub fn frame(&self) -> Frame {
        Frame {
            forward: self.axes[0],
            left: self.axes[1],
            up: self.axes[2],
        }
    }

    /// Its placement as a column-major matrix: the axes its first three
    /// columns, the origin the fourth.
    pub fn model(&self) -> [f32; 16] {
        let [f, l, u] = self.axes;
        let o = self.origin;
        [
            f[0], f[1], f[2], 0.0, l[0], l[1], l[2], 0.0, u[0], u[1], u[2], 0.0, o[0], o[1], o[2],
            1.0,
        ]
    }
}

/// The two inputs of a racer's light job, taken as the player's car takes
/// its own (N41: `0x48ED60(out, 0x7F3F00, carPosition, 0, 0x871B50, view)`
/// for both): the harmonic of the camera's key lights and the lamps that
/// reach it, in its own frame; and the eye in its own space, pulled to
/// [`car_envmap::EYE_RADIUS`] when `pulled` (Developer > Car look > Car light
/// eye, N23's `0x48A6A0`), else where the camera is.
pub fn light_inputs(
    camera: &Frame,
    camera_eye: [f32; 3],
    pose: &Pose,
    lamps: &[Lamp],
    scales: &Scales,
) -> (Harmonic, [f32; 3]) {
    let frame = pose.frame();
    let harmonic = car_light::car_harmonic_scaled(camera, &frame, pose.origin, lamps, scales);
    // The eye pulled to 2.78 m from the car (`0x48A6A0`), as the player's.
    let eye = car_envmap::local_eye(&pose.model(), camera_eye, false);
    (harmonic, eye)
}

/// Whether a racer's light job goes this frame: on the frames the player's
/// does not (ours: its worker's cores take the player's car one frame and
/// the racers the next, every other frame as the player's), and only for a
/// racer a view draws, the main view or the rearview mirror (item 160).
pub fn light_due(frame: u32, drawn: bool) -> bool {
    drawn && frame % 2 == 1
}

/// The sphere radius `0x48ACB0` is called with for a car, metres.
pub const SIZE_RADIUS: f64 = 3.0;

/// The racers' size thresholds (`0x7A66DC`) and traffic's (`0x7A66EC`): a
/// car's body level advances while its size is under the level's entry.
pub const RACER_SIZES: [f32; 4] = [40.0, 30.0, 20.0, 0.0];
pub const TRAFFIC_SIZES: [f32; 4] = [40.0, 20.0, 10.0, 0.0];

/// `0x7A6700`: the size's scale in the secondary view mode.
pub const SECONDARY_SCALE: f64 = 0.699_999_988_079_071;

/// A car's least size drawn: under it `0x620AE0` and `0x6162E0` return.
pub const LEAST_SIZE: i32 = 4;

/// The level a racer's brakes stop at (N17: `bodyLOD <= 1`).
pub const BRAKES_UP_TO: i32 = 1;

/// `0x48ACB0(view, carPosition, 3)`: a car's projected size at the view's
/// scale `view+0xC` (`256 / tan(fov / 2)`, `0x5C7EC0`): 0 behind the eye
/// past the radius, else the scale times 3 over the distance less 3, or
/// twice the scale within 1.5 m of the sphere; the sums wide, as the
/// original's x87 takes them.
pub fn projected_size(scale: f32, eye: [f32; 3], forward: [f32; 3], position: [f32; 3]) -> i32 {
    let delta: [f64; 3] = std::array::from_fn(|i| f64::from(position[i]) - f64::from(eye[i]));
    let along = (delta[2] * f64::from(forward[2]) + delta[1] * f64::from(forward[1]))
        + delta[0] * f64::from(forward[0]);
    if along < -SIZE_RADIUS {
        return 0;
    }
    let distance =
        ((delta[2] * delta[2] + delta[1] * delta[1]) + delta[0] * delta[0]).sqrt() - SIZE_RADIUS;
    if distance > SIZE_RADIUS * 0.5 {
        (f64::from(scale) / distance * SIZE_RADIUS) as i32
    } else {
        (f64::from(scale) * 2.0) as i32
    }
}

/// What the renderer picks a car's levels from
/// (`0x616707..0x6167C8` for traffic, `0x621149..0x621230` for the rest).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LodInput {
    pub racer: bool,
    pub size: i32,
    /// Car Geometry Detail (`0x870CF8`): High writes 0 to both controls
    /// (`0x8A1C10`, `0x8A1C14`), Low 1.
    pub high_detail: bool,
    /// `0x5B98A0() == 3` outside game state 3: the size times
    /// [`SECONDARY_SCALE`] and both controls 1.
    pub secondary: bool,
    /// A racer's `0x499DB0` (`0x836352` nonzero): both levels 0.
    pub force_high: bool,
    /// The car's `+0x424` 0 and its render info's `+0x2EB8` set: a body at
    /// level 3 drawn at 2.
    pub special: bool,
    /// The debug overrides `0x802728` and `0x80272C`, -1 for none.
    pub override_body: i32,
    pub override_companion: i32,
    /// Levels coarser than the size picks (ours: the
    /// racers' detail by the frame rate, `frame_hold::RacerDetail`), added
    /// to the body's and the companion's after R6's table and before the
    /// clamp to D; 0 is R6's own choice. Under the least size the car is
    /// still not drawn and over it still drawn: the bias never hides one.
    pub bias: i32,
}

/// The renderer's choice: the size it tested, whether the car is drawn,
/// and its body's and companion's levels (0 to 3 are A to D) and the
/// wheels' (the companion's, at most 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lod {
    pub size: i32,
    pub draw: bool,
    pub body: Option<i32>,
    pub companion: Option<i32>,
    pub wheel: Option<i32>,
}

impl Lod {
    /// Whether the car's brakes draw (N17: body level 1 or nearer).
    pub fn brakes(&self) -> bool {
        self.draw && self.body.is_some_and(|body| body <= BRAKES_UP_TO)
    }
}

/// R6's level of detail for a car of `input`'s size.
pub fn lod(input: &LodInput) -> Lod {
    let table = if input.racer {
        &RACER_SIZES
    } else {
        &TRAFFIC_SIZES
    };
    let (mut body, mut companion) = if input.high_detail { (0, 0) } else { (1, 1) };
    let mut size = input.size;
    if input.secondary {
        size = (f64::from(size) * SECONDARY_SCALE) as i32;
        body = 1;
        companion = 1;
    }
    if size < LEAST_SIZE {
        return Lod {
            size,
            draw: false,
            body: None,
            companion: None,
            wheel: None,
        };
    }
    // The table's last entry is 0, under every size drawn.
    while (size as f32) < table[body as usize] {
        body += 1;
        companion += 1;
    }
    // The frame rate's bias (ours): R6's table untouched, its choice made
    // coarser and clamped with it; the companion, which R6's walk never
    // takes past D, clamped with the body.
    let bias = input.bias.max(0);
    body += bias;
    companion += bias;
    if input.racer && input.force_high {
        body = 0;
        companion = 0;
    } else {
        body = body.min(3);
        companion = companion.min(3);
        if body >= 3 && input.special {
            body = 2;
        }
    }
    if input.override_body != -1 {
        body = input.override_body;
    }
    if input.override_companion != -1 {
        companion = input.override_companion;
    }
    Lod {
        size,
        draw: body != -1 || companion != -1,
        body: Some(body),
        companion: Some(companion),
        wheel: Some(companion.min(2)),
    }
}

/// A racer as the port draws it: High detail (the port has no Low), the
/// main view (no secondary mode) and no debug overrides; `0x499DB0` and the
/// special gate's two fields are not read in the port and taken as off
/// (ours); `bias` levels coarser by the frame rate (ours, 0 for R6's).
pub fn racer_lod(size: i32, bias: i32) -> Lod {
    lod(&LodInput {
        racer: true,
        size,
        high_detail: true,
        override_body: -1,
        override_companion: -1,
        bias,
        ..LodInput::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The port's racer: A from 40, B from 30, C from 20, D under, gone
    /// under 4; its brakes to B.
    #[test]
    fn a_racers_levels_by_size() {
        let racer_lod = |size| racer_lod(size, 0);
        let body = |size| racer_lod(size).body;
        assert_eq!(body(80), Some(0));
        assert_eq!(body(40), Some(0));
        assert_eq!(body(39), Some(1));
        assert_eq!(body(30), Some(1));
        assert_eq!(body(29), Some(2));
        assert_eq!(body(20), Some(2));
        assert_eq!(body(19), Some(3));
        assert_eq!(body(4), Some(3));
        assert!(!racer_lod(3).draw);
        assert!(racer_lod(30).brakes());
        assert!(!racer_lod(29).brakes());
        assert!(!racer_lod(3).brakes());
    }

    /// The frame rate's bias on the port's racer (ours): one level coarser
    /// at 1, D at 3, clamped at D, the wheels at C at most; its brakes
    /// only while the body stays at B or nearer; a racer too small to draw
    /// still not drawn and one drawn still drawn.
    #[test]
    fn a_racers_levels_by_the_bias() {
        let levels = |size, bias| {
            let lod = racer_lod(size, bias);
            (lod.body, lod.companion, lod.wheel)
        };
        assert_eq!(levels(80, 0), (Some(0), Some(0), Some(0)));
        assert_eq!(levels(80, 1), (Some(1), Some(1), Some(1)));
        assert_eq!(levels(80, 3), (Some(3), Some(3), Some(2)));
        assert_eq!(levels(35, 1), (Some(2), Some(2), Some(2)));
        assert_eq!(levels(25, 1), (Some(3), Some(3), Some(2)));
        assert_eq!(levels(19, 1), (Some(3), Some(3), Some(2)));
        assert_eq!(levels(19, 3), (Some(3), Some(3), Some(2)));
        // Never finer than R6's.
        assert_eq!(levels(35, -2), levels(35, 0));
        assert!(racer_lod(80, 1).brakes());
        assert!(!racer_lod(80, 2).brakes());
        assert!(!racer_lod(3, 3).draw);
        assert!(racer_lod(4, 3).draw);
        assert_eq!(racer_lod(4, 3).size, racer_lod(4, 0).size);
    }

    fn turned(yaw: f32) -> Pose {
        let (s, c) = yaw.sin_cos();
        Pose {
            origin: [12.0, -40.0, 3.0],
            axes: [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    /// A racer standing where the player's car stands takes the player's
    /// harmonic and eye: the same `0x48ED60` inputs, nothing of its own.
    #[test]
    fn a_racer_takes_the_players_light_where_the_player_stands() {
        let camera = Frame {
            forward: [0.0, 1.0, 0.0],
            left: [-1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
        };
        let pose = turned(0.7);
        let lamps = [Lamp {
            position: [14.0, -38.0, 8.0],
            colour: [255, 200, 120],
            inner: 5.0,
            outer: 20.0,
        }];
        let eye = [10.0, -46.0, 5.0];
        let (harmonic, pulled) = light_inputs(&camera, eye, &pose, &lamps, &Scales::ORIGINAL);
        // The player's: its frame from its body matrix's columns.
        let model = pose.model();
        let player_frame = Frame {
            forward: [model[0], model[1], model[2]],
            left: [model[4], model[5], model[6]],
            up: [model[8], model[9], model[10]],
        };
        let player = car_light::car_harmonic_scaled(
            &camera,
            &player_frame,
            [model[12], model[13], model[14]],
            &lamps,
            &Scales::ORIGINAL,
        );
        assert_eq!(harmonic, player);
        // The eye pulled, the player's `local_eye` on the same matrix.
        assert_eq!(pulled, car_envmap::local_eye(&model, eye, false));
    }

    /// Every other frame, the player's off frames, and never for a racer
    /// out of view.
    #[test]
    fn a_racers_light_takes_the_players_off_frames() {
        assert!(!light_due(0, true));
        assert!(light_due(1, true));
        assert!(!light_due(1, false));
        assert_eq!((0..10).filter(|&f| light_due(f, true)).count(), 5);
    }
}
