//! The player's car against the world, step by step, as `main.rs` runs it
//! (moved out of `main.rs` so the host sweep, `player_sweep`, drives the
//! same code the device does): the car's handling out of its record
//! ([`car_vehicle_config`]), each wheel's ground on the original's
//! collision ([`original_wheel_heights`], `0x59D250` asking `0x5E72E0`) and
//! surface ([`wheel_surfaces`]), and the body's circles against the walls
//! ([`resolve_chassis_collision`], ours: the original's chassis contact for
//! the player is Off by the Author's word, item 123).

use crate::chassis_ground::{place_car_point, surface_height_near};
use crate::region_geometry::{self, CollisionGrid, DriveSurfaceGrid, PhysicsTri};
use crate::vecmath::closest_point_on_segment;
use crate::{
    car_aero, car_driveline, car_surface, car_suspension, car_tyre, car_upgrades,
    drivable_sections, original_ground, player_car, surface_height, test_track, vita_vehicle,
    wall_contact,
};

/// Per-frame accounting for the wheel support query.
///
/// The v25 hardware log could not explain its own failures: during contact
/// loss it reported 103,879 candidate tests but attributed only 367
/// rejections, because three of the five rejection paths in
/// `consider_wheel_triangle` were uncounted. Most of the remainder are
/// ordinary broad-phase misses where the wheel is outside the triangle's XY
/// footprint, but nothing in the log could distinguish that from a real
/// rejection.
///
/// `footprint_hits` separates the broad phase from the decision, and `viable`
/// records how many candidates survived every filter. `viable == 0` at a
/// contact loss means no supporting surface existed under the wheel, which is
/// a different defect from choosing the wrong one.
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelQueryStats {
    pub candidate_tests: usize,
    pub footprint_hits: usize,
    pub previous_fast_hits: usize,
    pub expanded_searches: usize,
    pub rejected_above: usize,
    pub rejected_below: usize,
    pub rejected_normal: usize,
    pub rejected_continuity: usize,
    pub reachable_handoffs: usize,
    pub viable: usize,
    /// Wheels put on the highest surface they reach over continuity's
    /// choice (item 44).
    pub top_surface: usize,
}

pub fn drive_edge_is_open(
    triangle: &PhysicsTri,
    triangles: &[PhysicsTri],
    drive_grid: &DriveSurfaceGrid,
    contact: [f32; 2],
    edge: [f32; 2],
    from: [f32; 2],
    movement: [f32; 2],
    support_height: f32,
    grounded: bool,
) -> bool {
    if !grounded || !triangle.body_ledge_departure {
        return false;
    }
    let edge_length = edge[0].hypot(edge[1]);
    if edge_length <= 0.0001 {
        return false;
    }
    let normal = [-edge[1] / edge_length, edge[0] / edge_length];
    let from_side = (from[0] - contact[0]) * normal[0] + (from[1] - contact[1]) * normal[1];
    let toward = movement[0] * normal[0] + movement[1] * normal[1];
    if from_side.abs() < 0.04 || from_side * toward >= 0.0 {
        return false;
    }
    let side = from_side.signum();
    let near = 0.58;
    let inside_point = [
        contact[0] + normal[0] * near * side,
        contact[1] + normal[1] * near * side,
    ];
    let Some(inside) = surface_height_near(triangles, drive_grid, inside_point, support_height)
    else {
        return false;
    };
    let top = triangle
        .p
        .iter()
        .map(|point| point[2])
        .fold(f32::NEG_INFINITY, f32::max);
    // Reaching this point proves the car is crossing from the supported side
    // of a low deck skirt. Equal support outside identifies an internal cap
    // between the loading platform and flatbed (or between two flatbeds);
    // absent/different support identifies a real ledge departure. Both must be
    // open in the direction of travel. The old equal-support false result is
    // what made every connected flatbed end act like an invisible wall.
    surface_height::supported_deck_departure_is_open(
        grounded,
        triangle.body_ledge_departure,
        from_side,
        toward,
        inside,
        support_height,
        top,
    )
}

