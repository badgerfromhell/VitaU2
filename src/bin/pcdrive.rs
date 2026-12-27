#![allow(dead_code, unused_parens)]
// The allocation error hook, as `main.rs` sets it (`worker_guard`'s test).
#![feature(alloc_error_hook)]

// Vita-runtime module. Included here only so its regression tests run on the
// host: main.rs builds for armv7-sony-vita and cannot be tested directly.
#[path = "../boot_request.rs"]
mod boot_request;
#[allow(dead_code)]
#[path = "../camera_constraint.rs"]
mod camera_constraint;
#[allow(dead_code)]
#[path = "../car_damage.rs"]
mod car_damage;
#[allow(dead_code)]
#[path = "../collision_source.rs"]
mod collision_source;
#[allow(dead_code)]
#[path = "../contact_sound.rs"]
mod contact_sound;
#[allow(dead_code)]
#[path = "../crc32.rs"]
mod crc32;
#[allow(dead_code)]
#[path = "../custom_hud.rs"]
mod custom_hud;
#[allow(dead_code)]
#[path = "../depth_of_field.rs"]
mod depth_of_field;
#[allow(dead_code)]
#[path = "../dialog_focus.rs"]
mod dialog_focus;
#[allow(dead_code)]
#[path = "../drag_lanes.rs"]
mod drag_lanes;
#[allow(dead_code)]
#[path = "../drag_rules.rs"]
mod drag_rules;
#[allow(dead_code)]
#[path = "../draw_refusals.rs"]
mod draw_refusals;
#[allow(dead_code)]
#[path = "../drawn_walls.rs"]
mod drawn_walls;
#[allow(dead_code)]
#[path = "../drift_score.rs"]
mod drift_score;
#[allow(dead_code)]
#[path = "../drive_backing.rs"]
mod drive_backing;

#[path = "../gpu_span.rs"]
mod gpu_span;

#[path = "../accel_trans.rs"]
mod accel_trans;
#[path = "../aems.rs"]
#[allow(dead_code)]
mod aems;
#[path = "../aems_data.rs"]
#[allow(dead_code)]
mod aems_data;
#[allow(dead_code)]
#[path = "../ai_actions.rs"]
mod ai_actions;
#[allow(dead_code)]
#[path = "../ai_alternative.rs"]
mod ai_alternative;
#[path = "../ai_chase.rs"]
mod ai_chase;
#[allow(dead_code)]
#[path = "../ai_collection.rs"]
mod ai_collection;
#[allow(dead_code)]
#[path = "../ai_controller.rs"]
mod ai_controller;
#[allow(dead_code)]
#[path = "../ai_driver.rs"]
mod ai_driver;
#[allow(dead_code)]
#[path = "../ai_driver_tables.rs"]
mod ai_driver_tables;
#[path = "../ai_engine_sound.rs"]
mod ai_engine_sound;
#[allow(dead_code)]
#[path = "../ai_mellow.rs"]
mod ai_mellow;
#[allow(dead_code)]
#[path = "../ai_nitrous.rs"]
mod ai_nitrous;
#[allow(dead_code)]
#[path = "../ai_opponent_car.rs"]
mod ai_opponent_car;
#[allow(dead_code)]
#[path = "../ai_pace.rs"]
mod ai_pace;
#[allow(dead_code)]
#[path = "../ai_planner.rs"]
mod ai_planner;
#[allow(dead_code)]
#[path = "../ai_planner_tables.rs"]
mod ai_planner_tables;
#[allow(dead_code)]
#[path = "../ai_racer.rs"]
mod ai_racer;
#[allow(dead_code)]
#[path = "../ai_route.rs"]
mod ai_route;
#[allow(dead_code)]
#[path = "../ai_steering.rs"]
mod ai_steering;
#[allow(dead_code)]
#[path = "../ai_test_race.rs"]
mod ai_test_race;
#[path = "../car_contact.rs"]
mod car_contact;
#[path = "../chassis_contact.rs"]
mod chassis_contact;
#[path = "../chassis_simplex.rs"]
mod chassis_simplex;
#[path = "../chyron.rs"]
#[allow(dead_code)]
mod chyron;
#[path = "../clock_governor.rs"]
mod clock_governor;
#[path = "../controls_figure.rs"]
#[allow(dead_code)]
mod controls_figure;
#[path = "../controls_menu.rs"]
#[allow(dead_code)]
mod controls_menu;
#[path = "../credits.rs"]
#[allow(dead_code)]
mod credits;
#[path = "../decal_view.rs"]
#[allow(dead_code)]
mod decal_view;
#[path = "../dev_list.rs"]
#[allow(dead_code)]
mod dev_list;
#[path = "../fe_text.rs"]
#[allow(dead_code)]
mod fe_text;
#[path = "../fe_touch.rs"]
#[allow(dead_code)]
mod fe_touch;
#[path = "../feng.rs"]
#[allow(dead_code)]
mod feng;
#[path = "../feng_census.rs"]
#[allow(dead_code)]
mod feng_census;
#[path = "../floor_preview.rs"]
#[allow(dead_code)]
mod floor_preview;
#[path = "../floor_reflection.rs"]
mod floor_reflection;
#[path = "../fork_join.rs"]
mod fork_join;
#[path = "../frame_hold.rs"]
mod frame_hold;
#[path = "../free_run.rs"]
#[allow(dead_code)]
mod free_run;
#[path = "../front_end.rs"]
#[allow(dead_code)]
mod front_end;
#[path = "../front_end_icons.rs"]
#[allow(dead_code)]
mod front_end_icons;
#[path = "../front_end_menu.rs"]
#[allow(dead_code)]
mod front_end_menu;
#[path = "../g_meter.rs"]
mod g_meter;
#[path = "../garage_camera.rs"]
#[allow(dead_code)]
mod garage_camera;
#[path = "../garage_views.rs"]
#[allow(dead_code)]
mod garage_views;
#[cfg(test)]
#[path = "../gather_replay.rs"]
mod gather_replay;
#[path = "../gear_change.rs"]
mod gear_change;
#[path = "../headlight_pool.rs"]
#[allow(dead_code)]
mod headlight_pool;
#[path = "../help_bar.rs"]
#[allow(dead_code)]
mod help_bar;
#[path = "../language.rs"]
#[allow(dead_code)]
mod language;
#[path = "../my_cars.rs"]
#[allow(dead_code)]
mod my_cars;
#[path = "../pad_analog.rs"]
#[allow(dead_code)]
mod pad_analog;
#[path = "../pad_bindings.rs"]
#[allow(dead_code)]
mod pad_bindings;
#[path = "../pad_ports.rs"]
#[allow(dead_code)]
mod pad_ports;
#[path = "../pad_rumble.rs"]
#[allow(dead_code)]
mod pad_rumble;
#[path = "../profile_name.rs"]
#[allow(dead_code)]
mod profile_name;
#[path = "../profiles.rs"]
#[allow(dead_code)]
mod profiles;
#[path = "../rear_zones.rs"]
#[allow(dead_code)]
mod rear_zones;
#[path = "../save_file.rs"]
#[allow(dead_code)]
mod save_file;
#[path = "../save_flow.rs"]
#[allow(dead_code)]
mod save_flow;
#[path = "../save_manual.rs"]
#[allow(dead_code)]
mod save_manual;
#[path = "../save_names.rs"]
#[allow(dead_code)]
mod save_names;
#[path = "../savegame.rs"]
#[allow(dead_code)]
mod savegame;
#[path = "../settings_store.rs"]
#[allow(dead_code)]
mod settings_store;
#[path = "../shader_notice.rs"]
#[allow(dead_code)]
mod shader_notice;
#[path = "../shader_programs.rs"]
mod shader_programs;
#[path = "../shop_scene.rs"]
#[allow(dead_code)]
mod shop_scene;
#[path = "../shop_set.rs"]
#[allow(dead_code)]
mod shop_set;
#[path = "../showroom.rs"]
#[allow(dead_code)]
mod showroom;
#[cfg(test)]
#[path = "../spec_json.rs"]
mod spec_json;
#[path = "../start_fault.rs"]
#[allow(dead_code)]
mod start_fault;
#[path = "../trax_screen.rs"]
#[allow(dead_code)]
mod trax_screen;
#[path = "../user_art.rs"]
#[allow(dead_code)]
mod user_art;
// The sound threads' ticks counted (the push's group 34): this binary's one
// global allocator, its tests' alone.
#[cfg(test)]
#[path = "../alloc_count.rs"]
mod alloc_count;
#[cfg(test)]
#[global_allocator]
static COUNTING: alloc_count::Counting = alloc_count::Counting;
#[path = "../vecmath.rs"]
mod vecmath;
#[path = "../view_cone.rs"]
#[allow(dead_code)]
mod view_cone;
#[path = "../vita_controls.rs"]
#[allow(dead_code)]
mod vita_controls;

#[path = "../bloom.rs"]
#[allow(dead_code)]
mod bloom;
#[path = "../camera_align.rs"]
mod camera_align;
#[path = "../camera_shake.rs"]
#[allow(dead_code)]
mod camera_shake;
#[allow(dead_code)]
#[path = "../car_neon.rs"]
mod car_neon;
#[path = "../career_rewards.rs"]
#[allow(dead_code)]
mod career_rewards;
#[path = "../career_speech.rs"]
#[allow(dead_code)]
mod career_speech;
#[path = "../cash_hud.rs"]
#[allow(dead_code)]
mod cash_hud;
#[path = "../drivable_sections.rs"]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../fe_screen_sounds.rs"]
#[allow(dead_code)]
mod fe_screen_sounds;
#[path = "../fe_sounds.rs"]
#[allow(dead_code)]
mod fe_sounds;
#[path = "../generic_dialog.rs"]
#[allow(dead_code)]
mod generic_dialog;
#[path = "../geometry_pieces.rs"]
mod geometry_pieces;
#[path = "../heap_room.rs"]
#[allow(dead_code)]
mod heap_room;
#[path = "../hud_lines.rs"]
#[allow(dead_code)]
mod hud_lines;
#[path = "../lamp_trail.rs"]
#[allow(dead_code)]
mod lamp_trail;
#[path = "../lan_bridge.rs"]
#[allow(dead_code)]
mod lan_bridge;
#[cfg(test)]
#[path = "../lan_contact_tests.rs"]
mod lan_contact_tests;
#[path = "../lan_cost.rs"]
#[allow(dead_code)]
mod lan_cost;
#[path = "../lan_hud.rs"]
#[allow(dead_code)]
mod lan_hud;
#[path = "../lan_outrun.rs"]
mod lan_outrun;
#[path = "../lan_race.rs"]
#[allow(dead_code)]
mod lan_race;
#[path = "../lan_screens.rs"]
#[allow(dead_code)]
mod lan_screens;
#[path = "../lan_touch.rs"]
#[allow(dead_code)]
mod lan_touch;
#[path = "../light_trails.rs"]
#[allow(dead_code)]
mod light_trails;
#[path = "../magazine_task.rs"]
#[allow(dead_code)]
mod magazine_task;
#[cfg(test)]
#[path = "../mem_move.rs"]
mod mem_move;
#[cfg(test)]
#[path = "../merge_reference.rs"]
mod merge_reference;
#[path = "../microtalk.rs"]
mod microtalk;
#[path = "../minimap.rs"]
mod minimap;
#[path = "../net_clock.rs"]
#[allow(dead_code)]
mod net_clock;
#[cfg(test)]
#[path = "../net_fuzz.rs"]
mod net_fuzz;
#[path = "../net_link.rs"]
#[allow(dead_code)]
mod net_link;
#[path = "../net_node.rs"]
#[allow(dead_code)]
mod net_node;
#[path = "../net_remote_car.rs"]
#[allow(dead_code)]
mod net_remote_car;
#[path = "../net_session.rs"]
#[allow(dead_code)]
mod net_session;
#[path = "../net_test.rs"]
#[allow(dead_code)]
mod net_test;
#[path = "../net_wire.rs"]
#[allow(dead_code)]
mod net_wire;
#[path = "../nis_audio.rs"]
#[allow(dead_code)]
mod nis_audio;
#[path = "../nis_stream.rs"]
#[allow(dead_code)]
mod nis_stream;
#[path = "../panorama_hold.rs"]
#[allow(dead_code)]
mod panorama_hold;
#[cfg(test)]
#[path = "../rim_light_tests.rs"]
mod rim_light_tests;
#[path = "../shop_purge.rs"]
#[allow(dead_code)]
mod shop_purge;
#[path = "../unique_task.rs"]
#[allow(dead_code)]
mod unique_task;
// The race intros (item 157, O7): the scene's frame tracks, cars, camera,
// events, selection and lifecycle.
#[allow(dead_code)]
#[path = "../car_carbon.rs"]
mod car_carbon;
#[path = "../gpu_timer.rs"]
#[allow(dead_code)]
mod gpu_timer;
#[path = "../nis_actions.rs"]
mod nis_actions;
#[path = "../nis_actor_mesh.rs"]
mod nis_actor_mesh;
#[path = "../nis_actors.rs"]
mod nis_actors;
#[path = "../nis_bundle.rs"]
mod nis_bundle;
#[path = "../nis_camera.rs"]
mod nis_camera;
#[path = "../nis_cars.rs"]
mod nis_cars;
#[allow(dead_code)]
#[path = "../nis_ending.rs"]
mod nis_ending;
#[path = "../nis_events.rs"]
mod nis_events;
#[path = "../nis_frames.rs"]
mod nis_frames;
#[path = "../nis_intro.rs"]
mod nis_intro;
#[path = "../nis_mover.rs"]
mod nis_mover;
#[path = "../nis_scene.rs"]
mod nis_scene;
#[path = "../nis_select.rs"]
mod nis_select;
#[path = "../no_ground.rs"]
mod no_ground;
#[allow(dead_code)]
#[path = "../options_canon.rs"]
mod options_canon;
#[path = "../original_ground.rs"]
mod original_ground;
#[path = "../outrun_hud.rs"]
mod outrun_hud;
#[cfg(test)]
#[path = "../outrun_sweep.rs"]
mod outrun_sweep;
#[path = "../overturn_reset.rs"]
mod overturn_reset;
#[path = "../owed.rs"]
#[allow(dead_code)]
mod owed;
#[path = "../pass_cost.rs"]
#[allow(dead_code)]
mod pass_cost;
#[path = "../pause_menu.rs"]
mod pause_menu;
#[allow(dead_code)]
#[path = "../pc_profile.rs"]
mod pc_profile;
#[allow(dead_code)]
#[path = "../pcm_check.rs"]
mod pcm_check;
#[path = "../photo_shoot.rs"]
#[allow(dead_code)]
mod photo_shoot;
#[path = "../player_car.rs"]
mod player_car;
#[allow(dead_code)]
#[path = "../player_physics.rs"]
mod player_physics;
#[cfg(test)]
#[path = "../player_sweep.rs"]
mod player_sweep;
#[allow(dead_code)]
#[path = "../player_tracker.rs"]
mod player_tracker;
#[cfg(test)]
#[path = "../race_sweep.rs"]
mod race_sweep;
#[cfg(test)]
#[path = "../racer_sweep.rs"]
mod racer_sweep;
// The sweeps' cook in memory (`SWEEP_COOK=memory`).
#[cfg(test)]
#[allow(dead_code)]
#[path = "../cook_driver.rs"]
mod cook_driver;
#[path = "../region_geometry.rs"]
mod region_geometry;
#[path = "../region_scenes.rs"]
mod region_scenes;
#[path = "../run_marks.rs"]
mod run_marks;
#[path = "../test_list.rs"]
mod test_list;
#[cfg(test)]
#[path = "../traffic_sweep.rs"]
mod traffic_sweep;
#[cfg(test)]
#[path = "../upright_sweep.rs"]
mod upright_sweep;
#[path = "../world_map.rs"]
#[allow(dead_code)]
mod world_map;
#[cfg(test)]
#[path = "../world_sweep.rs"]
mod world_sweep;

