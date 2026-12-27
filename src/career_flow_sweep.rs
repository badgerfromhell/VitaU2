//! The career's flow harness (ours, 2026-12-10): each test profile of
//! `vita-build/test-saves/profiles` (`test_saves`, the README names each
//! one's place) loaded as a career's boot loads it and played on, its next
//! races won as the career's free roam lists them, through the pieces
//! `main.rs` runs between a race's results and the next free roam
//! (`career_flow`: the list's state, the results' registration, the post)
//! and the modules it calls (the engage's count, the race's purse, the
//! sponsor offer and its signing, the save's text). A stage whose list
//! holds its end race alone has its mandatory DVD shoots and covers done
//! as `main.rs`'s photo shoot completes one.
//!
//! After each race the career is checked against the original's rules,
//! each written here from the reference 1.2 executable, not from the
//! port's modules:
//!
//! - **cash**: the post pays the event's `+0x30`, a sponsor's race
//!   (`+0x34` 1) with a sponsor signed on the current stage's block
//!   (`+0x7AF8`, the block's `+0xE8`) that sponsor's `+0x02` (`0x541420`,
//!   `0x532E50`); a signing its sponsor's `+0x0C` once (`0x532CF0`);
//! - **reputation**: into the event's authored stage's block (`+0x37`,
//!   `0x541420` sets ECX to `+0x72D8 + 0x104 x stage`), `+0xE0` the
//!   reputation and `+0xE4` one more race, D-Day's two not (`0x513430`);
//! - **arrays**: the hash into that block's 35 (category 3, not an SUV's),
//!   four (category 1) or ten (category 2) (`0x513390`);
//! - **stage**: the authored stage's gate (`0x532C60`): with no end race
//!   (`config+0x28` 0) every event of the stage done (`0x5130A0`), else the
//!   end race and every mandatory objective of the stage (`+0x25`, `+0x35`)
//!   done (`0x500B80`, `0x513490`); then one step if the career is on that
//!   stage (`0x528320`);
//! - **sponsor offer**: after a race at a stage past 1 with no sponsor on
//!   the stage's block (`0x4A4610`, `0x500610`): a config slot under its
//!   count with a sponsor whose wins threshold the stage's 35 reach
//!   (`0x5004D0`), and one of them with its cutoff at or under the previous
//!   stage's `+0xE0 / +0xE4` (`0x5005E0` on block `stage - 1`, `0x500670`);
//! - **sponsor's races**: the list's selectors 6 to 10 ask the current
//!   stage block's signed sponsor (`0x527AA0`, `0x5137C0` reads
//!   `0x862100 + 0x104 x stage`, the block's `+0xE8`) for its kinds 1, 3,
//!   2, 4 and 5, less those won (`+0x8C`): with a sponsor signed whose
//!   kinds ask for a race type the stage has an unwon sponsor's race of,
//!   the list holds a sponsor's race;
//! - **places**: the special places listed (`0x527D30` -> `0x527970` on
//!   the current block): none once the stage's end race is done, else
//!   each of the stage not done whose count by its kind (the 35, the ten,
//!   `+0xDC` the outruns won, the four) reaches its threshold; an outrun
//!   won pays the stage config's `+0x02` and counts one more in `+0xDC`
//!   (`0x541320`), one won each step while a unique part's place waits;
//! - **carried list**: an event listed and not won is listed again at the
//!   next rebuild of the same stage (`0x527D30` copies the last list,
//!   `+0x71C8`, and re-appends each of the current stage, not an SUV's,
//!   not done, before the selectors draw);
//! - **messages**: the career's retained messages (`0x5295F0` and
//!   `0x529670` refuse one retained already, `0x514CB0`) against a queue
//!   kept by the executable's own selectors: a win's post
//!   (`0x541420`) sends `0x529920`'s, trigger 1 naming the race (`+8` or
//!   `+C`) and triggers 9, 10 and 12 the four, the ten or the 35 of the
//!   stage the parameter's high half names at least its low half
//!   (`0x501370`: `0x8620A4 + 0x104 x (p0 >> 16)`, and `0x500520` /
//!   `0x5004D0` on `0x862018 + 0x104 x (p0 >> 16)`), then after the gate
//!   `0x533B40`'s kind-0 rows of the current stage at an exact count of its
//!   35 (`0x5338C0`, the row's `+8` message); an outrun's start in a career
//!   sends trigger 4 (`0x607180` -> `0x532E30` -> `0x529B50`, with
//!   `0x850078` 1), its win trigger 5 (`0x541320` -> `0x529BD0`) and the
//!   current stage's kind-2 rows at an exact count of its outruns won
//!   (`0x533A90`, `+0xDC`); nothing else sends;
//! - **a loss**: a race lost first, now and then: the engage counts it
//!   (`0x541160`), the results register nothing (`0x54CA60`: `0x5287A0`
//!   false), and its post is `0x528500` (its progress record 4, which
//!   nothing reads, and the objectives' event end): no cash, reputation,
//!   array, stage, sponsor or message; the save after is the save before
//!   but Races Entered;
//! - **U.R.L.'s rounds**: an event with more than one track slot (`+0x7E`,
//!   four at most, `0x532EA0`) runs a round on each, engaged once; Next
//!   Race moves the round on (`0x541580`) and posts nothing, the points
//!   are `0x7F7B88`'s by place (8, 6, 4, 3, 2, 1, 0) over the rounds
//!   finished (`0x513EB0`), the winner the most, the player on a tie
//!   (`0x528710`), and the event won and posted only when every round is
//!   run with the player the winner (`0x5287A0`): played second in round
//!   one and first after;
//! - **the DVDs' messages and the Visual Rating**: the car in use's rating
//!   (`0x528410`: the career's car, `0x5234C0`; `car_rating::saved_ride`
//!   on the save's garage car) at each free roam entry (`0x60A680` ->
//!   `0x5412D0` -> `0x5331C0`: the load, after each race's relaunch, after
//!   the shops): each DVD (types 2 and 4) of the career's stage whose
//!   `+0x3C` the rating reaches and that has no progress row yet (made
//!   once, kept in the save, a done DVD's too) gets one and the message of
//!   its threshold truncated (`0x5299B0`: trigger 14, `SMS_DVD_COVER_<n>`);
//!   one met and not done is open (state 2) and its photographer offers it
//!   (`0x501150`, no stage read). The test profiles' cars are stock, so a
//!   stage's DVDs past the car's rating are met by fitting visual parts
//!   first (ours: the part the career's shops offer that adds the most
//!   points for its price, `shop_access::visual`, `shop_prices`);
//! - **shoots**: paid at the car's rating (`0x541210`: the rating times
//!   the current block's config `+4`, `0x500190`'s row of its stage, 0 with
//!   none, plus `+0x26`), a magazine (types 1 and 3, `+0x3C` 0, no rating
//!   gate at any stage) opened by its task's start and shot at its
//!   photographer; one of stage 5's left opened and shot after the final
//!   (its task lost to the final's relaunch): offered at stage 6, paid its
//!   `+0x26` alone (block 6 has no config), its hash in block 6's words and
//!   no gate (the original's reads the null config, `0x532C74`), the career
//!   left at 6;
//! - **race records**: every race's close registers the player's run
//!   (`0x515990` -> `0x502DF0`): its track, laps and direction (`0x502A50`)
//!   hold the shortest valid time (`+0x10` not 0 nor `0x7FFFFFFF`), a
//!   drift track an entry; the table reads back from its text;
//! - **unlocks**: each car of the unlock table (`0x34A1F`, `0x513C50`) open
//!   when the event of the region's column is done or names none, each
//!   price lane of code 2 to 4 (`0x34A1C`, `0x515360`) open when the count
//!   (2 the 35, 3 the ten, 4 the four) of the stage its parameter's signed
//!   high half names reaches its low half; none closes again, and by stage
//!   6 every one is open;
//! - **district barriers**: the stage a boot reads from the save written
//!   (`career_flow::boot_stage`) is the career's (`0x862838`), and free
//!   roam's world setup names `0x578060`'s groups by it: the track's two,
//!   `FREE_ROAM` (at stage 0 `FREE_ROAM_STAGE0` with a car of the career's
//!   own, `0x86347D`, else `FREE_ROAM_STAGE0A`) and `BARRIERS_CAREER<n>`;
//! - **D-Day forward**: a new game (`TDDay`) started (`0x495A30`), A
//!   delivered at its shop (`0x54CAF0` -> `0x541420`), the lot's first stock
//!   car taken (`0x541540`), B at its shop: nothing paid, no reputation, no
//!   array, B's done ends stage 0 (`0x532C60`), A's and B's messages, and
//!   on into stage 1's list;
//! - **a PC profile**: the backup's first (`pc_profile`, as the profile
//!   list's import writes it), its career as the port's load builds it
//!   (the races won replayed, the registered, the reputation, the saved
//!   stage) against the file's own stage blocks (`+0x72D8`: each array's
//!   hashes, the reputation, the stage `+0x7AF8`), then played on as
//!   `PC <name>`; the last list (`+0x71C8`) is not in the file
//!   (`0x514530`, `0x529230` skip it), so the original's load starts
//!   without one too;
//! - **movies**: a round's intro (`+0x02`) at the engage's start alone
//!   (`0x499B50`, the queue `0x53D630`'s one caller; Next Race `0x4BEC90`
//!   none), and Return to Explore's outro after the post (`0x54C9D0` ->
//!   `0x513A50`): none after a race started from the crib's World Map
//!   (`+0xD27`), the event's `+0x04` once done, Scene07 when the post left
//!   the career at 2 off the event's stage, the final race's Scene15 or
//!   Scene16;
//! - **races entered**: one more at each engage (`0x541160`, `+0x872C`);
//! - **save**: the text written reads back equal, and passes the load's
//!   check.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive career_flow_sweep --
//! --ignored --nocapture` (`FLOW_PROFILES=TS2Stock,TS3Mid` for some;
//! `FLOW_RACES=n` races per profile, 200 by default; `FLOW_LOG=1` prints
//! each step).

use crate::career::{Catalogue, Event, Rng, FINAL_EVENT};
use crate::career_flow::{self, ListInput};
use crate::career_messages::CareerMessages;
use crate::career_post::Post;
use crate::career_progress::{Career, DDAY};
use crate::savegame::{self, SaveGame};
use crate::sms_data::{MessageData, MessageDef};

const ROOT: &str = "..";

#[path = "career_many_sweep.rs"]
mod many;
use many::Policy;

/// A difference from the original's rule.
struct Finding {
    profile: String,
    rule: &'static str,
    text: String,
}

/// `0x532C60`'s requirements, from the catalogue as the executable reads
/// it: no end race (`config+0x28` 0), every event whose `+0x37` is the
/// stage (`0x5130A0`); else the end race (`0x500B80`) and every objective
/// whose `+0x25` is the stage with `+0x35` set (`0x513490`).
fn canon_required(cat: &Catalogue, stage: i32) -> Vec<u32> {
    let Some(config) = cat.stage(stage) else {
        return Vec::new();
    };
    if config.end_hash == 0 {
        cat.events
            .iter()
            .filter(|e| i32::from(e.stage) == stage)
            .map(|e| e.hash)
            .collect()
    } else {
        std::iter::once(config.end_hash)
            .chain(
                cat.objectives
                    .iter()
                    .filter(|o| i32::from(o.stage) == stage && o.mandatory != 0)
                    .map(|o| o.hash),
            )
            .collect()
    }
}

/// `0x5137C0`'s kinds by selector 6 to 10 (`0x527AA0`), and the race type
/// each selector lists (`0x527970`'s selector test, category 1).
const SPONSOR_KIND_OF_SELECTOR: [i8; 5] = [1, 3, 2, 4, 5];

/// Whether the original's quota asks for a sponsor's race the stage still
/// has: a kind the signed sponsor asks for more of than are won, with an
/// unwon category-1 event of the stage of that selector's type.
fn sponsor_race_due(cat: &Catalogue, sponsor_hash: u32, stage: i32, won: &[u32]) -> bool {
    let Some(sponsor) = cat.sponsors.iter().find(|s| s.hash == sponsor_hash) else {
        return false;
    };
    (6..=10).any(|selector| {
        let kind = SPONSOR_KIND_OF_SELECTOR[selector - 6];
        let asked = sponsor.kinds.iter().filter(|&&k| k == kind).count();
        let passes = |e: &Event| crate::career::selector_passes(e, selector);
        let done = cat
            .events
            .iter()
            .filter(|e| i32::from(e.stage) == stage && passes(e) && won.contains(&e.hash))
            .count();
        asked > done
            && cat
                .events
                .iter()
                .any(|e| i32::from(e.stage) == stage && passes(e) && !won.contains(&e.hash))
    })
}

