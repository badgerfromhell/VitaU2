//! The reward choices of an objective task (item 70, research note N14 step 7,
//! `n14_choices_spec.json`; `0x533D20`, `0x539A90`, `0x53ABD0`, `0x5020C0`,
//! `0x502240`, `0x50E640`, `0x50E6F0`, `0x50E790`, `0x50E820`, `0x514860`,
//! `0x514910`, `0x515160`, `0x515250`).
//!
//! A generic row (`sms_data::GenericRow`) that pays a part carries a type
//! (`+14`: 1 visual, 2 performance) and three signed selectors (`+15`,
//! `+16`, `+17`). `0x533D20` rebuilds the career's choice array from them
//! each time the task's screen opens:
//!
//! - **Type 2**: each selector (0 and -1 are skipped) maps through
//!   [`PERFORMANCE_SELECTORS`] to a performance index, which is offered only
//!   when the car's bonus word `+2F4 + 4 * index` is still zero (not yet
//!   fitted). The array is then in performance mode and the category
//!   `0xFFFFFFFF` even when nothing is offered.
//! - **Type 1**: each selector maps through [`VISUAL_SELECTORS`] to a part
//!   category and every part of the car in it at tier 4 is offered
//!   (`0x61BA30`, `0x61BA50`: the car's owners for the slot, less what its
//!   family excludes); selector 62 is the vinyls (category 64, any tier,
//!   only the index-24 part of tier 4) and 13 the wheels (category 29).
//!   The category the array ends on labels every row.
//! - **Wheels** are listed once by name, first seen, case-insensitively; a
//!   later part of the same name replaces it only if its outer radius
//!   (`OUTER_RADIUS`) is the car's (`+DC`) and no smaller than the one held,
//!   and its inner radius (`INNER_RADIUS`) is larger than the one held and
//!   no larger than the car's maximum (`+DE`). At most 64 are offered, and
//!   the screen (`0x53ABD0`) drops any whose outer radius is not the car's.
//! - **The labels**: a visual row's title and description are the
//!   category's (`0x50E640`, `0x50E6F0`), a performance row's the index's
//!   (`0x50E790`, `0x50E820`); a category with none says `0x74CE8C0B` and
//!   nothing.
//!
//! Heading `+118` of the array is kept by the clear (it zeroes `+C` through
//! `+117`).
//!
//! The parts query is R4's, settled: the car's owners for the car slot
//! (`car_parts_db::OwnerTable`), the part database's slot of it
//! (`car_rating::DB_SLOT`), the level, and the family exclusions by owner.

use crate::car_body::{SUV_CARS, UG1_CARS, UG2_CARS};
use crate::car_parts_db::{attr, bstring_hash, OwnerTable, PartsDatabase};
use crate::car_rating::DB_SLOT;
use crate::sms_data::GenericRow;

/// `0x74CE8C0B`: the title of a category with none; its description is 0.
pub const DEFAULT_TITLE: u32 = 0x74CE_8C0B;
/// The wheels' selector and category, the vinyls' selector and category.
pub const WHEEL_SELECTOR: i8 = 13;
pub const WHEEL_CATEGORY: u32 = 29;
pub const VINYL_SELECTOR: i8 = 62;
pub const VINYL_CATEGORY: u32 = 64;
/// How many wheels `0x533D20` offers at most.
pub const WHEEL_LIMIT: usize = 64;

const EXCLUDE_UG1: u32 = 0xF793_4315;
const EXCLUDE_UG2: u32 = 0xF793_4316;
const EXCLUDE_SUV: u32 = 0xF793_3C86;

/// The visual selector table (`0x50214C`, inputs 11 to 36): the part category each
/// selects; any other input selects `0xFFFF_FFFF`.
pub const VISUAL_SELECTORS: [u32; 26] = [
    9, 12, 29, 15, 14, 11, 2, 1, 32, 7, 16, 6, 4294967295, 159, 154, 4294967295, 156, 4294967295,
    4294967295, 34, 4294967295, 4294967295, 31, 4294967295, 160, 161,
];