#[path = "../ai_belt.rs"]
#[allow(dead_code)]
mod ai_belt;
#[allow(dead_code)]
#[path = "../bank.rs"]
mod bank;
#[path = "../car_aero.rs"]
mod car_aero;
#[path = "../car_audio.rs"]
mod car_audio;
#[allow(dead_code)]
#[path = "../car_body.rs"]
#[allow(dead_code)]
mod car_body;
#[allow(dead_code)]
#[path = "../car_camera.rs"]
mod car_camera;
#[allow(dead_code)]
#[path = "../car_customisation.rs"]
mod car_customisation;
#[allow(dead_code)]
#[path = "../car_decals.rs"]
mod car_decals;
#[path = "../car_draft.rs"]
mod car_draft;
#[allow(dead_code)]
#[path = "../car_driveline.rs"]
mod car_driveline;
#[path = "../car_dyno.rs"]
#[allow(dead_code)]
mod car_dyno;
#[allow(dead_code)]
#[path = "../car_envmap.rs"]
mod car_envmap;
#[path = "../car_hood.rs"]
mod car_hood;
#[path = "../car_hull.rs"]
mod car_hull;
#[path = "../car_hydraulics.rs"]
#[allow(dead_code)]
mod car_hydraulics;
#[allow(dead_code)]
#[path = "../car_launch_grip.rs"]
mod car_launch_grip;
#[path = "../car_light.rs"]
mod car_light;
#[allow(dead_code)]
#[path = "../car_light_job.rs"]
mod car_light_job;
#[allow(dead_code)]
#[path = "../car_lod.rs"]
mod car_lod;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[allow(dead_code)]
#[path = "../car_nitrous.rs"]
#[allow(dead_code)]
mod car_nitrous;
#[path = "../car_openings.rs"]
#[allow(dead_code)]
mod car_openings;
#[allow(dead_code)]
#[path = "../car_paint.rs"]
mod car_paint;
#[allow(dead_code)]
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[allow(dead_code)]
#[path = "../car_rating.rs"]
mod car_rating;
#[allow(dead_code)]
#[path = "../car_ratings.rs"]
mod car_ratings;
#[allow(dead_code)]
#[path = "../car_reset.rs"]
mod car_reset;
#[allow(dead_code)]
#[path = "../car_rims.rs"]
mod car_rims;
#[allow(dead_code)]
#[path = "../car_shadow.rs"]
mod car_shadow;
#[path = "../car_sounds.rs"]
mod car_sounds;
#[allow(dead_code)]
#[path = "../car_specialties.rs"]
mod car_specialties;
#[path = "../car_spool.rs"]
mod car_spool;
#[allow(dead_code)]
#[path = "../car_style.rs"]
mod car_style;
#[path = "../car_surface.rs"]
mod car_surface;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_trunk_audio.rs"]
#[allow(dead_code)]
mod car_trunk_audio;
#[path = "../car_tuning.rs"]
#[allow(dead_code)]
mod car_tuning;
#[path = "../car_tyre.rs"]
#[allow(dead_code)]
mod car_tyre;
#[path = "../car_upgrades.rs"]
#[allow(dead_code)]
mod car_upgrades;
#[allow(dead_code)]
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../career.rs"]
#[allow(dead_code)]
mod career;
#[path = "../career_car_select.rs"]
mod career_car_select;
#[path = "../career_carry.rs"]
#[allow(dead_code)]
mod career_carry;
#[path = "../career_crib.rs"]
mod career_crib;
#[path = "../career_crib_map.rs"]
#[allow(dead_code)]
mod career_crib_map;
#[path = "../career_dday.rs"]
#[allow(dead_code)]
mod career_dday;
#[path = "../career_districts.rs"]
#[allow(dead_code)]
mod career_districts;
#[path = "../career_field.rs"]
#[allow(dead_code)]
mod career_field;
#[path = "../career_flow.rs"]
#[allow(dead_code)]
mod career_flow;
#[cfg(test)]
#[path = "../career_flow_sweep.rs"]
mod career_flow_sweep;
#[path = "../career_garage.rs"]
mod career_garage;
#[path = "../career_locks.rs"]
#[allow(dead_code)]
mod career_locks;
#[path = "../career_messages.rs"]
#[allow(dead_code)]
mod career_messages;
#[path = "../career_outrun.rs"]
#[allow(dead_code)]
mod career_outrun;
#[path = "../career_post.rs"]
mod career_post;
#[path = "../career_progress.rs"]
#[allow(dead_code)]
mod career_progress;
#[path = "../career_race.rs"]
#[allow(dead_code)]
mod career_race;
#[path = "../career_reset.rs"]
#[allow(dead_code)]
mod career_reset;
#[path = "../career_shoots.rs"]
#[allow(dead_code)]
mod career_shoots;
#[path = "../career_sponsor.rs"]
#[allow(dead_code)]
mod career_sponsor;
#[path = "../career_start.rs"]
mod career_start;
#[path = "../career_story.rs"]
mod career_story;
#[path = "../career_tournament.rs"]
mod career_tournament;
#[path = "../career_tutorial.rs"]
#[allow(dead_code)]
mod career_tutorial;
#[path = "../cheat_codes.rs"]
#[allow(dead_code)]
mod cheat_codes;
#[path = "../cheat_flow.rs"]
#[allow(dead_code)]
mod cheat_flow;
#[allow(dead_code)]
#[path = "../collision_fx.rs"]
mod collision_fx;
#[path = "../cover_photo.rs"]
#[allow(dead_code)]
mod cover_photo;
#[path = "../engage_gate.rs"]
mod engage_gate;
#[path = "../engine_audio.rs"]
mod engine_audio;
#[path = "../event_markers.rs"]
#[allow(dead_code)]
mod event_markers;
#[path = "../file_census.rs"]
#[allow(dead_code)]
mod file_census;
#[path = "../frame_spread.rs"]
#[allow(dead_code)]
mod frame_spread;
#[path = "../gps.rs"]
mod gps;
#[path = "../gps_arrow.rs"]
#[allow(dead_code)]
mod gps_arrow;
#[path = "../gpu_heap.rs"]
mod gpu_heap;
#[allow(dead_code)]
#[path = "../graphics_cart.rs"]
mod graphics_cart;
#[path = "../index_cache.rs"]
#[allow(dead_code)]
mod index_cache;
#[path = "../jump_cam.rs"]
#[allow(dead_code)]
mod jump_cam;
#[path = "../jump_camera.rs"]
#[allow(dead_code)]
mod jump_camera;
#[path = "../jump_flow.rs"]
#[allow(dead_code)]
mod jump_flow;
#[path = "../jump_options.rs"]
#[allow(dead_code)]
mod jump_options;
#[path = "../jump_route.rs"]
#[allow(dead_code)]
mod jump_route;
#[path = "../jump_trigger.rs"]
#[allow(dead_code)]
mod jump_trigger;
#[path = "../jump_world.rs"]
#[allow(dead_code)]
mod jump_world;
#[path = "../mix_map.rs"]
#[allow(dead_code)]
mod mix_map;
#[path = "../mix_sources.rs"]
#[allow(dead_code)]
mod mix_sources;
#[path = "../mix_wiring.rs"]
#[allow(dead_code)]
mod mix_wiring;
#[path = "../objective_dialogue.rs"]
#[allow(dead_code)]
mod objective_dialogue;
#[path = "../objective_progress.rs"]
#[allow(dead_code)]
mod objective_progress;
#[path = "../objective_queue.rs"]
#[allow(dead_code)]
mod objective_queue;
#[path = "../objective_task.rs"]
#[allow(dead_code)]
mod objective_task;
#[allow(dead_code)]
#[path = "../original_barriers.rs"]
mod original_barriers;
#[path = "../physics_step.rs"]
mod physics_step;
#[path = "../placement_wait.rs"]
mod placement_wait;
#[allow(dead_code)]
#[path = "../preculler.rs"]
mod preculler;
#[allow(dead_code)]
#[path = "../props.rs"]
mod props;
#[path = "../quick_race.rs"]
#[allow(dead_code)]
mod quick_race;
#[path = "../quick_race_cars.rs"]
#[allow(dead_code)]
mod quick_race_cars;
#[path = "../quick_race_tracks.rs"]
#[allow(dead_code)]
mod quick_race_tracks;
#[path = "../race_barriers.rs"]
mod race_barriers;
#[path = "../race_board.rs"]
mod race_board;
#[path = "../race_grid.rs"]
mod race_grid;
#[path = "../race_hud.rs"]
mod race_hud;
#[path = "../race_hurry.rs"]
mod race_hurry;
#[path = "../race_knockout.rs"]
mod race_knockout;
#[path = "../race_modes.rs"]
mod race_modes;
#[path = "../race_pause.rs"]
#[allow(dead_code)]
mod race_pause;
#[path = "../race_records.rs"]
mod race_records;
#[path = "../race_results.rs"]
mod race_results;
#[path = "../race_route.rs"]
mod race_route;
#[path = "../race_stats.rs"]
mod race_stats;
#[path = "../race_walk.rs"]
#[allow(dead_code)]
mod race_walk;
#[path = "../rating_meter.rs"]
mod rating_meter;
#[path = "../rearview.rs"]
#[allow(dead_code)]
mod rearview;
#[path = "../record_cook.rs"]
mod record_cook;
#[path = "../record_cull.rs"]
mod record_cull;
#[allow(dead_code)]
#[path = "../record_residency.rs"]
mod record_residency;
#[path = "../region_cook.rs"]
mod region_cook;
#[path = "../render_cell.rs"]
#[allow(dead_code)]
mod render_cell;
#[path = "../replay.rs"]
#[allow(dead_code)]
mod replay;
#[path = "../replay_director.rs"]
#[allow(dead_code)]
mod replay_director;
#[path = "../replay_pause.rs"]
#[allow(dead_code)]
mod replay_pause;
#[path = "../replay_shots.rs"]
#[allow(dead_code)]
mod replay_shots;
#[path = "../replay_snapshots.rs"]
#[allow(dead_code)]
mod replay_snapshots;
#[path = "../reset_ghost.rs"]
mod reset_ghost;
#[allow(dead_code)]
#[path = "../residency_policy.rs"]
mod residency_policy;
#[path = "../reward_choices.rs"]
#[allow(dead_code)]
mod reward_choices;
#[path = "../route_gates.rs"]
#[allow(dead_code)]
mod route_gates;
#[path = "../route_network.rs"]
mod route_network;
#[allow(dead_code)]
#[path = "../route_speeds.rs"]
mod route_speeds;
#[allow(dead_code)]
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../scenery_woosh.rs"]
#[allow(dead_code)]
mod scenery_woosh;
#[allow(dead_code)]
#[allow(dead_code)]
#[path = "../screen_contrast.rs"]
mod screen_contrast;
#[path = "../screen_fx.rs"]
mod screen_fx;
#[path = "../shop_access.rs"]
#[allow(dead_code)]
mod shop_access;
#[allow(dead_code)]
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../shop_saves.rs"]
#[allow(dead_code)]
mod shop_saves;
#[path = "../shops.rs"]
#[allow(dead_code)]
mod shops;
#[path = "../skids.rs"]
#[allow(dead_code)]
mod skids;
#[path = "../sleep_wake.rs"]
#[allow(dead_code)]
mod sleep_wake;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../sms_data.rs"]
#[allow(dead_code)]
mod sms_data;
#[path = "../sms_dispatch.rs"]
#[allow(dead_code)]
mod sms_dispatch;
#[path = "../sms_display.rs"]
#[allow(dead_code)]
mod sms_display;
#[path = "../sms_mailbox.rs"]
#[allow(dead_code)]
mod sms_mailbox;
#[path = "../sms_manager.rs"]
#[allow(dead_code)]
mod sms_manager;
#[path = "../sms_screen.rs"]
#[allow(dead_code)]
mod sms_screen;
#[path = "../sound_bank.rs"]
mod sound_bank;
#[path = "../sound_mix.rs"]
#[allow(dead_code)]
mod sound_mix;
#[path = "../sound_tables.rs"]
mod sound_tables;
#[path = "../sponsor_pages.rs"]
#[allow(dead_code)]
mod sponsor_pages;
#[path = "../status_screen.rs"]
#[allow(dead_code)]
mod status_screen;
#[allow(dead_code)]
#[path = "../stream_errors.rs"]
mod stream_errors;
#[path = "../surface_height.rs"]
mod surface_height;
#[allow(dead_code)]
#[path = "../test_panel.rs"]
mod test_panel;
#[path = "../test_saves.rs"]
mod test_saves;
#[path = "../test_track.rs"]
mod test_track;
#[path = "../text_wrap.rs"]
mod text_wrap;
#[path = "../texture_anim.rs"]
mod texture_anim;
#[path = "../texture_scroll.rs"]
mod texture_scroll;
#[path = "../track_region.rs"]
mod track_region;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../traffic.rs"]
mod traffic;
#[path = "../traffic_avoid.rs"]
#[allow(dead_code)]
mod traffic_avoid;
#[path = "../traffic_collection.rs"]
mod traffic_collection;
#[path = "../traffic_drag.rs"]
#[allow(dead_code)]
mod traffic_drag;
#[path = "../traffic_driver.rs"]
mod traffic_driver;
#[path = "../traffic_horn.rs"]
mod traffic_horn;
#[path = "../traffic_junction.rs"]
#[allow(dead_code)]
mod traffic_junction;
#[path = "../traffic_lanes.rs"]
mod traffic_lanes;
#[path = "../traffic_look.rs"]
#[allow(dead_code)]
mod traffic_look;
#[path = "../traffic_models.rs"]
mod traffic_models;
#[path = "../traffic_race.rs"]
#[allow(dead_code)]
mod traffic_race;
#[path = "../traffic_struck.rs"]
mod traffic_struck;
#[path = "../tuning_menu.rs"]
#[allow(dead_code)]
mod tuning_menu;
#[path = "../tuning_screens.rs"]
#[allow(dead_code)]
mod tuning_screens;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../worker_guard.rs"]
#[allow(dead_code)]
mod worker_guard;
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_effects.rs"]
mod world_effects;
#[path = "../world_flares.rs"]
mod world_flares;
// The racers' ground (item 153), shared with `main.rs`; the real-ground
// race's test (`career_field`) asks it.
#[path = "../alloc_sample.rs"]
mod alloc_sample;
#[allow(dead_code)]
#[path = "../world_ground.rs"]
mod world_ground;
// Not used by pcdrive itself. Pulled in so the run-log row shaping, which only
// ever executes on hardware, still has its tests run by `cargo test`.
#[allow(dead_code)]
#[path = "../career_nis.rs"]
mod career_nis;
#[path = "../chassis_ground.rs"]
mod chassis_ground;
#[allow(dead_code)]
#[path = "../dyno.rs"]
mod dyno;
#[allow(dead_code)]
#[path = "../dyno_flow.rs"]
mod dyno_flow;
#[allow(dead_code)]
#[path = "../dyno_hold.rs"]
mod dyno_hold;
#[allow(dead_code)]
#[path = "../dyno_rollers.rs"]
mod dyno_rollers;
#[allow(dead_code)]
#[path = "../dyno_run.rs"]
mod dyno_run;
#[allow(dead_code)]
#[path = "../dyno_scene.rs"]
mod dyno_scene;
#[allow(dead_code)]
#[path = "../dyno_screens.rs"]
mod dyno_screens;
#[allow(dead_code)]
#[path = "../dyno_setup.rs"]
mod dyno_setup;
#[allow(dead_code)]
#[path = "../ea_movie.rs"]
mod ea_movie;
#[allow(dead_code)]
#[path = "../hud_mask.rs"]
mod hud_mask;
#[path = "../hud_options.rs"]
mod hud_options;
#[allow(dead_code)]
#[path = "../human_pedals.rs"]
mod human_pedals;
#[allow(dead_code)]
#[path = "../human_steering.rs"]
mod human_steering;
#[allow(dead_code)]
#[path = "../launch_timer.rs"]
mod launch_timer;
#[path = "../movie_cook.rs"]
mod movie_cook;
#[path = "../movie_mvh.rs"]
mod movie_mvh;
#[allow(dead_code)]
#[path = "../movie_player.rs"]
mod movie_player;
#[allow(dead_code)]
#[path = "../movie_queue.rs"]
mod movie_queue;
#[allow(dead_code)]
#[path = "../movie_stream.rs"]
mod movie_stream;
#[allow(dead_code)]
#[path = "../sky.rs"]
mod sky;
#[path = "../stability_control.rs"]
mod stability_control;
#[allow(dead_code)]
#[path = "../vita_runlog.rs"]
mod vita_runlog;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[allow(dead_code)]
#[path = "../vita_supplements.rs"]
mod vita_supplements;
#[path = "../vita_vehicle.rs"]
mod vita_vehicle;
#[allow(dead_code)]
#[path = "../voice_pool.rs"]
mod voice_pool;
#[allow(dead_code)]
#[path = "../vp6.rs"]
mod vp6;
#[allow(dead_code)]
#[path = "../wall_contact.rs"]
mod wall_contact;
#[path = "../world.rs"]
mod world;
#[path = "../world_collision.rs"]
mod world_collision;
#[allow(dead_code)]
#[path = "../world_lights.rs"]
mod world_lights;
#[allow(dead_code)]
#[path = "../world_lit.rs"]
mod world_lit;
#[path = "../world_region.rs"]
mod world_region;
#[path = "../world_scene.rs"]
mod world_scene;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_sounds.rs"]
#[allow(dead_code)]
mod world_sounds;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_topology.rs"]
mod world_topology;
#[path = "../world_tpk.rs"]
mod world_tpk;
#[path = "../zone_map.rs"]
mod zone_map;
// The rain (N7): the weather and the regional resources it reads.
#[path = "../ealayer3.rs"]
mod ealayer3;
#[allow(dead_code)]
#[path = "../effect_expr.rs"]
mod effect_expr;
#[allow(dead_code)]
#[path = "../horizon_fog.rs"]
mod horizon_fog;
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
#[allow(dead_code)]
#[path = "../native_math.rs"]
mod native_math;
#[allow(dead_code)]
#[path = "../racer_colour.rs"]
#[allow(dead_code)]
mod racer_colour;
#[path = "../racer_dress.rs"]
mod racer_dress;
#[allow(dead_code)]
#[path = "../racer_look.rs"]
mod racer_look;
#[path = "../racer_look_back.rs"]
mod racer_look_back;
#[path = "../racer_props.rs"]
#[allow(dead_code)]
mod racer_props;
#[allow(dead_code)]
#[path = "../rain.rs"]
mod rain;
#[allow(dead_code)]
#[path = "../rain_camera.rs"]
mod rain_camera;
#[allow(dead_code)]
#[path = "../rain_fog.rs"]
mod rain_fog;
#[allow(dead_code)]
#[path = "../rain_pose.rs"]
mod rain_pose;
#[allow(dead_code)]
#[path = "../rain_precip.rs"]
mod rain_precip;
#[allow(dead_code)]
#[path = "../rain_reflection.rs"]
mod rain_reflection;
#[allow(dead_code)]
#[path = "../rain_render.rs"]
mod rain_render;
#[allow(dead_code)]
#[path = "../rain_tint.rs"]
mod rain_tint;
#[allow(dead_code)]
#[path = "../regional_grid.rs"]
mod regional_grid;
#[allow(dead_code)]
#[path = "../reverb.rs"]
mod reverb;
#[allow(dead_code)]
#[path = "../reverb_fx.rs"]
mod reverb_fx;
#[allow(dead_code)]
#[path = "../weather.rs"]
mod weather;
#[allow(dead_code)]
#[path = "../weather_sound.rs"]
mod weather_sound;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

