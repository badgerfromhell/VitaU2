//! The career's flow between a race's results and the next free roam: the
//! pieces `main.rs` runs there, moved here so a host harness plays them
//! (ours: the move, 2026-12-10; the rules are the original's, cited at
//! each), and `career_flow_sweep`, the harness.
//!
//! - [`list_state`]: what the career's list is drawn from (`0x527D30`'s
//!   inputs): the stage, the progress records, the stages' blocks with
//!   their counts and signed sponsor (`+0xE8`), the shops found, the shoots
//!   open (`main.rs`'s `build_career_view`).
//! - [`register_win`]: a first win registered at its results
//!   (`0x54CA60`'s `0x513390`), no post.
//! - [`post`]: the post at the post-race menu's exit (`0x54C940` ->
//!   `0x541420`): the cash and the reputation, the race marked won, the
//!   career rebuilt with its arrays and its stage's gate (`0x513390`,
//!   `0x532C60`, `0x528320`). The messages stay in `main.rs`.
//!
//! The harness (`career_flow_sweep`, ignored) loads each test profile of
//! `vita-build/test-saves/profiles` (`test_saves`) and wins its next races
//! as a career's free roam offers them, through these pieces and the
//! modules `main.rs` calls (the engage's count, the purse, the sponsor
//! offer and its signing, the shoots' rows, the save's text), and after
//! each checks the career against the original's rules, each traced in the
//! reference 1.2 executable (the addresses at each check).
//!
//! Usage: `cargo +nightly test --release --bin pcdrive career_flow_sweep --
//! --ignored --nocapture` (`FLOW_PROFILES=TS2Stock,TS3Mid` for some;
//! `FLOW_RACES=n` races per profile, 200 by default).

use crate::career::{Catalogue, Entry, State};
use crate::career_post::Post;
use crate::career_progress::{Career, BLOCKS, DDAY};
use crate::savegame::SaveGame;

/// What the list's state is built from (`main.rs`'s `build_career_view`).
pub struct ListInput<'a> {
    pub stage: i32,
    pub suv: bool,
    pub owned_suv: bool,
    pub won: &'a [u32],
    pub progress: Option<&'a Career>,
    /// D-Day's selected event and whether the first car is chosen, while
    /// the first night runs (N45).
    pub dday: Option<(u32, bool)>,
    /// The shoots and magazines open (`0x5331C0`, `0x501150`).
    pub open: &'a [u32],
    /// The shops found, on Career; `None` in the Developer mode.
    pub found: Option<&'a [u32]>,
    pub opening_pending: bool,
    pub opening_seen: bool,
    /// The sponsor signed by stage (the save's `sponsors`), 0 for none.
    pub sponsors: &'a [u32],
    /// The outruns won by stage (the save's `outruns`, the blocks' `+0xDC`).
    pub outruns: &'a [i32],
    /// The last list's events by hash, in slot order (the save's `listed`,
    /// the career's `+0x71C8`).
    pub listed: &'a [u32],
}

