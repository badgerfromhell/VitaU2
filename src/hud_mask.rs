//! The player's HUD mask (`0x600090`): which of the HUD's features draw
//! this frame. `0x600590` asks it on every player update (`0x6005F0`) and
//! hands it to the HUD (`+0x9A4`, `0x4CA090`); a feature updates and draws
//! only while the mask and its own bits meet (`0x4C7F00`, `0x4DA640`,
//! `0x4DA9A0` test `(mask & bits) != 0` first and hide otherwise).
//!
//! The bits are named by the executable's `HUD_FEATURE_*` strings
//! (`0x78E234..0x78E71C`, bit 0 `TRACK_MAP`) and each feature's
//! constructor (`0x4F4AC0` to `0x4F89D0`), which stores its bits:
//!
//! | bits | feature |
//! |---|---|
//! | `0x1` | `TRACK_MAP`, the minimap (`0x4F73E0`) |
//! | `0x4` | `RACE_OVER`: `RaceOverMessage` and its backing (`0x4F7170`) |
//! | `0x60`, `0x1000_0000` | `GAUGES_1`, `_3`, `_4`: the tachometer and turbo (`0x4F5100`, `0x4F5A70`, the drag's `0x4F6500`) |
//! | `0x80` | `SPLIT_TIME` (`0x4F6030`) |
//! | `0x508` | `CURR_LAP`, `BEST_LAP`, `LAP_NUM`: the lap box (`0x4F5C40`) |
//! | `0x200` | `RACE_POSITION`, the place (`0x4F4AC0`) |
//! | `0x800` | the test runs' stats panel (`0x4F89D0`) |
//! | `0x1000` | `RVM`, the rearview mirror (`0x4CA0AB`, `0x5F1E10`) |
//! | `0x4000` | `WRONG_WAY` (`0x4F6420`) |
//! | `0x2_0000` | `SCORES`, the style points (`0x4F7AD0`) |
//! | `0x4_0000` | `MUSICLABEL`, the song's card |
//! | `0x80_0000` | `LIVE_SPLIT`, the leaderboard (`0x4F6130`) |
//! | `0x2000_0000` | the drag's heat bar (`0x4F69E0`) |
//! | high `0x2` | `EVENT_INDICATOR`, the notifications' widget (`0x4F83D0`) |
//! | high `0x4` | a task's countdown (`0x4F86D0`) |
//! | high `0x40` | `GETAWAY_METER`, the outrun's bar (`0x4F87E0`) |
//! | high `0x2_0000` | the countdown's digits (`0x4F7340`) |
//! | high `0x4_0000` | `NITROUS` (`0x4F6A90`) |
//! | high `0x8_0000` | the bank, its pickups' line and the GPS's search (`0x4F4F10`, `0x4DA640`) |
//!
//! `0x600090`'s order:
//!
//! 0. Its early zeros: no car, the camera's own views (`+0x238`'s kinds),
//!    the player's camera mode (`+0x58`) 1 or the Jump Camera's 6 and 7
//!    ([`camera`]: nothing at all, the song's card too), online, a photo
//!    shoot's Control Car (`0x5012C0(0x85EF50)`), the dyno; modes 2 to 5
//!    leave `MUSICLABEL` alone.
//! 1. `0x5FFF50`, the result shown ([`race_over`]): `RACE_OVER` and
//!    `MUSICLABEL` alone (`0x40004`; `0x40005` only split screen).
//! 2. Flow 6, a screen over the game (`0x8900D8`: the pause, the World
//!    Map, the SMS screens, the status screen, every engage dialog, all
//!    sent there by `0x5F41E0`): `MUSICLABEL` alone (the letterbox and
//!    the wrong way online aside).
//! 3. The career's first-night tutorial while it runs (`0x502420`):
//!    [`tutorial`].
//! 4. Otherwise the ordinary mask, which the port keeps as its own gates
//!    at each feature ([`Mask::Ordinary`]).
//!
//! Then the countdown's digits join while flow is not 6 or 7, a race runs
//! (`0x89E7B0` not 0) and the player has no `+0x234` (`0x60051C`).

/// `TRACK_MAP`.
pub const TRACK_MAP: u64 = 0x1;
/// `RACE_OVER`.
pub const RACE_OVER: u64 = 0x4;
/// `GAUGES_1 | GAUGES_3 | GAUGES_4`, the tachometer features' `0x1000_0060`.
pub const GAUGES: u64 = 0x1000_0060;
/// The tutorial's gauges, `0x60` (`0x6001D4`'s `or 0x60`).
pub const GAUGES_TUTORIAL: u64 = 0x60;
/// `SPLIT_TIME`.
pub const SPLIT_TIME: u64 = 0x80;
/// The lap box, `0x508`.
pub const LAP_INFO: u64 = 0x508;
/// `RACE_POSITION`.
pub const RACE_POSITION: u64 = 0x200;
/// The test runs' stats panel.
pub const STATS_PANEL: u64 = 0x800;
/// `RVM`.
pub const REARVIEW: u64 = 0x1000;
/// `WRONG_WAY`.
pub const WRONG_WAY: u64 = 0x4000;
/// `SCORES`.
pub const SCORES: u64 = 0x2_0000;
/// `MUSICLABEL`.
pub const MUSIC_LABEL: u64 = 0x4_0000;
/// `LIVE_SPLIT`.
pub const LEADERBOARD: u64 = 0x80_0000;
/// `EVENT_INDICATOR`.
pub const EVENT_INDICATOR: u64 = 0x2 << 32;
/// A task's countdown.
pub const TASK: u64 = 0x4 << 32;
/// `GETAWAY_METER`.
pub const GETAWAY: u64 = 0x40 << 32;
/// The countdown's digits.
pub const COUNTDOWN: u64 = 0x2_0000 << 32;
/// `NITROUS`.
pub const NITROUS: u64 = 0x4_0000 << 32;
/// The bank.
pub const BANK: u64 = 0x8_0000 << 32;

