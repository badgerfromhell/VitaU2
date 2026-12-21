//! The car's openings (`tools/research-drag-shift/OPENINGS.md`): the hood,
//! the trunk and the two doors a magazine shoot opens (`0x61F820`).
//!
//! - **Which solids ride which** is game data: `GLOBALB.BUN`'s chunk
//!   `0x34608` (340 bytes, `0x636C59`), indexed by `slot x 2 + row`
//!   (`0x623080`), read at `0x623458` into the solid's opening, `0xFF` none
//!   ([`Table`]). Two overrides follow (`0x623463..0x6234AA`): slot 54, the
//!   rear window's decal layout, rides the trunk on the car types with a
//!   hatch or tailgate ([`REAR_HATCH`], `0x60C8F0`); slot 14, the
//!   headlights, rides the hood on type 8, the Hummer, and stands on the
//!   rest.
//! - **The parts** (`0x433F40`, `0x433AD0`): 0 the hood, 1 the trunk, 2 the
//!   left door, 3 the right door, each its bank `<CAR>_ZAM_<NAME>_q` and its
//!   pivot in chunk `0x37100`; every stock car, and every car the port fits,
//!   opens the regular (REG) style (`0x61F820`: no Door Style part, no
//!   split hood).
//! - **What an open part shows** (`0x623234..0x6233C9`, [`reveals`]): the
//!   door panels and sills only while their door is open, the hood's and
//!   the trunk's undersides while theirs is.

use crate::car_hood::HoodOpen;

/// An opening (`0x433F40`'s parts).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Hood = 0,
    Trunk = 1,
    LeftDoor = 2,
    RightDoor = 3,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::Hood, Part::Trunk, Part::LeftDoor, Part::RightDoor];

    /// The REG bank's name and its pivot's place (`0x433AD0`, `0x434174`).
    fn regular(self) -> (&'static str, usize) {
        match self {
            Part::Hood => ("HOOD_REG", 0x10),
            Part::Trunk => ("TRUNK_REG", 0x310),
            Part::LeftDoor => ("LEFT_DOOR_REG", 0x190),
            Part::RightDoor => ("RIGHT_DOOR_REG", 0x250),
        }
    }
}

const CHUNK_TABLE: u32 = 0x0003_4608;
const TABLE_BYTES: usize = 340;

/// `0x60C918`, `0x60C8F0`: the car types whose rear window's decal layout
/// rides the trunk (true where the byte is 0); past 29 none (`0x60C8F4`).
pub const REAR_HATCH: [bool; 30] = {
    let mut out = [false; 30];
    let types = [
        0, 1, 2, 3, 6, 7, 8, 9, 10, 11, 13, 15, 16, 17, 18, 19, 20, 22, 24, 29,
    ];
    let mut i = 0;
    while i < types.len() {
        out[types[i]] = true;
        i += 1;
    }
    out
};

/// The Hummer's car type, whose headlights ride the hood.
const HUMMER: usize = 8;
const HEADLIGHTS: usize = 14;
const REAR_WINDOW_DECALS: usize = 54;

/// Chunk `0x34608`.
#[derive(Clone, Debug, PartialEq)]
pub struct Table(Vec<u8>);

impl Table {
    pub fn parse(globalb: &[u8]) -> Option<Table> {
        let (at, size) = find_chunk(globalb, 0, globalb.len(), CHUNK_TABLE)?;
        (size == TABLE_BYTES).then(|| Table(globalb[at..at + size].to_vec()))
    }

    /// The part a car type's solid of `slot` and `row` rides, if any.
    pub fn opening(&self, slot: usize, row: usize, car_type: usize) -> Option<Part> {
        if slot == REAR_WINDOW_DECALS {
            return REAR_HATCH
                .get(car_type)
                .copied()
                .unwrap_or(false)
                .then_some(Part::Trunk);
        }
        if slot == HEADLIGHTS {
            return (car_type == HUMMER).then_some(Part::Hood);
        }
        match *self.0.get(slot * 2 + row)? {
            0 => Some(Part::Hood),
            1 => Some(Part::Trunk),
            2 => Some(Part::LeftDoor),
            3 => Some(Part::RightDoor),
            _ => None,
        }
    }
}

