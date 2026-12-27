//! The original's Options pages as the port's rows hold them: each row's
//! language label and its values' (`LANGUAGES/English.bin` through
//! `Labels.bin`'s names), its default on a new profile (the options
//! object's `0x5025B0`, the profile's reset `0x515AA0`), and the rows that
//! step round at their ends. The tests read the original's files and its
//! reference executable (`SPEED2.EXE`, logic and compiled
//! constants), so a label, a default or a row's step taken by eye fails.
//!
//! Addresses are virtual addresses in `SPEED2.EXE`; the options
//! object is the profile's `+0x24`, `0x83AA04` (`tools/research-run44/
//! MENUS.md` 2, `tools/research-next/N70_OPTIONS.md`).
//!
//! **The rows in the language shown.** Each of the original's rows writes
//! its label and its value by language hash (`0x50C900` on the row's
//! `+0x2C` and `+0x30`: Jump Camera's `0x49ADC0`, Career Difficulty's
//! `0x49AF70`), so they read in the language chosen. [`label`] and
//! [`value_words`] give the same strings out of the language's file; the
//! port's own rows keep their English where the original has no string
//! ([`OWN_VALUE_LABELS`] where it has), and the Developer pages stay in
//! English. The original fits nothing: every `OPTION_NAME_` and
//! `OPTION_DATA_` string in `UI_Options.fng` and `UI_PauseOptions.fng`
//! has no maximum width (`Sw` 0: no wrap, `0x51C110`), the name left-set
//! and the value centred in its box, and the only scale a language puts on
//! a string is Korean's and Chinese's 1.6 on the 38-point font
//! (`0x536F60`), which these rows are not in. A long label runs on in one
//! line, as on the PC.

use crate::language::{Language, Strings};
use crate::pause_menu::{Key, Kind, Page};

/// Every row of the original's Audio, Gameplay, Player and Display pages
/// the port shows, by its label (`OPT_*`; Feedback the PC's
/// `MU_PAUSE_VIBRATION_PC`, Save `SAVELOAD_SAVEPOINT`).
pub const ROW_LABELS: [(Key, &str); 43] = [
    // Audio (`0x4C3370`, `0x4B6E60`).
    (Key::MasterVolume, "OPT_AUDIO_MASTER_VOL"),
    (Key::MenuMusicVolume, "OPT_AUDIO_FE_MUSIC_VOL"),
    (Key::GameMusicVolume, "OPT_AUDIO_IG_MUSIC_VOL"),
    (Key::SpeechVolume, "OPT_AUDIO_SPEECH_VOL"),
    (Key::EffectsVolume, "OPT_AUDIO_SFX_VOL"),
    (Key::TireVolume, "OPT_AUDIO_TIRE_VOL"),
    (Key::EngineVolume, "OPT_AUDIO_ENGINE_VOL"),
    (Key::AudioMode, "OPT_AUDIO_MODE"),
    // Gameplay (`0x4C38F0`, `0x4B7310`).
    (Key::CareerDifficulty, "OPT_CAREER_DIFFICULTY"),
    (Key::JumpCamera, "OPT_GAMEPLAY_JUMP_CAMS"),
    (Key::RearviewMirror, "OPT_GAMEPLAY_REARVIEW"),
    (Key::SpeedUnits, "OPT_GAMEPLAY_SPEEDO_UNITS"),
    (Key::MapMode, "OPT_GAMEPLAY_EXPLORING_MINIMAP"),
    (Key::RaceMapMode, "OPT_GAMEPLAY_RACING_MINIMAP"),
    (Key::SaveMode, "SAVELOAD_SAVEPOINT"),
    // Player (`0x4C4740`, `0x4B7CD0`).
    (Key::Transmission, "OPT_PLAYER_TRANSMISSION"),
    (Key::StabilityControl, "OPT_PLAYER_HANDLING"),
    (Key::CameraView, "OPT_PLAYER_DRIVE_CAMERA"),
    (Key::Feedback, "MU_PAUSE_VIBRATION_PC"),
    (Key::Gauges, "OPT_PLAYER_GAUGES"),
    (Key::RacePosition, "OPT_PLAYER_POSITION"),
    (Key::LapInfo, "OPT_PLAYER_LAP_INFO"),
    (Key::SplitTime, "OPT_PLAYER_SPLIT_TIME_TYPE"),
    (Key::Leaderboard, "OPT_GAMEPLAY_LEADERBOARD"),
    (Key::Score, "OPT_PLAYER_SCORE"),
    (Key::AskForTransmission, "OPT_PLAYER_PROMPT_FOR_TRANNY"),
    // LAN Options (`0x4B81A0`).
    (Key::ShowPlayerNames, "OPT_ONLINE_SHOW_NAMES"),
    (Key::BadConnectionWarning, "OL_OP_BADCONWARNING"),
    // Display's Customize Display Settings (`0x4B6510`).
    (Key::CarShadow, "OPT_CAR_SHADOW"),
    (Key::CarHeadlight, "OPT_CAR_HEADLIGHT"),
    (Key::Crowd, "OPT_SHOW_CROWD"),
    (Key::WorldDetail, "OPT_WORLD_DETAIL"),
    (Key::LightTrails, "OPT_LIGHT_TRAILS"),
    (Key::LampGlow, "OPT_LIGHT_GLOW"),
    (Key::ParticleSystem, "OPT_PARTICLE_SYSTEM"),
    (Key::MotionBlur, "OPT_MOTION_BLUR"),
    (Key::DepthOfField, "OPT_DEPTH_OF_FIELD"),
    (Key::RainTint, "OPT_TINTING"),
    (Key::HorizonFog, "OPT_HORIZON_FOG"),
    (Key::OverBright, "OPT_OVER_BRIGHT"),
    (Key::EnhancedContrast, "OPT_BLEACH_BY_PASS"),
    (Key::RainSplatter, "OPT_RAIN"),
    // The original's Full Screen Anti-Aliasing row's label (`0x49C1B3`)
    // on the port's multisampling row, which stands for it on the Vita.
    (Key::AntiAliasing, "OPT_FSAA"),
];

