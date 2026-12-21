//! The original's free-roam fence, as chassis walls.
//!
//! `0x34134` carries a class of upright polygons this runtime threw away as
//! race-event barriers: every one with flag `0x0400` set, 21,143 of flags
//! `0x1614` and about 560 more of `0x1611/13/17/19/1A` and `0x1600`, 221 km of
//! wall. They are extruded through the whole world height (z +-4064), which
//! is why `CollisionPolygon::visible_in_free_roam` drops them, and the research
//! notes took that for "route/stream barriers ... not permanent in free roam".
//!
//! **No free-roam route crosses a single one of them** (`origwalls --census`).
//! A race barrier has to cross a road to close it; these never do. They are
//! the original's fence around drivable space: the edges of raised grass, the
//! foot of stairs, ledges, plazas. Runs 0036-0038 marked a dozen places
//! the car climbed onto grass, stairs, ledges and a sidewalk strip that should
//! have been walls, and there is one of these within 2.5 m of every one.
//!
//! The original extrudes each one through every height, so it stands at every
//! level of the world there: a fence on a street is also a fence on the deck
//! above it and in the tunnel below. What the runtime can hold instead is a
//! band per level: one wall for each level of drive surface found beside the
//! fence, from [`BELOW_GROUND`] under it to [`ABOVE_GROUND`] over it. That
//! blocks a car at every level the original blocks it at and leaves open air
//! empty. 17% of fences (3,707) have two levels beside them more than 3 m
//! apart, the top and foot of a ledge or a road over a tunnel, which is why a
//! single band on the lowest ground was not enough.

use crate::collision_source::{collision_source_hash, CollisionSourceNames};
use crate::region_geometry::PhysicsTri;
use crate::world_collision::{self, CollisionPolygon};

/// The flag every extruded fence polygon carries, and no other polygon does.
pub const FENCE_FLAG: u16 = 0x0400;

/// How far either side of the fence line the ground is looked for, metres.
const PROBE_ACROSS: f32 = 0.6;

/// The wall reaches this far below the lowest ground beside it...
pub const BELOW_GROUND: f32 = 0.5;

/// ...and this far above it: a car's whole body, and a low terrace behind.
pub const ABOVE_GROUND: f32 = 2.0;

/// Ground within this height of the next is one level.
const LEVEL_GAP: f32 = 1.0;

/// How far an end of the fence may sit above or below its level's height at
/// the middle and still be read as the same level: a fence runs up a slope.
const LEVEL_REACH: f32 = 3.0;

/// What a cook did with the fence polygons it was given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FenceCensus {
    /// Fence polygons stood on at least one level.
    pub placed: usize,
    /// No drive surface beside the fence at all: nothing to stand it on.
    pub no_ground: usize,
    /// Placed on more than one level.
    pub levels_apart: usize,
    /// Walls emitted, one per polygon per level.
    pub walls: usize,
}

impl FenceCensus {
    pub fn add(&mut self, other: FenceCensus) {
        self.placed += other.placed;
        self.no_ground += other.no_ground;
        self.levels_apart += other.levels_apart;
        self.walls += other.walls;
    }
}

/// Heights grouped into levels: sorted, and split wherever two neighbours
/// are more than [`LEVEL_GAP`] apart. Each level is its lowest height.
fn levels(mut heights: Vec<f32>) -> Vec<f32> {
    heights.sort_by(f32::total_cmp);
    let mut out = Vec::<f32>::new();
    let mut previous = None::<f32>;
    for height in heights {
        if previous.is_none_or(|p| height - p > LEVEL_GAP) {
            out.push(height);
        }
        previous = Some(height);
    }
    out
}

/// Whether a polygon is part of the fence: the flag, and upright.
pub fn is_fence(polygon: &CollisionPolygon) -> bool {
    polygon.flags & FENCE_FLAG != 0 && plan_line(&polygon.vertices).is_some()
}

/// An upright polygon's line in plan: its longest edge, if it has one.
fn plan_line(v: &[[f32; 3]; 4]) -> Option<([f32; 2], [f32; 2])> {
    let (a, b) = (0..4)
        .map(|i| ([v[i][0], v[i][1]], [v[(i + 1) % 4][0], v[(i + 1) % 4][1]]))
        .max_by(|x, y| {
            (x.1[0] - x.0[0])
                .hypot(x.1[1] - x.0[1])
                .total_cmp(&(y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1]))
        })?;
    ((b[0] - a[0]).hypot(b[1] - a[1]) >= 0.05).then_some((a, b))
}

