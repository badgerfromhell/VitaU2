//! The PC's help bar, `UI_PC_Help_Bar.fng` (`GLOBAL/GLOBALB.BUN`; the
//! profile name's ruling 9, group 30 of the push,
//! `tools/research-push/plan/group-30-help-bar-host.md`): the one bar the PC
//! draws at the bottom of every menu screen in place of the screens' own
//! console bars, which flag `0x40` hides (`0x51C860`, group 31). Its left
//! box holds the profile name (`PLAYER_NAME` `0xEB406FEC`) and, in a career,
//! the bank (`PLAYER_CASH` `0xEB3A688A`) alternating with it; its six
//! `BUTTONn` with their `icon_n` carry the screen's actions.
//!
//! - **The masks** ([`MASKS`], [`mask`]): the screen factory `0x50B790`
//!   finds a package's row in `0x7F7DC8` (7 words a row, the first whose name
//!   hashes to the package's and whose constructor is not 0) and hands its
//!   word `+0xC` to the constructor, which the base screen `0x551DE0` keeps
//!   at screen `+0x20` and, when not 0, gives the help bar's `0x54E6E0`.
//! - **The labels** ([`label`], `0x52D330`): a language hash for each bit,
//!   resolved in `LANGUAGES/English.bin`.
//! - **The bar's rules** ([`HelpBar::open`], `0x54E6E0`): the name always
//!   printed; bits 1 and 2 the box; each set bit but `0x8000`, `0x10000`,
//!   `0x20000` and `0x80000000` the next button, laid out by `0x5428B0`;
//!   `mask & 0x18000 == 0` the `RealGroup` and the box shown.
//! - **The bottom line** ([`bottom_line`], `0x51DD90`, `0x537F50`): in a
//!   career the name 0.75 s, then the bank 5 s, the one shown fading in as
//!   the other fades out, the bank printed `%$d` (a PC
//!   screenshot: the profile's name and "30,349" in the Graphics Shop).
//!
//! # Where the table comes from
//!
//! The factory's table is in `SPEED2.EXE`'s `.data`. The executable is
//! canon, so it is decoded offline from the 1.2 build, by
//! `tools/research-push/helpbar_masks.py`, and committed
//! here: the runtime never reads the executable. The labels are code
//! immediates of `0x52D330` (`.text`, the same build). Nothing here is game
//! content: the package, its strings and the language file stay `nfsu2/`'s.
//!
//! The online modes' adjustments (`0x54E70C..0x54E73D`): a LAN session
//! (`0x200`) drops `0x4000`, EA Messenger ([`session_mask`]). Ours: sessions
//! 8 and `0x100` trading bit 1 for 2 at the online service's state 3 are
//! not applied, the Vita has no online service; the bar's own gates (`+0x6C`, set by
//! `0x54E6A0`, and `0x8384DC`, the bar made, `0x552280`) are taken as open:
//! the dialogs that close them are their own (`0x5511E0`). The clock is
//! continuous: the original takes each frame's `dt * 4000` ticks truncated
//! (`0x577310`), so each of its holds runs up to a frame longer.

use crate::feng::{feng_hash, money, printed, Changes, Package, SCRIPT_INIT};
use crate::language::Strings;

/// The package and its bundle.
pub const PACKAGE: &str = "UI_PC_Help_Bar.fng";
pub const BUNDLE: &str = "GLOBAL/GLOBALB.BUN";

/// The six buttons, `button%d` and `icon_%d` from 1 (`0x79C91C`,
/// `0x79C914`; the constructor `0x551F80` keeps them in this order).
pub const BUTTONS: usize = 6;

/// The bits `0x54E6E0` and `0x5428B0` read by value.
pub mod bit {
    /// "Quit Game": the box shown, the name or the alternation.
    pub const QUIT: u32 = 0x1;
    /// "Logoff" (online): the box hidden.
    pub const LOGOFF: u32 = 0x2;
    /// "Back".
    pub const BACK: u32 = 0x400;
    /// "Reset Keys To Default", "Reset to default" once a world has loaded.
    pub const RESET: u32 = 0x800;
    /// No button; the `In_Game` layout, and no `RealGroup` show.
    pub const IN_GAME: u32 = 0x8000;
    /// No button; the in-game layouts (`0x5428B0`), `RealGroup` hidden.
    pub const PAUSE: u32 = 0x1_0000;
    /// No button; with [`PAUSE`], `Pause_Menu_Main` for `Pause_Options`.
    pub const PAUSE_MAIN: u32 = 0x2_0000;
    /// "Decal Color", "Repaint" over the vinyl layers.
    pub const DECAL_COLOUR: u32 = 0x80_0000;
    /// No button; with [`PAUSE`], the `Event_Results` layout.
    pub const EVENT_RESULTS: u32 = 0x8000_0000;
    /// The bits that take no button (`0x54E898..0x54E8C0`).
    pub const UNLABELLED: [u32; 4] = [IN_GAME, PAUSE, PAUSE_MAIN, EVENT_RESULTS];
}

/// The objects' names.
pub mod object {
    pub const PLAYER_NAME: &str = "PLAYER_NAME";
    pub const PLAYER_CASH: &str = "PLAYER_CASH";
    /// The box: the name, the bank and their frame (`0x79C820`).
    pub const REAL_GROUP: &str = "RealGroup";
    /// The online icons (`0x79C82C`).
    pub const OL_ICON_GROUP: &str = "OL_ICON_GROUP";
}

/// The scripts by hash.
pub mod script {
    /// `Fade_In` and `Fade_Out` (`0x79B2EC`, `0x79B2E0`), 320 ms each on
    /// the name and the bank.
    pub const FADE_IN: u32 = 0xBCC0_0F05;
    pub const FADE_OUT: u32 = 0x54C2_0A66;
    /// `Hide` (`0x78FC44`), on `OL_ICON_GROUP` by bit 1.
    pub const HIDE: u32 = 0x0016_A259;
    /// The in-game layouts `0x5428B0` runs on a button's label and icon
    /// (`0x79C0A0`, `0x79C090`, `0x79C080`, `0x79C070`); out of the game
    /// it restarts their `Init` (`0x78F9D4`).
    pub const IN_GAME: u32 = 0xC3EB_04AF;
    pub const EVENT_RESULTS: u32 = 0xFCC0_20D2;
    pub const PAUSE_MENU_MAIN: u32 = 0xA95D_B9D5;
    pub const PAUSE_OPTIONS: u32 = 0x2B5A_03A8;
}

