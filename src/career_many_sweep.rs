//! Careers played by other hands (ours, 2026-12-26): the career's flow
//! harness (`career_flow_sweep`) plays one career, the first race open won
//! each time and the first sponsor signed. This one plays a new game to its
//! end many ways, each with that harness's checks after every step and
//! these besides:
//!
//! - **the choices** ([`Policy`]): the races in any order, the U.R.L.'s or
//!   the sponsor's first, or only what a stage asks for; an offer refused a
//!   few times or as long as there is a race left, then any of its sponsors
//!   signed; the special places, the outruns and the cash pickups taken or
//!   left; the wins by any margin, none that pays reputation too;
//! - **the turns** ([`Play::turn`]): a race or an outrun lost, a win given up by Restart
//!   (`0x541A10`), a tournament left after a round (`0x513950`) or lost on
//!   its points, a race of an earlier stage run from the crib's World Map,
//!   won there for the first time or again (`+0xD27`: `0x541420` pays
//!   nothing and calls no `0x513430`);
//! - **the garage**: the car lot at each open slot, a trade-in now and then,
//!   an SUV and its races;
//! - **the save**: after every race the career goes on from the save's text
//!   alone, carried as a relaunch carries it (`career_carry`), named as the
//!   card has it and passed by the load's check (`savegame::check`); the
//!   career rebuilt from it is the one left ([`Play::reboot`]);
//! - **the starts**: a new game's first night, and the Developer's six
//!   other places to begin at;
//! - **always something open**: a stage under 6 with no race, no shoot and
//!   no way to one is a finding;
//! - **after the end**: every race left won from the crib's World Map, the
//!   SUVs' too, to 100%;
//! - **the counts**: `+0xE4` one more for each first win paid; the status
//!   screen's fractions within one, the messages within their 256;
//! - **the Visual Rating**: at the moment a stage's shoots are all that is
//!   left, with no more unlocked than its end needs, every car the lot has
//!   reaches the stage's highest DVD at the shops, and the bank and the
//!   races left pay for it.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive career_many_sweep --
//! --ignored --nocapture` (`MANY_SEEDS=n` careers a policy, 1 by default;
//! `MANY_POLICY=name`; `FLOW_LOG=1` prints each step).

use super::*;
use crate::career_garage;
use crate::career_post::Exit;
use crate::career_start::Spot;
use crate::race_results::Choice;

/// Which open race is run next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    /// The first sweep's: the list's first, the stage's end race last.
    First,
    Random,
    Last,
    UrlFirst,
    SponsorFirst,
    /// What the stage's end asks for and no more.
    Minimal,
}

/// A player's choices through a career.
#[derive(Clone, Debug)]
pub(super) struct Policy {
    pub seed: u32,
    pub order: Order,
    /// The offer's row signed, the last when it has fewer.
    pub row: usize,
    /// How many offers a stage refuses first, and how many it has.
    pub refuse: usize,
    pub refused: (i32, usize),
    /// The winning margins' scores, one drawn a race.
    pub margins: &'static [f32],
    pub places: bool,
    pub outruns: bool,
    pub pickups: bool,
    pub turns: bool,
    /// The career goes on from its save's text after each race.
    pub relaunch: bool,
    pub cars: bool,
    /// The opening's three races run before D-Day's first shop.
    pub opening: bool,
    /// Every car's rating tried at each stage's shoots, and the last stage
    /// tried.
    pub ratings: bool,
    pub rated: i32,
    /// The bank short of a DVD's rating: races first.
    pub short: bool,
    /// A start past D-Day (the Developer's): the races it skipped never
    /// opened their cars and price lanes.
    pub late: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            seed: 1,
            order: Order::First,
            row: 0,
            refuse: 0,
            refused: (0, 0),
            margins: &[2.0],
            places: true,
            outruns: true,
            pickups: false,
            turns: false,
            relaunch: false,
            cars: false,
            opening: false,
            ratings: false,
            rated: 0,
            short: false,
            late: false,
        }
    }
}

impl Policy {
    /// A number under `n`, 0 for none.
    pub(super) fn draw(&mut self, n: usize) -> usize {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        ((self.seed >> 8) as usize) % n.max(1)
    }

    /// One of `from`, `None` of none.
    fn any(&mut self, from: &[usize]) -> Option<usize> {
        (!from.is_empty()).then(|| from[self.draw(from.len())])
    }

    pub(super) fn margin(&mut self) -> f32 {
        match self.margins {
            [one] => *one,
            many => many[self.draw(many.len())],
        }
    }
}

/// A stage block's slots in use, sorted.
fn held(slots: &[u32]) -> Vec<u32> {
    let mut v: Vec<u32> = slots.iter().copied().filter(|&h| h != 0).collect();
    v.sort_unstable();
    v
}

