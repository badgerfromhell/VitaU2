//! The drag race's own rules for the player (item 89), as the original
//! runs them: `tools/research-races/RACES.md` R5 "human drag", read in
//! research and checked here against `SPEED2.EXE`.
//!
//! **A change's quality** (`0x594F20`). When the player asks for a higher
//! gear in a drag (`0x5AA960` -> `0x5A1700`, only with the drag flag), the
//! gearbox rates the change by the engine's speed against the gear being
//! left: its change-up point (`T+0x84`, `0x5AC7D0`) and its window (row 3
//! of `0x7FBF60`, the only row a built gearbox has, `0x5AF9D0`). Short of
//! the point by `d`, the quality is `1 - d / (0.95 w)`, held at 0, and the
//! drag keeps it coarse: 0.85 from a half up, 0.5 below; past the point it
//! is 1 within `0.05 w` and -1 beyond. Neutral's point is the launch,
//! `idle + 0.8 (redline - idle)` times the drive layout's scale, 1.0 front,
//! 1.2 all and 1.1 rear-wheel drive (`0x5AFA94`, N58): the 240SX's 5,896
//! rpm, the TT's 7,392, the Skyline's 7,884.
//!
//! **The shift's kick** (`0x5A1400`). A positive quality starts a clock when
//! it is written; while the clutch is engaged again (state 3) the engine's
//! clutch factor `E+0x80`, its torque's multiplier (`0x594300`), is
//! `1 + 2 q (0.5 - t) / 0.5`, gone at half a second from the request. A
//! quick gearbox keeps more of it.
//!
//! **Heat** (`0x5A11E0`, `0x5A4B6B`, `0x594300`, `0x5942C0`). Off (-1) until
//! the drag's GO, then 0; it climbs 0.45 a second while the engine is over
//! its redline and falls 0.1 a second otherwise, never below 0; at 1.2 it is
//! 2, the engine blown, and stays. Over 0.6 it takes up to three quarters of
//! the engine's torque away by 1. In first with a positive quality it rests.
//! The HUD's bar shows it held to 0..1 (`0x4C7AA0`).
//!
//! **The pedal** (`0x407A30`, `0x407310`, `0x577310`). In neutral the
//! throttle moves at most 1 a second up and 1.5 down, and a pedal past 0.6
//! under `idle + 1000` rpm puts it at 0.6 at once; for a quarter second from
//! GO it is `2 t` held to 0.7 at least and 1 at most. The original's drag
//! has no false start: the countdown holds the car in neutral on the brake
//! and lets the engine rev.
//!
//! **The messages** (`0x4C7090`): "Perfect Shift!" for a quality over a
//! half, "Good Shift!" for one up to a half, when the gear changes;
//! "Short Shift!" (0) and "Over Rev!" (-1) when it goes up while racing,
//! from a gear other than reverse. *Corrected from R3's prose*, which had the
//! first two the other way round: the instructions at `0x4C7400` push
//! `0x0598B065` when the quality is over 0.5.
//!
//! **Totaled** (`0x59FB70`): a collision's size, held to 40, of 30 or more,
//! or the car upside down past half (`-0.5`). The size is the length of the
//! contact's response impulse, tonne metres a second, before the body's
//! scale and cap (`0x5AF0E0` hands it to the record, `0x5A9620`, which runs
//! `0x59FB70` with it), on every contact a car of the race takes: a wall's
//! or the ground's (`wall_contact`, `chassis_contact`'s `max_strength`), a
//! car pair's (`car_contact::Heavy::strength`, traffic's included); a
//! prop's the car's mass times the change the prop made (ours: the port's
//! prop response is its own). The response works with a mass of at least
//! 1.85 t (`0x593A00`), so head on into a wall (restitution 0.05) that is
//! 30 at about 15.4 m/s, 56 km/h, for any car up to 1.85 t, sooner for a
//! heavier one. Until 2026-12-10 the size was the speed into a wall and a
//! car's closing speed, so a wall needed 30 m/s.

/// `0x7FBF60`, row 3: the window by gear index (reverse, neutral, first..).
pub const WINDOW: [f32; 9] = [0.0, 1100.0, 750.0, 400.0, 325.0, 290.0, 230.0, 0.0, 0.0];

