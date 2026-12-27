//! A career race (item 160's N4, research notes N4a to N4c,
//! `tools/research-next/NEXT.md` "N4 — Bayview career race"): which race a
//! car in free roam is offered, what its prompt says, the race it sets up
//! and what winning it pays.
//!
//! - **The offer** (`0x5EB040`, N4a): the zones of types 13, 14 and 15
//!   (`PathsFreeRoam.bin`'s `0x3414A`, `0x5D9C70`'s mask `0xE000`), each
//!   type's in the file's order, the first holding the car whose key
//!   resolves (`0x527800`), a race's key the first listed event in the
//!   catalogue's own order whose zone is that zone (`0x527780`), so a sprint
//!   listed before a circuit on the same square wins it. The engage button
//!   (`JOY_EVENT_REQUEST_ENGAGE_INFO`, input `0xBF`) opens the prompt on the
//!   key the zone left. Shops, messages and special places resolve too in
//!   the original and stop the search; the port's doors are their own
//!   (`shops`), so only races are read here.
//! - **The prompt** (`UI_EngageRaceDialog`, `0x4B53C0`): the sender (the
//!   first opponent slot's name, `0x512820`), the subject and type (the
//!   race type's label), the reward (`0x500C30`), the distance (the track
//!   record's `+0x98` times `0x791884`, three decimals and the units' word,
//!   the same number for miles and kilometres) and one of the race type's
//!   `ENGAGE_<TYPE>_RANDOM_<n>` lines (`0x512620`).
//! - **The race**: the event's first track (`+0x18`), its laps and way, the
//!   track record's region (`+0x40`) and sprint byte (`+0x85`, a run to a
//!   finish line, `0x89E7B4`).
//! - **The reward** (`0x541420`, N4c): a win, the race's place 1, pays the
//!   race's purse the first time it is won (`+0xD26`, [`pays`]); a loss pays
//!   nothing, nor does a race started from the crib's World Map (`+0xD27`),
//!   whose win counts all the same. The purse
//!   (`0x532E50`, and the prompt's `0x500C30`) is the event's `+0x30`, or,
//!   for a sponsor's race (`+0x34` 1) with a sponsor signed on the stage
//!   (the stage block's `+0xE8`, `+0x7AF8` the stage), that sponsor's
//!   `+0x02` ([`purse`]).

use crate::career::{Catalogue, Event, OpponentSlot, Sponsor};

/// `0x532E50`, `0x500C30`: what a race pays, a sponsor's race (`category`
/// 1) with a sponsor signed its sponsor's per-race sum, any other its own.
pub fn purse(category: u8, cash: i32, signed: Option<&Sponsor>) -> i32 {
    match signed {
        Some(sponsor) if category == 1 => i32::from(sponsor.event_cash),
        _ => cash,
    }
}

/// Whether a career race's win pays its purse and its reputation, and shows
/// the reward page (`0x541420`, `0x500DB0` at `0x4F3FED`): the event not won
/// when the race was entered (the career's `+0xD26`, `0x532EA0`), and the
/// race not started from the crib's World Map (`from_map`, its `+0xD27`,
/// `0x85BA67`: `0x5325E0` sets it, every race start after it clears it,
/// `0x5322E0`, so a Restart's win pays, and a tournament's whose next round
/// was run). The win, its messages and its stage go on either way.
pub fn pays(won_before: bool, from_map: bool) -> bool {
    !won_before && !from_map
}

/// Whether Return to Explore asks for the race's outro (`0x513A50`): not
/// after a race started from the crib's World Map (`+0xD27`, as [`pays`]).
pub fn plays_outro(from_map: bool) -> bool {
    !from_map
}

/// The sponsor signed on `stage` (`sponsors` the save's, by stage), from
/// the catalogue by its hash.
pub fn signed_sponsor<'a>(
    catalogue: &'a Catalogue,
    sponsors: &[u32],
    stage: i32,
) -> Option<&'a Sponsor> {
    let hash = *sponsors.get(usize::try_from(stage).ok()?)?;
    (hash != 0)
        .then(|| {
            catalogue
                .sponsors
                .iter()
                .find(|sponsor| sponsor.hash == hash)
        })
        .flatten()
}

/// `GLOBALB.BUN`'s track records (`0x5D3E40` finds one by `+0x8A`).
const TRACK_CHUNK: u32 = 0x0003_4201;
const TRACK_BYTES: usize = 0x128;
/// `0x791884`: a track's length to the prompt's distance.
pub const DISTANCE_SCALE: f32 = 0.000_625;

/// The zone types that carry the career's keys, in the order searched.
pub const KEY_ZONE_TYPES: [u32; 3] = [13, 14, 15];

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn c_string(bytes: &[u8]) -> String {
    let stop = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..stop]).into_owned()
}