impl Play<'_> {
    pub(super) fn is_suv(&self, model: &str) -> bool {
        let index = crate::car_suspension::car_index(self.globalb, model);
        index
            .zip(self.looks)
            .and_then(|(index, looks)| looks.suvs.get(index as usize).copied())
            .unwrap_or(false)
    }

    /// The car in use is an SUV (its record's `+0x88A`).
    pub(super) fn in_an_suv(&self) -> bool {
        self.save
            .garage_in_use()
            .is_some_and(|(_, car)| self.is_suv(&car.model))
    }

    /// The stage still offers an outrun (`0x513D30`, `career_outrun::
    /// ready` with the cooldown run out and no task).
    pub(super) fn outrun_offered(&self) -> bool {
        let stage = self.stage();
        let won = usize::try_from(stage)
            .ok()
            .and_then(|at| self.save.outruns.get(at))
            .copied()
            .unwrap_or(0);
        let cap = self
            .cat
            .stage(stage)
            .map_or(-1, |config| i32::from(config.outrun_cap));
        crate::career_outrun::ready(
            stage,
            [
                !self.save.garage.is_empty(),
                self.save.opening_pending == Some(true),
            ],
            false,
            won,
            cap,
            -1.0,
        )
    }

    /// The next race of those open, by the policy's order; `None` for the
    /// stage's shoots.
    pub(super) fn choose(
        &mut self,
        first: Option<usize>,
        open: &[usize],
        end: u32,
    ) -> Option<usize> {
        let cat = self.cat;
        let short = std::mem::take(&mut self.policy.short);
        if self.policy.order == Order::First && !self.in_an_suv() {
            return first;
        }
        let suv = self.in_an_suv();
        let pool: Vec<usize> = open
            .iter()
            .copied()
            .filter(|&i| (cat.events[i].suv == 1) == suv)
            .collect();
        let last = |i: &usize| cat.events[*i].hash == end || cat.events[*i].hash == FINAL_EVENT;
        let of = |category: u8| -> Vec<usize> {
            pool.iter()
                .copied()
                .filter(|i| cat.events[*i].category == category && !last(i))
                .collect()
        };
        let before_end: Vec<usize> = pool.iter().copied().filter(|i| !last(i)).collect();
        let end_open = pool.iter().copied().find(last);
        match self.policy.order {
            Order::First => self.policy.any(&pool),
            Order::Random => self.policy.any(&pool),
            Order::Last => before_end.last().copied().or(end_open),
            Order::UrlFirst => end_open
                .or_else(|| self.policy.any(&of(2)))
                .or_else(|| self.policy.any(&pool)),
            Order::SponsorFirst => self
                .policy
                .any(&of(1))
                .or_else(|| self.policy.any(&of(2)))
                .or_else(|| self.policy.any(&before_end))
                .or(end_open),
            Order::Minimal => {
                let stage = self.stage();
                let have = self
                    .progress
                    .as_ref()
                    .and_then(|c| c.block(stage))
                    .map(|b| b.progress())
                    .unwrap_or_default();
                // The race the counts open (code 4), the end's own or, at
                // stage 5, the one the final waits for.
                let gated = cat
                    .events
                    .iter()
                    .find(|e| i32::from(e.stage) == stage && e.code == 4);
                let ready = pool.iter().copied().find(|&i| cat.events[i].code == 4);
                if ready.or(end_open).is_some() {
                    return ready.or(end_open);
                }
                let need = gated.map_or([0; 3], |e| {
                    [e.packed >> 8 & 0xFF, e.packed >> 16 & 0xFF, e.packed >> 24]
                });
                let met = have.wins >= need[0] && have.four >= need[1] && have.ten >= need[2];
                if end != 0 && met && !short {
                    return None;
                }
                let mut wanted = Vec::new();
                if have.four < need[1] {
                    wanted.extend(of(1));
                }
                if wanted.is_empty() && have.ten < need[2] {
                    wanted.extend(of(2));
                }
                if wanted.is_empty() {
                    wanted.extend(of(3));
                }
                self.policy
                    .any(&wanted)
                    .or_else(|| self.policy.any(&before_end))
            }
        }
    }

    /// What the player does instead of the race chosen, now and then;
    /// whether it did.
    pub(super) fn turn(&mut self, index: usize) -> bool {
        if self.policy.pickups {
            self.pickup();
        }
        if !self.policy.turns {
            return false;
        }
        let event = self.cat.events[index].clone();
        let rounds = event.tracks.len();
        match self.policy.draw(12) {
            0 => self.from_the_map(false),
            1 => self.from_the_map(true),
            2 => {
                self.restart(&event);
                true
            }
            3 if rounds > 1 => {
                self.leave_a_tournament(&event);
                true
            }
            4 if rounds > 1 => {
                self.lose_a_tournament(&event);
                true
            }
            5 => {
                self.lose(&event);
                true
            }
            6 if self.outrun_offered() => {
                self.lose_an_outrun();
                true
            }
            _ => false,
        }
    }

    /// Nothing raced and no shoot done: whether the career goes on all the
    /// same (`open`, the stage still lists a race). The bank short of a
    /// DVD's rating, races first; every offer refused till no race was
    /// left, a race run again from the crib's World Map brings the offer
    /// back. A finding when nothing is left under stage 6.
    pub(super) fn more_first(&mut self, open: bool) -> bool {
        let stage = self.stage();
        if stage >= crate::career_progress::TERMINAL {
            return false;
        }
        if self.policy.short && open {
            return true;
        }
        if stage > 1 && signed_now(self, stage) == 0 && self.policy.refuse > 0 {
            self.policy.refuse = 0;
            if self.from_the_map(true) && signed_now(self, stage) != 0 {
                return true;
            }
        }
        let blocks = self.progress.as_ref().and_then(|c| c.block(stage).copied());
        let counts = blocks.map(|b| b.progress()).unwrap_or_default();
        self.find(
            "stuck",
            format!(
                "stage {stage}: nothing to do, a race listed {open}; wins {} four {} ten {}, sponsor {:08X}, bank {}, short {}",
                counts.wins,
                counts.four,
                counts.ten,
                signed_now(self, stage),
                self.bank,
                self.policy.short
            ),
        );
        false
    }

    /// The sponsor offer at a race's results (`main.rs`: the career
    /// replayed with this win registered, the save's reputation), against
    /// the original's.
    pub(super) fn offer_due(&mut self, event: &Event) -> Option<crate::sponsor_pages::Offer> {
        let career = Career::replay(self.cat, &self.save.won)
            .0
            .with_reputation(&self.save.reputation)
            .with_uncounted(&self.save.reputation_uncounted)
            .with_registered(self.cat, &self.save.registered)
            .held_at(self.progress.as_ref().map(|c| c.stage));
        let stage = career.stage;
        let selected = signed_now(self, stage);
        let offer =
            crate::sponsor_pages::offer(self.cat, &career, stage, selected, event.tracks.len());
        // `0x4A4610` refuses while an event of more than one round runs
        // (`0x863470` set, `0x85EF4C` past 1).
        let mut canon = career.clone();
        for (block, &races) in canon.blocks.iter_mut().zip(&self.canon_races) {
            block.races = races;
        }
        let expected = event.tracks.len() < 2 && canon_offer(self.cat, &canon, stage, selected);
        if offer.is_some() != expected {
            self.find(
                "sponsor offer",
                format!(
                    "{} at stage {stage}: offered {} against the original's {expected}",
                    event.name,
                    offer.is_some()
                ),
            );
        }
        offer
    }

    /// The offer answered: refused while the policy refuses, else its row
    /// signed (`0x532CF0`).
    pub(super) fn answer(&mut self, offer: &crate::sponsor_pages::Offer) {
        if self.policy.refused.0 != offer.stage {
            self.policy.refused = (offer.stage, 0);
        }
        if self.policy.refused.1 < self.policy.refuse {
            self.policy.refused.1 += 1;
            self.log
                .push(format!("stage {}: the offer refused", offer.stage));
            return;
        }
        let at = usize::try_from(offer.stage).unwrap_or(0);
        let Some(row) = offer
            .rows
            .get(self.policy.row.min(offer.rows.len().saturating_sub(1)))
        else {
            self.find(
                "sponsor offer",
                format!("stage {}: an offer of no rows", offer.stage),
            );
            return;
        };
        let slots = career_garage::open_slots(&self.save.sponsors);
        let selected = signed_now(self, offer.stage);
        let signing = crate::sponsor_pages::sign(row, selected, self.bank);
        if self.save.sponsors.len() <= at {
            self.save.sponsors.resize(at + 1, 0);
        }
        self.save.sponsors[at] = signing.selected;
        let before = i64::from(self.bank);
        if signing.paid {
            self.bank = signing.bank;
            self.save.bank = Some(self.bank);
        }
        let sponsor = self
            .cat
            .sponsors
            .iter()
            .find(|s| s.hash == signing.selected);
        let canon = sponsor.map_or(0, |s| i64::from(s.signing));
        if i64::from(self.bank) - before != canon {
            let paid = i64::from(self.bank) - before;
            self.find(
                "cash",
                format!(
                    "signing {:08X}: paid {paid}, the original {canon}",
                    signing.selected
                ),
            );
        }
        // Each stage's signing opens a slot (`0x5284D0`), five at most.
        let now = career_garage::open_slots(&self.save.sponsors);
        if now != (slots + 1).min(savegame::GARAGE_SLOTS) {
            self.find("garage", format!("signed: {slots} slots to {now}"));
        }
        self.log
            .push(format!("stage {}: signed {}", offer.stage, row.name));
    }

    /// A race's three ways out with nothing posted: the save as it was but
    /// Races Entered and what `change` makes.
    fn unposted(&mut self, event: &Event, before: SaveGame, why: &str) {
        let mut expected = before;
        expected.races_entered = self.save.races_entered;
        if self.save != expected {
            self.find(
                "unposted",
                format!("{} {why}: the save changed besides", event.name),
            );
        }
        self.log
            .push(format!("stage {}: {} {why}", self.stage(), event.name));
        self.round_trip(why);
    }

    /// A race won and given up by Restart (`0x541A10`), then left from the
    /// pause menu: registered in its stage's array (`0x513390`), nothing
    /// paid, marked or moved on; the offer on its results stands.
    fn restart(&mut self, event: &Event) {
        let mut before = self.save.clone();
        let stage = self.stage();
        self.engage(event);
        if event.tracks.len() > 1 {
            self.rounds(event);
        } else {
            self.record(event, 0);
        }
        if career_flow::register_win(
            &mut self.save,
            self.progress.as_mut(),
            Some(self.cat),
            event.hash,
        ) {
            before.registered.push(event.hash);
        }
        if let Some(offer) = self.offer_due(event) {
            self.answer(&offer);
            before.sponsors.clone_from(&self.save.sponsors);
            before.bank = self.save.bank;
        }
        if crate::career_post::exit(Choice::Restart, false) != Exit::Forfeit {
            self.find("unposted", "Restart posts".to_string());
        }
        self.save.tournament = None;
        if self.stage() != stage || self.save.won.contains(&event.hash) {
            self.find("unposted", format!("{}: Restart moved on", event.name));
        }
        self.unposted(event, before, "won and restarted");
    }

    /// A tournament left after its first round (`0x4A3DF0`, `0x513950`).
    fn leave_a_tournament(&mut self, event: &Event) {
        let mut before = self.save.clone();
        before.tournament = None;
        self.engage(event);
        let places = (0..=event.opponents.len()).map(|r| r as u8 + 1).collect();
        crate::career_tournament::round_over(
            &mut self.save.tournament,
            event.hash,
            event.tracks.len(),
            0,
            0,
            places,
        );
        if crate::career_post::exit(Choice::ReturnToExplore, true) != Exit::Abandon {
            self.find("unposted", "a tournament's leave posts".to_string());
        }
        self.save.tournament = None;
        self.unposted(event, before, "left after a round");
    }

    /// A tournament run to its end and lost on its points: a loss's post.
    fn lose_a_tournament(&mut self, event: &Event) {
        let rounds = event.tracks.len();
        let mut lost = None;
        for round in 0..rounds {
            let places = (0..=event.opponents.len())
                .map(|r| match r {
                    0 => 2,
                    1 => 1,
                    r => r as u8 + 1,
                })
                .collect();
            let t = crate::career_tournament::round_over(
                &mut lost, event.hash, rounds, round, 0, places,
            );
            if t.won() || t.complete() != (round + 1 == rounds) {
                let text = format!("{}: second in {} rounds won it", event.name, round + 1);
                self.find("rounds", text);
            }
            if let Some(t) = lost.as_mut().filter(|t| t.next()) {
                t.advance();
            }
        }
        self.lose(event);
    }

    /// An outrun lost (`0x541320`): the stage's cash taken, the bank held
    /// at 0, `+0xDC` as it was, the loss's messages (trigger 6) alone.
    fn lose_an_outrun(&mut self) {
        let stage = self.stage();
        let at = usize::try_from(stage).unwrap_or(0);
        let cash = self
            .cat
            .stage(stage)
            .map_or(0, |config| i32::from(config.outrun_cash));
        let won = self.save.outruns.get(at).copied().unwrap_or(0);
        let (money, count) = crate::career_outrun::award(true, false, self.bank as i32, won, cash);
        let canon = (i64::from(self.bank) - i64::from(cash)).max(0);
        if i64::from(money) != canon || count != won {
            self.find(
                "outrun",
                format!(
                    "stage {stage}: lost, the bank {money} against {canon}, {won} won to {count}"
                ),
            );
        }
        self.bank = money.max(0) as u32;
        self.save.bank = Some(self.bank);
        if let Some(messages) = self.messages.as_mut() {
            messages.outrun_start();
            messages.race_result(false);
            messages.generic(
                crate::sms_dispatch::GenericKind::Encounters,
                stage,
                count,
                false,
            );
            messages.store(&mut self.save);
            let data = &messages.data;
            canon_send(&mut self.canon_messages, data, &|d| d.trigger == 4);
            canon_send(&mut self.canon_messages, data, &|d| d.trigger == 6);
        }
        self.compare_messages("an outrun lost");
        self.log.push(format!("stage {stage}: an outrun lost"));
        self.round_trip("an outrun lost");
    }

    /// A race of an earlier stage run from the crib's World Map (`0x5325E0`)
    /// and won, for the first time or (`again`) once more; whether there was
    /// one. It pays nothing and counts no reputation (`+0xD27`), but is
    /// marked and registered, its messages and gate run (`0x541420`).
    fn from_the_map(&mut self, again: bool) -> bool {
        let stage = self.stage();
        let suv = self.in_an_suv();
        let pool: Vec<usize> = self
            .cat
            .events
            .iter()
            .filter(|e| {
                i32::from(e.stage) < stage
                    && !DDAY.contains(&e.hash)
                    && (e.suv == 1) == suv
                    && self.save.won.contains(&e.hash) == again
            })
            .map(|e| e.index)
            .collect();
        if pool.is_empty() {
            return false;
        }
        let event = self.cat.events[pool[self.policy.draw(pool.len())]].clone();
        // A tournament's next round starts through `0x5322E0`, which clears
        // the flag: its win is any other's (`career_race::pays`).
        if event.tracks.len() > 1 && !again {
            self.race(&event);
            return true;
        }
        let bank = self.bank;
        let reputation = self.save.reputation.clone();
        self.engage(&event);
        if event.tracks.len() > 1 {
            self.rounds(&event);
        } else {
            self.record(&event, 0);
        }
        if crate::career_race::pays(again, true) {
            self.find("cash", format!("{} from the map pays", event.name));
        }
        if !again {
            career_flow::register_win(
                &mut self.save,
                self.progress.as_mut(),
                Some(self.cat),
                event.hash,
            );
        }
        let post = Post {
            hash: event.hash,
            name: event.name.clone(),
            place: 1,
            reward: 0,
            won_now: !again,
            won_before: again,
            reputation: None,
            quick: false,
        };
        let offer = self.offer_due(&event);
        if let Some(offer) = offer.as_ref() {
            self.answer(offer);
        }
        let paid = i64::from(self.bank) - i64::from(bank);
        let queue = self.drain_queue();
        let mut bank_now = self.bank;
        let posted = career_flow::post(
            &mut self.save,
            &mut self.progress,
            Some(self.cat),
            &post,
            &mut bank_now,
        );
        if bank_now != self.bank || self.save.reputation != reputation || self.stage() != stage {
            self.find(
                "the crib's map",
                format!(
                    "{}: the bank {} to {bank_now}, the stage {stage} to {}, the reputation {reputation:?} to {:?}",
                    event.name,
                    self.bank,
                    self.stage(),
                    self.save.reputation
                ),
            );
        }
        self.bank = bank_now;
        self.post_queue(&event, &post, posted.before, queue);
        self.canon_post_messages(event.hash);
        self.compare_messages(&event.name);
        self.check_outro(&event, true, true);
        self.save.tournament = None;
        self.log.push(format!(
            "stage {stage}: {} won from the crib's map{}{}",
            event.name,
            if again { " again" } else { "" },
            if paid != 0 { ", a sponsor signed" } else { "" }
        ));
        self.counts(&event.name);
        self.unlocks(&event.name);
        self.round_trip(&event.name);
        true
    }

    /// Every race left won from the crib's World Map once the career is over,
    /// the SUVs' in one: Career Completion reads 100% (`0x528A60`, the
    /// events done over all of them).
    fn everything(&mut self) {
        while self.from_the_map(false) {}
        let suv = self.lot().into_iter().find(|model| self.is_suv(model));
        let Some(suv) = suv else {
            self.find("the lot", "no SUV after the end".to_string());
            return;
        };
        let slot = self.save.garage_car.unwrap_or(0);
        career_garage::trade(&mut self.save.garage, self.save.garage_car, slot, &suv);
        while self.from_the_map(false) {}
        let left: Vec<&str> = self
            .cat
            .events
            .iter()
            .filter(|e| !self.save.won.contains(&e.hash))
            .map(|e| e.name.as_str())
            .collect();
        if !left.is_empty() {
            let text = format!("{} races left with no way in: {left:?}", left.len());
            self.find("everything", text);
        }
    }

    /// One open cash pickup taken, as `main.rs`'s zone takes it (`0x528370`).
    fn pickup(&mut self) {
        let stage = self.stage();
        let won = &self.save.won;
        let Some(pickup) = self
            .cat
            .pickups
            .iter()
            .find(|p| p.open(stage, &|h| won.contains(&h), &self.save.pickups))
            .copied()
        else {
            return;
        };
        self.bank = self.bank.wrapping_add(u32::from(pickup.award));
        self.save.pickups.push(pickup.flag);
        self.save.bank = Some(self.bank);
    }

    /// The car lot with the stage's cars (`main.rs`'s `career_lot`): an open
    /// slot always filled, a car traded in now and then, the garage's cars
    /// changed about, an SUV kept while it has a race.
    pub(super) fn visit_the_lot(&mut self) {
        let lot = self.lot();
        if lot.is_empty() {
            self.find("the lot", format!("stage {}: no car", self.stage()));
            return;
        }
        let open = career_garage::open_slots(&self.save.sponsors);
        let owned = self.save.garage.len();
        let model = lot[self.policy.draw(lot.len())].clone();
        let question = career_garage::question(owned, open);
        let bought = match question {
            career_garage::Question::Buy => career_garage::buy(
                &mut self.save.garage,
                &mut self.save.garage_car,
                open,
                &model,
            ),
            _ if self.policy.draw(25) == 0 => {
                let slot = match question {
                    career_garage::Question::TradeInUse => self.save.garage_car.unwrap_or(0),
                    _ => self.policy.draw(owned),
                };
                career_garage::trade(&mut self.save.garage, self.save.garage_car, slot, &model)
            }
            _ => None,
        };
        if question == career_garage::Question::Buy && bought.is_none() {
            self.find("garage", format!("{owned} cars of {open} and none bought"));
        }
        if let Some(bought) = bought {
            self.log.push(format!(
                "stage {}: {model} into slot {} of {open}{}",
                self.stage(),
                bought.slot,
                if bought.traded { ", traded" } else { "" }
            ));
        } else if self.policy.draw(4) == 0 {
            self.save.garage_car = Some(self.policy.draw(owned));
        }
        if self.in_an_suv() {
            let (listed, _, _) = self.listed();
            let races = listed.iter().any(|&i| {
                self.cat.events[i].suv == 1 && !self.save.won.contains(&self.cat.events[i].hash)
            });
            if !races || self.policy.draw(3) == 0 {
                self.leave_the_suv(&lot);
            }
        }
        let cars = self.save.garage.len();
        if cars > open || cars > savegame::GARAGE_SLOTS || self.save.garage_in_use().is_none() {
            self.find(
                "garage",
                format!("{cars} cars of {open}, in use {:?}", self.save.garage_car),
            );
        }
        self.free_roam("the lot's leave", false);
        self.round_trip("the lot");
    }

    /// The stock cars the career's lot lists now.
    fn lot(&self) -> Vec<String> {
        let stock: Vec<crate::career_dday::StockCar> =
            crate::car_suspension::player_car_names(self.globalb)
                .into_iter()
                .filter(|(_, name)| {
                    self.looks
                        .is_none_or(|looks| looks.models.iter().any(|m| m == name))
                })
                .map(|(model, name)| crate::career_dday::StockCar {
                    model,
                    hash: crate::career::bstring_hash(&name),
                    name,
                })
                .collect();
        let won = &self.save.won;
        crate::career_dday::lot_cars(
            &stock,
            &crate::career_dday::unlocks(self.globalb),
            crate::career_dday::REGION_SELECTOR,
            self.cat,
            &|hash| won.contains(&hash),
        )
        .into_iter()
        .map(|car| car.name.clone())
        .collect()
    }

    /// Another car for the SUV: the garage's first that is none, else the
    /// SUV traded in.
    fn leave_the_suv(&mut self, lot: &[String]) {
        let other =
            (0..self.save.garage.len()).find(|&slot| !self.is_suv(&self.save.garage[slot].model));
        if other.is_some() {
            self.save.garage_car = other;
            return;
        }
        let Some(model) = lot.iter().find(|model| !self.is_suv(model)).cloned() else {
            self.find("the lot", "nothing but SUVs".to_string());
            return;
        };
        let slot = self.save.garage_car.unwrap_or(0);
        career_garage::trade(&mut self.save.garage, self.save.garage_car, slot, &model);
    }

    /// The runtime's own start after a race: the save's text, carried
    /// (`career_carry`), passed by the load's check with the card's names,
    /// read back, and the career, the messages and the objectives made of
    /// it as `main.rs` makes them, against the ones left. The career goes on
    /// from what was read.
    pub(super) fn reboot(&mut self, why: &str) {
        let Some(looks) = self.looks else {
            return;
        };
        if let Some(messages) = self.messages.as_ref() {
            messages.store(&mut self.save);
        }
        let carry = crate::career_carry::Carry {
            path: "career.txt".to_string(),
            save: savegame::write_with(&self.save, Some(&looks.names)),
            kept: None,
            new: false,
        };
        let Some(carried) = crate::career_carry::Carry::parse(&carry.format()) else {
            self.find("reload", format!("{why}: the carry does not read"));
            return;
        };
        let known = savegame::Known {
            model: &|model| looks.models.iter().any(|m| m == model),
            names: Some(&looks.names),
            records: Some(
                crate::vita_residency::FIRST_PRIMARY_RECORD
                    ..=crate::vita_residency::LAST_PRIMARY_RECORD,
            ),
        };
        let refused: Vec<String> = savegame::check(&carried.save, &known)
            .iter()
            .map(|p| p.describe())
            .collect();
        if !refused.is_empty() {
            self.find("reload", format!("{why}: the load refuses {refused:?}"));
        }
        let (back, _) = savegame::parse_checked(&carried.save);
        if back != self.save {
            self.find("reload", format!("{why}: the named text read back differs"));
        }
        let career = Career::replay(self.cat, &back.won)
            .0
            .with_reputation(&back.reputation)
            .with_uncounted(&back.reputation_uncounted)
            .with_registered(self.cat, &back.registered)
            .held_at(back.career_stage);
        if let Some(live) = self.progress.clone() {
            let mut differ = Vec::new();
            if live.stage != career.stage {
                differ.push(format!("the stage {} to {}", live.stage, career.stage));
            }
            for (stage, (a, b)) in live.blocks.iter().zip(&career.blocks).enumerate() {
                if held(&a.wins) != held(&b.wins)
                    || held(&a.four) != held(&b.four)
                    || held(&a.ten) != held(&b.ten)
                {
                    differ.push(format!("stage {stage}'s arrays"));
                }
                if a.total != b.total || a.races != b.races {
                    differ.push(format!(
                        "stage {stage}'s reputation {} of {} to {} of {}",
                        a.total, a.races, b.total, b.races
                    ));
                }
            }
            // The six words of all the stages together: the replay puts a
            // magazine's in its own stage's (`Career::replay`, ours), whose
            // six may be taken once one is shot after the final. Nothing
            // reads them.
            let six = |career: &Career| {
                let all: Vec<u32> = career.blocks.iter().flat_map(|b| b.aux).collect();
                held(&all)
            };
            if live.stage < crate::career_progress::TERMINAL && six(&live) != six(&career) {
                differ.push("the shoots' words".to_string());
            }
            if !differ.is_empty() {
                self.find("reload", format!("{why}: {}", differ.join(", ")));
            }
        }
        if back.bank != Some(self.bank) {
            self.find(
                "reload",
                format!("{why}: the bank {} to {:?}", self.bank, back.bank),
            );
        }
        if let Some(live) = self.messages.take() {
            let mut messages = CareerMessages::new(live.data.clone());
            messages.restore(&back);
            let run = crate::boot_request::Carried {
                sms: live.counted(),
                ..crate::boot_request::Carried::START
            };
            messages.count_from(crate::boot_request::Carried::parse(&run.format()).sms);
            let kept = messages.messages.entries == live.messages.entries
                && messages.messages.pending == live.messages.pending
                && messages.messages.notification == live.messages.notification
                && messages.objectives.raw == live.objectives.raw;
            let counters = (live.counters, messages.counters);
            self.messages = Some(messages);
            if !kept {
                self.find("reload", format!("{why}: the messages or the objectives"));
            }
            if counters.0 != counters.1 {
                self.find(
                    "reload",
                    format!(
                        "{why}: the texts' turn {:?} to {:?}",
                        counters.0, counters.1
                    ),
                );
            }
        }
        self.bank = back.bank.unwrap_or(0);
        self.save = back;
        self.progress = Some(career);
        self.counts(why);
    }

    /// The career's counts: `+0xE4` by stage against the original's, and
    /// the status screen's numbers (`0x528A60`), which none may pass.
    fn counts(&mut self, why: &str) {
        let Some(career) = self.progress.clone() else {
            return;
        };
        let races: Vec<u32> = career.blocks.iter().map(|b| b.races).collect();
        if races != self.canon_races {
            let canon = self.canon_races;
            self.find(
                "reputation",
                format!("{why}: the races counted {races:?}, the original's {canon:?}"),
            );
            // Kept as the original's, so each difference shows once.
            for (at, &n) in races.iter().enumerate() {
                self.canon_races[at] = n;
            }
        }
        let events: Vec<(u32, u8, u8)> = self
            .cat
            .events
            .iter()
            .map(|e| (e.hash, e.category, e.race_type))
            .collect();
        let shoots = crate::career_shoots::rows(self.globalb);
        let photos: Vec<(u32, u8, u8, f32)> = shoots
            .iter()
            .map(|r| (r.hash, r.kind, r.stage, r.threshold))
            .collect();
        let shops: Vec<(u32, u8, i8)> = self
            .cat
            .shops
            .iter()
            .map(|shop| (shop.hash, shop.discovery, shop.stage))
            .collect();
        let blocks: Vec<(i32, i32, i32, f32, i32)> = career
            .blocks
            .iter()
            .map(|b| {
                let n = |v: &[u32]| held(v).len() as i32;
                (n(&b.wins), n(&b.four), n(&b.ten), b.total, b.races as i32)
            })
            .collect();
        let won = |hash: u32| self.save.won.contains(&hash);
        let found = |hash: u32| self.save.shops_found.contains(&hash);
        let wins = crate::status_screen::wins(&events, &won).max(0) as u32;
        let s = crate::status_screen::Snapshot::of_career(&crate::status_screen::Career {
            bank: self.bank.min(i32::MAX as u32) as i32,
            entered: self.save.races_entered(wins).min(i32::MAX as u32) as i32,
            events: &events,
            photos: &photos,
            shops: &shops,
            done: &won,
            found: &found,
            sponsors: &self.save.sponsors,
            stage: career.stage,
            blocks: &blocks,
        });
        let mut past = Vec::new();
        for (what, value) in [
            ("the completion", s.completion),
            ("the wins' part", s.win_fraction),
        ] {
            if !(0.0..=1.0).contains(&value) {
                past.push(format!("{what} {value}"));
            }
        }
        for (what, (have, of)) in [
            ("the magazines", s.magazines),
            ("the DVDs", s.dvds),
            ("the stage's DVDs", s.stage_dvds),
        ] {
            if have > of {
                past.push(format!("{what} {have} of {of}"));
            }
        }
        for (region, &(have, of)) in s.hidden_shops.iter().enumerate() {
            if have > of {
                past.push(format!("region {region}'s shops {have} of {of}"));
            }
        }
        for (stage, average) in s.average.iter().enumerate() {
            if !(0.0..=300.0).contains(average) {
                past.push(format!("stage {stage}'s average {average}"));
            }
        }
        if self.bank > i32::MAX as u32 {
            past.push(format!("the bank {}", self.bank));
        }
        let kept = self
            .messages
            .as_ref()
            .map_or(0, |m| m.messages.entries.len());
        if kept >= crate::sms_manager::CAPACITY {
            past.push(format!("{kept} messages"));
        }
        if !past.is_empty() {
            self.find("counts", format!("{why}: {}", past.join(", ")));
        }
    }

    /// A part fitted (ours, [`Play::buy_looks`]'s): the Body shop's in its
    /// slot of `parts`, the rest in `custom`, a rim on both wheels; owned.
    pub(super) fn fit(&mut self, slot: usize, hash: u32) {
        let at = self.save.garage_car.unwrap_or(0);
        let Some(car) = self.save.garage.get_mut(at) else {
            return;
        };
        match crate::car_body::BodySlot::ALL
            .iter()
            .find(|body| body.car_slot() as usize == slot)
        {
            Some(&body) => {
                car.parts.retain(|(each, _)| *each != body);
                car.parts.push((body, hash));
            }
            None => {
                let slots: &[u16] = if slot == 29 {
                    &[29, 30]
                } else {
                    &[slot as u16]
                };
                for &each in slots {
                    car.custom.retain(|(held, _)| *held != each);
                    car.custom.push((each, hash));
                }
            }
        }
        // Kept in order, as the save's text reads it back.
        if let Err(at) = car.owned.binary_search(&hash) {
            car.owned.insert(at, hash);
        }
    }

    /// The opening's three races (`0xCA207583`, `0xCA207584`, `0x1BCB7AB0`)
    /// run in the first night's car, before the first lot: each listed once
    /// the first call is in (`+0x873F`), its queued event counted
    /// (`0x53E0B0`), one lost and run again twice; the third count sets
    /// `0x86347E`, which empties the list.
    pub(super) fn opening(&mut self) {
        self.save.opening_open = Some(true);
        for hash in crate::objective_queue::OPENING_RACES {
            let Some(event) = self.cat.event_by_hash(hash).cloned() else {
                self.find("D-Day", format!("no opening race {hash:08X}"));
                return;
            };
            self.reboot("the opening");
            let (listed, _, _) = self.listed();
            if self.save.opening_pending == Some(true) {
                if !listed.is_empty() {
                    self.find("D-Day", format!("{} listed past the third", listed.len()));
                }
                break;
            }
            if !listed.contains(&event.index) {
                self.find("D-Day", format!("{} is not listed", event.name));
            }
            self.race(&event);
            self.drain_queue();
        }
        let count = self.messages.as_ref().map(|m| m.objectives.opening_count());
        if count != Some(crate::objective_queue::OPENING_DONE)
            || self.save.opening_pending != Some(true)
        {
            self.find(
                "D-Day",
                format!(
                    "the opening's count {count:?}, its flag {:?}",
                    self.save.opening_pending
                ),
            );
        }
        self.reboot("the opening's end");
    }

    /// Every car the lot has, stock, taken to `target` at the shops open
    /// now, the best part for its price each time; what each costs.
    pub(super) fn every_car_reaches(&mut self, stage: i32, target: f32) {
        let kept = (self.save.clone(), self.bank);
        for shop in &self.cat.shops {
            crate::career::discover(shop, stage, &mut self.save.shops_found);
        }
        let mut costs: Vec<(u32, String)> = Vec::new();
        for model in self.lot() {
            self.save.garage = vec![savegame::CarSave::stock(&model)];
            self.save.garage_car = Some(0);
            let mut cost = 0u32;
            while self.rating() < target {
                let Some((slot, hash, price, _)) = self.best_look(false) else {
                    break;
                };
                self.fit(slot, hash);
                cost += price;
            }
            let rating = self.rating();
            if rating < target {
                self.find(
                    "rating",
                    format!(
                        "stage {stage}: the {model} reaches {rating:.2} at the shops, not {target}"
                    ),
                );
            }
            costs.push((cost, model));
        }
        (self.save, self.bank) = kept;
        costs.sort();
        if let (Some(least), Some(most)) = (costs.first(), costs.last()) {
            println!(
                "    stage {stage}: rating {target} for {} cars from {} ({}) to {} ({}), the bank {}",
                costs.len(),
                least.0,
                least.1,
                most.0,
                most.1,
                self.bank
            );
        }
    }
}

