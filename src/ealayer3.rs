//! EA Layer3 version 1, the soundtrack's codec (item 170, research note N63;
//! `n63_files_handover_spec.json`, `n63_format_spec.json`; the header's
//! codec tag `0xA0` is 23): MPEG-1 Layer III granules with EA's own
//! headers and optional blocks of raw PCM, inside the `SCDl` blocks of an
//! `SCHl` stream. Each EA-frame is one granule; two make one standard
//! frame, which `mp3` or the Vita's codec engine decodes
//! (`REPORT-music.md` 1: the lossless rewrap).
//!
//! The format as vgmstream reads it (`mpeg_custom_utils_ealayer3.c`, ISC,
//! `n63_reference_src_*`; Zench's reverse engineering):
//!
//! - A byte: `0x00` a granule, `0xEE` a granule-less PCM block.
//! - For a granule, a byte of header, two bits each: the MPEG version
//!   index, the sample rate index, the channel mode and the mode
//!   extension; then one bit, the granule's index in its frame; for the
//!   second granule four bits of `scfsi` a channel; then a channel at a
//!   time `part2_3_length` in 12 bits and the rest of the standard's side
//!   information, 47 bits; then the main data, each channel's
//!   `part2_3_length` bits, padded to a byte. No bit reservoir.
//! - For a PCM block, 16 bits of offset in samples and 16 of sample count,
//!   then the samples, big-endian 16-bit, interleaved.
//!
//! The rebuild ([`rebuild_frame`]) writes the standard's header at a
//! fixed 256 kbps (1,152 bytes at 32 kHz, which every soundtrack frame
//! fits: the longest main data is 1,015 bytes), `main_data_begin` 0, the
//! side information and the two granules' main data, and zero to the end.
//! The PCM blocks and the decoder's delay are [`Splicer`]'s: a PCM block's
//! samples go straight to the output and as many decoded samples are
//! dropped; the first frame's 529 + 576 samples are dropped too, the
//! header's sample count being counted past them.

/// The MPEG-1 frame's samples a channel.
pub const FRAME_SAMPLES: usize = 1152;
/// The rebuilt frame's bytes: 256 kbps at 32 kHz, `144 * 256,000 / 32,000`.
pub const FRAME_BYTES: usize = 1152;
/// The standard's bitrate index of 256 kbps, MPEG-1 Layer III.
const BITRATE_INDEX: u32 = 13;
/// The decoder's delay dropped at a stream's start: the standard
/// decoder's 529 and one granule's 576.
pub const START_DISCARD: usize = 529 + 576;
/// The PCM block marker.
const PCM_FLAG: u8 = 0xEE;
/// The most padding a block ends in; fewer bytes than an EA-frame needs.
const PADDING_LIMIT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The EA-frame's first byte is neither 0x00 nor 0xEE.
    BadFlag(u8),
    /// A PCM block before any granule said how many channels there are.
    ChannelsUnknown,
    /// An all-zero header, or a reserved version or rate.
    BadHeader,
    /// Not MPEG-1.
    NotMpeg1,
    /// The EA-frame runs past its bytes.
    Short,
    /// The two granules of a frame disagree.
    Mismatch,
    /// The rebuilt frame would not fit 256 kbps.
    TooLong,
}

/// A granule's header and side information.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Granule {
    pub version_index: u32,
    pub sample_rate_index: u32,
    pub channel_mode: u32,
    pub mode_extension: u32,
    pub granule_index: u32,
    pub channels: usize,
    pub sample_rate: u32,
    pub scfsi: [u32; 2],
    pub main_data_size: [u32; 2],
    pub others_1: [u32; 2],
    pub others_2: [u32; 2],
    /// The main data: its bytes (the EA-frame's) and the bit it starts at.
    pub data: Vec<u8>,
    pub data_offset_bits: usize,
}

/// One EA-frame read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EaFrame {
    pub granule: Option<Granule>,
    /// A PCM block: its offset in samples, and its samples interleaved.
    pub pcm: Option<(u32, Vec<i16>)>,
    /// The EA-frame's whole length in bytes.
    pub bytes: usize,
}

struct BitReader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> BitReader<'a> {
    fn get(&mut self, n: usize) -> Result<u32, Error> {
        let mut value = 0u32;
        for _ in 0..n {
            let byte = *self.bytes.get(self.at >> 3).ok_or(Error::Short)?;
            value = (value << 1) | u32::from((byte >> (7 - (self.at & 7))) & 1);
            self.at += 1;
        }
        Ok(value)
    }
}