/// A track's record (`0x34201`, `0x128` bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct TrackInfo {
    /// `+0x8A`.
    pub track: i16,
    /// `+0x00`: "(4014) Short Circuit #4".
    pub name: String,
    /// `+0x40`: the region it is raced in, `L4RA` to `L4RG`.
    pub region: String,
    /// `+0x85`: a sprint, run to a finish line (`0x89E7B4`).
    pub sprint: bool,
    /// `+0x98`: the length the prompt shows, in its own units.
    pub length: u32,
    /// `+0xF6`: its group, 1 Bayview's ordinary races, 2 some circuits and
    /// the drifts, 3 the speedways, 6 the test tracks, 7 the online
    /// outruns (`*0x883DAC + 0xF6`, `0x403320`).
    pub group: u8,
    /// `+0x94`: the track's flags (`*0x883DAC + 0x94` while it is raced);
    /// `0x2000` the event friction the mellow mover takes (`0x5A38E0`),
    /// set on the eleven speedway tracks, 4701 to 4705 and 4711 to 4716.
    pub flags: u32,
    /// `+0xE4`: the start's hold on the road goal (`0x413CC0`): -1 on 128
    /// tracks, 0 on 1002, 1003 and 4122.
    pub start_hold: i16,
}

impl TrackInfo {
    /// The prompt's distance, `"%$f %s"` at three decimals (`0x43EDFD`):
    /// the same number whichever word the units option picks.
    pub fn distance(&self, metric: bool) -> String {
        let value = self.length as f32 * DISTANCE_SCALE;
        format!("{value:.3} {}", if metric { "km" } else { "mi" })
    }
}

/// Track `track`'s record, the first of its number (`0x5D3E40`; 4400 has
/// two).
pub fn track_info(globalb: &[u8], track: i16) -> Option<TrackInfo> {
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let id = u32_at(globalb, at)?;
        let size = u32_at(globalb, at + 4)? as usize;
        let payload = at + 8;
        let next = payload.checked_add(size)?;
        if next > globalb.len() {
            return None;
        }
        if id == TRACK_CHUNK {
            return (payload..next.saturating_sub(TRACK_BYTES - 1))
                .step_by(TRACK_BYTES)
                .find_map(|record| {
                    let number = i16::from_le_bytes(
                        globalb.get(record + 0x8A..record + 0x8C)?.try_into().ok()?,
                    );
                    (number == track).then(|| {
                        Some(TrackInfo {
                            track: number,
                            name: c_string(globalb.get(record..record + 0x20)?),
                            region: c_string(globalb.get(record + 0x40..record + 0x48)?),
                            sprint: *globalb.get(record + 0x85)? as i8 != 0,
                            length: u32_at(globalb, record + 0x98)?,
                            flags: u32_at(globalb, record + 0x94)?,
                            group: *globalb.get(record + 0xF6)?,
                            start_hold: i16::from_le_bytes([
                                *globalb.get(record + 0xE4)?,
                                *globalb.get(record + 0xE5)?,
                            ]),
                        })
                    })?
                });
        }
        at = next;
    }
    None
}

/// A zone the offer reads: its type, its name's hash and whether it holds
/// a point (`shops::Zone`'s, `0x5D9BF0`).
pub trait KeyZone {
    fn kind(&self) -> u32;
    fn name_hash(&self) -> u32;
    fn holds(&self, point: [f32; 2]) -> bool;
}

impl KeyZone for crate::shops::Zone {
    fn kind(&self) -> u32 {
        self.kind
    }
    fn name_hash(&self) -> u32 {
        self.name_hash
    }
    fn holds(&self, point: [f32; 2]) -> bool {
        self.contains(point)
    }
}

/// The race offered at `point` (`0x5EB040`, N4a): its zone's index in
/// `zones` and the event's in the catalogue. `listed` is the career's event
/// list (`career::Lists::listed_events`), in any order.
pub fn offer<Z: KeyZone>(
    catalogue: &Catalogue,
    listed: &[usize],
    zones: &[Z],
    point: [f32; 2],
) -> Option<(usize, usize)> {
    KEY_ZONE_TYPES.iter().find_map(|&kind| {
        zones
            .iter()
            .enumerate()
            .filter(|(_, zone)| zone.kind() == kind && zone.holds(point))
            .find_map(|(at, zone)| {
                // `0x527780`: the catalogue's order, not the list's.
                catalogue
                    .events
                    .iter()
                    .find(|event| {
                        event.zone_hash == zone.name_hash() && listed.contains(&event.index)
                    })
                    .map(|event| (at, event.index))
            })
    })
}

