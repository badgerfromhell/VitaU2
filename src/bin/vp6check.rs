//! Decodes every movie in `nfsu2/MOVIES` with `vp6` (item 170) and reports
//! frames, errors, clamped vectors, overlong runs and the decode time per
//! frame; with `--png <dir> <movie> <frame>...` it writes those frames as
//! PNG, converted with a plain full-range BT.601 (the probe's own; the
//! original's conversion is N15's display tables).
//!
//! With `--chain` it also folds every frame's picture CRC into one per movie,
//! so a change to the decoder can be checked bit for bit over all 28,811
//! frames, not the last one alone (the timings then include the CRCs).
//!
//! `--split` times the parse and the reconstruction apart (the two halves a
//! movie's threads run side by side on the device).
//!
//! `--yuv <out-file> <movie> <count>` writes the movie's first `count`
//! frames as raw I420 (each plane cropped to the picture), for a frame by
//! frame comparison with another decoder's (`ffmpeg -pix_fmt yuv420p -f
//! rawvideo`; `tools/research-movies/vp6_vs_ffmpeg.py`).
//!
//! `--adler` prints every frame's Adler-32 over its I420 planes turned
//! upright (the rows bottom-up as VP6 codes them, flipped as the player
//! shows them), the checksum `ffmpeg -fps_mode passthrough -f framecrc` prints for its
//! frames (which starts the sum at 0).
//!
//! Usage: vp6check [movie-dir] [--chain] [--split] [--png <out-dir> <movie> <frame> ...]
//!        vp6check [movie-dir] --yuv <out-file> <movie> <count>
//!        vp6check [movie-dir] --adler [movie]

#[path = "../crc32.rs"]
mod crc32;
#[path = "../vp6.rs"]
mod vp6;

use std::time::Instant;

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

