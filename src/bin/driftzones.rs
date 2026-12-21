//! Which surfaces does a test track's driving line run over? (Item 126: a
//! drift's bonus counts the wheels on a surface other than road, `0x56CA80`
//! over the car's `+0x394..+0x3A0`, which a drift race does not force to
//! road: `0x59D250` forces it in a drag only.)
//!
//! For each point of the track's forward driving lines (`Routes<id>F.bin`),
//! a cross-section from -`span` to +`span` metres across the line, every
//! metre: the surface of the highest up-facing collision polygon within a
//! metre over the line's height there, as `0x5E72E0` would stand a wheel on
//! it. One letter a metre: R road, d road drift, c cobblestone, g grass, s
//! sidewalk, . nothing, ? other; and a census of the letters.
//!
//! Usage:
//!   driftzones <L4RG.BUN> <STREAML4RG.BUN> <Routes<id>F.bin> [span]

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../traffic_lanes.rs"]
mod traffic_lanes;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_topology.rs"]
mod world_topology;

use std::collections::BTreeMap;
use std::env;
use std::fs;

fn letter(surface: u8) -> char {
    match surface {
        1 => 'R',
        3 => 'd',
        11 => 'c',
        15 => 'g',
        16 => 's',
        _ => '?',
    }
}

fn up(v: &[[f32; 3]; 4]) -> f32 {
    let ab = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
    let ac = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 1.0e-6 {
        (n[2] / length).abs()
    } else {
        0.0
    }
}

/// A polygon's height over `p` by the triangle `p` lies in, in plan.
fn height_at(v: &[[f32; 3]; 4], p: [f32; 2]) -> Option<f32> {
    for [a, b, c] in [[v[0], v[1], v[2]], [v[0], v[2], v[3]]] {
        let d = |o: [f32; 3], q: [f32; 3]| {
            (q[0] - o[0]) * (p[1] - o[1]) - (q[1] - o[1]) * (p[0] - o[0])
        };
        let (x, y, z) = (d(a, b), d(b, c), d(c, a));
        if !((x >= 0.0 && y >= 0.0 && z >= 0.0) || (x <= 0.0 && y <= 0.0 && z <= 0.0)) {
            continue;
        }
        let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if det.abs() < 1.0e-6 {
            continue;
        }
        let l1 = ((b[1] - c[1]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[1])) / det;
        let l2 = ((c[1] - a[1]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[1])) / det;
        return Some(l1 * a[2] + l2 * b[2] + (1.0 - l1 - l2) * c[2]);
    }
    None
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        return Err("driftzones <L4RG.BUN> <STREAML4RG.BUN> <Routes<id>F.bin> [span]".into());
    }
    let directory = track_streamer::parse_track_streamer(&fs::read(&args[0])?)?;
    let stream = fs::read(&args[1])?;
    let network = traffic_lanes::Network::parse(&fs::read(&args[2])?)?;
    let span: i32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(8);
    let mut polygons = Vec::new();
    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        if let Ok(collision) = world_collision::parse_world_collision(bytes) {
            polygons.extend(
                collision
                    .polygons
                    .into_iter()
                    .filter(|polygon| up(&polygon.vertices) >= 0.3),
            );
        }
    }
    let mut census = BTreeMap::<char, usize>::new();
    for route in &network.routes {
        println!("route {} {} points {}", route.id, route.name, route.count);
        for point in &network.points[route.first..route.first + route.count] {
            let right = [point.tangent[1], -point.tangent[0]];
            let mut row = String::new();
            for metre in -span..=span {
                let p = [
                    point.position[0] + right[0] * metre as f32,
                    point.position[1] + right[1] * metre as f32,
                ];
                let top = polygons
                    .iter()
                    .filter_map(|polygon| {
                        let z = height_at(&polygon.vertices, p)?;
                        (z <= point.position[2] + 1.0 && z >= point.position[2] - 2.0)
                            .then_some((z, (polygon.flags & 0xFF) as u8))
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                let c = top.map_or('.', |(_, surface)| letter(surface));
                *census.entry(c).or_default() += 1;
                row.push(c);
            }
            println!(
                "  ({:8.1},{:8.1}) half {:4.1}  {row}",
                point.position[0], point.position[1], point.half_width
            );
        }
    }
    println!("census: {census:?}");
    Ok(())
}