/// What the prompt and the race read of an event.
#[derive(Clone, Debug, PartialEq)]
pub struct Race {
    pub event: usize,
    pub hash: u32,
    pub name: String,
    /// `+0x0F`: circuit 0, sprint 1, Street X 2, drag 4, drift 5.
    pub race_type: u8,
    /// `+0x34`: 1 a sponsor's, 2 U.R.L., 3 an ordinary race.
    pub category: u8,
    pub track: TrackInfo,
    pub backward: bool,
    pub laps: u8,
    pub cash: i32,
    pub traffic: u8,
    pub opponents: usize,
    /// The event's opponent slots (`+0x40`, `0x5260B0`): each driver's name,
    /// how its car is chosen, its skill bytes (`career_field`).
    pub slots: Vec<OpponentSlot>,
    /// `+0x0D`: an SUV race, whose opponents' cars are drawn from the
    /// three SUVs (`0x4FEAF0`).
    pub suv: bool,
    /// `+0x7D`: the row of the driver table the racers' pace is read from
    /// (`0x89E804`, `0x783A28`).
    pub driver_table: i8,
    /// The first opponent slot's name, the prompt's sender (`0x512820`)
    /// where the event names none by label.
    pub sender: String,
    /// `+0x84`: the sender's language label, 0 for none (`0x512820`).
    pub sender_label: u32,
    /// `+0x37`: 0 on the races whose prompt says their own line
    /// (`0x512620`).
    pub stage: i8,
    /// The event's track slots, a U.R.L. tournament's rounds (R1,
    /// `career_tournament`), and the round this race is.
    pub rounds: usize,
    pub round: usize,
    /// A Quick Race's (N66, `quick_race`), no career event's: it pays
    /// nothing, keeps nothing and goes back to the main menu.
    pub quick: bool,
    /// The race's difficulty (`0x89E7F4`): a career race's the profile's
    /// Career Difficulty (`0x5322E0`, `career_field::difficulty`), a Quick
    /// Race's its own option.
    pub difficulty: usize,
    /// The race's catch-up (`0x89E7F8`): a Quick Race's its option, a career
    /// race's off (its setup `0x5322E0` writes none, `ai_pace::setup_catchup`,
    /// so free roam's 0 stands).
    pub catch_up: bool,
    /// A Lap KO (`0x89E7B0` 3, `race_knockout`): a Quick Race's circuit
    /// with the option on, never a career race.
    pub knockout: bool,
}

impl Race {
    /// Event `index`'s race on its first track.
    pub fn of(catalogue: &Catalogue, globalb: &[u8], index: usize) -> Option<Race> {
        Self::of_round(catalogue, globalb, index, 0)
    }

    /// Event `index`'s race on its track slot `round` (R1: a tournament's
    /// round record each, `+0x18 + 4 round`).
    pub fn of_round(
        catalogue: &Catalogue,
        globalb: &[u8],
        index: usize,
        round: usize,
    ) -> Option<Race> {
        let event: &Event = catalogue.events.get(index)?;
        let slot = event.tracks.get(round)?;
        let track = track_info(globalb, slot.track)?;
        Some(Race {
            event: index,
            hash: event.hash,
            name: event.name.clone(),
            race_type: event.race_type,
            category: event.category,
            backward: slot.backward(),
            laps: slot.laps.max(1) as u8,
            cash: event.cash,
            traffic: event.traffic,
            opponents: event.opponents.len(),
            slots: event.opponents.clone(),
            suv: event.suv == 1,
            sender_label: event.sender_label,
            stage: event.stage,
            driver_table: event.driver_table,
            sender: event
                .opponents
                .first()
                .map_or_else(String::new, |slot| slot.name.clone()),
            track,
            rounds: event.tracks.len(),
            round,
            quick: false,
            difficulty: crate::career_field::difficulty(),
            catch_up: false,
            knockout: false,
        })
    }

    /// A Quick Race (N66, `0x53FC20` and its kind's setup): the setup's
    /// track, way, laps, traffic, difficulty and catch-up, a circuit-like
    /// race's kind (U.R.L. category 2), the opponents' slots the caller drew
    /// (`quick_race::opponent_slots`), the driver table a drag's
    /// difficulty, else 3 (`0x89E804`), and its Lap KO (`0x89E7B0` 3).
    pub fn quick(
        globalb: &[u8],
        setup: &crate::quick_race::RaceSetup,
        slots: Vec<OpponentSlot>,
    ) -> Option<Race> {
        let race_type = setup.race_type()?;
        let track = track_info(globalb, setup.track as i16)?;
        Some(Race {
            event: usize::MAX,
            hash: 0,
            name: track.name.clone(),
            race_type,
            category: if setup.kind == crate::quick_race::kind::URL {
                2
            } else {
                3
            },
            backward: setup.reverse,
            laps: setup.laps.clamp(1, 255) as u8,
            cash: 0,
            traffic: setup.traffic,
            opponents: slots.len(),
            slots,
            suv: false,
            sender_label: 0,
            stage: -1,
            driver_table: if race_type == 4 {
                setup.difficulty as i8
            } else {
                3
            },
            sender: String::new(),
            track,
            rounds: 1,
            round: 0,
            quick: true,
            difficulty: usize::from(setup.difficulty),
            catch_up: setup.catch_up,
            knockout: setup.lap_knockout,
        })
    }

    /// Whether it runs to a finish line: a sprint's track, or a drag.
    pub fn sprint(&self) -> bool {
        self.track.sprint || self.race_type == 4
    }

