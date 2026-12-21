//! Does a `.gin` decode to an engine, and can a person hear it before the
//! Vita does?
//!
//! v49 shipped a Ginsu decoder that had never produced a sound anyone had
//! judged, and the reason it stayed unjudged was that there was no way to
//! listen to it off the device. This closes that: it decodes on the PC,
//! reports the numbers that separate a decode from noise, and writes a WAV.
//!
//! The checks, in order of how much they prove:
//!
//! 1. **The frame count matches the file size to the byte.** EA-XAS v0 is
//!    `0x13` bytes per 32 samples, so `904 + ceil(samples / 32) * 0x13` has
//!    to be the file length. It is, for all 84 shipped ginsus. A format
//!    guess that is wrong does not land on the file size 84 times.
//! 2. **Every grain's own length gives an engine speed**, and the first and
//!    last have to agree with the `rpm_low` and `rpm_high` in the header,
//!    which were read by a different route entirely.
//! 3. **The waveform is smooth.** Successive samples of a decoded engine
//!    differ by a small fraction of full scale; a wrong ADPCM predictor
//!    diverges and clips, and a wrong framing is white noise, where the
//!    mean step is around half of full scale.
//! 4. **Then listen to the WAV.** Nothing above distinguishes a plausible
//!    decode from the right one.
//!
//! Usage:
//!   ginsuaudit <SOUND/ENGINE directory> [out.wav]
//!   ginsuaudit <file.gin> [out.wav]

use std::fs;
use std::path::{Path, PathBuf};

#[path = "../car_audio.rs"]
mod car_audio;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(target) = args.next() else {
        eprintln!("usage: ginsuaudit <SOUND/ENGINE or file.gin> [out.wav]");
        std::process::exit(2);
    };
    let wav = args.next();
    let target = PathBuf::from(target);

    let files = if target.is_dir() {
        let mut found = fs::read_dir(&target)
            .unwrap_or_else(|e| panic!("{}: {e}", target.display()))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .map(|e| e.eq_ignore_ascii_case("gin"))
                    .unwrap_or(false)
            })
            .collect::<Vec<_>>();
        found.sort();
        found
    } else {
        vec![target.clone()]
    };

    println!(
        "{:<28} {:>8} {:>8} {:>7} {:>6} {:>13} {:>13} {:>7} {:>6}",
        "file", "bytes", "samples", "rate", "grains", "header rpm", "grain rpm", "step%", "peak%"
    );

    let (mut ok, mut bad) = (0usize, 0usize);
    for path in &files {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                println!("{:<28} unreadable: {error}", name(path));
                bad += 1;
                continue;
            }
        };
        let Some(ginsu) = car_audio::decode_ginsu(&bytes) else {
            println!("{:<28} did not parse ({} bytes)", name(path), bytes.len());
            bad += 1;
            continue;
        };

        let grains = ginsu.grains();
        let (first, last) = (
            ginsu.grain_rpm(0),
            ginsu.grain_rpm(grains.saturating_sub(1)),
        );
        let (step, peak) = smoothness(&ginsu.samples);

        // The grain rpm is derived from grain length and the header rpm from
        // two floats twenty bytes away; agreeing within a few per cent is
        // what says the grain table was read as what it is. Decel ginsus run
        // the sweep backwards, so compare the span rather than the ends.
        let (low, high) = (first.min(last), first.max(last));
        let ends_agree = relative(low, ginsu.rpm_low) < 0.1 && relative(high, ginsu.rpm_high) < 0.1;
        // A recorded sweep wobbles: a grain here and there comes out a sample
        // or two long, which is the engine and not the decode. Five per cent
        // of the local speed allows that and still fails a table read as the
        // wrong thing.
        let up = ginsu.ascending();
        let monotone = (1..grains).all(|i| {
            let (a, b) = (ginsu.grain_rpm(i - 1), ginsu.grain_rpm(i));
            let slack = a.abs() * 0.05;
            if up {
                b >= a - slack
            } else {
                b <= a + slack
            }
        });
        // White noise sits near 33%. The shipped ginsus run 1% to 12%, the top
        // of that being the engines that rev past 8,000, so 20% keeps the
        // separation without calling a real recording suspect.
        let smooth = step < 0.20;

        println!(
            "{:<28} {:>8} {:>8} {:>7} {:>6} {:>6.0}..{:<5.0} {:>6.0}..{:<5.0} {:>6.2} {:>5.1} {}{}{}",
            name(path),
            bytes.len(),
            ginsu.samples.len(),
            ginsu.rate,
            grains,
            ginsu.rpm_low,
            ginsu.rpm_high,
            first,
            last,
            step * 100.0,
            peak * 100.0,
            if ends_agree { "" } else { " RPM-MISMATCH" },
            if monotone { "" } else { " NOT-MONOTONE" },
            if smooth { "" } else { " ROUGH" },
        );
        if ends_agree && monotone && smooth {
            ok += 1;
        } else {
            bad += 1;
        }

        if let Some(out) = &wav {
            if files.len() == 1 {
                write_wav(Path::new(out), &ginsu.samples, ginsu.rate);
                println!(
                    "\nwrote {} - {} samples, {:.2} s at {} Hz",
                    out,
                    ginsu.samples.len(),
                    ginsu.samples.len() as f32 / ginsu.rate as f32,
                    ginsu.rate
                );
            }
        }
    }

    println!("\n{ok} clean, {bad} suspect, of {} files", files.len());
    if bad > 0 {
        std::process::exit(1);
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn relative(a: f32, b: f32) -> f32 {
    if b.abs() < 1.0 {
        return 1.0;
    }
    (a - b).abs() / b.abs()
}

/// Mean absolute step between samples and the peak level, both as a fraction
/// of full scale.
///
/// White noise from a wrong framing lands near 0.33 for the step; a decoded
/// engine is an order of magnitude below that, because ADPCM output is a
/// filtered waveform whatever it is a recording of.
fn smoothness(samples: &[i16]) -> (f32, f32) {
    if samples.len() < 2 {
        return (0.0, 0.0);
    }
    let mut total = 0f64;
    let mut peak = 0i32;
    for pair in samples.windows(2) {
        total += (i32::from(pair[1]) - i32::from(pair[0])).unsigned_abs() as f64;
        peak = peak.max(i32::from(pair[0]).abs());
    }
    peak = peak.max(i32::from(samples[samples.len() - 1]).abs());
    (
        (total / (samples.len() - 1) as f64 / 32768.0) as f32,
        peak as f32 / 32768.0,
    )
}

fn write_wav(path: &Path, samples: &[i16], rate: u32) {
    let data = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data as u32).to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, out).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}
