//! Quick Race's track list (research note N66, `n66_tracks_spec.json`, R1's
//! eligibility `0x4987C0` in `tools/research-races/RACES.md`): which tracks
//! a mode lists, which of them are locked, the order, the remembered
//! selection, the browse and what the screen shows of the selected one.
//!
//! - **The list** (`0x4CDED0`, `0x4B4C10`): the track records
//!   (`GLOBALB.BUN`'s `0x34201`, `0x128` bytes) in their order, admitted by
//!   R1's eligibility ([`eligible`]), locked ones too, then partitioned
//!   stably so the unlocked come first ([`partition`]).
//! - **The lock** (`0x5156F0` -> `0x5143C0`, [`unlocked`]): a track is
//!   unlocked when some career event (`0x34A11`) lists it among its track
//!   slots and, for each such event's first matching slot, the slot's flag
//!   2 is set or the event is done (its progress byte 6 is 1). No such event
//!   is locked. The direction argument is never read. The global byte
//!   `0x838464` (the debug unlock) bypasses it; the port has none.
//! - **The selection** (`0x4CDF7F`..`0x4CE164`, [`initial`]): a saved id of
//!   0 takes the first row; another takes its row, or the first when it is
//!   missing or locked; the record gets the row's id and keeps its saved
//!   direction.
//! - **The input** (`0x4E3270`, `0x4EFA10`; [`TrackScreen::message`]): Left
//!   and Right move without wrapping, locked rows browsable, a move writing
//!   the row's id and direction to the record; Accept needs a row and an
//!   unlocked one and dims the screen, the step after (`0xE1FDE1D1`) going
//!   forward; Back the same, back.
//! - **What it shows** (`0x4CE170`, `0x4CE336`): the row's place and the
//!   count, the length (the record's `+0x98`, whole metres, times 0.001,
//!   and 0.62137 more for miles, two decimals and the unit's word), the
//!   race's record label by kind, and the comment `QR_TRACK_<id>_COMMENT`.
//! - **The map** (`0x4EFC28`, [`map_due`]): `TRACKS/TRACKMAP<id>.bin`'s
//!   `TRACKMAP<id>` is asked for once the selection has stood 0.3 s.

use crate::front_end::message;
use crate::quick_race::{kind, TrackFacts};

const TRACK_CHUNK: u32 = 0x0003_4201;
const TRACK_BYTES: usize = 0x128;

/// A track record, what the list reads of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// `+0x8A`.
    pub id: i16,
    /// `+0x00`.
    pub name: String,
    /// `+0x40`: `L4RA` and the rest.
    pub region: String,
    /// `+0x7C`: its place's icon (`0x4984B0`): 0 to 4 Bayview's
    /// districts, 5 the mode's own.
    pub location: u32,
    /// `+0x80`: the drift's type.
    pub drift_type: u32,
    /// `+0x85`: a sprint.
    pub sprint: bool,
    /// `+0x86`: it runs backward too.
    pub reverse: bool,
    /// `+0x88`: nonzero takes it out of every list.
    pub disabled: u8,
    /// `+0x94`: the quick modes' bits.
    pub flags: u32,
    /// `+0x98`: signed whole metres (`0x4CE361`'s `FILD`).
    pub length: i32,
    /// `+0x9C`, `+0xA0`: the default best times, forward and backward, ms
    /// read as `0x502AA0` reads them into ticks
    /// (`race_records::default_ticks`), and `+0xA4`, `+0xA8` the default
    /// best scores; 0 for every track.
    pub default_ticks: [i32; 2],
    pub default_scores: [i32; 2],
}

impl Track {
    pub fn facts(&self) -> TrackFacts {
        TrackFacts {
            id: self.id,
            reverse: self.reverse,
            drift_type: self.drift_type,
        }
    }
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn c_string(bytes: &[u8]) -> String {
    let stop = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..stop]).into_owned()
}