/// The screens' help masks, `(package, its FEng hash, mask)`: the factory
/// rows (`0x7F7DC8`) a screen can be made from, the first by hash, mask not
/// 0, in the table's order. Generated by
/// `tools/research-push/helpbar_masks.py` from `SPEED2.EXE`'s
/// `.data`; do not edit.
pub const MASKS: &[(&str, u32, u32)] = &[
    ("UI_Main.fng", 0xC343_126A, 0x00000005),
    ("UI_OptionsMain.fng", 0x1E74_C936, 0x00000405),
    ("UI_Options.fng", 0x551C_A351, 0x00000401),
    ("UI_Wheel_Options.fng", 0xCC2F_DCA5, 0x00000401),
    ("UI_PC_Customize_Options.fng", 0xC4AC_C9A5, 0x00000401),
    ("UI_Options_PC_Controller.fng", 0xE0EE_65E6, 0x00000C01),
    ("UI_PC_LAN_ServerSelect.fng", 0x6287_3328, 0x40000405),
    ("UI_PC_LAN.fng", 0x75EE_FE12, 0x00000405),
    ("UI_Trailers.fng", 0x320B_FC0B, 0x00000401),
    ("Credits.fng", 0xE5FE_9776, 0x00000401),
    ("UI_CareerCrib.fng", 0xC2F1_8417, 0x00000405),
    ("UI_CribRewardOptionsMain.fng", 0xB886_401B, 0x00000405),
    ("UI_CareerCarSelect.fng", 0x5D9A_506D, 0x00000405),
    ("UI_StartCareer.fng", 0x72D5_3145, 0x00000405),
    ("UI_MagazineSelect.fng", 0x99D0_89D1, 0x00000405),
    ("UI_RewardsSponsor.fng", 0xD2B8_43F1, 0x00000401),
    ("UI_CareerWorldMap.fng", 0x68C6_961D, 0x00008401),
    ("UI_Status_Master.fng", 0xC8AE_F194, 0x00018400),
    ("EA_Trax_Jukebox.fng", 0xE76B_2AC3, 0x00000401),
    ("UI_CareerCarLot.fng", 0x271C_4DFC, 0x00000405),
    ("UI_Pause.fng", 0x3212_4083, 0x00030404),
    ("UI_PauseOptionsMain.fng", 0x73F5_1C74, 0x00030404),
    ("UI_PauseOptions.fng", 0xAEA9_078F, 0x00010400),
    ("UI_InGame_WorldMap.fng", 0xB105_A73B, 0x00018400),
    ("UI_EngageMessageDialog.fng", 0x05CE_C041, 0x00018404),
    ("UI_SMS_Mailbox.fng", 0x82A9_EDA3, 0x0001A500),
    ("UI_QRModeSelect.fng", 0xF6C9_9F4D, 0x00000405),
    ("UI_QRModeOptions.fng", 0xCC35_F1D9, 0x00000405),
    ("UI_QRTrackSelect.fng", 0x71B1_7FBD, 0x00000405),
    ("UI_QRCarSelect.fng", 0x8E2B_101E, 0x00001405),
    ("UI_OLCarSelect.fng", 0xE41A_DAD6, 0x00001405),
    ("UI_DebugCarCustomize.fng", 0xA00A_3025, 0x00000405),
    ("UI_ChooseCustomizeCategory.fng", 0x887B_BEA7, 0x00000405),
    ("UI_ChoosePerformanceCategory.fng", 0x5583_D0F6, 0x00000405),
    ("UI_GenericParts_Browser.fng", 0xAF09_F84F, 0x00000405),
    ("UI_ChoosePaintCategory.fng", 0xB314_2EC0, 0x00000605),
    ("UI_ChoosePerformancePackage.fng", 0xEA58_8A04, 0x00000441),
    ("UI_BuyPerformanceParts.fng", 0xF799_E091, 0x00000409),
    ("UI_PerformanceBrandSelect.fng", 0xD0C5_04BE, 0x00000005),
    ("UI_Paint.fng", 0x8BBD_0BE1, 0x00000405),
    ("UI_ChooseVinylLayer.fng", 0x5EC5_17B5, 0x00000405),
    ("UI_ChooseUniquePart.fng", 0x448E_9C14, 0x00000409),
    ("UI_DecalMain.fng", 0x1BF6_D703, 0x00000405),
    ("UI_DecalsOverlay.fng", 0xD0DC_9293, 0x00000405),
    ("UI_ChooseCustomHUD.fng", 0x72B3_01E2, 0x00000405),
    ("UI_ChooseRimBrand.fng", 0x95F0_AA95, 0x00000405),
    ("UI_Rims_Browser.fng", 0x0668_3A43, 0x00000405),
    ("UI_ChooseSpinner.fng", 0x86B0_E485, 0x00000405),
    ("UI_PerformanceDyno_MAIN.fng", 0x3FAA_5455, 0x00000404),
    ("UI_PerformanceTuning_Master.fng", 0x36C6_BD57, 0x00000404),
    ("UI_PerformanceTuning_Graph.fng", 0x4E05_E2DD, 0x00400C00),
    ("UI_PerformanceTuning_NOS.fng", 0xC131_55BB, 0x00400C00),
    ("UI_PerformanceTuning_Sliders.fng", 0x0DD5_6CC1, 0x00000C00),
    (
        "UI_PerformanceTuning_Drivetrain.fng",
        0x738F_E043,
        0x00400C00,
    ),
    ("UI_PerformanceTuning_Setting.fng", 0xE0BC_C869, 0x00000404),
    ("UI_PerformanceDyno_Chart.fng", 0xC20A_5CC2, 0x00000004),
    ("UI_PerformanceDyno_Results.fng", 0x1994_CBC2, 0x00000404),
    ("UI_ICEMAIN.fng", 0x9C70_215B, 0x00000405),
    ("UI_IcePartsOverlay.fng", 0xB587_FFA2, 0x00000409),
    ("UI_CustomNeonMain.fng", 0xF69E_6BB5, 0x00000405),
    ("UI_NeonPartsOverlay.fng", 0xC05A_C341, 0x00000409),
    ("UI_CustomHUDOverlay.fng", 0xED84_4D63, 0x00000409),
    ("UI_PostRaceResults.fng", 0x7E00_ABF8, 0x80010004),
    ("UI_PostRaceReward.fng", 0xBE15_96CB, 0x00000404),
    ("UI_SponsorPopup.fng", 0x3E30_E4AD, 0x00000400),
    ("UI_Sponsorship_new.fng", 0x4D92_7BD6, 0x00000400),
    ("UI_PostRace_TournResults.fng", 0x8F17_91CF, 0x80010004),
    ("UI_PostRace_TournStandings.fng", 0x53A5_E008, 0x00000004),
    ("UI_PostRaceStats.fng", 0xC1E9_FAD5, 0x00010400),
    ("UI_PostRace.fng", 0x59E6_C7E6, 0x00030404),
    ("UI_OL_ViewCar.fng", 0x5159_4430, 0x00000400),
    ("UI_OL_ViewTrack.fng", 0x8E04_F50F, 0x00000400),
    ("UI_OLCarLot.fng", 0x1EC5_C905, 0x00000405),
    ("UI_OLMAIN.fng", 0xB18C_16E5, 0x00004405),
    ("UI_OLFilters.fng", 0x4B2D_2359, 0x00004405),
    ("PC_OL_Lobby.fng", 0x18DB_914C, 0x00004401),
    ("PC_OL_GameRoom.fng", 0x5413_474B, 0x00004400),
    ("UI_OLRankings_Personal.fng", 0x841A_8160, 0x00004401),
    ("UI_OLRankings_Overall.fng", 0xF8F2_FB71, 0x00004405),
    ("UI_OLRankings_Monthly.fng", 0xDE96_23A7, 0x00004401),
    ("UI_OL_FriendDialogue.fng", 0x6113_45C1, 0x00000405),
    ("UI_OLX_Message.fng", 0xF8FF_59DC, 0x00000405),
    ("UI_OLRankings.fng", 0x24BA_27DD, 0x00004405),
    ("UI_OLX_FindResults.fng", 0xD238_9D2A, 0x00000405),
    ("UI_OLViewCareer.fng", 0x50A8_F20D, 0x00000400),
    ("UI_OLISPConnect.fng", 0x7C96_54D6, 0x00000405),
    ("UI_OLSelectPersona.fng", 0xC34D_F7F8, 0x00002405),
    ("UI_OLCreateUser.fng", 0x505E_A573, 0x00000401),
    ("UI_OLCreateUser_2.fng", 0x536F_24E4, 0x00000401),
    ("UI_OLAgeVerif.fng", 0x6857_A709, 0x00000405),
    ("UI_OLAgeTooYoung.fng", 0xA27C_C251, 0x00000405),
    ("UI_OLUseExisting.fng", 0x2B78_3218, 0x00000405),
    ("UI_OLForgotAccountName.fng", 0x40AB_CA3F, 0x00000405),
    ("UI_OLEALogin.fng", 0x8CCE_4DFF, 0x00000405),
    ("UI_DateEntry.fng", 0xCCAE_6AB5, 0x00000405),
    ("DiscErrorPC.fng", 0xA0BD_2FC8, 0x00000405),
    ("UI_ProfileManager.fng", 0x6F12_2951, 0x00000405),
    ("MC_List.fng", 0x136E_3C13, 0x00000001),
    ("MC_Main.fng", 0x801E_019C, 0x00000001),
];

