//! Does the Vita's hardware path play the same sound as the port's software
//! path? (ours: item 170, MIX G6 and the push's ruling 40). Two decodes of
//! one sound compared sample by sample: their lag, their error, a channel
//! swap and their gain, each against a gate a correct decoder passes.
//!
//! - **The soundtrack**: the first song's first [`MP3_CHECK_FRAMES`] frames
//!   (`music_map` stream 0, vgmstream's song 1) through the codec engine and
//!   through the port's `mp3`. Run once a run before the music thread's first
//!   song on the codec engine, where a FAIL moves the music to software for
//!   the run, and on a Developer row, which only reports.
//! - **The cooked movies**: each one's AAC on the codec engine against its
//!   VP6's own sound (the original's EA-R3, `0x734BF4`), stepped to 48 kHz
//!   as the player steps it ([`linear_48k`]).
//!
//! The original has neither: it decodes the soundtrack's EALayer3 in
//! software with EA's own MP3 decoder (REPORT-music 1), and plays a movie's
//! sound from the VP6's `SCDl` blocks (`0x7229AB`, `0x465390`). The codec
//! engine, the AAC cook and this check are the port's.
//!
//! The gates were measured on the host (the push's group 35): two
//! full-accuracy MP3 decoders sit within about one LSB, so over the song's
//! window ffmpeg's float decoder is 93.2 dB from the port's, its fixed-point
//! one 66.4 dB and vgmstream's mpg123 62.9 dB, all at lag 0 and within
//! 0.003 dB. The cooked AAC sits 18.5 dB (StreetXTut) to 30.4 dB (Scene05)
//! from its VP6 over 128 frames, within 0.08 dB. A one-sample lag gives
//! 18 dB, swapped channels -3 dB, a +0.1 dB gain error 38.7 dB.

use crate::ealayer3::FRAME_SAMPLES;
use crate::movie_stream::AacDecoder;
use crate::music_decode::{FrameDecoder, Stats, Stream};
use std::fmt::Write;
use std::time::Instant;

/// The block the lag is searched over: the loudest of these among the
/// window's (about 0.26 s at 32 kHz).
pub const LAG_SPAN: usize = 8192;

/// Under this the lag block is silence, which ties at every lag and would
/// read as lag 0 (Suburban opens at -85 dBFS, Scene05 at -55, StreetXTut at
/// -54 over their first 0.1 s); a block for the worst frame too.
pub const QUIET_DBFS: f64 = -60.0;

/// Full scale for a 16-bit sample.
const FULL: f64 = 32768.0;

/// The rate the player steps a movie's sound to: main.rs's
/// `MOVIE_SOUND_RATE`, the port's movie output.
pub const OUT_RATE: u32 = 48_000;

/// What a decode must reach: its SNR at lag 0 and its gain within this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub snr_db: f64,
    pub gain_db: f64,
}

/// The soundtrack's gate: 22 dB under the least accurate decoder measured on
/// the song's window (mpg123, 62.9 dB), so a correct independent decoder
/// passes; a +0.1 dB gain error (38.7 dB), any lag and a swap fail. G6's
/// "about 60 dB" would leave under 3 dB to mpg123.
pub const MP3_GATE: Gate = Gate {
    snr_db: 40.0,
    gain_db: 0.1,
};

/// The cooked movies' gate: 6 dB under the lowest movie (18.5 dB), the gain
/// six times the widest measured (0.08 dB). ffmpeg's float and fixed-point
/// AAC decoders agree at 84 to 92 dB, so a correct codec engine lands in the
/// band the host measured.
pub const AAC_GATE: Gate = Gate {
    snr_db: 12.0,
    gain_db: 0.5,
};

/// The soundtrack stream the check decodes: the first song.
pub const MP3_CHECK_STREAM: usize = 0;

/// The song's frames the check decodes: 73,728 a channel, 2.3 s at 32 kHz,
/// one 256 KiB read each.
pub const MP3_CHECK_FRAMES: usize = 64;

/// The cooked movies' frames the check compares: 131,072 a channel at
/// 48 kHz, 2.73 s, after the priming.
pub const AAC_CHECK_FRAMES: usize = 128;

/// An AAC frame's samples a channel (`movie_mvh::AAC_FRAME`).
pub const AAC_FRAME: usize = crate::movie_mvh::AAC_FRAME as usize;

/// Two decodes compared over the reference's frames.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    /// The reference's frames, and the test's.
    pub frames: usize,
    pub test_frames: usize,
    /// The test is shorter than the reference, or the reference has no lag
    /// block (under `2 * max_lag + LAG_SPAN` frames). The measures below are
    /// then over the frames the two share.
    pub short: bool,
    /// Test frame `i` matches reference frame `i + lag`: positive, the test
    /// is early. `None` with no lag block or a quiet one.
    pub lag: Option<i32>,
    /// The lag block's level, `None` with no block.
    pub lag_block_dbfs: Option<f64>,
    /// At lag 0, over both channels: the reference against the error,
    /// [`f64::INFINITY`] when the two are equal.
    pub snr_db: f64,
    /// The same with the test's channels exchanged.
    pub swapped_db: f64,
    /// `20 log10(Σt·r / Σr²)`; NaN when `Σt·r <= 0`.
    pub gain_db: f64,
    /// The largest difference of a sample, logged and never gated: a correct
    /// decoder differs by tens of LSB in loud passages.
    pub max_diff: i32,
    /// The reference's mean square over both channels.
    pub level_dbfs: f64,
    /// The block with the lowest SNR among those at or above [`QUIET_DBFS`],
    /// and its SNR.
    pub worst_block: Option<(usize, f64)>,
}

