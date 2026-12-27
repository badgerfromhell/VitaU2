//! The original's ground under a wheel (route A, item 132): `0x5E72E0`'s
//! choice among the collision polygons over a point, which `0x59D250` asks
//! for each wheel, run over the original's triangles the drive grid holds
//! when the ground is the original's (`region_geometry::original_ground`).
//!
//! The query: the four polygons chosen last are tried first, then the
//! grid's polygons under the point, in their order. A polygon not of a
//! stacked place (its flags' high byte without `0x01`) with the point inside
//! it is the ground at once, at any height. Of a stacked place's, the highest
//! at or under the ceiling, the point's height and a metre, wins, and one
//! within four metres of the ceiling is taken at once unless its byte has
//! `0x40`, which also keeps it out of the recent four. With nothing under the
//! ceiling, the highest at all. The polygon's own plane gives the height;
//! the point inside is the polygon's edges' crosses all below zero,
//! counter-clockwise from above being up (`0x5D3330`).

use crate::region_geometry::{is_original_ground, PhysicsTri, Triangles};

/// `0x784250`: the ceiling over the point's own height, metres.
pub const CEILING: f32 = 1.0;
/// `0x7844F8`: how far under the ceiling a stacked polygon is taken at once.
pub const WINDOW: f32 = 4.0;
/// The flags' high byte's `0x01` (the plane's `+0x0A`): a stacked place's
/// polygon, weighed by height.
pub const STACKED: u16 = 0x0100;
/// The byte's `0x40`: never taken before the list is done, never recent.
pub const UNCACHED: u16 = 0x4000;
/// The recent polygons tried first (`this+0x2C0`, the count `+0x2BC`).
pub const RECENT: usize = 4;

/// The polygons chosen last, the newest first, and the drivable section's
/// boundary found last: what a car's ground context keeps between its
/// queries (`ctx+0x2C0` and `+0x14`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    triangles: [usize; RECENT],
    count: usize,
    /// The boundary found last, an index into
    /// `DrivableSections::drivable`, tried first (`0x5DB850` keeps the one
    /// it finds at its list's front); `world_ground` keeps it.
    pub boundary: Option<usize>,
}

impl Recent {
    pub fn clear(&mut self) {
        self.count = 0;
        self.boundary = None;
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn take(&mut self, triangle: usize) {
        let at = self.triangles[..self.count]
            .iter()
            .position(|&held| held == triangle);
        let end = match at {
            Some(at) => at,
            None => {
                self.count = (self.count + 1).min(RECENT);
                self.count - 1
            }
        };
        self.triangles.copy_within(0..end, 1);
        self.triangles[0] = triangle;
    }
}

/// The ground chosen: its triangle and its height at the point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub triangle: usize,
    pub height: f32,
}

/// How a triangle's edges see a point from above: `None` outside, else
/// whether strictly inside (every cross below zero) rather than on an edge.
/// Counter-clockwise is up; a triangle facing down holds no point. The
/// original tests the whole polygon, so a quad's diagonal is inside it there
/// and an edge here; only a point exactly on it can tell (ours).
fn inside(p: &[[f32; 3]; 3], point: [f32; 2]) -> Option<bool> {
    let mut most = f32::NEG_INFINITY;
    for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
        let c = (b[1] - a[1]) * (point[0] - a[0]) - (point[1] - a[1]) * (b[0] - a[0]);
        most = most.max(c);
    }
    (most <= 0.0).then_some(most < 0.0)
}

/// The triangle's plane's height over a point (`-(nx x + ny y - d) / nz`).
fn height(p: &[[f32; 3]; 3], point: [f32; 2]) -> Option<f32> {
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    if n[2].abs() < 1e-9 {
        return None;
    }
    let d = n[0] * p[0][0] + n[1] * p[0][1] + n[2] * p[0][2];
    Some((d - n[0] * point[0] - n[1] * point[1]) / n[2])
}

/// One candidate's test: the point inside and the plane's height there. A
/// quad's height is its `v0, v1, v2` plane (N26 c, `n26_kerb_spec.json`:
/// "not two rendered triangles"), so the cook's second triangle of a quad
/// (`v0, v2, v3`, the one after `v0, v1, v2` of the same polygon) takes its
/// first's plane; where a quad is not flat the two differ across its
/// diagonal, a step a wheel at rest on a kerb could rock over (item 145).
fn test(
    triangles: &(impl Triangles + ?Sized),
    index: usize,
    point: [f32; 2],
) -> Option<(bool, f32, u16)> {
    let triangle = triangles.get(index)?;
    if !is_original_ground(triangle) {
        return None;
    }
    let strict = inside(&triangle.p, point)?;
    let plane = index
        .checked_sub(1)
        .and_then(|before| triangles.get(before))
        .filter(|first| quad_halves(first, triangle))
        .map_or(&triangle.p, |first| &first.p);
    Some((strict, height(plane, point)?, triangle.collision_flags))
}

