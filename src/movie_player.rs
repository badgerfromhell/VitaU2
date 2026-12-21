//! The movie player (item 170; research note N15b, `n15_clock_spec.json`,
//! `n15_display_spec.json`, `n15_player_spec.json`): what the original does
//! each frame a movie plays, apart from the decode (`vp6`) and the file
//! (`ea_movie`).
//!
//! - **The clock** (`0x6FEE83`, `0x6FED61`): milliseconds from the system's
//!   timer, wrapping; while the movie has audio, each newer audio time pulls
//!   the clock toward it, the drift decaying by an eighth, and past 264 ms
//!   the base moves an eighth of the drift and the drift resets.
//! - **Admission** (`0x6FEE07`): the rate times a millisecond (`0.001` as an
//!   `f32`), kept wide, times the elapsed milliseconds; a new frame is due
//!   only when that is strictly greater than the counter the last fetch left
//!   (`+0x44`). The wide product is compared, its `f32` store requested.
//! - **The fetch** (`0x700AFF`, `0x6FE7E2`): the counter counts every chunk
//!   taken, the header first, so after frame `n` it is `n + 2`. One chunk is
//!   taken; requested minus the counter in 1 to 16 decodes and drops one more
//!   and takes the next; past 16 it seeks the next keyframe.
//! - **A tick** (`0x531DF0`): the first shows frame 0 and starts the clock,
//!   the audio, the volume and the subtitles; later ones keep the frame until
//!   one is due, then fetch; with no frame left the movie is over once its
//!   audio is (`0x6FE83E`).
//! - **Skip** (`0x553940`, `0x55AFE0`): the movie screen adds each frame's
//!   time to a timer from its creation; Accept or Start passes the movie
//!   only once that is strictly over half a second (`f32[0x784260]`), on
//!   the pad's own press edge, carried across a queue's movies
//!   ([`SkipInput`]).
//! - **Volume** (`0x525E10`, `0x6FEFEF`): the movie's signed byte in
//!   GLOBALB's chunk `0x39020` times Master Volume times Speech & Movie
//!   Volume, truncated and clamped to 0..127, then times `1/127`.
//! - **Subtitles** (`0x57DAA0`, `0x576430`, `0x576460`): `SUBTITLES\` and
//!   the movie's name in capitals, eight-byte rows (whole seconds, a word
//!   unused, a language hash) to `0xFFFF`; their own wall clock from the
//!   first frame, at most one row a tick, due once its second is at or
//!   under the clock's whole seconds.
//! - **The picture** (`0x7004F7`, `0x6FFD4A`, `0x536850`): full-range Y and
//!   the chroma through the original's rounded tables to BGRA; the texture's
//!   rows the next power of two of the height, and a name ending in `6` (every
//!   `.vp6`) flips V, which turns VP6's bottom-up rows upright.
//!
//! Arithmetic follows the research's Python: an x87 product kept to 64 bits of
//! significand, an `f32` at each store.

/// `f32[0x78435C]`: a millisecond, in seconds.
pub const MILLISECOND: f32 = 0.001;
/// `f32[0x784260]`: the movie screen's timer must pass this for a skip.
pub const SKIP_AFTER: f32 = 0.5;
/// `f32[0x78A94C]`: a volume level to the voice's scalar.
pub const LEVEL_SCALE: f32 = 1.0 / 127.0;
/// `0x700AFF`: further behind than this, the fetch seeks a keyframe.
pub const SEEK_PAST: i32 = 16;
/// `0x6FED61`: a drift whose size is over this moves the base.
pub const DRIFT_LIMIT: i32 = 264;
/// The clock's scale (`+0x5C`'s, the constructor's): one to one.
pub const CLOCK_SCALE: u32 = 0x1000;
/// `f32[0x7C3504]`, `[0x7C3500]`, `[0x7C34FC]`, `[0x7C34F8]`: U to blue, U
/// to green, V to green, V to red.
pub const CHROMA: [f32; 4] = [1.772, -0.3441, -0.7141, 1.402];
/// A subtitle file's last row, its seconds.
pub const SUBTITLE_END: u16 = 0xFFFF;
/// The rows that end a line: a hash no language file holds, so the line
/// shows nothing (52 of the 22 files' rows).
pub const SUBTITLE_CLEAR: u32 = 0x001A_20BA;

