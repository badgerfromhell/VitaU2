//! Test N2O Purge (item 74): the Nitrous Purge list of Car Specialties
//! sprays the car's purge on the turntable while SQUARE is held, with its
//! sound.
//!
//! `UI_IcePartsOverlay.fng` hands its handler (`0x568D30`) both edges of
//! PAD_BUTTON1, its `PkgR` naming `0xC519BFC0` and `0xD871B0A4`:
//!
//! - the press on slot 162's list turns the spray over (its `+0x116`,
//!   `0x569327`): on starts the sound (`0x458B30`), off lets it end
//!   (`0x458C40`, the event's stop word);
//! - the release turns it off (`0x569486`), so a pad sprays while the button
//!   is down. The help bar's click sends the press alone (`0xC539A4B0`), so
//!   by touch each one turns it over;
//! - the list left, by an install or BACK (`+0x114`, `0x569279`), or its Tip
//!   opened (`0x568BF5`) ends both. A question over it ends them too (ours:
//!   the port's boxes take the button).
//!
//! While it is on, each screen tick has GarageMain's car spray (`0x4C1920`,
//! `0x61FBA0` to `0x615CC0`, effects 13 and 14 at intensity 1 with no
//! velocity): the purge the car shows, which is the row's the cursor rests
//! on, bought or not, nitrous or none.
//!
//! The sound is the front end's own (`[0x82B884]+0x74`): `FX_PURGE` of
//! `Nitrous_00_MB.abk` whatever bottle the car has, which the front end
//! loads beside its two (`0x486720`), updated at `0x4794DD` with SFXObj_FEHUD's
//! channel 5, a centred pan of 0 and the pitch 4,096.

use crate::sound_bank::{Command, Payload};

/// The front end's third bank, under `SOUND/`, and its slot on the front
/// end's bus.
pub const BANK: &str = "NOS/Nitrous_00_MB.abk";
pub const SLOT: usize = 2;

/// `FX_PURGE`.
pub const EVENT: u16 = crate::car_sounds::event::PURGE;

/// Its level: FEHUD's channel 5 (`0x4794FD`), 4,486 once the front end's
/// maps settle, over channel 1, a one-shot's 6,157, on the port's one-shot
/// level (`fe_screen_sounds::MOTOR_LEVEL`, `mix_wiring`'s test).
pub const LEVEL: i32 = 0x7FFF * 4_486 / 6_157;

/// The event's record: its level, pan, stop word and pitch.
pub fn record(ended: bool) -> [i32; 4] {
    [LEVEL, 0, i32::from(ended), 0x1000]
}

/// The list's spray.
#[derive(Debug, Default)]
pub struct ShopPurge {
    /// `+0x116`.
    on: bool,
    /// The button, last frame.
    held: bool,
    /// The sound's handle, kept once it is let end for the next start, which
    /// cuts what is left of it (`0x458B54`).
    voice: Option<u32>,
    sounding: bool,
}

impl ShopPurge {
    /// PAD_BUTTON1 on the list.
    pub fn press(&mut self) {
        self.on = !self.on;
    }

    /// One frame: `listed` while the list has the pad, `held` its button
    /// down. The sound's commands go to `out`, their handles the front end's.
    pub fn frame(&mut self, listed: bool, held: bool, handle: &mut u32, out: &mut Vec<Command>) {
        if !listed || self.held && !held {
            self.on = false;
        }
        self.held = held;
        if self.on == self.sounding {
            return;
        }
        self.sounding = self.on;
        if self.on {
            if let Some(handle) = self.voice.take() {
                out.push(Command::Kill { handle });
            }
            *handle = handle.wrapping_add(1).max(1);
            self.voice = Some(*handle);
            out.push(Command::Start {
                handle: *handle,
                slot: SLOT,
                event: EVENT,
                payload: Payload::new(&record(false)),
            });
        } else if let Some(handle) = self.voice {
            out.push(Command::Update {
                handle,
                payload: Payload::new(&record(true)),
            });
        }
    }

