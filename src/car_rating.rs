//! The Visual Rating's number (item 149, research note N6,
//! `tools/research-next/NEXT.md` "N6", `n6_rating.py`, `n6_career.py`): what
//! a car's fitted looks are worth, as the shops and the career read it.
//!
//! - **A part's category** (`0x501D70`, its table `0x501920` fills at
//!   `0x837D30`): by the car slot the part sits in, with the special rules of
//!   the base paint (slot 63, by the part's `BRAND_NAME`), the four vinyl
//!   layers (slots 64 to 67, by the part's index in its level), the carbon
//!   fibre parts, the spinners on the front wheel and the hood's own index 5,
//!   the split hood. A key's first attribute is the one read (`0x60FEF0`).
//! - **Its points** (`0x501860`, `0x5142E0`): none at level 0; at levels 1 to
//!   3 the low word of the category's lane in `GLOBALB.BUN`'s `0x34A1C`
//!   (`0x83845C`; the high word of a lane is the shop's price,
//!   `shop_prices`), -1 meaning none; at level 4 the compiled cases of
//!   `0x5018C4`. A base paint that is the car's own (`+0x84C` of its record)
//!   is worth nothing.
//! - **The sum** (`0x5234C0`): the fitted parts' points over the car's 170
//!   slots, less slots 78 to 92 and 30, and, while slot 6 holds a part above
//!   level 0 (a wide body kit), less slots 1, 2 and 11, the bumpers and the
//!   skirts. Both wheel slots (29 and 30, the rim fitted to both) are worth
//!   the same category, and 30 is left out: a rim counts once.
//! - **The rating** (`0x7FA238`): the sum over 500, 10 from 5,000, kept as a
//!   float (`0x52355B`).
//! - **The career's reads of it** (`0x5331C0`, `0x541210`): the ten DVD gates
//!   and the photo reward, [`refresh`] and [`reward`]. The port has no career
//!   yet (item 70), so nothing calls them.
//!
//! What the executable holds is a constant here ([`SLOT_CATEGORY`],
//! [`DB_SLOT`] from `0x802960`, [`VINYL_CATEGORY`], [`unique_points`], the
//! scale); the content, the points table, the parts and the cars' stock
//! paints, is decoded from `GLOBALB.BUN`. The tests read the research's
//! vectors (`n6_rating.json`, `n6_career.json`) and every one of the 31,304
//! part and slot pairs of the shipped catalogue.

use std::collections::HashMap;

use crate::car_parts_db::{attr, Part, PartsDatabase};

/// The car's customisation slots (a `RideInfo` holds a part for each).
pub const SLOTS: usize = 170;
/// The rows of the points table.
pub const CATEGORIES: usize = 86;
/// The wide body kit's slot: the one `0x5234C0` reads first.
pub const WIDE_BODY_SLOT: usize = 6;
/// The base paint's slot (`BASE_PAINT`).
pub const BASE_PAINT_SLOT: usize = 63;

/// The category of the part in each slot (`0x501920`, stored at `0x837D30`),
/// 0 for none.
const SLOT_CATEGORY: [u8; SLOTS] = [
    0, 18, 17, 19, 19, 0, 22, 20, 0, 11, 0, 16, 12, 0, 15, 14, 21, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 13, 13, 33, 19, 0, 30, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 31, 0, 0, 0, 0, 0, 76,
    76, 76, 76, 76, 76, 76, 0, 0, 0, 0, 0, 0, 0, 0, 0, 40, 80, 79, 78, 82, 77, 81, 83, 84, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 85, 0, 0, 86, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76,
    76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76,
    76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 76, 32, 25,
    26, 27, 28, 27, 24, 35, 36, 29, 23, 23, 23, 23, 0, 0, 0,
];

/// The parts database's slot of each car slot (`0x802960`, which the parts
/// queries read, `r4_opponent_parts_db.py`).
pub const DB_SLOT: [u8; SLOTS] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 27, 28, 28, 29, 30, 31, 60, 61, 61, 62, 62, 63, 63, 61, 61, 61, 61, 62, 62, 32, 33, 34,
    35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 50, 50, 50, 50, 48, 48, 48, 48, 48, 48,
    48, 48, 48, 49, 49, 49, 49, 49, 49, 49, 49, 49, 49, 49, 49, 49, 49, 49, 49, 51, 51, 51, 51, 52,
    52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52,
    52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52, 52,
    52, 52, 52, 52, 52, 52, 52, 53, 54, 54, 54, 54, 55, 56, 57, 58, 59, 64, 65, 65, 65, 66, 67, 68,
];

/// The category of a vinyl layer's part by the part's index in its level
/// (`0x502020`, the table `0x501D70` indexes for slots 64 to 67).
const VINYL_CATEGORY: [u8; 28] = [
    41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 56, 57, 58, 59, 65, 66, 67, 60, 61, 64,
    62, 55, 63, 68,
];

/// The base paint's brands and their categories (`0x501D70`, compared as
/// `bStringHash` names, case-sensitive): `METAL`, `GLOSS`, `PEARL`,
/// `MUFFLER`, `RIM`, `HOSE`; any other brand is a metallic.
const PAINT_BRANDS: [(u32, u8); 6] = [
    (0x0343_7A52, 38),
    (0x02DA_AB07, 37),
    (0x0379_7533, 39),
    (0x0663_50F0, 78),
    (0x0000_DA27, 77),
    (0x0016_BDCE, 40),
];
const PAINT_BRAND_OTHER: u8 = 38;
/// `bStringHash("SPINNER")`: the brand that makes a front wheel a spinner.
const SPINNER_BRAND: u32 = 0xC8D1_A75E;