    /// The type's label on the map (`MINIMAP_<TYPE>`); the prompt's are
    /// [`Self::subject_labels`]'s.
    pub fn type_label(&self) -> &'static str {
        match self.race_type {
            1 => "MINIMAP_SPRINT",
            2 => "MINIMAP_STREETX",
            4 => "MINIMAP_DRAG",
            5 => "MINIMAP_DRIFT",
            _ if self.category == 2 => "MINIMAP_URL",
            _ => "MINIMAP_CIRCUIT",
        }
    }

    /// The type as the prompt names it, where the language has no word.
    pub fn type_name(&self) -> &'static str {
        match self.race_type {
            1 => "Sprint",
            2 => "Street X",
            4 => "Drag",
            5 => "Drift",
            _ if self.category == 2 => "URL",
            _ => "Circuit",
        }
    }

    /// The prompt's subject and type words (`0x4B53C0`, [`subject_labels`]).
    pub fn subject_labels(&self) -> (&'static str, &'static str) {
        subject_labels(self.category, self.suv, self.race_type)
    }

    /// The prompt's body line's label, drawn as the prompt opens
    /// (`0x512620`, [`body_line`]); `draw(n)` the game's `0x43C1C0(n)`.
    pub fn body_line(&self, draw: &mut dyn FnMut(u32) -> u32) -> Option<String> {
        body_line(
            &self.name,
            self.stage,
            self.suv,
            self.category,
            self.race_type,
            draw,
        )
    }

    /// The prompt's sender (`0x512820`): the event's label in the language
    /// (`+0x84`, the language's `DEFAULT_STRING_ERROR` where it has none, as
    /// `0x4FFA80`), else the first opponent's name.
    pub fn sender_text(&self, word: &dyn Fn(u32) -> Option<String>) -> String {
        if self.sender_label == 0 {
            return self.sender.clone();
        }
        word(self.sender_label)
            .or_else(|| word(DEFAULT_STRING_ERROR))
            .unwrap_or_default()
    }

    /// The prompt's words (N42, N4a, `0x4B53C0`): every key as `0x4FFA80`
    /// and `0x4FFA50` read it, the default string where a file lacks it,
    /// no English in its place ([`DIALOG_KEYS`]): the sender in the line
    /// `SMS_FROM_HEADER` (`0x4B569C`, the name `0x512820`); the subject's
    /// key and the type's by the race's category, SUV byte and type
    /// ([`subject_labels`]), the first in the line
    /// `DEBUG_ASK_ENTER_SUBJECT_HEADER` (`0x4B5535`); the distance at three
    /// decimals and the units' word (`0x4B5422`); the purse `%$d`. The body
    /// is the line drawn as the prompt opened ([`body_line`]), a label
    /// (`0x50C900`), empty where a file lacks it.
    pub fn dialog_text(
        &self,
        metric: bool,
        strings: &crate::language::Strings,
        body: &str,
    ) -> DialogText {
        use crate::sms_data::format_one;
        let (subject, race_type) = self.subject_labels();
        DialogText {
            from: format_one(
                strings.resolve(DIALOG_KEYS.from_line),
                &self.sender_text(&|hash| strings.get(hash).map(str::to_string)),
            ),
            subject: format_one(
                strings.resolve(DIALOG_KEYS.subject_line),
                strings.resolve_label(subject),
            ),
            race_type: strings.resolve_label(race_type).to_string(),
            distance: format!(
                "{:.3} {}",
                self.track.length as f32 * DISTANCE_SCALE,
                strings.resolve(if metric {
                    DIALOG_KEYS.kilometres
                } else {
                    DIALOG_KEYS.miles
                }),
            ),
            purse: crate::feng::money(self.cash.max(0) as u32),
            body: strings.label(body).unwrap_or("").to_string(),
        }
    }

    /// Its purse with `signed` the stage's sponsor ([`purse`]).
    pub fn with_sponsor(mut self, signed: Option<&Sponsor>) -> Self {
        self.cash = purse(self.category, self.cash, signed);
        self
    }

    /// What it pays for `place` (`0x541420`): its purse on a win, nothing
    /// else.
    pub fn reward(&self, place: u32) -> i32 {
        if place == 1 {
            self.cash.max(0)
        } else {
            0
        }
    }
}

/// The prompt's package (N42, N4a), out of `GLOBAL/InGameCommon.bun`.
pub const DIALOG_PACKAGE: &str = "UI_EngageRaceDialog.fng";
/// The objects `0x4B53C0` writes: the sender, the subject, the race type, the
/// distance, the purse, the body, the map's image, and the two buttons.
pub const DIALOG_FROM: u32 = 0xFECE_D617;
pub const DIALOG_SUBJECT: u32 = 0x2C16_7533;
pub const DIALOG_TYPE: u32 = 0x15E1_351B;
pub const DIALOG_DISTANCE: u32 = 0x080C_9DAA;
pub const DIALOG_PURSE: u32 = 0xB54B_81A7;
pub const DIALOG_BODY: u32 = 0xDE07_5B62;
pub const DIALOG_MAP: u32 = 0x0F36_5871;
pub const DIALOG_ACCEPT: u32 = 0xD72F_002A;
pub const DIALOG_DECLINE: u32 = 0x6385_7DE0;
/// A button's `HIGHLIGHT` loop, ms.
pub const HIGHLIGHT_LOOP_MS: f32 = 1200.0;