/// `package`'s help mask (`0x50B790`, `0x551DE0`), by its FEng hash with its
/// `.fng`; 0 for a screen the factory does not make or gives none.
pub fn mask(package: &str) -> u32 {
    let named = package.as_bytes();
    let whole = named.len() >= 4 && named[named.len() - 4..].eq_ignore_ascii_case(b".fng");
    let hash = if whole {
        feng_hash(package)
    } else {
        feng_hash(&format!("{package}.fng"))
    };
    MASKS
        .iter()
        .find(|&&(_, each, _)| each == hash)
        .map_or(0, |&(_, _, mask)| mask)
}

/// `mask` in `session` (`0x850078`, `0x54E70C`): a LAN session's bar has no
/// EA Messenger (`0x4000`).
pub fn session_mask(mask: u32, session: u32) -> u32 {
    if session == 0x200 {
        mask & !0x4000
    } else {
        mask
    }
}

/// The in-game screens the Vita keeps its own prompts on, with no bar
/// (ours): the World Map, the status screen, the SMS mailbox and the
/// engage message, whose actions the PC reaches with the mouse and whose
/// masks name Back or Continue alone.
pub const KEEPS_PROMPTS: [&str; 4] = [
    "UI_InGame_WorldMap.fng",
    "UI_Status_Master.fng",
    "UI_SMS_Mailbox.fng",
    "UI_EngageMessageDialog.fng",
];

/// Whether `package` is one of [`KEEPS_PROMPTS`].
pub fn keeps_prompts(package: &str) -> bool {
    KEEPS_PROMPTS.iter().any(|name| {
        name.eq_ignore_ascii_case(package) || name[..name.len() - 4].eq_ignore_ascii_case(package)
    })
}

/// The dialogs, which the screen factory's table (`0x7F7DC8`) lists with no
/// constructor: the dialog helpers make them (`0x5542A0`, referenced only
/// at `0x55823F`) as the one dialog screen, whose constructor `0x5541C0`
/// closes an open bar (its gate `+0x6C` 0, `0x542990(0)`, message
/// `0x2BAC0CEE`) and remembers it (`+0x4C`), and whose destructor
/// `0x5511E0` opens it again. So no bar is drawn over a question (run 0294's
/// screenshot: Back and Continue over a Restart question's OK and Cancel).
pub const DIALOGS: [&str; 16] = [
    "GenericDialog.fng",
    "GenericDialog_LARGE.fng",
    "GenericDialog_MED.fng",
    "GenericDialog_SMALL.fng",
    "GenericDialog_Animate_LARGE.fng",
    "GenericDialog_Animate_MED.fng",
    "GenericDialog_Animate_SMALL.fng",
    "GenericDialog_ThreeButton.fng",
    "IG_GenericDialog_LARGE.fng",
    "IG_GenericDialog_MED.fng",
    "IG_GenericDialog_SMALL.fng",
    "HelpDialog_LARGE.fng",
    "HelpDialog_MED.fng",
    "HelpDialog_SMALL.fng",
    "GenericerDialog.fng",
    "UI_InGameDialog.fng",
];

/// The frame's mask while a dialog is up: the bar closed, whatever a
/// screen drawn under the dialog asked.
pub const CLOSED_BY_DIALOG: u32 = u32::MAX;

/// Whether `package` is one of [`DIALOGS`].
pub fn is_dialog(package: &str) -> bool {
    DIALOGS.iter().any(|name| {
        name.eq_ignore_ascii_case(package) || name[..name.len() - 4].eq_ignore_ascii_case(package)
    })
}

/// The screens whose own constructors close an open bar as the dialog's
/// does (its gate `+0x6C` 0, `0x542990(0)`, `0x2BAC0CEE`): a saved
/// cover's View (`0x553BE0`, `0x553C35..0x553C4F`; `cover_photo::view`).
pub const CLOSE_BAR: [&str; 1] = ["UI_MagazineView.fng"];

/// Whether `package` is one of [`CLOSE_BAR`].
pub fn closes_bar(package: &str) -> bool {
    CLOSE_BAR.iter().any(|name| {
        name.eq_ignore_ascii_case(package) || name[..name.len() - 4].eq_ignore_ascii_case(package)
    })
}

/// The frame's help mask after `package` is drawn over what `current`
/// holds: a dialog, or a screen that closes the bar itself
/// ([`closes_bar`]), closes it for the frame; another screen with a mask,
/// unless it keeps its own prompts, sets it.
pub fn frame_mask(current: u32, package: &str) -> u32 {
    if is_dialog(package) || closes_bar(package) || current == CLOSED_BY_DIALOG {
        return CLOSED_BY_DIALOG;
    }
    match mask(package) {
        0 => current,
        _ if keeps_prompts(package) => current,
        mask => mask,
    }
}

/// Where a shop's screen stands when its own code gives the bar more than
/// its factory mask ([`MASKS`]): each `0x54E6E0` call with a mask of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shop {
    /// The browser on a category's parts (`0x55EF75`).
    Parts,
    /// The browser on a layer's vinyls, the Graphics shop's (`0x55EF5F`).
    Vinyls,
    /// A layer whose vinyl's colours can change (`0x5535D0`).
    Repaint,
    /// A position's decals (`0x556919`).
    Decals,
    /// The paint screen on its swatches, not its areas (`0x55CE6D`): BACK is
    /// Cancel Changes.
    Swatches,
    /// The package screen's rows (`0x54FF90`): the individual parts, the
    /// first; a package; Return To Stock.
    ChooseParts,
    Package,
    ReturnToStock,
    /// The Car Specialties lists with a button of their own (`0x54FB70`):
    /// the purge's Test N2O Purge (`shop_purge`), the hoods and the doors.
    Purge,
    Hoods,
    Doors,
    /// Tuning's MAIN in the dyno (`0x557350` with `0x83A7A4` set): Continue
    /// alone, its BACK dead (`tuning_menu::back_refused`). The original's
    /// bar says Back again once a question over it has closed (`0x5647E0` on
    /// `0xB4623F67` gives the factory's mask), and it still does nothing;
    /// ours keeps to Continue.
    DynoMain,
}

impl Shop {
    /// The screen it is said over.
    fn screen(self) -> &'static str {
        match self {
            Shop::Parts | Shop::Vinyls => "UI_GenericParts_Browser.fng",
            Shop::Repaint => "UI_ChooseVinylLayer.fng",
            Shop::Decals => "UI_DecalsOverlay.fng",
            Shop::Swatches => "UI_Paint.fng",
            Shop::ChooseParts | Shop::Package | Shop::ReturnToStock => {
                "UI_ChoosePerformancePackage.fng"
            }
            Shop::Purge | Shop::Hoods | Shop::Doors => "UI_IcePartsOverlay.fng",
            Shop::DynoMain => "UI_PerformanceDyno_MAIN.fng",
        }
    }

    fn mask(self) -> u32 {
        match self {
            Shop::Parts | Shop::ChooseParts => 0x409,
            Shop::Vinyls => 0x411,
            Shop::Repaint => 0x405 | bit::DECAL_COLOUR,
            Shop::Decals => 0x421 | bit::DECAL_COLOUR,
            Shop::Swatches => 0x281,
            Shop::Package => 0x441,
            Shop::ReturnToStock => 0x405,
            Shop::Purge => 0x8_0409,
            Shop::Hoods => 0x10_0409,
            Shop::Doors => 0x20_0409,
            Shop::DynoMain => 0x4,
        }
    }
}

