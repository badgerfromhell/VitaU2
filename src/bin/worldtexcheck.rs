#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

use std::env;
use std::fs;
use std::io::Write;
use std::path::Path;

const TARGET: u32 = 0xF91D258C;

fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash = 0xCBF29CE484222325u64;

    for &b in data {
        hash ^= b as u64;

        hash = hash.wrapping_mul(0x100000001B3);
    }

    hash
}

fn write_tga(path: &Path, width: u16, height: u16, rgba: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;

    let mut header = [0u8; 18];

    header[2] = 2;

    header[12..14].copy_from_slice(&width.to_le_bytes());

    header[14..16].copy_from_slice(&height.to_le_bytes());

    header[16] = 32;

    // Top-left origin,
    // 8 attribute bits.
    header[17] = 0x28;

    file.write_all(&header)?;

    for px in rgba.chunks_exact(4) {
        file.write_all(&[px[2], px[1], px[0], px[3]])?;
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let source = args.next().ok_or(
        "Usage: worldtexcheck \
             <Y0-stream.bin> \
             <output.tga>",
    )?;

    let output = args.next().ok_or("missing output.tga")?;

    let bytes = fs::read(&source)?;

    let tpk = world_tpk::parse_world_tpk(&bytes)?;

    let entry = tpk.entry(TARGET).ok_or("ARC_SIDEWALK_E missing")?;

    let tex = world_texture_decode::decode_world_texture(&bytes, &tpk, entry)?;

    println!("NFSU2 WORLD TEXTURE DECODE");
    println!("==========================");

    println!("Hash   : {:08X}", tex.hash);

    println!("Name   : {}", tex.name);

    println!("Size   : {}x{}", tex.width, tex.height);

    println!("Format : {}", tex.format.name());

    println!("RGBA   : {} bytes", tex.rgba.len());

    println!("FNV1a64: {:016X}", fnv1a64(&tex.rgba));

    write_tga(Path::new(&output), tex.width, tex.height, &tex.rgba)?;

    println!("Wrote  : {}", output);

    Ok(())
}
