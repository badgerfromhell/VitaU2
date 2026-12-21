//! The career (items 53, 70 and 71; research notes O5a and O8,
//! `tools/research-open/OPEN.md`): what `GLOBALB.BUN`'s career container
//! holds, the state a career keeps, the events it offers in free roam and
//! the keys the maps draw them by.
//!
//! - **The catalogue**, the first `0x80034A10`: the 224 events (`0x34A11`,
//!   `0x88` bytes each), the shops (`0x34A12`, `0xA0`), the objectives and
//!   their messages (`0x34A16`, `0x40`), the six stages (`0x34A18`, `0x50`),
//!   the sponsors (`0x34A19`, `0x10`), the special places (`0x34A1B`,
//!   `0x18`) and the names they point into (`0x34A1D`).
//! - **The event list** (`0x527D30`): 64 slots the career fills for its
//!   current stage, from what the last list held and is still open, then
//!   each selector's quota (`0x527AA0`, `0x5137C0`) by the picker
//!   (`0x527BB0`: the stage's open events of the selector's type, shuffled
//!   by the game's generator `0x43C1C0` and the first taken), then the
//!   hidden events up to the stage's cap and the U.R.L. races whose
//!   thresholds are met (`0x513510`); and 32 slots of special places
//!   (`0x527970`). The rebuild returns early, empty, in the opening and
//!   once the final race is won (`0x527E2A`, the fixed stage 5's end).
//! - **The keys** (`0x533310`): 64 map keys, the loaded zones' shops and
//!   messages first, then every listed event with a zone, then the special
//!   places; the minimap and the World Map draw a key by its type
//!   (`0x500DE0`) when its owner is visible (`0x533110`, `0x532C20`).
//!
//! The arithmetic is the research's transliteration (`o5_event_list.py`,
//! `o5_key_capacity.py`, `o5_map_lifecycle.py`), against which the tests
//! run.

/// The career container and its chunks.
const CAREER_CONTAINER: u32 = 0x8003_4A10;
const EVENTS_CHUNK: u32 = 0x0003_4A11;
const SHOPS_CHUNK: u32 = 0x0003_4A12;
const OBJECTIVES_CHUNK: u32 = 0x0003_4A16;
const STAGES_CHUNK: u32 = 0x0003_4A18;
const SPONSORS_CHUNK: u32 = 0x0003_4A19;
const PLACES_CHUNK: u32 = 0x0003_4A1B;
const NAMES_CHUNK: u32 = 0x0003_4A1D;
/// The cash pickups (O8, N77): 59 rows of 12 bytes.
const PICKUPS_CHUNK: u32 = 0x0003_4A1E;
const PICKUP_BYTES: usize = 12;

const EVENT_BYTES: usize = 0x88;
const SHOP_BYTES: usize = 0xA0;
const OBJECTIVE_BYTES: usize = 0x40;
const STAGE_BYTES: usize = 0x50;
const SPONSOR_BYTES: usize = 0x10;
const PLACE_BYTES: usize = 0x18;

/// The career's final race, `S5_CIRCUIT_36`: never a picked event, and
/// once won the list stays empty at every stage (`0x527E2A` reads stage 5's
/// end, `+0x78EC`, whatever the stage).
pub const FINAL_EVENT: u32 = 0x04CC_E3E1;
/// `DDAY_EVENT_B`: in stage 0 its being the selected event empties the list.
pub const OPENING_EVENT_B: u32 = 0xDD60_E403;
/// The special place an SUV driver is not offered (`0x527970`).
const NO_SUV_PLACE: u32 = 0xDD15_316E;

/// The event list's and the places' room.
pub const EVENT_SLOTS: usize = 64;
pub const PLACE_SLOTS: usize = 32;
/// The keys' room (`save+0`, `0x18` bytes each).
pub const KEY_SLOTS: usize = 64;

/// The race types a selector picks, in selector order (`0x513600`): circuit,
/// sprint, drift, drag, street X.
const SELECTOR_TYPES: [u8; 5] = [0, 4, 5, 1, 2];
/// The sponsor kinds selectors 6 to 10 count (`0x527AA0`).
const SPONSOR_KINDS: [i8; 5] = [1, 3, 2, 4, 5];

/// `bStringHash` (`0x43DB50`).
pub fn bstring_hash(text: &str) -> u32 {
    text.bytes().fold(u32::MAX, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn i8_at(bytes: &[u8], at: usize) -> Option<i8> {
    bytes.get(at).map(|&b| b as i8)
}

/// Every chunk `id` in `bytes[start..end]`, descending into containers (the
/// high bit), as `(payload, size)`.
fn chunks(bytes: &[u8], start: usize, end: usize, id: u32, out: &mut Vec<(usize, usize)>) {
    let mut at = start;
    while at + 8 <= end {
        let (Some(chunk), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
            return;
        };
        let Some(next) = (at + 8)
            .checked_add(size as usize)
            .filter(|next| *next <= end)
        else {
            return;
        };
        if chunk == id {
            out.push((at + 8, size as usize));
        }
        if chunk & 0x8000_0000 != 0 {
            chunks(bytes, at + 8, next, id, out);
        }
        at = next;
    }
}

/// The first career container of `GLOBALB.BUN` as `(payload, size)`.
pub fn career_container(globalb: &[u8]) -> Option<(usize, usize)> {
    let mut containers = Vec::new();
    chunks(globalb, 0, globalb.len(), CAREER_CONTAINER, &mut containers);
    containers.first().copied()
}

/// The first chunk `id` inside a container from [`career_container`], as
/// `(payload, size)` (N14's loaders read the messages, the generic rows and
/// the resources this way).
pub fn chunk_in(globalb: &[u8], container: (usize, usize), id: u32) -> Option<(usize, usize)> {
    let mut found = Vec::new();
    chunks(
        globalb,
        container.0,
        container.0 + container.1,
        id,
        &mut found,
    );
    found.first().copied()
}

/// The career name pool's chunk (`0x34A1D`).
pub const NAMES: u32 = NAMES_CHUNK;

/// An event's record (`0x34A11`).
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub index: usize,
    pub name: String,
    /// `+0x02` and `+0x04`: the movies before and after it, in the name
    /// pool; empty for none (`0x499B50`, `0x513A50`; item 170).
    pub intro_movie: String,
    pub outro_movie: String,
    pub hash: u32,
    /// `+0x0C`: how a U.R.L. race becomes available (`0x513510`).
    pub code: u8,
    /// `+0x0D`: 1 on an SUV race.
    pub suv: u8,
    /// `+0x0F`: circuit 0, sprint 1, street X 2, drag 4, drift 5.
    pub race_type: u8,
    /// `+0x10`: a U.R.L. race's thresholds.
    pub packed: u32,
    /// `+0x28`: its trigger zone's name hash (`PathsFreeRoam.bin`'s
    /// `0x3414A`).
    pub zone_hash: u32,
    /// `+0x34`: 1 a sponsor's, 2 a U.R.L. race, 3 an ordinary one.
    pub category: u8,
    /// `+0x37`: 0 on the three opening races and D-Day's, whose prompts
    /// say their own line (`0x512620`'s `ENGAGE_<name>`).
    pub stage: i8,
    /// `+0x84`: the prompt's sender by a language label (`0x512820`), 0
    /// for the first opponent's name; `RACHEL` on S2_URL_1 alone.
    pub sender_label: u32,
    /// `+0x7F`: a hidden event, never drawn on the maps (`0x532C20`).
    pub alternate: u8,
    /// `+0x18`: its tracks, the count at `+0x7E`, four at most
    /// (`0x532EA0`).
    pub tracks: Vec<TrackSlot>,
    /// `+0x30`: what winning it pays (`0x541420`, `0x500C30`; a sponsor's
    /// race may pay another).
    pub cash: i32,
    /// `+0x36`: its traffic setting, a row of the track's traffic table
    /// (R5).
    pub traffic: u8,
    /// `+0x40`: its opponents, the count at `+0x7C`, five at most
    /// (`0x5260B0`).
    pub opponents: Vec<OpponentSlot>,
    /// `+0x7D`: the racing driver's four-float table (`0x5322E0` to
    /// `0x89E804`, `0x425AB0`).
    pub driver_table: i8,
    /// `+0x2C`: the car preset the event lends the player (`0x528600`,
    /// `0x637270`; D-Day's `DDAY_PLAYER_CAR`), 0 for none.
    pub preset: u32,
    /// `+0x38`, eight bytes each, the count at `+0x35`: what delivers the
    /// event, a kind (4 a shop) and a hash (`0x4FFDE0`; N45).
    pub requirements: Vec<Requirement>,
}

/// One of an event's requirements (`+0x38`): its kind, 4 a shop's, and the
/// hash it names (the shop's own, `+0x38` of its row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirement {
    pub kind: u8,
    pub hash: u32,
}

