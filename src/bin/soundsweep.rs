//! Does every sound the port can raise exist in the original's files, and
//! sound? Item 38's sweep: every bank under `SOUND/` through the port's own
//! parser and decoder, every engine row's recordings and layer, every car's
//! banks at every level, every event the port raises driven through its own
//! mixer, every streamed effect, spoken line, song, ambience and movie
//! sound, and the scenarios that leave a loop running.
//!
//! Prints a line for each thing that is missing, silent, cut short, at full
//! scale, or steps at its loop; the counts of what was swept end each part.
//!
//! Usage:
//!   soundsweep <nfsu2 dir> [part ...]
//!
//! The parts, all of them with none named: `banks`, `engines`, `maps`,
//! `stops`, `cars`, `surfaces`, `world`, `patterns`, `frontend`, `streams`,
//! `speech`, `music`, `movies`, `leaks`, `busiest`.
#![allow(dead_code, unused_parens)]

#[path = "../accel_trans.rs"]
mod accel_trans;
#[path = "../aems.rs"]
mod aems;
#[path = "../aems_data.rs"]
mod aems_data;
#[path = "../ai_actions.rs"]
mod ai_actions;
#[path = "../ai_alternative.rs"]
mod ai_alternative;
#[path = "../ai_belt.rs"]
mod ai_belt;
#[path = "../ai_chase.rs"]
mod ai_chase;
#[path = "../ai_collection.rs"]
mod ai_collection;
#[path = "../ai_controller.rs"]
mod ai_controller;
#[path = "../ai_driver.rs"]
mod ai_driver;
#[path = "../ai_driver_tables.rs"]
mod ai_driver_tables;
#[path = "../ai_engine_sound.rs"]
mod ai_engine_sound;
#[path = "../ai_mellow.rs"]
mod ai_mellow;
#[path = "../ai_nitrous.rs"]
mod ai_nitrous;
#[path = "../ai_opponent_car.rs"]
mod ai_opponent_car;
#[path = "../ai_pace.rs"]
mod ai_pace;
#[path = "../ai_planner.rs"]
mod ai_planner;
#[path = "../ai_planner_tables.rs"]
mod ai_planner_tables;
#[path = "../ai_racer.rs"]
mod ai_racer;
#[path = "../ai_route.rs"]
mod ai_route;
#[path = "../ai_steering.rs"]
mod ai_steering;
#[path = "../ai_test_race.rs"]
mod ai_test_race;
#[path = "../boot_request.rs"]
mod boot_request;
#[path = "../car_aero.rs"]
mod car_aero;
#[path = "../car_audio.rs"]
mod car_audio;
#[path = "../car_body.rs"]
mod car_body;
#[path = "../car_carbon.rs"]
mod car_carbon;
#[path = "../car_contact.rs"]
mod car_contact;
#[path = "../car_customisation.rs"]
mod car_customisation;
#[path = "../car_draft.rs"]
mod car_draft;
#[path = "../car_driveline.rs"]
mod car_driveline;
#[path = "../car_hull.rs"]
mod car_hull;
#[path = "../car_hydraulics.rs"]
mod car_hydraulics;
#[path = "../car_launch_grip.rs"]
mod car_launch_grip;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_nitrous.rs"]
mod car_nitrous;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_rating.rs"]
mod car_rating;
#[path = "../car_ratings.rs"]
mod car_ratings;
#[path = "../car_rims.rs"]
mod car_rims;
#[path = "../car_shadow.rs"]
mod car_shadow;
#[path = "../car_sounds.rs"]
mod car_sounds;
#[path = "../car_surface.rs"]
mod car_surface;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_tuning.rs"]
mod car_tuning;
#[path = "../car_tyre.rs"]
mod car_tyre;
#[path = "../car_upgrades.rs"]
mod car_upgrades;
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../career.rs"]
mod career;
#[path = "../career_carry.rs"]
mod career_carry;
#[path = "../career_dday.rs"]
mod career_dday;
#[path = "../career_field.rs"]
mod career_field;
#[path = "../career_locks.rs"]
mod career_locks;
#[path = "../career_progress.rs"]
mod career_progress;
#[path = "../career_race.rs"]
mod career_race;
#[path = "../career_shoots.rs"]
mod career_shoots;
#[path = "../career_speech.rs"]
mod career_speech;
#[path = "../career_sponsor.rs"]
mod career_sponsor;
#[path = "../career_start.rs"]
mod career_start;
#[path = "../career_tournament.rs"]
mod career_tournament;
#[path = "../career_tutorial.rs"]
mod career_tutorial;
#[path = "../cash_hud.rs"]
mod cash_hud;
#[path = "../chassis_contact.rs"]
mod chassis_contact;
#[path = "../chassis_ground.rs"]
mod chassis_ground;
#[path = "../chassis_simplex.rs"]
mod chassis_simplex;
#[path = "../cheat_flow.rs"]
mod cheat_flow;
#[path = "../chyron.rs"]
mod chyron;
#[path = "../contact_sound.rs"]
mod contact_sound;
#[path = "../cover_photo.rs"]
mod cover_photo;
#[path = "../credits.rs"]
mod credits;
#[path = "../drag_lanes.rs"]
mod drag_lanes;
#[path = "../drag_rules.rs"]
mod drag_rules;
#[path = "../drawn_walls.rs"]
mod drawn_walls;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../dyno.rs"]
mod dyno;
#[path = "../dyno_hold.rs"]
mod dyno_hold;
#[path = "../dyno_run.rs"]
mod dyno_run;
#[path = "../ea_movie.rs"]
mod ea_movie;
#[path = "../ealayer3.rs"]
mod ealayer3;
#[path = "../engine_audio.rs"]
mod engine_audio;
#[path = "../fe_screen_sounds.rs"]
mod fe_screen_sounds;
#[path = "../fe_sounds.rs"]
mod fe_sounds;
#[path = "../fe_touch.rs"]
mod fe_touch;
#[path = "../feng.rs"]
mod feng;
#[path = "../fork_join.rs"]
mod fork_join;
#[path = "../front_end.rs"]
mod front_end;
#[path = "../front_end_menu.rs"]
mod front_end_menu;
#[path = "../g_meter.rs"]
mod g_meter;
#[path = "../gear_change.rs"]
mod gear_change;
#[path = "../generic_dialog.rs"]
mod generic_dialog;
#[path = "../heap_room.rs"]
mod heap_room;
#[path = "../help_bar.rs"]
mod help_bar;
#[path = "../lan_outrun.rs"]
mod lan_outrun;
#[path = "../lan_screens.rs"]
mod lan_screens;
#[path = "../lan_touch.rs"]
mod lan_touch;
#[path = "../language.rs"]
mod language;
#[path = "../microtalk.rs"]
mod microtalk;
#[path = "../minimap.rs"]
mod minimap;
#[path = "../mix_map.rs"]
mod mix_map;
#[path = "../mix_sources.rs"]
mod mix_sources;
#[path = "../mix_wiring.rs"]
mod mix_wiring;
#[path = "../movie_player.rs"]
mod movie_player;
#[path = "../movie_queue.rs"]
mod movie_queue;
#[path = "../mp3.rs"]
mod mp3;
#[path = "../mp3_tables.rs"]
mod mp3_tables;
#[path = "../music_decode.rs"]
mod music_decode;
#[path = "../music_map.rs"]
mod music_map;
#[path = "../music_pages.rs"]
mod music_pages;
#[path = "../music_playlist.rs"]
mod music_playlist;
#[path = "../music_runtime.rs"]
mod music_runtime;
#[path = "../music_tap.rs"]
mod music_tap;
#[path = "../my_cars.rs"]
mod my_cars;
#[path = "../native_math.rs"]
mod native_math;
#[path = "../nis_audio.rs"]
mod nis_audio;
#[path = "../nis_cars.rs"]
mod nis_cars;
#[path = "../nis_frames.rs"]
mod nis_frames;
#[path = "../nis_mover.rs"]
mod nis_mover;
#[path = "../no_ground.rs"]
mod no_ground;
#[path = "../objective_progress.rs"]
mod objective_progress;
#[path = "../objective_queue.rs"]
mod objective_queue;
#[path = "../objective_task.rs"]
mod objective_task;
#[path = "../options_canon.rs"]
mod options_canon;
#[path = "../pad_bindings.rs"]
mod pad_bindings;
#[path = "../pause_menu.rs"]
mod pause_menu;
#[path = "../pc_profile.rs"]
mod pc_profile;
#[path = "../profile_name.rs"]
mod profile_name;
#[path = "../profiles.rs"]
mod profiles;
#[path = "../props.rs"]
mod props;
#[path = "../quick_race.rs"]
mod quick_race;
#[path = "../quick_race_cars.rs"]
mod quick_race_cars;
#[path = "../quick_race_tracks.rs"]
mod quick_race_tracks;
#[path = "../race_board.rs"]
mod race_board;
#[path = "../race_hud.rs"]
mod race_hud;
#[path = "../race_knockout.rs"]
mod race_knockout;
#[path = "../race_modes.rs"]
mod race_modes;
#[path = "../race_records.rs"]
mod race_records;
#[path = "../race_route.rs"]
mod race_route;
#[path = "../race_stats.rs"]
mod race_stats;
#[path = "../rear_zones.rs"]
mod rear_zones;
#[path = "../region_geometry.rs"]
mod region_geometry;
#[path = "../regional_grid.rs"]
mod regional_grid;
#[path = "../reset_ghost.rs"]
mod reset_ghost;
#[path = "../reverb.rs"]
mod reverb;
#[path = "../reverb_fx.rs"]
mod reverb_fx;
#[path = "../reward_choices.rs"]
mod reward_choices;
#[path = "../save_file.rs"]
mod save_file;
#[path = "../save_flow.rs"]
mod save_flow;
#[path = "../save_names.rs"]
mod save_names;
#[path = "../savegame.rs"]
mod savegame;
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../scenery_woosh.rs"]
mod scenery_woosh;
#[path = "../shop_access.rs"]
mod shop_access;
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../shop_saves.rs"]
mod shop_saves;
#[path = "../shops.rs"]
mod shops;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../sms_data.rs"]
mod sms_data;
#[path = "../sms_display.rs"]
mod sms_display;
#[path = "../sms_mailbox.rs"]
mod sms_mailbox;
#[path = "../sms_manager.rs"]
mod sms_manager;
#[path = "../sms_screen.rs"]
mod sms_screen;
#[path = "../sound_bank.rs"]
mod sound_bank;
#[path = "../sound_mix.rs"]
mod sound_mix;
#[path = "../sound_tables.rs"]
mod sound_tables;
#[path = "../stability_control.rs"]
mod stability_control;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../test_panel.rs"]
mod test_panel;
#[path = "../test_track.rs"]
mod test_track;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../traffic.rs"]
mod traffic;
#[path = "../traffic_avoid.rs"]
mod traffic_avoid;
#[path = "../traffic_collection.rs"]
mod traffic_collection;
#[path = "../traffic_drag.rs"]
mod traffic_drag;
#[path = "../traffic_driver.rs"]
mod traffic_driver;
#[path = "../traffic_horn.rs"]
mod traffic_horn;
#[path = "../traffic_junction.rs"]
mod traffic_junction;
#[path = "../traffic_lanes.rs"]
mod traffic_lanes;
#[path = "../traffic_race.rs"]
mod traffic_race;
#[path = "../traffic_struck.rs"]
mod traffic_struck;
#[path = "../trax_screen.rs"]
mod trax_screen;
#[path = "../vecmath.rs"]
mod vecmath;
#[path = "../vita_runlog.rs"]
mod vita_runlog;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../vita_vehicle.rs"]
mod vita_vehicle;
#[path = "../voice_pool.rs"]
mod voice_pool;
#[path = "../weather.rs"]
mod weather;
#[path = "../weather_sound.rs"]
mod weather_sound;
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_map.rs"]
mod world_map;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_sounds.rs"]
mod world_sounds;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use sound_bank::{Bank, Command, Output, Sum, TICK_FRAMES};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a decoded sample is judged by.
struct Judged {
    peak: i32,
    rms: f64,
    /// Samples at full scale.
    full: usize,
    /// The largest step between neighbours, and the 99.9th percentile's.
    step: i32,
    usual: i32,
}