/// `0x7A5498`: the seconds a result shows in free roam (race kind 0).
pub const FREE_ROAM_SECONDS: f32 = 3.0;

/// What the mask reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// The player's camera mode (`+0x58`, `jump_cam`'s mode: 0 none, 6 and
    /// 7 the Jump Camera's).
    pub camera: u8,
    /// Flow 6: a screen over the game.
    pub screen: bool,
    /// `0x5FFF50`, the player's result shown ([`race_over`]).
    pub race_over: bool,
    /// A race runs (`0x89E7B0` not 0).
    pub racing: bool,
    /// The career's tutorial while it runs (its state not 0 or 9): its
    /// state (`+0`) and its read flag (`+8`).
    pub tutorial: Option<(u32, bool)>,
}

/// The mask: the port's own gates, or the original's few features.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mask {
    /// The ordinary mask, which the port's gates at each feature stand for.
    Ordinary,
    /// Only these features.
    Only(u64),
}

impl Mask {
    /// Whether a feature of `bits` draws.
    pub fn shows(self, bits: u64) -> bool {
        match self {
            Mask::Ordinary => true,
            Mask::Only(mask) => mask & bits != 0,
        }
    }
}

/// `0x600090` past its early zeros, in its order.
pub fn mask(frame: &Frame) -> Mask {
    let countdown = if frame.racing && !frame.screen {
        COUNTDOWN
    } else {
        0
    };
    if let Some(mask) = camera(frame.camera) {
        return Mask::Only(mask | if mask != 0 { countdown } else { 0 });
    }
    if frame.race_over {
        return Mask::Only(RACE_OVER | MUSIC_LABEL | countdown);
    }
    if frame.screen {
        return Mask::Only(MUSIC_LABEL);
    }
    if let Some((state, read)) = frame.tutorial {
        return Mask::Only(tutorial(state, read) | countdown);
    }
    Mask::Ordinary
}

/// The camera mode's mask (`0x600090`'s `+0x58` tests, `0x6000D8..` and
/// `0x600152..`): none in modes 1, 6 and 7, the song's card alone in 2 to
/// 5, the rest by the other rules in 0 and past 7.
pub fn camera(mode: u8) -> Option<u64> {
    match mode {
        1 | 6 | 7 => Some(0),
        2..=5 => Some(MUSIC_LABEL),
        _ => None,
    }
}

/// The tutorial's mask (`0x600090`'s `0x502420` branch): `MUSICLABEL`;
/// `EVENT_INDICATOR` in state 2 (`0x502440`) and past it but for state 5
/// once a message was read (`0x502460`); `TRACK_MAP` past state 5
/// (`0x502490`); the gauges past state 8 (`0x5024B0`), which a running
/// tutorial never is. No bank, nitrous, notifications' rest or mirror.
pub fn tutorial(state: u32, read: bool) -> u64 {
    let mut mask = MUSIC_LABEL;
    if state == 2 || (state > 2 && !(state == 5 && read)) {
        mask |= EVENT_INDICATOR;
    }
    if state > 5 {
        mask |= TRACK_MAP;
    }
    if state > 8 {
        mask |= GAUGES_TUTORIAL;
    }
    mask
}

