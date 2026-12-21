//! An EA movie file (item 170; research note N15, `n15_container_spec.json`):
//! the container, its header and its audio.
//!
//! - **Chunks** (`0x465600`): a four-byte tag and a little-endian size, its
//!   low 24 bits, the eight-byte prefix included. Video is `MVhd`, then
//!   `MV0K` (a keyframe) and `MV0F`; audio `SCHl`, `SCCl`, the `SCDl` blocks
//!   and `SCEl`, interleaved with it.
//! - **`MVhd`** (`0x700AFF`): `+0x0C` the width, `+0x0E` the height, `+0x10`
//!   the frame count, `+0x18` and `+0x1C` the rate as a fraction; every
//!   movie's is 819,175 / 32,767, exactly 25, stored as an `f32`.
//! - **`SCHl`**: `GSTR` and a revision, then the same tag list as the sound
//!   banks' `PT` header (a byte, a length, a big-endian value; `0xFC` to
//!   `0xFE` alone, `0xFF` the end): `0x82` channels, `0x84` the rate, `0x85`
//!   the samples. Every playable movie: two channels at 32,000.
//! - **`SCDl`** (revision 3): a big-endian sample count, a big-endian offset
//!   a channel from the end of that table, then each channel's frames. The
//!   frames are the banks' EA-XA (`aems::decode_frames`, with `0xEE`
//!   raw-sample frames), each channel's filter carried block to block.
//!
//! Ours: the frame decoder is the banks' as read for them; the movie
//! player's own (`0x6FE50E`, format 10) is not read, and N15 names its
//! format compatible with this one. [`Chunks`] reads a file a chunk at a
//! time, as the player does on the device: `Scene01` is 41.6 MB.

use crate::aems;

/// `MVhd`'s values (`0x700AFF`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Header {
    pub width: u16,
    pub height: u16,
    pub frame_count: u32,
    /// `0x700B67`: the fraction as an `f32`.
    pub rate: f32,
}

/// The header from an `MVhd` chunk, its eight-byte prefix included.
pub fn header(chunk: &[u8]) -> Option<Header> {
    if chunk.get(..4)? != b"MVhd" {
        return None;
    }
    let numerator = u32_le(chunk, 0x18)?;
    let denominator = u16_le(chunk, 0x1C)?;
    Some(Header {
        width: u16_le(chunk, 0x0C)?,
        height: u16_le(chunk, 0x0E)?,
        frame_count: u32_le(chunk, 0x10)?,
        rate: (f64::from(numerator) / f64::from(denominator.max(1))) as f32,
    })
}

/// A movie's chunks read in order from `reader`, each into a buffer kept
/// from one to the next (`0x465600`).
pub struct Chunks<R> {
    reader: R,
    buffer: Vec<u8>,
    held: bool,
}

impl<R: std::io::Read> Chunks<R> {
    pub fn new(reader: R) -> Self {
        Self {
            reader,
            buffer: Vec::new(),
            held: false,
        }
    }

    /// The chunk just read comes again at the next call: the player looks
    /// past `MVhd` for `SCHl` and gives anything else to the decode.
    pub fn hold(&mut self) {
        self.held = self.buffer.len() >= 8;
    }

    /// The next chunk, its prefix included; `None` at the end, or at a
    /// chunk shorter than its prefix or cut off.
    pub fn next_chunk(&mut self) -> Option<&[u8]> {
        if std::mem::take(&mut self.held) {
            return Some(&self.buffer);
        }
        let mut prefix = [0u8; 8];
        self.reader.read_exact(&mut prefix).ok()?;
        let size = (u32::from_le_bytes([prefix[4], prefix[5], prefix[6], prefix[7]]) & 0x00FF_FFFF)
            as usize;
        if size < 8 {
            return None;
        }
        self.buffer.clear();
        self.buffer.extend_from_slice(&prefix);
        self.buffer.resize(size, 0);
        self.reader.read_exact(&mut self.buffer[8..]).ok()?;
        Some(&self.buffer)
    }
}