fn judge(samples: &[i16]) -> Judged {
    let peak = samples
        .iter()
        .map(|&s| i32::from(s).abs())
        .max()
        .unwrap_or(0);
    let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let full = samples
        .iter()
        .filter(|&&s| s == i16::MAX || s == i16::MIN)
        .count();
    let mut steps: Vec<i32> = samples
        .windows(2)
        .map(|w| (i32::from(w[1]) - i32::from(w[0])).abs())
        .collect();
    steps.sort_unstable();
    Judged {
        peak,
        rms: (sum / samples.len().max(1) as f64).sqrt(),
        full,
        step: steps.last().copied().unwrap_or(0),
        usual: steps
            .get(steps.len().saturating_sub(1) * 999 / 1000)
            .copied()
            .unwrap_or(0),
    }
}

/// Under this a sound is silent.
const SILENT: i32 = 64;

fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files(&path, extension));
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(extension))
        {
            found.push(path);
        }
    }
    found.sort();
    found
}

struct Game {
    root: PathBuf,
    banks: BTreeMap<String, Option<Arc<Bank>>>,
}

impl Game {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(path)).ok()
    }

    /// A bank under `SOUND/` as `load_sound_bank` reads it.
    fn bank(&mut self, path: &str) -> Option<Arc<Bank>> {
        if let Some(bank) = self.banks.get(path) {
            return bank.clone();
        }
        let bank = self
            .read(&format!("SOUND/{path}"))
            .and_then(|bytes| Bank::parse(path, bytes).ok())
            .map(Arc::new);
        self.banks.insert(path.to_string(), bank.clone());
        bank
    }
}

/// Every bank, every patch.
fn banks(game: &Game) {
    println!("== banks");
    let sound = game.root.join("SOUND");
    let (mut banks, mut entries, mut patches, mut flags) = (0, 0, 0, 0);
    let mut unlisted = BTreeMap::<String, Vec<usize>>::new();
    for path in files(&sound, "abk") {
        let name = path
            .strip_prefix(&sound)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        banks += 1;
        let bank = match Bank::parse(&name, std::fs::read(&path).unwrap()) {
            Ok(bank) => bank,
            Err(why) => {
                println!("{why}");
                flags += 1;
                continue;
            }
        };
        entries += bank.entries.len();
        for skipped in &bank.skipped {
            println!("{name}: skipped {skipped}");
        }
        let mut listed = BTreeSet::new();
        for (k, entry) in bank.entries.iter().enumerate() {
            // Patch 0 is a program's word for no sample.
            for id in bank.entry_patches(k).into_iter().filter(|&id| id != 0) {
                if usize::try_from(id)
                    .ok()
                    .and_then(|id| bank.patch(id))
                    .is_none()
                {
                    println!(
                        "{name}: {} lists patch {id}, which is not there",
                        entry.name
                    );
                    flags += 1;
                } else {
                    listed.insert(id as usize);
                }
            }
        }
        for id in 0..4_096 {
            let Some(patch) = bank.patch(id) else {
                continue;
            };
            patches += 1;
            if !listed.contains(&id) {
                unlisted.entry(name.clone()).or_default().push(id);
            }
            let whole = patch.looped.map_or(patch.count, |l| l.end + 1);
            let (samples, short) = bank.decoded(id, 64).unwrap();
            let j = judge(&samples[..whole.min(samples.len())]);
            let mut notes = Vec::new();
            if short {
                notes.push(format!("cut short at {} of {}", samples.len(), patch.count));
            }
            // A sweetener's last sample is a placeholder of a few hundred.
            let placeholder = name.contains("SWTN") && patch.count < 512;
            if j.peak < SILENT && !placeholder {
                notes.push(format!("silent, peak {}", j.peak));
            }
            if j.full > 8 {
                notes.push(format!("{} samples at full scale", j.full));
            }
            if (patch.rate < 4_000 || patch.rate > 48_000) && !placeholder {
                notes.push(format!("rate {}", patch.rate));
            }
            if let Some(l) = patch.looped {
                if l.start >= l.end || l.end >= patch.count {
                    notes.push(format!("loop {}..{} of {}", l.start, l.end, patch.count));
                }
                if samples.len() > whole {
                    let seam = (i32::from(samples[whole]) - i32::from(samples[whole - 1])).abs();
                    if seam > 2 * j.usual.max(200) {
                        notes.push(format!("loop seam step {seam}, usual {}", j.usual));
                    }
                    // The loop's second time round is the first again.
                    let again = &samples[whole..];
                    let first = &samples[l.start..(l.start + again.len()).min(whole)];
                    let off = again
                        .iter()
                        .zip(first)
                        .map(|(a, b)| (i32::from(*a) - i32::from(*b)).abs())
                        .max()
                        .unwrap_or(0);
                    if off > 0 {
                        notes.push(format!("the loop's second pass is {off} off its first"));
                    }
                }
            }
            if !notes.is_empty() {
                flags += 1;
                println!(
                    "{name} patch {id} ({} Hz, {} samples{}): {}",
                    patch.rate,
                    patch.count,
                    if patch.looped.is_some() {
                        ", looped"
                    } else {
                        ""
                    },
                    notes.join("; ")
                );
            }
        }
    }
    for (name, ids) in &unlisted {
        println!("{name}: in no voice's list: {ids:?}");
    }
    println!("-- {banks} banks, {entries} events, {patches} patches, {flags} flagged");
}

/// Every engine row: its recordings, its layer, and the whole mixer over its
/// speeds, open and shut.
fn engines(game: &Game) {
    println!("== engines");
    let read = |file: &str| game.read(&format!("SOUND/ENGINE/{file}"));
    let mut rows = BTreeSet::new();
    for car in 0..31u32 {
        for level in 0..4 {
            rows.insert(car_audio::engine_row(car, level));
        }
    }
    println!("the cars' levels reach rows {rows:?}");
    let mut flags = 0;
    for (index, row) in car_audio::ENGINE_DATA.iter().enumerate() {
        let mut notes = Vec::new();
        let mut ginsu = |file: &str| -> Option<car_audio::Ginsu> {
            let Some(bytes) = read(file) else {
                notes.push(format!("{file} is not there"));
                return None;
            };
            let Some(ginsu) = car_audio::decode_ginsu(&bytes) else {
                notes.push(format!("{file} did not parse"));
                return None;
            };
            let j = judge(&ginsu.samples);
            if j.peak < SILENT || ginsu.grains() == 0 {
                notes.push(format!(
                    "{file} silent, peak {} grains {}",
                    j.peak,
                    ginsu.grains()
                ));
            }
            if j.full > 8 {
                notes.push(format!("{file} {} samples at full scale", j.full));
            }
            if ginsu.bounds.windows(2).any(|w| w[1] <= w[0])
                || ginsu
                    .bounds
                    .last()
                    .is_some_and(|&b| b as usize > ginsu.samples.len())
            {
                notes.push(format!("{file} grain bounds out of order or past the end"));
            }
            if ginsu
                .rpm_positions
                .iter()
                .any(|&p| p as usize > ginsu.samples.len())
            {
                notes.push(format!("{file} rpm positions past the end"));
            }
            // Silent stretches inside a recording.
            let quiet: Vec<_> = ginsu
                .samples
                .chunks(2_400)
                .enumerate()
                .filter(|(_, c)| judge(c).peak < SILENT)
                .map(|(n, c)| (n, c.len()))
                .collect();
            if !quiet.is_empty() {
                let of = ginsu.samples.len().div_ceil(2_400);
                notes.push(format!(
                    "{file} silent tenths of a second (place, samples) {quiet:?} of {of}"
                ));
            }
            Some(ginsu)
        };
        let accel = ginsu(row.ginsu_accel);
        let dual = car_audio::DUAL_GINSU.get(row.ginsu_decel_id as usize);
        let decel = (row.use_dual_ginsu != 0)
            .then(|| dual.and_then(|dual| ginsu(dual.ginsu_decel)))
            .flatten();
        if row.use_dual_ginsu != 0 && dual.is_none() {
            notes.push(format!("decel row {} is not there", row.ginsu_decel_id));
        }
        let layer = match read(row.main_ram_bank) {
            None => {
                notes.push(format!("{} is not there", row.main_ram_bank));
                None
            }
            Some(bytes) => {
                let layer = aems::Layer::load(row.main_ram_bank, &bytes);
                if layer.is_none() {
                    notes.push(format!("{} did not load", row.main_ram_bank));
                }
                layer
            }
        };
        if let Some(layer) = &layer {
            for voice in &layer.bank.voices {
                if voice.role == aems_data::Role::Empty {
                    continue;
                }
                match layer.slot(voice.slot) {
                    None => notes.push(format!("layer slot {} is empty", voice.slot)),
                    Some(slot) => {
                        let j = judge(&slot.samples);
                        if j.peak < SILENT {
                            notes.push(format!("layer slot {} silent", voice.slot));
                        }
                        if slot.loop_start >= slot.loop_end || slot.loop_end >= slot.samples.len() {
                            notes.push(format!(
                                "layer slot {} loop {}..{} of {}",
                                voice.slot,
                                slot.loop_start,
                                slot.loop_end,
                                slot.samples.len()
                            ));
                        } else {
                            let seam = (i32::from(slot.samples[slot.loop_end])
                                - i32::from(slot.samples[slot.loop_start]))
                            .abs();
                            if seam > 2 * j.usual.max(200) {
                                notes.push(format!(
                                    "layer slot {} loop seam {seam}, usual {}",
                                    voice.slot, j.usual
                                ));
                            }
                        }
                    }
                }
            }
        }
        if let Some(accel) = accel {
            // The mixer over the row's speeds.
            let (idle, limit) = (800.0, 7_000.0);
            let sound = engine_audio::EngineSound {
                accel,
                decel,
                aems: layer,
                setup: aems::Setup {
                    row,
                    dual,
                    idle,
                    limit,
                },
            };
            let mut mix = engine_audio::Mix::new(&sound);
            mix.set_levels(aems::CHANNEL_FULL, 1.0);
            let mut left = vec![0.0f32; engine_audio::GRAIN_FRAMES];
            let mut right = left.clone();
            let (mut loudest, mut quietest) = ((0.0f32, 0.0, 0.0), (f32::MAX, 0.0, 0.0));
            for throttle in [1.0f32, 0.0] {
                for k in 0..=62 {
                    let k = if throttle > 0.0 { k } else { 62 - k };
                    let rpm = idle + 100.0 * k as f32;
                    let mut sum = 0.0f64;
                    for _ in 0..6 {
                        engine_audio::fill_stereo(
                            &sound, &mut mix, rpm, throttle, None, &mut left, &mut right,
                        );
                        let peak = engine_audio::peak_stereo(&left, &right);
                        if peak > loudest.0 {
                            loudest = (peak, rpm, throttle);
                        }
                        sum += left
                            .iter()
                            .map(|&v| f64::from(v) * f64::from(v))
                            .sum::<f64>();
                    }
                    let rms = (sum / (6 * left.len()) as f64).sqrt() as f32;
                    if rms < quietest.0 {
                        quietest = (rms, rpm, throttle);
                    }
                }
            }
            if loudest.0 >= 32_768.0 {
                notes.push(format!(
                    "alone past full scale: {:.0} at {} rpm throttle {}",
                    loudest.0, loudest.1, loudest.2
                ));
            }
            if quietest.0 < 200.0 {
                notes.push(format!(
                    "nearly silent: rms {:.0} at {} rpm throttle {}",
                    quietest.0, quietest.1, quietest.2
                ));
            }
        }
        if !notes.is_empty() {
            flags += 1;
            println!(
                "row {index} {}{}: {}",
                row.ginsu_accel,
                if rows.contains(&index) {
                    ""
                } else {
                    " (no car's)"
                },
                notes.join("; ")
            );
        }
    }
    println!("-- {} rows, {flags} flagged", car_audio::ENGINE_DATA.len());
}

