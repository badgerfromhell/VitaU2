//! The rearview mirror (item 108; research note O4, `tools/research-open/OPEN.md`
//! "## O4 — rearview mirror", `o4_spec.json`).
//!
//! The original gives a single player view 3 for the mirror (`0x5F1670`) and
//! shows it while Gameplay's Rearview Mirror (`0x83AA18`, On by default:
//! `0x511703`, `0x502601`) is on and the camera's resolved view is the bumper's
//! or the hood's (`0x600090`, `0x445A90`). Its mover (`0x44BA80`) takes the car's
//! matrix, turns it to look back and lifts the eye half a metre (`0x7EC4C0`);
//! its field is the u16 angle 20,000 (`0x44BE42`), its near and far planes
//! 0.75 and 192 m. It is drawn into a 256 x 256 target (`0x5BA1A0`) with the
//! world's prepared list, the cars but the player's and their particles and
//! lamps (`0x5CAAD0`), and laid on the screen as a quad at 200..440 by 15..95
//! of the 640 x 480 canvas, its U reversed: a mirror (`0x5CBF40`).
//!
//! Ours: the world's opaque, light and cutout passes and the traffic are
//! drawn, not its particles or lamps; the mirror's camera takes the car's
//! own up for the eye's lift; the quad is drawn opaque, where the original
//! blends it at the target's alpha, since this runtime's world writes the
//! road's reflectivity into the frame's alpha.

/// The target's side, pixels (`0x7FEE80`, `0x7FEE84`).
pub const TARGET_SIZE: u32 = 256;
/// The near and far planes, metres (`0x7870D4`, `0x7870D8`).
pub const NEAR: f32 = 0.75;
pub const FAR: f32 = 192.0;
/// The field of view as the original's u16 angle (`0x44BE42`): 109.86
/// degrees, across and down alike on the square target.
pub const FOV_ANGLE: u16 = 20_000;
/// The eye over the car's origin along its up (`0x7EC4C0`'s `0.5`).
pub const EYE_LIFT: f32 = 0.5;
/// A world batch's least projected size in the mirror (`0x5D671A`, a context
/// with `0x1800`): 32, at the scale `256 / tan(fov / 2)` (`0x5C7EC0`).
pub const MIN_SIZE: f32 = 32.0;
/// The quad on the 640 x 480 canvas (`0x5CC0F5`): left, top, right, bottom.
pub const CANVAS_RECT: [f32; 4] = [200.0, 15.0, 440.0, 95.0];

/// The field of view in radians.
pub fn fov() -> f32 {
    f32::from(FOV_ANGLE) / 65_536.0 * std::f32::consts::TAU
}

