//! The race replay (item 175; research note N50,
//! `tools/research-next/n50_handover_spec.json` and its packets): the
//! original's recorder, its input stream and its checkpoints' cadence, the
//! playback's frame admission and timing, and the replay screen's controls
//! and camera cycle (`UI_ReplayControl.fng`, `0x4C0AA0`).
//!
//! **What the original records** (`0x57AAD0`, `0x5809C0`, `0x5EA360`): not a
//! pose a frame. A replay is the race simulated again from a complete
//! checkpoint of the world, every active car's state included, driven by the
//! recorded input: the controllers' events on channel 0, each frame's
//! duration on channel 1, the random state on channel 2 and the streamer's on
//! channel 4 of one 0x40000-byte bit stream ([`Stream`]), which stops at its
//! end and never wraps.
//!
//! **The checkpoints** (`replay_snapshots`, R3): the race's world taken at
//! the original's marks ([`LapSchedule`], [`InstantSchedule`]) with the
//! stream's place ([`Stream::checkpoint`], `0x57A780`); a seek puts one back
//! and the replay re-runs the port's simulation on the recorded controls
//! and durations from there. The live race is still restarted on the frame
//! the recorder opens (ours), so its first snapshot is the race's start as
//! the port's own restart makes it (`0x603EB0` case 1).
//!
//! **When the original records** ([`recorder_arms`]): every load
//! (`0x57F2D0` into `0x60A680`) builds a new recorder (`0x57A860`, 0x50F0
//! bytes at `0x8650B8`) with `+0x50EC` 1, no stream (`+0x8C` 0), no
//! `INSTANT_REPLAY` held (`+0xB8` 0) and unarmed (`+0x78` -1), and clears
//! the flow's state-4 latch (`+0x3C`, `0x60A89A`). The arm (`0x57AAD0`) is
//! called when the flow first reaches state 4 (`0x60B4E6`, not in sessions
//! 8 and `0x200`) and at a restart's reload (`0x57D190`, `0x60A8B1`); it
//! allocates the stream only for an unarmed recorder, a race kind
//! (`0x89E7B0`) neither 0 nor 7, offline (`0x5F00F0`) and one player
//! (`0x89E7C0` not 2). With no stream the frame's step (`0x581050`) takes
//! no snapshot, no `INSTANT_REPLAY` is held and Replay stays greyed
//! (`0x4C2640`, `race_pause::replay_live`). The stream stops at its end
//! ([`Stream`]) and the recorder goes with the next load.
//!
//! **An outrun is never recorded.** It runs inside free roam's world, loaded
//! and its state 4 reached as kind 0, which the arm refuses; its start
//! (`0x607180`) writes kind 7, which the arm refuses too, and its end
//! (`0x5F8490`) kind 0, neither touching the recorder; and it has no
//! post-race pages, its result shown on the HUD (`0x4C7F00`). So its pause's
//! Replay is always greyed. The port's race is its own launch (`relaunch`),
//! its recording gone with it as the original's with the next load, and
//! free roam's launch, where the outruns run, records nothing.

/// `0x89E7B0` in free roam, which the arm refuses (`0x57AAE8`).
pub const FREE_ROAM_KIND: u32 = 0;
/// `0x89E7B0` in an outrun (`0x607180`), which the arm refuses (`0x57AB1A`).
pub const OUTRUN_KIND: u32 = 7;
/// The sessions (`0x850078`) whose first state 4 skips the arm (`0x60B505`,
/// `0x60B50A`): the online ones, which the Vita has none of.
pub const UNARMED_SESSIONS: [u32; 2] = [8, 0x200];

/// Whether the original arms its recorder (`0x57AAD0` from `0x60B3A0`'s
/// first state 4) for a race of `race_kind` in `session`: not free roam,
/// not an outrun, not an online session. Its other two gates, online
/// (`0x5F00F0`) and two players (`0x89E7C0` 2), the Vita never meets.
pub fn recorder_arms(session: u32, race_kind: u32) -> bool {
    !UNARMED_SESSIONS.contains(&session) && race_kind != FREE_ROAM_KIND && race_kind != OUTRUN_KIND
}

/// The stream's allocation (`0x57AAD0`, `0x575020`): 0x40000 bytes.
pub const STREAM_BYTES: usize = 0x40000;
/// The stream's header (`+0xC`): its first bit is `0xE4 * 8`.
pub const HEADER_BYTES: usize = 0xE4;
pub const START_BIT: u32 = (HEADER_BYTES * 8) as u32;
/// The writer's guard (`0x575140`): full once the cursor reaches the
/// allocation's bits less 0x44.
pub const GUARD_BITS: u32 = 0x44;

/// The five channels' repeat-count widths and defaults (`0x57AAD0`).
pub const CHANNELS: [(u32, u32); 5] = [(8, 0), (4, 1), (0, 0), (8, 0), (8, 0)];
/// Channel 0: the controllers' events (`0x5809C0`).
pub const EVENTS: usize = 0;
/// Channel 1: each frame's duration byte (`0x5EA360`).
pub const DURATION: usize = 1;

/// The duration byte's unit (`0x576CE0`, `f32[0x7A0618]`): 1/1800 s.
pub const DURATION_UNIT: f32 = 0.000_555_555_57;
/// The 1/4000 s tick (`0x86518C`, `f32[0x784268]`).
pub const TICK: f32 = 0.000_25;
/// The pacing's clamp (`f32[0x788150]`): a frame waits at most 0.03 s.
pub const PACE_CLAMP: f32 = 0.03;

/// Writes `n` low bits of `value` at bit `pos`, LSB first (`0x574F70`).
pub fn put_bits(bytes: &mut [u8], pos: u32, value: u32, n: u32) {
    for i in 0..n {
        let at = (pos + i) as usize;
        let mask = 1u8 << (at % 8);
        if (value >> i) & 1 != 0 {
            bytes[at / 8] |= mask;
        } else {
            bytes[at / 8] &= !mask;
        }
    }
}

/// Reads `n` bits at bit `pos`, LSB first (`0x574FD0`).
pub fn get_bits(bytes: &[u8], pos: u32, n: u32) -> u32 {
    let mut value = 0u32;
    for i in 0..n {
        let at = (pos + i) as usize;
        value |= u32::from((bytes[at / 8] >> (at % 8)) & 1) << i;
    }
    value
}

/// One channel's record (`+0x30`, stride 0x24).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Channel {
    repeat_bits: u32,
    default: u32,
    last_width: u32,
    repeats: u32,
    counter_at: u32,
    last_value: u32,
    read_used: u32,
    read_counter_at: u32,
    read_value: u32,
}

/// The input bit stream (`0x575020`): five run-length channels.
#[derive(Clone, Debug)]
pub struct Stream {
    bytes: Vec<u8>,
    /// `+8`, `+0x10`: the write and read cursors, in bits.
    write_bit: u32,
    read_bit: u32,
    /// `+0x20`, `+0x24`: the writes and reads made.
    writes: u32,
    reads: u32,
    /// `+0x28`: a read past the writes, or of another channel's tag.
    pub exhausted: bool,
    channels: [Channel; 5],
}

/// The reader's state a checkpoint keeps (`0x57A780`: 68 bytes of cursor,
/// count and run state), restored to read on from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadState {
    read_bit: u32,
    reads: u32,
    runs: [(u32, u32, u32); 5],
}

impl Stream {
    pub fn new(bytes: usize) -> Stream {
        let mut channels = [Channel::default(); 5];
        for (channel, &(repeat_bits, default)) in channels.iter_mut().zip(&CHANNELS) {
            channel.repeat_bits = repeat_bits;
            channel.default = default;
        }
        Stream {
            bytes: vec![0; bytes],
            write_bit: START_BIT,
            read_bit: START_BIT,
            writes: 0,
            reads: 0,
            exhausted: false,
            channels,
        }
    }

    /// Full: the writer refuses (`0x575140`'s guard).
    pub fn full(&self) -> bool {
        self.write_bit + GUARD_BITS >= self.bytes.len() as u32 * 8
    }

    /// The bytes written, the header's included.
    pub fn used_bytes(&self) -> usize {
        self.write_bit.div_ceil(8) as usize
    }

    pub fn capacity(&self) -> usize {
        self.bytes.len()
    }

    /// The bytes written so far, the header's included.
    pub fn written(&self) -> &[u8] {
        &self.bytes[..self.used_bytes()]
    }

    /// `0x575140`: `value`'s low `width` bits on `channel`. The same value at
    /// the same width as the channel's last only counts its run on, until the
    /// counter's width is spent; else the channel's 4-bit tag, a zeroed
    /// counter and the value. Refused (false) once full: no wrap.
    pub fn write(&mut self, value: u32, width: u32, channel: usize) -> bool {
        if self.full() {
            return false;
        }
        self.writes += 1;
        let c = &mut self.channels[channel];
        let limit = ((1u64 << c.repeat_bits) - 1) as u32;
        if c.counter_at != 0 && c.last_width == width && c.repeats != limit && c.last_value == value
        {
            c.repeats += 1;
            put_bits(&mut self.bytes, c.counter_at, c.repeats, c.repeat_bits);
            return true;
        }
        put_bits(&mut self.bytes, self.write_bit, channel as u32, 4);
        self.write_bit += 4;
        c.counter_at = self.write_bit;
        put_bits(&mut self.bytes, self.write_bit, 0, c.repeat_bits);
        c.repeats = 0;
        self.write_bit += c.repeat_bits;
        c.last_value = value;
        put_bits(&mut self.bytes, self.write_bit, value, width);
        self.write_bit += width;
        c.last_width = width;
        true
    }

    /// `0x575270`: the next value on `channel`, `width` bits; the channel's
    /// default once the writes are spent or the next tag is another
    /// channel's (both set [`Self::exhausted`]).
    pub fn read(&mut self, width: u32, channel: usize) -> u32 {
        let c = &mut self.channels[channel];
        if c.read_counter_at != 0 {
            let count = get_bits(&self.bytes, c.read_counter_at, c.repeat_bits);
            if c.read_used < count {
                c.read_used += 1;
                self.reads += 1;
                return c.read_value;
            }
        }
        if self.reads < self.writes {
            let tag = get_bits(&self.bytes, self.read_bit, 4);
            self.read_bit += 4;
            if tag == channel as u32 {
                c.read_counter_at = self.read_bit;
                c.read_used = 0;
                self.read_bit += c.repeat_bits;
                c.read_value = get_bits(&self.bytes, self.read_bit, width);
                self.read_bit += width;
                self.reads += 1;
                return c.read_value;
            }
        }
        self.exhausted = true;
        self.reads += 1;
        c.default
    }