/// The solids drawn only while `part` is open (`0x623234..0x6233C9`): the
/// door panels and sills, the hood's and the trunk's undersides.
pub fn reveals(slot: usize) -> Option<Part> {
    match slot {
        19 | 21 => Some(Part::LeftDoor),
        20 | 22 => Some(Part::RightDoor),
        25 => Some(Part::Hood),
        26 => Some(Part::Trunk),
        _ => None,
    }
}

/// How `part` opens on `car`, REG (`0x61F820`), out of its
/// `PARTS_ANIMATIONS.bin`.
pub fn open(bytes: &[u8], car: &str, part: Part) -> Option<HoodOpen> {
    open_style(bytes, car, part, 0)
}

/// A style's bank and its pivot's place (`0x433AD0`, `0x433F40`): the hood
/// 0 REG, 1 FRONT, 2 LEFT, 3 RIGHT, 4 FRONT and 5 BACK of a split; the
/// trunk REG; a door 0 REG, 1 SCISSOR, 2 SUICIDE, 3 to 6 WIDE1 to WIDE4.
pub fn bank(part: Part, style: u8) -> Option<(&'static str, usize)> {
    Some(match (part, style) {
        (Part::Hood, 0) => ("HOOD_REG", 0x10),
        (Part::Hood, 1) => ("HOOD_FRONT", 0x50),
        (Part::Hood, 2) => ("LEFT_HOOD_SPLIT", 0x90),
        (Part::Hood, 3) => ("RIGHT_HOOD_SPLIT", 0xD0),
        (Part::Hood, 4) => ("FRONT_HOOD_SPLIT", 0x110),
        (Part::Hood, 5) => ("BACK_HOOD_SPLIT", 0x150),
        (Part::Trunk, 0) => ("TRUNK_REG", 0x310),
        (Part::LeftDoor, 0) => ("LEFT_DOOR_REG", 0x190),
        (Part::LeftDoor, 1) => ("LEFT_DOOR_SCISSOR", 0x1D0),
        (Part::LeftDoor, 2) => ("LEFT_DOOR_SUICIDE", 0x210),
        (Part::LeftDoor, 3) => ("LEFT_DOOR_WIDE1", 0x350),
        (Part::LeftDoor, 4) => ("LEFT_DOOR_WIDE2", 0x390),
        (Part::LeftDoor, 5) => ("LEFT_DOOR_WIDE3", 0x3D0),
        (Part::LeftDoor, 6) => ("LEFT_DOOR_WIDE4", 0x410),
        (Part::RightDoor, 0) => ("RIGHT_DOOR_REG", 0x250),
        (Part::RightDoor, 1) => ("RIGHT_DOOR_SCISSOR", 0x290),
        (Part::RightDoor, 2) => ("RIGHT_DOOR_SUICIDE", 0x2D0),
        (Part::RightDoor, 3) => ("RIGHT_DOOR_WIDE1", 0x450),
        (Part::RightDoor, 4) => ("RIGHT_DOOR_WIDE2", 0x490),
        (Part::RightDoor, 5) => ("RIGHT_DOOR_WIDE3", 0x4D0),
        (Part::RightDoor, 6) => ("RIGHT_DOOR_WIDE4", 0x510),
        _ => return None,
    })
}

/// Whether the pivot's 3x3 is inverted into the pose (`0x623A6A..0x623ADC`):
/// the hood in every style, a door SCISSOR or WIDE; never the trunk (the
/// Mustang GT's 0.965 is never applied), REG or SUICIDE doors.
pub fn uses_inverse(part: Part, style: u8) -> bool {
    match part {
        Part::Hood => true,
        Part::Trunk => false,
        Part::LeftDoor | Part::RightDoor => matches!(style, 1 | 3..=6),
    }
}

