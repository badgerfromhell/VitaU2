//! The icons the world's screens take by code: no package of theirs names
//! them, so the load asks for these with the packages' own textures
//! (`load_front_end`). One left out draws as nothing and says so nowhere:
//! the Neon page's three were until 2026-12-26.
//!
//! The rows named by a texture's full name (`SHOP_ICON_NAMES` and the like)
//! are the load's own; these are the ones the modules hold by hash.

use crate::{
    car_decals, car_paint, car_rims, car_specialties, career_crib_map, outrun_hud, race_pause,
    race_results, reward_choices, sms_screen, status_screen, tuning_menu, tuning_screens,
};

/// Every one, with the screen that asks for it (the load's log names it
/// when no pack holds the icon).
pub fn set_by_code() -> Vec<(u32, &'static str)> {
    let mut out = Vec::new();
    let mut add = |screen: &'static str, icons: Vec<u32>| {
        out.extend(icons.into_iter().map(|icon| (icon, screen)));
    };
    // `UI_ChooseUniquePart`.
    add("unique parts", reward_choices::icons().collect());
    // The post-race menu's seven icons (N37, `InGameCommon.bun`).
    add("post-race menu", race_results::Choice::ICONS.to_vec());
    // A race's pause's and the tuning screens' rows.
    add(
        "race pause",
        race_pause::Row::ALL.map(race_pause::Row::icon).to_vec(),
    );
    add("tuning", tuning_menu::icons());
    add("tuning sliders", tuning_screens::ICONS.to_vec());
    // The rim brands' icons, by the hashes `0x546520` names them with (some
    // names are clipped in the pack).
    add(
        "rim brands",
        car_rims::CAR_BRANDS
            .iter()
            .chain(&car_rims::SUV_BRANDS)
            .map(|row| row.icon)
            .collect(),
    );
    // The paint screen's areas and the Decal Shop's rows.
    add(
        "paint areas",
        car_paint::Area::ALL
            .iter()
            .map(|area| area.icon())
            .collect(),
    );
    add("decal zones", car_decals::all_icons());
    // The Neon page's and the Trunk Audio pages' rows (`0x548010`,
    // `0x5593E0`).
    add("Car Specialties", car_specialties::page_icons());
    // The SMS rows' mail, the senders' icons and the envelope's button
    // (N55).
    add("SMS", sms_screen::textures());
    // The outrun's prompt's icon (S13, `0x4ABE50(9)`).
    add("notices", outrun_hud::textures());
    // The DVD page's tick and cross (N67, `0x497330`).
    add(
        "DVD page",
        vec![status_screen::dvd::TICK, status_screen::dvd::CROSS],
    );
    // The crib map's rows' icon, which its code sets (`0x4E0CE0`).
    add("crib map", vec![career_crib_map::ICON]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feng;

    /// The bundles `load_front_end` reads its textures from.
    fn packs() -> Option<Vec<Vec<u8>>> {
        let mut packs = Vec::new();
        for name in [
            "GLOBAL/GLOBALB.BUN",
            "GLOBAL/GLOBALA.BUN",
            "GLOBAL/InGameFreeRoam.bun",
            "FRONTEND/FrontB.lzc",
            "GLOBAL/InGameRace.bun",
            "GLOBAL/InGameCommon.bun",
            "GLOBAL/InGamePerformanceTuning.bun",
        ] {
            let raw = std::fs::read(format!("../nfsu2/{name}")).ok()?;
            let bytes = if raw.starts_with(b"JDLZ") {
                gizmo_nfs::compression::decompress(&raw).expect("the bundle")
            } else {
                raw
            };
            packs.extend(feng::texture_packs(&bytes));
        }
        Some(packs)
    }

    /// Every one is in a pack the load reads.
    #[test]
    fn every_icon_set_by_code_is_in_a_pack_the_load_reads() {
        let Some(packs) = packs() else {
            return;
        };
        let index = feng::PackIndex::new(&packs);
        let missing = set_by_code()
            .into_iter()
            .filter(|&(hash, _)| index.texture(&packs, hash).is_none())
            .map(|(hash, screen)| format!("{hash:08X} {screen}"))
            .collect::<Vec<_>>();
        assert!(missing.is_empty(), "{missing:#?}");
    }

    /// An icon a module holds by its hash alone is one a load asks for:
    /// here, among the main menu's rows', or by its name somewhere.
    #[test]
    fn no_icon_is_held_by_hash_and_never_asked_for() {
        let Some(packs) = packs() else {
            return;
        };
        let mut icons = std::collections::HashMap::new();
        for pack in &packs {
            for entry in crate::world_tpk::parse_world_tpk(pack).unwrap().entries {
                if entry.name.contains("_ICON_") || entry.name.starts_with("VISUAL_PART_") {
                    icons.insert(entry.hash, entry.name.clone());
                }
            }
        }
        let mut asked = set_by_code()
            .into_iter()
            .map(|(hash, _)| hash)
            .chain(crate::front_end_menu::row_icons())
            .collect::<std::collections::HashSet<u32>>();
        let mut held = Vec::new();
        for path in std::fs::read_dir("src").unwrap().filter_map(Result::ok) {
            let path = path.path();
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("\nmod tests {").next().unwrap_or_default();
            asked.extend(
                code.split('"')
                    .filter(|word| {
                        !word.is_empty()
                            && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    })
                    .map(feng::feng_hash),
            );
            for word in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
                let hash = word
                    .strip_prefix("0x")
                    .and_then(|digits| u32::from_str_radix(&digits.replace('_', ""), 16).ok());
                if let Some(name) = hash.and_then(|hash| icons.get(&hash)) {
                    let module = path.file_stem().unwrap().to_string_lossy();
                    held.push((hash.unwrap(), format!("{module} {name}")));
                }
            }
        }
        let mut unasked = held
            .into_iter()
            .filter(|(hash, _)| !asked.contains(hash))
            .map(|(hash, held)| format!("{hash:08X} {held}"))
            .collect::<Vec<_>>();
        unasked.sort();
        unasked.dedup();
        assert!(unasked.is_empty(), "{unasked:#?}");
    }
}