/// The granule's common header and side information, from `bytes`'
/// start; the number of bytes it and its main data take.
fn parse_common(bytes: &[u8]) -> Result<(Granule, usize), Error> {
    const SAMPLE_RATES: [[u32; 4]; 4] = [
        [11_025, 12_000, 8_000, 0],
        [0, 0, 0, 0],
        [22_050, 24_000, 16_000, 0],
        [44_100, 48_000, 32_000, 0],
    ];
    let mut bits = BitReader { bytes, at: 0 };
    let version_index = bits.get(2)?;
    let sample_rate_index = bits.get(2)?;
    let channel_mode = bits.get(2)?;
    let mode_extension = bits.get(2)?;
    if version_index == 0 && sample_rate_index == 0 && channel_mode == 0 && mode_extension == 0 {
        return Err(Error::BadHeader);
    }
    if version_index != 3 {
        return Err(if version_index == 1 {
            Error::BadHeader
        } else {
            Error::NotMpeg1
        });
    }
    let sample_rate = SAMPLE_RATES[version_index as usize][sample_rate_index as usize];
    if sample_rate == 0 {
        return Err(Error::BadHeader);
    }
    let channels = if channel_mode == 3 { 1 } else { 2 };
    let granule_index = bits.get(1)?;
    let mut scfsi = [0u32; 2];
    if granule_index == 1 {
        for value in scfsi.iter_mut().take(channels) {
            *value = bits.get(4)?;
        }
    }
    let mut main_data_size = [0u32; 2];
    let mut others_1 = [0u32; 2];
    let mut others_2 = [0u32; 2];
    for channel in 0..channels {
        main_data_size[channel] = bits.get(12)?;
        others_1[channel] = bits.get(32)?;
        others_2[channel] = bits.get(47 - 32)?;
    }
    let data_offset_bits = bits.at;
    let data_bits: usize = main_data_size[..channels].iter().map(|&n| n as usize).sum();
    let total_bits = data_offset_bits + data_bits;
    let total_bytes = total_bits.div_ceil(8);
    if bytes.len() < total_bytes {
        return Err(Error::Short);
    }
    Ok((
        Granule {
            version_index,
            sample_rate_index,
            channel_mode,
            mode_extension,
            granule_index,
            channels,
            sample_rate,
            scfsi,
            main_data_size,
            others_1,
            others_2,
            data: bytes[..total_bytes].to_vec(),
            data_offset_bits,
        },
        total_bytes,
    ))
}

/// One EA-frame at `bytes`' start. `channels` is what an earlier granule
/// said, for a PCM block, which carries no header of its own.
pub fn parse_frame(bytes: &[u8], channels: usize) -> Result<EaFrame, Error> {
    let flag = *bytes.first().ok_or(Error::Short)?;
    match flag {
        0x00 => {
            let (granule, size) = parse_common(&bytes[1..])?;
            Ok(EaFrame {
                granule: Some(granule),
                pcm: None,
                bytes: 1 + size,
            })
        }
        PCM_FLAG => {
            if channels == 0 {
                return Err(Error::ChannelsUnknown);
            }
            let offset = u32::from(u16::from_be_bytes([
                *bytes.get(1).ok_or(Error::Short)?,
                *bytes.get(2).ok_or(Error::Short)?,
            ]));
            let count = usize::from(u16::from_be_bytes([
                *bytes.get(3).ok_or(Error::Short)?,
                *bytes.get(4).ok_or(Error::Short)?,
            ]));
            let pcm_bytes = count * channels * 2;
            let pcm = bytes.get(5..5 + pcm_bytes).ok_or(Error::Short)?;
            let samples = pcm
                .chunks_exact(2)
                .map(|pair| i16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            Ok(EaFrame {
                granule: None,
                pcm: Some((offset, samples)),
                bytes: 5 + pcm_bytes,
            })
        }
        other => Err(Error::BadFlag(other)),
    }
}

struct BitWriter<'a> {
    out: &'a mut [u8],
    at: usize,
}

