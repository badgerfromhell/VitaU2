//! The Car Specialties shop's parts (`tools/research-run46-51/SHOPS2.md`
//! 5): the rows `UI_ICEMAIN` lists (`0x5593E0`), each a customisation slot
//! the car's record keeps (`0x802DE8`) and a database slot its parts are
//! filed under, and what each part changes:
//!
//! - **Window Tint** names a car material (`0x6BA02C05`), `WINDSHIELD_TINT_*`,
//!   which the windows are lit with in place of `WINDSHIELD` (`0x638190`);
//! - **Lights**, the headlight bulb, is a colour (`RED`, `GREEN`, `BLUE`),
//!   the headlight pool's `HeadlightColor` over 128 (`0x635BF7`);
//! - **Nitrous Purge** picks the purge's emitter groups (`HOODEMITTER`,
//!   `WHEELEMITTER`), its nozzles (`HOODLEFT` ... `WHEELRIGHT`) and a shift
//!   of hue, saturation and value for each (`HOODHUE` ... `TIRELUM`,
//!   `0x634800`, `0x48B920`);
//! - **Custom Gauges** picks the HUD's set (`HUDINDEX`), and the three
//!   colour slots after it tint the gauges' backing, needles and numbers.
//!
//! Every car starts with each slot's level-0 part (`0x637040`). The shop's
//! price is its item's (`0x501920`) at the part's level (`shop_prices`).

use crate::car_materials::bstring_hash;
use crate::car_parts_db::{attr, PartsDatabase};

/// The attribute naming a car material (`car_paint::MATERIAL`).
pub const MATERIAL: u32 = 0x6BA0_2C05;

/// The shop's header text (`0x545510` with `0x838990` 3): "Car Specialties
/// Shop", in the career's garage too.
pub const HEADER: u32 = 0xDF86_227A;

/// A row of the shop, in `0x5593E0`'s order; the Neon page's engine and
/// trunk rows ([`NEON_PAGE`]) after them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    TrunkAudio,
    CustomGauges,
    GaugeBacking,
    GaugeNeedles,
    GaugeNumbers,
    Neon,
    WindowTint,
    Lights,
    NitrousPurge,
    Hydraulics,
    Spinners,
    SplitHoods,
    Doors,
    /// The Neon page's Engine Neon (`0x548010`, car slot 155).
    EngineNeon,
    /// The Neon page's Trunk Neon (car slot 157).
    TrunkNeon,
    /// The Trunk Audio page's Audio Components row (`0x53AA80(4, 0x23)`),
    /// which lists the layout's positions.
    TrunkComponents,
    /// A trunk audio position, 0 to 11 (car slots 35 to 46,
    /// `car_trunk_audio`): "Trunk Slot n".
    TrunkSlot(u8),
}

/// The Trunk Audio row's page (`0x55BFB0`): with a layout above STOCK,
/// Trunk Layout and Audio Components; with STOCK the layout list opens at
/// once and the page is not shown.
pub const TRUNK_PAGE: [Row; 2] = [Row::TrunkAudio, Row::TrunkComponents];

/// The question a layout's yes answers (`0x568D30`, TRUNK_AUDIO.md A.6):
/// buying or installing over STOCK, over another layout (its components
/// go), or STOCK over a layout.
pub fn layout_question(buying: bool, fitted_level: u8, chosen_level: u8) -> &'static str {
    match (buying, fitted_level, chosen_level) {
        (true, 0, _) => "CUSTOMIZE_CONFIRM_PURCHASE_TRUNK_LAYOUT",
        (true, _, _) => "CUSTOMIZE_CONFIRM_PURCHASE_TRUNK_LAYOUT_REPLACE",
        (false, 0, _) => "UI_ICE_INSTALL_TRUNK_LAYOUT_CONFIRM",
        (false, _, 0) => "CUSTOMIZE_CONFIRM_INSTALL_TRUNK_LAYOUT_REPLACE_WITH_STOCK",
        (false, _, _) => "CUSTOMIZE_CONFIRM_INSTALL_TRUNK_LAYOUT_REPLACE",
    }
}