const PC_RESIDENCY_MARGIN: f32 = 64.0;
// World geometry is uploaded as an unindexed GL_TRIANGLES stream. Every
// upload boundary must therefore land between complete three-vertex
// triangles. 32_768 split two vertices into the next upload and made WebGL
// join unrelated scenery vertices into the long fence/terrain spikes seen in
// dense regions such as A30.
const VERTICES_PER_UPLOAD: usize = 32_766;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct BatchKey {
    texture: i32,
    color: u32,
    shader: u32,
    flags: u32,
    alpha_mode: u8,
}

#[derive(Default)]
struct Batch {
    positions: Vec<f32>,
    normals: Vec<f32>,
    uvs: Vec<f32>,
}

#[derive(Clone, Copy)]
struct DriveSurface {
    triangle: [[f32; 3]; 3],
    priority: u8,
    texture_hash: u32,
    source: u32,
}

#[derive(Clone, Copy)]
struct ObstacleTriangle {
    triangle: [[f32; 3]; 3],
    source: u32,
    role: u8,
}

#[derive(Clone, Copy)]
struct Bounds3 {
    min: [f32; 3],
    max: [f32; 3],
}

struct RenderSource {
    section: i32,
    family: &'static str,
    object: String,
    mesh: String,
    min: [f32; 3],
    max: [f32; 3],
    triangles: usize,
    determinant: f32,
    max_edge: f32,
    up_faces: usize,
    down_faces: usize,
    normal_sum: [f32; 3],
    materials: Vec<RenderMaterialSource>,
}

struct RenderMaterialSource {
    texture_hash: u32,
    texture: String,
    shader: u32,
    flags: u32,
    triangles: usize,
}

impl Bounds3 {
    fn empty() -> Self {
        Self {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        }
    }

    fn include(&mut self, point: [f32; 3]) {
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(point[axis]);
            self.max[axis] = self.max[axis].max(point[axis]);
        }
    }
}

fn append_original_collision(
    record_index: usize,
    record_name: &str,
    collision: &world_collision::WorldCollision,
    surfaces: &mut Vec<[[f32; 3]; 3]>,
    geometry: &mut Vec<ObstacleTriangle>,
    sources: &mut Vec<String>,
    hidden_barriers: &mut usize,
) {
    let mut reference_flags = vec![BTreeSet::<u16>::new(); collision.polygons.len()];
    for reference in &collision.references {
        reference_flags[reference.polygon_index as usize].insert(reference.flags);
    }

    for (polygon_index, polygon) in collision.polygons.iter().enumerate() {
        let triangles = polygon.triangles().collect::<Vec<_>>();
        if !polygon.visible_in_free_roam() {
            *hidden_barriers += triangles.len();
            continue;
        }
        let source = sources.len() as u32;
        sources.push(format!(
            "original {record_name} r{record_index} p{polygon_index} · surface {:04X} flags {:04X} material {:04X} unknown {:04X} · reference-flags {:?}",
            polygon.surface,
            polygon.flags,
            polygon.material,
            polygon.unknown,
            reference_flags[polygon_index],
        ));
        for triangle in triangles {
            if triangle_normal(triangle[0], triangle[1], triangle[2])[2].abs() >= 0.5 {
                surfaces.push(triangle);
            }
            if polygon.supplies_free_roam_body_collision() {
                geometry.push(ObstacleTriangle {
                    triangle,
                    source,
                    role: 0,
                });
            } else {
                *hidden_barriers += 1;
            }
        }
    }
}

fn transform_position(point: [f32; 3], position: [f32; 3], rotation: [[f32; 3]; 3]) -> [f32; 3] {
    [
        position[0]
            + rotation[0][0] * point[0]
            + rotation[1][0] * point[1]
            + rotation[2][0] * point[2],
        position[1]
            + rotation[0][1] * point[0]
            + rotation[1][1] * point[1]
            + rotation[2][1] * point[2],
        position[2]
            + rotation[0][2] * point[0]
            + rotation[1][2] * point[1]
            + rotation[2][2] * point[2],
    ]
}

fn triangle_max_edge(points: [[f32; 3]; 3]) -> f32 {
    [(0usize, 1usize), (1, 2), (2, 0)]
        .into_iter()
        .map(|(a, b)| {
            let delta = [
                points[b][0] - points[a][0],
                points[b][1] - points[a][1],
                points[b][2] - points[a][2],
            ];
            (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt()
        })
        .fold(0.0, f32::max)
}

fn triangle_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];

    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];

    let mut normal = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];

    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
        .sqrt()
        .max(0.000_001);

    for value in &mut normal {
        *value /= length;
    }

    normal
}

fn push_triangle(batch: &mut Batch, points: [[f32; 3]; 3], uvs: [[f32; 2]; 3]) {
    let normal = triangle_normal(points[0], points[1], points[2]);

    for index in 0..3 {
        batch.positions.extend_from_slice(&points[index]);
        batch.normals.extend_from_slice(&normal);
        batch.uvs.extend_from_slice(&uvs[index]);
    }
}

fn car_batches(triangles: &[player_car::CarTriangle]) -> BTreeMap<BatchKey, Batch> {
    let mut batches = BTreeMap::<BatchKey, Batch>::new();

    for triangle in triangles {
        let key = BatchKey {
            texture: triangle.texture.map(|slot| slot as i32).unwrap_or(-1),
            color: pack_color(triangle.base_color),
            shader: 0,
            flags: 0,
            alpha_mode: 3,
        };

        push_triangle(batches.entry(key).or_default(), triangle.p, triangle.uv);
    }

    batches
}

fn pack_color(color: [u8; 3]) -> u32 {
    color[0] as u32 | (color[1] as u32) << 8 | (color[2] as u32) << 16
}

fn unpack_color(color: u32) -> [f32; 3] {
    [
        (color & 0xff) as f32 / 255.0,
        ((color >> 8) & 0xff) as f32 / 255.0,
        ((color >> 16) & 0xff) as f32 / 255.0,
    ]
}

fn world_fallback_color(name: &str) -> [u8; 3] {
    let upper = name.to_ascii_uppercase();

    if upper.contains("ROAD") || upper.contains("STREET") || upper.contains("ASPH") {
        [112, 108, 102]
    } else if upper.contains("TUNNEL") {
        [88, 82, 104]
    } else if upper.contains("TERR") || upper.contains("GRASS") || upper.contains("DIRT") {
        [76, 104, 72]
    } else {
        [104, 108, 116]
    }
}

fn world_batch_color(name: &str, texture_bound: bool) -> [u8; 3] {
    if texture_bound {
        [255, 255, 255]
    } else {
        world_fallback_color(name)
    }
}

fn is_missing_effect_material(label: &str, texture_missing: bool) -> bool {
    if !texture_missing {
        return false;
    }

    let upper = label.to_ascii_uppercase();

    upper.contains("SPOTLIGHT") || upper.contains("LIGHTWALL") || upper.contains("SHOPBEAM")
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);

    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let word = (a << 16) | (b << 8) | c;

        out.push(TABLE[((word >> 18) & 63) as usize] as char);
        out.push(TABLE[((word >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((word >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(word & 63) as usize] as char
        } else {
            '='
        });
    }

    out
}

fn write_float_array(output: &mut String, values: &[f32]) {
    output.push('[');

    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            output.push(',');
        }

        let _ = write!(output, "{value:.5}");
    }

    output.push(']');
}

fn write_u32_array(output: &mut String, values: impl IntoIterator<Item = u32>) {
    output.push('[');
    for (index, value) in values.into_iter().enumerate() {
        if index != 0 {
            output.push(',');
        }
        let _ = write!(output, "{value}");
    }
    output.push(']');
}

fn write_string_array(output: &mut String, values: &[String]) {
    output.push('[');
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            output.push(',');
        }
        let _ = write!(output, "{value:?}");
    }
    output.push(']');
}

fn nearest_surface(surfaces: &[DriveSurface], position: [f32; 2]) -> Option<([f32; 2], f32, f32)> {
    let mut candidates = surfaces
        .iter()
        .filter_map(|surface| {
            let triangle = &surface.triangle;
            let normal = triangle_normal(triangle[0], triangle[1], triangle[2]);
            if normal[2].abs() < 0.7 {
                return None;
            }
            let edges = [(0usize, 1usize), (0usize, 2usize), (1usize, 2usize)];

            let (edge_start, edge_end) = edges.into_iter().max_by(|a, b| {
                let edge_a = [
                    triangle[a.1][0] - triangle[a.0][0],
                    triangle[a.1][1] - triangle[a.0][1],
                ];
                let edge_b = [
                    triangle[b.1][0] - triangle[b.0][0],
                    triangle[b.1][1] - triangle[b.0][1],
                ];
                (edge_a[0] * edge_a[0] + edge_a[1] * edge_a[1])
                    .total_cmp(&(edge_b[0] * edge_b[0] + edge_b[1] * edge_b[1]))
            })?;
            let edge = [
                triangle[edge_end][0] - triangle[edge_start][0],
                triangle[edge_end][1] - triangle[edge_start][1],
            ];
            // Road quads are split along their diagonal. Its midpoint is the
            // safest available center-of-segment spawn candidate; triangle
            // centroids are systematically biased toward one curb.
            let center = [
                (triangle[edge_start][0] + triangle[edge_end][0]) * 0.5,
                (triangle[edge_start][1] + triangle[edge_end][1]) * 0.5,
            ];
            let height = (triangle[edge_start][2] + triangle[edge_end][2]) * 0.5;
            let dx = center[0] - position[0];
            let dy = center[1] - position[1];

            let priority_penalty = match surface.priority {
                3 => 0.0,
                2 => 2_500.0,
                _ => 10_000.0,
            };

            Some((
                dx * dx + dy * dy + priority_penalty,
                surface.priority,
                center,
                height,
                edge[1].atan2(edge[0]),
            ))
        })
        .collect::<Vec<_>>();

    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));

    candidates
        .iter()
        .take(128)
        .find(|(_, priority, center, height, heading)| {
            spawn_footprint_supported(surfaces, *center, *height, *heading, *priority)
        })
        .or_else(|| candidates.first())
        .map(|(_, _, point, height, heading)| (*point, *height, *heading))
}

