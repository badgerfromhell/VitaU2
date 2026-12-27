//! The cars' body paint (`tools/research-run46-51/SHOPS2.md` 6.1): the parts
//! database's paint parts (slot 48), each a colour (`RED`, `GREEN`, `BLUE`),
//! a `GLOSS` the skin carries as its alpha, and a car material under the
//! attribute `0x6BA02C05` (`REGPAINT*`, `METPAINT*`, `PEARL*`) whose lanes
//! light it. The base paints are owner `PAINT`'s under the brands GLOSS,
//! METAL and PEARL, the Graphics shop's three paint types.
//!
//! A car's stock paint is the part its record names at `+0x84C`
//! (`0x637040` fits it through `0x61B980`): the 240SX's `METAL_L3_TEST08`,
//! (116, 114, 112), `METPAINTSILVER`. It supersedes the `0x34601` presets'
//! name and the authored swatch the runtime had painted with.
//!
//! What the shop charges (`0x501D70`): shop item 37 a gloss, 38 a metallic
//! and 39 a pearl paint, priced by the part's level (`shop_prices`).
//!
//! The Graphics shop's paint screen paints nine areas
//! (`tools/research-decals-paint/READS.md` 3, `0x53BD50`): the base, and the
//! spoiler, roof scoop, mirrors, rims, spinners, brakes, engine and muffler
//! tip, each its car slot and its brand (`0x50F5B0`). A component's colour
//! reaches the car through the skin's swatches (`car_vinyls::SWATCHES`) or,
//! for the rims and spinners, their own painted textures
//! (`car_vinyls::paint_through_mask`); its material lights the part's
//! chrome, calliper or paint faces (`Area::material_keys`, `0x6162E0`,
//! `0x620AE0`).

use crate::car_materials::bstring_hash;
use crate::car_parts_db::{attr, slot, PartsDatabase};

/// The attribute naming a paint's car material.
pub const MATERIAL: u32 = 0x6BA0_2C05;
/// The record's stock paint and its second (`0x61B980`).
pub const STOCK_PAINT_AT: usize = 0x84C;
/// The colour a swatch shows when the part has one (`0x548630`):
/// `DISPRED`, `DISPGREEN`, `DISPBLUE`. Some pearls are grey underneath and
/// take their colour from their material.
pub const DISPLAY: [u32; 3] = [0x368A_1A6A, 0x00BA_7DC0, 0x07C4_C1D7];

/// A paint type: the brand the database files the paint under. The body's
/// three (the triggers step through them on the paint screen, `0x563410`)
/// and the components' own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Brand {
    Gloss,
    Metal,
    Pearl,
    /// The engine accents'.
    Hose,
    /// The muffler tip's.
    Muffler,
    /// The rims' and the spinners' (owner `PAINT_RIM`).
    Rim,
    /// The brake callipers' (owner `PAINT_BRAKE`).
    Caliper,
}

impl Brand {
    pub const ALL: [Brand; 7] = [
        Brand::Gloss,
        Brand::Metal,
        Brand::Pearl,
        Brand::Hose,
        Brand::Muffler,
        Brand::Rim,
        Brand::Caliper,
    ];
    /// The body colours the triggers step through.
    pub const BODY: [Brand; 3] = [Brand::Gloss, Brand::Metal, Brand::Pearl];

    pub fn name(self) -> &'static str {
        match self {
            Brand::Gloss => "GLOSS",
            Brand::Metal => "METAL",
            Brand::Pearl => "PEARL",
            Brand::Hose => "HOSE",
            Brand::Muffler => "MUFFLER",
            Brand::Rim => "RIM",
            Brand::Caliper => "CALIPER",
        }
    }

    /// Its label on the paint screen, `<BRAND>_PAINT` (`0x548589` continues
    /// the brand's hash with `_PAINT`, `0x43DB80`, and sets it on
    /// `Paint_text` as a label, `0x50C900`): the package's own where a file
    /// lacks it, so nothing of the port's.
    pub fn label_key(self) -> String {
        format!("{}_PAINT", self.name())
    }

    /// Its shop item as base paint (`0x501D70`, car slot 63): the others
    /// are never base paint, and take the slot's own item
    /// ([`Area::shop_item`]).
    pub fn shop_item(self) -> u32 {
        match self {
            Brand::Gloss => 37,
            Brand::Metal | Brand::Caliper => 38,
            Brand::Pearl => 39,
            Brand::Hose => 40,
            Brand::Muffler => 78,
            Brand::Rim => 77,
        }
    }

    fn of_hash(hash: u32) -> Option<Self> {
        Brand::ALL
            .into_iter()
            .find(|brand| bstring_hash(brand.name()) == hash)
    }
}