/// One of an event's track slots (`+0x18`, four bytes; `0x532EA0`,
/// `0x514340`): the track, its flags (bit 0 raced backward, bit 1 a special
/// condition not read) and its laps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackSlot {
    pub track: i16,
    pub flags: u8,
    pub laps: i8,
}

impl TrackSlot {
    pub fn backward(&self) -> bool {
        self.flags & 1 != 0
    }
}

/// One of an event's opponent slots (`+0x40`, twelve bytes; `0x5260B0`):
/// the driver's name, how the car is chosen, the skill, the car, the
/// driver's skill row at each difficulty and its behaviour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpponentSlot {
    pub name: String,
    pub selector: u8,
    pub skill: i8,
    pub car: u32,
    /// `+8..+10`: the skill row at easy, medium and hard, the race's
    /// difficulty (`0x89E7F4`) picking one (`0x5261E6`) into the
    /// DriverInfo's `+0x901`.
    pub skills: [i8; 3],
    /// `+11`: the DriverInfo's `+0x902` (`0x5261EB`, `0x6373E0`), Block's
    /// priority selector (`0x4143D1`); 1 in every one of the catalogue's
    /// 679 slots.
    pub behavior: i8,
}

/// A stage's configuration (`0x34A18`).
#[derive(Clone, Debug, PartialEq)]
pub struct StageConfig {
    pub stage: i8,
    /// `+0x08`: the five sponsors' name hashes.
    pub sponsors: [u32; 5],
    /// `+0x28`: the race that ends the stage.
    pub end_hash: u32,
    /// Selectors 0 to 4's quotas, `+0x30`, `+0x31`, `+0x33`, `+0x34`,
    /// `+0x32`.
    pub quotas: [i8; 5],
    /// `+0x37`: the SUV races', when the car is one.
    pub suv_quota: i8,
    /// `+0x41`: the hidden events', -1 for none.
    pub hidden_cap: i8,
    /// `+0x02`, signed: what an outrun won or lost at the stage moves the
    /// bank by (`0x500C60`, `0x541320`).
    pub outrun_cash: i16,
    /// `+0x40`, signed: the outruns won at the stage past which no more are
    /// offered, -1 for no cap (`0x513D30`).
    pub outrun_cap: i8,
    /// `+0x01`, signed: how many of the sponsors the stage offers
    /// (`0x500610`; 0 at stages 0 and 1, 5 after).
    pub offers: i8,
    /// `+0x1C`, signed shorts: the stage's ordinary wins each sponsor's
    /// offer waits on (`0x500610`, `0x500670`).
    pub offer_wins: [i16; 5],
    /// `+0x42`, `+0x44`, `+0x48`: the races over which the opponents' skill
    /// runs from its first to its last value (`0x5132E0`, selector 3).
    pub skill_races: i16,
    pub skill: [f32; 2],
}

/// A sponsor (`0x34A19`).
#[derive(Clone, Debug, PartialEq)]
pub struct Sponsor {
    pub name: String,
    pub hash: u32,
    /// `+0x04..+0x07`: the kinds of race the sponsor asks for.
    pub kinds: [i8; 4],
    /// `+0x02`: what each of its races pays (N4's override).
    pub event_cash: u16,
    /// `+0x0C`, signed: what signing pays (`0x532CF0`).
    pub signing: i16,
    /// `+0x0E`, signed: the previous stage's reputation average it is
    /// offered from (`0x500670`).
    pub cutoff: i16,
}

/// An objective and its message (`0x34A16`).
#[derive(Clone, Debug, PartialEq)]
pub struct Objective {
    /// `+0x20`: its own hash, and the race it waits on.
    pub hash: u32,
    /// `+0x2C`: the zone its message is shown at.
    pub zone_hash: u32,
    /// `+0x25`: the stage it gates.
    pub stage: u8,
    /// `+0x35`: nonzero when its race must be won to leave the stage.
    pub mandatory: u8,
}

/// A special place (`0x34A1B`).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub hash: u32,
    pub zone_hash: u32,
    pub stage: i16,
    /// `+0x06`: which count it waits on: wins 0, the ten 1, the stage's
    /// `+0xDC` 2, the four 3.
    pub kind: i8,
    pub threshold: i8,
}

/// A shop's career row (`0x34A12`).
#[derive(Clone, Debug, PartialEq)]
pub struct ShopRow {
    pub name: String,
    pub hash: u32,
    pub zone_hash: u32,
    /// `+0x50`: garage 0, graphics 1, body 2, performance 3, car lot 4,
    /// specialties 5.
    pub kind: u8,
    /// `+0x51`: nonzero when it must be found first.
    pub discovery: u8,
    /// `+0x74`: the condition's value.
    pub condition_value: u32,
    /// `+0x9C`: none 0, a race won 1, counts 2 to 4.
    pub condition: u8,
    /// `+0x9D`.
    pub stage: i8,
    /// `+0x20`: the movie its first visit plays (`0x500460`; item 170).
    pub movie: String,
}

/// A cash pickup in the world (O8's 59 rows, research note N77; `0x34A1E`):
/// the award (`+0`), the gate's code (`+2`), the career's flag it sets (`+3`,
/// `career+0x8768`), the gate's parameter (`+4`) and its zone's name hash
/// (`+8`, a `PathsFreeRoam` type 19 zone).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickup {
    pub award: u16,
    pub code: u8,
    pub flag: u8,
    pub parameter: u32,
    pub zone: u32,
}

impl Pickup {
    /// `0x5141B0`'s and `0x513890`'s gate: code 1 once the career's stage
    /// is strictly past the parameter, code 2 once the progress record of
    /// the hash the parameter holds is done (`0x5138A6` pushes `+4` to
    /// `0x500B80`, which matches it against each record's hash,
    /// `career+0x7B00`, and reads its `+6` for 1), any other at once; and
    /// its flag not yet set. `complete` is `0x500B80`, by hash. No row of
    /// the retail data is code 2 (57 code 1, 2 code 0).
    pub fn open(&self, stage: i32, complete: &dyn Fn(u32) -> bool, collected: &[u8]) -> bool {
        let ready = match self.code {
            1 => stage > self.parameter as i32,
            2 => complete(self.parameter),
            _ => true,
        };
        ready && !collected.contains(&self.flag)
    }
}