/// The game's side and the sound thread's at their own steps.
struct Rig {
    output: Arc<Output>,
    sum: Sum,
    out: Vec<i16>,
    /// Seconds the game has run and the sound has rendered.
    game: f64,
    sound: f64,
    /// The sound thread's report this far behind.
    lag: usize,
    reports: std::collections::VecDeque<Vec<u32>>,
    /// Each start: its slot, its event and when.
    started: BTreeMap<u32, (usize, u16, f64)>,
    /// The patches each event was heard on, by slot and event.
    heard: BTreeMap<(usize, u16), BTreeSet<usize>>,
    refused: Vec<(usize, u16)>,
    loud: f32,
    voices: usize,
    stolen: Vec<u32>,
    peak: i32,
    clipped: usize,
}

impl Rig {
    fn new() -> Rig {
        Rig {
            output: Output::new(engine_audio::VOLUME_MAX),
            sum: Sum::with_kept(sound_bank::EFFECTS_KEPT, sound_bank::FRONT_END_KEPT),
            out: vec![0; 2 * TICK_FRAMES],
            game: 0.0,
            sound: 0.0,
            lag: 0,
            reports: Default::default(),
            started: BTreeMap::new(),
            heard: BTreeMap::new(),
            refused: Vec::new(),
            loud: 0.0,
            voices: 0,
            stolen: Vec::new(),
            peak: 0,
            clipped: 0,
        }
    }

    fn load(&mut self, game: &mut Game, banks: Vec<(usize, String)>) {
        let mut commands = Vec::new();
        for (slot, path) in banks {
            let bank = game.bank(&path);
            if bank.is_none() {
                println!("{path} is not there or did not parse");
            }
            commands.push(Command::Bank { slot, bank });
        }
        self.send(&mut commands);
    }

    fn alive(&self, handle: u32) -> bool {
        self.reports.front().map_or(false, |r| r.contains(&handle))
    }

    fn send(&mut self, commands: &mut Vec<Command>) {
        for command in commands.iter() {
            if let Command::Start {
                handle,
                slot,
                event,
                ..
            } = command
            {
                self.started.insert(*handle, (*slot, *event, self.game));
            }
        }
        self.output.effects.send(commands);
    }

    /// The game a frame of `dt` on, the sound thread as many ticks.
    fn frame(&mut self, dt: f64) {
        self.game += dt;
        while self.sound < self.game {
            self.tick();
        }
    }

    fn tick(&mut self) {
        self.sound += 0.02;
        let refused = self.sum.effects().refused;
        self.output.tick(&mut self.sum, &mut self.out);
        let mixer = self.sum.effects();
        if mixer.refused != refused {
            // Whatever was started and never ran.
            let handles = mixer.handles();
            if let Some((_, &(slot, event, _))) = self
                .started
                .iter()
                .rev()
                .find(|(handle, _)| !handles.contains(handle))
            {
                self.refused.push((slot, event));
            }
        }
        for (handle, slot, _, instance) in mixer.playing() {
            if let Some(&(_, event, _)) = self.started.get(&handle) {
                let heard = self.heard.entry((slot, event)).or_default();
                heard.extend(instance.patches());
            }
        }
        self.voices = self.voices.max(mixer.pool.active());
        self.loud = self.loud.max(mixer.peak);
        for &v in &self.out {
            self.peak = self.peak.max(i32::from(v).abs());
            self.clipped += usize::from(v == i16::MAX || v == i16::MIN);
        }
        self.reports.push_back(mixer.handles());
        while self.reports.len() > self.lag + 1 {
            self.reports.pop_front();
        }
    }

    /// The instances running now, by event.
    fn running(&self) -> BTreeMap<(usize, u16), Vec<u32>> {
        let mut running = BTreeMap::<(usize, u16), Vec<u32>>::new();
        for (handle, slot, _, _) in self.sum.effects().playing() {
            let event = self.started.get(&handle).map_or(0, |s| s.1);
            running.entry((slot, event)).or_default().push(handle);
        }
        running
    }
}

fn at_rest(setup: &car_sounds::Setup) -> car_sounds::Input {
    car_sounds::Input {
        dt: 1.0 / 60.0,
        rpm: setup.idle,
        pedal: 0.0,
        gear: 2,
        pov: 1,
        nitrous_stage: 0,
        nitrous_boosting: false,
        car_id: car_audio::engine_data_at(setup.engine_row()).map_or(0, |row| row.car_id as i32),
        backfire: false,
        wheels: [car_sounds::WheelInput {
            in_contact: true,
            ..Default::default()
        }; 4],
        body: Default::default(),
        speed: 0.0,
        slip_angle: 0.0,
        scrapes: Default::default(),
        surfaces: [car_surface::ROAD; 4],
        dyno_rollers: false,
    }
}

fn setup(sound_car: u8, level: usize) -> car_sounds::Setup {
    car_sounds::Setup {
        sound_car,
        engine_level: level,
        turbo_level: level,
        nitrous_level: level,
        tires_level: level,
        transmission_level: level,
        idle: 800.0,
        limit: 7_000.0,
        has_turbo: true,
        drift: false,
    }
}

/// A drive that raises what a car raises: the gears up and down, the turbo,
/// the nitrous and a purge, the limiter, a lift, skids.
fn drive(
    game: &mut Game,
    rig: &mut Rig,
    setup: car_sounds::Setup,
    fps: f64,
    seconds: f64,
) -> car_sounds::CarSounds {
    let mut banks = setup.banks();
    banks.extend(car_sounds::world_banks());
    rig.load(game, banks);
    let mut sounds = car_sounds::CarSounds::new(setup, 0);
    sounds.patterns = game
        .read("GLOBAL/InGameCommon.bun")
        .map(|b| Arc::new(car_sounds::Patterns::parse(&b)));
    let dt = 1.0 / fps;
    let mut commands = Vec::new();
    let mut t = 0.0;
    while t < seconds {
        let input = driven(&setup, t, dt);
        let rig_ref = &*rig;
        sounds.update(&input, &|h| rig_ref.alive(h), &mut commands);
        rig.send(&mut commands);
        rig.frame(dt);
        t += dt;
    }
    sounds
}

/// The drive's inputs `t` seconds into it.
fn driven(setup: &car_sounds::Setup, t: f64, dt: f64) -> car_sounds::Input {
    let mut input = at_rest(setup);
    input.dt = dt as f32;
    let phase = (t % 12.0) as f32;
    input.pedal = if phase < 6.0 || (phase > 8.0 && phase < 11.0) {
        1.0
    } else {
        0.0
    };
    input.rpm = match phase {
        p if p < 6.0 => 2_000.0 + 5_000.0 * (p % 1.5) / 1.5,
        p if p < 8.0 => 7_000.0 - 2_000.0 * (p - 6.0),
        p if p < 11.0 => 7_000.0,
        p => 6_500.0 - 4_000.0 * (p - 11.0),
    };
    input.gear = match phase {
        p if p < 6.0 => 2 + ((p + 0.15) / 1.5) as i32,
        p if p < 8.0 => 5 - (p - 6.0) as i32,
        _ => 3,
    };
    input.speed = 10.0 + 3.0 * phase;
    input.nitrous_stage = if (2.0..3.0).contains(&phase) || (4.0..4.5).contains(&phase) {
        2
    } else {
        0
    };
    input.nitrous_boosting = phase < 4.0;
    input.backfire = (t * 10.0) as i32 % 40 == 35 && ((t - dt) * 10.0) as i32 % 40 != 35;
    if (8.0..9.5).contains(&phase) {
        for wheel in &mut input.wheels {
            wheel.slip = 6.0;
            wheel.lateral_slip = 5.0;
            wheel.friction_use = 1.0;
        }
        input.slip_angle = 0.4;
    }
    input
}