/// One body paint.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    /// The part's hash, which the customisation record stores.
    pub hash: u32,
    /// The database's name: `GLOSS_L1_COLOR01`.
    pub name: String,
    pub rgb: [u8; 3],
    /// Its swatch's colour on the paint screen: its `DISPRED`, `DISPGREEN`
    /// and `DISPBLUE` where it has them, else its colour.
    pub display: [u8; 3],
    pub gloss: u8,
    /// The car material it is lit with.
    pub material: u32,
    pub brand: Brand,
    /// 1 to 3, the shop's levels.
    pub level: u8,
}

/// Every paint (390: the base's 150 and 60 each of the rims', callipers',
/// engines' and mufflers'), in the database's order within each brand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalogue {
    pub paints: Vec<Paint>,
}

/// The paint owners (`0x34607`'s defaults for car slots 63 and 68 to 76).
const OWNERS: [&str; 3] = ["PAINT", "PAINT_RIM", "PAINT_BRAKE"];

fn byte(value: Option<u32>) -> u8 {
    value.unwrap_or(0).min(255) as u8
}

/// A part's swatch colour (`0x548630`): each of `DISPRED`, `DISPGREEN` and
/// `DISPBLUE` it has in place of its colour's.
fn display_of(db: &PartsDatabase, part: &crate::car_parts_db::Part, rgb: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|n| {
        db.attribute(part, DISPLAY[n])
            .map_or(rgb[n], |v| byte(Some(v)))
    })
}

impl Catalogue {
    /// Out of the parts database.
    pub fn build(db: &PartsDatabase) -> Self {
        let owners = OWNERS.map(bstring_hash);
        let paints = db
            .in_slot(slot::PAINT)
            .filter(|part| {
                db.owner_hash(part)
                    .is_some_and(|owner| owners.contains(&owner))
            })
            .filter_map(|part| {
                let brand = Brand::of_hash(db.attribute(part, attr::BRAND_NAME)?)?;
                let rgb = [
                    byte(db.attribute(part, attr::RED)),
                    byte(db.attribute(part, attr::GREEN)),
                    byte(db.attribute(part, attr::BLUE)),
                ];
                Some(Paint {
                    hash: part.hash,
                    name: db.name(part).to_string(),
                    rgb,
                    display: display_of(db, part, rgb),
                    gloss: byte(db.attribute(part, attr::GLOSS)),
                    material: db.attribute(part, MATERIAL)?,
                    brand,
                    level: part.level(),
                })
            })
            .collect();
        Self { paints }
    }

    pub fn parse(globalb: &[u8]) -> Option<Self> {
        Some(Self::build(&PartsDatabase::parse(globalb)?))
    }

    pub fn find(&self, hash: u32) -> Option<&Paint> {
        self.paints.iter().find(|paint| paint.hash == hash)
    }

    /// One brand's paints, the shop's swatches.
    pub fn of_brand(&self, brand: Brand) -> Vec<&Paint> {
        self.paints
            .iter()
            .filter(|paint| paint.brand == brand)
            .collect()
    }
}

/// One of the paint screen's nine rows (`0x53BD50`, in its order): a car
/// slot, its icon and label, and the paints it offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    Base,
    Spoiler,
    Roof,
    Mirror,
    Rim,
    Spinner,
    Brake,
    Engine,
    Exhaust,
}

/// What decides whether an area can be painted (`0x50F310`): the fitted
/// parts it paints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Paintable {
    /// An aftermarket spoiler, roof scoop, mirrors, exhaust tip, rim.
    pub spoiler: bool,
    pub roof: bool,
    pub mirrors: bool,
    pub exhaust: bool,
    pub rim: bool,
    /// The rim carries a spinner (`SPINNER_TEXTURE`).
    pub spinner: bool,
    /// The Extreme engine, whose level-3 `ENGINE` part `0x50F310` asks for
    /// in slot 13 (inferred: the package fits it).
    pub engine: bool,
    /// Performance parts 40, 41 or 43, the rotors (`0x599610`).
    pub rotors: bool,
    /// The fitted spoiler, roof scoop or mirrors is carbon fibre or
    /// unpaintable (`CARBONFIBRE` or `UNPAINTABLE` nonzero, `0x50F310`),
    /// which no paint covers (item 212).
    pub carbon_spoiler: bool,
    pub carbon_roof: bool,
    pub carbon_mirrors: bool,
}