/// `10 log10(signal / noise)`, infinite when the noise is nothing.
fn ratio_db(signal: f64, noise: f64) -> f64 {
    if noise == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (signal / noise).log10()
    }
}

/// A mono sum's energy as a level: `10 log10(Σ((L+R)/2)² / (frames · 32768²))`.
fn mono_dbfs(energy: i64, frames: usize) -> f64 {
    10.0 * (energy as f64 / 4.0 / (frames as f64 * FULL * FULL)).log10()
}

/// The lag of `test` against `reference` (both `n` frames of mono sums,
/// `L + R`) over the loudest [`LAG_SPAN`] block among those stepping by it
/// from `max_lag` that end at or before `n - max_lag`; lags 0, -1, +1, -2, ...
/// out to `max_lag`, the first strict minimum of the squared error. The
/// lag and the block's level; no block, `(None, None)`.
fn find_lag(reference: &[i32], test: &[i32], max_lag: usize) -> (Option<i32>, Option<f64>) {
    let n = reference.len().min(test.len());
    let mut loudest: Option<(usize, i64)> = None;
    let mut start = max_lag;
    while start + LAG_SPAN + max_lag <= n {
        let energy: i64 = reference[start..start + LAG_SPAN]
            .iter()
            .map(|&v| i64::from(v) * i64::from(v))
            .sum();
        if loudest.map_or(true, |(_, most)| energy > most) {
            loudest = Some((start, energy));
        }
        start += LAG_SPAN;
    }
    let Some((start, energy)) = loudest else {
        return (None, None);
    };
    let level = mono_dbfs(energy, LAG_SPAN);
    if !(level >= QUIET_DBFS) {
        return (None, Some(level));
    }
    let test = &test[start..start + LAG_SPAN];
    let mut best: Option<(i64, i32)> = None;
    let lags = std::iter::once(0i32)
        .chain((1..=max_lag as i32).flat_map(|distance| [-distance, distance]));
    for lag in lags {
        let from = (start as isize + lag as isize) as usize;
        let shifted = &reference[from..from + LAG_SPAN];
        let mut error = 0i64;
        let bound = best.map_or(i64::MAX, |(least, _)| least);
        // Stopped once past the best: it can no longer be a strict
        // minimum, so the answer is the full search's.
        for (chunk_t, chunk_r) in test.chunks(256).zip(shifted.chunks(256)) {
            for (&t, &r) in chunk_t.iter().zip(chunk_r) {
                let d = i64::from(t - r);
                error += d * d;
            }
            if error >= bound {
                break;
            }
        }
        if error < bound {
            best = Some((error, lag));
        }
    }
    (best.map(|(_, lag)| lag), Some(level))
}

/// `test` against `reference`, both interleaved stereo, over the
/// reference's frames: the lag searched to `max_lag` frames each way, the
/// worst frame over blocks of `block` frames.
pub fn compare(reference: &[i16], test: &[i16], max_lag: usize, block: usize) -> Comparison {
    let frames = reference.len() / 2;
    let test_frames = test.len() / 2;
    let n = frames.min(test_frames);
    let short = test_frames < frames || frames < 2 * max_lag + LAG_SPAN;
    let reference = &reference[..2 * n];
    let test = &test[..2 * n];
    let mono = |samples: &[i16]| -> Vec<i32> {
        samples
            .chunks_exact(2)
            .map(|pair| i32::from(pair[0]) + i32::from(pair[1]))
            .collect()
    };
    let (lag, lag_block_dbfs) = find_lag(&mono(reference), &mono(test), max_lag);
    // At lag 0. Integer sums in f64 are exact well past these windows.
    let sums = |reference: &[i16], test: &[i16]| {
        let (mut signal, mut noise, mut swapped, mut cross) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut mono_energy = 0i64;
        let mut max_diff = 0i32;
        for (r, t) in reference.chunks_exact(2).zip(test.chunks_exact(2)) {
            let (rl, rr) = (i32::from(r[0]), i32::from(r[1]));
            let (tl, tr) = (i32::from(t[0]), i32::from(t[1]));
            let sq = |v: i32| f64::from(v) * f64::from(v);
            signal += sq(rl) + sq(rr);
            noise += sq(tl - rl) + sq(tr - rr);
            swapped += sq(tr - rl) + sq(tl - rr);
            cross += f64::from(tl) * f64::from(rl) + f64::from(tr) * f64::from(rr);
            mono_energy += i64::from(rl + rr) * i64::from(rl + rr);
            max_diff = max_diff.max((tl - rl).abs()).max((tr - rr).abs());
        }
        (signal, noise, swapped, cross, mono_energy, max_diff)
    };
    let (signal, noise, swapped, cross, _, max_diff) = sums(reference, test);
    let mut worst_block: Option<(usize, f64)> = None;
    if block > 0 {
        for (index, (r, t)) in reference
            .chunks_exact(2 * block)
            .zip(test.chunks_exact(2 * block))
            .enumerate()
        {
            let (signal, noise, _, _, mono_energy, _) = sums(r, t);
            if !(mono_dbfs(mono_energy, block) >= QUIET_DBFS) {
                continue;
            }
            let snr = ratio_db(signal, noise);
            if worst_block.map_or(true, |(_, least)| snr < least) {
                worst_block = Some((index, snr));
            }
        }
    }
    Comparison {
        frames,
        test_frames,
        short,
        lag,
        lag_block_dbfs,
        snr_db: ratio_db(signal, noise),
        swapped_db: ratio_db(signal, swapped),
        gain_db: if cross > 0.0 && signal > 0.0 {
            20.0 * (cross / signal).log10()
        } else {
            f64::NAN
        },
        max_diff,
        level_dbfs: 10.0 * (signal / (2.0 * n as f64 * FULL * FULL)).log10(),
        worst_block,
    }
}