/// The prompt's words, in the original's formats: `SMS_FROM_HEADER` and
/// `DEBUG_ASK_ENTER_SUBJECT_HEADER` filled, the race type's label, the
/// distance `"%$f %s"`, the purse `%$d`, and the body line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DialogText {
    pub from: String,
    pub subject: String,
    pub race_type: String,
    pub distance: String,
    pub purse: String,
    pub body: String,
}

/// The keys `0x4B53C0` reads its lines by.
pub struct DialogKeys {
    /// `SMS_FROM_HEADER`, "From: %s" (`0x4B569C`).
    pub from_line: u32,
    /// `DEBUG_ASK_ENTER_SUBJECT_HEADER`, "Subject: %s" (`0x4B5535`).
    pub subject_line: u32,
    /// The units' words by `0x83AA1A` (`0x4B5422`, `0x4B5427`):
    /// `UI_KILOMETERS_ABBR` when metric, `UI_MILES_ABBR` when not.
    pub kilometres: u32,
    pub miles: u32,
}

pub const DIALOG_KEYS: DialogKeys = DialogKeys {
    from_line: 0x9F29_D70D,
    subject_line: 0x17EA_64F8,
    kilometres: 0xB5D6_40B1,
    miles: 0xB5D6_40B1u32.wrapping_add(0xF664_0E9B),
};

/// `UI_EngageRaceDialog.fng` as `0x4B53C0` fills it: its six fields, the
/// track's map on its image (`TRACKMAP<track>`, `map`), and the focused
/// button's `HIGHLIGHT` (the other's `UNHIGHLIGHT`); Decline first
/// (`0x35F8620B`).
pub fn dialog_changes(
    text: &DialogText,
    map: Option<u32>,
    accept: bool,
    pulse_ms: f32,
) -> crate::feng::Changes {
    use crate::feng::feng_hash;
    let mut changes = crate::feng::Changes::default();
    for (object, value) in [
        (DIALOG_FROM, &text.from),
        (DIALOG_SUBJECT, &text.subject),
        (DIALOG_TYPE, &text.race_type),
        (DIALOG_DISTANCE, &text.distance),
        (DIALOG_PURSE, &text.purse),
        (DIALOG_BODY, &text.body),
    ] {
        changes.by_hash.entry(object).or_default().text = Some(value.clone());
    }
    match map {
        Some(texture) => changes.by_hash.entry(DIALOG_MAP).or_default().texture = Some(texture),
        None => changes.by_hash.entry(DIALOG_MAP).or_default().hidden = Some(true),
    }
    let (highlight, unhighlight) = (feng_hash("HIGHLIGHT"), feng_hash("UNHIGHLIGHT"));
    for (object, focused) in [(DIALOG_ACCEPT, accept), (DIALOG_DECLINE, !accept)] {
        changes.by_hash.entry(object).or_default().script = Some(if focused {
            (highlight, pulse_ms.rem_euclid(HIGHLIGHT_LOOP_MS))
        } else {
            (unhighlight, 0.0)
        });
    }
    changes
}

/// The language's fallback string (`0x4FFA80`'s second lookup).
pub const DEFAULT_STRING_ERROR: u32 = 0xC01A_6F63;

/// `0x4B53C0`: the prompt's subject (`DEBUG_ASK_ENTER_SUBJECT_HEADER`'s
/// `%s`) and type labels. An SUV race (`+0x0D` 1) or an ordinary one
/// (`+0x34` 3) by its type, the circuit's for a type it lacks; else a
/// U.R.L. race (2) its own; else a sponsor's (1) its sponsored type's
/// subject over the type's word; else (D-Day's 0) the circuit's.
pub fn subject_labels(category: u8, suv: bool, race_type: u8) -> (&'static str, &'static str) {
    const CIRCUIT: (&str, &str) = ("DEBUG_ASK_ENTER_CIRCUIT_SUBJECT", "MINIMAP_CIRCUIT");
    if suv || category == 3 {
        match race_type {
            1 => ("DEBUG_ASK_ENTER_SPRINT_SUBJECT", "MINIMAP_SPRINT"),
            2 => ("ASK_ENTER_SHORT_TRACK_SUBJECT", "MINIMAP_STREETX"),
            4 => ("ASK_ENTER_DRAG_SUBJECT", "MINIMAP_DRAG"),
            5 => ("ASK_ENTER_DRIFT_SUBJECT", "MINIMAP_DRIFT"),
            _ => CIRCUIT,
        }
    } else if category == 2 {
        ("ASK_ENTER_URL_SUBJECT", "MINIMAP_URL")
    } else if category == 1 {
        match race_type {
            0 => ("ASK_ENTER_SPON_CIRCUIT_SUBJECT", "MINIMAP_CIRCUIT"),
            1 => ("ASK_ENTER_SPON_SPRINT_SUBJECT", "MINIMAP_SPRINT"),
            2 => ("ASK_ENTER_SPON_SHORT_TRACK_SUBJECT", "MINIMAP_STREETX"),
            4 => ("ASK_ENTER_SPON_DRAG_SUBJECT", "MINIMAP_DRAG"),
            5 => ("ASK_ENTER_SPON_DRIFT_SUBJECT", "MINIMAP_DRIFT"),
            _ => CIRCUIT,
        }
    } else {
        CIRCUIT
    }
}

