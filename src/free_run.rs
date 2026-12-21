//! Quick Race's Free Run (kind 9; the research in
//! `tools/research-freerun/NOTES.md`). The mode's Accept sets track 4000
//! forward (`0x4B2CF0`) and goes straight to the cars (`0x4B2A80`); the
//! race's globals (`0x53FC20`) then start Bayview's free roam, race kind 0
//! on track 4000, in Quick Race's session 2 rather than the career's 1.
//!
//! - **The car**: the car screen's, as in any Quick Race.
//! - **Where**: free roam's forward start line
//!   (`TrackPosMarkersFreeRoam.bin`, `0x603EB0` case 1 through
//!   `0x42FC60`), the car a quarter turn from it, as `career_nis` places
//!   the career's first night.
//! - **Traffic**: the record's setting (kind 9's, Minimum from `0x515800`;
//!   no screen edits it, the mode going to the cars), its spacing level
//!   and track 4000's count at that level (`0x4FE9F0`).
//! - **Racers**: three free-roam racers (`0x53F000(3)`), their skill
//!   drawn on the record's difficulty (Medium) rather than the career's.
//! - **The minimap**: Explore Map Mode's, the race kind being 0
//!   (`0x5EA8E0`, `hud_options::racing`); an outrun's Race Map Mode's. The
//!   start's copy of Race Map Mode into `0x7F68B0` has no reader.
//! - **The world**: the career's barriers for the profile's stage
//!   (`BARRIERS_CAREER<n>`), without free roam's own groups (session 1's,
//!   `race_barriers`).
//! - **Not there**: what `0x500B60` ([`career_free_roam`], session 1 and
//!   race kind 0) gates: the race engages, the shops' doors, the World Map,
//!   the status screen, the SMS, the career's icons on the map, tips and
//!   cash, the first night, the crib and the career's speech. An outrun is
//!   raced but pays nothing ([`outrun_pays`], `0x541320`); nothing is
//!   saved (a Quick Race's run).
//! - **The pause menu** (`0x4C2900` outside session 1): Return to Free
//!   Run ([`RETURN_LABEL`]), Options and Quit to Main Menu
//!   (`pause_menu::FREE_RUN_ROOT`); Quit goes back to the main menu.

use crate::quick_race::{self, RaceSetup};

/// The session a Free Run runs in (`0x850078`): Quick Race's.
pub const SESSION: u32 = quick_race::SESSION;

/// The career's session (`0x850078` 1).
pub const CAREER_SESSION: u32 = 1;

/// The free roam's race kind (`0x89E7B0` 0).
pub const FREE_ROAM_KIND: u32 = 0;

/// The pause menu's first row outside the career (`0x4C2900`): its
/// label's hash, "Return to Free Run", pushed to the icon option
/// (`0x51F670`, `0x4C299C`), the package's own where a file lacks it. The
/// career's is `MU_PAUSE_EXPLORE`, "Return to Explore Mode"
/// (`0xC3E5BCDC`); the icon is the same.
pub const RETURN_LABEL: u32 = 0xC44A_6515;

/// A Free Run's run, out of the Quick Race the front end hands over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreeRun {
    /// `0x89E7A8`: none, minimum, moderate, maximum.
    pub traffic: u8,
    /// `0x89E7F4`: the free-roam racers' skill row.
    pub difficulty: u8,
    /// `0x89E7C4`: the free-roam racers asked for (`0x53F000`).
    pub racers: u8,
}

impl FreeRun {
    /// The Free Run a Quick Race is: kind 9 on track 4000 (`0x53FC20`'s
    /// race kind 0); any other a race.
    pub fn of(setup: &RaceSetup) -> Option<FreeRun> {
        (setup.kind == quick_race::kind::FREE_RUN && setup.track == quick_race::FREE_RUN_TRACK)
            .then_some(FreeRun {
                traffic: setup.traffic,
                difficulty: setup.difficulty,
                racers: setup.opponents,
            })
    }

    /// The traffic's spacing level (`traffic::Traffic::with_level`): the
    /// setting itself, none at 0.
    pub fn traffic_level(&self) -> Option<usize> {
        (self.traffic != 0).then_some(usize::from(self.traffic.min(3)))
    }

    /// How many traffic cars (`0x4FE9F0`): track 4000's count at the
    /// setting, forward; none at setting 0.
    pub fn traffic_count(&self, globalb: &[u8]) -> Option<usize> {
        crate::traffic::race_count(
            globalb,
            quick_race::FREE_RUN_TRACK as i16,
            self.traffic,
            false,
        )
    }
}

/// `0x500B60`: the career's free roam, session 1 at race kind 0. What it
/// gates is off in a Free Run (session 2).
pub fn career_free_roam(session: u32, race_kind: u32) -> bool {
    session == CAREER_SESSION && race_kind == FREE_ROAM_KIND
}

/// `0x541320`: an outrun's win pays its cash and is kept only in the
/// career's session.
pub fn outrun_pays(session: u32) -> bool {
    session == CAREER_SESSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick_race::{kind, Settings};

    /// The mode as the front end leaves it: the record's start, the kind's
    /// Accept and its track (`0x4B2C00`, `0x4B2CF0`), then `0x53FC20`.
    fn chosen() -> RaceSetup {
        let mut settings = Settings::initial();
        quick_race::select_kind(&mut settings, SESSION, kind::FREE_RUN);
        quick_race::free_run_track(&mut settings);
        RaceSetup::of(&settings, 0)
    }

    #[test]
    fn a_free_run_is_free_roam_at_minimum_traffic_and_medium() {
        let setup = chosen();
        // What the relaunch carries (`boot_request`) reads back a Free Run.
        assert_eq!(RaceSetup::parse(&setup.format()), Some(setup));
        let run = FreeRun::of(&setup).expect("a Free Run");
        assert_eq!(
            run,
            FreeRun {
                traffic: 1,
                difficulty: 1,
                racers: 3
            }
        );
        assert_eq!(run.traffic_level(), Some(1));
        let none = FreeRun { traffic: 0, ..run };
        assert_eq!(none.traffic_level(), None);
        assert_eq!(none.traffic_count(&[]), Some(0));
    }

    #[test]
    fn only_kind_9_on_track_4000_is_a_free_run() {
        let mut setup = chosen();
        setup.track = 4001;
        assert_eq!(FreeRun::of(&setup), None);
        let mut settings = Settings::initial();
        quick_race::select_kind(&mut settings, SESSION, kind::CIRCUIT);
        assert_eq!(FreeRun::of(&RaceSetup::of(&settings, 0)), None);
    }

    #[test]
    fn the_careers_gates_are_session_1s() {
        assert!(career_free_roam(CAREER_SESSION, FREE_ROAM_KIND));
        assert!(!career_free_roam(SESSION, FREE_ROAM_KIND));
        assert!(!career_free_roam(CAREER_SESSION, 1));
        assert!(outrun_pays(CAREER_SESSION) && !outrun_pays(SESSION));
    }

    /// Track 4000's count at Minimum, from GLOBALB when it is there: fewer
    /// than the career's free roam (level 3).
    #[test]
    fn minimum_traffic_is_track_4000s_first_level() {
        let Some(path) = crate::nis_bundle::game_file("GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let globalb = std::fs::read(path).unwrap();
        let run = FreeRun::of(&chosen()).unwrap();
        let count = run.traffic_count(&globalb).expect("track 4000's record");
        let career = crate::traffic::free_roam_count(&globalb).unwrap();
        assert!(count <= career, "{count} against {career}");
    }
}