/// The career container's catalogue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalogue {
    pub events: Vec<Event>,
    pub shops: Vec<ShopRow>,
    pub objectives: Vec<Objective>,
    pub stages: Vec<StageConfig>,
    pub sponsors: Vec<Sponsor>,
    pub places: Vec<Place>,
    pub pickups: Vec<Pickup>,
}

impl Catalogue {
    /// The first career container of `GLOBALB.BUN` (a second further on is
    /// the demo's), or `None` without one.
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let mut containers = Vec::new();
        chunks(globalb, 0, globalb.len(), CAREER_CONTAINER, &mut containers);
        let &(start, size) = containers.first()?;
        let end = start + size;
        let chunk = |id: u32| {
            let mut found = Vec::new();
            chunks(globalb, start, end, id, &mut found);
            found.first().copied()
        };
        let (pool_at, pool_size) = chunk(NAMES_CHUNK)?;
        let pool = globalb.get(pool_at..pool_at + pool_size)?;
        let name = |offset: u16| -> String {
            let from = usize::from(offset);
            let text = pool.get(from..).unwrap_or_default();
            let stop = text.iter().position(|&b| b == 0).unwrap_or(text.len());
            String::from_utf8_lossy(&text[..stop]).into_owned()
        };
        let rows = |id: u32, stride: usize| -> Vec<usize> {
            chunk(id).map_or_else(Vec::new, |(at, size)| {
                (0..size / stride).map(|i| at + i * stride).collect()
            })
        };
        let b = globalb;
        let events = rows(EVENTS_CHUNK, EVENT_BYTES)
            .into_iter()
            .enumerate()
            .filter_map(|(index, at)| {
                Some(Event {
                    index,
                    name: name(u16_at(b, at)?),
                    intro_movie: name(u16_at(b, at + 0x02)?),
                    outro_movie: name(u16_at(b, at + 0x04)?),
                    hash: u32_at(b, at + 0x08)?,
                    code: *b.get(at + 0x0C)?,
                    suv: *b.get(at + 0x0D)?,
                    race_type: *b.get(at + 0x0F)?,
                    packed: u32_at(b, at + 0x10)?,
                    zone_hash: u32_at(b, at + 0x28)?,
                    category: *b.get(at + 0x34)?,
                    stage: i8_at(b, at + 0x37)?,
                    sender_label: u32_at(b, at + 0x84)?,
                    alternate: *b.get(at + 0x7F)?,
                    tracks: (0..usize::from(*b.get(at + 0x7E)?).min(4))
                        .filter_map(|k| {
                            let slot = at + 0x18 + 4 * k;
                            Some(TrackSlot {
                                track: u16_at(b, slot)? as i16,
                                flags: *b.get(slot + 2)?,
                                laps: i8_at(b, slot + 3)?,
                            })
                        })
                        .collect(),
                    cash: u32_at(b, at + 0x30)? as i32,
                    traffic: *b.get(at + 0x36)?,
                    opponents: (0..usize::from(*b.get(at + 0x7C)?).min(5))
                        .filter_map(|k| {
                            let slot = at + 0x40 + 12 * k;
                            Some(OpponentSlot {
                                name: name(u16_at(b, slot)?),
                                selector: *b.get(slot + 2)?,
                                skill: i8_at(b, slot + 3)?,
                                car: u32_at(b, slot + 4)?,
                                skills: [
                                    i8_at(b, slot + 8)?,
                                    i8_at(b, slot + 9)?,
                                    i8_at(b, slot + 10)?,
                                ],
                                behavior: i8_at(b, slot + 11)?,
                            })
                        })
                        .collect(),
                    driver_table: i8_at(b, at + 0x7D)?,
                    preset: u32_at(b, at + 0x2C)?,
                    requirements: (0..i8_at(b, at + 0x35)?.max(0) as usize)
                        .filter_map(|k| {
                            Some(Requirement {
                                kind: *b.get(at + 0x38 + 8 * k)?,
                                hash: u32_at(b, at + 0x3C + 8 * k)?,
                            })
                        })
                        .collect(),
                })
            })
            .collect();
        let shops = rows(SHOPS_CHUNK, SHOP_BYTES)
            .into_iter()
            .filter_map(|at| {
                let raw = b.get(at..at + 0x38)?;
                let stop = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
                Some(ShopRow {
                    name: String::from_utf8_lossy(&raw[..stop]).into_owned(),
                    hash: u32_at(b, at + 0x38)?,
                    zone_hash: u32_at(b, at + 0x3C)?,
                    kind: *b.get(at + 0x50)?,
                    discovery: *b.get(at + 0x51)?,
                    condition_value: u32_at(b, at + 0x74)?,
                    condition: *b.get(at + 0x9C)?,
                    stage: i8_at(b, at + 0x9D)?,
                    movie: crate::movie_queue::shop_row_movie(b.get(at..at + 0x40)?),
                })
            })
            .collect();
        let objectives = rows(OBJECTIVES_CHUNK, OBJECTIVE_BYTES)
            .into_iter()
            .filter_map(|at| {
                Some(Objective {
                    hash: u32_at(b, at + 0x20)?,
                    zone_hash: u32_at(b, at + 0x2C)?,
                    stage: *b.get(at + 0x25)?,
                    mandatory: *b.get(at + 0x35)?,
                })
            })
            .collect();
        let stages = rows(STAGES_CHUNK, STAGE_BYTES)
            .into_iter()
            .filter_map(|at| {
                let sponsor = |k: usize| u32_at(b, at + 0x08 + 4 * k);
                Some(StageConfig {
                    stage: i8_at(b, at)?,
                    sponsors: [
                        sponsor(0)?,
                        sponsor(1)?,
                        sponsor(2)?,
                        sponsor(3)?,
                        sponsor(4)?,
                    ],
                    end_hash: u32_at(b, at + 0x28)?,
                    quotas: [
                        i8_at(b, at + 0x30)?,
                        i8_at(b, at + 0x31)?,
                        i8_at(b, at + 0x33)?,
                        i8_at(b, at + 0x34)?,
                        i8_at(b, at + 0x32)?,
                    ],
                    suv_quota: i8_at(b, at + 0x37)?,
                    hidden_cap: i8_at(b, at + 0x41)?,
                    outrun_cash: u16_at(b, at + 0x02)? as i16,
                    outrun_cap: i8_at(b, at + 0x40)?,
                    offers: i8_at(b, at + 0x01)?,
                    offer_wins: [0, 1, 2, 3, 4]
                        .map(|k| u16_at(b, at + 0x1C + 2 * k).map_or(0, |word| word as i16)),
                    skill_races: u16_at(b, at + 0x42)? as i16,
                    skill: [
                        f32::from_bits(u32_at(b, at + 0x44)?),
                        f32::from_bits(u32_at(b, at + 0x48)?),
                    ],
                })
            })
            .collect();
        let sponsors = rows(SPONSORS_CHUNK, SPONSOR_BYTES)
            .into_iter()
            .filter_map(|at| {
                let label = name(u16_at(b, at)?);
                Some(Sponsor {
                    hash: bstring_hash(&label),
                    name: label,
                    kinds: [
                        i8_at(b, at + 4)?,
                        i8_at(b, at + 5)?,
                        i8_at(b, at + 6)?,
                        i8_at(b, at + 7)?,
                    ],
                    event_cash: u16_at(b, at + 2)?,
                    signing: u16_at(b, at + 0x0C)? as i16,
                    cutoff: u16_at(b, at + 0x0E)? as i16,
                })
            })
            .collect();
        let places = rows(PLACES_CHUNK, PLACE_BYTES)
            .into_iter()
            .filter_map(|at| {
                let label = name(u16_at(b, at)?);
                let zone = name(u16_at(b, at + 2)?);
                Some(Place {
                    hash: bstring_hash(&label),
                    name: label,
                    zone_hash: bstring_hash(&zone),
                    stage: i16::from_le_bytes(b.get(at + 4..at + 6)?.try_into().ok()?),
                    kind: i8_at(b, at + 6)?,
                    threshold: i8_at(b, at + 7)?,
                })
            })
            .collect();
        let pickups = rows(PICKUPS_CHUNK, PICKUP_BYTES)
            .into_iter()
            .filter_map(|at| {
                Some(Pickup {
                    award: u16_at(b, at)?,
                    code: *b.get(at + 2)?,
                    flag: *b.get(at + 3)?,
                    parameter: u32::from_le_bytes(b.get(at + 4..at + 8)?.try_into().ok()?),
                    zone: u32::from_le_bytes(b.get(at + 8..at + 12)?.try_into().ok()?),
                })
            })
            .collect();
        Some(Catalogue {
            events,
            shops,
            objectives,
            stages,
            sponsors,
            places,
            pickups,
        })
    }

    /// `0x5283C0`: the first pickup whose zone is `zone`.
    pub fn pickup_at(&self, zone: u32) -> Option<&Pickup> {
        self.pickups.iter().find(|pickup| pickup.zone == zone)
    }

    /// The configuration of a stage, by its own stage byte.
    pub fn stage(&self, stage: i32) -> Option<&StageConfig> {
        self.stages
            .iter()
            .find(|config| i32::from(config.stage) == stage)
    }

    pub fn event_by_hash(&self, hash: u32) -> Option<&Event> {
        self.events.iter().find(|event| event.hash == hash)
    }
}