impl Comparison {
    /// What fails `gate`, in this order: "short", "quiet" (no lag), "lag"
    /// (not 0), "channels" (the swapped pairing strictly above the straight
    /// one: identical channels tie, and a perfect decode of them passes),
    /// "gain" (a NaN fails), "snr". None, a pass.
    pub fn faults(&self, gate: &Gate) -> Vec<&'static str> {
        let mut faults = Vec::new();
        if self.short {
            faults.push("short");
        }
        if self.lag.is_none() {
            faults.push("quiet");
        }
        if self.lag != Some(0) {
            faults.push("lag");
        }
        if self.swapped_db > self.snr_db {
            faults.push("channels");
        }
        if !(self.gain_db.abs() <= gate.gain_db) {
            faults.push("gain");
        }
        if !(self.snr_db >= gate.snr_db) {
            faults.push("snr");
        }
        faults
    }

    /// The run log's measures: "lag 0, 72.4 dB (swapped -3.0), gain +0.00
    /// dB, max diff 3, worst frame 12 at 66.0 dB, level -29.9 dBFS".
    pub fn summary(&self) -> String {
        let mut text = String::new();
        if self.short {
            let _ = write!(
                text,
                "short ({} of {} frames), ",
                self.test_frames, self.frames
            );
        }
        match (self.lag, self.lag_block_dbfs) {
            (Some(0), _) => text.push_str("lag 0"),
            (Some(lag), _) if lag > 0 => {
                let _ = write!(text, "lag +{lag} (the codec engine early)");
            }
            (Some(lag), _) => {
                let _ = write!(text, "lag {lag} (the codec engine late)");
            }
            (None, Some(level)) => {
                let _ = write!(text, "quiet ({level:.1} dBFS)");
            }
            (None, None) => text.push_str("no lag block"),
        }
        let db = |value: f64, unit: &str| {
            if value == f64::INFINITY {
                "exact".to_string()
            } else {
                format!("{value:.1}{unit}")
            }
        };
        let _ = write!(
            text,
            ", {} (swapped {})",
            db(self.snr_db, " dB"),
            db(self.swapped_db, "")
        );
        if self.gain_db.is_nan() {
            text.push_str(", gain none");
        } else {
            let _ = write!(text, ", gain {:+.2} dB", self.gain_db);
        }
        let _ = write!(text, ", max diff {}", self.max_diff);
        match self.worst_block {
            Some((index, snr)) if snr == f64::INFINITY => {
                let _ = write!(text, ", worst frame {index} exact");
            }
            Some((index, snr)) => {
                let _ = write!(text, ", worst frame {index} at {snr:.1} dB");
            }
            None => {
                let _ = write!(text, ", no frame over {QUIET_DBFS:.0} dBFS");
            }
        }
        let _ = write!(text, ", level {:.1} dBFS", self.level_dbfs);
        text
    }
}

/// "pass", or "FAIL (lag, channels)".
pub fn verdict(faults: &[&str]) -> String {
    if faults.is_empty() {
        "pass".to_string()
    } else {
        format!("FAIL ({})", faults.join(", "))
    }
}

/// `source` (interleaved stereo at `rate`) stepped to 48 kHz as the player
/// plays the VP6's sound (`movie_stream::Stream::fill` at level 1): the
/// position from 0 by `rate / 48000`, each sample `a + (b - a) * frac` in
/// f64, clamped and cast; `frames` frames, or fewer where the index's
/// successor passes the source's end.
pub fn linear_48k(source: &[i16], rate: u32, frames: usize) -> Vec<i16> {
    let step = f64::from(rate) / f64::from(OUT_RATE);
    let have = source.len() / 2;
    let mut out = Vec::with_capacity(2 * frames);
    let mut position = 0.0f64;
    for _ in 0..frames {
        let index = position as usize;
        if index + 1 >= have {
            break;
        }
        let frac = position - index as f64;
        for channel in 0..2 {
            let a = f64::from(source[2 * index + channel]);
            let b = f64::from(source[2 * (index + 1) + channel]);
            out.push((a + (b - a) * frac).clamp(-32768.0, 32767.0) as i16);
        }
        position += step;
    }
    out
}

