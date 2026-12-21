//! Carbon fibre (item 212, `tools/research-carbon/REPORT.md`): how a carbon
//! hood, the body kit's conversion (car slot 93) and the trunk's (96) draw,
//! and the Body shop's Carbon Fiber row's rules.
//!
//! - **The draw.** Each car carries three replacement tables
//!   (`0x638190`, `0x636840`): the default sends the skin's five names to the
//!   skin; `0x615280`'s FULL copy sends `A7366AE6` (the sill) and
//!   `SKIN_MAIN` to `CARBONFIBRE` (`0x721AFF7C`, `GLOBALB.BUN`'s texture, no
//!   key of the table, so the global binding); its KIT copy only the sill.
//!   `0x634800` binds one per car slot ([`table`]). `0x620AE0` then points
//!   `CARSKIN` at `CARBONFIBER` (`0x721AFDDC`, a material the table holds)
//!   on a slot whose flag is set, and `A7366AE6` at it on every slot under
//!   the kit ([`material_redirect`]).
//! - Carbon spoilers, roof scoops and mirrors are parts of their own with
//!   `CARBONFIBRE` runs, drawn as any part.

/// `bStringHash("CARBONFIBRE")`: the texture a carbon run binds.
pub const CARBONFIBRE: u32 = 0x721A_FF7C;
/// `bStringHash("CARBONFIBER")`: the material the skin's runs take where
/// carbon (`0x638190`, `ri+0x388`).
pub const CARBONFIBER: u32 = 0x721A_FDDC;
/// `SKIN_MAIN` (`car_materials::SKIN_MAIN`), the default table's entry 4.
pub const SKIN_MAIN: u32 = 0x3C84_D757;
/// The sill's texture and material key, entry 3.
pub const SILL: u32 = 0xA736_6AE6;
/// `CARSKIN`, the paint's material key.
pub const CARSKIN: u32 = 0xD6D6_080A;
/// The conversions' parts (database slot 51, owner `CARBON_FIBRE`).
pub const NONE: u32 = 0xC8D3_13AC;
pub const CARBON: u32 = 0x5CA4_321C;
/// The conversions' car slots: the body kit's and the trunk's.
pub const KIT_SLOT: u16 = 93;
pub const TRUNK_SLOT: u16 = 96;

/// Which of the car's carbon states hold (`0x634800`'s inputs): the kit
/// converted (slot 93's part above level 0, `+0x704`), the trunk (96,
/// `+0x710`), a wide body fitted (6, `+0x5A8`) and a carbon hood (the
/// hood's attributes hold `CARBONFIBRE` nonzero).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct State {
    pub kit: bool,
    pub trunk: bool,
    pub wide: bool,
    pub hood: bool,
}

/// A slot's replacement table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Default,
    Full,
    Kit,
}

/// The table car slot `slot`'s solids draw with (`0x634AFB..0x634E63`).
pub fn table(slot: u8, state: State) -> Table {
    let full_if = |on: bool| if on { Table::Full } else { Table::Default };
    let kit_if = |on: bool| if on { Table::Kit } else { Table::Default };
    match slot {
        1 | 2 => full_if(state.kit),
        5 | 11 => kit_if(state.kit),
        17 | 18 if state.wide => full_if(state.kit),
        17 | 18 => kit_if(state.kit),
        6 => full_if(state.wide && state.kit),
        9 => full_if(state.hood),
        10 if state.trunk => Table::Full,
        10 => kit_if(state.kit),
        _ => Table::Default,
    }
}

/// The texture keys `table` sends to `CARBONFIBRE` (`0x615280`).
pub fn texture_remap(table: Table) -> &'static [(u32, u32)] {
    match table {
        Table::Default => &[],
        Table::Full => &[(SILL, CARBONFIBRE), (SKIN_MAIN, CARBONFIBRE)],
        Table::Kit => &[(SILL, CARBONFIBRE)],
    }
}

