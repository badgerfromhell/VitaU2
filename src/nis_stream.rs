//! The NIS streams' selector (group 49 A,
//! `tools/research-push/plan/group-49-crash-stream-close.md`): `0x484510`'s
//! gate, which every NIS request goes through, and the NIS player's state
//! as the requests read it.
//!
//! - **The gate** ([`gate`], the table at `0x484B74`): kinds 1 and 8 cut a
//!   busy stream after a thunder (previous 4) and are refused by one
//!   otherwise; 2 and 9 always cut; 4 is refused while busy; 5, the crash,
//!   cuts after 1, 4 or 8 and is refused otherwise; 6 as 2; 3 and 7 pass.
//!   "Busy" is the player not idle (`0x46C790`) or a request pending
//!   (`+0x44`). A taken request's kind is the next one's previous
//!   (`0x4845F0`), whatever its own path does after.
//! - **A cut** (`0x482BC0`): the previous kind's flag cleared, the player's
//!   stream stopped, its list emptied and the request freed.
//! - **The player** ([`Slot`]): idle with nothing queued, a held request, or
//!   a stream in its last 100 ms (`0x46C7ED`); streaming with a stream
//!   queued or playing (`0x46C9A0`). A request whose pick finds no stream
//!   is held (ruling 42): queued at `+0x44` (`0x46CA60`) and never started,
//!   until a cut, the player's nitrous burst's end (`0x484FB4..0x484FFE`) or
//!   the intro scene's unload (`0x4754C0`) lets it go.
//!
//! Ours: [`ALIVE_LIMIT`], and a read that fails freeing the slot.

/// `0x46C7ED`: a stream with less than this left reads idle.
pub const NEAR_END: f32 = 0.1;
/// How long a stream handed to the bus may go unseen before the slot lets
/// it go (ours: the pool can refuse it).
pub const ALIVE_LIMIT: f32 = 1.0;

/// `0x484510`'s answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Refused,
    Taken { cut: bool },
}

/// `0x484510`'s table by `kind`, after a request of `previous`, with the
/// player `idle` and a request `pending`.
pub fn gate(kind: u32, previous: u32, idle: bool, pending: bool) -> Gate {
    let busy = !idle || pending;
    match kind {
        // `0x4845B6`: after a thunder a busy stream is cut; otherwise busy
        // refuses (`0x4845C6`).
        1 | 8 => {
            if previous == 4 {
                Gate::Taken { cut: busy }
            } else if busy {
                Gate::Refused
            } else {
                Gate::Taken { cut: false }
            }
        }
        // `0x484570`, `0x4845DD`, `0x48459A`: cut when busy, never refused.
        2 | 6 | 9 => Gate::Taken { cut: busy },
        // `0x4845C6`: busy refuses (`0x484B69`, `0x4845D2`).
        4 => {
            if busy {
                Gate::Refused
            } else {
                Gate::Taken { cut: false }
            }
        }
        // `0x48457E`: after 1, 4 or 8 a busy stream is cut; after any other
        // busy refuses.
        5 => {
            if matches!(previous, 1 | 4 | 8) {
                Gate::Taken { cut: busy }
            } else if busy {
                Gate::Refused
            } else {
                Gate::Taken { cut: false }
            }
        }
        // `0x4845F0`: no test; a kind outside 1..9 skips the table
        // (`0x484563`).
        _ => Gate::Taken { cut: false },
    }
}

/// The NIS player's one stream.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Slot {
    /// Nothing queued (the status word 0).
    #[default]
    Idle,
    /// Picked and being read and decoded (states 0 and 1, after `0x484060`).
    Loading { ticket: u32 },
    /// Asked, and the pick found no stream: queued and never started.
    Held { ticket: u32 },
    /// Handed to the bus, not yet reported.
    Sent { ticket: u32, at: f32 },
    /// The bus reports it with `left` seconds to go (state 2).
    Playing { left: f32 },
}

impl Slot {
    /// `0x46C790`.
    pub fn idle(&self) -> bool {
        match self {
            Slot::Idle | Slot::Held { .. } => true,
            Slot::Playing { left } => *left < NEAR_END,
            _ => false,
        }
    }

