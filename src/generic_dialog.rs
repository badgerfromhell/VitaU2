//! The original's generic dialog, as the port's shop questions and notices
//! ask it (item 1 of the shops' round 9, `tools/research-fesounds/TABLE.md`).
//!
//! **Asked** by `0x558790` (a question) or `0x558430` (a notice), through
//! `0x558680` / `0x558390` into `0x558020`, which fills a record the dialog
//! screen (`0x5541C0`) copies to its `+0x58`:
//!
//! | Record | Question (`0x558790`'s arguments) | Notice |
//! |---|---|---|
//! | `+0x300` | Button1's text, 3rd (`YES` `0xF770` in every shop's) | |
//! | `+0x304` | Button1's message, 5th | |
//! | `+0x308` | Button2's text, 4th (`NO` `0x61C`) | |
//! | `+0x30C` | Button2's message, 6th | |
//! | `+0x310`, `+0x314` | | the single button's text `0x639` (OK) and message `0x34DC1BEC` |
//! | `+0x318` | BACK's message, 7th | `0xB4EDEB6D` |
//! | `+0x324` | the package asked for, 2nd, or none | |
//! | `+0x328` | 2 buttons | 1 |
//! | `+0x32C` | BACK taken: 1 always | 1 |
//!
//! **Drawn** ([`changes`]) in the package `0x526C40` picks ([`package`]):
//! the one the caller named, else by the body's bytes times the font's
//! line height (`CONDUITMDITC_TT21I`'s `+0x24`): `GenericDialog_SMALL.fng`
//! under 2561, `_MED` under 5122, `_LARGE` from there. `0x54C3D0` writes
//! the body into `message_blurb`, the two labels into Button1 and Button2
//! and hides Button3 (`0xB8A7C6CE`), or with one button hides Button1 and
//! Button2 and labels Button3; then it **focuses Button2**
//! (`0x52CE40` on `0xB8A7C6CD`), the single button with one.
//!
//! **Answered** by the dialog's handler `0x54C050` ([`Dialog::press`]):
//! Accept on a button's box sends its message (`+0x35C`, `+0x364`,
//! `+0x36C`: the record's `+0x304`, `+0x30C`, `+0x314`) with SELECT; BACK,
//! taken while `+0x384` is set, sends `+0x370` (`+0x318`) with BACK;
//! LEFT and RIGHT play their sounds with two buttons, the package moving
//! the focus between them with no wrap (`fe_screen_sounds::dialog`).
//!
//! The port's own questions (the World Map's GPS or Teleport, Developer >
//! Streaming's new career) take the same dialog: ours.

use crate::feng::Changes;

/// The three sizes `0x526C40` picks among (`FRONTEND/FrontB.lzc`).
pub const SMALL: &str = "GenericDialog_SMALL.fng";
pub const MED: &str = "GenericDialog_MED.fng";
pub const LARGE: &str = "GenericDialog_LARGE.fng";
pub const PACKAGES: [&str; 3] = [SMALL, MED, LARGE];

/// The font `0x526C40` measures in (`0x79B898`), its line height `+0x24`.
pub const MEASURE_FONT: &str = "CONDUITMDITC_TT21I";
/// `0x79B894` and `0x79B890`: SMALL under the first, LARGE from the second.
pub const SMALL_BELOW: f32 = 2561.0;
pub const LARGE_FROM: f32 = 5122.0;

/// A button's words: the original's key, which `0x54C3D0` sets as a
/// label (`0x495460` at `0x54C452`, `0x54C467`, `0x54C47C`; a file lacking
/// it leaves the package's own text), or the port's own word on a dialog
/// of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Words {
    Key(u32),
    Ours(&'static str),
}

impl Words {
    /// Its key; 0 for the port's own word, which has none.
    pub const fn key(self) -> u32 {
        match self {
            Words::Key(key) => key,
            Words::Ours(_) => 0,
        }
    }

    /// Its text by `word` (a key's text, `None` where the file lacks it):
    /// the port's own as written.
    pub fn text(self, word: &dyn Fn(u32) -> Option<String>) -> Option<String> {
        match self {
            Words::Key(key) => word(key),
            Words::Ours(text) => Some(text.to_string()),
        }
    }
}

/// The buttons' words: every shop question's Yes and No (`0xF770`,
/// `0x61C`), a notice's OK (`0x639`), the vinyl layer's Change and Remove
/// (`0x563100`), and the car lot's trade or browse (`0x4ED9E0`, mode 4).
/// Every language file holds the seven.
pub const YES: Words = Words::Key(0xF770);
pub const NO: Words = Words::Key(0x061C);
pub const OK: Words = Words::Key(0x0639);
pub const CHANGE: Words = Words::Key(0x548B_4385);
pub const REMOVE: Words = Words::Key(0x7758_F62D);
pub const TRADE_THIS: Words = Words::Key(0xFB75_E78F);
pub const BROWSE_OTHERS: Words = Words::Key(0x2699_CF8E);

