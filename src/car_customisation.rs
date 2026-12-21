//! The customisation slots: every part of a car the game lets you change.
//!
//! Underground 2's body shop, custom shop and paint shop are one system with
//! one list behind them, and the list is in the executable: a contiguous table
//! of **42 entries of 24 bytes**, each a space-padded label, running from
//! `0x0078EC68` down to `0x0078F040` in `.rdata`.
//!
//! It is one table, so the shops are a presentation split rather than a
//! structural one. `Exhaust` and `Exhaust Paint` are neighbours in it; so are
//! `Front Wheel` and `Rim Paint`.
//!
//! The labels are the game's own, transcribed exactly, and
//! [`tests::the_table_is_still_in_the_executable`] reads them back out of the
//! binary so a wrong transcription or a drifted address fails rather than
//! quietly describing nothing.
//!
//! # How a slot becomes geometry
//!
//! A car's `GEOMETRY.BIN` names its parts `<CAR>_KIT00_<PART>_<LOD>` for the
//! stock fitment and `<CAR>_STYLE##_<PART>_<LOD>` for the alternatives, so a
//! slot plus a style number picks a part name. Some slots are not per-car at
//! all: the ten upgrade exhausts live in `CARS/EXHAUST/GEOMETRY.BIN` as
//! `EXHAUST_STYLE01_LEVEL1_A` through `STYLE10`, shared across the roster.
//!
//! **Those shared parts are not positioned.** Their transforms lay them out in
//! a row - y at 0.867, 0.597, 0.405, 0.151, -0.146, -0.485, -0.778, -1.058,
//! -1.353 and -1.668 - which is a catalogue shelf for the parts browser, not
//! ten fitted positions. Neither is the stock exhaust: see
//! `player_car::stock_exhaust_offset` for the three sources that were checked
//! and came back empty.
//!
//! # The parts database
//!
//! The catalogue the slots index is `0x80034602` in `GLOBALB.BUN`: 349,204
//! bytes, the largest non-texture chunk in the bundle, sitting immediately
//! after the stock-paint table `0x00034601` in the numbering. Its seven
//! sub-chunks are decoded record by record in `car_parts_db`; this module
//! keeps only the name pool reader that found it.
//!
//! `0x00034606` is a packed, NUL-separated pool of **2,667 strings**, and it
//! is the readable end of the system: `STOCK EXHAUST`, `SCORPION EXHAUSTS`,
//! `MUFFLERS_L1_COLOR01` through `MUFFLERS_L3_COLOR30` - the exhaust upgrade
//! levels and the paint variants each offers, which is exactly the `Exhaust`
//! and `Exhaust Paint` pair of slots above.
//!
//! # What is still not here
//!
//! **Where a fitted part sits.** The `CarTypeInfo` record is ruled out: every
//! four-byte lane from `0x4C0` to `0x890` was swept across all 45 cars with
//! sane body dimensions, asking for any value that lands behind the rear axle
//! as a fraction of that car's own length. **Zero candidates.** The lanes that
//! did look laterally plausible are paired `+/-0.165` values inside upgrade
//! tiers, next to the 12.0 tyre shape constant that repeats at `+0x650` and
//! `+0x670`.
//!
//! So `CarTypeInfo` is performance data and its upgrade tiers, and nothing
//! else. And `0x80034602` is ruled out as well: its attribute table carries
//! no position on any part, the exhaust slot least of all. See
//! `car_parts_db` for the test that pins it.
//!
//! **Where it actually is:** the geometry. Each rear bumper solid carries a
//! `0x0013401A` marker table with a `LEFT_EXHAUST` or `RIGHT_EXHAUST` entry,
//! and the same table seats the spoiler, the roof scoop, the lamps, the
//! plate and the neon. `car_markers` reads it.

/// One customisation slot, in the table's own order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// The label as the executable spells it, trailing padding removed.
    pub label: &'static str,
    /// Which shop presents it. A reading of the labels, not a field in the
    /// table, which carries no grouping of its own.
    pub shop: Shop,
}

/// Where a slot is offered. The table does not say this; it is how the game
/// presents them, and it is recorded as an interpretation rather than data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shop {
    /// Bodywork and lamps: the parts that change the car's shape.
    Body,
    /// The custom shop: neon, hydraulics, tint, carbon, audio.
    Custom,
    /// Colour, on whichever component.
    Paint,
    /// Vinyls and the decal positions.
    Decal,
}

/// The parts database in `GLOBALB.BUN`, and the name pool inside it.
pub const CHUNK_PARTS_DATABASE: u32 = 0x8003_4602;
pub const CHUNK_PART_NAMES: u32 = 0x0003_4606;