fn cars(game: &mut Game) {
    println!("== cars");
    let mut driven = 0;
    let mut flags = 0;
    let mut seen = BTreeSet::new();
    for sound_car in 0..33u8 {
        for level in 0..4usize {
            let setup = setup(sound_car, level);
            for (slot, path) in setup.banks() {
                let Some(bank) = game.bank(&path) else {
                    println!(
                        "sound car {sound_car} level {level}: {path} (slot {slot}) is not there"
                    );
                    flags += 1;
                    continue;
                };
                let events: &[u16] = match slot {
                    car_sounds::slot::GEAR => &[car_sounds::event::SHIFTING],
                    car_sounds::slot::TURBO => &[car_sounds::event::TURBO],
                    car_sounds::slot::SWEETENER => {
                        &[car_sounds::event::SWEETENER, car_sounds::event::SPUTTER]
                    }
                    car_sounds::slot::NITROUS => {
                        &[car_sounds::event::NITROUS, car_sounds::event::PURGE]
                    }
                    car_sounds::slot::SKID => &[car_sounds::event::SKID],
                    _ => &[],
                };
                for &event in events {
                    if bank.entry(event).is_none() {
                        println!(
                            "sound car {sound_car} level {level}: {path} has no event {event:#06X}"
                        );
                        flags += 1;
                    }
                }
            }
            if setup.sweetener().is_none() {
                println!("sound car {sound_car} level {level}: no sweetener record");
                flags += 1;
            }
            let key: Vec<_> = setup.banks();
            if !seen.insert(format!(
                "{key:?} {:?} {:?}",
                setup.sweetener(),
                setup.gear_record_index()
            )) {
                continue;
            }
            let mut rig = Rig::new();
            drive(game, &mut rig, setup, 60.0, 24.0);
            driven += 1;
            for (slot, event) in &rig.refused {
                println!(
                    "sound car {sound_car} level {level}: slot {slot} event {event:#06X} refused"
                );
                flags += 1;
            }
            for (slot, event) in [
                (car_sounds::slot::GEAR, car_sounds::event::SHIFTING),
                (car_sounds::slot::TURBO, car_sounds::event::TURBO),
                (car_sounds::slot::SWEETENER, car_sounds::event::SWEETENER),
                (car_sounds::slot::SWEETENER, car_sounds::event::SPUTTER),
                (car_sounds::slot::NITROUS, car_sounds::event::NITROUS),
                (car_sounds::slot::NITROUS, car_sounds::event::PURGE),
                (car_sounds::slot::SKID, car_sounds::event::SKID),
            ] {
                // No kit, no nitrous.
                if slot == car_sounds::slot::NITROUS && level == 0 {
                    continue;
                }
                let heard = rig.heard.get(&(slot, event));
                if heard.map_or(true, BTreeSet::is_empty) {
                    let raised = rig.started.values().any(|s| s.0 == slot && s.1 == event);
                    println!(
                        "sound car {sound_car} level {level}: slot {slot} event {event:#06X} {}",
                        if raised {
                            "raised and plays no sample"
                        } else {
                            "never raised"
                        }
                    );
                    flags += 1;
                }
            }
        }
    }
    println!("-- 33 sound cars, 4 levels, {driven} different sets driven, {flags} flagged");
}

/// What keeps running that no controller holds.
fn leaks(game: &mut Game) {
    println!("== leaks");
    for (fps, lag) in [(60.0, 0), (30.0, 0), (30.0, 3), (30.0, 8), (20.0, 3)] {
        let mut rig = Rig::new();
        rig.lag = lag;
        let sounds = drive(game, &mut rig, setup(9, 0), fps, 36.0);
        println!("{fps} fps, report {lag} ticks late, 36 s driven:");
        for ((slot, event), handles) in rig.running() {
            let raised = rig
                .started
                .values()
                .filter(|s| s.0 == slot && s.1 == event)
                .count();
            println!(
                "   slot {slot} event {event:#06X}: {raised} raised, {} running",
                handles.len()
            );
        }
        let mut commands = Vec::new();
        sounds.stop_all(&mut commands);
        rig.send(&mut commands);
        for _ in 0..(5.0 * fps) as usize {
            rig.frame(1.0 / fps);
        }
        for ((slot, event), handles) in rig.running() {
            println!(
                "   5 s after the car is let go: slot {slot} event {event:#06X}: {} running",
                handles.len()
            );
        }
        println!(
            "   pool most {}, starts refused {}",
            rig.voices,
            rig.refused.len()
        );
    }
}

/// Every event of every bank a mixer is handed, by how it ends: alone, at a
/// `Stop`, or only at the grace's cut, and how loud it is meanwhile.
fn stops(game: &mut Game) {
    println!("== stops");
    let sound = game.root.join("SOUND");
    let mut told = BTreeSet::new();
    for path in files(&sound, "abk") {
        let name = path
            .strip_prefix(&sound)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if name.contains("_ENG_MB_") {
            continue;
        }
        let Some(bank) = game.bank(&name) else {
            continue;
        };
        for (k, entry) in bank.entries.iter().enumerate() {
            for level in [16_000, 1] {
                let mut payload = vec![level; entry.inputs];
                match entry.event {
                    car_sounds::event::SPUTTER | car_sounds::event::SWEETENER => continue,
                    car_hydraulics::FX_HYDRAULIC => payload[3] = 1,
                    _ => {}
                }
                let Some(mut instance) = sound_bank::Instance::new(&bank, k, &payload, 7) else {
                    println!("{name} {}: does not start", entry.name);
                    continue;
                };
                let mut out = vec![0.0f32; 2 * TICK_FRAMES];
                let mut run = |instance: &mut sound_bank::Instance, ticks: usize| {
                    let mut lived = 0;
                    let mut peak = 0.0f32;
                    for _ in 0..ticks {
                        if !instance.alive {
                            break;
                        }
                        instance.tick(&bank);
                        out.fill(0.0);
                        instance.mix(&bank, &mut out);
                        peak = out.iter().fold(peak, |p, v| p.max(v.abs()));
                        lived += 1;
                    }
                    (lived, peak)
                };
                let (alone, peak) = run(&mut instance, 1_000);
                if alone < 1_000 {
                    continue;
                }
                instance.request_stop();
                let (after, tail) = run(&mut instance, 200);
                let line = format!(
                    "{}: IN {level}: runs on past 20 s (peak {peak:.0}); after a Stop {after} ticks more, peak {tail:.0}",
                    entry.name
                );
                if told.insert(line.clone()) {
                    println!("{name} {line}");
                }
            }
        }
    }
}

/// The mix maps: every object a map gives channels, by family.
fn maps(game: &Game) {
    println!("== maps");
    for name in mix_wiring::MAPS {
        let map = game
            .read(&format!("SOUND/MIXMAPS/{name}"))
            .and_then(|bytes| mix_map::MixMap::parse(&bytes));
        let Some(map) = map else {
            println!("{name} is not there or did not parse");
            continue;
        };
        println!("{name}");
        // The speech's, the front end's and the music's channels with a line
        // playing, in the world and with the manager paused.
        let mut wiring = mix_wiring::Wiring::new(map.clone(), 0, [1, 1, 0, 0, 0, 0, 0, 0, 0]);
        for paused in [false, true] {
            let frame = mix_wiring::Frame {
                wall_ms: 16.7,
                dt: 1.0 / 60.0,
                paused,
                speech: true,
                volume: Some(pause_menu::Settings::new().volumes()),
                master: mix_sources::MasterFlags {
                    manager13: paused,
                    ..Default::default()
                },
                ..Default::default()
            };
            for _ in 0..240 {
                wiring.tick(&frame);
            }
            for (what, object) in [
                ("speech", mix_wiring::object::SPEECH),
                ("front end", mix_wiring::object::FEHUD),
                ("music", mix_wiring::object::MUSIC),
                ("NIS", mix_wiring::object::NIS),
                ("common", mix_wiring::object::COMMON),
            ] {
                let channels = wiring.channels(mix_wiring::family::GLOBAL, 0, object);
                let gains: Vec<i32> = (0..8).map(|c| channels.gain(c)).collect();
                println!("   paused {paused} {what}: {gains:?}");
            }
        }
        for (index, family) in map.families.iter().enumerate() {
            for attachment in mix_map::attachments(family) {
                let channels: Vec<usize> = (0..16)
                    .filter(|&channel| attachment.slots[channel].is_some())
                    .collect();
                println!(
                    "   family {index} object {:#07X} channels {channels:?}",
                    attachment.group & 0xF_FFFF
                );
            }
        }
    }
}

/// An event started alone with `payload` and ticked until it ends or
/// `ticks` are over: the patches it played, its peak and the ticks it ran.
fn sound_of(
    bank: &Arc<Bank>,
    event: u16,
    payload: &[i32],
    ticks: usize,
) -> Option<(BTreeSet<usize>, f32, usize)> {
    let entry = bank.entry(event)?;
    let mut instance = sound_bank::Instance::new(bank, entry, payload, 7)?;
    let mut out = vec![0.0f32; 2 * TICK_FRAMES];
    let mut patches = BTreeSet::new();
    let mut peak = 0.0f32;
    let mut lived = 0;
    for _ in 0..ticks {
        if !instance.alive {
            break;
        }
        instance.tick(bank);
        patches.extend(instance.patches());
        out.fill(0.0);
        instance.mix(bank, &mut out);
        peak = out.iter().fold(peak, |p, v| p.max(v.abs()));
        lived += 1;
    }
    Some((patches, peak, lived))
}