/// The career's list state, and whether the career's first car is chosen.
pub fn list_state(catalogue: &Catalogue, input: &ListInput) -> (State, bool) {
    // On D-Day (N45) the original's own rules show the shops: before the
    // first car only the car lots (`0x533110`), and B selected empties the
    // list (`0x527D30`). On Career the shops that must be found show once
    // they are (`found`, `0x53340C`); in the Developer mode every shop.
    let mut state = State {
        stage: input.stage.min(6),
        chosen_suv: input.suv,
        owned_suv: input.owned_suv,
        all_shops: input.dday.is_none() && input.found.is_none(),
        selected: input.dday.map_or(0, |(selected, _)| selected),
        // Stage 0's third opening race empties its list (`0x527D30`), and
        // it lists nothing before D-Day's first call (`+0x873F`).
        opening_pending: input.opening_pending,
        opening_seen: input.opening_seen,
        ..State::default()
    };
    let car_chosen = input.dday.is_none_or(|(_, chosen)| chosen);
    // The stages' counts the U.R.L. races and places wait on (N21's blocks).
    if let Some(progress) = input.progress {
        for (to, block) in state.progress.iter_mut().zip(&progress.blocks) {
            *to = block.progress();
        }
    }
    // Each block's signed sponsor (`+0xE8`, written by the signing,
    // `0x532CF0`): the list's selectors 6 to 10 ask the current stage's for
    // its races (`0x527AA0`, `0x5137C0` reading `0x862100 + 0x104 x stage`).
    // Until 2026-12-10 the live list was drawn with none, so a signed
    // sponsor's races were never listed.
    for (to, &hash) in state.progress.iter_mut().zip(input.sponsors) {
        if hash != 0 {
            to.sponsor = catalogue.sponsors.iter().position(|s| s.hash == hash);
        }
    }
    // Each block's outruns won (`+0xDC`, one more at each outrun won in the
    // career, `0x541320`): a special place of kind 2, the unique parts'
    // `STAGE_n_VISUAL_m` and `STAGE_n_PERF_m`, is listed once the current
    // stage's reach its threshold (`0x527970`, from `0x527D30` with the
    // current block). Until 2026-12-10 the live list read 0, so those
    // places were never listed, keyed or marked.
    for (to, &count) in state.progress.iter_mut().zip(input.outruns) {
        to.dc = count;
    }
    // The last list (`+0x71C8`): `0x527D30` lists each of its events again
    // while it is open and of the stage, before the selectors draw, so a
    // race on the maps stays there until won. Until 2026-12-10 the live
    // list started empty at every rebuild, and races moved about the map
    // as others were won.
    state.listed = input
        .listed
        .iter()
        .filter_map(|&hash| catalogue.events.iter().position(|e| e.hash == hash))
        .collect();
    // The races won (N4c): their progress records done (`0x541420`).
    for &hash in input.won {
        state.entries.push(Entry {
            hash,
            kind: 0,
            state: 1,
        });
    }
    if input.stage >= 6 {
        state.entries.push(Entry {
            hash: crate::career::FINAL_EVENT,
            kind: 0,
            state: 1,
        });
    }
    // The shops found (`0x512FF0`).
    state.entries.extend(crate::career::found_entries(
        input.found.unwrap_or_default(),
    ));
    // The shoots open (N46, N6's `0x5331C0`): their records made, type 2
    // state 2, so their photographers' keys show (`0x501150`).
    for &hash in input.open {
        if !state.entries.iter().any(|entry| entry.hash == hash) {
            state.entries.push(Entry {
                hash,
                kind: 2,
                state: 2,
            });
        }
    }
    (state, car_chosen)
}

/// A first win registered in its authored stage's array at its results
/// (`0x54CA60`'s `0x513390`), no save written (the results write nothing);
/// kept by a forfeit. Whether it registered now.
pub fn register_win(
    save: &mut SaveGame,
    progress: Option<&mut Career>,
    catalogue: Option<&Catalogue>,
    hash: u32,
) -> bool {
    if save.won.contains(&hash) || save.registered.contains(&hash) {
        return false;
    }
    save.registered.push(hash);
    if let (Some(career), Some(event)) =
        (progress, catalogue.and_then(|cat| cat.event_by_hash(hash)))
    {
        career.register(event);
    }
    true
}

/// What a post did to the career.
pub struct Posted {
    /// The stage before it.
    pub before: i32,
    /// The career rebuilt with the race won, a first win's; `None` for a
    /// loss, a race won before or no catalogue.
    pub career: Option<Career>,
}

