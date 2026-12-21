//! The career's speech (groups 36 C and 41 B,
//! `tools/research-push/plan/`): Rachel's lines, the CSIS class "Career"
//! (channel `0x82C6AC`, descriptor `0x7ED0DC`: set `0x721E`, id `0x6F8B`)
//! of the speech set `speech/UG2_Speech` in `SDATA/sdat.viv`.
//!
//! - **The request** (`0x510ED0`, `0x46D150(1, mask, 0x20)`): the three
//!   words `[1, mask, 0x20]` posted to the class; a request only while the
//!   speech thread holds none (`+0x44`, `0x46D1AB`).
//! - **The phrase**: the event `0x6F8B721E` in `UG2_Speech.evt`, one rule and
//!   one phrase, bank 39 with the descriptors `(0x3F, 1)`, `(0x7FFFFFFF, 2)`
//!   and `(0x3FF, 3)`; its 47 entries carry the bits `[0, b, 5]`, so a mask
//!   picks the entries of its bit: the first stage-1 win's 1 (11 to 13), a
//!   stage's end race's 0x40 (30 to 37), the first night's 0x800, 2 and
//!   0x10000000 (38, 10 and 20). Every stream is MicroTalk
//!   ([`crate::microtalk`]).
//! - **The one slot** ([`Slot`], the thread's `+0x34`): a line loading or
//!   playing is not ready (`0x46C790`, `0x45A550`), which the tutorial's
//!   readiness (`0x5259F0`) and the objective queue's gate (`0x54BDA7`) both
//!   wait on. The original's 1 s drop (`0x47B8E0`, `0x784250`) runs from the
//!   ask to the speech engine's pick (`+0x5C`, `0x48407F`), which the port
//!   makes at the ask, so the read and the decode have no limit.
//!
//! - **The other classes** ([`CLASSES`], the descriptors `0x7ED0DC` to
//!   `0x7ED12C`, each its own channel and sender `0x46D150` to
//!   `0x46D580`): Career_Magazine and Career_Dvd (`[1, 0x200 or 0x400,
//!   mask, flags]`), Outrun, Time (`[4, n]`), FE_Screen (`[2, 1, mask,
//!   type]`), FE_OptionScreen, Intro_Area (`[0x20, n, 0x20]`), Intro_Events
//!   (`[0x10, mask, n]`) and FE_Dynoshop (`[2, 0x20, mask, type]`), every
//!   one a phrase of its own bank in the same set, on the same thread and
//!   slot; the Outrun's of five ([`outrun_voice`]). 857 lines in all, the
//!   Career's 47 and the Outrun's 599 among them.
//! - **The Outrun's five banks** (`0x46D2D0`, `0x737030`, `0x735C30`): its
//!   sender adds a fourth word to `[8, a, b]` by the third, and its phrase
//!   (mode 1, `+2` = 4) plays from the bank of id 40 whose sub id is that
//!   word: 135, 111, 118, 123 and 112 lines, each answering its own `b`.
//!
//! - **The cut** (`0x45B490`, [`Slot::cut`]): a screen's notice
//!   (`0x5243D0`, every code), the event dialog's line (`0x5251A0`, the
//!   opening races' and the magazines' and DVDs') and the outrun's start
//!   and end (`0x511000`, `0x5110C0`) first stop the thread's stream where
//!   it stands (`0x7227CB` on `+0x34`), then post theirs: the new line
//!   plays over the old one's end. Every other request asked while a
//!   line plays queues behind it ([`Ask::Behind`], [`Behind`]): the
//!   playing line's request was freed as it started (`0x45AD40`), the
//!   new one is picked at once (`0x47BA5A`, `0x736D60`) and goes on the
//!   stream's queue (`0x484060`, `0x7226C9`); one asked while a line
//!   loads finds the request held and is refused (`0x46D1AB`).
//!
//! - **The pick** (`0x738860`, `nis_audio::Picker`): among a request's
//!   candidates, avoiding the last `min(n / 2, 10)` drawn from the same
//!   bank, through the engine's one ring of 32, the effects' and intros'
//!   draws (`nis_audio::Effects`) in it too ([`nis_audio::History`]); a
//!   request the slot refuses draws nothing (the sender posts none).
//!
//! Ours: the random generator (as `nis_audio`'s), [`ALIVE_LIMIT`] and the
//! [`Gate`].

use crate::nis_audio;
use crate::objective_queue::Globals;

