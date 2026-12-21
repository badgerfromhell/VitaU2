//! The world the runtime drives (item 80): Bayview, Region A, which free
//! roam is, or Region G, which holds the tuning's test tracks
//! (`tools/research-dyno/DYNO.md` 6). One region is resident at a time,
//! chosen when the runtime starts: a Test Run starts it again in Region G and
//! quitting starts it again in Bayview (`boot_request`), as the original
//! loads the other world behind its loading screen (`0x5309E0`).
//!
//! Both regions share one format, so the parsers and the cook take either;
//! what differs is here. A region's primary records are its world sections,
//! the directory records that carry a topology header (`regionrecords`):
//! Bayview's 255 are records 26 to 280, Region G's 26 are 6 to 31, `A21`
//! (the speedway, where all four test tracks and the dyno stand) and the
//! `R` and `S` sections of its other tracks.

use std::ops::RangeInclusive;

/// A region's files and records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// `L4RA`, `L4RG`.
    pub name: &'static str,
    /// Its bundle and stream on the card.
    pub bundle: &'static str,
    pub stream: &'static str,
    /// Its routes' folder under the game's root.
    pub routes: &'static str,
    /// Its world sections' directory records.
    pub primary: RangeInclusive<usize>,
    /// Whether some of its records are wanted from the camera sections
    /// that list them rather than from their collision rectangles
    /// (`region_scenes`): Region F's, whose B and D records have none.
    pub scene_footprints: bool,
}

/// Bayview, read from the tree's `TRACKS/` like every other region (a
/// ruling of 2026-12-03). The first builds read a hand-copied pair at the
/// card's root, which only builds before this one still open; no cook or
/// boot index keys on the path.
pub const BAYVIEW: Region = Region {
    name: "L4RA",
    bundle: "ux0:data/nfsu2/TRACKS/L4RA.BUN",
    stream: "ux0:data/nfsu2/TRACKS/STREAML4RA.BUN",
    routes: "TRACKS/ROUTESL4RA",
    primary: 26..=280,
    scene_footprints: false,
};

/// Region G (`Location4\RegionG`), the test tracks' world.
pub const TEST_TRACKS: Region = Region {
    name: "L4RG",
    bundle: "ux0:data/nfsu2/TRACKS/L4RG.BUN",
    stream: "ux0:data/nfsu2/TRACKS/STREAML4RG.BUN",
    routes: "TRACKS/ROUTESL4RG",
    primary: 6..=31,
    scene_footprints: false,
};

/// Region B (`Location4\RegionB`), the city's drag strips (4201 to 4223,
/// R1): its fifteen world sections, records 5 to 19 (`regionrecords`).
pub const DRAG_STRIPS: Region = Region {
    name: "L4RB",
    bundle: "ux0:data/nfsu2/TRACKS/L4RB.BUN",
    stream: "ux0:data/nfsu2/TRACKS/STREAML4RB.BUN",
    routes: "TRACKS/ROUTESL4RB",
    primary: 5..=19,
    scene_footprints: false,
};

/// Region C (`Location4\RegionC`), the vacant lots' and the stadium's drift
/// tracks (4301 to 4315, R1): its 24 world sections, records 5 to 28.
pub const DRIFT_LOTS: Region = Region {
    name: "L4RC",
    bundle: "ux0:data/nfsu2/TRACKS/L4RC.BUN",
    stream: "ux0:data/nfsu2/TRACKS/STREAML4RC.BUN",
    routes: "TRACKS/ROUTESL4RC",
    primary: 5..=28,
    scene_footprints: false,
};

/// Region F (`Location4\RegionF`), Street X's eight tracks (4601 to 4608,
/// N12): its sixteen world sections, records 5 to 20. Eight of them (`B22`
/// to `B25`, `D22` to `D25`) are authored empty collision owners, their
/// topology header reading `+-FLT_MAX` bounds, and carry scenery alone;
/// the other eight (`A21` to `A24`, `C21` to `C24`) hold the playable
/// ground. Records 1 to 4 are the region's resources and 21 to 24 its
/// panoramas.
pub const STREET_X: Region = Region {
    name: "L4RF",
    bundle: "ux0:data/nfsu2/TRACKS/L4RF.BUN",
    stream: "ux0:data/nfsu2/TRACKS/STREAML4RF.BUN",
    routes: "TRACKS/ROUTESL4RF",
    primary: 5..=20,
    scene_footprints: true,
};

