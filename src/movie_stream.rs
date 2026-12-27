//! A movie decoded on threads of its own (item 170): the file read a chunk
//! at a time (`ea_movie::Chunks`) up to a megabyte ahead, the sound decoded
//! as it is read into a ring the audio port drains, the pictures into a ring
//! of slots a few frames ahead of the screen.
//!
//! Ours: the original decodes on the screen's tick (`0x700AFF` from
//! `0x531DF0`); at the Vita's speed the decode runs beside the screen, and
//! the player (`movie_player`) takes the frames in the file's order as the
//! original's fetch takes its chunks. A frame passed over is still decoded,
//! as the original decodes and drops it; a keyframe seek lets the thread
//! skip the predicted frames before the next keyframe undecoded, which is
//! what the original's seek does.
//!
//! The sound's lead is the original's: it reads into one 1 MiB buffer
//! (`0x6FE50E`) and routes the `SC` chunks by their own selector to an audio
//! stream (`0x465390`, `0x7229AB`), away from the VP6 decoder's
//! (`0x700A2F`). Here a reader reads the file up to [`READ_AHEAD_BYTES`] of
//! pictures ahead of their parse and decodes each `SCDl` the moment it is
//! read into an [`AudioRing`], so the sound leads the screen by seconds
//! rather than by the picture pipeline's 0.3 s (run 0195's chopping, the
//! research's MOVIES 1.4).
//!
//! The slots are the caller's (GPU memory on the device): the thread writes
//! a picture into a free one, the screen releases it once no draw can still
//! read it.

use crate::ea_movie::{self, AudioHeader, Chunks};
use crate::vp6;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU32, AtomicUsize, Ordering};
use std::sync::{mpsc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A frame in the file's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub index: u32,
    pub keyframe: bool,
    /// The slot holding its picture; `None` when a seek passed it
    /// undecoded or it did not decode.
    pub slot: Option<usize>,
}

/// The decode's figures, for the run log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Figures {
    pub decoded: u32,
    pub skipped: u32,
    pub errors: u32,
    /// A cooked movie's sound frames the decoder refused, each played as a
    /// frame's silence ([`decode_sound_frame`]).
    pub sound_errors: u32,
    /// The pictures' half (`vp6::Reconstructor` and the slot's write).
    pub decode_us: u64,
    pub decode_us_max: u32,
    /// The parse's half (`vp6::Parser`).
    pub parse_us: u64,
    pub parse_us_max: u32,
    pub keyframe_us_max: u32,
    /// Times the screen waited for a frame, and how long in all.
    pub waits: u32,
    pub wait_us: u64,
    /// Output frames the port filled with silence after the sound started.
    pub underruns: u64,
    /// The least sound the ring held for the port after a buffer, ms, from
    /// the sound's start until its end was read; `None` before a buffer.
    pub lead_min_ms: Option<u32>,
}

/// The movie's threads, for their placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    /// The file read ahead and the sound decoded as it is read.
    Read,
    /// Each picture parsed.
    Parse,
    /// The parsed pictures put together and written into the slots.
    Build,
}

/// How many frames the parse may hold ahead of the pictures: one being
/// parsed, one waiting, one being put together.
pub const PARSED_AHEAD: usize = 3;

/// `0x6FE50E`'s buffer: the pictures' chunks the reader may hold ahead of
/// their parse, about 4.5 s of these movies (0.19 to 0.23 MiB/s).
pub const READ_AHEAD_BYTES: usize = 1 << 20;

/// Once at [`READ_AHEAD_BYTES`], the reader reads on when this much has
/// been parsed, so the card is read a step at a time (the device's reader
/// is a 256 KiB `BufReader`) and shares it with the load behind the movie
/// in long reads rather than chunk by chunk. The pool of chunk buffers is
/// kept to one step.
pub const READ_STEP_BYTES: usize = 256 << 10;

/// The sound's ring, seconds of the source (ours): with the read-ahead's
/// 4.5 s, the reader's lead is the ring's.
pub const AUDIO_RING_SECONDS: u32 = 4;

/// How long the reader sleeps when the ring is full.
const RING_WAIT: Duration = Duration::from_millis(10);

/// A cooked movie's access units the reader may hold ahead of their decode
/// (about 1.3 s at 25 fps): the sound, a second ahead in the file, reads on
/// past them.
pub const COOKED_AHEAD: usize = 32;

/// A cooked movie's pictures' decoder (`movie_mvh`, item 170): one access
/// unit into slot `slot`, or the decoder's refusal.
pub trait AuDecoder {
    fn decode(&mut self, slot: usize, unit: &[u8]) -> Result<(), i32>;
}

/// A cooked movie's sound decoder: one ADTS frame appended to `out`, the
/// channels interleaved; its frames, or none.
pub trait AacDecoder {
    fn decode(&mut self, frame: &[u8], out: &mut Vec<i16>) -> Option<usize>;
}

/// One ADTS frame through `audio` into `pcm` (cleared first), the channels
/// interleaved; whether it decoded. A frame the decoder refuses is a
/// frame's silence, [`crate::movie_mvh::AAC_FRAME`] frames a channel, so
/// the sound keeps its place against the pictures, as the music's refused
/// MP3 frame plays silence (`music_decode`, MIX G9; ours). Until 2026-10-21
/// it was nothing, and every refusal moved the rest of the movie's sound
/// 21 ms early.
pub fn decode_sound_frame(
    audio: &mut impl AacDecoder,
    frame: &[u8],
    channels: usize,
    pcm: &mut Vec<i16>,
) -> bool {
    pcm.clear();
    if audio.decode(frame, pcm).is_some() {
        return true;
    }
    pcm.clear();
    pcm.resize(crate::movie_mvh::AAC_FRAME as usize * channels, 0);
    false
}

/// The decoded sound between the reader and the port: one thread writes,
/// one reads, with no lock between them (ours; the original's audio
/// stream, `0x465390`). Whole frames of the source, the channels
/// interleaved, in a ring a power of two frames long; `written` (the head)
/// and `read` (the tail) count frames and wrap.
pub struct AudioRing {
    samples: Box<[AtomicI16]>,
    channels: usize,
    mask: usize,
    written: AtomicUsize,
    read: AtomicUsize,
    /// The sound's end read (`SCEl`), or the reader gone.
    ended: AtomicBool,
}

impl AudioRing {
    /// A ring for at least `frames` frames of `channels` (one or two).
    pub fn new(frames: usize, channels: usize) -> Self {
        let frames = frames.max(2).next_power_of_two();
        let channels = channels.clamp(1, 2);
        Self {
            samples: (0..frames * channels).map(|_| AtomicI16::new(0)).collect(),
            channels,
            mask: frames - 1,
            written: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
            ended: AtomicBool::new(false),
        }
    }