impl Area {
    pub const ALL: [Area; 9] = [
        Area::Base,
        Area::Spoiler,
        Area::Roof,
        Area::Mirror,
        Area::Rim,
        Area::Spinner,
        Area::Brake,
        Area::Engine,
        Area::Exhaust,
    ];

    /// Its car slot.
    pub fn car_slot(self) -> u16 {
        match self {
            Area::Base => 63,
            Area::Spoiler => 69,
            Area::Roof => 75,
            Area::Mirror => 76,
            Area::Rim => 73,
            Area::Spinner => 74,
            Area::Brake => 70,
            Area::Engine => 68,
            Area::Exhaust => 71,
        }
    }

    /// Its row's icon in `FrontB.lzc`, by hash (`PAINT_MOD_BASE`,
    /// `PAINT_MOD_PART_SPOILER` ...; three names are clipped in the pack).
    pub fn icon(self) -> u32 {
        match self {
            Area::Base => 0xA3B7_6154,
            Area::Spoiler => 0xA8D7_E6ED,
            Area::Roof => 0xD224_1205,
            Area::Mirror => 0xDF5C_2BCA,
            Area::Rim | Area::Spinner => 0xD223_F84A,
            Area::Brake => 0x7EB5_5A26,
            Area::Engine => 0x4E87_5A92,
            Area::Exhaust => 0xA634_3AEC,
        }
    }

    /// Its label's key, its row's icon option's (`0x521FF0` at
    /// `0x53BE9A` on): the package's own where a file lacks it, so
    /// nothing of the port's.
    pub fn label(self) -> &'static str {
        match self {
            Area::Base => "PAINT_BASE",
            Area::Spoiler => "PAINT_SPOILER",
            Area::Roof => "PAINT_ROOF",
            Area::Mirror => "PAINT_MIRROR",
            Area::Rim => "PAINT_RIM",
            Area::Spinner => "PAINT_SPINNER",
            Area::Brake => "PAINT_BRAKE",
            Area::Engine => "PAINT_ENGINE",
            Area::Exhaust => "PAINT_EXHAUST",
        }
    }

    /// The brands its swatches come in, the first shown first
    /// (`0x50F5B0`); the body colours step on the triggers.
    pub fn brands(self) -> &'static [Brand] {
        match self {
            Area::Base | Area::Spoiler | Area::Roof | Area::Mirror => &Brand::BODY,
            Area::Rim | Area::Spinner => &[Brand::Rim],
            Area::Brake => &[Brand::Caliper],
            Area::Engine => &[Brand::Hose],
            Area::Exhaust => &[Brand::Muffler],
        }
    }

    /// Its shop item (`0x501920`, `0x501D70`): the base paint's by its
    /// brand, a component's by its slot.
    pub fn shop_item(self, paint: &Paint) -> u32 {
        match self {
            Area::Base => paint.brand.shop_item(),
            Area::Engine => 40,
            Area::Rim => 77,
            Area::Exhaust => 78,
            Area::Brake => 79,
            Area::Spoiler => 80,
            Area::Spinner => 81,
            Area::Roof => 83,
            Area::Mirror => 84,
        }
    }

    /// Its swatch in the skin (`car_vinyls::SWATCHES`), for the components
    /// the skin colours.
    pub fn swatch(self) -> Option<usize> {
        match self {
            Area::Engine => Some(0),
            Area::Spoiler => Some(1),
            Area::Brake => Some(2),
            Area::Exhaust => Some(3),
            Area::Roof => Some(5),
            Area::Mirror => Some(6),
            Area::Base | Area::Rim | Area::Spinner => None,
        }
    }

    /// The material keys its paint's material takes over on the part it
    /// paints (`0x6162E0`, `0x620AE0` through `0x48D860`): the rims'
    /// `MAGSILVER`, `MAGCHROME` and `MAGGUNMETAL`, the muffler's
    /// `EXHAUST_TIP`, the brakes' `CALIPER` and `CALLIPER`, the spoiler's
    /// and roof scoop's `CARSKIN`, the mirrors' `MIRROR`.
    pub fn material_keys(self) -> &'static [u32] {
        match self {
            Area::Rim => &[0x2271_9FA9, 0xFD10_2A92, 0x1204_9251],
            Area::Exhaust => &[0x3B3A_1F8D],
            Area::Brake => &[0xD664_0DFF, 0xA318_6E2B],
            Area::Spoiler | Area::Roof => &[crate::car_materials::CARSKIN],
            Area::Mirror => &[0x6BFA_56DA],
            Area::Base | Area::Spinner | Area::Engine => &[],
        }
    }

    /// Whether the part it paints is there to paint (`0x50F310`).
    pub fn paintable(self, fitted: &Paintable) -> bool {
        match self {
            Area::Base => true,
            Area::Spoiler => fitted.spoiler && !fitted.carbon_spoiler,
            Area::Roof => fitted.roof && !fitted.carbon_roof,
            Area::Mirror => fitted.mirrors && !fitted.carbon_mirrors,
            Area::Rim => fitted.rim,
            Area::Spinner => fitted.rim && fitted.spinner,
            Area::Brake => fitted.rotors,
            Area::Engine => fitted.engine,
            Area::Exhaust => fitted.exhaust,
        }
    }

    /// The refusal of a fitted part that cannot be painted (`0x563410`): a
    /// carbon fibre spoiler's, roof scoop's or mirrors' own words, else
    /// [`Area::refusal`].
    pub fn refusal_for(self, fitted: &Paintable) -> &'static str {
        match self {
            Area::Spoiler if fitted.carbon_spoiler => "STRING_SPOILERS_NO_PAINT",
            Area::Roof if fitted.carbon_roof => "STRING_ROOF_NO_PAINT",
            Area::Mirror if fitted.carbon_mirrors => "STRING_MIRRORS_NO_PAINT",
            _ => self.refusal(),
        }
    }

    /// The refusal when it cannot be (`0x563410`), as a label key.
    pub fn refusal(self) -> &'static str {
        match self {
            Area::Engine => "CUSTOMIZE_CANT_PAINT_STOCK_ENGINE",
            Area::Spinner => "CUSTOMIZE_CANT_PAINT_NON_SPINNER",
            _ => "CUSTOMIZE_CANT_PAINT_STOCK_PARTS",
        }
    }

    /// The area whose car slot this is.
    pub fn of_slot(slot: u16) -> Option<Area> {
        Area::ALL.into_iter().find(|area| area.car_slot() == slot)
    }
}

