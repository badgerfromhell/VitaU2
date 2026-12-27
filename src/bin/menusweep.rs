//! Does every screen the port loads have what it names, in every language
//! it offers? For each FEng package the port reads (`BOOT` out of
//! `FrontB.lzc` as `run_front_end` reads them, `WORLD` as `load_front_end`
//! does, the HUD of each mode and the loading and movie screens), out of the
//! packs that load reads for it:
//!
//! - `image`: an image it names that no pack holds, that does not decode or
//!   whose every texel is clear (the gauges' placeholders and what the
//!   original's own install lacks left out);
//! - `font`: a font it names that neither GLOBALA nor the language's file
//!   holds (the 38-point one's stand-in left out);
//! - `label`: a string's label that English holds and another language lacks,
//!   or holds as nothing;
//! - `glyph`: a letter of a label's text its font has no glyph for;
//! - `wide`: a label's text at rest that crosses the edge of the 640 by 480
//!   canvas, as the port lays it, in a language;
//! - `english`: a label whose text is English's own in Korean (whose every
//!   word is Hangul but names);
//! - `name`: a part's name in a browser's name line, the port's
//!   "(Installed)" after it, that meets its price or leaves the canvas; a
//!   row's title with what the port adds to it (a package's fitted count, a
//!   layer's or a choice's longest part) that leaves the canvas.
//!
//! Then the strings the port's source names by a label or a hash, each asked
//! of the nine files: `key` where one lacks it.
//!
//! Usage: menusweep <game-root> [--all] [package.fng ...]
//!
//! `--all` adds the strings only the code can fill that rest in view with
//! their package's own words (`words`: `TEXT`, dummy numbers), the pictures
//! at rest that run past the canvas's side into the Vita's wider screen
//! (`edge`), the packages no load here reads (`unloaded`) and the source's
//! strings Korean shares with English (`same`). A package named limits the
//! run to it.

#[allow(dead_code)]
#[path = "../car_materials.rs"]
mod car_materials;
#[allow(dead_code)]
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[allow(dead_code)]
#[path = "../cash_hud.rs"]
mod cash_hud;
#[allow(dead_code)]
#[path = "../crc32.rs"]
mod crc32;
#[path = "../fe_touch.rs"]
#[allow(dead_code)]
mod fe_touch;
#[allow(dead_code)]
#[path = "../feng.rs"]
mod feng;
#[allow(dead_code)]
#[path = "../g_meter.rs"]
mod g_meter;
#[allow(dead_code)]
#[path = "../help_bar.rs"]
mod help_bar;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../pad_bindings.rs"]
#[allow(dead_code)]
mod pad_bindings;
#[allow(dead_code)]
#[path = "../race_hud.rs"]
mod race_hud;
#[path = "../rear_zones.rs"]
#[allow(dead_code)]
mod rear_zones;
#[allow(dead_code)]
#[path = "../spec_json.rs"]
mod spec_json;
#[path = "../test_panel.rs"]
#[allow(dead_code)]
mod test_panel;
#[allow(dead_code)]
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[allow(dead_code)]
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A load of the port's: its packages by the bundle it reads each from, the
/// bundles whose packs it looks its textures up in, and the packed files.
struct Load {
    name: &'static str,
    packages: &'static [(&'static str, &'static [&'static str])],
    packs: &'static [&'static str],
    packed: &'static [&'static str],
}

const FRONTB: &str = "FRONTEND/FrontB.lzc";
const GLOBALA: &str = "GLOBAL/GLOBALA.BUN";
const GLOBALB: &str = "GLOBAL/GLOBALB.BUN";
const COMMON: &str = "GLOBAL/InGameCommon.bun";
const RACE: &str = "GLOBAL/InGameRace.bun";
const TUNING: &str = "GLOBAL/InGamePerformanceTuning.bun";
const FREE_ROAM: &str = "GLOBAL/InGameFreeRoam.bun";
const GLYPHS: &str = "LANGUAGES/LanguageTextures.bin";

