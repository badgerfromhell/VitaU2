//! The front end's sounds (item 38's front end): which sample a menu's
//! action plays on which kind of control.
//!
//! `0x50CF40` builds a table of 26 actions by 27 controls (`0x837FE0`, the
//! enums' names at `0x7F9438` and `0x7F9500`), and the screens play its
//! entry through `0x50D150` and `0x556020`, -1 for none. `0x458520` sends an
//! entry under 23 to `PlayCommonSample` (`GLOBAL/FE_COMMON_MB.abk`) and the
//! rest, less 23, to `PlayFrontEndSample` (`FE/FE_MB.abk`), each with the
//! record `{id, level, 4096, 0}` (`0x469760`, `0x469520`).
//!
//! Which control a runtime page is, and so which of the table's columns it
//! reads, is ours: a list is `GENERIC`, a slider `SLIDER`, a toggle or a
//! choice `TOGGLE`, an icon row `ICONSCROLLER`, the swatch grid `PAINT`, the
//! paint type `PAINT_TYPE`. So is the level: the sound object's own
//! (`+0x38`) is not traced, and the samples play at full level under the
//! effects' volume.

/// `PlayCommonSample`'s and `PlayFrontEndSample`'s event ids (the CSI's).
pub const COMMON_EVENT: u16 = 0x2629;
pub const FRONT_END_EVENT: u16 = 0x1E3D;

/// The banks, under `SOUND/`, and the slots they take on the front end's
/// own bus.
pub const COMMON_BANK: &str = "GLOBAL/FE_COMMON_MB.abk";
pub const FRONT_END_BANK: &str = "FE/FE_MB.abk";
pub const COMMON_SLOT: usize = 0;
pub const FRONT_END_SLOT: usize = 1;

/// The record's pitch, the patch's own rate.
pub const PITCH: i32 = 0x1000;

/// Entries under this are the common bank's (`0x45852D`).
pub const COMMON_IDS: i32 = 0x17;

/// `0x7F9438`: a menu's actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SummonDialog = 1,
    SummonHelp = 2,
    SummonCustomize = 3,
    Left = 4,
    Right = 5,
    Up = 6,
    Down = 7,
    Select = 8,
    Start = 9,
    Back = 10,
    Focus = 11,
    Unfocus = 12,
    Install = 13,
    RotationSmall = 14,
    RotationMed = 15,
    RotationLarge = 16,
    LTrigger = 17,
    RTrigger = 18,
    Wrong = 19,
}

/// `0x7F9500`: the controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Generic = 0,
    Slider = 1,
    Toggle = 2,
    Input = 3,
    Button = 4,
    Stat = 5,
    Date = 6,
    Scrollbar = 7,
    Browser = 8,
    IconScroller = 9,
    Paint = 10,
    PaintType = 11,
    CarLot = 12,
    EngagePhone = 13,
    EngageDpad = 14,
    EngageSms = 15,
    SmsPopup = 16,
    Exhaust = 17,
    Turbo = 18,
    Nos = 19,
    Tires = 20,
    Transmission = 21,
    CarParts = 22,
    CarSel = 23,
    Rotation1 = 24,
    Rotation2 = 25,
    Rotation3 = 26,
}

pub const ACTIONS: usize = 26;
pub const CONTROLS: usize = 27;

/// `0x50CF40`'s table as it builds it: every entry -1, then rows of 26 (a
/// row's last control keeps -1) and single entries.
pub fn table() -> [[i8; CONTROLS]; ACTIONS] {
    let mut table = [[-1i8; CONTROLS]; ACTIONS];
    let mut row = |action: usize, value: i8| table[action][..CONTROLS - 1].fill(value);
    row(4, 2);
    row(5, 3);
    row(8, 4);
    row(10, 5);
    row(6, 0);
    row(7, 1);
    row(9, 6);
    row(1, 10);
    row(2, 10);
    row(11, -1);
    row(13, 50);
    row(14, -1);
    row(15, -1);
    row(16, -1);
    row(17, 2);
    row(18, 3);
    row(19, 7);
    // LEFT and RIGHT on a slider, the paint type and the car selector.
    table[4][1] = 8;
    table[4][11] = 41;
    table[4][23] = 70;
    table[5][1] = 9;
    table[5][11] = 42;
    table[5][23] = 69;
    // UP and DOWN on the swatch grid.
    table[6][10] = 39;
    table[7][10] = 40;
    // FOCUS on the engage prompts and the message popup.
    table[11][13] = 14;
    table[11][14] = 15;
    table[11][15] = 16;
    table[11][16] = 13;
    // INSTALL by what is installed.
    table[13][10] = 38;
    table[13][17] = 49;
    table[13][18] = 51;
    table[13][19] = 52;
    table[13][20] = 54;
    table[13][21] = 53;
    // The rotations on the three rotation controls.
    for action in 14..=16 {
        table[action][24] = 63;
        table[action][25] = 64;
        table[action][26] = 65;
    }
    table
}

/// Where an action on a control plays: the bank's slot, its event and the
/// sample's id there; none where the table has -1.
pub fn sample(action: Action, control: Control) -> Option<(usize, u16, i32)> {
    id(i32::from(table()[action as usize][control as usize]))
}