fn spawn_footprint_supported(
    surfaces: &[DriveSurface],
    center: [f32; 2],
    height: f32,
    heading: f32,
    priority: u8,
) -> bool {
    let forward = [heading.cos(), heading.sin()];
    let left = [-forward[1], forward[0]];

    [[-2.2, -1.25], [-2.2, 1.25], [2.2, -1.25], [2.2, 1.25]]
        .iter()
        .all(|offset| {
            let point = [
                center[0] + forward[0] * offset[0] + left[0] * offset[1],
                center[1] + forward[1] * offset[0] + left[1] * offset[1],
            ];

            surfaces.iter().any(|surface| {
                surface.priority >= priority
                    && surface_height::triangle_height_at_xy(&surface.triangle, point)
                        .is_some_and(|sample| (sample - height).abs() <= 1.25)
            })
        })
}

struct RuntimeSource {
    directory: track_streamer::TrackStreamer,
    residency: vita_residency::VitaResidencyIndex,
    stream_path: String,
    y0: Vec<u8>,
    auxiliary_bytes: Vec<Vec<u8>>,
    supplemental_records: Vec<SupplementalRecord>,
    route_network: route_network::RouteNetwork,
    player_car: player_car::PlayerCarAsset,
    show_race_event_objects: bool,
}

struct SupplementalRecord {
    record_index: usize,
    bytes: Vec<u8>,
    sections: Vec<SupplementalSection>,
}

#[derive(Clone)]
struct SupplementalSection {
    scenery_index: usize,
    object_bounds: Vec<([f32; 2], [f32; 2])>,
}

fn bounds_intersect(a: ([f32; 2], [f32; 2]), b: ([f32; 2], [f32; 2])) -> bool {
    world_semantics::bounds_intersect(a, b)
}

fn expanded_bounds(bounds: ([f32; 2], [f32; 2]), margin: f32) -> ([f32; 2], [f32; 2]) {
    let margin = margin.max(0.0);
    (
        [bounds.0[0] - margin, bounds.0[1] - margin],
        [bounds.1[0] + margin, bounds.1[1] + margin],
    )
}

fn section_local_object_bounds(section: &world::SectionSummary) -> Vec<([f32; 2], [f32; 2])> {
    section
        .instances
        .iter()
        .filter_map(|instance| {
            let definition = section.scenery_defs.get(instance.info_index as usize)?;
            world_semantics::is_local_world_object(&definition.name)
                .then(|| world_semantics::bounds_xy(instance.bounds_min, instance.bounds_max))
                .flatten()
        })
        .collect()
}

struct BuiltScene {
    json: String,
    name: String,
    residents: Vec<usize>,
    supplements: Vec<usize>,
    triangles: usize,
    visual_surfaces: usize,
    collision_surfaces: usize,
    collision_geometry: usize,
    visual_collision_geometry: usize,
    hidden_collision_barriers: usize,
    textures: usize,
    missing_solids: usize,
    missing_textures: usize,
    fallback_materials: Vec<String>,
    hidden_event_objects: usize,
}