/// The Neon row's page (`UI_CustomNeonMain`, `0x548010`): Underglow Neon,
/// Engine Neon and Trunk Neon. No cabin row: the PC game sells none, and
/// the cabin's colour is never written (`0x6387BD`, N22).
pub const NEON_PAGE: [Row; 3] = [Row::Neon, Row::EngineNeon, Row::TrunkNeon];

/// Why a Neon page row refuses its list (`0x56A880`): the engine neon
/// wants the level 3 engine (car slot 13), the trunk neon the CUSTOM trunk
/// layout (car slot 34 above level 2); the dialog's label.
pub fn neon_needs(row: Row, engine_level: u8, trunk_layout_level: u8) -> Option<&'static str> {
    match row {
        Row::EngineNeon if engine_level < 3 => Some("CUSTOMIZE_CONFIRM_NEED_TO_UPGRADE_ENGINE"),
        Row::TrunkNeon if trunk_layout_level <= 2 => {
            Some("CUSTOMIZE_CONFIRM_NEED_TO_UPGRADE_TRUNK_AUDIO")
        }
        _ => None,
    }
}

impl Row {
    /// The main list, in `0x5593E0`'s order (case 0), Trunk Audio after
    /// Hydraulics. The gauges' three colours are no rows of it: Custom
    /// Gauges' sets open `UI_ChooseCustomHUD`, where they are chosen
    /// (`custom_hud`).
    pub const ALL: [Row; 10] = [
        Row::CustomGauges,
        Row::Neon,
        Row::WindowTint,
        Row::Lights,
        Row::NitrousPurge,
        Row::Hydraulics,
        Row::TrunkAudio,
        Row::Spinners,
        Row::SplitHoods,
        Row::Doors,
    ];

    /// The gauges' colours (car slots `0xA4` to `0xA6`), fitted by
    /// `UI_ChooseCustomHUD`; their parts are database slot 65's.
    pub const GAUGE_COLOURS: [Row; 3] = [Row::GaugeBacking, Row::GaugeNeedles, Row::GaugeNumbers];

