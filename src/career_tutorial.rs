//! D-Day's first-night tutorial (item 70, research note N52,
//! `tools/research-next/n52_tutorial_spec.json`; `0x534290`, `0x534200`,
//! `0x5023F0`, `0x502420`, `0x5024F0`, `0x514DC0`, `0x497730`, `0x5259F0`,
//! `0x525900`, `0x525950`, `0x5259A0`, `0x529700`).
//!
//! The object is the career's `+0x713C` (`0x861E7C`): its state (`+0`), a
//! clock stamp (`+4`) and two flags (`+8`, `+9`). The career's new game
//! resets all three (`0x532A33..0x532A3F`); entering free roam with the
//! state 0 and no movie running starts it (`0x513BF0`, `0x5023F0`: state
//! 1). The world's update steps it (`0x551397..0x5513CE`) while the state
//! is neither 0 nor 9, the game unpaused in free roam (flow 4), the
//! player's `+0x234` and `0x89E7B0` clear. The clock is the game's ticks
//! (`0x86518C`, 4000 a second), the waits signed differences; the ticks
//! stop at flow 6 (`0x5811C0`: the SMS screens, the pause, the status
//! screen), and the port counts only the frames its gate holds:
//!
//! | state | waits for | then |
//! |---|---|---|
//! | 1 | nothing | stamp; the HUD's `0x4CA670(2)`; 2 |
//! | 2 | its ticks times `0x784268` (0.00025000001) over 2.0 | 3 (no stamp) |
//! | 3 | the speech ready (`0x5259F0`) | 5, stamp; speech `0x800`; `SMS_INSTRUCTION` delivered (`0x533890`); `0x402350(1, 1)`; `0x529700` |
//! | 4 | over 8000 ticks and ready | 5 (no stamp) |
//! | 5 | over 8000 ticks, ready, both flags | 6, stamp; speech 2 |
//! | 6 | over 8000 ticks and ready | 7, stamp; the keys rebuilt (`0x533310`); the GPS to `DDAY_EVENT_A` (`0x532D80`); speech `0x10000000` |
//! | 7 | nothing (over 8000 ticks a readiness asked and ignored) | 8, stamp |
//! | 8 | nothing | `0x534200`: 9; `0x605C70(player, 2)`; keys; `SMS_INSTRUCTION` added unless retained; `0x402350(1, 1)`; the GPS to `DDAY_EVENT_A` |
//!
//! State 2's product is the x87's: 8000 ticks pass (2.0000000949...),
//! though the same product in single precision rounds to 2.0 and would not.
//! State 3 goes to 5, never to 4.
//!
//! - **Flag 8** (`0x514DC0`): any message marked read that was not, while
//!   the tutorial runs (its name is hashed and never compared).
//! - **Flag 9** (`0x497730`): set when the SMS screens close (`0x6069B4`,
//!   flow 6's leave with `+0x4C` 13; N55), not when the mailbox opens.
//! - **Ready** (`0x5259F0`): no speech manager (`0x82BA30`) or no handle
//!   (`+0x2C`), or the speech thread idle (`0x46D100(0)`) and not running
//!   (`0x46D100(1)`): a career line loading or playing is not ready
//!   (`career_speech::Slot`). A request the speech engine has not started
//!   1 s after the ask is dropped (`0x47B8E0`), which never happens in the
//!   port, which picks at the ask; `+8`'s `+0x4C` is the intro NIS's, never
//!   set in free roam.
//! - **Speech** (`0x525900` and its two siblings): the generic request
//!   (`0x79B860`, `0x510ED0`) for `0x46D150(mask, 0x20)`, sent only with the
//!   manager, `0x7FAAA8` and the handle there: the masks are entries 38, 10
//!   and 20 of the Career bank, played by `career_speech` on the career
//!   line's handle.
//! - **`0x529700`**: flow 13 for the player (`0x5F41E0(13, player +8)`), the
//!   messages' notification cleared (`+0x140C`), `0x838119`'s sound when set.
//! - **The GPS** (`0x532D80`): only when the career's active event
//!   (`+0x8738`) is the one named.

use crate::career::bstring_hash;

/// The message state 3 delivers and the tail makes sure of.
pub const INSTRUCTION: &str = "SMS_INSTRUCTION";
/// The event the GPS is asked for, `DDAY_EVENT_A` (`0x79AFF0`).
pub const GPS_EVENT: u32 = 0xDD60_E402;
/// The waits after state 2, in ticks (`0x534360`).
pub const WAIT: i32 = 8000;
/// State 2's factor (`0x784268`) and limit (`0x7844C0`).
pub const FACTOR: f32 = 0.000_250_000_01;
pub const LIMIT: f32 = 2.0;
/// The speech masks, type `0x20` (`0x525900`, `0x525950`, `0x5259A0`).
pub const SPEECH_FIRST: u32 = 0x800;
pub const SPEECH_SECOND: u32 = 0x2;
pub const SPEECH_THIRD: u32 = 0x1000_0000;
pub const SPEECH_TYPE: u32 = 0x20;
/// The HUD's call in state 1 (`0x4CA670`'s argument) and the player's in
/// the tail (`0x605C70`'s).
pub const HUD_ARGUMENT: u32 = 2;
pub const PLAYER_ARGUMENT: u32 = 2;
/// The flow `0x529700` queues.
pub const FLOW: u32 = 13;

