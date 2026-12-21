//! The car's environment map (item 14; research note N23,
//! `tools/research-next/INDEX.md` "N23 — Car environment map",
//! `n23_handover_spec.json` and its component packets `n23_*_spec.json`): the
//! original's cube as `SPEED2.EXE` builds, schedules and samples it,
//! and the shape this runtime gives it.
//!
//! **The original.** `0x5BA4B0` makes two one-level A8R8G8B8 cubes: a
//! managed 256 (`0x87088C`), filled once from a front end pack's six faces
//! (`0x5B9910`), and a 128 render target (`0x870858`) with six 128 D16
//! depths. In game (state 6) `0x5CAAD0` redraws the live cube's faces around
//! the car in the order of their views, 16 to 21 ([`DRAW_ORDER`]): each
//! cleared black, the sky drawn with the depth off, the world's scenery when
//! `g_CarEnvironmentMapUpdateData` (`0x870CBC`) is on, and the light glows
//! while `g_LightGlowEnable` is; no car is drawn into it. Which faces a frame
//! redraws is `0x5C3450`'s schedule ([`active_faces`]): one a frame at
//! quality 1, three at 2, all six at 3. Every face looks out of the car's
//! position lifted 0.95 m (`0x61AB50`, [`ORIGIN_OFFSET`]), 90 degrees square
//! from 0.5 to 64 m, and turns with the **main view**: a face's matrix is the
//! view's rotation times the face's own quarter turn ([`FACE_TURNS`]), so the
//! cube's axes are the view's, right, down and forward (`0x5BA9A0`).
//! `0x5BCAD0` binds the live cube in state 6 and the managed one elsewhere.
//!
//! `IDI_CAR_FX`'s vertex shader takes `V` toward `LocalEyePos` ([`local_eye`],
//! the eye pulled to 2.78 m from the car), `d = max(N.V, 0.01)` and
//! `R = 2dN - V`, turns `R` by `WorldView` into the view, and hands it and
//! `d^EnvmapPower` to the pixel shader, which samples the cube along the
//! interpolated `R`, per pixel: `texA x alpha x 4 x cube(R) x (EnvmapMin +
//! EnvmapRange x d^EnvmapPower)`, on the runs whose flags carry `0x100` while
//! the quality is not 0 ([`admitted`]).
//!
//! **Here.** The six faces are one 128 by 768 texture, +X to -Z down it
//! ([`atlas_uv`]) rather than a GXM cube: drawn into as the rearview mirror's
//! target is, a scene a face, and read by the runtime's own program
//! (`shaders/envmap_f.cg`), which picks the face by the major axis as
//! Direct3D does. What a face's camera draws and what the program reads are
//! tested against each other below. The car-light worker works out each
//! vertex's weight and `R` in the car's space (`car_light`); the program
//! turns `R` into the view per draw ([`turn`]), so a turn of the camera is
//! never late. A shop's set reflects the front end's static cube the same
//! way, its faces halved to the same 128.

/// One face's side, texels: the live cube's (`0x7FEE6C`). The front end's
/// 256 faces are halved to it.
pub const FACE_SIZE: u32 = 128;
/// Faces in the atlas, +X, -X, +Y, -Y, +Z, -Z from the top.
pub const FACES: usize = 6;
/// The atlas, faces stacked.
pub const ATLAS_SIZE: [u32; 2] = [FACE_SIZE, FACE_SIZE * FACES as u32];
/// How far into a face the program reads: half a texel in from its edge, so
/// the filter never takes the next face's row.
pub const EDGE: f32 = 0.5 / FACE_SIZE as f32;

/// The faces' near and far planes, metres (`0x7FEE88`, `0x7FEE8C`).
pub const NEAR: f32 = 0.5;
pub const FAR: f32 = 64.0;
/// The faces' field, the u16 angle `0x871B90` starts at (`0x77E2E0`): 90
/// degrees, across and down alike.
pub const FOV_ANGLE: u16 = 0x4000;

