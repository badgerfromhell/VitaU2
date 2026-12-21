//! What the music thread fills and the one sum drains as a source of its
//! own (item 170, research note N63; `REPORT-music.md` 2 and 4; MIX G7,
//! `sound_bank::Mixer::mix_music`): the decoded soundtrack at
//! 32 kHz, stereo, in a ring; a gain; a hold flag (the pause: nothing
//! pulled, the position kept); the stream's end mark; the counters the
//! run log reads. The mixer's end resamples to its 48 kHz by linear
//! interpolation, the way its other streams are stepped. The game's end
//! is `music_runtime`.

use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

/// The streams' rate.
pub const SOURCE_RATE: u32 = 32_000;
/// The ring's most, frames: four seconds.
pub const RING_FRAMES: usize = 4 * SOURCE_RATE as usize;
/// The music thread decodes until this much is ahead: a second and a
/// half, past any card read's stall.
pub const AHEAD_FRAMES: usize = (SOURCE_RATE as usize * 3) / 2;

/// The ring's samples, a power of two over the four seconds' (MIX G7).
const RING_SAMPLES: usize = (2 * RING_FRAMES).next_power_of_two();

/// One producer (the music thread) and one consumer (the mixer), neither
/// ever waiting on the other (MIX G7, ours): the samples in atomics, the
/// write and read counts running on and wrapping, each written by its own
/// side. Until 2026-10-20 a mutex the sound-fx thread waited on while the
/// music thread, a lower priority, copied a fill in.
struct Ring {
    samples: Box<[AtomicI16]>,
    /// Samples written, the producer's.
    head: AtomicUsize,
    /// Samples read, the consumer's.
    tail: AtomicUsize,
    /// Where a flush put the stream's start, for the consumer to move its
    /// tail to when it sees the new generation.
    flushed_at: AtomicUsize,
}

impl Ring {
    fn new() -> Self {
        Ring {
            samples: (0..RING_SAMPLES).map(|_| AtomicI16::new(0)).collect(),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            flushed_at: AtomicUsize::new(0),
        }
    }

    /// Samples waiting.
    fn len(&self) -> usize {
        let head = self.head.load(Ordering::Acquire);
        head.wrapping_sub(self.tail.load(Ordering::Acquire))
            .min(RING_SAMPLES)
    }

    /// The producer's: `samples` in, as many as there is room for.
    fn push(&self, samples: &[i16]) -> usize {
        let head = self.head.load(Ordering::Relaxed);
        let room = RING_SAMPLES
            - head
                .wrapping_sub(self.tail.load(Ordering::Acquire))
                .min(RING_SAMPLES);
        let count = samples.len().min(room);
        for (k, &sample) in samples.iter().take(count).enumerate() {
            self.samples[head.wrapping_add(k) & (RING_SAMPLES - 1)]
                .store(sample, Ordering::Relaxed);
        }
        self.head.store(head.wrapping_add(count), Ordering::Release);
        count
    }
}

/// The consumer's view of the ring for one mix: reads from its own copy
/// of the tail and hands the ring the new tail when done.
struct Reader<'a> {
    ring: &'a Ring,
    head: usize,
    tail: usize,
}

impl Reader<'_> {
    fn len(&self) -> usize {
        self.head.wrapping_sub(self.tail)
    }

    fn pop(&mut self) -> i16 {
        if self.len() == 0 {
            return 0;
        }
        let sample = self.ring.samples[self.tail & (RING_SAMPLES - 1)].load(Ordering::Relaxed);
        self.tail = self.tail.wrapping_add(1);
        sample
    }

    fn pop_frame(&mut self) -> [i16; 2] {
        [self.pop(), self.pop()]
    }
}

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        self.ring.tail.store(self.tail, Ordering::Release);
    }
}