/// The frame's mask with `shop`'s own words over its screen's; `current` as
/// it is where another screen or a dialog holds the bar.
pub fn shop_mask(current: u32, shop: Shop) -> u32 {
    if current == mask(shop.screen()) {
        shop.mask()
    } else {
        current
    }
}

/// `0x52D330`: the language hash of a bit's label, tested in the original's
/// order. `world` is `0x89E7E6`, set once a world has loaded (`0x5269A0`, its
/// only write); `vinyl_layers` whether `UI_ChooseVinylLayer.fng` is open
/// (`0x52CF60`, `0x799C90`). A bit it does not name reads "Continue".
pub fn label(bits: u32, world: bool, vinyl_layers: bool) -> u32 {
    const ORDER: [(u32, u32); 26] = [
        (0x20, 0x5E0A_B884),        // Install Decal
        (0x2, 0x545C_5292),         // Logoff
        (0x1, 0x1C10_1778),         // Quit Game
        (0x10, 0x5F52_D4FD),        // Install Vinyl
        (0x8, 0x7EFF_16C2),         // Install Part
        (0x40, 0x9E06_7677),        // Install Package
        (0x80, 0x5EE1_C847),        // Install paint
        (0x100, 0xE24B_4BD5),       // Read Message
        (0x200_0000, 0xDAAC_95F9),  // Select Event
        (0x400_0000, 0x9DB5_4A80),  // Hide on World Map
        (0x800_0000, 0xC6B7_EB02),  // Show on World Map
        (0x1000_0000, 0x4351_2519), // Activate GPS
        (0x2000_0000, 0x1115_9F62), // Deactivate GPS
        (0x4000_0000, 0x80AF_4FC7), // Host LAN Server
        (0x200, 0x0181_27BD),       // Cancel Changes
        (0x400, 0x1C07_87E6),       // Back
        (0x4_0000, 0xEFDD_C126),    // Delete Tuned Car
        (bit::RESET, 0),            // by `world`
        (0x1000, 0x8D5A_BF58),      // Customize
        (0x2000, 0x4100_ADA8),      // Delete
        (0x4000, 0xD0EF_BEA3),      // EA Messenger
        (0x8_0000, 0xBA0E_1020),    // Test N2O Purge
        (0x10_0000, 0xEAA1_D5DF),   // Open/Close Hood
        (0x20_0000, 0x3E94_31DC),   // Open/Close Doors
        (0x100_0000, 0x8083_3FC2),  // Restart
        (0x40_0000, 0xCBBC_B1C5),   // Tip
    ];
    for (mask, hash) in ORDER {
        if bits & mask != 0 {
            return match mask {
                // Reset to default, Reset Keys To Default.
                bit::RESET if world => 0xAD89_EA7B,
                bit::RESET => 0xB7D0_D273,
                _ => hash,
            };
        }
    }
    if bits & bit::DECAL_COLOUR != 0 {
        // Repaint, Decal Color.
        return if vinyl_layers {
            0xF667_659C
        } else {
            0x889B_ACB6
        };
    }
    // Continue.
    0x9F1B_2C7A
}

/// The holds: the name's and the bank's (`0x79936C`, `0x799368`, handed to
/// `0x51DD90` by `0x537E60`), in ticks of 4000 a second (`0x784264`),
/// rounded by +0.5 and truncated (`0x784260`, `_ftol2`): 3000 and 20000.
pub const NAME_HOLD_S: f32 = 0.75;
pub const CASH_HOLD_S: f32 = 5.0;
pub const TICKS_PER_S: f32 = 4000.0;

fn hold_ticks(seconds: f32) -> u32 {
    (seconds * TICKS_PER_S + 0.5) as u32
}

/// Which of the two the box shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Name,
    Cash,
}

/// The box `ms_since_open` ms after the alternation began (`0x51DD90`: the
/// name faded in and the bank out): which is shown, its script (`Fade_In`;
/// the other runs `Fade_Out` as long) and how far into it. Each tick
/// (`0x537F50`, the screens' tick message `0xC98356BA`, `0x55B5C0`) counts
/// the hold down (`0x577310`); at 0 the shown one fades out, the other in,
/// and the other's hold starts.
pub fn bottom_line(ms_since_open: f32) -> (Shown, u32, f32) {
    let name = hold_ticks(NAME_HOLD_S);
    let cash = hold_ticks(CASH_HOLD_S);
    let ticks = (ms_since_open.max(0.0) as f64 * f64::from(TICKS_PER_S) / 1000.0) as u64;
    let into = ticks % u64::from(name + cash);
    let ms = |ticks: u64| (ticks as f64 * 1000.0 / f64::from(TICKS_PER_S)) as f32;
    if into < u64::from(name) {
        (Shown::Name, script::FADE_IN, ms(into))
    } else {
        (Shown::Cash, script::FADE_IN, ms(into - u64::from(name)))
    }
}

/// The help bar's own state (the object `0x8384D8`), as its constructor and
/// the screens' masks leave it: one bar for the whole front end, so what one
/// screen leaves the next keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HelpBar {
    /// `+0x64`: the mask of the screen it serves.
    pub mask: u32,
    /// When the mask was given, ms: the buttons' layout runs from there.
    pub opened: f32,
    /// Each button's bit (`+0x1C`) when in use (`+0x18`), `button1` first;
    /// a button not in use has its label and icon hidden.
    pub buttons: [Option<u32>; BUTTONS],
    /// `RealGroup` shown. The constructor hides it (`0x542990(0)`), an
    /// in-game layout too (`0x5428B0`), `0x54E6E0`'s tail shows it.
    pub real_group: bool,
    /// The name and bank objects held for the alternation (`+0x34`,
    /// `+0x38`, `0x51DD90`): a career's.
    pub held: bool,
    /// Bit 2 hid them (`0x54E7D1`).
    pub box_hidden: bool,
    /// The alternation (`+0x3C` not 0): since when, ms, the name first.
    pub since: Option<f32>,
    /// It began at `0x54E6E0`'s tail (`0x54EAAA`), which fades the name in
    /// but leaves the bank as it was, faded out: its `Fade_Out` held at its
    /// end through the first name.
    pub bank_out: bool,
}

/// What the bar prints and the labels read by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context<'a> {
    /// The profile name (`0x83A9E0`).
    pub name: &'a str,
    /// The bank (`0x861E74`).
    pub bank: u32,
    /// A world has loaded (`0x89E7E6`): [`label`].
    pub world: bool,
    /// `UI_ChooseVinylLayer.fng` open: [`label`].
    pub vinyl_layers: bool,
}

impl HelpBar {
    /// The constructor (`0x551F80`): every button and `RealGroup` hidden
    /// (`0x542990(0)`); in a career session (`0x850078 == 1`) the
    /// alternation begun (`0x537E60`).
    pub fn made(career: bool, now_ms: f32) -> Self {
        let mut bar = HelpBar::default();
        if career {
            bar.alternate(now_ms);
        }
        bar
    }

    /// `0x537E60` -> `0x51DD90`: unless it already runs, the name and the
    /// bank held, the name faded in and the bank out, the name's hold begun.
    fn alternate(&mut self, now_ms: f32) {
        if self.since.is_none() {
            self.held = true;
            self.since = Some(now_ms);
            self.bank_out = false;
        }
    }