/// The set under the archive.
pub const SET: &str = "speech/UG2_Speech";
/// The Career class's event.
pub const CAREER: u32 = 0x6F8B_721E;
pub const MAGAZINE: u32 = 0x6770_721E;
pub const DVD: u32 = 0x2C0E_721E;
pub const OUTRUN: u32 = 0x10FB_721E;
pub const TIME: u32 = 0x348F_721E;
pub const FE_SCREEN: u32 = 0x180D_721E;
pub const FE_OPTION_SCREEN: u32 = 0x6655_721E;
pub const INTRO_AREA: u32 = 0x1BB3_721E;
pub const INTRO_EVENTS: u32 = 0x356D_721E;
pub const FE_DYNOSHOP: u32 = 0x5A09_721E;
/// The speech set's classes (`0x7ED0DC`..`0x7ED12C`): each one's event,
/// its name, and the channel its sender posts to.
pub const CLASSES: [(u32, &str, u32); 10] = [
    (CAREER, "Career", 0x0082_C6AC),
    (MAGAZINE, "Career_Magazine", 0x0082_C560),
    (DVD, "Career_Dvd", 0x0082_C588),
    (OUTRUN, "Outrun", 0x0082_C650),
    (TIME, "Time", 0x0082_C5B8),
    (FE_SCREEN, "FE_Screen", 0x0082_C658),
    // Registered (`0x4587A0`) but sent by nothing in the executable.
    (FE_OPTION_SCREEN, "FE_OptionScreen", 0),
    (INTRO_AREA, "Intro_Area", 0x0082_C580),
    (INTRO_EVENTS, "Intro_Events", 0x0082_C5C0),
    (FE_DYNOSHOP, "FE_Dynoshop", 0x0082_C640),
];

/// The class a channel's requests go to.
pub fn class_of_channel(channel: u32) -> Option<u32> {
    CLASSES
        .iter()
        .find(|c| c.2 != 0 && c.2 == channel)
        .map(|c| c.0)
}

/// A class's name.
pub fn class_name(event: u32) -> &'static str {
    CLASSES.iter().find(|c| c.0 == event).map_or("?", |c| c.1)
}
/// The request's third word (`0x46D150`'s `0x20`).
pub const TYPE: u32 = crate::career_tutorial::SPEECH_TYPE;
/// The career line's handle on the effects' bus, its own (ours: sharing
/// `nis_audio::HANDLE` would let an intro's speech or the blown engine cut
/// it off).
pub const HANDLE: u32 = 0xFFFF_FF01;
/// A decoded line handed to the bus and never taken frees the slot after
/// this (ours: the bus's alive lags a tick).
pub const ALIVE_LIMIT: f32 = 1.0;

/// The words a mask's request posts.
pub fn message(mask: u32) -> [u32; 3] {
    [1, mask, TYPE]
}

/// The Outrun sender's fourth word (`0x46D2D0`), by the third: 4 to 2, 1 to
/// 3, 8 to 4, `0x200` to 5, any other (2) to 1; the sub id of the bank its
/// line plays from.
pub fn outrun_voice(b: u32) -> u32 {
    match b {
        4 => 2,
        1 => 3,
        8 => 4,
        0x200 => 5,
        _ => 1,
    }
}

/// The words a class's sender posts for the request `words`: the Outrun's
/// with its fourth ([`outrun_voice`]); every other sender's as given.
pub fn sent_words(event: u32, words: &[u32]) -> Vec<u32> {
    let mut sent = words.to_vec();
    if event == OUTRUN && sent.len() == 3 {
        sent.push(outrun_voice(sent[2]));
    }
    sent
}

/// One class's phrase and the banks of its id.
struct Class {
    event: u32,
    phrase: nis_audio::Phrase,
    banks: Vec<nis_audio::Bank>,
    big: u64,
}

impl Class {
    /// The bank a request plays from (`0x737030`).
    fn bank(&self, words: &[u32]) -> Option<&nis_audio::Bank> {
        nis_audio::bank_for(&self.banks, &self.phrase, words)
    }

    /// An entry's place in the archive: its offset, size and entry.
    fn place(&self, bank: &nis_audio::Bank, entry: usize) -> Option<(u64, u32, usize)> {
        let e = bank.entries.get(entry)?;
        Some((
            self.big + u64::from(bank.base) + u64::from(e.start),
            e.end - e.start,
            entry,
        ))
    }
}

/// The speech set's classes, each its phrase and bank.
pub struct Speech {
    pub path: String,
    classes: Vec<Class>,
    /// The engine's one pick history, `nis_audio`'s too.
    history: nis_audio::History,
}