/// The post (`0x54C940` -> `0x541420`), in its order: the cash and the
/// reputation into the race's authored stage (`0x532E50`, `0x513430`; a
/// first win with none called is kept as uncounted), the race marked won, the career's arrays and the stage's gate with it
/// (`0x513390`, `0x532C60`). The career's new state is kept in `progress`
/// and `save` (its stage, `career_stage`, and the bank) and returned for
/// the messages that follow.
pub fn post(
    save: &mut SaveGame,
    progress: &mut Option<Career>,
    catalogue: Option<&Catalogue>,
    post: &Post,
    bank: &mut u32,
) -> Posted {
    *bank = bank.saturating_add(post.reward as u32);
    if let Some((stage, amount)) = post.reputation.filter(|&(_, amount)| amount != 0.0) {
        if save.reputation.len() <= stage {
            save.reputation.resize(stage + 1, 0.0);
        }
        save.reputation[stage] += amount;
        if let Some(career) = progress.as_mut() {
            career.blocks[stage].total = save.reputation[stage];
        }
    }
    let before = progress.as_ref().map_or(0, |career| career.stage);
    let mut posted = Posted {
        before,
        career: None,
    };
    if post.won_now {
        save.won.push(post.hash);
        save.registered.retain(|&hash| hash != post.hash);
        if let Some(catalogue) = catalogue {
            // A first win with no reputation called (the crib's World Map's,
            // `+0xD27`) leaves `+0xE4` as it was.
            let uncounted = catalogue
                .event_by_hash(post.hash)
                .filter(|_| post.reputation.is_none() && !DDAY.contains(&post.hash))
                .and_then(|event| usize::try_from(event.stage).ok())
                .filter(|&stage| stage < BLOCKS);
            if let Some(stage) = uncounted {
                if save.reputation_uncounted.len() <= stage {
                    save.reputation_uncounted.resize(stage + 1, 0);
                }
                save.reputation_uncounted[stage] += 1;
            }
            let career = Career::replay(catalogue, &save.won)
                .0
                .with_reputation(&save.reputation)
                .with_uncounted(&save.reputation_uncounted)
                .with_registered(catalogue, &save.registered);
            save.career_stage = Some(career.stage);
            *progress = Some(career.clone());
            posted.career = Some(career);
        }
    }
    save.bank = Some(*bank);
    posted
}

/// The stage a boot sets the world up for (`main.rs`'s
/// `boot_career_setup`, read before the career is): the races won replayed
/// and held at the saved stage. World setup names its district barriers by
/// it (`0x578060`: `BARRIERS_CAREER<stage>`, the current stage
/// `0x862838`).
pub fn boot_stage(catalogue: &Catalogue, save: &SaveGame) -> i32 {
    Career::replay(catalogue, &save.won)
        .0
        .held_at(save.career_stage)
        .stage
}

/// A D-Day event delivered at its shop (`0x54CAF0` -> `0x541420` for A or
/// B, which pays D-Day nothing and registers it in no array): marked done,
/// its messages on the blocks' counts (`0x529920`), the objectives' event
/// end (`0x5242C0`; A's sets the opening count to 3), the career replayed
/// with the stage's gate (`0x532C60`: B done ends stage 0) and the area
/// line when the stage moved (`0x528320`). The stage before and after.
pub fn dday_done(
    save: &mut SaveGame,
    progress: &mut Option<Career>,
    mut messages: Option<&mut crate::career_messages::CareerMessages>,
    catalogue: &Catalogue,
    done: u32,
) -> (i32, i32) {
    if !save.won.contains(&done) {
        save.won.push(done);
    }
    let current = progress.as_ref().map_or(0, |career| career.stage);
    if let Some(messages) = messages.as_mut() {
        let blocks = progress.as_ref();
        messages.race_complete(done, &|stage| stage_counts(blocks, stage));
        // Its two lines were posted at its selection (`0x524240`).
        messages.objectives.event_end(done);
    }
    let career = Career::replay(catalogue, &save.won)
        .0
        .with_reputation(&save.reputation)
        .with_uncounted(&save.reputation_uncounted)
        .with_registered(catalogue, &save.registered);
    if career.stage != current {
        if let Some(messages) = messages.as_mut() {
            messages.objectives.stage_advanced(career.stage);
        }
    }
    let stage = career.stage;
    save.career_stage = Some(stage);
    *progress = Some(career);
    (current, stage)
}

