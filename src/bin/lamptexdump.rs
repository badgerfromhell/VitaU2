//! Dump a car pack's textures as raw RGBA so the lamp art can be looked at.
//!
//! The lamp clusters bind their textures by the hash of a *name* rather than
//! by anything the geometry carries, and the name decides which of the two
//! belongs to which material run. Reading the pixels is the only way to check
//! that a run pointed at `_OFF` really is looking at the housing art and one
//! pointed at `_GLASS_OFF` really is looking at the lens.
//!
//! Writes `<out>/<name>.rgba`, sixteen bytes of `RGBA<w><h><stride>` header
//! and then `w * h * 4` bytes.
//!
//! Usage:
//!   lamptexdump <CAR dir> <out dir> [name-substring ...]

#![allow(dead_code)]

#[path = "../car_materials.rs"]
mod car_materials;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: lamptexdump <CAR dir> <out dir> [name-substring ...]";
    let car_dir = args.next().ok_or(usage)?;
    let out_dir = args.next().ok_or(usage)?;
    let wanted = args.map(|a| a.to_ascii_uppercase()).collect::<Vec<_>>();

    let pack = fs::read(format!("{car_dir}/TEXTURES.BIN"))?;
    let directory = gizmo_nfs::Tpk::directory(&pack)
        .map_err(|error| format!("TPK directory failed: {error}"))?;
    fs::create_dir_all(&out_dir)?;

    println!("{} textures in the pack", directory.len());
    for entry in &directory {
        let Ok(texture) = gizmo_nfs::Tpk::decode_one(&pack, entry) else {
            continue;
        };
        let upper = texture.name.to_ascii_uppercase();
        if !wanted.is_empty() && !wanted.iter().any(|want| upper.contains(want.as_str())) {
            continue;
        }
        let mut blob = Vec::with_capacity(16 + texture.rgba.len());
        blob.extend_from_slice(b"RGBA");
        blob.extend_from_slice(&texture.width.to_le_bytes());
        blob.extend_from_slice(&texture.height.to_le_bytes());
        blob.extend_from_slice(&(texture.width * 4).to_le_bytes());
        blob.extend_from_slice(&texture.rgba);
        // The hash goes in the filename because the names do not survive as
        // keys: pack names are truncated, so `..._BRAKELIGHT_OFF` and
        // `..._BRAKELIGHT_GLASS_OFF` both arrive as `240SX_KIT00_BRAKELIGHT_`
        // and the second dump silently overwrote the first.
        let path = format!(
            "{out_dir}/{:08X}_{}.rgba",
            texture.hash.0,
            texture.name.replace('/', "_"),
        );
        fs::write(&path, &blob)?;
        println!(
            "  {:08X}  {:<24} {}x{}  -> {}",
            texture.hash.0, texture.name, texture.width, texture.height, path
        );
    }
    Ok(())
}