/// The cash pickup's sample (`0x4AC1CB`, the id `0x4AC1B0` sends): no menu
/// row plays it.
pub const CASH_PICKUP: i32 = 0x11;

/// The GPS's sample as its search ends in a way found (`0x4C85A2`), again
/// after each search made anew.
pub const GPS_FOUND: i32 = 0x12;

/// The GPS group's word for it (`0x4C8410`, its `+0x35`): guiding at the
/// last update.
#[derive(Clone, Copy, Debug, Default)]
pub struct GpsFound(bool);

impl GpsFound {
    /// One update on whether the GPS guides (`0x501100` giving 3): its
    /// sample as it begins to.
    pub fn step(&mut self, guiding: bool) -> Option<i32> {
        let found = guiding && !self.0;
        self.0 = guiding;
        found.then_some(GPS_FOUND)
    }
}

/// A bare id's bank, event and id within it (`0x458520`): under
/// [`COMMON_IDS`] the common bank's, else the front end's less 0x17;
/// negative none.
pub fn id(id: i32) -> Option<(usize, u16, i32)> {
    if id < 0 {
        None
    } else if id < COMMON_IDS {
        Some((COMMON_SLOT, COMMON_EVENT, id))
    } else {
        Some((FRONT_END_SLOT, FRONT_END_EVENT, id - COMMON_IDS))
    }
}

/// The event's record (`0x469760`): the id, the level, the pitch and the
/// fourth word.
pub fn payload(id: i32, level: i32) -> [i32; 4] {
    [id.clamp(0, 75), level.clamp(0, 0x7FFF), PITCH, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The GPS is heard once a way is found, not while it guides, and again
    /// after the way is lost.
    #[test]
    fn the_gps_is_heard_as_it_finds_its_way() {
        let mut gps = GpsFound::default();
        let heard = [false, true, true, false, true].map(|guiding| gps.step(guiding));
        assert_eq!(heard, [None, Some(0x12), None, None, Some(0x12)]);
        assert_eq!(id(GPS_FOUND), Some((COMMON_SLOT, COMMON_EVENT, 0x12)));
    }

    /// A bare id splits as the menus' do.
    #[test]
    fn a_bare_id_takes_its_bank() {
        assert_eq!(id(CASH_PICKUP), Some((COMMON_SLOT, COMMON_EVENT, 0x11)));
        assert_eq!(id(0x17), Some((FRONT_END_SLOT, FRONT_END_EVENT, 0)));
        assert_eq!(id(-1), None);
    }

    /// A list's moves and picks are the common bank's; the swatch grid's
    /// and an install are the front end bank's, less 23.
    #[test]
    fn a_menus_actions_play_their_samples() {
        assert_eq!(
            sample(Action::Up, Control::Generic),
            Some((COMMON_SLOT, COMMON_EVENT, 0))
        );
        assert_eq!(sample(Action::Select, Control::Generic).unwrap().2, 4);
        assert_eq!(sample(Action::Back, Control::Toggle).unwrap().2, 5);
        assert_eq!(sample(Action::Left, Control::Slider).unwrap().2, 8);
        assert_eq!(
            sample(Action::Up, Control::Paint),
            Some((FRONT_END_SLOT, FRONT_END_EVENT, 39 - 23))
        );
        assert_eq!(sample(Action::Install, Control::Turbo).unwrap().2, 51 - 23);
        assert_eq!(
            sample(Action::Install, Control::Generic).unwrap().2,
            50 - 23
        );
        assert_eq!(sample(Action::Focus, Control::Generic), None);
        assert_eq!(sample(Action::Up, Control::Rotation3), None);
        assert_eq!(payload(40, 99_999), [40, 0x7FFF, PITCH, 0]);
    }

    /// A pick and an install are heard through their banks, and each ends
    /// by itself.
    #[test]
    fn a_pick_and_an_install_are_heard_and_end() {
        use crate::sound_bank::{Bank, Command, Mixer, Payload, TICK_FRAMES};
        let read = |path: &str| std::fs::read(format!("../nfsu2/SOUND/{path}"));
        let (Ok(common), Ok(front_end)) = (read(COMMON_BANK), read(FRONT_END_BANK)) else {
            return;
        };
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: COMMON_SLOT,
            bank: Some(std::sync::Arc::new(Bank::parse("common", common).unwrap())),
        });
        mixer.apply(Command::Bank {
            slot: FRONT_END_SLOT,
            bank: Some(std::sync::Arc::new(Bank::parse("fe", front_end).unwrap())),
        });
        for (handle, (action, control)) in [
            (Action::Select, Control::Generic),
            (Action::Install, Control::Generic),
        ]
        .into_iter()
        .enumerate()
        {
            let (slot, event, id) = sample(action, control).unwrap();
            mixer.apply(Command::Start {
                handle: handle as u32 + 1,
                slot,
                event,
                payload: Payload::new(&payload(id, 0x7FFF)),
            });
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            let mut peak = 0;
            let mut ticks = 0;
            while mixer.alive(handle as u32 + 1) && ticks < 250 {
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
                ticks += 1;
            }
            assert!(peak > 500, "{action:?} peak {peak}");
            assert!(ticks < 250, "{action:?} still playing after 5 s");
        }
    }
}