/// What the music thread fills and the mixer drains.
pub struct Tap {
    /// Interleaved stereo at the source rate.
    ring: Ring,
    gain: AtomicU32,
    held: AtomicBool,
    /// Bumped at each new stream; the resampler drops what it holds.
    generation: AtomicU32,
    /// Frames the mixer took of the current stream.
    consumed: AtomicU64,
    /// The thread has pushed the stream's last samples.
    finished: AtomicBool,
    /// The last song asked of the music thread ([`Tap::request`]) and the
    /// last it has opened ([`Tap::answer`]): until the two meet, the asked
    /// song is not drained. The thread takes one command from a slot, so
    /// starts asked in quick succession reach it as the last; the title's
    /// first song was taken for finished before the thread opened it, and
    /// three more were asked in the next 17 ms (run 0228).
    requested: AtomicU32,
    answered: AtomicU32,
    /// Ticks the mixer wanted samples and found none once the stream's
    /// first frames were in (not held, not finished): the real underruns.
    pub underruns: AtomicU32,
    /// Ticks before a new stream's first frames (not held, not finished):
    /// the silence while the music thread opens a song and decodes its
    /// first fill, counted apart from the underruns (the push's group 54;
    /// runs 0200 to 0214's underruns rose only across a song's start).
    pub prerolls: AtomicU32,
    /// Frames pushed in all.
    pub pushed: AtomicU64,
    /// Since the log last read them (MIX G5, ours): the underruns (not the
    /// prerolls), and the
    /// fewest frames the mixer found waiting at a tick while a stream
    /// played (`u32::MAX` for none), how near the ring came to running dry.
    dry_window: AtomicU32,
    least_queued: AtomicU32,
}

impl Default for Tap {
    fn default() -> Self {
        Tap {
            ring: Ring::new(),
            gain: AtomicU32::new(0f32.to_bits()),
            held: AtomicBool::new(false),
            generation: AtomicU32::new(0),
            consumed: AtomicU64::new(0),
            finished: AtomicBool::new(true),
            requested: AtomicU32::new(0),
            answered: AtomicU32::new(0),
            underruns: AtomicU32::new(0),
            prerolls: AtomicU32::new(0),
            pushed: AtomicU64::new(0),
            dry_window: AtomicU32::new(0),
            least_queued: AtomicU32::new(u32::MAX),
        }
    }
}

impl Tap {
    pub fn new() -> Arc<Tap> {
        Arc::new(Tap::default())
    }

