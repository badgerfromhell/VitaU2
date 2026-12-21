//! The cooked movies' container (item 170, a ruling of 2026-10-09:
//! the movies on the Vita's hardware decoder; `tools/research-push/
//! MOVIES.md`). Ours, shaped as the original's EA movies are
//! (`ea_movie::Chunks` reads it as it reads them): chunks of a four-byte
//! tag and a little-endian size, its low 24 bits the chunk's whole length
//! with its eight-byte prefix.
//!
//! - `MHhd`, the header ([`Header`]);
//! - `MHvk` / `MHvf`, one H.264 access unit each in Annex-B, an IDR (its SPS
//!   and PPS before it) or a predicted picture, in presentation order (no
//!   B-frames), the keyframes where the source's `MV0K` were;
//! - `MHa0`, one ADTS frame of AAC at 48 kHz, stereo;
//! - `MHae`, the sound's end (the source's `SCEl`);
//! - `MHcr`, each picture's Adler-32 over its decoded I420 planes, for the
//!   device's own check of its decode.
//!
//! The sound runs [`SOUND_LEAD_SECONDS`] ahead of the pictures in the
//! file, as the original reads one 1 MiB buffer ahead and routes the sound
//! to its own channel (`0x6FE50E`, `0x465390`): one read stream, the sound
//! never behind.

/// The cook's version: a file of another is not read.
pub const COOKED_MOVIE_VERSION: u32 = 1;
/// Where the cooked movies sit on the card, apart from the records' cook so
/// a records' cook does not copy them again.
pub const COOKED_MOVIE_DIRECTORY: &str = concat!(env!("NFSU2_DATA_ROOT"), "/movies/v1");
/// The cooked file's extension.
pub const EXTENSION: &str = "mvh";
/// How far the sound runs ahead of the pictures in the file.
pub const SOUND_LEAD_SECONDS: f64 = 1.0;
/// AAC's frame, samples a channel.
pub const AAC_FRAME: u32 = 1024;

pub const HEADER: &[u8; 4] = b"MHhd";
pub const KEY: &[u8; 4] = b"MHvk";
pub const PICTURE: &[u8; 4] = b"MHvf";
pub const SOUND: &[u8; 4] = b"MHa0";
pub const SOUND_END: &[u8; 4] = b"MHae";
pub const CHECKS: &[u8; 4] = b"MHcr";

/// The cooked movie's facts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub version: u32,
    pub width: u16,
    pub height: u16,
    pub frames: u32,
    /// The rate, a fraction (the source's 819175/32767, `0x700B67`).
    pub rate_numerator: u32,
    pub rate_denominator: u32,
    /// The pictures stand as the decoder makes them, bottom row first, as the
    /// source's (`movie_player::flips` turns them).
    pub bottom_up: bool,
    /// The H.264 stream's reference frames.
    pub refs: u8,
    pub audio_rate: u32,
    pub channels: u16,
    /// The sound's samples a channel, and the encoder's priming before them.
    pub samples: u32,
    pub priming: u32,
    pub keyframes: u32,
    /// The source's size and the CRC-32 of its first and last 64 KiB: a cook
    /// of another file is not played for it.
    pub source_size: u64,
    pub source_first: u32,
    pub source_last: u32,
}

impl Header {
    pub const BYTES: usize = 56;

