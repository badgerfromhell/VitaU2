//! One soundtrack stream read off the card and decoded (item 170, research note
//! N63; `REPORT-music.md` 1 and 5): the `SCHl` stream's blocks read a chunk
//! at a time from `MusicSFx.mus` inside `sdat.viv`, their EA-frames paired
//! and rewrapped by `ealayer3::Splicer`, each standard frame decoded by a
//! [`FrameDecoder`] (`mp3` in software, the Vita's codec engine on the
//! device), the PCM blocks spliced in and the decoder's delay dropped as
//! vgmstream does, the output cut at the header's sample count. The
//! decode's time is kept a stream, for the run log's measure of the
//! decoder's cost a second of music.

use crate::ealayer3::{self, Block, Event, Splicer, StreamHeader, FRAME_BYTES, FRAME_SAMPLES};
use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::time::Instant;

/// Bytes read from the card at a time: about 16 s of music
/// (`REPORT-music.md` 4, with the ~16 ms fixed cost of a read in mind).
pub const CHUNK: usize = 256 * 1024;

/// What decodes one rewrapped frame.
pub trait FrameDecoder {
    /// `frame` decoded into `out`, interleaved stereo; the samples a
    /// channel written.
    fn decode_frame(&mut self, frame: &[u8; FRAME_BYTES], out: &mut [i16])
        -> Result<usize, String>;
    /// The stream's state forgotten, for a new stream.
    fn reset(&mut self);
    /// Its name for the log.
    fn name(&self) -> &'static str;
    /// After a failed frame: on to a decoder that does not fail, if this
    /// one has one to fall back to (MIX G9: the codec engine to software);
    /// whether it moved.
    fn fall_back(&mut self) -> bool {
        false
    }
}

impl FrameDecoder for crate::mp3::Decoder {
    fn decode_frame(
        &mut self,
        frame: &[u8; FRAME_BYTES],
        out: &mut [i16],
    ) -> Result<usize, String> {
        let header = self
            .decode(&frame[..], out)
            .map_err(|error| format!("{error:?}"))?;
        if header.channels != 2 {
            return Err(format!("{} channels", header.channels));
        }
        Ok(crate::mp3::SAMPLES_PER_FRAME)
    }

    fn reset(&mut self) {
        crate::mp3::Decoder::reset(self);
    }

    fn name(&self) -> &'static str {
        "software"
    }
}

/// Where the stream's bytes come from.
pub trait Source {
    /// Up to `buf.len()` bytes at `offset`; fewer at the end.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize>;
}

impl Source for std::fs::File {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        self.seek(SeekFrom::Start(offset))?;
        let mut got = 0;
        while got < buf.len() {
            match self.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(got)
    }
}

impl Source for &[u8] {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        let start = (offset as usize).min(self.len());
        let n = buf.len().min(self.len() - start);
        buf[..n].copy_from_slice(&self[start..start + n]);
        Ok(n)
    }
}

/// The stream's counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub frames: u64,
    pub pcm_blocks: u64,
    pub reads: u64,
    pub bytes_read: u64,
    /// Time in the frame decoder, microseconds.
    pub decode_us: u64,
    /// Time reading the card, microseconds.
    pub read_us: u64,
    /// Samples a channel handed out.
    pub samples_out: u64,
    pub errors: u32,
    /// Moves to the fallback decoder after a failed frame (MIX G9).
    pub fallbacks: u32,
}

impl Stats {
    /// The decoder's milliseconds a second of music handed out.
    pub fn decode_ms_per_second(&self, rate: u32) -> f32 {
        if self.samples_out == 0 {
            return 0.0;
        }
        let seconds = self.samples_out as f64 / f64::from(rate.max(1));
        (self.decode_us as f64 / 1000.0 / seconds) as f32
    }
}

/// A stream being decoded.
pub struct Stream<S: Source, D: FrameDecoder> {
    source: S,
    pub decoder: D,
    pub header: StreamHeader,
    /// The stream's first byte in the source, and the byte past its last
    /// (the next stream's start, or the file's end).
    base: u64,
    limit: u64,
    /// The bytes read ahead: `buffer[0]` is at `buffer_at` in the source.
    buffer: Vec<u8>,
    buffer_at: u64,
    /// How far into `buffer` the blocks have been taken.
    parsed: usize,
    /// No more bytes past the buffer.
    exhausted: bool,
    splicer: Splicer,
    /// A PCM block's samples since the last frame, interleaved.
    prefetched: Vec<i16>,
    /// Decoded samples still to drop past the last frame.
    carry: usize,
    /// Decoded samples waiting, interleaved.
    pending: VecDeque<i16>,
    frame_out: Vec<i16>,
    /// Samples a channel handed out so far.
    produced: usize,
    finished: bool,
    pub stats: Stats,
}