/// [`FOV_ANGLE`] in radians.
pub fn fov() -> f32 {
    f32::from(FOV_ANGLE) / 65_536.0 * std::f32::consts::TAU
}

/// What `0x61AB50` adds to the car's position for the cube's centre
/// (`0x803E50..0x803E58`), in the world, z up.
pub const ORIGIN_OFFSET: [f32; 3] = [0.0, 0.0, 0.949_999_988];

/// The view each face is drawn as (`0x5C33D0`, `0x5BA210`): face `i`'s.
pub const VIEW_IDS: [u8; FACES] = [17, 19, 20, 21, 16, 18];
/// The order `0x5CAAD0` draws them in, its views 16 to 21.
pub const DRAW_ORDER: [usize; FACES] = [4, 0, 5, 1, 2, 3];

/// The schedule's period by quality (`0x7FEE90 + 4 x quality`).
pub const PERIODS: [u32; 4] = [0, 6, 4, 1];
/// `0x7FEEA0`'s rows, 24 bytes each, a word a face: row `(quality x 3 - 3)
/// x 2 + counter % period`, as `0x5C396B` reads it, padding rows and all.
pub const SCHEDULE: [[u8; FACES]; 13] = [
    [1, 0, 0, 0, 0, 0],
    [0, 1, 0, 0, 0, 0],
    [0, 0, 1, 0, 0, 0],
    [0, 0, 0, 1, 0, 0],
    [0, 0, 0, 0, 1, 0],
    [0, 0, 0, 0, 0, 1],
    [1, 1, 0, 0, 1, 0],
    [1, 0, 1, 0, 1, 0],
    [1, 0, 0, 1, 1, 0],
    [1, 0, 0, 0, 1, 1],
    [0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0],
    [1, 1, 1, 1, 1, 1],
];
/// The highest quality (`g_CarEnvironmentMapEnable`, `0x870CB8`).
pub const MAX_QUALITY: u8 = 3;

/// Which faces a frame redraws at `quality`, with the frame counter
/// `0x870818` at `counter` (`0x5C3450`). Quality 0 draws none: its caller
/// never schedules.
pub fn active_faces(quality: u8, counter: u32) -> [bool; FACES] {
    if quality == 0 || quality > MAX_QUALITY {
        return [false; FACES];
    }
    let period = PERIODS[usize::from(quality)];
    let row = (usize::from(quality) * 3 - 3) * 2 + (counter % period) as usize;
    SCHEDULE[row].map(|word| word != 0)
}

/// The quality and the scenery's update as the device's caps leave them
/// (`0x5BE690`: `0x8764D0`, `0x8764D4`).
pub fn capped(quality: u8, update_world: u8, quality_cap: u8, world_cap: u8) -> (u8, u8) {
    (quality.min(quality_cap), update_world.min(world_cap))
}

/// Whether a run takes the environment (`0x5BD60A..0x5BD6E8`): its flags
/// carry `0x100` and the quality is not 0; otherwise `EnvmapMin` and
/// `EnvmapRange` go to the shader as zero.
pub fn admitted(flags: u32, quality: u8) -> bool {
    flags & 0x100 != 0 && quality != 0
}

/// Whether a run keeps its diffuse and specular: an admitted run without
/// `0x80` takes the environment alone. No car checked has such a run (the
/// 240SX, the Miata and the RX-8: 4,726 runs with `0x100`, every one with
/// `0x80`), so the runtime does not carry the case further.
pub fn keeps_light(flags: u32, quality: u8) -> bool {
    !admitted(flags, quality) || flags & 0x80 != 0
}

