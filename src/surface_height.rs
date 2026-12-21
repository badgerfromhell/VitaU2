use crate::world_semantics;

/// The flattest a face may be before a wheel may rest on it, as the vertical
/// component of its unit normal. 0.60 is a 53 degree face.
///
/// This was 0.28 - a 74 degree face, which is a cliff - and with the original
/// collision promoted to a drive surface the car could stand on any of it.
/// The replacement is measured rather than chosen. Taking the area of every
/// rendered drive surface by tilt, in H26 (the hill and shortcut district,
/// the steepest sampled):
///
/// | `|up|`      | degrees | share of drive area |
/// |---|---:|---:|
/// | 0.95..1.00  | 0-18 | 85.4% |
/// | 0.70..0.95  | 18-46 | 11.8% |
/// | 0.60..0.70  | 46-53 | 0.55% |
/// | 0.05..0.60  | 53-87 | 0.19% |
/// | 0.00..0.05  | 87-90 | 2.1% |
///
/// The road population runs down to about 0.60 and then stops; what is left
/// below it is a trace until the spike at 0.00-0.05, which is kerb and tunnel
/// wall rather than anything drivable. G37, J25, M37 and O33 all stop higher
/// than H26 does. So the line sits in the gap the data already has, and every
/// hill, ramp and banked corner in the sampled districts stays drivable.
pub const DRIVE_SURFACE_MIN_UP: f32 = 0.60;

const BARYCENTRIC_EPSILON: f32 = 0.000_1;

pub fn is_drive_surface_name(text: &str) -> bool {
    if !world_semantics::can_supply_drive_contact(text) {
        return false;
    }

    // A prop can contain words such as STREET or ROAD without being a road.
    // Street lights and road barriers previously became tiny upward support
    // islands, which could lift or snag the car when their body collision was
    // touched. Traversable named structures live in terrain/building families;
    // props, signs, and vegetation are obstacles only.
    if matches!(
        world_semantics::object_family(text),
        world_semantics::ObjectFamily::Prop
            | world_semantics::ObjectFamily::Sign
            | world_semantics::ObjectFamily::Vegetation
    ) && !world_semantics::is_driveable_deck(text)
    {
        return false;
    }

    if world_semantics::is_driveable_deck(text) {
        return true;
    }

    let upper = text.to_ascii_uppercase();

    [
        "ROAD",
        "STREET",
        "HIGHWAY",
        "HWY",
        "ASPHALT",
        "PAVEMENT",
        "SIDEWALK",
        "BRIDGE",
        "RAMP",
        "INTERSECTION",
        "FREEWAY",
        "TUNNEL",
        "TUN_",
        "TUBE",
        "UNDERPASS",
    ]
    .iter()
    .any(|needle| upper.contains(needle))
}

pub fn is_drive_surface_material(object_or_mesh_name: &str, texture_name: Option<&str>) -> bool {
    if !world_semantics::can_supply_drive_contact(object_or_mesh_name) {
        return false;
    }

    if is_drive_surface_name(object_or_mesh_name) {
        return true;
    }

    let upper_name = object_or_mesh_name.to_ascii_uppercase();

    let terrain_carrier = upper_name.contains("TERRAIN")
        || upper_name.starts_with("TRN_")
        || upper_name.contains(" TRN_");

    if !terrain_carrier {
        return false;
    }

    let Some(texture_name) = texture_name else {
        return false;
    };

    let upper_texture = texture_name.to_ascii_uppercase();

    upper_texture.starts_with("RDP_")
        || [
            "ROAD",
            "ASPHALT",
            "PAVEMENT",
            "PARKING",
            "COURTGD",
            "BASKETBALL",
            "SIDEWALK",
            "GRASS",
            "BARKMULCH",
            "GRAVEL",
            "DIRT",
            "INTERSECTION",
            "TRAINLOADINGBAY",
            "TRAINTRACKS",
            // The marina/dock district uses these original material families
            // for broad, visibly traversable deck and plaza surfaces. They
            // are terrain-carrier materials, not prop-name exceptions.
            "BOARDWALK",
            "BOARKWALK",
            "ARC_DOCK",
            "PIER_PLANKS",
            "CONCRETE",
        ]
        .iter()
        .any(|needle| upper_texture.contains(needle))
}

pub fn drive_surface_priority(object_or_mesh_name: &str, texture_name: Option<&str>) -> u8 {
    if !is_drive_surface_material(object_or_mesh_name, texture_name) {
        return 0;
    }

    let upper_texture = texture_name.unwrap_or_default().to_ascii_uppercase();

    if [
        "LANE",
        "ROAD",
        "ASPHALT",
        "INTERSECT",
        "FREEWAY",
        "HIGHWAY",
        "STREET",
    ]
    .iter()
    .any(|needle| upper_texture.contains(needle))
    {
        3
    } else if ["PAVEMENT", "PARKING", "COURTGD", "BASKETBALL", "SIDEWALK"]
        .iter()
        .any(|needle| upper_texture.contains(needle))
    {
        2
    } else {
        1
    }
}

