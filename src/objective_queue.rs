//! The objective manager: history, the eight-row delay queue, the career
//! clocks and the replay latches (item 70, research note N14 step 5,
//! `n14_objective_queue_spec.json`; `0x5253F0`, `0x5111F0`, `0x54BD30`,
//! `0x551070`, `0x53E0B0`, `0x5251A0`).
//!
//! The manager is 400 raw bytes in the career at `+0x887C` (the runtime
//! global `8635BC`), which the career's save keeps whole (wire `2951`). It
//! is kept here as those bytes: the natives read and write fields at fixed
//! offsets, and the vectors are bytes.
//!
//! | offset | field |
//! |---|---|
//! | `0C` | enable latch for the rating-index request |
//! | `0D..` | one byte per rating index, marked when requested |
//! | `18` | a DVD request is in flight |
//! | `19` | the rating index waiting for the latch |
//! | `24`, `25`, `26` | generic replay flags (consumed once) |
//! | `27` | a generic replay was consumed |
//! | `28` | DVD enable (`0x5243D0` writes it) |
//! | `2C`, `A4` | the history of requested keys, and its count (a byte) |
//! | `A8` | eight 12-byte rows: remaining delay (i32), type, argument |
//! | `108`/`10C`, `110`/`114`, `118`/`11C` | last and cumulative clock pairs |
//!
//! Every kind but none leaves a speech request (`0x53E0B0`), each to its
//! class's channel (`career_speech::CLASSES`), which the career's thread
//! (`0x46D150` to `0x46D580`) is an adapter for: here the request is the
//! result.
//!
//! | kind | posted by | request |
//! |---|---|---|
//! | 1 | an opening race's end (`0x5242C0`) | Time `[4, 1, 4 or 8]` by the count |
//! | 2, 3 | `DDAY_EVENT_A` selected (`0x5410E0`: the opening's end `0x54AF80` mode 6, the career's entry `0x495A30`, `0x4C4F50`), 15 s and 40 s (`0x524240`) | Intro_Events `[0x10, 0x400000, 8]`, `[0x10, 0x8000, 1]`; 2 sets `0x86347F` |
//! | 4 | the shops' notice 4 (`0x5243D0`) | Career `0x2000`, then `0x51B30CEC` delivered |
//! | 5 | a career's first stage-1 win (`0x5242C0`) | Career `1`, once (`+8`) |
//! | 6, 10 | the shops' notice 17, 10 at 30 s (`0x5243D0`) | Career `0x1000000` then `0x83914C51` delivered; Career `0x800000` type `0x10` |
//! | 7 | a stage's end race won (`0x5242C0`) | Career `0x40` |
//! | 8, 9 | a reward fitted, visual or performance (`0x561720`) | Career `0x80`, `0x100` |
//! | 11 | the sponsor's screen's first time (`0x525510`) | Career `0x20000` |
//! | 12 | the stage's advance, 15 s (`0x528320`) | Intro_Area `[0x20, 1, 2 or 4, 0x20]` by `+0xA5`, stages 2 to 5 |
//! | 13, 15 | a DVD (`0x5253F0`, `0x551070`) | Career_Dvd `[1, 0x400, mask, 1 or 4]` |
//! | 14 | a magazine (`0x5253F0`) | Career_Magazine `[1, 0x200, mask, 1]` |
//!
//! Kind 1 counts stage 0's opening races (S13 step 4's Task 4): `0x5242C0`
//! posts it a second after one of the three ends, won or lost, and its
//! third delivery sets the career's `+0x873E` (`0x86347E`), which empties
//! stage 0's list (`0x527D30`) and refuses its outruns (`0x513D30`,
//! `0x500CB0`). The count is the manager's dword `+4`, so the save keeps it
//! with the rows; `DDAY_EVENT_A` sets it to 3 and `+1`, after which nothing
//! counts.

use crate::sms_data::Resource;

pub const SIZE: usize = 400;
pub const QUEUE_ROWS: usize = 8;
/// The frames' clock rate: 4000 ticks a second (`0x784264`).
pub const TICKS_PER_SECOND: u32 = 4000;

const HISTORY: usize = 0x2C;
const HISTORY_COUNT: usize = 0xA4;
const QUEUE: usize = 0xA8;
const ROW_BYTES: usize = 12;
const MARKS: usize = 0x0D;

/// The byte `DDAY_EVENT_A` sets with the count (`0x524337`).
const OPENING_SET: usize = 0x01;
/// The opening races' count (`0x53E0B0` case 1, `0x524330`).
const OPENING_COUNT: usize = 0x04;
const ENABLE_LATCH: usize = 0x0C;
const DVD_PENDING: usize = 0x18;
const RATING_REQUEST: usize = 0x19;
const REPLAY_CONSUMED: usize = 0x27;
const DVD_ENABLE: usize = 0x28;

/// The magazine table (`0x7FA3F0`): a resource's title key and its mask.
pub const MAGAZINE_MASKS: [(u32, u32); 20] = [
    (0x9E10_1F88, 0x10),
    (0x6014_10DC, 0x80),
    (0x6014_17C4, 0x4),
    (0x9E10_2056, 0x4_0000),
    (0x9E10_211B, 0x40),
    (0x9E10_2177, 0x100_0000),
    (0x9E10_21D0, 0x8000),
    (0x72EC_A090, 0x8000),
    (0x6014_62B5, 0x1),
    (0x6014_17C3, 0x20),
    (0x6014_211A, 0x8),
    (0x9E10_2097, 0x1000),
    (0x9E10_21DD, 0x20_0000),
    (0x6014_5E23, 0x2000),
    (0x6014_5E47, 0x40_0000),
    (0x9E10_21E0, 0x800),
    (0x6014_2B3B, 0x10_0000),
    (0xB5CB_EFB2, 0x80_0000),
    (0x9E10_21E1, 0x200_0000),
    (0x6014_5EB8, 0x4000),
];
/// What a magazine key none of the table's gets (`0x511240`).
pub const MAGAZINE_DEFAULT: u32 = 0x10;

/// The DVD table (`0x7FA490`).
pub const DVD_MASKS: [(u32, u32); 10] = [
    (0x9E10_1F9E, 0x1),
    (0x9E10_1FB3, 0x8),
    (0x6014_5C24, 0x10_0000),
    (0x629F_EDBA, 0x20),
    (0x6014_66BC, 0x4),
    (0x6296_8B8E, 0x40),
    (0x6298_F309, 0x2),
    (0x629C_DEFC, 0x200),
    (0x6014_5BE1, 0x10),
    (0x6014_59F4, 0x80),
];
/// What a DVD key none of the table's gets (`0x511260`).
pub const DVD_DEFAULT: u32 = 0x1;

/// The rating-index words (`0x7FA4DC`), eleven.
pub const RATING_MASKS: [u32; 11] = [
    0x80, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x8000, 0x1_0000, 0x2_0000, 0x4_0000, 0x8_0000,
];

/// The generic request kinds a replay sends (`0x5251A0`): the row's hash,
/// its consumed flag, the request's bits and mode.
pub const GENERIC_REPLAYS: [(u32, usize, u32, u32); 3] = [
    (0xCA20_7583, 0x24, 0x8_0000, 1),
    (0xCA20_7584, 0x25, 0x10_0000, 8),
    (0x1BCB_7AB0, 0x26, 0x20_0000, 0x200),
];

/// Stage 0's three opening races (`0x5242C0`'s compares at `0x5242CB` to
/// `0x5242DB`): `STAGE_0_CIRCUIT_0`, `STAGE_0_CIRCUIT_1` and
/// `STAGE_0_SPRINT_0`.
pub const OPENING_RACES: [u32; 3] = [0xCA20_7583, 0xCA20_7584, 0x1BCB_7AB0];
/// The queued event that counts them.
pub const OPENING_KIND: u32 = 1;
/// Its delay, a second (`0x7993B4`): `trunc(1.0 x 4000 + 0.5)` ticks
/// (`0x784264`, `0x784260`, `0x75BED4`).
pub const OPENING_DELAY: i32 = TICKS_PER_SECOND as i32;
/// The count at which the flag is set and nothing counts any more.
pub const OPENING_DONE: u32 = 3;