/// A face the chassis test may meet, with what does not depend on which body
/// circle asks: its height and its longest edge in the ground plane.
#[derive(Clone, Copy)]
pub struct ChassisFace {
    pub index: usize,
    pub min_z: f32,
    pub max_z: f32,
    pub a: [f32; 2],
    pub b: [f32; 2],
}

/// How far past the body's reach the chassis test gathers faces. One push
/// inside a solver pass is at most the body's radius and a centimetre, and a
/// tunnel test's segment reaches back at most one 0.4 m sub-step past the
/// pushes; the next pass gathers again where the body ended up.
pub const CHASSIS_QUERY_PAD: f32 = 1.5;

/// The chassis test's three body circles: their radius and their places
/// along the car from its origin.
const BODY_RADIUS: f32 = 0.72;
const BODY_OFFSETS: [f32; 3] = [-1.15, 0.0, 1.15];

/// The box the chassis test gathers its faces in, for a car at `position`
/// facing `heading`: the body's reach and `CHASSIS_QUERY_PAD`.
pub fn chassis_query_box(position: [f32; 2], heading: f32) -> ([f32; 2], [f32; 2]) {
    let forward = [heading.cos(), heading.sin()];
    let extent_x = forward[0].abs() * BODY_OFFSETS[2] + BODY_RADIUS + CHASSIS_QUERY_PAD;
    let extent_y = forward[1].abs() * BODY_OFFSETS[2] + BODY_RADIUS + CHASSIS_QUERY_PAD;
    (
        [position[0] - extent_x, position[1] - extent_y],
        [position[0] + extent_x, position[1] + extent_y],
    )
}