/// A row's language label, where the original has the row.
pub fn label_key(key: Key) -> Option<&'static str> {
    ROW_LABELS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|&(_, label)| label)
}

/// The values' labels of the original's rows of named values, in the
/// order the row holds them. Camera's sixth, Swivel, is the port's own.
pub const VALUE_LABELS: [(Key, &[&str]); 11] = [
    (
        Key::CareerDifficulty,
        &["SKILL_EASY", "SKILL_MEDIUM", "SKILL_HARD"],
    ),
    (
        Key::MapMode,
        &[
            "OFF",
            "OPT_GAMEPLAY_MINIMAP_STATIC",
            "OPT_GAMEPLAY_MINIMAP_ROTATE",
        ],
    ),
    (
        Key::RaceMapMode,
        &[
            "OFF",
            "OPT_GAMEPLAY_MINIMAP_STATIC",
            "OPT_GAMEPLAY_MINIMAP_ROTATE",
        ],
    ),
    (
        Key::SaveMode,
        &[
            "SAVELOAD_SAVEPOINT_OPTION_1",
            "SAVELOAD_SAVEPOINT_OPTION_2",
            "SAVELOAD_SAVEPOINT_OPTION_3",
        ],
    ),
    (Key::SpeedUnits, &["HUD_MPH", "HUD_KMH"]),
    (Key::Transmission, &["TRANS_TYPE_AUTO", "TRANS_TYPE_MANUAL"]),
    (Key::StabilityControl, &["ON", "OFF"]),
    (
        Key::CameraView,
        &[
            "OPT_PLAYER_CAM_BUMPER",
            "OPT_PLAYER_CAM_HOOD",
            "OPT_PLAYER_CAM_OUTSIDE_CLOSE",
            "OPT_PLAYER_CAM_OUTSIDE_FAR",
            "OPT_PLAYER_CAM_SUPER_FAR",
        ],
    ),
    (
        Key::SplitTime,
        &[
            "OPT_PLAYER_SPLIT_LEADER",
            "OPT_PLAYER_SPLIT_LAP_RECORD",
            "OPT_PLAYER_SPLIT_BEST_LAP",
            "OPT_PLAYER_SPLIT_LAST_LAP",
            "OFF",
        ],
    ),
    (
        Key::AudioMode,
        &["OPT_AUDIO_MODE_MONO", "OPT_AUDIO_MODE_STEREO"],
    ),
    (Key::Crowd, &["OFF", "ON"]),
];

