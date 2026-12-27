//! A drift's countdown once its first racer finishes (item 176; research note N32,
//! `tools/research-next/n32_handover_spec.json`, `n32_vectors_spec.json`,
//! `n32_assets_spec.json`; R3's `0x607C80`).
//!
//! - **The limit** (`0x5ED651`): the race settings' `+0x3C`, 30 seconds;
//!   the race parameters (`0x5ED6B0`) never set it. A race starts with no
//!   timer (`0x5FC7EE` start 0, `0x5FC7F1` limit -1).
//! - **The start** (`0x606FA4`..`0x607014`, in the result setter): a drift
//!   (the event's flag or the runtime's), offline, a grid racer (descriptor
//!   2), or a human when two play, finishing (result 1) in first place, the
//!   timer not yet started (0 or `0x7FFFFFFF`): the start is its finish tick
//!   plus the race's start, the limit the settings'. An ordinary race's
//!   finish starts nothing.
//! - **The counter** (`0x4EBB10`, `0x4EBAC0`, `0x4EB9F0`): `Hurry_Counter`
//!   shows `f32(limit - (now - start) tick)` as race ticks, `trunc(r 4000 +
//!   0.5)`, through `0x577240` with flags 0 ([`crate::race_hud::time_text`]);
//!   it and `Hurry_Text` ("Hurry!") pulse by their own `PULSE` scripts
//!   (600 ms). No sound plays. Both are in the place feature's list
//!   (`0x4F4AC0`, `0x200`), and `0x4EBB10` returns at once while the mask
//!   lacks it: with Options > Race Position off neither shows, the timer
//!   and its end running on.
//! - **The notice**: at each even second left, `|r - trunc(r)|` under the
//!   frame's time, "Hurry!" (`0x862A0519`) is queued for 1.5 s (6,000
//!   ticks).
//! - **A network race** (`0x606EC0`, `0x4EBEC0`; item 203): every mode's
//!   first finisher starts it, 30 seconds of its own (`0x7A5690`); the
//!   online HUD shows it instead (`lan_hud`), and `Hurry_Counter` stays
//!   hidden. Neither the start nor the end (`0x607B9D`) asks the race's
//!   mode: a drag's slow racer is timed out as any other's.
//! - **The end** (R3's `0x607C80`): once `(now - start) tick >= limit`, with
//!   a positive limit and a start set, each racer still running gets result
//!   `0xB`; the race closes as N30 has it.

use crate::feng::{feng_hash, Changes};

/// `0x5ED651`: the race settings' `+0x3C`.
pub const LIMIT_SECONDS: f32 = 30.0;
/// `0x784268`: a race tick's seconds, as the executable holds it.
pub const TICK: f32 = 0.000_250_000_011_874_362_8;
/// `0x784264`, `0x784260`: the display's tick scale and rounding.
const TICKS_PER_SECOND: f32 = 4000.0;
const ROUND: f32 = 0.5;
/// The objects (`HUD_Drift`, `0x6B020F38` and `0xC18C12FD`) and their pulse.
pub const COUNTER: &str = "Hurry_Counter";
pub const TEXT: &str = "Hurry_Text";
pub const PULSE: &str = "PULSE";
/// "Hurry!" (`HUD_HURRY`) and the notice's length.
pub const HURRY_KEY: u32 = 0x862A_0519;
pub const NOTICE_TICKS: u32 = 6000;
/// The result a racer gets when the time runs out.
pub const TIME_UP: u8 = 0xB;
/// A start no one set.
const UNSET: u32 = 0x7FFF_FFFF;

/// The finisher the start's gate reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Finish {
    /// The event's drift flag and the runtime's.
    pub drift: bool,
    /// Any network byte or session set.
    pub network: bool,
    /// `car+0x14`'s descriptor: 1 a human, 2 a grid racer.
    pub descriptor: u8,
    /// The humans racing (`0x8900BC`).
    pub humans: u8,
    /// Its result (1 finished) and its place.
    pub result: u8,
    pub rank: u32,
    /// Its finish tick (`P+0x198`) and the race's start (`race+0x10`).
    pub finish_ticks: u32,
    pub race_start: u32,
}

/// The timer: its start tick and limit (`race+0x1C`, `+0x20`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hurry {
    pub start: u32,
    pub limit: f32,
}

