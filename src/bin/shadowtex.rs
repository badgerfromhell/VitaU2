//! Where is a car's in-game shadow texture, and what does it look like?
//!
//! The original builds the name `<CAR>_SHADOWIG` (`0x638190`), hashes it, and
//! draws the texture it finds under the car (`0x6162E0`). This looks that
//! hash up in the car's own `CARS/<CAR>/TEXTURES.BIN` and in the global car
//! pack `CARS/TEXTURES.BIN`, lists every entry named `*SHADOW*` in both, and
//! for the one the car would use prints its size, its colour and alpha, the
//! box its alpha covers, and a coarse alpha map, so the silhouette's
//! orientation against the texture's u and v can be read off.
//!
//! Usage:
//!   shadowtex <CARS dir> [CAR ...]
//!
//! Without a car, the 240SX.

#![allow(dead_code)]

#[path = "../car_materials.rs"]
mod car_materials;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let Some(cars_dir) = args.first() else {
        return Err("Usage: shadowtex <CARS dir> [CAR ...]".into());
    };
    let cars = if args.len() > 1 {
        args[1..].to_vec()
    } else {
        vec!["240SX".to_string()]
    };
    let global_path = format!("{cars_dir}/TEXTURES.BIN");
    let global = fs::read(&global_path)?;
    for car in &cars {
        let own_path = format!("{cars_dir}/{car}/TEXTURES.BIN");
        let own = fs::read(&own_path)?;
        let wanted = car_materials::bstring_hash(&format!("{car}_SHADOWIG"));
        println!("{car}: {car}_SHADOWIG hashes to {wanted:08X}");
        for (label, bytes) in [("own", &own), ("global", &global)] {
            let directory = gizmo_nfs::Tpk::directory(bytes)?;
            for entry in &directory {
                let Ok(texture) = gizmo_nfs::Tpk::decode_one(bytes, entry) else {
                    continue;
                };
                let is_wanted = entry.hash.0 == wanted;
                if !is_wanted && !texture.name.to_uppercase().contains("SHADOW") {
                    continue;
                }
                println!(
                    "  {label:6} {:08X} {:<24} {}x{}{}",
                    entry.hash.0,
                    texture.name,
                    texture.width,
                    texture.height,
                    if is_wanted {
                        "  <- the one the car uses"
                    } else {
                        ""
                    }
                );
                if is_wanted {
                    describe(
                        texture.width as usize,
                        texture.height as usize,
                        &texture.rgba,
                    );
                }
            }
        }
    }
    Ok(())
}

fn describe(width: usize, height: usize, rgba: &[u8]) {
    let pixels = width * height;
    if pixels == 0 || rgba.len() < pixels * 4 {
        println!("    no pixels");
        return;
    }
    let (mut sum, mut min_a, mut max_a) = ([0u64; 4], 255u8, 0u8);
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for y in 0..height {
        for x in 0..width {
            let p = &rgba[(y * width + x) * 4..(y * width + x) * 4 + 4];
            for channel in 0..4 {
                sum[channel] += u64::from(p[channel]);
            }
            min_a = min_a.min(p[3]);
            max_a = max_a.max(p[3]);
            if p[3] > 16 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    let mean = sum.map(|value| value as f64 / pixels as f64);
    println!(
        "    mean rgba ({:.0}, {:.0}, {:.0}, {:.0}), alpha {min_a}..{max_a}",
        mean[0], mean[1], mean[2], mean[3]
    );
    if x0 <= x1 {
        println!("    alpha over 16 covers u {x0}..{x1} of {width}, v {y0}..{y1} of {height}");
    }
    // A coarse map, one character per cell, darker for more alpha.
    let columns = 48.min(width);
    let rows = (columns * height / width / 2).max(1).min(height);
    let ramp = [' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
    for row in 0..rows {
        let line = (0..columns)
            .map(|column| {
                let (xa, xb) = (column * width / columns, (column + 1) * width / columns);
                let (ya, yb) = (row * height / rows, (row + 1) * height / rows);
                let mut total = 0u64;
                let mut count = 0u64;
                for y in ya..yb.max(ya + 1) {
                    for x in xa..xb.max(xa + 1) {
                        total += u64::from(rgba[(y * width + x) * 4 + 3]);
                        count += 1;
                    }
                }
                ramp[(total / count.max(1) * 9 / 255) as usize]
            })
            .collect::<String>();
        println!("    |{line}|");
    }
}