impl RuntimeSource {
    fn load(
        l4ra_path: PathBuf,
        stream_path: PathBuf,
        y0_path: PathBuf,
        game_root: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let directory = track_streamer::parse_track_streamer(&fs::read(l4ra_path)?)?;
        let show_race_event_objects = env::var("NFSU2_SHOW_RACE_OBJECTS").is_ok_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        });
        let stream_path = stream_path.to_string_lossy().into_owned();
        let residency = vita_residency::VitaResidencyIndex::build(&directory, &stream_path)?;
        let mut auxiliary_bytes = Vec::new();
        for record in directory.records.iter().take(26).filter(|record| {
            record.name != "Y0" && (record.name.starts_with('X') || record.name.starts_with('Y'))
        }) {
            auxiliary_bytes.push(vita_stream::read_stream_record(&stream_path, record)?);
        }
        // World records are classified by their contents, not by their place in
        // the streamer directory. A spatial supplement has placed scenery but
        // no 34130 topology header of its own. PAN_* instances are original
        // horizon backdrops and are deliberately not local supplement anchors.
        let mut supplemental_records = Vec::new();
        for record in directory.payload_records() {
            let bytes = vita_stream::read_stream_record(&stream_path, record)?;
            if world_topology::parse_topology_header(&bytes).is_ok() {
                continue;
            }
            let mut sections = Vec::new();
            let Ok(scenery_count) = world::scenery_container_count(&bytes) else {
                continue;
            };
            for scenery_index in 0..scenery_count {
                let Ok(section) = world::inspect_section(&bytes, scenery_index) else {
                    continue;
                };
                let object_bounds = section_local_object_bounds(&section);
                if !object_bounds.is_empty() {
                    sections.push(SupplementalSection {
                        scenery_index,
                        object_bounds,
                    });
                }
            }
            if !sections.is_empty() {
                supplemental_records.push(SupplementalRecord {
                    record_index: record.index,
                    bytes,
                    sections,
                });
            }
        }
        let car_root = game_root.join("CARS").join("240SX");
        let route_network = route_network::parse_route_network(&fs::read(
            game_root
                .join("TRACKS")
                .join("ROUTESL4RA")
                .join("RoutesFreeRoam.bin"),
        )?)?;
        let player_car = player_car::PlayerCarAsset::load(
            &car_root.join("GEOMETRY.BIN").to_string_lossy(),
            &car_root.join("TEXTURES.BIN").to_string_lossy(),
            &game_root
                .join("GLOBAL")
                .join("GlobalB.lzc")
                .to_string_lossy(),
            "240SX",
        )?;
        Ok(Self {
            directory,
            residency,
            stream_path,
            y0: fs::read(y0_path)?,
            auxiliary_bytes,
            supplemental_records,
            route_network,
            player_car,
            show_race_event_objects,
        })
    }

    fn target_record(&self, name: &str) -> Result<usize, String> {
        self.directory
            .find_name(name)
            .map(|record| record.index)
            .ok_or_else(|| format!("region {name} was not found"))
    }

    fn build_scene(&self, target_record: usize) -> Result<BuiltScene, String> {
        let target = self
            .directory
            .record(target_record)
            .ok_or_else(|| format!("region record {target_record} was not found"))?;
        let target_name = target.name.clone();
        let resident_indices = self
            .residency
            .overlap_record_indices_with_margin(target_record, PC_RESIDENCY_MARGIN)?;
        let mut resident_bytes = Vec::<Vec<u8>>::new();
        for &record_index in &resident_indices {
            let record = self
                .directory
                .record(record_index)
                .ok_or("resident record missing")?;
            resident_bytes.push(vita_stream::read_stream_record(&self.stream_path, record)?);
        }
        let mut region_inputs = Vec::<(&[u8], usize)>::new();
        for bytes in &resident_bytes {
            let scenery_count =
                world::scenery_container_count(bytes).map_err(|error| error.to_string())?;
            for scenery_index in 0..scenery_count {
                region_inputs.push((&bytes[..], scenery_index));
            }
        }
        let primary_section_count = region_inputs.len();
        let target_bounds = self
            .residency
            .section(target_record)
            .ok_or("target bounds missing")?
            .bounds();
        let wanted_bounds = expanded_bounds(target_bounds, PC_RESIDENCY_MARGIN);
        let mut supplemental_indices = Vec::<usize>::new();
        let mut supplemental_collision_bytes = Vec::<(usize, &[u8])>::new();
        for supplemental in &self.supplemental_records {
            let mut selected = false;
            for section in &supplemental.sections {
                if section
                    .object_bounds
                    .iter()
                    .any(|bounds| bounds_intersect(wanted_bounds, *bounds))
                {
                    region_inputs.push((supplemental.bytes.as_slice(), section.scenery_index));
                    selected = true;
                }
            }
            if selected {
                supplemental_indices.push(supplemental.record_index);
                supplemental_collision_bytes
                    .push((supplemental.record_index, supplemental.bytes.as_slice()));
            }
        }
        let auxiliary_inputs = self
            .auxiliary_bytes
            .iter()
            .map(Vec::as_slice)
            .collect::<Vec<_>>();
        let region = world_region::build_world_region_allowing_missing_textures(
            &region_inputs,
            &self.y0,
            &auxiliary_inputs,
        )
        .map_err(|error| error.to_string())?;
        let mut batches = BTreeMap::<BatchKey, Batch>::new();
        let mut visual_surfaces = Vec::<DriveSurface>::new();
        let mut visual_surface_sources = Vec::<String>::new();
        let mut visual_collision_geometry = Vec::<ObstacleTriangle>::new();
        let mut visual_collision_sources = Vec::<String>::new();
        let mut visual_collision_source_roles = Vec::<u8>::new();
        let mut visual_collision_source_semantics = Vec::<u8>::new();
        let mut render_sources = Vec::<RenderSource>::new();
        let mut bounds = Bounds3::empty();
        let mut hidden_event_objects = 0usize;
        let mut rendered_triangles = 0usize;
        let mut fallback_materials = BTreeMap::<(i32, u32, String, String), usize>::new();
        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                if !world::scenery_visible_in_free_roam(object.flags)
                    || (!self.show_race_event_objects
                        && world_semantics::is_race_event_object(&object.scenery_name))
                {
                    hidden_event_objects += 1;
                    continue;
                }
                if !world_semantics::is_local_world_object(&object.scenery_name)
                    || (section_index >= primary_section_count
                        && world_semantics::bounds_xy(object.bounds_min, object.bounds_max)
                            .is_none_or(|bounds| !bounds_intersect(wanted_bounds, bounds)))
                {
                    continue;
                }
                let mesh = &section.meshes[object.mesh_index];
                let material_texture_names = mesh
                    .materials
                    .iter()
                    .filter_map(|material| {
                        region
                            .texture_for_section(section_index, material.texture_hash)
                            .map(|texture| texture.name.as_str())
                    })
                    .collect::<Vec<_>>();
                if world_semantics::is_distant_lod_aggregate(
                    &object.scenery_name,
                    &mesh.name,
                    &material_texture_names,
                ) {
                    continue;
                }
                let object_determinant = world_scene::rotation_determinant(object.rotation);
                let render_source_index = render_sources.len();
                render_sources.push(RenderSource {
                    section: section.section_number,
                    family: world_semantics::object_family(&object.scenery_name).label(),
                    object: object.scenery_name.clone(),
                    mesh: mesh.name.clone(),
                    min: object.bounds_min,
                    max: object.bounds_max,
                    triangles: mesh
                        .materials
                        .iter()
                        .map(|material| material.index_count / 3)
                        .sum(),
                    determinant: object_determinant,
                    max_edge: 0.0,
                    up_faces: 0,
                    down_faces: 0,
                    normal_sum: [0.0; 3],
                    materials: mesh
                        .materials
                        .iter()
                        .map(|material| RenderMaterialSource {
                            texture_hash: material.texture_hash,
                            texture: region
                                .texture_for_section(section_index, material.texture_hash)
                                .map(|texture| texture.name.clone())
                                .unwrap_or_else(|| "<missing>".to_string()),
                            shader: material.shader,
                            flags: material.flags,
                            triangles: material.index_count / 3,
                        })
                        .collect(),
                });
                let label = format!("{} {}", object.scenery_name, mesh.name);
                for material in &mesh.materials {
                    let end = material.index_offset.saturating_add(material.index_count);
                    let indices = mesh
                        .indices
                        .get(material.index_offset..end)
                        .ok_or("world material range invalid")?;
                    let texture = section
                        .texture_binding(material.texture_hash)
                        .map(|binding| binding.texture_index as i32)
                        .unwrap_or(-1);
                    let texture_name = region
                        .texture_for_section(section_index, material.texture_hash)
                        .map(|texture| texture.name.as_str());
                    if is_missing_effect_material(&label, texture < 0) {
                        continue;
                    }
                    if texture < 0 {
                        *fallback_materials
                            .entry((
                                section.section_number,
                                material.texture_hash,
                                object.scenery_name.clone(),
                                mesh.name.clone(),
                            ))
                            .or_default() += indices.len() / 3;
                    }
                    let drive_surface =
                        surface_height::is_drive_surface_material(&label, texture_name);
                    let drive_priority =
                        surface_height::drive_surface_priority(&label, texture_name);
                    let alpha_mode = world_semantics::world_alpha_mode(
                        &object.scenery_name,
                        &mesh.name,
                        texture_name,
                        material.shader,
                        material.flags,
                    );
                    let body_collision_role = world_semantics::body_collision_role(
                        &object.scenery_name,
                        &mesh.name,
                        texture_name,
                    );
                    let drive_source = drive_surface.then(|| {
                        let source = visual_surface_sources.len() as u32;
                        visual_surface_sources.push(format!(
                            "surface section {} · {} · {} · tex {:08X} {} · shader {:08X} flags {:08X} object-flags {:04X}",
                            section.section_number,
                            object.scenery_name,
                            mesh.name,
                            material.texture_hash,
                            texture_name.unwrap_or("missing"),
                            material.shader,
                            material.flags,
                            object.flags,
                        ));
                        source
                    });
                    let key = BatchKey {
                        texture,
                        color: pack_color(world_batch_color(&label, texture >= 0)),
                        shader: material.shader,
                        flags: material.flags,
                        alpha_mode: alpha_mode as u8,
                    };
                    let batch = batches.entry(key).or_default();
                    let mut collision_source = None::<u32>;
                    for triangle_indices in indices.chunks_exact(3) {
                        let mut points = [[0.0; 3]; 3];
                        let mut uvs = [[0.0; 2]; 3];
                        for index in 0..3 {
                            let vertex = &mesh.vertices[triangle_indices[index] as usize];
                            points[index] = transform_position(
                                vertex.position,
                                object.position,
                                object.rotation,
                            );
                            uvs[index] = vertex.uv;
                            bounds.include(points[index]);
                        }
                        world_scene::preserve_winding_after_transform(
                            &mut points,
                            &mut uvs,
                            object_determinant,
                        );
                        push_triangle(batch, points, uvs);
                        rendered_triangles += 1;
                        if drive_surface {
                            visual_surfaces.push(DriveSurface {
                                triangle: points,
                                priority: drive_priority,
                                texture_hash: material.texture_hash,
                                source: drive_source.unwrap(),
                            });
                        }
                        let vertical_span = points
                            .iter()
                            .map(|point| point[2])
                            .fold((f32::INFINITY, f32::NEG_INFINITY), |span, z| {
                                (span.0.min(z), span.1.max(z))
                            });
                        let normal = triangle_normal(points[0], points[1], points[2]);
                        let render_source = &mut render_sources[render_source_index];
                        render_source.max_edge =
                            render_source.max_edge.max(triangle_max_edge(points));
                        for axis in 0..3 {
                            render_source.normal_sum[axis] += normal[axis];
                        }
                        if normal[2] >= 0.0 {
                            render_source.up_faces += 1;
                        } else {
                            render_source.down_faces += 1;
                        }
                        if alpha_mode != world_semantics::WorldAlphaMode::Blend
                            && body_collision_role.is_some()
                            && normal[2].abs() < 0.55
                            && (!drive_surface || normal[2].abs() < 0.12)
                            && vertical_span.1 - vertical_span.0 > 0.18
                        {
                            let role = body_collision_role.unwrap() as u8;
                            let source = *collision_source.get_or_insert_with(|| {
                                let source = visual_collision_sources.len() as u32;
                                visual_collision_sources.push(format!(
                                    "visual section {} · {:?} · {} · {} · {} · tex {:08X} · shader {:08X} flags {:08X} object-flags {:04X}",
                                    section.section_number,
                                    body_collision_role.unwrap(),
                                    world_semantics::object_family(
                                        &object.scenery_name,
                                    )
                                    .label(),
                                    object.scenery_name,
                                    mesh.name,
                                    material.texture_hash,
                                    material.shader,
                                    material.flags,
                                    object.flags,
                                ));
                                visual_collision_source_roles.push(role);
                                let family = world_semantics::object_family(
                                    &object.scenery_name,
                                );
                                visual_collision_source_semantics.push(
                                    u8::from(drive_surface)
                                        | (u8::from(matches!(
                                            family,
                                            world_semantics::ObjectFamily::Terrain,
                                        )) << 1)
                                        | (u8::from(world_semantics::is_driveable_deck(
                                            &object.scenery_name,
                                        )) << 2)
                                        | (u8::from(world_semantics::is_route_opening_candidate(
                                            &object.scenery_name,
                                            &mesh.name,
                                            texture_name,
                                        )) << 3)
                                        | (u8::from(
                                            world_semantics::is_route_conditional_furniture(
                                                &object.scenery_name,
                                            ),
                                        ) << 4),
                                );
                                source
                            });
                            visual_collision_geometry.push(ObstacleTriangle {
                                triangle: points,
                                source,
                                role,
                            });
                        }
                    }
                }
            }
        }

        let mut collision_surfaces = Vec::<[[f32; 3]; 3]>::new();
        let mut collision_geometry = Vec::<ObstacleTriangle>::new();
        let mut collision_sources = Vec::<String>::new();
        let mut hidden_collision_barriers = 0usize;

        for (&record_index, bytes) in resident_indices.iter().zip(&resident_bytes) {
            let collision = world_collision::parse_world_collision(bytes)?;
            let record_name = self
                .directory
                .record(record_index)
                .map(|record| record.name.as_str())
                .unwrap_or("?");
            append_original_collision(
                record_index,
                record_name,
                &collision,
                &mut collision_surfaces,
                &mut collision_geometry,
                &mut collision_sources,
                &mut hidden_collision_barriers,
            );
        }

        // Supplemental world records commonly omit the topology/collision
        // container and contribute only scenery. If one does carry collision,
        // include it; absence is valid for this record class.
        for (record_index, bytes) in supplemental_collision_bytes {
            let Ok(collision) = world_collision::parse_world_collision(bytes) else {
                continue;
            };
            let record_name = self
                .directory
                .record(record_index)
                .map(|record| record.name.as_str())
                .unwrap_or("?");
            append_original_collision(
                record_index,
                record_name,
                &collision,
                &mut collision_surfaces,
                &mut collision_geometry,
                &mut collision_sources,
                &mut hidden_collision_barriers,
            );
        }

        let target_center = self
            .residency
            .record_center(target_record)
            .ok_or("target center missing")?;
        let (start_position, start_height, start_heading) =
            nearest_surface(&visual_surfaces, target_center)
                .ok_or("no drive surface found near target")?;
        let triangle_count = rendered_triangles;
        let visual_surface_count = visual_surfaces.len();
        let collision_surface_count = collision_surfaces.len();
        let collision_geometry_count = collision_geometry.len();
        let visual_collision_geometry_count = visual_collision_geometry.len();
        let texture_count = region.textures.len();
        let missing_solid_count = region
            .sections
            .iter()
            .map(|section| section.unresolved_definitions.len())
            .sum::<usize>();
        let fallback_materials = fallback_materials
            .into_iter()
            .map(|((section, hash, object, mesh), triangles)| {
                format!("section {section} · {hash:08X} · {triangles} tris · {object} · {mesh}")
            })
            .collect::<Vec<_>>();
        let missing_texture_count = fallback_materials.len();
        let mut output = String::new();
        let _ = write!(
            output,
            "{{\"region\":{:?},\"record\":{},\"residents\":[",
            target_name, target_record,
        );
        for (index, resident) in resident_indices.iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(output, "{resident}");
        }
        output.push_str("],\"supplements\":[");
        for (index, supplemental) in supplemental_indices.iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(output, "{supplemental}");
        }
        output.push_str("],\"routes\":[");
        let mut route_count = 0usize;
        for route in self.route_network.routes.iter().filter(|route| {
            route.points.len() >= 2
                && bounds_intersect(wanted_bounds, (route.bounds_min, route.bounds_max))
        }) {
            if route_count != 0 {
                output.push(',');
            }
            route_count += 1;
            let _ = write!(
                output,
                "{{\"name\":{:?},\"district\":{},\"id\":{},\"points\":[",
                route.name, route.district, route.route_id,
            );
            for (index, point) in route.points.iter().enumerate() {
                if index != 0 {
                    output.push(',');
                }
                let _ = write!(
                    output,
                    "[{:.5},{:.5}]",
                    point.position[0], point.position[1],
                );
            }
            output.push_str("]}");
        }
        let _ = write!(
            output,
            "],\"start\":[{:.5},{:.5},{:.5},{:.7}],\"bounds\":{{\"min\":[{:.5},{:.5},{:.5}],\"max\":[{:.5},{:.5},{:.5}]}},\"textures\":[",
            start_position[0],
            start_position[1],
            start_height,
            start_heading,
            bounds.min[0],
            bounds.min[1],
            bounds.min[2],
            bounds.max[0],
            bounds.max[1],
            bounds.max[2],
        );
        for (index, texture) in region.textures.iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(
                output,
                "{{\"name\":{:?},\"hash\":{},\"format\":{:?},\"width\":{},\"height\":{},\"rgba\":\"{}\"}}",
                texture.name,
                texture.hash,
                texture.format.name(),
                texture.width,
                texture.height,
                base64(&texture.rgba),
            );
        }
        output.push_str("],\"world\":[");
        write_batches(&mut output, &batches);
        output.push_str("],\"surfaces\":");
        let surface_values = visual_surfaces
            .iter()
            .flat_map(|surface| surface.triangle.iter())
            .flat_map(|point| point.iter())
            .copied()
            .collect::<Vec<_>>();
        write_float_array(&mut output, &surface_values);
        output.push_str(",\"surfacePriorities\":");
        write_u32_array(
            &mut output,
            visual_surfaces
                .iter()
                .map(|surface| surface.priority as u32),
        );
        output.push_str(",\"surfaceTextures\":");
        write_u32_array(
            &mut output,
            visual_surfaces.iter().map(|surface| surface.texture_hash),
        );
        output.push_str(",\"surfaceSourceIds\":");
        write_u32_array(
            &mut output,
            visual_surfaces.iter().map(|surface| surface.source),
        );
        output.push_str(",\"surfaceSources\":");
        write_string_array(&mut output, &visual_surface_sources);
        output.push_str(",\"renderSources\":[");
        for (index, source) in render_sources.iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(
                output,
                "{{\"section\":{},\"family\":{:?},\"object\":{:?},\"mesh\":{:?},\"min\":[{:.5},{:.5},{:.5}],\"max\":[{:.5},{:.5},{:.5}],\"triangles\":{},\"determinant\":{:.6},\"maxEdge\":{:.5},\"upFaces\":{},\"downFaces\":{},\"normalSum\":[{:.5},{:.5},{:.5}],\"materials\":[",
                source.section,
                source.family,
                source.object,
                source.mesh,
                source.min[0],
                source.min[1],
                source.min[2],
                source.max[0],
                source.max[1],
                source.max[2],
                source.triangles,
                source.determinant,
                source.max_edge,
                source.up_faces,
                source.down_faces,
                source.normal_sum[0],
                source.normal_sum[1],
                source.normal_sum[2],
            );
            for (material_index, material) in source.materials.iter().enumerate() {
                if material_index != 0 {
                    output.push(',');
                }
                let _ = write!(
                    output,
                    "{{\"hash\":{},\"texture\":{:?},\"shader\":{},\"flags\":{},\"triangles\":{}}}",
                    material.texture_hash,
                    material.texture,
                    material.shader,
                    material.flags,
                    material.triangles,
                );
            }
            output.push_str("]}");
        }
        output.push(']');
        output.push_str(",\"collisionSurfaces\":");
        let collision_surface_values = collision_surfaces
            .iter()
            .flat_map(|triangle| triangle.iter())
            .flat_map(|point| point.iter())
            .copied()
            .collect::<Vec<_>>();
        write_float_array(&mut output, &collision_surface_values);
        output.push_str(",\"collisionGeometry\":");
        write_float_array(
            &mut output,
            &collision_geometry
                .iter()
                .flat_map(|obstacle| obstacle.triangle.iter())
                .flat_map(|point| point.iter())
                .copied()
                .collect::<Vec<_>>(),
        );
        output.push_str(",\"collisionSourceIds\":");
        write_u32_array(
            &mut output,
            collision_geometry.iter().map(|obstacle| obstacle.source),
        );
        output.push_str(",\"collisionSources\":");
        write_string_array(&mut output, &collision_sources);
        output.push_str(",\"visualCollisionGeometry\":");
        write_float_array(
            &mut output,
            &visual_collision_geometry
                .iter()
                .flat_map(|obstacle| obstacle.triangle.iter())
                .flat_map(|point| point.iter())
                .copied()
                .collect::<Vec<_>>(),
        );
        output.push_str(",\"visualCollisionSourceIds\":");
        write_u32_array(
            &mut output,
            visual_collision_geometry
                .iter()
                .map(|obstacle| obstacle.source),
        );
        output.push_str(",\"visualCollisionSources\":");
        write_string_array(&mut output, &visual_collision_sources);
        output.push_str(",\"visualCollisionSourceRoles\":");
        write_u32_array(
            &mut output,
            visual_collision_source_roles
                .iter()
                .map(|role| *role as u32),
        );
        output.push_str(",\"visualCollisionSourceSemantics\":");
        write_u32_array(
            &mut output,
            visual_collision_source_semantics
                .iter()
                .map(|flags| *flags as u32),
        );
        let _ = write!(
            output,
            ",\"stats\":{{\"triangles\":{},\"surfaces\":{},\"collisionSurfaces\":{},\"collisionGeometry\":{},\"visualCollisionGeometry\":{},\"hiddenCollisionBarriers\":{},\"textures\":{},\"missingSolids\":{},\"missingTextures\":{},\"hiddenEventObjects\":{}}}}}",
            triangle_count,
            visual_surface_count,
            collision_surface_count,
            collision_geometry_count,
            visual_collision_geometry_count,
            hidden_collision_barriers,
            texture_count,
            missing_solid_count,
            missing_texture_count,
            hidden_event_objects,
        );
        Ok(BuiltScene {
            json: output,
            name: target_name,
            residents: resident_indices,
            supplements: supplemental_indices,
            triangles: triangle_count,
            visual_surfaces: visual_surface_count,
            collision_surfaces: collision_surface_count,
            collision_geometry: collision_geometry_count,
            visual_collision_geometry: visual_collision_geometry_count,
            hidden_collision_barriers,
            textures: texture_count,
            missing_solids: missing_solid_count,
            missing_textures: missing_texture_count,
            fallback_materials,
            hidden_event_objects,
        })
    }

    fn car_json(&self) -> String {
        let body_batches = car_batches(&self.player_car.body_model);
        let wheel_batches = car_batches(&self.player_car.wheel_model);
        let handling = &self.player_car.handling.handling;
        let gearbox = &handling.gearbox[0];
        let mut output = String::new();
        let ground_offset = self
            .player_car
            .handling
            .wheels
            .iter()
            .map(|wheel| wheel.radius - wheel.ride_height)
            .sum::<f32>()
            / self.player_car.handling.wheels.len().max(1) as f32;
        let _ = write!(
            output,
            "{{\"name\":{:?},\"mass\":{:.3},\"steerRatio\":{:.5},\"rearDrive\":{:.5},\"limiter\":{:.1},\"engine\":{{\"idleRpm\":{:.1},\"redLineRpm\":{:.1},\"limiterRpm\":{:.1}}},\"gearbox\":{{\"finalDrive\":{:.6},\"reverse\":{:.6},\"gears\":[",
            self.player_car.name,
            self.player_car.handling.mass_kg,
            handling.steer_ratio,
            handling.rear_drive,
            handling.engine.limiter_rpm,
            handling.engine.idle_rpm,
            handling.engine.red_line_rpm,
            handling.engine.limiter_rpm,
            gearbox.final_drive,
            gearbox.reverse,
        );
        for (index, ratio) in gearbox.gears().iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(output, "{ratio:.6}");
        }
        let _ = write!(output, "]}},\"torqueCurve\":[",);
        for (index, (rpm, torque)) in handling.torque_curve().iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(output, "[{rpm:.1},{torque:.3}]");
        }
        let _ = write!(
            output,
            "],\"groundOffset\":{:.5},\"body\":[{:.5},{:.5},{:.5}],\"bodyGeometryBounds\":{{\"min\":[{:.5},{:.5},{:.5}],\"max\":[{:.5},{:.5},{:.5}]}},\"wheelSourceRadius\":{:.6},\"wheelContacts\":[",
            ground_offset,
            handling.body_m[0],
            handling.body_m[1],
            handling.body_m[2],
            self.player_car.body_bounds_min[0],
            self.player_car.body_bounds_min[1],
            self.player_car.body_bounds_min[2],
            self.player_car.body_bounds_max[0],
            self.player_car.body_bounds_max[1],
            self.player_car.body_bounds_max[2],
            self.player_car.wheel_source_radius,
        );
        for (index, wheel) in self.player_car.handling.wheels.iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(
                output,
                "[{:.5},{:.5},{:.5},{:.5}]",
                wheel.fore_aft,
                player_car::wheel_contact_lateral(
                    wheel.lateral,
                    handling.tyre_width_m.get(index).copied().unwrap_or(0.205),
                ),
                wheel.ride_height,
                wheel.radius,
            );
        }
        output.push_str("],\"tyreWidths\":[");
        for (index, width) in self
            .player_car
            .handling
            .handling
            .tyre_width_m
            .iter()
            .enumerate()
        {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(output, "{width:.5}");
        }
        let candidate = handling.unproven;
        let _ = write!(
            output,
            "],\"suspensionCandidate\":{{\"spring\":[{:.5},{:.5}],\"damper\":[{:.5},{:.5}],\"cgHeight\":{:.5},\"status\":\"original lanes; axle order and units unproven\"}},\"textures\":[",
            candidate.spring[0],
            candidate.spring[1],
            candidate.damper[0],
            candidate.damper[1],
            candidate.cg_height,
        );
        for (index, texture) in self.player_car.textures.iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            let _ = write!(
                output,
                "{{\"name\":{:?},\"width\":{},\"height\":{},\"rgba\":\"{}\"}}",
                texture.name,
                texture.width,
                texture.height,
                base64(&texture.rgba),
            );
        }
        output.push_str("],\"car\":[");
        write_batches(&mut output, &body_batches);
        output.push_str("],\"wheel\":[");
        write_batches(&mut output, &wheel_batches);
        output.push_str("]}");
        output
    }

    fn config_json(&self, initial_record: usize, live: bool) -> String {
        let mut output = format!(
            "{{\"live\":{},\"initialRecord\":{},\"regions\":[",
            live, initial_record,
        );
        let mut first = true;
        for record_index in 26usize..=280 {
            let Some(section) = self.residency.section(record_index) else {
                continue;
            };
            let Some(record) = self.directory.record(record_index) else {
                continue;
            };
            let (min, max) = section.bounds();
            let center = section.center();
            if !first {
                output.push(',');
            }
            first = false;
            let _ = write!(
                output,
                "{{\"record\":{},\"name\":{:?},\"min\":[{:.5},{:.5}],\"max\":[{:.5},{:.5}],\"center\":[{:.5},{:.5}]}}",
                record_index,
                record.name,
                min[0],
                min[1],
                max[0],
                max[1],
                center[0],
                center[1],
            );
        }
        output.push_str("]}");
        output
    }
}