/// The slots the sum leaves out (`0x5234C0`): 78 to 92 and 30.
fn left_out(slot: usize) -> bool {
    (78..=92).contains(&slot) || slot == 30
}

/// The sum's scale (`0x7FA238` to `0x7FA288`): ratings 0 to 10, a point
/// count each, 500 apart.
const SCALE: [(i32, i32); 11] = [
    (0, 0),
    (1, 500),
    (2, 1000),
    (3, 1500),
    (4, 2000),
    (5, 2500),
    (6, 3000),
    (7, 3500),
    (8, 4000),
    (9, 4500),
    (10, 5000),
];

/// `0x7FA290`'s value when nothing overrides the rating (`0x7842A0`).
pub const NO_OVERRIDE: f32 = -1.0;

/// The points of a level-4 (unique) part by its category (`0x5018C4`'s
/// cases, selected by the bytes at `0x5018D4` for categories 11 to 75):
/// 400 for 11, 12, 13, 34, 74 and 75, 1,000 for 22, 100 for 62, none
/// elsewhere.
pub fn unique_points(category: i32) -> i32 {
    match category {
        11 | 12 | 13 | 34 | 74 | 75 => 400,
        22 => 1000,
        62 => 100,
        _ => 0,
    }
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn i16_at(bytes: &[u8], at: usize) -> Option<i16> {
    let b = bytes.get(at..at + 2)?;
    Some(i16::from_le_bytes([b[0], b[1]]))
}

/// The first career container's chunk `want` (a second container further on
/// is the demo's, as in `shop_prices`).
fn career_chunk(globalb: &[u8], want: u32) -> Option<&[u8]> {
    const CAREER_CONTAINER: u32 = 0x8003_4A10;
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let id = u32_at(globalb, at)?;
        let end = at
            .checked_add(8)?
            .checked_add(u32_at(globalb, at + 4)? as usize)?;
        if end > globalb.len() {
            return None;
        }
        if id == CAREER_CONTAINER {
            let mut inner = at + 8;
            while inner + 8 <= end {
                let child = u32_at(globalb, inner)?;
                let size = u32_at(globalb, inner + 4)? as usize;
                if child == want {
                    return globalb.get(inner + 8..inner + 8 + size);
                }
                inner = inner.checked_add(8)?.checked_add(size)?;
            }
            return None;
        }
        at = end;
    }
    None
}

// ---------------------------------------------------------------------------
// A part, its category and its points
// ---------------------------------------------------------------------------

/// A part as the rating reads it: its hash (`+0`), its tier byte (`+5`: the
/// level above, the index within the level below) and the two attributes the
/// category tests, the first of each key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartView {
    pub hash: u32,
    pub tier: u8,
    /// `BRAND_NAME` (`0xEBB03E66`), 0 where absent.
    brand: u32,
    /// `CARBONFIBRE` (`0x721AFF7C`) set.
    carbon: bool,
}

impl PartView {
    /// A part of `hash` and `tier` with `attributes`, `(key, value)` in the
    /// database's order: the first of a key wins (`0x60FEF0`).
    pub fn new(hash: u32, tier: u8, attributes: &[(u32, u32)]) -> Self {
        let first = |key: u32| {
            attributes
                .iter()
                .find(|(each, _)| *each == key)
                .map_or(0, |&(_, value)| value)
        };
        Self {
            hash,
            tier,
            brand: first(attr::BRAND_NAME),
            carbon: first(attr::CARBONFIBRE) != 0,
        }
    }

    /// A database part: the same as [`PartView::new`] over its attributes,
    /// read in place (the index below builds twelve thousand of these).
    pub fn of(db: &PartsDatabase, part: &Part) -> Self {
        let (mut brand, mut carbon) = (None, None);
        for &index in db.attribute_indices(part) {
            let Some(&(key, value)) = db.attributes.get(usize::from(index)) else {
                continue;
            };
            if key == attr::BRAND_NAME && brand.is_none() {
                brand = Some(value);
            } else if key == attr::CARBONFIBRE && carbon.is_none() {
                carbon = Some(value);
            }
        }
        Self {
            hash: part.hash,
            tier: part.tier,
            brand: brand.unwrap_or(0),
            carbon: carbon.unwrap_or(0) != 0,
        }
    }

    /// The upgrade level, `0` stock to `4` unique (`0x5142E0`: the byte's
    /// top three bits).
    pub fn level(&self) -> u8 {
        self.tier >> 5
    }
}

/// The category of the part `part` in car slot `slot` (`0x501D70`): 0 for
/// none.
pub fn category(slot: usize, part: &PartView) -> u8 {
    let low = usize::from(part.tier & 0x1F);
    match slot {
        BASE_PAINT_SLOT => PAINT_BRANDS
            .iter()
            .find(|&&(brand, _)| brand == part.brand)
            .map_or(PAINT_BRAND_OTHER, |&(_, category)| category),
        64..=67 => VINYL_CATEGORY.get(low).copied().unwrap_or(0),
        _ if part.carbon => match slot {
            7 => 70,
            9 => 75,
            12 => 74,
            32 => 69,
            _ => 0,
        },
        29 if part.brand == SPINNER_BRAND => 33,
        9 if low == 5 => 34,
        _ => SLOT_CATEGORY.get(slot).copied().unwrap_or(0),
    }
}

/// The points table (`GLOBALB.BUN` `0x34A1C`, loaded by `0x512C00` to
/// `0x83845C`): 86 rows, one per category, of the three levels' lanes; the
/// first sixteen bits of a lane are the points, signed, -1 for none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Points {
    rows: [[i16; 3]; CATEGORIES],
}

