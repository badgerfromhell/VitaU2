//! The PC's profile read into the port's career (a request of
//! 2026-11-14: the PC's saves and the port's in one list, either loaded).
//!
//! The file is `tools/research-run44/SAVES.md`'s: a `20CM` container
//! (`0x6FD2F6`, its checksums `0x6FE173`) round five fixed blocks that
//! `0x52A280` writes and `0x5344D0` reads, 54,930 bytes. The career's block
//! (`0x514530`) holds the stage blocks, the bank, the stage, the progress
//! records, the messages and the objectives, each as the port's save keeps
//! it; each garage car (`0x516620`) its customisation record (262 words:
//! part hashes by car slot, the ten unique performance flags, the 68
//! performance parts, the five tuning profiles) and the sub-object
//! `0x503F00` writes, which holds the owned parts' bits (`0x503B10`), the
//! owned performance parts' bits (`+0x15C`, `0x503E10`) and the brands
//! bought in (`+0x2AC`).
//!
//! Ours: the PC file is only read. Its career goes on in the port's own
//! save beside it (`profiles`), which the PC game cannot read. Not read:
//! the options and the controller maps (the port's settings are the
//! card's, one for every profile) but the race records (the options block's
//! `+0x30E`, [`Profile::race_records`], into the profile's `records.txt`),
//! Quick Race's choices, the twenty and six
//! car records of block 1 (none filled by a career, SAVES.md 3.1), and
//! where the career resumes (a career opens at the crib in the port, and a
//! resume needs the stream record the port finds only once the city is
//! loaded).

use crate::car_body::BodySlot;
use crate::savegame::{
    CarSave, SaveGame, MESSAGE_WIRE_BYTES, NEUTRAL_TUNING, OBJECTIVE_BYTES, PERFORMANCE_COUNT,
    TUNING_BYTES, TUNING_PROFILES,
};

/// The container's header and block A (the version and the payload's size).
const HEADER: usize = 0x24;
/// The five blocks (`0x52A440`: `0xD254 + 0x43E`).
pub const PAYLOAD_BYTES: usize = 0x993E + 0x2AE5 + 0xDFE + 0x33 + 0x43E;
pub const FILE_BYTES: usize = HEADER + PAYLOAD_BYTES;

// Block 1: the career garage (`0x525CF0`), five cars of `0x7F2` bytes.
const GARAGE: usize = 0x5844;
const GARAGE_CARS: usize = 5;
const CAR_BYTES: usize = 0x7F2;
/// The customisation record, after the car's 20-byte head (`0x503820`).
const RECORD_AT: usize = 0x14;
/// The car slots, words 3 on.
pub const CAR_SLOTS: usize = 170;
/// Words 183 to 192: the unique performance flags (`0x521430`).
const UNIQUE_AT: usize = 183;
pub const UNIQUE_FLAGS: usize = 10;
/// Bytes 772 to 839: one per performance part, 1 when fitted.
const PERF_AT: usize = 193 * 4;
pub const PERF_PARTS: usize = 68;
/// Bytes 840 on: the five tuning profiles (the car's `+0x360`).
const TUNING_AT: usize = 210 * 4;
/// The sub-object (`0x503F00`), from the car's `+0x434`, after the record,
/// `+0x430` and the two flag bytes.
const SUB_AT: usize = 0x432;
const SUB_WORDS: usize = 0xF0;
/// The owned performance parts' bits in the sub-object (`0x503E10`).
const OWNED_PERF_AT: usize = 0x15C;
/// The brands' list in the sub-object (`0x503E10`), `0x44` hashes ended by
/// the first 0.
const BRANDS_AT: usize = 0x2AC;
const BRANDS: usize = 0x44;
/// The sub-object's word at the car's `+0x7F0`, Total Spent On Car
/// (`0x5289F0`, `0x521B00`, `0x54FE50`, `0x547570` add to it).
const SPENT_WORD: usize = 0xEF;

// Block 2: the career (`0x85AD40`).
const STAGES: usize = 0x993E;
const STAGE_BYTES: usize = 0x101;
const STAGE_BLOCKS: usize = crate::career_progress::BLOCKS;
const BANK: usize = 0xA146;
/// The career's `+0x872C`, the races entered (`0x514530` writes it five
/// bytes past the bank, `0x541160` counts it).
const RACES_ENTERED: usize = 0xA14B;
/// The career's `+0x873E`, stage 0's opening races counted to their third.
const OPENING: usize = 0xA14F;
/// The career's `+0x873F`, stage 0's list opened by kind 2's line
/// (`0x514530` writes it, `0x529230` reads it).
const OPENING_OPEN: usize = 0xA150;
const STAGE: usize = 0xA151;
const RECORD_COUNT: usize = 0xA155;
const RECORDS: usize = 0xA159;
const RECORD_MAX: usize = 384;
/// The garage car in use, its `CAREER_SLOT_n` hash (`+0x8740`).
const CURRENT_CAR: usize = 0xAD5B;
/// The cash pickups' flags (`+0x8768`, `0x528370`).
const PICKUPS: usize = 0xAD76;
const PICKUP_FLAGS: usize = 0x100;
const MESSAGES: usize = 0xAE76;
/// The maps' filter, a byte a key type, 0 for one left out (`+0x8869`,
/// `0x5146A9`, `0x52939C`).
const MAP_FILTER: usize = 0xC27F;
const MAP_FILTER_BYTES: usize = 16;
const OBJECTIVES: usize = 0xC28F;