pub fn triangle_height_at_xy(triangle: &[[f32; 3]; 3], position: [f32; 2]) -> Option<f32> {
    let a = triangle[0];
    let b = triangle[1];
    let c = triangle[2];

    let denominator = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);

    if denominator.abs() <= BARYCENTRIC_EPSILON {
        return None;
    }

    let u =
        ((b[1] - c[1]) * (position[0] - c[0]) + (c[0] - b[0]) * (position[1] - c[1])) / denominator;

    let v =
        ((c[1] - a[1]) * (position[0] - c[0]) + (a[0] - c[0]) * (position[1] - c[1])) / denominator;

    let w = 1.0 - u - v;

    if u < -BARYCENTRIC_EPSILON || v < -BARYCENTRIC_EPSILON || w < -BARYCENTRIC_EPSILON {
        return None;
    }

    let height = u * a[2] + v * b[2] + w * c[2];

    height.is_finite().then_some(height)
}

pub fn choose_continuous_height(candidates: &[f32], previous: Option<f32>) -> Option<f32> {
    candidates
        .iter()
        .copied()
        .filter(|height| height.is_finite())
        .min_by(|a, b| {
            let score_a = previous.map(|height| (a - height).abs()).unwrap_or(a.abs());

            let score_b = previous.map(|height| (b - height).abs()).unwrap_or(b.abs());

            score_a.total_cmp(&score_b)
        })
}

/// Two up-facing surfaces under a wheel closer than this, metres, count as
/// one layer, and the wheel keeps the one continuity chose: road decals and
/// chunk seams sit a few centimetres apart.
pub const TOP_SURFACE_MARGIN: f32 = 0.05;

/// Item 44: whether a wheel stands on `top`, the highest up-facing surface
/// under it that it can reach, rather than on `chosen`, the one continuity
/// picked. A tyre cannot be inside a surface that is above its contact and
/// below its hub: a ray down from the hub meets the upper one first. Where a
/// ramp or a floor rises from a road that runs on beneath it (G37's parking
/// ramp over the courtyard, the shortcut tunnel's floor over the road in
/// record 139), continuity kept the wheels on the road under the ramp, the
/// car drove half inside the floor, and a front wheel that caught the ramp
/// alone threw the car over backwards (run 0036).
pub fn top_surface_wins(chosen: f32, top: f32) -> bool {
    top > chosen + TOP_SURFACE_MARGIN
}

/// Difference between a new contact height and the height predicted by the
/// previous contact plane at the new XY point. This makes continuity
/// direction-independent: climbing and descending the same ramp produce the
/// same error instead of treating an upward step as a special failure.
pub fn contact_plane_error(
    old_height: f32,
    old_normal: [f32; 3],
    old_point: [f32; 2],
    new_height: f32,
    new_point: [f32; 2],
) -> f32 {
    let predicted =
        plane_height_at(old_height, old_normal, old_point, new_point).unwrap_or(old_height);
    (new_height - predicted).abs()
}

/// Height of a contact plane at another XY point.
pub fn plane_height_at(
    height: f32,
    normal: [f32; 3],
    point: [f32; 2],
    sample: [f32; 2],
) -> Option<f32> {
    if normal[2].abs() <= 0.000_1 {
        return None;
    }
    let projected = height
        - (normal[0] * (sample[0] - point[0]) + normal[1] * (sample[1] - point[1])) / normal[2];
    projected.is_finite().then_some(projected)
}

/// Returns a bounded score bonus when a face meets the previous support plane
/// at the wheel's last position, in either direction of travel.
///
/// This resolves authored road/ramp overlaps at their real geometric join
/// without accepting a disconnected upper road, bridge or overpass. The join
/// test is what does that work: the candidate's plane must pass within 16 cm
/// of the old contact point, which a separate deck cannot do.
///
/// It used to additionally require the candidate to *rise* in the direction of
/// travel, which made it a one-way rule. Climbing a ramp earned the bonus and
/// kept the wheels attached; descending the same ramp, or cresting it, earned
/// nothing and the car left the surface. The v28 hardware run recorded 43
/// launches with the nose up against 16 with it down, and the trainyard
/// platform ramps were reported as sticking on the way up and flying on the
/// way down. Continuity is a property of the geometry, not of which way the
/// car happens to be pointing.
pub fn connected_handoff_bonus(
    old_height: f32,
    old_normal: [f32; 3],
    old_point: [f32; 2],
    new_height: f32,
    new_normal: [f32; 3],
    new_point: [f32; 2],
) -> f32 {
    let distance = (new_point[0] - old_point[0]).hypot(new_point[1] - old_point[1]);
    // Signed: a downward-facing face is a ceiling, and continuity with a
    // ceiling is not continuity. See the same test in the wheel candidate
    // check, where taking the magnitude let the underside of a train
    // flatbed's deck act as ground.
    if !(0.001..=1.25).contains(&distance) || new_normal[2] < DRIVE_SURFACE_MIN_UP {
        return 0.0;
    }

    let Some(candidate_at_old) = plane_height_at(new_height, new_normal, new_point, old_point)
    else {
        return 0.0;
    };

    let join_error = (candidate_at_old - old_height).abs();
    // Two parallel faces apart are two layers, not a join: they never meet.
    // The test tracks lay their drift zones 3 cm over the road, in the render
    // mesh and the original's collision alike (`ROAD_DRIFT` over `ROAD`,
    // `surfaceprobe`), and with the bonus each wheel took the other layer on
    // every step, a 3 cm shake at the physics' rate that threw the car off
    // the ground (item 105, the kerbs). A wheel now keeps its layer.
    let parallel = dot3(old_normal, new_normal) > PARALLEL_LAYER_DOT;
    if parallel && join_error > LAYER_GAP {
        return 0.0;
    }
    if join_error <= 0.16 {
        0.30
    } else {
        0.0
    }
}