impl Points {
    const ROW_BYTES: usize = 40;

    pub fn from_rows(rows: [[i16; 3]; CATEGORIES]) -> Self {
        Self { rows }
    }

    /// Out of an uncompressed `GLOBALB.BUN`: the first career container's
    /// table, `86 x 40` bytes, `[u32 category][3 x 12-byte lane]`.
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let table = career_chunk(globalb, 0x0003_4A1C)?;
        if table.len() != CATEGORIES * Self::ROW_BYTES {
            return None;
        }
        let mut rows = [[0i16; 3]; CATEGORIES];
        for (index, row) in rows.iter_mut().enumerate() {
            for (level, points) in row.iter_mut().enumerate() {
                *points = i16_at(table, index * Self::ROW_BYTES + 4 + 12 * level)?;
            }
        }
        Some(Self { rows })
    }

    /// The raw points of `category` (1-based) at `level` (`0x501860`): 0 at
    /// level 0 and outside categories 1 to 86; levels 1 to 3 the table's
    /// lane, 4 the unique cases. Levels 5 to 7 are no input the native code
    /// handles (it dereferences nothing), and no part of the shipped
    /// catalogue has one: they read 0.
    pub fn raw(&self, category: i32, level: u8) -> i32 {
        if level == 0 || category <= 0 || category > CATEGORIES as i32 {
            return 0;
        }
        match level {
            1..=3 => i32::from(self.rows[category as usize - 1][usize::from(level) - 1]),
            4 => unique_points(category),
            _ => 0,
        }
    }
}

/// What one fitted part adds (`0x5142E0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contribution {
    pub category: u8,
    pub level: u8,
    /// The points as the table gives them, -1 for none.
    pub raw: i32,
    /// A base paint that is the car's own: worth nothing.
    pub stock_paint: bool,
    pub points: i32,
}

/// The points of `part` in `slot` on a car whose own paint has the hash
/// `stock_paint` (`0x5142E0`): -1 reads 0, and so does the stock paint.
pub fn contribution(
    points: &Points,
    stock_paint: u32,
    slot: usize,
    part: &PartView,
) -> Contribution {
    let category = category(slot, part);
    let level = part.level();
    let raw = points.raw(i32::from(category), level);
    let stock = slot == BASE_PAINT_SLOT && part.hash == stock_paint;
    Contribution {
        category,
        level,
        raw,
        stock_paint: stock,
        points: if stock || raw == -1 { 0 } else { raw },
    }
}

// ---------------------------------------------------------------------------
// The fitted sum and the rating
// ---------------------------------------------------------------------------

/// A car's fitted parts by slot (a `RideInfo`'s `+0x590 + 4 x slot`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ride {
    parts: [Option<PartView>; SLOTS],
}

impl Default for Ride {
    fn default() -> Self {
        Self {
            parts: [None; SLOTS],
        }
    }
}

impl Ride {
    /// Fits `part` in `slot`, or empties it; a slot past the last is ignored.
    pub fn set(&mut self, slot: usize, part: Option<PartView>) {
        if let Some(each) = self.parts.get_mut(slot) {
            *each = part;
        }
    }

    pub fn part(&self, slot: usize) -> Option<&PartView> {
        self.parts.get(slot)?.as_ref()
    }
}

/// Whether the sum leaves `slot` out (`0x5234C0`), with a wide body kit
/// fitted or not.
pub fn excluded(slot: usize, wide_body: bool) -> bool {
    left_out(slot) || (wide_body && matches!(slot, 1 | 2 | 11))
}

/// The fitted parts' points, summed as the native 32-bit integer
/// (`0x5234C0`): every slot but the left out ones, the wide body kit's
/// level the top three bits of its tier byte.
pub fn fitted_sum(points: &Points, stock_paint: u32, ride: &Ride) -> i32 {
    let wide_body = ride
        .part(WIDE_BODY_SLOT)
        .is_some_and(|part| part.tier & 0xE0 != 0);
    let mut sum = 0i32;
    for (slot, part) in ride.parts.iter().enumerate() {
        let Some(part) = part else {
            continue;
        };
        if excluded(slot, wide_body) {
            continue;
        }
        sum = sum.wrapping_add(contribution(points, stock_paint, slot, part).points);
    }
    sum
}

/// The rating of a sum (`0x523550`): the linear interpolation between the
/// scale's knots, `(sum - low) / (high - low) x (rating step) + low rating`
/// kept wide and stored as a float, 10 from 5,000, 0 under 0.
pub fn scale(sum: i32) -> f32 {
    let (top_rating, top_points) = SCALE[SCALE.len() - 1];
    if sum >= top_points {
        return top_rating as f32;
    }
    for pair in SCALE.windows(2) {
        let ((low_rating, low_points), (high_rating, high_points)) = (pair[0], pair[1]);
        if low_points <= sum && sum <= high_points {
            let width = high_points - low_points;
            let fraction = if width == 0 {
                0.0
            } else {
                f64::from(sum - low_points) / f64::from(width)
            };
            return (fraction * f64::from(high_rating - low_rating) + f64::from(low_rating)) as f32;
        }
    }
    0.0
}

/// A car's rating (`0x5234C0`): `override_value`, when it is not
/// [`NO_OVERRIDE`], else the scale of the fitted sum.
pub fn fitted_rating(points: &Points, stock_paint: u32, ride: &Ride, override_value: f32) -> f32 {
    if override_value != NO_OVERRIDE {
        return override_value;
    }
    scale(fitted_sum(points, stock_paint, ride))
}