/// What a step asks of the game, in the original's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// `0x4CA670(arg)` on the player's HUD (`+0x9A4`): `0x4C9170(0x14,
    /// arg)` on its `+0x58`.
    Hud(u32),
    /// A speech request, its mask (type `0x20`).
    Speech(u32),
    /// `0x533890`: the message of the name hash delivered unless retained.
    Deliver(u32),
    /// `0x402350(1, 1)`: empty in the retail build.
    Noop,
    /// `0x529700`.
    Flow,
    /// `0x533310`: the map's keys rebuilt.
    RebuildKeys,
    /// `0x532D80`: the GPS to the event's shop when it is the active one.
    Gps(u32),
    /// `0x605C70(player, arg)`.
    Player(u32),
    /// `0x501310`, `0x514CB0`, `0x5295F0`: the message of the name hash
    /// added unless retained.
    Ensure(u32),
}

/// The tutorial (`0x861E7C`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tutorial {
    pub state: u32,
    pub clock: u32,
    /// `+8`: a message read while it ran.
    pub read: u8,
    /// `+9`: the mailbox opened while it ran.
    pub mailbox: u8,
}

/// `0x5259F0`: the speech ready. `manager` is `0x82BA30` and its handle;
/// `idle` and `running` `0x46D100(0)` and `(1)`.
pub fn ready(manager: bool, idle: bool, running: bool) -> bool {
    !manager || (idle && !running)
}

impl Tutorial {
    /// A tutorial already done (ours: the port keeps no tutorial in its
    /// save, so a career past the first night's A starts here).
    pub fn done() -> Self {
        Self {
            state: 9,
            ..Self::default()
        }
    }

    /// `0x502420`: running.
    pub fn active(&self) -> bool {
        self.state != 0 && self.state != 9
    }

    /// The save's `tutorial=` line (ours; the original keeps the object in
    /// its career, `+0x713C`): the state and the two flags.
    pub fn saved(&self) -> [u8; 3] {
        [self.state.min(9) as u8, self.read, self.mailbox]
    }

    /// A tutorial read back from the save: its clock restamped at 0, so a
    /// wait starts again with the session's ticks.
    pub fn restored([state, read, mailbox]: [u8; 3]) -> Self {
        Self {
            state: u32::from(state.min(9)),
            clock: 0,
            read: read.min(1),
            mailbox: mailbox.min(1),
        }
    }

    /// A save from before the `tutorial=` line (ours): its first-night
    /// instruction already read was read while a tutorial ran, which set
    /// both flags then (`0x514DC0`, `0x497730`); without them state 5 never
    /// moves (run 0251, whose career clock stood still for the session).
    pub fn with_instruction_read(self) -> Self {
        Self {
            read: 1,
            mailbox: 1,
            ..self
        }
    }

    /// `0x5404A0`'s head, the front end's every way into the world (the
    /// opening's end, the career's entry, the car lot's, a shop's and the
    /// crib's exits, `0x4C4F50`): with the career started (`0x86347C`) the
    /// tutorial is set to 9, wherever it stood; not started, it is left (at
    /// 0 it asks CareerNis1, `career_nis`). The flag is set only after the
    /// opening's own entry (`0x54AF80` mode 6), so the first night's
    /// tutorial runs only in the free roam that opening leads to: the first
    /// shop entered, or a career resumed, ends it.
    pub fn world_entry(&mut self, started: bool) {
        if started {
            self.state = 9;
        }
    }

    /// `0x5023F0`: free roam entered with no movie running: a tutorial not
    /// begun begins.
    pub fn start(&mut self) -> bool {
        if self.state == 0 {
            self.state = 1;
            return true;
        }
        false
    }

    /// `0x514DC0`'s tail: a message marked read that was not.
    pub fn message_read(&mut self, was_unread: bool) {
        if was_unread && self.active() {
            self.read = 1;
        }
    }

    /// `0x497730`: the mailbox opened.
    pub fn mailbox_opened(&mut self) {
        if self.active() {
            self.mailbox = 1;
        }
    }

