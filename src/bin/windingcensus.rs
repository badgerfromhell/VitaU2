//! Which way do the stock cars' faces wind? Item 16's missing measurement.
//!
//! For every car under `CARS/` with a `GEOMETRY.BIN`, the stock selection the
//! runtime draws (`gizmo_nfs::select_stock_car`), and for each part the share
//! of its triangles whose winding normal points away from the body's centre.
//! A mostly convex body makes "outward" a ground truth that needs no trust in
//! the winding: a shell part near 100% winds outward, one near 0% is mirrored
//! or inside out, and one in between is not a shell (an interior, a grille,
//! a wheel well). Signing the car's key-light dot needs to know which parts
//! are which before it can be trusted.
//!
//! Usage:
//!   windingcensus <CARS dir> [CAR ...]

use std::collections::BTreeMap;
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let Some(cars_dir) = args.first() else {
        return Err("Usage: windingcensus <CARS dir> [CAR ...]".into());
    };
    let mut cars = args[1..].to_vec();
    if cars.is_empty() {
        for entry in fs::read_dir(cars_dir)? {
            let entry = entry?;
            if entry.path().join("GEOMETRY.BIN").is_file() {
                cars.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        cars.sort();
    }

    // Parts by their share outward, over every car.
    let mut histogram = BTreeMap::<&str, (usize, usize)>::new();
    let bins = ["under 10%", "10-40%", "40-60%", "60-90%", "90% and over"];
    for bin in bins {
        histogram.insert(bin, (0, 0));
    }
    let mut cars_read = 0usize;
    for car in &cars {
        let Ok(bytes) = fs::read(format!("{cars_dir}/{car}/GEOMETRY.BIN")) else {
            continue;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(&bytes) else {
            println!("{car}: geometry did not parse");
            continue;
        };
        let selected = gizmo_nfs::select_stock_car(&parts);
        if selected.is_empty() {
            continue;
        }
        cars_read += 1;
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for part in &selected {
            for p in &part.positions {
                for axis in 0..3 {
                    low[axis] = low[axis].min(p[axis]);
                    high[axis] = high[axis].max(p[axis]);
                }
            }
        }
        let centre: [f32; 3] = std::array::from_fn(|axis| 0.5 * (low[axis] + high[axis]));

        let (mut outward_total, mut total) = (0usize, 0usize);
        let mut inward_parts = Vec::new();
        for part in &selected {
            let (mut outward, mut counted) = (0usize, 0usize);
            for triangle in part.indices.chunks_exact(3) {
                let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(|i| i as usize);
                let (Some(a), Some(b), Some(c)) = (
                    part.positions.get(a),
                    part.positions.get(b),
                    part.positions.get(c),
                ) else {
                    continue;
                };
                let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let normal = [
                    e1[1] * e2[2] - e1[2] * e2[1],
                    e1[2] * e2[0] - e1[0] * e2[2],
                    e1[0] * e2[1] - e1[1] * e2[0],
                ];
                if normal.iter().map(|v| v * v).sum::<f32>() < 1.0e-12 {
                    continue;
                }
                let middle: [f32; 3] =
                    std::array::from_fn(|axis| (a[axis] + b[axis] + c[axis]) / 3.0);
                let away = (0..3)
                    .map(|axis| normal[axis] * (middle[axis] - centre[axis]))
                    .sum::<f32>();
                counted += 1;
                if away > 0.0 {
                    outward += 1;
                }
            }
            if counted == 0 {
                continue;
            }
            outward_total += outward;
            total += counted;
            let share = outward as f32 / counted as f32;
            let bin = match share {
                s if s < 0.10 => bins[0],
                s if s < 0.40 => bins[1],
                s if s < 0.60 => bins[2],
                s if s < 0.90 => bins[3],
                _ => bins[4],
            };
            let entry = histogram.get_mut(bin).unwrap();
            entry.0 += 1;
            entry.1 += counted;
            if share < 0.40 {
                inward_parts.push((share, counted, part.name.clone()));
            }
        }
        inward_parts.sort_by(|a, b| b.1.cmp(&a.1));
        println!(
            "{car:<12} {:>3} parts {:>6} tris, {:>5.1}% outward; under 40%: {}",
            selected.len(),
            total,
            outward_total as f32 * 100.0 / total.max(1) as f32,
            if inward_parts.is_empty() {
                "none".to_string()
            } else {
                inward_parts
                    .iter()
                    .take(4)
                    .map(|(share, tris, name)| format!("{name} {:.0}% of {tris}", share * 100.0))
                    .collect::<Vec<_>>()
                    .join(", ")
                    + if inward_parts.len() > 4 {
                        format!(" and {} more", inward_parts.len() - 4)
                    } else {
                        String::new()
                    }
                    .as_str()
            }
        );
    }
    println!("{cars_read} cars; parts by the share of their triangles winding outward:");
    for bin in bins {
        let (parts, tris) = histogram[bin];
        println!("  {bin:>12}: {parts:>5} parts, {tris:>7} triangles");
    }
    Ok(())
}
