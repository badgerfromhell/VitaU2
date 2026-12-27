//! What the port's pages are to the sound manager: a front end's scene
//! behind it (a shop, the car lot, the crib), or a screen over the held
//! world (`music_runtime::Overlay`). `music_runtime` plays the one's songs
//! and holds the others'; the career's line (`career_speech`) holds under
//! the pause menu alone.

use crate::music_map::FeShop;
use crate::music_runtime::{FeScene, Overlay};
use crate::pause_menu::Page;
use crate::shops::Shop;

/// The original's pause mode for what the port has up over the world: a
/// pause page by its page, the race prompt being the engage dialog's
/// (`UI_EngageRaceDialog`, 0x11), then the status screen and the SMS. The
/// shop's and a shoot's engage dialogs are not pause pages here and play on
/// as theirs.
pub fn overlay(page: Option<Page>, status: bool, sms: bool) -> Option<Overlay> {
    if let Some(page) = page {
        Some(match page {
            Page::RacePrompt => Overlay::Engage,
            Page::WorldMap => Overlay::WorldMap,
            _ => Overlay::PauseMenu,
        })
    } else if status {
        Some(Overlay::Status)
    } else if sms {
        Some(Overlay::Sms)
    } else {
        None
    }
}

/// The front end behind a page, by the shop engaged and not by the page
/// (`0x46B330`): the scene its record names and which of the shops it tells
/// apart. `shop` is the shop whose door was taken, none in the world; out of
/// the `career` (the main menu's Customize) a front end has no scene. A
/// shop's page with no shop behind it (ours: opened from the pause menu)
/// stands in its own kind's.
pub fn front_end(page: Page, shop: Option<&Shop>, career: bool) -> Option<(FeScene, FeShop)> {
    let Some(shop) = shop else {
        return by_page(page).map(|scene| (scene, FeShop::Other));
    };
    if !career {
        return Some((FeScene::None, FeShop::Other));
    }
    let which = match shop.name.as_str() {
        "CC_MEGALOW" => FeShop::Megalow,
        "SH_BODYSHOP" | "SH_BODYSHOP_01" => FeShop::BodyShop,
        _ => FeShop::Other,
    };
    Some((FeScene::of_file(&shop.scene), which))
}

/// A shop's page's own scene.
fn by_page(page: Page) -> Option<FeScene> {
    Some(match page {
        Page::CarSelect => FeScene::CarLot,
        Page::Garage | Page::Crib => FeScene::Crib,
        Page::GraphicsShop
        | Page::PaintAreas
        | Page::Paint
        | Page::VinylLayers
        | Page::VinylCategories
        | Page::Vinyls
        | Page::VinylColours
        | Page::DecalZones
        | Page::Decals => FeScene::PaintShop,
        Page::BodyShop | Page::BodyParts | Page::RimBrands | Page::Rims => FeScene::PartsShop,
        Page::Specialties
        | Page::SpecialtyParts
        | Page::Neon
        | Page::TrunkAudio
        | Page::TrunkSlots
        | Page::Spinners => FeScene::AudioShop,
        Page::Performance
        | Page::PerfPackage
        | Page::PerfParts
        | Page::TuneModes
        | Page::TuneMain
        | Page::TuneCategories
        | Page::TuneSliders
        | Page::Dyno => FeScene::PerformanceShop,
        _ => return None,
    })
}

/// Whether the career's line holds with the world: `held` is the world's
/// hold, `page` the pause menu's page up. A front end's scene pauses no
/// speech, and over the world only the pause menu does
/// ([`Overlay::holds_speech`]); a keyboard of ours, with nothing of the
/// original's up, holds it too.
pub fn holds_speech(
    held: bool,
    page: Option<Page>,
    shop: Option<&Shop>,
    status: bool,
    sms: bool,
) -> bool {
    held && page.and_then(|page| front_end(page, shop, true)).is_none()
        && overlay(page, status, sms).is_none_or(Overlay::holds_speech)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music_map::fe_ambience;

    fn shops() -> Option<Vec<Shop>> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        Some(crate::shops::parse_shops(&globalb))
    }

    /// Every shop's bed is its record's scene's (`0x46B330`), on every page
    /// it opens. The crib's own page had none, so its music stopped as under
    /// the pause menu (run 0433: no song from the crib's door to its exit),
    /// and the Car Specialties shops and all the body shops played
    /// `SH_BODYSHOP`'s bed.
    #[test]
    fn every_shop_has_its_own_bed() {
        let Some(shops) = shops() else { return };
        assert_eq!(shops.len(), 24);
        for shop in &shops {
            for page in [Page::Root, Page::Options, Page::UniqueChoice, Page::Crib] {
                let (scene, which) = front_end(page, Some(shop), true).expect(&shop.name);
                let row = fe_ambience(true, Some(&shop.scene), true, which);
                let want = match shop.name.as_str() {
                    "CC_MEGALOW" => 24,
                    "SH_BODYSHOP" => 23,
                    name if name.contains("CAR_SPECIALTY") => 22,
                    name if name.contains("CAR_LOT") => 23,
                    name if name.contains("PERF_SHOP") => 26,
                    name if name.contains("GRAPHICS") => 27,
                    name if name.contains("BODYSHOP") => 25,
                    "THE_UNIQUES_SHOP" => 25,
                    "CRIB_1" => 29,
                    name => panic!("{name}"),
                };
                assert_eq!(row, want, "{}", shop.name);
                assert_ne!(scene, FeScene::None, "{}", shop.name);
            }
        }
        // The main menu's Customize is no career's shop.
        assert_eq!(
            front_end(Page::Garage, Some(&shops[0]), false),
            Some((FeScene::None, FeShop::Other))
        );
        // Over the world the pages are the pause menu's.
        for page in [Page::Root, Page::Options, Page::WorldMap, Page::RacePrompt] {
            assert_eq!(front_end(page, None, true), None);
        }
    }

    /// Rachel's notice in a shop and her line over a race's prompt play
    /// while the world is held; the pause menu holds them.
    #[test]
    fn a_line_holds_under_the_pause_menu_alone() {
        let Some(shops) = shops() else { return };
        let holds = |page, shop| holds_speech(true, page, shop, false, false);
        assert!(holds(Some(Page::Root), None));
        assert!(holds(Some(Page::Options), None));
        assert!(!holds(Some(Page::WorldMap), None));
        assert!(!holds(Some(Page::RacePrompt), None));
        for shop in &shops {
            for page in [Page::BodyShop, Page::Crib, Page::Options] {
                assert!(!holds(Some(page), Some(shop)));
            }
        }
        assert!(!holds_speech(true, None, None, false, true));
        assert!(!holds_speech(true, None, None, true, false));
        // A keyboard of ours holds it, the world running nothing.
        assert!(holds(None, None));
        assert!(!holds_speech(false, None, None, false, false));
        // A LAN race's pause holds nothing.
        assert!(!holds_speech(false, Some(Page::Root), None, false, false));
    }
}
