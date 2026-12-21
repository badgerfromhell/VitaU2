//! The engine, out loud: the car's own Ginsu, into the one sum.
//!
//! **The original's player** (`0x466D30`), set up by `0x467160` and steered
//! by `0x467230`. A Ginsu is a recorded run from idle to the limiter, cut
//! into grains of one engine cycle each, and the player plays it **as it was
//! recorded**: forward, at its own sample rate, never stretched. The engine
//! speed only says *where* in the recording to be. `0x466840` reads the rpm
//! into a sample position through the file's first table, and the player keeps
//! its playhead near that position by jumping it whole grains - whole engine
//! cycles - back or forward, landing at the same point in the cycle, with a
//! short linear crossfade.
//!
//! It works in blocks of `rate * 0.011` samples and jumps at most once every
//! `rate * 0.011` (`0x788894` and `0x788890`), with an 18-sample crossfade at
//! 36 kHz (`rate * 0.0005`, `0x788898`). The target slides to a new rpm over
//! 60 ms: the controllers at `0x473E60` and `0x474030` hand `0x467230` 60.0.
//! Every cycle plays at the speed it was recorded at, so the pitch is right,
//! and nothing is stretched, so a fast rev stays smooth.
//!
//! **v49 to v53 did something else**: they stretched one grain to the
//! engine's firing rate, chose it once per 21 ms buffer and changed it
//! mid-cycle, and a held rpm looped that one cycle. That was the "scaling"
//! heard when revving after run 0040, and a looped cycle is thin.
//!
//! The output port runs at 48 kHz and the recordings at 36 or 24 kHz, so each
//! player's blocks are read out through a linear interpolator, which is the
//! resampling the original's mixer does on the way to the device: each Ginsu
//! child is a mixer stream (`0x47D740` to `0x4778C0` to `0x7231D4`, at the
//! recording's own rate, one channel, two buffers queued and refilled by
//! `0x466D30`), every lane's resampler is made by `0x729DA2` (by way of
//! `0x724D81` and `0x724D0E`), and at the game's quality 25 its compare
//! (`0x729DD2`) has `0x72D369` install the linear `0x7337D0`, never the
//! cubic. The AEMS voices go through the same read ([`aems::lerp32`]). The
//! phase here is an f64 where the original's has 16 bits; the 48 kHz step is
//! the port's own anyway, and the two differ by under 2^-16 of a sample.
//!
//! **The mixer is the original's** (`aems`, item 37): the physics rpm goes
//! onto the row's own scale first, the car's idle to its limiter becoming
//! the row's `min_rpm` to `max_rpm`, and both Ginsu voices are steered by
//! that and levelled by the mixer, which sets them against the AEMS layer's
//! voices out of the car's `ENG_MB` bank: 85% AEMS while the rpm holds, the
//! Ginsu taking over while it moves, the decel recording off the throttle,
//! and at the limiter the engine ducked to 15% under the bank's own limiter
//! loop. Until 2026-09-26 this module played the Ginsu alone at full level,
//! swung to the decel recording by a rule of its own, and pitched it down
//! below the recording and up above it to follow the physics rpm; the
//! original needs none of that, because the sound's rpm never leaves the
//! recording. That pitch-up was item 61's "one squeal": the original's
//! answer there is the limiter's loop.
//!
//! The gear change's and the acceleration transient's holds on the engine
//! are the mixer's (`gear_change`, `accel_trans`), the turbo and sweetener
//! layers `car_sounds`'. Still not modelled: the single mixer's throttle
//! low-pass beyond the one-pole [`Muffler`] (two rows).
//!
//! **The levels** (MIX G1): the engine channel's gain is inside each
//! voice's level, as the original's ([`aems::Mixer::set_channel`],
//! `0x474310`, `0x473E60`), and with it the options: Master and Engine
//! Volume reach that channel through the mix maps' MasterVol (`0x471970`,
//! N35), so the options' scale is 1 there and no option is applied twice.
//! Without the maps the scale carries them (ours, on MasterVol's curve). It
//! multiplies the dry and wet sum in f32, ramped over 16 frames at a change
//! ([`ramp`]);
//! the racers' engines add in f32 after it, each at its own channel and the
//! options' scale; then the one clip ([`clip`]), since the one sum (below)
//! the clip of every source's sum. The port stays at full. Until 2026-10-20
//! the mix was clipped to 16 bits first and the channel and Engine Volume
//! applied on the port afterwards (`sceAudioOutSetVolume` at each change),
//! so the clip was heard at any Engine Volume (2,703 full-scale samples in
//! run 0178 at Engine 23), and the racers were added into the clipped
//! buffer at their gain over the player's.
//!
//! v49 shipped with a wrong decoder and heard nothing at all. The silence was
//! not the decode: `sceAudioOutOpenPort` takes one of nine fixed frequencies
//! and the Ginsu's 36 kHz is not among them, so the port never opened.
//!
//! **One sum** (MIX G7, canon `0x7292BC`..`0x729573`, `0x72CAC7`): the
//! engine has no port of its own. Its thread renders its grains as before,
//! the player's engine, its reverb's return and the racers' at their levels,
//! and pushes them unclipped into a ring (`sound_bank::EngineRing`) that the
//! sound thread pulls a 960-frame tick at a time into the one f32 sum with
//! the effects, the front end and the music (`sound_bank::Output`), clipped
//! there once. The thread of its own is ours (ruling 38, the CPU split
//! across cores 1 and 2). Until 2026-10-21 the engine had its own BGM port,
//! clipped alone, the Vita's mixer summing it with the others; a BGM port is
//! also the one the Vita mutes for the owner's own background music.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::aems;
use crate::car_audio::Ginsu;
use crate::reverb_fx;

/// Frames the engine renders at a time. 1,024 at 48 kHz is about 21 ms,
/// which is slack enough that a streaming hitch cannot starve the port.
/// Kept since the one sum (MIX G7): the grains are the same as when they
/// went to the engine's own port, and the ring (`sound_bank::EngineRing`)
/// cuts them into the sum's ticks, so the engine sounds sample for sample
/// as it did.
pub const GRAIN_FRAMES: usize = 1024;

/// The port's sample rate.
///
/// `sceAudioOutOpenPort` accepts 8000, 11025, 12000, 16000, 22050, 24000,
/// 32000, 44100 or 48000 and nothing else. v49 asked for the Ginsu's own
/// 36,000, got `SCE_AUDIO_OUT_ERROR_INVALID_SAMPLE_FREQ` and returned from
/// the thread without a sound or a log line.
pub const OUTPUT_RATE: i32 = 48_000;

/// `sceAudioOut`'s full scale, which every port is set to, and the ceiling
/// the slider offers.
pub const VOLUME_MAX: i32 = 32_768;

/// The player's block, in seconds of its recording (`0x788894`).
const BLOCK_SECONDS: f32 = 0.011;
/// The least time between two jumps (`0x788890`).
const JUMP_SPACING_SECONDS: f32 = 0.011;
/// The crossfade across a jump (`0x788898`).
const CROSSFADE_SECONDS: f32 = 0.0005;
/// How long the target takes to slide to a new rpm, in milliseconds: the
/// 60.0 both controllers pass `0x467230`.
const STEER_MS: f32 = 60.0;

/// A sound thread's timing since it was last read (item 91, ours): the
/// worst gap between two buffers' starts and the worst render, in
/// microseconds, the buffers whose render ran past their own length, and
/// the samples written at full scale. Garbled peaks are either clipping or a
/// buffer late to the port; this tells them apart.
///
/// Since MIX G5 (ours) also the renders' spread ([`RENDER_BUCKETS`] of the
/// thread's bucket, [`RENDER_BUCKET_US`] unless made with
/// [`Timing::with_bucket_us`], for the mean and the 99th percentile), the
/// buffers that found the port empty (`dry`, [`Timing::starved`]: its
/// `sceAudioOutGetRestSample` 0 just before the buffer went in, after the
/// first, the movie sound's test), and the largest sum before the one clip
/// with the voices sounding in its buffer: a starved port, a hot sum and a
/// click each read differently. Written on the audio thread, read on the
/// main one: atomics only, never a lock.
#[derive(Default)]
pub struct Timing {
    worst_gap_us: AtomicU32,
    worst_render_us: AtomicU32,
    late: AtomicU32,
    clipped: AtomicU32,
    dry: AtomicU32,
    renders: AtomicU32,
    render_sum_us: AtomicU64,
    histogram: [AtomicU32; RENDER_BUCKETS],
    /// The largest pre-clip magnitude in 16-bit units in the high word and
    /// the voices sounding in its buffer in the low, so one `fetch_max`
    /// keeps the two together.
    peak: AtomicU64,
    /// The histogram's bucket, microseconds; 0 is [`RENDER_BUCKET_US`].
    bucket_us: u32,
}

/// The renders' histogram (MIX G5, ours): 32 buckets, the last open, a
/// millisecond each by default, which puts the open bucket past the
/// buffers of the threads that feed a port (20 and 21.3 ms); the music
/// thread's fills, 288 ms of music each, take 10 ms buckets.
pub const RENDER_BUCKETS: usize = 32;
pub const RENDER_BUCKET_US: u32 = 1_000;

/// What [`Timing::take`] hands the run log.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TimingReport {
    pub worst_gap_ms: f32,
    pub worst_render_ms: f32,
    pub late: u32,
    /// Samples at full scale after the one clip.
    pub clipped: u32,
    /// Buffers that found the port empty ([`Timing::starved`]).
    pub dry: u32,
    pub buffers: u32,
    pub mean_render_ms: f32,
    pub p99_render_ms: f32,
    /// The largest magnitude before the one clip, 16-bit units, and the
    /// voices sounding in its buffer.
    pub peak: u32,
    pub peak_voices: u32,
}

impl TimingReport {
    /// The peak against full scale (32,767), dB; none for silence.
    pub fn peak_dbfs(&self) -> Option<f32> {
        (self.peak > 0).then(|| 20.0 * (self.peak as f32 / f32::from(i16::MAX)).log10())
    }

    /// The fields MIX G5 added, for the end of a thread's line.
    pub fn line(&self) -> String {
        format!(
            "render mean {:.2} ms p99 {:.1} ms dry {} peak {} dBFS",
            self.mean_render_ms,
            self.p99_render_ms,
            self.dry,
            match self.peak_dbfs() {
                Some(db) => format!("{db:+.1}"),
                None => "-inf".to_string(),
            }
        )
    }
}

