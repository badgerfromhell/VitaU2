//! The game's save (`tools/research-run44/SAVES.md` section 4): the car in
//! use, every car driven with its body parts and performance levels, and
//! where the car was, so a session resumes in place as the career's resume
//! block does (`+0x8750`, spawned by `0x5404A0`).
//!
//! A part is kept as the parts database's own hash (`+0`), per slot, which is
//! what the original's customisation record stores for a fitted part (SAVES.md
//! 3.2), so the save names parts the way the game does and survives a change
//! to the order the Body shop lists them in. Performance is kept as the
//! shop's level per category (`car_upgrades::Category` order), and, when
//! parts were chosen one by one into a set no level makes, as the fitted
//! part ids too: the original keeps one flag per part, and a level is the
//! package of them.
//!
//! Plain `key=value` lines at [`SAVEGAME_PATH`], unprotected on purpose: the
//! original's profile is a checksummed binary and this is not that.
//!
//! **Version 2** (a request of 2026-11-09: "something more humanly
//! readable, and a manual ... no blockage of altering it ... but a check at
//! boot"): every hash the file holds is written as the name it is the
//! `bStringHash` of where the game's tables know one (`save_names`: races,
//! sponsors, shops, messages, parts), and read back from a name or eight hex
//! digits alike ([`hash_token`]); the messages one line each
//! ([`message_line`]); the tuning one line a setting, -100 to 100 about 0
//! ([`TUNING_PROFILE_KEYS`], [`TUNING_SETTING_KEYS`]); the performance levels
//! by category. Version 1 files still read. `save_manual::TEXT` is the
//! manual the game puts beside the file. [`parse_checked`] names every line
//! it could not take, and [`check`] what the game's data says cannot be
//! (a car that is not on the card, a race it does not know): a career with
//! either is not loaded, and the main menu says which lines (`main.rs`).

use crate::car_body::{BodySlot, Catalogue, Fitted, SLOT_COUNT};
use crate::car_materials::bstring_hash;
use crate::save_names::{Kind, Names};

/// Beside the cook on the card: the data folder's `cooked/` is the cook's.
pub const SAVE_DIR: &str = concat!(env!("NFSU2_DATA_ROOT"), "/save");
pub const SAVEGAME_PATH: &str = concat!(env!("NFSU2_DATA_ROOT"), "/save/savegame.txt");
/// The career's own save (Developer > Streaming > Career stage on Career):
/// its garage, bank, races and messages apart from the Developer's, whose
/// cars by model stay in [`SAVEGAME_PATH`] (ours, a ruling of
/// 2026-10-10: both modes, for testing).
pub const CAREER_PATH: &str = concat!(env!("NFSU2_DATA_ROOT"), "/save/career.txt");

/// The active profile's career (`profiles`), set at boot and by the
/// Profile Manager; `None` the unnamed career at [`CAREER_PATH`].
static ACTIVE_CAREER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The career a run reads and writes from here on: a profile's, or with
/// `None` the unnamed one.
pub fn set_career_path(path: Option<String>) {
    if let Ok(mut held) = ACTIVE_CAREER.lock() {
        *held = path;
    }
}

/// The career's save: the active profile's, else the unnamed one.
pub fn career_path() -> String {
    ACTIVE_CAREER
        .lock()
        .ok()
        .and_then(|held| held.clone())
        .unwrap_or_else(|| CAREER_PATH.to_string())
}

/// The save a run reads and writes: the career's on Career, else the
/// Developer's.
pub fn path(career: bool) -> String {
    if career {
        career_path()
    } else {
        SAVEGAME_PATH.to_string()
    }
}
/// The version written; [`OLDEST_VERSION`] on are read.
pub const VERSION: u32 = 2;
pub const OLDEST_VERSION: u32 = 1;

/// The names written for hashes (`save_names`), set once at boot.
static NAMES: std::sync::OnceLock<Names> = std::sync::OnceLock::new();

/// The game's names for the file's hashes, from here on.
pub fn set_names(names: Names) {
    let _ = NAMES.set(names);
}

/// The names being built on a worker at boot ([`set_names_later`]), which
/// the first [`names`] to find none set waits for.
type NamesWorker = std::thread::JoinHandle<Option<Names>>;
static PENDING: std::sync::Mutex<Option<NamesWorker>> = std::sync::Mutex::new(None);

/// The names from `worker` once it ends, which [`names`] waits for, so no
/// write or check runs without them (0.36 s of a boot off the main thread,
/// `tools/research-race-load/REPORT.md`).
pub fn set_names_later(worker: NamesWorker) {
    if let Ok(mut pending) = PENDING.lock() {
        *pending = Some(worker);
    }
}

/// The names [`set_names`] gave, if any; a worker's ([`set_names_later`])
/// waited for.
pub fn names() -> Option<&'static Names> {
    if let Some(names) = NAMES.get() {
        return Some(names);
    }
    let worker = PENDING.lock().ok()?.take()?;
    if let Ok(Some(names)) = worker.join() {
        set_names(names);
    }
    NAMES.get()
}

/// A hash as the file writes it: its name where `names` knows one, else
/// eight hex digits.
pub fn hash_text(hash: u32, names: Option<&Names>) -> String {
    names
        .and_then(|names| names.name(hash))
        .map(str::to_string)
        .unwrap_or_else(|| format!("{hash:08X}"))
}

/// A hash as the file reads it: eight hex digits, `0x` and up to eight, or a
/// name, its `bStringHash` (case counts: `S5_STREET_23`, not `s5_street_23`).
pub fn hash_token(text: &str) -> Option<u32> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return (!hex.is_empty() && hex.len() <= 8)
            .then(|| u32::from_str_radix(hex, 16).ok())
            .flatten();
    }
    if text.len() == 8 && text.chars().all(|c| c.is_ascii_hexdigit()) {
        return u32::from_str_radix(text, 16).ok();
    }
    crate::save_names::writable(text).then(|| bstring_hash(text))
}

fn hash_list(value: &str) -> Option<Vec<u32>> {
    value
        .split(',')
        .filter(|item| !item.trim().is_empty())
        .map(hash_token)
        .collect()
}

fn hash_list_text(hashes: &[u32], names: Option<&Names>) -> String {
    hashes
        .iter()
        .map(|&hash| hash_text(hash, names))
        .collect::<Vec<_>>()
        .join(",")
}

/// The tuning's profiles as the file names them (`car_tuning::PROFILE_NAMES`).
pub const TUNING_PROFILE_KEYS: [&str; TUNING_PROFILES] =
    ["circuit", "drag", "drift", "street_x", "url"];
/// The tuning's 23 settings and two curves as the file names them
/// (`car_tuning::SETTING_NAMES`), in the bytes' order; the curves take nine
/// points each after the settings.
pub const TUNING_SETTING_KEYS: [&str; 25] = [
    "front_springs",
    "front_shocks",
    "front_sway_bar",
    "front_lowering",
    "rear_springs",
    "rear_shocks",
    "rear_sway_bar",
    "rear_lowering",
    "steering_ratio",
    "final_drive_ratio",
    "1st_gear",
    "2nd_gear",
    "3rd_gear",
    "4th_gear",
    "5th_gear",
    "6th_gear",
    "rate_of_depletion",
    "nitrous_torque",
    "brake_bias",
    "front_tire_grip",
    "rear_tire_grip",
    "front_downforce",
    "rear_downforce",
    "ecu_curve",
    "turbo_curve",
];
const TUNING_SCALARS: usize = 23;
const TUNING_CURVE_POINTS: usize = 9;

/// The performance categories as the file names them
/// (`car_upgrades::Category`'s order).
pub const PERFORMANCE_KEYS: [&str; PERFORMANCE_COUNT] = [
    "weight",
    "transmission",
    "nitrous",
    "engine",
    "turbo",
    "suspension",
    "brakes",
    "ecu",
    "tires",
];

/// The message row's four flags (`sms_manager`: `+4` to `+7`).
pub const MESSAGE_FLAGS: [&str; 4] = ["read", "popup", "deleted", "filed"];
/// The message row's three overrides (`+8`, `+C`, `+10`).
pub const MESSAGE_OVERRIDES: [&str; 3] = ["body", "argument", "subject"];

/// One message row (20 bytes) as a line's value: its definition by name,
/// the flags set, and the generic factory's overrides where they are not 0.
pub fn message_line(row: &[u8], names: Option<&Names>) -> String {
    let word = |at: usize| u32::from_le_bytes(row[at..at + 4].try_into().unwrap_or([0; 4]));
    let mut items = vec![hash_text(word(0), names)];
    for (k, flag) in MESSAGE_FLAGS.iter().enumerate() {
        match row[4 + k] {
            0 => {}
            1 => items.push(flag.to_string()),
            other => items.push(format!("{flag}:{other}")),
        }
    }
    for (k, name) in MESSAGE_OVERRIDES.iter().enumerate() {
        let value = word(8 + 4 * k);
        if value != 0 {
            items.push(format!("{name}:{value:08X}"));
        }
    }
    items.join(",")
}

/// A `message=` line's value back to its 20 bytes.
pub fn parse_message(value: &str) -> Option<[u8; MESSAGE_ROW_BYTES]> {
    let mut items = value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty());
    let mut row = [0u8; MESSAGE_ROW_BYTES];
    row[0..4].copy_from_slice(&hash_token(items.next()?)?.to_le_bytes());
    for item in items {
        let (name, number) = match item.split_once(':') {
            Some((name, number)) => (name.trim(), Some(number.trim())),
            None => (item, None),
        };
        if let Some(k) = MESSAGE_FLAGS.iter().position(|flag| *flag == name) {
            row[4 + k] = match number {
                None => 1,
                Some(number) => number.parse().ok()?,
            };
        } else if let Some(k) = MESSAGE_OVERRIDES.iter().position(|each| *each == name) {
            let value = hash_token(number?)?;
            row[8 + 4 * k..12 + 4 * k].copy_from_slice(&value.to_le_bytes());
        } else {
            return None;
        }
    }
    Some(row)
}

/// A line the file could not take, or one the game's data says cannot be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// From 1; 0 for the file as a whole.
    pub line: usize,
    /// The line as written, cut to 60 characters.
    pub text: String,
    pub reason: String,
}

impl Problem {
    fn new(line: usize, text: &str, reason: impl Into<String>) -> Problem {
        let text = shown_line(text);
        let text = if text.chars().count() > 60 {
            format!("{}...", text.chars().take(57).collect::<String>())
        } else {
            text.to_string()
        };
        Problem {
            line,
            text,
            reason: reason.into(),
        }
    }

    /// `line 12: bank=abc: its value does not read`.
    pub fn describe(&self) -> String {
        if self.line == 0 {
            self.reason.clone()
        } else {
            format!("line {}: {}: {}", self.line, self.text, self.reason)
        }
    }
}

/// A line as a problem quotes it. A public build's log writes every
/// problem (`save_check`) and must not carry what a player wrote into the
/// file: there a `name=` line's value reads `(not shown)`, and so does the
/// whole of a line that is not one of the save's (no `=`, or a key the save
/// does not know), which could be anything typed; the line's number still
/// says which, and the game's own keys' values (cars, races, counts) are
/// quoted as written. A development build quotes every line.
fn shown_line(text: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if !cfg!(feature = "public") {
        return Cow::Borrowed(text);
    }
    match text.split_once('=').map(|(key, _)| key.trim()) {
        Some("name") => Cow::Borrowed("name=(not shown)"),
        Some(key) if key_known(key) => Cow::Borrowed(text),
        _ => Cow::Borrowed("(not shown)"),
    }
}

/// `car_upgrades::CATEGORY_COUNT`.
pub const PERFORMANCE_COUNT: usize = 9;
/// `car_tuning`: five profiles of 41 bytes, 100 at rest.
pub const TUNING_PROFILES: usize = 5;
pub const TUNING_BYTES: usize = 41;
pub const NEUTRAL_TUNING: [[u8; TUNING_BYTES]; TUNING_PROFILES] =
    [[100; TUNING_BYTES]; TUNING_PROFILES];

/// One car as it was left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarSave {
    /// The car's folder name, `240SX`.
    pub model: String,
    /// Each slot fitted with something other than its stock part, by the
    /// part's database hash.
    pub parts: Vec<(BodySlot, u32)>,
    /// The performance shop's level per category, 0 stock to 3 Extreme.
    pub performance: [u8; PERFORMANCE_COUNT],
    /// The fitted performance parts by id (`car_upgrades::PART_COUNT`),
    /// when they are not the levels' packages.
    pub perf_parts: Option<Vec<u8>>,
    /// The Graphics and Car Specialties shops' parts, as the original's
    /// customisation record keys them: the car slot (63 the base paint, 153
    /// the window tint, 159 the headlight bulb ...) and the part's database
    /// hash. A slot not named wears its stock part.
    pub custom: Vec<(u16, u32)>,
    /// The parts the car owns, by database hash (`0x503D50`): fitting one
    /// again is free.
    pub owned: Vec<u32>,
    /// The performance parts it owns, by id.
    pub owned_perf: Vec<u8>,
    /// The carbon fibre conversions' parts it owns, by car slot (93 the
    /// kit, 96 the trunk) and part (`CARBON FIBRE NONE` or `CARBON
    /// FIBRE`): the original keeps them by category, 85 and 86, so one
    /// conversion bought leaves the other to buy (item 212).
    pub owned_custom: Vec<(u16, u32)>,
    /// Its five tuning profiles (`car_tuning`), Circuit first, as the
    /// original keeps them on the car at `+0x360` (saved at `+0x35C`).
    pub tuning: [[u8; TUNING_BYTES]; TUNING_PROFILES],
    /// The brands its performance parts were bought in, by hash, in the
    /// order bought, `FFFFFFFF` for a part bought with none: the original's
    /// list on the career car (`+0x6E0`, `0x503E10`;
    /// `car_upgrades::record_brands`).
    pub brands: Vec<u32>,
    /// The unique performance parts fitted, by performance index 0 to 9
    /// (the config's flag words, `0x521430`; `car_upgrades::unique_bonuses`).
    pub unique_perf: Vec<u8>,
    /// The status screen's Total Spent On Car (the car record's `+0x7F0`,
    /// the sub-object's word `0xEF`): what every purchase on it has cost
    /// (`bank::spent_on_purchase`), 0 for a car new to its slot
    /// (`0x534950` clears it with the record).
    pub spent: u32,
}