/// The `SCHl` chunk's values, its prefix included.
pub fn audio_header_chunk(chunk: &[u8]) -> Option<AudioHeader> {
    audio_header(chunk.get(8..)?)
}

/// A movie's sound from its start, read a chunk at a time as the player's
/// reader reads it (the `SCDl` tag test, `0x7229AB`): the `SCHl`'s values,
/// then each block's body through one [`AudioDecoder`] carried from block
/// to block, as `movie_stream`'s reader carries its one (each channel's
/// filter is kept), until `frames(&header)` frames a channel, `SCEl` or the
/// end. Blocks before the `SCHl` are passed over; `None` without one.
///
/// Ours: the reference of the cooked movies' hardware check (`pcm_check`),
/// streamed because a whole movie is up to 41.6 MB (`Scene01`) where the
/// head it needs is 0.55 to 0.61 MB.
pub fn sound_head<R: std::io::Read>(
    mut chunks: Chunks<R>,
    frames: impl FnOnce(&AudioHeader) -> usize,
) -> Option<(AudioHeader, Vec<i16>)> {
    let mut frames = Some(frames);
    let mut head: Option<(AudioHeader, usize)> = None;
    let mut decoder = AudioDecoder::default();
    let mut out = Vec::new();
    while let Some(chunk) = chunks.next_chunk() {
        match (&chunk[..4], head) {
            (b"SCHl", None) => {
                let audio = audio_header_chunk(chunk)?;
                let want = (frames.take()?)(&audio);
                out.reserve(want.saturating_mul(audio.channels).min(1 << 22));
                head = Some((audio, want));
            }
            (b"SCDl", Some((audio, _))) => {
                decoder.block(&chunk[8..], audio.channels, &mut out);
            }
            (b"SCEl", _) => break,
            _ => {}
        }
        if let Some((audio, want)) = head {
            if out.len() >= want.saturating_mul(audio.channels) {
                break;
            }
        }
    }
    let (audio, want) = head?;
    out.truncate(want.saturating_mul(audio.channels));
    Some((audio, out))
}

/// A movie's header and its chunks, borrowed from the file.
pub struct Movie<'a> {
    pub width: u16,
    pub height: u16,
    pub frame_count: u32,
    /// `0x700B67`: the fraction as an `f32`.
    pub rate: f32,
    /// Each `MV0K` or `MV0F` payload, and whether it is a keyframe.
    pub video: Vec<(bool, &'a [u8])>,
    pub audio: Option<AudioHeader>,
    /// Each `SCDl` block's body, after its prefix.
    pub audio_blocks: Vec<&'a [u8]>,
}

/// The `SCHl` header's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioHeader {
    pub channels: usize,
    pub rate: u32,
    pub samples: u32,
}

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u16_le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

/// Reads a movie's chunks. `None` if it does not open with `MVhd`.
pub fn parse(file: &[u8]) -> Option<Movie<'_>> {
    let head = header(file)?;
    let mut movie = Movie {
        width: head.width,
        height: head.height,
        frame_count: head.frame_count,
        rate: head.rate,
        video: Vec::new(),
        audio: None,
        audio_blocks: Vec::new(),
    };
    let mut at = 0;
    while at + 8 <= file.len() {
        let tag = &file[at..at + 4];
        let size = (u32_le(file, at + 4)? & 0x00FF_FFFF) as usize;
        if size < 8 || at + size > file.len() {
            break;
        }
        let body = &file[at + 8..at + size];
        match tag {
            b"MV0K" | b"MV0F" => movie.video.push((tag == b"MV0K", body)),
            b"SCHl" => movie.audio = audio_header(body),
            b"SCDl" => movie.audio_blocks.push(body),
            _ => {}
        }
        at += size;
    }
    Some(movie)
}