/// The `share` percentile of renders counted into `buckets` of
/// `bucket_us` each, in ms: the rank's place inside its bucket taken as
/// even, the open last bucket's `worst_us`, and never past the worst.
pub fn render_percentile(
    buckets: &[u32; RENDER_BUCKETS],
    bucket_us: u32,
    worst_us: u32,
    share: f64,
) -> f32 {
    let count: u32 = buckets.iter().sum();
    if count == 0 {
        return 0.0;
    }
    let rank = ((f64::from(count) * share).ceil() as u32).clamp(1, count);
    let mut below = 0u32;
    for (bucket, &n) in buckets.iter().enumerate() {
        if n > 0 && below + n >= rank {
            let low = bucket as u32 * bucket_us;
            let us = if bucket + 1 == RENDER_BUCKETS {
                worst_us.max(low) as f32
            } else {
                (low as f32 + bucket_us as f32 * (rank - below) as f32 / n as f32)
                    .min(worst_us.max(low) as f32)
            };
            return us / 1000.0;
        }
        below += n;
    }
    worst_us as f32 / 1000.0
}

impl Timing {
    /// A timing whose histogram buckets are `bucket_us` wide.
    pub fn with_bucket_us(bucket_us: u32) -> Self {
        Timing {
            bucket_us,
            ..Timing::default()
        }
    }

    /// The histogram's bucket, microseconds.
    pub fn bucket_us(&self) -> u32 {
        if self.bucket_us == 0 {
            RENDER_BUCKET_US
        } else {
            self.bucket_us
        }
    }

    /// One buffer: `gap_us` since the last one's start, `render_us` to make
    /// it, `budget_us` its length at the port's rate.
    pub fn record(&self, gap_us: u32, render_us: u32, budget_us: u32, out: &[i16]) {
        self.worst_gap_us.fetch_max(gap_us, Ordering::Relaxed);
        self.worst_render_us.fetch_max(render_us, Ordering::Relaxed);
        if render_us > budget_us {
            self.late.fetch_add(1, Ordering::Relaxed);
        }
        self.renders.fetch_add(1, Ordering::Relaxed);
        self.render_sum_us
            .fetch_add(u64::from(render_us), Ordering::Relaxed);
        let bucket = ((render_us / self.bucket_us()) as usize).min(RENDER_BUCKETS - 1);
        self.histogram[bucket].fetch_add(1, Ordering::Relaxed);
        let clipped = out
            .iter()
            .filter(|&&sample| sample == i16::MAX || sample == i16::MIN)
            .count() as u32;
        if clipped > 0 {
            self.clipped.fetch_add(clipped, Ordering::Relaxed);
        }
    }

    /// A buffer that found the port empty: its `sceAudioOutGetRestSample`
    /// 0 just before it went in, after the thread's first (the movie
    /// sound's test, `3ff070d`). A port's queue under a period can run out
    /// on a wake late by less than half a buffer, which no gap threshold
    /// sees; until 2026-10-20 `dry` was gaps over a buffer and a half.
    pub fn starved(&self) {
        self.dry.fetch_add(1, Ordering::Relaxed);
    }

    /// One buffer's largest magnitude before its clip, in 16-bit units (a
    /// sum over full scale is over 32,767), and the voices it sounded.
    pub fn peak(&self, magnitude: f32, voices: u32) {
        let magnitude = if magnitude.is_finite() {
            magnitude.abs().round().min(u32::MAX as f32) as u32
        } else {
            u32::MAX
        };
        if magnitude > 0 {
            self.peak.fetch_max(
                u64::from(magnitude) << 32 | u64::from(voices),
                Ordering::Relaxed,
            );
        }
    }

    /// Everything since the last call; each reset.
    pub fn take(&self) -> TimingReport {
        let take = |counter: &AtomicU32| counter.swap(0, Ordering::Relaxed);
        let worst_render_us = take(&self.worst_render_us);
        let buckets: [u32; RENDER_BUCKETS] = std::array::from_fn(|k| take(&self.histogram[k]));
        let renders = take(&self.renders);
        let sum_us = self.render_sum_us.swap(0, Ordering::Relaxed);
        let peak = self.peak.swap(0, Ordering::Relaxed);
        TimingReport {
            worst_gap_ms: take(&self.worst_gap_us) as f32 / 1000.0,
            worst_render_ms: worst_render_us as f32 / 1000.0,
            late: take(&self.late),
            clipped: take(&self.clipped),
            dry: take(&self.dry),
            buffers: renders,
            mean_render_ms: if renders > 0 {
                sum_us as f32 / renders as f32 / 1000.0
            } else {
                0.0
            },
            p99_render_ms: render_percentile(&buckets, self.bucket_us(), worst_render_us, 0.99),
            peak: (peak >> 32) as u32,
            peak_voices: peak as u32,
        }
    }
}

/// The largest magnitude of `left` and `right`, the engine's sum before its
/// clip (MIX G5's peak).
pub fn peak_stereo(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .chain(right.iter())
        .fold(0.0f32, |peak, value| peak.max(value.abs()))
}

/// What the audio thread reads each time it fills a buffer.
pub struct EngineVoice {
    /// Engine speed in rpm, as bits of an `f32`.
    rpm: AtomicU32,
    /// The throttle, 0 to 1, as bits of an `f32`.
    throttle: AtomicU32,
    /// The engine object's channel 0, 0 to 32,767 (`0x473E78`), which the
    /// mixer puts inside the voices' levels (MIX G1).
    channel: AtomicI32,
    /// The options' scale, 0 to 1, as bits of an `f32`, over the sum before
    /// the clip: 1 with the mix maps (the options in the channel), Master
    /// and Engine Volume without them (ours).
    options: AtomicU32,
    running: AtomicBool,
    /// The world held (item 139): the pause menu or the mark's keyboard up.
    /// The thread fades the engine out over a buffer and sends silence
    /// until it is let go, its playheads standing where they were.
    paused: AtomicBool,
    /// The physics gear (reverse 0, neutral 1, first 2; `i32::MIN` for none)
    /// and the gear change's record in `GEAR_RECORDS` (`u32::MAX` for none),
    /// for the change's hold on the engine ([`crate::gear_change`]).
    gear: AtomicI32,
    gear_record: AtomicU32,
    /// The car's speed, m/s, as bits of an `f32`, for the cruise blips.
    speed: AtomicU32,
    /// What the acceleration transient reads (`accel_trans`): the physics
    /// gear's change-up point, rpm, as bits of an `f32`, and the dyno
    /// (`0x89E7B0` 8, bit 0) and the intro's or the dyno's hold on the
    /// engine (bit 1).
    change_up: AtomicU32,
    accel_flags: AtomicU32,
    /// The engine's idle and limiter, rpm, for the mixer's scale. One lock
    /// rather than two atomics, so the thread never reads one car's idle
    /// with another setup's limiter.
    limits: Mutex<(f32, f32)>,
    /// The reverb (item 38, `reverb`): the streams' FX send, 0 to 127, and
    /// their dry byte (`0x473E60`); -1 with the reverb off.
    reverb_wet: AtomicI32,
    reverb_dry: AtomicI32,
    /// A program for the FX bus, or its removal, taken at the next block.
    reverb_program: Mutex<Option<Option<Box<reverb_fx::Graph>>>>,
    /// The program the bus let go of, handed back for the game to free (the
    /// push's group 34; the original builds and frees its programs on the
    /// game's thread, `0x4632C0` to `0x721A3C`).
    retired_reverb: Mutex<Option<Box<reverb_fx::Graph>>>,
    /// The thread's timing (item 91): its renders, a grain each, since the
    /// one sum (MIX G7) its peak before the sum and no port of its own.
    pub timing: Timing,
    /// The racers' engines since the log last read them (MIX G5, ours): the
    /// most voices one buffer sounded, and the buffers that went without
    /// them because the game held their lock (`add_racers`' `try_lock`).
    racer_voices: AtomicU32,
    racer_misses: AtomicU32,
    /// The rpm the player's tachometer shows, the thread's mixer's
    /// ([`aems::Mixer::tach_rpm`], the sound object's `+0x58` the HUD reads
    /// at `0x4C690F`), as bits of an `f32`; NaN until the mixer has run.
    tach: AtomicU32,
}

impl EngineVoice {
    /// A voice for an engine idling at `idle` and limited at `limit`.
    pub fn new(idle: f32, limit: f32) -> Arc<Self> {
        Arc::new(Self {
            rpm: AtomicU32::new(0f32.to_bits()),
            throttle: AtomicU32::new(0f32.to_bits()),
            channel: AtomicI32::new(aems::CHANNEL_FULL),
            options: AtomicU32::new(1f32.to_bits()),
            running: AtomicBool::new(true),
            paused: AtomicBool::new(false),
            gear: AtomicI32::new(i32::MIN),
            gear_record: AtomicU32::new(u32::MAX),
            speed: AtomicU32::new(0),
            change_up: AtomicU32::new(0),
            accel_flags: AtomicU32::new(0),
            limits: Mutex::new((idle, limit)),
            reverb_wet: AtomicI32::new(-1),
            reverb_dry: AtomicI32::new(127),
            reverb_program: Mutex::new(None),
            retired_reverb: Mutex::new(None),
            timing: Timing::default(),
            racer_voices: AtomicU32::new(0),
            racer_misses: AtomicU32::new(0),
            tach: AtomicU32::new(f32::NAN.to_bits()),
        })
    }

    /// The thread's: the mixer's tachometer after a buffer.
    pub fn set_tach(&self, rpm: Option<f32>) {
        self.tach
            .store(rpm.unwrap_or(f32::NAN).to_bits(), Ordering::Relaxed);
    }

    /// The rpm the player's tachometer and shift light read, none until the
    /// engine's sound has run a buffer.
    pub fn tach(&self) -> Option<f32> {
        Some(f32::from_bits(self.tach.load(Ordering::Relaxed))).filter(|rpm| rpm.is_finite())
    }

