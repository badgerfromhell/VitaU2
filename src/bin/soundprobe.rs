//! What is in the engine-audio files, before anything tries to play them.
//!
//! The encyclopedia documents the sound *architecture* at confidence A
//! (sections 39 to 43): a chain from `CarTypeID` through `CarDataMapping` to
//! an `EngineData` record naming banks and Ginsu sets, with the tables as
//! named symbols in `SPEED2.EXE`. What it does not have is the **file**
//! format of either container, so nothing can be played yet.
//!
//! This reads the two containers and reports their structure, so the decode
//! is driven by what the bytes say rather than by the names.
//!
//! What is already established here, by measuring all 84 shipped `.gin`:
//!
//! - magic `Gnsu20\0\0`, so "Ginsu 2.0";
//! - `+8` and `+12` are **f32 engine RPM bounds**. Across the roster the low
//!   runs 1099.9 to 5320.3 and the high 4782.7 to 9229.1, the low is below
//!   the high in every file without exception, and the values are right for
//!   the cars that carry them: `GIN_Acura_ITR` tops out at 8638 and
//!   `GIN_Bronco_Comp` at 5672. `GIN_240SX_Decel` reads 1120.7 to 7012.4
//!   against the 7000 rpm limiter `drivelineprobe` reads from GlobalB, which
//!   is the cross-check that this reading is right;
//! - `+16` is **50** in every one of the 84 files, so it is a constant of the
//!   format rather than a per-car value;
//! - `+20` is a count, 18 to 229, and it tracks file size.
//!
//! Past `+24` the shape follows from the numbers rather than from names:
//!
//! - `+24` is a **total sample count**. `GIN_240SX_Decel` reads 84,472.
//! - `+28` is the **sample rate**, 24,000 Hz. 84,472 / 24,000 is 3.52 s,
//!   which is the right length for an engine decel capture.
//! - `+32` begins a table that counts **samples remaining**, descending and
//!   terminating at exactly **0**: 52 entries for the 240SX, 81,520 down to
//!   zero. Its deltas are therefore grain lengths, 4,495 then 3,239 then
//!   2,470 and settling near 2,000. The first delta out of `+24` is
//!   84,472 - 81,520 = 2,952, so the table is the remainder after each grain
//!   and not an offset table.
//!
//! That leaves the audio at roughly `32 + 4 * grains`, about 50,560 bytes
//! for 84,472 samples, which is **0.6 bytes per sample**. Sixteen-bit PCM
//! would need two. Four-bit ADPCM needs a half, and EA's own XA ADPCM is
//! the codec this era of their engine ships, so that is the first thing to
//! try. It is a hypothesis, not a finding: nothing here has decoded a sample.
//!
//! `+16` is 50 in every file and `+20` is a count in the 18 to 229 range
//! that is **not** the grain count (the 240SX reads 100 against 52 grains),
//! so both are still unnamed.
//!
//! `.abk` is an EA audio bank, magic `ABKC`, and is dumped raw for now.
//!
//! Usage:
//!   soundprobe <file.gin|file.abk> [file ...]
//!   soundprobe --census <SOUND/ENGINE dir>
//!
//! `--census` reads every `.gin` in a directory and prints one line each,
//! which is how the RPM claim above was established and how it stays checked.

use std::env;
use std::fs;
use std::path::Path;