/// Faces whose normals agree past this (about 2.5 degrees) are parallel, for
/// [`connected_handoff_bonus`].
const PARALLEL_LAYER_DOT: f32 = 0.999;

/// Parallel faces further apart than this, metres, are separate layers.
const LAYER_GAP: f32 = 0.005;

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Directional chassis rule for a low skirt at the edge of a traversable
/// platform or vehicle deck. Far-side support is deliberately not part of the
/// decision: equal support is an internal platform/flatbed cap, while missing
/// support is a legitimate jump from the deck. Both are open only outward.
///
/// Only a face that finishes within a lip of the ground the car is on can be
/// a deck's edge being left. Until v51 the bound was 0.68 m, which opened any
/// structural face up to 0.68 m tall to a car driving at it **from below**:
/// every kerb, planter wall and terrain step in the world, closed or not.
/// Run 0035 drove in under a median whose 0.25 m kerb and 0.5 m
/// inner edge were both passed that way. The trainyard pass that wrote this
/// rule (2026-09-06) meant the opposite: "a low platform/flatbed end remains
/// solid from outside or below".
pub fn supported_deck_departure_is_open(
    grounded: bool,
    marked_deck_edge: bool,
    from_side: f32,
    motion_toward_normal: f32,
    inside_height: f32,
    support_height: f32,
    wall_top: f32,
) -> bool {
    grounded
        && marked_deck_edge
        && from_side.abs() >= 0.04
        && from_side * motion_toward_normal < 0.0
        && (inside_height - support_height).abs() <= 0.48
        && wall_top <= inside_height + MOUNTABLE_LIP_HEIGHT
        && wall_top >= inside_height - 0.55
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basketball_court_terrain_is_drive_support() {
        assert!(is_drive_surface_material(
            "TRN_UC_Terrain_CHOP_C3_R1",
            Some("ARC_UC_BASKETBALL_LV"),
        ));
        assert_eq!(
            drive_surface_priority("TRN_UC_Terrain_CHOP_C3_R1", Some("ARC_UC_BASKETBALL_LV"),),
            2,
        );
    }

    #[test]
    fn industrial_dock_terrain_is_drive_support() {
        assert!(is_drive_surface_material(
            "TRN_IP_TerrainA_NR_CHOP_I9_R6",
            Some("ARC_DOCK_CK"),
        ));
        assert_eq!(
            drive_surface_priority("TRN_IP_TerrainA_NR_CHOP_I9_R6", Some("ARC_DOCK_CK"),),
            1,
        );
    }

    /// Item 44, the shortcut tunnel in record 139 as the cook has it: its
    /// floor two faces rising west from 18.33 m to 19.45, the terrain flat at
    /// 18.4 underneath. A wheel rolling west on the terrain with continuity
    /// alone stays at 18.4 inside the floor; standing on the highest surface
    /// it reaches, it climbs onto the floor with the ramp.
    #[test]
    fn a_wheel_climbs_a_floor_over_the_road_beneath_it() {
        let terrain = [
            [
                [-962.70, -1400.42, 18.39],
                [-962.70, -1408.67, 18.39],
                [-952.72, -1408.67, 18.39],
            ],
            [
                [-962.70, -1408.67, 18.39],
                [-962.70, -1400.42, 18.39],
                [-969.74, -1400.42, 18.39],
            ],
            [
                [-969.74, -1400.42, 18.39],
                [-969.74, -1408.67, 18.39],
                [-962.70, -1408.67, 18.39],
            ],
            [
                [-982.73, -1400.44, 18.41],
                [-982.73, -1408.67, 18.41],
                [-969.74, -1408.67, 18.39],
            ],
            [
                [-969.74, -1408.67, 18.39],
                [-969.74, -1400.42, 18.39],
                [-982.73, -1400.44, 18.41],
            ],
        ];
        let floor = [
            [
                [-962.78, -1409.38, 18.39],
                [-962.70, -1400.31, 18.33],
                [-975.14, -1400.31, 19.42],
            ],
            [
                [-975.14, -1400.31, 19.42],
                [-975.18, -1409.38, 19.45],
                [-962.78, -1409.38, 18.39],
            ],
        ];
        let under = |x: f32| {
            let point = [x, -1405.4];
            let road = terrain
                .iter()
                .find_map(|triangle| triangle_height_at_xy(triangle, point))
                .expect("terrain");
            let ramp = floor
                .iter()
                .find_map(|triangle| triangle_height_at_xy(triangle, point));
            (road, ramp)
        };
        // West from the floor's edge in 0.3 m steps to x = -975; the wheel
        // reaches 0.33 m over where it stands.
        let walk = |top_rule: bool| {
            let mut wheel = 18.4f32;
            let mut x = -962.0f32;
            while x > -975.0 {
                let (road, ramp) = under(x);
                // Continuity's choice: the layer nearest the wheel.
                let chosen = match ramp {
                    Some(ramp) if (wheel - ramp).abs() < (wheel - road).abs() => ramp,
                    _ => road,
                };
                let top = [Some(road), ramp]
                    .into_iter()
                    .flatten()
                    .filter(|height| *height <= wheel + 0.33)
                    .fold(f32::MIN, f32::max);
                wheel = if top_rule && top_surface_wins(chosen, top) {
                    top
                } else {
                    chosen
                };
                x -= 0.3;
            }
            (wheel, under(x + 0.3).1.expect("the floor"))
        };
        let (inside, floor_at) = walk(false);
        assert!(
            (inside - 18.4).abs() < 0.02 && floor_at > 19.3,
            "continuity alone: the wheel at {inside} under a floor at {floor_at}"
        );
        let (on, floor_at) = walk(true);
        assert!(
            (on - floor_at).abs() < 0.01,
            "the wheel at {on} under a floor at {floor_at}"
        );
        // Two layers a few centimetres apart keep continuity's choice.
        assert!(!top_surface_wins(18.40, 18.43) && top_surface_wins(18.40, 18.46));
    }

    #[test]
    fn interpolates_sloped_triangle() {
        let triangle = [[0.0, 0.0, 10.0], [10.0, 0.0, 20.0], [0.0, 10.0, 30.0]];

        let height = triangle_height_at_xy(&triangle, [2.5, 2.5]).unwrap();

        assert!((height - 17.5).abs() < 0.000_1);

        assert!(triangle_height_at_xy(&triangle, [8.0, 8.0]).is_none());
    }

    #[test]
    fn selects_nearest_height_layer() {
        let candidates = [8.0, 42.0, 90.0];

        assert_eq!(
            choose_continuous_height(&candidates, Some(39.0)),
            Some(42.0)
        );
    }

    #[test]
    fn contact_plane_continuity_is_symmetric_on_a_slope() {
        let normal = [-0.6, 0.0, 0.8];
        let uphill = contact_plane_error(2.0, normal, [0.0, 0.0], 2.75, [1.0, 0.0]);
        let downhill = contact_plane_error(2.75, normal, [1.0, 0.0], 2.0, [0.0, 0.0]);
        assert!(uphill < 0.000_1);
        assert!(downhill < 0.000_1);
    }

    #[test]
    fn connected_g37_ramp_handoff_beats_the_overlapping_lower_road() {
        // Measured at the G37 uphill entrance: the flat road continues below
        // the ramp for several metres, while the ramp meets it near y=-95.8.
        let bonus = connected_handoff_bonus(
            14.0882,
            [0.0, 0.0, 1.0],
            [-400.0, -95.8],
            14.1105,
            [0.0, 0.158, 0.9874],
            [-400.0, -96.0],
        );
        assert!(bonus >= 0.25);
    }

    /// The trainyard flatbed deck, measured: a 0.32 m slab with a drivable
    /// top at z 15.82 and an underside at z 15.50, sitting in the loading
    /// bay's rail trench. The car dropped in off the platform and took the
    /// underside as ground, which put the real deck 0.32 m "above" it and out
    /// of reach — 47 seconds wedged at 23 degrees of roll, and 101 of the v29
    /// run's 156 launches in one 20 m cell.
    #[test]
    fn the_underside_of_a_deck_is_not_a_handoff_target() {
        let up = [0.0, 0.0, 1.0];
        let down = [0.0, 0.0, -1.0];
        // Coplanar, a hand's width apart: continuity by every other measure.
        assert!(
            connected_handoff_bonus(15.82, up, [0.0, 0.0], 15.82, up, [0.3, 0.0]) > 0.0,
            "the deck's own top surface must still hand off to itself",
        );
        assert_eq!(
            connected_handoff_bonus(15.82, up, [0.0, 0.0], 15.82, down, [0.3, 0.0]),
            0.0,
            "a face pointing at the ground cannot support a wheel",
        );
    }

    /// The drift and Street X tracks, measured (`physicsowner`, `surfaceprobe`
    /// at (-1801.1, -1818.0)): the road at 42.42 m and the drift zone over it
    /// at 42.45, both flat. Neither is a join to the other, either way, so a
    /// wheel keeps its layer instead of trading them every step; a seam in one
    /// layer still hands off.
    #[test]
    fn the_drift_zone_over_the_road_is_a_layer_not_a_join() {
        let up = [0.0, 0.0, 1.0];
        assert_eq!(
            connected_handoff_bonus(42.42, up, [-1801.1, -1818.0], 42.45, up, [-1801.4, -1818.2]),
            0.0
        );
        assert_eq!(
            connected_handoff_bonus(42.45, up, [-1801.1, -1818.0], 42.42, up, [-1801.4, -1818.2]),
            0.0
        );
        assert!(
            connected_handoff_bonus(42.42, up, [-1801.1, -1818.0], 42.42, up, [-1801.4, -1818.2])
                > 0.0
        );
    }

    #[test]
    fn a_disconnected_upper_layer_is_rejected() {
        let bonus = connected_handoff_bonus(
            14.0,
            [0.0, 0.0, 1.0],
            [0.0, 0.0],
            16.0,
            [0.0, -0.158, 0.9874],
            [0.0, -0.2],
        );
        assert_eq!(bonus, 0.0);
    }

    #[test]
    fn a_descending_face_that_joins_now_earns_the_bonus() {
        // The G37 ramp taken downhill: the same geometric join as the uphill
        // case, mirrored. This used to score zero, which is why the car stuck
        // going up and flew coming down.
        let bonus = connected_handoff_bonus(
            14.1105,
            [0.0, 0.158, 0.9874],
            [-400.0, -96.0],
            14.0882,
            [0.0, 0.0, 1.0],
            [-400.0, -95.8],
        );
        assert!(bonus >= 0.25, "descending handoff scored {bonus}");
    }

    #[test]
    fn a_coplanar_neighbouring_face_is_continuous() {
        // Adjacent triangles of one flat road. The caller only asks about a
        // different triangle, so this is a real continuation.
        let bonus = connected_handoff_bonus(
            14.0,
            [0.0, 0.0, 1.0],
            [0.0, 0.0],
            14.0,
            [0.0, 0.0, 1.0],
            [0.0, -0.2],
        );
        assert!(bonus >= 0.25);
    }

    #[test]
    fn a_disconnected_lower_layer_is_rejected_like_an_upper_one() {
        // Symmetry must not mean accepting anything: a deck two metres below
        // does not meet the current plane and stays ineligible.
        let bonus = connected_handoff_bonus(
            14.0,
            [0.0, 0.0, 1.0],
            [0.0, 0.0],
            12.0,
            [0.0, 0.0, 1.0],
            [0.0, -0.2],
        );
        assert_eq!(bonus, 0.0);
    }

    #[test]
    fn supported_platform_edge_opens_only_in_the_departure_direction() {
        assert!(supported_deck_departure_is_open(
            true, true, 0.7, -0.3, 15.90, 15.91, 15.96,
        ));
        assert!(!supported_deck_departure_is_open(
            true, true, 0.7, 0.3, 15.90, 15.91, 15.96,
        ));
        assert!(!supported_deck_departure_is_open(
            false, true, 0.7, -0.3, 15.90, 15.91, 15.96,
        ));
    }

    #[test]
    fn tall_wall_is_not_mistaken_for_a_deck_end() {
        assert!(!supported_deck_departure_is_open(
            true, true, 0.7, -0.3, 15.90, 15.91, 18.0,
        ));
    }

    /// Run 0035's median, driven at from the road: a 0.25 m kerb and the
    /// median's 0.5 m inner edge behind it. Neither is a deck being left.
    #[test]
    fn a_kerb_driven_at_from_the_road_is_not_a_deck_end() {
        assert!(!supported_deck_departure_is_open(
            true, true, 0.7, -0.3, 10.23, 10.23, 10.48,
        ));
        assert!(!supported_deck_departure_is_open(
            true, true, 0.7, -0.3, 10.23, 10.23, 10.76,
        ));
    }

    #[test]
    fn recognizes_drive_surface_names() {
        assert!(is_drive_surface_name("TRN_CS_RoadA_CHOP_E6_R0"));

        assert!(is_drive_surface_name("downtown_underpass"));

        assert!(!is_drive_surface_name("ANM_VISTA_SPOTLIGHT_97"));

        assert!(!is_drive_surface_name(
            "XO_StreetLightG_1a_00 XO_STREETLIGHTG_1A_00"
        ));
        assert!(!is_drive_surface_name(
            "XO_RoadBarrierB_1a_00 XO_ROADBARRIERB_1A_00"
        ));
        assert!(is_drive_surface_name(
            "XO_TrainFlatBedA_1a_BS_00 XO_TRAINFLATBEDA_1A_BS_00"
        ));
        assert!(!is_drive_surface_name(
            "XO_TrainBoxCarA_1a_BS_00 XO_TRAINBOXCARA_1A_BS_00"
        ));
    }

    #[test]
    fn recognizes_ground_materials_on_terrain_meshes() {
        assert!(is_drive_surface_material(
            "TRN_IP_TerrainA_NR_12 mesh",
            Some("RDP_PARKING_WL_AA_KT"),
        ));

        assert!(is_drive_surface_material(
            "TRN_IP_TerrainA_NR_12 mesh",
            Some("ARC_IP_TRAINLOADINGBAYA"),
        ));

        assert!(is_drive_surface_material(
            "TRN_CS_TerrainA_CHOP_P4_R0 mesh",
            Some("ARC_COURTGD_04"),
        ));

        assert!(is_drive_surface_material(
            "TRN_CN_TerrainA_CHOP_G17_R0 mesh",
            Some("ARC_SIDEWALK_E"),
        ));

        assert!(is_drive_surface_material(
            "TRN_CN_TerrainA_NR_CHOP_G17_R0 mesh",
            Some("TRN_GRASSA_KT"),
        ));

        assert!(is_drive_surface_material(
            "TRN_UC_Terrain_CHOP_C3_R1 mesh",
            Some("ARC_BOARDWALKBRICK_LV"),
        ));

        assert!(is_drive_surface_material(
            "TRN_UC_Terrain_NR_CHOP_C3_R0 mesh",
            Some("ARC_PIER_PLANKS"),
        ));

        assert!(!is_drive_surface_material(
            "OBJ_IP_WAREHOUSE_A wall",
            Some("RDP_PARKING_WL_AA_KT"),
        ));

        assert!(!is_drive_surface_material(
            "ANM_VISTA_SPOTLIGHT_97 beam",
            Some("RDP_GRAVEL_A_CK"),
        ));
    }

    #[test]
    fn ranks_road_centres_above_edges_and_offroad_terrain() {
        assert_eq!(
            drive_surface_priority("TRN_CN_RoadA_CHOP_G17_R1", Some("RDP_INTERSECTMIDTILE"),),
            3,
        );

        assert_eq!(
            drive_surface_priority("TRN_CN_TerrainA_CHOP_G17_R0", Some("ARC_SIDEWALK_E"),),
            2,
        );

        assert_eq!(
            drive_surface_priority("TRN_CN_TerrainA_NR_CHOP_G17_R0", Some("TRN_GRASSA_KT"),),
            1,
        );
    }
}

