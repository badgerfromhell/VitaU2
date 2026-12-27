//! The career's progress through its stages (N21,
//! `tools/research-next/n21_progression_spec.json`): a won race registered in
//! its authored stage's hash arrays (`0x513390`), that stage's gate
//! (`0x532C60`) and the advance (`0x528320`).
//!
//! The career's stage (`+0x7AF8`) moves only here. A stage with an end race
//! (`0x34A18 +0x28`) requires it and the stage's mandatory objectives
//! (`0x34A16`: stage `+0x25`, active `+0x35`, hash `+0x20`); stage 1, which
//! has none, requires every event authored to it. A requirement is met when
//! the first progress record of its hash is in state 1 (`0x500B80`), not by a
//! stage's counts. The gate checks the race's **authored** stage and latches
//! its block's flag once; the advance steps the career by one only when it is
//! on that stage, and a notification is enqueued only when none is pending.
//! Stage 6, after the final race, is terminal: it has no config and there is
//! no seventh.
//!
//! The mandatory objectives past stage 1 are photo shoots and covers
//! (`0x541210` to `0x541090`, N6 and N14); until those finish in the port,
//! the career stops at stage 2. The save keeps the races won, in order
//! (`savegame::SaveGame::won`), and [`Career::replay`] rebuilds the career
//! from them stage by stage; the original saves the blocks themselves
//! (`0x514530`).

use crate::career::{Catalogue, Entry, Event, StageProgress};

/// The race hashes of a stage's block (`+0x00`, 35), its sponsor's (`+0x8C`,
/// four), its U.R.L. races' (`+0x9C`, ten) and its missions' (`+0xC4`, six).
pub const WINS: usize = 35;
pub const FOUR: usize = 4;
pub const TEN: usize = 10;
pub const AUX: usize = 6;
/// The blocks: six authored stages and two past the last
/// (`save+0x72D8 + 0x104 x stage`).
pub const BLOCKS: usize = 8;
/// The terminal stage, the final race won.
pub const TERMINAL: i32 = 6;

/// Which of a block's arrays a won race is registered in (`0x513390`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Array {
    /// An ordinary race (category 3) that is not an SUV's.
    Wins,
    /// A sponsor's (category 1).
    Four,
    /// A U.R.L. race (category 2).
    Ten,
}

/// `0x513390`'s choice; `None` for an SUV's ordinary race or any other
/// category, which registers nowhere.
pub fn array_for(category: u8, suv: u8) -> Option<Array> {
    match category {
        3 if suv != 1 => Some(Array::Wins),
        1 => Some(Array::Four),
        2 => Some(Array::Ten),
        _ => None,
    }
}

/// A stage's block as the progression reads and writes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub wins: [u32; WINS],
    pub four: [u32; FOUR],
    pub ten: [u32; TEN],
    /// The mandatory missions done (`0x541090`).
    pub aux: [u32; AUX],
    /// `+0xE0`: the reputation the stage's races have earned.
    pub total: f32,
    /// `+0xE4`: the races counted in it; D-Day's are not.
    pub races: u32,
    /// The gate's latch (`0x532C60`).
    pub flag: u8,
}

impl Default for Block {
    fn default() -> Self {
        Block {
            wins: [0; WINS],
            four: [0; FOUR],
            ten: [0; TEN],
            aux: [0; AUX],
            total: 0.0,
            races: 0,
            flag: 0,
        }
    }
}

/// The first slot holding 0 or the hash takes it; a full array takes nothing
/// (`0x513390`, `0x541090`).
fn first_free(slots: &mut [u32], hash: u32) -> Option<usize> {
    let at = slots.iter().position(|&slot| slot == 0 || slot == hash)?;
    slots[at] = hash;
    Some(at)
}

impl Block {
    /// A won race into its array, the slot written.
    pub fn register(&mut self, array: Array, hash: u32) -> Option<usize> {
        match array {
            Array::Wins => first_free(&mut self.wins, hash),
            Array::Four => first_free(&mut self.four, hash),
            Array::Ten => first_free(&mut self.ten, hash),
        }
    }

    /// A mandatory mission done (`0x541090`).
    pub fn mission(&mut self, hash: u32) -> Option<usize> {
        first_free(&mut self.aux, hash)
    }