/// The world's sounds under a car on every surface: the road's noise, the
/// skids' layers in and out of a drift, the transitions from each to each.
fn surfaces(game: &mut Game) {
    println!("== surfaces");
    let mut flags = 0;
    for surface in 0..car_surface::SURFACES.len() as u8 {
        let mut line = format!(
            "surface {surface:2}: road category {:2}",
            car_sounds::road_category(i32::from(surface))
        );
        for (drift, special) in [(false, 0), (false, 9), (true, 0), (true, 9)] {
            let mut setup = setup(special, 0);
            setup.drift = drift;
            let mut rig = Rig::new();
            let mut banks = setup.banks();
            banks.extend(car_sounds::world_banks());
            rig.load(game, banks);
            let mut sounds = car_sounds::CarSounds::new(setup, 0);
            let mut commands = Vec::new();
            for tick in 0..180 {
                let mut input = at_rest(&setup);
                input.speed = 25.0;
                input.rpm = 4_000.0;
                input.surfaces = [surface; 4];
                if tick > 60 {
                    input.slip_angle = 0.6;
                    for wheel in &mut input.wheels {
                        wheel.slip = if tick > 120 { -20.0 } else { 12.0 };
                        wheel.lateral_slip = 6.0;
                        wheel.friction_use = 1.0;
                    }
                }
                let rig_ref = &rig;
                sounds.update(&input, &|h| rig_ref.alive(h), &mut commands);
                rig.send(&mut commands);
                rig.frame(1.0 / 60.0);
            }
            let heard = |slot, event| rig.heard.get(&(slot, event)).cloned().unwrap_or_default();
            if !drift && special == 0 {
                line += &format!(
                    ", noise {:?}",
                    heard(car_sounds::slot::ROAD, car_sounds::event::ROAD_NOISE)
                );
            }
            let skids = heard(car_sounds::slot::SKID, car_sounds::event::SKID);
            line += &format!(", {} {skids:?}", setup.skid_bank().trim_end_matches(".abk"));
            if skids.is_empty() {
                line += " SILENT";
                flags += 1;
            }
        }
        println!("{line}");
    }
    let mut codes = BTreeMap::<i32, usize>::new();
    for from in 1..car_surface::SURFACES.len() as u8 {
        for to in 1..car_surface::SURFACES.len() as u8 {
            let mut sounds = car_sounds::CarSounds::new(setup(0, 0), 0);
            let mut commands = Vec::new();
            for surface in [from, from, to] {
                let mut input = at_rest(&sounds.setup);
                input.speed = 25.0;
                input.surfaces = [surface; 4];
                commands.clear();
                sounds.update(&input, &|_| true, &mut commands);
            }
            for command in &commands {
                if let Command::Start {
                    event: car_sounds::event::ROAD_TRANSITION,
                    payload,
                    ..
                } = command
                {
                    *codes.entry(payload.as_slice()[0]).or_default() += 1;
                }
            }
        }
    }
    println!("transitions by code: {codes:?}");
    let road = game
        .bank("IG_GLOBAL/ROADNOISE_00_MB.abk")
        .expect("the road's bank");
    for code in 0..4 {
        let heard = sound_of(
            &road,
            car_sounds::event::ROAD_TRANSITION,
            &[code, 16_000, 4_000, 0, 1, 0, 0],
            500,
        );
        println!("   code {code}: {heard:?}");
        flags += usize::from(heard.map_or(true, |h| h.0.is_empty() || h.1 < SILENT as f32));
    }
    println!(
        "-- {} surfaces, {flags} flagged",
        car_surface::SURFACES.len()
    );
}

/// The world's placed sounds, the rain, the wind, the camera and the
/// hydraulics: each event at each selector the port sends.
fn world(game: &mut Game) {
    println!("== world");
    let mut flags = 0;
    let mut check = |game: &mut Game, what: String, path: &str, event: u16, payload: &[i32]| {
        let heard = game
            .bank(path)
            .and_then(|bank| sound_of(&bank, event, payload, 250));
        let bad = heard.as_ref().map_or(true, |h| {
            h.0.is_empty() || h.0 == BTreeSet::from([0]) || h.1 < SILENT as f32
        });
        flags += usize::from(bad);
        println!("{what}: {heard:?}{}", if bad { " SILENT" } else { "" });
    };
    use car_sounds::event as e;
    let traffic = "IG_GLOBAL/TRAFFIC_MB.abk";
    for selector in 0..2 {
        for speed in [0, 300, 1_023] {
            check(
                game,
                format!("traffic engine {selector} at {speed}"),
                traffic,
                e::TRAFFIC,
                &[selector, 16_000, 0, 0, speed],
            );
        }
    }
    let environment = "IG_GLOBAL/ENV_COMMON_MB.abk";
    for selector in 0..16 {
        let what = match selector {
            0 => "train",
            4 => "fountain",
            5..=7 => "horn",
            8 | 9 => "stereo",
            _ => "nothing of the port's",
        };
        if what.starts_with("nothing") {
            let heard = game
                .bank(environment)
                .and_then(|b| sound_of(&b, e::ENVIRONMENT, &[selector, 16_000, 4_096, 0, 0], 250));
            println!("ENV_STATIC {selector}, {what}: {heard:?}");
        } else {
            check(
                game,
                format!("{what} {selector}"),
                environment,
                e::ENVIRONMENT,
                &[selector, 16_000, 4_096, 0, 0],
            );
        }
    }
    let wind = "IG_GLOBAL/WIND_00_MB.abk";
    check(
        game,
        "wind".into(),
        wind,
        e::WIND,
        &[0, 16_000, 4_096, 0, 16_000, 0, 500],
    );
    check(
        game,
        "weather's wind".into(),
        wind,
        e::WEATHER_WIND,
        &[16_000, 0, 4_000, 0],
    );
    let misc = "IG_GLOBAL/FX_Misc_MB.abk";
    check(
        game,
        "camera".into(),
        misc,
        e::CAMERA,
        &[16_000, 0, 0, 0, 0, 0, 0],
    );
    for pitch in [0, 60, 127] {
        check(
            game,
            format!("scrape at {pitch}"),
            misc,
            e::SCRAPE,
            &[16_000, 4_000, 0, 0, pitch],
        );
    }
    let hydraulics = "NOS/Hydraulics_00_MB.abk";
    for way in [1, 2] {
        check(
            game,
            format!("hydraulics {way}"),
            hydraulics,
            car_hydraulics::FX_HYDRAULIC,
            &[0, 0, 0, way, 16_000, 0],
        );
    }
    check(
        game,
        "hydraulics' bounce".into(),
        hydraulics,
        car_hydraulics::FX_HYDR_BOUNCE,
        &[0, 0, 16_000, 0],
    );
    // The rain, by view, through its controller.
    for view in [0, 1, 2, 4, 5] {
        let mut rig = Rig::new();
        rig.load(game, car_sounds::world_banks());
        let mut rain = weather_sound::WeatherSound::default();
        rain.mix = Some([16_000, 16_000]);
        let mut commands = Vec::new();
        let asked = [weather::Sound::CreateWeather];
        let mut frames = |rig: &mut Rig,
                          rain: &mut weather_sound::WeatherSound,
                          count: usize,
                          stop: i64,
                          first: &[weather::Sound],
                          event: bool| {
            for n in 0..count {
                let rig_ref = &*rig;
                rain.update(
                    &weather_sound::Frame {
                        asked: if n == 0 { first } else { &[] },
                        event,
                        stop_word: stop,
                        view,
                        watched: Default::default(),
                        dt: 1.0 / 30.0,
                    },
                    &|h| rig_ref.alive(h),
                    &mut commands,
                );
                rig.send(&mut commands);
                rig.frame(1.0 / 30.0);
            }
        };
        frames(&mut rig, &mut rain, 150, 0, &asked, true);
        let raining = rig.running();
        frames(&mut rig, &mut rain, 60, 1, &[], true);
        frames(
            &mut rig,
            &mut rain,
            60,
            1,
            &[weather::Sound::Release],
            false,
        );
        let after = rig.running();
        println!(
            "rain in view {view}: {:?}, running {raining:?}, after its stop {after:?}",
            rig.heard.values().collect::<Vec<_>>()
        );
        flags += usize::from(rig.heard.values().all(BTreeSet::is_empty) || !after.is_empty());
    }
    println!("-- {flags} flagged");
}

/// A drive-by's zone of `kind`, 20 m square.
fn square_zone(kind: u32) -> shops::Zone {
    let (lo, hi) = ([-10.0, -10.0], [10.0, 10.0]);
    shops::Zone {
        kind,
        centre: [0.0; 2],
        direction: [1.0, 0.0],
        height: 8.0,
        box_min: lo,
        box_max: hi,
        name_hash: 0,
        words: [0; 3],
        polygon: vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]],
    }
}

/// The ordinal of the starts in `commands`, if there are any, by `key`.
fn taken_ordinal(
    commands: &mut Vec<Command>,
    key: &dyn Fn(&[Vec<i32>]) -> Option<usize>,
    reached: &mut BTreeSet<usize>,
    lost: &mut usize,
) {
    let taken: Vec<Vec<i32>> = commands
        .drain(..)
        .filter_map(|c| match c {
            Command::Start { payload, .. } => Some(payload.as_slice().to_vec()),
            _ => None,
        })
        .collect();
    if taken.is_empty() {
        return;
    }
    match key(&taken) {
        Some(ordinal) => {
            reached.insert(ordinal);
        }
        None => *lost += 1,
    }
}

