//! Is the World Map's own map (`Track4000_map`, the picture
//! `UI_InGame_WorldMap.fng` shows) the minimap's (`TRACKS/TRACKMAP4000.BIN`),
//! so that one calibration (`0x34201`, `minimap::Calibration`) places a
//! marker on both? Decodes both, compares their brightness texel by texel at
//! the same place and at small shifts, and writes them side by side.
//!
//! Usage: worldmapprobe <game-root> [side-by-side.png]

#[allow(dead_code)]
#[path = "../car_materials.rs"]
mod car_materials;
#[allow(dead_code)]
#[path = "../cash_hud.rs"]
mod cash_hud;
#[allow(dead_code)]
#[path = "../crc32.rs"]
mod crc32;
#[path = "../fe_touch.rs"]
#[allow(dead_code)]
mod fe_touch;
#[allow(dead_code)]
#[path = "../feng.rs"]
mod feng;
#[allow(dead_code)]
#[path = "../g_meter.rs"]
mod g_meter;
#[allow(dead_code)]
#[path = "../help_bar.rs"]
mod help_bar;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../pad_bindings.rs"]
#[allow(dead_code)]
mod pad_bindings;
#[allow(dead_code)]
#[path = "../race_hud.rs"]
mod race_hud;
#[path = "../rear_zones.rs"]
#[allow(dead_code)]
mod rear_zones;
#[allow(dead_code)]
#[path = "../spec_json.rs"]
mod spec_json;
#[allow(dead_code)]
#[path = "../test_panel.rs"]
mod test_panel;
#[allow(dead_code)]
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[allow(dead_code)]
#[path = "../world_tpk.rs"]
mod world_tpk;

/// Brightness of a texture resampled to `side` square, nearest texel.
fn luma(width: usize, height: usize, rgba: &[u8], side: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let (sx, sy) = (x * width / side, y * height / side);
            let p = &rgba[(sy * width + sx) * 4..][..4];
            out.push(0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]));
        }
    }
    out
}

/// Pearson correlation of `a` against `b` shifted by `(dx, dy)`.
fn correlation(a: &[f32], b: &[f32], side: usize, dx: i32, dy: i32) -> f32 {
    let (mut sa, mut sb, mut saa, mut sbb, mut sab, mut n) = (0.0f64, 0.0, 0.0, 0.0, 0.0, 0.0);
    for y in 0..side as i32 {
        for x in 0..side as i32 {
            let (bx, by) = (x + dx, y + dy);
            if bx < 0 || by < 0 || bx >= side as i32 || by >= side as i32 {
                continue;
            }
            let va = f64::from(a[(y as usize) * side + x as usize]);
            let vb = f64::from(b[(by as usize) * side + bx as usize]);
            sa += va;
            sb += vb;
            saa += va * va;
            sbb += vb * vb;
            sab += va * vb;
            n += 1.0;
        }
    }
    let cov = sab / n - (sa / n) * (sb / n);
    let var = (saa / n - (sa / n).powi(2)) * (sbb / n - (sb / n).powi(2));
    (cov / var.sqrt().max(1e-9)) as f32
}

fn write_png(path: &str, width: usize, height: usize, rgb: &[u8]) {
    let mut raw = Vec::with_capacity((width * 3 + 1) * height);
    for row in rgb.chunks(width * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks = raw.len().div_ceil(65_535);
    for (index, block) in raw.chunks(65_535).enumerate() {
        zlib.push(u8::from(index == blocks - 1));
        let length = block.len() as u16;
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for byte in &raw {
        s1 = (s1 + u32::from(*byte)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        png.extend_from_slice(&body);
        png.extend_from_slice(&crc32::checksum(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &zlib);
    chunk(b"IEND", &[]);
    std::fs::write(path, png).expect("png write");
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let Some(root) = args.first() else {
        eprintln!("Usage: worldmapprobe <game-root> [side-by-side.png]");
        std::process::exit(1);
    };
    // Every bundle the front end's textures come from, in the order
    // `fengprobe` searches them; the one holding it is named.
    let hash = feng::feng_hash("Track4000_map");
    let (bundle, world) = [
        "GLOBAL/GLOBALB.BUN",
        "GLOBAL/InGameCommon.bun",
        "GLOBAL/InGameFreeRoam.bun",
        "GLOBAL/GLOBALA.BUN",
        "FRONTEND/FrontB.lzc",
    ]
    .iter()
    .find_map(|name| {
        let raw = std::fs::read(format!("{root}/{name}")).ok()?;
        let bytes = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        };
        Some((
            *name,
            feng::pack_texture(&feng::texture_packs(&bytes), hash)?,
        ))
    })
    .expect("Track4000_map in a front-end bundle");
    println!("Track4000_map ({hash:08X}) is in {bundle}");
    let minimap_bytes =
        std::fs::read(format!("{root}/TRACKS/TRACKMAP4000.BIN")).expect("TRACKMAP4000.BIN");
    let minimap = world_texture_decode::find_in_packs(
        &[minimap_bytes],
        car_materials::bstring_hash("TRACKMAP4000"),
    )
    .expect("TRACKMAP4000");
    println!(
        "Track4000_map {}x{} blend {}; TRACKMAP4000 {}x{} {:?}",
        world.width, world.height, world.blend, minimap.width, minimap.height, minimap.format
    );
    let side = 256;
    let a = luma(
        world.width as usize,
        world.height as usize,
        &world.rgba,
        side,
    );
    let b = luma(
        minimap.width as usize,
        minimap.height as usize,
        &minimap.rgba,
        side,
    );
    let mut best = (f32::MIN, 0, 0);
    for dy in -6..=6 {
        for dx in -6..=6 {
            let c = correlation(&a, &b, side, dx, dy);
            if c > best.0 {
                best = (c, dx, dy);
            }
        }
    }
    println!(
        "correlation at the same place {:.4}; best {:.4} at a shift of ({}, {}) of {side}",
        correlation(&a, &b, side, 0, 0),
        best.0,
        best.1,
        best.2
    );
    if let Some(out) = args.get(1) {
        let mut rgb = vec![0u8; side * 2 * side * 3];
        for y in 0..side {
            for x in 0..side {
                let (va, vb) = (a[y * side + x] as u8, b[y * side + x] as u8);
                let left = (y * side * 2 + x) * 3;
                rgb[left..left + 3].copy_from_slice(&[va, va, va]);
                let right = (y * side * 2 + side + x) * 3;
                rgb[right..right + 3].copy_from_slice(&[vb, vb, vb]);
            }
        }
        write_png(out, side * 2, side, &rgb);
        println!("wrote {out}");
    }
}