/// Where the car was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resume {
    pub position: [f32; 3],
    /// Radians from +x.
    pub heading: f32,
    /// The stream record the car stood in, which has to be resident before
    /// the car can be put back.
    pub record: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveGame {
    /// The car in use.
    pub current: Option<String>,
    pub cars: Vec<CarSave>,
    pub resume: Option<Resume>,
    /// The bank (`bank`); `None` in a save from before it, which then starts
    /// with `bank::DEV_BANK`.
    pub bank: Option<u32>,
    /// The races entered (the career's `+0x872C`, which each engage counts,
    /// `0x541160`): the status screen's Races Entered and the Win Percent
    /// over it. `None` in a save from before it (2026-12-10), which counts
    /// its races won ([`races_entered`]).
    pub races_entered: Option<u32>,
    /// The career's races won (N4c, `0x541420` marks the event's progress
    /// record done), their name hashes in the order won.
    pub won: Vec<u32>,
    /// The races registered at their results (`0x513390` from `0x54CA60`)
    /// and never posted won: a win forfeited by Restart, kept in its stage's
    /// arrays (`0x541A10` writes no block).
    pub registered: Vec<u32>,
    /// The magazines opened by their task's start (progress `+4` 2,
    /// `0x533BE0`) and not done: the photographer waits for them
    /// (`0x501150`). The task itself is not saved, as the original's.
    pub opened: Vec<u32>,
    /// The special places whose task has started and not ended, their row's
    /// progress entry `+6` 2 (`0x533BE0`; `won`'s 1 is `0x541960`'s at its
    /// end, a cancel leaving it, `0x501640`). The task itself is not saved:
    /// one lost to a relaunch leaves its place listed (`0x527970` lists it
    /// until `+6` 1) and its meeting offering it again.
    pub places_started: Vec<u32>,
    /// The shoots whose first arrival has opened their dialog by itself
    /// (`0x5011C0`: their progress record's `+5` bit 0), their hashes: a
    /// DVD's row made again after a relaunch takes it back
    /// (`objective_progress::feed_rows`), so the dialog opens once a career.
    pub arrived: Vec<u32>,
    /// The career's last list (`+0x71C8`, 64 slots), its events by hash in
    /// slot order: the next rebuild lists each again while it is open
    /// (`0x527D30`), so a race on the maps stays there until won. Empty in
    /// a save from before it (2026-12-10), whose first list is drawn whole.
    pub listed: Vec<u32>,
    /// The reputation each authored stage's races have earned (N21, the
    /// stage block's `+0xE0`; `0x541420` adds a first win's tier, D-Day's
    /// not), by stage; empty for none. The races counted (`+0xE4`) are those
    /// of [`Self::won`] but [`Self::reputation_uncounted`].
    pub reputation: Vec<f32>,
    /// The first wins that called no reputation, by authored stage: the
    /// crib's World Map's (`+0xD27`, `0x541420`), which `+0xE4` does not
    /// count; empty for none.
    pub reputation_uncounted: Vec<u32>,
    /// The sponsor signed at each stage (N37, N21: the stage block's `+0xE8`),
    /// the sponsor's name hash by stage, 0 for none; empty for none.
    pub sponsors: Vec<u32>,
    /// The shops whose first-visit movie has played (item 170, `0x500460`:
    /// their progress record's 5), their name hashes.
    pub shops_seen: Vec<u32>,
    /// The shops found (`0x512FF0`: their progress record's `+4` set on
    /// entering the door's zone with the shop's stage reached), their name
    /// hashes; a shop that must be found first (`+0x51`) shows and opens
    /// its code 1 price lanes only once it is.
    pub shops_found: Vec<u32>,
    /// A U.R.L. tournament under way (N65, `career_tournament`), its rounds'
    /// places, kept across the port's own relaunch for the next round only
    /// (ours: the relaunch restarts the process; the original keeps the race
    /// record in memory, and its save holds none of it, `0x514530`); dropped
    /// at an engage (`0x541160` -> `0x532EA0`) and at the post or the
    /// abandon.
    pub tournament: Option<crate::career_tournament::Tournament>,
    /// The cash pickups collected (N77, O8: the career's flags at `+0x8768`
    /// that `0x528370` sets), by flag index.
    pub pickups: Vec<u8>,
    /// The World Map's legend categories crossed out of the maps, in order
    /// (item 71: the career's 16 bytes at `+0x8869`, one a key type, 0 for
    /// one left out; `world_map::category_hidden`); empty for none, as a new
    /// career has it (`0x5329F3`).
    pub map_hidden: Vec<u8>,
    /// The retained messages (N14, `sms_manager`): the career wire's `0x1409`
    /// bytes, 256 rows of 20 bytes and the count, pending and notification
    /// words; empty for none. The file keeps only the rows in use.
    pub messages: Vec<u8>,
    /// The objective manager's 400 raw bytes (N14, `objective_queue`; the
    /// career wire `2951`); empty for none.
    pub objectives: Vec<u8>,
    /// The career's own cars by slot (`CAREER_SLOT_n`, `0x516480`; kind 4,
    /// owned `+0x7F5`), each its own car: two of one model keep their own
    /// parts (`0x534950` replaces a slot's car whole). The first is D-Day's
    /// first car from the lot (N45). Empty for none, as before D-Day; a save
    /// from before the instances names them (`garage=`), see [`parse`].
    pub garage: Vec<CarSave>,
    /// The garage's car in use, by slot (`+0x8740`, the slot's
    /// `CAREER_SLOT_n` hash; `0x541540`).
    pub garage_car: Option<usize>,
    /// Whether the career's opening has played (`0x86347C`): `Some(false)`
    /// for a new career the Developer's start wrote, whose next start plays
    /// `Scene01`; `None` in a save from before it, started when the file is
    /// there.
    pub started: Option<bool>,
    /// The career's stage as the live career left it (N21, `+0x7AF8`): a
    /// stage whose last requirement was a mission waits for its next gate
    /// (N46), which the replay of what was done runs early. `None` in a
    /// save from before it, which replays.
    pub career_stage: Option<i32>,
    /// The outruns won at each stage (item 160's S13: the stage block's
    /// `+0xDC`, `0x8620F4 + 0x104 stage`, which `0x541320` counts and the
    /// stage's cap reads), by stage; empty for none.
    pub outruns: Vec<i32>,
    /// Stage 0's opening races counted to their third (`0x86347E`, the
    /// career's `+0x873E`, the career block's payload `0xA14F`; its count
    /// and timer are the objective manager's, [`Self::objectives`]). `None`
    /// in a save from before it, which replays its races won for both
    /// (`objective_queue::Manager::replay_opening`).
    pub opening_pending: Option<bool>,
    /// Stage 0's list opened (`0x86347F`, the career's `+0x873F`, the
    /// career block's payload `0xA150`): set by kind 2's line, the first of
    /// D-Day's two calls (`0x53E1BA`); `0x527D30` lists nothing at stage 0
    /// while it is clear. `None` in a save from before it, open once the
    /// career has started.
    pub opening_open: Option<bool>,
    /// D-Day's first-night tutorial (`career_tutorial`, the original's
    /// career `+0x713C`): its state and its two flags, the `tutorial=` line.
    /// `None` in a save from before it (2026-11-11), whose tutorial starts
    /// again before `DDAY_EVENT_A` (run 0251's, held at state 5).
    pub tutorial: Option<[u8; 3]>,
    /// The profile's name (`profile_name`, the PC's `0x83A9E0`, kept beside
    /// the career in its profile at the options block's `+0xDDE`): the
    /// `name=` line, in `career.txt` by use; `None` for none, which the race
    /// screens print as "No Profile". A line `profile_name::from_file`
    /// refuses is counted and left `None`.
    pub name: Option<String>,
}

/// The World Map's legend categories (`world_map::CATEGORY`) as the file
/// names them (`map_hidden=`).
pub const MAP_CATEGORIES: [&str; 14] = [
    "circuit",
    "drag",
    "street_x",
    "drift",
    "sprint",
    "url",
    "suv",
    "graphics_shop",
    "body_shop",
    "performance_shop",
    "car_lot",
    "car_specialties",
    "garage",
    "special_events",
];

/// The career's garage slots (`0x516480`: five, `CAREER_SLOT_0` to `_4`).
pub const GARAGE_SLOTS: usize = 5;

/// The message wire's rows, their size and its whole size.
pub const MESSAGE_ROWS: usize = 256;
pub const MESSAGE_ROW_BYTES: usize = 20;
pub const MESSAGE_WIRE_BYTES: usize = MESSAGE_ROWS * MESSAGE_ROW_BYTES + 9;
/// The objective manager's size.
pub const OBJECTIVE_BYTES: usize = 400;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
        .collect()
}

/// The message wire as the file keeps it: the rows in use (the count is the
/// word at `0x1400`) and the nine header bytes.
fn pack_messages(wire: &[u8]) -> Option<Vec<u8>> {
    if wire.len() != MESSAGE_WIRE_BYTES {
        return None;
    }
    let at = MESSAGE_ROWS * MESSAGE_ROW_BYTES;
    let count = u32::from_le_bytes(wire[at..at + 4].try_into().ok()?) as usize;
    let used = count.min(MESSAGE_ROWS) * MESSAGE_ROW_BYTES;
    let mut out = wire[..used].to_vec();
    out.extend_from_slice(&wire[at..]);
    Some(out)
}

/// The outrun's two messages (`SMS_OUTRUN_VICTORY`, `SMS_OUTRUN_DEFEAT`),
/// by their names' hashes.
pub const OUTRUN_MESSAGES: [u32; 2] = [0xB0A4_BB8D, 0xF25C_4AE6];

/// The rows of `wire` (the whole `0x1409` bytes) holding `OUTRUN_MESSAGES`
/// taken out, the rest moved up and the count lowered; how many went. A
/// restore recounts the pending ones (`0x514E80`).
pub fn purge_outrun_messages(wire: &mut [u8]) -> usize {
    if wire.len() != MESSAGE_WIRE_BYTES {
        return 0;
    }
    let at = MESSAGE_ROWS * MESSAGE_ROW_BYTES;
    let count =
        (u32::from_le_bytes(wire[at..at + 4].try_into().unwrap()) as usize).min(MESSAGE_ROWS);
    let mut kept = 0;
    for row in 0..count {
        let from = row * MESSAGE_ROW_BYTES;
        let hash = u32::from_le_bytes(wire[from..from + 4].try_into().unwrap());
        if OUTRUN_MESSAGES.contains(&hash) {
            continue;
        }
        wire.copy_within(from..from + MESSAGE_ROW_BYTES, kept * MESSAGE_ROW_BYTES);
        kept += 1;
    }
    wire[kept * MESSAGE_ROW_BYTES..count * MESSAGE_ROW_BYTES].fill(0);
    wire[at..at + 4].copy_from_slice(&(kept as u32).to_le_bytes());
    count - kept
}

/// The wire again from [`pack_messages`]'s bytes, `None` if they do not add
/// up to the rows their count names.
fn unpack_messages(packed: &[u8]) -> Option<Vec<u8>> {
    let header = packed.len().checked_sub(9)?;
    let count = u32::from_le_bytes(packed.get(header..header + 4)?.try_into().ok()?) as usize;
    if count > MESSAGE_ROWS || header != count * MESSAGE_ROW_BYTES {
        return None;
    }
    let mut wire = packed[..header].to_vec();
    wire.resize(MESSAGE_ROWS * MESSAGE_ROW_BYTES, 0);
    wire.extend_from_slice(&packed[header..]);
    Some(wire)
}

impl SaveGame {
    pub fn car(&self, model: &str) -> Option<&CarSave> {
        self.cars.iter().find(|car| car.model == model)
    }

    /// Keeps `car`, over what was kept for its model.
    pub fn store(&mut self, car: CarSave) {
        match self.cars.iter_mut().find(|kept| kept.model == car.model) {
            Some(kept) => *kept = car,
            None => self.cars.push(car),
        }
    }

    /// The garage's car in use and its slot: the slot `garage_car` names,
    /// the first without one.
    pub fn garage_in_use(&self) -> Option<(usize, &CarSave)> {
        let slot = self.garage_car.unwrap_or(0);
        self.garage.get(slot).map(|car| (slot, car))
    }

    /// Keeps `car` as the garage's slot `slot`, over what the slot held.
    pub fn keep_garage(&mut self, slot: usize, car: CarSave) {
        if let Some(kept) = self.garage.get_mut(slot) {
            *kept = car;
        }
    }

    /// The races entered (`+0x872C`): the count kept, or in a save from
    /// before it its races won, `wins` as the status screen counts them
    /// (ours: such a save never counted an engage, and its races won were
    /// all entered once at least).
    pub fn races_entered(&self, wins: u32) -> u32 {
        self.races_entered.unwrap_or(wins)
    }

    /// A race engaged (`0x541160`: `+0x872C` one more), counted from
    /// [`Self::races_entered`].
    pub fn count_engage(&mut self, wins: u32) {
        self.races_entered = Some(self.races_entered(wins).saturating_add(1));
    }
}

impl CarSave {
    /// A stock `model`: nothing fitted, owned, bought or tuned.
    pub fn stock(model: &str) -> Self {
        Self {
            model: model.to_string(),
            parts: Vec::new(),
            performance: [0; PERFORMANCE_COUNT],
            perf_parts: None,
            custom: Vec::new(),
            owned: Vec::new(),
            owned_perf: Vec::new(),
            owned_custom: Vec::new(),
            unique_perf: Vec::new(),
            tuning: NEUTRAL_TUNING,
            brands: Vec::new(),
            spent: 0,
        }
    }

    /// What is on the car now: the fitted options' hashes, stock left out.
    pub fn from_fitted(
        model: &str,
        catalogue: &Catalogue,
        fitted: &Fitted,
        performance: [u8; PERFORMANCE_COUNT],
    ) -> Self {
        let parts = BodySlot::ALL
            .into_iter()
            .filter(|slot| fitted.choice[slot.index()] != 0)
            .filter_map(|slot| {
                let option = catalogue.options(slot).get(fitted.choice[slot.index()])?;
                Some((slot, option.hash))
            })
            .collect();
        Self {
            model: model.to_string(),
            parts,
            performance: performance.map(|level| level.min(3)),
            perf_parts: None,
            custom: Vec::new(),
            owned: Vec::new(),
            owned_perf: Vec::new(),
            owned_custom: Vec::new(),
            unique_perf: Vec::new(),
            tuning: NEUTRAL_TUNING,
            brands: Vec::new(),
            spent: 0,
        }
    }

    /// With what its purchases have cost (`+0x7F0`).
    pub fn with_spent(mut self, spent: u32) -> Self {
        self.spent = spent;
        self
    }

    /// With its performance parts' brands, in the order bought.
    pub fn with_brands(mut self, brands: Vec<u32>) -> Self {
        self.brands = brands;
        self
    }

    /// With the performance parts fitted one by one, as ids.
    pub fn with_perf_parts(mut self, parts: Option<Vec<u8>>) -> Self {
        self.perf_parts = parts;
        self
    }

    pub fn with_custom(mut self, custom: Vec<(u16, u32)>) -> Self {
        self.custom = custom;
        self
    }

    pub fn with_unique(mut self, unique_perf: Vec<u8>) -> Self {
        self.unique_perf = unique_perf;
        self
    }

    pub fn with_owned_custom(mut self, owned_custom: Vec<(u16, u32)>) -> Self {
        self.owned_custom = owned_custom;
        self
    }