/// `InGameCommon.bun`'s patterns: each hit's sample, and which ordinals the
/// port's own selectors reach.
fn patterns(game: &mut Game) {
    println!("== patterns");
    let Some(bundle) = game.read("GLOBAL/InGameCommon.bun") else {
        println!("no InGameCommon.bun");
        return;
    };
    let patterns = car_sounds::Patterns::parse(&bundle);
    let collision = game
        .bank("IG_GLOBAL/MB_Stich_Collision.abk")
        .expect("the collisions' bank");
    let woosh = game
        .bank("IG_GLOBAL/MB_Stitch_Whoosh.abk")
        .expect("the wooshes' bank");
    let mut flags = 0;
    let mut hits = 0;
    let mut heard_patches = [BTreeSet::new(), BTreeSet::new()];
    for (list, all) in patterns.lists.iter().enumerate() {
        println!("list {list}: {} patterns", all.len());
        for (ordinal, pattern) in all.iter().enumerate() {
            if pattern.hits.is_empty() {
                println!("   {ordinal}: no hits");
                flags += 1;
            }
            for hit in &pattern.hits {
                hits += 1;
                let which = usize::from(hit.kind == 1);
                let (bank, event) = if hit.kind == 1 {
                    (&woosh, car_sounds::event::WHOOSH)
                } else {
                    (&collision, car_sounds::event::COLLISION)
                };
                let payload = [
                    i32::from(hit.kind),
                    i32::from(hit.sample),
                    i32::from(hit.gain),
                    i32::from(hit.pitch).clamp(0, 8_192),
                    i32::from(hit.offset),
                    i32::from(hit.delay).clamp(0, 4_000),
                ];
                let heard = sound_of(bank, event, &payload, 600);
                match heard {
                    Some((patches, peak, lived))
                        if !patches.is_empty() && peak >= SILENT as f32 && lived < 600 =>
                    {
                        heard_patches[which].extend(patches);
                    }
                    other => {
                        println!("   {ordinal}: hit {hit:?}: {other:?}");
                        flags += 1;
                    }
                }
            }
        }
    }
    // Every ordinal the selectors give.
    let mut reached = [BTreeSet::new(), BTreeSet::new()];
    let mut reach = |list: usize, ordinal: usize, what: &str| {
        if patterns.lists[list].get(ordinal).is_none() {
            println!("   {what} asks list {list}'s {ordinal}, which is not there");
        }
        reached[list].insert(ordinal);
    };
    let mut selectors = contact_sound::Selectors::default();
    for strength in 0..=127 {
        for _ in 0..12 {
            for request in 2..=6 {
                reach(
                    0,
                    selectors.world(request, strength),
                    &format!("world request {request} at {strength}"),
                );
            }
            for request in 0..=1 {
                reach(
                    0,
                    selectors.cars(request, strength),
                    &format!("cars request {request} at {strength}"),
                );
            }
            for request in 7..=8 {
                for category in 0..=18 {
                    reach(
                        0,
                        selectors.prop(request, category, strength),
                        &format!("prop {category} request {request} at {strength}"),
                    );
                }
            }
        }
        for counter in 0..4 {
            for landing in [car_sounds::Landing::Flat, car_sounds::Landing::Tipped] {
                reach(
                    0,
                    car_sounds::landing_ordinal(landing, counter, strength as f32),
                    "a landing",
                );
            }
            reach(
                0,
                car_sounds::bottom_ordinal(counter, strength),
                "a bottoming",
            );
        }
    }
    let mut rng = 7;
    for counter in 0..4_000 {
        reach(
            0,
            car_sounds::jump_layer_ordinal(counter, &mut rng),
            "the Jump Camera's layer",
        );
    }
    // `photo_shoot::Opening::pattern`: the doors', the hood's, the trunk's,
    // shut and open.
    for ordinal in 0..6 {
        reach(0, ordinal, "an opening");
    }
    for ordinal in 78..82 {
        reach(0, ordinal, "a transition's companion");
    }
    drop(reach);
    // The drive-bys', the wooshes' and traffic's, through their own code.
    let shared = Arc::new(patterns.clone());
    let key = |payloads: &[Vec<i32>]| {
        (0..patterns.lists[1].len()).find(|&ordinal| {
            let hits = &patterns.lists[1][ordinal].hits;
            hits.len() == payloads.len()
                && hits.iter().zip(payloads).all(|(h, p)| {
                    i32::from(h.sample) == p[1]
                        && i32::from(h.delay) == p[5]
                        && i32::from(h.kind) == p[0]
                })
        })
    };
    let mut lost = 0;
    for speed in 1..=100 {
        let speed = speed as f32;
        for kind in [5u32, 6, 7] {
            let mut sounds = world_sounds::WorldSounds::default();
            sounds.set_world(&[square_zone(kind)], Some(shared.clone()));
            let mut commands = Vec::new();
            for _ in 0..6 {
                for step in 0..120 {
                    let car = world_sounds::PlayerCar {
                        position: [-60.0 + step as f32, 0.0, 0.0],
                        velocity: [speed, 0.0, 0.0],
                        axis: [1.0, 0.0],
                        forward_speed: speed,
                        boosting: false,
                    };
                    sounds.update_drive_by(car, 0.2, &|_| false, &mut commands);
                    taken_ordinal(&mut commands, &key, &mut reached[1], &mut lost);
                }
            }
        }
        // LAMPPOST, TREE and a racer.
        for name in [Some(0xF40A_48EFu32), Some(0x001D_5D4F), None] {
            let mut sounds = world_sounds::WorldSounds::default();
            sounds.set_world(&[], Some(shared.clone()));
            let mut commands = Vec::new();
            for n in 0..6 {
                let car = world_sounds::PlayerCar {
                    position: [0.0; 3],
                    velocity: [speed, 0.0, 0.0],
                    axis: [1.0, 0.0],
                    forward_speed: speed,
                    boosting: false,
                };
                let at = [f32::from(n as u8) * 0.9 + 1.0, 0.0, 0.0];
                let Some(name) = name else {
                    let racers = [Some(world_sounds::RacerSource {
                        position: at,
                        velocity: [0.0; 3],
                    })];
                    sounds.update_wooshes(&racers, None, car, 0.02, &|_| true, &mut commands);
                    taken_ordinal(&mut commands, &key, &mut reached[1], &mut lost);
                    continue;
                };
                let section = scenery_woosh::Section::of(&[(at, name)]);
                sounds.update_wooshes(&[], Some(&section), car, 0.02, &|_| true, &mut commands);
                taken_ordinal(&mut commands, &key, &mut reached[1], &mut lost);
            }
        }
    }
    for (list, all) in patterns.lists.iter().enumerate() {
        // A woosh is told by its samples, so one that shares them with an
        // earlier pattern counts as that one.
        let samples = |ordinal: usize| -> Vec<_> {
            all[ordinal]
                .hits
                .iter()
                .map(|h| (h.kind, h.sample, h.delay))
                .collect()
        };
        let (shared, never): (Vec<usize>, Vec<usize>) = (0..all.len())
            .filter(|o| !reached[list].contains(o))
            .partition(|&o| list == 1 && reached[1].iter().any(|&r| samples(r) == samples(o)));
        println!(
            "list {list}: {} of {} reached, {shared:?} the samples of one that is; never: {never:?}",
            reached[list].len(),
            all.len()
        );
    }
    if lost > 0 {
        println!("   {lost} wooshes matched no pattern by their samples");
    }
    for (which, bank) in [(0, &collision), (1, &woosh)] {
        let never: Vec<usize> = (1..bank.patch_count())
            .filter(|p| !heard_patches[which].contains(p))
            .collect();
        println!("{}: patches no pattern plays: {never:?}", bank.name);
    }
    println!("-- {hits} hits, {flags} flagged");
}

/// The front end's sounds: the 26 by 27 table, the bare ids, the turntable's
/// loop.
fn frontend(game: &mut Game) {
    println!("== frontend");
    let banks = [
        game.bank(fe_sounds::COMMON_BANK).expect("the common bank"),
        game.bank(fe_sounds::FRONT_END_BANK)
            .expect("the front end's bank"),
    ];
    let mut flags = 0;
    let table = fe_sounds::table();
    let mut by_id = BTreeMap::<i32, usize>::new();
    for row in &table {
        for &id in row {
            if id >= 0 {
                *by_id.entry(i32::from(id)).or_default() += 1;
            }
        }
    }
    let mut played = [BTreeSet::new(), BTreeSet::new()];
    let mut last_sounding = [-1, -1];
    for id in 0..fe_sounds::COMMON_IDS + 100 {
        let Some((slot, event, own)) = fe_sounds::id(id) else {
            continue;
        };
        let heard = sound_of(&banks[slot], event, &fe_sounds::payload(own, 0x7FFF), 1_500);
        let used = by_id.get(&id).copied().unwrap_or(0);
        let silent = heard
            .as_ref()
            .map_or(true, |h| h.0.is_empty() || h.1 < SILENT as f32);
        if silent {
            if used > 0 {
                println!(
                    "id {id} (slot {slot} sample {own}), {used} in the table: {heard:?} SILENT"
                );
                flags += 1;
            }
            continue;
        }
        last_sounding[slot] = own;
        let (patches, peak, lived) = heard.unwrap();
        println!(
            "id {id} (slot {slot} sample {own}), {used} in the table: patches {patches:?} peak {peak:.0} {:.2} s{}",
            lived as f32 * 0.02,
            if lived >= 1_500 { " RUNS ON" } else { "" }
        );
        flags += usize::from(lived >= 1_500);
        played[slot].extend(patches);
    }
    let loops = sound_of(
        &banks[1],
        fe_screen_sounds::TURNTABLE_EVENT,
        &fe_screen_sounds::motor_record(fe_screen_sounds::MOTOR_LEVEL, 3_200),
        500,
    );
    println!("the turntable's motor: {loops:?}");
    flags += usize::from(loops.map_or(true, |l| l.0.is_empty() || l.2 < 500));
    for (slot, bank) in banks.iter().enumerate() {
        let never: Vec<usize> = (1..bank.patch_count())
            .filter(|p| !played[slot].contains(p))
            .collect();
        println!(
            "{}: {} patches, last sample that sounds {}, no id plays {never:?}",
            bank.name,
            bank.patch_count(),
            last_sounding[slot]
        );
    }
    println!("-- {flags} flagged");
}

/// What is wrong with a stream's samples, if anything.
fn stream_flaws(samples: &[i16], channels: usize, rate: u32) -> Vec<String> {
    let mut flaws = Vec::new();
    let j = judge(samples);
    if j.peak < SILENT {
        flaws.push("silent".to_string());
    }
    if j.full > 32 {
        flaws.push(format!("{} samples at full scale", j.full));
    }
    let seconds = samples.len() as f64 / channels.max(1) as f64 / f64::from(rate.max(1));
    if seconds < 0.1 {
        flaws.push(format!("{seconds:.3} s long"));
    }
    if !(8_000..=48_000).contains(&rate) {
        flaws.push(format!("rate {rate}"));
    }
    // The longest silence inside it.
    let window = (rate as usize / 10).max(1) * channels.max(1);
    let quiet: Vec<bool> = samples
        .chunks(window)
        .map(|w| w.iter().all(|s| i32::from(*s).abs() < SILENT))
        .collect();
    let (mut run, mut most) = (0, 0);
    for q in quiet {
        run = if q { run + 1 } else { 0 };
        most = most.max(run);
    }
    if most > 30 {
        flaws.push(format!(
            "{:.1} s of silence in {seconds:.1}",
            most as f32 / 10.0
        ));
    }
    flaws
}

/// The NIS streams: the effects', every intro's and every ending's.
fn streams(game: &Game) {
    println!("== streams");
    let path = game.root.join(nis_audio::ARCHIVE);
    let path = path.to_string_lossy();
    let effects = match nis_audio::Effects::open(&path, nis_audio::History::new(7)) {
        Ok(effects) => effects,
        Err(error) => {
            println!("the effects: {error}");
            return;
        }
    };
    let mut flags = 0;
    let mut places = BTreeMap::<(u64, u32, usize), String>::new();
    for (what, list) in [
        ("blown engine", &effects.blown_engine),
        ("crash", &effects.collision),
        ("nitrous", &effects.nos),
        ("thunder 1", &effects.thunder[0]),
        ("thunder 2", &effects.thunder[1]),
    ] {
        println!("{what}: {} streams", list.len());
        for &place in list {
            places.entry(place).or_insert_with(|| what.to_string());
        }
    }
    let mut asked = 0;
    for scene in 1..=32 {
        for camera in 0..=13 {
            for suv in [false, true] {
                asked += 1;
                let message = nis_audio::intro_message(scene, camera, suv);
                let found = effects.intro_candidates(&message);
                if found.is_empty() && camera > 0 && camera <= 4 {
                    println!("IntroNis{scene:02} camera {camera} suv {suv}: no stream");
                }
                for place in found {
                    places
                        .entry(place)
                        .or_insert_with(|| format!("IntroNis{scene:02} camera {camera} suv {suv}"));
                }
            }
        }
    }
    for scene in nis_audio::END_SCENES.iter().flatten() {
        for camera in 0..=13 {
            for suv in [false, true] {
                asked += 1;
                let Some(message) = nis_audio::end_message(scene, camera, suv) else {
                    continue;
                };
                let found = effects.end_candidates(&message);
                if found.is_empty() && camera <= 4 {
                    println!("{scene} camera {camera} suv {suv}: no stream");
                }
                for place in found {
                    places
                        .entry(place)
                        .or_insert_with(|| format!("{scene} camera {camera} suv {suv}"));
                }
            }
        }
    }
    for place in effects.end_candidates(&nis_audio::CAREER_NIS_END) {
        places
            .entry(place)
            .or_insert_with(|| "CareerNis1".to_string());
    }
    let all = effects.scene_streams();
    let never: Vec<usize> = all
        .iter()
        .filter(|p| !places.contains_key(p))
        .map(|p| p.2)
        .collect();
    println!(
        "{} scene streams in the set, asked by no message: {never:?}",
        all.len()
    );
    let mut seconds = 0.0;
    for (place, what) in &places {
        match effects.stream_of(*place) {
            Ok((entry, stream)) => {
                let channels = 1;
                seconds += stream.samples.len() as f64 / channels as f64 / f64::from(stream.rate);
                let flaws = stream_flaws(&stream.samples, channels, stream.rate);
                if !flaws.is_empty() {
                    println!("{what}, entry {entry}: {}", flaws.join("; "));
                    flags += 1;
                }
            }
            Err(error) => {
                println!("{what}: {error}");
                flags += 1;
            }
        }
    }
    println!(
        "-- {asked} messages, {} streams, {seconds:.0} s decoded, {flags} flagged",
        places.len()
    );
}