/// Every track record of `GLOBALB.BUN`, in its order (`0x5D3E80`).
pub fn tracks(globalb: &[u8]) -> Vec<Track> {
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let (Some(id), Some(size)) = (u32_at(globalb, at), u32_at(globalb, at + 4)) else {
            break;
        };
        let payload = at + 8;
        let next = payload.saturating_add(size as usize);
        if next > globalb.len() {
            break;
        }
        if id == TRACK_CHUNK {
            return (payload..next.saturating_sub(TRACK_BYTES - 1))
                .step_by(TRACK_BYTES)
                .filter_map(|record| {
                    let r = globalb.get(record..record + TRACK_BYTES)?;
                    Some(Track {
                        id: i16::from_le_bytes([r[0x8A], r[0x8B]]),
                        name: c_string(&r[..0x20]),
                        region: c_string(&r[0x40..0x48]),
                        location: u32_at(r, 0x7C)?,
                        drift_type: u32_at(r, 0x80)?,
                        sprint: r[0x85] as i8 != 0,
                        reverse: r[0x86] == 1,
                        disabled: r[0x88],
                        flags: u32_at(r, 0x94)?,
                        length: u32_at(r, 0x98)? as i32,
                        default_ticks: [ms_ticks(u32_at(r, 0x9C)?), ms_ticks(u32_at(r, 0xA0)?)],
                        default_scores: [u32_at(r, 0xA4)? as i32, u32_at(r, 0xA8)? as i32],
                    })
                })
                .collect();
        }
        at = next;
    }
    Vec::new()
}

/// A default best time's ms, an `f32`'s bits, in ticks.
fn ms_ticks(bits: u32) -> i32 {
    crate::race_records::default_ticks(f32::from_bits(bits))
}

/// A locked track's icon, `GENERIC_LOCK_ICON` in `FrontB.lzc`.
pub const LOCKED_ICON: u32 = 0xF057_04AC;
/// The icon of a place none of the others names, `UI_ICON_DEBUG`
/// (`GLOBALB.BUN`).
pub const NO_ICON: u32 = 0x74CE_8C0B;
/// Places 0 to 4's icons (`GLOBALB.BUN`): `LOCATION_ICON_UPPER_CLA`,
/// `_CITY_CORE`, `_SUBURBAN_`, `_INDUSTRIA` and `_AIRPORT`.
pub const LOCATION_ICONS: [u32; 5] = [
    0xB5A6_33A0,
    0x79CE_AD40,
    0x4B93_8E3C,
    0x4FDE_6FEB,
    0x6BA3_1820,
];
/// Place 5's icons by the quick kind (`FrontB.lzc`), the names upper-cased
/// and hashed (`0x50B9C0`): `Track_Icon_Drag` (2), `Track_Icon_Drift` (3),
/// `Track_Icon_U_Racing_League` (4) and `Track_Icon_Short_Track` (10).
pub const MODE_ICONS: [(u32, u32); 4] = [
    (2, 0x9574_FA59),
    (3, 0x4414_67B4),
    (4, 0xC5FA_3835),
    (10, 0x2B36_255F),
];

/// Every icon [`icon`] can name, for the front end's boot to upload
/// (`front_end_menu::row_icons`): without them the track strip drew an
/// empty frame on the device, in Quick Race and LAN Create Game alike
/// (v91.3's screenshots).
pub fn icons() -> impl Iterator<Item = u32> {
    [LOCKED_ICON, NO_ICON]
        .into_iter()
        .chain(LOCATION_ICONS)
        .chain(MODE_ICONS.iter().map(|&(_, hash)| hash))
}

/// A row's icon in the screen's strip (`0x4CDED0`'s loop, `0x4984B0`): a
/// locked row the lock, else its place's (`+0x7C`), place 5 the quick
/// kind's own (Drag, Drift, U.R.L., Street X), anything else
/// `UI_ICON_DEBUG`. The original falls back to that one too when the pack
/// has no texture by the hash (`0x4901D0`); every one of these is shipped.
pub fn icon(track: &Track, locked: bool, quick_kind: u32) -> u32 {
    if locked {
        return LOCKED_ICON;
    }
    match track.location {
        place @ 0..=4 => LOCATION_ICONS[place as usize],
        5 => MODE_ICONS
            .iter()
            .find(|(kind, _)| *kind == quick_kind)
            .map_or(NO_ICON, |&(_, hash)| hash),
        _ => NO_ICON,
    }
}

