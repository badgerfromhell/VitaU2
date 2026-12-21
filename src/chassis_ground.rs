//! The car's body against the ground: what holds a car that no wheel holds,
//! on its side, on its roof or pitched over a crest.
//!
//! Eighteen points of the body's box, three along it, three across and its
//! floor and roof, are tested against the drive surfaces under them; a point
//! that has gone into a surface while moving into it takes an impulse that
//! stops that motion, shared between the body's rise and its pitch and roll
//! by their inertias, and the body is lifted out.
//!
//! **The levers** are how a point's height moves with the pitch and the roll,
//! the partial derivatives of [`place_car_point`]'s height. Until 2026-09-28
//! they were the point's own forward and left offsets, which they are only
//! with the car level: upside down the roll's lever changes sign, so an
//! impulse at a roof point spun the car further over rather than holding it.
//! Found looking into run 0056's Lancer Evo (item 79), which rolled
//! onto its roof in record 114 and fell to the depth limit; that fall was the
//! open planter it had dropped into (`region_cook::step_is_passable`), not
//! these levers.

use crate::region_geometry::{self, DriveSurfaceGrid, PhysicsTri};
use crate::surface_height;
use crate::vita_vehicle::{VehicleConfig, VehicleState};

/// How far above and below a reference height a surface counts as the one
/// under it.
pub const SUSPENSION_TRAVEL_UP: f32 = 1.15;
pub const SUSPENSION_TRAVEL_DOWN: f32 = 2.60;

/// A car-local point (forward, left, up) in the world, the car at `position`
/// with its heading, pitch and roll: pitched in its forward and up plane,
/// then rolled about its forward axis, then turned.
pub fn place_car_point(
    point: [f32; 3],
    position: [f32; 3],
    heading: f32,
    pitch: f32,
    roll: f32,
) -> [f32; 3] {
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let (sin_roll, cos_roll) = roll.sin_cos();
    let (sin_heading, cos_heading) = heading.sin_cos();

    let pitched_x = cos_pitch * point[0] - sin_pitch * point[2];
    let pitched_z = sin_pitch * point[0] + cos_pitch * point[2];
    let rolled_y = cos_roll * point[1] - sin_roll * pitched_z;
    let rolled_z = sin_roll * point[1] + cos_roll * pitched_z;

    [
        position[0] + cos_heading * pitched_x - sin_heading * rolled_y,
        position[1] + sin_heading * pitched_x + cos_heading * rolled_y,
        position[2] + rolled_z,
    ]
}

/// A car set down on the ground under its four wheels (N26 b,
/// `n26_slope_handover_spec.json`: the way back's placement queries the
/// four wheels' points from the requested pose, yaw only, and only four hits
/// replace its height and basis): the plane through the four heights,
/// least squares over the wheels' `[forward, left]` offsets, as the height
/// at the origin, the pitch (nose up positive) and the roll (left up
/// positive) of [`place_car_point`]. `None` unless all four hit. Until this
/// a reset stood the car level at one point, and on record 32's slope its
/// uphill bumper sat in the hill (run 0144: "bumped onto its front bumper
/// again and again").
pub fn pose_on_ground(wheels: [[f32; 2]; 4], heights: [Option<f32>; 4]) -> Option<(f32, f32, f32)> {
    let heights: [f32; 4] = [heights[0]?, heights[1]?, heights[2]?, heights[3]?];
    // Least squares for h = a + b x + c y over the four points.
    let n = 4.0f64;
    let (mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut sh, mut sxh, mut syh) = (0.0, 0.0, 0.0);
    for (w, &h) in wheels.iter().zip(&heights) {
        let (x, y, h) = (f64::from(w[0]), f64::from(w[1]), f64::from(h));
        sx += x;
        sy += y;
        sxx += x * x;
        syy += y * y;
        sxy += x * y;
        sh += h;
        sxh += x * h;
        syh += y * h;
    }
    // The normal equations, solved by Cramer's rule.
    let m = [[n, sx, sy], [sx, sxx, sxy], [sy, sxy, syy]];
    let r = [sh, sxh, syh];
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(m);
    if d.abs() < 1e-9 {
        return None;
    }
    let column = |k: usize| {
        let mut c = m;
        for row in 0..3 {
            c[row][k] = r[row];
        }
        det(c) / d
    };
    let (a, b, c) = (column(0), column(1), column(2));
    // `place_car_point`: z rises by sin(roll) y + cos(roll) sin(pitch) x.
    let roll = c.atan();
    let pitch = (b / roll.cos().max(1e-6)).atan();
    Some((a as f32, pitch as f32, roll as f32))
}

