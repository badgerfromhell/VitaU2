//! What the original's package init changes against the port's `Init` at
//! t = 0 (`tools/research-push/FENG_INIT.md` 4): per package, the objects
//! whose resting visibility differs, the topmost of each subtree, and the
//! objects that rest placed differently, the draw level (z) included. The
//! PC's rest is [`feng::Package::rest`] plus flag `0x40`'s hide
//! (`0x51C860`); a loop at rest counts as shown when any of its period is.
//! `fenginit` prints it, and the tests pin it.

use crate::feng::{self, Object, Package, Rest};

/// The bundles that hold FEng packages, in the order the census walks them
/// (`tools/research-run46-51/feng.py`'s): a name's first package counts.
pub const PACKAGE_BUNDLES: [&str; 9] = [
    "FRONTEND/FrontB.lzc",
    "GLOBAL/GLOBALA.BUN",
    "GLOBAL/GLOBALB.BUN",
    "GLOBAL/InGameCommon.bun",
    "GLOBAL/InGameFreeRoam.bun",
    "GLOBAL/InGameRace.bun",
    "GLOBAL/InGameDrag.bun",
    "GLOBAL/InGameDrift.bun",
    "GLOBAL/InGamePerformanceTuning.bun",
];

/// Object flag `0x40`: hidden by the package's init after the screen's
/// constructor (`0x51C860`, `0x50CA00`), the console versions' prompts
/// and bottom bars, whose jobs the PC's help bar does.
pub const FLAG_CONSOLE: u32 = 0x40;

/// One object counted: the topmost of a subtree whose own visibility at
/// rest on the PC differs from the port's `Init` at t = 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub index: usize,
    /// The port draws it and the PC does not; else the reverse.
    pub port_extra: bool,
    pub init_alpha: u32,
    /// The rest's alpha, over a period when it is animated.
    pub rest_alpha: (u32, u32),
    /// The drawn objects (not groups) in its subtree, and their area as the
    /// research's census weighed it: a string's characters at 12 by 24
    /// times its size, an image's size, at the port's alpha.
    pub drawn: usize,
    pub area: f32,
}

/// The `FEObjData` words that place an object: its pivot (4 to 6),
/// position (7 to 9), rotation (10 to 13) and size (14 to 16), what its
/// matrix reads. The position's z (9) is also its draw level: the quads are
/// sorted by it, highest first, as `0x51B850` sorts them, so a z alone
/// changes what draws over what.
pub const PLACE: std::ops::Range<usize> = 4..17;

/// What a [`PLACE`] word is, for the probe's lines.
pub fn place_word(k: usize) -> &'static str {
    match k {
        4..=6 => "pivot",
        7 => "x",
        8 => "y",
        9 => "z",
        10..=13 => "turn",
        14 => "width",
        15 => "height",
        _ => "depth",
    }
}

/// An object whose place at rest (any [`PLACE`] word, to 0.01) differs
/// from its `Init` at t = 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Mover {
    pub index: usize,
    /// The [`PLACE`] words that differ.
    pub words: Vec<usize>,
    /// The position's x, y and z (the level) and the size's x and y, at
    /// `Init` and at rest.
    pub init: [f32; 5],
    pub rest: [f32; 5],
}

