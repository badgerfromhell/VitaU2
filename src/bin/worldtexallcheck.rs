#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

use std::env;
use std::fs;

const E26_TEXTURES: [u32; 16] = [
    0xF91D258C, 0xD1C901EF, 0xD1C98E50, 0x7AA659FF, 0x1ADA178B, 0xD43E8733, 0x14F90AE0, 0x05DBF74D,
    0xF73D059A, 0x24A80D32, 0x05DBF751, 0x05DBF74F, 0x5671B2B3, 0x76DAF5A9, 0x026FB3B1, 0x56122898,
];

fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash = 0xCBF29CE484222325u64;

    for &b in data {
        hash ^= b as u64;

        hash = hash.wrapping_mul(0x100000001B3);
    }

    hash
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("Usage: worldtexallcheck <Y0-stream.bin>")?;

    let bytes = fs::read(&path)?;

    let tpk = world_tpk::parse_world_tpk(&bytes)?;

    println!("NFSU2 E26 WORLD TEXTURE DECODE CHECK");

    println!("====================================");

    println!("Y0 entries : {}", tpk.entries.len());

    let mut all_p8 = 0usize;
    let mut all_dxt1 = 0usize;
    let mut all_dxt3 = 0usize;
    let mut all_dxt5 = 0usize;
    let mut all_unknown = 0usize;
    for entry in &tpk.entries {
        match entry.format {
            world_tpk::WorldTexFormat::P8 => all_p8 += 1,
            world_tpk::WorldTexFormat::Dxt1 => all_dxt1 += 1,
            world_tpk::WorldTexFormat::Dxt3 => all_dxt3 += 1,
            world_tpk::WorldTexFormat::Dxt5 => all_dxt5 += 1,
            world_tpk::WorldTexFormat::Unknown(_) => all_unknown += 1,
        }
    }
    println!(
        "Y0 formats : P8 {all_p8} DXT1 {all_dxt1} DXT3 {all_dxt3} DXT5 {all_dxt5} unknown {all_unknown}"
    );

    println!();

    let mut decoded = 0usize;
    let mut total_rgba = 0usize;

    let mut p8 = 0usize;
    let mut dxt1 = 0usize;
    let mut dxt3 = 0usize;

    for hash in E26_TEXTURES {
        let entry = tpk
            .entry(hash)
            .ok_or_else(|| format!("{hash:08X} missing from Y0"))?;

        let tex = world_texture_decode::decode_world_texture(&bytes, &tpk, entry)?;

        match tex.format {
            world_tpk::WorldTexFormat::P8 => {
                p8 += 1;
            }

            world_tpk::WorldTexFormat::Dxt1 => {
                dxt1 += 1;
            }

            world_tpk::WorldTexFormat::Dxt3 => {
                dxt3 += 1;
            }

            _ => {}
        }

        let fingerprint = fnv1a64(&tex.rgba);

        println!(
            "{:08X}  {:4}x{:<4}  {:5}  \
             RGBA={:7}  FNV={:016X}  {}",
            tex.hash,
            tex.width,
            tex.height,
            tex.format.name(),
            tex.rgba.len(),
            fingerprint,
            tex.name,
        );

        decoded += 1;
        total_rgba += tex.rgba.len();
    }

    println!();

    println!("Decoded      : {decoded}/{}", E26_TEXTURES.len());

    println!("P8           : {p8}");

    println!("DXT1         : {dxt1}");

    println!("DXT3         : {dxt3}");

    println!("Total RGBA   : {total_rgba} bytes");

    println!("Expected RGBA: 3932160 bytes");

    println!("Size check   : {}", total_rgba == 3_932_160);

    Ok(())
}
