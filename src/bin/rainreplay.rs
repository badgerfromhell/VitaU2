//! Does the rain (N7) panic on a drive the device logged? Runs 0135 and 0136
//! (v70) ended with no line in the log while it rained and the car moved;
//! run 0137 rained 50 s standing still and did not. This feeds `rain::Rain`
//! the runlog's samples, interpolated frame by frame, with Rain on Always,
//! as `main.rs` does each frame, and lets a panic print where it was.
//!
//! The camera stands behind the car along its heading (the chase view's
//! place is not in the log); the car's velocity is its heading and speed.
//!
//! What a frame costs (item 62): its time and its heap calls, the frames
//! under a cover (no particle drawn) apart from those in the open, and a
//! digest of all it gave, for a before and an after.
//!
//! Usage: rainreplay <L4RA.BUN> <PathsFreeRoam.bin> <runlog.csv> [--fps N]
//!                   [--from S] [--to S] [--repeat N] [--always 0|1]

#![allow(dead_code)]

#[path = "../ai_driver.rs"]
mod ai_driver;
#[path = "../ai_driver_tables.rs"]
mod ai_driver_tables;
#[path = "../ai_planner.rs"]
mod ai_planner;
#[path = "../ai_planner_tables.rs"]
mod ai_planner_tables;
#[path = "../ai_steering.rs"]
mod ai_steering;
#[path = "../native_math.rs"]
mod native_math;
#[path = "../rain.rs"]
mod rain;
#[path = "../rain_camera.rs"]
mod rain_camera;
#[path = "../rain_fog.rs"]
mod rain_fog;
#[path = "../rain_pose.rs"]
mod rain_pose;
#[path = "../rain_precip.rs"]
mod rain_precip;
#[path = "../rain_reflection.rs"]
mod rain_reflection;
#[path = "../rain_render.rs"]
mod rain_render;
#[path = "../rain_tint.rs"]
mod rain_tint;
#[path = "../regional_grid.rs"]
mod regional_grid;
#[path = "../shops.rs"]
mod shops;
#[path = "../sky.rs"]
mod sky;
#[path = "../spec_json.rs"]
mod spec_json;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../weather.rs"]
mod weather;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::alloc::{GlobalAlloc, Layout, System};
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// The heap, its calls counted.
struct Counted;

static CALLS: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        System.dealloc(pointer, layout)
    }
}

#[global_allocator]
static HEAP: Counted = Counted;

const USAGE: &str = "Usage: rainreplay <L4RA.BUN> <PathsFreeRoam.bin> <runlog.csv> \
[--fps N] [--from S] [--to S] [--repeat N] [--always 0|1]";

/// One logged sample: time, place, heading and speed.
#[derive(Clone, Copy)]
struct Sample {
    t: f32,
    p: [f32; 3],
    heading: f32,
    kmh: f32,
}

