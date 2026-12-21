//! What a car texture's alpha means: each texture of a car pack with its info
//! record's alpha test (`+0x55`) and blend (`+0x56`) bytes, which set the
//! original's pass (`0x5BCC30`), beside its texels' alpha. The car draws its
//! textured faces through a blending program, so a texture whose alpha is a
//! gloss mask rather than coverage (the composed skin, VINYLS.md 3.7) came
//! out see-through; this says which of a car's own textures carry partial
//! alpha at all, and what the pack says to do with it.
//!
//! A car pack keeps each texture compressed with its info record inside the
//! blob (`gizmo_nfs::texture`): the record's name hash, its `+0x24`, sits at
//! `out_size - header_from_end + 0x88`, so `+0x55` and `+0x56` are `0x31` and
//! `0x32` past it.
//!
//! Usage:
//!   cartexalpha <TEXTURES.BIN> [more packs ...] [--all | --census]
//!
//! Without `--all`, only textures with some texel under 255 are listed.
//! `--census` lists only the exceptions to the runtime's rule (a texture
//! drawn without blend or test whose alpha is under 255 somewhere: its alpha
//! is not coverage) and counts every pack's textures by test, blend and
//! whether their alpha is whole.

use std::env;
use std::fs;

/// The record's name hash, from the blob's end (`gizmo_nfs`'s `HEADER_INTO`).
const HEADER_INTO: usize = 0x64 + 0x24;

/// `+0x55` and `+0x56` of the record, from its hash at `+0x24`.
fn pass_bytes(file: &[u8], entry: &gizmo_nfs::TpkEntry) -> Option<(u8, u8)> {
    let start = entry.abs_offset as usize;
    let blob = file.get(start..start + entry.size as usize)?;
    let pool = gizmo_nfs::compression::decompress(blob).ok()?;
    let p = (entry.out_size as usize).checked_sub(entry.header_from_end as usize)? + HEADER_INTO;
    let hash = u32::from_le_bytes(pool.get(p..p + 4)?.try_into().ok()?);
    if hash != entry.hash.0 {
        return None;
    }
    Some((*pool.get(p + 0x31)?, *pool.get(p + 0x32)?))
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let all = args.iter().any(|arg| arg == "--all");
    let census = args.iter().any(|arg| arg == "--census");
    let paths: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();
    if paths.is_empty() {
        eprintln!("usage: cartexalpha <TEXTURES.BIN> [more packs ...] [--all | --census]");
        std::process::exit(2);
    }
    let mut counts = std::collections::BTreeMap::<(u8, u8, bool), usize>::new();
    for path in paths {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                println!("{path}: unreadable: {error}");
                continue;
            }
        };
        let directory = match gizmo_nfs::Tpk::directory(&bytes) {
            Ok(directory) => directory,
            Err(error) => {
                println!("{path}: no directory: {error}");
                continue;
            }
        };
        if !census {
            println!("{path}: {} textures", directory.len());
            println!("  hash      test blend   size       a=0   0<a<255    a=255  min max  name");
        }
        let mut partial = 0usize;
        for entry in &directory {
            let Ok(texture) = gizmo_nfs::Tpk::decode_one(&bytes, entry) else {
                println!("  {:08X}  undecodable", entry.hash.0);
                continue;
            };
            let (test, blend) = pass_bytes(&bytes, entry).unwrap_or((255, 255));
            let (mut zero, mut mid, mut full) = (0usize, 0usize, 0usize);
            let (mut low, mut high) = (255u8, 0u8);
            for pixel in texture.rgba.chunks_exact(4) {
                let a = pixel[3];
                low = low.min(a);
                high = high.max(a);
                match a {
                    0 => zero += 1,
                    255 => full += 1,
                    _ => mid += 1,
                }
            }
            if zero + mid > 0 {
                partial += 1;
            }
            *counts.entry((test, blend, zero + mid > 0)).or_default() += 1;
            let exception = blend == 0 && test != 1 && zero + mid > 0;
            if census {
                if exception {
                    println!(
                        "  exception {path} {:08X} test {test} blend {blend} min {low} {}",
                        entry.hash.0, texture.name
                    );
                }
                continue;
            }
            if all || zero + mid > 0 {
                println!(
                    "  {:08X}  {:>3}  {:>3}  {:>4}x{:<4}  {:>7}  {:>7}  {:>7}  {:>3} {:>3}  {}",
                    entry.hash.0,
                    test,
                    blend,
                    texture.width,
                    texture.height,
                    zero,
                    mid,
                    full,
                    low,
                    high,
                    texture.name,
                );
            }
        }
        if !census {
            println!("  {partial} of {} carry alpha under 255", directory.len());
        }
    }
    if census {
        println!("test blend partial-alpha  textures");
        for ((test, blend, partial), count) in counts {
            println!("{test:>4} {blend:>5} {partial:>13}  {count:>8}");
        }
    }
}
