//! Quick Race's car screen (research note N66, `n66_cars_spec.json`,
//! `n66_pool_spec.json`): the categories, the profile's car pool and which
//! of its cars a category lists, the remembered car, the browse and the
//! Accept that asks for the transmission and starts the race.
//!
//! - **The categories** (`0x4EED10`, [`step_category`]): a local Quick Race
//!   (sessions 2 and 4) cycles All Cars (3), Stock Cars (1), My Cars (2),
//!   Career (4) and SPONSOR CARS (8), skipping the last three while they
//!   hold no car (`0x497EE0`); `0xD9FEEC59` steps on, `0x5073EF13` back. The
//!   category is remembered per profile (`0x83AAC0`).
//! - **The pool** (`0x5162D0`): the profile's 91 slots in their order, each
//!   a car's handle, appearance, active flag and category, `+0x7F5` owned.
//!   [`count`] (`0x534850`) counts a category's active cars with a model,
//!   Career's owned, the others available ([`availability`], `0x534180`).
//! - **The list** (`0x4E22E0`, [`list`]): of the category's cars, those with
//!   a model, a car type, outside the territory's two excluded models
//!   (`0x5022C0`), with a name and its files, available, and Career's owned;
//!   in the pool's order. The remembered handle's row is selected, else the
//!   first; a new profile's handle is the RX-8's ([`NEW_PROFILE_MODEL`]).
//! - **The browse** (`0x4E2590`, [`step`]): Left and Right stop at the ends.
//! - **Accept** (`0x4FC1F0`, [`accept`]): once the screen is ready
//!   (`0x35F8620B`), a drag starts the race at once (`0x53FC20`); another
//!   kind asks Manual or Auto when the profile's ask byte (`0x83AA6A`) is
//!   set (`0x497D50` through `0x558790`: "Transmission:", Auto focused,
//!   [`TRANSMISSION_FOCUS`]); Manual writes 1 and Auto 0 to the manual byte
//!   (`0x83AA79`), and
//!   the dialog's completion (`0xBA5B5FCE`) starts the race.
//!
//! - **Customize** (session `0x20`, `0x4F9D90`, `0x4B2310`): the same
//!   list (All Cars is Stock and My Cars, the category a mask), its own
//!   cycle of All, Stock and My Cars ([`step_customize_category`]), its
//!   title, and a My Cars car's Delete Tuned Car on BUTTON1.
//!
//! Ours: the port's pool is the stock cars, `CarTypeInfo`'s player cars in
//! their order, the profile's My Cars (`my_cars`, the pool's indices 48 to
//! 67 in the original), the career save's garage cars (Career) and the
//! eight sponsor cars (`0x5163C0`'s slots, [`sponsor_car`]): each the
//! preset of its name, available only while its type 6 cheat code is on
//! (`0x529F70` through `0x579D70`, `cheat_codes`), so with none on their
//! category is skipped as the original skips an empty one. Quick
//! Race's own BUTTON1 Customize (`0x83898C` 2) is `front_end_menu`'s, whose
//! category cycle is [`step_customize_category`]. The profile's
//! ask byte is Options > Player > Ask for Transmission (`0x83AA6A`, On on a
//! new profile, `0x5025B0`).

use crate::front_end::message;
use crate::quick_race::kind;

/// The category messages.
pub const CATEGORY_NEXT: u32 = 0xD9FE_EC59;
pub const CATEGORY_PREVIOUS: u32 = 0x5073_EF13;
/// The transmission dialog's answers and completion.
pub const MANUAL: u32 = 0x5F5E_3886;
pub const AUTO: u32 = 0x1A28_26E1;
pub const SHIFT_DONE: u32 = 0xBA5B_5FCE;

/// The categories in their cycle.
pub const CATEGORY_CYCLE: [u32; 5] = [3, 1, 2, 4, 8];