/// A progress record (`save+0x7B00`, 8 bytes): a race's, a shop's or a
/// message's hash, its type (`+4`: 1 found, 2 a message) and its state
/// (`+6`: 1 won or done).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub hash: u32,
    pub kind: u8,
    pub state: u8,
}

/// A stage's block of the career (`save+0x72D8 + 0x104 x stage`): what has
/// been won in it, by the counts the rules read, and its sponsor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageProgress {
    /// The nonzero of the 35 race hashes at `+0x00`.
    pub wins: u32,
    /// The nonzero of the ten at `+0x9C`.
    pub ten: u32,
    /// The nonzero of the four at `+0x8C`, the sponsor's races won.
    pub four: u32,
    /// `+0xDC`, signed.
    pub dc: i32,
    /// The sponsor chosen for the stage (`+0xE8`), an index into
    /// [`Catalogue::sponsors`].
    pub sponsor: Option<usize>,
    /// The sponsor's races won (`+0x8C`), hashes.
    pub sponsor_done: [u32; 4],
}

/// The game's random draw (`0x43C1C0`): `state mod n`, the state moving on
/// by an xorshift. The career's draws share the game's one generator,
/// seeded `0x12345678` in the file (`0x7EA624`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rng(pub u32);

impl Default for Rng {
    fn default() -> Self {
        Rng(0x1234_5678)
    }
}

impl Rng {
    pub fn draw(&mut self, n: u32) -> u32 {
        let old = self.0;
        let result = if n == 0 { 0 } else { old % n };
        let s = old ^ 0x1D87_2B41;
        let t = s ^ (s >> 5);
        self.0 = t ^ (t << 27) ^ s;
        result
    }
}

/// The career's state as the rules read it.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// `+0x7AF8`: 0 to 5, 6 once the final race is won.
    pub stage: i32,
    pub entries: Vec<Entry>,
    /// The six stages' blocks, two more for the stages past the last.
    pub progress: [StageProgress; 8],
    /// The career has a car of its own (`0x86347D`) and its car in use is an
    /// SUV (`+0x88A`), the two tests `0x527970`, `0x527AA0`'s selector 5,
    /// `0x527BB0` and `0x527D30` make together.
    pub chosen_suv: bool,
    /// An SUV is in the career's garage (`0x527890`): an SUV race's icon
    /// shows only then.
    pub owned_suv: bool,
    /// `+0x873F`: set by kind 2's delivery, the first of D-Day's two calls
    /// (`0x53E1BA`); stage 0 lists nothing while it is clear (`0x527D30`).
    pub opening_seen: bool,
    /// `+0x873E` (`0x86347E`): stage 0's opening races counted to their
    /// third (`objective_queue`, `0x53E0B0` case 1); stage 0 then lists
    /// nothing.
    pub opening_pending: bool,
    /// `+0x0C08`: a task under way; it alone fills the map.
    pub mission: bool,
    /// `+0x8738`: the selected event's hash, 0 for none.
    pub selected: u32,
    /// The last list's events, in slot order (`save+0x71C8` before the
    /// rebuild).
    pub listed: Vec<usize>,
    /// Every shop on the maps, as the original's debug byte `0x838441`
    /// gives (ours, see `main.rs`).
    pub all_shops: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            stage: 0,
            entries: Vec::new(),
            progress: [StageProgress::default(); 8],
            chosen_suv: false,
            owned_suv: false,
            opening_seen: true,
            opening_pending: false,
            mission: false,
            selected: 0,
            listed: Vec::new(),
            all_shops: false,
        }
    }
}

impl State {
    /// `0x500B80`: the first record of the hash, won or done.
    pub fn complete(&self, hash: u32) -> bool {
        self.entries
            .iter()
            .find(|entry| entry.hash == hash)
            .is_some_and(|entry| entry.state == 1)
    }

    fn first(&self, hash: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.hash == hash)
    }

    fn block(&self, stage: i32) -> StageProgress {
        usize::try_from(stage)
            .ok()
            .and_then(|stage| self.progress.get(stage).copied())
            .unwrap_or_default()
    }
}

/// `0x513600`: whether an event is a selector's.
pub fn selector_passes(event: &Event, selector: usize) -> bool {
    let suv = event.suv == 1;
    match selector {
        0..=4 => event.category == 3 && !suv && event.race_type == SELECTOR_TYPES[selector],
        5 => suv,
        6..=10 => event.category == 1 && event.race_type == SELECTOR_TYPES[selector - 6],
        _ => false,
    }
}

/// `0x5002E0`: the counter, and the map's type, of an event: circuit 0,
/// drag 1, street X 2, drift 3, sprint 4, U.R.L. 5, SUV 7.
pub fn event_type(event: &Event) -> u8 {
    if event.suv == 1 {
        return 7;
    }
    if event.category == 2 {
        return 5;
    }
    match event.race_type {
        1 => 4,
        2 => 2,
        4 => 1,
        5 => 3,
        _ => 0,
    }
}

/// The career's lists: 64 events and 32 special places, by catalogue index,
/// and the 16 type counters (`save+0x72C8`).
#[derive(Clone, Debug, PartialEq)]
pub struct Lists {
    pub events: [Option<usize>; EVENT_SLOTS],
    pub places: [Option<usize>; PLACE_SLOTS],
    pub counters: [u8; 16],
}

impl Default for Lists {
    fn default() -> Self {
        Lists {
            events: [None; EVENT_SLOTS],
            places: [None; PLACE_SLOTS],
            counters: [0; 16],
        }
    }
}

impl Lists {
    pub fn listed_events(&self) -> impl Iterator<Item = usize> + '_ {
        self.events.iter().flatten().copied()
    }

    fn holds(&self, cat: &Catalogue, hash: u32) -> bool {
        self.listed_events()
            .any(|index| cat.events[index].hash == hash)
    }

    /// `0x5007A0`: the counter moves even when every slot is taken.
    fn append(&mut self, event: &Event) -> Option<usize> {
        let counter = &mut self.counters[usize::from(event_type(event))];
        *counter = counter.wrapping_add(1);
        let slot = self.events.iter().position(Option::is_none)?;
        self.events[slot] = Some(event.index);
        Some(slot)
    }
}

