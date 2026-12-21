//! Whether a bounding sphere can be seen: the camera's view as a cone of
//! planes, built once a frame (item 62).
//!
//! `main.rs` asked `render_group_visible` about every batch of every resident
//! record, each call taking `tan` of the field of view afresh: some 7,000
//! calls a frame in the city, inside a cull that run 0043 measured at 9.6 ms.
//! The answer is the same; only the `tan` moved out of the loop.

use crate::vecmath::dot;

/// The camera's frame and the view's extent, for one frame's tests.
#[derive(Clone, Copy, Debug)]
pub struct ViewCone {
    pub eye: [f32; 3],
    pub forward: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub near: f32,
    pub far: f32,
    /// `tan(fov_y / 2)`, and that times the screen's aspect.
    pub tan_half_height: f32,
    pub tan_half_width: f32,
}

impl ViewCone {
    /// `fov_y` in radians; `aspect` is width over height.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        eye: [f32; 3],
        forward: [f32; 3],
        right: [f32; 3],
        up: [f32; 3],
        near: f32,
        far: f32,
        fov_y: f32,
        aspect: f32,
    ) -> Self {
        let tan_half_height = (fov_y * 0.5).tan();
        ViewCone {
            eye,
            forward,
            right,
            up,
            near,
            far,
            tan_half_height,
            tan_half_width: tan_half_height * aspect,
        }
    }

    /// Whether a sphere at `center` of `radius` may be on screen: in front of
    /// the near plane, short of the far one, and inside the four sides, each
    /// widened by the radius. Anything that reaches the near plane is kept.
    pub fn sees(&self, center: [f32; 3], radius: f32) -> bool {
        let relative = [
            center[0] - self.eye[0],
            center[1] - self.eye[1],
            center[2] - self.eye[2],
        ];
        let depth = dot(relative, self.forward);
        if depth + radius < self.near || depth - radius > self.far {
            return false;
        }
        if depth <= self.near + radius {
            return true;
        }
        dot(relative, self.right).abs() <= depth * self.tan_half_width + radius
            && dot(relative, self.up).abs() <= depth * self.tan_half_height + radius
    }
}

/// Where a far row's batch is drawn (item 90, N5): `near`, through the
/// world's projection, while `world` sees it; `beyond`, through the
/// backdrop's, while `backdrop` sees it and some of it lies past the
/// world's far plane, which clips it there. A batch across the plane is
/// both, its near part drawn over its backdrop copy.
pub fn far_row_placement(
    world: &ViewCone,
    backdrop: &ViewCone,
    center: [f32; 3],
    radius: f32,
) -> (bool, bool) {
    let near = world.sees(center, radius);
    let relative = [
        center[0] - world.eye[0],
        center[1] - world.eye[1],
        center[2] - world.eye[2],
    ];
    let beyond = dot(relative, world.forward) + radius > world.far && backdrop.sees(center, radius);
    (near, beyond)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cone() -> ViewCone {
        ViewCone::new(
            [10.0, 20.0, 5.0],
            [1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            0.35,
            300.0,
            1.124,
            960.0 / 544.0,
        )
    }

    /// What `main.rs`'s test answered, for the spheres of a grid around the
    /// camera: the two agree everywhere.
    #[test]
    fn it_answers_as_the_per_batch_test_did() {
        let cone = cone();
        let old = |center: [f32; 3], radius: f32| {
            let relative = [
                center[0] - cone.eye[0],
                center[1] - cone.eye[1],
                center[2] - cone.eye[2],
            ];
            let depth = dot(relative, cone.forward);
            if depth + radius < 0.35 || depth - radius > 300.0 {
                return false;
            }
            if depth <= 0.35 + radius {
                return true;
            }
            let half_height = depth * (1.124f32 * 0.5).tan();
            let half_width = half_height * 960.0 / 544.0;
            dot(relative, cone.right).abs() <= half_width + radius
                && dot(relative, cone.up).abs() <= half_height + radius
        };
        let mut seen = 0;
        for x in (-40..=340).step_by(20) {
            for y in (-200..=240).step_by(20) {
                for z in (-100..=100).step_by(25) {
                    for radius in [0.5f32, 8.0, 40.0] {
                        let center = [x as f32, y as f32, z as f32];
                        assert_eq!(
                            cone.sees(center, radius),
                            old(center, radius),
                            "{center:?} {radius}"
                        );
                        seen += usize::from(old(center, radius));
                    }
                }
            }
        }
        assert!(seen > 100, "the grid should see something: {seen}");
    }

    /// A far row's batch (item 90, N5): inside the far plane the world's,
    /// past it the backdrop's, across it both; behind or beside the camera
    /// neither.
    #[test]
    fn a_far_rows_batch_is_drawn_either_side_of_the_far_plane() {
        let world = cone();
        let backdrop = ViewCone {
            far: 24_000.0,
            ..world
        };
        let at = |x: f32| [x, 20.0, 5.0];
        assert_eq!(
            far_row_placement(&world, &backdrop, at(110.0), 10.0),
            (true, false)
        );
        assert_eq!(
            far_row_placement(&world, &backdrop, at(305.0), 10.0),
            (true, true)
        );
        assert_eq!(
            far_row_placement(&world, &backdrop, at(1210.0), 60.0),
            (false, true)
        );
        assert_eq!(
            far_row_placement(&world, &backdrop, at(-990.0), 60.0),
            (false, false)
        );
        assert_eq!(
            far_row_placement(&world, &backdrop, [1210.0, 5000.0, 5.0], 60.0),
            (false, false)
        );
    }

    #[test]
    fn behind_and_beyond_are_hidden_and_the_near_plane_is_kept() {
        let cone = cone();
        assert!(!cone.sees([0.0, 20.0, 5.0], 1.0), "behind");
        assert!(!cone.sees([400.0, 20.0, 5.0], 1.0), "beyond the far plane");
        assert!(cone.sees([10.2, 20.0, 5.0], 1.0), "on the near plane");
        assert!(cone.sees([60.0, 20.0, 5.0], 1.0), "straight ahead");
        assert!(!cone.sees([60.0, 150.0, 5.0], 1.0), "off to the side");
    }
}
