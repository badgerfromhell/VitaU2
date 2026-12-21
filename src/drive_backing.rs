//! Decides whether an original topology collision polygon may act as a
//! drivable surface.
//!
//! The `0x34134` collision describes the whole vertical stack at an XY:
//! overpasses, upper decks, bridge surfaces and building floors, not a single
//! ground plane. None of it is rendered. Promoting every upward-facing polygon
//! in it to a drive surface put invisible drivable road above the visible
//! road across 39% of sampled points in G37/G38/M32/M36/P34, at a median of
//! 8.41 m and up to 29.64 m. That is what the car lands on after a jump and
//! then keeps driving on.
//!
//! The naive fix, requiring rendered geometry under every collision polygon,
//! also removes the case these polygons were added for: N31 and R27 have
//! original collision exactly where the visual parser still leaves a hole, and
//! deleting it would put the car back through the floor there.
//!
//! So the rule is conditional on whether the visible road has an opinion:
//!
//!   * no visible drive surface at this XY at all -> allow it, this is the
//!     gap-filling case the polygons exist for;
//!   * a visible drive surface within tolerance -> allow it, the two agree;
//!   * visible drive surfaces exist but all disagree -> reject it, this is a
//!     deck above or below the road the player can actually see.

use std::collections::HashMap;

/// Broad-phase cell size in world units. Collision polygons are quantized on a
/// 32-unit topology grid, so this keeps several per cell without making the
/// per-cell lists long.
const CELL_SIZE: f32 = 16.0;

/// A cell holding more triangles than this is not worth a linear scan; the
/// caller's tolerance test is cheap but not free.
const MAX_CELL_TRIANGLES: usize = 4096;