    /// The counts the career's rules read (`career::StageProgress`).
    pub fn progress(&self) -> StageProgress {
        let count = |slots: &[u32]| slots.iter().filter(|&&slot| slot != 0).count() as u32;
        StageProgress {
            wins: count(&self.wins),
            ten: count(&self.ten),
            four: count(&self.four),
            sponsor_done: self.four,
            ..StageProgress::default()
        }
    }
}

/// What a stage requires to end (`0x532C60`), in the catalogue's order, once
/// each; empty for a stage with no config.
pub fn required(cat: &Catalogue, stage: i32) -> Vec<u32> {
    let Some(config) = cat.stage(stage) else {
        return Vec::new();
    };
    let mut out: Vec<u32> = Vec::new();
    let mut push = |hash: u32| {
        if !out.contains(&hash) {
            out.push(hash);
        }
    };
    if config.end_hash != 0 {
        push(config.end_hash);
        for row in &cat.objectives {
            if i32::from(row.stage) == stage && row.mandatory != 0 {
                push(row.hash);
            }
        }
    } else {
        for event in &cat.events {
            if i32::from(event.stage) == stage {
                push(event.hash);
            }
        }
    }
    out
}

/// The stages' blocks holding a config (`+0x100`), bit n stage n: the
/// career's reset gives every block its stage's (`0x500700` from
/// `0x500190`), played or not, so stages 0 to 5 have one. It is what the
/// status screen's hidden shops ask before a region's row (`0x4E13C0`), the
/// stage under way's too; a stage not finished ends them.
pub fn configured(cat: &Catalogue) -> u32 {
    (0..BLOCKS as i32)
        .filter(|&stage| cat.stage(stage).is_some())
        .fold(0, |mask, stage| mask | 1 << stage)
}

/// `0x500B80`: the first record of the hash is done.
fn complete(entries: &[Entry], hash: u32) -> bool {
    entries
        .iter()
        .find(|entry| entry.hash == hash)
        .is_some_and(|entry| entry.state == 1)
}

/// The gate's answer: its flag after, and whether it calls the advance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    pub flag: u8,
    pub advance: bool,
}

/// `0x532C60`: a latched gate does nothing; an open one latches when every
/// requirement is met, and only then asks for the advance.
pub fn gate(required: &[u32], entries: &[Entry], flag: u8) -> Gate {
    if flag != 0 {
        return Gate {
            flag,
            advance: false,
        };
    }
    let ready = required.iter().all(|&hash| complete(entries, hash));
    Gate {
        flag: u8::from(ready),
        advance: ready,
    }
}

/// The advance's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advance {
    pub stage: i32,
    /// The notification byte (`0x862838`): the new stage, kept as it was
    /// when the advance is refused.
    pub notify: u8,
    /// A stage-change notification enqueued: only when none was pending.
    pub enqueue: bool,
}

/// `0x528320`: the career steps by one when it is on the requested stage,
/// with no clamp (5 goes to 6); the words compare whole.
pub fn advance(current: i32, requested: i32, notify: u8) -> Advance {
    if current != requested {
        return Advance {
            stage: current,
            notify,
            enqueue: false,
        };
    }
    let stage = current.wrapping_add(1);
    Advance {
        stage,
        notify: stage as u8,
        enqueue: notify == 0,
    }
}

/// The career's progress: its stage, the pending notification and the
/// stages' blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct Career {
    pub stage: i32,
    pub notify: u8,
    pub blocks: [Block; BLOCKS],
}

impl Default for Career {
    fn default() -> Self {
        Career {
            stage: 0,
            notify: 0,
            blocks: [Block::default(); BLOCKS],
        }
    }
}

/// D-Day's two races (`0xDD60E402`, `0xDD60E403`): their reputation is not
/// counted in the stage (`0x541420`).
pub const DDAY: [u32; 2] = [0xDD60_E402, 0xDD60_E403];

impl Career {
    /// A block, `None` past the eighth or below 0.
    pub fn block(&self, stage: i32) -> Option<&Block> {
        usize::try_from(stage)
            .ok()
            .and_then(|at| self.blocks.get(at))
    }