/// `0x5FFF50`: whether the player's result shows (`+0x50`, stamped once at
/// the result by `0x5EA530` on the 60 Hz clock `0x7FB720`). `since` is the
/// seconds from that stamp, none before a result; `in_game` the flow at 4
/// (not 6, a screen).
/// - Race kind 0, free roam (an outrun closed, `0x5F8490`), not under a
///   screen (`0x571250`): while the seconds (`0x7875BC`, 1/60 a tick) are
///   within 0 to 3 (`0x7D7D3C`, `0x7A5498`); past them `0x5FCA90` clears
///   the stamp.
/// - Kind 7 online: 4 s (`0x7844F8`); not the port's.
/// - Any other: while flow is 4, the race's close (`0x60AAA0`) ending it,
///   but in the tuning's test runs (`0x89E7E6`) other than a drag
///   (`0x89E7D8`, `0x890108`), whose mask is the test run's own.
pub fn race_over(kind: u32, in_game: bool, since: Option<f32>, tuning_not_drag: bool) -> bool {
    let Some(since) = since else {
        return false;
    };
    if !in_game {
        return false;
    }
    if kind == 0 {
        return since == since.clamp(0.0, FREE_ROAM_SECONDS);
    }
    !tuning_not_drag
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_shows_the_message_and_the_song_alone() {
        let frame = Frame {
            race_over: true,
            racing: true,
            ..Frame::default()
        };
        let mask = mask(&frame);
        assert_eq!(mask, Mask::Only(RACE_OVER | MUSIC_LABEL | COUNTDOWN));
        for bits in [
            GAUGES,
            NITROUS,
            TRACK_MAP,
            RACE_POSITION,
            LAP_INFO,
            LEADERBOARD,
            SPLIT_TIME,
            SCORES,
            WRONG_WAY,
            REARVIEW,
            // The drag's heat bar.
            0x2000_0000,
            EVENT_INDICATOR,
            BANK,
        ] {
            assert!(!mask.shows(bits), "{bits:#x}");
        }
        assert!(mask.shows(RACE_OVER));
        // An outrun's, in free roam: no countdown's digits.
        let free_roam = Frame {
            race_over: true,
            ..Frame::default()
        };
        assert_eq!(super::mask(&free_roam), Mask::Only(RACE_OVER | MUSIC_LABEL));
    }

    #[test]
    fn a_screen_leaves_the_song_alone() {
        let mask = mask(&Frame {
            screen: true,
            racing: true,
            ..Frame::default()
        });
        assert_eq!(mask, Mask::Only(MUSIC_LABEL));
        assert!(!mask.shows(GAUGES | BANK | EVENT_INDICATOR | GETAWAY | TASK));
        // Over the tutorial too.
        let mask = super::mask(&Frame {
            screen: true,
            tutorial: Some((6, false)),
            ..Frame::default()
        });
        assert_eq!(mask, Mask::Only(MUSIC_LABEL));
    }

    #[test]
    fn the_tutorial_shows_the_widget_then_the_map_and_never_the_gauges() {
        assert_eq!(tutorial(1, false), MUSIC_LABEL);
        assert_eq!(tutorial(2, false), MUSIC_LABEL | EVENT_INDICATOR);
        assert_eq!(tutorial(3, false), MUSIC_LABEL | EVENT_INDICATOR);
        assert_eq!(tutorial(5, false), MUSIC_LABEL | EVENT_INDICATOR);
        assert_eq!(tutorial(5, true), MUSIC_LABEL);
        assert_eq!(tutorial(6, true), MUSIC_LABEL | EVENT_INDICATOR | TRACK_MAP);
        assert_eq!(
            tutorial(8, false),
            MUSIC_LABEL | EVENT_INDICATOR | TRACK_MAP
        );
        for state in 1..=8 {
            let mask = Mask::Only(tutorial(state, false));
            assert!(!mask.shows(GAUGES | NITROUS | BANK | REARVIEW), "{state}");
        }
        assert_eq!(
            mask(&Frame {
                tutorial: Some((2, false)),
                ..Frame::default()
            }),
            Mask::Only(MUSIC_LABEL | EVENT_INDICATOR)
        );
    }

    /// The Jump Camera's modes leave nothing, the song's card included,
    /// over a result, a screen or the tutorial alike.
    #[test]
    fn the_jump_camera_shows_no_hud() {
        for mode in [6, 7, 1] {
            let mask = mask(&Frame {
                camera: mode,
                race_over: true,
                screen: true,
                racing: true,
                tutorial: Some((6, false)),
            });
            assert_eq!(mask, Mask::Only(0), "{mode}");
            assert!(!mask.shows(MUSIC_LABEL | GAUGES | RACE_OVER | TRACK_MAP));
        }
        assert_eq!(
            mask(&Frame {
                camera: 3,
                ..Frame::default()
            }),
            Mask::Only(MUSIC_LABEL)
        );
        assert_eq!(camera(0), None);
        assert_eq!(camera(8), None);
    }

    #[test]
    fn otherwise_the_ports_own_gates() {
        let mask = mask(&Frame::default());
        assert_eq!(mask, Mask::Ordinary);
        assert!(mask.shows(GAUGES));
    }

    #[test]
    fn a_result_shows_in_a_race_until_its_close_and_three_seconds_in_free_roam() {
        // A race: from the result while in game, any time on.
        assert!(race_over(1, true, Some(0.0), false));
        assert!(race_over(8, true, Some(40.0), false));
        assert!(!race_over(1, false, Some(1.0), false));
        assert!(!race_over(1, true, None, false));
        // The tuning's test runs but the drag's.
        assert!(!race_over(1, true, Some(1.0), true));
        // Free roam after an outrun: 0 to 3 s.
        assert!(race_over(0, true, Some(0.0), false));
        assert!(race_over(0, true, Some(3.0), false));
        assert!(!race_over(0, true, Some(3.01), false));
        assert!(!race_over(0, false, Some(1.0), false));
    }
}