/// The hash of a car's own base paint (`+0x84C` of its `CarTypeInfo`
/// record), by the car's index in the table.
pub fn stock_paint_of(globalb: &[u8], model: usize) -> Option<u32> {
    let base = crate::car_suspension::car_table_base(globalb)?;
    u32_at(
        globalb,
        base + model * crate::car_suspension::RECORD_STRIDE + 0x84C,
    )
}

/// The database's parts by hash and slot, for finding the part a car slot
/// holds from the hash the port keeps (`player.custom`).
#[derive(Clone, Debug, Default)]
pub struct PartIndex {
    views: HashMap<(u32, u8), PartView>,
}

impl PartIndex {
    pub fn build(db: &PartsDatabase) -> Self {
        let mut views = HashMap::with_capacity(db.parts.len());
        for part in &db.parts {
            views
                .entry((part.hash, part.slot))
                .or_insert_with(|| PartView::of(db, part));
        }
        Self { views }
    }

    /// The part of `hash` that fits car slot `slot`.
    pub fn find(&self, slot: usize, hash: u32) -> Option<PartView> {
        let db_slot = *DB_SLOT.get(slot)?;
        self.views.get(&(hash, db_slot)).copied()
    }

    /// The ride that has each `(car slot, part hash)` fitted; a hash that
    /// fits no part of its slot fits nothing.
    pub fn ride(&self, fitted: impl IntoIterator<Item = (usize, u32)>) -> Ride {
        let mut ride = Ride::default();
        for (slot, hash) in fitted {
            ride.set(slot, self.find(slot, hash));
        }
        ride
    }
}

/// The ride of the Body shop's fitted parts and the Graphics and Specialties
/// shops' (`customisation`, `(car slot, hash)`), which win where both name a
/// slot (the split hood is the hood slot's own index, `0x501D70`).
pub fn ride_of(
    index: &PartIndex,
    catalogue: &crate::car_body::Catalogue,
    body: &crate::car_body::Fitted,
    customisation: &[(u16, u32)],
) -> Ride {
    let mut ride = Ride::default();
    for slot in crate::car_body::BodySlot::ALL {
        let Some(option) = catalogue.options(slot).get(body.choice[slot.index()]) else {
            continue;
        };
        let car_slot = slot.car_slot() as usize;
        ride.set(car_slot, index.find(car_slot, option.hash));
    }
    for &(slot, hash) in customisation {
        let slot = usize::from(slot);
        ride.set(slot, index.find(slot, hash));
    }
    ride
}

/// What a shop is showing on the car over what it has: the original's
/// preview customisation (`0x8389D0`) against the car as it stands
/// (`0x8392C0`). Each part is by car slot.
#[derive(Clone, Copy, Debug, Default)]
pub struct Showing<'a> {
    /// The Body shop's fitted set while a part is browsed, else the car's.
    pub body: Option<crate::car_body::Fitted>,
    /// The Graphics shop's cart, in the order it was filled, `None` taking a
    /// part off; the last word on a slot wins.
    pub cart: &'a [(u16, Option<u32>)],
    /// A base paint in the cart.
    pub paint_cart: Option<u32>,
    /// The base paint under the cursor.
    pub paint: Option<u32>,
    /// A vinyl, vinyl colour, decal or component paint under the cursor,
    /// `None` taking the slot's off.
    pub setup: Option<(u16, Option<u32>)>,
    /// Whether that vinyl is shown on its layer alone
    /// (`graphics_cart::browsed_alone`, `0x55C370`).
    pub alone: bool,
    /// The rim under the cursor on both wheels, `Some(None)` the car's own.
    pub rim: Option<Option<u32>>,
    /// A Car Specialties part under the cursor.
    pub specialty: Option<(u16, u32)>,
}

/// The Graphics and Specialties shops' parts as `showing` leaves them over
/// `customisation`: the cart's, then the base paint of the cart and the
/// cursor's, the setup part, the rim and the specialty under the cursor.
pub fn showing_customisation(customisation: &[(u16, u32)], showing: &Showing) -> Vec<(u16, u32)> {
    let mut parts = customisation.to_vec();
    let mut put = |slot: u16, part: Option<u32>| {
        parts.retain(|&(each, _)| each != slot);
        if let Some(hash) = part {
            parts.push((slot, hash));
        }
    };
    for &(slot, part) in showing.cart {
        put(slot, part);
    }
    if let Some(hash) = showing.paint_cart {
        put(BASE_PAINT_SLOT as u16, Some(hash));
    }
    if let Some(hash) = showing.paint {
        put(BASE_PAINT_SLOT as u16, Some(hash));
    }
    if let Some((slot, part)) = showing.setup {
        if showing.alone {
            for layer in crate::car_vinyls::LAYER_SLOTS {
                put(layer, None);
            }
        }
        put(slot, part);
    }
    if let Some(rim) = showing.rim {
        put(crate::car_rims::CAR_SLOT_FRONT, rim);
        put(crate::car_rims::CAR_SLOT_REAR, rim);
    }
    if let Some((slot, hash)) = showing.specialty {
        put(slot, Some(hash));
    }
    parts
}

/// The ride of the car as a shop shows it: `installed` is the Body shop's
/// fitted set as the car has it, `showing.body` the browsed one.
pub fn ride_showing(
    index: &PartIndex,
    catalogue: &crate::car_body::Catalogue,
    installed: &crate::car_body::Fitted,
    customisation: &[(u16, u32)],
    showing: &Showing,
) -> Ride {
    ride_of(
        index,
        catalogue,
        showing.body.as_ref().unwrap_or(installed),
        &showing_customisation(customisation, showing),
    )
}