/// `0x512620`'s random lines: the format and how many it draws from.
pub const SUV_LINES: (&str, u32) = ("ENGAGE_SUV_RANDOM_%d", 9);
/// A sponsor's race's by type (0 to 5; type 3 has none).
pub const SPONSOR_LINES: [Option<(&str, u32)>; 6] = [
    Some(("ENGAGE_SPON_CIRCUIT_RANDOM_%d", 11)),
    Some(("ENGAGE_SPON_SPRINT_RANDOM_%d", 10)),
    Some(("ENGAGE_SPON_STREET_RANDOM_%d", 10)),
    None,
    Some(("ENGAGE_SPON_DRAG_RANDOM_%d", 8)),
    Some(("ENGAGE_SPON_DRIFT_RANDOM_%d", 11)),
];
pub const URL_LINES: (&str, u32) = ("ENGAGE_URL_RANDOM_%d", 12);
/// Any other race's by type.
pub const RACE_LINES: [Option<(&str, u32)>; 6] = [
    Some(("ENGAGE_CIRCUIT_RANDOM_%d", 18)),
    Some(("ENGAGE_SPRINT_RANDOM_%d", 15)),
    Some(("ENGAGE_STREET_RANDOM_%d", 14)),
    None,
    Some(("ENGAGE_DRAG_RANDOM_%d", 12)),
    Some(("ENGAGE_DRIFT_RANDOM_%d", 13)),
];
/// A race's own line, its name filled in (`+0x37` 0).
pub const OWN_LINE: &str = "ENGAGE_%s";

/// `0x512620`: the prompt's body line's label. An event with `+0x37` 0
/// (the three opening races) says its own, `ENGAGE_<name>`; else an SUV
/// race one of the SUV lines, a sponsor's one of its type's sponsored
/// lines, a U.R.L. race one of U.R.L.'s, any other one of its type's, the
/// line `draw(count) + 1`. `None` for a type with no lines (3).
pub fn body_line(
    name: &str,
    stage: i8,
    suv: bool,
    category: u8,
    race_type: u8,
    draw: &mut dyn FnMut(u32) -> u32,
) -> Option<String> {
    if stage == 0 {
        return Some(OWN_LINE.replace("%s", name));
    }
    let lines = if suv {
        Some(SUV_LINES)
    } else if category == 1 {
        *SPONSOR_LINES.get(usize::from(race_type))?
    } else if category == 2 {
        Some(URL_LINES)
    } else {
        *RACE_LINES.get(usize::from(race_type))?
    };
    let (format, count) = lines?;
    Some(format.replace("%d", &(draw(count) + 1).to_string()))
}

/// The races a Developer row can start (ours, for test runs):
/// every event raced in a region the port holds, in the catalogue's order;
/// not the two `DDAY` events, free roam's own track 4000.
pub fn startable(catalogue: &Catalogue, globalb: &[u8], held: &dyn Fn(&str) -> bool) -> Vec<Race> {
    (0..catalogue.events.len())
        .filter_map(|index| Race::of(catalogue, globalb, index))
        .filter(|race| race.track.track != 4000 && held(&race.track.region))
        .collect()
}

impl TrackInfo {
    /// Its name without the number the record leads with: "Short Circuit
    /// #4".
    pub fn title(&self) -> &str {
        match self.name.split_once(") ") {
            Some((_, rest)) if self.name.starts_with('(') => rest,
            _ => &self.name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A race from the crib's World Map pays nothing and has no outro; the
    /// same race engaged in the world, or restarted, pays its first win and
    /// has one (`0x541420`, `0x513A50`).
    #[test]
    fn the_crib_maps_race_pays_nothing() {
        assert!(pays(false, false) && plays_outro(false));
        assert!(!pays(false, true) && !plays_outro(true));
        // Won before: nothing more to pay, wherever it was started.
        assert!(!pays(true, false) && !pays(true, true));
    }

    /// The prompt's package holds every object `0x4B53C0` writes, and the
    /// buttons run their `HIGHLIGHT` and `UNHIGHLIGHT`.
    #[test]
    fn the_dialog_is_the_originals_package() {
        let Ok(raw) = std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun") else {
            return;
        };
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let (_, body) = crate::feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(DIALOG_PACKAGE))
            .unwrap();
        let package = crate::feng::Package::parse(&body);
        assert_eq!(package.objects.len(), 95);
        let has = |hash: u32| package.objects.iter().find(|object| object.hash == hash);
        for object in [
            DIALOG_FROM,
            DIALOG_SUBJECT,
            DIALOG_TYPE,
            DIALOG_DISTANCE,
            DIALOG_PURSE,
            DIALOG_BODY,
            DIALOG_MAP,
        ] {
            assert!(has(object).is_some(), "{object:08X}");
        }
        for button in [DIALOG_ACCEPT, DIALOG_DECLINE] {
            let button = has(button).unwrap();
            for script in ["HIGHLIGHT", "UNHIGHLIGHT"] {
                assert!(button.script(crate::feng::feng_hash(script)).is_some());
            }
        }
        let changes = dialog_changes(&DialogText::default(), None, false, 1300.0);
        assert_eq!(
            changes.by_hash[&DIALOG_DECLINE].script,
            Some((crate::feng::feng_hash("HIGHLIGHT"), 100.0))
        );
        assert_eq!(changes.by_hash[&DIALOG_MAP].hidden, Some(true));
    }

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    const PATHS: &str = "../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin";