/// `0x4A4610`'s answer from the career's blocks: a stage past 1, no
/// sponsor on it, an offer slot reached by the stage's wins, one of them
/// at or under the previous stage's average.
fn canon_offer(cat: &Catalogue, career: &Career, stage: i32, signed: u32) -> bool {
    if stage <= 1 || signed != 0 {
        return false;
    }
    let Some(config) = cat.stage(stage) else {
        return false;
    };
    let block = |s: i32| career.block(s).copied().unwrap_or_default();
    let wins = block(stage).wins.iter().filter(|&&h| h != 0).count() as i32;
    let previous = block(stage - 1);
    let average = if previous.races as i32 > 0 {
        previous.total / previous.races as f32
    } else {
        0.0
    };
    let count = usize::try_from(config.offers).unwrap_or(0).min(5);
    let reached = |i: usize| config.sponsors[i] != 0 && i32::from(config.offer_wins[i]) <= wins;
    let any = (0..count).any(reached);
    let eligible = (0..count)
        .filter(|&i| reached(i))
        .filter(|&i| {
            cat.sponsors
                .iter()
                .find(|s| s.hash == config.sponsors[i])
                .is_some_and(|s| f32::from(s.cutoff) <= average)
        })
        .count();
    any && eligible > 0
}

/// `0x5295F0` / `0x529670`: each definition selected, in the file's
/// order, appended unless retained (`0x514CB0`) or the 256 are full.
fn canon_send(retained: &mut Vec<usize>, data: &MessageData, select: &dyn Fn(&MessageDef) -> bool) {
    for (index, definition) in data.messages.iter().enumerate() {
        if select(definition) && !retained.contains(&index) && retained.len() < 0x100 {
            retained.push(index);
        }
    }
}

/// `0x533B40` (kind 0, the current stage's 35) and `0x533A90` (kind 2, its
/// outruns won): the rows of the current stage (`+4`) whose count is
/// exactly their `+7`, each its `+8` message (`0x501310`, `0x5338C0`).
fn canon_rows(retained: &mut Vec<usize>, data: &MessageData, kind: i8, stage: i32, count: i64) {
    for row in &data.generic {
        if row.kind == kind && i32::from(row.stage) == stage && i64::from(row.threshold) == count {
            if let Some(index) = data
                .messages
                .iter()
                .position(|m| m.hash == row.message_hash)
            {
                if !retained.contains(&index) && retained.len() < 0x100 {
                    retained.push(index);
                }
            }
        }
    }
}

/// The profiles, by name, with their save's text.
fn profiles() -> Vec<(String, String)> {
    let dir = format!("{ROOT}/vita-build/test-saves/profiles");
    let wanted: Option<Vec<String>> = std::env::var("FLOW_PROFILES")
        .ok()
        .map(|list| list.split(',').map(str::to_string).collect());
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let text = std::fs::read_to_string(entry.path().join("career.txt")).ok()?;
                    Some((name, text))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out.extend(pc_profile());
    out.retain(|(name, _)| wanted.as_ref().is_none_or(|w| w.contains(name)));
    out
}

/// The PC save backup's first profile (read only), imported as the profile
/// list does it, as `("PC <name>", its save's text)`; checked against the
/// file's own blocks by [`pc_blocks`].
fn pc_profile() -> Option<(String, String)> {
    use crate::pc_profile;
    use std::io::Read;
    let backup = format!("{ROOT}/NFS Underground 2-savebackup");
    let mut folders: Vec<_> = std::fs::read_dir(backup).ok()?.flatten().collect();
    folders.sort_by_key(|entry| entry.file_name());
    let (name, file) = folders.into_iter().find_map(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let file = entry.path().join(&name);
        let len = std::fs::metadata(&file).ok()?.len();
        let mut head = [0u8; 4];
        std::fs::File::open(&file)
            .ok()?
            .read_exact(&mut head)
            .ok()?;
        pc_profile::looks_like(&head, len).then_some((name, file))
    })?;
    let profile = pc_profile::Profile::read(&std::fs::read(file).ok()?).ok()?;
    let globalb = std::fs::read(format!("{ROOT}/nfsu2/GLOBAL/GLOBALB.BUN")).ok()?;
    let catalogue = Catalogue::parse(&globalb)?;
    let db = crate::car_parts_db::PartsDatabase::parse(&globalb);
    let owners = crate::car_parts_db::OwnerTable::parse(&globalb);
    let shop = crate::car_upgrades::Shop::parse(&globalb);
    let catalog = match (db.as_ref(), owners.as_ref()) {
        (Some(db), Some(owners)) => crate::shop_access::Catalog::new(db, owners, &globalb),
        _ => None,
    };
    let models: Vec<String> = crate::car_suspension::player_car_names(&globalb)
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    let imported = pc_profile::import(
        &profile,
        &pc_profile::Context {
            catalogue: &catalogue,
            models: &models,
            db: db.as_ref(),
            shop: shop.as_ref(),
            owned: catalog.as_ref(),
        },
    );
    Some((format!("PC {name}"), savegame::write(&imported.save)))
}

/// The career the port builds from an imported PC profile against the
/// file's own stage blocks: each array's hashes as sets, the reputation and
/// the stage.
fn pc_blocks(career: &Career) -> Vec<String> {
    use std::io::Read;
    let backup = format!("{ROOT}/NFS Underground 2-savebackup");
    let Some(profile) = std::fs::read_dir(backup).ok().and_then(|dir| {
        let mut folders: Vec<_> = dir.flatten().collect();
        folders.sort_by_key(|entry| entry.file_name());
        folders.into_iter().find_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let file = entry.path().join(&name);
            let len = std::fs::metadata(&file).ok()?.len();
            let mut head = [0u8; 4];
            std::fs::File::open(&file)
                .ok()?
                .read_exact(&mut head)
                .ok()?;
            crate::pc_profile::looks_like(&head, len)
                .then(|| crate::pc_profile::Profile::read(&std::fs::read(&file).ok()?).ok())
                .flatten()
        })
    }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if career.stage != profile.stage {
        out.push(format!(
            "stage {}, the file's {}",
            career.stage, profile.stage
        ));
    }
    let set = |slots: &[u32]| {
        let mut v: Vec<u32> = slots.iter().copied().filter(|&h| h != 0).collect();
        v.sort_unstable();
        v
    };
    for (stage, pc) in profile.blocks.iter().enumerate() {
        let Some(ours) = career.block(stage as i32) else {
            continue;
        };
        for (what, port, file) in [
            ("35", set(&ours.wins), set(&pc.wins)),
            ("four", set(&ours.four), set(&pc.four)),
            ("ten", set(&ours.ten), set(&pc.ten)),
            ("missions", set(&ours.aux), set(&pc.aux)),
        ] {
            if port != file {
                let extra: Vec<String> = port
                    .iter()
                    .filter(|h| !file.contains(h))
                    .map(|h| format!("{h:08X}"))
                    .collect();
                let missing: Vec<String> = file
                    .iter()
                    .filter(|h| !port.contains(h))
                    .map(|h| format!("{h:08X}"))
                    .collect();
                out.push(format!(
                    "stage {stage}'s {what}: extra {extra:?}, missing {missing:?}"
                ));
            }
        }
        if ours.total != pc.reputation {
            out.push(format!(
                "stage {stage}'s reputation {}, the file's {}",
                ours.total, pc.reputation
            ));
        }
    }
    out
}

/// One profile's career played on.
struct Play<'a> {
    name: String,
    cat: &'a Catalogue,
    globalb: &'a [u8],
    save: SaveGame,
    progress: Option<Career>,
    bank: u32,
    findings: Vec<Finding>,
    log: Vec<String>,
    /// The last list's events, by hash, with its stage.
    last: Option<(i32, Vec<u32>)>,
    /// The career's messages as `main.rs` keeps them, and the queue the
    /// executable's selectors keep beside them (definition indices).
    messages: Option<CareerMessages>,
    canon_messages: Vec<usize>,
    /// The races played, losses and rounds included.
    played: usize,
    /// The race records as `main.rs` keeps them, and the executable's
    /// shortest time by key (`None` a score's).
    records: crate::race_records::Records,
    canon_records: Vec<((i16, u8, u8), Option<i32>)>,
    /// The cars and lanes seen open.
    cars_open: Vec<u32>,
    lanes_open: Vec<(u32, usize)>,
    /// The visual shops and photographers (`Looks`).
    looks: Option<&'a Looks<'a>>,
    /// Free roam's progress rows as `main.rs` keeps them, empty at each
    /// launch; the original's DVD rows made, which its save keeps.
    mag_progress: Vec<crate::objective_task::Progress>,
    canon_dvd: Vec<u32>,
    /// A free roam entry due (a race's relaunch).
    relaunched: bool,
    /// The stage-5 magazine opened and left for after the final.
    deferred: Option<crate::career_shoots::Shoot>,
    /// The player's choices; the default's are the first sweep's.
    policy: Policy,
    /// Each block's `+0xE4` as the original counts it: a first win paid
    /// (`0x541420` calls `0x513430` only with `+0xD26` set and `+0xD27`
    /// clear), D-Day's two not.
    canon_races: [u32; crate::career_progress::BLOCKS],
}

/// The visual parts' shops as the sweep's player buys from them (ours:
/// what to fit is the player's), and the photographers' zones.
struct Looks<'a> {
    catalog: crate::shop_access::Catalog<'a>,
    db: &'a crate::car_parts_db::PartsDatabase,
    index: crate::car_rating::PartIndex,
    points: crate::car_rating::Points,
    prices: crate::shop_prices::Prices,
    rows: Vec<(u32, [(usize, crate::career_locks::Lane); 3])>,
    groups: Vec<crate::shop_access::Group>,
    cheats: Vec<crate::cheat_flow::Row>,
    zones: Vec<crate::shops::Zone>,
    shoots: Vec<crate::career_shoots::Shoot>,
    /// The save's names and the cars in `CARS`, as the load's check knows
    /// them; which of the cars' records are SUVs (`+0x88A`).
    names: crate::save_names::Names,
    models: Vec<String>,
    suvs: Vec<bool>,
}

/// `0x500190`: the `0x34A18` row whose stage byte is `stage`, its `+4`
/// (`0x54124A`); 0 with none (`0x54125E`), and outside the eight blocks
/// (`0x541248`).
fn canon_factor(globalb: &[u8], stage: i32) -> i64 {
    let Some((at, size)) = crate::career::career_container(globalb)
        .and_then(|c| crate::career::chunk_in(globalb, c, 0x0003_4A18))
    else {
        return 0;
    };
    if !(0..8).contains(&stage) {
        return 0;
    }
    (0..size / 0x50)
        .map(|i| at + i * 0x50)
        .find(|&row| i32::from(globalb[row] as i8) == stage)
        .map_or(0, |row| {
            i64::from(i16::from_le_bytes([globalb[row + 4], globalb[row + 5]]))
        })
}