/// `front_end_menu::BOOT_PACKAGES` and the help bar, `run_front_end`'s.
const BOOT: Load = Load {
    name: "boot",
    packages: &[
        (
            FRONTB,
            &[
                "UG_LS_Splash.fng",
                "UG_LS_IntroFMV.fng",
                "UI_Main.fng",
                "UI_StartCareer.fng",
                "UI_QRModeSelect.fng",
                "UI_QRTrackSelect.fng",
                "UI_QRModeOptions.fng",
                "UI_QRCarSelect.fng",
                "GenericDialog_SMALL.fng",
                "GenericDialog_MED.fng",
                "GenericDialog_LARGE.fng",
                "MC_Main.fng",
                "UI_ProfileManager.fng",
                "MC_List.fng",
                "UI_OptionsMain.fng",
                "UI_Options.fng",
                "Credits.fng",
                "EA_Trax_Jukebox.fng",
                "Chyron_FE.fng",
                "LS_LangSelect.fng",
                "UI_PC_LAN_ServerSelect.fng",
                "UI_PC_LAN.fng",
                "UI_OLMAIN.fng",
                "PC_OL_Lobby.fng",
                "UI_OLFilters.fng",
                "UI_OLPassword.fng",
                "PC_OL_GameRoom.fng",
                "UI_OLGameRoom_host.fng",
                "UI_OLGameRoom_client.fng",
                "UI_OL_ViewTrack.fng",
                "UI_OL_ViewCar.fng",
            ],
        ),
        (GLOBALB, &["UI_PC_Help_Bar.fng"]),
    ],
    packs: &[FRONTB, GLOBALA, GLOBALB],
    packed: &[GLYPHS],
};

/// `load_front_end`'s, free roam's HUD with them.
const WORLD: Load = Load {
    name: "world",
    packages: &[
        (
            COMMON,
            &[
                "UI_pause.fng",
                "UI_PauseOptionsMain.fng",
                "UI_PauseOptions.fng",
                "UI_EngageRaceDialog.fng",
                "UI_EngageEventDialog.fng",
                "UI_ShowCase_Preview.fng",
                "UI_EngageShopDialog.fng",
                "UI_SMS_Mailbox.fng",
                "UI_EngageMessageDialog.fng",
                "UI_InGameDialog.fng",
                "IG_GenericDialog_SMALL.fng",
                "Chyron_IG.fng",
            ],
        ),
        (
            GLOBALB,
            &[
                "UI_InGame_WorldMap.fng",
                "UI_Status_Master.fng",
                "UI_Status_Career.fng",
                "UI_Status_Region.fng",
                "UI_Status_DVD.fng",
                "UI_ReplayControl.fng",
                "UI_PC_Help_Bar.fng",
            ],
        ),
        (
            FRONTB,
            &[
                "UI_ChoosePaintCategory.fng",
                "UI_Paint.fng",
                "UI_CareerCrib.fng",
                "UI_CareerCarLot.fng",
                "UI_CareerCarSelect.fng",
                "UI_GenericParts_Browser.fng",
                "UI_ICEMAIN.fng",
                "UI_IcePartsOverlay.fng",
                "UI_CustomNeonMain.fng",
                "UI_NeonPartsOverlay.fng",
                "UI_ChoosePerformanceCategory.fng",
                "UI_ChoosePerformancePackage.fng",
                "UI_BuyPerformanceParts.fng",
                "UI_PerformanceBrandSelect.fng",
                "UI_ChooseRimBrand.fng",
                "UI_Rims_Browser.fng",
                "UI_ChooseSpinner.fng",
                "UI_ChooseVinylLayer.fng",
                "UI_ChooseUniquePart.fng",
                "UI_ChooseCustomHUD.fng",
                "UI_CustomHUDOverlay.fng",
                "UI_DecalMain.fng",
                "UI_DecalsOverlay.fng",
                "UI_Menu_Asset_Reputation.fng",
                "UI_CribRewardOptionsMain.fng",
                "UI_MagazineSelect.fng",
                "UI_MagazineView.fng",
                "UI_RewardsSponsor.fng",
                "MC_Main.fng",
                "UI_CareerWorldMap.fng",
                "UI_MagazineReward.fng",
                "UI_MagazineBack.fng",
                "GenericDialog_SMALL.fng",
                "GenericDialog_MED.fng",
                "GenericDialog_LARGE.fng",
                "Chyron_FE.fng",
            ],
        ),
        (
            TUNING,
            &[
                "UI_PerformanceTuning_Setting.fng",
                "UI_PerformanceDyno_MAIN.fng",
                "UI_PerformanceTuning_Master.fng",
                "UI_PerformanceDyno_Chart.fng",
                "UI_PerformanceDyno_Results.fng",
                "UI_PerformanceTuning_Drivetrain.fng",
                "UI_PerformanceTuning_Graph.fng",
                "UI_PerformanceTuning_NOS.fng",
                "UI_PerformanceTuning_Sliders.fng",
            ],
        ),
        (
            RACE,
            &[
                "UI_PostRaceResults.fng",
                "UI_PostRace_TournResults.fng",
                "UI_PostRace_TournStandings.fng",
                "UI_PostRaceReward.fng",
                "UI_PostRace.fng",
                "UI_PostRaceStats.fng",
                "UI_SponsorPopup.fng",
                "UI_Sponsorship_new.fng",
            ],
        ),
        (FREE_ROAM, &["HUD_SingleRace.fng"]),
    ],
    packs: &[
        GLOBALB,
        GLOBALA,
        FREE_ROAM,
        FRONTB,
        RACE,
        COMMON,
        TUNING,
        "GLOBAL/HUD_CustomTextures_ALL.bin",
    ],
    packed: &[GLYPHS, "GLOBAL/DYNTEX.BIN"],
};

