//! Lap knockout (item 175; R5 in `tools/research-races/RACES.md`,
//! `r5_race_type_vectors.py`): a Quick Race's circuit with Lap KO on runs
//! as race kind 3 (`0x89E7B0`), and its racers go out from the back.
//!
//! - **The kind** (`0x53F150`, and Street X's `0x53F370` alike): 3 for the
//!   Quick Race's session (`0x850078` 2), a circuit (`0x83AAB4` 0) and Lap
//!   KO on (`0x83AAD4`), else 1 ([`race_kind`]). A career race never is.
//! - **The knockout** (`0x607926` to `0x6079D9`, after the standings' sort
//!   `0x5EEC80`): a racer of the sorted standings that made a lap this
//!   update (`+0x0D`) with its laps (`+9`) and its place (`+0x0A`) summing
//!   to the racers (`race+0x24`) knocks out every racer behind it with no
//!   result (`+0x10`): result 3 at its own place, `0x606CB0(j, j + 1, no
//!   driver, 3)` ([`knock_out`]). Four racers over three laps: the third's
//!   first lap puts the fourth out, the second's second lap the third, the
//!   winner's last the second.
//! - **The close** (`0x608CA0`'s kind 3 branch, the race's end
//!   `0x60AAA0`): from the back, each racer still without a result takes
//!   its own place, result 3 but the first's 1 ([`close_one`]); its laps
//!   byte is set to `6 - place` (ours: not kept, nothing the port reads
//!   uses it).
//! - **The count** (`0x4EBB10`): kind 3's HUD counts the racers with no
//!   result, `race+0x24 - race+0x28` ([`shown_racers`]).
//! - **The pages**: a knocked-out racer's record keeps no finish
//!   (`0x516104`, `race_stats::snapshot_finish`), so the results and Race
//!   Stats read 0.00; its Race Stats time behind and the board's row say
//!   Knocked Out (`0x4A4380`, `0x4AA9F0`), its laps not run rank last
//!   (`0x503360`). The player's own knockout ends its race: "You were
//!   knocked out!" (`0x4C7F00`, `0x1B59940C`), then the post-race pages.
//!
//! Each knockout's finish is the setter's projection (`0x5F7EC0` under
//! kind 3), never shown: the record zeroes it.

use crate::ai_test_race::Standings;

/// `0x89E7B0`: Lap KO's race kind, and the circuit-like races' other.
pub const KIND: u32 = 3;
pub const ORDINARY: u32 = 1;
/// The result a knockout gives (`0x606CB0`'s code 3), and a finish's.
pub const KNOCKED_OUT: u8 = 3;
pub const FINISHED: u8 = 1;
/// `0x850078`'s Quick Race session and `0x83AAB4`'s circuit.
const QUICK_SESSION: u32 = 2;
const CIRCUIT: u32 = 0;

/// `0x53F150`: the race kind a circuit-like setup selects, 3 (Lap KO) for
/// a Quick Race's circuit with the option's byte (`0x83AAD4`) set, else 1.
pub fn race_kind(session: u32, quick_kind: u32, lap_ko: u8) -> u32 {
    if session == QUICK_SESSION && quick_kind == CIRCUIT && lap_ko != 0 {
        KIND
    } else {
        ORDINARY
    }
}

/// One racer of the sorted standings as the knockout reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// A lap made this update (`+0x0D`).
    pub fresh: bool,
    /// The laps made (`+9`).
    pub laps: i8,
    /// Its place, from 1 (`+0x0A`).
    pub place: i8,
    /// Its result (`+0x10`), 0 for none.
    pub result: u8,
    /// Its car has a driver (`car+0x18` not null).
    pub driver: bool,
}

/// One racer knocked out: its index in the standings, its place there
/// (`0x606CB0`'s first two arguments) and whether its car has no driver
/// (the third).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Out {
    pub index: usize,
    pub place: u32,
    pub no_driver: bool,
}