/// The source frames [`linear_48k`] needs for `frames` at 48 kHz from
/// `rate`: `ceil(frames * rate / 48000) + 2` (87,384 at 32 kHz for 131,072).
pub fn source_frames(frames: usize, rate: u32) -> usize {
    let wanted = frames as u64 * u64::from(rate);
    wanted.div_ceil(u64::from(OUT_RATE)) as usize + 2
}

/// The song's check: its verdict and the run log's line.
#[derive(Clone, Debug, PartialEq)]
pub struct Mp3Check {
    pub pass: bool,
    pub line: String,
    pub comparison: Comparison,
    pub faults: Vec<&'static str>,
}

/// The first [`MP3_CHECK_FRAMES`] frames of the stream at `base..limit` in
/// `path`, through `decoder` in a stream of its own. The stream is built on
/// the stack whether boxed or not (an `mp3::Decoder` is about 15 KB inline):
/// the check's depth is [`SONG_CHECK_STACK`]'s.
fn song_head<D: FrameDecoder>(
    path: &str,
    base: u64,
    limit: u64,
    decoder: D,
) -> Result<(Vec<i16>, Stats, &'static str), String> {
    let want = MP3_CHECK_FRAMES * FRAME_SAMPLES;
    let file = std::fs::File::open(path).map_err(|error| format!("{path}: {error}"))?;
    let mut stream = Stream::open(file, decoder, base, limit)?;
    let mut out = Vec::with_capacity(2 * want);
    stream.fill(&mut out, want)?;
    Ok((out, stream.stats, stream.decoder_name()))
}

/// A decoder's milliseconds a frame.
fn ms_a_frame(stats: &Stats) -> f64 {
    stats.decode_us as f64 / 1000.0 / stats.frames.max(1) as f64
}

/// The first song through `test` (the codec engine on the device) and
/// through the port's `mp3`, each in its own `music_decode::Stream` over its
/// own file at the same bounds, so the stream's discard (1105) and splice
/// apply to both and a decoder with another delay shows as a lag. `test`
/// is the bare decoder: never one that falls back to software, or the check
/// would compare software with itself; a frame it fails stays silence and
/// counts as an error, "errors" then the first fault. The line: "stream 0,
/// 64 frames: pass; <summary>; codec engine 0.21 ms a frame, 0 errors;
/// software 1.05 ms a frame". Deep: the device runs it through
/// [`song_check_apart`].
pub fn song_check<D: FrameDecoder>(
    path: &str,
    base: u64,
    limit: u64,
    test: D,
) -> Result<Mp3Check, String> {
    let (tested, test_stats, test_name) = song_head(path, base, limit, test)?;
    let (reference, reference_stats, reference_name) =
        song_head(path, base, limit, crate::mp3::Decoder::new())?;
    let comparison = compare(&reference, &tested, FRAME_SAMPLES, FRAME_SAMPLES);
    let mut faults = comparison.faults(&MP3_GATE);
    if test_stats.errors > 0 {
        faults.insert(0, "errors");
    }
    let line = format!(
        "stream {MP3_CHECK_STREAM}, {MP3_CHECK_FRAMES} frames: {}; {}; {test_name} {:.2} ms a frame, {} errors; {reference_name} {:.2} ms a frame",
        verdict(&faults),
        comparison.summary(),
        ms_a_frame(&test_stats),
        test_stats.errors,
        ms_a_frame(&reference_stats),
    );
    Ok(Mp3Check {
        pass: faults.is_empty(),
        line,
        comparison,
        faults,
    })
}

/// The stack [`song_check_apart`] gives the check's thread (ours). On the
/// Vita [`song_check`]'s own frame is 86.8 KB, both streams and their fills
/// inlined into it, and on a default boot the software decoder's first frame
/// under it builds the `mp3` tables (`Decoder::decode` 5.1 KB, the synthesis
/// table's init 20.5 KB): about 114 KB from the thread's entry, by the
/// eboot's prologues. Run on the music thread's own 192 KiB, under its
/// loop's 87.6 KB frame, the check reached about 201 KB and wrote past the
/// stack's bottom before the first song (the push's group 35 review, at
/// `9e83ad6`).
pub const SONG_CHECK_STACK: usize = 256 * 1024;

/// [`song_check`] on a thread of its own with [`SONG_CHECK_STACK`], joined,
/// so its depth is the same whichever thread asks: the music thread before
/// its first song, or the main thread's Developer row under `main`'s own
/// 167 KB frame. `make` runs first on that thread and gives the decoder
/// under test, which is then made, used and dropped there and need not be
/// `Send`; a refusal from it is the check's.
pub fn song_check_apart<D, M>(
    path: &str,
    base: u64,
    limit: u64,
    make: M,
) -> Result<Mp3Check, String>
where
    D: FrameDecoder,
    M: FnOnce() -> Result<D, String> + Send + 'static,
{
    let path = path.to_string();
    std::thread::Builder::new()
        .name("mp3_check".into())
        .stack_size(SONG_CHECK_STACK)
        .spawn(move || song_check(&path, base, limit, make()?))
        .map_err(|error| format!("the check's thread: {error}"))?
        .join()
        .map_err(|_| "the check's thread panicked".to_string())?
}