/// The ride of a car the save keeps and nobody drives: a garage slot's
/// `CAREER_SLOT_n` record, which the crib's Car Select rates
/// (`0x55B1A0(0x511E00(0), 0)`, `0x5234C0`). Its body parts by their car
/// slots (`parts`, the Body shop's, `savegame::CarSave::parts`), then the
/// Graphics and Specialties shops' over them (`customisation`), as
/// [`ride_of`] builds the car in use's. A slot the save leaves stock holds a
/// level-0 part, worth nothing to [`fitted_sum`] and no wide body, so it
/// needs no catalogue.
pub fn saved_ride(
    index: &PartIndex,
    parts: &[(crate::car_body::BodySlot, u32)],
    customisation: &[(u16, u32)],
) -> Ride {
    let mut ride = Ride::default();
    for &(slot, hash) in parts {
        let car_slot = slot.car_slot() as usize;
        ride.set(car_slot, index.find(car_slot, hash));
    }
    for &(slot, hash) in customisation {
        let slot = usize::from(slot);
        ride.set(slot, index.find(slot, hash));
    }
    ride
}

// ---------------------------------------------------------------------------
// The career's reads of the rating
// ---------------------------------------------------------------------------

/// A row of the career's objectives (`GLOBALB.BUN` `0x34A16`, `0x40` bytes,
/// the name inline): what `0x5331C0` reads of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Objective {
    /// The row's place in the table.
    pub index: usize,
    /// `+0x20`: its hash, which the progress entry is found by.
    pub hash: u32,
    /// `+0x24`: 2 and 4 are the DVDs, 1 and 3 the magazines' pictures.
    pub kind: u8,
    /// `+0x25`: the stage it belongs to.
    pub stage: u8,
    /// `+0x26`: the cash the cover pays, signed.
    pub base_cash: i16,
    /// `+0x3C`: the rating it needs.
    pub threshold: f32,
}

impl Objective {
    const ROW_BYTES: usize = 0x40;

    /// Every row of the first career container's `0x34A16`.
    pub fn parse(globalb: &[u8]) -> Option<Vec<Objective>> {
        let table = career_chunk(globalb, 0x0003_4A16)?;
        Some(
            table
                .chunks_exact(Self::ROW_BYTES)
                .enumerate()
                .filter_map(|(index, row)| {
                    Some(Objective {
                        index,
                        hash: u32_at(row, 0x20)?,
                        kind: row[0x24],
                        stage: row[0x25],
                        base_cash: i16_at(row, 0x26)?,
                        threshold: f32::from_bits(u32_at(row, 0x3C)?),
                    })
                })
                .collect(),
        )
    }

    /// Whether `0x5331C0` gates on the row: a DVD of the stage asked about.
    pub fn is_dvd(&self) -> bool {
        matches!(self.kind, 2 | 4)
    }
}

/// A progress entry of the career (`0x512F10` finds one by hash): its state
/// is 0 unmet or 2 open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub hash: u32,
    pub state: u8,
}

/// What `0x5331C0` did to one DVD row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    pub index: usize,
    /// The rating reached the row's threshold.
    pub eligible: bool,
    /// A met row with no entry yet: one was made, and `0x5299B0` is given
    /// the threshold, truncated, as its message's parameter.
    pub new_entry: Option<i32>,
    /// A met row: `0x5253F0` is dispatched.
    pub dispatched: bool,
    /// An unmet row that had an entry: its state is back to 0.
    pub reset: bool,
}

/// What `0x5331C0` leaves after a pass over the objectives.
#[derive(Clone, Debug, PartialEq)]
pub struct Refresh {
    pub progress: Vec<Entry>,
    pub gates: Vec<Gate>,
    /// The career's byte `+0x8895`: the greatest threshold of the unmet
    /// rows, truncated to a byte; 0 with none unmet.
    pub next_threshold: u8,
    /// The row that threshold belongs to.
    pub next_row: Option<usize>,
}

/// The pass `0x5331C0` makes over the DVDs of `stage` at `rating`
/// (`0x541210`'s caller `0x5412D0` at the free-roam entry, `0x60A78C`): a
/// row whose threshold the rating has reached opens (state 2, its entry made
/// on the first time and the message told) and one it has not closes; of the
/// unmet rows the greatest threshold, strictly, is the next one asked.
pub fn refresh(rows: &[Objective], rating: f32, stage: u8, entries: &[Entry]) -> Refresh {
    let mut progress = entries.to_vec();
    let mut gates = Vec::new();
    let mut pending: Option<&Objective> = None;
    for row in rows.iter().filter(|row| row.is_dvd() && row.stage == stage) {
        let at = progress.iter().position(|entry| entry.hash == row.hash);
        if row.threshold <= rating {
            let new_entry = at.is_none().then_some(row.threshold as i32);
            let at = at.unwrap_or_else(|| {
                progress.push(Entry {
                    hash: row.hash,
                    state: 0,
                });
                progress.len() - 1
            });
            progress[at].state = 2;
            gates.push(Gate {
                index: row.index,
                eligible: true,
                new_entry,
                dispatched: true,
                reset: false,
            });
        } else {
            if let Some(at) = at {
                progress[at].state = 0;
            }
            if pending.map_or(true, |each| each.threshold < row.threshold) {
                pending = Some(row);
            }
            gates.push(Gate {
                index: row.index,
                eligible: false,
                new_entry: None,
                dispatched: false,
                reset: at.is_some(),
            });
        }
    }
    Refresh {
        progress,
        gates,
        next_threshold: pending.map_or(0, |row| (row.threshold as i32) as u8),
        next_row: pending.map(|row| row.index),
    }
}

