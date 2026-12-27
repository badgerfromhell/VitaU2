//! The performance shop: what the original's packages fit to a car, and what
//! the fitted parts do to its record (2026-09-26).
//!
//! Read in `tools/research-run43/SHOPS.md` section 2. The shop sells nine
//! categories at three levels each, Street, Pro and Extreme; the packages are
//! career data in `GLOBALB.BUN` (`0x80034A10`, sub-chunk `0x34A15`), and every
//! car record carries the upgrade blocks the fitted parts move it toward
//! (`+0x450..+0x718`). The original:
//!
//! - fits a level by uninstalling the category and fitting every part of its
//!   packages 1 to L in order, each part removing the ones it excludes
//!   (`0x5A64A0`, `0x5A6320`);
//! - sums the fitted parts' lane values per category, skipping -1, into an
//!   amount `a` in [0, 1] (`0x5A6580`);
//! - applies each category to a copy of the record's physics block with `a`
//!   (`0x5AC4F0` and its callees, listed at [`upgrade_record`]).
//!
//! What a career has on offer by its stage is `shop_access`'s and what a
//! package costs `bank`'s; this module only fits. Aero, the tenth category,
//! comes from the body kits and is not sold. A unique performance part's
//! bonus ([`unique_bonuses`],
//! `0x5997E0`) lands on the upgraded record before the tuning, which takes
//! it off and puts it back round its own work (`0x5B4DC0`, `0x5B4780`).

use std::collections::BTreeMap;

/// The career container and the packages inside it.
const CAREER_CONTAINER: u32 = 0x8003_4A10;
const PACKAGES_CHUNK: u32 = 0x0003_4A15;
const PACKAGE_BYTES: usize = 0x17C;
const PART_BYTES: usize = 0x5C;
const PARTS_PER_PACKAGE: usize = 4;
/// The brands, `0x34A14` in the same container: `0x44` bytes each, the
/// name (`0x20`), the display name (`0x20`) and the name's `bStringHash`
/// (`0x4FFF40` and `0x4FFF00` find one by that hash).
const BRANDS_CHUNK: u32 = 0x0003_4A14;
const BRAND_BYTES: usize = 0x44;
/// A part names up to eight brands (`+0x0C` the count, `+0x10..` the hashes).
const BRANDS_PER_PART: usize = 8;
/// How many brands a car keeps (`0x503E10` fills the first empty of `0x44`
/// slots, the career car's `+0x6E0`).
pub const CAR_BRANDS: usize = 0x44;
/// The `PERF_PART_*` table at `0x803570` holds 68.
pub const PART_COUNT: usize = 68;
/// A car record, `CarTypeInfo`.
pub const RECORD_BYTES: usize = crate::car_suspension::RECORD_STRIDE;
/// The part ids whose fitting removes the speed limiter (`0x5A71C0`):
/// "Remove speed limiter" and the two that include it.
const SPEED_LIMITER_PARTS: [usize; 3] = [45, 46, 51];

/// Aero's number, the tenth category: its three packages are in the
/// career's data but no shop sells them; the body kit fits them.
pub const AERO: usize = 9;

/// The aero part a body slot fits at levels 1 to 3 (`0x6399D0`'s table):
/// the front bumper, the rear bumper, the skirts and the spoiler.
pub const AERO_PARTS: [[usize; 3]; 4] = [[56, 57, 58], [62, 63, 64], [59, 60, 61], [65, 66, 67]];

/// A category the shop sells, by `0x50E790`'s number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Weight = 0,
    Transmission = 1,
    Nitrous = 2,
    Engine = 3,
    Turbo = 4,
    Suspension = 5,
    Brakes = 6,
    Ecu = 7,
    Tires = 8,
}

pub const CATEGORY_COUNT: usize = 9;

/// The performance shop's category screen (`UI_ChoosePerformanceCategory`)
/// in `0x5304F0`'s order, each row appended by `0x530400` with its
/// category's number, icon and label: Engine, ECU, Transmission,
/// Suspension, Nitrous Oxide, Tires, Brakes, Weight Reduction, Turbo; in the
/// career, Performance Tuning / Dyno after them.
pub const SHOP_ORDER: [Category; CATEGORY_COUNT] = [
    Category::Engine,
    Category::Ecu,
    Category::Transmission,
    Category::Suspension,
    Category::Nitrous,
    Category::Tires,
    Category::Brakes,
    Category::Weight,
    Category::Turbo,
];

/// The level names, stock first: the package screen's Street, Pro and
/// Extreme.
pub const LEVEL_NAMES: [&str; 4] = ["Stock", "Street", "Pro", "Extreme"];

impl Category {
    pub const ALL: [Category; CATEGORY_COUNT] = [
        Category::Weight,
        Category::Transmission,
        Category::Nitrous,
        Category::Engine,
        Category::Turbo,
        Category::Suspension,
        Category::Brakes,
        Category::Ecu,
        Category::Tires,
    ];

    /// How many value lanes its parts carry (`0x5A6580`): transmission and
    /// suspension three, the rest one.
    pub fn lanes(self) -> usize {
        match self {
            Category::Transmission | Category::Suspension => 3,
            _ => 1,
        }
    }

    /// Its label's language hash: the icon option's (`0x5304F0` pushes
    /// each to `0x530400`, which keeps it at `+0x2C`, drawn on
    /// `ICON_TITLE`), `0x50E790`'s by the category's number. Every
    /// language file holds the nine.
    pub fn label(self) -> u32 {
        match self {
            Category::Weight => 0x758D_5E3C,
            Category::Transmission => 0x73AD_2F72,
            Category::Nitrous => 0xA788_6F38,
            Category::Engine => 0x026E_EA5E,
            Category::Turbo => 0xABD0_FF14,
            Category::Suspension => 0x9C34_C75F,
            Category::Brakes => 0xAA89_59AD,
            Category::Ecu => 0xA788_4765,
            Category::Tires => 0xABCA_6AEF,
        }
    }

    /// Its label's text in `strings`: nothing where a file lacks it (the
    /// icon option leaves the package's own, for which the port's row
    /// takes nothing).
    pub fn text(self, strings: &crate::language::Strings) -> String {
        strings.get(self.label()).unwrap_or_default().to_string()
    }

    /// Its name in the run log.
    pub fn log(self) -> &'static str {
        match self {
            Category::Weight => "weight",
            Category::Transmission => "transmission",
            Category::Nitrous => "nitrous",
            Category::Engine => "engine",
            Category::Turbo => "turbo",
            Category::Suspension => "suspension",
            Category::Brakes => "brakes",
            Category::Ecu => "ecu",
            Category::Tires => "tires",
        }
    }
}

/// One part of a package (`0x5C` bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: usize,
    /// Its name's language hash.
    pub name_hash: u32,
    /// Dollars.
    pub price: u32,
    /// Up to four lane values; -1 is none.
    pub lanes: [f32; 4],
    /// Parts this one removes when fitted.
    pub excludes: Vec<usize>,
    /// Parts it needs fitted first (none in the shipping data).
    pub needs: Vec<usize>,
    /// The brands it comes in, by hash, the brand screen's order; none for
    /// a part bought with no brand step (`0x569EE0` tests the count).
    pub brands: Vec<u32>,
}

/// One brand (`0x34A14`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brand {
    pub hash: u32,
    /// `SKUNK2`: its logo is the texture `DECAL_ICON_<name>` (`0x53B960`).
    pub name: String,
    /// `Skunk2`, what the brand screen prints under the logo.
    pub display: String,
}

impl Brand {
    /// The logo's texture hash (`0x53B960`: `DECAL_ICON_%s` of the name,
    /// `0x4FFF40`), which `FrontB.lzc` and `GLOBALB.BUN` ship.
    pub fn icon(&self) -> u32 {
        crate::car_parts_db::bstring_hash(&format!("DECAL_ICON_{}", self.name))
    }
}

/// The logo `0x53B960` binds when a brand's `DECAL_ICON_` is in no pack.
pub const BRAND_ICON_MISSING: u32 = 0x74CE_8C0B;

/// One package: a category's level.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub category: usize,
    pub level: usize,
    pub parts: Vec<Part>,
}

/// The shop's 30 packages.
#[derive(Clone, Debug, PartialEq)]
pub struct Shop {
    pub packages: Vec<Package>,
    /// Which category each part belongs to.
    part_category: BTreeMap<usize, usize>,
    /// The 35 brands the parts name.
    pub brands: Vec<Brand>,
    /// Every hash a package's part lists among its brands, any part id
    /// (`0x502310` reads the packages, not the part table), sorted.
    named: Vec<u32>,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

/// The first `0x80034A10` container's sub-chunk `chunk`, as `(payload,
/// size)`: the career's. A second copy further on is the demo's.
fn career_chunk(globalb: &[u8], chunk: u32) -> Option<(usize, usize)> {
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let id = u32_at(globalb, at)?;
        let size = u32_at(globalb, at + 4)? as usize;
        let end = at.checked_add(8)?.checked_add(size)?;
        if end > globalb.len() {
            return None;
        }
        if id == CAREER_CONTAINER {
            let mut inner = at + 8;
            while inner + 8 <= end {
                let child = u32_at(globalb, inner)?;
                let child_size = u32_at(globalb, inner + 4)? as usize;
                if child == chunk {
                    return Some((inner + 8, child_size));
                }
                inner = inner.checked_add(8)?.checked_add(child_size)?;
            }
            return None;
        }
        at = end;
    }
    None
}

fn packages_chunk(globalb: &[u8]) -> Option<(usize, usize)> {
    career_chunk(globalb, PACKAGES_CHUNK)
}

/// A fixed-length C string's text.
fn c_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes[..end].iter().map(|&b| b as char).collect()
}

/// The brands of `0x34A14`, in the chunk's order.
fn parse_brands(globalb: &[u8]) -> Vec<Brand> {
    let Some((payload, size)) = career_chunk(globalb, BRANDS_CHUNK) else {
        return Vec::new();
    };
    (0..size / BRAND_BYTES)
        .filter_map(|index| {
            let at = payload + index * BRAND_BYTES;
            Some(Brand {
                name: c_text(globalb.get(at..at + 0x20)?),
                display: c_text(globalb.get(at + 0x20..at + 0x40)?),
                hash: u32_at(globalb, at + 0x40)?,
            })
        })
        .collect()
}