/// A cooked movie's sound from its start as the player decodes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AacHead {
    /// Interleaved stereo, the priming dropped.
    pub samples: Vec<i16>,
    /// ADTS frames given to the decoder, and those it refused.
    pub decoded: u32,
    pub errors: u32,
    pub decode_us: u64,
}

impl AacHead {
    /// The decoder's milliseconds a frame.
    pub fn ms_a_frame(&self) -> f64 {
        self.decode_us as f64 / 1000.0 / f64::from(self.decoded.max(1))
    }
}

/// `sound`'s ADTS frames through `decoder` until `frames` frames a channel
/// remain past the first `priming`, exactly as `movie_stream`'s cooked
/// reader drops them, a refused frame a frame's silence as the player plays
/// it (`movie_stream::decode_sound_frame`).
pub fn aac_head<D: AacDecoder>(
    sound: &[Vec<u8>],
    decoder: &mut D,
    priming: usize,
    frames: usize,
) -> AacHead {
    let mut head = AacHead {
        samples: Vec::with_capacity(2 * frames + 2 * AAC_FRAME),
        ..AacHead::default()
    };
    let mut pcm = Vec::with_capacity(2 * AAC_FRAME);
    let mut priming_left = priming;
    for frame in sound {
        if head.samples.len() >= 2 * frames {
            break;
        }
        let started = Instant::now();
        let decoded = crate::movie_stream::decode_sound_frame(decoder, frame, 2, &mut pcm);
        head.decode_us += started.elapsed().as_micros() as u64;
        head.decoded += 1;
        if !decoded {
            head.errors += 1;
        }
        let got = pcm.len() / 2;
        let dropped = priming_left.min(got);
        priming_left -= dropped;
        head.samples.extend_from_slice(&pcm[2 * dropped..2 * got]);
    }
    head.samples.truncate(2 * frames);
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise (an LCG) a channel, the two channels different:
    /// uniform within `amplitude`. Not tones: a periodic sound ties at its
    /// period's lags.
    fn noise(frames: usize, amplitude: f64, seed: u32) -> Vec<i16> {
        let mut state = [seed, seed ^ 0x9E37_79B9];
        let mut out = Vec::with_capacity(2 * frames);
        for _ in 0..frames {
            for lane in &mut state {
                *lane = lane.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let unit = f64::from((*lane >> 8) as i32 - (1 << 23)) / f64::from(1 << 23);
                out.push((unit * amplitude).round() as i16);
            }
        }
        out
    }

    /// The amplitude of uniform noise at `dbfs` over both channels.
    fn amplitude(dbfs: f64) -> f64 {
        FULL * 10f64.powf(dbfs / 20.0) * 3f64.sqrt()
    }

    const FRAMES: usize = 32_768;
    const MARGIN: usize = 2048;

    /// The reference, `FRAMES` frames at -20 dBFS with `MARGIN` either side,
    /// and the frames `offset` from it (negative, the test late).
    fn shifted(offset: isize) -> (Vec<i16>, Vec<i16>) {
        let base = noise(FRAMES + 2 * MARGIN, amplitude(-20.0), 7);
        let at = |from: isize| {
            let from = (MARGIN as isize + from) as usize;
            base[2 * from..2 * (from + FRAMES)].to_vec()
        };
        (at(0), at(offset))
    }

    fn swap(samples: &[i16]) -> Vec<i16> {
        samples
            .chunks_exact(2)
            .flat_map(|pair| [pair[1], pair[0]])
            .collect()
    }

    /// A sound against itself: lag 0, exact, no gain, no difference, and
    /// both gates passed; one with its channels equal too ("channels" is
    /// strict).
    #[test]
    fn a_sound_against_itself_passes() {
        let (reference, _) = shifted(0);
        let same = compare(&reference, &reference, FRAME_SAMPLES, FRAME_SAMPLES);
        assert_eq!(same.lag, Some(0));
        assert_eq!(same.snr_db, f64::INFINITY);
        assert_eq!(same.gain_db, 0.0);
        assert_eq!(same.max_diff, 0);
        assert!(!same.short);
        assert!((same.level_dbfs + 20.0).abs() < 0.2, "{}", same.level_dbfs);
        assert!(same.faults(&MP3_GATE).is_empty(), "{:?}", same);
        assert!(same.faults(&AAC_GATE).is_empty());
        assert!(same.summary().starts_with("lag 0, exact (swapped "));
        let mono: Vec<i16> = reference
            .chunks_exact(2)
            .flat_map(|pair| [pair[0], pair[0]])
            .collect();
        let both = compare(&mono, &mono, FRAME_SAMPLES, FRAME_SAMPLES);
        assert_eq!(both.swapped_db, f64::INFINITY);
        assert!(both.faults(&MP3_GATE).is_empty(), "{:?}", both);
    }

    /// The lag's sign: test frame `i` against reference frame `i + lag`. A
    /// test a frame late (1152), 529 late and 1024 early, each failing.
    #[test]
    fn a_lag_is_found_with_its_sense() {
        for (offset, lag) in [(-1152, -1152), (-529, -529), (1024, 1024)] {
            let (reference, test) = shifted(offset);
            let comparison = compare(&reference, &test, FRAME_SAMPLES, FRAME_SAMPLES);
            assert_eq!(comparison.lag, Some(lag), "offset {offset}");
            assert!(comparison.faults(&MP3_GATE).contains(&"lag"));
            assert!(comparison.faults(&AAC_GATE).contains(&"lag"));
        }
        let (reference, test) = shifted(-1152);
        let late = compare(&reference, &test, FRAME_SAMPLES, FRAME_SAMPLES).summary();
        assert!(
            late.starts_with("lag -1152 (the codec engine late)"),
            "{late}"
        );
        let (reference, test) = shifted(1024);
        let early = compare(&reference, &test, FRAME_SAMPLES, FRAME_SAMPLES).summary();
        assert!(
            early.starts_with("lag +1024 (the codec engine early)"),
            "{early}"
        );
    }

    /// Channels exchanged: the swapped pairing above the straight one.
    #[test]
    fn swapped_channels_fail() {
        let (reference, _) = shifted(0);
        let comparison = compare(&reference, &swap(&reference), FRAME_SAMPLES, FRAME_SAMPLES);
        assert_eq!(comparison.lag, Some(0));
        assert!(comparison.swapped_db > comparison.snr_db);
        assert!(comparison.faults(&MP3_GATE).contains(&"channels"));
        assert!(comparison.faults(&AAC_GATE).contains(&"channels"));
    }

    /// Inverted: no gain to take a log of, and no SNR.
    #[test]
    fn an_inverted_sound_fails() {
        let (reference, _) = shifted(0);
        let inverted: Vec<i16> = reference.iter().map(|s| s.saturating_neg()).collect();
        let comparison = compare(&reference, &inverted, FRAME_SAMPLES, FRAME_SAMPLES);
        assert!(comparison.gain_db.is_nan());
        let faults = comparison.faults(&MP3_GATE);
        assert!(
            faults.contains(&"gain") && faults.contains(&"snr"),
            "{faults:?}"
        );
        assert!(comparison.summary().contains("gain none"));
    }

    /// -0.2 dB: measured within 0.005 dB, failing the soundtrack's gate on
    /// its gain and SNR, passing the movies'.
    #[test]
    fn a_gain_error_is_measured() {
        let (reference, _) = shifted(0);
        let scale = 10f64.powf(-0.2 / 20.0);
        let scaled: Vec<i16> = reference
            .iter()
            .map(|&s| (f64::from(s) * scale).round() as i16)
            .collect();
        let comparison = compare(&reference, &scaled, FRAME_SAMPLES, FRAME_SAMPLES);
        assert_eq!(comparison.lag, Some(0));
        assert!(
            (comparison.gain_db + 0.2).abs() < 0.005,
            "{}",
            comparison.gain_db
        );
        assert_eq!(comparison.faults(&MP3_GATE), vec!["gain", "snr"]);
        assert!(comparison.faults(&AAC_GATE).is_empty(), "{:?}", comparison);
    }

    /// ±1 LSB on a sound at -29 dBFS, the song's level: 60 dB or more, a pass.
    #[test]
    fn one_lsb_passes() {
        let reference = noise(FRAMES, amplitude(-29.0), 11);
        let mut state = 5u32;
        let test: Vec<i16> = reference
            .iter()
            .map(|&s| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                s.saturating_add(if state >> 31 == 0 { 1 } else { -1 })
            })
            .collect();
        let comparison = compare(&reference, &test, FRAME_SAMPLES, FRAME_SAMPLES);
        assert!(comparison.snr_db >= 60.0, "{}", comparison.snr_db);
        assert_eq!(comparison.max_diff, 1);
        assert!(comparison.faults(&MP3_GATE).is_empty(), "{:?}", comparison);
    }

    /// Silence has no lag; a test a frame short, and a reference too short
    /// for a lag block, are short.
    #[test]
    fn silence_and_short_sounds_fail() {
        let silence = vec![0i16; 2 * FRAMES];
        let quiet = compare(&silence, &silence, FRAME_SAMPLES, FRAME_SAMPLES);
        assert_eq!(quiet.lag, None);
        assert!(quiet.faults(&MP3_GATE).contains(&"quiet"));
        assert!(quiet.summary().starts_with("quiet ("));
        let (reference, _) = shifted(0);
        let short = compare(
            &reference,
            &reference[..reference.len() - 2],
            FRAME_SAMPLES,
            FRAME_SAMPLES,
        );
        assert_eq!(short.faults(&MP3_GATE), vec!["short"]);
        let frames = 2 * FRAME_SAMPLES + LAG_SPAN - 1;
        let brief = noise(frames, amplitude(-20.0), 3);
        let no_block = compare(&brief, &brief, FRAME_SAMPLES, FRAME_SAMPLES);
        assert!(no_block.faults(&MP3_GATE).contains(&"short"));
        assert_eq!(no_block.lag_block_dbfs, None);
        let enough = noise(frames + 1, amplitude(-20.0), 3);
        assert!(compare(&enough, &enough, FRAME_SAMPLES, FRAME_SAMPLES)
            .faults(&MP3_GATE)
            .is_empty());
    }

    /// The player's step from 32 kHz, worked by hand: two output frames for
    /// three source frames, truncated toward zero, and the end where the
    /// last frame has no successor.
    #[test]
    fn the_players_step_to_48k() {
        let source = [0, 100, 299, -201, -302, 401, 1001, -1001];
        let out = linear_48k(&source, 32_000, 10);
        assert_eq!(
            out,
            vec![0, 100, 199, -100, 98, 0, -302, 401, 566, -533],
            "positions 0, 2/3, 4/3, 2, 8/3; 10/3 has no successor"
        );
        assert_eq!(linear_48k(&source, 32_000, 3).len(), 6);
        assert_eq!(linear_48k(&source, 48_000, 10), source[..6].to_vec());
        assert_eq!(source_frames(131_072, 32_000), 87_384);
        assert_eq!(source_frames(3, 48_000), 5);
    }

    /// A cooked movie's head: the priming dropped across frames, a refused
    /// frame a frame's silence in its place.
    #[test]
    fn the_cooked_head_drops_its_priming() {
        struct Counting {
            calls: u8,
            refuse: Option<u8>,
        }
        impl AacDecoder for Counting {
            fn decode(&mut self, _frame: &[u8], out: &mut Vec<i16>) -> Option<usize> {
                self.calls += 1;
                if Some(self.calls) == self.refuse {
                    return None;
                }
                out.extend(std::iter::repeat(i16::from(self.calls)).take(2 * AAC_FRAME));
                Some(AAC_FRAME)
            }
        }
        let sound = vec![vec![0u8; 8]; 10];
        let mut decoder = Counting {
            calls: 0,
            refuse: Some(3),
        };
        let head = aac_head(&sound, &mut decoder, 1500, 2 * AAC_FRAME);
        assert_eq!(head.samples.len(), 4 * AAC_FRAME);
        assert_eq!((head.decoded, head.errors), (4, 1));
        // Frame 1 and 476 of frame 2 dropped; frame 3's silence after.
        assert_eq!(head.samples[0], 2);
        let silence = 2 * (2 * AAC_FRAME - 1500);
        assert_eq!(head.samples[silence - 1], 2);
        assert_eq!(head.samples[silence], 0);
        assert_eq!(head.samples[silence + 2 * AAC_FRAME], 4);
    }

    fn sdat() -> Option<&'static str> {
        ["../nfsu2/SDATA/sdat.viv"]
            .into_iter()
            .find(|path| std::path::Path::new(path).exists())
    }

    /// A codec engine with a fault, the port's `mp3` underneath.
    enum Fault {
        Swap,
        /// Each call gives the frame before, zeros first.
        Late,
        Scale(f64),
        Lsb,
    }

    struct Faulty {
        inner: crate::mp3::Decoder,
        fault: Fault,
        previous: Vec<i16>,
        state: u32,
    }

    impl Faulty {
        fn new(fault: Fault) -> Self {
            Faulty {
                inner: crate::mp3::Decoder::new(),
                fault,
                previous: Vec::new(),
                state: 1,
            }
        }
    }

    impl FrameDecoder for Faulty {
        fn decode_frame(
            &mut self,
            frame: &[u8; crate::ealayer3::FRAME_BYTES],
            out: &mut [i16],
        ) -> Result<usize, String> {
            let n = self.inner.decode_frame(frame, out)?;
            let samples = &mut out[..2 * n];
            match self.fault {
                Fault::Swap => samples.chunks_exact_mut(2).for_each(|pair| pair.swap(0, 1)),
                Fault::Late => {
                    let now = samples.to_vec();
                    if self.previous.len() != now.len() {
                        self.previous = vec![0; now.len()];
                    }
                    samples.copy_from_slice(&self.previous);
                    self.previous = now;
                }
                Fault::Scale(scale) => {
                    for sample in samples {
                        *sample = (f64::from(*sample) * scale).round() as i16;
                    }
                }
                Fault::Lsb => {
                    for sample in samples {
                        self.state = self
                            .state
                            .wrapping_mul(1_664_525)
                            .wrapping_add(1_013_904_223);
                        *sample = sample.saturating_add(if self.state >> 31 == 0 { 1 } else { -1 });
                    }
                }
            }
            Ok(n)
        }

        fn reset(&mut self) {
            self.inner.reset();
            self.previous.clear();
        }

        fn name(&self) -> &'static str {
            "faulty"
        }
    }

    /// The first song through two of the port's decoders: exact, a pass;
    /// then through a faulty codec engine: swapped, a frame late and at
    /// 0.95 caught, ±1 LSB passed.
    #[test]
    fn the_first_song_is_checked() {
        let Some(path) = sdat() else {
            return;
        };
        let (_, mus, map) = crate::music_map::open(path).unwrap();
        let (base, limit) = crate::music_map::stream_bounds(&mus, &map, MP3_CHECK_STREAM).unwrap();
        let same = song_check(path, base, limit, crate::mp3::Decoder::new()).unwrap();
        assert!(same.pass, "{}", same.line);
        assert_eq!(same.comparison.snr_db, f64::INFINITY);
        assert_eq!(same.comparison.frames, MP3_CHECK_FRAMES * FRAME_SAMPLES);
        assert!(
            same.line
                .starts_with("stream 0, 64 frames: pass; lag 0, exact"),
            "{}",
            same.line
        );
        let level = same.comparison.level_dbfs;
        assert!((-32.0..-28.0).contains(&level), "level {level:.1} dBFS");
        let check = |fault| song_check(path, base, limit, Faulty::new(fault)).unwrap();
        let swapped = check(Fault::Swap);
        assert!(swapped.faults.contains(&"channels"), "{}", swapped.line);
        let late = check(Fault::Late);
        assert_eq!(late.comparison.lag, Some(-1152), "{}", late.line);
        assert!(!late.pass);
        let quieter = check(Fault::Scale(0.95));
        assert!(
            (quieter.comparison.gain_db + 0.4455).abs() < 0.01,
            "{}",
            quieter.line
        );
        assert!(
            (25.5..26.5).contains(&quieter.comparison.snr_db),
            "{}",
            quieter.line
        );
        assert!(quieter.faults.contains(&"gain") && quieter.faults.contains(&"snr"));
        let lsb = check(Fault::Lsb);
        assert!(lsb.pass, "{}", lsb.line);
        // On a thread of its own, as the device runs it: the same measures.
        let apart = song_check_apart(path, base, limit, || Ok(crate::mp3::Decoder::new())).unwrap();
        assert!(apart.pass, "{}", apart.line);
        assert_eq!(apart.comparison, same.comparison);
        for check in [&same, &swapped, &late, &quieter, &lsb, &apart] {
            println!("mp3_check {}", check.line);
        }
    }

    /// The check's own thread: a decoder refused there is the check's
    /// answer, before anything is read.
    #[test]
    fn a_refusal_on_the_checks_thread_is_its_answer() {
        let refused = song_check_apart::<crate::mp3::Decoder, _>("no such file", 0, 0, || {
            Err("the codec engine refused: test".to_string())
        });
        assert_eq!(refused, Err("the codec engine refused: test".to_string()));
    }

    /// A cooked sound against its VP6 (Scene16, when it and ffmpeg are
    /// there): the cook's own AAC step on the first 3 s, ffmpeg's decode
    /// standing for the codec engine with its 1,024 frames of priming
    /// dropped, against the VP6's sound stepped to 48 kHz as the player
    /// steps it: a pass at lag 0 between 18 and 35 dB (24.3 measured); the
    /// priming kept, lag -1024 and a FAIL.
    #[test]
    fn a_cooked_sound_against_its_vp6() {
        let source = std::path::Path::new("../nfsu2/MOVIES/Scene16.vp6");
        if !source.exists() || !crate::movie_cook::ffmpeg_present() {
            return;
        }
        let file = std::fs::File::open(source).unwrap();
        let chunks =
            crate::ea_movie::Chunks::new(std::io::BufReader::with_capacity(256 * 1024, file));
        let (audio, samples) = crate::ea_movie::sound_head(chunks, |audio| 3 * audio.rate as usize)
            .expect("Scene16's sound");
        assert_eq!((audio.channels, audio.rate), (2, 32_000));
        assert_eq!(samples.len(), 2 * 96_000);
        let dir = std::env::temp_dir().join(format!("pcmcheck-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let aac = dir.join("Scene16.aac");
        crate::movie_cook::encode_aac(&samples, audio.rate, audio.channels, &aac).unwrap();
        let output = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(&aac)
            .args(["-f", "s16le", "-ac", "2", "-"])
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(output.status.success());
        let decoded: Vec<i16> = output
            .stdout
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let want = AAC_CHECK_FRAMES * AAC_FRAME;
        let reference = linear_48k(&samples, audio.rate, want);
        assert_eq!(reference.len(), 2 * want);
        let test = &decoded[2 * AAC_FRAME..2 * (AAC_FRAME + want)];
        let comparison = compare(&reference, test, AAC_FRAME, AAC_FRAME);
        assert_eq!(comparison.lag, Some(0), "{}", comparison.summary());
        assert!(
            comparison.faults(&AAC_GATE).is_empty(),
            "{}",
            comparison.summary()
        );
        assert!(
            (18.0..35.0).contains(&comparison.snr_db),
            "{}",
            comparison.summary()
        );
        let kept = compare(&reference, &decoded[..2 * want], AAC_FRAME, AAC_FRAME);
        assert_eq!(kept.lag, Some(-1024), "{}", kept.summary());
        assert!(!kept.faults(&AAC_GATE).is_empty());
        println!("aac_check Scene16: {}", comparison.summary());
        println!(
            "aac_check Scene16, the priming kept: {}; {}",
            verdict(&kept.faults(&AAC_GATE)),
            kept.summary()
        );
    }
}
