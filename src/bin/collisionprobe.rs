#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../world_collision.rs"]
mod world_collision;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;

#[derive(Default)]
struct SpanStats {
    count: usize,
    vertical: usize,
    over_25: usize,
    over_100: usize,
    span_sum: f64,
    span_max: f32,
}

fn normal(triangle: [[f32; 3]; 3]) -> [f32; 3] {
    let ab = [
        triangle[1][0] - triangle[0][0],
        triangle[1][1] - triangle[0][1],
        triangle[1][2] - triangle[0][2],
    ];
    let ac = [
        triangle[2][0] - triangle[0][0],
        triangle[2][1] - triangle[0][1],
        triangle[2][2] - triangle[0][2],
    ];
    let mut value = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (value[0] * value[0] + value[1] * value[1] + value[2] * value[2])
        .sqrt()
        .max(0.000_001);
    for axis in &mut value {
        *axis /= length;
    }
    value
}

fn horizontal_slice(triangle: [[f32; 3]; 3], z: f32) -> Option<[[f32; 2]; 2]> {
    let mut points = Vec::<[f32; 2]>::new();
    for edge in 0..3 {
        let a = triangle[edge];
        let b = triangle[(edge + 1) % 3];
        let da = a[2] - z;
        let db = b[2] - z;
        if da.abs() < 0.000_01 {
            points.push([a[0], a[1]]);
        }
        if da * db < 0.0 {
            let amount = da / (da - db);
            points.push([a[0] + (b[0] - a[0]) * amount, a[1] + (b[1] - a[1]) * amount]);
        }
    }
    points.dedup_by(|a, b| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() < 0.000_1);
    (points.len() >= 2).then(|| [points[0], points[1]])
}

fn segment_distance(point: [f32; 2], segment: [[f32; 2]; 2]) -> f32 {
    let dx = segment[1][0] - segment[0][0];
    let dy = segment[1][1] - segment[0][1];
    let length_squared = dx * dx + dy * dy;
    if length_squared < 0.000_000_1 {
        return f32::INFINITY;
    }
    let amount = (((point[0] - segment[0][0]) * dx + (point[1] - segment[0][1]) * dy)
        / length_squared)
        .clamp(0.0, 1.0);
    let nearest = [segment[0][0] + dx * amount, segment[0][1] + dy * amount];
    ((point[0] - nearest[0]).powi(2) + (point[1] - nearest[1]).powi(2)).sqrt()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra_path = args
        .next()
        .ok_or("Usage: collisionprobe <L4RA.BUN> <STREAML4RA.BUN> <x> <y> <z> [radius=2]")?;
    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;
    let x = args.next().ok_or("missing x")?.parse::<f32>()?;
    let y = args.next().ok_or("missing y")?.parse::<f32>()?;
    let z = args.next().ok_or("missing z")?.parse::<f32>()?;
    let radius = args
        .next()
        .unwrap_or_else(|| "2".to_string())
        .parse::<f32>()?;

    let directory = track_streamer::parse_track_streamer(&fs::read(l4ra_path)?)?;
    let stream = fs::read(stream_path)?;
    let mut hits = Vec::<(f32, String)>::new();
    let mut tall_headers = BTreeMap::<(u16, u16, u16), usize>::new();
    let mut flag_stats = BTreeMap::<u16, SpanStats>::new();
    let mut polygon_count = 0usize;
    let mut tall_polygon_count = 0usize;

    for record_index in 26usize..=280 {
        let Some(record) = directory.record(record_index) else {
            continue;
        };
        let bytes = record.stream_slice(&stream)?;
        let Ok(collision) = world_collision::parse_world_collision(bytes) else {
            continue;
        };
        let mut reference_counts = vec![0usize; collision.polygons.len()];
        let mut reference_flags = vec![BTreeSet::<u16>::new(); collision.polygons.len()];
        for reference in &collision.references {
            let polygon = reference.polygon_index as usize;
            reference_counts[polygon] += 1;
            reference_flags[polygon].insert(reference.flags);
        }
        for (polygon_index, polygon) in collision.polygons.iter().enumerate() {
            polygon_count += 1;
            let z_min = polygon
                .vertices
                .iter()
                .map(|vertex| vertex[2])
                .fold(f32::INFINITY, f32::min);
            let z_max = polygon
                .vertices
                .iter()
                .map(|vertex| vertex[2])
                .fold(f32::NEG_INFINITY, f32::max);
            let z_span = z_max - z_min;
            let stats = flag_stats.entry(polygon.flags).or_default();
            stats.count += 1;
            stats.span_sum += z_span as f64;
            stats.span_max = stats.span_max.max(z_span);
            stats.over_25 += usize::from(z_span > 25.0);
            stats.over_100 += usize::from(z_span > 100.0);
            stats.vertical += usize::from(
                polygon
                    .triangles()
                    .any(|triangle| normal(triangle)[2].abs() < 0.55),
            );
            if z_max - z_min > 100.0 {
                tall_polygon_count += 1;
                *tall_headers
                    .entry((polygon.flags, polygon.material, polygon.unknown))
                    .or_default() += 1;
            }
            for (triangle_index, triangle) in polygon.triangles().enumerate() {
                let triangle_normal = normal(triangle);
                if triangle_normal[2].abs() >= 0.55 {
                    continue;
                }
                let Some(slice) = horizontal_slice(triangle, z) else {
                    continue;
                };
                let distance = segment_distance([x, y], slice);
                if distance > radius {
                    continue;
                }
                hits.push((
                    distance,
                    format!(
                        "rec {record_index:3} {:<4} poly {polygon_index:5} tri {triangle_index} dist {distance:6.3} normal [{:6.3},{:6.3},{:6.3}] surface {:04X} flags {:04X} material {:04X} unknown {:04X} refs {} ref_flags {:?} vertices {:?}",
                        record.name,
                        triangle_normal[0],
                        triangle_normal[1],
                        triangle_normal[2],
                        polygon.surface,
                        polygon.flags,
                        polygon.material,
                        polygon.unknown,
                        reference_counts[polygon_index],
                        reference_flags[polygon_index],
                        polygon.vertices,
                    ),
                ));
            }
        }
    }

    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut tall_headers = tall_headers.into_iter().collect::<Vec<_>>();
    tall_headers.sort_by(|a, b| b.1.cmp(&a.1));
    println!("Tall collision polygons (>100 z units): {tall_polygon_count}/{polygon_count}");
    for ((flags, material, unknown), count) in tall_headers.iter().take(12) {
        println!(
            "  {count:6} polygons · flags {flags:04X} material {material:04X} unknown {unknown:04X}"
        );
    }
    let mut flag_stats = flag_stats.into_iter().collect::<Vec<_>>();
    flag_stats.sort_by(|a, b| b.1.count.cmp(&a.1.count));
    println!("Largest polygon-flag groups:");
    for (flags, stats) in flag_stats.iter().take(64) {
        println!(
            "  flags {flags:04X} · {:6} polygons · {:6} vertical · {:6} >25 · {:6} >100 · avg span {:7.2} · max {:7.2}",
            stats.count,
            stats.vertical,
            stats.over_25,
            stats.over_100,
            stats.span_sum / stats.count as f64,
            stats.span_max,
        );
    }
    println!(
        "Collision faces within {radius:.2} of [{x:.2},{y:.2},{z:.2}]: {}",
        hits.len()
    );
    for (_, line) in hits.iter().take(80) {
        println!("{line}");
    }
    Ok(())
}
