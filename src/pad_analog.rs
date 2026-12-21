//! An external controller's L2 and R2 travel as the throttle and brake.
//!
//! The PC original reads analog throttle and brake: its pad layer raises
//! `JOY_EVENT_THROTTLE_ANALOG` (`0x92`) and `JOY_EVENT_BRAKE_ANALOG`
//! (`0x95`) from an axis each, and `_ALTERNATE` (`0x93`, `0x96`) from the
//! two halves of one shared axis (`tools/research-run44/MENUS.md` 3.1), the
//! byte 0 to 255. The car's handlers (`0x41E060`) take them as they take
//! the buttons':
//!
//! - **Throttle** (`0x416DE0`): the button's byte `+0x2D0` if it is held,
//!   else the larger of the axis's `+0x2D1` and the shared half's `+0x2D2`
//!   (that half times 1.07, `0x783B1C`, out of neutral, capped at 255),
//!   over 255 (`0x784548`) to `+0x2D4`; in neutral (`C+0x434` 1) through
//!   the curve [`NEUTRAL_THROTTLE`].
//! - **Brake** (`0x407EB0`): the button's `+0x2D8` if held, else the larger
//!   of `+0x2D9` and `+0x2DA`, over 255 to `+0x2DC`.
//!
//! A DUALSHOCK's L2 and R2 are an axis each, so a trigger bound alone to
//! Throttle or Back / Reverse is `0x92`'s or `0x95`'s axis. The Vita reports
//! a paired controller's travel in `SceCtrlData`'s `lt` and `rt`; when it
//! reports none (0 with the button down) the press is the button's, full.
//! The handheld has no L2 or R2 and is unchanged.

use crate::pad_bindings::{Chord, Input};

/// `0x784548`: an analog event's byte to its amount.
pub const BYTE: f32 = 1.0 / 255.0;

/// `0x7EA004` (its points at `0x7E94F8`): the throttle in neutral, through
/// `0x40C840` (the ends held, linear between). 0 and 1 are themselves, so a
/// button's throttle is unchanged.
pub const NEUTRAL_THROTTLE: [(f32, f32); 6] = [
    (0.0, 0.0),
    (0.575, 0.437),
    (0.797, 0.62),
    (0.894, 0.746),
    (0.95, 0.866),
    (1.0, 1.0),
];

/// The travel the chord reads: L2's or R2's when it is that trigger alone.
pub fn travel(chord: Option<Chord>, triggers: [u8; 2]) -> Option<u8> {
    match chord {
        Some(Chord {
            shift: None,
            input: Input::L2,
        }) => Some(triggers[0]),
        Some(Chord {
            shift: None,
            input: Input::R2,
        }) => Some(triggers[1]),
        _ => None,
    }
}

/// How far the action is pressed, 0 to 1: a trigger's travel over 255, or
/// a button's full press.
pub fn amount(held: bool, travel: Option<u8>) -> f32 {
    match (held, travel) {
        (false, _) => 0.0,
        (true, Some(travel)) if travel > 0 => travel as f32 * BYTE,
        (true, _) => 1.0,
    }
}

/// `0x784544`: the handbrake's axis is doubled and held to this byte.
pub const HANDBRAKE_CAP: f32 = 255.0;

/// `0x407F40`, the handbrake: the button's byte (`0x99`, `+0x2E8`) when it
/// is down, else the axis (`0x9A`, `+0x2E9`) doubled and held to 255, over
/// 255: a trigger bound alone pulls it full at half its travel.
pub fn handbrake(held: bool, travel: Option<u8>) -> f32 {
    match (held, travel) {
        (false, _) => 0.0,
        (true, Some(travel)) if travel > 0 => (2.0 * f32::from(travel)).min(HANDBRAKE_CAP) * BYTE,
        (true, _) => 1.0,
    }
}

/// `0x783B1C`: the shared axis's throttle half lifted out of neutral.
pub const SHARED_THROTTLE_GAIN: f32 = 1.07;

/// The alternate throttle and brake (`JOY_EVENT_THROTTLE_ANALOG_ALTERNATE`
/// `0x93` and `_BRAKE_` `0x96`): the two halves of one shared axis, the
/// PS2's right stick (`pad_bindings::RightStick::Pedals`, ours on the
/// Vita). `value` is the stick's -1 (up) to 1 (down) through its
/// calibration; up is the throttle's half, times [`SHARED_THROTTLE_GAIN`]
/// out of neutral and held to full (`0x416DE0`), down the brake's
/// (`0x407EB0`). Each handler takes the larger of a button and its axes,
/// as the caller does with these.
pub fn shared_axis(value: f32, neutral: bool) -> [f32; 2] {
    let up = (-value).clamp(0.0, 1.0);
    let down = value.clamp(0.0, 1.0);
    let throttle = if neutral {
        up
    } else {
        (up * SHARED_THROTTLE_GAIN).min(1.0)
    };
    [throttle, down]
}

/// `0x416F2E`: the throttle in neutral through [`NEUTRAL_THROTTLE`].
pub fn throttle(amount: f32, neutral: bool) -> f32 {
    if !neutral {
        return amount;
    }
    let curve = &NEUTRAL_THROTTLE;
    if amount <= curve[0].0 {
        return curve[0].1;
    }
    for pair in curve.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if amount <= x1 {
            return y0 + (amount - x0) / (x1 - x0) * (y1 - y0);
        }
    }
    curve[curve.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trigger_alone_reads_its_travel() {
        let triggers = [40, 200];
        assert_eq!(travel(Some(Chord::plain(Input::L2)), triggers), Some(40));
        assert_eq!(travel(Some(Chord::plain(Input::R2)), triggers), Some(200));
        // A chord or another input is a button.
        assert_eq!(
            travel(Some(Chord::shifted(Input::Select, Input::R2)), triggers),
            None
        );
        assert_eq!(travel(Some(Chord::plain(Input::Cross)), triggers), None);
        assert_eq!(travel(None, triggers), None);
    }

    #[test]
    fn the_amount_is_the_byte_over_255_or_a_full_press() {
        assert_eq!(amount(false, Some(200)), 0.0);
        assert!((amount(true, Some(51)) - 0.2).abs() < 1e-6);
        assert_eq!(amount(true, Some(255)), 1.0);
        // Travel not reported: the button's full press.
        assert_eq!(amount(true, Some(0)), 1.0);
        assert_eq!(amount(true, None), 1.0);
    }

    #[test]
    fn neutral_bends_a_part_throttle_only() {
        assert_eq!(throttle(0.3, false), 0.3);
        assert_eq!(throttle(0.0, true), 0.0);
        assert_eq!(throttle(1.0, true), 1.0);
        assert!((throttle(0.575, true) - 0.437).abs() < 1e-6);
        // Halfway from 0.797 to 0.894: halfway from 0.62 to 0.746.
        assert!((throttle(0.8455, true) - 0.683).abs() < 1e-5);
    }
}