/// `0x4987C0(track, 0)`: R1's eligibility of a track for a kind, a local
/// session's (the second argument 0).
pub fn eligible(track: &Track, quick_kind: u32) -> bool {
    if track.disabled != 0 || quick_kind > 12 {
        return false;
    }
    let bit = |n: u32| track.flags & (1 << n) != 0;
    match quick_kind {
        0 => bit(0),
        1 => bit(2),
        2 => bit(1),
        3 => bit(3),
        4 => bit(13),
        5 => bit(12),
        8 | 9 => bit(4),
        10 => bit(11),
        12 => track.flags & 5 != 0,
        _ => false,
    }
}

/// One career event's track slots, as the lock reads them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventTracks {
    pub hash: u32,
    /// Each slot's track and flags byte.
    pub slots: Vec<(i16, u8)>,
}

/// `0x5143C0(1, track)`: a career event holding the track whose first
/// matching slot has flag 2, or which is done.
pub fn unlocked(events: &[EventTracks], track: i16, done: &dyn Fn(u32) -> bool) -> bool {
    events.iter().any(|event| {
        event
            .slots
            .iter()
            .find(|(id, _)| *id == track)
            .is_some_and(|&(_, flags)| flags & 2 != 0 || done(event.hash))
    })
}

/// A row of the list (`0x4B4C10`'s `0x30` bytes): the record and its lock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub track: Track,
    pub locked: bool,
    /// `+0x10`: the direction a move writes, 0 as built.
    pub direction: u32,
}

/// The stable partition (`0x43E650`, `0x43BF40`): the unlocked first, each
/// part in its order.
pub fn partition(locked: &[bool]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..locked.len()).filter(|&i| !locked[i]).collect();
    order.extend((0..locked.len()).filter(|&i| locked[i]));
    order
}

/// `0x4CDED0`: the kind's rows.
pub fn list(
    tracks: &[Track],
    quick_kind: u32,
    events: &[EventTracks],
    done: &dyn Fn(u32) -> bool,
) -> Vec<Row> {
    let admitted: Vec<&Track> = tracks.iter().filter(|t| eligible(t, quick_kind)).collect();
    let locked: Vec<bool> = admitted
        .iter()
        .map(|t| !unlocked(events, t.id, done))
        .collect();
    partition(&locked)
        .into_iter()
        .map(|i| Row {
            track: admitted[i].clone(),
            locked: locked[i],
            direction: 0,
        })
        .collect()
}

/// `0x4CDF7F`: the first selection for a saved id and direction: the row,
/// and the record's id and direction after (`view` the online viewer's,
/// `UI_OL_ViewTrack`, which writes nothing).
pub fn initial(
    locked: &[bool],
    ids: &[i16],
    saved: i16,
    direction: u32,
    view: bool,
) -> (usize, i16, u32) {
    let found = (saved != 0)
        .then(|| ids.iter().position(|&id| id == saved))
        .flatten()
        .filter(|&at| !locked[at]);
    let index = found.unwrap_or(0);
    let track = if view {
        saved
    } else {
        ids.get(index).copied().unwrap_or(saved)
    };
    (index, track, direction)
}

/// What the track screen's input asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    None,
    Accept,
    Back,
}

/// What a message did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackStep {
    Stay,
    /// The selection moved: the record takes `(id, direction)`.
    Moved(i16, u32),
    /// Accept or Back waits on the dim script.
    Dim,
    Forward,
    Back,
}

/// The track screen's state: the selected row and what waits on the dim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackScreen {
    pub index: usize,
    pub pending: Pending,
}

impl TrackScreen {
    /// `0x4E3270` and `0x4EFA10`: one message over `rows`.
    pub fn message(&mut self, message: u32, rows: &[Row]) -> TrackStep {
        match message {
            message::LEFT if self.index > 0 => {
                self.index -= 1;
                let row = &rows[self.index];
                TrackStep::Moved(row.track.id, row.direction)
            }
            message::RIGHT if self.index + 1 < rows.len() => {
                self.index += 1;
                let row = &rows[self.index];
                TrackStep::Moved(row.track.id, row.direction)
            }
            message::ACCEPT | message::PRESS_ACCEPT => {
                if rows.get(self.index).is_some_and(|row| !row.locked) {
                    self.pending = Pending::Accept;
                    TrackStep::Dim
                } else {
                    TrackStep::Stay
                }
            }
            message::BACK => {
                self.pending = Pending::Back;
                TrackStep::Dim
            }
            message::NAVIGATE => match std::mem::replace(&mut self.pending, Pending::None) {
                Pending::Accept => TrackStep::Forward,
                Pending::Back => TrackStep::Back,
                Pending::None => TrackStep::Stay,
            },
            _ => TrackStep::Stay,
        }
    }
}