/// An x87 value: `mantissa * 2^exponent`, the mantissa at most 64 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wide {
    mantissa: u128,
    exponent: i32,
}

impl Wide {
    fn of_f32(value: f32) -> Self {
        let bits = value.to_bits();
        let exponent = ((bits >> 23) & 0xFF) as i32;
        let fraction = u128::from(bits & 0x7F_FFFF);
        if exponent == 0 {
            Self {
                mantissa: fraction,
                exponent: -149,
            }
        } else {
            Self {
                mantissa: fraction | 0x80_0000,
                exponent: exponent - 150,
            }
        }
    }

    /// The exact product, rounded to `bits` significant bits, nearest even.
    fn product(self, other: Self, bits: u32) -> Self {
        Self {
            mantissa: self.mantissa * other.mantissa,
            exponent: self.exponent + other.exponent,
        }
        .round(bits)
    }

    fn round(self, bits: u32) -> Self {
        let length = 128 - self.mantissa.leading_zeros();
        if length <= bits {
            return self;
        }
        let shift = length - bits;
        let kept = self.mantissa >> shift;
        let rest = self.mantissa & ((1u128 << shift) - 1);
        let half = 1u128 << (shift - 1);
        let up = rest > half || (rest == half && kept & 1 == 1);
        Self {
            mantissa: (kept + u128::from(up)) << shift,
            exponent: self.exponent,
        }
    }

    /// Whether the value is strictly greater than `value`.
    fn above(self, value: u32) -> bool {
        if self.exponent >= 0 {
            (self.mantissa << self.exponent) > u128::from(value)
        } else {
            let shift = (-self.exponent) as u32;
            if shift >= 96 {
                // Under 2^-16 of a unit times 2^80: only 0 compares.
                return self.mantissa > 0 && value == 0;
            }
            self.mantissa > (u128::from(value) << shift)
        }
    }

    /// Truncated toward zero.
    fn whole(self) -> u128 {
        if self.exponent >= 0 {
            self.mantissa << self.exponent
        } else if self.exponent <= -128 {
            0
        } else {
            self.mantissa >> (-self.exponent)
        }
    }

    /// Its `f32` store.
    fn to_f32(self) -> f32 {
        let rounded = self.round(24);
        (rounded.mantissa as f64 * 2f64.powi(rounded.exponent)) as f32
    }
}

/// `0x6FEE83`: the clock's running total, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timer {
    pub last: u32,
    pub total: u64,
}

impl Timer {
    /// The system's time `now` (ms, wrapping): the total moves on by the
    /// wrapped difference, scaled unless the scale is one to one.
    pub fn tick(&mut self, now: u32, scale: u32) -> u32 {
        let delta = now.wrapping_sub(self.last);
        let advance = if scale == CLOCK_SCALE {
            u64::from(delta)
        } else {
            (u64::from(delta) * u64::from(scale)) >> 12
        };
        self.last = now;
        self.total = self.total.wrapping_add(advance);
        delta
    }
}

/// `0x6FED61`'s state: the base (`+0x4C`), the last audio time (`+0x50`),
/// whether the audio leads (`+0x54`) and the drift (`+0x58`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sync {
    pub base: u32,
    pub last_audio: i32,
    pub audio: bool,
    pub drift: i32,
}

impl Sync {
    /// The milliseconds since the base at `current` (the timer's low word),
    /// with `observed` the audio's time when it has one.
    pub fn elapsed(&mut self, current: u32, observed: Option<i32>) -> i32 {
        let mut elapsed = current.wrapping_sub(self.base) as i32;
        let Some(observed) = observed.filter(|_| self.audio) else {
            return elapsed;
        };
        if observed > self.last_audio {
            self.last_audio = observed;
            self.drift = self
                .drift
                .wrapping_sub(self.drift / 8)
                .wrapping_sub(elapsed)
                .wrapping_add(observed);
            // `max(drift, -drift)` wrapping: `i32::MIN` stays negative.
            if self.drift.max(self.drift.wrapping_neg()) > DRIFT_LIMIT {
                self.base = self.base.wrapping_add((self.drift / -8) as u32);
                self.drift = 0;
                elapsed = current.wrapping_sub(self.base) as i32;
            }
        }
        elapsed
    }
}

/// `0x6FEE07`'s answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Due {
    /// The product past the last counter, strictly.
    pub advance: bool,
    /// `+0x48`: the product's `f32` store, the frame asked for.
    pub requested: f32,
}