impl Shop {
    /// Every part for nothing: the main menu's Customize installs without
    /// a bank (`0x566490`, `0x55A0C6` ask to apply outside the career).
    pub fn free(mut self) -> Self {
        for package in &mut self.packages {
            for part in &mut package.parts {
                part.price = 0;
            }
        }
        self
    }

    /// The packages out of an uncompressed `GLOBALB.BUN`.
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let (payload, size) = packages_chunk(globalb)?;
        let mut packages = Vec::new();
        let mut part_category = BTreeMap::new();
        let mut named = Vec::new();
        for index in 0..size / PACKAGE_BYTES {
            let at = payload + index * PACKAGE_BYTES;
            let category = u32_at(globalb, at)? as usize;
            let level = u32_at(globalb, at + 4)? as usize;
            let count = (u32_at(globalb, at + 8)? as usize).min(PARTS_PER_PACKAGE);
            let mut parts = Vec::with_capacity(count);
            for slot in 0..count {
                let part = at + 0x0C + slot * PART_BYTES;
                let ids = |from: usize, n: usize| -> Option<Vec<usize>> {
                    let mut out = Vec::new();
                    for k in 0..n {
                        let id = u32_at(globalb, part + from + 4 * k)?;
                        if (id as usize) < PART_COUNT {
                            out.push(id as usize);
                        }
                    }
                    Some(out)
                };
                let brand_count = (u32_at(globalb, part + 0x0C)? as usize).min(BRANDS_PER_PART);
                for k in 0..brand_count {
                    named.push(u32_at(globalb, part + 0x10 + 4 * k)?);
                }
                let id = u32_at(globalb, part)? as usize;
                if id >= PART_COUNT {
                    continue;
                }
                part_category.insert(id, category);
                parts.push(Part {
                    id,
                    name_hash: u32_at(globalb, part + 0x04)?,
                    price: u32_at(globalb, part + 0x08)?,
                    lanes: [
                        f32_at(globalb, part + 0x30)?,
                        f32_at(globalb, part + 0x34)?,
                        f32_at(globalb, part + 0x38)?,
                        f32_at(globalb, part + 0x3C)?,
                    ],
                    excludes: ids(0x40, 5)?,
                    needs: ids(0x54, 2)?,
                    brands: (0..brand_count)
                        .map(|k| u32_at(globalb, part + 0x10 + 4 * k))
                        .collect::<Option<Vec<u32>>>()?,
                });
            }
            packages.push(Package {
                category,
                level,
                parts,
            });
        }
        named.sort_unstable();
        named.dedup();
        (!packages.is_empty()).then_some(Shop {
            packages,
            part_category,
            brands: parse_brands(globalb),
            named,
        })
    }

    /// Whether a performance part names `brand` (`0x502310`): each of the
    /// packages (`0x8383F8`, `0x17C` bytes each), each of its parts (`+8`
    /// the count, `0x5C` bytes from `+0x0C`), each of the part's brands
    /// (`+0x0C` the count, from `+0x10`). The career's brand test
    /// (`0x529E80`) lets a brand no part names through.
    pub fn names_brand(&self, brand: u32) -> bool {
        self.named.binary_search(&brand).is_ok()
    }

    /// A shop with no packages whose parts name `named`, for the tests.
    #[cfg(test)]
    pub fn naming(mut named: Vec<u32>) -> Self {
        named.sort_unstable();
        Shop {
            packages: Vec::new(),
            part_category: BTreeMap::new(),
            brands: Vec::new(),
            named,
        }
    }

    /// The brand a hash names (`0x4FFF40`).
    pub fn brand(&self, hash: u32) -> Option<&Brand> {
        self.brands.iter().find(|brand| brand.hash == hash)
    }

    /// The brand screen for one part bought on its own (`0x569EE0` on the
    /// purchase's yes): its one row, or `None` when the part names no brand
    /// and is bought at once.
    pub fn brand_step_for_part(&self, id: usize) -> Option<BrandStep> {
        let part = self.part(id)?;
        (!part.brands.is_empty())
            .then(|| BrandStep::opened(vec![BrandRow::of(part, true)], BrandPurchase::Part(id)))
    }

    /// The brand screen for a package (`0x561D10` on the purchase's yes,
    /// `0x550330` building the rows): a row for each of its first four parts
    /// that names a brand, in the package's order, whether owned or not;
    /// `None` when its parts name no brand at all (`0x500160` sums the
    /// counts) and it is bought at once.
    pub fn brand_step_for_package(&self, category: Category, level: usize) -> Option<BrandStep> {
        let package = self.package(category, level)?;
        let rows = package
            .parts
            .iter()
            .take(PARTS_PER_PACKAGE)
            .filter(|part| !part.brands.is_empty())
            .map(|part| BrandRow::of(part, false))
            .collect::<Vec<_>>();
        (!rows.is_empty()).then(|| BrandStep::opened(rows, BrandPurchase::Package(category, level)))
    }

    /// Fits `level` of `category` (`0x5A64A0`): the category's parts come
    /// off, then every part of its packages 1 to `level` goes on in order,
    /// each removing what it excludes.
    pub fn install(&self, fitted: &mut [bool; PART_COUNT], category: Category, level: usize) {
        self.install_in(fitted, category as usize, level);
    }

    /// [`Shop::install`] by the category's number, [`AERO`] included.
    fn install_in(&self, fitted: &mut [bool; PART_COUNT], category: usize, level: usize) {
        for (&id, &owner) in &self.part_category {
            if owner == category {
                fitted[id] = false;
            }
        }
        for step in 1..=level.min(3) {
            for package in &self.packages {
                if package.category != category || package.level != step {
                    continue;
                }
                for part in &package.parts {
                    if part.needs.iter().any(|&need| !fitted[need]) {
                        continue;
                    }
                    for &gone in &part.excludes {
                        fitted[gone] = false;
                    }
                    fitted[part.id] = true;
                }
            }
        }
    }

    /// A category's amount and lanes out of what is fitted (`0x5A6580`):
    /// each lane the fitted parts' values summed, -1 skipped; the amount
    /// their mean; the lanes held to [0, 1] when the mean leaves it.
    pub fn amount(&self, fitted: &[bool; PART_COUNT], category: Category) -> (f32, [f32; 3]) {
        self.amount_in(fitted, category as usize, category.lanes())
    }

    /// [`Shop::amount`] by the category's number and its lane count.
    fn amount_in(
        &self,
        fitted: &[bool; PART_COUNT],
        category: usize,
        count: usize,
    ) -> (f32, [f32; 3]) {
        let mut lanes = [0.0f32; 3];
        for package in &self.packages {
            if package.category != category {
                continue;
            }
            for part in &package.parts {
                if !fitted[part.id] {
                    continue;
                }
                for (lane, value) in lanes.iter_mut().zip(part.lanes).take(count) {
                    if value != -1.0 {
                        *lane += value;
                    }
                }
            }
        }
        let mean = |lanes: &[f32; 3]| lanes[..count].iter().sum::<f32>() / count as f32;
        let mut amount = mean(&lanes);
        if !(0.0..=1.0).contains(&amount) {
            for lane in lanes.iter_mut().take(count) {
                *lane = lane.clamp(0.0, 1.0);
            }
            amount = mean(&lanes);
        }
        (amount.clamp(0.0, 1.0), lanes)
    }

    /// Everything the chosen levels fit, and each category's amount.
    pub fn fit(&self, levels: &Levels) -> Fitted {
        let mut parts = [false; PART_COUNT];
        for category in Category::ALL {
            self.install(&mut parts, category, levels.get(category));
        }
        self.fit_parts(parts)
    }

    /// The body kit's aero parts (`0x6399D0`, its gate `0x7FC290` set in
    /// v1.2): with a wide body of any level, aero's three packages whole
    /// (`0x5A64A0(3, 9)`); otherwise aero's parts come off and the front
    /// bumper, rear bumper, skirts and spoiler each fit [`AERO_PARTS`] at
    /// their level, a unique part's 4 counting as 3 and stock fitting none.
    /// `levels` in that order ([`crate::car_body::Fitted::aero_levels`]).
    pub fn fit_aero(&self, parts: &mut [bool; PART_COUNT], levels: [u8; 4], wide_body: bool) {
        if wide_body {
            self.install_in(parts, AERO, 3);
            return;
        }
        self.install_in(parts, AERO, 0);
        for (slot, &level) in levels.iter().enumerate() {
            if level != 0 {
                self.fit_part(parts, AERO_PARTS[slot][usize::from(level.min(3)) - 1]);
            }
        }
    }

    /// What every chosen level's parts cost together, as the package screen
    /// totals them before its 10% discount.
    pub fn total_price(&self, levels: &Levels) -> u32 {
        Category::ALL
            .into_iter()
            .map(|category| self.price(category, levels.get(category)))
            .sum()
    }

    /// The sum of a category's parts' prices up to `level`, what the package
    /// screen totals (before its 10% discount).
    pub fn price(&self, category: Category, level: usize) -> u32 {
        let mut fitted = [false; PART_COUNT];
        self.install(&mut fitted, category, level);
        self.packages
            .iter()
            .flat_map(|package| package.parts.iter())
            .filter(|part| fitted[part.id])
            .map(|part| part.price)
            .sum()
    }

    /// How many of a package's parts are on the car, of how many. A tier
    /// fits every lower tier's parts as well (`0x5A64A0`) and only a part's
    /// exclusions take one off, so a transmission's Street parts stay on
    /// under its Pro and Extreme while a turbo's stages replace each other.
    pub fn package_fitted(
        &self,
        fitted: &[bool; PART_COUNT],
        category: Category,
        level: usize,
    ) -> (usize, usize) {
        self.package(category, level).map_or((0, 0), |package| {
            (
                package.parts.iter().filter(|part| fitted[part.id]).count(),
                package.parts.len(),
            )
        })
    }

    /// What the fitted parts put on the car's look (`0x639xxx`, after the
    /// setup): the engine's database slot 13 part at level 3 when the
    /// Extreme engine, ECU and turbo packages are each whole on the car, 2
    /// with their Pro, else 0 (`0x599630`, a package with no parts counting
    /// whole); and the front brake's slot 27 part at level 1, 2 or 3 with
    /// performance part 40, 41 or 43 fitted, the first found, else 0
    /// (`0x599610`). The looks carry the skin's swatches the engine and
    /// calliper paints colour (item 18).
    pub fn looks(&self, fitted: &[bool; PART_COUNT]) -> (u8, u8) {
        let whole = |category: Category, level: usize| {
            self.package(category, level)
                .is_none_or(|package| package.parts.iter().all(|part| fitted[part.id]))
        };
        let engine_at = |level: usize| {
            [Category::Engine, Category::Ecu, Category::Turbo]
                .into_iter()
                .all(|category| whole(category, level))
        };
        let engine = if engine_at(3) {
            3
        } else if engine_at(2) {
            2
        } else {
            0
        };
        let brake = [(40usize, 1u8), (41, 2), (43, 3)]
            .into_iter()
            .find(|&(part, _)| fitted.get(part).copied().unwrap_or(false))
            .map_or(0, |(_, level)| level);
        (engine, brake)
    }

    /// One level's package alone: what the package screen lists under
    /// "Package Contents", and what its "Total Cost" adds up.
    pub fn package(&self, category: Category, level: usize) -> Option<&Package> {
        self.packages
            .iter()
            .find(|package| package.category == category as usize && package.level == level)
    }

    /// Everything `parts` fits, and each category's amount: the original
    /// sums what is fitted part by part (`0x5A6580`), however the parts came
    /// on, a package or one at a time.
    pub fn fit_parts(&self, parts: [bool; PART_COUNT]) -> Fitted {
        let mut amounts = [0.0f32; CATEGORY_COUNT];
        let mut lanes = [[0.0f32; 3]; CATEGORY_COUNT];
        for category in Category::ALL {
            let (amount, lane) = self.amount(&parts, category);
            amounts[category as usize] = amount;
            lanes[category as usize] = lane;
        }
        let (aero, aero_lanes) = self.amount_in(&parts, AERO, 2);
        Fitted {
            parts,
            amounts,
            lanes,
            aero,
            aero_lanes: [aero_lanes[0], aero_lanes[1]],
            tuning: None,
            race: None,
            unique: [false; UNIQUE_FLAGS],
        }
    }

    /// Fits a package the shop sells (`0x521340`, from both of the
    /// purchase's yeses, `0x5501E0` and `0x55C930`): each of its own parts
    /// in order through `0x5A6320`, what it excludes coming off. Unlike a
    /// level's fit ([`Shop::install`], `0x5A64A0`) the category's other
    /// parts stay and no lower package comes with it. Whether anything
    /// changed.
    pub fn fit_package(
        &self,
        parts: &mut [bool; PART_COUNT],
        category: Category,
        level: usize,
    ) -> bool {
        let Some(package) = self.package(category, level) else {
            return false;
        };
        let before = *parts;
        for part in &package.parts {
            // `0x5A6320` leaves a fitted part as it is.
            if !parts[part.id] {
                self.fit_part(parts, part.id);
            }
        }
        *parts != before
    }

    /// `0x521B90`: every part of the package on the car, the package
    /// screen's "already installed" (`0x559F80`), whatever else is.
    pub fn package_installed(
        &self,
        parts: &[bool; PART_COUNT],
        category: Category,
        level: usize,
    ) -> bool {
        self.package(category, level)
            .is_some_and(|package| package.parts.iter().all(|part| parts[part.id]))
    }

    /// `0x5303C0` over `0x521C10`: a part of the package whose first fitted
    /// exclusion is sold in a higher package (`0x5000A0`'s `+4`), so the
    /// question warns the package holds a part worse than one on the car
    /// (`0xFDDD0C23` buying, `0x0217453F` installing).
    pub fn package_downgrades(
        &self,
        parts: &[bool; PART_COUNT],
        category: Category,
        level: usize,
    ) -> bool {
        let level_of = |id: usize| {
            self.packages
                .iter()
                .find(|package| package.parts.iter().any(|part| part.id == id))
                .map(|package| package.level)
        };
        self.package(category, level).is_some_and(|package| {
            package.parts.iter().any(|part| {
                part.excludes
                    .iter()
                    .find(|&&gone| parts[gone])
                    .is_some_and(|&gone| match (level_of(part.id), level_of(gone)) {
                        (Some(own), Some(higher)) => own < higher,
                        _ => false,
                    })
            })
        })
    }

    /// The part `id`, wherever it is sold.
    pub fn part(&self, id: usize) -> Option<&Part> {
        self.packages
            .iter()
            .flat_map(|package| package.parts.iter())
            .find(|part| part.id == id)
    }

    /// Which category a part is sold in.
    pub fn category_of(&self, id: usize) -> Option<Category> {
        let owner = *self.part_category.get(&id)?;
        Category::ALL.into_iter().find(|&c| c as usize == owner)
    }

    /// Fits one part as a package fits each of its own (`0x5A6320`): what it
    /// excludes comes off first. False, and nothing changes, when a part it
    /// needs is not fitted (no shipping part needs one).
    pub fn fit_part(&self, parts: &mut [bool; PART_COUNT], id: usize) -> bool {
        let Some(part) = self.part(id) else {
            return false;
        };
        if part.needs.iter().any(|&need| !parts[need]) {
            return false;
        }
        for &gone in &part.excludes {
            parts[gone] = false;
        }
        parts[id] = true;
        true
    }

    /// A category's parts, package by package from Street, each with its
    /// level: the individual parts screen's list.
    pub fn category_parts(&self, category: Category) -> Vec<(usize, &Part)> {
        let mut out = Vec::new();
        for level in 1..=3 {
            if let Some(package) = self.package(category, level) {
                out.extend(package.parts.iter().map(|part| (level, part)));
            }
        }
        out
    }

    /// The level whose packages fit exactly what `parts` holds in
    /// `category`; `None` when the parts were chosen one by one into a set
    /// no level makes.
    pub fn level_of(&self, parts: &[bool; PART_COUNT], category: Category) -> Option<usize> {
        let own = |fitted: &[bool; PART_COUNT]| {
            self.part_category
                .iter()
                .filter(|(_, &owner)| owner == category as usize)
                .map(|(&id, _)| fitted[id])
                .collect::<Vec<_>>()
        };
        let have = own(parts);
        (0..=3).find(|&level| {
            let mut fitted = [false; PART_COUNT];
            self.install(&mut fitted, category, level);
            own(&fitted) == have
        })
    }

    /// The levels `parts` makes in each category; a category chosen part by
    /// part takes its highest fitted part's level.
    pub fn levels_of(&self, parts: &[bool; PART_COUNT]) -> Levels {
        let mut levels = Levels::default();
        for category in Category::ALL {
            let level = self.level_of(parts, category).unwrap_or_else(|| {
                self.category_parts(category)
                    .into_iter()
                    .filter(|(_, part)| parts[part.id])
                    .map(|(level, _)| level)
                    .max()
                    .unwrap_or(0)
            });
            levels.set(category, level);
        }
        levels
    }
}