impl Play<'_> {
    fn find(&mut self, rule: &'static str, text: String) {
        self.findings.push(Finding {
            profile: self.name.clone(),
            rule,
            text,
        });
    }

    fn stage(&self) -> i32 {
        self.progress.as_ref().map_or(0, |c| c.stage)
    }

    /// The Visual Rating of the car in use (`0x528410`: the career's car,
    /// `0x5234C0` over its fitted parts), as the crib's Car Select rates a
    /// saved car (`car_rating::saved_ride`); 0 with no car.
    fn rating(&self) -> f32 {
        use crate::car_rating as rating;
        let Some(looks) = self.looks else {
            return 0.0;
        };
        let Some(car) = self.save.garage.get(self.save.garage_car.unwrap_or(0)) else {
            return 0.0;
        };
        let model = crate::car_suspension::car_index(self.globalb, &car.model).unwrap_or(0);
        let paint = rating::stock_paint_of(self.globalb, model as usize).unwrap_or(0);
        let ride = rating::saved_ride(&looks.index, &car.parts, &car.custom);
        rating::fitted_rating(&looks.points, paint, &ride, rating::NO_OVERRIDE)
    }

    /// Free roam's entry (`0x60A680` -> `0x5412D0` -> `0x5331C0`): the load,
    /// a race's relaunch (`relaunched`: `main.rs`'s rows start empty) or a
    /// shop. `main.rs`'s rating pass (`objective_progress::feed_rows` on
    /// the career's manager with the save's `arrived` and `won`, each new
    /// threshold's message, `visual_threshold`) against the original's: each
    /// DVD of the career's stage whose threshold the rating reaches and that
    /// has no row yet gets one and trigger 14's message of its threshold
    /// truncated (`0x75BED4`, `0x5299B0`). The DVDs open (`main.rs`'s
    /// `shoot_open`) are those met and not done, each offered at its
    /// photographer.
    fn free_roam(&mut self, why: &str, relaunched: bool) {
        use crate::career_shoots::{rating_opens, DVD_CAMERA, DVD_COVER};
        if relaunched {
            self.mag_progress.clear();
        }
        let (Some(looks), Ok(stage_byte)) = (self.looks, u8::try_from(self.stage())) else {
            return;
        };
        let stage = self.stage();
        let rating = self.rating();
        let Some(messages) = self.messages.as_mut() else {
            return;
        };
        let fed = crate::objective_progress::feed_rows(
            &messages.data.resources,
            stage_byte,
            rating,
            &mut self.mag_progress,
            &self.save.arrived,
            &self.save.won,
            &mut messages.objectives,
        );
        for &threshold in &fed.sms_thresholds {
            messages.visual_threshold(threshold as u32);
        }
        if !fed.sms_thresholds.is_empty() {
            messages.store(&mut self.save);
        }
        let mut canon = Vec::new();
        for row in looks.shoots.iter().filter(|row| {
            matches!(row.kind, DVD_CAMERA | DVD_COVER) && i32::from(row.stage) == stage
        }) {
            if row.threshold <= rating && !self.canon_dvd.contains(&row.hash) {
                self.canon_dvd.push(row.hash);
                let n = row.threshold as i32;
                canon.push(n);
                canon_send(&mut self.canon_messages, &messages.data, &|d| {
                    d.trigger == 14 && d.parameters[0] == n as u32
                });
            }
        }
        if fed.sms_thresholds != canon {
            self.find(
                "dvd messages",
                format!(
                    "{why} at stage {stage}, rating {rating:.2}: thresholds {:?} sent, the original {canon:?}",
                    fed.sms_thresholds
                ),
            );
        }
        if !canon.is_empty() {
            self.log.push(format!(
                "stage {stage}: {why}, rating {rating:.2}: SMS_DVD_COVER {canon:?}"
            ));
        }
        self.compare_messages(why);
        // The DVDs open, each at its photographer; none other offered.
        let open: Vec<u32> = crate::career_shoots::mandatory(&looks.shoots)
            .into_iter()
            .filter(|row| {
                i32::from(row.stage) == stage
                    && !self.save.won.contains(&row.hash)
                    && rating_opens(row, rating)
            })
            .map(|row| row.hash)
            .collect();
        for row in crate::career_shoots::mandatory(&looks.shoots) {
            let canon_open = i32::from(row.stage) == stage
                && row.threshold <= rating
                && !self.save.won.contains(&row.hash);
            let offered = self.offered_at(row, &open);
            if offered != canon_open {
                self.find(
                    "dvd zones",
                    format!(
                        "{why} at stage {stage}, rating {rating:.2}: {} offered {offered}, the original {canon_open}",
                        row.name
                    ),
                );
            }
        }
    }

    /// `main.rs`'s photographer at the shoot's zone (its centre):
    /// `career_shoots::at_zone` with the save's `opened` and the rating's
    /// `open`, no task; whether it offers this shoot.
    fn offered_at(&self, row: &crate::career_shoots::Shoot, open: &[u32]) -> bool {
        let Some(looks) = self.looks else {
            return true;
        };
        let Some(zone) = looks.zones.iter().find(|z| z.name_hash == row.zone_hash) else {
            return false;
        };
        let (won, opened) = (&self.save.won, &self.save.opened);
        crate::career_shoots::at_zone(
            &looks.shoots,
            &|h| won.contains(&h),
            &|h| opened.contains(&h) || open.contains(&h),
            None,
            &looks.zones,
            zone.centre,
        )
        .is_some_and(|found| found.hash == row.hash)
    }

    /// The part the career's shops offer the car in use (`0x52A010` in mode
    /// 6, `shop_access::visual`) that adds the most points for its price
    /// (`shop_prices`, its category's lane), of those the bank pays when
    /// `affordable`: its car slot, hash, price and points added.
    fn best_look(&self, affordable: bool) -> Option<(usize, u32, u32, i32)> {
        use crate::car_rating as rating;
        use crate::shop_access::{CareerShops, VisualPart, MODE_SHOP};
        let looks = self.looks?;
        let car = self.save.garage.get(self.save.garage_car.unwrap_or(0))?;
        let model_index = crate::car_suspension::car_index(self.globalb, &car.model)?;
        let model = looks.catalog.model_of(&car.model)?;
        let paint = rating::stock_paint_of(self.globalb, model_index as usize).unwrap_or(0);
        let ride = rating::saved_ride(&looks.index, &car.parts, &car.custom);
        let sum = rating::fitted_sum(&looks.points, paint, &ride);
        let wide = ride
            .part(rating::WIDE_BODY_SLOT)
            .is_some_and(|part| part.tier & 0xE0 != 0);
        let shops = CareerShops::new(
            MODE_SHOP,
            &looks.rows,
            &looks.groups,
            &looks.cheats,
            &self.cat.shops,
            CareerShops::state(self.stage(), &self.save.won, &self.save.shops_found),
            self.progress.as_ref(),
            true,
            &car.owned_perf,
            &car.owned,
            Some(&looks.catalog),
        );
        let mut best: Option<(usize, u32, u32, i32)> = None;
        for slot in 0..rating::SLOTS {
            if rating::excluded(slot, wide) {
                continue;
            }
            let now = ride.part(slot).map_or(0, |part| {
                rating::contribution(&looks.points, paint, slot, part).points
            });
            for index in looks.catalog.enumeration(model, slot as u32) {
                let Some(part) = looks.db.parts.get(index) else {
                    continue;
                };
                let view = rating::PartView::of(looks.db, part);
                let level = view.level();
                if !(1..=3).contains(&level) {
                    continue;
                }
                let Some(offer) = VisualPart::of(looks.db, index) else {
                    continue;
                };
                if crate::shop_access::visual(&shops, MODE_SHOP, slot as u32, &offer, 0) == 0 {
                    continue;
                }
                let gain = if slot == rating::WIDE_BODY_SLOT {
                    let mut trial = ride.clone();
                    trial.set(slot, Some(view));
                    rating::fitted_sum(&looks.points, paint, &trial) - sum
                } else {
                    rating::contribution(&looks.points, paint, slot, &view).points - now
                };
                if gain <= 0 {
                    continue;
                }
                let price = looks
                    .prices
                    .price(u32::from(rating::category(slot, &view)), level);
                if affordable && price > self.bank {
                    continue;
                }
                let better = best.is_none_or(|(_, _, held, points)| {
                    i64::from(gain) * i64::from(held.max(1))
                        > i64::from(points) * i64::from(price.max(1))
                });
                if better {
                    best = Some((slot, part.hash, price, gain));
                }
            }
        }
        best
    }

    /// The car's rating raised to `target` as a player raises it (ours):
    /// the best part the bank pays for ([`Self::best_look`]) bought and
    /// fitted ([`Self::fit`]); an outrun won when the bank pays for none
    /// that helps, and with none left to win, more races first
    /// (`Policy::short`).
    fn buy_looks(&mut self, target: f32) {
        let start = self.rating();
        // The shops driven to (`0x512FF0`: a door entered at its stage marks
        // it found), as a player looking for parts does.
        let stage = self.stage();
        for shop in &self.cat.shops {
            crate::career::discover(shop, stage, &mut self.save.shops_found);
        }
        let (mut bought, mut spent, mut outruns) = (0, 0u32, 0);
        while self.rating() < target {
            let Some((slot, hash, price, _)) = self.best_look(true) else {
                if self.best_look(false).is_some() {
                    if self.outrun_offered() {
                        self.outrun();
                        outruns += 1;
                        continue;
                    }
                    // The bank short and no outrun left: more races first.
                    self.policy.short = true;
                    break;
                }
                self.find(
                    "rating",
                    format!(
                        "stage {}: the shops raise the rating to {:.2}, not {target}",
                        self.stage(),
                        self.rating()
                    ),
                );
                break;
            };
            self.fit(slot, hash);
            self.bank -= price;
            self.save.bank = Some(self.bank);
            bought += 1;
            spent += price;
        }
        self.log.push(format!(
            "stage {}: the shops, rating {start:.2} to {:.2} for {target}: {bought} parts for {spent}, {outruns} outruns",
            self.stage(),
            self.rating()
        ));
        self.round_trip("the shops");
    }

    /// The list as `main.rs`'s `build_career_view` draws it now.
    /// The events listed (each once), the places listed and the list's
    /// slots as `main.rs` keeps them (by hash, duplicates and all).
    fn listed(&self) -> (Vec<usize>, Vec<usize>, Vec<u32>) {
        let opened: Vec<u32> = self
            .save
            .opened
            .iter()
            .copied()
            .filter(|h| !self.save.won.contains(h))
            .collect();
        let started = self.save.started.unwrap_or(false);
        let (state, _) = career_flow::list_state(
            self.cat,
            &ListInput {
                stage: self.stage(),
                suv: self.in_an_suv(),
                owned_suv: crate::career_garage::suv_owned(&self.save.garage, |model| {
                    self.is_suv(model)
                }),
                won: &self.save.won,
                progress: self.progress.as_ref(),
                dday: None,
                open: &opened,
                found: Some(&self.save.shops_found),
                opening_pending: self.save.opening_pending == Some(true),
                opening_seen: self.save.opening_open.unwrap_or(started),
                sponsors: &self.save.sponsors,
                outruns: &self.save.outruns,
                listed: &self.save.listed,
            },
        );
        let mut rng = Rng::default();
        let lists = crate::career::rebuild(self.cat, &state, &mut |n| rng.draw(n));
        let mut listed = Vec::new();
        for index in lists.listed_events() {
            if !listed.contains(&index) {
                listed.push(index);
            }
        }
        let slots = lists
            .listed_events()
            .map(|i| self.cat.events[i].hash)
            .collect();
        (
            listed,
            lists.places.iter().flatten().copied().collect(),
            slots,
        )
    }

    /// The final race is the one listed at stage 5 (`0x527D30`'s own
    /// return): its `+0x10` done and itself not.
    fn final_alone(&self) -> bool {
        let done = |hash: u32| self.save.won.contains(&hash);
        self.stage() == 5
            && self
                .cat
                .event_by_hash(FINAL_EVENT)
                .is_some_and(|e| done(e.packed) && !done(e.hash))
    }

    /// The special places the original lists now (`0x527D30` -> `0x527970`
    /// with the current stage's block): none at stage 5 while the final
    /// race (`0x4CCE3E1`) is listed alone, its `+0x10` done and itself not
    /// (`0x5007A0`, then the return), nor once stage 5's end race is done
    /// (block 5's config, `+0x78EC`, `+0x28`); else each place of the
    /// stage (`+0x04`) not done whose count,
    /// by its kind (`+0x06`: the 35 wins, the ten, `+0xDC`, the four),
    /// reaches its threshold (`+0x07`). `STAGE_5_VISUAL_5` is not offered
    /// to an SUV.
    fn canon_places(&self) -> Vec<usize> {
        let stage = self.stage();
        let done = |hash: u32| self.save.won.contains(&hash);
        let final_alone = self.final_alone();
        let end5 = self.cat.stage(5).map_or(0, |c| c.end_hash);
        if final_alone || (end5 != 0 && done(end5)) {
            return Vec::new();
        }
        let block = self
            .progress
            .as_ref()
            .and_then(|c| c.block(stage).copied())
            .unwrap_or_default();
        let count = |slots: &[u32]| slots.iter().filter(|&&h| h != 0).count() as i64;
        let dc = usize::try_from(stage)
            .ok()
            .and_then(|at| self.save.outruns.get(at))
            .copied()
            .unwrap_or(0);
        self.cat
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| i32::from(p.stage) == stage && !self.save.won.contains(&p.hash))
            .filter(|(_, p)| p.name != "STAGE_5_VISUAL_5" || !self.in_an_suv())
            .filter(|(_, p)| {
                let value = match p.kind {
                    0 => count(&block.wins),
                    1 => count(&block.ten),
                    2 => i64::from(dc),
                    3 => count(&block.four),
                    _ => return false,
                };
                value >= i64::from(p.threshold)
            })
            .map(|(at, _)| at)
            .collect()
    }

    /// An outrun won in the career's free roam (`main.rs`'s outrun over,
    /// `career_outrun::award`), checked against `0x541320`: the current
    /// stage block's config `+0x02` into the bank, its `+0xDC` one more.
    fn outrun(&mut self) {
        let stage = self.stage();
        let at = usize::try_from(stage).unwrap_or(0);
        let cash = self
            .cat
            .stage(stage)
            .map_or(0, |config| i32::from(config.outrun_cash));
        let won_here = self.save.outruns.get(at).copied().unwrap_or(0);
        let (money, count) =
            crate::career_outrun::award(true, true, self.bank as i32, won_here, cash);
        let before = i64::from(self.bank);
        self.bank = money.max(0) as u32;
        if self.save.outruns.len() <= at {
            self.save.outruns.resize(at + 1, 0);
        }
        self.save.outruns[at] = count;
        self.save.bank = Some(self.bank);
        let canon_cash = self
            .cat
            .stage(stage)
            .map_or(0, |config| i64::from(config.outrun_cash));
        if i64::from(self.bank) - before != canon_cash || count != won_here + 1 {
            self.find(
                "outrun",
                format!(
                    "stage {stage}: paid {} and counted {won_here} to {count}, the original {canon_cash} and one more",
                    i64::from(self.bank) - before
                ),
            );
        }
        // The outrun's messages: `main.rs`'s at its end (`0x541320`'s
        // `0x529BD0`, then `0x533A90`), and the executable's: trigger 4 at
        // its start (`0x607180`), trigger 5 and the kind-2 rows at its end.
        if let Some(messages) = self.messages.as_mut() {
            messages.outrun_start();
            messages.race_result(true);
            messages.generic(
                crate::sms_dispatch::GenericKind::Encounters,
                stage,
                count,
                true,
            );
            let data = &messages.data;
            canon_send(&mut self.canon_messages, data, &|d| d.trigger == 4);
            canon_send(&mut self.canon_messages, data, &|d| d.trigger == 5);
            canon_rows(&mut self.canon_messages, data, 2, stage, i64::from(count));
        }
        self.compare_messages("an outrun");
        self.log
            .push(format!("stage {stage}: outrun won for {cash}, {count} won"));
        self.round_trip("an outrun");
    }

    /// The port's retained messages against the executable's queue.
    fn compare_messages(&mut self, why: &str) {
        let Some(messages) = self.messages.as_ref() else {
            return;
        };
        let port: Vec<usize> = messages
            .messages
            .entries
            .iter()
            .map(|e| e.definition)
            .collect();
        let name = |at: &usize| messages.data.messages[*at].name.clone();
        let extra: Vec<String> = port
            .iter()
            .filter(|d| !self.canon_messages.contains(d))
            .map(name)
            .collect();
        let missing: Vec<String> = self
            .canon_messages
            .iter()
            .filter(|d| !port.contains(d))
            .map(name)
            .collect();
        if !extra.is_empty() || !missing.is_empty() {
            let text = format!(
                "{why} at stage {}: sent {extra:?} the original does not, not {missing:?}",
                self.stage()
            );
            self.find("messages", text);
            // Kept as the original's, so each difference shows once.
            let canon = self.canon_messages.clone();
            if let Some(messages) = self.messages.as_mut() {
                messages
                    .messages
                    .entries
                    .retain(|e| canon.contains(&e.definition));
                for &definition in &canon {
                    if !messages.messages.retained(definition) {
                        messages.messages.append_plain(definition);
                    }
                }
            }
        }
    }

    /// `0x541420`'s messages by the executable's selectors, after the post:
    /// `0x529920` on the blocks, then `0x533B40` on the current stage.
    fn canon_post_messages(&mut self, hash: u32) {
        let (Some(messages), Some(career)) = (self.messages.as_ref(), self.progress.as_ref())
        else {
            return;
        };
        let count = |slots: &[u32]| slots.iter().filter(|&&h| h != 0).count() as u32;
        let block = |stage: u32| career.block(stage as i32).copied().unwrap_or_default();
        canon_send(&mut self.canon_messages, &messages.data, &|d| {
            let p = d.parameters;
            let need = p[0] & 0xFFFF;
            match d.trigger {
                1 => p[0] == hash || p[1] == hash,
                9 => count(&block(p[0] >> 16).four) >= need,
                10 => count(&block(p[0] >> 16).ten) >= need,
                12 => count(&block(p[0] >> 16).wins) >= need,
                _ => false,
            }
        });
        let wins = i64::from(count(&block(career.stage.max(0) as u32).wins));
        canon_rows(
            &mut self.canon_messages,
            &messages.data,
            0,
            career.stage,
            wins,
        );
    }

    /// The special places listed, each taken as `main.rs` takes it: a
    /// magazine's (`0x34A1B` with a resource of kind 1 or 3) its shoot paid
    /// and done (`0x541930`, [`Self::shoot`]), then its task's row
    /// (`0x541960`); a unique part's its Fit (`0x561720` -> `0x5419C0`).
    /// Either way the row's complete byte is 1, so `0x527970` lists it no
    /// more, which the next step's compare holds the port to.
    fn take_places(&mut self, places: &[usize]) {
        let Some(data) = self.messages.as_ref().map(|m| m.data.clone()) else {
            return;
        };
        let factors = crate::car_rating::stage_factors(self.globalb).unwrap_or_default();
        let shoots = crate::career_shoots::rows(self.globalb);
        let mut taken = false;
        for &at in places {
            let place = self.cat.places[at].clone();
            if self.save.won.contains(&place.hash) {
                continue;
            }
            let Some(row) = data.generic.iter().find(|r| r.hash == place.hash) else {
                self.find("places", format!("{}: no generic row", place.name));
                continue;
            };
            let magazine = crate::magazine_task::magazine(&data, row);
            if let Some(hash) = magazine {
                // Its task running or held for later: the place waits.
                if self.save.opened.contains(&hash) {
                    continue;
                }
                match shoots.iter().find(|s| s.hash == hash) {
                    Some(shoot) if !self.save.won.contains(&hash) => {
                        // The task's start opens it (`0x533BE0`: progress
                        // `+4` 2; `main.rs`'s `opened`).
                        self.save.opened.push(hash);
                        if !self.offered_at(shoot, &[]) {
                            self.find(
                                "magazines",
                                format!("{}: opened, its photographer offers none", shoot.name),
                            );
                        }
                        // Stage 5's first magazine left for after the final:
                        // its task lost to the races' relaunch, the place
                        // still listed (`0x527970` reads `+6` 2 as not done).
                        if self.stage() == 5 && self.deferred.is_none() {
                            self.deferred = Some(shoot.clone());
                            self.log.push(format!(
                                "stage 5: {} opened and left for after the final",
                                shoot.name
                            ));
                            self.round_trip("a magazine left");
                            continue;
                        }
                        self.shoot(shoot, &factors);
                        // `main.rs`'s frame: a done magazine leaves `opened`.
                        self.save.opened.retain(|h| !self.save.won.contains(h));
                    }
                    Some(_) => {}
                    None => self.find(
                        "places",
                        format!("{}: magazine {hash:08X} not a shoot", place.name),
                    ),
                }
            }
            self.save.won.push(place.hash);
            taken = true;
            self.log.push(format!(
                "stage {}: place {} taken ({})",
                self.stage(),
                place.name,
                if magazine.is_some() {
                    "magazine"
                } else {
                    "unique part"
                }
            ));
        }
        if taken {
            self.round_trip("a place");
        }
    }

    /// The queue's rows delivered, as free roam's minutes between two
    /// races do (`0x54BD30`, each frame one due row); a row not yet due
    /// stays. The rows as they are then, and the manager's latches the
    /// post reads: `+0x08` (kind 5 said) and `+0xA5` (`0x863661`, the
    /// stage an area line holds).
    fn drain_queue(&mut self) -> ([crate::objective_queue::Row; 8], u8, u8) {
        use crate::objective_queue::{Globals, AREA_DELAY, QUEUE_ROWS};
        let Some(messages) = self.messages.as_mut() else {
            let empty = crate::objective_queue::Row {
                delay: 0,
                kind: 0,
                argument: 0,
            };
            return ([empty; 8], 0, 0);
        };
        let free = Globals {
            owner_present: false,
            ..Globals::default()
        };
        for _ in 0..QUEUE_ROWS {
            let step = messages.objectives.step(AREA_DELAY as u32, &free);
            if step.delivered.is_some_and(|d| d.opening_pending) {
                self.save.opening_pending = Some(true);
            }
        }
        let objectives = &messages.objectives;
        (
            objectives.rows(),
            objectives.raw[0x08],
            objectives.raw[0xA5],
        )
    }

    /// A post's objectives, `main.rs`'s (`career_flow::post_messages`)
    /// against `0x541420` and `0x528500`, which take the queue's free rows
    /// first to last: a win's advance (`0x532C60` -> `0x528320`: kind 12
    /// while `+0xA5` is 0), the event's end (`0x5242C0`: kind 1 for
    /// `0xCA207583`, `0xCA207584` and `0x1BCB7AB0`; won, of a category
    /// other than 0, kind 5 at stage 1 with `+0x08` clear and kind 7 for
    /// its stage's end race but stage 5's), then the win milestones'
    /// resources (`0x533B40` -> `0x5253F0`). A loss the event's end alone.
    fn post_queue(
        &mut self,
        event: &Event,
        post: &Post,
        before: i32,
        (rows, said, area): ([crate::objective_queue::Row; 8], u8, u8),
    ) {
        let after = self.stage();
        let Some(messages) = self.messages.as_mut() else {
            return;
        };
        let done = career_flow::post_messages(
            messages,
            Some(self.cat),
            self.progress.as_ref(),
            post,
            before,
            true,
        );
        let now = messages.objectives.rows();
        let port: Vec<u32> = (0..rows.len())
            .filter(|&i| rows[i].kind == 0 && now[i].kind != 0)
            .map(|i| now[i].kind)
            .collect();
        let won = post.place == 1;
        let mut canon = Vec::new();
        if won && after != before && area == 0 {
            canon.push(12);
        }
        if matches!(event.hash, 0xCA20_7583 | 0xCA20_7584 | 0x1BCB_7AB0) {
            canon.push(1);
        }
        if won && event.category != 0 {
            if said == 0 && event.stage == 1 {
                canon.push(5);
            }
            let end = self
                .cat
                .stage(i32::from(event.stage))
                .map_or(0, |c| c.end_hash);
            if end == event.hash && event.stage != 5 {
                canon.push(7);
            }
        }
        for (_, resource) in &done.milestones {
            if let Some((
                _,
                crate::objective_queue::Scheduled::Accepted {
                    slot: Some(_),
                    delivery_kind,
                    ..
                },
            )) = resource
            {
                canon.push(*delivery_kind);
            }
        }
        // Rows past the eighth are dropped by both.
        canon.truncate(rows.iter().filter(|r| r.kind == 0).count());
        if port != canon {
            self.find(
                "objectives",
                format!(
                    "{} {} at stage {before} to {after}: rows {port:?}, the original {canon:?}",
                    event.name,
                    if won { "won" } else { "lost" }
                ),
            );
        }
        if !port.is_empty() {
            self.log.push(format!(
                "stage {after}: {} {}, objective rows {port:?}",
                event.name,
                if won { "won" } else { "lost" }
            ));
        }
    }

    /// The career after its final (stage 6, `0x528320`'s last step): no
    /// race and no place listed (`0x527D30` with block 6's config 0, the
    /// final done), the outruns always offered (`0x513D30`: past stage 5)
    /// and paying block 6's config `+0x02`, none (`0x541320`), the end's
    /// message kept (`SMS_END_OF_GAME_MESSAGE`, trigger 1 on the final).
    fn after_the_end(&mut self) {
        let (listed, places, _) = self.listed();
        let open: Vec<String> = listed
            .iter()
            .map(|&i| &self.cat.events[i])
            .filter(|e| !self.save.won.contains(&e.hash))
            .map(|e| e.name.clone())
            .collect();
        if !open.is_empty() || !places.is_empty() {
            self.find(
                "the end",
                format!(
                    "stage 6 lists {open:?} and {} places, the original none",
                    places.len()
                ),
            );
        }
        if !crate::career_outrun::ready(6, [false, false], false, 1000, 0, 1.0) {
            self.find("the end", "no outrun offered at stage 6".to_string());
        }
        if self.cat.stage(6).is_some() {
            self.find("the end", "a stage 6 config".to_string());
        }
        self.outrun();
        let end = self.messages.as_ref().and_then(|m| {
            let at = m
                .data
                .messages
                .iter()
                .position(|d| d.name == "SMS_END_OF_GAME_MESSAGE")?;
            Some(m.messages.retained(at))
        });
        if end != Some(true) {
            self.find(
                "the end",
                format!("SMS_END_OF_GAME_MESSAGE retained {end:?}"),
            );
        }
        self.log
            .push("stage 6: nothing listed, an outrun for 0".to_string());
        // The magazine opened at stage 5, shot now (`0x501150` reads no
        // stage): `+0x26` alone (block 6 has no config, `0x54125E`), its
        // hash in block 6's words, the career at 6.
        if let Some(row) = self.deferred.take() {
            let free = self.free_roam_photographers();
            if !self.offered_at(&row, &free) {
                self.find(
                    "the end",
                    format!("{} opened at stage 5, not offered at 6", row.name),
                );
            }
            let factors = crate::car_rating::stage_factors(self.globalb).unwrap_or_default();
            let bank = self.bank;
            self.shoot(&row, &factors);
            self.save.opened.retain(|h| !self.save.won.contains(h));
            let block6 = self
                .progress
                .as_ref()
                .and_then(|c| c.block(6).copied())
                .unwrap_or_default();
            if i64::from(self.bank) - i64::from(bank) != i64::from(row.base_cash)
                || self.stage() != 6
                || !block6.aux.contains(&row.hash)
            {
                self.find(
                    "the end",
                    format!(
                        "{} at 6: paid {}, stage {}, block 6 {:08X?}; the original {}, 6, its hash",
                        row.name,
                        i64::from(self.bank) - i64::from(bank),
                        self.stage(),
                        block6.aux,
                        row.base_cash
                    ),
                );
            }
            self.round_trip("a magazine after the final");
        }
    }

    /// The DVDs the rating opens now (`main.rs`'s `shoot_open`), for the
    /// photographers' check.
    fn free_roam_photographers(&self) -> Vec<u32> {
        let stage = self.stage();
        let rating = self.rating();
        self.looks.map_or(Vec::new(), |looks| {
            crate::career_shoots::mandatory(&looks.shoots)
                .into_iter()
                .filter(|row| {
                    i32::from(row.stage) == stage
                        && !self.save.won.contains(&row.hash)
                        && crate::career_shoots::rating_opens(row, rating)
                })
                .map(|row| row.hash)
                .collect()
        })
    }

    /// A race's close: the player's run registered as `main.rs`'s
    /// `record_race` does (`race_records::Run::player`), a time made up of
    /// the races played, against `0x502DF0`'s rule.
    fn record(&mut self, event: &Event, round: usize) {
        let Some(slot) = event.tracks.get(round) else {
            return;
        };
        let tracks = crate::race_records::tracks(self.globalb);
        let flags = crate::race_records::find(&tracks, slot.track).map(|t| t.flags);
        let laps = slot.laps.max(1) as u8;
        let finish = 4000 * (90 + (self.played as i64 * 37) % 200);
        let tally = crate::race_stats::Tally {
            laps: (0..laps).map(|_| finish / i64::from(laps)).collect(),
            ..Default::default()
        };
        let score = flags.and_then(crate::race_records::kind) == Some(crate::race_records::SCORE);
        let run = crate::race_records::Run::player(
            flags,
            slot.track,
            slot.backward(),
            laps,
            &tally,
            finish,
            score.then_some(1000.0),
        );
        self.records.register(&run);
        // `0x502DF0`: a time's entry keeps the shortest valid one.
        let key = (slot.track, laps, u8::from(slot.backward()));
        let time = (!score && run.time != 0 && run.time != i32::MAX).then_some(run.time);
        match self.canon_records.iter_mut().find(|(k, _)| *k == key) {
            Some((_, kept)) => {
                if let (Some(old), Some(new)) = (*kept, time) {
                    *kept = Some(old.min(new));
                }
            }
            None if score || time.is_some() => self.canon_records.push((key, time)),
            None => {}
        }
        let entries = self.records.entries();
        let wrong = self.canon_records.iter().find_map(|(key, canon)| {
            let entry = entries
                .iter()
                .find(|e| (e.track, e.laps, e.backward) == *key);
            let ok = match (entry, canon) {
                (Some(entry), Some(time)) => entry.value == *time,
                (Some(_), None) => true,
                (None, _) => false,
            };
            (!ok).then(|| {
                format!(
                    "{}: track {} laps {} way {} holds {:?}, the original {canon:?}",
                    event.name,
                    key.0,
                    key.1,
                    key.2,
                    entry.map(|e| e.value)
                )
            })
        });
        if let Some(text) = wrong {
            self.find("records", text);
        }
        let text = self.records.format(&|_| None);
        let (back, refused) = crate::race_records::Records::parse(&text);
        if !refused.is_empty() || back.entries() != self.records.entries() {
            self.find(
                "records",
                format!("{}: the table read back differs", event.name),
            );
        }
    }

    /// The cars and the price lanes open now, `main.rs`'s tests
    /// (`career_dday::car_unlocked` on the races won, `career_locks::
    /// lane_open` on the career's blocks) against `0x513C50` and `0x515360`
    /// read here.
    fn unlocks(&mut self, why: &str) {
        let won = &self.save.won;
        let selector = crate::career_dday::REGION_SELECTOR;
        let unlocks = crate::career_dday::unlocks(self.globalb);
        let mut findings = Vec::new();
        for row in &unlocks {
            let port =
                crate::career_dday::car_unlocked(&unlocks, row.car, selector, self.cat, &|h| {
                    won.contains(&h)
                });
            let by = row.by[selector];
            let canon = self.cat.event_by_hash(by).is_none() || won.contains(&by);
            if port != canon {
                findings.push(format!(
                    "car {:08X}: open {port}, the original {canon}",
                    row.car
                ));
            }
            if port && !self.cars_open.contains(&row.car) {
                self.cars_open.push(row.car);
            } else if !port && self.cars_open.contains(&row.car) {
                findings.push(format!("car {:08X} closed again", row.car));
            }
        }
        let count = |slots: &[u32]| slots.iter().filter(|&&h| h != 0).count() as u32;
        for (item, lanes) in crate::career_locks::price_rows(self.globalb) {
            for (tier, (_, lane)) in lanes.iter().enumerate() {
                if !(2..=4).contains(&lane.code) {
                    continue;
                }
                let stage = i32::from((lane.parameter >> 16) as u16 as i16);
                let block = self
                    .progress
                    .as_ref()
                    .and_then(|c| c.block(stage))
                    .copied()
                    .unwrap_or_default();
                let counts = block.progress();
                let port = crate::career_locks::lane_open(
                    lane,
                    [counts.wins, counts.ten, counts.four],
                    false,
                );
                let have = match lane.code {
                    2 => count(&block.wins),
                    3 => count(&block.ten),
                    _ => count(&block.four),
                };
                let canon = have >= lane.parameter & 0xFFFF;
                if port != canon {
                    findings.push(format!(
                        "item {item:X} tier {}: open {port}, the original {canon}",
                        tier + 1
                    ));
                }
                let key = (item, tier);
                if port && !self.lanes_open.contains(&key) {
                    self.lanes_open.push(key);
                } else if !port && self.lanes_open.contains(&key) {
                    findings.push(format!("item {item:X} tier {} closed again", tier + 1));
                }
            }
        }
        if self.stage() >= 6 && !self.policy.late {
            let shut_cars = unlocks
                .iter()
                .filter(|r| !self.cars_open.contains(&r.car))
                .count();
            let shut_lanes = crate::career_locks::price_rows(self.globalb)
                .iter()
                .flat_map(|(item, lanes)| {
                    lanes
                        .iter()
                        .enumerate()
                        .filter(|(_, (_, l))| (2..=4).contains(&l.code))
                        .map(move |(tier, _)| (*item, tier))
                })
                .filter(|key| !self.lanes_open.contains(key))
                .count();
            if shut_cars + shut_lanes > 0 {
                findings.push(format!(
                    "at stage 6, {shut_cars} cars and {shut_lanes} lanes never opened"
                ));
            }
        }
        for text in findings {
            self.find("unlocks", format!("{why}: {text}"));
        }
    }

    /// The engage (`main.rs`'s `count_engage`, `0x541160`): one more.
    /// The movie a round's start plays, as `main.rs`'s boot asks it
    /// (`movie_queue::round_intro` with the round), against `0x499B50`'s:
    /// the event's intro (`+0x02`) at the engage's start alone, the queue's
    /// one maker (`0x53D630`) having no other caller, so Next Race's rounds
    /// (`0x4BEC90`) none.
    fn check_intro(&mut self, event: &Event, round: usize) {
        let port = crate::movie_queue::round_intro(&event.intro_movie, true, round)
            .map(|queue| queue.slots[0].clone());
        let canon =
            (round == 0 && !event.intro_movie.is_empty()).then(|| event.intro_movie.clone());
        if port != canon {
            self.find(
                "movies",
                format!(
                    "{} round {}: intro {port:?}, the original {canon:?}",
                    event.name,
                    round + 1
                ),
            );
        }
        if let Some(name) = canon {
            self.log.push(format!("{}: intro {name}", event.name));
        }
    }

    /// The movie Return to Explore plays after the post, as `main.rs` asks
    /// it (`career_race::plays_outro`, then `movie_queue::post_outro` on the
    /// stage the next boot reads, `career_flow::boot_stage`), against
    /// `0x54C9D0` -> `0x513A50`: none after a race started from the crib's
    /// World Map (`+0xD27`, `from_map`), whether it was won before or not;
    /// the event's outro (`+0x04`) once it is done (`0x500B80`); Scene07
    /// when the post left the career (`+0x7AF8`) at 2, off the event's
    /// authored stage (`+0x37`); the final race's Scene15 done, Scene16 not;
    /// else none.
    fn check_outro(&mut self, event: &Event, won: bool, from_map: bool) {
        let port = crate::career_race::plays_outro(from_map)
            .then(|| {
                crate::movie_queue::post_outro(
                    &event.outro_movie,
                    event.hash,
                    won,
                    false,
                    i32::from(event.stage),
                    career_flow::boot_stage(self.cat, &self.save),
                )
            })
            .flatten()
            .map(|queue| queue.slots[0].to_ascii_uppercase());
        let done = self.save.won.contains(&event.hash);
        let after = self.stage();
        let canon = if from_map {
            None
        } else if !event.outro_movie.is_empty() && done {
            Some(event.outro_movie.to_ascii_uppercase())
        } else if i32::from(event.stage) != after && after == 2 {
            Some("SCENE07".to_string())
        } else if event.hash == FINAL_EVENT {
            Some(if done { "SCENE15" } else { "SCENE16" }.to_string())
        } else {
            None
        };
        if port != canon {
            self.find(
                "movies",
                format!(
                    "{} {}: outro {port:?}, the original {canon:?}",
                    event.name,
                    if won { "won" } else { "lost" }
                ),
            );
        }
        if let Some(name) = canon {
            self.log.push(format!("{}: outro {name}", event.name));
        }
    }

    fn engage(&mut self, event: &Event) {
        let events: Vec<(u32, u8, u8)> = self
            .cat
            .events
            .iter()
            .map(|e| (e.hash, e.category, e.race_type))
            .collect();
        let wins =
            crate::status_screen::wins(&events, &|h| self.save.won.contains(&h)).max(0) as u32;
        let before = self.save.races_entered(wins);
        self.save.count_engage(wins);
        let after = self.save.races_entered.unwrap_or(0);
        if after != before + 1 {
            self.find(
                "races entered",
                format!("{}: {before} to {after}", event.name),
            );
        }
        self.played += 1;
        // The race's end relaunches the runtime into free roam (`main.rs`'s
        // rows made again, `0x60A680`'s pass).
        self.relaunched = true;
    }

    /// A race lost, second (`0x528500`'s post): nothing but Races Entered
    /// changes.
    fn lose(&mut self, event: &Event) {
        let before = self.save.clone();
        let stage = self.stage();
        let bank = self.bank;
        let messages = self.canon_messages.len();
        self.engage(event);
        let mut expected = before.clone();
        expected.races_entered = self.save.races_entered;
        self.check_intro(event, 0);
        self.record(event, 0);
        // The results: no registration (`main.rs` registers a first place
        // alone), the reward a second place's.
        let reward = crate::career_race::Race::of_round(self.cat, self.globalb, event.index, 0)
            .map_or(0, |race| race.reward(2));
        let post = Post {
            hash: event.hash,
            name: event.name.clone(),
            place: 2,
            reward: i64::from(reward.max(0)),
            won_now: false,
            won_before: false,
            reputation: None,
            quick: false,
        };
        let queue = self.drain_queue();
        let mut bank_now = self.bank;
        let posted = career_flow::post(
            &mut self.save,
            &mut self.progress,
            Some(self.cat),
            &post,
            &mut bank_now,
        );
        self.bank = bank_now;
        self.post_queue(event, &post, posted.before, queue);
        expected.bank = Some(self.bank);
        if posted.career.is_some() || self.stage() != stage || self.bank != bank {
            self.find(
                "a loss",
                format!(
                    "{}: stage {stage} to {}, bank {bank} to {}",
                    event.name,
                    self.stage(),
                    self.bank
                ),
            );
        }
        if self.save != expected || before.bank.is_some_and(|b| b != self.bank) {
            self.find(
                "a loss",
                format!("{}: the save changed past Races Entered", event.name),
            );
        }
        if self.canon_messages.len() != messages {
            self.find("a loss", format!("{}: a message", event.name));
        }
        self.compare_messages(&format!("{} lost", event.name));
        self.check_outro(event, false, false);
        // The final lost (`0x513A50`: Scene16): listed alone again, no
        // place (`0x527D30` at stage 5 with S5_URL_9 done).
        if event.hash == FINAL_EVENT {
            let (listed, places, _) = self.listed();
            let open: Vec<u32> = listed
                .iter()
                .map(|&i| self.cat.events[i].hash)
                .filter(|h| !self.save.won.contains(h))
                .collect();
            if open != [FINAL_EVENT] || !places.is_empty() {
                self.find(
                    "the final",
                    format!(
                        "lost: {} open and {} places listed, the original the final alone",
                        open.len(),
                        places.len()
                    ),
                );
            }
        }
        self.log.push(format!(
            "stage {stage}: lost {} (cat {})",
            event.name, event.category
        ));
        self.round_trip("a loss");
    }

    /// A U.R.L. event's rounds before its last (`career_tournament`, as
    /// `main.rs`'s results and Next Race run them): the player second in
    /// round one, first after; nothing posted until the last. The last
    /// round's places are recorded and checked by the caller.
    fn rounds(&mut self, event: &Event) {
        let rounds = event.tracks.len();
        let racers = event.opponents.len().max(1);
        let places = |round: usize| -> Vec<u8> {
            (0..=racers)
                .map(|racer| match (round, racer) {
                    (0, 0) => 2,
                    (0, 1) => 1,
                    (_, 0) => 1,
                    (_, 1) => 2,
                    (_, r) => (r + 1) as u8,
                })
                .collect()
        };
        for round in 0..rounds {
            self.check_intro(event, round);
            let before = self.save.clone();
            let t = crate::career_tournament::round_over(
                &mut self.save.tournament,
                event.hash,
                rounds,
                round,
                0,
                places(round),
            )
            .clone();
            self.record(event, round);
            // `0x513EB0` with `0x7F7B88`'s points, `0x528710`'s winner.
            const POINTS: [u32; 8] = [0, 8, 6, 4, 3, 2, 1, 0];
            let canon: Vec<u32> = (0..=racers)
                .map(|racer| {
                    (0..=round)
                        .map(|r| {
                            POINTS
                                .get(usize::from(places(r)[racer]))
                                .copied()
                                .unwrap_or(0)
                        })
                        .sum()
                })
                .collect();
            let most = canon.iter().copied().max().unwrap_or(0);
            let canon_won = round + 1 == rounds && canon[0] == most;
            if t.points() != canon || t.complete() != (round + 1 == rounds) || t.won() != canon_won
            {
                self.find(
                    "rounds",
                    format!(
                        "{} round {} of {rounds}: points {:?} complete {} won {}, the original {canon:?} won {canon_won}",
                        event.name,
                        round + 1,
                        t.points(),
                        t.complete(),
                        t.won()
                    ),
                );
            }
            if round + 1 < rounds {
                // Next Race (`0x541580`): the round on, nothing posted.
                let exit = crate::career_post::exit(crate::race_results::Choice::NextRace, true);
                if exit != crate::career_post::Exit::Forfeit {
                    self.find("rounds", format!("{}: Next Race {exit:?}", event.name));
                }
                if let Some(t) = self.save.tournament.as_mut() {
                    t.advance();
                }
                let mut expected = before;
                expected.tournament = self.save.tournament.clone();
                if self.save != expected {
                    self.find(
                        "rounds",
                        format!("{}: a round changed the save", event.name),
                    );
                }
                self.played += 1;
            }
        }
        self.log.push(format!(
            "{}: {rounds} rounds, points {:?}",
            event.name,
            self.save.tournament.as_ref().map(|t| t.points())
        ));
    }

    /// A new game's first night played forward: started (the movie,
    /// `0x495A30`), A at its shop, the lot's first stock car, B at its shop,
    /// each through `career_flow::dday_done` as `main.rs` delivers them.
    fn dday(&mut self) {
        use crate::career_dday::{self, DDay};
        use crate::career_tutorial::{Action, Tutorial};
        // The first night's tutorial (`0x861E7C`) against `0x5404A0`'s head,
        // the front end's every way into the world: with `0x86347C` set the
        // state is 9, else a state 0 asks CareerNis1 (`0x4305D0`). The
        // opening's own entry runs with the flag clear and sets it after
        // (`0x54AF80` mode 6).
        let canon_entry = |flag: bool, state: u32| -> (u32, bool) {
            if flag {
                (9, false)
            } else {
                (state, state == 0)
            }
        };
        let mut tutorial = Tutorial::default();
        let mut flag = self.save.started == Some(true);
        let entry = |tutorial: &mut Tutorial, flag: bool, play: &mut Play, why: &str| {
            let want = canon_entry(flag, tutorial.state);
            let scene = crate::career_nis::wanted(!flag, tutorial.state);
            tutorial.world_entry(flag);
            if (tutorial.state, scene) != want {
                play.find(
                    "tutorial",
                    format!(
                        "{why}: state {} scene {scene}, the original {want:?}",
                        tutorial.state
                    ),
                );
            }
        };
        entry(&mut tutorial, flag, self, "the opening's entry");
        flag = true;
        // CareerNis1's end starts it (`0x513BF0`); driven straight to the lot,
        // the instruction never opened: held at state 5 (both flags wanted).
        let mut asked = Vec::new();
        if tutorial.start() {
            for tick in (0..40_000u32).step_by(100) {
                asked.extend(tutorial.step(tick, true));
            }
        }
        if tutorial.state != 5 || !asked.contains(&Action::Flow) {
            self.find(
                "tutorial",
                format!(
                    "unread instruction: state {} asked {asked:?}",
                    tutorial.state
                ),
            );
        }
        self.save.started = Some(true);
        if self.policy.opening {
            self.opening();
        }
        let won = self.save.won.clone();
        let mut day = DDay::restore(true, &|h| won.contains(&h));
        for _ in 0..2 {
            let Some(event) = self.cat.event_by_hash(day.active).cloned() else {
                self.find("D-Day", format!("no active event ({:08X})", day.active));
                return;
            };
            let Some(shop) = career_dday::delivery_shop(self.cat, &event).cloned() else {
                self.find("D-Day", format!("{}: no shop delivers it", event.name));
                return;
            };
            let delivery = day.deliver(Some(&event), &shop);
            let Some(done) = delivery.completed else {
                self.find(
                    "D-Day",
                    format!("{} at {}: nothing done", event.name, shop.name),
                );
                return;
            };
            let bank = self.bank;
            let reputation = self.save.reputation.clone();
            let (before, after) = career_flow::dday_done(
                &mut self.save,
                &mut self.progress,
                self.messages.as_mut(),
                self.cat,
                done,
            );
            self.canon_post_messages(done);
            self.compare_messages(&event.name);
            // `0x541420` pays D-Day nothing (`+0x30` 0) and counts it in no
            // block (`0x513390`, `0x513430`); the gate on its stage.
            let in_arrays = self.progress.as_ref().is_some_and(|c| {
                c.blocks.iter().any(|b| {
                    b.wins.contains(&done) || b.four.contains(&done) || b.ten.contains(&done)
                })
            });
            let ready = canon_required(self.cat, before)
                .iter()
                .all(|h| self.save.won.contains(h));
            let expected = if ready { before + 1 } else { before };
            if self.bank != bank
                || self.save.reputation != reputation
                || in_arrays
                || after != expected
            {
                self.find(
                    "D-Day",
                    format!(
                        "{}: bank {bank} to {}, in an array {in_arrays}, stage {before} to {after}, the original {expected}",
                        event.name, self.bank
                    ),
                );
            }
            // The first car (`0x4F9930`'s lot, `0x541540`): the lot's first
            // stock car, no price.
            if done == career_dday::EVENT_A && self.save.garage.is_empty() {
                let suv = crate::ai_opponent_car::roster_suv(self.globalb).unwrap_or_default();
                let stock: Vec<career_dday::StockCar> =
                    crate::car_suspension::player_car_names(self.globalb)
                        .into_iter()
                        .filter(|(model, _)| !suv.get(*model as usize).copied().unwrap_or(false))
                        .map(|(model, name)| career_dday::StockCar {
                            model,
                            hash: crate::career::bstring_hash(&name),
                            name,
                        })
                        .collect();
                let won = self.save.won.clone();
                let unlocks = career_dday::unlocks(self.globalb);
                let lot = career_dday::lot_cars(
                    &stock,
                    &unlocks,
                    career_dday::REGION_SELECTOR,
                    self.cat,
                    &|h| won.contains(&h),
                );
                // Any of them, where the player buys cars about.
                let car = if self.policy.cars && !lot.is_empty() {
                    lot.get(self.policy.draw(lot.len()))
                } else {
                    lot.first()
                };
                match car {
                    Some(car) => {
                        self.save.garage.push(savegame::CarSave::stock(&car.name));
                        self.save.garage_car = Some(0);
                        self.log.push(format!("D-Day: the first car {}", car.name));
                    }
                    None => self.find("D-Day", "the first lot is empty".to_string()),
                }
            }
            for hash in [shop.hash] {
                if !self.save.shops_found.contains(&hash) {
                    self.save.shops_found.push(hash);
                }
            }
            self.log.push(format!(
                "stage {before}{}: {} delivered at {}",
                if after != before {
                    format!(" to {after}")
                } else {
                    String::new()
                },
                event.name,
                shop.name
            ));
            self.unlocks(&event.name);
            self.round_trip(&event.name);
            // The shop left for the world (the lot's `0x4ED9E0`, the crib's
            // `0x4AF3A0`, through `0x5404A0`): the tutorial ends there, and
            // asks nothing more of the GPS or Rachel.
            entry(&mut tutorial, flag, self, &shop.name);
            let after: Vec<Action> = (0..40_000u32)
                .step_by(100)
                .flat_map(|tick| {
                    tutorial.message_read(true);
                    tutorial.mailbox_opened();
                    tutorial.step(100_000 + tick, true)
                })
                .collect();
            if !after.is_empty() {
                self.find("tutorial", format!("past {}: asked {after:?}", shop.name));
            }
        }
        self.log.push(format!(
            "tutorial: state {} after the first night",
            tutorial.state
        ));
    }

    /// The save written and read back (`write_game`, a career's load).
    fn round_trip(&mut self, why: &str) {
        let text = savegame::write(&self.save);
        let (back, problems) = savegame::parse_checked(&text);
        // The next boot's world setup (`0x578060`) on the stage it reads.
        let boot = career_flow::boot_stage(self.cat, &back);
        let stage = self.stage();
        let own = !back.garage.is_empty();
        let names = crate::race_barriers::setup_names(
            crate::race_barriers::FREE_ROAM_TRACK,
            false,
            boot,
            crate::career_garage::has_own_car(true, &back.garage),
            1,
            0,
        );
        let free = match (stage, own) {
            (0, false) => "FREE_ROAM_STAGE0A",
            (0, true) => "FREE_ROAM_STAGE0",
            _ => "FREE_ROAM",
        };
        let canon = vec![
            "BARRIERS_4000".to_string(),
            "PLAYER_BARRIERS_4000".to_string(),
            free.to_string(),
            format!("BARRIERS_CAREER{stage}"),
        ];
        if boot != stage || names != canon {
            self.find(
                "barriers",
                format!("{why}: the boot's stage {boot} names {names:?}, the original {canon:?}"),
            );
        }
        if !problems.is_empty() {
            let lines: Vec<String> = problems.iter().map(|p| p.describe()).collect();
            self.find("save", format!("{why}: the text read back with {lines:?}"));
        }
        if back != self.save {
            self.find("save", format!("{why}: the text read back differs"));
        }
    }

    /// The stage's mandatory shoots and covers done, as the photo shoot's
    /// Complete records one (`0x533680`: the save's `won`).
    ///
    /// The car's rating first raised to the stage's highest DVD at the
    /// shops ([`Self::buy_looks`]) when it is short, and the shops' exit a
    /// free roam entry; each DVD then shot only when the rating opens it
    /// (`0x5331C0`'s state 2) and its photographer offers it.
    fn shoots(&mut self, stage: i32) -> bool {
        use crate::career_shoots::rating_opens;
        self.dvd_arrivals(stage);
        let factors = crate::car_rating::stage_factors(self.globalb).unwrap_or_default();
        let rows = crate::career_shoots::rows(self.globalb);
        let due: Vec<crate::career_shoots::Shoot> = crate::career_shoots::mandatory(&rows)
            .into_iter()
            .filter(|row| i32::from(row.stage) == stage && !self.save.won.contains(&row.hash))
            .cloned()
            .collect();
        if due.is_empty() {
            return false;
        }
        let target = due.iter().map(|row| row.threshold).fold(0.0f32, f32::max);
        if self.policy.ratings && self.policy.rated != stage {
            self.policy.rated = stage;
            self.every_car_reaches(stage, target);
        }
        if self.looks.is_some() && self.rating() < target {
            self.buy_looks(target);
            self.free_roam("the shops' exit", false);
        }
        let rating = self.rating();
        let open: Vec<u32> = due
            .iter()
            .filter(|row| self.looks.is_none() || rating_opens(row, rating))
            .map(|row| row.hash)
            .collect();
        let mut any = false;
        for row in &due {
            if !open.contains(&row.hash) {
                if self.policy.short {
                    continue;
                }
                self.find(
                    "shoots",
                    format!("stage {stage}: {} shut at rating {rating:.2}", row.name),
                );
                continue;
            }
            if self.looks.is_some() && !self.offered_at(row, &open) {
                self.find(
                    "dvd zones",
                    format!(
                        "stage {stage}: {} open, its photographer offers none",
                        row.name
                    ),
                );
            }
            any = true;
            self.shoot(row, &factors);
        }
        if any {
            self.round_trip("a shoot");
        }
        any
    }

    /// A shoot taken at the car's rating, as `main.rs`'s Continue
    /// does (`0x498E70`): a cover paid, gated and done at once (`0x541930`,
    /// `0x533680`), a camera paid on the screen's entry and done at its
    /// Complete. Against `0x541210`: the bank `+=` the rating times the
    /// current stage block's config `+4` (`0x34A18`) plus `0x79BFC0`'s
    /// 0.005f, truncated (`0x75BED4`), plus the row's `+0x26`; the row in the
    /// current block's six words (`0x541090`, the first 0 or its own), the
    /// gate run.
    fn shoot(&mut self, row: &crate::career_shoots::Shoot, factors: &[i16]) {
        use crate::career::Entry;
        // The car's rating (`0x528410`); without the shops' tables, the
        // row's threshold.
        let rating = if self.looks.is_some() {
            self.rating()
        } else {
            row.threshold
        };
        let Some(career) = self.progress.as_mut() else {
            return;
        };
        let before = career.stage;
        let six_of = |career: &Career| {
            usize::try_from(before)
                .ok()
                .and_then(|at| career.blocks.get(at))
                .map(|block| block.aux.to_vec())
                .unwrap_or_default()
        };
        let six_before = six_of(career);
        let mut entries: Vec<Entry> = self
            .save
            .won
            .iter()
            .map(|&hash| Entry {
                hash,
                kind: 0,
                state: 1,
            })
            .collect();
        entries.push(Entry {
            hash: row.hash,
            kind: 0,
            state: 2,
        });
        let factor = crate::career_shoots::stage_factor(factors, before);
        let paid = if crate::career_shoots::immediate(row.kind) {
            crate::career_shoots::cover(
                career,
                self.cat,
                &mut entries,
                row,
                rating,
                factor,
                self.bank,
            )
        } else {
            crate::career_shoots::reward(career, self.cat, &entries, row, rating, factor, self.bank)
        };
        let after = career.stage;
        let six = six_of(career);
        // `0x541090`: the first word holding 0 or the row's hash takes it;
        // six full take nothing (the gate reads the entries, `0x513490`).
        let mut canon_six = six_before.clone();
        if let Some(word) = canon_six.iter_mut().find(|w| **w == 0 || **w == row.hash) {
            *word = row.hash;
        }
        // The camera's Complete (`main.rs`'s `Effect::Complete`).
        if !self.save.won.contains(&row.hash) {
            self.save.won.push(row.hash);
        }
        let canon_factor = canon_factor(self.globalb, before);
        let canon_bonus = (f64::from(rating) * canon_factor as f64 + f64::from(0.005f32)) as i64;
        let canon = i64::from(self.bank) + canon_bonus + i64::from(row.base_cash);
        self.bank = paid.reward.bank;
        self.save.bank = Some(self.bank);
        if after != before {
            if let Some(messages) = self.messages.as_mut() {
                messages.objectives.stage_advanced(after);
            }
        }
        // No config, no gate (`0x532C74` reads it: the original's fault;
        // ours, the stage kept).
        if self.cat.stage(before).is_none() && after != before {
            self.find(
                "shoots",
                format!("stage {before}: {} moved the stage to {after}", row.name),
            );
        }
        if i64::from(self.bank) != canon || six != canon_six {
            self.find(
                "shoots",
                format!(
                    "stage {before}: {} paid to {}, the original {canon}; the six words {six:08X?}, the original {canon_six:08X?}",
                    row.name, self.bank,
                ),
            );
        }
        self.log.push(format!(
            "stage {before}: shoot {} (type {}) at {rating} paid {canon_bonus} + {}{}",
            row.name,
            row.kind,
            row.base_cash,
            if after != before {
                format!(", stage to {after}")
            } else {
                String::new()
            }
        ));
    }

    /// The stage's DVDs not done, as `main.rs` meets them: the rating's pass
    /// at each threshold makes the row (`0x5331C0`), the first arrival opens
    /// the dialog by itself and is kept in the save (`0x5011C0`, `arrived`),
    /// a second does not, and a relaunch's rows read through the file open
    /// nothing again. The pass's own manager is a scratch one, so the
    /// career's queue is as before.
    fn dvd_arrivals(&mut self, stage: i32) {
        use crate::objective_task::resource_arrive;
        let Some(resources) = self.messages.as_ref().map(|m| m.data.resources.clone()) else {
            return;
        };
        let Ok(stage_byte) = u8::try_from(stage) else {
            return;
        };
        let dvds: Vec<_> = resources
            .iter()
            .filter(|r| {
                matches!(r.kind, 2 | 4)
                    && r.stage == stage_byte
                    && !self.save.won.contains(&r.event_hash)
                    && self
                        .cat
                        .objectives
                        .iter()
                        .any(|o| o.hash == r.event_hash && o.mandatory != 0)
            })
            .cloned()
            .collect();
        let mut rows = Vec::new();
        let mut manager = crate::objective_queue::Manager::default();
        let mut context = crate::objective_task::ResourceContext::default();
        for dvd in &dvds {
            crate::objective_progress::feed_rows(
                &resources,
                stage_byte,
                dvd.threshold,
                &mut rows,
                &self.save.arrived,
                &self.save.won,
                &mut manager,
            );
            let first = resource_arrive(&mut context, dvd, &mut rows, false);
            if first {
                self.save.arrived.push(dvd.event_hash);
            }
            let second = resource_arrive(&mut context, dvd, &mut rows, false);
            let opened_before = self.save.arrived.contains(&dvd.event_hash) && !first;
            if !(first || opened_before) || second {
                self.find(
                    "dvd arrival",
                    format!("stage {stage}: {} first {first} second {second}", dvd.name),
                );
            }
        }
        if dvds.is_empty() {
            return;
        }
        // The relaunch: the rows made again from the file's `arrived`.
        let (back, _) = savegame::parse_checked(&savegame::write(&self.save));
        let mut fresh = Vec::new();
        let top = dvds.iter().map(|r| r.threshold).fold(0.0f32, f32::max);
        crate::objective_progress::feed_rows(
            &resources,
            stage_byte,
            top,
            &mut fresh,
            &back.arrived,
            &back.won,
            &mut crate::objective_queue::Manager::default(),
        );
        for dvd in &dvds {
            if resource_arrive(&mut context, dvd, &mut fresh, false) {
                self.find(
                    "dvd arrival",
                    format!("stage {stage}: {} opened again after a relaunch", dvd.name),
                );
            }
        }
        self.log.push(format!(
            "stage {stage}: {} DVD arrivals, each once",
            dvds.len()
        ));
    }

    /// One race won, engage to post; `false` when nothing is left to win.
    fn step(&mut self) -> bool {
        if std::mem::take(&mut self.relaunched) {
            if self.policy.relaunch {
                self.reboot("a relaunch");
            }
            self.free_roam("free roam's entry", true);
            if self.policy.cars {
                self.visit_the_lot();
            }
        }
        let stage = self.stage();
        // An outrun won while a unique part's place of the stage waits on
        // more (`0x34A1B` kind 2), one a step.
        let waiting = self.cat.places.iter().any(|p| {
            i32::from(p.stage) == stage
                && p.kind == 2
                && i32::from(p.threshold)
                    > usize::try_from(stage)
                        .ok()
                        .and_then(|at| self.save.outruns.get(at))
                        .copied()
                        .unwrap_or(0)
        });
        if waiting && self.policy.outruns && self.outrun_offered() {
            self.outrun();
        }
        let (listed, mut places, slots) = self.listed();
        let mut canon = self.canon_places();
        places.sort_unstable();
        canon.sort_unstable();
        if places != canon {
            let name = |at: &usize| self.cat.places[*at].name.clone();
            self.find(
                "places",
                format!(
                    "stage {stage}: listed {:?}, the original {:?}",
                    places.iter().map(name).collect::<Vec<_>>(),
                    canon.iter().map(name).collect::<Vec<_>>()
                ),
            );
        }
        if self.policy.places {
            self.take_places(&places);
        }
        // The last list's open events stay (`0x527D30` copies `+0x71C8`
        // and re-appends each of the current stage, not an SUV's, not
        // done, before any draw); the final alone drops them all.
        let hashes: Vec<u32> = listed.iter().map(|&i| self.cat.events[i].hash).collect();
        if let Some((last_stage, last)) = self.last.take() {
            if last_stage == stage && !self.final_alone() {
                let dropped: Vec<String> = last
                    .iter()
                    .filter(|h| !self.save.won.contains(h) && !hashes.contains(h))
                    .filter_map(|&h| self.cat.event_by_hash(h))
                    .filter(|e| i32::from(e.stage) == stage && e.suv != 1)
                    .map(|e| e.name.clone())
                    .collect();
                if !dropped.is_empty() {
                    self.find(
                        "carried list",
                        format!(
                            "stage {stage}: {dropped:?} listed, not won, gone from the next list"
                        ),
                    );
                }
            }
        }
        // Kept for the next rebuild, as `main.rs` keeps it in the save.
        self.save.listed = slots;
        self.last = Some((stage, hashes));
        let events = &self.cat.events;
        // The sponsor's races (`0x527AA0`, `0x5137C0`).
        let signed = usize::try_from(stage)
            .ok()
            .and_then(|at| self.save.sponsors.get(at))
            .copied()
            .unwrap_or(0);
        if signed != 0
            && !self.final_alone()
            && sponsor_race_due(self.cat, signed, stage, &self.save.won)
            && !listed.iter().any(|&i| events[i].category == 1)
        {
            self.find(
                "sponsor races",
                format!(
                    "stage {stage}: sponsor {signed:08X} signed asks for a race the stage has, none listed ({} listed)",
                    listed.len()
                ),
            );
        }
        let end = self.cat.stage(stage).map_or(0, |c| c.end_hash);
        let open: Vec<usize> = listed
            .iter()
            .copied()
            .filter(|&i| !self.save.won.contains(&events[i].hash))
            .collect();
        let first = open
            .iter()
            .copied()
            .find(|&i| events[i].hash != end && events[i].hash != FINAL_EVENT)
            .or_else(|| open.iter().copied().find(|&i| events[i].hash == end))
            .or_else(|| {
                open.iter()
                    .copied()
                    .find(|&i| events[i].hash == FINAL_EVENT)
            });
        let pick = self.choose(first, &open, end);
        // Nothing left to race: the stage's mandatory shoots, which the
        // car's rating opens (`0x5331C0`), then the list again.
        let Some(index) = pick else {
            return self.shoots(stage) || self.more_first(!open.is_empty());
        };
        if self.turn(index) {
            return true;
        }
        if self.cat.events[index].hash == end && self.shoots(stage) {
            return true;
        }
        let event = self.cat.events[index].clone();
        self.race(&event);
        true
    }

    fn race(&mut self, event: &Event) {
        // A loss first, each fifth race and each stage's first.
        let score = self.policy.margin();
        if self.played % 5 == 0
            || self.log.last().is_some_and(|l| l.contains(" to "))
            || event.hash == FINAL_EVENT
        {
            self.lose(event);
        }
        let stage = self.stage();
        let at = |s: i32| usize::try_from(s).unwrap_or(0);
        self.engage(event);
        // A U.R.L. event's rounds (the last one's close recorded with
        // them), else the race's close.
        if event.tracks.len() > 1 {
            self.rounds(event);
        } else {
            self.check_intro(event, 0);
            self.record(event, 0);
        }
        // The race as the boot builds it (`Race::of_round` with the saved
        // stage's sponsor, `main.rs`'s `CareerRace` request).
        let signed = crate::career_race::signed_sponsor(
            self.cat,
            &self.save.sponsors,
            self.save.career_stage.unwrap_or(0),
        );
        let reward = crate::career_race::Race::of_round(self.cat, self.globalb, event.index, 0)
            .map(|race| race.with_sponsor(signed))
            .map_or(event.cash.max(0), |race| race.reward(1));
        // The results (`main.rs`): a win registered, its reputation by the
        // margin (2% by default), the post held to the menu's exit.
        let won_before = self.save.won.contains(&event.hash);
        career_flow::register_win(
            &mut self.save,
            self.progress.as_mut(),
            Some(self.cat),
            event.hash,
        );
        let reputation = crate::race_results::reputation_of_score(
            event.category,
            event.suv == 1,
            event.race_type,
            score,
        );
        let post = Post {
            hash: event.hash,
            name: event.name.clone(),
            place: 1,
            reward: i64::from(reward.max(0)),
            won_now: !won_before,
            won_before,
            reputation: (!won_before && !DDAY.contains(&event.hash))
                .then_some((at(i32::from(event.stage)), reputation as f32)),
            quick: false,
        };
        let offer = self.offer_due(event);
        // The canon's expectations before the post.
        let canon_cash = if event.category == 1 && signed_now(self, stage) != 0 {
            self.cat
                .sponsors
                .iter()
                .find(|s| s.hash == signed_now(self, stage))
                .map_or(0, |s| i64::from(s.event_cash))
        } else {
            i64::from(event.cash)
        };
        let authored = i32::from(event.stage);
        let block_before = self
            .progress
            .as_ref()
            .and_then(|c| c.block(authored).copied())
            .unwrap_or_default();
        let bank_before = i64::from(self.bank);
        let queue = self.drain_queue();
        // The post-race menu's Return to Explore (`0x54C940`).
        let mut bank = self.bank;
        let posted = career_flow::post(
            &mut self.save,
            &mut self.progress,
            Some(self.cat),
            &post,
            &mut bank,
        );
        self.bank = bank;
        // The post's messages and objectives, `main.rs`'s
        // (`career_flow::post_messages`) and the executable's.
        self.post_queue(event, &post, posted.before, queue);
        if post.won_now {
            self.canon_post_messages(event.hash);
        }
        self.compare_messages(&event.name);
        // The sweep's races are engaged in the world; the same race from
        // the crib's World Map has none.
        self.check_outro(event, true, false);
        self.check_outro(event, true, true);
        let paid = i64::from(self.bank) - bank_before;
        if paid != canon_cash && !won_before {
            self.find(
                "cash",
                format!("{}: paid {paid}, the original {canon_cash}", event.name),
            );
        }
        let after = self.stage();
        let block = self
            .progress
            .as_ref()
            .and_then(|c| c.block(authored).copied())
            .unwrap_or_default();
        if !DDAY.contains(&event.hash) && !won_before {
            self.canon_races[at(authored)] += 1;
            if block.races != block_before.races + 1 {
                self.find(
                    "reputation",
                    format!(
                        "{}: stage {authored}'s races {} to {}, the original one more",
                        event.name, block_before.races, block.races
                    ),
                );
            }
            let added = block.total - block_before.total;
            if (added - reputation as f32).abs() > 0.01 {
                self.find(
                    "reputation",
                    format!(
                        "{}: stage {authored}'s reputation {added} more, the original {reputation}",
                        event.name
                    ),
                );
            }
        }
        // `0x513390` takes the first slot holding 0 or the hash; a full
        // array takes nothing.
        let holds = |slots: &[u32], before: &[u32]| {
            slots.contains(&event.hash) || !before.iter().any(|&h| h == 0 || h == event.hash)
        };
        let registered = match event.category {
            3 if event.suv != 1 => holds(&block.wins, &block_before.wins),
            1 => holds(&block.four, &block_before.four),
            2 => holds(&block.ten, &block_before.ten),
            _ => true,
        };
        if !registered {
            self.find(
                "arrays",
                format!("{}: not in stage {authored}'s array", event.name),
            );
        }
        let ready = canon_required(self.cat, authored)
            .iter()
            .all(|h| self.save.won.contains(h));
        let expected_stage = if ready && stage == authored {
            stage + 1
        } else {
            stage
        };
        if after != expected_stage {
            self.find(
                "stage",
                format!(
                    "{}: stage {stage} to {after}, the original {expected_stage}",
                    event.name
                ),
            );
        }
        if posted.before != stage {
            self.find(
                "stage",
                format!("{}: the post saw stage {}", event.name, posted.before),
            );
        }
        self.log.push(format!(
            "stage {stage}{}: won {} (cat {}, type {}) paid {paid}, rep {reputation}{}",
            if after != stage {
                format!(" to {after}")
            } else {
                String::new()
            },
            event.name,
            event.category,
            event.race_type,
            if offer.is_some() {
                ", sponsor offered"
            } else {
                ""
            }
        ));
        // The offer answered (`0x532CF0`), as `main.rs` signs.
        if let Some(offer) = offer {
            self.answer(&offer);
        }
        // The post ends a tournament (`0x54C940`, `0x513950`).
        self.save.tournament = None;
        self.unlocks(&event.name);
        self.round_trip(&event.name);
    }
}

