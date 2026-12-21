//! The runtime's options: every menu setting and pad binding off its
//! default, as plain `key=value` lines at [`SETTINGS_PATH`], the options half
//! of the original's profile (block 3 and the controller maps). The cars and
//! where they were are the game's save (`savegame`). Unprotected on purpose,
//! so a line can be read and edited by hand; the original's profile is a
//! checksummed binary (`tools/research-run44/SAVES.md`), and this is not
//! that.
//!
//! What is kept is only what differs from the defaults, so a default that
//! changes in a later build reaches a card that never touched it. A line the
//! build does not know is left out and counted, never guessed at.
//!
//! The one line kept at its default is the Language row's (ours): it is
//! the first start's answer, and a file without it has the question asked
//! (`front_end_menu::Screen::Language`).
//!
//! A file without the [`OPTIONS_CURVE`] line was written before Audio's
//! volumes went through the mix maps' MasterVol (N35, N70); it is carried
//! over as it is read ([`migrate`], ours), and the next write marks it.
//!
//! The bindings are the exception to a default reaching a card: a file
//! without the layout's mark (`bind.layout=ps2`, [`LAYOUT_MARK`]) was
//! written before the PS2 layout became the default (2026-12-11), and its
//! lines are read against the runtime's earlier buttons
//! ([`Bindings::legacy`]), so a player keeps the controls they had until
//! Reset to Default (the Author's request). The next write marks it, its
//! lines then against the PS2 layout's, the same bindings.

use crate::pad_bindings::{Bindings, LAYOUT_MARK};
use crate::pause_menu::{Key, Settings};

/// Beside the game's save, in `savegame::SAVE_DIR`.
pub const SETTINGS_PATH: &str = concat!(env!("NFSU2_DATA_ROOT"), "/save/settings.txt");
pub const VERSION: u32 = 1;
/// The marker of a file written on the options' curve (ours): Audio's
/// volumes inside the mix maps' channels, Master on MasterVol's curve, and
/// a Tire Volume of its own (N35, N70; the push's group 33).
pub const OPTIONS_CURVE: &str = "options_curve";

/// What a settings file held.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub settings: Vec<(Key, f32)>,
    pub bindings: Bindings,
    /// Lines left out: unknown, malformed, or from another version.
    pub refused: usize,
    /// Lines of settings a later build took away ([`RETIRED`]): read and
    /// dropped, not refused; the next write leaves them out.
    pub retired: usize,
    /// Carried onto the options' curve as it was read ([`migrate`]): the
    /// file had no [`OPTIONS_CURVE`] line, and wants writing again.
    pub migrated: bool,
    /// The EA Trax rows' line ([`TRAX`]), when the file held a whole one.
    pub trax: Option<String>,
}

/// The EA Trax screen's rows (`music_playlist::TraxOptions::to_line`),
/// written only when off the original's defaults.
pub const TRAX: &str = "trax";