    pub fn rate(&self) -> f64 {
        f64::from(self.rate_numerator) / f64::from(self.rate_denominator.max(1))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(Self::BYTES);
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        out.extend_from_slice(&self.frames.to_le_bytes());
        out.extend_from_slice(&self.rate_numerator.to_le_bytes());
        out.extend_from_slice(&self.rate_denominator.to_le_bytes());
        out.push(u8::from(self.bottom_up));
        out.push(self.refs);
        out.extend_from_slice(&self.channels.to_le_bytes());
        out.extend_from_slice(&self.audio_rate.to_le_bytes());
        out.extend_from_slice(&self.samples.to_le_bytes());
        out.extend_from_slice(&self.priming.to_le_bytes());
        out.extend_from_slice(&self.keyframes.to_le_bytes());
        out.extend_from_slice(&self.source_size.to_le_bytes());
        out.extend_from_slice(&self.source_first.to_le_bytes());
        out.extend_from_slice(&self.source_last.to_le_bytes());
        debug_assert_eq!(out.len(), Self::BYTES);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Header> {
        if bytes.len() < Self::BYTES {
            return None;
        }
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        Some(Header {
            version: u32_at(0),
            width: u16_at(4),
            height: u16_at(6),
            frames: u32_at(8),
            rate_numerator: u32_at(12),
            rate_denominator: u32_at(16),
            bottom_up: bytes[20] != 0,
            refs: bytes[21],
            channels: u16_at(22),
            audio_rate: u32_at(24),
            samples: u32_at(28),
            priming: u32_at(32),
            keyframes: u32_at(36),
            source_size: u64::from_le_bytes(bytes[40..48].try_into().unwrap()),
            source_first: u32_at(48),
            source_last: u32_at(52),
        })
    }
}

/// One chunk, its prefix and body.
pub fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let size = (body.len() + 8) as u32;
    assert!(size < 1 << 24, "a chunk is under 16 MiB");
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(tag);
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(body);
    out
}

/// What a cooked movie holds, in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cooked {
    pub header: Header,
    /// Each access unit and whether it is a keyframe.
    pub pictures: Vec<(bool, Vec<u8>)>,
    /// Each ADTS frame.
    pub sound: Vec<Vec<u8>>,
    pub checks: Vec<u32>,
}

/// The ADTS frames' presentation time, seconds: their place less the
/// encoder's priming.
pub fn sound_time(frame: usize, header: &Header) -> f64 {
    (frame as f64 * f64::from(AAC_FRAME) - f64::from(header.priming))
        / f64::from(header.audio_rate.max(1))
}

/// The file: the header, then the pictures in order, each preceded by the
/// sound frames that start by its time plus [`SOUND_LEAD_SECONDS`], the
/// rest of the sound and its end after the last picture, then the checks.
pub fn write(cooked: &Cooked) -> Vec<u8> {
    let mut out = chunk(HEADER, &cooked.header.to_bytes());
    let rate = cooked.header.rate().max(1.0);
    let mut next_sound = 0;
    for (index, (key, unit)) in cooked.pictures.iter().enumerate() {
        let at = index as f64 / rate;
        while next_sound < cooked.sound.len()
            && sound_time(next_sound, &cooked.header) <= at + SOUND_LEAD_SECONDS
        {
            out.extend(chunk(SOUND, &cooked.sound[next_sound]));
            next_sound += 1;
        }
        out.extend(chunk(if *key { KEY } else { PICTURE }, unit));
    }
    for frame in &cooked.sound[next_sound..] {
        out.extend(chunk(SOUND, frame));
    }
    out.extend(chunk(SOUND_END, &[]));
    if !cooked.checks.is_empty() {
        let bytes: Vec<u8> = cooked.checks.iter().flat_map(|c| c.to_le_bytes()).collect();
        out.extend(chunk(CHECKS, &bytes));
    }
    out
}

/// The chunks of `file`, each its tag and body, in order; `None` past a
/// broken one.
pub fn chunks(file: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let prefix = file.get(at..at + 8)?;
        let size = (u32::from_le_bytes(prefix[4..8].try_into().unwrap()) & 0x00FF_FFFF) as usize;
        if size < 8 || at + size > file.len() {
            return None;
        }
        let tag: [u8; 4] = prefix[..4].try_into().unwrap();
        let body = &file[at + 8..at + size];
        at += size;
        Some((tag, body))
    })
}

/// The whole file read back.
pub fn read(file: &[u8]) -> Option<Cooked> {
    let mut cooked = Cooked::default();
    let mut header = None;
    for (tag, body) in chunks(file) {
        match &tag {
            HEADER => header = Header::from_bytes(body),
            KEY | PICTURE => cooked.pictures.push((&tag == KEY, body.to_vec())),
            SOUND => cooked.sound.push(body.to_vec()),
            CHECKS => {
                cooked.checks = body
                    .chunks_exact(4)
                    .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
                    .collect()
            }
            _ => {}
        }
    }
    cooked.header = header?;
    Some(cooked)
}

