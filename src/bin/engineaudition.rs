//! What does the engine sound like through the player the Vita runs, on the
//! PC, before a run?
//!
//! Loads a row's accel and decel ginsus and its AEMS bank as
//! `start_engine_audio` does, drives `engine_audio::fill_mix` - the audio
//! thread's own call, one 1,024-frame buffer at a time with the rpm and
//! throttle of that moment - through a scripted drive, and writes a 48 kHz
//! mono WAV. The script is an idle, a blip, pulls through three gears with
//! the shifts the driveline makes since `e44c4d4` (the revs fall 0.2 s with
//! the clutch out, then the clutch pulls them onto the next ratio in about
//! 0.15 s), a second on the limiter, a lift from the top, a held rpm and a
//! return to idle.
//!
//! The held rpm is the part to listen to for thinness and a rev for
//! "scaling": the player under test plays the recording forward and jumps
//! whole engine cycles to follow the rpm, as the original's `0x466D30` does.
//! The limiter leg plays the bank's own limiter loop under the ducked engine
//! (`0x46F610`, `0x45D190`; items 37 and 61).
//!
//! The row defaults to the 240SX's (18), with the idle and limiter the audio
//! tests use (800 and 7,000 rpm); the runtime takes both from the car's
//! upgraded record.
//!
//! Usage:
//!   engineaudition <SOUND/ENGINE directory> <out.wav> [row] [idle] [limit]

#![allow(dead_code)]

#[path = "../accel_trans.rs"]
mod accel_trans;
#[path = "../aems.rs"]
mod aems;
#[path = "../aems_data.rs"]
mod aems_data;
#[path = "../ai_driver.rs"]
#[allow(dead_code)]
mod ai_driver;
#[path = "../ai_driver_tables.rs"]
#[allow(dead_code)]
mod ai_driver_tables;
#[path = "../ai_steering.rs"]
#[allow(dead_code)]
mod ai_steering;
#[path = "../car_audio.rs"]
mod car_audio;
#[path = "../engine_audio.rs"]
mod engine_audio;
#[path = "../gear_change.rs"]
mod gear_change;
#[path = "../native_math.rs"]
#[allow(dead_code)]
mod native_math;
#[allow(dead_code)]
#[path = "../reverb_fx.rs"]
mod reverb_fx;
#[path = "../sound_tables.rs"]
mod sound_tables;

use std::fs;
use std::path::Path;

/// Stands for the car's limiter in [`SCRIPT`].
const LIMITER: f32 = -1.0;

/// One leg of the drive: seconds, rpm at its start and end, throttle.
const SCRIPT: &[(f32, f32, f32, f32)] = &[
    (1.5, 800.0, 800.0, 0.0),
    // a blip
    (0.35, 800.0, 4500.0, 1.0),
    (0.8, 4500.0, 800.0, 0.0),
    (0.6, 800.0, 800.0, 0.0),
    // first
    (1.6, 1500.0, 6400.0, 1.0),
    // up to second: clutch out, then pulled onto the ratio
    (0.2, 6400.0, 5700.0, 1.0),
    (0.15, 5700.0, 4100.0, 1.0),
    (2.2, 4100.0, 6400.0, 1.0),
    // up to third
    (0.2, 6400.0, 5750.0, 1.0),
    (0.15, 5750.0, 4600.0, 1.0),
    (2.8, 4600.0, 6400.0, 1.0),
    // on to the limiter and held there
    (0.4, 6400.0, LIMITER, 1.0),
    (1.2, LIMITER, LIMITER, 1.0),
    // lift from the top
    (2.5, 6400.0, 2500.0, 0.0),
    // a held rpm on part throttle
    (1.5, 3000.0, 3000.0, 0.5),
    (1.5, 5000.0, 5000.0, 0.5),
    // back to idle
    (1.0, 5000.0, 800.0, 0.0),
    (1.0, 800.0, 800.0, 0.0),
];

fn at(time: f32, limit: f32) -> (f32, f32) {
    let rpm = |value: f32| if value == LIMITER { limit } else { value };
    let mut start = 0.0;
    for &(length, from, to, throttle) in SCRIPT {
        if time < start + length {
            let t = (time - start) / length;
            return (rpm(from) + (rpm(to) - rpm(from)) * t, throttle);
        }
        start += length;
    }
    let last = SCRIPT[SCRIPT.len() - 1];
    (rpm(last.2), last.3)
}

