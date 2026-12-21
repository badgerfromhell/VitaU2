//! What does a track's own map, `TRACKS/TRACKMAP<id>.BIN`, hold, the
//! picture Quick Race's track screen binds to its map (`0x4CDD40`)? Decodes
//! it, says its size, format and alpha, and writes its colour beside its
//! alpha (white opaque) so it can be seen whether it is the whole city with
//! the route drawn on, or the route alone over a clear ground.
//!
//! Usage: trackmapprobe <game-root> <track-id> [out.png]

#[allow(dead_code)]
#[path = "../car_materials.rs"]
mod car_materials;
#[allow(dead_code)]
#[path = "../crc32.rs"]
mod crc32;
#[allow(dead_code)]
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[allow(dead_code)]
#[path = "../world_tpk.rs"]
mod world_tpk;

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
    let (Some(root), Some(id)) = (args.first(), args.get(1)) else {
        eprintln!("Usage: trackmapprobe <game-root> <track-id> [out.png]");
        std::process::exit(1);
    };
    let name = format!("TRACKMAP{id}");
    let bytes = std::fs::read(format!("{root}/TRACKS/{name}.BIN")).expect("the track's map");
    let map = world_texture_decode::find_in_packs(&[bytes], car_materials::bstring_hash(&name))
        .expect("its texture");
    let (width, height) = (map.width as usize, map.height as usize);
    let alphas: Vec<u8> = map.rgba.chunks(4).map(|p| p[3]).collect();
    let clear = alphas.iter().filter(|&&a| a == 0).count();
    let opaque = alphas.iter().filter(|&&a| a == 255).count();
    let mean = |channel: usize| {
        map.rgba
            .chunks(4)
            .map(|p| f64::from(p[channel]))
            .sum::<f64>()
            / (width * height) as f64
    };
    println!(
        "{name} {width}x{height} {:?}: alpha clear {clear} opaque {opaque} of {}; mean rgb {:.0} {:.0} {:.0}",
        map.format,
        width * height,
        mean(0),
        mean(1),
        mean(2)
    );
    if let Some(out) = args.get(2) {
        let mut rgb = vec![0u8; width * 2 * height * 3];
        for y in 0..height {
            for x in 0..width {
                let p = &map.rgba[(y * width + x) * 4..][..4];
                let left = (y * width * 2 + x) * 3;
                rgb[left..left + 3].copy_from_slice(&p[..3]);
                let right = (y * width * 2 + width + x) * 3;
                rgb[right..right + 3].copy_from_slice(&[p[3]; 3]);
            }
        }
        write_png(out, width * 2, height, &rgb);
        println!("wrote {out}");
    }
}