    pub fn with_owned(mut self, owned: Vec<u32>, owned_perf: Vec<u8>) -> Self {
        self.owned = owned;
        self.owned_perf = owned_perf;
        self
    }

    pub fn with_tuning(mut self, tuning: [[u8; TUNING_BYTES]; TUNING_PROFILES]) -> Self {
        self.tuning = tuning;
        self
    }

    /// The part fitted in a customisation slot, if not the stock one.
    pub fn custom_part(&self, car_slot: u16) -> Option<u32> {
        self.custom
            .iter()
            .find(|(slot, _)| *slot == car_slot)
            .map(|(_, hash)| *hash)
    }

    /// The choice on a car whose catalogue is `catalogue`: each saved part
    /// found by its hash, stock where it is not; and how many were not found.
    pub fn fitted(&self, catalogue: &Catalogue) -> (Fitted, usize) {
        let mut fitted = Fitted::default();
        let mut missing = 0;
        for &(slot, hash) in &self.parts {
            match catalogue
                .options(slot)
                .iter()
                .position(|option| option.hash == hash)
            {
                Some(index) => fitted.choice[slot.index()] = index,
                None => missing += 1,
            }
        }
        (fitted, missing)
    }
}

fn is_model(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric())
}

/// One car's lines under `key` (`car.240SX`, or a garage slot's
/// `garage.0`): its parts and levels always, the rest when it has any.
fn car_lines(out: &mut String, key: &str, car: &CarSave, names: Option<&Names>) {
    let ids = |ids: &[u8]| {
        ids.iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    out.push_str(&format!(
        "{key}.parts={}\n",
        car.parts
            .iter()
            .map(|(slot, hash)| format!("{}:{}", slot.log(), hash_text(*hash, names)))
            .collect::<Vec<_>>()
            .join(",")
    ));
    out.push_str(&format!(
        "{key}.performance={}\n",
        PERFORMANCE_KEYS
            .iter()
            .zip(car.performance)
            .map(|(name, level)| format!("{name}:{level}"))
            .collect::<Vec<_>>()
            .join(",")
    ));
    if let Some(parts) = &car.perf_parts {
        out.push_str(&format!("{key}.perf_parts={}\n", ids(parts)));
    }
    if !car.owned.is_empty() {
        out.push_str(&format!(
            "{key}.owned={}\n",
            hash_list_text(&car.owned, names)
        ));
    }
    if !car.owned_perf.is_empty() {
        out.push_str(&format!("{key}.owned_perf={}\n", ids(&car.owned_perf)));
    }
    if !car.brands.is_empty() {
        out.push_str(&format!(
            "{key}.brands={}\n",
            hash_list_text(&car.brands, names)
        ));
    }
    if !car.unique_perf.is_empty() {
        out.push_str(&format!("{key}.unique={}\n", ids(&car.unique_perf)));
    }
    if car.spent != 0 {
        out.push_str(&format!("{key}.spent={}\n", car.spent));
    }
    for (profile, bytes) in car.tuning.iter().enumerate() {
        if *bytes == [100; TUNING_BYTES] {
            continue;
        }
        let profile_key = TUNING_PROFILE_KEYS[profile];
        for (setting, &byte) in bytes.iter().take(TUNING_SCALARS).enumerate() {
            if byte != 100 {
                out.push_str(&format!(
                    "{key}.tuning.{profile_key}.{}={}\n",
                    TUNING_SETTING_KEYS[setting],
                    i32::from(byte) - 100
                ));
            }
        }
        for curve in 0..2 {
            let points = &bytes[TUNING_SCALARS + curve * TUNING_CURVE_POINTS
                ..TUNING_SCALARS + (curve + 1) * TUNING_CURVE_POINTS];
            if points.iter().any(|&byte| byte != 100) {
                out.push_str(&format!(
                    "{key}.tuning.{profile_key}.{}={}\n",
                    TUNING_SETTING_KEYS[TUNING_SCALARS + curve],
                    points
                        .iter()
                        .map(|&byte| (i32::from(byte) - 100).to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                ));
            }
        }
    }
    if !car.custom.is_empty() {
        out.push_str(&format!(
            "{key}.custom={}\n",
            car.custom
                .iter()
                .map(|(slot, hash)| format!("{slot}:{}", hash_text(*hash, names)))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if !car.owned_custom.is_empty() {
        out.push_str(&format!(
            "{key}.owned_custom={}\n",
            car.owned_custom
                .iter()
                .map(|(slot, hash)| format!("{slot}:{}", hash_text(*hash, names)))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
}

/// Numbered cars in a file of their own (`my_cars`): each car's
/// `<prefix>.<n>.model=` line, then its lines as a garage slot's.
pub fn write_numbered(prefix: &str, cars: &[(usize, &CarSave)], names: Option<&Names>) -> String {
    let mut out = String::new();
    for (number, car) in cars {
        out.push_str(&format!("{prefix}.{number}.model={}\n", car.model));
        car_lines(&mut out, &format!("{prefix}.{number}"), car, names);
    }
    out
}

/// The cars [`write_numbered`] wrote, by number, in the numbers' order: a
/// number whose lines never named a model is left out, a line that does
/// not read skipped.
pub fn parse_numbered(text: &str, prefix: &str) -> Vec<(usize, CarSave)> {
    let mut cars: std::collections::BTreeMap<usize, CarSave> = Default::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some((number, field)) = key
            .trim()
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|rest| rest.split_once('.'))
            .and_then(|(number, field)| Some((number.parse::<usize>().ok()?, field)))
        else {
            continue;
        };
        let value = value.trim();
        let car = cars.entry(number).or_insert_with(|| CarSave::stock(""));
        if field == "model" {
            if is_model(value) {
                car.model = value.to_string();
            }
        } else {
            car_field(car, field, value);
        }
    }
    cars.into_iter()
        .filter(|(_, car)| !car.model.is_empty())
        .collect()
}

/// The file's text, with the names [`set_names`] gave.
pub fn write(save: &SaveGame) -> String {
    write_with(save, names())
}

/// The file's text, hashes named by `names` where it knows them.
pub fn write_with(save: &SaveGame, names: Option<&Names>) -> String {
    let mut out = String::new();
    out.push_str(concat!(
        "# ",
        env!("NFSU2_APP_NAME"),
        " save. Plain text and yours to edit: SAVE_MANUAL.txt beside\n"
    ));
    out.push_str("# this file says what every line means. The game checks the file when a\n");
    out.push_str("# career loads and names any line it cannot use on the main menu.\n");
    out.push_str(&format!("version={VERSION}\n"));
    // The name first after the version, where a hand edit puts it; one the
    // file would refuse is not written.
    if let Some(name) = save
        .name
        .as_deref()
        .and_then(crate::profile_name::from_file)
    {
        out.push_str(&format!("name={name}\n"));
    }
    if let Some(current) = &save.current {
        out.push_str(&format!("current={current}\n"));
    }
    out.push_str("\n# --- Money and progress\n");
    if let Some(bank) = save.bank {
        out.push_str(&format!("bank={bank}\n"));
    }
    if let Some(entered) = save.races_entered {
        out.push_str(&format!("races_entered={entered}\n"));
    }
    if let Some(stage) = save.career_stage {
        out.push_str(&format!("career_stage={stage}\n"));
    }
    if let Some(started) = save.started {
        out.push_str(&format!("career_started={}\n", u8::from(started)));
    }
    if let Some(pending) = save.opening_pending {
        out.push_str(&format!("opening_pending={}\n", u8::from(pending)));
    }
    if let Some(open) = save.opening_open {
        out.push_str(&format!("opening_open={}\n", u8::from(open)));
    }
    if let Some([state, read, mailbox]) = save.tutorial {
        out.push_str(&format!("tutorial={state},{read},{mailbox}\n"));
    }
    if !save.won.is_empty() {
        out.push_str(&format!("won={}\n", hash_list_text(&save.won, names)));
    }
    if !save.registered.is_empty() {
        out.push_str(&format!(
            "registered={}\n",
            hash_list_text(&save.registered, names)
        ));
    }
    if !save.opened.is_empty() {
        out.push_str(&format!("opened={}\n", hash_list_text(&save.opened, names)));
    }
    if !save.places_started.is_empty() {
        out.push_str(&format!(
            "places_started={}\n",
            hash_list_text(&save.places_started, names)
        ));
    }
    if !save.arrived.is_empty() {
        out.push_str(&format!(
            "arrived={}\n",
            hash_list_text(&save.arrived, names)
        ));
    }
    if !save.listed.is_empty() {
        out.push_str(&format!("listed={}\n", hash_list_text(&save.listed, names)));
    }
    if save.reputation.iter().any(|&total| total != 0.0) {
        out.push_str(&format!(
            "reputation={}\n",
            save.reputation
                .iter()
                .map(|total| format!("{total}"))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if save.reputation_uncounted.iter().any(|&races| races != 0) {
        out.push_str(&format!(
            "reputation_uncounted={}\n",
            save.reputation_uncounted
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if save.outruns.iter().any(|&won| won != 0) {
        out.push_str(&format!(
            "outruns={}\n",
            save.outruns
                .iter()
                .map(|won| format!("{won}"))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if save.sponsors.iter().any(|&hash| hash != 0) {
        out.push_str(&format!(
            "sponsors={}\n",
            save.sponsors
                .iter()
                .map(|&hash| if hash == 0 {
                    "none".to_string()
                } else {
                    hash_text(hash, names)
                })
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if !save.shops_seen.is_empty() {
        out.push_str(&format!(
            "shops_seen={}\n",
            hash_list_text(&save.shops_seen, names)
        ));
    }
    if !save.shops_found.is_empty() {
        out.push_str(&format!(
            "shops_found={}\n",
            hash_list_text(&save.shops_found, names)
        ));
    }
    if let Some(tournament) = &save.tournament {
        out.push_str(&format!("tournament={}\n", tournament.text()));
    }
    if !save.pickups.is_empty() {
        out.push_str(&format!(
            "pickups={}\n",
            save.pickups
                .iter()
                .map(|flag| format!("{flag:02X}"))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if !save.map_hidden.is_empty() {
        out.push_str(&format!(
            "map_hidden={}\n",
            save.map_hidden
                .iter()
                .filter_map(|&category| MAP_CATEGORIES.get(usize::from(category)).copied())
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    // A save this port writes holds none of the outrun's messages sent in
    // error (a loaded one was purged, a new one never had them).
    out.push_str("outrun_sms_purged=1\n");
    if let Some(resume) = &save.resume {
        out.push_str("\n# --- Where the car was: x, y, z, heading in degrees, the city's record\n");
        out.push_str(&format!(
            "resume={:.3},{:.3},{:.3},{:.2},{}\n",
            resume.position[0],
            resume.position[1],
            resume.position[2],
            resume.heading.to_degrees(),
            resume.record,
        ));
    }
    if save.messages.len() == MESSAGE_WIRE_BYTES {
        let at = MESSAGE_ROWS * MESSAGE_ROW_BYTES;
        let word =
            |at: usize| u32::from_le_bytes(save.messages[at..at + 4].try_into().unwrap_or([0; 4]));
        let count = (word(at) as usize).min(MESSAGE_ROWS);
        out.push_str("\n# --- Text messages, in the inbox's order\n");
        out.push_str(&format!("messages_pending={}\n", word(at + 4)));
        out.push_str(&format!("messages_envelope={}\n", save.messages[at + 8]));
        for row in save.messages[..count * MESSAGE_ROW_BYTES].chunks_exact(MESSAGE_ROW_BYTES) {
            out.push_str(&format!("message={}\n", message_line(row, names)));
        }
    }
    if save.objectives.len() == OBJECTIVE_BYTES {
        out.push_str("\n# --- The objective manager's state (see the manual before editing)\n");
        out.push_str(&format!("objectives={}\n", hex(&save.objectives)));
    }
    if !save.cars.is_empty() {
        out.push_str("\n# --- Every car driven outside the career, by model\n");
    }
    for car in &save.cars {
        car_lines(&mut out, &format!("car.{}", car.model), car, names);
    }
    if !save.garage.is_empty() || save.garage_car.is_some() {
        out.push_str("\n# --- The career's garage, slot 0 to 4\n");
    }
    if let Some(slot) = save.garage_car {
        out.push_str(&format!("garage_car={slot}\n"));
    }
    for (slot, car) in save.garage.iter().enumerate() {
        out.push_str(&format!("garage.{slot}.model={}\n", car.model));
        car_lines(&mut out, &format!("garage.{slot}"), car, names);
    }
    out
}

/// The customisation slots the original's record has: 170 (`0x802DE8`).
pub const CUSTOM_SLOT_COUNT: u16 = 170;

fn parse_owned(text: &str) -> Option<Vec<u32>> {
    let mut owned = hash_list(text)?;
    owned.sort_unstable();
    owned.dedup();
    Some(owned)
}

/// A car's brand list: hashes in order, repeats and none kept, at most
/// `car_upgrades::CAR_BRANDS` (68).
fn parse_brands(text: &str) -> Option<Vec<u32>> {
    let brands = hash_list(text)?;
    (brands.len() <= 0x44).then_some(brands)
}

fn parse_custom(text: &str) -> Option<Vec<(u16, u32)>> {
    let mut custom = Vec::new();
    for item in text.split(',').filter(|item| !item.trim().is_empty()) {
        let (slot, hash) = item.trim().split_once(':')?;
        let slot = slot
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|&slot| slot < CUSTOM_SLOT_COUNT)?;
        let hash = hash_token(hash)?;
        custom.retain(|(each, _)| *each != slot);
        custom.push((slot, hash));
    }
    Some(custom)
}

/// The most performance part ids a line may name: `car_upgrades::PART_COUNT`.
pub const PERF_PART_COUNT: u8 = 68;

fn parse_perf_parts(text: &str) -> Option<Vec<u8>> {
    let mut ids = text
        .split(',')
        .filter(|item| !item.trim().is_empty())
        .map(|id| {
            id.trim()
                .parse::<u8>()
                .ok()
                .filter(|&id| id < PERF_PART_COUNT)
        })
        .collect::<Option<Vec<u8>>>()?;
    ids.sort_unstable();
    ids.dedup();
    Some(ids)
}

/// A tuning setting's highest byte, 100 its rest (`car_tuning`).
const TUNING_BYTE_MAX: u8 = 200;

/// `profile:82 hex digits`, comma separated; a profile not named is at rest.
fn parse_tuning(text: &str) -> Option<[[u8; TUNING_BYTES]; TUNING_PROFILES]> {
    let mut tuning = NEUTRAL_TUNING;
    for item in text.split(',').filter(|item| !item.trim().is_empty()) {
        let (profile, hex) = item.trim().split_once(':')?;
        let profile = profile
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&profile| profile < TUNING_PROFILES)?;
        let hex = hex.trim();
        if hex.len() != 2 * TUNING_BYTES {
            return None;
        }
        // The game holds a setting's byte at 0 to 200 (`car_tuning`, 100
        // its rest): a byte past it would be written again as a value over
        // 100, which version 2 refuses, so it is refused here, at once.
        for (index, byte) in tuning[profile].iter_mut().enumerate() {
            *byte = u8::from_str_radix(hex.get(2 * index..2 * index + 2)?, 16)
                .ok()
                .filter(|&value| value <= TUNING_BYTE_MAX)?;
        }
    }
    Some(tuning)
}

fn parse_parts(text: &str) -> Option<Vec<(BodySlot, u32)>> {
    let mut parts = Vec::new();
    for item in text.split(',').filter(|item| !item.trim().is_empty()) {
        let (slot, hash) = item.trim().split_once(':')?;
        let slot = BodySlot::from_log(slot.trim())?;
        let hash = hash_token(hash)?;
        if parts.iter().any(|&(kept, _)| kept == slot) {
            return None;
        }
        parts.push((slot, hash));
    }
    (parts.len() <= SLOT_COUNT).then_some(parts)
}

/// Nine levels in the categories' order (version 1), or `name:level` pairs
/// in any order, a category not named stock (version 2).
fn parse_performance(text: &str) -> Option<[u8; PERFORMANCE_COUNT]> {
    let level = |text: &str| text.trim().parse::<u8>().ok().filter(|&level| level <= 3);
    if !text.contains(':') {
        let levels = text.split(',').map(level).collect::<Option<Vec<u8>>>()?;
        return levels.try_into().ok();
    }
    let mut levels = [0u8; PERFORMANCE_COUNT];
    for item in text.split(',').filter(|item| !item.trim().is_empty()) {
        let (name, value) = item.split_once(':')?;
        let at = PERFORMANCE_KEYS
            .iter()
            .position(|key| *key == name.trim())?;
        levels[at] = level(value)?;
    }
    Some(levels)
}

/// One `tuning.<profile>.<setting>` line into its profile's bytes: a
/// setting -100 to 100, a curve's nine points so.
fn parse_tuning_line(
    tuning: &mut [[u8; TUNING_BYTES]; TUNING_PROFILES],
    field: &str,
    value: &str,
) -> Option<()> {
    let (profile, setting) = field.split_once('.')?;
    let profile = TUNING_PROFILE_KEYS.iter().position(|key| *key == profile)?;
    let setting = TUNING_SETTING_KEYS.iter().position(|key| *key == setting)?;
    let byte = |text: &str| -> Option<u8> {
        let value = text.trim().parse::<i32>().ok()?;
        (-100..=100).contains(&value).then(|| (value + 100) as u8)
    };
    if setting < TUNING_SCALARS {
        tuning[profile][setting] = byte(value)?;
    } else {
        let points = value.split(',').map(byte).collect::<Option<Vec<u8>>>()?;
        if points.len() != TUNING_CURVE_POINTS {
            return None;
        }
        let at = TUNING_SCALARS + (setting - TUNING_SCALARS) * TUNING_CURVE_POINTS;
        tuning[profile][at..at + TUNING_CURVE_POINTS].copy_from_slice(&points);
    }
    Some(())
}

fn parse_resume(text: &str) -> Option<Resume> {
    let fields: Vec<&str> = text.split(',').map(str::trim).collect();
    let [x, y, z, heading, record] = fields.as_slice() else {
        return None;
    };
    let number = |field: &str| field.parse::<f32>().ok().filter(|value| value.is_finite());
    Some(Resume {
        position: [number(x)?, number(y)?, number(z)?],
        heading: number(heading)?.to_radians(),
        record: record.parse().ok()?,
    })
}

/// Reads a file's text; the lines left out, unknown or malformed or from
/// another version, are counted. A car's two lines may come in either order.
pub fn parse(text: &str) -> (SaveGame, usize) {
    let (save, problems) = parse_checked(text);
    (save, problems.len())
}

/// Reads a file's text, and every line it left out with why.
pub fn parse_checked(text: &str) -> (SaveGame, Vec<Problem>) {
    // A file saved "UTF-8 with BOM" (older Notepad): the mark is no line's.
    let text = without_bom(text);
    let mut save = SaveGame::default();
    let mut problems: Vec<Problem> = Vec::new();
    // Version 2's message lines, gathered and made the wire at the end.
    let mut message_rows: Vec<[u8; MESSAGE_ROW_BYTES]> = Vec::new();
    let mut messages_pending: Option<u32> = None;
    let mut messages_envelope: Option<u8> = None;
    let mut version_bad = false;
    // Each garage slot's first line, for a slot never given its model.
    let mut slot_lines: std::collections::BTreeMap<usize, usize> = Default::default();
    // The two outrun messages every career race sent until 2026-10-20 (no
    // outrun could be raced before v75), taken out of `messages` once: a
    // retained message is never sent again (`0x514CB0`), so a real outrun's
    // would never have come (ours, mending the port's own error). A save
    // this port writes says it is done (`outrun_sms_purged=1`).
    let mut purged = false;
    let mut version_ok = false;
    // The garage's cars by slot as their lines come, and a save from before
    // the instances' names (`garage=240SX,MIATA`).
    let mut slots: std::collections::BTreeMap<usize, CarSave> = Default::default();
    let mut named: Vec<String> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let number = number + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            problems.push(Problem::new(number, line, "no '=' in it"));
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key == "version" {
            version_ok = value
                .parse::<u32>()
                .ok()
                .is_some_and(|version| (OLDEST_VERSION..=VERSION).contains(&version));
            if !version_ok {
                version_bad = true;
                problems.push(Problem::new(
                    number,
                    line,
                    format!("not a version this game reads ({OLDEST_VERSION} to {VERSION}); nothing after it was read"),
                ));
            }
            continue;
        }
        if !version_ok {
            if !version_bad {
                version_bad = true;
                problems.push(Problem::new(
                    number,
                    line,
                    "before any version= line; nothing until one was read",
                ));
            }
            continue;
        }
        let taken = if key == "name" {
            let name = crate::profile_name::from_file(value);
            if let Some(name) = &name {
                crate::vita_runlog::hide_profile_name(name);
            }
            let ok = name.is_some();
            save.name = name.or(save.name.take());
            ok
        } else if key == "current" {
            let ok = is_model(value);
            if ok {
                save.current = Some(value.to_string());
            }
            ok
        } else if key == "bank" {
            let bank = value.trim().parse::<u32>().ok();
            save.bank = bank.or(save.bank);
            bank.is_some()
        } else if key == "races_entered" {
            let entered = value.parse::<u32>().ok();
            save.races_entered = entered.or(save.races_entered);
            entered.is_some()
        } else if key == "won" {
            let won = hash_list(value);
            if let Some(won) = &won {
                for hash in won {
                    if !save.won.contains(hash) {
                        save.won.push(*hash);
                    }
                }
            }
            won.is_some()
        } else if key == "listed" {
            // In slot order, duplicates kept, as the list holds them.
            let listed = hash_list(value);
            if let Some(listed) = &listed {
                save.listed = listed.clone();
            }
            listed.is_some()
        } else if key == "opened" {
            let opened = hash_list(value);
            if let Some(opened) = &opened {
                for hash in opened {
                    if !save.opened.contains(hash) {
                        save.opened.push(*hash);
                    }
                }
            }
            opened.is_some()
        } else if key == "places_started" {
            let started = hash_list(value);
            if let Some(started) = &started {
                for hash in started {
                    if !save.places_started.contains(hash) {
                        save.places_started.push(*hash);
                    }
                }
            }
            started.is_some()
        } else if key == "arrived" {
            let arrived = hash_list(value);
            if let Some(arrived) = &arrived {
                for hash in arrived {
                    if !save.arrived.contains(hash) {
                        save.arrived.push(*hash);
                    }
                }
            }
            arrived.is_some()
        } else if key == "registered" {
            let registered = hash_list(value);
            if let Some(registered) = &registered {
                for hash in registered {
                    if !save.registered.contains(hash) {
                        save.registered.push(*hash);
                    }
                }
            }
            registered.is_some()
        } else if key == "reputation" {
            let totals = value
                .split(',')
                .map(|total| total.trim().parse::<f32>().ok().filter(|t| t.is_finite()))
                .collect::<Option<Vec<f32>>>();
            if let Some(totals) = &totals {
                save.reputation = totals.clone();
            }
            totals.is_some()
        } else if key == "reputation_uncounted" {
            let races = value
                .split(',')
                .map(|races| races.trim().parse::<u32>().ok())
                .collect::<Option<Vec<u32>>>();
            if let Some(races) = &races {
                save.reputation_uncounted = races.clone();
            }
            races.is_some()
        } else if key == "outruns" {
            let won = value
                .split(',')
                .map(|won| won.trim().parse::<i32>().ok())
                .collect::<Option<Vec<i32>>>();
            if let Some(won) = &won {
                save.outruns = won.clone();
            }
            won.is_some()
        } else if key == "sponsors" {
            let signed = value
                .split(',')
                .map(|item| match item.trim() {
                    "none" | "" => Some(0),
                    item => hash_token(item),
                })
                .collect::<Option<Vec<u32>>>();
            if let Some(signed) = &signed {
                save.sponsors.clone_from(signed);
            }
            signed.is_some()
        } else if key == "shops_seen" {
            let seen = hash_list(value);
            if let Some(seen) = &seen {
                for hash in seen {
                    if !save.shops_seen.contains(hash) {
                        save.shops_seen.push(*hash);
                    }
                }
            }
            seen.is_some()
        } else if key == "tournament" {
            save.tournament = crate::career_tournament::Tournament::parse(value);
            save.tournament.is_some()
        } else if key == "pickups" {
            let flags = value
                .split(',')
                .filter(|item| !item.trim().is_empty())
                .map(|flag| u8::from_str_radix(flag.trim(), 16).ok())
                .collect::<Option<Vec<u8>>>();
            if let Some(flags) = &flags {
                for flag in flags {
                    if !save.pickups.contains(flag) {
                        save.pickups.push(*flag);
                    }
                }
            }
            flags.is_some()
        } else if key == "map_hidden" {
            let hidden = value
                .split(',')
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(|word| {
                    MAP_CATEGORIES
                        .iter()
                        .position(|each| each.eq_ignore_ascii_case(word))
                        .map(|at| at as u8)
                })
                .collect::<Option<Vec<u8>>>();
            if let Some(hidden) = &hidden {
                save.map_hidden.extend(hidden);
                save.map_hidden.sort_unstable();
                save.map_hidden.dedup();
            }
            hidden.is_some()
        } else if key == "shops_found" {
            let found = hash_list(value);
            if let Some(found) = &found {
                for hash in found {
                    if !save.shops_found.contains(hash) {
                        save.shops_found.push(*hash);
                    }
                }
            }
            found.is_some()
        } else if key == "messages" {
            let wire = unhex(value).and_then(|packed| unpack_messages(&packed));
            if let Some(wire) = &wire {
                save.messages.clone_from(wire);
            }
            wire.is_some()
        } else if key == "message" {
            let row = parse_message(value);
            // The table's rows are all there is: one past them is named, not
            // dropped (a hand edit's 257th row read as fine and was lost).
            let room = message_rows.len() < MESSAGE_ROWS;
            if let (Some(row), true) = (row, room) {
                message_rows.push(row);
            }
            row.is_some() && room
        } else if key == "messages_pending" {
            let pending = value.parse::<u32>().ok();
            messages_pending = pending.or(messages_pending);
            pending.is_some()
        } else if key == "messages_envelope" {
            let envelope = value.parse::<u8>().ok();
            messages_envelope = envelope.or(messages_envelope);
            envelope.is_some()
        } else if key == "objectives" {
            let raw = unhex(value).filter(|raw| raw.len() == OBJECTIVE_BYTES);
            if let Some(raw) = &raw {
                save.objectives.clone_from(raw);
            }
            raw.is_some()
        } else if key == "career_stage" {
            let stage = value
                .parse::<i32>()
                .ok()
                .filter(|stage| (0..=6).contains(stage));
            save.career_stage = stage.or(save.career_stage);
            stage.is_some()
        } else if key == "garage" {
            let cars: Vec<&str> = value.split(',').map(str::trim).collect();
            let ok = cars.len() <= GARAGE_SLOTS && cars.iter().all(|car| is_model(car));
            if ok {
                named = cars.into_iter().map(str::to_string).collect();
            }
            ok
        } else if key == "garage_car" {
            let slot = value
                .parse::<usize>()
                .ok()
                .filter(|&slot| slot < GARAGE_SLOTS);
            save.garage_car = slot.or(save.garage_car);
            slot.is_some()
        } else if key == "career_started" {
            let started = match value {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            };
            save.started = started.or(save.started);
            started.is_some()
        } else if key == "outrun_sms_purged" {
            purged = value == "1";
            purged
        } else if key == "opening_pending" {
            let pending = match value {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            };
            save.opening_pending = pending.or(save.opening_pending);
            pending.is_some()
        } else if key == "opening_open" {
            let open = match value {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            };
            save.opening_open = open.or(save.opening_open);
            open.is_some()
        } else if key == "tutorial" {
            let tutorial = tutorial_value(value);
            save.tutorial = tutorial.or(save.tutorial);
            tutorial.is_some()
        } else if let Some(rest) = key.strip_prefix("garage.") {
            match rest
                .split_once('.')
                .and_then(|(slot, field)| Some((slot.parse::<usize>().ok()?, field)))
            {
                Some((slot, field)) if slot < GARAGE_SLOTS => {
                    slot_lines.entry(slot).or_insert(number);
                    let car = slots.entry(slot).or_insert_with(|| CarSave::stock(""));
                    if field == "model" {
                        let ok = is_model(value);
                        if ok {
                            car.model = value.to_string();
                        }
                        ok
                    } else {
                        car_field(car, field, value)
                    }
                }
                _ => false,
            }
        } else if key == "resume" {
            let resume = parse_resume(value);
            save.resume = resume.or(save.resume);
            resume.is_some()
        } else if let Some(rest) = key.strip_prefix("car.") {
            match rest.split_once('.') {
                Some((model, field)) if is_model(model) => {
                    let mut car = save
                        .car(model)
                        .cloned()
                        .unwrap_or_else(|| CarSave::stock(model));
                    let ok = car_field(&mut car, field, value);
                    if ok {
                        save.store(car);
                    }
                    ok
                }
                _ => false,
            }
        } else {
            false
        };
        if !taken {
            problems.push(Problem::new(
                number,
                line,
                if key_known(key) {
                    "its value does not read"
                } else {
                    "not a line the save knows"
                },
            ));
        }
    }
    if !message_rows.is_empty() || messages_pending.is_some() || messages_envelope.is_some() {
        let mut wire = Vec::with_capacity(MESSAGE_WIRE_BYTES);
        for row in &message_rows {
            wire.extend_from_slice(row);
        }
        wire.resize(MESSAGE_ROWS * MESSAGE_ROW_BYTES, 0);
        wire.extend_from_slice(&(message_rows.len() as u32).to_le_bytes());
        wire.extend_from_slice(&messages_pending.unwrap_or(0).to_le_bytes());
        wire.push(messages_envelope.unwrap_or(0));
        save.messages = wire;
    }
    // The garage in slot order; a slot whose lines never named its model is
    // left out and counted. A save from before the instances: each name its
    // model's car as the save kept it (the career then drove the model's
    // record; ours), the one in use the `current=` one.
    if !slots.is_empty() {
        let mut at = Vec::new();
        for (slot, car) in slots {
            if car.model.is_empty() {
                problems.push(Problem::new(
                    slot_lines.get(&slot).copied().unwrap_or(0),
                    &format!("garage.{slot}"),
                    format!("garage slot {slot} has no garage.{slot}.model= line"),
                ));
            } else {
                at.push(slot);
                save.garage.push(car);
            }
        }
        save.garage_car = save
            .garage_car
            .and_then(|slot| at.iter().position(|&kept| kept == slot));
    } else if !named.is_empty() {
        save.garage = named
            .iter()
            .map(|name| {
                save.car(name)
                    .cloned()
                    .unwrap_or_else(|| CarSave::stock(name))
            })
            .collect();
        save.garage_car = save
            .garage_car
            .or_else(|| {
                save.current
                    .as_ref()
                    .and_then(|current| named.iter().position(|name| name == current))
            })
            .or(Some(0));
    }
    if save
        .garage_car
        .is_some_and(|slot| slot >= save.garage.len())
    {
        problems.push(Problem::new(
            line_of(text, "garage_car"),
            &format!("garage_car={}", save.garage_car.unwrap_or(0)),
            format!("the garage has {} car(s), slots from 0", save.garage.len()),
        ));
        save.garage_car = None;
    }
    if !purged {
        purge_outrun_messages(&mut save.messages);
    }
    (save, problems)
}

/// The first line whose key is `key`, from 1; 0 for none.
/// The text without a leading byte order mark.
fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The garage's slot numbers as the file has them, in the order the parse
/// keeps its cars (by slot, those with a `.model` line): the check's keys
/// are the file's, not the parse's compacted ones.
fn garage_slots(text: &str) -> Vec<usize> {
    let mut slots: Vec<usize> = text
        .lines()
        .filter_map(|line| {
            let (key, _) = line.split_once('=')?;
            let rest = key.trim().strip_prefix("garage.")?;
            let (slot, field) = rest.split_once('.')?;
            (field == "model").then(|| slot.parse().ok()).flatten()
        })
        .collect();
    slots.sort_unstable();
    slots.dedup();
    slots
}

/// The token of `key`'s lines whose hash is `hash`, as typed: a list's
/// item, or a part's after its slot (`3:NAME`).
fn typed_token(text: &str, key: &str, hash: u32) -> Option<String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(k, _)| k.trim() == key)
        .flat_map(|(_, value)| value.split(','))
        .flat_map(|item| [item, item.rsplit_once(':').map_or(item, |(_, tail)| tail)])
        .map(str::trim)
        .find(|token| !token.is_empty() && hash_token(token) == Some(hash))
        .map(str::to_string)
}

/// `bytes`, a career's file, with its `name=` line made `name` and every
/// other byte as it was (a comment in another encoding included): replaced
/// where it stands, else put after the `version=` line, else first. The
/// Profile Manager's Save and a profile made of the unnamed career rename
/// the file this way; reading and writing it again dropped every line the
/// check refuses, and a file that was not UTF-8 lost the whole career.
pub fn with_name(bytes: &[u8], name: &str) -> Vec<u8> {
    const BOM: &[u8] = b"\xEF\xBB\xBF";
    let key_of = |line: &[u8]| -> Option<Vec<u8>> {
        let line = line.strip_prefix(BOM).unwrap_or(line);
        let at = line.iter().position(|&b| b == b'=')?;
        Some(line[..at].trim_ascii().to_vec())
    };
    let ending = |line: &[u8]| -> &'static [u8] {
        if line.ends_with(b"\r\n") {
            b"\r\n"
        } else if line.ends_with(b"\n") {
            b"\n"
        } else {
            b""
        }
    };
    let mut lines: Vec<Vec<u8>> = bytes
        .split_inclusive(|&b| b == b'\n')
        .map(<[u8]>::to_vec)
        .collect();
    let newline: &[u8] = match lines.first().map(|line| ending(line)) {
        Some(end) if !end.is_empty() => end,
        _ => b"\n",
    };
    let mut named = format!("name={name}").into_bytes();
    if let Some(at) = lines
        .iter()
        .position(|line| key_of(line).as_deref() == Some(b"name".as_slice()))
    {
        let mut line = if lines[at].starts_with(BOM) {
            BOM.to_vec()
        } else {
            Vec::new()
        };
        line.append(&mut named);
        line.extend_from_slice(ending(&lines[at]));
        lines[at] = line;
    } else if let Some(at) = lines
        .iter()
        .position(|line| key_of(line).as_deref() == Some(b"version".as_slice()))
    {
        if ending(&lines[at]).is_empty() {
            lines[at].extend_from_slice(newline);
        }
        named.extend_from_slice(newline);
        lines.insert(at + 1, named);
    } else {
        // First, the mark (if any) moved onto it.
        named.extend_from_slice(newline);
        if let Some(first) = lines.first_mut() {
            if first.starts_with(BOM) {
                first.drain(..BOM.len());
                named.splice(0..0, BOM.iter().copied());
            }
        }
        lines.insert(0, named);
    }
    lines.concat()
}

fn line_of(text: &str, key: &str) -> usize {
    text.lines()
        .position(|line| line.split_once('=').is_some_and(|(k, _)| k.trim() == key))
        .map_or(0, |at| at + 1)
}

/// What the game's data says a file's values must be.
pub struct Known<'a> {
    /// Whether `CARS/<model>/` is on the card.
    pub model: &'a dyn Fn(&str) -> bool,
    /// The game's names (`save_names`); with none, no hash is checked.
    pub names: Option<&'a Names>,
    /// The records a resume may name (`vita_residency`'s primary ones);
    /// `None` checks none.
    pub records: Option<std::ops::RangeInclusive<usize>>,
}

/// Every problem in a file's text: the lines [`parse_checked`] could not
/// take, then what `known` says cannot be: a car not on the card, a resume
/// past the city's records, a race, sponsor, shop, message or part the
/// game's tables do not name.
pub fn check(text: &str, known: &Known) -> Vec<Problem> {
    let (save, mut problems) = parse_checked(text);
    let mut models: Vec<(String, String)> = Vec::new();
    if let Some(current) = &save.current {
        models.push(("current".into(), current.clone()));
    }
    for car in &save.cars {
        models.push((format!("car.{}.parts", car.model), car.model.clone()));
    }
    let slots = garage_slots(text);
    for (index, car) in save.garage.iter().enumerate() {
        let slot = slots.get(index).copied().unwrap_or(index);
        models.push((format!("garage.{slot}.model"), car.model.clone()));
    }
    for (key, model) in models {
        if !(known.model)(&model) {
            let line = line_of(text, &key);
            problems.push(Problem::new(
                line,
                &format!("{key}={model}"),
                format!("no car {model} in the game's CARS folder"),
            ));
        }
    }
    if let Some(resume) = &save.resume {
        if let Some(records) = &known.records {
            if !records.contains(&resume.record) {
                problems.push(Problem::new(
                    line_of(text, "resume"),
                    "resume",
                    format!(
                        "record {} is not one of the city's, {} to {}",
                        resume.record,
                        records.start(),
                        records.end()
                    ),
                ));
            }
        }
    }
    let Some(names) = known.names else {
        return problems;
    };
    // Only a kind the tables hold any of is checked.
    let has = |kind: Kind| names.has(kind);
    let mut unknown = |key: &str, hash: u32, kinds: &[Kind], what: &str| {
        if !kinds.iter().any(|&kind| has(kind)) {
            return;
        }
        if names.kind(hash).is_some_and(|kind| kinds.contains(&kind)) {
            return;
        }
        // The name as the line has it: a mistyped name has no name of its
        // own to show, only its hash (`s5_street_23`, not `66397B41`).
        let shown = typed_token(text, key, hash).unwrap_or_else(|| hash_text(hash, Some(names)));
        problems.push(Problem::new(
            line_of(text, key),
            &format!("{key}: {shown}"),
            format!("{shown} is not {what} the game knows"),
        ));
    };
    // A race, an objective, or a special place whose task is done (its
    // progress `+6` 1, `0x5419C0`: a magazine's meeting, a unique part's).
    for &hash in &save.won {
        unknown(
            "won",
            hash,
            &[Kind::Event, Kind::Place],
            "a race or mission",
        );
    }
    for &hash in &save.registered {
        unknown("registered", hash, &[Kind::Event], "a race");
    }
    for &hash in &save.places_started {
        unknown("places_started", hash, &[Kind::Place], "a special place");
    }
    for &hash in &save.listed {
        unknown("listed", hash, &[Kind::Event], "a race");
    }
    for &hash in save.sponsors.iter().filter(|&&hash| hash != 0) {
        unknown("sponsors", hash, &[Kind::Sponsor], "a sponsor");
    }
    for &hash in &save.shops_seen {
        unknown("shops_seen", hash, &[Kind::Shop, Kind::Place], "a shop");
    }
    for &hash in &save.shops_found {
        unknown("shops_found", hash, &[Kind::Shop, Kind::Place], "a shop");
    }
    if save.messages.len() == MESSAGE_WIRE_BYTES {
        let at = MESSAGE_ROWS * MESSAGE_ROW_BYTES;
        let count = (u32::from_le_bytes(save.messages[at..at + 4].try_into().unwrap_or([0; 4]))
            as usize)
            .min(MESSAGE_ROWS);
        for row in save.messages[..count * MESSAGE_ROW_BYTES].chunks_exact(MESSAGE_ROW_BYTES) {
            let hash = u32::from_le_bytes(row[0..4].try_into().unwrap_or([0; 4]));
            unknown("message", hash, &[Kind::Message], "a message");
        }
    }
    let cars = save
        .cars
        .iter()
        .map(|car| (format!("car.{}", car.model), car))
        .chain(save.garage.iter().enumerate().map(|(index, car)| {
            let slot = slots.get(index).copied().unwrap_or(index);
            (format!("garage.{slot}"), car)
        }))
        .collect::<Vec<_>>();
    for (key, car) in cars {
        for &(_, hash) in &car.parts {
            unknown(&format!("{key}.parts"), hash, &[Kind::Part], "a part");
        }
        for &hash in &car.owned {
            unknown(&format!("{key}.owned"), hash, &[Kind::Part], "a part");
        }
        for &(_, hash) in &car.custom {
            unknown(&format!("{key}.custom"), hash, &[Kind::Part], "a part");
        }
    }
    problems
}

/// The profile's name a file holds ([`SaveGame::name`]) and how many of
/// its `name=` lines [`parse`] refuses: one above `version=1` (below the
/// file's two comments is still above it), one past another version, a
/// value `profile_name::from_file` refuses. The start logs both in every
/// mode (`profile`), so a hand edit that did not take says so; the other
/// lines are the career's load's to count.
pub fn read_name(text: &str) -> (Option<String>, usize) {
    let lines: String = without_bom(text)
        .lines()
        .filter(|line| {
            line.split_once('=')
                .is_some_and(|(key, _)| matches!(key.trim(), "version" | "name"))
        })
        .flat_map(|line| [line, "\n"])
        .collect();
    let (save, refused) = parse(&lines);
    (save.name, refused)
}

/// One of a car's lines, `field=value`, into `car`; false when it is not
/// one or does not read.
fn car_field(car: &mut CarSave, field: &str, value: &str) -> bool {
    match field {
        "parts" => parse_parts(value).map(|parts| car.parts = parts).is_some(),
        "performance" => parse_performance(value)
            .map(|levels| car.performance = levels)
            .is_some(),
        "perf_parts" => parse_perf_parts(value)
            .map(|ids| car.perf_parts = Some(ids))
            .is_some(),
        "custom" => parse_custom(value)
            .map(|custom| car.custom = custom)
            .is_some(),
        "owned" => parse_owned(value).map(|owned| car.owned = owned).is_some(),
        "owned_custom" => parse_custom(value)
            .map(|owned| car.owned_custom = owned)
            .is_some(),
        "owned_perf" => parse_perf_parts(value)
            .map(|ids| car.owned_perf = ids)
            .is_some(),
        "unique" => parse_perf_parts(value)
            .map(|ids| car.unique_perf = ids.into_iter().filter(|&i| i < 10).collect())
            .is_some(),
        "brands" => parse_brands(value)
            .map(|brands| car.brands = brands)
            .is_some(),
        "spent" => value.parse::<u32>().map(|spent| car.spent = spent).is_ok(),
        "tuning" => parse_tuning(value)
            .map(|tuning| car.tuning = tuning)
            .is_some(),
        _ => match field.strip_prefix("tuning.") {
            Some(line) => parse_tuning_line(&mut car.tuning, line, value).is_some(),
            None => false,
        },
    }
}

/// Whether `field` is one of a car's lines, whatever its value.
fn car_field_known(field: &str) -> bool {
    matches!(
        field,
        "model"
            | "parts"
            | "performance"
            | "perf_parts"
            | "custom"
            | "owned"
            | "owned_custom"
            | "owned_perf"
            | "unique"
            | "brands"
            | "spent"
            | "tuning"
    ) || field.starts_with("tuning.")
}

/// The keys of the file's own lines, whatever their values.
const TOP_KEYS: [&str; 33] = [
    "version",
    "name",
    "current",
    "bank",
    "races_entered",
    "won",
    "opened",
    "places_started",
    "arrived",
    "listed",
    "registered",
    "reputation",
    "reputation_uncounted",
    "outruns",
    "sponsors",
    "shops_seen",
    "shops_found",
    "tournament",
    "pickups",
    "map_hidden",
    "messages",
    "message",
    "messages_pending",
    "messages_envelope",
    "objectives",
    "career_stage",
    "garage",
    "garage_car",
    "career_started",
    "outrun_sms_purged",
    "opening_pending",
    "opening_open",
    "tutorial",
];

/// A `tutorial=` value: the state 0 to 9 and two flags of 0 or 1.
fn tutorial_value(value: &str) -> Option<[u8; 3]> {
    let mut words = value.split(',').map(|word| word.trim().parse::<u8>().ok());
    let state = words.next()??;
    let read = words.next()??;
    let mailbox = words.next()??;
    (words.next().is_none() && state <= 9 && read <= 1 && mailbox <= 1)
        .then_some([state, read, mailbox])
}

fn key_known(key: &str) -> bool {
    TOP_KEYS.contains(&key)
        || key == "resume"
        || key
            .strip_prefix("garage.")
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(_, field)| car_field_known(field))
        || key
            .strip_prefix("car.")
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(_, field)| car_field_known(field))
}

/// When the game saves: Gameplay > Save (`SAVELOAD_SAVEPOINT`, `0x844AD8`
/// and `0x844AD9`), in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Autosave,
    Prompt,
    Off,
}

impl Mode {
    pub fn from_setting(value: f32) -> Mode {
        match value.round() as i32 {
            1 => Mode::Prompt,
            2 => Mode::Off,
            _ => Mode::Autosave,
        }
    }
}

/// A save point: a moment the original calls `0x4A3100` to save the
/// profile (`career_carry::SAVE_POINTS`), and only those. A pause, Quit and
/// a race's start are none: what they leave unsaved rides the runtime's own
/// starts in `career_carry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    /// A shop's door on a change (`0x552C80` `0x41`).
    ShopLeft,
    /// The crib's Return to Explore on a change (`0x4AF360` `0x151`).
    CribLeft,
    /// The crib's Save row (`0x4AF740` `0xC41`): run whatever Gameplay >
    /// Save is (no `0x844AD8` gate).
    CribSave,
    /// The car lot's purchase (`0x4ED8A0`, `0x4ED9E0`, `0x141`).
    CarChanged,
    /// The post-race menu's way out after a race (`0x4F39A0`, `0x441`).
    Raced,
    /// The front end's garage to the test track with My Cars changed
    /// (`0x55E520`, `0x1141`).
    TestTrack,
    /// Quick Race's garage left for its car screen with My Cars changed
    /// (`0x55BDF0` with `0x2042`, `shop_saves`): the car screen follows
    /// whatever the answer.
    Customized,
    /// Customize's car screen left for the main menu with a change latched
    /// (`0x4B22C0` with `0x42`, `shop_saves`).
    CustomizeCars,
    /// A magazine cover's photograph (`0x4B59D0`, `0x523EF0`, `0xCB1`):
    /// mode `0xB0` saves the picture, the profile only after a No or a
    /// failure (`save_flow::Flow::photograph`).
    Photograph,
}

impl Point {
    /// Its call's flags (`career_carry::SAVE_POINTS`): the mode `0x40` or
    /// `0x50` and `MC_Main`'s bits (`save_flow`).
    pub const fn flags(self) -> u32 {
        match self {
            Point::ShopLeft => 0x41,
            Point::CribLeft => 0x151,
            Point::CribSave => 0xC41,
            Point::CarChanged => 0x141,
            Point::Raced => 0x441,
            Point::TestTrack => 0x1141,
            Point::Customized => 0x2042,
            Point::CustomizeCars => 0x42,
            Point::Photograph => crate::save_flow::PHOTOGRAPH,
        }
    }
}

/// What `mode` does at `point`: save, ask, or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Save,
    Ask,
    Nothing,
}

pub fn at(mode: Mode, point: Point) -> Action {
    match (mode, point) {
        (Mode::Autosave, _) => Action::Save,
        (Mode::Prompt, _) => Action::Ask,
        (Mode::Off, _) => Action::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Profile Manager's rename keeps every other byte: a comment not in
    /// UTF-8, a line the check refuses, the line endings; it replaces a
    /// `name=` line where it stands, else goes after `version=`.
    #[test]
    fn a_rename_keeps_every_other_byte() {
        let mut file = b"# my edit \xE9\r\nversion=2\r\nbank=lots\r\nbank=5\r\n".to_vec();
        let named = with_name(&file, "NAME");
        assert_eq!(
            named,
            b"# my edit \xE9\r\nversion=2\r\nname=NAME\r\nbank=lots\r\nbank=5\r\n"
        );
        let again = with_name(&named, "OTHER");
        assert_eq!(
            again,
            b"# my edit \xE9\r\nversion=2\r\nname=OTHER\r\nbank=lots\r\nbank=5\r\n"
        );
        // No version line: first, the byte order mark kept in front.
        file = b"\xEF\xBB\xBFbank=5\n".to_vec();
        assert_eq!(with_name(&file, "A"), b"\xEF\xBB\xBFname=A\nbank=5\n");
        assert_eq!(with_name(b"", "A"), b"name=A\n");
        let (save, problems) = parse_checked(&String::from_utf8_lossy(&again));
        assert_eq!(save.name.as_deref(), Some("OTHER"));
        assert_eq!(
            problems.len(),
            1,
            "the refused line is still there: {problems:?}"
        );
    }

    /// A file saved with a byte order mark reads as without one.
    #[test]
    fn a_byte_order_mark_is_no_line() {
        let text = "\u{feff}# the game's comment\nversion=2\nname=ME\nbank=5\n";
        let (save, problems) = parse_checked(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(save.bank, Some(5));
        assert_eq!(read_name(text).0.as_deref(), Some("ME"));
        let first = "\u{feff}version=2\nbank=5\n";
        assert!(parse_checked(first).1.is_empty());
    }

    /// One `message=` line past the table's rows is named, not dropped.
    #[test]
    fn a_message_row_past_the_table_is_named() {
        let row = message_line(&[1u8; MESSAGE_ROW_BYTES], None);
        assert!(parse_message(&row).is_some(), "{row}");
        let mut text = String::from("version=2\n");
        for _ in 0..=MESSAGE_ROWS {
            text.push_str(&format!("message={row}\n"));
        }
        let (_, problems) = parse_checked(&text);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].line, MESSAGE_ROWS + 2);
    }

    /// A version 1 tuning byte past the game's 200 is refused at once,
    /// rather than written as a value version 2 refuses.
    #[test]
    fn a_tuning_byte_past_200_is_refused() {
        let at_rest = "64".repeat(TUNING_BYTES);
        let over = format!("C9{}", &at_rest[2..]);
        assert!(parse_tuning(&format!("0:{at_rest}")).is_some());
        assert!(parse_tuning(&format!("0:{over}")).is_none());
    }

    /// The check names a mistyped name as typed and a garage key by the
    /// file's own slot.
    #[test]
    fn the_check_names_what_the_file_says() {
        let hash = hash_token("s5_street_23").unwrap();
        assert_eq!(
            typed_token("won=S5_STREET_23, s5_street_23\n", "won", hash).as_deref(),
            Some("s5_street_23")
        );
        let part = hash_token("A_PART").unwrap();
        assert_eq!(
            typed_token("garage.0.parts=3:A_PART\n", "garage.0.parts", part).as_deref(),
            Some("A_PART")
        );
        let text = "version=2\ngarage.1.model=NOPE\n";
        assert_eq!(garage_slots(text), vec![1]);
        let problems = check(
            text,
            &Known {
                model: &|_| false,
                names: None,
                records: None,
            },
        );
        let garage = problems
            .iter()
            .find(|problem| problem.text.starts_with("garage."))
            .expect("the unknown model");
        assert_eq!(
            (garage.line, garage.text.as_str()),
            (2, "garage.1.model=NOPE")
        );
    }

    /// What a problem quotes of a hand-edited file: every line in a
    /// development build; in a public build, whose log writes them, no
    /// name and nothing the save does not know.
    #[test]
    fn a_problem_quotes_no_name_in_a_public_build() {
        let (_, problems) = parse_checked(
            "version=2\nname=Jo Smith\nJo Smith lives here\nowner=Jo Smith\nbank=lots\n",
        );
        let quoted: Vec<&str> = problems.iter().map(|p| p.text.as_str()).collect();
        if cfg!(feature = "public") {
            assert_eq!(
                quoted,
                [
                    "name=(not shown)",
                    "(not shown)",
                    "(not shown)",
                    "bank=lots"
                ]
            );
        } else {
            assert_eq!(
                quoted,
                [
                    "name=Jo Smith",
                    "Jo Smith lives here",
                    "owner=Jo Smith",
                    "bank=lots"
                ]
            );
        }
        assert_eq!(
            problems.iter().map(|p| p.line).collect::<Vec<_>>(),
            [2, 3, 4, 5]
        );
    }

    /// The outrun's two messages the port sent in error go at the first
    /// load, once: the rows after them move up and the count falls; a save
    /// already purged keeps a later outrun message.
    #[test]
    fn the_outrun_messages_are_purged_once() {
        let row = |hash: u32| {
            let mut bytes = hash.to_le_bytes().to_vec();
            bytes.extend_from_slice(&[0; MESSAGE_ROW_BYTES - 4]);
            bytes
        };
        // The device's career.txt: 0x9C589393, 0xF833E789, then defeat.
        let mut packed = Vec::new();
        for hash in [0x9C58_9393, 0xF833_E789, 0xF25C_4AE6] {
            packed.extend(row(hash));
        }
        packed.extend_from_slice(&3u32.to_le_bytes());
        packed.extend_from_slice(&3u32.to_le_bytes());
        packed.push(1);
        let text = format!("version={VERSION}\nmessages={}\n", hex(&packed));
        let (save, refused) = parse(&text);
        assert_eq!(refused, 0);
        let at = MESSAGE_ROWS * MESSAGE_ROW_BYTES;
        let count = |wire: &[u8]| u32::from_le_bytes(wire[at..at + 4].try_into().unwrap());
        assert_eq!(count(&save.messages), 2);
        assert_eq!(&save.messages[..4], &0x9C58_9393u32.to_le_bytes());
        assert_eq!(&save.messages[20..24], &0xF833_E789u32.to_le_bytes());
        assert!(save.messages[40..60].iter().all(|&b| b == 0));
        // Written, and read again: purged, so a later victory stays.
        let mut later = save.clone();
        later.messages[40..44].copy_from_slice(&0xB0A4_BB8Du32.to_le_bytes());
        later.messages[at..at + 4].copy_from_slice(&3u32.to_le_bytes());
        let text = write(&later);
        assert!(text.contains("outrun_sms_purged=1\n"));
        let (back, _) = parse(&text);
        assert_eq!(count(&back.messages), 3);
    }

    /// The stages' reputation survives the file.
    #[test]
    fn the_stages_reputation_round_trips() {
        let save = SaveGame {
            reputation: vec![0.0, 0.0, 300.0, 166.5],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("reputation=0,0,300,166.5"), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!((back.reputation, refused), (save.reputation, 0));
        assert!(!write(&SaveGame::default()).contains("reputation"));
    }

    /// The outruns won, by stage, survive the file.
    #[test]
    fn the_outruns_won_round_trip() {
        let save = SaveGame {
            outruns: vec![0, 3, 1],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("outruns=0,3,1"), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!((back.outruns, refused), (save.outruns, 0));
        assert!(!write(&SaveGame::default()).contains("outruns"));
    }

    /// Stage 0's opening flag survives the file, clear or set; an older save
    /// has none, and a value it does not know is refused.
    #[test]
    fn the_opening_flag_round_trips() {
        for pending in [false, true] {
            let save = SaveGame {
                opening_pending: Some(pending),
                ..SaveGame::default()
            };
            let text = write(&save);
            assert!(
                text.contains(&format!("opening_pending={}\n", u8::from(pending))),
                "{text}"
            );
            let (back, refused) = parse(&text);
            assert_eq!((back.opening_pending, refused), (Some(pending), 0));
        }
        assert!(!write(&SaveGame::default()).contains("opening_pending"));
        // Stage 0's list opened by kind 2 (`0x86347F`), alike.
        for open in [false, true] {
            let save = SaveGame {
                opening_open: Some(open),
                ..SaveGame::default()
            };
            let (back, refused) = parse(&write(&save));
            assert_eq!((back.opening_open, refused), (Some(open), 0));
        }
        assert!(!write(&SaveGame::default()).contains("opening_open"));
        // D-Day's tutorial: its state and flags kept, a wrong one refused.
        let saved = SaveGame {
            tutorial: Some([5, 1, 0]),
            ..SaveGame::default()
        };
        let text = write(&saved);
        assert!(text.contains("tutorial=5,1,0\n"), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!((back.tutorial, refused), (Some([5, 1, 0]), 0));
        assert!(!write(&SaveGame::default()).contains("tutorial"));
        for bad in ["10,0,0", "5,2,0", "5,1", "5,1,0,0", "x,0,0"] {
            let (bad, refused) = parse(&format!("version={VERSION}\ntutorial={bad}\n"));
            assert_eq!((bad.tutorial, refused), (None, 1));
        }
        let (bad, refused) = parse(&format!("version={VERSION}\nopening_pending=2\n"));
        assert_eq!((bad.opening_pending, refused), (None, 1));
    }

    /// The sponsors signed, by stage, survive the file.
    #[test]
    fn the_signed_sponsors_round_trip() {
        let save = SaveGame {
            sponsors: vec![0, 0, 0x1672_6F4F],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("sponsors=none,none,16726F4F"), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!((back.sponsors, refused), (save.sponsors, 0));
        assert!(!write(&SaveGame::default()).contains("sponsors"));
    }

    /// The career's won races survive the file, in order, once each.
    #[test]
    fn the_won_races_round_trip() {
        let save = SaveGame {
            won: vec![0x4183_7A87, 0x8066_BFB8],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("won=41837A87,8066BFB8"), "{text}");
        let (back, refused) = parse(&format!(
            "{text}won=41837A87,0000ABCD
"
        ));
        assert_eq!(refused, 0);
        assert_eq!(back.won, vec![0x4183_7A87, 0x8066_BFB8, 0x0000_ABCD]);
    }

    /// The races registered and not posted survive the file, once each; a
    /// save without the line has none; a hash may be in both lists.
    #[test]
    fn the_registered_races_round_trip() {
        assert!(parse("won=41837A87\n").0.registered.is_empty());
        let save = SaveGame {
            won: vec![0x4183_7A87],
            registered: vec![0x8066_BFB8, 0x4183_7A87],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("registered=8066BFB8,41837A87"), "{text}");
        let (back, refused) = parse(&format!("{text}registered=8066BFB8\n"));
        assert_eq!(refused, 0);
        assert_eq!(back.registered, vec![0x8066_BFB8, 0x4183_7A87]);
        assert_eq!(back.won, vec![0x4183_7A87]);
    }

    /// The career's last list survives the file in its order, duplicates
    /// and all; an old save has none.
    #[test]
    fn the_last_list_round_trips() {
        assert!(parse("won=41837A87\n").0.listed.is_empty());
        let save = SaveGame {
            listed: vec![0x1234_ABCD, 0x0000_0007, 0x1234_ABCD],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("listed=1234ABCD,00000007,1234ABCD"), "{text}");
        assert_eq!(parse(&text).0.listed, save.listed);
    }

    /// The opened magazines survive the file, once each; an old save has
    /// none.
    #[test]
    fn the_opened_magazines_round_trip() {
        assert!(parse("won=41837A87\n").0.opened.is_empty());
        let save = SaveGame {
            opened: vec![0x1234_ABCD, 0x0000_0007],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("opened=1234ABCD,00000007"), "{text}");
        let (back, refused) = parse(&format!("{text}opened=00000007\n"));
        assert_eq!(refused, 0);
        assert_eq!(back.opened, vec![0x1234_ABCD, 0x0000_0007]);
        let started = SaveGame {
            places_started: vec![0x0000_0009],
            ..SaveGame::default()
        };
        let text = write(&started);
        assert!(text.contains("places_started=00000009"), "{text}");
        assert_eq!(parse(&text).0.places_started, vec![0x0000_0009]);
    }

    /// The shoots arrived at survive the file, once each.
    #[test]
    fn the_arrived_shoots_round_trip() {
        assert!(parse("won=41837A87\n").0.arrived.is_empty());
        let save = SaveGame {
            arrived: vec![0x1234_ABCD, 0x0000_0007],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("arrived=1234ABCD,00000007"), "{text}");
        let (back, refused) = parse(&format!("{text}arrived=00000007\n"));
        assert_eq!(refused, 0);
        assert_eq!(back.arrived, vec![0x1234_ABCD, 0x0000_0007]);
    }

    /// The shops whose movie has played survive the file, once each.
    #[test]
    fn the_shops_seen_round_trip() {
        let save = SaveGame {
            shops_seen: vec![0xEC17_D618, 0x5544_A00F],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("shops_seen=EC17D618,5544A00F"), "{text}");
        let (back, refused) = parse(&format!("{text}shops_seen=EC17D618\n"));
        assert_eq!(refused, 0);
        assert_eq!(back.shops_seen, save.shops_seen);
    }

    /// The pickups collected survive the file.
    #[test]
    fn the_pickups_round_trip() {
        let save = SaveGame {
            pickups: vec![0x3A, 0x01],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("pickups=3A,01"), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!(refused, 0);
        assert_eq!(back.pickups, save.pickups);
    }

    /// The legend's categories left out survive the file by name, in any
    /// order typed; none is no line, and an unknown one refuses it.
    #[test]
    fn the_maps_filter_round_trips() {
        let save = SaveGame {
            map_hidden: vec![0, 13],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("map_hidden=circuit,special_events"), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!((back.map_hidden, refused), (vec![0, 13], 0));
        assert!(!write(&SaveGame::default()).contains("map_hidden"));
        let (typed, refused) = parse("version=2\nmap_hidden=Garage, drag,garage\n");
        assert_eq!((typed.map_hidden, refused), (vec![1, 12], 0));
        let (wrong, refused) = parse("version=2\nmap_hidden=drag,shops\n");
        assert_eq!((wrong.map_hidden, refused), (Vec::new(), 1));
    }

    /// The races entered (`+0x872C`) survive the file; a save from before
    /// the line counts its races won, and each engage one more from there
    /// (`0x541160`); a value that is not a count is refused.
    #[test]
    fn the_races_entered_round_trip_and_count_engages() {
        let mut save = SaveGame::default();
        assert!(!write(&save).contains("races_entered"));
        assert_eq!(save.races_entered(7), 7);
        save.count_engage(7);
        assert_eq!(save.races_entered, Some(8));
        save.count_engage(30);
        assert_eq!(save.races_entered(30), 9);
        let text = write(&save);
        assert!(text.contains("races_entered=9\n"), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!((back.races_entered, refused), (Some(9), 0));
        let (old, refused) = parse("version=2\nbank=300\n");
        assert_eq!((old.races_entered, refused), (None, 0));
        let (bad, refused) = parse("version=2\nraces_entered=-1\n");
        assert_eq!((bad.races_entered, refused), (None, 1));
    }

    /// Each car's Total Spent On Car (`+0x7F0`) survives the file, a
    /// garage slot's and a Developer car's; none is written for 0, which a
    /// save from before the line reads.
    #[test]
    fn the_spent_on_each_car_round_trips() {
        let mut save = SaveGame {
            garage: vec![CarSave::stock("MIATA").with_spent(99_075)],
            garage_car: Some(0),
            ..SaveGame::default()
        };
        save.store(CarSave::stock("240SX").with_spent(1_500));
        save.store(CarSave::stock("RX8"));
        let text = write(&save);
        assert!(text.contains("garage.0.spent=99075\n"), "{text}");
        assert!(text.contains("car.240SX.spent=1500\n"), "{text}");
        assert!(!text.contains("car.RX8.spent"), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!(refused, 0);
        assert_eq!(back.garage[0].spent, 99_075);
        assert_eq!(back.car("240SX").map(|car| car.spent), Some(1_500));
        assert_eq!(back.car("RX8").map(|car| car.spent), Some(0));
        let (bad, refused) = parse("version=2\ncar.RX8.spent=lots\n");
        assert_eq!(refused, 1);
        assert_eq!(bad.car("RX8").map(|car| car.spent), None);
    }

    /// The shops found survive the file, once each, apart from the seen.
    #[test]
    fn the_shops_found_round_trip() {
        let save = SaveGame {
            shops_found: vec![0x5544_A00F, 0x0102_0304],
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("shops_found=5544A00F,01020304"), "{text}");
        let (back, refused) = parse(&format!("{text}shops_found=01020304\n"));
        assert_eq!(refused, 0);
        assert_eq!(back.shops_found, save.shops_found);
        assert!(back.shops_seen.is_empty());
    }

    /// The retained messages and the objective manager survive the file: the
    /// messages as the rows in use, the manager whole; a count that does not
    /// match the rows, or a manager of the wrong size, is refused.
    #[test]
    fn the_messages_and_objectives_round_trip() {
        let mut wire = vec![0u8; MESSAGE_WIRE_BYTES];
        // Two rows, the count 2, the pending 1 and a notification.
        wire[0..4].copy_from_slice(&0x1111_2222u32.to_le_bytes());
        wire[20..24].copy_from_slice(&0x3333_4444u32.to_le_bytes());
        wire[24] = 1;
        let at = MESSAGE_ROWS * MESSAGE_ROW_BYTES;
        wire[at..at + 4].copy_from_slice(&2u32.to_le_bytes());
        wire[at + 4..at + 8].copy_from_slice(&1u32.to_le_bytes());
        wire[at + 8] = 1;
        let objectives: Vec<u8> = (0..OBJECTIVE_BYTES).map(|i| i as u8).collect();
        let save = SaveGame {
            messages: wire.clone(),
            objectives: objectives.clone(),
            ..SaveGame::default()
        };
        let text = write(&save);
        // One line a message in use, and the header's two counts.
        assert_eq!(text.matches("\nmessage=").count(), 2, "{text}");
        assert!(
            text.contains("messages_pending=1\nmessages_envelope=1\n"),
            "{text}"
        );
        let (back, refused) = parse(&text);
        assert_eq!(refused, 0);
        assert_eq!(back.messages, wire);
        assert_eq!(back.objectives, objectives);
        // None at all writes nothing.
        let empty = write(&SaveGame::default());
        assert!(!empty.contains("messages=") && !empty.contains("objectives="));
        // A count that disagrees with the rows, a short manager, bad hex.
        let (bad, refused) = parse(&format!(
            "version={VERSION}
messages=00000000000000000000
objectives=00
messages=zz
"
        ));
        assert_eq!(refused, 3);
        assert!(bad.messages.is_empty() && bad.objectives.is_empty());
        // A full buffer packs whole.
        let mut full = vec![0u8; MESSAGE_WIRE_BYTES];
        full[at..at + 4].copy_from_slice(&256u32.to_le_bytes());
        assert_eq!(pack_messages(&full).unwrap().len(), MESSAGE_WIRE_BYTES);
        assert_eq!(
            unpack_messages(&pack_messages(&full).unwrap()).unwrap(),
            full
        );
    }

    /// The career's garage survives the file: each slot its own car, two
    /// of one model with their own parts, and the slot in use; the career's
    /// stage and its opening flag too. A bad slot or model refuses its line.
    #[test]
    fn the_garage_round_trips() {
        let mut modded = CarSave::stock("MIATA");
        modded.custom = vec![(63, 0x1234_ABCD)];
        modded.owned = vec![0xDEAD_BEEF];
        modded.performance = [1, 2, 3, 0, 0, 0, 0, 0, 1];
        modded.tuning[2][5] = 7;
        let save = SaveGame {
            garage: vec![
                modded.clone(),
                CarSave::stock("MIATA"),
                CarSave::stock("240SX"),
            ],
            garage_car: Some(1),
            started: Some(false),
            career_stage: Some(3),
            ..SaveGame::default()
        };
        let text = write(&save);
        assert!(text.contains("garage_car=1\n"), "{text}");
        assert!(text.contains("garage.1.model=MIATA\n"), "{text}");
        assert!(text.contains("garage.0.custom=63:1234ABCD\n"), "{text}");
        assert!(text.contains("career_started=0\n"), "{text}");
        assert!(!text.contains("garage="), "{text}");
        let (back, refused) = parse(&text);
        assert_eq!(refused, 0, "{text}");
        assert_eq!(back.garage, save.garage);
        assert_eq!(back.garage_car, Some(1));
        assert_eq!(back.started, Some(false));
        assert_eq!(back.career_stage, Some(3));
        assert_eq!(back.garage_in_use().map(|(slot, _)| slot), Some(1));
        // The Developer's cars are another list: a garage car is not one.
        assert!(back.cars.is_empty());
        let empty = write(&SaveGame::default());
        assert!(!empty.contains("garage") && !empty.contains("career_started"));
        // A sixth slot, a bad model, a slot in use past the cars.
        let (bad, refused) = parse(
            "version=1\ngarage.5.model=MIATA\ngarage.0.model=MIA TA\n\
             garage.0.model=240SX\ngarage_car=3\ncareer_started=2\n",
        );
        assert_eq!(refused, 3);
        assert_eq!(bad.garage, vec![CarSave::stock("240SX")]);
        assert_eq!((bad.garage_car, bad.started), (None, None));
        // A slot whose model never came is left out; the others close up.
        let (gap, refused) = parse(
            "version=1\ngarage_car=2\ngarage.0.model=CIVIC\n\
             garage.1.performance=0,0,0,0,0,0,0,0,0\ngarage.2.model=RX8\n",
        );
        assert_eq!(refused, 1);
        assert_eq!(
            gap.garage,
            vec![CarSave::stock("CIVIC"), CarSave::stock("RX8")]
        );
        assert_eq!(gap.garage_car, Some(1));
        // The career's live stage, 0 to 6.
        let (bad, refused) = parse("version=1\ncareer_stage=7\n");
        assert_eq!((bad.career_stage, refused), (None, 1));
    }

    /// A save from before the instances still loads: its `garage=` names
    /// become the garage's cars, each the model's car as the save kept it
    /// (stock without one), the one in use the `current=` one; its
    /// Developer cars stay as they were.
    #[test]
    fn a_save_from_before_the_instances_loads() {
        let (old, refused) = parse(
            "version=1\ncurrent=240SX\ngarage=MIATA,240SX\n\
             car.240SX.parts=\ncar.240SX.performance=0,0,3,0,0,0,0,0,0\n\
             car.240SX.owned=0000ABCD\ncar.RX8.parts=\n\
             car.RX8.performance=0,0,0,0,0,0,0,0,0\n",
        );
        assert_eq!(refused, 0);
        assert_eq!(old.cars.len(), 2);
        assert_eq!(old.garage.len(), 2);
        assert_eq!(old.garage[0], CarSave::stock("MIATA"));
        assert_eq!(old.garage[1], *old.car("240SX").unwrap());
        assert_eq!(old.garage_car, Some(1));
        // Written again, it is the new form, and reads back the same.
        let (again, refused) = parse(&write(&old));
        assert_eq!(refused, 0);
        assert_eq!((again.garage, again.garage_car), (old.garage, Some(1)));
        // A save with no garage reads as before; a bad name refuses.
        let (none, refused) = parse("version=1\ncurrent=240SX\n");
        assert_eq!(refused, 0);
        assert!(none.garage.is_empty() && none.garage_car.is_none());
        let (bad, refused) = parse("version=1\ngarage=240SX,\n");
        assert_eq!(refused, 1);
        assert!(bad.garage.is_empty());
        // A current car outside the old garage: its first car is in use.
        let (other, _) = parse("version=1\ncurrent=RX8\ngarage=MIATA\n");
        assert_eq!(other.garage_car, Some(0));
    }

    /// The bank and each car's owned parts survive the file; a bank that is
    /// not a number is refused.
    #[test]
    fn the_bank_and_the_owned_parts_round_trip() {
        let mut save = SaveGame {
            bank: Some(123_456_789),
            ..SaveGame::default()
        };
        save.store(
            CarSave::from_fitted(
                "240SX",
                &Catalogue::default(),
                &Fitted::default(),
                [0; PERFORMANCE_COUNT],
            )
            .with_owned(vec![0xDEAD_BEEF, 0x0000_0001], vec![3, 17])
            .with_owned_custom(vec![(96, 0x5CA4_321C), (93, 0xC8D3_13AC)])
            .with_brands(vec![0x7A1F_0F1D, 0xFFFF_FFFF, 0x7A1F_0F1D]),
        );
        save.cars[0].unique_perf = vec![0, 4];
        let (back, refused) = parse(&write(&save));
        assert_eq!(refused, 0);
        assert_eq!(back.bank, Some(123_456_789));
        let car = back.car("240SX").expect("the car");
        assert_eq!(car.owned, vec![0x0000_0001, 0xDEAD_BEEF]);
        assert_eq!(car.owned_perf, vec![3, 17]);
        // The conversions owned by slot: the trunk's bought, the kit's
        // NONE (item 212).
        assert_eq!(car.owned_custom, vec![(96, 0x5CA4_321C), (93, 0xC8D3_13AC)]);
        assert_eq!(car.unique_perf, vec![0, 4]);
        // The brands in the order bought, none and repeats kept.
        assert_eq!(car.brands, vec![0x7A1F_0F1D, 0xFFFF_FFFF, 0x7A1F_0F1D]);
        let (none, refused) = parse("version=1\nbank=lots\n");
        assert_eq!((none.bank, refused), (None, 1));
    }

    /// The Graphics and Specialties shops' slots survive the file: the paint
    /// at 63 and the tint at 153, by hash; a slot out of range is refused.
    #[test]
    fn the_custom_slots_round_trip() {
        let mut save = SaveGame::default();
        save.store(
            CarSave::from_fitted(
                "240SX",
                &Catalogue::default(),
                &Fitted::default(),
                [0; PERFORMANCE_COUNT],
            )
            .with_custom(vec![(63, 0x1234_ABCD), (153, 0x0000_00FF)]),
        );
        let (back, refused) = parse(&write(&save));
        assert_eq!(refused, 0);
        let car = back.car("240SX").expect("the car");
        assert_eq!(car.custom_part(63), Some(0x1234_ABCD));
        assert_eq!(car.custom_part(153), Some(0xFF));
        assert_eq!(car.custom_part(159), None);
        let (_, refused) = parse(
            "version=1
car.240SX.custom=400:00000001
",
        );
        assert_eq!(refused, 1);
    }
    use crate::car_body::BodyOption;

    fn option(label: &str, hash: u32) -> BodyOption {
        BodyOption {
            label: label.to_string(),
            label_hash: None,
            hash,
            level: u8::from(label != "STOCK"),
            pieces: Vec::new(),
            solid: None,
            folder: None,
            texture_name: None,
            split: None,
            carbon: false,
            unpaintable: false,
        }
    }

    fn catalogue() -> Catalogue {
        let mut catalogue = Catalogue::default();
        catalogue.slots[BodySlot::FrontBumper.index()] = vec![
            option("STOCK", 0x100),
            option("SNYPER", 0x101),
            option("RAPTOR", 0x102),
        ];
        catalogue.slots[BodySlot::Hood.index()] =
            vec![option("STOCK", 0x200), option("GATO", 0x201)];
        catalogue
    }

    /// A car's parts go out as hashes and come back as the same choice, in
    /// a catalogue listed in another order, and a part the car no longer
    /// lists falls back to stock and is counted.
    #[test]
    fn a_car_round_trips_by_its_parts_hashes() {
        let catalogue = catalogue();
        let mut fitted = Fitted::default();
        fitted.choice[BodySlot::FrontBumper.index()] = 2;
        fitted.choice[BodySlot::Hood.index()] = 1;
        let mut save = SaveGame {
            current: Some("MIATA".to_string()),
            resume: Some(Resume {
                position: [-468.65, 620.42, 20.81],
                heading: 93.3f32.to_radians(),
                record: 75,
            }),
            ..SaveGame::default()
        };
        save.store(CarSave::from_fitted(
            "MIATA",
            &catalogue,
            &fitted,
            [0, 3, 0, 2, 0, 0, 0, 1, 0],
        ));
        let mut tuning = NEUTRAL_TUNING;
        tuning[1][9] = 174;
        tuning[1][40] = 0;
        save.store(
            CarSave::from_fitted(
                "240SX",
                &catalogue,
                &Fitted::default(),
                [0, 0, 0, 2, 0, 0, 0, 0, 0],
            )
            .with_perf_parts(Some(vec![16, 19]))
            .with_tuning(tuning),
        );
        let text = write(&save);
        let (back, refused) = parse(&text);
        assert_eq!(refused, 0, "{text}");
        assert_eq!(back.current, save.current);
        assert_eq!(back.cars, save.cars);
        assert_eq!(back.car("240SX").unwrap().perf_parts, Some(vec![16, 19]));
        // Only the Drag profile is written, a line a setting off rest, and
        // it comes back whole.
        assert!(text.contains("car.240SX.tuning.drag."), "{text}");
        assert!(
            !text.contains("tuning.circuit") && !text.contains("tuning="),
            "{text}"
        );
        assert_eq!(back.car("240SX").unwrap().tuning, tuning);
        assert_eq!(back.car("MIATA").unwrap().tuning, NEUTRAL_TUNING);
        let (short, refused) = parse("version=1\ncar.MIATA.tuning=0:6464\n");
        assert_eq!((short.cars.len(), refused), (0, 1));
        assert_eq!(back.car("MIATA").unwrap().perf_parts, None);
        let resume = back.resume.expect("resume");
        assert!((resume.position[0] + 468.65).abs() < 1e-3 && resume.record == 75);
        assert!((resume.heading - save.resume.unwrap().heading).abs() < 1e-3);

        let miata = back.car("MIATA").expect("the Miata");
        assert_eq!(
            miata.parts,
            vec![(BodySlot::FrontBumper, 0x102), (BodySlot::Hood, 0x201)]
        );
        let (again, missing) = miata.fitted(&catalogue);
        assert_eq!((again, missing), (fitted, 0));
        // The Body shop lists the bumpers in another order: the same part.
        let mut reordered = catalogue.clone();
        reordered.slots[BodySlot::FrontBumper.index()].swap(1, 2);
        assert_eq!(
            miata.fitted(&reordered).0.choice[BodySlot::FrontBumper.index()],
            1
        );
        // And one that is gone falls back to stock.
        reordered.slots[BodySlot::Hood.index()].truncate(1);
        let (partial, missing) = miata.fitted(&reordered);
        assert_eq!((partial.choice[BodySlot::Hood.index()], missing), (0, 1));
    }

    #[test]
    fn a_line_it_does_not_know_is_left_out_and_counted() {
        let (save, refused) = parse(
            "version=1\ncurrent=240SX\ncar.MIATA.parts=front:102,front:103\n\
             car.MIATA.performance=0,1,2\ncar.MIATA.colour=red\nresume=1,2,3\n\
             car.MIATA.performance=0,0,0,4,0,0,0,0,0\nhello\n",
        );
        assert_eq!(refused, 6);
        assert_eq!(save.current.as_deref(), Some("240SX"));
        assert!(save.cars.is_empty() && save.resume.is_none());
        let (other, refused) = parse("version=3\ncurrent=240SX\n");
        assert_eq!((other.current, refused), (None, 1));
    }

    /// The profile's name (`profile_name`): its line right after the
    /// version, back as it went; a save from before it has none, and a line
    /// the file refuses (empty, a space, too long, `%`) is counted and
    /// leaves none, or the good one before it.
    #[test]
    fn the_profile_name_round_trips() {
        let save = SaveGame {
            name: Some("Player".to_string()),
            bank: Some(300),
            ..SaveGame::default()
        };
        let text = write(&save);
        let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(lines[..2], ["version=2", "name=Player"], "{text}");
        let (back, refused) = parse(&text);
        assert_eq!((back, refused), (save.clone(), 0));
        let long = SaveGame {
            name: Some("ABCDEFGHIJKLMNO".to_string()),
            ..SaveGame::default()
        };
        assert_eq!(parse(&write(&long)), (long, 0));
        // A save from before the line: no name, nothing refused.
        let (old, refused) = parse("version=1\ncurrent=240SX\nbank=300\n");
        assert_eq!((old.name.as_deref(), refused), (None, 0));
        assert!(!write(&old).contains("name="));
        for bad in [
            "name=",
            "name=Play er",
            "name=ABCDEFGHIJKLMNOP",
            "name=a%s",
            "name=a^b",
        ] {
            let (back, refused) = parse(&format!("version=1\n{bad}\nbank=300\n"));
            assert_eq!(
                (back.name, back.bank, refused),
                (None, Some(300), 1),
                "{bad}"
            );
        }
        let (kept, refused) = parse("version=1\nname=Player\nname=\n");
        assert_eq!((kept.name.as_deref(), refused), (Some("Player"), 1));
        // Never a line the file would refuse, whatever the field holds.
        let odd = SaveGame {
            name: Some("Bad\nger".to_string()),
            ..SaveGame::default()
        };
        assert!(!write(&odd).contains("name="));
        // Before the version, it is refused as every line there is.
        let (early, refused) = parse("name=Player\nversion=1\n");
        assert_eq!((early.name, refused), (None, 1));
        // The start's read counts the name's lines alone: a hand edit on
        // the file's second line, under the first comment and above the
        // version, is one refused; the career's other lines, good or bad,
        // are not its.
        let career = write(&SaveGame {
            bank: Some(300),
            ..SaveGame::default()
        });
        assert_eq!(read_name(&career), (None, 0));
        let mut lines: Vec<&str> = career.lines().collect();
        lines.insert(1, "name=Player");
        let second = lines.join("\n");
        assert_eq!(read_name(&second), (None, 1));
        assert_eq!(parse(&second).0.name, None);
        let after = career.replacen("version=2\n", "version=2\nname=Player\n", 1);
        assert_eq!(read_name(&after), (Some("Player".to_string()), 0));
        assert_eq!(read_name(&format!("{after}bank=lots\nnonsense\n")).1, 0);
        assert_eq!(read_name(&format!("{career}name=Play er\n")), (None, 1));
        assert_eq!(read_name(""), (None, 0));
        assert_eq!(
            read_name("version=3\nname=Player\n"),
            (None, 1),
            "another version's"
        );
    }

    /// Gameplay > Save: Autosave saves at every point, Prompt asks, Off
    /// does nothing (`MC_Main`, `0x844AD8` and `0x844AD9`).
    #[test]
    fn the_save_mode_decides_at_each_point() {
        assert_eq!(at(Mode::Autosave, Point::Raced), Action::Save);
        assert_eq!(at(Mode::Prompt, Point::ShopLeft), Action::Ask);
        assert_eq!(at(Mode::Prompt, Point::TestTrack), Action::Ask);
        assert_eq!(at(Mode::Off, Point::Raced), Action::Nothing);
        assert_eq!(Mode::from_setting(1.0), Mode::Prompt);
    }

    fn game(path: &str) -> String {
        ["../"]
            .iter()
            .map(|root| format!("{root}{path}"))
            .find(|path| std::path::Path::new(path).exists())
            .unwrap_or_default()
    }

    fn shipped_names() -> Option<Names> {
        let globalb = std::fs::read(game("nfsu2/GLOBAL/GLOBALB.BUN")).ok()?;
        let cars: Vec<String> = std::fs::read_dir(game("nfsu2/CARS"))
            .ok()?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        Some(Names::from_globalb_with_cars(&globalb, &cars))
    }

    fn on_card(model: &str) -> bool {
        std::path::Path::new(&game(&format!("nfsu2/CARS/{model}/GEOMETRY.BIN"))).exists()
    }

    /// A name or eight hex digits read to the same hash; anything else is
    /// refused.
    #[test]
    fn a_hash_reads_as_a_name_or_hex() {
        assert_eq!(hash_token("8066BFB9"), Some(0x8066_BFB9));
        assert_eq!(hash_token("0x102"), Some(0x102));
        assert_eq!(
            hash_token("S5_STREET_23"),
            Some(bstring_hash("S5_STREET_23"))
        );
        assert_eq!(hash_token("A B"), None);
        assert_eq!(hash_token("0x"), None);
        assert_eq!(hash_token("0x123456789"), None);
    }

    /// A message row as a line and back: the name, the flags set, the
    /// overrides that are not 0.
    #[test]
    fn a_message_line_round_trips() {
        let mut row = [0u8; MESSAGE_ROW_BYTES];
        row[0..4].copy_from_slice(&0x9C58_9393u32.to_le_bytes());
        row[4] = 1;
        row[7] = 1;
        row[12..16].copy_from_slice(&0x1234u32.to_le_bytes());
        let line = message_line(&row, None);
        assert_eq!(line, "9C589393,read,filed,argument:00001234");
        assert_eq!(parse_message(&line), Some(row));
        assert_eq!(parse_message("9C589393,shouted"), None);
        assert_eq!(parse_message(""), None);
    }

    /// The tuning by setting and the performance by category, written as
    /// names and read back; a value past 100 is refused.
    #[test]
    fn the_tuning_and_levels_read_by_name() {
        let mut tuning = NEUTRAL_TUNING;
        tuning[2][0] = 88;
        tuning[2][TUNING_SCALARS + 3] = 150;
        let car = CarSave::stock("MIATA").with_tuning(tuning);
        let mut car = car;
        car.performance = [0, 1, 0, 3, 0, 0, 2, 0, 0];
        let save = SaveGame {
            cars: vec![car.clone()],
            ..SaveGame::default()
        };
        let text = write_with(&save, None);
        assert!(
            text.contains("car.MIATA.tuning.drift.front_springs=-12\n"),
            "{text}"
        );
        assert!(
            text.contains("car.MIATA.tuning.drift.ecu_curve=0,0,0,50,0,0,0,0,0\n"),
            "{text}"
        );
        assert!(
            text.contains("car.MIATA.performance=weight:0,transmission:1,nitrous:0,engine:3,"),
            "{text}"
        );
        let (back, problems) = parse_checked(&text);
        assert_eq!(problems, vec![], "{text}");
        assert_eq!(back.cars, vec![car]);
        let (_, problems) = parse_checked(
            "version=2\ncar.MIATA.tuning.drift.front_springs=120\n\
             car.MIATA.performance=engine:3,speed:2\n",
        );
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert_eq!(problems[0].line, 2);
        assert_eq!(problems[0].reason, "its value does not read");
    }

    /// A version 1 file reads as it did; written again it is version 2
    /// with names, and that reads to the same save.
    #[test]
    fn a_version_1_file_reads_and_comes_back_named() {
        let Some(names) = shipped_names() else {
            return;
        };
        let event = bstring_hash("S5_STREET_23");
        let named = names.kind(event).is_some();
        let v1 = format!(
            "version=1\nbank=500\nwon={event:08X}\n\
             garage_car=0\ngarage.0.model=MIATA\ngarage.0.parts=\n\
             garage.0.performance=0,1,0,1,0,1,0,1,0\n"
        );
        let (save, problems) = parse_checked(&v1);
        assert_eq!(problems, vec![]);
        let v2 = write_with(&save, Some(&names));
        if named {
            assert!(v2.contains("won=S5_STREET_23\n"), "{v2}");
        }
        assert!(v2.contains("version=2\n"));
        let (again, problems) = parse_checked(&v2);
        assert_eq!(problems, vec![], "{v2}");
        assert_eq!(again, save);
        assert_eq!(
            check(
                &v2,
                &Known {
                    model: &on_card,
                    names: Some(&names),
                    records: Some(1..=300),
                }
            ),
            vec![]
        );
    }

    /// The check names what cannot be: a car not on the card, a resume past
    /// the city, a race the game does not know, a typed name in the wrong
    /// case; each with its line.
    #[test]
    fn the_check_names_what_cannot_be() {
        let Some(names) = shipped_names() else {
            return;
        };
        let text = "version=2\ncurrent=NOSUCHCAR\nresume=1,2,3,90,999\n\
                    won=s5_street_23\nbank=lots\n";
        let problems = check(
            text,
            &Known {
                model: &on_card,
                names: Some(&names),
                records: Some(1..=300),
            },
        );
        let lines: Vec<usize> = problems.iter().map(|p| p.line).collect();
        assert_eq!(lines, vec![5, 2, 3, 4], "{problems:#?}");
        assert!(problems[0].describe().starts_with("line 5: bank=lots: "));
        assert!(problems[3].reason.contains("not a race"), "{problems:#?}");
    }

    /// A probe, not a test: every `*.txt` in `$SAVECHECK_DIR` checked against
    /// the shipped game and written again as version 2 into its `out`
    /// folder (`SAVECHECK_DIR=... cargo +nightly test --release --bin pcdrive
    /// -- --ignored savecheck --nocapture`).
    #[test]
    #[ignore]
    fn savecheck() {
        let Ok(dir) = std::env::var("SAVECHECK_DIR") else {
            return;
        };
        let names = shipped_names().expect("the game's tables");
        let _ = std::fs::create_dir_all(format!("{dir}/out"));
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("txt") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let problems = check(
                &text,
                &Known {
                    model: &on_card,
                    names: Some(&names),
                    records: None,
                },
            );
            println!("{}: {} problem(s)", path.display(), problems.len());
            for problem in &problems {
                println!("  {}", problem.describe());
            }
            let (save, _) = parse_checked(&text);
            let again = write_with(&save, Some(&names));
            let (back, problems) = parse_checked(&again);
            println!(
                "  rewritten: {} problem(s), same save {}",
                problems.len(),
                back == save
            );
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            std::fs::write(format!("{dir}/out/{name}"), again).unwrap();
        }
    }
}
