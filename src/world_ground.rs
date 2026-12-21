//! The world's ground under a point for the cars the player does not drive:
//! the racers on every mover, a race intro's cars and a struck traffic car
//! (`main.rs`'s `WorldGround`, item 160), searched as the player's wheels
//! search it (item 153).
//!
//! Every car asks `0x5E72E0` through its own ground context: the mellow
//! mover's probe (`0x598D50`) passes the mover's `+0x1C`, the belt's and
//! the traffic's fit (`0x5F49F0`) its caller's, the full mover's wheel
//! (`0x59D250`) the wheel's. So each query first runs `0x5E68D0`: the
//! drivable section holding the point, and only the collision of the
//! section it is driven over is searched (`drivable_sections`), a
//! neighbour's polygons never competing.
//!
//! Searched over every resident record's polygons, as the racers' ground was
//! until 2026-12-09, a neighbour's polygon of no stacked place is taken at
//! once at any height (`original_ground::choose`). On Short Circuit #4's
//! start straight (4014) at (-204.5, 83.0) record 118's (G24) copy of the
//! overpass at 23.96 m is not flagged, where record 123's (G29, the
//! collision of the drivable G9 holding the point) copy of it and its road
//! at 5.88 m both are: the belt's fit put two wheels on the overpass and two
//! on the road and moved the car 12 to 24 m a frame.
//!
//! With nothing found in the section's collision, or no section, every
//! resident record's polygons, as the player's wheels (ours); with nothing
//! there, the highest drive surface under the ceiling (ours, the old path's
//! faces).

use std::ops::Range;

use crate::drivable_sections::DrivableSections;
use crate::original_ground::{self, Recent};
use crate::region_geometry::{self, DriveSurfaceGrid, PhysicsTri};

/// The ground's height and its polygon's upward normal under `point`, the
/// query made from `point`'s height (`0x5E72E0`), or `None`. `recent` is the
/// car's context: its recent polygons and the boundary found last.
/// `sections` are the region's drivable sections and `span` the triangles
/// of the record holding a section's collision when it is resident.
pub fn under(
    triangles: &[PhysicsTri],
    grid: &DriveSurfaceGrid,
    recent: &mut Recent,
    sections: Option<&DrivableSections>,
    span: &dyn Fn(u16) -> Option<Range<usize>>,
    point: [f32; 3],
) -> Option<(f32, [f32; 3])> {
    let mut candidates = CANDIDATES
        .try_with(|kept| std::mem::take(&mut *kept.borrow_mut()))
        .unwrap_or_default();
    let found = under_with(
        triangles,
        grid,
        recent,
        sections,
        span,
        point,
        &mut candidates,
    );
    let _ = CANDIDATES.try_with(|kept| *kept.borrow_mut() = candidates);
    found
}

thread_local! {
    /// [`under`]'s candidates, the list kept between queries so a query
    /// makes no heap call once it has grown (ours, item 62).
    static CANDIDATES: std::cell::RefCell<Vec<usize>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn under_with(
    triangles: &[PhysicsTri],
    grid: &DriveSurfaceGrid,
    recent: &mut Recent,
    sections: Option<&DrivableSections>,
    span: &dyn Fn(u16) -> Option<Range<usize>>,
    point: [f32; 3],
    candidates: &mut Vec<usize>,
) -> Option<(f32, [f32; 3])> {
    let at = [point[0], point[1]];
    candidates.clear();
    if let Some(indices) = grid.cells.get(&region_geometry::fine_cell(at)) {
        candidates.extend_from_slice(indices);
    }
    if let Some(indices) = grid.coarse_cells.get(&region_geometry::coarse_cell(at)) {
        candidates.extend_from_slice(indices);
    }
    candidates.extend_from_slice(&grid.global_triangles);
    candidates.sort_unstable();
    candidates.dedup();
    let within = sections
        .and_then(|sections| {
            sections
                .at_from(&mut recent.boundary, at)
                .map(|drivable| sections.collision_section(drivable))
        })
        .and_then(span);
    let chosen =
        original_ground::choose_within(recent, triangles, candidates, point, within.clone())
            .or_else(|| {
                within
                    .is_some()
                    .then(|| original_ground::choose(recent, triangles, candidates, point))
                    .flatten()
            })
            .map(|ground| (ground.triangle, ground.height))
            .or_else(|| {
                candidates
                    .iter()
                    .filter_map(|&index| {
                        let triangle = triangles.get(index)?;
                        if !triangle.drive_surface {
                            return None;
                        }
                        let height = crate::surface_height::triangle_height_at_xy(&triangle.p, at)?;
                        (height <= point[2] + original_ground::CEILING).then_some((index, height))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1))
            });
    let (index, height) = chosen?;
    let p = &triangles.get(index)?.p;
    let mut normal = crate::vecmath::normalize(crate::vecmath::cross(
        [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]],
        [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]],
    ));
    if normal[2] < 0.0 {
        normal = [-normal[0], -normal[1], -normal[2]];
    }
    Some((height, normal))
}