/// The log names of the settings taken away by the Developer settings'
/// review (`tools/research-package/DEV_REVIEW-2026-12-09.md`): the
/// original's path always taken, a value baked or a switch hidden. A card's
/// file written before still holds their lines; they are read and dropped,
/// never refused, and the next write leaves them out.
pub const RETIRED: &[&str] = &[
    // The original's path kept, the switch gone.
    "vertex_light",
    "sound_effects",
    "camera_shake",
    "over_bright_afterglow",
    "skid_most",
    "drag_lanes",
    "preculler",
    "shop_reflection",
    "shop_car_reflection",
    "rain",
    "race_intros",
    "car_light_eye",
    "cutout_test",
    "mix_maps",
    "racers_lit",
    "traffic_driver",
    "traffic_detail",
    "far_rows",
    "reverb",
    "intro_mover",
    "world_one_pass",
    "beam_one_pass",
    "bloom_five",
    "bloom_level",
    "car_one_pass",
    "camera_world",
    "free_roam_racers",
    "boot_to_free_roam",
    "easy_racers",
    "career_stage",
    "launch_grip",
    "original_suspension",
    "original_ground",
    "engine_lock",
    "engine_own_speed",
    "tyres",
    "corner",
    "relax",
    "align",
    "yaw",
    "hold",
    "car_contact",
    "racer_world_contact",
    "original_wall_response",
    "wall_friction",
    "original_chassis",
    // Baked at the original's value, the row gone.
    "car_key",
    "car_lamps",
    "car_spec",
    "glass",
    "glow_size",
    "over_bright_strength",
    "authored",
    "ambient",
    "sound_skids",
    "sound_collisions",
    "sound_road",
    "sound_wind",
    "engine_force",
    "front_grip",
    "rear_grip",
    "front_spring",
    "rear_spring",
    "front_damping",
    "rear_damping",
    "downforce",
    // Hidden at its value, the row gone.
    "shop_focus",
    "handbrake_clutch",
    "legible_red",
    "hold_frame_rate",
    "rain_steps",
    "mix_limiter",
    "music_hardware_decode",
    "movie_hardware_decode",
    "racer_detail_fps",
    "headlights",
    "pool_lanes",
];

/// Player > Camera's line before its values took the original's order
/// (Close, Far, Super Far, Swivel, Bumper, Hood); now `drive_camera`.
pub const CAMERA_BEFORE: &str = "camera";

/// A `camera` line's value as the row's now ([`crate::pause_menu::CAMERA_LABELS`]:
/// Bumper, Hood, Close, Far, Super Far, Swivel).
pub fn camera_from_before(value: f32) -> f32 {
    match value.round() as i32 {
        0 => 2.0,
        2 => 4.0,
        3 => 5.0,
        4 => 0.0,
        5 => 1.0,
        _ => crate::pause_menu::CAMERA_FAR,
    }
}

fn key_from_log(text: &str) -> Option<Key> {
    Key::ALL.into_iter().find(|key| key.spec().log == text)
}

/// The file's text.
pub fn write(settings: &Settings, bindings: &Bindings) -> String {
    let mut out = String::new();
    out.push_str(concat!(
        "# ",
        env!("NFSU2_APP_NAME"),
        ": settings off their defaults and the pad's bindings.\n"
    ));
    out.push_str("# One key=value a line; delete a line to take its default back.\n");
    out.push_str(&format!("version={VERSION}\n"));
    out.push_str(&format!("{OPTIONS_CURVE}=1\n"));
    out.push_str(&format!("bind.{}={}\n", LAYOUT_MARK.0, LAYOUT_MARK.1));
    let language = settings.is_default(Key::Language).then_some(Key::Language);
    for key in settings.tuned().chain(language) {
        out.push_str(&format!(
            "setting.{}={}\n",
            key.spec().log,
            settings.get(key)
        ));
    }
    for line in bindings.lines() {
        out.push_str(&format!("bind.{line}\n"));
    }
    if let Some(line) = settings.trax() {
        out.push_str(&format!("{TRAX}={line}\n"));
    }
    out
}

/// Whether a file's settings hold the Language row's answer (the module's
/// note): without it the first start's question is asked.
pub fn language_chosen(saved: &Saved) -> bool {
    saved.settings.iter().any(|(key, _)| *key == Key::Language)
}