    /// One buffer's racers: the voices they sounded, or none when the lock
    /// was held and they were left out.
    pub fn note_racers(&self, voices: u8, missed: bool) {
        self.racer_voices
            .fetch_max(u32::from(voices), Ordering::Relaxed);
        if missed {
            self.racer_misses.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The most racer voices in a buffer and the lock's misses since the
    /// last call; each reset.
    pub fn take_racers(&self) -> (u32, u32) {
        (
            self.racer_voices.swap(0, Ordering::Relaxed),
            self.racer_misses.swap(0, Ordering::Relaxed),
        )
    }

    /// The streams' FX send and dry byte (item 38); a send of -1 sends
    /// nothing and leaves the dry as it was.
    pub fn set_reverb_sends(&self, wet: i32, dry: i32) {
        self.reverb_wet.store(wet, Ordering::Relaxed);
        self.reverb_dry.store(dry, Ordering::Relaxed);
    }

    pub fn reverb_sends(&self) -> (i32, i32) {
        (
            self.reverb_wet.load(Ordering::Relaxed),
            self.reverb_dry.load(Ordering::Relaxed),
        )
    }

    /// A program for the bus (`0x721A3C`), or none to remove it.
    pub fn install_reverb(&self, graph: Option<reverb_fx::Graph>) {
        if let Ok(mut slot) = self.reverb_program.lock() {
            *slot = Some(graph.map(Box::new));
        }
    }

    /// The program asked for since the last block, if any; never waits.
    pub fn take_reverb(&self) -> Option<Option<Box<reverb_fx::Graph>>> {
        self.reverb_program.try_lock().ok()?.take()
    }

    /// The engine thread's: a program the bus let go of, into the hand-back
    /// when it is free and empty; never waits, and gives it back to keep and
    /// try again otherwise.
    pub fn retire_reverb(&self, graph: Box<reverb_fx::Graph>) -> Result<(), Box<reverb_fx::Graph>> {
        match self.retired_reverb.try_lock() {
            Ok(mut slot) if slot.is_none() => {
                *slot = Some(graph);
                Ok(())
            }
            _ => Err(graph),
        }
    }

    /// The game's: the program the engine thread handed back, freed here.
    pub fn sweep_reverb(&self) {
        let retired = self
            .retired_reverb
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        drop(retired);
    }

    /// The physics gear and the gear change's record, each frame.
    pub fn set_gear(&self, gear: i32, record: usize) {
        self.gear.store(gear, Ordering::Relaxed);
        self.gear_record.store(record as u32, Ordering::Relaxed);
    }

    /// The gear and its change's record, if both are known.
    pub fn gear(&self) -> (i32, Option<usize>) {
        let record = self.gear_record.load(Ordering::Relaxed);
        (
            self.gear.load(Ordering::Relaxed),
            (record != u32::MAX).then_some(record as usize),
        )
    }

    /// Moves the running mixer onto a new idle and limiter: an ECU changes
    /// them without changing the engine's sound row (item 64), and until
    /// 2026-09-28 the sound kept the ones it started with.
    pub fn set_limits(&self, idle: f32, limit: f32) {
        if let Ok(mut limits) = self.limits.lock() {
            *limits = (idle, limit);
        }
    }

    /// The idle and limiter as last set; never waits (the engine thread
    /// reads it each buffer): none while the game is setting them, and the
    /// thread keeps what it had (MIX G7).
    pub fn limits(&self) -> Option<(f32, f32)> {
        self.limits.try_lock().ok().map(|limits| *limits)
    }

    /// The car's speed, m/s (item 37's cruise blips).
    pub fn set_speed(&self, metres_per_second: f32) {
        self.speed
            .store(metres_per_second.to_bits(), Ordering::Relaxed);
    }

    pub fn speed(&self) -> f32 {
        f32::from_bits(self.speed.load(Ordering::Relaxed))
    }

    /// What the acceleration transient reads, each frame: the physics
    /// gear's change-up point, rpm (0 for none), the dyno (`0x89E7B0` 8)
    /// and the race intro or the dyno playing the engine.
    pub fn set_accel(&self, change_up_rpm: f32, dyno: bool, held: bool) {
        self.change_up
            .store(change_up_rpm.to_bits(), Ordering::Relaxed);
        self.accel_flags
            .store(u32::from(dyno) | u32::from(held) << 1, Ordering::Relaxed);
    }

    pub fn accel(&self) -> (f32, bool, bool) {
        let flags = self.accel_flags.load(Ordering::Relaxed);
        (
            f32::from_bits(self.change_up.load(Ordering::Relaxed)),
            flags & 1 != 0,
            flags & 2 != 0,
        )
    }

    pub fn set_rpm(&self, rpm: f32) {
        self.rpm.store(rpm.to_bits(), Ordering::Relaxed);
    }

    pub fn rpm(&self) -> f32 {
        f32::from_bits(self.rpm.load(Ordering::Relaxed))
    }

    pub fn set_throttle(&self, throttle: f32) {
        self.throttle.store(throttle.to_bits(), Ordering::Relaxed);
    }

    pub fn throttle(&self) -> f32 {
        f32::from_bits(self.throttle.load(Ordering::Relaxed))
    }

    /// The engine object's channel 0, 0 to 32,767: the mix maps' each frame,
    /// [`aems::CHANNEL_FULL`] without them.
    pub fn set_channel(&self, channel: i32) {
        self.channel
            .store(channel.clamp(0, aems::CHANNEL_FULL), Ordering::Relaxed);
    }

    pub fn channel(&self) -> i32 {
        self.channel.load(Ordering::Relaxed)
    }

    /// The options' scale, 0 to 1.
    pub fn set_options(&self, options: f32) {
        self.options
            .store(options_scale(options).to_bits(), Ordering::Relaxed);
    }

    pub fn options(&self) -> f32 {
        f32::from_bits(self.options.load(Ordering::Relaxed))
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }
}

/// One Ginsu's player: the state `0x466D30` keeps, and a read-out at the
/// port's rate on the far side of it.
#[derive(Clone, Debug)]
pub struct GinsuPlayer {
    /// The next sample to play, in the recording (`+0x2C`).
    playhead: i64,
    /// Where the rpm puts the recording, as it slides (`+0x30`).
    target: i64,
    /// Where the target is sliding to (`+0x34`).
    goal: i64,
    /// Blocks left for the target to get there (`+0x38`).
    steps: u32,
    /// Samples before another jump is allowed (`+0x3C`).
    countdown: i64,
    /// Samples a block (`+0x14`).
    block: usize,
    /// Samples between jumps (`+0x10`).
    spacing: usize,
    /// Samples a crossfade (`+0x18`).
    crossfade: usize,
    started: bool,
    /// Blocks made and not yet read out, at the recording's rate.
    pending: VecDeque<f32>,
    /// The block being made, kept from one to the next so the engine
    /// thread allocates nothing (MIX G7).
    made: Vec<f32>,
    /// How far between `pending[0]` and `pending[1]` the read-out is.
    read: f64,
    /// Jumps made, for the tests.
    jumps: usize,
}

impl GinsuPlayer {
    /// `0x467160`: the block, the jump spacing and the crossfade out of the
    /// recording's own rate.
    pub fn new(ginsu: &Ginsu) -> Self {
        let rate = ginsu.rate as f32;
        let samples = |seconds: f32| ((rate * seconds).round() as usize).max(1);
        Self {
            playhead: 0,
            target: 0,
            goal: 0,
            steps: 1,
            countdown: 0,
            block: samples(BLOCK_SECONDS),
            spacing: samples(JUMP_SPACING_SECONDS),
            crossfade: samples(CROSSFADE_SECONDS),
            started: false,
            pending: VecDeque::with_capacity(
                4 * (samples(BLOCK_SECONDS) + samples(CROSSFADE_SECONDS)),
            ),
            made: Vec::with_capacity(2 * (samples(BLOCK_SECONDS) + samples(CROSSFADE_SECONDS))),
            read: 0.0,
            jumps: 0,
        }
    }

    /// `0x467230`: send the target to `rpm` over `ms` milliseconds. The first
    /// call puts the playhead there as well, so a voice starts in place.
    pub fn steer(&mut self, ginsu: &Ginsu, rpm: f32, ms: f32) {
        let goal = ginsu.position_for_rpm(rpm);
        if !self.started {
            self.started = true;
            self.playhead = goal;
            self.target = goal;
        }
        self.goal = goal;
        // `ceil`-ish, as `0x467230` rounds it: 60 ms is six blocks.
        self.steps = (ms / (BLOCK_SECONDS * 1000.0)).floor().max(0.0) as u32 + 1;
    }

    /// `0x466D30`: one block at the recording's own rate, appended to `out`.
    /// Usually `block` samples; a crossfade that starts late runs past it.
    fn render(&mut self, ginsu: &Ginsu, out: &mut Vec<f32>) {
        let block = self.block as f32;
        let target_grain = ginsu.grain_at(self.target);
        let step = (self.goal - self.target) as f32 / self.steps.max(1) as f32;
        let mut jump = 0i64;
        let mut fraction = 1.0f32;
        if self.countdown < self.block as i64 {
            let play_grain = ginsu.grain_at(self.playhead);
            let play_length = ginsu.grain_length_at(play_grain).max(1.0);
            let target_length = ginsu.grain_length_at(target_grain).max(1.0);
            // Grains the playhead is behind the target, and how that changes
            // across this block: the target moves by `step` samples, the
            // playhead by a block.
            let offset = target_grain - play_grain;
            let drift = step / target_length - block / play_length;
            let earliest = self.countdown.max(0) as f32 / block;
            let at_earliest = earliest * drift + offset;
            let at_end = drift + offset;
            if at_earliest.floor() == at_end.floor() {
                // No whole grain is crossed inside the block: jump at the
                // earliest moment, and only when further off than a block's
                // own drift.
                if at_earliest.abs() > drift.abs().ceil() {
                    jump = if at_earliest >= 0.0 {
                        at_earliest.floor()
                    } else {
                        at_earliest.ceil()
                    } as i64;
                    fraction = earliest;
                }
            } else {
                // A whole grain is crossed: jump by it, at the moment it is.
                let whole = if at_end <= at_earliest {
                    at_earliest.floor()
                } else {
                    at_earliest.ceil()
                };
                jump = whole as i64;
                if drift != 0.0 {
                    fraction = ((whole - offset) / drift).clamp(0.0, 1.0);
                }
            }
            if jump == 0 {
                fraction = 1.0;
            }
        }
        let first = ((block * fraction).round() as usize).min(self.block);
        read_into(ginsu, self.playhead, first, out);
        self.playhead += first as i64;
        self.countdown = (self.countdown - first as i64).max(0);
        if jump != 0 {
            self.jumps += 1;
            let fade = self.crossfade;
            let at = out.len();
            read_into(ginsu, self.playhead, fade, out);
            let landing = ginsu.position_of_grain(ginsu.grain_at(self.playhead) + jump as f32);
            for index in 0..fade {
                let from = out[at + index];
                let to = sample(ginsu, landing + index as i64);
                out[at + index] = from + (to - from) * (index as f32 / fade as f32);
            }
            self.playhead = landing + fade as i64;
            let made = first + fade;
            self.countdown = self.spacing as i64 - fade as i64;
            if made < self.block {
                let rest = self.block - made;
                read_into(ginsu, self.playhead, rest, out);
                self.playhead += rest as i64;
                self.countdown -= rest as i64;
            }
        }
        self.target = (self.target as f32 + step).round() as i64;
        if self.steps > 1 {
            self.steps -= 1;
        }
    }

    /// The next sample at the port's rate, `step` recording samples on from
    /// the last: the mixer's linear read of a stream at quality 25
    /// (`0x7337D0`, not the cubic; see the module's header).
    fn next(&mut self, ginsu: &Ginsu, step: f64) -> f32 {
        while self.pending.len() < 2 {
            self.make(ginsu);
        }
        let (a, b) = (self.pending[0], self.pending[1]);
        let value = a + (b - a) * self.read as f32;
        self.read += step;
        while self.read >= 1.0 {
            self.read -= 1.0;
            self.pending.pop_front();
            while self.pending.len() < 2 {
                self.make(ginsu);
            }
        }
        value
    }

    /// One block made onto `pending` through the kept buffer.
    fn make(&mut self, ginsu: &Ginsu) {
        let mut made = std::mem::take(&mut self.made);
        made.clear();
        self.render(ginsu, &mut made);
        self.pending.extend(made.iter().copied());
        self.made = made;
    }
}

/// One recording sample, the edge one outside the recording. The original
/// reads nothing there (`0x466C60` refuses the range); the edge sample is the
/// quieter mistake.
fn sample(ginsu: &Ginsu, at: i64) -> f32 {
    let last = ginsu.samples.len().saturating_sub(1) as i64;
    f32::from(ginsu.samples[at.clamp(0, last) as usize])
}

fn read_into(ginsu: &Ginsu, from: i64, count: usize, out: &mut Vec<f32>) {
    out.extend((0..count as i64).map(|index| sample(ginsu, from + index)));
}

/// Recording samples per port sample: the rate ratio. The original plays a
/// recording as it was recorded, at any rpm.
fn read_step(ginsu: &Ginsu) -> f64 {
    f64::from(ginsu.rate) / f64::from(OUTPUT_RATE)
}

/// What the engine plays, loaded once per car.
pub struct EngineSound {
    /// The accel recording, and the decel one when the row names it.
    pub accel: Ginsu,
    pub decel: Option<Ginsu>,
    /// The AEMS layer, when its bank loaded.
    pub aems: Option<aems::Layer>,
    pub setup: aems::Setup,
}

/// The most source samples an AEMS voice reads a port sample: the original
/// caps it at 4 a sample at 44.1 kHz (`0x729DA2`).
const MAX_VOICE_STEP: f64 = 4.0 * 44_100.0 / OUTPUT_RATE as f64;

/// Where the voice stands between buffers: the players, the mixer, the AEMS
/// voices and the levels the last buffer ended on.
pub struct Mix {
    accel: Option<GinsuPlayer>,
    decel: Option<GinsuPlayer>,
    pub mixer: aems::Mixer,
    pub voices: [aems::VoiceState; 8],
    /// The accel's, the decel's and the eight voices' levels at the end of
    /// the last buffer, 0 to 1: a changed level ramps from them over its
    /// first 16 frames (`0x728957`, [`ramp`]).
    last: [f32; 10],
    /// The low-pass over the engine's voices, when the car's row gives one.
    pub muffler: Option<Muffler>,
    /// The options' scale the last buffer ended on, and this buffer's: a
    /// change ramps over its first 16 frames ([`ramp`]).
    options: f32,
    options_target: f32,
}

impl Mix {
    /// The streams and voices this mix sounds (N81): the player's engine
    /// keeps both its Ginsu children running (`0x47D740`), the accel and the
    /// decel when the row has one, and the AEMS voices whose module plays.
    pub fn sounding(&self, sound: &EngineSound) -> (u8, u8) {
        let streams = 1 + u8::from(sound.decel.is_some());
        let voices = if sound.aems.is_some() {
            self.voices.iter().filter(|voice| voice.playing).count() as u8
        } else {
            0
        };
        (streams, voices)
    }

    /// A car's mix at rest. The single mixer (`0x4701A0`) has the throttle
    /// low-pass; the dual one does not. Both Ginsu players are made here when
    /// their recordings play, as `0x47D740` makes each child's player, buffer
    /// and stream once at the engine's setup and keeps them while the car
    /// lives: on the game's thread, before the engine thread starts (the
    /// push's group 34).
    pub fn new(sound: &EngineSound) -> Self {
        let muffler = if sound.setup.dual().is_none() {
            Some(Muffler::new(sound.setup.row.low_pass_floor_hz as f32))
        } else {
            None
        };
        Self {
            accel: Some(&sound.accel)
                .filter(|ginsu| playable(ginsu))
                .map(GinsuPlayer::new),
            decel: sound
                .decel
                .as_ref()
                .filter(|ginsu| playable(ginsu))
                .map(GinsuPlayer::new),
            mixer: aems::Mixer::new(sound.setup),
            voices: [aems::VoiceState::default(); 8],
            last: [0.0; 10],
            muffler,
            options: 1.0,
            options_target: 1.0,
        }
    }

    /// The levels for the next buffer (MIX G1): the engine object's channel
    /// 0, 0 to 32,767, into the mixer's inputs and the Ginsu's levels; the
    /// options' scale, 0 to 1, over the sum before the clip.
    pub fn set_levels(&mut self, channel: i32, options: f32) {
        self.mixer.set_channel(channel);
        self.options_target = options_scale(options);
    }

    /// The options' scale at `frame` of this buffer.
    fn options_at(&self, frame: usize) -> f32 {
        ramp(self.options, self.options_target, frame)
    }
}

/// An options' scale held to 0..1, 0 for a NaN.
fn options_scale(options: f32) -> f32 {
    if options.is_finite() {
        options.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// `0x7885D8`: the cutoff wide open.
pub const MUFFLER_OPEN_HZ: f32 = 24_000.0;
/// `0x788624`: how far the cutoff moves in one of the mixer's steps.
pub const MUFFLER_SLEW_HZ: f32 = 6_000.0;
/// The mixer's step, taken as one frame. Not read.
const MIXER_STEP_S: f32 = 1.0 / 60.0;

/// The low-pass over the engine's voices: what was heard as the
/// original's muffler. The mixer `0x4701A0` sets its cutoff from the car
/// row's floor with the throttle shut to 24 kHz wide open, the throttle as
/// `SFXCTL_Engine`'s percentage (`0x45C540`, its field `+0x130`: a moving
/// average of the car's gas pedal, `+0x20C` times 100, by way of the physics
/// controller), and moves it at most 6 kHz a step. The filter itself is the
/// audio library's and is not read; this one is a one-pole, and the moving
/// averages, whose lengths are not read either, are left to the slew.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Muffler {
    floor_hz: f32,
    cutoff_hz: f32,
    state: f32,
}

impl Muffler {
    pub fn new(floor_hz: f32) -> Self {
        let floor_hz = floor_hz.clamp(20.0, MUFFLER_OPEN_HZ);
        Muffler {
            floor_hz,
            cutoff_hz: floor_hz,
            state: 0.0,
        }
    }

    /// The cutoff the mixer aims for at `throttle`, 0 to 1.
    pub fn target_hz(&self, throttle: f32) -> f32 {
        self.floor_hz + (MUFFLER_OPEN_HZ - self.floor_hz) * throttle.clamp(0.0, 1.0)
    }

    #[cfg(test)]
    pub fn cutoff_hz(&self) -> f32 {
        self.cutoff_hz
    }

    /// Moves the cutoff toward the throttle's over `seconds`.
    fn steer(&mut self, throttle: f32, seconds: f32) {
        let reach = MUFFLER_SLEW_HZ * seconds / MIXER_STEP_S;
        let target = self.target_hz(throttle);
        self.cutoff_hz += (target - self.cutoff_hz).clamp(-reach, reach);
    }

    /// The share of the gap a sample closes at the current cutoff.
    fn coefficient(&self) -> f32 {
        1.0 - (-std::f32::consts::TAU * self.cutoff_hz / OUTPUT_RATE as f32).exp()
    }
}

fn playable(ginsu: &Ginsu) -> bool {
    ginsu.grains() > 0 && !ginsu.samples.is_empty()
}

/// One buffer of mono PCM at [`OUTPUT_RATE`]: [`render`] without a reverb,
/// at the options' scale, clipped to 16 bits.
pub fn fill_mix(sound: &EngineSound, mix: &mut Mix, rpm: f32, throttle: f32, out: &mut [i16]) {
    let mut dry = vec![0.0f32; out.len()];
    render(sound, mix, rpm, throttle, &mut dry, None);
    for (n, value) in dry.iter_mut().enumerate() {
        *value *= mix.options_at(n);
    }
    mix.options = mix.options_target;
    for (slot, value) in out.iter_mut().zip(dry) {
        *slot = clip(value);
    }
}

/// The one 16-bit converter (`0x72CAC7`): the sum plus 12,582,912
/// (`0x7C6A68`, 1.5 x 2^23) in f32, which rounds it to the nearest whole,
/// ties to even, into the float's low bits; those 20 bits taken, in range
/// as they stand (up to `0x7FFF`, from `0xF8000`), else 32,767 below
/// `0x80000` and -32,768 above (`0x72CB0E`..`0x72CB28`). A sum past 2^19
/// wraps in those 20 bits as the original's does. Until 2026-10-20 the
/// port truncated toward zero.
pub fn clip(value: f32) -> i16 {
    let low = (value + 12_582_912.0).to_bits() & 0xF_FFFF;
    if low <= 0x7FFF || low >= 0xF_8000 {
        low as u16 as i16
    } else if low < 0x8_0000 {
        i16::MAX
    } else {
        i16::MIN
    }
}

/// `left` and `right`, every source already summed into them in f32 at its
/// level (the player's engine, its reverb and the racers'), interleaved to
/// 16 bits once (MIX G1): the tests' measure of the engine alone. On the
/// device its grains go unclipped into the one sum (MIX G7), clipped there
/// once with every other sound (`sound_bank::Output`); until 2026-10-21
/// this was the engine port's own clip.
#[cfg(test)]
pub fn clip_stereo(left: &[f32], right: &[f32], out: &mut [i16]) {
    for (pair, (l, r)) in out.chunks_exact_mut(2).zip(left.iter().zip(right.iter())) {
        pair[0] = clip(*l);
        pair[1] = clip(*r);
    }
}

/// The streams' sends onto the reverb's bus (item 38): the bus, the send
/// and the dry byte as [`crate::reverb::event_sends`] gives them.
pub struct Sends<'a> {
    pub bus: &'a mut reverb_fx::Bus,
    pub wet: i32,
    pub dry: i32,
}

/// One buffer of stereo at [`OUTPUT_RATE`], unclipped: the engine's mono
/// mix on both channels and, with `sends`, the reverb's program run on the
/// streams' sends and added to each (`0x729309`, then `0x72655A`), the sum
/// at the options' scale, a change ramped over its first 16 frames. `left`
/// and `right` are the thread's, a grain long, pushed once the racers are
/// in into the one sum's ring (`sound_bank::EngineRing`, MIX G7).
pub fn fill_stereo(
    sound: &EngineSound,
    mix: &mut Mix,
    rpm: f32,
    throttle: f32,
    sends: Option<Sends>,
    left: &mut [f32],
    right: &mut [f32],
) {
    let frames = left.len().min(right.len());
    let (left, right) = (&mut left[..frames], &mut right[..frames]);
    match sends {
        Some(Sends { bus, wet, dry }) => {
            render(sound, mix, rpm, throttle, left, Some((&mut *bus, wet, dry)));
            right.copy_from_slice(left);
            bus.process(frames, &mut [&mut *left, &mut *right]);
        }
        None => {
            render(sound, mix, rpm, throttle, left, None);
            right.copy_from_slice(left);
        }
    }
    for (n, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
        let options = mix.options_at(n);
        *l *= options;
        *r *= options;
    }
    mix.options = mix.options_target;
}

/// `0x728957`: a changed lane gain's first 16 frames, `start + (target -
/// start) (i + 1) / 17` (`0x7C69E4`), the rest at the target (`0x728BA2`).
pub fn ramp(start: f32, target: f32, frame: usize) -> f32 {
    if frame < 16 {
        // The step's share stored as a float, the gain wide to its store.
        let share = (frame + 1) as f32 * f32::from_bits(0x3D70_F0F1);
        (f64::from(start) + (f64::from(target) - f64::from(start)) * f64::from(share)) as f32
    } else {
        target
    }
}

/// One buffer of the engine's mono mix, unclipped. The mixer steps on by
/// the buffer's length at `rpm` and `throttle`; the AEMS graph ticks once;
/// the Ginsu players follow the sound's rpm; and every voice is summed at
/// its level, a change ramped over its first 16 frames ([`ramp`]). With a bus,
/// each Ginsu stream sends its sample at `send / 127` times its level
/// (`0x723BC1`, `0x729E24`) and plays dry at `dry / 127` of it
/// (`0x723C41`); the AEMS voices send nothing (their send parameter, type
/// 5, is not read).
fn render(
    sound: &EngineSound,
    mix: &mut Mix,
    rpm: f32,
    throttle: f32,
    out: &mut [f32],
    mut sends: Option<(&mut reverb_fx::Bus, i32, i32)>,
) {
    if out.is_empty() {
        return;
    }
    let seconds = out.len() as f32 / OUTPUT_RATE as f32;
    let rpm = if rpm.is_finite() { rpm } else { 0.0 };
    let throttle = if throttle.is_finite() { throttle } else { 0.0 };
    mix.mixer.advance(seconds, rpm, throttle);
    let levels = mix.mixer.levels;
    if let Some(layer) = &sound.aems {
        aems::tick(layer.bank, &mut mix.voices, levels.inputs, seconds * 1000.0);
    }

    let accel = Some(&sound.accel).filter(|ginsu| playable(ginsu));
    let decel = sound.decel.as_ref().filter(|ginsu| playable(ginsu));
    // [`Mix::new`] made both players; the guards never make one here.
    if let Some(ginsu) = accel {
        mix.accel
            .get_or_insert_with(|| GinsuPlayer::new(ginsu))
            .steer(ginsu, levels.in1.max(ginsu.rpm_low), STEER_MS);
    }
    if let Some(ginsu) = decel {
        mix.decel
            .get_or_insert_with(|| GinsuPlayer::new(ginsu))
            .steer(ginsu, levels.in1.max(ginsu.rpm_low), STEER_MS);
    }

    // 0x473E60: each recording's level with the engine channel inside it.
    let channel = mix.mixer.channel();
    let mut targets = [0.0f32; 10];
    targets[0] = if accel.is_some() {
        aems::ginsu_gain(levels.g_accel, channel)
    } else {
        0.0
    };
    targets[1] = if decel.is_some() {
        aems::ginsu_gain(levels.g_decel, channel)
    } else {
        0.0
    };
    // Each AEMS voice's slot and step, when it sounds at either end.
    let mut steps: [Option<(&aems::Slot, f64)>; 8] = [None; 8];
    if let Some(layer) = &sound.aems {
        for (index, (voice, state)) in layer.bank.voices.iter().zip(&mix.voices).enumerate() {
            targets[2 + index] = state.level as f32 / 32_767.0;
            if targets[2 + index] <= 0.0 && mix.last[2 + index] <= 0.0 {
                continue;
            }
            if let Some(slot) = layer.slot(voice.slot) {
                let step = f64::from(state.pitch) / f64::from(aems::PITCH_ONE)
                    * f64::from(slot.rate)
                    / f64::from(OUTPUT_RATE);
                steps[index] = Some((slot, step.clamp(0.0, MAX_VOICE_STEP)));
            }
        }
    }

    let accel_step = accel.map_or(0.0, read_step);
    let decel_step = decel.map_or(0.0, read_step);
    let Mix {
        accel: accel_player,
        decel: decel_player,
        voices,
        last,
        muffler,
        ..
    } = mix;
    let muffle = muffler.as_mut().map(|muffler| {
        muffler.steer(throttle, seconds);
        (muffler.coefficient(), &mut muffler.state)
    });
    let (pass, mut state) = match muffle {
        Some((pass, state)) => (Some(pass), Some(state)),
        None => (None, None),
    };
    // The sends' scales, `F(byte * 0x78A94C)`; with no bus the dry is 1, so
    // the mix is as it was.
    let scale = |byte: i32| (f64::from(byte) * reverb_fx::SCALE_127) as f32;
    let (wet_scale, dry_scale) = match &sends {
        Some((_, wet, dry)) => (scale((*wet).max(0)), scale(*dry)),
        None => (0.0, 1.0),
    };
    for (n, slot_out) in out.iter_mut().enumerate() {
        let gain = |index: usize| ramp(last[index], targets[index], n);
        let mut value = 0.0f32;
        if let (Some(ginsu), Some(player)) = (accel, accel_player.as_mut()) {
            let sample = player.next(ginsu, accel_step);
            if let Some((bus, ..)) = sends.as_mut() {
                bus.send_sample(n, sample, wet_scale * gain(0));
            }
            value += sample * (gain(0) * dry_scale);
        }
        if let (Some(ginsu), Some(player)) = (decel, decel_player.as_mut()) {
            let sample = player.next(ginsu, decel_step);
            if let Some((bus, ..)) = sends.as_mut() {
                bus.send_sample(n, sample, wet_scale * gain(1));
            }
            value += sample * (gain(1) * dry_scale);
        }
        for (index, entry) in steps.iter().enumerate() {
            if let Some((slot, step)) = entry {
                let position = &mut voices[index].position;
                value += aems::read(slot, *position) * gain(2 + index);
                aems::advance(slot, position, *step);
            }
        }
        if let (Some(pass), Some(state)) = (pass, state.as_deref_mut()) {
            *state += (value - *state) * pass;
            value = *state;
        }
        *slot_out = value;
    }
    *last = targets;
}

#[cfg(test)]
mod muffler_tests {
    use super::*;

    /// The throttle opens the cutoff from the row's floor to 24 kHz, and it
    /// moves no faster than 6 kHz a mixer step.
    #[test]
    fn the_throttle_opens_the_muffler_at_the_original_rate() {
        let mut muffler = Muffler::new(300.0);
        assert_eq!(muffler.target_hz(0.0), 300.0);
        assert_eq!(muffler.target_hz(1.0), MUFFLER_OPEN_HZ);
        muffler.steer(1.0, MIXER_STEP_S);
        assert!((muffler.cutoff_hz() - 6_300.0).abs() < 1e-2);
        for _ in 0..4 {
            muffler.steer(1.0, MIXER_STEP_S);
        }
        assert_eq!(muffler.cutoff_hz(), MUFFLER_OPEN_HZ);
        muffler.steer(0.0, MIXER_STEP_S);
        assert!((muffler.cutoff_hz() - 18_000.0).abs() < 1e-2);
    }

    /// Shut, a note well above the floor comes out much quieter than wide
    /// open; the low one hardly changes.
    #[test]
    fn a_shut_throttle_muffles_the_highs() {
        let level = |cutoff: f32, hz: f32| {
            let mut muffler = Muffler::new(300.0);
            muffler.cutoff_hz = cutoff;
            let pass = muffler.coefficient();
            let mut peak = 0.0f32;
            for n in 0..4_800 {
                let x = (std::f32::consts::TAU * hz * n as f32 / OUTPUT_RATE as f32).sin();
                muffler.state += (x - muffler.state) * pass;
                if n > 2_400 {
                    peak = peak.max(muffler.state.abs());
                }
            }
            peak
        };
        assert!(level(300.0, 3_000.0) < 0.15 * level(MUFFLER_OPEN_HZ, 3_000.0));
        assert!(level(300.0, 60.0) > 0.9 * level(MUFFLER_OPEN_HZ, 60.0));
    }
}

/// A voice let go and held again (item 139): the buffer that goes out as it
/// is held fades to silence, the ones after it are silence, and the first
/// let go fades back in, so neither edge clicks. Until the runs after v64
/// the engine's thread played on through the pause menu, its Ginsu looping
/// one grain at the last rpm.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hold {
    silent: bool,
}

impl Hold {
    /// Whether this buffer is to be rendered at all.
    pub fn renders(&self, held: bool) -> bool {
        !(held && self.silent)
    }