/// A toggle's words, Off and On, by its value: the original's toggles set
/// `OFF` (`0xCCFA`) at 0 and `ON` (`0x63C`) at any other (Rearview
/// Mirror's `0x49AE40`: `neg; sbb; and 0xFFFF3942; add 0xCCFA`).
pub const TOGGLE_LABELS: [&str; 2] = ["OFF", "ON"];

/// The port's own rows whose values the original names elsewhere, value by
/// value: EA Trax Order, the order the EA GAMES TRAX screen names
/// (`JUKEBOX_INORDER`, `JUKEBOX_RANDOM`: `trax_screen`'s, `0x5241E0`), and
/// Full Screen Anti-Aliasing's Off; `None` keeps the port's word (2x, 4x).
pub const OWN_VALUE_LABELS: [(Key, &[Option<&str>]); 2] = [
    (
        Key::MusicOrder,
        &[Some("JUKEBOX_INORDER"), Some("JUKEBOX_RANDOM")],
    ),
    (Key::AntiAliasing, &[Some("OFF"), None, None]),
];

/// Whether `page`'s rows read in the language shown: every page but the
/// Developer pages, which stay in English (ours).
pub fn translated(page: Page) -> bool {
    !page.under_developer()
}

/// A row's label in the language `strings` holds: the original's string
/// for a row the original has ([`ROW_LABELS`]); `None` keeps the port's
/// English (the port's own rows, the Developer pages, a string missing).
pub fn label<'a>(page: Page, key: Key, strings: &'a Strings) -> Option<&'a str> {
    if !translated(page) {
        return None;
    }
    strings
        .label(label_key(key)?)
        .filter(|text| !text.is_empty())
}

/// A row's name as the page draws it. The original's row writes its
/// label by hash (`0x50C900` on the row's `+0x2C`, each row's update
/// pushing its `OPT_*`), so it reads nothing where a file lacks it; the
/// port's own rows and the Developer pages keep their English.
pub fn row_text(page: Page, key: Key, strings: &Strings) -> String {
    if translated(page) && label_key(key).is_some() {
        label(page, key, strings).unwrap_or_default().to_string()
    } else {
        key.spec().label.to_string()
    }
}

/// A value's words as the page draws them. The original's row writes a
/// named value by hash too (`0x50C900` on `+0x30`), nothing where a file
/// lacks it; a number, a port's own value (Camera's Swivel, 2x) and the
/// port's own rows and the Developer pages print as
/// [`crate::pause_menu::Settings::format_value`].
pub fn value_text(
    page: Page,
    key: Key,
    value: f32,
    strings: &Strings,
    settings: &crate::pause_menu::Settings,
) -> String {
    let canon = translated(page) && label_key(key).is_some();
    match value_words(page, key, value, strings) {
        Some(text) => text.to_string(),
        None if canon && value_label(key, value).is_some() => String::new(),
        None => settings.format_value(key, value),
    }
}

/// The language label of `key`'s `value` where the original names it: a
/// toggle's [`TOGGLE_LABELS`], a named row's [`VALUE_LABELS`], the port's
/// own rows' [`OWN_VALUE_LABELS`], the Language row's `LANG_*`; `None` for
/// a slider's number and the port's own words (Camera's Swivel, 2x).
pub fn value_label(key: Key, value: f32) -> Option<&'static str> {
    let index = value.round().max(0.0) as usize;
    match key.spec().kind {
        Kind::Toggle => Some(TOGGLE_LABELS[usize::from(value >= 0.5)]),
        Kind::Slider { .. } => None,
        Kind::Choice { .. } if key == Key::Language => Some(Language::from_choice(value).label()),
        Kind::Choice { .. } => VALUE_LABELS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|&(_, labels)| labels.get(index).copied())
            .or_else(|| {
                OWN_VALUE_LABELS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|&(_, labels)| labels.get(index).copied().flatten())
            })
            .flatten(),
    }
}

/// A value's words in the language `strings` holds ([`value_label`]);
/// `None` keeps the port's own (a number, Swivel, the Developer pages).
pub fn value_words<'a>(page: Page, key: Key, value: f32, strings: &'a Strings) -> Option<&'a str> {
    if !translated(page) {
        return None;
    }
    strings
        .label(value_label(key, value)?)
        .filter(|text| !text.is_empty())
}