/// Reads a file's text. Bindings apply in the file's order, each as the menu
/// would have made it, so a pair swapped on the page comes back swapped,
/// against the PS2 layout's defaults where the file has [`LAYOUT_MARK`] and
/// the earlier buttons' where it has not (the module's note).
pub fn parse(text: &str) -> Saved {
    let mut saved = Saved {
        settings: Vec::new(),
        bindings: Bindings::default(),
        refused: 0,
        retired: 0,
        migrated: false,
        trax: None,
    };
    let mut version_ok = false;
    let mut curve = false;
    let mut layout = false;
    let mut bind_lines: Vec<(&str, &str)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            saved.refused += 1;
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key == "version" {
            version_ok = value.parse::<u32>().ok() == Some(VERSION);
            continue;
        }
        if !version_ok {
            saved.refused += 1;
            continue;
        }
        if key == OPTIONS_CURVE {
            curve = value == "1";
            continue;
        }
        let taken = if let Some(name) = key.strip_prefix("setting.") {
            match (key_from_log(name), value.parse::<f32>()) {
                (Some(key), Ok(number)) if number.is_finite() => {
                    saved.settings.push((key, number));
                    true
                }
                (None, Ok(number)) if name == CAMERA_BEFORE => {
                    saved
                        .settings
                        .push((Key::CameraView, camera_from_before(number)));
                    true
                }
                (None, Ok(number)) if name == "traffic" => {
                    saved
                        .settings
                        .push((Key::Traffic, if number < 0.5 { 1.0 } else { 0.0 }));
                    true
                }
                (None, _) if RETIRED.contains(&name) => {
                    saved.retired += 1;
                    true
                }
                _ => false,
            }
        } else if let Some(name) = key.strip_prefix("bind.") {
            if (name, value) == LAYOUT_MARK {
                layout = true;
            } else {
                // Read once the file's layout is known, below.
                bind_lines.push((name, value));
            }
            true
        } else if key == TRAX {
            // Every song once, each flag 0 to 3, or none of it.
            let whole = crate::music_playlist::TraxOptions::from_line(value).is_some();
            if whole {
                saved.trax = Some(value.to_string());
            }
            whole
        } else {
            false
        };
        if !taken {
            saved.refused += 1;
        }
    }
    if version_ok && !layout {
        saved.bindings = Bindings::legacy();
    }
    for (name, value) in bind_lines {
        if !saved.bindings.apply_line(name, value) {
            saved.refused += 1;
        }
    }
    if version_ok && !curve {
        migrate(&mut saved);
    }
    // A public build has no Developer pages: their settings stay at their
    // defaults and the developer's bindings unbound, whatever the file says.
    if cfg!(feature = "public") {
        let before = saved.settings.len();
        saved
            .settings
            .retain(|(key, _)| !crate::pause_menu::Page::developer_only(*key));
        saved.refused += before - saved.settings.len();
        saved.bindings.clear_developer();
    }
    saved
}

/// Engine Volume's default before the options' curve: the engine port's
/// 24,000 of 32,768, 73.24 (ours, `engine_audio::VOLUME_DEFAULT` until the
/// push's group 33). A file written at it holds no line for it, since only
/// what is off a default is kept.
pub const OLDER_ENGINE_DEFAULT: f32 = 100.0 * 24_000.0 / 32_768.0;