impl Due {
    /// `0x75BED4`: the request truncated, for the fetch.
    pub fn index(&self) -> u32 {
        self.requested as u32
    }
}

/// `0x6FEE07`: whether a frame is due at `elapsed` plus `offset` ms, at
/// `rate` frames a second, after the counter `last`.
pub fn due(rate: f32, elapsed: i32, offset: u32, last: u32) -> Due {
    let time = (elapsed as u32).wrapping_add(offset);
    let step = Wide::of_f32(rate).product(Wide::of_f32(MILLISECOND), 64);
    let wide = step.product(
        Wide {
            mantissa: u128::from(time),
            exponent: 0,
        },
        64,
    );
    Due {
        advance: wide.above(last),
        requested: wide.to_f32(),
    }
}

/// The frames a fetch passed over and what it returned.
#[derive(Debug, PartialEq, Eq)]
pub struct Fetched<T> {
    pub frame: Option<T>,
    /// Frames decoded or passed and not shown.
    pub discarded: u32,
    pub key_seek: bool,
    /// Requested minus the counter after the first take.
    pub delta: i32,
}

/// `0x700AFF`'s counter (`+0x20`): every chunk taken, the header first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fetcher {
    pub counter: u32,
}

impl Fetcher {
    /// The constructor's two takes: the header, then frame 0 from `take`.
    pub fn first<T>(&mut self, mut take: impl FnMut(bool) -> Option<(T, bool)>) -> Option<T> {
        self.counter = 2;
        take(false).map(|(frame, _)| frame)
    }

    /// One fetch for frame `requested`. `take(seeking)` gives the next
    /// frame and whether it is a keyframe, `None` at the end; `seeking`
    /// says a keyframe is being sought, so the frames before it need not be
    /// decoded.
    pub fn fetch<T>(
        &mut self,
        requested: u32,
        mut take: impl FnMut(bool) -> Option<(T, bool)>,
    ) -> Fetched<T> {
        let mut pull = |counter: &mut u32, seeking: bool| {
            *counter = counter.wrapping_add(1);
            take(seeking)
        };
        let mut frame = pull(&mut self.counter, false);
        let delta = requested.wrapping_sub(self.counter) as i32;
        let mut discarded = 0;
        let mut key_seek = false;
        if delta > SEEK_PAST {
            key_seek = true;
            while frame.is_some() {
                discarded += 1;
                frame = pull(&mut self.counter, true);
                if matches!(frame, Some((_, true))) {
                    break;
                }
            }
        } else if delta > 0 && frame.is_some() {
            discarded += 1;
            frame = pull(&mut self.counter, false);
        }
        Fetched {
            frame: frame.map(|(frame, _)| frame),
            discarded,
            key_seek,
            delta,
        }
    }
}

/// What a tick asks of the screen.
#[derive(Debug, PartialEq, Eq)]
pub enum Step<T> {
    /// The first tick: frame 0; the clock, the audio and the subtitles
    /// start now.
    Start(T),
    /// A new frame to upload.
    Show(T),
    /// The frame shown stays.
    Hold,
    /// No frame left and the audio done: the movie is over.
    Complete,
}

/// `0x531DF0`'s player: one movie.
#[derive(Clone, Debug)]
pub struct Player {
    /// `+0x34`: the first tick is still to come.
    first: bool,
    /// A frame is held.
    frame: bool,
    /// `+0x44`: the counter after the last fetch; the constructor's 0.
    pub last: u32,
    /// `+0x48`.
    pub requested: f32,
    /// `+0x40`.
    pub offset: u32,
    pub rate: f32,
    pub timer: Timer,
    pub sync: Sync,
    pub fetcher: Fetcher,
    /// Frames passed over, for the run log.
    pub discarded: u64,
    pub seeks: u64,
}

impl Player {
    /// A movie at `rate` frames a second, with audio or without.
    pub fn new(rate: f32, audio: bool) -> Self {
        Self {
            first: true,
            frame: false,
            last: 0,
            requested: 0.0,
            offset: 0,
            rate,
            timer: Timer::default(),
            sync: Sync {
                audio,
                ..Sync::default()
            },
            fetcher: Fetcher::default(),
            discarded: 0,
            seeks: 0,
        }
    }