    /// `0x54E6E0`, a screen's mask (the base screen's constructor
    /// `0x551DE0` gives it when not 0):
    /// 1. the buttons cleared (`0x54E792`);
    /// 2. with bit 2 the box hidden and the shown one faded out, the
    ///    alternation stopped; else with bit 1 `OL_ICON_GROUP` hidden and,
    ///    in a career, the alternation begun (`0x537E60`);
    /// 3. each set bit, lowest first, but the unlabelled four, the next
    ///    button (`0x54E870..0x54E958`), to the sixth;
    /// 4. with `mask & 0x18000 == 0`, `RealGroup` shown and, without bit 2,
    ///    the box, its alternation begun again if it had stopped
    ///    (`0x54E95E..0x54EB29`).
    pub fn open(&mut self, mask: u32, career: bool, now_ms: f32) {
        self.mask = mask;
        self.opened = now_ms;
        self.buttons = [None; BUTTONS];
        if mask & (bit::QUIT | bit::LOGOFF) != 0 {
            if mask & bit::LOGOFF != 0 {
                self.box_hidden = true;
                self.since = None;
            } else if career {
                self.alternate(now_ms);
            }
        }
        let mut next = 0;
        for k in 0..32 {
            let each = 1u32 << k;
            if next == BUTTONS {
                break;
            }
            if mask & each == 0 || bit::UNLABELLED.contains(&each) {
                continue;
            }
            self.buttons[next] = Some(each);
            next += 1;
            // `0x5428B0`'s in-game layouts hide the box's group.
            if mask & bit::PAUSE != 0 {
                self.real_group = false;
            }
        }
        if mask & (bit::IN_GAME | bit::PAUSE) == 0 {
            self.real_group = true;
            if mask & bit::LOGOFF == 0 {
                self.box_hidden = false;
                if self.held && self.since.is_none() {
                    self.since = Some(now_ms);
                    self.bank_out = true;
                }
            }
        }
    }

    /// The script `0x5428B0` runs on a button's label and icon for `mask`.
    pub fn layout(mask: u32) -> u32 {
        if mask & bit::PAUSE == 0 {
            SCRIPT_INIT
        } else if mask & bit::IN_GAME != 0 {
            script::IN_GAME
        } else if mask & bit::EVENT_RESULTS != 0 {
            script::EVENT_RESULTS
        } else if mask & bit::PAUSE_MAIN != 0 {
            script::PAUSE_MENU_MAIN
        } else {
            script::PAUSE_OPTIONS
        }
    }

    /// The bar at `now_ms` as `UI_PC_Help_Bar.fng`'s changes:
    /// - `PLAYER_NAME` printed `%s` of the name (`0x537B80`, every
    ///   `0x54E6E0`);
    /// - each button in use its label ([`label`], `0x50C900`) and its
    ///   layout over label and icon, both shown (`0x50CA50`); the rest
    ///   hidden;
    /// - `RealGroup` shown or hidden;
    /// - with bit 1, `OL_ICON_GROUP`'s `Hide`;
    /// - in a career, the box hidden by bit 2 or alternating
    ///   ([`bottom_line`]), the bank printed `%$d` (`0x537BE0`); outside
    ///   one, the name alone (the bank at its rest, hidden).
    pub fn changes(
        &self,
        package: &Package,
        now_ms: f32,
        context: &Context,
        strings: &Strings,
    ) -> Changes {
        let mut changes = Changes::default();
        let find = |name: &str| package.named(name).first().map(|&at| &package.objects[at]);
        let held_at = |name: &str, id: u32, ms: f32| {
            let length = find(name)
                .and_then(|object| object.script(id))
                .map_or(0.0, |script| script.length as f32);
            (id, ms.clamp(0.0, length))
        };
        changes.object(object::PLAYER_NAME).text =
            Some(printed(find(object::PLAYER_NAME), context.name));
        let layout = Self::layout(self.mask);
        let since_open = now_ms - self.opened;
        for (k, button) in self.buttons.iter().enumerate() {
            let label_name = format!("BUTTON{}", k + 1);
            let icon_name = format!("ICON_{}", k + 1);
            match button {
                Some(each) => {
                    let text = strings
                        .get(label(*each, context.world, context.vinyl_layers))
                        .unwrap_or("")
                        .to_string();
                    let script = held_at(&label_name, layout, since_open);
                    let change = changes.object(&label_name);
                    change.hidden = Some(false);
                    change.text = Some(text);
                    change.script = Some(script);
                    let script = held_at(&icon_name, layout, since_open);
                    let change = changes.object(&icon_name);
                    change.hidden = Some(false);
                    change.script = Some(script);
                }
                None => {
                    changes.object(&label_name).hidden = Some(true);
                    changes.object(&icon_name).hidden = Some(true);
                }
            }
        }
        changes.object(object::REAL_GROUP).hidden = Some(!self.real_group);
        if self.mask & (bit::QUIT | bit::LOGOFF) == bit::QUIT {
            changes.object(object::OL_ICON_GROUP).script =
                Some(held_at(object::OL_ICON_GROUP, script::HIDE, since_open));
        }
        if self.held {
            if self.box_hidden {
                changes.object(object::PLAYER_NAME).hidden = Some(true);
                changes.object(object::PLAYER_CASH).hidden = Some(true);
            } else {
                changes.object(object::PLAYER_NAME).hidden = Some(false);
                let cash = changes.object(object::PLAYER_CASH);
                cash.hidden = Some(false);
                cash.text = Some(printed(find(object::PLAYER_CASH), &money(context.bank)));
            }
            if let Some(since) = self.since {
                let ms = now_ms - since;
                let (shown, fade_in, into) = bottom_line(ms);
                let (on, off) = match shown {
                    Shown::Name => (object::PLAYER_NAME, object::PLAYER_CASH),
                    Shown::Cash => (object::PLAYER_CASH, object::PLAYER_NAME),
                };
                // Before the first switch a restart's bank stays as it was:
                // its fade out long done.
                let first_name = shown == Shown::Name
                    && ms < hold_ticks(NAME_HOLD_S) as f32 * 1000.0 / TICKS_PER_S;
                let out_ms = if first_name && self.bank_out {
                    f32::INFINITY
                } else {
                    into
                };
                changes.object(on).script = Some(held_at(on, fade_in, into));
                changes.object(off).script = Some(held_at(off, script::FADE_OUT, out_ms));
            }
        }
        changes
    }
}

/// What a press on a button does (`0x55DE00`, the PC's mouse over its
/// icon; the Vita's front touch, `fe_touch`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Bit 1: the Quit Game question (`0x558790` with `0x1C101778`).
    Quit,
    /// Bit 2: the Logoff question (online).
    Logoff,
    /// A pad message to the screen (`0x52D170`), `fe_touch::message`.
    Message(u32),
}