/// An older file's volumes carried onto the options' curve (ours), so each
/// option keeps its level in the sounds it still moves. Before, Master and
/// Sound Effects Volume multiplied the effects' bus straight, Master and
/// Engine Volume the engines (the player's and the racers'), Master the
/// music's tap, and the channels were the mix maps' at full options. Now
/// every option is inside the channels (`0x471970`), and nothing after:
/// - Sound Effects and Engine are straight in theirs (N35's 1,541 of 6,157
///   at Effects 0.25; the engine's channel likewise), so a saved one stays;
/// - Engine Volume at the old default has no line, and the default is now
///   the original's 100: the old one is written in
///   ([`OLDER_ENGINE_DEFAULT`]), so the engine is not lifted 2.7 dB;
/// - Master is on MasterVol's curve: it moves to the master that curve
///   hears as the old one ([`crate::mix_sources::master_for`]);
/// - Tire Volume is new: the old Sound Effects Volume, which the tyres'
///   sounds were under.
///
/// What no value can keep, as the original's maps and code have it (the
/// levels pinned by `mix_wiring`'s
/// `an_older_files_levels_move_only_where_the_maps_reroute`; the dB at
/// Effects 25 and Engine 73.24, a tester's file):
/// - the sounds the maps put under another option: gear changes, turbo and
///   spark chatter from Sound Effects to Engine (+9.3 dB), the racers'
///   engines from Engine to Sound Effects (-9.3 dB), the ambience from no
///   option (the music's tap) to Sound Effects (-12 dB, with its duck
///   under Engine -10.5 dB);
/// - the maps' ducks, which rise as their option falls: the player's
///   engine under Tire (+2.3 dB at 25), the game music, the ambience, the
///   road's channels 6 and 7 and the rain under Engine (+0.5, +1.5, +4.1
///   and +2.0 dB at 73.24);
/// - Master where it is read straight, as the original's: the movies
///   (`movie_player::volume`, `0x525E10`) and the lanes that carry the
///   effects volume (`mix_sources::sfx_volume`: traffic's engine lane 3,
///   `0x462240`; a collision's level, `0x461B60`; a woosh's export 7,
///   `0x461F00`) hear a Master carried onto the curve louder (old 50 is
///   61.07: +1.7 dB). A full Master moves nothing.
pub fn migrate(saved: &mut Saved) {
    let find = |settings: &[(Key, f32)], key| settings.iter().position(|&(k, _)| k == key);
    if let Some(at) = find(&saved.settings, Key::MasterVolume) {
        let old = saved.settings[at].1 / 100.0;
        let master = 100.0 * crate::mix_sources::master_for(old);
        saved.settings[at].1 = (master * 100.0).round() / 100.0;
    }
    if find(&saved.settings, Key::EngineVolume).is_none() {
        saved
            .settings
            .push((Key::EngineVolume, OLDER_ENGINE_DEFAULT));
    }
    if find(&saved.settings, Key::TireVolume).is_none() {
        if let Some(at) = find(&saved.settings, Key::EffectsVolume) {
            let effects = saved.settings[at].1;
            saved.settings.push((Key::TireVolume, effects));
        }
    }
    saved.migrated = true;
}

/// Applies a file's settings over `settings`, whose defaults are already the
/// car's; returns how many took.
pub fn apply(saved: &Saved, settings: &mut Settings) -> usize {
    for &(key, value) in &saved.settings {
        settings.set(key, value);
    }
    if saved.trax.is_some() {
        settings.set_trax(saved.trax.clone());
    }
    saved.settings.len()
}

