//! Would the original's own walls block a road where a car drives it?
//!
//! With the collision heights decoded as `0x5D2CC0` decodes them (the
//! polygon's `+0x04` word in metres plus the vertex's word over 256), the
//! original's upright polygons stand where its walls are. The runtime took
//! none of them as chassis walls, having read the class along record 276's
//! stone wall (`0x1214`, surface 20 `SOLID_WALL`) as kerb lines crossing
//! 694 roads. This counts every upright polygon by flags word, and how many
//! a free-roam route crosses at the route's own height: a wall there that
//! reaches from under the road to a car's height over it would stop a car
//! on the road.
//!
//! Usage:
//!   wallprobe <L4RA.BUN> <STREAML4RA.BUN> <RoutesFreeRoam.bin> [--show FLAGS]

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

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;

fn upright(v: &[[f32; 3]; 4]) -> bool {
    let ab = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
    let ac = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    length > 1.0e-6 && (n[2] / length).abs() <= 0.55
}

fn plan_line(v: &[[f32; 3]; 4]) -> ([f32; 2], [f32; 2]) {
    (0..4)
        .map(|i| ([v[i][0], v[i][1]], [v[(i + 1) % 4][0], v[(i + 1) % 4][1]]))
        .max_by(|x, y| {
            (x.1[0] - x.0[0])
                .hypot(x.1[1] - x.0[1])
                .total_cmp(&(y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1]))
        })
        .unwrap()
}

/// Where segment `a b` crosses `c d`, as the fraction along `c d`.
fn crossing(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> Option<f32> {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let denom = r[0] * s[1] - r[1] * s[0];
    if denom.abs() < 1.0e-9 {
        return None;
    }
    let q = [c[0] - a[0], c[1] - a[1]];
    let t = (q[0] * s[1] - q[1] * s[0]) / denom;
    let u = (q[0] * r[1] - q[1] * r[0]) / denom;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(u)
}

#[derive(Default)]
struct Class {
    count: usize,
    length: f32,
    extruded: usize,
    crossed: usize,
    at_level: usize,
    examples: Vec<String>,
    /// How tall: under 0.3, 0.3-1, 1-2, 2-4, 4-8, 8 m and over.
    spans: [usize; 6],
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let l4ra = fs::read(&args[0])?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let stream = fs::read(&args[1])?;
    let network = traffic_lanes::Network::parse(&fs::read(&args[2])?)?;
    let show = args
        .iter()
        .position(|arg| arg == "--show")
        .and_then(|at| args.get(at + 1))
        .and_then(|text| u16::from_str_radix(text, 16).ok());
    // Every route's consecutive points, binned by 16 m cells.
    const CELL: f32 = 16.0;
    let cell = |p: [f32; 2]| ((p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32);
    let mut grid = HashMap::<(i32, i32), Vec<([f32; 3], [f32; 3])>>::new();
    for route in &network.routes {
        let points = &network.points[route.first..route.first + route.count];
        for pair in points.windows(2) {
            let (a, b) = (pair[0].position, pair[1].position);
            let (lo, hi) = (
                cell([a[0].min(b[0]), a[1].min(b[1])]),
                cell([a[0].max(b[0]), a[1].max(b[1])]),
            );
            for cy in lo.1..=hi.1 {
                for cx in lo.0..=hi.0 {
                    grid.entry((cx, cy)).or_default().push((a, b));
                }
            }
        }
    }
    let mut classes = BTreeMap::<(u16, bool), Class>::new();
    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(collision) = world_collision::parse_world_collision(bytes) else {
            continue;
        };
        for polygon in collision.polygons {
            let v = &polygon.vertices;
            if !upright(v) {
                continue;
            }
            let (a, b) = plan_line(v);
            let low = v.iter().map(|q| q[2]).fold(f32::INFINITY, f32::min);
            let high = v.iter().map(|q| q[2]).fold(f32::NEG_INFINITY, f32::max);
            // A race barrier group's member (its first byte) stands only in a race.
            let grouped = polygon.surface & 0xFF != 0;
            let class = classes.entry((polygon.flags, grouped)).or_default();
            class.count += 1;
            class.length += (b[0] - a[0]).hypot(b[1] - a[1]);
            class.extruded += usize::from(high - low >= 200.0);
            let bucket = [0.3, 1.0, 2.0, 4.0, 8.0]
                .iter()
                .position(|&limit| high - low < limit)
                .unwrap_or(5);
            class.spans[bucket] += 1;
            let (lo, hi) = (
                cell([a[0].min(b[0]), a[1].min(b[1])]),
                cell([a[0].max(b[0]), a[1].max(b[1])]),
            );
            let mut crossed = false;
            let mut at_level = None::<f32>;
            for cy in lo.1..=hi.1 {
                for cx in lo.0..=hi.0 {
                    for &(c, d) in grid.get(&(cx, cy)).into_iter().flatten() {
                        let Some(u) = crossing(a, b, [c[0], c[1]], [d[0], d[1]]) else {
                            continue;
                        };
                        crossed = true;
                        let road = c[2] + (d[2] - c[2]) * u;
                        // A car on the road there: its body from 0.2 m to
                        // 1.2 m over it.
                        if low <= road + 0.2 && high >= road + 1.2 {
                            at_level = Some(road);
                        }
                    }
                }
            }
            class.crossed += usize::from(crossed);
            if let Some(road) = at_level {
                class.at_level += 1;
                if class.examples.len() < 6 {
                    class.examples.push(format!(
                        "record {index} ({:.1},{:.1})-({:.1},{:.1}) z {low:.2}..{high:.2} road {road:.2}",
                        a[0], a[1], b[0], b[1]
                    ));
                }
            }
        }
    }
    println!("upright polygons by flags: count, plan length, extruded (200 m+), crossed by a route, crossed at the route's height");
    let mut rows = classes.into_iter().collect::<Vec<_>>();
    rows.sort_by(|x, y| y.1.count.cmp(&x.1.count));
    for ((flags, grouped), class) in &rows {
        println!(
            "  {flags:04X}{}  {:6}  {:9.0} m  extruded {:6}  crossed {:5}  at level {:5}",
            if *grouped { " grouped" } else { "        " },
            class.count,
            class.length,
            class.extruded,
            class.crossed,
            class.at_level
        );
    }
    if let Some(flags) = show {
        if let Some((_, class)) = rows.iter().find(|(each, _)| *each == (flags, false)) {
            for example in &class.examples {
                println!("    {example}");
            }
            let spans = &class.spans;
            println!("    height spans (m): under 0.3, 0.3-1, 1-2, 2-4, 4-8, 8 and over");
            println!("    {:?}", spans);
        }
    }
    Ok(())
}