    /// One tick at the system's time `now` (ms), with the audio's time and
    /// whether it has finished; `take` as [`Fetcher::fetch`]'s.
    pub fn tick<T>(
        &mut self,
        now: u32,
        audio_time: Option<i32>,
        audio_finished: bool,
        mut take: impl FnMut(bool) -> Option<(T, bool)>,
    ) -> Step<T> {
        if self.first {
            self.first = false;
            self.timer.last = now;
            self.timer.total = u64::from(now);
            self.sync.base = now;
            return match self.fetcher.first(&mut take) {
                Some(frame) => {
                    self.frame = true;
                    Step::Start(frame)
                }
                // The original dereferences frame 0; every installed movie
                // has one. Without it the movie is over at once.
                None => Step::Complete,
            };
        }
        self.timer.tick(now, CLOCK_SCALE);
        let elapsed = self.sync.elapsed(self.timer.total as u32, audio_time);
        let mut shown = None;
        if self.frame {
            let due = due(self.rate, elapsed, self.offset, self.last);
            if !due.advance {
                return Step::Hold;
            }
            self.requested = due.requested;
            let fetched = self.fetcher.fetch(due.index(), &mut take);
            self.last = self.fetcher.counter;
            self.discarded += u64::from(fetched.discarded);
            self.seeks += u64::from(fetched.key_seek);
            self.frame = fetched.frame.is_some();
            shown = fetched.frame;
        }
        match shown {
            Some(frame) => Step::Show(frame),
            None if audio_finished => Step::Complete,
            None => Step::Hold,
        }
    }

    /// Whether the last frame has gone and the audio is awaited.
    pub fn ended(&self) -> bool {
        !self.first && !self.frame
    }
}

/// `0x55AFE0`: whether Accept or Start passes the movie, the screen's timer
/// (`+0x4C`) having been added to each frame (`f32` stores).
pub fn skip_allowed(timer: f32) -> bool {
    timer > SKIP_AFTER
}

/// The movie screen's skip input (`0x55AFE0`): PAD_ACCEPT (`0x406415E3`)
/// or PAD_START (`0xB5AF2461`, bStringHash("PAD_START"); PAD_BACK is
/// `0x911AB364`, which the screen never tests), each only once
/// [`skip_allowed`]. The front end's pad (`0x54D4B0`) sends both on the
/// press edge alone: a local mask takes a button's bit when it is in the
/// pad's current mask (`+4`) and not its previous one (`+0`), Accept on bit
/// 4 and Start on bit 6 (`0x7F7D30`, `0x7F7D38` in `0x7F7D20`'s table), and
/// that edge is the pad's own, kept from frame to frame whatever screen is
/// up. So one input is carried across a queue's movies, as the screen's
/// timer is (only `0x553940`, the screen's creation, zeroes `+0x4C`): a
/// button held over an advance is not the next movie's press (run 0213's
/// DriftTut, ended on its first tick by the X that skipped SCENE20), and a
/// press refused under half a second does not fire later while it is held.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkipInput {
    before: crate::pad_bindings::PadState,
    taps: crate::pad_bindings::Taps,
}

impl SkipInput {
    /// The input as a queue or a movie starts, `pad` the pad then: a button
    /// held from the menu that started it is not a press.
    pub fn seeded(pad: crate::pad_bindings::PadState) -> Self {
        Self {
            before: pad,
            taps: crate::pad_bindings::Taps::default(),
        }
    }

    /// One tick's `pad` (its buttons): whether it passes the movie, the
    /// screen's timer at `timer`. Accept as the menus bind it; START on its
    /// raw edge, as the main loop reads it, since it is never bound.
    pub fn skip(
        &mut self,
        pad: &crate::pad_bindings::PadState,
        bindings: &crate::pad_bindings::Bindings,
        timer: f32,
    ) -> bool {
        use crate::pad_bindings::{CTRL_CROSS, CTRL_START};
        self.taps.update(pad, &self.before, &bindings.all_chords());
        let accept = bindings.pressed_menu(pad, &self.before, &self.taps) & CTRL_CROSS != 0;
        let start = pad.buttons & CTRL_START != 0 && self.before.buttons & CTRL_START == 0;
        self.before = *pad;
        (accept || start) && skip_allowed(timer)
    }