/// Region D (`Location4\RegionD`), the organic drags (4401, 4402 and 4404,
/// N13): a second city, Bayview remade for the career's street drags, its
/// 255 world sections records 38 to 292 (`regionrecords`). Eight of the
/// career's 34 drags (stages 2 to 5, two of them sponsors') and three of
/// Quick Race's ten drag tracks are raced here (a ruling of 2026-12-03:
/// part of the game and used, so held).
pub const ORGANIC_DRAGS: Region = Region {
    name: "L4RD",
    bundle: "ux0:data/nfsu2/TRACKS/L4RD.BUN",
    stream: "ux0:data/nfsu2/TRACKS/STREAML4RD.BUN",
    routes: "TRACKS/ROUTESL4RD",
    primary: 38..=292,
    scene_footprints: false,
};

impl Region {
    /// How many world sections it has.
    pub fn sections(&self) -> usize {
        self.primary.end() + 1 - self.primary.start()
    }

    /// Whether this is Bayview, free roam's world.
    pub fn is_bayview(&self) -> bool {
        self.name == BAYVIEW.name
    }
}

/// The regions the port holds, Bayview first.
pub const HELD: [&Region; 6] = [
    &BAYVIEW,
    &TEST_TRACKS,
    &DRAG_STRIPS,
    &DRIFT_LOTS,
    &STREET_X,
    &ORGANIC_DRAGS,
];

/// The region the port holds by its name, a track record's `+0x40`
/// (`career_race`): Bayview, Region G, the drag strips, the drift lots,
/// Street X's Region F and Region D's organic drags.
pub fn held(name: &str) -> Option<&'static Region> {
    HELD.into_iter()
        .find(|region| region.name.eq_ignore_ascii_case(name))
}

/// The region a bundle's file is, by its name (`L4RG.BUN`), for the tools
/// that take a path: Bayview for any other.
#[allow(dead_code)]
pub fn for_bundle(path: &str) -> &'static Region {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_uppercase();
    HELD.into_iter()
        .find(|region| name.starts_with(region.name))
        .unwrap_or(&BAYVIEW)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two regions' sections, as `regionrecords` counts them, and the
    /// tools' pick by file name.
    #[test]
    fn the_regions_are_the_directories() {
        assert_eq!(BAYVIEW.sections(), 255);
        assert_eq!(TEST_TRACKS.sections(), 26);
        assert_eq!(for_bundle("../nfsu2/TRACKS/L4RG.BUN").name, "L4RG");
        assert_eq!(for_bundle("ux0:data/nfsu2/TRACKS/L4RA.BUN").name, "L4RA");
        assert!(BAYVIEW.is_bayview() && !TEST_TRACKS.is_bayview());
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/L4RG.BUN") else {
            return;
        };
        let directory =
            crate::track_streamer::parse_track_streamer(&bytes).expect("Region G's directory");
        let names: Vec<&str> = TEST_TRACKS
            .primary
            .clone()
            .filter_map(|index| directory.record(index).map(|record| record.name.as_str()))
            .collect();
        assert_eq!(names.len(), 26);
        assert_eq!(names.first(), Some(&"A21"));
        assert_eq!(names.last(), Some(&"S32"));
    }

    /// Region G starts as the runtime starts it: its index over its own
    /// records, each test track's pole in `A21` (record 6), and the boot's
    /// neighbourhood round it (`main.rs`'s 64 m margin), which the two
    /// sections with empty bounds (`R26`, `S24`) never join.
    #[test]
    fn region_g_starts_on_its_poles() {
        const STREAM: &str = "../nfsu2/TRACKS/STREAML4RG.BUN";
        let (Ok(bytes), Ok(markers)) = (
            std::fs::read("../nfsu2/TRACKS/L4RG.BUN"),
            std::fs::read("../nfsu2/TRACKS/ROUTESL4RG/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let directory =
            crate::track_streamer::parse_track_streamer(&bytes).expect("Region G's directory");
        let index = crate::vita_residency::VitaResidencyIndex::build_range(
            &directory,
            STREAM,
            TEST_TRACKS.primary.clone(),
        )
        .expect("Region G's index");
        assert_eq!(index.len(), TEST_TRACKS.sections());
        let markers = crate::test_track::parse_markers(&markers);
        for profile in 0..5 {
            let setup = crate::test_track::setup(profile);
            let track =
                crate::test_track::Track::from_markers(&markers, setup.track).expect("its track");
            let (pole, _) = track.pole();
            let record = index
                .target_record_at_position([pole[0], pole[1]])
                .expect("a record under the pole");
            assert_eq!(record, 6, "profile {profile}");
            let boot = index
                .overlap_record_indices_with_margin(record, 64.0)
                .expect("the boot's records");
            assert!(boot.contains(&6) && !boot.contains(&12) && !boot.contains(&23));
        }
    }
}