    /// A race won for the first time, its progress record already done in
    /// `entries` (`0x541420`): its reputation into its authored stage
    /// (`+0xE0`, `+0xE4`, not D-Day's), the hash into that stage's array,
    /// the stage's gate and the advance, in the original's order. Returns
    /// the advance when the gate called it.
    pub fn race_won(
        &mut self,
        cat: &Catalogue,
        entries: &[Entry],
        event: &Event,
        reputation: f32,
    ) -> Option<Advance> {
        let stage = i32::from(event.stage);
        let at = usize::try_from(stage).ok().filter(|&at| at < BLOCKS)?;
        let block = &mut self.blocks[at];
        if !DDAY.contains(&event.hash) {
            block.total += reputation;
            block.races = block.races.wrapping_add(1);
        }
        if let Some(array) = array_for(event.category, event.suv) {
            block.register(array, event.hash);
        }
        self.check(cat, entries, stage)
    }

    /// A shoot rewarded, a magazine's or a cover's, mandatory or not
    /// (`0x541930` -> `0x541210` -> `0x541090`, N46): its hash into the
    /// *current* stage's six words, then that stage's gate. `0x541210`
    /// hands `0x541090` the block of `+0x7AF8` (`0x5412A6`: `ecx = career +
    /// 0x72D8 + 0x104 * [career + 0x7AF8]`), whatever the shoot's own stage.
    /// The mission's own record is not done yet: the caller completes it
    /// after (`0x533680`).
    pub fn mission_done(
        &mut self,
        cat: &Catalogue,
        entries: &[Entry],
        hash: u32,
    ) -> Option<Advance> {
        let stage = self.stage;
        let at = usize::try_from(stage).ok().filter(|&at| at < BLOCKS)?;
        self.blocks[at].mission(hash);
        self.check(cat, entries, stage)
    }

    /// The gate of `stage` and, when it calls, the advance.
    ///
    /// A block with no config (6 and 7: the `0x34A18` rows are stages 0 to
    /// 5, `0x500190`) has no gate here: the original's, its flag clear,
    /// reads the null config's `+0x28` (`0x532C74`), which no game
    /// survives. Only a shoot paid after the final reaches it
    /// (`0x541210` -> `0x541090` on the current block; a race's post gates
    /// the race's own stage). The port leaves the career where it is
    /// (ours): an empty requirement would otherwise open the gate and step
    /// to a seventh stage.
    pub fn check(&mut self, cat: &Catalogue, entries: &[Entry], stage: i32) -> Option<Advance> {
        let at = usize::try_from(stage).ok().filter(|&at| at < BLOCKS)?;
        cat.stage(stage)?;
        let opened = gate(&required(cat, stage), entries, self.blocks[at].flag);
        self.blocks[at].flag = opened.flag;
        if !opened.advance {
            return None;
        }
        let step = advance(self.stage, stage, self.notify);
        self.stage = step.stage;
        self.notify = step.notify;
        Some(step)
    }

    /// A race registered at its results (`0x54CA60`'s `0x513390`): its hash
    /// into its authored stage's array, nothing else (no entry, no gate,
    /// no `+0xE0`/`+0xE4`). The slot, if it took one.
    pub fn register(&mut self, event: &Event) -> Option<usize> {
        let at = usize::try_from(event.stage)
            .ok()
            .filter(|&at| at < BLOCKS)?;
        let array = array_for(event.category, event.suv)?;
        self.blocks[at].register(array, event.hash)
    }

    /// The races registered and never posted won (the save's
    /// `registered`, a win forfeited by Restart: `0x541A10` writes no
    /// block), each into its authored stage's array; a hash already there
    /// stays once, a hash the catalogue knows as no event is skipped.
    pub fn with_registered(mut self, cat: &Catalogue, registered: &[u32]) -> Career {
        for &hash in registered {
            if let Some(event) = cat.event_by_hash(hash) {
                self.register(event);
            }
        }
        self
    }

    /// The stages' reputation as the save keeps it (`+0xE0`), by stage.
    pub fn with_reputation(mut self, totals: &[f32]) -> Career {
        for (block, &total) in self.blocks.iter_mut().zip(totals) {
            block.total = total;
        }
        self
    }

    /// The first wins `+0xE4` does not count, as the save keeps them
    /// (`SaveGame::reputation_uncounted`), by stage: taken off the races the
    /// replay counted.
    pub fn with_uncounted(mut self, uncounted: &[u32]) -> Career {
        for (block, &races) in self.blocks.iter_mut().zip(uncounted) {
            block.races = block.races.saturating_sub(races);
        }
        self
    }