/// What a purchase buys: one part, or a category's package at a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrandPurchase {
    Part(usize),
    Package(Category, usize),
}

/// A brand slot no row filled: `0x521B00` and `0x54FE50` put the
/// customisation manager's slots back to -1 after each purchase.
pub const NO_BRAND: u32 = 0xFFFF_FFFF;

/// One row of the brand screen (`0x521E30`): a part that names brands, and
/// the one it shows, the first to begin with (`+0x5C` set to 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrandRow {
    pub part: usize,
    /// Its name's language hash.
    pub name_hash: u32,
    pub brands: Vec<u32>,
    pub chosen: usize,
    /// The widget's live byte (`+0x28`, `0x51E1B0`'s last argument): a
    /// part bought on its own is always live (`0x550330` passes 1), a
    /// package's part only with more than one brand (`1 < count`). The
    /// widget menu's step passes over a row that is not (`0x5390E0`) and
    /// hands it no LEFT or RIGHT (`0x556020`).
    pub active: bool,
}

impl BrandRow {
    fn of(part: &Part, alone: bool) -> Self {
        BrandRow {
            part: part.id,
            name_hash: part.name_hash,
            brands: part.brands.clone(),
            chosen: 0,
            active: alone || part.brands.len() > 1,
        }
    }

    /// The brand it shows.
    pub fn brand(&self) -> u32 {
        self.brands
            .get(self.chosen)
            .or(self.brands.first())
            .copied()
            .unwrap_or(NO_BRAND)
    }

    /// Whether it has a brand to change to: `0x550330` builds such a row
    /// live, and `0x55C930` hides "Change Brand" on one with fewer than two.
    pub fn has_choice(&self) -> bool {
        self.brands.len() > 1
    }

    /// LEFT (`0x9120409E`) steps on to the next brand and RIGHT
    /// (`0xB5971BF1`) back to the one before, each wrapping round at the
    /// ends (`0x521E90`).
    pub fn step(&mut self, left: bool) {
        let count = self.brands.len();
        if count == 0 {
            return;
        }
        self.chosen = if left {
            (self.chosen + 1) % count
        } else {
            (self.chosen + count - 1) % count
        };
    }
}

/// The brand screen (`UI_PerformanceBrandSelect.fng`, factory `0x554B80`,
/// handler `0x55C930`): between a purchase's yes and its payment, a row for
/// each part that names brands; UP and DOWN move between the rows, LEFT and
/// RIGHT change a row's brand, and Continue pays, owns and installs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrandStep {
    pub rows: Vec<BrandRow>,
    pub selected: usize,
    pub purchase: BrandPurchase,
}

impl BrandStep {
    /// The screen as it opens, focused as the widget menu's `0x539650(0)`
    /// leaves it (`0x550330`'s last call; the screen has no `+0x68`
    /// button): on the first live row, or on the first row when none is.
    fn opened(rows: Vec<BrandRow>, purchase: BrandPurchase) -> Self {
        let selected = rows.iter().position(|row| row.active).unwrap_or(0);
        BrandStep {
            rows,
            selected,
            purchase,
        }
    }

    /// UP and DOWN as the widget menu steps (`0x5390E0`): from the row it
    /// is on, none past an end, row by row until one is live or the end
    /// row is reached, which it stops on live or not.
    pub fn move_row(&mut self, down: bool) {
        let last = self.rows.len().saturating_sub(1);
        let mut at = self.selected.min(last);
        while (down && at < last) || (!down && at > 0) {
            at = if down { at + 1 } else { at - 1 };
            if self.rows[at].active {
                break;
            }
        }
        self.selected = at;
    }

    /// LEFT or RIGHT on the selected row, which a live row alone takes
    /// (`0x556020` hands it to the widget's `+4`, `0x521E90`): whether it
    /// did, and so plays the widget's sound.
    pub fn step(&mut self, left: bool) -> bool {
        match self.rows.get_mut(self.selected) {
            Some(row) if row.active => {
                row.step(left);
                true
            }
            _ => false,
        }
    }