fn load(directory: &Path, name: &str) -> Result<car_audio::Ginsu, String> {
    let path = directory.join(name);
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    car_audio::decode_ginsu(&bytes).ok_or_else(|| format!("{name} did not decode"))
}

fn number<T: std::str::FromStr>(argument: Option<String>, default: T) -> Result<T, String> {
    argument.map_or(Ok(default), |text| {
        text.parse().map_err(|_| format!("not a number: {text}"))
    })
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: engineaudition <SOUND/ENGINE directory> <out.wav> [row] [idle] [limit]";
    let directory = args.next().ok_or(usage)?;
    let out_path = args.next().ok_or(usage)?;
    let row_index: usize = number(args.next(), car_audio::CAR_240SX as usize)?;
    let idle: f32 = number(args.next(), 800.0)?;
    let limit: f32 = number(args.next(), 7_000.0)?;
    let directory = Path::new(&directory);

    let row = car_audio::engine_data_at(row_index)
        .ok_or_else(|| format!("row {row_index} is not in ENGINE_DATA"))?;
    let accel = load(directory, row.ginsu_accel)?;
    let dual = car_audio::DUAL_GINSU.get(row.ginsu_decel_id as usize);
    let decel = car_audio::decel_ginsu(row)
        .map(|dual| load(directory, dual.ginsu_decel))
        .transpose()?;
    let aems = fs::read(directory.join(row.main_ram_bank))
        .ok()
        .and_then(|bytes| aems::Layer::load(row.main_ram_bank, &bytes));
    println!(
        "row {row_index}: {} {} samples at {} Hz, {} grains, rpm table {} entries",
        row.ginsu_accel,
        accel.samples.len(),
        accel.rate,
        accel.grains(),
        accel.rpm_positions.len()
    );
    if let Some(decel) = &decel {
        println!(
            "decel: {} samples at {} Hz, {} grains",
            decel.samples.len(),
            decel.rate,
            decel.grains()
        );
    }
    match &aems {
        Some(layer) => println!(
            "aems: {} {} slots, {} samples, pitch base {} rpm",
            row.main_ram_bank,
            layer.slots.iter().flatten().count(),
            layer.samples(),
            layer.bank.pitch_base_rpm
        ),
        None => println!("aems: {} did not load", row.main_ram_bank),
    }
    println!(
        "mixer {}, idle {idle:.0}, limit {limit:.0}",
        if row.use_dual_ginsu != 0 {
            "dual (0x470540)"
        } else {
            "single (0x4701A0)"
        }
    );

    let sound = engine_audio::EngineSound {
        accel,
        decel,
        aems,
        setup: aems::Setup {
            row,
            dual,
            idle,
            limit,
        },
    };
    let total: f32 = SCRIPT.iter().map(|leg| leg.0).sum();
    let rate = engine_audio::OUTPUT_RATE as f32;
    let buffers = (total * rate / engine_audio::GRAIN_FRAMES as f32).ceil() as usize;
    let mut mix = engine_audio::Mix::new(&sound);
    let mut buffer = vec![0i16; engine_audio::GRAIN_FRAMES];
    let mut pcm = Vec::with_capacity(buffers * engine_audio::GRAIN_FRAMES);
    for index in 0..buffers {
        let time = index as f32 * engine_audio::GRAIN_FRAMES as f32 / rate;
        let (rpm, throttle) = at(time, limit);
        engine_audio::fill_mix(&sound, &mut mix, rpm, throttle, &mut buffer);
        pcm.extend_from_slice(&buffer);
    }

    let peak = pcm.iter().map(|&s| i32::from(s).abs()).max().unwrap_or(0);
    let steps = pcm
        .windows(2)
        .map(|pair| (i32::from(pair[1]) - i32::from(pair[0])).abs() as f64)
        .sum::<f64>()
        / pcm.len().max(2) as f64;
    println!(
        "{:.1} s, {} samples, peak {peak}, mean step {steps:.0}",
        pcm.len() as f32 / rate,
        pcm.len()
    );

    let data_bytes = (pcm.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&(engine_audio::OUTPUT_RATE as u32).to_le_bytes());
    wav.extend_from_slice(&(engine_audio::OUTPUT_RATE as u32 * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for sample in pcm {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(&out_path, wav).map_err(|e| format!("{out_path}: {e}"))?;
    println!("wrote {out_path}");
    Ok(())
}