impl<S: Source, D: FrameDecoder> Stream<S, D> {
    /// The stream at `base` in `source`, its header read; `limit` bounds
    /// the read.
    pub fn open(mut source: S, decoder: D, base: u64, limit: u64) -> Result<Self, String> {
        let mut head = [0u8; 64];
        let got = source
            .read_at(base, &mut head)
            .map_err(|error| format!("read at {base}: {error}"))?;
        let header = ealayer3::stream_header(&head[..got]).ok_or("no SCHl header")?;
        if header.codec != ealayer3::CODEC_EALAYER3 {
            return Err(format!("codec 0x{:X}, not EA Layer3", header.codec));
        }
        if header.channels != 2 {
            return Err(format!("{} channels, not stereo", header.channels));
        }
        Ok(Stream {
            source,
            decoder,
            header,
            base,
            limit,
            buffer: Vec::with_capacity(CHUNK + 4096),
            // The blocks start past the header.
            buffer_at: base + header.bytes as u64,
            parsed: 0,
            exhausted: false,
            splicer: Splicer::new(),
            prefetched: Vec::new(),
            carry: 0,
            pending: VecDeque::with_capacity(4 * FRAME_SAMPLES),
            frame_out: vec![0i16; 2 * FRAME_SAMPLES],
            produced: 0,
            finished: false,
            stats: Stats::default(),
        })
    }