    /// The reader's place, for a checkpoint.
    pub fn read_state(&self) -> ReadState {
        let mut runs = [(0, 0, 0); 5];
        for (run, c) in runs.iter_mut().zip(&self.channels) {
            *run = (c.read_used, c.read_counter_at, c.read_value);
        }
        ReadState {
            read_bit: self.read_bit,
            reads: self.reads,
            runs,
        }
    }

    /// Back to a checkpoint's place: a run extended since reads on.
    pub fn restore(&mut self, state: &ReadState) {
        self.read_bit = state.read_bit;
        self.reads = state.reads;
        self.exhausted = false;
        for (c, &(used, at, value)) in self.channels.iter_mut().zip(&state.runs) {
            c.read_used = used;
            c.read_counter_at = at;
            c.read_value = value;
        }
    }

    /// `0x57A780`'s record: the writer's place as a reader's, the 68 bytes a
    /// snapshot keeps (the write cursor and count, and each channel's
    /// repeats, counter and value), so a reader restored to it reads on
    /// from there, a run the writer extends later included (the repeats
    /// written stand as the repeats used).
    pub fn checkpoint(&self) -> ReadState {
        let mut runs = [(0, 0, 0); 5];
        for (run, c) in runs.iter_mut().zip(&self.channels) {
            *run = (c.repeats, c.counter_at, c.last_value);
        }
        ReadState {
            read_bit: self.write_bit,
            reads: self.writes,
            runs,
        }
    }

    /// The reader at the stream's start (the first checkpoint's place).
    pub fn rewind(&mut self) {
        self.restore(&ReadState {
            read_bit: START_BIT,
            reads: 0,
            runs: [(0, 0, 0); 5],
        });
    }
}

/// A controller event's 19-bit word (`0x579390`): the controller above bit
/// 16, the value in bits 8 to 15, the entry's id in the low byte.
pub fn event_word(controller: u8, id: u8, value: u8) -> u32 {
    (u32::from(controller & 7) << 16) | (u32::from(value) << 8) | u32::from(id)
}

/// `(controller, id, value)` of a word.
pub fn event_parts(word: u32) -> (u8, u8, u8) {
    ((word >> 16) as u8, word as u8, (word >> 8) as u8)
}

/// The frame's duration byte: the frame's seconds in 1/1800 s, nearest
/// (ours: the original's live byte `0x865140` is made elsewhere), at most
/// 255.
pub fn duration_byte(seconds: f32) -> u8 {
    (seconds.max(0.0) * 1800.0).round().min(255.0) as u8
}

/// `0x576CE0`: the byte's seconds.
pub fn duration_seconds(byte: u8) -> f32 {
    f32::from(byte) * DURATION_UNIT
}

/// `0x5EA3C8`'s pacing: the recorded `dt` less the frame's real seconds on
/// the carried `accumulator`, 0 at or under zero, at most 0.03; the frame
/// waits until that many seconds have passed since it began.
pub fn pace(dt: f32, real: f32, accumulator: f32) -> f32 {
    let sum = f64::from(dt) - f64::from(real) + f64::from(accumulator);
    if sum <= 0.0 {
        0.0
    } else {
        (sum as f32).min(PACE_CLAMP)
    }
}

/// One frame's events on channel 0 (`0x5809C0`): their count in 8 bits,
/// then each word in 19. False once the stream refuses.
pub fn write_events(stream: &mut Stream, words: &[u32]) -> bool {
    let count = words.len().min(255);
    let mut ok = stream.write(count as u32, 8, EVENTS);
    for &word in &words[..count] {
        ok &= stream.write(word, 19, EVENTS);
    }
    ok
}

/// The frame's events read back.
pub fn read_events(stream: &mut Stream) -> Vec<u32> {
    let count = stream.read(8, EVENTS);
    (0..count).map(|_| stream.read(19, EVENTS)).collect()
}

/// The time-spaced checkpoints (`0x57D060`, `LAP_SNAPSHOT`): one at the
/// start, then one each `spacing` seconds, at most `max`; at the most the
/// spacing doubles and every other one goes (the first kept).
#[derive(Clone, Debug, PartialEq)]
pub struct LapSchedule {
    /// `+0xBC`: the count; `0x4BEE10` admits the Replay row once above 0.
    pub count: i32,
    /// `+0xB0`.
    pub max: i32,
    /// `+0xC4`, 15 s at first.
    pub spacing: f32,
    /// Each checkpoint's frame and its 1/4000 s tick (`+0x28`, `+0x30`).
    pub taken: Vec<(u32, i32)>,
}

impl Default for LapSchedule {
    fn default() -> LapSchedule {
        LapSchedule {
            count: 0,
            max: 5,
            spacing: 15.0,
            taken: Vec::new(),
        }
    }
}

impl LapSchedule {
    /// Whether [`Self::step`] at `elapsed` ticks would capture: the
    /// thinning it would do first played on copies (the frame's world is
    /// taken before the frame runs only when it is wanted, ours).
    pub fn due(&self, elapsed: i32) -> bool {
        let seconds = f64::from(elapsed) * f64::from(TICK);
        let (mut count, mut spacing) = (self.count, self.spacing);
        loop {
            if seconds < f64::from(count) * f64::from(spacing) {
                return false;
            }
            if count == self.max {
                spacing *= 2.0;
                count = (count + 1) / 2;
                continue;
            }
            return true;
        }
    }

    /// One frame `elapsed` ticks after the first (`0x57D060`): at most one
    /// capture, when the elapsed seconds reach `count * spacing` (equal
    /// included); `capture` says whether the checkpoint was made.
    pub fn step(
        &mut self,
        elapsed: i32,
        frame: u32,
        tick: i32,
        capture: &mut dyn FnMut() -> bool,
    ) -> bool {
        let seconds = f64::from(elapsed) * f64::from(TICK);
        loop {
            if seconds < f64::from(self.count) * f64::from(self.spacing) {
                return false;
            }
            if self.count == self.max {
                self.spacing *= 2.0;
                let mut index = 0;
                self.taken.retain(|_| {
                    let keep = index % 2 == 0;
                    index += 1;
                    keep
                });
                self.count = self.taken.len() as i32;
                continue;
            }
            if capture() {
                self.taken.push((frame, tick));
                self.count += 1;
                return true;
            }
            return false;
        }
    }
}

/// `0x5806B0`'s instant checkpoints: two, one each 300 ticks of the 60 Hz
/// clock (`0x7FB720`), the oldest recycled (the highlights' capacity `+0xB4`
/// is 0 from `0x57AAD0`, so none is promoted).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InstantSchedule {
    /// `+0x74`: the clock the next is due at.
    pub next: i32,
    /// The instant checkpoints' frames, oldest first (`+0xB8` their count).
    pub taken: Vec<u32>,
}

impl InstantSchedule {
    pub const SLOTS: usize = 2;
    pub const SPACING: i32 = 300;

    /// Whether [`Self::step`] at `clock` would capture.
    pub fn due(&self, clock: i32) -> bool {
        clock >= self.next
    }

    pub fn step(&mut self, clock: i32, frame: u32, capture: &mut dyn FnMut() -> bool) -> bool {
        if clock < self.next {
            return false;
        }
        self.next = clock + Self::SPACING;
        if self.taken.len() >= Self::SLOTS {
            self.taken.remove(0);
        }
        if self.taken.len() < Self::SLOTS && capture() {
            self.taken.push(frame);
            return true;
        }
        false
    }
}

/// What `0x581050` makes of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Admission {
    /// `+0`: played from the stream.
    pub play: bool,
    /// `+4`: recorded.
    pub record: bool,
    /// `+0x1C`: the simulation held (paused, or three slow frames of four).
    pub skip: bool,
}

/// `0x581050` for frame `frame` of a recording `first..end` (`+0x78`,
/// `+0x7C`): inside it plays, paused or (`real_frame % 4 != 0`) slow
/// holding the simulation; at its end it records unless the stream is full,
/// or plays held when paused there.
pub fn admit(
    frame: u32,
    first: u32,
    end: u32,
    pause: bool,
    slow: bool,
    full: bool,
    real_frame: u32,
) -> Admission {
    let mut out = Admission::default();
    if frame == end {
        if pause {
            out.play = true;
            out.skip = true;
        } else if !full {
            out.record = true;
        }
    } else if first <= frame && frame < end {
        out.play = true;
        out.skip = pause || (slow && real_frame % 4 != 0);
    }
    out
}

/// The replay screen's transport (`0x4A4E80`, `0x4A4FB0`, `0x4A5200`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Transport {
    /// `+0x14`.
    pub pause: bool,
    /// `+0x18`.
    pub slow: bool,
    /// The controls hidden (`+0x74`).
    pub hidden: bool,
}

impl Transport {
    /// Play/Pause: toggles only while frames remain.
    pub fn play_pause(&mut self, remaining: i64) {
        if remaining > 0 {
            self.pause = !self.pause;
        }
    }

    /// Slow: toggles only while playing.
    pub fn slow(&mut self) {
        if !self.pause {
            self.slow = !self.slow;
        }
    }

    pub fn hide(&mut self) {
        self.hidden = !self.hidden;
    }
}

/// `0x4A4CA0`, Skip Back: the last mark strictly before a second before
/// `now`, else the first (seconds; marks in order). Clears slow.
pub fn skip_back(marks: &[f32], now: f32) -> Option<usize> {
    if marks.is_empty() {
        return None;
    }
    let limit = now - 1.0;
    marks.iter().rposition(|&mark| mark < limit).or(Some(0))
}

/// `0x4A4DD0`, Skip Forward: the first mark strictly after `now`; none, no
/// seek.
pub fn skip_forward(marks: &[f32], now: f32) -> Option<usize> {
    marks.iter().position(|&mark| mark > now)
}

/// `0x4C0C16`: a `LAP_SNAPSHOT` within 20 s of the recording's end is no
/// mark once a mark stands.
pub fn lap_mark_admitted(remaining_ticks: i32, marks_before: usize) -> bool {
    marks_before == 0 || f64::from(remaining_ticks) * f64::from(TICK) >= 20.0
}