/// A category's label key, set on both filter lines through `0x50C900`
/// (`0x4B2746..0x4B2832`; a file lacking it leaves the package's own).
/// Every file holds the six.
pub fn category_label(category: u32) -> u32 {
    match category {
        1 => 0xE798_A2F7,
        2 => 0xE7AB_43D3,
        4 => 0xB404_5365,
        8 => 0x26FE_CEE7,
        16 => 0x1A23_D5E6,
        _ => 0x6B68_362C,
    }
}

/// The screen's titles: Quick Race's, Customize's and the split screen's.
pub const TITLE: u32 = 0x5AC1_FB59;
/// The transmission dialog's two buttons, Manual and Auto.
pub const MANUAL_LABEL: u32 = 0x1B3A_2485;
pub const AUTO_LABEL: u32 = 0x61CB_0720;
/// The transmission dialog's text, "Transmission:": `0x497D50` passes it
/// as `0x558790`'s ninth argument, which `0x558790` looks up (`0x4FF9D0`)
/// and `0x54C3D0` writes into the dialog's `message_blurb`.
pub const TRANSMISSION_TEXT: u32 = 0x3000_3D27;
/// The button the transmission dialog opens on: the second, Auto. `0x497D50`
/// passes the stored choice (`0x83AA79`) as `0x558790`'s focus argument, but
/// the PC's dialog never reads it (`0x558680` stores it at the record's
/// `+0x31C`, which neither `0x54C3D0` nor the handler `0x54C050` reads): a
/// two-button dialog's set-up focuses `BUTTON2`'s frame (`0x52CE40(pkg,
/// 0xB8A7C6CD)`), as the Quit prompt's Cancel.
pub const TRANSMISSION_FOCUS: usize = 1;

/// `0x4EED10`: the category after `message` from `category`, `count`
/// saying how many cars an optional one holds; the categories asked, in
/// order.
pub fn step_category(category: u32, message: u32, count: &dyn Fn(u32) -> usize) -> (u32, Vec<u32>) {
    let step: isize = match message {
        CATEGORY_NEXT => 1,
        CATEGORY_PREVIOUS => -1,
        _ => return (category, Vec::new()),
    };
    let len = CATEGORY_CYCLE.len() as isize;
    let mut at = CATEGORY_CYCLE
        .iter()
        .position(|&c| c == category)
        .unwrap_or(0) as isize;
    let mut asked = Vec::new();
    loop {
        at = (at + step).rem_euclid(len);
        let next = CATEGORY_CYCLE[at as usize];
        if matches!(next, 2 | 4 | 8) {
            asked.push(next);
            if count(next) == 0 {
                continue;
            }
        }
        return (next, asked);
    }
}

/// Customize's car screen (session `0x20`, `0x4F9D90`, `0x4B2310`): its
/// title `QR_TITLE_CUSTOMIZE` in `HEADER_TEXT`, a label (`0x4B2523`
/// through `0x537A10` and `0x50C900`).
pub const HEADER_TEXT: u32 = 0x42AD_B44C;
pub const CUSTOMIZE_TITLE: u32 = 0x6103_2CE5;
/// The car's button line (`CUSTOMIZE`, `JOY_EVENT_CUSTOMIZE`): hidden on a
/// stock car, `DELETE_TUNED_CAR` on a My Cars car.
pub const BUTTON_LINE: u32 = 0xA936_C3A2;
pub const BUTTON_GLYPH: u32 = 0x8978_2734;
/// A label (`0x4B242F` through `0x537A10` and `0x50C900`).
pub const DELETE_TUNED_CAR: u32 = 0xEFDD_C126;
/// The questions: no free My Cars slot (`0x558570`, OK), and BUTTON1's
/// delete (`0x558790`, YES and NO, NO focused); their bodies fetched with
/// the default string.
pub const TOO_MANY_CARS: u32 = 0x9192_1A8D;
pub const CONFIRM_DELETE: u32 = 0x3671_61F5;