impl Speech {
    /// Reads the archive's directory and the set's event and index.
    pub fn open(path: &str, history: nis_audio::History) -> Result<Speech, String> {
        let mut file = std::fs::File::open(path).map_err(|error| format!("{path}: {error}"))?;
        let entries = nis_audio::directory(&mut file).ok_or("not a BIG4 archive")?;
        let mut read = |name: &str| {
            let entry = nis_audio::find(&entries, name).ok_or(format!("no {name}"))?;
            nis_audio::read_entry(&mut file, entry, 0, entry.size).ok_or(format!("{name} unread"))
        };
        let evt = read(&format!("{SET}.evt"))?;
        let idx = read(&format!("{SET}.idx"))?;
        let big = nis_audio::find(&entries, &format!("{SET}.big"))
            .ok_or(format!("no {SET}.big"))?
            .clone();
        let banks = nis_audio::banks(&idx).ok_or("UG2_Speech.idx unread")?;
        let mut classes = Vec::new();
        for &(event, name, _) in &CLASSES {
            let phrase = nis_audio::phrase(&evt, event).ok_or(format!("no {name} phrase"))?;
            let banks: Vec<nis_audio::Bank> = banks
                .iter()
                .filter(|bank| bank.id == phrase.bank)
                .cloned()
                .collect();
            if banks.is_empty() {
                return Err(format!("{name}: no bank {}", phrase.bank));
            }
            classes.push(Class {
                event,
                phrase,
                banks,
                big: u64::from(big.offset),
            });
        }
        Ok(Speech {
            path: path.to_string(),
            classes,
            history,
        })
    }

    fn class(&self, event: u32) -> Option<&Class> {
        self.classes.iter().find(|c| c.event == event)
    }

    /// The Career class's phrase.
    pub fn phrase(&self) -> &nis_audio::Phrase {
        &self.classes[0].phrase
    }

    /// A class's entry count, over all its banks.
    pub fn entries(&self, event: u32) -> usize {
        self.class(event)
            .map_or(0, |c| c.banks.iter().map(|b| b.entries.len()).sum())
    }

    /// A class's banks, as (sub id, entry count).
    pub fn banks(&self, event: u32) -> Vec<(u16, usize)> {
        self.class(event).map_or_else(Vec::new, |c| {
            c.banks.iter().map(|b| (b.sub, b.entries.len())).collect()
        })
    }

    /// The entries a mask's Career request matches, in bank order.
    pub fn candidates(&self, mask: u32) -> Vec<usize> {
        self.candidates_of(CAREER, &message(mask))
    }

    /// The entries a class's request `words` match, in bank order, of the
    /// bank its sender's words choose ([`sent_words`]).
    pub fn candidates_of(&self, event: u32, words: &[u32]) -> Vec<usize> {
        let words = sent_words(event, words);
        self.class(event)
            .and_then(|c| Some((c.bank(&words)?, c)))
            .map_or_else(Vec::new, |(bank, c)| {
                nis_audio::candidates(bank, &c.phrase, &words)
            })
    }

    /// A Career entry's place in the archive: its offset, size and entry.
    pub fn place(&self, entry: usize) -> Option<(u64, u32, usize)> {
        let c = self.class(CAREER)?;
        c.place(c.banks.first()?, entry)
    }

    /// A class's entry's place in the archive, in the bank the request
    /// `words` plays from.
    pub fn place_of(&self, event: u32, words: &[u32], entry: usize) -> Option<(u64, u32, usize)> {
        let c = self.class(event)?;
        c.place(c.bank(&sent_words(event, words))?, entry)
    }

    /// One of a mask's Career entries picked; none is an error, with no
    /// fallback.
    pub fn pick(&mut self, mask: u32) -> Result<(u64, u32, usize), String> {
        self.pick_of(CAREER, &message(mask))
    }

    /// One of a class's request's entries picked, through the history
    /// under its bank's key (`nis_audio::Picker`).
    pub fn pick_of(&mut self, event: u32, words: &[u32]) -> Result<(u64, u32, usize), String> {
        let sent = sent_words(event, words);
        let found = self.class(event).and_then(|c| {
            let bank = c.bank(&sent)?;
            let list = nis_audio::candidates(bank, &c.phrase, &sent);
            (!list.is_empty()).then_some((c, bank, list))
        });
        let Some((class, bank, list)) = found else {
            return Err(format!(
                "{} {}: no candidates",
                class_name(event),
                words_text(words)
            ));
        };
        let entry = list[self.history.pick(list.len(), bank.key())];
        class
            .place(bank, entry)
            .ok_or(format!("entry {entry} unplaced"))
    }
}

/// A request's words as the run log writes them.
pub fn words_text(words: &[u32]) -> String {
    let words: Vec<String> = words.iter().map(|w| format!("0x{w:X}")).collect();
    format!("[{}]", words.join(", "))
}

/// The speech thread's one stream slot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Slot {
    #[default]
    Idle,
    /// Picked and being read and decoded.
    Loading,
    /// Handed to the bus at `at`.
    Sent {
        at: f32,
    },
    Playing,
    /// Playing, with a line asked behind it this frame and not yet handed
    /// to the queue ([`Behind`]): the request still held (`+0x44`), so a
    /// second ask is refused (`0x46D1AB`).
    Queued,
}