/// The mirror's camera: where it is and its frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: [f32; 3],
    pub forward: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalised(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 1.0e-6 {
        [v[0] / length, v[1] / length, v[2] / length]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// The camera from the car's origin and its forward and up axes in the
/// world (`0x44BA80`): looking back along the car, the eye lifted along its
/// up. Its right is the car's left, so the picture reads as seen from the
/// driver's seat facing back; the quad's reversed U makes it a mirror.
pub fn camera(origin: [f32; 3], car_forward: [f32; 3], car_up: [f32; 3]) -> Camera {
    let up = normalised(car_up);
    let forward = normalised([-car_forward[0], -car_forward[1], -car_forward[2]]);
    let right = normalised(cross(forward, up));
    // Upright against the forward that was given.
    let up = cross(right, forward);
    Camera {
        eye: [
            origin[0] + up[0] * EYE_LIFT,
            origin[1] + up[1] * EYE_LIFT,
            origin[2] + up[2] * EYE_LIFT,
        ],
        forward,
        right,
        up,
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The camera's view and projection, column-major as the runtime's world
/// matrix (`main.rs`'s `vita_world_view_projection_matrix`): clip `w` the
/// depth along the view, depth from -1 at the near plane to 1 at the far.
pub fn view_projection(camera: &Camera) -> [f32; 16] {
    let f = 1.0 / (fov() * 0.5).tan();
    let depth_scale = (FAR + NEAR) / (FAR - NEAR);
    let depth_offset = -2.0 * FAR * NEAR / (FAR - NEAR);
    let (r, u, w) = (camera.right, camera.up, camera.forward);
    let tr = -dot(camera.eye, r);
    let tu = -dot(camera.eye, u);
    let tw = -dot(camera.eye, w);
    // Projection times view, written out.
    [
        f * r[0],
        f * u[0],
        depth_scale * w[0],
        w[0],
        f * r[1],
        f * u[1],
        depth_scale * w[1],
        w[1],
        f * r[2],
        f * u[2],
        depth_scale * w[2],
        w[2],
        f * tr,
        f * tu,
        depth_scale * tw + depth_offset,
        tw,
    ]
}

/// Whether a sphere is in the mirror's view and big enough there
/// (`0x5D64D0`, `0x5D6570`): in front of the eye by more than its radius
/// back, within the far plane and the square field, and projected at least
/// [`MIN_SIZE`] at the scale `256 / tan(fov / 2)`.
pub fn sees(camera: &Camera, centre: [f32; 3], radius: f32) -> bool {
    let relative = [
        centre[0] - camera.eye[0],
        centre[1] - camera.eye[1],
        centre[2] - camera.eye[2],
    ];
    let depth = dot(relative, camera.forward);
    if depth < -radius || depth - radius > FAR {
        return false;
    }
    let tan = (fov() * 0.5).tan();
    if depth > NEAR + radius
        && (dot(relative, camera.right).abs() > depth * tan + radius
            || dot(relative, camera.up).abs() > depth * tan + radius)
    {
        return false;
    }
    let distance = dot(relative, relative).sqrt() - radius;
    let scale = 256.0 / tan;
    let size = if distance > radius {
        scale / distance * radius
    } else {
        scale
    };
    size >= MIN_SIZE
}

/// The quad on a screen of `screen` pixels, the canvas centred at the
/// height's scale as the front end draws it (`feng::canvas`, an
/// even scale): left, top, right, bottom.
pub fn screen_rect(screen: [f32; 2]) -> [f32; 4] {
    let scale = screen[1] / 480.0;
    let margin = ((screen[0] - 640.0 * scale) * 0.5).max(0.0);
    [
        CANVAS_RECT[0] * scale + margin,
        CANVAS_RECT[1] * scale,
        CANVAS_RECT[2] * scale + margin,
        CANVAS_RECT[3] * scale,
    ]
}

/// The quad's corners and their texture coordinates, (x, y, u, v) from top
/// left round clockwise: the left edge takes U 1 and the right U 0
/// (`0x5CC0F5`), the picture reversed.
pub fn quad(screen: [f32; 2]) -> [[f32; 4]; 4] {
    let [left, top, right, bottom] = screen_rect(screen);
    [
        [left, top, 1.0, 0.0],
        [right, top, 0.0, 0.0],
        [right, bottom, 0.0, 1.0],
        [left, bottom, 1.0, 1.0],
    ]
}

/// Whether the mirror shows: the option on and the camera's view the
/// bumper's or the hood's (`0x600090`, `0x445A90`), outside the shops and
/// cutscenes.
pub fn shown(option: bool, bumper_or_hood: bool, in_shop_or_scene: bool) -> bool {
    option && bumper_or_hood && !in_shop_or_scene
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(matrix: &[f32; 16], point: [f32; 3]) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        for (row, value) in out.iter_mut().enumerate() {
            *value = matrix[row] * point[0]
                + matrix[4 + row] * point[1]
                + matrix[8 + row] * point[2]
                + matrix[12 + row];
        }
        out
    }

    /// A level car at the origin facing +x: the eye half a metre up, looking
    /// back along -x, its right the car's left (+y); 109.86 degrees.
    #[test]
    fn the_mirror_looks_back_from_half_a_metre_up() {
        let camera = camera([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert_eq!(camera.eye, [0.0, 0.0, 0.5]);
        assert_eq!(camera.forward, [-1.0, 0.0, 0.0]);
        assert!((camera.right[1] - 1.0).abs() < 1e-6, "{:?}", camera.right);
        assert!((fov().to_degrees() - 109.863_28).abs() < 1e-3);
    }

    /// A point 10 m behind the car is in the middle of the picture, between
    /// the planes; one on the car's left lands right of the middle before
    /// the quad reverses it; one ahead is behind the eye.
    #[test]
    fn the_projection_puts_what_is_behind_in_the_picture() {
        let camera = camera([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let matrix = view_projection(&camera);
        let behind = project(&matrix, [-10.0, 0.0, 0.5]);
        assert!((behind[0] / behind[3]).abs() < 1e-5);
        assert!((behind[1] / behind[3]).abs() < 1e-5);
        let depth = behind[2] / behind[3];
        assert!(depth > -1.0 && depth < 1.0, "{depth}");
        let left = project(&matrix, [-10.0, 3.0, 0.5]);
        assert!(left[0] / left[3] > 0.1);
        let ahead = project(&matrix, [10.0, 0.0, 0.5]);
        assert!(ahead[3] < 0.0);
        let near = project(&matrix, [-NEAR, 0.0, 0.5]);
        assert!((near[2] / near[3] + 1.0).abs() < 1e-4);
        let far = project(&matrix, [-FAR, 0.0, 0.5]);
        assert!((far[2] / far[3] - 1.0).abs() < 1e-4);
    }

    /// Behind and near, a 20 m batch is seen; ahead, past the far plane, or
    /// small and far away it is not.
    #[test]
    fn the_cull_keeps_what_the_mirror_can_show() {
        let camera = camera([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert!(sees(&camera, [-50.0, 0.0, 0.0], 20.0));
        assert!(!sees(&camera, [60.0, 0.0, 0.0], 20.0));
        assert!(!sees(&camera, [-260.0, 0.0, 0.0], 20.0));
        assert!(
            !sees(&camera, [-150.0, 0.0, 0.0], 1.0),
            "projected under 32"
        );
        assert!(sees(&camera, [0.0, 0.0, 0.0], 3.0), "around the eye");
    }

    /// On the Vita's 960 x 544 the quad stands at 344..616 by 17..107.7, its
    /// left edge taking U 1.
    #[test]
    fn the_quad_sits_top_centre_reversed() {
        let rect = screen_rect([960.0, 544.0]);
        assert!((rect[0] - 344.0).abs() < 0.01 && (rect[2] - 616.0).abs() < 0.01);
        assert!((rect[1] - 17.0).abs() < 0.01 && (rect[3] - 107.666_67).abs() < 0.01);
        let corners = quad([960.0, 544.0]);
        assert_eq!(corners[0][2], 1.0);
        assert_eq!(corners[1][2], 0.0);
        assert!(shown(true, true, false));
        assert!(!shown(false, true, false) && !shown(true, false, false));
    }
}