// Block 3: the options; the name at `+0xDDE`.
const NAME: usize = 0xC423 + 0xDDE;
/// The options block's Career Difficulty (`+0x250` of the options,
/// `0x5344D0`, `0x52A280`), 0 easy to 2 hard.
const DIFFICULTY: usize = 0xC423 + 0x300;
/// The options block's race records (the profile's `+0xA0FC`, `0x5344D0`
/// reads `0xA50` bytes at `+0x30E`; `race_records`).
const RACE_RECORDS: usize = 0xC423 + 0x30E;
const NAME_BYTES: usize = 0x20;

/// A progress record (`+0x7B00`, 8 bytes): the hash, its type (`+4`: 1
/// found, 2 a message), a flag (`+5`) and its state (`+6`: 1 won or done, 5
/// a shop whose movie has played).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub hash: u32,
    pub kind: u8,
    pub flag: u8,
    pub state: u8,
}

/// A stage's block (`+0x72D8 + 0x104 stage`, 0x101 bytes saved): the
/// arrays' hashes in the order they were registered, and its counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageBlock {
    pub wins: Vec<u32>,
    pub four: Vec<u32>,
    pub ten: Vec<u32>,
    pub aux: Vec<u32>,
    /// `+0xDC`.
    pub outruns: i32,
    /// `+0xE0`.
    pub reputation: f32,
    /// `+0xE4`.
    pub races: u32,
    /// `+0xE8`, the sponsor's hash.
    pub sponsor: u32,
}

/// One of the career garage's cars.
#[derive(Clone, Debug, PartialEq)]
pub struct Car {
    /// Its `CAREER_SLOT_n` hash.
    pub id: u32,
    /// `bStringHash` of its folder name.
    pub model: u32,
    /// The part in each car slot, by its parts-database hash.
    pub slots: Vec<u32>,
    pub unique: [bool; UNIQUE_FLAGS],
    pub perf: [bool; PERF_PARTS],
    pub tuning: [[u8; TUNING_BYTES]; TUNING_PROFILES],
    /// The sub-object's words as they stand in memory (`0x503F00` saves
    /// them in another order).
    pub sub: Vec<u32>,
}

impl Car {
    fn sub_byte(&self, at: usize) -> u8 {
        self.sub
            .get(at / 4)
            .map_or(0, |word| word.to_le_bytes()[at % 4])
    }

    /// The performance parts it owns, by id (`0x503E10`'s bits).
    pub fn owned_perf(&self) -> Vec<u8> {
        (0..PERF_PARTS)
            .filter(|&id| self.sub_byte(OWNED_PERF_AT + id / 8) & (1 << (id % 8)) != 0)
            .map(|id| id as u8)
            .collect()
    }

    /// The brands its performance parts were bought in, in the order bought.
    pub fn brands(&self) -> Vec<u32> {
        self.sub[BRANDS_AT / 4..BRANDS_AT / 4 + BRANDS]
            .iter()
            .copied()
            .take_while(|&hash| hash != 0)
            .collect()
    }

    /// What its purchases have cost, the status screen's Total Spent On Car
    /// (the car's `+0x7F0`, the sub-object's word `0xEF`).
    pub fn spent(&self) -> u32 {
        self.sub.get(SPENT_WORD).copied().unwrap_or(0)
    }

    /// Whether the owned parts' bit at the block's byte `offset`, `bit` is
    /// set (`0x503B10`'s place, `shop_access::mask_position`).
    pub fn owned_bit(&self, offset: i64, bit: u32) -> bool {
        usize::try_from(offset)
            .ok()
            .and_then(|at| self.sub.get(at / 4))
            .is_some_and(|word| word & (1 << (bit & 31)) != 0)
    }
}