impl<'a> BitWriter<'a> {
    fn put(&mut self, n: usize, value: u32) -> Result<(), Error> {
        for i in (0..n).rev() {
            let byte = self.out.get_mut(self.at >> 3).ok_or(Error::TooLong)?;
            if (value >> i) & 1 == 1 {
                *byte |= 0x80 >> (self.at & 7);
            }
            self.at += 1;
        }
        Ok(())
    }

    /// `bits` bits of `from` from bit `start`.
    fn copy(&mut self, from: &[u8], start: usize, bits: usize) -> Result<(), Error> {
        for i in 0..bits {
            let at = start + i;
            let bit = (from.get(at >> 3).ok_or(Error::Short)? >> (7 - (at & 7))) & 1;
            if bit == 1 {
                let byte = self.out.get_mut(self.at >> 3).ok_or(Error::TooLong)?;
                *byte |= 0x80 >> (self.at & 7);
            }
            self.at += 1;
        }
        Ok(())
    }
}

/// The standard MPEG-1 frame of two granules in `out`, [`FRAME_BYTES`]
/// long, zero past the data.
pub fn rebuild_frame(
    first: &Granule,
    second: &Granule,
    out: &mut [u8; FRAME_BYTES],
) -> Result<(), Error> {
    if first.version_index != second.version_index
        || first.sample_rate_index != second.sample_rate_index
        || first.channels != second.channels
        || first.granule_index != 0
        || second.granule_index != 1
    {
        return Err(Error::Mismatch);
    }
    out.fill(0);
    let mut bits = BitWriter { out, at: 0 };
    bits.put(11, 0x7FF)?;
    bits.put(2, first.version_index)?;
    bits.put(2, 0b01)?; // Layer III
    bits.put(1, 1)?; // no CRC
    bits.put(4, BITRATE_INDEX)?;
    bits.put(2, first.sample_rate_index)?;
    bits.put(1, 0)?; // padding
    bits.put(1, 0)?; // private
    bits.put(2, first.channel_mode)?;
    bits.put(2, first.mode_extension)?;
    bits.put(1, 1)?; // copyright
    bits.put(1, 1)?; // original
    bits.put(2, 0)?; // emphasis
    let channels = first.channels;
    bits.put(9, 0)?; // main_data_begin
    bits.put(if channels == 1 { 5 } else { 3 }, 0)?;
    for channel in 0..channels {
        bits.put(4, second.scfsi[channel])?;
    }
    for granule in [first, second] {
        for channel in 0..channels {
            bits.put(12, granule.main_data_size[channel])?;
            bits.put(32, granule.others_1[channel])?;
            bits.put(47 - 32, granule.others_2[channel])?;
        }
    }
    for granule in [first, second] {
        let total: usize = granule.main_data_size[..channels]
            .iter()
            .map(|&n| n as usize)
            .sum();
        bits.copy(&granule.data, granule.data_offset_bits, total)?;
    }
    Ok(())
}

/// What a splicer hands on: a rebuilt frame to decode, with how many of
/// its decoded samples a channel to drop first (the stream's starting
/// delay and the PCM blocks before it), or PCM samples to play as they
/// are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Frame {
        frame: Box<[u8; FRAME_BYTES]>,
        discard: usize,
    },
    Pcm(Vec<i16>),
}

/// EA-frames paired into standard frames across block boundaries, PCM
/// blocks passed through; the decoded samples to drop travel with the
/// frame they belong to, so a PCM block after a block's last frame counts
/// against the next.
#[derive(Clone, Debug, Default)]
pub struct Splicer {
    channels: usize,
    pending: Option<Granule>,
    /// Decoded samples to drop from the next frame, a channel: the start's
    /// delay and each PCM block's count since the last frame.
    discard: usize,
    started: bool,
    pub frames: u64,
    pub pcm_blocks: u64,
    pub pcm_samples: u64,
}