/// The performance selector table (`0x502290`, inputs 1 to 10): the performance index.
pub const PERFORMANCE_SELECTORS: [u32; 10] = [3, 7, 5, 2, 1, 0, 8, 6, 4, 9];

/// Categories 6 to 67's (title, description) hashes (`0x50E68C`, `0x50E738`).
pub const CATEGORY_LABELS: [(u32, u32); 62] = [
    (0x945E9BC5, 0x945E9BC5),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x028F7092, 0x028F7092),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0xBB034EA6, 0xBB034EA6),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x0294D2A3, 0x0294D2A3),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x74CE8C0B, 0x00000000),
    (0x1B3A8DD3, 0xD6D115E4),
    (0x1B3A8DD3, 0xD6D115E4),
    (0x1B3A8DD3, 0xD6D115E4),
    (0x1B3A8DD3, 0xD6D115E4),
];

/// The performance indices 0 to 8's (title, description) hashes (`0x50E7F0`,
/// `0x50E880`).
pub const PERFORMANCE_LABELS: [(u32, u32); 9] = [
    (0x758D5E3C, 0xEA57D2C4),
    (0x73AD2F72, 0x01A29FFA),
    (0xA7886F38, 0x9701BDE4),
    (0x026EEA5E, 0xC15C94E6),
    (0xABD0FF14, 0x06EF789C),
    (0x9C34C75F, 0x178475E7),
    (0xAA8959AD, 0xBAA23A28),
    (0xA7884765, 0x502ABEED),
    (0xABCA6AEF, 0x06E8E477),
];

/// The four resource types' (body, subject) keys (`0x5148F4`, `0x5149A4`).
pub const RESOURCE_KEYS: [(u32, u32); 4] = [
    (0x8FF3F225, 0x1E4CBC67),
    (0x1DEFB577, 0x99829679),
    (0x74B2A894, 0x16549076),
    (0xA747EA86, 0xE0F2E528),
];

/// The category a visual selector (11 to 36) selects; `0xFFFFFFFF` for any
/// other.
pub fn visual_category(selector: i8) -> u32 {
    usize::try_from(i32::from(selector) - 11)
        .ok()
        .and_then(|i| VISUAL_SELECTORS.get(i))
        .copied()
        .unwrap_or(u32::MAX)
}

/// The performance index a selector (1 to 10) selects; `0xFFFFFFFF` for any
/// other.
pub fn performance_index(selector: i8) -> u32 {
    usize::try_from(i32::from(selector) - 1)
        .ok()
        .and_then(|i| PERFORMANCE_SELECTORS.get(i))
        .copied()
        .unwrap_or(u32::MAX)
}

/// A category's (title, description) hashes (`0x50E640`, `0x50E6F0`).
pub fn category_labels(category: i64) -> (u32, u32) {
    usize::try_from(category - 6)
        .ok()
        .and_then(|i| CATEGORY_LABELS.get(i))
        .copied()
        .unwrap_or((DEFAULT_TITLE, 0))
}

/// A performance index's (title, description) hashes (`0x50E790`,
/// `0x50E820`); an index past 8 has none.
pub fn performance_labels(index: i64) -> (u32, u32) {
    usize::try_from(index)
        .ok()
        .and_then(|i| PERFORMANCE_LABELS.get(i))
        .copied()
        .unwrap_or((0, 0))
}

/// What the car's `CarTypeInfo` record holds of the wheels: `+DC` the outer
/// radius the car takes, `+DD` and `+DE` the inner radii it takes between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarDims {
    pub outer: i8,
    pub min_inner: i8,
    pub max_inner: i8,
}

impl CarDims {
    /// The record of a `CarTypeInfo` index in `GLOBALB.BUN`.
    pub fn read(globalb: &[u8], model: usize) -> Option<Self> {
        let record = crate::car_suspension::car_table_base(globalb)?
            + model * crate::car_suspension::RECORD_STRIDE;
        let at = |k: usize| globalb.get(record + k).map(|&b| b as i8);
        Some(Self {
            outer: at(0xDC)?,
            min_inner: at(0xDD)?,
            max_inner: at(0xDE)?,
        })
    }