/// `0x4F9D90` and `0x4EEC90` in session `0x20`: a remembered Career or
/// sponsor category is All Cars, and so is My Cars while it holds none.
pub fn customize_category(remembered: u32, my_cars: usize) -> u32 {
    match remembered {
        1 => 1,
        2 if my_cars > 0 => 2,
        _ => 3,
    }
}

/// `0x4EED10`'s session `0x20` branch: All Cars, Stock Cars and My Cars,
/// My Cars skipped while it holds none.
pub fn step_customize_category(category: u32, message: u32, my_cars: usize) -> u32 {
    match (message, category) {
        (CATEGORY_NEXT, 3) => 1,
        (CATEGORY_NEXT, 1) if my_cars > 0 => 2,
        (CATEGORY_NEXT, _) => 3,
        (CATEGORY_PREVIOUS, 3) if my_cars > 0 => 2,
        (CATEGORY_PREVIOUS, 3) => 1,
        (CATEGORY_PREVIOUS, 2) => 1,
        (CATEGORY_PREVIOUS, _) => 3,
        _ => category,
    }
}

/// `0x534180`'s byte: the debug byte grants 1; mask 1 ORs the ordinary
/// test and the base car's; masks 2 and 4 the ordinary only; masks `0x1F8`
/// the ordinary and player 0's base car; other bits nothing.
pub fn availability(mask: u32, ordinary: u8, basecar: u8, debug: bool) -> u8 {
    if debug {
        return 1;
    }
    let mut byte = 0;
    if mask & 1 != 0 {
        byte |= ordinary | basecar;
    }
    if mask & 6 != 0 {
        byte |= ordinary;
    }
    if mask & 0x1F8 != 0 {
        byte |= ordinary | basecar;
    }
    byte
}

/// The base cars (`0x7F7C08`, territory 0's, `0x529D18`): the models every
/// profile has.
pub const BASE_CARS: [u32; 8] = [0, 1, 2, 5, 10, 25, 28, 22];

/// `0x5022C0`: a model the territory keeps out (`0x7F7C48`, `0x7F7C50`).
pub fn territory_allows(model: u32, territory: usize, debug: bool) -> bool {
    debug || !crate::career_dday::REGION_EXCLUDED[territory.min(1)].contains(&model)
}

/// The profile's pool in its order (`0x5036F0`, the 91 pointers at
/// `+0x9BD8`): 48 stock cars, the 20 My Cars, the career's 5 garage slots
/// and the 12 sponsor cars, each a category and its count; six more slots
/// (online's) the port has none of. A category's list keeps this order
/// ([`list`]), so All Cars is the stock cars, then My Cars.
pub const POOL_ORDER: [(u32, usize); 4] = [(1, 48), (2, crate::my_cars::SLOTS), (4, 5), (8, 12)];

/// A car of the pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolCar {
    /// What the selection remembers (the PC's handle).
    pub handle: String,
    /// `CarTypeInfo`'s index, `None` for a slot without a model.
    pub model: Option<u32>,
    /// The collection's name, `CARS/<name>`.
    pub name: String,
    /// `+0x14`: 1 stock, 2 my cars, 4 career, 8 sponsor.
    pub category: u32,
    /// `+0x10`.
    pub active: bool,
    /// `+0x7F5`.
    pub owned: bool,
    /// `0x534180`'s byte, nonzero available.
    pub available: bool,
    /// Its files are on the card (`0x57CAC0`).
    pub files: bool,
    /// The career garage's slot, for a Career car.
    pub slot: Option<usize>,
}

/// `0x534850`: the cars a category counts.
pub fn count(pool: &[PoolCar], category: u32) -> usize {
    pool.iter()
        .filter(|car| car.active && car.category & category != 0 && car.model.is_some())
        .filter(|car| {
            if category == 4 {
                car.owned
            } else {
                car.available
            }
        })
        .count()
}