/// `0x7FBF60`, all four rows: the window by the transmission's class
/// (`T+0xF0`, `0x594F00`) and gear index, `row[gear] x T+0xE4`. The class is
/// the performance's (`0x5B4DC0`'s rating against `0x7A1A84`, byte `+4`,
/// copied by `0x5B6139`; `car_ratings::Readouts::class`): stock, the 240SX's
/// and the TT's 3, the Skyline's 2 (N58's answer), so neutral's window is
/// 1100, 1100 and 850. `T+0xE4` is the human's difficulty scale
/// ([`HUMAN_SCALE`], `0x5B6179`) except in the career's session
/// (`0x850078` 1), where it stays 1 ([`window_scale`]).
pub const WINDOW_ROWS: [[f32; 9]; 4] = [
    [0.0, 560.0, 360.0, 175.0, 160.0, 140.0, 140.0, 0.0, 0.0],
    [0.0, 600.0, 400.0, 230.0, 220.0, 160.0, 160.0, 0.0, 0.0],
    [0.0, 850.0, 550.0, 300.0, 250.0, 200.0, 180.0, 0.0, 0.0],
    WINDOW,
];

/// `0x7A19E8 + 4 x difficulty` (`0x89E7F4`): a human's drag window scale,
/// `T+0xE4` (`0x5B6179`), unless the session's `0x850078` is 1, when it
/// stays 1.
pub const HUMAN_SCALE: [f32; 3] = [3.0, 1.5, 1.0];

/// `T+0xE4` for the player's car (`0x5B6150..0x5B6179`: a human, in a
/// drag, outside the career's session): [`HUMAN_SCALE`] at the race's
/// difficulty (`0x89E7F4`) when `outside_career`, else 1. A Quick Race's
/// drag and a test run outside the career are outside it.
pub fn window_scale(outside_career: bool, difficulty: usize) -> f32 {
    if outside_career {
        HUMAN_SCALE[difficulty.min(2)]
    } else {
        1.0
    }
}

/// `0x594F00`'s window: the class's row at the gear, times the scale,
/// stored as an `f32`.
pub fn window_of(row: usize, gear: usize, scale: f32) -> f32 {
    WINDOW_ROWS[row.min(3)].get(gear).copied().unwrap_or(0.0) * scale
}
/// `0x7FBF5C`.
pub const WINDOW_SHARE: f32 = 0.949_999_99;
/// `0x7A1D3C`: a good change, coarse.
pub const QUALITY_HIGH: f32 = 0.850_000_02;
/// `0x784260`: below this a change rates a half.
pub const QUALITY_HALF: f32 = 0.5;

/// The window of a gear index; none past the table. Row 3 at scale 1,
/// for a car whose class is not given (the racers').
pub fn window(gear: usize) -> f32 {
    window_of(3, gear, 1.0)
}

/// The window of a car of `class` at a gear index in the career's session
/// (`0x850078` 1: `T+0xE4` stays 1, N58).
pub fn class_window(class: u8, gear: usize) -> f32 {
    window_of(usize::from(class), gear, 1.0)
}

/// `0x594F20`: how well a change out of a gear with change-up point
/// `target` and window `window` lands at `rpm`; `coarse` as the drag
/// writes it (`0x5A1700`), fine as the HUD reads it.
pub fn shift_quality(rpm: f32, target: f32, window: f32, coarse: bool) -> f32 {
    if window <= 0.0 {
        return 0.0;
    }
    let short = target - rpm;
    if short < 0.0 {
        return if -short < (1.0 - WINDOW_SHARE) * window {
            1.0
        } else {
            -1.0
        };
    }
    let quality = 1.0 - short / (WINDOW_SHARE * window);
    if quality < 0.0 {
        return 0.0;
    }
    if quality > 0.0 && coarse {
        return if quality < QUALITY_HALF {
            QUALITY_HALF
        } else {
            QUALITY_HIGH
        };
    }
    quality
}

/// `0x7A18CC`, `0x7A18D0`.
pub const KICK_SECONDS: f32 = 0.5;
pub const KICK_GAIN: f32 = 2.0;

/// `0x5A1400`: the engine's clutch factor `t` seconds after a change of
/// quality `q` was asked for, while the clutch is engaged; `None` when it
/// adds nothing.
pub fn kick(quality: f32, seconds: f32) -> Option<f32> {
    let extra = (KICK_SECONDS - seconds) / KICK_SECONDS * quality * KICK_GAIN;
    (extra > 0.0).then_some(1.0 + extra)
}