    pub fn capacity(&self) -> usize {
        self.mask + 1
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// The frames written and not yet read: the sound's lead over the port.
    pub fn len(&self) -> usize {
        let read = self.read.load(Ordering::Acquire);
        self.written.load(Ordering::Acquire).wrapping_sub(read)
    }

    /// The writer's: as many of `samples`' whole frames as there is room
    /// for. The frames written.
    pub fn push(&self, samples: &[i16]) -> usize {
        let head = self.written.load(Ordering::Relaxed);
        let free = self.capacity() - head.wrapping_sub(self.read.load(Ordering::Acquire));
        let frames = (samples.len() / self.channels).min(free);
        for (frame, values) in samples.chunks_exact(self.channels).take(frames).enumerate() {
            let at = (head.wrapping_add(frame) & self.mask) * self.channels;
            for (slot, &value) in self.samples[at..at + self.channels].iter().zip(values) {
                slot.store(value, Ordering::Relaxed);
            }
        }
        self.written
            .store(head.wrapping_add(frames), Ordering::Release);
        frames
    }

    /// The reader's: the frames read so far, which wrap.
    pub fn position(&self) -> usize {
        self.read.load(Ordering::Acquire)
    }

    /// The reader's: frame `frame` (a count from the start, below
    /// [`AudioRing::position`] plus [`AudioRing::len`]), `channel`.
    pub fn at(&self, frame: usize, channel: usize) -> i16 {
        let at = (frame & self.mask) * self.channels + channel.min(self.channels - 1);
        self.samples[at].load(Ordering::Relaxed)
    }

    /// The reader's: `frames` read, their room the writer's again.
    pub fn advance(&self, frames: usize) {
        let read = self.read.load(Ordering::Relaxed);
        self.read
            .store(read.wrapping_add(frames), Ordering::Release);
    }

    pub fn end(&self) {
        self.ended.store(true, Ordering::Release);
    }

    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }
}

/// What the parse hands the second half, in the file's order.
enum Job {
    Parsed(Frame, vp6::Parsed),
    /// A predicted frame a seek passed, not parsed.
    Skipped(Frame),
    /// A frame that did not parse; its buffer to hand back.
    Failed(Frame, vp6::Error, vp6::Parsed),
}

#[derive(Default)]
struct State {
    ready: VecDeque<Frame>,
    free: Vec<usize>,
    /// A seek's start: the last frame taken before it. The thread skips
    /// predicted frames until it reads a keyframe after this one.
    seek_after: Option<u32>,
    last_taken: Option<u32>,
    last_keyframe_read: Option<u32>,
    video_done: bool,
    stop: bool,
    figures: Figures,
    first_error: Option<vp6::Error>,
    /// A cooked movie's decoder's first refusal, which ended it.
    hardware_error: Option<i32>,
}

/// One movie's stream between its threads and the screen.
pub struct Stream {
    state: Mutex<State>,
    changed: Condvar,
    /// The sound's header; `None` for a silent movie (`blank`).
    pub audio: Option<AudioHeader>,
    /// The decoded sound, the port's without the stream's lock.
    ring: Option<AudioRing>,
    /// The sound started with the first frame (`0x6FEFC6`).
    audio_started: AtomicBool,
    /// The source frames of the last buffer filled that the port has not
    /// taken yet ([`Stream::handed`]).
    in_hand: AtomicUsize,
    underruns: AtomicU32,
    /// [`Figures::lead_min_ms`] in the source's frames; `usize::MAX` for
    /// none yet.
    lead_min: AtomicUsize,
    /// [`Stream::stop`] for the reader, which takes no lock.
    halted: AtomicBool,
    /// No port drains the sound ([`Stream::unheard`]).
    deaf: AtomicBool,
    /// One of the decode's threads panicked ([`StopOnPanic`]).
    panicked: AtomicBool,
}

/// Held by each of the decode's threads (ours): a panic stops the stream,
/// so that the movie ends there. The threads are joined before a panic goes
/// on, and until the first picture nothing drains the sound: the reader
/// waited on its full ring, the join on the reader and the screen on the
/// join, for ever.
struct StopOnPanic<'a>(&'a Stream);

impl Drop for StopOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.panicked.store(true, Ordering::Release);
            self.0.stop();
        }
    }
}