/// How `part` opens on `car` in `style`.
pub fn open_style(bytes: &[u8], car: &str, part: Part, style: u8) -> Option<HoodOpen> {
    let (name, at) = bank(part, style)?;
    HoodOpen::parse_styled(
        bytes,
        &format!("{car}_ZAM_{name}_q"),
        at,
        uses_inverse(part, style),
    )
}

/// A door's style (`0x61F820`, `0x61FA7B..0x61FAAE`): the Door Style part's
/// `ANIMSTYLE` 1, SCISSOR, or WIDE`n` (`n + 2`) with a wide body `n` fitted;
/// 2, SUICIDE, on any body; else REG.
pub fn door_style(anim_style: u32, wide_body: Option<u8>) -> u8 {
    match anim_style {
        1 => match wide_body {
            Some(n @ 1..=4) => n + 2,
            _ => 1,
        },
        2 => 2,
        _ => 0,
    }
}

/// A hood's style (`0x61F820`): a split hood (tier index 5) 2, LEFT and
/// RIGHT, or with `VERTSPLIT` 4, FRONT and BACK; else REG.
pub fn hood_style(split: bool, vertsplit: bool) -> u8 {
    match (split, vertsplit) {
        (true, true) => 4,
        (true, false) => 2,
        _ => 0,
    }
}

/// A split hood's half `row` takes (`0x434460`): LEFT/RIGHT row 0 LEFT,
/// row 1 RIGHT; FRONT/BACK row 1 FRONT, row 0 BACK.
pub fn half_style(part: Part, style: u8, row: usize) -> u8 {
    match (part, style) {
        (Part::Hood, 2 | 3) => 2 + u8::from(row != 0),
        (Part::Hood, 4 | 5) => 4 + u8::from(row != 1),
        _ => style,
    }
}

/// A split hood's rates (`0x434190`): its time to open runs as at 0.75 of
/// the speed; COPPERHEAD's halves at 0.75 and 1.25, every other split's at
/// 1.0, so they finish early and hold. A frame of half `row` from the
/// opening's base frame (30 a second at speed 1).
pub fn split_frame(base: f32, row: usize, copperhead: bool) -> f32 {
    let rate = match (copperhead, row) {
        (true, 0) => 0.75,
        (true, _) => 1.25,
        _ => 1.0,
    };
    base * rate
}

/// The base frame a split hood stands open at: `L / 0.75`, `L` its key
/// count (the time to open `L / (30 x 0.75)`).
pub fn split_open_frame(keys: usize) -> f32 {
    keys as f32 / 0.75
}