/// The actions bound off their defaults, every scheme's, for the run log.
pub fn bindings_summary(bindings: &Bindings) -> String {
    let changed = bindings.lines();
    if changed.is_empty() {
        return "defaults".to_string();
    }
    changed.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad_bindings::{Action, Chord, Input, MenuAction, Scheme};

    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn a_file_round_trips_what_is_off_its_default() {
        let mut settings = Settings::new();
        settings.set(Key::Emissive, 0.4);
        settings.set(Key::StickDeadZone, 12.0);
        let mut bindings = Bindings::default();
        bindings.bind(
            Scheme::Driving,
            Action::Nitrous,
            Chord::plain(Input::Square),
        );
        bindings.bind_menu(MenuAction::Accept, Chord::plain(Input::Circle));
        bindings.bind(
            Scheme::Drag,
            Action::ShiftUp,
            Chord::shifted(Input::Select, Input::Cross),
        );
        let text = write(&settings, &bindings);
        let saved = parse(&text);
        assert_eq!(saved.refused, 0, "{text}");
        assert_eq!(saved.bindings, bindings);
        let mut restored = Settings::new();
        // The two and the Language row's, kept at its default.
        assert_eq!(apply(&saved, &mut restored), 3);
        assert!(language_chosen(&saved));
        assert!((restored.get(Key::Emissive) - 0.4).abs() < 1e-6);
        assert!((restored.get(Key::StickDeadZone) - 12.0).abs() < 1e-6);
    }

    /// A card's Player > Camera from before its values took the original's
    /// order (`camera`, Close, Far, Super Far, Swivel, Bumper, Hood) is read
    /// as the same camera in the new row (`drive_camera`: Bumper, Hood,
    /// Close, Far, Super Far, Swivel), and written back under the new name.
    #[test]
    fn an_older_camera_line_keeps_its_camera() {
        for (before, now) in [
            (0.0, 2.0),
            (1.0, 3.0),
            (2.0, 4.0),
            (3.0, 5.0),
            (4.0, 0.0),
            (5.0, 1.0),
        ] {
            let text = format!(
                "version=1
options_curve=1
setting.camera={before}
"
            );
            let saved = parse(&text);
            assert_eq!(saved.refused, 0);
            let mut settings = Settings::new();
            apply(&saved, &mut settings);
            assert_eq!(settings.get(Key::CameraView), now, "camera={before}");
            let written = write(&settings, &Bindings::default());
            assert!(!written.contains("setting.camera="), "{written}");
            if now != crate::pause_menu::CAMERA_FAR {
                assert!(written.contains(&format!("setting.drive_camera={now}")));
            }
        }
    }

    /// A controller's own bindings (`pad_bindings`, ours): written as its
    /// `bind.pad_<kind>` lines and read back into its set, the standard one
    /// untouched, so a reconnected controller has its mapping again.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn a_controllers_bindings_round_trip() {
        use crate::pad_bindings::Controller;
        let settings = Settings::new();
        let mut bindings = Bindings::default();
        bindings.set_controller(Some(Controller::Ds4));
        bindings.bind(Scheme::Driving, Action::Throttle, Chord::plain(Input::R2));
        bindings.bind(Scheme::Driving, Action::Camera, Chord::plain(Input::R3));
        bindings.set_controller(None);
        let text = write(&settings, &bindings);
        assert!(text.contains("bind.pad_ds4=own"), "{text}");
        assert!(text.contains("bind.pad_ds4.throttle=r2"), "{text}");
        let mut saved = parse(&text);
        assert_eq!(saved.refused, 0, "{text}");
        assert_eq!(saved.bindings, bindings);
        assert_eq!(
            saved.bindings.chord(Scheme::Driving, Action::Throttle),
            Some(Chord::plain(Input::Cross))
        );
        saved.bindings.set_controller(Some(Controller::Ds4));
        assert_eq!(
            saved.bindings.chord(Scheme::Driving, Action::Camera),
            Some(Chord::plain(Input::R3))
        );
    }

    /// A card's file from before the PS2 layout (no `bind.layout=ps2`)
    /// keeps its bindings: none written is the earlier buttons, a line the
    /// earlier buttons with it moved; written again it carries the mark and
    /// reads back the same. A new file, or a marked one, is the PS2's.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn an_older_files_bindings_keep_their_buttons() {
        use crate::pad_bindings::RightStick;
        let untouched = parse("version=1\noptions_curve=1\nsetting.stick_dead=12\n");
        assert_eq!(untouched.refused, 0);
        assert_eq!(untouched.bindings, Bindings::legacy());
        assert_eq!(
            untouched.bindings.chord(Scheme::Driving, Action::Throttle),
            Some(Chord::plain(Input::R))
        );
        assert_eq!(
            untouched.bindings.right_stick(Scheme::Driving),
            RightStick::Look
        );
        let moved = parse("version=1\noptions_curve=1\nbind.nitrous=square\n");
        assert_eq!(moved.refused, 0);
        let mut expected = Bindings::legacy();
        expected.bind(
            Scheme::Driving,
            Action::Nitrous,
            Chord::plain(Input::Square),
        );
        assert_eq!(moved.bindings, expected);
        // Written again: marked, its lines against the PS2's, the same.
        let text = write(&Settings::new(), &moved.bindings);
        assert!(text.contains("\nbind.layout=ps2\n"), "{text}");
        let again = parse(&text);
        assert_eq!(again.refused, 0, "{text}");
        for scheme in [Scheme::Driving, Scheme::Drag] {
            for action in Action::ALL {
                assert_eq!(
                    again.bindings.chord(scheme, action),
                    moved.bindings.chord(scheme, action),
                    "{action:?}"
                );
            }
            assert_eq!(again.bindings.right_stick(scheme), RightStick::Look);
        }
        assert_eq!(write(&Settings::new(), &again.bindings), text);
        // Marked with nothing moved: the PS2's.
        let fresh = parse("version=1\noptions_curve=1\nbind.layout=ps2\n");
        assert_eq!(fresh.bindings, Bindings::default());
        assert_eq!(
            fresh.bindings.chord(Scheme::Driving, Action::Throttle),
            Some(Chord::plain(Input::Cross))
        );
    }

    /// The EA Trax rows: written off their defaults and read back whole; a
    /// line missing a song or holding a fifth flag refused, the defaults
    /// standing.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn the_trax_rows_round_trip() {
        use crate::music_playlist::TraxOptions;
        let mut options = TraxOptions::default();
        options.cycle(0, true);
        assert!(options.move_row(0, true));
        let mut settings = Settings::new();
        assert!(!write(&settings, &Bindings::default()).contains("trax="));
        settings.set_trax(Some(options.to_line()));
        let text = write(&settings, &Bindings::default());
        let saved = parse(&text);
        assert_eq!(saved.refused, 0, "{text}");
        let mut restored = Settings::new();
        apply(&saved, &mut restored);
        assert_eq!(restored.trax(), Some(options.to_line().as_str()));
        assert_eq!(
            TraxOptions::from_line(restored.trax().unwrap()),
            Some(options.rows.clone())
        );
        let short = parse("version=1\noptions_curve=1\ntrax=0:1,1:2\n");
        assert_eq!((short.refused, short.trax), (1, None));
        let flag = options.to_line().replacen(":1", ":4", 1);
        assert_eq!(parse(&format!("version=1\ntrax={flag}\n")).trax, None);
    }

    /// The Language row's line is written at its default too, and read
    /// back; a file without it asks the first start's question.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn the_language_is_always_written() {
        let mut settings = Settings::new();
        let text = write(&settings, &Bindings::default());
        assert_eq!(text.matches("setting.language=").count(), 1, "{text}");
        settings.set(Key::Language, 8.0);
        let text = write(&settings, &Bindings::default());
        assert_eq!(text.matches("setting.language=").count(), 1, "{text}");
        let saved = parse(&text);
        assert_eq!(saved.refused, 0);
        let mut restored = Settings::new();
        apply(&saved, &mut restored);
        assert_eq!(restored.language(), crate::language::Language::Korean);
        assert!(!language_chosen(&parse("version=1\noptions_curve=1\n")));
    }

    /// A card's file from before the review holds lines for settings taken
    /// away: each is read and dropped, never refused, the settings beside it
    /// still taken, and the next write leaves them out.
    #[test]
    fn a_retired_settings_line_is_dropped_without_a_refusal() {
        let mut text = String::from("version=1\noptions_curve=1\nsetting.stick_dead=12\n");
        for name in RETIRED {
            text.push_str(&format!("setting.{name}=0\n"));
        }
        let saved = parse(&text);
        assert_eq!(saved.refused, 0, "{text}");
        assert_eq!(saved.retired, RETIRED.len());
        assert_eq!(saved.settings, vec![(Key::StickDeadZone, 12.0)]);
        let mut settings = Settings::new();
        apply(&saved, &mut settings);
        let written = write(&settings, &Bindings::default());
        for name in RETIRED {
            assert!(!written.contains(&format!("setting.{name}=")), "{name}");
            // No setting the build has still logs under a retired name.
            assert!(key_from_log(name).is_none(), "{name} is a setting's name");
        }
        assert!(written.contains("setting.stick_dead=12\n"), "{written}");
    }

    /// Line 8: the Traffic switch's old line read as the count's row, Off
    /// as 0 cars and On as the original's count.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn the_old_traffic_switch_reads_as_its_count() {
        for (line, count) in [("0", Some(0)), ("1", None)] {
            let saved = parse(&format!(
                "version=1\noptions_curve=1\nsetting.traffic={line}\n"
            ));
            assert_eq!(saved.refused, 0);
            let mut settings = Settings::new();
            apply(&saved, &mut settings);
            assert_eq!(settings.traffic_count(), count, "{line}");
        }
    }

    #[test]
    fn a_line_it_does_not_know_is_left_out_and_counted() {
        let saved = parse(
            "version=1\noptions_curve=1\nsetting.warp_speed=9\nbind.nitrous=start\nsetting.emissive=abc\nhello\ncar=240SX\n",
        );
        assert_eq!(saved.refused, 5);
        assert!(saved.settings.is_empty());
        assert!(!saved.migrated);
        // Another version's file is refused whole.
        let other = parse("version=99\nsetting.emissive=0.5\n");
        assert_eq!(other.refused, 1);
        assert!(other.settings.is_empty());
        assert!(!other.migrated);
    }

    /// An older file (no marker) is carried onto the options' curve once:
    /// Master Volume to the master its curve hears as the old one, Tire
    /// Volume the old Sound Effects Volume, Engine and Effects as they were;
    /// its write carries the marker, and reading that changes nothing more.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn an_older_file_is_carried_onto_the_options_curve_once() {
        let old = "version=1\nsetting.master_volume=50\nsetting.effects_volume=25\n\
                   setting.engine_volume=23.24\nsetting.emissive=0.4\n";
        let saved = parse(old);
        assert!(saved.migrated);
        assert_eq!(saved.refused, 0);
        let mut settings = Settings::new();
        apply(&saved, &mut settings);
        let master = settings.get(Key::MasterVolume) / 100.0;
        let heard = crate::mix_sources::option_scale(master, 1.0);
        assert!((heard - 0.5).abs() < 2e-3, "{master}: {heard}");
        assert!(master > 0.55, "{master}");
        assert_eq!(settings.get(Key::EffectsVolume), 25.0);
        assert_eq!(settings.get(Key::TireVolume), 25.0);
        assert_eq!(settings.get(Key::EngineVolume), 23.24);
        assert!((settings.get(Key::Emissive) - 0.4).abs() < 1e-6);
        let text = write(&settings, &Bindings::default());
        assert!(text.contains(&format!("\n{OPTIONS_CURVE}=1\n")), "{text}");
        let again = parse(&text);
        assert!(!again.migrated);
        assert_eq!(again.refused, 0);
        let mut restored = Settings::new();
        apply(&again, &mut restored);
        for key in Key::ALL {
            assert_eq!(restored.get(key), settings.get(key), "{key:?}");
        }
        assert_eq!(write(&restored, &Bindings::default()), text);
        // A marked file keeps what it says, with no Tire Volume line its
        // default.
        let marked = parse(&format!(
            "version=1\n{OPTIONS_CURVE}=1\nsetting.master_volume=50\nsetting.effects_volume=25\n"
        ));
        assert!(!marked.migrated);
        let mut kept = Settings::new();
        apply(&marked, &mut kept);
        assert_eq!(kept.get(Key::MasterVolume), 50.0);
        assert_eq!(kept.get(Key::TireVolume), 100.0);
        assert_eq!(kept.get(Key::EngineVolume), 100.0);
        // An older file at full Master and Effects gains its marker and the
        // old Engine default it held no line for; a fresh start is the
        // original's 1.0 everywhere but Menu Music, Engine included.
        let full = parse("version=1\nsetting.emissive=0.4\n");
        assert!(full.migrated);
        assert_eq!(
            full.settings,
            vec![
                (Key::Emissive, 0.4),
                (Key::EngineVolume, OLDER_ENGINE_DEFAULT)
            ]
        );
        let fresh = Settings::new();
        assert_eq!(fresh.get(Key::EngineVolume), 100.0);
        assert_eq!(fresh.get(Key::TireVolume), 100.0);
        assert!(write(&fresh, &Bindings::default()).contains(OPTIONS_CURVE));
    }

    /// A tester's file before the options' curve (runlogs 0204 to 0214):
    /// Engine Volume stepped back to the old default in run 0200, so no
    /// line for it, Sound Effects 25 and Master full. It keeps the engine
    /// at the old default, 73.24, not the new 100; Tire Volume is 25 and
    /// Master stays full; written again, the Engine line is in the file.
    #[test]
    fn an_older_file_at_the_old_engine_default_keeps_it() {
        let old = "version=1\nsetting.effects_volume=25\nsetting.speech_volume=55\n\
                   setting.menu_music_volume=45\nsetting.game_music_volume=45\n\
                   setting.sound_skids=42\nsetting.sound_road=15\n";
        let saved = parse(old);
        assert!(saved.migrated);
        assert_eq!(saved.refused, 0);
        let mut settings = Settings::new();
        apply(&saved, &mut settings);
        assert_eq!(settings.get(Key::EngineVolume), OLDER_ENGINE_DEFAULT);
        assert!((OLDER_ENGINE_DEFAULT - 73.24).abs() < 0.01);
        assert_eq!(settings.get(Key::TireVolume), 25.0);
        assert_eq!(settings.get(Key::EffectsVolume), 25.0);
        assert_eq!(settings.get(Key::MasterVolume), 100.0);
        // Skids and Road Noise baked at 100: their lines dropped.
        assert_eq!(saved.retired, 2);
        let volumes = settings.volumes();
        assert_eq!(volumes[0], 1.0);
        assert!((volumes[5] - 24_000.0 / 32_768.0).abs() < 1e-6);
        let text = write(&settings, &Bindings::default());
        assert!(text.contains("\nsetting.engine_volume=73.24"), "{text}");
        let again = parse(&text);
        assert!(!again.migrated);
        let mut restored = Settings::new();
        apply(&again, &mut restored);
        assert_eq!(restored.get(Key::EngineVolume), OLDER_ENGINE_DEFAULT);
        assert_eq!(write(&restored, &Bindings::default()), text);
    }

    /// A public build: Options opens no Developer, a setting only
    /// Developer sets stays at its default whatever the file says, and the
    /// developer's bindings are neither offered nor read.
    #[cfg(feature = "public")]
    #[test]
    fn a_public_build_reads_no_developer_setting() {
        use crate::pad_bindings::{Action, Scheme, OFFERED};
        use crate::pause_menu::{Entry, Page};
        assert!(!Page::Options
            .entries()
            .iter()
            .any(|entry| matches!(entry, Entry::Open(Page::Developer))));
        let developer = Key::ALL
            .into_iter()
            .find(|&key| Page::developer_only(key))
            .expect("a Developer setting");
        assert!(!Page::developer_only(Key::Language));
        let mut settings = Settings::default();
        settings.set(developer, 1.0 - settings.get(developer).min(1.0));
        settings.set(Key::Language, 2.0);
        let mut bindings = Bindings::default();
        bindings.bind(
            Scheme::Driving,
            Action::Mark,
            crate::pad_bindings::Chord::shifted(
                crate::pad_bindings::Input::Select,
                crate::pad_bindings::Input::Square,
            ),
        );
        let text = write(&settings, &bindings);
        assert!(text.contains(&format!("setting.{}=", developer.spec().log)));
        let saved = parse(&text);
        assert!(saved.settings.iter().all(|(key, _)| *key != developer));
        assert!(saved.settings.iter().any(|(key, _)| *key == Key::Language));
        assert!(OFFERED.iter().all(|action| !action.developer()));
        for action in [Action::Mark, Action::Overlay, Action::DevView] {
            assert_eq!(saved.bindings.chord(Scheme::Driving, action), None);
        }
    }
}
