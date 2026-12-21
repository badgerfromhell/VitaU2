//! Is there an animation model in the dynamic-texture packs, or only pixels?
//!
//! `NFSU2_Deep_File_System_Encyclopedia.md` §37 records that
//! `TRACKS/LOC4DYNTEX.BIN` holds dynamic textures, inferred from its name,
//! its role in community sky mods and its position outside the static world
//! packs, and states plainly that **"how a frame sequence is declared, timed
//! or bound to a material is unestablished"**. `GLOBAL/DYNTEX.BIN` had not
//! been opened at all.
//!
//! Both are `0xB3300000` packs, structurally identical to `GLOBALB.BUN`'s
//! texture blocks. So the question this answers is narrow and checkable: put
//! a dynamic pack beside an ordinary one, and see whether the dynamic one
//! carries any chunk, any record field, or any name the ordinary one does
//! not. If it does not, the animation is declared somewhere else and
//! searching these files further is wasted effort.
//!
//! What it prints, per pack:
//!
//! - the chunk tree, with sizes, so an extra chunk shows up as an extra line;
//! - the `0x33310002` name table if there is one, and the count of hashes in
//!   the `0x33310001` / `0x33310003` info records if there is not;
//! - every texture's name, hash, dimensions, format and mip count;
//! - a hex dump of every non-pixel chunk under 2 KiB, which is where a frame
//!   table or a rate would have to live if it is here at all.
//!
//! Usage:
//!   dyntexprobe <pack.BIN> [pack.BIN ...]
//!
//! Suggested:
//!   dyntexprobe nfsu2/GLOBAL/DYNTEX.BIN nfsu2/TRACKS/LOC4DYNTEX.BIN \
//!               nfsu2/GLOBAL/GLOBALB.BUN

#![allow(dead_code)]

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::env;
use std::fs;

fn u32le(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Walks the chunk tree, printing id, offset and size at each depth.
fn walk(data: &[u8], base: usize, depth: usize, out: &mut Vec<(u32, usize, usize, usize)>) {
    let mut off = 0usize;
    while off + 8 <= data.len() {
        let Some(id) = u32le(data, off) else { break };
        let Some(size) = u32le(data, off + 4) else {
            break;
        };
        let size = size as usize;
        if size == 0 || off + 8 + size > data.len() {
            break;
        }
        out.push((id, base + off, size, depth));
        // A container's high nibble is 0xB; its payload is more chunks.
        if id & 0xF000_0000 == 0xB000_0000 {
            walk(
                &data[off + 8..off + 8 + size],
                base + off + 8,
                depth + 1,
                out,
            );
        }
        off += 8 + size;
    }
}

fn hex_dump(label: &str, bytes: &[u8]) {
    println!("  {label} ({} bytes)", bytes.len());
    for (row, chunk) in bytes.chunks(16).enumerate() {
        let hex = chunk
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        let ascii = chunk
            .iter()
            .map(|&b| {
                if (0x20..0x7F).contains(&b) {
                    b as char
                } else {
                    '.'
                }
            })
            .collect::<String>();
        println!("    {:04X}  {hex:<47}  {ascii}", row * 16);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = env::args().skip(1).collect::<Vec<_>>();
    if paths.is_empty() {
        eprintln!("Usage: dyntexprobe <pack.BIN> [pack.BIN ...]");
        std::process::exit(2);
    }

    for path in &paths {
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(error) => {
                println!("\n=== {path} ===\n  unreadable: {error}");
                continue;
            }
        };
        println!("\n================================================================");
        println!("=== {path}  ({} bytes)", bytes.len());
        println!("================================================================");

        let mut chunks = Vec::new();
        walk(&bytes, 0, 0, &mut chunks);

        println!("\nCHUNK TREE");
        for (id, off, size, depth) in &chunks {
            println!(
                "  {:indent$}0x{id:08X}  @0x{off:06X}  {size:>9} bytes{}",
                "",
                if id & 0xF000_0000 == 0xB000_0000 {
                    "  CONTAINER"
                } else {
                    ""
                },
                indent = depth * 2,
            );
        }

        // Every non-pixel chunk small enough to read. `0x33320002` is the
        // pixel payload in these packs and is skipped by size alone.
        println!("\nNON-PIXEL CHUNKS, IN FULL");
        let mut dumped = 0usize;
        for (id, off, size, _) in &chunks {
            if *size > 2048 || id & 0xF000_0000 == 0xB000_0000 {
                continue;
            }
            let Some(payload) = bytes.get(off + 8..off + 8 + size) else {
                continue;
            };
            hex_dump(&format!("0x{id:08X} @0x{off:06X}"), payload);
            dumped += 1;
        }
        if dumped == 0 {
            println!("  none under 2 KiB");
        }

        // And what the existing world parser makes of it, which is the
        // comparison that matters: a pack the runtime already understands
        // should come back as a plain list of textures and nothing else.
        println!("\nWHAT THE WORLD TPK PARSER SEES");
        match world_tpk::parse_world_tpk(&bytes) {
            Ok(tpk) => {
                println!("  {} texture entries", tpk.entries.len());
                for entry in tpk.entries.iter().take(40) {
                    println!(
                        "    {:08X}  {:>4}x{:<4} {:?}  chain {:>7}  top {:>7}  {}",
                        entry.hash,
                        entry.width,
                        entry.height,
                        entry.format,
                        entry.image_chain_size,
                        entry.top_mip_size,
                        if entry.name.is_empty() {
                            "<no name table>"
                        } else {
                            entry.name.as_str()
                        },
                    );
                }
                if tpk.entries.len() > 40 {
                    println!("    ... {} more", tpk.entries.len() - 40);
                }
            }
            Err(error) => println!("  parse failed: {error}"),
        }
    }
    Ok(())
}