/// `0x4E22E0`: the category's list, in the pool's order.
pub fn list(pool: &[PoolCar], category: u32, territory: usize) -> Vec<usize> {
    pool.iter()
        .enumerate()
        .filter(|(_, car)| car.active && car.category & category != 0)
        .filter(|(_, car)| {
            car.model
                .is_some_and(|model| territory_allows(model, territory, false))
                && !car.name.is_empty()
                && car.files
                && car.available
                && (car.category != 4 || car.owned)
        })
        .map(|(at, _)| at)
        .collect()
}

/// The car a new profile's record holds for both players: model 21, the
/// RX-8 (`0x7FAA48`, `0x7FAA4C`). `0x515800`, the record's reset at a new
/// profile (`0x5346F0` -> `0x515AA0`), stores the handle of the pool's
/// first slot of that model (its `+0x18`, `0x516500`), the stock one.
pub const NEW_PROFILE_MODEL: u32 = 21;

/// The selected row for a remembered handle: its row, else the first. A
/// record never browsed (no handle) holds [`NEW_PROFILE_MODEL`]'s, which
/// is selected once the car is listed (the career has unlocked it).
pub fn selected(pool: &[PoolCar], rows: &[usize], saved: &str) -> usize {
    let saved = if saved.is_empty() {
        pool.iter()
            .find(|car| car.model == Some(NEW_PROFILE_MODEL))
            .map_or("", |car| car.handle.as_str())
    } else {
        saved
    };
    rows.iter()
        .position(|&at| pool[at].handle == saved)
        .unwrap_or(0)
}

/// `0x4E2590`: Left and Right, no wrap; whether it moved.
pub fn step(selected: usize, count: usize, message: u32) -> (usize, bool) {
    match message {
        message::LEFT if selected > 0 => (selected - 1, true),
        message::RIGHT if selected + 1 < count => (selected + 1, true),
        _ => (selected, false),
    }
}

/// What Accept does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accept {
    /// Not ready yet.
    Wait,
    /// `0x53FC20`.
    Start,
    /// `0x497D50`: Manual or Auto, Auto focused ([`TRANSMISSION_FOCUS`]).
    AskTransmission,
}

/// `0x4FC1F0`.
pub fn accept(ready: bool, quick_kind: u32, ask: bool) -> Accept {
    if !ready {
        Accept::Wait
    } else if quick_kind == kind::DRAG || !ask {
        Accept::Start
    } else {
        Accept::AskTransmission
    }
}

/// The stock part of the port's pool: `CarTypeInfo`'s player cars in their
/// order, available by the career's unlocks (`0x529F70`'s stock test
/// through `0x5023B0`) or as a base car.
pub fn stock_pool(
    cars: &[(u32, String)],
    ordinary: &dyn Fn(u32, &str) -> bool,
    files: &dyn Fn(&str) -> bool,
) -> Vec<PoolCar> {
    cars.iter()
        .map(|(model, name)| {
            let byte = availability(
                1,
                u8::from(ordinary(*model, name)),
                u8::from(BASE_CARS.contains(model)),
                false,
            );
            PoolCar {
                handle: format!("stock:{name}"),
                model: Some(*model),
                name: name.clone(),
                category: 1,
                active: true,
                owned: false,
                available: byte != 0,
                files: files(name),
                slot: None,
            }
        })
        .collect()
}

/// A My Cars car in the pool (category 2, `my_cars`): its slot's.
pub fn my_car(slot: usize, model: Option<u32>, name: &str, files: bool) -> PoolCar {
    PoolCar {
        handle: format!("mine:{slot}"),
        model,
        name: name.to_string(),
        category: 2,
        active: true,
        owned: false,
        available: true,
        files,
        slot: Some(slot),
    }
}