pub fn resolve_chassis_collision(
    position: &mut [f32; 2],
    from_position: [f32; 2],
    movement: [f32; 2],
    height: f32,
    previous_height: f32,
    support_height: f32,
    grounded: bool,
    heading: f32,
    triangles: &[PhysicsTri],
    drive_grid: &DriveSurfaceGrid,
    grid: &CollisionGrid,
    // Whether the circles meet the port's drawn walls (ours, `drawn_walls`);
    // off, the original's polygons alone.
    drawn_walls: bool,
    candidates: &mut Vec<usize>,
    faces: &mut Vec<ChassisFace>,
    contact_normal: &mut [f32; 2],
    contact_triangle: &mut Option<usize>,
    // The circles' points on the faces they met, by how far each was in
    // (item 209, `wall_contact`).
    contact_point: &mut wall_contact::ContactPoint,
    // is not moving. The only state in which a structural face may be passed
    // through from behind.
) -> usize {
    // Cover the height the body swept through this step, not just where it
    // ended. A fast fall or launch otherwise steps straight over a wall's
    // whole vertical extent and never tests it.
    let swept_low = height.min(previous_height);
    let swept_high = height.max(previous_height);
    let body_min_z = swept_low - 0.10;
    let body_max_z = swept_high + 1.45;
    // What a face's top is measured against for a lip: the wheels' ground,
    // or in the air the car's own lowest height this step (its origin is
    // where the wheels meet the ground). A face whose top is within a lip
    // of it is one the wheels climb or the car leaves over: the original's
    // hull rides above the ground and never meets it (`chassis_contact`),
    // and race 4042's route crosses record 136's ledge, a dirt bank 1.6 m
    // high whose solid wall (`0x1214`) has its top 3 to 25 cm over the
    // ground on top (run 0380, the Author: "make it passable").
    let lip_base = if grounded { support_height } else { swept_low };
    let forward = [heading.cos(), heading.sin()];
    let mut contacts = 0usize;

    for _ in 0..2 {
        // All three body samples share one broad-phase query. The former path
        // gathered, sorted, and allocated almost the same candidate set three
        // times per solver pass and dominated otherwise normal physics frames.
        //
        // The box is the body's reach and `CHASSIS_QUERY_PAD`. Until v53 it
        // was that reach and one whole grid cell all round, 12 m of fine
        // cells and 96 m of coarse ones: 626 candidates a sample over run
        // 0039 and most of its 9.9 ms (item 48).
        // Without the drawn walls, the grid's original polygons alone
        // (`CollisionGrid::gather_original`): the list the whole grid's
        // gives with the drawn walls taken out, never walking them (3,717
        // entries for 16 at the dyno's anchor).
        let (low, high) = chassis_query_box(*position, heading);
        grid.gather_walls(low, high, drawn_walls, candidates);

        // What does not depend on which body circle asks, once per pass
        // rather than three times: a face's height, whether it can reach the
        // body at all, and its longest edge.
        faces.clear();
        for &index in candidates.iter() {
            let triangle = &triangles[index];
            let min_z = triangle
                .p
                .iter()
                .map(|p| p[2])
                .fold(f32::INFINITY, f32::min);
            let max_z = triangle
                .p
                .iter()
                .map(|p| p[2])
                .fold(f32::NEG_INFINITY, f32::max);
            if max_z < body_min_z || min_z > body_max_z {
                continue;
            }
            // A face whose top finishes flush with the surface the wheels
            // are on is a kerb, not a wall. See face_is_mountable_lip.
            if surface_height::face_is_mountable_lip(max_z, lip_base, true) {
                continue;
            }
            let edge_pairs = [(0usize, 1usize), (1, 2), (2, 0)];
            let Some(&(a_index, b_index)) = edge_pairs.iter().max_by(|&&(a0, b0), &&(a1, b1)| {
                let e0 = [
                    triangle.p[b0][0] - triangle.p[a0][0],
                    triangle.p[b0][1] - triangle.p[a0][1],
                ];
                let e1 = [
                    triangle.p[b1][0] - triangle.p[a1][0],
                    triangle.p[b1][1] - triangle.p[a1][1],
                ];
                (e0[0] * e0[0] + e0[1] * e0[1]).total_cmp(&(e1[0] * e1[0] + e1[1] * e1[1]))
            }) else {
                continue;
            };
            faces.push(ChassisFace {
                index,
                min_z,
                max_z,
                a: [triangle.p[a_index][0], triangle.p[a_index][1]],
                b: [triangle.p[b_index][0], triangle.p[b_index][1]],
            });
        }

        for offset in BODY_OFFSETS {
            let center = [
                position[0] + forward[0] * offset,
                position[1] + forward[1] * offset,
            ];
            let from_center = [
                from_position[0] + forward[0] * offset,
                from_position[1] + forward[1] * offset,
            ];
            for face in faces.iter() {
                let ChassisFace {
                    index,
                    min_z,
                    max_z,
                    a,
                    b,
                } = *face;
                let triangle = &triangles[index];
                let closest = closest_point_on_segment(center, a, b);
                let mut delta = [center[0] - closest[0], center[1] - closest[1]];
                let mut distance = (delta[0] * delta[0] + delta[1] * delta[1]).sqrt();
                // A destination miss is only a real miss if the body did not
                // pass through the edge on the way there.
                let tunnelled = distance >= BODY_RADIUS
                    && surface_height::segment_crossing_fraction(from_center, center, a, b)
                        .is_some();
                if distance >= BODY_RADIUS && !tunnelled {
                    continue;
                }
                // The face's height where the body meets it, not over its
                // whole length: a beam climbing overhead is no wall at the
                // wheels. See surface_height::face_span_where_touched.
                //
                // Except the original's fence. It stands through the whole
                // world height, and its bands here are only laid on the
                // ground found at their ends and middle, so on a crest the
                // band's own height can pass under the car; its whole span is
                // the closer reading of a wall that has no top. The
                // original's solid walls (`0x1214`, item 106) have one, and
                // it can climb: they are read where touched, as the drawn
                // faces are. Until 2026-10-05 their whole span stood too, and
                // a wall under record 56's bridge, its top 0.3 m under the
                // deck where the car met it, climbing to 0.6 m over the
                // deck's height 9.6 m along past the bridge's side, stopped
                // the car on the deck (run 0131 mark 9).
                let (span_low, span_high) = if triangle.original_collision
                    && triangle.collision_source != region_geometry::ORIGINAL_WALL_SOURCE
                {
                    (min_z, max_z)
                } else {
                    surface_height::face_span_where_touched(
                        &triangle.p,
                        a,
                        b,
                        if tunnelled { from_center } else { center },
                        center,
                        BODY_RADIUS,
                    )
                };
                if span_high < body_min_z || span_low > body_max_z {
                    continue;
                }
                // The lip where the body meets the face, not at its highest
                // corner: record 136's ledge wall climbs from 15.61 to 16.94
                // along its length, and its top where the car stood was
                // 16.78 over ground at 16.70 (run 0380).
                if surface_height::face_is_mountable_lip(span_high, lip_base, true) {
                    continue;
                }
                if drive_edge_is_open(
                    triangle,
                    triangles,
                    drive_grid,
                    closest,
                    [b[0] - a[0], b[1] - a[1]],
                    from_center,
                    movement,
                    support_height,
                    grounded,
                ) {
                    continue;
                }
                // v35 let a wedged car leave a Structural face through its
                // back side, and shipped `one_sided_skips` in the `stuck`
                // event to find out how often that mattered. The answer, over
                // runs 0018 and 0019 and 27 minutes of driving, is zero: the
                // detector fired twice and skipped nothing either time. The
                // rule never bought an escape, and it rested on a winding that
                // names the wrong side about a third of the time, so it is
                // gone. `body_one_sided` stays on the triangle because the
                // chassis contact log reports it.
                if tunnelled {
                    // Push back toward where the step started, which is the
                    // side the body was legitimately on.
                    delta = [from_center[0] - closest[0], from_center[1] - closest[1]];
                    distance = (delta[0] * delta[0] + delta[1] * delta[1]).sqrt();
                }
                if distance <= 0.0001 {
                    let edge = [b[0] - a[0], b[1] - a[1]];
                    delta = [-edge[1], edge[0]];
                    distance = (delta[0] * delta[0] + delta[1] * delta[1]).sqrt();
                    if distance <= 0.0001 {
                        continue;
                    }
                }
                let normal = [delta[0] / distance, delta[1] / distance];
                if tunnelled {
                    // Return the body to the approach side of the edge rather
                    // than nudging it out of a shallow overlap it never had:
                    // this circle's centre there, so the origin behind it by
                    // the circle's offset (until item 209 the origin itself
                    // went there, a front or rear circle's 1.15 m off).
                    position[0] = closest[0] + normal[0] * BODY_RADIUS - forward[0] * offset;
                    position[1] = closest[1] + normal[1] * BODY_RADIUS - forward[1] * offset;
                    contact_normal[0] += normal[0];
                    contact_normal[1] += normal[1];
                    *contact_triangle = Some(index);
                    contact_point.add(closest, BODY_RADIUS);
                    contacts += 1;
                    continue;
                }
                let penetration = BODY_RADIUS - distance + 0.01;
                position[0] += normal[0] * penetration;
                position[1] += normal[1] * penetration;
                contact_normal[0] += normal[0];
                contact_normal[1] += normal[1];
                *contact_triangle = Some(index);
                contact_point.add(closest, BODY_RADIUS - distance);
                contacts += 1;
            }
        }
    }

    contacts
}