/// `0x607926..0x6079D9`: in race kind `kind`, the racers `entries` (the
/// sorted standings) knock out. Each one in order with a lap made and its
/// laps and place summing to the racers puts out every later one with no
/// result, at its own place; each result written is seen by the later
/// racers' turns.
pub fn knock_out(kind: u32, entries: &mut [Entry]) -> Vec<Out> {
    let mut out = Vec::new();
    let racers = entries.len();
    if kind != KIND {
        return out;
    }
    for at in 0..racers {
        let entry = entries[at];
        if !entry.fresh || i32::from(entry.laps) + i32::from(entry.place) != racers as i32 {
            continue;
        }
        for (tail, behind) in entries.iter_mut().enumerate().skip(at + 1) {
            if behind.result == 0 {
                behind.result = KNOCKED_OUT;
                out.push(Out {
                    index: tail,
                    place: tail as u32 + 1,
                    no_driver: !behind.driver,
                });
            }
        }
    }
    out
}

/// One update's knockout over `standings`, sorted this update, with each
/// racer's laps made now (`laps` by racer, racer 0 the player): the lap
/// counter's news ([`Standings::laps_made`]) read, every racer knocked out
/// given its place and result 3. The racers knocked out, with their
/// places and `0x606CB0`'s third argument, the race-over ghost: no driver
/// (`car+0x18`), every opponent; the player's car has one.
pub fn update(standings: &mut Standings, laps: &[i32]) -> Vec<(usize, u32, bool)> {
    let fresh = standings.laps_made(laps);
    let order = standings.order().to_vec();
    let mut entries: Vec<Entry> = order
        .iter()
        .enumerate()
        .map(|(at, &racer)| Entry {
            fresh: fresh.get(racer).copied().unwrap_or(false),
            laps: standings.laps(racer).clamp(0, i32::from(i8::MAX)) as i8,
            place: (at + 1).min(i8::MAX as usize) as i8,
            result: standings.result(racer),
            driver: racer == 0,
        })
        .collect();
    knock_out(KIND, &mut entries)
        .into_iter()
        .filter_map(|out| {
            let racer = order[out.index];
            standings
                .assign(racer, out.place as u8, KNOCKED_OUT)
                .then_some((racer, out.place, out.no_driver))
        })
        .collect()
}

/// `0x608CA0`'s kind 3 result for a racer closed at `place`: the first
/// finishes, the rest are knocked out.
pub fn close_result(place: u32) -> u8 {
    if place == 1 {
        FINISHED
    } else {
        KNOCKED_OUT
    }
}

/// `0x608CA0`'s kind 3 branch for one racer still running, the caller
/// walking the standings from the back: its own place and the close's
/// result ([`close_result`]), which it returns.
pub fn close_one(standings: &mut Standings, racer: usize) -> u8 {
    let place = standings.place(racer);
    let code = close_result(place);
    standings.assign(racer, place as u8, code);
    code
}