/// What the profile file holds that the port's career keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: Option<String>,
    pub bank: u32,
    /// The races entered (`+0x872C`).
    pub races_entered: u32,
    pub stage: i32,
    pub opening: u8,
    pub opening_open: u8,
    pub records: Vec<Record>,
    pub blocks: Vec<StageBlock>,
    pub cars: Vec<Car>,
    pub current: u32,
    pub pickups: Vec<u8>,
    pub map_filter: Vec<u8>,
    pub messages: Vec<u8>,
    pub objectives: Vec<u8>,
    /// The Career Difficulty option (`0x83AC30`), 0 to 2.
    pub difficulty: u32,
    /// The race records (the options block's `+0x30E`, `race_records`).
    pub race_records: crate::race_records::Records,
    /// The payload's checksum (`+0x14`), which changes when the file does.
    pub checksum: u32,
}

/// Whether `file` looks like a PC profile by its size and magic, without
/// reading the rest: the list's test (`profiles`).
pub fn looks_like(head: &[u8], len: u64) -> bool {
    len == FILE_BYTES as u64 && head.starts_with(b"20CM")
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes
        .get(at..at + 4)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl Profile {
    /// The profile out of its file, refused on a container `0x6FD2F6` and
    /// `0x4A9850` refuse: the magic, the sizes, the version or a checksum.
    pub fn read(file: &[u8]) -> Result<Profile, String> {
        if file.len() != FILE_BYTES {
            return Err(format!(
                "{} bytes, not a PC profile's {FILE_BYTES}",
                file.len()
            ));
        }
        let p = crate::cover_photo::decode_sized(file, PAYLOAD_BYTES)
            .ok_or("its container or a checksum is bad")?;
        let word = |at: usize| u32_at(p, at);
        let name = p
            .get(NAME..NAME + NAME_BYTES)
            .map(|raw| {
                let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                String::from_utf8_lossy(&raw[..end]).into_owned()
            })
            .and_then(|name| crate::profile_name::from_file(&name))
            // Out of a public build's log from here on, as the port's own.
            .inspect(|name| crate::vita_runlog::hide_profile_name(name));
        let count = (word(RECORD_COUNT) as usize).min(RECORD_MAX);
        let records = (0..count)
            .map(|i| {
                let at = RECORDS + 8 * i;
                Record {
                    hash: word(at),
                    kind: p[at + 4],
                    flag: p[at + 5],
                    state: p[at + 6],
                }
            })
            .collect();
        let blocks = (0..STAGE_BLOCKS)
            .map(|stage| {
                let at = STAGES + STAGE_BYTES * stage;
                let hashes = |from: usize, n: usize| -> Vec<u32> {
                    (0..n)
                        .map(|i| word(at + 4 * (from + i)))
                        .filter(|&hash| hash != 0)
                        .collect()
                };
                StageBlock {
                    wins: hashes(0, 35),
                    four: hashes(35, 4),
                    ten: hashes(39, 10),
                    aux: hashes(49, 6),
                    outruns: word(at + 0xDC) as i32,
                    reputation: f32::from_bits(word(at + 0xE0)),
                    races: word(at + 0xE4),
                    sponsor: word(at + 0xE8),
                }
            })
            .collect();
        let cars = (0..GARAGE_CARS)
            .filter_map(|index| {
                let at = GARAGE + CAR_BYTES * index;
                let rec = |w: usize| word(at + RECORD_AT + 4 * w);
                let byte = |b: usize| p[at + RECORD_AT + b];
                if rec(0) != 1 || rec(2) == 0 {
                    return None;
                }
                let saved: Vec<u32> = (0..SUB_WORDS).map(|w| word(at + SUB_AT + 4 * w)).collect();
                // `0x503F00`'s order, undone.
                let mut sub = vec![0u32; SUB_WORDS];
                sub[..0xA5].copy_from_slice(&saved[..0xA5]);
                sub[0xEF] = saved[0xA5];
                sub[0xA5..0xA7].copy_from_slice(&saved[0xA6..0xA8]);
                sub[0xAB..0xEF].copy_from_slice(&saved[0xA8..0xEC]);
                sub[0xA7..0xAB].copy_from_slice(&saved[0xEC..0xF0]);
                let mut tuning = NEUTRAL_TUNING;
                for (profile, bytes) in tuning.iter_mut().enumerate() {
                    for (i, value) in bytes.iter_mut().enumerate() {
                        *value = byte(TUNING_AT + profile * TUNING_BYTES + i);
                    }
                }
                Some(Car {
                    id: word(at + 4),
                    model: rec(2),
                    slots: (0..CAR_SLOTS).map(|s| rec(3 + s)).collect(),
                    unique: std::array::from_fn(|i| rec(UNIQUE_AT + i) != 0),
                    perf: std::array::from_fn(|i| byte(PERF_AT + i) != 0),
                    tuning,
                    sub,
                })
            })
            .collect();
        let raw = |at: usize, n: usize| p[at..at + n].to_vec();
        Ok(Profile {
            name,
            bank: word(BANK),
            races_entered: word(RACES_ENTERED),
            stage: word(STAGE) as i32,
            opening: p[OPENING],
            opening_open: p[OPENING_OPEN],
            records,
            blocks,
            cars,
            current: word(CURRENT_CAR),
            pickups: raw(PICKUPS, PICKUP_FLAGS),
            map_filter: raw(MAP_FILTER, MAP_FILTER_BYTES),
            messages: raw(MESSAGES, MESSAGE_WIRE_BYTES),
            objectives: raw(OBJECTIVES, OBJECTIVE_BYTES),
            difficulty: word(DIFFICULTY).min(2),
            race_records: crate::race_records::Records::from_pc(
                p.get(RACE_RECORDS..RACE_RECORDS + crate::race_records::PC_BLOCK_BYTES)
                    .unwrap_or_default(),
            ),
            checksum: u32_at(file, 0x14),
        })
    }
}

/// What the import reads from the game's data.
pub struct Context<'a> {
    pub catalogue: &'a crate::career::Catalogue,
    /// The player cars' folder names (`car_suspension::player_car_names`).
    pub models: &'a [String],
    pub db: Option<&'a crate::car_parts_db::PartsDatabase>,
    pub shop: Option<&'a crate::car_upgrades::Shop>,
    /// The owned parts' places (`0x503B10`); without it a car owns what it
    /// has fitted.
    pub owned: Option<&'a crate::shop_access::Catalog<'a>>,
}

