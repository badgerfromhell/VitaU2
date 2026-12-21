//! The Graphics shop's decals (item 73, `tools/research-decals-paint/READS.md`
//! 5 and 6).
//!
//! A car has seven decal zones, car slots 52 to 58 (hood, windshield, rear
//! window, left and right door, left and right quarter), each holding a
//! layout: one of the car's own parts of database type 37 to 43, which names
//! a solid in its geometry with one run per position bound to
//! `DUMMY_DECAL1..8`. A wide body's doors and quarters have their own
//! layouts (types 44 to 47, slots 59 to 62). The decals themselves sit in
//! slots `97 + 8 zone + n` (type 52, owner `DECAL`), and the render table
//! swaps position n's `DUMMY_DECAL<n+1>` for the decal's `NAME` continued
//! with `_RECT`, `_WIDE` or `_SQUARE` by the layout's `SHAPE`
//! (`0x61FF40`), out of `CARS/TEXTURES.BIN`.
//!
//! The retail shop (`0x5469F0`) offers six zones: the hood's state is there
//! but no row leads to it. A door has six positions; a quarter panel two
//! layouts, one position or two, the second not on a wide body. Every decal
//! is shop item 76 at its level (`0x501920`, `0x514280`); a layout change
//! is charged the same at level 1 at checkout (`0x547570`), though the
//! cart's total leaves layouts out (`0x521530`).

use crate::car_parts_db::{attr, bstring_hash, kind, PartsDatabase};

/// The zones, in car-slot order.
pub const ZONES: usize = 7;
pub const HOOD: usize = 0;
pub const WINDSHIELD: usize = 1;
pub const REAR_WINDOW: usize = 2;
pub const LEFT_DOOR: usize = 3;
pub const RIGHT_DOOR: usize = 4;
pub const LEFT_QUARTER: usize = 5;
pub const RIGHT_QUARTER: usize = 6;
/// A zone's decal positions at most (`DUMMY_DECAL1..8`).
pub const POSITIONS: usize = 8;

/// The decals' database type and owner, and their shop item.
pub const DECAL_TYPE: u8 = 52;
pub const SHOP_ITEM: u32 = 76;
/// The layout solids' material, `DECAL`.
pub const MATERIAL: u32 = 0x02A0_5578;

/// The layouts' shapes (`SHAPE`), which pick the texture's suffix.
pub const RECT: u32 = 0x001C_0D0D;
pub const WIDE: u32 = 0x001E_DC08;

/// A zone's layout slot.
pub fn layout_slot(zone: usize) -> u16 {
    52 + zone as u16
}

/// A position's decal slot, `DECAL_<ZONE>_TEX<n>`.
pub fn decal_slot(zone: usize, position: usize) -> u16 {
    97 + 8 * zone as u16 + position as u16
}

/// The zone and position of a decal slot.
pub fn position_of(slot: u16) -> Option<(usize, usize)> {
    let index = usize::from(slot.checked_sub(97)?);
    (index < ZONES * POSITIONS).then_some((index / POSITIONS, index % POSITIONS))
}

/// Whether a car slot is a layout's, the wide body's four included.
pub fn is_layout_slot(slot: u16) -> bool {
    (52..=62).contains(&slot)
}

/// `DUMMY_DECAL<n+1>`, which position n's run binds.
pub fn dummy(position: usize) -> u32 {
    bstring_hash("DUMMY_DECAL1").wrapping_add(position as u32)
}

/// The suffix a shape puts on a decal's `NAME` (`0x61FF40`).
pub fn suffix(shape: u32) -> Option<&'static str> {
    if shape == RECT {
        Some("_RECT")
    } else if shape == WIDE {
        Some("_WIDE")
    } else if shape == bstring_hash("SQUARE") {
        Some("_SQUARE")
    } else {
        None
    }
}