impl Slot {
    /// A line picked (`0x484060`'s start): Idle to Loading. Refused while
    /// the slot holds one (`0x46D150` makes no request then).
    pub fn ask(&mut self) -> bool {
        if *self != Slot::Idle {
            return false;
        }
        *self = Slot::Loading;
        true
    }

    /// The decoded line handed to the bus.
    pub fn sent(&mut self, now: f32) {
        if *self == Slot::Loading {
            *self = Slot::Sent { at: now };
        }
    }

    /// The read or the decode failed.
    pub fn failed(&mut self) {
        *self = Slot::Idle;
    }

    /// A frame: `alive` is the bus's word for the line's handle.
    pub fn tick(&mut self, now: f32, alive: bool) {
        *self = match *self {
            Slot::Sent { .. } if alive => Slot::Playing,
            Slot::Sent { at } if now - at >= ALIVE_LIMIT => Slot::Idle,
            Slot::Playing | Slot::Queued if !alive => Slot::Idle,
            Slot::Queued => Slot::Playing,
            slot => slot,
        };
    }

    pub fn busy(&self) -> bool {
        *self != Slot::Idle
    }

    /// The cut (`0x45B490`): the line loading or playing stopped where it
    /// stands, the slot idle; whether there was one to stop.
    pub fn cut(&mut self) -> bool {
        let held = self.busy();
        *self = Slot::Idle;
        held
    }

    /// The speech thread as the queue's and the tutorial's `0x46D100` read
    /// it; `present` is the career speech opened with the bus running.
    pub fn globals(&self, present: bool) -> Globals {
        let base = Globals::default();
        if !present {
            return Globals {
                owner_present: false,
                ..base
            };
        }
        match self {
            Slot::Idle => Globals {
                query_count: 0,
                control_byte_5d: 0,
                ..base
            },
            Slot::Loading | Slot::Sent { .. } => Globals {
                query_count: 1,
                query_id: 0,
                queried_state: 1,
                control_byte_5d: 0,
                ..base
            },
            Slot::Playing | Slot::Queued => Globals {
                query_count: 1,
                query_id: 0,
                queried_state: 2,
                control_byte_5d: 0,
                ..base
            },
        }
    }
}

/// What a request finds the speech thread doing (the senders `0x46D150` to
/// `0x46D580`, the thread's update `0x47B990`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Idle: the line is taken.
    Now,
    /// A line playing: its request was freed as it started (`0x45AD40`,
    /// through every request's callback `0x45B480`: the stream's time,
    /// `0x722ECE`'s third word, is past 0), so the sender makes a new
    /// one, the update asks the engine at once (`0x47BA5A..0x47BA7B`,
    /// `0x736D60`) and the line goes on the thread's stream behind the one
    /// playing (`0x484060`, `0x7226C9`): it plays at that one's end.
    Behind,
    /// A line asked and not yet started holds the request (`+0x44`): no
    /// request is made (`0x46D1AB`).
    Refused,
}

impl Slot {
    /// [`Ask`] for a request now.
    pub fn answer(&self) -> Ask {
        match self {
            Slot::Idle => Ask::Now,
            Slot::Playing => Ask::Behind,
            Slot::Loading | Slot::Sent { .. } | Slot::Queued => Ask::Refused,
        }
    }

    /// A line asked behind the one playing ([`Ask::Behind`]): Playing to
    /// Queued until the frame's tick.
    pub fn behind(&mut self) -> bool {
        if *self != Slot::Playing {
            return false;
        }
        *self = Slot::Queued;
        true
    }
}

/// The lines queued behind the one playing ([`Ask::Behind`]), each with the
/// [`Gate`] generation it was queued under: a cut (`0x45B490`, `0x7227CB`
/// empties the stream's queue) drops them.
#[derive(Debug)]
pub struct Behind<T> {
    lines: std::collections::VecDeque<(u32, T)>,
}

impl<T> Default for Behind<T> {
    fn default() -> Self {
        Self {
            lines: std::collections::VecDeque::new(),
        }
    }
}

impl<T> Behind<T> {
    pub fn push(&mut self, generation: u32, line: T) {
        self.lines.push_back((generation, line));
    }

    /// Once the slot is idle, the oldest line queued under the `current`
    /// generation, and how many a cut dropped.
    pub fn next(&mut self, slot: &Slot, current: u32) -> (Option<T>, usize) {
        let before = self.lines.len();
        self.lines.retain(|(generation, _)| *generation == current);
        let dropped = before - self.lines.len();
        if *slot != Slot::Idle {
            return (None, dropped);
        }
        (self.lines.pop_front().map(|(_, line)| line), dropped)
    }
}

/// The lines' generation (ours): the port reads and decodes a line on a
/// thread that hands it to the bus itself, so a cut bumps the generation
/// under the lock that thread sends under, and a line cut while it loads
/// never starts.
#[derive(Clone, Debug, Default)]
pub struct Gate(std::sync::Arc<std::sync::Mutex<u32>>);