/// `0x5AA5A0`'s `E+0x8C`: no heat.
pub const HEAT_OFF: f32 = -1.0;
/// `0x7A1904`, `0x7A1908`, `0x7A190C`, `0x7A1910`.
pub const HEAT_RISE: f32 = 0.449_999_99;
pub const HEAT_FALL: f32 = -0.100_000_001;
pub const HEAT_TRIP: f32 = 1.200_000_05;
pub const HEAT_BLOWN: f32 = 2.0;
/// `0x7FBFF0`, `0x7A1914`.
pub const HEAT_FADE_FROM: f32 = 0.600_000_02;
pub const HEAT_FADE: f32 = 0.75;

/// `0x5A4B6B`: the drag's GO turns heat on; a heat already on, a blown
/// engine's too, is kept.
pub fn heat_on(heat: f32) -> f32 {
    if heat < 0.0 {
        0.0
    } else {
        heat
    }
}

/// `0x5A11E0`: one step of `dt` at `rpm` against the engine's redline;
/// `resting` is first gear with a positive quality.
pub fn heat_step(heat: f32, rpm: f32, redline: f32, resting: bool, dt: f32) -> f32 {
    if !(0.0..HEAT_BLOWN).contains(&heat) || resting {
        return heat;
    }
    let rate = if redline < rpm { HEAT_RISE } else { HEAT_FALL };
    let next = (heat + rate * dt).max(0.0);
    if next >= HEAT_TRIP {
        HEAT_BLOWN
    } else {
        next
    }
}

/// `0x594300`: what heat leaves of the engine's own torque.
pub fn heat_torque(heat: f32) -> f32 {
    if heat <= HEAT_FADE_FROM {
        return 1.0;
    }
    let over = (heat.min(1.0) - HEAT_FADE_FROM) / (1.0 - HEAT_FADE_FROM);
    1.0 - over * HEAT_FADE
}

/// `0x5942C0`.
pub fn blown(heat: f32) -> bool {
    heat == HEAT_BLOWN
}

/// `0x5ECCD0`: the bar's fill.
pub fn heat_shown(heat: f32) -> f32 {
    heat.clamp(0.0, 1.0)
}

/// The human driver's drag pedal (`0x407A30`, built in `human_pedals`):
/// `0x783B04 x 0x784264`, the quarter second from GO, in the race clock's
/// ticks.
pub const RELEASE_TICKS: i32 = 1000;
/// `0x783B00`, `0x7844D8`: the throttle doubled and floored while it runs.
pub const RELEASE_GAIN: f32 = 2.0;
pub const RELEASE_FLOOR: f32 = 0.7;
/// `0x783B38`, `0x783B3C`: neutral's rates, up and down, a second.
pub const NEUTRAL_UP: f32 = 1.0;
pub const NEUTRAL_DOWN: f32 = 1.5;
/// `0x784564`, `0x784550`: neutral's floor and its revs.
pub const NEUTRAL_FLOOR: f32 = 0.600_000_02;
pub const NEUTRAL_FLOOR_REVS: f32 = 1000.0;

/// The shift messages (`0x4C7090`) and their text's keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    Perfect,
    Good,
    Short,
    OverRev,
}

impl Message {
    /// Its label's language hash, set on `SHIFTMESSAGE` through `0x50C900`
    /// (`0x4C7414`, `0x4C7427`, `0x4C762D`, `0x4C7677`): a file lacking it
    /// leaves the package's own text. Every file holds the four.
    pub fn key(self) -> u32 {
        match self {
            Message::Perfect => 0x0598_B065,
            Message::Good => 0x27D2_DD45,
            Message::Short => 0x2303_D76C,
            Message::OverRev => 0x27D7_5CD8,
        }
    }
}

/// The message a gear change brings, if any: `quality` the gearbox's
/// last, `previous` and `gear` the gear indices before and now, `racing`
/// the race's stage 4.
pub fn message(quality: f32, previous: usize, gear: usize, racing: bool) -> Option<Message> {
    if gear == previous {
        return None;
    }
    if quality > 0.0 && quality <= 1.0 {
        return Some(if quality > QUALITY_HALF {
            Message::Perfect
        } else {
            Message::Good
        });
    }
    if !racing || gear <= previous || previous == 0 {
        return None;
    }
    if quality == 0.0 {
        Some(Message::Short)
    } else if quality < 0.0 {
        Some(Message::OverRev)
    } else {
        None
    }
}