/// Spatial index over the drive surfaces that are actually rendered.
#[derive(Default)]
pub struct RenderedDriveBacking {
    triangles: Vec<[[f32; 3]; 3]>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

fn cell_of(x: f32, y: f32) -> (i32, i32) {
    (
        (x / CELL_SIZE).floor() as i32,
        (y / CELL_SIZE).floor() as i32,
    )
}

impl RenderedDriveBacking {
    pub fn build<I>(triangles: I) -> Self
    where
        I: IntoIterator<Item = [[f32; 3]; 3]>,
    {
        let mut backing = Self::default();
        for points in triangles {
            let index = backing.triangles.len();
            let min_x = points.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
            let max_x = points
                .iter()
                .map(|p| p[0])
                .fold(f32::NEG_INFINITY, f32::max);
            let min_y = points.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
            let max_y = points
                .iter()
                .map(|p| p[1])
                .fold(f32::NEG_INFINITY, f32::max);
            if !(min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite()) {
                continue;
            }
            let (min_cell_x, min_cell_y) = cell_of(min_x, min_y);
            let (max_cell_x, max_cell_y) = cell_of(max_x, max_y);
            // A single triangle spanning a huge area would otherwise be
            // inserted into thousands of cells.
            if (max_cell_x - min_cell_x + 1).saturating_mul(max_cell_y - min_cell_y + 1) > 256 {
                continue;
            }
            backing.triangles.push(points);
            for cell_y in min_cell_y..=max_cell_y {
                for cell_x in min_cell_x..=max_cell_x {
                    let bucket = backing.cells.entry((cell_x, cell_y)).or_default();
                    if bucket.len() < MAX_CELL_TRIANGLES {
                        bucket.push(index);
                    }
                }
            }
        }
        backing
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// The height of the surface nearest `point`'s own height at its XY, if
    /// any surface covers that XY at all.
    ///
    /// The index is built over one population and asked about another, which
    /// is how "does this set shadow that one" gets an answer: build it over
    /// the original collision and ask it about every rendered road triangle.
    pub fn nearest_height(&self, point: [f32; 3]) -> Option<f32> {
        let bucket = self.cells.get(&cell_of(point[0], point[1]))?;
        bucket
            .iter()
            .filter_map(|index| height_at_xy(&self.triangles[*index], [point[0], point[1]]))
            .min_by(|a, b| (a - point[2]).abs().total_cmp(&(b - point[2]).abs()))
    }

    /// Whether an original collision polygon at `point` may act as a drivable
    /// surface. See the module comment for the three cases.
    pub fn allows_drive_surface(&self, point: [f32; 3], tolerance: f32) -> bool {
        let Some(bucket) = self.cells.get(&cell_of(point[0], point[1])) else {
            // Nothing rendered anywhere near: gap-filling case.
            return true;
        };
        let mut saw_any = false;
        for &index in bucket {
            let Some(height) = height_at_xy(&self.triangles[index], [point[0], point[1]]) else {
                continue;
            };
            saw_any = true;
            if (height - point[2]).abs() <= tolerance {
                return true;
            }
        }
        // Visible road exists here and none of it is at this height, so this
        // polygon belongs to another deck.
        !saw_any
    }
}

/// Height of a triangle's plane at an XY point, when that point is inside the
/// triangle's XY projection.
fn height_at_xy(triangle: &[[f32; 3]; 3], point: [f32; 2]) -> Option<f32> {
    let [a, b, c] = triangle;
    let v0 = [b[0] - a[0], b[1] - a[1]];
    let v1 = [c[0] - a[0], c[1] - a[1]];
    let denominator = v0[0] * v1[1] - v1[0] * v0[1];
    if denominator.abs() <= 1e-9 {
        return None;
    }
    let v2 = [point[0] - a[0], point[1] - a[1]];
    let u = (v2[0] * v1[1] - v1[0] * v2[1]) / denominator;
    let v = (v0[0] * v2[1] - v2[0] * v0[1]) / denominator;
    if u < -0.0001 || v < -0.0001 || u + v > 1.0001 {
        return None;
    }
    let height = a[2] + (b[2] - a[2]) * u + (c[2] - a[2]) * v;
    height.is_finite().then_some(height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab(z: f32) -> [[f32; 3]; 3] {
        [[0.0, 0.0, z], [10.0, 0.0, z], [0.0, 10.0, z]]
    }

    #[test]
    fn nearest_height_finds_nothing_where_nothing_covers_the_point() {
        let backing = RenderedDriveBacking::build([slab(5.0)]);
        assert_eq!(backing.nearest_height([100.0, 100.0, 5.0]), None);
    }

    #[test]
    fn nearest_height_picks_the_deck_closest_to_the_asking_height() {
        let backing = RenderedDriveBacking::build([slab(5.0), slab(12.0)]);
        assert_eq!(backing.nearest_height([1.0, 1.0, 5.4]), Some(5.0));
        assert_eq!(backing.nearest_height([1.0, 1.0, 11.0]), Some(12.0));
    }

    /// A 40x40 slab of rendered road centred on the origin at `height`.
    fn road(height: f32) -> Vec<[[f32; 3]; 3]> {
        vec![
            [
                [-20.0, -20.0, height],
                [20.0, -20.0, height],
                [20.0, 20.0, height],
            ],
            [
                [-20.0, -20.0, height],
                [20.0, 20.0, height],
                [-20.0, 20.0, height],
            ],
        ]
    }

    #[test]
    fn collision_level_with_the_visible_road_is_allowed() {
        let backing = RenderedDriveBacking::build(road(10.0));
        assert!(backing.allows_drive_surface([0.0, 0.0, 10.0], 1.0));
        assert!(backing.allows_drive_surface([0.0, 0.0, 10.8], 1.0));
    }

    #[test]
    fn an_overpass_deck_above_the_visible_road_is_rejected() {
        let backing = RenderedDriveBacking::build(road(10.0));
        // The measured median phantom gap was 8.41 m.
        assert!(!backing.allows_drive_surface([0.0, 0.0, 18.4], 1.0));
        assert!(!backing.allows_drive_surface([0.0, 0.0, 23.2], 1.0));
    }

    #[test]
    fn a_deck_below_the_visible_road_is_also_rejected() {
        let backing = RenderedDriveBacking::build(road(10.0));
        assert!(!backing.allows_drive_surface([0.0, 0.0, 2.0], 1.0));
    }

    #[test]
    fn collision_where_nothing_is_rendered_still_fills_the_gap() {
        // This is the N31 and R27 case: original collision exists exactly
        // where the visual parser leaves a hole, and must keep working.
        let backing = RenderedDriveBacking::build(road(10.0));
        assert!(backing.allows_drive_surface([500.0, 500.0, 10.0], 1.0));
        assert!(backing.allows_drive_surface([500.0, 500.0, 40.0], 1.0));
    }

    #[test]
    fn a_point_inside_a_populated_cell_but_off_every_triangle_is_a_gap() {
        // The slab spans -20..20 and lands in cell (-2, -2) among others.
        // This point shares that cell but falls outside every triangle, so
        // the road has no opinion here and the fallback applies.
        let backing = RenderedDriveBacking::build(road(10.0));
        assert_eq!(cell_of(-20.5, -20.5), cell_of(-20.0, -20.0));
        assert!(backing.allows_drive_surface([-20.5, -20.5, 99.0], 1.0));
    }

    #[test]
    fn an_empty_backing_allows_everything() {
        let backing = RenderedDriveBacking::build(Vec::new());
        assert!(backing.is_empty());
        assert!(backing.allows_drive_surface([0.0, 0.0, 0.0], 1.0));
    }

    #[test]
    fn the_nearer_of_two_stacked_roads_decides() {
        let mut triangles = road(10.0);
        triangles.extend(road(24.0));
        let backing = RenderedDriveBacking::build(triangles);
        // Both decks are rendered here, so collision at either is legitimate.
        assert!(backing.allows_drive_surface([0.0, 0.0, 10.0], 1.0));
        assert!(backing.allows_drive_surface([0.0, 0.0, 24.0], 1.0));
        // Between them there is nothing to stand on.
        assert!(!backing.allows_drive_surface([0.0, 0.0, 17.0], 1.0));
    }

    #[test]
    fn tolerance_is_respected_at_its_boundary() {
        let backing = RenderedDriveBacking::build(road(10.0));
        assert!(backing.allows_drive_surface([0.0, 0.0, 10.9], 1.0));
        assert!(!backing.allows_drive_surface([0.0, 0.0, 11.5], 1.0));
    }
}