fn parse_source_args(
    args: &mut impl Iterator<Item = String>,
) -> Result<(PathBuf, PathBuf, PathBuf, PathBuf), String> {
    Ok((
        PathBuf::from(args.next().ok_or("missing L4RA.BUN")?),
        PathBuf::from(args.next().ok_or("missing STREAML4RA.BUN")?),
        PathBuf::from(args.next().ok_or("missing Y0-stream.bin")?),
        PathBuf::from(args.next().ok_or("missing original game root")?),
    ))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    if matches!(args.next().as_deref(), Some("--serve")) {
        return serve(args);
    }
    let mut args = env::args().skip(1);
    let (l4ra, stream, y0, game_root) = parse_source_args(&mut args).map_err(|e| {
        format!("Usage: pcdrive <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin> <game-root> [region=E28] [output.html]: {e}")
    })?;
    let target_name = args.next().unwrap_or_else(|| "E28".to_string());
    let output_path = args.next().map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from("target").join(format!("pcdrive-{}.html", target_name.to_ascii_lowercase()))
    });
    let source = RuntimeSource::load(l4ra, stream, y0, game_root)?;
    let target_record = source.target_record(&target_name)?;
    let scene = source.build_scene(target_record)?;
    let car = source.car_json();
    let config = source.config_json(target_record, false);
    let output = format!(
        "<!doctype html><meta charset=\"utf-8\"><script>const CONFIG={config};const INITIAL_WORLD={};const CAR_MODEL={car};</script>\n<script>{}</script>\n<script>{}</script>\n{}",
        scene.json,
        include_str!("../../pcdrive/pcdrive-collision.js"),
        include_str!("../../pcdrive/pcdrive-handling.js"),
        include_str!("../../pcdrive/pcdrive-runtime.html"),
    );
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&output_path, output)?;
    let absolute = if output_path.is_absolute() {
        output_path
    } else {
        env::current_dir()?.join(output_path)
    };
    println!("NFSU2 PC DRIVE RUNTIME");
    println!("======================");
    print_scene_stats(&scene);
    println!("Car triangles: {}", source.player_car.triangles.len());
    println!("Car textures: {}", source.player_car.textures.len());
    println!("Open: {}", absolute.display());
    Ok(())
}

fn print_scene_stats(scene: &BuiltScene) {
    println!("Region: {}", scene.name);
    println!("Residents: {:?}", scene.residents);
    println!("Supplements: {:?}", scene.supplements);
    println!("World triangles: {}", scene.triangles);
    println!("Visual drive triangles: {}", scene.visual_surfaces);
    println!("Collision fallback triangles: {}", scene.collision_surfaces);
    println!(
        "Original body collision triangles: {}",
        scene.collision_geometry
    );
    println!(
        "Visual structural fallback triangles: {}",
        scene.visual_collision_geometry
    );
    println!(
        "Hidden event/route collision triangles: {}",
        scene.hidden_collision_barriers
    );
    println!("World textures: {}", scene.textures);
    println!("Unresolved solid definitions: {}", scene.missing_solids);
    println!("Fallback texture bindings: {}", scene.missing_textures);
    for fallback in &scene.fallback_materials {
        println!("  {fallback}");
    }
    println!("Hidden event objects: {}", scene.hidden_event_objects);
}

fn serve(mut args: impl Iterator<Item = String>) -> Result<(), Box<dyn std::error::Error>> {
    let (l4ra, stream, y0, game_root) = parse_source_args(&mut args).map_err(|e| {
        format!("Usage: pcdrive --serve <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin> <game-root> [region=E28] [port=19720]: {e}")
    })?;
    let target_name = args.next().unwrap_or_else(|| "E28".to_string());
    let port = args
        .next()
        .unwrap_or_else(|| "19720".to_string())
        .parse::<u16>()?;
    let source = RuntimeSource::load(l4ra, stream, y0, game_root)?;
    let initial_record = source.target_record(&target_name)?;
    let config = source.config_json(initial_record, true);
    let car_json = source.car_json();
    let root = format!(
        "<!doctype html><meta charset=\"utf-8\"><script>const CONFIG={config};</script>\n<script>{}</script>\n<script>{}</script>\n{}",
        include_str!("../../pcdrive/pcdrive-collision.js"),
        include_str!("../../pcdrive/pcdrive-handling.js"),
        include_str!("../../pcdrive/pcdrive-runtime.html"),
    );
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("NFSU2 LIVE PC DRIVE RUNTIME");
    println!("============================");
    println!("Initial region: {target_name} / record {initial_record}");
    println!("Open: http://127.0.0.1:{port}/");
    println!("Keep this process running; Ctrl+C stops the loader.");
    let mut cache = BTreeMap::<usize, String>::new();
    let mut cache_order = VecDeque::<usize>::new();
    for connection in listener.incoming() {
        let mut stream = match connection {
            Ok(stream) => stream,
            Err(error) => {
                eprintln!("connection error: {error}");
                continue;
            }
        };
        if let Err(error) = handle_request(
            &mut stream,
            &source,
            &root,
            &car_json,
            &mut cache,
            &mut cache_order,
        ) {
            eprintln!("request error: {error}");
        }
    }
    Ok(())
}

fn handle_request(
    stream: &mut TcpStream,
    source: &RuntimeSource,
    root: &str,
    car_json: &str,
    cache: &mut BTreeMap<usize, String>,
    cache_order: &mut VecDeque<usize>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut request = [0u8; 8192];
    let count = stream.read(&mut request)?;
    let request = String::from_utf8_lossy(&request[..count]);
    let first_line = request.lines().next().unwrap_or_default();
    let mut words = first_line.split_whitespace();
    let method = words.next().unwrap_or_default();
    let path = words.next().unwrap_or_default();
    if method != "GET" {
        return send_response(stream, 405, "text/plain", b"GET only");
    }
    match path {
        "/" => send_response(stream, 200, "text/html; charset=utf-8", root.as_bytes()),
        "/health" => send_response(stream, 200, "text/plain", b"ready"),
        "/car" => send_response(stream, 200, "application/json", car_json.as_bytes()),
        "/favicon.ico" => send_response(stream, 404, "text/plain", b""),
        _ if path.starts_with("/region/") => {
            let record = path
                .trim_start_matches("/region/")
                .split('?')
                .next()
                .unwrap_or_default()
                .parse::<usize>();
            let record = match record {
                Ok(record) if (26..=280).contains(&record) => record,
                _ => return send_response(stream, 400, "text/plain", b"invalid region"),
            };
            if !cache.contains_key(&record) {
                println!("Loading record {record}...");
                match source.build_scene(record) {
                    Ok(scene) => {
                        print_scene_stats(&scene);
                        cache.insert(record, scene.json);
                        cache_order.retain(|entry| *entry != record);
                        cache_order.push_back(record);
                        while cache_order.len() > 4 {
                            if let Some(old) = cache_order.pop_front() {
                                cache.remove(&old);
                            }
                        }
                    }
                    Err(error) => {
                        let body = format!("{{\"error\":{:?}}}", error);
                        return send_response(stream, 500, "application/json", body.as_bytes());
                    }
                }
            }
            let body = cache.get(&record).ok_or("scene cache insertion failed")?;
            send_response(stream, 200, "application/json", body.as_bytes())
        }
        _ => send_response(stream, 404, "text/plain", b"not found"),
    }
}

fn send_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        _ => "Unknown",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len(),
    )?;
    stream.write_all(body)?;
    Ok(())
}

