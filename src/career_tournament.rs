//! The U.R.L. tournaments' rounds (research note N65, R1 and R3): an event
//! with more than one track slot runs a round on each, the same racers in
//! every round, and is won on the rounds' points together.
//!
//! - **The rounds** (R1): the event's track slots (`+0x18 + 4 i`), a round
//!   record each in the race record `career+0xD24` (from its `+0x54`, so
//!   `career+0xD78 + 0xD24 i`), the current round (`+0x34E4`) and their
//!   count (`+0x34E8`). They survive the next round's track load
//!   (`0x541580`, flow 10), never the save (`0x514530`, `0x529230`); every
//!   engage builds them afresh from the first round (`0x541160` and
//!   `0x5410E0` -> `0x532EA0`). Accept on the results' Next Race
//!   (`0x4BEC90`, `0x513FA0`) moves the current round on (`0x541580`,
//!   `0x525D10`).
//! - **The ends**: the post (`0x54CA40`, `0x54C9D0`) and the abandon
//!   (`0x513950`) clear the record (`+0xD25`); Restart reruns only the
//!   current round (`0x541A10`), every round before it kept.
//! - **The points** (`0x513EB0`): 8, 6, 4, 3, 2, 1 and 0 for the places,
//!   summed over the rounds finished (state 3 or 4).
//! - **The winner** (`0x528710`): the most points; the player (racer 0)
//!   wins a tie.
//! - **Won** (`0x5287A0`): every round finished and, with more than one,
//!   the player the winner on points; a single round's first place is not
//!   enough. The event's cash, its messages, its registration and the
//!   stage's gate come only then (`0x541420`, once).
//!
//! The racers are kept by the round-one seed their picks drew from (ours:
//! the port relaunches for each race, and the original keeps one roster's
//! entrant IDs, R4's `0x5264A0`).

/// `0x54CA60` at the results: the live results into the current round
/// (status 3). The tournament is kept when it is `event`'s, else begun with
/// `seed`; it stays after its last round's results: Restart reruns only the
/// current round (`0x541A10`), and the post or the abandon ends it. A kept
/// tournament keeps its seed: the racers are the engage's (`0x532EA0`) until
/// the next engage.
pub fn round_over(
    saved: &mut Option<Tournament>,
    event: u32,
    rounds: usize,
    round: usize,
    seed: u32,
    places: Vec<u8>,
) -> &Tournament {
    let t = saved.get_or_insert_with(|| Tournament::new(event, rounds, seed));
    if t.event != event {
        *t = Tournament::new(event, rounds, seed);
    }
    t.round = round;
    t.record(places);
    t
}

/// `0x513EB0`'s points by place, first to seventh.
pub const RANK_POINTS: [u32; 7] = [8, 6, 4, 3, 2, 1, 0];

/// A tournament under way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tournament {
    /// The event's name hash.
    pub event: u32,
    /// Its track slots, the rounds.
    pub rounds: usize,
    /// The current round's index.
    pub round: usize,
    /// The racers' picks' seed, the first round's.
    pub seed: u32,
    /// Each finished round's places, 1 first, by racer (0 the player).
    pub places: Vec<Vec<u8>>,
}

impl Tournament {
    pub fn new(event: u32, rounds: usize, seed: u32) -> Self {
        Tournament {
            event,
            rounds: rounds.max(1),
            round: 0,
            seed,
            places: Vec::new(),
        }
    }

    /// The current round finished with these places (racer 0 first).
    pub fn record(&mut self, places: Vec<u8>) {
        self.places.truncate(self.round);
        self.places.push(places);
    }

    /// `0x513EB0`: each racer's points over the rounds finished.
    pub fn points(&self) -> Vec<u32> {
        let racers = self.places.iter().map(Vec::len).max().unwrap_or(0);
        (0..racers)
            .map(|racer| {
                self.places
                    .iter()
                    .filter_map(|round| round.get(racer))
                    .map(|&place| {
                        RANK_POINTS
                            .get(usize::from(place).wrapping_sub(1))
                            .copied()
                            .unwrap_or(0)
                    })
                    .sum()
            })
            .collect()
    }

    /// `0x528710`: the racer with the most points, racer 0 on a tie.
    pub fn winner(&self) -> Option<usize> {
        let points = self.points();
        let most = *points.iter().max()?;
        points.iter().position(|&p| p == most)
    }

    /// Every round finished.
    pub fn complete(&self) -> bool {
        self.places.len() >= self.rounds
    }

    /// `0x5287A0`: every round finished, the player first in a single round
    /// or the winner on points over several.
    pub fn won(&self) -> bool {
        if !self.complete() {
            return false;
        }
        if self.rounds == 1 {
            return self.places[0].first() == Some(&1);
        }
        self.winner() == Some(0)
    }