impl Splicer {
    pub fn new() -> Self {
        Splicer::default()
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Decoded samples a channel still to drop from the next frame.
    pub fn pending_discard(&self) -> usize {
        self.discard
    }

    /// One block's payload of EA-frames, each event handed to `sink`.
    pub fn push_block(
        &mut self,
        payload: &[u8],
        sink: &mut impl FnMut(Event),
    ) -> Result<(), Error> {
        if !self.started {
            self.started = true;
            self.discard += START_DISCARD;
        }
        let mut at = 0;
        // A block's length is a multiple of four: up to three bytes of
        // padding end it, which no EA-frame (five bytes at the least)
        // fits; the original's reader never reaches them, counting the
        // block's samples instead.
        while at + PADDING_LIMIT < payload.len() {
            let frame = match parse_frame(&payload[at..], self.channels) {
                // An all-zero header is a block's padding too.
                Err(Error::BadHeader) if payload[at..].iter().take(4).all(|&b| b == 0) => break,
                other => other?,
            };
            at += frame.bytes;
            if let Some(granule) = frame.granule {
                self.channels = granule.channels;
                match self.pending.take() {
                    Some(first) => {
                        let mut frame = Box::new([0u8; FRAME_BYTES]);
                        rebuild_frame(&first, &granule, &mut frame)?;
                        self.frames += 1;
                        sink(Event::Frame {
                            frame,
                            discard: std::mem::take(&mut self.discard),
                        });
                    }
                    None => {
                        if granule.granule_index != 0 {
                            return Err(Error::Mismatch);
                        }
                        self.pending = Some(granule);
                    }
                }
            }
            if let Some((_, samples)) = frame.pcm {
                let count = samples.len() / self.channels.max(1);
                self.pcm_blocks += 1;
                self.pcm_samples += count as u64;
                self.discard += count;
                sink(Event::Pcm(samples));
            }
        }
        Ok(())
    }
}

/// An `SCHl` stream's header: the `PT` patch's tags (a byte of key, a byte
/// of length, a big-endian value; `0xFC` to `0xFE` alone; `0xFF` the end),
/// of which the channels (`0x82`), the rate (`0x84`), the samples
/// (`0x85`) and the codec (`0xA0`) are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamHeader {
    pub channels: usize,
    pub sample_rate: u32,
    pub samples: usize,
    pub codec: u32,
    /// The header block's length, where the next block starts.
    pub bytes: usize,
}

/// The codec tag of EA Layer3 v1.
pub const CODEC_EALAYER3: u32 = 0x17;

pub fn stream_header(bytes: &[u8]) -> Option<StreamHeader> {
    if bytes.get(..4)? != b"SCHl" || bytes.get(8..10)? != b"PT" {
        return None;
    }
    let size = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
    let mut header = StreamHeader {
        bytes: size,
        ..Default::default()
    };
    let mut at = 12;
    while at < size {
        let tag = *bytes.get(at)?;
        if tag == 0xFF {
            break;
        }
        if (0xFC..=0xFE).contains(&tag) {
            at += 1;
            continue;
        }
        let length = usize::from(*bytes.get(at + 1)?);
        let value = bytes
            .get(at + 2..at + 2 + length)?
            .iter()
            .fold(0u32, |value, &b| (value << 8) | u32::from(b));
        match tag {
            0x82 => header.channels = value as usize,
            0x84 => header.sample_rate = value,
            0x85 => header.samples = value as usize,
            0xA0 => header.codec = value,
            _ => {}
        }
        at += 2 + length;
    }
    Some(header)
}

/// A block of the stream after its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// `SCCl`: how many data blocks follow.
    Count(u32),
    /// `SCDl`: its samples and where its EA-frames start and end within
    /// the stream's bytes.
    Data {
        samples: u32,
        payload: (usize, usize),
    },
    /// `SCEl`.
    End,
}