/// `0x43DB80`: a hash continued with more characters.
pub fn continue_hash(seed: u32, suffix: &str) -> u32 {
    suffix.bytes().fold(seed, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

/// One of a car's layouts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The part's hash, which the customisation record stores.
    pub hash: u32,
    pub zone: usize,
    /// The wide body it is for, `WIDE<k>` in its solid's name.
    pub wide: Option<u8>,
    /// Its solid's four levels of detail, by full-name hash.
    pub lods: [u32; 4],
    /// `NUM_DECALS`.
    pub positions: usize,
    pub shape: u32,
}

/// The number in a solid name's `_WIDE<k>_`.
fn wide_number(name: &str) -> Option<u8> {
    let at = name.find("_WIDE")? + 5;
    let digit = *name.as_bytes().get(at)?;
    digit.is_ascii_digit().then(|| digit - b'0')
}

/// A car's layouts, in the database's order (the order `0x61B980` lists).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layouts {
    pub all: Vec<Layout>,
}

impl Layouts {
    /// The car's own parts of types 37 to 47.
    pub fn parse(db: &PartsDatabase, car: &str) -> Self {
        let owner = bstring_hash(car);
        let mut all = Vec::new();
        for (type_, zone) in (37u8..=43)
            .zip(0usize..)
            .chain((44u8..=47).zip(LEFT_DOOR..))
        {
            for part in db
                .in_slot(type_)
                .filter(|part| part.kind == kind::CAR && db.owner_hash(part) == Some(owner))
            {
                let mut lods = [0u32; 4];
                for (lod, hash) in lods.iter_mut().enumerate() {
                    *hash = db.lod_hash(part, car, false, lod).unwrap_or(0);
                }
                let name = db.lod_name(part, car, false, 0).unwrap_or_default();
                all.push(Layout {
                    hash: part.hash,
                    zone,
                    wide: (type_ >= 44).then(|| wide_number(&name)).flatten(),
                    lods,
                    positions: db.attribute(part, attr::NUM_DECALS).unwrap_or(0) as usize,
                    shape: db.attribute(part, attr::SHAPE).unwrap_or(0),
                });
            }
        }
        Self { all }
    }

    pub fn find(&self, hash: u32) -> Option<&Layout> {
        self.all.iter().find(|layout| layout.hash == hash)
    }

    /// A zone's layouts the shop offers (`0x521940`): its own, or on a wide
    /// body the door's or quarter's wide-body ones.
    pub fn of_zone(&self, zone: usize, wide: bool) -> Vec<&Layout> {
        self.all
            .iter()
            .filter(|layout| layout.zone == zone && layout.wide.is_some() == wide)
            .collect()
    }

    /// The layout a zone draws: the one fitted, else its first
    /// (`0x637040`). On wide body `k` a door or quarter draws that kit's
    /// wide layout, the chosen one's if it is one (inferred: which the
    /// original draws there is not traced).
    pub fn drawn(&self, zone: usize, fitted: Option<u32>, wide: Option<u8>) -> Option<&Layout> {
        let fitted = fitted.and_then(|hash| self.find(hash));
        if let Some(kit) = wide.filter(|_| (LEFT_DOOR..=RIGHT_QUARTER).contains(&zone)) {
            return fitted
                .filter(|layout| layout.wide == Some(kit) && layout.zone == zone)
                .or_else(|| {
                    self.all
                        .iter()
                        .find(|layout| layout.zone == zone && layout.wide == Some(kit))
                });
        }
        fitted
            .filter(|layout| layout.zone == zone && layout.wide.is_none())
            .or_else(|| self.of_zone(zone, false).into_iter().next())
    }
}

/// One decal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decal {
    pub hash: u32,
    /// Its display name: `BBS`.
    pub name: String,
    pub level: u8,
    /// `NAME`, which its textures are named by.
    pub name_hash: u32,
    pub brand: u32,
}

impl Decal {
    /// The white one of its brand's two (`<NAME>_WHITE`), whose `NAME` is
    /// not its `BRAND_NAME`.
    pub fn white(&self) -> bool {
        self.name_hash != self.brand
    }