/// An ADTS frame's header: its whole length, the sampling index and the
/// channel configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adts {
    pub length: usize,
    pub sampling_index: u8,
    pub channels: u8,
}

/// ADTS's sampling rates by index.
pub const ADTS_RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

/// The header at the start of `bytes`: the sync word `0xFFF`, the
/// sampling index (bits 18 to 21), the channels (bits 23 to 25) and the
/// 13-bit length (bits 30 to 42, the header's seven bytes included).
pub fn parse_adts(bytes: &[u8]) -> Option<Adts> {
    if bytes.len() < 7 || bytes[0] != 0xFF || bytes[1] & 0xF0 != 0xF0 {
        return None;
    }
    let sampling_index = (bytes[2] >> 2) & 0x0F;
    let channels = ((bytes[2] & 0x01) << 2) | (bytes[3] >> 6);
    let length = (usize::from(bytes[3] & 0x03) << 11)
        | (usize::from(bytes[4]) << 3)
        | usize::from(bytes[5] >> 5);
    (length >= 7 && usize::from(sampling_index) < ADTS_RATES.len()).then_some(Adts {
        length,
        sampling_index,
        channels,
    })
}

/// An ADTS stream cut into its frames.
pub fn split_adts(stream: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(header) = stream.get(at..).and_then(parse_adts) {
        let Some(frame) = stream.get(at..at + header.length) else {
            break;
        };
        out.push(frame);
        at += header.length;
    }
    out
}

/// The NAL units of an Annex-B stream: each unit's bytes after its start
/// code.
pub fn nal_units(stream: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut at = 0;
    while at + 3 <= stream.len() {
        if stream[at] == 0 && stream[at + 1] == 0 && stream[at + 2] == 1 {
            starts.push((at, at + 3));
            at += 3;
        } else {
            at += 1;
        }
    }
    let mut out = Vec::new();
    for (k, &(_, body)) in starts.iter().enumerate() {
        let mut end = starts.get(k + 1).map_or(stream.len(), |&(code, _)| code);
        // A four-byte start code's leading zero belongs to it.
        while end > body && stream[end - 1] == 0 && starts.get(k + 1).is_some() {
            end -= 1;
        }
        out.push(&stream[body..end]);
    }
    out
}

/// A NAL unit's type.
pub fn nal_type(unit: &[u8]) -> u8 {
    unit.first().map_or(0, |b| b & 0x1F)
}

/// An Annex-B stream cut into its access units at each access unit
/// delimiter (NAL type 9; the encoder writes one before every picture),
/// each unit with its start codes; and whether each holds an IDR (type 5).
pub fn split_annexb_au(stream: &[u8]) -> Vec<(bool, Vec<u8>)> {
    let mut out: Vec<(bool, Vec<u8>)> = Vec::new();
    for unit in nal_units(stream) {
        if nal_type(unit) == 9 || out.is_empty() {
            out.push((false, Vec::new()));
        }
        let current = out.last_mut().unwrap();
        current.0 |= nal_type(unit) == 5;
        current.1.extend_from_slice(&[0, 0, 0, 1]);
        current.1.extend_from_slice(unit);
    }
    out
}

