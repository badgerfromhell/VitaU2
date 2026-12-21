//! The race HUD's and the minimap's options (Options > Player and Gameplay,
//! `tools/research-run44/MENUS.md` 2.4 and 2.5, `tools/research-next/
//! N70_OPTIONS.md`; the features read again in `SPEED2.EXE`).
//!
//! **The HUD's features** (`0x5F33B0`, OR'd into the player's mask by
//! `0x600090` in a race): each feature object holds its own bits and draws
//! while the mask holds any (`+0x10`, `+0x14` against the mask). Four come
//! from the profile's player block (`0x83AA64`):
//!
//! - **Race Position** (`+0x01`): `0x200`, the place feature (`0x4F4AC0`:
//!   `RacePositionNumber`, `RacePositionNth`, `NumberRacers` and their
//!   backing), with more than one racer.
//! - **Lap Info** (`+0x02`): `0x508`, the lap feature (`0x4F5C40`:
//!   `LapNumber`, `NumberLaps`, `CurrentLapTime`, `BestLapTime`, and a
//!   finished lap's time at the centre).
//! - **Split Time** (`+0x14`): `0x80` unless it is 4, Off, or the race a
//!   drift, the split notice (`0x4F6030`: `SplitTimeText`).
//! - **Leaderboard** (`+0x05`): `0x800000`, the board (`0x4F6130`), with no
//!   time limit (`0x89E818`) and outside race kind 7.
//!
//! The port's HUD already draws each element under the original's other
//! gates; these take it away when the option is off.
//!
//! **The split notice's value** (`0x4DA090` by `+0x14`) at the player's
//! event, a lap made (`+0x0D`) or a split reached (`+0x0E`):
//!
//! - 0 Leader (`0x4C6CB0`): at either, with two racers or more, the gap to
//!   the leader, to second place when leading (`0x5F82D0`), when it is not 0.
//! - 1 Lap Record (`0x4C6E00`): at a lap, the lap's time (the racer's
//!   `+0x44` at the finish's checkpoint, `0x5EE290`: the time since the lap's
//!   start, `0x5F7C30`).
//! - 2 Best Lap (`0x4C6D50`): at a lap, the lap's time less the race's
//!   `+0x18`, which `0x5FC76C` clears at the race's build and nothing read
//!   writes again; so the lap's time, as Lap Record's.
//! - 3 Last Lap (`0x4C6E50`): at a lap past the first, the lap's time less
//!   the one before (`+0x94` and `+0x90` at the laps made).
//!
//! Each shows green at or under 0 and red over it (`0x4AA740`) and hides 3 s
//! after the last (`0x787ADC`), as `race_board::SplitNotice` does.
//!
//! **The minimap's mode** (`0x5EA8E0`, `0x4CA840`): Race Map Mode
//! (`0x83AA1B`) in a race (`0x89E7B0` not 0, [`racing`]), Explore Map Mode
//! (`0x83AA1C`) outside one, a Free Run included; 0 Off, 1 Static (north
//! up), 2 Rotate (the car's heading up). The original caps Race Map Mode at
//! Static in mode 4 (`0x49AFE0`), split screen, which the port has not.

/// Options > Player > Split Time (`+0x14`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitTime {
    Leader,
    LapRecord,
    BestLap,
    LastLap,
    Off,
}

impl SplitTime {
    /// From the setting's stored choice, 0 to 4.
    pub fn of(value: f32) -> SplitTime {
        match value.round() as i32 {
            1 => SplitTime::LapRecord,
            2 => SplitTime::BestLap,
            3 => SplitTime::LastLap,
            4 => SplitTime::Off,
            _ => SplitTime::Leader,
        }
    }

    /// Whether the split feature (`0x80`) is on: not Off, and not a drift.
    pub fn shown(self, drift: bool) -> bool {
        self != SplitTime::Off && !drift
    }
}

/// The player's lap just made, for the split notice: its time and the one
/// before, race ticks, and how many laps are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LapMade {
    pub ticks: u32,
    pub before: Option<u32>,
    pub laps: u8,
}