impl Stream {
    /// A stream over `slots` picture slots.
    pub fn new(slots: usize, audio: Option<AudioHeader>) -> Self {
        let ring = audio
            .filter(|audio| (1..=2).contains(&audio.channels))
            .map(|audio| {
                AudioRing::new(
                    (audio.rate.max(1) * AUDIO_RING_SECONDS) as usize,
                    audio.channels,
                )
            });
        Self {
            state: Mutex::new(State {
                free: (0..slots).rev().collect(),
                ..State::default()
            }),
            changed: Condvar::new(),
            audio,
            ring,
            audio_started: AtomicBool::new(false),
            in_hand: AtomicUsize::new(0),
            underruns: AtomicU32::new(0),
            lead_min: AtomicUsize::new(usize::MAX),
            halted: AtomicBool::new(false),
            deaf: AtomicBool::new(false),
            panicked: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The screen's take (`movie_player::Fetcher::fetch`'s): the next frame,
    /// waiting for the thread if it is behind; `None` at the end or once
    /// stopped. `seeking` asks the thread to skip predicted frames until the
    /// first keyframe after the last frame taken.
    pub fn take(&self, seeking: bool) -> Option<Frame> {
        let mut state = self.lock();
        state.seek_after = if seeking { state.last_taken } else { None };
        let mut waited = None;
        loop {
            if let Some(frame) = state.ready.pop_front() {
                state.last_taken = Some(frame.index);
                if frame.keyframe {
                    state.seek_after = None;
                }
                if let Some(started) = waited {
                    state.figures.waits += 1;
                    state.figures.wait_us += elapsed_us(started);
                }
                self.changed.notify_all();
                return Some(frame);
            }
            if state.video_done || state.stop {
                return None;
            }
            waited.get_or_insert_with(Instant::now);
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    /// A slot no draw reads any more, back to the thread.
    pub fn release(&self, slot: usize) {
        self.lock().free.push(slot);
        self.changed.notify_all();
    }

    /// The sound starts with the first frame (`0x6FEFC6`).
    pub fn start_audio(&self) {
        self.audio_started.store(true, Ordering::Release);
    }

    /// No port's thread drains the sound (its spawn refused): the reader
    /// passes the sound as it reads it, the clock runs on the timer alone
    /// and the sound counts as finished, so a full ring never holds up the
    /// pictures.
    pub fn unheard(&self) {
        self.deaf.store(true, Ordering::Release);
    }

    fn heard(&self) -> Option<&AudioRing> {
        self.ring
            .as_ref()
            .filter(|_| !self.deaf.load(Ordering::Acquire))
    }

    /// The sound's time, ms, for the clock (`0x6FED61`'s observed time): the
    /// source frames handed to the port less what it still holds, `rest`
    /// output frames at `out_rate` (`sceAudioOutGetRestSample`), so the
    /// pictures keep to what is heard rather than to what was sent (the
    /// port's 2,048-frame buffers would put them up to two ahead). `None`
    /// for a silent movie.
    pub fn audio_time(&self, rest: u32, out_rate: u32) -> Option<i32> {
        let audio = self.audio?;
        let ring = self.heard()?;
        let rate = u64::from(audio.rate.max(1));
        // The tail first: the buffer it counts is in `in_hand` by then.
        let taken = ring.position() as u64;
        let in_hand = self.in_hand.load(Ordering::Acquire) as u64;
        let held = u64::from(rest) * rate / u64::from(out_rate.max(1));
        let played = taken.saturating_sub(in_hand + held);
        Some((played * 1000 / rate) as i32)
    }

    /// The port has taken the buffer [`Stream::fill`] made last: its frames
    /// are the port's rest from here.
    pub fn handed(&self) {
        self.in_hand.store(0, Ordering::Release);
    }

    /// The source frames the port has been given.
    pub fn audio_taken(&self) -> u64 {
        self.ring.as_ref().map_or(0, |ring| ring.position() as u64)
    }

    /// `0x6FE83E` (`0x6FF039`): finished once the file's sound has all been
    /// played, the stream's count played up to its count given
    /// (`0x722DB5`'s `+8` at 0), not merely taken from the ring: the ring
    /// ended and empty, the last buffer handed and then the port's `rest`
    /// (`sceAudioOutGetRestSample`) at 0, read in that order, so a buffer
    /// handed after the port was read never counts as played. The port's
    /// thread feeds it nothing past the sound ([`Stream::audio_drained`]),
    /// so its rest runs down to 0 at the end of the last buffer. A silent
    /// movie's at once.
    pub fn audio_finished(&self, rest: impl FnOnce() -> u32) -> bool {
        if self.audio.is_none() {
            return true;
        }
        let Some(ring) = self.heard() else {
            return true;
        };
        ring.ended() && ring.len() == 0 && self.in_hand.load(Ordering::Acquire) == 0 && rest() == 0
    }

    /// The file's sound all taken from the ring, or none to take: the
    /// port's thread hands over its last buffer and feeds the port no more.
    pub fn audio_drained(&self) -> bool {
        self.heard()
            .map_or(true, |ring| ring.ended() && ring.len() == 0)
    }

    /// The threads let go: the decode stops at its next chunk, the takes
    /// return `None`.
    pub fn stop(&self) {
        self.halted.store(true, Ordering::Release);
        self.lock().stop = true;
        self.changed.notify_all();
    }

    pub fn stopped(&self) -> bool {
        self.lock().stop
    }

    /// Whether a panic of one of the decode's threads ended the movie.
    pub fn panicked(&self) -> bool {
        self.panicked.load(Ordering::Acquire)
    }

    fn halted(&self) -> bool {
        self.halted.load(Ordering::Acquire)
    }

    pub fn figures(&self) -> Figures {
        let mut figures = self.lock().figures;
        figures.underruns = u64::from(self.underruns.load(Ordering::Relaxed));
        let lead = self.lead_min.load(Ordering::Relaxed);
        figures.lead_min_ms = self
            .audio
            .filter(|_| lead != usize::MAX)
            .map(|audio| (lead as u64 * 1000 / u64::from(audio.rate.max(1))) as u32);
        figures
    }

    pub fn first_error(&self) -> Option<vp6::Error> {
        self.lock().first_error
    }

    /// A cooked movie's decoder's refusal, which ended it.
    pub fn hardware_error(&self) -> Option<i32> {
        self.lock().hardware_error
    }

    /// The port's buffer: `out`'s stereo pairs at `out_rate`, the source's
    /// frames resampled straight-line, times `level`. Silence before the
    /// sound starts and where the reader has not reached. Read from the
    /// ring, with no lock, so the port's thread never waits on the others.
    pub fn fill(&self, position: &mut f64, out: &mut [i16], out_rate: u32, level: f32) {
        out.fill(0);
        let (Some(audio), Some(ring)) = (self.audio, self.heard()) else {
            return;
        };
        if !self.audio_started.load(Ordering::Acquire) {
            return;
        }
        let step = f64::from(audio.rate) / f64::from(out_rate.max(1));
        // The end before the count: once ended, the count is the last.
        let ended = ring.ended();
        let start = ring.position();
        let frames = ring.len();
        let sample = |frame: usize, channel: usize| -> f64 {
            f64::from(ring.at(start.wrapping_add(frame), channel))
        };
        let mut underrun = 0u32;
        for pair in out.chunks_exact_mut(2) {
            let index = *position as usize;
            if index + 1 >= frames {
                // The last frame waits for its successor unless the sound
                // has ended.
                if index < frames && ended {
                    for (channel, value) in pair.iter_mut().enumerate() {
                        *value = (sample(index, channel) * f64::from(level)) as i16;
                    }
                    *position += step;
                } else {
                    underrun += 1;
                }
                continue;
            }
            let frac = *position - index as f64;
            for (channel, value) in pair.iter_mut().enumerate() {
                let a = sample(index, channel);
                let b = sample(index + 1, channel);
                *value = ((a + (b - a) * frac) * f64::from(level)).clamp(-32768.0, 32767.0) as i16;
            }
            *position += step;
        }
        // The whole frames passed leave the ring; they are in hand until
        // the port takes the buffer (before the tail moves, for
        // `audio_time`).
        let passed = (*position as usize).min(frames);
        self.in_hand.store(passed, Ordering::Release);
        ring.advance(passed);
        *position -= passed as f64;
        let left = frames - passed;
        if !ended || left > 0 {
            self.underruns.fetch_add(underrun, Ordering::Relaxed);
        }
        if !ended {
            self.lead_min.fetch_min(left, Ordering::Relaxed);
        }
    }

    /// The decode's body: the chunks after `MVhd`, each picture written into
    /// a free slot by `write`. Returns when the file ends or the stream is
    /// stopped.
    pub fn decode<R: std::io::Read + Send>(
        &self,
        chunks: Chunks<R>,
        write: impl FnMut(usize, &vp6::Picture) + Send,
    ) {
        self.decode_on(chunks, write, &|_| {});
    }

    /// [`Stream::decode`] on three threads. A reader (started here) reads
    /// the chunks up to [`READ_AHEAD_BYTES`] of pictures ahead, decodes the
    /// sound into the ring as it comes and hands the pictures' chunks on.
    /// This thread parses each picture (`vp6::Parser`); a third, started
    /// here, puts the parsed frames together (`vp6::Reconstructor`) and
    /// writes them into the slots (ours, run 0157: the Vita's one core took
    /// 41.3 ms a frame against the movies' 40, and the sound, read between
    /// the pictures, ran dry for 13.6 s of Scene01's 195). A frame's parse
    /// never waits for a picture, so the two run side by side, the parse at
    /// most [`PARSED_AHEAD`] frames ahead. The frames still reach the screen
    /// in the file's order: a frame a seek passes and one that did not parse
    /// go through the third thread too. `place` is called on each thread
    /// first, with its part.
    pub fn decode_on<R: std::io::Read + Send>(
        &self,
        chunks: Chunks<R>,
        mut write: impl FnMut(usize, &vp6::Picture) + Send,
        place: &(dyn Fn(Half) + Sync),
    ) {
        place(Half::Parse);
        let (to_build, jobs) = mpsc::sync_channel::<Job>(1);
        let (give_back, buffers) = mpsc::channel::<vp6::Parsed>();
        for _ in 0..PARSED_AHEAD {
            let _ = give_back.send(vp6::Parsed::default());
        }
        let (to_parse, pictures) = mpsc::channel::<Vec<u8>>();
        let (parsed_back, returned) = mpsc::channel::<Vec<u8>>();
        std::thread::scope(|scope| {
            let _guard = StopOnPanic(self);
            let builder = std::thread::Builder::new()
                .name("movie-build".to_string())
                .stack_size(256 * 1024)
                .spawn_scoped(scope, move || {
                    let _guard = StopOnPanic(self);
                    place(Half::Build);
                    self.build(jobs, give_back, &mut write);
                });
            let reader = builder.and_then(|_| {
                std::thread::Builder::new()
                    .name("movie-read".to_string())
                    .stack_size(128 * 1024)
                    .spawn_scoped(scope, move || {
                        let _guard = StopOnPanic(self);
                        place(Half::Read);
                        self.read(chunks, to_parse, returned);
                    })
            });
            if reader.is_err() {
                // Whatever did start lets go, and the movie ends.
                self.stop();
                return;
            }
            self.parse(pictures, parsed_back, to_build, buffers);
        });
        self.close();
    }

    /// The reader: every chunk in the file's order, the sound's decoded
    /// into the ring at once, the pictures' copied into pooled buffers and
    /// handed to the parse, which hands them back once parsed. Past
    /// [`READ_AHEAD_BYTES`] held by the parse it waits for a step of it back.
    fn read<R: std::io::Read>(
        &self,
        mut chunks: Chunks<R>,
        to_parse: mpsc::Sender<Vec<u8>>,
        returned: mpsc::Receiver<Vec<u8>>,
    ) {
        let mut sound = ea_movie::AudioDecoder::default();
        let mut pcm = Vec::new();
        let mut pool: Vec<Vec<u8>> = Vec::new();
        let mut pooled = 0usize;
        // The buffers' bytes the parse holds, by their capacity, so the
        // read-ahead bounds the memory too.
        let mut ahead = 0usize;
        'reading: loop {
            if self.halted() {
                break;
            }
            let mut waiting = ahead >= READ_AHEAD_BYTES;
            loop {
                let back = if waiting {
                    match returned.recv() {
                        Ok(back) => back,
                        Err(_) => break 'reading,
                    }
                } else {
                    match returned.try_recv() {
                        Ok(back) => back,
                        Err(_) => break,
                    }
                };
                ahead = ahead.saturating_sub(back.capacity());
                if pooled + back.capacity() <= READ_STEP_BYTES {
                    pooled += back.capacity();
                    pool.push(back);
                }
                if ahead <= READ_AHEAD_BYTES - READ_STEP_BYTES {
                    waiting = false;
                }
            }
            let Some(chunk) = chunks.next_chunk() else {
                break;
            };
            match &chunk[..4] {
                b"MV0K" | b"MV0F" => {
                    // The smallest pooled buffer the chunk fits, or a new
                    // one its size.
                    let fit = pool
                        .iter()
                        .enumerate()
                        .filter(|(_, buffer)| buffer.capacity() >= chunk.len())
                        .min_by_key(|(_, buffer)| buffer.capacity())
                        .map(|(at, _)| at);
                    let mut buffer = match fit {
                        Some(at) => {
                            let buffer = pool.swap_remove(at);
                            pooled -= buffer.capacity();
                            buffer
                        }
                        None => Vec::with_capacity(chunk.len()),
                    };
                    buffer.clear();
                    buffer.extend_from_slice(chunk);
                    ahead += buffer.capacity();
                    if to_parse.send(buffer).is_err() {
                        break;
                    }
                }
                b"SCDl" => {
                    if let (Some(audio), Some(ring)) = (self.audio, self.ring.as_ref()) {
                        pcm.clear();
                        if sound.block(&chunk[8..], audio.channels, &mut pcm).is_some() {
                            self.push_sound(ring, &pcm);
                        }
                    }
                }
                b"SCEl" => {
                    if let Some(ring) = self.ring.as_ref() {
                        ring.end();
                    }
                }
                _ => {}
            }
        }
        if let Some(ring) = self.ring.as_ref() {
            ring.end();
        }
    }

    /// A block of the sound into the ring, waiting while it is full; passed
    /// when no port drains it or the stream stops.
    fn push_sound(&self, ring: &AudioRing, pcm: &[i16]) {
        let mut at = 0;
        while at < pcm.len() {
            if self.halted() || self.deaf.load(Ordering::Acquire) {
                return;
            }
            at += ring.push(&pcm[at..]) * ring.channels();
            if at < pcm.len() {
                std::thread::sleep(RING_WAIT);
            }
        }
    }

    /// The parse: each picture's chunk in the file's order, parsed into a
    /// free buffer (or passed, while a seek skips predicted frames) and
    /// handed to the third thread, the chunk back to the reader.
    fn parse(
        &self,
        pictures: mpsc::Receiver<Vec<u8>>,
        parsed_back: mpsc::Sender<Vec<u8>>,
        to_build: mpsc::SyncSender<Job>,
        buffers: mpsc::Receiver<vp6::Parsed>,
    ) {
        let mut parser = vp6::Parser::new();
        let mut index = 0u32;
        for chunk in pictures {
            if self.lock().stop {
                break;
            }
            let keyframe = &chunk[..4] == b"MV0K";
            let frame = Frame {
                index,
                keyframe,
                slot: None,
            };
            index += 1;
            let skip = {
                let mut state = self.lock();
                if keyframe {
                    state.last_keyframe_read = Some(frame.index);
                }
                let key = state.last_keyframe_read;
                !keyframe
                    && state
                        .seek_after
                        .is_some_and(|after| key.map_or(true, |key| key <= after))
            };
            let job = if skip {
                Job::Skipped(frame)
            } else {
                let Ok(mut parsed) = buffers.recv() else {
                    break;
                };
                let started = Instant::now();
                let result = parser.parse(&chunk[8..], &mut parsed);
                let micros = elapsed_us(started).min(u64::from(u32::MAX)) as u32;
                {
                    let mut state = self.lock();
                    state.figures.parse_us += u64::from(micros);
                    state.figures.parse_us_max = state.figures.parse_us_max.max(micros);
                }
                match result {
                    Ok(()) => Job::Parsed(frame, parsed),
                    // The frame goes on as one that did not decode, its
                    // buffer back through the third.
                    Err(error) => Job::Failed(frame, error, parsed),
                }
            };
            let _ = parsed_back.send(chunk);
            if to_build.send(job).is_err() {
                break;
            }
        }
    }

    /// The third thread: each job in the file's order, a parsed frame put
    /// together and written into a free slot, its buffer handed back.
    fn build(
        &self,
        jobs: mpsc::Receiver<Job>,
        give_back: mpsc::Sender<vp6::Parsed>,
        write: &mut (impl FnMut(usize, &vp6::Picture) + Send),
    ) {
        let mut reconstructor = vp6::Reconstructor::new();
        for job in jobs {
            match job {
                Job::Skipped(frame) => {
                    let mut state = self.lock();
                    state.figures.skipped += 1;
                    state.ready.push_back(frame);
                    self.changed.notify_all();
                }
                Job::Failed(frame, error, parsed) => {
                    let _ = give_back.send(parsed);
                    let mut state = self.lock();
                    state.figures.errors += 1;
                    state.first_error.get_or_insert(error);
                    state.ready.push_back(frame);
                    self.changed.notify_all();
                }
                Job::Parsed(frame, parsed) => {
                    let slot = {
                        let mut state = self.lock();
                        loop {
                            if state.stop {
                                return;
                            }
                            if let Some(slot) = state.free.pop() {
                                break slot;
                            }
                            state = self
                                .changed
                                .wait(state)
                                .unwrap_or_else(|poison| poison.into_inner());
                        }
                    };
                    let started = Instant::now();
                    reconstructor.reconstruct(&parsed);
                    let _ = give_back.send(parsed);
                    let picture = reconstructor.picture();
                    if let Some(picture) = &picture {
                        write(slot, picture);
                    }
                    let micros = elapsed_us(started).min(u64::from(u32::MAX)) as u32;
                    let mut state = self.lock();
                    let figures = &mut state.figures;
                    figures.decode_us += u64::from(micros);
                    figures.decode_us_max = figures.decode_us_max.max(micros);
                    if frame.keyframe {
                        figures.keyframe_us_max = figures.keyframe_us_max.max(micros);
                    }
                    let shown = if picture.is_some() {
                        figures.decoded += 1;
                        Some(slot)
                    } else {
                        figures.errors += 1;
                        state.free.push(slot);
                        None
                    };
                    state.ready.push_back(Frame {
                        slot: shown,
                        ..frame
                    });
                    self.changed.notify_all();
                }
            }
        }
    }

    /// A cooked movie (`movie_mvh`, after its header chunk) decoded on two
    /// threads: a reader (started here) that decodes each `MHa0` into the
    /// ring at once, the encoder's `priming` frames dropped from the start,
    /// marks the sound's end at `MHae` and hands the access units on; and
    /// this thread, which decodes each unit in the file's order into a free
    /// slot through `video`. A seek passes the predicted pictures until the
    /// next keyframe after it, as the VP6 path's (`0x700AFF`). A refusal
    /// mid-movie ends the movie, as the original's missing chunk does
    /// (`0x7007C0`).
    pub fn decode_cooked<R: std::io::Read + Send>(
        &self,
        chunks: Chunks<R>,
        priming: usize,
        mut video: impl AuDecoder,
        audio: impl AacDecoder + Send,
        place: &(dyn Fn(Half) + Sync),
    ) {
        place(Half::Build);
        let (to_decode, units) = mpsc::sync_channel::<(bool, Vec<u8>)>(COOKED_AHEAD);
        std::thread::scope(|scope| {
            let _guard = StopOnPanic(self);
            let reader = std::thread::Builder::new()
                .name("movie-read".to_string())
                .stack_size(128 * 1024)
                .spawn_scoped(scope, move || {
                    let _guard = StopOnPanic(self);
                    place(Half::Read);
                    self.read_cooked(chunks, priming, audio, to_decode);
                });
            if reader.is_err() {
                self.stop();
                return;
            }
            let mut index = 0u32;
            for (keyframe, unit) in units {
                if self.lock().stop {
                    break;
                }
                let frame = Frame {
                    index,
                    keyframe,
                    slot: None,
                };
                index += 1;
                let skip = {
                    let mut state = self.lock();
                    if keyframe {
                        state.last_keyframe_read = Some(frame.index);
                    }
                    let key = state.last_keyframe_read;
                    !keyframe
                        && state
                            .seek_after
                            .is_some_and(|after| key.map_or(true, |key| key <= after))
                };
                if skip {
                    let mut state = self.lock();
                    state.figures.skipped += 1;
                    state.ready.push_back(frame);
                    self.changed.notify_all();
                    continue;
                }
                let slot = {
                    let mut state = self.lock();
                    loop {
                        if state.stop {
                            break None;
                        }
                        if let Some(slot) = state.free.pop() {
                            break Some(slot);
                        }
                        state = self
                            .changed
                            .wait(state)
                            .unwrap_or_else(|poison| poison.into_inner());
                    }
                };
                let Some(slot) = slot else {
                    break;
                };
                let started = Instant::now();
                let result = video.decode(slot, &unit);
                let micros = elapsed_us(started).min(u64::from(u32::MAX)) as u32;
                let mut state = self.lock();
                state.figures.decode_us += u64::from(micros);
                state.figures.decode_us_max = state.figures.decode_us_max.max(micros);
                if keyframe {
                    state.figures.keyframe_us_max = state.figures.keyframe_us_max.max(micros);
                }
                match result {
                    Ok(()) => {
                        state.figures.decoded += 1;
                        state.ready.push_back(Frame {
                            slot: Some(slot),
                            ..frame
                        });
                        self.changed.notify_all();
                    }
                    Err(code) => {
                        state.figures.errors += 1;
                        state.hardware_error.get_or_insert(code);
                        state.free.push(slot);
                        drop(state);
                        self.stop();
                        break;
                    }
                }
            }
        });
        self.close();
    }

    /// The cooked movie's reader: the sound into the ring as it is read, the
    /// pictures' units to the decode.
    fn read_cooked<R: std::io::Read>(
        &self,
        mut chunks: Chunks<R>,
        priming: usize,
        mut audio: impl AacDecoder,
        to_decode: mpsc::SyncSender<(bool, Vec<u8>)>,
    ) {
        let mut pcm = Vec::new();
        let mut priming_left = priming;
        loop {
            if self.halted() {
                break;
            }
            let Some(chunk) = chunks.next_chunk() else {
                break;
            };
            match &chunk[..4] {
                b"MHvk" | b"MHvf" => {
                    let keyframe = &chunk[..4] == b"MHvk";
                    if to_decode.send((keyframe, chunk[8..].to_vec())).is_err() {
                        break;
                    }
                }
                b"MHa0" => {
                    if let Some(ring) = self.ring.as_ref() {
                        let channels = ring.channels();
                        if !decode_sound_frame(&mut audio, &chunk[8..], channels, &mut pcm) {
                            self.lock().figures.sound_errors += 1;
                        }
                        let frames = pcm.len() / channels;
                        let dropped = priming_left.min(frames);
                        priming_left -= dropped;
                        self.push_sound(ring, &pcm[dropped * channels..]);
                    }
                }
                b"MHae" => {
                    if let Some(ring) = self.ring.as_ref() {
                        ring.end();
                    }
                }
                _ => {}
            }
        }
        if let Some(ring) = self.ring.as_ref() {
            ring.end();
        }
    }

    /// The end marked: the takes return `None` once the frames run out.
    /// The decode thread's last act, however it leaves.
    pub fn close(&self) {
        if let Some(ring) = self.ring.as_ref() {
            ring.end();
        }
        let mut state = self.lock();
        state.video_done = true;
        self.changed.notify_all();
    }
}

/// A picture's planes into a slot's (`planes`, rows `strides` bytes
/// apart): each row the picture's width, as many rows as both hold. The
/// rows stay in the decoder's order, bottom-up; the draw's mapping flips
/// them (`movie_player::mapping`).
pub fn copy_picture(picture: &vp6::Picture, planes: [&mut [u8]; 3], strides: [usize; 3]) {
    let sources = [
        (picture.y, picture.y_stride, picture.width, picture.height),
        (
            picture.u,
            picture.uv_stride,
            picture.width / 2,
            picture.height / 2,
        ),
        (
            picture.v,
            picture.uv_stride,
            picture.width / 2,
            picture.height / 2,
        ),
    ];
    for ((plane, stride), (source, source_stride, width, height)) in
        planes.into_iter().zip(strides).zip(sources)
    {
        let width = width.min(stride);
        if width == 0 {
            continue;
        }
        for (row, out) in plane.chunks_mut(stride).take(height).enumerate() {
            let start = row * source_stride;
            if let (Some(from), Some(to)) = (source.get(start..start + width), out.get_mut(..width))
            {
                to.copy_from_slice(from);
            }
        }
    }
}

fn elapsed_us(started: Instant) -> u64 {
    started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake decoder pair for a cooked movie: the units it saw by their
    /// first byte (each unit's index), and a refusal at `refuse`.
    struct Units {
        seen: std::sync::Arc<Mutex<Vec<u8>>>,
        refuse: Option<u8>,
    }

    impl AuDecoder for Units {
        fn decode(&mut self, _slot: usize, unit: &[u8]) -> Result<(), i32> {
            if Some(unit[0]) == self.refuse {
                return Err(-0x7F9D_FFF9);
            }
            self.seen.lock().unwrap().push(unit[0]);
            Ok(())
        }
    }

    /// Each "AAC frame" is 1,024 stereo frames of its first byte.
    struct Tones;

    impl AacDecoder for Tones {
        fn decode(&mut self, frame: &[u8], out: &mut Vec<i16>) -> Option<usize> {
            out.extend(std::iter::repeat(i16::from(frame[0])).take(2 * 1024));
            Some(1024)
        }
    }

    /// A cooked file: `pictures` units (a keyframe every tenth), each two
    /// sound frames a second ahead, the sound's end.
    fn cooked_file(pictures: u8) -> Vec<u8> {
        let movie = crate::movie_mvh::Cooked {
            header: crate::movie_mvh::Header {
                version: 1,
                width: 16,
                height: 16,
                frames: u32::from(pictures),
                rate_numerator: 25,
                rate_denominator: 1,
                audio_rate: 48_000,
                channels: 2,
                priming: 1024,
                ..Default::default()
            },
            pictures: (0..pictures)
                .map(|k| (k % 10 == 0, vec![k, 0x41]))
                .collect(),
            sound: (0..u16::from(pictures) * 2)
                .map(|k| vec![(k % 100) as u8 + 1])
                .collect(),
            checks: Vec::new(),
        };
        crate::movie_mvh::write(&movie)
    }

    fn cooked_stream(
        pictures: u8,
        refuse: Option<u8>,
    ) -> (
        Stream,
        std::sync::Arc<Mutex<Vec<u8>>>,
        Chunks<std::io::Cursor<Vec<u8>>>,
    ) {
        let audio = AudioHeader {
            channels: 2,
            rate: 48_000,
            samples: 0,
        };
        let mut chunks = Chunks::new(std::io::Cursor::new(cooked_file(pictures)));
        assert_eq!(&chunks.next_chunk().unwrap()[..4], b"MHhd");
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let _ = refuse;
        (Stream::new(4, Some(audio)), seen, chunks)
    }

    /// Every unit decoded in the file's order into a slot, the sound in the
    /// ring less its priming (the first frame's 1,024 dropped), its end
    /// marked.
    #[test]
    fn a_cooked_movie_decodes_in_order() {
        let (stream, seen, chunks) = cooked_stream(30, None);
        stream.start_audio();
        std::thread::scope(|scope| {
            let units = Units {
                seen: std::sync::Arc::clone(&seen),
                refuse: None,
            };
            scope.spawn(|| stream.decode_cooked(chunks, 1024, units, Tones, &|_| {}));
            let mut taken = Vec::new();
            let mut out = vec![0i16; 2 * 512];
            let mut position = 0.0;
            while let Some(frame) = stream.take(false) {
                taken.push(frame.index);
                if let Some(slot) = frame.slot {
                    stream.release(slot);
                }
                stream.fill(&mut position, &mut out, 48_000, 1.0);
                stream.handed();
            }
            assert_eq!(taken, (0..30).collect::<Vec<u32>>());
        });
        assert_eq!(*seen.lock().unwrap(), (0..30).collect::<Vec<u8>>());
        let figures = stream.figures();
        assert_eq!((figures.decoded, figures.errors), (30, 0));
        assert!(stream.audio_drained() || stream.audio_taken() > 0);
    }

    /// The priming is dropped: the ring's first sound is the second ADTS
    /// frame's.
    #[test]
    fn the_priming_is_dropped() {
        let (stream, _, chunks) = cooked_stream(3, None);
        let ring = stream.ring.as_ref().unwrap();
        stream.read_cooked(chunks, 1024, Tones, mpsc::sync_channel(64).0);
        assert_eq!(ring.at(ring.position(), 0), 2, "the second frame's tone");
        assert_eq!(ring.len(), 5 * 1024);
        assert!(ring.ended());
    }

    /// A refused sound frame is a frame's silence in its place: the same
    /// frames in the ring as with none refused, and counted.
    #[test]
    fn a_refused_sound_frame_is_silence() {
        struct RefuseThird(u32);
        impl AacDecoder for RefuseThird {
            fn decode(&mut self, frame: &[u8], out: &mut Vec<i16>) -> Option<usize> {
                self.0 += 1;
                if self.0 == 3 {
                    out.push(99);
                    return None;
                }
                Tones.decode(frame, out)
            }
        }
        let (whole, _, chunks) = cooked_stream(3, None);
        whole.read_cooked(chunks, 1024, Tones, mpsc::sync_channel(64).0);
        let (stream, _, chunks) = cooked_stream(3, None);
        stream.read_cooked(chunks, 1024, RefuseThird(0), mpsc::sync_channel(64).0);
        let (full, ring) = (whole.ring.as_ref().unwrap(), stream.ring.as_ref().unwrap());
        assert_eq!(ring.len(), full.len());
        assert_eq!(ring.len(), 5 * 1024);
        let start = ring.position();
        // The priming (frame 1) dropped: frame 2's tone, frame 3's silence,
        // then frame 4's.
        assert_eq!(ring.at(start, 0), 2);
        for frame in 1024..2048 {
            for channel in 0..2 {
                assert_eq!(ring.at(start + frame, channel), 0, "frame {frame}");
            }
        }
        assert_eq!(full.at(full.position() + 1024, 0), 3);
        assert_eq!(ring.at(start + 2048, 0), 4);
        assert_eq!(stream.figures().sound_errors, 1);
        assert_eq!(whole.figures().sound_errors, 0);
    }

    /// A seek passes the predicted units until the next keyframe, which is
    /// decoded; a refusal ends the movie with its code.
    #[test]
    fn a_seek_and_a_refusal() {
        let (stream, seen, chunks) = cooked_stream(30, Some(25));
        std::thread::scope(|scope| {
            let units = Units {
                seen: std::sync::Arc::clone(&seen),
                refuse: Some(25),
            };
            scope.spawn(|| stream.decode_cooked(chunks, 0, units, Tones, &|_| {}));
            let first = stream.take(false).unwrap();
            stream.release(first.slot.unwrap());
            let mut indices = Vec::new();
            let mut seeking = true;
            while let Some(frame) = stream.take(seeking) {
                seeking = false;
                indices.push((frame.index, frame.slot.is_some()));
                if let Some(slot) = frame.slot {
                    stream.release(slot);
                }
            }
            // Frames 1 to 9 may have been decoded before the seek reached
            // the thread; once it did, none past it until 10.
            let after: Vec<u32> = indices
                .iter()
                .filter(|(index, decoded)| *decoded && *index > 0)
                .map(|(index, _)| *index)
                .collect();
            assert!(after.contains(&10), "{indices:?}");
            assert!(!after.contains(&25), "the refused unit is not shown");
            assert!(indices.iter().all(|(index, _)| *index < 25), "{indices:?}");
        });
        assert_eq!(stream.hardware_error(), Some(-0x7F9D_FFF9));
    }
    use crate::movie_player::{Player, Step};
    use std::sync::Arc;

    const MOVIES: &str = "../nfsu2/MOVIES";

    /// A whole movie through the thread, the screen ticking a steady
    /// 60 Hz clock and the port draining at 48 kHz: every frame shown is the
    /// one-thread decode's picture of that index, in order; the sound is
    /// taken to its header's count; the movie completes.
    #[test]
    fn a_movie_plays_through_the_thread() {
        let Ok(file) = std::fs::read(format!("{MOVIES}/Scene16.vp6")) else {
            return;
        };
        let movie = ea_movie::parse(&file).expect("Scene16");
        let mut decoder = vp6::Decoder::new();
        let wanted: Vec<u32> = movie
            .video
            .iter()
            .map(|(_, payload)| {
                decoder.decode(payload).expect("decode");
                vp6::picture_crc(&decoder.picture().expect("picture"))
            })
            .collect();

        const SLOTS: usize = 7;
        let mut chunks = Chunks::new(std::io::Cursor::new(file.clone()));
        let head = ea_movie::header(chunks.next_chunk().expect("MVhd")).expect("header");
        let stream = Arc::new(Stream::new(SLOTS, movie.audio));
        let crcs = Arc::new(Mutex::new(vec![0u32; SLOTS]));
        let thread = {
            let stream = Arc::clone(&stream);
            let crcs = Arc::clone(&crcs);
            std::thread::spawn(move || {
                stream.decode(chunks, |slot, picture| {
                    crcs.lock().unwrap()[slot] = vp6::picture_crc(picture);
                })
            })
        };

        let mut player = Player::new(head.rate, movie.audio.is_some());
        let mut shown = Vec::new();
        let mut position = 0.0;
        let mut out = vec![0i16; 2 * 800];
        let mut ms = 0.0f64;
        let mut held: Option<usize> = None;
        loop {
            let mut popped = Vec::new();
            let step = player.tick(
                ms as u32,
                stream.audio_time(0, 48_000),
                stream.audio_finished(|| 0),
                |seeking| {
                    let frame = stream.take(seeking)?;
                    popped.push(frame);
                    Some((frame, frame.keyframe))
                },
            );
            let new = match step {
                Step::Start(frame) => {
                    stream.start_audio();
                    Some(frame)
                }
                Step::Show(frame) => Some(frame),
                Step::Hold => None,
                Step::Complete => break,
            };
            for frame in &popped {
                if Some(*frame) != new {
                    if let Some(slot) = frame.slot {
                        stream.release(slot);
                    }
                }
            }
            if let Some(frame) = new {
                let slot = frame.slot.expect("decoded");
                assert_eq!(crcs.lock().unwrap()[slot], wanted[frame.index as usize]);
                shown.push(frame.index);
                if let Some(old) = held.replace(slot) {
                    stream.release(old);
                }
            }
            // A 60 Hz frame of sound: 800 pairs at 48 kHz, played at once.
            stream.fill(&mut position, &mut out, 48_000, 1.0);
            stream.handed();
            ms += 1000.0 / 60.0;
            assert!(ms < 600_000.0, "never completed");
        }
        thread.join().expect("decode thread");
        let figures = stream.figures();
        assert_eq!(figures.errors, 0);
        assert_eq!(figures.decoded as usize, movie.video.len());
        assert!(shown.windows(2).all(|pair| pair[0] < pair[1]), "in order");
        assert_eq!(*shown.last().unwrap() as usize, movie.video.len() - 1);
        // At 60 Hz against 25 fps no frame is passed over.
        assert_eq!(shown.len(), movie.video.len());
        assert_eq!(
            stream.audio_taken(),
            u64::from(movie.audio.expect("audio").samples)
        );
    }

    /// A picture copied into planes as wide as it and taller: its rows in
    /// order, the rest left as they were.
    #[test]
    fn a_picture_copies_row_by_row() {
        let Ok(file) = std::fs::read(format!("{MOVIES}/blank.vp6")) else {
            return;
        };
        let movie = ea_movie::parse(&file).expect("blank");
        let mut decoder = vp6::Decoder::new();
        decoder.decode(movie.video[0].1).expect("frame 0");
        let picture = decoder.picture().expect("picture");
        let (width, height) = (picture.width, picture.height);
        assert_eq!((width, height), (640, 480));
        let mut y = vec![7u8; 640 * 512];
        let mut u = vec![7u8; 320 * 256];
        let mut v = vec![7u8; 320 * 256];
        copy_picture(&picture, [&mut y, &mut u, &mut v], [640, 320, 320]);
        for row in [0, 239, 479] {
            assert_eq!(
                &y[row * 640..][..640],
                &picture.y[row * picture.y_stride..][..640]
            );
        }
        assert_eq!(
            &v[239 * 320..][..320],
            &picture.v[239 * picture.uv_stride..][..320]
        );
        assert!(y[480 * 640..].iter().all(|&b| b == 7));
        assert!(u[240 * 320..].iter().all(|&b| b == 7));
    }

    /// What the screen gets of a movie whose decode panics: the first take's
    /// answer, waited for no longer than a minute.
    fn first_take(stream: Stream, decode: impl FnOnce(&Stream) + Send + 'static) -> Option<Frame> {
        let stream = Arc::new(stream);
        let thread = {
            let stream = Arc::clone(&stream);
            std::thread::spawn(move || decode(&stream))
        };
        let (send, taken) = mpsc::channel();
        let screen = Arc::clone(&stream);
        std::thread::spawn(move || send.send(screen.take(false)));
        let first = taken
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the screen is answered");
        assert!(thread.join().is_err(), "the panic goes on to the thread");
        assert!(stream.panicked() && stream.stopped());
        first
    }

    /// A panic in the decode ends the movie, before its first picture too,
    /// where nothing drains the sound yet and the reader waits on its full
    /// ring: a cook's decoder's, and the VP6's third thread's.
    #[test]
    fn a_panic_ends_the_movie() {
        struct Panics;
        impl AuDecoder for Panics {
            fn decode(&mut self, _slot: usize, _unit: &[u8]) -> Result<(), i32> {
                panic!("a decoder's fault")
            }
        }
        // Ten seconds of sound, over what the ring holds.
        let (stream, _, chunks) = cooked_stream(250, None);
        assert!(250 * 2 * 1024 > stream.ring.as_ref().unwrap().capacity());
        let first = first_take(stream, |stream| {
            stream.decode_cooked(chunks, 0, Panics, Tones, &|_| {})
        });
        assert!(first.is_none());

        let Ok(file) = std::fs::read(format!("{MOVIES}/Scene16.vp6")) else {
            return;
        };
        let audio = ea_movie::parse(&file).expect("Scene16").audio;
        assert!(audio.is_some());
        let mut chunks = Chunks::new(std::io::Cursor::new(file));
        chunks.next_chunk();
        let first = first_take(Stream::new(3, audio), |stream| {
            stream.decode(chunks, |_, _| panic!("a picture's fault"))
        });
        assert!(first.is_none());
    }

    /// A seek: the thread passes predicted frames undecoded while the
    /// screen seeks, and decodes from the next keyframe on.
    #[test]
    fn a_seek_skips_to_the_keyframe() {
        let Ok(file) = std::fs::read(format!("{MOVIES}/Scene16.vp6")) else {
            return;
        };
        let movie = ea_movie::parse(&file).expect("Scene16");
        let keys: Vec<usize> = movie
            .video
            .iter()
            .enumerate()
            .filter(|(_, (key, _))| *key)
            .map(|(index, _)| index)
            .collect();
        assert!(keys.len() >= 2);
        let mut chunks = Chunks::new(std::io::Cursor::new(file.clone()));
        chunks.next_chunk();
        let stream = Arc::new(Stream::new(3, None));
        let thread = {
            let stream = Arc::clone(&stream);
            std::thread::spawn(move || stream.decode(chunks, |_, _| {}))
        };
        // Frame 0, then a seek from frame 1 to the second keyframe.
        let first = stream.take(false).expect("frame 0");
        stream.release(first.slot.expect("decoded"));
        let mut passed = 0;
        let found = loop {
            let frame = stream.take(passed > 0).expect("a frame");
            if let Some(slot) = frame.slot {
                stream.release(slot);
            }
            if frame.keyframe {
                break frame;
            }
            passed += 1;
        };
        assert_eq!(found.index as usize, keys[1]);
        assert!(found.slot.is_some());
        // The frame after the keyframe decodes from it.
        let next = stream.take(false).expect("after the keyframe");
        assert!(next.slot.is_some(), "{next:?}");
        stream.stop();
        thread.join().expect("decode thread");
        let figures = stream.figures();
        assert!(figures.skipped > 0, "{figures:?}");
        assert_eq!(figures.errors, 0);
    }

    /// The ring between two threads: a million frames written in blocks of
    /// 1 to 1,499 (some longer than the ring's 1,024) and read in parts,
    /// wrapping the ring about a thousand times; every frame read once and
    /// in order.
    #[test]
    fn audio_ring_spsc() {
        const FRAMES: u32 = 1_000_000;
        let ring = Arc::new(AudioRing::new(1000, 2));
        assert_eq!(ring.capacity(), 1024);
        let writer = {
            let ring = Arc::clone(&ring);
            std::thread::spawn(move || {
                let mut next = 0u32;
                let mut size = 1u32;
                let mut block = Vec::new();
                while next < FRAMES {
                    let count = size.min(FRAMES - next);
                    block.clear();
                    for n in next..next + count {
                        block.extend([n as u16 as i16, (n >> 16) as u16 as i16]);
                    }
                    let mut at = 0;
                    while at < block.len() {
                        at += 2 * ring.push(&block[at..]);
                        if at < block.len() {
                            std::thread::yield_now();
                        }
                    }
                    next += count;
                    size = size * 7 % 1499 + 1;
                }
                ring.end();
            })
        };
        let mut expected = 0u32;
        loop {
            let ended = ring.ended();
            let start = ring.position();
            let queued = ring.len();
            let take = queued.min(1 + expected as usize % 700);
            for frame in 0..take {
                let low = ring.at(start.wrapping_add(frame), 0) as u16 as u32;
                let high = ring.at(start.wrapping_add(frame), 1) as u16 as u32;
                assert_eq!(high << 16 | low, expected);
                expected += 1;
            }
            ring.advance(take);
            if ended && take == queued {
                break;
            }
            if take == 0 {
                std::thread::yield_now();
            }
        }
        writer.join().expect("writer");
        assert_eq!(expected, FRAMES);
        assert_eq!(ring.len(), 0);
    }

    /// The clock counts what has been heard: a buffer in hand is not, nor
    /// what the port still holds. 2,048 port frames at 48 kHz are 1,365 of
    /// the source's 32 kHz.
    #[test]
    fn audio_time_counts_what_the_port_holds() {
        let audio = AudioHeader {
            channels: 2,
            rate: 32_000,
            samples: 32_000,
        };
        let stream = Stream::new(1, Some(audio));
        stream
            .ring
            .as_ref()
            .expect("ring")
            .push(&vec![100i16; 2 * 32_000]);
        assert_eq!(stream.audio_time(0, 48_000), Some(0));
        stream.start_audio();
        let mut position = 0.0;
        let mut out = vec![0i16; 2 * 2048];
        stream.fill(&mut position, &mut out, 48_000, 1.0);
        assert!(out.iter().all(|&sample| sample == 100));
        assert_eq!(stream.audio_taken(), 1365);
        // Filled, not yet taken by the port.
        assert_eq!(stream.audio_time(0, 48_000), Some(0));
        stream.handed();
        // Taken, all of it still in the port; half played; all played.
        assert_eq!(stream.audio_time(2048, 48_000), Some(0));
        assert_eq!(stream.audio_time(1024, 48_000), Some(683 * 1000 / 32_000));
        assert_eq!(stream.audio_time(0, 48_000), Some(1365 * 1000 / 32_000));
        // The next filled while the port plays the last 512 of the first.
        stream.fill(&mut position, &mut out, 48_000, 1.0);
        assert_eq!(stream.audio_taken(), 2730);
        assert_eq!(stream.audio_time(512, 48_000), Some(1024 * 1000 / 32_000));
        let figures = stream.figures();
        assert_eq!(figures.underruns, 0);
        assert_eq!(figures.lead_min_ms, Some((32_000 - 2730) * 1000 / 32_000));
        assert_eq!(Stream::new(1, None).audio_time(0, 48_000), None);
    }

    /// The sound is finished once played, not once taken (`0x6FF039`): the
    /// last buffer filled and the ring empty, it is not while the buffer is
    /// in hand, nor while the port holds any of it, and is once the port
    /// has run down. The port is read last. A silent movie's at once.
    #[test]
    fn audio_finishes_when_the_port_has_played_it() {
        let audio = AudioHeader {
            channels: 2,
            rate: 32_000,
            samples: 1000,
        };
        let stream = Stream::new(1, Some(audio));
        let ring = stream.ring.as_ref().expect("ring");
        ring.push(&vec![100i16; 2 * 1000]);
        ring.end();
        stream.start_audio();
        assert!(!stream.audio_drained());
        assert!(!stream.audio_finished(|| 0));
        let mut position = 0.0;
        let mut out = vec![0i16; 2 * 2048];
        stream.fill(&mut position, &mut out, 48_000, 1.0);
        assert_eq!(stream.audio_taken(), 1000);
        assert!(stream.audio_drained());
        // Filled, not yet handed: the port, empty, is never asked.
        assert!(!stream.audio_finished(|| panic!("the port read first")));
        stream.handed();
        assert!(!stream.audio_finished(|| 2048));
        assert!(!stream.audio_finished(|| 1));
        assert!(stream.audio_finished(|| 0));
        assert_eq!(stream.figures().underruns, 0);
        assert!(Stream::new(1, None).audio_finished(|| 2048));
        assert!(Stream::new(1, None).audio_drained());
    }

    /// The sound's own lead: for 50 frames each picture is written 60 ms
    /// late against the movie's 40 while the screen waits on them, and a
    /// port drains 2,048 frames at 48 kHz in real time. The ring stays at
    /// least 0.9 s ahead and the port is never short. Read between the
    /// pictures, as before, the sound could lead them by the pipeline's
    /// 0.3 s only, which the second these frames fall behind outruns.
    #[test]
    fn the_sound_leads_a_slow_picture() {
        let Ok(file) = std::fs::read(format!("{MOVIES}/Scene16.vp6")) else {
            return;
        };
        const SLOW: u32 = 50;
        let mut chunks = Chunks::new(std::io::Cursor::new(file));
        let head = ea_movie::header(chunks.next_chunk().expect("MVhd")).expect("header");
        let audio = chunks.next_chunk().and_then(ea_movie::audio_header_chunk);
        assert!(audio.is_some());
        let stream = Arc::new(Stream::new(7, audio));
        let written = Arc::new(AtomicU32::new(0));
        let decode = {
            let stream = Arc::clone(&stream);
            let written = Arc::clone(&written);
            std::thread::spawn(move || {
                stream.decode(chunks, |_, _| {
                    if written.load(Ordering::Relaxed) < SLOW {
                        std::thread::sleep(Duration::from_millis(60));
                    }
                    written.fetch_add(1, Ordering::Relaxed);
                })
            })
        };
        let port = {
            let stream = Arc::clone(&stream);
            std::thread::spawn(move || {
                const FRAMES: usize = 2048;
                let period = Duration::from_micros(FRAMES as u64 * 1_000_000 / 48_000);
                let mut out = vec![0i16; 2 * FRAMES];
                let mut position = 0.0;
                let mut due = Instant::now();
                while !stream.stopped() {
                    stream.fill(&mut position, &mut out, 48_000, 1.0);
                    stream.handed();
                    due += period;
                    if let Some(wait) = due.checked_duration_since(Instant::now()) {
                        std::thread::sleep(wait);
                    }
                }
            })
        };
        let mut player = Player::new(head.rate, true);
        let origin = Instant::now();
        let mut held: Option<usize> = None;
        while written.load(Ordering::Relaxed) < SLOW {
            let mut popped = Vec::new();
            let step = player.tick(
                origin.elapsed().as_millis() as u32,
                stream.audio_time(0, 48_000),
                stream.audio_finished(|| 0),
                |seeking| {
                    let frame = stream.take(seeking)?;
                    popped.push(frame);
                    Some((frame, frame.keyframe))
                },
            );
            let new = match step {
                Step::Start(frame) => {
                    stream.start_audio();
                    Some(frame)
                }
                Step::Show(frame) => Some(frame),
                Step::Hold => None,
                Step::Complete => break,
            };
            for frame in &popped {
                if Some(*frame) != new {
                    if let Some(slot) = frame.slot {
                        stream.release(slot);
                    }
                }
            }
            if let Some(slot) = new.and_then(|frame| frame.slot) {
                if let Some(old) = held.replace(slot) {
                    stream.release(old);
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        stream.stop();
        decode.join().expect("decode thread");
        port.join().expect("port thread");
        let figures = stream.figures();
        assert!(written.load(Ordering::Relaxed) >= SLOW, "{figures:?}");
        assert_eq!(figures.underruns, 0, "{figures:?}");
        let lead = figures.lead_min_ms.expect("the sound played");
        assert!(lead >= 900, "{figures:?}");
    }
}