/// Adler-32 (as `ffmpeg -f framecrc` gives each decoded picture).
pub fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in bytes.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    b << 16 | a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adts(length: usize, payload: u8) -> Vec<u8> {
        // 48 kHz (index 3), stereo, `length` bytes in all.
        let mut frame = vec![
            0xFF,
            0xF1,
            (1 << 6) | (3 << 2),
            (2 << 6) | ((length >> 11) as u8 & 0x03),
            (length >> 3) as u8,
            ((length & 7) << 5) as u8 | 0x1F,
            0xFC,
        ];
        frame.resize(length, payload);
        frame
    }

    /// The ADTS header's fields, and a stream cut into its frames.
    #[test]
    fn an_adts_header_parses() {
        let frame = adts(371, 0xAA);
        assert_eq!(
            parse_adts(&frame),
            Some(Adts {
                length: 371,
                sampling_index: 3,
                channels: 2
            })
        );
        assert_eq!(ADTS_RATES[3], 48_000);
        let mut stream = frame.clone();
        stream.extend(adts(9, 0xBB));
        stream.extend(adts(1536, 0xCC));
        let frames = split_adts(&stream);
        assert_eq!(
            frames.iter().map(|f| f.len()).collect::<Vec<_>>(),
            [371, 9, 1536]
        );
        assert_eq!(parse_adts(&[0xFF, 0x00, 0, 0, 0, 0, 0]), None);
    }

    /// Three access units, each opened by its delimiter, the first an IDR
    /// with its SPS and PPS; a four-byte start code's zero not left in the
    /// unit before it.
    #[test]
    fn an_annexb_stream_splits_into_access_units() {
        let mut stream = Vec::new();
        for unit in [
            &[0x09, 0x10][..],
            &[0x67, 1, 2, 3],
            &[0x68, 4],
            &[0x65, 5, 6, 7],
            &[0x09, 0x30],
            &[0x41, 8, 9],
            &[0x09, 0x30],
            &[0x41, 10],
        ] {
            stream.extend_from_slice(&[0, 0, 0, 1]);
            stream.extend_from_slice(unit);
        }
        let units = split_annexb_au(&stream);
        assert_eq!(units.len(), 3);
        assert_eq!(
            units.iter().map(|u| u.0).collect::<Vec<_>>(),
            [true, false, false]
        );
        assert_eq!(nal_units(&units[0].1).len(), 4);
        // A NAL unit never ends in a zero byte (its trailing bits): the four-
        // byte start code's zero after it is not left in it.
        assert_eq!(nal_units(&units[0].1)[3], &[0x65, 5, 6, 7][..]);
        assert_eq!(nal_units(&units[2].1), [&[0x09, 0x30][..], &[0x41, 10][..]]);
    }

    fn cooked(pictures: usize, sound: usize) -> Cooked {
        Cooked {
            header: Header {
                version: COOKED_MOVIE_VERSION,
                width: 512,
                height: 512,
                frames: pictures as u32,
                rate_numerator: 819_175,
                rate_denominator: 32_767,
                bottom_up: true,
                refs: 3,
                audio_rate: 48_000,
                channels: 2,
                samples: (sound as u32) * AAC_FRAME,
                priming: AAC_FRAME,
                keyframes: 2,
                source_size: 41_600_000,
                source_first: 0x1234_5678,
                source_last: 0x9ABC_DEF0,
            },
            pictures: (0..pictures)
                .map(|k| (k % 10 == 0, vec![0, 0, 0, 1, 0x09, k as u8]))
                .collect(),
            sound: (0..sound).map(|k| adts(20 + k % 7, k as u8)).collect(),
            checks: (0..pictures as u32).map(|k| k * 7 + 1).collect(),
        }
    }

    /// The file read back holds what was written, byte for byte.
    #[test]
    fn the_container_round_trips() {
        let movie = cooked(53, 120);
        let file = write(&movie);
        assert_eq!(read(&file), Some(movie));
        assert_eq!(
            Header::from_bytes(&cooked(1, 1).header.to_bytes()),
            Some(cooked(1, 1).header)
        );
    }

    /// Every sound frame comes in the file at most a second ahead of the
    /// picture after it, never behind the picture before it.
    #[test]
    fn the_sound_leads_by_a_second() {
        let movie = cooked(250, 500);
        let file = write(&movie);
        let rate = movie.header.rate();
        let (mut picture, mut sound) = (0usize, 0usize);
        for (tag, _) in chunks(&file) {
            match &tag {
                KEY | PICTURE => picture += 1,
                SOUND => {
                    let at = sound_time(sound, &movie.header);
                    if picture < movie.pictures.len() {
                        assert!(at <= picture as f64 / rate + SOUND_LEAD_SECONDS + 1e-9);
                    }
                    if picture > 0 && picture < movie.pictures.len() {
                        assert!(at > (picture - 1) as f64 / rate + SOUND_LEAD_SECONDS - 1e-9);
                    }
                    sound += 1;
                }
                _ => {}
            }
        }
        assert_eq!((picture, sound), (250, 500));
    }

    #[test]
    fn adler32_is_the_standards() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(adler32(&[]), 1);
    }
}
