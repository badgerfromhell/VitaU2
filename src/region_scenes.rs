//! Where a stream record's scenery is wanted from, and which records a
//! camera section needs (N12, research note N12a and N12b,
//! `tools/research-next/NEXT.md` "N12 — Street X Region F").
//!
//! **The original** decides what a camera needs from the *camera section*,
//! the first `0x34152` boundary that holds it (`drivable_sections`): that
//! section's `0x34153` list names the scenes to draw, and the streamer reads
//! each directory record whose own number a list names (`0x5E5110`; a number
//! with no directory row, as `2401`, reads nothing). A record installs scenes
//! by its containers' numbers (`0x34101` header `+0x0C`,
//! `world_topology::scenery_scenes`), which are not its own: Region F's
//! `A21` (121) installs 121 and 101, its `B22` (222) only 202.
//!
//! **Region F** is two districts, A with its surroundings B and C with its
//! surroundings D (Street X 4601 to 4604 and 4605 to 4608). Each of A's four
//! drivable sections (101 to 104) lists all of A's and B's records, and the
//! four B sections (202 to 205) list only themselves. B's and D's records
//! are authored empty collision owners (their `0x34131` header reads
//! `+-FLT_MAX`), so the collision rectangle that places every other region's
//! records places none of these eight. They are scenery, and the original
//! wants them wherever a camera section lists them.
//!
//! **The port** streams by rectangle (`residency_policy`), so a record's
//! *footprint* is where the original would have it wanted: the union of the
//! boundaries of the camera sections whose lists name it (and its collision
//! rectangle where it has one). A car in district A is then inside the
//! footprint of A's four records and B's four, which the policy keeps whole,
//! as the original does; a car in C is inside C's and D's. The footprint
//! only decides what is kept resident: the collision rectangle still says
//! which record a point is in, which supplements a record owns and which
//! neighbours it resolves solids from.

use crate::drivable_sections::DrivableSections;
use crate::track_streamer::TrackStreamer;
use crate::vita_residency::VitaResidencyIndex;

/// The numbers a record answers to in a camera section's list: its own
/// directory number and the scenes it installs.
pub fn record_ids(section_number: u32, scenes: &[i32]) -> Vec<u16> {
    let mut ids: Vec<u16> = std::iter::once(i64::from(section_number))
        .chain(scenes.iter().map(|&scene| i64::from(scene)))
        .filter_map(|id| u16::try_from(id).ok())
        .collect();
    ids.dedup();
    ids
}

/// The camera sections the streamer asks for any of `ids` from
/// ([`DrivableSections::requested`]), in the lists' order.
pub fn wanting_sections(visible: &DrivableSections, ids: &[u16]) -> Vec<u16> {
    visible
        .visible
        .iter()
        .filter(|(section, _)| {
            visible
                .requested(*section)
                .iter()
                .any(|id| ids.contains(id))
        })
        .map(|(section, _)| *section)
        .collect()
}

/// The box round the boundaries of the camera sections that want `ids`:
/// `None` when no section lists them or none has a boundary.
pub fn footprint(visible: &DrivableSections, ids: &[u16]) -> Option<([f32; 2], [f32; 2])> {
    let mut low = [f32::MAX; 2];
    let mut high = [f32::MIN; 2];
    let mut found = false;
    for section in wanting_sections(visible, ids) {
        for boundary in visible
            .drivable
            .iter()
            .filter(|boundary| boundary.section == section)
        {
            for axis in 0..2 {
                low[axis] = low[axis].min(boundary.min[axis]);
                high[axis] = high[axis].max(boundary.max[axis]);
            }
            found = true;
        }
    }
    found.then_some((low, high))
}

/// Gives every record the index holds its footprint: the box round the
/// camera sections that want it, joined with its collision rectangle where
/// the header has one. Returns how many it set; a record no section lists
/// keeps its collision rectangle.
pub fn apply(
    index: &mut VitaResidencyIndex,
    directory: &TrackStreamer,
    visible: &DrivableSections,
) -> usize {
    let records: Vec<usize> = index.records().collect();
    let mut set = 0;
    for record in records {
        let Some(entry) = directory.record(record) else {
            continue;
        };
        let ids = record_ids(entry.section_number, index.scenes(record));
        let Some((mut low, mut high)) = footprint(visible, &ids) else {
            continue;
        };
        if let Some(section) = index.section(record) {
            let (collision_low, collision_high) = section.bounds();
            // An empty header (`min > max`) joins nothing.
            if collision_low[0] <= collision_high[0] && collision_low[1] <= collision_high[1] {
                for axis in 0..2 {
                    low[axis] = low[axis].min(collision_low[axis]);
                    high[axis] = high[axis].max(collision_high[axis]);
                }
            }
        }
        if index.set_footprint(record, low, high) {
            set += 1;
        }
    }
    set
}

