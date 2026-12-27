//! The grid's order (`0x5264A0`): which of the track's slots each car of a
//! race starts on. Each car's descriptor (`0x89E810`, stride `0x940`) holds
//! its role at `+3`, from 1, and the grid's allocation (`0x6065B0` ->
//! `0x606480`) puts on slot `i` (from 0) the car whose role is `i + 1`.
//!
//! - **The order a race asks for**: the career's by the event's race type
//!   (`0x5322E0`, `+0x0F`): circuits, sprints and drags (0, 1, 4) order 3,
//!   Street X and drifts (2, 5) order 2, type 3 order 1, any other none.
//!   Quick Race's by its kind's setup (`0x53FC20`): circuits, sprints and
//!   Lap KO (`0x53F150`) and drags (`0x53F690`) 3; Street X (`0x53F370`),
//!   drifts (`0x53F830`) and U.R.L. (`0x53FA40`) 2. So Quick Race's are the
//!   career's by race type, but for its U.R.L., which is 2.
//! - **Order 1** the humans first, then the AI, each in the order the cars
//!   were made (the player 0, then the event's opponents in turn); **order
//!   2** the AI first, the humans last; **order 3** as 1, then with one
//!   human and any AI (`0x4FEDE0`) the player's role swapped with that of
//!   the car `0x43C1C0(cars)` draws, the player itself among them: the
//!   player on any slot, each as likely.
//! - **A U.R.L. tournament's later rounds** (the career's only, `0x850078`
//!   1; more than one round, the current not the first): the player's rank
//!   in the round before (its round record's participant `+0x00`, the
//!   standings' `+0x0A` as `0x515DB0` copied it at the round's end) becomes
//!   its role, swapped with the car that holds it (`0x4FED50`), with more
//!   than one car. Whatever the order drew first, the player starts where
//!   it finished.
//! - `0x864FE4` and `0x864FE8`, a role forced on each human, have no writer
//!   in the code: 0, never applied. With no order (no call) the roles stay
//!   as the cars were made, the player's first (ours: the descriptors' own
//!   bytes are not read).

/// `0x5264A0`'s parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// 1: the humans first.
    HumansFirst,
    /// 2: the AI first, the humans last.
    AiFirst,
    /// 3: the humans first, then the player swapped with a car drawn.
    Random,
}

/// The order a race's setup asks for: `race_type` the event's (`+0x0F`), a
/// Quick Race's the kind's; `quick_url` a Quick Race's U.R.L.
pub fn order(race_type: u8, quick_url: bool) -> Option<Order> {
    if quick_url {
        return Some(Order::AiFirst);
    }
    match race_type {
        0 | 1 | 4 => Some(Order::Random),
        2 | 5 => Some(Order::AiFirst),
        3 => Some(Order::HumansFirst),
        _ => None,
    }
}

/// Each car's role, from 1: the player's first, then the opponents' in the
/// order they were made. `cars` cars in all; `state` the generator's state
/// for order 3's draw (`0x43C1C0`: `state % cars`); `previous` the player's
/// rank in a U.R.L. tournament's round before ([`tournament_rank`]), 0 for
/// none.
pub fn roles(order: Option<Order>, cars: usize, state: u32, previous: u8) -> Vec<u8> {
    let cars = cars.min(usize::from(u8::MAX));
    let mut roles: Vec<u8> = match order {
        Some(Order::AiFirst) => (0..cars)
            .map(|car| if car == 0 { cars as u8 } else { car as u8 })
            .collect(),
        _ => (1..=cars as u8).collect(),
    };
    if order == Some(Order::Random) && cars > 1 {
        let drawn = (state % cars as u32) as usize;
        roles.swap(0, drawn);
    }
    if previous != 0 && cars > 1 && roles[0] != previous {
        if let Some(holder) = roles.iter().position(|&role| role == previous) {
            roles.swap(0, holder);
        }
    }
    roles
}

/// An online race's roles (`0x601EB0`): each player's its number in the game
/// plus one, whatever the race's mode; `you` the player's own, `others` the
/// opponents' in turn. The number is the network slot, so every console puts
/// each car on the same slot (a slot left empty stays so).
pub fn online_roles(you: u8, others: &[u8]) -> Vec<u8> {
    std::iter::once(you)
        .chain(others.iter().copied())
        .map(|number| number.saturating_add(1))
        .collect()
}

/// The track slot of car `car` (0 the player): its role less one; a car
/// with no role (free roam's racers) its own index.
pub fn slot(roles: &[u8], car: usize) -> usize {
    roles
        .get(car)
        .map_or(car, |&role| usize::from(role).saturating_sub(1))
}

