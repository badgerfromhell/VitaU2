//! The shipped gearbox and engine of any car, and the shift points a map
//! derived from them produces.
//!
//! Shift behaviour is the one part of the driveline that can be checked
//! against the retail game by eye. A tester's stock 240SX goes up out of first at
//! about 6,350 rpm and lands near 4,000, comes back down at about 3,200, and
//! the shift into fourth lands nearer 4,800-5,000. Those are ratio facts, so
//! they either match the file or the model is wrong.
//!
//! Usage:
//!   drivelineprobe <GlobalB.lzc> <GLOBALB.BUN> [CAR ...]

#![allow(dead_code)]

#[path = "../car_driveline.rs"]
mod car_driveline;
#[path = "../car_suspension.rs"]
mod car_suspension;

use std::env;
use std::fs;

use car_driveline::RAD_S_TO_RPM;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: drivelineprobe <GlobalB.lzc> <GLOBALB.BUN> [CAR ...]";
    let compressed = fs::read(args.next().ok_or(usage)?)?;
    let bundle = fs::read(args.next().ok_or(usage)?)?;
    let globalb = gizmo_nfs::compression::decompress(&compressed)
        .map_err(|e| format!("GlobalB decompress failed: {e}"))?;

    let rest: Vec<String> = args.collect();
    let cars: Vec<String> = if rest.is_empty() {
        ["240SX", "SUPRA", "RX8", "SKYLINE", "MUSTANGGT", "GOLFGTI"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    } else {
        rest
    };

    for car in &cars {
        let Some(record) = gizmo_nfs::globalb::find_car(&globalb, car) else {
            println!("{car}: not in GlobalB");
            continue;
        };
        let handling = &record.handling;
        let Some(gearboxes) = car_driveline::find_gearboxes(&bundle, car) else {
            println!("{car}: no gearbox blocks");
            continue;
        };

        println!("================================================================");
        println!(
            "{car}   idle {:.0}   redline {:.0}   limiter {:.0} rpm",
            handling.engine.idle_rpm, handling.engine.red_line_rpm, handling.engine.limiter_rpm,
        );

        let mut torque_curve = [0.0f32; 9];
        for (slot, sample) in torque_curve.iter_mut().zip(handling.torque_curve().iter()) {
            *slot = sample.1;
        }

        // The engine-braking table `Engine::Init` (`0x5AA5A0`) builds at
        // `Engine+0x38` out of `+0x358`, which `0x594300` scales by
        // `1 - throttle * clutch`.
        let engine_braking = car_driveline::find_engine_braking(&bundle, car).unwrap_or([0.0; 3]);
        println!(
            "  engine braking (N m at idle, middle, limiter): {:.0} {:.0} {:.0}",
            engine_braking[0], engine_braking[1], engine_braking[2]
        );

        for (tier, gearbox) in gearboxes.iter().enumerate() {
            println!(
                "  tier {tier}: launch {:.3} ({:.0} rpm)  final {:.3}/{:.3}  bias {:.2}  reverse {:.3}  {} forward: {}",
                gearbox.launch,
                handling.engine.idle_rpm
                    + (handling.engine.red_line_rpm - handling.engine.idle_rpm) * gearbox.launch,
                gearbox.final_drive_front,
                gearbox.final_drive_rear,
                gearbox.rear_bias,
                gearbox.reverse,
                gearbox.forward.len(),
                gearbox
                    .forward
                    .iter()
                    .map(|r| format!("{r:.3}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );

            let spec = car_driveline::DrivelineSpec {
                idle: handling.engine.idle_rpm / RAD_S_TO_RPM,
                limit: handling.engine.limiter_rpm / RAD_S_TO_RPM,
                torque_curve,
                engine_braking,
                redline: handling.engine.red_line_rpm / RAD_S_TO_RPM,
                final_drive_front: gearbox.final_drive_front.abs(),
                final_drive_rear: gearbox.final_drive_rear.abs(),
                rear_bias: gearbox.rear_bias,
                gear_ratios: gearbox.ratio_table(),
                wheel_inertia: [1.2; 4],
                wheel_radius: [0.32; 4],
                clutch_stiffness: car_driveline::DEFAULT_CLUTCH_STIFFNESS,
                shift_speed: car_driveline::DEFAULT_SHIFT_SPEED,
                launch: gearbox.launch,
                shift_up: Vec::new(),
                shift_down: Vec::new(),
            }
            .with_shift_map();

            // What the ratios alone say, against what this runtime's map does.
            // A shift lands where the ratio step puts it; the only freedom is
            // where it leaves from, which is the shift point.
            for gear in 2..spec.gear_ratios.len() {
                let forward = gear - 1;
                let up = spec.shift_up.get(gear).copied().unwrap_or(0.0);
                let down = spec.shift_down.get(gear).copied().unwrap_or(0.0);
                let lands = if gear + 1 < spec.gear_ratios.len() {
                    spec.speed_after_shift(up, gear, gear + 1) * RAD_S_TO_RPM
                } else {
                    0.0
                };
                let back = if gear > 2 {
                    spec.speed_after_shift(down, gear, gear - 1) * RAD_S_TO_RPM
                } else {
                    0.0
                };
                println!(
                    "      gear {forward}: up at {:5.0} -> lands {lands:5.0}     down at {:5.0} -> lands {back:5.0}",
                    up * RAD_S_TO_RPM,
                    down * RAD_S_TO_RPM,
                );
            }
        }
        println!();
    }
    Ok(())
}
