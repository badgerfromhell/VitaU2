//! Does a soundtrack stream decode off the original archive, and how fast?
//!
//! Item 170, research note N63: the port's own path from `SDATA/sdat.viv` to
//! PCM, the way the device runs it (`music_map`, `ealayer3`, `music_decode`,
//! the software `mp3` decoder), run on the PC: the map's stream `n` is
//! read in chunks, rewrapped, decoded and written as a stereo 32 kHz WAV,
//! with the frame count, the PCM blocks, the reads and the decoder's time
//! a second of music printed. Stream 0 is what `n63_song_001.wav` holds
//! (vgmstream's decode); the host test
//! `music_decode::tests::the_first_stream_decodes_to_the_reference`
//! compares the two, so this is for listening and for the other 42.
//! A song index (`--song n`) picks the stream the compiled table names.
//!
//! Usage:
//!   musicdecode <nfsu2 root> <stream 0..42> [out.wav]
//!   musicdecode <nfsu2 root> --song <0..26> [out.wav]

use music_decode::FrameDecoder as _;
use std::fs;
use std::path::PathBuf;

#[path = "../ealayer3.rs"]
mod ealayer3;
#[path = "../mp3.rs"]
mod mp3;
#[path = "../mp3_tables.rs"]
mod mp3_tables;
#[path = "../music_decode.rs"]
mod music_decode;
#[path = "../music_map.rs"]
mod music_map;
#[path = "../spec_json.rs"]
mod spec_json;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = || {
        eprintln!("usage: musicdecode <nfsu2 root> <stream 0..42 | --song 0..26> [out.wav]");
        std::process::exit(2);
    };
    if args.len() < 2 {
        usage();
    }
    let root = PathBuf::from(&args[0]);
    let (stream_index, rest) = if args[1] == "--song" {
        let song: usize = args
            .get(2)
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| usage());
        let Some(row) = music_map::SONG_TABLE.get(song) else {
            eprintln!("song {song} is past the table's {}", music_map::SONGS);
            std::process::exit(2);
        };
        println!(
            "song {song}: {} by {} ({}), stream {}",
            row.title, row.artist, row.album, row.stream
        );
        (row.stream, &args[3..])
    } else {
        (args[1].parse().unwrap_or_else(|_| usage()), &args[2..])
    };
    let out_path = rest.first().map(PathBuf::from);
    // `--raw <frames.mp3> <raw.wav>`: the rewrapped frames as they are and
    // the decoder's output before any splice or discard, for a check of
    // the decoder alone against another decoder's output of the same
    // frames (ffmpeg's, on the build host).
    let raw = rest.iter().position(|a| a == "--raw").and_then(|at| {
        Some((
            PathBuf::from(rest.get(at + 1)?),
            PathBuf::from(rest.get(at + 2)?),
        ))
    });
    let out_path = out_path.filter(|p| p.to_string_lossy() != "--raw");
    let path = root.join(music_map::ARCHIVE);
    let (file, mus, map) = music_map::open(&path.to_string_lossy()).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let Some(sample) = map.samples.get(stream_index) else {
        eprintln!(
            "stream {stream_index} is past the map's {}",
            map.samples.len()
        );
        std::process::exit(2);
    };
    let (base, limit) = music_map::stream_bounds(&mus, &map, stream_index).unwrap();
    let mut stream = music_decode::Stream::open(file, Recorder::default(), base, limit)
        .unwrap_or_else(|e| {
            eprintln!("stream {stream_index}: {e}");
            std::process::exit(1);
        });
    println!(
        "stream {stream_index}: {} samples at {} Hz ({:.3} s, the map says {} ms), {} channels, at byte {base}",
        stream.header.samples,
        stream.header.sample_rate,
        stream.header.samples as f64 / f64::from(stream.header.sample_rate),
        sample.duration_ms,
        stream.header.channels
    );
    let started = std::time::Instant::now();
    let mut out = Vec::with_capacity(2 * stream.header.samples);
    while !stream.finished() {
        if let Err(error) = stream.fill(&mut out, 32_000) {
            eprintln!("decode: {error}");
            break;
        }
    }
    let took = started.elapsed().as_secs_f64();
    let stats = stream.stats;
    println!(
        "{} samples a channel in {took:.2} s: {} frames, {} PCM blocks, {} errors; {} reads of {} bytes ({:.1} ms); decode {:.1} ms a second of music ({} decoder)",
        out.len() / 2,
        stats.frames,
        stats.pcm_blocks,
        stats.errors,
        stats.reads,
        stats.bytes_read,
        stats.read_us as f64 / 1000.0,
        stats.decode_ms_per_second(stream.header.sample_rate),
        stream.decoder_name()
    );
    if let Some((frames_path, raw_path)) = raw {
        let recorder = &stream.decoder;
        fs::write(&frames_path, &recorder.frames).unwrap();
        write_wav(&raw_path, &recorder.raw, stream.header.sample_rate);
        println!(
            "wrote {} ({} bytes) and {} ({} samples a channel, undiscarded)",
            frames_path.display(),
            recorder.frames.len(),
            raw_path.display(),
            recorder.raw.len() / 2
        );
    }
    let peak = out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0);
    println!("peak {} of 32,768", peak);
    if let Some(path) = out_path {
        write_wav(&path, &out, stream.header.sample_rate);
        println!("wrote {}", path.display());
    }
}

/// The software decoder with every frame and every decoded sample kept.
#[derive(Default)]
struct Recorder {
    decoder: mp3::Decoder,
    frames: Vec<u8>,
    raw: Vec<i16>,
}

impl music_decode::FrameDecoder for Recorder {
    fn decode_frame(
        &mut self,
        frame: &[u8; ealayer3::FRAME_BYTES],
        out: &mut [i16],
    ) -> Result<usize, String> {
        self.frames.extend_from_slice(frame);
        let n = self.decoder.decode_frame(frame, out)?;
        self.raw.extend_from_slice(&out[..2 * n]);
        Ok(n)
    }

    fn reset(&mut self) {
        self.decoder.reset();
    }

    fn name(&self) -> &'static str {
        "software"
    }
}

fn write_wav(path: &std::path::Path, samples: &[i16], rate: u32) {
    let data = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data as u32).to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, out).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}