/// The reward of a completed photo row (`0x541210`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reward {
    /// The rating-scaled bonus, truncated.
    pub bonus: i32,
    /// The row's own cash.
    pub base_cash: i16,
    pub total: i32,
    /// The bank after it, wrapped at 32 bits as the native add is.
    pub bank: u32,
}

/// `0x79BFC0`: what the bonus is lifted by before it is truncated, the float
/// nearest 0.005 (0.004999999888241291).
const REWARD_BIAS: f32 = 0.005;

/// The cash a completed photo row pays and the bank it leaves (`0x541210`):
/// the stored rating (`0x528410`) times the current stage's factor (its
/// `0x34A18` block's `+4`, signed) and a small bias, truncated, plus the
/// row's own cash (`+0x26`), added to the bank. It runs for any photo row
/// handed to it, a magazine's too.
pub fn reward(rating: f32, stage_factor: i16, base_cash: i16, bank: u32) -> Reward {
    // A float and a sixteen-bit factor multiply exactly in a double.
    let wide = f64::from(rating) * f64::from(stage_factor) + f64::from(REWARD_BIAS);
    let bonus = wide as i32;
    let total = bonus.wrapping_add(i32::from(base_cash));
    Reward {
        bonus,
        base_cash,
        total,
        bank: bank.wrapping_add(total as u32),
    }
}

/// Whether entering free roam refreshes the gates (`0x60A77E` calls
/// `0x500B60` and, on true, `0x5412D0` at `0x60A78C`, which runs `0x5331C0`
/// and the event list's refresh): the career's mode (`0x850078`) is 1, free
/// roam, and no race (`0x89E7B0`) is running. It is the entry's, not a check
/// every frame; N4's reload convergence, a return from a shop included, calls
/// it the same way.
pub fn refresh_on_entry(mode: i32, race: i32) -> bool {
    mode == 1 && race == 0
}