    /// `+0x44` set: freed once the stream plays (`0x45AD40`).
    pub fn pending(&self) -> bool {
        matches!(
            self,
            Slot::Loading { .. } | Slot::Held { .. } | Slot::Sent { .. }
        )
    }

    /// `0x46C9A0`.
    pub fn streaming(&self) -> bool {
        !matches!(self, Slot::Idle | Slot::Held { .. })
    }

    pub fn name(&self) -> &'static str {
        match self {
            Slot::Idle => "idle",
            Slot::Loading { .. } => "loading",
            Slot::Held { .. } => "held",
            Slot::Sent { .. } => "sent",
            Slot::Playing { .. } => "playing",
        }
    }
}

/// A request's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Refused,
    /// Taken: its ticket, and the kind it cut.
    Taken {
        ticket: u32,
        cut: Option<u32>,
    },
}

/// The selector's own state and the player's slot.
#[derive(Clone, Debug, Default)]
pub struct Selector {
    /// The last request taken's kind (`+4`); 0 before any.
    pub previous: u32,
    pub slot: Slot,
    tickets: u32,
    /// `0x82BB28`: set as a scene's `NIS_Select_End` is asked (`0x484A9E`);
    /// while set, `GB_NOS` is not answered by its name (`0x48461C`) and
    /// falls to the scenes' tables, which hold no such scene: nothing
    /// plays, and a stream still streaming is stopped (`0x484727`,
    /// `0x46C9D0`). Cleared only at a kind 6 request taken busy
    /// (`0x4845AD`); no caller asks kind 6 (the End path asks kind 2 and
    /// writes 6 itself, `0x484AA5`), so once set it stays.
    pub end_flag: bool,
}

impl Selector {
    /// `0x484510(kind)`.
    pub fn request(&mut self, kind: u32) -> Asked {
        match gate(kind, self.previous, self.slot.idle(), self.slot.pending()) {
            Gate::Refused => Asked::Refused,
            Gate::Taken { cut } => {
                if kind == 6 && cut {
                    self.end_flag = false;
                }
                let cut = cut.then(|| {
                    self.slot = Slot::Idle;
                    self.previous
                });
                self.previous = kind;
                self.tickets = self.tickets.wrapping_add(1).max(1);
                self.slot = Slot::Loading {
                    ticket: self.tickets,
                };
                Asked::Taken {
                    ticket: self.tickets,
                    cut,
                }
            }
        }
    }

    /// A scene's request taken as kind 2 and written as its own kind
    /// (`+4`): an End scene's 6 (`0x484AA5`), which sets [`Self::end_flag`]
    /// (`0x484A9E`), or CareerNis1's 9 (`0x484B23`).
    pub fn relabel(&mut self, kind: u32) {
        self.previous = kind;
        if kind == 6 {
            self.end_flag = true;
        }
    }

    /// `GB_NOS` taken at the gate and then looked for by its name
    /// (`0x484608`): answered unless [`Self::end_flag`]; when not, the
    /// request is dropped and the answer is whether to stop the stream:
    /// `streaming`, the player's state as the gate left it (`0x46C9A0`,
    /// then `0x46C9D0`).
    pub fn nos_by_name(&mut self, ticket: u32, streaming: bool) -> Result<(), bool> {
        if !self.end_flag {
            return Ok(());
        }
        self.failed(ticket);
        Err(streaming)
    }

    /// The read for `ticket` handed to the bus; false when the slot moved on.
    pub fn sent(&mut self, ticket: u32, now: f32) -> bool {
        if self.slot == (Slot::Loading { ticket }) {
            self.slot = Slot::Sent { ticket, at: now };
            true
        } else {
            false
        }
    }

    /// A read or a spawn for `ticket` failed (ours).
    pub fn failed(&mut self, ticket: u32) {
        match self.slot {
            Slot::Loading { ticket: t } | Slot::Sent { ticket: t, .. } if t == ticket => {
                self.slot = Slot::Idle;
            }
            _ => {}
        }
    }