impl Default for Hurry {
    /// `0x5FC7EE`, `0x5FC7F1`: no timer.
    fn default() -> Self {
        Self {
            start: 0,
            limit: -1.0,
        }
    }
}

impl Hurry {
    /// `0x606FA4`..`0x607014`: whether this finish starts the timer, and
    /// the start written.
    pub fn first_finish(&mut self, f: &Finish, limit: f32) -> bool {
        let unset = self.start == 0 || self.start == UNSET;
        let finisher = f.descriptor == 2 || (f.descriptor == 1 && f.humans == 2);
        if !(f.drift && !f.network && finisher && f.result == 1 && f.rank == 1 && unset) {
            return false;
        }
        self.start = f.finish_ticks.wrapping_add(f.race_start);
        self.limit = limit;
        true
    }

    /// A network race's start (`0x606EC0`): in every mode, a drag's too, a
    /// player's first place taken with a finish starts it, once, at that
    /// finish; whether it did. Each console ends its own player's race when
    /// it runs out (`0x607C80`; `0x602000` keeps it off the others').
    pub fn network_finish(&mut self, result: u8, rank: u32, finish_ticks: u32) -> bool {
        let unset = self.start == 0 || self.start == UNSET;
        if !(result == 1 && rank == 1 && unset) {
            return false;
        }
        self.start = finish_ticks;
        self.limit = LIMIT_SECONDS;
        true
    }

    /// Whether the counter shows (`0x4EBB10`'s offline branch): a limit set.
    pub fn running(&self) -> bool {
        self.limit >= 0.0 && self.start != 0 && self.start != UNSET
    }

    /// The seconds left at race tick `now`, as `f32`.
    pub fn remaining(&self, now: u32) -> f32 {
        // The x87's wide registers, one `f32` store at the end.
        let elapsed = f64::from(now.wrapping_sub(self.start) as i32);
        (f64::from(self.limit) - elapsed * f64::from(TICK)) as f32
    }

    /// R3's `0x607C80`: the time is up.
    pub fn expired(&self, now: u32) -> bool {
        self.limit > 0.0
            && self.start != 0
            && self.start != UNSET
            && f64::from(now.wrapping_sub(self.start) as i32) * f64::from(TICK)
                >= f64::from(self.limit)
    }
}

/// The counter's ticks for `remaining` seconds: `trunc(r 4000 + 0.5)`.
pub fn display_ticks(remaining: f32) -> i64 {
    (remaining * TICKS_PER_SECOND + ROUND) as i64
}

/// Whether "Hurry!" is queued this frame: an even whole second left, within
/// the frame's time of it.
pub fn notice(remaining: f32, frame_dt: f32) -> bool {
    let whole = remaining.trunc();
    (whole as i64) % 2 == 0 && (remaining - whole).abs() < frame_dt
}

/// The counter and its text shown and pulsing, the counter at `remaining`.
pub fn changes(remaining: f32, pulse_ms: f32) -> Changes {
    let mut changes = Changes::default();
    let counter = changes.object(COUNTER);
    counter.hidden = Some(false);
    counter.text = Some(crate::race_hud::time_text(display_ticks(remaining), 0));
    counter.script = Some((feng_hash(PULSE), pulse_ms));
    let text = changes.object(TEXT);
    text.hidden = Some(false);
    text.script = Some((feng_hash(PULSE), pulse_ms));
    changes
}

/// Both hidden, as `0x4F4C79` and `0x4F4C82` start them.
pub fn hidden() -> Changes {
    let mut changes = Changes::default();
    changes.object(COUNTER).hidden = Some(true);
    changes.object(TEXT).hidden = Some(true);
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The objects and the script are the package's: `Hurry_Counter`,
    /// `Hurry_Text` and `PULSE` in `HUD_Drift`.
    #[test]
    fn the_names_are_the_packages() {
        assert_eq!(feng_hash(PULSE), 58_878_504);
        let Ok(bundle) = std::fs::read("../nfsu2/GLOBAL/InGameDrift.bun") else {
            return;
        };
        let packages = crate::feng::packages(&bundle);
        let (_, body) = packages
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("HUD_Drift.fng"))
            .expect("HUD_Drift");
        let drift = crate::feng::Package::parse(body);
        for name in [COUNTER, TEXT] {
            assert!(
                drift.objects.iter().any(|o| o.hash == feng_hash(name)),
                "{name}"
            );
        }
    }
}