/// The material keys car slot `slot` points at `CARBONFIBER`
/// (`0x620AE0`, `0x623094..0x623446`): `CARSKIN` where the slot's flag is
/// set (1 and 2 the kit, 6, 17 and 18 a wide body under the kit, 9 the
/// carbon hood, 10 the trunk), and the sill's key on every slot under the
/// kit. `None` for a slot the car draws no solid of (0).
pub fn material_redirect(slot: u8, state: State) -> Vec<(u32, u32)> {
    let flag = match slot {
        1 | 2 => state.kit,
        6 | 17 | 18 => state.wide && state.kit,
        9 => state.hood,
        10 => state.trunk,
        _ => false,
    };
    let mut out = Vec::new();
    if flag {
        out.push((CARSKIN, CARBONFIBER));
    }
    if state.kit {
        out.push((SILL, CARBONFIBER));
    }
    out
}

/// The Carbon Fiber row's items (`0x545D30`), in order: four lists and the
/// two conversions. Their item ids are car slots, which aim the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Hoods,
    Spoilers,
    RoofScoops,
    SideMirrors,
    Trunk,
    Kit,
}

impl Item {
    pub const ALL: [Item; 6] = [
        Item::Hoods,
        Item::Spoilers,
        Item::RoofScoops,
        Item::SideMirrors,
        Item::Trunk,
        Item::Kit,
    ];

    pub fn at(index: usize) -> Item {
        Item::ALL[index.min(Item::ALL.len() - 1)]
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// The item id, a car slot: 9, 12, 7, 32, 96, 93.
    pub fn car_slot(self) -> u32 {
        match self {
            Item::Hoods => 9,
            Item::Spoilers => 12,
            Item::RoofScoops => 7,
            Item::SideMirrors => 32,
            Item::Trunk => u32::from(TRUNK_SLOT),
            Item::Kit => u32::from(KIT_SLOT),
        }
    }

    /// The Body shop slot a list item browses.
    pub fn body_slot(self) -> Option<crate::car_body::BodySlot> {
        use crate::car_body::BodySlot;
        match self {
            Item::Hoods => Some(BodySlot::Hood),
            Item::Spoilers => Some(BodySlot::Spoiler),
            Item::RoofScoops => Some(BodySlot::RoofScoop),
            Item::SideMirrors => Some(BodySlot::SideMirrors),
            Item::Trunk | Item::Kit => None,
        }
    }

    /// The list item of a Body shop slot.
    pub fn of_slot(slot: crate::car_body::BodySlot) -> Option<Item> {
        Item::ALL
            .into_iter()
            .find(|item| item.body_slot() == Some(slot))
    }

    /// A conversion's car slot.
    pub fn conversion(self) -> Option<u16> {
        match self {
            Item::Trunk => Some(TRUNK_SLOT),
            Item::Kit => Some(KIT_SLOT),
            _ => None,
        }
    }

    /// Its label's language hash, a conversion's by whether it is fitted
    /// (`0x545D30`): the four slots' through `0x545700`, the trunk's and
    /// the kit's written to the icon option's `+0x2C` themselves. Every
    /// language file holds them.
    pub fn label(self, converted: bool) -> u32 {
        match (self, converted) {
            (Item::Hoods, _) => 0xF736_3420,
            (Item::Spoilers, _) => 0xC431_76D4,
            (Item::RoofScoops, _) => 0x643B_DE3C,
            (Item::SideMirrors, _) => 0x10B5_E8D1,
            (Item::Trunk, false) => 0xF811_1A17,
            (Item::Trunk, true) => 0x1036_E38E,
            (Item::Kit, false) => 0xB229_FA7E,
            (Item::Kit, true) => 0xE170_F115,
        }
    }

    /// Its label's text in `strings`: nothing where a file lacks it (the
    /// icon option leaves the package's own, for which the port's row
    /// takes nothing).
    pub fn text(self, converted: bool, strings: &crate::language::Strings) -> String {
        strings
            .get(self.label(converted))
            .unwrap_or_default()
            .to_string()
    }

    /// Its name in the run log.
    pub fn log(self, converted: bool) -> &'static str {
        match (self, converted) {
            (Item::Hoods, _) => "hoods",
            (Item::Spoilers, _) => "spoilers",
            (Item::RoofScoops, _) => "roof_scoops",
            (Item::SideMirrors, _) => "side_mirrors",
            (Item::Trunk, false) => "trunk",
            (Item::Trunk, true) => "trunk_revert",
            (Item::Kit, false) => "kit",
            (Item::Kit, true) => "kit_revert",
        }
    }