/// The packages' objects (`0x54C3D0`): the body, the title (left as the
/// package's own "Memory Card" by the original, hidden here as the port's
/// other dialogs hide it), the three labels and their boxes.
pub mod object {
    pub const BODY: u32 = 0x1E26_40FA;
    pub const TITLE: u32 = 0x426C_7B4D;
    pub const BUTTON1: u32 = 0xDA47_3D2F;
    pub const BUTTON2: u32 = 0xDA47_3D30;
    pub const BUTTON3: u32 = 0xDA47_3D31;
    pub const BOX1: u32 = 0xB8A7_C6CC;
    pub const BOX2: u32 = 0xB8A7_C6CD;
    pub const BOX3: u32 = 0xB8A7_C6CE;
}

/// The highlight scripts and the focused label's pulse.
const HIGHLIGHT: u32 = 0x249D_B7B7;
const UNHIGHLIGHT: u32 = 0x7AB5_521A;
const PULSE_MS: f32 = 1200.0;

/// [`SMALL`] as the crib's Performance Tuning question spells it
/// (`0x790D74`, `0x4AF780`): the same package, the port finding packages
/// by their lower-case name.
pub const SMALL_CRIB: &str = "GenericDialog_Small.fng";

/// The original's askers a dialog goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    /// `0x558430`: a notice, OK sending `0x34DC1BEC`.
    Notice,
    /// `0x558570`: a notice whose button's words and message are the
    /// caller's (OK in every one the port asks).
    NoticeButton,
    /// `0x558790`: a question, two buttons.
    Question,
}

impl Asker {
    /// The asker's address.
    pub const fn address(self) -> u32 {
        match self {
            Asker::Notice => 0x0055_8430,
            Asker::NoticeButton => 0x0055_8570,
            Asker::Question => 0x0055_8790,
        }
    }
}

/// Where one of the port's dialogs is asked in the original: the callers
/// (each a start and a size) that ask every one of `bodies` (language
/// hashes) through `asker` with `package` as its 2nd argument, `None` the
/// empty string (`0x783FE5`), which `0x526C40` sizes by the body. The test
/// `every_dialog_is_its_callers` reads each in the executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub callers: &'static [(u32, u32)],
    pub asker: Asker,
    pub package: Option<&'static str>,
    pub bodies: &'static [u32],
}

impl Asked {
    /// A dialog of the port's own (ours): no caller, sized by its body.
    pub const OURS: Asked = Asked {
        callers: &[],
        asker: Asker::Question,
        package: None,
        bodies: &[],
    };
}

/// A language label's hash (`bStringHash`), for [`asked`]'s bodies.
const fn label(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut hash = 0xFFFF_FFFFu32;
    let mut at = 0;
    while at < bytes.len() {
        hash = hash.wrapping_mul(33).wrapping_add(bytes[at] as u32);
        at += 1;
    }
    hash
}