/// `0x604740`'s test at a car's place `at` (`no_ground`): the grid of the
/// section the drivable section holding it is driven over attached
/// (`0x5E68D0`, as [`loaded`]), whether no ground polygon of that grid holds
/// the place, a metre east of it or a metre north of it at any height
/// (`0x5E7E80`: `0x5E72E0` from [`no_ground::ANY_HEIGHT`], in the car's own
/// context, the polygon found taken into its recent list as the original's
/// query takes it). False with no grid attached: out of every drivable
/// section, without the region's sections or with the section's collision
/// not resident. No fallback is searched: not every resident record's
/// polygons nor a drawn surface, which `under` takes (ours).
///
/// [`no_ground::ANY_HEIGHT`]: crate::no_ground::ANY_HEIGHT
pub fn off_every_polygon(
    triangles: &[PhysicsTri],
    grid: &DriveSurfaceGrid,
    recent: &mut Recent,
    sections: Option<&DrivableSections>,
    span: &dyn Fn(u16) -> Option<Range<usize>>,
    at: [f32; 2],
) -> bool {
    probing(
        triangles,
        grid,
        recent,
        sections,
        span,
        at,
        &mut |attached, found| crate::no_ground::off_every_polygon(attached, found, at),
    )
}

/// `0x5E7E80` alone at `at` (`0x6012B0`'s test of the place a traffic car
/// left, `no_ground`): with the section's grid attached as
/// [`off_every_polygon`] attaches it, whether a ground polygon of it holds
/// the place at any height. False with no grid attached.
pub fn polygon_at(
    triangles: &[PhysicsTri],
    grid: &DriveSurfaceGrid,
    recent: &mut Recent,
    sections: Option<&DrivableSections>,
    span: &dyn Fn(u16) -> Option<Range<usize>>,
    at: [f32; 2],
) -> bool {
    probing(
        triangles,
        grid,
        recent,
        sections,
        span,
        at,
        &mut |attached, found| attached && found(at),
    )
}

/// The section's grid attached at `at` and `test` given whether it is and
/// `0x5E7E80` in it.
fn probing(
    triangles: &[PhysicsTri],
    grid: &DriveSurfaceGrid,
    recent: &mut Recent,
    sections: Option<&DrivableSections>,
    span: &dyn Fn(u16) -> Option<Range<usize>>,
    at: [f32; 2],
    test: &mut dyn FnMut(bool, &mut dyn FnMut([f32; 2]) -> bool) -> bool,
) -> bool {
    let within = sections.and_then(|sections| {
        sections
            .at_from(&mut recent.boundary, at)
            .map(|drivable| sections.collision_section(drivable))
            .and_then(span)
    });
    let attached = within.is_some();
    let mut candidates = CANDIDATES
        .try_with(|kept| std::mem::take(&mut *kept.borrow_mut()))
        .unwrap_or_default();
    let mut found = |probe: [f32; 2]| {
        candidates.clear();
        if let Some(indices) = grid.cells.get(&region_geometry::fine_cell(probe)) {
            candidates.extend_from_slice(indices);
        }
        if let Some(indices) = grid.coarse_cells.get(&region_geometry::coarse_cell(probe)) {
            candidates.extend_from_slice(indices);
        }
        candidates.extend_from_slice(&grid.global_triangles);
        candidates.sort_unstable();
        candidates.dedup();
        original_ground::choose_within(
            recent,
            triangles,
            &candidates,
            [probe[0], probe[1], crate::no_ground::ANY_HEIGHT],
            within.clone(),
        )
        .is_some()
    };
    let answer = test(attached, &mut found);
    let _ = CANDIDATES.try_with(|kept| *kept.borrow_mut() = candidates);
    answer
}