    fn data() -> Option<(Vec<u8>, Catalogue, Vec<crate::shops::Zone>)> {
        let globalb = std::fs::read(GLOBALB).ok()?;
        let catalogue = Catalogue::parse(&globalb)?;
        let zones = crate::shops::parse_zones(&std::fs::read(PATHS).ok()?);
        Some((globalb, catalogue, zones))
    }

    /// N4a's chosen walk: S2_CIRCUIT_2 on track 4014, "(4014) Short
    /// Circuit #4" in L4RA, 3001 long: "1.876 mi", the same number in km.
    #[test]
    fn the_walk_reads_its_track_and_prompt() {
        let Some((globalb, catalogue, _)) = data() else {
            return;
        };
        let race = Race::of(&catalogue, &globalb, 175).unwrap();
        assert_eq!(race.name, "S2_CIRCUIT_2");
        assert_eq!(race.track.name, "(4014) Short Circuit #4");
        assert_eq!(race.track.title(), "Short Circuit #4");
        assert_eq!(race.track.region, "L4RA");
        assert!(!race.track.sprint && !race.backward && !race.sprint());
        assert_eq!(
            (race.laps, race.cash, race.traffic, race.opponents),
            (2, 300, 1, 3)
        );
        assert_eq!(race.sender, "Ryan");
        // The race carries the event's three slots, the first the sender's,
        // each driver's difficulty bytes, and no SUV roster.
        assert_eq!(race.slots.len(), race.opponents);
        assert_eq!(race.slots[0].name, race.sender);
        assert!(race.slots.iter().all(|slot| slot.behavior == 1));
        assert!(!race.suv && (0..=3).contains(&race.driver_table));
        assert_eq!(race.track.distance(false), "1.876 mi");
        assert_eq!(race.track.distance(true), "1.876 km");
        assert_eq!(race.type_name(), "Circuit");
        assert_eq!(race.type_label(), "MINIMAP_CIRCUIT");
        let body = race.body_line(&mut |n| n - 1).unwrap();
        assert_eq!(body, "ENGAGE_CIRCUIT_RANDOM_18");
        assert_eq!(
            race.subject_labels(),
            ("DEBUG_ASK_ENTER_CIRCUIT_SUBJECT", "MINIMAP_CIRCUIT")
        );
        assert_eq!(
            (race.reward(1), race.reward(2), race.reward(4)),
            (300, 0, 0)
        );
    }

    /// `0x532E50`: a sponsor's race pays the signed sponsor's per-race sum,
    /// any other race its own; with none signed, its own.
    #[test]
    fn a_sponsors_race_pays_the_sponsors_sum() {
        let Some((globalb, catalogue, _)) = data() else {
            return;
        };
        let sponsor = catalogue
            .sponsors
            .iter()
            .find(|sponsor| sponsor.event_cash > 0)
            .expect("a sponsor");
        let index = catalogue
            .events
            .iter()
            .position(|event| event.category == 1)
            .expect("a sponsor's race");
        let race = Race::of(&catalogue, &globalb, index).unwrap();
        assert_eq!(race.clone().with_sponsor(None).cash, race.cash);
        let paid = race.clone().with_sponsor(Some(sponsor));
        assert_eq!(paid.reward(1), i32::from(sponsor.event_cash));
        let ordinary = Race::of(&catalogue, &globalb, 175).unwrap();
        assert_eq!(ordinary.with_sponsor(Some(sponsor)).reward(1), 300);
        let sponsors = [0, sponsor.hash];
        assert!(signed_sponsor(&catalogue, &sponsors, 0).is_none());
        assert_eq!(signed_sponsor(&catalogue, &sponsors, 1), Some(sponsor));
        assert!(signed_sponsor(&catalogue, &sponsors, 2).is_none());
    }