    /// The pad as the last tick left it, for the main loop's edge after the
    /// movie.
    pub fn before(&self) -> crate::pad_bindings::PadState {
        self.before
    }
}

/// `0x525E10` and `0x6FEFEF`: the level 0..127 and the voice's scalar, for
/// the movie's signed byte (`-1` when it has no record) and the two option
/// sliders.
pub fn volume(byte: i8, master: f32, movie: f32) -> (u8, f32) {
    // The two sliders' product first, kept wide, then the byte: exact in
    // 64 bits of significand. Only a positive product truncates above 0.
    let negative = (byte < 0) ^ (master < 0.0) ^ (movie < 0.0);
    let level = if negative || byte == 0 {
        0
    } else {
        let scale = Wide::of_f32(master.abs()).product(Wide::of_f32(movie.abs()), 64);
        let wide = scale.product(
            Wide {
                mantissa: u128::from(byte.unsigned_abs()),
                exponent: 0,
            },
            64,
        );
        wide.whole().min(127) as u8
    };
    let scalar = (f64::from(level) * f64::from(LEVEL_SCALE)) as f32;
    (level, scalar)
}

/// The movie volume records (GLOBALB's chunk `0x39020`, `0x52CD90`): a name
/// in 31 bytes and a signed byte at `+0x1F`, 32 bytes each, the chunk's
/// payload aligned to 16 from its address plus 0x17.
pub fn volume_records(globalb: &[u8]) -> Vec<(String, i8)> {
    let mut out = Vec::new();
    volume_chunks(globalb, 0, globalb.len(), &mut out);
    out
}

/// The chunks from `at` to `end`, into the containers (the id's top bit).
fn volume_chunks(bundle: &[u8], mut at: usize, end: usize, out: &mut Vec<(String, i8)>) {
    while at + 8 <= end {
        let word = |at: usize| {
            u32::from_le_bytes([bundle[at], bundle[at + 1], bundle[at + 2], bundle[at + 3]])
        };
        let id = word(at);
        let next = (at + 8).saturating_add(word(at + 4) as usize).min(end);
        if id & 0x8000_0000 != 0 {
            volume_chunks(bundle, at + 8, next, out);
        } else if id == 0x0003_9020 {
            let start = (at + 0x17) & !15;
            for record in bundle.get(start..next).unwrap_or(&[]).chunks_exact(32) {
                let name_end = record[..31].iter().position(|&b| b == 0).unwrap_or(31);
                if name_end > 0 {
                    let name = String::from_utf8_lossy(&record[..name_end]).into_owned();
                    out.push((name, record[31] as i8));
                }
            }
        }
        at = next;
    }
}

/// `0x51C580`, `0x51C5D0`: the byte for `movie`, -1 when it has no record.
pub fn volume_byte(records: &[(String, i8)], movie: &str) -> i8 {
    records
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(movie))
        .map_or(-1, |&(_, byte)| byte)
}

/// One subtitle row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubtitleRow {
    pub second: u16,
    pub language_hash: u32,
}

/// A movie's subtitles (`0x57DAA0`) and their clock (`0x576430`).
#[derive(Clone, Debug, Default)]
pub struct Subtitles {
    pub rows: Vec<SubtitleRow>,
    pub index: usize,
    /// The clock's `f32` store, seconds.
    pub seconds: f32,
    /// Started at the first frame (`0x5764B0`).
    pub started: bool,
}

/// `SUBTITLES\` and `movie` in capitals.
pub fn subtitle_path(movie: &str) -> String {
    format!("SUBTITLES/{}", movie.to_ascii_uppercase())
}

impl Subtitles {
    /// A subtitle file's rows to its `0xFFFF`.
    pub fn parse(bytes: &[u8]) -> Self {
        let mut rows = Vec::new();
        for row in bytes.chunks_exact(8) {
            let second = u16::from_le_bytes([row[0], row[1]]);
            if second == SUBTITLE_END {
                break;
            }
            rows.push(SubtitleRow {
                second,
                language_hash: u32::from_le_bytes([row[4], row[5], row[6], row[7]]),
            });
        }
        Self {
            rows,
            ..Self::default()
        }
    }