    /// Its icon's name in `FrontB.lzc`.
    pub fn icon(self, converted: bool) -> &'static str {
        match (self, converted) {
            (Item::Hoods, _) => "VISUAL_PART_CARBON_FIBRE_HOODS",
            (Item::Spoilers, _) => "VISUAL_PART_CARBON_FIBRE_SPOILERS",
            (Item::RoofScoops, _) => "VISUAL_PART_CARBON_FIBRE_ROOF_SCOOP",
            (Item::SideMirrors, _) => "VISUAL_PART_CARBON_FIBRE_MIRRORS",
            (Item::Trunk, false) => "VISUAL_PART_CARBON_FIBRE_TRUNK",
            (Item::Trunk, true) => "VISUAL_PART_DE_CARBON_FIBRE_TRUNK",
            (Item::Kit, false) => "VISUAL_PART_CARBON_FIBRE_KIT",
            (Item::Kit, true) => "VISUAL_PART_DE_CARBON_FIBRE_KIT",
        }
    }

    /// A conversion's price row (`0x501D70`): the kit's 85, the trunk's 86,
    /// level 3.
    pub fn price_item(self) -> Option<u32> {
        match self {
            Item::Trunk => Some(crate::shop_prices::item::CARBON_TRUNK),
            Item::Kit => Some(crate::shop_prices::item::CARBON_KIT),
            _ => None,
        }
    }
}

/// Every icon name the row draws, for the shop's icon list.
pub const ICON_NAMES: [&str; 9] = [
    "VISUAL_PART_CARBON_FIBRE",
    "VISUAL_PART_CARBON_FIBRE_HOODS",
    "VISUAL_PART_CARBON_FIBRE_SPOILERS",
    "VISUAL_PART_CARBON_FIBRE_ROOF_SCOOP",
    "VISUAL_PART_CARBON_FIBRE_MIRRORS",
    "VISUAL_PART_CARBON_FIBRE_TRUNK",
    "VISUAL_PART_DE_CARBON_FIBRE_TRUNK",
    "VISUAL_PART_CARBON_FIBRE_KIT",
    "VISUAL_PART_DE_CARBON_FIBRE_KIT",
];

/// A conversion's question (`0x5668F0..0x5669D3`): convert, buy the
/// conversion (in the career, not owned), or revert; the kit's with a
/// vinyl in the way says so in every mode.
pub fn conversion_question(
    item: Item,
    converted: bool,
    buy: bool,
    vinyl_conflict: bool,
) -> &'static str {
    match (item, converted) {
        (Item::Trunk, true) => "CONFIRM_REVERT_TRUNK_FROM_CARBON",
        (Item::Kit, true) => "CONFIRM_REVERT_KIT_FROM_CARBON",
        (Item::Kit, false) if vinyl_conflict => "CUSTOMIZE_CONFIRM_VINYL_CARBON_KIT",
        (Item::Kit, false) if buy => "CONFIRM_PURCHASE_CONVERT_KIT_TO_CARBON",
        (Item::Kit, false) => "CONFIRM_CONVERT_KIT_TO_CARBON",
        (_, false) if buy => "CONFIRM_PURCHASE_CONVERT_TRUNK_TO_CARBON",
        _ => "CONFIRM_CONVERT_TRUNK_TO_CARBON",
    }
}