    /// The main list a visit shows (`0x5593E0` case 0): Custom Gauges
    /// (`0xA3`) only while `0x83898C` is not 1, so the career's garage (the
    /// crib's Change Parts) lists the rest without it; a shop and the front
    /// end's Customize (`0x83898C` 3) list it first.
    pub fn main(garage: bool) -> &'static [Row] {
        if garage {
            &Row::ALL[1..]
        } else {
            &Row::ALL
        }
    }

    /// Its label on the Neon page (`UI_ICE_NEON_UNDERCAR` ...).
    pub fn neon_label(self) -> &'static str {
        match self {
            Row::EngineNeon => "Engine Neon",
            Row::TrunkNeon => "Trunk Neon",
            _ => "Underglow Neon",
        }
    }

    /// Its icon's texture on the Neon page (`0x548010`'s `0x53BC90` calls).
    pub fn neon_icon(self) -> u32 {
        match self {
            Row::EngineNeon => 0x05D4_1FAC,
            Row::TrunkNeon => 0x759C_2BCA,
            _ => 0x745E_E753,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Row::TrunkAudio => "Trunk Audio",
            Row::CustomGauges => "Custom Gauges",
            Row::GaugeBacking => "Gauge Backing Colour",
            Row::GaugeNeedles => "Gauge Needle Colour",
            Row::GaugeNumbers => "Gauge Number Colour",
            Row::Neon => "Neon",
            Row::WindowTint => "Window Tint",
            Row::Lights => "Lights",
            Row::NitrousPurge => "Nitrous Purge",
            Row::Hydraulics => "Hydraulics",
            Row::Spinners => "Spinners",
            Row::SplitHoods => "Split Hoods",
            Row::Doors => "Doors",
            Row::EngineNeon | Row::TrunkNeon => self.neon_label(),
            Row::TrunkComponents => "Audio Components",
            Row::TrunkSlot(_) => "Trunk Slot",
        }
    }

    /// Its label on the Trunk Audio pages: "Trunk Layout", "Audio
    /// Components", "Trunk Slot n" (`UI_ICE_TRUNK_AUDIO_LAYOUT_SELECTION`,
    /// `_COMPONENTS`, `_COMPONENT`; n the position from 1, I).
    pub fn trunk_label(self) -> String {
        match self {
            Row::TrunkAudio => "Trunk Layout".to_string(),
            Row::TrunkSlot(position) => format!("Trunk Slot {}", position + 1),
            _ => self.label().to_string(),
        }
    }

    /// Its icon in the shop's row (`FrontB.lzc`).
    pub fn icon(self) -> &'static str {
        match self {
            Row::TrunkAudio | Row::TrunkComponents | Row::TrunkSlot(_) => "VISUAL_PART_TRUNK_AUDIO",
            Row::CustomGauges | Row::GaugeBacking | Row::GaugeNeedles | Row::GaugeNumbers => {
                "VISUAL_PART_CUSTOM_HUDS"
            }
            Row::Neon | Row::EngineNeon | Row::TrunkNeon => "VISUAL_PART_NEON",
            Row::WindowTint => "VISUAL_PART_WINDOW_TINT",
            Row::Lights => "VISUAL_PART_HEAD_LIGHT_COLOR",
            Row::NitrousPurge => "VISUAL_PART_NOS_PURGE",
            Row::Hydraulics => "VISUAL_PART_HYDRAULICS",
            Row::Spinners => "VISUAL_PART_SPINNERS",
            Row::SplitHoods => "VISUAL_PART_SPLIT_HOODS",
            Row::Doors => "VISUAL_PART_SCISSOR_DOORS",
        }
    }

    /// The database slot its parts are filed under (SHOPS2.md 5.1); the
    /// gauges' colours share one.
    pub fn database_slot(self) -> Option<u8> {
        Some(match self {
            Row::CustomGauges => 64,
            Row::GaugeBacking | Row::GaugeNeedles | Row::GaugeNumbers => 65,
            Row::Neon | Row::EngineNeon | Row::TrunkNeon => 54,
            Row::WindowTint => 53,
            Row::Lights => 56,
            Row::NitrousPurge => 59,
            Row::Hydraulics => 58,
            Row::Doors => 57,
            Row::TrunkAudio => crate::car_trunk_audio::LAYOUT_TYPE,
            Row::TrunkSlot(position) => {
                crate::car_trunk_audio::database_type(usize::from(position))
            }
            Row::Spinners | Row::SplitHoods | Row::TrunkComponents => return None,
        })
    }

    /// The customisation slot the car keeps the part in (`0x802DE8`).
    pub fn car_slot(self) -> u16 {
        match self {
            Row::TrunkAudio | Row::TrunkComponents => 34,
            Row::TrunkSlot(position) => 35 + u16::from(position.min(11)),
            Row::CustomGauges => 163,
            Row::GaugeBacking => 164,
            Row::GaugeNeedles => 165,
            Row::GaugeNumbers => 166,
            Row::Neon => 154,
            Row::EngineNeon => 155,
            Row::TrunkNeon => 157,
            Row::WindowTint => 153,
            Row::Lights => 159,
            Row::NitrousPurge => 162,
            Row::Hydraulics => 161,
            Row::Spinners => 74,
            Row::SplitHoods => 9,
            Row::Doors => 160,
        }
    }

    /// Its shop item (`0x501920`'s table at `0x837D30`).
    pub fn shop_item(self) -> u32 {
        match self {
            Row::CustomGauges | Row::GaugeBacking | Row::GaugeNeedles | Row::GaugeNumbers => 23,
            Row::Lights => 24,
            Row::Neon => 25,
            Row::EngineNeon => 26,
            Row::TrunkNeon => 28,
            Row::NitrousPurge => 29,
            Row::WindowTint => 32,
            Row::Doors => 35,
            Row::Hydraulics => 36,
            Row::SplitHoods => 34,
            Row::TrunkAudio | Row::TrunkComponents => crate::car_trunk_audio::LAYOUT_ITEM,
            Row::TrunkSlot(_) => crate::car_trunk_audio::COMPONENT_ITEM,
            Row::Spinners => 0,
        }
    }

    /// Whether the runtime shows what the row's parts change. The trunk's
    /// layouts show only with it open, the doors and split hoods only in the
    /// shop's animations, and the hydraulics want a button and their lift's
    /// scale. The engine's and trunk's neon show only with the hood or the
    /// trunk open. The spinners are rims (`car_rims`), with a screen of
    /// their own.
    pub fn built(self) -> bool {
        matches!(
            self,
            Row::Spinners
                | Row::Neon
                | Row::EngineNeon
                | Row::TrunkNeon
                | Row::Doors
                | Row::SplitHoods
                | Row::TrunkAudio
                | Row::TrunkComponents
                | Row::TrunkSlot(_)
                | Row::Hydraulics
                | Row::CustomGauges
                | Row::GaugeBacking
                | Row::GaugeNeedles
                | Row::GaugeNumbers
                | Row::WindowTint
                | Row::Lights
                | Row::NitrousPurge
        )
    }
}