/// The port's save of a PC profile, and what of it was left out.
#[derive(Clone, Debug)]
pub struct Imported {
    pub save: SaveGame,
    pub notes: Vec<String>,
}

/// The car slots kept as the save's `custom` (the Graphics, Body and Car
/// Specialties shops' slots past the body kit's pieces): the brakes, rims,
/// audio, decals, paints, vinyl and its colours, carbon fibre, the window
/// tint, neon, the bulb, the doors, hydraulics, the purge and the HUD.
fn custom_slot(slot: usize) -> bool {
    (27..169).contains(&slot)
        && !BodySlot::ALL
            .iter()
            .any(|body| body.car_slot() as usize == slot)
}

/// The garage slot of a `CAREER_SLOT_n` hash.
fn garage_slot(id: u32) -> Option<usize> {
    (0..GARAGE_CARS)
        .find(|&n| crate::car_materials::bstring_hash(&format!("CAREER_SLOT_{n}")) == id)
}

/// The profile as the port's career save.
pub fn import(profile: &Profile, cx: &Context) -> Imported {
    let cat = cx.catalogue;
    let mut notes = Vec::new();
    let is_event = |hash: u32| cat.event_by_hash(hash).is_some();
    let is_objective = |hash: u32| cat.objectives.iter().any(|row| row.hash == hash);
    let is_shop = |hash: u32| {
        cat.shops.iter().any(|shop| shop.hash == hash)
            || cat.places.iter().any(|place| place.hash == hash)
    };
    // The records done, in the order the stages registered them, then the
    // rest in the records' order.
    let done = |hash: u32| {
        profile
            .records
            .iter()
            .find(|record| record.hash == hash)
            .is_some_and(|record| record.state == 1)
    };
    let mut won: Vec<u32> = Vec::new();
    let mut registered: Vec<u32> = Vec::new();
    for block in &profile.blocks {
        for &hash in block
            .wins
            .iter()
            .chain(&block.four)
            .chain(&block.ten)
            .chain(&block.aux)
        {
            if done(hash) {
                if !won.contains(&hash) {
                    won.push(hash);
                }
            } else if is_event(hash) && !registered.contains(&hash) {
                registered.push(hash);
            }
        }
    }
    let mut shops_found = Vec::new();
    let mut shops_seen = Vec::new();
    let mut opened = Vec::new();
    let mut places_started = Vec::new();
    let mut arrived = Vec::new();
    let mut dropped = 0;
    for record in &profile.records {
        let hash = record.hash;
        // A shoot whose first arrival opened its dialog (`0x5011C0`: `+5`
        // bit 0).
        if is_objective(hash) && record.flag & 1 != 0 && !arrived.contains(&hash) {
            arrived.push(hash);
        }
        if is_shop(hash) {
            if record.kind == 1 && !shops_found.contains(&hash) {
                shops_found.push(hash);
            }
            if record.state == 5 && !shops_seen.contains(&hash) {
                shops_seen.push(hash);
            }
            // A special place's task done (`0x5419C0` sets its `+6` to 1):
            // a magazine's meeting, `STAGE_n_SHOW_m`, whose star otherwise
            // stays on the map (`0x527970` skips a complete place; run
            // 0268's mark).
            let place = cat.places.iter().any(|place| place.hash == hash);
            if place && record.state == 1 && !won.contains(&hash) {
                won.push(hash);
            }
            // Its task started and not ended (`0x533BE0` sets 2).
            if place && record.state == 2 && !places_started.contains(&hash) {
                places_started.push(hash);
            }
        } else if record.state == 1 {
            if is_event(hash) || is_objective(hash) {
                if !won.contains(&hash) {
                    won.push(hash);
                }
            } else {
                dropped += 1;
            }
        } else if record.kind == 2 && is_objective(hash) && !opened.contains(&hash) {
            opened.push(hash);
        }
    }
    if dropped > 0 {
        notes.push(format!(
            "{dropped} done records name no race, mission or shop: left out"
        ));
    }
    let trimmed = |mut values: Vec<f32>| {
        while values.last() == Some(&0.0) {
            values.pop();
        }
        values
    };
    let reputation = trimmed(profile.blocks.iter().map(|b| b.reputation).collect());
    // The first wins the PC did not count (`+0xE4`), the crib's World Map's.
    let counted = crate::career_progress::Career::replay(cat, &won).0;
    let mut reputation_uncounted: Vec<u32> = counted
        .blocks
        .iter()
        .zip(&profile.blocks)
        .map(|(block, pc)| block.races.saturating_sub(pc.races))
        .collect();
    while reputation_uncounted.last() == Some(&0) {
        reputation_uncounted.pop();
    }
    let mut sponsors: Vec<u32> = profile
        .blocks
        .iter()
        .enumerate()
        .map(|(stage, block)| {
            let known = cat
                .sponsors
                .iter()
                .any(|sponsor| sponsor.hash == block.sponsor);
            if block.sponsor != 0 && !known {
                notes.push(format!(
                    "stage {stage}'s sponsor {:08X} is none the game knows: left out",
                    block.sponsor
                ));
                return 0;
            }
            block.sponsor
        })
        .collect();
    while sponsors.last() == Some(&0) {
        sponsors.pop();
    }
    let mut outruns: Vec<i32> = profile.blocks.iter().map(|b| b.outruns).collect();
    while outruns.last() == Some(&0) {
        outruns.pop();
    }
    // The garage, in slot order, closed up.
    let mut cars: Vec<&Car> = profile.cars.iter().collect();
    cars.sort_by_key(|car| garage_slot(car.id).unwrap_or(GARAGE_CARS));
    let mut garage = Vec::new();
    let mut garage_car = None;
    for car in cars {
        let Some(model) = cx
            .models
            .iter()
            .find(|name| crate::car_materials::bstring_hash(name) == car.model)
        else {
            notes.push(format!(
                "a garage car of model {:08X} is none the game has: left out",
                car.model
            ));
            continue;
        };
        if car.id == profile.current {
            garage_car = Some(garage.len());
        }
        garage.push(import_car(car, model, cx, &mut notes));
    }
    if garage_car.is_none() && !garage.is_empty() {
        garage_car = Some(0);
    }
    let pickups: Vec<u8> = profile
        .pickups
        .iter()
        .enumerate()
        .filter(|(_, &flag)| flag != 0)
        .map(|(index, _)| index as u8)
        .collect();
    let some_bytes = |bytes: &[u8]| {
        if bytes.iter().all(|&b| b == 0) {
            Vec::new()
        } else {
            bytes.to_vec()
        }
    };
    let save = SaveGame {
        current: garage_car
            .and_then(|slot| garage.get(slot))
            .map(|car: &CarSave| car.model.clone()),
        cars: Vec::new(),
        resume: None,
        bank: Some(profile.bank),
        races_entered: Some(profile.races_entered),
        started: (!won.is_empty()).then_some(true),
        won,
        registered,
        opened,
        places_started,
        arrived,
        // The PC's last list is not read: the first list is drawn whole.
        listed: Vec::new(),
        reputation,
        reputation_uncounted,
        sponsors,
        shops_seen,
        shops_found,
        tournament: None,
        pickups,
        map_hidden: crate::world_map::hidden_of(&profile.map_filter),
        messages: some_bytes(&profile.messages),
        objectives: some_bytes(&profile.objectives),
        garage,
        garage_car,
        career_stage: Some(profile.stage),
        outruns,
        opening_pending: Some(profile.opening != 0),
        opening_open: Some(profile.opening_open != 0),
        tutorial: None,
        name: profile.name.clone(),
    };
    Imported { save, notes }
}