/// How a car-local point's height moves with the pitch and with the roll,
/// `dz/dpitch` and `dz/droll` of [`place_car_point`]: its vertical speed is
/// `vertical_speed + pitch_rate * a + roll_rate * b`, and an upward impulse
/// `j` at it turns the pitch by `j * a / I_pitch` and the roll by
/// `j * b / I_roll`. Level, they are the point's forward and left offsets.
pub fn vertical_levers(point: [f32; 3], pitch: f32, roll: f32) -> (f32, f32) {
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let (sin_roll, cos_roll) = roll.sin_cos();
    let pitched_z = sin_pitch * point[0] + cos_pitch * point[2];
    let by_pitch = cos_roll * (cos_pitch * point[0] - sin_pitch * point[2]);
    let by_roll = cos_roll * point[1] - sin_roll * pitched_z;
    (by_pitch, by_roll)
}

/// The height of the drive surface at `position` nearest `reference_height`,
/// within [`SUSPENSION_TRAVEL_UP`] above and [`SUSPENSION_TRAVEL_DOWN`] below.
pub fn surface_height_near(
    triangles: &[PhysicsTri],
    grid: &DriveSurfaceGrid,
    position: [f32; 2],
    reference_height: f32,
) -> Option<f32> {
    let cell = region_geometry::fine_cell(position);

    let local = grid.cells.get(&cell).map(Vec::as_slice).unwrap_or(&[]);
    let coarse_cell = region_geometry::coarse_cell(position);
    let coarse = grid
        .coarse_cells
        .get(&coarse_cell)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    local
        .iter()
        .chain(coarse.iter())
        .chain(grid.global_triangles.iter())
        .filter_map(|index| surface_height::triangle_height_at_xy(&triangles[*index].p, position))
        .filter(|height| {
            *height <= reference_height + SUSPENSION_TRAVEL_UP
                && *height >= reference_height - SUSPENSION_TRAVEL_DOWN
        })
        .min_by(|a, b| {
            (a - reference_height)
                .abs()
                .total_cmp(&(b - reference_height).abs())
        })
}

/// The height of the drive surface at `position` nearest `reference_height`,
/// however far: where a place's own height cannot be trusted. Region G's
/// test tracks put their grids tens of metres off their roads (4705's pole
/// at -15.0 over a road at 45.0, 4708's at 0 over 42.4), and the original
/// drops its car on the ground there (item 80).
pub fn surface_height_any(
    triangles: &[PhysicsTri],
    grid: &DriveSurfaceGrid,
    position: [f32; 2],
    reference_height: f32,
) -> Option<f32> {
    let local = grid
        .cells
        .get(&region_geometry::fine_cell(position))
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let coarse = grid
        .coarse_cells
        .get(&region_geometry::coarse_cell(position))
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    local
        .iter()
        .chain(coarse.iter())
        .chain(grid.global_triangles.iter())
        .filter_map(|index| surface_height::triangle_height_at_xy(&triangles[*index].p, position))
        .min_by(|a, b| {
            (a - reference_height)
                .abs()
                .total_cmp(&(b - reference_height).abs())
        })
}

/// The height of the original's ground ([`region_geometry::is_original_ground`])
/// at `position` nearest `reference_height`, however far, over every
/// triangle: a spawn's last resort when the drawn world has no drive surface
/// there. The boot's drive grid is the drawn world's until the settings
/// choose Original ground, and the dyno's room (Region G's record 6, its
/// `ForwardStartLine` at -1682.3 -1957.1) has the original's floor at 43.25
/// and no drawn one (runs 0301 and 0303). The original drops its car on its
/// collision.
pub fn original_height_any(
    triangles: &[PhysicsTri],
    position: [f32; 2],
    reference_height: f32,
) -> Option<f32> {
    triangles
        .iter()
        .filter(|triangle| region_geometry::is_original_ground(triangle))
        .filter_map(|triangle| surface_height::triangle_height_at_xy(&triangle.p, position))
        .min_by(|a, b| {
            (a - reference_height)
                .abs()
                .total_cmp(&(b - reference_height).abs())
        })
}

