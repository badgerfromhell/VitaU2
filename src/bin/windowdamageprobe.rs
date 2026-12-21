//! What the glass's damage ladder holds (item 192, N74): `0x615280`
//! replaces a window's texture `WINDOW` with `WINDOW_DAMAGE0`, `1` or `2`
//! by its tier. This prints each texture's size, pack bytes, mean RGBA and
//! alpha spread, and how far its texels stand from `WINDOW`'s, so the draw
//! can be chosen from the data; with an output folder it writes each as a
//! TGA.
//!
//! Usage:
//!   windowdamageprobe <GlobalB.lzc> [out-dir]

#[allow(dead_code)]
#[path = "../car_materials.rs"]
mod car_materials;
#[allow(dead_code)]
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[allow(dead_code)]
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::env;
use std::fs;
use std::io::Write;

const NAMES: [&str; 5] = [
    "WINDOW",
    "WINDOW_DAMAGE0",
    "WINDOW_DAMAGE1",
    "WINDOW_DAMAGE2",
    "REAR_DEFROSTER",
];

fn u32le(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn write_tga(path: &str, width: u16, height: u16, rgba: &[u8]) {
    let mut out = fs::File::create(path).expect("tga");
    let mut header = [0u8; 18];
    header[2] = 2;
    header[12..14].copy_from_slice(&width.to_le_bytes());
    header[14..16].copy_from_slice(&height.to_le_bytes());
    header[16] = 32;
    header[17] = 0x28;
    out.write_all(&header).expect("tga");
    for px in rgba.chunks_exact(4) {
        out.write_all(&[px[2], px[1], px[0], px[3]]).expect("tga");
    }
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() {
        eprintln!("Usage: windowdamageprobe <GlobalB.lzc> [out-dir]");
        std::process::exit(1);
    }
    let raw = fs::read(&args[0]).expect("GlobalB");
    let bundle = gizmo_nfs::compression::decompress(&raw).expect("GlobalB decompress");
    let mut packs = Vec::new();
    let mut at = 0;
    while at + 8 <= bundle.len() {
        let id = u32le(&bundle, at).unwrap_or(0);
        let size = u32le(&bundle, at + 4).unwrap_or(0) as usize;
        if at + 8 + size > bundle.len() {
            break;
        }
        if id == 0xB330_0000 {
            packs.push(bundle[at..at + 8 + size].to_vec());
        }
        at += 8 + size;
    }
    let packs = packs
        .into_iter()
        .filter_map(|bytes| {
            world_tpk::parse_world_tpk(&bytes)
                .ok()
                .map(|tpk| (bytes, tpk))
        })
        .collect::<Vec<_>>();
    let mut window: Option<Vec<u8>> = None;
    for name in NAMES {
        let hash = car_materials::bstring_hash(name);
        let Some((bytes, tpk, entry)) = packs
            .iter()
            .find_map(|(bytes, tpk)| tpk.entry(hash).map(|entry| (bytes, tpk, entry)))
        else {
            println!("{name} {hash:#010X}: not in a GLOBALB pack");
            continue;
        };
        let texture = match world_texture_decode::decode_world_texture(bytes, tpk, entry) {
            Ok(texture) => texture,
            Err(error) => {
                println!("{name}: decode failed: {error}");
                continue;
            }
        };
        let rgba = texture.rgba_for_upload().expect("rgba").into_owned();
        let pixels = (rgba.len() / 4).max(1);
        let mut sum = [0u64; 4];
        let mut alpha_bands = [0usize; 5];
        for pixel in rgba.chunks_exact(4) {
            for k in 0..4 {
                sum[k] += u64::from(pixel[k]);
            }
            alpha_bands[match pixel[3] {
                0 => 0,
                1..=63 => 1,
                64..=191 => 2,
                192..=254 => 3,
                _ => 4,
            }] += 1;
        }
        let mean = sum.map(|value| value / pixels as u64);
        println!(
            "{name} {hash:#010X}: {}x{} {:?} blend {} alpha_test {} mean RGBA {:?}",
            texture.width, texture.height, texture.format, texture.blend, texture.alpha_test, mean
        );
        println!(
            "  alpha 0: {}  1-63: {}  64-191: {}  192-254: {}  255: {}",
            alpha_bands[0], alpha_bands[1], alpha_bands[2], alpha_bands[3], alpha_bands[4]
        );
        if let Some(base) = window.as_ref().filter(|base| base.len() == rgba.len()) {
            let mut differ = 0usize;
            let mut brighter = 0usize;
            for (a, b) in rgba.chunks_exact(4).zip(base.chunks_exact(4)) {
                let delta = (0..4)
                    .map(|k| (i32::from(a[k]) - i32::from(b[k])).abs())
                    .max()
                    .unwrap_or(0);
                if delta > 8 {
                    differ += 1;
                }
                if i32::from(a[0]) + i32::from(a[1]) + i32::from(a[2])
                    > i32::from(b[0]) + i32::from(b[1]) + i32::from(b[2]) + 24
                {
                    brighter += 1;
                }
            }
            println!(
                "  against WINDOW: {differ} of {pixels} texels differ by more than 8, {brighter} brighter"
            );
        }
        if name == "WINDOW" {
            window = Some(rgba.clone());
        }
        if let Some(dir) = args.get(1) {
            write_tga(
                &format!("{dir}/{name}.tga"),
                texture.width,
                texture.height,
                &rgba,
            );
        }
    }
}
