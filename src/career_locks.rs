//! How a shop shows what the career has not opened yet (N39,
//! `tools/research-next/n39_rows_spec.json` and
//! `n39_rows_native_spec.json`): rows left out, rows kept and locked, the
//! padlock on the one selected and Accept refused.
//!
//! - **Individual performance parts** (`0x56282B`): a part the access test
//!   refuses (`0x52A090`) is not listed at all: no price, no padlock.
//! - **Packages** (`0x556FE6`): the rows stay, each locked when the package
//!   access test (`0x52A110`) refuses; Individual Parts and Return to Stock
//!   are never locked. The career's garage has no packages, and Megalow's
//!   shop no Extreme.
//! - **Visual parts** (`0x539960`, `0x5449C0`, `0x545920`, `0x53AEA0`): a
//!   part the visual access test (`0x52A010`) denies is left out.
//! - **Categories** (`0x539D00`, `0x53A9D0`, `0x53BC90`): locked when what
//!   they admit is no more than stock (one row) for eleven of them, empty
//!   for the rest; three also need a gate (`0xA2` a level 1 or 2 package of
//!   category 2, `0x9B` category 3's Extreme, `0x9D` its level 3 part).
//! - **Accept on a locked row** (`0x543D98`): only the WRONG sound (action
//!   19, common sample 7); scrolling onto it is allowed.
//! - **The selected row** (`0x51DF00`): locked shows `LOCK_MASTER` and
//!   hides `BUTTON_MASTER`; unlocked hides both. A locked package hides its
//!   contents group (`0x3D3F9F04`, `0x562184`) before any price is filled.
//!
//! - **The price lanes' gate** (`0x515360`, O8's settled kernel, N21's
//!   vectors): each item of the career's price table (`0x34A1C`) has a lane
//!   per level, whose code opens it: 1 a shop reached, 2 to 4 a count of
//!   the lane's own stage (its parameter's high word, not the career's
//!   current one: the 35 wins, the ten, the four) at least the low word,
//!   any other code always.
//!
//! The access tests that wrap the lanes for the shops' rows (`0x52A090`,
//! `0x52A110`, `0x52A010` and their helpers, N51) are `shop_access`'s; the
//! rows here take their answers.

use crate::career::{career_container, chunk_in};

/// One level's lane of a price row (`0x34A1C`, twelve bytes): the price
/// (`+0`, -1 for none), the code (`+4`) and its parameter (`+8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    pub price: u32,
    pub code: u8,
    pub parameter: u32,
}

impl Lane {
    /// The stage whose counts a code 2 to 4 reads: the parameter's signed
    /// high word.
    pub fn stage(&self) -> Option<i32> {
        matches!(self.code, 2..=4).then_some(i32::from((self.parameter >> 16) as u16 as i16))
    }
}

const PRICES_CHUNK: u32 = 0x0003_4A1C;
const PRICE_ROW_BYTES: usize = 40;

/// The price table's rows: the item and its three lanes, with each lane's
/// file offset.
pub fn price_rows(globalb: &[u8]) -> Vec<(u32, [(usize, Lane); 3])> {
    let Some((at, size)) =
        career_container(globalb).and_then(|c| chunk_in(globalb, c, PRICES_CHUNK))
    else {
        return Vec::new();
    };
    let word = |o: usize| u32::from_le_bytes(globalb[o..o + 4].try_into().unwrap());
    (0..size / PRICE_ROW_BYTES)
        .map(|i| {
            let row = at + i * PRICE_ROW_BYTES;
            let lane = |k: usize| {
                let o = row + 4 + 12 * k;
                (
                    o,
                    Lane {
                        price: word(o),
                        code: globalb[o + 4],
                        parameter: word(o + 8),
                    },
                )
            };
            (word(row), [lane(0), lane(1), lane(2)])
        })
        .collect()
}

/// `0x515360`: a lane open, given its stage's counts (the 35 wins, the ten
/// and the four, `career_progress::Block::progress`) and whether the shop a
/// code 1 names has been reached.
pub fn lane_open(lane: &Lane, counts: [u32; 3], shop_reached: bool) -> bool {
    let need = i64::from(lane.parameter & 0xFFFF);
    match lane.code {
        1 => shop_reached,
        2..=4 => i64::from(counts[usize::from(lane.code) - 2]) >= need,
        _ => true,
    }
}