/// `0x55DE00` and `0x52D170`: what pressing the button for `bit` does on
/// a screen whose mask is `mask`. `0x52D170` asks two things of the screens
/// open: Cancel Changes is `PAD_BUTTON1` on `UI_ChoosePaintCategory.fng`,
/// else `PAD_BACK`; Reset is `PAD_BUTTON1` under
/// `UI_PerformanceTuning_Master.fng`, else `PAD_BUTTON0`. The paint
/// categories' mask has Back beside bit `0x200` and the swatches'
/// ([`Shop::Swatches`]) none, and of the masks with [`bit::RESET`] only the
/// controller page's carries Quit Game, so both are read off `mask`
/// (`the_presses_follow_the_screens`).
pub fn press(bit: u32, mask: u32) -> Option<Press> {
    use crate::fe_touch::message;
    let to = |hash| Some(Press::Message(hash));
    match bit {
        bit::QUIT => Some(Press::Quit),
        bit::LOGOFF => Some(Press::Logoff),
        0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x80 | 0x200_0000 | 0x400_0000 | 0x800_0000 => {
            to(message::PAD_ACCEPT)
        }
        0x100 => to(message::ACCEPT),
        0x200 if mask & bit::BACK != 0 => to(message::PAD_BUTTON1),
        0x200 => to(message::PAD_BACK),
        bit::BACK => to(message::PAD_BACK),
        bit::RESET if mask & bit::QUIT == 0 => to(message::PAD_BUTTON1),
        bit::RESET => to(message::PAD_BUTTON0),
        0x40_0000 => to(message::PAD_BUTTON4),
        0x8_0000 | 0x10_0000 | 0x20_0000 => to(message::PARTS_BUTTON),
        0x1000
        | 0x2000
        | 0x4000
        | 0x4_0000
        | bit::DECAL_COLOUR
        | 0x100_0000
        | 0x1000_0000
        | 0x2000_0000
        | 0x4000_0000 => to(message::PAD_BUTTON1),
        _ => None,
    }
}

impl HelpBar {
    /// Each button in use, first to sixth, with its icon's rect as `quads`
    /// drew it: `0x55DE00` tests the entry's `+0x14`, the image `icon_%d`
    /// the constructor `0x551F80` finds beside `button%d`, and takes the
    /// first under the press. A button whose icon drew nothing is left out.
    pub fn targets(&self, package: &Package, quads: &[crate::feng::Quad]) -> Vec<([f32; 4], u32)> {
        self.buttons
            .iter()
            .enumerate()
            .filter_map(|(k, button)| {
                let bit = (*button)?;
                let icon = *package.named(&format!("ICON_{}", k + 1)).first()?;
                Some((crate::fe_touch::object_rect(quads, icon)?, bit))
            })
            .collect()
    }
}

/// The bar as a screen with `mask` leaves it, opened at 0 on a bar made
/// in the same session (`career`), `ms` later: [`HelpBar::made`], then
/// [`HelpBar::open`], then [`HelpBar::changes`]. A screen reached from
/// another keeps what that one left (a `RealGroup` shown, the alternation's
/// phase), which [`HelpBar`] carries.
pub fn changes(
    package: &Package,
    mask: u32,
    career: bool,
    context: &Context,
    ms: f32,
    strings: &Strings,
) -> Changes {
    let mut bar = HelpBar::made(career, 0.0);
    bar.open(mask, career, 0.0);
    bar.changes(package, ms, context, strings)
}

#[cfg(test)]
mod dialog_tests {
    use super::*;