/// The walls one fence polygon becomes: a pair of triangles per level of
/// ground beside it, none with no ground. `ground_at` returns every
/// drive-surface height at a point.
///
/// Levels are read at the middle of the line and at both ends, and each end
/// follows the level at the height nearest the middle's, so a fence up a
/// slope stands on the slope. A level seen only at an end is stood on too:
/// a ledge's top may start partway along it.
pub fn fence_walls(
    polygon: &CollisionPolygon,
    ground_at: &dyn Fn([f32; 2]) -> Vec<f32>,
) -> Vec<[[[f32; 3]; 3]; 2]> {
    let Some((a, b)) = plan_line(&polygon.vertices) else {
        return Vec::new();
    };
    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
    let across = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
    let heights_near = |point: [f32; 2]| {
        [-PROBE_ACROSS, 0.0, PROBE_ACROSS]
            .into_iter()
            .flat_map(|d| ground_at([point[0] + across[0] * d, point[1] + across[1] * d]))
            .collect::<Vec<_>>()
    };
    let middle = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let at_a = levels(heights_near(a));
    let at_b = levels(heights_near(b));
    let mut at_middle = levels(heights_near(middle));
    // A level at an end with nothing near it at the middle still counts.
    for &end in at_a.iter().chain(at_b.iter()) {
        if at_middle.iter().all(|&m| (m - end).abs() > LEVEL_REACH) {
            at_middle.push(end);
        }
    }
    let nearest = |levels: &[f32], to: f32| {
        levels
            .iter()
            .copied()
            .filter(|h| (h - to).abs() <= LEVEL_REACH)
            .min_by(|x, y| (x - to).abs().total_cmp(&(y - to).abs()))
            .unwrap_or(to)
    };
    at_middle
        .into_iter()
        .map(|level| {
            let (ground_a, ground_b) = (nearest(&at_a, level), nearest(&at_b, level));
            let a_low = [a[0], a[1], ground_a - BELOW_GROUND];
            let b_low = [b[0], b[1], ground_b - BELOW_GROUND];
            let a_high = [a[0], a[1], ground_a + ABOVE_GROUND];
            let b_high = [b[0], b[1], ground_b + ABOVE_GROUND];
            [[a_low, b_low, b_high], [a_low, b_high, a_high]]
        })
        .collect()
}

/// The name a fence wall is logged under when the chassis touches it.
pub fn fence_source(flags: u16) -> u32 {
    collision_source_hash("ORIGINAL_FENCE", &format!("{flags:04X}"), 0)
}

/// Appends the walls for every fence polygon in a record's `0x34134`.
pub fn append_fence_walls(
    bytes: &[u8],
    ground_at: &dyn Fn([f32; 2]) -> Vec<f32>,
    names: &mut CollisionSourceNames,
    out: &mut Vec<PhysicsTri>,
) -> Result<FenceCensus, String> {
    let collision = world_collision::parse_world_collision(bytes)?;
    let mut census = FenceCensus::default();
    for polygon in collision.polygons.iter().filter(|p| is_fence(p)) {
        let walls = fence_walls(polygon, ground_at);
        if walls.is_empty() {
            census.no_ground += 1;
            continue;
        }
        census.placed += 1;
        census.levels_apart += usize::from(walls.len() > 1);
        census.walls += walls.len();
        let source = fence_source(polygon.flags);
        names.record(source, "ORIGINAL_FENCE", &format!("{:04X}", polygon.flags));
        for p in walls.into_iter().flatten() {
            out.push(PhysicsTri {
                p,
                drive_surface: false,
                drive_surface_priority: 0,
                body_collision: true,
                body_one_sided: false,
                body_ledge_departure: false,
                collision_source: source,
                original_collision: true,
                collision_surface: polygon.surface,
                collision_flags: polygon.flags,
                collision_material: polygon.material,
                collision_reference_flags: 0,
                barrier: 0,
            });
        }
    }
    Ok(census)
}

/// The name a race barrier's wall is logged under: its group's index.
pub fn barrier_source(group: u8) -> u32 {
    collision_source_hash("ORIGINAL_BARRIER", &format!("{group:02X}"), 0)
}

