//! The setup the dyno's car runs on (item 80): the profile being tuned, as
//! the original's rebuild at a run's start puts it on the car, and where the
//! run's numbers come from. Pure: `main.rs` keeps the profile the car was
//! built with and rebuilds it when [`rebuilds`] says so.
//!
//! **The setup.** The car drives on the 41 bytes in its ride's tuner
//! (`ride + 0x384`, its bytes at `+0x14`; `0x50FE20` points `0x83A540` at
//! it). The pages' first open in the dyno puts the car's Circuit profile
//! there (`0x50FE20` -> the car's `vtable + 0xC` -> `0x516AC0(.., 0)`,
//! rebuilt by `0x639CE0`); a pick in Mode Select puts the picked profile's
//! working copy there (`0x55A740` -> `0x50FC60(m)`, `0x83A63C` = m); the
//! sliders write it as they move (`0x522500` -> `0x5B4670`).
//! `0x5F6C20(1)`, on the player's car (`*(0x8900AC[0x83A64C]) + 4`), at a
//! run's start (`0x557A10` built with 0, before `0x56D340` starts the
//! rollers' controller) and at START or BACK from the pages (`0x50FDD0`),
//! rebuilds the car from it: `0x639CE0` on the ride (`+0x10`) ->
//! `0x5B4FC0` -> `0x5B4DC0`: the parts (`0x5AC4F0`), the unique parts'
//! bonuses (`0x5997E0`), the tuning from those bytes (`0x5B4780`), the drive
//! curve (`0x5B5AB0`), then the race mode's changes by the race's flags
//! (`0x5B4FC0`: drag `0x89E7D8`, drift `0x89E7D9`, Street X `0x89E7E3`).
//! The dyno sets none: `0x526970` clears all three and the dyno's setup
//! `0x4FF160` writes none of them (race kind 8), so a Drag profile on the
//! rollers is the Drag profile's bytes on the car, not the drag strip's car
//! (`test_track::race_mode`). Back from a test track the dyno's car is
//! built from `0x83A611`, the tuner as Return to Dyno left it (`0x50FDF0`,
//! `0x526970(1)`), the profile still picked ([`at_start`]).
//!
//! **The numbers.** The Results are a model's, not the rollers': at the
//! run's progress 1 (`0x54A800`) `0x523330` stores the top speed
//! (`0x5B5930`), the 0-60 and 0-100 times of the acceleration run
//! (`0x5B06A0`, steps of 1/60 s), the peak torque and power off the curve
//! (`0x5B5810`, `0x5B56E0`) and the limiter, all out of the car's
//! performance block (`0x5B5350`) as `0x5F6C20(1)` built it: the same car
//! the rollers drive, measured by none of it. The rollers' run
//! (`0x56E6E0`) paces the Chart (`0x56D440`) and says when the Results are
//! stored. The runlog's `dyno_run` is that model (`car_dyno::results`); what
//! the rollers' run itself did is `dyno_run::Meter`'s line (ours).

use crate::car_tuning::{Setup, PROFILE_COUNT, SETUP_BYTES};
use crate::car_upgrades::Fitted;
use crate::test_track::Mode;

/// Free roam's profile (`0x5404A0` -> `0x528600(ride, 0)`), and the dyno's
/// until one is picked (`0x50FE20`).
pub const CIRCUIT: usize = 0;

/// The profile the car is built with when the runtime starts: a test run's
/// own (`0x526970(0)` builds `Test_Driver` from `0x83A611`, the tuner at
/// Test Run, `0x53C8C0`); back in the dyno from a test track, the profile
/// that was being tuned (`0x526970(1)`, `0x83A611` as Return to Dyno left
/// it); else Circuit (free roam, and the dyno's first visit, where
/// `0x50F800` sets `0x83A611` to Circuit).
pub fn at_start(test_run: Option<usize>, dyno: Option<usize>) -> usize {
    test_run.or(dyno).unwrap_or(CIRCUIT).min(PROFILE_COUNT - 1)
}