/// The Controls page's name: `OPT_CONTROLLER`, the main menu's Controls
/// icon's (pushed at `0x4B6380`) and the controls screen's title
/// (`0x4ECFDD`). `OPT_CONTROLS` names nothing in the files.
pub const CONTROLS_LABEL: &str = "OPT_CONTROLLER";

/// Car Specialties among the garage's categories: `CUST_CATEGORY_INTERIORS`
/// (`0xC10D7979`, stored at `0x520ED3` by `0x520D60`), "Change Interiors /
/// Car Specialties". `CUST_CATEGORY_SPECIALTIES` names nothing.
pub const SPECIALTIES_LABEL: &str = "CUST_CATEGORY_INTERIORS";

/// Options > Controls' actions as the PC's own controls screen names them
/// (`PC_KEYS_*`, each pushed by its row's builder from `0x4AD104` and set
/// as a label, `0x50C900`): the binding pages' names in the language
/// shown. The port's own actions (Headlights, Test mark, Overlay,
/// Developer view) keep their English (`Action::own_name`).
pub const ACTION_LABELS: [(crate::pad_bindings::Action, &str); 15] = {
    use crate::pad_bindings::Action;
    [
        (Action::Throttle, "PC_KEYS_THROTTLE"),
        (Action::BackReverse, "PC_KEYS_BACK_REVERSE"),
        (Action::ShiftUp, "PC_KEYS_SHIFT_UP"),
        (Action::ShiftDown, "PC_KEYS_SHIFT_DOWN"),
        (Action::Handbrake, "PC_KEYS_E_BRAKE"),
        (Action::Nitrous, "PC_KEYS_NITROUS_BOOST"),
        (Action::Camera, "PC_KEYS_CHANGE_CAMERA"),
        (Action::LookBack, "PC_KEYS_LOOK_BACK"),
        (Action::Engage, "PC_KEYS_ENGAGE"),
        (Action::WorldMap, "PC_KEYS_WORLD_MAP"),
        (Action::ReadSms, "PC_KEYS_READ_SMS"),
        (Action::CareerStats, "PC_KEYS_CAREER_STATS"),
        (Action::ResetCar, "PC_KEYS_RESET"),
        (Action::HydraulicBounce, "PC_KEYS_HYDRAULIC_BOUNCE"),
        (Action::HydraulicPressure, "PC_KEYS_HYDRAULIC_PRESSURIZE"),
    ]
};

/// An action's name in the language `strings` holds: its label
/// ([`ACTION_LABELS`]), nothing where the file lacks it (every file holds
/// the fifteen); the port's own action's own name.
pub fn action_label(action: crate::pad_bindings::Action, strings: &Strings) -> &str {
    if let Some(own) = action.own_name() {
        return own;
    }
    let label = ACTION_LABELS
        .iter()
        .find(|(a, _)| *a == action)
        .map_or("", |(_, label)| label);
    strings.label(label).unwrap_or_default()
}

/// Gameplay > Save's step (`0x49B170`), its values 0 Autosave, 1 Prompt
/// and 2 Off (`0x844AD9` and `0x844AD8` set, `0x844AD8` alone, neither):
/// RIGHT Autosave, Prompt, Off and round, LEFT the other way; the step
/// onto Autosave only with a profile named (`0x502FE0` on the profile
/// `0x83A9E0`), else on past it, RIGHT from Off to Prompt and LEFT from
/// Prompt to Off.
pub fn save_step(value: f32, direction: i32, named: bool) -> f32 {
    let step = direction.signum();
    let next = (value.round() as i32 + step).rem_euclid(3);
    if next == 0 && !named {
        (next + step).rem_euclid(3) as f32
    } else {
        next as f32
    }
}

/// The session (`0x850078`) of two players' split screen: `0x54044C` sets
/// it where the players (`0x7FAA1C`) are 2.
pub const SPLIT_SCREEN_SESSION: u32 = 4;

/// Race Map Mode's last value (`0x49AFE0`): Static (1) in the split
/// screen's session, Rotate (2) in every other. The port has one player
/// and never runs that session, so its row steps through all three.
pub fn race_map_last(session: u32) -> u8 {
    if session == SPLIT_SCREEN_SESSION {
        1
    } else {
        2
    }
}