/// The vinyl categories the kit's conversion takes off (`0x55C230`):
/// without a wide body 14, 15 and 21 to 26 (`0x50EC80`); with one every
/// category but 20, the hood's (`0x50ECE0`).
pub fn kit_removes_vinyl(category: u8, wide: bool) -> bool {
    if wide {
        category != 20
    } else {
        matches!(category, 14 | 15 | 21..=26)
    }
}

/// Whether `item`, a conversion, is fitted (its slot's part `CARBON`).
pub fn converted(custom: &[(u16, u32)], item: Item) -> bool {
    item.conversion()
        .is_some_and(|slot| custom.contains(&(slot, CARBON)))
}

/// The conversions fitted, out of the car's custom slots (`CarSave::custom`):
/// the kit's and the trunk's part `CARBON`.
pub fn conversions(custom: &[(u16, u32)]) -> (bool, bool) {
    let on = |slot: u16| {
        custom
            .iter()
            .any(|&(at, part)| at == slot && part == CARBON)
    };
    (on(KIT_SLOT), on(TRUNK_SLOT))
}

/// The vinyl category the hood's vinyls are (`VINYL_GROUP_HOOD`).
pub const HOOD_CATEGORY: u8 = 20;

/// The Graphics shop's refusals of a vinyl category (`0x566490`, a notice
/// by `0x558430`), English.bin's: "Sorry, these vinyls are not available
/// with Carbon Fiber hood parts", "... widebody parts", "... body parts".
pub const VINYLS_HOOD: u32 = 0x3706_F93D;
pub const VINYLS_WIDE: u32 = 0xD8B8_402A;
pub const VINYLS_BODY: u32 = 0xEB58_7F14;

/// The Body shop's warnings on entering a list (`0x566490`'s category
/// Accept, `0x566A29..0x566B2E`, a notice before the list opens): a carbon
/// hood over hood vinyls and decals, over hood vinyls, a custom hood over
/// hood decals, and a wide body over vinyls with the kit converted.
pub const HOOD_VINYLS_AND_DECALS: u32 = 0x9796_DFB4;
pub const HOOD_VINYLS: u32 = 0xB3BB_B11D;
pub const HOOD_DECALS: u32 = 0x9038_54F0;
pub const WIDE_VINYLS: u32 = 0x82DF_D62A;

/// Why a vinyl category is refused (`0x566490`): with the kit converted
/// (car slot 93 above level 0), with a wide body every category but the
/// hood's, without one 14, 15 and 21 to 26; with a carbon hood (its
/// `CARBONFIBRE`) the hood's. The notice: the hood's for category 20, the
/// wide body's with one fitted, else the body's.
pub fn vinyl_refusal(category: u8, state: State) -> Option<u32> {
    let mut allowed = true;
    if state.kit {
        allowed = if state.wide {
            category == HOOD_CATEGORY
        } else {
            !matches!(category, 14 | 15 | 21..=26)
        };
    }
    if state.hood && category == HOOD_CATEGORY {
        allowed = false;
    }
    (!allowed).then_some(if category == HOOD_CATEGORY {
        VINYLS_HOOD
    } else if state.wide {
        VINYLS_WIDE
    } else {
        VINYLS_BODY
    })
}

/// A Body shop list [`entry_warning`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// The regular row's Hoods (car slot 9).
    Hoods,
    /// The regular row's Wide Body Kits (car slot 6).
    Widebody,
    /// The Carbon Fiber row's Hoods.
    CarbonHoods,
    Other,
}