/// One garage car: its body parts past stock, its shops' slots, its
/// performance as levels (and the parts when no level's packages make
/// them), its tuning, unique parts and what it owns.
fn import_car(car: &Car, model: &str, cx: &Context, notes: &mut Vec<String>) -> CarSave {
    let part = |hash: u32| cx.db.and_then(|db| db.find(hash));
    let known = |hash: u32| hash != 0 && (cx.db.is_none() || part(hash).is_some());
    let mut parts = Vec::new();
    for slot in BodySlot::ALL {
        let hash = car
            .slots
            .get(slot.car_slot() as usize)
            .copied()
            .unwrap_or(0);
        if !known(hash) {
            continue;
        }
        // The stock part is no choice: the port's save leaves it out.
        if part(hash).is_some_and(|part| part.level() == 0) {
            continue;
        }
        parts.push((slot, hash));
    }
    let mut unknown = 0;
    let custom: Vec<(u16, u32)> = (0..CAR_SLOTS)
        .filter(|&slot| custom_slot(slot))
        .filter_map(|slot| {
            let hash = car.slots[slot];
            if hash == 0 {
                return None;
            }
            if !known(hash) {
                unknown += 1;
                return None;
            }
            Some((slot as u16, hash))
        })
        .collect();
    if unknown > 0 {
        notes.push(format!(
            "{model}: {unknown} customisation slots hold no part the game knows: left stock"
        ));
    }
    let ids = |flags: &[bool]| -> Vec<u8> {
        flags
            .iter()
            .enumerate()
            .filter(|(_, &on)| on)
            .map(|(id, _)| id as u8)
            .collect()
    };
    let (performance, perf_parts) = match cx.shop {
        Some(shop) => {
            let levels = shop.levels_of(&car.perf);
            let packaged = shop.fit(&levels).parts == car.perf;
            (levels.0, (!packaged).then(|| ids(&car.perf)))
        }
        None => ([0; PERFORMANCE_COUNT], Some(ids(&car.perf))),
    };
    let mut owned: Vec<u32> = match (cx.owned, cx.db) {
        (Some(catalog), Some(db)) => owned_parts(car, model, catalog, db),
        _ => Vec::new(),
    };
    for &hash in parts
        .iter()
        .map(|(_, hash)| hash)
        .chain(custom.iter().map(|(_, hash)| hash))
    {
        if !owned.contains(&hash) {
            owned.push(hash);
        }
    }
    // As the save's text keeps them.
    owned.sort_unstable();
    // A carbon fibre conversion fitted is one owned in its slot (item 212;
    // the bits of categories 85 and 86 not read apart).
    let owned_custom = custom
        .iter()
        .copied()
        .filter(|&(slot, part)| matches!(slot, 93 | 96) && part == crate::car_carbon::CARBON)
        .collect();
    CarSave {
        owned_custom,
        model: model.to_string(),
        parts,
        performance: performance.map(|level| level.min(3)),
        perf_parts,
        custom,
        owned,
        owned_perf: car.owned_perf(),
        tuning: car.tuning,
        brands: car.brands(),
        unique_perf: ids(&car.unique),
        spent: car.spent(),
    }
}