/// Where `0x5025B0` keeps each row in the options object (`0x83AA04`),
/// its width in bytes, and the port's value for the stored one: the
/// volumes 0 to 1 as 0 to 100, Jump Camera's 127.5 On.
pub const STORED: [(Key, u32, u8); 25] = [
    (Key::RearviewMirror, 0x14, 1),
    (Key::RaceMapMode, 0x17, 1),
    (Key::MapMode, 0x18, 1),
    (Key::JumpCamera, 0x1C, 4),
    (Key::MasterVolume, 0x24, 4),
    (Key::SpeechVolume, 0x28, 4),
    (Key::MenuMusicVolume, 0x2C, 4),
    (Key::GameMusicVolume, 0x30, 4),
    (Key::EffectsVolume, 0x34, 4),
    (Key::EngineVolume, 0x38, 4),
    (Key::TireVolume, 0x3C, 4),
    (Key::AudioMode, 0x4C, 4),
    (Key::MusicOrder, 0x54, 4),
    // The first player's block, `+0x60` (`0x83AA64`).
    (Key::Gauges, 0x60, 1),
    (Key::RacePosition, 0x61, 1),
    (Key::LapInfo, 0x62, 1),
    (Key::Score, 0x63, 1),
    (Key::Feedback, 0x64, 1),
    (Key::Leaderboard, 0x65, 1),
    (Key::AskForTransmission, 0x66, 1),
    (Key::CameraView, 0x70, 4),
    (Key::SplitTime, 0x74, 1),
    (Key::Transmission, 0x75, 1),
    (Key::StabilityControl, 0x76, 1),
    // Speedometer Units: `setne` on the language, `0x7F70D0` (below).
    (Key::SpeedUnits, 0x16, 1),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Strings;
    use crate::pause_menu::{Kind, Settings, Source};

    fn english() -> Option<Strings> {
        std::fs::read("../nfsu2/LANGUAGES/English.bin")
            .ok()
            .map(|bytes| Strings::parse(&bytes))
    }

    /// Every row the port shows of the original's pages carries the
    /// original's English label, and every value of its named rows the
    /// original's words in the original's order (Camera's Swivel aside).
    #[test]
    fn the_rows_and_their_values_are_the_originals_words() {
        let Some(strings) = english() else {
            return;
        };
        for (key, label) in ROW_LABELS {
            let want = strings.label(label).unwrap_or_else(|| panic!("{label}"));
            assert_eq!(key.spec().label, want, "{key:?}'s label, {label}");
            // The multisampling row is ours under the original's label.
            if key != Key::AntiAliasing {
                assert_ne!(key.spec().source, Source::Ours, "{key:?}");
            }
        }
        for (key, labels) in VALUE_LABELS {
            let words: Vec<&str> = labels
                .iter()
                .map(|label| strings.label(label).unwrap_or_else(|| panic!("{label}")))
                .collect();
            match key.spec().kind {
                Kind::Choice { labels: have } => {
                    assert_eq!(&have[..words.len()], &words[..], "{key:?}'s values");
                    if key == Key::CameraView {
                        assert_eq!(have[words.len()..], ["Swivel"], "ours after");
                    } else {
                        assert_eq!(have.len(), words.len(), "{key:?}");
                    }
                }
                Kind::Toggle => assert_eq!(words, ["Off", "On"], "{key:?}"),
                Kind::Slider { .. } => panic!("{key:?} is not a slider"),
            }
        }
    }

    /// The language file `language` names, widened as the front end reads
    /// it.
    fn wide(language: Language) -> Option<Strings> {
        std::fs::read(format!("../nfsu2/{}", language.file()))
            .ok()
            .map(|bytes| Strings::parse_wide(&bytes))
    }

    /// Every row's words read in every language the port offers, and in
    /// English as the port has always printed them; the Developer pages
    /// and the port's own rows keep their English.
    #[test]
    fn every_row_reads_in_the_language_shown() {
        use crate::car_materials::bstring_hash;
        use crate::language::OFFERED;
        use crate::pause_menu::Settings;
        let Some(english) = wide(Language::English) else {
            return;
        };
        let settings = Settings::new();
        let pages = [Page::Audio, Page::Display, Page::Gameplay, Page::Player];
        for language in OFFERED {
            let strings = wide(language).expect("the language's file");
            for (key, label) in ROW_LABELS {
                assert!(
                    strings.label(label).is_some_and(|t| !t.is_empty()),
                    "{language:?} {label}"
                );
                for page in pages {
                    assert_eq!(label_of(page, key, &strings), strings.label(label));
                }
                assert_eq!(super::label(Page::Streaming, key, &strings), None);
            }
            for key in Key::ALL {
                let count = match key.spec().kind {
                    Kind::Toggle => 2,
                    Kind::Choice { labels } => labels.len(),
                    Kind::Slider { .. } => 0,
                };
                for v in 0..count {
                    if let Some(name) = value_label(key, v as f32) {
                        assert!(
                            strings.label(name).is_some_and(|t| !t.is_empty()),
                            "{language:?} {key:?} {v}: {name}"
                        );
                    }
                }
            }
        }
        // English: the same words the port printed, the toggles' and the
        // named rows' and the EA Trax order's (`trax_screen`).
        for key in Key::ALL {
            if let Some(text) = super::label(Page::Gameplay, key, &english) {
                assert_eq!(text, key.spec().label, "{key:?}");
            }
            let count = match key.spec().kind {
                Kind::Toggle => 2,
                Kind::Choice { labels } => labels.len(),
                Kind::Slider { .. } => 0,
            };
            for v in 0..count {
                let value = v as f32;
                if key == Key::Language {
                    continue;
                }
                if let Some(text) = value_words(Page::Player, key, value, &english) {
                    assert_eq!(text, settings.format_value(key, value), "{key:?} {v}");
                }
            }
        }
        assert_eq!(
            bstring_hash("JUKEBOX_INORDER"),
            crate::trax_screen::SEQUENTIAL
        );
        assert_eq!(bstring_hash("JUKEBOX_RANDOM"), crate::trax_screen::RANDOM);
        // German reads German; Camera's Swivel and the numbers stay.
        let german = wide(Language::German).unwrap();
        assert_eq!(
            super::label(Page::Gameplay, Key::RearviewMirror, &german),
            german.label("OPT_GAMEPLAY_REARVIEW")
        );
        assert_ne!(
            super::label(Page::Gameplay, Key::RearviewMirror, &german),
            Some(Key::RearviewMirror.spec().label)
        );
        assert_eq!(
            value_words(Page::Gameplay, Key::RearviewMirror, 1.0, &german),
            german.label("ON")
        );
        assert_eq!(
            value_words(Page::Player, Key::CameraView, 5.0, &german),
            None
        );
        assert_eq!(
            value_words(Page::Audio, Key::MasterVolume, 50.0, &german),
            None
        );
        assert_eq!(super::label(Page::Display, Key::KeepAwake, &german), None);
        assert_eq!(
            value_words(Page::Gameplay, Key::Language, 2.0, &german),
            german.label("LANG_GERMAN")
        );
    }

    fn label_of<'a>(page: Page, key: Key, strings: &'a Strings) -> Option<&'a str> {
        super::label(page, key, strings)
    }

    /// The original fits nothing to the row: every `OPTION_NAME_` and
    /// `OPTION_DATA_` of both lists has no maximum width (no wrap,
    /// `0x51C110`), the name left-set and the value centred, none in the
    /// 38-point font that Korean and Chinese scale by 1.6 (`0x536F60`:
    /// `cmp [0x7F70D0], 8`, `9`, `[obj+0x24]` `0x9583AA1A`,
    /// `0x799360`).
    #[test]
    fn the_original_fits_nothing() {
        let names = [
            "UI_Options.fng".to_string(),
            "UI_PauseOptions.fng".to_string(),
        ];
        let found = crate::feng_census::packages_named("../nfsu2", &names);
        if found.is_empty() {
            return;
        }
        assert_eq!(found.len(), 2);
        let big = crate::feng::feng_hash("FONT_CONDUITMDITCTT38BI");
        assert_eq!(big, 0x9583_AA1A);
        for (_, package) in &found {
            let mut seen = 0;
            for n in 1..=crate::feng::list::SLOTS {
                for (prefix, justification) in [("OPTION_NAME_", 0), ("OPTION_DATA_", 1)] {
                    for index in package.named(&format!("{prefix}{n}")) {
                        let object = &package.objects[index];
                        assert_eq!(object.max_width, 0, "{} {prefix}{n}", package.name);
                        assert_eq!(object.justification, justification);
                        let font = object
                            .resource
                            .and_then(|r| package.font_hashes.get(r).copied());
                        assert_ne!(font, Some(big));
                        seen += 1;
                    }
                }
            }
            assert!(seen >= 2 * 11, "{}: {seen}", package.name);
        }
    }
}