/// `0x78435C` and `0x78F754`: metres to kilometres, kilometres to miles.
pub const METRES_TO_KM: f32 = 0.001;
pub const KM_TO_MILES: f32 = 0.621_37;
/// The units' words: miles and kilometres.
pub const MILES: u32 = 0xAC3A_4F4C;
pub const KILOMETRES: u32 = 0xB5D6_40B1;

/// `0x4CE336`: the length's number and whether it is in miles (the speed
/// units byte `0x83AA1A` 0).
pub fn length(metres: i32, units: u8) -> (f32, bool) {
    let km = metres as f32 * METRES_TO_KM;
    if units == 0 {
        (km * KM_TO_MILES, true)
    } else {
        (km, false)
    }
}

/// The length as the screen prints it (`%$.2f %s`).
pub fn length_text(metres: i32, units: u8, word: &dyn Fn(u32) -> String) -> String {
    let (value, miles) = length(metres, units);
    format!(
        "{value:.2} {}",
        word(if miles { MILES } else { KILOMETRES })
    )
}

/// The record's label by kind (`0x4CE170`): a drift's "Best Lap" over its
/// points, a sprint's and a drag's "Best Time:", the rest "Best Lap:".
pub fn record_label(quick_kind: u32) -> u32 {
    match quick_kind {
        kind::DRIFT => 0x3B7B_9567,
        kind::SPRINT | kind::DRAG => 0xDB0C_5EFD,
        _ => 0x3B4A_1ECB,
    }
}

/// The record's value (`0x4CE170`): Drift's the best score of the track and
/// direction (`0x502C50`) printed `%$d`, any other mode's the best time
/// (`0x502AA0`) through `0x577240(.., 0)`, both from the profile's records
/// (`race_records`), else the track's default.
pub fn record_text(
    quick_kind: u32,
    track: &Track,
    backward: bool,
    records: &crate::race_records::Records,
) -> String {
    let backward = u8::from(backward);
    if quick_kind == kind::DRIFT {
        let score = records.best_score(track.id, backward, Some(track.default_scores));
        crate::feng::money(score.max(0) as u32)
    } else {
        let ticks = records.best_time(track.id, backward, Some(track.default_ticks));
        crate::race_hud::time_text(i64::from(ticks), 0)
    }
}

/// The screen's objects the list writes.
pub mod object {
    /// The record's value.
    pub const RECORD_VALUE: u32 = 0x0555_EECA;
    /// The comment, `QR_TRACK_<id>_COMMENT`.
    pub const COMMENT: u32 = 0x258E_6A24;
    /// The length.
    pub const LENGTH: u32 = 0x080C_9DAA;
}

/// The comment's key.
pub fn comment_label(id: i16) -> String {
    format!("QR_TRACK_{id}_COMMENT")
}

/// `0x786428` and `0x78758C`: a tick's seconds and the map's wait.
pub const TICK_SECONDS: f32 = 0.000_25;
pub const MAP_WAIT_SECONDS: f32 = 0.3;

/// `0x4EFC28`: whether the map is asked for at `now`, the selection
/// stamped at `stamp` (0 and `INT_MAX` none): the signed ticks since, as a
/// wide product, at least the f32 wait.
pub fn map_due(stamp: u32, now: u32) -> bool {
    if stamp == 0 || stamp == i32::MAX as u32 {
        return false;
    }
    let ticks = now.wrapping_sub(stamp) as i32;
    f64::from(ticks) * f64::from(TICK_SECONDS) >= f64::from(MAP_WAIT_SECONDS)
}

/// The map's file and texture for a track.
pub fn map_names(id: i16) -> (String, String) {
    (format!("TRACKS/TRACKMAP{id}.BIN"), format!("TRACKMAP{id}"))
}