    /// Its texture for a layout's shape.
    pub fn texture(&self, shape: u32) -> Option<u32> {
        Some(continue_hash(self.name_hash, suffix(shape)?))
    }
}

/// The 186 decals, in the database's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalogue {
    pub decals: Vec<Decal>,
}

impl Catalogue {
    pub fn parse(db: &PartsDatabase) -> Self {
        let owner = bstring_hash("DECAL");
        let decals = db
            .in_slot(DECAL_TYPE)
            .filter(|part| db.owner_hash(part) == Some(owner))
            .map(|part| Decal {
                hash: part.hash,
                name: db.name(part).to_string(),
                level: part.level(),
                name_hash: db.attribute(part, attr::NAME).unwrap_or(0),
                brand: db.attribute(part, attr::BRAND_NAME).unwrap_or(0),
            })
            .collect();
        Self { decals }
    }

    pub fn find(&self, hash: u32) -> Option<&Decal> {
        self.decals.iter().find(|decal| decal.hash == hash)
    }

    /// One variant's decals, the overlay's list (`0x5204E0`).
    pub fn variant(&self, white: bool) -> Vec<&Decal> {
        self.decals
            .iter()
            .filter(|decal| decal.white() == white)
            .collect()
    }
}

/// What a decal costs (`0x514280`): item 76 at its level, level 4 free.
pub fn price(decal: &Decal, prices: &crate::shop_prices::Prices) -> u32 {
    if decal.level >= 4 {
        return 0;
    }
    prices.price(SHOP_ITEM, decal.level.max(1))
}

/// What a layout change is charged at checkout: item 76 at level 1, a level-0
/// part's price for that item alone (`0x514280`, `0x547570`).
pub fn layout_price(prices: &crate::shop_prices::Prices) -> u32 {
    prices.price(SHOP_ITEM, 1)
}

/// Where the Decal Shop is (`0x5469F0`'s states): the zones, a door's
/// positions or a quarter's layouts, a quarter layout's positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Top,
    Zone(usize),
    Layout { zone: usize, option: usize },
}

/// What a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open(Menu),
    /// Opens the list for a decal slot.
    Position(u16),
}

/// One row: its action, its icon in `FrontB.lzc` by hash, and its label's
/// key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub action: Action,
    pub icon: u32,
    /// The icon option's label (`0x520F90` keeps it at `+0x2C`): a file
    /// lacking it leaves the package's own text, which the port's row
    /// takes as nothing. Every language file holds them.
    pub label: &'static str,
}

const SLOT_LABELS: [&str; 8] = [
    "DECAL_SLOT1",
    "DECAL_SLOT2",
    "DECAL_SLOT3",
    "DECAL_SLOT4",
    "DECAL_SLOT5",
    "DECAL_SLOT6",
    "DECAL_SLOT7",
    "DECAL_SLOT8",
];