/// Each face's quarter turn from the view, `face = view x turn` on row
/// vectors (`0x5C5008`'s six branches): rows the view's right, down and
/// forward, columns the face's. Read off `n23_pose_spec.json` with the view
/// at identity; the original's own are a few millionths off ±1.
pub const FACE_TURNS: [[[f32; 3]; 3]; FACES] = [
    [[0.0, 0.0, 1.0], [0.0, -1.0, 0.0], [-1.0, 0.0, 0.0]],
    [[0.0, 0.0, -1.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
    [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
];

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalised(v: [f32; 3]) -> Option<[f32; 3]> {
    let length = dot(v, v).sqrt();
    (length > 1e-12 && length.is_finite()).then(|| v.map(|axis| axis / length))
}

/// The main view's axes in the world: the cube's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewAxes {
    pub right: [f32; 3],
    pub down: [f32; 3],
    pub forward: [f32; 3],
}

impl ViewAxes {
    /// From the runtime's camera, whose third axis is up.
    pub fn from_camera(right: [f32; 3], up: [f32; 3], forward: [f32; 3]) -> Self {
        Self {
            right,
            down: up.map(|axis| -axis),
            forward,
        }
    }

    fn axes(&self) -> [[f32; 3]; 3] {
        [self.right, self.down, self.forward]
    }

    /// A world vector in the cube's space.
    pub fn to_cube(&self, world: [f32; 3]) -> [f32; 3] {
        self.axes().map(|axis| dot(world, axis))
    }
}

/// Face `face`'s matrix as `0x5C3450` stores it (row vectors, `out = p x M`,
/// translation in `[12..15]`): the view's rotation `view` (row `i` world
/// axis `i` in the view's three) times the face's turn, then moved so the
/// cube's centre `origin` is at nought.
pub fn face_matrix(view: [[f32; 3]; 3], origin: [f32; 3], face: usize) -> [f32; 16] {
    let turn = &FACE_TURNS[face];
    let mut out = [0.0f32; 16];
    for i in 0..3 {
        for k in 0..3 {
            out[4 * i + k] = (0..3).map(|j| view[i][j] * turn[j][k]).sum();
        }
    }
    for k in 0..3 {
        out[12 + k] = -(0..3).map(|i| origin[i] * out[4 * i + k]).sum::<f32>();
    }
    out[15] = 1.0;
    out
}

/// A face's camera in the runtime's own terms, as `rearview::Camera`:
/// where it is, and its right, up and forward in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceCamera {
    pub eye: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
}

/// Face `face`'s camera at `origin`: the face's axes are its turn's columns
/// over the view's axes, and the picture's rows run down the face's second
/// axis, so the runtime's up is its opposite.
pub fn face_camera(view: &ViewAxes, origin: [f32; 3], face: usize) -> FaceCamera {
    let turn = &FACE_TURNS[face];
    let axes = view.axes();
    let column = |k: usize| -> [f32; 3] {
        std::array::from_fn(|w| (0..3).map(|j| turn[j][k] * axes[j][w]).sum())
    };
    let down = column(1);
    FaceCamera {
        eye: origin,
        right: column(0),
        up: down.map(|axis| -axis),
        forward: column(2),
    }
}

/// The cube's centre for a car at `position` (`0x61AB50`).
pub fn origin(position: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|axis| position[axis] + ORIGIN_OFFSET[axis])
}

