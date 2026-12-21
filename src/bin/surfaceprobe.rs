//! What surface does the original put under a wheel?
//!
//! The wheel's surface index (`Wheel+0x114`, `0x59D01C`) is what the world's
//! surface query (`0x5E72E0`) hands back: the byte at `+0x0B` of its cached
//! plane record, which `0x5D7F10` copies from the `0x34134` polygon's third
//! byte, the low byte of the runtime's `CollisionPolygon::flags`. The index
//! names a row of the surface table at `0x800EE0 + i x 0x98` (`ROAD` 1,
//! `DIRT` 8, `GRAVEL` 9, `GRASS` 15, `SIDEWALK` 16, ...).
//!
//! The census counts every up-facing polygon on the map by that byte, with
//! its area; a point lists the polygons stacked over it, their heights and
//! surfaces.
//!
//! Usage:
//!   surfaceprobe <L4RA.BUN> <STREAML4RA.BUN> [--census] [x,y ...]

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;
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

/// `0x800EE0 + i x 0x98`: the surface table's names, index 0 unused.
const NAMES: [&str; 30] = [
    "-",
    "ROAD",
    "ROAD_WET",
    "ROAD_DRIFT",
    "ROAD_SMOKE_1",
    "ROAD_SMOKE_2",
    "ROAD_SMOKE_3",
    "ROAD_BRIDGE",
    "DIRT",
    "GRAVEL",
    "ROUGH_ROAD",
    "COBBLESTONE",
    "STAIRS",
    "PUDDLE",
    "DEEP_WATER",
    "GRASS",
    "SIDEWALK",
    "WOOD",
    "PLASTIC",
    "GLASS",
    "SOLID_WALL",
    "SEE_THROUGH_WALL",
    "PLANT",
    "POST",
    "?24",
    "?25",
    "?26",
    "?27",
    "?28",
    "?29",
];

fn name(surface: u8) -> &'static str {
    NAMES.get(usize::from(surface)).copied().unwrap_or("?")
}

fn up(v: &[[f32; 3]; 4]) -> Option<(f32, f32)> {
    let ab = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
    let ac = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    (length > 1.0e-6).then(|| ((n[2] / length).abs(), length * 0.5))
}

/// A polygon's height over `p` by its first triangle's plane, when `p` lies
/// inside either of its triangles in plan.
fn height_at(v: &[[f32; 3]; 4], p: [f32; 2]) -> Option<f32> {
    let inside = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
        let d = |o: [f32; 3], q: [f32; 3]| {
            (q[0] - o[0]) * (p[1] - o[1]) - (q[1] - o[1]) * (p[0] - o[0])
        };
        let (x, y, z) = (d(a, b), d(b, c), d(c, a));
        (x >= 0.0 && y >= 0.0 && z >= 0.0) || (x <= 0.0 && y <= 0.0 && z <= 0.0)
    };
    for [a, b, c] in [[v[0], v[1], v[2]], [v[0], v[2], v[3]]] {
        if !inside(a, b, c) {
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
    let l4ra = fs::read(&args[0])?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let stream = fs::read(&args[1])?;
    let mut polygons = Vec::new();
    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        if let Ok(collision) = world_collision::parse_world_collision(bytes) {
            for polygon in collision.polygons {
                polygons.push((index, polygon));
            }
        }
    }
    let mut points = Vec::new();
    let mut census = false;
    let mut list = None::<u8>;
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        if arg == "--census" {
            census = true;
            continue;
        }
        if arg == "--list" {
            list = rest.next().and_then(|value| value.parse().ok());
            continue;
        }
        let (x, y) = arg.split_once(',').ok_or("x,y")?;
        points.push([x.parse::<f32>()?, y.parse::<f32>()?]);
    }
    if census {
        // Up-facing (|n.z| >= 0.3) by the surface byte: count, area, flag
        // bytes seen.
        let mut rows = BTreeMap::<u8, (usize, f32, BTreeMap<u8, usize>)>::new();
        for (_, polygon) in &polygons {
            let Some((nz, area)) = up(&polygon.vertices) else {
                continue;
            };
            if nz < 0.3 {
                continue;
            }
            let surface = (polygon.flags & 0xFF) as u8;
            let row = rows.entry(surface).or_default();
            row.0 += 1;
            row.1 += area;
            *row.2.entry((polygon.flags >> 8) as u8).or_default() += 1;
        }
        println!("up-facing polygons by surface byte: count, area m2, flag bytes");
        for (surface, (count, area, flags)) in rows {
            let flags = flags
                .iter()
                .map(|(flag, n)| format!("{flag:02X}x{n}"))
                .collect::<Vec<_>>()
                .join(" ");
            println!(
                "  {surface:3} {:<16} {count:7} {area:11.0}  {flags}",
                name(surface)
            );
        }
    }
    if let Some(surface) = list {
        // Every 50th up-facing polygon of that surface: its centre and record.
        let mut seen = 0usize;
        for (record, polygon) in &polygons {
            if (polygon.flags & 0xFF) as u8 != surface
                || up(&polygon.vertices).is_none_or(|(nz, _)| nz < 0.3)
            {
                continue;
            }
            seen += 1;
            if seen % 50 == 1 {
                let c = polygon.vertices.iter().fold([0.0f32; 3], |sum, v| {
                    [
                        sum[0] + v[0] / 4.0,
                        sum[1] + v[1] / 4.0,
                        sum[2] + v[2] / 4.0,
                    ]
                });
                println!(
                    "  record {record:3} centre {:.1},{:.1} z {:.2}",
                    c[0], c[1], c[2]
                );
            }
        }
    }
    for point in points {
        println!("at ({:.1}, {:.1}):", point[0], point[1]);
        let mut stack = polygons
            .iter()
            .filter_map(|(record, polygon)| {
                height_at(&polygon.vertices, point).map(|z| (z, *record, polygon))
            })
            .collect::<Vec<_>>();
        stack.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (z, record, polygon) in stack {
            let nz = up(&polygon.vertices).map_or(0.0, |(nz, _)| nz);
            // The runtime's decode is `0x5D2CC0`'s now: the `+0x04` word plus
            // the vertex's height word over 256. The raw words beside it.
            let words = polygon
                .vertices
                .map(|v| ((v[2] - f32::from(polygon.material as i16)) * 256.0).round() as i32);
            println!(
                "  z {z:8.2}  base {:5} unk {:04X} zwords {words:?}  record {record:3}  surface {:3} {:<14} flags {:04X} group {:3} up {nz:.2}",
                polygon.material as i16,
                polygon.unknown,
                polygon.flags & 0xFF,
                name((polygon.flags & 0xFF) as u8),
                polygon.flags,
                polygon.surface & 0xFF,
            );
        }
    }
    Ok(())
}