macro_rules! asked {
    ($($(#[$doc:meta])* $name:ident: $asker:ident, $package:expr,
        [$(($at:expr, $len:expr)),* $(,)?], [$($body:expr),* $(,)?];)*) => {
        $(
            $(#[$doc])*
            pub const $name: Asked = Asked {
                callers: &[$(($at, $len)),*],
                asker: Asker::$asker,
                package: $package,
                bodies: &[$($body),*],
            };
        )*
        /// Every caller this table names, for the test.
        pub const ALL: &[(&str, Asked)] = &[$((stringify!($name), $name)),*];
    };
}

/// The port's dialogs by the original's call that asks them, each read in
/// the executable (`every_dialog_is_its_callers`): its package is what the
/// caller names, so `0x526C40` sizes only those with the empty string by
/// their body. `tools/research-notices/` lists the calls (`askers.py`)
/// and their packages (`check.py`).
pub mod asked {
    use super::{label, Asked, Asker, Bank, MED, SMALL, SMALL_CRIB};

    asked! {
        /// The Body shop's parts browser (`UI_GenericParts_Browser`,
        /// `0x566490`): a part installed already, the wide body in the
        /// way (item 114), the carbon list's warnings and the vinyl
        /// categories' refusals (item 212); the empty string.
        PARTS_NOTICES: Notice, None, [(0x566490, 5082)], [
            label("CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED"),
            label("CUSTOMIZE_CONFIRM_MUST_REMOVE_WIDEBODY_FIRST"),
            0x9796_DFB4, 0xB3BB_B11D, 0x9038_54F0, 0x82DF_D62A,
            0x3706_F93D, 0xD8B8_402A, 0xEB58_7F14,
        ];
        /// Its not enough bank (`0x566E16`, [`SMALL`]).
        PARTS_SHORT: Notice, Some(SMALL), [(0x566490, 5082)], [
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// Its buy or install and the carbon conversions; the empty
        /// string.
        PARTS_QUESTIONS: Question, None, [(0x566490, 5082)], [
            label("CUSTOMIZE_CONFIRM_PURCHASE_PART"),
            label("CUSTOMIZE_CONFIRM_APPLY_PART"),
            label("CONFIRM_REVERT_TRUNK_FROM_CARBON"),
            label("CONFIRM_REVERT_KIT_FROM_CARBON"),
            label("CUSTOMIZE_CONFIRM_VINYL_CARBON_KIT"),
            label("CONFIRM_PURCHASE_CONVERT_KIT_TO_CARBON"),
            label("CONFIRM_CONVERT_KIT_TO_CARBON"),
            label("CONFIRM_PURCHASE_CONVERT_TRUNK_TO_CARBON"),
            label("CONFIRM_CONVERT_TRUNK_TO_CARBON"),
        ];
        /// A vinyl's pick in the parts browser (`0x559240`): not enough
        /// bank on [`SMALL`].
        VINYL_SHORT: Notice, Some(SMALL), [(0x559240, 408)], [
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... and into the cart on [`MED`].
        VINYL_ADD: Question, Some(MED), [(0x559240, 408)], [
            label("ADD_VINYL_TO_INVOICE"),
            label("ADD_UNIQUE_VINYL_TO_INVOICE"),
        ];
        /// The rims' and spinners' browser (`0x559AB0`, from
        /// `UI_ChooseRims`' `0x567A50`): installed and not enough bank on
        /// [`SMALL`].
        RIMS_NOTICES: Notice, Some(SMALL), [(0x559AB0, 372)], [
            label("CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED"),
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... buy or install on [`SMALL`].
        RIMS_QUESTIONS: Question, Some(SMALL), [(0x559AB0, 372)], [
            label("CUSTOMIZE_CONFIRM_PURCHASE_PART"),
            label("CUSTOMIZE_CONFIRM_APPLY_PART"),
        ];
        /// The rim brands' stock row (`UI_ChooseRimBrand`, `0x55F080`):
        /// on already; the empty string.
        RIM_STOCK_NOTICE: Notice, None, [(0x55F080, 690)], [
            label("CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED"),
        ];
        /// ... back to stock; the empty string.
        RIM_STOCK_QUESTION: Question, None, [(0x55F080, 690)], [
            label("CUSTOMIZE_CONFIRM_RESET_TO_STOCK"),
        ];
        /// One performance part (`UI_BuyPerformanceParts`' row,
        /// `0x55A230`): installed; the empty string.
        PERF_PART_NOTICE: Notice, None, [(0x55A230, 464)], [
            label("CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED"),
        ];
        /// ... not enough bank on [`SMALL`].
        PERF_PART_SHORT: Notice, Some(SMALL), [(0x55A230, 464)], [
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... buy or install; the empty string.
        PERF_PART_QUESTIONS: Question, None, [(0x55A230, 464)], [
            label("CUSTOMIZE_CONFIRM_PURCHASE_PART"),
            label("CUSTOMIZE_CONFIRM_APPLY_PART"),
        ];
        /// A performance package's row (`0x559F80`): installed already;
        /// the empty string.
        PERF_PACKAGE_NOTICE: Notice, None, [(0x559F80, 439)], [
            label("CUSTOMIZE_CONFIRM_PACKAGE_ALREADY_INSTALLED"),
        ];
        /// ... not enough bank on [`SMALL`].
        PERF_PACKAGE_SHORT: Notice, Some(SMALL), [(0x559F80, 439)], [
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... buy or install, a worse part's warning buying or
        /// installing; the empty string.
        PERF_PACKAGE_QUESTIONS: Question, None, [(0x559F80, 439)], [
            label("CUSTOMIZE_CONFIRM_PURCHASE_PERF_PACKAGE"),
            label("CUSTOMIZE_CONFIRM_APPLY_PERF_PACAKGE"),
            0xFDDD_0C23, 0x0217_453F,
        ];
        /// The packages' stock row (`0x55A140`): stock already; the empty
        /// string.
        PERF_STOCK_NOTICE: Notice, None, [(0x55A140, 235)], [
            label("CUSTOMIZE_CONFIRM_PERF_ALREADY_STOCK"),
        ];
        /// ... back to stock; the empty string.
        PERF_STOCK_QUESTION: Question, None, [(0x55A140, 235)], [
            label("CUSTOMIZE_CONFIRM_RESET_TO_STOCK"),
        ];
        /// Custom Gauges' sets (`UI_ChooseCustomHUD`, `0x563D00`): its
        /// notices by `0x558570` on [`SMALL`].
        GAUGES_NOTICES: NoticeButton, Some(SMALL), [(0x563D00, 2000)], [
            label("CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED"),
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... buy or install on [`SMALL`].
        GAUGES_QUESTIONS: Question, Some(SMALL), [(0x563D00, 2000)], [
            label("CUSTOMIZE_CONFIRM_PURCHASE_PART"),
            label("CUSTOMIZE_CONFIRM_APPLY_PART"),
        ];
        /// The Car Specialties shop's parts (`UI_IcePartsOverlay`,
        /// `0x568D30`): installed and not enough bank on [`SMALL`].
        ICE_NOTICES: Notice, Some(SMALL), [(0x568D30, 1952)], [
            label("CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED"),
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... buy or install, a trunk layout's own questions, on
        /// [`SMALL`] (`..._PURCHASE_TRUNK_LAYOUT_REPLACE` is a sum, no
        /// constant of its own).
        ICE_QUESTIONS: Question, Some(SMALL), [(0x568D30, 1952)], [
            label("CUSTOMIZE_CONFIRM_PURCHASE_PART"),
            label("CUSTOMIZE_CONFIRM_APPLY_PART"),
            label("CUSTOMIZE_CONFIRM_PURCHASE_TRUNK_LAYOUT"),
            label("UI_ICE_INSTALL_TRUNK_LAYOUT_CONFIRM"),
            label("CUSTOMIZE_CONFIRM_INSTALL_TRUNK_LAYOUT_REPLACE_WITH_STOCK"),
            label("CUSTOMIZE_CONFIRM_INSTALL_TRUNK_LAYOUT_REPLACE"),
        ];
        /// The neon overlay's parts (`UI_NeonPartsOverlay`, `0x56A300`):
        /// installed and not enough bank on [`SMALL`].
        NEON_NOTICES: Notice, Some(SMALL), [(0x56A300, 1353)], [
            label("CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED"),
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... buy or install on [`SMALL`].
        NEON_QUESTIONS: Question, Some(SMALL), [(0x56A300, 1353)], [
            label("CUSTOMIZE_CONFIRM_PURCHASE_PART"),
            label("CUSTOMIZE_CONFIRM_APPLY_PART"),
        ];
        /// The Neon page's rows (`UI_CustomNeonMain`, `0x56A880`): the
        /// engine's and the trunk audio's upgrade first, on [`SMALL`].
        NEON_LOCKED: Notice, Some(SMALL), [(0x56A880, 635)], [
            label("CUSTOMIZE_CONFIRM_NEED_TO_UPGRADE_ENGINE"),
            label("CUSTOMIZE_CONFIRM_NEED_TO_UPGRADE_TRUNK_AUDIO"),
        ];
        /// The Car Specialties shop's rows (`UI_ICEMAIN`, `0x568740`): the
        /// purge wants nitrous first, on [`SMALL`].
        PURGE_NEEDS_NOS: Notice, Some(SMALL), [(0x568740, 1515)], [
            label("CUSTOMIZE_WANT_NOS_PURGE_INSTALL_NOS_FIRST"),
        ];
        /// Leaving a shop: the performance shop (`0x55C520`), the Car
        /// Specialties (`0x568740`), the Body shop's browser (`0x566490`)
        /// and the Graphics shop (`0x562C50`); the empty string.
        SHOP_EXIT: Question, None, [
            (0x55C520, 942), (0x568740, 1515), (0x566490, 5082), (0x562C50, 1193),
        ], [
            label("SHOP_EXIT_CONFIRMATION"),
        ];
        /// The Graphics shop's leave with a cart (`0x562C50`): bought or
        /// fitted, on [`SMALL`].
        GRAPHICS_LEAVE: Question, Some(SMALL), [(0x562C50, 1193)], [
            label("PAINT_SHOP_CONFIRM_PURCHASE_CHANGED_SETUP"),
            label("PAINT_SHOP_CONFIRM_INSTALL_CHANGED_SETUP"),
        ];
        /// Its Cancel Changes (`0x562C50` on PAD_BUTTON1); the empty
        /// string.
        GRAPHICS_CANCEL: Question, None, [(0x562C50, 1193)], [
            label("CONFIRM_RESET_CUSTOMIZE_CATEGORY_VINYLS"),
            label("CONFIRM_RESET_CUSTOMIZE_CATEGORY_DECALS"),
            label("CONFIRM_RESET_CUSTOMIZE_CATEGORY_PAINT"),
        ];
        /// Purchase Setup (`0x562B90`): the cart's question on [`SMALL`].
        PURCHASE_SETUP: Question, Some(SMALL), [(0x562B90, 189)], [
            label("PAINT_SHOP_CONFIRM_PURCHASE_SETUP"),
        ];
        /// ... the empty cart's notice on [`SMALL`].
        PURCHASE_SETUP_EMPTY: Notice, Some(SMALL), [(0x562B90, 189)], [
            label("PAINT_SHOP_CANT_PURCHASE_NO_CHANGES"),
        ];
        /// The paint grid (`UI_Paint`, `0x563410`): an area that cannot
        /// be painted; the empty string.
        PAINT_REFUSALS: Notice, None, [(0x563410, 2092)], [
            label("CUSTOMIZE_CANT_PAINT_STOCK_PARTS"),
            label("CUSTOMIZE_CANT_PAINT_STOCK_ENGINE"),
            label("CUSTOMIZE_CANT_PAINT_NON_SPINNER"),
            label("STRING_SPOILERS_NO_PAINT"),
            label("STRING_ROOF_NO_PAINT"),
            label("STRING_MIRRORS_NO_PAINT"),
        ];
        /// ... not enough bank on [`SMALL`].
        PAINT_SHORT: Notice, Some(SMALL), [(0x563410, 2092)], [
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... a paint, or a vinyl's colour, into the cart on [`SMALL`]
        /// (its touch's twin `0x55D410` asks the paint's the same).
        PAINT_QUESTIONS: Question, Some(SMALL), [(0x563410, 2092)], [
            label("ADD_PAINT_TO_INVOICE"),
            label("CHOOSE_VINYL_COLOR"),
            label("ADD_VINYL_TO_INVOICE"),
        ];
        /// A vinyl layer (`UI_ChooseVinylLayer`, `0x563100`): Change or
        /// Remove; the empty string.
        VINYL_LAYER: Question, None, [(0x563100, 400)], [
            label("CONFIRM_UNIQUE_CHANGE_REMOVE"),
            label("CONFIRM_CHANGE_REMOVE_VINYL_LAYER"),
        ];
        /// The decal positions' layouts (`UI_DecalMain`, `0x56B3B0`) on
        /// [`SMALL`].
        DECAL_LAYOUT: Question, Some(SMALL), [(0x56B3B0, 1354)], [
            label("CONFIRM_CHANGE_DECAL_LAYOUT"),
            label("CUSTOMIZE_CONFIRM_REMOVE_ALL_DECALS"),
        ];
        /// One position's decals (`UI_DecalsOverlay`, `0x56B960`): on
        /// already, the slot empty, not enough bank, on [`SMALL`].
        DECAL_NOTICES: Notice, Some(SMALL), [(0x56B960, 1545)], [
            label("CUSTOMIZE_CONFIRM_PART_ALREADY_INSTALLED"),
            label("CUSTOMIZE_DECAL_SLOT_ALREADY_EMPTY"),
            label("CUSTOMIZE_NOT_ENOUGH_MONEY"),
        ];
        /// ... off, bought or fitted on [`SMALL`].
        DECAL_QUESTIONS: Question, Some(SMALL), [(0x56B960, 1545)], [
            label("CUSTOMIZE_CONFIRM_REMOVE_DECAL"),
            label("CUSTOMIZE_CONFIRM_PURCHASE_PART"),
            label("CUSTOMIZE_CONFIRM_APPLY_PART"),
        ];
        /// A unique part (`UI_ChooseUniquePart`, `0x5616A0`) on [`SMALL`].
        UNIQUE_PART: Question, Some(SMALL), [(0x5616A0, 0x80)], [
            label("CUSTOMIZE_CONFIRM_APPLY_PART"),
        ];
        /// The career's car lot (`0x4ED9E0`): a purchase, a trade-in, D-Day's
        /// first car (the purchase's body) and the exit; the empty string.
        LOT_QUESTIONS: Question, None, [(0x4ED9E0, 1905)], [
            0xDA8F_3E96, 0x8521_5BC6, 0x3192_F5D1, label("SHOP_EXIT_CONFIRMATION"),
        ];
        /// ... no car in garage slot 0, by `0x558570`; the empty string.
        LOT_NO_CAR: NoticeButton, None, [(0x4ED9E0, 1905)], [0x272E_BEBA];
        /// The career's Car Select (`0x4DFC50`): drive this one instead;
        /// the empty string.
        CAR_SELECT_QUESTION: Question, None, [(0x4DFC50, 1226)], [0x1231_C38F];
        /// ... driving it already, an open slot, a locked one, by
        /// `0x558570`; the empty string.
        CAR_SELECT_NOTICES: NoticeButton, None, [(0x4DFC50, 1226)], [
            0x7EE8_4E4E, 0xCF3B_2D70, 0x2415_BE66,
        ];
        /// The crib's BACK (`UI_CareerCrib`, `0x4AF3A0`): Return to Explore
        /// Mode from the world, Back to Main Menu from the front end, on
        /// [`SMALL`].
        CRIB_BACK: Question, Some(SMALL), [(0x4AF3A0, 649)], [0x60B4_2AFB, 0xCB5E_3178];
        /// The crib's Return to Explore Mode row (`0x4AF630`) on [`SMALL`].
        CRIB_RESUME: Question, Some(SMALL), [(0x4AF630, 0x50)], [0x60B4_2AFB];
        /// Its Performance Tuning / Dyno row (`0x4AF780`) on [`SMALL_CRIB`].
        CRIB_TUNING: Question, Some(SMALL_CRIB), [(0x4AF780, 0x50)], [0xB10A_E56F];
        /// Its Back to Main Menu row (`0x4AF7D0`) on [`SMALL`].
        CRIB_MAIN_MENU: Question, Some(SMALL), [(0x4AF7D0, 0x50)], [0xCB5E_3178];
        /// The crib's World Map, an event (`0x4E0F60`); the empty string.
        CRIB_RACE: Question, None, [(0x4E0F60, 1029)], [0xEC94_88BB];
        /// Quit Tuning (`0x564DD0`); the empty string (the career's from a
        /// shop, `0xB3FB59A9`, is a sum).
        QUIT_TUNING: Question, None, [(0x564DD0, 201)], [
            label("CONFIRM_QUIT_TUNING"),
            label("STRING_QUIT_GARAGE"),
            label("OL_MSG_CONFIRM_QUIT_ONLINE_TUNING"),
        ];
        /// Tuning's Save (`0x5647E0`); the empty string.
        TUNE_SAVE: Question, None, [(0x5647E0, 1182)], [
            label("CONFIRM_SETTINGS_CHANGED_SAVE"),
        ];
        /// Tuning's Store (`0x55A580`); the empty string.
        TUNE_STORE: Question, None, [(0x55A580, 159)], [
            label("CONFIRM_SETTINGS_CHANGED_STORE"),
        ];
        /// A tuning page's tip (`0x5650C0` with `0x510120`'s text,
        /// `0x5654D0` with the graph's and the nitrous's); the empty string.
        TUNE_TIP: Notice, None, [(0x5654D0, 638)], [
            label("DYNO_TIP_ECU"),
            label("DYNO_TIP_TURBO"),
            label("DYNO_TIP_NITROUS"),
        ];
        /// Gameplay > Save moved (`0x4A7F70`); the empty string.
        GAMEPLAY_SAVE: Question, None, [(0x4A7F70, 159)], [0x22BC_94AF, 0xF356_8B86];
        /// The help bar's Quit Game (`0x55DE00`); the empty string.
        QUIT_GAME: Question, None, [(0x55DE00, 409)], [0x9DE6_B485];
    }

    /// The parts browser's checks (`0x566490`): the Body shop's parts.
    pub const PARTS: Bank = Bank {
        installed: PARTS_NOTICES,
        short: PARTS_SHORT,
        ask: PARTS_QUESTIONS,
    };
    /// The rims' and spinners' (`0x559AB0`).
    pub const RIMS: Bank = Bank {
        installed: RIMS_NOTICES,
        short: RIMS_NOTICES,
        ask: RIMS_QUESTIONS,
    };
    /// One performance part's (`0x55A230`).
    pub const PERF_PART: Bank = Bank {
        installed: PERF_PART_NOTICE,
        short: PERF_PART_SHORT,
        ask: PERF_PART_QUESTIONS,
    };
    /// Custom Gauges' (`0x563D00`).
    pub const GAUGES: Bank = Bank {
        installed: GAUGES_NOTICES,
        short: GAUGES_NOTICES,
        ask: GAUGES_QUESTIONS,
    };
    /// The Car Specialties shop's parts (`0x568D30`).
    pub const ICE: Bank = Bank {
        installed: ICE_NOTICES,
        short: ICE_NOTICES,
        ask: ICE_QUESTIONS,
    };
    /// The Neon page's parts (`0x56A300`).
    pub const NEON: Bank = Bank {
        installed: NEON_NOTICES,
        short: NEON_NOTICES,
        ask: NEON_QUESTIONS,
    };
}

/// What a shop asks for each of a part's bank checks (`bank::Verdict`):
/// installed already, not enough bank, and the buy or install question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bank {
    pub installed: Asked,
    pub short: Asked,
    pub ask: Asked,
}

/// The package a dialog asked with the empty string is drawn in, by the
/// body its `changes` write in the language's own bytes.
pub fn sized(
    changes: &Changes,
    strings: &crate::language::Strings,
    line_height: f32,
) -> &'static str {
    let bytes = changes
        .by_hash
        .get(&object::BODY)
        .and_then(|change| change.text.as_deref())
        .map_or(0, |body| strings.file_bytes(body));
    package(None, bytes, line_height)
}

/// `0x526C40`: `named` the package the caller asked for, else the size by
/// the body's `bytes` times the font's `line_height`.
pub fn package(named: Option<&'static str>, bytes: usize, line_height: f32) -> &'static str {
    if let Some(named) = named {
        return named;
    }
    let measure = bytes as f32 * line_height;
    if measure < SMALL_BELOW {
        SMALL
    } else if measure < LARGE_FROM {
        MED
    } else {
        LARGE
    }
}

/// The buttons a dialog shows (`+0x328`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    /// A notice: Button3 alone.
    One(Words),
    /// A question: Button1 and Button2.
    Two(Words, Words),
}

impl Buttons {
    pub fn count(self) -> usize {
        match self {
            Buttons::One(_) => 1,
            Buttons::Two(..) => 2,
        }
    }

    /// The question's Yes and No.
    pub const YES_NO: Buttons = Buttons::Two(YES, NO);
    /// A notice's OK.
    pub const OK: Buttons = Buttons::One(OK);
}

/// What a press on the dialog did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still up.
    Open,
    /// Accept on Button1 (`+0x304`) or the single button (`+0x314`).
    First,
    /// Accept on Button2 (`+0x30C`).
    Second,
    /// BACK (`+0x318`).
    Back,
}

/// A dialog up: its buttons and the focused one (0 Button1, 1 Button2; a
/// notice's single button is 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub buttons: Buttons,
    pub focus: usize,
}

impl Dialog {
    /// `0x54C3D0`: a question opens on Button2, a notice on its button.
    pub fn open(buttons: Buttons) -> Dialog {
        Dialog {
            buttons,
            focus: buttons.count() - 1,
        }
    }

    /// `0x54C050` with the package's own focus: LEFT to Button1 and RIGHT
    /// to Button2 with no wrap, Accept the focused button, BACK BACK.
    pub fn press(&mut self, press: crate::fe_screen_sounds::Press) -> Outcome {
        use crate::fe_screen_sounds::Press;
        match (press, self.buttons) {
            (Press::Left, Buttons::Two(..)) => self.focus = 0,
            (Press::Right, Buttons::Two(..)) => self.focus = 1,
            (Press::Accept, Buttons::Two(..)) if self.focus == 1 => return Outcome::Second,
            (Press::Accept, _) => return Outcome::First,
            (Press::Back, _) => return Outcome::Back,
            _ => {}
        }
        Outcome::Open
    }

    /// The press's sound (`fe_screen_sounds::dialog`, BACK taken).
    pub fn sound(
        &self,
        press: crate::fe_screen_sounds::Press,
    ) -> Option<crate::fe_screen_sounds::Sound> {
        crate::fe_screen_sounds::dialog(press, self.buttons.count(), true)
    }

    /// The touch layout's buttons (`fe_touch`): each label with its box.
    pub fn touch_buttons(&self) -> Vec<Vec<u32>> {
        match self.buttons {
            Buttons::One(_) => vec![vec![object::BUTTON3, object::BOX3]],
            Buttons::Two(..) => vec![
                vec![object::BUTTON1, object::BOX1],
                vec![object::BUTTON2, object::BOX2],
            ],
        }
    }
}

/// `0x54C3D0`'s changes: the body, the buttons labelled, the unused ones
/// hidden, the focused one highlighted and its label pulsing; the title
/// hidden. `word` turns a key into its text, `None` where the file lacks
/// it, which leaves the package's own.
pub fn changes(
    dialog: &Dialog,
    body: &str,
    word: &dyn Fn(u32) -> Option<String>,
    pulse_ms: f32,
) -> Changes {
    let mut changes = Changes::default();
    changes.by_hash.entry(object::BODY).or_default().text = Some(body.to_string());
    changes.by_hash.entry(object::TITLE).or_default().hidden = Some(true);
    let shown: Vec<(u32, u32, Words)> = match dialog.buttons {
        Buttons::One(only) => {
            for hidden in [object::BUTTON1, object::BUTTON2, object::BOX1, object::BOX2] {
                changes.by_hash.entry(hidden).or_default().hidden = Some(true);
            }
            vec![(object::BUTTON3, object::BOX3, only)]
        }
        Buttons::Two(first, second) => {
            for hidden in [object::BUTTON3, object::BOX3] {
                changes.by_hash.entry(hidden).or_default().hidden = Some(true);
            }
            vec![
                (object::BUTTON1, object::BOX1, first),
                (object::BUTTON2, object::BOX2, second),
            ]
        }
    };
    for (at, (label, frame, words)) in shown.into_iter().enumerate() {
        let focused = at == dialog.focus;
        let change = changes.by_hash.entry(label).or_default();
        change.text = words.text(word);
        change.script = Some(if focused {
            (HIGHLIGHT, pulse_ms.rem_euclid(PULSE_MS))
        } else {
            (UNHIGHLIGHT, 0.0)
        });
        changes.by_hash.entry(frame).or_default().script =
            Some((if focused { HIGHLIGHT } else { UNHIGHLIGHT }, 0.0));
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fe_screen_sounds::Press;

    /// `0x54C3D0`: with two buttons the focus call (`0x52CE40`) takes
    /// Button2's box (`0x54C54E`), with one the single box (`0x54C6C0`);
    /// the labels are the record's `+0x300` and `+0x308` (the screen's
    /// `+0x358`, `+0x360`).
    #[test]
    fn a_question_opens_on_its_second_button() {
        assert_eq!(Dialog::open(Buttons::YES_NO).focus, 1);
        assert_eq!(Dialog::open(Buttons::OK).focus, 0);
    }

    /// `0x54C050`: each box's Accept sends its message (`+0x35C`, `+0x364`,
    /// `+0x36C`), BACK `+0x370` while `+0x384` is set; LEFT and RIGHT
    /// (`0x9120409E`, `0xB5971BF1`) only their sounds with two buttons.
    #[test]
    fn the_handler_answers_the_focused_button() {
        let mut q = Dialog::open(Buttons::YES_NO);
        assert_eq!(q.press(Press::Accept), Outcome::Second);
        assert_eq!(q.press(Press::Left), Outcome::Open);
        assert_eq!(q.press(Press::Left), Outcome::Open);
        assert_eq!(q.focus, 0, "no wrap");
        assert_eq!(q.press(Press::Accept), Outcome::First);
        assert_eq!(q.press(Press::Right), Outcome::Open);
        assert_eq!(q.press(Press::Right), Outcome::Open);
        assert_eq!(q.focus, 1, "no wrap");
        assert_eq!(q.press(Press::Back), Outcome::Back);
        let mut n = Dialog::open(Buttons::OK);
        assert_eq!(n.press(Press::Left), Outcome::Open);
        assert!(n.sound(Press::Left).is_none());
        assert_eq!(n.press(Press::Accept), Outcome::First);
        assert_eq!(n.press(Press::Back), Outcome::Back);
        assert!(q.sound(Press::Left).is_some());
    }

    /// `0x526C40`'s sizes: the thresholds at `0x79B894` and `0x79B890`
    /// and the font named at `0x79B898`, whose line height (GLOBALA's) is
    /// what the body's bytes are multiplied by.
    #[test]
    fn the_size_follows_the_body() {
        assert_eq!(package(Some(SMALL), 500, 32.0), SMALL);
        assert_eq!(package(None, 80, 32.0), SMALL);
        assert_eq!(package(None, 81, 32.0), MED);
        assert_eq!(package(None, 160, 32.0), MED);
        assert_eq!(package(None, 161, 32.0), LARGE);
    }

    /// The size counts the language file's own bytes: every string of every
    /// language the port offers, Korean's pairs among them, measured from
    /// its text as from the file.
    #[test]
    fn the_body_is_measured_in_the_files_bytes() {
        for language in crate::language::OFFERED {
            let Ok(file) = std::fs::read(format!("../nfsu2/{}", language.file())) else {
                return;
            };
            let raw = crate::language::Strings::parse(&file);
            let strings = crate::language::Strings::parse_wide(&file);
            let mut checked = 0;
            for hash in strings.hashes() {
                let (Some(raw), Some(text)) = (raw.get(hash), strings.get(hash)) else {
                    continue;
                };
                assert_eq!(
                    strings.file_bytes(text),
                    raw.chars().count(),
                    "{}: {hash:08X} {text}",
                    language.file()
                );
                checked += 1;
            }
            assert!(checked > 3000, "{}: {checked}", language.file());
        }
    }

    /// The main menu's questions, each asked with the empty string, so sized
    /// by its body: too many cars and a delete (`0x4FC1F0`), the
    /// transmission (`0x497D50`), Quit Game (`0x55DE00`) and the save
    /// prompt's (`0x49C690`); and the size each has in English, the save
    /// prompt's and the car limit's past SMALL's 80 bytes.
    #[test]
    fn the_menus_questions_are_sized_by_their_bodies() {
        let asked = [
            (0x4FC1F0, 2945, 0x9192_1A8D, Asker::NoticeButton, MED),
            (0x4FC1F0, 2945, 0x3671_61F5, Asker::Question, SMALL),
            (0x497D50, 78, 0x3000_3D27, Asker::Question, SMALL),
            (0x55DE00, 409, 0x9DE6_B485, Asker::Question, SMALL),
            (0x49C690, 812, 0x22BC_94AF, Asker::Question, MED),
            (0x49C690, 812, 0xF356_8B86, Asker::Question, MED),
        ];
        if let Some((_, strings)) = crate::feng::rest_check::fonts_and_strings() {
            for (_, _, body, _, size) in asked {
                let changes = changes(
                    &Dialog::open(Buttons::YES_NO),
                    strings.get(body).unwrap(),
                    &|_| None,
                    0.0,
                );
                assert_eq!(sized(&changes, &strings, 32.0), size, "{body:08X}");
            }
        }
    }

    /// The buttons' words: every shop question's Yes and No pushed before
    /// `0x558790` (Graphics shop `0x562C50`, parts browser `0x566490`,
    /// performance shop `0x55C520`), the vinyl layer's Change and Remove
    /// (`0x563100`), the lot's trade and browse (`0x4ED9E0`); and their
    /// English.
    #[test]
    fn the_buttons_are_the_callers() {
        if let Some((_, strings)) = crate::feng::rest_check::fonts_and_strings() {
            for (words, english) in [
                (YES, "Yes"),
                (NO, "No"),
                (OK, "OK"),
                (CHANGE, "Change"),
                (REMOVE, "Remove"),
                (TRADE_THIS, "Trade this car?"),
                (BROWSE_OTHERS, "Browse My Other Cars"),
            ] {
                assert_eq!(strings.get(words.key()), Some(english), "{words:?}");
            }
        }
    }

    /// Every dialog [`asked`] names: each caller asks each body through
    /// its asker with its package, and the language has the body.
    #[test]
    fn every_dialog_is_its_callers() {
        assert_eq!(label("CUSTOMIZE_NOT_ENOUGH_MONEY"), 0xD1AC_60BE);
        let strings = crate::feng::rest_check::fonts_and_strings().map(|(_, strings)| strings);
        if let Some(strings) = strings.as_ref() {
            for (name, asked) in asked::ALL {
                for &body in asked.bodies {
                    assert!(strings.get(body).is_some(), "{name}: {body:08X}");
                }
            }
        }
    }

    #[test]
    fn the_changes_label_and_focus() {
        let word = |key: u32| match Words::Key(key) {
            YES => Some("Yes".to_string()),
            NO => Some("No".to_string()),
            OK => Some("OK".to_string()),
            _ => None,
        };
        let q = Dialog::open(Buttons::YES_NO);
        let c = changes(&q, "Leave?", &word, 0.0);
        assert_eq!(c.by_hash[&object::BODY].text.as_deref(), Some("Leave?"));
        assert_eq!(c.by_hash[&object::BUTTON1].text.as_deref(), Some("Yes"));
        assert_eq!(c.by_hash[&object::BUTTON2].text.as_deref(), Some("No"));
        assert_eq!(c.by_hash[&object::BOX2].script, Some((HIGHLIGHT, 0.0)));
        assert_eq!(c.by_hash[&object::BOX1].script, Some((UNHIGHLIGHT, 0.0)));
        assert_eq!(c.by_hash[&object::BOX3].hidden, Some(true));
        let n = Dialog::open(Buttons::OK);
        let c = changes(&n, "Done.", &word, 0.0);
        assert_eq!(c.by_hash[&object::BUTTON3].text.as_deref(), Some("OK"));
        assert_eq!(c.by_hash[&object::BOX1].hidden, Some(true));
        assert_eq!(c.by_hash[&object::BOX3].script, Some((HIGHLIGHT, 0.0)));
        // A key the file lacks leaves the package's own; the port's own as
        // written.
        let ours = Dialog::open(Buttons::Two(CHANGE, Words::Ours("Ours")));
        let c = changes(&ours, "", &word, 0.0);
        assert_eq!(c.by_hash[&object::BUTTON1].text, None);
        assert_eq!(c.by_hash[&object::BUTTON2].text.as_deref(), Some("Ours"));
    }
}