/// One part of a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub hash: u32,
    /// The database's name: `TYPE 2 LEFT WHEEL NOZZLE`, `XENON`.
    pub name: String,
    /// Its label in the game's text, when it has one.
    pub label_hash: Option<u32>,
    pub level: u8,
    attributes: Vec<(u32, u32)>,
    /// Its owner's name hash: a trunk layout's car.
    owner: Option<u32>,
}

impl Part {
    /// A part the shop lists from elsewhere (a split hood, `car_body`):
    /// its hash, name, label and level, no attributes.
    pub fn named(hash: u32, name: &str, label_hash: Option<u32>, level: u8) -> Self {
        Self {
            hash,
            name: name.to_string(),
            label_hash,
            level,
            attributes: Vec::new(),
            owner: None,
        }
    }

    fn get(&self, name: &str) -> Option<u32> {
        let key = bstring_hash(name);
        self.attributes
            .iter()
            .find(|(each, _)| *each == key)
            .map(|(_, value)| *value)
    }

    fn get_key(&self, key: u32) -> Option<u32> {
        self.attributes
            .iter()
            .find(|(each, _)| *each == key)
            .map(|(_, value)| *value)
    }

    fn float(&self, name: &str) -> f32 {
        self.get(name).map_or(0.0, f32::from_bits)
    }

    /// Its colour, `RED`, `GREEN`, `BLUE`.
    pub fn rgb(&self) -> Option<[u8; 3]> {
        let channel = |key| self.get_key(key).map(|value| value.min(255) as u8);
        Some([
            channel(attr::RED)?,
            channel(attr::GREEN)?,
            channel(attr::BLUE)?,
        ])
    }

    /// A tint's car material.
    pub fn material(&self) -> Option<u32> {
        self.get_key(MATERIAL)
    }

    /// A neon's two colours, RGBA (`RED` ... `ALPHA`, `RED2` ... `ALPHA2`):
    /// a steady neon has them equal, a PULSE one's first alpha is 16 against
    /// 64. `None` for the stock NO NEON, whose alphas are 0.
    pub fn neon(&self) -> Option<[[u8; 4]; 2]> {
        let channel = |name| self.get(name).map_or(0, |value| value.min(255) as u8);
        let first = [
            channel("RED"),
            channel("GREEN"),
            channel("BLUE"),
            channel("ALPHA"),
        ];
        let second = [
            channel("RED2"),
            channel("GREEN2"),
            channel("BLUE2"),
            channel("ALPHA2"),
        ];
        (first[3] > 0 || second[3] > 0).then_some([first, second])
    }

    /// A Door Style's `ANIMSTYLE`: 0 REG, 1 SCISSOR, 2 SUICIDE.
    pub fn anim_style(&self) -> u32 {
        self.get("ANIMSTYLE").unwrap_or(0)
    }

    /// A gauge set's index, 0 the stock.
    pub fn hud_index(&self) -> Option<u8> {
        self.get("HUDINDEX").map(|value| value.min(10) as u8)
    }