/// The rows a list shows of the items it holds (N39's omission, ours as a
/// map): `None` shows every item, as the Developer mode does; `Some` the
/// items listed, in their order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed(pub Option<Vec<usize>>);

impl Listed {
    /// Every item.
    pub fn all() -> Self {
        Listed(None)
    }

    /// The items whose access test passed (`listed_parts`).
    pub fn of(access: &[bool]) -> Self {
        Listed(Some(listed_parts(access)))
    }

    /// How many rows, of `total` items.
    pub fn len(&self, total: usize) -> usize {
        self.0.as_ref().map_or(total, Vec::len)
    }

    /// The item a row shows.
    pub fn item(&self, row: usize) -> Option<usize> {
        match &self.0 {
            None => Some(row),
            Some(items) => items.get(row).copied(),
        }
    }

    /// The row an item is on, if it is listed.
    pub fn row(&self, item: usize) -> Option<usize> {
        match &self.0 {
            None => Some(item),
            Some(items) => items.iter().position(|&each| each == item),
        }
    }
}

/// A row of a performance category's package screen (`0x556FE6`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageRow {
    IndividualParts,
    /// A package of tier 1 to 3 and whether it is locked (`+0x22`).
    Package {
        tier: u8,
        locked: bool,
    },
    ReturnToStock,
}

/// `0x56282B`: the individual parts listed, by index, of those the access
/// test was asked about.
pub fn listed_parts(access: &[bool]) -> Vec<usize> {
    access
        .iter()
        .enumerate()
        .filter(|&(_, &open)| open)
        .map(|(at, _)| at)
        .collect()
}

/// `0x556FE6`: a category's package rows. `career` and `garage` together
/// (the career's garage) leave the packages out; `megalow` leaves out the
/// third tier; `access` is `0x52A110`'s answer per tier.
pub fn package_rows(
    career: bool,
    garage: bool,
    megalow: bool,
    access: [bool; 3],
) -> Vec<PackageRow> {
    let mut rows = vec![PackageRow::IndividualParts];
    if !(career && garage) {
        let tiers = if megalow { 2 } else { 3 };
        for tier in 1..=tiers {
            rows.push(PackageRow::Package {
                tier,
                locked: !access[usize::from(tier) - 1],
            });
        }
    }
    rows.push(PackageRow::ReturnToStock);
    rows
}

/// The package screen's rows as the port's five (`PERF_PACKAGE_ROWS` in
/// `main.rs`: the parts one at a time, the three packages, stock): each
/// row's place among the five and whether it is locked.
pub fn package_row_places(rows: &[PackageRow]) -> Vec<(usize, bool)> {
    rows.iter()
        .map(|row| match *row {
            PackageRow::IndividualParts => (0, false),
            PackageRow::Package { tier, locked } => (usize::from(tier), locked),
            PackageRow::ReturnToStock => (4, false),
        })
        .collect()
}

/// The categories locked while they admit no more than stock
/// (`0x539D00`).
pub const STOCK_ONLY: [u32; 11] = [
    0x1D, 0x22, 0x99, 0x9A, 0x9B, 0x9C, 0x9D, 0x9F, 0xA0, 0xA1, 0xA3,
];

/// `0x539D00`, `0x53A9D0`, `0x53BC90`: a category locked by what it admits
/// and, for `0xA2`, `0x9B` and `0x9D`, its gate (`None` for a category with
/// none). A gate refused locks whatever the count.
pub fn category_locked(category: u32, admitted: i32, gate: Option<bool>) -> bool {
    if gate == Some(false) {
        return true;
    }
    let most = if STOCK_ONLY.contains(&category) { 1 } else { 0 };
    admitted <= most
}