impl Mover {
    /// Whether only the draw level moved: the picture is the same but for
    /// what overlaps it.
    pub fn level_only(&self) -> bool {
        self.words == [9]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Census {
    /// [`Package::settle_init`]'s, before the open broadcast.
    pub after_init: Vec<Rest>,
    /// [`Package::rest`]'s.
    pub rests: Vec<Rest>,
    pub open_messages: Vec<(u32, u32)>,
    pub rows: Vec<Row>,
    /// Places (the level among them) moved by `Init`'s walk, and by the
    /// whole rest.
    pub init_movers: Vec<Mover>,
    pub rest_movers: Vec<Mover>,
}

/// `rest`'s alpha, the lowest and highest over one period of the script it
/// holds when that is animated (sampled every 10 ms, as the research's
/// census).
pub fn alpha_range(object: &Object, rest: &Rest) -> (u32, u32) {
    let alpha = rest.words.get(3).copied().unwrap_or(0);
    let script = rest.script.and_then(|id| object.script(id));
    let Some(script) = script.filter(|_| rest.animated) else {
        return (alpha, alpha);
    };
    let steps = (script.length / 10).max(1);
    let alphas = (0..=steps).map(|k| {
        let mut words = rest.words.clone();
        let t = script.length as f32 * k as f32 / steps as f32;
        feng::apply(&mut words, script, t);
        words.get(3).copied().unwrap_or(0) as i32
    });
    let (low, high) = alphas.fold((i32::MAX, i32::MIN), |(low, high), alpha| {
        (low.min(alpha), high.max(alpha))
    });
    (low as u32, high as u32)
}

/// Whether the port draws the object itself at `Init` (its own alpha and
/// flag 1; a parent's are its parent's row).
pub fn port_shows(object: &Object) -> bool {
    object.init_words[3] as i32 > 0 && object.flags & feng::FLAG_INVISIBLE == 0
}

/// Whether the PC shows the object itself at rest: neither flag 1 nor
/// `0x40`, and an alpha above 0 for some of its period.
pub fn pc_shows(object: &Object, rest_alpha: (u32, u32)) -> bool {
    object.flags & (feng::FLAG_INVISIBLE | FLAG_CONSOLE) == 0 && rest_alpha.1 as i32 > 0
}

fn geometry(words: &[u32]) -> [f32; 5] {
    [7, 8, 9, 14, 15].map(|k| feng::float(words, k))
}

fn movers(package: &Package, rests: &[Rest]) -> Vec<Mover> {
    let hundredths = |words: &[u32], k: usize| (feng::float(words, k) * 100.0).round() as i64;
    package
        .objects
        .iter()
        .zip(rests)
        .enumerate()
        .filter_map(|(index, (object, rest))| {
            let (init, rest) = (&object.init_words, &rest.words);
            let words = PLACE
                .filter(|&k| hundredths(init, k) != hundredths(rest, k))
                .collect::<Vec<_>>();
            (!words.is_empty()).then(|| Mover {
                index,
                words,
                init: geometry(init),
                rest: geometry(rest),
            })
        })
        .collect()
}

/// The census of one package.
pub fn census(package: &Package) -> Census {
    let after_init = package.settle_init();
    let open_messages = package.open_messages(&after_init);
    let rests = package.rest();
    let objects = &package.objects;
    let ranges = objects
        .iter()
        .zip(&rests)
        .map(|(object, rest)| alpha_range(object, rest))
        .collect::<Vec<_>>();
    let port = objects.iter().map(port_shows).collect::<Vec<_>>();
    let pc = objects
        .iter()
        .zip(&ranges)
        .map(|(object, &range)| pc_shows(object, range))
        .collect::<Vec<_>>();
    let by_guid = objects
        .iter()
        .enumerate()
        .map(|(index, object)| (object.guid, index))
        .collect::<feng::KeyMap<_, _>>();
    let ancestors = |index: usize| {
        std::iter::successors(objects[index].parent, |&guid| {
            by_guid.get(&guid).and_then(|&at| objects[at].parent)
        })
        .filter_map(|guid| by_guid.get(&guid).copied())
    };
    let mut rows = Vec::new();
    for index in 0..objects.len() {
        if port[index] == pc[index] {
            continue;
        }
        // The topmost of a subtree only, and not one the port hides
        // through a parent anyway (the research's census, FENG_INIT 4).
        if ancestors(index).any(|at| port[at] != pc[at]) {
            continue;
        }
        if !port[index] && ancestors(index).any(|at| !port[at]) {
            continue;
        }
        let mut subtree = vec![index];
        let mut at = 0;
        while at < subtree.len() {
            subtree.extend_from_slice(&objects[subtree[at]].children);
            at += 1;
        }
        let drawn = subtree
            .iter()
            .filter(|&&k| objects[k].kind != feng::kind::GROUP)
            .collect::<Vec<_>>();
        let area = drawn
            .iter()
            .map(|&&k| {
                let object = &objects[k];
                let [sx, sy] = [14, 15].map(|w| feng::float(&object.init_words, w).abs());
                let area = if object.kind == feng::kind::STRING {
                    object.text.chars().count() as f32 * 12.0 * sx * 24.0 * sy
                } else {
                    sx * sy
                };
                area * object.init_words[3] as f32 / 255.0
            })
            .sum();
        rows.push(Row {
            index,
            port_extra: port[index],
            init_alpha: objects[index].init_words[3],
            rest_alpha: ranges[index],
            drawn: drawn.len(),
            area,
        });
    }
    Census {
        init_movers: movers(package, &after_init),
        rest_movers: movers(package, &rests),
        after_init,
        rests,
        open_messages,
        rows,
    }
}

/// The packages named (any case) under `root`, each a name's first in
/// [`PACKAGE_BUNDLES`], in the order found, with their bundles.
pub fn packages_named(root: &str, names: &[String]) -> Vec<(&'static str, Package)> {
    let mut found: Vec<(&'static str, Package)> = Vec::new();
    for bundle in PACKAGE_BUNDLES {
        let Ok(raw) = std::fs::read(format!("{root}/{bundle}")) else {
            continue;
        };
        let bytes = if raw.starts_with(b"JDLZ") {
            match gizmo_nfs::compression::decompress(&raw) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            }
        } else {
            raw
        };
        for (name, body) in feng::packages(&bytes) {
            let wanted = names.iter().any(|each| each.eq_ignore_ascii_case(&name));
            let seen = found
                .iter()
                .any(|(_, package)| package.name.eq_ignore_ascii_case(&name));
            if wanted && !seen {
                found.push((bundle, Package::parse(&body)));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "../nfsu2";

    /// The packages the port's source names, each with its count of objects
    /// the port draws and the PC does not at rest, the reverse, and the
    /// objects whose place (words 4 to 16, the level z among them)
    /// `Init`'s walk and the whole rest move (`fenginit`'s census). The
    /// research's scratch census (FENG_INIT 4) found 476, 464 and 12, over
    /// 75 packages: the same rows, and `MC_Main.fng`'s one since the port
    /// named it. It weighed x, y, width and height only, the 10 and 55 that
    /// move more than their level; 26 and 180 move only their level.
    const PINS: [(&str, usize, usize, usize, usize); 76] = [
        ("UI_CareerCrib.fng", 2, 0, 1, 10),
        ("UI_CribRewardOptionsMain.fng", 2, 0, 2, 5),
        ("UI_CareerCarSelect.fng", 4, 0, 1, 2),
        ("UI_MagazineBack.fng", 1, 0, 0, 0),
        ("UI_MagazineReward.fng", 4, 0, 0, 0),
        ("UI_CareerCarLot.fng", 2, 0, 1, 2),
        ("UI_CareerWorldMap.fng", 81, 0, 0, 0),
        ("UI_StartCareer.fng", 1, 0, 1, 1),
        ("UI_Menu_Asset_Reputation.fng", 0, 0, 0, 0),
        ("UI_Main.fng", 1, 0, 0, 10),
        ("UI_OptionsMain.fng", 2, 0, 1, 1),
        ("UI_Options_PC_Controller.fng", 3, 0, 0, 1),
        ("GarageMain.fng", 0, 0, 0, 0),
        ("GenericDialog_SMALL.fng", 2, 0, 0, 0),
        ("UI_QRModeSelect.fng", 1, 0, 1, 1),
        ("UI_QRModeOptions.fng", 34, 0, 0, 43),
        ("UI_QRTrackSelect.fng", 1, 0, 1, 4),
        ("UI_QRCarSelect.fng", 6, 0, 1, 2),
        ("UI_GenericParts_Browser.fng", 10, 0, 0, 0),
        ("UI_ChoosePerformanceCategory.fng", 2, 0, 1, 1),
        ("UI_ChoosePerformancePackage.fng", 8, 0, 0, 1),
        ("UI_BuyPerformanceParts.fng", 2, 0, 0, 1),
        ("UI_PerformanceBrandSelect.fng", 10, 0, 1, 7),
        ("UI_ChoosePaintCategory.fng", 2, 0, 1, 5),
        ("UI_Paint.fng", 3, 0, 1, 11),
        ("UI_ChooseVinylLayer.fng", 5, 0, 1, 1),
        ("UI_Rims_Browser.fng", 28, 0, 0, 0),
        ("UI_ChooseRimBrand.fng", 2, 0, 1, 1),
        ("UI_ChooseSpinner.fng", 42, 0, 0, 0),
        ("UI_DecalMain.fng", 2, 0, 1, 1),
        ("UI_DecalsOverlay.fng", 4, 0, 0, 0),
        ("UI_ICEMAIN.fng", 7, 0, 1, 1),
        ("UG_LS_IntroFMV.fng", 0, 0, 0, 0),
        ("UG_LS_Splash.fng", 0, 0, 2, 2),
        ("UI_PC_LAN_ServerSelect.fng", 15, 0, 0, 1),
        ("MC_Main.fng", 1, 0, 1, 1),
        ("MC_Background.fng", 0, 0, 0, 0),
        ("UI_ProfileManager.fng", 1, 0, 1, 1),
        ("PC_Loading.fng", 1, 5, 1, 3),
        ("IG_PlayMovie.fng", 1, 0, 0, 0),
        ("UI_ReplayControl.fng", 30, 0, 0, 2),
        ("UI_InGame_WorldMap.fng", 9, 0, 1, 2),
        ("UI_Status_Master.fng", 2, 0, 0, 1),
        ("UI_Status_Career.fng", 2, 0, 0, 0),
        ("UI_Status_Region.fng", 0, 0, 0, 0),
        ("UI_Status_DVD.fng", 0, 0, 0, 0),
        ("IG_GenericDialog_SMALL.fng", 4, 1, 0, 0),
        ("UI_pause.fng", 2, 0, 2, 3),
        ("2PHudTop.fng", 1, 0, 0, 0),
        ("2PHudTop_OUTRUN.fng", 1, 0, 0, 0),
        ("HUD_World_Loading.fng", 2, 5, 0, 0),
        ("UI_EngageEventDialog.fng", 2, 0, 0, 1),
        ("UI_EngageRaceDialog.fng", 0, 0, 0, 1),
        ("UI_SMS_Mailbox.fng", 4, 0, 0, 1),
        ("UI_EngageMessageDialog.fng", 4, 0, 0, 2),
        ("UI_EngageShopDialog.fng", 2, 0, 0, 1),
        ("UI_ShowCase_Preview.fng", 9, 0, 0, 0),
        ("UI_PauseOptions.fng", 25, 0, 0, 27),
        ("UI_PauseOptionsMain.fng", 2, 0, 2, 4),
        ("HUD_SingleRace.fng", 8, 0, 2, 2),
        ("UI_PostRaceResults.fng", 11, 0, 0, 0),
        ("UI_PostRaceReward.fng", 4, 0, 0, 0),
        ("UI_SponsorPopup.fng", 1, 0, 0, 1),
        ("UI_Sponsorship_new.fng", 5, 0, 0, 7),
        ("UI_PostRaceStats.fng", 6, 1, 0, 10),
        ("UI_postrace.fng", 2, 0, 2, 3),
        ("HUD_Short_Track.fng", 0, 0, 1, 1),
        ("HUD_Drag.fng", 1, 0, 0, 0),
        ("HUD_Drift.fng", 0, 0, 0, 0),
        ("2PHudTop_DRIFT.fng", 0, 0, 0, 0),
        ("UI_PerformanceDyno_MAIN.fng", 2, 0, 1, 2),
        ("UI_PerformanceTuning_Master.fng", 2, 0, 1, 2),
        ("UI_PerformanceTuning_Sliders.fng", 27, 0, 0, 40),
        ("UI_PerformanceTuning_Setting.fng", 1, 0, 1, 2),
        ("UI_PerformanceDyno_Chart.fng", 1, 0, 0, 0),
        ("UI_PerformanceDyno_Results.fng", 0, 0, 0, 0),
    ];

    fn pinned() -> Vec<(&'static str, Package)> {
        let names = PINS.iter().map(|pin| pin.0.to_string()).collect::<Vec<_>>();
        packages_named(ROOT, &names)
    }

    #[test]
    fn the_census_is_pinned() {
        let packages = pinned();
        if packages.is_empty() {
            return;
        }
        assert_eq!(packages.len(), PINS.len(), "every pinned package found");
        let mut totals = [0; 4];
        let mut levels = [0; 2];
        for (_, package) in &packages {
            let pin = PINS
                .iter()
                .find(|pin| pin.0.eq_ignore_ascii_case(&package.name))
                .expect("pinned");
            let census = census(package);
            let extra = census.rows.iter().filter(|row| row.port_extra).count();
            let found = (
                extra,
                census.rows.len() - extra,
                census.init_movers.len(),
                census.rest_movers.len(),
            );
            assert_eq!(found, (pin.1, pin.2, pin.3, pin.4), "{}", package.name);
            for (total, n) in totals.iter_mut().zip([found.0, found.1, found.2, found.3]) {
                *total += n;
            }
            for (level, movers) in levels
                .iter_mut()
                .zip([&census.init_movers, &census.rest_movers])
            {
                *level += movers.iter().filter(|mover| mover.level_only()).count();
            }
        }
        assert_eq!(totals, [465, 12, 36, 235]);
        assert_eq!(levels, [26, 180], "moved only in level");
    }

    /// A level alone is a move: Race Stats' ten value strings
    /// (`OPTION_DATA_1` to `_10`) rest at z 100, lifted from their `Init`'s 1
    /// by the open broadcast's `FADEIN` with their colour unchanged, so they
    /// sort under what their `Init` drew them over (`0x51B850`, highest
    /// first).
    #[test]
    fn a_level_alone_is_counted() {
        let packages = packages_named(ROOT, &["UI_PostRaceStats.fng".to_string()]);
        let Some((_, stats)) = packages.first() else {
            return;
        };
        let census = census(stats);
        let data = (1..=10)
            .map(|n| stats.named(&format!("OPTION_DATA_{n}"))[0])
            .collect::<Vec<_>>();
        let lifted = census
            .rest_movers
            .iter()
            .filter(|mover| data.contains(&mover.index))
            .collect::<Vec<_>>();
        assert_eq!(lifted.len(), 10);
        for mover in lifted {
            let object = &stats.objects[mover.index];
            assert!(mover.level_only(), "{:08X}", object.guid);
            assert_eq!((mover.init[2], mover.rest[2]), (1.0, 100.0));
            assert_eq!(object.rest_words[..4], object.init_words[..4]);
            let walks = &census.rests[mover.index].walks;
            assert_eq!(
                walks.last().map(|(message, walk)| (*message, walk.clone())),
                Some((0xBDFD_2DF9, vec![feng::feng_hash("FADEIN")]))
            );
        }
        assert_eq!(census.rest_movers.len(), 10);
        assert!(census.init_movers.is_empty());
    }

    /// A script that zeroes the alpha moves nothing (`0x541DB0`'s gate):
    /// every master the screens' code reads whose `Init` chains (to `HIDE`
    /// or `HIDDEN`) is hidden by its chain, and every one resting hidden
    /// rests where its `Init` put it (words 4 to 16). The ones shown at rest
    /// are the masters with no chain (the icon screens' `OPTION_MASTER`,
    /// the track select's `ICON_MASTER`, whose open `FADEIN` lifts its
    /// level) and the World Map's `MINI_MASTER`, which its open `FADEIN`
    /// shows again at 180.
    #[test]
    fn a_script_that_hides_moves_nothing() {
        let packages = pinned();
        if packages.is_empty() {
            return;
        }
        const NAMES: [&str; 9] = [
            "CATEGORY_MASTER",
            "DATA_MASTER",
            "ICON_MASTER",
            "LOCK_MASTER",
            "MINI_MASTER",
            "OPTION_MASTER",
            "POSITION_MASTER",
            "TIME_MASTER",
            "TITLE_MASTER",
        ];
        let masters = NAMES.map(feng::feng_hash);
        let (mut hidden, mut chained) = (0, 0);
        let mut shown = Vec::new();
        for (_, package) in &packages {
            let after_init = package.settle_init();
            for (index, object) in package.objects.iter().enumerate() {
                let Some(at) = masters.iter().position(|&hash| hash == object.hash) else {
                    continue;
                };
                let name = format!("{} {}", package.name, NAMES[at]);
                let init = object.script(feng::SCRIPT_INIT).expect("Init");
                if init.chain.is_some() {
                    chained += 1;
                    assert_eq!(after_init[index].words[3], 0, "{name}: its chain hides it");
                }
                if object.rest_words[3] == 0 {
                    hidden += 1;
                    assert_eq!(object.rest_words[4..17], object.init_words[4..17], "{name}");
                } else {
                    shown.push(format!("{name} {}", object.rest_words[3]));
                }
            }
        }
        // The research's 45 templates; the 46th chained master is the
        // World Map's MINI_MASTER, which the open's FADEIN shows again.
        assert_eq!((hidden, chained), (45, 46));
        let options = [
            "UI_CareerCrib",
            "UI_CribRewardOptionsMain",
            "UI_StartCareer",
            "UI_Main",
            "UI_OptionsMain",
            "UI_QRModeSelect",
            "UI_ChoosePerformanceCategory",
            "UI_ChoosePaintCategory",
            "UI_Paint",
            "UI_ChooseVinylLayer",
            "UI_Rims_Browser",
            "UI_ChooseRimBrand",
            "UI_DecalMain",
            "UI_ICEMAIN",
            "UI_ProfileManager",
        ];
        let mut expected = options
            .iter()
            .map(|package| format!("{package}.fng OPTION_MASTER 255"))
            .chain([
                "UI_CareerWorldMap.fng MINI_MASTER 180".to_string(),
                "UI_QRTrackSelect.fng ICON_MASTER 255".to_string(),
            ])
            .collect::<Vec<_>>();
        expected.sort();
        shown.sort();
        assert_eq!(
            shown, expected,
            "the masters with no chain, and the one opened"
        );
    }
}