    /// `0x534290`: one step at the tick `now`, the speech `ready`.
    pub fn step(&mut self, now: u32, ready: bool) -> Vec<Action> {
        let elapsed = now.wrapping_sub(self.clock) as i32;
        let waited = elapsed > WAIT;
        let instruction = bstring_hash(INSTRUCTION);
        match self.state {
            1 => {
                self.clock = now;
                self.state = 2;
                vec![Action::Hud(HUD_ARGUMENT)]
            }
            2 => {
                // The x87 product, wider than single precision.
                if f64::from(elapsed) * f64::from(FACTOR) > f64::from(LIMIT) {
                    self.state = 3;
                }
                Vec::new()
            }
            3 if ready => {
                self.state = 5;
                self.clock = now;
                vec![
                    Action::Speech(SPEECH_FIRST),
                    Action::Deliver(instruction),
                    Action::Noop,
                    Action::Flow,
                ]
            }
            4 if waited && ready => {
                self.state = 5;
                Vec::new()
            }
            5 if waited && ready && self.read != 0 && self.mailbox != 0 => {
                self.state = 6;
                self.clock = now;
                vec![Action::Speech(SPEECH_SECOND)]
            }
            6 if waited && ready => {
                self.state = 7;
                self.clock = now;
                vec![
                    Action::RebuildKeys,
                    Action::Gps(GPS_EVENT),
                    Action::Speech(SPEECH_THIRD),
                ]
            }
            7 => {
                self.state = 8;
                self.clock = now;
                Vec::new()
            }
            8 => {
                self.state = 9;
                vec![
                    Action::Player(PLAYER_ARGUMENT),
                    Action::RebuildKeys,
                    Action::Ensure(instruction),
                    Action::Noop,
                    Action::Gps(GPS_EVENT),
                ]
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The save keeps the state and flags; a restored state 5 with both
    /// flags moves on after its wait, and the legacy rule sets them.
    #[test]
    fn a_saved_tutorial_goes_on_where_it_stood() {
        let held = Tutorial {
            state: 5,
            clock: 123_456,
            read: 0,
            mailbox: 1,
        };
        assert_eq!(held.saved(), [5, 0, 1]);
        let mut back = Tutorial::restored(held.saved());
        assert_eq!(
            (back.state, back.clock, back.read, back.mailbox),
            (5, 0, 0, 1)
        );
        // Flag 8 missing: state 5 stays, as run 0251's did.
        assert!(back.step(WAIT as u32 + 1, true).is_empty() || back.state == 5);
        assert_eq!(back.state, 5);
        let mut legacy = Tutorial::restored([5, 0, 0]).with_instruction_read();
        legacy.step(WAIT as u32 + 1, true);
        assert_eq!(legacy.state, 6);
        assert_eq!(Tutorial::done().saved(), [9, 0, 0]);
    }

    /// `0x5404A0`'s head as the executable holds it: `0x86347C` read and,
    /// when set, `mov dword [0x861E7C], 9` before anything else; clear, the
    /// scene asked only with the tutorial at 0 (`0x4305D0` on `0x827E88`).
    /// And the flag set after the opening's entry, not before (`0x54AF80`).
    #[test]
    fn a_later_way_into_the_world_ends_the_tutorial() {
        let mut held = Tutorial {
            state: 5,
            clock: 77,
            read: 1,
            mailbox: 0,
        };
        held.world_entry(false);
        assert_eq!(held.state, 5);
        held.world_entry(true);
        assert_eq!(held.state, 9);
        assert!(!held.active());
        let mut fresh = Tutorial::default();
        fresh.world_entry(false);
        assert!(crate::career_nis::wanted(true, fresh.state));
        fresh.world_entry(true);
        assert!(!crate::career_nis::wanted(true, fresh.state));
        assert!(!fresh.start());
    }

    #[test]
    fn eight_thousand_ticks_pass_state_2_only_in_the_wider_product() {
        assert!(8000.0f64 * f64::from(FACTOR) > f64::from(LIMIT));
        assert!(8000.0f32 * FACTOR <= LIMIT);
        assert_eq!(bstring_hash(INSTRUCTION), 2_623_050_643);
    }

    /// A run with the speech always ready and the two flags set when the
    /// instruction arrives: the GPS to A after three waits, about six
    /// seconds, and again at the end.
    #[test]
    fn the_gps_comes_after_three_waits() {
        let mut t = Tutorial::default();
        assert!(t.start());
        assert!(!t.start());
        let mut gps = Vec::new();
        let mut tick = 0u32;
        while t.active() && tick < 100_000 {
            for action in t.step(tick, true) {
                if action == Action::Deliver(bstring_hash(INSTRUCTION)) {
                    t.message_read(true);
                    t.mailbox_opened();
                }
                if let Action::Gps(hash) = action {
                    gps.push((tick, hash));
                }
            }
            tick += 100;
        }
        assert_eq!(t.state, 9);
        assert_eq!(gps.len(), 2);
        assert_eq!(gps[0].1, GPS_EVENT);
        // 2 s, then two waits over 8000 ticks.
        assert_eq!(gps[0].0, 8100 + 8100 + 8100);
    }
}