/// `0x513490`: every mandatory objective of the stage has its race won.
fn prerequisites_met(cat: &Catalogue, state: &State, stage: i8) -> bool {
    cat.objectives
        .iter()
        .filter(|row| row.mandatory != 0 && row.stage as i8 == stage)
        .all(|row| state.complete(row.hash))
}

/// `0x513510`: whether a U.R.L. race is open: code 3 by the stage's wins,
/// code 4 by its prerequisites and three counts.
fn available(event: &Event, progress: StageProgress, prerequisites: bool) -> bool {
    let packed = event.packed;
    match event.code {
        3 => {
            let signed = packed as i32;
            let threshold = signed.wrapping_add(if signed < 0 { 0xFFFF } else { 0 }) >> 16;
            i64::from(progress.wins) >= i64::from(threshold)
        }
        4 => {
            prerequisites
                && progress.wins >= (packed >> 8) & 0xFF
                && progress.ten >= packed >> 24
                && progress.four >= (packed >> 16) & 0xFF
        }
        _ => false,
    }
}

/// `0x527970`: whether a special place is offered.
fn place_eligible(place: &Place, state: &State, progress: StageProgress) -> bool {
    if state.complete(place.hash) {
        return false;
    }
    let value = match place.kind {
        0 => i64::from(progress.wins),
        1 => i64::from(progress.ten),
        2 => i64::from(progress.dc),
        3 => i64::from(progress.four),
        _ => return false,
    };
    if state.chosen_suv && place.hash == NO_SUV_PLACE {
        return false;
    }
    value >= i64::from(place.threshold)
}

/// `0x527AA0`: a selector's quota, `u32::MAX` for no limit.
fn quota(cat: &Catalogue, config: &StageConfig, state: &State, selector: usize) -> u32 {
    match selector {
        0..=4 => config.quotas[selector] as i32 as u32,
        5 => {
            if state.chosen_suv {
                config.suv_quota as i32 as u32
            } else {
                0
            }
        }
        6..=10 => {
            let block = state.block(state.stage);
            let Some(sponsor) = block.sponsor.and_then(|index| cat.sponsors.get(index)) else {
                return 0;
            };
            let kind = SPONSOR_KINDS[selector - 6];
            let used = block
                .sponsor_done
                .iter()
                .filter(|&&hash| hash != 0)
                .filter(|&&hash| {
                    cat.event_by_hash(hash)
                        .is_some_and(|e| selector_passes(e, selector))
                })
                .count() as u32;
            sponsor_quota(sponsor.kinds, kind, used)
        }
        _ => 0,
    }
}

/// `0x5137C0`: a sponsor's contract for one kind: the races of that kind it
/// asks for less those won, unsigned and unclamped, so more won than asked
/// wraps to no limit; 0 when it asks for none.
pub fn sponsor_quota(kinds: [i8; 4], kind: i8, used: u32) -> u32 {
    let count = kinds.iter().filter(|&&k| k == kind).count() as u32;
    if count == 0 {
        0
    } else {
        count.wrapping_sub(used)
    }
}

/// `0x527BB0`: the stage's open events of a selector's type not listed,
/// shuffled by swapping each with the one the draw names, the first taken.
fn pick<'a>(
    cat: &'a Catalogue,
    lists: &Lists,
    state: &State,
    selector: usize,
    draw: &mut dyn FnMut(u32) -> u32,
) -> Option<&'a Event> {
    let mut pool: Vec<&Event> = cat
        .events
        .iter()
        .filter(|event| {
            i32::from(event.stage) == state.stage
                && event.category != 2
                && event.alternate == 0
                && event.hash != FINAL_EVENT
                && !lists.holds(cat, event.hash)
                && !state.complete(event.hash)
                && selector_passes(event, selector)
                && (state.chosen_suv || event.suv != 1)
        })
        .collect();
    // The scratch list holds 32 (no installed stage comes near).
    pool.truncate(32);
    let n = pool.len() as u32;
    for i in 0..pool.len() {
        let j = (draw(n) as usize).min(pool.len() - 1);
        pool.swap(i, j);
    }
    pool.first().copied()
}

/// `0x527D30`: the career's lists for its state. `draw` is the game's
/// random draw (`Rng::draw`, or a test's).
pub fn rebuild(cat: &Catalogue, state: &State, draw: &mut dyn FnMut(u32) -> u32) -> Lists {
    let mut lists = Lists::default();
    let stage = state.stage;
    if stage == 0 && !state.opening_seen {
        return lists;
    }
    if state.mission {
        return lists;
    }
    if stage == 0 && (state.selected == OPENING_EVENT_B || state.opening_pending) {
        return lists;
    }
    if stage == 5 {
        if let Some(special) = cat.event_by_hash(FINAL_EVENT) {
            if state.complete(special.packed) && !state.complete(special.hash) {
                lists.append(special);
                return lists;
            }
        }
    }
    let final_end = cat.stage(5).map_or(FINAL_EVENT, |config| config.end_hash);
    if state.complete(final_end) {
        return lists;
    }
    let Some(config) = cat.stage(stage) else {
        return lists;
    };
    let block = state.block(stage);
    // The special places of the stage (`0x527970`).
    for (index, place) in cat.places.iter().enumerate() {
        if i32::from(place.stage) == stage && place_eligible(place, state, block) {
            if let Some(slot) = lists.places.iter().position(Option::is_none) {
                lists.places[slot] = Some(index);
            }
        }
    }
    // The last list's open events stay, duplicates and all.
    for &index in state.listed.iter().take(EVENT_SLOTS) {
        let Some(event) = cat.events.get(index) else {
            continue;
        };
        if i32::from(event.stage) == stage
            && (event.suv != 1 || state.chosen_suv)
            && !state.complete(event.hash)
        {
            lists.append(event);
        }
    }
    for selector in 0..11 {
        let limit = quota(cat, config, state, selector);
        loop {
            let have = lists
                .listed_events()
                .filter(|&index| selector_passes(&cat.events[index], selector))
                .count() as i64;
            if limit != u32::MAX && have >= i64::from(limit as i32) {
                break;
            }
            let Some(event) = pick(cat, &lists, state, selector, draw) else {
                break;
            };
            // A full list never takes the pick, and the original would
            // pick forever (`OPEN.md` O5a); ours stops.
            if lists.append(event).is_none() {
                break;
            }
        }
    }
    // The hidden events up to the stage's cap (`0x528060`).
    for event in &cat.events {
        if config.hidden_cap != -1 {
            let hidden = lists
                .listed_events()
                .filter(|&index| cat.events[index].alternate != 0)
                .count() as i64;
            if hidden >= i64::from(config.hidden_cap) {
                break;
            }
        }
        if i32::from(event.stage) == stage
            && event.alternate != 0
            && !state.complete(event.hash)
            && !lists.holds(cat, event.hash)
        {
            lists.append(event);
        }
    }
    // The U.R.L. races whose thresholds are met (`0x5281D2`).
    let prerequisites = prerequisites_met(cat, state, config.stage);
    for event in &cat.events {
        if i32::from(event.stage) == stage
            && event.category == 2
            && !state.complete(event.hash)
            && !lists.holds(cat, event.hash)
            && available(event, block, prerequisites)
        {
            lists.append(event);
        }
    }
    lists
}