    /// After rendering, or with `out` silent when it was not: the fade.
    pub fn finish(&mut self, held: bool, out: &mut [i16]) {
        if held {
            if self.silent {
                out.fill(0);
            } else {
                fade(out, 1.0, 0.0);
                self.silent = true;
            }
        } else if self.silent {
            fade(out, 0.0, 1.0);
            self.silent = false;
        }
    }

    /// [`Hold::finish`] on a source's unclipped f32 before the one sum (MIX
    /// G7): each of `sides` (the engine's left and right, or one interleaved
    /// buffer as a single side of stereo pairs, `frame` samples a frame)
    /// faded by frame, the same gain on both speakers of a frame.
    pub fn finish_f32(&mut self, held: bool, sides: &mut [&mut [f32]], frame: usize) {
        let (from, to) = if held {
            if self.silent {
                for side in sides.iter_mut() {
                    side.fill(0.0);
                }
                return;
            }
            self.silent = true;
            (1.0, 0.0)
        } else if self.silent {
            self.silent = false;
            (0.0, 1.0)
        } else {
            return;
        };
        for side in sides.iter_mut() {
            fade_f32(side, frame.max(1), from, to);
        }
    }
}

/// `out`, frames of `frame` samples, scaled from `from` at its first frame
/// to `to` at its last (the f32 [`fade`]).
pub fn fade_f32(out: &mut [f32], frame: usize, from: f32, to: f32) {
    let last = (out.len() / frame).saturating_sub(1).max(1) as f32;
    for (index, samples) in out.chunks_mut(frame).enumerate() {
        let gain = from + (to - from) * index as f32 / last;
        for sample in samples {
            *sample *= gain;
        }
    }
}

/// `out` scaled from `from` at its first sample to `to` at its last.
pub fn fade(out: &mut [i16], from: f32, to: f32) {
    let last = out.len().saturating_sub(1).max(1) as f32;
    for (index, sample) in out.iter_mut().enumerate() {
        let gain = from + (to - from) * index as f32 / last;
        *sample = (f32::from(*sample) * gain).round() as i16;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    /// Item 139: a held voice fades out over one buffer and is silent
    /// after, and fades back in when let go.
    #[test]
    fn a_held_voice_fades_out_and_back() {
        let mut hold = Hold::default();
        let mut out = vec![1000i16; 8];
        assert!(hold.renders(false));
        hold.finish(false, &mut out);
        assert_eq!(out, vec![1000; 8]);
        assert!(hold.renders(true), "the fade-out is rendered");
        hold.finish(true, &mut out);
        assert_eq!(out[0], 1000);
        assert_eq!(out[7], 0);
        assert!(!hold.renders(true));
        let mut silent = vec![1234i16; 8];
        hold.finish(true, &mut silent);
        assert_eq!(silent, vec![0; 8]);
        let mut back = vec![1000i16; 8];
        assert!(hold.renders(false));
        hold.finish(false, &mut back);
        assert_eq!((back[0], back[7]), (0, 1000));
        let mut after = vec![1000i16; 8];
        hold.finish(false, &mut after);
        assert_eq!(after, vec![1000; 8]);
    }

    /// MIX G7: the hold on a source's f32 before the one sum, as on the
    /// port's buffer: out over a buffer, silence, back in; both speakers of a
    /// frame at one gain, whether the sides are apart or interleaved.
    #[test]
    fn a_held_source_fades_out_and_back_in_f32() {
        let mut hold = Hold::default();
        let (mut l, mut r) = (vec![1000.0f32; 8], vec![-1000.0f32; 8]);
        hold.finish_f32(false, &mut [&mut l, &mut r], 1);
        assert_eq!((l[7], r[7]), (1000.0, -1000.0));
        assert!(hold.renders(true));
        hold.finish_f32(true, &mut [&mut l, &mut r], 1);
        assert_eq!((l[0], r[0], l[7], r[7]), (1000.0, -1000.0, 0.0, 0.0));
        assert!(!hold.renders(true));
        let (mut l, mut r) = (vec![7.0f32; 8], vec![7.0f32; 8]);
        hold.finish_f32(true, &mut [&mut l, &mut r], 1);
        assert!(l.iter().chain(&r).all(|&v| v == 0.0));
        let mut pairs = vec![1000.0f32; 16];
        hold.finish_f32(false, &mut [&mut pairs], 2);
        assert_eq!(
            (pairs[0], pairs[1], pairs[14], pairs[15]),
            (0.0, 0.0, 1000.0, 1000.0)
        );
        assert!(pairs.chunks(2).all(|frame| frame[0] == frame[1]));
        let mut after = vec![1000.0f32; 16];
        hold.finish_f32(false, &mut [&mut after], 2);
        assert!(after.iter().all(|&v| v == 1000.0));
    }

    use super::*;

    /// MIX G5: the 99th percentile out of the millisecond histogram, on
    /// renders whose percentile is known: an even spread from 0 to 9.99 ms
    /// (9.89 ms), two slow buffers in a hundred (the worst, 25 ms), and
    /// three in the open last bucket (the worst, 40 ms).
    #[test]
    fn the_renders_percentile_comes_out_of_the_histogram() {
        let timing = Timing::default();
        for k in 0..1_000u32 {
            timing.record(20_000, k * 10, 20_000, &[]);
        }
        let report = timing.take();
        assert_eq!(report.buffers, 1_000);
        assert!(
            (report.p99_render_ms - 9.89).abs() < 0.05,
            "{}",
            report.p99_render_ms
        );
        assert!((report.mean_render_ms - 4.995).abs() < 1e-3);
        assert!((report.worst_render_ms - 9.99).abs() < 1e-3);
        let mut buckets = [0u32; RENDER_BUCKETS];
        buckets[2] = 98;
        buckets[25] = 2;
        assert_eq!(
            render_percentile(&buckets, RENDER_BUCKET_US, 25_000, 0.99),
            25.0
        );
        buckets[2] = 99;
        buckets[25] = 1;
        assert_eq!(
            render_percentile(&buckets, RENDER_BUCKET_US, 25_000, 0.99),
            3.0
        );
        let mut open = [0u32; RENDER_BUCKETS];
        open[2] = 97;
        open[RENDER_BUCKETS - 1] = 3;
        assert_eq!(
            render_percentile(&open, RENDER_BUCKET_US, 40_000, 0.99),
            40.0
        );
        assert_eq!(
            render_percentile(&[0; RENDER_BUCKETS], RENDER_BUCKET_US, 0, 0.99),
            0.0
        );
        // The music's fills, 288 ms of music each, in 10 ms buckets: a
        // spread from 0 to 99.9 ms keeps its 99th percentile out of the
        // open bucket, where 1 ms buckets lose it past 31 ms.
        let music = Timing::with_bucket_us(10_000);
        let coarse = Timing::default();
        for k in 0..1_000u32 {
            music.record(0, k * 100, 288_000, &[]);
            coarse.record(0, k * 100, 288_000, &[]);
        }
        let (music, coarse) = (music.take(), coarse.take());
        assert!(
            (music.p99_render_ms - 98.9).abs() < 0.2,
            "{}",
            music.p99_render_ms
        );
        assert!(
            (coarse.p99_render_ms - 99.9).abs() < 1e-3,
            "the worst, not a spread"
        );
    }

    /// MIX G5: a take hands over the window and starts the next from
    /// nothing: the buffers that found the port empty (a long gap alone is
    /// not one), the late, the clipped, the peak with its voices.
    #[test]
    fn a_take_resets_the_timing() {
        let timing = Timing::default();
        timing.record(20_000, 5_000, 20_000, &[0, i16::MAX, i16::MIN, 7]);
        timing.record(30_000, 21_000, 20_000, &[]);
        timing.record(30_001, 1_000, 20_000, &[]);
        timing.starved();
        timing.peak(40_000.0, 12);
        timing.peak(16_000.0, 30);
        let report = timing.take();
        assert_eq!(
            (report.dry, report.late, report.clipped, report.buffers),
            (1, 1, 2, 3)
        );
        assert_eq!((report.peak, report.peak_voices), (40_000, 12));
        assert!((report.worst_gap_ms - 30.001).abs() < 1e-3);
        assert!((report.peak_dbfs().unwrap() - 1.732).abs() < 0.01);
        assert!(
            report.line().contains("dry 1 peak +1.7 dBFS"),
            "{}",
            report.line()
        );
        let empty = timing.take();
        assert_eq!(empty, TimingReport::default());
        assert_eq!(empty.peak_dbfs(), None);
        assert_eq!(
            empty.line(),
            "render mean 0.00 ms p99 0.0 ms dry 0 peak -inf dBFS"
        );
    }

    /// MIX G5: the racers' most voices and the lock's misses, each reset.
    #[test]
    fn the_racers_counts_are_taken() {
        let voice = EngineVoice::new(800.0, 7_000.0);
        voice.note_racers(4, false);
        voice.note_racers(0, true);
        voice.note_racers(2, false);
        voice.note_racers(0, true);
        assert_eq!(voice.take_racers(), (4, 2));
        assert_eq!(voice.take_racers(), (0, 0));
        assert_eq!(peak_stereo(&[1.0, -40_000.0], &[2.0, 3.0]), 40_000.0);
    }

    /// A sweep like a shipped accel recording: `grains` cycles whose lengths
    /// fall evenly from 1,500 to 7,000 rpm at 36 kHz, each sample holding its
    /// own index (wrapping inside `i16`) so that playback order can be read
    /// straight off the output, and an rpm table built from the grains.
    pub(crate) fn sweep(grains: usize) -> Ginsu {
        let rate = 36_000u32;
        let (low, high) = (1500.0f32, 7000.0f32);
        let mut bounds = vec![0u32];
        for index in 0..grains {
            let rpm = low + (high - low) * index as f32 / (grains - 1) as f32;
            let length = (120.0 * rate as f32 / rpm).round() as u32;
            bounds.push(bounds.last().unwrap() + length);
        }
        let total = *bounds.last().unwrap() as usize;
        let samples = (0..total).map(|i| (i % 30_000) as i16).collect();
        let rpm_positions = (0..=50)
            .map(|step| {
                let grain = ((grains - 1) as f32 * step as f32 / 50.0).round() as usize;
                bounds[grain]
            })
            .collect();
        Ginsu {
            rpm_low: low,
            rpm_high: high,
            rate,
            samples,
            bounds,
            rpm_positions,
        }
    }

    fn blocks(player: &mut GinsuPlayer, ginsu: &Ginsu, count: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..count {
            player.render(ginsu, &mut out);
        }
        out
    }

    /// The block, spacing and crossfade `0x467160` makes at 36 kHz, and the
    /// six blocks 60 ms of steering takes.
    #[test]
    fn the_player_is_sized_from_the_recordings_rate() {
        let ginsu = sweep(40);
        let mut player = GinsuPlayer::new(&ginsu);
        assert_eq!(
            (player.block, player.spacing, player.crossfade),
            (396, 396, 18)
        );
        player.steer(&ginsu, 3000.0, STEER_MS);
        assert_eq!(player.steps, 6);
    }

    /// Held at one rpm the player plays the recording itself: runs of
    /// consecutive samples, broken only by a jump every so often, and it
    /// stays within a grain or two of where the rpm puts it.
    #[test]
    fn a_held_rpm_plays_the_recording_forward_and_stays_put() {
        let ginsu = sweep(120);
        let mut player = GinsuPlayer::new(&ginsu);
        player.steer(&ginsu, 4000.0, STEER_MS);
        let out = blocks(&mut player, &ginsu, 200);
        let in_order = out
            .windows(2)
            .filter(|pair| pair[1] - pair[0] == 1.0)
            .count();
        assert!(
            in_order as f32 > out.len() as f32 * 0.9,
            "only {in_order} of {} samples followed their neighbour",
            out.len()
        );
        assert!(player.jumps > 10, "a held rpm has to keep jumping back");
        let target = ginsu.grain_at(ginsu.position_for_rpm(4000.0));
        let now = ginsu.grain_at(player.playhead);
        assert!(
            (now - target).abs() < 2.5,
            "the playhead wandered to grain {now:.1} from {target:.1}"
        );
    }

    /// A jump keeps the point in the cycle: the grain's fraction before and
    /// after is the same, so the crossfade joins like to like.
    #[test]
    fn a_jump_lands_on_the_same_point_in_the_cycle() {
        let ginsu = sweep(120);
        for grain in [10.25f32, 40.5, 80.75] {
            let position = ginsu.position_of_grain(grain);
            let landing = ginsu.position_of_grain(ginsu.grain_at(position) - 1.0);
            let (before, after) = (ginsu.grain_at(position), ginsu.grain_at(landing));
            assert!(
                ((before - after) - 1.0).abs() < 0.01,
                "{before:.3} jumped to {after:.3}"
            );
        }
    }

    /// Revving, the playhead follows the rpm through the recording rather
    /// than falling behind it.
    #[test]
    fn the_playhead_follows_a_rev() {
        let ginsu = sweep(120);
        let mut player = GinsuPlayer::new(&ginsu);
        let mut out = Vec::new();
        // 1,500 to 7,000 rpm in about a second, steered every 21 ms.
        for buffer in 0..48 {
            let rpm = 1500.0 + 5500.0 * buffer as f32 / 47.0;
            player.steer(&ginsu, rpm, STEER_MS);
            for _ in 0..2 {
                player.render(&ginsu, &mut out);
            }
            let target = ginsu.grain_at(ginsu.position_for_rpm(rpm));
            let now = ginsu.grain_at(player.playhead);
            assert!(
                (now - target).abs() < 12.0,
                "at {rpm:.0} rpm the playhead is at grain {now:.1}, the rpm at {target:.1}"
            );
        }
        let target = ginsu.grain_at(ginsu.position_for_rpm(7000.0));
        for _ in 0..20 {
            player.render(&ginsu, &mut out);
        }
        let now = ginsu.grain_at(player.playhead);
        assert!(
            (now - target).abs() < 3.0,
            "settled at {now:.1} against {target:.1}"
        );
    }

    /// The crossfade is a ramp from one to the other, so the join has no
    /// step bigger than the two signals' own difference allows.
    #[test]
    fn a_jump_crossfades_rather_than_clicks() {
        let mut ginsu = sweep(60);
        // A smooth signal, so any step in the output is the player's.
        ginsu.samples = (0..ginsu.samples.len())
            .map(|i| ((i as f32 * 0.05).sin() * 8000.0) as i16)
            .collect();
        let mut player = GinsuPlayer::new(&ginsu);
        player.steer(&ginsu, 3000.0, STEER_MS);
        let out = blocks(&mut player, &ginsu, 100);
        assert!(player.jumps > 0);
        let worst = out
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0f32, f32::max);

        // Each signal moves at most 400 a sample, and a crossfade of 18
        // samples between two of them at most 16,000 / 18 more; a jump
        // without one could step 16,000 at once.
        assert!(worst < 1500.0, "a step of {worst:.0} in the output");
    }

    pub(crate) fn sound(accel: Ginsu, decel: Option<Ginsu>) -> EngineSound {
        let row = crate::car_audio::engine_data_at(18).expect("the 240SX's row");
        EngineSound {
            accel,
            decel,
            aems: None,
            setup: aems::Setup {
                row,
                dual: crate::car_audio::DUAL_GINSU.get(row.ginsu_decel_id as usize),
                idle: 800.0,
                limit: 7_000.0,
            },
        }
    }

    /// A recording that decoded to nothing is silence, not a panic.
    #[test]
    fn an_empty_ginsu_is_silence() {
        let empty = Ginsu {
            rpm_low: 1000.0,
            rpm_high: 7000.0,
            rate: 36_000,
            samples: Vec::new(),
            bounds: vec![0],
            rpm_positions: vec![0],
        };
        let sound = sound(empty, None);
        let mut mix = Mix::new(&sound);
        let mut out = vec![1234i16; 64];
        fill_mix(&sound, &mut mix, 3000.0, 1.0, &mut out);
        assert!(out.iter().all(|&s| s == 0));
    }

    /// Any engine speed, including ones the car cannot reach and a NaN, gives
    /// a buffer of sound rather than a panic.
    #[test]
    fn any_rpm_fills_the_buffer() {
        let sound = sound(sweep(60), None);
        let mut mix = Mix::new(&sound);
        let mut out = vec![0i16; GRAIN_FRAMES];
        for rpm in [0.0, 800.0, 3000.0, 7000.0, 40_000.0, f32::NAN] {
            fill_mix(&sound, &mut mix, rpm, 1.0, &mut out);
            assert!(out.iter().any(|&s| s != out[0]), "rpm {rpm} came out flat");
        }
    }

    /// The recording plays at its own rate whatever the rpm: the sound's rpm
    /// stays inside it, so nothing is pitched.
    #[test]
    fn a_recording_plays_at_its_own_rate() {
        let ginsu = sweep(40);
        assert!((read_step(&ginsu) - 36_000.0 / 48_000.0).abs() < 1e-12);
    }

    /// The physics rpm goes onto the row's scale before it reaches the
    /// players: the 240SX's idle of 800 is the row's 1,526, the bottom of its
    /// recording, and its 7,000 limit the row's 7,037.
    #[test]
    fn the_players_follow_the_sounds_rpm() {
        let sound = sound(sweep(60), None);
        let mut mix = Mix::new(&sound);
        let mut out = vec![0i16; GRAIN_FRAMES];
        fill_mix(&sound, &mut mix, 800.0, 0.0, &mut out);
        assert_eq!(mix.mixer.levels.inputs.in1, 1_526);
        for _ in 0..60 {
            fill_mix(&sound, &mut mix, 7_000.0, 1.0, &mut out);
        }
        assert_eq!(mix.mixer.levels.inputs.in1, 7_037);
    }

    /// Off the throttle at mid revs the decel recording carries the Ginsu's
    /// share, and on it the accel recording; a level ramps across a buffer.
    #[test]
    fn the_mixer_sets_the_recordings_levels() {
        let accel = Ginsu {
            samples: vec![10_000; sweep(60).samples.len()],
            ..sweep(60)
        };
        let decel = Ginsu {
            samples: vec![-10_000; accel.samples.len()],
            ..sweep(60)
        };
        let sound = sound(accel, Some(decel));
        let mut mix = Mix::new(&sound);
        let mut out = vec![0i16; GRAIN_FRAMES];
        for _ in 0..40 {
            fill_mix(&sound, &mut mix, 4_000.0, 0.0, &mut out);
        }
        assert!(out[GRAIN_FRAMES - 1] < 0, "the decel carries it");
        for _ in 0..40 {
            fill_mix(&sound, &mut mix, 4_000.0, 1.0, &mut out);
        }
        assert!(out[GRAIN_FRAMES - 1] > 0, "the accel carries it");
        let most = out
            .windows(2)
            .map(|pair| (i32::from(pair[1]) - i32::from(pair[0])).abs())
            .max()
            .unwrap();
        assert!(most < 200, "a step of {most}");
    }

    /// Item 38: without a bus, or with the reverb sending nothing, both
    /// channels are the mono mix as it was; with a tunnel's full send the
    /// program adds its reflections, different on each side.
    #[test]
    fn the_reverb_adds_its_program_on_both_channels() {
        let Some(file) = [".."]
            .iter()
            .find_map(|root| {
                std::fs::read(format!("{root}/nfsu2/SOUND/FXEDIT/Simple_Tunnel.fx")).ok()
            })
            .map(|bytes| reverb_fx::FxFile::parse(&bytes).unwrap())
        else {
            return;
        };
        let sound = sound(sweep(60), None);
        let (mut mono_mix, mut dry_mix, mut wet_mix) =
            (Mix::new(&sound), Mix::new(&sound), Mix::new(&sound));
        let mut mono = vec![0i16; GRAIN_FRAMES];
        let mut dry = vec![0i16; 2 * GRAIN_FRAMES];
        let mut wet = vec![0i16; 2 * GRAIN_FRAMES];
        let (mut l, mut r) = (vec![0.0f32; GRAIN_FRAMES], vec![0.0f32; GRAIN_FRAMES]);
        let mut silent = reverb_fx::Bus::new(GRAIN_FRAMES);
        silent.install(Box::new(
            reverb_fx::Graph::new(&file, OUTPUT_RATE, 2).unwrap(),
        ));
        let mut bus = reverb_fx::Bus::new(GRAIN_FRAMES);
        bus.install(Box::new(
            reverb_fx::Graph::new(&file, OUTPUT_RATE, 2).unwrap(),
        ));
        let mut differs = false;
        for block in 0..20 {
            fill_mix(&sound, &mut mono_mix, 4_000.0, 1.0, &mut mono);
            let sends = Sends {
                bus: &mut silent,
                wet: 0,
                dry: 127,
            };
            fill_stereo(
                &sound,
                &mut dry_mix,
                4_000.0,
                1.0,
                Some(sends),
                &mut l,
                &mut r,
            );
            clip_stereo(&l, &r, &mut dry);
            for (i, &m) in mono.iter().enumerate() {
                assert_eq!(
                    (dry[2 * i], dry[2 * i + 1]),
                    (m, m),
                    "block {block} frame {i}"
                );
            }
            let sends = Sends {
                bus: &mut bus,
                wet: 127,
                dry: 127,
            };
            fill_stereo(
                &sound,
                &mut wet_mix,
                4_000.0,
                1.0,
                Some(sends),
                &mut l,
                &mut r,
            );
            clip_stereo(&l, &r, &mut wet);
            differs |= wet.chunks_exact(2).any(|p| p[0] != p[1]);
        }
        assert_eq!(silent.counter, reverb_fx::RESTING + 20, "never woken");
        assert_eq!(bus.counter, 1, "awake while sent to");
        assert!(differs, "the two sides' reflections differ");
        assert_ne!(wet, dry);
    }

    /// A layer on the 240SX's bank whose every slot holds `value`
    /// throughout: a source at a known level whatever its pitch and place.
    pub(crate) fn flat_layer(value: i16) -> aems::Layer {
        let bank = crate::aems_data::bank("CAR_18_ENG_MB_EE.abk").expect("in the table");
        let slot = aems::Slot {
            rate: 22_050,
            samples: vec![value; 4_096],
            loop_start: 0,
            loop_end: 4_095,
        };
        aems::Layer {
            bank,
            slots: vec![Some(slot); 32],
        }
    }

    /// [`sweep`]'s grains with every sample at `value`.
    pub(crate) fn flat_ginsu(value: i16) -> Ginsu {
        let ginsu = sweep(60);
        Ginsu {
            samples: vec![value; ginsu.samples.len()],
            ..ginsu
        }
    }

    /// One grain through the engine thread's path (MIX G1): the levels,
    /// the unclipped stereo sum, and the one clip the one sum would give it
    /// alone.
    fn port_buffer(
        sound: &EngineSound,
        mix: &mut Mix,
        options: f32,
        rpm: f32,
        throttle: f32,
    ) -> (Vec<f32>, Vec<i16>) {
        let (mut l, mut r) = (vec![0.0f32; GRAIN_FRAMES], vec![0.0f32; GRAIN_FRAMES]);
        let mut out = vec![0i16; 2 * GRAIN_FRAMES];
        mix.set_levels(aems::CHANNEL_FULL, options);
        fill_stereo(sound, mix, rpm, throttle, None, &mut l, &mut r);
        clip_stereo(&l, &r, &mut out);
        (l, out)
    }

    /// MIX G1: two full-scale engines in phase, past full scale summed at
    /// the options' 1.0, played at 0.25: the scale is inside the sum before
    /// its one clip, so the port holds a quarter of the unclipped sum, past
    /// a quarter of full scale where the sum's peaks stood, with no sample
    /// at the 16-bit limits. Clipped first (the port until 2026-10-20, Engine
    /// Volume on the port after the clip: run 0178's 2,703 full-scale
    /// samples at Engine 23), no sample could pass a quarter of full scale.
    #[test]
    fn a_full_scale_engine_at_a_quarter_never_clips() {
        let sound = EngineSound {
            aems: Some(flat_layer(i16::MAX)),
            ..sound(flat_ginsu(i16::MAX), Some(flat_ginsu(i16::MAX)))
        };
        // Both engines' buffers summed in f32, then the one clip.
        let both = |mixes: &mut [Mix; 2], options: f32, rpm: f32, throttle: f32| {
            let (a, _) = port_buffer(&sound, &mut mixes[0], options, rpm, throttle);
            let (b, _) = port_buffer(&sound, &mut mixes[1], options, rpm, throttle);
            let sum: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a + b).collect();
            let mut out = vec![0i16; 2 * GRAIN_FRAMES];
            clip_stereo(&sum, &sum, &mut out);
            (sum, out)
        };
        let mut quarter = [Mix::new(&sound), Mix::new(&sound)];
        let mut full = [Mix::new(&sound), Mix::new(&sound)];
        let (mut peak, mut quarter_peak, mut loudest) = (0.0f32, 0.0f32, 0i16);
        // Idle, a rev to the limiter on the throttle, held, and back off it.
        let plan = (0..40)
            .map(|k| (800.0 + 155.0 * k as f32, 1.0))
            .chain((0..60).map(|_| (7_000.0, 1.0)))
            .chain((0..40).map(|k| (7_000.0 - 150.0 * k as f32, 0.0)));
        for (rpm, throttle) in plan {
            let (sum, out) = both(&mut quarter, 0.25, rpm, throttle);
            assert!(
                out.iter().all(|&s| s != i16::MAX && s != i16::MIN),
                "clipped at {rpm} rpm"
            );
            for (pair, value) in out.chunks_exact(2).zip(&sum) {
                assert_eq!(pair[0], clip(*value), "the port holds the scaled sum");
            }
            quarter_peak = sum.iter().fold(quarter_peak, |m, v| m.max(v.abs()));
            loudest = out.iter().fold(loudest, |m, &v| m.max(v.saturating_abs()));
            let (sum, _) = both(&mut full, 1.0, rpm, throttle);
            peak = sum.iter().fold(peak, |m, v| m.max(v.abs()));
        }
        assert!(peak > 1.5 * 32_767.0, "the sum passes full scale: {peak}");
        assert!(
            (quarter_peak - 0.25 * peak).abs() < 0.01 * peak,
            "{quarter_peak} against {peak}"
        );
        assert!(
            f32::from(loudest) > 0.3 * 32_767.0,
            "the quarter's peaks were not clipped first: {loudest}"
        );
    }