/// The `SCHl` body: `GSTR`, four bytes, then the tag list.
fn audio_header(body: &[u8]) -> Option<AudioHeader> {
    if body.get(..4)? != b"GSTR" {
        return None;
    }
    let mut channels = 1;
    let mut rate = 22_050;
    let mut samples = 0;
    let mut at = 8;
    while let Some(&tag) = body.get(at) {
        if tag == 0xFF {
            break;
        }
        if (0xFC..=0xFE).contains(&tag) {
            at += 1;
            continue;
        }
        let length = usize::from(*body.get(at + 1)?);
        let value = body
            .get(at + 2..at + 2 + length)?
            .iter()
            .fold(0u32, |value, &b| value << 8 | u32::from(b));
        match tag {
            0x82 => channels = value as usize,
            0x84 => rate = value,
            0x85 => samples = value,
            _ => {}
        }
        at += 2 + length;
    }
    Some(AudioHeader {
        channels,
        rate,
        samples,
    })
}

/// A movie's audio decoder: each channel's filter, block to block.
#[derive(Clone, Default)]
pub struct AudioDecoder {
    history: [aems::History; 2],
    lanes: [Vec<i16>; 2],
}

impl AudioDecoder {
    /// Decodes one `SCDl` body and appends its samples to `out`, the
    /// channels interleaved. `None` (nothing appended) if the block is short.
    pub fn block(&mut self, body: &[u8], channels: usize, out: &mut Vec<i16>) -> Option<usize> {
        if !(1..=2).contains(&channels) {
            return None;
        }
        let count = u32_be(body, 0)? as usize;
        let table_end = 4 + 4 * channels;
        let mut history = self.history;
        for channel in 0..channels {
            let start = table_end + u32_be(body, 4 + 4 * channel)? as usize;
            self.lanes[channel].clear();
            aems::decode_frames(
                body,
                start,
                count,
                &mut history[channel],
                &mut self.lanes[channel],
            )?;
        }
        self.history = history;
        out.reserve(count * channels);
        for index in 0..count {
            for lane in &self.lanes[..channels] {
                out.push(lane[index]);
            }
        }
        Some(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVIES: &str = "../nfsu2/MOVIES";

    /// Every playable movie but `blank`: 512 x 512, 25 fps, its frame count its chunks',
    /// two channels at 32,000, and its blocks decoding to the header's count.
    #[test]
    fn every_movie_opens_and_its_audio_decodes() {
        let Ok(entries) = std::fs::read_dir(MOVIES) else {
            return;
        };
        let mut checked = 0;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".vp6") || name == "blank.vp6" {
                continue;
            }
            let file = std::fs::read(entry.path()).expect("read");
            let movie = parse(&file).expect(&name);
            assert_eq!((movie.width, movie.height), (512, 512), "{name}");
            assert_eq!(movie.video.len(), movie.frame_count as usize, "{name}");
            assert!(movie.video[0].0, "{name}");
            assert_eq!(movie.rate, (819_175.0f64 / 32_767.0) as f32, "{name}");
            let audio = movie.audio.expect(&name);
            assert_eq!((audio.channels, audio.rate), (2, 32_000), "{name}");
            let mut decoder = AudioDecoder::default();
            let mut samples = Vec::new();
            for body in &movie.audio_blocks {
                decoder
                    .block(body, audio.channels, &mut samples)
                    .expect(&name);
            }
            assert_eq!(samples.len() / 2, audio.samples as usize, "{name}");
            checked += 1;
        }
        assert!(checked == 0 || checked == 24, "{checked} movies");
    }

    /// [`Chunks`] gives every chunk [`parse`] reads, in order.
    #[test]
    fn chunks_read_as_the_whole_file_does() {
        let Ok(file) = std::fs::read(format!("{MOVIES}/Scene16.vp6")) else {
            return;
        };
        let movie = parse(&file).expect("Scene16");
        let mut chunks = Chunks::new(std::io::Cursor::new(&file[..]));
        let first = chunks.next_chunk().expect("MVhd").to_vec();
        chunks.next_chunk().expect("SCHl");
        chunks.hold();
        let head = header(&first).expect("header");
        assert_eq!(
            (head.width, head.height, head.rate),
            (movie.width, movie.height, movie.rate)
        );
        let (mut video, mut blocks, mut audio) = (0, 0, None);
        while let Some(chunk) = chunks.next_chunk() {
            match &chunk[..4] {
                b"MV0K" | b"MV0F" => {
                    assert_eq!(&chunk[8..], movie.video[video].1);
                    video += 1;
                }
                b"SCDl" => {
                    assert_eq!(&chunk[8..], movie.audio_blocks[blocks]);
                    blocks += 1;
                }
                b"SCHl" => audio = audio_header_chunk(chunk),
                _ => {}
            }
        }
        assert_eq!(
            (video, blocks),
            (movie.video.len(), movie.audio_blocks.len())
        );
        assert_eq!(audio, movie.audio);
    }