/// What a key is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Event(usize),
    Shop(usize),
    Message(usize),
    Place(usize),
}

/// A map key (`save+0`, `0x18` bytes): its zone's hash, what it is for and
/// its icon's animation (`+0x14`: static 0, normal 1, dramatic 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub zone_hash: u32,
    pub owner: Owner,
    pub animation: u8,
}

/// `0x512870`: a shop's condition, on the shop's own stage's counts.
fn shop_condition(shop: &ShopRow, state: &State) -> bool {
    let block = state.block(i32::from(shop.stage));
    let value = shop.condition_value as i32;
    match shop.condition {
        0 => true,
        1 => state.complete(shop.condition_value),
        2 => i64::from(value) <= i64::from(block.ten),
        3 => i64::from(value) <= i64::from(block.wins),
        4 => i64::from(value) <= i64::from(block.four),
        _ => false,
    }
}

/// `0x53340C`: whether a shop gets a key.
pub fn shop_emitted(shop: &ShopRow, state: &State) -> bool {
    if state.all_shops {
        return true;
    }
    if i32::from(shop.stage) > state.stage {
        return false;
    }
    if shop.discovery != 0 && state.first(shop.hash).map(|entry| entry.kind) != Some(1) {
        return false;
    }
    shop_condition(shop, state)
}

/// `0x512FF0`, from the zone trigger `0x5EAFB0` (`0x5EB040`, career free
/// roam): entering a shop's door zone with its stage reached marks it found
/// (its progress record's `+4`), whatever its condition. True when it was
/// not found before; the original then puts its key on the maps
/// (`0x500E20`, `0x4EC8C0`) if it had to be found (`+0x51`).
pub fn discover(shop: &ShopRow, stage: i32, found: &mut Vec<u32>) -> bool {
    if i32::from(shop.stage) > stage || found.contains(&shop.hash) {
        return false;
    }
    found.push(shop.hash);
    true
}

/// The shops found as the progress records `0x513110` and `0x53340C` ask
/// for (`0x5003B0`: a record of the shop's hash with `+4` 1).
pub fn found_entries(found: &[u32]) -> impl Iterator<Item = Entry> + '_ {
    found.iter().map(|&hash| Entry {
        hash,
        kind: 1,
        state: 1,
    })
}

/// `0x533110`'s shop branch: in stage 0 only the car lot shows unless the
/// career's car is chosen.
pub fn shop_visible(shop: &ShopRow, state: &State, car_chosen: bool) -> bool {
    if state.stage == 0 && !car_chosen && shop.kind != 4 {
        return false;
    }
    shop_emitted(shop, state)
}

/// `0x501150`: a message is shown while its record is a message's and not
/// done.
pub fn message_available(objective: &Objective, state: &State) -> bool {
    state
        .first(objective.hash)
        .is_some_and(|entry| entry.kind == 2 && entry.state != 1)
}

/// `0x533310`: the map keys, from the loaded zones (their hashes in the
/// zone manager's order), the lists and the state.
pub fn keys(cat: &Catalogue, lists: &Lists, state: &State, zones: &[u32]) -> Vec<Key> {
    let mut keys: Vec<Key> = Vec::new();
    let mut add = |keys: &mut Vec<Key>, key: Key| {
        if keys.len() < KEY_SLOTS {
            keys.push(key);
        }
    };
    for &zone in zones {
        if let Some(index) = cat.shops.iter().position(|shop| shop.zone_hash == zone) {
            if shop_emitted(&cat.shops[index], state) {
                add(
                    &mut keys,
                    Key {
                        zone_hash: zone,
                        owner: Owner::Shop(index),
                        animation: 0,
                    },
                );
            }
        }
        if let Some(index) = cat.objectives.iter().position(|row| row.zone_hash == zone) {
            if message_available(&cat.objectives[index], state) {
                add(
                    &mut keys,
                    Key {
                        zone_hash: zone,
                        owner: Owner::Message(index),
                        animation: 0,
                    },
                );
            }
        }
    }
    // Every listed event in slot order, no deduplication; one with no
    // loaded zone gets none (`0x4FFC50`).
    for index in lists.listed_events() {
        let zone = cat.events[index].zone_hash;
        if zones.contains(&zone) {
            add(
                &mut keys,
                Key {
                    zone_hash: zone,
                    owner: Owner::Event(index),
                    animation: 1,
                },
            );
        }
    }
    for index in lists.places.iter().flatten().copied() {
        let zone = cat.places[index].zone_hash;
        if zones.contains(&zone) {
            add(
                &mut keys,
                Key {
                    zone_hash: zone,
                    owner: Owner::Place(index),
                    animation: 0,
                },
            );
        }
    }
    keys
}

/// `0x533310`'s branch while a task runs (`save+0xC08`, the task's row):
/// every key cleared (`0x500F30`, the tips' `+0x600` and the pickups'
/// `+0x800` lists with them) and only the task's target keyed
/// (`0x515060`, `0x500EA0`): the shop whose `+0x38` is the row's resource
/// hash (`+0xC`, `0x4FFE20`) at its door's zone (`+0x3C`), else the
/// objective whose `+0x20` is (`0x4FFF80`) at its photographer's zone
/// (`+0x2C`); none when the zone is not loaded (`0x4FFC50`). The maps show
/// it whatever `0x533110` says (`0x501690`, a task present), so the
/// minimap, the World Map and the event markers hold the target alone.
pub fn task_keys(cat: &Catalogue, resource: u32, zones: &[u32]) -> Vec<Key> {
    let (zone_hash, owner) = if let Some(index) = cat.shops.iter().position(|s| s.hash == resource)
    {
        (cat.shops[index].zone_hash, Owner::Shop(index))
    } else if let Some(index) = cat.objectives.iter().position(|o| o.hash == resource) {
        (cat.objectives[index].zone_hash, Owner::Message(index))
    } else {
        return Vec::new();
    };
    if !zones.contains(&zone_hash) {
        return Vec::new();
    }
    vec![Key {
        zone_hash,
        owner,
        animation: 0,
    }]
}

/// `0x500DE0`: a key's type, the maps' icon and legend category: the event
/// types 0 to 7 ([`event_type`]), a message 6, the shops 9 to 14 (graphics,
/// body, specialties, performance, car lot, garage), a special place 15.
pub fn key_type(cat: &Catalogue, key: &Key) -> u8 {
    match key.owner {
        Owner::Shop(index) => match cat.shops[index].kind {
            1 => 9,
            2 => 10,
            5 => 11,
            3 => 12,
            4 => 13,
            0 => 14,
            _ => 10,
        },
        Owner::Message(_) => 6,
        Owner::Event(index) => event_type(&cat.events[index]),
        Owner::Place(_) => 15,
    }
}

/// `0x496718`: each key type's label in the language tables (`0x4966A0`):
/// Circuit, Drag, Street X, Drift, Sprint, U.R.L., Special Event, SUV,
/// Special Event, the six shops, Special Event, None.
pub const TYPE_LABELS: [u32; 17] = [
    0x268D_063C,
    0x40C9_1BA7,
    0x0FDA_6758,
    0x59EC_B2C2,
    0xBA61_3729,
    0xB463_77BC,
    0x2E37_E28B,
    0xB463_6FA7,
    0x2E37_E28B,
    0x373D_AD1A,
    0x40C7_F697,
    0xB463_42BA,
    0xD6F5_819B,
    0x93FF_4A6E,
    0x9D53_BD10,
    0x2E37_E28B,
    0x02B9_D089,
];