    /// `0x576460` after `0x576430`: `elapsed_ms` more (`0x43BE20`'s, a
    /// negative step clamped to 0 by the caller), and the row now due, at
    /// most one.
    pub fn tick(&mut self, elapsed_ms: f64) -> Option<u32> {
        if !self.started {
            return None;
        }
        let wide = elapsed_ms * f64::from(MILLISECOND) + f64::from(self.seconds);
        self.seconds = wide as f32;
        let row = *self.rows.get(self.index)?;
        let whole = (wide.trunc() as i64 as u32) & 0xFFFF;
        (u32::from(row.second) <= whole).then(|| {
            self.index += 1;
            row.language_hash
        })
    }
}

/// `0x7004F7`: chroma `c`'s four contributions, each `(c - 128) k` stored as
/// an `f32` and rounded half away from zero (`0x7004B9`).
pub fn chroma_terms(c: u8) -> [i16; 4] {
    CHROMA.map(|k| {
        let value = f64::from((f64::from(c) - 128.0) as f32 * k);
        let stored = value as f32;
        (if stored > 0.0 {
            (f64::from(stored) + 0.5).trunc()
        } else if stored < 0.0 {
            (f64::from(stored) - 0.5).trunc()
        } else {
            0.0
        }) as i16
    })
}

/// `0x6FFD4A`: one pixel, BGRA, each lane clamped to a byte (`PACKUSWB`).
pub fn bgra(y: u8, u: u8, v: u8) -> [u8; 4] {
    let a = chroma_terms(u);
    let b = chroma_terms(v);
    let y = i32::from(y);
    let lane = |value: i32| value.clamp(0, 255) as u8;
    [
        lane(y + i32::from(a[0])),
        lane(y + i32::from(a[1]) + i32::from(b[2])),
        lane(y + i32::from(b[3])),
        255,
    ]
}

/// `0x536850`'s texture mapping: the backing's rows, and V at the quad's
/// top and bottom; U runs 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    pub backing_height: u32,
    pub v_top: f32,
    pub v_bottom: f32,
}

/// The mapping for a picture `height` rows high; `flip` when the movie's
/// name ends in `6`.
pub fn mapping(height: u32, flip: bool) -> Mapping {
    let mut backing = if height == 0 { 0 } else { 2 };
    let mut v = height.saturating_sub(1) >> 1;
    while v != 0 {
        v >>= 1;
        backing <<= 1;
    }
    let ratio = f64::from(height) / f64::from(backing.max(1));
    if flip {
        Mapping {
            backing_height: backing,
            v_top: (ratio - f64::from(MILLISECOND)) as f32,
            v_bottom: MILLISECOND,
        }
    } else {
        Mapping {
            backing_height: backing,
            v_top: 0.0,
            v_bottom: ratio as f32,
        }
    }
}

