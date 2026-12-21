#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let path = args
        .next()
        .ok_or("Usage: localtexdecodecheck <section.bin> <hash-hex>")?;

    let hash_text = args.next().ok_or("missing texture hash")?;

    let hash = u32::from_str_radix(hash_text.trim_start_matches("0x"), 16)?;

    let bytes = fs::read(&path)?;

    let tpk = world_tpk::parse_world_tpk(&bytes)?;

    let entry = tpk
        .entry(hash)
        .ok_or_else(|| format!("texture {:08X} not found", hash))?;

    println!("NFSU2 LOCAL TEXTURE DECODE CHECK");

    println!("===============================");

    println!();

    println!("Entries : {}", tpk.entries.len());

    println!("Hash    : {:08X}", entry.hash);

    println!("Name    : {}", entry.name);

    println!("Format  : {}", entry.format.name());

    println!("Size    : {}x{}", entry.width, entry.height);

    let decoded = world_texture_decode::decode_world_texture(&bytes, &tpk, entry)?;

    println!("RGBA    : {} bytes", decoded.rgba.len());

    let expected = entry.width as usize * entry.height as usize * 4;

    println!("Expected: {} bytes", expected);

    println!("DECODE CHECK: {}", decoded.rgba.len() == expected);

    Ok(())
}