/// Fraction along `from -> to` at which that motion segment crosses the wall
/// segment `a -> b`, if it does.
///
/// The chassis test places a circle at the destination and looks for a wall
/// within the body radius. A step that carries the body fully past a thin wall
/// leaves that circle on the far side with nothing in range, so the wall is
/// missed entirely. That is the reported "glitch through an otherwise solid
/// surface". This is the backstop: if the path crossed the edge, the step is a
/// collision regardless of where the destination landed.
pub fn segment_crossing_fraction(
    from: [f32; 2],
    to: [f32; 2],
    a: [f32; 2],
    b: [f32; 2],
) -> Option<f32> {
    let r = [to[0] - from[0], to[1] - from[1]];
    let s = [b[0] - a[0], b[1] - a[1]];
    let denominator = r[0] * s[1] - r[1] * s[0];
    if denominator.abs() <= 1e-6 {
        // Parallel or degenerate. The destination circle test covers this.
        return None;
    }
    let q = [a[0] - from[0], a[1] - from[1]];
    let t = (q[0] * s[1] - q[1] * s[0]) / denominator;
    let u = (q[0] * r[1] - q[1] * r[0]) / denominator;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

#[cfg(test)]
mod swept_wall_tests {
    use super::segment_crossing_fraction;

    #[test]
    fn a_step_straight_through_a_wall_is_caught() {
        // Wall along x = 1, motion from x = 0 to x = 2 across it.
        let t = segment_crossing_fraction([0.0, 0.0], [2.0, 0.0], [1.0, -1.0], [1.0, 1.0]);
        assert!(t.is_some());
        assert!((t.unwrap() - 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_step_that_stops_short_is_not_a_crossing() {
        assert!(
            segment_crossing_fraction([0.0, 0.0], [0.9, 0.0], [1.0, -1.0], [1.0, 1.0]).is_none()
        );
    }

    #[test]
    fn a_step_past_the_end_of_the_wall_is_not_a_crossing() {
        // Same motion, but the wall segment ends well before the path.
        assert!(
            segment_crossing_fraction([0.0, 0.0], [2.0, 0.0], [1.0, 5.0], [1.0, 7.0]).is_none()
        );
    }

    #[test]
    fn motion_parallel_to_the_wall_never_crosses() {
        assert!(
            segment_crossing_fraction([0.0, 0.0], [5.0, 0.0], [0.0, 1.0], [5.0, 1.0]).is_none()
        );
    }

    #[test]
    fn a_zero_length_step_does_not_report_a_crossing() {
        assert!(
            segment_crossing_fraction([1.0, 1.0], [1.0, 1.0], [0.0, 0.0], [2.0, 2.0]).is_none()
        );
    }

    #[test]
    fn a_high_speed_step_across_a_thin_wall_is_still_caught() {
        // 0.29 m is one 120 Hz step at 126 km/h; a wall thinner than the body
        // radius sits entirely inside it.
        let t = segment_crossing_fraction([0.0, 0.0], [0.29, 0.0], [0.15, -2.0], [0.15, 2.0]);
        assert!(t.is_some(), "a full step across a thin wall must register");
    }

    #[test]
    fn the_reported_fraction_locates_the_crossing_point() {
        let from = [0.0f32, 0.0];
        let to = [4.0f32, 4.0];
        let t = segment_crossing_fraction(from, to, [3.0, 0.0], [3.0, 6.0]).expect("crosses");
        let x = from[0] + (to[0] - from[0]) * t;
        assert!((x - 3.0).abs() < 1e-4);
    }
}

/// Whether a chassis-collision face is a mountable lip rather than a wall.
///
/// Chassis collision blocks on a face's whole vertical span, which is right
/// for a wall approached from its low side and wrong for the same wall
/// approached from on top of it. Bayview's ramps are held up by retaining
/// walls whose tops finish flush with the deck they retain:
/// `XW_CurbCementA_1a_CK_00` spans z 13.62 to 15.10 and the ramp surface on
/// top of it is at 15.04 to 15.08, so a two-to-six centimetre lip stopped the
/// car as hard as the metre and a half below it. The v30 run hit one such
/// triangle repeatedly at up to 33 km/h.
///
/// Only applies while the wheels have a surface to be measured against.
/// The chassis test passes `grounded` true in the air too, with the car's
/// own lowest height as the surface (`player_physics`, record 136's ledge,
/// run 0380): its origin is where the wheels meet the ground.
pub fn face_is_mountable_lip(face_top: f32, support_height: f32, grounded: bool) -> bool {
    grounded && face_top <= support_height + MOUNTABLE_LIP_HEIGHT
}

/// A kerb the suspension can ride over. Below the upward suspension window, so
/// anything admitted here is something a wheel could climb anyway.
pub const MOUNTABLE_LIP_HEIGHT: f32 = 0.20;

/// The heights a chassis face covers where the body meets it.
///
/// Chassis collision reads a face as a wall standing on its longest edge in
/// plan, and until 2026-09-24 it took that wall's height from the whole face.
/// That is right for a wall, which stands the same height all along, and
/// wrong for a face that climbs. The `ARC_STEELMILLVENT` beams of
/// `XB_TheMillA_1a_MD_00` are vertical slivers rising from z 8 to z 48 over
/// 29 m of plan. Where the track corridor beside the mill passes under them
/// they are 10 to 27 m overhead, and the whole-face span made each one a 40 m
/// wall across the corridor: item 35's two stop points, and the reported
/// "passage on the outside of the mill is blocked".
///
/// Each corner is placed along `a -> b` by its projection, and the face's
/// cross-section is taken between the stations of `first` and `last`, widened
/// by `radius` either way: the same point for a body resting against the
/// face, the start and end of the step for one that went through it. A face
/// with no length in plan is a post, and its whole span stands.
pub fn face_span_where_touched(
    p: &[[f32; 3]; 3],
    a: [f32; 2],
    b: [f32; 2],
    first: [f32; 2],
    last: [f32; 2],
    radius: f32,
) -> (f32, f32) {
    let whole = p
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |span, q| {
            (span.0.min(q[2]), span.1.max(q[2]))
        });
    let line = [b[0] - a[0], b[1] - a[1]];
    let length_squared = line[0] * line[0] + line[1] * line[1];
    if length_squared <= 1.0e-6 {
        return whole;
    }
    let station =
        |q: [f32; 2]| ((q[0] - a[0]) * line[0] + (q[1] - a[1]) * line[1]) / length_squared;
    let reach = radius / length_squared.sqrt();
    let (s0, s1) = (station(first), station(last));
    let from = (s0.min(s1) - reach).clamp(0.0, 1.0);
    let to = (s0.max(s1) + reach).clamp(0.0, 1.0);
    let stations = p.map(|q| station([q[0], q[1]]));

    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for (corner, &s) in stations.iter().enumerate() {
        if (from..=to).contains(&s) {
            low = low.min(p[corner][2]);
            high = high.max(p[corner][2]);
        }
    }
    for (i, j) in [(0usize, 1usize), (1, 2), (2, 0)] {
        let (si, sj) = (stations[i], stations[j]);
        if (si - sj).abs() <= 1.0e-6 {
            continue;
        }
        for bound in [from, to] {
            let t = (bound - si) / (sj - si);
            if (0.0..=1.0).contains(&t) {
                let z = p[i][2] + (p[j][2] - p[i][2]) * t;
                low = low.min(z);
                high = high.max(z);
            }
        }
    }
    if low <= high {
        (low, high)
    } else {
        whole
    }
}

#[cfg(test)]
mod face_span_tests {
    use super::face_span_where_touched;

    fn longest_edge(p: &[[f32; 3]; 3]) -> ([f32; 2], [f32; 2]) {
        [(0usize, 1usize), (1, 2), (2, 0)]
            .iter()
            .map(|&(i, j)| ([p[i][0], p[i][1]], [p[j][0], p[j][1]]))
            .max_by(|x, y| {
                let a = (x.1[0] - x.0[0]).hypot(x.1[1] - x.0[1]);
                let b = (y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1]);
                a.total_cmp(&b)
            })
            .unwrap()
    }

    fn span_at(p: &[[f32; 3]; 3], point: [f32; 2]) -> (f32, f32) {
        let (a, b) = longest_edge(p);
        face_span_where_touched(p, a, b, point, point, 0.72)
    }

    /// A 3 m wall, 10 m long, split the usual way. Wherever the body stands
    /// along it, the two halves between them still cover the whole height.
    #[test]
    fn a_wall_still_stands_its_whole_height_everywhere() {
        let lower = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 0.0, 3.0]];
        let upper = [[0.0, 0.0, 0.0], [10.0, 0.0, 3.0], [0.0, 0.0, 3.0]];
        for x in [0.3, 2.0, 5.0, 8.0, 9.7] {
            let (l0, h0) = span_at(&lower, [x, 0.5]);
            let (l1, h1) = span_at(&upper, [x, 0.5]);
            assert!(l0.min(l1) <= 0.0 && h0.max(h1) >= 3.0, "at x {x}");
            assert!(h0 >= l1 - 1.0e-4, "the halves meet at x {x}");
        }
    }

    /// One of the mill's vent beam faces, as cooked, and the car where it
    /// stopped in run 0037. The whole face runs 8.26 to 46.80 and the car's
    /// body 18.5 to 20.1, so the old test blocked; where the car is, the face
    /// is thirteen metres over its roof.
    #[test]
    fn the_mill_vent_beam_is_overhead_where_the_track_passes() {
        let beam = [
            [562.11, -1797.31, 46.80],
            [552.37, -1770.54, 8.26],
            [552.04, -1769.63, 8.69],
        ];
        let (low, high) = span_at(&beam, [566.4, -1785.9]);
        assert!(low > 33.0 && high < 36.5, "{low}..{high}");
    }

    /// A stair stringer rising 3 m over 6 m is ankle height at its foot and
    /// head height at its top, not 3 m tall along its whole length.
    #[test]
    fn a_climbing_face_is_low_where_it_starts() {
        let stringer = [[0.0, 0.0, 0.0], [6.0, 0.0, 3.0], [6.0, 0.0, 2.8]];
        let (_, high) = span_at(&stringer, [0.2, 0.4]);
        assert!(high < 0.6, "{high}");
        let (low, _) = span_at(&stringer, [5.8, 0.4]);
        assert!(low > 2.2, "{low}");
    }

    /// A face with no length in plan is a post: its whole span stands.
    #[test]
    fn a_post_keeps_its_whole_span() {
        let post = [[1.0, 1.0, 0.0], [1.0, 1.0, 4.0], [1.0005, 1.0, 4.0]];
        assert_eq!(span_at(&post, [1.5, 1.0]), (0.0, 4.0));
    }

    /// A step that went through the face covers every station it crossed.
    #[test]
    fn a_step_through_the_face_spans_where_it_crossed() {
        let beam = [[0.0, 0.0, 0.0], [20.0, 0.0, 20.0], [20.0, 0.0, 19.0]];
        let (a, b) = longest_edge(&beam);
        let (low, high) = face_span_where_touched(&beam, a, b, [4.0, -1.0], [9.0, 1.0], 0.0);
        assert!(
            (low - 3.8).abs() < 0.3 && (high - 9.0).abs() < 0.3,
            "{low}..{high}"
        );
    }
}