/// The other modes' HUDs (`race_hud_package`), each with its own bundle's
/// packs in free roam's place.
const DRAG: Load = Load {
    name: "drag HUD",
    packages: &[("GLOBAL/InGameDrag.bun", &["HUD_Drag.fng"])],
    packs: &[
        GLOBALB,
        GLOBALA,
        "GLOBAL/InGameDrag.bun",
        FRONTB,
        RACE,
        COMMON,
        TUNING,
        "GLOBAL/HUD_CustomTextures_ALL.bin",
    ],
    packed: &[GLYPHS, "GLOBAL/DYNTEX.BIN"],
};
const DRIFT: Load = Load {
    name: "drift HUD",
    packages: &[("GLOBAL/InGameDrift.bun", &["HUD_Drift.fng"])],
    packs: &[
        GLOBALB,
        GLOBALA,
        "GLOBAL/InGameDrift.bun",
        FRONTB,
        RACE,
        COMMON,
        TUNING,
        "GLOBAL/HUD_CustomTextures_ALL.bin",
    ],
    packed: &[GLYPHS, "GLOBAL/DYNTEX.BIN"],
};
const STREET_X: Load = Load {
    name: "Street X HUD",
    packages: &[(RACE, &["HUD_Short_Track.fng"])],
    packs: &[
        GLOBALB,
        GLOBALA,
        RACE,
        FRONTB,
        COMMON,
        TUNING,
        "GLOBAL/HUD_CustomTextures_ALL.bin",
    ],
    packed: &[GLYPHS, "GLOBAL/DYNTEX.BIN"],
};
/// The loading screen's (`loading_parts`) and a movie's (`movie_screen`).
const LOADING: Load = Load {
    name: "loading",
    packages: &[(GLOBALB, &["PC_Loading.fng", "IG_PlayMovie.fng"])],
    packs: &[GLOBALB, GLOBALA],
    packed: &[GLYPHS],
};

const LOADS: [&Load; 6] = [&BOOT, &WORLD, &DRAG, &DRIFT, &STREET_X, &LOADING];