    pub fn decoder_name(&self) -> &'static str {
        self.decoder.name()
    }

    /// Every sample handed out.
    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Samples a channel handed out so far.
    pub fn position(&self) -> usize {
        self.produced
    }

    /// More bytes into the buffer; false when the source has no more.
    fn read_more(&mut self) -> Result<bool, String> {
        if self.exhausted {
            return Ok(false);
        }
        self.buffer.drain(..self.parsed);
        self.buffer_at += self.parsed as u64;
        self.parsed = 0;
        let end = self.buffer_at + self.buffer.len() as u64;
        let room = (self.limit.saturating_sub(end) as usize).min(CHUNK);
        if room == 0 {
            self.exhausted = true;
            return Ok(false);
        }
        let old = self.buffer.len();
        self.buffer.resize(old + room, 0);
        let started = Instant::now();
        let got = self
            .source
            .read_at(end, &mut self.buffer[old..])
            .map_err(|error| format!("read at {end}: {error}"))?;
        self.stats.read_us += started.elapsed().as_micros() as u64;
        self.stats.reads += 1;
        self.stats.bytes_read += got as u64;
        self.buffer.truncate(old + got);
        if got == 0 {
            self.exhausted = true;
        }
        Ok(got > 0)
    }

    /// The next data block's payload range in the buffer, reading as
    /// needed; `None` at the stream's end.
    fn next_block(&mut self) -> Result<Option<(usize, usize)>, String> {
        loop {
            match ealayer3::block_at(&self.buffer, self.parsed, self.header.channels) {
                Some((Block::Data { payload, .. }, next)) => {
                    self.parsed = next;
                    return Ok(Some(payload));
                }
                Some((Block::Count(_), next)) => self.parsed = next,
                Some((Block::End, _)) => return Ok(None),
                None => {
                    if !self.read_more()? {
                        return Ok(None);
                    }
                }
            }
        }
    }

    /// One block decoded into `pending`; false at the stream's end.
    fn decode_block(&mut self) -> Result<bool, String> {
        let Some((start, end)) = self.next_block()? else {
            return Ok(false);
        };
        let payload = self.buffer[start..end].to_vec();
        let mut events = Vec::new();
        self.splicer
            .push_block(&payload, &mut |event| events.push(event))
            .map_err(|error| format!("block at {}: {error:?}", self.buffer_at + start as u64))?;
        for event in events {
            match event {
                // A PCM block's samples go before the next frame's, and
                // that frame's discard (which the block raised by its own
                // count) is taken from the two together, as vgmstream's
                // sample buffer has it: the block is a prefetch of what the
                // frame decodes to, and the decode runs on unbroken.
                Event::Pcm(samples) => {
                    self.stats.pcm_blocks += 1;
                    self.prefetched.extend(samples);
                }
                Event::Frame { frame, discard } => {
                    let started = Instant::now();
                    let result = self.decoder.decode_frame(&frame, &mut self.frame_out);
                    self.stats.decode_us += started.elapsed().as_micros() as u64;
                    self.stats.frames += 1;
                    let samples = match result {
                        Ok(samples) => samples,
                        Err(_) => {
                            // Silence for the frame, never the last one
                            // again (a 36 ms buzz to the song's end until
                            // 2026-10-20), and the fallback decoder from
                            // the next frame: the rewrap starts every frame
                            // at main_data_begin 0 (`ealayer3`), so nothing
                            // before it is needed (MIX G9).
                            self.stats.errors += 1;
                            self.frame_out[..2 * FRAME_SAMPLES].fill(0);
                            if self.decoder.fall_back() {
                                self.stats.fallbacks += 1;
                            }
                            FRAME_SAMPLES
                        }
                    };
                    // The delay and the PCM blocks' counts dropped from the
                    // prefetched samples and then the decoded ones; what a
                    // frame cannot cover carries to the next.
                    let mut discard = self.carry + discard;
                    let prefetched = self.prefetched.len() / 2;
                    let from_prefetch = discard.min(prefetched);
                    self.pending
                        .extend(self.prefetched.drain(..).skip(2 * from_prefetch));
                    discard -= from_prefetch;
                    let now = discard.min(samples);
                    self.carry = discard - now;
                    let kept = &self.frame_out[2 * now..2 * samples];
                    self.pending.extend(kept.iter().copied());
                }
            }
        }
        Ok(true)
    }

    /// Up to `want` samples a channel appended to `out`, interleaved
    /// stereo; fewer at the end of the stream. The count appended.
    pub fn fill(&mut self, out: &mut Vec<i16>, want: usize) -> Result<usize, String> {
        let mut given = 0;
        while given < want && !self.finished {
            if self.pending.len() < 2 {
                if !self.decode_block()? {
                    self.finished = true;
                    break;
                }
                continue;
            }
            let left = self.header.samples.saturating_sub(self.produced);
            if left == 0 {
                self.finished = true;
                break;
            }
            let take = (self.pending.len() / 2).min(want - given).min(left);
            for _ in 0..2 * take {
                out.push(self.pending.pop_front().unwrap_or(0));
            }
            given += take;
            self.produced += take;
            if self.produced >= self.header.samples {
                self.finished = true;
            }
        }
        self.stats.samples_out += given as u64;
        Ok(given)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music_map;

    /// MIX G9: a decoder that fails a frame gives silence for it, never
    /// the frame before again, and the stream moves to the fallback
    /// decoder for the frames after.
    #[test]
    fn a_failed_frame_is_silence_and_falls_back() {
        struct Flaky {
            inner: crate::mp3::Decoder,
            frames: u32,
            fell: bool,
        }
        impl FrameDecoder for Flaky {
            fn decode_frame(
                &mut self,
                frame: &[u8; FRAME_BYTES],
                out: &mut [i16],
            ) -> Result<usize, String> {
                self.frames += 1;
                if !self.fell && self.frames % 3 == 0 {
                    out[..2 * FRAME_SAMPLES].fill(12_345);
                    return Err("refused".into());
                }
                self.inner.decode_frame(frame, out)
            }
            fn reset(&mut self) {
                self.inner.reset();
            }
            fn name(&self) -> &'static str {
                "flaky"
            }
            fn fall_back(&mut self) -> bool {
                let moved = !self.fell;
                self.fell = true;
                moved
            }
        }
        let Some(path) = ["../nfsu2/SDATA/sdat.viv"]
            .into_iter()
            .find(|path| std::path::Path::new(path).exists())
        else {
            return;
        };
        let (source, mus, map) = music_map::open(path).unwrap();
        let (base, limit) = music_map::stream_bounds(&mus, &map, 0).unwrap();
        let decoder = Flaky {
            inner: crate::mp3::Decoder::new(),
            frames: 0,
            fell: false,
        };
        let mut stream = Stream::open(source, decoder, base, limit).unwrap();
        let mut out = Vec::new();
        stream.fill(&mut out, 40 * FRAME_SAMPLES).unwrap();
        assert_eq!(
            stream.stats.errors, 1,
            "one frame failed, then the fallback"
        );
        assert_eq!(stream.stats.fallbacks, 1);
        assert!(
            !out.contains(&12_345),
            "the failed frame's output is never played"
        );
        assert!(out.iter().any(|&s| s != 0), "the song plays on");
    }
}