/// The notice on entering a list (`0x566490`): `vinyls` the fitted vinyl
/// layers' categories (car slots 64 to 67), `hood_decals` any hood decal
/// fitted (car slots 97 to 104), `kit` the kit converted.
pub fn entry_warning(list: List, kit: bool, vinyls: &[u8], hood_decals: bool) -> Option<u32> {
    let hood_vinyl = vinyls.contains(&HOOD_CATEGORY);
    match list {
        List::Widebody => {
            (kit && vinyls.iter().any(|&category| category != HOOD_CATEGORY)).then_some(WIDE_VINYLS)
        }
        List::Hoods => hood_decals.then_some(HOOD_DECALS),
        List::CarbonHoods if hood_vinyl => Some(if hood_decals {
            HOOD_VINYLS_AND_DECALS
        } else {
            HOOD_VINYLS
        }),
        List::CarbonHoods => hood_decals.then_some(HOOD_DECALS),
        List::Other => None,
    }
}

/// Whether fitting a part takes a vinyl layer of `category` off
/// (`0x55C230`): a carbon hood the hood's (`0x50EC10`); any wide body
/// with the kit converted every other (`0x50ECE0`).
pub fn install_removes_vinyl(list: List, carbon: bool, kit: bool, category: u8) -> bool {
    match list {
        List::Hoods | List::CarbonHoods => carbon && category == HOOD_CATEGORY,
        List::Widebody => kit && category != HOOD_CATEGORY,
        List::Other => false,
    }
}