/// `0x7A1858`, `0x7A186C`, `0x787B5C`.
pub const IMPACT_CAP: f32 = 40.0;
pub const TOTALED_IMPACT: f32 = 30.0;
/// `0x787B5C`: the body matrix's lane 14 under it totals (never on a
/// simulated body, [`totaled`]).
pub const TOTALED_UP: f32 = -0.5;

/// `0x59FB70`: a hit of `impact` (the response impulse's length, tonne
/// metres a second), or the body matrix's lane 14 (`0x593BB0`'s
/// matrix `+0x38`, the translation's z, not the up axis) at `height`, totals
/// it. On a simulated body that lane is 0 (`0x5BB0D0` writes lanes 12 to 14
/// as 0 after every substep), so in a drag only the strength totals a car.
pub fn totaled(impact: f32, height: f32) -> bool {
    impact.min(IMPACT_CAP) >= TOTALED_IMPACT || height < TOTALED_UP
}

/// `0x6076D0`'s knock-out: totaled (`+0x964`) is 9, tested before a blown
/// engine's 8.
pub fn out_code(totaled: bool, blown: bool) -> Option<u8> {
    if totaled {
        Some(9)
    } else if blown {
        Some(8)
    } else {
        None
    }
}

/// The race-over message's keys (`0x4C7F00`): codes 8 and 9.
pub const BLOWN_KEY: u32 = 0x7449_D26D;
pub const TOTALED_KEY: u32 = 0x4BA0_D22F;

#[cfg(test)]
mod tests {
    use super::*;

    /// Totaled before blown (`0x607A0A` before `0x607A7E`).
    #[test]
    fn totaled_comes_before_blown() {
        assert_eq!(out_code(true, true), Some(9));
        assert_eq!(out_code(false, true), Some(8));
        assert_eq!(out_code(false, false), None);
    }

    /// `r5_drag_heat_shift_vectors`' example: row 3, second gear's window
    /// 750, at its point 7,000: 1 fine, 0.85 coarse; and the edges.
    #[test]
    fn a_change_rates_as_the_original() {
        assert_eq!(window(3), 400.0);
        assert_eq!(shift_quality(7000.0, 7000.0, 750.0, false), 1.0);
        assert_eq!(shift_quality(7000.0, 7000.0, 750.0, true), QUALITY_HIGH);
        // Past the point: 1 inside 0.05 of the window, -1 at and beyond.
        assert_eq!(shift_quality(7037.0, 7000.0, 750.0, true), 1.0);
        assert_eq!(shift_quality(7040.0, 7000.0, 750.0, true), -1.0);
        // Short: a half from 356 rpm down, the fine value under that.
        let half = 0.5 * WINDOW_SHARE * 750.0;
        assert_eq!(
            shift_quality(7000.0 - half + 1.0, 7000.0, 750.0, true),
            QUALITY_HIGH
        );
        assert_eq!(
            shift_quality(7000.0 - half - 1.0, 7000.0, 750.0, true),
            QUALITY_HALF
        );
        assert_eq!(shift_quality(7000.0 - 750.0, 7000.0, 750.0, true), 0.0);
        assert!((shift_quality(6800.0, 7000.0, 750.0, false) - 0.719_298).abs() < 1e-5);
        assert_eq!(shift_quality(7000.0, 7000.0, 0.0, true), 0.0);
    }

    /// The kick: three times at once for a perfect change, nothing at half a
    /// second; nothing for a quality of none or less.
    #[test]
    fn the_kick_fades_over_half_a_second() {
        assert_eq!(kick(1.0, 0.0), Some(3.0));
        assert_eq!(kick(0.5, 0.25), Some(1.5));
        assert_eq!(kick(1.0, 0.5), None);
        assert_eq!(kick(0.0, 0.1), None);
        assert_eq!(kick(-1.0, 0.1), None);
    }