/// The split notice's value at an event (`0x4DA090`), race ticks; `None`
/// leaves the notice as it is. `split` a split reached or a lap made,
/// `lap` the lap made this frame, `leader_gap` the gap to the leader (to
/// second when leading), `None` with fewer than two racers.
pub fn split_value(
    mode: SplitTime,
    split: bool,
    lap: Option<LapMade>,
    leader_gap: Option<i32>,
) -> Option<i32> {
    let ticks = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    match mode {
        SplitTime::Leader => leader_gap.filter(|&gap| split && gap != 0),
        SplitTime::LapRecord | SplitTime::BestLap => lap.map(|lap| ticks(lap.ticks)),
        SplitTime::LastLap => lap
            .filter(|lap| lap.laps >= 2)
            .and_then(|lap| lap.before.map(|before| ticks(lap.ticks) - ticks(before))),
        SplitTime::Off => None,
    }
}

/// The minimap's mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapMode {
    Off,
    Static,
    Rotate,
}

impl MapMode {
    fn of(value: f32) -> MapMode {
        match value.round() as i32 {
            0 => MapMode::Off,
            1 => MapMode::Static,
            _ => MapMode::Rotate,
        }
    }
}

/// `0x5EA8E0`: Race Map Mode's choice in a race, Explore Map Mode's outside.
pub fn map_mode(explore: f32, race: f32, racing: bool) -> MapMode {
    MapMode::of(if racing { race } else { explore })
}

/// Whether [`map_mode`] is a race's: the race kind (`0x89E7B0`) not 0
/// (`0x5EA8E0`, `0x4CA840`). Free roam's is 0, a Free Run's too
/// (`0x53FC20` case 9 at track 4000, `crate::free_run::FREE_ROAM_KIND`;
/// the Race Map Mode it copies into `0x7F68B0` has no reader); an outrun's
/// 7 (`crate::career_outrun::KIND`).
pub fn racing(race_kind: u32) -> bool {
    race_kind != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_time_reads_its_five_choices() {
        assert_eq!(SplitTime::of(0.0), SplitTime::Leader);
        assert_eq!(SplitTime::of(1.0), SplitTime::LapRecord);
        assert_eq!(SplitTime::of(2.0), SplitTime::BestLap);
        assert_eq!(SplitTime::of(3.0), SplitTime::LastLap);
        assert_eq!(SplitTime::of(4.0), SplitTime::Off);
        assert!(SplitTime::Leader.shown(false));
        assert!(!SplitTime::Leader.shown(true));
        assert!(!SplitTime::Off.shown(false));
    }

    #[test]
    fn the_leader_gap_shows_at_any_event_when_not_level() {
        assert_eq!(
            split_value(SplitTime::Leader, true, None, Some(-4000)),
            Some(-4000)
        );
        assert_eq!(split_value(SplitTime::Leader, true, None, Some(0)), None);
        assert_eq!(split_value(SplitTime::Leader, false, None, Some(400)), None);
        assert_eq!(split_value(SplitTime::Leader, true, None, None), None);
    }

    #[test]
    fn the_lap_modes_show_at_a_lap_only() {
        let first = LapMade {
            ticks: 240_000,
            before: None,
            laps: 1,
        };
        let second = LapMade {
            ticks: 236_000,
            before: Some(240_000),
            laps: 2,
        };
        for mode in [SplitTime::LapRecord, SplitTime::BestLap] {
            assert_eq!(split_value(mode, true, None, Some(400)), None);
            assert_eq!(split_value(mode, true, Some(first), None), Some(240_000));
        }
        assert_eq!(
            split_value(SplitTime::LastLap, true, Some(first), None),
            None
        );
        assert_eq!(
            split_value(SplitTime::LastLap, true, Some(second), None),
            Some(-4000)
        );
        assert_eq!(
            split_value(SplitTime::Off, true, Some(second), Some(9)),
            None
        );
    }

    #[test]
    fn the_map_takes_race_map_mode_in_a_race() {
        assert_eq!(map_mode(2.0, 0.0, false), MapMode::Rotate);
        assert_eq!(map_mode(2.0, 0.0, true), MapMode::Off);
        assert_eq!(map_mode(0.0, 1.0, true), MapMode::Static);
        assert_eq!(map_mode(1.0, 2.0, false), MapMode::Static);
    }

    /// A Free Run is free roam, kind 0: its minimap reads Explore Map
    /// Mode; an outrun in it reads Race Map Mode.
    #[test]
    fn a_free_run_reads_explore_map_mode_and_its_outrun_race_map_mode() {
        let free_run = racing(crate::free_run::FREE_ROAM_KIND);
        assert!(!free_run);
        assert_eq!(map_mode(1.0, 2.0, free_run), MapMode::Static);
        let outrun = racing(crate::career_outrun::KIND as u32);
        assert!(outrun);
        assert_eq!(map_mode(1.0, 2.0, outrun), MapMode::Rotate);
    }
}