/// `0x5E72E0` as the original asks it from a car's own point (`0x5ECBA0`,
/// `no_ground::under_the_ground`): the grid of the section the drivable
/// section holding the point is driven over attached (`0x5E68D0`), the
/// height of the ground polygon of that grid the query takes from the
/// point's height (its ceiling a metre over it, `original_ground::CEILING`),
/// in the car's own context. None with no grid attached or no polygon
/// found; no fallback is searched (the resident records' polygons and the
/// drawn surfaces [`under`] takes are ours).
pub fn original_height(
    triangles: &[PhysicsTri],
    grid: &DriveSurfaceGrid,
    recent: &mut Recent,
    sections: Option<&DrivableSections>,
    span: &dyn Fn(u16) -> Option<Range<usize>>,
    point: [f32; 3],
) -> Option<f32> {
    let at = [point[0], point[1]];
    let within = sections.and_then(|sections| {
        sections
            .at_from(&mut recent.boundary, at)
            .map(|drivable| sections.collision_section(drivable))
            .and_then(span)
    })?;
    let mut candidates = CANDIDATES
        .try_with(|kept| std::mem::take(&mut *kept.borrow_mut()))
        .unwrap_or_default();
    candidates.clear();
    if let Some(indices) = grid.cells.get(&region_geometry::fine_cell(at)) {
        candidates.extend_from_slice(indices);
    }
    if let Some(indices) = grid.coarse_cells.get(&region_geometry::coarse_cell(at)) {
        candidates.extend_from_slice(indices);
    }
    candidates.extend_from_slice(&grid.global_triangles);
    candidates.sort_unstable();
    candidates.dedup();
    let found = original_ground::choose_within(recent, triangles, &candidates, point, Some(within))
        .map(|ground| ground.height);
    let _ = CANDIDATES.try_with(|kept| *kept.borrow_mut() = candidates);
    found
}