/// A face's view and projection, column-major as the runtime's world
/// matrix (`rearview::view_projection`): 90 degrees square, clip `w` the
/// depth along the face, depth -1 at `near` to 1 at `far`.
pub fn view_projection(camera: &FaceCamera, near: f32, far: f32) -> [f32; 16] {
    // 1 / tan(45 degrees).
    let f = 1.0;
    let depth_scale = (far + near) / (far - near);
    let depth_offset = -2.0 * far * near / (far - near);
    let (r, u, w) = (camera.right, camera.up, camera.forward);
    let tr = -dot(camera.eye, r);
    let tu = -dot(camera.eye, u);
    let tw = -dot(camera.eye, w);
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

/// Whether a sphere is in a face's view: past its near plane by no more
/// than its radius, inside [`FAR`], and inside the four sides of the 90
/// degree square.
pub fn sees(camera: &FaceCamera, centre: [f32; 3], radius: f32) -> bool {
    let relative = std::array::from_fn(|axis| centre[axis] - camera.eye[axis]);
    let depth = dot(relative, camera.forward);
    if depth < -radius || depth - radius > FAR {
        return false;
    }
    // A side plane through the eye at 45 degrees: its normal is the axis
    // and the forward over root two.
    let slack = radius * std::f32::consts::SQRT_2;
    let across = dot(relative, camera.right);
    let upward = dot(relative, camera.up);
    across.abs() - depth <= slack && upward.abs() - depth <= slack
}

/// The face a direction in the cube's space falls on, and where on it, `u`
/// across and `v` down, 0 to 1, as Direct3D reads a cube (`+X: -z, -y`;
/// `-X: z, -y`; `+Y: x, z`; `-Y: x, -z`; `+Z: x, -y`; `-Z: -x, -y`); the
/// ties go to x, then y, as the program's own tests run. `None` for nought.
pub fn lookup(c: [f32; 3]) -> Option<(usize, [f32; 2])> {
    let [x, y, z] = c;
    let (ax, ay, az) = (x.abs(), y.abs(), z.abs());
    let (face, s, t, major) = if ax >= ay && ax >= az {
        if x >= 0.0 {
            (0, -z, -y, ax)
        } else {
            (1, z, -y, ax)
        }
    } else if ay >= az {
        if y >= 0.0 {
            (2, x, z, ay)
        } else {
            (3, x, -z, ay)
        }
    } else if z >= 0.0 {
        (4, x, -y, az)
    } else {
        (5, -x, -y, az)
    };
    (major > 1e-12).then(|| (face, [0.5 * (s / major + 1.0), 0.5 * (t / major + 1.0)]))
}

/// Where in the atlas the program reads a direction: its face's square,
/// half a texel in from the face's edges ([`EDGE`]).
pub fn atlas_uv(c: [f32; 3]) -> Option<[f32; 2]> {
    let (face, [u, v]) = lookup(c)?;
    let clamp = |value: f32| value.clamp(EDGE, 1.0 - EDGE);
    Some([clamp(u), (face as f32 + clamp(v)) / FACES as f32])
}

/// `LocalEyePos`'s distances from the car (`0x78D788`, `0x78D78C`): in
/// game the eye is always this far out.
pub const EYE_RADIUS: [f32; 2] = [2.78, 2.78];
/// In the front end (state 3, `0x78D790`, `0x78D794`): 2.78 to 8.
pub const FRONT_END_EYE_RADIUS: [f32; 2] = [2.78, 8.0];

/// `LocalEyePos` (`0x48A6A0`): the camera in the car's space, through the
/// car's matrix transposed (`0x5BB190`, not its inverse; the two agree for
/// the car's own, which has no scale), moved to between the radii and kept
/// in its direction; straight ahead (+X) when the camera is at the car's
/// origin. `world` is column-major as the runtime keeps a model (`out =
/// M p`), which is the original's row-vector layout.
pub fn local_eye(world: &[f32; 16], camera: [f32; 3], front_end: bool) -> [f32; 3] {
    let delta: [f32; 3] = std::array::from_fn(|axis| camera[axis] - world[12 + axis]);
    let local: [f32; 3] =
        std::array::from_fn(|i| (0..3).map(|j| delta[j] * world[4 * i + j]).sum());
    let [low, high] = if front_end {
        FRONT_END_EYE_RADIUS
    } else {
        EYE_RADIUS
    };
    let length = dot(local, local).sqrt();
    let radius = length.clamp(low, high);
    let unit = normalised(local).unwrap_or([1.0, 0.0, 0.0]);
    unit.map(|axis| axis * radius)
}

/// The program's `uTurn` for a part placed by `model` (column-major, its
/// first three columns the part's axes in the world): a vector in the
/// part's space to the cube's, `out = v x uTurn` on row vectors, so element
/// `4k + j` is the part's axis `k`, unit length, along the view's axis `j`.
/// A part's scale (a wheel's) is taken out with the columns' lengths.
pub fn turn(model: &[f32; 16], view: &ViewAxes) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    let axes = view.axes();
    for k in 0..3 {
        let column = [model[4 * k], model[4 * k + 1], model[4 * k + 2]];
        let unit = normalised(column).unwrap_or([0.0; 3]);
        for j in 0..3 {
            out[4 * k + j] = dot(unit, axes[j]);
        }
    }
    out[15] = 1.0;
    out
}