/// The directory records the streamer asks for with the camera in `camera`
/// (`0x5E5110`, [`DrivableSections::requested`]): each record whose own
/// number the request names, in its order, once. The globals every camera
/// asks for (`Y0`, `X0` and `Z0`, 2500, 2400 and 2600) are the port's
/// auxiliary banks and are not among them.
pub fn desired_records(
    directory: &TrackStreamer,
    visible: &DrivableSections,
    camera: u16,
) -> Vec<usize> {
    let mut wanted = Vec::new();
    for id in visible.requested(camera) {
        if let Some(record) = directory
            .payload_records()
            .find(|record| record.section_number == u32::from(id))
        {
            if !wanted.contains(&record.index) {
                wanted.push(record.index);
            }
        }
    }
    wanted
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUNDLE: &str = "../nfsu2/TRACKS/L4RF.BUN";
    const STREAM: &str = "../nfsu2/TRACKS/STREAML4RF.BUN";

    fn region() -> Option<(TrackStreamer, DrivableSections, VitaResidencyIndex)> {
        let bytes = std::fs::read(BUNDLE).ok()?;
        std::fs::metadata(STREAM).ok()?;
        let directory = crate::track_streamer::parse_track_streamer(&bytes).ok()?;
        let visible = DrivableSections::parse(&bytes)?;
        let index = VitaResidencyIndex::build_range(
            &directory,
            STREAM,
            crate::track_region::STREET_X.primary.clone(),
        )
        .ok()?;
        Some((directory, visible, index))
    }

    #[test]
    fn a_records_ids_are_its_number_and_its_scenes() {
        assert_eq!(record_ids(121, &[121, 101]), [121, 101]);
        assert_eq!(record_ids(222, &[202]), [222, 202]);
        // A scene no list could name is no id.
        assert_eq!(record_ids(5, &[-1, 70_000]), [5]);
    }

    /// Region F's records install what the research census reads (29 containers:
    /// A and C two each, B and D one, `Z0` the sky's), and the camera
    /// sections want them as the lists say.
    #[test]
    fn region_f_installs_and_lists_what_the_census_reads() {
        let Some((directory, visible, index)) = region() else {
            eprintln!("skipped: no Region F files");
            return;
        };
        let installed: Vec<(usize, Vec<i32>)> = index
            .records()
            .map(|record| (record, index.scenes(record).to_vec()))
            .collect();
        let expected = [
            (5, vec![121, 101]),
            (6, vec![122, 102]),
            (7, vec![123, 103]),
            (8, vec![124, 104]),
            (9, vec![202]),
            (10, vec![203]),
            (11, vec![204]),
            (12, vec![205]),
            (13, vec![321, 301]),
            (14, vec![322, 302]),
            (15, vec![323, 303]),
            (16, vec![324, 304]),
            (17, vec![402]),
            (18, vec![403]),
            (19, vec![404]),
            (20, vec![405]),
        ];
        assert_eq!(installed, expected);
        // A's four drivable sections and B's, C's and D's: 16, each with a
        // list; the lists of A and C name the whole district.
        assert_eq!(visible.drivable.len(), 16);
        assert_eq!(visible.visible.len(), 16);
        // A's four sections are one group, asked for together: B98 (298) is
        // asked for from all four though only 101 and 102 draw it.
        assert_eq!(visible.groups.len(), 2);
        assert_eq!(visible.groups[0].members, [101, 102, 103, 104]);
        assert_eq!(visible.groups[1].members, [301, 302, 303, 304]);
        assert!(visible.groups.iter().all(|group| group.extras.is_empty()));
        for camera in 101..=104 {
            let a = desired_records(&directory, &visible, camera);
            assert_eq!(a, [5, 6, 7, 8, 9, 10, 11, 12, 21, 22, 23], "{camera}");
        }
        assert!(!visible.visible_from(103).unwrap().contains(&298));
        for camera in 301..=304 {
            let c = desired_records(&directory, &visible, camera);
            assert_eq!(c, [13, 14, 15, 16, 23, 24, 17, 18, 19, 20], "{camera}");
        }
        // B's own sections list themselves and their stream record only.
        assert_eq!(desired_records(&directory, &visible, 202), [9]);
        assert_eq!(desired_records(&directory, &visible, 405), [20]);
    }

    /// Every record has a footprint, the eight empty owners among them, and
    /// a car anywhere in a district's boundaries is inside the footprint of
    /// every record of its district and of none of the other's: the
    /// residency policy then keeps the district whole, as the original does.
    #[test]
    fn a_district_is_wanted_whole_from_inside_it() {
        let Some((directory, visible, mut index)) = region() else {
            eprintln!("skipped: no Region F files");
            return;
        };
        let empty: Vec<usize> = index
            .records()
            .filter(|&record| {
                let (low, high) = index.section(record).unwrap().bounds();
                low[0] > high[0]
            })
            .collect();
        assert_eq!(empty, [9, 10, 11, 12, 17, 18, 19, 20]);
        assert_eq!(apply(&mut index, &directory, &visible), 16);
        let district_a: Vec<usize> = (5..=12).collect();
        let district_c: Vec<usize> = (13..=20).collect();
        let inside = |record: usize, point: [f32; 2]| {
            let (low, high) = index.section(record).unwrap().footprint();
            point[0] >= low[0] && point[0] <= high[0] && point[1] >= low[1] && point[1] <= high[1]
        };
        for boundary in &visible.drivable {
            let (records, others): (&[usize], &[usize]) = match boundary.section / 100 {
                1 => (&district_a, &district_c),
                3 => (&district_c, &district_a),
                _ => continue,
            };
            for point in [
                [boundary.min[0] + 1.0, boundary.min[1] + 1.0],
                [boundary.max[0] - 1.0, boundary.max[1] - 1.0],
                [
                    (boundary.min[0] + boundary.max[0]) * 0.5,
                    (boundary.min[1] + boundary.max[1]) * 0.5,
                ],
            ] {
                for &record in records {
                    assert!(
                        inside(record, point),
                        "{} {record} {point:?}",
                        boundary.section
                    );
                }
                for &record in others {
                    assert!(
                        !inside(record, point),
                        "{} {record} {point:?}",
                        boundary.section
                    );
                }
            }
        }
        // The collision rectangle did not move: the empties still hold none.
        for &record in &empty {
            assert!(index.section(record).unwrap().bounds().0[0] > 1.0e30);
        }
        assert_eq!(index.target_record_at_position([-343.0, -180.5]), Some(6));
    }
}