    /// The brands Continue records on the car ([`recorded_brands`]).
    pub fn recorded(&self, shop: &Shop, owned: &dyn Fn(usize) -> bool) -> Vec<u32> {
        let slots = self.rows.iter().map(BrandRow::brand).collect::<Vec<_>>();
        recorded_brands(shop, self.purchase, &slots, owned)
    }
}

/// The brands a purchase records on the car (`0x503E10`), from the brand
/// screen's slots in its rows' order (`0x521EF0` writes them to the
/// customisation manager's `+0x34` on Continue; none without the screen):
/// a part bought on its own records the first slot (`0x521B00`); a package
/// records, for each of its parts not owned before, the slot of that part's
/// index in the package (`0x54FE50`). The two orders differ where a part
/// with no brand comes before one with brands (Pro Transmission's
/// differential before its clutch): the original then records the later
/// part's brand for the earlier one, and none for the later. Kept. A slot
/// no row filled records none, -1, which takes a place in the list too.
pub fn recorded_brands(
    shop: &Shop,
    purchase: BrandPurchase,
    slots: &[u32],
    owned: &dyn Fn(usize) -> bool,
) -> Vec<u32> {
    let slot = |index: usize| slots.get(index).copied().unwrap_or(NO_BRAND);
    match purchase {
        BrandPurchase::Part(_) => vec![slot(0)],
        BrandPurchase::Package(category, level) => shop
            .package(category, level)
            .map(|package| {
                package
                    .parts
                    .iter()
                    .enumerate()
                    .filter(|(_, part)| !owned(part.id))
                    .map(|(index, _)| slot(index))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// A car's brand list after a purchase (`0x503E10`): each brand into the
/// first empty of its [`CAR_BRANDS`] slots, none included; once they are
/// full the rest are dropped. The career looks a brand up in every car's
/// list to offer that brand's decals (`0x529E80`, `0x502310`, `0x53B500`).
pub fn record_brands(list: &mut Vec<u32>, brands: &[u32]) {
    for &brand in brands {
        if list.len() < CAR_BRANDS {
            list.push(brand);
        }
    }
}

/// A level, 0 to 3, per category.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Levels(pub [u8; CATEGORY_COUNT]);

impl Levels {
    pub fn get(&self, category: Category) -> usize {
        usize::from(self.0[category as usize].min(3))
    }

    pub fn set(&mut self, category: Category, level: usize) {
        self.0[category as usize] = level.min(3) as u8;
    }

    /// The engine sound's level (`0x4593B0`): 3, 2 or 1 as the Extreme, Pro
    /// or Street engine part is fitted, which is the engine package's level.
    pub fn engine_sound_level(&self) -> usize {
        self.get(Category::Engine)
    }

    /// `name=level` for each category not stock, or `stock`.
    pub fn summary(&self) -> String {
        let parts = Category::ALL
            .into_iter()
            .filter(|&category| self.get(category) > 0)
            .map(|category| format!("{}={}", category.log(), LEVEL_NAMES[self.get(category)]))
            .collect::<Vec<_>>();
        if parts.is_empty() {
            "stock".to_string()
        } else {
            parts.join(" ")
        }
    }
}

/// What a set of levels fits, and the amount each category comes to.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    pub parts: [bool; PART_COUNT],
    pub amounts: [f32; CATEGORY_COUNT],
    pub lanes: [[f32; 3]; CATEGORY_COUNT],
    /// Aero's amount and its front and rear lanes, from the body kit's
    /// parts ([`Shop::fit_aero`]).
    pub aero: f32,
    pub aero_lanes: [f32; 2],
    /// The tuning profile the record is built with (`car_tuning`), free
    /// roam's Circuit; `None` builds it untuned, as all 41 bytes at 100 do.
    pub tuning: Option<crate::car_tuning::Setup>,
    /// A test run's race mode, whose changes follow the tuning
    /// (`test_track::race_mode`); `None` in free roam.
    pub race: Option<crate::test_track::Mode>,
    /// The unique performance parts fitted, by performance index (the
    /// config's flag words at `+0x28`, `0x521430`).
    pub unique: [bool; UNIQUE_FLAGS],
}

/// The ten flag words a unique performance part sets.
pub const UNIQUE_FLAGS: usize = 10;

fn add_at(record: &mut [u8], at: usize, by: f32) {
    put(
        record,
        at,
        (f64::from(get(record, at)) + f64::from(by)) as f32,
    );
}

/// `0x5997E0` (`0x599D90` with `remove`): each unique flag's bonus from the
/// stock record (`stock`'s `+0x3C0` to `+0x44C`) on `record`: weight scales
/// the mass by `1 - w`; the gearbox's `+0x2D0` is set (and never undone);
/// nitrous `+0x3BC`, brakes `+0x384` and the four tyre lanes add theirs;
/// engine, turbo and ECU add a nine-point curve to the torque, turbo to the
/// boost too. Suspension (5) and aero (9) read nothing.
pub fn unique_bonuses(record: &mut [u8], stock: &[u8], flags: &[bool; UNIQUE_FLAGS], remove: bool) {
    let s = |at: usize| {
        if remove {
            -get(stock, at)
        } else {
            get(stock, at)
        }
    };
    for (k, _) in flags.iter().enumerate().filter(|(_, &on)| on) {
        match k {
            0 => {
                let keep = 1.0 - f64::from(get(stock, 0x3C0));
                let mass = f64::from(get(record, 0x220));
                put(
                    record,
                    0x220,
                    if remove { mass / keep } else { mass * keep } as f32,
                );
            }
            1 if !remove => put(record, 0x2D0, get(stock, 0x3C4)),
            2 => add_at(record, 0x3BC, s(0x3C8)),
            3 | 4 | 7 => {
                let curve = match k {
                    3 => 0x3E0,
                    4 => 0x428,
                    _ => 0x404,
                };
                for j in 0..9 {
                    add_at(record, 0x310 + 4 * j, s(curve + 4 * j));
                    if k == 4 {
                        add_at(record, 0x334 + 4 * j, s(curve + 4 * j));
                    }
                }
            }
            6 => add_at(record, 0x384, s(0x3CC)),
            8 => {
                for (at, from) in [
                    (0x1EC, 0x3D0),
                    (0x1F0, 0x3D8),
                    (0x20C, 0x3D4),
                    (0x210, 0x3DC),
                ] {
                    add_at(record, at, s(from));
                }
            }
            _ => {}
        }
    }
}

/// Where a record keeps each tier's gearbox (`car_driveline`'s own table,
/// kept here too for the probes that read parts without a driveline).
const GEARBOX_BLOCKS: [usize; 4] = [0x2C0, 0x460, 0x4A0, 0x4E0];

/// [`unique_bonuses`] on the runtime's form of a record. Its fitted gearbox
/// stays in its own block: the original has copied that block over the
/// stock one (`0x5A6BD0`) when the unique transmission sets the rear's
/// torque share, so the share set here is the fitted block's. Its torque
/// curve is without the turbo's, which its readers add: the original's has
/// the turbo's in it (`0x5A6E30`) and takes the unique turbo's once more,
/// so here the boost curve alone does.
fn runtime_bonuses(record: &mut [u8], stock: &[u8], fitted: &Fitted, remove: bool) {
    unique_bonuses(record, stock, &fitted.unique, remove);
    if fitted.unique[1] && !remove {
        let block = GEARBOX_BLOCKS[fitted.gearbox_tier()];
        put(record, block + 0x10, get(stock, 0x3C4));
    }
    if fitted.unique[4] {
        let back = if remove { 1.0 } else { -1.0 };
        for j in (0..36).step_by(4) {
            add_at(record, 0x310 + j, back * get(stock, 0x428 + j));
        }
    }
}

impl Fitted {
    pub fn amount(&self, category: Category) -> f32 {
        self.amounts[category as usize]
    }

    pub fn lane(&self, category: Category, lane: usize) -> f32 {
        self.lanes[category as usize][lane.min(2)]
    }

    /// Whether the record may differ from the stock one: any part fitted,
    /// those that move no category's amount included (the speed limiter's
    /// removal, 45), a unique part, or a test run's race mode, which changes
    /// a stock car too.
    pub fn is_upgraded(&self) -> bool {
        self.parts.iter().any(|&fitted| fitted)
            || self.unique.iter().any(|&fitted| fitted)
            || self.amounts.iter().any(|&amount| amount > 0.0)
            || self.aero > 0.0
            || self.race.is_some()
    }

    /// The same parts raced in `mode` (a test run).
    pub fn with_race(mut self, mode: Option<crate::test_track::Mode>) -> Self {
        self.race = mode;
        self
    }

    /// The same parts with the unique performance parts `indices` (0 to 9).
    pub fn with_unique(mut self, indices: &[u8]) -> Self {
        self.unique = [false; UNIQUE_FLAGS];
        for &i in indices {
            if let Some(flag) = self.unique.get_mut(usize::from(i)) {
                *flag = true;
            }
        }
        self
    }

    /// The same parts built with `setup`.
    pub fn with_tuning(mut self, setup: Option<crate::car_tuning::Setup>) -> Self {
        self.tuning = setup;
        self
    }

    /// The gearbox the transmission fits (`0x5A6BD0`): its third lane times
    /// three, rounded; 0 is the stock block.
    pub fn gearbox_tier(&self) -> usize {
        ((3.0 * self.lane(Category::Transmission, 2) + 0.5) as usize).min(3)
    }

    /// The engine sound's level as `0x4593B0` takes it from the parts: 3
    /// with Blueprint the Block (`0x18`), else 2 with the cat-back exhaust
    /// (`0x13`), else 1 with the Street muffler (`0x0F`), else 0.
    pub fn engine_sound_level(&self) -> usize {
        if self.parts[0x18] {
            3
        } else if self.parts[0x13] {
            2
        } else if self.parts[0x0F] {
            1
        } else {
            0
        }
    }
}

fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}

/// A record's float at `at`, and a write back.
fn get(record: &[u8], at: usize) -> f32 {
    f32_at(record, at).unwrap_or(0.0)
}

fn put(record: &mut [u8], at: usize, value: f32) {
    if let Some(bytes) = record.get_mut(at..at + 4) {
        bytes.copy_from_slice(&value.to_le_bytes());
    }
}

/// `record[at] = lerp(record[at], record[target], amount)` for `count`
/// floats.
fn lerp_block(record: &mut [u8], at: usize, target: usize, count: usize, amount: f32) {
    if amount == 0.0 {
        return;
    }
    for k in 0..count {
        let value = lerp(get(record, at + 4 * k), get(record, target + 4 * k), amount);
        put(record, at + 4 * k, value);
    }
}

/// `record[at] += record[gain] * amount` for `count` floats.
fn add_block(record: &mut [u8], at: usize, gain: usize, count: usize, amount: f32) {
    if amount == 0.0 {
        return;
    }
    for k in 0..count {
        let value = get(record, at + 4 * k) + get(record, gain + 4 * k) * amount;
        put(record, at + 4 * k, value);
    }
}

/// The categories applied to one record (`RECORD_BYTES`), as `0x5AC4F0`'s
/// callees apply them to the physics block. Offsets are from the record's
/// head:
///
/// - weight `0x5A6B50`: mass `+0x220` times `lerp(1, +0x450, a)`,
///   `+0x110 += +0x454 a`, `+0x270` toward `+0x458`;
/// - transmission `0x5A6BD0`: the gearbox tier ([`Fitted::gearbox_tier`],
///   which the reader picks rather than a copy here), `+0x2DC` and `+0x2D4`
///   toward `+0x4FC` and `+0x4F4` by lane 0, the engine's `+0x30C` plus
///   `+0x52C` by lane 1;
/// - nitrous: `+0x3B0` toward `+0x690`, `+0x3BC = +0x69C`;
/// - engine `0x5A6D00`: torque `+0x310` plus `+0x530 a`, engine braking
///   `+0x358` plus `+0x554 a`;
/// - turbo `0x5A6E30`: the turbo curve `+0x334` toward `+0x620`. The
///   original then adds it into `+0x310`; the runtime's reader adds it
///   (`car_driveline::find_turbo_curve`), so it is not added here;
/// - suspension `0x5A6FA0`: each axle's block (`+0x280`, `+0x2A0`) toward
///   `+0x6D0`/`+0x6F0`, lanes 0 to 3 and 5 to 7 by lane 0 and the anti-roll
///   lane 4 by lane 1; the wheels' mount heights `+0x128`/`+0x158` plus
///   `+0x714` and `+0x188`/`+0x1B8` plus `+0x718` by lane 0; `+0x118` minus
///   `+0x710` by lane 0; steering `+0x380` toward `+0x6CC` by lane 2;
/// - brakes `0x5A7140`: `+0x384..+0x38C` toward `+0x6C0..+0x6C8`;
/// - ECU `0x5A71C0`: the speed limit `+0x3A0` gone with parts 45, 46 or 51;
///   idle, redline and limiter `+0x300..+0x308` plus the level's block at
///   `+0x520 + 0x40 L`, `L = round(3a)`; torque plus `+0x5F0 a`, braking
///   plus `+0x614 a`;
/// - tyres `0x5A7360`: the five lanes at `+0x1E0` and `+0x200` toward
///   `+0x650` and `+0x670`;
/// - aero `0x5A74A0`, from the body kit: the front downforce `+0x374` plus
///   `+0x6A0 + +0x6B0` by the front lane, the rear `+0x378` plus
///   `+0x6A4 + +0x6B4` by the rear lane, `+0x37C` plus `+0x6A8 + +0x6B8`
///   by the amount.
///
/// Last, whatever is fitted, the inertia tensor `+0x230` is the body box's
/// (`+0x224..+0x22C`) at the new mass ([`box_inertia`]).
pub fn upgrade_record(record: &mut [u8], fitted: &Fitted) {
    let a = |category| fitted.amount(category);
    // Weight.
    let weight = a(Category::Weight);
    if weight > 0.0 {
        let mass = get(record, 0x220) * lerp(1.0, get(record, 0x450), weight);
        put(record, 0x220, mass);
    }
    add_block(record, 0x110, 0x454, 1, weight);
    lerp_block(record, 0x270, 0x458, 1, weight);
    // Transmission: the tier is the reader's to pick.
    let shift = fitted.lane(Category::Transmission, 0);
    lerp_block(record, 0x2DC, 0x4FC, 1, shift);
    lerp_block(record, 0x2D4, 0x4F4, 1, shift);
    add_block(
        record,
        0x30C,
        0x52C,
        1,
        fitted.lane(Category::Transmission, 1),
    );
    // Nitrous.
    let nitrous = a(Category::Nitrous);
    if nitrous > 0.0 {
        put(
            record,
            0x3B0,
            lerp(get(record, 0x3B0), get(record, 0x690), nitrous),
        );
        put(record, 0x3BC, get(record, 0x69C));
    }
    // Engine.
    let engine = a(Category::Engine);
    add_block(record, 0x310, 0x530, 9, engine);
    add_block(record, 0x358, 0x554, 3, engine);
    // Turbo.
    lerp_block(record, 0x334, 0x620, 9, a(Category::Turbo));
    // Suspension.
    let springs = fitted.lane(Category::Suspension, 0);
    let sway = fitted.lane(Category::Suspension, 1);
    let camber = fitted.lane(Category::Suspension, 2);
    for axle in 0..2 {
        let block = 0x280 + 0x20 * axle;
        let target = 0x6D0 + 0x20 * axle;
        for lane in 0..8 {
            let by = if lane == 4 { sway } else { springs };
            lerp_block(record, block + 4 * lane, target + 4 * lane, 1, by);
        }
    }
    for (wheel, gain) in [
        (0x128, 0x714),
        (0x158, 0x714),
        (0x188, 0x718),
        (0x1B8, 0x718),
    ] {
        add_block(record, wheel, gain, 1, springs);
    }
    add_block(record, 0x118, 0x710, 1, -springs);
    lerp_block(record, 0x380, 0x6CC, 1, camber);
    // Brakes.
    lerp_block(record, 0x384, 0x6C0, 3, a(Category::Brakes));
    // ECU.
    let ecu = a(Category::Ecu);
    if SPEED_LIMITER_PARTS.iter().any(|&part| fitted.parts[part]) {
        put(record, 0x3A0, 0.0);
    }
    let level = (3.0 * ecu + 0.5) as usize;
    if (1..=3).contains(&level) {
        add_block(record, 0x300, 0x520 + 0x40 * level, 3, 1.0);
    }
    add_block(record, 0x310, 0x5F0, 9, ecu);
    add_block(record, 0x358, 0x614, 3, ecu);
    // Tyres.
    let tires = a(Category::Tires);
    lerp_block(record, 0x1E0, 0x650, 5, tires);
    lerp_block(record, 0x200, 0x670, 5, tires);
    // Aero.
    if fitted.aero != 0.0 {
        for (at, gains, by) in [
            (0x374, [0x6A0, 0x6B0], fitted.aero_lanes[0]),
            (0x378, [0x6A4, 0x6B4], fitted.aero_lanes[1]),
            (0x37C, [0x6A8, 0x6B8], fitted.aero),
        ] {
            let value = (get(record, gains[0]) + get(record, gains[1])) * by + get(record, at);
            put(record, at, value);
        }
    }
    box_inertia(record);
}

/// `0x7875B0`: a box's inertia over its mass and the squares of its sides.
const BOX_INERTIA: f32 = 0.083_333_336;

/// `0x5AC4F0`'s tail: the inertia tensor (`+0x230`, sixteen lanes) set to
/// the identity (`0x43C780`) with the diagonal of a box of the body's three
/// dimensions (`+0x224..+0x22C`) at the record's mass, a twelfth
/// ([`BOX_INERTIA`]) of the mass times the squares of the two sides across
/// each axis. Every record ships its own box's to the bit, so a stock car
/// keeps its own. The unique weight part's bonus comes after it
/// (`0x5B4E07`) and does not move it.
fn box_inertia(record: &mut [u8]) {
    let f = |at: usize| f64::from(get(record, at));
    let (mass, x, y, z) = (f(0x220), f(0x224), f(0x228), f(0x22C));
    let across = |a: f64, b: f64| ((a * a + b * b) * mass * f64::from(BOX_INERTIA)) as f32;
    let diagonal = [across(z, y), across(z, x), across(x, y), 1.0];
    for lane in 0..16 {
        let value = if lane % 5 == 0 {
            diagonal[lane / 5]
        } else {
            0.0
        };
        put(record, 0x230 + 4 * lane, value);
    }
}

/// One car's record with the levels applied, wrapped as a bundle of one
/// `0x34600` chunk, so every record reader in the runtime reads it as it
/// reads `GLOBALB`: `car_suspension`, `car_driveline`, `car_aero` and
/// `gizmo_nfs::globalb::find_car` alike. `None` when the car or its bytes
/// are not there.
pub fn upgraded_bundle(globalb: &[u8], car_name: &str, fitted: &Fitted) -> Option<Vec<u8>> {
    let at = crate::car_suspension::find_record(globalb, car_name)?;
    let stock = globalb.get(at..at + RECORD_BYTES)?;
    let mut record = stock.to_vec();
    upgrade_record(&mut record, fitted);
    // The unique parts' bonuses (`0x5B4E07`), then the tuning, whenever a
    // fitted part offers a setting, as `0x5B4DC0` runs `0x5B4780` after
    // the upgrades (`car_tuning`): the bonuses off, the tuning, the bonuses
    // back (`0x599D90`, `0x5B4BCF`).
    let bonuses = |record: &mut [u8], remove: bool| runtime_bonuses(record, stock, fitted, remove);
    bonuses(&mut record, false);
    if let Some(table) = crate::car_tuning::Table::parse(globalb) {
        let mut tuned = record.clone();
        bonuses(&mut tuned, true);
        let count = crate::car_tuning::tune_record(
            &mut tuned,
            stock,
            fitted,
            &table,
            fitted.tuning.unwrap_or_default(),
        );
        if count > 0 {
            bonuses(&mut tuned, false);
            record = tuned;
        }
    }
    // And a test run's race mode after it, as `0x5B4DC0` runs `0x5A7530`.
    if let Some(mode) = fitted.race {
        let mut amounts = [0.0f32; CATEGORY_COUNT + 1];
        amounts[..CATEGORY_COUNT].copy_from_slice(&fitted.amounts);
        amounts[AERO] = fitted.aero;
        crate::test_track::race_mode(&mut record, mode, &amounts, fitted.gearbox_tier());
    }
    // `car_suspension::car_table_base` puts the records at the chunk's
    // header plus `0x17`, rounded down to 16: `0x10` for a chunk at 0.
    let mut bundle = Vec::with_capacity(0x10 + RECORD_BYTES);
    bundle.extend_from_slice(&0x0003_4600u32.to_le_bytes());
    bundle.extend_from_slice(&((0x08 + RECORD_BYTES) as u32).to_le_bytes());
    bundle.extend_from_slice(&[0u8; 8]);
    bundle.extend_from_slice(&record);
    Some(bundle)
}

#[cfg(test)]
mod unique_tests {
    use super::*;

    #[test]
    fn the_unique_bonuses_as_the_original_applies_them() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let at = crate::car_suspension::find_record(&globalb, "240SX").unwrap();
        let stock = globalb[at..at + RECORD_BYTES].to_vec();
        let flag = |k: usize| {
            let mut flags = [false; UNIQUE_FLAGS];
            flags[k] = true;
            flags
        };
        let with = |flags: &[bool; UNIQUE_FLAGS]| {
            let mut r = stock.clone();
            unique_bonuses(&mut r, &stock, flags, false);
            r
        };
        assert_eq!(with(&[false; UNIQUE_FLAGS]), stock);
        assert_eq!(with(&flag(5)), stock, "suspension reads nothing");
        assert_eq!(with(&flag(9)), stock, "aero reads nothing");
        let weight = with(&flag(0));
        let mass = get(&stock, 0x220);
        assert!((get(&weight, 0x220) - mass * (1.0 - get(&stock, 0x3C0))).abs() < 1e-3);
        assert!((get(&stock, 0x3C0) - 0.015).abs() < 1e-6);
        assert_eq!(get(&with(&flag(1)), 0x2D0), get(&stock, 0x3C4));
        assert!((get(&stock, 0x3C4) - 0.801).abs() < 1e-3);
        let turbo = with(&flag(4));
        for j in 0..9 {
            let by = get(&stock, 0x428 + 4 * j);
            assert_eq!(get(&turbo, 0x310 + 4 * j), get(&stock, 0x310 + 4 * j) + by);
            assert_eq!(get(&turbo, 0x334 + 4 * j), get(&stock, 0x334 + 4 * j) + by);
        }
        // Off after on, every flag: the input back, the gearbox's set
        // value aside.
        let all = [true; UNIQUE_FLAGS];
        let mut r = with(&all);
        unique_bonuses(&mut r, &stock, &all, true);
        for at in (0..RECORD_BYTES).step_by(4).filter(|&at| at != 0x2D0) {
            let (a, b) = (get(&r, at), get(&stock, at));
            assert!(
                a == b || (a - b).abs() <= b.abs() * 1e-6,
                "+{at:X}: {a} {b}"
            );
        }
        // Into the bundle: the engine's bonus on the stock car's torque.
        let shop = Shop::parse(&globalb).unwrap();
        let mut fitted = shop.fit(&Levels::default());
        let plain = upgraded_bundle(&globalb, "240SX", &fitted).unwrap();
        fitted.unique[3] = true;
        let unique = upgraded_bundle(&globalb, "240SX", &fitted).unwrap();
        let t = |b: &[u8]| get(&b[0x10..], 0x310 + 4 * 4);
        assert!((t(&unique) - t(&plain) - get(&stock, 0x3E0 + 16)).abs() < 1e-3);
    }

    /// Every car of the file, with the shop's parts, for the bonuses' tests.
    fn garage() -> Option<(Vec<u8>, Shop, Vec<String>)> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let shop = Shop::parse(&globalb)?;
        let base = crate::car_suspension::car_table_base(&globalb)?;
        let names = (0..31)
            .map(|k| {
                let name = &globalb[base + k * RECORD_BYTES..][..0x20];
                let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
                String::from_utf8_lossy(&name[..end]).into_owned()
            })
            .collect();
        Some((globalb, shop, names))
    }

    /// `0x5AC4F0`'s tail: the inertia tensor is the body box's at the mass
    /// the weight parts leave. Every stock record already carries its own
    /// box's, so a stock car's does not move.
    #[test]
    fn the_weight_parts_take_the_inertia_down_with_the_mass() {
        let Some((globalb, shop, names)) = garage() else {
            return;
        };
        for name in &names {
            let at = crate::car_suspension::find_record(&globalb, name).unwrap();
            let stock = &globalb[at..at + RECORD_BYTES];
            let mut same = stock.to_vec();
            upgrade_record(&mut same, &shop.fit(&Levels::default()));
            for lane in 0..16 {
                let (a, b) = (get(&same, 0x230 + 4 * lane), get(stock, 0x230 + 4 * lane));
                assert_eq!(a, b, "{name} lane {lane}");
            }
            let mut levels = Levels::default();
            levels.0[Category::Weight as usize] = 3;
            let fitted = shop.fit(&levels);
            let mut light = stock.to_vec();
            upgrade_record(&mut light, &fitted);
            let share = get(&light, 0x220) / get(stock, 0x220);
            assert!(share < 1.0, "{name}: {share}");
            for lane in [0, 5, 10] {
                let ratio = get(&light, 0x230 + 4 * lane) / get(stock, 0x230 + 4 * lane);
                assert!(
                    (ratio - share).abs() < 1e-5,
                    "{name} lane {lane}: {ratio} {share}"
                );
            }
            // The unique weight part comes after it and leaves it alone.
            let with = |fitted: &Fitted| upgraded_bundle(&globalb, name, fitted).unwrap();
            let unique = with(&fitted.clone().with_unique(&[0]));
            assert!(get(&unique[0x10..], 0x220) < get(&light, 0x220));
            for lane in [0, 5, 10] {
                let at = 0x230 + 4 * lane;
                assert_eq!(get(&unique[0x10..], at), get(&light, at), "{name}");
            }
        }
    }

    /// `0x5997E0` sets the drive's rear share (`+0x2D0`) after `0x5A6BD0`
    /// has copied the fitted gearbox's block over the stock one: the unique
    /// transmission drives all four wheels in every gearbox, tuned or not.
    #[test]
    fn the_unique_transmission_drives_every_gearbox() {
        let Some((globalb, shop, names)) = garage() else {
            return;
        };
        for name in &names {
            let at = crate::car_suspension::find_record(&globalb, name).unwrap();
            let share = get(&globalb[at..], 0x3C4);
            for level in 0..=3 {
                let mut levels = Levels::default();
                levels.0[Category::Transmission as usize] = level;
                let fitted = shop.fit(&levels).with_unique(&[1]);
                let tier = fitted.gearbox_tier();
                assert_eq!(tier, usize::from(level));
                let bundle = upgraded_bundle(&globalb, name, &fitted).unwrap();
                let spec = crate::car_driveline::spec_from_record(&bundle[0x10..], tier).unwrap();
                assert_eq!(spec.rear_bias, share, "{name} tier {tier}");
                assert!(
                    spec.final_drive_front > 0.0 && spec.final_drive_rear > 0.0,
                    "{name} tier {tier}"
                );
            }
        }
    }

    /// The record of `bundle`, in the original's form.
    fn canon(bundle: &[u8], fitted: &Fitted) -> Vec<u8> {
        crate::car_tuning::original_form(&bundle[0x10..], fitted.gearbox_tier())
    }

    /// `0x5997E0`'s unique turbo adds its curve once to the engine's torque,
    /// the turbo's already in it (`0x5A6E30`), and once to the boost: once
    /// for the runtime's readers too, which add the boost to the torque.
    #[test]
    fn the_unique_turbo_is_counted_once() {
        let Some((globalb, shop, names)) = garage() else {
            return;
        };
        for name in &names {
            let at = crate::car_suspension::find_record(&globalb, name).unwrap();
            let stock = &globalb[at..at + RECORD_BYTES];
            for level in [0, 3] {
                let plain = shop.fit(&Levels([level; CATEGORY_COUNT]));
                let unique = plain.clone().with_unique(&[4]);
                let with = |fitted: &Fitted| {
                    canon(&upgraded_bundle(&globalb, name, fitted).unwrap(), fitted)
                };
                let (plain, unique) = (with(&plain), with(&unique));
                for j in (0..36).step_by(4) {
                    let by = get(stock, 0x428 + j);
                    for lane in [0x310, 0x334] {
                        let got = get(&unique, lane + j) - get(&plain, lane + j);
                        assert!((got - by).abs() < 1e-5, "{name} {lane:X}: {got} {by}");
                    }
                }
            }
        }
    }

    /// A unique part, or a part that moves no category's amount (45, the
    /// speed limiter's removal), is a fitted part: the record is built.
    #[test]
    fn a_unique_part_alone_upgrades_a_stock_car() {
        let Some((_, shop, _)) = garage() else {
            return;
        };
        let stock = shop.fit(&Levels::default());
        assert!(!stock.is_upgraded());
        for k in 0..UNIQUE_FLAGS as u8 {
            assert!(stock.clone().with_unique(&[k]).is_upgraded(), "{k}");
        }
        for part in 0..PART_COUNT {
            let mut parts = [false; PART_COUNT];
            parts[part] = true;
            assert!(shop.fit_parts(parts).is_upgraded(), "{part}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x5304F0`'s nine `0x530400` calls: the categories' numbers in
    /// order, with their icons' hashes (`PERFORMANCE_ENGINE` and on).
    #[test]
    fn the_shop_lists_its_categories_in_the_originals_order() {
        let numbers: Vec<u8> = SHOP_ORDER.iter().map(|&c| c as u8).collect();
        assert_eq!(numbers, [3, 7, 1, 5, 2, 8, 6, 0, 4]);
        let icons = [
            ("PERFORMANCE_ENGINE", 0xC15C_94E6),
            ("PERFORMANCE_ECU", 0x502A_BEED),
            ("PERFORMANCE_TRANSMISSION", 0x01A2_9FFA),
            ("PERFORMANCE_SUSPENSION", 0x1784_75E7),
            ("PERFORMANCE_NITROUS", 0x9701_BDE4),
            ("PERFORMANCE_TIRES", 0x06E8_E477),
            ("PERFORMANCE_BRAKES", 0xBAA2_3A28),
            ("PERFORMANCE_WEIGHT_REDUCTION", 0xEA57_D2C4),
            ("PERFORMANCE_TURBO", 0x06EF_789C),
        ];
        for (name, hash) in icons {
            assert_eq!(crate::car_parts_db::bstring_hash(name), hash, "{name}");
        }
    }

    fn bundle() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// The brand screen's rows as the widget menu steps them: opened on the
    /// first live row (`0x539650(0)`), UP and DOWN passing rows with one
    /// brand to the next live one or onto an end row (`0x5390E0`), LEFT
    /// and RIGHT taken by a live row alone; a part bought alone always
    /// live (`0x550330`).
    #[test]
    fn the_brand_screen_steps_over_single_brand_rows() {
        let row = |part: usize, brands: usize, alone: bool| {
            BrandRow::of(
                &Part {
                    id: part,
                    name_hash: 0,
                    price: 0,
                    lanes: [-1.0; 4],
                    excludes: Vec::new(),
                    needs: Vec::new(),
                    brands: (0..brands as u32).collect(),
                },
                alone,
            )
        };
        let package = BrandPurchase::Package(Category::Engine, 1);
        let mut step = BrandStep::opened(
            vec![
                row(0, 1, false),
                row(1, 3, false),
                row(2, 1, false),
                row(3, 2, false),
            ],
            package,
        );
        assert_eq!(step.selected, 1, "the first live row");
        assert!(!step.rows[0].active && step.rows[1].active);
        step.move_row(true);
        assert_eq!(step.selected, 3, "over the one-brand row");
        step.move_row(true);
        assert_eq!(step.selected, 3, "held at the last");
        step.move_row(false);
        assert_eq!(step.selected, 1);
        step.move_row(false);
        assert_eq!(step.selected, 0, "onto the first row, one brand or not");
        assert!(!step.step(true), "a one-brand row takes no LEFT");
        assert_eq!(step.rows[0].chosen, 0);
        step.move_row(true);
        assert!(step.step(true));
        assert_eq!(step.rows[1].chosen, 1);
        // None live: the first row, and DOWN to the last.
        let mut step = BrandStep::opened(vec![row(0, 1, false), row(1, 1, false)], package);
        assert_eq!(step.selected, 0);
        step.move_row(true);
        assert_eq!(step.selected, 1);
        // A part alone with one brand is live, and its brand stays.
        let mut step = BrandStep::opened(vec![row(5, 1, true)], BrandPurchase::Part(5));
        assert!(step.rows[0].active);
        assert!(step.step(false));
        assert_eq!(step.rows[0].brand(), 0);
    }

    fn all_at(level: usize) -> Levels {
        let mut levels = Levels::default();
        for category in Category::ALL {
            levels.set(category, level);
        }
        levels
    }

    /// The 30 packages, and the amounts the report's `upgradetable.py`
    /// prints for them.
    #[test]
    fn the_packages_come_to_the_originals_amounts() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).expect("the career's packages");
        assert_eq!(shop.packages.len(), 30);
        let amount = |category, level| {
            let mut fitted = [false; PART_COUNT];
            shop.install(&mut fitted, category, level);
            shop.amount(&fitted, category)
        };
        let near = |value: f32, want: f32| (value - want).abs() < 0.002;
        assert!(near(amount(Category::Engine, 2).0, 0.60));
        assert!(near(amount(Category::Suspension, 1).0, 0.223));
        assert!(near(amount(Category::Transmission, 3).0, 0.993));
        assert!(near(amount(Category::Weight, 1).0, 0.30));
        assert!(near(amount(Category::Tires, 3).0, 1.0));
        assert_eq!(amount(Category::Engine, 0).0, 0.0);
        // Street's ECU package removes the speed limiter.
        let mut fitted = [false; PART_COUNT];
        shop.install(&mut fitted, Category::Ecu, 1);
        assert!(SPEED_LIMITER_PARTS.iter().any(|&part| fitted[part]));
        assert_eq!(
            shop.price(Category::Turbo, 3),
            8_000,
            "stage 3 replaces 1 and 2"
        );
    }

    /// `0x502310`: the brands the packages' parts name are the parsed
    /// parts' own (no part skipped for its id), each one of the brand table's;
    /// 0, a decal with no `BRAND_NAME`, is not named.
    #[test]
    fn the_packages_name_their_parts_brands() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        let mut parsed: Vec<u32> = shop
            .packages
            .iter()
            .flat_map(|package| &package.parts)
            .flat_map(|part| part.brands.iter().copied())
            .collect();
        parsed.sort_unstable();
        parsed.dedup();
        assert_eq!(parsed, shop.named);
        assert!(!shop.named.is_empty());
        assert!(shop.named.iter().all(|&hash| shop.brand(hash).is_some()));
        assert!(shop.names_brand(shop.named[0]));
        assert!(!shop.names_brand(0));
    }

    /// The body kit's aero (`0x6399D0`): each slot fits its level's part, a
    /// unique part counts as level 3, a wide body fits aero's three packages
    /// whole; and a level-3 kit moves the 240SX's downforce to the report's
    /// 0.170 front and 0.199 rear (`tools/research-dyno/DYNO.md` 3.3).
    #[test]
    fn a_body_kit_fits_its_aero() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        let ids = |parts: &[bool; PART_COUNT]| {
            (0..PART_COUNT).filter(|&id| parts[id]).collect::<Vec<_>>()
        };
        let mut kit = [false; PART_COUNT];
        shop.fit_aero(&mut kit, [3, 3, 3, 3], false);
        assert_eq!(ids(&kit), [58, 61, 64, 67]);
        let mut mixed = [false; PART_COUNT];
        shop.fit_aero(&mut mixed, [1, 0, 4, 2], false);
        assert_eq!(ids(&mixed), [56, 61, 66]);
        let mut wide = [false; PART_COUNT];
        shop.fit_aero(&mut wide, [0; 4], true);
        assert!(
            wide[58] && wide[61] && wide[64] && wide[67],
            "{:?}",
            ids(&wide)
        );
        // Taking the kit off takes its aero.
        shop.fit_aero(&mut kit, [0; 4], false);
        assert!(ids(&kit).is_empty());

        let mut parts = [false; PART_COUNT];
        shop.fit_aero(&mut parts, [3, 3, 3, 3], false);
        let fitted = shop.fit_parts(parts);
        assert!(fitted.is_upgraded() && fitted.aero > 0.0);
        let at = crate::car_suspension::find_record(&globalb, "240SX").unwrap();
        let mut record = globalb[at..at + RECORD_BYTES].to_vec();
        upgrade_record(&mut record, &fitted);
        assert!(
            (get(&record, 0x374) - 0.170).abs() < 1e-4,
            "{}",
            get(&record, 0x374)
        );
        assert!(
            (get(&record, 0x378) - 0.199).abs() < 1e-4,
            "{}",
            get(&record, 0x378)
        );
    }

    /// A package bought fits its own parts alone (`0x521340`): Pro on a
    /// stock car brings no Street part, Street under Pro takes off only
    /// what it excludes; a package is installed when all its parts are on
    /// (`0x521B90`), and one whose part would replace a higher package's
    /// warns (`0x5303C0`).
    #[test]
    fn a_bought_package_fits_its_own_parts() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        for category in Category::ALL {
            let (Some(street), Some(pro)) = (shop.package(category, 1), shop.package(category, 2))
            else {
                continue;
            };
            let mut parts = [false; PART_COUNT];
            assert!(shop.fit_package(&mut parts, category, 2));
            assert!(pro.parts.iter().all(|part| parts[part.id]));
            assert!(
                street.parts.iter().all(|part| !parts[part.id]),
                "{category:?}"
            );
            assert!(shop.package_installed(&parts, category, 2));
            assert!(!shop.package_installed(&parts, category, 1));
            assert!(!shop.fit_package(&mut parts, category, 2));
            // Street over Pro: what Street excludes comes off, the rest of
            // Pro stays; the question warns when something would.
            let warns = shop.package_downgrades(&parts, category, 1);
            let replaces = street.parts.iter().any(|part| {
                part.excludes
                    .iter()
                    .find(|&&gone| parts[gone])
                    .is_some_and(|gone| pro.parts.iter().any(|p| p.id == *gone))
            });
            assert_eq!(warns, replaces, "{category:?}");
            shop.fit_package(&mut parts, category, 1);
            assert!(shop.package_installed(&parts, category, 1));
            for part in &pro.parts {
                let gone = street.parts.iter().any(|s| s.excludes.contains(&part.id));
                assert_eq!(parts[part.id], !gone, "{category:?} {}", part.id);
            }
            // Pro over Street warns of nothing.
            let mut parts = [false; PART_COUNT];
            shop.fit_package(&mut parts, category, 1);
            assert!(!shop.package_downgrades(&parts, category, 2));
        }
        // A level's install keeps Street whole under Pro where Pro excludes
        // none of it: the package screen calls Street installed there.
        for category in Category::ALL {
            let mut parts = [false; PART_COUNT];
            shop.install(&mut parts, category, 2);
            let excluded = shop.package(category, 2).is_some_and(|pro| {
                shop.package(category, 1).is_some_and(|street| {
                    street
                        .parts
                        .iter()
                        .any(|part| pro.parts.iter().any(|p| p.excludes.contains(&part.id)))
                })
            });
            assert_eq!(
                shop.package_installed(&parts, category, 1),
                !excluded,
                "{category:?}"
            );
        }
        // The turbo's stages replace each other: stage 1 under stage 2 warns.
        let mut parts = [false; PART_COUNT];
        shop.fit_package(&mut parts, Category::Turbo, 2);
        assert!(shop.package_downgrades(&parts, Category::Turbo, 1));
    }

    /// A tier's parts stack where nothing excludes them and replace each
    /// other where something does: with every category at Pro, each
    /// category's Pro package is wholly on the car, and every category's
    /// Street package is too unless a Pro part excludes one of its parts.
    #[test]
    fn a_tier_keeps_the_lower_tiers_parts_it_does_not_replace() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        let fitted = shop.fit(&all_at(2));
        for category in Category::ALL {
            let (on, of) = shop.package_fitted(&fitted.parts, category, 2);
            assert!(of > 0 && on == of, "{category:?} Pro {on} of {of}");
            let excluded = shop.package(category, 2).map_or(0, |pro| {
                shop.package(category, 1).map_or(0, |street| {
                    street
                        .parts
                        .iter()
                        .filter(|part| {
                            pro.parts
                                .iter()
                                .any(|higher| higher.excludes.contains(&part.id))
                        })
                        .count()
                })
            });
            let (on, of) = shop.package_fitted(&fitted.parts, category, 1);
            assert_eq!(on, of - excluded, "{category:?} Street {on} of {of}");
        }
        // The turbo's stages replace each other; two of the transmission's
        // three Street parts stay under its Pro.
        let (turbo, _) = shop.package_fitted(&fitted.parts, Category::Turbo, 1);
        let (gears, all) = shop.package_fitted(&fitted.parts, Category::Transmission, 1);
        assert_eq!(turbo, 0, "a Street turbo left under the Pro");
        assert_eq!(
            (gears, all),
            (2, 3),
            "the Street transmission under the Pro"
        );
    }

    /// A 240SX with every category at Extreme, as the report has it: 1,098
    /// kg, 455 N m at the peak, 8,500/9,000 rpm, the six-speed box, springs
    /// 75/70 kN/m, grip 1.88/1.65 front and 1.92/1.69 rear.
    #[test]
    fn an_extreme_240sx_is_the_reports() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        let fitted = shop.fit(&all_at(3));
        assert_eq!(fitted.gearbox_tier(), 3);
        let upgraded = upgraded_bundle(&globalb, "240SX", &fitted).unwrap();
        let record = crate::car_suspension::find_record(&upgraded, "240SX").expect("found again");
        let f = |at: usize| get(&upgraded, record + at);
        assert!(
            (f(0x220) * 1000.0 - 1098.0).abs() < 1.0,
            "mass {}",
            f(0x220)
        );
        // The engine as the runtime drives it: the torque curve and the
        // turbo curve together, the Extreme turbo kit on a car with none.
        let peak = (0..9)
            .map(|k| f(0x310 + 4 * k) + f(0x334 + 4 * k))
            .fold(0.0f32, f32::max);
        assert!(
            (peak * 1000.0 - 455.0).abs() < 1.5,
            "torque peak {}",
            peak * 1000.0
        );
        let turbo = crate::car_driveline::find_turbo_curve(&upgraded, "240SX").unwrap();
        assert!(
            turbo.iter().any(|value| *value > 1.0),
            "the kit reaches the reader"
        );
        assert_eq!((f(0x304), f(0x308)), (8500.0, 9000.0));
        assert!((f(0x284) - 75.0).abs() < 0.05 && (f(0x2A4) - 70.0).abs() < 0.05);
        let near = |value: f32, want: f32| (value - want).abs() < 0.005;
        assert!(near(f(0x1EC), 1.88) && near(f(0x1F0), 1.65), "front grip");
        assert!(near(f(0x20C), 1.92) && near(f(0x210), 1.69), "rear grip");
        // And the runtime's own readers take it as a bundle.
        let tyres = crate::car_suspension::find_tyres(&upgraded, "240SX").expect("tyres");
        assert!(near(tyres[0].grip, 1.88));
        let boxes = crate::car_driveline::find_gearboxes(&upgraded, "240SX").expect("boxes");
        assert_eq!(boxes[fitted.gearbox_tier()].forward.len(), 6);
        let car = gizmo_nfs::globalb::find_car(&upgraded, "240SX").expect("gizmo reads it");
        assert!((car.mass_kg - 1098.0).abs() < 1.0);
    }

    /// Item 75: the clutch's stiffness and the shift speed read out of the
    /// record, 40 N m per rad/s and 2.0 on the stock 240SX, and the Extreme
    /// transmission moves the shift speed toward `+0x4FC`'s 8.0 by its first
    /// lane, 0.99: 7.94 (`SHOPS2.md` 1.2).
    #[test]
    fn the_transmission_quickens_the_shift() {
        let Some(globalb) = bundle() else {
            return;
        };
        let (stiffness, speed) = crate::car_driveline::find_clutch(&globalb, "240SX").unwrap();
        assert!((stiffness - 40.0).abs() < 1e-3 && (speed - 2.0).abs() < 1e-4);
        let shop = Shop::parse(&globalb).unwrap();
        let mut levels = Levels::default();
        levels.set(Category::Transmission, 3);
        let upgraded = upgraded_bundle(&globalb, "240SX", &shop.fit(&levels)).unwrap();
        let (stiffness, speed) = crate::car_driveline::find_clutch(&upgraded, "240SX").unwrap();
        assert!((stiffness - 40.0).abs() < 1e-3);
        assert!((speed - 7.94).abs() < 0.01, "{speed}");
    }

    /// Parts one at a time: a level's packages fitted part by part come to
    /// the level; the cat-back takes the muffler off; a set no level makes
    /// is its own, with the engine's sound read off the parts.
    #[test]
    fn parts_one_at_a_time_come_to_the_packages() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        for level in 0..=3 {
            let mut parts = [false; PART_COUNT];
            for (at, part) in shop.category_parts(Category::Engine) {
                if at <= level {
                    assert!(shop.fit_part(&mut parts, part.id));
                }
            }
            assert_eq!(shop.level_of(&parts, Category::Engine), Some(level));
            let fitted = shop.fit_parts(parts);
            let mut levels = Levels::default();
            levels.set(Category::Engine, level);
            assert_eq!(fitted, shop.fit(&levels), "engine level {level}");
            assert_eq!(fitted.engine_sound_level(), level);
        }
        // The Street muffler, then the Pro cat-back over it.
        let mut parts = [false; PART_COUNT];
        assert!(shop.fit_part(&mut parts, 0x0F));
        assert!(shop.fit_part(&mut parts, 0x13));
        assert!(!parts[0x0F] && parts[0x13], "the cat-back replaces it");
        assert_eq!(shop.level_of(&parts, Category::Engine), None);
        assert_eq!(shop.levels_of(&parts).get(Category::Engine), 2);
        assert_eq!(shop.fit_parts(parts).engine_sound_level(), 2);
        // The lists: every engine part once, Street's first.
        let engine = shop.category_parts(Category::Engine);
        assert_eq!(engine.len(), 11);
        assert_eq!(engine[0].0, 1);
        assert_eq!(shop.category_of(0x13), Some(Category::Engine));
        let street = shop.package(Category::Engine, 1).unwrap();
        assert_eq!(
            street.parts.iter().map(|part| part.price).sum::<u32>(),
            1_500
        );
    }

    /// The brands (`0x34A14`): 35 of them, and the parts' own lists as the
    /// package screen's brand step shows them (`tools/research-run98`
    /// SHOPS98.md 1): the Street transmission's short-throw kit in Skunk2 or
    /// DC Sports, its flywheel in six starting with HKS, its differential in
    /// none; a row starts on its first brand, LEFT steps on and RIGHT back,
    /// both wrapping (`0x521E90`).
    #[test]
    fn the_parts_name_their_brands() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        assert_eq!(shop.brands.len(), 35);
        let skunk2 = shop.brand(0x7A1F_0F1D).expect("Skunk2");
        assert_eq!(
            (skunk2.name.as_str(), skunk2.display.as_str()),
            ("SKUNK2", "Skunk2")
        );
        assert_eq!(
            skunk2.icon(),
            crate::car_parts_db::bstring_hash("DECAL_ICON_SKUNK2")
        );
        let names = |id: usize| -> Vec<String> {
            shop.part(id)
                .unwrap()
                .brands
                .iter()
                .map(|&hash| shop.brand(hash).map_or("?".into(), |b| b.display.clone()))
                .collect()
        };
        assert_eq!(names(6), ["Skunk2", "DC Sports"]);
        assert_eq!(names(7)[0], "HKS");
        assert_eq!(names(7).len(), 6);
        assert!(names(8).is_empty());
        // Every brand a part names is one of the 35.
        for package in &shop.packages {
            for part in &package.parts {
                for &hash in &part.brands {
                    assert!(shop.brand(hash).is_some(), "part {} {hash:08X}", part.id);
                }
            }
        }
        // The Street package's screen: the kit and the flywheel, not the
        // differential; a part with no brand is bought at once.
        let mut step = shop
            .brand_step_for_package(Category::Transmission, 1)
            .expect("a brand step");
        assert_eq!(
            step.rows.iter().map(|row| row.part).collect::<Vec<_>>(),
            [6, 7]
        );
        assert!(shop.brand_step_for_part(8).is_none());
        assert_eq!(shop.brand_step_for_part(6).unwrap().rows.len(), 1);
        assert!(shop.brand_step_for_package(Category::Weight, 1).is_none());
        step.move_row(true);
        step.step(false);
        assert_eq!(step.rows[1].chosen, 5, "RIGHT wraps to the last");
        step.step(true);
        step.step(true);
        assert_eq!(step.rows[1].chosen, 1, "LEFT steps on");
        step.move_row(true);
        assert_eq!(step.selected, 1, "held at the last row");
        // Continue with nothing owned: each of the three parts takes the slot
        // of its index; the differential's third slot no row filled.
        let none = |_: usize| false;
        let recorded = step.recorded(&shop, &none);
        assert_eq!(
            recorded,
            [0x7A1F_0F1D, shop.part(7).unwrap().brands[1], NO_BRAND]
        );
        // The kit owned already: only the other two are recorded.
        let kit_owned = |id: usize| id == 6;
        assert_eq!(step.recorded(&shop, &kit_owned).len(), 2);
    }

    /// Pro Transmission's differential names no brand and comes before its
    /// clutch: the clutch's choice is recorded against the differential's
    /// index and the clutch records none (`0x521EF0` by row, `0x54FE50` by
    /// index), and a car keeps at most 68 brands (`0x503E10`).
    #[test]
    fn a_package_records_its_brands_by_the_parts_index() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        let mut step = shop
            .brand_step_for_package(Category::Transmission, 2)
            .expect("the clutch names brands");
        assert_eq!(step.rows.len(), 1);
        assert_eq!(step.rows[0].part, 10);
        step.step(true);
        let clutch = step.rows[0].brand();
        let none = |_: usize| false;
        assert_eq!(step.recorded(&shop, &none), [clutch, NO_BRAND]);
        let differential_owned = |id: usize| id == 9;
        assert_eq!(step.recorded(&shop, &differential_owned), [NO_BRAND]);
        // A part bought on its own with no brand records none.
        assert_eq!(
            recorded_brands(&shop, BrandPurchase::Part(8), &[], &none),
            [NO_BRAND]
        );
        let mut list = vec![1u32; CAR_BRANDS - 1];
        record_brands(&mut list, &[2, 3]);
        assert_eq!(list.len(), CAR_BRANDS);
        assert_eq!(list[CAR_BRANDS - 1], 2);
    }

    /// Stock is the record untouched.
    #[test]
    fn stock_changes_nothing() {
        let Some(globalb) = bundle() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        let fitted = shop.fit(&Levels::default());
        assert!(fitted.amounts.iter().all(|&amount| amount == 0.0));
        let upgraded = upgraded_bundle(&globalb, "SKYLINE", &fitted).unwrap();
        let at = crate::car_suspension::find_record(&globalb, "SKYLINE").unwrap();
        assert_eq!(&upgraded[0x10..], &globalb[at..at + RECORD_BYTES]);
        assert_eq!(Levels::default().summary(), "stock");
    }
}