/// A menu's rows (`0x5469F0`): `wide` a wide body is fitted, which takes a
/// quarter panel's second layout away.
pub fn rows(menu: Menu, wide: bool) -> Vec<Row> {
    let position = |zone: usize, n: usize, icon: u32| Row {
        action: Action::Position(decal_slot(zone, n)),
        icon,
        label: SLOT_LABELS[n],
    };
    match menu {
        Menu::Top => vec![
            Row {
                action: Action::Position(decal_slot(WINDSHIELD, 0)),
                icon: 0x52DE_D91D,
                label: "DECAL_ZONE_WINDSHIELD",
            },
            Row {
                action: Action::Position(decal_slot(REAR_WINDOW, 0)),
                icon: 0xAC79_37B4,
                label: "DECAL_ZONE_REARWINDOW",
            },
            Row {
                action: Action::Open(Menu::Zone(LEFT_DOOR)),
                icon: 0xDA88_B711,
                label: "DECAL_ZONE_LEFTDOOR",
            },
            Row {
                action: Action::Open(Menu::Zone(RIGHT_DOOR)),
                icon: 0xC9A9_67C4,
                label: "DECAL_ZONE_RIGHTDOOR",
            },
            Row {
                action: Action::Open(Menu::Zone(LEFT_QUARTER)),
                icon: 0x2C71_0C4D,
                label: "DECAL_ZONE_LEFTPANEL",
            },
            Row {
                action: Action::Open(Menu::Zone(RIGHT_QUARTER)),
                icon: 0xFFA7_D360,
                label: "DECAL_ZONE_RIGHTPANEL",
            },
        ],
        Menu::Zone(zone @ (LEFT_DOOR | RIGHT_DOOR)) => {
            let first_icon = if zone == LEFT_DOOR {
                0xFE95_7F48u32
            } else {
                0x2E40_EADB
            };
            (0..6)
                .map(|n| position(zone, n, first_icon.wrapping_add(n as u32)))
                .collect()
        }
        Menu::Zone(zone @ (LEFT_QUARTER | RIGHT_QUARTER)) => {
            // The icons' numbers run opposite to the labels' in the data.
            let (one, two) = if zone == LEFT_QUARTER {
                (0x13AE_389Cu32, 0x13AE_389Bu32)
            } else {
                (0x5CED_1BE2, 0x5CED_1BE1)
            };
            let mut out = vec![Row {
                action: Action::Open(Menu::Layout { zone, option: 1 }),
                icon: one,
                label: "DECAL_LAYOUT1",
            }];
            if !wide {
                out.push(Row {
                    action: Action::Open(Menu::Layout { zone, option: 2 }),
                    icon: two,
                    label: "DECAL_LAYOUT2",
                });
            }
            out
        }
        Menu::Layout { zone, option } => {
            let left = zone == LEFT_QUARTER;
            if option == 1 {
                vec![position(
                    zone,
                    0,
                    if left { 0x13AE_389C } else { 0x5CED_1BE2 },
                )]
            } else {
                let first = if left { 0xC813_D5BBu32 } else { 0x392F_21C1 };
                (0..2)
                    .map(|n| position(zone, n, first.wrapping_add(n as u32)))
                    .collect()
            }
        }
        Menu::Zone(_) => Vec::new(),
    }
}

/// Where BACK goes from a menu; `None` out of the Decal Shop.
pub fn parent(menu: Menu) -> Option<Menu> {
    match menu {
        Menu::Top => None,
        Menu::Zone(_) => Some(Menu::Top),
        Menu::Layout { zone, .. } => Some(Menu::Zone(zone)),
    }
}

/// The row a menu was opened from in its parent, for the cursor coming
/// back.
pub fn row_in_parent(menu: Menu, wide: bool) -> usize {
    parent(menu).map_or(0, |up| {
        rows(up, wide)
            .iter()
            .position(|row| row.action == Action::Open(menu))
            .unwrap_or(0)
    })
}

/// A car's decal setup out of its customisation slots: each zone's layout
/// (52 to 58) and each position's decal (97 to 152).
pub fn setup(
    part: &dyn Fn(u16) -> Option<u32>,
) -> ([Option<u32>; ZONES], [Option<u32>; ZONES * POSITIONS]) {
    (
        std::array::from_fn(|zone| part(layout_slot(zone))),
        std::array::from_fn(|index| part(97 + index as u16)),
    )
}