    /// A purge part's style.
    pub fn purge(&self) -> Option<PurgeStyle> {
        let flag = |name| self.get(name).is_some_and(|value| value != 0);
        let shift = |prefix: &str| {
            let hue = self.float(&format!("{prefix}HUE"));
            let sat = self.float(&format!("{prefix}SAT"));
            let lum = self.float(&format!("{prefix}LUM"));
            (hue != 0.0 || sat != 0.0 || lum != 0.0).then_some([hue, sat, lum])
        };
        Some(PurgeStyle {
            hood_group: self.get("HOODEMITTER")?,
            wheel_group: self.get("WHEELEMITTER")?,
            hood: [flag("HOODLEFT"), flag("HOODRIGHT")],
            wheel: [flag("WHEELLEFT"), flag("WHEELRIGHT")],
            hood_shift: shift("HOOD"),
            wheel_shift: shift("TIRE"),
        })
    }
}

/// What a purge part sets (SHOPS2.md 2.3 to 2.5): the emitter group for the
/// hood's nozzles and the wheels', which nozzles vent (left, right), and the
/// hue, saturation and value each group's colour is moved by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PurgeStyle {
    pub hood_group: u32,
    pub wheel_group: u32,
    pub hood: [bool; 2],
    pub wheel: [bool; 2],
    pub hood_shift: Option<[f32; 3]>,
    pub wheel_shift: Option<[f32; 3]>,
}

/// The shop's parts, row by row, in the database's order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalogue {
    rows: Vec<(Row, Vec<Part>)>,
    /// Every car's trunk layouts, [`Catalogue::set_car`] lists the car's.
    layouts: Vec<Part>,
}

impl Catalogue {
    pub fn build(db: &PartsDatabase) -> Self {
        let mut rows = Vec::new();
        let mut layouts = Vec::new();
        // The components by size, kept under each size's first position.
        let sizes = [Row::TrunkSlot(0), Row::TrunkSlot(2), Row::TrunkSlot(4)];
        for row in Row::ALL
            .into_iter()
            .chain(Row::GAUGE_COLOURS)
            .chain([Row::EngineNeon, Row::TrunkNeon])
            .chain(sizes)
        {
            let Some(slot) = row.database_slot() else {
                rows.push((row, Vec::new()));
                continue;
            };
            let parts = db
                .in_slot(slot)
                .map(|part| Part {
                    hash: part.hash,
                    name: db.name(part).to_string(),
                    label_hash: db.attribute(part, attr::LANGUAGEHASH),
                    level: part.level(),
                    attributes: db.attributes_of(part),
                    owner: db.owner_hash(part),
                })
                .collect();
            if row == Row::TrunkAudio {
                layouts = parts;
                rows.push((row, Vec::new()));
            } else {
                rows.push((row, parts));
            }
        }
        Self { rows, layouts }
    }

    /// The Trunk Audio row's layouts for the car `car` (its name), its own
    /// four (`0x61BA30`).
    pub fn set_car(&mut self, car: &str) {
        let owner = crate::car_materials::bstring_hash(car);
        let parts = self
            .layouts
            .iter()
            .filter(|part| part.owner == Some(owner))
            .cloned()
            .collect();
        self.set_parts(Row::TrunkAudio, parts);
    }

    pub fn parse(globalb: &[u8]) -> Option<Self> {
        Some(Self::build(&PartsDatabase::parse(globalb)?))
    }

    /// A row the car's own parts fill (the Split Hoods, the car's slot-9
    /// hoods of tier index 5, `0x539960`): its parts replaced.
    pub fn set_parts(&mut self, row: Row, parts: Vec<Part>) {
        match self.rows.iter_mut().find(|(each, _)| *each == row) {
            Some((_, held)) => *held = parts,
            None => self.rows.push((row, parts)),
        }
    }