    /// The record's name (`+0`, 32 bytes).
    pub fn name(globalb: &[u8], model: usize) -> Option<String> {
        let record = crate::car_suspension::car_table_base(globalb)?
            + model * crate::car_suspension::RECORD_STRIDE;
        let raw = globalb.get(record..record + 32)?;
        let stop = raw.iter().position(|&b| b == 0).unwrap_or(32);
        Some(String::from_utf8_lossy(&raw[..stop]).into_owned())
    }
}

/// `0x61BA30` and `0x61BA50`: a car's parts (indices into the database) in a
/// car slot, at a level (`-1` any): the owners the table names, in order,
/// each one's parts of the slot's database type, less what the owner's
/// family excludes (the exclusion is by the owner: a shared folder's parts
/// are never excluded).
pub fn query(
    db: &PartsDatabase,
    owners: &OwnerTable,
    car: &str,
    car_slot: u32,
    level: i32,
) -> Vec<usize> {
    query_hash(db, owners, bstring_hash(car), car_slot, level)
}

/// [`query`] by the car's name hash.
pub fn query_hash(
    db: &PartsDatabase,
    owners: &OwnerTable,
    car_hash: u32,
    car_slot: u32,
    level: i32,
) -> Vec<usize> {
    let Some(&db_slot) = DB_SLOT.get(car_slot as usize) else {
        return Vec::new();
    };
    let candidates: Vec<usize> = (0..db.parts.len())
        .filter(|&index| db.parts[index].slot == db_slot)
        .collect();
    query_among(db, owners, car_hash, car_slot, level, &candidates)
}

/// [`query_hash`] over `candidates`: the database's parts of the car slot's
/// database type (`DB_SLOT`), by index in the database's order, which a
/// caller asking many queries lists once.
pub fn query_among(
    db: &PartsDatabase,
    owners: &OwnerTable,
    car_hash: u32,
    car_slot: u32,
    level: i32,
    candidates: &[usize],
) -> Vec<usize> {
    let is = |cars: &[&str], owner: u32| cars.iter().any(|name| bstring_hash(name) == owner);
    let flagged = |part, key| db.attribute(part, key).is_some_and(|v| v != 0);
    let mut out = Vec::new();
    for owner in owners.owners_of(car_hash, car_slot) {
        for &index in candidates {
            let part = &db.parts[index];
            if db.owner_hash(part) != Some(owner) {
                continue;
            }
            if level != -1 && i32::from(part.level()) != level {
                continue;
            }
            if (is(&UG1_CARS, owner) && flagged(part, EXCLUDE_UG1))
                || (is(&UG2_CARS, owner) && flagged(part, EXCLUDE_UG2))
                || (is(&SUV_CARS, owner) && flagged(part, EXCLUDE_SUV))
            {
                continue;
            }
            out.push(index);
        }
    }
    out
}

fn signed_byte(value: Option<u32>) -> i8 {
    value.unwrap_or(0) as u8 as i8
}

/// The wheels of a query, one per name (`0x533D20`'s case-insensitive list):
/// a later part of a name replaces the held one only when it fits (see the
/// module).
pub fn wheel_list(db: &PartsDatabase, parts: &[usize], outer: i8, maximum: i8) -> Vec<usize> {
    let mut choices: Vec<usize> = Vec::new();
    let mut names: Vec<(String, usize)> = Vec::new();
    for &index in parts {
        let part = &db.parts[index];
        let name = db.name(part).to_ascii_uppercase();
        match names.iter().find(|(n, _)| *n == name) {
            None => {
                names.push((name, choices.len()));
                choices.push(index);
            }
            Some(&(_, held)) => {
                let previous = &db.parts[choices[held]];
                let candidate_outer = signed_byte(db.attribute(part, attr::OUTER_RADIUS));
                let held_outer = signed_byte(db.attribute(previous, attr::OUTER_RADIUS));
                let candidate_inner = signed_byte(db.attribute(part, attr::INNER_RADIUS));
                let held_inner = signed_byte(db.attribute(previous, attr::INNER_RADIUS));
                if candidate_outer == outer
                    && candidate_outer >= held_outer
                    && held_inner < candidate_inner
                    && candidate_inner <= maximum
                {
                    choices[held] = index;
                }
            }
        }
    }
    choices
}