/// A car's handling, out of its `CarTypeInfo` record in `GLOBALB.BUN` and
/// what `gizmo-nfs` reads of its asset; at the Performance page's levels
/// when `fitted` has any, whose upgraded record the same readers take as a
/// bundle of one (`car_upgrades::upgraded_bundle`). The asset's handling is
/// the caller's to have upgraded the same way (`car_info_at`).
pub fn car_vehicle_config(
    asset: &player_car::PlayerCarAsset,
    name: &str,
    globalb: Option<&[u8]>,
    fitted: Option<&car_upgrades::Fitted>,
) -> vita_vehicle::VehicleConfig {
    let upgraded = fitted
        .filter(|fitted| fitted.is_upgraded())
        .and_then(|fitted| {
            globalb.and_then(|bytes| car_upgrades::upgraded_bundle(bytes, name, fitted))
        });
    let globalb = upgraded.as_deref().or(globalb);
    // The transmission's gearbox tier; 0 is the stock box.
    let gearbox_tier = fitted.map_or(0, |fitted| fitted.gearbox_tier());
    // The suspension the car record ships, read straight out of the
    // uncompressed bundle. `spring`/`damper` below come from `gizmo-nfs`
    // reading the TYRE block at +0x1E0, so the front/rear balance this model
    // used from v12 was a grip ratio; when this resolves it replaces them.
    let decoded_axle_suspension = globalb.and_then(|bytes| car_suspension::find_car(bytes, name));
    // The tyre block, out of the same record. Replaces the browser grip
    // preset: see `car_suspension::AxleTyre`.
    let decoded_tyres = globalb.and_then(|bytes| car_suspension::find_tyres(bytes, name));
    // 0.85 of the record's grip, but in a drift (`vita_vehicle::grip_base`):
    // a drift test run is started as the drift race (`0x4FF070` sets the
    // drift test, `0x89E7D9`).
    let drift_race = fitted.and_then(|fitted| fitted.race) == Some(test_track::Mode::Drift);
    let grip_base = vita_vehicle::grip_base(drift_race);
    // The car's aerodynamic lanes, out of the same record: the retail drag
    // and downforce (`car_aero`).
    let decoded_aero = globalb.and_then(|bytes| car_aero::find_car(bytes, name));
    let decoded_handling = &asset.handling.handling;
    let decoded_gearbox = &decoded_handling.gearbox[gearbox_tier.min(3)];
    // The stock turbo's curve, which the original adds into the torque curve
    // at every setup (`0x5A6E30`); zero on the cars with none.
    let turbo_curve = globalb
        .and_then(|bytes| car_driveline::find_turbo_curve(bytes, name))
        .unwrap_or([0.0; 9]);
    let torque_with_turbo = {
        let mut curve = decoded_handling.torque_curve();
        for (sample, turbo) in curve.iter_mut().zip(turbo_curve) {
            sample.1 += turbo;
        }
        curve
    };
    // The four gearboxes the car record ships: stock, then three upgrades,
    // the transmission package's tier picking one.
    let decoded_gearboxes = globalb.and_then(|bytes| car_driveline::find_gearboxes(bytes, name));
    // The decoded driveline, in the units the retail code works in. Engine
    // speeds are rad/s everywhere in `car_driveline` because 0x7A1D28 is
    // 60/(2*PI) and every comparison against the record's RPM limits goes
    // through it; the gear array keeps the retail shape, reverse at index 0
    // and neutral at index 1, which is why `DriveTrain::Init` starts at 3.
    let decoded_driveline = {
        // The decoded block if it resolved, otherwise whatever gizmo-nfs read.
        let tier = decoded_gearboxes
            .as_ref()
            .and_then(|boxes| boxes.get(gearbox_tier));
        let mut gear_ratios = match tier {
            Some(gearbox) => gearbox.ratio_table(),
            None => {
                let mut fallback = vec![-decoded_gearbox.reverse.abs(), 0.0];
                fallback.extend(decoded_gearbox.gears().iter().map(|ratio| ratio.abs()));
                fallback
            }
        };
        gear_ratios.truncate(2 + 6);
        let mut torque_curve = [0.0f32; 9];
        for (slot, sample) in torque_curve.iter_mut().zip(torque_with_turbo.iter()) {
            *slot = sample.1;
        }
        // The clutch's stiffness and the shift speed out of the upgraded
        // record, the transmission package's (item 75).
        let (clutch_stiffness, shift_speed) = globalb
            .and_then(|bytes| car_driveline::find_clutch(bytes, name))
            .unwrap_or((
                car_driveline::DEFAULT_CLUTCH_STIFFNESS,
                car_driveline::DEFAULT_SHIFT_SPEED,
            ));
        Some(
            car_driveline::DrivelineSpec {
                idle: decoded_handling.engine.idle_rpm / car_driveline::RAD_S_TO_RPM,
                limit: decoded_handling.engine.limiter_rpm / car_driveline::RAD_S_TO_RPM,
                torque_curve,
                // `+0x358`, the table `0x594300` brakes the engine with.
                engine_braking: globalb
                    .and_then(|bytes| car_driveline::find_engine_braking(bytes, name))
                    .unwrap_or([0.0; 3]),
                redline: decoded_handling.engine.red_line_rpm / car_driveline::RAD_S_TO_RPM,
                final_drive_front: match tier {
                    Some(gearbox) if gearbox.rear_bias <= 0.999 => gearbox.final_drive_front.abs(),
                    Some(_) => 0.0,
                    None if decoded_handling.rear_drive < 0.999 => {
                        decoded_gearbox.final_drive.abs()
                    }
                    None => 0.0,
                },
                final_drive_rear: match tier {
                    Some(gearbox) if gearbox.rear_bias > 0.001 => gearbox.final_drive_rear.abs(),
                    Some(_) => 0.0,
                    None if decoded_handling.rear_drive > 0.001 => {
                        decoded_gearbox.final_drive.abs()
                    }
                    None => 0.0,
                },
                rear_bias: tier.map_or(decoded_handling.rear_drive, |gearbox| gearbox.rear_bias),
                gear_ratios,
                wheel_inertia: [1.2; 4],
                wheel_radius: std::array::from_fn(|index| {
                    asset.handling.wheels[index].radius.max(0.05)
                }),
                clutch_stiffness,
                shift_speed,
                // `+0x2C0`, the launch's share (`0x5AC7D0`): neutral's point.
                launch: tier.map_or(0.0, |gearbox| gearbox.launch),
                shift_up: Vec::new(),
                shift_down: Vec::new(),
            }
            .with_shift_map(),
        )
    };
    // The rear's share of the torque the fitted gearbox has, after the race
    // mode's change to it: a drift sends 15% of a rear-drive car's to the
    // front wheels.
    let rear_share = decoded_driveline
        .as_ref()
        .map_or(decoded_handling.rear_drive, |spec| spec.rear_bias);
    vita_vehicle::VehicleConfig {
        mass: asset.handling.mass_kg,
        body: decoded_handling.body_m,
        wheels: std::array::from_fn(|index| {
            let wheel = asset.handling.wheels[index];
            vita_vehicle::WheelConfig {
                x: wheel.fore_aft,
                y: player_car::wheel_contact_lateral(
                    wheel.lateral,
                    decoded_handling.tyre_width_m[index],
                ),
                radius: wheel.radius,
                width: decoded_handling.tyre_width_m[index],
                front: index < 2,
                rear: index >= 2,
            }
        }),
        rear_drive: rear_share,
        steer_ratio: decoded_handling.steer_ratio,
        idle_rpm: decoded_handling.engine.idle_rpm,
        red_line_rpm: decoded_handling.engine.red_line_rpm,
        limiter_rpm: decoded_handling.engine.limiter_rpm,
        final_drive: decoded_gearbox.final_drive,
        reverse_ratio: decoded_gearbox.reverse,
        gears: decoded_gearbox.gears().to_vec(),
        torque_curve: torque_with_turbo,
        spring: decoded_handling.unproven.spring,
        damper: decoded_handling.unproven.damper,
        axle_suspension: decoded_axle_suspension,
        aero: decoded_aero,
        downforce_scale: 1.0,
        driveline: decoded_driveline,
        spring_scale: [1.0, 1.0],
        damper_scale: [1.0, 1.0],
        engine_force_scale: 1.0,
        // The shipped tyre blocks when they resolve, and the browser preset
        // only when they do not. Index 0 is the front axle and 1 the rear,
        // which is the order `config.grip` is indexed by `wheel.rear`. Both
        // at the original's grip base (item 63), whole in a drift.
        grip: decoded_tyres.map_or([1.12 * 1.55, 1.12 * 1.55 * 1.35], |tyres| {
            [tyres[0].grip * grip_base, tyres[1].grip * grip_base]
        }),
        sliding_grip: decoded_tyres.map_or(
            [1.12 * 1.55 * 0.62, 1.12 * 1.55 * 1.35 * 0.62],
            |tyres| {
                [
                    tyres[0].sliding_grip * grip_base,
                    tyres[1].sliding_grip * grip_base,
                ]
            },
        ),
        // The record's lanes the original's tyre and chassis read, upgraded
        // with the car when `globalb` is the upgraded bundle (item 63).
        chassis: globalb.and_then(|bytes| car_tyre::Chassis::find(bytes, name)),
        // The record's rigid body, upgraded with the car (item 118).
        rigid: globalb.and_then(|bytes| car_suspension::find_rigid(bytes, name)),
        // The tyres' pitch and roll on the body (item 152, `0x59BB00`).
        weight_transfer: true,
        // A drift race's own physics (`0x5AC260`) at a test run's setting.
        drift: drift_race.then(|| car_tyre::DriftPhysics::new(rear_share, 0)),
    }
}