/// The career's speech: every line of every class decoded, and which of them
/// the port's requests can ask.
fn speech(game: &Game) {
    println!("== speech");
    let path = game.root.join(nis_audio::ARCHIVE);
    let set = match career_speech::Speech::open(&path.to_string_lossy(), nis_audio::History::new(7))
    {
        Ok(set) => set,
        Err(error) => {
            println!("{error}");
            return;
        }
    };
    let mut requests: Vec<(String, u32, Vec<u32>)> = Vec::new();
    let mut add =
        |what: String, queue: u32, words: Vec<u32>| match career_speech::class_of_channel(queue) {
            Some(class) => requests.push((what, class, words)),
            None => println!("{what}: channel {queue:#X} has no class"),
        };
    use objective_queue as q;
    for mask in [
        career_tutorial::SPEECH_FIRST,
        career_tutorial::SPEECH_SECOND,
        career_tutorial::SPEECH_THIRD,
        q::SHOWCASE_MASK,
    ] {
        add(
            format!("mask {mask:#X}"),
            q::QUEUE_CAREER,
            career_speech::message(mask).to_vec(),
        );
    }
    for (_, _, bits, mode) in q::GENERIC_REPLAYS {
        add(
            format!("replay {bits:#X}"),
            q::QUEUE_CAREER,
            vec![1, bits, mode],
        );
    }
    let globals = q::Globals::default();
    for kind in 0..=16 {
        let arguments: Vec<u32> = match kind {
            13 => q::DVD_MASKS.iter().map(|m| m.0).chain([0]).collect(),
            14 => q::MAGAZINE_MASKS.iter().map(|m| m.0).chain([0]).collect(),
            15 => (0..q::RATING_MASKS.len() as u32).collect(),
            _ => vec![0],
        };
        for argument in arguments {
            let mut manager = q::Manager::from_bytes(&[0; q::SIZE]).expect("a manager");
            if let Some(request) = manager.dispatch(kind, argument, &globals).request {
                add(
                    format!("kind {kind} argument {argument:#X}"),
                    request.queue,
                    request.words,
                );
            }
        }
    }
    for word in [1, 4, 8] {
        add(format!("opening race {word}"), q::QUEUE_TIME, vec![4, word]);
    }
    for word in [1, 2, 4] {
        add(
            format!("area {word}"),
            q::QUEUE_INTRO_AREA,
            vec![0x20, word, 0x20],
        );
    }
    for (_, mask) in q::DISTRICT_MASKS {
        for choice in [8, 0x10] {
            add(
                format!("district {mask:#X} {choice:#X}"),
                q::QUEUE_INTRO_EVENTS,
                vec![0x10, mask, choice],
            );
        }
    }
    for code in 0..q::NOTICE_CODES {
        for first in [false, true] {
            if let Some(request) = q::notice_request(code, first) {
                add(
                    format!("notice {code} first {first}"),
                    request.queue,
                    request.words,
                );
            }
        }
    }
    // The race prompt's (`Manager::replay`'s flag 2), the first notices of the
    // car lot and the crib, the sponsor's screen and a new career's scene.
    for (_, mask) in q::MAGAZINE_MASKS {
        add(
            format!("magazine prompt {mask:#X}"),
            q::QUEUE_MAGAZINE,
            vec![1, 0x200, mask, 2],
        );
    }
    for (_, mask) in q::DVD_MASKS {
        add(
            format!("DVD prompt {mask:#X}"),
            q::QUEUE_DVD,
            vec![1, 0x400, mask, 2],
        );
    }
    for code in [4, 17] {
        let mut manager = q::Manager::from_bytes(&[0; q::SIZE]).expect("a manager");
        if let Some(request) = manager.notice(code).request {
            add(
                format!("notice {code} at first"),
                request.queue,
                request.words,
            );
        }
    }
    for seen in [false, true] {
        let mut manager = q::Manager::from_bytes(&[0; q::SIZE]).expect("a manager");
        if seen {
            manager.raw[0x0C] = 1;
        }
        if let Some(words) = objective_progress::initialise_dvd(&mut manager, true).request {
            add(
                format!("the sponsor's screen, seen {seen}"),
                q::QUEUE_CAREER,
                words.to_vec(),
            );
        }
    }
    // `career_nis::MASK`.
    add(
        "CareerNis1".into(),
        q::QUEUE_CAREER,
        career_speech::message(0x8000).to_vec(),
    );
    add(
        "the first outrun".into(),
        q::QUEUE_OUTRUN,
        vec![8, 0x20, 0x200],
    );
    for word in [0x40, 0x80] {
        add(
            format!("the first outrun's end {word:#X}"),
            q::QUEUE_OUTRUN,
            vec![8, word, 0x200],
        );
    }
    for a in [1, 0x10, 8, 2, 4] {
        for b in q::OUTRUN_WORDS {
            add(
                format!("outrun {a:#X} {b:#X}"),
                q::QUEUE_OUTRUN,
                vec![8, a, b],
            );
        }
    }
    let mut flags = 0;
    let mut reached = BTreeSet::new();
    for (what, class, words) in &requests {
        let found = set.candidates_of(*class, words);
        if found.is_empty() {
            println!(
                "{what}: {} {} has no line",
                career_speech::class_name(*class),
                career_speech::words_text(words)
            );
            flags += 1;
        }
        for entry in found {
            reached.extend(set.place_of(*class, words, entry));
        }
    }
    let mut lines = 0;
    let mut seconds = 0.0;
    let mut rates = BTreeSet::new();
    let started = std::time::Instant::now();
    for (class, name, _) in career_speech::CLASSES {
        // The Outrun's banks are chosen by its third word's voice.
        let voices: &[u32] = if class == career_speech::OUTRUN {
            &q::OUTRUN_WORDS
        } else {
            &[0]
        };
        let mut never = Vec::new();
        let mut count = 0;
        for &voice in voices {
            let words = [8, 1, voice];
            for entry in 0.. {
                let Some(place) = set.place_of(class, &words, entry) else {
                    break;
                };
                count += 1;
                if !reached.contains(&place) {
                    never.push((voice, entry));
                }
                match nis_audio::read_stream(&set.path, place) {
                    Ok((_, stream)) => {
                        rates.insert(stream.rate);
                        let channels = 1;
                        seconds +=
                            stream.samples.len() as f64 / channels as f64 / f64::from(stream.rate);
                        let flaws = stream_flaws(&stream.samples, channels, stream.rate);
                        if !flaws.is_empty() {
                            println!(
                                "{name} voice {voice:#X} entry {entry}: {}",
                                flaws.join("; ")
                            );
                            flags += 1;
                        }
                    }
                    Err(error) => {
                        println!("{name} voice {voice:#X} entry {entry}: {error}");
                        flags += 1;
                    }
                }
            }
        }
        lines += count;
        println!(
            "{name}: {count} of {} lines, asked by none of the port's requests: {} {:?}",
            set.entries(class),
            never.len(),
            &never[..never.len().min(40)]
        );
    }
    println!(
        "-- {lines} lines, {seconds:.0} s at {rates:?} Hz decoded in {:.0} s, {} requests, {flags} flagged",
        started.elapsed().as_secs_f32(),
        requests.len()
    );
}

/// The soundtrack: every stream of the map, the songs and the ambiences that
/// name them.
fn music(game: &Game) {
    println!("== music");
    let path = game.root.join(music_map::ARCHIVE);
    let path = path.to_string_lossy();
    let mut flags = 0;
    let mut named = BTreeMap::<usize, Vec<String>>::new();
    for (n, song) in music_map::SONG_TABLE.iter().enumerate() {
        named
            .entry(song.stream)
            .or_default()
            .push(format!("song {n} {}", song.title));
        if [song.title, song.artist, song.album]
            .iter()
            .any(|t| t.is_empty())
        {
            println!(
                "song {n}: {:?} by {:?} on {:?}",
                song.title, song.artist, song.album
            );
        }
    }
    for n in 0..music_map::AMBIENCES {
        match music_map::ambience_stream(n) {
            Some(stream) => named
                .entry(stream)
                .or_default()
                .push(format!("ambience {n}")),
            None => println!("ambience {n}: no stream"),
        }
    }
    let threads: Vec<_> = (0..4)
        .map(|k| {
            let path = path.to_string();
            std::thread::spawn(move || {
                let mut told = Vec::new();
                for index in (0..music_map::STREAMS).filter(|i| i % 4 == k) {
                    let (file, mus, map) = music_map::open(&path).expect("the soundtrack");
                    let Some((base, limit)) = music_map::stream_bounds(&mus, &map, index) else {
                        told.push((index, 0.0, vec!["no bounds".to_string()]));
                        continue;
                    };
                    let stream =
                        music_decode::Stream::open(file, mp3::Decoder::default(), base, limit);
                    let mut stream = match stream {
                        Ok(stream) => stream,
                        Err(error) => {
                            told.push((index, 0.0, vec![error]));
                            continue;
                        }
                    };
                    let mut out = Vec::new();
                    let mut flaws = Vec::new();
                    while !stream.finished() {
                        if let Err(error) = stream.fill(&mut out, 32_000) {
                            flaws.push(error);
                            break;
                        }
                    }
                    let rate = stream.header.sample_rate;
                    if out.len() / 2 != stream.header.samples {
                        flaws.push(format!(
                            "{} samples of the header's {}",
                            out.len() / 2,
                            stream.header.samples
                        ));
                    }
                    if stream.stats.errors > 0 {
                        flaws.push(format!("{} errors", stream.stats.errors));
                    }
                    let seconds = out.len() as f64 / 2.0 / f64::from(rate);
                    let says = f64::from(map.samples[index].duration_ms) / 1_000.0;
                    if (seconds - says).abs() > 0.05 {
                        flaws.push(format!("{seconds:.2} s, the map says {says:.2}"));
                    }
                    flaws.extend(stream_flaws(&out, 2, rate));
                    told.push((index, seconds, flaws));
                }
                told
            })
        })
        .collect();
    let mut told: Vec<_> = threads
        .into_iter()
        .flat_map(|t| t.join().unwrap())
        .collect();
    told.sort_by_key(|t| t.0);
    for (index, seconds, flaws) in &told {
        let names = named
            .get(index)
            .map_or("named by nothing".to_string(), |n| n.join(", "));
        if !flaws.is_empty() || !named.contains_key(index) {
            println!(
                "stream {index}, {seconds:.0} s, {names}: {}",
                flaws.join("; ")
            );
            flags += 1;
        }
    }
    println!(
        "-- {} streams, {:.0} s, {flags} flagged",
        told.len(),
        told.iter().map(|t| t.1).sum::<f64>()
    );
}