impl Gate {
    fn lock(&self) -> std::sync::MutexGuard<'_, u32> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The generation a line asked now belongs to.
    pub fn current(&self) -> u32 {
        *self.lock()
    }

    /// `send` run if `generation` is still the current one; whether it ran.
    pub fn send_if(&self, generation: u32, send: impl FnOnce()) -> bool {
        let current = self.lock();
        if *current != generation {
            return false;
        }
        send();
        true
    }

    /// A cut: the generation moved on and `stop` run under the same lock.
    pub fn cut(&self, stop: impl FnOnce()) {
        let mut current = self.lock();
        *current = current.wrapping_add(1);
        stop();
    }
}

#[cfg(test)]
mod tests {
    /// A request under a playing line queues behind it; one under a line
    /// not yet started is refused; a cut drops what queued.
    #[test]
    fn a_request_under_a_playing_line_queues_behind_it() {
        assert_eq!(Slot::Idle.answer(), Ask::Now);
        assert_eq!(Slot::Playing.answer(), Ask::Behind);
        assert_eq!(Slot::Loading.answer(), Ask::Refused);
        assert_eq!(Slot::Sent { at: 0.0 }.answer(), Ask::Refused);
        // One ask behind a playing line per frame; the tick hands it over.
        let mut slot = Slot::Playing;
        assert!(slot.behind());
        assert_eq!(slot.answer(), Ask::Refused);
        assert!(!slot.behind());
        slot.tick(1.0, true);
        assert_eq!(slot, Slot::Playing);
        assert_eq!(slot.answer(), Ask::Behind);
        let mut idle = Slot::Queued;
        idle.tick(1.0, false);
        assert_eq!(idle, Slot::Idle);
        // The queue plays in order once the slot is idle; a cut drops it.
        let mut behind = Behind::default();
        behind.push(3, "sponsor");
        behind.push(3, "showcase");
        assert_eq!(behind.next(&Slot::Playing, 3), (None, 0));
        assert_eq!(behind.next(&Slot::Idle, 3), (Some("sponsor"), 0));
        assert_eq!(behind.next(&Slot::Playing, 4), (None, 1));
        assert_eq!(behind.next(&Slot::Idle, 4), (None, 0));
    }

    use super::*;
    use crate::objective_queue::{permission, query_permission};

    /// A cut stops what loads or plays and leaves the slot to the next
    /// line; a line cut while it loads never reaches the bus.
    #[test]
    fn a_cut_stops_the_line_before() {
        let mut slot = Slot::Idle;
        assert!(!slot.cut(), "nothing to stop");
        for held in [Slot::Loading, Slot::Sent { at: 1.0 }, Slot::Playing] {
            slot = held;
            assert!(slot.cut());
            assert_eq!(slot, Slot::Idle);
            assert!(slot.ask(), "the cutting line is taken");
        }
        let gate = Gate::default();
        let loading = gate.current();
        let mut stopped = 0;
        gate.cut(|| stopped += 1);
        assert_eq!(stopped, 1);
        let mut sent = Vec::new();
        assert!(!gate.send_if(loading, || sent.push("old")));
        let next = gate.current();
        assert_ne!(next, loading);
        assert!(gate.send_if(next, || sent.push("new")));
        assert_eq!(sent, ["new"]);
        let thread = gate.clone();
        let handle = std::thread::spawn(move || thread.send_if(next, || ()));
        assert!(handle.join().unwrap(), "shared across threads");
    }

    const VIV: &str = "../nfsu2/SDATA/sdat.viv";

    fn ready(slot: &Slot, present: bool) -> bool {
        let g = slot.globals(present);
        crate::career_tutorial::ready(
            g.owner_present && g.handle_present,
            query_permission(&g, 0),
            query_permission(&g, 1),
        )
    }

    #[test]
    fn the_slot_holds_a_line_loading_or_playing() {
        let mut slot = Slot::Idle;
        assert!(ready(&slot, false));
        assert!(ready(&slot, true));
        assert!(slot.ask());
        assert!(!ready(&slot, true));
        assert!(!slot.ask());
        slot.tick(10.0, false);
        assert_eq!(slot, Slot::Loading, "no limit on the read and decode");
        assert!(!ready(&slot, true));
        slot.sent(10.0);
        slot.tick(10.1, false);
        assert!(!ready(&slot, true));
        slot.tick(10.2, true);
        assert_eq!(slot, Slot::Playing);
        assert!(!ready(&slot, true));
        slot.tick(20.0, false);
        assert!(ready(&slot, true));
        let mut lost = Slot::Idle;
        lost.ask();
        lost.sent(5.0);
        lost.tick(5.9, false);
        assert!(lost.busy());
        lost.tick(6.0, false);
        assert!(!lost.busy());
        for slot in [
            Slot::Idle,
            Slot::Loading,
            Slot::Sent { at: 0.0 },
            Slot::Playing,
        ] {
            for present in [false, true] {
                assert_eq!(ready(&slot, present), permission(&slot.globals(present)));
            }
        }
    }