/// The camera table (`0x802130`): the POV each index selects; index 0 leaves
/// the camera to the director (`replay_director`).
pub const CAMERA_POVS: [Option<u16>; 6] = [None, Some(2), Some(4), Some(1), Some(0), Some(5)];
/// The table's POV for the bumper view.
pub const POV_BUMPER: u16 = 2;

/// `0x5FAFD0`: the camera button on the replay's index (`+0x21C`): the next
/// of six; from index 0 on the bumper view, the hood (no second bumper).
/// The new index and the POV it selects.
pub fn next_camera(index: usize, current_pov: u16) -> (usize, Option<u16>) {
    let mut next = (index + 1) % CAMERA_POVS.len();
    if index == 0 && current_pov == POV_BUMPER {
        next = 2;
    }
    (next, CAMERA_POVS[next])
}

/// The screen's geometry (`0x4C0AA0`'s tick): the recording's start and
/// length in seconds, from its first and end ticks.
pub fn span(start_tick: i32, end_tick: i32) -> (f32, f32) {
    let start = f64::from(start_tick) * f64::from(TICK);
    let end = f64::from(end_tick) * f64::from(TICK);
    (start as f32, (end - start) as f32)
}

/// A tick's seconds as the x87 holds them: unrounded (`0x4C0AA0`'s tick).
pub fn tick_seconds(tick: i32) -> f64 {
    f64::from(tick) * f64::from(TICK)
}

/// Where `time` (seconds, unrounded) stands on the bar: its progress, the
/// cursor's left (centred
/// on the progress) and the fill's width.
pub fn bar(time: f64, begin: f32, duration: f32, width: f32, left: f32, marker: f32) -> [f32; 3] {
    let progress = ((time - f64::from(begin)) / f64::from(duration)) as f32;
    let x =
        (f64::from(progress) * f64::from(width) + f64::from(left) - f64::from(marker) * 0.5) as f32;
    let fill = (f64::from(progress) * f64::from(width)) as f32;
    [progress, x, fill]
}

/// The replay screen's package (`0x79056C`), `GLOBAL/GLOBALB.BUN`'s.
pub const PACKAGE: &str = "UI_ReplayControl.fng";
/// The marks' objects, `REPLAY_TIME_1` on (ours: the first's number).
pub const MARK_OBJECTS: usize = 10;
/// The screen's bottom band, two 1,070 by 239 `U2_Menu_Box`es under the
/// controls (its name unrecovered). `Init` chains it to `HIDE`; the code
/// runs `Show` on it when a seek starts with none pending, neither the
/// first nor the exit's (`0x4A4BF0`, `0x4A4C55`), and `Hide` when the seek
/// restores (`0x4C10B0`, `0x4C1185`) or the replay ends (`0x4A50E0`):
/// `replay_snapshots::Seek::band`. Play, pause and slow never touch it.
pub const BAND: u32 = 0xA972_3345;

/// What the screen shows a frame (`0x4C0AA0`'s tick, `0xC98356BA`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    pub transport: Transport,
    /// The seconds played and the recording's length.
    pub seconds: f32,
    pub length: f32,
    /// The marks, seconds from the start.
    pub marks: Vec<f32>,
    /// The lap shown and the race's laps (`0x5EEF60`: the racing car's lap
    /// plus one, at most the race's).
    pub lap: i32,
    pub laps: i32,
    /// The scripts' clock, ms.
    pub clock_ms: f32,
    /// The bottom band shown ([`BAND`]).
    pub band: bool,
    /// The pressed icons' blinks, on the scripts' clock.
    pub blinks: Blinks,
}

/// The transport's icons as `0x4A4E80` and `0x4A4FB0` leave them: paused,
/// Play lit and Pause hidden; slow, Pause shown and Slow lit; playing,
/// Pause and Slow shown and Play hidden (the seek's `0x537C60`).
pub fn icon_scripts(transport: &Transport) -> [(&'static str, &'static str); 3] {
    let (play, pause, slow) = if transport.pause {
        ("HIGHLIGHT", "HIDE", "SHOW")
    } else if transport.slow {
        ("HIDE", "SHOW", "HIGHLIGHT")
    } else {
        ("HIDE", "SHOW", "SHOW")
    };
    [
        ("REPLAY_PLAY", play),
        ("REPLAY_PAUSE", pause),
        ("REPLAY_SLOW", slow),
    ]
}

/// How long a press's blink runs, ms: `BLINK_TO_SHOW` white for 300 and
/// back to the icon's colour, `BLINK_TO_HIDE` white and larger for 300 and
/// out, both 600 in the package.
pub const BLINK_MS: f32 = 600.0;

/// The icons that blink as their buttons are pressed: the camera's
/// (`0x4A5090`) and the skips' (`0x4A4CA0`, `0x4A4DD0`) at every press; Play,
/// Pause and Slow only with the controls hidden (`0x4A4E80`, `0x4A4FB0`),
/// where they are up their scripts say the state ([`icon_scripts`]). With
/// the controls up each runs `BLINK_TO_SHOW`; hidden, `BLINK_TO_HIDE`, the
/// one thing then on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blinks([Option<(&'static str, f32)>; 6]);

impl Blinks {
    /// `icon`'s button pressed at `now` ms.
    pub fn press(&mut self, icon: &'static str, now: f32) {
        let at = self
            .0
            .iter()
            .position(|blink| blink.is_some_and(|(own, _)| own == icon))
            .or_else(|| self.0.iter().position(Option::is_none));
        if let Some(at) = at {
            self.0[at] = Some((icon, now));
        }
    }

    /// Play and Pause's button pressed (`0x4A4E80`), `transport` as it left
    /// it: with the controls hidden, the icon of what it now does.
    pub fn play_pause(&mut self, transport: &Transport, now: f32) {
        if transport.hidden {
            let icon = if transport.pause {
                "REPLAY_PAUSE"
            } else {
                "REPLAY_PLAY"
            };
            self.press(icon, now);
        }
    }

    /// Slow's button pressed (`0x4A4FB0`), with the controls hidden.
    pub fn slow(&mut self, transport: &Transport, now: f32) {
        if transport.hidden {
            self.press("REPLAY_SLOW", now);
        }
    }