/// The queues the requests go to (their globals).
pub const QUEUE_MAGAZINE: u32 = 0x0082_C560;
pub const QUEUE_DVD: u32 = 0x0082_C588;
pub const QUEUE_CAREER: u32 = 0x0082_C6AC;
pub const QUEUE_TIME: u32 = 0x0082_C5B8;
pub const QUEUE_INTRO_AREA: u32 = 0x0082_C580;
pub const QUEUE_INTRO_EVENTS: u32 = 0x0082_C5C0;
pub const QUEUE_FE_SCREEN: u32 = 0x0082_C658;
pub const QUEUE_OUTRUN: u32 = 0x0082_C650;
pub const QUEUE_FE_DYNOSHOP: u32 = 0x0082_C640;
/// The other vtables a row's request goes through (`0x79ACFC` Time,
/// `0x79AD08` Intro_Events, `0x79AD0C` Intro_Area).
pub const VTABLE_TIME: u32 = 0x0079_ACFC;
pub const VTABLE_INTRO_EVENTS: u32 = 0x0079_AD08;
pub const VTABLE_INTRO_AREA: u32 = 0x0079_AD0C;
/// The generic request's vtable (`0x79B860`).
pub const VTABLE_GENERIC: u32 = 0x0079_B860;
/// The screens' notices (`0x5243D0`): the real-time clock's total (the
/// manager's second pair, `0x8651AC` in 4000ths of a second) and each
/// code's stamp, `+0x120 + 4 code`.
pub const NOTICE_CLOCK: usize = 0x11C;
pub const NOTICE_STAMPS: usize = 0x120;
pub const NOTICE_CODES: u32 = 28;
/// A code said within the hour (`0x7993BC`, 3600 s) says nothing again.
pub const NOTICE_WINDOW: u32 = 3600 * TICKS_PER_SECOND;
/// Notices 4 and 17's first times (`+9`, `+0xA`): their line, then kinds
/// 4, and 6 and 10, posted 1 s (`0x7993B4`) and 30 s on.
pub const NOTICE_FIRST_CAR_LOT: usize = 9;
pub const NOTICE_FIRST_CRIB: usize = 0xA;
pub const NOTICE_FIRST_DELAY: i32 = TICKS_PER_SECOND as i32;
pub const NOTICE_KIND_10_DELAY: i32 = 120_000;
/// The performance categories' notices by category (`0x525040` from
/// `0x53B770`, a row's `+0x48`), and Tune Settings' seven (`0x525100` from
/// `0x55D910`).
pub const PERFORMANCE_NOTICES: [u32; 9] = [16, 12, 9, 7, 13, 10, 3, 6, 11];
pub const TUNING_NOTICES: [u32; 7] = [19, 20, 24, 25, 21, 22, 23];

/// A notice's line (`0x524FC4`'s switch): FE_Screen `[2, 1, mask, 0x20]`
/// for codes 0 to 18, FE_Dynoshop `[2, 0x20, mask, 0x10]` for 19 to 27;
/// codes 0 and 1 say their first mask while the stamp is unset
/// (`0x401820`). 17 says nothing.
pub fn notice_request(code: u32, first: bool) -> Option<Request> {
    let screen = |mask: u32| Request {
        queue: QUEUE_FE_SCREEN,
        words: vec![2, 1, mask, 0x20],
        vtable: None,
    };
    Some(match code {
        0 => screen(if first { 0x40_0000 } else { 1 }),
        1 => screen(if first { 0x80_0000 } else { 1 }),
        2..=16 => screen(
            [
                0x8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x400, 0x800, 0x2000, 0x4000, 0x8000, 0x1_0000,
                0x2_0000, 0x4_0000, 0x8_0000,
            ][code as usize - 2],
        ),
        18 => screen(0x200_0000),
        19..=27 => Request {
            queue: QUEUE_FE_DYNOSHOP,
            words: vec![2, 0x20, 1 << (code - 19), 0x10],
            vtable: None,
        },
        _ => return None,
    })
}

/// The district line's state (`0x525650`): the last district key seen
/// (`+0x1C`) and the career time of the last line (`+0x20`), against the
/// career time's total (`+0x114`, `0x551070`'s timer branch).
pub const DISTRICT_LAST: usize = 0x1C;
pub const DISTRICT_SAID: usize = 0x20;
pub const CAREER_TIME: usize = 0x114;
/// Five minutes between lines (`0x7993B8`, 300 s).
pub const DISTRICT_GAP: u32 = 300 * TICKS_PER_SECOND;

/// `0x525650`'s keys (`NEIGHBOURHOOD_<name>`) and their masks.
pub const DISTRICT_MASKS: [(u32, u32); 13] = [
    (0x101A_3187, 0x1),
    (0x1024_215D, 0x1),
    (0x3037_2BBF, 0x80_0000),
    (0x31AB_5422, 0x80),
    (0x4D45_1881, 0x4_0000),
    (0x5755_251F, 0x20_0000),
    (0x5A5D_44A3, 0x10),
    (0xAB3A_BABA, 0x10_0000),
    (0xAFA4_9DEC, 0x40),
    (0xB8FC_E39A, 0x100_0000),
    (0xBB08_77C8, 0x800_0000),
    (0xBB12_679E, 0x1000_0000),
    (0xBC4C_1F6E, 0x8000),
];

pub fn district_mask(key: u32) -> Option<u32> {
    DISTRICT_MASKS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, mask)| *mask)
}

/// The outrun's lines (`0x511000`, `0x5110C0`, the manager's own): `+1`
/// set by the first outrun's end, `+0x1A` the start's draw the end reads,
/// and its words (`0x7993C0`). Outrun `[8, a, b]` (`0x79ACF8`, `0x510EF0`).
pub const OUTRUN_SAID: usize = 1;
pub const OUTRUN_PICK: usize = 0x1A;
pub const OUTRUN_WORDS: [u32; 5] = [1, 2, 4, 8, 0x200];
pub const VTABLE_OUTRUN: u32 = 0x0079_ACF8;
/// The shoot's camera screen's line (`0x525850`, from `UI_Showcase_Preview`'s
/// shown event, `0x4CF170`): once a career, the manager's `+0xA6`; the
/// generic request (`0x79B860`) for Career mask `0x10000`, type `0x20`.
pub const SHOWCASE_SAID: usize = 0xA6;
pub const SHOWCASE_MASK: u32 = 0x1_0000;

fn outrun(a: u32, b: u32) -> Request {
    Request {
        queue: QUEUE_OUTRUN,
        words: vec![8, a, b],
        vtable: Some(VTABLE_OUTRUN),
    }
}

/// A notice's outcome (`0x5243D0`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    pub request: Option<Request>,
    /// The kinds posted, and the rows they took.
    pub posted: Vec<(u32, Option<usize>)>,
    /// Said within the hour: nothing, and no stamp.
    pub held: bool,
}
/// `0x5242C0`'s tail: a career's first stage-1 win (`0x52434D`) and a
/// stage's end race won (`0x524383`), delivered 4000 ticks later.
pub const FIRST_STAGE_WIN: u32 = 5;
pub const STAGE_END: u32 = 7;
/// Their lines' masks (`0x53E280`, `0x53E32C`).
pub const FIRST_STAGE_MASK: u32 = 1;
pub const STAGE_END_MASK: u32 = 0x40;
/// The generic request's third word.
pub const SPEECH_TYPE: u32 = 0x20;
/// Kind 5's latch, the manager's `+8` (`0x53E2D1`).
const SPEECH_SAID: usize = 0x08;
/// The stage the last advance reached, the global `0x863661`
/// (`0x528320`): a kind 12 is posted only while it is 0, and its delivery
/// clears it.
const AREA_STAGE: usize = 0xA5;
/// `DDAY_EVENT_A`'s two follow-ups (`0x524240`, at its selection
/// `0x5410E0`): kinds 2 and 3, 15 and 40 seconds on.
pub const DDAY_FOLLOW_UPS: [(u32, i32); 2] = [(2, 60_000), (3, 160_000)];
/// The advance's line, 15 seconds on (`0x528320`).
pub const AREA_KIND: u32 = 12;
pub const AREA_DELAY: i32 = 60_000;
/// The Career masks of kinds 4 to 11 (`0x53E0B0`; kind 10's type is
/// `0x10`, the others `0x20`), and the messages kinds 4 and 6 deliver
/// (`0x533890`).
const CAREER_KINDS: [(u32, u32, u32); 6] = [
    (4, 0x2000, 0x20),
    (6, 0x100_0000, 0x20),
    (8, 0x80, 0x20),
    (9, 0x100, 0x20),
    (10, 0x80_0000, 0x10),
    (11, 0x2_0000, 0x20),
];
pub const KIND_4_MESSAGE: u32 = 0x51B3_0CEC;
pub const KIND_6_MESSAGE: u32 = 0x8391_4C51;