    /// `0x513FA0`: a round after the current one, the current one finished.
    pub fn next(&self) -> bool {
        self.places.len() > self.round && self.round + 1 < self.rounds
    }

    /// Accept on Next Race: the next round current.
    pub fn advance(&mut self) {
        if self.next() {
            self.round += 1;
        }
    }

    /// The save's line: `event,rounds,round,seed,places/places`.
    pub fn text(&self) -> String {
        let rounds: Vec<String> = self
            .places
            .iter()
            .map(|round| {
                round
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(".")
            })
            .collect();
        format!(
            "{:08X},{},{},{:08X},{}",
            self.event,
            self.rounds,
            self.round,
            self.seed,
            rounds.join("/")
        )
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().splitn(5, ',');
        let event = u32::from_str_radix(parts.next()?, 16).ok()?;
        let rounds = parts.next()?.parse().ok()?;
        let round = parts.next()?.parse().ok()?;
        let seed = u32::from_str_radix(parts.next()?, 16).ok()?;
        let places = parts
            .next()
            .unwrap_or("")
            .split('/')
            .filter(|round| !round.is_empty())
            .map(|round| {
                round
                    .split('.')
                    .map(|place| place.parse().ok())
                    .collect::<Option<Vec<u8>>>()
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Tournament {
            event,
            rounds,
            round,
            seed,
            places,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Restart of the last round reruns it alone, the rounds before kept,
    /// and decides the event on all three again.
    #[test]
    fn a_restart_of_the_last_round_keeps_the_rounds_before_it() {
        let mut saved = None;
        for (round, places) in [[1u8, 2, 3], [1, 3, 2], [2, 1, 3]].into_iter().enumerate() {
            round_over(&mut saved, 0xA, 3, round, 7, places.to_vec());
        }
        let t = saved.as_ref().unwrap();
        assert!(t.complete() && t.won());
        assert_eq!(t.points(), [22, 18, 14]);
        let t = round_over(&mut saved, 0xA, 3, 2, 9, vec![6, 1, 2]);
        assert_eq!(t.places.len(), 3);
        assert_eq!(t.places[..2], [vec![1, 2, 3], vec![1, 3, 2]]);
        assert!(t.complete());
        assert_eq!(t.points(), [17, 18, 16]);
        assert_eq!(t.winner(), Some(1));
        assert!(!t.won());
        assert_eq!(t.seed, 7);
    }

    /// Begun at its last round, a tournament never completes: why the
    /// results must not drop it.
    #[test]
    fn a_tournament_begun_at_its_last_round_never_completes() {
        let mut saved = None;
        let t = round_over(&mut saved, 0xA, 3, 2, 7, vec![1, 2, 3]);
        assert!(!t.complete() && !t.won() && !t.next());
    }

    /// Another event begins its own.
    #[test]
    fn another_event_begins_its_own() {
        let mut saved = Some(Tournament {
            round: 1,
            places: vec![vec![1, 2]],
            ..Tournament::new(0xA, 3, 7)
        });
        let t = round_over(&mut saved, 0xB, 2, 0, 9, vec![2, 1]);
        assert_eq!((t.event, t.places.len(), t.seed), (0xB, 1, 9));
    }

    /// Three rounds: the player second, first, second against a racer
    /// first, third, first: 6 + 8 + 6 = 20 against 8 + 4 + 8 = 20, a tie
    /// the player wins; one round of three is not the event.
    #[test]
    fn the_rounds_are_won_on_points() {
        let mut t = Tournament::new(0xF874_A551, 3, 7);
        t.record(vec![2, 1, 3]);
        assert!(!t.won() && t.next());
        t.advance();
        t.record(vec![1, 3, 2]);
        t.advance();
        t.record(vec![2, 1, 3]);
        assert!(!t.next());
        assert_eq!(t.points(), vec![20, 20, 14]);
        assert_eq!(t.winner(), Some(0));
        assert!(t.won());
        let back = Tournament::parse(&t.text()).expect("parses");
        assert_eq!(back, t);
    }

    /// A single round is its first place; a round recorded again replaces
    /// itself.
    #[test]
    fn one_round_is_its_first_place() {
        let mut t = Tournament::new(1, 1, 0);
        t.record(vec![2, 1]);
        assert!(!t.won());
        t.record(vec![1, 2]);
        assert_eq!(t.places.len(), 1);
        assert!(t.won());
        let mut lost = Tournament::new(2, 2, 0);
        lost.record(vec![1, 2]);
        lost.advance();
        lost.record(vec![4, 1]);
        assert_eq!(lost.points(), vec![11, 14]);
        assert!(!lost.won());
    }
}