/// A stage block's four, ten and 35 as `0x501370` counts them (`0x5005A0`,
/// `0x500520`, `0x5004D0`), none for no career.
pub fn stage_counts(career: Option<&Career>, stage: u32) -> crate::sms_dispatch::StageCounts {
    career
        .and_then(|career| career.block(stage as i32))
        .map_or_else(Default::default, |block| {
            let counts = block.progress();
            crate::sms_dispatch::StageCounts {
                four: counts.four,
                ten: counts.ten,
                thirty_five: counts.wins,
            }
        })
}

/// What a post did to the career's messages and objectives.
#[derive(Default)]
pub struct PostMessages {
    /// `0x529920`'s definitions appended.
    pub sent: Vec<usize>,
    /// The stage moved on: the area line's row (`0x528320`), when queued.
    pub advanced: Option<Option<usize>>,
    /// `0x5242C0`'s head: an opening race's count row (kind 1), won or
    /// lost.
    pub opening: Option<usize>,
    /// `0x5242C0`'s tail on a win: kind 5 (a first stage-1 win) and kind 7
    /// (a stage's end race, not stage 5's).
    pub tail: [Option<usize>; 2],
    /// The current stage's wins after the gate.
    pub wins: u32,
    /// `0x533B40`'s rows fired, each a DVD shoot's resource and its
    /// schedule (`0x5253F0`) when it has one.
    pub milestones: Vec<(
        crate::sms_dispatch::GenericFired,
        Option<(String, crate::objective_queue::Scheduled)>,
    )>,
}