/// What the career's thread and the OS tasks answer (`0x46D100`,
/// `0x46C790`, `0x45A550`), and whether the callback owner is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Globals {
    pub owner_present: bool,
    pub handle_present: bool,
    pub callbacks_enabled: bool,
    /// Control byte `+5D`: nonzero answers a query with `argument == 0`.
    pub control_byte_5d: u8,
    pub owner8_present: bool,
    pub owner8_byte_4c: u8,
    pub query_count: u32,
    pub query_id: i32,
    pub queried_state: u32,
    pub queried_priority: i32,
}

impl Default for Globals {
    fn default() -> Self {
        Self {
            owner_present: true,
            handle_present: true,
            callbacks_enabled: true,
            control_byte_5d: 1,
            owner8_present: false,
            owner8_byte_4c: 0,
            query_count: 0,
            query_id: -1,
            queried_state: 0,
            queried_priority: 0,
        }
    }
}

/// `0x46D100`: whether the career's thread can take a request. Argument 0
/// asks for an idle thread, argument 1 for a task running.
pub fn query_permission(g: &Globals, argument: u32) -> bool {
    if g.control_byte_5d != 0 {
        return argument == 0;
    }
    let result = if argument == 0 {
        g.query_count == 0
            || (g.query_count == 1
                && (g.queried_state == 3
                    || (g.queried_state != 0 && g.queried_state != 1 && g.queried_priority < 100)))
    } else {
        g.query_id >= 0 && g.queried_state == 2
    };
    result && !(g.owner8_present && g.owner8_byte_4c == 1)
}

/// The gate of a due row (`0x54BD30`'s caller): there is no owner and
/// handle, or the thread is idle and no task is running.
pub fn permission(g: &Globals) -> bool {
    !(g.owner_present && g.handle_present) || (query_permission(g, 0) && !query_permission(g, 1))
}

/// A queue row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub delay: i32,
    pub kind: u32,
    pub argument: u32,
}

/// A request for the career's thread: the queue, the words sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub queue: u32,
    pub words: Vec<u32>,
    /// The generic request's vtable.
    pub vtable: Option<u32>,
}

/// A delivered row (`0x53E0B0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub kind: u32,
    pub argument: u32,
    pub request: Option<Request>,
    /// The callback was sent: the owner, the handle and the callbacks are
    /// all there.
    pub callback_sent: bool,
    /// Kind 1's third count: the career's `+0x873E` set, its keys rebuilt
    /// (`0x533310`) and the HUD's icons (`0x4F92A0`), which the caller does.
    pub opening_pending: bool,
    /// Kind 2: the career's `+0x873F` (`0x86347F`) set, its keys and icons
    /// rebuilt the same way. `0x527D30` reads it: stage 0 lists nothing
    /// until it is set.
    pub second_pending: bool,
    /// Kinds 4 and 6: the message delivered after the line (`0x533890`).
    pub message: Option<u32>,
}

/// A queue step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub candidate: usize,
    pub permission: bool,
    pub delivered: Option<Delivery>,
}

/// A tick (`0x551070`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tick {
    /// The signed time delta, when the time branch ran.
    pub delta: Option<i32>,
    pub step: Option<Step>,
    /// The slot a rating-index request took.
    pub type15_slot: Option<usize>,
    /// The stage reached 2: the neighbourhood is asked next (`0x525650`).
    pub neighbourhood_called: bool,
}

/// What the factory made of a resource (`0x5253F0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheduled {
    Accepted {
        slot: Option<usize>,
        delivery_kind: u32,
        argument: u32,
    },
    /// A kind that is none of 1 to 4.
    Unsupported,
    /// The key is in the history already.
    History,
    /// A DVD while the enable byte is clear.
    Disabled,
}

/// A replay (`0x5251A0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub request: Option<Request>,
    pub callback_sent: bool,
    pub wait_for_worker: bool,
}

/// The 400 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manager {
    pub raw: [u8; SIZE],
}

impl Default for Manager {
    fn default() -> Self {
        Self { raw: [0; SIZE] }
    }
}

fn mask_of(table: &[(u32, u32)], key: u32, default: u32) -> u32 {
    table
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(default, |(_, m)| *m)
}

/// The tick count of a career time: `trunc(time * 4000 + 0.5)`, the x87's
/// exact product (a 24-bit mantissa times 4000 fits a double).
pub fn time_word(time: f32) -> u32 {
    (f64::from(time) * 4000.0 + 0.5) as i64 as u32
}