    /// The pick for `ticket` found no stream: held (ruling 42).
    pub fn hold(&mut self, ticket: u32) -> bool {
        if self.slot == (Slot::Loading { ticket }) {
            self.slot = Slot::Held { ticket };
            true
        } else {
            false
        }
    }

    /// The player's nitrous burst's end (`0x484FB4..0x484FFE`): the slot
    /// let go whatever it held; the previous kind when it held one.
    pub fn release(&mut self) -> Option<u32> {
        let was = self.slot != Slot::Idle;
        self.slot = Slot::Idle;
        was.then_some(self.previous)
    }

    /// The intro scene's unload (`0x4754C0`): only a pending request.
    pub fn release_scene(&mut self) -> Option<u32> {
        if self.slot.pending() {
            self.slot = Slot::Idle;
            Some(self.previous)
        } else {
            None
        }
    }

    /// A door scene's end (`0x4791B0(1)`, `0x4754C0`) as the port reads
    /// it: only a held request, one whose pick found no stream. The
    /// original's soundtrack loads with the scene and starts with it
    /// (`0x475530`, `0x45AD40`), its request then freed; the port's read
    /// and decode after the start are its own latency (ours), so a stream
    /// loading or sent is taken as started and plays on.
    pub fn release_held(&mut self) -> Option<u32> {
        matches!(self.slot, Slot::Held { .. }).then(|| {
            self.slot = Slot::Idle;
            self.previous
        })
    }

    /// A frame: `left` is the bus's time left on the handle.
    pub fn tick(&mut self, now: f32, left: Option<f32>) {
        self.slot = match (self.slot, left) {
            (Slot::Sent { .. }, Some(left)) => Slot::Playing { left },
            (Slot::Sent { at, .. }, None) if now - at > ALIVE_LIMIT => Slot::Idle,
            (Slot::Playing { .. }, Some(left)) => Slot::Playing { left },
            (Slot::Playing { .. }, None) => Slot::Idle,
            (slot, _) => slot,
        };
    }

    /// The blown engine's wait (`0x484EBA..0x484EF5`).
    pub fn free(&self) -> bool {
        !self.slot.streaming() && self.slot.idle()
    }

    pub fn idle(&self) -> bool {
        self.slot.idle()
    }

    pub fn streaming(&self) -> bool {
        self.slot.streaming()
    }