    pub fn parts(&self, row: Row) -> &[Part] {
        // A position's parts are its size's.
        let row = match row {
            Row::TrunkSlot(position) => Row::TrunkSlot(
                [0, 2, 4][usize::from(crate::car_trunk_audio::SIZE[usize::from(position.min(11))])],
            ),
            row => row,
        };
        self.rows
            .iter()
            .find(|(each, _)| *each == row)
            .map_or(&[], |(_, parts)| parts.as_slice())
    }

    /// The part a car wears in a row: the one its customisation names, or
    /// the level-0 part every car is fitted with.
    pub fn fitted(&self, row: Row, chosen: Option<u32>) -> Option<&Part> {
        let parts = self.parts(row);
        chosen
            .and_then(|hash| parts.iter().find(|part| part.hash == hash))
            .or_else(|| parts.iter().find(|part| part.level == 0))
    }

    /// The part of a row with exactly `hash`, with no stock fallback: a
    /// racer's configuration slot as `0x634800` reads it, where a hash that
    /// names no part (a preset's `0xA82CAB94` in slot 162) is none and builds
    /// no purge. [`Catalogue::fitted`]'s level-0 fallback is the player's
    /// save's rule.
    pub fn exact(&self, row: Row, hash: u32) -> Option<&Part> {
        self.parts(row).iter().find(|part| part.hash == hash)
    }
}

/// `0x488270`: RGB, 0 to 1, to hue, saturation and value, hue in [0, 1).
pub fn to_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / delta + 2.0) / 6.0
    } else {
        ((r - g) / delta + 4.0) / 6.0
    };
    let saturation = if max <= 0.0 { 0.0 } else { delta / max };
    [hue, saturation, max]
}