    /// The controls shown or hidden (`0x4A5200`): their `SHOW` or `HIDE`
    /// takes every icon's script.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The icons still blinking at `now` ms, each with its script's time.
    pub fn running(&self, now: f32) -> impl Iterator<Item = (&'static str, f32)> + '_ {
        self.0
            .iter()
            .flatten()
            .map(move |&(icon, since)| (icon, now - since))
            .filter(|&(_, age)| (0.0..BLINK_MS).contains(&age))
    }
}

/// The controls' show (`0x89BD6A34`): the Event Handler's `SHOW` script
/// sends it to the package (its `HIDE`, `0x79639A7B`, the reverse), and it
/// runs `SHOW` on the bar, its fill, cursor and marks and the transport's
/// buttons and `FADEIN` on the menu, each of which `Init` chains to `HIDE`.
pub const SHOW_CONTROLS: u32 = 0x89BD_6A34;

/// The screen's changes: the controls shown, the icons, the bar's fill and
/// cursor, the marks, the lap and the time (`0x577240`, flags 4); the
/// bottom band while a seek shows it and the pressed icons' blinks, alone
/// when the controls are hidden (`+0x74`: the Event Handler's `HIDE` does
/// not reach the band).
pub fn screen_changes(package: &crate::feng::Package, screen: &Screen) -> crate::feng::Changes {
    use crate::feng::{feng_hash, float, Changes};
    let mut changes = Changes::default();
    if screen.band {
        changes.by_hash.entry(BAND).or_default().script = Some((feng_hash("SHOW"), 0.0));
    }
    if screen.transport.hidden {
        changes.only = Some(
            screen
                .blinks
                .running(screen.clock_ms)
                .map(|(icon, _)| feng_hash(icon))
                .chain(screen.band.then_some(BAND))
                .collect(),
        );
    }
    // The controls as the Event Handler's `SHOW` leaves them: run when a
    // seek ends with the controls up (`0x4C10B0`) and when they come back
    // (`0x4A5228`); the screen is drawn only with them up. (Its `HIDE` at
    // the screen's start, `0x4C0FE9`, until the first seek ends is not
    // kept: ours.)
    crate::feng::deliver_held(&mut changes, package, SHOW_CONTROLS);
    for (object, script) in icon_scripts(&screen.transport) {
        changes.object(object).script = Some((feng_hash(script), screen.clock_ms));
    }
    let blink = feng_hash(if screen.transport.hidden {
        "BLINK_TO_HIDE"
    } else {
        "BLINK_TO_SHOW"
    });
    for (icon, age) in screen.blinks.running(screen.clock_ms) {
        changes.object(icon).script = Some((blink, age));
    }
    let state = |name: &str| {
        package
            .named(name)
            .first()
            .map(|&index| package.objects[index].init_state())
            .filter(|state| state.len() >= 17)
    };
    if let Some(backing) = state("SCROLLBAR_BACKING") {
        let width = float(&backing, 14);
        let left = (f64::from(float(&backing, 7)) - f64::from(width) * 0.5) as f32;
        let y = float(&backing, 8);
        let marker = state("REPLAY_CURRENT").map_or(0.0, |current| float(&current, 14));
        let length = if screen.length > 0.0 {
            screen.length
        } else {
            1.0
        };
        // `0x495540` places an image by its top-left (`0x51D070`, then
        // `0x51D380`, the centre the left plus half the size): the cursor's
        // left and the fill's left end are tops-left, a feng position the
        // centre. Until 2026-11-08 they were handed over as centres, so the
        // fill grew both ways from the bar's left end and the cursor and
        // the marks stood half their width left (run 0237's screenshot).
        let [_, x, fill] = bar(f64::from(screen.seconds), 0.0, length, width, left, marker);
        changes.object("REPLAY_CURRENT").position = Some([x + marker * 0.5, y]);
        if let Some(bar_fill) = state("SCROLLBAR_FILL") {
            let change = changes.object("SCROLLBAR_FILL");
            change.position = Some([left + fill * 0.5, float(&bar_fill, 8)]);
            change.size = Some([fill, float(&bar_fill, 15)]);
        }
        for index in 0..MARK_OBJECTS {
            let name = format!("REPLAY_TIME_{}", index + 1);
            // Each mark by its own size (`0x4C0ECD`): its left half its
            // width before its progress, its top on the backing's line.
            let height = state(&name).map_or(0.0, |mark| float(&mark, 15));
            let change = changes.object(&name);
            match screen.marks.get(index) {
                Some(&mark) => {
                    let [progress, _, _] = bar(f64::from(mark), 0.0, length, width, left, marker);
                    change.position = Some([progress * width + left, y + height * 0.5]);
                    change.hidden = Some(false);
                }
                None => change.hidden = Some(true),
            }
        }
    }
    let lap = (screen.lap).min(screen.laps).max(1);
    changes.object("LAPNUMBER").text = Some(format!("{lap:2}"));
    changes.object("NUMBERLAPS").text = Some(format!("/{:2}", screen.laps.max(1)));
    let ticks = (f64::from(screen.seconds) * 4000.0 + 0.5) as i64;
    changes.object("CURRENTLAPTIME").text = Some(crate::race_hud::time_text(ticks, 4));
    changes
}

/// The controls the PC's mouse presses (`0x4D7BD0`'s `0x9803F6E2`, through
/// `0x4D7B30`): skip back (`0x4A4CA0`), slow (`0x4A4FB0`), skip forward
/// (`0x4A4DD0`), the camera (`0x4A5090`), exit (`0x4C1220`) and the word
/// HIDE (`0x4A5200`); Play and Pause, the package's own buttons on one
/// place, send Accept (`0x0C407210`, `0x4A4E80`).
pub const TOUCHED: [(u32, u32); 8] = {
    use crate::pad_bindings::{
        CTRL_CIRCLE, CTRL_CROSS, CTRL_LTRIGGER, CTRL_RTRIGGER, CTRL_SELECT, CTRL_SQUARE,
        CTRL_TRIANGLE,
    };
    [
        (0xAC6B_DBC6, CTRL_LTRIGGER),
        (0x8A0F_21A1, CTRL_CROSS),
        (0xCBED_A229, CTRL_CROSS),
        (0x8A10_C890, CTRL_TRIANGLE),
        (0xA6B6_DD4A, CTRL_RTRIGGER),
        (0x9C0A_E9AA, CTRL_SQUARE),
        (0x8A09_4D85, CTRL_CIRCLE),
        (0x8A0A_B225, CTRL_SELECT),
    ]
};

/// The replay screen for the front touch (`fe_touch`), each control its
/// button on the replay's pad ([`TOUCHED`]). With the controls hidden a
/// press anywhere shows them again, as the PC's does (`+0x74`, `0x4A5200`),
/// and does nothing else. Called before the screen is built.
pub fn lay_out_touch(package: &crate::feng::Package, transport: &Transport) {
    use crate::fe_touch::{hash_keys, push_rows, Rows, Tap};
    use crate::feng::touch_layout;
    if transport.hidden {
        push_rows(Rows::everywhere(Tap::Key(crate::pad_bindings::CTRL_SELECT)));
        return;
    }
    touch_layout::set(
        package,
        touch_layout::Rows::Keys {
            keys: hash_keys(package, &TOUCHED),
        },
    );
}

/// The port's driving controls as controller events (ours: the original's
/// ids are its controller table's): controller 0, these ids.
pub mod control {
    pub const STEER: u8 = 0;
    pub const THROTTLE: u8 = 1;
    pub const BRAKE: u8 = 2;
    pub const HANDBRAKE: u8 = 3;
    pub const NITROUS: u8 = 4;
    /// A gear change asked: 1 up, 2 down (a key's press, not a state).
    pub const SHIFT: u8 = 5;
    /// A reset asked, [`super::reset`]'s (a key's press, not a state).
    pub const RESET: u8 = 6;
    /// Look Back held (the original's event `0x7E`): the racer's camera
    /// shows only in the replay (`racer_look_back`).
    pub const LOOK_BACK: u8 = 7;
    /// The hydraulics' Bounce and Pressure held (`0xA5`, `0xAA`), and the
    /// stick's forward byte while either is; its sideways one is
    /// [`STEER`]'s. A recording made without them plays with none held.
    pub const HYDRAULIC_BOUNCE: u8 = 8;
    pub const HYDRAULIC_PRESSURE: u8 = 9;
    pub const LEAN: u8 = 10;
}

/// The reset's values on [`control::RESET`] (item 195, ours): the
/// original's replay plays its controllers' events back through the game's
/// own handlers, the reset button's among them, so a reset the race took is
/// taken again where it was. Until 2026-10-31 the port recorded none, and a
/// replay drove on past each reset (run 0220: a reset in the Jump Camera's
/// slow motion, the replay 24 to 66 m off the race's car from there).
pub mod reset {
    /// The short press: the original's reset (N38, `car_reset`).
    pub const PRESS: u8 = 1;
    /// The long press: back to the start (ours).
    pub const HOLD: u8 = 2;
}

/// The driving controls a frame: the steering stick's byte and the held
/// buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Controls {
    pub steer: u8,
    pub throttle: bool,
    pub brake: bool,
    pub handbrake: bool,
    pub nitrous: bool,
    pub look_back: bool,
    /// The hydraulics' Bounce and Pressure (`car_hydraulics`), and the
    /// stick's forward byte while either is held.
    pub hydraulics: [bool; 2],
    pub lean: u8,
    /// 0, 1 up or 2 down, this frame only.
    pub shift: u8,
    /// 0, or a reset asked this frame only ([`reset`]).
    pub reset: u8,
}

impl Default for Controls {
    /// The stick centred (`0x80`), nothing held.
    fn default() -> Controls {
        Controls {
            steer: 0x80,
            throttle: false,
            brake: false,
            handbrake: false,
            nitrous: false,
            look_back: false,
            hydraulics: [false; 2],
            lean: 0x80,
            shift: 0,
            reset: 0,
        }
    }
}

impl Controls {
    /// The events from `before` to `self`: each control that changed, and a
    /// shift each frame it is asked.
    pub fn events(&self, before: &Controls) -> Vec<u32> {
        let mut words = Vec::new();
        let mut put = |id: u8, now: u8, then: u8| {
            if now != then {
                words.push(event_word(0, id, now));
            }
        };
        put(control::STEER, self.steer, before.steer);
        put(
            control::THROTTLE,
            u8::from(self.throttle),
            u8::from(before.throttle),
        );
        put(control::BRAKE, u8::from(self.brake), u8::from(before.brake));
        put(
            control::HANDBRAKE,
            u8::from(self.handbrake),
            u8::from(before.handbrake),
        );
        put(
            control::NITROUS,
            u8::from(self.nitrous),
            u8::from(before.nitrous),
        );
        put(
            control::LOOK_BACK,
            u8::from(self.look_back),
            u8::from(before.look_back),
        );
        for (k, id) in [control::HYDRAULIC_BOUNCE, control::HYDRAULIC_PRESSURE]
            .into_iter()
            .enumerate()
        {
            put(
                id,
                u8::from(self.hydraulics[k]),
                u8::from(before.hydraulics[k]),
            );
        }
        put(control::LEAN, self.lean, before.lean);
        if self.shift != 0 {
            words.push(event_word(0, control::SHIFT, self.shift));
        }
        if self.reset != 0 {
            words.push(event_word(0, control::RESET, self.reset));
        }
        words
    }

    /// The controls after a frame's events (`0x579390`'s dispatch, the value
    /// by value: only its low byte).
    pub fn apply(&mut self, words: &[u32]) {
        self.shift = 0;
        self.reset = 0;
        for &word in words {
            let (controller, id, value) = event_parts(word);
            if controller != 0 {
                continue;
            }
            match id {
                control::STEER => self.steer = value,
                control::THROTTLE => self.throttle = value != 0,
                control::BRAKE => self.brake = value != 0,
                control::HANDBRAKE => self.handbrake = value != 0,
                control::NITROUS => self.nitrous = value != 0,
                control::LOOK_BACK => self.look_back = value != 0,
                control::HYDRAULIC_BOUNCE => self.hydraulics[0] = value != 0,
                control::HYDRAULIC_PRESSURE => self.hydraulics[1] = value != 0,
                control::LEAN => self.lean = value,
                control::SHIFT => self.shift = value,
                control::RESET => self.reset = value,
                _ => {}
            }
        }
    }
}

/// `0x57D000`'s spacing: the recording checks the world every 100 frames.
pub const CHECK_SPACING: u32 = 100;

/// A race's recording: the stream, its frames and ticks, and its marks.
#[derive(Clone, Debug)]
pub struct Recording {
    pub stream: Stream,
    /// `+0x78`, `+0x7C`: the first frame and one past the last.
    pub first: u32,
    pub end: u32,
    /// `+0x84`, `+0x88`: the first and last 1/4000 s ticks.
    pub first_tick: i32,
    pub end_tick: i32,
    /// `+0x80`: the stream filled and the recording stopped.
    pub full: bool,
    /// The last frame's controls, the events' base.
    pub last: Controls,
    /// The simulated seconds, for the 60 Hz clock (`0x7FB720`).
    clock_seconds: f64,
    /// Every [`CHECK_SPACING`]th frame's player car, x, y and heading, as
    /// the race had it (ours: `0x57D000` checksums the state; the port
    /// keeps the car to say how far a replay strays).
    pub checks: Vec<[f32; 3]>,
    /// The racers at the same checks, x and y, `None` for one with no mover
    /// (ours, item 175's drift: a replay's racers compared as its car is).
    pub racer_checks: Vec<Vec<Option<[f32; 2]>>>,
}

impl Recording {
    pub fn new(bytes: usize) -> Recording {
        Recording {
            stream: Stream::new(bytes),
            first: 0,
            end: 0,
            first_tick: 0,
            end_tick: 0,
            full: false,
            last: Controls::default(),
            clock_seconds: 0.0,
            checks: Vec::new(),
            racer_checks: Vec::new(),
        }
    }

    /// The 60 Hz clock (`0x7FB720`) at the frame next recorded: the
    /// recorded seconds' sixtieths (ours: the original keeps a residual).
    pub fn clock(&self) -> i32 {
        (self.clock_seconds * 60.0) as i32
    }