/// The racers the HUD's position counts (`0x4EBB10`): in kind 3 those with
/// no result yet (`race+0x24 - race+0x28`), in any other all of them.
pub fn shown_racers(kind: u32, racers: u32, results: u32) -> u32 {
    if kind == KIND {
        racers.saturating_sub(results)
    } else {
        racers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Lap KO of four over three laps, the player leading: the third's
    /// first lap puts the fourth out, the second's second lap the third,
    /// the player's finish the second; the HUD's count falls with each.
    #[test]
    fn four_racers_go_out_from_the_back() {
        let mut standings = Standings::new(4);
        standings.sort(&[0.5, 0.4, 0.3, 0.2]);
        assert!(update(&mut standings, &[0, 0, 0, 0]).is_empty());
        // The leader's and the second's first laps alone put no one out.
        standings.sort(&[1.05, 1.01, 0.9, 0.8]);
        assert!(update(&mut standings, &[1, 1, 0, 0]).is_empty());
        standings.sort(&[1.2, 1.15, 1.02, 0.9]);
        assert_eq!(update(&mut standings, &[1, 1, 1, 0]), vec![(3, 4, true)]);
        assert_eq!((standings.result(3), standings.finish[3]), (3, 4));
        assert_eq!(shown_racers(KIND, 4, standings.results()), 3);
        // Its laps go on (`+9` its most): a lap made after is no knockout's.
        standings.sort(&[2.1, 2.05, 1.6, 1.2]);
        assert_eq!(update(&mut standings, &[2, 2, 1, 1]), vec![(2, 3, true)]);
        assert_eq!(standings.place(3), 4, "the knocked out stay behind");
        standings.sort(&[3.01, 2.9, 1.8, 1.2]);
        assert_eq!(standings.finished(0), 1);
        assert_eq!(update(&mut standings, &[3, 2, 1, 1]), vec![(1, 2, true)]);
        assert_eq!(
            [0, 1, 2, 3].map(|racer| (standings.result(racer), standings.finish[racer])),
            [(1, 1), (3, 2), (3, 3), (3, 4)]
        );
        assert_eq!(shown_racers(KIND, 4, standings.results()), 0);
        assert_eq!(shown_racers(ORDINARY, 4, standings.results()), 4);
        // Another race kind knocks no one out.
        let mut entries = [Entry {
            fresh: true,
            laps: 1,
            place: 1,
            ..Entry::default()
        }; 2];
        assert!(knock_out(ORDINARY, &mut entries).is_empty());
    }

    /// A photo finish on the last lap: the winner's finish given before
    /// the frame's sort (the port's order) still ranks it on the lap it has
    /// just made, as the original's finish (`0x608C48`) follows the sort
    /// (`0x60791A`) and the knockout (`0x6079AF`), so the runner-up a
    /// frame's travel behind is knocked out at its place, result 3.
    #[test]
    fn a_photo_finish_knocks_out_the_runner_up() {
        let mut standings = Standings::new(4);
        standings.sort(&[1.2, 1.15, 1.02, 0.9]);
        assert_eq!(update(&mut standings, &[1, 1, 1, 0]), vec![(3, 4, true)]);
        standings.sort(&[2.1, 2.05, 1.6, 1.2]);
        assert_eq!(update(&mut standings, &[2, 2, 1, 1]), vec![(2, 3, true)]);
        standings.sort(&[2.98, 2.9795, 1.6, 1.2]);
        assert!(update(&mut standings, &[2, 2, 1, 1]).is_empty());
        // The player crosses; the runner-up has passed its last progress.
        assert_eq!(standings.finished(0), 1);
        standings.sort(&[3.0001, 2.9801, 1.6, 1.2]);
        assert_eq!(standings.place(0), 1);
        assert_eq!(update(&mut standings, &[3, 2, 1, 1]), vec![(1, 2, true)]);
        assert_eq!(
            [0, 1, 2, 3].map(|racer| (standings.result(racer), standings.finish[racer])),
            [(1, 1), (3, 2), (3, 3), (3, 4)]
        );
        // Kept from there: a finished racer's progress no longer moves.
        standings.sort(&[0.1, 3.5, 1.6, 1.2]);
        assert_eq!(standings.place(0), 1);
    }

    /// The player out last on lap one, the close from the back: the third
    /// and second knocked out at their places, the first finished.
    #[test]
    fn the_close_finishes_the_first_alone() {
        let mut standings = Standings::new(4);
        standings.sort(&[0.9, 1.2, 1.1, 1.0]);
        assert_eq!(update(&mut standings, &[0, 1, 1, 1]), vec![(0, 4, false)]);
        assert!(standings.has_finished(0));
        let mut running: Vec<usize> = (1..4).filter(|&r| !standings.has_finished(r)).collect();
        running.sort_by_key(|&racer| standings.place(racer));
        running.reverse();
        let codes: Vec<u8> = running
            .iter()
            .map(|&racer| close_one(&mut standings, racer))
            .collect();
        assert_eq!(codes, [3, 3, 1]);
        assert_eq!(
            [0, 1, 2, 3].map(|racer| (standings.result(racer), standings.finish[racer])),
            [(3, 4), (1, 1), (3, 2), (3, 3)]
        );
        assert_eq!((close_result(1), close_result(2)), (1, 3));
    }
}