fn rgb(picture: &vp6::Picture) -> Vec<u8> {
    let mut out = Vec::with_capacity(picture.width * picture.height * 3);
    for y in 0..picture.height {
        for x in 0..picture.width {
            let luma = f32::from(picture.y[y * picture.y_stride + x]);
            let at = (y / 2) * picture.uv_stride + x / 2;
            let u = f32::from(picture.u[at]) - 128.0;
            let v = f32::from(picture.v[at]) - 128.0;
            let r = luma + 1.402 * v;
            let g = luma - 0.344_136 * u - 0.714_136 * v;
            let b = luma + 1.772 * u;
            for c in [r, g, b] {
                out.push(c.round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = std::env::var("NFSU2_DATA").unwrap_or_else(|_| "../nfsu2".to_string());
    let mut dir = format!("{data}/MOVIES");
    let mut png: Option<(String, String, Vec<usize>)> = None;
    let mut yuv: Option<(std::io::BufWriter<std::fs::File>, String, usize)> = None;
    let mut adler = false;
    let mut only: Option<String> = None;
    let mut chain = false;
    let mut split = false;
    let (mut parse_total, mut recon_total) = (0f64, 0f64);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--chain" {
            chain = true;
            continue;
        }
        if arg == "--split" {
            split = true;
            continue;
        }
        if arg == "--png" {
            let out = rest.next().expect("out dir").clone();
            let movie = rest.next().expect("movie").clone();
            let frames = rest.map(|f| f.parse().expect("frame")).collect();
            png = Some((out, movie, frames));
            break;
        }
        if arg == "--adler" {
            adler = true;
            only = rest.next().cloned();
            break;
        }
        if arg == "--yuv" {
            let out = rest.next().expect("out file");
            let movie = rest.next().expect("movie").clone();
            let count = rest.next().expect("count").parse().expect("count");
            let file = std::fs::File::create(out).expect("yuv create");
            yuv = Some((std::io::BufWriter::new(file), movie, count));
            break;
        }
        dir = arg.clone();
    }
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("movie dir")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_ascii_lowercase().contains(".vp6"))
        .collect();
    names.sort();
    if let Some((_, movie, _)) = &png {
        names.retain(|n| n == movie);
    }
    if let Some((_, movie, _)) = &yuv {
        names.retain(|n| n == movie);
    }
    if let Some(movie) = &only {
        names.retain(|n| n == movie);
    }
    let mut total_frames = 0usize;
    let mut total_time = 0f64;
    for name in &names {
        let file = std::fs::read(format!("{dir}/{name}")).expect("read");
        let payloads = vp6::video_payloads(&file);
        let mut decoder = vp6::Decoder::new();
        let mut errors = 0;
        let mut worst = 0f64;
        let mut folded = 0u32;
        let mut parsed_buffer = vp6::Parsed::default();
        let start = Instant::now();
        for (index, (_, payload)) in payloads.iter().enumerate() {
            let t = Instant::now();
            let result = if split {
                let mut parsed = std::mem::take(&mut parsed_buffer);
                let result = decoder.parser.parse(payload, &mut parsed);
                parse_total += t.elapsed().as_secs_f64();
                if result.is_ok() {
                    let r = Instant::now();
                    decoder.reconstructor.reconstruct(&parsed);
                    recon_total += r.elapsed().as_secs_f64();
                }
                parsed_buffer = parsed;
                result
            } else {
                decoder.decode(payload)
            };
            if let Err(e) = result {
                if errors == 0 {
                    println!("  {name} frame {index}: {e:?}");
                }
                errors += 1;
            }
            worst = worst.max(t.elapsed().as_secs_f64());
            if chain {
                let crc = decoder.picture().map(|p| vp6::picture_crc(&p)).unwrap_or(0);
                folded = crc32::checksum(&[folded.to_le_bytes(), crc.to_le_bytes()].concat());
            }
            if adler {
                if let Some(p) = decoder.picture() {
                    // `ffmpeg -f framecrc` starts its Adler-32 at 0, not 1.
                    let (mut s1, mut s2) = (0u32, 0u32);
                    let mut add = |row: &[u8]| {
                        for byte in row {
                            s1 = (s1 + u32::from(*byte)) % 65_521;
                            s2 = (s2 + s1) % 65_521;
                        }
                    };
                    for y in (0..p.height).rev() {
                        add(&p.y[y * p.y_stride..y * p.y_stride + p.width]);
                    }
                    for plane in [&p.u, &p.v] {
                        for y in (0..p.height / 2).rev() {
                            let at = y * p.uv_stride;
                            add(&plane[at..at + p.width / 2]);
                        }
                    }
                    println!("{name} {index} 0x{:08x}", (s2 << 16) | s1);
                }
            }
            if let Some((out, _, count)) = yuv.as_mut() {
                use std::io::Write;
                if index < *count {
                    if let Some(p) = decoder.picture() {
                        for y in 0..p.height {
                            out.write_all(&p.y[y * p.y_stride..y * p.y_stride + p.width])
                                .expect("yuv write");
                        }
                        for plane in [&p.u, &p.v] {
                            for y in 0..p.height / 2 {
                                let at = y * p.uv_stride;
                                out.write_all(&plane[at..at + p.width / 2])
                                    .expect("yuv write");
                            }
                        }
                    }
                }
            }
            if let Some((out, _, frames)) = &png {
                if frames.contains(&index) {
                    if let Some(picture) = decoder.picture() {
                        let path = format!("{out}/{}_{index:05}.png", name.replace('.', "_"));
                        write_png(&path, picture.width, picture.height, &rgb(&picture));
                        println!("  wrote {path}");
                    }
                }
            }
        }
        let elapsed = start.elapsed().as_secs_f64();
        let hash = decoder.picture().map(|p| vp6::picture_crc(&p)).unwrap_or(0);
        total_frames += payloads.len();
        total_time += elapsed;
        println!(
            "{name:22} frames {:5} errors {errors} far {} overlong {} mean {:.3} ms worst {:.3} ms crc {hash:08X}{}",
            payloads.len(),
            decoder.far_vectors(),
            decoder.overlong_runs(),
            elapsed * 1000.0 / payloads.len().max(1) as f64,
            worst * 1000.0,
            if chain {
                format!(" chain {folded:08X}")
            } else {
                String::new()
            }
        );
    }
    println!(
        "total {total_frames} frames, mean {:.3} ms",
        total_time * 1000.0 / total_frames.max(1) as f64
    );
    if split {
        println!(
            "parse mean {:.3} ms, reconstruction mean {:.3} ms",
            parse_total * 1000.0 / total_frames.max(1) as f64,
            recon_total * 1000.0 / total_frames.max(1) as f64
        );
    }
}