    /// The opening races' prompts (`0x5251A0` on the engaged event's
    /// hash): each its own lines (2, 3 and 1), each once a career, the
    /// latch its Decline or Back cuts by (`0x511280`).
    #[test]
    fn the_opening_races_prompts_say_their_lines() {
        use crate::objective_queue::{Globals, Manager, GENERIC_REPLAYS};
        let names = ["STAGE_0_CIRCUIT_0", "STAGE_0_CIRCUIT_1", "STAGE_0_SPRINT_0"];
        let g = Globals::default();
        let mut m = Manager::default();
        let mut lines = Vec::new();
        for (name, &(hash, ..)) in names.iter().zip(&GENERIC_REPLAYS) {
            assert_eq!(crate::career::bstring_hash(name), hash);
            let replay = m.replay_of(None, Some(hash), &g, true);
            let words = replay.request.expect("its line").words;
            assert!(m.dialog_cancelled());
            assert!(!m.dialog_cancelled(), "taken");
            assert!(m.replay_of(None, Some(hash), &g, true).request.is_none());
            assert!(!m.dialog_cancelled(), "once a career");
            if let Some(speech) = speech() {
                lines.push(speech.candidates_of(CAREER, &words));
            }
        }
        assert!(m.replay_of(None, None, &g, true).request.is_none());
        if !lines.is_empty() {
            assert_eq!(lines, [vec![1, 2], vec![3, 4, 5], vec![6]]);
        }
    }

    /// `0x46D2D0`'s fourth word, by every third the outruns send.
    #[test]
    fn the_outrun_sender_adds_the_voice() {
        let voices: Vec<u32> = crate::objective_queue::OUTRUN_WORDS
            .iter()
            .map(|&b| outrun_voice(b))
            .collect();
        assert_eq!(voices, [3, 1, 2, 4, 5]);
        assert_eq!(sent_words(OUTRUN, &[8, 1, 8]), [8, 1, 8, 4]);
        assert_eq!(sent_words(CAREER, &[1, 2, 0x20]), [1, 2, 0x20]);
    }

    fn speech() -> Option<Speech> {
        if !std::path::Path::new(VIV).exists() {
            return None;
        }
        Some(Speech::open(VIV, nis_audio::History::new(1)).expect("UG2_Speech"))
    }

    #[test]
    fn the_career_phrase_and_its_masks() {
        let Some(speech) = speech() else {
            return;
        };
        let phrase = speech.phrase();
        assert_eq!(phrase.bank, 39);
        let d: Vec<_> = phrase
            .descriptors
            .iter()
            .map(|d| (d.mask, d.field))
            .collect();
        assert_eq!(d, [(0x3F, 1), (0x7FFF_FFFF, 2), (0x3FF, 3)]);
        assert_eq!(speech.candidates(1), [11, 12, 13]);
        assert_eq!(speech.candidates(0x40), (30..=37).collect::<Vec<_>>());
        assert_eq!(speech.candidates(0x800), [38]);
        assert_eq!(speech.candidates(2), [10]);
        assert_eq!(speech.candidates(0x1000_0000), [20]);
    }