/// `0x5264A0`'s U.R.L. read: in a tournament's round after the first, of
/// more than one, the player's rank in the round before, from the rounds
/// kept for `event`; 0 otherwise.
pub fn tournament_rank(
    kept: Option<&crate::career_tournament::Tournament>,
    event: u32,
    rounds: usize,
    round: usize,
) -> u8 {
    if rounds < 2 || round == 0 || round >= rounds {
        return 0;
    }
    kept.filter(|t| t.event == event)
        .and_then(|t| t.places.get(round - 1))
        .and_then(|places| places.first().copied())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career_tournament::Tournament;

    /// Every console of an online race has each player on the same slot.
    #[test]
    fn an_online_grid_is_the_same_on_every_console() {
        let players = [0u8, 1, 3];
        for you in players {
            let others: Vec<u8> = players.into_iter().filter(|&p| p != you).collect();
            let roles = online_roles(you, &others);
            assert_eq!(slot(&roles, 0), usize::from(you));
            for (index, &other) in others.iter().enumerate() {
                assert_eq!(slot(&roles, index + 1), usize::from(other));
            }
        }
    }

    #[test]
    fn the_race_types_ask_for_the_originals_orders() {
        // `0x5322E0`'s switch.
        for race_type in [0, 1, 4] {
            assert_eq!(order(race_type, false), Some(Order::Random));
        }
        for race_type in [2, 5] {
            assert_eq!(order(race_type, false), Some(Order::AiFirst));
        }
        assert_eq!(order(3, false), Some(Order::HumansFirst));
        assert_eq!(order(6, false), None);
        // `0x53FA40`: Quick Race's U.R.L., a circuit, the player last.
        assert_eq!(order(0, true), Some(Order::AiFirst));
    }

    #[test]
    fn street_x_and_drift_put_the_player_last() {
        assert_eq!(roles(Some(Order::AiFirst), 4, 7, 0), [4, 1, 2, 3]);
        assert_eq!(roles(Some(Order::AiFirst), 1, 7, 0), [1]);
        assert_eq!(slot(&roles(Some(Order::AiFirst), 4, 7, 0), 0), 3);
    }

    #[test]
    fn order_one_and_none_keep_the_player_on_the_pole() {
        assert_eq!(roles(Some(Order::HumansFirst), 4, 7, 0), [1, 2, 3, 4]);
        assert_eq!(roles(None, 3, 7, 0), [1, 2, 3]);
    }

    #[test]
    fn order_three_swaps_the_player_with_the_car_drawn() {
        // `0x4FEDE0`: draw `state % cars`, the player itself among them.
        assert_eq!(roles(Some(Order::Random), 4, 8, 0), [1, 2, 3, 4]);
        assert_eq!(roles(Some(Order::Random), 4, 9, 0), [2, 1, 3, 4]);
        assert_eq!(roles(Some(Order::Random), 4, 10, 0), [3, 2, 1, 4]);
        assert_eq!(roles(Some(Order::Random), 4, 11, 0), [4, 2, 3, 1]);
        // Alone, no draw.
        assert_eq!(roles(Some(Order::Random), 1, 11, 0), [1]);
        // Every slot is reached, each once over a full turn of the state.
        let mut seen = [0usize; 4];
        for state in 0..400u32 {
            seen[slot(&roles(Some(Order::Random), 4, state, 0), 0)] += 1;
        }
        assert_eq!(seen, [100; 4]);
    }

    #[test]
    fn a_later_round_starts_the_player_where_it_finished() {
        // `0x4FED50(0, rank)` after the draw: the player takes the rank's
        // role, its holder the player's.
        assert_eq!(roles(Some(Order::Random), 4, 10, 2), [2, 3, 1, 4]);
        assert_eq!(roles(Some(Order::Random), 4, 8, 4), [4, 2, 3, 1]);
        assert_eq!(roles(Some(Order::Random), 4, 10, 3), [3, 2, 1, 4]);
        // A rank no car holds changes nothing; alone, nothing either.
        assert_eq!(roles(Some(Order::Random), 3, 9, 5), [1, 2, 3]);
        assert_eq!(roles(Some(Order::Random), 1, 8, 1), [1]);
    }

    #[test]
    fn the_rank_is_the_round_befores_and_only_a_tournaments() {
        let mut t = Tournament::new(0xABCD, 3, 5);
        t.record(vec![3, 1, 2, 4]);
        t.advance();
        assert_eq!(tournament_rank(Some(&t), 0xABCD, 3, 1), 3);
        // The first round, a single round, another event, none kept.
        assert_eq!(tournament_rank(Some(&t), 0xABCD, 3, 0), 0);
        assert_eq!(tournament_rank(Some(&t), 0xABCD, 1, 1), 0);
        assert_eq!(tournament_rank(Some(&t), 0x1234, 3, 1), 0);
        assert_eq!(tournament_rank(None, 0xABCD, 3, 1), 0);
        // A round with no places kept before it.
        assert_eq!(tournament_rank(Some(&t), 0xABCD, 3, 2), 0);
    }

    #[test]
    fn a_car_without_a_role_keeps_its_index() {
        let roles = roles(Some(Order::Random), 3, 11, 0);
        assert_eq!(roles, [3, 2, 1]);
        assert_eq!(
            (0..4).map(|car| slot(&roles, car)).collect::<Vec<_>>(),
            [2, 1, 0, 3]
        );
    }
}