fn u32le(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn f32le(b: &[u8], off: usize) -> Option<f32> {
    Some(f32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

struct Ginsu {
    rpm_low: f32,
    rpm_high: f32,
    constant_50: u32,
    count: u32,
    total_at_24: u32,
    audio_at_28: u32,
}

fn read_ginsu(bytes: &[u8]) -> Option<Ginsu> {
    if bytes.get(..6)? != b"Gnsu20" {
        return None;
    }
    Some(Ginsu {
        rpm_low: f32le(bytes, 8)?,
        rpm_high: f32le(bytes, 12)?,
        constant_50: u32le(bytes, 16)?,
        count: u32le(bytes, 20)?,
        total_at_24: u32le(bytes, 24)?,
        audio_at_28: u32le(bytes, 28)?,
    })
}

fn census(dir: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut files = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gin")))
        .collect::<Vec<_>>();
    files.sort();

    println!(
        "{:<38} {:>8} {:>8} {:>5} {:>5} {:>10} {:>9} {:>9}",
        "file", "rpm_lo", "rpm_hi", "c50", "count", "at+24", "audio@28", "bytes",
    );
    let mut bad = 0usize;
    let mut low_hi_ok = 0usize;
    let mut const_ok = 0usize;
    let mut total = 0usize;
    for path in &files {
        let bytes = fs::read(path)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(g) = read_ginsu(&bytes) else {
            println!(
                "{name:<38}  BAD MAGIC {:02X?}",
                &bytes[..8.min(bytes.len())]
            );
            bad += 1;
            continue;
        };
        total += 1;
        if g.rpm_low < g.rpm_high {
            low_hi_ok += 1;
        }
        if g.constant_50 == 50 {
            const_ok += 1;
        }
        println!(
            "{name:<38} {:>8.1} {:>8.1} {:>5} {:>5} {:>10} {:>9} {:>9}",
            g.rpm_low,
            g.rpm_high,
            g.constant_50,
            g.count,
            g.total_at_24,
            g.audio_at_28,
            bytes.len(),
        );
    }
    println!(
        "\n{total} ginsu files, {bad} with a bad magic.\n  \
         low < high in {low_hi_ok} of {total}\n  \
         +16 == 50 in {const_ok} of {total}",
    );
    Ok(())
}

fn dump_one(path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = fs::read(path)?;
    println!("\n================================================================");
    println!("=== {path}  ({} bytes)", bytes.len());
    println!("================================================================");

    if bytes.starts_with(b"ABKC") {
        println!("EA audio bank, magic ABKC. Header, first 0x60:");
        for (row, chunk) in bytes[..0x60.min(bytes.len())].chunks(16).enumerate() {
            println!(
                "  {:04X}  {}",
                row * 16,
                chunk
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        println!("  as u32: {:?}", {
            (0..0x18)
                .filter_map(|i| u32le(&bytes, i * 4))
                .collect::<Vec<_>>()
        });
        // Any four-byte ASCII tags in the file, which is how EA banks name
        // their sub-blocks.
        let mut tags = std::collections::BTreeMap::<String, usize>::new();
        for window in bytes.windows(4) {
            if window.iter().all(|&b| b.is_ascii_uppercase()) {
                *tags
                    .entry(String::from_utf8_lossy(window).to_string())
                    .or_default() += 1;
            }
        }
        let mut tags = tags.into_iter().collect::<Vec<_>>();
        tags.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        println!("  uppercase 4-byte tags, most common first:");
        for (tag, n) in tags.iter().take(12) {
            println!("    {tag}  x{n}");
        }
        return Ok(());
    }

    let Some(g) = read_ginsu(&bytes) else {
        println!(
            "not a Ginsu or an ABK; first 16 bytes {:02X?}",
            &bytes[..16]
        );
        return Ok(());
    };

    println!("Ginsu 2.0");
    println!("  +8   rpm low    {:.1}", g.rpm_low);
    println!("  +12  rpm high   {:.1}", g.rpm_high);
    println!(
        "  +16  constant   {} (50 in all 84 shipped files)",
        g.constant_50
    );
    println!("  +20  count      {}", g.count);
    println!("  +24  samples    {}", g.total_at_24);
    println!(
        "  +28  rate       {} Hz  ({:.2} s of audio)",
        g.audio_at_28,
        g.total_at_24 as f32 / g.audio_at_28.max(1) as f32,
    );

    // The grain table is bounded by reaching zero, not by `+20`: the 240SX
    // reads a count of 100 against 52 grains.
    let mut a = Vec::new();
    let mut off = 32usize;
    while let Some(v) = u32le(&bytes, off) {
        a.push(v);
        off += 4;
        if v == 0 || a.len() > 4096 {
            break;
        }
    }
    println!(
        "
  grain table at +32: {} entries, terminating at {}",
        a.len(),
        if a.last() == Some(&0) {
            "0"
        } else {
            "NOT ZERO"
        },
    );
    for row in a.chunks(8).take(4) {
        println!(
            "    {}",
            row.iter()
                .map(|v| format!("{v:>9}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    if a.len() > 32 {
        println!("    ... {} more", a.len() - 32);
    }
    if a.len() > 2 {
        let grains = a
            .windows(2)
            .map(|w| w[0] as i64 - w[1] as i64)
            .collect::<Vec<_>>();
        println!(
            "    grain lengths: first {} last {}, min {} max {}",
            grains.first().copied().unwrap_or(0),
            grains.last().copied().unwrap_or(0),
            grains.iter().min().copied().unwrap_or(0),
            grains.iter().max().copied().unwrap_or(0),
        );
        println!(
            "    the total minus the first entry is {} - {} = {}, the first grain",
            g.total_at_24,
            a[0],
            g.total_at_24 as i64 - a[0] as i64,
        );
    }

    let audio_off = 32 + 4 * a.len();
    let audio_bytes = bytes.len().saturating_sub(audio_off);
    println!(
        "
  audio would begin at +{audio_off}: {audio_bytes} bytes"
    );
    println!(
        "    {:.2} bytes per sample against {} samples",
        audio_bytes as f32 / g.total_at_24.max(1) as f32,
        g.total_at_24,
    );
    println!("    16-bit PCM would need 2.00, 4-bit ADPCM 0.50");
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() {
        eprintln!("Usage: soundprobe <file.gin|file.abk> [file ...]");
        eprintln!("       soundprobe --census <SOUND/ENGINE dir>");
        std::process::exit(2);
    }
    if args[0] == "--census" {
        let dir = args
            .get(1)
            .map(String::as_str)
            .ok_or("--census needs a directory")?;
        return census(dir);
    }
    for path in &args {
        if Path::new(path).is_file() {
            dump_one(path)?;
        } else {
            println!("\n=== {path} ===\n  not a file");
        }
    }
    Ok(())
}