/// The surface under each wheel with a contact (`car_surface`, `0x5E72E0`):
/// the original polygon under it nearest its contact's height, road where
/// there is none; a wheel off the ground keeps what it had.
pub fn wheel_surfaces(
    surface_grid: &region_geometry::SurfaceGrid,
    triangles: &[PhysicsTri],
    position: [f32; 2],
    vehicle: &vita_vehicle::VehicleState,
    config: &vita_vehicle::VehicleConfig,
    heights: [Option<f32>; 4],
) -> [u8; 4] {
    std::array::from_fn(|index| {
        let Some(height) = heights[index] else {
            return vehicle.wheel_surfaces[index];
        };
        let wheel = config.wheels[index];
        let point = place_car_point(
            [wheel.x, wheel.y, 0.0],
            [position[0], position[1], vehicle.z],
            vehicle.heading,
            vehicle.pitch,
            vehicle.roll,
        );
        surface_grid
            .flags_at(triangles, [point[0], point[1]], height)
            .map_or(car_surface::ROAD, car_surface::of_flags)
    })
}

/// Route A (item 132): each wheel's ground as the original's `0x59D250` asks
/// `0x5E72E0` (`original_ground::choose`), from the wheel's hub (ours: the
/// original asks from the suspension's mount, the hub within centimetres)
/// over the drive grid's original triangles, the grid's cell in index order;
/// the polygons it chose last first. The height whatever it is: the
/// suspension decides the contact.
#[allow(clippy::too_many_arguments)]
pub fn original_wheel_heights(
    triangles: &[PhysicsTri],
    drive_surface_grid: &DriveSurfaceGrid,
    position: [f32; 2],
    vehicle: &vita_vehicle::VehicleState,
    config: &vita_vehicle::VehicleConfig,
    recent: &mut original_ground::Recent,
    stats: &mut WheelQueryStats,
    sections: Option<&drivable_sections::DrivableSections>,
    hints: &mut [Option<usize>; 4],
    section_span: &dyn Fn(u16) -> Option<std::ops::Range<usize>>,
) -> [Option<f32>; 4] {
    let mut candidates = Vec::<usize>::new();
    std::array::from_fn(|index| {
        let wheel = config.wheels[index];
        let world_point = place_car_point(
            [wheel.x, wheel.y, 0.0],
            [position[0], position[1], vehicle.z],
            vehicle.heading,
            vehicle.pitch,
            vehicle.roll,
        );
        let point = [world_point[0], world_point[1]];
        candidates.clear();
        if let Some(indices) = drive_surface_grid
            .cells
            .get(&region_geometry::fine_cell(point))
        {
            candidates.extend_from_slice(indices);
        }
        if let Some(indices) = drive_surface_grid
            .coarse_cells
            .get(&region_geometry::coarse_cell(point))
        {
            candidates.extend_from_slice(indices);
        }
        candidates.extend_from_slice(&drive_surface_grid.global_triangles);
        candidates.sort_unstable();
        candidates.dedup();
        stats.candidate_tests = stats.candidate_tests.saturating_add(candidates.len());
        let hub = world_point[2] + wheel.radius.max(0.0);
        // Only the polygons of the section the drivable section holding the
        // wheel is driven over (`0x5E68D0`, item 153); with none found there,
        // or no section, every resident record's, as before v66.
        let within = sections
            .and_then(|sections| {
                sections
                    .at_from(&mut hints[index], point)
                    .map(|drivable| sections.collision_section(drivable))
            })
            .and_then(section_span);
        let query = [point[0], point[1], hub];
        let ground =
            original_ground::choose_within(recent, triangles, &candidates, query, within.clone())
                .or_else(|| {
                    within
                        .is_some()
                        .then(|| original_ground::choose(recent, triangles, &candidates, query))
                        .flatten()
                });
        if ground.is_some() {
            stats.viable = stats.viable.saturating_add(1);
        }
        ground.map(|ground| ground.height)
    })
}

