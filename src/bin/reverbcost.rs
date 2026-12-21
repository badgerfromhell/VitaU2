//! What the reverb costs a block: each of the twelve presets' programs
//! (`reverb_fx`, research note N24) built at the engine port's 48 kHz for two
//! channels and run on a 1,024-frame block of noise, the bus awake, with
//! the time a block and the bytes its rings hold. The Vita's figure is an
//! estimate from these, not a measurement.
//!
//! Usage: `reverbcost [BLOCKS]` (2,000 by default); run from the
//! repository root, reading `nfsu2/SOUND/FXEDIT`.

#![allow(dead_code)]

#[path = "../reverb_fx.rs"]
mod reverb_fx;

use std::time::Instant;

const NAMES: [&str; 12] = [
    "Car_Show_Sml",
    "Car_Show_Bass",
    "Car_Show_Bass2",
    "Garage",
    "Garage_Sml",
    "Simple_Tunnel",
    "Simple_Tunnel_Sml",
    "Hills_Close",
    "Hills",
    "City_Open",
    "City_Dense",
    "Alley",
];
const FRAMES: usize = 1_024;

fn main() {
    let blocks: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(2_000);
    let root = ["nfsu2", "../nfsu2"]
        .into_iter()
        .find(|r| std::path::Path::new(&format!("{r}/SOUND/FXEDIT")).is_dir())
        .expect("nfsu2/SOUND/FXEDIT");
    let mut seed = 0x1D87_2B41u32;
    let noise: Vec<f32> = (0..FRAMES)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 16) as i32 - 32_768) as f32 * 0.25
        })
        .collect();
    let mut worst = 0.0f64;
    for name in NAMES {
        let bytes = std::fs::read(format!("{root}/SOUND/FXEDIT/{name}.fx")).unwrap();
        let file = reverb_fx::FxFile::parse(&bytes).unwrap();
        let graph = reverb_fx::Graph::new(&file, 48_000, 2).unwrap();
        let nodes = graph.nodes.len();
        let program = graph.program;
        let mut bus = reverb_fx::Bus::new(FRAMES);
        bus.install(Box::new(graph));
        let (mut left, mut right) = (vec![0.0f32; FRAMES], vec![0.0f32; FRAMES]);
        let started = Instant::now();
        for _ in 0..blocks {
            bus.send(&noise, 0.5);
            bus.process(FRAMES, &mut [&mut left, &mut right]);
        }
        let per_block = started.elapsed().as_secs_f64() * 1e6 / blocks as f64;
        worst = worst.max(per_block);
        let held = bus.graph.as_ref().map_or(0, |g| g.bytes());
        println!(
            "{name:<18} program {program} nodes {nodes:>2} {per_block:>7.1} us a block ({:.2}% of its 21.3 ms), {} KiB",
            per_block / 213.33,
            held / 1024,
        );
        std::hint::black_box((&left, &right));
    }
    println!("worst {worst:.1} us a 1,024-frame block on this host");
}