/// A Body shop row (`0x545700`, its `+0x22` from `0x5449C0`'s count of the
/// slot's parts the career lists, `0x545B50`): a part slot's row locked
/// while it lists no more than stock (one part); the Carbon Fiber row's
/// slot items (`0x545D30`, the fourth argument 1) while they list none.
/// Accept on a locked row only sounds WRONG (`0x566490`, `0x8381E1`'s
/// sample 7).
pub fn body_row_locked(listed: usize, carbon: bool) -> bool {
    listed <= usize::from(!carbon)
}

/// The Body shop's Rims row outside the crib's Change Parts (`0x539C20`):
/// locked while fewer than two of the car's rims (slot `0x1D`) are
/// offered.
pub fn rims_row_locked(offered: usize) -> bool {
    offered < 2
}

/// The Body shop's Carbon Fiber row (`0x544F00`): locked while the hoods,
/// spoilers, mirrors and roof scoops list no carbon part (`0x544E60` on 9,
/// 12, 32 and 7) and neither conversion, the trunk's (86) nor the kit's
/// (85), is offered (`0x52A1A0`).
pub fn carbon_row_locked(
    carbon_listed: [usize; 4],
    trunk_offered: bool,
    kit_offered: bool,
) -> bool {
    carbon_listed.iter().all(|&listed| listed == 0) && !trunk_offered && !kit_offered
}

/// What Accept on a row does (`0x543D98`): a locked row only sounds WRONG
/// (action 19, sample 7); an unlocked one goes on when ready and not
/// disabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accept {
    pub activates: bool,
    pub wrong_sound: bool,
}

/// The front end's sound for a refused row: common sample 7 (`0x50CF40`).
pub const WRONG_SAMPLE: u8 = 7;

pub fn accept(locked: u8, disabled: bool, ready: bool) -> Accept {
    if locked != 0 {
        return Accept {
            activates: false,
            wrong_sound: true,
        };
    }
    Accept {
        activates: ready && !disabled,
        wrong_sound: false,
    }
}

/// The selected row's padlock and button (`0x51DF00`): whether
/// `LOCK_MASTER` shows; `BUTTON_MASTER` always hides.
pub fn padlock_shown(locked: u8) -> bool {
    locked != 0
}

/// A locked package hides its contents group (`0x3D3F9F04`) and fills no
/// price (`0x562184`).
pub const CONTENTS_GROUP: u32 = 0x3D3F_9F04;

pub fn contents_hidden(locked: u8) -> bool {
    locked != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_map_takes_rows_to_items_and_back() {
        let all = Listed::all();
        assert_eq!(all.len(5), 5);
        assert_eq!(all.item(3), Some(3));
        let some = Listed::of(&[true, false, true, true, false]);
        assert_eq!(some.len(5), 3);
        assert_eq!(some.item(1), Some(2));
        assert_eq!(some.item(3), None);
        assert_eq!(some.row(3), Some(2));
        assert_eq!(some.row(1), None);
        let places = package_row_places(&package_rows(true, true, false, [true; 3]));
        assert_eq!(places, vec![(0, false), (4, false)]);
        let places = package_row_places(&package_rows(true, false, true, [true, false, true]));
        assert_eq!(places, vec![(0, false), (1, false), (2, true), (4, false)]);
    }

    /// The Body shop's rows (`0x545700`'s `1 < count` with the fourth
    /// argument 0, `0 < count` with 1; `0x539C20`; `0x544F00`).
    #[test]
    fn the_body_shop_rows_lock_as_the_original() {
        // A part slot: stock alone is locked, a second part opens it.
        assert!(body_row_locked(0, false));
        assert!(body_row_locked(1, false));
        assert!(!body_row_locked(2, false));
        // A Carbon Fiber list: any part opens it.
        assert!(body_row_locked(0, true));
        assert!(!body_row_locked(1, true));
        // Rims: the second offered opens the row.
        assert!(rims_row_locked(0) && rims_row_locked(1));
        assert!(!rims_row_locked(2));
        // Carbon Fiber: any carbon part or either conversion opens it.
        assert!(carbon_row_locked([0; 4], false, false));
        assert!(!carbon_row_locked([0, 0, 1, 0], false, false));
        assert!(!carbon_row_locked([0; 4], true, false));
        assert!(!carbon_row_locked([0; 4], false, true));
    }
}