/// Whether the drive geometry at a car's place is loaded, as `0x5F6CD0`
/// asks each update (the car's `+0x5C0`): `0x5E68D0` at its place (`+0x60`)
/// attaches the collision grid of the section the drivable section holding
/// it is driven over, and the geometry is loaded when one is attached
/// (`ctx+0x08`), a polygon under the place or not. A crack in the collision
/// is loaded ground: on 4014's start straight at (-267.9, 85.7) the
/// original's query finds nothing in G36's grid either
/// (`tools/research-run95/ground.py query -267.93 85.72 10.1`), and the
/// racers that asked for a polygon there went onto the belt. Out of every
/// drivable section, none. `None` without the region's sections.
pub fn loaded(
    recent: &mut Recent,
    sections: Option<&DrivableSections>,
    span: &dyn Fn(u16) -> Option<Range<usize>>,
    point: [f32; 3],
) -> Option<bool> {
    let sections = sections?;
    Some(
        sections
            .at_from(&mut recent.boundary, [point[0], point[1]])
            .map(|drivable| sections.collision_section(drivable))
            .and_then(span)
            .is_some(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square, counter-clockwise from above, at height `z`, as the cook's
    /// two triangles with the polygon's flags.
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

    /// The overpass of Short Circuit #4's start straight (4014): record
    /// 118's copy of the deck at 23.96 m not flagged, record 123's copy and
    /// its road at 5.88 m flagged stacked, and the point in the drivable
    /// section whose collision is record 123's. Over every record the deck
    /// is taken at once; over the section's own, the road, as the original
    /// (`tools/research-run95/ground.py query -204.5 83.0 8.2`: G29, 5.876).
    /// The section is kept in the context and taken again; out of every
    /// section, every record's.
    #[test]
    fn a_racer_stands_on_its_sections_road_under_a_neighbours_deck() {
        let mut triangles = Vec::new();
        triangles.extend(square(23.957, 0x0001, 10.0));
        triangles.extend(square(23.957, 0x0101, 10.0));
        triangles.extend(square(5.876, 0x1101, 10.0));
        let mut grid = DriveSurfaceGrid::default();
        for index in 0..triangles.len() {
            grid.global_triangles.push(index);
        }
        // Drivable G9 (709) over G29's collision (729), and G4 (704), whose
        // collision is G24's, beside it.
        let boundary = |section: u16, x0: f32, x1: f32| crate::drivable_sections::Boundary {
            section,
            min: [x0, -5.0],
            max: [x1, 5.0],
            points: vec![[x0, -5.0], [x1, -5.0], [x1, 5.0], [x0, 5.0]],
        };
        let sections = DrivableSections {
            offset: 20,
            drivable: vec![boundary(704, -40.0, -20.0), boundary(709, -20.0, 20.0)],
            ..DrivableSections::default()
        };
        let span = |section: u16| match section {
            724 => Some(0..2),
            729 => Some(2..6),
            _ => None,
        };
        let point = [1.0, 2.0, 8.2];
        let mut every = Recent::default();
        let (height, normal) = under(&triangles, &grid, &mut every, None, &span, point).unwrap();
        assert!((height - 23.957).abs() < 1e-3, "{height}");
        assert!(normal[2] > 0.99);
        let mut own = Recent::default();
        let (height, _) =
            under(&triangles, &grid, &mut own, Some(&sections), &span, point).unwrap();
        assert!((height - 5.876).abs() < 1e-3, "{height}");
        assert_eq!(own.boundary, Some(1));
        // A step on, from the recent road.
        let (height, _) = under(
            &triangles,
            &grid,
            &mut own,
            Some(&sections),
            &span,
            [1.5, 2.0, 8.1],
        )
        .unwrap();
        assert!((height - 5.876).abs() < 1e-3, "{height}");
        // A recent deck of the neighbour's is passed over in the section.
        let mut held = every;
        let (height, _) =
            under(&triangles, &grid, &mut held, Some(&sections), &span, point).unwrap();
        assert!((height - 5.876).abs() < 1e-3, "{height}");
        // Outside every boundary, every record's.
        let (height, _) = under(
            &triangles,
            &grid,
            &mut Recent::default(),
            Some(&sections),
            &span,
            [1.0, 8.0, 8.2],
        )
        .unwrap();
        assert!((height - 23.957).abs() < 1e-3, "{height}");
        // A section whose record is not resident: every record's.
        let (height, _) = under(
            &triangles,
            &grid,
            &mut Recent::default(),
            Some(&sections),
            &|_| None,
            point,
        )
        .unwrap();
        assert!((height - 23.957).abs() < 1e-3, "{height}");
        // The context forgotten with its polygons (a race's restart).
        own.clear();
        assert!(own.is_empty());
        assert_eq!(own.boundary, None);
    }

    /// A crack in a resident section's collision is loaded ground
    /// (`0x5F6CD0`: a grid attached, a polygon under the place or not); a
    /// section whose record is not resident is not, nor a place outside
    /// every drivable section; without the sections, no answer.
    #[test]
    fn loaded_ground_is_the_sections_grid_not_a_polygon() {
        let road = square(5.0, 0x1001, 2.0);
        let mut grid = DriveSurfaceGrid::default();
        grid.global_triangles.extend([0, 1]);
        let sections = DrivableSections {
            offset: 20,
            drivable: vec![crate::drivable_sections::Boundary {
                section: 716,
                min: [-10.0, -10.0],
                max: [10.0, 10.0],
                points: vec![[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]],
            }],
            ..DrivableSections::default()
        };
        let resident = |section: u16| (section == 736).then_some(0..2);
        let crack = [6.0, 0.0, 5.3];
        let mut recent = Recent::default();
        assert_eq!(
            under(&road, &grid, &mut recent, Some(&sections), &resident, crack),
            None
        );
        assert_eq!(
            loaded(&mut recent, Some(&sections), &resident, crack),
            Some(true)
        );
        assert_eq!(
            loaded(&mut recent, Some(&sections), &|_| None, crack),
            Some(false)
        );
        assert_eq!(
            loaded(&mut recent, Some(&sections), &resident, [20.0, 0.0, 5.3]),
            Some(false)
        );
        assert_eq!(loaded(&mut recent, None, &resident, crack), None);
    }

    /// `0x604740`'s probes: a road 4 m square, its section's grid resident.
    /// On it, at its edge or a metre short of it (a probe a metre east or
    /// north on it) the car stays; a building block past it (all three
    /// probes off) asks the reset at any height, a deck far over it
    /// included; out of every section, with the record not resident or
    /// without the sections, nothing is asked. The polygon a probe found
    /// joins the car's recent list.
    #[test]
    fn a_car_is_off_every_polygon_only_where_its_sections_grid_holds_none() {
        let mut road = square(5.0, 0x1001, 2.0).to_vec();
        // A neighbour's record's polygon over the block: not the section's.
        road.extend(square(30.0, 0x1001, 50.0));
        let mut grid = DriveSurfaceGrid::default();
        grid.global_triangles.extend([0, 1, 2, 3]);
        let sections = DrivableSections {
            offset: 20,
            drivable: vec![crate::drivable_sections::Boundary {
                section: 716,
                min: [-10.0, -10.0],
                max: [10.0, 10.0],
                points: vec![[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]],
            }],
            ..DrivableSections::default()
        };
        let resident = |section: u16| (section == 736).then_some(0..2);
        let off = |at: [f32; 2], recent: &mut Recent| {
            off_every_polygon(&road, &grid, recent, Some(&sections), &resident, at)
        };
        let mut recent = Recent::default();
        assert!(!off([0.0, 0.0], &mut recent));
        assert_eq!(recent.len(), 1);
        assert!(!off([2.0, 2.0], &mut recent));
        assert!(!off([-2.5, 0.0], &mut Recent::default()));
        assert!(!off([0.0, -2.5], &mut Recent::default()));
        assert!(off([6.0, 0.0], &mut Recent::default()));
        assert!(off([-2.5, -2.5], &mut Recent::default()));
        // Out of every section: no grid, nothing asked.
        assert!(!off([20.0, 0.0], &mut Recent::default()));
        assert!(!off_every_polygon(
            &road,
            &grid,
            &mut Recent::default(),
            Some(&sections),
            &|_| None,
            [6.0, 0.0],
        ));
        assert!(!off_every_polygon(
            &road,
            &grid,
            &mut Recent::default(),
            None,
            &resident,
            [6.0, 0.0],
        ));
    }

    /// `0x5ECBA0`'s query from a car's centre (`original_height`): a road
    /// whose polygon is not stacked is taken at any height, over the point
    /// or under it; at a stacked place the highest polygon under the
    /// point's ceiling (a metre over it), a deck over a car on the road
    /// beneath left out; out of every section or the record not resident,
    /// none, nor any fallback.
    #[test]
    fn the_originals_query_from_a_cars_centre_takes_its_sections_polygon() {
        let mut road = square(5.0, 0x1001, 4.0).to_vec();
        let mut grid = DriveSurfaceGrid::default();
        grid.global_triangles.extend([0, 1]);
        let sections = DrivableSections {
            offset: 20,
            drivable: vec![crate::drivable_sections::Boundary {
                section: 716,
                min: [-10.0, -10.0],
                max: [10.0, 10.0],
                points: vec![[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]],
            }],
            ..DrivableSections::default()
        };
        let resident = |section: u16| (section == 736).then_some(0..2);
        let height = |triangles: &[PhysicsTri],
                      grid: &DriveSurfaceGrid,
                      span: &dyn Fn(u16) -> Option<Range<usize>>,
                      point: [f32; 3]| {
            original_height(
                triangles,
                grid,
                &mut Recent::default(),
                Some(&sections),
                span,
                point,
            )
        };
        assert_eq!(height(&road, &grid, &resident, [0.0, 0.0, 5.5]), Some(5.0));
        assert_eq!(height(&road, &grid, &resident, [0.0, 0.0, 4.5]), Some(5.0));
        assert_eq!(
            height(&road, &grid, &resident, [0.0, 0.0, -30.0]),
            Some(5.0)
        );
        assert_eq!(height(&road, &grid, &resident, [6.0, 0.0, 4.5]), None);
        assert_eq!(height(&road, &grid, &|_| None, [0.0, 0.0, 4.5]), None);
        assert_eq!(height(&road, &grid, &resident, [20.0, 0.0, 4.5]), None);
        // A stacked place: a road at 5 and a deck at 10, both flagged.
        road = square(5.0, 0x1101, 4.0).to_vec();
        road.extend(square(10.0, 0x1101, 4.0));
        grid.global_triangles.extend([2, 3]);
        let both = |section: u16| (section == 736).then_some(0..4);
        assert_eq!(height(&road, &grid, &both, [0.0, 0.0, 5.5]), Some(5.0));
        assert_eq!(height(&road, &grid, &both, [0.0, 0.0, 10.5]), Some(10.0));
        // Under both, the second pass takes the highest.
        assert_eq!(height(&road, &grid, &both, [0.0, 0.0, 2.0]), Some(10.0));
    }
}
