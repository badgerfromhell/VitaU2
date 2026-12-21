//! Validates the authored-light parser against the real install.
//!
//! Usage:
//!   lightprobe <L4RA.BUN> <STREAML4RA.BUN>

#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world_lights.rs"]
mod world_lights;

use std::collections::BTreeMap;
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: lightprobe <L4RA.BUN> <STREAML4RA.BUN>";
    let directory_bytes = fs::read(args.next().ok_or(usage)?)?;
    let stream_bytes = fs::read(args.next().ok_or(usage)?)?;
    let directory = track_streamer::parse_track_streamer(&directory_bytes)?;

    // Optional "near X Y Z RADIUS" mode: dump every authored light inside a
    // sphere, with the record it came from, then the level the runtime would
    // bake at that point. Used to answer why a lamp post in a run log casts
    // nothing.
    let rest: Vec<String> = args.collect();
    if rest.first().map(|s| s.as_str()) == Some("near") {
        let n: Vec<f32> = rest[1..].iter().filter_map(|v| v.parse().ok()).collect();
        if n.len() < 4 {
            return Err("Usage: lightprobe <dir> <stream> near X Y Z RADIUS".into());
        }
        let (point, reach) = ([n[0], n[1], n[2]], n[3]);
        let mut all = Vec::new();
        let mut near = Vec::new();
        for index in 0..directory.records.len() {
            let Some(record) = directory.record(index) else {
                continue;
            };
            let Ok(payload) = record.stream_slice(&stream_bytes) else {
                continue;
            };
            for light in world_lights::parse_world_lights(payload) {
                let d = ((light.position[0] - point[0]).powi(2)
                    + (light.position[1] - point[1]).powi(2)
                    + (light.position[2] - point[2]).powi(2))
                .sqrt();
                if d <= reach {
                    near.push((index, d, light));
                }
                all.push(light);
            }
        }
        near.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        println!("lights within {reach} of ({}, {}, {})", n[0], n[1], n[2]);
        for (index, d, light) in &near {
            println!(
                "rec {index:>3} hash {:08X} d {d:7.2} pos ({:9.2},{:9.2},{:8.2}) rgb {:02X}{:02X}{:02X} in {:.1} out {:.1} dir ({:.2},{:.2},{:.2}) kind {:08X}",
                light.hash,
                light.position[0],
                light.position[1],
                light.position[2],
                (light.colour[0] * 255.0).round() as u8,
                (light.colour[1] * 255.0).round() as u8,
                (light.colour[2] * 255.0).round() as u8,
                light.inner_radius,
                light.outer_radius,
                light.direction[0],
                light.direction[1],
                light.direction[2],
                light.kind,
            );
        }
        println!("{} lights near, {} in the whole map", near.len(), all.len());
        let level = world_lights::accumulate(&all, point, [0.0, 0.0, 1.0]);
        println!("accumulate at the point with an up normal: {level:?}");
        return Ok(());
    }

    let mut total = 0usize;
    let mut sections_with_lights = 0usize;
    let mut colours: BTreeMap<String, usize> = BTreeMap::new();
    let mut radii: BTreeMap<String, usize> = BTreeMap::new();
    let mut directions: BTreeMap<String, usize> = BTreeMap::new();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut globals = 0usize;

    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(payload) = record.stream_slice(&stream_bytes) else {
            continue;
        };
        let lights = world_lights::parse_world_lights(payload);
        if lights.is_empty() {
            continue;
        }
        sections_with_lights += 1;
        total += lights.len();
        for light in &lights {
            *colours
                .entry(format!(
                    "{:02X}{:02X}{:02X}",
                    (light.colour[0] * 255.0).round() as u8,
                    (light.colour[1] * 255.0).round() as u8,
                    (light.colour[2] * 255.0).round() as u8,
                ))
                .or_default() += 1;
            *radii
                .entry(format!("{:.0}", light.outer_radius))
                .or_default() += 1;
            *directions
                .entry(format!(
                    "{:.0},{:.0},{:.0}",
                    light.direction[0], light.direction[1], light.direction[2]
                ))
                .or_default() += 1;
            *kinds.entry(format!("{:08X}", light.kind)).or_default() += 1;
            if light.is_global() {
                globals += 1;
            }
        }
    }

    println!("NFSU2 AUTHORED LIGHT PROBE");
    println!("==========================");
    println!("Sections with lights : {sections_with_lights}");
    println!("Light records        : {total}");
    println!("Global lights        : {globals}");
    println!();
    let dump = |label: &str, map: &BTreeMap<String, usize>| {
        let mut rows: Vec<(&String, &usize)> = map.iter().collect();
        rows.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
        println!("{label}:");
        for (value, count) in rows.iter().take(8) {
            println!("   {value:<12} {count}");
        }
        println!();
    };
    dump("Colours (RGB)", &colours);
    dump("Outer radius", &radii);
    dump("Direction", &directions);
    dump("Kind field", &kinds);

    Ok(())
}