/// A post's messages and objectives, after the cash, in the original's
/// order. A race won (`0x5287A0`, first or again: `0x54C940` calls
/// `0x541420` for both): the race-complete messages on the stages' counts
/// with this race registered (`0x529920` through `0x501370`), the stage's
/// gate and its advance (`0x532C60` -> `0x528320`: the area line; no
/// message, as `0x532E30`'s trigger 4 is an outrun's start's), the event's
/// end (`0x5242C0(event, 1)`: kind 1 for an opening race, kinds 5 and 7),
/// then the current stage's win milestones at an exact count (`0x533B40`:
/// `0x34A1B`'s kind-0 rows, each a DVD shoot's message and its resource
/// scheduled). A race lost (`0x528500`): the event's end alone
/// (`0x5242C0(event, 0)`). `career` is the career after the post, `before`
/// its stage before; `objectives` false leaves the event's end out (a
/// Developer career or a Quick Race, as `main.rs` has it); a Quick Race
/// sends nothing.
///
/// Until 2026-12-11 the milestones and the race-complete messages ran on a
/// first win alone and the event's end after the milestones: a race won
/// again from the crib's World Map at a stage's milestone count skipped
/// `0x533B40` (whose `0x5338C0` steps the generic bodies' counters even
/// for a message refused as retained).
pub fn post_messages(
    messages: &mut crate::career_messages::CareerMessages,
    catalogue: Option<&Catalogue>,
    career: Option<&Career>,
    post: &Post,
    before: i32,
    objectives: bool,
) -> PostMessages {
    use crate::sms_dispatch::GenericKind;
    let mut out = PostMessages::default();
    // A Quick Race is no career event's (N66): nothing of the career's.
    let won = post.place == 1 && !post.quick;
    if let Some(career) = career.filter(|_| won) {
        let counts = |stage: u32| stage_counts(Some(career), stage);
        out.sent = messages.race_complete(post.hash, &counts);
        out.advanced =
            (career.stage != before).then(|| messages.objectives.stage_advanced(career.stage));
    }
    if objectives {
        out.opening = messages.objectives.event_end(post.hash);
        if let Some(event) = catalogue.and_then(|c| c.event_by_hash(post.hash)) {
            let stage_end = catalogue
                .and_then(|c| c.stage(i32::from(event.stage)))
                .is_some_and(|config| config.end_hash == post.hash);
            out.tail = messages
                .objectives
                .event_tail(event.category, event.stage, stage_end, won);
        }
    }
    if let Some(career) = career.filter(|_| won) {
        out.wins = career
            .block(career.stage)
            .map_or(0, |block| block.progress().wins);
        let fired = messages.generic(GenericKind::Wins, career.stage, out.wins as i32, true);
        out.milestones = fired
            .into_iter()
            .map(|fired| {
                let resource = fired
                    .objective
                    .then(|| {
                        let row = messages.data.generic.get(fired.row)?;
                        let at = messages.data.resource_by_event(row.resource_hash)?;
                        let resource = messages.data.resources[at].clone();
                        let scheduled = messages.objectives.schedule(&resource);
                        Some((resource.name, scheduled))
                    })
                    .flatten();
                (fired, resource)
            })
            .collect();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post_of(hash: u32, reward: i64, won_now: bool) -> Post {
        Post {
            hash,
            name: String::new(),
            place: if won_now { 1 } else { 3 },
            reward,
            won_now,
            won_before: false,
            reputation: won_now.then_some((1, 200.0)),
            quick: false,
        }
    }

    fn catalogue() -> Option<Catalogue> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        Catalogue::parse(&globalb)
    }

    /// A stage's signed sponsor reaches the list's state (`+0xE8`), so its
    /// races are listed (`0x527AA0`, `0x5137C0`): stage 2's first race
    /// won, its first offer signed, the list holds a sponsor's race; with
    /// none signed it holds none.
    #[test]
    fn a_signed_sponsors_races_are_listed() {
        let Some(cat) = catalogue() else {
            return;
        };
        let stage1: Vec<u32> = cat
            .events
            .iter()
            .filter(|e| e.stage <= 1)
            .map(|e| e.hash)
            .collect();
        let (career, _) = Career::replay(&cat, &stage1);
        assert_eq!(career.stage, 2);
        let sponsor = cat.stage(2).expect("stage 2").sponsors[0];
        let listed = |sponsors: &[u32]| {
            let (state, _) = list_state(
                &cat,
                &ListInput {
                    stage: 2,
                    suv: false,
                    owned_suv: false,
                    won: &stage1,
                    progress: Some(&career),
                    dday: None,
                    open: &[],
                    found: None,
                    opening_pending: false,
                    opening_seen: true,
                    sponsors,
                    outruns: &[],
                    listed: &[],
                },
            );
            let mut rng = crate::career::Rng::default();
            crate::career::rebuild(&cat, &state, &mut |n| rng.draw(n))
                .listed_events()
                .filter(|&i| cat.events[i].category == 1)
                .count()
        };
        assert_eq!(listed(&[]), 0);
        assert!(listed(&[0, 0, sponsor]) > 0, "sponsor {sponsor:08X}");
    }

    /// The stage's outruns won reach the list's state (`+0xDC`), so a
    /// unique part's place of kind 2 is listed at its threshold
    /// (`0x527970`): stage 2's `STAGE_2_VISUAL_1` at 4 outruns, not at 3.
    #[test]
    fn the_outruns_won_list_the_unique_places() {
        let Some(cat) = catalogue() else {
            return;
        };
        let stage1: Vec<u32> = cat
            .events
            .iter()
            .filter(|e| e.stage <= 1)
            .map(|e| e.hash)
            .collect();
        let (career, _) = Career::replay(&cat, &stage1);
        let place = cat
            .places
            .iter()
            .position(|p| p.name == "STAGE_2_VISUAL_1")
            .expect("STAGE_2_VISUAL_1");
        assert_eq!(
            (cat.places[place].kind, cat.places[place].threshold),
            (2, 4)
        );
        let listed = |outruns: &[i32]| {
            let (state, _) = list_state(
                &cat,
                &ListInput {
                    stage: 2,
                    suv: false,
                    owned_suv: false,
                    won: &stage1,
                    progress: Some(&career),
                    dday: None,
                    open: &[],
                    found: None,
                    opening_pending: false,
                    opening_seen: true,
                    sponsors: &[],
                    outruns,
                    listed: &[],
                },
            );
            let mut rng = crate::career::Rng::default();
            crate::career::rebuild(&cat, &state, &mut |n| rng.draw(n))
                .places
                .contains(&Some(place))
        };
        assert!(!listed(&[]));
        assert!(!listed(&[0, 0, 3]));
        assert!(listed(&[0, 0, 4]));
    }

    /// The last list's open events are listed again (`0x527D30`, `+0x71C8`):
    /// stage 2's list kept, one of its races won, every other one stays.
    #[test]
    fn the_last_list_stays_until_won() {
        let Some(cat) = catalogue() else {
            return;
        };
        let won: Vec<u32> = cat
            .events
            .iter()
            .filter(|e| e.stage <= 1)
            .map(|e| e.hash)
            .collect();
        let draw = |won: &[u32], listed: &[u32]| -> Vec<u32> {
            let (career, _) = Career::replay(&cat, won);
            let (state, _) = list_state(
                &cat,
                &ListInput {
                    stage: 2,
                    suv: false,
                    owned_suv: false,
                    won,
                    progress: Some(&career),
                    dday: None,
                    open: &[],
                    found: None,
                    opening_pending: false,
                    opening_seen: true,
                    sponsors: &[],
                    outruns: &[],
                    listed,
                },
            );
            let mut rng = crate::career::Rng::default();
            crate::career::rebuild(&cat, &state, &mut |n| rng.draw(n))
                .listed_events()
                .map(|i| cat.events[i].hash)
                .collect()
        };
        let first = draw(&won, &[]);
        assert!(first.len() > 2);
        let mut kept = 0;
        for at in 0..first.len() {
            let mut won_now = won.clone();
            won_now.push(first[at]);
            let next = draw(&won_now, &first);
            for (other, hash) in first.iter().enumerate() {
                if other != at && *hash != first[at] {
                    assert!(next.contains(hash), "{:08X} dropped", hash);
                    kept += 1;
                }
            }
        }
        assert!(kept > 0);
    }

    /// `0x541420`'s order on the queue: stage 3's end race won with 18 of
    /// its ordinary wins and its missions not done (no advance) posts kind
    /// 7 (`0x5242C0`) before `STAGE_3_SHOW_4`'s resource (`0x533B40` at 18,
    /// `0x5253F0`); a loss of an opening race its event's end alone
    /// (`0x528500`: kind 1); a Quick Race nothing.
    #[test]
    fn the_post_queues_in_the_originals_order() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let cat = Catalogue::parse(&globalb).unwrap();
        let Some(fresh) = crate::career_messages::CareerMessages::from_globalb(&globalb) else {
            return;
        };
        let end = cat.stage(3).unwrap().end_hash;
        let mut won: Vec<u32> = cat
            .events
            .iter()
            .filter(|e| e.stage <= 2)
            .map(|e| e.hash)
            .collect();
        won.extend(
            cat.objectives
                .iter()
                .filter(|o| o.stage <= 2)
                .map(|o| o.hash),
        );
        won.extend(
            cat.events
                .iter()
                .filter(|e| e.stage == 3 && e.category == 3 && e.suv != 1 && e.hash != end)
                .take(18)
                .map(|e| e.hash),
        );
        won.push(end);
        let (career, _) = Career::replay(&cat, &won);
        assert_eq!(career.stage, 3);
        assert_eq!(career.block(3).unwrap().progress().wins, 18);
        let post = Post {
            hash: end,
            name: String::new(),
            place: 1,
            reward: 0,
            won_now: true,
            won_before: false,
            reputation: None,
            quick: false,
        };
        let mut messages = fresh.clone();
        let done = post_messages(&mut messages, Some(&cat), Some(&career), &post, 3, true);
        assert_eq!(done.tail, [None, Some(0)]);
        assert_eq!(done.wins, 18);
        let names: Vec<&str> = done
            .milestones
            .iter()
            .map(|(fired, _)| messages.data.generic[fired.row].name.as_str())
            .collect();
        assert_eq!(names, ["STAGE_3_SHOW_4"]);
        let Some((
            _,
            crate::objective_queue::Scheduled::Accepted {
                slot,
                delivery_kind,
                ..
            },
        )) = done.milestones[0].1.clone()
        else {
            panic!("{:?}", done.milestones[0].1);
        };
        assert_eq!(slot, Some(1));
        let kinds: Vec<u32> = messages.objectives.rows().iter().map(|r| r.kind).collect();
        assert_eq!(kinds[..2], [7, delivery_kind]);
        // A Quick Race: nothing of the career's.
        let mut messages = fresh.clone();
        let quick = Post {
            quick: true,
            ..post.clone()
        };
        let done = post_messages(&mut messages, Some(&cat), Some(&career), &quick, 3, false);
        assert!(done.sent.is_empty() && done.milestones.is_empty());
        assert!(messages.objectives.rows().iter().all(|r| r.kind == 0));
        // An opening race lost: kind 1 alone.
        let mut messages = fresh;
        let lost = Post {
            hash: crate::objective_queue::OPENING_RACES[0],
            place: 2,
            won_now: false,
            ..post
        };
        let done = post_messages(&mut messages, Some(&cat), Some(&career), &lost, 3, true);
        assert_eq!(done.opening, Some(0));
        assert_eq!(done.tail, [None, None]);
        assert!(done.sent.is_empty() && done.milestones.is_empty() && done.advanced.is_none());
    }

    /// A first win registered once; a race won or registered before takes
    /// nothing.
    #[test]
    fn a_first_win_registers_once() {
        let mut save = SaveGame::default();
        assert!(register_win(&mut save, None, None, 7));
        assert!(!register_win(&mut save, None, None, 7));
        save.won.push(9);
        assert!(!register_win(&mut save, None, None, 9));
        assert_eq!(save.registered, vec![7]);
    }

    /// A race won for the first time from the crib's World Map (`+0xD27`):
    /// `0x541420` calls no `0x513430` for it, so neither `+0xE0` nor
    /// `+0xE4` moves and the stage's average stays; a win paid counts at
    /// any reputation, 0 too.
    #[test]
    fn a_first_win_from_the_cribs_map_counts_no_reputation_race() {
        let Some(cat) = catalogue() else {
            return;
        };
        let races: Vec<u32> = cat
            .events
            .iter()
            .filter(|e| e.stage == 1 && e.suv != 1)
            .map(|e| e.hash)
            .take(3)
            .collect();
        let mut save = SaveGame::default();
        let mut progress = Some(Career::default());
        let mut bank = 0;
        for (&hash, reputation) in races.iter().zip([Some((1, 200.0)), Some((1, 0.0)), None]) {
            let post_it = Post {
                reputation,
                ..post_of(hash, 0, true)
            };
            post(&mut save, &mut progress, Some(&cat), &post_it, &mut bank);
        }
        let block = |career: &Option<Career>| {
            let block = career.as_ref().unwrap().blocks[1];
            (block.progress().wins, block.total, block.races)
        };
        assert_eq!(block(&progress), (3, 200.0, 2));
        // The same after the save.
        let (back, refused) = crate::savegame::parse(&crate::savegame::write(&save));
        assert_eq!(refused, 0);
        let career = Career::replay(&cat, &back.won)
            .0
            .with_reputation(&back.reputation)
            .with_uncounted(&back.reputation_uncounted);
        assert_eq!(block(&Some(career)), (3, 200.0, 2));
    }

    /// The post pays, adds the reputation to its stage, marks the race won
    /// and drops it from the registered; a loss pays its reward alone.
    #[test]
    fn the_post_pays_and_marks() {
        let mut save = SaveGame {
            registered: vec![5],
            ..SaveGame::default()
        };
        let mut progress = None;
        let mut bank = 100;
        let posted = post(
            &mut save,
            &mut progress,
            None,
            &post_of(5, 750, true),
            &mut bank,
        );
        assert_eq!(bank, 850);
        assert_eq!(save.bank, Some(850));
        assert_eq!(save.won, vec![5]);
        assert!(save.registered.is_empty());
        assert_eq!(save.reputation, vec![0.0, 200.0]);
        assert!(posted.career.is_none());
        let lost = post(
            &mut save,
            &mut progress,
            None,
            &post_of(6, 0, false),
            &mut bank,
        );
        assert_eq!(bank, 850);
        assert_eq!(save.won, vec![5]);
        assert!(lost.career.is_none());
    }
}