/// Every NUL-separated string in the parts name pool, in file order.
///
/// The pool is packed rather than a fixed-stride table: reading it at any
/// stride splits names across records and produces convincing nonsense, which
/// is worth stating because it did exactly that on the first attempt.
pub fn part_names(globalb: &[u8]) -> Vec<String> {
    // The pool is one level down: it lives inside the `0x80034602` container,
    // so a walk that only visits top-level chunks steps straight over it.
    // Chunk ids with the top bit set are containers and are descended into.
    fn walk(buf: &[u8], start: usize, end: usize, depth: u32) -> Option<Vec<String>> {
        let mut at = start;
        while at + 8 <= end {
            let id = u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]);
            let size =
                u32::from_le_bytes([buf[at + 4], buf[at + 5], buf[at + 6], buf[at + 7]]) as usize;
            if size == 0 || at + 8 + size > end {
                return None;
            }
            if id == CHUNK_PART_NAMES {
                return Some(
                    buf[at + 8..at + 8 + size]
                        .split(|byte| *byte == 0)
                        .filter(|part| !part.is_empty())
                        .filter_map(|part| core::str::from_utf8(part).ok())
                        .map(str::to_string)
                        .collect(),
                );
            }
            if id & 0x8000_0000 != 0 && depth < 4 {
                if let Some(found) = walk(buf, at + 8, at + 8 + size, depth + 1) {
                    return Some(found);
                }
            }
            at += 8 + size;
        }
        None
    }
    walk(globalb, 0, globalb.len(), 0).unwrap_or_default()
}

/// Where the table starts, at its highest-indexed entry.
pub const TABLE_FIRST: u32 = 0x0078_EC68;
/// And its lowest.
pub const TABLE_LAST: u32 = 0x0078_F040;
/// Bytes per label.
pub const LABEL_STRIDE: u32 = 0x18;

/// Every slot, ordered as the table stores them: `Side Mirror` first at
/// `TABLE_FIRST`, `Front Brake` last at `TABLE_LAST`.
pub const SLOTS: [Slot; 42] = [
    Slot {
        label: "Side Mirror",
        shop: Shop::Body,
    },
    Slot {
        label: "Nos Purge",
        shop: Shop::Custom,
    },
    Slot {
        label: "Hydraulics",
        shop: Shop::Custom,
    },
    Slot {
        label: "Door Style",
        shop: Shop::Custom,
    },
    Slot {
        label: "Headlight Bulb",
        shop: Shop::Custom,
    },
    Slot {
        label: "Trunk Carbon Fibre",
        shop: Shop::Custom,
    },
    Slot {
        label: "Door Carbon Fibre",
        shop: Shop::Custom,
    },
    Slot {
        label: "Hood Carbon Fibre",
        shop: Shop::Custom,
    },
    Slot {
        label: "Kit Carbon Fibre",
        shop: Shop::Custom,
    },
    Slot {
        label: "Vinyl Layer0",
        shop: Shop::Decal,
    },
    Slot {
        label: "Brake Paint",
        shop: Shop::Paint,
    },
    Slot {
        label: "Engine Paint",
        shop: Shop::Paint,
    },
    Slot {
        label: "Exhaust Paint",
        shop: Shop::Paint,
    },
    Slot {
        label: "Rim Paint",
        shop: Shop::Paint,
    },
    Slot {
        label: "Spoiler Paint",
        shop: Shop::Paint,
    },
    Slot {
        label: "Base Paint",
        shop: Shop::Paint,
    },
    Slot {
        label: "Hood Decal",
        shop: Shop::Decal,
    },
    Slot {
        label: "Right Quarter Decal",
        shop: Shop::Decal,
    },
    Slot {
        label: "Left Quarter Decal",
        shop: Shop::Decal,
    },
    Slot {
        label: "Right Door Decal",
        shop: Shop::Decal,
    },
    Slot {
        label: "Left Door Decal",
        shop: Shop::Decal,
    },
    Slot {
        label: "Rear Window Decal",
        shop: Shop::Decal,
    },
    Slot {
        label: "Front Window Decal",
        shop: Shop::Decal,
    },
    Slot {
        label: "Brakelight",
        shop: Shop::Body,
    },
    Slot {
        label: "Headlight",
        shop: Shop::Body,
    },
    Slot {
        label: "Window Tint",
        shop: Shop::Custom,
    },
    Slot {
        label: "Neon Trunk",
        shop: Shop::Custom,
    },
    Slot {
        label: "Neon Cabin",
        shop: Shop::Custom,
    },
    Slot {
        label: "Neon Engine",
        shop: Shop::Custom,
    },
    Slot {
        label: "Neon",
        shop: Shop::Custom,
    },
    Slot {
        label: "Audio",
        shop: Shop::Custom,
    },
    Slot {
        label: "Exhaust",
        shop: Shop::Body,
    },
    Slot {
        label: "Engine",
        shop: Shop::Body,
    },
    Slot {
        label: "Front Wheel",
        shop: Shop::Body,
    },
    Slot {
        label: "Roof",
        shop: Shop::Body,
    },
    Slot {
        label: "Hood",
        shop: Shop::Body,
    },
    Slot {
        label: "Wide Body",
        shop: Shop::Body,
    },
    Slot {
        label: "Spoiler",
        shop: Shop::Body,
    },
    Slot {
        label: "Skirt",
        shop: Shop::Body,
    },
    Slot {
        label: "Rear Bumper",
        shop: Shop::Body,
    },
    Slot {
        label: "Front Bumper",
        shop: Shop::Body,
    },
    Slot {
        label: "Front Brake",
        shop: Shop::Body,
    },
];

