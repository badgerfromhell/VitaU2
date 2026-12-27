//! The setup: prepares the Vita port's card folder from an installed
//! copy of the PC game. Without arguments it opens the window; with any,
//! it runs in the console (`--help`).

#![windows_subsystem = "windows"]

mod check;
mod cli;
mod cook;
mod detect;
mod files;
mod gui;
mod job;
mod known_files;
mod manifest;
mod notes;
mod saves;

// The port's own modules, one source for both.
#[path = "../../src/save_manual.rs"]
#[allow(dead_code)]
mod save_manual;
#[path = "../../src/user_art.rs"]
#[allow(dead_code)]
mod user_art;

// The port's cook (`cook_driver`, `movie_cook`) and the modules it reads
// through `crate::`, as `src/bin/cookall.rs` and `src/bin/moviecook.rs`
// declare them. Left out of the setup's own tests: their tests need the
// rest of the port (they run in the port's builds).
#[path = "../../src/accel_trans.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod accel_trans;
#[path = "../../src/aems.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod aems;
#[path = "../../src/aems_data.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod aems_data;
#[path = "../../src/ai_driver.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod ai_driver;
#[path = "../../src/ai_driver_tables.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod ai_driver_tables;
#[path = "../../src/ai_steering.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod ai_steering;
#[path = "../../src/car_audio.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod car_audio;
#[path = "../../src/car_light.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod car_light;
#[path = "../../src/car_materials.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod car_materials;
#[path = "../../src/collision_source.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod collision_source;
#[path = "../../src/cook_driver.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod cook_driver;
#[path = "../../src/crc32.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod crc32;
#[path = "../../src/drivable_sections.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../../src/drive_backing.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod drive_backing;
#[path = "../../src/dyno_rollers.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod dyno_rollers;
#[path = "../../src/ea_movie.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod ea_movie;
#[path = "../../src/gear_change.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod gear_change;
#[path = "../../src/movie_cook.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod movie_cook;
#[path = "../../src/movie_mvh.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod movie_mvh;
#[path = "../../src/native_math.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod native_math;
#[path = "../../src/original_barriers.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod original_barriers;
#[path = "../../src/race_barriers.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod race_barriers;
#[path = "../../src/record_cook.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod record_cook;
#[path = "../../src/region_cook.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod region_cook;
#[path = "../../src/region_geometry.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod region_geometry;
#[path = "../../src/route_network.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod route_network;
#[path = "../../src/scenery_groups.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod scenery_groups;
#[path = "../../src/scenery_woosh.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod scenery_woosh;
#[path = "../../src/sky.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod sky;
#[path = "../../src/smokeables.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod smokeables;
#[path = "../../src/sound_tables.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod sound_tables;
#[path = "../../src/spec_json.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod spec_json;
#[path = "../../src/surface_height.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod surface_height;
#[path = "../../src/texture_anim.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod texture_anim;
#[path = "../../src/track_region.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod track_region;
#[path = "../../src/track_streamer.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod track_streamer;
#[path = "../../src/vecmath.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod vecmath;
#[path = "../../src/vita_residency.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod vita_residency;
#[path = "../../src/vita_stream.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod vita_stream;
#[path = "../../src/vita_supplements.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod vita_supplements;
#[path = "../../src/vp6.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod vp6;
#[path = "../../src/world.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world;
#[path = "../../src/world_anim.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_anim;
#[path = "../../src/world_collision.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_collision;
#[path = "../../src/world_effects.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_effects;
#[path = "../../src/world_flares.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_flares;
#[path = "../../src/world_lights.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_lights;
#[path = "../../src/world_region.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_region;
#[path = "../../src/world_scene.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_scene;
#[path = "../../src/world_semantics.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_semantics;
#[path = "../../src/world_texture_decode.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_texture_decode;
#[path = "../../src/world_topology.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_topology;
#[path = "../../src/world_tpk.rs"]
#[cfg(not(test))]
#[allow(dead_code)]
mod world_tpk;

// The cook's dependency, unused by the setup's own tests.
#[cfg(test)]
use gizmo_nfs as _;

/// The save keys `save_manual`'s own test reads; that test runs in the
/// port's build, where the full lists are.
#[cfg(test)]
mod savegame {
    pub const TUNING_PROFILE_KEYS: [&str; 0] = [];
    pub const TUNING_SETTING_KEYS: [&str; 0] = [];
    pub const PERFORMANCE_KEYS: [&str; 0] = [];
    pub const MESSAGE_FLAGS: [&str; 0] = [];
    pub const MESSAGE_OVERRIDES: [&str; 0] = [];
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        gui::run();
    } else {
        std::process::exit(cli::run(&args));
    }
}