/// The stages' reward factors (`0x34A18`, `0x50` bytes a stage, `+4` a
/// signed word): 0, 0, 100, 100, 100, 100 in the shipped data.
pub fn stage_factors(globalb: &[u8]) -> Option<Vec<i16>> {
    let table = career_chunk(globalb, 0x0003_4A18)?;
    Some(
        table
            .chunks_exact(0x50)
            .filter_map(|row| i16_at(row, 4))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_parts_db::bstring_hash;
    use std::sync::OnceLock;

    fn globalb() -> Option<&'static [u8]> {
        static BUNDLE: OnceLock<Option<Vec<u8>>> = OnceLock::new();
        BUNDLE
            .get_or_init(|| {
                let raw = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
                Some(if raw.starts_with(b"JDLZ") {
                    gizmo_nfs::compression::decompress(&raw).ok()?
                } else {
                    raw
                })
            })
            .as_deref()
    }

    fn database() -> Option<&'static PartsDatabase> {
        static DATABASE: OnceLock<Option<PartsDatabase>> = OnceLock::new();
        DATABASE
            .get_or_init(|| PartsDatabase::parse(globalb()?))
            .as_ref()
    }

    fn points() -> Option<Points> {
        Points::parse(globalb()?)
    }

    #[test]
    fn the_names_hash_to_the_brands() {
        for (name, category) in [
            ("METAL", 38),
            ("GLOSS", 37),
            ("PEARL", 39),
            ("MUFFLER", 78),
            ("RIM", 77),
            ("HOSE", 40),
        ] {
            let hash = bstring_hash(name);
            assert_eq!(
                PAINT_BRANDS.iter().find(|&&(brand, _)| brand == hash),
                Some(&(hash, category)),
                "{name}"
            );
        }
        assert_eq!(bstring_hash("SPINNER"), SPINNER_BRAND);
    }

    /// The scale is the sum over 500 to 10, whole at the knots, for every
    /// sum the table can reach, and the float is the nearest to the exact
    /// quotient.
    #[test]
    fn the_scale_is_the_sum_over_five_hundred() {
        for sum in 0..=5_000i32 {
            let got = scale(sum);
            let exact = f64::from(sum) / 500.0;
            assert_eq!(got, exact as f32, "{sum}");
            if sum == 0 {
                assert_eq!(got, 0.0);
                continue;
            }
            let neighbours = [
                f32::from_bits(got.to_bits() - 1),
                f32::from_bits(got.to_bits() + 1),
            ];
            for other in neighbours {
                assert!(
                    (f64::from(got) - exact).abs() <= (f64::from(other) - exact).abs(),
                    "{sum}: {got} is not the nearest to {exact}"
                );
            }
        }
        assert_eq!(scale(5_001), 10.0);
        assert_eq!(scale(i32::MAX), 10.0);
        assert_eq!(scale(-1), 0.0);
        assert_eq!(scale(i32::MIN), 0.0);
        assert_eq!(scale(500), 1.0);
        assert_eq!(scale(890), 1.78_f32);
    }

    /// Reading a part's attributes in place is reading its list.
    #[test]
    fn a_view_reads_the_attributes_in_place() {
        let Some(db) = database() else {
            return;
        };
        for part in &db.parts {
            assert_eq!(
                PartView::of(db, part),
                PartView::new(part.hash, part.tier, &db.attributes_of(part)),
                "part {:08X}",
                part.hash
            );
        }
        // Some part carries each of the two attributes the category reads.
        assert!(db.parts.iter().any(|part| PartView::of(db, part).carbon));
        assert!(db
            .parts
            .iter()
            .any(|part| PartView::of(db, part).brand != 0));
    }

    #[test]
    fn a_car_slot_finds_its_part_by_hash() {
        let (Some(db), Some(_)) = (database(), points()) else {
            return;
        };
        let index = PartIndex::build(db);
        // No part of the catalogue shares a hash and a slot with another.
        let mut seen = std::collections::HashSet::new();
        for part in &db.parts {
            assert!(
                seen.insert((part.hash, part.slot)),
                "{:08X} in slot {} twice",
                part.hash,
                part.slot
            );
        }
        // A front wheel and a rear wheel take the same rim; a wheel is no
        // part of the roof.
        let rim = db
            .parts
            .iter()
            .find(|part| part.slot == 28 && part.tier >> 5 >= 1)
            .expect("a rim");
        assert_eq!(index.find(29, rim.hash), index.find(30, rim.hash));
        assert!(index.find(29, rim.hash).is_some());
        assert!(index.find(7, rim.hash).is_none());
        assert!(index.find(SLOTS, rim.hash).is_none());
        // The ride has what was fitted, and only the first rim counts.
        let ride = index.ride([(29, rim.hash), (30, rim.hash), (7, rim.hash)]);
        assert!(ride.part(29).is_some() && ride.part(30).is_some());
        assert!(ride.part(7).is_none());
    }

    /// The same rim on both wheels is worth its points once: slot 30 is left
    /// out of the sum.
    #[test]
    fn a_rim_counts_once() {
        let (Some(db), Some(points)) = (database(), points()) else {
            return;
        };
        let index = PartIndex::build(db);
        let rim = db
            .parts
            .iter()
            .filter(|part| part.slot == 28)
            .map(|part| PartView::of(db, part))
            .find(|view| {
                let c = contribution(&points, 0, 29, view);
                c.points > 0 && c.category == 13
            })
            .expect("an aftermarket rim");
        let one = index.ride([(29, rim.hash)]);
        let both = index.ride([(29, rim.hash), (30, rim.hash)]);
        assert_eq!(fitted_sum(&points, 0, &one), fitted_sum(&points, 0, &both));
        assert!(fitted_sum(&points, 0, &both) > 0);
    }

    /// The car's own paint is worth nothing; the same paint on another car
    /// is worth its points.
    #[test]
    fn a_cars_own_paint_is_worth_nothing() {
        let (Some(db), Some(points), Some(_)) = (database(), points(), globalb()) else {
            return;
        };
        // A pearl paint at level 3 (the vectors' own, made of a pearl's
        // attributes and a level).
        let pearl = db
            .parts
            .iter()
            .filter(|part| part.slot == DB_SLOT[BASE_PAINT_SLOT])
            .map(|part| PartView::of(db, part))
            .find(|view| category(BASE_PAINT_SLOT, view) == 39)
            .expect("a pearl paint");
        let paint = PartView {
            tier: 3 << 5 | (pearl.tier & 0x1F),
            ..pearl
        };
        let mut ride = Ride::default();
        ride.set(BASE_PAINT_SLOT, Some(paint));
        assert_eq!(fitted_sum(&points, 0, &ride), 50);
        assert_eq!(fitted_sum(&points, paint.hash, &ride), 0);
    }

    /// The Body shop's slots go to the original's car slots, and the other
    /// shops' list wins where both name one.
    #[test]
    fn the_body_shops_parts_take_their_car_slots() {
        use crate::car_body::{BodyOption, BodySlot, Catalogue, Fitted};
        let (Some(db), Some(points)) = (database(), points()) else {
            return;
        };
        let index = PartIndex::build(db);
        // The first part of a database slot and level that scores in its
        // slot's own category (a carbon fibre twin does not).
        let part_of = |slot: u8, level: u8| {
            let car_slot = DB_SLOT.iter().position(|&each| each == slot).unwrap();
            db.parts
                .iter()
                .find(|part| {
                    part.slot == slot
                        && part.level() == level
                        && category(car_slot, &PartView::of(db, part)) == SLOT_CATEGORY[car_slot]
                })
                .expect("a part")
        };
        let option = |part: &Part| BodyOption {
            label: db.name(part).to_string(),
            label_hash: None,
            hash: part.hash,
            level: part.level(),
            pieces: Vec::new(),
            solid: None,
            folder: None,
            texture_name: None,
            split: None,
            carbon: false,
            unpaintable: false,
        };
        let mut catalogue = Catalogue::default();
        for slot in BodySlot::ALL {
            catalogue.slots[slot.index()] =
                vec![option(part_of(DB_SLOT[slot.car_slot() as usize], 0))];
        }
        let bumper = part_of(1, 2);
        catalogue.slots[BodySlot::FrontBumper.index()].push(option(bumper));
        let mut body = Fitted::default();
        body.choice[BodySlot::FrontBumper.index()] = 1;
        let ride = ride_of(&index, &catalogue, &body, &[]);
        assert_eq!(ride.part(1).map(|part| part.hash), Some(bumper.hash));
        // Level 2 front bumper: item 18's 120 points.
        assert_eq!(fitted_sum(&points, 0, &ride), 120);
        // A customisation entry for the same slot replaces it.
        let other = part_of(1, 3);
        let ride = ride_of(&index, &catalogue, &body, &[(1, other.hash)]);
        assert_eq!(ride.part(1).map(|part| part.hash), Some(other.hash));
        assert_eq!(fitted_sum(&points, 0, &ride), 250);
        // A garage slot's car as the save keeps it (the Car Select's
        // `0x55B1A0(car, 0)`): only the parts not stock, by hash, rate as
        // the catalogue's fitted set does, its stock slots worth nothing.
        let saved = saved_ride(&index, &[(BodySlot::FrontBumper, bumper.hash)], &[]);
        assert_eq!(
            fitted_sum(&points, 0, &saved),
            fitted_sum(&points, 0, &ride_of(&index, &catalogue, &body, &[]))
        );
        let saved = saved_ride(
            &index,
            &[(BodySlot::FrontBumper, bumper.hash)],
            &[(1, other.hash)],
        );
        assert_eq!(saved.part(1).map(|part| part.hash), Some(other.hash));
        assert_eq!(fitted_sum(&points, 0, &saved), 250);
        assert_eq!(fitted_sum(&points, 0, &saved_ride(&index, &[], &[])), 0);
    }

    /// A shop's preview over the car as it stands: the cart, the cursor's
    /// paint, rim and setup part replace the car's own, a taken-off part
    /// leaves the slot empty, and what the preview does not name stays.
    #[test]
    fn a_shops_preview_goes_over_the_cars_parts() {
        let customisation = [(63u16, 100u32), (29, 200), (30, 200), (159, 300)];
        let showing = Showing {
            cart: &[(64, Some(1)), (159, None), (64, Some(2))],
            paint_cart: Some(10),
            paint: Some(11),
            setup: Some((97, Some(5))),
            rim: Some(None),
            specialty: Some((154, 7)),
            ..Showing::default()
        };
        let mut got = showing_customisation(&customisation, &showing);
        got.sort_unstable();
        // The cart's last word on 64, the cursor's paint over the cart's, no
        // rim on either wheel, the lamp taken off.
        assert_eq!(got, [(63, 11), (64, 2), (97, 5), (154, 7)]);
        let mut same = showing_customisation(&customisation, &Showing::default());
        same.sort_unstable();
        assert_eq!(same, [(29, 200), (30, 200), (63, 100), (159, 300)]);
        // A vinyl shown alone takes the other layers' off.
        let layers = [(64u16, 1u32), (65, 2), (105, 3)];
        for (alone, want) in [
            (false, vec![(64, 1), (65, 2), (66, 9), (105, 3)]),
            (true, vec![(66, 9), (105, 3)]),
        ] {
            let mut got = showing_customisation(
                &layers,
                &Showing {
                    setup: Some((66, Some(9))),
                    alone,
                    ..Showing::default()
                },
            );
            got.sort_unstable();
            assert_eq!(got, want);
        }
        // A rim under the cursor goes on both wheels.
        let mut rim = showing_customisation(
            &customisation,
            &Showing {
                rim: Some(Some(9)),
                ..Showing::default()
            },
        );
        rim.sort_unstable();
        assert_eq!(rim, [(29, 9), (30, 9), (63, 100), (159, 300)]);
    }

    /// The rating of a car with a part under the cursor rises by the part's
    /// points, and a wide body drops the bumpers it hides: the whole path a
    /// shop's meter takes.
    #[test]
    fn the_cursors_part_changes_the_rating() {
        use crate::car_body::{BodyOption, BodySlot, Catalogue, Fitted};
        let (Some(db), Some(points)) = (database(), points()) else {
            return;
        };
        let index = PartIndex::build(db);
        let part_of = |slot: u8, level: u8| {
            let car_slot = DB_SLOT.iter().position(|&each| each == slot).unwrap();
            db.parts
                .iter()
                .find(|part| {
                    part.slot == slot
                        && part.level() == level
                        && category(car_slot, &PartView::of(db, part)) == SLOT_CATEGORY[car_slot]
                })
                .expect("a part")
        };
        let option = |part: &Part| BodyOption {
            label: db.name(part).to_string(),
            label_hash: None,
            hash: part.hash,
            level: part.level(),
            pieces: Vec::new(),
            solid: None,
            folder: None,
            texture_name: None,
            split: None,
            carbon: false,
            unpaintable: false,
        };
        let mut catalogue = Catalogue::default();
        for slot in BodySlot::ALL {
            catalogue.slots[slot.index()] =
                vec![option(part_of(DB_SLOT[slot.car_slot() as usize], 0))];
        }
        let bumper = part_of(1, 3);
        catalogue.slots[BodySlot::FrontBumper.index()].push(option(bumper));
        let kit = part_of(6, 4);
        catalogue.slots[BodySlot::Widebody.index()].push(option(kit));
        let installed = Fitted::default();
        let sum = |showing: &Showing| {
            fitted_sum(
                &points,
                0,
                &ride_showing(&index, &catalogue, &installed, &[], showing),
            )
        };
        assert_eq!(sum(&Showing::default()), 0);
        // A level 3 front bumper under the cursor: 250 points, a gain.
        let mut browsed = installed;
        browsed.choice[BodySlot::FrontBumper.index()] = 1;
        assert_eq!(
            sum(&Showing {
                body: Some(browsed),
                ..Showing::default()
            }),
            250
        );
        // With the wide body kit (a unique, 1,000) the bumper is left out.
        let mut wide = browsed;
        wide.choice[BodySlot::Widebody.index()] = 1;
        assert_eq!(
            sum(&Showing {
                body: Some(wide),
                ..Showing::default()
            }),
            1000
        );
    }

    // The career.

    #[test]
    fn the_stage_factors_are_the_careers() {
        let Some(bundle) = globalb() else {
            return;
        };
        let factors = stage_factors(bundle).expect("the stages");
        assert_eq!(factors, [0, 0, 100, 100, 100, 100]);
    }
}
