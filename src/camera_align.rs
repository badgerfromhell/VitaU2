//! The swivel camera's return to its chase position.
//!
//! The right stick orbits the camera about the car, and until now the orbit
//! stayed wherever it was left: turn the view to look at the side of the car,
//! drive off, and it kept looking at the side. A request after run
//! 0035 was for the swivel camera to come back behind the car once the car has
//! been moving for a while, to a fixed chase angle rather than wherever the
//! pitch was left, and to leave the zoom alone.
//!
//! So: once the stick has been let go and the car has been driving forward
//! for [`ALIGN_AFTER_SECONDS`], the orbit eases back to straight behind and the
//! pitch to [`ALIGNED_PITCH`]. Reversing, or crawling slower than the reverse
//! camera's own threshold, neither aligns nor counts toward the wait, and
//! touching the stick starts the wait again. The distance is never read or
//! written here.

use std::f32::consts::{PI, TAU};

/// How long the car must drive forward, stick untouched, before the camera
/// starts back. A design figure.
pub const ALIGN_AFTER_SECONDS: f32 = 10.0;

/// Where the pitch settles, radians above the car's centreline: 17 degrees,
/// the middle of the "15 or 20" asked for.
pub const ALIGNED_PITCH: f32 = 0.30;

/// How quickly the camera swings back once it starts, as the time constant of
/// an exponential ease. About 1.5 s to be all but there.
const ALIGN_TIME_CONSTANT: f32 = 0.5;

/// Wraps an angle to (-PI, PI], so the orbit returns the short way round.
fn wrap(angle: f32) -> f32 {
    let wrapped = (angle + PI).rem_euclid(TAU) - PI;
    if wrapped <= -PI {
        wrapped + TAU
    } else {
        wrapped
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CameraAlign {
    /// Seconds of forward driving since the stick was last touched.
    driving: f32,
}

impl CameraAlign {
    /// Starts the wait again, as the stick does and as a camera change does.
    pub fn reset(&mut self) {
        self.driving = 0.0;
    }

    /// Whether the camera is on its way back or already there.
    pub fn aligning(&self) -> bool {
        self.driving >= ALIGN_AFTER_SECONDS
    }

    /// Advances one frame. `stick_active` is whether the right stick is
    /// outside its dead zone this frame; `forward_speed` is the car's speed
    /// along its heading, metres per second, negative in reverse; and
    /// `minimum_speed` is the reverse camera's flip speed, below which the
    /// camera is left where it is.
    pub fn step(
        &mut self,
        stick_active: bool,
        forward_speed: f32,
        minimum_speed: f32,
        dt: f32,
        yaw_offset: &mut f32,
        pitch: &mut f32,
    ) {
        if stick_active {
            self.reset();
            return;
        }
        if forward_speed <= minimum_speed {
            return;
        }
        self.driving += dt;
        if !self.aligning() {
            return;
        }
        let pull = 1.0 - (-dt / ALIGN_TIME_CONSTANT).exp();
        *yaw_offset = wrap(*yaw_offset);
        *yaw_offset -= *yaw_offset * pull;
        *pitch += (ALIGNED_PITCH - *pitch) * pull;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const MIN: f32 = 5.0 / 3.6;

    fn run(align: &mut CameraAlign, seconds: f32, speed: f32, yaw: &mut f32, pitch: &mut f32) {
        let steps = (seconds / DT).round() as usize;
        for _ in 0..steps {
            align.step(false, speed, MIN, DT, yaw, pitch);
        }
    }

    /// Nothing moves before the wait is up, and everything is home well after.
    #[test]
    fn the_camera_waits_then_swings_back_behind() {
        let mut align = CameraAlign::default();
        let (mut yaw, mut pitch) = (1.4f32, -0.4f32);
        run(
            &mut align,
            ALIGN_AFTER_SECONDS - 0.5,
            20.0,
            &mut yaw,
            &mut pitch,
        );
        assert_eq!((yaw, pitch), (1.4, -0.4), "moved before the wait was up");
        run(&mut align, 4.0, 20.0, &mut yaw, &mut pitch);
        assert!(yaw.abs() < 0.01, "yaw still {yaw}");
        assert!((pitch - ALIGNED_PITCH).abs() < 0.01, "pitch still {pitch}");
    }

    /// Reversing or crawling neither aligns nor counts toward the wait.
    #[test]
    fn reversing_and_crawling_leave_the_camera_alone() {
        let mut align = CameraAlign::default();
        let (mut yaw, mut pitch) = (2.0f32, 0.9f32);
        run(&mut align, 30.0, -6.0, &mut yaw, &mut pitch);
        run(&mut align, 30.0, MIN * 0.5, &mut yaw, &mut pitch);
        assert_eq!((yaw, pitch), (2.0, 0.9));
        assert!(!align.aligning(), "the wait advanced while reversing");
    }

    /// Touching the stick starts the wait again.
    #[test]
    fn the_stick_restarts_the_wait() {
        let mut align = CameraAlign::default();
        let (mut yaw, mut pitch) = (1.0f32, 0.1f32);
        run(
            &mut align,
            ALIGN_AFTER_SECONDS - 1.0,
            20.0,
            &mut yaw,
            &mut pitch,
        );
        align.step(true, 20.0, MIN, DT, &mut yaw, &mut pitch);
        run(
            &mut align,
            ALIGN_AFTER_SECONDS - 1.0,
            20.0,
            &mut yaw,
            &mut pitch,
        );
        assert_eq!(
            (yaw, pitch),
            (1.0, 0.1),
            "the stick did not restart the wait"
        );
    }

    /// An orbit wound past half a turn comes back the short way.
    #[test]
    fn a_wound_up_orbit_returns_the_short_way() {
        let mut align = CameraAlign::default();
        let (mut yaw, mut pitch) = (TAU + 0.3, ALIGNED_PITCH);
        run(
            &mut align,
            ALIGN_AFTER_SECONDS + 0.05,
            20.0,
            &mut yaw,
            &mut pitch,
        );
        assert!(yaw > 0.0 && yaw < 0.31, "wrapped the long way: {yaw}");
        let (mut yaw, mut pitch) = (3.0f32, ALIGNED_PITCH);
        let mut align = CameraAlign::default();
        run(
            &mut align,
            ALIGN_AFTER_SECONDS + 3.0,
            20.0,
            &mut yaw,
            &mut pitch,
        );
        assert!(yaw.abs() < 0.05, "{yaw}");
    }
}