/// The parts a car owns, by the bits `0x503D50` set through `0x503B10`:
/// every part of an ownable car slot that is the car's own or no other
/// car's, whose place's bit is set.
fn owned_parts(
    car: &Car,
    model: &str,
    catalog: &crate::shop_access::Catalog,
    db: &crate::car_parts_db::PartsDatabase,
) -> Vec<u32> {
    let Some(own) = catalog.model_of(model) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for slot in 0..CAR_SLOTS as u32 {
        if !crate::shop_access::ownable(slot) {
            continue;
        }
        let Some(&db_slot) = crate::car_rating::DB_SLOT.get(slot as usize) else {
            continue;
        };
        for (index, part) in db.parts.iter().enumerate() {
            if part.slot != db_slot || out.contains(&part.hash) || part.level() == 0 {
                continue;
            }
            let owner = catalog.owner_model(part);
            let a_car = db
                .owner_hash(part)
                .is_some_and(|hash| catalog.models.iter().any(|(each, _)| *each == hash));
            if a_car && owner != own {
                continue;
            }
            if let Some((offset, bit)) = catalog.position(slot, index) {
                if car.owned_bit(offset, bit) {
                    out.push(part.hash);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    /// A PC save backup (read only).
    const BACKUP: &str = "../NFS Underground 2-savebackup";

    /// The backup's first profile, by name: a folder holding a file of its
    /// own name that is a PC profile's by its size and magic (its covers'
    /// folders are not), as `(name, file)`; `None` with no backup.
    fn profile_file() -> Option<(String, std::path::PathBuf)> {
        use std::io::Read;
        let mut folders: Vec<_> = std::fs::read_dir(BACKUP).ok()?.flatten().collect();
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
            looks_like(&head, len).then_some((name, file))
        })
    }

    fn profile() -> Option<Profile> {
        let (_, file) = profile_file()?;
        Some(Profile::read(&std::fs::read(file).ok()?).expect("the backup's profile reads"))
    }

    /// The backup's race records (`race_records`, the options block's
    /// `+0x30E`): 120 entries in their slots' order, the first free roam's
    /// (4000, no laps), and the best laps and scores the screens show.
    #[test]
    fn the_pc_profiles_race_records_read() {
        use crate::race_records::Entry;
        let Some(p) = profile() else {
            return;
        };
        let records = &p.race_records;
        assert_eq!(records.entries().len(), 120);
        assert_eq!(
            records.entries()[0],
            Entry {
                track: 4000,
                laps: 0,
                backward: 0,
                value: 27_400
            }
        );
        assert_eq!(records.best_time(4001, 0, Some([0; 2])), 312_280);
        assert_eq!(records.best_time(4602, 0, Some([0; 2])), 55_600);
        assert_eq!(records.best_time(4402, 1, Some([0; 2])), 161_080);
        assert_eq!(records.best_score(4311, 0, Some([0; 2])), 27_437);
        assert_eq!(records.best_score(4708, 0, Some([0; 2])), 67_837);
        // The file round-trips through `records.txt`.
        let text = records.format(&|_| None);
        assert_eq!(&crate::race_records::Records::parse(&text).0, records);
    }

    /// The backup's profile as SAVES.md read it: named as its folder,
    /// $104,949, stage 5, 215 records, the Miata (in use) and the Skyline in
    /// slots 0 and 1, the Miata's seven unique parts and 40 performance
    /// parts.
    #[test]
    fn the_pc_profile_reads() {
        let Some(p) = profile() else {
            return;
        };
        let (name, file) = profile_file().unwrap();
        assert_eq!(p.name.as_deref(), Some(name.as_str()));
        assert_eq!((p.bank, p.stage, p.records.len()), (104_949, 5, 215));
        // Every type shown on its maps.
        assert_eq!(p.map_filter, vec![1; MAP_FILTER_BYTES]);
        // Its Career Difficulty Medium (the file's 0xC747).
        assert_eq!(p.difficulty, 1);
        assert_eq!(p.cars.len(), 2);
        assert_eq!(garage_slot(p.cars[0].id), Some(0));
        assert_eq!(garage_slot(p.cars[1].id), Some(1));
        assert_eq!(p.current, p.cars[0].id);
        let miata = &p.cars[0];
        assert_eq!(miata.model, crate::car_materials::bstring_hash("MIATA"));
        assert_eq!(
            miata.unique,
            [true, true, false, true, true, false, true, true, true, false]
        );
        assert_eq!(miata.perf.iter().filter(|&&on| on).count(), 40);
        assert_eq!(p.blocks[0].wins.len(), 2);
        assert_eq!(p.blocks[5].reputation, 7300.0);
        // The status screen's Races Entered (`+0x872C`) and each car's
        // Total Spent On Car (`+0x7F0`).
        assert_eq!(p.races_entered, 138);
        assert_eq!((miata.spent(), p.cars[1].spent()), (99_075, 110_450));
        // The owned performance parts' bits: the shop's 0 to 55 but 33 and
        // 34 (the parts past 55 are fitted with no bit of their own).
        let owned = miata.owned_perf();
        assert_eq!(owned.len(), 54);
        assert!(!owned.contains(&33) && !owned.contains(&34));
        assert!(!miata.brands().is_empty());
        // A copy with a byte changed is refused by its checksum.
        let mut bytes = std::fs::read(file).unwrap();
        bytes[HEADER + BANK] ^= 1;
        assert!(Profile::read(&bytes).is_err());
        assert!(Profile::read(&bytes[..100]).is_err());
    }

    /// The import: the save's career as the PC left it, written, read back
    /// the same and passing the game's check.
    #[test]
    fn the_pc_profile_imports_and_checks() {
        let (Some(p), Ok(globalb)) = (profile(), std::fs::read(GLOBALB)) else {
            return;
        };
        let catalogue = crate::career::Catalogue::parse(&globalb).unwrap();
        let db = crate::car_parts_db::PartsDatabase::parse(&globalb).unwrap();
        let owners = crate::car_parts_db::OwnerTable::parse(&globalb).unwrap();
        let shop = crate::car_upgrades::Shop::parse(&globalb).unwrap();
        let catalog = crate::shop_access::Catalog::new(&db, &owners, &globalb).unwrap();
        let models: Vec<String> = crate::car_suspension::player_car_names(&globalb)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        let cx = Context {
            catalogue: &catalogue,
            models: &models,
            db: Some(&db),
            shop: Some(&shop),
            owned: Some(&catalog),
        };
        let imported = import(&p, &cx);
        for note in &imported.notes {
            eprintln!("note: {note}");
        }
        let save = &imported.save;
        assert_eq!(save.bank, Some(104_949));
        assert_eq!(save.career_stage, Some(5));
        assert!(save.map_hidden.is_empty());
        let mut crossed = p.clone();
        crossed.map_filter[1] = 0;
        assert_eq!(import(&crossed, &cx).save.map_hidden, vec![1]);
        let (name, _) = profile_file().unwrap();
        assert_eq!(save.name.as_deref(), Some(name.as_str()));
        assert_eq!(save.garage.len(), 2);
        assert_eq!(save.garage_car, Some(0));
        assert_eq!(save.current.as_deref(), Some("MIATA"));
        let miata = &save.garage[0];
        assert_eq!(miata.model, "MIATA");
        assert_eq!(save.garage[1].model, "SKYLINE");
        assert_eq!(miata.unique_perf, vec![0, 1, 3, 4, 6, 7, 8]);
        assert_eq!(save.races_entered, Some(138));
        assert_eq!((miata.spent, save.garage[1].spent), (99_075, 110_450));
        eprintln!(
            "won {} registered {} found {} seen {} opened {} pickups {}",
            save.won.len(),
            save.registered.len(),
            save.shops_found.len(),
            save.shops_seen.len(),
            save.opened.len(),
            save.pickups.len()
        );
        eprintln!(
            "miata parts {:?}\nperformance {:?} perf_parts {:?}\ncustom {} owned {} owned_perf {} brands {}",
            miata.parts,
            miata.performance,
            miata.perf_parts,
            miata.custom.len(),
            miata.owned.len(),
            miata.owned_perf.len(),
            miata.brands.len()
        );
        let top = shop
            .fit(&crate::car_upgrades::Levels([3; PERFORMANCE_COUNT]))
            .parts;
        let ids = |flags: &[bool; PERF_PARTS]| -> Vec<usize> {
            (0..PERF_PARTS).filter(|&id| flags[id]).collect()
        };
        eprintln!("top levels' parts {:?}", ids(&top));
        eprintln!("the Miata's       {:?}", ids(&p.cars[0].perf));
        assert!(save.won.len() > 150, "{}", save.won.len());
        // The shoots done on the PC (run 0268's mark: their stars stayed on
        // the map): each `STAGE_n_SHOW_m` and its `_PICTURE` at state 1.
        let mut shoots = 0;
        for stage in 1..=5 {
            for show in 1..=12 {
                for name in [
                    format!("STAGE_{stage}_SHOW_{show}"),
                    format!("STAGE_{stage}_SHOW_{show}_PICTURE"),
                ] {
                    let hash = crate::car_materials::bstring_hash(&name);
                    if let Some(r) = p.records.iter().find(|r| r.hash == hash && r.state == 1) {
                        shoots += 1;
                        assert!(save.won.contains(&hash), "{name} not won: {r:?}");
                    }
                }
            }
        }
        assert_eq!(shoots, 34);
        // The owned bits' places hold: every body part fitted past stock is
        // among the parts the bits name, before the fitted ones are added.
        let bits = owned_parts(&p.cars[0], "MIATA", &catalog, &db);
        for (slot, hash) in &miata.parts {
            assert!(bits.contains(hash), "{slot:?} {hash:08X}");
        }
        assert_eq!(save.shops_seen.len(), 21);
        // The career replayed from it reaches the PC's stage.
        let (career, _) = crate::career_progress::Career::replay(&catalogue, &save.won);
        eprintln!("replayed to stage {}", career.stage);
        assert!(career.stage >= 5, "{}", career.stage);
        // Each stage's races as the PC counted them (`+0xE4`).
        let career = career.with_uncounted(&save.reputation_uncounted);
        let races = |blocks: &mut dyn Iterator<Item = u32>| blocks.collect::<Vec<u32>>();
        assert_eq!(
            races(&mut career.blocks.iter().map(|b| b.races)),
            races(&mut p.blocks.iter().map(|b| b.races)),
        );
        // Written, read back the same, and the game's check names nothing.
        let names = crate::save_names::Names::from_globalb_with_cars(&globalb, &models);
        let text = crate::savegame::write_with(save, Some(&names));
        let (back, problems) = crate::savegame::parse_checked(&text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back.won, save.won);
        assert_eq!(back.garage, save.garage);
        let known = crate::savegame::Known {
            model: &|model: &str| models.iter().any(|name| name == model),
            names: Some(&names),
            records: None,
        };
        let problems: Vec<String> = crate::savegame::check(&text, &known)
            .iter()
            .map(|problem| problem.describe())
            .collect();
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
