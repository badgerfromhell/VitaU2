//! The sky.
//!
//! `SPEED2.EXE` names five skies - `SKY_NIGHT_A`, `SKY_SUNSET_A`,
//! `SKY_SUNRISE_A`, `SKY_OVERCASTA` and `SKY_MOON_A` - each with a matching
//! `_CAP`, and morphs between them through `fx\skymorph.efx`. NFSU2 is a night
//! game, so `SKY_NIGHT_A` plus `SKY_NIGHT_A_CAP` is the one that matters.
//!
//! None of those names appear anywhere in the install, because the data
//! references them by hash. The hash is EA's `bStringHash`, `h = h * 33 + c`
//! seeded `0xFFFFFFFF`, which reproduces all 186 material names in
//! `GLOBALB.BUN` exactly.
//!
//! Usage:
//!   skydomeprobe <LOC4DYNTEX.BIN>

#![allow(dead_code)]

use std::env;
use std::fs;

/// EA's `bStringHash`. Verified against all 186 named materials in
/// `GLOBALB.BUN`, where the file carries the name and the hash side by side.
pub fn bstring_hash(name: &str) -> u32 {
    let mut hash: u32 = 0xFFFF_FFFF;
    for byte in name.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(*byte as u32);
    }
    hash
}

const SKIES: [&str; 9] = [
    "SKY_NIGHT_A",
    "SKY_NIGHT_A_CAP",
    "SKY_SUNSET_A",
    "SKY_SUNRISE_A",
    "SKY_MOON_A",
    "SKY_OVERCASTA",
    "SKY_OVERCASTA_CAP",
    "SKY_OVERCASTA_ENVMAP",
    "SKY_OVERCASTA_ENVMAP_CAP",
];

fn u32_at(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("Usage: skydomeprobe <LOC4DYNTEX.BIN>")?;
    let data = fs::read(&path)?;
    println!("{path}: {} bytes", data.len());

    // The info chunk: 24-byte records of hash, absolute offset, compressed
    // size, uncompressed size, 0x100, 0.
    let info_off = 0x2AC;
    let info_len = 0x570;
    println!("\nhash                 name                        offset     packed   unpacked");
    let mut found = Vec::new();
    for i in 0..info_len / 24 {
        let rec = &data[info_off + i * 24..info_off + i * 24 + 24];
        let hash = u32_at(rec, 0);
        let Some(name) = SKIES.iter().find(|n| bstring_hash(n) == hash) else {
            continue;
        };
        let (off, packed, unpacked) = (
            u32_at(rec, 4) as usize,
            u32_at(rec, 8) as usize,
            u32_at(rec, 12) as usize,
        );
        println!("0x{hash:08X}  {name:<26}  0x{off:08X}  0x{packed:06X}  0x{unpacked:06X}");
        found.push((*name, off, packed, unpacked));
    }

    for (name, off, packed, unpacked) in found {
        println!("\n================ {name} ================");
        let block = &data[off..off + packed];
        println!("magic {:?}", String::from_utf8_lossy(&block[..4]));
        let plain = match gizmo_nfs::compression::decompress(block) {
            Ok(plain) => plain,
            Err(error) => {
                println!("decompress failed: {error}");
                continue;
            }
        };
        println!("decompressed {} bytes (expected {unpacked})", plain.len());
        let out = format!("{}/{name}.bin", env::temp_dir().display());
        fs::write(&out, &plain)?;
        println!("wrote {out}");
        // What is inside? Walk it as a chunk tree.
        let mut off = 0usize;
        let mut depth = 0;
        while off + 8 <= plain.len() && depth < 24 {
            let id = u32_at(&plain, off);
            let size = u32_at(&plain, off + 4) as usize;
            if size == 0 || off + 8 + size > plain.len() {
                println!("  0x{off:06X}  id=0x{id:08X} size=0x{size:X}  <stops>");
                break;
            }
            println!("  0x{off:06X}  id=0x{id:08X}  size=0x{size:X}");
            off += 8 + size;
            depth += 1;
        }
        let text: String = plain
            .iter()
            .take(0x400)
            .map(|&c| {
                if (32..127).contains(&c) {
                    c as char
                } else {
                    '.'
                }
            })
            .collect();
        println!("  head: {}", &text[..text.len().min(220)]);
    }
    Ok(())
}