fn write_batches(output: &mut String, batches: &BTreeMap<BatchKey, Batch>) {
    let mut first = true;
    for (key, batch) in batches {
        for vertex_start in (0..batch.positions.len() / 3).step_by(VERTICES_PER_UPLOAD) {
            if !first {
                output.push(',');
            }
            first = false;
            let vertex_end = (vertex_start + VERTICES_PER_UPLOAD).min(batch.positions.len() / 3);
            let color = unpack_color(key.color);
            let _ = write!(
                output,
                "{{\"texture\":{},\"color\":[{:.5},{:.5},{:.5}],\"shader\":{},\"flags\":{},\"alphaMode\":{},\"positions\":",
                key.texture,
                color[0],
                color[1],
                color[2],
                key.shader,
                key.flags,
                key.alpha_mode,
            );
            write_float_array(output, &batch.positions[vertex_start * 3..vertex_end * 3]);
            output.push_str(",\"normals\":");
            write_float_array(output, &batch.normals[vertex_start * 3..vertex_end * 3]);
            output.push_str(",\"uvs\":");
            write_float_array(output, &batch.uvs[vertex_start * 2..vertex_end * 2]);
            output.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Item 62's speed work: the chassis contact's heap calls through the
    /// yard run (`chassis_contact::yard`, 720 steps, about 77,000 witness
    /// queries), each one newlib's lock on the Vita. The run's own
    /// bookkeeping is counted with it.
    #[test]
    fn the_contact_allocates_little_through_the_yard() {
        let Some((shape, rigid)) = chassis_contact::yard::stock("240SX", "240SX_CV") else {
            return;
        };
        let triangles = chassis_contact::yard::triangles();
        let (allocs, frees) = alloc_count::count(|| {
            chassis_contact::yard::run(&shape, rigid, &triangles, 6, 120);
        });
        println!("yard allocations: {allocs} allocs {frees} frees over 720 steps");
        // 135b4fa made 1,825,293 here, about 24 a witness query; the
        // simplex inline, the hull's search on the stack and the step's
        // scratch kept leave the pairs, the polygons and the run's own.
        assert!(allocs < 40_000, "{allocs} allocations");
    }

    #[test]
    fn world_upload_boundaries_preserve_complete_triangles() {
        assert_eq!(VERTICES_PER_UPLOAD % 3, 0);
        let vertex_count = VERTICES_PER_UPLOAD * 2 + 9;
        let ranges = (0..vertex_count)
            .step_by(VERTICES_PER_UPLOAD)
            .map(|start| (start, (start + VERTICES_PER_UPLOAD).min(vertex_count)))
            .collect::<Vec<_>>();
        assert!(ranges
            .iter()
            .all(|(start, end)| start % 3 == 0 && end % 3 == 0));
        assert_eq!(ranges.first().map(|range| range.0), Some(0));
        assert_eq!(ranges.last().map(|range| range.1), Some(vertex_count));
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
    }

    #[test]
    fn triangle_normal_points_up() {
        let normal = triangle_normal([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);

        assert_eq!(normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn only_missing_effect_materials_are_suppressed() {
        assert!(is_missing_effect_material("XO_TreeSpotlight_1a_00", true,));
        assert!(is_missing_effect_material(
            "XO_ShopBeam_BODY_1a_RR_00",
            true,
        ));
        assert!(!is_missing_effect_material("XO_TreeSpotlight_1a_00", false,));
        assert!(!is_missing_effect_material("XB_BestBuy_1a_LV_00", true,));
    }

    #[test]
    fn decoded_world_textures_are_not_tinted_by_fallback_categories() {
        assert_eq!(world_batch_color("TRN_GRASSA_KT", true), [255, 255, 255],);
        assert_eq!(world_batch_color("TRN_GRASSA_KT", false), [76, 104, 72],);
    }

    #[test]
    fn scenery_rotation_uses_row_vector_layout() {
        let placed = transform_position(
            [2.0, 0.0, 0.0],
            [10.0, 20.0, 30.0],
            [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        );

        assert_eq!(placed, [10.0, 22.0, 30.0]);
    }

    #[test]
    fn reflected_instances_keep_source_triangle_facing() {
        let reflection = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let mut points = [
            transform_position([0.0, 0.0, 0.0], [0.0; 3], reflection),
            transform_position([1.0, 0.0, 0.0], [0.0; 3], reflection),
            transform_position([0.0, 1.0, 0.0], [0.0; 3], reflection),
        ];
        let mut uvs = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        assert!(triangle_normal(points[0], points[1], points[2])[2] < -0.99);

        let determinant = world_scene::rotation_determinant(reflection);
        assert!(determinant < 0.0);
        world_scene::preserve_winding_after_transform(&mut points, &mut uvs, determinant);

        assert!(triangle_normal(points[0], points[1], points[2])[2] > 0.99);
        assert_eq!(uvs, [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0]]);
    }

    #[test]
    fn supplemental_bounds_use_edge_inclusive_overlap() {
        let target = ([0.0, 0.0], [10.0, 10.0]);
        assert!(bounds_intersect(target, ([10.0, 2.0], [12.0, 8.0])));
        assert!(!bounds_intersect(target, ([10.1, 2.0], [12.0, 8.0])));
    }

    #[test]
    fn supplemental_margin_expands_both_axes() {
        assert_eq!(
            expanded_bounds(([10.0, 20.0], [30.0, 40.0]), 5.0),
            ([5.0, 15.0], [35.0, 45.0]),
        );
    }

    #[test]
    fn spawn_prefers_a_road_core_over_a_nearer_sidewalk() {
        let surfaces = [
            DriveSurface {
                triangle: [[-2.0, -2.0, 0.0], [2.0, -2.0, 0.0], [0.0, 2.0, 0.0]],
                priority: 2,
                texture_hash: 0,
                source: 0,
            },
            DriveSurface {
                triangle: [[8.0, -5.0, 1.0], [20.0, -5.0, 1.0], [20.0, 5.0, 1.0]],
                priority: 3,
                texture_hash: 0,
                source: 0,
            },
            DriveSurface {
                triangle: [[8.0, -5.0, 1.0], [20.0, 5.0, 1.0], [8.0, 5.0, 1.0]],
                priority: 3,
                texture_hash: 0,
                source: 0,
            },
        ];

        let (point, height, _) = nearest_surface(&surfaces, [0.0, 0.0]).unwrap();
        assert_eq!(point, [14.0, 0.0]);
        assert_eq!(height, 1.0);
    }

    /// A file of the original's under `nfsu2/`, from WSL or Windows.
    fn original_file(path: &str) -> Option<Vec<u8>> {
        [".."]
            .iter()
            .find_map(|root| std::fs::read(format!("{root}/nfsu2/{path}")).ok())
    }

    /// The push's group 53: a light pass whose lists come back from the
    /// main thread allocates and frees nothing (newlib's one heap lock,
    /// REPORT-cpu 1.7): a car of three parts of different sizes, lit once to
    /// warm its lists, then lit again from the spares with a moved eye and
    /// a turned car, every list filled.
    #[test]
    fn a_warmed_light_pass_allocates_nothing() {
        use car_light_job::fixtures::{full_job, mirror_surface, wide_part};
        use car_light_job::{CarLight, CarPart};
        let mut light = CarLight {
            surfaces: vec![mirror_surface()],
            parts: vec![
                wide_part(CarPart::Body, 0, 12),
                wide_part(CarPart::Wheel, 0, 2),
                wide_part(CarPart::Brake, 0, 5),
            ],
        };
        let mut out = Vec::with_capacity(3);
        let mut spare = Vec::with_capacity(3);
        car_light_job::light_level_into(
            &mut light,
            &full_job([0.0, 0.0, 5.0], 0.0),
            0,
            &mut out,
            &mut spare,
        );
        for (eye, turn) in [([2.0, 1.0, 4.0], 0.4), ([0.0, -3.0, 2.0], 1.1)] {
            spare.extend(out.drain(..));
            let job = full_job(eye, turn);
            let (allocs, frees) = alloc_count::count(|| {
                car_light_job::light_level_into(&mut light, &job, 0, &mut out, &mut spare);
            });
            assert_eq!((allocs, frees), (0, 0), "a warmed pass");
            assert!(out.iter().all(|colours| !colours.changed.is_empty()));
        }
    }

    /// Run 0401's fault at a race's ending: its soundtrack, a file and a
    /// lane a channel, asked for 8.4 MB in three pieces. Every ending's now
    /// has one lane and a step of its file at once, and a heap without them
    /// refuses the stream.
    #[test]
    fn an_endings_soundtrack_asks_for_one_lane() {
        let archive = "../nfsu2/SDATA/sdat.viv";
        let Ok(effects) = nis_audio::Effects::open(archive, nis_audio::History::new(1)) else {
            return;
        };
        let mut longest = 0;
        for candidate in effects.scene_streams() {
            let mut lane = 0;
            let peak = alloc_count::peak_within(usize::MAX, || {
                let (_, stream) = nis_audio::read_stream(archive, candidate).expect("a stream");
                lane = stream.samples.capacity() * 2;
            });
            // The lane, the file's step, a block and what is asked for to
            // see that the heap has more.
            let beside = lane.min(2 * 1024 * 1024) + 128 * 1024 + 16 * 1024;
            assert!(peak <= lane + beside, "{candidate:?}: {peak} over {lane}");
            longest = longest.max(lane);
            // Refused at the file, at the lane, and beside it: an answer
            // each time.
            for limit in [60 * 1024, 200 * 1024, lane, lane + 150 * 1024] {
                let mut error = String::new();
                alloc_count::peak_within(limit, || {
                    error = nis_audio::read_stream(archive, candidate)
                        .err()
                        .expect("refused");
                });
                assert!(error.contains("no room in memory for"), "{limit}: {error}");
            }
        }
        assert!((3_200_000..3_600_000).contains(&longest), "{longest}");
    }

    /// What a shop asks of the heap at its door (item 193): its set parsed
    /// with each texture let go as it goes up, then its faces laid out for
    /// the GPU, the set's files held already. `heap_room::SHOP_SET` covers
    /// every set, and the textures are the ones kept whole.
    #[test]
    fn a_shops_set_takes_the_room_it_asks_for() {
        let root = "../nfsu2";
        let Ok(globalb) = std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")) else {
            return;
        };
        let global = region_cook::slice_tpk_containers(&globalb);
        assert_eq!(
            region_cook::tpk_containers(&globalb).collect::<Vec<_>>(),
            global.iter().map(Vec::as_slice).collect::<Vec<_>>()
        );
        let mut worst = (0, String::new());
        let mut sets = 0;
        for entry in std::fs::read_dir(format!("{root}/FRONTEND/PLATFORMS")).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let bytes = std::fs::read(&path).unwrap();
            let lender = shop_set::borrows(&name)
                .map(|lender| std::fs::read(format!("{root}/FRONTEND/PLATFORMS/{lender}.BIN")))
                .and_then(Result::ok);
            let Ok(whole) =
                shop_set::ShopSet::parse(&name, &bytes, lender.as_deref(), &global, None)
            else {
                println!("{name}: no set");
                continue;
            };
            let file = shop_set::SetFile::read(&path, true).unwrap();
            let lent = shop_set::borrows(&name).map(|lender| {
                let path = format!("{root}/FRONTEND/PLATFORMS/{lender}.BIN");
                shop_set::SetFile::read(path, false).unwrap()
            });
            for side in [64, 128] {
                assert_eq!(file.cube(side), car_light::cube_from_pack(&bytes, side));
            }
            let mut hashes = Vec::with_capacity(256);
            let peak = alloc_count::peak_within(usize::MAX, || {
                let mut set = shop_set::ShopSet::parse_with(
                    &name,
                    &file,
                    lent.as_ref(),
                    &global,
                    None,
                    &mut |texture| {
                        hashes.push(texture.hash);
                        Ok(())
                    },
                )
                .unwrap();
                // Read in its parts, the set is the one read whole.
                assert_eq!(set.triangles.len(), whole.triangles.len(), "{name}");
                assert_eq!(set.floor_triangles.len(), whole.floor_triangles.len());
                assert_eq!(set.platform_base.len(), whole.platform_base.len());
                assert_eq!(set.missing, whole.missing);
                assert!(set
                    .triangles
                    .iter()
                    .chain(&set.floor_triangles)
                    .zip(whole.triangles.iter().chain(&whole.floor_triangles))
                    .all(|(a, b)| a.p == b.p && a.texture == b.texture));
                drop(region_cook::prepare_retained_world(&set.triangles));
                set.triangles = Vec::new();
                drop(region_cook::prepare_retained_world(&set.floor_triangles));
            });
            let kept: Vec<u32> = whole.textures.iter().map(|texture| texture.hash).collect();
            assert_eq!(hashes, kept, "{name}");
            let before = alloc_count::peak_within(usize::MAX, || {
                drop(shop_set::ShopSet::parse(
                    &name,
                    &bytes,
                    lender.as_deref(),
                    &global,
                    None,
                ));
            });
            println!(
                "{name}: {} KiB at its most, {} KiB with its textures kept, {} textures, {} faces",
                peak / 1024,
                before / 1024,
                kept.len(),
                whole.triangles.len() + whole.floor_triangles.len()
            );
            if peak > worst.0 {
                worst = (peak, name.clone());
            }
            sets += 1;
            // A texture that cannot go up ends the set with its reason.
            let refused = shop_set::ShopSet::parse_with(
                &name,
                &file,
                lent.as_ref(),
                &global,
                None,
                &mut |_| Err("no room on the GPU".to_string()),
            );
            assert!(refused.is_err_and(|error| error.contains("no room on the GPU")));
        }
        assert!(sets >= 7, "{sets}");
        assert!(worst.0 <= heap_room::SHOP_SET, "{worst:?}");
    }

    /// A player's car read, dressed and built, then a spinner tried on after
    /// another, with what each asks of the heap in blocks of 256 KiB and
    /// more (item 193: run 0449 died in the eighth spinner's build with 35
    /// MiB free in 2,406 pieces). A measurement, to be read:
    /// `cargo test --release --bin pcdrive -- --ignored --nocapture large_pieces`.
    #[test]
    #[ignore = "a measurement, printed"]
    fn a_cars_build_in_large_pieces() {
        let root = "../nfsu2";
        let from = 256 * 1024;
        let globalb = std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")).unwrap();
        let car = std::env::var("CAR").unwrap_or_else(|_| "MIATA".to_string());
        let mut source = None;
        println!(
            "read: {}",
            alloc_count::large(from, || {
                source = player_car::CarSource::read(
                    &format!("{root}/CARS/{car}/GEOMETRY.BIN"),
                    &format!("{root}/CARS/{car}/TEXTURES.BIN"),
                    &globalb,
                    &car,
                )
                .ok();
            })
        );
        let mut source = source.unwrap();
        println!(
            "openings: {}",
            alloc_count::large(from, || {
                source.set_openings(&globalb);
            })
        );
        // Dressed: the last option of each slot that is not a wide body, a
        // vinyl in two layers and the brakes and engine at level 3.
        let mut body = car_body::Fitted::default();
        for slot in car_body::BodySlot::ALL {
            if slot == car_body::BodySlot::Widebody {
                continue;
            }
            let options = source.catalogue.options(slot).len();
            if options > 1 {
                body.choice[slot.index()] = options - 1;
            }
        }
        source.set_looks(3, 3);
        let mut asset = None;
        println!(
            "dressed build: {}",
            alloc_count::large(from, || asset = source.build(&body).ok())
        );
        let first = asset.unwrap();
        let spinners: Vec<u32> = source
            .rim_styles(car_rims::SPINNER_BRAND)
            .iter()
            .flat_map(|style| style.rims.iter().map(|rim| rim.hash))
            .collect();
        let mut worn = first;
        for (index, &rim) in spinners.iter().enumerate().take(4) {
            source.set_rim(Some(rim));
            let mut next = None;
            println!(
                "spinner {index}: {}",
                alloc_count::large(from, || next = source.build(&body).ok())
            );
            worn = next.unwrap();
        }
        let faces = worn.body_model.len();
        println!(
            "{car}: {} textures, {} KiB of texels; body {faces} faces, {} bytes each, {} as the \
             world's",
            worn.textures.len(),
            worn.textures.iter().map(|t| t.rgba.len()).sum::<usize>() / 1024,
            std::mem::size_of::<player_car::CarTriangle>(),
            std::mem::size_of::<region_geometry::SourceTri>(),
        );
        // What stays once the car is worn: what the GPU has let go, then the
        // previews' files, then the source.
        let mut held = Some((worn, source));
        println!(
            "worn, on the GPU: {}",
            alloc_count::large(from, || held.as_mut().unwrap().0.let_go_uploaded())
        );
        println!(
            "the shop left: {}",
            alloc_count::large(from, || {
                held.as_mut().unwrap().1.release_caches();
            })
        );
        println!(
            "with its source: {}",
            alloc_count::large(from, || drop(held.take()))
        );
    }

    /// A free roam racer's car, read, built with its three levels and let go
    /// of what it was read from: every car's peak, in its stock body and in
    /// the last option of every slot with a spinner, against what the racers' worker asks
    /// the heap for (`heap_room::RACER`), and the worst's large blocks.
    #[test]
    #[ignore = "a measurement, printed"]
    fn a_racers_build_in_large_pieces() {
        let root = "../nfsu2";
        let globalb = std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")).unwrap();
        let mut worst = (0, String::new());
        let mut cars = 0;
        for entry in std::fs::read_dir(format!("{root}/CARS")).unwrap() {
            let car = entry.unwrap().file_name().to_string_lossy().into_owned();
            let read = || {
                player_car::CarSource::read(
                    &format!("{root}/CARS/{car}/GEOMETRY.BIN"),
                    &format!("{root}/CARS/{car}/TEXTURES.BIN"),
                    &globalb,
                    &car,
                )
            };
            // Read once before, for the block every car is read through.
            let Ok(source) = read() else {
                continue;
            };
            cars += 1;
            let mut dressed = car_body::Fitted::default();
            for slot in car_body::BodySlot::ALL {
                let options = source.catalogue.options(slot).len();
                if options > 1 && slot != car_body::BodySlot::Widebody {
                    dressed.choice[slot.index()] = options - 1;
                }
            }
            let spinner = source
                .rim_styles(car_rims::SPINNER_BRAND)
                .last()
                .and_then(|style| style.rims.last())
                .map(|rim| rim.hash);
            // Two of the car's vinyls, as the career's opponents wear.
            let vinyls: Vec<_> = source
                .vinyls()
                .0
                .vinyls
                .iter()
                .step_by(7)
                .take(2)
                .map(|vinyl| (vinyl.hash, [None; 3]))
                .collect();
            drop(source);
            let looks = [
                ("stock", car_body::Fitted::default(), None),
                ("dressed", dressed, spinner),
            ];
            for (look, body, rim) in looks {
                let mut made = None;
                let load = alloc_count::large(256 * 1024, || {
                    let mut source = read().unwrap();
                    source.set_levels(&globalb);
                    source.set_rim(rim);
                    if rim.is_some() {
                        source.set_vinyls(&vinyls);
                    }
                    let asset = source.build(&body).unwrap();
                    source.release_caches();
                    made = Some((source, asset));
                });
                drop(made);
                println!("{car} {look}: {} KiB at most", load.peak / 1024);
                if load.peak > worst.0 {
                    worst = (load.peak, format!("{car} {look}: {load}"));
                }
            }
        }
        println!("{cars} cars, the worst {}", worst.1);
    }

    /// Each shop's set, read and parsed as the door has it, a texture at a
    /// time and let go once it is on the GPU, in the same terms.
    #[test]
    #[ignore = "a measurement, printed"]
    fn a_shops_set_in_large_pieces() {
        let from = 256 * 1024;
        let root = "../nfsu2";
        let globalb =
            std::sync::Arc::new(std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")).unwrap());
        let (packs, _) = region_cook::global_texture_packs(
            root,
            &[(
                region_cook::GLOBAL_TEXTURE_PACK_NAMES[0],
                Some(region_cook::Held::Kept(&globalb)),
            )],
        );
        let read = |name: &str, solids: bool| {
            let path = format!("{root}/FRONTEND/PLATFORMS/{name}.BIN");
            shop_set::SetFile::read(path, solids).unwrap()
        };
        for name in [
            "AudioShop01",
            "CarLot01",
            "Crib01",
            "PaintShop01",
            "PartsShop01",
            "PerfShop01",
            "Showroom",
        ] {
            let mut kept = None;
            println!(
                "{name}: {}",
                alloc_count::large(from, || {
                    let file = read(name, true);
                    let borrowed = shop_set::borrows(name).map(|lender| read(lender, false));
                    let set = shop_set::ShopSet::parse_with(
                        name,
                        &file,
                        borrowed.as_ref(),
                        &packs,
                        None,
                        &mut |_| Ok(()),
                    )
                    .unwrap();
                    kept = Some(set);
                })
            );
            let set = kept.unwrap();
            println!(
                "{name}: {} faces, {} floor, {} base",
                set.triangles.len(),
                set.floor_triangles.len(),
                set.platform_base.len()
            );
        }
    }

    /// What a start of the city reads and keeps for the run, its bundle's
    /// parsed lists, its shared packs and the front end's file, in the same
    /// terms.
    #[test]
    #[ignore = "a measurement, printed"]
    fn a_starts_tenants_in_large_pieces() {
        let from = 256 * 1024;
        let root = "../nfsu2";
        let stream = format!("{root}/TRACKS/STREAML4RA.BUN");
        let bundle = std::fs::read(format!("{root}/TRACKS/L4RA.BUN")).unwrap();
        let globalb =
            std::sync::Arc::new(std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")).unwrap());
        println!("GLOBALB.BUN {} KiB", globalb.len() / 1024);
        let mut directory = None;
        macro_rules! tenant {
            ($name:expr, $made:expr) => {{
                let mut kept = None;
                let load = alloc_count::large(from, || kept = Some($made));
                println!("{}: {load}", $name);
                kept.unwrap()
            }};
        }
        let _groups = tenant!(
            "scenery groups",
            scenery_groups::SceneryGroups::parse(&bundle).unwrap()
        );
        let _scene = tenant!("world animation", world_anim::Scene::parse(&bundle));
        let _sections = tenant!(
            "drivable sections",
            drivable_sections::DrivableSections::parse(&bundle)
        );
        println!(
            "directory: {}",
            alloc_count::large(from, || {
                directory = track_streamer::parse_track_streamer(&bundle).ok();
            })
        );
        let directory = directory.unwrap();
        let y0 = tenant!("Y0", region_cook::read_y0(&directory, &stream).unwrap());
        let textures = |bytes: &[u8]| {
            region_cook::tpk_containers(bytes)
                .map(<[u8]>::len)
                .sum::<usize>()
        };
        println!("Y0 {} bytes, {} in textures", y0.len(), textures(&y0));
        let banks = tenant!(
            "auxiliary banks",
            region_cook::read_auxiliary_banks(&directory, &stream).unwrap()
        );
        for record in directory.records.iter().take(26) {
            println!("  {} {} bytes", record.name, record.stream_span);
        }
        for bank in &banks {
            println!(
                "  a bank of {} bytes, {} in textures",
                bank.len(),
                textures(bank)
            );
        }
        let _held = tenant!(
            "auxiliary banks, every record cooked",
            region_cook::AuxiliaryBanks::read(&directory, &stream)
                .unwrap()
                .textures()
        );
        let (packs, _) = tenant!(
            "global packs",
            region_cook::global_texture_packs(
                root,
                &[(
                    region_cook::GLOBAL_TEXTURE_PACK_NAMES[0],
                    Some(region_cook::Held::Kept(&globalb))
                )]
            )
        );
        for pack in &packs {
            println!("  a pack of {} bytes", pack.len());
        }
        let routes = std::fs::read(format!("{root}/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin")).unwrap();
        let _network = tenant!(
            "free roam's routes",
            route_network::parse_route_network(&routes).unwrap()
        );
    }

    /// The push's group 34: the sound thread's tick allocates and frees
    /// nothing on its thread (the original's library makes no heap call on
    /// its mixer's paths, `0x724792`, `0x724894`): the world's eight banks
    /// and a car's five, twenty looping instances on a kept mixer, then a
    /// hundred ticks that start, stop and kill instances, replace a bank,
    /// play a stream to its end and set and clear the music's tap, every
    /// command sent unarmed, as the game sends them. The replaced bank's
    /// only copy is still held after its tick, by the hand-back, and freed
    /// at the game's sweep.
    #[test]
    fn the_effects_tick_allocates_nothing() {
        use sound_bank::{Bank, Command, Output, Payload, Sum, TICK_FRAMES};
        use std::sync::Arc;
        let read = |path: &str| -> Option<Bank> {
            Bank::parse(path, original_file(&format!("SOUND/{path}"))?).ok()
        };
        let car = [
            (car_sounds::slot::GEAR, "SHIFTING/GEAR_SML_Base.abk"),
            (car_sounds::slot::TURBO, "TURBO/TURBO_MED_0_MB.abk"),
            (car_sounds::slot::SWEETENER, "ENGINE/CAR_10_SWTN_MB.abk"),
            (car_sounds::slot::NITROUS, "NOS/Nitrous_00_MB.abk"),
            (car_sounds::slot::SKID, "SKIDS/SKID_PAV_MB.abk"),
        ];
        let mut banks = Vec::new();
        for (slot, path) in car_sounds::world_banks()
            .into_iter()
            .chain(car.iter().map(|(slot, path)| (*slot, path.to_string())))
        {
            let Some(bank) = read(&path) else {
                return;
            };
            banks.push((slot, bank));
        }
        assert_eq!(banks.len(), 13);
        // An event by its entry's name: its slot, its id and its inputs.
        let event = |slot: usize, name: &str| {
            let (_, bank) = banks.iter().find(|(s, _)| *s == slot).unwrap();
            let entry = &bank.entries[bank.entry_named(name).expect(name)];
            (slot, entry.event, entry.inputs)
        };
        use car_sounds::slot;
        let loopers = [
            event(slot::WIND, "FX_WIND"),
            event(slot::WIND, "FX_WIND_Weather"),
            event(slot::MISC, "FX_Scrape"),
            event(slot::TRAFFIC, "FX_TRAFFIC"),
            event(slot::NITROUS, "FX_NITROUS"),
        ];
        let one_shots = [
            event(slot::MISC, "FX_Camera"),
            event(slot::NITROUS, "FX_PURGE"),
            event(slot::TURBO, "FX_TURBO_01"),
        ];
        let start = |handle: u32, (slot, event, inputs): (usize, u16, usize)| Command::Start {
            handle,
            slot,
            event,
            payload: Payload::new(&[16_384; 32][..inputs]),
        };
        let traffic = read("IG_GLOBAL/TRAFFIC_MB.abk").unwrap();
        let output = Output::new(engine_audio::VOLUME_MAX);
        let mut sum = Sum::with_kept(sound_bank::EFFECTS_KEPT, sound_bank::FRONT_END_KEPT);
        let mut commands = Vec::new();
        let mut old_traffic = None;
        for (slot, bank) in banks {
            let bank = Arc::new(bank);
            if slot == car_sounds::slot::TRAFFIC {
                old_traffic = Some(Arc::downgrade(&bank));
            }
            commands.push(Command::Bank {
                slot,
                bank: Some(bank),
            });
        }
        let old_traffic = old_traffic.unwrap();
        for k in 0..20u32 {
            commands.push(start(k, loopers[k as usize % loopers.len()]));
        }
        output.effects.send(&mut commands);
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        for _ in 0..10 {
            output.tick(&mut sum, &mut out);
        }
        assert_eq!(sum.effects().instances(), 20);
        let tap = music_tap::Tap::new();
        tap.flush();
        tap.set_gain(0.5);
        tap.push(&vec![4_000i16; 2 * music_tap::SOURCE_RATE as usize]);
        let (mut allocs, mut frees, mut loud) = (0, 0, 0);
        let mut new_traffic = Some(traffic);
        for t in 0..100u32 {
            // The game's frame: its commands made and sent, and the
            // hand-back swept, all unarmed.
            if t % 10 == 0 {
                commands.push(start(100 + t, one_shots[(t / 10) as usize % 3]));
            }
            match t {
                15 => commands.push(Command::Stop { handle: 0 }),
                20 => commands.push(Command::Kill { handle: 1 }),
                25 => commands.push(start(1, loopers[1])),
                30 => commands.push(Command::Bank {
                    slot: car_sounds::slot::TRAFFIC,
                    bank: new_traffic.take().map(Arc::new),
                }),
                35 => {
                    for k in [3, 8, 13, 18] {
                        commands.push(start(k, loopers[3]));
                    }
                }
                40 => commands.push(Command::Stream {
                    handle: 900,
                    samples: Arc::new(vec![1_000; 6_400]),
                    rate: 32_000,
                    level: 1.0,
                }),
                45 => commands.push(Command::Kill { handle: 2 }),
                60 => commands.push(Command::Music {
                    tap: Some(Arc::clone(&tap)),
                }),
                80 => commands.push(Command::Music { tap: None }),
                _ => {}
            }
            if t == 31 {
                assert_eq!(
                    old_traffic.strong_count(),
                    1,
                    "the replaced bank held by the hand-back"
                );
            }
            output.effects.send(&mut commands);
            if t == 31 {
                assert!(old_traffic.upgrade().is_none(), "freed at the sweep");
            }
            let (a, f) = alloc_count::count(|| output.tick(&mut sum, &mut out));
            allocs += a;
            frees += f;
            if out.iter().any(|&v| v.unsigned_abs() > 1_000) {
                loud += 1;
            }
        }
        assert_eq!((allocs, frees), (0, 0), "allocations and frees on the tick");
        assert!(loud > 90, "it sounds: {loud} ticks");
        assert!(
            !output.effects.is_alive(900),
            "the stream played to its end"
        );
        assert!(output.effects.is_alive(1) && !output.effects.is_alive(2));
        let line = output.report_line(None);
        assert!(
            line.contains("  kept misses 0 front end 0  holders "),
            "{line}"
        );
    }

    /// The push's group 34: the engine thread's buffer allocates and frees
    /// nothing: a mix with both Ginsu players made at its start (`0x47D740`),
    /// a reverb program prepared and installed on the game's side, two
    /// racers, then a hundred grains with a third racer added and the
    /// program swapped mid-run, the old program handed back and freed by the
    /// game's sweep.
    #[test]
    fn the_engine_buffer_allocates_nothing() {
        use engine_audio::tests::{flat_layer, sound, sweep};
        use engine_audio::{EngineSound, EngineVoice, Mix, Sends, GRAIN_FRAMES, OUTPUT_RATE};
        use std::sync::{Arc, Mutex};
        let (Some(tunnel), Some(open)) = (
            original_file("SOUND/FXEDIT/Simple_Tunnel.fx"),
            original_file("SOUND/FXEDIT/City_Open.fx"),
        ) else {
            return;
        };
        let (tunnel, open) = (
            reverb_fx::FxFile::parse(&tunnel).unwrap(),
            reverb_fx::FxFile::parse(&open).unwrap(),
        );
        let program = |file: &reverb_fx::FxFile| {
            let mut graph = reverb_fx::Graph::new(file, OUTPUT_RATE, 2).unwrap();
            graph.prepare(GRAIN_FRAMES);
            graph
        };
        let sound = EngineSound {
            aems: Some(flat_layer(12_000)),
            ..sound(sweep(60), Some(sweep(60)))
        };
        let voice = EngineVoice::new(800.0, 7_000.0);
        voice.install_reverb(Some(program(&tunnel)));
        voice.set_reverb_sends(127, 127);
        let inputs = aems::Inputs {
            in1: 4_000,
            in3: 1_024,
            master: 32_767,
            in25: 0,
            in16: 0,
        };
        let feed = ai_engine_sound::Feed {
            inputs,
            options: 1.0,
        };
        let racers: ai_engine_sound::Racers = Arc::new(Mutex::new(ai_engine_sound::Shared {
            voices: (0..2)
                .map(|_| Some(ai_engine_sound::Voice::new(flat_layer(9_000))))
                .collect(),
            feeds: vec![Some(feed); 2],
        }));
        // What the engine thread is handed before it starts.
        let mut mix = Mix::new(&sound);
        let mut bus = reverb_fx::Bus::new(GRAIN_FRAMES);
        let mut local = ai_engine_sound::Local::with_capacity(16);
        let mut mono = Vec::with_capacity(GRAIN_FRAMES);
        let (mut left, mut right) = (vec![0.0f32; GRAIN_FRAMES], vec![0.0f32; GRAIN_FRAMES]);
        let mut hold = engine_audio::Hold::default();
        let ring = sound_bank::EngineRing::new();
        let mut puller = sound_bank::EnginePuller::default();
        let mut tick = vec![0.0f32; 2 * sound_bank::TICK_FRAMES];
        let mut returning: Option<Box<reverb_fx::Graph>> = None;
        // The thread's loop body, as `start_engine_audio` runs it.
        let mut grain = |rpm: f32, throttle: f32| {
            if let Some(graph) = returning.take() {
                returning = voice.retire_reverb(graph).err();
            }
            if returning.is_none() {
                let old = match voice.take_reverb() {
                    Some(Some(graph)) => bus.install(graph),
                    Some(None) => bus.remove(),
                    None => None,
                };
                if let Some(graph) = old {
                    returning = voice.retire_reverb(graph).err();
                }
            }
            mix.set_levels(voice.channel(), voice.options());
            let held = voice.paused();
            let started = std::time::Instant::now();
            let mut heard = 0;
            if hold.renders(held) {
                let (wet, dry) = voice.reverb_sends();
                let sends = (wet >= 0 && bus.graph.is_some()).then_some(Sends {
                    bus: &mut bus,
                    wet,
                    dry,
                });
                engine_audio::fill_stereo(
                    &sound, &mut mix, rpm, throttle, sends, &mut left, &mut right,
                );
                let (racer_voices, missed) = ai_engine_sound::add_racers(
                    &racers,
                    &mut local,
                    OUTPUT_RATE as u32,
                    &mut mono,
                    &mut left,
                    &mut right,
                );
                voice.note_racers(racer_voices, missed);
                let (streams, voices) = mix.sounding(&sound);
                let sounding = voices.saturating_add(racer_voices);
                voice.timing.peak(
                    engine_audio::peak_stereo(&left, &right),
                    u32::from(streams) + u32::from(sounding),
                );
                ring.set_sounding(streams, sounding);
                heard = racer_voices;
            }
            hold.finish_f32(held, &mut [&mut left, &mut right], 1);
            voice
                .timing
                .record(0, started.elapsed().as_micros() as u32, 21_333, &[]);
            ring.push(&left, &right);
            ring.set_active(true);
            // The sound thread's side, emptying the ring.
            while ring.queued() > 0 {
                tick.fill(0.0);
                puller.pull(&ring, &mut tick);
            }
            heard
        };
        // The first grains warm the players and the racers' fades.
        for _ in 0..4 {
            grain(3_000.0, 1.0);
        }
        let (mut allocs, mut frees) = (0, 0);
        let mut racers_heard = [0u8; 2];
        let mut swept = 0;
        for t in 0..100u32 {
            // The game's frame, unarmed.
            if t == 30 {
                let mut shared = racers.lock().unwrap();
                shared
                    .voices
                    .push(Some(ai_engine_sound::Voice::new(flat_layer(6_000))));
                shared.feeds.push(Some(feed));
            }
            if t == 50 {
                voice.sweep_reverb();
                voice.install_reverb(Some(program(&open)));
            }
            let (a, f) = alloc_count::count(|| {
                let throttle = if t % 2 == 0 { 1.0 } else { 0.3 };
                let heard = grain(2_000.0 + 40.0 * t as f32, throttle);
                let at = usize::from(t >= 30);
                racers_heard[at] = racers_heard[at].max(heard);
            });
            allocs += a;
            frees += f;
            // The game's sweep: the swapped program's frees, here.
            let (_, f) = alloc_count::count(|| voice.sweep_reverb());
            swept += f;
        }
        assert_eq!(
            (allocs, frees),
            (0, 0),
            "allocations and frees on the thread"
        );
        assert!(
            swept > 0,
            "the old program came back and was freed by the game"
        );
        assert_eq!(
            bus.graph.as_ref().map(|graph| graph.program),
            Some(program(&open).program)
        );
        assert!(
            racers_heard[1] > racers_heard[0] && racers_heard[0] > 0,
            "the third racer sounds: {racers_heard:?}"
        );
        assert!(left.iter().any(|v| v.abs() > 1_000.0), "the engine sounds");
    }
}