    /// Every career race resolves its track's record, and the regions are
    /// the six the research counts (R1: 60/9/12/3/8/13 by folder, the URL
    /// in Region G).
    #[test]
    fn every_race_finds_its_track() {
        let Some((globalb, catalogue, _)) = data() else {
            return;
        };
        let mut regions = std::collections::BTreeMap::<String, usize>::new();
        for index in 0..catalogue.events.len() {
            let event = &catalogue.events[index];
            if event.tracks.first().is_some_and(|slot| slot.track == 4000) {
                continue; // the two DDAY events, free roam's own
            }
            let race = Race::of(&catalogue, &globalb, index)
                .unwrap_or_else(|| panic!("{} has no track record", event.name));
            *regions.entry(race.track.region.clone()).or_default() += 1;
        }
        for region in ["L4RA", "L4RB", "L4RC", "L4RD", "L4RF", "L4RG"] {
            assert!(regions.contains_key(region), "{regions:?}");
        }
        // Sprints are what their track says: City Sprint #1 is one.
        let sprint = track_info(&globalb, 4101).unwrap();
        assert!(sprint.sprint, "{sprint:?}");
        // The event friction's flag (`+0x94 & 0x2000`) is the speedway's:
        // Industrial #1 to #5 and Airport #1 to #6, not its tuning tracks
        // nor a Bayview race.
        let flagged = |track: i16| track_info(&globalb, track).unwrap().flags & 0x2000 != 0;
        for track in (4701..=4705).chain(4711..=4716) {
            assert!(flagged(track), "{track}");
        }
        for track in [4101, 4706, 4707, 4708, 4709] {
            assert!(!flagged(track), "{track}");
        }
        // The road goal's start hold (`+0xE4`, `0x413CC0`): -1 but on 1002,
        // 1003 and 4122.
        let hold = |track: i16| track_info(&globalb, track).map(|info| info.start_hold);
        assert_eq!(hold(4001), Some(-1));
        assert_eq!(hold(4122), Some(0));
    }

    /// Every race the port can start has, in its region's files, the way it
    /// is raced: a grid of at least two, a start line, a finish line on a
    /// sprint, and a route through its paths with its own barriers closed
    /// (`race_route`). Prints the ones that do not, for test runs.
    #[test]
    fn every_startable_race_has_its_grid_lines_and_route() {
        let Some((globalb, catalogue, _)) = data() else {
            return;
        };
        let races = startable(&catalogue, &globalb, &|name| {
            crate::track_region::held(name).is_some()
        });
        assert!(races.len() > 100, "{}", races.len());
        let mut problems = Vec::new();
        for race in &races {
            let region = crate::track_region::held(&race.track.region).unwrap();
            let root = "../nfsu2";
            let Ok(markers) =
                std::fs::read(format!("{root}/{}/TrackPosMarkersAll.bin", region.routes))
            else {
                return;
            };
            let markers = crate::test_track::parse_markers(&markers);
            let id = race.track.track as u32;
            match crate::test_track::Track::raced(&markers, id, race.backward) {
                Some(track)
                    if track.grid.len() >= 2 && (!race.sprint() || track.finish.is_some()) => {}
                Some(track) => problems.push(format!(
                    "{} {} grid {} finish {}",
                    race.name,
                    id,
                    track.grid.len(),
                    track.finish.is_some()
                )),
                None => problems.push(format!("{} {} no grid or start line", race.name, id)),
            }
            let route = std::fs::read(format!("{root}/{}/Paths{id}.bin", region.routes))
                .ok()
                .and_then(|bytes| crate::race_route::Paths::parse(&bytes))
                .and_then(|paths| {
                    let active = crate::race_barriers::group_names(id as u16)
                        .map(|name| crate::career::bstring_hash(&name));
                    crate::race_route::RaceRoute::build_way(
                        paths,
                        id as u16,
                        &active,
                        race.backward,
                    )
                });
            if route.is_none() {
                problems.push(format!(
                    "{} {} no route {}",
                    race.name,
                    id,
                    if race.backward { "backward" } else { "forward" }
                ));
            }
        }
        println!("{} races, {} problems", races.len(), problems.len());
        for problem in &problems {
            println!("  {problem}");
        }
        assert!(problems.len() * 10 < races.len(), "{problems:#?}");
    }

    /// N4a: EV_80 is `[-282, -274) x [93, 101)`; with the circuit alone
    /// listed it is offered, with S4_SPRINT_15 also listed the sprint, the
    /// table's earlier, wins; nothing listed, nothing.
    #[test]
    fn the_offer_takes_the_catalogues_first_listed_event() {
        let Some((_, catalogue, zones)) = data() else {
            return;
        };
        let inside = [-278.0, 97.0];
        let (zone, event) = offer(&catalogue, &[175], &zones, inside).unwrap();
        assert_eq!(zones[zone].name_hash, 0x02BC_3641);
        assert_eq!(event, 175);
        let sprint = catalogue
            .events
            .iter()
            .position(|event| event.name == "S4_SPRINT_15")
            .unwrap();
        assert!(sprint < 175);
        assert_eq!(
            offer(&catalogue, &[175, sprint], &zones, inside).map(|(_, e)| e),
            Some(sprint)
        );
        assert_eq!(offer(&catalogue, &[], &zones, inside), None);
        // The lower corner is in, the upper out.
        assert!(offer(&catalogue, &[175], &zones, [-282.0, 93.0]).is_some());
        assert!(offer(&catalogue, &[175], &zones, [-274.0, 101.0]).is_none());
    }
}