    /// A new stream (the music thread's, the ring's producer): what is
    /// queued dropped (the mixer moves its read to here when it sees the
    /// new generation), the counters reset.
    pub fn flush(&self) {
        self.ring
            .flushed_at
            .store(self.ring.head.load(Ordering::Relaxed), Ordering::Release);
        self.consumed.store(0, Ordering::Relaxed);
        self.finished.store(false, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
    }

    /// Decoded frames appended (interleaved stereo; the music thread's);
    /// past the ring's four seconds the rest is dropped, which the thread's
    /// 1.5 s ahead never reaches.
    pub fn push(&self, samples: &[i16]) {
        let pushed = self.ring.push(&samples[..samples.len() & !1]);
        self.pushed
            .fetch_add((pushed / 2) as u64, Ordering::Relaxed);
    }

    /// Frames waiting (the old stream's too until the mixer has seen a
    /// flush).
    pub fn queued(&self) -> usize {
        self.ring.len() / 2
    }

    pub fn set_gain(&self, gain: f32) {
        self.gain
            .store(gain.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }

    pub fn set_held(&self, held: bool) {
        self.held.store(held, Ordering::Relaxed);
    }

    pub fn held(&self) -> bool {
        self.held.load(Ordering::Relaxed)
    }

    /// The thread's word that the stream's last samples are in.
    pub fn mark_finished(&self) {
        self.finished.store(true, Ordering::Relaxed);
    }

    pub fn finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    /// A song asked of the music thread (the main thread's): its number,
    /// for the thread to [`Tap::answer`] when it takes the command.
    pub fn request(&self) -> u32 {
        self.requested
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1)
    }

    /// The thread has taken the command of request `id`, after its flush.
    pub fn answer(&self, id: u32) {
        self.answered.store(id, Ordering::Release);
    }

    /// The stream is over and played out, and it is the last one asked.
    pub fn drained(&self) -> bool {
        self.answered.load(Ordering::Acquire) == self.requested.load(Ordering::Acquire)
            && self.finished()
            && self.queued() == 0
    }

    /// Frames the mixer took of the current stream.
    pub fn position(&self) -> u64 {
        self.consumed.load(Ordering::Relaxed)
    }

    /// The underruns and the fewest frames waiting at a tick since the last
    /// call, none if no stream played; each reset (MIX G5).
    pub fn take_window(&self) -> (u32, Option<u32>) {
        let least = self.least_queued.swap(u32::MAX, Ordering::Relaxed);
        (
            self.dry_window.swap(0, Ordering::Relaxed),
            (least != u32::MAX).then_some(least),
        )
    }

    /// The mixer's pull into `out`, stereo pairs of accumulators at the
    /// mixer's rate, at the gain; nothing while held.
    pub fn mix(&self, resampler: &mut Resampler, out: &mut [f32], output_rate: u32) {
        if self.held() && resampler.generation == self.generation.load(Ordering::Acquire) {
            // The last frame given taken away (ours, MIX G9: the original's
            // stream is never cut), faded back in on the way out.
            resampler.starved = true;
            for pair in out.chunks_exact_mut(2) {
                resampler.decay(pair);
            }
            return;
        }
        let generation = self.generation.load(Ordering::Acquire);
        if resampler.generation != generation {
            // A new stream: its start where the flush left it.
            self.ring.tail.store(
                self.ring.flushed_at.load(Ordering::Acquire),
                Ordering::Release,
            );
            *resampler = Resampler {
                generation,
                ..Resampler::default()
            };
        }
        let gain = self.gain();
        let step = f64::from(SOURCE_RATE) / f64::from(output_rate.max(1));
        let mut ring = Reader {
            ring: &self.ring,
            head: self.ring.head.load(Ordering::Acquire),
            tail: self.ring.tail.load(Ordering::Relaxed),
        };
        // How much was waiting, once the stream's first frames are in and
        // until its last are (MIX G5).
        if resampler.primed && !self.finished() {
            self.least_queued
                .fetch_min((ring.len() / 2) as u32, Ordering::Relaxed);
        }
        let mut taken = 0u64;
        let mut dry = false;
        let mut preroll = false;
        for pair in out.chunks_exact_mut(2) {
            // Ours (MIX G9): out of frames, the stream waits where it is
            // and its last frame given is taken away over 16 frames, then
            // fades back in over 16 when frames come; until 2026-10-20 it
            // read silence on and stepped to it and back.
            let mut waiting = false;
            while resampler.frac >= 1.0 {
                if ring.len() >= 2 {
                    resampler.frac -= 1.0;
                    resampler.last = resampler.next;
                    resampler.next = ring.pop_frame();
                    taken += 1;
                } else {
                    dry = true;
                    waiting = true;
                    break;
                }
            }
            if waiting {
                resampler.starved = true;
                resampler.decay(pair);
                continue;
            }
            if !resampler.primed {
                // The first frame of a stream: start on it, not on silence.
                if ring.len() >= 2 {
                    resampler.last = ring.pop_frame();
                    resampler.next = if ring.len() >= 2 {
                        taken += 1;
                        ring.pop_frame()
                    } else {
                        resampler.last
                    };
                    taken += 1;
                    resampler.primed = true;
                } else {
                    preroll = true;
                    resampler.decay(pair);
                    continue;
                }
            }
            if std::mem::take(&mut resampler.starved) {
                resampler.fade_in = Some(0);
            }
            let fade = match resampler.fade_in {
                Some(k) => {
                    resampler.fade_in = (k + 1 < 16).then_some(k + 1);
                    (k + 1) as f32 / 17.0
                }
                None => 1.0,
            };
            resampler.decaying = 0;
            let frac = resampler.frac as f32;
            for (channel, slot) in pair.iter_mut().enumerate() {
                let a = f32::from(resampler.last[channel]);
                let b = f32::from(resampler.next[channel]);
                let value = (a + (b - a) * frac) * gain * fade;
                *slot += value;
                resampler.given[channel] = value;
            }
            resampler.frac += step;
        }
        drop(ring);
        self.consumed.fetch_add(taken, Ordering::Relaxed);
        // Neither while held: only the first tick after a flush gets here
        // held.
        if !self.finished() && !self.held() {
            if dry {
                self.underruns.fetch_add(1, Ordering::Relaxed);
                self.dry_window.fetch_add(1, Ordering::Relaxed);
            }
            if preroll {
                self.prerolls.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// The mixer's side of the tap: where it is between two source frames.
#[derive(Clone, Copy, Debug, Default)]
pub struct Resampler {
    generation: u32,
    frac: f64,
    last: [i16; 2],
    next: [i16; 2],
    primed: bool,
    /// The last frame given, each side at the gain (MIX G9, ours).
    given: [f32; 2],
    /// Frames of `given` taken away since the stream stopped giving.
    decaying: u8,
    /// The stream stopped giving (held, or out of frames): its next frame
    /// fades in.
    starved: bool,
    /// Frames into that fade.
    fade_in: Option<u8>,
}

impl Resampler {
    /// One frame of the last frame given taken away (`sound_bank::DECLICK`,
    /// the original's carry, `0x72886C`), nothing after the 16th.
    fn decay(&mut self, pair: &mut [f32]) {
        if let Some(c) = crate::sound_bank::DECLICK.get(usize::from(self.decaying)) {
            for (slot, given) in pair.iter_mut().zip(self.given) {
                *slot += given * c;
            }
            self.decaying += 1;
        } else {
            self.given = [0.0; 2];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tap_resamples_and_counts() {
        let tap = Tap::new();
        tap.flush();
        tap.set_gain(1.0);
        // A ramp of 320 frames at 32 kHz is 480 at 48 kHz; a few more
        // frames so the interpolation's next frame is there at the end.
        let samples: Vec<i16> = (0..330)
            .flat_map(|i| [i as i16 * 10, -(i as i16 * 10)])
            .collect();
        tap.push(&samples);
        let mut resampler = Resampler::default();
        let mut out = vec![0.0f32; 2 * 480];
        tap.mix(&mut resampler, &mut out, 48_000);
        assert_eq!(out[0], 0.0);
        assert!((out[2 * 300] - 2000.0).abs() <= 10.0, "{}", out[2 * 300]);
        assert_eq!(out[2 * 300 + 1], -out[2 * 300]);
        assert_eq!(tap.underruns.load(Ordering::Relaxed), 0);
        assert!(tap.position() >= 318);
        // Dry afterwards: counted, unless the stream is finished.
        tap.mix(&mut resampler, &mut out, 48_000);
        assert_eq!(tap.underruns.load(Ordering::Relaxed), 1);
        tap.mark_finished();
        assert!(tap.drained());
        // Held: nothing taken.
        tap.push(&samples);
        tap.set_held(true);
        let before = tap.queued();
        tap.mix(&mut resampler, &mut out, 48_000);
        assert_eq!(tap.queued(), before);
    }

    /// A song asked is not drained until the thread has taken its command,
    /// and then only once it has played out; of two asked before the
    /// thread takes one, only the last answers (run 0228's title).
    #[test]
    fn a_song_asked_is_not_drained_before_it_opens() {
        let tap = Tap::new();
        assert!(tap.drained(), "nothing asked");
        let id = tap.request();
        assert!(!tap.drained(), "asked, not yet opened");
        tap.flush();
        tap.answer(id);
        assert!(!tap.drained(), "opened, not finished");
        tap.mark_finished();
        assert!(tap.drained());
        let first = tap.request();
        let last = tap.request();
        tap.flush();
        tap.answer(first);
        tap.mark_finished();
        assert!(!tap.drained(), "an older request's answer");
        tap.answer(last);
        assert!(tap.drained(), "a failed open marks finished");
    }

    /// MIX G7: the ring never waits: a producer and a consumer on two
    /// threads move 10^6 frames across its wrap, each in order, none lost or
    /// repeated; a flush drops what was queued.
    #[test]
    fn the_ring_is_one_producer_and_one_consumer() {
        let tap = Tap::new();
        tap.flush();
        tap.set_gain(1.0);
        let total = 1_000_000usize;
        let producer = {
            let tap = Arc::clone(&tap);
            std::thread::spawn(move || {
                let mut next = 0usize;
                while next < total {
                    let count = 500.min(total - next);
                    let frames: Vec<i16> = (next..next + count)
                        .flat_map(|n| [(n % 30_000) as i16, -((n % 30_000) as i16)])
                        .collect();
                    let mut sent = 0;
                    while sent < frames.len() {
                        let room = RING_SAMPLES - tap.ring.len();
                        let take = room.min(frames.len() - sent) & !1;
                        if take == 0 {
                            std::thread::yield_now();
                            continue;
                        }
                        tap.push(&frames[sent..sent + take]);
                        sent += take;
                    }
                    next += count;
                }
            })
        };
        let mut got = 0usize;
        while got < total {
            let mut reader = Reader {
                ring: &tap.ring,
                head: tap.ring.head.load(Ordering::Acquire),
                tail: tap.ring.tail.load(Ordering::Relaxed),
            };
            while reader.len() >= 2 {
                let [l, r] = reader.pop_frame();
                assert_eq!(l, (got % 30_000) as i16, "frame {got}");
                assert_eq!(r, -l);
                got += 1;
            }
            drop(reader);
            std::thread::yield_now();
        }
        producer.join().unwrap();
        assert_eq!(tap.pushed.load(Ordering::Relaxed), total as u64);
        // A flush: the mixer starts the next stream at its first frame.
        tap.push(&[1, 1, 2, 2]);
        tap.flush();
        tap.push(&[7_000, 7_000, 7_000, 7_000]);
        let mut resampler = Resampler::default();
        let mut out = vec![0.0f32; 2];
        tap.mix(&mut resampler, &mut out, 32_000);
        assert_eq!(out[0], 7_000.0);
    }

    /// MIX G9 (ours): a stream that runs dry or is held takes its last
    /// frame away over 16 frames (the carry's 16/17 to 1/17), and fades
    /// back in over 16 when it gives again: no step either way.
    #[test]
    fn a_dry_or_held_stream_decays_and_fades_back() {
        let tap = Tap::new();
        tap.flush();
        tap.set_gain(1.0);
        tap.push(&vec![12_000i16; 2 * 200]);
        let mut resampler = Resampler::default();
        let mut out = vec![0.0f32; 2 * 480];
        out.fill(0.0);
        tap.mix(&mut resampler, &mut out, 48_000);
        // Steady, then out of frames: the steps are a seventeenth at most.
        let steps = |out: &[f32]| {
            out.chunks_exact(2)
                .zip(out.chunks_exact(2).skip(1))
                .map(|(a, b)| (a[0] - b[0]).abs())
                .fold(0.0f32, f32::max)
        };
        assert!(steps(&out) <= 12_000.0 / 16.0 + 1.0, "{}", steps(&out));
        assert_eq!(out[2 * 479], 0.0, "silent once the carry is spent");
        // Frames again: in from nothing over 16 frames.
        tap.push(&vec![12_000i16; 2 * 2_000]);
        out.fill(0.0);
        tap.mix(&mut resampler, &mut out, 48_000);
        assert!(out[0] > 0.0 && out[0] < 1_000.0, "{}", out[0]);
        assert!(steps(&out) <= 12_000.0 / 16.0 + 1.0, "{}", steps(&out));
        assert_eq!(out[2 * 20], 12_000.0);
        // Held: taken away; let go: back in.
        tap.set_held(true);
        out.fill(0.0);
        tap.mix(&mut resampler, &mut out, 48_000);
        assert!((out[0] - 12_000.0 * 16.0 / 17.0).abs() <= 1.0, "{}", out[0]);
        assert_eq!(out[2 * 16], 0.0);
        tap.set_held(false);
        out.fill(0.0);
        tap.mix(&mut resampler, &mut out, 48_000);
        assert!(
            out[0] < 1_000.0 && out[2 * 20] == 12_000.0,
            "{} {}",
            out[0],
            out[2 * 20]
        );
    }

    /// MIX G5: the window's underruns and the fewest frames found waiting
    /// once the stream is primed, both reset by the take.
    #[test]
    fn the_window_counts_the_dry_ticks_and_the_least_waiting() {
        let tap = Tap::new();
        tap.flush();
        tap.set_gain(1.0);
        assert_eq!(tap.take_window(), (0, None));
        tap.push(&vec![100i16; 2 * 1_000]);
        let mut resampler = Resampler::default();
        let mut out = vec![0.0f32; 2 * 480];
        // The first tick primes; the second finds about 680 waiting.
        tap.mix(&mut resampler, &mut out, 48_000);
        tap.mix(&mut resampler, &mut out, 48_000);
        tap.mix(&mut resampler, &mut out, 48_000);
        let (dry, least) = tap.take_window();
        assert_eq!(dry, 0);
        let least = least.expect("a stream played");
        assert!((300..=700).contains(&least), "{least}");
        // Drained: the ticks after count dry, and the least is what was left.
        for _ in 0..4 {
            tap.mix(&mut resampler, &mut out, 48_000);
        }
        let (dry, least) = tap.take_window();
        assert!(dry >= 2, "{dry}");
        assert_eq!(least, Some(0));
        assert_eq!(tap.take_window(), (0, None));
        assert_eq!(tap.underruns.load(Ordering::Relaxed), dry);
    }

    /// The push's group 54: a new stream's ticks before its first frames
    /// are its pre-roll, not underruns (nor the window's dry); a primed
    /// stream run dry is an underrun; a finished stream counts neither,
    /// nor a held tap's first tick after a flush.
    #[test]
    fn a_songs_start_is_its_preroll() {
        let count = |tap: &Tap| {
            (
                tap.underruns.load(Ordering::Relaxed),
                tap.prerolls.load(Ordering::Relaxed),
            )
        };
        let tap = Tap::new();
        tap.set_gain(1.0);
        tap.flush();
        let mut resampler = Resampler::default();
        let mut out = vec![0.0f32; 2 * 480];
        tap.mix(&mut resampler, &mut out, 48_000);
        tap.mix(&mut resampler, &mut out, 48_000);
        assert_eq!(count(&tap), (0, 2));
        assert_eq!(tap.take_window(), (0, None));
        // Its first frames, then dry: an underrun.
        tap.push(&vec![100i16; 2 * 400]);
        tap.mix(&mut resampler, &mut out, 48_000);
        tap.mix(&mut resampler, &mut out, 48_000);
        assert_eq!(count(&tap), (1, 2));
        // Finished: neither.
        tap.mark_finished();
        tap.mix(&mut resampler, &mut out, 48_000);
        assert_eq!(count(&tap), (1, 2));
        // A new song while held: its first tick counts neither.
        tap.flush();
        tap.set_held(true);
        tap.mix(&mut resampler, &mut out, 48_000);
        assert_eq!(count(&tap), (1, 2));
        tap.set_held(false);
        tap.mix(&mut resampler, &mut out, 48_000);
        assert_eq!(count(&tap), (1, 3));
    }
}