    /// One frame recorded (`0x581050`'s record, `0x5809C0`, `0x5EA360`,
    /// `0x578E10`): the controls' events and the duration; the end moves
    /// on. False once full (the recording stops). The frame's snapshots
    /// (`0x5806B0`, `0x57D060`) are `replay_snapshots`', taken before.
    pub fn record(&mut self, controls: &Controls, duration: u8) -> bool {
        if self.full {
            return false;
        }
        let frame = self.end;
        let tick = self.end_tick;
        let words = controls.events(&self.last);
        let ok = write_events(&mut self.stream, &words)
            && self.stream.write(u32::from(duration), 8, DURATION);
        if !ok {
            self.full = true;
            return false;
        }
        self.last = *controls;
        self.end = frame + 1;
        let seconds = duration_seconds(duration);
        self.end_tick = tick + (f64::from(seconds) * 4000.0 + 0.5) as i32;
        self.clock_seconds += f64::from(seconds);
        true
    }

    /// The recording's seconds (`+0x88` less `+0x84`).
    pub fn length(&self) -> f32 {
        (tick_seconds(self.end_tick) - tick_seconds(self.first_tick)) as f32
    }

    /// The check frame `frame` (from the first) holds, if it is one.
    pub fn check(&self, frame: u32) -> Option<[f32; 3]> {
        if frame % CHECK_SPACING != 0 {
            return None;
        }
        self.checks.get((frame / CHECK_SPACING) as usize).copied()
    }

    /// The racers' check frame `frame` (from the first) holds, if it is one.
    pub fn racer_check(&self, frame: u32) -> Option<&[Option<[f32; 2]>]> {
        if frame % CHECK_SPACING != 0 {
            return None;
        }
        self.racer_checks
            .get((frame / CHECK_SPACING) as usize)
            .map(Vec::as_slice)
    }