    #[test]
    fn every_class_opens_and_every_career_line_has_its_trigger() {
        let Some(mut speech) = speech() else {
            return;
        };
        let counts: Vec<usize> = CLASSES.iter().map(|c| speech.entries(c.0)).collect();
        assert_eq!(counts, [47, 38, 31, 599, 3, 52, 1, 6, 69, 11]);
        assert_eq!(counts.iter().sum::<usize>(), 857);
        assert_eq!(
            speech.banks(OUTRUN),
            [(1, 135), (2, 111), (3, 118), (4, 123), (5, 112)]
        );
        // The Career class: every request the executable sends, and the
        // entries each one picks from.
        let career = |mask: u32, kind: u32| speech.candidates_of(CAREER, &[1, mask, kind]);
        let mut said: Vec<usize> = [
            (0x2000, 0x20),      // kind 4
            (0x8_0000, 1),       // an opening race's dialog
            (0x10_0000, 8),      // the second's
            (0x20_0000, 0x200),  // the third's
            (0x100_0000, 0x20),  // kind 6
            (0x800_0000, 0x20),  // the sponsor's screen, first
            (0x8000, 0x20),      // CareerNis1
            (2, 0x20),           // the first night
            (1, 0x20),           // kind 5
            (0x80_0000, 0x10),   // kind 10
            (0x100, 0x20),       // kind 9
            (0x1000_0000, 0x20), // the first night
            (0x80, 0x20),        // kind 8
            (0x2_0000, 0x20),    // kind 11
            (0x40, 0x20),        // kind 7
            (0x800, 0x20),       // the first night
            (0x10, 0x20),        // the sponsor's screen, again
            (0x1_0000, 0x20),    // the magazines' showcase, once
        ]
        .iter()
        .flat_map(|&(mask, kind)| {
            let list = career(mask, kind);
            assert!(!list.is_empty(), "mask 0x{mask:X} type 0x{kind:X}");
            list
        })
        .collect();
        said.sort();
        assert_eq!(said, (0..47).collect::<Vec<_>>());
        assert_eq!(career(0x80_0000, 0x10), [14]);
        assert_eq!(career(0x2_0000, 0x20), [27, 28, 29]);
        // Time, the opening races' count; Intro_Events, D-Day's two;
        // Intro_Area, the stages 2 to 5.
        let time: Vec<_> = [1, 4, 8]
            .iter()
            .map(|&n| speech.candidates_of(TIME, &[4, n]))
            .collect();
        assert_eq!(time, [vec![0], vec![1], vec![2]]);
        assert_eq!(
            speech.candidates_of(INTRO_EVENTS, &[0x10, 0x40_0000, 8]),
            [39]
        );
        assert_eq!(speech.candidates_of(INTRO_EVENTS, &[0x10, 0x8000, 1]), [35]);
        let area: Vec<_> = [1, 2, 4]
            .iter()
            .map(|&n| speech.candidates_of(INTRO_AREA, &[0x20, n, 0x20]))
            .collect();
        assert_eq!(area, [vec![0, 1], vec![5], vec![2, 3, 4]]);
        assert_eq!(class_of_channel(0x0082_C588), Some(DVD));
        // Every screen notice's line (`0x5243D0`) picks from its class.
        for code in 0..crate::objective_queue::NOTICE_CODES {
            for first in [true, false] {
                if let Some(r) = crate::objective_queue::notice_request(code, first) {
                    let class = class_of_channel(r.queue).unwrap();
                    assert!(
                        !speech.candidates_of(class, &r.words).is_empty(),
                        "notice {code}"
                    );
                }
            }
        }
        // The outrun's requests (`0x511000`, `0x5110C0`): each third word
        // of `0x7993C0` its own bank of the five by the sender's fourth
        // (`0x46D2D0`), each bank's lines carrying that word's bit, so
        // every start and end finds lines: a later outrun's 1 to 0x10, the
        // first's `0x200` bank its 0x20 start (one line) and 0x40 won and
        // 0x80 lost ends (three each).
        let mut found = 0;
        for &b in &crate::objective_queue::OUTRUN_WORDS {
            for a in [1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80] {
                let n = speech.candidates_of(OUTRUN, &[8, a, b]).len();
                assert_eq!(n > 0, b == 0x200 || a <= 0x10, "outrun [8, {a:X}, {b:X}]");
                found += n;
            }
        }
        assert_eq!(found, 599);
        let first: Vec<usize> = [0x20, 0x40, 0x80]
            .iter()
            .map(|&a| speech.candidates_of(OUTRUN, &[8, a, 0x200]).len())
            .collect();
        assert_eq!(first, [1, 3, 3]);
        // Bank 2's (`b` 4) lines are not bank 1's: the same entry numbers
        // play other streams.
        let (two, one) = (
            speech.place_of(OUTRUN, &[8, 1, 4], 0).unwrap(),
            speech.place_of(OUTRUN, &[8, 1, 2], 0).unwrap(),
        );
        assert_ne!(two.0, one.0);
        let (offset, size, _) = speech.pick_of(OUTRUN, &[8, 0x20, 0x200]).unwrap();
        let mut file = std::fs::File::open(&speech.path).unwrap();
        use std::io::{Read, Seek, SeekFrom};
        file.seek(SeekFrom::Start(offset)).unwrap();
        let mut bytes = vec![0u8; size as usize];
        file.read_exact(&mut bytes).unwrap();
        let stream = nis_audio::decode_stream(&bytes).expect("the first outrun's line decodes");
        assert!(roughness(&stream.samples) < 0.3, "speech");
        // Every district's line, both words (`0x525650`, `0x510F70`).
        // Jackson Heights' and Pigeon Park's (`0x200000`, `0x100000`) have
        // no line in the bank: their requests find nothing, as the
        // original's.
        for &(key, mask) in &crate::objective_queue::DISTRICT_MASKS {
            for n in [8, 0x10] {
                let found = speech.candidates_of(INTRO_EVENTS, &[0x10, mask, n]);
                let silent = matches!(mask, 0x20_0000 | 0x10_0000);
                assert_eq!(found.is_empty(), silent, "district {key:08X} [{n}]");
            }
        }
        for words in [[2, 1, 0x100_0000, 0x20], [2, 1, 0x10_0000, 0x10]] {
            assert!(
                !speech.candidates_of(FE_SCREEN, &words).is_empty(),
                "{words:X?}"
            );
        }
        assert_eq!(class_of_channel(0), None);
    }