/// Appends the walls a race stands (item 90): each extruded polygon of a
/// barrier group a run can switch on, stood on the ground beside it as the
/// fence is, carrying its group's bits (`polygon_bits`, `race_barriers`).
/// Returns how many polygons stood.
pub fn append_barrier_walls(
    bytes: &[u8],
    polygon_bits: &dyn Fn(u8) -> Option<u16>,
    ground_at: &dyn Fn([f32; 2]) -> Vec<f32>,
    names: &mut CollisionSourceNames,
    out: &mut Vec<PhysicsTri>,
) -> Result<usize, String> {
    let collision = world_collision::parse_world_collision(bytes)?;
    let mut stood = 0usize;
    for polygon in &collision.polygons {
        let group = (polygon.surface & 0xFF) as u8;
        if polygon.visible_in_free_roam() || is_fence(polygon) {
            continue;
        }
        let Some(bits) = polygon_bits(group).filter(|&bits| bits != 0) else {
            continue;
        };
        let walls = fence_walls(polygon, ground_at);
        if walls.is_empty() {
            continue;
        }
        stood += 1;
        let source = barrier_source(group);
        names.record(source, "ORIGINAL_BARRIER", &format!("{group:02X}"));
        for p in walls.into_iter().flatten() {
            out.push(PhysicsTri {
                p,
                drive_surface: false,
                drive_surface_priority: 0,
                body_collision: true,
                body_one_sided: false,
                body_ledge_departure: false,
                collision_source: source,
                original_collision: true,
                collision_surface: polygon.surface,
                collision_flags: polygon.flags,
                collision_material: polygon.material,
                collision_reference_flags: 0,
                barrier: bits,
            });
        }
    }
    Ok(stood)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fence(flags: u16, a: [f32; 2], b: [f32; 2]) -> CollisionPolygon {
        CollisionPolygon {
            surface: 0x5F00,
            flags,
            material: 0,
            unknown: 0xFFFF,
            vertices: [
                [a[0], a[1], -4064.0],
                [a[0], a[1], 4064.0],
                [b[0], b[1], 4064.0],
                [b[0], b[1], -4064.0],
            ],
        }
    }

    #[test]
    fn only_the_flagged_upright_polygons_are_fence() {
        assert!(is_fence(&fence(0x1614, [0.0, 0.0], [5.0, 0.0])));
        assert!(is_fence(&fence(0x1617, [0.0, 0.0], [5.0, 0.0])));
        assert!(!is_fence(&fence(0x1214, [0.0, 0.0], [5.0, 0.0])));
        assert!(!is_fence(&fence(0x1614, [1.0, 1.0], [1.0, 1.0])));
    }

    fn z_span(walls: &[[[[f32; 3]; 3]; 2]]) -> (f32, f32) {
        let heights = walls.iter().flatten().flatten().map(|p| p[2]);
        let low = heights.clone().fold(f32::INFINITY, f32::min);
        (low, heights.fold(f32::NEG_INFINITY, f32::max))
    }

    /// The wall stands on the ground beside it, not through the world.
    #[test]
    fn a_fence_stands_on_the_ground_beside_it() {
        let ground = |_: [f32; 2]| vec![10.0, 10.15];
        let walls = fence_walls(&fence(0x1614, [0.0, 0.0], [5.0, 0.0]), &ground);
        assert_eq!(
            walls.len(),
            1,
            "a kerb and the grass beside it are one level"
        );
        assert_eq!(z_span(&walls), (10.0 - BELOW_GROUND, 10.0 + ABOVE_GROUND));
    }

    /// The original's fence stands at every level; so does this one, a band
    /// each, and the air between stays open.
    #[test]
    fn a_fence_over_a_tunnel_stands_at_both_levels() {
        let ground = |_: [f32; 2]| vec![18.0, 10.0];
        let walls = fence_walls(&fence(0x1614, [0.0, 0.0], [5.0, 0.0]), &ground);
        assert_eq!(walls.len(), 2);
        let mut bands = walls
            .iter()
            .map(|w| z_span(std::slice::from_ref(w)))
            .collect::<Vec<_>>();
        bands.sort_by(|x, y| x.0.total_cmp(&y.0));
        assert_eq!(bands[0], (10.0 - BELOW_GROUND, 10.0 + ABOVE_GROUND));
        assert_eq!(bands[1], (18.0 - BELOW_GROUND, 18.0 + ABOVE_GROUND));
    }

    /// A slope along the line: each end stands on its own ground.
    #[test]
    fn each_end_follows_its_own_ground() {
        let ground = |p: [f32; 2]| vec![p[0] * 0.2];
        let walls = fence_walls(&fence(0x1614, [0.0, 0.0], [10.0, 0.0]), &ground);
        assert_eq!(walls.len(), 1);
        let at = |x: f32| {
            walls
                .iter()
                .flatten()
                .flatten()
                .filter(|p| (p[0] - x).abs() < 1e-4)
                .map(|p| p[2])
                .fold(f32::INFINITY, f32::min)
        };
        assert!((at(0.0) - (0.0 - BELOW_GROUND)).abs() < 1e-4);
        assert!((at(10.0) - (2.0 - BELOW_GROUND)).abs() < 1e-4);
    }

    #[test]
    fn with_no_ground_there_is_nothing_to_stand_on() {
        let ground = |_: [f32; 2]| Vec::new();
        assert!(fence_walls(&fence(0x1614, [0.0, 0.0], [5.0, 0.0]), &ground).is_empty());
    }
}