/// `0x4883F0`: back to RGB.
pub fn to_rgb([h, s, v]: [f32; 3]) -> [f32; 3] {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - (h6 % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h6 as usize {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

/// `0x48B920`: a colour moved as a purge part moves its keys: hue plus the
/// shift wrapped into [0, 1), saturation and value plus theirs held to [0,
/// 1]; `rgb` 0 to 255.
pub fn shift_colour(rgb: [f32; 3], [hue, sat, lum]: [f32; 3]) -> [f32; 3] {
    let [h, s, v] = to_hsv(rgb.map(|channel| channel / 255.0));
    to_rgb([
        (h + hue).rem_euclid(1.0),
        (s + sat).clamp(0.0, 1.0),
        (v + lum).clamp(0.0, 1.0),
    ])
    .map(|channel| channel * 255.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// `0x5593E0`: Custom Gauges heads a shop's list and is not in the
    /// garage's, the rest in the same order.
    #[test]
    fn the_garage_lists_no_custom_gauges() {
        assert_eq!(Row::main(false)[0], Row::CustomGauges);
        assert!(!Row::main(true).contains(&Row::CustomGauges));
        assert_eq!(Row::main(true), &Row::main(false)[1..]);
        for row in Row::GAUGE_COLOURS {
            assert!(!Row::main(false).contains(&row));
        }
    }

    /// `0x545510`'s header for the shop, as English.bin reads it.
    #[test]
    fn the_header_is_the_shops_name() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        assert_eq!(strings.get(HEADER), Some("Car Specialties Shop"));
    }

    /// SHOPS2.md 5.1: 31 tints, 14 bulbs, 63 purges and 11 gauge sets; the
    /// stock parts are the level-0 ones: the `WINDSHIELD` tint, the (100,
    /// 95, 75) bulb, TYPE 1's four nozzles and gauge set 0.
    #[test]
    fn the_rows_hold_the_databases_parts() {
        let Some(bytes) = globalb() else {
            return;
        };
        let catalogue = Catalogue::parse(&bytes).expect("the parts");
        assert_eq!(catalogue.parts(Row::WindowTint).len(), 31);
        assert_eq!(catalogue.parts(Row::Lights).len(), 14);
        assert_eq!(catalogue.parts(Row::NitrousPurge).len(), 63);
        assert_eq!(catalogue.parts(Row::CustomGauges).len(), 11);
        let tint = catalogue
            .fitted(Row::WindowTint, None)
            .expect("the stock tint");
        assert_eq!(tint.material(), Some(bstring_hash("WINDSHIELD")));
        let bulb = catalogue.fitted(Row::Lights, None).expect("the stock bulb");
        assert_eq!(bulb.rgb(), Some([100, 95, 75]));
        let purge = catalogue
            .fitted(Row::NitrousPurge, None)
            .and_then(Part::purge)
            .expect("the stock purge");
        assert_eq!(purge.hood_group, 0xCA1A_73DC);
        assert_eq!(purge.wheel_group, 0x0E74_5E27);
        assert_eq!((purge.hood, purge.wheel), ([true, true], [true, true]));
        assert_eq!(purge.hood_shift, None);
        let gauges = catalogue
            .fitted(Row::CustomGauges, None)
            .expect("the stock gauges");
        assert_eq!(gauges.hud_index(), Some(0));
        let flames = catalogue
            .parts(Row::CustomGauges)
            .iter()
            .find(|part| part.name == "FLAMES")
            .expect("the Flames gauges");
        assert_eq!(flames.hud_index(), Some(1));
    }

    /// TRUNK_AUDIO.md A: the 240SX's four layouts at levels 0 to 3,
    /// priced as item 30; the positions' parts by size, NO COMPONENTS
    /// first: 17 small, 22 medium, 17 large, item 31.
    #[test]
    fn the_trunk_audio_rows_list_the_cars_layouts_and_the_components() {
        assert_eq!(Row::TrunkSlot(4).car_slot(), 39);
        assert_eq!(Row::TrunkSlot(4).database_slot(), Some(63));
        assert_eq!(Row::TrunkAudio.shop_item(), 30);
        assert_eq!(Row::TrunkSlot(0).shop_item(), 31);
        assert_eq!(Row::TrunkSlot(10).trunk_label(), "Trunk Slot 11");
        assert_eq!(
            layout_question(true, 1, 3),
            "CUSTOMIZE_CONFIRM_PURCHASE_TRUNK_LAYOUT_REPLACE"
        );
        assert_eq!(
            layout_question(false, 2, 0),
            "CUSTOMIZE_CONFIRM_INSTALL_TRUNK_LAYOUT_REPLACE_WITH_STOCK"
        );
        let Some(bytes) = globalb() else {
            return;
        };
        let mut catalogue = Catalogue::parse(&bytes).expect("the parts");
        assert!(catalogue.parts(Row::TrunkAudio).is_empty());
        catalogue.set_car("240SX");
        let levels: Vec<u8> = catalogue
            .parts(Row::TrunkAudio)
            .iter()
            .map(|part| part.level)
            .collect();
        assert_eq!(levels, [0, 1, 2, 3]);
        for (position, count) in [(0u8, 17), (6, 17), (2, 22), (11, 22), (4, 17), (5, 17)] {
            let parts = catalogue.parts(Row::TrunkSlot(position));
            assert_eq!(parts.len(), count, "{position}");
            assert_eq!(parts[0].name, "NO COMPONENTS");
        }
    }

    /// INNER_NEON.md: the Neon page's three rows, 154, 155 and 157, each
    /// the 23 colours, priced as items 25, 26 and 28; the engine's row
    /// wants the level 3 engine, the trunk's the CUSTOM layout.
    #[test]
    fn the_neon_page_sells_three_neons() {
        assert_eq!(
            NEON_PAGE.map(Row::car_slot),
            [154, 155, 157],
            "no cabin row (156)"
        );
        assert_eq!(NEON_PAGE.map(Row::shop_item), [25, 26, 28]);
        assert_eq!(
            neon_needs(Row::EngineNeon, 2, 3),
            Some("CUSTOMIZE_CONFIRM_NEED_TO_UPGRADE_ENGINE")
        );
        assert_eq!(neon_needs(Row::EngineNeon, 3, 0), None);
        assert_eq!(
            neon_needs(Row::TrunkNeon, 3, 2),
            Some("CUSTOMIZE_CONFIRM_NEED_TO_UPGRADE_TRUNK_AUDIO")
        );
        assert_eq!(neon_needs(Row::TrunkNeon, 0, 3), None);
        assert_eq!(neon_needs(Row::Neon, 0, 0), None);
        let Some(bytes) = globalb() else {
            return;
        };
        let catalogue = Catalogue::parse(&bytes).expect("the parts");
        for row in NEON_PAGE {
            assert_eq!(catalogue.parts(row).len(), 23, "{row:?}");
        }
        let red = catalogue
            .parts(Row::EngineNeon)
            .iter()
            .find(|part| part.name.contains("RED") && part.name.contains("PULSE"))
            .expect("a red pulse");
        assert_eq!(red.level, 3);
        assert!(red.neon().is_some());
    }

    /// DOORS_HOODS.md A: the Doors row's STOCK, SCISSOR and SUICIDE, their
    /// `ANIMSTYLE` 0, 1, 2 at levels 0, 3, 3.
    #[test]
    fn the_doors_row_sells_three_styles() {
        let Some(bytes) = globalb() else {
            return;
        };
        let catalogue = Catalogue::parse(&bytes).expect("the parts");
        let doors: Vec<(&str, u32, u8)> = catalogue
            .parts(Row::Doors)
            .iter()
            .map(|part| (part.name.as_str(), part.anim_style(), part.level))
            .collect();
        assert_eq!(
            doors,
            vec![("STOCK", 0, 0), ("SCISSOR", 1, 3), ("SUICIDE", 2, 3)]
        );
        assert_eq!(Row::Doors.shop_item(), 35);
    }

    /// [`Catalogue::exact`]: TYPE 1 ALL NOZZLES by its hash (0x66971060,
    /// part 7454, R4's racers'); the story cars' preset hash 0xA82CAB94
    /// names no purge, so none, where [`Catalogue::fitted`] gives the stock
    /// part; a hash of another row's part is none in this row.
    #[test]
    fn exact_finds_only_the_named_part() {
        let Some(bytes) = globalb() else {
            return;
        };
        let catalogue = Catalogue::parse(&bytes).expect("the parts");
        let type1 = catalogue
            .exact(Row::NitrousPurge, 0x6697_1060)
            .expect("TYPE 1 ALL NOZZLES");
        assert_eq!(type1.name, "TYPE 1 ALL NOZZLES");
        assert_eq!(
            type1.purge(),
            catalogue.fitted(Row::NitrousPurge, None).unwrap().purge()
        );
        assert!(catalogue.exact(Row::NitrousPurge, 0xA82C_AB94).is_none());
        assert_eq!(
            catalogue
                .fitted(Row::NitrousPurge, Some(0xA82C_AB94))
                .map(|part| part.hash),
            Some(0x6697_1060)
        );
        let bulb = catalogue.parts(Row::Lights)[0].hash;
        assert!(catalogue.exact(Row::NitrousPurge, bulb).is_none());
        assert_eq!(
            catalogue.exact(Row::Lights, bulb).map(|part| part.hash),
            Some(bulb)
        );
    }

    /// SHOPS2.md 2.4: "RED" (hue 0.33, saturation 1) takes the purge's grey
    /// first key (130, 130, 135) from a hue of 240 degrees to 359.
    #[test]
    fn a_red_purge_turns_the_grey_red() {
        let [h, _, _] = to_hsv([130.0 / 255.0, 130.0 / 255.0, 135.0 / 255.0]);
        assert!((h * 360.0 - 240.0).abs() < 0.5, "{}", h * 360.0);
        let red = shift_colour([130.0, 130.0, 135.0], [0.33, 1.0, 0.0]);
        let [h, s, v] = to_hsv(red.map(|c| c / 255.0));
        assert!((h * 360.0 - 358.8).abs() < 0.5, "{}", h * 360.0);
        assert!((s - 1.0).abs() < 1e-4 && (v - 135.0 / 255.0).abs() < 1e-3);
        let back = to_rgb(to_hsv([0.2, 0.5, 0.9]));
        assert!(back
            .iter()
            .zip([0.2, 0.5, 0.9])
            .all(|(a, b)| (a - b).abs() < 1e-5));
    }
}