/// A front end cube's six faces stacked as the atlas holds them (the shop's
/// set, `0x87088C`'s content): face `f`'s row `r` is the atlas's row
/// `f x side + r`, RGBA8, opaque. The side, and the bytes; `None` unless the
/// six are square and of one side.
pub fn atlas_rgba(faces: &[crate::car_light::Image; FACES]) -> Option<(u32, Vec<u8>)> {
    let side = faces[0].width;
    if faces
        .iter()
        .any(|face| face.width != side || face.height != side || face.rgb.len() != side * side)
    {
        return None;
    }
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut out = Vec::with_capacity(side * side * FACES * 4);
    for face in faces {
        for texel in &face.rgb {
            out.extend_from_slice(&[byte(texel[0]), byte(texel[1]), byte(texel[2]), 255]);
        }
    }
    Some((side as u32, out))
}

/// The cube's quality as the Developer setting picks it: 0, per vertex
/// (v71's, ours); 1 to 3, the original's.
pub fn quality_of_setting(choice: f32) -> u8 {
    (choice.max(0.0) as u8).min(MAX_QUALITY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(matrix: &[f32; 16], point: [f32; 3]) -> [f32; 4] {
        std::array::from_fn(|row| {
            matrix[row] * point[0]
                + matrix[4 + row] * point[1]
                + matrix[8 + row] * point[2]
                + matrix[12 + row]
        })
    }

    /// The draw order is the views' 16 to 21.
    #[test]
    fn the_faces_draw_in_their_views_order() {
        let mut by_view: Vec<(u8, usize)> = VIEW_IDS
            .iter()
            .enumerate()
            .map(|(face, &view)| (view, face))
            .collect();
        by_view.sort_unstable();
        let order: Vec<usize> = by_view.into_iter().map(|(_, face)| face).collect();
        assert_eq!(order, DRAW_ORDER.to_vec());
    }

    /// What a face's camera draws at a texel is what the program reads
    /// there: a direction's face and texel by [`lookup`] are where that
    /// face's camera projects it, under a view turned anyhow; and a face
    /// with the original's own matrix sees the same picture.
    #[test]
    fn a_face_draws_where_the_program_reads() {
        let forward = normalised([0.3, 0.8, -0.2]).unwrap();
        let up_guess = [0.0, 0.0, 1.0];
        let right = normalised([
            forward[1] * up_guess[2] - forward[2] * up_guess[1],
            forward[2] * up_guess[0] - forward[0] * up_guess[2],
            forward[0] * up_guess[1] - forward[1] * up_guess[0],
        ])
        .unwrap();
        let up = [
            right[1] * forward[2] - right[2] * forward[1],
            right[2] * forward[0] - right[0] * forward[2],
            right[0] * forward[1] - right[1] * forward[0],
        ];
        let view = ViewAxes::from_camera(right, up, forward);
        let origin = [100.0, -40.0, 2.0];
        let directions = [
            [1.0, 0.2, -0.3],
            [-1.0, -0.4, 0.1],
            [0.3, 1.0, 0.6],
            [-0.2, -1.0, 0.45],
            [0.5, -0.5, 1.0],
            [-0.7, 0.1, -1.0],
            [0.9, 0.95, -0.2],
        ];
        for c in directions {
            let (face, [u, v]) = lookup(c).unwrap();
            // The direction in the world, and a point along it.
            let world: [f32; 3] = std::array::from_fn(|w| {
                c[0] * view.right[w] + c[1] * view.down[w] + c[2] * view.forward[w]
            });
            let point = std::array::from_fn(|w| origin[w] + 10.0 * world[w]);
            let camera = face_camera(&view, origin, face);
            let clip = project(&view_projection(&camera, NEAR, FAR), point);
            assert!(clip[3] > 0.0, "{c:?} ahead of face {face}");
            // The target's row 0 is clip y +1, as the mirror's.
            let (pu, pv) = (
                0.5 * (clip[0] / clip[3] + 1.0),
                0.5 * (1.0 - clip[1] / clip[3]),
            );
            assert!(
                (pu - u).abs() < 1e-5 && (pv - v).abs() < 1e-5,
                "{c:?} face {face}: {pu},{pv} vs {u},{v}"
            );
            // The original's own matrix for the face puts it at the same
            // place: x over z across, y over z down.
            let rows = [view.right, view.down, view.forward];
            let main: [[f32; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| rows[j][i]));
            let m = face_matrix(main, origin, face);
            let f: [f32; 3] = std::array::from_fn(|k| {
                (0..3).map(|i| point[i] * m[4 * i + k]).sum::<f32>() + m[12 + k]
            });
            assert!((0.5 * (f[0] / f[2] + 1.0) - u).abs() < 1e-4);
            assert!((0.5 * (f[1] / f[2] + 1.0) - v).abs() < 1e-4);
            // And the atlas reads it inside the face's own square.
            let [au, av] = atlas_uv(c).unwrap();
            assert!((au - u.clamp(EDGE, 1.0 - EDGE)).abs() < 1e-6);
            assert!(av >= face as f32 / 6.0 && av <= (face + 1) as f32 / 6.0);
        }
        assert_eq!(lookup([0.0; 3]), None);
    }

    /// `shaders/envmap_f.cg`'s arithmetic, without its branches, as the
    /// program runs it.
    fn program_uv(r: [f32; 3]) -> [f32; 2] {
        let step = |edge: f32, x: f32| if x >= edge { 1.0f32 } else { 0.0 };
        let a = r.map(f32::abs);
        let sgn = r.map(|axis| step(0.0, axis) * 2.0 - 1.0);
        let isx = step(a[1], a[0]) * step(a[2], a[0]);
        let isy = (1.0 - isx) * step(a[2], a[1]);
        let isz = 1.0 - isx - isy;
        let major = isx * a[0] + isy * a[1] + isz * a[2];
        let s = isx * (-sgn[0] * r[2]) + isy * r[0] + isz * (sgn[2] * r[0]);
        let t = isx * -r[1] + isy * (sgn[1] * r[2]) + isz * -r[1];
        let which =
            isx * (0.5 - 0.5 * sgn[0]) + isy * (2.5 - 0.5 * sgn[1]) + isz * (4.5 - 0.5 * sgn[2]);
        let clamp = |value: f32| value.clamp(0.003_906_25, 0.996_093_75);
        let u = clamp(s / major.max(0.000_001) * 0.5 + 0.5);
        let v = clamp(t / major.max(0.000_001) * 0.5 + 0.5);
        [u, (which + v) / 6.0]
    }

    /// The program reads every direction where [`atlas_uv`] says, the ties
    /// between axes and the zero components included.
    #[test]
    fn the_program_picks_the_faces_as_the_lookup() {
        let mut directions = vec![
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [0.0, -1.0, 1.0],
            [0.0, 0.0, -1.0],
            [-0.5, 0.0, 0.0],
            [0.3, -0.3, 0.1],
        ];
        // A spread over the sphere.
        for i in 0..200 {
            let z = 1.0 - 2.0 * (i as f32 + 0.5) / 200.0;
            let around = i as f32 * 2.399_963;
            let ring = (1.0 - z * z).sqrt();
            directions.push([ring * around.cos(), ring * around.sin(), z]);
        }
        for c in directions {
            let want = atlas_uv(c).unwrap();
            let got = program_uv(c);
            assert!(
                (want[0] - got[0]).abs() < 1e-6 && (want[1] - got[1]).abs() < 1e-6,
                "{c:?} {want:?} {got:?}"
            );
        }
    }

    /// The atlas stacks the faces in order, each face's rows whole.
    #[test]
    fn the_atlas_stacks_the_faces() {
        let faces: [crate::car_light::Image; FACES] =
            std::array::from_fn(|face| crate::car_light::Image {
                width: 2,
                height: 2,
                rgb: vec![[face as f32 / 5.0, 0.0, 1.0]; 4],
            });
        let (side, rgba) = atlas_rgba(&faces).unwrap();
        assert_eq!(side, 2);
        assert_eq!(rgba.len(), 2 * 12 * 4);
        // Face 5 starts at row 10.
        assert_eq!(&rgba[10 * 2 * 4..10 * 2 * 4 + 4], &[255, 0, 255, 255]);
        assert_eq!(&rgba[0..4], &[0, 0, 255, 255]);
        let mut uneven = faces.clone();
        uneven[3].width = 1;
        assert!(atlas_rgba(&uneven).is_none());
    }

    /// A face sees what is in its square and short of 64 m.
    #[test]
    fn a_face_culls_to_its_square() {
        let view = ViewAxes::from_camera([0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        // +Z is the view's forward: world +x.
        let camera = face_camera(&view, [0.0; 3], 4);
        assert_eq!(camera.forward, [1.0, 0.0, 0.0]);
        assert!(sees(&camera, [30.0, 0.0, 0.0], 5.0));
        assert!(sees(&camera, [30.0, 29.0, 0.0], 1.0), "inside 45 degrees");
        assert!(!sees(&camera, [30.0, 40.0, 0.0], 1.0), "outside the side");
        assert!(!sees(&camera, [-30.0, 0.0, 0.0], 5.0), "behind");
        assert!(!sees(&camera, [90.0, 0.0, 0.0], 5.0), "past 64 m");
        assert!(sees(&camera, [0.0, 0.0, 0.0], 2.0), "around the eye");
        // Straight up in the world is the view's -down: face -Y, its up the
        // view's -forward.
        let up = face_camera(&view, [0.0; 3], 3);
        assert_eq!(up.forward, [0.0, 0.0, 1.0]);
        assert!(sees(&up, [0.0, 0.0, 20.0], 1.0));
    }

    /// The program's source names what the bridge looks up and reads the
    /// faces as [`lookup`] and [`atlas_uv`] do.
    #[test]
    fn the_program_names_the_bridges_parameters() {
        let vertex = include_str!("../shaders/envmap_v.cg");
        let fragment = include_str!("../shaders/envmap_f.cg");
        // The device's compiler reserves `major` (runs 0175 to 0199: "expected
        // an identifier but found keyword 'major'", the program absent).
        for source in [vertex, fragment] {
            let code = source
                .lines()
                .map(|line| line.split("//").next().unwrap_or(""));
            let words =
                code.flat_map(|line| line.split(|c: char| !c.is_alphanumeric() && c != '_'));
            assert!(
                !words.into_iter().any(|word| word == "major"),
                "a reserved word"
            );
        }
        for name in ["aPosition", "aWeight", "aReflect", "wvp", "uTurn", "uBias"] {
            assert!(vertex.contains(name), "{name}");
        }
        for name in [
            "uScale",
            "atlas",
            "TEXUNIT0",
            "0.00390625f",
            "0.99609375f",
            "6.0f",
        ] {
            assert!(fragment.contains(name), "{name}");
        }
        assert_eq!(EDGE, 0.003_906_25);
        assert_eq!(1.0 - EDGE, 0.996_093_75);
    }
}