/// The movies' sound.
fn movies(game: &Game) {
    println!("== movies");
    let mut flags = 0;
    let mut count = 0;
    let mut seconds = 0.0;
    let mut names: Vec<PathBuf> = std::fs::read_dir(game.root.join("MOVIES"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    names.sort();
    for path in names {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Some(movie) = ea_movie::parse(&bytes) else {
            println!("{name}: not a movie ({} bytes)", bytes.len());
            continue;
        };
        count += 1;
        let Some(audio) = movie.audio else {
            println!("{name}: no sound, {} frames", movie.frame_count);
            flags += 1;
            continue;
        };
        let mut decoder = ea_movie::AudioDecoder::default();
        let mut out = Vec::new();
        let mut flaws = Vec::new();
        for (n, block) in movie.audio_blocks.iter().enumerate() {
            if decoder.block(block, audio.channels, &mut out).is_none() {
                flaws.push(format!("block {n} of {} short", movie.audio_blocks.len()));
            }
        }
        let frames = out.len() / audio.channels.max(1);
        if frames < audio.samples as usize {
            flaws.push(format!(
                "{frames} samples of the header's {}",
                audio.samples
            ));
        }
        let sound = f64::from(audio.samples) / f64::from(audio.rate);
        let picture = f64::from(movie.frame_count) / f64::from(movie.rate);
        if (sound - picture).abs() > 0.25 {
            flaws.push(format!(
                "{sound:.2} s of sound over {picture:.2} s of picture"
            ));
            // What plays after the picture's last frame.
            let after = (picture * f64::from(audio.rate)) as usize * audio.channels;
            if let Some(tail) = out.get(after..).filter(|t| !t.is_empty()) {
                flaws.push(format!(
                    "the sound after the picture peaks at {}",
                    judge(tail).peak
                ));
            }
        }
        flaws.extend(stream_flaws(&out, audio.channels, audio.rate));
        seconds += sound;
        if !flaws.is_empty() {
            println!("{name}: {}", flaws.join("; "));
            flags += 1;
        }
    }
    println!("-- {count} movies, {seconds:.0} s, {flags} flagged");
}

/// The busiest drive: the player's car, the racers' most sounding (seven),
/// traffic about them, the fountains, a train, the rain, a hit or a landing a
/// second and scrapes, with the voices the engines, the music and two streams
/// hold beside them, as the runlogs' `holders` give them.
fn busiest(game: &mut Game) {
    println!("== busiest");
    let mut flags = 0;
    for (what, racers, traffic) in [("a race", 7, 4), ("free roam", 5, 12)] {
        let mut rig = Rig::new();
        // Two Ginsu streams, the player's six AEMS voices and each racer's
        // two, the music's two channels, a speech and a thunder.
        for _ in 0..2 + 2 + 2 {
            let _ = rig
                .sum
                .effects_mut()
                .pool
                .take(1, voice_pool::STREAM_PRIORITY);
        }
        for _ in 0..6 + 2 * racers {
            let _ = rig.sum.effects_mut().pool.take(1, 100);
        }
        let others = rig.sum.effects().pool.active();
        let own = setup(9, 2);
        let mut banks = own.banks();
        banks.extend(car_sounds::world_banks());
        rig.load(game, banks);
        let mut sounds = car_sounds::CarSounds::new(own, 0);
        sounds.patterns = game
            .read("GLOBAL/InGameCommon.bun")
            .map(|b| Arc::new(car_sounds::Patterns::parse(&b)));
        let loud = sound_mix::Channels([Some(9_000 | 32_768 << 16); 16]);
        let channels = car_sounds::RacerChannels {
            turbo: loud,
            nitrous: loud,
            skids: loud,
            stereo: loud,
        };
        let mut opponents: Vec<car_sounds::RacerSounds> = (0..racers)
            .map(|n| {
                car_sounds::RacerSounds::new(
                    own,
                    n,
                    car_sounds::Stereo::new(n % 2 == 0, n as u32 % 2),
                )
            })
            .collect();
        let mut places = world_sounds::WorldSounds::default();
        let mut rain = weather_sound::WeatherSound::default();
        rain.mix = Some([9_000, 9_000]);
        let listener = world_sounds::Listener {
            position: [0.0; 2],
            axis: [1.0, 0.0],
        };
        let mut commands = Vec::new();
        let dt = 1.0 / 30.0;
        let mut by_slot = BTreeMap::<usize, usize>::new();
        for n in 0..(60.0 / dt) as usize {
            let t = n as f64 * dt;
            let mut input = driven(&own, t, dt);
            // A hit every 1.5 s, a scrape half of the drive, the surfaces
            // turning each second.
            if n % 45 == 0 {
                let hit = contact_sound::Hit {
                    id: n as u32,
                    car: contact_sound::PLAYER,
                    pair: contact_sound::Pair::World,
                    class: contact_sound::Class::World,
                    kind: 2,
                    strength: 100,
                    ordinal: (n / 45) % 60,
                    receiver: Some(0),
                    point: [0.0; 3],
                    splash: None,
                };
                sounds.hit(&hit, Some(loud), &mut commands);
            }
            input.surfaces = [if n % 60 < 30 { 1 } else { 5 }; 4];
            let rig_ref = &rig;
            let alive = |h| rig_ref.alive(h);
            sounds.update(&input, &alive, &mut commands);
            for (k, racer) in opponents.iter_mut().enumerate() {
                let theirs = driven(&own, t + 1.7 * k as f64, dt);
                racer.update(
                    &car_sounds::RacerInput {
                        dt: dt as f32,
                        turbo: car_sounds::TurboReading {
                            signal: theirs.pedal,
                            x: theirs.rpm / own.limit,
                            throttle: theirs.pedal,
                            shifting: false,
                        },
                        nitrous_stage: theirs.nitrous_stage,
                        nitrous_boosting: theirs.nitrous_boosting,
                        skids: car_sounds::SkidReading::default(),
                        surfaces: theirs.surfaces,
                        dyno_rollers: false,
                    },
                    &channels,
                    &alive,
                    &mut commands,
                );
            }
            let cars: Vec<world_sounds::TrafficSource> = (0..traffic)
                .map(|k| world_sounds::TrafficSource {
                    shown: true,
                    position: [10.0 + 12.0 * ((k as f64 + t) % 12.0) as f32, 4.0, 0.0],
                    speed: 14.0,
                    velocity: [14.0, 0.0],
                    horn: (k % 3 == 0).then_some((5 + k as u32 % 3, 1.0)),
                    car_type: Some(40),
                })
                .collect();
            places.update(&cars, true, [0.0; 3], listener, dt as f32, &mut commands);
            places.update_train(&[Some([20.0, 0.0, 0.0])], [0.0; 3], listener, &mut commands);
            rain.update(
                &weather_sound::Frame {
                    asked: if n == 0 {
                        &[weather::Sound::CreateWeather]
                    } else {
                        &[]
                    },
                    event: true,
                    stop_word: 0,
                    view: 1,
                    watched: Default::default(),
                    dt: dt as f32,
                },
                &alive,
                &mut commands,
            );
            rig.send(&mut commands);
            rig.frame(dt);
            let mut now = BTreeMap::<usize, usize>::new();
            for (_, slot, _, instance) in rig.sum.effects().playing() {
                *now.entry(slot).or_default() += instance.patches().count();
            }
            for (slot, count) in now {
                let most = by_slot.entry(slot).or_default();
                *most = (*most).max(count);
            }
        }
        let pool = &rig.sum.effects().pool;
        println!(
            "{what}, {racers} racers and {traffic} traffic cars: pool most {} of {} ({others} the other sources'), stolen {}, refused {}; starts refused {} {:?}; each slot's most {by_slot:?}; the effects' peak {:.0}",
            rig.voices,
            voice_pool::VOICES,
            pool.stolen,
            pool.refused,
            rig.refused.len(),
            rig.refused.iter().collect::<BTreeSet<_>>(),
            rig.loud
        );
        flags += usize::from(!rig.refused.is_empty() || pool.refused > 0);
    }
    println!("-- {flags} flagged");
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next() else {
        eprintln!("Usage: soundsweep <nfsu2 dir> [part ...]");
        std::process::exit(2);
    };
    let parts: Vec<String> = args.collect();
    let wants = |part: &str| parts.is_empty() || parts.iter().any(|p| p == part);
    let mut game = Game {
        root: PathBuf::from(root),
        banks: BTreeMap::new(),
    };
    if wants("banks") {
        banks(&game);
    }
    if wants("engines") {
        engines(&game);
    }
    if wants("maps") {
        maps(&game);
    }
    if wants("stops") {
        stops(&mut game);
    }
    if wants("cars") {
        cars(&mut game);
    }
    if wants("surfaces") {
        surfaces(&mut game);
    }
    if wants("world") {
        world(&mut game);
    }
    if wants("patterns") {
        patterns(&mut game);
    }
    if wants("frontend") {
        frontend(&mut game);
    }
    if wants("streams") {
        streams(&game);
    }
    if wants("speech") {
        speech(&game);
    }
    if wants("music") {
        music(&game);
    }
    if wants("movies") {
        movies(&game);
    }
    if wants("busiest") {
        busiest(&mut game);
    }
    if wants("leaks") {
        leaks(&mut game);
    }
}
