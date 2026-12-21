//! The Jump Camera option (item 56, research note N9 step 1,
//! `tools/research-next/NEXT.md` "N9", `n9_options_spec.json`).
//!
//! Options > Gameplay > Jump Camera (`OPT_GAMEPLAY_JUMP_CAMS`,
//! `F26A5CBF`) is the float global `83AA20`: Off is 0 and On 127, and the
//! constructors' default (`0x502607`, `0x511706`) is 127.5, which stays 127.5
//! until the menu is touched. The row (`0x49AD40`) toggles on either left or
//! right: a finite zero becomes 127, any other value 0; every message
//! refreshes the row's text (`0x49ADC0`: `On` `0x63C`, `Off` `0xCCFA`). When
//! a recorder is running (`8650B8`) the change is sent as an event of kind 3
//! so a replay applies it live (`0x4A7B30`: the signed value as a float into
//! the selected player's `+24`).
//!
//! A player copies the global into `+24` (`0x5F17FB`) and clears the low
//! byte of the stored word (`0x5F1826`: 0, 127 and 127.5 have none to
//! clear). The trigger reads the field back as a byte
//! ([`factor`]): the truncated integer's low eight bits, 127 for both On
//! values, which index the four severity curves (`jump_trigger`).
//!
//! The option is saved in the profile's Gameplay block: sixteen bytes copied
//! by `0x52A2EA` and loaded by `0x5344D0` only when sixteen or more remain
//! (the float is the block's third word, at `options + 0x11C`). The port
//! keeps it as a menu toggle (`pause_menu::Key::JumpCamera`) in its own
//! settings file.

/// The On value the menu stores (`0x78B104`).
pub const ON: f32 = 127.0;
/// What the constructors store (`0x42FF0000`, `0x50260A`).
pub const DEFAULT: f32 = 127.5;
/// The language hashes: the row, and its On and Off text.
pub const ROW_LABEL: u32 = 0xF26A_5CBF;
pub const LABEL_ON: u32 = 0x0000_063C;
pub const LABEL_OFF: u32 = 0x0000_CCFA;
/// The two menu messages that toggle: `PAD_LEFT` and `PAD_RIGHT`.
pub const PAD_LEFT: u32 = 0x9120_409E;
pub const PAD_RIGHT: u32 = 0xB597_1BF1;
/// The recorder's event kind for this option, and its capacity.
pub const EVENT_KIND: i32 = 3;
pub const RECORDER_CAPACITY: usize = 256;

/// The menu's result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Menu {
    pub value: f32,
    pub label: u32,
    /// The event sent to the recorder: kind, 0, the value as an integer, 1.
    pub event: Option<[i32; 4]>,
    /// The row's text is rebuilt on every message.
    pub refresh: bool,
}

/// `0x49AD40` and `0x49ADC0`: a message, the value before it, and whether a
/// recorder is present.
pub fn menu(old: f32, message: u32, recorder: bool) -> Menu {
    let changes = message == PAD_LEFT || message == PAD_RIGHT;
    let value = if changes {
        if old == 0.0 {
            ON
        } else {
            0.0
        }
    } else {
        old
    };
    Menu {
        value,
        label: if value == 0.0 { LABEL_OFF } else { LABEL_ON },
        event: (recorder && changes).then_some([EVENT_KIND, 0, value as i32, 1]),
        refresh: true,
    }
}

/// The menu toggle of the port's settings as the original's value: On is the
/// default 127.5, Off 0.
pub fn from_toggle(on: bool) -> f32 {
    if on {
        DEFAULT
    } else {
        0.0
    }
}

/// `0x604A52..604A72`: the player's field as the trigger reads it, the
/// truncated integer's low eight bits.
pub fn factor(player24: f32) -> u8 {
    (player24 as i32 & 0xFF) as u8
}

/// What a player stores of the global (`0x5F17FB`, `0x5F1826`): the word with
/// its low byte cleared.
pub fn player_bits(global: f32) -> u32 {
    global.to_bits() & 0xFFFF_FF00
}

/// `0x52A2EA` and `0x5344D0`: the Gameplay block's sixteen bytes are copied
/// when sixteen or more remain; fewer leaves the destination.
pub fn copy_block(source: &[u8; 16], destination: [u8; 16], remaining: usize) -> [u8; 16] {
    if remaining >= 16 {
        *source
    } else {
        destination
    }
}

/// `0x4A7B30`: a recorded or live event applies the signed value as a float
/// to the player's `+24`.
pub fn live_event(event: [i32; 4]) -> f32 {
    event[3] as f32
}

/// The recorder's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Recorded {
    pub events: Vec<[i32; 4]>,
    pub overflow: bool,
    /// The value applied live, whether or not it was kept.
    pub live: f32,
}

/// `0x578EF0`: an event (kind, time, player, value) is kept when the
/// recorder is active, replacing the last one of the same kind, time and
/// player when coalescing, and refused once 256 are held; the live player
/// takes the value either way.
pub fn record(events: &[[i32; 4]], event: [i32; 4], coalesce: bool, active: bool) -> Recorded {
    let mut rows = events.to_vec();
    let live = event[3] as f32;
    if active {
        if coalesce && rows.last().is_some_and(|last| last[..3] == event[..3]) {
            rows.pop();
        }
        if rows.len() < RECORDER_CAPACITY {
            rows.push(event);
        } else {
            return Recorded {
                events: rows,
                overflow: true,
                live,
            };
        }
    }
    Recorded {
        events: rows,
        overflow: false,
        live,
    }
}