/// Whether `second` is the cook's `v0, v2, v3` half of the quad whose
/// `v0, v1, v2` half is `first` (`world_collision`'s split): the same
/// polygon's surface, flags and source, `v0` shared and `first`'s `v2` its
/// `v1`.
fn quad_halves(first: &PhysicsTri, second: &PhysicsTri) -> bool {
    is_original_ground(first)
        && first.collision_surface == second.collision_surface
        && first.collision_flags == second.collision_flags
        && first.collision_source == second.collision_source
        && first.p[0] == second.p[0]
        && first.p[2] == second.p[1]
}

/// `0x5E72E0` at `point`, its height `point[2]`: the recent polygons, then
/// `candidates` in their order (the grid's, ascending, as the original's
/// cells list theirs). Takes the chosen polygon into `recent` unless it is
/// [`UNCACHED`]. `None` when no polygon lies under the point.
pub fn choose(
    recent: &mut Recent,
    triangles: &(impl Triangles + ?Sized),
    candidates: &[usize],
    point: [f32; 3],
) -> Option<Ground> {
    choose_within(recent, triangles, candidates, point, None)
}

/// [`choose`] over one section's collision only: the original's query
/// searches the grid of the section the drivable section holding the point
/// is driven over (`0x5E68D0`, `drivable_sections`, item 153), so a
/// neighbour's polygon under a stacked road never competes. `within` is
/// that section's span of the triangles; the recent polygons outside it are
/// passed over too.
pub fn choose_within(
    recent: &mut Recent,
    triangles: &(impl Triangles + ?Sized),
    candidates: &[usize],
    point: [f32; 3],
    within: Option<std::ops::Range<usize>>,
) -> Option<Ground> {
    let allowed = |index: usize| within.as_ref().is_none_or(|range| range.contains(&index));
    let at = [point[0], point[1]];
    let ceiling = point[2] + CEILING;
    for slot in 0..recent.count {
        let index = recent.triangles[slot];
        if !allowed(index) {
            continue;
        }
        let Some((strict, height, flags)) = test(triangles, index, at) else {
            continue;
        };
        if strict && (flags & STACKED == 0 || (height <= ceiling && ceiling - height < WINDOW)) {
            recent.take(index);
            return Some(Ground {
                triangle: index,
                height,
            });
        }
    }
    let mut ceiling = ceiling;
    for _pass in 0..2 {
        let mut best: Option<(Ground, u16)> = None;
        for &index in candidates.iter().filter(|&&index| allowed(index)) {
            let Some((strict, height, flags)) = test(triangles, index, at) else {
                continue;
            };
            let ground = Ground {
                triangle: index,
                height,
            };
            if flags & STACKED == 0 && strict {
                best = Some((ground, flags));
                break;
            }
            if best.is_none_or(|(held, _)| held.height < height) && height <= ceiling {
                best = Some((ground, flags));
                if flags & UNCACHED == 0 && ceiling - height < WINDOW {
                    break;
                }
            }
        }
        if let Some((ground, flags)) = best {
            if flags & UNCACHED == 0 {
                recent.take(ground.triangle);
            }
            return Some(ground);
        }
        ceiling = f32::MAX;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quad bent along its diagonal: its second half answers with the
    /// first half's plane, as the original's polygon does (N26 c).
    #[test]
    fn a_bent_quads_second_half_takes_the_first_halfs_plane() {
        let quad = [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.2],
        ];
        let make = |p: [[f32; 3]; 3]| PhysicsTri {
            p,
            original_collision: true,
            collision_flags: 0x1001,
            ..PhysicsTri::inert()
        };
        let triangles = vec![
            make([quad[0], quad[1], quad[2]]),
            make([quad[0], quad[2], quad[3]]),
        ];
        // In the second half, near v3: the first half's plane is flat at 0.
        let (strict, h, _) = test(&triangles, 1, [0.2, 1.6]).expect("inside");
        assert!(strict);
        assert!(h.abs() < 1e-6, "{h}");
        // Alone, the second half would rise toward v3.
        let alone = [triangles[1].clone()];
        let (_, h, _) = test(&alone, 0, [0.2, 1.6]).expect("inside");
        assert!(h > 0.1, "{h}");
    }

    /// A square, counter-clockwise from above, at height `z`, as two of the
    /// cook's triangles (`0, 1, 2` and `0, 2, 3`) with the polygon's flags.
    fn square(z: f32, flags: u16, half: f32) -> [PhysicsTri; 2] {
        let corner = |x: f32, y: f32| [x, y, z];
        let quad = [
            corner(-half, -half),
            corner(half, -half),
            corner(half, half),
            corner(-half, half),
        ];
        let make = |p: [[f32; 3]; 3]| PhysicsTri {
            p,
            original_collision: true,
            collision_flags: flags,
            ..PhysicsTri::inert()
        };
        [
            make([quad[0], quad[1], quad[2]]),
            make([quad[0], quad[2], quad[3]]),
        ]
    }

    /// Run 0104's mark 4 (item 153): record 118's floor at -0.09 m, not
    /// flagged, lies under record 275's road at 9.89 and floor at -0.09,
    /// both flagged stacked. Over every record's polygons the unflagged
    /// floor wins at once, 10 m under the road; over the section's own,
    /// as the original searches, the road.
    #[test]
    fn a_neighbours_floor_does_not_take_a_stacked_road() {
        let mut triangles = Vec::new();
        triangles.extend(square(-0.09, 0x1001, 10.0));
        triangles.extend(square(9.89, 0x0101, 10.0));
        triangles.extend(square(-0.09, 0x1101, 10.0));
        let all: Vec<usize> = (0..triangles.len()).collect();
        let point = [1.0, 2.0, 10.3];
        let anywhere = choose(&mut Recent::default(), &triangles, &all, point).unwrap();
        assert!(anywhere.height < 0.0);
        let own =
            choose_within(&mut Recent::default(), &triangles, &all, point, Some(2..6)).unwrap();
        assert!((own.height - 9.89).abs() < 1e-3, "{}", own.height);
        // A recent polygon of the neighbour is passed over as well.
        let mut recent = Recent::default();
        recent.take(0);
        let held = choose_within(&mut recent, &triangles, &all, point, Some(2..6)).unwrap();
        assert!((held.height - 9.89).abs() < 1e-3);
    }

    /// Record 139's shortcut (item 132, `surfaceprobe` at (-1037, -1403)): a
    /// roof at 32.2 m (flags `0x4101`), the drive-through's floor at 20.47
    /// (`0x1101`) and the yard's road at 13.77 (`0x1101`), all of a stacked
    /// place. A wheel on the floor stands on it, under the roof; one in the
    /// yard on the yard; one on the roof only from over it.
    #[test]
    fn a_stacked_place_takes_the_highest_under_the_ceiling() {
        let mut triangles = Vec::new();
        triangles.extend(square(32.2, 0x4101, 10.0));
        triangles.extend(square(20.47, 0x1101, 10.0));
        triangles.extend(square(13.77, 0x1101, 10.0));
        let all: Vec<usize> = (0..triangles.len()).collect();
        let mut recent = Recent::default();
        let on_floor = choose(&mut recent, &triangles, &all, [1.0, 2.0, 20.9]).unwrap();
        assert!((on_floor.height - 20.47).abs() < 1e-4);
        assert_eq!(recent.len(), 1);
        let mut fresh = Recent::default();
        let in_yard = choose(&mut fresh, &triangles, &all, [1.0, 2.0, 14.2]).unwrap();
        assert!((in_yard.height - 13.77).abs() < 1e-4);
        // Kept: the floor again from the recent list, a step later.
        let again = choose(&mut recent, &triangles, &all, [1.5, 2.0, 20.8]).unwrap();
        assert!((again.height - 20.47).abs() < 1e-4);
        // Over the roof the ceiling takes it in; never kept.
        let mut above = Recent::default();
        let roof = choose(&mut above, &triangles, &all, [1.0, 2.0, 32.5]).unwrap();
        assert!((roof.height - 32.2).abs() < 1e-4);
        assert!(above.is_empty());
        // Under everything, the highest at all.
        let mut under = Recent::default();
        let lowest = choose(&mut under, &triangles, &all, [1.0, 2.0, 5.0]).unwrap();
        assert!((lowest.height - 32.2).abs() < 1e-4);
    }

    /// A polygon of no stacked place is the ground at once, whatever its
    /// height, and in the grid's order; a point off every polygon has none,
    /// and a face turned down holds nothing.
    #[test]
    fn a_single_place_is_the_ground_at_once() {
        let mut triangles = Vec::new();
        triangles.extend(square(3.0, 0x1001, 10.0));
        triangles.extend(square(0.0, 0x1101, 10.0));
        let all: Vec<usize> = (0..triangles.len()).collect();
        let mut recent = Recent::default();
        let ground = choose(&mut recent, &triangles, &all, [1.0, 3.0, 0.2]).unwrap();
        assert!((ground.height - 3.0).abs() < 1e-4, "{ground:?}");
        assert_eq!(
            choose(&mut Recent::default(), &triangles, &all, [50.0, 1.0, 0.2]),
            None
        );
        let mut down = square(1.0, 0x1001, 10.0);
        for triangle in &mut down {
            triangle.p.swap(1, 2);
        }
        let down: Vec<PhysicsTri> = down.into();
        assert_eq!(
            choose(&mut Recent::default(), &down, &[0, 1], [1.0, 1.0, 1.5]),
            None
        );
    }

    /// Walls and skirts are no ground (`+3 & 0x0A`), nor is an upright face.
    #[test]
    fn walls_are_no_ground() {
        let mut triangles = Vec::new();
        triangles.extend(square(1.0, 0x1214, 10.0));
        triangles.extend(square(2.0, 0x0801, 10.0));
        let all: Vec<usize> = (0..triangles.len()).collect();
        assert_eq!(
            choose(&mut Recent::default(), &triangles, &all, [1.0, 1.0, 1.5]),
            None
        );
    }

    /// The recent four, newest first, the oldest let go.
    #[test]
    fn the_recent_four_keep_the_newest() {
        let mut recent = Recent::default();
        for index in [7, 8, 9, 10, 11, 9] {
            recent.take(index);
        }
        assert_eq!(recent.len(), 4);
        assert_eq!(recent.triangles, [9, 11, 10, 8]);
    }
}