/// A car's component paints out of its customisation slots, in
/// [`Area::ALL`]'s order; the base's is left out (it is its own slot, 63).
pub fn components(part: &dyn Fn(u16) -> Option<u32>) -> [Option<u32>; 9] {
    std::array::from_fn(|index| {
        let area = Area::ALL[index];
        (area != Area::Base)
            .then(|| part(area.car_slot()))
            .flatten()
    })
}

/// What a paint costs on an area (`0x514280`): its item at its level, level
/// 4 free.
pub fn price(area: Area, paint: &Paint, prices: &crate::shop_prices::Prices) -> u32 {
    if paint.level >= 4 {
        return 0;
    }
    prices.price(area.shop_item(paint), paint.level)
}

/// The paint a car's record names as its stock (`+0x84C`).
pub fn stock_hash(globalb: &[u8], car_name: &str) -> Option<u32> {
    let at = crate::car_suspension::find_record(globalb, car_name)? + STOCK_PAINT_AT;
    let b = globalb.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// A car's stock paint, when the database `db`, `globalb`'s, has it.
pub fn stock(db: &PartsDatabase, globalb: &[u8], car_name: &str) -> Option<Paint> {
    let hash = stock_hash(globalb, car_name)?;
    let part = db.find(hash)?;
    let brand = db
        .attribute(part, attr::BRAND_NAME)
        .and_then(Brand::of_hash)
        .unwrap_or(Brand::Metal);
    let rgb = [
        byte(db.attribute(part, attr::RED)),
        byte(db.attribute(part, attr::GREEN)),
        byte(db.attribute(part, attr::BLUE)),
    ];
    Some(Paint {
        hash,
        name: db.name(part).to_string(),
        rgb,
        display: display_of(db, part, rgb),
        gloss: byte(db.attribute(part, attr::GLOSS)),
        material: db.attribute(part, MATERIAL)?,
        brand,
        level: part.level(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Item 212 (`0x50F310`, `0x563410`): a carbon spoiler, roof scoop or
    /// mirrors take no paint, refused in their own words.
    #[test]
    fn carbon_parts_take_no_paint() {
        let fitted = Paintable {
            spoiler: true,
            roof: true,
            mirrors: true,
            carbon_spoiler: true,
            ..Paintable::default()
        };
        assert!(!Area::Spoiler.paintable(&fitted));
        assert!(Area::Roof.paintable(&fitted));
        assert_eq!(
            Area::Spoiler.refusal_for(&fitted),
            "STRING_SPOILERS_NO_PAINT"
        );
        assert_eq!(
            Area::Roof.refusal_for(&fitted),
            "CUSTOMIZE_CANT_PAINT_STOCK_PARTS"
        );
    }

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// SHOPS2.md 6.1: the 240SX leaves the showroom in `METAL_L3_TEST08`,
    /// (116, 114, 112) at gloss 128, lit as `METPAINTSILVER`; the Skyline in
    /// `GLOSS_L1_COLOR03`, (8, 60, 161), `REGPAINTBLUE`.
    #[test]
    fn the_stock_paints_are_the_records() {
        let Some(bytes) = globalb() else {
            return;
        };
        let db = PartsDatabase::parse(&bytes).expect("the database");
        let silver = stock(&db, &bytes, "240SX").expect("the 240SX's paint");
        assert_eq!(silver.name, "METAL_L3_TEST08");
        assert_eq!(silver.rgb, [116, 114, 112]);
        assert_eq!(silver.gloss, 128);
        assert_eq!(silver.material, bstring_hash("METPAINTSILVER"));
        let blue = stock(&db, &bytes, "SKYLINE").expect("the Skyline's paint");
        assert_eq!(blue.name, "GLOSS_L1_COLOR03");
        assert_eq!(blue.rgb, [8, 60, 161]);
        assert_eq!(blue.material, bstring_hash("REGPAINTBLUE"));
        assert_eq!(blue.brand, Brand::Gloss);
        assert_eq!(blue.level, 1);
    }

    /// Every paint of the screen's nine areas: the base's three types and
    /// the components' four brands, 60 each (`pdb.py --slot 48`).
    #[test]
    fn every_area_has_its_paints() {
        let Some(bytes) = globalb() else {
            return;
        };
        let catalogue = Catalogue::parse(&bytes).expect("the paints");
        assert_eq!(catalogue.paints.len(), 390);
        for brand in [Brand::Hose, Brand::Muffler, Brand::Rim, Brand::Caliper] {
            assert_eq!(catalogue.of_brand(brand).len(), 60, "{brand:?}");
        }
        let rims = catalogue.of_brand(Brand::Rim);
        assert_eq!(rims[0].name, "RIMS_L1_COLOR01");
        assert_eq!(rims[0].material, bstring_hash("USER_RIMS_MAGSILVER"));
        let levels = |brand| {
            let mut out = [0usize; 4];
            for paint in catalogue.of_brand(brand) {
                out[usize::from(paint.level.min(3))] += 1;
            }
            out
        };
        assert_eq!(levels(Brand::Rim), [0, 10, 20, 30]);
        // A pearl grey underneath shows its colour on the screen.
        let pearl = catalogue
            .paints
            .iter()
            .find(|paint| paint.name == "CUSTOMPAINT_5")
            .expect("the pearl");
        assert_eq!(
            (pearl.rgb, pearl.display),
            ([128, 128, 128], [210, 147, 25])
        );
        // The rows in the original's order, each on its own slot.
        let slots: Vec<u16> = Area::ALL.iter().map(|area| area.car_slot()).collect();
        assert_eq!(slots, [63, 69, 75, 76, 73, 74, 70, 68, 71]);
        assert_eq!(Area::of_slot(70), Some(Area::Brake));
    }

    /// Only the base paints everything it can; the rest want their part
    /// (`0x50F310`), the spinners a spinner rim.
    #[test]
    fn a_component_wants_its_part() {
        let none = Paintable::default();
        assert!(Area::Base.paintable(&none));
        assert!(Area::ALL[1..].iter().all(|area| !area.paintable(&none)));
        let rim = Paintable {
            rim: true,
            ..Paintable::default()
        };
        assert!(Area::Rim.paintable(&rim));
        assert!(!Area::Spinner.paintable(&rim));
        assert_eq!(Area::Spinner.refusal(), "CUSTOMIZE_CANT_PAINT_NON_SPINNER");
    }

    /// The shop's three types: 60 gloss, 60 metallic and 30 pearl paints,
    /// each with a material.
    #[test]
    fn the_catalogue_holds_the_three_types() {
        let Some(bytes) = globalb() else {
            return;
        };
        let catalogue = Catalogue::parse(&bytes).expect("the paints");
        let count = |brand| catalogue.of_brand(brand).len();
        assert_eq!(
            (
                count(Brand::Gloss),
                count(Brand::Metal),
                count(Brand::Pearl)
            ),
            (60, 60, 30)
        );
        let first = catalogue.of_brand(Brand::Gloss)[0];
        assert_eq!(first.name, "GLOSS_L1_COLOR01");
        assert_eq!(first.rgb, [130, 130, 142]);
        assert!(catalogue
            .paints
            .iter()
            .all(|paint| (1..=3).contains(&paint.level)));
    }
}