    /// Heat: off until GO, up over the redline, down under it, blown at
    /// 1.2 and kept; resting in first with a quality; the torque it costs.
    #[test]
    fn heat_climbs_trips_and_stays() {
        assert_eq!(heat_step(HEAT_OFF, 9000.0, 7000.0, false, 1.0), HEAT_OFF);
        let mut heat = heat_on(HEAT_OFF);
        assert_eq!(heat, 0.0);
        heat = heat_step(heat, 7100.0, 7000.0, false, 1.0);
        assert!((heat - HEAT_RISE).abs() < 1e-6);
        assert_eq!(heat_step(heat, 7100.0, 7000.0, true, 1.0), heat, "resting");
        heat = heat_step(heat, 7000.0, 7000.0, false, 1.0);
        assert!(
            (heat - (HEAT_RISE + HEAT_FALL)).abs() < 1e-6,
            "at the redline it cools"
        );
        assert_eq!(heat_step(0.05, 5000.0, 7000.0, false, 1.0), 0.0);
        let mut seconds = 0;
        let mut heat = 0.0;
        while !blown(heat) {
            heat = heat_step(heat, 7100.0, 7000.0, false, 0.1);
            seconds += 1;
        }
        assert_eq!(seconds, 27, "1.2 at 0.45 a second, in tenths");
        assert_eq!(heat_step(heat, 1000.0, 7000.0, false, 10.0), HEAT_BLOWN);
        assert_eq!(heat_on(HEAT_BLOWN), HEAT_BLOWN);
        assert_eq!(heat_shown(HEAT_BLOWN), 1.0);
        assert_eq!(heat_torque(0.6), 1.0);
        assert!((heat_torque(0.8) - 0.625).abs() < 1e-5);
        assert!((heat_torque(1.0) - 0.25).abs() < 1e-6);
        assert!((heat_torque(HEAT_BLOWN) - 0.25).abs() < 1e-6);
    }

    /// The messages as `0x4C7090` picks them.
    #[test]
    fn the_messages_follow_the_quality() {
        assert_eq!(message(1.0, 2, 3, true), Some(Message::Perfect));
        assert_eq!(message(QUALITY_HIGH, 2, 3, true), Some(Message::Perfect));
        assert_eq!(message(0.5, 2, 3, true), Some(Message::Good));
        assert_eq!(message(0.0, 2, 3, true), Some(Message::Short));
        assert_eq!(message(-1.0, 2, 3, true), Some(Message::OverRev));
        assert_eq!(message(-1.0, 2, 3, false), None, "not racing");
        assert_eq!(message(-1.0, 0, 2, true), None, "out of reverse");
        assert_eq!(message(0.0, 3, 2, true), None, "down");
        assert_eq!(message(1.0, 3, 3, true), None, "no change");
        assert_eq!(
            message(1.0, 3, 2, false),
            Some(Message::Perfect),
            "any change"
        );
    }

    #[test]
    fn a_hard_hit_or_the_roof_totals_it() {
        assert!(!totaled(29.9, 1.0));
        assert!(totaled(30.0, 1.0));
        assert!(totaled(80.0, 1.0));
        assert!(!totaled(0.0, -0.5));
        assert!(totaled(0.0, -0.51));
    }
}

/// The research's N58 vectors for a drag's launch (item 180,
/// `tools/research-next/n58_hud_spec.json`, `n58_engine_spec.json`,
/// `n58_start_spec.json`): the quality against the constructed launch with
/// its supplied window, the messages, the kick, and the human's release.
#[cfg(test)]
mod n58_tests {
    use super::*;

    /// `0x594F20` against the launch target, by the window `row x scale`:
    /// the engine packet's at row 3, scale 1, and the HUD packet's at the
    /// class row and the difficulty's scale, with the message each brings
    /// for neutral to first.
    /// `0x5B6150..0x5B6179`: the player's windows three times as wide on
    /// easy outside the career, as the career's inside it.
    #[test]
    fn the_players_windows_widen_by_difficulty_outside_the_career() {
        assert_eq!(window_scale(true, 0), 3.0);
        assert_eq!(window_scale(true, 1), 1.5);
        assert_eq!(window_scale(true, 2), 1.0);
        assert_eq!(window_scale(false, 0), 1.0);
        assert_eq!(window_of(3, 1, window_scale(true, 0)), 3300.0);
        assert_eq!(window_of(3, 1, window_scale(false, 0)), class_window(3, 1));
    }
}