    /// [`sound_head`] streamed off the file is the start of [`parse`]'s
    /// blocks through one decoder: Scene16 at 32 kHz stereo, its first
    /// 87,384 frames (the cooked check's head) sample for sample.
    #[test]
    fn the_sound_head_is_the_whole_decode_s_start() {
        let path = format!("{MOVIES}/Scene16.vp6");
        let Ok(file) = std::fs::read(&path) else {
            return;
        };
        let movie = parse(&file).expect("Scene16");
        let audio = movie.audio.expect("sound");
        let mut decoder = AudioDecoder::default();
        let mut whole = Vec::new();
        for body in &movie.audio_blocks {
            decoder
                .block(body, audio.channels, &mut whole)
                .expect("block");
        }
        let reader = std::io::BufReader::with_capacity(
            256 * 1024,
            std::fs::File::open(&path).expect("open"),
        );
        let mut asked = None;
        let (head_audio, head) = sound_head(Chunks::new(reader), |audio| {
            asked = Some(*audio);
            87_384
        })
        .expect("head");
        assert_eq!(head_audio, audio);
        assert_eq!(asked, Some(audio));
        assert_eq!((audio.channels, audio.rate), (2, 32_000));
        assert_eq!(head.len(), 2 * 87_384);
        assert_eq!(head[..], whole[..2 * 87_384]);
        // More than the sound holds: all of it, to SCEl.
        let reader = std::io::Cursor::new(&file[..]);
        let (_, all) =
            sound_head(Chunks::new(reader), |audio| audio.samples as usize + 4096).expect("all");
        assert_eq!(all, whole);
    }

    /// `blank.vp6`, the boot's: 640 x 480, 25 frames and no audio.
    #[test]
    fn blank_is_silent() {
        let Ok(file) = std::fs::read(format!("{MOVIES}/blank.vp6")) else {
            return;
        };
        let movie = parse(&file).expect("blank");
        assert_eq!(
            (movie.width, movie.height, movie.frame_count),
            (640, 480, 25)
        );
        assert!(movie.audio.is_none() && movie.audio_blocks.is_empty());
    }

    /// Writes every movie's audio as raw interleaved s16le into the folder
    /// `MOVIE_AUDIO_OUT` names, one `<movie>.pcm` each, for a comparison with
    /// `ffmpeg -f s16le` (`tools/research-movies/vp6_vs_ffmpeg.py`'s notes).
    /// Ignored: run it by hand with the variable set.
    #[test]
    #[ignore]
    fn dump_movie_audio() {
        let Ok(out) = std::env::var("MOVIE_AUDIO_OUT") else {
            return;
        };
        let dir = "../nfsu2/MOVIES";
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".vp6"))
            .collect();
        names.sort();
        for name in names {
            let file = std::fs::read(format!("{dir}/{name}")).unwrap();
            let movie = parse(&file).unwrap();
            let Some(audio) = movie.audio else {
                continue;
            };
            let mut decoder = AudioDecoder::default();
            let mut samples = Vec::new();
            for body in &movie.audio_blocks {
                decoder.block(body, audio.channels, &mut samples);
            }
            let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            std::fs::write(format!("{out}/{name}.pcm"), bytes).unwrap();
            println!(
                "{name} {} channels {} Hz {} samples",
                audio.channels,
                audio.rate,
                samples.len()
            );
        }
    }
}