/// Every icon the Decal Shop's rows take, for the front end to load.
pub fn all_icons() -> Vec<u32> {
    let mut menus = vec![Menu::Top];
    for zone in [LEFT_DOOR, RIGHT_DOOR, LEFT_QUARTER, RIGHT_QUARTER] {
        menus.push(Menu::Zone(zone));
    }
    for zone in [LEFT_QUARTER, RIGHT_QUARTER] {
        for option in [1, 2] {
            menus.push(Menu::Layout { zone, option });
        }
    }
    let mut icons: Vec<u32> = menus
        .into_iter()
        .flat_map(|menu| rows(menu, false))
        .map(|row| row.icon)
        .collect();
    icons.sort_unstable();
    icons.dedup();
    icons
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Option<PartsDatabase> {
        let raw = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let bytes = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        };
        PartsDatabase::parse(&bytes)
    }

    /// The slots and hashes the executable uses (`0x802DE8`, `0x61FF40`).
    #[test]
    fn the_slots_are_the_executables() {
        assert_eq!(decal_slot(WINDSHIELD, 0), 105);
        assert_eq!(decal_slot(REAR_WINDOW, 0), 113);
        assert_eq!(decal_slot(LEFT_DOOR, 5), 126);
        assert_eq!(decal_slot(RIGHT_QUARTER, 1), 146);
        assert_eq!(position_of(138), Some((LEFT_QUARTER, 1)));
        assert_eq!(position_of(153), None);
        assert_eq!(dummy(0), 0x910E_6654);
        assert_eq!(dummy(7), 0x910E_665B);
        assert_eq!(bstring_hash("DECAL"), MATERIAL);
        assert_eq!(bstring_hash("RECT"), RECT);
        assert_eq!(bstring_hash("WIDE"), WIDE);
    }

    /// `0x5469F0`'s rows: six zones, a door's six positions, a quarter's two
    /// layouts (one on a wide body) of one and two positions; the hood's
    /// state has no row.
    #[test]
    fn the_shop_has_six_zones() {
        let top = rows(Menu::Top, false);
        assert_eq!(top.len(), 6);
        assert!(top
            .iter()
            .all(|row| row.action != Action::Open(Menu::Zone(HOOD))));
        assert_eq!(rows(Menu::Zone(LEFT_DOOR), false).len(), 6);
        assert_eq!(rows(Menu::Zone(RIGHT_QUARTER), false).len(), 2);
        assert_eq!(rows(Menu::Zone(RIGHT_QUARTER), true).len(), 1);
        let two = rows(
            Menu::Layout {
                zone: LEFT_QUARTER,
                option: 2,
            },
            false,
        );
        assert_eq!(
            two.iter().map(|row| row.action).collect::<Vec<_>>(),
            [Action::Position(137), Action::Position(138)]
        );
        assert_eq!(
            row_in_parent(
                Menu::Layout {
                    zone: LEFT_QUARTER,
                    option: 2
                },
                false
            ),
            1
        );
    }

    /// The 240SX's layouts (`decalprobe`): a door's one of six positions, a
    /// quarter's two of one and two, the wide bodies' four a zone; and the
    /// 186 decals, each brand in colour and white, BBS's textures by hash.
    #[test]
    fn the_240sx_layouts_and_the_decals() {
        let Some(db) = db() else {
            return;
        };
        let layouts = Layouts::parse(&db, "240SX");
        let door = layouts.of_zone(LEFT_DOOR, false);
        assert_eq!(door.len(), 1);
        assert_eq!(door[0].positions, 6);
        assert_eq!(door[0].shape, RECT);
        let quarter = layouts.of_zone(LEFT_QUARTER, false);
        assert_eq!(
            quarter
                .iter()
                .map(|layout| layout.positions)
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(layouts.of_zone(RIGHT_QUARTER, true).len(), 4);
        assert_eq!(layouts.of_zone(WINDSHIELD, false)[0].shape, WIDE);
        assert_eq!(
            layouts.drawn(LEFT_QUARTER, None, None).map(|l| l.positions),
            Some(1)
        );
        assert_eq!(
            layouts
                .drawn(RIGHT_DOOR, None, Some(3))
                .and_then(|layout| layout.wide),
            Some(3)
        );
        let catalogue = Catalogue::parse(&db);
        assert_eq!(catalogue.decals.len(), 186);
        assert_eq!(catalogue.variant(true).len(), 93);
        let bbs = catalogue
            .variant(false)
            .into_iter()
            .find(|decal| decal.name == "BBS")
            .expect("BBS");
        assert_eq!(bbs.texture(RECT), Some(0x1581_8463));
        assert_eq!(bbs.texture(WIDE), Some(0x1584_535E));
        assert_eq!(bbs.level, 1);
    }
}