/// The careers played: a policy's name and its choices.
fn policies() -> Vec<(&'static str, Policy)> {
    let base = Policy {
        relaunch: true,
        ..Policy::default()
    };
    vec![
        ("in order", base.clone()),
        (
            "any order",
            Policy {
                order: Order::Random,
                row: 1,
                margins: &[0.5, 1.5, 2.5, 6.0],
                turns: true,
                pickups: true,
                opening: true,
                ..base.clone()
            },
        ),
        (
            "url first",
            Policy {
                order: Order::UrlFirst,
                row: 2,
                refuse: 3,
                margins: &[6.0],
                places: false,
                turns: true,
                ..base.clone()
            },
        ),
        (
            "sponsors first",
            Policy {
                order: Order::SponsorFirst,
                row: 3,
                margins: &[6.0, 35.0],
                cars: true,
                opening: true,
                ..base.clone()
            },
        ),
        (
            "last first",
            Policy {
                order: Order::Last,
                row: 9,
                margins: &[35.0],
                turns: true,
                cars: true,
                pickups: true,
                ..base.clone()
            },
        ),
        (
            "refuses",
            Policy {
                order: Order::Random,
                refuse: usize::MAX,
                row: 9,
                margins: &[0.5],
                outruns: false,
                ..base.clone()
            },
        ),
        (
            "the least",
            Policy {
                order: Order::Minimal,
                margins: &[0.0],
                places: false,
                outruns: false,
                ratings: true,
                ..base
            },
        ),
    ]
}