fn samples(csv: &str) -> Vec<Sample> {
    let mut lines = csv.lines();
    let header: Vec<&str> = lines.next().unwrap_or("").split(',').collect();
    let at = |name: &str| header.iter().position(|h| *h == name);
    let (Some(kind), Some(x), Some(y), Some(z), Some(h), Some(v)) = (
        at("kind"),
        at("x"),
        at("y"),
        at("z"),
        at("heading_deg"),
        at("speed_kmh"),
    ) else {
        return Vec::new();
    };
    lines
        .filter_map(|line| {
            let cells: Vec<&str> = line.split(',').collect();
            if cells.get(kind) != Some(&"sample") {
                return None;
            }
            let num = |i: usize| cells.get(i).and_then(|c| c.parse::<f32>().ok());
            Some(Sample {
                t: num(0)?,
                p: [num(x)?, num(y)?, num(z)?],
                heading: num(h)?.to_radians(),
                kmh: num(v).unwrap_or(0.0),
            })
        })
        .collect()
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let mut fps = 25.0f32;
    let mut from = 0.0f32;
    let mut to = f32::MAX;
    let mut repeat = 1u32;
    let mut always = true;
    let mut i = 3;
    while i < args.len() {
        let value = args.get(i + 1).and_then(|v| v.parse::<f32>().ok());
        match (args[i].as_str(), value) {
            ("--fps", Some(v)) => fps = v,
            ("--from", Some(v)) => from = v,
            ("--to", Some(v)) => to = v,
            ("--repeat", Some(v)) => repeat = v as u32,
            ("--always", Some(v)) => always = v != 0.0,
            _ => {
                eprintln!("{USAGE}");
                std::process::exit(2);
            }
        }
        i += 2;
    }
    let bundle = fs::read(&args[0]).expect("bundle");
    let paths = fs::read(&args[1]).expect("paths");
    let csv = fs::read_to_string(&args[2]).expect("runlog");
    let track: Vec<Sample> = samples(&csv)
        .into_iter()
        .filter(|s| s.t >= from && s.t <= to)
        .collect();
    if track.len() < 2 {
        eprintln!("fewer than two samples in range");
        std::process::exit(1);
    }
    let zones = shops::parse_zones(&paths);
    let covers = rain_precip::covers_of(&zones);
    let resources = rain::Resources::from_bundle(&bundle);
    println!(
        "zones {} covers {} rain grid {} samples {} from {:.1} to {:.1} s",
        zones.len(),
        covers.len(),
        resources.rain.is_some(),
        track.len(),
        track[0].t,
        track[track.len() - 1].t
    );
    let settings = rain::Settings {
        mode: if always {
            rain::Mode::Always
        } else {
            rain::Mode::Weather
        },
        ..rain::Settings::default()
    };
    let dt = 1.0 / fps;
    let mut rain_system = rain::Rain::new(resources, covers);
    let mut frames = 0u64;
    let (mut most_quads, mut most_drops) = (0usize, 0usize);
    // In the open, under a cover, and dry: frames, nanoseconds, heap calls.
    let mut costs = [[0u64; 3]; 3];
    let mut digest = std::collections::hash_map::DefaultHasher::new();
    for pass in 0..repeat {
        let mut t = track[0].t;
        let mut k = 0usize;
        while k + 1 < track.len() {
            while k + 1 < track.len() && track[k + 1].t < t {
                k += 1;
            }
            if k + 1 >= track.len() {
                break;
            }
            let (a, b) = (track[k], track[k + 1]);
            let span = (b.t - a.t).max(1e-3);
            let w = ((t - a.t) / span).clamp(0.0, 1.0);
            let lerp = |p: f32, q: f32| p + (q - p) * w;
            let p = [
                lerp(a.p[0], b.p[0]),
                lerp(a.p[1], b.p[1]),
                lerp(a.p[2], b.p[2]),
            ];
            let heading = lerp(a.heading, b.heading);
            let speed = lerp(a.kmh, b.kmh) / 3.6;
            let (s, c) = heading.sin_cos();
            let forward = [c, s, 0.0];
            let pose = [
                c, s, 0.0, 0.0, //
                -s, c, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                p[0], p[1], p[2], 1.0,
            ];
            let eye = [p[0] - 6.0 * c, p[1] - 6.0 * s, p[2] + 2.0];
            let calls = CALLS.load(Ordering::Relaxed);
            let started = Instant::now();
            let out = rain_system.frame(&rain::Input {
                dt,
                driving: true,
                frozen: false,
                car: rain::Car {
                    position: p,
                    pose,
                    velocity: [speed * c, speed * s, 0.0],
                },
                camera: rain::Camera { eye, forward },
                settings: &settings,
                speech_busy: false,
                speech_ready: true,
                race_kind: 0,
            });
            let spent = started.elapsed().as_nanos() as u64;
            let calls = CALLS.load(Ordering::Relaxed) - calls;
            let quads = rain_system.vertices().len() / 6;
            let kind = match (out.intensity > 0.5, quads) {
                (true, 1..) => Some(0),
                (true, 0) => Some(1),
                (false, _) => (out.intensity == 0.0).then_some(2),
            };
            if let Some(kind) = kind {
                for (sum, one) in costs[kind].iter_mut().zip([1, spent, calls]) {
                    *sum += one;
                }
            }
            format!("{out:?} {:?}", rain_system.vertices()).hash(&mut digest);
            most_quads = most_quads.max(quads);
            most_drops = most_drops.max(out.drops.len());
            frames += 1;
            if frames % (fps as u64 * 20) == 0 {
                println!(
                    "pass {pass} t {t:.1} s at ({:.0}, {:.0}) {:.0} km/h: intensity {:.2} quads {quads} drops {}",
                    p[0],
                    p[1],
                    speed * 3.6,
                    out.intensity,
                    out.drops.len()
                );
            }
            t += dt;
        }
    }
    println!("done: {frames} frames, no panic; most quads {most_quads}, most drops {most_drops}");
    for (name, [count, ns, calls]) in ["rain in the open", "rain under a cover", "dry"]
        .iter()
        .zip(costs)
    {
        let each = count.max(1) as f64;
        println!(
            "{name}: {count} frames, {:.1} us and {:.0} heap calls a frame",
            ns as f64 / each / 1000.0,
            calls as f64 / each
        );
    }
    println!("digest {:016x}", digest.finish());
}