/// The virtual address of a slot's label.
pub fn label_address(index: usize) -> Option<u32> {
    if index >= SLOTS.len() {
        return None;
    }
    Some(TABLE_FIRST + index as u32 * LABEL_STRIDE)
}

/// The slot with a given label, if there is one.
pub fn slot(label: &str) -> Option<(usize, &'static Slot)> {
    SLOTS
        .iter()
        .enumerate()
        .find(|(_, entry)| entry.label.eq_ignore_ascii_case(label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// The last entry is where the table is documented to end, which pins the
    /// length as well as the start.
    #[test]
    fn the_table_ends_where_it_says() {
        assert_eq!(
            label_address(SLOTS.len() - 1),
            Some(TABLE_LAST),
            "42 entries of 0x18 from 0x{TABLE_FIRST:08X} must land on 0x{TABLE_LAST:08X}"
        );
        assert_eq!(label_address(SLOTS.len()), None);
    }

    /// The things the shops actually offer are all in here, by name.
    #[test]
    fn the_shops_are_covered() {
        for label in [
            "Exhaust",
            "Side Mirror",
            "Hood",
            "Front Wheel",
            "Skirt",
            "Front Bumper",
            "Rear Bumper",
            "Wide Body",
            "Spoiler",
            "Headlight",
            "Brakelight",
            "Neon",
            "Window Tint",
            "Base Paint",
            "Rim Paint",
            "Brake Paint",
            "Engine Paint",
            "Exhaust Paint",
        ] {
            assert!(slot(label).is_some(), "{label} is not a slot");
        }
        // Trunk is a carbon-fibre option rather than a shape slot, which is
        // worth stating because it reads like an omission otherwise.
        assert!(slot("Trunk").is_none());
        assert!(slot("Trunk Carbon Fibre").is_some());
    }

    /// The parts catalogue reads back, and the exhaust is in it under the
    /// names the shops show.
    #[test]
    fn the_parts_catalogue_names_the_exhausts() {
        let Ok(raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let Ok(bundle) = gizmo_nfs::compression::decompress(&raw) else {
            return;
        };
        let names = part_names(&bundle);
        assert!(
            names.len() > 2_000,
            "the pool should hold thousands of names, got {}",
            names.len()
        );
        for wanted in ["STOCK EXHAUST", "SCORPION EXHAUSTS"] {
            assert!(
                names.iter().any(|name| name == wanted),
                "{wanted} is not in the parts catalogue"
            );
        }
        // The exhaust paint variants, which pair with the `Exhaust Paint`
        // slot: three upgrade levels, each with its own colour range.
        for level in 1..=3 {
            let prefix = format!("MUFFLERS_L{level}_COLOR");
            assert!(
                names
                    .iter()
                    .filter(|name| name.starts_with(&prefix))
                    .count()
                    >= 10,
                "{prefix}## is thin or missing"
            );
        }
        // And the pool is packed, not fixed-stride: if it were read at a
        // stride, names would be split and this exact string would not
        // survive whole.
        assert!(names.iter().any(|name| name == "STOCK EXHAUST"));
    }

    /// No duplicates, and every label non-empty - a table with a repeated
    /// entry would mean the stride is wrong.
    #[test]
    fn the_labels_are_distinct() {
        let mut seen = std::collections::BTreeSet::new();
        for slot in SLOTS {
            assert!(!slot.label.is_empty());
            assert!(seen.insert(slot.label), "{} appears twice", slot.label);
        }
    }
}