#[cfg(test)]
mod tests {
    /// The track screen's best (`0x4CE170`): Drift's the score grouped,
    /// any other mode's the least time of the row's direction, the track's
    /// default 0 printed "0.00" with none.
    #[test]
    fn the_record_is_the_profiles_best() {
        use crate::race_records::{Records, Run, SCORE};
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let all = super::tracks(&globalb);
        let track = all.iter().find(|t| t.id == 4001).expect("4001");
        let drift = all.iter().find(|t| t.id == 4311).expect("4311");
        assert_eq!(
            (track.default_ticks, track.default_scores),
            ([0; 2], [0; 2])
        );
        let mut records = Records::default();
        assert_eq!(
            super::record_text(super::kind::CIRCUIT, track, false, &records),
            crate::race_hud::time_text(0, 0)
        );
        let run = Run {
            kind: Some(3),
            track: 4001,
            backward: 0,
            laps: 3,
            time: 312_280,
            style: 0.0,
            lap_points: 0.0,
        };
        records.register(&run);
        records.register(&Run {
            kind: Some(SCORE),
            track: 4311,
            style: 30_000.0,
            lap_points: 27_437.0,
            ..run
        });
        assert_eq!(
            super::record_text(super::kind::CIRCUIT, track, false, &records),
            crate::race_hud::time_text(312_280, 0)
        );
        assert_eq!(
            super::record_text(super::kind::CIRCUIT, track, true, &records),
            crate::race_hud::time_text(0, 0)
        );
        assert_eq!(
            super::record_text(super::kind::DRIFT, drift, false, &records),
            crate::feng::money(27_437)
        );
    }

    /// The strip's icons (run 0300's screenshot: no sign of
    /// the races either side): every track's icon by its place, the lock and
    /// place 5's by the kind, and each a texture the front end's packs hold
    /// (`FrontB.lzc` and `GLOBALB.BUN`, as `main.rs` loads them).
    #[test]
    fn each_tracks_icon_is_a_shipped_texture() {
        let (Ok(raw), Ok(globalb)) = (
            std::fs::read("../nfsu2/FRONTEND/FrontB.lzc"),
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
        ) else {
            return;
        };
        let upper = |name: &str| {
            name.bytes().fold(0xFFFF_FFFFu32, |hash, byte| {
                hash.wrapping_mul(33)
                    .wrapping_add(u32::from(byte.to_ascii_uppercase()))
            })
        };
        for (kind, name) in [
            (2, "Track_Icon_Drag"),
            (3, "Track_Icon_Drift"),
            (4, "Track_Icon_U_Racing_League"),
            (10, "Track_Icon_Short_Track"),
        ] {
            assert!(MODE_ICONS.contains(&(kind, upper(name))), "{name}");
        }
        let frontb = gizmo_nfs::compression::decompress(&raw).expect("FrontB");
        let mut packs = crate::feng::texture_packs(&frontb);
        packs.extend(crate::feng::texture_packs(&globalb));
        let all = tracks(&globalb);
        let mut seen = std::collections::BTreeMap::<u32, usize>::new();
        for track in all.iter().filter(|track| track.disabled == 0) {
            for kind in [0, 1, 2, 3, 4, 10] {
                if eligible(track, kind) {
                    *seen.entry(icon(track, false, kind)).or_default() += 1;
                }
            }
        }
        let modes = MODE_ICONS.iter().map(|(_, hash)| hash);
        for hash in seen
            .keys()
            .chain([LOCKED_ICON, NO_ICON].iter())
            .chain(modes)
        {
            assert!(
                crate::world_texture_decode::find_in_packs(&packs, *hash).is_some(),
                "{hash:08X}"
            );
        }
        // Every listed track is in places 0 to 4 (Region G's stadium drifts
        // in place 1); place 5 is the regions' free roams and the dyno,
        // none of them listed.
        let places: Vec<u32> = seen.keys().copied().collect();
        assert_eq!(places, {
            let mut five = LOCATION_ICONS.to_vec();
            five.sort_unstable();
            five
        });
        let city = all
            .iter()
            .find(|track| track.location == 1)
            .expect("a place 1");
        assert_eq!(icon(city, false, 0), 0x79CE_AD40);
        assert_eq!(icon(city, true, 0), LOCKED_ICON);
    }

    use super::*;

    fn globalb() -> Option<Vec<u8>> {
        ["../nfsu2/GLOBAL/GLOBALB.BUN"]
            .iter()
            .find_map(|path| std::fs::read(path).ok())
    }
}