    /// The career rebuilt from the races won and the mandatory missions
    /// done (N46's shoots and covers), in the order done, taken stage by
    /// stage as the original offers them, a stage's end race last; a hash
    /// the catalogue does not know is skipped. A mission is rewarded first,
    /// its gate run before it is complete (`0x541090`), then completed
    /// (`0x533680`). The reputation totals stay 0: [`Self::with_reputation`]
    /// gives the save's; [`Self::held_at`] the stage the live career was
    /// left at.
    pub fn replay(cat: &Catalogue, won: &[u32]) -> (Career, Vec<Entry>) {
        enum Done<'a> {
            Race(&'a Event),
            Mission(u32),
        }
        let mut career = Career::default();
        let mut entries: Vec<Entry> = Vec::new();
        for stage in 0..BLOCKS as i32 {
            let end = cat.stage(stage).map_or(0, |config| config.end_hash);
            let mut ordered: Vec<Done> = won
                .iter()
                .filter_map(|&hash| match cat.event_by_hash(hash) {
                    Some(event) => (i32::from(event.stage) == stage).then_some(Done::Race(event)),
                    // Every shoot done, the magazines too (`0x541930`
                    // rewards both), in its own stage's turn: the save
                    // keeps no blocks, so the stage it was rewarded in is
                    // taken as its own.
                    None => cat
                        .objectives
                        .iter()
                        .find(|row| row.hash == hash)
                        .filter(|row| i32::from(row.stage) == stage)
                        .map(|row| Done::Mission(row.hash)),
                })
                .collect();
            ordered.sort_by_key(|done| matches!(done, Done::Race(event) if event.hash == end));
            for done in ordered {
                match done {
                    Done::Race(event) => {
                        if entries.iter().any(|entry| entry.hash == event.hash) {
                            continue;
                        }
                        entries.push(Entry {
                            hash: event.hash,
                            kind: 0,
                            state: 1,
                        });
                        career.race_won(cat, &entries, event, 0.0);
                    }
                    Done::Mission(hash) => {
                        if entries.iter().any(|entry| entry.hash == hash) {
                            continue;
                        }
                        entries.push(Entry {
                            hash,
                            kind: 0,
                            state: 2,
                        });
                        career.mission_done(cat, &entries, hash);
                        let last = entries.len() - 1;
                        entries[last].kind = 2;
                        entries[last].state = 1;
                    }
                }
            }
        }
        (career, entries)
    }