/// Whether fitting a hood takes the hood decals (car slots 97 to 104)
/// off: any hood above level 0 (`0x55C230`, `0x50EC50`).
pub fn install_removes_hood_decals(list: List, level: u8) -> bool {
    matches!(list, List::Hoods | List::CarbonHoods) && level > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `UNPAINTABLE`'s name hash (`0x50F310`).
    #[test]
    fn unpaintable_is_its_name() {
        assert_eq!(
            crate::car_parts_db::bstring_hash("UNPAINTABLE"),
            crate::car_parts_db::attr::UNPAINTABLE
        );
    }

    /// Item 212: `0x566490`'s vinyl refusals and their notices.
    #[test]
    fn the_carbon_parts_refuse_their_vinyls() {
        let kit = State {
            kit: true,
            ..State::default()
        };
        let wide = State { wide: true, ..kit };
        let hood = State {
            hood: true,
            ..State::default()
        };
        for category in 0..28u8 {
            assert_eq!(vinyl_refusal(category, State::default()), None);
            let body = matches!(category, 14 | 15 | 21..=26);
            assert_eq!(
                vinyl_refusal(category, kit),
                body.then_some(VINYLS_BODY),
                "{category}"
            );
            assert_eq!(
                vinyl_refusal(category, wide),
                (category != 20).then_some(VINYLS_WIDE),
                "{category}"
            );
            assert_eq!(
                vinyl_refusal(category, hood),
                (category == 20).then_some(VINYLS_HOOD),
                "{category}"
            );
        }
        // A wide body alone refuses nothing; the kit and the hood together
        // refuse the hood's with the hood's notice.
        let alone = State {
            wide: true,
            ..State::default()
        };
        assert!((0..28).all(|category| vinyl_refusal(category, alone).is_none()));
        let both = State { hood: true, ..wide };
        assert_eq!(vinyl_refusal(20, both), Some(VINYLS_HOOD));
    }

    /// Item 212: the lists' warnings (`0x566490`) and what fitting takes off
    /// (`0x55C230`).
    #[test]
    fn the_lists_warn_and_the_fitting_takes_off() {
        assert_eq!(
            entry_warning(List::Widebody, true, &[3, 20], false),
            Some(WIDE_VINYLS)
        );
        assert_eq!(entry_warning(List::Widebody, true, &[20], true), None);
        assert_eq!(entry_warning(List::Widebody, false, &[3], false), None);
        assert_eq!(
            entry_warning(List::Hoods, false, &[20], true),
            Some(HOOD_DECALS)
        );
        assert_eq!(entry_warning(List::Hoods, true, &[20], false), None);
        assert_eq!(
            entry_warning(List::CarbonHoods, false, &[20], true),
            Some(HOOD_VINYLS_AND_DECALS)
        );
        assert_eq!(
            entry_warning(List::CarbonHoods, false, &[20], false),
            Some(HOOD_VINYLS)
        );
        assert_eq!(
            entry_warning(List::CarbonHoods, false, &[3], true),
            Some(HOOD_DECALS)
        );
        assert_eq!(entry_warning(List::CarbonHoods, false, &[], false), None);
        assert_eq!(entry_warning(List::Other, true, &[3, 20], true), None);

        assert!(install_removes_vinyl(List::CarbonHoods, true, false, 20));
        assert!(!install_removes_vinyl(List::Hoods, false, false, 20));
        assert!(!install_removes_vinyl(List::Hoods, true, false, 3));
        assert!(install_removes_vinyl(List::Widebody, false, true, 3));
        assert!(!install_removes_vinyl(List::Widebody, false, true, 20));
        assert!(!install_removes_vinyl(List::Widebody, false, false, 3));
        assert!(install_removes_hood_decals(List::Hoods, 1));
        assert!(!install_removes_hood_decals(List::Hoods, 0));
        assert!(!install_removes_hood_decals(List::Widebody, 2));
    }

    #[test]
    fn the_hashes_are_their_names() {
        use crate::car_parts_db::bstring_hash;
        assert_eq!(bstring_hash("CARBONFIBRE"), CARBONFIBRE);
        assert_eq!(bstring_hash("CARBONFIBER"), CARBONFIBER);
        assert_eq!(SKIN_MAIN, crate::car_materials::SKIN_MAIN);
        assert_eq!(bstring_hash("CARSKIN"), CARSKIN);
        assert_eq!(bstring_hash("CARBON FIBRE NONE"), NONE);
        assert_eq!(bstring_hash("CARBON FIBRE"), CARBON);
    }

    /// `0x634AFB..0x634E63` over every input, for the slots it reads and
    /// one it does not.
    #[test]
    fn each_slot_takes_its_table() {
        for bits in 0..16u8 {
            let state = State {
                kit: bits & 1 != 0,
                trunk: bits & 2 != 0,
                wide: bits & 4 != 0,
                hood: bits & 8 != 0,
            };
            let (k, t, w, h) = (state.kit, state.trunk, state.wide, state.hood);
            let full = |on: bool| if on { Table::Full } else { Table::Default };
            let kit = |on: bool| if on { Table::Kit } else { Table::Default };
            assert_eq!(table(1, state), full(k));
            assert_eq!(table(2, state), full(k));
            assert_eq!(table(5, state), kit(k));
            assert_eq!(table(11, state), kit(k));
            assert_eq!(table(6, state), full(w && k));
            for door in [17, 18] {
                assert_eq!(table(door, state), if w { full(k) } else { kit(k) });
            }
            assert_eq!(table(9, state), full(h));
            assert_eq!(table(10, state), if t { Table::Full } else { kit(k) });
            assert_eq!(table(29, state), Table::Default);
            // CARSKIN carbon exactly where the FULL table binds, and the
            // sill's material on every slot under the kit.
            for slot in [1u8, 2, 5, 6, 9, 10, 11, 17, 18, 29] {
                let redirect = material_redirect(slot, state);
                assert_eq!(
                    redirect.contains(&(CARSKIN, CARBONFIBER)),
                    table(slot, state) == Table::Full,
                    "{slot} {state:?}"
                );
                assert_eq!(redirect.contains(&(SILL, CARBONFIBER)), k);
            }
        }
        assert_eq!(texture_remap(Table::Kit), &[(SILL, CARBONFIBRE)]);
        assert_eq!(texture_remap(Table::Full).len(), 2);
        assert!(texture_remap(Table::Default).is_empty());
    }

    #[test]
    fn the_conversions_are_the_custom_slots() {
        assert_eq!(conversions(&[]), (false, false));
        assert_eq!(conversions(&[(93, CARBON)]), (true, false));
        assert_eq!(conversions(&[(96, CARBON), (93, NONE)]), (false, true));
    }
}