/// A row the screen shows (`0x53ABD0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visible {
    /// A performance row (the index) rather than a visual one (the part).
    pub performance: bool,
    /// The performance index, or the part's index in the database.
    pub value: u32,
    pub title: u32,
    pub description: u32,
    /// The object's `+48`: the index, or the category.
    pub value48: u32,
    /// The object's `+4C`: the part (a visual row only).
    pub value4c: u32,
}

/// The array `0x533D20` leaves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choices {
    /// `+10C`: the performance mode.
    pub performance_mode: bool,
    /// `+114`: the last category.
    pub last_category: u32,
    /// The offered values: performance indices or database part indices.
    pub values: Vec<u32>,
    pub visible: Vec<Visible>,
}

/// `0x533D20` and `0x53ABD0`. `bonus` is the car's words at `+2F4` (zero:
/// not fitted), `maximum_inner` its `+DE`, `parts` answers the query for a
/// category and a level.
pub fn rebuild(
    row: &GenericRow,
    dims: &CarDims,
    maximum_inner: i8,
    bonus: &[u32; 10],
    db: &PartsDatabase,
    parts: &dyn Fn(u32, i32) -> Vec<usize>,
) -> Choices {
    let mut values: Vec<u32> = Vec::new();
    let mut performance_mode = false;
    let mut last_category = 0u32;
    for &selector in &row.selectors {
        if selector == 0 || selector == -1 {
            continue;
        }
        match row.kind14 {
            2 => {
                let index = performance_index(selector);
                performance_mode = true;
                last_category = u32::MAX;
                // A selector outside the table reads past the words in the
                // original (`+2F0`); no original row has one.
                let word = bonus
                    .get(index as usize)
                    .copied()
                    .unwrap_or(bonus[bonus.len() - 1]);
                if word == 0 {
                    values.push(index);
                }
            }
            1 => {
                performance_mode = false;
                last_category = if selector == VINYL_SELECTOR {
                    VINYL_CATEGORY
                } else if selector == WHEEL_SELECTOR {
                    WHEEL_CATEGORY
                } else {
                    visual_category(selector)
                };
                let level = if selector == VINYL_SELECTOR { -1 } else { 4 };
                let mut found = parts(last_category, level);
                if selector == VINYL_SELECTOR {
                    found.retain(|&i| {
                        let tier = db.parts[i].tier;
                        tier & 31 == 24 && tier & 224 == 128
                    });
                } else if selector == WHEEL_SELECTOR {
                    found = wheel_list(db, &found, dims.outer, maximum_inner);
                    found.truncate(WHEEL_LIMIT.saturating_sub(values.len()));
                }
                values.extend(found.into_iter().map(|i| i as u32));
            }
            _ => {}
        }
    }
    let mut visible = Vec::new();
    for &value in &values {
        if performance_mode {
            let (title, description) = performance_labels(i64::from(value));
            visible.push(Visible {
                performance: true,
                value,
                title,
                description,
                value48: value,
                value4c: 0,
            });
        } else {
            let part = &db.parts[value as usize];
            if last_category == WHEEL_CATEGORY
                && signed_byte(db.attribute(part, attr::OUTER_RADIUS)) != dims.outer
            {
                continue;
            }
            let (title, description) = category_labels(i64::from(last_category));
            visible.push(Visible {
                performance: false,
                value,
                title,
                description,
                value48: last_category,
                value4c: value,
            });
        }
    }
    Choices {
        performance_mode,
        last_category,
        values,
        visible,
    }
}