/// The sweep. `#[ignore]`d: it reads GLOBALB and `CARS`.
#[test]
#[ignore]
fn career_many_sweep() {
    let Ok(globalb) = std::fs::read(format!("{ROOT}/nfsu2/GLOBAL/GLOBALB.BUN")) else {
        return;
    };
    let cat = Catalogue::parse(&globalb).expect("the career's tables");
    let db = crate::car_parts_db::PartsDatabase::parse(&globalb);
    let owners = crate::car_parts_db::OwnerTable::parse(&globalb);
    let looks = looks(&globalb, db.as_ref(), owners.as_ref());
    assert!(looks.is_some(), "the shops' tables");
    // A car lot stands open the career through, and the crib from D-Day's
    // first delivery on, neither to be found first.
    for (kind, condition) in [(4, 0), (0, DDAY[0])] {
        assert!(cat.shops.iter().any(|shop| {
            (shop.kind, shop.discovery, shop.condition_value) == (kind, 0, condition)
                && shop.stage == 0
        }));
    }
    let seeds: u32 = std::env::var("MANY_SEEDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    let only = std::env::var("MANY_POLICY").ok();
    let mut findings = Vec::new();
    let mut careers = 0;
    // Each policy from a new game, then the Developer's six other starts
    // (`career_start`) in any order.
    let mut plays: Vec<(String, Policy, Spot)> = policies()
        .into_iter()
        .map(|(name, policy)| (name.to_string(), policy, Spot::DDay))
        .collect();
    for (at, label) in crate::career_start::LABELS.iter().enumerate().skip(1) {
        let policy = Policy {
            opening: false,
            late: true,
            ..plays[1].1.clone()
        };
        plays.push((
            format!("from {label}"),
            policy,
            Spot::from_choice(at as f32),
        ));
    }
    for (name, policy, spot) in plays {
        if only.as_ref().is_some_and(|only| *only != name) {
            continue;
        }
        let one = policy.order == Order::First || spot != Spot::DDay;
        let seeds = if one { 1 } else { seeds };
        for seed in 1..=seeds {
            careers += 1;
            let policy = Policy {
                seed: seed.wrapping_mul(0x9E37_79B9),
                ratings: policy.ratings && seed == 1,
                ..policy.clone()
            };
            // A new game's save (`career_start`, D-Day).
            let save = crate::career_start::new_career(
                &cat,
                &crate::career_shoots::rows(&globalb),
                &crate::car_rating::stage_factors(&globalb).unwrap_or_default(),
                spot,
                "240SX",
                Some("SWEEP".to_string()),
            );
            let progress = Career::replay(&cat, &save.won).0.held_at(save.career_stage);
            let mut play = Play {
                name: format!("{name} {seed}"),
                cat: &cat,
                globalb: &globalb,
                bank: save.bank.unwrap_or(0),
                save,
                canon_races: progress.blocks.map(|b| b.races),
                progress: Some(progress),
                findings: Vec::new(),
                log: Vec::new(),
                last: None,
                messages: CareerMessages::from_globalb(&globalb),
                canon_messages: Vec::new(),
                played: 0,
                records: crate::race_records::Records::default(),
                canon_records: Vec::new(),
                cars_open: Vec::new(),
                lanes_open: Vec::new(),
                looks: looks.as_ref(),
                mag_progress: Vec::new(),
                canon_dvd: Vec::new(),
                relaunched: true,
                deferred: None,
                policy,
            };
            if spot == Spot::DDay {
                play.dday();
            }
            let mut steps = 0;
            while steps < 1500 && play.step() {
                steps += 1;
            }
            if play.stage() != crate::career_progress::TERMINAL {
                let text = format!("stage {} after {steps} steps", play.stage());
                play.find("the end", text);
            } else {
                play.reboot("the end's relaunch");
                play.after_the_end();
                play.reboot("after the end");
                if play.policy.order == Order::First {
                    play.everything();
                    play.reboot("everything won");
                }
            }
            println!(
                "{} : stage {}, {} races, bank {}, {} done, {} messages, {} cars, outruns {:?}",
                play.name,
                play.stage(),
                play.played,
                play.bank,
                play.save.won.len(),
                play.messages
                    .as_ref()
                    .map_or(0, |m| m.messages.entries.len()),
                play.save.garage.len(),
                play.save.outruns,
            );
            if std::env::var("FLOW_LOG").is_ok() {
                for line in &play.log {
                    println!("  {line}");
                }
            }
            let mut seen: Vec<(&str, usize)> = Vec::new();
            for finding in &play.findings {
                match seen.iter_mut().find(|(rule, _)| *rule == finding.rule) {
                    Some((_, count)) => *count += 1,
                    None => {
                        println!("  FINDING {}: {}", finding.rule, finding.text);
                        seen.push((finding.rule, 1));
                    }
                }
            }
            for (rule, count) in seen.iter().filter(|(_, count)| *count > 1) {
                println!("  ({count} findings of {rule})");
            }
            findings.extend(play.findings);
        }
    }
    let mut rules: Vec<&str> = findings.iter().map(|f| f.rule).collect();
    rules.sort_unstable();
    rules.dedup();
    assert!(
        findings.is_empty(),
        "{} findings ({rules:?}) in {careers} careers",
        findings.len()
    );
}