/// From the ground the car stands on to its model's origin: the wheels'
/// radius less their ride height, on average.
pub fn ground_offset_of(info: &gizmo_nfs::CarTypeInfo) -> f32 {
    info.wheels
        .iter()
        .map(|wheel| wheel.radius - wheel.ride_height)
        .sum::<f32>()
        / info.wheels.len().max(1) as f32
}

#[cfg(test)]
mod ledge_tests {
    use super::*;
    use crate::region_geometry::{build_collision_grid, build_drive_surface_grid};

    /// The original's solid wall along record 136's ledge (`0x1214`, the
    /// corners `origwalls` lists), its two quads as triangles.
    fn ledge() -> Vec<PhysicsTri> {
        let quads = [
            [
                [-1141.62, -1395.00, 11.60],
                [-1141.62, -1395.00, 15.61],
                [-1149.12, -1384.12, 16.74],
                [-1149.12, -1384.12, 11.60],
            ],
            [
                [-1149.12, -1384.12, 11.59],
                [-1149.12, -1384.12, 16.74],
                [-1160.12, -1375.25, 16.94],
                [-1160.12, -1375.25, 11.60],
            ],
        ];
        let mut out = Vec::new();
        for q in quads {
            for p in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                let mut triangle = PhysicsTri::inert();
                triangle.p = p;
                triangle.body_collision = true;
                triangle.original_collision = true;
                triangle.collision_source = region_geometry::ORIGINAL_WALL_SOURCE;
                triangle.collision_flags = 0x1214;
                out.push(triangle);
            }
        }
        out
    }

    /// The car's step toward `to` from `from` at `height`, its wheels' ground
    /// `support` when `grounded`: the contacts the chassis test finds.
    fn contacts(from: [f32; 2], to: [f32; 2], height: f32, support: f32, grounded: bool) -> usize {
        let triangles = ledge();
        let grid = build_collision_grid(&triangles);
        let drive = build_drive_surface_grid(&triangles);
        let movement = [to[0] - from[0], to[1] - from[1]];
        let heading = movement[1].atan2(movement[0]);
        let mut position = to;
        resolve_chassis_collision(
            &mut position,
            from,
            movement,
            height,
            height,
            support,
            grounded,
            heading,
            &triangles,
            &drive,
            &grid,
            false,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut [0.0; 2],
            &mut None,
            &mut wall_contact::ContactPoint::default(),
        )
    }

    /// Run 0380's stop: the car on the bank's top at 16.70, driving off its
    /// north-west edge, where the wall's top is 16.78; its highest corner,
    /// 16.94, is 0.24 over the ground. It drives off.
    #[test]
    fn the_car_leaves_record_136s_ledge_where_it_stood() {
        let from = [-1149.99, -1381.21];
        let to = [-1150.60, -1382.00];
        assert_eq!(contacts(from, to, 16.70, 16.70, true), 0);
    }

    /// The launch at 98 km/h on race 4042's line: in the air at 16.19 where
    /// the wall's top is about 16.2.
    #[test]
    fn the_car_leaves_the_ledge_in_the_air_on_race_4042s_line() {
        let from = [-1143.30, -1388.65];
        let to = [-1144.60, -1388.50];
        assert_eq!(contacts(from, to, 16.19, 16.19, false), 0);
    }

    /// From the low ground at 15.1, the same face is a wall 1.6 m high,
    /// on the wheels or in the air.
    #[test]
    fn the_ledge_is_a_wall_from_below() {
        let from = [-1152.20, -1383.60];
        let to = [-1151.00, -1382.40];
        assert!(contacts(from, to, 15.10, 15.10, true) > 0);
        assert!(contacts(from, to, 15.40, 15.40, false) > 0);
    }
}