    /// Whether the car sprays this frame.
    pub fn spraying(&self) -> bool {
        self.on
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound_bank::{Bank, Mixer, TICK_FRAMES};

    /// What a frame sent: `+` a start, `.` an update, `x` a kill.
    fn frame(purge: &mut ShopPurge, listed: bool, held: bool, handle: &mut u32) -> String {
        let mut out = Vec::new();
        purge.frame(listed, held, handle, &mut out);
        out.iter()
            .map(|command| match command {
                Command::Start { slot, event, .. } => {
                    assert_eq!((*slot, *event), (SLOT, 0x1AD1));
                    '+'
                }
                Command::Update { payload, .. } => {
                    assert_eq!(payload.as_slice(), record(true));
                    '.'
                }
                Command::Kill { .. } => 'x',
                _ => '?',
            })
            .collect()
    }

    /// Held, it sprays and sounds; let go, both end; pressed again, the
    /// sound's tail is cut and it starts anew.
    #[test]
    fn it_sprays_while_the_button_is_held() {
        let (mut purge, mut handle) = (ShopPurge::default(), 7);
        assert_eq!(frame(&mut purge, true, false, &mut handle), "");
        purge.press();
        assert_eq!(frame(&mut purge, true, true, &mut handle), "+");
        assert_eq!(handle, 8);
        for _ in 0..5 {
            assert_eq!(frame(&mut purge, true, true, &mut handle), "");
            assert!(purge.spraying());
        }
        assert_eq!(frame(&mut purge, true, false, &mut handle), ".");
        assert!(!purge.spraying());
        assert_eq!(frame(&mut purge, true, false, &mut handle), "");
        purge.press();
        assert_eq!(frame(&mut purge, true, true, &mut handle), "x+");
        assert_eq!(handle, 9);
    }

    /// The help bar's button, touched: on until touched again.
    #[test]
    fn a_touch_turns_it_over() {
        let (mut purge, mut handle) = (ShopPurge::default(), 0);
        purge.press();
        assert_eq!(frame(&mut purge, true, false, &mut handle), "+");
        assert_eq!(frame(&mut purge, true, false, &mut handle), "");
        assert!(purge.spraying());
        purge.press();
        assert_eq!(frame(&mut purge, true, false, &mut handle), ".");
        assert!(!purge.spraying());
    }

    /// The list left with the button down (BACK, an install, a question, the
    /// shop or the menu closed) ends the spray and its sound, and the button
    /// still down does not bring them back.
    #[test]
    fn leaving_the_list_ends_it() {
        let (mut purge, mut handle) = (ShopPurge::default(), 0);
        purge.press();
        assert_eq!(frame(&mut purge, true, true, &mut handle), "+");
        assert_eq!(frame(&mut purge, false, true, &mut handle), ".");
        assert!(!purge.spraying());
        assert_eq!(frame(&mut purge, true, true, &mut handle), "");
        assert!(!purge.spraying());
    }

    /// The bank's own sound: heard while it is held, and after the release
    /// its own tail, two and a half seconds, then its voices given back.
    #[test]
    fn the_sound_ends_with_it() {
        let Ok(bytes) = std::fs::read(format!("../nfsu2/SOUND/{BANK}")) else {
            return;
        };
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: SLOT,
            bank: Some(std::sync::Arc::new(Bank::parse("nos", bytes).unwrap())),
        });
        let (mut purge, mut handle) = (ShopPurge::default(), 0);
        let mut run = |purge: &mut ShopPurge, held: bool, ticks: usize| -> (i32, usize) {
            let mut peak = 0;
            for _ in 0..ticks {
                let mut out = Vec::new();
                purge.frame(true, held, &mut handle, &mut out);
                for command in out {
                    mixer.apply(command);
                }
                let mut block = vec![0i16; 2 * TICK_FRAMES];
                mixer.render(&mut block, 1.0);
                peak = block.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0);
            }
            assert_eq!(mixer.refused, 0);
            (peak, mixer.voices())
        };
        purge.press();
        assert!(run(&mut purge, true, 150).0 > 500, "held for three seconds");
        assert!(run(&mut purge, false, 50).0 < 5_000, "falling away");
        assert_eq!(run(&mut purge, false, 100), (0, 0), "three seconds after");
    }
}