#[cfg(test)]
mod lip_tests {
    use super::*;

    /// The measured ledge: a 1.48 m retaining wall whose top is 5 cm above
    /// the ramp surface the car is standing on.
    #[test]
    fn a_retaining_wall_is_a_lip_from_the_deck_it_retains() {
        assert!(face_is_mountable_lip(15.10, 15.05, true));
    }

    /// The same wall from the low ground below it is a wall.
    #[test]
    fn the_same_wall_from_below_still_blocks() {
        assert!(!face_is_mountable_lip(15.10, 13.65, true));
    }

    /// Airborne there is no supporting surface to be above.
    #[test]
    fn nothing_is_a_lip_in_the_air() {
        assert!(!face_is_mountable_lip(15.10, 15.05, false));
    }

    /// A barrier that genuinely stands proud of the road still blocks.
    #[test]
    fn a_knee_high_barrier_is_not_a_lip() {
        assert!(!face_is_mountable_lip(13.65 + 0.45, 13.65, true));
    }
}

#[cfg(test)]
mod drive_surface_slope_tests {
    use super::DRIVE_SURFACE_MIN_UP;

    /// `|up|` for a face inclined this many degrees from horizontal.
    fn up_at(degrees: f32) -> f32 {
        degrees.to_radians().cos()
    }

    #[test]
    fn every_road_slope_the_districts_actually_contain_stays_drivable() {
        // 85% of H26's drive area is inside 18 degrees and the population
        // runs out around 46; G37, J25, M37 and O33 all stop higher.
        for degrees in [0.0, 5.0, 18.0, 26.0, 32.0, 37.0, 41.0, 46.0] {
            assert!(
                up_at(degrees) >= DRIVE_SURFACE_MIN_UP,
                "{degrees} degrees is real road in the sampled districts"
            );
        }
    }

    #[test]
    fn a_bank_no_car_could_rest_on_is_rejected() {
        for degrees in [60.0, 70.0, 74.0, 85.0] {
            assert!(
                up_at(degrees) < DRIVE_SURFACE_MIN_UP,
                "{degrees} degrees is a bank, not a surface to stand on"
            );
        }
    }

    /// The old cutoff was 74 degrees, which is why original collision could
    /// put the car on the side of things.
    #[test]
    fn the_cutoff_is_far_stricter_than_the_one_it_replaced() {
        assert!(DRIVE_SURFACE_MIN_UP > 0.28);
        assert!(DRIVE_SURFACE_MIN_UP.acos().to_degrees() < 60.0);
    }
}