    /// The career held at the stage the live one was left at, when that is
    /// below the replay's: a stage whose last requirement was a mission
    /// waits for its next gate (`0x541090`, `0x541420`; N46), which the
    /// replay's order runs early. The stages from there are unlatched so
    /// their gates can call again.
    pub fn held_at(mut self, stage: Option<i32>) -> Career {
        if let Some(stage) = stage.filter(|&stage| (0..self.stage).contains(&stage)) {
            self.stage = stage;
            for block in self.blocks.iter_mut().skip(stage as usize) {
                block.flag = 0;
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hidden shops' rows run to the stage under way, a race won in it
    /// or not (`0x4E13C0`).
    #[test]
    fn the_stage_under_ways_hidden_shops_are_listed() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let cat = Catalogue::parse(&globalb).expect("the career's tables");
        assert_eq!(configured(&cat), 0b11_1111);
        let regions = |completed: u32| {
            crate::status_screen::career_rows(
                &crate::status_screen::Snapshot::default(),
                completed,
                configured(&cat),
                0,
                &|_| String::new(),
            )
            .iter()
            .filter(|row| (0..5).any(|n| row.key == crate::status_screen::field::REGION_BASE + n))
            .count()
        };
        assert_eq!([0b1, 0b11, 0b111, 0b11_1111].map(regions), [1, 2, 3, 5]);
    }

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn catalogue() -> Option<Catalogue> {
        Catalogue::parse(&std::fs::read(GLOBALB).ok()?)
    }

    /// Every stage's races and its mandatory missions, D-Day first, replay
    /// the career to its end; the live stage a save keeps holds it.
    #[test]
    fn the_career_replays_to_its_end_with_its_missions() {
        let Some(cat) = catalogue() else {
            return;
        };
        let mut won: Vec<u32> = vec![DDAY[0], DDAY[1]];
        for stage in 1..TERMINAL {
            for event in cat.events.iter().filter(|e| i32::from(e.stage) == stage) {
                won.push(event.hash);
            }
            for row in cat
                .objectives
                .iter()
                .filter(|row| i32::from(row.stage) == stage && row.mandatory != 0)
            {
                won.push(row.hash);
            }
        }
        let (career, entries) = Career::replay(&cat, &won);
        assert_eq!(career.stage, TERMINAL);
        for stage in 2..TERMINAL {
            let block = career.blocks[stage as usize];
            let missions = cat
                .objectives
                .iter()
                .filter(|row| i32::from(row.stage) == stage && row.mandatory != 0)
                .count();
            assert_eq!(
                block.aux.iter().filter(|&&word| word != 0).count(),
                missions,
                "stage {stage}"
            );
            assert_eq!(block.flag, 1);
        }
        assert!(entries
            .iter()
            .filter(|entry| entry.kind == 2)
            .all(|entry| entry.state == 1));
        // Without stage 2's missions the career stops at 2.
        let missing: Vec<u32> = won
            .iter()
            .copied()
            .filter(|&hash| {
                !cat.objectives
                    .iter()
                    .any(|row| row.hash == hash && row.stage == 2 && row.mandatory != 0)
            })
            .collect();
        assert_eq!(Career::replay(&cat, &missing).0.stage, 2);
        // Held at 3 by the save: 3's gate open again, the latches below kept.
        let held = career.clone().held_at(Some(3));
        assert_eq!(held.stage, 3);
        assert_eq!(held.blocks[2].flag, 1);
        assert_eq!(held.blocks[3].flag, 0);
        assert_eq!(career.clone().held_at(None), career);
        assert_eq!(career.clone().held_at(Some(9)), career);
    }

    /// A race registered and not posted counts in its stage's array alone:
    /// the stage, the flags, `races`, `total` and the entries unchanged.
    #[test]
    fn a_registered_race_counts_in_its_array_alone() {
        let Some(cat) = catalogue() else {
            return;
        };
        let stage_one: Vec<u32> = cat
            .events
            .iter()
            .filter(|event| event.stage == 1 && array_for(event.category, event.suv).is_some())
            .map(|event| event.hash)
            .collect();
        let won = vec![stage_one[0], DDAY[0], DDAY[1]];
        let (career, entries) = Career::replay(&cat, &won);
        let career = career.with_reputation(&[0.0, 12.0]);
        let registered = career
            .clone()
            .with_registered(&cat, &[stage_one[1], stage_one[0], 0x1234_5678]);
        let before = career.blocks[1].progress();
        let after = registered.blocks[1].progress();
        assert_eq!(
            after.wins + after.four + after.ten,
            before.wins + before.four + before.ten + 1
        );
        assert_eq!(registered.stage, career.stage);
        for (a, b) in registered.blocks.iter().zip(career.blocks.iter()) {
            assert_eq!((a.flag, a.races, a.total), (b.flag, b.races, b.total));
        }
        // The entries come from the replay alone.
        assert_eq!(Career::replay(&cat, &won).1, entries);
    }

    /// The save's races, in any order, rebuild the career stage by stage;
    /// a stage's missions undone hold it there.
    #[test]
    fn the_career_replays_from_the_races_won() {
        let Some(cat) = catalogue() else {
            return;
        };
        let (fresh, _) = Career::replay(&cat, &[]);
        assert_eq!(fresh.stage, 0);
        let stage_one: Vec<u32> = cat
            .events
            .iter()
            .filter(|event| event.stage == 1)
            .map(|event| event.hash)
            .collect();
        // Stage 1's races won before D-Day's end: still in order.
        let mut won = stage_one.clone();
        won.push(DDAY[1]);
        let (career, entries) = Career::replay(&cat, &won);
        assert_eq!(career.stage, 2);
        assert_eq!(career.blocks[1].flag, 1);
        assert!(entries.iter().all(|entry| entry.state == 1));
        // Stage 2's end race alone: its mission is not done.
        won.push(cat.stage(2).unwrap().end_hash);
        let (career, _) = Career::replay(&cat, &won);
        assert_eq!(career.stage, 2);
        assert_eq!(career.blocks[2].flag, 0);
        // Without D-Day's end nothing moves.
        let (career, _) = Career::replay(&cat, &stage_one);
        assert_eq!(career.stage, 0);
    }
}