/// `0x4AC248`: the minimap's indicator for a key type (the
/// `<KIND>INDICATOR_%d` pools of `0x7F6828`): circuit 12 to SUV 18, the
/// showcase 5 for messages and places, the shops' 6 to 11.
pub const MINIMAP_FEATURE: [u8; 17] = [12, 13, 14, 15, 16, 17, 5, 18, 5, 7, 8, 9, 10, 11, 6, 5, 0];

/// `0x532C20` and the rest of `0x533110`: whether a key's owner shows on
/// the maps.
pub fn key_visible(
    cat: &Catalogue,
    lists: &Lists,
    state: &State,
    key: &Key,
    car_chosen: bool,
) -> bool {
    match key.owner {
        Owner::Shop(index) => shop_visible(&cat.shops[index], state, car_chosen),
        Owner::Message(index) => message_available(&cat.objectives[index], state),
        Owner::Event(index) => {
            let event = &cat.events[index];
            event.alternate == 0
                && lists.holds(cat, event.hash)
                && (event.suv != 1 || state.owned_suv)
        }
        Owner::Place(index) => lists.places.iter().flatten().any(|&i| i == index),
    }
}

/// `0x4AC460`: a race indicator is drawn with the sponsor's cross on a
/// sponsor's race, the circuit flag otherwise.
pub fn sponsor_icon(cat: &Catalogue, key: &Key) -> bool {
    matches!(key.owner, Owner::Event(index) if cat.events[index].category == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O8's 59 pickups (`0x34A1E`): the first 400 at stage past 4, flag 58,
    /// its zone `0x215A1C19`; the gate shut by the flag.
    #[test]
    fn the_pickups_are_o8s() {
        let Some(catalogue) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN")
            .ok()
            .and_then(|b| Catalogue::parse(&b))
        else {
            return;
        };
        assert_eq!(catalogue.pickups.len(), 59);
        let first = catalogue.pickups[0];
        assert_eq!(
            (
                first.award,
                first.code,
                first.flag,
                first.parameter,
                first.zone
            ),
            (400, 1, 58, 4, 559_553_561)
        );
        let none = |_: u32| false;
        assert!(!first.open(4, &none, &[]));
        assert!(first.open(5, &none, &[]));
        assert!(!first.open(5, &none, &[58]));
        assert_eq!(catalogue.pickup_at(559_553_561), Some(&first));
        // The whole table: per stage gate, the count and the award, each
        // flag its own; $8,650 in all.
        let mut by_gate = std::collections::BTreeMap::<(u8, u32), (usize, u16)>::new();
        for pickup in &catalogue.pickups {
            let entry = by_gate
                .entry((pickup.code, pickup.parameter))
                .or_insert((0, pickup.award));
            entry.0 += 1;
            assert_eq!(entry.1, pickup.award);
        }
        assert_eq!(
            by_gate.into_iter().collect::<Vec<_>>(),
            vec![
                ((0, 0), (2, 50)),
                ((1, 0), (13, 50)),
                ((1, 1), (14, 50)),
                ((1, 2), (8, 100)),
                ((1, 3), (12, 200)),
                ((1, 4), (10, 400)),
            ]
        );
        let total: u32 = catalogue.pickups.iter().map(|p| u32::from(p.award)).sum();
        assert_eq!(total, 8650);
        let mut flags: Vec<u8> = catalogue.pickups.iter().map(|p| p.flag).collect();
        flags.sort_unstable();
        assert_eq!(flags, (0..59).collect::<Vec<u8>>());
        // Bayview's zones: 59 cash zones (type 19), each its own row, and
        // 56 tip zones (type 18).
        if let Ok(paths) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin") {
            let zones = crate::shops::parse_zones(&paths);
            let cash: Vec<_> = zones.iter().filter(|z| z.kind == 19).collect();
            assert_eq!(cash.len(), 59);
            assert!(cash
                .iter()
                .all(|z| catalogue.pickup_at(z.name_hash).is_some()));
            let mut hashes: Vec<u32> = cash.iter().map(|z| z.name_hash).collect();
            hashes.sort_unstable();
            hashes.dedup();
            assert_eq!(hashes.len(), 59);
            assert_eq!(zones.iter().filter(|z| z.kind == 18).count(), 56);
        }
    }

    /// Code 2 reads the progress record by the hash its parameter holds
    /// (`0x500B80`), not an event's index.
    #[test]
    fn a_code_2_pickup_waits_for_its_hash() {
        let pickup = Pickup {
            award: 50,
            code: 2,
            flag: 3,
            parameter: 0x1234_5678,
            zone: 1,
        };
        let done = |hash: u32| hash == 0x1234_5678;
        assert!(pickup.open(0, &done, &[]));
        assert!(!pickup.open(0, &|_| false, &[]));
        assert!(!pickup.open(0, &done, &[3]));
    }

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn catalogue() -> Option<Catalogue> {
        Catalogue::parse(&std::fs::read(GLOBALB).ok()?)
    }

    /// `0x512FF0`: a shop is found once, on its door's zone, from its stage;
    /// one that must be found (`+0x51`) keys the maps only then; 18 of the
    /// 24 must be (all but the three lots, the crib, Megalow and the
    /// Uniques).
    #[test]
    fn a_shop_is_found_at_its_door_from_its_stage() {
        let Some(cat) = catalogue() else {
            return;
        };
        let must: Vec<&str> = cat
            .shops
            .iter()
            .filter(|shop| shop.discovery != 0)
            .map(|shop| shop.name.as_str())
            .collect();
        assert_eq!(must.len(), 18, "{must:?}");
        let shop = cat
            .shops
            .iter()
            .find(|shop| shop.name == "UC_PERF_SHOP")
            .unwrap();
        assert_eq!((shop.stage, shop.discovery, shop.condition), (2, 1, 0));
        let mut found = Vec::new();
        assert!(!discover(shop, 1, &mut found), "before its stage");
        assert!(found.is_empty());
        let mut state = State {
            stage: 2,
            ..State::default()
        };
        assert!(!shop_emitted(shop, &state), "not found yet");
        assert!(discover(shop, 2, &mut found));
        assert!(!discover(shop, 3, &mut found), "once");
        assert_eq!(found, vec![shop.hash]);
        state.entries.extend(found_entries(&found));
        assert!(shop_emitted(shop, &state));
    }

    #[test]
    fn the_catalogue_reads_the_career_container() {
        let Some(cat) = catalogue() else {
            return;
        };
        assert_eq!(cat.events.len(), 224);
        assert_eq!(cat.shops.len(), 24);
        assert_eq!(cat.objectives.len(), 30);
        assert_eq!(cat.stages.len(), 6);
        assert_eq!(cat.sponsors.len(), 20);
        assert_eq!(cat.places.len(), 28);
        // `o5_progress_spec.json`: the quotas by stage.
        let quotas: Vec<_> = cat
            .stages
            .iter()
            .map(|s| (s.quotas[0], s.suv_quota, s.hidden_cap))
            .collect();
        assert_eq!(
            quotas,
            vec![
                (3, 3, -1),
                (1, 1, -1),
                (2, 3, 4),
                (3, 3, 8),
                (4, 3, 10),
                (4, 4, 10)
            ]
        );
        assert_eq!(cat.stage(5).unwrap().end_hash, FINAL_EVENT);
        // R1's `r1_event_detail.tsv` and N4's chosen walk: S2_CIRCUIT_2,
        // track 4014 forward, two laps, flags 2, traffic 1, $300.
        let walk = &cat.events[175];
        assert_eq!(walk.name, "S2_CIRCUIT_2");
        assert_eq!(
            walk.tracks,
            vec![TrackSlot {
                track: 4014,
                flags: 2,
                laps: 2
            }]
        );
        assert!(!walk.tracks[0].backward());
        assert_eq!((walk.cash, walk.traffic, walk.opponents.len()), (300, 1, 3));
        assert_eq!(walk.zone_hash, 0x02BC_3641);
        let drag = &cat.events[0];
        assert_eq!(drag.name, "S4_SPON_DRAG_7");
        assert_eq!(
            drag.tracks,
            vec![TrackSlot {
                track: 4404,
                flags: 1,
                laps: 1
            }]
        );
        assert_eq!((drag.cash, drag.opponents.len()), (8000, 3));
        assert_eq!(cat.events[86].name, "DDAY_EVENT_A");
        assert_eq!(cat.events[87].name, "DDAY_EVENT_B");
        assert_eq!(cat.events[87].hash, OPENING_EVENT_B);
    }

    #[test]
    fn the_draw_is_the_games_generator() {
        // `0x43C1C0`: the remainder of the old state, then the xorshift.
        let mut rng = Rng::default();
        assert_eq!(rng.draw(7), 0x1234_5678 % 7);
        let s = 0x1234_5678u32 ^ 0x1D87_2B41;
        let t = s ^ (s >> 5);
        assert_eq!(rng.0, t ^ (t << 27) ^ s);
    }

    /// `o5_event_list_spec.json`'s `stage%d_suv%d` fixtures, draws all 0.
    #[test]
    fn the_list_is_the_researchs_at_every_stage() {
        let Some(cat) = catalogue() else {
            return;
        };
        let cases: [(i32, bool, [u32; 4], &[usize], &[usize]); 6] = [
            (0, false, [0, 0, 0, 0], &[65, 146, 64], &[]),
            (1, false, [0, 0, 0, 0], &[188, 60, 40, 150, 147], &[]),
            (
                2,
                true,
                [10, 2, 1, 5],
                &[
                    178, 177, 144, 215, 214, 222, 221, 39, 38, 130, 129, 128, 10, 44, 201, 210,
                    131, 132,
                ],
                &[0, 1, 2],
            ),
            (
                3,
                false,
                [0, 0, 0, 0],
                &[
                    59, 58, 57, 124, 123, 122, 158, 94, 93, 6, 5, 4, 43, 42, 41, 45, 46, 47, 151,
                    168, 186, 187, 223,
                ],
                &[],
            ),
            (
                5,
                false,
                [0, 0, 0, 0],
                &[
                    120, 119, 118, 117, 70, 69, 68, 67, 173, 172, 171, 170, 21, 20, 19, 18, 185,
                    184, 183, 182, 12, 13, 53, 54, 55, 56, 148, 149, 189, 190,
                ],
                &[],
            ),
            (
                5,
                true,
                [10, 2, 1, 5],
                &[
                    120, 119, 118, 117, 70, 69, 68, 67, 173, 172, 171, 170, 21, 20, 19, 18, 185,
                    184, 183, 182, 101, 100, 99, 98, 12, 13, 53, 54, 55, 56, 148, 149, 189, 190,
                    102, 103,
                ],
                &[18, 19],
            ),
        ];
        for (stage, suv, [wins, ten, four, dc], events, places) in cases {
            let mut state = State {
                stage,
                chosen_suv: suv,
                ..State::default()
            };
            state.progress[stage as usize] = StageProgress {
                wins,
                ten,
                four,
                dc: dc as i32,
                ..StageProgress::default()
            };
            let lists = rebuild(&cat, &state, &mut |_| 0);
            let got: Vec<usize> = lists.listed_events().collect();
            assert_eq!(got, events, "stage {stage} suv {suv}");
            let got_places: Vec<usize> = lists.places.iter().flatten().copied().collect();
            assert_eq!(got_places, places, "stage {stage} suv {suv} places");
        }
    }

    /// Stage 0 lists nothing before D-Day's first call opens it
    /// (`+0x873F`, `0x527D30`), and its opening races once it has.
    #[test]
    fn stage_0_waits_on_the_first_call() {
        let Some(cat) = catalogue() else {
            return;
        };
        let closed = State {
            opening_seen: false,
            ..State::default()
        };
        assert_eq!(
            rebuild(&cat, &closed, &mut |_| 0).listed_events().count(),
            0
        );
        let open = State::default();
        assert!(rebuild(&cat, &open, &mut |_| 0).listed_events().count() > 0);
    }

    #[test]
    fn the_final_race_won_empties_every_stage() {
        let Some(cat) = catalogue() else {
            return;
        };
        for stage in [1, 3, 5, 6] {
            let state = State {
                stage,
                entries: vec![Entry {
                    hash: FINAL_EVENT,
                    kind: 0,
                    state: 1,
                }],
                ..State::default()
            };
            assert!(rebuild(&cat, &state, &mut |_| 0)
                .listed_events()
                .next()
                .is_none());
        }
    }

    /// A task's keys (`0x515060`): a magazine's objective at its
    /// photographer's zone, typed a showcase (6, the minimap's star and
    /// `XEE_SHOWCASE`); a unique row's shop at its door; nothing for an
    /// unknown hash or a zone not loaded.
    #[test]
    fn a_task_keys_its_target_alone() {
        let Some(cat) = catalogue() else {
            return;
        };
        let zones: Vec<u32> = cat
            .objectives
            .iter()
            .map(|o| o.zone_hash)
            .chain(cat.shops.iter().map(|s| s.zone_hash))
            .collect();
        // The objectives' `+0x20` is their name's hash (`0x34A16`).
        let shoot = cat
            .objectives
            .iter()
            .position(|o| o.hash == bstring_hash("STAGE_5_SHOW_6_PICTURE"))
            .unwrap();
        let keys = task_keys(&cat, cat.objectives[shoot].hash, &zones);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].owner, Owner::Message(shoot));
        assert_eq!(keys[0].zone_hash, 0x4A5B_6DCC);
        assert_eq!(key_type(&cat, &keys[0]), 6);
        assert_eq!(MINIMAP_FEATURE[6], 5);
        let shop = cat
            .shops
            .iter()
            .position(|s| s.name == "CC_PERF_SHOP")
            .unwrap();
        let keys = task_keys(&cat, cat.shops[shop].hash, &zones);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].owner, Owner::Shop(shop));
        assert_eq!(keys[0].zone_hash, cat.shops[shop].zone_hash);
        assert!(task_keys(&cat, 0x1234_5678, &zones).is_empty());
        assert!(task_keys(&cat, cat.objectives[shoot].hash, &[]).is_empty());
    }

    #[test]
    fn hidden_events_and_unowned_suvs_draw_no_icon() {
        let Some(cat) = catalogue() else {
            return;
        };
        let state = State {
            stage: 5,
            chosen_suv: true,
            ..State::default()
        };
        let lists = rebuild(&cat, &state, &mut |_| 0);
        let zones: Vec<u32> = cat.events.iter().map(|e| e.zone_hash).collect();
        let keys = keys(&cat, &lists, &state, &zones);
        let shown: Vec<_> = keys
            .iter()
            .filter(|key| key_visible(&cat, &lists, &state, key, true))
            .collect();
        assert!(shown.iter().all(|key| match key.owner {
            Owner::Event(index) => cat.events[index].alternate == 0 && cat.events[index].suv != 1,
            _ => true,
        }));
        let owned = State {
            owned_suv: true,
            ..state.clone()
        };
        assert!(keys
            .iter()
            .filter(|key| key_visible(&cat, &lists, &owned, key, true))
            .any(|key| matches!(key.owner, Owner::Event(index) if cat.events[index].suv == 1)));
    }
}