    /// `0x72CAC7`'s conversion: the nearest whole, ties to even, held to the
    /// 16-bit range through the float's low 20 bits.
    #[test]
    fn the_converter_rounds_to_even_and_saturates() {
        for (value, want) in [
            (0.0, 0),
            (0.4, 0),
            (0.5, 0),
            (0.6, 1),
            (1.5, 2),
            (2.5, 2),
            (-0.5, 0),
            (-0.6, -1),
            (-1.0, -1),
            (-1.5, -2),
            (32_766.6, 32_767),
            (32_767.4, 32_767),
            (32_768.0, 32_767),
            (40_000.0, 32_767),
            (-32_768.0, -32_768),
            (-32_769.0, -32_768),
            (-40_000.0, -32_768),
        ] {
            assert_eq!(clip(value), want, "{value}");
        }
    }

    /// MIX G1: a change of the options' scale from 1.0 to 0.5 moves over
    /// the buffer's first 16 frames as `ramp`'s values (`0x728957`) and
    /// holds 0.5 after; the buffer after it is all at 0.5.
    #[test]
    fn a_change_of_the_options_ramps_over_16_frames() {
        let sound = EngineSound {
            aems: Some(flat_layer(12_000)),
            ..sound(sweep(60), None)
        };
        let (mut steady, mut changed) = (Mix::new(&sound), Mix::new(&sound));
        for _ in 0..20 {
            let (a, _) = port_buffer(&sound, &mut steady, 1.0, 4_000.0, 1.0);
            let (b, _) = port_buffer(&sound, &mut changed, 1.0, 4_000.0, 1.0);
            assert_eq!(a, b);
        }
        let (a, _) = port_buffer(&sound, &mut steady, 1.0, 4_000.0, 1.0);
        let (b, _) = port_buffer(&sound, &mut changed, 0.5, 4_000.0, 1.0);
        assert!(a.iter().any(|v| v.abs() > 1_000.0), "the engine sounds");
        for (n, (a, b)) in a.iter().zip(&b).enumerate() {
            let want = a * ramp(1.0, 0.5, n);
            assert!((b - want).abs() <= want.abs() * 1e-6, "{n}: {b} for {want}");
            if n >= 16 {
                assert_eq!(*b, a * 0.5, "{n}");
            }
        }
        // No step over the signal's own: the ramp's 1/17 share a frame.
        assert!((b[0] / a[0] - ramp(1.0, 0.5, 0)).abs() < 1e-6);
        let (a, _) = port_buffer(&sound, &mut steady, 1.0, 4_000.0, 1.0);
        let (b, _) = port_buffer(&sound, &mut changed, 0.5, 4_000.0, 1.0);
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(*b, a * 0.5);
        }
    }

    /// MIX G1: the engine channel is inside the Ginsu's levels (`0x473E60`)
    /// and the graph's (`0x474310`): at a lower channel the same engine
    /// is quieter in the sum itself, the options' scale left at 1.
    #[test]
    fn the_channel_is_inside_the_levels() {
        let sound = EngineSound {
            aems: Some(flat_layer(12_000)),
            ..sound(flat_ginsu(12_000), None)
        };
        let (mut full, mut low) = (Mix::new(&sound), Mix::new(&sound));
        let (mut l, mut r) = (vec![0.0f32; GRAIN_FRAMES], vec![0.0f32; GRAIN_FRAMES]);
        let (mut quiet, mut loud) = (0.0f32, 0.0f32);
        for _ in 0..40 {
            full.set_levels(aems::CHANNEL_FULL, 1.0);
            fill_stereo(&sound, &mut full, 4_000.0, 1.0, None, &mut l, &mut r);
            loud = l[GRAIN_FRAMES - 1];
            low.set_levels(aems::CHANNEL_FULL / 4, 1.0);
            fill_stereo(&sound, &mut low, 4_000.0, 1.0, None, &mut l, &mut r);
            quiet = l[GRAIN_FRAMES - 1];
        }
        assert_eq!(low.mixer.channel(), aems::CHANNEL_FULL / 4);
        assert!(loud > 1_000.0, "{loud}");
        assert!(quiet < loud * 0.3 && quiet > 0.0, "{quiet} against {loud}");
    }
}