/// The block at `at` in `bytes`, and the next block's offset; `None` when
/// the bytes do not hold the whole block (read more) or hold no block.
pub fn block_at(bytes: &[u8], at: usize, channels: usize) -> Option<(Block, usize)> {
    let tag = bytes.get(at..at + 4)?;
    let length = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
    if length < 8 || at + length > bytes.len() {
        return None;
    }
    let block = match tag {
        b"SCCl" => Block::Count(u32::from_le_bytes(
            bytes.get(at + 8..at + 12)?.try_into().ok()?,
        )),
        b"SCDl" => {
            let samples = u32::from_le_bytes(bytes.get(at + 8..at + 12)?.try_into().ok()?);
            // The channels' offset words, the first the data's start past
            // them (vgmstream's `blocked_ea_schl.c`, the MPEG case).
            let table = at + 12;
            let first = u32::from_le_bytes(bytes.get(table..table + 4)?.try_into().ok()?) as usize;
            let start = table + 4 * channels + first;
            Block::Data {
                samples,
                payload: (start.min(at + length), at + length),
            }
        }
        b"SCEl" => Block::End,
        _ => return None,
    };
    Some((block, at + length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pcm_block_passes_through_and_counts_its_discard() {
        let mut block = vec![PCM_FLAG, 0, 47, 0, 2];
        block.extend_from_slice(&[0x12, 0x34, 0xFF, 0xFE, 0x00, 0x10, 0x80, 0x00]);
        let frame = parse_frame(&block, 2).unwrap();
        assert_eq!(frame.bytes, 13);
        assert_eq!(frame.pcm, Some((47, vec![0x1234, -2, 16, -32_768])));
        assert_eq!(parse_frame(&block, 0), Err(Error::ChannelsUnknown));
        let mut splicer = Splicer::new();
        splicer.channels = 2;
        let mut events = Vec::new();
        splicer
            .push_block(&block, &mut |event| events.push(event))
            .unwrap();
        assert_eq!(events, vec![Event::Pcm(vec![0x1234, -2, 16, -32_768])]);
        assert_eq!(splicer.pending_discard(), START_DISCARD + 2);
    }

    #[test]
    fn two_granules_rebuild_into_a_frame_the_decoder_accepts() {
        // Granule 0: header 0xE6 (MPEG-1, 32 kHz, joint stereo, M/S),
        // granule bit 0, then two channels' side info with 8 bits of main
        // data each: `part2_3_length` 8, the rest 0.
        let mut bits = Vec::<u8>::new();
        let mut push = |value: u64, n: usize| {
            for i in (0..n).rev() {
                bits.push(((value >> i) & 1) as u8);
            }
        };
        push(0x00, 8);
        push(0xE6, 8);
        push(0, 1);
        for _ in 0..2 {
            push(8, 12);
            push(0, 47);
        }
        push(0b1010_1010, 8);
        push(0b0101_0101, 8);
        while bits.len() % 8 != 0 {
            bits.push(0);
        }
        let mut first = vec![0u8; bits.len() / 8];
        for (i, bit) in bits.iter().enumerate() {
            first[i / 8] |= bit << (7 - i % 8);
        }
        // Granule 1: the same with the granule bit 1 and scfsi 0, 0.
        let mut bits = Vec::<u8>::new();
        let mut push = |value: u64, n: usize| {
            for i in (0..n).rev() {
                bits.push(((value >> i) & 1) as u8);
            }
        };
        push(0x00, 8);
        push(0xE6, 8);
        push(1, 1);
        push(0, 4);
        push(0, 4);
        for _ in 0..2 {
            push(8, 12);
            push(0, 47);
        }
        push(0b1111_0000, 8);
        push(0b0000_1111, 8);
        while bits.len() % 8 != 0 {
            bits.push(0);
        }
        let mut second = vec![0u8; bits.len() / 8];
        for (i, bit) in bits.iter().enumerate() {
            second[i / 8] |= bit << (7 - i % 8);
        }
        let mut payload = first.clone();
        payload.extend_from_slice(&second);
        let mut splicer = Splicer::new();
        let mut events = Vec::new();
        splicer
            .push_block(&payload, &mut |event| events.push(event))
            .unwrap();
        assert_eq!(events.len(), 1);
        let Event::Frame { frame, discard } = &events[0] else {
            panic!("a frame");
        };
        assert_eq!(*discard, START_DISCARD);
        let header = crate::mp3::parse_header(&frame[..]).unwrap();
        assert_eq!(header.bitrate_kbps, 256);
        assert_eq!(header.sample_rate, 32_000);
        assert_eq!(header.channel_mode, 1);
        assert_eq!(header.mode_extension, 2);
        assert_eq!(header.frame_bytes, FRAME_BYTES);
        // The main data follows the 32 bytes of side info: granule 0's
        // two channels' bytes, then granule 1's.
        assert_eq!(
            &frame[36..40],
            &[0b1010_1010, 0b0101_0101, 0b1111_0000, 0b0000_1111]
        );
        assert_eq!(splicer.pending_discard(), 0);
        assert_eq!(splicer.frames, 1);
        // Both the same granule index: refused.
        let mut doubled = first.clone();
        doubled.extend_from_slice(&first);
        let mut splicer = Splicer::new();
        assert_eq!(
            splicer.push_block(&doubled, &mut |_| {}),
            Err(Error::Mismatch)
        );
    }
}