/// A sponsor car in the pool (category 8, `0x5163C0`): the preset `name`
/// on its model `model_name`, available by its cheat code (`0x529F70`'s
/// special slots answer `0x579D70` alone).
pub fn sponsor_car(
    name: &str,
    model: Option<u32>,
    model_name: &str,
    available: bool,
    files: bool,
) -> PoolCar {
    PoolCar {
        handle: format!("sponsor:{name}"),
        model,
        name: model_name.to_string(),
        category: 8,
        active: true,
        owned: false,
        available,
        files,
        slot: None,
    }
}

/// A career garage car in the pool (Career): owned, its slot's.
pub fn career_car(slot: usize, model: Option<u32>, name: &str, files: bool) -> PoolCar {
    PoolCar {
        handle: format!("career:{slot}"),
        model,
        name: name.to_string(),
        category: 4,
        active: true,
        owned: true,
        available: true,
        files,
        slot: Some(slot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new profile's record selects the RX-8 (model 21, `0x515800`),
    /// once the career has unlocked it, and the first row before; a
    /// browsed record its own car.
    #[test]
    fn a_new_record_selects_the_rx8() {
        let names = [(0, "PEUGOT"), (5, "CIVIC"), (21, "RX8"), (22, "350Z")];
        let pool = |rx8: bool| {
            stock_pool(
                &names.map(|(m, n)| (m, n.to_string())),
                &|model, _| model != 21 || rx8,
                &|_| true,
            )
        };
        let locked = pool(false);
        let rows = list(&locked, 3, 0);
        assert_eq!(rows.len(), 3);
        assert_eq!(selected(&locked, &rows, ""), 0, "the RX-8 locked");
        let unlocked = pool(true);
        let rows = list(&unlocked, 3, 0);
        assert_eq!(unlocked[rows[selected(&unlocked, &rows, "")]].name, "RX8");
        assert_eq!(selected(&unlocked, &rows, "stock:CIVIC"), 1);
        assert_eq!(selected(&unlocked, &rows, "stock:GONE"), 0);
    }

    /// Customize's cycle (`0x4EED10`, session `0x20`): All, Stock, My Cars
    /// and round, My Cars only while it holds a car; never Career or the
    /// sponsors.
    #[test]
    fn customize_cycles_its_three() {
        let next = |c, n| step_customize_category(c, CATEGORY_NEXT, n);
        let previous = |c, n| step_customize_category(c, CATEGORY_PREVIOUS, n);
        assert_eq!((next(3, 1), next(1, 1), next(2, 1)), (1, 2, 3));
        assert_eq!((next(3, 0), next(1, 0)), (1, 3));
        assert_eq!((previous(3, 1), previous(2, 1), previous(1, 1)), (2, 1, 3));
        assert_eq!(previous(3, 0), 1);
        assert_eq!(
            [4, 8, 2, 1, 3, 0].map(|c| customize_category(c, 0)),
            [3, 3, 3, 1, 3, 3]
        );
        assert_eq!(customize_category(2, 1), 2);
    }

    /// The sponsor cars count and list only while their codes are on, and
    /// the category is skipped without one.
    #[test]
    fn the_sponsor_cars_wait_for_their_codes() {
        let mut pool = stock_pool(&[(0, "PEUGOT".to_string())], &|_, _| true, &|_| true);
        pool.push(sponsor_car("CHINGY", Some(9), "NAVIGATOR", false, true));
        pool.push(sponsor_car("CAPONE", Some(8), "HUMMER", true, true));
        assert_eq!(count(&pool, 8), 1);
        assert_eq!(list(&pool, 8, 0), vec![2]);
        assert_eq!(pool[2].handle, "sponsor:CAPONE");
        assert_eq!(list(&pool, 3, 0), vec![0]);
        pool[2].available = false;
        let (next, asked) = step_category(4, CATEGORY_NEXT, &|c| count(&pool, c));
        assert_eq!((next, asked), (3, vec![8]));
    }
}