impl Manager {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        Some(Self {
            raw: bytes.try_into().ok()?,
        })
    }

    fn u32_at(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.raw[at..at + 4].try_into().unwrap())
    }

    fn set_u32(&mut self, at: usize, value: u32) {
        self.raw[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// A native write past the manager's end (the history and the marks
    /// have no bound there) is dropped.
    fn set_u32_checked(&mut self, at: usize, value: u32) {
        if at + 4 <= SIZE {
            self.set_u32(at, value);
        }
    }

    pub fn history_count(&self) -> usize {
        usize::from(self.raw[HISTORY_COUNT])
    }

    pub fn history(&self) -> Vec<u32> {
        (0..self.history_count())
            .filter(|i| HISTORY + 4 * i + 4 <= SIZE)
            .map(|i| self.u32_at(HISTORY + 4 * i))
            .collect()
    }

    pub fn row(&self, i: usize) -> Row {
        let at = QUEUE + ROW_BYTES * i;
        Row {
            delay: self.u32_at(at) as i32,
            kind: self.u32_at(at + 4),
            argument: self.u32_at(at + 8),
        }
    }

    pub fn rows(&self) -> [Row; QUEUE_ROWS] {
        std::array::from_fn(|i| self.row(i))
    }

    /// `0x5111F0`: the first row with an empty type word takes the request;
    /// a full queue silently keeps all of them.
    pub fn enqueue(&mut self, delay: i32, kind: u32, argument: u32) -> Option<usize> {
        for i in 0..QUEUE_ROWS {
            let at = QUEUE + ROW_BYTES * i;
            if self.u32_at(at + 4) == 0 {
                self.set_u32(at, delay as u32);
                self.set_u32(at + 4, kind);
                self.set_u32(at + 8, argument);
                return Some(i);
            }
        }
        None
    }

    /// `0x5253F0`: a resource into the history and the queue. Kinds 1 and 3
    /// (magazines) and 2 and 4 (DVDs, which need the enable byte) are
    /// delivered 4000 ticks later; a DVD marks its rating index and the
    /// pending byte. A full queue does not roll the history back.
    pub fn schedule(&mut self, resource: &Resource) -> Scheduled {
        let kind = resource.kind;
        if !(1..=4).contains(&kind) {
            return Scheduled::Unsupported;
        }
        let key = resource.key;
        if self.history().contains(&key) {
            return Scheduled::History;
        }
        let dvd = kind == 2 || kind == 4;
        if dvd && self.raw[DVD_ENABLE] == 0 {
            return Scheduled::Disabled;
        }
        let count = self.history_count();
        self.set_u32_checked(HISTORY + 4 * count, key);
        self.raw[HISTORY_COUNT] = self.raw[HISTORY_COUNT].wrapping_add(1);
        let delivery_kind = if dvd { 13 } else { 14 };
        let slot = self.enqueue(TICKS_PER_SECOND as i32, delivery_kind, key);
        if dvd {
            let index = resource.threshold as i32;
            self.raw[DVD_PENDING] = 1;
            if let Some(mark) = usize::try_from(index)
                .ok()
                .and_then(|i| self.raw.get_mut(MARKS + i))
            {
                *mark = 1;
            }
        }
        Scheduled::Accepted {
            slot,
            delivery_kind,
            argument: key,
        }
    }

    /// The opening races' count (`+4`).
    pub fn opening_count(&self) -> u32 {
        self.u32_at(OPENING_COUNT)
    }

    /// `0x5242C0`'s head, an event's end (`0x54C940`: a win through
    /// `0x541420`, a loss through `0x528500`): one of stage 0's three opening
    /// races posts kind 1 a second later, unless a row holds kind 1 already
    /// (`0x5242F0`); `DDAY_EVENT_A` sets the count to 3 and `+1` to 1
    /// (`0x524330`). The row taken, if any. Its tail is [`Manager::event_tail`].
    pub fn event_end(&mut self, hash: u32) -> Option<usize> {
        if OPENING_RACES.contains(&hash) {
            if self.rows().iter().any(|row| row.kind == OPENING_KIND) {
                return None;
            }
            return self.enqueue(OPENING_DELAY, OPENING_KIND, 0);
        }
        if hash == crate::career_dday::EVENT_A {
            self.set_u32(OPENING_COUNT, OPENING_DONE);
            self.raw[OPENING_SET] = 1;
        }
        None
    }

    /// `0x5242C0`'s tail for an event of `category` (`+0x34`) authored to
    /// `stage` (`+0x37`): won, and not D-Day's category 0, kind 5 when the
    /// latch is clear and the stage is 1 (`0x52434D..0x52437E`), kind 7 when
    /// the event is its stage's end race and the stage is not 5
    /// (`0x524383..0x5243C5`); each 4000 ticks off (`0x5111F0`), dropped by
    /// a full queue. The rows taken.
    pub fn event_tail(
        &mut self,
        category: u8,
        stage: i8,
        stage_end: bool,
        won: bool,
    ) -> [Option<usize>; 2] {
        if category == 0 || !won {
            return [None, None];
        }
        let first = (self.raw[SPEECH_SAID] == 0 && stage == 1)
            .then(|| self.enqueue(OPENING_DELAY, FIRST_STAGE_WIN, 0))
            .flatten();
        let end = (stage_end && stage != 5)
            .then(|| self.enqueue(OPENING_DELAY, STAGE_END, 0))
            .flatten();
        [first, end]
    }

    /// An older save's kind-5 latch (ours): set when it is clear and no row
    /// holds kind 5, for a career that has won a stage-1 race before this
    /// was built. Whether it was set.
    pub fn latch_first_stage(&mut self) -> bool {
        if self.raw[SPEECH_SAID] != 0 || self.rows().iter().any(|r| r.kind == FIRST_STAGE_WIN) {
            return false;
        }
        self.raw[SPEECH_SAID] = 1;
        true
    }

    /// `0x53E0B0` case 1: the count steps 0 to 1 to 2 to 3, the last step
    /// setting the career's flag; at 3 nothing, not even the callback
    /// (`0x79ACFC`), which any other count sends. Whether the flag was set
    /// and whether the callback was due.
    fn count_opening(&mut self) -> (bool, bool) {
        let count = self.opening_count();
        if count == OPENING_DONE {
            return (false, false);
        }
        if count < OPENING_DONE {
            self.set_u32(OPENING_COUNT, count + 1);
        }
        (count == OPENING_DONE - 1, true)
    }

    /// `0x524240`, an event selected (`0x5410E0`; a race's launch
    /// `0x541160` too): `DDAY_EVENT_A`'s posts kinds 2 and 3, each unless a
    /// row holds its kind already. The rows taken. Its end posts nothing
    /// (`0x541420` calls `0x5242C0`).
    pub fn event_selected(&mut self, hash: u32) -> Vec<Option<usize>> {
        if hash != crate::career_dday::EVENT_A {
            return Vec::new();
        }
        let mut taken = Vec::new();
        for (kind, delay) in DDAY_FOLLOW_UPS {
            if !self.rows().iter().any(|row| row.kind == kind) {
                taken.push(self.enqueue(delay, kind, 0));
            }
        }
        taken
    }

    /// `0x528320`'s tail, the career advanced to `stage`: a kind 12 posted
    /// 15 s on while `0x863661` is 0, which then holds the stage.
    pub fn stage_advanced(&mut self, stage: i32) -> Option<usize> {
        let slot = if self.raw[AREA_STAGE] == 0 {
            self.enqueue(AREA_DELAY, AREA_KIND, 0)
        } else {
            None
        };
        self.raw[AREA_STAGE] = stage as u8;
        slot
    }

    /// `0x511000`, an outrun begun (`0x607180`, `0x532E30`): before the
    /// first's end `[8, 0x20, 0x200]`; after, a draw of five kept at
    /// `+0x1A`, `[8, 1, word]`.
    /// `0x525850`: the showcase's line, the first time only.
    pub fn showcase_shown(&mut self) -> Option<u32> {
        if self.raw[SHOWCASE_SAID] != 0 {
            return None;
        }
        self.raw[SHOWCASE_SAID] = 1;
        Some(SHOWCASE_MASK)
    }

    pub fn outrun_begun(&mut self, draw: &mut dyn FnMut(u32) -> u32) -> Request {
        if self.raw[OUTRUN_SAID] == 0 {
            return outrun(0x20, 0x200);
        }
        let pick = draw(5) as u8;
        self.raw[OUTRUN_PICK] = pick;
        outrun(1, OUTRUN_WORDS[usize::from(pick) % 5])
    }

    /// `0x5110C0`, an outrun's end (`0x541320`): the first's `[8, 0x40 won
    /// or 0x80 lost, 0x200]`, which sets `+1`; after it a draw of two, won
    /// 0x10 or 8, lost 2 or 4, with the start's word.
    pub fn outrun_ended(&mut self, won: bool, draw: &mut dyn FnMut(u32) -> u32) -> Request {
        if self.raw[OUTRUN_SAID] == 0 {
            self.raw[OUTRUN_SAID] = 1;
            return outrun(if won { 0x40 } else { 0x80 }, 0x200);
        }
        let other = draw(2) != 0;
        let a = match (won, other) {
            (true, true) => 0x10,
            (true, false) => 8,
            (false, true) => 2,
            (false, false) => 4,
        };
        outrun(a, OUTRUN_WORDS[usize::from(self.raw[OUTRUN_PICK]) % 5])
    }

    /// `0x551070`'s second clock pair: the real time's ticks added to the
    /// total the notices' stamps count from.
    pub fn run_clock(&mut self, ticks: u32) {
        let total = self.u32_at(NOTICE_CLOCK).wrapping_add(ticks);
        self.set_u32(NOTICE_CLOCK, total);
    }

    /// `0x551070`'s timer branch: a positive career time's delta added to
    /// its total.
    pub fn run_career_clock(&mut self, delta: u32) {
        let total = self.u32_at(CAREER_TIME).wrapping_add(delta);
        self.set_u32(CAREER_TIME, total);
    }

    /// `0x525650`, from `0x551070` at stage 2 and on: the car's district
    /// key `current` (`+0x9B8`). The first key seen starts the gap; a
    /// changed key, with the thread idle (`0x5112B0`) and the gap past,
    /// draws an event (`event`: its district's key, `0x500970`) and, when
    /// that is another of the thirteen, says Intro_Events `[0x10, mask,
    /// 8 or 0x10]` (`choice` the draw of two, `0x510F70`) and restarts the
    /// gap.
    pub fn district_entered(
        &mut self,
        current: u32,
        allowed: bool,
        event: impl FnOnce() -> Option<u32>,
        choice: impl FnOnce() -> bool,
    ) -> Option<Request> {
        if current == 0 {
            return None;
        }
        let now = self.u32_at(CAREER_TIME);
        if self.u32_at(DISTRICT_LAST) == 0 {
            self.set_u32(DISTRICT_LAST, current);
            self.set_u32(DISTRICT_SAID, now);
        }
        if current == self.u32_at(DISTRICT_LAST) {
            return None;
        }
        self.set_u32(DISTRICT_LAST, current);
        let since = now.wrapping_sub(self.u32_at(DISTRICT_SAID)) as i32;
        if !allowed || since < DISTRICT_GAP as i32 {
            return None;
        }
        let key = event().filter(|&key| key != current)?;
        let mask = district_mask(key)?;
        self.set_u32(DISTRICT_SAID, now);
        Some(Request {
            queue: QUEUE_INTRO_EVENTS,
            words: vec![0x10, mask, if choice() { 0x10 } else { 8 }],
            vtable: Some(VTABLE_INTRO_EVENTS),
        })
    }

    /// `0x5243D0` from `0x524457`, the effective code (`enable`'s): 4's
    /// and 17's first times say their line and post their kinds; any
    /// other code, or theirs again, says its line unless its stamp is
    /// within the hour, and stamps the clock.
    pub fn notice(&mut self, code: u32) -> Notice {
        let first = |m: &mut Self, at: usize| {
            let unset = m.raw[at] == 0;
            m.raw[at] = 1;
            unset
        };
        if code == 4 && first(self, NOTICE_FIRST_CAR_LOT) {
            return Notice {
                request: Some(Request {
                    queue: QUEUE_FE_SCREEN,
                    words: vec![2, 1, 0x100_0000, 0x20],
                    vtable: None,
                }),
                posted: vec![(4, self.enqueue(NOTICE_FIRST_DELAY, 4, 0))],
                held: false,
            };
        }
        if code == 17 && first(self, NOTICE_FIRST_CRIB) {
            return Notice {
                request: Some(Request {
                    queue: QUEUE_FE_SCREEN,
                    words: vec![2, 1, 0x10_0000, 0x10],
                    vtable: None,
                }),
                posted: vec![
                    (6, self.enqueue(NOTICE_FIRST_DELAY, 6, 0)),
                    (10, self.enqueue(NOTICE_KIND_10_DELAY, 10, 0)),
                ],
                held: false,
            };
        }
        if code >= NOTICE_CODES {
            return Notice::default();
        }
        let at = NOTICE_STAMPS + 4 * code as usize;
        let stamp = self.u32_at(at);
        let clock = self.u32_at(NOTICE_CLOCK);
        let set = stamp != 0 && stamp != 0x7FFF_FFFF;
        if set && clock.wrapping_sub(stamp) as i32 <= NOTICE_WINDOW as i32 {
            return Notice {
                held: true,
                ..Notice::default()
            };
        }
        self.set_u32(at, clock);
        Notice {
            request: notice_request(code, !set),
            ..Notice::default()
        }
    }

    /// An older save, which kept the manager but never its count, and not
    /// the flag (ours): the races won replayed in the order won, as their
    /// events were delivered, `DDAY_EVENT_A` as `0x5242C0` takes it. A race
    /// lost is not in the save, so it does not count. The flag.
    pub fn replay_opening(&mut self, won: &[u32]) -> bool {
        let mut pending = false;
        for &hash in won {
            if OPENING_RACES.contains(&hash) {
                pending |= self.count_opening().0;
            } else if hash == crate::career_dday::EVENT_A {
                self.event_end(hash);
            }
        }
        pending
    }

    /// `0x53E0B0`: a due row's action. 13 sends the DVD mask (flags 1) and
    /// clears the pending byte; 14 the magazine mask (flags 1); 15 the
    /// rating index's mask (flags 4); 1 counts an opening race. Any other
    /// kind leaves a settled career notification for the caller.
    pub fn dispatch(&mut self, kind: u32, argument: u32, g: &Globals) -> Delivery {
        let (opening_pending, counted) = if kind == OPENING_KIND {
            self.count_opening()
        } else {
            (false, false)
        };
        let career = |mask: u32, kind_type: u32| {
            Some(Request {
                queue: QUEUE_CAREER,
                words: vec![1, mask, kind_type],
                vtable: Some(VTABLE_GENERIC),
            })
        };
        let request = match kind {
            // The count's line (`0x53E0D1`): 1, 4 and 8 for the first,
            // second and third race.
            OPENING_KIND if counted => Some(Request {
                queue: QUEUE_TIME,
                words: vec![
                    4,
                    [1, 4, 8][(self.opening_count() as usize).clamp(1, 3) - 1],
                ],
                vtable: Some(VTABLE_TIME),
            }),
            2 => Some(Request {
                queue: QUEUE_INTRO_EVENTS,
                words: vec![0x10, 0x40_0000, 8],
                vtable: Some(VTABLE_INTRO_EVENTS),
            }),
            3 => Some(Request {
                queue: QUEUE_INTRO_EVENTS,
                words: vec![0x10, 0x8000, 1],
                vtable: Some(VTABLE_INTRO_EVENTS),
            }),
            // `0x53E4B9`: stages 2 to 5 by `[1, 2, 4, 4]`; the byte cleared.
            AREA_KIND => {
                let stage = self.raw[AREA_STAGE];
                self.raw[AREA_STAGE] = 0;
                (2..=5).contains(&stage).then(|| Request {
                    queue: QUEUE_INTRO_AREA,
                    words: vec![0x20, [1, 2, 4, 4][usize::from(stage) - 2], 0x20],
                    vtable: Some(VTABLE_INTRO_AREA),
                })
            }
            k if CAREER_KINDS.iter().any(|c| c.0 == k) => {
                let (_, mask, kind_type) = *CAREER_KINDS.iter().find(|c| c.0 == k).unwrap();
                career(mask, kind_type)
            }
            13 => {
                self.raw[DVD_PENDING] = 0;
                Some(Request {
                    queue: QUEUE_DVD,
                    words: vec![1, 0x400, mask_of(&DVD_MASKS, argument, DVD_DEFAULT), 1],
                    vtable: None,
                })
            }
            14 => Some(Request {
                queue: QUEUE_MAGAZINE,
                words: vec![
                    1,
                    0x200,
                    mask_of(&MAGAZINE_MASKS, argument, MAGAZINE_DEFAULT),
                    1,
                ],
                vtable: None,
            }),
            15 => Some(Request {
                queue: QUEUE_DVD,
                words: vec![
                    1,
                    0x400,
                    RATING_MASKS
                        .get((argument & 255) as usize)
                        .copied()
                        .unwrap_or(0),
                    4,
                ],
                vtable: None,
            }),
            // Kind 5 once a career (`0x53E280`: `+8` set whether or not the
            // request went); kind 7 every time (`0x53E32C`).
            FIRST_STAGE_WIN if self.raw[SPEECH_SAID] == 0 => {
                self.raw[SPEECH_SAID] = 1;
                Some(Request {
                    queue: QUEUE_CAREER,
                    words: vec![1, FIRST_STAGE_MASK, SPEECH_TYPE],
                    vtable: Some(VTABLE_GENERIC),
                })
            }
            STAGE_END => Some(Request {
                queue: QUEUE_CAREER,
                words: vec![1, STAGE_END_MASK, SPEECH_TYPE],
                vtable: Some(VTABLE_GENERIC),
            }),
            _ => None,
        };
        Delivery {
            kind,
            argument,
            callback_sent: (request.is_some() || counted)
                && g.owner_present
                && g.handle_present
                && g.callbacks_enabled,
            request,
            opening_pending,
            second_pending: kind == 2,
            message: match kind {
                4 => Some(KIND_4_MESSAGE),
                6 => Some(KIND_6_MESSAGE),
                _ => None,
            },
        }
    }

    /// `0x54BD30` with `0x53E0B0`: the delta (32-bit wrapping) comes off
    /// every occupied row; the candidate starts at row 0, occupied or not,
    /// and only a strictly smaller signed delay replaces it; one row at
    /// most is delivered, when occupied, due, and the thread allows.
    pub fn step(&mut self, delta: u32, g: &Globals) -> Step {
        let mut candidate = 0;
        for i in 0..QUEUE_ROWS {
            let at = QUEUE + ROW_BYTES * i;
            if self.u32_at(at + 4) != 0 {
                let remaining = self.u32_at(at).wrapping_sub(delta);
                self.set_u32(at, remaining);
                if (remaining as i32) < self.row(candidate).delay {
                    candidate = i;
                }
            }
        }
        let allowed = permission(g);
        let row = self.row(candidate);
        let mut delivered = None;
        if row.kind != 0 && row.delay <= 0 && allowed {
            delivered = Some(self.dispatch(row.kind, row.argument, g));
            let at = QUEUE + ROW_BYTES * candidate;
            for k in 0..3 {
                self.set_u32(at + 4 * k, 0);
            }
        }
        Step {
            candidate,
            permission: allowed,
            delivered,
        }
    }

    /// `0x551070`: the clocks (the integer pairs always, `0` and
    /// `0x7FFFFFFF` initialising), then, for a positive career time, the
    /// timer branch: the delta steps the queue, and a pending rating-index
    /// request with the latch on, no DVD in flight and its index unmarked
    /// takes a slot (the enable byte is then spent).
    pub fn tick(
        &mut self,
        time: f32,
        counter_a: u32,
        counter_b: u32,
        g: &Globals,
        stage: i32,
    ) -> Tick {
        for (last, total, current) in [(0x108, 0x10C, counter_a), (0x118, 0x11C, counter_b)] {
            let mut old = self.u32_at(last);
            if old == 0 || old == 0x7FFF_FFFF {
                old = current;
            }
            self.set_u32(last, current);
            let sum = self.u32_at(total).wrapping_add(current).wrapping_sub(old);
            self.set_u32(total, sum);
        }
        let mut tick = Tick {
            delta: None,
            step: None,
            type15_slot: None,
            neighbourhood_called: time > 0.0 && stage >= 2,
        };
        if time > 0.0 {
            let current = time_word(time);
            let mut old = self.u32_at(0x110);
            if old == 0 || old == 0x7FFF_FFFF {
                old = current;
            }
            let delta = current.wrapping_sub(old);
            self.set_u32(0x110, current);
            let sum = self.u32_at(0x114).wrapping_add(delta);
            self.set_u32(0x114, sum);
            tick.delta = Some(delta as i32);
            tick.step = Some(self.step(delta, g));
            if self.raw[DVD_ENABLE] != 0 {
                let index = usize::from(self.raw[RATING_REQUEST]);
                let marked = self.raw.get(MARKS + index).copied().unwrap_or(0);
                if self.raw[ENABLE_LATCH] != 0
                    && self.raw[DVD_PENDING] == 0
                    && index != 0
                    && marked == 0
                {
                    tick.type15_slot = self.enqueue(TICKS_PER_SECOND as i32, 15, index as u32);
                    if let Some(mark) = self.raw.get_mut(MARKS + index) {
                        *mark = 1;
                    }
                    self.raw[RATING_REQUEST] = 0;
                }
                self.raw[DVD_ENABLE] = 0;
            }
        }
        tick
    }

    /// `0x511280`, a race prompt's Decline or Back (`0x499BB0`) and the
    /// event dialog's Cancel (`0x498F00`): whether the dialog's own line
    /// was said (`+0x27`), the latch cleared; the caller cuts it
    /// (`0x45B490`).
    pub fn dialog_cancelled(&mut self) -> bool {
        std::mem::take(&mut self.raw[REPLAY_CONSUMED]) != 0
    }

    /// `0x5251A0`: the replay of what is active. The consumed latch clears
    /// first. A resource sends its mask with flags 2 (a magazine's after the
    /// worker is waited for); a generic hash sends its bits once, its flag
    /// consumed whether or not a callback is there.
    pub fn replay(
        &mut self,
        resource: Option<&Resource>,
        generic: Option<u32>,
        g: &Globals,
        objective_present: bool,
    ) -> Replay {
        self.replay_of(
            resource.map(|r| (r.kind, r.key)),
            generic,
            g,
            objective_present,
        )
    }

    /// [`Manager::replay`] of a resource's type and key.
    pub fn replay_of(
        &mut self,
        resource: Option<(u8, u32)>,
        generic: Option<u32>,
        g: &Globals,
        objective_present: bool,
    ) -> Replay {
        self.raw[REPLAY_CONSUMED] = 0;
        let mut request = None;
        if objective_present {
            if let Some(hash) = generic {
                if let Some(&(_, flag, bits, mode)) =
                    GENERIC_REPLAYS.iter().find(|(h, ..)| *h == hash)
                {
                    if self.raw[flag] == 0 {
                        self.raw[flag] = 1;
                        self.raw[REPLAY_CONSUMED] = 1;
                        request = Some(Request {
                            queue: QUEUE_CAREER,
                            words: vec![1, bits, mode],
                            vtable: Some(VTABLE_GENERIC),
                        });
                    }
                }
            } else if let Some((kind, key)) = resource {
                match kind {
                    1 | 3 => {
                        request = Some(Request {
                            queue: QUEUE_MAGAZINE,
                            words: vec![
                                1,
                                0x200,
                                mask_of(&MAGAZINE_MASKS, key, MAGAZINE_DEFAULT),
                                2,
                            ],
                            vtable: None,
                        })
                    }
                    2 | 4 => {
                        request = Some(Request {
                            queue: QUEUE_DVD,
                            words: vec![1, 0x400, mask_of(&DVD_MASKS, key, DVD_DEFAULT), 2],
                            vtable: None,
                        })
                    }
                    _ => {}
                }
            }
        }
        let sent = request.is_some() && g.owner_present && g.handle_present && g.callbacks_enabled;
        Replay {
            request,
            callback_sent: sent,
            wait_for_worker: sent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    #[test]
    fn every_kind_sends_its_class_request() {
        let g = Globals::default();
        let mut m = Manager::default();
        let words = |m: &mut Manager, kind: u32| {
            let d = m.dispatch(kind, 0, &g);
            d.request.map(|r| (r.queue, r.words))
        };
        assert_eq!(
            words(&mut m, 2),
            Some((QUEUE_INTRO_EVENTS, vec![0x10, 0x40_0000, 8]))
        );
        assert_eq!(
            words(&mut m, 3),
            Some((QUEUE_INTRO_EVENTS, vec![0x10, 0x8000, 1]))
        );
        assert_eq!(
            words(&mut m, 4),
            Some((QUEUE_CAREER, vec![1, 0x2000, 0x20]))
        );
        assert_eq!(
            words(&mut m, 10),
            Some((QUEUE_CAREER, vec![1, 0x80_0000, 0x10]))
        );
        assert_eq!(
            words(&mut m, 11),
            Some((QUEUE_CAREER, vec![1, 0x2_0000, 0x20]))
        );
        assert_eq!(m.dispatch(4, 0, &g).message, Some(KIND_4_MESSAGE));
        assert_eq!(m.dispatch(6, 0, &g).message, Some(KIND_6_MESSAGE));
        assert!(m.dispatch(2, 0, &g).second_pending);
        // The opening count's lines, 1, 4 and 8; none past the third.
        let time: Vec<_> = (0..4).map(|_| words(&mut m, OPENING_KIND)).collect();
        assert_eq!(
            time,
            [
                Some((QUEUE_TIME, vec![4, 1])),
                Some((QUEUE_TIME, vec![4, 4])),
                Some((QUEUE_TIME, vec![4, 8])),
                None
            ]
        );
    }

    #[test]
    fn a_notice_says_once_an_hour_and_its_first_times_post() {
        let mut m = Manager::default();
        m.run_clock(4000);
        // The car lot's first time: its line and kind 4 a second on, then
        // the switch's own line, once within the hour.
        let first = m.notice(4);
        assert_eq!(
            first.request.map(|r| r.words),
            Some(vec![2, 1, 0x100_0000, 0x20])
        );
        assert_eq!(first.posted, [(4, Some(0))]);
        assert_eq!(m.row(0).delay, NOTICE_FIRST_DELAY);
        let again = m.notice(4);
        assert_eq!(
            again.request.map(|r| (r.queue, r.words)),
            Some((QUEUE_FE_SCREEN, vec![2, 1, 0x20, 0x20]))
        );
        assert!(m.notice(4).held);
        m.run_clock(NOTICE_WINDOW);
        assert!(m.notice(4).held, "the hour's last tick still holds");
        m.run_clock(1);
        assert!(m.notice(4).request.is_some());
        // The crib's first: 6 and 10 posted, then nothing ever said.
        let crib = m.notice(17);
        assert_eq!(crib.posted.iter().map(|p| p.0).collect::<Vec<_>>(), [6, 10]);
        assert_eq!(m.row(2).delay, NOTICE_KIND_10_DELAY);
        let later = m.notice(17);
        assert_eq!((later.request, later.held), (None, false));
        // Code 1's first mask, then its repeat's once the hour is past.
        assert_eq!(m.notice(1).request.map(|r| r.words[2]), Some(0x80_0000));
        m.run_clock(NOTICE_WINDOW + 1);
        assert_eq!(m.notice(1).request.map(|r| r.words[2]), Some(1));
        // The dyno's codes.
        let dyno = m.notice(TUNING_NOTICES[3]);
        assert_eq!(
            dyno.request.map(|r| (r.queue, r.words)),
            Some((QUEUE_FE_DYNOSHOP, vec![2, 0x20, 0x40, 0x10]))
        );
    }

    #[test]
    fn a_district_line_waits_five_minutes_and_names_the_event_s() {
        const JACKSON: u32 = 0x5755_251F;
        const STADIUM: u32 = 0x31AB_5422;
        let mut m = Manager::default();
        let never = || -> Option<u32> { panic!("no draw before the gap") };
        // The first district starts the gap; a change inside it draws
        // nothing.
        assert_eq!(m.district_entered(JACKSON, true, never, || false), None);
        m.run_career_clock(DISTRICT_GAP - 1);
        assert_eq!(m.district_entered(STADIUM, true, never, || false), None);
        m.run_career_clock(1);
        // Past it: the event in the district the car is in says nothing.
        assert_eq!(
            m.district_entered(JACKSON, true, || Some(JACKSON), || false),
            None
        );
        let line = m.district_entered(STADIUM, true, || Some(JACKSON), || true);
        assert_eq!(
            line.map(|r| (r.queue, r.words)),
            Some((QUEUE_INTRO_EVENTS, vec![0x10, 0x20_0000, 0x10]))
        );
        // Said: the gap again.
        assert_eq!(m.district_entered(JACKSON, true, never, || false), None);
        // The thread busy: the change is spent, nothing drawn.
        m.run_career_clock(DISTRICT_GAP);
        assert_eq!(m.district_entered(STADIUM, false, never, || false), None);
        assert_eq!(m.u32_at(DISTRICT_LAST), STADIUM);
    }

    /// The shoot's camera screen speaks once a career (`+0xA6`).
    #[test]
    fn the_showcase_speaks_once() {
        let mut m = Manager::default();
        assert_eq!(m.showcase_shown(), Some(SHOWCASE_MASK));
        assert_eq!(m.showcase_shown(), None);
        assert_eq!(m.raw[SHOWCASE_SAID], 1);
    }

    #[test]
    fn the_first_outrun_then_the_drawn_lines() {
        let mut m = Manager::default();
        let mut draws = vec![3, 1];
        let mut draw = |n: u32| {
            let d = draws.remove(0);
            assert!(d < n);
            d
        };
        assert_eq!(m.outrun_begun(&mut draw).words, [8, 0x20, 0x200]);
        assert_eq!(m.outrun_ended(false, &mut draw).words, [8, 0x80, 0x200]);
        // Then the start draws its word (3: 8), the end its own (1: won 0x10).
        assert_eq!(m.outrun_begun(&mut draw).words, [8, 1, 8]);
        assert_eq!(m.outrun_ended(true, &mut draw).words, [8, 0x10, 8]);
        assert_eq!(m.outrun_begun(&mut |_| 4).words, [8, 1, 0x200]);
        assert_eq!(m.outrun_ended(false, &mut |_| 0).words, [8, 4, 0x200]);
    }

    /// The crib's notice mutes the performance, body and specialties
    /// screens while no other shop is entered: in the crib, by its door
    /// (type 0) or with none.
    #[test]
    fn the_crib_mutes_three_screens() {
        use crate::objective_progress::{notice, EnableGate};
        let mut m = Manager::default();
        let (e, _) = notice(&mut m, 17, &EnableGate::career(0, None));
        assert_eq!(e.special_shop_latch, 1);
        let crib = EnableGate::career(e.special_shop_latch, Some((0, 0xC3B1)));
        for code in [1, 2, 18] {
            let (e, n) = notice(&mut m, code, &crib);
            assert_eq!((e.effective, n.request), (17, None), "code {code}");
            assert_eq!(e.special_shop_latch, 1);
        }
        let latched = EnableGate::career(e.special_shop_latch, None);
        for code in [1, 2, 18] {
            let (e, n) = notice(&mut m, code, &latched);
            assert_eq!((e.effective, n.request), (17, None), "code {code}");
        }
        assert_eq!(
            notice(&mut m, 15, &latched).1.request.map(|r| r.words[2]),
            Some(0x4_0000)
        );
        // Not on Career: nothing.
        assert_eq!(
            notice(&mut m, 15, &EnableGate::default()).1,
            Notice::default()
        );
    }

    /// The next shop's door clears the crib's latch (`0x524410` to
    /// `0x524421`): its screen says its line again, and Megalow's
    /// performance screen its own (`0x524428` to `0x524434`).
    #[test]
    fn a_shop_after_the_crib_says_its_line() {
        use crate::objective_progress::{notice, EnableGate, SPECIAL_SHOP};
        let mut m = Manager::default();
        m.run_clock(TICKS_PER_SECOND);
        // Performance is type 3, Body 2, Specialties 5 (`+0x50`).
        for (code, kind, mask) in [(1, 3, 0x80_0000), (2, 2, 0x8), (18, 5, 0x200_0000)] {
            let latch = notice(&mut m, 17, &EnableGate::career(0, None)).0;
            let gate = EnableGate::career(latch.special_shop_latch, Some((kind, 0x1234)));
            let (e, n) = notice(&mut m, code, &gate);
            assert_eq!((e.effective, e.special_shop_latch), (code, 0));
            assert_eq!(n.request.map(|r| r.words), Some(vec![2, 1, mask, 0x20]));
        }
        // Megalow's line is its own notice, with an hour of its own: said
        // though a performance shop's was just now.
        let megalow = EnableGate::career(1, Some((3, SPECIAL_SHOP)));
        let (e, n) = notice(&mut m, 1, &megalow);
        assert_eq!((e.effective, e.special_shop_latch), (0, 0));
        assert_eq!(
            n.request.map(|r| r.words),
            Some(vec![2, 1, 0x40_0000, 0x20])
        );
        let (_, again) = notice(&mut m, 1, &megalow);
        assert!(again.held && again.request.is_none());
    }

    #[test]
    fn dday_and_the_advance_post_their_lines() {
        let g = Globals::default();
        let mut m = Manager::default();
        // A selected posts, its end and B nothing (`0x5410E0`, `0x541420`,
        // `0x54CAF0`).
        assert_eq!(m.event_end(crate::career_dday::EVENT_A), None);
        assert!(
            m.rows().iter().all(|row| row.kind == 0),
            "A's end posts nothing"
        );
        assert!(m.event_selected(crate::career_dday::EVENT_B).is_empty());
        assert!(m.event_selected(0x1234).is_empty());
        assert_eq!(
            m.event_selected(crate::career_dday::EVENT_A),
            [Some(0), Some(1)]
        );
        assert!(
            m.event_selected(crate::career_dday::EVENT_A).is_empty(),
            "both rows held"
        );
        assert_eq!((m.row(0).kind, m.row(0).delay), (2, 60_000));
        assert_eq!((m.row(1).kind, m.row(1).delay), (3, 160_000));
        // The advance posts once while 0x863661 is 0; its delivery says
        // stage 2's line and clears it.
        let mut a = Manager::default();
        assert_eq!(a.stage_advanced(2), Some(0));
        assert_eq!(a.stage_advanced(3), None);
        let d = a.dispatch(AREA_KIND, 0, &g);
        assert_eq!(d.request.map(|r| r.words), Some(vec![0x20, 2, 0x20]));
        assert_eq!(a.raw[AREA_STAGE], 0);
        // Stage 1 says nothing, but the post still happened.
        let mut b = Manager::default();
        assert_eq!(b.stage_advanced(1), Some(0));
        assert_eq!(b.dispatch(AREA_KIND, 0, &g).request, None);
    }

    #[test]
    fn the_queue_laws() {
        // A tie at zero is delivered by the earlier row, one a tick.
        let mut m = Manager::default();
        m.enqueue(4000, 14, 1);
        m.enqueue(4000, 13, 2);
        let g = Globals::default();
        let step = m.step(4000, &g);
        assert_eq!(step.candidate, 0);
        assert!(step.delivered.is_some());
        assert_eq!(m.row(1).kind, 13);
        // The unsigned wrap: a delay past zero reads negative and is due.
        let mut m = Manager::default();
        m.enqueue(i32::MIN + 4000, 14, 1);
        assert!(m.step(1, &g).delivered.is_some());
        // The manager is 400 bytes and its queue ends where the clocks begin.
        assert_eq!(Manager::default().raw.len(), SIZE);
        assert_eq!(QUEUE + QUEUE_ROWS * ROW_BYTES, 0x108);
    }

    /// The three hashes `0x5242C0` compares are stage 0's opening races, by
    /// their names in `GLOBALB.BUN`.
    #[test]
    fn the_opening_races_are_stage_0s_three() {
        let Some(cat) = std::fs::read(GLOBALB)
            .ok()
            .and_then(|bytes| crate::career::Catalogue::parse(&bytes))
        else {
            return;
        };
        let names: Vec<&str> = OPENING_RACES
            .iter()
            .map(|&hash| cat.event_by_hash(hash).unwrap().name.as_str())
            .collect();
        assert_eq!(
            names,
            ["STAGE_0_CIRCUIT_0", "STAGE_0_CIRCUIT_1", "STAGE_0_SPRINT_0"]
        );
        for hash in OPENING_RACES {
            assert_eq!(cat.event_by_hash(hash).unwrap().stage, 0);
        }
        assert_eq!(
            cat.event_by_hash(crate::career_dday::EVENT_A).unwrap().name,
            "DDAY_EVENT_A"
        );
        // `0x5242C0`'s delay: one second of the frames' ticks.
        assert_eq!(time_word(1.0) as i32, OPENING_DELAY);
    }

    /// Three opening races' ends, won or lost, a second of free roam each,
    /// set the flag on the third delivery; one kind 1 row at a time; at 3
    /// nothing counts and no callback goes.
    #[test]
    fn the_third_opening_race_sets_the_flag() {
        let g = Globals::default();
        let mut m = Manager::default();
        assert_eq!(m.event_end(OPENING_RACES[0]), Some(0));
        assert_eq!(
            m.row(0),
            Row {
                delay: 4000,
                kind: OPENING_KIND,
                argument: 0
            }
        );
        // A second end while the first waits posts nothing (`0x5242F0`).
        assert_eq!(m.event_end(OPENING_RACES[1]), None);
        assert!(m.step(3999, &g).delivered.is_none());
        let first = m.step(1, &g).delivered.unwrap();
        assert_eq!((first.kind, m.opening_count()), (OPENING_KIND, 1));
        assert!(!first.opening_pending && first.callback_sent);
        assert_eq!(
            first.request.map(|r| r.words),
            Some(vec![4, 1]),
            "Time's first"
        );
        assert_eq!(m.row(0).kind, 0);
        for (race, count) in [(OPENING_RACES[2], 2), (OPENING_RACES[1], 3)] {
            m.event_end(race);
            let delivered = m.step(4000, &g).delivered.unwrap();
            assert_eq!(m.opening_count(), count);
            assert_eq!(delivered.opening_pending, count == OPENING_DONE);
        }
        // A fourth: delivered, but the count holds and nothing is sent.
        m.event_end(OPENING_RACES[0]);
        let after = m.step(4000, &g).delivered.unwrap();
        assert_eq!(m.opening_count(), 3);
        assert!(!after.opening_pending && !after.callback_sent);
        // Another race's end posts nothing.
        assert_eq!(m.event_end(0x1234_5678), None);
        assert!(m.rows().iter().all(|row| row.kind == 0));
        // A count the case does not know only sends the callback.
        m.set_u32(OPENING_COUNT, 7);
        let odd = m.dispatch(OPENING_KIND, 0, &g);
        assert!(!odd.opening_pending && odd.callback_sent);
        assert_eq!(m.opening_count(), 7);
        // No career thread: the row goes, no callback.
        let mut m = Manager::default();
        m.event_end(OPENING_RACES[0]);
        let alone = Globals {
            owner_present: false,
            ..Globals::default()
        };
        let delivered = m.step(4000, &alone).delivered.unwrap();
        assert!(!delivered.callback_sent);
        assert_eq!(m.opening_count(), 1);
    }

    /// `DDAY_EVENT_A` sets the count to 3 and `+1`, so the opening races
    /// after it never set the flag.
    #[test]
    fn dday_a_ends_the_count() {
        let g = Globals::default();
        let mut m = Manager::default();
        m.event_end(OPENING_RACES[0]);
        m.step(4000, &g);
        assert_eq!(m.event_end(crate::career_dday::EVENT_A), None);
        assert_eq!((m.opening_count(), m.raw[OPENING_SET]), (3, 1));
        for race in OPENING_RACES {
            m.event_end(race);
            assert!(!m.step(4000, &g).delivered.unwrap().opening_pending);
        }
        assert_eq!(m.opening_count(), 3);
        // B posts nothing and leaves the count.
        assert_eq!(m.event_end(crate::career_dday::EVENT_B), None);
        assert_eq!(m.opening_count(), 3);
    }

    /// An older save's races won, in their order, give the count and the
    /// flag: three before A set it, A first or between does not.
    #[test]
    fn an_older_save_replays_its_wins() {
        let a = crate::career_dday::EVENT_A;
        let [r0, r1, r2] = OPENING_RACES;
        for (won, flag, count, set) in [
            (vec![], false, 0, 0),
            (vec![r0, 0x1111_1111, r1], false, 2, 0),
            (vec![r0, r1, r2], true, 3, 0),
            (vec![r2, r0, r1, a], true, 3, 1),
            (vec![a, r0, r1, r2], false, 3, 1),
            (vec![r0, a, r1, r2], false, 3, 1),
        ] {
            let mut m = Manager::default();
            assert_eq!(m.replay_opening(&won), flag, "{won:X?}");
            assert_eq!((m.opening_count(), m.raw[OPENING_SET]), (count, set));
            // Nothing is queued by the replay.
            assert!(m.rows().iter().all(|row| row.kind == 0));
        }
    }
}

#[cfg(test)]
mod tail_tests {
    use super::*;

    #[test]
    fn the_tail_posts_the_careers_lines() {
        let mut m = Manager::default();
        assert_eq!(m.event_tail(3, 1, false, true), [Some(0), None]);
        assert_eq!(
            m.row(0),
            Row {
                delay: 4000,
                kind: 5,
                argument: 0
            }
        );
        let mut m = Manager::default();
        m.raw[SPEECH_SAID] = 1;
        assert_eq!(m.event_tail(3, 1, false, true), [None, None]);
        let mut m = Manager::default();
        assert_eq!(m.event_tail(3, 1, false, false), [None, None]);
        assert_eq!(m.event_tail(0, 1, false, true), [None, None]);
        assert_eq!(m.event_tail(3, 2, true, true), [None, Some(0)]);
        assert_eq!(m.row(0).kind, 7);
        let mut m = Manager::default();
        assert_eq!(m.event_tail(3, 5, true, true), [None, None]);
        for _ in 0..QUEUE_ROWS {
            m.enqueue(9, 14, 0);
        }
        assert_eq!(m.event_tail(3, 1, true, true), [None, None]);

        let g = Globals {
            owner_present: false,
            ..Globals::default()
        };
        let mut m = Manager::default();
        let first = m.dispatch(5, 0, &g);
        let request = first.request.expect("kind 5's line");
        assert_eq!(request.words, [1, 1, 0x20]);
        assert_eq!(
            (request.queue, request.vtable),
            (QUEUE_CAREER, Some(VTABLE_GENERIC))
        );
        assert_eq!(m.raw[SPEECH_SAID], 1);
        assert!(m.dispatch(5, 0, &g).request.is_none());
        for _ in 0..2 {
            assert_eq!(m.dispatch(7, 0, &g).request.unwrap().words, [1, 0x40, 0x20]);
        }

        let mut m = Manager::default();
        m.enqueue(10, 5, 0);
        assert!(!m.latch_first_stage());
        let mut m = Manager::default();
        assert!(m.latch_first_stage());
        assert!(!m.latch_first_stage());

        let mut m = Manager::default();
        m.enqueue(0, 7, 0);
        let busy = Globals {
            owner_present: true,
            handle_present: true,
            control_byte_5d: 0,
            query_count: 1,
            query_id: 0,
            queried_state: 2,
            ..Globals::default()
        };
        assert!(m.step(1, &busy).delivered.is_none());
        assert_eq!(m.step(1, &g).delivered.map(|d| d.kind), Some(7));
    }
}
