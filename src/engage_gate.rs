//! Free roam's engage gates as the original keeps them: which zones a
//! player's car meets at all, which of them a running task leaves open, and
//! when the world's tips and cash pay.
//!
//! - **The career's free roam** (`0x500B60`: session `0x850078` 1 and race
//!   kind `0x89E7B0` 0). The player's zone scan (`0x5EB040`, the key zones
//!   of types 13 to 15 through `0x527800`), its tips (type 18, `0x5EB0E3`)
//!   and cash (type 19, `0x5EB11E`), and the engage action's event branch
//!   (`0x602BD0` case `0xBF`) all wait on it. An outrun's start writes kind 7
//!   (`0x607180`), so in an outrun no race, door, shoot or meeting is offered
//!   or engaged, no shop found by its door, and no tip or cash paid; the
//!   event markers' kind gate (`0x605780`) clears them all as in a race.
//! - **A running task** (`career+0xC08`, the task's row; `0x501690` on
//!   `0x85B940` reads its `+8`). The tips and cash wait on none running
//!   (`0x5EB0F1`, `0x5EB12C`). A zone entered while one runs is offered
//!   only when it is the task's target (`0x532A50`'s second branch): the
//!   shop whose hash (`+0x38`) or the objective whose hash (`+0x20`) is the
//!   row's resource (`+0xC`); a race or a meeting never. The zone is still
//!   the player's (`+0x9AC`), so a shop is still found at its door
//!   (`0x5EAFB0` -> `0x512FF0` before the test), and the engage falls
//!   through to the outrun's branch.

/// The race kind (`0x89E7B0`) the port's state stands for: an outrun's 7
/// (`0x607180`) while one runs, free roam's 0 otherwise (a race has its own
/// world in the port, and its own gates).
pub fn race_kind(outrun: bool) -> u32 {
    if outrun {
        OUTRUN_KIND
    } else {
        FREE_ROAM_KIND
    }
}

/// `0x89E7B0` in an outrun (`0x607180`).
pub const OUTRUN_KIND: u32 = 7;

/// `0x89E7B0` in free roam.
pub const FREE_ROAM_KIND: u32 = 0;

/// What a key zone offers (`0x527800`'s slots): a race (`+4`, `0x527780`),
/// a shop (`+8`, `0x4FFE60`) by its hash, an objective's photographer
/// (`+0xC`, `0x4FFFC0`) by its hash, a meeting (`+0x10`, `0x512A10`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Race,
    Shop(u32),
    Shoot(u32),
    Meeting,
}

/// `0x532A50` with a task running (`task_resource`, the row's `+0xC`): only
/// the shop or the objective the task names; with none, every offer goes to
/// its own test (the caller's).
pub fn task_admits(task_resource: Option<u32>, offer: Offer) -> bool {
    match task_resource {
        None => true,
        Some(resource) => match offer {
            Offer::Shop(hash) | Offer::Shoot(hash) => hash == resource,
            Offer::Race | Offer::Meeting => false,
        },
    }
}

/// `0x5EB040`'s tip and cash blocks: the career's free roam (`0x500B60`)
/// and no task running (`0x501690`).
pub fn pickups_open(career_free_roam: bool, task_running: bool) -> bool {
    career_free_roam && !task_running
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outrun_is_kind_7_and_closes_the_career_free_roam() {
        assert_eq!(race_kind(false), 0);
        assert_eq!(race_kind(true), 7);
        // `0x500B60`: session 1 and kind 0 only.
        let free_roam = |kind: u32| kind == FREE_ROAM_KIND;
        assert!(free_roam(race_kind(false)));
        assert!(!free_roam(race_kind(true)));
    }

    #[test]
    fn an_outrun_clears_the_event_markers() {
        use crate::event_markers::{frame_gate, FrameAction};
        // `0x605780`: kind 0 marks, an outrun's 7 clears every context.
        assert_eq!(
            frame_gate(true, true, race_kind(false), 0, 1, true),
            FrameAction::Select
        );
        assert_eq!(
            frame_gate(true, true, race_kind(true), 0, 1, true),
            FrameAction::ClearAll
        );
    }

    #[test]
    fn a_running_task_admits_only_its_target() {
        let (shop, other) = (0x1111_0000, 0x2222_0000);
        // No task: every offer to its own test.
        for offer in [
            Offer::Race,
            Offer::Shop(shop),
            Offer::Shoot(shop),
            Offer::Meeting,
        ] {
            assert!(task_admits(None, offer));
        }
        // A task naming the shop: its door alone.
        assert!(task_admits(Some(shop), Offer::Shop(shop)));
        assert!(!task_admits(Some(shop), Offer::Shop(other)));
        assert!(!task_admits(Some(shop), Offer::Shoot(other)));
        assert!(!task_admits(Some(shop), Offer::Race));
        assert!(!task_admits(Some(shop), Offer::Meeting));
        // A task naming an objective: its photographer's zone alone.
        assert!(task_admits(Some(other), Offer::Shoot(other)));
        // A row with no resource (0) admits nothing.
        assert!(!task_admits(Some(0), Offer::Shop(shop)));
        assert!(!task_admits(Some(0), Offer::Race));
    }

    #[test]
    fn tips_and_cash_wait_on_free_roam_and_no_task() {
        assert!(pickups_open(true, false));
        assert!(!pickups_open(true, true));
        assert!(!pickups_open(false, false));
    }
}