/// The body against the drive surfaces, when fewer than two wheels hold the
/// car or it is pitched or rolled past 0.35 rad: returns how many of its
/// points touched.
pub fn resolve_chassis_ground_contact(
    triangles: &[PhysicsTri],
    drive_surface_grid: &DriveSurfaceGrid,
    position: [f32; 2],
    previous_position: [f32; 2],
    previous_pose: [f32; 4],
    vehicle: &mut VehicleState,
    config: &VehicleConfig,
    ground_offset: f32,
    body_bounds: ([f32; 3], [f32; 3]),
) -> usize {
    if vehicle.wheel_contacts() >= 2 && vehicle.pitch.abs() < 0.35 && vehicle.roll.abs() < 0.35 {
        return 0;
    }
    let half_length = config.body[0] * 0.46;
    let half_width = config.body[1] * 0.48;
    let low = body_bounds.0[2];
    let high = body_bounds.1[2];
    let car_position = [position[0], position[1], vehicle.z + ground_offset];
    let previous_car_position = [
        previous_position[0],
        previous_position[1],
        previous_pose[0] + ground_offset,
    ];
    // Each point: where it is, its levers and where it was a step ago.
    let mut points = Vec::<([f32; 3], (f32, f32), f32)>::with_capacity(18);
    for forward in [-half_length, 0.0, half_length] {
        for left in [-half_width, 0.0, half_width] {
            for vertical in [low, high] {
                let local = [forward, left, vertical];
                points.push((
                    place_car_point(
                        local,
                        car_position,
                        vehicle.heading,
                        vehicle.pitch,
                        vehicle.roll,
                    ),
                    vertical_levers(local, vehicle.pitch, vehicle.roll),
                    place_car_point(
                        local,
                        previous_car_position,
                        previous_pose[1],
                        previous_pose[2],
                        previous_pose[3],
                    )[2],
                ));
            }
        }
    }
    let lowest = points
        .iter()
        .map(|(point, _, _)| point[2])
        .fold(f32::INFINITY, f32::min);
    let point_velocity = |vehicle: &VehicleState, (by_pitch, by_roll): (f32, f32)| {
        vehicle.vertical_speed + vehicle.pitch_rate * by_pitch + vehicle.roll_rate * by_roll
    };
    let mut contacts = Vec::<(f32, (f32, f32), bool)>::with_capacity(6);
    for (point, levers, previous_point_z) in points {
        if point[2] > lowest + 0.32 {
            continue;
        }
        if point_velocity(vehicle, levers) > 0.30 {
            continue;
        }
        let Some(height) = surface_height_near(
            triangles,
            drive_surface_grid,
            [point[0], point[1]],
            previous_point_z.max(point[2]) + 0.12,
        ) else {
            continue;
        };
        let penetration = height - point[2];
        let swept_crossing = previous_point_z >= height - 0.03 && point[2] < height;
        if penetration > 0.0 && (penetration <= 0.32 || swept_crossing) {
            contacts.push((penetration, levers, swept_crossing));
        }
    }
    if contacts.is_empty() {
        return 0;
    }
    contacts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let deepest = contacts[0].0;
    let mass = config.mass.max(1.0);
    let pitch_inertia = mass * (config.body[0].powi(2) + config.body[2].powi(2)) / 12.0;
    let roll_inertia = mass * (config.body[1].powi(2) + config.body[2].powi(2)) / 12.0;
    for (_, levers, _) in contacts
        .iter()
        .copied()
        .filter(|contact| contact.0 >= deepest - 0.035)
        .take(4)
    {
        let velocity = point_velocity(vehicle, levers);
        if velocity >= 0.0 {
            continue;
        }
        let (by_pitch, by_roll) = levers;
        let inverse_mass =
            1.0 / mass + by_pitch * by_pitch / pitch_inertia + by_roll * by_roll / roll_inertia;
        let impulse = -velocity / inverse_mass.max(0.000_000_1);
        vehicle.vertical_speed += impulse / mass;
        vehicle.pitch_rate =
            (vehicle.pitch_rate + impulse * by_pitch / pitch_inertia).clamp(-3.0, 3.0);
        vehicle.roll_rate = (vehicle.roll_rate + impulse * by_roll / roll_inertia).clamp(-3.0, 3.0);
    }
    let swept_crossing = contacts.iter().any(|contact| contact.2);
    vehicle.z += if swept_crossing {
        deepest + 0.002
    } else {
        (deepest - 0.01).max(0.0).mul_add(0.24, 0.001).min(0.025)
    };
    vehicle.grounded = true;
    vehicle.in_contact = true;
    vehicle.air_time = 0.0;
    contacts.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a slope of 10% nose up and 5% to the left, the four wheels give
    /// the plane back; a miss gives nothing.
    #[test]
    fn a_car_sets_down_on_its_four_wheels() {
        let wheels = [[1.3, 0.75], [1.3, -0.75], [-1.2, -0.75], [-1.2, 0.75]];
        let heights = wheels.map(|[x, y]| Some(20.0 + 0.1 * x + 0.05 * y));
        let (z, pitch, roll) = pose_on_ground(wheels, heights).expect("four hits");
        assert!((z - 20.0).abs() < 1e-4, "{z}");
        assert!((roll - 0.05f32.atan()).abs() < 1e-4, "{roll}");
        // The wheels' contact points lie on the ground again.
        for [x, y] in wheels {
            let p = place_car_point([x, y, 0.0], [0.0, 0.0, z], 0.0, pitch, roll);
            let ground = 20.0 + 0.1 * p[0] + 0.05 * p[1];
            assert!((p[2] - ground).abs() < 0.01, "{p:?} {ground}");
        }
        let mut missed = heights;
        missed[2] = None;
        assert_eq!(pose_on_ground(wheels, missed), None);
    }

    fn road(z: f32) -> Vec<PhysicsTri> {
        let corner = |x: f32, y: f32| [x, y, z];
        [
            [
                corner(-20.0, -20.0),
                corner(20.0, -20.0),
                corner(20.0, 20.0),
            ],
            [
                corner(-20.0, -20.0),
                corner(20.0, 20.0),
                corner(-20.0, 20.0),
            ],
        ]
        .into_iter()
        .map(|p| PhysicsTri {
            p,
            drive_surface: true,
            drive_surface_priority: 3,
            ..PhysicsTri::inert()
        })
        .collect()
    }

    /// The two grounds a car stands on: the drawn road with its drive grid,
    /// as host tests start, and the same road as the original's collision
    /// polygons (flags `0x1101`, not drawn) with the grid the runtime builds
    /// over the original's ground (`set_original_ground(true)` at boot).
    fn both_grounds(z: f32) -> [(&'static str, Vec<PhysicsTri>, DriveSurfaceGrid); 2] {
        let drawn = road(z);
        let drawn_grid = region_geometry::build_drive_surface_grid(&drawn);
        let original: Vec<PhysicsTri> = road(z)
            .into_iter()
            .map(|triangle| PhysicsTri {
                drive_surface: false,
                drive_surface_priority: 0,
                original_collision: true,
                collision_flags: 0x1101,
                ..triangle
            })
            .collect();
        let original_grid = region_geometry::build_original_ground_grid(&original);
        [
            ("drawn", drawn, drawn_grid),
            ("original", original, original_grid),
        ]
    }

    /// Runs 0301 and 0303: the dyno's room has the original's floor and no
    /// drawn drive surface; the spawn finds the floor nearest its marker and
    /// skips walls, skirts and the drawn world's faces.
    #[test]
    fn a_spawn_without_a_drawn_road_stands_on_the_originals_ground() {
        let original = |z: f32, flags: u16| {
            road(z).into_iter().map(move |triangle| PhysicsTri {
                drive_surface: false,
                drive_surface_priority: 0,
                original_collision: true,
                collision_flags: flags,
                ..triangle
            })
        };
        let mut triangles = Vec::new();
        triangles.extend(original(42.66, 0x5101));
        triangles.extend(original(43.25, 0x1101));
        // A skirt (`0x0800`) nearer the marker is not ground.
        triangles.extend(original(43.30, 0x0800));
        // A drawn face is the drawn search's, not this one's.
        triangles.extend(road(43.20));
        let height = original_height_any(&triangles, [1.0, 1.0], 43.2).expect("the floor");
        assert!((height - 43.25).abs() < 1e-4, "{height}");
        assert_eq!(original_height_any(&triangles, [60.0, 0.0], 43.2), None);
    }

    /// Level, the levers are the point's forward and left offsets, as the
    /// solver had them; at any pose they are the slopes of the placed height.
    #[test]
    fn the_levers_are_the_slopes_of_the_height() {
        let point = [1.9, -0.8, 1.1];
        let (by_pitch, by_roll) = vertical_levers(point, 0.0, 0.0);
        assert!((by_pitch - 1.9).abs() < 1e-6 && (by_roll + 0.8).abs() < 1e-6);
        let height = |pitch: f32, roll: f32| {
            place_car_point(point, [3.0, -4.0, 10.0], 0.7, pitch, roll)[2] as f64
        };
        for (pitch, roll) in [(0.3, -0.2), (-1.1, 2.4), (0.2, 3.1), (1.4, -1.6)] {
            let (by_pitch, by_roll) = vertical_levers(point, pitch, roll);
            let step = 1e-3;
            let slope_pitch = (height(pitch + step, roll) - height(pitch - step, roll)) / 2e-3;
            let slope_roll = (height(pitch, roll + step) - height(pitch, roll - step)) / 2e-3;
            assert!(
                (by_pitch as f64 - slope_pitch).abs() < 5e-3
                    && (by_roll as f64 - slope_roll).abs() < 5e-3,
                "({pitch}, {roll}): {by_pitch} {by_roll} against {slope_pitch} {slope_roll}"
            );
        }
    }

    /// A place 60 m under its road finds it with no window, and not within
    /// the suspension's.
    #[test]
    fn a_pole_far_off_its_road_finds_it() {
        let triangles = road(45.0);
        let grid = region_geometry::build_drive_surface_grid(&triangles);
        assert_eq!(
            surface_height_near(&triangles, &grid, [1.0, 2.0], -15.0),
            None
        );
        let found = surface_height_any(&triangles, &grid, [1.0, 2.0], -15.0);
        assert!(found.is_some_and(|height| (height - 45.0).abs() < 1e-4));
        assert_eq!(
            surface_height_any(&triangles, &grid, [100.0, 2.0], 45.0),
            None
        );
    }

    /// Upside down, a roof falling onto the road meets it: the body stops
    /// falling and stays above the road rather than passing through, which is
    /// what run 0056's Evo did in record 114.
    #[test]
    fn a_car_on_its_roof_rests_on_the_road() {
        for (ground, triangles, grid) in both_grounds(0.0) {
            a_car_on_its_roof_rests_on_the_road_on(ground, &triangles, &grid);
        }
    }

    fn a_car_on_its_roof_rests_on_the_road_on(
        ground: &str,
        triangles: &[PhysicsTri],
        grid: &DriveSurfaceGrid,
    ) {
        let config = crate::vita_vehicle::tests::config();
        let bounds = ([-2.2, -0.85, 0.0], [2.2, 0.85, 1.29]);
        for roll in [std::f32::consts::PI - 0.1, std::f32::consts::PI, -2.9] {
            // The ride height's origin 0.3 m over the body's floor; the roof
            // starts 0.2 m above the road.
            let mut vehicle = VehicleState::at(1.29 + 0.2 - 0.3, 0.4, 800.0);
            vehicle.roll = roll;
            vehicle.pitch = 0.05;
            vehicle.roll_rate = 0.4;
            let dt = 1.0 / 60.0;
            let mut lowest = f32::INFINITY;
            for _ in 0..240 {
                let pose = [vehicle.z, vehicle.heading, vehicle.pitch, vehicle.roll];
                vehicle.vertical_speed -= 9.81 * dt;
                vehicle.z += vehicle.vertical_speed * dt;
                vehicle.pitch += vehicle.pitch_rate * dt;
                vehicle.roll += vehicle.roll_rate * dt;
                resolve_chassis_ground_contact(
                    triangles,
                    grid,
                    [0.0, 0.0],
                    [0.0, 0.0],
                    pose,
                    &mut vehicle,
                    &config,
                    0.3,
                    bounds,
                );
                for forward in [-2.0, 0.0, 2.0] {
                    for left in [-0.8, 0.0, 0.8] {
                        for up in [0.0, 1.29] {
                            let placed = place_car_point(
                                [forward, left, up],
                                [0.0, 0.0, vehicle.z + 0.3],
                                vehicle.heading,
                                vehicle.pitch,
                                vehicle.roll,
                            );
                            lowest = lowest.min(placed[2]);
                        }
                    }
                }
            }
            assert!(
                lowest > -0.35,
                "{ground}, roll {roll}: a body point reached {lowest}"
            );
            assert!(
                vehicle.vertical_speed.abs() < 1.0,
                "{ground}, roll {roll}: still falling at {}",
                vehicle.vertical_speed
            );
        }
    }

    /// A car rolling over onto its side and roof at speed, as run 0056's Evo
    /// did: each landing point stops, and no point passes through the road.
    /// This holds with the level levers too: on flat ground the lift catches
    /// what the levers misjudge. The Evo went through because it had rolled
    /// into a planter the cook left open (`region_cook::step_is_passable`).
    #[test]
    fn a_car_rolling_over_stays_on_the_road() {
        for (ground, triangles, grid) in both_grounds(0.0) {
            a_car_rolling_over_stays_on_the_road_on(ground, &triangles, &grid);
        }
    }

    fn a_car_rolling_over_stays_on_the_road_on(
        ground: &str,
        triangles: &[PhysicsTri],
        grid: &DriveSurfaceGrid,
    ) {
        let config = crate::vita_vehicle::tests::config();
        let bounds = ([-2.2, -0.85, 0.0], [2.2, 0.85, 1.29]);
        let body_points = |vehicle: &VehicleState| {
            let mut lowest = f32::INFINITY;
            for forward in [-2.0, 0.0, 2.0] {
                for left in [-0.8, 0.0, 0.8] {
                    for up in [0.0, 1.29] {
                        let placed = place_car_point(
                            [forward, left, up],
                            [0.0, 0.0, vehicle.z + 0.3],
                            vehicle.heading,
                            vehicle.pitch,
                            vehicle.roll,
                        );
                        lowest = lowest.min(placed[2]);
                    }
                }
            }
            lowest
        };
        for (roll, roll_rate) in [
            (1.2, 2.5),
            (-1.2, -2.5),
            (1.6, 3.0),
            (2.2, 2.0),
            (-2.0, -3.0),
        ] {
            let mut vehicle = VehicleState::at(0.0, 0.4, 800.0);
            vehicle.roll = roll;
            vehicle.roll_rate = roll_rate;
            vehicle.pitch = 0.1;
            vehicle.vertical_speed = -1.0;
            // The lowest body point 5 cm over the road.
            vehicle.z += 0.05 - body_points(&vehicle);
            let dt = 1.0 / 60.0;
            let mut lowest = f32::INFINITY;
            for _ in 0..240 {
                let pose = [vehicle.z, vehicle.heading, vehicle.pitch, vehicle.roll];
                vehicle.vertical_speed -= 9.81 * dt;
                vehicle.z += vehicle.vertical_speed * dt;
                vehicle.pitch += vehicle.pitch_rate * dt;
                vehicle.roll += vehicle.roll_rate * dt;
                resolve_chassis_ground_contact(
                    triangles,
                    grid,
                    [0.0, 0.0],
                    [0.0, 0.0],
                    pose,
                    &mut vehicle,
                    &config,
                    0.3,
                    bounds,
                );
                lowest = lowest.min(body_points(&vehicle));
            }
            assert!(
                lowest > -0.35,
                "{ground}, roll {roll} at {roll_rate}: a body point reached {lowest}"
            );
            assert!(
                vehicle.z > -1.0,
                "{ground}, roll {roll} at {roll_rate}: fell to {}",
                vehicle.z
            );
        }
    }
}