/// Whether a movie's file name flips it (`0x536850`): it ends in `6`.
pub fn flips(file_name: &str) -> bool {
    file_name.ends_with('6')
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVIES: &str = "../nfsu2/MOVIES";
    const GAME: &str = "../nfsu2";

    /// A movie played to its end at 25 fps on a steady clock: every frame
    /// shown once, frame `n` at `(n + 1) * 40` ms on, none dropped; then
    /// the end waits for the audio.
    #[test]
    fn a_movie_plays_every_frame_in_time() {
        let frames = 60u32;
        let mut player = Player::new(25.0, true);
        let mut next = 0u32;
        let mut take = |_seeking: bool| {
            (next < frames).then(|| {
                next += 1;
                (next - 1, next == 1)
            })
        };
        assert_eq!(
            player.tick(1_000, Some(0), false, &mut take),
            Step::Start(0)
        );
        let mut shown = vec![(0u32, 0u32)];
        let mut ms = 0;
        loop {
            ms += 5;
            match player.tick(1_000 + ms, Some(ms as i32), false, &mut take) {
                Step::Show(frame) => shown.push((frame, ms)),
                Step::Hold if player.ended() => break,
                Step::Hold => {}
                step => panic!("{step:?}"),
            }
        }
        assert_eq!(shown.len(), frames as usize);
        for (index, &(frame, at)) in shown.iter().enumerate().skip(2) {
            assert_eq!(frame, index as u32);
            // Frame n at (n + 1) * 40 ms: a millisecond's f32 is a shade
            // over 0.001, so the product at the boundary is past n + 1.
            assert_eq!(at, (index as u32 + 1) * 40, "frame {index}");
        }
        assert_eq!(player.discarded, 0);
        assert_eq!(
            player.tick(1_000 + ms + 5, Some(ms as i32), true, &mut take),
            Step::Complete
        );
    }

    /// `0x55AFE0` and `0x54D4B0`: a skip is Accept's or START's press edge,
    /// carried across a queue's movies, past half a second.
    #[test]
    fn a_held_skip_passes_one_movie() {
        use crate::pad_bindings::{
            Bindings, Chord, Input, MenuAction, PadState, CTRL_CIRCLE, CTRL_CROSS, CTRL_SQUARE,
            CTRL_START, CTRL_TRIANGLE,
        };
        let held = |buttons| PadState {
            buttons,
            ..Default::default()
        };
        let free = PadState::default();
        let bindings = Bindings::default();
        for button in [CTRL_CROSS, CTRL_START] {
            // Run 0213: SCENE20 skipped at 8.5 s, the button held into
            // DriftTut on the queue's carried timer.
            let mut skip = SkipInput::seeded(free);
            assert!(skip.skip(&held(button), &bindings, 8.5));
            for timer in [8.52, 8.55, 9.5] {
                assert!(!skip.skip(&held(button), &bindings, timer));
            }
            assert_eq!(skip.before(), held(button));
            // Let go and pressed again: at once, the timer long past.
            assert!(!skip.skip(&free, &bindings, 9.55));
            assert!(skip.skip(&held(button), &bindings, 9.6));

            // Refused under half a second, and not fired later while held.
            let mut skip = SkipInput::seeded(free);
            assert!(!skip.skip(&held(button), &bindings, 0.3));
            assert!(!skip.skip(&held(button), &bindings, 0.6));
            assert!(!skip.skip(&held(button), &bindings, 1.0));
            assert!(!skip.skip(&free, &bindings, 1.05));
            assert!(skip.skip(&held(button), &bindings, 1.1));

            // Held from the menu that started the queue: no press.
            let mut skip = SkipInput::seeded(held(button));
            assert!(!skip.skip(&held(button), &bindings, 1.0));
            assert!(!skip.skip(&held(button), &bindings, 1.5));
            assert!(!skip.skip(&free, &bindings, 1.6));
            assert!(skip.skip(&held(button), &bindings, 1.7));
        }
        // Back is not the screen's: CIRCLE and TRIANGLE never skip.
        for button in [CTRL_CIRCLE, CTRL_TRIANGLE] {
            let mut skip = SkipInput::seeded(free);
            assert!(!skip.skip(&held(button), &bindings, 1.0));
            assert!(!skip.skip(&free, &bindings, 1.1));
            assert!(!skip.skip(&held(button), &bindings, 1.2));
        }
        // Accept on SQUARE (Option takes the CROSS): SQUARE skips, CROSS not.
        let mut rebound = Bindings::default();
        assert_eq!(
            rebound.bind_menu(MenuAction::Accept, Chord::plain(Input::Square)),
            Some(MenuAction::Option)
        );
        let mut skip = SkipInput::seeded(free);
        assert!(!skip.skip(&held(CTRL_CROSS), &rebound, 1.0));
        assert!(!skip.skip(&free, &rebound, 1.1));
        assert!(skip.skip(&held(CTRL_SQUARE), &rebound, 1.2));
        // START is the raw edge whatever Accept is bound to.
        assert!(!skip.skip(&free, &rebound, 1.3));
        assert!(skip.skip(&held(CTRL_START), &rebound, 1.4));
    }

    /// Every subtitle row's hash is a line of the game's English text but
    /// the clearing rows', which no language file holds.
    #[test]
    fn every_subtitle_has_its_text() {
        let Ok(english) = std::fs::read(format!("{GAME}/LANGUAGES/English.bin")) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let Ok(entries) = std::fs::read_dir(format!("{GAME}/SUBTITLES")) else {
            return;
        };
        let (mut rows, mut missing) = (0, Vec::new());
        for entry in entries.flatten() {
            let bytes = std::fs::read(entry.path()).expect("subtitle file");
            for row in Subtitles::parse(&bytes).rows {
                rows += 1;
                if strings.get(row.language_hash).is_none() && row.language_hash != SUBTITLE_CLEAR {
                    missing.push((entry.file_name(), row.second, row.language_hash));
                }
            }
        }
        assert!(rows > 100, "{rows}");
        assert!(missing.is_empty(), "{missing:x?}");
    }
}