/// The current stage's signed sponsor (`+0x7AF8`'s block `+0xE8`).
fn signed_now(play: &Play, stage: i32) -> u32 {
    usize::try_from(stage)
        .ok()
        .and_then(|at| play.save.sponsors.get(at))
        .copied()
        .unwrap_or(0)
}

/// The shops' tables, the zones and the save's names ([`Looks`]).
fn looks<'a>(
    globalb: &'a [u8],
    db: Option<&'a crate::car_parts_db::PartsDatabase>,
    owners: Option<&'a crate::car_parts_db::OwnerTable>,
) -> Option<Looks<'a>> {
    let (db, owners) = (db?, owners?);
    let points = crate::car_rating::Points::parse(globalb)?;
    let prices = crate::shop_prices::Prices::parse(globalb)?;
    let shop = crate::car_upgrades::Shop::parse(globalb);
    let models: Vec<String> = std::fs::read_dir(format!("{ROOT}/nfsu2/CARS"))
        .map(|dir| {
            dir.flatten()
                .filter(|entry| entry.path().join("GEOMETRY.BIN").is_file())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    crate::shop_access::Catalog::new(db, owners, globalb).map(|catalog| Looks {
        catalog,
        db,
        index: crate::car_rating::PartIndex::build(db),
        points,
        prices,
        rows: crate::career_locks::price_rows(globalb),
        groups: shop
            .as_ref()
            .map(crate::shop_access::groups)
            .unwrap_or_default(),
        cheats: crate::cheat_flow::rows(false),
        zones: std::fs::read(format!("{ROOT}/nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin"))
            .map(|paths| crate::shops::parse_zones(&paths))
            .unwrap_or_default(),
        shoots: crate::career_shoots::rows(globalb),
        names: crate::save_names::Names::from_globalb_with_cars(globalb, &models),
        models,
        suvs: crate::ai_opponent_car::roster_suv(globalb).unwrap_or_default(),
    })
}

/// The harness. `#[ignore]`d: it reads the test profiles and GLOBALB.
#[test]
#[ignore]
fn career_flow_sweep() {
    let Ok(globalb) = std::fs::read(format!("{ROOT}/nfsu2/GLOBAL/GLOBALB.BUN")) else {
        return;
    };
    let cat = Catalogue::parse(&globalb).expect("the career's tables");
    let db = crate::car_parts_db::PartsDatabase::parse(&globalb);
    let owners = crate::car_parts_db::OwnerTable::parse(&globalb);
    let looks = looks(&globalb, db.as_ref(), owners.as_ref());
    let races: usize = std::env::var("FLOW_RACES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(200);
    let profiles = profiles();
    assert!(!profiles.is_empty(), "no test profiles");
    let mut findings = Vec::new();
    for (name, text) in profiles {
        let (save, problems) = savegame::parse_checked(&text);
        let progress = Some(
            Career::replay(&cat, &save.won)
                .0
                .with_reputation(&save.reputation)
                .with_uncounted(&save.reputation_uncounted)
                .with_registered(&cat, &save.registered)
                .held_at(save.career_stage),
        );
        let canon_races = progress
            .as_ref()
            .map_or_else(Default::default, |career| career.blocks.map(|b| b.races));
        // The career's messages as its load restores them (`0x514E80`).
        let messages = CareerMessages::from_globalb(&globalb).map(|mut messages| {
            messages.restore(&save);
            messages
        });
        let canon_messages = messages.as_ref().map_or_else(Vec::new, |m| {
            m.messages.entries.iter().map(|e| e.definition).collect()
        });
        let mut play = Play {
            name: name.clone(),
            cat: &cat,
            globalb: &globalb,
            bank: save.bank.unwrap_or(0),
            save,
            progress,
            findings: Vec::new(),
            log: Vec::new(),
            last: None,
            messages,
            canon_messages,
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
            policy: Policy::default(),
            canon_races,
        };
        // The original's DVD rows the save holds: a done DVD's (made when
        // its threshold was first met). The profiles were played with no
        // message sent, so no other.
        play.canon_dvd = crate::career_shoots::mandatory(&crate::career_shoots::rows(&globalb))
            .iter()
            .filter(|row| play.save.won.contains(&row.hash))
            .map(|row| row.hash)
            .collect();
        if !problems.is_empty() {
            play.find(
                "save",
                format!("the profile loads with {} problems", problems.len()),
            );
        }
        if name.starts_with("PC ") {
            if let Some(career) = play.progress.clone() {
                for text in pc_blocks(&career) {
                    if std::env::var("FLOW_LOG").is_ok() {
                        println!("  PC: {text}");
                    }
                    play.find("PC profile", text);
                }
            }
        }
        play.round_trip("the load");
        let start = play.stage();
        // A new game's D-Day is the first night's own flow (`career_dday`),
        // its two events delivered at their shops, then the list.
        if play.save.won.is_empty() {
            play.dday();
        }
        for _ in 0..races {
            if !play.step() {
                break;
            }
        }
        if play.stage() == crate::career_progress::TERMINAL {
            play.after_the_end();
        }
        println!(
            "{name}: stage {start} to {}, bank {}, {} won",
            play.stage(),
            play.bank,
            play.save.won.len()
        );
        if std::env::var("FLOW_LOG").is_ok() {
            for line in &play.log {
                println!("  {line}");
            }
        }
        // Each rule's first finding and its count.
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
    let mut rules: Vec<&str> = findings.iter().map(|f| f.rule).collect();
    rules.sort_unstable();
    rules.dedup();
    assert!(
        findings.is_empty(),
        "{} findings ({:?}) in {:?}",
        findings.len(),
        rules,
        findings
            .iter()
            .map(|f| f.profile.as_str())
            .collect::<std::collections::BTreeSet<_>>()
    );
}
