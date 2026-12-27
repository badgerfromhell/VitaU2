//! A career race's post (`0x54C940`, `tools/research-push/RACE_FRAME.md`
//! B): the original pays and marks a race at the post-race menu's exit, not
//! at its results. At the results (`0x60AAA0` to `0x54CA60`) it registers a
//! win in its stage's arrays (`0x513390`) for the pages and the sponsor
//! offer to read, and pays nothing; the registration stays when the post
//! never comes (`0x541A10` writes no block: the save's `registered`).
//! Return to Explore (`0x54C9D0`), Quit and the World Map (`0x54CA40`) post
//! it (`0x541420`, a loss `0x528500`), but Return to Explore with a
//! tournament's round left abandons it (`0x4A3DF0`, `0x513950`: no post);
//! Restart (`0x541A10`) and Next Race (`0x541580`) leave it unposted; Race
//! Stats and Replay come back to the menu.

use crate::race_results::Choice;

/// What a post-race menu choice does to the race's post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Paid and marked (`0x54C940`).
    Post,
    /// Left unposted: its pay and mark lost (`0x541A10`, `0x541580`).
    Forfeit,
    /// A tournament left with rounds to run: the event cleared, the race
    /// record inactive, back to free roam with no post and no outro
    /// (`0x4A3DF0`, `0x513950`).
    Abandon,
    /// Back to the menu, the post still to come.
    Keep,
}

impl Exit {
    /// The post (`0x54CA40`, `0x54C9D0`) and the abandon (`0x513950`) clear
    /// the race record and with it a tournament's rounds; Restart
    /// (`0x541A10`) keeps them, Next Race (`0x541580`) moves on.
    pub fn ends_tournament(self) -> bool {
        matches!(self, Exit::Post | Exit::Abandon)
    }
}

/// `0x4F39A0`'s exits and the post; `tournament_left` is `0x503080`, a
/// career round with a next one.
pub fn exit(choice: Choice, tournament_left: bool) -> Exit {
    match choice {
        Choice::ReturnToExplore if tournament_left => Exit::Abandon,
        Choice::ReturnToExplore | Choice::Quit | Choice::WorldMap => Exit::Post,
        Choice::Restart | Choice::NextRace => Exit::Forfeit,
        Choice::Stats | Choice::Replay => Exit::Keep,
    }
}

/// A finished career race's post, held from its results to the menu's
/// exit.
#[derive(Clone, Debug, PartialEq)]
pub struct Post {
    pub hash: u32,
    pub name: String,
    pub place: u32,
    /// The cash it pays (`0x532E50`): 0 once won before, from the crib's
    /// World Map (`career_race::pays`) or a round short of its tournament's
    /// end.
    pub reward: i64,
    /// A first win: marked won, its messages, the career's arrays and
    /// stage (`0x541420`'s steps after the cash).
    pub won_now: bool,
    pub won_before: bool,
    /// The reputation into its authored stage (`0x513FE0`, `0x512B50`).
    pub reputation: Option<(usize, f32)>,
    pub quick: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x4F39A0`: Return, Quit and the World Map post; Return with a
    /// tournament's round left abandons; Restart and Next Race forfeit;
    /// Stats and Replay keep the post for later.
    #[test]
    fn the_exits_post_or_forfeit() {
        assert_eq!(exit(Choice::ReturnToExplore, false), Exit::Post);
        assert_eq!(exit(Choice::ReturnToExplore, true), Exit::Abandon);
        assert_eq!(exit(Choice::Quit, false), Exit::Post);
        assert_eq!(exit(Choice::Quit, true), Exit::Post);
        assert_eq!(exit(Choice::WorldMap, false), Exit::Post);
        assert_eq!(exit(Choice::Restart, true), Exit::Forfeit);
        assert_eq!(exit(Choice::NextRace, false), Exit::Forfeit);
        assert_eq!(exit(Choice::Stats, true), Exit::Keep);
        assert_eq!(exit(Choice::Replay, false), Exit::Keep);
    }

    /// The post and the abandon end a tournament; a Restart, Next Race,
    /// Race Stats and Replay keep it.
    #[test]
    fn the_post_and_the_abandon_end_a_tournament() {
        assert!(Exit::Post.ends_tournament() && Exit::Abandon.ends_tournament());
        assert!(!Exit::Forfeit.ends_tournament() && !Exit::Keep.ends_tournament());
        assert!(exit(Choice::Quit, true).ends_tournament());
        for choice in [
            Choice::Restart,
            Choice::NextRace,
            Choice::Stats,
            Choice::Replay,
        ] {
            assert!(!exit(choice, true).ends_tournament(), "{choice:?}");
        }
    }
}