fn unpack(raw: Vec<u8>) -> Vec<u8> {
    if raw.starts_with(b"JDLZ") {
        gizmo_nfs::compression::decompress(&raw).unwrap_or_default()
    } else {
        raw
    }
}

/// The original's flag-`0x40` hide with the port's exceptions, up the tree.
fn prompt(package: &feng::Package, index: usize) -> bool {
    let mut at = Some(index);
    while let Some(each) = at {
        let object = &package.objects[each];
        if object.flags & 0x40 != 0 && !feng::PROMPTS_KEPT.contains(&object.hash) {
            return true;
        }
        at = object
            .parent
            .and_then(|guid| package.objects.iter().position(|o| o.guid == guid));
    }
    false
}

fn main() {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    let all = args.iter().any(|arg| arg == "--all");
    args.retain(|arg| arg != "--all");
    let Some(root) = args.first().cloned() else {
        eprintln!("usage: menusweep <game-root> [--all] [package.fng ...]");
        std::process::exit(2);
    };
    let only = &args[1..];
    let mut files = HashMap::<&'static str, Vec<u8>>::new();
    let mut read = |name: &'static str| -> Vec<u8> {
        files
            .entry(name)
            .or_insert_with(|| {
                unpack(
                    std::fs::read(format!("{root}/{name}")).unwrap_or_else(|error| {
                        println!("file\t{name}\t{error}");
                        Vec::new()
                    }),
                )
            })
            .clone()
    };
    let globala = read(GLOBALA);
    // The nine files as the port reads them, English the first.
    let languages = language::OFFERED.map(|each| {
        let bytes = std::fs::read(format!("{root}/{}", each.file())).unwrap_or_default();
        (
            each,
            language::Strings::parse_wide(&bytes),
            feng::fonts_with_language(&globala, &bytes),
        )
    });
    let parts = car_parts_db::PartsDatabase::parse(&read(GLOBALB)).unwrap_or_default();
    let english = &languages[0].1;
    let korean = &languages[8].1;
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut flag = |kind: &'static str, line: String| {
        *counts.entry(kind).or_default() += 1;
        println!("{kind}\t{line}");
    };
    let mut screens = 0usize;
    let mut met = BTreeSet::<String>::new();
    let (mut images, mut labels) = (0usize, 0usize);
    for load in LOADS {
        let packs = load
            .packs
            .iter()
            .flat_map(|&name| feng::texture_packs(&read(name)))
            .collect::<Vec<_>>();
        let index = feng::PackIndex::new(&packs);
        let packed = load
            .packed
            .iter()
            .map(|&name| {
                let bytes = read(name);
                let table = feng::packed_textures(&bytes);
                (bytes, table)
            })
            .collect::<Vec<_>>();
        let texture = |hash: u32| {
            index.texture(&packs, hash).or_else(|| {
                packed.iter().find_map(|(bytes, table)| {
                    let entry = table.iter().find(|entry| entry.hash == hash)?;
                    feng::packed_texture(bytes, entry)
                })
            })
        };
        // The languages' glyph pages.
        for (language, _, fonts) in &languages {
            for font in fonts.values() {
                if texture(feng::feng_hash(&font.texture)).is_none() {
                    flag(
                        "image",
                        format!("{}\t{language:?}'s glyph page {}", load.name, font.texture),
                    );
                }
            }
        }
        for &(bundle, names) in load.packages {
            let bytes = read(bundle);
            let held = feng::packages(&bytes);
            for &name in names {
                if !only.is_empty() && !only.iter().any(|each| each.eq_ignore_ascii_case(name)) {
                    continue;
                }
                let at = format!("{}\t{name}", load.name);
                let Some((_, body)) = held
                    .iter()
                    .find(|(each, _)| each.eq_ignore_ascii_case(name))
                else {
                    flag("package", format!("{at}\tnot in {bundle}"));
                    continue;
                };
                screens += 1;
                let package = feng::Package::parse(body);
                for (at_resource, resource) in package.resources.iter().enumerate() {
                    let users = package
                        .objects
                        .iter()
                        .enumerate()
                        .filter(|(_, object)| object.resource == Some(at_resource))
                        .map(|(k, object)| format!("{:08X}#{k}", object.hash))
                        .collect::<Vec<_>>();
                    if let Some(hash) = resource.texture_hash() {
                        images += 1;
                        let stem = feng::resource_stem(&resource.name);
                        if feng::gauge_placeholder(stem)
                            || feng::ABSENT_IN_ORIGINAL
                                .iter()
                                .any(|each| stem.eq_ignore_ascii_case(each))
                        {
                            continue;
                        }
                        match texture(hash) {
                            None => flag(
                                "image",
                                format!(
                                    "{at}\t{hash:08X} {}\ton {}",
                                    resource.name,
                                    users.join(" ")
                                ),
                            ),
                            Some(texture) if texture.rgba.chunks_exact(4).all(|t| t[3] == 0) => {
                                flag(
                                    "image",
                                    format!(
                                        "{at}\t{hash:08X} {} every texel clear, blend {}",
                                        resource.name, texture.blend
                                    ),
                                )
                            }
                            Some(_) => {}
                        }
                    } else if resource.kind == 2 {
                        let hash = package.font_hashes[at_resource];
                        let without = languages
                            .iter()
                            .filter(|(_, _, fonts)| !fonts.contains_key(&hash))
                            .count();
                        if without > 0 && hash != feng::feng_hash("FONT_CONDUITMDITCTT38BI") {
                            flag(
                                "font",
                                format!(
                                    "{at}\t{} not in {without} of 9 languages\ton {}",
                                    resource.name,
                                    users.join(" ")
                                ),
                            );
                        }
                    }
                }
                sweep_strings(&package, &at, &languages, all, &mut labels, &mut flag);
                sweep_names(&package, &at, &languages, &parts, &mut met, &mut flag);
                sweep_titles(&package, &at, &languages, &parts, &mut flag);
            }
        }
    }
    // The packages the bundles hold that no load reads.
    let mut bundles = LOADS
        .iter()
        .flat_map(|load| load.packages.iter().map(|&(bundle, _)| bundle))
        .collect::<Vec<_>>();
    bundles.sort_unstable();
    bundles.dedup();
    for bundle in bundles {
        for (name, _) in feng::packages(&read(bundle)) {
            let loaded = LOADS
                .iter()
                .flat_map(|load| load.packages)
                .any(|(_, names)| names.iter().any(|each| each.eq_ignore_ascii_case(&name)));
            if !loaded && all {
                flag("unloaded", format!("{bundle}\t{name}"));
            }
        }
    }
    // The keys the source names, whichever screen draws them.
    let (named, hashes) = source_keys();
    for (key, places) in &named {
        for (language, strings, _) in &languages {
            if english.label(key).is_some() && strings.label(key).map_or(true, str::is_empty) {
                flag(
                    "key",
                    format!("{key}\tnot in {language:?}\t{}", places.join(" ")),
                );
            }
        }
    }
    for (&hash, places) in &hashes {
        let Some(words) = english.get(hash) else {
            continue;
        };
        for (language, strings, _) in &languages {
            if strings
                .get(hash)
                .map_or(true, |text| text.is_empty() && !words.is_empty())
            {
                flag(
                    "key",
                    format!(
                        "{hash:08X} {words:?}\tnot in {language:?}\t{}",
                        places.join(" ")
                    ),
                );
            }
        }
        if korean.get(hash) == Some(words)
            && words.chars().filter(|c| c.is_alphabetic()).count() > 2
            && all
        {
            println!(
                "same\t{hash:08X} {words:?}\tKorean's too\t{}",
                places.join(" ")
            );
        }
    }
    println!(
        "{screens} screens, {images} images named, {labels} labels in nine languages, {} labels and {} hashes the source names: {}",
        named.len(),
        hashes.len(),
        if counts.is_empty() {
            "nothing flagged".to_string()
        } else {
            counts
                .iter()
                .map(|(kind, count)| format!("{kind} {count}"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
}

type Languages = [(
    language::Language,
    language::Strings,
    HashMap<u32, feng::Font>,
)];

/// A package's strings at rest, in each language.
fn sweep_strings(
    package: &feng::Package,
    at: &str,
    languages: &Languages,
    all: bool,
    labels: &mut usize,
    flag: &mut dyn FnMut(&'static str, String),
) {
    let shown = package
        .objects
        .iter()
        .enumerate()
        .filter(|(_, object)| object.kind == feng::kind::STRING)
        .collect::<Vec<_>>();
    for &(k, object) in &shown {
        let who = format!("{:08X}#{k}", object.hash);
        // Its label's text where the package lets the label speak.
        let label = object
            .label_hash
            .filter(|&hash| hash != 0 && object.flags & feng::FLAG_CODE_TEXT == 0);
        let Some(label) = label else { continue };
        *labels += 1;
        let english = languages[0].1.get(label);
        let without = languages
            .iter()
            .filter(|(_, strings, _)| strings.get(label).map_or(true, str::is_empty))
            .map(|(language, _, _)| format!("{language:?}"))
            .collect::<Vec<_>>();
        if english.is_some_and(|text| !text.is_empty()) && !without.is_empty() {
            flag(
                "label",
                format!(
                    "{at}\t{who}\t{label:08X} {english:?} not in {}{}",
                    without.join(" "),
                    if prompt(package, k) { "\ta prompt" } else { "" }
                ),
            );
        }
        if let (Some(a), Some(b)) = (languages[0].1.get(label), languages[8].1.get(label)) {
            if a == b && a.chars().filter(|c| c.is_alphabetic()).count() > 2 {
                flag(
                    "english",
                    format!("{at}\t{who}\t{label:08X} {a:?} in Korean too"),
                );
            }
        }
    }
    // What the port draws of it at rest, the prompts hidden, by language.
    let changes = feng::Changes::default();
    let mut wide = BTreeMap::<usize, Vec<String>>::new();
    let mut words = BTreeSet::<usize>::new();
    if all {
        let (_, strings, fonts) = &languages[0];
        let quads = feng::quads_with(package, &changes, fonts, strings, true);
        for quad in quads.iter().filter(|quad| !quad.glyph) {
            let x = quad.corners.map(|corner| corner[0]);
            let (x0, x1) = (
                x.iter().copied().fold(f32::MAX, f32::min),
                x.iter().copied().fold(f32::MIN, f32::max),
            );
            let shown = quad.colours.iter().any(|colour| colour[3] > 0);
            if shown && feng::canvas::on_canvas(&quad.corners) && (x0 < -1.0 || x1 > 641.0) {
                let y = quad.corners.map(|corner| corner[1]);
                flag(
                    "edge",
                    format!(
                        "{at}\t{:08X}#{}\t{x0:.0} to {x1:.0}, {:.0} to {:.0}",
                        package.objects[quad.object].hash,
                        quad.object,
                        y.iter().copied().fold(f32::MAX, f32::min),
                        y.iter().copied().fold(f32::MIN, f32::max),
                    ),
                );
            }
        }
    }
    for (language, strings, fonts) in languages {
        let quads = feng::quads_with(package, &changes, fonts, strings, true);
        let mut boxes = BTreeMap::<usize, [f32; 4]>::new();
        for quad in quads.iter().filter(|quad| quad.glyph) {
            let held = boxes
                .entry(quad.object)
                .or_insert([f32::MAX, f32::MAX, f32::MIN, f32::MIN]);
            for [x, y] in quad.corners {
                *held = [
                    held[0].min(x),
                    held[1].min(y),
                    held[2].max(x),
                    held[3].max(y),
                ];
            }
        }
        for (k, [x0, y0, x1, y1]) in boxes {
            let object = &package.objects[k];
            let text = object
                .label_hash
                .filter(|_| object.flags & feng::FLAG_CODE_TEXT == 0)
                .and_then(|hash| strings.get(hash));
            // One wholly off the canvas is parked there.
            let parked = x1 <= 0.0 || y1 <= 0.0 || x0 >= 640.0 || y0 >= 480.0;
            if !parked && (x0 < -1.0 || y0 < -1.0 || x1 > 641.0 || y1 > 481.0) {
                wide.entry(k)
                    .or_default()
                    .push(format!("{language:?} {x0:.0},{y0:.0} to {x1:.0},{y1:.0}"));
            }
            if text.is_none() && !parked {
                words.insert(k);
            }
            let font = feng::font_of(package, object.hash, fonts);
            if let (Some(font), Some(text)) = (font, text) {
                let missing = text
                    .chars()
                    .filter(|&c| {
                        !matches!(c, '^' | '\n' | '$' | '\u{a0}' | ' ')
                            && !font.glyphs.contains_key(&(c as u32 as u16))
                    })
                    .collect::<BTreeSet<_>>();
                if !missing.is_empty() {
                    flag(
                        "glyph",
                        format!(
                            "{at}\t{:08X}#{k}\t{language:?} {missing:?} of {text:?}",
                            object.hash
                        ),
                    );
                }
            }
        }
    }
    for k in words.into_iter().filter(|_| all) {
        let object = &package.objects[k];
        flag(
            "words",
            format!(
                "{at}\t{:08X}#{k}\trests in view with {:?}",
                object.hash, object.text
            ),
        );
    }
    for (k, places) in wide {
        flag(
            "wide",
            format!(
                "{at}\t{:08X}#{k}\t{}",
                package.objects[k].hash,
                places.join("; ")
            ),
        );
    }
}

/// A parts browser's name line: every name of the parts it could list, the
/// longest of each language laid out, "(Installed)" after it, against the
/// dearest price beside it.
fn sweep_names(
    package: &feng::Package,
    at: &str,
    languages: &Languages,
    parts: &car_parts_db::PartsDatabase,
    met: &mut BTreeSet<String>,
    flag: &mut dyn FnMut(&'static str, String),
) {
    const NAME: u32 = feng::browser::PART_NAME;
    const PRICE: u32 = feng::browser::PART_PRICE;
    let find = |hash: u32| package.objects.iter().position(|each| each.hash == hash);
    let (Some(name), Some(price)) = (find(NAME), find(PRICE)) else {
        return;
    };
    for (language, strings, fonts) in languages {
        let installed = strings.label("INSTALLED").unwrap_or_default();
        let mut names = parts
            .parts
            .iter()
            .map(|part| {
                parts
                    .attribute(part, car_parts_db::attr::LANGUAGEHASH)
                    .and_then(|label| strings.get(label))
                    .unwrap_or_else(|| parts.name(part))
            })
            .collect::<Vec<_>>();
        names.sort_unstable();
        names.dedup();
        for each in names {
            let mut changes = feng::Changes::default();
            // The line stands clear until its list opens.
            changes.by_hash.entry(0x4A13_16E9).or_default().alpha = Some(255);
            changes.by_hash.entry(NAME).or_default().text = Some(format!("{each} ({installed})"));
            changes.by_hash.entry(PRICE).or_default().text = Some(feng::money(99_999));
            let quads = feng::quads_with(package, &changes, fonts, strings, true);
            let (Some(name), Some(price)) = (
                fe_touch::object_rect(&quads, name),
                fe_touch::object_rect(&quads, price),
            ) else {
                continue;
            };
            if name[2] > price[0] && name[1] < price[3] || name[0] < 0.0 || name[2] > 640.0 {
                let line = format!(
                    "{language:?} {each:?} {:.0} to {:.0}, its price from {:.0}",
                    name[0], name[2], price[0]
                );
                // The browsers' lines stand alike: once for all of them.
                if met.insert(line.clone()) {
                    flag("name", format!("{at}\t{line}"));
                }
            }
        }
    }
}

/// The titles the port makes longer than their label (`main.rs`): a
/// package's fitted count, a vinyl layer's vinyl and a unique choice's part,
/// the longest of each language laid out.
fn sweep_titles(
    package: &feng::Package,
    at: &str,
    languages: &Languages,
    parts: &car_parts_db::PartsDatabase,
    flag: &mut dyn FnMut(&'static str, String),
) {
    let title = feng::feng_hash("ICON_TITLE");
    let (hash, labels): (u32, &[&str]) = if at.contains("UI_ChoosePerformancePackage") {
        const PACKAGES: [&str; 3] = [
            "PERFORMANCE_PACKAGE_1",
            "PERFORMANCE_PACKAGE_2",
            "PERFORMANCE_PACKAGE_3",
        ];
        (feng::package_screen::ROW_LABEL, &PACKAGES)
    } else if at.contains("UI_ChooseVinylLayer") || at.contains("UI_ChooseUniquePart") {
        (title, &["VINYL_LAYER_1", "HOOD", "SPOILER"])
    } else {
        return;
    };
    let Some(index) = package.objects.iter().position(|each| each.hash == hash) else {
        flag("name", format!("{at}\tno title {hash:08X}"));
        return;
    };
    for (language, strings, fonts) in languages {
        let installed = strings.label("INSTALLED").unwrap_or_default();
        let longest = parts
            .parts
            .iter()
            .map(|part| {
                parts
                    .attribute(part, car_parts_db::attr::LANGUAGEHASH)
                    .and_then(|label| strings.get(label))
                    .unwrap_or_else(|| parts.name(part))
            })
            .max_by_key(|name| name.chars().count())
            .unwrap_or_default();
        for label in labels.iter().filter_map(|key| strings.label(key)) {
            let text = if hash == title {
                format!("{label}: {longest}")
            } else {
                format!("{label}  (2/3 {installed})")
            };
            let mut changes = feng::Changes::default();
            let change = changes.by_hash.entry(hash).or_default();
            change.text = Some(text.clone());
            change.alpha = Some(255);
            let quads = feng::quads_with(package, &changes, fonts, strings, true);
            let Some(rect) = fe_touch::object_rect(&quads, index) else {
                flag("name", format!("{at}\t{language:?} {text:?} not drawn"));
                continue;
            };
            if rect[0] < 0.0 || rect[2] > 640.0 {
                flag(
                    "name",
                    format!(
                        "{at}\t{language:?} {text:?} {:.0} to {:.0}",
                        rect[0], rect[2]
                    ),
                );
            }
        }
    }
}

/// The labels and the hashes the port's source names, with the files that do:
/// each quoted word all in capitals that a language file holds, and each
/// eight-digit hash one does.
#[allow(clippy::type_complexity)]
fn source_keys() -> (BTreeMap<String, Vec<String>>, BTreeMap<u32, Vec<String>>) {
    let mut named = BTreeMap::<String, Vec<String>>::new();
    let mut hashes = BTreeMap::<u32, Vec<String>>::new();
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut paths = std::fs::read_dir(source)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        let file = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            let place = format!("{file}:{}", at + 1);
            for word in code.split('"').skip(1).step_by(2) {
                if word.len() >= 2
                    && word
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                {
                    named
                        .entry(word.to_string())
                        .or_default()
                        .push(place.clone());
                }
            }
            for part in code.split("0x").skip(1) {
                let digits: String = part
                    .chars()
                    .take_while(|c| c.is_ascii_hexdigit() || *c == '_')
                    .filter(|c| *c != '_')
                    .collect();
                if digits.len() == 8 {
                    if let Ok(hash) = u32::from_str_radix(&digits, 16) {
                        hashes.entry(hash).or_default().push(place.clone());
                    }
                }
            }
        }
    }
    (named, hashes)
}