/// The task text of a generic row (`0x515160`, `0x515250`): the body's key
/// by the row's type and a draw of the game's generator, the subject's key
/// by the type.
pub fn generic_text_keys(kind14: u8, draw: u32) -> (u32, Option<u32>) {
    let (pattern, subject): (Option<&str>, Option<u32>) = match kind14 {
        1 => (Some("ENGAGE_VISUAL_GENERIC_"), Some(0x4815_7D57)),
        2 => (Some("ENGAGE_PERF_GENERIC_"), Some(0xA517_FD7A)),
        4 => (Some("ENGAGE_SHOWCASE_GENERIC_"), Some(0xE5B2_C887)),
        _ => (None, None),
    };
    let body = match pattern {
        Some(p) => bstring_hash(&format!("{p}{}_BODY", draw + 1)),
        None => bstring_hash(""),
    };
    (body, subject)
}

/// The draw bound of a row's body keys (`0x43C1C0`'s argument).
pub fn generic_text_draws(kind14: u8) -> u32 {
    match kind14 {
        1 | 4 => 5,
        2 => 3,
        3 => 0,
        _ => 1,
    }
}

/// A shown row's icon and name on `UI_ChooseUniquePart` (the icon item
/// `0x79B578`: `+0xC` the icon's texture, `+0x2C` the name's string). A
/// visual row's (`0x5210A0`) are its category's pair in that order
/// (`0x50E640`, `0x50E6F0`); a performance row's (`0x53ABD0`) the other way
/// round, `0x50E820` the icon and `0x50E790` the name. A category with none
/// wears `0x74CE8C0B` and has no name (0).
pub fn icon_and_name(row: &Visible) -> (u32, u32) {
    if row.performance {
        (row.description, row.title)
    } else {
        (row.title, row.description)
    }
}

/// Every icon the screen can show, for the front end's textures.
pub fn icons() -> impl Iterator<Item = u32> {
    CATEGORY_LABELS
        .iter()
        .map(|&(icon, _)| icon)
        .chain(PERFORMANCE_LABELS.iter().map(|&(_, icon)| icon))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_parts_db::PartsDatabase;
    use crate::sms_data::MessageData;
    use std::sync::OnceLock;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    struct World {
        globalb: Vec<u8>,
        data: MessageData,
        db: PartsDatabase,
        owners: OwnerTable,
    }

    fn world() -> Option<&'static World> {
        static WORLD: OnceLock<Option<World>> = OnceLock::new();
        WORLD
            .get_or_init(|| {
                let globalb = std::fs::read(GLOBALB).ok()?;
                Some(World {
                    data: MessageData::parse(&globalb)?,
                    db: PartsDatabase::parse(&globalb)?,
                    owners: OwnerTable::parse(&globalb)?,
                    globalb,
                })
            })
            .as_ref()
    }

    /// The car records and the packet's lists of their parts: the Rust
    /// query gives all 460 of them.
    /// The icon is a texture and the name a string: a performance row's
    /// pair is the visual rows' turned round (`0x53ABD0`, `0x5210A0`).
    #[test]
    fn a_rows_icon_and_name() {
        let row = |performance, (title, description): (u32, u32)| Visible {
            performance,
            value: 0,
            title,
            description,
            value48: 0,
            value4c: 0,
        };
        assert_eq!(
            icon_and_name(&row(true, PERFORMANCE_LABELS[0])),
            (0xEA57_D2C4, 0x758D_5E3C)
        );
        assert_eq!(
            icon_and_name(&row(false, CATEGORY_LABELS[58])),
            (0x1B3A_8DD3, 0xD6D1_15E4)
        );
        assert_eq!(icons().count(), 62 + 9);
    }

    #[test]
    fn the_original_rows_never_select_outside_the_tables() {
        let Some(w) = world() else {
            return;
        };
        for row in &w.data.generic {
            for &selector in &row.selectors {
                if selector == 0 || selector == -1 {
                    continue;
                }
                match row.kind14 {
                    2 => assert!(performance_index(selector) < 10, "{}", row.name),
                    1 => assert!(
                        selector == VINYL_SELECTOR
                            || selector == WHEEL_SELECTOR
                            || visual_category(selector) != u32::MAX,
                        "{}",
                        row.name
                    ),
                    _ => {}
                }
            }
        }
    }
}