/// The profile the dyno builds the car with at `0x5F6C20(1)`: the one
/// picked in Mode Select (`0x83A63C`), whose working copy, edited, is in
/// the car's tuner; Circuit before any (`0x50FE20`).
pub fn in_dyno(picked: Option<usize>) -> usize {
    picked.unwrap_or(CIRCUIT).min(PROFILE_COUNT - 1)
}

/// Whether `0x5F6C20(1)` builds a different car: the car built with
/// profile `built`, now asked for `wanted`, whose bytes were `edited` since
/// the build.
pub fn rebuilds(built: usize, wanted: usize, edited: bool) -> bool {
    built != wanted || edited
}

/// The parts as `0x5B4DC0` builds them: tuned with `profile`'s bytes of
/// `profiles`, then the race's mode (`None` in free roam and in the dyno,
/// whose race sets no mode flag).
pub fn tuned(
    parts: Fitted,
    profiles: &[[u8; SETUP_BYTES]; PROFILE_COUNT],
    profile: usize,
    race: Option<Mode>,
) -> Fitted {
    parts
        .with_tuning(Some(Setup(profiles[profile.min(PROFILE_COUNT - 1)])))
        .with_race(race)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_tuning::{CURVE_POINTS, SCALAR_COUNT};
    use crate::car_upgrades::{Levels, Shop};
    use crate::dyno_flow::{Car, Event, Flow, Pad, Stage};
    use crate::dyno_run::Meter;
    use crate::vita_vehicle::{self, DriveInput, VehicleConfig, VehicleState};

    /// The final drive's byte (setting 9).
    const FINAL_DRIVE: usize = 9;

    #[test]
    fn the_profile_the_car_is_built_with() {
        assert_eq!(at_start(None, None), CIRCUIT);
        assert_eq!(at_start(Some(1), None), 1);
        assert_eq!(at_start(None, Some(2)), 2);
        assert_eq!(at_start(Some(3), Some(2)), 3);
        assert_eq!(in_dyno(None), CIRCUIT);
        for profile in 0..PROFILE_COUNT {
            assert_eq!(in_dyno(Some(profile)), profile);
        }
        assert_eq!(in_dyno(Some(9)), PROFILE_COUNT - 1);
        // A pick of another profile rebuilds the car even with its bytes
        // untouched; the same profile only when it was edited.
        assert!(rebuilds(0, 1, false));
        assert!(!rebuilds(1, 1, false));
        assert!(rebuilds(1, 1, true));
    }

    /// The career Miata (`car_tuning`'s test: levels 1 1 0 1 0 1 1 1 1, the
    /// street transmission's final drive and the ECU offered), its stock
    /// asset and record.
    struct Miata {
        globalb: Vec<u8>,
        asset: crate::player_car::PlayerCarAsset,
        parts: Fitted,
    }

    fn miata() -> Option<Miata> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let asset = crate::player_car::PlayerCarAsset::load_with_globalb(
            "../nfsu2/CARS/MIATA/GEOMETRY.BIN",
            "../nfsu2/CARS/MIATA/TEXTURES.BIN",
            &globalb,
            "MIATA",
        )
        .ok()?;
        let shop = Shop::parse(&globalb)?;
        let mut parts = shop.fit(&Levels([1, 1, 0, 1, 0, 1, 1, 1, 1])).parts;
        // A stock body's aero, as `main.rs`'s `car_build` fits it.
        shop.fit_aero(&mut parts, [0; 4], false);
        Some(Miata {
            globalb,
            asset,
            parts: shop.fit_parts(parts),
        })
    }

    impl Miata {
        /// The car `main.rs`'s rebuild makes of `fitted`: the asset's
        /// handling out of the upgraded record (`car_info_at`), the handling
        /// out of both (`car_vehicle_config`).
        fn config(&mut self, fitted: &Fitted) -> VehicleConfig {
            let bundle = crate::car_upgrades::upgraded_bundle(&self.globalb, "MIATA", fitted)
                .filter(|_| fitted.is_upgraded());
            self.asset.handling =
                gizmo_nfs::globalb::find_car(bundle.as_deref().unwrap_or(&self.globalb), "MIATA")
                    .expect("the Miata's record");
            crate::player_physics::car_vehicle_config(
                &self.asset,
                "MIATA",
                Some(&self.globalb),
                Some(fitted),
            )
        }

        /// The dyno's car with `profiles` as the session left them and
        /// `picked` in Mode Select.
        fn dyno(
            &mut self,
            profiles: &[[u8; SETUP_BYTES]; PROFILE_COUNT],
            picked: Option<usize>,
        ) -> VehicleConfig {
            let fitted = tuned(self.parts.clone(), profiles, in_dyno(picked), None);
            self.config(&fitted)
        }
    }

    /// A run on the rollers as `main.rs` drives it: the flow's controller
    /// and lock (`dyno_flow`, `dyno_hold`) on the car's own step, two steps
    /// of 1/120 s a frame of 1/60, the rollers' gates on the handling
    /// (`dyno_hold::roller_config`), on a level floor. What the meter read.
    fn roller_run(config: &VehicleConfig) -> Meter {
        const FRAME: f32 = 1.0 / 60.0;
        const STEP: f32 = FRAME / 2.0;
        let ground = |_: [f32; 3]| Some(0.0f32);
        let heights = [Some(0.0f32); 4];
        let pad = Pad::default();
        let mut vehicle = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let mut position = [0.0f32; 2];
        for _ in 0..240 {
            vita_vehicle::step(&mut vehicle, config, DriveInput::default(), heights, STEP);
        }
        let mut flow = Flow::entering(crate::nis_intro::Director::off());
        flow.frame(
            FRAME,
            &Car::of(&vehicle, config, position, 0.0),
            &pad,
            &ground,
        );
        assert_eq!(flow.stage(), Stage::Menu);
        // `0x56D340`: the car at rest in neutral, as the Dyno Run row puts it.
        vehicle.reset(vehicle.z, vehicle.heading, config.idle_rpm);
        vehicle.drive_train = crate::car_driveline::DriveTrain::new(1);
        assert!(flow.start_run(&Car::of(&vehicle, config, position, 0.0), &ground));
        for _ in 0..(60.0 * crate::dyno_flow::RUN_LIMIT_SECONDS) as usize + 60 {
            let out = flow.frame(
                FRAME,
                &Car::of(&vehicle, config, position, 0.0),
                &pad,
                &ground,
            );
            if out.event == Some(Event::RunEnded) {
                assert!(out.log.iter().any(|line| line.starts_with("rollers")));
                return *flow.meter();
            }
            let drive = out.drive.expect("a run drives the car");
            let input = DriveInput {
                throttle: drive.throttle,
                brake_reverse: drive.brake,
                manual: true,
                ..DriveInput::default()
            };
            if let Some(gear) = drive.gear {
                vehicle.drive_train.requested = Some(gear);
            }
            vehicle.launch_grip.racing = false;
            let rollers = crate::dyno_hold::roller_config(config, input.throttle);
            for _ in 0..2 {
                if flow.hold.engaged() {
                    [vehicle.longitudinal_speed, vehicle.lateral_speed] = flow.hold.carried;
                }
                vita_vehicle::step(&mut vehicle, &rollers, input, heights, STEP);
                let car = Car::of(&vehicle, config, position, 0.0);
                if let Some(held) = flow.hold_step(&car, STEP) {
                    position = [held.position[0], held.position[1]];
                    flow.hold.carried = [vehicle.longitudinal_speed, vehicle.lateral_speed];
                    vehicle.longitudinal_speed = 0.0;
                    vehicle.lateral_speed = 0.0;
                    vehicle.yaw_rate = 0.0;
                    for index in 0..4 {
                        if !crate::dyno_hold::exempt(config.rear_drive, index) {
                            vehicle.wheel_rotation[index].angular_velocity =
                                held.wheel_rates[index];
                        }
                    }
                }
            }
            if flow.hold.engaged() {
                [vehicle.longitudinal_speed, vehicle.lateral_speed] = flow.hold.carried;
            }
        }
        panic!("the run never ended: {:?}", flow.meter());
    }

    /// Until 2026-12-12 tuning Drag changed the Chart and the Results
    /// (`c96791a`) but not the car on the rollers, which was always built
    /// with Circuit. Each profile's final drive edited in turn moves that
    /// profile's run on the rollers, and only its own: every other
    /// profile's run is the untouched car's to the bit. A Drag ECU reshaped
    /// likewise. The Drag profile's car is not the drag strip's: the dyno
    /// builds it with no race mode.
    #[test]
    fn a_run_under_each_profile_drives_that_profiles_setup() {
        let Some(mut miata) = miata() else {
            return;
        };
        let rest = [[100u8; SETUP_BYTES]; PROFILE_COUNT];
        let baseline_config = miata.dyno(&rest, None);
        let baseline = roller_run(&baseline_config);
        eprintln!("untouched: {}", baseline.line());
        let whole = baseline.whole.expect("the run reached its limiter");
        assert!(baseline.third.is_some() && baseline.ended.is_some());
        assert!(whole.1 > 10.0, "{baseline:?}");
        // Untouched, every profile is the same car.
        for picked in 1..PROFILE_COUNT {
            assert_eq!(
                miata.dyno(&rest, Some(picked)).final_drive,
                baseline_config.final_drive
            );
        }
        for edited in 0..PROFILE_COUNT {
            let mut profiles = rest;
            profiles[edited][FINAL_DRIVE] = 0;
            for picked in 0..PROFILE_COUNT {
                let config = miata.dyno(&profiles, Some(picked));
                let run = roller_run(&config);
                if picked == edited {
                    let (_, speed, _) = run.whole.expect("the edited run reached its limiter");
                    eprintln!(
                        "{} with its final drive at 0: final drive {:.3} (untouched {:.3}): {}",
                        crate::car_tuning::PROFILE_NAMES[picked],
                        config.final_drive,
                        baseline_config.final_drive,
                        run.line()
                    );
                    assert!(
                        (config.final_drive - baseline_config.final_drive).abs() > 0.01,
                        "{} {}",
                        config.final_drive,
                        baseline_config.final_drive
                    );
                    // The limiter's rpm in third at another final drive: the
                    // rollers' speed moves by the final drive's ratio.
                    let expected = whole.1 * baseline_config.final_drive / config.final_drive;
                    assert!(
                        (speed - whole.1).abs() > 0.005 * whole.1
                            && (speed - expected).abs() < 0.002 * expected,
                        "{speed} against {} untouched, {expected} by the ratio",
                        whole.1
                    );
                } else {
                    assert_eq!(run, baseline, "{picked} with {edited} edited");
                }
            }
        }
        // Drag's ECU reshaped (`0x5B2C00`, its sum kept): low end down, top
        // end up. Drag's run moves; Circuit's does not.
        let mut profiles = rest;
        // The ECU's nine bytes follow the 23 scalars.
        for point in 0..CURVE_POINTS {
            profiles[1][SCALAR_COUNT + point] = if point < 4 { 0 } else { 200 };
        }
        let drag = roller_run(&miata.dyno(&profiles, Some(1)));
        eprintln!("Drag with its ECU reshaped: {}", drag.line());
        assert_ne!(drag.whole, baseline.whole);
        assert_eq!(roller_run(&miata.dyno(&profiles, Some(0))), baseline);
        assert_eq!(roller_run(&miata.dyno(&profiles, None)), baseline);
        // No race mode on the rollers: the drag strip's car (`0x5B4FC0`
        // mode 2, the mass times 0.95) is another.
        let strip = miata.config(&tuned(miata.parts.clone(), &profiles, 1, Some(Mode::Drag)));
        let dyno = miata.dyno(&profiles, Some(1));
        assert!(strip.mass < dyno.mass, "{} {}", strip.mass, dyno.mass);
    }
}