    /// The worst racer's distance from where the race had it at check
    /// `frame`, against `now` (each racer's x and y), with its index; `None`
    /// when the frame is no check or no racer is in both.
    pub fn racer_drift(&self, frame: u32, now: &[Option<[f32; 2]>]) -> Option<(usize, f32)> {
        let then = self.racer_check(frame)?;
        then.iter()
            .zip(now)
            .enumerate()
            .filter_map(|(i, (then, now))| {
                let ([x0, y0], [x1, y1]) = ((*then)?, (*now)?);
                Some((i, (x1 - x0).hypot(y1 - y0)))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The recorded frames.
    pub fn frames(&self) -> u32 {
        self.end - self.first
    }

    /// A tick's seconds from the recording's start (`0x4C0C16`'s rows:
    /// `snapshot+0x28` less `+0x84`, in the x87's precision).
    pub fn seconds_at(&self, tick: i32) -> f32 {
        ((f64::from(tick) - f64::from(self.first_tick)) * f64::from(TICK)) as f32
    }
}

/// Playing a recording back.
#[derive(Clone, Debug, Default)]
pub struct Playback {
    /// The frame next played.
    pub frame: u32,
    pub transport: Transport,
    /// The controls the frames' events have built.
    pub controls: Controls,
    /// Real frames counted, for slow's one in four (`0x86514C`).
    pub real_frames: u32,
    /// The pacing's carried seconds (`World+0x104`).
    pub accumulator: f32,
    /// The camera index (`+0x21C`).
    pub camera: usize,
    /// The simulated seconds since the start, for the screen.
    pub seconds: f32,
    /// The pressed icons' blinks.
    pub blinks: Blinks,
}

/// What one real frame of playback does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The simulation held (paused, slow, waiting).
    Hold,
    /// A frame simulated on these controls for this many seconds.
    Play { controls: Controls, seconds: f32 },
}

impl Playback {
    /// From the recording's start (its first checkpoint): the stream's
    /// reader rewound.
    pub fn start(recording: &mut Recording) -> Playback {
        recording.stream.rewind();
        Playback {
            frame: recording.first,
            ..Playback::default()
        }
    }

    /// From a snapshot (`0x57C1D0`): its frame, the reader where its
    /// `0x57A780` record left it, the controls its frame began with (the
    /// joysticks' state it holds) and its seconds from the start; the
    /// transport, the camera and the real frames' count kept.
    pub fn at(
        &self,
        recording: &mut Recording,
        frame: u32,
        tick: i32,
        reader: &ReadState,
        controls: Controls,
    ) -> Playback {
        recording.stream.restore(reader);
        Playback {
            frame,
            controls,
            accumulator: 0.0,
            seconds: recording.seconds_at(tick),
            ..self.clone()
        }
    }

    /// One real frame (`0x5811C0`, `0x581050`, `0x578E10`): a played frame
    /// reads its events and duration; after the last frame the replay
    /// pauses (`0x7C8D5450`, the play end).
    pub fn step(&mut self, recording: &mut Recording) -> Step {
        let admission = admit(
            self.frame,
            recording.first,
            recording.end,
            self.transport.pause,
            self.transport.slow,
            true,
            self.real_frames,
        );
        self.real_frames = self.real_frames.wrapping_add(1);
        if !admission.play || admission.skip {
            return Step::Hold;
        }
        let words = read_events(&mut recording.stream);
        self.controls.apply(&words);
        let seconds = duration_seconds(recording.stream.read(8, DURATION) as u8);
        if self.frame + 1 == recording.end {
            self.transport.pause = true;
        }
        self.frame += 1;
        self.seconds += seconds;
        Step::Play {
            controls: self.controls,
            seconds,
        }
    }

    /// Frames left to play (`+0x7C` less the frame).
    pub fn remaining(&self, recording: &Recording) -> i64 {
        i64::from(recording.end) - i64::from(self.frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// `n50_buffer_spec.json`'s bit packing family, on 32 bytes of 0x5A.
    #[test]
    fn bit_packing_matches_the_vectors() {
        let cases: [(u32, u32, u32, &str); 5] = [
            (
                0,
                1,
                1,
                "5b5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a",
            ),
            (
                7,
                19,
                344_865,
                "da90a15a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a",
            ),
            (
                17,
                32,
                2_414_726_057,
                "5a5a5297db1f5b5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a",
            ),
            (
                64,
                0,
                0,
                "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a",
            ),
            (
                85,
                8,
                165,
                "5a5a5a5a5a5a5a5a5a5aba545a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a",
            ),
        ];
        for (pos, n, value, expected) in cases {
            let mut bytes = [0x5Au8; 32];
            put_bits(&mut bytes, pos, value, n);
            assert_eq!(hex(&bytes), expected);
            assert_eq!(get_bits(&bytes, pos, n), value);
        }
    }

    /// The RLE stream family: the cursor after the writes, the packed bytes
    /// past the header, every value read back and then the exhaustion.
    #[test]
    fn streams_match_the_vectors() {
        let runs: Vec<(Vec<(usize, u32, u32)>, u32, &str)> = vec![
            (
                vec![(0, 8, 0), (0, 8, 0), (0, 8, 7), (0, 8, 7)],
                1864,
                "1000000107",
            ),
            (
                vec![
                    (0, 8, 2),
                    (1, 19, 144_470),
                    (0, 8, 2),
                    (1, 19, 144_470),
                    (0, 4, 2),
                ],
                1887,
                "1020106145230010",
            ),
            (
                vec![(4, 32, 0x8000_0000), (3, 8, 255), (4, 32, 0xFFFF_FFFF)],
                1932,
                "04000000003800ff04f0ffffff0f",
            ),
        ];
        for (writes, cursor, packed) in runs {
            let mut stream = Stream::new(STREAM_BYTES);
            for &(channel, width, value) in &writes {
                assert!(stream.write(value, width, channel));
            }
            assert_eq!(stream.write_bit, cursor);
            assert_eq!(
                hex(&stream.bytes[HEADER_BYTES..cursor.div_ceil(8) as usize]),
                packed
            );
            for &(channel, width, value) in &writes {
                assert_eq!(stream.read(width, channel), value);
            }
            assert!(!stream.exhausted);
            let &(channel, width, _) = writes.last().unwrap();
            stream.read(width, channel);
            assert!(stream.exhausted);
        }
        // 258 of one value: two runs, the first counter spent at 255.
        let mut stream = Stream::new(STREAM_BYTES);
        for _ in 0..258 {
            assert!(stream.write(9, 8, 0));
        }
        for _ in 0..258 {
            assert_eq!(stream.read(8, 0), 9);
        }
        assert!(!stream.exhausted);
    }

    /// The capacity family: 512 bytes refuse at 4096 - 0x44 bits.
    #[test]
    fn the_stream_stops_at_its_guard() {
        for (cursor, written, after) in
            [(4027, true, 4047), (4028, false, 4028), (4029, false, 4029)]
        {
            let mut stream = Stream::new(0x200);
            stream.write_bit = cursor;
            assert_eq!(stream.write(7, 8, 0), written);
            assert_eq!(stream.write_bit, after);
            assert_eq!(stream.writes, u32::from(written));
        }
    }

    /// A checkpoint's reader state continues a run extended after it.
    #[test]
    fn a_checkpoint_reads_on_from_its_place() {
        let mut stream = Stream::new(STREAM_BYTES);
        stream.write(5, 8, 0);
        stream.write(5, 8, 0);
        assert_eq!(stream.read(8, 0), 5);
        let state = stream.read_state();
        stream.write(5, 8, 0);
        assert_eq!(stream.read(8, 0), 5);
        assert_eq!(stream.read(8, 0), 5);
        stream.restore(&state);
        assert_eq!(stream.read(8, 0), 5);
        assert_eq!(stream.read(8, 0), 5);
        assert!(!stream.exhausted);
    }

    /// `n50_snapshot_io_spec.json`'s three `0x57A780` vectors: the writes
    /// before a snapshot, its record of the writer, the writes after it,
    /// and a reader restored to it reading those back (a run the writer
    /// extended after the snapshot included), then running dry.
    #[test]
    fn a_snapshot_reads_on_from_the_writers_place() {
        let vectors: [(&[(usize, u32, u32)], &[(usize, u32, u32)], u32, u32); 3] = [
            (
                &[(0, 8, 0)],
                &[(0, 8, 0), (1, 8, 30), (0, 19, 74_565)],
                1844,
                1,
            ),
            (
                &[(1, 8, 30), (0, 8, 1), (0, 19, 21_777)],
                &[(1, 8, 30), (0, 8, 0), (2, 8, 99), (4, 16, 5667)],
                1891,
                3,
            ),
            (
                &[(2, 8, 1), (4, 16, 2000)],
                &[(2, 8, 2), (4, 16, 2000), (1, 8, 60)],
                1864,
                2,
            ),
        ];
        for (prefix, suffix, bit, writes) in vectors {
            let mut stream = Stream::new(STREAM_BYTES);
            for &(channel, width, value) in prefix {
                assert!(stream.write(value, width, channel));
            }
            let state = stream.checkpoint();
            assert_eq!((state.read_bit, state.reads), (bit, writes));
            for &(channel, width, value) in suffix {
                assert!(stream.write(value, width, channel));
            }
            stream.restore(&state);
            for &(channel, width, value) in suffix {
                assert_eq!(stream.read(width, channel), value);
            }
            assert!(!stream.exhausted);
            stream.read(8, 0);
            assert!(stream.exhausted);
        }
    }

    /// The schedules' `due` agrees with their step, frame by frame.
    #[test]
    fn due_says_what_the_step_takes() {
        let mut laps = LapSchedule::default();
        let mut instants = InstantSchedule::default();
        for ticks in (0..2_000_000).step_by(1333) {
            let clock = ticks * 60 / 4000;
            let due = laps.due(ticks);
            assert_eq!(laps.step(ticks, 0, ticks, &mut || true), due, "{ticks}");
            let due = instants.due(clock);
            assert_eq!(instants.step(clock, 0, &mut || true), due, "{clock}");
        }
    }

    /// `n50_cadence_spec.json`'s lap cadence: one run of calls, 10 frames a
    /// tick's hundredth as the vectors number them.
    #[test]
    fn lap_checkpoints_follow_the_cadence() {
        let calls: [(i32, &[u32], f32); 21] = [
            (0, &[0], 15.0),
            (1, &[0], 15.0),
            (59_999, &[0], 15.0),
            (60_000, &[0, 6000], 15.0),
            (60_001, &[0, 6000], 15.0),
            (119_999, &[0, 6000], 15.0),
            (120_000, &[0, 6000, 12000], 15.0),
            (179_999, &[0, 6000, 12000], 15.0),
            (180_000, &[0, 6000, 12000, 18000], 15.0),
            (239_999, &[0, 6000, 12000, 18000], 15.0),
            (240_000, &[0, 6000, 12000, 18000, 24000], 15.0),
            (299_999, &[0, 6000, 12000, 18000, 24000], 15.0),
            (300_000, &[0, 12000, 24000], 30.0),
            (359_999, &[0, 12000, 24000], 30.0),
            (360_000, &[0, 12000, 24000, 36000], 30.0),
            (480_000, &[0, 12000, 24000, 36000, 48000], 30.0),
            (600_000, &[0, 24000, 48000], 60.0),
            (720_000, &[0, 24000, 48000, 72000], 60.0),
            (960_000, &[0, 24000, 48000, 72000, 96000], 60.0),
            (1_200_000, &[0, 48000, 96000], 120.0),
            (1_920_000, &[0, 48000, 96000, 192_000], 120.0),
        ];
        let mut laps = LapSchedule::default();
        for (ticks, frames, spacing) in calls {
            laps.step(ticks, (ticks / 10) as u32, ticks, &mut || true);
            let taken: Vec<u32> = laps.taken.iter().map(|&(frame, _)| frame).collect();
            assert_eq!(taken, frames, "at {ticks}");
            assert_eq!(laps.spacing, spacing);
            assert_eq!(laps.count, frames.len() as i32);
        }
        // A failed capture counts nothing.
        let mut laps = LapSchedule::default();
        assert!(!laps.step(0, 0, 0, &mut || false));
        assert_eq!(laps.count, 0);
    }

    /// The instant cadence: two slots, 300 clock ticks apart.
    #[test]
    fn instant_checkpoints_rotate_two_slots() {
        let calls: [(i32, i32, &[u32]); 8] = [
            (0, 300, &[0]),
            (1, 300, &[0]),
            (299, 300, &[0]),
            (300, 600, &[0, 30]),
            (301, 600, &[0, 30]),
            (599, 600, &[0, 30]),
            (600, 900, &[30, 60]),
            (900, 1200, &[60, 90]),
        ];
        let mut instants = InstantSchedule::default();
        for (clock, next, frames) in calls {
            instants.step(clock, (clock / 10) as u32, &mut || true);
            assert_eq!(instants.next, next);
            assert_eq!(instants.taken, frames);
        }
    }

    /// `n50_playback_spec.json`'s frame admission (first 100, end 200).
    #[test]
    fn frames_are_admitted_as_the_original() {
        let a = |frame, pause, slow, full, real| admit(frame, 100, 200, pause, slow, full, real);
        let f = |play, record, skip| Admission { play, record, skip };
        assert_eq!(a(99, false, false, false, 0), f(false, false, false));
        assert_eq!(a(100, false, false, false, 1), f(true, false, false));
        assert_eq!(a(100, true, false, false, 0), f(true, false, true));
        assert_eq!(a(100, false, true, false, 1), f(true, false, true));
        assert_eq!(a(150, false, true, false, 0), f(true, false, false));
        assert_eq!(a(150, false, true, false, 4), f(true, false, false));
        assert_eq!(a(199, false, true, false, 1), f(true, false, true));
        assert_eq!(a(200, false, false, false, 0), f(false, true, false));
        assert_eq!(a(200, true, false, false, 1), f(true, false, true));
        assert_eq!(a(200, false, true, false, 0), f(false, true, false));
        assert_eq!(a(200, false, false, true, 1), f(false, false, false));
        assert_eq!(a(201, true, false, false, 0), f(false, false, false));
    }

    /// The recorded duration: 30/1800 s at the world's half scale is
    /// `0x3C088889`.
    #[test]
    fn a_duration_byte_is_eighteen_hundredths() {
        assert_eq!((duration_seconds(30) * 0.5).to_bits(), 0x3C08_8889);
        assert_eq!(duration_byte(1.0 / 120.0), 15);
        assert_eq!(duration_byte(0.05), 90);
        assert_eq!(duration_byte(1.0), 255);
        assert_eq!(pace(0.02, 0.0, 0.0), 0.02);
        assert_eq!(pace(0.01, 0.1, 0.01), 0.0);
        assert_eq!(pace(0.05, 0.0, 0.0), PACE_CLAMP);
    }

    /// `n50_ui_spec.json`'s skip marks on marks 0, 15 and 30 s.
    #[test]
    fn skips_pick_the_marks_as_the_original() {
        let marks = [0.0, 15.0, 30.0];
        for (now, back, forward) in [
            (0.0, Some(0), Some(1)),
            (1.0, Some(0), Some(1)),
            (15.0, Some(0), Some(2)),
            (16.0, Some(0), Some(2)),
            (30.0, Some(1), None),
            (31.0, Some(1), None),
            (50.0, Some(2), None),
        ] {
            assert_eq!(skip_back(&marks, now), back, "back at {now}");
            assert_eq!(skip_forward(&marks, now), forward, "forward at {now}");
        }
        for (remaining, before, admitted) in [
            (79_999, 0, true),
            (79_999, 1, false),
            (80_000, 1, true),
            (80_001, 2, true),
        ] {
            assert_eq!(lap_mark_admitted(remaining, before), admitted);
        }
    }

    /// The transport: play/pause only with frames left, slow only playing.
    #[test]
    fn the_transport_toggles_as_the_original() {
        let t = |pause, slow, hidden| Transport {
            pause,
            slow,
            hidden,
        };
        let mut x = t(false, false, false);
        x.play_pause(10);
        assert_eq!(x, t(true, false, false));
        let mut x = t(true, false, true);
        x.play_pause(10);
        assert_eq!(x, t(false, false, true));
        let mut x = t(false, true, false);
        x.play_pause(0);
        assert_eq!(x, t(false, true, false));
        let mut x = t(false, true, true);
        x.play_pause(10);
        assert_eq!(x, t(true, true, true));
        let mut x = t(false, false, false);
        x.slow();
        assert_eq!(x, t(false, true, false));
        let mut x = t(true, false, true);
        x.slow();
        assert_eq!(x, t(true, false, true));
        let mut x = t(false, true, false);
        x.slow();
        assert_eq!(x, t(false, false, false));
    }

    /// The original's package (`n50_ui_assets_spec.json`: 71 objects in
    /// GLOBALB): the bar, its cursor and marks and the transport's icons
    /// are there, and the screen's changes place the cursor on the bar.
    #[test]
    fn the_replay_package_reads() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            eprintln!("no game data; skipped");
            return;
        };
        let package = crate::feng::packages(&globalb)
            .into_iter()
            .find(|(each, _)| each.eq_ignore_ascii_case(PACKAGE))
            .map(|(_, body)| crate::feng::Package::parse(&body))
            .expect("UI_ReplayControl.fng in GLOBALB");
        assert_eq!(package.objects.len(), 71);
        for name in [
            "SCROLLBAR_BACKING",
            "SCROLLBAR_FILL",
            "REPLAY_CURRENT",
            "REPLAY_PLAY",
            "REPLAY_PAUSE",
            "REPLAY_SLOW",
            "LAPNUMBER",
            "NUMBERLAPS",
            "CURRENTLAPTIME",
            "REPLAY_TIME_1",
            "REPLAY_TIME_10",
        ] {
            assert_eq!(package.named(name).len(), 1, "{name}");
        }
        let screen = Screen {
            seconds: 30.0,
            length: 60.0,
            marks: vec![0.0, 15.0],
            lap: 1,
            laps: 2,
            ..Screen::default()
        };
        let changes = screen_changes(&package, &screen);
        let backing = package.objects[package.named("SCROLLBAR_BACKING")[0]].init_state();
        let middle = crate::feng::float(&backing, 7);
        let width = crate::feng::float(&backing, 14);
        // Halfway: the cursor centred on the bar's middle, the fill from the
        // bar's left end to it (centred a quarter in), a mark at 0 centred
        // on the left end.
        let cursor = changes.by_hash[&crate::feng::feng_hash("REPLAY_CURRENT")]
            .position
            .expect("the cursor placed");
        assert!((cursor[0] - middle).abs() < 0.01, "{cursor:?} {middle}");
        let fill = changes.by_hash[&crate::feng::feng_hash("SCROLLBAR_FILL")]
            .position
            .expect("the fill placed");
        assert!(
            (fill[0] - (middle - width * 0.25)).abs() < 0.01,
            "{fill:?} {middle} {width}"
        );
        let first = changes.by_hash[&crate::feng::feng_hash("REPLAY_TIME_1")]
            .position
            .expect("the first mark placed");
        assert!(
            (first[0] - (middle - width * 0.5)).abs() < 0.01,
            "{first:?}"
        );
        let hidden = |name: &str| changes.by_hash[&crate::feng::feng_hash(name)].hidden;
        assert_eq!(hidden("REPLAY_TIME_2"), Some(false));
        assert_eq!(hidden("REPLAY_TIME_3"), Some(true));
        assert_eq!(
            changes.by_hash[&crate::feng::feng_hash("NUMBERLAPS")]
                .text
                .as_deref(),
            Some("/ 2")
        );
    }

    /// The checks fall on every hundredth frame.
    #[test]
    fn the_checks_are_a_hundred_frames_apart() {
        let mut recording = Recording::new(STREAM_BYTES);
        recording.checks = vec![[0.0, 0.0, 0.0], [1.0, 2.0, 0.5]];
        assert_eq!(recording.check(0), Some([0.0, 0.0, 0.0]));
        assert_eq!(recording.check(100), Some([1.0, 2.0, 0.5]));
        assert_eq!(recording.check(150), None);
        assert_eq!(recording.check(200), None);
    }

    /// The racers' checks: the worst racer's distance at a check, racers
    /// without a mover then or now left out, nothing between checks.
    #[test]
    fn the_worst_racer_is_named() {
        let mut recording = Recording::new(STREAM_BYTES);
        recording.racer_checks = vec![
            vec![Some([0.0, 0.0]), Some([10.0, 0.0]), None],
            vec![Some([1.0, 1.0]), None, Some([5.0, 5.0])],
        ];
        let now = [Some([0.0, 0.5]), Some([13.0, 4.0]), Some([0.0, 0.0])];
        assert_eq!(recording.racer_drift(0, &now), Some((1, 5.0)));
        assert_eq!(recording.racer_drift(50, &now), None);
        let (i, off) = recording.racer_drift(100, &now).unwrap();
        assert_eq!(i, 2);
        assert!((off - 50f32.sqrt()).abs() < 1e-5);
        assert_eq!(recording.racer_drift(100, &[None, None, None]), None);
    }

    /// The icons as the transport's services leave them.
    #[test]
    fn the_icons_follow_the_transport() {
        let t = |pause, slow| Transport {
            pause,
            slow,
            hidden: false,
        };
        assert_eq!(
            icon_scripts(&t(true, false))[0],
            ("REPLAY_PLAY", "HIGHLIGHT")
        );
        assert_eq!(icon_scripts(&t(true, false))[1], ("REPLAY_PAUSE", "HIDE"));
        assert_eq!(
            icon_scripts(&t(false, true))[2],
            ("REPLAY_SLOW", "HIGHLIGHT")
        );
        assert_eq!(icon_scripts(&t(false, false))[0], ("REPLAY_PLAY", "HIDE"));
    }

    /// A pressed icon turns white and comes back in 0.6 s with the controls
    /// up; hidden, it alone shows, white, and fades.
    #[test]
    fn a_pressed_icon_blinks() {
        use crate::feng::quads;
        use crate::feng::rest_check::{fonts_and_strings, package};
        let (Some((fonts, strings)), Some(package)) =
            (fonts_and_strings(), package("GLOBAL/GLOBALB.BUN", PACKAGE))
        else {
            return;
        };
        for icon in ["REPLAY_MOVE_CAMERA", "SKIP_BACK", "SKIP_FORWARD"] {
            let at = package.named(icon)[0];
            let colours = |hidden: bool, now: f32| {
                let mut screen = Screen {
                    transport: Transport {
                        hidden,
                        ..Transport::default()
                    },
                    length: 60.0,
                    clock_ms: now,
                    ..Screen::default()
                };
                screen.blinks.press(icon, 1000.0);
                let changes = screen_changes(&package, &screen);
                let drawn = quads(&package, &changes, &fonts, &strings);
                let seen = drawn.iter().filter(|quad| quad.colours[0][3] > 0);
                let own = seen.clone().find(|quad| quad.object == at);
                (own.map(|quad| quad.colours[0]), seen.count())
            };
            let (rest, _) = colours(false, 5000.0);
            let rest = rest.expect("the icon shown");
            let (lit, _) = colours(false, 1100.0);
            let lit = lit.expect("the icon lit");
            assert!(lit[0] > rest[0] && lit[2] > rest[2], "{lit:?} {rest:?}");
            assert_eq!(colours(true, 1100.0).1, 1, "{icon} alone");
            let fading = colours(true, 1500.0).0.expect("fading");
            assert!(fading[3] < lit[3], "{fading:?}");
            assert_eq!(colours(true, 1700.0).1, 0, "{icon} gone");
        }
    }

    /// Play and Pause blink only while the controls are hidden, the
    /// controls' own `HIDE` ends a blink, and a second press starts it over.
    #[test]
    fn the_blinks_follow_the_presses() {
        let mut blinks = Blinks::default();
        let mut transport = Transport::default();
        transport.play_pause(1);
        blinks.play_pause(&transport, 0.0);
        assert_eq!(blinks.running(1.0).count(), 0);
        transport.hide();
        blinks.play_pause(&transport, 0.0);
        assert_eq!(blinks.running(1.0).next(), Some(("REPLAY_PAUSE", 1.0)));
        blinks.press("REPLAY_PAUSE", 500.0);
        assert_eq!(blinks.running(700.0).next(), Some(("REPLAY_PAUSE", 200.0)));
        assert_eq!(blinks.running(1100.0).count(), 0);
        blinks.press("SKIP_BACK", 1200.0);
        blinks.clear();
        assert_eq!(blinks.running(1201.0).count(), 0);
    }

    /// The camera cycle's eighteen vectors.
    #[test]
    fn the_camera_cycles_as_the_original() {
        for current in [0u16, 2, 5] {
            for (index, next, pov) in [
                (0, 1, Some(2)),
                (1, 2, Some(4)),
                (2, 3, Some(1)),
                (3, 4, Some(0)),
                (4, 5, Some(5)),
                (5, 0, None),
            ] {
                let expected = if index == 0 && current == POV_BUMPER {
                    (2, Some(4))
                } else {
                    (next, pov)
                };
                assert_eq!(next_camera(index, current), expected);
            }
        }
    }

    /// The bar's geometry vectors (start 0 and 4000 ticks).
    #[test]
    fn the_bar_matches_the_vectors() {
        let (begin, duration) = span(0, 120_000);
        assert_eq!(duration.to_bits(), 0x41F0_0001);
        let [progress, x, fill] = bar(tick_seconds(60_000), begin, duration, 200.0, -100.0, 8.0);
        assert_eq!(progress.to_bits(), 0x3F00_0000);
        assert_eq!(x.to_bits(), 0xC080_0000);
        assert_eq!(fill.to_bits(), 0x42C8_0000);
        let (begin, duration) = span(4000, 244_000);
        assert_eq!(begin.to_bits(), 0x3F80_0000);
        assert_eq!(duration.to_bits(), 0x4270_0001);
        let [progress, x, _] = bar(tick_seconds(244_000), begin, duration, 200.0, -100.0, 8.0);
        assert_eq!(progress.to_bits(), 0x3F80_0000);
        assert_eq!(x.to_bits(), 0x42C0_0000);
    }

    /// A recording played back gives its controls and durations again, and
    /// the replay pauses on its last frame.
    #[test]
    fn a_recording_plays_the_hydraulics_back() {
        use crate::car_hydraulics::{Controls as Hydraulics, Lift};
        let mut recording = Recording::new(STREAM_BYTES);
        let drive = |car: &mut (Hydraulics, Lift), controls: &Controls| {
            let stick =
                [controls.steer, controls.lean].map(|byte| (f32::from(byte) - 128.0) / 128.0);
            car.0.fit(3, &mut car.1);
            car.0
                .press(controls.hydraulics, Some([stick[0], -stick[1]]), 1.0 / 60.0);
            car.0.frame(2.0, car.1.status);
            car.1.step(1.0 / 60.0, car.0.bounce, car.0.pressure);
            (car.0.clone(), car.1)
        };
        let mut raced = (Hydraulics::default(), Lift::default());
        let mut frames = Vec::new();
        for frame in 0..600u32 {
            let held = [frame % 150 > 100, frame % 90 > 50 && frame % 150 < 95];
            let controls = Controls {
                steer: (frame * 7 % 256) as u8,
                hydraulics: held,
                lean: if held.contains(&true) {
                    (frame / 40 * 90 % 256) as u8
                } else {
                    0x80
                },
                ..Controls::default()
            };
            assert!(recording.record(&controls, 30));
            frames.push(drive(&mut raced, &controls));
        }
        assert!(frames.iter().any(|(_, lift)| lift.extension[0] > 0.1));
        assert!(frames.iter().any(|(controls, _)| controls.mode == 2));
        let mut playback = Playback::start(&mut recording);
        let mut replayed = (Hydraulics::default(), Lift::default());
        for (frame, raced) in frames.iter().enumerate() {
            let Step::Play { controls, .. } = playback.step(&mut recording) else {
                panic!("frame {frame} not played");
            };
            assert_eq!(&drive(&mut replayed, &controls), raced, "frame {frame}");
        }
    }

    #[test]
    fn a_recording_plays_back_its_frames() {
        let mut recording = Recording::new(STREAM_BYTES);
        let mut frames = Vec::new();
        for i in 0..400u32 {
            let controls = Controls {
                steer: (i * 7 % 256) as u8,
                throttle: i % 50 < 30,
                brake: i % 90 > 80,
                handbrake: i % 200 == 3,
                nitrous: i % 120 > 100,
                look_back: i % 70 > 60,
                hydraulics: [i % 60 > 40, i % 110 > 90],
                lean: (i / 3 * 11 % 256) as u8,
                shift: [0, 0, 0, 1, 0, 2][(i % 6) as usize] * u8::from(i % 37 == 0),
                // A reset some frames, a press or the hold (item 195).
                reset: [0, reset::PRESS, 0, reset::HOLD][(i % 4) as usize] * u8::from(i % 53 == 0),
            };
            let duration = 15 + (i % 30) as u8;
            assert!(recording.record(&controls, duration));
            frames.push((controls, duration));
        }
        assert_eq!(recording.frames(), 400);
        let mut playback = Playback::start(&mut recording);
        for &(controls, duration) in &frames {
            match playback.step(&mut recording) {
                Step::Play {
                    controls: got,
                    seconds,
                } => {
                    assert_eq!(got, controls);
                    assert_eq!(seconds, duration_seconds(duration));
                }
                Step::Hold => panic!("held"),
            }
        }
        assert!(playback.transport.pause);
        assert_eq!(playback.step(&mut recording), Step::Hold);
        assert!(!recording.stream.exhausted);
        // Slow plays one real frame in four.
        let mut playback = Playback::start(&mut recording);
        playback.transport.slow = true;
        let played = (0..8)
            .filter(|_| matches!(playback.step(&mut recording), Step::Play { .. }))
            .count();
        assert_eq!(played, 2);
    }

    /// The worst case, the steering changing every frame: 52 bits a frame,
    /// over 20 minutes at 30 fps in the 256 KiB stream.
    #[test]
    fn twenty_minutes_of_steering_fit_the_stream() {
        let mut recording = Recording::new(STREAM_BYTES);
        let mut steer = 0u8;
        let mut frames = 0;
        while recording.record(
            &Controls {
                steer,
                ..Controls::default()
            },
            60,
        ) {
            steer = steer.wrapping_add(1);
            frames += 1;
        }
        assert!(recording.full);
        assert!(frames > 30 * 60 * 20, "{frames} frames");
    }

    /// The package's first object (guid `0x000E6741`), a 6 by 16 piece of
    /// the frame at x 333 of the centre (run 0278's white mark at the
    /// replay's right edge), is shelved at a depth under 0 and not drawn;
    /// every other quad but a label's is on the original's 640 by 480.
    #[test]
    fn the_parked_piece_is_not_drawn() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::feng::{canvas, quads};
        let (Some((fonts, strings)), Some(package)) =
            (fonts_and_strings(), package("GLOBAL/GLOBALB.BUN", PACKAGE))
        else {
            return;
        };
        let parked = package
            .objects
            .iter()
            .position(|object| object.guid == 0x000E_6741)
            .expect("the parked piece");
        let screen = Screen {
            transport: Transport::default(),
            seconds: 30.0,
            length: 60.0,
            marks: vec![0.0, 15.0],
            lap: 1,
            laps: 2,
            clock_ms: 500.0,
            band: false,
            blinks: Blinks::default(),
        };
        let drawn = quads(
            &package,
            &screen_changes(&package, &screen),
            &fonts,
            &strings,
        );
        let mut off: Vec<usize> = drawn
            .iter()
            .filter(|quad| quad.colours[0][3] > 0 && !canvas::on_canvas(&quad.corners))
            .map(|quad| quad.object)
            .collect();
        off.sort_unstable();
        off.dedup();
        // The "Event Handler" label stands above the screen, off it on the
        // Vita too.
        let handler = package
            .objects
            .iter()
            .position(|object| object.guid == 0x000D_E69D)
            .expect("the Event Handler");
        assert_eq!(off, [handler], "quads off the canvas");
        assert!(drawn.iter().all(|quad| quad.object != parked));
    }

    /// The controls as the Event Handler's `SHOW` leaves them
    /// (`0x89BD6A34`): the bar, its fill, cursor and first marks seen over
    /// the rest that hides them (`Init` chains to `HIDE`), the transport's
    /// icons by `0x4A4E80`'s scripts; before and after the screens drew the
    /// rest (`feng::rest_check`), the screen differs only there and where
    /// the rest moves or hides as the PC's.
    #[test]
    fn the_controls_show_over_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        use crate::feng::{feng_hash, quads};
        let (Some((fonts, strings)), Some(package)) =
            (fonts_and_strings(), package("GLOBAL/GLOBALB.BUN", PACKAGE))
        else {
            return;
        };
        for name in ["SCROLLBAR_FILL", "REPLAY_CURRENT", "REPLAY_TIME_1"] {
            let object = &package.objects[package.named(name)[0]];
            assert_eq!(object.rest_words[3], 0, "{name} rests hidden");
        }
        let shows: std::collections::HashSet<u32> = [
            "SCROLLBAR_FILL",
            "REPLAY_CURRENT",
            "SCROLLBAR_BACKING",
            "MENU",
            "SKIP_BACK",
            "SKIP_FORWARD",
            "REPLAY_EXIT",
        ]
        .into_iter()
        .map(feng_hash)
        .chain((1..=MARK_OBJECTS).map(|n| feng_hash(&format!("REPLAY_TIME_{n}"))))
        .collect();
        let mut failures = Vec::new();
        for transport in [
            Transport::default(),
            Transport {
                pause: true,
                ..Transport::default()
            },
        ] {
            let screen = Screen {
                transport,
                seconds: 30.0,
                length: 60.0,
                marks: vec![0.0, 15.0, 40.0],
                lap: 1,
                laps: 2,
                clock_ms: 500.0,
                band: false,
                blinks: Blinks::default(),
            };
            let changes = screen_changes(&package, &screen);
            let fixes = shows.iter().copied().collect::<Vec<_>>();
            failures.extend(unexplained(&package, &changes, &fonts, &strings, &fixes));
            let drawn = quads(&package, &changes, &fonts, &strings);
            let seen = |name: &str| {
                let at = package.named(name)[0];
                drawn
                    .iter()
                    .any(|quad| quad.object == at && quad.colours[0][3] > 0)
            };
            for name in [
                "SCROLLBAR_BACKING",
                "SCROLLBAR_FILL",
                "REPLAY_CURRENT",
                "REPLAY_TIME_1",
                "REPLAY_TIME_3",
            ] {
                assert!(seen(name), "{name} {transport:?}");
            }
            assert!(!seen("REPLAY_TIME_4"), "no fourth mark");
            assert_eq!(seen("REPLAY_PLAY"), transport.pause, "{transport:?}");
            assert_eq!(seen("REPLAY_PAUSE"), !transport.pause, "{transport:?}");
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// The bottom band ([`BAND`]): two boxes, hidden at rest whether the
    /// replay plays, is paused or slowed, drawn while a seek shows it
    /// (`Show`, `0x4A4C55`), and then alone when the controls are hidden;
    /// with the controls hidden and no seek, nothing.
    #[test]
    fn the_band_shows_while_a_seek_waits() {
        use crate::feng::quads;
        use crate::feng::rest_check::{fonts_and_strings, package};
        let (Some((fonts, strings)), Some(package)) =
            (fonts_and_strings(), package("GLOBAL/GLOBALB.BUN", PACKAGE))
        else {
            return;
        };
        let band = package
            .objects
            .iter()
            .position(|object| object.hash == BAND)
            .expect("the band");
        assert_eq!(
            package.objects[band].rest_words[3], 0,
            "Init chains to HIDE"
        );
        let boxes = package.objects[band].children.clone();
        assert_eq!(boxes.len(), 2);
        let draw = |transport: Transport, seek: bool| {
            let screen = Screen {
                transport,
                seconds: 10.0,
                length: 60.0,
                marks: vec![0.0, 30.0],
                lap: 1,
                laps: 2,
                clock_ms: 900.0,
                band: seek,
                blinks: Blinks::default(),
            };
            quads(
                &package,
                &screen_changes(&package, &screen),
                &fonts,
                &strings,
            )
        };
        let lit = |drawn: &[crate::feng::Quad]| {
            boxes.iter().all(|&at| {
                drawn
                    .iter()
                    .any(|quad| quad.object == at && quad.colours[0][3] > 0)
            })
        };
        for transport in [
            Transport::default(),
            Transport {
                pause: true,
                ..Transport::default()
            },
            Transport {
                slow: true,
                ..Transport::default()
            },
        ] {
            assert!(!lit(&draw(transport, false)), "{transport:?}");
            let drawn = draw(transport, true);
            assert!(lit(&drawn), "{transport:?} seeking");
            assert!(drawn.iter().any(|quad| !boxes.contains(&quad.object)));
        }
        let hidden = Transport {
            hidden: true,
            ..Transport::default()
        };
        let drawn = draw(hidden, true);
        assert!(lit(&drawn));
        assert!(
            drawn.iter().all(|quad| boxes.contains(&quad.object)),
            "alone"
        );
        assert!(draw(hidden, false).is_empty());
    }

    /// The replay's controls under a finger, each its key as the PC's mouse
    /// presses it, Play and Pause on one place; with the controls hidden a
    /// tap anywhere shows them and presses nothing else.
    #[test]
    fn the_controls_take_their_taps() {
        use crate::fe_touch::{capture, key_at, take_frame, tap, Step};
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::pad_bindings::CTRL_SELECT;
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let package = package("GLOBAL/GLOBALB.BUN", PACKAGE).expect(PACKAGE);
        let _ = take_frame();
        for pause in [false, true] {
            let transport = Transport {
                pause,
                ..Transport::default()
            };
            lay_out_touch(&package, &transport);
            let screen = Screen {
                transport,
                seconds: 10.0,
                length: 60.0,
                lap: 1,
                laps: 2,
                clock_ms: 900.0,
                ..Screen::default()
            };
            capture(
                &package,
                &crate::feng::quads(
                    &package,
                    &screen_changes(&package, &screen),
                    &fonts,
                    &strings,
                ),
            );
            let drawn = take_frame();
            for (hash, bits) in TOUCHED {
                let at = key_at(&drawn, bits)
                    .unwrap_or_else(|| panic!("{hash:08X} paused {pause}: {drawn:?}"));
                let (_, steps) = tap(&drawn, at).expect("a tap on it");
                assert_eq!(steps, vec![Step::Key(bits)], "{hash:08X}");
            }
        }
        lay_out_touch(
            &package,
            &Transport {
                hidden: true,
                ..Transport::default()
            },
        );
        let drawn = take_frame();
        for at in [[-80.0, 5.0], [320.0, 240.0], [700.0, 470.0]] {
            let (_, steps) = tap(&drawn, at).expect("anywhere");
            assert_eq!(steps, vec![Step::Key(CTRL_SELECT)]);
        }
    }
}