    fn line(speech: &Speech, entry: usize) -> (Vec<u8>, Vec<i16>) {
        let (offset, size, _) = speech.place(entry).expect("placed");
        let mut file = std::fs::File::open(&speech.path).unwrap();
        use std::io::{Read, Seek, SeekFrom};
        file.seek(SeekFrom::Start(offset)).unwrap();
        let mut bytes = vec![0u8; size as usize];
        file.read_exact(&mut bytes).unwrap();
        let stream = nis_audio::decode_stream(&bytes).expect("decoded");
        assert_eq!(stream.rate, 22_050);
        (bytes, stream.samples)
    }

    /// The first-difference energy over the energy: speech is 0.09 to 0.22
    /// over bank 39, white noise about 2.
    fn roughness(samples: &[i16]) -> f64 {
        let energy: f64 = samples.iter().map(|&s| f64::from(s).powi(2)).sum();
        let diff: f64 = samples
            .windows(2)
            .map(|w| (f64::from(w[1]) - f64::from(w[0])).powi(2))
            .sum();
        diff / energy
    }

    /// The reference decode's counts and points (`g41/utkref.py`, the
    /// plan's tests): the raw PCM exact, the synthesis within 2.
    #[test]
    fn the_lines_decode_as_the_reference() {
        let Some(speech) = speech() else {
            return;
        };
        let points: [(usize, usize, &[(usize, i16)]); 3] = [
            (
                38,
                282_734,
                &[(1000, -293), (20_000, -4789), (50_000, 550), (100_000, -92)],
            ),
            (
                10,
                136_186,
                &[(20_000, -2128), (50_000, 7553), (100_000, 11_094)],
            ),
            (
                20,
                105_550,
                &[
                    (1000, -85),
                    (20_000, -1836),
                    (50_000, -93),
                    (100_000, -2922),
                ],
            ),
        ];
        for (entry, count, at) in points {
            let (_, samples) = line(&speech, entry);
            assert_eq!(samples.len(), count, "entry {entry}");
            for &(i, want) in at {
                assert!(
                    (i32::from(samples[i]) - i32::from(want)).abs() <= 2,
                    "entry {entry} at {i}: {} against {want}",
                    samples[i]
                );
            }
            assert!(roughness(&samples) < 0.2, "entry {entry}");
        }
        assert_eq!(line(&speech, 38).1[..4], [-2, -1, -1, -1]);
        assert_eq!(line(&speech, 20).1[..4], [-25, -32, -4, 10]);
        assert_eq!(line(&speech, 11).1.len(), 340_773);
        assert_eq!(line(&speech, 30).1.len(), 254_357);
        for entry in [11, 30] {
            assert!(roughness(&line(&speech, entry).1) < 0.2, "entry {entry}");
        }
        // Every entry of bank 39 to its `0x85` count.
        for entry in 0..47 {
            let (bytes, samples) = line(&speech, entry);
            let mut at = 12;
            let mut count = None;
            while bytes[at] != 0xFF {
                if (0xFC..=0xFE).contains(&bytes[at]) {
                    at += 1;
                    continue;
                }
                let length = usize::from(bytes[at + 1]);
                if bytes[at] == 0x85 {
                    count = Some(
                        bytes[at + 2..at + 2 + length]
                            .iter()
                            .fold(0usize, |v, &b| v << 8 | usize::from(b)),
                    );
                }
                at += 2 + length;
            }
            assert_eq!(Some(samples.len()), count, "entry {entry}");
        }
    }

    /// An unknown codec value and a version-1 stream are refused.
    #[test]
    fn other_codecs_are_refused() {
        let Some(speech) = speech() else {
            return;
        };
        let (bytes, _) = line(&speech, 38);
        let tag = |bytes: &[u8], want: u8| -> usize {
            let mut at = 12;
            while bytes[at] != want {
                at += if (0xFC..=0xFE).contains(&bytes[at]) {
                    1
                } else {
                    2 + usize::from(bytes[at + 1])
                };
            }
            at
        };
        let mut codec = bytes.clone();
        let at = tag(&codec, 0xA0);
        codec[at + 2] = 0x0A;
        assert!(nis_audio::decode_stream(&codec).is_none());
        let mut version = bytes.clone();
        let at = tag(&version, 0x80);
        version[at + 2] = 1;
        assert!(nis_audio::decode_stream(&version).is_none());
    }
}