fn find_chunk(data: &[u8], start: usize, end: usize, want: u32) -> Option<(usize, usize)> {
    let mut at = start;
    while at + 8 <= end {
        let id = u32::from_le_bytes(data[at..at + 4].try_into().ok()?);
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().ok()?) as usize;
        if size > end - at - 8 {
            return None;
        }
        if id == want {
            return Some((at + 8, size));
        }
        if id & 0x8000_0000 != 0 {
            if let Some(found) = find_chunk(data, at + 8, at + 8 + size, want) {
                return Some(found);
            }
        }
        at += 8 + size;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    fn animations(car: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("../nfsu2/CARS/{car}/PARTS_ANIMATIONS.bin")).ok()
    }

    /// The table's 28 entries (OPENINGS.md), every other none.
    #[test]
    fn the_table_is_the_games() {
        let Some(globalb) = globalb() else {
            return;
        };
        let table = Table::parse(&globalb).expect("chunk 0x34608");
        let mut entries = Vec::new();
        for slot in 0..TABLE_BYTES / 2 {
            for row in 0..2 {
                if slot == 54 || slot == 14 {
                    continue;
                }
                if let Some(part) = table.opening(slot, row, 3) {
                    entries.push((slot, row, part as u8));
                }
            }
        }
        let mut expected = Vec::new();
        for (slot, rows, part) in [
            (9, &[0, 1][..], 0),
            (10, &[0, 1], 1),
            (12, &[0], 1),
            (15, &[1], 1),
            (17, &[0, 1], 2),
            (18, &[0, 1], 3),
            (19, &[0, 1], 2),
            (20, &[0, 1], 3),
            (25, &[0, 1], 0),
            (26, &[0, 1], 1),
            (52, &[0, 1], 0),
            (55, &[0, 1], 2),
            (56, &[0, 1], 3),
            (59, &[0, 1], 2),
            (60, &[0, 1], 3),
        ] {
            for &row in rows {
                expected.push((slot, row, part));
            }
        }
        assert_eq!(entries, expected);
        // The overrides: the 240SX (3) a hatch, the Mustang GT (26) not;
        // the Hummer's headlights.
        assert_eq!(table.opening(54, 0, 3), Some(Part::Trunk));
        assert_eq!(table.opening(54, 0, 26), None);
        assert_eq!(table.opening(14, 0, 8), Some(Part::Hood));
        assert_eq!(table.opening(14, 0, 3), None);
        assert_eq!(table.opening(15, 0, 3), None);
        assert_eq!(table.opening(12, 1, 3), None);
    }

    /// Every REG trunk and door hinge (OPENINGS.md's table), shut at frame
    /// 0 and fixed when open; the doors mirror in y.
    #[test]
    fn the_trunks_and_doors_hinge_where_the_data_says() {
        for (car, trunk, left) in [
            ("240SX", [-0.625, 0.0, 1.018], [0.850, 0.794, 0.340]),
            ("MUSTANGGT", [-1.714, 0.0, 0.884], [0.724, 0.879, 0.340]),
            ("ESCALADE", [-1.805, 0.0, 1.470], [1.155, 0.956, 0.340]),
        ] {
            let Some(bytes) = animations(car) else {
                return;
            };
            for (part, hinge) in [
                (Part::Trunk, trunk),
                (Part::LeftDoor, left),
                (Part::RightDoor, [left[0], -left[1], left[2]]),
            ] {
                let open = open(&bytes, car, part).unwrap_or_else(|| panic!("{car} {part:?}"));
                assert_eq!(open.keys[0], [0.0, 0.0, 0.0, 1.0], "{car} {part:?}");
                for k in 0..3 {
                    assert!(
                        (open.pivot[k] - hinge[k]).abs() < 1e-3,
                        "{car} {part:?} {:?}",
                        open.pivot
                    );
                }
                let fixed =
                    crate::world_anim::transform(&open.motion(open.open_frame()), open.pivot);
                assert!((0..3).all(|k| (fixed[k] - open.pivot[k]).abs() < 1e-4));
            }
        }
    }

    /// DOORS_HOODS.md Canon 17, the 240SX at the last frame: each style's
    /// test point opens to the pose read from the data, every bank shut at
    /// frame 0; the split hoods only with their pivot's 3x3 inverted.
    #[test]
    fn every_style_opens_as_the_data_says() {
        let Some(bytes) = animations("240SX") else {
            return;
        };
        let near = |a: [f32; 3], b: [f32; 3], tol: f32| (0..3).all(|k| (a[k] - b[k]).abs() < tol);
        for (part, style, from, to) in [
            (Part::Hood, 0, [1.356, 0.0, 0.623], [1.205, 0.0, 0.981]),
            (Part::Hood, 2, [1.857, 0.191, 0.581], [1.920, 0.843, 0.981]),
            (
                Part::Hood,
                3,
                [1.857, -0.191, 0.581],
                [1.920, -0.843, 0.981],
            ),
            (Part::Hood, 4, [1.661, 0.0, 0.416], [1.911, 0.0, 0.849]),
            (Part::Hood, 5, [1.356, 0.0, 0.623], [1.067, 0.0, 1.076]),
            (Part::Trunk, 0, [-1.125, 0.0, 1.018], [-0.926, 0.0, 1.418]),
            (
                Part::LeftDoor,
                1,
                [0.404, 0.834, 0.455],
                [0.757, 0.940, 0.933],
            ),
            (
                Part::LeftDoor,
                2,
                [0.103, 0.778, 0.340],
                [0.006, 1.073, 0.340],
            ),
            (
                Part::LeftDoor,
                3,
                [0.404, 0.834, 0.455],
                [0.757, 0.940, 0.933],
            ),
        ] {
            let open = open_style(&bytes, "240SX", part, style)
                .unwrap_or_else(|| panic!("{part:?} {style}"));
            let shut = crate::world_anim::transform(&open.motion(0.0), from);
            assert!(near(shut, from, 1e-3), "{part:?} {style} shut {shut:?}");
            let moved = crate::world_anim::transform(&open.motion(open.open_frame()), from);
            assert!(near(moved, to, 5e-3), "{part:?} {style} open {moved:?}");
        }
        let scissor = open_style(&bytes, "240SX", Part::LeftDoor, 1).unwrap();
        assert_eq!(scissor.moves.len(), 28);
        assert!(open(&bytes, "240SX", Part::LeftDoor)
            .unwrap()
            .moves
            .is_empty());
        // Without the inverse the split hood starts tilted.
        let raw = HoodOpen::parse_bank(&bytes, "240SX_ZAM_LEFT_HOOD_SPLIT_q", 0x90).unwrap();
        let p = [1.857, 0.191, 0.581];
        let tilted = crate::world_anim::transform(&raw.motion(0.0), p);
        assert!(!near(tilted, p, 0.01), "{tilted:?}");
    }

    /// The styles: SCISSOR with the MANTIS wide body (2) is WIDE2, style 4;
    /// SUICIDE stays 2 on it; the halves' banks and rates.
    #[test]
    fn the_styles_follow_the_parts() {
        assert_eq!(door_style(0, Some(2)), 0);
        assert_eq!(door_style(1, None), 1);
        assert_eq!(door_style(1, Some(2)), 4);
        assert_eq!(door_style(2, Some(2)), 2);
        assert_eq!(hood_style(true, true), 4);
        assert_eq!(hood_style(true, false), 2);
        assert_eq!(hood_style(false, true), 0);
        assert_eq!(half_style(Part::Hood, 2, 0), 2);
        assert_eq!(half_style(Part::Hood, 2, 1), 3);
        assert_eq!(half_style(Part::Hood, 4, 1), 4);
        assert_eq!(half_style(Part::Hood, 4, 0), 5);
        assert_eq!(half_style(Part::LeftDoor, 1, 0), 1);
        // COPPERHEAD, 30 keys: the base runs to 40; row 0 at 0.75, row 1 at
        // 1.25 (frame 30 at base 24, 0.8 s); another split's both at 1.0.
        assert_eq!(split_open_frame(30), 40.0);
        assert_eq!(split_frame(20.0, 0, true), 15.0);
        assert_eq!(split_frame(24.0, 1, true), 30.0);
        assert_eq!(split_frame(30.0, 0, false), 30.0);
        assert!(uses_inverse(Part::Hood, 0) && !uses_inverse(Part::Trunk, 0));
        assert!(uses_inverse(Part::RightDoor, 5) && !uses_inverse(Part::LeftDoor, 2));
    }

    /// The 240SX's trunk lid rises and its left door swings out to +y.
    #[test]
    fn the_240sxs_trunk_rises_and_its_door_swings_out() {
        let Some(bytes) = animations("240SX") else {
            return;
        };
        let trunk = open(&bytes, "240SX", Part::Trunk).unwrap();
        let rear = [-1.9, 0.0, 0.95];
        let moved = crate::world_anim::transform(&trunk.motion(trunk.open_frame()), rear);
        assert!(moved[2] > rear[2] + 0.3, "{moved:?}");
        let door = open(&bytes, "240SX", Part::LeftDoor).unwrap();
        let back_edge = [-0.2, 0.8, 0.6];
        let moved = crate::world_anim::transform(&door.motion(door.open_frame()), back_edge);
        assert!(moved[1] > back_edge[1] + 0.3, "{moved:?}");
    }
}