    /// The bus gone: the slot Idle, `previous` kept.
    pub fn forget(&mut self) {
        self.slot = Slot::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_is_0x484510s() {
        // Idle and nothing pending: everything taken, nothing cut.
        for kind in 1..=9 {
            for previous in 0..=9 {
                assert_eq!(
                    gate(kind, previous, true, false),
                    Gate::Taken { cut: false }
                );
            }
        }
        // Busy.
        assert_eq!(gate(5, 4, false, false), Gate::Taken { cut: true });
        assert_eq!(gate(5, 8, true, true), Gate::Taken { cut: true });
        assert_eq!(gate(5, 1, false, false), Gate::Taken { cut: true });
        for previous in [0, 2, 5, 6, 7, 9] {
            assert_eq!(gate(5, previous, false, false), Gate::Refused, "{previous}");
        }
        assert_eq!(gate(8, 4, false, false), Gate::Taken { cut: true });
        assert_eq!(gate(8, 2, true, true), Gate::Refused);
        assert_eq!(gate(4, 0, false, false), Gate::Refused);
        assert_eq!(gate(4, 0, true, true), Gate::Refused);
        assert_eq!(gate(2, 5, false, false), Gate::Taken { cut: true });
        assert_eq!(gate(3, 5, false, true), Gate::Taken { cut: false });
    }

    #[test]
    fn the_selector_follows_the_player() {
        let mut s = Selector::default();
        let Asked::Taken { ticket, cut: None } = s.request(5) else {
            panic!()
        };
        // A crash loading refuses a crash and a thunder.
        assert_eq!(s.request(5), Asked::Refused);
        assert_eq!(s.request(4), Asked::Refused);
        assert!(!s.free());
        assert!(s.sent(ticket, 1.0));
        s.tick(1.1, Some(3.0));
        assert_eq!(s.slot, Slot::Playing { left: 3.0 });
        assert!(s.streaming());
        s.tick(4.0, Some(0.05));
        assert!(s.idle() && s.streaming() && !s.free());
        s.tick(4.1, None);
        assert!(s.free());
        // A held thunder: refuses thunders, a crash or the blown engine cuts.
        let Asked::Taken { ticket, .. } = s.request(4) else {
            panic!()
        };
        assert!(s.hold(ticket));
        assert!(s.free());
        assert_eq!(s.request(4), Asked::Refused);
        let Asked::Taken { cut, .. } = s.request(8) else {
            panic!()
        };
        assert_eq!(cut, Some(4));
        // A cut read is dropped when it comes back.
        let Asked::Taken { ticket: old, .. } = s.request(2) else {
            panic!()
        };
        let Asked::Taken { ticket: new, .. } = s.request(2) else {
            panic!()
        };
        assert!(!s.sent(old, 9.0));
        assert!(s.sent(new, 9.0));
        // Unseen past the limit frees the slot.
        s.tick(10.1, None);
        assert_eq!(s.slot, Slot::Idle);
        // A held intro refuses the blown engine until its scene ends.
        let Asked::Taken { ticket, .. } = s.request(2) else {
            panic!()
        };
        s.hold(ticket);
        assert_eq!(s.request(8), Asked::Refused);
        assert_eq!(s.release_scene(), Some(2));
        assert_eq!(s.release_scene(), None);
        // The burst's end lets anything go.
        let Asked::Taken { ticket, .. } = s.request(4) else {
            panic!()
        };
        s.failed(ticket + 1);
        assert!(s.slot.pending());
        assert_eq!(s.release(), Some(4));
        assert_eq!(s.release(), None);
    }

    /// An End scene's request: asked as 2, written 6, `0x82BB28` set and
    /// kept; `GB_NOS` answered before it, dropped after, stopping a stream
    /// still streaming.
    #[test]
    fn an_end_scene_silences_gb_nos() {
        let mut s = Selector::default();
        let Asked::Taken { ticket, .. } = s.request(1) else {
            panic!()
        };
        assert_eq!(s.nos_by_name(ticket, false), Ok(()));
        s.forget();
        let Asked::Taken { ticket, .. } = s.request(2) else {
            panic!()
        };
        s.relabel(6);
        assert!(s.end_flag && s.previous == 6);
        assert!(s.sent(ticket, 0.0));
        s.tick(0.1, Some(0.05));
        // In its last 100 ms: idle, still streaming; the nitrous passes
        // the gate and is dropped by name, the stream to stop.
        let streaming = s.streaming();
        let Asked::Taken { ticket, cut: None } = s.request(1) else {
            panic!()
        };
        assert_eq!(s.nos_by_name(ticket, streaming), Err(true));
        assert_eq!(s.slot, Slot::Idle);
        // Nothing the callers ask clears it.
        for kind in [1, 2, 4, 5, 8, 9] {
            s.forget();
            s.request(kind);
            assert!(s.end_flag, "{kind}");
        }
        s.forget();
        let Asked::Taken { ticket, .. } = s.request(1) else {
            panic!()
        };
        assert_eq!(s.nos_by_name(ticket, false), Err(false));
        assert_eq!(s.slot, Slot::Idle);
        // A door scene's end lets only a held request go.
        let mut t = Selector::default();
        let Asked::Taken { ticket, .. } = t.request(2) else {
            panic!()
        };
        assert_eq!(t.release_held(), None);
        assert!(t.sent(ticket, 0.0));
        assert_eq!(t.release_held(), None);
        let Asked::Taken { ticket, .. } = t.request(2) else {
            panic!()
        };
        t.hold(ticket);
        assert_eq!(t.release_held(), Some(2));
        assert_eq!(t.slot, Slot::Idle);
        // CareerNis1's 9 sets nothing.
        let mut s = Selector::default();
        s.request(2);
        s.relabel(9);
        assert!(!s.end_flag && s.previous == 9);
        // A kind 6 taken busy would clear it (`0x4845AD`).
        s.end_flag = true;
        s.request(6);
        assert!(!s.end_flag);
    }
}