    /// A question over the post-race menu closes the bar for the frame; a
    /// screen drawn after it does not open it again; without one, the
    /// menu's mask stands.
    #[test]
    fn a_dialog_closes_the_bar() {
        let menu = mask("UI_PostRace.fng");
        assert_eq!(menu, 0x0003_0404);
        assert_eq!(frame_mask(0, "UI_PostRace.fng"), menu);
        assert_eq!(frame_mask(menu, "UI_InGameDialog.fng"), CLOSED_BY_DIALOG);
        assert_eq!(
            frame_mask(CLOSED_BY_DIALOG, "UI_PostRace"),
            CLOSED_BY_DIALOG
        );
        assert_eq!(frame_mask(0, "GenericDialog_SMALL"), CLOSED_BY_DIALOG);
        assert_eq!(frame_mask(menu, "UI_SMS_Mailbox.fng"), menu);
        assert!(!is_dialog("UI_EngageMessageDialog.fng"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feng::rest_check::{fonts_and_strings, package};

    /// Every row's hash is its name's, and the plan's pins hold: Race Stats
    /// `0x10400` (Back, and the in-game layout), the main menu 5 (Quit Game
    /// and Continue, N90's `0x4DF2E7..0x4DF300`).
    /// `0x52D170`'s answers, and the two screens it asks about read off
    /// the masks: bit `0x200` on the paint categories alone, and Quit Game
    /// on the controller page alone of those with Reset.
    #[test]
    fn the_presses_follow_the_screens() {
        use crate::fe_touch::message;
        for &(name, _, each) in MASKS {
            if each & 0x200 != 0 {
                assert_eq!(name, "UI_ChoosePaintCategory.fng");
            }
            if each & bit::RESET != 0 {
                assert_eq!(
                    each & bit::QUIT != 0,
                    name == "UI_Options_PC_Controller.fng",
                    "{name}"
                );
            }
        }
        let paint = mask("UI_ChoosePaintCategory.fng");
        assert_eq!(
            press(0x200, paint),
            Some(Press::Message(message::PAD_BUTTON1))
        );
        assert_eq!(
            press(bit::BACK, paint),
            Some(Press::Message(message::PAD_BACK))
        );
        assert_eq!(
            press(0x200, Shop::Swatches.mask()),
            Some(Press::Message(message::PAD_BACK))
        );
        let main = mask("UI_Main.fng");
        assert_eq!(press(bit::QUIT, main), Some(Press::Quit));
        assert_eq!(press(0x4, main), Some(Press::Message(message::PAD_ACCEPT)));
        let sliders = mask("UI_PerformanceTuning_Sliders.fng");
        assert_eq!(
            press(bit::RESET, sliders),
            Some(Press::Message(message::PAD_BUTTON1))
        );
        let controller = mask("UI_Options_PC_Controller.fng");
        assert_eq!(
            press(bit::RESET, controller),
            Some(Press::Message(message::PAD_BUTTON0))
        );
        assert_eq!(press(0x100, 0), Some(Press::Message(message::ACCEPT)));
        assert_eq!(
            press(0x10_0000, 0),
            Some(Press::Message(message::PARTS_BUTTON))
        );
        assert_eq!(press(0x1000, 0), Some(Press::Message(message::PAD_BUTTON1)));
        assert_eq!(
            press(0x40_0000, 0),
            Some(Press::Message(message::PAD_BUTTON4))
        );
        // The unlabelled bits take no button.
        for each in bit::UNLABELLED {
            assert_eq!(press(each, 0), None);
        }
    }

    /// A shop's own words over its screen's, and what each press does there.
    #[test]
    fn a_shop_s_list_names_its_own_buttons() {
        use crate::fe_touch::message;
        let Some((_, strings)) = fonts_and_strings() else {
            return;
        };
        let words = |shop: Shop| {
            let base = mask(shop.screen());
            assert_ne!(base, 0, "{shop:?}");
            let mask = shop_mask(base, shop);
            let mut bar = HelpBar::made(false, 0.0);
            bar.open(mask, false, 0.0);
            bar.buttons
                .iter()
                .flatten()
                .map(|&each| {
                    assert!(press(each, mask).is_some(), "{shop:?} {each:#x}");
                    let layers = shop.screen() == "UI_ChooseVinylLayer.fng";
                    strings.get(label(each, true, layers)).unwrap()
                })
                .collect::<Vec<_>>()
        };
        let part = ["Quit Game", "Install Part", "Back"];
        assert_eq!(words(Shop::Parts), part);
        assert_eq!(words(Shop::ChooseParts), part);
        assert_eq!(words(Shop::Vinyls), ["Quit Game", "Install Vinyl", "Back"]);
        assert_eq!(
            words(Shop::Package),
            ["Quit Game", "Install Package", "Back"]
        );
        assert_eq!(
            words(Shop::ReturnToStock),
            ["Quit Game", "Continue", "Back"]
        );
        assert_eq!(
            words(Shop::Repaint),
            ["Quit Game", "Continue", "Back", "Repaint"]
        );
        assert_eq!(
            words(Shop::Decals),
            ["Quit Game", "Install Decal", "Back", "Decal Color"]
        );
        assert_eq!(
            words(Shop::Swatches),
            ["Quit Game", "Install paint", "Cancel Changes"]
        );
        for (shop, own, bit) in [
            (Shop::Purge, "Test N2O Purge", 0x8_0000),
            (Shop::Hoods, "Open/Close Hood", 0x10_0000),
            (Shop::Doors, "Open/Close Doors", 0x20_0000),
        ] {
            let shown = words(shop);
            assert_eq!(shown[..3], part, "{shop:?}");
            assert_eq!(shown[3..], [own]);
            assert_eq!(
                press(bit, shop.mask()),
                Some(Press::Message(message::PARTS_BUTTON))
            );
        }
        // Tuning's MAIN: Continue alone in the dyno, Back on a test track.
        let main = "UI_PerformanceDyno_MAIN.fng";
        assert_eq!(words(Shop::DynoMain), ["Continue"]);
        assert_eq!(mask(main), 0x404);
        // A question over it, or another screen, keeps the bar.
        assert_eq!(shop_mask(CLOSED_BY_DIALOG, Shop::Decals), CLOSED_BY_DIALOG);
        let main = mask("UI_Main.fng");
        assert_eq!(shop_mask(main, Shop::Decals), main);
    }

    /// The main menu's bar, drawn: Quit Game and Continue at their icons,
    /// in the order the buttons stand.
    #[test]
    fn the_targets_are_the_icons_drawn() {
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let Some(bar_package) = package(BUNDLE, PACKAGE) else {
            return;
        };
        let mut bar = HelpBar::made(false, 0.0);
        bar.open(mask("UI_Main.fng"), false, 0.0);
        let context = Context {
            name: "Driver",
            ..Context::default()
        };
        let changes = bar.changes(&bar_package, 1000.0, &context, &strings);
        let quads = crate::feng::quads(&bar_package, &changes, &fonts, &strings);
        let targets = bar.targets(&bar_package, &quads);
        assert_eq!(
            targets.iter().map(|&(_, bit)| bit).collect::<Vec<_>>(),
            vec![bit::QUIT, 0x4]
        );
        for (rect, _) in &targets {
            // On the canvas, in its bottom part, with some size.
            assert!(rect[0] >= 0.0 && rect[2] <= 640.0, "{rect:?}");
            assert!(rect[1] > 300.0 && rect[3] <= 480.0, "{rect:?}");
            assert!(
                rect[2] - rect[0] > 4.0 && rect[3] - rect[1] > 4.0,
                "{rect:?}"
            );
        }
        let centre = |rect: [f32; 4]| [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
        assert_eq!(
            crate::fe_touch::hit(&targets, centre(targets[1].0)),
            Some(0x4)
        );
        assert_eq!(crate::fe_touch::hit(&targets, [320.0, 10.0]), None);
    }

    #[test]
    fn the_masks_are_the_factorys() {
        for &(name, hash, mask) in MASKS {
            assert_eq!(feng_hash(name), hash, "{name}");
            assert_ne!(mask, 0, "{name}");
        }
        assert_eq!(mask("UI_PostRaceStats.fng"), 0x1_0400);
        assert_eq!(mask("UI_PostRaceStats"), 0x1_0400);
        assert_eq!(mask("UI_Main.fng"), 5);
        assert_eq!(mask("UI_PC_Help_Bar.fng"), 0);
        assert_eq!(mask("HUD_SingleRace.fng"), 0);
        // Listed twice; the factory takes the first.
        assert_eq!(mask("UI_EngageMessageDialog.fng"), 0x1_8404);
        assert_eq!(MASKS.len(), 99);
    }

    /// N90's two pins, and every bit that takes a button reads a string of
    /// the English file.
    #[test]
    fn the_labels_resolve() {
        assert_eq!(label(1, false, false), 0x1C10_1778);
        assert_eq!(label(4, false, false), 0x9F1B_2C7A);
        let Some((_, strings)) = fonts_and_strings() else {
            return;
        };
        let text = |bits: u32, world: bool, vinyl: bool| {
            strings
                .get(label(bits, world, vinyl))
                .unwrap_or("?")
                .to_string()
        };
        assert_eq!(text(1, false, false), "Quit Game");
        assert_eq!(text(4, false, false), "Continue");
        assert_eq!(text(bit::BACK, false, false), "Back");
        assert_eq!(text(bit::RESET, false, false), "Reset Keys To Default");
        assert_eq!(text(bit::RESET, true, false), "Reset to default");
        assert_eq!(text(bit::DECAL_COLOUR, false, false), "Decal Color");
        assert_eq!(text(bit::DECAL_COLOUR, false, true), "Repaint");
        for k in 0..32 {
            let each = 1u32 << k;
            if bit::UNLABELLED.contains(&each) {
                continue;
            }
            for world in [false, true] {
                assert!(
                    strings.get(label(each, world, false)).is_some(),
                    "bit {each:#X}"
                );
            }
        }
    }

    /// The name 0.75 s, then the bank 5 s, then the name again.
    #[test]
    fn the_box_alternates_the_name_and_the_bank() {
        assert_eq!(hold_ticks(NAME_HOLD_S), 3000);
        assert_eq!(hold_ticks(CASH_HOLD_S), 20_000);
        assert_eq!(feng_hash("Fade_In"), script::FADE_IN);
        assert_eq!(feng_hash("Fade_Out"), script::FADE_OUT);
        assert_eq!(feng_hash("Hide"), script::HIDE);
        assert_eq!(feng_hash("In_Game"), script::IN_GAME);
        assert_eq!(feng_hash("Event_Results"), script::EVENT_RESULTS);
        assert_eq!(feng_hash("Pause_Menu_Main"), script::PAUSE_MENU_MAIN);
        assert_eq!(feng_hash("Pause_Options"), script::PAUSE_OPTIONS);
        let phase = |ms: f32| {
            let (shown, script, into) = bottom_line(ms);
            assert_eq!(script, script::FADE_IN);
            (shown, into)
        };
        assert_eq!(phase(0.0), (Shown::Name, 0.0));
        assert_eq!(phase(749.0), (Shown::Name, 749.0));
        assert_eq!(phase(750.0), (Shown::Cash, 0.0));
        assert_eq!(phase(5749.0), (Shown::Cash, 4999.0));
        assert_eq!(phase(5750.0), (Shown::Name, 0.0));
        assert_eq!(phase(6500.0), (Shown::Cash, 0.0));
    }

    /// A pause mask lays its buttons out in game and hides the box; a front
    /// end one restarts their `Init` and shows it; the box's alternation
    /// begins once and runs on across screens; Logoff hides it and the next
    /// front-end mask begins it again with the bank left faded out.
    #[test]
    fn the_masks_lay_the_bar_out() {
        let mut bar = HelpBar::made(false, 0.0);
        assert!(!bar.real_group && bar.since.is_none());
        bar.open(mask("UI_PostRaceStats.fng"), false, 0.0);
        assert_eq!(bar.buttons, [Some(bit::BACK), None, None, None, None, None]);
        assert!(!bar.real_group);
        assert_eq!(HelpBar::layout(bar.mask), script::PAUSE_OPTIONS);
        assert_eq!(HelpBar::layout(0x3_0404), script::PAUSE_MENU_MAIN);
        assert_eq!(HelpBar::layout(0x8001_0004), script::EVENT_RESULTS);
        assert_eq!(HelpBar::layout(0x1_8400), script::IN_GAME);
        bar.open(mask("UI_Main.fng"), false, 0.0);
        assert_eq!(bar.buttons[..3], [Some(bit::QUIT), Some(4), None]);
        assert!(bar.real_group && !bar.held);
        assert_eq!(HelpBar::layout(bar.mask), SCRIPT_INIT);
        // The world map from the crib keeps the box the crib showed.
        let mut career = HelpBar::made(true, 100.0);
        assert_eq!(career.since, Some(100.0));
        career.open(mask("UI_CareerCrib.fng"), true, 500.0);
        assert_eq!(career.since, Some(100.0));
        assert!(career.real_group);
        career.open(mask("UI_CareerWorldMap.fng"), true, 900.0);
        assert!(career.real_group);
        assert_eq!(career.since, Some(100.0));
        career.open(bit::LOGOFF | bit::BACK, true, 1000.0);
        assert!(career.box_hidden && career.since.is_none());
        career.open(bit::BACK, true, 2000.0);
        assert!(!career.box_hidden);
        assert_eq!(career.since, Some(2000.0));
        assert!(career.bank_out);
        // Seven labelled bits, six buttons.
        bar.open(0x7F, false, 0.0);
        assert_eq!(bar.buttons[5], Some(0x20));
    }

    fn drawn(quads: &[crate::feng::Quad], package: &Package, name: &str) -> usize {
        let objects = package.named(name);
        quads
            .iter()
            .filter(|quad| objects.contains(&quad.object))
            .count()
    }

    /// The bar over Race Stats draws its one button, Back, laid out in game,
    /// and nothing of the placeholders' "WWWWWWWWWWWWW" or the box; over the
    /// main menu outside a career, Quit Game and Continue and the box with
    /// the name alone; in a career, the name and then the bank.
    #[test]
    fn the_bar_draws_the_masks_labels_and_the_box() {
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let Some(package) = package(BUNDLE, PACKAGE) else {
            return;
        };
        let context = Context {
            name: "Player",
            bank: 30_349,
            ..Context::default()
        };
        let placeholder = |changes: &Changes, quads: &[crate::feng::Quad]| {
            (1..=BUTTONS).any(|k| {
                let name = format!("BUTTON{k}");
                drawn(quads, &package, &name) > 0
                    && changes
                        .by_hash
                        .get(&feng_hash(&name))
                        .and_then(|change| change.text.as_deref())
                        .is_none_or(|text| text.starts_with("WWW"))
            })
        };
        // At rest every button draws its placeholder.
        let rest = crate::feng::quads(&package, &Changes::default(), &fonts, &strings);
        assert!(drawn(&rest, &package, "BUTTON1") > 0);
        assert!(placeholder(&Changes::default(), &rest));

        let stats = changes(
            &package,
            mask("UI_PostRaceStats.fng"),
            false,
            &context,
            0.0,
            &strings,
        );
        let quads = crate::feng::quads(&package, &stats, &fonts, &strings);
        assert!(!placeholder(&stats, &quads));
        assert_eq!(
            stats.by_hash[&feng_hash("BUTTON1")].text.as_deref(),
            Some("Back")
        );
        assert_eq!(drawn(&quads, &package, "BUTTON1"), 4);
        assert!(drawn(&quads, &package, "ICON_1") > 0);
        for k in 2..=BUTTONS {
            assert_eq!(drawn(&quads, &package, &format!("BUTTON{k}")), 0);
            assert_eq!(drawn(&quads, &package, &format!("ICON_{k}")), 0);
        }
        assert_eq!(drawn(&quads, &package, object::PLAYER_NAME), 0);
        assert_eq!(drawn(&quads, &package, object::PLAYER_CASH), 0);

        let main = changes(
            &package,
            mask("UI_Main.fng"),
            false,
            &context,
            0.0,
            &strings,
        );
        let quads = crate::feng::quads(&package, &main, &fonts, &strings);
        assert!(!placeholder(&main, &quads));
        assert_eq!(
            main.by_hash[&feng_hash("BUTTON1")].text.as_deref(),
            Some("Quit Game")
        );
        assert_eq!(
            main.by_hash[&feng_hash("BUTTON2")].text.as_deref(),
            Some("Continue")
        );
        assert_eq!(drawn(&quads, &package, "BUTTON3"), 0);
        assert_eq!(drawn(&quads, &package, object::PLAYER_NAME), 6);
        assert_eq!(drawn(&quads, &package, object::PLAYER_CASH), 0);

        // In a career: the name fading in, then the bank.
        let at = |ms: f32| {
            let changes = changes(&package, mask("UI_Paint.fng"), true, &context, ms, &strings);
            let quads = crate::feng::quads(&package, &changes, &fonts, &strings);
            let visible = |name: &str| {
                let objects = package.named(name);
                quads
                    .iter()
                    .filter(|quad| objects.contains(&quad.object))
                    .filter(|quad| quad.colours.iter().any(|colour| colour[3] > 0))
                    .count()
            };
            (
                visible(object::PLAYER_NAME),
                visible(object::PLAYER_CASH),
                changes.by_hash[&feng_hash(object::PLAYER_CASH)]
                    .text
                    .clone(),
            )
        };
        let (name, cash, text) = at(700.0);
        assert_eq!((name, cash), (6, 0));
        assert_eq!(text.as_deref(), Some("30,349"));
        assert_eq!(at(750.0 + 400.0).0..at(750.0 + 400.0).1, 0..6);
        assert_eq!(at(5750.0 + 400.0).0, 6);
    }

    /// Group 31: under the bar a screen's flag-`0x40` objects draw nothing
    /// unless kept, and the kept filter prompts are objects of the car lots
    /// and the vinyl layers.
    #[test]
    fn the_bar_hides_the_screens_prompts() {
        use crate::feng::{quads_with, FLAG_PROMPT, PROMPTS_KEPT};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let mut kept_seen = std::collections::HashSet::new();
        for name in [
            "UI_CareerCrib.fng",
            "UI_CareerCarSelect.fng",
            "UI_ChooseVinylLayer.fng",
            "UI_QRCarSelect.fng",
            "UI_Rims_Browser.fng",
            "UI_ICEMAIN.fng",
            "UI_Main.fng",
        ] {
            let Some(package) = package("FRONTEND/FrontB.lzc", name) else {
                return;
            };
            assert_ne!(mask(name), 0, "{name}");
            let quads = quads_with(&package, &Changes::default(), &fonts, &strings, true);
            let flagged = |mut at: usize| loop {
                let object = &package.objects[at];
                if object.flags & FLAG_PROMPT != 0 && !PROMPTS_KEPT.contains(&object.hash) {
                    return true;
                }
                match package
                    .objects
                    .iter()
                    .position(|o| o.children.contains(&at))
                {
                    Some(parent) => at = parent,
                    None => return false,
                }
            };
            assert!(
                quads.iter().all(|quad| !flagged(quad.object)),
                "{name}: a prompt drawn"
            );
            let plain = crate::feng::quads(&package, &Changes::default(), &fonts, &strings);
            assert!(plain.len() > quads.len(), "{name}: nothing hidden");
            for object in &package.objects {
                if PROMPTS_KEPT.contains(&object.hash) && object.flags & FLAG_PROMPT != 0 {
                    kept_seen.insert(object.hash);
                }
            }
        }
        assert!(kept_seen.len() >= 5, "{kept_seen:X?}");
        assert!(keeps_prompts("UI_InGame_WorldMap.fng"));
        assert!(keeps_prompts("UI_SMS_Mailbox"));
        assert!(!keeps_prompts("UI_CareerCrib.fng"));
    }
}
